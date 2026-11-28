#!/usr/bin/env node
// Play a baked scene (tools/bake.mjs) in the terminal, in 24-bit colour. Any key stops it.
//
//   node tools/play.mjs torii                 # baked/torii.dio.gz, looping
//   node tools/play.mjs baked/torii.dio.gz --tilt=off --speed=2
//   node tools/play.mjs torii --frame=8       # print the still at 8 s and exit (for a MOTD)
//   node tools/play.mjs torii --seconds=5     # stop on its own
//
// A frame larger than the terminal is cropped around the focus band; a smaller one is centred.
// Tilt-shift can't blur characters, so outside the focus band each glyph's ink fades toward its
// background colour instead (--tilt=off keeps every row sharp). NO_COLOR, or output that isn't a
// terminal, prints one still frame without colour codes.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const opt = Object.fromEntries(args.filter(a => a.startsWith('--')).map(a => { const [k, v = ''] = a.slice(2).split('='); return [k, v]; }));
const name = args.find(a => !a.startsWith('--'));
if (!name) { console.error('usage: node tools/play.mjs <scene | file.dio.gz> [--tilt=off] [--speed=1] [--seconds=N] [--frame[=t]]'); process.exit(1); }
const file = fs.existsSync(name) ? name : path.join(root, 'baked', `${name}.dio.gz`);
if (!fs.existsSync(file)) { console.error(`no bake at ${path.relative(process.cwd(), file)}: run  node tools/bake.mjs ${name}`); process.exit(1); }

// File (tools/bake.mjs): a JSON header line, then each frame's cells XORed with the frame before.
const data = zlib.gunzipSync(fs.readFileSync(file)), nl = data.indexOf(10);
const bake = JSON.parse(data.subarray(0, nl).toString());
const { cols, rows, fps, glyphs, tilt, frames: n } = bake, size = cols * rows * 7;
const frames = [];
for (let i = 0; i < n; i++) {
  const f = data.subarray(nl + 1 + i * size, nl + 1 + (i + 1) * size);
  if (i) for (let k = 0; k < size; k++) f[k] ^= frames[i - 1][k];
  frames.push(f);
}
const glyph = [...glyphs];
const color = !process.env.NO_COLOR && process.stdout.isTTY;
const live = process.stdout.isTTY && !('frame' in opt);
const speed = +(opt.speed || 1);

/** Per baked row: how far toward its background each glyph's ink fades (0 in the focus band). */
const fade = Array.from({ length: rows }, (_, y) => {
  if (opt.tilt === 'off') return 0;
  const d = Math.abs(1 - (y + .5) / rows - tilt.focus), k = Math.min(1, Math.max(0, (d - tilt.start) / (tilt.end - tilt.start)));
  return .85 * Math.pow(k * k * (3 - 2 * k), 1.6);
});

/** One frame as a string: rows of glyphs with colour codes only where the colour changes. */
function render(i, termCols, termRows) {
  const w = Math.min(cols, termCols), h = Math.min(rows, termRows);
  const x0 = Math.floor((cols - w) / 2), focusRow = (1 - tilt.focus) * rows;
  const y0 = Math.round(Math.min(rows - h, Math.max(0, focusRow - h / 2)));
  const padX = Math.floor((termCols - w) / 2), padY = live ? Math.floor((termRows - h) / 2) : 0;
  const c = frames[i], out = [];
  for (let y = y0; y < y0 + h; y++) {
    let line = live ? `\x1b[${padY + y - y0 + 1};${padX + 1}H` : '', fg = '', bg = '';
    const f = fade[y];
    for (let x = x0; x < x0 + w; x++) {
      const o = (y * cols + x) * 7;
      if (color) {
        const b = `${c[o + 4]};${c[o + 5]};${c[o + 6]}`;
        const k = `${Math.round(c[o + 1] + (c[o + 4] - c[o + 1]) * f)};${Math.round(c[o + 2] + (c[o + 5] - c[o + 2]) * f)};${Math.round(c[o + 3] + (c[o + 6] - c[o + 3]) * f)}`;
        if (b !== bg) { line += `\x1b[48;2;${b}m`; bg = b; }
        if (k !== fg) { line += `\x1b[38;2;${k}m`; fg = k; }
      }
      line += glyph[c[o]] ?? ' ';
    }
    out.push(line + (color ? '\x1b[0m' : ''));
  }
  return out.join(live ? '' : '\n');
}

if (!live) {
  const t = parseFloat(opt.frame) || 0;
  process.stdout.write(render(Math.round(t * fps) % n, process.stdout.columns || cols, process.stdout.rows ? process.stdout.rows - 1 : rows) + '\n');
  process.exit(0);
}

const out = process.stdout;
let stopped = false;
const stop = () => {
  if (stopped) return; stopped = true;
  out.write('\x1b[0m\x1b[?25h\x1b[?1049l');
  process.exit(0);
};
out.write('\x1b[?1049h\x1b[?25l\x1b[2J');
out.on('resize', () => out.write('\x1b[0m\x1b[2J'));
process.on('SIGINT', stop); process.on('SIGTERM', stop);
if (process.stdin.isTTY) { process.stdin.setRawMode(true); process.stdin.resume(); process.stdin.on('data', stop); }

const start = performance.now(), limit = opt.seconds ? +opt.seconds * 1000 : Infinity;
let shown = -1;
setInterval(() => {
  const ms = performance.now() - start;
  if (ms > limit) return stop();
  const i = Math.floor(ms / 1000 * fps * speed) % n;
  if (i === shown) return;
  shown = i;
  out.write(render(i, out.columns, out.rows));
}, 1000 / (fps * speed) / 2);
