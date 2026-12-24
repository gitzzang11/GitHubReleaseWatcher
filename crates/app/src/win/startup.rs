use std::io;

use super::registry;
use crate::identity::Identity;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn set(identity: &Identity, enabled: bool) -> io::Result<()> {
    let name = identity.startup_value();
    if enabled {
        registry::set_user_text(RUN, &name, &identity.command("--background")?)
    } else {
        registry::delete_user_value(RUN, &name)
    }
}
