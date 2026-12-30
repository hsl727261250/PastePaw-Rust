//! Windows 11 26H2+ per-session single-instance lock using a `Local\` named mutex.

use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE,
};
use windows_sys::Win32::System::Threading::CreateMutexW;

use super::AcquireResult;

const MUTEX_NAME: &str = r"Local\pastepaw-rust-single-instance";

/// Keeps the named mutex handle open for the lifetime of the process.
pub struct InstanceGuard {
    handle: HANDLE,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(super) fn acquire() -> AcquireResult {
    let name = wide_null(MUTEX_NAME);
    // SAFETY: `name` is a valid null-terminated UTF-16 string and `lpmutexattributes` is null.
    let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        let err = unsafe { GetLastError() };
        return AcquireResult::Failed(format!("CreateMutexW failed (error {err})"));
    }

    let last_error = unsafe { GetLastError() };
    if last_error == ERROR_ALREADY_EXISTS {
        tracing::debug!(mutex = MUTEX_NAME, "Windows single-instance mutex already exists");
        unsafe {
            CloseHandle(handle);
        }
        return AcquireResult::AlreadyRunning;
    }

    tracing::debug!(mutex = MUTEX_NAME, "acquired Windows single-instance mutex");
    AcquireResult::Acquired(InstanceGuard { handle })
}
