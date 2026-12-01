#!/usr/bin/env node
// Play a scene in the terminal, in 24-bit colour: a bake (tools/bake.mjs), or the engine live.
//
//   node tools/play.mjs torii                 # baked/torii.dio.gz, looping; any key stops it
//   node tools/play.mjs torii --live          # the engine itself, sized to the terminal, with keys
//   node tools/play.mjs baked/torii.dio.gz --tilt=off --speed=2
//   node tools/play.mjs torii --frame=8       # print the baked still at 8 s and exit (for a MOTD)
//   node tools/play.mjs torii --seconds=5     # stop on its own
//
// Live runs the scene in headless Chrome (tools/scene.mjs) and draws each frame's glyph cells as
// it comes: ←→ orbit, ↑↓ raise or lower the camera, + − zoom, 0 reset, space pause, t tilt fade,
// q quit. The grid follows the terminal's size. --fps=24 (live default), --q=mid for slow machines.
//
// A frame larger than the terminal is cropped around the focus band; a smaller one is centred.
// Tilt-shift can't blur characters, so outside the focus band each glyph's ink fades toward its
// background colour instead (--tilt=off keeps every row sharp). NO_COLOR, or output that isn't a
// terminal, prints one still frame without colour codes.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { once } from 'node:events';
import { root, openScene } from './scene.mjs';

const args = process.argv.slice(2);
const opt = Object.fromEntries(args.filter(a => a.startsWith('--')).map(a => { const [k, v = ''] = a.slice(2).split('='); return [k, v]; }));
const name = args.find(a => !a.startsWith('--'));
if (!name) { console.error('usage: node tools/play.mjs <scene | file.dio.gz> [--live] [--tilt=off] [--speed=1] [--seconds=N] [--frame[=t]]'); process.exit(1); }
const out = process.stdout;
const color = !process.env.NO_COLOR && out.isTTY;
const animate = out.isTTY && !('frame' in opt);
const limit = opt.seconds ? +opt.seconds * 1000 : Infinity;

/** Per row: how far toward its background each glyph's ink fades (0 in the focus band). */
function fadeRows(rows, tilt, on) {
  return Array.from({ length: rows }, (_, y) => {
    if (!on) return 0;
    const d = Math.abs(1 - (y + .5) / rows - tilt.focus), k = Math.min(1, Math.max(0, (d - tilt.start) / (tilt.end - tilt.start)));
    return .85 * Math.pow(k * k * (3 - 2 * k), 1.6);
  });
}

/**
 * Cells (7 bytes each: glyph, ink rgb, background rgb) as terminal text, cropped or centred into
 * termCols × termRows. Colours keep 6 bits a channel (no visible banding) so neighbouring cells
 * share codes more often, and a code is written only where the colour changes; a blank cell has no
 * ink, so it never needs one. About half the bytes of writing every colour exactly.
 */
function render(c, { cols, rows, glyph, tilt, fade }, termCols, termRows) {
  const w = Math.min(cols, termCols), h = Math.min(rows, termRows);
  const x0 = Math.floor((cols - w) / 2);
  const y0 = Math.round(Math.min(rows - h, Math.max(0, (1 - tilt.focus) * rows - h / 2)));
  const padX = Math.floor((termCols - w) / 2), padY = animate ? Math.floor((termRows - h) / 2) : 0;
  const lines = [];
  for (let y = y0; y < y0 + h; y++) {
    let line = animate ? `\x1b[${padY + y - y0 + 1};${padX + 1}H` : '', fg = '', bg = '';
    const f = fade[y];
    for (let x = x0; x < x0 + w; x++) {
      const o = (y * cols + x) * 7;
      const ch = glyph[c[o]] ?? ' ';
      if (color) {
        const b = `${c[o + 4] & 0xfc};${c[o + 5] & 0xfc};${c[o + 6] & 0xfc}`;
        if (b !== bg) { line += `\x1b[48;2;${b}m`; bg = b; }
        if (ch !== ' ') {
          const k = `${ink(c[o + 1], c[o + 4], f)};${ink(c[o + 2], c[o + 5], f)};${ink(c[o + 3], c[o + 6], f)}`;
          if (k !== fg) { line += `\x1b[38;2;${k}m`; fg = k; }
        }
      }
      line += ch;
    }
    lines.push(line + (color ? '\x1b[0m' : ''));
  }
  return lines.join(animate ? '' : '\n');
}

const ink = (fg, bg, f) => Math.round(fg + (bg - fg) * f) & 0xfc;

/**
 * Alternate screen, hidden cursor, raw keys; `onKey(str)` for each key press. Returns restore().
 * Auto-wrap is off while playing: a line drawn for a wider terminal than the one it lands in
 * (a pane split mid-frame) is clipped at the edge instead of spilling onto the rows below.
 */
function takeTerminal(onKey) {
  out.write('\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[2J');
  if (process.stdin.isTTY) { process.stdin.setRawMode(true); process.stdin.resume(); process.stdin.on('data', (d) => onKey(d.toString())); }
  return () => { out.write('\x1b[0m\x1b[?7h\x1b[?25h\x1b[?1049l'); process.stdin.setRawMode?.(false); process.stdin.pause(); };
}

/**
 * Draw one frame as a synchronized update (terminals that support it show it all at once, others
 * ignore the codes), then wait until the terminal has taken it. Without the wait, a terminal slower
 * than the frame rate queues frames, lags behind the keys, and draws stale sizes after a resize.
 */
async function paint(s) {
  if (!out.write(`\x1b[?2026h${s}\x1b[?2026l`)) await once(out, 'drain');
}

if ('live' in opt) await playLive(name);
else playFile(name);

// ---- a bake ----

function playFile(name) {
  const file = fs.existsSync(name) ? name : path.join(root, 'baked', `${name}.dio.gz`);
  if (!fs.existsSync(file)) { console.error(`no bake at ${path.relative(process.cwd(), file)}: run  node tools/bake.mjs ${name}  (or play it --live)`); process.exit(1); }
  // File (tools/bake.mjs): a JSON header line, then each frame's cells XORed with the frame before.
  const data = zlib.gunzipSync(fs.readFileSync(file)), nl = data.indexOf(10);
  const bake = JSON.parse(data.subarray(0, nl).toString());
  const { cols, rows, fps, tilt, frames: n } = bake, size = cols * rows * 7;
  const frames = [];
  for (let i = 0; i < n; i++) {
    const f = data.subarray(nl + 1 + i * size, nl + 1 + (i + 1) * size);
    if (i) for (let k = 0; k < size; k++) f[k] ^= frames[i - 1][k];
    frames.push(f);
  }
  const grid = { cols, rows, tilt, glyph: [...bake.glyphs], fade: fadeRows(rows, tilt, opt.tilt !== 'off') };

  if (!animate) {
    const t = parseFloat(opt.frame) || 0;
    out.write(render(frames[Math.round(t * fps) % n], grid, out.columns || cols, out.rows ? out.rows - 1 : rows) + '\n');
    process.exit(0);
  }
  const restore = takeTerminal(() => stop());
  const stop = () => { restore(); process.exit(0); };
  process.on('SIGINT', stop); process.on('SIGTERM', stop);
  let shown = -1, busy = false;
  out.on('resize', () => { out.write('\x1b[0m\x1b[2J'); shown = -1; });
  const speed = +(opt.speed || 1), start = performance.now();
  setInterval(async () => {
    const ms = performance.now() - start;
    if (ms > limit) return stop();
    const i = Math.floor(ms / 1000 * fps * speed) % n;
    if (i === shown || busy) return; // a slow terminal skips frames rather than queueing them
    shown = i; busy = true;
    await paint(render(frames[i], grid, out.columns, out.rows));
    busy = false;
  }, 1000 / (fps * speed) / 2);
}

// ---- live ----

async function playLive(scene) {
  if (!out.isTTY) { console.error('--live needs a terminal'); process.exit(1); }
  const fps = +(opt.fps || 24), speed = +(opt.speed || 1);
  // A frame shaped like the terminal (cells are 1:2, so rows count double), one row kept for status.
  const size = () => {
    const cols = Math.max(20, out.columns || 80), rows = Math.max(12, (out.rows || 25) - 1);
    return { cols, res: `1920x${Math.min(9999, Math.round(1920 * 2 * rows / cols))}` };
  };
  out.write(`starting ${scene} in headless Chrome…\n`);
  const first = size();
  const { page, info, close } = await openScene(scene, { ...first, q: opt.q, base: opt.base, port: 5178, chromePort: 9335 });

  const ui = { paused: false, tilt: opt.tilt !== 'off', dirty: true, resized: false, quit: false };
  const grid = { cols: info.cols, rows: info.rows, tilt: info.tilt, glyph: [...info.glyphs], fade: fadeRows(info.rows, info.tilt, ui.tilt) };
  const orbit = (yaw, el, zoom) => { page.evaluate(`dioBake.orbit(${yaw}, ${el}, ${zoom})`).catch(() => {}); ui.dirty = true; };
  const KEYS = {
    '\x1b[D': () => orbit(-6, 0, 1), '\x1b[C': () => orbit(6, 0, 1), '\x1b[A': () => orbit(0, 4, 1), '\x1b[B': () => orbit(0, -4, 1),
    '+': () => orbit(0, 0, .9), '=': () => orbit(0, 0, .9), '-': () => orbit(0, 0, 1.1), '0': () => orbit(0, 0, 0),
    ' ': () => { ui.paused = !ui.paused; }, t: () => { ui.tilt = !ui.tilt; grid.fade = fadeRows(grid.rows, grid.tilt, ui.tilt); },
    q: () => { ui.quit = true; }, '\x1b': () => { ui.quit = true; }, '\x03': () => { ui.quit = true; },
  };
  const restore = takeTerminal((k) => { (KEYS[k] ?? KEYS[k.toLowerCase()])?.(); ui.dirty = true; });
  process.on('SIGINT', () => { ui.quit = true; }); process.on('SIGTERM', () => { ui.quit = true; });
  out.on('resize', () => { ui.resized = true; });

  const status = (shown) => {
    const text = ` ${scene} · ${shown} fps${ui.paused ? ' · paused' : ''} · ←→↑↓ orbit  + − zoom  0 reset  space pause  t tilt ${ui.tilt ? 'on' : 'off'}  q quit `;
    return `\x1b[${out.rows};1H\x1b[0m\x1b[2K\x1b[2m${text.slice(0, out.columns)}\x1b[0m`;
  };
  const start = performance.now();
  let t = 0, last = start, count = 0, shown = 0, tick = start;
  try {
    while (!ui.quit && performance.now() - start < limit) {
      const now = performance.now();
      if (ui.resized) {
        ui.resized = false;
        const s = size(), g = await page.evaluate(`dioBake.resize(${s.cols}, ${s.res.replace('x', ', ')})`);
        Object.assign(grid, g, { fade: fadeRows(g.rows, grid.tilt, ui.tilt) });
        out.write('\x1b[0m\x1b[2J');
      }
      const dt = ui.paused ? 0 : (now - last) / 1000 * speed;
      last = now; t += dt;
      if (ui.paused && !ui.dirty) { await new Promise(r => setTimeout(r, 30)); continue; }
      ui.dirty = false;
      const cells = Buffer.from(await page.evaluate(`dioBake.frame(${t}, ${Math.min(.1, dt)})`), 'base64');
      if (cells.length === grid.cols * grid.rows * 7 && !ui.resized) await paint(render(cells, grid, out.columns, out.rows - 1) + status(shown));
      count++;
      if (now - tick > 1000) { shown = Math.round(count * 1000 / (now - tick)); count = 0; tick = now; }
      const wait = 1000 / fps - (performance.now() - now);
      if (wait > 0) await new Promise(r => setTimeout(r, wait));
    }
  } finally {
    restore();
    await close();
    process.exit(0);
  }
}
