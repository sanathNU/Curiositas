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

1. **Log in:** `npx wrangler login` (opens the browser).
2. **Create the database:** `npx wrangler d1 create tab-shelf`. Put the printed `database_id` into `wrangler.toml`.
3. **Create the tables:** `npm run migrate:remote`. To start from the local shelf instead of an empty one, skip that command and copy the local database up while the remote one is still empty. The export carries the tables, the rows and the record of applied migrations:

   ```bash
   npx wrangler d1 export tab-shelf --local --output ~/tab-shelf-export.sql
   npx wrangler d1 execute tab-shelf --remote --file ~/tab-shelf-export.sql
   rm ~/tab-shelf-export.sql   # it holds every stashed link
   ```
4. **Deploy:** `npm run deploy`. It prints `https://tab-shelf.<your-subdomain>.workers.dev`. Until steps 5 and 6 are done, the Worker answers every request with 403; it fails closed without its Access settings.
5. **Turn on Access** in the Cloudflare dashboard: *Workers & Pages → tab-shelf → Settings → Domains & Routes*, then *Enable Cloudflare Access* next to `workers.dev`. Under *Manage Cloudflare Access*:
   - Policy: *Allow* your email only.
   - Login method: GitHub or Google with MFA, or one-time PIN.
   - Session duration: 24 hours.
   - Note the application's **AUD tag** (on the application's overview) and your **team domain** (`https://<team>.cloudflareaccess.com`, under Zero Trust settings).
6. **Give the Worker its three secrets** (kept out of the repo):

   ```bash
   npx wrangler secret put ACCESS_TEAM_DOMAIN   # https://<team>.cloudflareaccess.com
   npx wrangler secret put ACCESS_AUD           # the AUD tag
   npx wrangler secret put OWNER_EMAIL          # the email you log in with
   ```

7. **Open the URL.** Access asks you to log in, then the shelf loads.

If you get a 403 after logging in, `npx wrangler tail` shows the reason (`access denied: …`), for example a wrong audience or a different login email.

## Later deploys

`npm run deploy`. For a new migration file: `npm run migrate:remote` first.

## Chrome extension

### Try it locally

1. Build it: `npm run build:ext` (or `npm run test:ext` to build and run its tests).
2. In Chrome, open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked**, and choose the `extension/` folder. Pin the Tab Shelf icon.
3. With `npm run dev` running, click the icon. The default shelf address is `http://localhost:8787`, which needs no token.
4. After changing the extension's code, run `npm run build:ext` again and click the reload arrow on its card in `chrome://extensions`.

Ways to shelve:
- **Picker:** click the icon (or press Alt+Shift+S). Untick what you don't want, pick a folder, optionally type tags for the whole stash. **Shelve** (Enter) keeps the tabs open; **Shelve & close** (Shift+Enter) closes them. Keys: `j`/`k` move, `x` toggle, `a` all, `f` folder, `t` tags.
- **Selected tabs:** shift- or cmd-click tabs in the tab strip, then right-click the Tab Shelf icon → *Shelve selected tabs to Inbox* or *Shelve and close selected tabs*. A green check on the icon means done; a red `!` means it failed, and the tooltip says why.

Tabs whose page is already on the shelf (in any folder) are skipped, not stored twice; *Shelve & close* still closes them. The service worker does the shelving, so it finishes even if the popup closes. Tabs close only when asked and only after the shelf confirms. Closing every tab in a window opens the shelf in that window first, so the window stays.

`extension/test/preview.html` shows the popup with fake tabs in an ordinary browser tab, for UI work: `python3 -m http.server 8790 -d extension`, then open `http://localhost:8790/test/preview.html`.

### Point it at the deployed shelf

1. **Create a service token:** Cloudflare Zero Trust → *Access* → *Service credentials* → *Service Tokens* → *Create*. Copy the Client ID and Client Secret; the secret is shown once.
2. **Let it through Access:** in the tab-shelf Access application, add a policy with action *Service Auth* that includes that service token.
3. **Register it with the shelf** as an extension token (the token-management page comes later):

   ```bash
   npx wrangler d1 execute tab-shelf --remote --command \
     "INSERT INTO tokens (id, label, access_client_id, kind, created_at) \
      VALUES ('ext-chrome', 'chrome', '<client-id>', 'extension', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))"
   ```

4. **Configure the extension:** right-click its icon → *Options*. Enter the `https://tab-shelf.<your-subdomain>.workers.dev` address, the Client ID and the Client Secret, then *Save*. Chrome asks for permission to reach that address; allow it. *Test connection* should report the number of folders.

To revoke the extension: delete the service token in Cloudflare, or run `UPDATE tokens SET revoked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = 'ext-chrome'` the same way.
