//! Windows 11 26H2+ global `Win+V` hotkey backend using `RegisterHotKey`.
//!
//! Runs a hidden message-only window on a dedicated thread so hotkey delivery never
//! stalls behind modal tray menus. When `Win+V` is occupied by Windows Explorer, ensures
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\DisabledHotkeys`
//! includes `V` and `HKCU\Software\Microsoft\Clipboard\EnableClipboardHistory` is `0`,
//! prompts the user before restarting `explorer.exe`, and warns once if another
//! application still holds `Win+V`.

use std::cell::Cell;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use async_channel::Sender;
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_HOTKEY_ALREADY_REGISTERED, ERROR_SUCCESS, GetLastError, HWND,
    LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    RegSetKeyValueW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, MOD_WIN, RegisterHotKey, UnregisterHotKey, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    HWND_MESSAGE, IDYES, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    MB_YESNO, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage,
    WM_APP, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WNDCLASSW,
};

use super::{HotkeyEvent, HotkeyStatus, add_disabled_hotkey_char, emit_status};

const HOTKEY_ID: i32 = 1;
const WM_REPAIR_HOTKEY: u32 = WM_APP + 1;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EXPLORER_WAIT_TIMEOUT: Duration = Duration::from_secs(10);
const EXPLORER_POLL_INTERVAL: Duration = Duration::from_millis(250);
const EXPLORER_SETTLE_DELAY: Duration = Duration::from_millis(400);

const EXPLORER_ADVANCED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const DISABLED_HOTKEYS_VALUE: &str = "DisabledHotkeys";
const CLIPBOARD_KEY: &str = r"Software\Microsoft\Clipboard";
const ENABLE_CLIPBOARD_HISTORY_VALUE: &str = "EnableClipboardHistory";

thread_local! {
    static HOTKEY_TX: std::cell::RefCell<Option<Sender<HotkeyEvent>>> =
        const { std::cell::RefCell::new(None) };
    static HOTKEY_STATUS: std::cell::RefCell<Option<Arc<Mutex<HotkeyStatus>>>> =
        const { std::cell::RefCell::new(None) };
    static IS_REGISTERED: Cell<bool> = const { Cell::new(false) };
    static WARNING_SHOWN: Cell<bool> = const { Cell::new(false) };
}

fn report_status(status: HotkeyStatus) {
    HOTKEY_TX.with(|tx_slot| {
        HOTKEY_STATUS.with(|status_slot| {
            if let (Some(tx), Some(slot)) = (
                tx_slot.borrow().as_ref(),
                status_slot.borrow().as_ref(),
            ) {
                emit_status(tx, slot, status);
            }
        });
    });
}

#[derive(Clone)]
pub(super) struct Handle {
    hwnd: Arc<AtomicIsize>,
    tx: Sender<HotkeyEvent>,
    status: Arc<Mutex<HotkeyStatus>>,
}

impl Handle {
    pub(super) fn refresh_status(&self) {}

    pub(super) fn repair(&self) {
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            emit_status(&self.tx, &self.status, HotkeyStatus::Repairing);
            unsafe {
                PostMessageW(raw as HWND, WM_REPAIR_HOTKEY, 0, 0);
            }
        } else {
            emit_status(&self.tx, &self.status, HotkeyStatus::Failed);
        }
    }

    pub(super) fn release(&self) {
        let raw = self.hwnd.swap(0, Ordering::AcqRel);
        if raw != 0 {
            unsafe {
                PostMessageW(raw as HWND, WM_CLOSE, 0, 0);
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_disabled_hotkeys() -> Option<String> {
    let subkey = wide_null(EXPLORER_ADVANCED_KEY);
    let value_name = wide_null(DISABLED_HOTKEYS_VALUE);
    let mut byte_len: u32 = 0;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut byte_len,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Some(String::new());
    }
    if status != ERROR_SUCCESS {
        tracing::error!(status, "failed to query DisabledHotkeys");
        return None;
    }

    let word_len = (byte_len as usize).div_ceil(std::mem::size_of::<u16>());
    let mut buf = vec![0u16; word_len.max(1)];
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        tracing::error!(status, "failed to read DisabledHotkeys");
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn write_disabled_hotkeys(value: &str) -> bool {
    let subkey = wide_null(EXPLORER_ADVANCED_KEY);
    let value_name = wide_null(DISABLED_HOTKEYS_VALUE);
    let encoded = wide_null(value);
    let byte_len = (encoded.len() * std::mem::size_of::<u16>()) as u32;

    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            REG_SZ,
            encoded.as_ptr().cast(),
            byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        tracing::error!(status, "failed to write DisabledHotkeys");
        return false;
    }
    true
}

fn read_enable_clipboard_history() -> Option<u32> {
    let subkey = wide_null(CLIPBOARD_KEY);
    let value_name = wide_null(ENABLE_CLIPBOARD_HISTORY_VALUE);
    let mut data: u32 = 0;
    let mut byte_len: u32 = std::mem::size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut byte_len,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return None;
    }
    if status != ERROR_SUCCESS {
        tracing::error!(status, "failed to read EnableClipboardHistory");
        return None;
    }
    Some(data)
}

fn write_clipboard_history_disabled() -> bool {
    let subkey = wide_null(CLIPBOARD_KEY);
    let value_name = wide_null(ENABLE_CLIPBOARD_HISTORY_VALUE);
    let value: u32 = 0;

    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            REG_DWORD,
            (&value as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status != ERROR_SUCCESS {
        tracing::error!(status, "failed to write EnableClipboardHistory");
        return false;
    }
    true
}

/// Ensure registry disables Explorer's built-in `Win+V` binding and clipboard history.
/// Returns `true` if any registry value was changed.
fn ensure_registry_for_win_v() -> bool {
    let mut modified = false;

    if let Some(existing) = read_disabled_hotkeys() {
        let (updated, changed) = add_disabled_hotkey_char(&existing, 'V');
        if changed && write_disabled_hotkeys(&updated) {
            modified = true;
        }
    }

    if read_enable_clipboard_history() != Some(0) && write_clipboard_history_disabled() {
        modified = true;
    }

    modified
}

fn prompt_restart_explorer() -> bool {
    let title = wide_null("PastePaw");
    let text = wide_null(
        "PastePaw updated Windows registry settings to take over Win+V \
         (DisabledHotkeys += \"V\" and EnableClipboardHistory = 0).\n\n\
         Restart Windows Explorer now to apply? Open File Explorer windows will close briefly.",
    );
    let result = unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    result == IDYES
}

fn warn_hotkey_occupied(force: bool) {
    let already_shown = WARNING_SHOWN.with(Cell::get);
    if already_shown && !force {
        return;
    }
    WARNING_SHOWN.with(|flag| flag.set(true));

    let title = wide_null("PastePaw");
    let text = wide_null(
        "Win+V is currently occupied by another application.\n\n\
         Close the conflicting program, then open Settings -> Hotkey and click Repair.",
    );
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

fn restart_explorer_and_wait() {
    let _ = Command::new("taskkill")
        .args(["/F", "/IM", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    thread::sleep(Duration::from_millis(250));

    if let Err(err) = Command::new("explorer.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        tracing::error!(error = %err, "failed to relaunch explorer.exe");
        return;
    }

    let tray_class = wide_null("Shell_TrayWnd");
    let deadline = Instant::now() + EXPLORER_WAIT_TIMEOUT;
    while Instant::now() < deadline {
        let tray = unsafe { FindWindowW(tray_class.as_ptr(), ptr::null()) };
        if !tray.is_null() {
            thread::sleep(EXPLORER_SETTLE_DELAY);
            break;
        }
        thread::sleep(EXPLORER_POLL_INTERVAL);
    }
}

fn try_register_hotkey(hwnd: HWND) -> Result<(), u32> {
    let ok = unsafe { RegisterHotKey(hwnd, HOTKEY_ID, MOD_WIN | MOD_NOREPEAT, VK_V as u32) };
    if ok != 0 {
        IS_REGISTERED.with(|flag| flag.set(true));
        WARNING_SHOWN.with(|flag| flag.set(false));
        tracing::info!("global hotkey Win+V registered");
        Ok(())
    } else {
        IS_REGISTERED.with(|flag| flag.set(false));
        Err(unsafe { GetLastError() })
    }
}

fn unregister_if_needed(hwnd: HWND) {
    if IS_REGISTERED.with(|flag| flag.replace(false)) {
        unsafe {
            UnregisterHotKey(hwnd, HOTKEY_ID);
        }
        tracing::debug!("global hotkey Win+V unregistered");
    }
}

fn bind_hotkey(hwnd: HWND, from_repair: bool) {
    if from_repair {
        unregister_if_needed(hwnd);
    }

    match try_register_hotkey(hwnd) {
        Ok(()) => {
            report_status(HotkeyStatus::Bound);
            return;
        }
        Err(err) if err != ERROR_HOTKEY_ALREADY_REGISTERED => {
            tracing::error!(error_code = err, "RegisterHotKey(Win+V) failed");
            report_status(HotkeyStatus::Failed);
            return;
        }
        Err(_) => {}
    }

    let modified = ensure_registry_for_win_v();
    if modified {
        if prompt_restart_explorer() {
            restart_explorer_and_wait();
            if try_register_hotkey(hwnd).is_ok() {
                report_status(HotkeyStatus::Bound);
                return;
            }
            if !from_repair {
                warn_hotkey_occupied(false);
            }
            tracing::warn!("RegisterHotKey(Win+V) still failed after Explorer restart");
            report_status(HotkeyStatus::Occupied);
        } else {
            tracing::warn!(
                "Explorer restart declined; Win+V will be available after restarting Explorer or signing in again"
            );
            report_status(HotkeyStatus::Occupied);
        }
    } else {
        if !from_repair {
            warn_hotkey_occupied(false);
        }
        tracing::warn!("RegisterHotKey(Win+V) failed: already occupied");
        report_status(HotkeyStatus::Occupied);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            if wparam == HOTKEY_ID as usize {
                tracing::debug!("global hotkey Win+V activated");
                HOTKEY_TX.with(|slot| {
                    if let Some(tx) = slot.borrow().as_ref() {
                        let _ = tx.try_send(HotkeyEvent::ToggleHistory);
                    }
                });
            }
            0
        }
        WM_REPAIR_HOTKEY => {
            bind_hotkey(hwnd, true);
            0
        }
        WM_CLOSE => {
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            unregister_if_needed(hwnd);
            HOTKEY_TX.with(|slot| {
                slot.borrow_mut().take();
            });
            HOTKEY_STATUS.with(|slot| {
                slot.borrow_mut().take();
            });
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_hotkey(
    tx: Sender<HotkeyEvent>,
    status: Arc<Mutex<HotkeyStatus>>,
    hwnd_slot: Arc<AtomicIsize>,
) {
    unsafe {
        let class_name = wide_null("PastePawHotkeyWindow");
        let hinstance = GetModuleHandleW(ptr::null());

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        );
        if hwnd.is_null() {
            tracing::error!("failed to create Windows hotkey message window");
            emit_status(&tx, &status, HotkeyStatus::Failed);
            return;
        }

        HOTKEY_TX.with(|slot| {
            *slot.borrow_mut() = Some(tx);
        });
        HOTKEY_STATUS.with(|slot| {
            *slot.borrow_mut() = Some(status);
        });
        hwnd_slot.store(hwnd as isize, Ordering::Release);
        tracing::info!("Windows hotkey listener started");

        bind_hotkey(hwnd, false);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        hwnd_slot.store(0, Ordering::Release);
    }
}

pub(super) fn start(tx: Sender<HotkeyEvent>, status: Arc<Mutex<HotkeyStatus>>) -> Handle {
    let hwnd_slot = Arc::new(AtomicIsize::new(0));
    let handle = Handle {
        hwnd: hwnd_slot.clone(),
        tx: tx.clone(),
        status: status.clone(),
    };
    let _ = thread::Builder::new()
        .name("pastepaw-hotkey".into())
        .spawn(move || run_hotkey(tx, status, hwnd_slot));
    handle
}
