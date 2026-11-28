#!/usr/bin/env node
// Bake a scene into text frames for the terminal: renders it in headless Chrome (tools/cdp.mjs) with
// ?bake=<cols>, reads every frame's glyph cells back (engine/bake.js), and writes one loop to
// baked/<scene>.dio.gz. Play it with tools/play.mjs.
//
//   node tools/bake.mjs torii                       # 160 columns, 16:9, 12 fps, one 48 s loop
//   node tools/bake.mjs harbour --cols=120 --res=1440x1440 --fps=15 --seconds=12
//
// Starts its own dev server unless --base=<url> points at a running one.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { launch, sleep, waitFor } from './cdp.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const opt = Object.fromEntries(args.filter(a => a.startsWith('--')).map(a => a.slice(2).split('=')));
const scene = args.find(a => !a.startsWith('--'));
if (!scene) { console.error('usage: node tools/bake.mjs <scene> [--cols=160] [--res=1920x1080] [--fps=12] [--seconds=<loop>] [--q=high] [--base=url]'); process.exit(1); }
const cols = +(opt.cols ?? 160), res = opt.res ?? '1920x1080', fps = +(opt.fps ?? 12), q = opt.q ?? 'high';

/** Use the server at --base, or start serve.mjs on a spare port for the length of the bake. */
async function server() {
  if (opt.base) return { base: opt.base, stop: () => {} };
  const port = 5179, proc = spawn(process.execPath, [path.join(root, 'serve.mjs'), String(port)], { cwd: root, stdio: 'ignore' });
  const base = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 50; i++) { try { await fetch(base); return { base, stop: () => proc.kill() }; } catch { await sleep(100); } }
  proc.kill(); throw new Error('dev server did not start');
}

const srv = await server();
const page = await launch();
try {
  await page.send('Page.navigate', { url: `${srv.base}/${scene}/?bake=${cols}&res=${res}&q=${q}&ui=off&title=off&sound=off` });
  if (!await waitFor(page, '!!window.dioBake', 60000)) throw new Error(`${scene}: page never got ready (is it a scene?)`);
  const info = await page.evaluate('dioBake.info()');
  const seconds = +(opt.seconds ?? info.loop), n = Math.round(seconds * fps), frames = [];
  await page.evaluate('dioBake.frame(0, 0)'); await sleep(1000); // textures and mips settle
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
  await page.close();
  srv.stop();
}
