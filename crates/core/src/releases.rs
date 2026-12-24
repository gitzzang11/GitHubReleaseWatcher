//! Applies GitHub's answers to a repository and decides when the user is told.

use chrono::{DateTime, FixedOffset};

use crate::github::{Answer, Release};
use crate::installed::Program;
use crate::model::{Repository, RepositoryStatus};
use crate::same;

/// A release the user has not been told about yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub previous: Option<String>,
    pub latest: String,
    pub url: String,
}

pub fn apply(
    repository: &mut Repository,
    answer: Answer,
    checked_at: DateTime<FixedOffset>,
) -> Option<Pending> {
    repository.last_checked_at = Some(checked_at);
    match answer {
        Answer::NotModified => {
            repository.status = if repository.latest_version.is_none() {
                RepositoryStatus::NoReleases
            } else {
                known_status(repository)
            };
            repository.status_message = None;
            unannounced(repository, repository.last_known_version.clone())
        }
        Answer::NoReleases { etag } => {
            repository.status = RepositoryStatus::NoReleases;
            repository.status_message = Some("공개된 Release가 없습니다".to_owned());
            repository.e_tag = etag.or(repository.e_tag.take());
            None
        }
        Answer::Release { release, etag } => {
            repository.e_tag = etag.or(repository.e_tag.take());
            apply_release(repository, release)
        }
        Answer::NotFound => fail(repository, "저장소를 찾을 수 없습니다"),
        Answer::Failed(message) => fail(repository, message),
    }
}

fn fail(repository: &mut Repository, message: &str) -> Option<Pending> {
    repository.status = RepositoryStatus::Failed;
    repository.status_message = Some(message.to_owned());
    None
}

fn apply_release(repository: &mut Repository, release: Release) -> Option<Pending> {
    let previous = repository
        .latest_version
        .replace(release.tag.clone())
        .filter(|version| !version.trim().is_empty());
    repository.latest_release_url = Some(release.url);
    repository.status_message = None;
    if previous.is_none() {
        // The first release seen is the starting point, not news.
        repository.last_known_version = Some(release.tag.clone());
        repository.last_notified_version = Some(release.tag);
        repository.status = known_status(repository);
        return None;
    }
    settle(repository);
    repository.status = known_status(repository);
    unannounced(repository, previous)
}

/// What is installed counts as seen, so unlinking later does not bring it back as news.
fn settle(repository: &mut Repository) {
    if repository.behind_installed() == Some(false)
        && let Some(latest) = repository.latest_version.clone()
    {
        repository.last_known_version = Some(latest.clone());
        repository.last_notified_version = Some(latest);
    }
}

fn known_status(repository: &Repository) -> RepositoryStatus {
    if repository.has_update() {
        RepositoryStatus::UpdateAvailable
    } else {
        RepositoryStatus::Current
    }
}

fn unannounced(repository: &Repository, previous: Option<String>) -> Option<Pending> {
    let latest = repository.latest_version.clone()?;
    let url = repository.latest_release_url.clone()?;
    let told = repository
        .last_notified_version
        .as_deref()
        .is_some_and(|version| same(version, &latest));
    // The card compares with what is installed, so the notification does too.
    let previous = match &repository.installed {
        Some(program) if repository.behind_installed().is_some() => Some(program.version.clone()),
        _ => previous,
    };
    (!told && repository.behind_installed() != Some(false)).then_some(Pending {
        previous,
        latest,
        url,
    })
}

pub fn mark_notified(repository: &mut Repository, version: &str) {
    if repository
        .latest_version
        .as_deref()
        .is_some_and(|latest| same(latest, version))
    {
        repository.last_notified_version = Some(version.to_owned());
    }
}

/// The user has seen the newest release. An installed program stays behind until it is updated.
pub fn acknowledge(repository: &mut Repository) {
    if let Some(latest) = repository.latest_version.clone() {
        repository.last_known_version = Some(latest.clone());
        repository.last_notified_version = Some(latest);
        repository.status = known_status(repository);
    }
}

pub fn set_installed(repository: &mut Repository, program: Option<Program>) {
    // The newest release is chosen differently once a program is known, so "not modified" would
    // keep a choice made without it. This also covers the first look of every run.
    if repository.installed.is_none() && program.is_some() {
        repository.e_tag = None;
    }
    repository.installed = program;
    settle(repository);
    // Failures and running checks say more than the versions do.
    if matches!(
        repository.status,
        RepositoryStatus::Current | RepositoryStatus::UpdateAvailable
    ) {
        repository.status = known_status(repository);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Local;

    fn repository() -> Repository {
        Repository::new("o", "r", "https://github.com/o/r")
    }

    fn check(repository: &mut Repository, answer: Answer) -> Option<Pending> {
        apply(repository, answer, Local::now().fixed_offset())
    }

    fn release(version: &str) -> Answer {
        Answer::Release {
            release: Release {
                tag: version.to_owned(),
                url: format!("https://github.com/o/r/releases/tag/{version}"),
            },
            etag: None,
        }
    }

    #[test]
    fn the_first_release_is_the_baseline_and_repeats_are_silent() {
        let mut repository = repository();
        assert_eq!(check(&mut repository, release("v1.0.0")), None);
        assert_eq!(repository.last_known_version.as_deref(), Some("v1.0.0"));
        assert_eq!(repository.last_notified_version.as_deref(), Some("v1.0.0"));
        assert_eq!(repository.status, RepositoryStatus::Current);
        assert_eq!(check(&mut repository, release("V1.0.0")), None);
        assert!(!repository.has_update());
    }

    #[test]
    fn a_new_release_stays_pending_until_it_was_delivered() {
        let mut repository = repository();
        check(&mut repository, release("v1.0.0"));
        let first = check(&mut repository, release("v1.1.0")).unwrap();
        assert_eq!(first.previous.as_deref(), Some("v1.0.0"));
        assert_eq!(repository.status, RepositoryStatus::UpdateAvailable);
        assert!(check(&mut repository, release("v1.1.0")).is_some());

        let unchanged = check(&mut repository, Answer::NotModified).unwrap();
        assert_eq!(unchanged.previous.as_deref(), Some("v1.0.0"));
        assert_eq!(unchanged.latest, "v1.1.0");

        mark_notified(&mut repository, "v1.1.0");
        assert_eq!(check(&mut repository, release("v1.1.0")), None);
        assert_eq!(check(&mut repository, Answer::NotModified), None);
        assert_eq!(repository.status, RepositoryStatus::UpdateAvailable);
    }

    #[test]
    fn acknowledging_clears_the_update_and_later_notifications() {
        let mut repository = repository();
        check(&mut repository, release("v1.0.0"));
        check(&mut repository, release("v1.1.0"));
        acknowledge(&mut repository);
        assert_eq!(repository.last_known_version.as_deref(), Some("v1.1.0"));
        assert_eq!(repository.status, RepositoryStatus::Current);
        assert_eq!(check(&mut repository, release("v1.1.0")), None);
    }

    #[test]
    fn the_installed_version_decides_until_the_program_is_updated() {
        let program = |version: &str| {
            Some(Program {
                version: version.to_owned(),
                ..Program::default()
            })
        };
        let mut repository = repository();
        repository.installed = program("0.9.0.0");
        assert_eq!(check(&mut repository, release("v1.0.0")), None);
        assert_eq!(repository.status, RepositoryStatus::UpdateAvailable);
        assert_eq!(repository.version_badge(), "0.9.0.0 → v1.0.0");
        acknowledge(&mut repository);
        assert_eq!(repository.status, RepositoryStatus::UpdateAvailable);

        repository.installed = None;
        repository.e_tag = Some("\"a\"".to_owned());
        set_installed(&mut repository, program("1.0.0"));
        assert_eq!(
            repository.e_tag, None,
            "the cached choice ignored the program"
        );
        assert_eq!(repository.status, RepositoryStatus::Current);
        assert_eq!(repository.version_badge(), "v1.0.0");

        set_installed(&mut repository, program("0.9.0"));
        let pending = check(&mut repository, release("v1.0.1")).unwrap();
        assert_eq!(pending.previous.as_deref(), Some("0.9.0"));
        // Updated, then unlinked: the installed release is not news again.
        set_installed(&mut repository, program("1.0.1"));
        set_installed(&mut repository, None);
        assert!(!repository.has_update());
        assert_eq!(check(&mut repository, Answer::NotModified), None);

        // Installed before the check found it: nothing to announce.
        set_installed(&mut repository, program("1.1.0"));
        assert_eq!(check(&mut repository, release("v1.1.0")), None);

        // A tag that cannot be compared falls back to what the user has seen.
        assert!(check(&mut repository, release("v2.0.0-beta")).is_some());
        assert_eq!(repository.status, RepositoryStatus::UpdateAvailable);
        assert_eq!(repository.version_badge(), "v1.1.0 → v2.0.0-beta");
    }

    #[test]
    fn failures_keep_the_known_versions_and_tag() {
        let mut repository = repository();
        check(&mut repository, release("v1.0.0"));
        repository.e_tag = Some("\"a\"".to_owned());
        check(&mut repository, Answer::Failed("GitHub 확인 실패"));
        assert_eq!(repository.status_text(), "GitHub 확인 실패");
        assert_eq!(repository.latest_version.as_deref(), Some("v1.0.0"));
        assert_eq!(
            check(&mut repository, Answer::NoReleases { etag: None }),
            None
        );
        assert_eq!(repository.status, RepositoryStatus::NoReleases);
        assert_eq!(repository.e_tag.as_deref(), Some("\"a\""));
        check(&mut repository, Answer::NotModified);
        assert_eq!(repository.status, RepositoryStatus::Current);
    }
}
