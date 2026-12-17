// Pure decisions about tabs: which can be stashed, which start checked, what
// to send, what to close. No `chrome.*` calls here, so Node tests can import
// the compiled file directly.

/** The parts of a Chrome tab the extension uses. */
export interface TabInfo {
  id: number;
  windowId: number;
  url: string;
  title: string;
  pinned: boolean;
  highlighted: boolean;
  favIconUrl?: string;
}

/** Why a tab starts unchecked (or can't be checked at all). */
export type Reason = "internal" | "shelf" | "pinned" | "never-stash" | "not-selected";

export interface Choice {
  /** Can be stashed at all (http or https). */
  stashable: boolean;
  checked: boolean;
  reason: Reason | null;
}

/** The JSON body of `POST /api/stash`. */
export interface StashBody {
  batch_id: string;
  folder_id: string | null;
  device: string;
  /** Tags for the whole stash, as typed: `papers, later`. Left out when empty. */
  tags?: string;
  links: { url: string; title: string; stashed_at: string }[];
}

/** Only http and https pages can go on the shelf. */
export function isStashable(url: string): boolean {
  return url.startsWith("https://") || url.startsWith("http://");
}

/** The lowercased host of a URL, or null if it doesn't parse. */
export function hostOf(url: string): string | null {
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return null;
  }
}

/**
 * Parses the never-stash list: one site per line, `#` starts a comment.
 * Accepts bare hosts or pasted URLs ("https://mail.example.com/inbox").
 */
export function parseRules(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.replace(/#.*/, "").trim().toLowerCase())
    .filter((line) => line.length > 0)
    .map((line) => hostOf(line.includes("://") ? line : `https://${line}`) ?? line);
}

/** A rule matches its own host and every subdomain of it. */
export function matchesRule(url: string, rules: string[]): boolean {
  const host = hostOf(url);
  return host !== null && rules.some((rule) => host === rule || host.endsWith(`.${rule}`));
}

/**
 * Which tabs start checked. If several tabs are selected in the tab strip,
 * only those start checked; otherwise every stashable tab does, except pinned
 * tabs, never-stash sites, and the shelf itself.
 */
export function defaultChoices(
  tabs: TabInfo[],
  rules: string[],
  shelfOrigin: string,
): Map<number, Choice> {
  const multiSelect = tabs.filter((t) => t.highlighted).length > 1;
  return new Map(
    tabs.map((tab) => {
      const reason = uncheckedReason(tab, rules, shelfOrigin, multiSelect);
      const stashable = reason !== "internal";
      return [tab.id, { stashable, checked: reason === null, reason }];
    }),
  );
}

function uncheckedReason(
  tab: TabInfo,
  rules: string[],
  shelfOrigin: string,
  multiSelect: boolean,
): Reason | null {
  if (!isStashable(tab.url)) return "internal";
  if (originOf(tab.url) === shelfOrigin) return "shelf";
  if (multiSelect) return tab.highlighted ? null : "not-selected";
  if (tab.pinned) return "pinned";
  if (matchesRule(tab.url, rules)) return "never-stash";
  return null;
}

function originOf(url: string): string | null {
  try {
    return new URL(url).origin;
  } catch {
    return null;
  }
}

/** Builds the stash request. Non-stashable tabs are left out. */
export function buildBody(
  batchId: string,
  folderId: string | null,
  device: string,
  tabs: TabInfo[],
  now: Date,
  tags = "",
): StashBody {
  const stashedAt = now.toISOString();
  return {
    batch_id: batchId,
    folder_id: folderId,
    device,
    ...(tags.trim() ? { tags: tags.trim() } : {}),
    links: tabs
      .filter((t) => isStashable(t.url))
      .map((t) => ({ url: t.url, title: t.title, stashed_at: stashedAt })),
  };
}

/** Tabs to close after a successful stash: everything sent and not skipped. */
export function tabsToClose(sent: TabInfo[], skippedUrls: string[]): number[] {
  const skipped = new Set(skippedUrls);
  return sent.filter((t) => isStashable(t.url) && !skipped.has(t.url)).map((t) => t.id);
}

/** Closing every tab would close the window; open the shelf there first. */
export function closesWholeWindow(windowTabIds: number[], closing: number[]): boolean {
  const closingSet = new Set(closing);
  return windowTabIds.length > 0 && windowTabIds.every((id) => closingSet.has(id));
}
