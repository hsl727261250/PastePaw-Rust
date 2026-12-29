//! Ubuntu 26.04+ GNOME Wayland clipboard listener.
//!
//! Subscribes to `ClipboardChanged(kind, data, source_app, is_self)` emitted by the
//! `pastepaw-rust@local` GNOME Shell extension (`Meta.Selection`, `SELECTION_CLIPBOARD` only).
//! Degrades quietly when the extension is absent or disabled.

use std::thread;

use async_channel::Sender;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;

use crate::core::clip::{ContentHash, TimestampMs};

use super::{
    ClipboardEvent, ClipboardPayload, consume_oldest_self_write, consume_self_write, filter_text,
    normalize_source_app, parse_uri_list, validate_image_png,
};

const OBJECT_PATH: &str = "/org/pastepaw/ShellHelper";
const INTERFACE: &str = "org.pastepaw.ShellHelper";
const SIGNAL_CLIPBOARD_CHANGED: &str = "ClipboardChanged";

fn is_service_absent(err: &zbus::Error) -> bool {
    let msg = err.to_string();
    msg.contains("ServiceUnknown") || msg.contains("NameHasNoOwner")
}

fn process_signal(kind: String, data: Vec<u8>, source_app: String, is_self: bool) -> Option<ClipboardEvent> {
    if is_self || kind == "self" {
        consume_oldest_self_write();
        return None;
    }

    let (payload, hash) = match kind.as_str() {
        "image" => {
            let png_bytes = validate_image_png(data)?;
            let hash = ContentHash::from_bytes(&png_bytes);
            (ClipboardPayload::ImagePng(png_bytes), hash)
        }
        "uri_list" => {
            let raw = String::from_utf8(data).ok()?;
            let text = parse_uri_list(&raw)?;
            let hash = ContentHash::from_bytes(text.as_bytes());
            (ClipboardPayload::Text(text), hash)
        }
        "text" => {
            let raw = String::from_utf8(data).ok()?;
            let text = filter_text(raw)?;
            let hash = ContentHash::from_bytes(text.as_bytes());
            (ClipboardPayload::Text(text), hash)
        }
        _ => return None,
    };

    if consume_self_write(&hash) {
        return None;
    }

    Some(ClipboardEvent {
        payload,
        source_app: normalize_source_app(&source_app),
        created_at: TimestampMs::now(),
    })
}

fn run_listener(tx: Sender<ClipboardEvent>) {
    let conn = match Connection::session() {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("pastepaw-rust: failed to connect to session D-Bus for clipboard: {err}");
            return;
        }
    };

    let rule = match (|| -> zbus::Result<MatchRule<'static>> {
        Ok(MatchRule::builder()
            .msg_type(MessageType::Signal)
            .path(OBJECT_PATH)?
            .interface(INTERFACE)?
            .member(SIGNAL_CLIPBOARD_CHANGED)?
            .build())
    })() {
        Ok(rule) => rule,
        Err(err) => {
            eprintln!("pastepaw-rust: invalid ClipboardChanged match rule: {err}");
            return;
        }
    };

    let iter = match MessageIterator::for_match_rule(rule, &conn, None) {
        Ok(iter) => iter,
        Err(err) => {
            if !is_service_absent(&err) {
                eprintln!("pastepaw-rust: failed to subscribe to ClipboardChanged: {err}");
            }
            return;
        }
    };

    for message in iter {
        let message = match message {
            Ok(msg) => msg,
            Err(err) => {
                if !is_service_absent(&err) {
                    eprintln!("pastepaw-rust: clipboard D-Bus stream error: {err}");
                }
                break;
            }
        };

        let (kind, data, source_app, is_self): (String, Vec<u8>, String, bool) =
            match message.body().deserialize() {
                Ok(body) => body,
                Err(err) => {
                    eprintln!("pastepaw-rust: failed to decode ClipboardChanged signal: {err}");
                    continue;
                }
            };

        if let Some(event) = process_signal(kind, data, source_app, is_self)
            && tx.try_send(event).is_err()
            && tx.is_closed()
        {
            break;
        }
    }
}

pub(super) fn start(tx: Sender<ClipboardEvent>) {
    let _ = thread::Builder::new()
        .name("pastepaw-clipboard".into())
        .spawn(move || run_listener(tx));
}
