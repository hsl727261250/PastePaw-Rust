//! Win32 helpers for resolving the active display and restoring focus for the Windows panel.

use std::sync::atomic::{AtomicIsize, Ordering};

use gpui::DisplayId;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
};

static PREVIOUS_FOREGROUND_HWND: AtomicIsize = AtomicIsize::new(0);

/// Return the `DisplayId` of the monitor currently containing the cursor.
pub(super) fn cursor_display_id() -> Option<DisplayId> {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: `point` is a valid initialized `POINT` out-parameter.
    let ok = unsafe { GetCursorPos(&mut point) };
    if ok == 0 {
        return None;
    }
    // SAFETY: `MonitorFromPoint` reads `point` by value and returns null if none is found.
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    if monitor.is_null() {
        return None;
    }
    Some(DisplayId::new(monitor as usize as u64))
}

/// Record the currently focused non-PastePaw window before opening the history panel.
pub(super) fn capture_previous_focus() {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        PREVIOUS_FOREGROUND_HWND.store(0, Ordering::Release);
        return;
    }

    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid != std::process::id() {
        PREVIOUS_FOREGROUND_HWND.store(hwnd as isize, Ordering::Release);
        tracing::debug!(hwnd = hwnd as usize, pid, "captured previous foreground window");
    }
}

/// Return focus to the window that was active before the history panel opened.
pub(super) fn restore_focus() {
    let raw = PREVIOUS_FOREGROUND_HWND.swap(0, Ordering::AcqRel);
    if raw == 0 {
        return;
    }
    let hwnd = raw as HWND;
    unsafe {
        if IsWindow(hwnd) != 0 {
            SetForegroundWindow(hwnd);
            tracing::debug!(hwnd = raw as usize, "restored foreground focus");
        }
    }
}
