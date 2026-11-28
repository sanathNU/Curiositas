#!/usr/bin/env node
// Bake a scene into text frames for the terminal: renders it in headless Chrome with ?bake=<cols>
// (tools/scene.mjs), reads every frame's glyph cells back (engine/bake.js), and writes one loop to
// baked/<scene>.dio.gz. Play it with tools/play.mjs.
//
//   node tools/bake.mjs torii                       # 160 columns, 16:9, 12 fps, one 48 s loop
//   node tools/bake.mjs harbour --cols=120 --res=1440x1440 --fps=15 --seconds=12
//
// Starts its own dev server unless --base=<url> points at a running one.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { root, openScene } from './scene.mjs';

const args = process.argv.slice(2);
const opt = Object.fromEntries(args.filter(a => a.startsWith('--')).map(a => a.slice(2).split('=')));
const scene = args.find(a => !a.startsWith('--'));
if (!scene) { console.error('usage: node tools/bake.mjs <scene> [--cols=160] [--res=1920x1080] [--fps=12] [--seconds=<loop>] [--q=high] [--base=url]'); process.exit(1); }
const fps = +(opt.fps ?? 12);

const { page, info, close } = await openScene(scene, { cols: +(opt.cols ?? 160), res: opt.res ?? '1920x1080', q: opt.q, base: opt.base });
try {
  const seconds = +(opt.seconds ?? info.loop), n = Math.round(seconds * fps), frames = [];
  const t0 = performance.now();
  for (let i = 0; i < n; i++) {
    frames.push(await page.evaluate(`dioBake.frame(${i / fps}, ${i ? 1 / fps : 0})`));
    process.stdout.write(`\r  ${scene}: frame ${i + 1}/${n}  ${info.cols}×${info.rows} cells`);
  }
  const out = path.join(root, 'baked', `${scene}.dio.gz`);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  // File: a JSON header line, then every frame's cells, each XORed with the frame before it.
  // Most cells barely change between frames, so the XOR is mostly zeros and gzips small.
  const raw = frames.map(f => Buffer.from(f, 'base64'));
  const delta = raw.map((f, i) => (i ? f.map((b, k) => b ^ raw[i - 1][k]) : f));
  const header = Buffer.from(JSON.stringify({ v: 2, scene, fps, seconds, ...info, frames: n }) + '\n');
  fs.writeFileSync(out, zlib.gzipSync(Buffer.concat([header, ...delta]), { level: 9 }));
  console.log(`\n  ${path.relative(root, out)}: ${(fs.statSync(out).size / 1e6).toFixed(1)} MB, baked in ${((performance.now() - t0) / 1000).toFixed(1)} s`);
} finally {
  await close();
}
