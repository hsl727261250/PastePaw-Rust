//! Ubuntu 26.04+ GNOME Wayland global `<Super>v` hotkey backend.
//!
//! Coordinates with the `pastepaw-rust@local` GNOME Shell extension over session D-Bus
//! (`org.pastepaw.ShellHelper`). If the extension is not installed/enabled, waits quietly
//! and automatically calls `AcquireHotkey` once it appears or restarts (e.g. after unlock).

use std::sync::{Arc, Mutex};
use std::thread;

use async_channel::Sender;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;

use super::HotkeyEvent;

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const INTERFACE: &str = "org.pastepaw.ShellHelper";
const SIGNAL_HOTKEY_ACTIVATED: &str = "HotkeyActivated";
const DBUS_SERVICE: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";
const DBUS_INTERFACE: &str = "org.freedesktop.DBus";
const SIGNAL_NAME_OWNER_CHANGED: &str = "NameOwnerChanged";

#[derive(Clone, Default)]
pub(super) struct Handle {
    conn: Arc<Mutex<Option<Connection>>>,
}

impl Handle {
    pub(super) fn repair(&self) {
        let conn = self
            .conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(conn) = conn else {
            return;
        };
        let _ = thread::Builder::new()
            .name("pastepaw-hotkey-repair".into())
            .spawn(move || {
                acquire_hotkey(&conn);
            });
    }

    pub(super) fn release(&self) {
        let conn = self
            .conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(conn) = conn else {
            return;
        };
        let _ = conn.call_method(
            Some(BUS_NAME),
            OBJECT_PATH,
            Some(INTERFACE),
            "ReleaseHotkey",
            &(),
        );
    }
}

fn is_service_absent(err: &zbus::Error) -> bool {
    let msg = err.to_string();
    msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner")
}

fn acquire_hotkey(conn: &Connection) {
    if let Err(err) = conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(INTERFACE),
        "AcquireHotkey",
        &(),
    ) && !is_service_absent(&err)
    {
        eprintln!("pastepaw-rust: ShellHelper.AcquireHotkey failed: {err}");
    }
}

fn run_listener(tx: Sender<HotkeyEvent>, shared_conn: Arc<Mutex<Option<Connection>>>) {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to connect to session D-Bus for hotkey: {err}");
            return;
        }
    };

    *shared_conn.lock().unwrap_or_else(|e| e.into_inner()) = Some(conn.clone());

    let owner_rule = match (|| -> zbus::Result<MatchRule<'static>> {
        Ok(MatchRule::builder()
            .msg_type(MessageType::Signal)
            .sender(DBUS_SERVICE)?
            .path(DBUS_PATH)?
            .interface(DBUS_INTERFACE)?
            .member(SIGNAL_NAME_OWNER_CHANGED)?
            .arg(0, BUS_NAME)?
            .build())
    })() {
        Ok(rule) => rule,
        Err(err) => {
            eprintln!("pastepaw-rust: invalid NameOwnerChanged match rule: {err}");
            return;
        }
    };

    let hotkey_rule = match (|| -> zbus::Result<MatchRule<'static>> {
        Ok(MatchRule::builder()
            .msg_type(MessageType::Signal)
            .path(OBJECT_PATH)?
            .interface(INTERFACE)?
            .member(SIGNAL_HOTKEY_ACTIVATED)?
            .build())
    })() {
        Ok(rule) => rule,
        Err(err) => {
            eprintln!("pastepaw-rust: invalid HotkeyActivated match rule: {err}");
            return;
        }
    };

    let owner_iter = match MessageIterator::for_match_rule(owner_rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to subscribe to NameOwnerChanged: {err}");
            return;
        }
    };

    let hotkey_iter = match MessageIterator::for_match_rule(hotkey_rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to subscribe to HotkeyActivated: {err}");
            return;
        }
    };

    // Acquire immediately if the GNOME Shell extension is already active.
    acquire_hotkey(&conn);

    // Watch for extension appearance / restart (including screen unlock).
    let conn_for_owner = conn.clone();
    let _ = thread::Builder::new()
        .name("pastepaw-hotkey-owner".into())
        .spawn(move || {
            for message in owner_iter {
                let Ok(message) = message else {
                    break;
                };
                let Ok((name, _old_owner, new_owner)) =
                    message.body().deserialize::<(String, String, String)>()
                else {
                    continue;
                };
                if name == BUS_NAME && !new_owner.is_empty() {
                    acquire_hotkey(&conn_for_owner);
                }
            }
        });

    for message in hotkey_iter {
        let Ok(_message) = message else {
            break;
        };
        if tx.try_send(HotkeyEvent::ToggleHistory).is_err() && tx.is_closed() {
            break;
        }
    }
}

pub(super) fn start(tx: Sender<HotkeyEvent>) -> Handle {
    let handle = Handle::default();
    let shared_conn = handle.conn.clone();
    let _ = thread::Builder::new()
        .name("pastepaw-hotkey".into())
        .spawn(move || run_listener(tx, shared_conn));
    handle
}
