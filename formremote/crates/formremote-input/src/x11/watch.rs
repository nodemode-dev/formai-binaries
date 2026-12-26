use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use formremote_proto::Result;
use x11rb::connection::Connection;
use x11rb::protocol::xinput::{ConnectionExt as _, Device, DeviceType, EventMask, KeyEventFlags, XIEventMask};
use x11rb::protocol::xproto::{
    ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask as CoreMask, Window, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{connect, failed, Keymap};
use crate::Local;

/// The devices XTEST feeds. Everything that does not come from one of them was
/// done by hand.
pub fn xtest_devices(conn: &RustConnection) -> Result<Vec<u16>> {
    let all = conn.xinput_xi_query_device(Device::ALL).map_err(failed)?.reply().map_err(failed)?;
    let fed = all.infos.iter().filter(|device| {
        matches!(device.type_, DeviceType::SLAVE_POINTER | DeviceType::SLAVE_KEYBOARD)
            && (device.name.ends_with(b"XTEST pointer") || device.name.ends_with(b"XTEST keyboard"))
    });
    Ok(fed.map(|device| device.deviceid).collect())
}

/// Listens to raw input, which arrives whichever window has the keyboard.
/// Reports that something was touched and whether it was Esc, nothing else.
pub fn start(local: mpsc::Sender<Local>) -> Result<(JoinHandle<()>, Window)> {
    let (conn, screen) = connect()?;
    let root = conn.setup().roots[screen].root;
    let mask = XIEventMask::RAW_KEY_PRESS
        | XIEventMask::RAW_BUTTON_PRESS
        | XIEventMask::RAW_MOTION
        | XIEventMask::RAW_TOUCH_BEGIN
        | XIEventMask::RAW_TOUCH_UPDATE;
    let masks = [
        EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![mask] },
        EventMask { deviceid: Device::ALL.into(), mask: vec![XIEventMask::HIERARCHY] },
    ];
    conn.xinput_xi_select_events(root, &masks).map_err(failed)?.check().map_err(failed)?;
    let bell = conn.generate_id().map_err(failed)?;
    let hidden = CreateWindowAux::new().override_redirect(1);
    conn.create_window(0, bell, root, -1, -1, 1, 1, 0, WindowClass::INPUT_ONLY, x11rb::COPY_FROM_PARENT, &hidden)
        .map_err(failed)?
        .check()
        .map_err(failed)?;
    let fed = xtest_devices(&conn)?;
    let escapes = Keymap::read(&conn)?.escapes();
    let watcher = thread::Builder::new()
        .name("formremote-watch".into())
        .spawn(move || {
            if listen(&conn, bell, fed, escapes, &local).is_err() {
                let _ = local.send(Local::Deaf);
            }
        })?;
    Ok((watcher, bell))
}

fn listen(
    conn: &RustConnection,
    bell: Window,
    mut fed: Vec<u16>,
    mut escapes: Vec<u8>,
    local: &mpsc::Sender<Local>,
) -> Result<()> {
    loop {
        let heard = match conn.wait_for_event().map_err(failed)? {
            Event::ClientMessage(message) if message.window == bell => return Ok(()),
            Event::MappingNotify(_) => {
                escapes = Keymap::read(conn)?.escapes();
                continue;
            }
            Event::XinputHierarchy(_) => {
                fed = xtest_devices(conn)?;
                continue;
            }
            Event::XinputRawKeyPress(key) if !fed.contains(&key.sourceid) => {
                if key.flags.contains(KeyEventFlags::KEY_REPEAT) {
                    Local::Other
                } else if escapes.iter().any(|code| u32::from(*code) == key.detail) {
                    Local::Escape
                } else {
                    Local::Other
                }
            }
            Event::XinputRawButtonPress(button) if !fed.contains(&button.sourceid) => Local::Other,
            Event::XinputRawMotion(motion) if !fed.contains(&motion.sourceid) => Local::Other,
            Event::XinputRawTouchBegin(touch) if !fed.contains(&touch.sourceid) => Local::Other,
            Event::XinputRawTouchUpdate(touch) if !fed.contains(&touch.sourceid) => Local::Other,
            _ => continue,
        };
        if local.send(heard).is_err() {
            return Ok(());
        }
    }
}

/// Wakes the watcher so that it ends.
pub fn ring(conn: &RustConnection, bell: Window) {
    let message = ClientMessageEvent::new(8, bell, x11rb::protocol::xproto::AtomEnum::STRING, [0u8; 20]);
    let _ = conn.send_event(false, bell, CoreMask::NO_EVENT, message);
    let _ = conn.sync();
}
