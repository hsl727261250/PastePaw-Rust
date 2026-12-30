//! Pure-Rust Linux StatusNotifierItem + DBusMenu tray backend (zero GTK/ayatana C deps).
//!
//! Aligns with Ubuntu 26.04+ GNOME Shell (`ubuntu-appindicators@ubuntu.com`):
//! - Left single-click / Right single-click: open DBusMenu.
//! - Left double-click: invokes `Activate`, emitting `TrayEvent::OpenSettings`.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use async_channel::Sender;
use png::{ColorType, Decoder, Transformations};
use zbus::blocking::connection::Builder as ConnectionBuilder;
use zbus::blocking::{Connection, Proxy};
use zbus::fdo;
use zbus::interface;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use super::{
    APP_TOOLTIP, MENU_ID_HISTORY, MENU_ID_QUIT, MENU_ID_SAVE_HISTORY, MENU_ID_SEPARATOR,
    MENU_ID_SETTINGS, MENU_ID_VERSION, TrayEvent, VERSION_LABEL, event_for_menu_id,
    menu_label_history, menu_label_quit, menu_label_save_history, menu_label_settings,
    should_use_light_icon, tray_icon_png,
};
use crate::ui::shared::theme::{ThemeMode, TrayIconMode};

const SNI_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const WATCHER_SERVICE: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const WATCHER_IFACE: &str = "org.kde.StatusNotifierWatcher";
const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SETTINGS_IFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE_NS: &str = "org.freedesktop.appearance";
const COLOR_SCHEME_KEY: &str = "color-scheme";

type IconPixmap = (i32, i32, Vec<u8>);
type ToolTip = (String, Vec<IconPixmap>, String, String);
type MenuLayoutNode = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

struct AppearanceState {
    theme_mode: ThemeMode,
    tray_icon_mode: TrayIconMode,
    system_is_dark: bool,
    use_light_icon: bool,
}

impl AppearanceState {
    fn new(theme_mode: ThemeMode, tray_icon_mode: TrayIconMode, system_is_dark: bool) -> Self {
        let use_light_icon = should_use_light_icon(theme_mode, tray_icon_mode, system_is_dark);
        Self {
            theme_mode,
            tray_icon_mode,
            system_is_dark,
            use_light_icon,
        }
    }

    fn recompute(&mut self) -> Option<bool> {
        let next = should_use_light_icon(self.theme_mode, self.tray_icon_mode, self.system_is_dark);
        if next != self.use_light_icon {
            self.use_light_icon = next;
            Some(next)
        } else {
            None
        }
    }
}

struct StatusNotifierItem {
    tx: Sender<TrayEvent>,
    appearance: Arc<Mutex<AppearanceState>>,
    white_paw_pixmap: IconPixmap,
    dark_paw_pixmap: IconPixmap,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl StatusNotifierItem {
    #[zbus(property)]
    fn category(&self) -> &'static str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &'static str {
        "pastepaw-rust"
    }

    #[zbus(property)]
    fn title(&self) -> &'static str {
        APP_TOOLTIP
    }

    #[zbus(property)]
    fn status(&self) -> &'static str {
        "Active"
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(MENU_PATH)
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<IconPixmap> {
        let use_light_icon = self
            .appearance
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .use_light_icon;
        let pixmap = if use_light_icon {
            &self.white_paw_pixmap
        } else {
            &self.dark_paw_pixmap
        };
        vec![pixmap.clone()]
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<IconPixmap> {
        vec![]
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<IconPixmap> {
        vec![]
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> ToolTip {
        (String::new(), vec![], APP_TOOLTIP.to_owned(), String::new())
    }

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn activate(&self, _x: i32, _y: i32) {
        tracing::debug!("tray icon activated");
        let _ = self.tx.try_send(TrayEvent::OpenSettings);
    }

    // Intentionally omit `ProvideXdgActivationToken` so ubuntu-appindicators
    // receives UnknownMethod, cancels its startup-notification cursor, and skips future tokens.

    fn secondary_activate(&self, _x: i32, _y: i32) {}

    fn x_ayatana_secondary_activate(&self, _timestamp: u32) {}

    fn scroll(&self, _delta: i32, _orientation: &str) {}
}

#[derive(Clone)]
pub(super) struct Handle {
    conn: Arc<Mutex<Option<Connection>>>,
    revision: Arc<AtomicU32>,
    appearance: Arc<Mutex<AppearanceState>>,
}

impl Handle {
    pub(super) fn refresh_menu(&self) {
        let next_rev = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(conn) = conn else {
            return;
        };
        if let Err(err) = conn.emit_signal(
            None::<&str>,
            MENU_PATH,
            "com.canonical.dbusmenu",
            "LayoutUpdated",
            &(next_rev, 0i32),
        ) {
            tracing::error!(error = %err, revision = next_rev, "failed to emit DBusMenu LayoutUpdated");
        } else {
            tracing::debug!(revision = next_rev, "emitted DBusMenu LayoutUpdated");
        }
    }

    pub(super) fn set_appearance(&self, theme_mode: ThemeMode, tray_icon_mode: TrayIconMode) {
        let changed = {
            let mut state = self.appearance.lock().unwrap_or_else(|e| e.into_inner());
            state.theme_mode = theme_mode;
            state.tray_icon_mode = tray_icon_mode;
            state.recompute()
        };
        if let Some(use_light_icon) = changed
            && let Some(conn) = self.conn.lock().unwrap_or_else(|e| e.into_inner()).clone()
        {
            tracing::debug!(
                theme = theme_mode.code(),
                tray_icon = tray_icon_mode.code(),
                use_light_icon,
                "tray icon appearance updated"
            );
            let _ = conn.emit_signal(
                None::<&str>,
                SNI_PATH,
                "org.kde.StatusNotifierItem",
                "NewIcon",
                &(),
            );
        }
    }
}

struct DBusMenu {
    tx: Sender<TrayEvent>,
    revision: Arc<AtomicU32>,
}

impl DBusMenu {
    fn item_props(id: i32) -> HashMap<String, OwnedValue> {
        let mut props = HashMap::new();
        match id {
            0 => {
                props.insert("children-display".into(), owned_str("submenu"));
            }
            MENU_ID_VERSION => {
                props.insert("label".into(), owned_str(VERSION_LABEL));
                props.insert("enabled".into(), owned_bool(false));
                props.insert("visible".into(), owned_bool(true));
            }
            MENU_ID_HISTORY => {
                props.insert("label".into(), owned_str(menu_label_history()));
                props.insert("enabled".into(), owned_bool(true));
                props.insert("visible".into(), owned_bool(true));
            }
            MENU_ID_SAVE_HISTORY => {
                props.insert("label".into(), owned_str(menu_label_save_history()));
                props.insert("enabled".into(), owned_bool(true));
                props.insert("visible".into(), owned_bool(true));
            }
            MENU_ID_SETTINGS => {
                props.insert("label".into(), owned_str(menu_label_settings()));
                props.insert("enabled".into(), owned_bool(true));
                props.insert("visible".into(), owned_bool(true));
            }
            MENU_ID_SEPARATOR => {
                props.insert("type".into(), owned_str("separator"));
                props.insert("visible".into(), owned_bool(true));
            }
            MENU_ID_QUIT => {
                props.insert("label".into(), owned_str(menu_label_quit()));
                props.insert("enabled".into(), owned_bool(true));
                props.insert("visible".into(), owned_bool(true));
            }
            _ => {}
        }
        props
    }

    fn child_node(id: i32) -> OwnedValue {
        let node: MenuLayoutNode = (id, Self::item_props(id), vec![]);
        OwnedValue::try_from(Value::from(node)).expect("menu node encodes as dbus variant")
    }
}

#[interface(name = "com.canonical.dbusmenu")]
impl DBusMenu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &'static str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &'static str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        vec![]
    }

    fn get_layout(
        &self,
        parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, MenuLayoutNode) {
        let children = if parent_id == 0 {
            vec![
                Self::child_node(MENU_ID_VERSION),
                Self::child_node(MENU_ID_HISTORY),
                Self::child_node(MENU_ID_SAVE_HISTORY),
                Self::child_node(MENU_ID_SETTINGS),
                Self::child_node(MENU_ID_SEPARATOR),
                Self::child_node(MENU_ID_QUIT),
            ]
        } else {
            vec![]
        };

        let revision = self.revision.load(Ordering::Acquire);
        (revision, (parent_id, Self::item_props(parent_id), children))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        ids.into_iter()
            .map(|id| (id, Self::item_props(id)))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> fdo::Result<OwnedValue> {
        Self::item_props(id)
            .remove(&name)
            .ok_or_else(|| fdo::Error::Failed(format!("unknown property '{name}' for item {id}")))
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id == "clicked"
            && let Some(event) = event_for_menu_id(id)
        {
            tracing::info!(?event, menu_id = id, "tray menu item clicked");
            let _ = self.tx.try_send(event);
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event_id, _, _) in events {
            if event_id == "clicked"
                && let Some(event) = event_for_menu_id(id)
            {
                tracing::info!(?event, menu_id = id, "tray menu item clicked");
                let _ = self.tx.try_send(event);
            }
        }
        vec![]
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (vec![], vec![])
    }
}

fn owned_str(s: &str) -> OwnedValue {
    OwnedValue::try_from(Value::from(s)).expect("string encodes as dbus variant")
}

fn owned_bool(b: bool) -> OwnedValue {
    OwnedValue::from(b)
}

fn decode_argb32_pixmap(png_bytes: &[u8]) -> IconPixmap {
    let mut decoder = Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);

    let mut reader = decoder.read_info().expect("embedded tray PNG header is valid");
    let buf_size = reader
        .output_buffer_size()
        .expect("embedded tray PNG fits in memory");
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .expect("embedded tray PNG decodes cleanly");
    let pixels = &buf[..info.buffer_size()];

    let mut argb = Vec::with_capacity((info.width * info.height * 4) as usize);
    match info.color_type {
        ColorType::Rgba => {
            for px in pixels.as_chunks::<4>().0 {
                argb.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
            }
        }
        ColorType::Rgb => {
            for px in pixels.as_chunks::<3>().0 {
                argb.extend_from_slice(&[0xff, px[0], px[1], px[2]]);
            }
        }
        other => panic!("unsupported embedded tray PNG color type: {other:?}"),
    }

    (info.width as i32, info.height as i32, argb)
}

fn extract_u32(value: &Value<'_>) -> Option<u32> {
    match value {
        Value::U32(v) => Some(*v),
        Value::Value(inner) => extract_u32(inner),
        _ => None,
    }
}

/// Detect whether the desktop prefers dark app appearance (`color-scheme == 1`).
/// Matches GPUI's Linux portal mapping: `1` = dark, `0` (no preference) or `2` (light) = light.
fn read_system_is_dark(conn: &Connection) -> bool {
    let Ok(proxy) = Proxy::new(conn, PORTAL_SERVICE, PORTAL_PATH, PORTAL_SETTINGS_IFACE) else {
        return false;
    };
    let Ok(value) = proxy.call::<_, _, OwnedValue>("Read", &(APPEARANCE_NS, COLOR_SCHEME_KEY))
    else {
        return false;
    };

    matches!(extract_u32(&Value::from(value)), Some(1))
}

fn watch_color_scheme(conn: Connection, appearance: Arc<Mutex<AppearanceState>>) {
    let Ok(proxy) = Proxy::new(&conn, PORTAL_SERVICE, PORTAL_PATH, PORTAL_SETTINGS_IFACE) else {
        return;
    };
    let Ok(signals) = proxy.receive_signal("SettingChanged") else {
        return;
    };

    for message in signals {
        let Ok((namespace, key, value)) = message.body().deserialize::<(String, String, OwnedValue)>()
        else {
            continue;
        };
        if namespace != APPEARANCE_NS || key != COLOR_SCHEME_KEY {
            continue;
        }

        let next_system_dark = matches!(extract_u32(&Value::from(value)), Some(1));
        let changed = {
            let mut state = appearance.lock().unwrap_or_else(|e| e.into_inner());
            state.system_is_dark = next_system_dark;
            state.recompute()
        };
        if let Some(use_light_icon) = changed {
            tracing::debug!(
                system_is_dark = next_system_dark,
                use_light_icon,
                "tray icon updated from portal color scheme"
            );
            let _ = conn.emit_signal(
                None::<&str>,
                SNI_PATH,
                "org.kde.StatusNotifierItem",
                "NewIcon",
                &(),
            );
        }
    }
}

fn run_tray(
    tx: Sender<TrayEvent>,
    conn_slot: Arc<Mutex<Option<Connection>>>,
    revision: Arc<AtomicU32>,
    appearance: Arc<Mutex<AppearanceState>>,
) -> zbus::Result<()> {
    let service_name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let white_paw_pixmap = decode_argb32_pixmap(tray_icon_png(true));
    let dark_paw_pixmap = decode_argb32_pixmap(tray_icon_png(false));

    let sni = StatusNotifierItem {
        tx: tx.clone(),
        appearance: appearance.clone(),
        white_paw_pixmap,
        dark_paw_pixmap,
    };
    let menu = DBusMenu { tx, revision };

    let conn = ConnectionBuilder::session()?
        .name(service_name.as_str())?
        .serve_at(SNI_PATH, sni)?
        .serve_at(MENU_PATH, menu)?
        .build()?;

    let initial_system_dark = read_system_is_dark(&conn);
    let initial_light_icon = {
        let mut state = appearance.lock().unwrap_or_else(|e| e.into_inner());
        state.system_is_dark = initial_system_dark;
        state.use_light_icon = should_use_light_icon(
            state.theme_mode,
            state.tray_icon_mode,
            initial_system_dark,
        );
        state.use_light_icon
    };

    *conn_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(conn.clone());

    let watcher = Proxy::new(&conn, WATCHER_SERVICE, WATCHER_PATH, WATCHER_IFACE)?;
    watcher.call::<_, _, ()>("RegisterStatusNotifierItem", &(service_name.as_str(),))?;

    tracing::info!(
        service = %service_name,
        system_is_dark = initial_system_dark,
        use_light_icon = initial_light_icon,
        "Linux system tray registered"
    );

    watch_color_scheme(conn.clone(), appearance);

    // Keep the DBus connection alive even if portal theme watching is unavailable or stops.
    loop {
        thread::park();
    }
}

pub(super) fn start(
    tx: Sender<TrayEvent>,
    theme_mode: ThemeMode,
    tray_icon_mode: TrayIconMode,
) -> Handle {
    let conn = Arc::new(Mutex::new(None));
    let revision = Arc::new(AtomicU32::new(1));
    let appearance = Arc::new(Mutex::new(AppearanceState::new(
        theme_mode,
        tray_icon_mode,
        false,
    )));
    let handle = Handle {
        conn: conn.clone(),
        revision: revision.clone(),
        appearance: appearance.clone(),
    };
    let _ = thread::Builder::new()
        .name("pastepaw-tray".into())
        .spawn(move || {
            if let Err(err) = run_tray(tx, conn, revision, appearance) {
                tracing::error!(error = %err, "failed to start Linux system tray");
            }
        });
    handle
}
