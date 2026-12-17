// The extension API. Firefox offers `browser`, whose calls all return
// promises; Chrome and other Chromium browsers offer `chrome`. Both have
// the same shape for everything Tab Shelf uses, so the rest of the code
// calls `ext`.

declare const browser: typeof chrome | undefined;

export const ext: typeof chrome = typeof browser === "undefined" ? chrome : browser;

/** Firefox: host permissions there can't name a port (bug 1362809). */
export const isFirefox = typeof browser !== "undefined";
