//! Blocking D-Bus client for the GNOME Shell 50 helper extension (`org.pastepaw.ShellHelper`).
//!
//! Registers PastePaw's bottom-dock rule on startup (`WindowDock.RegisterWindow`),
//! prepares panel opens (`WindowDock.PrepareOpen`), and restores focus (`Focus.RestoreFocus`).

use std::sync::{Mutex, OnceLock};

use gpui::{Bounds, Pixels, point, px, size};
use zbus::blocking::Connection;

use super::APP_ID;
use crate::ui::shared::layout;

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const WINDOW_DOCK_INTERFACE: &str = "org.pastepaw.ShellHelper.WindowDock";
const FOCUS_INTERFACE: &str = "org.pastepaw.ShellHelper.Focus";
const DOCK_EDGE_BOTTOM: &str = "bottom";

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
            tracing::error!(error = %err, "failed to connect to session D-Bus for window shell");
            None
        }
    }
}

fn log_call_error(method: &str, err: &zbus::Error) {
    tracing::error!(method, error = %err, "ShellHelper D-Bus call failed");
}

/// Register the bottom history panel geometry with `WindowDock`.
pub(super) fn register_panel() {
    let Some(conn) = session_connection() else {
        return;
    };
    let height = layout::PANEL_HEIGHT.round() as i32;
    match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(WINDOW_DOCK_INTERFACE),
        "RegisterWindow",
        &(APP_ID, height, DOCK_EDGE_BOTTOM),
    ) {
        Ok(_) => {
            tracing::info!(app_id = APP_ID, height, edge = DOCK_EDGE_BOTTOM, "registered bottom dock panel");
        }
        Err(err) => log_call_error("WindowDock.RegisterWindow", &err),
    }
}

/// Pre-register an upcoming history panel window by `(app_id, pid)`, capture previous focus,
/// and fetch the active monitor's logical work area `(x, y, width, height)`.
pub(super) fn prepare_open() -> Option<Bounds<Pixels>> {
    let conn = session_connection()?;
    let pid = std::process::id();
    let reply = match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(WINDOW_DOCK_INTERFACE),
        "PrepareOpen",
        &(APP_ID, pid),
    ) {
        Ok(reply) => reply,
        Err(err) => {
            log_call_error("WindowDock.PrepareOpen", &err);
            return None;
        }
    };
    let (x, y, width, height): (i32, i32, i32, i32) = match reply.body().deserialize() {
        Ok(rect) => rect,
        Err(err) => {
            tracing::error!(error = %err, "failed to decode WindowDock.PrepareOpen reply");
            return None;
        }
    };
    if width <= 0 || height <= 0 {
        tracing::warn!(x, y, width, height, "WindowDock.PrepareOpen returned invalid work area");
        return None;
    }
    tracing::debug!(x, y, width, height, "WindowDock.PrepareOpen returned work area");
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
    match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(FOCUS_INTERFACE),
        "RestoreFocus",
        &(),
    ) {
        Ok(_) => tracing::debug!("Focus.RestoreFocus requested"),
        Err(err) => log_call_error("Focus.RestoreFocus", &err),
    }
}
