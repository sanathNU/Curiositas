//! Importing from OneTab. Its "Export / Import URLs" box holds one tab per
//! line, `URL | Title`, with a blank line between groups, newest group
//! first. The export carries no dates. [`parse`] reads that text; [`plan`]
//! turns the groups into rows for [`crate::sql::insert_import`], one session
//! per group.

use std::collections::HashSet;

use serde::Serialize;

use crate::group::stash_key;
use crate::time::iso_from_millis;
use crate::validate::{clean_title, normalize_url};

/// The device label imported sessions get, so their cards say "from onetab".
pub const FROM_ONETAB: &str = "onetab";

/// Most links one import takes. Reading a link costs about a microsecond,
/// mostly URL parsing, and a Worker on the free plan gets 10 ms of CPU per
/// request, so a bigger export goes in as several pastes.
pub const MAX_IMPORT_LINKS: usize = 2_000;

/// Rows per insert statement; each statement carries them as one JSON array.
pub const ROWS_PER_STATEMENT: usize = 500;

/// One tab of the export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub url: String,
    pub title: String,
}

/// What an export held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    /// Groups in OneTab's order, newest first; none is empty.
    pub groups: Vec<Vec<Entry>>,
    /// Lines that weren't web links: `chrome://`, `file://`, stray text.
    pub not_links: usize,
    /// Links that had already appeared earlier in the export.
    pub repeats: usize,
}

impl Parsed {
    /// Links across all groups.
    pub fn link_count(&self) -> usize {
        self.groups.iter().map(Vec::len).sum()
    }
}

/// Reads OneTab's export text. A title may itself contain ` | `; only the
/// first one separates it from the URL. A link seen before is kept once,
/// in the first group that has it.
pub fn parse(text: &str) -> Parsed {
    let mut parsed = Parsed::default();
    let mut seen = HashSet::new();
    let mut group = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if !group.is_empty() {
                parsed.groups.push(std::mem::take(&mut group));
            }
            continue;
        }
        let (raw_url, raw_title) = split_line(line);
        let Ok(url) = normalize_url(raw_url) else {
            parsed.not_links += 1;
            continue;
        };
        if !seen.insert(url.clone()) {
            parsed.repeats += 1;
            continue;
        }
        let title = clean_title(raw_title, &url);
        group.push(Entry { url, title });
    }
    if !group.is_empty() {
        parsed.groups.push(group);
    }
    parsed
}

/// `URL | Title`, `URL |` or a bare URL.
fn split_line(line: &str) -> (&str, &str) {
    if let Some(parts) = line.split_once(" | ") {
        return parts;
    }
    (line.strip_suffix(" |").unwrap_or(line), "")
}

/// One link ready for [`crate::sql::insert_import`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub id: String,
    pub url: String,
    pub title: String,
    pub position: i64,
    /// Its `stashed_at`, shared by its group: the session's time.
    pub at: String,
}

/// An import, ready to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub rows: Vec<Row>,
    /// The stash keys of the sessions it makes, newest first.
    pub keys: Vec<String>,
    /// Links left out because the shelf already has them.
    pub already: usize,
    /// The span of `stashed_at` values the import used, oldest first: what
    /// Undo import moves to Trash.
    pub span: (String, String),
}

/// Plans an import of `parsed`, leaving out the URLs in `shelved`.
///
/// Group `i` (OneTab's newest first) is dated `base_ms - i` milliseconds, so
/// every group stays its own session, in OneTab's order. Positions continue
/// after `after` and rise toward the newest group, so a page listing the
/// highest positions first starts with OneTab's newest group; inside a
/// group they follow OneTab's order. A group whose links are all shelved
/// already makes no session.
pub fn plan(
    parsed: &Parsed,
    shelved: &HashSet<String>,
    base_ms: i64,
    after: i64,
    mut new_id: impl FnMut() -> String,
) -> Plan {
    let dated = |i: usize| iso_from_millis(base_ms - i64::try_from(i).unwrap_or(i64::MAX));
    let kept: Vec<(String, Vec<&Entry>)> = parsed
        .groups
        .iter()
        .enumerate()
        .map(|(i, group)| {
            let fresh = group.iter().filter(|e| !shelved.contains(&e.url));
            (dated(i), fresh.collect::<Vec<_>>())
        })
        .filter(|(_, entries)| !entries.is_empty())
        .collect();

    let mut position = after;
    let mut rows = Vec::new();
    for (at, entries) in kept.iter().rev() {
        for entry in entries {
            position += 1;
            rows.push(Row {
                id: new_id(),
                url: entry.url.clone(),
                title: entry.title.clone(),
                position,
                at: at.clone(),
            });
        }
    }
    let oldest = parsed.groups.len().saturating_sub(1);
    Plan {
        already: parsed.link_count() - rows.len(),
        keys: kept
            .iter()
            .map(|(at, _)| stash_key(at, Some(FROM_ONETAB)))
            .collect(),
        rows,
        span: (dated(oldest), dated(0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = "\
https://example.org/one | One | with a bar
https://example.com/two | Two

https://example.net/three |
chrome://extensions/ | Extensions
not a link at all
https://example.org/one | One again

https://example.org/four
";

    fn urls(group: &[Entry]) -> Vec<&str> {
        group.iter().map(|e| e.url.as_str()).collect()
    }

    #[test]
    fn reads_groups_titles_and_leftovers() {
        let parsed = parse(EXPORT);
        assert_eq!(parsed.groups.len(), 3);
        assert_eq!(
            urls(&parsed.groups[0]),
            ["https://example.org/one", "https://example.com/two"]
        );
        assert_eq!(parsed.groups[0][0].title, "One | with a bar");
        assert_eq!(
            urls(&parsed.groups[1]),
            ["https://example.net/three"],
            "the repeat of one is dropped"
        );
        assert_eq!(
            parsed.groups[1][0].title, "https://example.net/three",
            "an empty title falls back to the URL"
        );
        assert_eq!(urls(&parsed.groups[2]), ["https://example.org/four"]);
        assert_eq!((parsed.not_links, parsed.repeats), (2, 1));
        assert_eq!(parsed.link_count(), 4);
    }

    #[test]
    fn windows_line_ends_and_extra_blank_lines_change_nothing() {
        let crlf = EXPORT
            .replace('\n', "\r\n")
            .replace("\r\n\r\n", "\r\n\r\n\r\n");
        assert_eq!(parse(&crlf), parse(EXPORT));
        assert_eq!(parse("\n\n  \n"), Parsed::default());
    }

    fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("id{n}")
        }
    }

    const BASE: i64 = 1_797_465_600_000; // 2026-12-17T00:00:00.000Z

    #[test]
    fn newest_group_gets_the_newest_time_and_highest_positions() {
        let parsed = parse(EXPORT);
        let plan = plan(&parsed, &HashSet::new(), BASE, 10, counter());
        let at = |url: &str| plan.rows.iter().find(|r| r.url == url).unwrap();
        assert_eq!(at("https://example.org/one").at, "2026-12-17T00:00:00.000Z");
        assert_eq!(
            at("https://example.net/three").at,
            "2026-12-16T23:59:59.999Z"
        );
        assert_eq!(
            at("https://example.org/four").at,
            "2026-12-16T23:59:59.998Z"
        );
        // Oldest group first: four (11), three (12), then one (13) and two (14).
        assert_eq!(at("https://example.org/four").position, 11);
        assert_eq!(at("https://example.net/three").position, 12);
        assert_eq!(at("https://example.org/one").position, 13);
        assert_eq!(at("https://example.com/two").position, 14);
        assert_eq!(
            plan.keys,
            [
                "2026-12-17T00:00:00.000Z|onetab",
                "2026-12-16T23:59:59.999Z|onetab",
                "2026-12-16T23:59:59.998Z|onetab",
            ]
        );
        assert_eq!(
            plan.span,
            (
                "2026-12-16T23:59:59.998Z".to_owned(),
                "2026-12-17T00:00:00.000Z".to_owned()
            )
        );
        assert_eq!(plan.already, 0);
    }

    #[test]
    fn links_on_the_shelf_are_left_out_and_empty_groups_make_no_session() {
        let parsed = parse(EXPORT);
        let shelved = HashSet::from(["https://example.net/three".to_owned()]);
        let plan = plan(&parsed, &shelved, BASE, 0, counter());
        assert_eq!(plan.rows.len(), 3);
        assert_eq!(plan.already, 1);
        assert_eq!(plan.keys.len(), 2, "the second group had only three");
        assert!(
            plan.rows
                .iter()
                .all(|r| r.url != "https://example.net/three")
        );
        assert_eq!(
            plan.span.0, "2026-12-16T23:59:59.998Z",
            "the span still covers every group"
        );
    }
}
