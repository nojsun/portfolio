# Floor plans

Each `<name>.toml` is one building. A project uses it with `plan = "<name>"`,
and Rust draws from it the plan of every level, a section, the street
elevation, the room schedule and the 3D model (`src/plan.rs` and `src/plan/`).

All measures are **millimetres**, x to the right, **y down**. Walls are given by
their **centrelines**.

| On the building | |
|---|---|
| `wall`, `partition` | Thickness of outer and inner walls |
| `north` | Where north is, in degrees clockwise from the top |
| `section` | The y that section A–A runs along, looking up the sheet |
| `garden` | Ground around the house, `[x1, y1, x2, y2]` |
| `deck`, `pool` | Same, optional |
| `trees` | `[x, y, radius]` |
| `people` | `[x, y]`, for scale in the section and elevation |

| On each `[[level]]` | |
|---|---|
| `outline` | Closed polygon of the outer walls |
| `xdims`, `ydims` | Dimension chains along the top and left |
| `partitions` | `[x1, y1, x2, y2]` |
| `doors` | `{ at, w, run, swing, style }`: `at` is the hinge, `run` the direction along the wall (`"N" "E" "S" "W"`, N is up the sheet), `swing` the side it opens to. `style = "opening"` has no leaf |
| `windows` | `{ at, w, run }` |
| `stairs` | `{ rect = [x, y, w, h], dir, steps, left, label }`: two flights and a half landing; `dir` is the way up, `steps` per flight |
| `furniture` | `{ kind, rect, side, seats }`: `side` is its back. Kinds: `bed sofa table desk wc basin shower sink hob counter` |
| `rooms` | `{ name, rect or rects, at, floor, style, outdoor, area }`: `floor` = `"tile" "timber" "water"`, `style = "none"` hides the name, `outdoor` leaves it out of the total, `rects` may overlap, and then `area` gives the m² |
| `entries` | `{ at, dir }`: an arrow pointing the way in |

The plans hold no heights below the floor-to-floor one. The others are assumed
in `src/plan.rs`.
