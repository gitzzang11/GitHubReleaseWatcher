//! Which browsers can open a release page, and how.

use std::path::PathBuf;

use url::Url;

use crate::model::SYSTEM_BROWSER;
use crate::same;

pub struct KnownBrowser {
    pub id: &'static str,
    pub name: &'static str,
    pub executable: &'static str,
    /// Below Program Files or the user's local application data.
    pub usual_path: &'static str,
}

pub const KNOWN: [KnownBrowser; 4] = [
    KnownBrowser {
        id: "edge",
        name: "Microsoft Edge",
        executable: "msedge.exe",
        usual_path: r"Microsoft\Edge\Application\msedge.exe",
    },
    KnownBrowser {
        id: "chrome",
        name: "Google Chrome",
        executable: "chrome.exe",
        usual_path: r"Google\Chrome\Application\chrome.exe",
    },
    KnownBrowser {
        id: "firefox",
        name: "Mozilla Firefox",
        executable: "firefox.exe",
        usual_path: r"Mozilla Firefox\firefox.exe",
    },
    KnownBrowser {
        id: "brave",
        name: "Brave",
        executable: "brave.exe",
        usual_path: r"BraveSoftware\Brave-Browser\Application\brave.exe",
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Browser {
    pub id: &'static str,
    pub name: &'static str,
    /// `None` is the Windows default browser.
    pub path: Option<PathBuf>,
}

/// The default browser followed by each known browser that `locate` finds.
pub fn available(locate: impl Fn(&KnownBrowser) -> Option<PathBuf>) -> Vec<Browser> {
    let system = Browser {
        id: SYSTEM_BROWSER,
        name: "Windows 기본 브라우저",
        path: None,
    };
    let found = KNOWN.iter().filter_map(|known| {
        Some(Browser {
            id: known.id,
            name: known.name,
            path: Some(locate(known)?),
        })
    });
    std::iter::once(system).chain(found).collect()
}

/// The stored choice, or the default browser when that one is no longer installed.
pub fn normalize(id: &str, browsers: &[Browser]) -> &'static str {
    browsers
        .iter()
        .find(|browser| same(browser.id, id))
        .map_or(SYSTEM_BROWSER, |browser| browser.id)
}

/// Only https addresses are ever handed to a browser.
pub fn openable(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    (url.scheme() == "https").then(|| url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_browser_falls_back_to_the_default() {
        let browsers = available(|known| (known.id == "chrome").then(|| "C:\\c.exe".into()));
        assert_eq!(browsers.len(), 2);
        assert_eq!(normalize("Chrome", &browsers), "chrome");
        assert_eq!(normalize("firefox", &browsers), "system");
        assert_eq!(normalize("", &browsers), "system");
    }

    #[test]
    fn only_https_is_opened_and_quotes_are_escaped() {
        assert_eq!(openable("http://github.com/o/r"), None);
        assert_eq!(openable("file:///c:/windows/notepad.exe"), None);
        assert_eq!(openable("calc.exe"), None);
        assert_eq!(
            openable("https://github.com/o/r/releases/tag/a\" --flag").unwrap(),
            "https://github.com/o/r/releases/tag/a%22%20--flag"
        );
    }
}
