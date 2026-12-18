# Tab Shelf

A self-hosted place to park browser tabs, in the spirit of OneTab: shelve a window's tabs in one click, find them later as sessions, file them into folders, tag them, and clear them out once they've served their purpose.

The shelf is a Cloudflare Worker written in Rust (compiled to WebAssembly) with a D1 database, behind Cloudflare Access. A browser extension, for Chromium browsers and Firefox, does the shelving.

## What it does

- **Shelve** a window's tabs, or just the selected ones, into the Inbox or a folder, leaving them open or closing them. Tabs already on the shelf are skipped.
- **Sessions:** each shelving becomes one card with a short, pronounceable name (`#mokari`), its time and its device. Links move between sessions and folders by menu or by drag and drop.
- **Folders** nest like bookmarks and carry tags; whole sessions carry tags too.
- **Trash** with Undo; it empties itself after 30 days.
- **Import from OneTab:** paste OneTab's export, and each of its groups becomes a session.
- **Opens are counted** through the links' `ping` attribute, and a pie at the bottom shows where the links are.
- **Nothing is fetched from the sites on the shelf.** No page content is stored, and links get a lettered tile instead of a favicon, so no other server learns what is on it.

## How it is put together

| Part | Where |
|---|---|
| Core: SQL, validation, grouping, the OneTab parser; tested natively against SQLite with the real migrations | `crates/shelf-core` |
| The Worker: the Access check, server-rendered pages, the JSON API, and one small script for drag and drop | `crates/shelf-worker` |
| Schema | `migrations/` |
| The browser extension (TypeScript, Manifest V3) and its Firefox build | `extension/` |

Setting it up, deploying it, and connecting the extension: [DEPLOY.md](DEPLOY.md).

## Toward a generic tool

Today it is a one-owner setup: one Cloudflare account, one Access application, one `OWNER_EMAIL`, and extension tokens registered by hand in SQL. Making it something anyone could install would take, roughly:

- **A settings page for tokens.** Create, label and revoke extension (and later AI) tokens on the shelf instead of in SQL and the Cloudflare dashboard.
- **A setup command.** Create the D1 database, apply the migrations, set up the Access application and policy, and ask for the three secrets in one guided run.
- **A published extension.** Listed on the Chrome Web Store and addons.mozilla.org, so nobody has to load it unpacked, and signed so Firefox keeps it.
- **More than one person per shelf.** An owner on every row and per-user Access rules, or one deployment per person, kept as the simpler default.
- **Other hosts.** The core crate does no I/O, so another server with SQLite could reuse it, leaving Cloudflare-specific code in the Worker crate.

On the way there: search, archive, export, keyboard navigation, scoped access for AI assistants with review and undo, and a share target for phones.
