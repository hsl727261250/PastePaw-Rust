//! Windows 11 26H2+ runtime environment lookup via the registry.

use std::env;
use std::ptr;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};

use super::{PlatformInfo, format_windows_build, format_windows_os};

const CURRENT_VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_reg_string(value_name: &str) -> Option<String> {
    let subkey = wide_null(CURRENT_VERSION_KEY);
    let value = wide_null(value_name);
    let mut byte_len: u32 = 0;

    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS || byte_len == 0 {
        return None;
    }

    let word_len = (byte_len as usize).div_ceil(std::mem::size_of::<u16>());
    let mut buf = vec![0u16; word_len];
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..len]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn read_reg_u32(value_name: &str) -> Option<u32> {
    let subkey = wide_null(CURRENT_VERSION_KEY);
    let value = wide_null(value_name);
    let mut data: u32 = 0;
    let mut byte_len = std::mem::size_of::<u32>() as u32;

    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut byte_len,
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

pub(super) fn collect() -> PlatformInfo {
    let display_version = read_reg_string("DisplayVersion");
    let current_build = read_reg_string("CurrentBuild");
    let ubr = read_reg_u32("UBR");

    PlatformInfo {
        os: format_windows_os(display_version.as_deref(), current_build.as_deref()),
        arch: env::consts::ARCH,
        desktop: None,
        session_type: None,
        shell_helper_version: None,
        build: format_windows_build(current_build.as_deref(), ubr),
    }
}
