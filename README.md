# portfolio

Fabrizio Vásquez's architecture, design and 3D modelling portfolio: <https://nojsun.github.io/portfolio/>

Rust builds every page, drawing, watercolor wash and 3D model ahead of time.
three.js shows the models.

```sh
cargo run -- --serve   # build into dist/ and preview at http://localhost:8080
cargo test
```

| To change | Edit |
|---|---|
| Words of the site | `content/site.toml` |
| A project | `content/projects/<name>.toml`, shown at `/<section>/<name>/` |
| A building | `content/plans/<name>.toml` ([format](content/plans/README.md)) |
| The building on the cover | `cover` in `content/site.toml` |
| A building from Blender | `cargo run --release -- --import house.glb <name>`, then `building = "<name>"` in its project |
| A tower from Studio K'ak's viewer | `cargo run --release -- --import model.json <name>` with `model.bin` beside it, then `building = "<name>"` and `city = true` in its project |
| A video | `video = "…"` in its project, the letters after `v=` on YouTube |
| A 3D model | `content/models/<name>.obj`, with colors on its vertices, named in its project |
| Colors | `static/style.css` and `src/wash.rs` |

Spanish is at the root and English under `/en/`. Pushing to `main` publishes.
Never add an address or lot data of a real house: this repository is public.
