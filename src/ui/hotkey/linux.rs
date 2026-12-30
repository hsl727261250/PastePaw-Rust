//! Ubuntu 26.04+ GNOME Wayland global `<Super>v` hotkey backend.
//!
//! Registers `<Super>v` via `org.pastepaw.ShellHelper.Hotkey.RegisterHotkey`
//! (with `steal_system_binding = true`), queries current state via `GetHotkeyStatus`,
//! and subscribes to `HotkeyActivated(accelerator)` and
//! `HotkeyStatusChanged(accelerator, status)`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use async_channel::Sender;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;

use super::{HotkeyEvent, HotkeyStatus, emit_status, parse_status_label};

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const HOTKEY_INTERFACE: &str = "org.pastepaw.ShellHelper.Hotkey";
const SIGNAL_HOTKEY_ACTIVATED: &str = "HotkeyActivated";
const SIGNAL_HOTKEY_STATUS_CHANGED: &str = "HotkeyStatusChanged";
const HOTKEY_ACCELERATOR: &str = "<Super>v";

#[derive(Clone)]
pub(super) struct Handle {
    tx: Sender<HotkeyEvent>,
    status: Arc<Mutex<HotkeyStatus>>,
    listener_alive: Arc<AtomicBool>,
}

impl Handle {
    pub(super) fn refresh_status(&self) {
        let tx = self.tx.clone();
        let status = self.status.clone();
        let _ = thread::Builder::new()
            .name("pastepaw-hotkey-status".into())
            .spawn(move || {
                let conn = match Connection::session() {
                    Ok(conn) => conn,
                    Err(err) => {
                        tracing::error!(error = %err, "failed to connect to session D-Bus for hotkey status");
                        emit_status(&tx, &status, HotkeyStatus::Failed);
                        return;
                    }
                };
                match query_status_on(&conn) {
                    Ok(next) => emit_status_preserving_repair(&tx, &status, next),
                    Err(err) => {
                        tracing::error!(accelerator = HOTKEY_ACCELERATOR, error = %err, "Hotkey.GetHotkeyStatus failed");
                        emit_status(&tx, &status, HotkeyStatus::Failed);
                    }
                }
            });
    }

    pub(super) fn repair(&self) {
        emit_status(&self.tx, &self.status, HotkeyStatus::Repairing);
        let tx = self.tx.clone();
        let status = self.status.clone();
        let listener_alive = self.listener_alive.clone();
        let _ = thread::Builder::new()
            .name("pastepaw-hotkey-repair".into())
            .spawn(move || {
                let conn = match Connection::session() {
                    Ok(conn) => conn,
                    Err(err) => {
                        tracing::error!(error = %err, "failed to connect to session D-Bus for hotkey repair");
                        emit_status(&tx, &status, HotkeyStatus::Failed);
                        return;
                    }
                };
                if !register_hotkey_on(&conn) {
                    emit_status(&tx, &status, HotkeyStatus::Failed);
                    return;
                }
                if !listener_alive.load(Ordering::Acquire) {
                    match query_status_on(&conn) {
                        Ok(next) => emit_status(&tx, &status, next),
                        Err(err) => {
                            tracing::error!(accelerator = HOTKEY_ACCELERATOR, error = %err, "Hotkey.GetHotkeyStatus failed after repair");
                            emit_status(&tx, &status, HotkeyStatus::Failed);
                        }
                    }
                }
            });
    }

    pub(super) fn release(&self) {}
}

fn emit_status_preserving_repair(
    tx: &Sender<HotkeyEvent>,
    slot: &Mutex<HotkeyStatus>,
    next: HotkeyStatus,
) {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if next == HotkeyStatus::Checking && *guard == HotkeyStatus::Repairing {
        return;
    }
    *guard = next;
    drop(guard);
    let _ = tx.try_send(HotkeyEvent::StatusChanged(next));
}

fn query_status_on(conn: &Connection) -> zbus::Result<HotkeyStatus> {
    let reply = conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(HOTKEY_INTERFACE),
        "GetHotkeyStatus",
        &(HOTKEY_ACCELERATOR,),
    )?;
    let raw: String = reply.body().deserialize()?;
    Ok(parse_status_label(&raw))
}

fn register_hotkey_on(conn: &Connection) -> bool {
    match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(HOTKEY_INTERFACE),
        "RegisterHotkey",
        &(HOTKEY_ACCELERATOR, true),
    ) {
        Ok(_) => {
            tracing::info!(accelerator = HOTKEY_ACCELERATOR, "global hotkey registered");
            true
        }
        Err(err) => {
            tracing::error!(accelerator = HOTKEY_ACCELERATOR, error = %err, "Hotkey.RegisterHotkey failed");
            false
        }
    }
}

fn run_listener(
    tx: Sender<HotkeyEvent>,
    status: Arc<Mutex<HotkeyStatus>>,
    listener_alive: Arc<AtomicBool>,
) {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            tracing::error!(error = %err, "failed to connect to session D-Bus for hotkey");
            emit_status(&tx, &status, HotkeyStatus::Failed);
            return;
        }
    };

    let hotkey_rule = match (|| -> zbus::Result<MatchRule<'static>> {
        Ok(MatchRule::builder()
            .msg_type(MessageType::Signal)
            .path(OBJECT_PATH)?
            .interface(HOTKEY_INTERFACE)?
            .build())
    })() {
        Ok(rule) => rule,
        Err(err) => {
            tracing::error!(error = %err, "invalid Hotkey match rule");
            emit_status(&tx, &status, HotkeyStatus::Failed);
            return;
        }
    };

    let hotkey_iter = match MessageIterator::for_match_rule(hotkey_rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            tracing::error!(error = %err, "failed to subscribe to Hotkey signals");
            emit_status(&tx, &status, HotkeyStatus::Failed);
            return;
        }
    };

    listener_alive.store(true, Ordering::Release);
    tracing::info!(accelerator = HOTKEY_ACCELERATOR, "Linux hotkey listener started");
    if !register_hotkey_on(&conn) {
        emit_status(&tx, &status, HotkeyStatus::Failed);
    }

    for message in hotkey_iter {
        let message = match message {
            Ok(msg) => msg,
            Err(err) => {
                tracing::error!(error = %err, "hotkey D-Bus stream error");
                emit_status(&tx, &status, HotkeyStatus::Failed);
                break;
            }
        };
        let header = message.header();
        let Some(member) = header.member() else {
            continue;
        };
        match member.as_str() {
            SIGNAL_HOTKEY_ACTIVATED => {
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
            SIGNAL_HOTKEY_STATUS_CHANGED => {
                let Ok((accelerator, raw_status)) =
                    message.body().deserialize::<(String, String)>()
                else {
                    continue;
                };
                if !accelerator.eq_ignore_ascii_case(HOTKEY_ACCELERATOR) {
                    continue;
                }
                let next = parse_status_label(&raw_status);
                tracing::debug!(accelerator = %accelerator, ?next, "global hotkey status changed");
                emit_status_preserving_repair(&tx, &status, next);
            }
            _ => {}
        }
    }

    listener_alive.store(false, Ordering::Release);
    tracing::debug!("Linux hotkey listener exited");
}

pub(super) fn start(tx: Sender<HotkeyEvent>, status: Arc<Mutex<HotkeyStatus>>) -> Handle {
    let listener_alive = Arc::new(AtomicBool::new(false));
    let handle = Handle {
        tx: tx.clone(),
        status: status.clone(),
        listener_alive: listener_alive.clone(),
    };
    let _ = thread::Builder::new()
        .name("pastepaw-hotkey".into())
        .spawn(move || run_listener(tx, status, listener_alive));
    handle
}
