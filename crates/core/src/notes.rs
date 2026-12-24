//! Sorts release notes into new features, fixes and the rest, by what their author wrote.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub tag: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Version(String),
    Section(&'static str),
    Item(String),
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Feature,
    Fix,
    Other,
}

const SECTIONS: [(Kind, &str); 3] = [
    (Kind::Feature, "새 기능"),
    (Kind::Fix, "수정"),
    (Kind::Other, "기타"),
];

/// Every release in the given order, each with its items grouped by section.
pub fn lines(notes: &[Note]) -> Vec<Line> {
    let mut lines = Vec::new();
    for note in notes {
        lines.push(Line::Version(note.tag.clone()));
        let items = items(&note.body);
        if items.is_empty() {
            lines.push(Line::Empty);
        }
        for (kind, title) in SECTIONS {
            let mut found = items.iter().filter(|item| item.0 == kind).peekable();
            if found.peek().is_some() {
                lines.push(Line::Section(title));
                lines.extend(found.map(|item| Line::Item(item.1.clone())));
            }
        }
    }
    lines
}

fn items(body: &str) -> Vec<(Kind, String)> {
    let mut items: Vec<(Kind, String)> = Vec::new();
    // The heading level that chose the section: deeper headings without a meaning stay inside it.
    let mut section: Option<(usize, Kind)> = None;
    let mut continues = false;
    let mut fenced = false;
    // A heading that says something is kept as text unless something turns out to be under it.
    let mut untold: Option<(usize, Kind, String)> = None;
    for raw in without_comments(body).lines() {
        let line = raw.trim();
        // A second mark on the same line closes it again: that is code inside a sentence.
        if line.starts_with("```") && line.matches("```").count() == 1 {
            fenced = !fenced;
            continues = false;
            continue;
        }
        if fenced {
            if !line.is_empty() {
                untold = None;
                let kind = section.map_or(Kind::Other, |(_, kind)| kind);
                items.push((kind, line.to_owned()));
            }
            continue;
        }
        if line.is_empty() || is_rule(line) {
            continues = false;
            continue;
        }
        if line.trim_start_matches('*').starts_with("Full Changelog") {
            continue;
        }
        if let Some((level, title)) = heading(line) {
            if let Some((above, kind, text)) = untold.take()
                && level <= above
            {
                items.push((kind, text));
            }
            continues = false;
            match heading_kind(title) {
                Some(kind) => {
                    section = Some((level, kind));
                    untold = (!is_bare(title)).then(|| (level, kind, plain(title)));
                }
                // A bold line may as well be a warning, so its text stays.
                None if level == BOLD => {
                    section = section.filter(|(chosen, _)| *chosen < BOLD);
                    items.push((Kind::Other, plain(title)));
                }
                None => {
                    section = section.filter(|(chosen, _)| level > *chosen);
                    untold = Some((level, Kind::Other, plain(title)));
                }
            }
            continue;
        }
        let bullet = bullet(line);
        if bullet.is_none()
            && continues
            && raw.starts_with([' ', '\t'])
            && let Some((_, text)) = items.last_mut()
        {
            text.push(' ');
            text.push_str(&plain(line));
            continue;
        }
        let text = plain(bullet.unwrap_or(line));
        if text.is_empty() {
            continue;
        }
        let kind = prefix_kind(&text)
            .or(section.map(|(_, kind)| kind))
            .unwrap_or(Kind::Other);
        untold = None;
        items.push((kind, text));
        continues = true;
    }
    items.extend(untold.map(|(_, kind, text)| (kind, text)));
    items
}

fn without_comments(body: &str) -> String {
    let mut rest = body;
    let mut text = String::new();
    while let Some((before, after)) = rest.split_once("<!--") {
        text.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    text.push_str(rest);
    text
}

fn is_rule(line: &str) -> bool {
    line.len() >= 3
        && ['-', '*', '_']
            .iter()
            .any(|mark| line.chars().all(|c| c == *mark))
}

/// Deeper than any `#` heading.
const BOLD: usize = 7;

/// `## Title`, or a line that is nothing but bold text.
fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.len() - line.trim_start_matches('#').len();
    if level > 0 {
        return line[level..]
            .strip_prefix(' ')
            .map(|title| (level, title.trim()));
    }
    let title = line.strip_suffix(':').unwrap_or(line);
    let title = title.strip_prefix("**")?.strip_suffix("**")?;
    (!title.contains("**")).then_some((BOLD, title))
}

fn heading_kind(title: &str) -> Option<Kind> {
    let title = title.to_lowercase();
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(word));
    let mentions = |wanted: &[&str]| wanted.iter().any(|part| title.contains(part));
    // Open problems are not fixes.
    if has(&["known", "unresolved", "unfixed"]) || mentions(&["알려진", "미해결", "않"]) {
        return None;
    }
    let feature = has(&[
        "feature",
        "features",
        "feat",
        "added",
        "enhancement",
        "enhancements",
    ]) || words == ["new"]
        || mentions(&["what's new", "새 기능", "새로운", "신규", "추가"]);
    let fix = has(&["fix", "fixes", "fixed", "bug", "bugs", "bugfix", "bugfixes"])
        || mentions(&["수정", "해결", "버그"]);
    match (feature, fix) {
        (true, false) => Some(Kind::Feature),
        (false, true) => Some(Kind::Fix),
        _ => None,
    }
}

/// A title that only names a section, such as "Bug Fixes".
fn is_bare(title: &str) -> bool {
    const NAMES: &[&str] = &[
        "feature",
        "features",
        "feat",
        "added",
        "enhancement",
        "enhancements",
        "fix",
        "fixes",
        "fixed",
        "bug",
        "bugs",
        "bugfix",
        "bugfixes",
        "new",
        "and",
        "what",
        "s",
        "새",
        "기능",
        "새로운",
        "신규",
        "추가",
        "수정",
        "해결",
        "버그",
        "사항",
        "및",
    ];
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .all(|word| NAMES.contains(&word))
}

fn bullet(line: &str) -> Option<&str> {
    if let Some(rest) = ["- ", "* ", "+ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
    {
        return Some(rest.trim());
    }
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.len() < line.len())
        .then(|| rest.strip_prefix(". "))
        .flatten()
        .map(str::trim)
}

/// Conventional commit prefixes such as `feat:` or `fix(ui)!:`.
fn prefix_kind(text: &str) -> Option<Kind> {
    let (head, _) = text.split_once(':')?;
    let head = head.strip_suffix('!').unwrap_or(head);
    let word = match head.split_once('(') {
        Some((word, scope)) if scope.ends_with(')') => word,
        Some(_) => return None,
        None => head,
    };
    match word.to_ascii_lowercase().as_str() {
        "feat" | "feature" => Some(Kind::Feature),
        "fix" | "bugfix" => Some(Kind::Fix),
        _ => None,
    }
}

/// Markdown marks removed; a link keeps only its text.
fn plain(text: &str) -> String {
    let text = text.replace("**", "").replace('`', "");
    let mut rest = text.as_str();
    let mut out = String::new();
    while let Some(middle) = rest.find("](") {
        let Some(open) = rest[..middle].rfind('[') else {
            out.push_str(&rest[..middle + 2]);
            rest = &rest[middle + 2..];
            continue;
        };
        let Some(close) = rest[middle + 2..].find(')') else {
            break;
        };
        out.push_str(rest[..open].trim_end_matches('!'));
        out.push_str(&rest[open + 1..middle]);
        rest = &rest[middle + 2 + close + 1..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(body: &str) -> Vec<Line> {
        lines(&[Note {
            tag: "v2".to_owned(),
            body: body.to_owned(),
        }])
    }

    fn item(text: &str) -> Line {
        Line::Item(text.to_owned())
    }

    fn version() -> Line {
        Line::Version("v2".to_owned())
    }

    #[test]
    fn groups_by_heading_and_keeps_deeper_headings_inside() {
        let body = "## 🚀 Features\r\n### UI\r\n- **Dark** mode ([#1](https://x/1))\r\n  for all windows\r\n## Bug Fixes\r\n* crash\r\n## New Contributors\r\n- @someone\r\n**수정:**\r\n1. 오타";
        assert_eq!(
            sorted(body),
            [
                version(),
                Line::Section("새 기능"),
                item("Dark mode (#1) for all windows"),
                Line::Section("수정"),
                item("crash"),
                item("오타"),
                Line::Section("기타"),
                item("@someone"),
            ]
        );
    }

    #[test]
    fn reads_commit_prefixes_and_leaves_the_unclear_as_other() {
        let body = "## What's Changed\n- fix(ui)!: focus\n- feat: search\n- Fix without a prefix\n---\n<!-- hidden -->";
        assert_eq!(
            sorted(body),
            [
                version(),
                Line::Section("새 기능"),
                item("feat: search"),
                Line::Section("수정"),
                item("fix(ui)!: focus"),
                Line::Section("기타"),
                item("Fix without a prefix"),
            ]
        );
    }

    #[test]
    fn keeps_unclear_headings_warnings_and_code_as_other() {
        let body = "## Known bugs\n- still crashes\n## 해결되지 않은 문제\n**Windows 11 required**\n## Features\n- search\n```\n# Fix permissions\n```\n## Support ARM64";
        assert_eq!(
            sorted(body),
            [
                version(),
                Line::Section("새 기능"),
                item("search"),
                item("# Fix permissions"),
                Line::Section("기타"),
                item("still crashes"),
                item("Windows 11 required"),
                item("Support ARM64"),
            ]
        );
    }

    #[test]
    fn keeps_a_heading_that_is_the_whole_note_and_skips_empty_sections() {
        let body = "## Bug Fixes\n**Added dark mode**\n## Fixed crash on startup\n## New Features\n```inline``` code";
        assert_eq!(
            sorted(body),
            [
                version(),
                Line::Section("새 기능"),
                item("Added dark mode"),
                item("inline code"),
                Line::Section("수정"),
                item("Fixed crash on startup"),
            ]
        );
    }

    #[test]
    fn a_release_with_only_a_compare_link_has_no_notes() {
        let body = "**Full Changelog**: https://github.com/o/r/compare/v1...v2";
        assert_eq!(sorted(body), [version(), Line::Empty]);
    }
}
