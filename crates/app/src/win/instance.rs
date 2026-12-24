//! One running watcher per data folder.

use std::ptr::null;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::wide;
use crate::identity::Identity;

/// Holds the name for the life of the process.
pub struct Instance {
    show: HANDLE,
}

impl Instance {
    /// `None` when another watcher runs; it is asked to show its window if `show_other` is set.
    pub fn acquire(identity: &Identity, show_other: bool) -> Option<Self> {
        let (mutex, event) = (wide(identity.mutex()), wide(identity.show_event()));
        // SAFETY: both names are NUL-terminated. The handles stay open until the process ends,
        // except in the second instance, which closes its own.
        unsafe {
            let show = CreateEventW(null(), 0, 0, event.as_ptr());
            let mutex = CreateMutexW(null(), 0, mutex.as_ptr());
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if show_other {
                    AllowSetForegroundWindow(ASFW_ANY);
                    SetEvent(show);
                }
                CloseHandle(show);
                CloseHandle(mutex);
                return None;
            }
            Some(Self { show })
        }
    }

    /// Calls `show` each time the user starts the program again.
    pub fn on_show(&self, show: impl Fn() + Send + 'static) {
        let event = self.show as usize;
        std::thread::spawn(move || {
            // SAFETY: the event handle stays open until the process ends.
            while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                show();
            }
        });
    }
}
