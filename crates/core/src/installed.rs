//! Finds the program a repository belongs to among those installed on this PC.

use crate::model::Repository;
use crate::same;

/// One entry of Windows' list of installed programs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub version: String,
    /// The addresses the installer registered.
    pub urls: Vec<String>,
}

/// The name without the version many installers append, so it stays the same across updates.
pub fn title(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.len() > 1 {
        let last = words[words.len() - 1];
        let digits = last.strip_prefix(['v', 'V']).unwrap_or(last);
        // Also build and architecture marks, such as `1.2.3-45837` or `x64`.
        let suffix = last.starts_with('(')
            || last.ends_with(')')
            || ["version", "버전", "x64", "x86", "arm64", "64-bit", "32-bit"]
                .iter()
                .any(|mark| last.eq_ignore_ascii_case(mark))
            || (digits.starts_with(|c: char| c.is_ascii_digit()) && digits.contains('.'));
        if !suffix {
            break;
        }
        words.pop();
    }
    words.join(" ")
}

/// Up to four numbers behind a prefix such as `v`; anything after them, such as `-beta`, gives none.
pub fn number(text: &str) -> Option<[u32; 4]> {
    let text = text
        .trim()
        .trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut version = [0; 4];
    let mut parts = text.split('.');
    for (place, part) in version.iter_mut().zip(&mut parts) {
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *place = part.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

/// The user's choice, or else the program that names the repository's address or has its name.
pub fn find<'a>(repository: &Repository, programs: &'a [Program]) -> Option<&'a Program> {
    let newest = |matches: &dyn Fn(&Program) -> bool| {
        programs
            .iter()
            .filter(|program| matches(program))
            .max_by_key(|program| number(&program.version))
    };
    match repository.installed_app.as_deref() {
        Some("") => None,
        Some(chosen) => newest(&|program| same(&title(&program.name), chosen)),
        None => {
            let address =
                format!("github.com/{}/{}", repository.owner, repository.repository).to_lowercase();
            let letters = |text: &str| -> String {
                text.chars()
                    .filter(|c| c.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect()
            };
            let name = letters(&repository.repository);
            newest(&|program| program.urls.iter().any(|url| points_at(url, &address))).or_else(
                || newest(&|program| !name.is_empty() && letters(&title(&program.name)) == name),
            )
        }
    }
}

fn points_at(url: &str, address: &str) -> bool {
    let url = url.to_lowercase();
    url.split_once(address).is_some_and(|(_, rest)| {
        let rest = rest.strip_prefix(".git").unwrap_or(rest);
        rest.is_empty() || rest.starts_with(['/', '?', '#'])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str, version: &str, url: &str) -> Program {
        Program {
            name: name.to_owned(),
            version: version.to_owned(),
            urls: vec![url.to_owned()],
        }
    }

    fn found(repository: &Repository, programs: &[Program]) -> Option<String> {
        find(repository, programs).map(|program| program.version.clone())
    }

    #[test]
    fn titles_lose_their_version_and_numbers_compare_by_value() {
        assert_eq!(title("Flow version 1.0.0"), "Flow");
        assert_eq!(title("당근망가번역기 3.12.0"), "당근망가번역기");
        assert_eq!(title("Tool v2.1 (x64)"), "Tool");
        assert_eq!(title("Windows 11"), "Windows 11");
        assert_eq!(title("CurseForge 1.342.0-45837"), "CurseForge");
        assert_eq!(title("WinMerge 2.16.2.0 x64"), "WinMerge");
        assert_eq!(number("v1.0.10"), number("1.0.10.0"));
        assert!(number("v1.10") > number("v1.9.9"));
        for unclear in ["v2.0.0-beta", "1.2.3.4.5", "nightly", "1..2", ""] {
            assert_eq!(number(unclear), None, "{unclear}");
        }
    }

    #[test]
    fn matches_by_address_then_name_unless_the_user_chose() {
        let programs = [
            program("App", "1.0", ""),
            program("Other title", "2.0", "https://GitHub.com/O/App/releases"),
            program("Longer", "3.0", "https://github.com/o/app-two"),
            program("Chosen 4.0", "4.0", ""),
            program("Chosen 4.1", "4.1", ""),
        ];
        let mut repository = Repository::new("o", "app", "https://github.com/o/app");
        assert_eq!(found(&repository, &programs).as_deref(), Some("2.0"));
        assert_eq!(found(&repository, &programs[..1]).as_deref(), Some("1.0"));
        assert_eq!(found(&repository, &programs[2..]), None);
        repository.installed_app = Some("chosen".to_owned());
        assert_eq!(found(&repository, &programs).as_deref(), Some("4.1"));
        repository.installed_app = Some(String::new());
        assert_eq!(found(&repository, &programs), None);
    }
}
