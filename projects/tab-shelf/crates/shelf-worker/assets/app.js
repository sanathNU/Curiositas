// Tab Shelf: drag and drop. Everything here can also be done with the
// page's own forms (Organize on a stash, Settings on a folder); this only
// adds a shortcut. Served from the shelf itself, the one script its CSP allows.
//
// Drag a link, or a whole session (stash) by its header, onto the Inbox, a
// folder in the sidebar, a folder tile or a breadcrumb, or onto another
// session's card to move it into that session. With a session's Organize
// panel open, dragging a ticked link takes every ticked link of that session.
// Drag a folder onto another to put it inside, or onto "Folders" / "Shelf"
// for the top level. Drop links on Trash to delete them; the page that
// follows offers Undo. Forms marked data-confirm ask before deleting for good.
(() => {
  "use strict";

  const OURS = "application/x-tab-shelf";
  const TARGETS = "[data-drop-folder], [data-drop-stash], [data-drop-trash]";
  /** @type {{kind: "links", ids: string[], from: string} | {kind: "folder", id: string} | null} */
  let dragged = null;

  /** The folder this page shows, or "" for the Inbox. */
  function currentFolder() {
    const match = location.pathname.match(/^\/f\/([A-Za-z0-9_-]+)$/);
    return match ? match[1] : "";
  }

  /** The links a drag from this row carries. */
  function linksFromRow(row) {
    const stash = row.closest(".stash");
    const organizing = stash && stash.querySelector("details.organize[open]");
    const box = row.querySelector("input.pick");
    if (organizing && box && box.checked) {
      return [...stash.querySelectorAll("input.pick:checked")].map((b) => b.value);
    }
    return [row.dataset.link];
  }

  document.addEventListener("dragstart", (event) => {
    const start = event.target instanceof Element ? event.target : null;
    if (!start || !event.dataTransfer) return;
    const folder = start.closest("[data-folder]");
    const stash = start.closest("[data-links]");
    const row = start.closest("[data-link]");
    const source = folder || stash || row;
    // The session the links come from, so they aren't dropped back into it.
    const from = (stash || row)?.closest("[data-drop-stash]")?.dataset.dropStash ?? "";
    if (folder) dragged = { kind: "folder", id: folder.dataset.folder };
    else if (stash) dragged = { kind: "links", ids: stash.dataset.links.split(" ").filter(Boolean), from };
    else if (row) dragged = { kind: "links", ids: linksFromRow(row), from };
    else return;
    // The browser's own drag data stays (a link can still be dropped into
    // another app); ours rides along.
    event.dataTransfer.setData(OURS, JSON.stringify(dragged));
    event.dataTransfer.effectAllowed = "all";
    source.classList.add("dragging");
    document.body.classList.add("is-dragging");
  });

  document.addEventListener("dragend", () => {
    dragged = null;
    for (const el of document.querySelectorAll(".dragging, .drop-hover")) {
      el.classList.remove("dragging", "drop-hover");
    }
    document.body.classList.remove("is-dragging");
  });

  /** The drop target under the pointer, if what's being dragged can go there. */
  function dropTarget(event) {
    if (!dragged || !(event.target instanceof Element)) return null;
    const el = event.target.closest(TARGETS);
    if (!el) return null;
    if (el.dataset.dropTrash !== undefined) return dragged.kind === "links" ? el : null;
    const session = el.dataset.dropStash;
    if (session !== undefined) {
      return dragged.kind === "links" && session !== dragged.from ? el : null;
    }
    const where = el.dataset.dropFolder;
    if (dragged.kind === "links" && where === "top") return null;
    if (dragged.kind === "folder" && (where === "inbox" || where === dragged.id)) return null;
    return el;
  }

  document.addEventListener("dragover", (event) => {
    const el = dropTarget(event);
    if (!el) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    if (!el.classList.contains("drop-hover")) {
      for (const other of document.querySelectorAll(".drop-hover")) other.classList.remove("drop-hover");
      el.classList.add("drop-hover");
    }
  });

  document.addEventListener("dragleave", (event) => {
    if (!(event.target instanceof Element)) return;
    const el = event.target.closest(TARGETS);
    if (el && !(event.relatedTarget instanceof Node && el.contains(event.relatedTarget))) {
      el.classList.remove("drop-hover");
    }
  });

  document.addEventListener("drop", (event) => {
    const el = dropTarget(event);
    if (!el) return;
    event.preventDefault();
    if (el.dataset.dropTrash !== undefined) {
      submit("/links/delete", { from: currentFolder(), link: dragged.ids });
      return;
    }
    const session = el.dataset.dropStash;
    const where = session !== undefined ? `stash:${session}` : el.dataset.dropFolder;
    const body = new URLSearchParams();
    body.set("from", currentFolder());
    if (dragged.kind === "links") {
      for (const id of dragged.ids) body.append("link", id);
      body.set("folder_id", where);
      void send("/links/move", body);
    } else {
      body.set("parent", where === "top" ? "" : where);
      void send(`/f/${encodeURIComponent(dragged.id)}/move`, body);
    }
  });

  /**
   * Submits a real form, so the browser follows the redirect to the page
   * after (which, after a delete, offers Undo).
   * @param {string} action
   * @param {Record<string, string | string[]>} fields
   */
  function submit(action, fields) {
    const form = document.createElement("form");
    form.method = "post";
    form.action = action;
    form.hidden = true;
    for (const [name, value] of Object.entries(fields)) {
      for (const one of [value].flat()) {
        const input = document.createElement("input");
        input.type = "hidden";
        input.name = name;
        input.value = one;
        form.append(input);
      }
    }
    document.body.append(form);
    document.body.classList.add("is-saving");
    form.submit();
  }

  // Asks before a form that deletes for good (Empty Trash).
  document.addEventListener("submit", (event) => {
    const form = event.target;
    const question = form instanceof HTMLFormElement ? form.dataset.confirm : undefined;
    if (question && !window.confirm(question)) event.preventDefault();
  });

  /** Posts the same form the page's own controls post, then shows the result. */
  async function send(url, body) {
    document.body.classList.add("is-saving");
    try {
      const response = await fetch(url, { method: "POST", body, redirect: "manual", credentials: "same-origin" });
      if (response.type === "opaqueredirect" || response.ok) {
        // Reload in place (the browser keeps the scroll position); drop a
        // one-off notice from the address first.
        if (location.search) location.replace(location.pathname + location.hash);
        else location.reload();
        return;
      }
      toast(await messageFrom(response));
    } catch {
      toast("Couldn't reach the shelf. Nothing was moved.");
    } finally {
      document.body.classList.remove("is-saving");
    }
  }

  /** The sentence on the shelf's error page. */
  async function messageFrom(response) {
    const fallback = `The shelf answered ${response.status}. Nothing was moved.`;
    try {
      const page = new DOMParser().parseFromString(await response.text(), "text/html");
      return page.querySelector(".message")?.textContent || fallback;
    } catch {
      return fallback;
    }
  }

  let toastTimer = 0;
  function toast(message) {
    let el = document.querySelector(".toast");
    if (!el) {
      el = document.createElement("p");
      el.className = "toast";
      el.setAttribute("role", "alert");
      document.body.append(el);
    }
    el.textContent = message;
    el.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      el.hidden = true;
    }, 5000);
  }
})();
