# Running and deploying Tab Shelf

Needs Rust with the `wasm32-unknown-unknown` target, `worker-build` 0.8.6 (`cargo install worker-build --version 0.8.6 --locked`), and Node for `wrangler` (`npm install` in this folder).

## Local

```bash
cp .dev.vars.example .dev.vars   # lets localhost in without Access
npm run migrate:local            # creates the local D1 under .wrangler/ (rerun after pulling a new migration)
npm run dev                      # http://localhost:8787
```

`DEV_SKIP_ACCESS` only works for requests addressed to localhost. Anything else gets a 403, because no Access settings exist locally.

Tests: `cargo test -p shelf-core` (native, including the real migration run in SQLite). Lints: `cargo clippy -p shelf-core --all-targets -- -D warnings` and `cargo clippy -p shelf-worker --target wasm32-unknown-unknown -- -D warnings`.

## First deploy

Run every command from this folder; the `npm run` scripts exist only here.

`wrangler.toml` keeps a placeholder database id, which local development runs on, so no account's id is ever committed. `npm run deploy`, `npm run migrate:remote` and `npm run remote -- <wrangler arguments>` look the real id up by name (`wrangler d1 info tab-shelf`), write it into the git-ignored `wrangler.deploy.toml`, and run wrangler with that file (`tools/remote.mjs`).

1. **Log in:** `npx wrangler login` (opens the browser).
2. **Create the database:** `npx wrangler d1 create tab-shelf`. If wrangler offers to add it to the config, decline, and leave the placeholder id in `wrangler.toml` as it is.
3. **Create the tables:** `npm run migrate:remote`. To start from the local shelf instead of an empty one, load an export of it while the remote database is still empty. The export carries the tables, the rows and the record of applied migrations:

   ```bash
   npx wrangler d1 export tab-shelf --local --output ~/tab-shelf-export.sql
   npm run remote -- d1 execute tab-shelf --remote --file ~/tab-shelf-export.sql
   ```

   Delete the file once the deployed shelf shows the links; it holds every stashed link.
4. **Deploy:** `npm run deploy`. It prints `https://tab-shelf.<your-subdomain>.workers.dev`. Until steps 5 and 6 are done, the Worker answers every request with 403; it fails closed without its Access settings.
5. **Turn on Access** in the Cloudflare dashboard: *Workers & Pages → tab-shelf → Settings → Domains & Routes*, then *Enable Cloudflare Access* next to `workers.dev`.
   - **First time only:** Access needs a Zero Trust organization, and the dashboard offers *Set up Zero Trust*. Pick a team name, which becomes `<team>.cloudflareaccess.com` and shows on the login page, so keep it neutral. The Free plan covers this; it may still ask for a payment method.
   - **Scope: All traffic.** *Previews only* leaves the `workers.dev` address outside Access, and preview URLs are off, so nothing would be protected.
   - **Policy: only you.** Remove any *Email domain* rule the dialog suggests: for a public mail provider it admits every account there. *Cloudflare account* admits the members of your Cloudflare account. For an exact address, edit the application under Zero Trust → *Access → Applications* → *Policies* and include it with the *Emails* selector.
   - **Session duration:** 24 hours.
   - Note the application's **AUD tag** (on its overview in Zero Trust) and the **team domain**, `https://<team>.cloudflareaccess.com`, which the login page's address shows. It is not the JWKS URL, which ends in `/cdn-cgi/access/certs`.
6. **Give the Worker its three secrets** (kept out of the repo). Piping each value avoids paste mistakes; wrangler reads it from stdin and drops trailing whitespace:

   ```bash
   printf '%s' 'https://<team>.cloudflareaccess.com' | npx wrangler secret put ACCESS_TEAM_DOMAIN
   printf '%s' '<the AUD tag>' | npx wrangler secret put ACCESS_AUD
   printf '%s' '<the email you log in with>' | npx wrangler secret put OWNER_EMAIL
   ```

   `OWNER_EMAIL` must match, letter case aside, the email that Access reports for your login at `https://tab-shelf.<your-subdomain>.workers.dev/cdn-cgi/access/get-identity`.
7. **Open the URL.** Access asks you to log in, then the shelf loads.

### When it answers 403

`npx wrangler tail` prints the reason for each refused request (`access denied: …`). A new secret takes effect at once, without a redeploy.

| Message | Cause |
|---|---|
| `Access settings missing; refusing everything` | One of the three secrets isn't set. |
| `no Cf-Access-Jwt-Assertion header` | Access isn't in front of the Worker: it's off, or its scope is *Previews only*. |
| `could not fetch Access keys: certs endpoint returned 404` | `ACCESS_TEAM_DOMAIN` isn't a team domain; often it's the whole JWKS URL. |
| `access token signed with an unknown key` | `ACCESS_TEAM_DOMAIN` names another team. |
| `access token rejected: wrong issuer` | `ACCESS_TEAM_DOMAIN` is some other address, such as the shelf's own. |
| `access token rejected: wrong audience` | `ACCESS_AUD` isn't the application's AUD tag. |
| `access token rejected: not the owner` | The login email differs from `OWNER_EMAIL`; compare it with `get-identity`. |

## Later deploys

`npm run deploy`. For a new migration file: `npm run migrate:remote` first.

## Importing from OneTab

In OneTab, choose *Export / Import URLs* and copy all the text in the export box. On the shelf, open **Import** in the sidebar, paste it, choose where the links go (by default a new folder named OneTab), and press *Import*. Each OneTab group becomes a session marked "from onetab"; links already on the shelf, repeats, and lines that aren't web links are left out and counted. OneTab's export has no dates, so the sessions are dated at the import, newest group first.

One import takes at most 2,000 links, which keeps the request inside a free Worker's CPU limit. Paste a bigger export a few groups at a time. The notice after an import has *Undo import*, which moves that import's links to Trash.

## Browser extension (Chrome and other Chromium browsers, Firefox)

### Try it locally

1. Build it: `npm run build:ext` (or `npm run test:ext` to build and run its tests). This writes `extension/dist/` and the Firefox copy in `extension/firefox/`.
2. In Chrome or another Chromium-based browser, open its extensions page (`chrome://extensions`, `edge://extensions`, …), turn on **Developer mode**, click **Load unpacked**, and choose the `extension/` folder. Pin the Tab Shelf icon.
3. With `npm run dev` running, click the icon. The default shelf address is `http://localhost:8787`, which needs no token.
4. After changing the extension's code, run `npm run build:ext` again and click the reload arrow on its card. The popup and Options pages pick up changes on their own; the background worker, the manifest and the icons need the reload.

Ways to shelve:
- **Picker:** click the icon (or press Alt+Shift+S). Untick what you don't want, pick a folder, optionally type tags for the whole stash. **Shelve** (Enter) keeps the tabs open; **Shelve & close** (Shift+Enter) closes them. Keys: `j`/`k` move, `x` toggle, `a` all, `f` folder, `t` tags.
- **Selected tabs:** shift- or cmd-click tabs in the tab strip, then right-click the Tab Shelf icon → *Shelve selected tabs to Inbox* or *Shelve and close selected tabs*. A green check on the icon means done; a red `!` means it failed, and the tooltip says why.

Tabs whose page is already on the shelf (in any folder) are skipped, not stored twice; *Shelve & close* still closes them. The service worker does the shelving, so it finishes even if the popup closes. Tabs close only when asked and only after the shelf confirms. Closing every tab in a window opens the shelf in that window first, so the window stays.

`extension/test/preview.html` shows the popup with fake tabs in an ordinary browser tab, for UI work: `python3 -m http.server 8790 -d extension`, then open `http://localhost:8790/test/preview.html`.

### Point it at the deployed shelf

1. **Create a service token:** Cloudflare Zero Trust → *Access* → *Service credentials* → *Service Tokens* → *Create*. Copy the Client ID and Client Secret; the secret is shown once.
2. **Let it through Access:** in Zero Trust → *Access → Applications*, open the tab-shelf application and add a policy with action *Service Auth* that includes that service token.
3. **Register it with the shelf** as an extension token (the token-management page comes later):

   ```bash
   npm run remote -- d1 execute tab-shelf --remote --command \
     "INSERT INTO tokens (id, label, access_client_id, kind, created_at) \
      VALUES ('ext-chrome', 'chrome', '<client-id>', 'extension', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))"
   ```

4. **Configure the extension:** right-click its icon → *Options*. Enter the `https://tab-shelf.<your-subdomain>.workers.dev` address (replace the whole field, `http://` included), the Client ID and the Client Secret, then *Save*. The browser asks for permission to reach that address; allow it. *Test connection* should report the number of folders.

Give each browser its own service token and `tokens` row (`ext-firefox`, `ext-edge`, …, each added to the *Service Auth* policy), so one can be cut off without the others. The device label defaults to the browser's name.

To revoke an extension: delete its service token in Cloudflare, or run `UPDATE tokens SET revoked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = 'ext-chrome'` the same way.

### Firefox

`npm run build:ext` also writes `extension/firefox/`: the same code with the manifest Firefox wants. Background code runs there as an event page instead of a service worker, and a fixed add-on id keeps the settings between reloads.

1. Open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on…**, and choose `extension/firefox/manifest.json`.
2. Set it up as above, with its own service token.
3. After a rebuild, click **Reload** on its entry there.

Firefox drops a temporary add-on when it quits. To keep it installed, have Mozilla sign it (free, as an unlisted add-on on addons.mozilla.org), or use Firefox Developer Edition with `xpinstall.signatures.required` set to false.

**In Firefox, Tab Shelf only talks to an https shelf, such as the deployed one.** Firefox accepts a host permission that names a port, like `http://localhost:8787/*`, but then matches nothing with it ([bug 1362809](https://bugzilla.mozilla.org/show_bug.cgi?id=1362809)), so the shelf's requests fail as cross-origin. A pattern without a port would cover every port on localhost, which would let the extension reach any local service. So the Firefox build gets no localhost permission at all, and its Options page turns `http://` addresses away. Try changes against a local shelf in a Chromium browser, which holds `http://localhost:8787/*` and nothing else on localhost.
