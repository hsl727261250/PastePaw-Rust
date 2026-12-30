//! Windows 11 26H2+ `Shift+Insert` injection via Win32 `SendInput`.

use std::thread;
use std::time::Duration;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_INSERT, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const FOCUS_POLL_INTERVAL: Duration = Duration::from_millis(5);
const FOCUS_POLL_ATTEMPTS: usize = 30;
const FOCUS_SETTLE_DELAY: Duration = Duration::from_millis(15);

fn keyboard_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    // SAFETY: `MapVirtualKeyW` accepts any virtual-key code and returns 0 if unmapped.
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn foreground_is_other_process() -> bool {
    // SAFETY: `GetForegroundWindow` has no preconditions and may return null.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return false;
    }
    let mut pid: u32 = 0;
    // SAFETY: `hwnd` is non-null and `pid` is a valid out-parameter.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    pid != 0 && pid != std::process::id()
}

pub(super) fn send_paste() {
    let _ = thread::Builder::new()
        .name("pastepaw-paste".into())
        .spawn(|| {
            let mut ready = false;
            for _ in 0..FOCUS_POLL_ATTEMPTS {
                if foreground_is_other_process() {
                    ready = true;
                    break;
                }
                thread::sleep(FOCUS_POLL_INTERVAL);
            }
            if !ready {
                tracing::warn!("skipping Shift+Insert paste because foreground focus stayed in PastePaw");
                return;
            }

            thread::sleep(FOCUS_SETTLE_DELAY);

            let inputs = [
                keyboard_input(VK_SHIFT, 0),
                keyboard_input(VK_INSERT, KEYEVENTF_EXTENDEDKEY),
                keyboard_input(VK_INSERT, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
                keyboard_input(VK_SHIFT, KEYEVENTF_KEYUP),
            ];
            tracing::info!("injecting Shift+Insert paste via SendInput");
            // SAFETY: `inputs` is a contiguous initialized array of `INPUT` structs.
            let sent = unsafe {
                SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    std::mem::size_of::<INPUT>() as i32,
                )
            };
            if sent != inputs.len() as u32 {
                tracing::error!(sent, expected = inputs.len(), "SendInput sent incomplete Shift+Insert sequence");
            }
        });
}
