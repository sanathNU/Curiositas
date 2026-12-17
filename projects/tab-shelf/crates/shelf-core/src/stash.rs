//! Turning a stash request from the browser extension into rows to insert.
//!
//! A stash is one `POST /api/stash` carrying a client-made `batch_id`. The
//! batch id makes retries safe: the Worker records it with the links in one
//! transaction, so a request that already got through is not stored twice.
//! Links that can't be stored come back in `skipped`, and the extension keeps
//! those tabs open.

use serde::{Deserialize, Serialize};

use crate::ShelfError;
use crate::group::FROM_WEB;
use crate::time::is_iso_millis;
use crate::validate::{check_id, clean_title, normalize_url, parse_tags};

/// Most links one stash may carry.
pub const MAX_LINKS_PER_STASH: usize = 500;
/// Longest device label kept, in characters.
pub const MAX_DEVICE_CHARS: usize = 40;
/// Device label used when the extension sends none.
pub const DEFAULT_DEVICE: &str = "extension";

/// The JSON body of `POST /api/stash`.
#[derive(Debug, Clone, Deserialize)]
pub struct StashRequest {
    pub batch_id: String,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    /// Tags for the whole stash, typed as on the shelf: `papers, later`.
    #[serde(default)]
    pub tags: Option<String>,
    pub links: Vec<StashedTab>,
}

/// One tab as the extension saw it.
#[derive(Debug, Clone, Deserialize)]
pub struct StashedTab {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub stashed_at: Option<String>,
}

/// A tab that was not stored, with the URL exactly as it was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub url: String,
    pub reason: String,
}

/// A validated link, ready for [`crate::sql::insert_link`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedLink {
    pub url: String,
    pub title: String,
    pub stashed_at: String,
}

/// What a stash request turns into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashPlan {
    pub batch_id: String,
    /// `None` puts the links in the Inbox.
    pub folder_id: Option<String>,
    pub device: String,
    /// Normalised by [`parse_tags`].
    pub tags: Vec<String>,
    /// In the order sent, without repeats of the same URL.
    pub links: Vec<PlannedLink>,
    pub skipped: Vec<Skipped>,
}

impl StashPlan {
    /// Takes out the links whose URLs are already on the shelf and returns
    /// those URLs, in the order sent. The extension may close those tabs:
    /// the shelf has them.
    pub fn drop_already_shelved(&mut self, shelved: &[String]) -> Vec<String> {
        let (dropped, kept): (Vec<PlannedLink>, Vec<PlannedLink>) = std::mem::take(&mut self.links)
            .into_iter()
            .partition(|link| shelved.contains(&link.url));
        self.links = kept;
        dropped.into_iter().map(|link| link.url).collect()
    }
}

/// Validates a stash request.
///
/// Request-level problems (bad batch id, no links, too many links) fail the
/// whole request. Link-level problems (unsupported scheme, unparsable URL)
/// only skip that link. A URL that appears twice is stored once and not
/// reported as skipped, so the extension closes both tabs. A missing or
/// malformed `stashed_at` becomes `now`. Bad tags fail the request.
pub fn plan(req: StashRequest, now: &str) -> Result<StashPlan, ShelfError> {
    let batch_id = check_id(&req.batch_id, "batch_id")?;
    let folder_id = match req.folder_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(id) => Some(check_id(id, "folder_id")?),
    };
    if req.links.is_empty() {
        return Err(ShelfError::Empty { field: "links" });
    }
    let tags = parse_tags(req.tags.as_deref().unwrap_or_default())?;
    if req.links.len() > MAX_LINKS_PER_STASH {
        return Err(ShelfError::TooLong {
            field: "links",
            max: MAX_LINKS_PER_STASH,
        });
    }

    let mut links: Vec<PlannedLink> = Vec::with_capacity(req.links.len());
    let mut skipped = Vec::new();
    for tab in req.links {
        match normalize_url(&tab.url) {
            Err(err) => skipped.push(Skipped {
                url: tab.url,
                reason: err.to_string(),
            }),
            Ok(url) if links.iter().any(|l| l.url == url) => {}
            Ok(url) => links.push(PlannedLink {
                title: clean_title(&tab.title, &url),
                stashed_at: tab
                    .stashed_at
                    .filter(|t| is_iso_millis(t))
                    .unwrap_or_else(|| now.to_owned()),
                url,
            }),
        }
    }
    Ok(StashPlan {
        batch_id,
        folder_id,
        device: clean_device(req.device.as_deref()),
        tags,
        links,
        skipped,
    })
}

fn clean_device(raw: Option<&str>) -> String {
    let label: String = raw
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_DEVICE_CHARS)
        .collect();
    // "web" marks links added on the shelf itself, which group by day.
    if label.is_empty() || label == FROM_WEB {
        DEFAULT_DEVICE.to_owned()
    } else {
        label
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-16T12:00:00.000Z";

    fn tab(url: &str) -> StashedTab {
        StashedTab {
            url: url.into(),
            title: format!("Title of {url}"),
            stashed_at: None,
        }
    }

    fn request(links: Vec<StashedTab>) -> StashRequest {
        StashRequest {
            batch_id: "3f2b8c1e-5d4a-4e8f-9a0b-1c2d3e4f5a6b".into(),
            folder_id: None,
            device: Some("  desktop   chromium ".into()),
            tags: None,
            links,
        }
    }

    #[test]
    fn tags_cover_the_whole_stash() {
        let mut req = request(vec![tab("https://example.org/a")]);
        req.tags = Some("#Later, papers later".into());
        assert_eq!(plan(req, NOW).unwrap().tags, ["later", "papers"]);

        let mut bad = request(vec![tab("https://example.org/a")]);
        bad.tags = Some("x".repeat(49));
        assert!(plan(bad, NOW).is_err());
    }

    #[test]
    fn links_already_on_the_shelf_drop_out() {
        let req = request(vec![
            tab("https://example.org/a"),
            tab("https://example.org/b"),
            tab("https://example.org/c"),
        ]);
        let mut plan = plan(req, NOW).unwrap();
        let shelved = vec![
            "https://example.org/c".to_owned(),
            "https://example.org/a".to_owned(),
        ];
        assert_eq!(
            plan.drop_already_shelved(&shelved),
            ["https://example.org/a", "https://example.org/c"]
        );
        let left: Vec<&str> = plan.links.iter().map(|l| l.url.as_str()).collect();
        assert_eq!(left, ["https://example.org/b"]);
    }

    #[test]
    fn device_web_is_reserved_for_the_shelf() {
        let mut req = request(vec![tab("https://example.org/a")]);
        req.device = Some("web".into());
        assert_eq!(plan(req, NOW).unwrap().device, DEFAULT_DEVICE);
    }

    #[test]
    fn plans_valid_links_and_skips_the_rest() {
        let plan = plan(
            request(vec![
                tab("https://example.org/a"),
                tab("chrome://settings"),
                tab("not a url"),
                tab("https://example.org/b"),
            ]),
            NOW,
        )
        .unwrap();
        let urls: Vec<&str> = plan.links.iter().map(|l| l.url.as_str()).collect();
        assert_eq!(urls, ["https://example.org/a", "https://example.org/b"]);
        let skipped: Vec<&str> = plan.skipped.iter().map(|s| s.url.as_str()).collect();
        assert_eq!(skipped, ["chrome://settings", "not a url"]);
        assert_eq!(plan.device, "desktop chromium");
        assert_eq!(plan.folder_id, None);
    }

    #[test]
    fn stores_a_repeated_url_once_without_skipping_it() {
        let plan = plan(
            request(vec![
                tab("https://example.org/a"),
                tab("https://example.org/a"),
            ]),
            NOW,
        )
        .unwrap();
        assert_eq!(plan.links.len(), 1);
        assert!(plan.skipped.is_empty());
    }

    #[test]
    fn keeps_good_timestamps_and_replaces_bad_ones() {
        let mut good = tab("https://example.org/a");
        good.stashed_at = Some("2026-12-01T08:30:00.000Z".into());
        let mut bad = tab("https://example.org/b");
        bad.stashed_at = Some("yesterday".into());
        let plan = plan(request(vec![good, bad]), NOW).unwrap();
        assert_eq!(plan.links[0].stashed_at, "2026-12-01T08:30:00.000Z");
        assert_eq!(plan.links[1].stashed_at, NOW);
    }

    #[test]
    fn empty_titles_fall_back_to_the_url() {
        let mut untitled = tab("https://example.org/a");
        untitled.title = "   ".into();
        let plan = plan(request(vec![untitled]), NOW).unwrap();
        assert_eq!(plan.links[0].title, "https://example.org/a");
    }

    #[test]
    fn refuses_bad_ids_and_link_counts() {
        let mut bad_batch = request(vec![tab("https://example.org/")]);
        bad_batch.batch_id = "has spaces".into();
        assert_eq!(
            plan(bad_batch, NOW),
            Err(ShelfError::BadId { field: "batch_id" })
        );

        let mut bad_folder = request(vec![tab("https://example.org/")]);
        bad_folder.folder_id = Some("../etc".into());
        assert_eq!(
            plan(bad_folder, NOW),
            Err(ShelfError::BadId { field: "folder_id" })
        );

        assert_eq!(
            plan(request(vec![]), NOW),
            Err(ShelfError::Empty { field: "links" })
        );
        let many = (0..=MAX_LINKS_PER_STASH)
            .map(|i| tab(&format!("https://example.org/{i}")))
            .collect();
        assert!(matches!(
            plan(request(many), NOW),
            Err(ShelfError::TooLong { field: "links", .. })
        ));
    }

    #[test]
    fn blank_folder_means_inbox_and_blank_device_gets_a_default() {
        let mut req = request(vec![tab("https://example.org/")]);
        req.folder_id = Some("  ".into());
        req.device = None;
        let plan = plan(req, NOW).unwrap();
        assert_eq!(plan.folder_id, None);
        assert_eq!(plan.device, DEFAULT_DEVICE);
    }
}
