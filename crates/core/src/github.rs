//! Asks GitHub for a repository's newest release.

use std::io::{self, Read};
use std::time::Duration;

use chrono::{DateTime, FixedOffset};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::http::{self, HttpError, Request, Response, Transport};
use crate::installed;
use crate::model::Repository;
use crate::notes::Note;
use crate::same;

const API_HOST: &str = "api.github.com";
const TIMEOUT: Duration = Duration::from_secs(20);
/// Thirty releases with their notes stay far below this.
const MAX_JSON_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Release {
        release: Release,
        etag: Option<String>,
    },
    NotModified,
    NoReleases {
        etag: Option<String>,
    },
    NotFound,
    /// A rate limit or any other failure, with the text shown to the user.
    Failed(&'static str),
}

#[derive(Deserialize)]
struct ReleaseDto {
    tag_name: Option<String>,
    html_url: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<DateTime<FixedOffset>>,
    created_at: Option<DateTime<FixedOffset>>,
}

const NO_TAG: &str = "(버전 없음)";

fn get_releases(
    transport: &dyn Transport,
    repository: &Repository,
    token: Option<&str>,
    etag: Option<String>,
) -> Result<Response, &'static str> {
    let mut url = api_url(&[
        "repos",
        &repository.owner,
        &repository.repository,
        "releases",
    ]);
    url.set_query(Some("per_page=30"));
    get_api(transport, url, token, etag).map_err(|error| match error {
        HttpError::Timeout => "GitHub 응답 시간이 초과됐습니다",
        HttpError::Network => "네트워크 연결을 확인해 주세요",
        HttpError::Untrusted => "GitHub 확인 실패",
    })
}

fn refusal(response: &Response) -> Option<&'static str> {
    if response.is_rate_limited() {
        Some("GitHub 요청 한도에 도달했습니다")
    } else if !response.is_success() {
        Some("GitHub 확인 실패")
    } else {
        None
    }
}

/// Published releases, newest first.
fn read_releases(response: Response) -> Result<Vec<ReleaseDto>, &'static str> {
    let mut releases: Vec<ReleaseDto> = read_json(response).map_err(|error| match error {
        ReadError::Timeout => "GitHub 응답 시간이 초과됐습니다",
        ReadError::Network => "네트워크 연결을 확인해 주세요",
        ReadError::Malformed => "GitHub 응답을 읽을 수 없습니다",
    })?;
    releases.retain(|release| !release.draft);
    releases.sort_by_key(|release| std::cmp::Reverse(release.published_at.or(release.created_at)));
    Ok(releases)
}

pub fn latest_release(
    transport: &dyn Transport,
    repository: &Repository,
    include_prereleases: bool,
    token: Option<&str>,
) -> Answer {
    let etag = repository.e_tag.as_deref().and_then(strong_tag);
    let response = match get_releases(transport, repository, token, etag) {
        Ok(response) => response,
        Err(message) => return Answer::Failed(message),
    };
    match response.status {
        304 => return Answer::NotModified,
        404 => return Answer::NotFound,
        _ => {
            if let Some(message) = refusal(&response) {
                return Answer::Failed(message);
            }
        }
    }

    let etag = response.etag.as_deref().and_then(strong_tag);
    let releases = match read_releases(response) {
        Ok(releases) => releases,
        Err(message) => return Answer::Failed(message),
    };
    let mut wanted = releases
        .into_iter()
        .filter(|release| include_prereleases || !release.prerelease)
        .peekable();
    let number = |release: &ReleaseDto| release.tag_name.as_deref().and_then(installed::number);
    // An older branch's fix published last must not look older than what is installed.
    let by_number = repository.installed.is_some() && wanted.peek().and_then(number).is_some();
    let latest = if by_number {
        // Reversed, so the newest of equal numbers wins.
        wanted
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .max_by_key(number)
    } else {
        wanted.next()
    };
    match latest {
        Some(latest) => Answer::Release {
            release: Release {
                tag: latest.tag_name.unwrap_or_else(|| NO_TAG.to_owned()),
                url: latest
                    .html_url
                    .unwrap_or_else(|| repository.repository_url.clone()),
            },
            etag,
        },
        None => Answer::NoReleases { etag },
    }
}

/// What the releases the user has not seen say, or the newest one when nothing is waiting.
pub fn release_notes(
    transport: &dyn Transport,
    repository: &Repository,
    include_prereleases: bool,
    token: Option<&str>,
) -> Result<Vec<Note>, &'static str> {
    let response = get_releases(transport, repository, token, None)?;
    if response.status == 404 {
        return Err("저장소를 찾을 수 없습니다");
    }
    if let Some(message) = refusal(&response) {
        return Err(message);
    }
    let installed = repository
        .installed
        .as_ref()
        .filter(|_| repository.behind_installed().is_some())
        .and_then(|program| installed::number(&program.version));
    let known = repository.last_known_version.as_deref();
    let mut releases = read_releases(response)?;
    let wanted = |release: &ReleaseDto| include_prereleases || !release.prerelease;
    let mut passed = false;
    let unseen: Vec<bool> = releases
        .iter()
        // Before filtering, so a seen prerelease still ends the list.
        .map(|release| {
            let tag = release.tag_name.as_deref().unwrap_or(NO_TAG);
            match (installed, installed::number(tag)) {
                // Older branches publish in between, so a lower number does not end the list.
                (Some(installed), Some(number)) => {
                    passed |= number <= installed;
                    number > installed
                }
                (Some(_), None) => !passed,
                (None, _) => {
                    passed |= known.is_some_and(|known| same(tag, known));
                    !passed
                }
            }
        })
        .collect();
    let newest = releases.iter().position(wanted);
    let mut keep: Vec<bool> = releases
        .iter()
        .zip(unseen)
        .map(|(release, unseen)| repository.has_update() && unseen && wanted(release))
        .collect();
    // The card still shows the newest one when the seen version is a hidden prerelease above it.
    if let Some(newest) = newest
        && !keep.contains(&true)
    {
        keep[newest] = true;
    }
    let mut keep = keep.into_iter();
    releases.retain(|_| keep.next() == Some(true));
    Ok(releases
        .into_iter()
        .map(|release| Note {
            tag: release.tag_name.unwrap_or_else(|| NO_TAG.to_owned()),
            body: release.body.unwrap_or_default(),
        })
        .collect())
}

pub(crate) fn api_url(segments: &[&str]) -> Url {
    let mut url = Url::parse(&format!("https://{API_HOST}")).expect("constant address");
    url.path_segments_mut()
        .expect("an https address has a path")
        .extend(segments);
    url
}

/// The token goes only to GitHub's API host, including after a repository was renamed.
pub(crate) fn get_api(
    transport: &dyn Transport,
    url: Url,
    token: Option<&str>,
    etag: Option<String>,
) -> Result<Response, HttpError> {
    let mut headers = vec![
        ("Accept", "application/vnd.github+json".to_owned()),
        ("X-GitHub-Api-Version", "2022-11-28".to_owned()),
    ];
    if let Some(etag) = etag {
        headers.push(("If-None-Match", etag));
    }
    if let Some(token) = token.map(str::trim).filter(|token| !token.is_empty()) {
        headers.push(("Authorization", format!("Bearer {token}")));
    }
    let request = Request {
        url,
        headers,
        timeout: TIMEOUT,
        deadline: Some(TIMEOUT),
    };
    http::get(transport, request, &[API_HOST])
}

/// The quoted part without the weak marker: version 1.x fails on a stored `W/` tag.
fn strong_tag(value: &str) -> Option<String> {
    let value = value.trim();
    let tag = value.strip_prefix("W/").unwrap_or(value);
    let inner = tag.strip_prefix('"')?.strip_suffix('"')?;
    let clean = inner.chars().all(|c| c.is_ascii_graphic() && c != '"');
    clean.then(|| tag.to_owned())
}

pub(crate) enum ReadError {
    Timeout,
    Network,
    Malformed,
}

pub(crate) fn read_json<T: DeserializeOwned>(response: Response) -> Result<T, ReadError> {
    let mut bytes = Vec::new();
    response
        .body
        .take(MAX_JSON_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| match error.kind() {
            io::ErrorKind::TimedOut => ReadError::Timeout,
            _ => ReadError::Network,
        })?;
    serde_json::from_slice(&bytes).map_err(|_| ReadError::Malformed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::fake::{FakeTransport, redirect, respond};

    const TWO: &str = r#"[
        {"tag_name":"v1.0","html_url":"https://x/stable","draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z"},
        {"tag_name":"v3.0","html_url":"https://x/draft","draft":true,"prerelease":false,"published_at":null,"created_at":"2026-01-03T00:00:00Z"},
        {"tag_name":"v2.0-beta","html_url":"https://x/beta","draft":false,"prerelease":true,"published_at":"2026-01-02T00:00:00Z"}
    ]"#;

    fn repository() -> Repository {
        Repository::new("o", "r", "https://github.com/o/r")
    }

    fn tag(answer: Answer) -> String {
        match answer {
            Answer::Release { release, .. } => release.tag,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn picks_the_newest_release_and_skips_drafts_and_unwanted_prereleases() {
        let transport = FakeTransport::new(|_| Ok(respond(200, TWO)));
        let repository = repository();
        assert_eq!(
            tag(latest_release(&transport, &repository, false, None)),
            "v1.0"
        );
        assert_eq!(
            tag(latest_release(&transport, &repository, true, None)),
            "v2.0-beta"
        );
        assert_eq!(
            transport.urls()[0],
            "https://api.github.com/repos/o/r/releases?per_page=30"
        );
    }

    #[test]
    fn notes_cover_every_unseen_release_and_otherwise_only_the_newest() {
        let transport = FakeTransport::new(|_| {
            Ok(respond(
                200,
                r#"[
                    {"tag_name":"v1","body":"one","published_at":"2026-01-01T00:00:00Z"},
                    {"tag_name":"v3","body":null,"published_at":"2026-01-03T00:00:00Z"},
                    {"tag_name":"v2","body":"two","published_at":"2026-01-02T00:00:00Z"},
                    {"tag_name":"v4-beta","prerelease":true,"published_at":"2026-01-04T00:00:00Z"}
                ]"#,
            ))
        });
        let tags = |repository: &Repository| -> Vec<String> {
            release_notes(&transport, repository, false, None)
                .unwrap()
                .into_iter()
                .map(|note| note.tag)
                .collect()
        };
        let mut repository = repository();
        repository.e_tag = Some("\"cached\"".to_owned());
        repository.last_known_version = Some("v1".to_owned());
        repository.latest_version = Some("v3".to_owned());
        assert_eq!(tags(&repository), ["v3", "v2"]);
        repository.last_known_version = Some("v3".to_owned());
        assert_eq!(tags(&repository), ["v3"]);
        // Seen version above the newest one the filter still allows.
        repository.last_known_version = Some("v4-beta".to_owned());
        assert_eq!(tags(&repository), ["v3"]);
        // The installed version wins over what was seen, and need not be spelled like the tag.
        repository.installed = Some(installed::Program {
            version: "1.0.0.0".to_owned(),
            ..installed::Program::default()
        });
        assert_eq!(tags(&repository), ["v3", "v2"]);
        // A fix for an older branch published in between does not end the list.
        repository.installed.as_mut().unwrap().version = "1.5".to_owned();
        assert_eq!(tags(&repository), ["v3", "v2"]);
        let seen = transport.seen.lock().unwrap();
        assert!(
            !seen[0]
                .headers
                .iter()
                .any(|header| header.0 == "If-None-Match"),
            "a 304 would carry no notes"
        );
    }

    #[test]
    fn maps_each_failure_to_its_message() {
        let ask = |answer: fn() -> Result<Response, HttpError>| {
            latest_release(
                &FakeTransport::new(move |_| answer()),
                &repository(),
                false,
                None,
            )
        };
        assert_eq!(
            ask(|| Ok(respond(200, "[]"))),
            Answer::NoReleases { etag: None }
        );
        assert_eq!(ask(|| Ok(respond(404, ""))), Answer::NotFound);
        assert_eq!(ask(|| Ok(respond(304, ""))), Answer::NotModified);
        let limited = Answer::Failed("GitHub 요청 한도에 도달했습니다");
        assert_eq!(ask(|| Ok(respond(429, ""))), limited);
        assert_eq!(
            ask(|| {
                Ok(Response {
                    rate_limit_remaining: Some("0".to_owned()),
                    ..respond(403, "")
                })
            }),
            limited
        );
        assert_eq!(
            ask(|| Ok(respond(403, ""))),
            Answer::Failed("GitHub 확인 실패")
        );
        assert_eq!(
            ask(|| Ok(respond(200, "not-json"))),
            Answer::Failed("GitHub 응답을 읽을 수 없습니다")
        );
        assert_eq!(
            ask(|| Err(HttpError::Timeout)),
            Answer::Failed("GitHub 응답 시간이 초과됐습니다")
        );
        assert_eq!(
            ask(|| Err(HttpError::Network)),
            Answer::Failed("네트워크 연결을 확인해 주세요")
        );
    }

    #[test]
    fn sends_the_stored_tag_and_stores_the_new_one_without_the_weak_marker() {
        let transport = FakeTransport::new(|_| {
            Ok(Response {
                etag: Some("W/\"new\"".to_owned()),
                ..respond(200, "[]")
            })
        });
        let mut repository = repository();
        repository.e_tag = Some("\"cached\"".to_owned());
        let answer = latest_release(&transport, &repository, false, Some(" secret "));
        assert_eq!(
            answer,
            Answer::NoReleases {
                etag: Some("\"new\"".to_owned())
            }
        );
        let seen = transport.seen.lock().unwrap();
        assert!(
            seen[0]
                .headers
                .contains(&("If-None-Match", "\"cached\"".to_owned()))
        );
        assert!(
            seen[0]
                .headers
                .contains(&("Authorization", "Bearer secret".to_owned()))
        );
    }

    #[test]
    fn follows_a_renamed_repository_but_never_leaves_the_api_host() {
        let transport = FakeTransport::new(|request| {
            Ok(match request.url.path() {
                "/repos/o/r/releases" => {
                    redirect("https://api.github.com/repositories/1/releases?per_page=30")
                }
                _ => respond(200, TWO),
            })
        });
        assert_eq!(
            tag(latest_release(&transport, &repository(), false, Some("t"))),
            "v1.0"
        );

        let transport = FakeTransport::new(|_| Ok(redirect("https://evil.example/steal")));
        latest_release(&transport, &repository(), false, Some("t"));
        assert_eq!(transport.urls().len(), 1);
    }
}
