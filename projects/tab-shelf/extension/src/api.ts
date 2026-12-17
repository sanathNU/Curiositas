// Talking to the shelf's JSON API.

import type { StashBody } from "./logic.js";
import type { Settings } from "./settings.js";

export interface Folder {
  id: string;
  name: string;
  /** Names from the top level down, `Reading › Papers`. Older shelves omit it. */
  path?: string;
  link_count: number;
}

export interface StashResult {
  stashed: number;
  skipped: { url: string; reason: string }[];
  /** URLs left out because the shelf already has them. Older shelves omit it. */
  already_shelved?: string[];
  duplicate: boolean;
}

/** A failure worth showing to the user as-is. */
export class ShelfApiError extends Error {}

export async function listFolders(settings: Settings): Promise<Folder[]> {
  const body = await call<{ folders: Folder[] }>(settings, "/api/folders", { method: "GET" });
  return body.folders;
}

export async function stash(settings: Settings, payload: StashBody): Promise<StashResult> {
  return call<StashResult>(settings, "/api/stash", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

async function call<T>(settings: Settings, path: string, init: RequestInit): Promise<T> {
  const headers = new Headers(init.headers);
  if (settings.clientId && settings.clientSecret) {
    headers.set("CF-Access-Client-Id", settings.clientId);
    headers.set("CF-Access-Client-Secret", settings.clientSecret);
  }
  let response: Response;
  try {
    response = await fetch(settings.serverUrl + path, {
      ...init,
      headers,
      // Access answers a missing or wrong token with a redirect to its login
      // page; treat that as a refusal instead of following it.
      redirect: "manual",
      credentials: "omit",
    });
  } catch {
    throw new ShelfApiError(`Can't reach the shelf at ${settings.serverUrl}.`);
  }
  if (response.type === "opaqueredirect" || response.status === 401 || response.status === 403) {
    throw new ShelfApiError("The shelf refused this extension. Check its service token in Settings.");
  }
  const text = await response.text();
  let body: unknown;
  try {
    body = JSON.parse(text);
  } catch {
    throw new ShelfApiError(`The shelf sent something unexpected (HTTP ${response.status}).`);
  }
  if (!response.ok) {
    const message = (body as { error?: unknown }).error;
    throw new ShelfApiError(typeof message === "string" ? message : `HTTP ${response.status}`);
  }
  return body as T;
}
