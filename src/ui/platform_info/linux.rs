//! Ubuntu 26.04+ GNOME Wayland runtime environment lookup.

use std::env;
use std::fs;
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::connection::Builder as ConnectionBuilder;
use zbus::zvariant::OwnedValue;

use super::{PlatformInfo, normalize_session_type, parse_os_release};

const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const GNOME_SHELL_BUS: &str = "org.gnome.Shell";
const GNOME_SHELL_PATH: &str = "/org/gnome/Shell";
const SHELL_HELPER_BUS: &str = "org.pastepaw.ShellHelper";
const SHELL_HELPER_PATH: &str = "/org/pastepaw/ShellHelper";
const DBUS_TIMEOUT: Duration = Duration::from_millis(500);

fn read_dbus_property(
    conn: &Connection,
    bus: &str,
    path: &str,
    interface: &str,
    property: &str,
) -> Option<OwnedValue> {
    let reply = conn
        .call_method(
            Some(bus),
            path,
            Some(PROPERTIES_INTERFACE),
            "Get",
            &(interface, property),
        )
        .ok()?;
    reply.body().deserialize().ok()
}

fn read_gnome_shell_version(conn: &Connection) -> Option<String> {
    let value = read_dbus_property(
        conn,
        GNOME_SHELL_BUS,
        GNOME_SHELL_PATH,
        GNOME_SHELL_BUS,
        "ShellVersion",
    )?;
    let version = String::try_from(value).ok()?;
    let trimmed = version.trim();
    (!trimmed.is_empty()).then(|| format!("GNOME Shell {trimmed}"))
}

fn read_shell_helper_version(conn: &Connection) -> Option<u32> {
    let value = read_dbus_property(
        conn,
        SHELL_HELPER_BUS,
        SHELL_HELPER_PATH,
        SHELL_HELPER_BUS,
        "ProtocolVersion",
    )?;
    u32::try_from(&value).ok()
}

pub(super) fn collect() -> PlatformInfo {
    let os = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|content| parse_os_release(&content))
        .unwrap_or_else(|| "Linux".to_owned());

    let session_type = env::var("XDG_SESSION_TYPE")
        .ok()
        .and_then(|raw| normalize_session_type(&raw));

    let conn = ConnectionBuilder::session()
        .and_then(|builder| builder.method_timeout(DBUS_TIMEOUT).build())
        .ok();

    let desktop = conn
        .as_ref()
        .and_then(read_gnome_shell_version)
        .or_else(|| {
            env::var("XDG_CURRENT_DESKTOP").ok().and_then(|raw| {
                let trimmed = raw.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
        });

    let shell_helper_version = conn.as_ref().and_then(read_shell_helper_version);

    PlatformInfo {
        os,
        arch: env::consts::ARCH,
        desktop,
        session_type,
        shell_helper_version,
        build: None,
    }
}
