// Extension settings, kept in chrome.storage.local (never synced).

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

export const DEFAULTS: Settings = {
  serverUrl: "http://localhost:8787",
  clientId: "",
  clientSecret: "",
  device: "chrome",
  neverStash: "",
  lastFolderId: "",
};

export async function loadSettings(): Promise<Settings> {
  // Passing defaults returns them for keys that were never saved.
  const stored = await chrome.storage.local.get({ ...DEFAULTS } as Record<string, unknown>);
  return { ...DEFAULTS, ...(stored as Partial<Settings>) };
}

export async function saveSettings(changes: Partial<Settings>): Promise<void> {
  await chrome.storage.local.set(changes);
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
