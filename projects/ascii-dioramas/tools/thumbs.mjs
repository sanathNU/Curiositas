#!/usr/bin/env node
// Capture homepage thumbnails: each scene frozen at t = 8 s, title and menu hidden, in a portrait
// 3:4 window, saved as assets/thumbs/<scene>.jpg. Drives headless Chrome (tools/cdp.mjs).
// Needs the dev server running.
//
//   node serve.mjs 5175 &
//   node tools/thumbs.mjs [http://127.0.0.1:5175] [scene ...]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep, waitFor } from './cdp.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const base = /^https?:/.test(args[0] ?? '') ? args.shift() : 'http://127.0.0.1:5175';
const SIZE = { width: 600, height: 800 };

const scenes = args.length ? args : fs.readdirSync(path.join(root, 'scenes'))
  .filter(d => d !== 'picture' && fs.existsSync(path.join(root, 'scenes', d, 'main.js'))).sort();

const page = await launch({ size: SIZE });
try {
  await page.send('Page.enable');
  await page.send('Emulation.setDeviceMetricsOverride', { ...SIZE, deviceScaleFactor: 1, mobile: false });
  for (const name of scenes) {
    await page.send('Page.navigate', { url: `${base}/${name}/?t=8&ui=off&title=off&sound=off&q=high` });
    if (!await waitFor(page, "document.querySelector('canvas')?.dataset.layout ?? ''")) { console.log(`  ${name}: timed out`); continue; }
    await sleep(1500); // first frame, mip uploads
    const { data } = await page.send('Page.captureScreenshot', { format: 'jpeg', quality: 84 });
    const out = path.join(root, 'assets', 'thumbs', `${name}.jpg`);
    fs.writeFileSync(out, Buffer.from(data, 'base64'));
    console.log(`  ${name}: ${path.relative(root, out)}`);
  }
} finally {
  await page.close();
}
