use std::time::{Duration, Instant};

use formremote_proto::{clean_label, limits, Cursor, CursorShape, Display, Error, Result};
use memmap2::{Mmap, MmapOptions};
use x11rb::connection::Connection;
use x11rb::protocol::damage::{self, ConnectionExt as _, ReportLevel};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xfixes::{ConnectionExt as _, CursorNotifyMask};
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, ImageOrder, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::NONE;

use crate::{compress_cursor, Capture, Picture};

/// How long a still screen goes unread when the server reports changes.
const LONGEST_REST: Duration = Duration::from_secs(1);

pub fn open() -> Result<Box<dyn Capture>> {
    let (connection, screen) = x11rb::connect(None)
        .map_err(|error| Error::System(format!("There is no X11 screen to share: {error}")))?;
    Ok(Box::new(X11::new(connection, screen)?))
}

struct Shared {
    segment: u32,
    map: Mmap,
}

struct X11 {
    connection: RustConnection,
    root: Window,
    display: Display,
    shared: Option<Shared>,
    can_share: bool,
    damage: Option<damage::Damage>,
    changed: bool,
    read_at: Option<Instant>,
    new_shape: bool,
}

impl X11 {
    fn new(connection: RustConnection, screen: usize) -> Result<Self> {
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let depth = setup.roots[screen].root_depth;
        let format = setup.pixmap_formats.iter().find(|format| format.depth == depth);
        let plain = format.is_some_and(|format| format.bits_per_pixel == 32 && format.scanline_pad == 32);
        if !plain || !matches!(depth, 24 | 32) || setup.image_byte_order != ImageOrder::LSB_FIRST {
            return Err(Error::NotDone(format!("This X11 screen has {depth} bit colour; 24 bit is needed.")));
        }
        connection.xfixes_query_version(5, 0).map_err(Error::system)?.reply().map_err(|_| missing("XFIXES"))?;
        connection.randr_query_version(1, 5).map_err(Error::system)?.reply().map_err(|_| missing("RANDR"))?;
        connection
            .xfixes_select_cursor_input(root, CursorNotifyMask::DISPLAY_CURSOR)
            .map_err(Error::system)?
            .check()
            .map_err(Error::system)?;
        let can_share = connection.shm_query_version().ok().and_then(|cookie| cookie.reply().ok()).is_some_and(|version| {
            (version.major_version, version.minor_version) >= (1, 2)
        });
        let damage = watch(&connection, root);
        let display = Display { index: 0, name: String::new(), x: 0, y: 0, width: 1, height: 1, primary: true };
        let mut this = X11 {
            connection,
            root,
            display,
            shared: None,
            can_share,
            damage,
            changed: true,
            read_at: None,
            new_shape: true,
        };
        this.display = this.displays()?.swap_remove(0);
        Ok(this)
    }

    fn events(&mut self) -> Result<()> {
        while let Some(event) = self.connection.poll_for_event().map_err(Error::system)? {
            match event {
                Event::DamageNotify(_) => self.changed = true,
                Event::XfixesCursorNotify(_) => self.new_shape = true,
                _ => {}
            }
        }
        Ok(())
    }

    fn root_size(&self) -> Result<(u32, u32)> {
        let size = self.connection.get_geometry(self.root).map_err(Error::system)?.reply().map_err(Error::system)?;
        Ok((size.width.into(), size.height.into()))
    }

    fn segment(&mut self, bytes: usize) -> Option<&Shared> {
        if !self.can_share {
            return None;
        }
        if self.shared.as_ref().is_some_and(|shared| shared.map.len() >= bytes) {
            return self.shared.as_ref();
        }
        self.drop_segment();
        self.shared = self.new_segment(bytes);
        self.can_share = self.shared.is_some();
        self.shared.as_ref()
    }

    fn new_segment(&self, bytes: usize) -> Option<Shared> {
        let segment = self.connection.generate_id().ok()?;
        let reply = self.connection.shm_create_segment(segment, bytes as u32, false).ok()?.reply().ok()?;
        let file = std::fs::File::from(reply.shm_fd);
        // SAFETY: the X server made this segment for this connection and gave
        // out no other handle to it. The server writes only while this thread
        // waits for the reply to GetImage, and the map is read only after it.
        let map = unsafe { MmapOptions::new().len(bytes).map(&file) }.ok()?;
        Some(Shared { segment, map })
    }

    fn drop_segment(&mut self) {
        if let Some(shared) = self.shared.take() {
            let _ = self.connection.shm_detach(shared.segment);
        }
    }

    fn read(&mut self, into: &mut Picture) -> Result<()> {
        let Display { x, y, width, height, .. } = self.display;
        let bytes = width as usize * height as usize * Picture::BYTES;
        let (x, y, w, h) = (x as i16, y as i16, width as u16, height as u16);
        let root = self.root;
        into.width = width;
        into.height = height;
        into.pixels.clear();
        if let Some(segment) = self.segment(bytes).map(|shared| shared.segment) {
            let format = u8::from(ImageFormat::Z_PIXMAP);
            self.connection
                .shm_get_image(root, x, y, w, h, !0, format, segment, 0)
                .map_err(Error::system)?
                .reply()
                .map_err(Error::system)?;
            if let Some(shared) = &self.shared {
                into.pixels.extend_from_slice(&shared.map[..bytes]);
            }
        } else {
            let image = self
                .connection
                .get_image(ImageFormat::Z_PIXMAP, root, x, y, w, h, !0)
                .map_err(Error::system)?
                .reply()
                .map_err(Error::system)?;
            into.pixels = image.data;
        }
        if into.pixels.len() < bytes {
            return Err(Error::System("The X11 server gave less of the screen than was asked for.".into()));
        }
        into.pixels.truncate(bytes);
        Ok(())
    }
}

fn missing(extension: &str) -> Error {
    Error::NotDone(format!("This X11 server has no {extension} extension, which sharing the screen needs."))
}

fn watch(connection: &RustConnection, root: Window) -> Option<damage::Damage> {
    connection.damage_query_version(1, 1).ok()?.reply().ok()?;
    let damage = connection.generate_id().ok()?;
    connection.damage_create(damage, root, ReportLevel::NON_EMPTY).ok()?.check().ok()?;
    Some(damage)
}

impl Capture for X11 {
    fn displays(&mut self) -> Result<Vec<Display>> {
        let (width, height) = self.root_size()?;
        let monitors = self
            .connection
            .randr_get_monitors(self.root, true)
            .map_err(Error::system)?
            .reply()
            .map(|reply| reply.monitors)
            .unwrap_or_default();
        let mut found = Vec::new();
        for monitor in monitors {
            let (x, y) = (i32::from(monitor.x), i32::from(monitor.y));
            let (w, h) = (u32::from(monitor.width), u32::from(monitor.height));
            if x < 0 || y < 0 || w == 0 || h == 0 || x as u32 + w > width || y as u32 + h > height {
                continue;
            }
            let name = self
                .connection
                .get_atom_name(monitor.name)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map(|reply| clean_label(&String::from_utf8_lossy(&reply.name)))
                .unwrap_or_default();
            found.push(Display { index: 0, name, x, y, width: w, height: h, primary: monitor.primary });
        }
        if found.is_empty() {
            found.push(Display { index: 0, name: String::new(), x: 0, y: 0, width, height, primary: true });
        }
        found.sort_by_key(|display| (!display.primary, display.x, display.y));
        found.truncate(limits::DISPLAYS);
        for (index, display) in found.iter_mut().enumerate() {
            display.index = index as u16;
        }
        Ok(found)
    }

    fn pick(&mut self, index: u16) -> Result<()> {
        let display = self.displays()?.into_iter().find(|display| display.index == index);
        self.display = display.ok_or_else(|| Error::System("That display is not on any more.".into()))?;
        self.changed = true;
        self.read_at = None;
        Ok(())
    }

    fn grab(&mut self, into: &mut Picture, whole: bool) -> Result<bool> {
        self.events()?;
        let rested = self.read_at.is_none_or(|at| at.elapsed() >= LONGEST_REST);
        if self.damage.is_some() && !self.changed && !whole && !rested {
            return Ok(false);
        }
        if rested || whole {
            let (width, height) = self.root_size()?;
            let display = &self.display;
            if display.x as u32 + display.width > width || display.y as u32 + display.height > height {
                self.display = self.displays()?.swap_remove(0);
            }
        }
        if let Some(damage) = self.damage {
            self.connection.damage_subtract(damage, NONE, NONE).map_err(Error::system)?;
        }
        self.changed = false;
        self.read(into)?;
        self.read_at = Some(Instant::now());
        Ok(true)
    }

    fn cursor(&mut self) -> Result<(Cursor, Option<CursorShape>)> {
        self.events()?;
        if self.new_shape {
            self.new_shape = false;
            let image =
                self.connection.xfixes_get_cursor_image().map_err(Error::system)?.reply().map_err(Error::system)?;
            let side = |value: u16| (1..=limits::CURSOR_SIDE).contains(&u32::from(value));
            let shape = if side(image.width) && side(image.height) {
                Some(compress_cursor(image.width, image.height, (image.xhot, image.yhot), &image.cursor_image)?)
            } else {
                None
            };
            return Ok((self.place(image.x, image.y), shape));
        }
        let at = self.connection.query_pointer(self.root).map_err(Error::system)?.reply().map_err(Error::system)?;
        Ok((self.place(at.root_x, at.root_y), None))
    }
}

impl X11 {
    fn place(&self, x: i16, y: i16) -> Cursor {
        let (x, y) = (i32::from(x) - self.display.x, i32::from(y) - self.display.y);
        let visible = x >= 0 && y >= 0 && x < self.display.width as i32 && y < self.display.height as i32;
        Cursor { x, y, visible }
    }
}

impl Drop for X11 {
    fn drop(&mut self) {
        self.drop_segment();
        let _ = self.connection.flush();
    }
}
