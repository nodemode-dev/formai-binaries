#![forbid(unsafe_code)]

mod files;
mod hands;
mod link;
mod notice;
mod options;
mod screen;
mod share;
mod sharer;
mod talk;
mod view;
mod window;

use std::process::ExitCode;

use options::Command;
use serde_json::json;
use talk::Talk;

/// Used when no other port is named. Not assigned to anyone by IANA.
pub const PORT: u16 = 47821;

fn main() -> ExitCode {
    let command = match options::read(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("formremote: {message}\nTry: formremote --help");
            return ExitCode::from(2);
        }
    };
    let lines = match &command {
        Command::Share(share) => share.lines,
        Command::View(view) => view.lines,
        Command::Help => {
            println!("{}", options::HELP);
            return ExitCode::SUCCESS;
        }
        Command::Version => {
            println!("formremote {} (protocol {})", env!("CARGO_PKG_VERSION"), formremote_proto::VERSION);
            return ExitCode::SUCCESS;
        }
        Command::Check => {
            println!("{}", check());
            return ExitCode::SUCCESS;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("formremote: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut talk = Talk::open(lines);
    let end = runtime.block_on(async {
        talk.heed_signals();
        match command {
            Command::Share(options) => share::run(options, &mut talk).await,
            Command::View(options) => view::run(options, &mut talk).await,
            _ => unreachable!("answered above"),
        }
    });
    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
    talk.say(json!({ "event": "ended", "reason": end.reason, "message": end.message }));
    if end.fault {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// What this computer can do, for an app that decides which buttons to show.
fn check() -> serde_json::Value {
    let ability = |result: formremote_proto::Result<()>| match result {
        Ok(()) => json!({ "can": true }),
        Err(error) => json!({ "can": false, "message": error.to_string() }),
    };
    let screen = formremote_capture::open().map(|_| ()).and_then(|()| notice::Notice::open().map(|_| ()));
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": formremote_proto::VERSION,
        "port": PORT,
        "share": ability(screen),
        "control": ability(hands::ready()),
        "files": ability(files::ready()),
        "view": { "can": true },
    })
}

/// Why the program is done.
pub struct End {
    pub reason: &'static str,
    pub message: String,
    pub fault: bool,
}

impl End {
    pub fn plain(reason: &'static str, message: impl Into<String>) -> Self {
        End { reason, message: message.into(), fault: false }
    }

    pub fn fault(reason: &'static str, message: impl ToString) -> Self {
        End { reason, message: message.to_string(), fault: true }
    }

    pub fn stopped() -> Self {
        End::plain("stopped", "The session was stopped on this computer.")
    }
}
