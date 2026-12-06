# CLI reference (forma and forma-3d)

Forma ships two command-line executables backed by the same `forma-lang` and `forma-core` crates (`v0.4.5`):

- `forma`: native Rust binary compiled from `crates/forma-cli/src/main.rs`.
- `forma-3d` (alias `forma` inside the npm package): Node.js (`>=18.0.0`) WebAssembly wrapper at `bin/forma.mjs`.

## Subcommands

| Subcommand | Native `forma` | WASM `forma-3d` | Description |
| --- | --- | --- | --- |
| `eval` | Yes | Yes | Evaluate a script from a file path or stdin (`-` or omitted), print observation, and optionally export mesh, PNG, or SVG. |
| `lint` | Yes | Yes | Evaluate a script and run deterministic Layer A craftsmanship lint + pairwise assembly contact graph. |
| `render` | Yes | Yes | Evaluate a script and render a software PNG preview (`--out preview.png` required; pass `--scene` for all parts). |
| `draw` | Yes | Yes | Evaluate a script and generate a 3-view orthographic SVG blueprint (`--out blueprint.svg` required; pass `--scene` for all parts). |
| `section` | Yes (`--features views`) | No | Evaluate a script and draw a section-cut PNG at a plane (`--plane` required; `--cutaway` adds a capped 3D cutaway); prints area, loops and bounds per part. |
| `labels` | Yes (`--features views`) | No | Evaluate a script and render a view with numbered face/edge tags; prints a legend mapping each tag to a selector string, centre and normal. |
| `spec` | Yes | Yes | Print the compiled `Forma-Pipe` or `Forma-DSL` specification, a progressive `--topic` spec, or the `--gbnf` grammar. |
| `mcp` | Separate binary (`forma-mcp`) | Yes (`forma-3d mcp` / `forma-3d-mcp`) | Start the stdio JSON-RPC 2.0 MCP server. |
| `version` / `--version` / `-V` | Yes | Yes | Print the CLI version string (`forma 0.4.5`). |
| `help` / `--help` / `-h` | Yes | Yes | Print usage summary. |

## `eval` options

| Flag | Default | Native `forma` | WASM `forma-3d` | Behavior |
| --- | --- | --- | --- | --- |
| `--dialect`, `-d <pipe\|compact>` | `pipe` | Yes | Yes | Select `Forma-Pipe` (`pipe`) or `Forma-DSL` (`compact`). |
| `--unit`, `-u <m\|cm\|mm\|um\|in\|ft>` | `m` | Yes | Yes | Set initial scene model unit before evaluating script. |
| `--strict` | Enabled | Yes | Yes | Enforce watertightness, zero non-manifold edges, finite vertices, and non-degenerate volume. |
| `--no-strict` | Disabled | Yes | Yes | Disable strict invariant rejection and exit code `3`. |
| `--critique` | Disabled | Yes | Yes | Append deterministic craftsmanship lint & assembly contact diagnostics. |
| `--json` | Disabled | Yes | Yes | Print full `Observation` JSON to stdout instead of compact text. |
| `--scene` | Disabled | Yes | Yes | Export/render/draw ALL named parts together (`.glb`/`.blend` nodes, multi-object `.obj`/`.3mf`, multi-solid `.step`, combined `.stl`, and full-scene `.png`/`.svg`). Without `--scene`, only the last-modified part exports (a stderr `NOTE:` warns when `parts > 1`). |
| `--out`, `-o <path>` | None | Yes | Yes | Export mesh (`.glb`, `.obj`, `.stl`, `.3mf`, `.step`, `.blend` via Blender bridge). |
| `--render <path.png>` | None | Yes | Yes | Render PNG preview alongside `eval`. |
| `--view <view>` | `quad` | Yes | Yes | Camera view for `--render` / `render`: `quad`, `front`, `back`, `right`, `left`, `top`, `iso`. |
| `--size <px>` | `512` | Yes | Yes | Output PNG dimension in pixels (`quad` renders 4-view preview at `size`). |
| `--draw <path.svg>` | None | Yes | Yes | Emit 3-view orthographic SVG engineering drawing. |
| `[file\|-]` | stdin | Yes | Yes | Script file path; reads stdin when omitted or `-`. |

## `render`, `draw`, and `spec` options

### `render`

- Native: `forma render [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] [--view quad|front|back|right|left|top|iso] [--size 512] --out preview.png [file|-]`
- WASM: `forma-3d render [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] [--view quad|front|back|right|left|top|iso] [--size 512] --out preview.png [file|-]`

### `draw`

- Native: `forma draw [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] --out blueprint.svg [file|-]`
- WASM: `forma-3d draw [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] --out blueprint.svg [file|-]`

### `section`

`section` and `labels` are behind the opt-in `views` cargo feature (about +0.28 MB on the native binary), so the default build keeps its size budget: `cargo build --release -p forma-cli -p forma-mcp --features forma-cli/views,forma-mcp/views`. A default build answers both subcommands with exit code `2` and that hint.

- Native: `forma section --plane PLANE [--scene|--part NAME] [--size 768] [--out cut.png] [--cutaway cut3d.png] [--view auto|iso|front|back|right|left|top] [--json] [--dialect ...] [--unit ...] [--strict|--no-strict] [--no-fs] [file|-]`
- `PLANE` is `x|y|z=OFFSET`, a bare `x|y|z` (mid-plane of the shown parts), or `NX,NY,NZ@OFFSET` (offset along the unit normal, as in `bisect`).
- `--out` draws the cross-section: filled material in a distinct colour per part, dark outlines, a labelled 1-2-5 grid in model units, a scale bar, and a header with the plane, total area, loop count and bounding box. Axis planes use the studio views (`z` = TOP, `y` = FRONT seen from -y, `x` = RIGHT); other planes are seen from `+normal`.
- `--cutaway` clips every shown part at the plane with the exact `bisect` cut, removes the half facing the camera, and renders a studio view with the cap faces in the same part colours. `--view auto` (default) picks `iso` unless the plane is nearly edge-on to it, then the axis view that sees the cap best.
- Stdout (after the usual observation): `section y=0 (seen from -y; right=+x up=+z; unit m): parts=2 loops=3 area=1.5600 ...` plus one `- part: loops= area= perim= x=[..] z=[..]` line per cut part and a `not cut` line for parts the plane misses. A plane that cuts nothing exits `1`.
- Without `--scene` or `--part`, only the last-modified part is shown (stderr `NOTE:` when the scene has more objects), as for `render`.

```bash
forma section --scene --plane y=0 --out cut.png --cutaway cut3d.png case.forma
forma section --plane "1,1,0@0.3" --part case --out diag.png case.forma
```

### `labels`

- Native: `forma labels [--scene|--part NAME] [--view iso|iso_back|front|back|right|left|top|bottom] [--size 768] [--max-faces 40] [--max-edges 16] [--no-edges] [--out labels.png] [--json] [file|-]`
- Faces are grouped into regions (connected faces bending less than 25 degrees across shared edges: a planar face split into many polygons, or a whole cylinder wall, is one tag); edges are the region boundaries, split into connected chains. Tags `F<n>` / `E<n>` are numbered over all regions/chains in part order, so a tag names the same geometry in every view as long as the scene and the `--scene`/`--part` choice stay the same. Only visible ones are drawn and listed (largest first, capped by `--max-faces` / `--max-edges`).
- Legend line per tag: `F7 case face sel="max_x" exact (2 faces) c=(2.000,0.000,0.600) n=(1.000,0.000,0.000) planar area=3.6000` and `E25 case edge sel="x>1.950&top_rim" exact (1 edge) mid=(..) dir=(..) len=3.0000 bend=90deg`. Curved regions whose normals cancel (cylinder walls) also report `axis=(..)`.
- `sel` is the string to pass to `extrude` / `inset` / `mat(faces=)` / `color(faces=)` (faces) or `bevel` (edges). It is found among the built-in selectors joined with `&` (see [semantic selectors](language-and-formats.md#semantic-selectors)), then evaluated on the part exactly as a script would: `exact` means it selects precisely the tagged faces/edges; otherwise the line says `inexact: matches N ..., tagged M (+K other ...)`. Selectors refer to the current mesh: re-run `labels` after any edit.
- Instances (`inst`) are drawn as grey occluders but not labelled (selectors apply to a part's own mesh).

```bash
forma labels --part case --out labels.png case.forma
forma labels --scene --view iso_back --no-edges --out back.png case.forma
```

### `spec`

- Both CLIs: `spec [--dialect pipe|compact] [--topic <deform|curves|uv|normals|remesh|scene>] [--gbnf]` (also accepts topic as a positional argument, e.g. `forma spec deform`).

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Evaluation and all requested exports/renders succeeded. |
| `1` | Script syntax/evaluation error, export error, or file I/O error. |
| `2` | Invalid CLI argument, missing required flag value, or unknown subcommand. |
| `3` | Strict manifold/invariant check failed (`--strict` auto-rollback or `obs.ok == false`, e.g. `WT!=ok`, `NM>0`, self-intersection). |

## Environment variables

| Variable | Surface | Default | Effect |
| --- | --- | --- | --- |
| `BLENDER_BIN` | Native `forma`/`forma-mcp` and Node `forma-3d`/`forma-3d-mcp` | `blender` on `PATH` (or macOS `/Applications/Blender.app/Contents/MacOS/Blender`) | Path to local Blender binary invoked when exporting `.blend`. |
| `FORMA_BIN` | `sandbox/forma.py` | Auto-discovered | Explicit path to static `forma` binary in air-gapped Python sandboxes. |

## Native vs WASM parity matrix

| Capability | Native `forma` | WASM `forma-3d` | Notes |
| --- | --- | --- | --- |
| `Forma-Pipe` and `Forma-DSL` evaluation | Yes | Yes | Identical `forma-lang` and `forma-core` code. |
| In-script `units("mm")` declaration | Yes | Yes | Portable across every runtime surface. |
| CLI `--unit` / `-u` flag | Yes | Yes | Sets initial unit before evaluating the script. |
| CLI `--view` single-angle PNG flag | Yes | Yes | Both CLIs support `quad`, `front`, `back`, `right`, `left`, `top`, `iso`. |
| `.glb`, `.step`, `.3mf`, `.stl`, `.obj`, `.png`, `.svg` | Yes | Yes | Identical exporters and software rasterizer. |
| `.blend` stock-Blender bridge export | Yes | Yes (Node CLI/MCP) | Uses local Blender (`BLENDER_BIN` or `blender` on `PATH`). |
| Built-in `mcp` subcommand | Separate binary (`forma-mcp`) | Yes (`forma-3d mcp`) | Native builds separate `forma` and `forma-mcp` binaries. |
