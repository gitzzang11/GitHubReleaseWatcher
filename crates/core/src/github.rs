//! Asks GitHub for a repository's newest release.

use std::io::{self, Read};
use std::time::Duration;

use chrono::{DateTime, FixedOffset};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::http::{self, HttpError, Request, Response, Transport};
use crate::model::Repository;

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
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<DateTime<FixedOffset>>,
    created_at: Option<DateTime<FixedOffset>>,
}

pub fn latest_release(
    transport: &dyn Transport,
    repository: &Repository,
    include_prereleases: bool,
    token: Option<&str>,
) -> Answer {
    let mut url = api_url(&[
        "repos",
        &repository.owner,
        &repository.repository,
        "releases",
    ]);
    url.set_query(Some("per_page=30"));
    let etag = repository.e_tag.as_deref().and_then(strong_tag);
    let response = match get_api(transport, url, token, etag) {
        Ok(response) => response,
        Err(HttpError::Timeout) => return Answer::Failed("GitHub 응답 시간이 초과됐습니다"),
        Err(HttpError::Network) => return Answer::Failed("네트워크 연결을 확인해 주세요"),
        Err(HttpError::Untrusted) => return Answer::Failed("GitHub 확인 실패"),
    };
    match response.status {
        304 => return Answer::NotModified,
        404 => return Answer::NotFound,
        _ if response.is_rate_limited() => {
            return Answer::Failed("GitHub 요청 한도에 도달했습니다");
        }
        _ if !response.is_success() => return Answer::Failed("GitHub 확인 실패"),
        _ => {}
    }

    let etag = response.etag.as_deref().and_then(strong_tag);
    let mut releases: Vec<ReleaseDto> = match read_json(response) {
        Ok(releases) => releases,
        Err(ReadError::Timeout) => return Answer::Failed("GitHub 응답 시간이 초과됐습니다"),
        Err(ReadError::Network) => return Answer::Failed("네트워크 연결을 확인해 주세요"),
        Err(ReadError::Malformed) => return Answer::Failed("GitHub 응답을 읽을 수 없습니다"),
    };
    releases.retain(|release| !release.draft && (include_prereleases || !release.prerelease));
    releases.sort_by_key(|release| std::cmp::Reverse(release.published_at.or(release.created_at)));
    match releases.into_iter().next() {
        Some(latest) => Answer::Release {
            release: Release {
                tag: latest.tag_name.unwrap_or_else(|| "(버전 없음)".to_owned()),
                url: latest
                    .html_url
                    .unwrap_or_else(|| repository.repository_url.clone()),
            },
            etag,
        },
        None => Answer::NoReleases { etag },
    }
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
