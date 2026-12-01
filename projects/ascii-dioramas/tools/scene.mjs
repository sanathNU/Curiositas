// Open a scene in headless Chrome with ?bake, for tools/bake.mjs and tools/play.mjs --live.
import { spawn } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { launch, sleep, waitFor } from './cdp.mjs';

export const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');

/** The dev server at `base`, or serve.mjs started on `port` until stop(). */
export async function devServer(base, port = 5179) {
  if (base) return { base, stop: () => {} };
  const proc = spawn(process.execPath, [path.join(root, 'serve.mjs'), String(port)], { cwd: root, stdio: 'ignore' });
  const url = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 50; i++) { try { await fetch(url); return { base: url, stop: () => proc.kill() }; } catch { await sleep(100); } }
  proc.kill(); throw new Error('dev server did not start');
}

/**
 * Load `scene` with a glyph grid `cols` wide for a `res` ("WxH") frame. Returns the page
 * (cdp.mjs) with window.dioBake ready, its info(), and close() for page and server together.
 */
export async function openScene(scene, { cols, res, q = 'high', base, port, chromePort } = {}) {
  const srv = await devServer(base, port);
  let page;
  try {
    page = await launch({ port: chromePort });
    await page.send('Page.navigate', { url: `${srv.base}/${scene}/?bake=${cols}&res=${res}&q=${q}&ui=off&title=off&sound=off` });
    if (!await waitFor(page, '!!window.dioBake', 60000)) throw new Error(`${scene}: page never got ready (is it a scene?)`);
    const info = await page.evaluate('dioBake.info()');
    await page.evaluate('dioBake.frame(0, 0)'); await sleep(800); // textures and mips settle
    return { page, info, close: async () => { await page.close(); srv.stop(); } };
  } catch (e) { await page?.close(); srv.stop(); throw e; }
}
