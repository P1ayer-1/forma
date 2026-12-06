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
| `--size <px>` | `512` | Yes | Yes | Output PNG dimension in pixels (`quad` renders 4-view preview at `size`). Native: `WxH` (e.g. `640x480`) selects a framed view of that size. |
| `--dir <x,y,z\|preset>` | `iso` | Yes | No | Framed view: direction the camera looks along (camera to scene), or `front`/`back`/`right`/`left`/`top`/`bottom`/`iso`. A named `--view` is used as the preset when `--dir` is absent. |
| `--target <x,y,z>` | model centre | Yes | No | Framed view: model point placed at the image centre. |
| `--frame-width <w>` (alias `--ortho-scale`) | fit model | Yes | No | Framed view: image width in model units (orthographic). |
| `--up <x,y,z>` | `+Z` (`+Y` looking straight up/down) | Yes | No | Framed view: screen-up hint. |
| `--draw <path.svg>` | None | Yes | Yes | Emit 3-view orthographic SVG engineering drawing. |
| `[file\|-]` | stdin | Yes | Yes | Script file path; reads stdin when omitted or `-`. |

## `render`, `draw`, and `spec` options

### `render`

- Native: `forma render [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] [--view quad|front|back|right|left|top|iso] [--size 512] --out preview.png [file|-]`
- WASM: `forma-3d render [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] [--view quad|front|back|right|left|top|iso] [--size 512] --out preview.png [file|-]`

### Framed views (any region, any orthographic camera)

A framed view renders one orthographic camera with a chosen direction, target point, frame width and pixel size, so a small detail can fill the image (for example to compare it with a crop of a reference image). Any of `--dir`, `--target`, `--frame-width`, `--up` or a `WxH` `--size` switches `--render` / `render` to a framed view; without them nothing changes. The same camera can be passed as a view string, `--view "frame dir=.. target=.. width=.. up=.. px=WxH"`, which is also accepted by the MCP `eval`/`export` `view` argument (no schema change; the MCP result echoes the camera).

```bash
# 0.8-unit-wide top-down crop centred on a hole, 640x480 px
forma render --view top --target 1.4,0.5,0 --frame-width 0.8 --size 640x480 --out hole.png part.forma
# arbitrary direction, same thing as a view string
forma render --view "frame dir=-1,1,-0.5 target=0,0,0.35 width=0.6 px=512" --out teeth.png part.forma
```

The resolved camera is printed as one line (and as `"frame"` in `--json` output), so the scale is known when comparing against a reference:

```text
frame: dir=[0.0000,0.0000,-1.0000] up=[0.0000,1.0000,0.0000] target=[1.4000,0.5000,0.0000] width=0.8000 height=0.6000 px=640x480 scale=800.00px/unit
```

Screen right is `dir x up`, so views are right-handed (`front` shows +X to the right and +Z up). Unset values are derived from the model: `target` is the centre of its projected bounds and `width` fits the whole model around `target`. Pixel sides are clamped to `16..=2048`. Framed views have no corner label and use the same studio shading as the named views. The `WxH` size and the `--dir`/`--target`/`--frame-width`/`--up` flags are native-only; the `frame ...` view string goes through the shared `forma-core` renderer.

### Diff view (opt-in `forma-views` crate)

`forma-views` is an opt-in workspace crate (excluded from `default-members`, so it adds nothing to `forma` / `forma-mcp`). Build it with `cargo build --release -p forma-views`.

```bash
forma-views diff v1.forma v2.forma --scene --view top --out diff.png
forma-views diff v1.forma v2.forma --scene --sheet --json --dir -1,1,-0.8 --target 1,0.5,0.4 --frame-width 1.5 --out sheet.png
```

It evaluates both scripts, renders them through one shared framed camera (same flags and `frame ...` strings as framed views; the auto-framing covers both versions), compares their depth buffers and writes an image of the *after* model in grey with **green = added** (surface that is new or nearer to the camera) and **red = removed** (surface that is gone or now farther away). `--sheet` writes `before | after | diff` side by side. It prints one summary line and the camera:

```text
diff: changed 1.84% of image (added 0.00%, removed 1.84%; 4822 px, 8.1% of silhouette) bbox=[0.7041,0.2005,0.2047]..[1.2994,0.7948,0.8000] size=[0.5953,0.5943,0.5953] tol=0.0096
frame: dir=[-0.6192,0.6192,-0.4830] up=[-0.3415,0.3415,0.8756] target=[0.0000,0.0000,0.0000] width=4.9333 height=4.9333 px=512x512 scale=103.78px/unit
```

`bbox` is the model-space box of the changed visible surface points (pixel centres, so accurate to about one pixel's footprint). A moved part shows as a red and a green region. Depth changes are caught even when the silhouette does not change (for example a new blind pocket seen from above). `--tol T` sets the depth tolerance in model units (default: one pixel's footprint); isolated single changed pixels are dropped. Changes hidden behind other geometry from the chosen camera are not seen, so diff from a second direction when it matters. `--json` prints the counts, fractions and boxes (`bbox`, `added_bbox`, `removed_bbox`). Exit code `0` whether or not anything changed, `1` for script or I/O errors, `2` for usage errors.

### `draw`

- Native: `forma draw [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] --out blueprint.svg [file|-]`
- WASM: `forma-3d draw [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--scene] --out blueprint.svg [file|-]`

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
