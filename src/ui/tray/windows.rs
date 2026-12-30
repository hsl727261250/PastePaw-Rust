//! Windows 11 26H2+ native system tray backend using `Shell_NotifyIconW`.
//!
//! Matches the cross-platform interaction contract:
//! - Left single-click / Right single-click: open context menu (single left-click waits
//!   `GetDoubleClickTime()` so double-clicks are not swallowed by the modal menu loop).
//! - Left double-click: emits `TrayEvent::OpenSettings`.
//! - Uses a hidden top-level window (not `HWND_MESSAGE`) so broadcast `WM_SETTINGCHANGE`
//!   notifications refresh the tray icon when the taskbar switches light/dark themes.

use std::cell::RefCell;
use std::ptr;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use async_channel::Sender;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, HICON, KillTimer, LR_DEFAULTCOLOR, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON,
    SM_CYSMICON, SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSW, WS_POPUP,
};

use super::{
    APP_TOOLTIP, MENU_ID_HISTORY, MENU_ID_QUIT, MENU_ID_SAVE_HISTORY, MENU_ID_SEPARATOR,
    MENU_ID_SETTINGS, MENU_ID_VERSION, TrayEvent, VERSION_LABEL, event_for_menu_id,
    menu_label_history, menu_label_quit, menu_label_save_history, menu_label_settings,
    should_use_light_icon, tray_icon_png,
};
use crate::ui::shared::theme::{ThemeMode, TrayIconMode};

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_UPDATE_APPEARANCE: u32 = WM_APP + 2;
const TRAY_ICON_ID: u32 = 1;
const SINGLE_CLICK_TIMER_ID: usize = 1;
const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;

thread_local! {
    static TRAY_STATE: RefCell<Option<TrayState>> = const { RefCell::new(None) };
}

struct TrayState {
    tx: Sender<TrayEvent>,
    hicon: HICON,
    use_light_icon: bool,
    appearance: Arc<Mutex<(ThemeMode, TrayIconMode)>>,
    pending_menu_anchor: Option<POINT>,
    taskbar_created_msg: u32,
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Read `AppsUseLightTheme` from Windows personalization registry key.
/// Matches GPUI's app appearance semantics; falls back to `false` (light) if unavailable.
fn is_dark_app_theme() -> bool {
    let subkey = wide_null(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value_name = wide_null("AppsUseLightTheme");
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };

    if status == ERROR_SUCCESS {
        data == 0
    } else {
        false
    }
}

/// Check whether a `WM_SETTINGCHANGE` `lParam` points to `"ImmersiveColorSet"`.
unsafe fn is_immersive_color_set(lparam: LPARAM) -> bool {
    if lparam == 0 {
        return false;
    }
    const TARGET: &str = "ImmersiveColorSet";
    let ptr = lparam as *const u16;
    for (idx, expected) in TARGET.bytes().enumerate() {
        let unit = unsafe { *ptr.add(idx) };
        if unit == 0 || unit > 0x7f || !(unit as u8).eq_ignore_ascii_case(&expected) {
            return false;
        }
    }
    unsafe { *ptr.add(TARGET.len()) == 0 }
}

unsafe fn refresh_tray_icon(hwnd: HWND) {
    let system_is_dark = is_dark_app_theme();
    let (next_light_icon, needs_update, old_hicon) = TRAY_STATE.with(|slot| {
        let borrow = slot.borrow();
        let Some(state) = borrow.as_ref() else {
            return (false, false, ptr::null_mut());
        };
        let (theme_mode, tray_icon_mode) = *state.appearance.lock().unwrap_or_else(|e| e.into_inner());
        let next_light_icon = should_use_light_icon(theme_mode, tray_icon_mode, system_is_dark);
        (
            next_light_icon,
            state.use_light_icon != next_light_icon,
            state.hicon,
        )
    });
    if !needs_update {
        return;
    }

    let new_hicon = unsafe { create_tray_icon(tray_icon_png(next_light_icon)) };
    if new_hicon.is_null() {
        return;
    }

    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_ICON,
        hIcon: new_hicon,
        ..Default::default()
    };
    if unsafe { Shell_NotifyIconW(NIM_MODIFY, &mut nid) } == 0 {
        unsafe {
            DestroyIcon(new_hicon);
        }
        return;
    }

    TRAY_STATE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            state.hicon = new_hicon;
            state.use_light_icon = next_light_icon;
        }
    });
    tracing::debug!(
        system_is_dark,
        use_light_icon = next_light_icon,
        "Windows tray icon appearance updated"
    );
    if !old_hicon.is_null() {
        unsafe {
            DestroyIcon(old_hicon);
        }
    }
}

unsafe fn create_tray_icon(png_bytes: &[u8]) -> HICON {
    let cx = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let cy = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
    unsafe {
        CreateIconFromResourceEx(
            png_bytes.as_ptr(),
            png_bytes.len() as u32,
            1,
            ICON_RESOURCE_VERSION,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
    }
}

/// Resolve the tray menu anchor at click time from the notification icon's screen rect,
/// falling back to the cursor position captured at that moment.
unsafe fn tray_menu_anchor(hwnd: HWND) -> POINT {
    let identifier = NOTIFYICONIDENTIFIER {
        cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    let mut rect = RECT::default();
    if unsafe { Shell_NotifyIconGetRect(&identifier, &mut rect) } == 0
        && rect.right > rect.left
        && rect.bottom > rect.top
    {
        return POINT {
            x: rect.left,
            y: rect.top,
        };
    }

    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    pt
}

unsafe fn show_context_menu(hwnd: HWND, anchor: POINT) {
    let hmenu = unsafe { CreatePopupMenu() };
    if hmenu.is_null() {
        return;
    }

    let version = wide_null(VERSION_LABEL);
    let history = wide_null(menu_label_history());
    let save_history = wide_null(menu_label_save_history());
    let settings = wide_null(menu_label_settings());
    let quit = wide_null(menu_label_quit());

    unsafe {
        AppendMenuW(hmenu, MF_STRING | MF_GRAYED, MENU_ID_VERSION as usize, version.as_ptr());
        AppendMenuW(hmenu, MF_STRING, MENU_ID_HISTORY as usize, history.as_ptr());
        AppendMenuW(
            hmenu,
            MF_STRING,
            MENU_ID_SAVE_HISTORY as usize,
            save_history.as_ptr(),
        );
        AppendMenuW(hmenu, MF_STRING, MENU_ID_SETTINGS as usize, settings.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, MENU_ID_SEPARATOR as usize, ptr::null());
        AppendMenuW(hmenu, MF_STRING, MENU_ID_QUIT as usize, quit.as_ptr());

        SetForegroundWindow(hwnd);

        let selected = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            anchor.x,
            anchor.y,
            0,
            hwnd,
            ptr::null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(hmenu);

        if selected != 0
            && let Some(event) = event_for_menu_id(selected)
        {
            emit_event(event);
        }
    }
}

fn emit_event(event: TrayEvent) {
    tracing::info!(?event, "Windows tray event emitted");
    TRAY_STATE.with(|slot| {
        if let Some(state) = slot.borrow().as_ref() {
            let _ = state.tx.try_send(event);
        }
    });
}

unsafe fn add_tray_icon(hwnd: HWND, hicon: HICON) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: hicon,
        ..Default::default()
    };
    let tip = wide_null(APP_TOOLTIP);
    let len = tip.len().min(nid.szTip.len());
    nid.szTip[..len].copy_from_slice(&tip[..len]);

    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = TRAY_STATE.with(|slot| {
        slot.borrow()
            .as_ref()
            .map_or(0, |state| state.taskbar_created_msg)
    });
    if taskbar_created != 0 && msg == taskbar_created {
        tracing::info!("TaskbarCreated received; re-adding Windows tray icon");
        let hicon = TRAY_STATE.with(|slot| {
            slot.borrow()
                .as_ref()
                .map_or(ptr::null_mut(), |state| state.hicon)
        });
        unsafe {
            add_tray_icon(hwnd, hicon);
        }
        return 0;
    }

    match msg {
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam & 0xffff) as u32;
            match mouse_msg {
                WM_LBUTTONUP => {
                    let anchor = unsafe { tray_menu_anchor(hwnd) };
                    TRAY_STATE.with(|slot| {
                        if let Some(state) = slot.borrow_mut().as_mut() {
                            state.pending_menu_anchor = Some(anchor);
                        }
                    });
                    let delay = unsafe { GetDoubleClickTime() };
                    unsafe {
                        SetTimer(hwnd, SINGLE_CLICK_TIMER_ID, delay, None);
                    }
                }
                WM_LBUTTONDBLCLK => {
                    TRAY_STATE.with(|slot| {
                        if let Some(state) = slot.borrow_mut().as_mut() {
                            state.pending_menu_anchor = None;
                        }
                    });
                    unsafe {
                        KillTimer(hwnd, SINGLE_CLICK_TIMER_ID);
                    }
                    emit_event(TrayEvent::OpenSettings);
                }
                WM_RBUTTONUP => {
                    TRAY_STATE.with(|slot| {
                        if let Some(state) = slot.borrow_mut().as_mut() {
                            state.pending_menu_anchor = None;
                        }
                    });
                    unsafe {
                        KillTimer(hwnd, SINGLE_CLICK_TIMER_ID);
                        let anchor = tray_menu_anchor(hwnd);
                        show_context_menu(hwnd, anchor);
                    }
                }
                _ => {}
            }
            0
        }
        WM_SETTINGCHANGE => {
            if unsafe { is_immersive_color_set(lparam) } {
                unsafe {
                    refresh_tray_icon(hwnd);
                }
            }
            0
        }
        WM_UPDATE_APPEARANCE => {
            unsafe {
                refresh_tray_icon(hwnd);
            }
            0
        }
        WM_TIMER => {
            if wparam == SINGLE_CLICK_TIMER_ID {
                let anchor = TRAY_STATE
                    .with(|slot| {
                        slot.borrow_mut()
                            .as_mut()
                            .and_then(|state| state.pending_menu_anchor.take())
                    })
                    .unwrap_or_else(|| unsafe { tray_menu_anchor(hwnd) });
                unsafe {
                    KillTimer(hwnd, SINGLE_CLICK_TIMER_ID);
                    show_context_menu(hwnd, anchor);
                }
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ICON_ID,
                ..Default::default()
            };
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &mut nid);
            }
            TRAY_STATE.with(|slot| {
                if let Some(state) = slot.borrow_mut().take()
                    && !state.hicon.is_null()
                {
                    unsafe {
                        DestroyIcon(state.hicon);
                    }
                }
            });
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_tray(
    tx: Sender<TrayEvent>,
    hwnd_slot: Arc<AtomicIsize>,
    appearance: Arc<Mutex<(ThemeMode, TrayIconMode)>>,
) {
    unsafe {
        let class_name = wide_null("PastePawTrayWindow");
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
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        );
        if hwnd.is_null() {
            tracing::error!("failed to create Windows tray message window");
            return;
        }

        let system_is_dark = is_dark_app_theme();
        let (theme_mode, tray_icon_mode) = *appearance.lock().unwrap_or_else(|e| e.into_inner());
        let use_light_icon = should_use_light_icon(theme_mode, tray_icon_mode, system_is_dark);
        let hicon = create_tray_icon(tray_icon_png(use_light_icon));
        let taskbar_created_msg = RegisterWindowMessageW(wide_null("TaskbarCreated").as_ptr());
        TRAY_STATE.with(|slot| {
            *slot.borrow_mut() = Some(TrayState {
                tx,
                hicon,
                use_light_icon,
                appearance,
                pending_menu_anchor: None,
                taskbar_created_msg,
            });
        });

        hwnd_slot.store(hwnd as isize, Ordering::Release);
        add_tray_icon(hwnd, hicon);
        refresh_tray_icon(hwnd);
        tracing::info!(system_is_dark, use_light_icon, "Windows system tray started");

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        hwnd_slot.store(0, Ordering::Release);
    }
}

#[derive(Clone)]
pub(super) struct Handle {
    hwnd: Arc<AtomicIsize>,
    appearance: Arc<Mutex<(ThemeMode, TrayIconMode)>>,
}

impl Handle {
    pub(super) fn refresh_menu(&self) {}

    pub(super) fn set_appearance(&self, theme_mode: ThemeMode, tray_icon_mode: TrayIconMode) {
        *self.appearance.lock().unwrap_or_else(|e| e.into_inner()) = (theme_mode, tray_icon_mode);
        let raw_hwnd = self.hwnd.load(Ordering::Acquire);
        if raw_hwnd != 0 {
            unsafe {
                PostMessageW(raw_hwnd as HWND, WM_UPDATE_APPEARANCE, 0, 0);
            }
        }
    }
}

pub(super) fn start(
    tx: Sender<TrayEvent>,
    theme_mode: ThemeMode,
    tray_icon_mode: TrayIconMode,
) -> Handle {
    let hwnd = Arc::new(AtomicIsize::new(0));
    let appearance = Arc::new(Mutex::new((theme_mode, tray_icon_mode)));
    let handle = Handle {
        hwnd: hwnd.clone(),
        appearance: appearance.clone(),
    };
    let _ = thread::Builder::new()
        .name("pastepaw-tray".into())
        .spawn(move || run_tray(tx, hwnd, appearance));
    handle
}
