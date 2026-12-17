//! HTML pages, built with `maud`, which escapes every interpolated value.
//! Link `href`s are safe to interpolate because `validate::normalize_url`
//! only lets `http` and `https` URLs into the database.
//!
//! Layout, in the manner of a macOS app: a translucent top bar, a sidebar
//! with the Inbox and the folder tree, and beside it the links, one compact
//! card per stash (count, name, tags, when, from where) with one line per
//! tab, then folder tiles, and a pie of where the links are at the bottom.
//!
//! Everything works without script: a stash's Organize panel is a
//! `<details>` element whose per-link checkboxes show only while it is open
//! (CSS), and opens are reported by the links' `ping` attribute. `/app.js`
//! adds drag and drop on top, using the `data-drop-folder`, `data-drop-stash`,
//! `data-drop-trash`, `data-folder`, `data-link` and `data-links` attributes
//! set here, and asks before a form with `data-confirm` deletes for good.

use maud::{DOCTYPE, Html, html};
use shelf_core::group::{FROM_WEB, LinkGroup};
use shelf_core::model::{FolderSummary, Stats, TrashedLink};
use shelf_core::onetab::MAX_IMPORT_LINKS;
use shelf_core::shares::{self, Slice, SliceOf};
use shelf_core::sql::TRASH_KEEP_DAYS;
use shelf_core::tree::{FolderNode, FolderTree};
use shelf_core::validate::display_domain;
use worker::{Response, Result};

use crate::routes::{INBOX_CHOICE, NEW_FOLDER_CHOICE, STASH_CHOICE, TRASH_CHOICE};
use crate::util::{Clock, pretty_date};

/// What every page shows around its content.
pub struct Shelf {
    pub folders: Vec<FolderSummary>,
    pub inbox_total: i64,
    /// `None` only if the stats query returned no row.
    pub stats: Option<Stats>,
}

/// Per-request details a page needs.
pub struct View {
    pub clock: Clock,
    /// The page was reached by adding a link that was already on the shelf.
    pub already_shelved: bool,
    /// The page was reached by a delete, which it offers to undo.
    pub trashed: Option<Trashed>,
    /// The page was reached by an import, which it reports.
    pub imported: Option<Imported>,
    /// This page lists links below this position: an older page.
    pub before: Option<f64>,
}

/// What an import did. `span` is what Undo import needs.
#[derive(Default)]
pub struct Imported {
    pub links: usize,
    pub sessions: usize,
    pub on_shelf: usize,
    pub repeats: usize,
    pub not_links: usize,
    pub span: Option<(String, String)>,
}

/// A delete just made: its mark (the links' `deleted_at`) and its size.
pub struct Trashed {
    pub at: String,
    pub count: usize,
}

/// Which sidebar entry is the current page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Current<'a> {
    Inbox,
    Folder(&'a str),
    Trash,
    Import,
}

/// Number of colour classes (`tile-0` … `tile-7`) for link tiles.
const TILE_COLOURS: usize = 8;
/// Deepest indent the sidebar draws; deeper folders line up with it.
const MAX_INDENT: usize = 4;
/// The drop target that moves a dragged folder to the top level.
const DROP_TOP: &str = "top";
/// How many sessions above and below a card its Move menu offers. Dragging
/// reaches any session on the page.
const NEARBY_SESSIONS: usize = 5;

/// Wraps markup in a 200 HTML response.
pub fn html(markup: Html) -> Result<Response> {
    Response::from_html(markup.into_string())
}

/// A small page with a status code and one sentence. No sidebar: it may be
/// shown before the database is reachable.
pub fn error_page(status: u16, message: &str) -> Result<Response> {
    let markup = document(
        "Tab Shelf",
        html! {
            main.error {
                p.status { (status) }
                p.message { (message) }
                a.button.secondary href="/" { "Back to the shelf" }
            }
        },
    );
    Ok(Response::from_html(markup.into_string())?.with_status(status))
}

/// The home page: Inbox first, then the top-level folders. `older` is where
/// the next page of Inbox links starts, if there is one.
pub fn home(shelf: &Shelf, inbox: &[LinkGroup], older: Option<f64>, view: &View) -> Html {
    let tree = FolderTree::new(&shelf.folders);
    app(
        "Tab Shelf",
        shelf,
        &tree,
        Current::Inbox,
        html! {
            header.page-head {
                h1 { "Inbox" }
                p.lead { "Stashed, not filed yet · " (count_label(shelf.inbox_total)) }
            }
            (notice(view, ""))
            (add_link_form(None))
            (stash_list(inbox, &view.clock, &tree, None))
            (pager("/", older, view))
            section.group data-drop-folder=(DROP_TOP) {
                h2 { "Folders" }
                (folder_grid(&tree, None))
            }
        },
    )
}

/// One folder: the folders inside it, its links (a page at a time; `older`
/// is where the next page starts), and its settings.
pub fn folder(
    shelf: &Shelf,
    folder: &FolderSummary,
    links: &[LinkGroup],
    older: Option<f64>,
    view: &View,
) -> Html {
    let tree = FolderTree::new(&shelf.folders);
    let total = tree.get(&folder.id).map_or(folder.link_count, |n| n.total);
    app(
        &folder.name,
        shelf,
        &tree,
        Current::Folder(&folder.id),
        html! {
            nav.crumbs {
                a href="/" data-drop-folder=(DROP_TOP) { "Shelf" }
                @for up in tree.ancestors(&folder.id) {
                    span.sep { "›" }
                    a href={ "/f/" (up.folder.id) } data-drop-folder=(up.folder.id) {
                        (up.folder.name)
                    }
                }
                span.sep { "›" }
                span { (folder.name) }
            }
            header.page-head {
                h1 { (folder.name) }
                p.lead {
                    (count_label(folder.link_count))
                    @if total != folder.link_count {
                        " · " (total) " with the folders inside"
                    }
                }
                (badges(&folder.tags))
            }
            (notice(view, &folder.id))
            (add_link_form(Some(&folder.id)))
            (stash_list(links, &view.clock, &tree, Some(&folder.id)))
            (pager(&format!("/f/{}", folder.id), older, view))
            section.group {
                h2 { "Folders inside" }
                (folder_grid(&tree, Some(&folder.id)))
            }
            (folder_settings(folder, &tree))
        },
    )
}

/// Links to the newest and the next older page of a long list, when there
/// are such pages.
fn pager(path: &str, older: Option<f64>, view: &View) -> Html {
    html! {
        @if older.is_some() || view.before.is_some() {
            nav.pager {
                @if view.before.is_some() {
                    a.button.secondary href=(path) { "Newest links" }
                }
                @if let Some(before) = older {
                    a.button.secondary href={ (path) "?before=" (before) } { "Older links" }
                }
            }
        }
    }
}

/// Import from OneTab: paste its export, pick where the links go.
pub fn import(shelf: &Shelf, view: &View) -> Html {
    let tree = FolderTree::new(&shelf.folders);
    app(
        "Import from OneTab",
        shelf,
        &tree,
        Current::Import,
        html! {
            header.page-head {
                h1 { "Import from OneTab" }
                p.lead {
                    "Each OneTab group becomes a session. Links already on the shelf are left out."
                }
            }
            (notice(view, ""))
            ol.steps {
                li { "In OneTab, choose " strong { "Export / Import URLs" } "." }
                li { "Copy all the text in the export box." }
                li { "Paste it here, pick where the links go, and press Import." }
            }
            form.import-form method="post" action="/import" {
                textarea name="text" required rows="12" spellcheck="false" autocomplete="off"
                    aria-label="OneTab export"
                    placeholder="https://example.org/article | An article\nhttps://example.com/talk | A talk\n\nhttps://example.net/notes | Notes" {}
                div.field-row {
                    span.row-label { "Into" }
                    select name="into" aria-label="Where the links go" {
                        option value=(NEW_FOLDER_CHOICE) selected { "A new folder" }
                        option value=(INBOX_CHOICE) { "Inbox" }
                        @for node in tree.nodes() {
                            option value=(node.folder.id) { (node.path) }
                        }
                    }
                    input name="new_folder" type="text" value="OneTab" autocomplete="off"
                        aria-label="New folder name";
                }
                div.field-row {
                    span.row-label { "Tags" }
                    input name="tags" type="text" placeholder="Optional, for every session"
                        autocomplete="off" aria-label="Tags for the imported sessions";
                }
                button.primary type="submit" { "Import" }
            }
            p.footnote {
                "OneTab's export has no dates, so the sessions are dated now, newest group "
                "first, and say \"from onetab\". At most " (MAX_IMPORT_LINKS) " links per import; "
                "paste a bigger export a few groups at a time."
            }
        },
    )
}

/// Trash: deleted links, the most recently deleted first, each with where it
/// was and a Restore button. They go for good after [`TRASH_KEEP_DAYS`] days,
/// or when Trash is emptied.
pub fn trash(shelf: &Shelf, links: &[TrashedLink], view: &View) -> Html {
    let tree = FolderTree::new(&shelf.folders);
    let total = shelf.stats.as_ref().map_or(0, |s| s.trashed);
    app(
        "Trash",
        shelf,
        &tree,
        Current::Trash,
        html! {
            header.page-head {
                h1 { "Trash" }
                p.lead {
                    (count_label(total)) " · deleted links stay "
                    (TRASH_KEEP_DAYS) " days, then go for good"
                }
            }
            (notice(view, TRASH_CHOICE))
            @if links.is_empty() {
                p.empty { "Trash is empty." }
            } @else {
                ul.trash-list {
                    @for link in links {
                        @let domain = display_domain(&link.url);
                        li {
                            a.tab href=(link.url) title=(link.url) target="_blank"
                                rel="noopener noreferrer" {
                                span class={ "mini tile-" (tile_colour(&domain)) }
                                    aria-hidden="true" { (monogram(&domain)) }
                                span.tab-title { (link.title) }
                                span.tab-domain { (domain) }
                            }
                            span.trash-meta {
                                (place_name(&tree, link.folder_id.as_deref()))
                                " · deleted " (view.clock.age(&link.deleted_at))
                            }
                            form method="post" action="/trash/restore" {
                                input type="hidden" name="from" value=(TRASH_CHOICE);
                                input type="hidden" name="link" value=(link.id);
                                button.secondary.small type="submit" { "Restore" }
                            }
                        }
                    }
                }
                @if total > to_i64(links.len()) {
                    p.footnote { "And " (total - to_i64(links.len())) " more" }
                }
                form.trash-actions method="post" action="/trash/empty"
                    data-confirm={ "Delete " (count_label(total)) " for good? This can't be undone." } {
                    button.secondary.danger type="submit" { "Empty Trash" }
                }
            }
        },
    )
}

/// Where a link lives, as words: its folder's path, or the Inbox.
fn place_name(tree: &FolderTree<'_>, folder_id: Option<&str>) -> String {
    folder_id
        .and_then(|id| tree.get(id))
        .map_or_else(|| "Inbox".to_owned(), |node| node.path.clone())
}

/// The page shell: top bar, sidebar, content, and the shelf's footer.
fn app(
    title: &str,
    shelf: &Shelf,
    tree: &FolderTree<'_>,
    current: Current<'_>,
    content: Html,
) -> Html {
    document(
        title,
        html! {
            header.topbar {
                a.brand href="/" { img.logo src="/favicon.svg" alt="" width="24" height="24"; "Tab Shelf" }
            }
            div.shell {
                (sidebar(shelf, tree, current))
                main.content {
                    (content)
                    (stats_footer(shelf, tree))
                }
            }
        },
    )
}

fn document(title: &str, body: Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="referrer" content="same-origin";
                meta name="color-scheme" content="light dark";
                title { (title) }
                link rel="icon" href="/favicon.svg" type="image/svg+xml";
                link rel="stylesheet" href="/style.css";
                script src="/app.js" defer {}
            }
            body { (body) }
        }
    }
}

/// The Inbox and the folder tree. Every entry is a drop target; folders can
/// be dragged onto each other, or onto "Folders" for the top level.
fn sidebar(shelf: &Shelf, tree: &FolderTree<'_>, current: Current<'_>) -> Html {
    html! {
        aside.sidebar {
            nav {
                a.nav-item.active[current == Current::Inbox] href="/"
                    data-drop-folder=(INBOX_CHOICE) {
                    (tray_icon())
                    span.name { "Inbox" }
                    span.count { (shelf.inbox_total) }
                }
                p.nav-label data-drop-folder=(DROP_TOP) { "Folders" }
                @for node in tree.nodes() {
                    @let id = node.folder.id.as_str();
                    @let active = if current == Current::Folder(id) { " active" } else { "" };
                    a class={ "nav-item depth-" (node.depth.min(MAX_INDENT)) (active) }
                        href={ "/f/" (id) } data-drop-folder=(id) data-folder=(id) {
                        (folder_icon())
                        span.name { (node.folder.name) }
                        span.count { (node.total) }
                    }
                }
                @if tree.nodes().is_empty() {
                    p.nav-empty { "None yet" }
                }
                @let trashed = shelf.stats.as_ref().map_or(0, |s| s.trashed);
                a.nav-item.trash-item.active[current == Current::Trash]
                    href={ "/" (TRASH_CHOICE) } data-drop-trash="" title="Drop links here to delete them" {
                    (trash_icon())
                    span.name { "Trash" }
                    @if trashed > 0 { span.count { (trashed) } }
                }
                a.nav-item.import-item.active[current == Current::Import] href="/import" {
                    (import_icon())
                    span.name { "Import" }
                }
            }
        }
    }
}

/// The folders directly inside `parent` (`None`: the top level) as tiles,
/// then a tile for making a new one there.
fn folder_grid(tree: &FolderTree<'_>, parent: Option<&str>) -> Html {
    html! {
        ul.folder-grid {
            @for node in tree.children_of(parent) {
                li { (folder_card(node)) }
            }
            li { (new_folder_tile(parent)) }
        }
    }
}

fn folder_card(node: &FolderNode<'_>) -> Html {
    let folder = node.folder;
    html! {
        a.folder-card href={ "/f/" (folder.id) } data-drop-folder=(folder.id)
            data-folder=(folder.id) {
            (folder_icon())
            span.name { (folder.name) }
            (badges(&folder.tags))
            span.meta {
                (count_label(node.total))
                @if node.children > 0 {
                    " · " (plural(to_i64(node.children), "folder"))
                }
                @if let Some(at) = &folder.last_stashed_at {
                    " · " (pretty_date(at))
                }
            }
        }
    }
}

fn new_folder_tile(parent: Option<&str>) -> Html {
    html! {
        form.folder-card.new-tile method="post" action="/folders" {
            input type="hidden" name="parent" value=(parent.unwrap_or_default());
            span.plus aria-hidden="true" { "+" }
            input name="name" type="text" required placeholder="New folder" autocomplete="off"
                aria-label="New folder name";
            input name="tags" type="text" placeholder="Tags (optional)" autocomplete="off"
                aria-label="New folder tags";
            button.secondary.small type="submit" { "Create" }
        }
    }
}

/// A folder's tags, and which folder it sits in.
fn folder_settings(folder: &FolderSummary, tree: &FolderTree<'_>) -> Html {
    let parent = folder.parent_id.as_deref();
    html! {
        section.group {
            h2 { "Settings" }
            form.field-row method="post" action={ "/f/" (folder.id) "/tags" } {
                span.row-label { "Tags" }
                input name="tags" type="text" value=(folder.tags.join(" "))
                    placeholder="e.g. papers longform" autocomplete="off" aria-label="Tags";
                button.secondary type="submit" { "Save" }
            }
            form.field-row method="post" action={ "/f/" (folder.id) "/move" } {
                span.row-label { "Inside" }
                select name="parent" aria-label="Parent folder" {
                    option value="" selected[parent.is_none()] { "Top level" }
                    @for node in tree.nodes() {
                        @if !tree.contains(&folder.id, &node.folder.id) {
                            option value=(node.folder.id)
                                selected[parent == Some(node.folder.id.as_str())] {
                                (node.path)
                            }
                        }
                    }
                }
                button.secondary type="submit" { "Move" }
            }
            p.footnote {
                "Separate tags with spaces or commas; use a dash inside a tag: watch-later. "
                "Folders can also be dragged onto each other."
            }
        }
    }
}

fn badges(tags: &[String]) -> Html {
    html! {
        @if !tags.is_empty() {
            ul.badges { @for tag in tags { li { (tag) } } }
        }
    }
}

/// The one-off line at the top of a page. After a delete it offers Undo,
/// which goes back to `from` (a folder id, "" for the Inbox, or Trash).
fn notice(view: &View, from: &str) -> Html {
    html! {
        @if view.already_shelved {
            p.notice role="status" {
                "That link is already on the shelf, so it wasn't added again. "
                "Its stash is highlighted below."
            }
        }
        @if let Some(trashed) = &view.trashed {
            form.notice.undo method="post" action="/trash/restore" role="status" {
                span {
                    "Moved " (count_label(to_i64(trashed.count))) " to "
                    a href={ "/" (TRASH_CHOICE) } { "Trash" } "."
                }
                input type="hidden" name="at" value=(trashed.at);
                input type="hidden" name="from" value=(from);
                button.secondary.small type="submit" { "Undo" }
            }
        }
        @if let Some(imported) = &view.imported {
            form.notice.undo method="post" action="/import/undo" role="status" {
                span { (import_summary(imported)) }
                @if let Some((first, last)) = imported.span.as_ref().filter(|_| imported.links > 0) {
                    input type="hidden" name="span_from" value=(first);
                    input type="hidden" name="span_to" value=(last);
                    input type="hidden" name="from" value=(from);
                    button.secondary.small type="submit" { "Undo import" }
                }
            }
        }
    }
}

/// One or two sentences on what an import did.
fn import_summary(imported: &Imported) -> String {
    let mut text = if imported.links == 0 {
        "Nothing new to import.".to_owned()
    } else {
        format!(
            "Imported {} from OneTab in {}.",
            count_label(to_i64(imported.links)),
            plural(to_i64(imported.sessions), "session")
        )
    };
    let not_links = if imported.not_links == 1 {
        "line that isn't a web link"
    } else {
        "lines that aren't web links"
    };
    let left_out: Vec<String> = [
        (imported.on_shelf, "already on the shelf"),
        (imported.repeats, "repeated in the export"),
        (imported.not_links, not_links),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, why)| format!("{n} {why}"))
    .collect();
    if let Some((last, rest)) = left_out.split_last() {
        let list = if rest.is_empty() {
            last.clone()
        } else {
            format!("{} and {last}", rest.join(", "))
        };
        text.push_str(&format!(" Left out {list}."));
    }
    text
}

/// Links as they were stashed: one card (session) per stash, newest first.
/// The header gives the count, the session's short name, its tags, and when
/// and where it was stashed; dragging it moves the whole session, and a card
/// takes links (or a whole session) dropped on it. Organize moves the ticked
/// links or edits the session's tags. `current` is the folder being shown;
/// `None` for the Inbox.
fn stash_list(
    groups: &[LinkGroup],
    clock: &Clock,
    tree: &FolderTree<'_>,
    current: Option<&str>,
) -> Html {
    html! {
        @if groups.is_empty() {
            p.empty { "Nothing here yet." }
        } @else {
            @for (i, group) in groups.iter().enumerate() {
                @let move_form = format!("mv-{}", group.id);
                @let ids = group.links.iter().map(|l| l.id.as_str()).collect::<Vec<_>>().join(" ");
                section.stash id={ "s-" (group.id) } data-drop-stash=(group.key) {
                    header.stash-head draggable="true" data-links=(ids)
                        title="Drag onto a folder or another session to move the whole session" {
                        div.stash-title {
                            h3 { (count_label(to_i64(group.links.len()))) }
                            a.sid href={ "#s-" (group.id) } title="This session's name" {
                                "#" (group.id)
                            }
                            @for tag in &group.tags { span.tag { (tag) } }
                        }
                        p.stash-meta {
                            time datetime=(group.stashed_at) { (clock.stamp(&group.stashed_at)) }
                            span.dot aria-hidden="true" { "·" }
                            span { (clock.age(&group.stashed_at)) }
                            @if let Some(source) = source_label(group.stashed_from.as_deref()) {
                                span.dot aria-hidden="true" { "·" }
                                span { (source) }
                            }
                        }
                    }
                    (organize(groups, i, &move_form, clock, tree, current))
                    ul.tabs {
                        @for link in &group.links {
                            @let domain = display_domain(&link.url);
                            li data-link=(link.id) {
                                input.pick type="checkbox" name="link" value=(link.id)
                                    form=(move_form) checked aria-label={ "Include " (link.title) };
                                a.tab.seen[link.last_visited_at.is_some()] href=(link.url)
                                    title=(link.url) target="_blank" rel="noopener noreferrer"
                                    ping={ "/v/" (link.id) } {
                                    span class={ "mini tile-" (tile_colour(&domain)) }
                                        aria-hidden="true" { (monogram(&domain)) }
                                    span.tab-title { (link.title) }
                                    span.tab-domain { (domain) }
                                }
                                form.row-delete method="post" action="/links/delete" {
                                    input type="hidden" name="from" value=(current.unwrap_or_default());
                                    input type="hidden" name="link" value=(link.id);
                                    button.icon-button type="submit" title="Move to Trash"
                                        aria-label={ "Move " (link.title) " to Trash" } {
                                        (trash_icon())
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A session's Organize panel: move the ticked links (to a folder, or to a
/// session nearby), or set the session's tags. Two forms, so pressing Enter
/// in either field does what that row says.
fn organize(
    groups: &[LinkGroup],
    at: usize,
    move_form: &str,
    clock: &Clock,
    tree: &FolderTree<'_>,
    current: Option<&str>,
) -> Html {
    let group = &groups[at];
    let from = current.unwrap_or_default();
    let start = at.saturating_sub(NEARBY_SESSIONS);
    let end = (at + 1 + NEARBY_SESSIONS).min(groups.len());
    let nearby: Vec<&LinkGroup> = (start..end)
        .filter(|&i| i != at)
        .map(|i| &groups[i])
        .collect();
    let other_folders = tree
        .nodes()
        .iter()
        .any(|n| current != Some(n.folder.id.as_str()));
    html! {
        details.organize {
            summary { "Organize" }
            div.organize-body {
                form.org-row id=(move_form) method="post" action="/links/move" {
                    input type="hidden" name="from" value=(from);
                    span.org-label { "Move to" }
                    select name="folder_id" aria-label="Where to" {
                        option value="" { "Choose…" }
                        @if current.is_some() || other_folders {
                            optgroup label="Folders" {
                                @if current.is_some() { option value=(INBOX_CHOICE) { "Inbox" } }
                                @for node in tree.nodes() {
                                    @if current != Some(node.folder.id.as_str()) {
                                        option value=(node.folder.id) { (node.path) }
                                    }
                                }
                            }
                        }
                        @if !nearby.is_empty() {
                            optgroup label="Sessions nearby" {
                                @for other in &nearby {
                                    option value={ (STASH_CHOICE) (other.key) } {
                                        "#" (other.id) " · " (clock.stamp(&other.stashed_at))
                                        " · " (count_label(to_i64(other.links.len())))
                                    }
                                }
                            }
                        }
                    }
                    input type="text" name="new_folder" placeholder="or a new folder"
                        autocomplete="off" aria-label="New folder name";
                    button.secondary.small type="submit" { "Move" }
                }
                form.org-row method="post" action="/stashes/tags" {
                    input type="hidden" name="from" value=(from);
                    input type="hidden" name="key" value=(group.key);
                    span.org-label { "Tags" }
                    input type="text" name="tags" value=(group.tags.join(" "))
                        placeholder="papers later" autocomplete="off" aria-label="Stash tags";
                    button.secondary.small type="submit" { "Save" }
                }
                div.org-row {
                    span.org-label { "Delete" }
                    button.secondary.small.danger type="submit" form=(move_form)
                        formaction="/links/delete" { "Move ticked links to Trash" }
                }
                p.org-hint {
                    "Untick links to leave them here. Tags stay with the session, "
                    "wherever its links go. You can also drag links onto a folder, "
                    "another session, or Trash."
                }
            }
        }
    }
}

/// The bottom of every page: a pie of where the links are (the Inbox and
/// each top-level folder, counting the folders inside it), the same numbers
/// as a table, and a line of totals.
fn stats_footer(shelf: &Shelf, tree: &FolderTree<'_>) -> Html {
    let slices = shares::shares(shelf.inbox_total, tree);
    let whole: i64 = slices.iter().map(|s| s.links).sum();
    html! {
        footer.stats {
            h2 { "Where your links are" }
            @if slices.len() >= 2 {
                div.share {
                    svg.pie viewBox="0 0 200 200" role="img"
                        aria-label=(pie_label(&slices, whole)) {
                        @for slice in &slices {
                            path class=(slice_class(slice))
                                d=(shares::slice_path(slice.start, slice.end, 100.0, 100.0, 96.0)) {
                                title {
                                    (slice.label) ": " (count_label(slice.links)) ", "
                                    (percent(slice.links, whole))
                                }
                            }
                        }
                    }
                    table.share-table {
                        thead {
                            tr {
                                th scope="col" { "Where" }
                                th.num scope="col" { "Links" }
                                th.num scope="col" { "Share" }
                            }
                        }
                        tbody {
                            @for slice in &slices {
                                tr {
                                    td {
                                        span class={ "swatch " (slice_class(slice)) }
                                            aria-hidden="true" {}
                                        (slice_name(slice))
                                    }
                                    td.num { (slice.links) }
                                    td.num { (percent(slice.links, whole)) }
                                }
                            }
                        }
                    }
                }
            } @else if let Some(only) = slices.first() {
                p.share-one { "All " (count_label(only.links)) " are in " (only.label) "." }
            } @else {
                p.share-one { "No links yet." }
            }
            @if let Some(stats) = &shelf.stats { (totals_line(stats)) }
        }
    }
}

fn totals_line(stats: &Stats) -> Html {
    html! {
        p.footnote.totals {
            (count_label(stats.links))
            " · " (stats.visited) " opened (" (percent(stats.visited, stats.links)) ")"
            " · " (plural(stats.stashes, "stash"))
            " · " (stats.stashed_this_week) " stashed this week"
            @if let Some(since) = &stats.since { " · since " (pretty_date(since)) }
            @if stats.archived > 0 { " · " (stats.archived) " archived" }
        }
    }
}

/// The colour class of a slice: `slice-1` … `slice-6`, or `slice-other`.
fn slice_class(slice: &Slice) -> String {
    slice
        .slot
        .map_or_else(|| "slice-other".to_owned(), |slot| format!("slice-{slot}"))
}

/// A slice's name in the table, linked to its page where it has one.
fn slice_name(slice: &Slice) -> Html {
    html! {
        @match &slice.of {
            SliceOf::Inbox => a href="/" { (slice.label) },
            SliceOf::Folder(id) => a href={ "/f/" (id) } { (slice.label) },
            SliceOf::Other(_) => span { (slice.label) },
        }
    }
}

/// The pie's text alternative: every slice with its count and share.
fn pie_label(slices: &[Slice], whole: i64) -> String {
    let parts: Vec<String> = slices
        .iter()
        .map(|s| format!("{} {} ({})", s.label, s.links, percent(s.links, whole)))
        .collect();
    format!("Links by folder: {}", parts.join(", "))
}

/// `34%`, or `<1%` for a sliver that would round to nothing.
fn percent(part: i64, whole: i64) -> String {
    if whole <= 0 {
        return "0%".to_owned();
    }
    match (part * 100 + whole / 2) / whole {
        0 if part > 0 => "<1%".to_owned(),
        n => format!("{n}%"),
    }
}

/// Where a stash came from, as the card header says it.
fn source_label(stashed_from: Option<&str>) -> Option<String> {
    match stashed_from? {
        FROM_WEB => Some("added here".to_owned()),
        device => Some(format!("from {device}")),
    }
}

fn add_link_form(folder_id: Option<&str>) -> Html {
    html! {
        form.field-row.add-link method="post" action="/links" {
            input type="hidden" name="folder_id" value=(folder_id.unwrap_or_default());
            input name="url" type="url" required placeholder="Paste a link" autocomplete="off"
                aria-label="Link URL";
            input name="title" type="text" placeholder="Title (optional)" autocomplete="off"
                aria-label="Link title";
            button.primary type="submit" { "Add" }
        }
    }
}

/// A folder glyph, filled, like Finder's sidebar.
fn folder_icon() -> Html {
    html! {
        svg.icon.folder-glyph viewBox="0 0 24 24" aria-hidden="true" {
            path d="M3 7.2A2.7 2.7 0 0 1 5.7 4.5h3.5c.7 0 1.3.3 1.8.8l1.1 1.1c.3.3.7.5 1.1.5h5.1A2.7 2.7 0 0 1 21 9.6v7.7a2.7 2.7 0 0 1-2.7 2.7H5.7A2.7 2.7 0 0 1 3 17.3z" {}
        }
    }
}

/// An inbox tray glyph, outlined.
fn tray_icon() -> Html {
    html! {
        svg.icon.tray-glyph viewBox="0 0 24 24" aria-hidden="true" {
            path d="M4 13.5 6.3 6.7A2.2 2.2 0 0 1 8.4 5.2h7.2a2.2 2.2 0 0 1 2.1 1.5L20 13.5" {}
            path d="M4 13.5h4.6l1.5 2.4h3.8l1.5-2.4H20v3.8a2.2 2.2 0 0 1-2.2 2.2H6.2A2.2 2.2 0 0 1 4 17.3z" {}
        }
    }
}

/// A trash can glyph, outlined.
/// A tray with an arrow into it, outlined.
fn import_icon() -> Html {
    html! {
        svg.icon.line-glyph viewBox="0 0 24 24" aria-hidden="true" {
            path d="M12 4.5v9.5M8.3 10.3 12 14l3.7-3.7" {}
            path d="M4.5 14.5v2.8c0 1.2 1 2.2 2.2 2.2h10.6c1.2 0 2.2-1 2.2-2.2v-2.8" {}
        }
    }
}

fn trash_icon() -> Html {
    html! {
        svg.icon.trash-glyph viewBox="0 0 24 24" aria-hidden="true" {
            path d="M4.5 6.8h15M9.5 6.8V5.2c0-.7.5-1.2 1.2-1.2h2.6c.7 0 1.2.5 1.2 1.2v1.6" {}
            path d="M6.4 6.8l.9 11.6c.1 1 .9 1.6 1.8 1.6h5.8c.9 0 1.7-.6 1.8-1.6l.9-11.6M10.2 10.5v6M13.8 10.5v6" {}
        }
    }
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn count_label(n: i64) -> String {
    plural(n, "link")
}

/// `1 link`, `2 links`; `1 stash`, `2 stashes`.
fn plural(n: i64, noun: &str) -> String {
    let suffix = if noun.ends_with('s') || noun.ends_with("sh") {
        "es"
    } else {
        "s"
    };
    match n {
        1 => format!("1 {noun}"),
        n => format!("{n} {noun}{suffix}"),
    }
}

/// First letter of the domain, standing in for a favicon. Loading real
/// favicons would tell third-party servers what's on the shelf.
fn monogram(domain: &str) -> String {
    domain
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "·".to_owned(), |c| c.to_uppercase().collect())
}

/// A stable colour class for a domain, so one site always gets one colour.
fn tile_colour(domain: &str) -> usize {
    domain.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(usize::from(b))
    }) % TILE_COLOURS
}
