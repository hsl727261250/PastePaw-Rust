//! Operating-system integration adapters (clipboard, source app, paste input, hotkey, tray, window).

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "windows")]
pub mod windows;
