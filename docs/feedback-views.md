# Agent feedback views

This fork adds five render features for an agent that corrects a model from images: it renders the model, compares the picture with a reference or with its intent, edits the script, and renders again. Each feature answers one question the studio preview answers badly. All of them are deterministic (same script, same bytes) and pure Rust, with no new dependencies.

| Feature | Command | Build |
| --- | --- | --- |
| Framed view | `forma render --dir/--target/--frame-width/--size WxH` | default |
| Feedback passes | `forma render --pass depth\|normal\|zebra` | default |
| Diff view | `forma-views diff` or `forma diff` | opt-in |
| Section view | `forma section` | opt-in (`views` feature) |
| Labelled view | `forma labels` | opt-in (`views` feature) |

Without the new flags, `forma render`, `forma eval --render` and the MCP `export`/`eval` previews produce the same bytes as upstream.

## Framed view: look at one region from any direction

Use it when a detail is too small in the four-view preview, or when the render has to line up with a crop of a reference image. One orthographic camera with a chosen view direction, target point, frame width (in model units) and pixel size. The resolved camera, including the pixels-per-unit scale, is printed as a `frame:` line so measurements in the image can be converted back to model units.

```bash
forma render --view top --target 1.4,0.5,0 --frame-width 0.8 --size 640x480 --out hole.png part.forma
```

The same camera can be written as a view string, `--view "frame dir=top target=1.4,0.5,0 width=0.8 px=640x480"`, which is also accepted by the MCP `eval`/`export` `view` argument (no schema change). Details: [CLI reference, Framed views](reference/cli.md#framed-views-any-region-any-orthographic-camera).

Limits: orthographic only (no perspective); pixel sides are clamped to 16..2048; no corner label in the image.

## Feedback passes: show the shape, not the lighting

Use them when the studio shading hides the error. `depth` shows recesses and steps as grey levels (white = near) and can add iso-depth contour lines; `normal` encodes surface orientation as colour, so a face that is tilted the wrong way changes colour; `zebra` draws reflection stripes, which bend smoothly on a smooth surface and kink or break at ripples, facets and tangent breaks. Each pass prints a legend; the depth legend gives near/far per view in model units.

```bash
forma render --pass depth --stripes 8 --view front --out depth.png part.forma
```

Passes use the same cameras and framing as the studio render, so pixels line up between a studio image and a pass image. They also work through a framed camera (`--pass zebra --view iso --target ... --frame-width ...`). Details: [CLI reference, Agent-feedback passes](reference/cli.md#agent-feedback-passes-native-only).

Limits: native CLI only (not the MCP `view` string, not the WASM CLI); all faces are drawn opaque, materials and transparency are ignored; the depth pass is normalised to the whole model's depth range, so in a tight framed crop the visible grey range can be small (add `--stripes` contours); normals come from the mesh's auto-smooth angle, so a `flat()` mesh shows one tone per facet (the legend says so).

## Diff view: what changed between two versions

Use it after an edit, to check that the edit changed what was intended and nothing else (a part that vanished, moved, or grew). Both scripts are rendered through one shared camera; the image marks added surface green and removed surface red, and one summary line gives the changed fraction of the image and the model-space bounding box of the change.

```bash
forma-views diff v1.forma v2.forma --scene --view top --out diff.png
```

`--sheet` writes `before | after | diff` side by side; with `--sheet`, `--pass depth|normal|zebra` draws the before and after panels with that pass (one depth range for both, so the greys compare directly). The camera flags are the framed-view flags. Details: [CLI reference, Diff view](reference/cli.md#diff-view-opt-in-forma-views-crate-or-forma-diff-with-the-views-feature).

Limits: it compares depth buffers from one direction, so changes hidden behind other geometry are not seen (diff from a second direction); a change smaller than the tolerance (default one pixel's footprint) or a single isolated pixel is ignored; materials and colours are not compared.

## Section view: see inside

Use it to check wall thickness, hollows, internal features and clearances that no outside view shows. `forma section` cuts the shown parts with a plane and draws the cross-section with a labelled grid in model units and a scale bar; `--cutaway` also renders a 3D view of the parts clipped at the plane with coloured caps. It prints area, loop count, perimeter and bounds per part.

```bash
forma section --scene --plane y=0 --out cut.png --cutaway cut3d.png case.forma
```

Planes are `x|y|z=OFFSET`, a bare axis (mid-plane), or `NX,NY,NZ@OFFSET`. With `forma-mcp` built with the `views` feature, `export` accepts the view strings `"section:z=0.25"` and `"cutaway:y=0"`. Details: [CLI reference, section](reference/cli.md#section).

Limits: one plane per call; the cutaway is a studio view, not a framed camera; a plane that misses every part exits with code 1.

## Labelled view: name what you see

Use it to turn "that face" in an image into a selector the script can use. `forma labels` renders a view with numbered face tags (`F7`) and edge tags (`E25`) and prints, for each tag, a selector string for `extrude`, `inset`, `mat`, `color` or `bevel`, whether that selector picks exactly the tagged geometry, and the tag's centre, normal and size.

```bash
forma labels --part case --view iso --out labels.png case.forma
```

Selectors are built from the built-in selectors joined with `&` (for example `top&z<0.15`); the `&` syntax and the edge coordinate thresholds (`x>v`, `z<v`) are part of the language in every build, not only with the `views` feature. With `forma-mcp` built with `views`, `export` accepts `"labels"` and `"labels:iso_back"`. Details: [CLI reference, labels](reference/cli.md#labels).

Limits: selectors describe the current mesh, so re-run `labels` after any edit; some tags only get an inexact selector (the legend says how many extra faces or edges it matches); instances are drawn but not labelled; only visible tags are listed, capped by `--max-faces` / `--max-edges`.

## Building the opt-in parts

The default build (`cargo build --release -p forma-cli -p forma-mcp`) contains the framed view and the passes. The rest is opt-in so the default binaries keep their size:

```bash
# forma section, forma labels and forma diff in the forma binary; section/cutaway/labels in forma-mcp
cargo build --release -p forma-cli -p forma-mcp --features forma-cli/views,forma-mcp/views
# standalone diff binary only
cargo build --release -p forma-views
```

A default `forma` answers `section`, `labels` and `diff` with exit code 2 and the build hint. The `views` feature of forma-cli pulls in the `forma-views` crate; the `views` feature of forma-mcp does not (MCP has no diff tool).

Binary sizes on Linux x86-64 for this merge, in bytes (`release` = `cargo build --release`; `static-release` = the workspace's LTO + stripped profile):

| Binary | Profile | Upstream `e2c7948` | This fork, default | This fork, `views` |
| --- | --- | --- | --- | --- |
| `forma` | `release` | 3,914,904 | 4,005,048 (+90,144) | 4,452,592 (+537,688) |
| `forma` | `static-release` | 3,021,904 | 3,084,336 (+62,432) | 3,411,816 (+389,912) |
| `forma-mcp` | `release` | 3,936,496 | 3,985,752 (+49,256) | 4,308,368 (+371,872) |
| `forma-mcp` | `static-release` | 2,983,728 | 3,013,104 (+29,376) | 3,269,368 (+285,640) |
| `forma-views` | `release` / `static-release` | n/a | 3,331,640 / 2,544,672 | n/a |

The default-build growth is the framed view and the passes; the `views` growth in `forma` includes `forma diff`.

## Tests

```bash
cargo test --release -p forma-core -p forma-cli -p forma-mcp -p forma-views
cargo test --release -p forma-cli -p forma-mcp --features forma-cli/views,forma-mcp/views
```
