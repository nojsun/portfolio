# Fabrizio Vásquez · Portfolio

Personal portfolio for architecture, design and software, laid out as a set of drawing sheets. Live at https://nojsun.github.io/portfolio/.

Every project is a numbered sheet: **A-01…** Architecture, **D-01…** Design, **S-01…** Software. The index lists them like a drawing register. Each project gets its own page with a title block of facts, figures and text; architecture projects also get a 3D model.

## Languages

The site is in **Spanish** (the main language, at the root) and **English** (`en/`). Every page has an ES · EN switch in the top bar that leads to the same page in the other language.

- Text in `content/site.toml` and `content/projects.toml` can be one string for both languages (names like `"Urbanitas"`) or one entry per language: `summary.es = "…"`, `summary.en = "…"`. A missing language falls back to Spanish, and the build warns about it.
- Room and level names in the floor plans are written in English and translated with `content/plans/words.toml`.
- The fixed words of the page frame (menus, title block, labels) are in `src/main.rs` (`UI_ES`, `UI_EN`).

## How it works

- **Rust** (`src/`) reads the content and writes the static site to `dist/`: the index and one page per project at `work/<slug>/`, once per language. Projects without images get a generated line drawing (`src/plate.rs`), always the same one for the same project. Floor plans are drawn from data (`src/floorplan.rs`, `content/plans/`).
- **3D models** are built by Rust too, as small binary files in `dist/models/` (`src/model.rs` describes the format). Every floor plan is stood up in 3D from the same data as its drawing (`src/floorplan/solid.rs`; plans hold no heights, so those are assumed there), and `content/models/` holds buildings made from a kit of parts.
- **three.js** (`static/viewer.js`) shows them. It loads only when a model scrolls into view and draws only when something changes. Its shaders (`static/shaders.js`) compute earth, timber, stone and glass from positions, so there are no textures to download; once a model rests, it averages up to 64 frames (at most 2.5 s) for soft shadows, then stops. `static/vendor/three.js` holds just the parts of three.js the viewer uses; `tools/three/build.sh` rebuilds it, and is only needed to update three.js.
- **JavaScript** (`static/main.js`) adds the Paper/Blueprint theme switch, the cursor coordinate readout, and the drawing preview that follows the cursor over the index. The site works without it.

| Folder / file | What it holds |
|---|---|
| `content/site.toml` | Name, statement, about text, contact and links |
| `content/projects.toml` | One `[[project]]` per sheet; the comments at the top list every field |
| `content/plans/` | One `.toml` per floor plan; its `README.md` documents the format |
| `content/models/` | One folder per kit: `kit.json` (the pieces) and `placement.json` (the building: piece, x, y, z, turn) |
| `static/` | `style.css`, `main.js`, and your images (e.g. `static/images/<slug>/1.jpg`) |
| `.github/workflows/pages.yml` | Tests, builds and deploys to GitHub Pages on every push to `main` |

## Adding a project

1. Add a `[[project]]` block to `content/projects.toml` with `discipline = "architecture"`, `"design"` or `"software"`. For a floor plan, add `plan = "<name>"` and write `content/plans/<name>.toml`: it is drawn and stood up in 3D. For a building made from a kit, add `model = "<name>"` and fill `content/models/<name>/`.
2. Put its images in `static/images/<slug>/` and list them under `images`. The first one is the preview on the index.
3. Keep `draft = true` while you work on it: drafts show in the local preview, never on the live site.

## Preview and build

Build with drafts and preview at http://localhost:8080/:

```bash
cargo run -- --serve
```

Build the public site (drafts left out), as the deploy does:

```bash
cargo run
```

Run the tests:

```bash
cargo test
```
