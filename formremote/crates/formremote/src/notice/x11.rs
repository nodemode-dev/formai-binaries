use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use formremote_proto::{Error, Result};
use tokio::sync::mpsc;
use x11rb::connection::Connection;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, EventMask as InputMask, XIEventMask};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

use super::Halt;
use crate::hands::FarEscape;

const ESCAPE: u32 = 0xff1b;
const TIMES: usize = 3;
const WITHIN: Duration = Duration::from_millis(1500);
const TICK: Duration = Duration::from_millis(40);
const RAISE_EVERY: Duration = Duration::from_millis(250);
/// How long the session may take to end after the person here stopped it.
const PATIENCE: Duration = Duration::from_secs(3);
const EVERY_MASTER: u16 = 1;

const GROUND: u32 = 0x1b1d21;
const TEXT: u32 = 0xf2f3f5;
const SIGNAL: u32 = 0xe5484d;
const PAD: i16 = 14;
const EDGE: i16 = 16;
const BUTTON_WIDTH: u16 = 96;

const FONTS: [&str; 4] = [
    "-misc-fixed-medium-r-normal--18-*-*-*-*-*-iso10646-1",
    "-misc-fixed-medium-r-normal--*-*-*-*-*-*-iso10646-1",
    "9x15",
    "fixed",
];

pub struct Notice {
    connection: RustConnection,
    root: Window,
    size: (u16, u16),
    font: Font,
    escape: Vec<u8>,
    /// The keyboards that programs type on.
    fed: Vec<u16>,
}

pub struct Shown {
    say: Sender<String>,
}

impl Shown {
    pub fn say(&self, line: String) {
        let _ = self.say.send(line);
    }
}

impl Notice {
    pub fn open() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None).map_err(Error::system)?;
        let screen = &connection.setup().roots[screen];
        let (root, size) = (screen.root, (screen.width_in_pixels, screen.height_in_pixels));
        let version = connection.xinput_xi_query_version(2, 0).map_err(Error::system)?.reply();
        if version.is_err() {
            return Err(Error::NotDone(
                "This X11 server cannot tell when Esc is pressed, so a session could not be stopped from the keyboard.".into(),
            ));
        }
        let mask = XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE;
        connection
            .xinput_xi_select_events(root, &[InputMask { deviceid: EVERY_MASTER, mask: vec![mask] }])
            .map_err(Error::system)?
            .check()
            .map_err(Error::system)?;
        let font = connection.generate_id().map_err(Error::system)?;
        let opened = FONTS.iter().any(|name| {
            connection.open_font(font, name.as_bytes()).ok().is_some_and(|cookie| cookie.check().is_ok())
        });
        if !opened {
            return Err(Error::NotDone("This X11 server has no font for the notice.".into()));
        }
        let escape = escape_keys(&connection)?;
        let devices =
            connection.xinput_xi_query_device(Device::ALL).map_err(Error::system)?.reply().map_err(Error::system)?;
        let fed = devices.infos.iter().filter(|device| device.name.ends_with(b"XTEST keyboard"));
        let fed = fed.map(|device| device.deviceid).collect();
        Ok(Notice { connection, root, size, font, escape, fed })
    }

    pub fn show(self, who: &str, far: FarEscape, halt: mpsc::Sender<Halt>) -> Result<Shown> {
        let (say, said) = channel();
        let (ready, wait) = channel();
        let who = who.to_string();
        std::thread::spawn(move || {
            let mut board = match Board::new(self, who, far) {
                Ok(board) => {
                    let _ = ready.send(Ok(()));
                    board
                }
                Err(error) => {
                    let _ = ready.send(Err(error));
                    return;
                }
            };
            let how = board.run(&said).unwrap_or(Some(Halt::Gone));
            let halted = how.is_some_and(|how| halt.blocking_send(how).is_ok());
            board.close();
            if halted {
                std::thread::sleep(PATIENCE);
                std::process::exit(1);
            }
        });
        match wait.recv_timeout(Duration::from_secs(5)) {
            Ok(result) => result.map(|()| Shown { say }),
            Err(_) => Err(Error::System("The notice did not come on the screen.".into())),
        }
    }
}

fn escape_keys(connection: &RustConnection) -> Result<Vec<u8>> {
    let setup = connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = connection
        .get_keyboard_mapping(first, last - first + 1)
        .map_err(Error::system)?
        .reply()
        .map_err(Error::system)?;
    let per_key = usize::from(map.keysyms_per_keycode).max(1);
    let keys: Vec<u8> = map
        .keysyms
        .chunks(per_key)
        .zip(first..=last)
        .filter(|(symbols, _)| symbols.contains(&ESCAPE))
        .map(|(_, key)| key)
        .collect();
    if keys.is_empty() {
        return Err(Error::NotDone("This keyboard has no Esc key, which must be able to end a session.".into()));
    }
    Ok(keys)
}

fn wide(text: &str) -> Vec<Char2b> {
    text.chars()
        .take(120)
        .map(|c| u16::try_from(u32::from(c)).unwrap_or(u16::from(b'?')).to_be_bytes())
        .map(|[byte1, byte2]| Char2b { byte1, byte2 })
        .collect()
}

struct Board {
    x: Notice,
    window: Window,
    gc: Gcontext,
    width: u16,
    height: u16,
    line: i16,
    lines: [String; 3],
    far: FarEscape,
    presses: Vec<Instant>,
    down: bool,
    raised: Instant,
    drag: Option<(i16, i16)>,
}

impl Board {
    fn new(x: Notice, who: String, far: FarEscape) -> Result<Self> {
        let info = x.connection.query_font(x.font).map_err(Error::system)?.reply().map_err(Error::system)?;
        let line = info.font_ascent + info.font_descent + 6;
        let height = (line * 3 + PAD * 2) as u16;
        let window = x.connection.generate_id().map_err(Error::system)?;
        let gc = x.connection.generate_id().map_err(Error::system)?;
        let look = CreateWindowAux::new().background_pixel(GROUND).border_pixel(SIGNAL).override_redirect(1).event_mask(
            EventMask::EXPOSURE
                | EventMask::BUTTON_PRESS
                | EventMask::BUTTON_RELEASE
                | EventMask::BUTTON1_MOTION
                | EventMask::STRUCTURE_NOTIFY,
        );
        let lines = [
            format!("{who} is connected to this computer"),
            String::new(),
            format!("Stop, or press Esc {TIMES} times, ends it at once"),
        ];
        let mut board = Board {
            x,
            window,
            gc,
            width: 0,
            height,
            line,
            lines,
            far,
            presses: Vec::new(),
            down: false,
            raised: Instant::now(),
            drag: None,
        };
        board.width = board.fit()?;
        let (left, top) = board.corner();
        let connection = &board.x.connection;
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                board.x.root,
                left,
                top,
                board.width,
                height,
                2,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &look,
            )
            .map_err(Error::system)?
            .check()
            .map_err(Error::system)?;
        connection
            .change_property8(PropMode::REPLACE, window, AtomEnum::WM_NAME, AtomEnum::STRING, b"formremote")
            .map_err(Error::system)?;
        connection
            .create_gc(gc, window, &CreateGCAux::new().font(board.x.font).foreground(TEXT).background(GROUND))
            .map_err(Error::system)?;
        connection.map_window(window).map_err(Error::system)?.check().map_err(Error::system)?;
        board.raise()?;
        board.draw()?;
        let mapped = board.x.connection.get_window_attributes(window).map_err(Error::system)?.reply();
        match mapped {
            Ok(attributes) if attributes.map_state == MapState::VIEWABLE => Ok(board),
            _ => Err(Error::System("The notice did not come on the screen.".into())),
        }
    }

    fn corner(&self) -> (i16, i16) {
        let place = |whole: u16, part: u16| (i32::from(whole) - i32::from(part) - i32::from(EDGE)).max(0) as i16;
        (place(self.x.size.0, self.width), place(self.x.size.1, self.height))
    }

    fn length(&self, text: &str) -> Result<i16> {
        let extents = self.x.connection.query_text_extents(self.x.font, &wide(text)).map_err(Error::system)?;
        Ok(extents.reply().map_err(Error::system)?.overall_width.clamp(0, 4000) as i16)
    }

    fn fit(&self) -> Result<u16> {
        let mut longest = 0;
        for line in &self.lines {
            longest = longest.max(self.length(line)?);
        }
        let least = PAD as u16 * 3 + BUTTON_WIDTH;
        Ok((longest as u16 + least).min(self.x.size.0.saturating_sub(2 * EDGE as u16)).max(least))
    }

    /// Puts the notice into its corner, at its own size and on top.
    fn settle(&mut self) -> Result<()> {
        self.width = self.fit()?;
        let (left, top) = self.corner();
        let place = ConfigureWindowAux::new()
            .x(i32::from(left))
            .y(i32::from(top))
            .width(u32::from(self.width))
            .height(u32::from(self.height))
            .stack_mode(StackMode::ABOVE);
        self.x.connection.configure_window(self.window, &place).map_err(Error::system)?;
        self.draw()
    }

    /// Looks where the notice is. A compositor never reports that a window is
    /// covered, and a screen that became smaller leaves the notice outside.
    fn keep(&mut self) -> Result<()> {
        self.raised = Instant::now();
        let connection = &self.x.connection;
        let root = connection.get_geometry(self.x.root).map_err(Error::system)?;
        let own = connection.get_geometry(self.window).map_err(Error::system)?;
        let tree = connection.query_tree(self.x.root).map_err(Error::system)?;
        let root = root.reply().map_err(Error::system)?;
        let own = own.reply().map_err(Error::system)?;
        let tree = tree.reply().map_err(Error::system)?;
        let size = (root.width, root.height);
        let inside = |at: i16, part: u16, whole: u16| at >= 0 && i32::from(at) + i32::from(part) <= i32::from(whole);
        let whole = (own.width, own.height) == (self.width, self.height)
            && inside(own.x, own.width, size.0)
            && inside(own.y, own.height, size.1);
        if size != self.x.size || !whole {
            self.x.size = size;
            return self.settle();
        }
        if tree.children.last() != Some(&self.window) {
            return self.raise();
        }
        Ok(())
    }

    fn draw(&self) -> Result<()> {
        let connection = &self.x.connection;
        let paint = |colour| connection.change_gc(self.gc, &ChangeGCAux::new().foreground(colour));
        connection.clear_area(false, self.window, 0, 0, 0, 0).map_err(Error::system)?;
        paint(TEXT).map_err(Error::system)?;
        for (at, line) in self.lines.iter().enumerate() {
            let base = PAD + self.line * (at as i16 + 1) - 8;
            self.text(PAD, base, line, GROUND)?;
        }
        paint(SIGNAL).map_err(Error::system)?;
        let button = self.button();
        connection.poly_fill_rectangle(self.window, self.gc, &[button]).map_err(Error::system)?;
        paint(TEXT).map_err(Error::system)?;
        let left = button.x + (button.width as i16 - self.length("Stop")?) / 2;
        self.text(left, self.height as i16 / 2 + self.line / 2 - 8, "Stop", SIGNAL)?;
        connection.flush().map_err(Error::system)
    }

    fn text(&self, x: i16, y: i16, text: &str, ground: u32) -> Result<()> {
        let connection = &self.x.connection;
        connection.change_gc(self.gc, &ChangeGCAux::new().background(ground)).map_err(Error::system)?;
        connection.image_text16(self.window, self.gc, x, y, &wide(text)).map_err(Error::system)?;
        Ok(())
    }

    fn button(&self) -> Rectangle {
        Rectangle {
            x: self.width as i16 - PAD - BUTTON_WIDTH as i16,
            y: PAD,
            width: BUTTON_WIDTH,
            height: self.height - 2 * PAD as u16,
        }
    }

    fn raise(&mut self) -> Result<()> {
        self.raised = Instant::now();
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        self.x.connection.configure_window(self.window, &above).map_err(Error::system)?;
        self.x.connection.flush().map_err(Error::system)
    }

    fn run(&mut self, said: &Receiver<String>) -> Result<Option<Halt>> {
        loop {
            while let Some(event) = self.x.connection.poll_for_event().map_err(Error::system)? {
                if let Some(halt) = self.event(event)? {
                    return Ok(Some(halt));
                }
            }
            if self.raised.elapsed() >= RAISE_EVERY {
                self.keep()?;
            }
            match said.try_recv() {
                Ok(line) => {
                    self.lines[1] = line;
                    self.settle()?;
                }
                Err(TryRecvError::Empty) => std::thread::sleep(TICK),
                Err(TryRecvError::Disconnected) => return Ok(None),
            }
        }
    }

    fn event(&mut self, event: Event) -> Result<Option<Halt>> {
        match event {
            Event::Expose(_) => self.draw()?,
            Event::UnmapNotify(_) | Event::DestroyNotify(_) => return Ok(Some(Halt::Gone)),
            Event::MappingNotify(_) => self.x.escape = escape_keys(&self.x.connection)?,
            Event::ButtonPress(press) => {
                let button = self.button();
                if press.event_x >= button.x && press.event_y >= button.y {
                    return Ok(Some(Halt::Button));
                }
                self.drag = Some((press.event_x, press.event_y));
            }
            Event::ButtonRelease(_) => self.drag = None,
            Event::MotionNotify(motion) => {
                if let Some((x, y)) = self.drag {
                    let keep = |at: i16, off: i16, whole: u16, part: u16| {
                        i32::from(at - off).clamp(0, (i32::from(whole) - i32::from(part)).max(0))
                    };
                    let place = ConfigureWindowAux::new()
                        .x(keep(motion.root_x, x, self.x.size.0, self.width))
                        .y(keep(motion.root_y, y, self.x.size.1, self.height));
                    self.x.connection.configure_window(self.window, &place).map_err(Error::system)?;
                    self.x.connection.flush().map_err(Error::system)?;
                }
            }
            Event::XinputRawKeyRelease(key) if self.is_escape(key.detail) => self.down = false,
            Event::XinputRawKeyPress(key) if self.x.fed.contains(&key.sourceid) && self.far.is_recent() => {}
            Event::XinputRawKeyPress(key) if !self.is_escape(key.detail) => self.presses.clear(),
            Event::XinputRawKeyPress(_) if !self.down => {
                self.down = true;
                let now = Instant::now();
                self.presses.retain(|at| now.duration_since(*at) <= WITHIN);
                self.presses.push(now);
                if self.presses.len() >= TIMES {
                    return Ok(Some(Halt::Escape));
                }
            }
            _ => {}
        }
        Ok(None)
    }

    fn is_escape(&self, key: u32) -> bool {
        self.x.escape.iter().any(|escape| u32::from(*escape) == key)
    }

    fn close(self) {
        let _ = self.x.connection.destroy_window(self.window);
        let _ = self.x.connection.flush();
    }
}
