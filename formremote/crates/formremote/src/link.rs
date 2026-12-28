use std::time::{Duration, Instant};

use formremote_proto::{encode, Error, Message};
use formremote_session::{read_message, Input, Output, Stream};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::timeout;

pub const PING_EVERY: Duration = Duration::from_secs(2);
const SILENCE: Duration = Duration::from_secs(10);
const STUCK: Duration = Duration::from_secs(10);

/// The connection of a session. Small messages go before pictures and files.
pub struct Link {
    pub heard: mpsc::Receiver<Result<Message, Error>>,
    /// Pictures, already encoded.
    pub pictures: mpsc::Sender<Vec<u8>>,
    pub files: mpsc::Sender<Vec<u8>>,
    urgent: mpsc::Sender<Vec<u8>>,
    reader: JoinHandle<()>,
    writer: JoinHandle<()>,
    last: Instant,
}

/// The connection does not take or give anything any more.
pub struct Lost;

impl Link {
    pub fn new(stream: Stream) -> Self {
        let (input, output) = tokio::io::split(stream);
        let (tell, heard) = mpsc::channel(64);
        let (urgent, urgent_out) = mpsc::channel(256);
        let (pictures, pictures_out) = mpsc::channel(4);
        let (files, files_out) = mpsc::channel(1);
        Link {
            heard,
            pictures,
            files,
            urgent,
            reader: tokio::spawn(read(input, tell)),
            writer: tokio::spawn(write(output, urgent_out, pictures_out, files_out)),
            last: Instant::now(),
        }
    }

    pub async fn send(&self, message: &Message) -> Result<(), Lost> {
        let bytes = encode(message).map_err(|_| Lost)?;
        match timeout(STUCK, self.urgent.send(bytes)).await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Lost),
        }
    }

    pub fn alive(&mut self) {
        self.last = Instant::now();
    }

    pub fn silent(&self) -> bool {
        self.last.elapsed() > SILENCE
    }

    /// Says goodbye if the other side still listens, and closes. It never
    /// waits longer than a moment.
    pub async fn close(self, reason: &str) {
        self.reader.abort();
        if let Ok(bytes) = encode(&Message::Bye(reason.to_string())) {
            let _ = self.urgent.try_send(bytes);
        }
        let Link { pictures, files, urgent, mut writer, heard, .. } = self;
        drop((pictures, files, urgent, heard));
        if timeout(Duration::from_millis(300), &mut writer).await.is_err() {
            writer.abort();
        }
    }
}

async fn read(mut input: Input, tell: mpsc::Sender<Result<Message, Error>>) {
    loop {
        let message = read_message(&mut input).await;
        let over = message.is_err();
        if tell.send(message).await.is_err() || over {
            return;
        }
    }
}

async fn write(
    mut output: Output,
    mut urgent: mpsc::Receiver<Vec<u8>>,
    mut pictures: mpsc::Receiver<Vec<u8>>,
    mut files: mpsc::Receiver<Vec<u8>>,
) {
    loop {
        let bytes = match urgent.try_recv() {
            Ok(bytes) => bytes,
            Err(_) => tokio::select! {
                Some(bytes) = urgent.recv() => bytes,
                Some(bytes) = pictures.recv(), if !urgent.is_closed() => bytes,
                Some(bytes) = files.recv(), if !urgent.is_closed() => bytes,
                else => break,
            },
        };
        if output.write_all(&bytes).await.is_err() || output.flush().await.is_err() {
            return;
        }
    }
    let _ = output.shutdown().await;
}
