use std::io::{BufRead, BufReader, IsTerminal, Read, Write};

use serde_json::{json, Value};
use tokio::sync::mpsc;

const LONGEST_LINE: u64 = 64 * 1024;

/// The conversation with whoever started the program: JSON lines with an app,
/// plain words with a person at a terminal.
pub struct Talk {
    lines: bool,
    heard: mpsc::Receiver<Value>,
    asked: Option<Asked>,
    end: mpsc::WeakSender<Value>,
}

/// Comes back when the program is asked to end.
#[cfg(unix)]
async fn signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let kinds = [SignalKind::interrupt(), SignalKind::terminate(), SignalKind::hangup()];
    let [Ok(mut stop), Ok(mut end), Ok(mut gone)] = kinds.map(signal) else { return std::future::pending().await };
    tokio::select! {
        _ = stop.recv() => {}
        _ = end.recv() => {}
        _ = gone.recv() => {}
    }
}

#[cfg(not(unix))]
async fn signal() {
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

enum Asked {
    Code,
    Question(Value),
}

impl Talk {
    pub fn open(lines: bool) -> Self {
        let lines = lines || !std::io::stdin().is_terminal();
        let (tell, heard) = mpsc::channel(32);
        let end = tell.downgrade();
        std::thread::spawn(move || listen(lines, tell));
        Talk { lines, heard, asked: None, end }
    }

    /// Takes Ctrl+C, or the system's wish that the program ends, as a stop, so
    /// that held keys and unfinished files are cleared away. The second time
    /// the program ends at once. Call it inside the runtime.
    pub fn heed_signals(&self) {
        let end = self.end.clone();
        tokio::spawn(async move {
            signal().await;
            if let Some(tell) = end.upgrade() {
                let _ = tell.try_send(json!({ "answer": "stop" }));
            }
            signal().await;
            std::process::exit(1);
        });
    }

    /// The next answer, or `None` when the other end is gone. A program whose
    /// app has died must not go on by itself, so `None` means stop.
    pub async fn hear(&mut self) -> Option<Value> {
        loop {
            let said = self.heard.recv().await?;
            match said {
                Value::String(line) if !self.lines => {
                    if let Some(answer) = self.understand(line.trim()) {
                        return Some(answer);
                    }
                }
                other => return Some(other),
            }
        }
    }

    pub fn say(&mut self, event: Value) {
        let mut out = std::io::stdout().lock();
        let line = if self.lines { Some(event.to_string()) } else { words(&event) };
        if let Some(line) = line {
            let _ = writeln!(out, "{line}").and_then(|()| out.flush());
        }
        match event["event"].as_str() {
            Some("code") if event["code"].is_null() => self.asked = Some(Asked::Code),
            Some("ask" | "file-ask") => self.asked = Some(Asked::Question(event)),
            _ => {}
        }
    }

    pub fn error(&mut self, kind: &str, message: impl ToString) {
        self.say(json!({ "event": "error", "kind": kind, "message": message.to_string() }));
    }

    fn understand(&mut self, line: &str) -> Option<Value> {
        if matches!(line, "q" | "quit" | "stop") {
            return Some(json!({ "answer": "stop" }));
        }
        if let Some(right) = line.strip_prefix("ask ") {
            return Some(json!({ "answer": "ask", "right": right }));
        }
        if let Some(right) = line.strip_prefix("take ") {
            return Some(json!({ "answer": "take", "right": right }));
        }
        if let Some(path) = line.strip_prefix("send ") {
            return Some(json!({ "answer": "send", "path": path }));
        }
        match self.asked.take() {
            Some(Asked::Code) => Some(json!({ "answer": "code", "code": line })),
            Some(Asked::Question(event)) => match (line, event["event"].as_str()) {
                ("y" | "yes", Some("ask")) => Some(json!({ "answer": "allow", "id": event["id"] })),
                ("n" | "no", Some("ask")) => Some(json!({ "answer": "deny", "id": event["id"] })),
                ("n" | "no", _) => Some(json!({ "answer": "refuse", "id": event["id"] })),
                (folder, Some("file-ask")) if !folder.is_empty() => {
                    Some(json!({ "answer": "accept", "id": event["id"], "folder": folder }))
                }
                _ => {
                    println!("Answer y or n.");
                    self.asked = Some(Asked::Question(event));
                    None
                }
            },
            None => {
                println!("Type stop, ask control, ask files, take control, take files or send PATH.");
                None
            }
        }
    }
}

fn listen(lines: bool, tell: mpsc::Sender<Value>) {
    let mut input = BufReader::new(std::io::stdin());
    loop {
        let mut line = Vec::new();
        match (&mut input).take(LONGEST_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(read) if read as u64 == LONGEST_LINE && line.last() != Some(&b'\n') => return,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        if text.trim().is_empty() {
            continue;
        }
        let value = if lines {
            serde_json::from_str(&text).unwrap_or_else(|_| json!({ "answer": "?" }))
        } else {
            Value::String(text.into_owned())
        };
        if tell.blocking_send(value).is_err() {
            return;
        }
    }
}

fn words(event: &Value) -> Option<String> {
    let text = |key: &str| event[key].as_str().unwrap_or_default().to_string();
    Some(match event["event"].as_str()? {
        "code" if event["code"].is_null() => "Type the code that the other computer shows:".into(),
        "code" => {
            let places: Vec<&str> = event["addresses"].as_array()?.iter().filter_map(Value::as_str).collect();
            format!("Code: {}\nAddress: {}\nTell both to the person who helps you.", text("code"), places.join(" or "))
        }
        "tried" => format!("{} tried to connect: {}", text("address"), text("message")),
        "connected" => format!("Connected: {} at {}", text("name"), text("address")),
        "ask" => {
            let what = match event["right"].as_str()? {
                "view" => "see this screen",
                "control" => "control this computer",
                _ => "exchange files with you",
            };
            format!("{} at {} wants to {what}. Allow? y or n", text("name"), text("address"))
        }
        "right" => format!("{}: {}", text("right"), if event["given"] == true { "yes" } else { "no" }),
        "window" => format!("Window: {}", text("url")),
        "file-ask" => {
            let note = if event["can_run"] == true { " It is a program." } else { "" };
            format!("A file: {} ({}).{note} Type a folder to save it in, or n", text("name"), text("size_text"))
        }
        "file-saved" => format!("Saved: {}", text("path")),
        "file-sent" => "Sent.".into(),
        "file-stopped" | "error" | "ended" => text("message"),
        _ => return None,
    })
}
