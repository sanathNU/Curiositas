// Terminal bake: read the glyph pass back as text cells, for tools/bake.mjs and tools/play.mjs.
//
// The cell step already decides one glyph and one colour per cell (glyphs.js), into a cols×rows
// float target. That target *is* a text frame; this module only copies it to the CPU. Nothing here
// runs unless the page was opened with ?bake=<cols>.
import { GLYPHS } from './glyphs.js';

// Terminal stand-ins for glyphs drawn specially in the atlas.
const TERM = { '—': '─' };
export const TERM_GLYPHS = [...GLYPHS].map(c => TERM[c] ?? c).join('');

/** Glyph grid for a terminal of `cols` columns: rows follow the frame's shape and the cell's 1:2 shape. */
export function bakeGrid(cols, [w, h], [cellW, cellH]) {
  return { cols, rows: Math.max(4, Math.round(cols * (h / w) * (cellW / cellH))) };
}

/**
 * window.dioBake for the headless baker.
 *   info()          grid size, glyph table, loop length, tilt band
 *   frame(t, dt)    draws the frame at t and returns its cells, base64 of 7 bytes per cell, rows top
 *                   to bottom: glyph index, ink rgb, background rgb
 * The background is the cell's colour scaled by its background strength, which is what the screen
 * step shows between glyphs (there it is a blurred copy of the render; per cell, the colour is close).
 */
export function bakeApi({ renderer, cells, draw, grid, glyphs = {}, tilt = {}, loop }) {
  const gain = glyphs.gain ?? 1.36, lift = glyphs.lift ?? .012;
  const { focus = .44, start = .27, end = .6 } = tilt;
  const u8 = (v) => Math.max(0, Math.min(255, Math.round(v * 255)));
  return {
    info: () => ({ ...grid(), glyphs: TERM_GLYPHS, loop, tilt: { focus, start, end } }),
    frame(t, dt) {
      draw(t, dt);
      const { cols, rows } = grid(), px = new Float32Array(cols * rows * 4), out = new Uint8Array(cols * rows * 7);
      renderer.readRenderTargetPixels(cells, 0, 0, cols, rows, px);
      for (let y = 0; y < rows; y++) for (let x = 0; x < cols; x++) {
        const i = ((rows - 1 - y) * cols + x) * 4, o = (y * cols + x) * 7; // GL rows run bottom-up
        const a = px[i + 3], gl = Math.floor(a), bgK = a - gl;
        out[o] = gl;
        for (let c = 0; c < 3; c++) {
          out[o + 1 + c] = u8(px[i + c]);
          out[o + 4 + c] = u8((px[i + c] - lift) / gain * bgK);
        }
      }
      let s = '';
      for (let i = 0; i < out.length; i += 0x8000) s += String.fromCharCode(...out.subarray(i, i + 0x8000));
      return btoa(s);
    },
  };
}
