// Builds extension/firefox/: the same extension with the manifest Firefox
// wants. Firefox runs background code as an event page (background.scripts)
// rather than a service worker, and needs a fixed add-on id so that settings
// survive reloading it. Run after tsc; `npm run build:ext` does both.

import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const GECKO_ID = "{81e4aaba-226d-4f76-b821-11d15a564557}";
const COPIED = ["dist", "icons", "popup.html", "options.html", "styles.css"];

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "firefox");

const manifest = JSON.parse(readFileSync(join(root, "manifest.json"), "utf8"));
manifest.background = { scripts: [manifest.background.service_worker], type: "module" };
manifest.browser_specific_settings = { gecko: { id: GECKO_ID, strict_min_version: "128.0" } };
// Firefox accepts a match pattern with a port but then matches nothing with
// it (bug 1362809), and a pattern without one covers every port. So the
// local shelf's `http://localhost:8787/*` can't be granted narrowly there:
// the Firefox build drops it and talks only to an https shelf.
manifest.host_permissions = manifest.host_permissions.filter((p) => !/:\d+\//.test(p));
if (manifest.host_permissions.length === 0) delete manifest.host_permissions;

rmSync(out, { recursive: true, force: true });
mkdirSync(out);
for (const item of COPIED) cpSync(join(root, item), join(out, item), { recursive: true });
writeFileSync(join(out, "manifest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`Firefox build in ${out}`);
