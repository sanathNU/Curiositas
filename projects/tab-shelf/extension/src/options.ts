// Settings page: shelf address, Access service token, device label,
// never-stash list. Saving a non-local address asks Chrome for permission to
// reach that one origin.

import { listFolders, ShelfApiError } from "./api.js";
import { loadSettings, normalizeServerUrl, saveSettings, type Settings } from "./settings.js";

type Field = "serverUrl" | "clientId" | "clientSecret" | "device" | "neverStash";
const FIELDS: Field[] = ["serverUrl", "clientId", "clientSecret", "device", "neverStash"];

function input(id: Field): HTMLInputElement | HTMLTextAreaElement {
  const found = document.getElementById(id);
  if (!(found instanceof HTMLInputElement || found instanceof HTMLTextAreaElement)) {
    throw new Error(`options.html is missing #${id}`);
  }
  return found;
}

function button(id: string): HTMLButtonElement {
  const found = document.getElementById(id);
  if (!(found instanceof HTMLButtonElement)) throw new Error(`options.html is missing #${id}`);
  return found;
}

const status = document.getElementById("status") as HTMLParagraphElement;

async function main(): Promise<void> {
  const settings = await loadSettings();
  for (const field of FIELDS) input(field).value = settings[field];
  button("save").addEventListener("click", () => void save());
  button("test").addEventListener("click", () => void test());
}

/** Reads the form; null (with a message shown) if the address is unusable. */
function readForm(): Partial<Settings> | null {
  const serverUrl = normalizeServerUrl(input("serverUrl").value);
  if (!serverUrl) {
    show("The address must start with https:// (or http://localhost for development).", "error");
    return null;
  }
  return {
    serverUrl,
    clientId: input("clientId").value.trim(),
    clientSecret: input("clientSecret").value.trim(),
    device: input("device").value.trim() || "chrome",
    neverStash: input("neverStash").value,
  };
}

async function save(): Promise<boolean> {
  const changes = readForm();
  if (!changes?.serverUrl) return false;
  if (!(await ensureHostPermission(changes.serverUrl))) {
    show("Chrome needs permission to reach that address. Nothing was saved.", "error");
    return false;
  }
  await saveSettings(changes);
  input("serverUrl").value = changes.serverUrl;
  show("Saved.", "info");
  return true;
}

async function test(): Promise<void> {
  if (!(await save())) return;
  try {
    const folders = await listFolders(await loadSettings());
    show(`Connected. The shelf has ${folders.length} folder${folders.length === 1 ? "" : "s"}.`, "info");
  } catch (err) {
    show(err instanceof ShelfApiError ? err.message : "Connection failed.", "error");
  }
}

/** localhost is granted in the manifest; anything else is asked for once. */
async function ensureHostPermission(origin: string): Promise<boolean> {
  const pattern = `${origin}/*`;
  if (await chrome.permissions.contains({ origins: [pattern] })) return true;
  return chrome.permissions.request({ origins: [pattern] });
}

function show(message: string, kind: "error" | "info"): void {
  status.textContent = message;
  status.className = `status ${kind}`;
  status.hidden = false;
}

void main();
