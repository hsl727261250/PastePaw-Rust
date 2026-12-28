//! Blocking D-Bus client for the GNOME Shell 50 helper extension (`org.pastepaw.ShellHelper`).
//!
//! All calls degrade cleanly to `None` / no-op when the extension is absent or disabled,
//! letting the window shell fall back to plain GPUI `open_window` / `remove_window` behavior.

use std::sync::{Mutex, OnceLock};

use gpui::{Bounds, Pixels, point, px, size};
use zbus::blocking::Connection;

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const INTERFACE: &str = "org.pastepaw.ShellHelper";

fn session_connection() -> Option<Connection> {
    static CONN: OnceLock<Mutex<Option<Connection>>> = OnceLock::new();
    let mutex = CONN.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(conn) = guard.as_ref() {
        return Some(conn.clone());
    }
    match Connection::session() {
        Ok(conn) => {
            *guard = Some(conn.clone());
            Some(conn)
        }
        Err(err) => {
            eprintln!("pastepaw-rust: failed to connect to session D-Bus: {err}");
            None
        }
    }
}

fn log_call_error(method: &str, err: &zbus::Error) {
    let msg = err.to_string();
    // Stay quiet when the optional GNOME Shell helper extension is simply not running.
    if msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner") {
        return;
    }
    eprintln!("pastepaw-rust: ShellHelper.{method} failed: {err}");
}

/// Pre-register an upcoming history panel window by PID, capture previous focus,
/// and fetch the active monitor's logical work area `(x, y, width, height)`.
pub(super) fn prepare_open() -> Option<Bounds<Pixels>> {
    let conn = session_connection()?;
    let pid = std::process::id();
    let reply = match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(INTERFACE),
        "PrepareOpen",
        &(pid,),
    ) {
        Ok(reply) => reply,
        Err(err) => {
            log_call_error("PrepareOpen", &err);
            return None;
        }
    };
    let (x, y, width, height): (i32, i32, i32, i32) = match reply.body().deserialize() {
        Ok(rect) => rect,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to decode ShellHelper.PrepareOpen reply: {err}");
            return None;
        }
    };
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(Bounds::new(
        point(px(x as f32), px(y as f32)),
        size(px(width as f32), px(height as f32)),
    ))
}

/// Ask GNOME Shell to return focus to the window that was active before the panel opened.
pub(super) fn restore_focus() {
    let Some(conn) = session_connection() else {
        return;
    };
    if let Err(err) = conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(INTERFACE),
        "RestoreFocus",
        &(),
    ) {
        log_call_error("RestoreFocus", &err);
    }
}
