# ASCII Dioramas

Miniature 3D worlds rendered as coloured monospace glyphs with a tilt-shift blur,
seen from high above through a long lens. Every scene is a short `main.js` on a
shared engine: it shapes the land, places instanced grass, flowers, trees and
props, and hands the rest to the engine, which renders the scene into a small
half-float target (a few texels per glyph cell, since each glyph only shows its
cell's average) and runs two post passes:

1. **Glyph pass**: each grid cell becomes one character, chosen by the surface
   it shows (its *class*), its brightness and the direction of any edge, and
   coloured from the render. That choice is made once per cell, into a
   cols×rows target; the screen pass then only stamps glyphs from the atlas.
   The cell background is a dim copy of the render, so gaps between glyphs
   still carry colour.
2. **Tilt-shift pass**: blur grows above and below a focus band, like a
   photograph of a model.

## Running

```bash
npm install        # once, from this directory
node serve.mjs     # homepage at http://127.0.0.1:5173/
```

The homepage lists every scene; each one lives at `/<name>/`. A reload rebuilds
that scene's bundle. Space pauses. `node serve.mjs 5175` picks another port;
`node serve.mjs torii` prints the torii URL as well.

### URL flags (every scene)

| Flag | Effect |
|---|---|
| `?fox=walk` | creature walks its path (default) |
| `?fox=still` | creature stands still and plays the model's look-around clip |
| `?fox=off` | no creature |
| `?tilt=off` | skip the tilt-shift pass, whole frame sharp |
| `?title=off` | hide the scene title |
| `?t=12` | start paused at 12 s (Space resumes); repeatable frames for screenshots |
| `?view=render` / `?view=classes` | start in the plain 3D view, or the surface-class map |
| `?res=phone` | render at a fixed resolution and letterbox it (see below) |
| `?ui=off` | hide the menu button (keys and camera gestures still work) |
| `?sound=on` / `?sound=off` | start the music on the first click or key, or leave it out entirely |
| `?q=high` / `mid` / `low` | fix the quality tier instead of picking it from the device (see below) |
| `?bake=160` | terminal mode: a glyph grid 160 columns wide, the loop paused, `window.dioBake` exposed for `tools/bake.mjs` and `tools/play.mjs --live` (see [In the terminal](#in-the-terminal)) |

Combine them: `/summit/?fox=still&tilt=off&t=8`.

### Looking around

Every scene can be explored by hand while its camera keeps sweeping:

- **Drag** to orbit (up to ±80° around, 14°–86° elevation), **scroll** or
  **pinch** to zoom, **double-click** to reset.
- A faint **menu button** in the top-right corner opens: back to all scenes,
  ASCII / 3D / Classes view, tilt-shift on or off, sound, pause, reset camera, and
  **Record video**, which saves what the canvas shows (any view) as a WebM or
  MP4 file, with the music when it is on. The title overlay and the menu are not
  part of the recording.
- Keys: `M` menu, `V` next view, `T` tilt-shift, `S` sound, `Space` pause, `R`
  start/stop recording, `0` or `Esc` reset camera.

### Screens

By default a scene fills the window at its real pixel density, on any shape:
phone, tablet, laptop, ultrawide, or an odd window size. It re-lays out live on
resize, rotation, or a move to a monitor with a different pixel ratio.

- **Device profile** (picked from the window size): sets the screen pixel
  budget and glyph size.

  | Profile | When | Max screen pixels | Glyph cell |
  |---|---|---|---|
  | phone | shorter side < 600 CSS px | 2.2 M | ×1 |
  | tablet | shorter side < 1000, longer < 1400 | 3.2 M | ×1.05 |
  | desktop | anything else | 4.2 M | ×1.15 |
  | large | over 7 M device pixels | 6.5 M | ×1.3 |

- **Glyph grid**: keeps each scene's cell size (5.4 × 10.8 px for the portrait
  scenes) times the profile's factor, so a phone gets fewer columns and a big
  monitor more, with the same look.
- **Framing**: each scene keeps the shape it was composed for. On a narrower
  screen the lens widens (up to 34°), then the camera pulls back, so nothing is
  cropped from the sides. On a wider screen it shows at most 1.8× the composed
  width and crops height, which zooms toward the focal band.
- **Quality tier** (`engine/quality.js`): how much work each frame and the
  startup bake do. It starts from what the browser reports: software rendering
  or ≤ 2 GB memory gives `low`; a phone, ≤ 4 cores, ≤ 4 GB or a mobile or
  integrated GPU gives `mid`; anything else gives `high`. If frames keep
  running more than 30% over budget (measured over 3 s), it steps down one
  tier, live. `?q=` fixes the tier and turns that off.

  | Tier | 3D texels per cell | Screen scale | Shadow map | Shadow redraw | Blur taps | FPS cap | Grass / flowers | Terrain texture |
  |---|---|---|---|---|---|---|---|---|
  | high | 4 × 8 | 1 | 4096 | every 2nd frame | 36 | 60 | all | 2048 × 2140 |
  | mid | 3 × 6 | 1 | 2048 | every 3rd | 24 | 30 | 70% | 70% |
  | low | 2 × 4 | 0.75 | 1024 | every 6th | 12 | 30 | 45% | 50% |

  Grass and flowers are always placed in full, so every tier has the same
  layout; lower tiers draw an even subset. Mangroves keeps every 2nd (mid) or
  3rd (low) lantern as a real light, brighter and reaching further. While
  paused, a frame is drawn only when the view changes.
- **Fixed resolutions**: `?res=` takes `phone` (1170×2532), `phone-land`,
  `tablet` (1640×2360), `tablet-land`, `laptop` (2560×1600), `desktop`
  (1920×1080), `4k`, `ultrawide` (3440×1440), `square`, `frame` (the scene's
  composed size) or any `WxH` such as `?res=1366x768`.

## Scenes

| Scene | Subject | Composed for | Cell |
|---|---|---|---|
| `harbour` | Fishing harbour: a cliff path down to a wooden pier and moored boats | 1:1 (1440×1440) | 7.2 × 14.4 px |
| `mangroves` | Dusk in a mangrove swamp: lantern-lit boardwalk to a stilt hut, prop-root mangroves, lily pads, fireflies | 9:16 | 5.4 × 10.8 px |
| `summit` | Himalayan summit: prayer flags in the wind above a sea of cloud | 9:16 | 5.4 × 10.8 px |
| `sunset` | Sunset on a beach, painted in 2D: sun path on the sea, swash, palms, birds | 16:9 (1920×1080) | 7.1 × 14.2 px |
| `temple-south` | South Indian temple: gopuram towers, ghats, Nandi, pushkarini | 9:16 | 5.4 × 10.8 px |
| `torii` | Senbon torii: vermilion gates and stone lanterns down a cliff to the sea | 9:16 | 5.4 × 10.8 px |
| `picture` | Any picture drawn as glyphs (default: Venice waterfront at sunset) | the image's own | 6 × 12 image px |
| `donut` | Object: a glazed doughnut tumbling in the dark, after donut.c | 1:1 (1080×1080) | 7.2 × 14.4 px |
| `teapot` | Object: the Utah teapot on a turntable, steam from the spout | 1:1 (1080×1080) | 7.2 × 14.4 px |

### Painted scenes

`engine/painted.js` drops the 3D world altogether. `paintedSource()` takes one GLSL body that
sets a colour and a surface class for each pixel, the way a tagged material would, and the
engine draws it as glyphs with the same tilt-shift. `sunset` is one: sky, sun and cloud
streaks, a sea whose wave bands crowd toward the horizon and whose sun path glitters, breakers
and swash running up the sand, a rock outcrop, two palms and a few birds, painted back to front.
Each layer moves by its own share of a pan (a slow drift plus the viewer's drag), so the flat
picture still has parallax, and the palms shrink toward the edge on narrow screens so the sun
stays clear.

### Objects

`engine/objects.js` points the engine at one thing in a dark room: `runObject()` takes the same
config as `runDiorama()`, with a closer camera, a backdrop that draws no glyphs (class 0) and a softer
focus band. `shadeGLSL(k)` gives glyph rules the twelve-character ramp of Andy Sloane's
[donut.c](https://www.a1k0n.net/2011/07/20/donut-math.html), `.,-~:;=!*#$@`, picked by luminance:
`i = min(11, ⌊12·k·L⌋)`.

- **Donut**: a torus, plus an icing sheet built as its own surface (the top of the tube down to a
  wavy, dripping edge) and 240 instanced sprinkles lying on it. It rolls and spins like donut.c's,
  and its camera sweep is shortened (`duration: 12`) so the whole scene loops every 24 s.
- **Teapot**: three.js's `TeapotGeometry`, Newell's 1975 Bézier patches (public domain), on a
  walnut plinth, turning twice a loop, with steam puffs (`drifters`) rising from the spout tip.

### Pictures

`/picture/` runs a photo through the same glyph and tilt-shift passes. The
photo takes the place of the 3D render, and each pixel's surface class is
guessed from its colour, its local texture and its height in the frame:

- smooth areas above the horizon line are **sky**, whatever their hue
- unsaturated pixels are **stone**, or **bright** when near white
- other hues become **water** (blue), **foliage** (green, dim olive),
  **sand** (straw, ochre) or **warm** (reds, browns)

Each class has a default glyph family. **Choose image** (bottom left) or
dropping an image file on the page swaps the picture; it is read on the device,
nothing is uploaded. `?img=<url>` loads another image (same origin, or a server
that allows cross-origin loads). `?view=classes` shows the guess. `runPicture()` in
`engine/picture.js` takes the horizon, thresholds, rules and tilt settings.

Colour alone has limits. In the Venice photo, dusk-grey water and blue-tinted
paving share a colour, so the water reads as stone, and its orange sunset
glints read as warm.

**Depth.** A picture can carry a depth map (`<name>.depth.png`, white near,
black far), baked offline with Depth Anything V2 Small:

```bash
source ~/.venvs/dl/bin/activate
python tools/depth.py assets/pictures/venice.jpg
```

With it, three things change:

- **2.5D**: the picture becomes a relief, a grid pushed along each pixel's view
  ray, and the camera sways slowly around the focus distance. Dragging and
  zooming nudge it further. The mesh reaches past the image edges with repeated
  edge pixels, so no gap shows.
- **Classes from geometry**: the sky is the far plane, and unsaturated
  surfaces split into **ground** (lying flat: inverse depth grows toward the
  bottom of the frame) and **wall** (standing up), with flat and upright glyph
  families.
- **Tilt-shift by distance**: the blur follows depth away from a focus depth
  instead of screen height, so the mid-ground stays sharp while near paving
  and the far sky soften, like a real shallow-focus lens.

- **Clean edges**: a single sheet would stretch across every jump in depth
  (a tower against the sky) and smear as the camera moves. So the relief tears
  wherever depth changes fast, measured across the image rather than the screen
  so the camera angle can't hide a jump. Behind it, a back layer takes the
  depth and colour of the farthest point nearby, so a tear shows what is
  plausibly behind the edge; a blurred copy of the picture on the far plane
  catches anything left. The model draws edges as soft ramps a few pixels
  wide, so each depth map is first sharpened: ramps snap into steps, while
  gentle slopes such as floors are left alone.

Depth doesn't fix water versus paving: both are flat ground. `?depth=off` shows
the flat version, `?parallax=off` keeps depth classes and blur but stops the
sway, and `?depth=<url>` pairs a depth map with `?img=`. For comparing,
`?tear=off` brings back the single stretched sheet, `?tear=<n>` sets where it
tears, and `?sway=<degrees>` widens the automatic sway (default 2).

**Depth in the browser.** A picture without a depth map (a dropped file, or
`?img=` alone) shows flat, with an **Add depth** button in the corner. Clicking
it runs the same model in the page through
[Transformers.js](https://github.com/huggingface/transformers.js)
(`engine/depth-browser.js`):

- The picture never leaves the device. The library, ONNX Runtime and the
  weights come from jsDelivr and Hugging Face once (about 50 MB), then the
  browser caches them. Nothing loads until the button is clicked, or
  `?depth=auto` asks for it.
- On WebGPU with half floats it runs the 19 MB `q4f16` weights. On this
  laptop that took about 3 s the first time, including the download, and
  about 0.15 s for each later picture. Everywhere else it runs the 27 MB `int8`
  weights in WebAssembly, about 5 s per picture, and the page pauses meanwhile.
  ONNX Runtime's worker mode avoided the pause but measured about 6× slower.
- After the first success, later pictures get depth automatically, except on
  the `low` quality tier, where each estimate stays the viewer's choice. The
  relief's grid is 360, 240 or 160 segments wide on the high, mid and low tiers.

## In the terminal

The glyph pass never produces text: the cell step writes each cell's glyph index and colour into a
small float texture, and the screen step stamps glyph shapes from an atlas into pixels. But that
cols×rows texture already *is* a text frame, one texel per character. Reading it back puts a scene
in the terminal, either live or from a bake:

The homepage's *In your terminal* tab plays a recorded donut (`assets/term/donut.dio.gz`, 84 × 42,
24 s at 10 fps, 1 MB) as real text in a `<pre>`, unpacked in the page with `DecompressionStream`.

```bash
node tools/play.mjs torii --live           # the engine itself, sized to the terminal, with keys
node tools/bake.mjs torii                  # → baked/torii.dio.gz, one 48 s loop at 12 fps
node tools/play.mjs torii                  # plays the bake; any key stops it
```

| Cell texel | Terminal cell |
|---|---|
| `floor(a)` | the character, `GLYPHS[i]` (`—` becomes `─`) |
| `rgb` | foreground, `ESC[38;2;r;g;bm` |
| `rgb` scaled by the background strength `fract(a)` | background, `ESC[48;2;r;g;bm` |

- **Baking** (`tools/bake.mjs`, `engine/bake.js`) opens the scene in headless Chrome with
  `?bake=<cols>&res=<WxH>`, which sizes the glyph grid for a terminal (cells are 1:2 in both),
  pauses the loop and switches the cell target to 32-bit float so it can be read back on the CPU.
  It then draws each frame at `t = i / fps` and reads its cells. Everything moves as a function of
  time, so the frames form a seamless loop. Drawing about 600 frames takes 5 s on this laptop,
  compressing them about 10 s more. The file is a JSON header line followed by each frame XORed
  with the previous one, gzipped: about 10 MB per 48 s loop at 160×45.
- **Live** (`--live`) opens the same page and asks for each frame as it goes, on the wall clock,
  so nothing is recorded, and pausing, orbiting and zooming act on the running scene. The grid is sized to the terminal, with its last row kept for a status line, and follows
  resizes. Keys reach the engine's own orbit state: `←` `→` orbit, `↑` `↓` raise or lower the
  camera, `+` `−` zoom, `0` reset, `Space` pause, `t` tilt fade, `q` quit. It runs at 24 fps by
  default (`--fps=`); on this laptop it holds 60 fps at 220×59 cells. It needs Chrome, and starts
  in about 2 s.
- **Playing** (`tools/play.mjs`) needs only Node for a bake. A frame larger than the terminal is cropped
  around the focus band. Tilt-shift can't blur characters, so outside the band each glyph's ink
  fades toward its background colour instead, which reads as the same shallow focus.
  `--tilt=off`, `--speed=2`, `--seconds=5`, and `--frame=8` (one still, for a MOTD). Output that
  isn't a terminal, or `NO_COLOR`, gets a plain still.
- Options: `--cols=110 --res=1440x1440` for the square harbour, `--fps`, `--seconds` for a
  shorter loop, `--q=mid`. The bake starts its own dev server unless `--base=<url>` is given.
- Lost on the way: the blur itself and the music; a bake also loses orbiting. Kept: the scene's
  own class-aware glyphs, colour, wind, the walking fox and the camera sweep.

### Compared with ascii-magic-art

[ascii-magic-art](https://github.com/kailashsr38/ascii-magic-art) (MIT, 734 pieces) is
terminal-first from the start, and it prompted this bake. The two are close to opposites:

| | ASCII Dioramas | ascii-magic-art |
|---|---|---|
| Where the image comes from | a 3D scene in Three.js (terrain, instanced grass, lights, shadows, a skinned fox), or a photo made into a relief with estimated depth | `draw(t)` writes characters into a grid, or paints a 192×108 RGB canvas by hand that is then encoded to glyphs |
| Where it runs | GPU fragment shaders (WebGL2) | plain JS, the same in Node and the browser, no dependencies |
| A frame is | pixels; the text exists only inside a texture | `{ text, color }` strings, colour characters keyed into a per-piece palette |
| Choosing a glyph | the surface class written by the material, plus luminance, edge direction and wind, through per-scene GLSL rules | the author's choice, or a palette colour plus a `▁…█` level for painted scenes |
| Depth, camera, lens | real depth, a sweeping perspective camera, tilt-shift blur | none; a fixed frame |
| Colour | from the lit render, per cell | a palette fitted per scene (median cut) |
| Restyling | none | "looks": each glyph's ink coverage measured once in Menlo, any character set sorted by it, every piece redrawn as dots, binary, blocks or dither |
| Delivery | a full-screen page, video recording, now a terminal bake | `<ascii-art>` element, `npx` terminal player, PNG/GIF/video |
| Scale | 6 scenes on a 1.4k-line engine | 734 short pieces on about 1.7k lines of library and runtime |

In short: theirs is a large library of flat frames written by hand, ours a few 3D worlds whose text
is a by-product of rendering. The bake keeps our rendering and borrows their delivery: the text
comes out of the GPU once and then plays anywhere. Their measured-ink looks would carry over too,
as an alternative to our class rules.

## Project structure

```
ascii-dioramas/
  engine/
    noise.js      clamp, smoothstep, value noise, fbm, seeded random, GLSL twins
    materials.js  tag() (class in alpha), wind shaders, textures, vertex colours
    terrain.js    buildLand (height + trail grids), terrainMesh, waterPlane, sea / cloud shaders
    fill.js       grass, flowers, trees, rocks, drifting particles
    glyphs.js     glyph atlas, glyph pass (cell step + screen step), tilt-shift pass
    display.js    resolutions, device profiles, render size and grid, camera framing
    quality.js    quality tiers, device detection, frame-time governor, grass thinning
    title.js      scene title overlay
    music.js      generative polyrhythm music: Web Audio instruments, reverb, beat scheduler
    controls.js   orbit and zoom gestures, hidden menu, keys, video recording
    run.js        runDiorama: renderer, lights, camera sweep, creature, URL flags, loop
    picture.js    runPicture: a photo as the source, colour-based surface classes, default glyph rules
    objects.js    runObject: a single object in a dark room; the donut.c shading ramp
    painted.js    paintedSource: a 2D scene painted by one fragment shader, with layered parallax
    depth-browser.js  depth estimation in the page (Transformers.js, Depth Anything V2 Small)
    bake.js       ?bake: reads the cell target back as text cells for the terminal
  scenes/<name>/main.js   one scene: land, paint, props, glyph rules, config
  pages/how-it-works.html  the explainer at /how-it-works/: the rendering and its maths in plain words
  site.mjs        scene list, homepage and scene page HTML, bundling (shared by the two below)
  serve.mjs       dev server
  build.mjs       static build into dist/ (used by the Pages workflow)
  tools/depth.py  bakes a depth map for a picture (Depth Anything V2 Small)
  tools/bake.mjs  bakes a scene into terminal frames (baked/<scene>.dio.gz, git-ignored)
  tools/play.mjs  plays a bake in the terminal, or the engine live (--live)
  tools/scene.mjs opens a scene with ?bake in headless Chrome (bake.mjs, play.mjs --live)
  tools/cdp.mjs   headless Chrome over the DevTools protocol (scene.mjs, thumbs.mjs)
  assets/
    models/Fox.glb   animated fox
    tex/*.jpg        ground textures (Poly Haven)
    pictures/*.jpg   test pictures for /picture/ (and *.depth.png depth maps)
    thumbs/*.jpg     homepage thumbnails
    term/donut.dio.gz  the homepage's terminal recording (tools/bake.mjs)
```

## Writing a scene

A scene is config plus whatever is unique to it. `scenes/summit/main.js` uses
every part of the engine; `scenes/torii/main.js` is the plainest.

```js
const rnd = seeded(23);                       // same seed → same scene every load
const land = buildLand({ path: [[x, z], …], rawH: (x, z) => height });

runDiorama({
  title: 'Torii',                             // shown over the frame; ?title=off hides it
  size: [1080, 1920], grid: [200, 178],       // frame it was composed for, and glyph density there
  light: { sun: { color, intensity, position, target }, sky: [skyColor, groundColor, intensity] },
  camera: { target: [x, y, z] },              // radius 76, 52° down, ±7° sweep unless overridden
  glyphs: { rules, saturation, gain, bg, bgByClass, wind },
  tilt: { focus: .44 },                       // optional
  creature: { land, cls, tint, u: [.15, .85], speed, offset, still },   // optional
  async build(scene) {
    scene.add(await terrainMesh(land, { textures: [...], paint }));
    scene.add(waterPlane(land, seaGLSL({ shallow, mid, deep })));
    grass(scene, { … }); flowers(scene, { … }); /* props */
    return (t, dt) => { /* optional per-frame work */ };
  },
});
```

- **`paint(x, z, y, pathD, T, pick)`** returns `[r, g, b, cls]` for every texel
  of the 2048×2140 ground texture; `pick(T.leafy_grass, x, z, tile)` samples a
  photo texture.
- **`rules`** is GLSL that sets `gl` from `cls`, `L` (luminance), `mag`/`edgeG`
  (edge strength and the matching `| \ — /`), `w`/`gust` (wind field) and
  `cell`. Write glyphs as `${g('#')}`; `g()` throws if the glyph is not in the atlas.
- **Classes** are scene-local numbers 1–13 written into alpha by `tag(material, cls)`.
  Nothing may use transparency, because blending would mix the class values.

New scenes are picked up from `scenes/<name>/main.js`; add a line to
`SCENE_META` in `site.mjs` and a thumbnail in `assets/thumbs/` for the homepage
(`node tools/thumbs.mjs` captures every scene's 3:4 cover from the running dev server).

## Motion

Nothing is simulated; everything is a function of time, so scenes loop and
never drift.

- **Camera**: eased sweep `k = ½ − ½cos(πt/24)`, yaw −7°→+7°, slight push in, then back.
- **Wind**: one gust band `smoothstep(.15, 1, ½ + ½ sin(rate·t − .28x + .07z))`
  bends grass blades (more at the tip, `y²`) and streams cloth. The glyph pass
  has a matching screen-space band so gusts also tip grass glyphs from `|` to `/`.
- **Water**: foam bands are a sawtooth in `√depth + time`, so they roll toward
  the shore; a swash rim oscillates at the waterline. Clouds are two drifting
  fbm layers, lit by comparing density with a sample nudged toward the sun.
- **Creature**: Fox.glb's walk clip, ping-ponging along the trail at constant
  speed and facing along the tangent. Drawn unlit, because a lit skinned mesh
  can write NaN into the half-float target and mipmapping spreads it as black squares.
- **Particles**: petals and blown snow are instanced cards repositioned each
  frame from `fract(seed + t·speed)`, so they wrap.

## Music

Each scene has its own background music, off until the viewer presses `S` or
picks **Sound** in the menu (browsers only start audio after a gesture). Once
turned on it stays on from scene to scene. Every score is a polyrhythm: a few
voices pulsing n₁ : n₂ : n₃ times over one shared cycle, so they drift apart and
land together on every cycle boundary, where the beat is accented.

| Scene | Polyrhythm | Cycle | Voices |
|---|---|---|---|
| `harbour` | 2 : 3 : 4 : 5 | 12 s | waves, bass mallet, a sparse marimba tune, an occasional bell buoy; F major pentatonic |
| `mangroves` | 3 : 5 : 7 | 12 s | a few kalimba notes, scattered crickets and tree frogs over a breathing drone; E minor pentatonic |
| `summit` | 2 : 3 : 5 | 12 s | two singing bowls a fifth apart, tingsha, a gust with flag flutter, low drone |
| `sunset` | 2 : 3 : 5 : 7 | 16 s | waves breathing in 2, a few mallet notes, a gull now and then, a far bell, warm pad; D |
| `temple-south` | tisra over Adi tala | 16 s | one avartanam of Adi tala per cycle: talam (clap, finger counts, wave), mridangam phrasing in threes (12 a cycle), veena in raga Mohanam (6 a cycle, 3 against 4) with slides and kampita, tanpura |
| `torii` | 2 : 3 : 5 | 8 s | surf, fūrin chime, koto in the in scale on D, a bonshō each cycle |

Like the motion, the music is a function of time: beat k of an n-voice falls at
`t = k · cycle / n` on the scene clock and plays `notes[k mod notes.length]`, with
a per-beat hash for velocity and optional skipped beats. Pausing stops it, and
every cycle divides the 48 s camera sweep, so sound and picture loop together.
Everything is synthesised (additive bells and bowls, Karplus–Strong strings for
the veena and tanpura, modal mridangam strokes, noise swells, a generated reverb
impulse); there are no samples.

A scene adds a `music` score to its `runDiorama` config:

```js
music: {
  tonic: 146.83, cycle: 8,                     // Hz; notes are semitones above it, null is a rest
  reverb: { seconds: 6, wet: .4, tone: .55 },
  pad: { notes: [-12, -5], gain: .03 },        // optional sustained drone
  voices: [{ n: 5, inst: 'pluck', notes: [12, 13, null, 17], gain: .12, pan: .25, prob: .85 }, …],
}
```

Instruments are `bell` (also bowls and chimes, via `partials` and `beat`),
`string` (Karplus–Strong, with `bend` and `kampita` gamakas), `tanpura`,
`mridangam` and `clap` (notes are stroke names: `thom`, `nam`, `dhin`, `ta`,
`ki`, `gumki`; `clap`, `tap`), `pluck`, `mallet`, `tick`, `chirp` and `swell`;
see `engine/music.js` for their options. A score may name its rhythm with `label`. `renderMusic(score, seconds)` renders a score offline, for
checking levels.

## Inspiration

This started as a fun side project after seeing ASCII diorama demos circulating
online, in particular the work by
[@HelloVyom](https://x.com/HelloVyom/status/2116539949080272964) and
[@dhruvtwt\_](https://x.com/dhruvtwt_/status/2117295437535482001)
([repo](https://github.com/JDhruv14/ascii-diorama)). The rendering technique
(Three.js → glyph shader → tilt-shift) comes from a shared Claude Code skill
template; these scenes build on it with different subjects and props.

The terminal mode was inspired by [ascii-magic-art](https://github.com/kailashsr38/ascii-magic-art)
by Kailash ([@kailashsr38](https://github.com/kailashsr38)), who makes ASCII art for a living at
[ASCII Magic](https://www.ascii-magic.com) and still put the whole library out for free under MIT.
Respect. No code is taken from it, but it is worth a browse on its own: 734 animated pieces in 24
categories, from landscapes (Hampi, Varanasi, a mangrove creek with a tiger) to working terminal
UIs, explainers and spinning solids, all restylable as halftone dots, binary or dither, and
playable with `npx ascii-magic-art`.

## Assets and licences

Everything else (terrain, props, water, clouds, the glyph atlas) is generated in code.

| Asset | Source | Licence |
|---|---|---|
| Ground textures (`tex/*.jpg`) | [Poly Haven](https://polyhaven.com) | CC0 |
| Venice photo (`pictures/venice.jpg`), cropped from the tonemapped `venice_sunset` HDRI | [Poly Haven](https://polyhaven.com/a/venice_sunset) | CC0 |
| Depth map (`pictures/venice.depth.png`), made with Depth Anything V2 Small | [depth-anything/Depth-Anything-V2-Small-hf](https://huggingface.co/depth-anything/Depth-Anything-V2-Small-hf) | model Apache-2.0 |
| Fox model (`Fox.glb`) | [Khronos glTF samples](https://github.com/KhronosGroup/glTF-Sample-Models) | CC-BY 4.0 |
