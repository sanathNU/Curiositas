//! Tab Shelf Worker: checks every request with Cloudflare Access, then serves
//! the web pages and the extension's JSON API from D1. The decisions live in
//! `shelf-core`; this crate is I/O.

mod api;
mod auth;
mod db;
mod pages;
mod routes;
mod util;

use shelf_core::access::Caller;
use shelf_core::model::Token;
use shelf_core::sql;
use worker::{Context, Env, Method, Request, Response, Result, Router, console_warn, event};

/// Sent on every response. One script, `/app.js`, from the shelf itself and
/// never inline (drag and drop; every page also works without it).
/// `connect-src 'self'` lets links' `ping` attribute report an open, and the
/// script post its moves.
const SECURITY_HEADERS: [(&str, &str); 5] = [
    (
        "Content-Security-Policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
         connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
    ),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "same-origin"),
    ("Cache-Control", "no-store"),
    ("X-Frame-Options", "DENY"),
];

/// Who a request acts as, once Access and the token registry agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Principal {
    /// The owner in a browser: pages and API.
    Owner,
    /// A registered extension token: API only.
    Extension { token_id: String },
}

impl Principal {
    /// The token behind the request, if any; `None` for the owner.
    pub fn token_id(&self) -> Option<&str> {
        match self {
            Principal::Owner => None,
            Principal::Extension { token_id } => Some(token_id),
        }
    }
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let response = match handle(req, env).await {
        Ok(response) => response,
        Err(err) => {
            console_warn!("unhandled error: {err}");
            pages::error_page(500, "Something went wrong on the shelf's side.")?
        }
    };
    with_security_headers(response)
}

async fn handle(req: Request, env: Env) -> Result<Response> {
    let is_api = req.path().starts_with("/api/");
    let caller = match auth::authenticate(&req, &env).await {
        Ok(caller) => caller,
        Err(denied) => {
            console_warn!("access denied: {denied}");
            return forbidden(is_api, "Forbidden.");
        }
    };
    let Some(principal) = principal(&caller, is_api, &env).await? else {
        return forbidden(is_api, "This token can't be used here.");
    };
    if let Some(refusal) = cross_site_refusal(&req, is_api)? {
        return Ok(refusal);
    }
    Router::with_data(principal)
        .get("/style.css", routes::style)
        .get("/app.js", routes::script)
        .get("/favicon.svg", routes::favicon)
        .get("/favicon.ico", |_, _| {
            Ok(Response::empty()?.with_status(204))
        })
        .get_async("/", routes::home)
        .get_async("/f/:id", routes::folder)
        .post_async("/folders", routes::create_folder)
        .post_async("/links", routes::add_link)
        .post_async("/links/move", routes::move_links)
        .post_async("/links/delete", routes::delete_links)
        .get_async("/trash", routes::trash)
        .post_async("/trash/restore", routes::restore_links)
        .post_async("/trash/empty", routes::empty_trash)
        .get_async("/import", routes::import_page)
        .post_async("/import", routes::import_onetab)
        .post_async("/import/undo", routes::undo_import)
        .post_async("/stashes/tags", routes::set_stash_tags)
        .post_async("/v/:id", routes::visit)
        .post_async("/f/:id/tags", routes::set_tags)
        .post_async("/f/:id/move", routes::move_folder)
        .get_async("/api/folders", api::folders)
        .post_async("/api/stash", api::stash)
        .run(req, env)
        .await
}

/// Maps an Access caller to what it may act as. Service tokens must be
/// registered, live extension tokens, and only reach the API.
async fn principal(caller: &Caller, is_api: bool, env: &Env) -> Result<Option<Principal>> {
    let Caller::Service { client_id } = caller else {
        return Ok(Some(Principal::Owner));
    };
    if !is_api {
        return Ok(None);
    }
    let db = env.d1(db::BINDING)?;
    let token: Option<Token> = db::first(&db, &sql::find_token(client_id)).await?;
    Ok(token
        .filter(Token::is_live_extension)
        .map(|t| Principal::Extension { token_id: t.id }))
}

/// Refuses posts that could come from another site.
///
/// Pages: the post must come from the shelf's own pages. API: the body must
/// be JSON, which a cross-site form can't send, and which a cross-site
/// `fetch` can only send after a CORS preflight that the shelf never allows.
fn cross_site_refusal(req: &Request, is_api: bool) -> Result<Option<Response>> {
    if req.method() != Method::Post {
        return Ok(None);
    }
    if is_api {
        let content_type = req.headers().get("Content-Type")?.unwrap_or_default();
        let is_json = content_type
            .split(';')
            .next()
            .is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"));
        return (!is_json)
            .then(|| api::error(415, "send application/json"))
            .transpose();
    }
    if !auth::same_origin(req)? {
        return Ok(Some(pages::error_page(
            403,
            "Cross-site form posts are refused.",
        )?));
    }
    Ok(None)
}

fn forbidden(is_api: bool, message: &str) -> Result<Response> {
    if is_api {
        api::error(403, message)
    } else {
        pages::error_page(403, message)
    }
}

fn with_security_headers(mut response: Response) -> Result<Response> {
    let headers = response.headers_mut();
    for (name, value) in SECURITY_HEADERS {
        headers.set(name, value)?;
    }
    Ok(response)
}
