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
| `--pass <pass>` | `studio` | Yes | No | Shading pass for `--render` / `render`: `studio`, `depth`, `normal`, `zebra` (see [Agent-feedback passes](#agent-feedback-passes-native-only)). Works with named and framed views. |
| `--stripes <n>` | `12` (zebra), `0` (depth) | Yes | No | Zebra stripe count, or number of iso-depth contour lines for `--pass depth`. Rejected for other passes. |
| `--size <px>` | `512` | Yes | Yes | Output PNG dimension in pixels (`quad` renders 4-view preview at `size`). Native: `WxH` (e.g. `640x480`) selects a framed view of that size. |
| `--dir <x,y,z\|preset>` | `iso` | Yes | No | Framed view: direction the camera looks along (camera to scene), or `front`/`back`/`right`/`left`/`top`/`bottom`/`iso`. A named `--view` is used as the preset when `--dir` is absent. |
| `--target <x,y,z>` | model centre | Yes | No | Framed view: model point placed at the image centre. |
| `--frame-width <w>` (alias `--ortho-scale`) | fit model | Yes | No | Framed view: image width in model units (orthographic). |
| `--up <x,y,z>` | `+Z` (`+Y` looking straight up/down) | Yes | No | Framed view: screen-up hint. |
| `--draw <path.svg>` | None | Yes | Yes | Emit 3-view orthographic SVG engineering drawing. |
| `[file\|-]` | stdin | Yes | Yes | Script file path; reads stdin when omitted or `-`. |

## `render`, `draw`, and `spec` options

### `render`

- Native: `forma render [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] [--view quad|front|back|right|left|top|iso] [--pass studio|depth|normal|zebra] [--stripes N] [--size 512] --out preview.png [file|-]`
- WASM: `forma-3d render [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] [--view quad|front|back|right|left|top|iso] [--size 512] --out preview.png [file|-]`

#### Agent-feedback passes (native only)

`--pass` swaps the studio shading for an image meant to expose geometry errors to a vision model. Every pass uses the same cameras, framing, labels and `--view`/`--size` as the studio render (pixels line up), is deterministic, and treats all faces as opaque. A legend is printed after the observation (to stderr with `--json`, so stdout stays JSON).

| Pass | Image | Legend |
| --- | --- | --- |
| `studio` | Default lit preview (unchanged). | None. |
| `depth` | Greyscale distance along each view direction, normalised per view to the model: white = nearest point, dark grey = farthest, black = background. A recess reads as a darker patch. `--stripes N` adds N red iso-depth contour lines. | Per view: direction and `near`/`far` as `p.dir` in model units. |
| `normal` | World-space unit shading normals as RGB = (n+1)/2*255 (`R=+X`, `G=+Y`, `B=+Z`; black = background). | Encoding, and whether normals are smoothed or flat. |
| `zebra` | Black/white reflection stripes from per-pixel interpolated shading normals (`--stripes`, default 12 dark stripes across a sphere). Smooth surfaces bend stripes smoothly; ripples make them wavy; facets and curvature/tangent breaks kink or break them; flat faces are one uniform tone. | Stripe count, and whether normals are smoothed or flat. |

Shading normals follow the mesh's auto-smooth angle (`smooth(angle=35)` default): curved surfaces are interpolated per pixel, edges sharper than the angle stay hard. After `flat()` every facet shows as one tone and the legend says so.

```bash
forma render --pass depth --view front --out depth.png part.forma
forma render --pass zebra --stripes 16 --view iso --out zebra.png part.forma
forma eval --scene --render normals.png --pass normal scene.forma
```

### Framed views (any region, any orthographic camera)

A framed view renders one orthographic camera with a chosen direction, target point, frame width and pixel size, so a small detail can fill the image (for example to compare it with a crop of a reference image). Any of `--dir`, `--target`, `--frame-width`, `--up` or a `WxH` `--size` switches `--render` / `render` to a framed view; without them nothing changes. The same camera can be passed as a view string, `--view "frame dir=.. target=.. width=.. up=.. px=WxH"`, which is also accepted by the MCP `eval`/`export` `view` argument (no schema change; the MCP result echoes the camera).

```bash
# 0.8-unit-wide top-down crop centred on a hole, 640x480 px
forma render --view top --target 1.4,0.5,0 --frame-width 0.8 --size 640x480 --out hole.png part.forma
# arbitrary direction, same thing as a view string
forma render --view "frame dir=-1,1,-0.5 target=0,0,0.35 width=0.6 px=512" --out teeth.png part.forma
# depth pass of the same hole crop, 8 iso-depth contours
forma render --pass depth --stripes 8 --view top --target 1.4,0.5,0 --frame-width 0.8 --size 640x480 --out hole_depth.png part.forma
```

The resolved camera is printed as one line (and as `"frame"` in `--json` output), so the scale is known when comparing against a reference:

```text
frame: dir=[0.0000,0.0000,-1.0000] up=[0.0000,1.0000,0.0000] target=[1.4000,0.5000,0.0000] width=0.8000 height=0.6000 px=640x480 scale=800.00px/unit
```

Screen right is `dir x up`, so views are right-handed (`front` shows +X to the right and +Z up). Unset values are derived from the model: `target` is the centre of its projected bounds and `width` fits the whole model around `target`. Pixel sides are clamped to `16..=2048`. Framed views have no corner label and use the same studio shading as the named views by default; `--pass depth|normal|zebra` renders that pass through the same camera (pixels line up with the studio framed view; the depth pass is normalised to the depth range of the whole framed model, and its legend reports it as `FRAME near=.. far=..`). The MCP `view` string does not take a pass. The `WxH` size and the `--dir`/`--target`/`--frame-width`/`--up` flags are native-only; the `frame ...` view string goes through the shared `forma-core` renderer.

### Diff view (opt-in `forma-views` crate, or `forma diff` with the `views` feature)

`forma-views` is an opt-in workspace crate (excluded from `default-members`, so it adds nothing to `forma` / `forma-mcp`). Build it with `cargo build --release -p forma-views`. The same command is built into `forma` as `forma diff` when forma-cli is built with its `views` feature (`--features forma-cli/views`, which also enables `section` and `labels`); flags and output are identical.

```bash
forma-views diff v1.forma v2.forma --scene --view top --out diff.png
forma-views diff v1.forma v2.forma --scene --sheet --json --dir -1,1,-0.8 --target 1,0.5,0.4 --frame-width 1.5 --out sheet.png
```

It evaluates both scripts, renders them through one shared framed camera (same flags and `frame ...` strings as framed views; the auto-framing covers both versions), compares their depth buffers and writes an image of the *after* model in grey with **green = added** (surface that is new or nearer to the camera) and **red = removed** (surface that is gone or now farther away). `--sheet` writes `before | after | diff` side by side. It prints one summary line and the camera:

```text
diff: changed 1.84% of image (added 0.00%, removed 1.84%; 4822 px, 8.1% of silhouette) bbox=[0.7041,0.2005,0.2047]..[1.2994,0.7948,0.8000] size=[0.5953,0.5943,0.5953] tol=0.0096
frame: dir=[-0.6192,0.6192,-0.4830] up=[-0.3415,0.3415,0.8756] target=[0.0000,0.0000,0.0000] width=4.9333 height=4.9333 px=512x512 scale=103.78px/unit
```

`bbox` is the model-space box of the changed visible surface points (pixel centres, so accurate to about one pixel's footprint). A moved part shows as a red and a green region. Depth changes are caught even when the silhouette does not change (for example a new blind pocket seen from above). `--tol T` sets the depth tolerance in model units (default: one pixel's footprint); isolated single changed pixels are dropped. Changes hidden behind other geometry from the chosen camera are not seen, so diff from a second direction when it matters. `--json` prints the counts, fractions and boxes (`bbox`, `added_bbox`, `removed_bbox`). With `--sheet`, `--pass depth|normal|zebra` (and `--stripes N`) draws the *before* and *after* panels with that [agent-feedback pass](#agent-feedback-passes-native-only) through the shared camera, so both depth panels use one depth range and their greys compare directly; the diff panel and the summary are unchanged. `--pass` without `--sheet` is a usage error. Exit code `0` whether or not anything changed, `1` for script or I/O errors, `2` for usage errors.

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
| CLI `--pass depth\|normal\|zebra` feedback passes | Yes | No | Native CLI only for now; not exposed through MCP or WASM. |
| `.glb`, `.step`, `.3mf`, `.stl`, `.obj`, `.png`, `.svg` | Yes | Yes | Identical exporters and software rasterizer. |
| `.blend` stock-Blender bridge export | Yes | Yes (Node CLI/MCP) | Uses local Blender (`BLENDER_BIN` or `blender` on `PATH`). |
| Built-in `mcp` subcommand | Separate binary (`forma-mcp`) | Yes (`forma-3d mcp`) | Native builds separate `forma` and `forma-mcp` binaries. |
