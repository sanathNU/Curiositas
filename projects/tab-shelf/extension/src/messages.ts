// The one message the popup sends the service worker: shelve these tabs.
// The work runs in the service worker so it finishes even if the popup
// closes partway, which happens as soon as another tab takes focus (for
// example the shelf tab opened before closing a whole window).

import type { TabInfo } from "./logic.js";
import type { ShelveOutcome } from "./stash.js";

export interface ShelveRequest {
  type: "shelve";
  tabs: TabInfo[];
  folderId: string | null;
  tags: string;
  /** Reuse it to retry; a stash that already got through isn't stored twice. */
  batchId: string;
  /** Close the shelved tabs afterwards. Off by default. */
  close: boolean;
}

export type ShelveReply = { ok: true; outcome: ShelveOutcome } | { ok: false; message: string };

export function isShelveRequest(message: unknown): message is ShelveRequest {
  return typeof message === "object" && message !== null && (message as { type?: unknown }).type === "shelve";
}
