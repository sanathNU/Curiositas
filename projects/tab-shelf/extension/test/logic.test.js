// Tests for the extension's pure tab logic, run against the compiled output:
//   npm run test:ext
// All URLs are synthetic.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  buildBody,
  closesWholeWindow,
  defaultChoices,
  isStashable,
  matchesRule,
  parseRules,
  tabsToClose,
} from "../dist/logic.js";

const SHELF = "http://localhost:8787";

function tab(id, url, extra = {}) {
  return { id, windowId: 1, url, title: `Tab ${id}`, pinned: false, highlighted: false, ...extra };
}

test("only http and https are stashable", () => {
  assert.equal(isStashable("https://example.org/"), true);
  assert.equal(isStashable("http://example.org/"), true);
  assert.equal(isStashable("chrome://extensions"), false);
  assert.equal(isStashable("file:///tmp/a.html"), false);
  assert.equal(isStashable("about:blank"), false);
});

test("never-stash rules accept hosts and pasted URLs, and cover subdomains", () => {
  const rules = parseRules("mail.example.com\n  # a comment\nhttps://Calendar.Example.org/week\n\n");
  assert.deepEqual(rules, ["mail.example.com", "calendar.example.org"]);
  assert.equal(matchesRule("https://mail.example.com/inbox", rules), true);
  assert.equal(matchesRule("https://eu.mail.example.com/", rules), true);
  assert.equal(matchesRule("https://notmail.example.com/", rules), false);
  assert.equal(matchesRule("https://example.com/", rules), false);
});

test("default choices skip internal, pinned, never-stash and the shelf", () => {
  const tabs = [
    tab(1, "https://example.org/a"),
    tab(2, "chrome://settings"),
    tab(3, "https://example.org/b", { pinned: true }),
    tab(4, "https://mail.example.com/"),
    tab(5, `${SHELF}/f/abc`),
  ];
  const choices = defaultChoices(tabs, ["mail.example.com"], SHELF);
  assert.deepEqual(choices.get(1), { stashable: true, checked: true, reason: null });
  assert.deepEqual(choices.get(2), { stashable: false, checked: false, reason: "internal" });
  assert.equal(choices.get(3).reason, "pinned");
  assert.equal(choices.get(4).reason, "never-stash");
  assert.equal(choices.get(5).reason, "shelf");
  assert.equal(choices.get(3).stashable, true, "pinned tabs can still be ticked by hand");
});

test("a multi-tab selection in the tab strip wins", () => {
  const tabs = [
    tab(1, "https://example.org/a", { highlighted: true }),
    tab(2, "https://example.org/b", { highlighted: true, pinned: true }),
    tab(3, "https://example.org/c"),
  ];
  const choices = defaultChoices(tabs, [], SHELF);
  assert.equal(choices.get(1).checked, true);
  assert.equal(choices.get(2).checked, true, "an explicitly selected pinned tab is included");
  assert.equal(choices.get(3).reason, "not-selected");
});

test("a single highlighted tab (the active one) does not count as a selection", () => {
  const tabs = [tab(1, "https://example.org/a", { highlighted: true }), tab(2, "https://example.org/b")];
  const choices = defaultChoices(tabs, [], SHELF);
  assert.equal(choices.get(2).checked, true);
});

test("the request carries stashable tabs with one timestamp", () => {
  const now = new Date("2026-12-16T12:00:00.000Z");
  const body = buildBody("batch-1", null, "chrome", [tab(1, "https://example.org/a"), tab(2, "about:blank")], now);
  assert.deepEqual(body, {
    batch_id: "batch-1",
    folder_id: null,
    device: "chrome",
    links: [{ url: "https://example.org/a", title: "Tab 1", stashed_at: "2026-12-16T12:00:00.000Z" }],
  });
});

test("stash tags are sent trimmed, and left out when empty", () => {
  const now = new Date("2026-12-16T12:00:00.000Z");
  const tabs = [tab(1, "https://example.org/a")];
  assert.equal(buildBody("b", null, "chrome", tabs, now, "  papers, later ").tags, "papers, later");
  assert.equal("tags" in buildBody("b", null, "chrome", tabs, now, "   "), false);
});

test("skipped tabs stay open; everything else sent is closed", () => {
  const sent = [tab(1, "https://example.org/a"), tab(2, "https://example.org/b"), tab(3, "https://example.org/a")];
  assert.deepEqual(tabsToClose(sent, ["https://example.org/b"]), [1, 3]);
  assert.deepEqual(tabsToClose(sent, []), [1, 2, 3]);
});

test("closing every tab in a window is detected", () => {
  assert.equal(closesWholeWindow([1, 2, 3], [1, 2, 3]), true);
  assert.equal(closesWholeWindow([1, 2, 3], [1, 2]), false);
  assert.equal(closesWholeWindow([], []), false);
});
