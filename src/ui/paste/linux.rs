//! Ubuntu 26.04+ GNOME Wayland paste injection via `org.pastepaw.ShellHelper.Input`.
//! Requests `mode = "auto"` (`Ctrl+Shift+V` for known terminals, `Shift+Insert` otherwise)
//! after a `40ms` settle delay following `RestoreFocus`.

use std::sync::{Mutex, OnceLock};
use std::thread;

use zbus::blocking::Connection;

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const INPUT_INTERFACE: &str = "org.pastepaw.ShellHelper.Input";
const PASTE_MODE_AUTO: &str = "auto";
const PASTE_DELAY_MS: u32 = 40;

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
            tracing::error!(error = %err, "failed to connect to session D-Bus for paste");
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
            tracing::info!(mode = PASTE_MODE_AUTO, delay_ms = PASTE_DELAY_MS, "sending paste via ShellHelper.Input");
            if let Err(err) = conn.call_method(
                Some(BUS_NAME),
                OBJECT_PATH,
                Some(INPUT_INTERFACE),
                "SendPaste",
                &(PASTE_MODE_AUTO, PASTE_DELAY_MS),
            ) {
                tracing::error!(error = %err, "Input.SendPaste failed");
            }
        });
}
