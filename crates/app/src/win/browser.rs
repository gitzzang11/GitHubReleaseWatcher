//! Finds installed browsers and opens addresses, files and installers.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use watcher_core::browsers::{self, Browser, KnownBrowser};
use windows_sys::Win32::System::Registry::{RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::registry::Hive;
use super::{registry, wide};

pub fn installed() -> Vec<Browser> {
    browsers::available(locate)
}

fn locate(browser: &KnownBrowser) -> Option<PathBuf> {
    let key = format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{}",
        browser.executable
    );
    let registered = [Hive::User, Hive::Machine]
        .into_iter()
        .flat_map(|hive| [(hive, RRF_SUBKEY_WOW6464KEY), (hive, RRF_SUBKEY_WOW6432KEY)])
        .filter_map(|(hive, view)| registry::text(hive, view, &key, ""))
        .map(|path| PathBuf::from(path.trim().trim_matches('"')));
    let usual = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|root| Path::new(&root).join(browser.usual_path));
    registered.chain(usual).find(|path| path.is_file())
}

/// Opens an https address in the chosen browser, or in the default one if that fails.
pub fn open(url: &str, browser_id: &str) -> bool {
    let Some(url) = browsers::openable(url) else {
        return false;
    };
    let installed = installed();
    let id = browsers::normalize(browser_id, &installed);
    let chosen = installed
        .iter()
        .find(|browser| browser.id == id)
        .and_then(|browser| browser.path.as_ref());
    // `openable` escaped every quote, so the address stays one argument.
    chosen.is_some_and(|path| execute(path.as_os_str(), &format!("\"{url}\""), None))
        || execute(OsStr::new(&url), "", None)
}

pub fn start_installer(path: &Path) -> bool {
    execute(path.as_os_str(), "", path.parent())
}

fn execute(file: &OsStr, arguments: &str, folder: Option<&Path>) -> bool {
    let (verb, file, arguments) = (wide("open"), wide(file), wide(arguments));
    let folder = folder.map(wide);
    // SAFETY: every string is NUL-terminated and outlives the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            arguments.as_ptr(),
            folder.as_ref().map_or(null(), |folder| folder.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}
