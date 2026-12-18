//! Runs the real migrations and the statements from `shelf_core::sql` against
//! an in-memory SQLite database, the same engine D1 uses. All data here is
//! synthetic.

use std::collections::HashSet;

use rusqlite::{Connection, types::Value as SqlValue};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value as Json};
use shelf_core::group::{self, group_links, stash_key};
use shelf_core::model::{Count, FolderSummary, Link, StashTag, Stats, TrashedLink, UrlRow};
use shelf_core::onetab;
use shelf_core::sql::{self, NewLink, Stmt, Value};

const MIGRATIONS: [&str; 4] = [
    include_str!("../../../migrations/0001_init.sql"),
    include_str!("../../../migrations/0002_stash_tags.sql"),
    include_str!("../../../migrations/0003_nested_folders.sql"),
    include_str!("../../../migrations/0004_link_stash.sql"),
];

fn db() -> Connection {
    let conn = Connection::open_in_memory().expect("open in-memory db");
    // D1 enforces foreign keys; plain SQLite needs asking.
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    for migration in MIGRATIONS {
        conn.execute_batch(migration).expect("apply migration");
    }
    conn
}

fn params(stmt: &Stmt) -> Vec<SqlValue> {
    stmt.params
        .iter()
        .map(|v| match v {
            Value::Null => SqlValue::Null,
            Value::Int(n) => SqlValue::Integer(*n),
            Value::Real(x) => SqlValue::Real(*x),
            Value::Text(s) => SqlValue::Text(s.clone()),
        })
        .collect()
}

fn run(conn: &Connection, stmt: &Stmt) -> rusqlite::Result<usize> {
    conn.execute(stmt.sql, rusqlite::params_from_iter(params(stmt)))
}

/// Mirrors D1's `batch()`: one transaction, all or nothing.
fn run_batch(conn: &mut Connection, stmts: &[Stmt]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    for stmt in stmts {
        tx.execute(stmt.sql, rusqlite::params_from_iter(params(stmt)))?;
    }
    tx.commit()
}

/// Turns rows into JSON objects keyed by column name, then into `T`, the way
/// D1 hands rows to serde in the Worker.
fn query<T: DeserializeOwned>(conn: &Connection, stmt: &Stmt) -> Vec<T> {
    let mut prepared = conn.prepare(stmt.sql).expect("prepare");
    let names: Vec<String> = prepared.column_names().map(str::to_owned).collect();
    let rows = prepared
        .query_map(rusqlite::params_from_iter(params(stmt)), |row| {
            let mut obj = Map::new();
            for (i, name) in names.iter().enumerate() {
                let value = match row.get::<_, SqlValue>(i)? {
                    SqlValue::Null => Json::Null,
                    SqlValue::Integer(n) => Json::from(n),
                    SqlValue::Real(x) => Json::from(x),
                    SqlValue::Text(s) => Json::from(s),
                    SqlValue::Blob(_) => Json::Null,
                };
                obj.insert(name.clone(), value);
            }
            Ok(Json::Object(obj))
        })
        .expect("query");
    rows.map(|r| serde_json::from_value(r.expect("row")).expect("deserialize row"))
        .collect()
}

fn link<'a>(id: &'a str, folder: Option<&'a str>, at: &'a str) -> NewLink<'a> {
    NewLink {
        id,
        folder_id: folder,
        url: "https://example.org/paper",
        title: "A synthetic paper",
        stashed_at: at,
        stashed_from: Some("test-device"),
    }
}

const T1: &str = "2026-12-16T10:00:00.000Z";
const T2: &str = "2026-12-16T11:00:00.000Z";
const T3: &str = "2026-12-16T12:00:00.000Z";

#[test]
fn folders_show_tags_counts_and_last_stash() {
    let mut conn = db();
    run(&conn, &sql::insert_folder("f-reading", "Reading", None, T1)).unwrap();
    run(&conn, &sql::insert_folder("f-talks", "Talks", None, T1)).unwrap();
    run_batch(
        &mut conn,
        &sql::replace_folder_tags("f-reading", &["longform".into(), "papers".into()], T1),
    )
    .unwrap();
    run(&conn, &sql::insert_link(&link("l1", Some("f-reading"), T1))).unwrap();
    run(&conn, &sql::insert_link(&link("l2", Some("f-reading"), T3))).unwrap();
    run(&conn, &sql::insert_link(&link("l3", Some("f-talks"), T2))).unwrap();

    let folders: Vec<FolderSummary> = query(&conn, &sql::list_active_folders());
    let names: Vec<&str> = folders.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Reading", "Talks"], "most recent stash first");
    assert_eq!(folders[0].tags, ["longform", "papers"]);
    assert_eq!(folders[0].link_count, 2);
    assert_eq!(folders[0].last_stashed_at.as_deref(), Some(T3));
    assert_eq!(folders[0].version, 2, "tag replacement bumps the version");
    assert!(folders[1].tags.is_empty());
}

#[test]
fn empty_folders_sort_last() {
    let conn = db();
    run(&conn, &sql::insert_folder("f-empty", "Aaa empty", None, T1)).unwrap();
    run(&conn, &sql::insert_folder("f-full", "Zzz full", None, T1)).unwrap();
    run(&conn, &sql::insert_link(&link("l1", Some("f-full"), T1))).unwrap();
    let folders: Vec<FolderSummary> = query(&conn, &sql::list_active_folders());
    assert_eq!(folders[0].id, "f-full");
    assert_eq!(folders[1].last_stashed_at, None);
}

#[test]
fn replacing_tags_drops_the_old_ones() {
    let mut conn = db();
    run(&conn, &sql::insert_folder("f", "Recipes", None, T1)).unwrap();
    run_batch(
        &mut conn,
        &sql::replace_folder_tags("f", &["old".into()], T1),
    )
    .unwrap();
    run_batch(
        &mut conn,
        &sql::replace_folder_tags("f", &["cooking".into(), "weeknight".into()], T2),
    )
    .unwrap();
    let folder: Vec<FolderSummary> = query(&conn, &sql::get_folder("f"));
    assert_eq!(folder[0].tags, ["cooking", "weeknight"]);
    assert_eq!(folder[0].version, 3);
}

#[test]
fn links_append_in_order_per_folder_and_inbox() {
    let conn = db();
    run(&conn, &sql::insert_folder("f", "reading", None, T1)).unwrap();
    for (id, folder) in [("a", Some("f")), ("x", None), ("b", Some("f")), ("y", None)] {
        run(&conn, &sql::insert_link(&link(id, folder, T1))).unwrap();
    }
    let in_folder: Vec<Link> = query(&conn, &sql::list_links(Some("f"), None));
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(
        in_folder.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
        ["b", "a"],
        "newest first"
    );
    assert_eq!(
        inbox.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
        ["y", "x"]
    );
    assert_eq!(
        in_folder.iter().map(|l| l.position).collect::<Vec<_>>(),
        [2.0, 1.0],
        "positions count separately in each folder"
    );
    assert_eq!(inbox[0].folder_id, None);

    let limited: Vec<Link> = query(&conn, &sql::list_links(None, Some(1)));
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].id, "y", "a limit keeps the newest");
    let count: Vec<Count> = query(&conn, &sql::count_links(None));
    assert_eq!(count[0].n, 2);
}

#[test]
fn archived_and_trashed_links_are_hidden() {
    let conn = db();
    for id in ["keep", "archived", "trashed"] {
        run(&conn, &sql::insert_link(&link(id, None, T1))).unwrap();
    }
    conn.execute(
        "UPDATE links SET archived_at = ?1 WHERE id = 'archived'",
        [T2],
    )
    .unwrap();
    conn.execute(
        "UPDATE links SET deleted_at = ?1 WHERE id = 'trashed'",
        [T2],
    )
    .unwrap();
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].id, "keep");
}

#[test]
fn links_cannot_point_at_missing_folders() {
    let conn = db();
    let result = run(
        &conn,
        &sql::insert_link(&link("l", Some("no-such-folder"), T1)),
    );
    assert!(result.is_err(), "foreign key should refuse the insert");
}

#[test]
fn version_guard_rolls_back_a_stale_batch() {
    let mut conn = db();
    run(&conn, &sql::insert_link(&link("l", None, T1))).unwrap();
    let retitle = Stmt {
        sql: "UPDATE links SET title = 'edited', version = version + 1 WHERE id = ?1",
        params: vec!["l".into()],
    };

    // Up to date: applies, and leaves the guard table empty.
    run_batch(
        &mut conn,
        &[
            sql::guard_link_version("l", 1),
            retitle.clone(),
            sql::clear_version_guard(),
        ],
    )
    .unwrap();

    // Stale (the AI read version 1, the row is now 2): nothing applies.
    let stale = run_batch(
        &mut conn,
        &[
            sql::guard_link_version("l", 1),
            retitle.clone(),
            sql::clear_version_guard(),
        ],
    );
    assert!(stale.is_err());

    // Missing row: also refused.
    let missing = run_batch(&mut conn, &[sql::guard_link_version("gone", 1)]);
    assert!(missing.is_err());

    let links: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(links[0].version, 2, "only the first batch applied");
    let guard_rows: i64 = conn
        .query_row("SELECT COUNT(*) FROM version_guard", [], |r| r.get(0))
        .unwrap();
    assert_eq!(guard_rows, 0);
}

#[test]
fn creating_with_tags_keeps_version_one() {
    let mut conn = db();
    let mut stmts = vec![sql::insert_folder("f", "Watch later", None, T1)];
    stmts.extend(sql::add_folder_tags("f", &["videos".into(), "work".into()]));
    run_batch(&mut conn, &stmts).unwrap();
    let folder: Vec<FolderSummary> = query(&conn, &sql::get_folder("f"));
    assert_eq!(folder[0].tags, ["videos", "work"]);
    assert_eq!(folder[0].version, 1);
}

#[test]
fn a_repeated_stash_batch_rolls_back_entirely() {
    use shelf_core::stash::{self, StashRequest, StashedTab};

    let mut conn = db();
    let req = || StashRequest {
        batch_id: "batch-1".into(),
        folder_id: None,
        device: Some("test-device".into()),
        tags: Some("later".into()),
        links: vec![
            StashedTab {
                url: "https://example.org/a".into(),
                title: "A".into(),
                stashed_at: None,
            },
            StashedTab {
                url: "https://example.org/b".into(),
                title: "B".into(),
                stashed_at: None,
            },
        ],
    };
    let stmts = |plan: &stash::StashPlan, ids: [&str; 2]| {
        let mut stmts = vec![sql::insert_stash_batch(&plan.batch_id, None, T1)];
        for (link, id) in plan.links.iter().zip(ids) {
            stmts.push(sql::insert_link(&NewLink {
                id,
                folder_id: plan.folder_id.as_deref(),
                url: &link.url,
                title: &link.title,
                stashed_at: &link.stashed_at,
                stashed_from: Some(&plan.device),
            }));
        }
        stmts
    };

    let plan = stash::plan(req(), T1).unwrap();
    run_batch(&mut conn, &stmts(&plan, ["l1", "l2"])).unwrap();

    // A retry of the same stash: the batch id collides, nothing new is stored.
    let retry = stash::plan(req(), T2).unwrap();
    assert!(run_batch(&mut conn, &stmts(&retry, ["l3", "l4"])).is_err());

    let seen: Vec<Count> = query(&conn, &sql::count_stash_batch("batch-1"));
    assert_eq!(seen[0].n, 1);
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(inbox.len(), 2);
    assert_eq!(inbox[0].stashed_from.as_deref(), Some("test-device"));
}

#[test]
fn finds_tokens_by_client_id() {
    use shelf_core::model::Token;

    let conn = db();
    conn.execute(
        "INSERT INTO tokens (id, label, access_client_id, kind, created_at) \
         VALUES ('t1', 'test extension', 'client-abc.access', 'extension', ?1)",
        [T1],
    )
    .unwrap();
    let found: Vec<Token> = query(&conn, &sql::find_token("client-abc.access"));
    assert_eq!(found.len(), 1);
    assert!(found[0].is_live_extension());
    let missing: Vec<Token> = query(&conn, &sql::find_token("someone-else"));
    assert!(missing.is_empty());

    conn.execute("UPDATE tokens SET revoked_at = ?1 WHERE id = 't1'", [T2])
        .unwrap();
    let revoked: Vec<Token> = query(&conn, &sql::find_token("client-abc.access"));
    assert!(!revoked[0].is_live_extension());
}

fn ids(links: &[Link]) -> Vec<&str> {
    links.iter().map(|l| l.id.as_str()).collect()
}

#[test]
fn moving_links_appends_them_in_order() {
    let mut conn = db();
    run(&conn, &sql::insert_folder("f", "Reading", None, T1)).unwrap();
    run(&conn, &sql::insert_link(&link("old", Some("f"), T1))).unwrap();
    for id in ["a", "b", "c"] {
        run(&conn, &sql::insert_link(&link(id, None, T2))).unwrap();
    }
    let moves: Vec<Stmt> = ["a", "c"]
        .iter()
        .map(|id| sql::move_link(id, Some("f"), T2))
        .collect();
    run_batch(&mut conn, &moves).unwrap();

    let folder: Vec<Link> = query(&conn, &sql::list_links(Some("f"), None));
    assert_eq!(
        ids(&folder),
        ["c", "a", "old"],
        "newest first: a then c appended"
    );
    assert_eq!(folder[0].version, 2);
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(ids(&inbox), ["b"]);

    // Moving into the folder it's already in changes nothing.
    assert_eq!(run(&conn, &sql::move_link("a", Some("f"), T2)).unwrap(), 0);
    // And back to the Inbox.
    assert_eq!(run(&conn, &sql::move_link("a", None, T2)).unwrap(), 1);
}

#[test]
fn stash_tags_replace_and_load_by_key() {
    let mut conn = db();
    let key = stash_key(T1, Some("test-device"));
    run_batch(&mut conn, &sql::add_stash_tags(&key, &["later".into()])).unwrap();
    run_batch(&mut conn, &sql::add_stash_tags(&key, &["later".into()])).unwrap();
    run_batch(
        &mut conn,
        &sql::replace_stash_tags("other|x", &["misc".into()]),
    )
    .unwrap();

    let found: Vec<StashTag> = query(&conn, &sql::stash_tags_for(&[key.as_str()]));
    assert_eq!(found.len(), 1, "adding twice keeps one row");

    let tags = ["papers".to_owned(), "talks".to_owned()];
    run_batch(&mut conn, &sql::replace_stash_tags(&key, &tags)).unwrap();
    let mut found: Vec<StashTag> = query(&conn, &sql::stash_tags_for(&[key.as_str(), "other|x"]));
    found.sort_by(|a, b| a.tag.cmp(&b.tag));
    let names: Vec<&str> = found.iter().map(|t| t.tag.as_str()).collect();
    assert_eq!(names, ["misc", "papers", "talks"]);
    assert!(query::<StashTag>(&conn, &sql::stash_tags_for(&[])).is_empty());
}

#[test]
fn visits_show_on_links_and_in_stats() {
    let conn = db();
    run(&conn, &sql::insert_folder("f", "Reading", None, T1)).unwrap();
    for (id, at) in [("a", T1), ("b", T1), ("c", T2)] {
        run(&conn, &sql::insert_link(&link(id, None, at))).unwrap();
    }
    run(
        &conn,
        &sql::insert_link(&NewLink {
            stashed_from: Some(group::FROM_WEB),
            ..link("w", Some("f"), T2)
        }),
    )
    .unwrap();
    assert_eq!(run(&conn, &sql::record_visit("a", T2)).unwrap(), 1);
    assert_eq!(run(&conn, &sql::record_visit("a", T3)).unwrap(), 1);
    assert_eq!(run(&conn, &sql::record_visit("missing", T3)).unwrap(), 0);

    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    let a = inbox.iter().find(|l| l.id == "a").unwrap();
    assert_eq!(a.last_visited_at.as_deref(), Some(T3));
    assert!(
        inbox
            .iter()
            .find(|l| l.id == "b")
            .unwrap()
            .last_visited_at
            .is_none()
    );

    let stats: Vec<Stats> = query(&conn, &sql::stats(T2));
    let stats = &stats[0];
    assert_eq!(stats.links, 4);
    assert_eq!(stats.visited, 1);
    assert_eq!(stats.opens, 2);
    assert_eq!(stats.folders, 1);
    assert_eq!(stats.stashed_this_week, 2, "c and w are on or after T2");
    assert_eq!(stats.opened_this_week, 2);
    assert_eq!(stats.since.as_deref(), Some(T1));

    // The stash count agrees with the page's grouping.
    let mut all: Vec<Link> = inbox;
    all.extend(query::<Link>(&conn, &sql::list_links(Some("f"), None)));
    assert_eq!(stats.stashes, group_links(all).len() as i64);
}

fn parent_of(conn: &Connection, id: &str) -> Option<String> {
    conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn folders_nest_but_never_inside_themselves() {
    let conn = db();
    run(&conn, &sql::insert_folder("top", "Reading", None, T1)).unwrap();
    run(&conn, &sql::insert_folder("mid", "Papers", Some("top"), T1)).unwrap();
    run(&conn, &sql::insert_folder("leaf", "Maps", Some("mid"), T1)).unwrap();
    run(&conn, &sql::insert_folder("other", "Recipes", None, T1)).unwrap();
    assert_eq!(parent_of(&conn, "leaf").as_deref(), Some("mid"));

    // Into itself, its child, or its grandchild: refused, nothing changes.
    for target in ["top", "mid", "leaf"] {
        assert_eq!(
            run(&conn, &sql::set_folder_parent("top", Some(target), T2)).unwrap(),
            0
        );
    }
    assert_eq!(parent_of(&conn, "top"), None);

    // Sideways and back to the top level: fine.
    assert_eq!(
        run(&conn, &sql::set_folder_parent("mid", Some("other"), T2)).unwrap(),
        1
    );
    assert_eq!(parent_of(&conn, "mid").as_deref(), Some("other"));
    assert_eq!(
        parent_of(&conn, "leaf").as_deref(),
        Some("mid"),
        "children come along"
    );
    assert_eq!(
        run(&conn, &sql::set_folder_parent("mid", None, T2)).unwrap(),
        1
    );
    assert_eq!(parent_of(&conn, "mid"), None);

    let folders: Vec<FolderSummary> = query(&conn, &sql::list_active_folders());
    let leaf = folders.iter().find(|f| f.id == "leaf").unwrap();
    assert_eq!(leaf.parent_id.as_deref(), Some("mid"));
}

#[test]
fn finds_urls_already_on_the_shelf() {
    let conn = db();
    run(&conn, &sql::insert_folder("f", "Reading", None, T1)).unwrap();
    run(&conn, &sql::insert_link(&link("a", Some("f"), T1))).unwrap();
    run(
        &conn,
        &sql::insert_link(&NewLink {
            url: "https://example.org/gone",
            ..link("g", None, T1)
        }),
    )
    .unwrap();
    conn.execute("UPDATE links SET deleted_at = ?1 WHERE id = 'g'", [T2])
        .unwrap();

    let urls = [
        "https://example.org/paper",
        "https://example.org/gone",
        "https://example.org/new",
    ];
    let found: Vec<UrlRow> = query(&conn, &sql::already_shelved(&urls));
    let found: Vec<&str> = found.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(
        found,
        ["https://example.org/paper"],
        "trashed links don't count"
    );

    let hit: Vec<Link> = query(&conn, &sql::find_link_by_url("https://example.org/paper"));
    assert_eq!(hit[0].folder_id.as_deref(), Some("f"));
    assert!(query::<Link>(&conn, &sql::find_link_by_url("https://example.org/new")).is_empty());
}

#[test]
fn a_link_moves_into_another_stash_and_stays_put() {
    let mut conn = db();
    run(&conn, &sql::insert_folder("f", "Reading", None, T1)).unwrap();
    for (id, at) in [("a1", T1), ("a2", T1), ("b1", T2)] {
        run(&conn, &sql::insert_link(&link(id, Some("f"), at))).unwrap();
    }
    let target = stash_key(T1, Some("test-device"));
    run_batch(&mut conn, &[sql::move_link_to_stash("b1", &target, T3)]).unwrap();

    let links: Vec<Link> = query(&conn, &sql::list_links(Some("f"), None));
    let groups = group_links(links);
    assert_eq!(groups.len(), 1, "the stash it left is gone");
    let order: Vec<&str> = groups[0].links.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(order, ["a1", "a2", "b1"], "it joins at the end");
    let b1 = &groups[0].links[2];
    assert_eq!(b1.folder_id.as_deref(), Some("f"));
    assert_eq!(b1.stashed_at, T2, "it keeps its own date");
    assert_eq!(b1.version, 2);

    let stats: Vec<Stats> = query(&conn, &sql::stats(T1));
    assert_eq!(
        stats[0].stashes, 1,
        "the footer counts stashes the same way"
    );
}

fn visit_count(conn: &Connection, link_id: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM visits WHERE link_id = ?1",
        [link_id],
        |row| row.get(0),
    )
    .unwrap()
}

fn trash_ids(conn: &Connection) -> Vec<String> {
    query::<TrashedLink>(conn, &sql::list_trash(10))
        .into_iter()
        .map(|t| t.id)
        .collect()
}

#[test]
fn trash_hides_links_until_restored_or_purged() {
    let mut conn = db();
    for id in ["a", "b", "c"] {
        run(&conn, &sql::insert_link(&link(id, None, T1))).unwrap();
    }
    run(&conn, &sql::record_visit("b", T1)).unwrap();

    // One delete: a and b share its mark. Trashing again changes nothing.
    run_batch(
        &mut conn,
        &[sql::trash_link("a", T2), sql::trash_link("b", T2)],
    )
    .unwrap();
    assert_eq!(run(&conn, &sql::trash_link("a", T3)).unwrap(), 0);
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(ids(&inbox), ["c"]);
    let trash: Vec<TrashedLink> = query(&conn, &sql::list_trash(10));
    assert_eq!(trash.len(), 2);
    assert!(trash.iter().all(|t| t.deleted_at == T2));
    let stats: Vec<Stats> = query(&conn, &sql::stats(T1));
    assert_eq!((stats[0].links, stats[0].trashed), (1, 2));

    // Undo brings back exactly that delete, in place.
    run(&conn, &sql::trash_link("c", T3)).unwrap();
    assert_eq!(run(&conn, &sql::restore_trashed_at(T2, T3)).unwrap(), 2);
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(ids(&inbox), ["b", "a"]);

    // One link back by id.
    assert_eq!(run(&conn, &sql::restore_link("c", T3)).unwrap(), 1);
    assert_eq!(
        run(&conn, &sql::restore_link("c", T3)).unwrap(),
        0,
        "already back"
    );

    // Purging drops what was trashed before the cutoff, with its visits.
    run(&conn, &sql::trash_link("b", T1)).unwrap();
    run(&conn, &sql::trash_link("c", T3)).unwrap();
    run_batch(&mut conn, &sql::purge_trash(T2)).unwrap();
    assert_eq!(trash_ids(&conn), ["c"]);
    assert_eq!(visit_count(&conn, "b"), 0);

    // Emptying Trash deletes the rest for good; active links stay.
    run_batch(&mut conn, &sql::empty_trash()).unwrap();
    assert!(trash_ids(&conn).is_empty());
    let inbox: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(ids(&inbox), ["a"]);
}

const IMPORT_BASE: i64 = 1_797_465_600_000; // 2026-12-17T00:00:00.000Z

#[test]
fn a_onetab_import_becomes_sessions_and_can_be_undone() {
    let mut conn = db();
    run(&conn, &sql::insert_link(&link("old", None, T1))).unwrap();
    let export = "https://example.org/paper | Already on the shelf\n\
                  https://example.com/a | A\n\
                  \n\
                  https://example.com/b | B\n\
                  https://example.com/c | C\n";
    let parsed = onetab::parse(export);
    let urls: Vec<&str> = parsed
        .groups
        .iter()
        .flatten()
        .map(|e| e.url.as_str())
        .collect();
    let shelved: HashSet<String> = query::<UrlRow>(&conn, &sql::already_shelved(&urls))
        .into_iter()
        .map(|r| r.url)
        .collect();
    let after = query::<Count>(&conn, &sql::highest_position(None))[0].n;
    assert_eq!(after, 1);
    let mut n = 0;
    let plan = onetab::plan(&parsed, &shelved, IMPORT_BASE, after, || {
        n += 1;
        format!("imp{n}")
    });
    assert_eq!(plan.already, 1);
    let rows = serde_json::to_string(&plan.rows).unwrap();
    let tags = vec!["old-tabs".to_owned()];
    run_batch(
        &mut conn,
        &[
            sql::insert_import(&rows, None, T3),
            sql::tag_stashes(&plan.keys, &tags),
        ],
    )
    .unwrap();

    // Newest OneTab group first, then the second, then the shelf's own stash.
    let groups = group_links(query::<Link>(&conn, &sql::list_links(None, None)));
    let titles: Vec<Vec<&str>> = groups
        .iter()
        .map(|g| g.links.iter().map(|l| l.title.as_str()).collect())
        .collect();
    assert_eq!(
        titles,
        [vec!["A"], vec!["B", "C"], vec!["A synthetic paper"]]
    );
    assert_eq!(groups[0].stashed_from.as_deref(), Some(onetab::FROM_ONETAB));
    let keys: Vec<&str> = plan.keys.iter().map(String::as_str).collect();
    let tagged: Vec<StashTag> = query(&conn, &sql::stash_tags_for(&keys));
    assert_eq!(tagged.len(), 2);
    assert!(tagged.iter().all(|t| t.tag == "old-tabs"));

    // Pages: the two highest positions, then the rest below them.
    let first: Vec<Link> = query(&conn, &sql::list_links_page(None, Some(2), None));
    assert_eq!(ids(&first), ["imp3", "imp2"], "A (newest group) is highest");
    let lowest = first.last().unwrap().position;
    let rest: Vec<Link> = query(&conn, &sql::list_links_page(None, Some(2), Some(lowest)));
    assert_eq!(ids(&rest), ["imp1", "old"]);

    // Undo import trashes exactly the imported links, as one delete.
    let span = (plan.span.0.as_str(), plan.span.1.as_str());
    assert_eq!(query::<Count>(&conn, &sql::count_import(span))[0].n, 3);
    run(&conn, &sql::trash_import(span, T3)).unwrap();
    let left: Vec<Link> = query(&conn, &sql::list_links(None, None));
    assert_eq!(ids(&left), ["old"]);
    assert_eq!(run(&conn, &sql::restore_trashed_at(T3, T3)).unwrap(), 3);
}
