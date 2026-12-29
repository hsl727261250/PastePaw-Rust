//! Cross-platform paste injection seam for the two supported targets:
//! - Ubuntu 26.04+ (GNOME Wayland via `org.pastepaw.ShellHelper.Input.SendPaste("auto", 40)`, `Ctrl+Shift+V` for terminals and `Shift+Insert` otherwise)
//! - Windows 11 26H2+ (Win32 `SendInput` with `Shift+Insert`)

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

/// Inject a paste chord into the previously focused application.
///
/// Callers should write the clipboard content, close the history panel, and invoke
/// `window_shell::restore_focus()` immediately before calling this function.
pub fn send_paste() {
    #[cfg(target_os = "linux")]
    {
        linux::send_paste();
    }

    #[cfg(target_os = "windows")]
    {
        windows::send_paste();
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}
