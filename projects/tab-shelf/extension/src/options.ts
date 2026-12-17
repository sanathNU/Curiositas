// Settings page: shelf address, Access service token, device label,
// never-stash list. Saving asks the browser for permission to reach that one
// origin; in Chrome the local shelf's (localhost:8787) is granted already.

import { listFolders, ShelfApiError } from "./api.js";
import { defaultDevice, loadSettings, normalizeServerUrl, saveSettings, type Settings } from "./settings.js";
import { ext, isFirefox } from "./ext.js";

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
  input("device").placeholder = defaultDevice();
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
  if (isFirefox && serverUrl.startsWith("http://")) {
    show(
      "Firefox can't limit an extension to one port on localhost, so here Tab Shelf only talks to an https shelf, such as the deployed one.",
      "error",
    );
    return null;
  }
  return {
    serverUrl,
    clientId: input("clientId").value.trim(),
    clientSecret: input("clientSecret").value.trim(),
    device: input("device").value.trim() || defaultDevice(),
    neverStash: input("neverStash").value,
  };
}

async function save(): Promise<boolean> {
  const changes = readForm();
  if (!changes?.serverUrl) return false;
  // Asked before any await: Firefox grants permissions only to a request
  // made while the click is still being handled.
  if (!(await requestHostPermission(changes.serverUrl))) {
    show("The browser needs permission to reach that address. Nothing was saved.", "error");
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

/**
 * Resolves true at once, without a prompt, if the origin is granted already.
 * Chrome gets the exact origin, port included. Firefox accepts a pattern with
 * a port but then matches nothing with it (bug 1362809), so there the
 * pattern names the https host alone; readForm keeps http out of Firefox.
 */
function requestHostPermission(origin: string): Promise<boolean> {
  const url = new URL(origin);
  const pattern = isFirefox ? `${url.protocol}//${url.hostname}/*` : `${url.origin}/*`;
  return ext.permissions.request({ origins: [pattern] });
}

function show(message: string, kind: "error" | "info"): void {
  status.textContent = message;
  status.className = `status ${kind}`;
  status.hidden = false;
}

void main();
