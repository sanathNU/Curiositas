// Shared by serve.mjs (dev) and build.mjs (static): scene list, page HTML, bundling.
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

export const root = path.dirname(fileURLToPath(import.meta.url));

/**
 * Homepage entries. A scene folder without an entry here still shows, with its folder name.
 * `canvas` is the aspect the scene was composed for; every scene fills whatever screen it is on.
 */
export const SCENE_META = {
  harbour: { title: 'Harbour', desc: 'Fishing harbour: a cliff path down to a wooden pier and moored boats', canvas: 'composed 1:1' },
  mangroves: { title: 'Mangroves', desc: 'Dusk in a mangrove swamp: a lantern-lit boardwalk to a stilt hut, trees on arching prop roots', canvas: 'composed 9:16' },
  summit: { title: 'Summit', desc: 'Himalayan summit: prayer flags streaming in the wind above a sea of cloud', canvas: 'composed 9:16' },
  'temple-south': { title: 'Temple South', desc: 'South Indian temple: gopuram towers, Nandi, pushkarini', canvas: 'composed 9:16' },
  picture: { title: 'Picture', desc: 'Any picture drawn as glyphs: colours sorted into surfaces, the same glyph and tilt-shift passes', canvas: 'any image' },
  sunset: { title: 'Sunset', desc: 'Sunset on a beach, painted in 2D: a sun path on the sea, swash on the sand, palms swaying', canvas: 'painted 16:9' },
  torii: { title: 'Torii', desc: 'Senbon torii: vermilion gates and stone lanterns down a cliff to the sea', canvas: 'composed 9:16' },
  donut: { title: 'Donut', desc: 'A glazed doughnut tumbling in the dark, after donut.c', canvas: 'object' },
  teapot: { title: 'Teapot', desc: 'The Utah teapot on a turntable, steam curling from the spout', canvas: 'object' },
};
const meta = (name) => SCENE_META[name] ?? { title: name, desc: '', canvas: '' };

export function discoverScenes() {
  const dir = path.join(root, 'scenes');
  return fs.readdirSync(dir).filter(d => fs.existsSync(path.join(dir, d, 'main.js'))).sort();
}

export function loadEsbuild() {
  try { return createRequire(path.join(root, 'x.js'))('esbuild'); } catch { console.error('esbuild not found: run `npm install` in ascii-dioramas/'); process.exit(1); }
}

/** Bundle scenes/<name>/main.js (and the engine it imports) into one ES module. */
export function bundleScene(esbuild, name, outfile, { minify = false } = {}) {
  return esbuild.build({ entryPoints: [path.join(root, 'scenes', name, 'main.js')], bundle: true, format: 'esm', minify, outfile, logLevel: 'warning' });
}

export function sceneHtml(name) {
  return `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${meta(name).title} · ASCII Dioramas</title><style>html,body{margin:0;background:#000}canvas{display:block}</style><script type="module" src="build/main.js"></script>`;
}

/** Pages that are tools rather than dioramas; the homepage gives them their own tab. */
const TOOLS = new Set(['picture']);
/** Single objects (engine/objects.js); their own tab too. */
const OBJECTS = new Set(['donut', 'teapot']);

/** A grid of scene cards with portrait covers (assets/thumbs, captured by tools/thumbs.mjs). */
function cards(names, base) {
  return names.map(name => {
    const m = meta(name);
    return `    <li>
      <a class="card" href="${base}/${name}/">
        <img class="cover" src="${base}/assets/thumbs/${name}.jpg" alt="${m.title}, frozen at 8 seconds" width="600" height="800" loading="lazy">
        <span class="card-title">${m.title}</span>
        <span class="card-meta">${m.canvas}</span>
        <span class="card-desc">${m.desc}</span>
      </a>
    </li>`;
  }).join('\n');
}

/**
 * Curiositas-styled index with tabs: the dioramas, single objects, "Any picture" and the terminal.
 * `base` prefixes every link (the Pages subpath); `home` is the back link.
 */
export function homepageHtml(scenes, { base = '', home = 'https://github.com/sanathNU/Curiositas' } = {}) {
  const hasPicture = scenes.includes('picture'), objects = scenes.filter(n => OBJECTS.has(n));
  const items = cards(scenes.filter(name => !TOOLS.has(name) && !OBJECTS.has(name)), base);
  const tabs = [['dioramas', 'Dioramas'], ...(objects.length ? [['objects', 'Objects']] : []), ...(hasPicture ? [['picture', 'Any picture']] : []), ['terminal', 'In your terminal']];

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>ASCII Dioramas · Curiositas</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=EB+Garamond:ital,wght@0,400;0,600;1,400&display=swap">
<style>
  :root {
    --bg: #fff; --fg: #222; --muted: #666; --rule: #999; --link: #1a4f8b;
    font-family: "EB Garamond", Garamond, Georgia, serif; font-size: 20px; line-height: 1.5; color-scheme: light;
  }
  @media (prefers-color-scheme: dark) {
    :root:not([data-theme="light"]) { --bg: #161616; --fg: #e4e4e4; --muted: #999; --rule: #666; --link: #8db4e2; color-scheme: dark; }
  }
  :root[data-theme="dark"] { --bg: #161616; --fg: #e4e4e4; --muted: #999; --rule: #666; --link: #8db4e2; color-scheme: dark; }
  body { margin: 0 auto; padding: 2.5rem 16px; max-width: 760px; background: var(--bg); color: var(--fg); }
  a { color: var(--link); text-decoration: none; }
  a:hover { text-decoration: underline; }
  header { display: flex; justify-content: space-between; align-items: baseline; }
  h1 { font-weight: 400; font-size: 2.2rem; margin: 0; }
  hr { border: none; border-top: 1px solid var(--rule); margin: 0.4rem 0 1rem; }
  h2 { font-weight: 400; font-size: 1.3rem; margin: 2rem 0 0.6rem; padding-bottom: 0.15rem; border-bottom: 1px dashed var(--rule); }
  code { font-size: 0.85em; }
  /* scene cards: portrait covers (assets/thumbs, captured by tools/thumbs.mjs), title and line below */
  .cards { list-style: none; padding: 0; margin: 0.4rem 0 0; display: grid; gap: 1.6rem 1.1rem;
    grid-template-columns: repeat(auto-fill, minmax(min(200px, 42vw), 1fr)); }
  .card { display: block; color: inherit; text-decoration: none; }
  .card:hover { text-decoration: none; }
  .cover { display: block; width: 100%; height: auto; aspect-ratio: 3 / 4; object-fit: cover; background: #111;
    border: 1px solid var(--rule); border-radius: 3px; transition: border-color 0.15s; }
  .card:hover .cover, .card:focus-visible .cover { border-color: var(--link); }
  .card:focus-visible { outline: none; }
  .card-title { display: block; font-size: 1.15rem; line-height: 1.2; margin-top: 0.55rem; }
  .card:hover .card-title { color: var(--link); }
  .card-meta { display: block; color: var(--muted); font-size: 0.8rem; font-style: italic; margin-top: 0.1rem; }
  .card-desc { display: block; color: var(--muted); font-size: 0.9rem; line-height: 1.38; margin-top: 0.3rem; }
  .scenes { list-style: none; padding: 0; margin: 0; }
  .scenes li { margin: 0.8rem 0; }
  .scene-link { display: flex; align-items: flex-start; gap: 1rem; color: inherit; text-decoration: none; padding: 0.5rem; margin: -0.5rem; border-radius: 4px; transition: background 0.15s; }
  .scene-link:hover { background: color-mix(in srgb, var(--fg) 6%, transparent); text-decoration: none; }
  .scene-link:hover strong { color: var(--link); }
  .thumb { width: 120px; height: 80px; object-fit: cover; border-radius: 3px; flex-shrink: 0; border: 1px solid var(--rule); }
  .scene-text { padding-top: 0.1rem; min-width: 0; }
  .scene-text strong { font-weight: 600; }
  .scene-desc { color: var(--muted); font-size: 0.92rem; }
  .dim { color: var(--muted); font-size: 0.85rem; }
  .about p { margin: 0.5rem 0; }
  .note { font-size: 0.88rem; color: var(--muted); font-style: italic; margin-top: 0.8rem; }
  footer { margin-top: 3rem; font-size: 0.85rem; color: var(--muted); }
  .tabs { display: flex; gap: 1.6rem; margin: 1.8rem 0 0; border-bottom: 1px solid var(--rule); }
  .tab { font: inherit; font-size: 1.15rem; background: none; border: none; border-bottom: 2px solid transparent; margin-bottom: -1px;
    padding: 0 0 .35rem; color: var(--muted); cursor: pointer; text-decoration: none; }
  .tab:hover { color: var(--fg); text-decoration: none; }
  .tab[aria-selected="true"] { color: var(--fg); border-bottom-color: var(--fg); }
  .tab:focus-visible { outline: 2px solid var(--link); outline-offset: 3px; }
  .panel { padding-top: 1rem; }
  .pic-hero { display: block; margin: .4rem 0 1rem; border: 1px solid var(--rule); border-radius: 3px; overflow: hidden; }
  .pic-hero img { display: block; width: 100%; height: auto; }
  .pic-hero:hover { border-color: var(--link); }
  ol.how { padding-left: 1.3rem; margin: .4rem 0; }
  ol.how li { margin: .35rem 0; }
  /* the terminal tab: a recorded scene played as real coloured text */
  .term { margin: .6rem 0 1rem; }
  .term pre { margin: 0 auto; width: max-content; max-width: 100%; overflow: hidden; background: #050506; color: #ccc; padding: .6rem;
    border-radius: 3px; font: min(12px, calc((100vw - 52px) / 50.6)) / 1.2 Menlo, Consolas, "DejaVu Sans Mono", monospace; letter-spacing: 0; }
  .term figcaption, .caption { font-size: .85rem; color: var(--muted); font-style: italic; margin-top: .4rem; text-align: center; }
  pre.cmd { font-size: .78rem; line-height: 1.45; background: color-mix(in srgb, var(--fg) 5%, transparent); padding: .55rem .75rem; border-radius: 3px; overflow-x: auto; margin: .5rem 0; }
  pre.cmd .c { color: var(--muted); }
  .keys { border-collapse: collapse; font-size: .9rem; margin: .5rem 0; }
  .keys td { padding: .15rem .9rem .15rem 0; vertical-align: top; }
  h3 { font-weight: 400; font-style: italic; font-size: 1.1rem; margin: 1.4rem 0 .3rem; }
  .readup { margin: .9rem 0 0; font-size: .95rem; }
  #theme-toggle { font: inherit; color: var(--muted); background: none; border: none; cursor: pointer; padding: 0.2rem 0.4rem; }
  #theme-toggle:hover { color: var(--fg); }
</style>
<script>
(function () {
  var KEY = "curiositas-theme", root = document.documentElement;
  try { var s = localStorage.getItem(KEY); if (s === "light" || s === "dark") root.dataset.theme = s; } catch (_) {}
  root.classList.add("js");
  document.addEventListener("DOMContentLoaded", function () {
    // tabs: #objects, #picture or #terminal opens that tab, anything else the dioramas; the hash keeps it linkable
    var tabs = [].slice.call(document.querySelectorAll(".tab"));
    function show(id) {
      tabs.forEach(function (t) {
        var on = t.getAttribute("aria-controls") === id;
        t.setAttribute("aria-selected", on); t.tabIndex = on ? 0 : -1;
        document.getElementById(t.getAttribute("aria-controls")).hidden = !on;
      });
      if (id === "terminal" && window.termDemo) window.termDemo();
    }
    function fromHash() {
      var id = location.hash.slice(1);
      show(tabs.some(function (t) { return t.getAttribute("aria-controls") === id; }) ? id : "dioramas");
    }
    tabs.forEach(function (t, i) {
      t.addEventListener("click", function (e) { e.preventDefault(); history.replaceState(null, "", "#" + t.getAttribute("aria-controls")); show(t.getAttribute("aria-controls")); });
      t.addEventListener("keydown", function (e) {
        var d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (d) { var n = tabs[(i + d + tabs.length) % tabs.length]; n.click(); n.focus(); }
      });
    });
    if (tabs.length) { fromHash(); addEventListener("hashchange", fromHash); }
    var b = document.getElementById("theme-toggle");
    if (!b) return;
    b.addEventListener("click", function () {
      var next = (root.dataset.theme || (matchMedia("(prefers-color-scheme:dark)").matches ? "dark" : "light")) === "dark" ? "light" : "dark";
      root.dataset.theme = next;
      try { localStorage.setItem(KEY, next); } catch (_) {}
    });
  });
})();
</script>
</head>
<body>
  <header>
    <h1>ASCII Dioramas</h1>
    <button id="theme-toggle" type="button" aria-label="Toggle dark mode" title="Toggle dark mode">&#9680;</button>
  </header>
  <hr>
  <p>Miniature 3D worlds rendered as coloured monospace glyphs with a tilt-shift blur, seen from high above through a long lens.</p>

  <p class="readup"><a href="${base}/how-it-works/">How it works</a>: the rendering and the bits of maths behind it, in plain words.</p>

  <nav class="tabs" role="tablist" aria-label="Sections">
${tabs.map(([id, label], i) => `    <a class="tab" role="tab" id="tab-${id}" href="#${id}" aria-controls="${id}" aria-selected="${i === 0}">${label}</a>`).join('\n')}
  </nav>
  <section class="panel" id="dioramas" role="tabpanel" aria-labelledby="tab-dioramas">
  <ul class="cards">
${items}
  </ul>
  <p class="note">Scenes fill any screen, phone to ultrawide. <kbd>S</kbd> plays each scene's own polyrhythmic music. Space pauses. Add <code>?fox=still</code>, <code>?fox=off</code>, <code>?tilt=off</code>, <code>?title=off</code>, <code>?t=12</code> (frozen at 12&nbsp;s), <code>?q=low</code> (quality: <code>high</code>, <code>mid</code>, <code>low</code>) or <code>?res=phone</code> (also <code>tablet</code>, <code>laptop</code>, <code>desktop</code>, <code>4k</code>, <code>ultrawide</code>, <code>1280x720</code>) to any scene's address.</p>
  </section>
${objects.length ? objectsTab(objects, base) : ''}
${hasPicture ? pictureTab(base) : ''}
${terminalTab(base)}

  <h2>About</h2>
  <div class="about">
    <p>Started in November 2026 as a side project inside
    <a href="https://github.com/sanathNU/Curiositas">Curiositas</a>, after seeing
    ASCII diorama demos circulating online&mdash;in particular the work by
    <a href="https://x.com/HelloVyom/status/2116539949080272964">@HelloVyom</a> and
    <a href="https://x.com/dhruvtwt_/status/2117295437535482001">@dhruvtwt_</a>
    (<a href="https://github.com/JDhruv14/ascii-diorama">repo</a>).</p>
    <p>The terminal mode was inspired by Kailash's
    <a href="https://github.com/kailashsr38/ascii-magic-art">ascii-magic-art</a>: 734 animated ASCII
    pieces, from Hampi at golden hour to working terminal UIs, all playable with
    <code>npx ascii-magic-art</code>. Kailash makes ASCII art for a living at
    <a href="https://www.ascii-magic.com">ASCII Magic</a> and still released the whole library for
    free under MIT. Go and look; there is a lot more there than here.</p>
    <p>Each scene is a short <code>main.js</code> on a shared engine: it shapes the land,
    places instanced grass, flowers, trees and props, and renders them into a half-float
    target. A glyph shader then redraws every cell as a character chosen by surface and
    brightness, and a tilt-shift pass blurs the top and bottom like a miniature photograph.
    The camera sweeps slowly back and forth while a small creature walks through.</p>
  </div>

  <footer>
    <a href="${home}">&larr; Curiositas</a> &middot;
    <a href="https://sanathnu.github.io/TechnicaInsania/">Blog</a> &middot;
    <a href="https://github.com/sanathNU/Curiositas">Source</a>
  </footer>
</body>
</html>`;
}

/** The "Objects" tab: single things on the same engine (engine/objects.js). */
function objectsTab(names, base) {
  return `  <section class="panel" id="objects" role="tabpanel" aria-labelledby="tab-objects">
  <p>One thing at a time in a dark room, on the same engine: the shading is the twelve-character
  ramp <code>.,-~:;=!*#$@</code> from Andy Sloane's <a href="https://www.a1k0n.net/2011/07/20/donut-math.html">donut.c</a>,
  picked per cell by how brightly the surface is lit.</p>
  <ul class="cards">
${cards(names, base)}
  </ul>
  </section>`;
}

/**
 * The "In your terminal" tab: a recorded loop (assets/term/donut.dio.gz, tools/bake.mjs) played as
 * real text in a <pre>, decoded in the page, then how to run any scene in a terminal.
 */
function terminalTab(base) {
  return `  <section class="panel" id="terminal" role="tabpanel" aria-labelledby="tab-terminal">
  <p>Every scene can also run in a terminal, as text. The engine already decides one character and
  one colour for each cell of its grid; in the terminal, those cells are printed instead of drawn.</p>
  <figure class="term">
    <pre id="term-demo" aria-label="The Donut, playing as coloured text">loading the recording…</pre>
    <figcaption>The Donut, recorded at 84 × 42 characters and played here as text. Select it: it is text.</figcaption>
  </figure>
  <h3>Run it</h3>
  <p>From a copy of <a href="https://github.com/sanathNU/Curiositas">the repository</a>, with Node and Google Chrome installed:</p>
  <pre class="cmd">cd projects/ascii-dioramas && npm install
node tools/play.mjs donut --live      <span class="c"># the engine itself, sized to your terminal</span>
node tools/bake.mjs torii             <span class="c"># record a 48 s loop (needs Chrome)</span>
node tools/play.mjs torii             <span class="c"># play the recording (needs only Node)</span>
node tools/play.mjs torii --frame=8   <span class="c"># one still, for a login message</span></pre>
  <table class="keys">
    <tr><td><kbd>←</kbd> <kbd>→</kbd></td><td>orbit</td><td><kbd>↑</kbd> <kbd>↓</kbd></td><td>raise or lower the camera</td></tr>
    <tr><td><kbd>+</kbd> <kbd>−</kbd></td><td>zoom</td><td><kbd>0</kbd></td><td>reset the camera</td></tr>
    <tr><td><kbd>space</kbd></td><td>pause</td><td><kbd>t</kbd></td><td>tilt fade on or off</td></tr>
  </table>
  <p class="note">Live mode runs the scene in a hidden copy of Chrome and prints each frame as it comes, at
  24 frames a second in 24-bit colour. A terminal can't blur characters, so the tilt-shift becomes a fade
  toward the background above and below the focus band. Inspired by Kailash's
  <a href="https://github.com/kailashsr38/ascii-magic-art">ascii-magic-art</a>; see About below.</p>
  </section>
  <script>
  // Plays assets/term/donut.dio.gz: a JSON header line, then each frame's cells (glyph, ink rgb,
  // background rgb: 7 bytes) XORed with the frame before, gzipped. Loaded on first view of the tab.
  window.termDemo = function () {
    window.termDemo = null;
    var pre = document.getElementById("term-demo");
    if (!window.DecompressionStream) { pre.textContent = "(this browser can't unpack the recording)"; return; }
    fetch("${base}/assets/term/donut.dio.gz").then(function (r) {
      return new Response(r.body.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
    }).then(function (ab) {
      var b = new Uint8Array(ab), nl = b.indexOf(10), h = JSON.parse(new TextDecoder().decode(b.subarray(0, nl)));
      var size = h.cols * h.rows * 7, glyph = Array.from(h.glyphs), frames = [];
      for (var i = 0; i < h.frames; i++) {
        var f = b.subarray(nl + 1 + i * size, nl + 1 + (i + 1) * size);
        if (i) for (var k = 0; k < size; k++) f[k] ^= frames[i - 1][k];
        frames.push(f);
      }
      var hex = function (r, g, b) { return "#" + ((1 << 24) | (r << 16) | (g << 8) | b).toString(16).slice(1); };
      var esc = { "&": "&amp;", "<": "&lt;", ">": "&gt;" };
      function html(c) {
        var out = "";
        for (var y = 0; y < h.rows; y++) {
          var run = "", key = "";
          for (var x = 0; x < h.cols; x++) {
            var o = (y * h.cols + x) * 7, ch = glyph[c[o]] || " ";
            var k2 = (ch === " " ? "" : hex(c[o + 1], c[o + 2], c[o + 3])) + "/" + hex(c[o + 4], c[o + 5], c[o + 6]);
            if (k2 !== key) {
              if (run) out += run + "</span>";
              var p = k2.split("/");
              run = '<span style="background:' + p[1] + (p[0] ? ";color:" + p[0] : "") + '">'; key = k2;
            }
            run += esc[ch] || ch;
          }
          out += run + "</span>\\n";
        }
        return out;
      }
      var still = matchMedia("(prefers-reduced-motion: reduce)").matches, i = 0, visible = true;
      pre.innerHTML = html(frames[0]);
      if (still) return;
      if (window.IntersectionObserver) new IntersectionObserver(function (es) { visible = es[0].isIntersecting; }).observe(pre);
      setInterval(function () {
        if (!visible || pre.closest("[hidden]") || document.hidden) return;
        i = (i + 1) % frames.length; pre.innerHTML = html(frames[i]);
      }, 1000 / h.fps);
    }).catch(function () { pre.textContent = "(the recording didn't load)"; });
  };
  </script>`;
}

/** The "Any picture" tab: the same engine drawing a photograph, with optional depth. */
function pictureTab(base) {
  return `  <section class="panel" id="picture" role="tabpanel" aria-labelledby="tab-picture">
  <p>The same engine, pointed at a photograph instead of a 3D scene. Each pixel is sorted into a
  surface (sky, water, foliage, stone, wall, warm colours) from its colour and texture, then redrawn
  as glyphs with the same tilt-shift lens.</p>
  <a class="pic-hero" href="${base}/picture/"><img src="${base}/assets/thumbs/picture-wide.jpg" alt="The Venice test photo drawn as glyphs" loading="lazy"></a>
  <ol class="how">
    <li><a href="${base}/picture/">Open it</a> with the test photo, a Venice waterfront at sunset, which comes with a depth map: the picture sways gently in 3D and the blur follows real distance.</li>
    <li>Use <em>Choose image</em> in its corner, or drop an image file on the page, to see your own picture as glyphs. It is read on your device; nothing is uploaded.</li>
    <li>Click <em>Add depth</em> to estimate its depth with Depth Anything V2, run in your browser. The model is about 50&nbsp;MB, downloaded once; after that each picture takes a fraction of a second on a GPU, a few seconds without one.</li>
  </ol>
  <p class="note">Flags: <code>?img=&lt;url&gt;</code> loads another picture, <code>?depth=auto</code> estimates depth on load, <code>?depth=off</code> shows it flat, <code>?view=classes</code> shows the surfaces it guessed.</p>
  </section>`;
}
