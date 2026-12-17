//! Rows as the pages and API see them. Field names match the SQL column
//! aliases in [`crate::sql`], so D1 results deserialise straight into these.

use serde::{Deserialize, Deserializer, Serialize};

/// A folder with what the folder grid shows about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FolderSummary {
    pub id: String,
    pub name: String,
    /// The folder this one sits in; `None` at the top level.
    #[serde(default)]
    pub parent_id: Option<String>,
    pub note: Option<String>,
    /// Sorted. Stored as rows in `folder_tags`, read as one space-joined column.
    #[serde(default, deserialize_with = "tags_from_joined")]
    pub tags: Vec<String>,
    /// Active links: not archived, not in Trash.
    pub link_count: i64,
    pub last_stashed_at: Option<String>,
    pub archived_at: Option<String>,
    pub version: i64,
}

/// One stashed link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    /// `None` means the link is in the Inbox.
    pub folder_id: Option<String>,
    pub url: String,
    pub title: String,
    pub position: f64,
    pub stashed_at: String,
    pub stashed_from: Option<String>,
    /// The stash it was moved into, if it was; see [`crate::group::link_stash_key`].
    #[serde(default)]
    pub stash_key: Option<String>,
    pub archived_at: Option<String>,
    /// When the link was last opened from the shelf, if ever.
    #[serde(default)]
    pub last_visited_at: Option<String>,
    pub version: i64,
}

/// One tag on one stash (see [`crate::group`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StashTag {
    pub stash_key: String,
    pub tag: String,
}

/// The numbers in the shelf's footer. Counts leave out archived and
/// trashed links unless the name says otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    pub links: i64,
    /// Links opened from the shelf at least once.
    pub visited: i64,
    /// Every open from the shelf, repeats included, of any link.
    pub opens: i64,
    pub stashes: i64,
    pub folders: i64,
    pub archived: i64,
    pub stashed_this_week: i64,
    pub opened_this_week: i64,
    /// The oldest `stashed_at` on the shelf.
    pub since: Option<String>,
    /// Links in Trash.
    #[serde(default)]
    pub trashed: i64,
}

/// A registered Access service token, as the auth check needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub id: String,
    /// `extension` or `ai`.
    pub kind: String,
    pub revoked_at: Option<String>,
}

impl Token {
    /// True for an extension token that hasn't been revoked.
    pub fn is_live_extension(&self) -> bool {
        self.kind == "extension" && self.revoked_at.is_none()
    }
}

/// A URL found on the shelf.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UrlRow {
    pub url: String,
}

/// A link in Trash, as [`crate::sql::list_trash`] lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TrashedLink {
    pub id: String,
    /// Where it was: a folder, or `None` for the Inbox.
    pub folder_id: Option<String>,
    pub url: String,
    pub title: String,
    /// When it went to Trash; shared by every link of one delete.
    pub deleted_at: String,
}

/// A single `COUNT(*)` result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Count {
    pub n: i64,
}

/// Tags never contain whitespace (see [`crate::validate::parse_tags`]), so a
/// space-joined `GROUP_CONCAT` splits back cleanly.
fn tags_from_joined<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let joined: Option<String> = Option::deserialize(deserializer)?;
    let mut tags: Vec<String> = joined
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    tags.sort();
    Ok(tags)
}
