//! forma: Unix-composable headless 3D modeling CLI for AI agents.
//!
//! Usage:
//!   forma eval [--dialect pipe|compact] [--unit m|cm|mm|um|in|ft] [--strict|--no-strict] [--no-fs] [--allow-import-dir DIR] [--json] [--scene] [--out FILE] [--render PNG] [--draw SVG] [file|-]
//!   forma render [--scene] [--no-fs] [--allow-import-dir DIR] [--size 512] [--view quad|front|back|right|left|top|iso] [--pass studio|depth|normal|zebra] [--stripes N] --out preview.png [file|-]
//!   forma render [--view PRESET] [--dir X,Y,Z] [--target X,Y,Z] [--frame-width W] [--up X,Y,Z] [--size N|WxH] [--pass PASS] --out detail.png [file|-]   (framed view)
//!   forma draw [--scene] [--no-fs] [--allow-import-dir DIR] --out blueprint.svg [file|-]
//!   forma section --plane z=0.25 [--scene|--part NAME] [--out cut.png] [--cutaway cut3d.png] [file|-]   (feature `views`)
//!   forma labels [--scene|--part NAME] [--view iso] [--out labels.png] [file|-]                        (feature `views`)
//!   forma diff <before.forma> <after.forma> --out diff.png [--sheet [--pass PASS]] [framing flags]   (feature `views`)
//!   forma inspect [--unit m|cm|mm|um|in|ft] [--yup|--no-yup] [--json] <file.(glb|obj|stl)>
//!   forma spec [--dialect pipe|compact] [--topic TOPIC] [--gbnf]
//!   forma version | --version | -V

use forma_core::render::passes::{
    render_pass_framed_png_bytes, render_pass_png, ShadingPass, PASS_NAMES,
};
use forma_core::{LintOptions, MeshInvariants, Scene, Unit};
use forma_lang::{
    eval_script, is_invariant_violation_err, spec_topic, Dialect, SPEC_COMPACT, SPEC_PIPE,
    SPEC_PIPE_GBNF,
};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process;

#[cfg(feature = "views")]
mod views;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "forma {VERSION} — pure-Rust headless 3D polyhedral modeling engine for AI agents\n\
         \n\
         USAGE:\n\
           forma eval [--scene] [--out FILE] [--render PNG] [--view VIEW] [--pass PASS] [--stripes N] [--size 512] [--draw SVG] [--unit UNIT] [--strict|--no-strict] [--no-fs] [--allow-import-dir DIR] [--critique] [--raw-box] [--json] [--dialect pipe|compact] [file|-]\n\
           forma lint [--unit UNIT] [--strict|--no-strict] [--no-fs] [--allow-import-dir DIR] [--raw-box] [--json] [--dialect pipe|compact] [file|-]\n\
           forma render [--scene] [--no-fs] [--allow-import-dir DIR] [--size 512] [--view quad|front|back|right|left|top|iso] [--pass PASS] [--stripes N] --out preview.png [file|-]\n\
           forma draw [--scene] [--no-fs] [--allow-import-dir DIR] --out blueprint.svg [file|-]\n\
           forma section --plane PLANE [--scene|--part NAME] [--size 768] [--out cut.png] [--cutaway cut3d.png] [--view auto] [--json] [file|-]  (build with --features views)\n\
           forma labels [--scene|--part NAME] [--view VIEW] [--size 768] [--max-faces 40] [--max-edges 16] [--no-edges] [--out labels.png] [--json] [file|-]  (build with --features views)\n\
           forma diff <before.forma> <after.forma> --out diff.png [--sheet [--pass PASS]] [--json] [--scene] [--view VIEW] [--dir ..] [--target ..] [--frame-width W] [--size N|WxH] [--tol T]  (build with --features views; see `forma diff --help`)\n\
           forma inspect [--unit m|cm|mm|um|in|ft] [--yup|--no-yup] [--json] <file.(glb|obj|stl)>\n\
           forma spec [--dialect pipe|compact] [--topic deform|curves|uv|remesh|scene] [--gbnf]\n\
           forma version | --version | -V\n\
           forma --help\n\
         \n\
         KEY OPTIONS:\n\
           --scene               Export/render/draw ALL named parts together\n\
                                 (default without --scene exports ONLY the last-modified part)\n\
           --out, -o FILE        Export mesh (.glb, .obj, .stl, .3mf, .step, .blend)\n\
           --render PNG          Render studio preview PNG (combine with --scene for full assembly)\n\
           --view VIEW           Preview angle: quad|front|back|right|left|top|iso (default: quad)\n\
           --pass PASS           Preview pass: studio|depth|normal|zebra (default: studio); depth = greyscale\n\
                                 distance (white=near), normal = world normals as RGB, zebra = reflection\n\
                                 stripes (kinks show ripples/facets); prints a legend with near/far\n\
                                 (works with named views and framed views)\n\
           --stripes N           Zebra stripe count (default: 12) or depth contour lines (default: 0)\n\
           --size PX             Preview PNG size in pixels (default: 512; WxH allowed for framed views)\n\
           --draw SVG            Emit 3-view orthographic blueprint SVG (combine with --scene for full assembly)\n\
           --unit, -u UNIT       Model unit: m|cm|mm|um|in|ft (default: m)\n\
           --strict/--no-strict  Enforce watertight manifold geometry (default: --strict)\n\
           --critique            Run deterministic craftsmanship lint & assembly contact checks\n\
           --plane PLANE         section: x|y|z[=OFFSET] (no offset = mid-plane) or NX,NY,NZ@OFFSET\n\
           --cutaway PNG         section: also render the parts clipped at the plane, caps coloured\n\
           --part NAME           section/labels: show one named part (default: last part)\n\
           --json                Emit machine-readable JSON observation to stdout\n\
         \n\
         FRAMED VIEW (any of these switches --render / `forma render` to one orthographic camera):\n\
           --dir X,Y,Z|PRESET    View direction, camera -> scene; presets front|back|right|left|top|bottom|iso\n\
                                 (a named --view is the preset when --dir is absent; default iso)\n\
           --target X,Y,Z        Model point at the image centre (default: centre of the model)\n\
           --frame-width W       Image width in model units (default: fit the model around --target)\n\
           --up X,Y,Z            Screen-up hint (default +Z; +Y when looking straight up or down)\n\
                                 Same as --view \"frame dir=.. target=.. width=.. up=.. px=WxH\" (MCP view too).\n\
                                 Prints a `frame:` line with the resolved camera and px/unit scale.\n\
         \n\
         EXAMPLES:\n\
           forma eval --scene --out scene.glb --render preview.png scene.forma\n\
           forma render --view top --target 1.4,0.5,0 --frame-width 0.8 --size 640x480 --out hole.png part.forma\n\
           forma render --pass zebra --stripes 16 --view iso --out zebra.png part.forma\n\
           forma render --pass depth --stripes 8 --view top --target 1.4,0.5,0 --frame-width 0.8 --out hole_depth.png part.forma\n\
           forma spec --topic deform     # also: curves, uv, remesh, scene\n\
           forma section --scene --plane y=0 --out cut.png --cutaway cut3d.png case.forma\n\
           forma labels --view iso --out labels.png part.forma   # tags + selector legend on stdout\n\
         \n\
         EXIT CODES:\n\
           0  Success\n\
           1  Script, I/O, or export error\n\
           2  Invalid CLI usage or flag\n\
           3  Strict manifold/invariant check failed"
    );
}

/// Build the framed-view request from `--view "frame ..."` and/or the framing flags
/// (`--dir/--target/--frame-width/--up`, `--size WxH`). A named `--view` becomes the preset
/// direction. Returns `None` when no framing was asked for (studio views stay unchanged).
fn framed_view_request(
    render_view: &str,
    view_set: bool,
    frame_flags: &[String],
    frame_px: Option<(usize, usize)>,
) -> Result<Option<forma_core::render::Frame>, String> {
    let view_is_frame = forma_core::render::is_frame_spec(render_view);
    if !view_is_frame && frame_flags.is_empty() && frame_px.is_none() {
        return Ok(None);
    }
    let mut spec = if view_is_frame {
        render_view.to_string()
    } else {
        "frame".to_string()
    };
    if view_set && !view_is_frame {
        if forma_core::render::frame_preset_dir(render_view).is_none() {
            return Err(format!(
                "--view '{render_view}' cannot be combined with framing flags (use front|back|right|left|top|bottom|iso)"
            ));
        }
        if !frame_flags.iter().any(|f| f.starts_with("dir=")) {
            spec.push_str(" dir=");
            spec.push_str(render_view);
        }
    }
    for f in frame_flags {
        spec.push(' ');
        spec.push_str(f);
    }
    if let Some((w, h)) = frame_px {
        spec.push_str(&format!(" px={w}x{h}"));
    }
    forma_core::render::Frame::parse(&spec).map(Some)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" || args[0] == "help" {
        print_help();
        return;
    }

    match args[0].as_str() {
        "version" | "--version" | "-V" => {
            println!("forma {VERSION}");
            return;
        }
        "spec" => {
            let mut dialect = Dialect::Pipe;
            let mut gbnf = false;
            let mut topic: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--dialect" | "-d" => {
                        if i + 1 >= args.len() {
                            eprintln!("ERR: --dialect requires value (pipe|compact)");
                            process::exit(2);
                        }
                        dialect = Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
                            eprintln!("ERR: {e}");
                            process::exit(2);
                        });
                        i += 2;
                    }
                    "--topic" | "-t" => {
                        if i + 1 >= args.len() {
                            eprintln!("ERR: --topic requires value (deform|curves|uv|remesh|scene)");
                            process::exit(2);
                        }
                        topic = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--gbnf" => {
                        gbnf = true;
                        i += 1;
                    }
                    arg if arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `forma spec`. Run `forma --help`.");
                        process::exit(2);
                    }
                    arg if topic.is_none() => {
                        topic = Some(arg.to_string());
                        i += 1;
                    }
                    arg => {
                        eprintln!("ERR: unexpected argument '{arg}' for `forma spec`. Run `forma --help`.");
                        process::exit(2);
                    }
                }
            }
            if let Some(t) = topic {
                match spec_topic(&t) {
                    Ok(s) => println!("{s}"),
                    Err(e) => {
                        eprintln!("ERR: {e}");
                        process::exit(2);
                    }
                }
            } else if gbnf {
                println!("{SPEC_PIPE_GBNF}");
            } else {
                println!(
                    "{}",
                    match dialect {
                        Dialect::Pipe => SPEC_PIPE,
                        Dialect::Compact => SPEC_COMPACT,
                    }
                );
            }
            return;
        }
        "inspect" => {
            let mut unit = Unit::default();
            let mut as_json = false;
            let mut yup: Option<bool> = None;
            let mut mesh_file: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--unit" | "-u" => {
                        if i + 1 >= args.len() {
                            eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
                            process::exit(2);
                        }
                        unit = Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
                            eprintln!("ERR: {e}");
                            process::exit(2);
                        });
                        i += 2;
                    }
                    "--json" => {
                        as_json = true;
                        i += 1;
                    }
                    "--yup" => {
                        yup = Some(true);
                        i += 1;
                    }
                    "--no-yup" => {
                        yup = Some(false);
                        i += 1;
                    }
                    arg if arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `forma inspect`. Run `forma --help`.");
                        process::exit(2);
                    }
                    arg if mesh_file.is_none() => {
                        mesh_file = Some(arg.to_string());
                        i += 1;
                    }
                    arg => {
                        eprintln!("ERR: unexpected extra argument '{arg}' for `forma inspect`");
                        process::exit(2);
                    }
                }
            }
            let Some(path_str) = mesh_file else {
                eprintln!("ERR: `forma inspect` requires a mesh file (.glb, .obj, or .stl)");
                process::exit(2);
            };
            let path = PathBuf::from(&path_str);
            let t0 = std::time::Instant::now();
            match forma_core::import::import_mesh_with_opts(&path, yup) {
                Ok(mesh) => {
                    let inv = MeshInvariants::compute(&mesh);
                    let feats = forma_core::features::extract_features(&mesh);
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("mesh");
                    let text = format!(
                        "OK [{ms:.2}ms]\n{}\n{}",
                        inv.summary_line(name),
                        feats.summary(name, unit)
                    );
                    if as_json {
                        println!(
                            "{}",
                            serde_json::json!({
                                "ok": true,
                                "elapsed_ms": ms,
                                "part": name,
                                "unit": unit.symbol(),
                                "invariants": inv,
                                "features": feats,
                                "text": text,
                            })
                        );
                    } else {
                        println!("{text}");
                    }
                }
                Err(e) => {
                    if as_json {
                        println!("{}", serde_json::json!({ "ok": false, "error": e }));
                    } else {
                        eprintln!("ERR: {e}");
                    }
                    process::exit(1);
                }
            }
            return;
        }
        "eval" | "lint" | "render" | "draw" => {}
        #[cfg(feature = "views")]
        "section" | "labels" => views::run(&args),
        #[cfg(feature = "views")]
        "diff" => {
            forma_views::cli::run_diff("forma", &args);
            return;
        }
        #[cfg(not(feature = "views"))]
        "section" | "labels" | "diff" => {
            eprintln!(
                "ERR: `forma {}` needs the `views` feature: cargo build --release -p forma-cli --features views",
                args[0]
            );
            process::exit(2);
        }
        other => {
            eprintln!("ERR: unknown subcommand '{other}'. Run `forma --help`.");
            process::exit(2);
        }
    }

    let is_lint_cmd = args[0] == "lint";
    let is_render_cmd = args[0] == "render";
    let is_draw_cmd = args[0] == "draw";
    let mut dialect = Dialect::Pipe;
    let mut unit: Option<Unit> = None;
    let mut strict = true;
    let mut allow_fs_import = true;
    let mut fs_import_root: Option<PathBuf> = None;
    let mut critique = is_lint_cmd;
    let mut include_raw_box = false;
    let mut as_json = false;
    let mut export_scene = false;
    let mut out_path: Option<PathBuf> = None;
    let mut render_path: Option<PathBuf> = None;
    let mut draw_path: Option<PathBuf> = None;
    let mut render_size: usize = 512;
    let mut render_view: String = "quad".into();
    let mut view_set = false;
    let mut frame_flags: Vec<String> = Vec::new();
    let mut frame_px: Option<(usize, usize)> = None;
    let mut render_pass: String = "studio".into();
    let mut render_stripes: Option<u32> = None;
    let mut in_file: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dialect" | "-d" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --dialect requires value (pipe|compact)");
                    process::exit(2);
                }
                dialect = Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--unit" | "-u" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
                    process::exit(2);
                }
                unit = Some(Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                }));
                i += 2;
            }
            "--out" | "-o" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --out requires path");
                    process::exit(2);
                }
                if is_render_cmd {
                    render_path = Some(PathBuf::from(&args[i + 1]));
                } else if is_draw_cmd {
                    draw_path = Some(PathBuf::from(&args[i + 1]));
                } else {
                    out_path = Some(PathBuf::from(&args[i + 1]));
                }
                i += 2;
            }
            "--render" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --render requires PNG path");
                    process::exit(2);
                }
                render_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--draw" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --draw requires SVG path");
                    process::exit(2);
                }
                draw_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--size" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --size requires pixel integer");
                    process::exit(2);
                }
                if args[i + 1].to_ascii_lowercase().contains('x') {
                    // WxH: only for framed views (a WxH size switches rendering to a framed view).
                    let px = forma_core::render::parse_frame_px(&args[i + 1]).unwrap_or_else(|e| {
                        eprintln!("ERR: invalid --size '{}': {e}", args[i + 1]);
                        process::exit(2);
                    });
                    frame_px = Some(px);
                } else {
                    render_size = args[i + 1].parse().unwrap_or_else(|_| {
                        eprintln!("ERR: invalid --size '{}': expected positive integer", args[i + 1]);
                        process::exit(2);
                    });
                }
                i += 2;
            }
            "--view" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --view requires value (quad|front|back|right|left|top|iso)");
                    process::exit(2);
                }
                render_view = args[i + 1].clone();
                view_set = true;
                i += 2;
            }
            "--dir" | "--target" | "--frame-width" | "--ortho-scale" | "--up" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: {} requires a value", args[i]);
                    process::exit(2);
                }
                let key = match args[i].as_str() {
                    "--dir" => "dir",
                    "--target" => "target",
                    "--up" => "up",
                    _ => "width",
                };
                if args[i + 1].chars().any(char::is_whitespace) {
                    eprintln!("ERR: {} value must not contain spaces (use X,Y,Z)", args[i]);
                    process::exit(2);
                }
                frame_flags.push(format!("{key}={}", args[i + 1]));
                i += 2;
            }
            "--pass" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --pass requires value ({PASS_NAMES})");
                    process::exit(2);
                }
                render_pass = args[i + 1].clone();
                i += 2;
            }
            "--stripes" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: --stripes requires a positive integer");
                    process::exit(2);
                }
                render_stripes = Some(args[i + 1].parse().unwrap_or_else(|_| {
                    eprintln!(
                        "ERR: invalid --stripes '{}': expected positive integer",
                        args[i + 1]
                    );
                    process::exit(2);
                }));
                i += 2;
            }
            "--strict" => {
                strict = true;
                i += 1;
            }
            "--no-strict" => {
                strict = false;
                i += 1;
            }
            "--no-fs" => {
                allow_fs_import = false;
                i += 1;
            }
            "--allow-import-dir" | "--fs-root" => {
                if i + 1 >= args.len() {
                    eprintln!("ERR: {} requires a directory path", args[i]);
                    process::exit(2);
                }
                fs_import_root = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--critique" => {
                critique = true;
                i += 1;
            }
            "--raw-box" => {
                include_raw_box = true;
                i += 1;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--scene" => {
                export_scene = true;
                i += 1;
            }
            arg if arg.starts_with('-') && arg != "-" => {
                eprintln!("ERR: unknown flag '{arg}'. Run `forma --help`.");
                process::exit(2);
            }
            arg => {
                if in_file.is_some() {
                    eprintln!("ERR: unexpected extra input file '{arg}' (only one script file is accepted)");
                    process::exit(2);
                }
                in_file = Some(arg.to_string());
                i += 1;
            }
        }
    }

    if is_render_cmd && render_path.is_none() {
        eprintln!("ERR: `forma render` requires `--out preview.png`");
        process::exit(2);
    }
    if is_draw_cmd && draw_path.is_none() {
        eprintln!("ERR: `forma draw` requires `--out blueprint.svg`");
        process::exit(2);
    }
    let shading_pass = ShadingPass::parse(&render_pass, render_stripes).unwrap_or_else(|e| {
        eprintln!("ERR: {e}");
        process::exit(2);
    });
    let mut pass_summary: Option<String> = None;

    // Framed view: `--view "frame ..."`, or any framing flag (a named --view becomes the preset dir).
    let frame_req = framed_view_request(&render_view, view_set, &frame_flags, frame_px)
        .unwrap_or_else(|e| {
            eprintln!("ERR: {e}");
            process::exit(2);
        });
    let mut frame_note: Option<String> = None;

    let src = match in_file.as_deref() {
        None | Some("-") => {
            let mut buf = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut buf) {
                eprintln!("ERR: stdin read failed: {e}");
                process::exit(1);
            }
            buf
        }
        Some(path) => match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("ERR: cannot read '{path}': {e}");
                process::exit(1);
            }
        },
    };

    let mut scene = Scene::new();
    scene.strict_manifold = strict;
    scene.allow_fs_import = allow_fs_import;
    scene.fs_import_root = fs_import_root;
    if let Some(u) = unit {
        scene.unit = u;
    }

    match eval_script(&mut scene, dialect, &src) {
        Ok(obs) => {
            let total_objs = scene.part_names().len() + scene.total_instance_count();
            let wrote_any = out_path.is_some() || render_path.is_some() || draw_path.is_some();
            if !export_scene && wrote_any && total_objs > 1 {
                let last = scene.last_part_name().unwrap_or("last");
                eprintln!(
                    "NOTE: scene has {total_objs} objects, but exported/rendered only the last part ('{last}') because --scene was not set. Pass --scene to export/render all {total_objs} objects together."
                );
            }
            let fail_output = |msg: String| -> ! {
                if as_json {
                    println!("{}", serde_json::json!({ "ok": false, "error": msg }));
                } else {
                    eprintln!("ERR: {msg}");
                }
                process::exit(1);
            };
            if let Some(ref out) = out_path {
                if export_scene {
                    if let Err(e) = scene.export_scene_path(out) {
                        fail_output(format!("scene export failed: {e}"));
                    }
                } else if let Err(e) = scene.export(out, None) {
                    fail_output(format!("export failed: {e}"));
                }
            }
            if let (Some(png), Some(frame)) = (render_path.as_ref(), frame_req.as_ref()) {
                // Framed view, studio shading or an agent-feedback pass through the same camera.
                let mesh = if export_scene {
                    scene.merged_scene_mesh()
                } else {
                    scene.merged_mesh(None)
                };
                let res = mesh.map_err(|e| e.to_string()).and_then(|mesh| {
                    let cam = forma_core::render::resolve_frame(frame, &[&mesh], render_size)?;
                    let (bytes, summary) = match shading_pass {
                        Some(pass) => {
                            let (bytes, report) = render_pass_framed_png_bytes(&mesh, &cam, pass)?;
                            (bytes, Some(report.summary()))
                        }
                        None => (
                            forma_core::render::render_framed_png_bytes(&mesh, &cam)?,
                            None,
                        ),
                    };
                    std::fs::write(png, bytes)
                        .map_err(|e| format!("create {}: {e}", png.display()))?;
                    Ok((cam.describe(), summary))
                });
                match res {
                    Ok((note, summary)) => {
                        frame_note = Some(note);
                        pass_summary = summary;
                    }
                    Err(e) => fail_output(format!("render failed: {e}")),
                }
            } else if let (Some(png), Some(pass)) = (&render_path, shading_pass) {
                match render_shading_pass(
                    &scene,
                    export_scene,
                    png,
                    render_size,
                    &render_view,
                    pass,
                ) {
                    Ok(summary) => pass_summary = Some(summary),
                    Err(e) => fail_output(format!("render failed: {e}")),
                }
            } else if let Some(ref png) = render_path {
                let res = if export_scene {
                    scene.render_preview_scene_view(png, render_size, &render_view)
                } else {
                    scene.render_preview_view(png, None, render_size, &render_view)
                };
                if let Err(e) = res {
                    fail_output(format!("render failed: {e}"));
                }
            }
            if let Some(ref svg) = draw_path {
                let res = if export_scene {
                    scene.export_blueprint_svg_scene(svg)
                } else {
                    scene.export_blueprint_svg(svg, None)
                };
                if let Err(e) = res {
                    fail_output(format!("draw failed: {e}"));
                }
            }
            let lint_report = if critique {
                let opts = LintOptions {
                    include_raw_box,
                    ..Default::default()
                };
                Some(scene.lint(opts))
            } else {
                None
            };
            if let (true, Some(ref s)) = (as_json, &pass_summary) {
                eprintln!("{s}");
            }
            if is_lint_cmd {
                let rep = lint_report.expect("is_lint_cmd forces critique = true");
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string(&rep)
                            .expect("LintReport serialization is infallible")
                    );
                } else {
                    println!("{}", rep.full_text());
                }
            } else if as_json && frame_note.is_some() {
                let mut val =
                    serde_json::to_value(&obs).expect("Observation serialization is infallible");
                if let Some(obj) = val.as_object_mut() {
                    if let Some(rep) = lint_report {
                        obj.insert(
                            "lint".into(),
                            serde_json::to_value(&rep)
                                .expect("LintReport serialization is infallible"),
                        );
                    }
                    obj.insert("frame".into(), serde_json::json!(frame_note));
                }
                println!("{}", val);
            } else if as_json {
                if let Some(rep) = lint_report {
                    let mut val = serde_json::to_value(&obs)
                        .expect("Observation serialization is infallible");
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert(
                            "lint".into(),
                            serde_json::to_value(&rep)
                                .expect("LintReport serialization is infallible"),
                        );
                    }
                    println!("{}", val);
                } else {
                    println!(
                        "{}",
                        serde_json::to_string(&obs)
                            .expect("Observation serialization is infallible")
                    );
                }
            } else {
                println!("{}", obs.text);
                if let Some(ref note) = frame_note {
                    println!("frame: {note}");
                }
                if let Some(ref s) = pass_summary {
                    println!("{s}");
                }
                if let Some(rep) = lint_report {
                    if let Some(crit) = rep.critique_text() {
                        println!("{crit}");
                    }
                }
            }
            if strict && !obs.ok {
                process::exit(3);
            }
        }
        Err(e) => {
            if as_json {
                println!("{}", serde_json::json!({ "ok": false, "error": e }));
            } else {
                eprintln!("ERR: {e}");
            }
            if strict && is_invariant_violation_err(&e) {
                process::exit(3);
            }
            process::exit(1);
        }
    }
}

/// Render a non-studio agent-feedback pass (depth / normal / zebra) and return its legend.
fn render_shading_pass(
    scene: &Scene,
    all_parts: bool,
    png: &Path,
    size: usize,
    view: &str,
    pass: ShadingPass,
) -> Result<String, String> {
    let mesh = if all_parts {
        scene.merged_scene_mesh()
    } else {
        scene.merged_mesh(None)
    }
    .map_err(|e| e.to_string())?;
    render_pass_png(&mesh, png, size, view, pass).map(|r| r.summary())
}
