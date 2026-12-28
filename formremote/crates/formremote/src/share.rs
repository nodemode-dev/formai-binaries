use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use formremote_proto::{Error, Result};
use formremote_session::{
    is_private, private_addresses, receive, Code, Guard, Identity, PairError, Paired, MAX_WAITING,
};
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::{interval_at, Instant};

use crate::notice::Notice;
use crate::options::Share;
use crate::talk::Talk;
use crate::{sharer, End, PORT};

const CODE_LIFE: Duration = Duration::from_secs(600);
const CODES: u32 = 3;

pub async fn run(options: Share, talk: &mut Talk) -> End {
    let (capture, notice) = match formremote_capture::open().and_then(|capture| Ok((capture, Notice::open()?))) {
        Ok(both) => both,
        Err(error @ Error::NotDone(_)) => return End::fault("not-done", error),
        Err(error) => return End::fault("screen", error),
    };
    match wait(&options, talk).await {
        Ok(paired) => sharer::run(paired, capture, notice, talk).await,
        Err(end) => end,
    }
}

/// Listens until one person gave the right code, and then no more.
async fn wait(options: &Share, talk: &mut Talk) -> std::result::Result<Box<Paired>, End> {
    let network = |error: Error| End::fault("network", error);
    let listeners = listen(options).await.map_err(network)?;
    let addresses: Vec<SocketAddr> = listeners.iter().filter_map(|listener| listener.local_addr().ok()).collect();
    let identity = Arc::new(Identity::new().map_err(|error| End::fault("certificate", error))?);
    let guard = Arc::new(Mutex::new(Guard::new()));
    let name: Arc<str> = options.name.as_str().into();
    let (arrive, mut arrived) = mpsc::channel::<TcpStream>(1);
    let mut doors = JoinSet::new();
    for listener in listeners {
        let arrive = arrive.clone();
        doors.spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((socket, _)) => {
                        if arrive.send(socket).await.is_err() {
                            return;
                        }
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        });
    }

    let mut tries: JoinSet<(SocketAddr, std::result::Result<Paired, PairError>)> = JoinSet::new();
    let mut code = Code::new().map_err(|error| End::fault("code", error))?;
    let mut codes = 1;
    let mut renew = interval_at(Instant::now() + CODE_LIFE, CODE_LIFE);
    show_code(talk, &code, &addresses);
    loop {
        tokio::select! {
            Some(socket) = arrived.recv() => {
                let Ok(address) = socket.peer_addr() else { continue };
                if !is_private(address.ip()) || tries.len() >= MAX_WAITING {
                    continue;
                }
                let (identity, code, name, guard) = (identity.clone(), code.clone(), name.clone(), guard.clone());
                tries.spawn(async move { (address, receive(socket, &identity, &code, &name, &guard).await) });
            }
            Some(Ok((address, result))) = tries.join_next() => {
                let error = match result {
                    Ok(paired) => return Ok(Box::new(paired)),
                    Err(error) => error,
                };
                let (left, locked, spent) = {
                    let guard = guard.lock().expect("the guard is never poisoned");
                    (guard.left(), guard.locked(), guard.taken())
                };
                if matches!(error, PairError::WrongCode | PairError::Refused(_) | PairError::Version(_)) {
                    talk.say(json!({
                        "event": "tried",
                        "address": address.ip().to_string(),
                        "reason": error.kind(),
                        "message": error.to_string(),
                        "left": left,
                    }));
                }
                if locked {
                    return Err(End::fault("locked", "Too many wrong codes were given, so the sharing has ended. Share again for a new code."));
                }
                if spent && tries.is_empty() {
                    return Err(End::fault("lost", "The connection broke right after the code was given, so the code is spent. Share again for a new one."));
                }
            }
            said = talk.hear() => match said {
                None => return Err(End::stopped()),
                Some(said) if said["answer"] == "stop" => return Err(End::stopped()),
                Some(_) => talk.error("answer", "Nobody is connected yet."),
            },
            _ = renew.tick() => {
                if codes == CODES {
                    return Err(End::plain("nobody", "Nobody connected, so the sharing has ended."));
                }
                codes += 1;
                code = Code::new().map_err(|error| End::fault("code", error))?;
                show_code(talk, &code, &addresses);
            }
        }
    }
}

fn show_code(talk: &mut Talk, code: &Code, addresses: &[SocketAddr]) {
    let addresses: Vec<String> = addresses.iter().map(SocketAddr::to_string).collect();
    talk.say(json!({
        "event": "code",
        "code": code.shown(),
        "addresses": addresses,
        "seconds": CODE_LIFE.as_secs(),
    }));
}

/// One listener on each address, all on the same port, never on every address
/// of the computer at once.
async fn listen(options: &Share) -> Result<Vec<TcpListener>> {
    let addresses = if options.addresses.is_empty() { private_addresses()? } else { options.addresses.clone() };
    if addresses.is_empty() {
        return Err(Error::System("This computer is not on a private network, so nobody could connect.".into()));
    }
    match bind(&addresses, options.port.unwrap_or(PORT)).await {
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::AddrInUse && options.port.is_none() => {
            bind(&addresses, 0).await
        }
        other => other,
    }
}

async fn bind(addresses: &[IpAddr], port: u16) -> Result<Vec<TcpListener>> {
    let mut port = port;
    let mut listeners = Vec::new();
    for address in addresses {
        let listener = TcpListener::bind(SocketAddr::new(*address, port)).await?;
        port = listener.local_addr()?.port();
        listeners.push(listener);
    }
    Ok(listeners)
}
