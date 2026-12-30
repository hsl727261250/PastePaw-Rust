//! Ubuntu 26.04+ GNOME Wayland clipboard client and listener.
//!
//! Routes all clipboard reads, writes, and change monitoring through
//! `org.pastepaw.ShellHelper.Clipboard` (`ProtocolVersion == 1`).
//! Never falls back to GPUI's Wayland clipboard.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use async_channel::Sender;
use zbus::MatchRule;
use zbus::blocking::connection::Builder as ConnectionBuilder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;
use zbus::zvariant::{OwnedValue, Value};

use crate::core::clip::TimestampMs;

use super::{
    ClipboardEvent, ClipboardPayload, filter_text, normalize_source_app, parse_uri_list,
    select_capture_mime, select_text_read_mime, validate_image_png,
};

const BUS_NAME: &str = "org.pastepaw.ShellHelper";
const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const ROOT_INTERFACE: &str = "org.pastepaw.ShellHelper";
const CLIPBOARD_INTERFACE: &str = "org.pastepaw.ShellHelper.Clipboard";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const SIGNAL_CLIPBOARD_CHANGED: &str = "ClipboardChanged";
const CLIENT_ID: &str = "pastepaw-rust";
const EXPECTED_PROTOCOL_VERSION: u32 = 1;

const TEXT_MIME_UTF8: &str = "text/plain;charset=utf-8";
const IMAGE_MIME_PNG: &str = "image/png";

const TEXT_CALL_TIMEOUT: Duration = Duration::from_millis(250);
const IMAGE_CALL_TIMEOUT: Duration = Duration::from_secs(2);

type SelectionMeta = (u64, Vec<String>, String, u32, String, String);

fn cached_connection(
    slot: &'static OnceLock<Mutex<Option<Connection>>>,
    timeout: Duration,
) -> Option<Connection> {
    let mutex = slot.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(conn) = guard.as_ref() {
        return Some(conn.clone());
    }
    match ConnectionBuilder::session()
        .and_then(|builder| builder.method_timeout(timeout).build())
    {
        Ok(conn) => {
            *guard = Some(conn.clone());
            Some(conn)
        }
        Err(err) => {
            tracing::error!(error = %err, "failed to connect to session D-Bus for clipboard");
            None
        }
    }
}

fn quick_connection() -> Option<Connection> {
    static CONN: OnceLock<Mutex<Option<Connection>>> = OnceLock::new();
    cached_connection(&CONN, TEXT_CALL_TIMEOUT)
}

fn image_connection() -> Option<Connection> {
    static CONN: OnceLock<Mutex<Option<Connection>>> = OnceLock::new();
    cached_connection(&CONN, IMAGE_CALL_TIMEOUT)
}

fn is_stale_or_missing_mime(err: &zbus::Error) -> bool {
    let msg = err.to_string();
    msg.contains("StaleSelection") || msg.contains("MimeUnavailable")
}

/// Verify that `org.pastepaw.ShellHelper` is running and speaks `ProtocolVersion == 1`.
pub(super) fn check_protocol_version() -> Result<(), String> {
    let conn = ConnectionBuilder::session()
        .and_then(|builder| builder.method_timeout(Duration::from_secs(2)).build())
        .map_err(|err| format!("Failed to connect to session D-Bus: {err}"))?;

    let reply = conn
        .call_method(
            Some(BUS_NAME),
            OBJECT_PATH,
            Some(PROPERTIES_INTERFACE),
            "Get",
            &(ROOT_INTERFACE, "ProtocolVersion"),
        )
        .map_err(|err| {
            let msg = err.to_string();
            if msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner") {
                "Enable the pastepaw-rust@local GNOME Shell extension (log out and back in once after installing or updating it).".to_string()
            } else if msg.contains("UnknownProperty") || msg.contains("UnknownInterface") {
                format!(
                    "Installed pastepaw-rust@local extension is outdated (expected ProtocolVersion {EXPECTED_PROTOCOL_VERSION}). Update it and log out and back in."
                )
            } else {
                format!("ShellHelper version check failed: {err}")
            }
        })?;

    let value: OwnedValue = reply
        .body()
        .deserialize()
        .map_err(|err| format!("Failed to decode ProtocolVersion: {err}"))?;
    let version = u32::try_from(&value)
        .map_err(|err| format!("Invalid ProtocolVersion value: {err}"))?;

    if version != EXPECTED_PROTOCOL_VERSION {
        return Err(format!(
            "pastepaw-rust@local protocol mismatch (found {version}, expected {EXPECTED_PROTOCOL_VERSION}). Update the extension and log out and back in."
        ));
    }

    tracing::debug!(version, "verified ShellHelper ProtocolVersion");
    Ok(())
}

fn set_content(conn: &Connection, mime: &str, data: &[u8]) -> bool {
    let mut options: HashMap<&str, Value<'_>> = HashMap::with_capacity(1);
    options.insert("client_id", Value::from(CLIENT_ID));

    match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(CLIPBOARD_INTERFACE),
        "SetContent",
        &(mime, data, options),
    ) {
        Ok(reply) => match reply.body().deserialize::<u64>() {
            Ok(seq) => {
                tracing::debug!(seq, mime, bytes = data.len(), "Clipboard.SetContent succeeded");
                true
            }
            Err(err) => {
                tracing::error!(mime, error = %err, "failed to decode Clipboard.SetContent reply");
                false
            }
        },
        Err(err) => {
            tracing::error!(mime, bytes = data.len(), error = %err, "Clipboard.SetContent failed");
            false
        }
    }
}

pub(super) fn write_text(text: &str) -> bool {
    let Some(conn) = quick_connection() else {
        return false;
    };
    set_content(&conn, TEXT_MIME_UTF8, text.as_bytes())
}

pub(super) fn write_image_png(bytes: &[u8]) -> bool {
    let Some(conn) = image_connection() else {
        return false;
    };
    set_content(&conn, IMAGE_MIME_PNG, bytes)
}

fn read_selection_bytes(conn: &Connection, seq: u64, mime: &str) -> Option<Vec<u8>> {
    let reply = match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(CLIPBOARD_INTERFACE),
        "Read",
        &(seq, mime),
    ) {
        Ok(reply) => reply,
        Err(err) => {
            if is_stale_or_missing_mime(&err) {
                tracing::debug!(seq, mime, error = %err, "Clipboard.Read skipped stale or missing mime");
            } else {
                tracing::error!(seq, mime, error = %err, "Clipboard.Read failed");
            }
            return None;
        }
    };

    match reply.body().deserialize::<Vec<u8>>() {
        Ok(bytes) => {
            tracing::debug!(seq, mime, bytes = bytes.len(), "Clipboard.Read succeeded");
            Some(bytes)
        }
        Err(err) => {
            tracing::error!(seq, mime, error = %err, "failed to decode Clipboard.Read reply");
            None
        }
    }
}

pub(super) fn read_text() -> Option<String> {
    let conn = quick_connection()?;
    let reply = match conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(CLIPBOARD_INTERFACE),
        "GetCurrent",
        &(),
    ) {
        Ok(reply) => reply,
        Err(err) => {
            tracing::error!(error = %err, "Clipboard.GetCurrent failed");
            return None;
        }
    };

    let (seq, mime_types, _source_app, _source_pid, _owner_client, _tag): SelectionMeta =
        match reply.body().deserialize() {
            Ok(meta) => meta,
            Err(err) => {
                tracing::error!(error = %err, "failed to decode Clipboard.GetCurrent reply");
                return None;
            }
        };
    if seq == 0 {
        tracing::debug!("Clipboard.GetCurrent returned empty selection");
        return None;
    }

    let mime = select_text_read_mime(&mime_types)?;
    let bytes = read_selection_bytes(&conn, seq, mime)?;
    let raw = String::from_utf8(bytes).ok()?;
    let result = if mime == "text/uri-list" {
        parse_uri_list(&raw)
    } else {
        Some(raw)
    };
    tracing::debug!(
        seq,
        mime,
        bytes = result.as_ref().map_or(0, String::len),
        "read clipboard text"
    );
    result
}

fn process_signal(
    conn: &Connection,
    seq: u64,
    mime_types: Vec<String>,
    source_app: String,
    owner_client: String,
) -> Option<ClipboardEvent> {
    if seq == 0 {
        tracing::debug!("ignoring empty ClipboardChanged signal");
        return None;
    }
    if owner_client == CLIENT_ID {
        tracing::debug!(seq, "suppressing self-paste ClipboardChanged signal");
        return None;
    }

    let Some((mime, kind)) = select_capture_mime(&mime_types) else {
        tracing::debug!(seq, mimes = ?mime_types, "skipping ClipboardChanged with unsupported mime types");
        return None;
    };
    let data = read_selection_bytes(conn, seq, mime)?;
    let bytes = data.len();

    let payload = match kind {
        "image" => ClipboardPayload::ImagePng(validate_image_png(data)?),
        "uri_list" => {
            let raw = match String::from_utf8(data) {
                Ok(raw) => raw,
                Err(err) => {
                    tracing::debug!(seq, mime, error = %err, "skipping non-UTF-8 uri-list clipboard payload");
                    return None;
                }
            };
            ClipboardPayload::Text(parse_uri_list(&raw)?)
        }
        "text" => {
            let raw = match String::from_utf8(data) {
                Ok(raw) => raw,
                Err(err) => {
                    tracing::debug!(seq, mime, error = %err, "skipping non-UTF-8 text clipboard payload");
                    return None;
                }
            };
            ClipboardPayload::Text(filter_text(raw)?)
        }
        _ => return None,
    };

    let source_app = normalize_source_app(&source_app);
    tracing::debug!(seq, mime, kind, bytes, source_app = %source_app, "accepted ClipboardChanged event");
    Some(ClipboardEvent {
        payload,
        source_app,
        created_at: TimestampMs::now(),
    })
}

fn run_listener(tx: Sender<ClipboardEvent>) {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            tracing::error!(error = %err, "failed to connect to session D-Bus for clipboard");
            return;
        }
    };

    let read_conn = match ConnectionBuilder::session()
        .and_then(|builder| builder.method_timeout(IMAGE_CALL_TIMEOUT).build())
    {
        Ok(conn) => conn,
        Err(err) => {
            tracing::error!(error = %err, "failed to open clipboard reader D-Bus connection");
            return;
        }
    };

    let rule = match (|| -> zbus::Result<MatchRule<'static>> {
        Ok(MatchRule::builder()
            .msg_type(MessageType::Signal)
            .path(OBJECT_PATH)?
            .interface(CLIPBOARD_INTERFACE)?
            .member(SIGNAL_CLIPBOARD_CHANGED)?
            .build())
    })() {
        Ok(rule) => rule,
        Err(err) => {
            tracing::error!(error = %err, "invalid ClipboardChanged match rule");
            return;
        }
    };

    let iter = match MessageIterator::for_match_rule(rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            tracing::error!(error = %err, "failed to subscribe to ClipboardChanged");
            return;
        }
    };

    tracing::info!("Linux clipboard listener started");

    for message in iter {
        let message = match message {
            Ok(msg) => msg,
            Err(err) => {
                tracing::error!(error = %err, "clipboard D-Bus stream error");
                break;
            }
        };

        let (seq, mime_types, source_app, _source_pid, owner_client, _tag): SelectionMeta =
            match message.body().deserialize() {
                Ok(body) => body,
                Err(err) => {
                    tracing::error!(error = %err, "failed to decode ClipboardChanged signal");
                    continue;
                }
            };

        if let Some(event) = process_signal(&read_conn, seq, mime_types, source_app, owner_client)
            && tx.try_send(event).is_err()
            && tx.is_closed()
        {
            break;
        }
    }
    tracing::debug!("Linux clipboard listener exited");
}

pub(super) fn start(tx: Sender<ClipboardEvent>) {
    let _ = thread::Builder::new()
        .name("pastepaw-clipboard".into())
        .spawn(move || run_listener(tx));
}
