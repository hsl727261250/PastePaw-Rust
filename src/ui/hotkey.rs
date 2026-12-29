//! Global `Win+V` (`Super+V`) hotkey domain.
//!
//! Zero extra configuration:
//! - Starts automatically on app launch and toggles the bottom History Panel.
//! - Windows 11 26H2+: uses `RegisterHotKey(MOD_WIN | MOD_NOREPEAT, 'V')` on a dedicated
//!   message-loop thread; if occupied, updates `DisabledHotkeys` / `EnableClipboardHistory`,
//!   prompts before restarting `explorer.exe`, and warns if another app still owns `Win+V`.
//! - Ubuntu 26.04+ GNOME Wayland: registers `<Super>v` with `steal_system_binding = true`
//!   via `org.pastepaw.ShellHelper.Hotkey` and subscribes to `HotkeyActivated(accelerator)`.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use async_channel::Receiver;

/// Platform-specific display label for the global history panel hotkey.
#[cfg(target_os = "windows")]
pub const HOTKEY_LABEL: &str = "Win + V";

/// Platform-specific display label for the global history panel hotkey.
#[cfg(target_os = "linux")]
pub const HOTKEY_LABEL: &str = "Super + V";

/// Events emitted by the global hotkey backend back to GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    ToggleHistory,
}

/// Control handle for re-running the hotkey bind flow or releasing it on shutdown.
#[derive(Clone)]
pub struct HotkeyHandle {
    #[cfg(target_os = "linux")]
    inner: linux::Handle,
    #[cfg(target_os = "windows")]
    inner: windows::Handle,
}

impl HotkeyHandle {
    /// Re-run the platform hotkey binding/repair flow (triggered by tray `Repair Hotkey`).
    pub fn repair(&self) {
        #[cfg(target_os = "linux")]
        self.inner.repair();

        #[cfg(target_os = "windows")]
        self.inner.repair();
    }

    /// Explicitly release the global hotkey before application shutdown (no-op on Linux).
    pub fn release(&self) {
        #[cfg(target_os = "linux")]
        self.inner.release();

        #[cfg(target_os = "windows")]
        self.inner.release();
    }
}

/// Start the platform global hotkey listener and return its event stream and control handle.
pub fn spawn() -> (Receiver<HotkeyEvent>, HotkeyHandle) {
    let (tx, rx) = async_channel::unbounded();

    #[cfg(target_os = "linux")]
    let handle = HotkeyHandle {
        inner: linux::start(tx),
    };

    #[cfg(target_os = "windows")]
    let handle = HotkeyHandle {
        inner: windows::start(tx),
    };

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");

    (rx, handle)
}

/// Append `key` (uppercased) to a Windows `DisabledHotkeys` string if not already present.
/// Returns `(updated_value, changed)`.
#[cfg(any(target_os = "windows", test))]
pub(super) fn add_disabled_hotkey_char(existing: &str, key: char) -> (String, bool) {
    let target = key.to_ascii_uppercase();
    if existing.chars().any(|ch| ch.to_ascii_uppercase() == target) {
        return (existing.to_owned(), false);
    }

    let mut updated = existing.to_owned();
    updated.push(target);
    (updated, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_hotkeys_appends_missing_v_and_preserves_existing() {
        assert_eq!(add_disabled_hotkey_char("", 'v'), ("V".into(), true));
        assert_eq!(add_disabled_hotkey_char("SR", 'V'), ("SRV".into(), true));
        assert_eq!(add_disabled_hotkey_char("V", 'V'), ("V".into(), false));
        assert_eq!(add_disabled_hotkey_char("SvR", 'V'), ("SvR".into(), false));
    }
}
