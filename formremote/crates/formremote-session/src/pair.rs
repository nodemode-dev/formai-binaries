use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use curve25519_dalek::edwards::CompressedEdwardsY;
use curve25519_dalek::traits::IsIdentity;
use formremote_proto::{clean_label, Error, Hello, Message, Role, VERSION};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rustls::pki_types::ServerName;
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity as Party, Password, Spake2};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use zeroize::Zeroizing;

use crate::{read_message, write_message, Code, Fingerprint, Guard, Identity, PairError, Refusal, Stream};

/// How long the whole way from a connection to a session may take.
pub const HANDSHAKE_TIME: Duration = Duration::from_secs(10);

const EXPORTER: &[u8] = b"EXPORTER-formremote-pairing-1";

/// A connection whose two ends proved that they hold the same code.
pub struct Paired {
    pub stream: Stream,
    pub address: SocketAddr,
    /// What the other computer calls itself. It is a claim, not a proof.
    pub name: String,
    pub fingerprint: Fingerprint,
}

struct Channel {
    sharer: Fingerprint,
    viewer: Fingerprint,
    exporter: Zeroizing<[u8; 32]>,
}

impl Channel {
    fn of(stream: &Stream, role: Role, own: Fingerprint) -> Result<(Self, Fingerprint), PairError> {
        let (_, tls) = stream.get_ref();
        let other = tls
            .peer_certificates()
            .and_then(|chain| chain.first())
            .map(|certificate| Fingerprint::of(certificate))
            .ok_or(PairError::Wire(Error::Malformed("no certificate came".into())))?;
        let exporter = match stream {
            tokio_rustls::TlsStream::Client(s) => s.get_ref().1.export_keying_material([0; 32], EXPORTER, None),
            tokio_rustls::TlsStream::Server(s) => s.get_ref().1.export_keying_material([0; 32], EXPORTER, None),
        }
        .map_err(|error| PairError::Wire(Error::system(error)))?;
        let (sharer, viewer) = match role {
            Role::Share => (own, other),
            Role::View => (other, own),
        };
        Ok((Channel { sharer, viewer, exporter: Zeroizing::new(exporter) }, other))
    }

    fn parties(&self) -> (Party, Party) {
        (
            Party::new(&[b"formremote viewer ".as_slice(), &self.viewer.0].concat()),
            Party::new(&[b"formremote sharer ".as_slice(), &self.sharer.0].concat()),
        )
    }

    fn transcript(&self, from_viewer: &[u8], from_sharer: &[u8]) -> [u8; 32] {
        let mut hash = Sha256::new();
        for part in [
            b"formremote pairing".as_slice(),
            &VERSION.to_be_bytes(),
            &self.viewer.0,
            &self.sharer.0,
            self.exporter.as_slice(),
            from_viewer,
            from_sharer,
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        hash.finalize().into()
    }
}

struct Proofs {
    viewer: Hmac<Sha256>,
    sharer: Hmac<Sha256>,
}

impl Proofs {
    fn new(secret: &[u8], transcript: &[u8; 32]) -> Self {
        let keys = Hkdf::<Sha256>::new(Some(transcript), secret);
        let proof = |label: &[u8]| {
            let mut key = Zeroizing::new([0; 32]);
            keys.expand(label, key.as_mut_slice()).expect("32 bytes is a valid length");
            let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key.as_slice()).expect("any key length is valid");
            mac.update(transcript);
            mac
        };
        Proofs { viewer: proof(b"formremote viewer proof"), sharer: proof(b"formremote sharer proof") }
    }
}

/// RFC 9382, section 7: an element that is not in the prime order group ends
/// the exchange.
fn sound(message: &[u8]) -> bool {
    message.len() == 33
        && CompressedEdwardsY::from_slice(&message[1..])
            .ok()
            .and_then(|point| point.decompress())
            .is_some_and(|point| point.is_torsion_free() && !point.is_identity())
}

fn bye(reason: String) -> PairError {
    match Refusal::from_name(&reason) {
        Some(refusal) => PairError::Refused(refusal),
        None if reason == "wrong-code" => PairError::WrongCode,
        None => PairError::Gone,
    }
}

fn unexpected() -> PairError {
    PairError::Wire(Error::Malformed("a message came out of turn".into()))
}

async fn expect_hello(stream: &mut Stream, role: Role) -> Result<String, PairError> {
    match read_message(stream).await? {
        Message::Hello(hello) if hello.version != VERSION => Err(PairError::Version(hello.version)),
        Message::Hello(hello) if hello.role == role => Ok(clean_label(&hello.name)),
        Message::Bye(reason) => Err(bye(reason)),
        _ => Err(unexpected()),
    }
}

async fn say_hello(stream: &mut Stream, role: Role, name: &str) -> Result<(), PairError> {
    let hello = Hello { version: VERSION, role, name: clean_label(name) };
    Ok(write_message(stream, &Message::Hello(hello)).await?)
}

async fn say_bye(stream: &mut Stream, reason: &str) {
    let _ = write_message(stream, &Message::Bye(reason.to_string())).await;
    let _ = tokio::io::AsyncWriteExt::shutdown(stream).await;
}

/// The sharer's side of a new connection. Only one connection ever comes out of
/// a [`Guard`]; the code is spent with it.
pub async fn receive(
    socket: TcpStream,
    identity: &Identity,
    code: &Code,
    name: &str,
    guard: &Mutex<Guard>,
) -> Result<Paired, PairError> {
    match timeout(HANDSHAKE_TIME, receiving(socket, identity, code, name, guard)).await {
        Ok(result) => result,
        Err(_) => Err(PairError::Slow),
    }
}

async fn receiving(
    socket: TcpStream,
    identity: &Identity,
    code: &Code,
    name: &str,
    guard: &Mutex<Guard>,
) -> Result<Paired, PairError> {
    let address = socket.peer_addr().map_err(|_| PairError::Gone)?;
    let _ = socket.set_nodelay(true);
    let accepted = TlsAcceptor::from(identity.server()?).accept(socket).await.map_err(PairError::Tls)?;
    let mut stream = Stream::Server(accepted);
    let (channel, fingerprint) = Channel::of(&stream, Role::Share, identity.fingerprint())?;

    say_hello(&mut stream, Role::Share, "").await?;
    expect_hello(&mut stream, Role::View).await?;
    let theirs = match read_message(&mut stream).await? {
        Message::Exchange(data) => data,
        _ => return Err(unexpected()),
    };
    let charged = guard.lock().expect("the guard is never poisoned").charge(address.ip(), Instant::now());
    if let Err(refusal) = charged {
        say_bye(&mut stream, refusal.name()).await;
        return Err(PairError::Refused(refusal));
    }

    let (viewer, sharer) = channel.parties();
    let (state, ours) = Spake2::<Ed25519Group>::start_b(&Password::new(code.secret()), &viewer, &sharer);
    write_message(&mut stream, &Message::Exchange(ours.clone())).await?;
    let proofs = sound(&theirs)
        .then(|| state.finish(&theirs).ok())
        .flatten()
        .map(|secret| Proofs::new(&Zeroizing::new(secret), &channel.transcript(&theirs, &ours)));
    let proof = match read_message(&mut stream).await? {
        Message::Confirm(data) => data,
        _ => return Err(unexpected()),
    };
    let sharer_proof = match proofs {
        Some(Proofs { viewer, sharer }) if viewer.clone().verify_slice(&proof).is_ok() => sharer,
        _ => {
            say_bye(&mut stream, "wrong-code").await;
            return Err(PairError::WrongCode);
        }
    };
    if !guard.lock().expect("the guard is never poisoned").take() {
        say_bye(&mut stream, Refusal::Busy.name()).await;
        return Err(PairError::Refused(Refusal::Busy));
    }
    write_message(&mut stream, &Message::Confirm(sharer_proof.finalize().into_bytes().to_vec())).await?;
    say_hello(&mut stream, Role::Share, name).await?;
    let name = expect_hello(&mut stream, Role::View).await?;
    Ok(Paired { stream, address, name, fingerprint })
}

/// The viewer's side: connects, and proves the code to the sharer and the
/// sharer to itself.
pub async fn join(address: SocketAddr, identity: &Identity, code: &Code, name: &str) -> Result<Paired, PairError> {
    match timeout(HANDSHAKE_TIME, joining(address, identity, code, name)).await {
        Ok(result) => result,
        Err(_) => Err(PairError::Slow),
    }
}

async fn joining(address: SocketAddr, identity: &Identity, code: &Code, name: &str) -> Result<Paired, PairError> {
    if !crate::is_private(address.ip()) {
        return Err(PairError::Wire(Error::NotDone("the address is not on a private network".into())));
    }
    let socket = TcpStream::connect(address).await.map_err(PairError::Unreachable)?;
    let _ = socket.set_nodelay(true);
    let host = ServerName::IpAddress(address.ip().into());
    let connected = TlsConnector::from(identity.client()?).connect(host, socket).await.map_err(PairError::Tls)?;
    let mut stream = Stream::Client(connected);
    let (channel, fingerprint) = Channel::of(&stream, Role::View, identity.fingerprint())?;

    say_hello(&mut stream, Role::View, "").await?;
    expect_hello(&mut stream, Role::Share).await?;
    let (viewer, sharer) = channel.parties();
    let (state, ours) = Spake2::<Ed25519Group>::start_a(&Password::new(code.secret()), &viewer, &sharer);
    write_message(&mut stream, &Message::Exchange(ours.clone())).await?;
    let theirs = match read_message(&mut stream).await? {
        Message::Exchange(data) if sound(&data) => data,
        Message::Bye(reason) => return Err(bye(reason)),
        _ => return Err(unexpected()),
    };
    let secret = Zeroizing::new(state.finish(&theirs).map_err(|_| unexpected())?);
    let proofs = Proofs::new(&secret, &channel.transcript(&ours, &theirs));
    write_message(&mut stream, &Message::Confirm(proofs.viewer.finalize().into_bytes().to_vec())).await?;
    match read_message(&mut stream).await? {
        Message::Confirm(proof) => proofs.sharer.verify_slice(&proof).map_err(|_| PairError::NotProven)?,
        Message::Bye(reason) => return Err(bye(reason)),
        _ => return Err(unexpected()),
    }
    let shown = expect_hello(&mut stream, Role::Share).await?;
    say_hello(&mut stream, Role::View, name).await?;
    Ok(Paired { stream, address, name: shown, fingerprint })
}
