// Shelving, shared by the picker and the context menu: send the tabs, then,
// only if asked, close the ones the shelf confirmed.

import { ShelfApiError, stash, type StashResult } from "./api.js";
import { buildBody, closesWholeWindow, tabsToClose, type TabInfo } from "./logic.js";
import type { ShelveReply, ShelveRequest } from "./messages.js";
import { loadSettings, type Settings } from "./settings.js";
import { ext } from "./ext.js";

export interface ShelveOutcome extends StashResult {
  closed: number;
}

export interface ShelveOptions {
  folderId: string | null;
  tags: string;
  batchId: string;
  close: boolean;
}

/** Converts Chrome tabs, dropping any without an id or URL. */
export function toTabInfo(tabs: chrome.tabs.Tab[]): TabInfo[] {
  return tabs.flatMap((t) =>
    t.id === undefined || !t.url
      ? []
      : [
          {
            id: t.id,
            windowId: t.windowId,
            url: t.url,
            title: t.title ?? "",
            pinned: t.pinned,
            highlighted: t.highlighted,
            favIconUrl: t.favIconUrl,
          },
        ],
  );
}

/**
 * Sends the tabs as one stash. With `close`, then closes the ones the shelf
 * stored, opening the shelf first if that would close the whole window.
 * Throws (and closes nothing) if the request fails; retrying with the same
 * `batchId` is safe.
 */
export async function shelve(tabs: TabInfo[], settings: Settings, options: ShelveOptions): Promise<ShelveOutcome> {
  const body = buildBody(options.batchId, options.folderId, settings.device, tabs, new Date(), options.tags);
  const result = await stash(settings, body);
  if (!options.close) return { ...result, closed: 0 };

  const closing = tabsToClose(tabs, result.skipped.map((s) => s.url));
  const first = tabs[0];
  if (closing.length > 0 && first) {
    const windowTabs = await ext.tabs.query({ windowId: first.windowId });
    const windowIds = windowTabs.flatMap((t) => (t.id === undefined ? [] : [t.id]));
    if (closesWholeWindow(windowIds, closing)) {
      await ext.tabs.create({ windowId: first.windowId, url: settings.serverUrl, active: true });
    }
    await ext.tabs.remove(closing);
  }
  return { ...result, closed: closing.length };
}

/** Runs the popup's request in the service worker and answers in plain data. */
export async function handleShelveRequest(request: ShelveRequest): Promise<ShelveReply> {
  try {
    const settings = await loadSettings();
    return { ok: true, outcome: await shelve(request.tabs, settings, request) };
  } catch (err) {
    return { ok: false, message: err instanceof ShelfApiError ? err.message : "Something went wrong." };
  }
}
