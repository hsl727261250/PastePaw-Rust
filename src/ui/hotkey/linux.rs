//! Ubuntu 26.04+ GNOME Wayland global `<Super>v` hotkey backend.
//!
//! Registers `<Super>v` via `org.pastepaw.ShellHelper.Hotkey.RegisterHotkey`
//! (with `steal_system_binding = true`) and subscribes to `HotkeyActivated(accelerator)`.

use std::thread;

use async_channel::Sender;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;

use super::HotkeyEvent;

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const HOTKEY_INTERFACE: &str = "org.pastepaw.ShellHelper.Hotkey";
const SIGNAL_HOTKEY_ACTIVATED: &str = "HotkeyActivated";
const HOTKEY_ACCELERATOR: &str = "<Super>v";

#[derive(Clone, Default)]
pub(super) struct Handle;

impl Handle {
    pub(super) fn repair(&self) {
        let _ = thread::Builder::new()
            .name("pastepaw-hotkey-repair".into())
            .spawn(register_hotkey);
    }

    pub(super) fn release(&self) {}
}

fn register_hotkey_on(conn: &Connection) {
    match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(HOTKEY_INTERFACE),
        "RegisterHotkey",
        &(HOTKEY_ACCELERATOR, true),
    ) {
        Ok(_) => tracing::info!(accelerator = HOTKEY_ACCELERATOR, "global hotkey registered"),
        Err(err) => tracing::error!(accelerator = HOTKEY_ACCELERATOR, error = %err, "Hotkey.RegisterHotkey failed"),
    }
}

fn register_hotkey() {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            tracing::error!(error = %err, "failed to connect to session D-Bus for hotkey repair");
            return;
        }
    };
    register_hotkey_on(&conn);
}

fn run_listener(tx: Sender<HotkeyEvent>) {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            tracing::error!(error = %err, "failed to connect to session D-Bus for hotkey");
            return;
        }
    };

    let hotkey_rule = match (|| -> zbus::Result<MatchRule<'static>> {
        Ok(MatchRule::builder()
            .msg_type(MessageType::Signal)
            .path(OBJECT_PATH)?
            .interface(HOTKEY_INTERFACE)?
            .member(SIGNAL_HOTKEY_ACTIVATED)?
            .build())
    })() {
        Ok(rule) => rule,
        Err(err) => {
            tracing::error!(error = %err, "invalid HotkeyActivated match rule");
            return;
        }
    };

    let hotkey_iter = match MessageIterator::for_match_rule(hotkey_rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            tracing::error!(error = %err, "failed to subscribe to HotkeyActivated");
            return;
        }
    };

    tracing::info!(accelerator = HOTKEY_ACCELERATOR, "Linux hotkey listener started");
    register_hotkey_on(&conn);

    for message in hotkey_iter {
        let message = match message {
            Ok(msg) => msg,
            Err(err) => {
                tracing::error!(error = %err, "hotkey D-Bus stream error");
                break;
            }
        };
        let Ok(accelerator) = message.body().deserialize::<String>() else {
            continue;
        };
        if !accelerator.eq_ignore_ascii_case(HOTKEY_ACCELERATOR) {
            continue;
        }
        tracing::debug!(accelerator = %accelerator, "global hotkey activated");
        if tx.try_send(HotkeyEvent::ToggleHistory).is_err() && tx.is_closed() {
            break;
        }
    }
    tracing::debug!("Linux hotkey listener exited");
}

pub(super) fn start(tx: Sender<HotkeyEvent>) -> Handle {
    let _ = thread::Builder::new()
        .name("pastepaw-hotkey".into())
        .spawn(move || run_listener(tx));
    Handle
}
