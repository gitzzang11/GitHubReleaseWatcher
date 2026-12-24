use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};

use super::wide;

#[derive(Clone, Copy)]
pub enum Hive {
    User,
    Machine,
}

fn root(hive: Hive) -> HKEY {
    match hive {
        Hive::User => HKEY_CURRENT_USER,
        Hive::Machine => HKEY_LOCAL_MACHINE,
    }
}

/// Reads text with its environment variables expanded. An empty name is the key's default value.
pub fn text(hive: Hive, view: u32, key: &str, name: &str) -> Option<String> {
    let root = root(hive);
    let (key, name) = (wide(key), wide(name));
    let mut buffer = vec![0u16; 32 * 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the names are NUL-terminated and the buffer holds `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | view,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let length = (size as usize / 2).saturating_sub(1);
    (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length]))
}

pub fn number(hive: Hive, view: u32, key: &str, name: &str) -> Option<u32> {
    let root = root(hive);
    let (key, name) = (wide(key), wide(name));
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the names are NUL-terminated and `value` holds `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD | view,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

pub fn user_number(key: &str, name: &str) -> Option<u32> {
    number(Hive::User, 0, key, name)
}

/// The names of the keys below `key`; `view` is one of the `KEY_WOW64_*` flags.
pub fn subkeys(hive: Hive, view: u32, key: &str) -> Vec<String> {
    let key = wide(key);
    let mut handle: HKEY = null_mut();
    // SAFETY: the name is NUL-terminated and `handle` receives the opened key.
    let opened =
        unsafe { RegOpenKeyExW(root(hive), key.as_ptr(), 0, KEY_READ | view, &mut handle) };
    if opened != ERROR_SUCCESS {
        return Vec::new();
    }
    // Key names have at most 255 characters.
    let mut buffer = [0u16; 256];
    let names = (0..)
        .map_while(|index| {
            let mut length = buffer.len() as u32;
            // SAFETY: the handle is open and the buffer holds `length` characters.
            let status = unsafe {
                RegEnumKeyExW(
                    handle,
                    index,
                    buffer.as_mut_ptr(),
                    &mut length,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            (status == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length as usize]))
        })
        .collect();
    // SAFETY: the handle was opened above and is not used again.
    unsafe { RegCloseKey(handle) };
    names
}

/// Creates the key when it is missing.
pub fn set_user_text(key: &str, name: &str, value: &str) -> io::Result<()> {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: the names are NUL-terminated and the size covers `value` with its terminator.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    };
    check(status)
}

pub fn delete_user_value(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the names are NUL-terminated.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        status => check(status),
    }
}

fn check(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}
