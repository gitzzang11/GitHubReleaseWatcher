//! JSON files that are replaced in one step, so a crash never leaves half a file.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

pub enum Loaded<T> {
    Value(T),
    Missing,
    /// The content could not be used and was moved to this path, so saving cannot destroy it.
    Broken(PathBuf),
}

/// An error means the file is there but could not be read or set aside; it must not be replaced.
pub fn load<T: DeserializeOwned>(path: &Path) -> io::Result<Loaded<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Loaded::Missing),
        Err(error) => return Err(error),
    };
    let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    if let Ok(value) = serde_json::from_slice(json) {
        return Ok(Loaded::Value(value));
    }
    let aside = (1..)
        .map(|number| with_suffix(path, &format!(".broken-{number}")))
        .find(|candidate| !candidate.exists())
        .expect("an unused name exists");
    fs::rename(path, &aside)?;
    Ok(Loaded::Broken(aside))
}

pub fn save<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let json = serde_json::to_string_pretty(value)?.replace('\n', "\r\n");
    let temporary = with_suffix(path, ".tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(json.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Settings;

    #[test]
    fn saves_and_loads_without_leaving_other_files() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("nested/settings.json");
        assert!(matches!(load::<Settings>(&path), Ok(Loaded::Missing)));
        let settings = Settings {
            check_interval_minutes: 15,
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        save(&path, &settings).unwrap();
        assert!(matches!(load::<Settings>(&path), Ok(Loaded::Value(value)) if value == settings));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_broken_file_is_kept_under_another_name() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        for number in 1..=2 {
            fs::write(&path, format!("{{ broken {number}")).unwrap();
            let Ok(Loaded::Broken(aside)) = load::<Settings>(&path) else {
                panic!("must be reported as broken");
            };
            assert_eq!(
                fs::read_to_string(aside).unwrap(),
                format!("{{ broken {number}")
            );
            assert!(!path.exists());
        }
    }
}
