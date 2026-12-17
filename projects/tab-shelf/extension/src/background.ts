// Service worker. Does the shelving for the popup (so it survives the popup
// closing), and adds a right-click menu on the toolbar icon for shelving the
// tabs selected in the tab strip without opening the picker.

import { ShelfApiError } from "./api.js";
import { isStashable } from "./logic.js";
import { isShelveRequest } from "./messages.js";
import { loadSettings } from "./settings.js";
import { handleShelveRequest, shelve, toTabInfo } from "./stash.js";

const MENU_SHELVE = "shelve-selected";
const MENU_SHELVE_CLOSE = "shelve-close-selected";
const MENU_OPEN_SHELF = "open-shelf";

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({ id: MENU_SHELVE, title: "Shelve selected tabs to Inbox", contexts: ["action"] });
    chrome.contextMenus.create({
      id: MENU_SHELVE_CLOSE,
      title: "Shelve and close selected tabs",
      contexts: ["action"],
    });
    chrome.contextMenus.create({ id: MENU_OPEN_SHELF, title: "Open the shelf", contexts: ["action"] });
  });
});

chrome.runtime.onMessage.addListener((message: unknown, sender, sendResponse) => {
  if (sender.id !== chrome.runtime.id || !isShelveRequest(message)) return false;
  void handleShelveRequest(message).then(sendResponse);
  return true; // answers asynchronously
});

chrome.contextMenus.onClicked.addListener((info) => {
  if (info.menuItemId === MENU_SHELVE) void shelveSelected(false);
  if (info.menuItemId === MENU_SHELVE_CLOSE) void shelveSelected(true);
  if (info.menuItemId === MENU_OPEN_SHELF) void openShelf();
});

async function shelveSelected(close: boolean): Promise<void> {
  const settings = await loadSettings();
  const highlighted = toTabInfo(await chrome.tabs.query({ currentWindow: true, highlighted: true }));
  const tabs = highlighted.filter((t) => isStashable(t.url));
  if (tabs.length === 0) return;
  try {
    const outcome = await shelve(tabs, settings, { folderId: null, tags: "", batchId: crypto.randomUUID(), close });
    if (outcome.skipped.length > 0) {
      await setBadge(`${outcome.skipped.length} tab(s) couldn't be shelved`);
    } else {
      await flashDone();
    }
  } catch (err) {
    const message = err instanceof ShelfApiError ? err.message : "Shelving failed.";
    await setBadge(close ? `${message} Nothing was closed.` : message);
  }
}

async function openShelf(): Promise<void> {
  const { serverUrl } = await loadSettings();
  await chrome.tabs.create({ url: serverUrl });
}

/** A red "!" with the problem as the tooltip. */
async function setBadge(problem: string): Promise<void> {
  await chrome.action.setBadgeBackgroundColor({ color: "#ff3b30" });
  await chrome.action.setBadgeText({ text: "!" });
  await chrome.action.setTitle({ title: `Tab Shelf: ${problem}` });
}

/** A green check for two seconds, so a shelve that leaves tabs open still shows. */
async function flashDone(): Promise<void> {
  await chrome.action.setBadgeBackgroundColor({ color: "#34c759" });
  await chrome.action.setBadgeText({ text: "✓" });
  await chrome.action.setTitle({ title: "Shelve tabs" });
  setTimeout(() => void chrome.action.setBadgeText({ text: "" }), 2000);
}
