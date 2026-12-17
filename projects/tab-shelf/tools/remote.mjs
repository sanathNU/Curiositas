// Runs wrangler against the deployed database without its id living in the
// repo. wrangler.toml keeps a placeholder id, which local development runs
// on. This looks the real id up by name (`wrangler d1 info`, which needs
// `wrangler login`), writes it into wrangler.deploy.toml (git-ignored), and
// runs wrangler with that file:
//
//   node tools/remote.mjs deploy
//   node tools/remote.mjs d1 migrations apply tab-shelf --remote
//   node tools/remote.mjs d1 execute tab-shelf --remote --command "…"
//
// `npm run deploy`, `npm run migrate:remote` and `npm run remote -- …` call it.

import { execFileSync, spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const DATABASE = "tab-shelf";
const PLACEHOLDER = "00000000-0000-0000-0000-000000000000";
const GENERATED = "wrangler.deploy.toml";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const wrangler = join(root, "node_modules", ".bin", "wrangler");

const config = readFileSync(join(root, "wrangler.toml"), "utf8");
if (!config.includes(`database_id = "${PLACEHOLDER}"`)) {
  console.error(`wrangler.toml should keep the placeholder database_id ("${PLACEHOLDER}"); the real one is looked up.`);
  process.exit(1);
}

let id;
try {
  // Run outside the project, so wrangler finds the database by name rather
  // than by the placeholder in wrangler.toml.
  const info = execFileSync(wrangler, ["d1", "info", DATABASE, "--json"], {
    cwd: tmpdir(),
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
  });
  id = JSON.parse(info).uuid;
} catch {
  // Reported below.
}
if (typeof id !== "string" || !/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id)) {
  console.error(
    `Couldn't look up the "${DATABASE}" database. Run \`npx wrangler login\`, and create it with \`npx wrangler d1 create ${DATABASE}\` if it doesn't exist yet.`,
  );
  process.exit(1);
}

const header = "# Written by tools/remote.mjs on every run, with the real database id. Don't edit or commit it.\n";
writeFileSync(join(root, GENERATED), header + config.replace(PLACEHOLDER, id));
const run = spawnSync(wrangler, [...process.argv.slice(2), "--config", GENERATED], { cwd: root, stdio: "inherit" });
process.exit(run.status ?? 1);
