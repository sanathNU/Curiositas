// Dev only: copy the real popup.html body in, then start the real popup code.
const html = await (await fetch("../popup.html", { cache: "no-store" })).text();
const source = new DOMParser().parseFromString(html, "text/html");
for (const node of source.body.children) {
  if (node.tagName !== "SCRIPT") document.body.append(document.importNode(node, true));
}
await import("../dist/popup.js");
