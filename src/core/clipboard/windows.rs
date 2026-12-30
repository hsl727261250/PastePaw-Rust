//! Windows 11 26H2+ system clipboard listener using `AddClipboardFormatListener`.
//!
//! Runs a hidden message-only window (`HWND_MESSAGE`) on a dedicated thread so clipboard updates
//! arrive immediately without polling or stalling behind UI windows. Pre-existing clipboard
//! content at startup is ignored.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::ptr;
use std::thread;
use std::time::Duration;

use async_channel::Sender;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, MAX_PATH, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, PostQuitMessage, RegisterClassW, TranslateMessage,
    WM_CLIPBOARDUPDATE, WM_DESTROY, WNDCLASSW,
};

use crate::core::clip::{ContentHash, TimestampMs};

use super::{
    ClipboardEvent, ClipboardPayload, consume_oldest_self_write, consume_self_write,
    decode_dib_to_png, filter_text, normalize_source_app, path_to_file_uri, validate_image_png,
};

const OPEN_CLIPBOARD_RETRIES: usize = 5;
const OPEN_CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(15);

thread_local! {
    static CLIPBOARD_TX: RefCell<Option<Sender<ClipboardEvent>>> = const { RefCell::new(None) };
    static LAST_SEQUENCE: Cell<u32> = const { Cell::new(0) };
    static PNG_FORMAT: Cell<u32> = const { Cell::new(0) };
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn open(hwnd: HWND) -> Option<Self> {
        for attempt in 0..OPEN_CLIPBOARD_RETRIES {
            // SAFETY: `hwnd` is our valid message-only listener window.
            if unsafe { OpenClipboard(hwnd) } != 0 {
                return Some(Self);
            }
            if attempt + 1 < OPEN_CLIPBOARD_RETRIES {
                thread::sleep(OPEN_CLIPBOARD_RETRY_DELAY);
            }
        }
        None
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: Matches the successful `OpenClipboard` call in `ClipboardGuard::open`.
        unsafe {
            CloseClipboard();
        }
    }
}

/// Capture `(source_app, is_self_owner)` right at `WM_CLIPBOARDUPDATE` time before reading data.
fn capture_source_app() -> (String, bool) {
    // SAFETY: Win32 window queries take no pointers or return nullable handles checked below.
    let mut hwnd = unsafe { GetClipboardOwner() };
    if hwnd.is_null() {
        hwnd = unsafe { GetForegroundWindow() };
    }
    if hwnd.is_null() {
        return (String::new(), false);
    }

    let mut pid: u32 = 0;
    // SAFETY: `hwnd` is non-null and `pid` is a valid out-parameter.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return (String::new(), false);
    }
    if pid == std::process::id() {
        return (String::new(), true);
    }

    // SAFETY: Opening with `PROCESS_QUERY_LIMITED_INFORMATION` only queries the process path.
    let process: HANDLE = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return (String::new(), false);
    }

    let mut buf = vec![0u16; MAX_PATH as usize];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` is writable for `len` UTF-16 code units.
    let ok = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) };
    // SAFETY: `process` is a valid handle owned exclusively by this function.
    unsafe {
        CloseHandle(process);
    }
    if ok == 0 || len == 0 {
        return (String::new(), false);
    }

    let full_path = String::from_utf16_lossy(&buf[..len as usize]);
    let name = Path::new(&full_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&full_path);
    (normalize_source_app(name), false)
}

unsafe fn read_global_bytes(format: u32) -> Option<Vec<u8>> {
    let handle = unsafe { GetClipboardData(format) };
    if handle.is_null() {
        return None;
    }
    let hglobal = handle as HGLOBAL;
    let size = unsafe { GlobalSize(hglobal) };
    if size == 0 {
        return None;
    }
    let ptr = unsafe { GlobalLock(hglobal) } as *const u8;
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is locked for at least `size` bytes while `GlobalUnlock` has not been called.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
    unsafe {
        GlobalUnlock(hglobal);
    }
    Some(bytes)
}

unsafe fn read_image_png() -> Option<Vec<u8>> {
    let png_fmt = PNG_FORMAT.with(Cell::get);
    if png_fmt != 0 && unsafe { IsClipboardFormatAvailable(png_fmt) } != 0 {
        if let Some(bytes) = unsafe { read_global_bytes(png_fmt) } {
            return validate_image_png(bytes);
        }
    }

    for dib_fmt in [CF_DIBV5 as u32, CF_DIB as u32] {
        if unsafe { IsClipboardFormatAvailable(dib_fmt) } != 0
            && let Some(dib_bytes) = unsafe { read_global_bytes(dib_fmt) }
            && let Some(png_bytes) = decode_dib_to_png(&dib_bytes)
        {
            return Some(png_bytes);
        }
    }
    None
}

unsafe fn read_hdrop_uris() -> Option<String> {
    if unsafe { IsClipboardFormatAvailable(CF_HDROP as u32) } == 0 {
        return None;
    }
    let handle = unsafe { GetClipboardData(CF_HDROP as u32) };
    if handle.is_null() {
        return None;
    }
    let hdrop = handle as HDROP;
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, ptr::null_mut(), 0) };
    if count == 0 {
        return None;
    }

    let mut uris = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, idx, ptr::null_mut(), 0) };
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = unsafe { DragQueryFileW(hdrop, idx, buf.as_mut_ptr(), buf.len() as u32) };
        if copied > 0 {
            let path = String::from_utf16_lossy(&buf[..copied as usize]);
            uris.push(path_to_file_uri(&path));
        }
    }
    if uris.is_empty() {
        return None;
    }
    filter_text(uris.join("\n"))
}

unsafe fn read_unicode_text() -> Option<String> {
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT as u32) } == 0 {
        return None;
    }
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT as u32) };
    if handle.is_null() {
        return None;
    }
    let hglobal = handle as HGLOBAL;
    let byte_len = unsafe { GlobalSize(hglobal) };
    let word_len = byte_len / std::mem::size_of::<u16>();
    if word_len == 0 {
        return None;
    }
    let ptr = unsafe { GlobalLock(hglobal) } as *const u16;
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` points to `word_len` readable UTF-16 code units until `GlobalUnlock`.
    let words = unsafe { std::slice::from_raw_parts(ptr, word_len) };
    let end = words.iter().position(|&w| w == 0).unwrap_or(word_len);
    let text = String::from_utf16_lossy(&words[..end]);
    unsafe {
        GlobalUnlock(hglobal);
    }
    filter_text(text)
}

fn handle_clipboard_update(hwnd: HWND) {
    // SAFETY: `GetClipboardSequenceNumber` takes no arguments and is always safe to call.
    let seq = unsafe { GetClipboardSequenceNumber() };
    let prev_seq = LAST_SEQUENCE.with(Cell::get);
    if seq != 0 && seq == prev_seq {
        tracing::debug!(seq, "skipping duplicate WM_CLIPBOARDUPDATE sequence");
        return;
    }
    LAST_SEQUENCE.with(|cell| cell.set(seq));

    let (source_app, is_self) = capture_source_app();
    if is_self {
        tracing::debug!(seq, "suppressing self-owned clipboard update");
        consume_oldest_self_write();
        return;
    }

    let Some(_guard) = ClipboardGuard::open(hwnd) else {
        tracing::warn!(seq, "failed to open Windows clipboard after retries");
        return;
    };

    // Priority: Image > file:// URI (CF_HDROP) > plain text (CF_UNICODETEXT).
    let (payload, kind, bytes, hash) = if let Some(png_bytes) = unsafe { read_image_png() } {
        let bytes = png_bytes.len();
        let hash = ContentHash::from_bytes(&png_bytes);
        (ClipboardPayload::ImagePng(png_bytes), "image", bytes, hash)
    } else if let Some(uri_text) = unsafe { read_hdrop_uris() } {
        let bytes = uri_text.len();
        let hash = ContentHash::from_bytes(uri_text.as_bytes());
        (ClipboardPayload::Text(uri_text), "uri_list", bytes, hash)
    } else if let Some(text) = unsafe { read_unicode_text() } {
        let bytes = text.len();
        let hash = ContentHash::from_bytes(text.as_bytes());
        (ClipboardPayload::Text(text), "text", bytes, hash)
    } else {
        tracing::debug!(seq, "skipping WM_CLIPBOARDUPDATE with no supported payload");
        return;
    };

    drop(_guard);

    if consume_self_write(&hash) {
        tracing::debug!(
            seq,
            kind,
            hash = hash.0.get(..8).unwrap_or(&hash.0),
            "suppressing self-write clipboard echo"
        );
        return;
    }

    tracing::debug!(
        seq,
        kind,
        bytes,
        hash = hash.0.get(..8).unwrap_or(&hash.0),
        source_app = %source_app,
        "accepted WM_CLIPBOARDUPDATE event"
    );

    let event = ClipboardEvent {
        payload,
        source_app,
        created_at: TimestampMs::now(),
    };
    CLIPBOARD_TX.with(|cell| {
        if let Some(tx) = cell.borrow().as_ref() {
            let _ = tx.try_send(event);
        }
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            handle_clipboard_update(hwnd);
            0
        }
        WM_DESTROY => {
            // SAFETY: Unregister the listener installed for this window before exiting its loop.
            unsafe {
                RemoveClipboardFormatListener(hwnd);
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_listener(tx: Sender<ClipboardEvent>) {
    CLIPBOARD_TX.with(|cell| *cell.borrow_mut() = Some(tx));
    LAST_SEQUENCE.with(|cell| cell.set(unsafe { GetClipboardSequenceNumber() }));
    let png_name = wide_null("PNG");
    PNG_FORMAT.with(|cell| cell.set(unsafe { RegisterClipboardFormatW(png_name.as_ptr()) }));

    let class_name = wide_null("PastePawClipboardListener");
    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: ptr::null_mut(),
        hCursor: ptr::null_mut(),
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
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
        )
    };
    if hwnd.is_null() {
        tracing::error!("failed to create Windows clipboard listener window");
        return;
    }

    if unsafe { AddClipboardFormatListener(hwnd) } == 0 {
        tracing::error!("AddClipboardFormatListener failed");
        return;
    }

    tracing::info!("Windows clipboard listener started");

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub(super) fn start(tx: Sender<ClipboardEvent>) {
    let _ = thread::Builder::new()
        .name("pastepaw-clipboard".into())
        .spawn(move || run_listener(tx));
}
