//! The JSON API the browser extension uses: list folders, stash tabs.
//!
//! No CORS headers on purpose. The extension has host permission for the
//! shelf, which exempts it from CORS; ordinary web pages get neither the
//! responses nor a successful JSON post (their preflight finds no
//! `Access-Control-Allow-Origin`).

use serde::Serialize;
use serde_json::json;
use shelf_core::group::stash_key;
use shelf_core::model::{Count, FolderSummary, UrlRow};
use shelf_core::sql::{self, NewLink};
use shelf_core::stash::{self, Skipped, StashRequest};
use shelf_core::tree::FolderTree;
use worker::{D1Database, Request, Response, Result, RouteContext};

use crate::Principal;
use crate::db;
use crate::util::{new_id, now_iso};

type Ctx = RouteContext<Principal>;

/// Largest request body accepted, in bytes. 500 tabs fit easily.
const MAX_BODY_BYTES: usize = 1_000_000;

/// One folder as the extension's picker shows it.
#[derive(Serialize)]
struct FolderChoice<'a> {
    id: &'a str,
    name: &'a str,
    /// Names from the top level down: `Reading › Papers`.
    path: &'a str,
    link_count: i64,
}

/// The answer to a stash.
#[derive(Serialize)]
struct StashResult<'a> {
    stashed: usize,
    skipped: &'a [Skipped],
    /// URLs left out because they were already on the shelf. Their tabs may
    /// be closed: the shelf has them.
    already_shelved: &'a [String],
    /// True when this `batch_id` was already stored by an earlier request.
    duplicate: bool,
}

/// `GET /api/folders`: active folders, most recently used first, each with
/// its path.
pub async fn folders(_req: Request, ctx: Ctx) -> Result<Response> {
    let db = ctx.env.d1(db::BINDING)?;
    let folders: Vec<FolderSummary> = db::all(&db, &sql::list_active_folders()).await?;
    let tree = FolderTree::new(&folders);
    let choices: Vec<FolderChoice<'_>> = folders
        .iter()
        .map(|f| FolderChoice {
            id: &f.id,
            name: &f.name,
            path: tree.get(&f.id).map_or(f.name.as_str(), |n| n.path.as_str()),
            link_count: f.link_count,
        })
        .collect();
    Response::from_json(&json!({ "folders": choices }))
}

/// `POST /api/stash`: store a batch of tabs (see `shelf_core::stash`).
pub async fn stash(mut req: Request, ctx: Ctx) -> Result<Response> {
    let body = req.text().await?;
    if body.len() > MAX_BODY_BYTES {
        return error(413, "request body too large");
    }
    let request: StashRequest = match serde_json::from_str(&body) {
        Ok(request) => request,
        Err(err) => return error(400, &format!("bad JSON: {err}")),
    };
    let now = now_iso();
    let mut plan = match stash::plan(request, &now) {
        Ok(plan) => plan,
        Err(err) => return error(400, &err.to_string()),
    };

    let db = ctx.env.d1(db::BINDING)?;
    if let Some(folder) = &plan.folder_id
        && db::first::<FolderSummary>(&db, &sql::get_folder(folder))
            .await?
            .is_none()
    {
        return error(400, "that folder doesn't exist");
    }
    if already_stored(&db, &plan.batch_id).await? {
        return result(0, &plan.skipped, &[], true);
    }
    let urls: Vec<&str> = plan.links.iter().map(|l| l.url.as_str()).collect();
    let shelved: Vec<String> = db::all::<UrlRow>(&db, &sql::already_shelved(&urls))
        .await?
        .into_iter()
        .map(|row| row.url)
        .collect();
    let already = plan.drop_already_shelved(&shelved);

    let token_id = ctx.data.token_id();
    let ids = plan
        .links
        .iter()
        .map(|_| new_id())
        .collect::<Result<Vec<_>>>()?;
    let mut stmts = vec![sql::insert_stash_batch(&plan.batch_id, token_id, &now)];
    stmts.extend(plan.links.iter().zip(&ids).map(|(link, id)| {
        sql::insert_link(&NewLink {
            id,
            folder_id: plan.folder_id.as_deref(),
            url: &link.url,
            title: &link.title,
            stashed_at: &link.stashed_at,
            stashed_from: Some(&plan.device),
        })
    }));
    if !plan.tags.is_empty() {
        let mut keys: Vec<String> = plan
            .links
            .iter()
            .map(|link| stash_key(&link.stashed_at, Some(&plan.device)))
            .collect();
        keys.dedup();
        for key in keys {
            stmts.extend(sql::add_stash_tags(&key, &plan.tags));
        }
    }

    match db::batch(&db, &stmts).await {
        Ok(()) => result(plan.links.len(), &plan.skipped, &already, false),
        // Two copies of one request raced; the loser hit the batch id's key.
        Err(_) if already_stored(&db, &plan.batch_id).await? => result(0, &plan.skipped, &[], true),
        Err(err) => Err(err),
    }
}

async fn already_stored(db: &D1Database, batch_id: &str) -> Result<bool> {
    Ok(db::first::<Count>(db, &sql::count_stash_batch(batch_id))
        .await?
        .is_some_and(|c| c.n > 0))
}

fn result(
    stashed: usize,
    skipped: &[Skipped],
    already_shelved: &[String],
    duplicate: bool,
) -> Result<Response> {
    Response::from_json(&StashResult {
        stashed,
        skipped,
        already_shelved,
        duplicate,
    })
}

/// A JSON error body with a status code.
pub fn error(status: u16, message: &str) -> Result<Response> {
    Ok(Response::from_json(&json!({ "error": message }))?.with_status(status))
}
