// The picker: every tab in this window with a checkbox, a folder menu, an
// optional tags field, and two buttons. Shelve keeps the tabs open; Shelve &
// close closes them once the shelf confirms. The service worker does the
// work (see messages.ts), so it finishes even if the popup closes.

import { listFolders, ShelfApiError } from "./api.js";
import { defaultChoices, parseRules, type Choice, type Reason, type TabInfo } from "./logic.js";
import type { ShelveReply, ShelveRequest } from "./messages.js";
import { loadSettings, saveSettings, type Settings } from "./settings.js";
import { toTabInfo, type ShelveOutcome } from "./stash.js";
import { ext } from "./ext.js";

/** How long a "Shelved" message stays up before the popup closes itself. */
const DONE_DELAY_MS = 1200;

const REASON_TEXT: Record<Reason, string> = {
  internal: "Can't be stashed",
  shelf: "The shelf itself",
  pinned: "Pinned",
  "never-stash": "On your never-stash list",
  "not-selected": "Not selected",
};

interface State {
  settings: Settings;
  tabs: TabInfo[];
  choices: Map<number, Choice>;
  /** Kept across retries, so a stash that did get through isn't stored twice. */
  batchId: string;
  busy: boolean;
}

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`popup.html is missing #${id}`);
  return found as T;
}

const ui = {
  folder: element<HTMLSelectElement>("folder"),
  tags: element<HTMLInputElement>("tags"),
  list: element<HTMLUListElement>("tabs"),
  shelve: element<HTMLButtonElement>("shelve"),
  shelveClose: element<HTMLButtonElement>("shelve-close"),
  toggleAll: element<HTMLButtonElement>("toggle-all"),
  status: element<HTMLParagraphElement>("status"),
  openShelf: element<HTMLButtonElement>("open-shelf"),
  settings: element<HTMLButtonElement>("settings"),
};

async function main(): Promise<void> {
  const settings = await loadSettings();
  const tabs = toTabInfo(await ext.tabs.query({ currentWindow: true }));
  const state: State = {
    settings,
    tabs,
    choices: defaultChoices(tabs, parseRules(settings.neverStash), settings.serverUrl),
    batchId: crypto.randomUUID(),
    busy: false,
  };
  renderTabs(state);
  wireEvents(state);
  await loadFolders(state);
}

async function loadFolders(state: State): Promise<void> {
  try {
    const folders = await listFolders(state.settings);
    for (const folder of folders) {
      ui.folder.append(new Option(`${folder.path ?? folder.name} (${folder.link_count})`, folder.id));
    }
    if (folders.some((f) => f.id === state.settings.lastFolderId)) {
      ui.folder.value = state.settings.lastFolderId;
    }
  } catch (err) {
    showStatus(messageOf(err), "error");
  }
}

function renderTabs(state: State): void {
  ui.list.replaceChildren(...state.tabs.map((tab) => tabRow(tab, state)));
  updateButton(state);
}

function tabRow(tab: TabInfo, state: State): HTMLLIElement {
  const choice = state.choices.get(tab.id);
  const row = document.createElement("li");
  const label = document.createElement("label");
  const box = document.createElement("input");
  box.type = "checkbox";
  box.dataset.id = String(tab.id);
  box.checked = choice?.checked ?? false;
  box.disabled = !(choice?.stashable ?? false);
  box.addEventListener("change", () => {
    const current = state.choices.get(tab.id);
    if (current) current.checked = box.checked;
    updateButton(state);
  });

  const text = document.createElement("span");
  text.className = "text";
  const title = document.createElement("span");
  title.className = "title";
  title.textContent = tab.title || tab.url;
  const sub = document.createElement("span");
  sub.className = "sub";
  const reason = choice?.reason;
  sub.textContent = reason && !box.checked ? `${hostLabel(tab.url)} · ${REASON_TEXT[reason]}` : hostLabel(tab.url);
  text.append(title, sub);

  label.append(box, icon(tab), text);
  row.append(label);
  if (box.disabled) row.classList.add("disabled");
  return row;
}

function icon(tab: TabInfo): HTMLElement {
  const url = tab.favIconUrl ?? "";
  if (url.startsWith("https://") || url.startsWith("data:image/")) {
    const img = document.createElement("img");
    img.className = "favicon";
    img.src = url;
    img.alt = "";
    return img;
  }
  const tile = document.createElement("span");
  tile.className = "favicon tile";
  tile.textContent = (hostLabel(tab.url)[0] ?? "·").toUpperCase();
  return tile;
}

function hostLabel(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "") || url;
  } catch {
    return url;
  }
}

function selected(state: State): TabInfo[] {
  return state.tabs.filter((t) => state.choices.get(t.id)?.checked);
}

function updateButton(state: State): void {
  const n = selected(state).length;
  ui.shelve.disabled = state.busy || n === 0;
  ui.shelveClose.disabled = state.busy || n === 0;
  ui.shelve.textContent = state.busy ? "Shelving…" : n === 1 ? "Shelve 1 tab" : `Shelve ${n} tabs`;
}

async function doShelve(state: State, close: boolean): Promise<void> {
  const tabs = selected(state);
  if (state.busy || tabs.length === 0) return;
  setBusy(state, true);
  hideStatus();
  const request: ShelveRequest = {
    type: "shelve",
    tabs,
    folderId: ui.folder.value || null,
    tags: ui.tags.value,
    batchId: state.batchId,
    close,
  };
  try {
    const reply = await sendShelve(request);
    if (!reply.ok) {
      // Same batch id on retry: if the first try did get through, the shelf
      // recognises it and stores nothing twice.
      showStatus(`${reply.message}${close ? " Nothing was closed." : ""}`, "error");
      return;
    }
    // That stash is finished; pressing again makes a new one.
    state.batchId = crypto.randomUUID();
    await saveSettings({ lastFolderId: ui.folder.value });
    const { outcome } = reply;
    if (outcome.skipped.length > 0) {
      await reloadTabs(state);
      const why = outcome.skipped[0]?.reason ?? "";
      showStatus(`Shelved ${outcome.stashed}. ${outcome.skipped.length} couldn't be: ${why}`, "error");
      return;
    }
    if (close) {
      window.close();
      return;
    }
    showStatus(doneMessage(outcome), "info");
    setTimeout(() => window.close(), DONE_DELAY_MS);
  } finally {
    setBusy(state, false);
  }
}

/**
 * Usually the service worker still runs an older build of the extension:
 * Chrome swaps it only when the extension is reloaded.
 */
const NO_ANSWER =
  "The extension's background worker didn't answer. Reload Tab Shelf in chrome://extensions, then try again.";

async function sendShelve(request: ShelveRequest): Promise<ShelveReply> {
  try {
    const reply = await ext.runtime.sendMessage<ShelveRequest, ShelveReply | undefined>(request);
    return reply ?? { ok: false, message: NO_ANSWER };
  } catch {
    return { ok: false, message: NO_ANSWER };
  }
}

/** What a shelve that left the tabs open did, in one line. */
function doneMessage(outcome: ShelveOutcome): string {
  if (outcome.duplicate) return "Already shelved. Tabs left open.";
  const where = ui.folder.selectedOptions[0]?.text.replace(/ \(\d+\)$/, "") ?? "Inbox";
  const already = outcome.already_shelved?.length ?? 0;
  if (outcome.stashed === 0 && already > 0) {
    return already === 1 ? "That tab is already on the shelf." : `All ${already} tabs are already on the shelf.`;
  }
  const extra = already > 0 ? ` Skipped ${already} already there.` : "";
  return `Shelved ${plural(outcome.stashed, "tab")} in ${where}.${extra} Tabs left open.`;
}

function plural(n: number, noun: string): string {
  return n === 1 ? `1 ${noun}` : `${n} ${noun}s`;
}

function setBusy(state: State, busy: boolean): void {
  state.busy = busy;
  updateButton(state);
}

async function reloadTabs(state: State): Promise<void> {
  state.tabs = toTabInfo(await ext.tabs.query({ currentWindow: true }));
  state.choices = defaultChoices(state.tabs, parseRules(state.settings.neverStash), state.settings.serverUrl);
  renderTabs(state);
}

function wireEvents(state: State): void {
  ui.shelve.addEventListener("click", () => void doShelve(state, false));
  ui.shelveClose.addEventListener("click", () => void doShelve(state, true));
  ui.toggleAll.addEventListener("click", () => toggleAll(state));
  ui.openShelf.addEventListener("click", () => void ext.tabs.create({ url: state.settings.serverUrl }));
  ui.settings.addEventListener("click", () => void ext.runtime.openOptionsPage());
  document.addEventListener("keydown", (event) => onKey(event, state));
}

function toggleAll(state: State): void {
  const stashable = [...state.choices.values()].filter((c) => c.stashable);
  const turnOn = stashable.some((c) => !c.checked);
  for (const choice of stashable) choice.checked = turnOn;
  renderTabs(state);
}

function onKey(event: KeyboardEvent, state: State): void {
  // While typing in the tags field or using the folder menu, only Enter is ours.
  const inField = event.target === ui.folder || event.target === ui.tags;
  if (inField && event.key !== "Enter") return;
  const boxes = [...ui.list.querySelectorAll<HTMLInputElement>("input:not(:disabled)")];
  const at = boxes.indexOf(document.activeElement as HTMLInputElement);
  const focusAt = (i: number) => boxes[Math.max(0, Math.min(boxes.length - 1, i))]?.focus();
  switch (event.key) {
    case "j":
    case "ArrowDown":
      focusAt(at + 1);
      break;
    case "k":
    case "ArrowUp":
      focusAt(at < 0 ? 0 : at - 1);
      break;
    case "x":
      if (at >= 0) boxes[at]?.click();
      break;
    case "a":
      toggleAll(state);
      break;
    case "f":
      ui.folder.focus();
      break;
    case "t":
      ui.tags.focus();
      break;
    case "Enter":
      void doShelve(state, event.shiftKey);
      break;
    default:
      return;
  }
  event.preventDefault();
}

function showStatus(message: string, kind: "error" | "info"): void {
  ui.status.textContent = message;
  ui.status.className = `status ${kind}`;
  ui.status.hidden = false;
}

function hideStatus(): void {
  ui.status.hidden = true;
}

function messageOf(err: unknown): string {
  if (err instanceof ShelfApiError) return err.message;
  return "Something went wrong.";
}

void main();
