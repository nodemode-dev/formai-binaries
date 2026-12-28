use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use formremote_proto::{limits, Button, CursorShape, Error, ImageFormat, KeyCode, Message, Result, Right, Tile};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{http, Message as Frame};
use tokio_tungstenite::{accept_hdr_async_with_config, WebSocketStream};

const TILE: u8 = 1;
const SHAPE: u8 = 2;
const MOST_QUEUED: usize = 64 * 1024 * 1024;

/// What a window may say, one JSON object in each text message.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Said {
    Seen { seq: u32 },
    Pointer { x: f64, y: f64 },
    Button { button: Button, down: bool },
    Wheel { dx: f64, dy: f64 },
    Key { key: KeyCode, down: bool },
    Text { text: String },
    Release,
    Pick { display: u16 },
    Refresh,
    Ask { right: Right },
    Stop,
}

pub enum Heard {
    Opened,
    Closed,
    Say(Message),
    Ask(Right),
    Stop,
}

#[derive(Clone)]
struct Line {
    tell: mpsc::Sender<(u64, Heard)>,
    seen: Arc<AtomicU32>,
}

/// One window that is connected.
struct Pane {
    id: u64,
    out: mpsc::UnboundedSender<Frame>,
    queued: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}

/// The way to the window that shows the picture: a WebSocket on this computer
/// only, at an address nobody can guess. One window at a time; a new one takes
/// the place of the old one.
pub struct Window {
    url: String,
    seen: Arc<AtomicU32>,
    heard: mpsc::Receiver<(u64, Heard)>,
    fresh: mpsc::Receiver<Pane>,
    door: JoinHandle<()>,
    now: Option<Pane>,
}

impl Window {
    pub async fn open(origins: &[String]) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let mut token = [0; 32];
        getrandom::fill(&mut token).map_err(Error::system)?;
        let path: String = std::iter::once("/".to_string()).chain(token.iter().map(|b| format!("{b:02x}"))).collect();
        let url = format!("ws://{}{path}", listener.local_addr()?);
        let seen = Arc::new(AtomicU32::new(0));
        let (tell, heard) = mpsc::channel(256);
        let (arrive, fresh) = mpsc::channel(1);
        let line = Line { tell, seen: seen.clone() };
        let door = tokio::spawn(answer(listener, path.into(), origins.to_vec().into(), arrive, line));
        Ok(Window { url, seen, heard, fresh, door, now: None })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// The last frame the window has drawn.
    pub fn seen(&self) -> u32 {
        self.seen.load(Ordering::Relaxed)
    }

    /// The frames count from one again.
    pub fn start_again(&self) {
        self.seen.store(0, Ordering::Relaxed);
    }

    /// The next thing a window says. Safe to cancel.
    pub async fn heard(&mut self) -> Heard {
        loop {
            tokio::select! {
                biased;
                Some(window) = self.fresh.recv() => {
                    if let Some(old) = self.now.replace(window) {
                        old.task.abort();
                    }
                    return Heard::Opened;
                }
                Some((id, heard)) = self.heard.recv() => {
                    if self.now.as_ref().is_none_or(|now| now.id != id) {
                        continue;
                    }
                    if matches!(heard, Heard::Closed) {
                        self.now = None;
                    }
                    return heard;
                }
                else => std::future::pending().await,
            }
        }
    }

    pub fn say(&self, text: Value) {
        self.put(Frame::text(text.to_string()));
    }

    /// Hands one tile on. False when the window has far too much waiting.
    pub fn tile(&self, tile: &Tile) -> bool {
        let mut bytes = Vec::with_capacity(14 + tile.data.len());
        bytes.push(TILE);
        bytes.extend(tile.seq.to_be_bytes());
        for value in [tile.x, tile.y, tile.width, tile.height] {
            bytes.extend(value.to_be_bytes());
        }
        bytes.push(match tile.format {
            ImageFormat::Png => 0,
            ImageFormat::Jpeg => 1,
        });
        bytes.extend(&tile.data);
        self.put(Frame::binary(bytes))
    }

    pub fn shape(&self, shape: &CursorShape) {
        let mut bytes = Vec::with_capacity(9 + shape.png.len());
        bytes.push(SHAPE);
        for value in [shape.width, shape.height, shape.hot_x, shape.hot_y] {
            bytes.extend(value.to_be_bytes());
        }
        bytes.extend(&shape.png);
        self.put(Frame::binary(bytes));
    }

    fn put(&self, frame: Frame) -> bool {
        let Some(now) = &self.now else { return true };
        if now.queued.fetch_add(frame.len(), Ordering::Relaxed) > MOST_QUEUED {
            return false;
        }
        let _ = now.out.send(frame);
        true
    }

    /// Lets the window read what was said last, then closes.
    pub async fn close(self, patience: Duration) {
        self.door.abort();
        if let Some(Pane { out, mut task, .. }) = self.now {
            let _ = out.send(Frame::Close(None));
            drop(out);
            if timeout(patience, &mut task).await.is_err() {
                task.abort();
            }
        }
    }
}

/// Compares without telling by its time how much was right.
fn same(one: &str, other: &str) -> bool {
    one.len() == other.len() && one.bytes().zip(other.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

async fn answer(
    listener: TcpListener,
    path: Arc<str>,
    origins: Arc<[String]>,
    arrive: mpsc::Sender<Pane>,
    line: Line,
) {
    let mut id = 0;
    loop {
        let Ok((socket, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        id += 1;
        let (path, origins, arrive) = (path.clone(), origins.clone(), arrive.clone());
        let line = line.clone();
        tokio::spawn(async move {
            let _ = socket.set_nodelay(true);
            let Ok(Some(stream)) = timeout(Duration::from_secs(5), greet(socket, &path, &origins)).await else { return };
            let (out, queue) = mpsc::unbounded_channel();
            let queued = Arc::new(AtomicUsize::new(0));
            let (known, wait) = oneshot::channel();
            let count = queued.clone();
            let task = tokio::spawn(async move {
                if wait.await.is_ok() {
                    serve(stream, queue, count, id, line).await;
                }
            });
            if arrive.send(Pane { id, out, queued, task }).await.is_ok() {
                let _ = known.send(());
            }
        });
    }
}

#[allow(clippy::result_large_err)]
async fn greet(socket: TcpStream, path: &str, origins: &[String]) -> Option<WebSocketStream<TcpStream>> {
    let check = |request: &Request, response: Response| -> std::result::Result<Response, ErrorResponse> {
        let origin = request.headers().get("origin").and_then(|value| value.to_str().ok()).unwrap_or("");
        let welcome = origins.is_empty() || origins.iter().any(|allowed| allowed == origin);
        if same(request.uri().path(), path) && welcome {
            return Ok(response);
        }
        let mut refusal = ErrorResponse::new(None);
        *refusal.status_mut() = http::StatusCode::FORBIDDEN;
        Err(refusal)
    };
    let mut config = WebSocketConfig::default();
    config.max_message_size = Some(limits::CONTROL_BODY);
    config.max_frame_size = Some(limits::CONTROL_BODY);
    accept_hdr_async_with_config(socket, check, Some(config)).await.ok()
}

async fn serve(
    stream: WebSocketStream<TcpStream>,
    mut queue: mpsc::UnboundedReceiver<Frame>,
    queued: Arc<AtomicUsize>,
    id: u64,
    line: Line,
) {
    let (mut sink, mut source) = stream.split();
    loop {
        tokio::select! {
            frame = queue.recv() => {
                let Some(frame) = frame else { break };
                let (length, last) = (frame.len(), frame.is_close());
                if sink.send(frame).await.is_err() || last {
                    break;
                }
                queued.fetch_sub(length, Ordering::Relaxed);
            }
            frame = source.next() => {
                let heard = match frame {
                    Some(Ok(Frame::Text(text))) => match serde_json::from_str::<Said>(&text) {
                        Ok(said) => understand(said, &line),
                        Err(_) => break,
                    },
                    Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => continue,
                    _ => break,
                };
                if line.tell.send((id, heard)).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = line.tell.send((id, Heard::Closed)).await;
}

fn understand(said: Said, line: &Line) -> Heard {
    Heard::Say(match said {
        Said::Seen { seq } => {
            line.seen.fetch_max(seq, Ordering::Relaxed);
            Message::FrameSeen(seq)
        }
        Said::Pointer { x, y } => Message::Pointer { x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0) },
        Said::Button { button, down } => Message::Button { button, down },
        Said::Wheel { dx, dy } => Message::Wheel {
            dx: dx.clamp(-limits::WHEEL, limits::WHEEL),
            dy: dy.clamp(-limits::WHEEL, limits::WHEEL),
        },
        Said::Key { key, down } => Message::Key { key, down },
        Said::Text { text } => Message::Text(text),
        Said::Release => Message::ReleaseAll,
        Said::Pick { display } => Message::PickDisplay(display),
        Said::Refresh => Message::Refresh,
        Said::Ask { right } => return Heard::Ask(right),
        Said::Stop => return Heard::Stop,
    })
}
