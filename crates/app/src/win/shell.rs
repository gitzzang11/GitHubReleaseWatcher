//! A hidden window on the UI thread: it owns the tray icon and hears about the session, the theme
//! and Windows shutting down.

use std::cell::Cell;
use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop, SwitchDesktop,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, GetCursorPos,
    GetSystemMetrics, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MF_SEPARATOR, MF_STRING,
    PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
    SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CONTEXTMENU,
    WM_ENDSESSION, WM_LBUTTONDBLCLK, WM_NULL, WM_SETTINGCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW,
};

use super::wide;

const TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
const TITLE: &str = "GitHub Release Watcher";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    Open,
    Check,
    Exit,
    BalloonClicked,
    SessionChanged,
    SettingsChanged,
}

thread_local! {
    static HANDLER: Cell<Option<fn(ShellEvent)>> = const { Cell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

fn emit(event: ShellEvent) {
    if let Some(handler) = HANDLER.get() {
        handler(event);
    }
}

pub struct Shell {
    window: HWND,
}

impl Shell {
    /// `handler` runs inside the window procedure, so it must only pass the event on.
    pub fn create(handler: fn(ShellEvent)) -> io::Result<Self> {
        let class = wide("GitHubReleaseWatcher.Shell");
        let title = wide(TITLE);
        let taskbar_created = wide("TaskbarCreated");
        HANDLER.set(Some(handler));
        // SAFETY: the strings are NUL-terminated and outlive the calls; the window procedure stays
        // valid for the life of the program.
        unsafe {
            TASKBAR_CREATED.set(RegisterWindowMessageW(taskbar_created.as_ptr()));
            let module = GetModuleHandleW(null());
            let mut definition: WNDCLASSW = std::mem::zeroed();
            definition.lpfnWndProc = Some(procedure);
            definition.hInstance = module;
            definition.lpszClassName = class.as_ptr();
            RegisterClassW(&definition);
            // Not a message-only window: those miss broadcasts such as TaskbarCreated.
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error());
            }
            WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
            add_icon(window);
            Ok(Self { window })
        }
    }

    /// The notification used when Windows toasts are not available.
    pub fn balloon(&self, title: &str, text: &str) -> bool {
        let mut data = icon_data(self.window);
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        copy(&mut data.szInfoTitle, title);
        copy(&mut data.szInfo, text);
        // SAFETY: `data` is fully initialised.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) != 0 }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // SAFETY: `data` names the icon this window added.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(self.window)) };
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: a zeroed NOTIFYICONDATAW is valid.
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = ICON_ID;
    data
}

fn copy(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    for (slot, unit) in target[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

fn add_icon(window: HWND) {
    let mut data = icon_data(window);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = TRAY;
    data.hIcon = small_icon();
    copy(&mut data.szTip, TITLE);
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: `data` is fully initialised.
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &data);
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
}

fn small_icon() -> HICON {
    // SAFETY: resource 1 is the program's own icon group.
    unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
    }
}

fn show_menu(window: HWND) {
    let items = [
        (ShellEvent::Open, "열기"),
        (ShellEvent::Check, "지금 업데이트 확인"),
        (ShellEvent::Exit, "종료"),
    ];
    // SAFETY: the menu is destroyed below and its texts are copied by AppendMenuW.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        for (index, (event, text)) in items.iter().enumerate() {
            if *event == ShellEvent::Exit {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
            }
            AppendMenuW(menu, MF_STRING, index + 1, wide(text).as_ptr());
        }
        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        // Without these two calls the menu would not close when the user clicks elsewhere.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen
    };
    if let Some((event, _)) = usize::try_from(chosen - 1).ok().and_then(|i| items.get(i)) {
        emit(*event);
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        TRAY => match lparam as u32 & 0xffff {
            WM_CONTEXTMENU => show_menu(window),
            WM_LBUTTONDBLCLK => emit(ShellEvent::Open),
            NIN_BALLOONUSERCLICK => emit(ShellEvent::BalloonClicked),
            _ => {}
        },
        WM_WTSSESSION_CHANGE => emit(ShellEvent::SessionChanged),
        WM_SETTINGCHANGE => emit(ShellEvent::SettingsChanged),
        // Windows is shutting down, or an installer is replacing the program.
        WM_ENDSESSION if wparam != 0 => emit(ShellEvent::Exit),
        _ if message != 0 && message == TASKBAR_CREATED.get() => add_icon(window),
        // SAFETY: the arguments are passed on unchanged.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

/// False while the screen is locked or a secure prompt covers the desktop.
pub fn desktop_available() -> bool {
    // SAFETY: the handle is closed once.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            return false;
        }
        let available = SwitchDesktop(desktop) != 0;
        CloseDesktop(desktop);
        available
    }
}
