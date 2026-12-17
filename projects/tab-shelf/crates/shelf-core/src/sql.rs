//! Every SQL statement the shelf runs, as plain data. The Worker binds them to
//! D1; the native tests bind the same statements to rusqlite, against the same
//! migrations. Parameters are numbered (`?1`), which D1 supports.

/// A bound parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Text(s.to_owned())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::Text(s)
    }
}

impl From<f64> for Value {
    fn from(x: f64) -> Self {
        Value::Real(x)
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Self {
        Value::Int(n)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Null, Into::into)
    }
}

/// One SQL statement and its parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub sql: &'static str,
    pub params: Vec<Value>,
}

impl Stmt {
    fn new(sql: &'static str, params: Vec<Value>) -> Self {
        Stmt { sql, params }
    }
}

/// A link about to be inserted. Fields are already validated.
#[derive(Debug, Clone, Copy)]
pub struct NewLink<'a> {
    pub id: &'a str,
    /// `None` puts the link in the Inbox.
    pub folder_id: Option<&'a str>,
    pub url: &'a str,
    pub title: &'a str,
    pub stashed_at: &'a str,
    pub stashed_from: Option<&'a str>,
}

/// Columns of [`crate::model::FolderSummary`], followed by the given tail.
macro_rules! folder_select {
    ($tail:literal) => {
        concat!(
            "SELECT f.id, f.name, f.parent_id, f.note, f.archived_at, f.version, ",
            "(SELECT GROUP_CONCAT(t.tag, ' ') FROM folder_tags t WHERE t.folder_id = f.id) AS tags, ",
            "(SELECT COUNT(*) FROM links l WHERE l.folder_id = f.id ",
            "AND l.archived_at IS NULL AND l.deleted_at IS NULL) AS link_count, ",
            "(SELECT MAX(l.stashed_at) FROM links l WHERE l.folder_id = f.id ",
            "AND l.deleted_at IS NULL) AS last_stashed_at ",
            "FROM folders f ",
            $tail
        )
    };
}

/// Columns of [`crate::model::Link`], followed by the given tail.
macro_rules! link_select {
    ($tail:literal) => {
        concat!(
            "SELECT id, folder_id, url, title, position, stashed_at, stashed_from, stash_key, ",
            "archived_at, version, ",
            "(SELECT MAX(v.visited_at) FROM visits v WHERE v.link_id = links.id) AS last_visited_at ",
            "FROM links ",
            $tail
        )
    };
}

/// Creates a folder inside `parent_id`, or at the top level.
pub fn insert_folder(id: &str, name: &str, parent_id: Option<&str>, now: &str) -> Stmt {
    Stmt::new(
        "INSERT INTO folders (id, name, parent_id, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?4)",
        vec![id.into(), name.into(), parent_id.into(), now.into()],
    )
}

/// Moves a folder into `parent_id` (or to the top level) and bumps its
/// version. Changes nothing, rather than making a loop, when `parent_id` is
/// the folder itself or anything inside it: the recursive query walks up
/// from the new parent and looks for the folder on the way.
pub fn set_folder_parent(id: &str, parent_id: Option<&str>, now: &str) -> Stmt {
    Stmt::new(
        "UPDATE folders SET parent_id = ?2, updated_at = ?3, version = version + 1 \
         WHERE id = ?1 AND parent_id IS NOT ?2 \
           AND (?2 IS NULL OR NOT EXISTS ( \
             WITH RECURSIVE up(id) AS ( \
               SELECT ?2 \
               UNION \
               SELECT f.parent_id FROM folders f JOIN up ON f.id = up.id \
               WHERE f.parent_id IS NOT NULL) \
             SELECT 1 FROM up WHERE up.id = ?1))",
        vec![id.into(), parent_id.into(), now.into()],
    )
}

/// Adds tags to a folder that has none yet, e.g. right after creating it.
/// Leaves the version alone.
pub fn add_folder_tags(folder_id: &str, tags: &[String]) -> Vec<Stmt> {
    tags.iter()
        .map(|tag| {
            Stmt::new(
                "INSERT INTO folder_tags (folder_id, tag) VALUES (?1, ?2)",
                vec![folder_id.into(), tag.as_str().into()],
            )
        })
        .collect()
}

/// Replaces a folder's tags and bumps its version. Run as one batch.
pub fn replace_folder_tags(folder_id: &str, tags: &[String], now: &str) -> Vec<Stmt> {
    let clear = Stmt::new(
        "DELETE FROM folder_tags WHERE folder_id = ?1",
        vec![folder_id.into()],
    );
    let bump = Stmt::new(
        "UPDATE folders SET version = version + 1, updated_at = ?2 WHERE id = ?1",
        vec![folder_id.into(), now.into()],
    );
    std::iter::once(clear)
        .chain(add_folder_tags(folder_id, tags))
        .chain(std::iter::once(bump))
        .collect()
}

/// Active (not archived) folders, most recently stashed into first.
pub fn list_active_folders() -> Stmt {
    Stmt::new(
        folder_select!(
            "WHERE f.archived_at IS NULL ORDER BY last_stashed_at DESC NULLS LAST, f.name COLLATE NOCASE"
        ),
        vec![],
    )
}

/// One folder by id, archived or not.
pub fn get_folder(id: &str) -> Stmt {
    Stmt::new(folder_select!("WHERE f.id = ?1"), vec![id.into()])
}

/// Adds a link at the end of its folder (or the Inbox).
pub fn insert_link(link: &NewLink<'_>) -> Stmt {
    Stmt::new(
        "INSERT INTO links (id, folder_id, url, title, position, stashed_at, stashed_from, updated_at) \
         VALUES (?1, ?2, ?3, ?4, \
                 (SELECT COALESCE(MAX(position), 0) + 1 FROM links WHERE folder_id IS ?2), \
                 ?5, ?6, ?5)",
        vec![
            link.id.into(),
            link.folder_id.into(),
            link.url.into(),
            link.title.into(),
            link.stashed_at.into(),
            link.stashed_from.into(),
        ],
    )
}

/// Active links in a folder (`None` = Inbox), newest (last in shelf order)
/// first, so a `limit` keeps the most recent. `None` returns all of them.
pub fn list_links(folder_id: Option<&str>, limit: Option<u32>) -> Stmt {
    list_links_page(folder_id, limit, None)
}

/// Like [`list_links`], but only links below position `before`: the next
/// page, when `before` is the lowest position of the page shown.
pub fn list_links_page(folder_id: Option<&str>, limit: Option<u32>, before: Option<f64>) -> Stmt {
    Stmt::new(
        link_select!(
            "WHERE folder_id IS ?1 AND archived_at IS NULL AND deleted_at IS NULL \
               AND (?3 IS NULL OR position < ?3) \
             ORDER BY position DESC LIMIT ?2"
        ),
        vec![
            folder_id.into(),
            limit.map_or(-1, i64::from).into(),
            before.into(),
        ],
    )
}

/// The highest position in a folder (`None` = Inbox), trashed links
/// included, rounded down; 0 if it's empty. A [`crate::model::Count`] row.
pub fn highest_position(folder_id: Option<&str>) -> Stmt {
    Stmt::new(
        "SELECT CAST(COALESCE(MAX(position), 0) AS INTEGER) AS n FROM links WHERE folder_id IS ?1",
        vec![folder_id.into()],
    )
}

/// Inserts imported links into a folder (`None` = Inbox), all from OneTab.
/// `rows_json` is a JSON array of [`crate::onetab::Row`], at most
/// [`crate::onetab::ROWS_PER_STATEMENT`] of them.
pub fn insert_import(rows_json: &str, folder_id: Option<&str>, now: &str) -> Stmt {
    Stmt::new(
        "INSERT INTO links (id, folder_id, url, title, position, stashed_at, stashed_from, updated_at) \
         SELECT json_extract(value, '$.id'), ?2, json_extract(value, '$.url'), \
                json_extract(value, '$.title'), json_extract(value, '$.position'), \
                json_extract(value, '$.at'), ?4, ?3 \
         FROM json_each(?1)",
        vec![
            rows_json.into(),
            folder_id.into(),
            now.into(),
            crate::onetab::FROM_ONETAB.into(),
        ],
    )
}

/// [`insert_import`] statements for all of `rows`,
/// [`crate::onetab::ROWS_PER_STATEMENT`] at a time. Run as one batch.
pub fn insert_import_all(
    rows: &[crate::onetab::Row],
    folder_id: Option<&str>,
    now: &str,
) -> Vec<Stmt> {
    rows.chunks(crate::onetab::ROWS_PER_STATEMENT)
        .map(|chunk| {
            let json = serde_json::to_string(chunk).unwrap_or_else(|_| "[]".to_owned());
            insert_import(&json, folder_id, now)
        })
        .collect()
}

/// Gives every one of `stash_keys` all of `tags`, in one statement.
pub fn tag_stashes(stash_keys: &[String], tags: &[String]) -> Stmt {
    let keys = serde_json::to_string(stash_keys).unwrap_or_else(|_| "[]".to_owned());
    let tags = serde_json::to_string(tags).unwrap_or_else(|_| "[]".to_owned());
    Stmt::new(
        "INSERT OR IGNORE INTO stash_tags (stash_key, tag) \
         SELECT k.value, t.value FROM json_each(?1) k, json_each(?2) t",
        vec![keys.into(), tags.into()],
    )
}

/// How many links of one import (`span`, from [`crate::onetab::Plan`]) are
/// still on the shelf. A [`crate::model::Count`] row.
pub fn count_import(span: (&str, &str)) -> Stmt {
    Stmt::new(
        "SELECT COUNT(*) AS n FROM links \
         WHERE stashed_from = ?3 AND stashed_at BETWEEN ?1 AND ?2 AND deleted_at IS NULL",
        vec![
            span.0.into(),
            span.1.into(),
            crate::onetab::FROM_ONETAB.into(),
        ],
    )
}

/// Moves what is left of one import to Trash, as one delete (mark `now`),
/// so the Trash notice's Undo brings it back.
pub fn trash_import(span: (&str, &str), now: &str) -> Stmt {
    Stmt::new(
        "UPDATE links SET deleted_at = ?3, updated_at = ?3, version = version + 1 \
         WHERE stashed_from = ?4 AND stashed_at BETWEEN ?1 AND ?2 AND deleted_at IS NULL",
        vec![
            span.0.into(),
            span.1.into(),
            now.into(),
            crate::onetab::FROM_ONETAB.into(),
        ],
    )
}

/// Number of active links in a folder (`None` = Inbox).
pub fn count_links(folder_id: Option<&str>) -> Stmt {
    Stmt::new(
        "SELECT COUNT(*) AS n FROM links \
         WHERE folder_id IS ?1 AND archived_at IS NULL AND deleted_at IS NULL",
        vec![folder_id.into()],
    )
}

/// Which of `urls` are already on the shelf, in any folder (archived and
/// trashed links don't count). Rows are [`crate::model::UrlRow`].
pub fn already_shelved(urls: &[&str]) -> Stmt {
    let urls = serde_json::to_string(urls).unwrap_or_else(|_| "[]".to_owned());
    Stmt::new(
        "SELECT DISTINCT url FROM links \
         WHERE archived_at IS NULL AND deleted_at IS NULL \
           AND url IN (SELECT value FROM json_each(?1))",
        vec![urls.into()],
    )
}

/// The active link with this URL, if any, oldest first.
pub fn find_link_by_url(url: &str) -> Stmt {
    Stmt::new(
        link_select!(
            "WHERE url = ?1 AND archived_at IS NULL AND deleted_at IS NULL \
             ORDER BY stashed_at LIMIT 1"
        ),
        vec![url.into()],
    )
}

/// Records a stash's idempotency key. Runs first in the stash's batch, so a
/// repeated `batch_id` hits the primary key and rolls the whole stash back.
pub fn insert_stash_batch(batch_id: &str, token_id: Option<&str>, now: &str) -> Stmt {
    Stmt::new(
        "INSERT INTO stash_batches (batch_id, token_id, created_at) VALUES (?1, ?2, ?3)",
        vec![batch_id.into(), token_id.into(), now.into()],
    )
}

/// Whether a stash with this `batch_id` was already stored (`n` is 0 or 1).
pub fn count_stash_batch(batch_id: &str) -> Stmt {
    Stmt::new(
        "SELECT COUNT(*) AS n FROM stash_batches WHERE batch_id = ?1",
        vec![batch_id.into()],
    )
}

/// Moves a link to the end of a folder (`None` = Inbox) and bumps its
/// version. A link already there, or in Trash, is left alone. Run one per
/// link, in shelf order, so the moved links keep their order.
pub fn move_link(link_id: &str, folder_id: Option<&str>, now: &str) -> Stmt {
    Stmt::new(
        "UPDATE links SET folder_id = ?2, \
                position = (SELECT COALESCE(MAX(position), 0) + 1 FROM links WHERE folder_id IS ?2), \
                updated_at = ?3, version = version + 1 \
         WHERE id = ?1 AND folder_id IS NOT ?2 AND deleted_at IS NULL",
        vec![link_id.into(), folder_id.into(), now.into()],
    )
}

/// Moves a link into another stash (`stash_key`), at the end of it, and bumps
/// its version. The link stays in its folder and keeps its `stashed_at`.
pub fn move_link_to_stash(link_id: &str, stash_key: &str, now: &str) -> Stmt {
    Stmt::new(
        "UPDATE links SET stash_key = ?2, \
                position = (SELECT COALESCE(MAX(p.position), 0) + 1 FROM links p \
                            WHERE p.folder_id IS links.folder_id), \
                updated_at = ?3, version = version + 1 \
         WHERE id = ?1 AND deleted_at IS NULL",
        vec![link_id.into(), stash_key.into(), now.into()],
    )
}

/// How long a link stays in Trash before [`purge_trash`] deletes it for good.
pub const TRASH_KEEP_DAYS: i64 = 30;

/// Moves a link to Trash. `now` doubles as the delete's mark: every link
/// trashed by one action shares it, so Undo ([`restore_trashed_at`]) brings
/// back exactly those. A link already in Trash keeps its mark.
pub fn trash_link(link_id: &str, now: &str) -> Stmt {
    Stmt::new(
        "UPDATE links SET deleted_at = ?2, updated_at = ?2, version = version + 1 \
         WHERE id = ?1 AND deleted_at IS NULL",
        vec![link_id.into(), now.into()],
    )
}

/// Brings back every link that one delete moved to Trash, in its old place.
pub fn restore_trashed_at(deleted_at: &str, now: &str) -> Stmt {
    Stmt::new(
        "UPDATE links SET deleted_at = NULL, updated_at = ?2, version = version + 1 \
         WHERE deleted_at = ?1",
        vec![deleted_at.into(), now.into()],
    )
}

/// Brings one link back from Trash, in its old place.
pub fn restore_link(link_id: &str, now: &str) -> Stmt {
    Stmt::new(
        "UPDATE links SET deleted_at = NULL, updated_at = ?2, version = version + 1 \
         WHERE id = ?1 AND deleted_at IS NOT NULL",
        vec![link_id.into(), now.into()],
    )
}

/// Deletes for good the links trashed before `cutoff`, visits first. Run as
/// one batch.
pub fn purge_trash(cutoff: &str) -> Vec<Stmt> {
    vec![
        Stmt::new(
            "DELETE FROM visits WHERE link_id IN \
               (SELECT id FROM links WHERE deleted_at IS NOT NULL AND deleted_at < ?1)",
            vec![cutoff.into()],
        ),
        Stmt::new(
            "DELETE FROM links WHERE deleted_at IS NOT NULL AND deleted_at < ?1",
            vec![cutoff.into()],
        ),
    ]
}

/// Deletes every link in Trash for good, visits first. Run as one batch.
pub fn empty_trash() -> Vec<Stmt> {
    vec![
        Stmt::new(
            "DELETE FROM visits WHERE link_id IN (SELECT id FROM links WHERE deleted_at IS NOT NULL)",
            Vec::new(),
        ),
        Stmt::new("DELETE FROM links WHERE deleted_at IS NOT NULL", Vec::new()),
    ]
}

/// Links in Trash, most recently deleted first, as
/// [`crate::model::TrashedLink`] rows.
pub fn list_trash(limit: u32) -> Stmt {
    Stmt::new(
        "SELECT id, folder_id, url, title, deleted_at FROM links \
         WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, position DESC LIMIT ?1",
        vec![i64::from(limit).into()],
    )
}

/// Adds tags to a stash, keeping any it has.
pub fn add_stash_tags(stash_key: &str, tags: &[String]) -> Vec<Stmt> {
    tags.iter()
        .map(|tag| {
            Stmt::new(
                "INSERT OR IGNORE INTO stash_tags (stash_key, tag) VALUES (?1, ?2)",
                vec![stash_key.into(), tag.as_str().into()],
            )
        })
        .collect()
}

/// Replaces a stash's tags. Run as one batch.
pub fn replace_stash_tags(stash_key: &str, tags: &[String]) -> Vec<Stmt> {
    let clear = Stmt::new(
        "DELETE FROM stash_tags WHERE stash_key = ?1",
        vec![stash_key.into()],
    );
    std::iter::once(clear)
        .chain(add_stash_tags(stash_key, tags))
        .collect()
}

/// The tags of the given stashes, as [`crate::model::StashTag`] rows.
pub fn stash_tags_for(stash_keys: &[&str]) -> Stmt {
    // One JSON array parameter instead of a variable-length `IN (?, ?, …)`.
    let keys = serde_json::to_string(stash_keys).unwrap_or_else(|_| "[]".to_owned());
    Stmt::new(
        "SELECT stash_key, tag FROM stash_tags \
         WHERE stash_key IN (SELECT value FROM json_each(?1))",
        vec![keys.into()],
    )
}

/// Records that a link was opened from the shelf. A missing or trashed link
/// records nothing.
pub fn record_visit(link_id: &str, now: &str) -> Stmt {
    Stmt::new(
        "INSERT INTO visits (link_id, visited_at) \
         SELECT id, ?2 FROM links WHERE id = ?1 AND deleted_at IS NULL",
        vec![link_id.into(), now.into()],
    )
}

/// The footer's numbers, as one [`crate::model::Stats`] row. `week_ago` is
/// the start of "this week". The stash count uses the same key as
/// [`crate::group::link_stash_key`].
pub fn stats(week_ago: &str) -> Stmt {
    Stmt::new(
        "SELECT \
           (SELECT COUNT(*) FROM links WHERE archived_at IS NULL AND deleted_at IS NULL) AS links, \
           (SELECT COUNT(*) FROM links l WHERE l.archived_at IS NULL AND l.deleted_at IS NULL \
              AND EXISTS (SELECT 1 FROM visits v WHERE v.link_id = l.id)) AS visited, \
           (SELECT COUNT(*) FROM visits) AS opens, \
           (SELECT COUNT(DISTINCT COALESCE(stash_key, \
              CASE WHEN stashed_from = 'web' THEN substr(stashed_at, 1, 10) ELSE stashed_at END \
              || '|' || COALESCE(stashed_from, ''))) \
            FROM links WHERE archived_at IS NULL AND deleted_at IS NULL) AS stashes, \
           (SELECT COUNT(*) FROM folders WHERE archived_at IS NULL) AS folders, \
           (SELECT COUNT(*) FROM links WHERE archived_at IS NOT NULL AND deleted_at IS NULL) AS archived, \
           (SELECT COUNT(*) FROM links WHERE deleted_at IS NULL AND stashed_at >= ?1) AS stashed_this_week, \
           (SELECT COUNT(*) FROM visits WHERE visited_at >= ?1) AS opened_this_week, \
           (SELECT MIN(stashed_at) FROM links WHERE deleted_at IS NULL) AS since, \
           (SELECT COUNT(*) FROM links WHERE deleted_at IS NOT NULL) AS trashed",
        vec![week_ago.into()],
    )
}

/// The token registered for an Access service token's Client ID.
pub fn find_token(access_client_id: &str) -> Stmt {
    Stmt::new(
        "SELECT id, kind, revoked_at FROM tokens WHERE access_client_id = ?1",
        vec![access_client_id.into()],
    )
}

/// The version check that starts every change in an edit batch: inserts `0`
/// into `version_guard` when the link is missing or its version moved on,
/// which fails the table's `CHECK` and rolls back the whole batch. (A D1
/// batch can't branch on what it reads, and an `UPDATE` matching no rows is
/// not an error, so the check has to raise one itself.)
pub fn guard_link_version(link_id: &str, base_version: i64) -> Stmt {
    Stmt::new(
        "INSERT INTO version_guard (ok) \
         SELECT COALESCE((SELECT version = ?2 FROM links WHERE id = ?1), 0)",
        vec![link_id.into(), base_version.into()],
    )
}

/// Empties `version_guard`; the last statement of every edit batch.
pub fn clear_version_guard() -> Stmt {
    Stmt::new("DELETE FROM version_guard", vec![])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_replacement_is_clear_inserts_bump() {
        let stmts = replace_folder_tags("f1", &["a".into(), "b".into()], "now");
        assert_eq!(stmts.len(), 4);
        assert!(stmts[0].sql.starts_with("DELETE"));
        assert!(stmts[3].sql.starts_with("UPDATE"));
    }
}
