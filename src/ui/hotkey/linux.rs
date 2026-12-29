//! Ubuntu 26.04+ GNOME Wayland global `<Super>v` hotkey backend.
//!
//! Subscribes to `HotkeyActivated` from the `pastepaw-rust@local` GNOME Shell extension
//! over session D-Bus (`org.pastepaw.ShellHelper`). The extension exclusively grabs
//! `<Super>v` while enabled regardless of whether this process is running.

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

#[derive(Clone, Default)]
pub(super) struct Handle;

impl Handle {
    pub(super) fn repair(&self) {
        let _ = thread::Builder::new()
            .name("pastepaw-hotkey-repair".into())
            .spawn(repair_hotkey);
    }

    pub(super) fn release(&self) {}
}

fn is_service_absent(err: &zbus::Error) -> bool {
    let msg = err.to_string();
    msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner")
}

fn repair_hotkey() {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to connect to session D-Bus for hotkey repair: {err}");
            return;
        }
    };
    if let Err(err) = conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(INTERFACE),
        "RepairHotkey",
        &(),
    ) && !is_service_absent(&err)
    {
        eprintln!("pastepaw-rust: ShellHelper.RepairHotkey failed: {err}");
    }
}

fn run_listener(tx: Sender<HotkeyEvent>) {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to connect to session D-Bus for hotkey: {err}");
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

    let hotkey_iter = match MessageIterator::for_match_rule(hotkey_rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to subscribe to HotkeyActivated: {err}");
            return;
        }
    };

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
    let _ = thread::Builder::new()
        .name("pastepaw-hotkey".into())
        .spawn(move || run_listener(tx));
    Handle
}
