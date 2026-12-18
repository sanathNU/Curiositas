// Extension settings, kept in the extension's local storage (never synced).

import { ext } from "./ext.js";

export interface Settings {
  /** Where the shelf runs, without a trailing slash. */
  serverUrl: string;
  /** Cloudflare Access service token; empty for local development. */
  clientId: string;
  clientSecret: string;
  /** Label stored with each stash, e.g. "work-laptop". */
  device: string;
  /** Never-stash rules, one site per line. */
  neverStash: string;
  /** Folder picked last time; empty means the Inbox. */
  lastFolderId: string;
}

/**
 * A label for this browser until one is set in Options, so stashes say
 * where they came from: "firefox", "brave", "edge" or "chrome".
 */
export function defaultDevice(): string {
  const nav = globalThis.navigator as (Navigator & { brave?: unknown }) | undefined;
  const agent = nav?.userAgent ?? "";
  if (agent.includes("Firefox/")) return "firefox";
  if (nav?.brave !== undefined) return "brave";
  if (agent.includes("Edg/")) return "edge";
  return "chrome";
}

export const DEFAULTS: Settings = {
  serverUrl: "http://localhost:8787",
  clientId: "",
  clientSecret: "",
  device: defaultDevice(),
  neverStash: "",
  lastFolderId: "",
};

export async function loadSettings(): Promise<Settings> {
  // Passing defaults returns them for keys that were never saved.
  const stored = await ext.storage.local.get({ ...DEFAULTS } as Record<string, unknown>);
  return { ...DEFAULTS, ...(stored as Partial<Settings>) };
}

export async function saveSettings(changes: Partial<Settings>): Promise<void> {
  await ext.storage.local.set(changes);
}

/**
 * Checks and normalises a server URL. HTTPS is required, except for local
 * development on localhost.
 */
export function normalizeServerUrl(raw: string): string | null {
  let url: URL;
  try {
    url = new URL(raw.trim());
  } catch {
    return null;
  }
  const local = url.hostname === "localhost" || url.hostname === "127.0.0.1";
  if (url.protocol !== "https:" && !(local && url.protocol === "http:")) return null;
  return url.origin;
}
