//! The names this program uses in Windows. Version 1.x used the same ones, so both versions share
//! data and never run side by side. A run with its own data folder gets its own names instead and
//! leaves the installed program's registration alone.

use std::path::{Path, PathBuf};

const APP: &str = "GitHubReleaseWatcher";
const GUID: &str = "A0D24D99-36D5-4D1A-82BE-018F67B92C3D";
const ACTIVATOR: u128 = 0x6f1c2a7e_53d4_4b0e_9c86_2f7be1a4d590;

pub struct Identity {
    pub data: PathBuf,
    /// The folder given on the command line; programs Windows starts for this run need it too.
    custom: Option<PathBuf>,
    suffix: String,
    hash: u64,
}

impl Identity {
    pub fn installed() -> Option<Self> {
        let local = std::env::var_os("LOCALAPPDATA")?;
        Some(Self {
            data: Path::new(&local).join(APP),
            custom: None,
            suffix: String::new(),
            hash: 0,
        })
    }

    pub fn for_folder(folder: &Path) -> std::io::Result<Self> {
        // `components` drops a trailing separator, so both spellings name the same run.
        let folder: PathBuf = std::path::absolute(folder)?.components().collect();
        // FNV-1a: the names must stay the same from run to run.
        let hash = folder
            .to_string_lossy()
            .to_lowercase()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        Ok(Self {
            data: folder.clone(),
            custom: Some(folder),
            suffix: format!("-{hash:016x}"),
            hash,
        })
    }

    pub fn mutex(&self) -> String {
        format!(r"Local\{APP}.{GUID}{}", self.suffix)
    }

    pub fn show_event(&self) -> String {
        format!(r"Local\{APP}.ShowWindow.{GUID}{}", self.suffix)
    }

    pub fn credential(&self) -> String {
        format!("{APP}{}/GitHubToken", self.suffix)
    }

    pub fn startup_value(&self) -> String {
        format!("{APP}{}", self.suffix)
    }

    pub fn toast_app_id(&self) -> String {
        format!("{APP}{}", self.suffix)
    }

    pub fn activator(&self) -> u128 {
        ACTIVATOR ^ u128::from(self.hash)
    }

    /// How Windows starts this program again with the same data.
    pub fn command(&self, arguments: &str) -> std::io::Result<String> {
        let mut command = format!("\"{}\"", std::env::current_exe()?.display());
        if let Some(folder) = &self.custom {
            let folder = folder.display().to_string();
            // Only a drive root still ends in a backslash, which would escape the quote.
            let escape = if folder.ends_with('\\') { "\\" } else { "" };
            command.push_str(&format!(" --data-dir \"{folder}{escape}\""));
        }
        if !arguments.is_empty() {
            command.push(' ');
            command.push_str(arguments);
        }
        Ok(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installed_program_uses_the_names_of_version_1() {
        let identity = Identity::installed().unwrap();
        assert!(identity.data.ends_with("GitHubReleaseWatcher"));
        assert_eq!(
            identity.mutex(),
            r"Local\GitHubReleaseWatcher.A0D24D99-36D5-4D1A-82BE-018F67B92C3D"
        );
        assert_eq!(
            identity.show_event(),
            r"Local\GitHubReleaseWatcher.ShowWindow.A0D24D99-36D5-4D1A-82BE-018F67B92C3D"
        );
        assert_eq!(identity.credential(), "GitHubReleaseWatcher/GitHubToken");
        assert_eq!(identity.startup_value(), "GitHubReleaseWatcher");
        assert!(
            identity
                .command("--background")
                .unwrap()
                .ends_with(".exe\" --background")
        );
    }

    #[test]
    fn another_data_folder_shares_no_name_with_the_installed_program() {
        let installed = Identity::installed().unwrap();
        let other = Identity::for_folder(Path::new(r"C:\Temp\Watcher")).unwrap();
        assert_ne!(other.mutex(), installed.mutex());
        assert_ne!(other.credential(), installed.credential());
        assert_ne!(other.startup_value(), installed.startup_value());
        assert_ne!(other.activator(), installed.activator());
        assert_eq!(
            other.mutex(),
            Identity::for_folder(Path::new(r"c:\temp\watcher"))
                .unwrap()
                .mutex()
        );
        let trailing = Identity::for_folder(Path::new("C:\\Temp\\Watcher\\")).unwrap();
        assert_eq!(trailing.mutex(), other.mutex());
        for identity in [other, trailing] {
            let command = identity.command("").unwrap();
            assert!(command.ends_with(r#" --data-dir "C:\Temp\Watcher""#));
        }
        let root = Identity::for_folder(Path::new("C:\\")).unwrap();
        assert!(root.command("").unwrap().ends_with(r#" --data-dir "C:\\""#));
    }
}
