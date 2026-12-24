use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::Local;

const MAX_BYTES: u64 = 1_000_000;

/// Appends to `logs\app.log`. A log that cannot be written never stops the program.
pub struct Logger {
    path: PathBuf,
    gate: Mutex<()>,
}

impl Logger {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            gate: Mutex::new(()),
        }
    }

    pub fn info(&self, message: &str) {
        self.write("INFO", message);
    }

    pub fn error(&self, message: &str) {
        self.write("ERROR", message);
    }

    fn write(&self, level: &str, message: &str) {
        let _guard = self.gate.lock();
        let _ = self.append(level, message);
    }

    fn append(&self, level: &str, message: &str) -> io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        if fs::metadata(&self.path).is_ok_and(|file| file.len() >= MAX_BYTES) {
            let mut archive = self.path.clone().into_os_string();
            archive.push(".1");
            fs::rename(&self.path, archive)?;
        }
        let line = format!(
            "{} [{level}] {}\r\n",
            Local::now().format("%Y-%m-%d %H:%M:%S%.3f %:z"),
            message.replace(['\r', '\n'], " ")
        );
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(line.as_bytes())
    }
}
