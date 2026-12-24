//! Turns a pasted GitHub link into a repository address.

use percent_encoding::percent_decode_str;
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub owner: String,
    pub repository: String,
    pub url: String,
}

/// Accepts a repository link or any of its release and release download links.
pub fn parse(input: &str) -> Option<Address> {
    let url = Url::parse(input.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str() != Some("github.com") {
        return None;
    }
    let segments: Vec<&str> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    if !is_repository_or_release(&segments) {
        return None;
    }
    let owner = decode(segments[0])?;
    let mut repository = decode(segments[1])?;
    if let Some(cut) = repository.len().checked_sub(4)
        && repository.is_char_boundary(cut)
        && repository[cut..].eq_ignore_ascii_case(".git")
    {
        repository.truncate(cut);
    }
    if !is_valid(&owner) || !is_valid(&repository) {
        return None;
    }
    let mut canonical = Url::parse("https://github.com").ok()?;
    canonical
        .path_segments_mut()
        .ok()?
        .extend([&owner, &repository]);
    Some(Address {
        url: canonical.into(),
        owner,
        repository,
    })
}

fn is_repository_or_release(segments: &[&str]) -> bool {
    match segments {
        [_, _] | [_, _, "releases"] | [_, _, "releases", "latest"] => true,
        [_, _, "releases", "tag", rest @ ..] => !rest.is_empty(),
        [_, _, "releases", "download", rest @ ..] => rest.len() >= 2,
        _ => false,
    }
}

fn decode(segment: &str) -> Option<String> {
    let text = percent_decode_str(segment).decode_utf8().ok()?;
    Some(text.trim().to_owned())
}

fn is_valid(value: &str) -> bool {
    (1..=100).contains(&value.chars().count())
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repository_links() {
        let address = parse("https://github.com/Flow-Launcher/Flow.Launcher").unwrap();
        assert_eq!(address.owner, "Flow-Launcher");
        assert_eq!(address.repository, "Flow.Launcher");

        let address = parse("https://github.com/owner/repo.git/").unwrap();
        assert_eq!(address.repository, "repo");
        assert_eq!(address.url, "https://github.com/owner/repo");
    }

    #[test]
    fn takes_the_repository_from_release_links() {
        for input in [
            "https://github.com/Protomothis/smartthings-pc-control/releases",
            "https://github.com/Protomothis/smartthings-pc-control/releases/",
            "https://github.com/Protomothis/smartthings-pc-control/releases/latest",
            "https://github.com/Protomothis/smartthings-pc-control/releases/tag/v1.2.2",
            "https://github.com/Protomothis/smartthings-pc-control/releases/tag/release/v1.2.2",
            "https://github.com/Protomothis/smartthings-pc-control/releases/download/v1.2.2/setup.exe",
            "  https://github.com/Protomothis/smartthings-pc-control/releases?expanded=true#latest  ",
        ] {
            let address = parse(input).unwrap_or_else(|| panic!("{input}"));
            assert_eq!(address.owner, "Protomothis");
            assert_eq!(address.repository, "smartthings-pc-control");
            assert_eq!(
                address.url,
                "https://github.com/Protomothis/smartthings-pc-control"
            );
        }
    }

    #[test]
    fn rejects_other_links() {
        for input in [
            "",
            "owner/repo",
            "https://gitlab.com/owner/repo",
            "https://github.com/owner",
            "https://github.com/owner/repo/issues",
            "https://github.com/owner/repo/releases-other",
            "https://github.com/owner/repo/releases/unknown",
            "https://github.com/owner/repo/releases/tag",
            "https://github.com/owner/repo/releases/download/v1",
            "https://github.com.evil.example/owner/repo/releases",
            "https://github.com/owner/.git",
            "https://github.com/ow%2Fner/repo",
            "javascript:alert(1)",
        ] {
            assert_eq!(parse(input), None, "{input}");
        }
    }
}
