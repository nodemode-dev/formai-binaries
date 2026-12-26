use formremote_proto::{decode, encode, parse_header, Message, Result, HEADER_LEN};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio_rustls::TlsStream;

pub type Stream = TlsStream<TcpStream>;
pub type Input = ReadHalf<Stream>;
pub type Output = WriteHalf<Stream>;

/// Reads one message. The length is checked against the kind before the body
/// gets any memory. Not safe to cancel half way: keep it in a task of its own.
pub async fn read_message<R: AsyncRead + Unpin>(from: &mut R) -> Result<Message> {
    let mut header = [0; HEADER_LEN];
    from.read_exact(&mut header).await?;
    let (kind, length) = parse_header(header)?;
    let mut body = vec![0; length];
    from.read_exact(&mut body).await?;
    decode(kind, &body)
}

pub async fn write_message<W: AsyncWrite + Unpin>(to: &mut W, message: &Message) -> Result<()> {
    to.write_all(&encode(message)?).await?;
    to.flush().await?;
    Ok(())
}
