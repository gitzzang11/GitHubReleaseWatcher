//! The GitHub token lives in Windows Credential Manager, never in a file.

use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
use windows_sys::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};

use super::wide;

fn missing_is_ok<T>(value: T) -> io::Result<T> {
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
        Ok(value)
    } else {
        Err(error)
    }
}

pub fn read(target: &str) -> io::Result<Option<String>> {
    let target = wide(target);
    let mut found: *mut CREDENTIALW = null_mut();
    // SAFETY: on success `found` points at one credential that stays valid until CredFree.
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
            return missing_is_ok(None);
        }
        let size = (*found).CredentialBlobSize as usize;
        let token = (size > 0).then(|| {
            let bytes = std::slice::from_raw_parts((*found).CredentialBlob, size);
            let units: Vec<u16> = bytes
                .as_chunks()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        });
        CredFree(found.cast());
        Ok(token)
    }
}

/// An empty token removes the stored one.
pub fn save(target: &str, token: &str) -> io::Result<()> {
    let mut target = wide(target);
    let token = token.trim();
    if token.is_empty() {
        // SAFETY: the name is NUL-terminated.
        return match unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } {
            0 => missing_is_ok(()),
            _ => Ok(()),
        };
    }
    let mut blob: Vec<u8> = token.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut user = wide(std::env::var("USERNAME").unwrap_or_default());
    // SAFETY: a zeroed CREDENTIALW is valid, and every pointer set below outlives the call.
    unsafe {
        let mut credential: CREDENTIALW = std::mem::zeroed();
        credential.Type = CRED_TYPE_GENERIC;
        credential.TargetName = target.as_mut_ptr();
        credential.CredentialBlobSize = blob.len() as u32;
        credential.CredentialBlob = blob.as_mut_ptr();
        credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
        credential.UserName = user.as_mut_ptr();
        if CredWriteW(&credential, 0) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_replaces_and_removes_a_token() {
        let target = format!(
            "GitHubReleaseWatcher-test-{}/GitHubToken",
            std::process::id()
        );
        assert_eq!(read(&target).unwrap(), None);
        save(&target, " first ").unwrap();
        save(&target, "second-한글").unwrap();
        assert_eq!(read(&target).unwrap().as_deref(), Some("second-한글"));
        save(&target, "").unwrap();
        save(&target, "").unwrap();
        assert_eq!(read(&target).unwrap(), None);
    }
}
