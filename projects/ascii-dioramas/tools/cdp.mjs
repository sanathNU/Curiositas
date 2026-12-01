// Headless Chrome over the DevTools protocol, with no npm dependencies. Shared by thumbs.mjs and bake.mjs.
// CHROME=/path/to/chrome overrides the browser (default: Google Chrome on macOS).
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const sleep = (ms) => new Promise(r => setTimeout(r, ms));

/**
 * Start headless Chrome and open one page. Returns { send(method, params), evaluate(expr), close() };
 * `close` also stops Chrome and removes its temporary profile.
 */
export async function launch({ size = { width: 600, height: 800 }, port = 9333 } = {}) {
  const chrome = process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'dio-chrome-'));
  const proc = spawn(chrome, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
    '--no-first-run', '--hide-scrollbars', `--window-size=${size.width},${size.height}`, 'about:blank'], { stdio: 'ignore' });
  const stop = async () => { proc.kill(); await sleep(300); fs.rmSync(profile, { recursive: true, force: true }); };
  try {
    const { send, ws } = await connect(port);
    const evaluate = async (expression) => {
      const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    };
    return { send, evaluate, close: async () => { ws.close(); await stop(); } };
  } catch (e) { await stop(); throw e; }
}

/** Minimal DevTools client: send(method, params) resolves with the result. */
async function connect(port) {
  for (let i = 0; i < 50; i++) {
    try {
      const page = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json();
      const ws = new WebSocket(page.webSocketDebuggerUrl);
      await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
      let id = 0; const waiting = new Map();
      ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); } };
      const send = (method, params = {}) => new Promise((res, rej) => {
        const n = ++id; waiting.set(n, (m) => (m.error ? rej(new Error(m.error.message)) : res(m.result)));
        ws.send(JSON.stringify({ id: n, method, params }));
      });
      return { send, ws };
    } catch { await sleep(200); }
  }
  throw new Error('Chrome did not start');
}

/** Poll `expression` in the page until it is truthy (every 200 ms, up to `ms`). */
export async function waitFor(page, expression, ms = 30000) {
  for (let t = 0; t < ms; t += 200) {
    if (await page.evaluate(expression)) return true;
    await sleep(200);
  }
  return false;
}
