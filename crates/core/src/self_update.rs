//! Finds a newer version of the watcher itself and fetches its installer. Version 1.x looks for
//! the same tag and file names, so a 2.x release reaches users of the C# version.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::Url;

use crate::github::{ReadError, api_url, get_api, read_json};
use crate::http::{self, HttpError, Request, Response, Transport};
use crate::same;

const INSTALLER_PREFIX: &str = "GitHubReleaseWatcher-Setup-";
const INSTALLER_SUFFIX: &str = ".exe";
const DOWNLOAD_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    /// As written in the tag, without the `v`.
    pub version: String,
    pub installer_name: String,
    pub installer_url: String,
    pub checksum_url: String,
    pub notes: String,
}

#[derive(Deserialize)]
struct ReleaseDto {
    tag_name: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<AssetDto>,
}

#[derive(Deserialize)]
struct AssetDto {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

/// `Ok(None)` means the running version is the newest.
pub fn check(
    transport: &dyn Transport,
    current: &str,
    token: Option<&str>,
) -> Result<Option<Update>, &'static str> {
    let url = api_url(&[
        "repos",
        "gitzzang11",
        "GitHubReleaseWatcher",
        "releases",
        "latest",
    ]);
    let response = get_api(transport, url, token, None).map_err(|error| match error {
        HttpError::Timeout => "앱 업데이트 확인 시간이 초과됐습니다",
        HttpError::Network => "네트워크 연결을 확인해 주세요",
        HttpError::Untrusted => "앱 업데이트 확인에 실패했습니다",
    })?;
    if response.status == 404 {
        return Err("최신 앱 Release를 찾을 수 없습니다");
    }
    if response.is_rate_limited() {
        return Err("GitHub 요청 한도에 도달했습니다");
    }
    if !response.is_success() {
        return Err("앱 업데이트 확인에 실패했습니다");
    }
    let release: ReleaseDto = read_json(response).map_err(|error| match error {
        ReadError::Timeout => "앱 업데이트 확인 시간이 초과됐습니다",
        ReadError::Network => "네트워크 연결을 확인해 주세요",
        ReadError::Malformed => "앱 Release 정보를 읽을 수 없습니다",
    })?;
    Ok(evaluate(current, &release))
}

fn evaluate(current: &str, release: &ReleaseDto) -> Option<Update> {
    if release.draft || release.prerelease {
        return None;
    }
    let tag = release.tag_name.as_deref()?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let numbers = parse_version(version)?;
    if numbers <= parse_version(current)? {
        return None;
    }
    let asset = |wanted: &dyn Fn(&str) -> bool| {
        release
            .assets
            .iter()
            .find(|asset| wanted(&asset.name) && !asset.browser_download_url.is_empty())
    };
    let installer = asset(&|name| installer_version(name) == Some(numbers))?;
    let checksum_name = format!("{}.sha256", installer.name);
    let checksum = asset(&|name| same(name, &checksum_name))?;
    Some(Update {
        version: version.to_owned(),
        installer_name: installer.name.clone(),
        installer_url: installer.browser_download_url.clone(),
        checksum_url: checksum.browser_download_url.clone(),
        notes: release.body.clone().unwrap_or_default(),
    })
}

fn installer_version(name: &str) -> Option<[u32; 4]> {
    let prefix = name.get(..INSTALLER_PREFIX.len())?;
    let rest = &name[INSTALLER_PREFIX.len()..];
    let cut = rest.len().checked_sub(INSTALLER_SUFFIX.len())?;
    let suffix = rest.get(cut..)?;
    if !same(prefix, INSTALLER_PREFIX) || !same(suffix, INSTALLER_SUFFIX) {
        return None;
    }
    parse_version(&rest[..cut])
}

/// Two to four numbers; the missing ones count as zero.
fn parse_version(text: &str) -> Option<[u32; 4]> {
    let mut version = [0; 4];
    let mut count = 0;
    for part in text.split('.') {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *version.get_mut(count)? = part.parse().ok()?;
        count += 1;
    }
    (count >= 2).then_some(version)
}

/// Returns the installer's path only when its content matches the published SHA-256.
pub fn download(
    transport: &dyn Transport,
    update: &Update,
    updates_root: &Path,
) -> Result<PathBuf, &'static str> {
    const PREPARE: &str = "업데이트 설치 파일을 준비하지 못했습니다";
    let name = &update.installer_name;
    if name.contains(|c: char| c.is_control() || "\\/:*?\"<>|".contains(c)) {
        return Err("신뢰할 수 없는 업데이트 다운로드 주소입니다");
    }
    let failed = |error| match error {
        HttpError::Untrusted => "신뢰할 수 없는 업데이트 다운로드 주소입니다",
        HttpError::Timeout | HttpError::Network => PREPARE,
    };

    let checksum = get_download(transport, &update.checksum_url).map_err(failed)?;
    let expected = read_checksum(checksum).ok_or("업데이트 체크섬을 확인할 수 없습니다")?;

    let response = get_download(transport, &update.installer_url).map_err(failed)?;
    if !response.is_success() {
        return Err("업데이트 설치 파일을 다운로드하지 못했습니다");
    }
    let folder = updates_root.join(&update.version);
    fs::create_dir_all(&folder).map_err(|_| PREPARE)?;
    let installer = folder.join(name);
    let temporary = folder.join(format!("{name}.download"));
    let result = save_and_hash(response, &temporary)
        .map_err(|_| PREPARE)
        .and_then(|actual| {
            if actual.eq_ignore_ascii_case(&expected) {
                fs::rename(&temporary, &installer).map_err(|_| PREPARE)
            } else {
                Err("업데이트 설치 파일의 SHA-256이 일치하지 않습니다")
            }
        });
    if result.is_err() {
        // The reason above is what the user needs; a leftover is overwritten next time.
        let _ = fs::remove_file(&temporary);
    }
    result.map(|()| installer)
}

fn get_download(transport: &dyn Transport, url: &str) -> Result<Response, HttpError> {
    let request = Request {
        url: Url::parse(url).map_err(|_| HttpError::Untrusted)?,
        headers: Vec::new(),
        timeout: DOWNLOAD_TIMEOUT,
        deadline: None,
    };
    http::get(transport, request, &DOWNLOAD_HOSTS)
}

fn read_checksum(response: Response) -> Option<String> {
    if !response.is_success() {
        return None;
    }
    let mut text = String::new();
    response.body.take(4096).read_to_string(&mut text).ok()?;
    let hash = text.split_whitespace().next()?;
    (hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())).then(|| hash.to_owned())
}

fn save_and_hash(response: Response, path: &Path) -> io::Result<String> {
    let mut body = response.body;
    let mut file = File::create(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let read = body.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        file.write_all(&chunk[..read])?;
    }
    file.flush()?;
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::fake::{FakeTransport, redirect, respond};

    fn release(tag: &str, installer: &str, checksum: &str) -> ReleaseDto {
        let asset = |name: &str, path: &str| AssetDto {
            name: name.to_owned(),
            browser_download_url: format!("https://github.com/download/{path}"),
        };
        ReleaseDto {
            tag_name: Some(tag.to_owned()),
            body: None,
            draft: false,
            prerelease: false,
            assets: vec![asset(installer, "installer"), asset(checksum, "checksum")],
        }
    }

    fn setup(version: &str) -> (String, String) {
        let name = format!("GitHubReleaseWatcher-Setup-{version}.exe");
        (name.clone(), format!("{name}.sha256"))
    }

    #[test]
    fn selects_a_newer_stable_release_with_matching_files() {
        let (installer, checksum) = setup("2.0.1.0");
        let update = evaluate("2.0.0", &release("v2.0.1", &installer, &checksum)).unwrap();
        assert_eq!(update.version, "2.0.1");
        assert_eq!(
            update.installer_url,
            "https://github.com/download/installer"
        );
        assert_eq!(update.checksum_url, "https://github.com/download/checksum");

        let mut draft = release("v2.0.1", &installer, &checksum);
        draft.draft = true;
        assert_eq!(evaluate("2.0.0", &draft), None);
        draft.draft = false;
        draft.prerelease = true;
        assert_eq!(evaluate("2.0.0", &draft), None);
    }

    #[test]
    fn rejects_versions_that_are_not_newer_and_files_of_other_versions() {
        for tag in ["v2.0.0", "v1.9.9", "not-a-version", "v3"] {
            let (installer, checksum) = setup("2.0.0.0");
            assert_eq!(
                evaluate("2.0.0", &release(tag, &installer, &checksum)),
                None
            );
        }
        let (installer, checksum) = setup("2.0.2.0");
        assert_eq!(
            evaluate("2.0.0", &release("v2.0.1", &installer, &checksum)),
            None
        );
        let (installer, _) = setup("2.0.1.0");
        assert_eq!(
            evaluate("2.0.0", &release("v2.0.1", &installer, &checksum)),
            None
        );
    }

    fn update() -> Update {
        Update {
            version: "2.0.1".to_owned(),
            installer_name: setup("2.0.1.0").0,
            installer_url: "https://github.com/download/installer".to_owned(),
            checksum_url: "https://github.com/download/checksum".to_owned(),
            notes: String::new(),
        }
    }

    fn hash(bytes: &[u8]) -> String {
        format!("{:X}", Sha256::digest(bytes))
    }

    #[test]
    fn keeps_an_installer_whose_hash_matches_after_a_trusted_redirect() {
        let transport = FakeTransport::new(|request| {
            Ok(match request.url.path() {
                "/download/checksum" => respond(200, format!("{}  name.exe", hash(b"content"))),
                "/download/installer" => {
                    redirect("https://release-assets.githubusercontent.com/final")
                }
                _ => respond(200, "content"),
            })
        });
        let root = tempfile::tempdir().unwrap();
        let path = download(&transport, &update(), root.path()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"content");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn deletes_an_installer_whose_hash_differs() {
        let transport = FakeTransport::new(|request| {
            Ok(match request.url.path() {
                "/download/checksum" => respond(200, "0".repeat(64)),
                _ => respond(200, "content"),
            })
        });
        let root = tempfile::tempdir().unwrap();
        let error = download(&transport, &update(), root.path()).unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        assert_eq!(fs::read_dir(root.path().join("2.0.1")).unwrap().count(), 0);
    }

    #[test]
    fn stops_before_the_installer_when_the_checksum_is_unusable_or_untrusted() {
        let root = tempfile::tempdir().unwrap();
        for answer in [
            (|| respond(200, "not-a-sha256")) as fn() -> Response,
            || respond(404, ""),
            || redirect("https://evil.example/checksum"),
        ] {
            let transport = FakeTransport::new(move |_| Ok(answer()));
            assert!(download(&transport, &update(), root.path()).is_err());
            assert_eq!(transport.urls(), ["https://github.com/download/checksum"]);
        }
        let mut escaping = update();
        escaping.installer_name = "..\\escaped.exe".to_owned();
        let transport = FakeTransport::new(|_| Ok(respond(200, "")));
        assert!(download(&transport, &escaping, root.path()).is_err());
        assert!(transport.urls().is_empty());
    }
}
