//! Route handlers. Each one validates with `shelf-core`, runs its statements,
//! and either renders a page or redirects back (post/redirect/get).

use crate::Principal;
use shelf_core::group::{self, FROM_WEB, LinkGroup, group_links, short_id};
use shelf_core::model::{Count, FolderSummary, Link, StashTag, Stats};
use shelf_core::sql::{self, NewLink, Stmt};
use shelf_core::tree::FolderTree;
use shelf_core::validate;
use worker::{D1Database, Request, Response, Result, RouteContext};

use crate::db;
use crate::pages;
use crate::util::{Clock, field, fields, iso_days_ago, new_id, now_iso};

type Ctx = RouteContext<Principal>;

/// How many Inbox links (the newest) the home page lists before saying
/// "and N more".
const INBOX_PREVIEW: u32 = 200;

/// The value of the "Inbox" choice in a stash's Move menu. Folder ids are
/// upper-case ULIDs, so it can't collide with one.
pub const INBOX_CHOICE: &str = "inbox";

/// The start of a Move choice that names a session (a stash) instead of a
/// folder: `stash:<stash key>`. Neither folder ids nor "inbox" contain `:`.
pub const STASH_CHOICE: &str = "stash:";

/// The query parameter that marks a redirect from adding a link that was
/// already on the shelf.
const ALREADY_PARAM: &str = "already";

const STYLE: &str = include_str!("../assets/style.css");
const SCRIPT: &str = include_str!("../assets/app.js");

/// `GET /style.css`
pub fn style(_req: Request, _ctx: Ctx) -> Result<Response> {
    asset(STYLE, "text/css; charset=utf-8")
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

/// True when the page was reached by adding a link that was already there.
fn arrived_already_shelved(req: &Request) -> Result<bool> {
    Ok(req
        .url()?
        .query_pairs()
        .any(|(key, _)| key == ALREADY_PARAM))
}

/// `GET /`: Inbox and the folder grid.
pub async fn home(req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    let shelf = load_shelf(&db).await?;
    let (groups, shown) = load_groups(&db, None, Some(INBOX_PREVIEW)).await?;
    let view = pages::View {
        clock: Clock::for_request(&req),
        already_shelved: arrived_already_shelved(&req)?,
    };
    pages::html(pages::home(&shelf, &groups, shown, &view))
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
    let shelf = load_shelf(&db).await?;
    let (groups, _) = load_groups(&db, Some(id), None).await?;
    let view = pages::View {
        clock: Clock::for_request(&req),
        already_shelved: arrived_already_shelved(&req)?,
    };
    pages::html(pages::folder(&shelf, &folder, &groups, &view))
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

/// A folder's (or the Inbox's) links grouped by stash, with the stashes'
/// tags, and how many links that is.
async fn load_groups(
    db: &D1Database,
    folder_id: Option<&str>,
    limit: Option<u32>,
) -> Result<(Vec<LinkGroup>, usize)> {
    let links: Vec<Link> = db::all(db, &sql::list_links(folder_id, limit)).await?;
    let shown = links.len();
    let mut groups = group_links(links);
    if !groups.is_empty() {
        let tags: Vec<StashTag> = db::all(db, &sql::stash_tags_for(&group::keys(&groups))).await?;
        group::attach_tags(&mut groups, tags);
    }
    Ok((groups, shown))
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

/// The page a form came from: a folder's page, or the home page for the
/// Inbox or anything that isn't a folder id.
fn back_path(from: &str) -> String {
    match validate::check_id(from.trim(), "from") {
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
