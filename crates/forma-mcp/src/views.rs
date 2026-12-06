//! Diagnostic PNG views for `export` (no extra schema tokens: they ride on the `view` string).
//!
//! - `view: "section:z=0.25"` — section-cut image; the cut report is returned as text.
//! - `view: "cutaway:y=0"` or `"cutaway:y=0:front"` — parts clipped at the plane, caps coloured.
//! - `view: "labels"` or `"labels:iso_back"` — numbered faces/edges; the selector legend is returned as text.

use forma_core::label_view::LabelOptions;
use forma_core::Scene;
use std::path::Path;
use std::time::Instant;

type ViewResult = Result<(String, Option<Vec<u8>>), String>;

/// Handle a diagnostic `view`, or return `None` for ordinary studio views.
pub fn diagnostic_png(
    scene: &mut Scene,
    path: &Path,
    p: &str,
    part: Option<&str>,
    is_scene: bool,
    size: usize,
    view: &str,
) -> Option<ViewResult> {
    let lower = view.to_ascii_lowercase();
    let (kind, rest) = match lower.split_once(':') {
        Some((k, r)) => (k.to_string(), Some(r.to_string())),
        None => (lower.clone(), None),
    };
    if !matches!(kind.as_str(), "section" | "cutaway" | "labels") {
        return None;
    }
    let t0 = Instant::now();
    let res = (|| -> ViewResult {
        let (bytes, text) = match kind.as_str() {
            "section" => {
                let plane =
                    rest.ok_or("ERR: section view needs a plane, e.g. view=\"section:z=0.25\"")?;
                let (png, cut) = scene
                    .render_section_png_bytes(&plane, part, is_scene, size)
                    .map_err(|e| format!("ERR: {e}"))?;
                (png, cut.summary())
            }
            "cutaway" => {
                let rest =
                    rest.ok_or("ERR: cutaway view needs a plane, e.g. view=\"cutaway:y=0\"")?;
                let (plane, cam) = match rest.split_once(':') {
                    Some((pl, v)) => (pl.to_string(), v.to_string()),
                    None => (rest, "auto".to_string()),
                };
                let png = scene
                    .render_cutaway_png_bytes(&plane, part, is_scene, size, &cam)
                    .map_err(|e| format!("ERR: {e}"))?;
                (png, format!("cutaway {plane} view={cam}"))
            }
            _ => {
                let opts = LabelOptions {
                    view: rest.unwrap_or_else(|| "iso".into()),
                    size,
                    ..LabelOptions::default()
                };
                let sheet = scene
                    .render_labels(part, is_scene, &opts)
                    .map_err(|e| format!("ERR: {e}"))?;
                let legend = sheet.legend();
                (sheet.png, legend)
            }
        };
        std::fs::write(path, &bytes).map_err(|e| format!("ERR: {e}"))?;
        scene.mark_rendered();
        let msg = format!(
            "OK rendered {kind} view '{p}' [{:.2}ms]\n{text}",
            t0.elapsed().as_secs_f64() * 1000.0
        );
        Ok((msg, Some(bytes)))
    })();
    Some(res)
}

#[cfg(test)]
mod tests {
    use super::diagnostic_png;
    use forma_core::Scene;
    use forma_lang::{eval_script, Dialect};

    #[test]
    fn export_view_strings_render_section_cutaway_and_labels() {
        let mut scene = Scene::new();
        eval_script(
            &mut scene,
            Dialect::Pipe,
            "plate = box(2, 2, 0.5) | cut(cyl(0.4, 1))\n",
        )
        .expect("eval");
        let dir = std::env::temp_dir().join(format!("forma_mcp_views_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tmp dir");
        let path = dir.join("v.png");
        let p = path.to_str().expect("utf-8 path");
        assert!(
            diagnostic_png(&mut scene, &path, p, None, false, 256, "iso").is_none(),
            "studio views pass through"
        );
        let (msg, png) = diagnostic_png(&mut scene, &path, p, None, false, 256, "section:z=0")
            .expect("handled")
            .expect("section ok");
        assert!(
            msg.contains("section z=0") && msg.contains("loops=2"),
            "{msg}"
        );
        assert!(png.expect("inline png").starts_with(b"\x89PNG"));
        let (msg, _) = diagnostic_png(&mut scene, &path, p, None, false, 256, "cutaway:y=0:front")
            .expect("handled")
            .expect("cutaway ok");
        assert!(msg.contains("cutaway y=0 view=front"), "{msg}");
        let (msg, _) = diagnostic_png(&mut scene, &path, p, None, false, 256, "labels")
            .expect("handled")
            .expect("labels ok");
        assert!(msg.contains("sel=\"top\""), "{msg}");
        let err = diagnostic_png(&mut scene, &path, p, None, false, 256, "section")
            .expect("handled")
            .expect_err("plane required");
        assert!(err.contains("needs a plane"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
