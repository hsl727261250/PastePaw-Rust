//! Ubuntu 26.04+ GNOME Wayland paste injection via `org.pastepaw.ShellHelper`.
//! The extension sends `Ctrl+Shift+V` to known terminals and `Shift+Insert` to other apps.
//!
//! Degrades quietly to a no-op when the optional `pastepaw-rust@local` GNOME Shell
//! extension is absent or disabled.

use std::sync::{Mutex, OnceLock};
use std::thread;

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
            eprintln!("pastepaw-rust: failed to connect to session D-Bus for paste: {err}");
            None
        }
    }
}

pub(super) fn send_paste() {
    let _ = thread::Builder::new()
        .name("pastepaw-paste".into())
        .spawn(|| {
            let Some(conn) = session_connection() else {
                return;
            };
            if let Err(err) = conn.call_method(
                Some(BUS_NAME),
                OBJECT_PATH,
                Some(INTERFACE),
                "SendPaste",
                &(),
            ) {
                let msg = err.to_string();
                if msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner") {
                    return;
                }
                eprintln!("pastepaw-rust: ShellHelper.SendPaste failed: {err}");
            }
        });
}
