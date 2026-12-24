//! What Slint does not offer for the main window.

use std::ptr::{null, null_mut};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnableMenuItem, GetCursorPos, GetSystemMenu, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsZoomed,
    MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MF_ENABLED, MF_GRAYED, MessageBoxW, PostMessageW,
    SC_MAXIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, SPI_GETWORKAREA, SW_RESTORE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_SYSCOMMAND,
};

use super::{registry, wide};

fn handle(window: &slint::Window) -> Option<HWND> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as HWND),
        _ => None,
    }
}

/// Windows 11 rounds the corners and adds the shadow; Windows 10 ignores the request.
pub fn round_corners(window: &slint::Window) {
    let Some(window) = handle(window) else {
        return;
    };
    let preference = DWMWCP_ROUND;
    // SAFETY: the pointer and size describe `preference`.
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const preference).cast(),
            size_of_val(&preference) as u32,
        );
    }
}

/// Raises the window even when Windows refuses to hand over the keyboard focus.
pub fn bring_to_front(window: &slint::Window) {
    let Some(window) = handle(window) else {
        return;
    };
    // SAFETY: the window belongs to this thread.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        for order in [HWND_TOPMOST, HWND_NOTOPMOST] {
            SetWindowPos(window, order, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        SetForegroundWindow(window);
    }
}

/// The menu Windows shows for a right click on an ordinary title bar.
pub fn show_system_menu(window: &slint::Window) {
    let Some(window) = handle(window) else {
        return;
    };
    // SAFETY: the window belongs to this thread and owns the menu.
    unsafe {
        let menu = GetSystemMenu(window, 0);
        if menu.is_null() {
            return;
        }
        let maximized = IsZoomed(window) != 0;
        for (command, enabled) in [
            (SC_RESTORE, maximized),
            (SC_MOVE, !maximized),
            (SC_SIZE, !maximized),
            (SC_MAXIMIZE, !maximized),
        ] {
            EnableMenuItem(menu, command, if enabled { MF_ENABLED } else { MF_GRAYED });
        }
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            null(),
        );
        if command != 0 {
            PostMessageW(window, WM_SYSCOMMAND, command as usize, 0);
        }
    }
}

/// Where a window of this logical size sits in the middle of the primary work area.
pub fn centered(width: f32, height: f32) -> Option<slint::PhysicalPosition> {
    let mut area = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: SPI_GETWORKAREA writes one RECT.
    let (found, dpi) = unsafe {
        (
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0),
            GetDpiForSystem(),
        )
    };
    let scale = dpi as f32 / 96.0;
    let middle = |start: i32, end: i32, size: f32| {
        start + ((end - start - (size * scale) as i32) / 2).max(0)
    };
    (found != 0).then(|| {
        slint::PhysicalPosition::new(
            middle(area.left, area.right, width),
            middle(area.top, area.bottom, height),
        )
    })
}

pub fn system_uses_dark_theme() -> bool {
    registry::user_number(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    ) == Some(0)
}

pub fn error_box(message: &str) {
    let (title, message) = (wide("GitHub Release Watcher"), wide(message));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(
            null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}
