//! Reads the programs Windows lists as installed.

use watcher_core::installed::Program;
use windows_sys::Win32::System::Registry::{
    KEY_WOW64_32KEY, KEY_WOW64_64KEY, RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY,
};

use super::registry::{self, Hive};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

pub fn installed() -> Vec<Program> {
    let places = [Hive::User, Hive::Machine].into_iter().flat_map(|hive| {
        [
            (hive, KEY_WOW64_64KEY, RRF_SUBKEY_WOW6464KEY),
            (hive, KEY_WOW64_32KEY, RRF_SUBKEY_WOW6432KEY),
        ]
    });
    let mut programs = Vec::new();
    for (hive, view, value_view) in places {
        for entry in registry::subkeys(hive, view, UNINSTALL) {
            let key = format!(r"{UNINSTALL}\{entry}");
            // Parts of Windows and of other programs, which Windows' own list hides too.
            if registry::number(hive, value_view, &key, "SystemComponent") == Some(1) {
                continue;
            }
            let text = |name| registry::text(hive, value_view, &key, name);
            let (Some(name), Some(version)) = (text("DisplayName"), text("DisplayVersion")) else {
                continue;
            };
            programs.push(Program {
                name,
                version,
                urls: ["URLInfoAbout", "URLUpdateInfo", "HelpLink"]
                    .into_iter()
                    .filter_map(text)
                    .collect(),
            });
        }
    }
    programs
}
