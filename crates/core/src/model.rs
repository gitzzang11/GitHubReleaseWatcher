//! The stored settings and repositories. Names, numbers and order match the files the C# version
//! (1.x) wrote, so either version can open the other's data.

use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::installed::{self, Program};
use crate::same;

pub const CHECK_INTERVALS: [u32; 5] = [15, 30, 60, 180, 360];
const DEFAULT_INTERVAL: u32 = 30;
pub const SYSTEM_BROWSER: &str = "system";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i64", into = "u8")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl From<i64> for ThemeMode {
    fn from(value: i64) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }
}

impl From<ThemeMode> for u8 {
    fn from(value: ThemeMode) -> Self {
        value as u8
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub run_at_startup: bool,
    pub minimize_to_tray_on_close: bool,
    pub check_interval_minutes: u32,
    pub include_prereleases: bool,
    pub theme_mode: ThemeMode,
    pub release_browser_id: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            run_at_startup: false,
            minimize_to_tray_on_close: true,
            check_interval_minutes: DEFAULT_INTERVAL,
            include_prereleases: false,
            theme_mode: ThemeMode::System,
            release_browser_id: SYSTEM_BROWSER.to_owned(),
        }
    }
}

impl Settings {
    pub fn normalize(&mut self) {
        if !CHECK_INTERVALS.contains(&self.check_interval_minutes) {
            self.check_interval_minutes = DEFAULT_INTERVAL;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i64", into = "u8")]
pub enum RepositoryStatus {
    Current,
    UpdateAvailable,
    #[default]
    Checking,
    Failed,
    NoReleases,
}

impl From<i64> for RepositoryStatus {
    fn from(value: i64) -> Self {
        match value {
            0 => Self::Current,
            1 => Self::UpdateAvailable,
            2 => Self::Checking,
            4 => Self::NoReleases,
            _ => Self::Failed,
        }
    }
}

impl From<RepositoryStatus> for u8 {
    fn from(value: RepositoryStatus) -> Self {
        value as u8
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub owner: String,
    pub repository: String,
    pub repository_url: String,
    pub last_known_version: Option<String>,
    pub latest_version: Option<String>,
    pub latest_release_url: Option<String>,
    pub last_notified_version: Option<String>,
    pub last_checked_at: Option<DateTime<FixedOffset>>,
    pub e_tag: Option<String>,
    #[serde(default)]
    pub status: RepositoryStatus,
    pub status_message: Option<String>,
    /// The installed program the user chose: `None` finds it, an empty name means none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_app: Option<String>,
    /// Read from Windows on every run.
    #[serde(skip)]
    pub installed: Option<Program>,
}

impl Repository {
    pub fn new(owner: &str, repository: &str, url: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            owner: owner.to_owned(),
            repository: repository.to_owned(),
            repository_url: url.to_owned(),
            last_known_version: None,
            latest_version: None,
            latest_release_url: None,
            last_notified_version: None,
            last_checked_at: None,
            e_tag: None,
            status: RepositoryStatus::Checking,
            status_message: None,
            installed_app: None,
            installed: None,
        }
    }

    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.repository)
    }

    /// Whether the newest release is newer than the installed program. `None` without one, or when
    /// the two versions cannot be compared.
    pub fn behind_installed(&self) -> Option<bool> {
        let latest = installed::number(self.latest_version.as_deref()?)?;
        Some(latest > installed::number(&self.installed.as_ref()?.version)?)
    }

    /// The installed version decides when there is one; otherwise what the user has seen.
    pub fn has_update(&self) -> bool {
        self.behind_installed().unwrap_or_else(|| {
            match (&self.latest_version, &self.last_known_version) {
                (Some(latest), Some(known)) => !same(latest, known),
                _ => false,
            }
        })
    }

    /// The version shown next to the name, or both versions while an update is waiting.
    pub fn version_badge(&self) -> String {
        let current = match &self.installed {
            Some(program) if self.behind_installed().is_some() => Some(&program.version),
            _ => self.last_known_version.as_ref(),
        };
        match (current, &self.latest_version) {
            (Some(current), Some(latest)) if self.has_update() => format!("{current} → {latest}"),
            (_, Some(latest)) => latest.clone(),
            (current, None) => current.cloned().unwrap_or_default(),
        }
    }

    pub fn status_text(&self) -> String {
        match self.status {
            RepositoryStatus::Current => "최신",
            RepositoryStatus::UpdateAvailable => "업데이트 있음",
            RepositoryStatus::Checking => "확인 중",
            RepositoryStatus::Failed => self.status_message.as_deref().unwrap_or("확인 실패"),
            RepositoryStatus::NoReleases => "Release 없음",
        }
        .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by the C# version 1.0.10.
    const STORED: &str = r#"[
  {
    "id": "b929ee93-efee-4407-b809-f39c0b4f12ab",
    "owner": "o",
    "repository": "r",
    "repositoryUrl": "https://github.com/o/r",
    "lastKnownVersion": "v0.4.2",
    "latestVersion": "v0.5.0",
    "latestReleaseUrl": "https://github.com/o/r/releases/tag/v0.5.0",
    "lastNotifiedVersion": "v0.4.2",
    "lastCheckedAt": "2026-12-24T14:44:45.9655878+09:00",
    "eTag": "\u002222923ce9\u0022",
    "status": 1,
    "statusMessage": null
  }
]"#;

    #[test]
    fn reads_repositories_the_previous_version_wrote_and_keeps_the_same_keys() {
        let repositories: Vec<Repository> = serde_json::from_str(STORED).unwrap();
        let first = &repositories[0];
        assert_eq!(first.e_tag.as_deref(), Some("\"22923ce9\""));
        assert_eq!(first.status, RepositoryStatus::UpdateAvailable);
        assert_eq!(first.version_badge(), "v0.4.2 → v0.5.0");
        assert_eq!(
            first.last_checked_at.unwrap().timestamp_subsec_nanos(),
            965_587_800
        );

        let written = serde_json::to_string_pretty(&repositories).unwrap();
        let keys = |text: &str| -> Vec<String> {
            text.lines()
                .filter_map(|line| line.trim().split_once("\": "))
                .map(|(key, _)| key.to_owned())
                .collect()
        };
        assert_eq!(keys(&written), keys(STORED));
        assert_eq!(
            serde_json::from_str::<Vec<Repository>>(&written).unwrap(),
            repositories
        );
    }

    #[test]
    fn reads_settings_and_repairs_an_unknown_interval() {
        let mut settings: Settings = serde_json::from_str(
            r#"{"runAtStartup":true,"checkIntervalMinutes":7,"themeMode":2,"releaseBrowserId":"chrome"}"#,
        )
        .unwrap();
        settings.normalize();
        assert_eq!(settings.check_interval_minutes, 30);
        assert_eq!(settings.theme_mode, ThemeMode::Dark);
        assert!(settings.minimize_to_tray_on_close && settings.run_at_startup);
        assert_eq!(
            serde_json::to_string(&settings).unwrap(),
            r#"{"runAtStartup":true,"minimizeToTrayOnClose":true,"checkIntervalMinutes":30,"includePrereleases":false,"themeMode":2,"releaseBrowserId":"chrome"}"#
        );
    }
}
