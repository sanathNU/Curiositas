//! Route handlers. Each one validates with `shelf-core`, runs its statements,
//! and either renders a page or redirects back (post/redirect/get).

use std::collections::HashSet;

use crate::Principal;
use shelf_core::group::{self, FROM_WEB, LinkGroup, group_links, short_id};
use shelf_core::model::{Count, FolderSummary, Link, StashTag, Stats, TrashedLink, UrlRow};
use shelf_core::onetab;
use shelf_core::sql::{self, NewLink, Stmt};
use shelf_core::time::is_iso_millis;
use shelf_core::tree::FolderTree;
use shelf_core::validate;
use worker::{D1Database, Request, Response, Result, RouteContext};

use crate::db;
use crate::pages;
use crate::util::{Clock, field, fields, iso_days_ago, new_id, new_ids, now_iso, now_millis};

type Ctx = RouteContext<Principal>;

/// How many links (the newest) the Inbox or a folder lists per page before
/// offering older ones.
const PAGE_SIZE: u32 = 200;

/// The query parameter of an older page: the lowest position shown before.
const BEFORE_PARAM: &str = "before";

/// The Import form's choice of a new folder for what it brings in.
pub const NEW_FOLDER_CHOICE: &str = "new";

/// URLs per "already on the shelf?" query during an import.
const SHELVED_CHUNK: usize = 2_000;

/// The query parameters of the redirect after an import: how many links and
/// sessions it made, what it left out, and its span for Undo import.
const IMPORTED_PARAM: &str = "imported";
const SESSIONS_PARAM: &str = "sessions";
const ON_SHELF_PARAM: &str = "on_shelf";
const REPEATS_PARAM: &str = "repeats";
const NOT_LINKS_PARAM: &str = "not_links";
const SPAN_FROM_PARAM: &str = "span_from";
const SPAN_TO_PARAM: &str = "span_to";

/// The value of the "Inbox" choice in a stash's Move menu. Folder ids are
/// upper-case ULIDs, so it can't collide with one.
pub const INBOX_CHOICE: &str = "inbox";

/// The start of a Move choice that names a session (a stash) instead of a
/// folder: `stash:<stash key>`. Neither folder ids nor "inbox" contain `:`.
pub const STASH_CHOICE: &str = "stash:";

/// The `from` value of a form on the Trash page.
pub const TRASH_CHOICE: &str = "trash";

/// The query parameter that marks a redirect from adding a link that was
/// already on the shelf.
const ALREADY_PARAM: &str = "already";

/// The query parameters of the redirect after a delete: the delete's mark
/// (its `deleted_at`, which Undo sends back) and how many links it took.
const TRASHED_PARAM: &str = "trashed";
const COUNT_PARAM: &str = "n";

/// How many links the Trash page lists, the most recently deleted first.
const TRASH_PAGE: u32 = 500;

const STYLE: &str = include_str!("../assets/style.css");
const SCRIPT: &str = include_str!("../assets/app.js");
const FAVICON: &str = include_str!("../assets/favicon.svg");

/// `GET /style.css`
pub fn style(_req: Request, _ctx: Ctx) -> Result<Response> {
    asset(STYLE, "text/css; charset=utf-8")
}

/// `GET /favicon.svg`: the shelf's icon, also drawn in the top bar.
pub fn favicon(_req: Request, _ctx: Ctx) -> Result<Response> {
    asset(FAVICON, "image/svg+xml")
}

/// `GET /app.js`: drag and drop. Every page works without it.
pub fn script(_req: Request, _ctx: Ctx) -> Result<Response> {
    asset(SCRIPT, "text/javascript; charset=utf-8")
}

fn asset(body: &str, content_type: &str) -> Result<Response> {
    let mut response = Response::ok(body)?;
    response.headers_mut().set("Content-Type", content_type)?;
    Ok(response)
}

/// The request's clock, the page of links it asks for, and the one-off
/// notice its query carries: a link that was already on the shelf, a delete
/// to offer Undo for, or an import's result.
fn view_for(req: &Request) -> Result<pages::View> {
    let (mut already_shelved, mut mark, mut count, mut before) = (false, None, 0, None);
    let mut imported: Option<pages::Imported> = None;
    let mut span = (String::new(), String::new());
    for (key, value) in req.url()?.query_pairs() {
        let number = || value.parse::<usize>().unwrap_or(0);
        match key.as_ref() {
            ALREADY_PARAM => already_shelved = true,
            TRASHED_PARAM if is_iso_millis(&value) => mark = Some(value.to_string()),
            COUNT_PARAM => count = number(),
            BEFORE_PARAM => before = value.parse::<f64>().ok().filter(|p| p.is_finite()),
            IMPORTED_PARAM => imported.get_or_insert_with(Default::default).links = number(),
            SESSIONS_PARAM => imported.get_or_insert_with(Default::default).sessions = number(),
            ON_SHELF_PARAM => imported.get_or_insert_with(Default::default).on_shelf = number(),
            REPEATS_PARAM => imported.get_or_insert_with(Default::default).repeats = number(),
            NOT_LINKS_PARAM => imported.get_or_insert_with(Default::default).not_links = number(),
            SPAN_FROM_PARAM if is_iso_millis(&value) => span.0 = value.to_string(),
            SPAN_TO_PARAM if is_iso_millis(&value) => span.1 = value.to_string(),
            _ => {}
        }
    }
    if let Some(imported) = imported.as_mut()
        && !span.0.is_empty()
        && !span.1.is_empty()
    {
        imported.span = Some(span);
    }
    Ok(pages::View {
        clock: Clock::for_request(req),
        already_shelved,
        trashed: mark.map(|at| pages::Trashed { at, count }),
        imported,
        before,
    })
}

/// `GET /`: Inbox and the folder grid.
pub async fn home(req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    let view = view_for(&req)?;
    let shelf = load_shelf(&db).await?;
    let (groups, older) = load_groups(&db, None, view.before).await?;
    pages::html(pages::home(&shelf, &groups, older, &view))
}

/// `GET /import`: paste OneTab's export.
pub async fn import_page(req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    let shelf = load_shelf(&db).await?;
    pages::html(pages::import(&shelf, &view_for(&req)?))
}

/// `POST /import`: OneTab's export text, where to put it (`into`: a new
/// folder named `new_folder`, the Inbox, or a folder id), and tags for every
/// session it makes. Links already on the shelf are left out. Goes to where
/// the links went, with a notice that offers Undo import.
pub async fn import_onetab(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let parsed = onetab::parse(&field(&form, "text"));
    let total = parsed.link_count();
    if total == 0 {
        return pages::error_page(
            400,
            "No links found. Paste the text from OneTab's Export URLs box.",
        );
    }
    if total > onetab::MAX_IMPORT_LINKS {
        let message = format!(
            "That's {total} links; import at most {} at a time by pasting part of the export, \
             a few groups at a time.",
            onetab::MAX_IMPORT_LINKS
        );
        return pages::error_page(400, &message);
    }
    let tags = match validate::parse_tags(&field(&form, "tags")) {
        Ok(tags) => tags,
        Err(err) => return pages::error_page(400, &err.to_string()),
    };
    let db = ctx.env.d1(db::BINDING)?;
    let into = field(&form, "into");
    let (folder_id, new_folder) = match into.trim() {
        INBOX_CHOICE => (None, None),
        NEW_FOLDER_CHOICE | "" => match validate::clean_folder_name(&field(&form, "new_folder")) {
            Ok(name) => (Some(new_id()?), Some(name)),
            Err(err) => return pages::error_page(400, &err.to_string()),
        },
        id if find_folder(&db, id).await?.is_some() => (Some(id.to_owned()), None),
        _ => return pages::error_page(400, "That folder doesn't exist."),
    };

    let urls: Vec<&str> = parsed
        .groups
        .iter()
        .flatten()
        .map(|e| e.url.as_str())
        .collect();
    let mut shelved = HashSet::new();
    for chunk in urls.chunks(SHELVED_CHUNK) {
        let rows: Vec<UrlRow> = db::all(&db, &sql::already_shelved(chunk)).await?;
        shelved.extend(rows.into_iter().map(|r| r.url));
    }
    let after = if new_folder.is_some() {
        0
    } else {
        db::first::<Count>(&db, &sql::highest_position(folder_id.as_deref()))
            .await?
            .map_or(0, |c| c.n)
    };
    let mut ids = new_ids(total - shelved.len().min(total))?.into_iter();
    let plan = onetab::plan(&parsed, &shelved, now_millis(), after, || {
        ids.next().unwrap_or_default()
    });

    let mut stmts: Vec<Stmt> = Vec::new();
    if !plan.rows.is_empty() {
        let now = now_iso();
        if let (Some(id), Some(name)) = (&folder_id, &new_folder) {
            stmts.push(sql::insert_folder(id, name, None, &now));
        }
        stmts.extend(sql::insert_import_all(
            &plan.rows,
            folder_id.as_deref(),
            &now,
        ));
        if !tags.is_empty() {
            stmts.push(sql::tag_stashes(&plan.keys, &tags));
        }
        db::batch(&db, &stmts).await?;
    }
    // Nothing new: no empty folder was made, so go home.
    let back = if plan.rows.is_empty() {
        "/".to_owned()
    } else {
        back_path(folder_id.as_deref().unwrap_or_default())
    };
    let query = format!(
        "{IMPORTED_PARAM}={}&{SESSIONS_PARAM}={}&{ON_SHELF_PARAM}={}&{REPEATS_PARAM}={}\
         &{NOT_LINKS_PARAM}={}&{SPAN_FROM_PARAM}={}&{SPAN_TO_PARAM}={}",
        plan.rows.len(),
        plan.keys.len(),
        plan.already,
        parsed.repeats,
        parsed.not_links,
        plan.span.0,
        plan.span.1,
    );
    see_other(&req, &format!("{back}?{query}"))
}

/// `POST /import/undo`: move what is left of one import (its span) to Trash,
/// as one delete; the page it goes back to offers Undo, as after any delete.
pub async fn undo_import(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let (first, last) = (field(&form, SPAN_FROM_PARAM), field(&form, SPAN_TO_PARAM));
    if !is_iso_millis(&first) || !is_iso_millis(&last) {
        return pages::error_page(400, "That import can't be found.");
    }
    let span = (first.as_str(), last.as_str());
    let db = ctx.env.d1(db::BINDING)?;
    let count = db::first::<Count>(&db, &sql::count_import(span))
        .await?
        .map_or(0, |c| c.n);
    let now = now_iso();
    db::run(&db, &sql::trash_import(span, &now)).await?;
    let back = back_path(&field(&form, "from"));
    see_other(
        &req,
        &format!("{back}?{TRASHED_PARAM}={now}&{COUNT_PARAM}={count}"),
    )
}

/// `GET /trash`: links deleted in the last [`sql::TRASH_KEEP_DAYS`] days.
/// Older ones are deleted for good first.
pub async fn trash(req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    db::batch(&db, &sql::purge_trash(&iso_days_ago(sql::TRASH_KEEP_DAYS))).await?;
    let shelf = load_shelf(&db).await?;
    let links: Vec<TrashedLink> = db::all(&db, &sql::list_trash(TRASH_PAGE)).await?;
    pages::html(pages::trash(&shelf, &links, &view_for(&req)?))
}

/// `GET /f/:id`: one folder's links.
pub async fn folder(req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    let Some(id) = ctx.param("id") else {
        return pages::error_page(404, "No such folder.");
    };
    let Some(folder) = find_folder(&db, id).await? else {
        return pages::error_page(404, "No such folder.");
    };
    let view = view_for(&req)?;
    let shelf = load_shelf(&db).await?;
    let (groups, older) = load_groups(&db, Some(id), view.before).await?;
    pages::html(pages::folder(&shelf, &folder, &groups, older, &view))
}

/// What every page shows around its content: the folders, the Inbox count
/// and the footer's numbers.
async fn load_shelf(db: &D1Database) -> Result<pages::Shelf> {
    let folders: Vec<FolderSummary> = db::all(db, &sql::list_active_folders()).await?;
    let inbox_total = db::first::<Count>(db, &sql::count_links(None))
        .await?
        .map_or(0, |c| c.n);
    let stats: Option<Stats> = db::first(db, &sql::stats(&iso_days_ago(7))).await?;
    Ok(pages::Shelf {
        folders,
        inbox_total,
        stats,
    })
}

/// One page of a folder's (or the Inbox's) links grouped by stash, with the
/// stashes' tags, and where the next, older page starts (`None`: there is
/// none). `before` is where this page starts.
async fn load_groups(
    db: &D1Database,
    folder_id: Option<&str>,
    before: Option<f64>,
) -> Result<(Vec<LinkGroup>, Option<f64>)> {
    // One more than a page shows, to know whether an older page exists.
    let page = usize::try_from(PAGE_SIZE).unwrap_or(usize::MAX);
    let mut links: Vec<Link> = db::all(
        db,
        &sql::list_links_page(folder_id, Some(PAGE_SIZE + 1), before),
    )
    .await?;
    let older = (links.len() > page).then(|| {
        links.truncate(page);
        links.last().map(|l| l.position)
    });
    let older = older.flatten();
    let mut groups = group_links(links);
    if !groups.is_empty() {
        let tags: Vec<StashTag> = db::all(db, &sql::stash_tags_for(&group::keys(&groups))).await?;
        group::attach_tags(&mut groups, tags);
    }
    Ok((groups, older))
}

/// `POST /folders`: name, optional tags, and the folder to make it in
/// (`parent`, empty for the top level). Goes back to where it was made.
pub async fn create_folder(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let parsed = validate::clean_folder_name(&field(&form, "name"))
        .and_then(|name| Ok((name, validate::parse_tags(&field(&form, "tags"))?)));
    let (name, tags) = match parsed {
        Ok(ok) => ok,
        Err(err) => return pages::error_page(400, &err.to_string()),
    };
    let db = ctx.env.d1(db::BINDING)?;
    let parent_field = field(&form, "parent");
    let parent = Some(parent_field.trim()).filter(|p| !p.is_empty());
    if let Some(parent) = parent
        && find_folder(&db, parent).await?.is_none()
    {
        return pages::error_page(400, "That folder doesn't exist.");
    }
    let id = new_id()?;
    let now = now_iso();
    let mut stmts = vec![sql::insert_folder(&id, &name, parent, &now)];
    stmts.extend(sql::add_folder_tags(&id, &tags));
    db::batch(&db, &stmts).await?;
    see_other(&req, &back_path(parent.unwrap_or_default()))
}

/// `POST /f/:id/move`: put a folder inside another (`parent`), or at the
/// top level (empty `parent`). Refuses to put a folder inside itself.
pub async fn move_folder(mut req: Request, ctx: Ctx) -> Result<Response> {
    let Some(id) = ctx.param("id").cloned() else {
        return pages::error_page(404, "No such folder.");
    };
    let form = req.form_data().await?;
    let parent_field = field(&form, "parent");
    let parent = Some(parent_field.trim()).filter(|p| !p.is_empty());

    let db = ctx.env.d1(db::BINDING)?;
    let folders: Vec<FolderSummary> = db::all(&db, &sql::list_active_folders()).await?;
    let tree = FolderTree::new(&folders);
    if tree.get(&id).is_none() {
        return pages::error_page(404, "No such folder.");
    }
    if let Some(parent) = parent {
        if tree.get(parent).is_none() {
            return pages::error_page(400, "That folder doesn't exist.");
        }
        if tree.contains(&id, parent) {
            return pages::error_page(400, "A folder can't go inside itself.");
        }
    }
    db::run(&db, &sql::set_folder_parent(&id, parent, &now_iso())).await?;
    let from = field(&form, "from");
    let back = if from.trim().is_empty() {
        format!("/f/{id}")
    } else {
        back_path(&from)
    };
    see_other(&req, &back)
}

/// `POST /links`: add one link by hand, to a folder or the Inbox.
pub async fn add_link(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let url = match validate::normalize_url(&field(&form, "url")) {
        Ok(url) => url,
        Err(err) => return pages::error_page(400, &err.to_string()),
    };
    let title = validate::clean_title(&field(&form, "title"), &url);
    let folder_field = field(&form, "folder_id");
    let folder_id = Some(folder_field.trim()).filter(|f| !f.is_empty());

    let db = ctx.env.d1(db::BINDING)?;
    if let Some(id) = folder_id
        && find_folder(&db, id).await?.is_none()
    {
        return pages::error_page(400, "That folder doesn't exist.");
    }
    // Already on the shelf: go to it instead of adding it twice.
    if let Some(existing) = db::first::<Link>(&db, &sql::find_link_by_url(&url)).await? {
        let page = back_path(existing.folder_id.as_deref().unwrap_or_default());
        let key = group::link_stash_key(&existing);
        let location = format!("{page}?{ALREADY_PARAM}=1#s-{}", short_id(&key));
        return see_other(&req, &location);
    }
    let (id, now) = (new_id()?, now_iso());
    let link = NewLink {
        id: &id,
        folder_id,
        url: &url,
        title: &title,
        stashed_at: &now,
        stashed_from: Some(FROM_WEB),
    };
    db::run(&db, &sql::insert_link(&link)).await?;
    see_other(&req, &back_path(folder_id.unwrap_or_default()))
}

/// `POST /links/move`: move the ticked links of a stash to a folder, the
/// Inbox, a new folder, or another session (`stash:<key>`, which leaves them
/// in their folder), then go back to the page they came from.
pub async fn move_links(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let back = back_path(&field(&form, "from"));
    let ids = match validate::parse_link_ids(&fields(&form, "link")) {
        Ok(ids) => ids,
        Err(_) => return pages::error_page(400, "Tick at least one link to move."),
    };
    let db = ctx.env.d1(db::BINDING)?;
    let now = now_iso();
    let mut stmts: Vec<Stmt> = Vec::with_capacity(ids.len() + 1);

    let new_folder = field(&form, "new_folder");
    let chosen = field(&form, "folder_id");
    if new_folder.trim().is_empty()
        && let Some(raw_key) = chosen.trim().strip_prefix(STASH_CHOICE)
    {
        let Some(key) = group::parse_stash_key(raw_key) else {
            return pages::error_page(400, "That session can't be found.");
        };
        stmts.extend(ids.iter().map(|id| sql::move_link_to_stash(id, key, &now)));
        db::batch(&db, &stmts).await?;
        return see_other(&req, &format!("{back}#s-{}", short_id(key)));
    }
    let target: Option<String> = if !new_folder.trim().is_empty() {
        let name = match validate::clean_folder_name(&new_folder) {
            Ok(name) => name,
            Err(err) => return pages::error_page(400, &err.to_string()),
        };
        let id = new_id()?;
        stmts.push(sql::insert_folder(&id, &name, None, &now));
        Some(id)
    } else {
        match chosen.trim() {
            "" => return pages::error_page(400, "Pick a folder, or name a new one."),
            INBOX_CHOICE => None,
            id if find_folder(&db, id).await?.is_some() => Some(id.to_owned()),
            _ => return pages::error_page(400, "That folder doesn't exist."),
        }
    };
    stmts.extend(
        ids.iter()
            .map(|id| sql::move_link(id, target.as_deref(), &now)),
    );
    db::batch(&db, &stmts).await?;
    see_other(&req, &back)
}

/// `POST /links/delete`: move the ticked links to Trash, and delete for good
/// whatever has been there longer than [`sql::TRASH_KEEP_DAYS`]. The page it
/// goes back to offers Undo.
pub async fn delete_links(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let ids = match validate::parse_link_ids(&fields(&form, "link")) {
        Ok(ids) => ids,
        Err(_) => return pages::error_page(400, "Tick at least one link to delete."),
    };
    let db = ctx.env.d1(db::BINDING)?;
    let now = now_iso();
    let mut stmts: Vec<Stmt> = ids.iter().map(|id| sql::trash_link(id, &now)).collect();
    stmts.extend(sql::purge_trash(&iso_days_ago(sql::TRASH_KEEP_DAYS)));
    db::batch(&db, &stmts).await?;
    let back = back_path(&field(&form, "from"));
    let count = ids.len();
    see_other(
        &req,
        &format!("{back}?{TRASHED_PARAM}={now}&{COUNT_PARAM}={count}"),
    )
}

/// `POST /trash/restore`: bring links back from Trash to where they were:
/// everything one delete took (`at`, sent by Undo), or the given links.
pub async fn restore_links(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let now = now_iso();
    let mark = field(&form, "at");
    let stmts: Vec<Stmt> = if is_iso_millis(mark.trim()) {
        vec![sql::restore_trashed_at(mark.trim(), &now)]
    } else {
        match validate::parse_link_ids(&fields(&form, "link")) {
            Ok(ids) => ids.iter().map(|id| sql::restore_link(id, &now)).collect(),
            Err(_) => return pages::error_page(400, "Pick a link to restore."),
        }
    };
    let db = ctx.env.d1(db::BINDING)?;
    db::batch(&db, &stmts).await?;
    see_other(&req, &back_path(&field(&form, "from")))
}

/// `POST /trash/empty`: delete everything in Trash for good.
pub async fn empty_trash(req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    db::batch(&db, &sql::empty_trash()).await?;
    see_other(&req, &format!("/{TRASH_CHOICE}"))
}

/// `POST /stashes/tags`: replace one stash's tags.
pub async fn set_stash_tags(mut req: Request, ctx: Ctx) -> Result<Response> {
    let form = req.form_data().await?;
    let raw_key = field(&form, "key");
    let Some(key) = group::parse_stash_key(&raw_key) else {
        return pages::error_page(400, "That stash can't be found.");
    };
    let tags = match validate::parse_tags(&field(&form, "tags")) {
        Ok(tags) => tags,
        Err(err) => return pages::error_page(400, &err.to_string()),
    };
    let db = ctx.env.d1(db::BINDING)?;
    db::batch(&db, &sql::replace_stash_tags(key, &tags)).await?;
    let back = back_path(&field(&form, "from"));
    see_other(&req, &format!("{back}#s-{}", group::short_id(key)))
}

/// `POST /v/:id`: a link was opened from the shelf. Sent by the browser
/// through the link's `ping` attribute, so the page needs no script.
pub async fn visit(_req: Request, ctx: Ctx) -> Result<Response> {
    let Some(id) = ctx
        .param("id")
        .and_then(|id| validate::check_id(id, "link").ok())
    else {
        return Ok(Response::empty()?.with_status(400));
    };
    let db = ctx.env.d1(db::BINDING)?;
    db::run(&db, &sql::record_visit(&id, &now_iso())).await?;
    Ok(Response::empty()?.with_status(204))
}

/// `POST /f/:id/tags`: replace a folder's tags.
pub async fn set_tags(mut req: Request, ctx: Ctx) -> Result<Response> {
    let Some(id) = ctx.param("id").cloned() else {
        return pages::error_page(404, "No such folder.");
    };
    let form = req.form_data().await?;
    let tags = match validate::parse_tags(&field(&form, "tags")) {
        Ok(tags) => tags,
        Err(err) => return pages::error_page(400, &err.to_string()),
    };
    let db = ctx.env.d1(db::BINDING)?;
    if find_folder(&db, &id).await?.is_none() {
        return pages::error_page(404, "No such folder.");
    }
    db::batch(&db, &sql::replace_folder_tags(&id, &tags, &now_iso())).await?;
    see_other(&req, &format!("/f/{id}"))
}

async fn find_folder(db: &D1Database, id: &str) -> Result<Option<FolderSummary>> {
    db::first(db, &sql::get_folder(id)).await
}

/// The page a form came from: Trash, a folder's page, or the home page for
/// the Inbox or anything that isn't a folder id.
fn back_path(from: &str) -> String {
    let from = from.trim();
    if from == TRASH_CHOICE {
        return format!("/{TRASH_CHOICE}");
    }
    match validate::check_id(from, "from") {
        Ok(id) => format!("/f/{id}"),
        Err(_) => "/".to_owned(),
    }
}

/// A 303 back to one of our own paths. Built by hand: `Response::redirect`
/// returns immutable headers, and the security headers still need adding.
fn see_other(req: &Request, path: &str) -> Result<Response> {
    let location = req.url()?.join(path)?;
    let mut response = Response::empty()?.with_status(303);
    response.headers_mut().set("Location", location.as_str())?;
    Ok(response)
}
