# Curiositas

Small web experiments, each in its own folder under `projects/` with its own toolchain.
Served at `https://sanathnu.github.io/Curiositas/<project>/`; each project's workflow deploys
only itself into its subfolder of the `gh-pages` branch. Write-ups live on
[Technica Insania](https://sanathnu.github.io/TechnicaInsania/).

## Projects

| Project | What it is | Toolchain |
|---|---|---|
| [ascii-dioramas](projects/ascii-dioramas/) | My little engine for miniature 3D worlds drawn as coloured monospace glyphs, tilt-shift blur and all. A scene is just a short script on top of it, and scenes can carry their own music, generated live from polyrhythms. There are single objects too (a donut after donut.c, the Utah teapot), and a [plain-words page](https://sanathnu.github.io/Curiositas/ascii-dioramas/how-it-works/) on how the rendering and its maths work. Scenes also bake to text and play in a terminal, an idea I picked up from Kailash's [ascii-magic-art](https://github.com/kailashsr38/ascii-magic-art) (he does ASCII art professionally at [ASCII Magic](https://www.ascii-magic.com) and still gave the whole library away under MIT, respect), which comes at ASCII from the other side: 734 small animated pieces, written by hand rather than rendered, with halftone dots, dithering and a terminal player. Lots of fun things in there, go look. More scenes whenever I get curious. [Live](https://sanathnu.github.io/Curiositas/ascii-dioramas/) | Three.js + esbuild, Web Audio |
| [atlas-of-crypto](projects/atlas-of-crypto/) | Theoretical cryptography as a map: topics as provinces, a note for each, results as links. [Live](https://sanathnu.github.io/Curiositas/atlas-of-crypto/) | data for the [atlas engine](lib/atlas/) (static, Node tools) |
| [sdoc-viewer](projects/sdoc-viewer/) | Client-side reader for Samsung Notes (`.sdocx` / `.sdoc`) files, with handwriting rendered by a WASM parser. [Live](https://sanathnu.github.io/Curiositas/sdoc-viewer/) | Vite + WASM |

## Local preview

```sh
scripts/serve.sh        # http://localhost:8000/Curiositas/
```

Mirrors the Pages layout with symlinks, so edits show up on refresh. A project with a `dist/`
is served from there; for an atlas, run `node lib/atlas/tools/atlas.mjs build projects/<atlas> --link`
once first.

Code shared between projects lives in `lib/`: [`lib/atlas`](lib/atlas/) is the engine behind every
atlas, and its README covers making a new one.

## Adding a project

1. Put it in `projects/<kebab-case-name>/`. That name becomes the URL segment.
2. Copy `.github/workflows/atlas-of-crypto.yml` to `<name>.yml`, then change the name, the paths
   filter, the build/staging step and `destination_dir`. Keep `concurrency: gh-pages-deploy` so
   deploys don't race.
3. Use relative asset paths: pages are served under `/Curiositas/<name>/`, not `/`.
4. Add a line to the project list in `index.html` and to the table above.

Removing a project doesn't delete its folder from `gh-pages`; delete it on that branch by hand.
