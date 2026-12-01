// Single objects: the diorama engine pointed at one thing in a dark room, on a slow turntable.
// Same render, glyph and tilt-shift passes; only the defaults change (a closer camera, a dark
// backdrop that draws no glyphs, a softer focus band). Scenes: scenes/donut, scenes/teapot.
import { runDiorama } from './run.js';
import { g } from './glyphs.js';

/**
 * The shading ramp of Andy Sloane's donut.c (2006), dark to light: twelve characters ordered by how
 * much of the cell they fill, so a lit surface reads as shading from a distance.
 */
export const SHADE = '.,-~:;=!*#$@';

/** GLSL for glyph rules: set `gl` from SHADE by luminance L (times `k`, so dim scenes still reach '@'). */
export const shadeGLSL = (k = 1.2) =>
  `{ const float SH[12] = float[12](${[...SHADE].map(c => g(c)).join(',')}); gl = SH[int(clamp(L*${k.toFixed(3)}*12.,0.,11.))]; }`;

/**
 * Run an object scene. Takes everything runDiorama takes; `camera`, `glyphs`, `tilt` and `light`
 * are merged over object defaults. Composed square (1080×1080) with 7.2 × 14.4 px glyph cells.
 */
export function runObject({ size = [1080, 1080], grid = [150, 75], camera = {}, glyphs = {}, tilt = {}, light, ...cfg }) {
  return runDiorama({
    sky: '#050506', ...cfg, size, grid,
    light: light ?? { sun: { color: '#fff1dc', intensity: 3.2, position: [14, 22, 12], target: [0, 0, 0] }, sky: ['#9fb4d8', '#201810', .9] },
    camera: { target: [0, 0, 0], radius: 25, elevation: 24, yaw: 12, dolly: 1.5, wobble: 2, ...camera },
    glyphs: { saturation: 1.25, gain: 1.3, bg: .1, ...glyphs },
    tilt: { focus: .5, start: .3, end: .72, maxR: 18, ...tilt },
  });
}
