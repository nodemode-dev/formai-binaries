use std::net::{IpAddr, SocketAddr};

use formremote_session::is_private;

pub const HELP: &str = "\
formremote: help on another computer of the same private network

  formremote share [--address IP]... [--port PORT] [--name NAME] [--lines]
      Lets one person see this computer, once, while you are here. Shows a code
      to tell that person, and asks you before anything is seen, controlled or
      sent. A notice stays on the screen while somebody is connected. Press Esc
      three times, or Stop on the notice, to end it at once.

  formremote view ADDRESS[:PORT] [--name NAME] [--origin ORIGIN]... [--lines]
      Connects to a computer that shares. Asks for its code. The picture goes to
      a window that connects to the loopback address this prints.

  formremote check
      Says in JSON what this computer can do.

  --address IP   listen on this private address only; may be given again
  --port PORT    listen on this port; 47821 when free, else any free port
  --name NAME    what the other person sees; this computer's name by default
  --origin URL   let only a window of this origin connect; may be given again
  --lines        JSON lines on standard input and output, for a program

There is no unattended access, no start with the computer, no hidden mode and
no connection over the internet.";

#[derive(Debug, Default)]
pub struct Share {
    pub addresses: Vec<IpAddr>,
    pub port: Option<u16>,
    pub name: String,
    pub lines: bool,
}

#[derive(Debug)]
pub struct View {
    pub address: SocketAddr,
    pub name: String,
    pub origins: Vec<String>,
    pub lines: bool,
}

#[derive(Debug)]
pub enum Command {
    Share(Share),
    View(View),
    Check,
    Help,
    Version,
}

pub fn read(mut arguments: impl Iterator<Item = String>) -> Result<Command, String> {
    let verb = arguments.next().unwrap_or_else(|| "--help".into());
    let mut share = Share { name: gethostname::gethostname().to_string_lossy().into_owned(), ..Share::default() };
    let mut origins = Vec::new();
    let mut place = None;
    let (sharing, viewing) = (verb == "share", verb == "view");
    match verb.as_str() {
        "share" | "view" | "check" => {}
        "-h" | "--help" | "help" => return Ok(Command::Help),
        "-V" | "--version" | "version" => return Ok(Command::Version),
        other => return Err(format!("there is no command {other}")),
    }
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or(format!("{argument} needs a value"));
        match argument.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--lines" if sharing || viewing => share.lines = true,
            "--name" if sharing || viewing => share.name = value()?,
            "--address" if sharing => {
                let text = value()?;
                share.addresses.push(private(text.parse().map_err(|_| format!("{text} is not an address"))?)?);
            }
            "--port" if sharing => {
                let text = value()?;
                share.port = Some(text.parse().ok().filter(|port| *port > 0).ok_or(format!("{text} is not a port"))?);
            }
            "--origin" if viewing => origins.push(value()?),
            other if viewing && place.is_none() && !other.starts_with('-') => place = Some(socket(other)?),
            other => return Err(format!("{verb} does not know {other}")),
        }
    }
    Ok(match verb.as_str() {
        "share" => Command::Share(share),
        "check" => Command::Check,
        _ => Command::View(View {
            address: place.ok_or("view needs the address that the other computer shows")?,
            name: share.name,
            origins,
            lines: share.lines,
        }),
    })
}

fn private(ip: IpAddr) -> Result<IpAddr, String> {
    if is_private(ip) {
        Ok(ip)
    } else {
        Err(format!("{ip} is not on a private network; formremote does not work over the internet"))
    }
}

fn socket(text: &str) -> Result<SocketAddr, String> {
    let bare = text.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).unwrap_or(text);
    let address = match bare.parse::<IpAddr>() {
        Ok(ip) => SocketAddr::new(ip, crate::PORT),
        Err(_) => text.parse().map_err(|_| format!("{text} is not an address such as 192.168.1.20:{}", crate::PORT))?,
    };
    private(address.ip()).map(|_| address)
}
