// Dev only. A tiny stand-in for the chrome.* APIs the popup uses, with
// synthetic tabs, so popup.html can be viewed in an ordinary browser tab:
//   python3 -m http.server 8790 -d extension   →   /test/preview.html
(() => {
  const tabs = [
    { id: 1, windowId: 1, url: "https://example.org/articles/long-read", title: "A long read worth keeping", pinned: false, highlighted: true },
    { id: 2, windowId: 1, url: "https://docs.example.com/guide/setup", title: "Setup guide · Example Docs", pinned: false, highlighted: false },
    { id: 3, windowId: 1, url: "https://mail.example.net/inbox", title: "Inbox (3)", pinned: true, highlighted: false },
    { id: 4, windowId: 1, url: "chrome://extensions/", title: "Extensions", pinned: false, highlighted: false },
    { id: 5, windowId: 1, url: "https://video.example.org/watch?v=42", title: "A talk to watch later", pinned: false, highlighted: false },
    { id: 6, windowId: 1, url: "http://localhost:8787/", title: "Tab Shelf", pinned: false, highlighted: false },
  ];
  const stored = { neverStash: "mail.example.net" };
  window.__closed = [];
  window.chrome = {
    tabs: {
      query: async () => tabs.filter((t) => !window.__closed.includes(t.id)),
      create: async () => ({}),
      remove: async (ids) => { window.__closed.push(...ids); },
    },
    storage: { local: { get: async (defaults) => ({ ...defaults, ...stored }), set: async (c) => Object.assign(stored, c) } },
    runtime: {
      openOptionsPage: async () => {},
      // The real extension posts this to the service worker; here the same
      // handler runs in the page.
      sendMessage: async (message) => (await import("../dist/stash.js")).handleShelveRequest(message),
    },
  };
  window.__requests = [];
  const realFetch = window.fetch.bind(window);
  window.fetch = async (url, init = {}) => {
    if (!String(url).includes("/api/")) return realFetch(url, init);
    window.__requests.push({ url, method: init.method ?? "GET", body: init.body ?? null });
    const json = (body) => new Response(JSON.stringify(body), { status: 200, headers: { "Content-Type": "application/json" } });
    if (url.endsWith("/api/folders")) {
      return json({ folders: [{ id: "f1", name: "Reading", link_count: 12 }, { id: "f2", name: "Watch later", link_count: 4 }] });
    }
    // Pretend the docs page is on the shelf already.
    const links = JSON.parse(init.body).links;
    const already = links.filter((l) => l.url.includes("docs.example.com")).map((l) => l.url);
    return json({ stashed: links.length - already.length, skipped: [], already_shelved: already, duplicate: false });
  };
  window.close = () => { document.title = "closed"; };
})();
