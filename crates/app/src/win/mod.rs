//! Everything that calls Windows.

pub mod browser;
pub mod credential;
pub mod http;
pub mod instance;
pub mod programs;
pub mod registry;
pub mod shell;
pub mod startup;
pub mod toast;
pub mod window;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}
