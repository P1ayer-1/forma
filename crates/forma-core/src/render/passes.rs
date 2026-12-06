//! Agent-feedback shading passes for the software preview renderer.
//!
//! The studio preview is tuned to look pleasant; these passes are tuned to make geometry errors
//! obvious to a vision model that corrects a modelling script from renders:
//!
//! - [`ShadingPass::Depth`]: greyscale distance along the view direction, normalised per view
//!   to the model's own near/far extent (white = nearest point, dark grey = farthest point,
//!   black = background). A recess reads as a darker patch, a boss as a lighter one.
//! - [`ShadingPass::Normal`]: world-space unit shading normals as RGB (`R=+X`, `G=+Y`, `B=+Z`).
//! - [`ShadingPass::Zebra`]: reflection stripes driven by per-pixel interpolated shading
//!   normals, so ripples, faceting and curvature or tangent breaks show up as wavy, kinked or
//!   broken stripes.
//!
//! Every pass uses exactly the same cameras, framing and views as the studio render (so the
//! images line up pixel for pixel), is deterministic (single-threaded, no randomness), and
//! treats every face as opaque (transparency, materials and feature-edge overlays are ignored).
//!
//! Shading normals come from [`PolyMesh::compute_corner_normals`]: with the default auto-smooth
//! angle the corners of curved surfaces carry smoothed normals, which these passes interpolate
//! per pixel (Phong-style) and re-normalise. A mesh shaded `flat` has one normal per face, so
//! every facet renders as one uniform tone; [`PassReport::summary`] says so.

use super::{encode_png_rgb, project_view_bounds, FrameCamera, Framebuffer, OrthoCam, ViewSpec};
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// Default number of dark zebra stripes across a full sphere.
pub const DEFAULT_ZEBRA_STRIPES: u32 = 12;
/// Upper bound for `--stripes` (beyond this stripes alias into noise at preview sizes).
pub const MAX_STRIPES: u32 = 256;
/// Accepted pass names, for help and error text.
pub const PASS_NAMES: &str = "studio|depth|normal|zebra";

const BG_DARK: [u8; 3] = [0, 0, 0];
const BG_ZEBRA: [u8; 3] = [150, 160, 176];
const DEPTH_NEAR_GREY: f32 = 255.0;
const DEPTH_FAR_GREY: f32 = 40.0;
const CONTOUR_RGB: [u8; 3] = [220, 40, 40];
const ZEBRA_LIGHT: [u8; 3] = [250, 250, 250];
const ZEBRA_DARK: [u8; 3] = [22, 22, 22];
const CROSSHAIR_RGB: [u8; 3] = [96, 104, 120];

/// A non-studio preview pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadingPass {
    /// Greyscale view-axis depth; `contours` iso-depth lines across near..far (0 = none).
    Depth { contours: u32 },
    /// World-space shading normals as RGB.
    Normal,
    /// Reflection stripes; `stripes` dark stripes across a full sphere.
    Zebra { stripes: u32 },
}

impl ShadingPass {
    /// Parse a CLI pass name. Returns `Ok(None)` for `studio` (the regular preview renderer).
    /// `stripes` sets the zebra stripe count or the depth contour count; it is rejected for
    /// passes that do not use it.
    pub fn parse(name: &str, stripes: Option<u32>) -> Result<Option<Self>, String> {
        if let Some(s) = stripes {
            if s > MAX_STRIPES {
                return Err(format!("--stripes {s} is too large (max {MAX_STRIPES})"));
            }
        }
        let pass = match name.to_ascii_lowercase().as_str() {
            "studio" => None,
            "depth" => Some(Self::Depth {
                contours: stripes.unwrap_or(0),
            }),
            "normal" | "normals" => Some(Self::Normal),
            "zebra" => {
                let s = stripes.unwrap_or(DEFAULT_ZEBRA_STRIPES);
                if s == 0 {
                    return Err("--pass zebra needs --stripes of at least 1".into());
                }
                Some(Self::Zebra { stripes: s })
            }
            other => {
                return Err(format!(
                    "unknown render pass '{other}' (expected {PASS_NAMES})"
                ))
            }
        };
        if stripes.is_some() && !matches!(pass, Some(Self::Depth { .. }) | Some(Self::Zebra { .. }))
        {
            return Err("--stripes only applies to --pass zebra (stripe count) or --pass depth (contour lines)".into());
        }
        Ok(pass)
    }

    /// Short lowercase name (`depth`, `normal`, `zebra`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Depth { .. } => "depth",
            Self::Normal => "normal",
            Self::Zebra { .. } => "zebra",
        }
    }
}

/// Per-view facts needed to read a pass image back into model units.
#[derive(Debug, Clone, PartialEq)]
pub struct PassView {
    /// View label as drawn in the image (`F`, `R`, `T`, `ISO`, `FRONT`, ...).
    pub label: String,
    /// Unit view direction (from the camera into the scene), world space.
    pub dir: [f64; 3],
    /// Smallest `p . dir` over the model (the nearest point, drawn white in the depth pass).
    pub near: f64,
    /// Largest `p . dir` over the model (the farthest point, drawn dark grey in the depth pass).
    pub far: f64,
}

/// What a pass render drew, for the text observation.
#[derive(Debug, Clone, PartialEq)]
pub struct PassReport {
    pub pass: ShadingPass,
    /// Output image width in pixels (after clamping); named views are square.
    pub size: usize,
    /// Output image height in pixels (equal to `size` except for framed views).
    pub height: usize,
    /// The mesh's auto-smooth angle (`None` = flat-shaded: one normal per face).
    pub smooth_angle_deg: Option<f64>,
    pub views: Vec<PassView>,
}

impl PassReport {
    /// Compact, human- and model-readable legend for the image, including per-view near/far.
    pub fn summary(&self) -> String {
        let normals = match self.smooth_angle_deg {
            Some(a) => format!("shading normals smoothed below {a:.0} deg, interpolated per pixel"),
            None => "mesh is flat-shaded: one normal per face, so every facet is one uniform tone (add | smooth() for continuity)".into(),
        };
        let dims = format!("{}x{}", self.size, self.height);
        let mut s = match self.pass {
            ShadingPass::Depth { contours } => {
                let mut h = format!(
                    "pass=depth {dims}: grey = distance along each view direction, normalised per view: white=near, dark grey=far, black=background"
                );
                if contours > 0 {
                    h.push_str(&format!("; red lines = {contours} iso-depth contours evenly spaced near..far"));
                }
                h
            }
            ShadingPass::Normal => format!(
                "pass=normal {dims}: world-space unit normals as RGB = (n+1)/2*255 (R=+X G=+Y B=+Z; e.g. +Z up = (128,128,255), -Y front = (128,0,128)), black=background; {normals}"
            ),
            ShadingPass::Zebra { stripes } => format!(
                "pass=zebra {dims} stripes={stripes}: reflection stripes; smooth surfaces give smooth evenly bending stripes, ripples give wavy stripes, facets and curvature/tangent breaks give kinked or broken stripes, flat faces are one uniform tone; blue-grey=background; {normals}"
            ),
        };
        if matches!(self.pass, ShadingPass::Depth { .. }) {
            s.push_str("\n  depth = p.dir in model units:");
            for v in &self.views {
                s.push_str(&format!(
                    "\n  {} dir=({:+.2},{:+.2},{:+.2}) near={:.4} far={:.4} span={:.4}",
                    v.label,
                    v.dir[0],
                    v.dir[1],
                    v.dir[2],
                    v.near,
                    v.far,
                    v.far - v.near
                ));
            }
        }
        s
    }
}

/// Render `pass` for the named view (`quad|front|back|right|left|top|iso`) to PNG bytes.
pub fn render_pass_png_bytes(
    mesh: &PolyMesh,
    size: usize,
    view: &str,
    pass: ShadingPass,
) -> Result<(Vec<u8>, PassReport), String> {
    let out = render_pass_buffers(mesh, size, view, pass)?;
    let png = encode_png_rgb(out.size as u32, out.height as u32, &out.rgb);
    Ok((png, out.report))
}

/// Render `pass` through a framed camera (see [`super::resolve_frame`]) to raw RGB8 pixels
/// (`cam.width * cam.height * 3` bytes). Pixels line up with
/// [`super::render_framed_rgb`] for the same camera; depth is normalised to the camera's
/// depth range (`cam.d_min .. cam.d_min + cam.d_span`, the framed geometry's extent along
/// the view direction), not to the part of the model inside the frame.
pub fn render_pass_framed_rgb(
    mesh: &PolyMesh,
    cam: &FrameCamera,
    pass: ShadingPass,
) -> Result<(Vec<u8>, PassReport), String> {
    let out = render_pass_framed_buffers(mesh, cam, pass)?;
    Ok((out.rgb, out.report))
}

/// Render `pass` through a framed camera to PNG bytes.
pub fn render_pass_framed_png_bytes(
    mesh: &PolyMesh,
    cam: &FrameCamera,
    pass: ShadingPass,
) -> Result<(Vec<u8>, PassReport), String> {
    let out = render_pass_framed_buffers(mesh, cam, pass)?;
    let png = encode_png_rgb(out.size as u32, out.height as u32, &out.rgb);
    Ok((png, out.report))
}

fn render_pass_framed_buffers(
    mesh: &PolyMesh,
    cam: &FrameCamera,
    pass: ShadingPass,
) -> Result<PassBuffers, String> {
    let vp = (0, 0, cam.width as i32, cam.height as i32);
    let views: Vec<ViewSpec<'static>> = vec![("", cam.ortho(), vp, Some(cam.framing()))];
    rasterise_pass(mesh, cam.width, cam.height, &views, false, pass)
}

/// Render `pass` for the named view to a PNG file and return the legend/report.
pub fn render_pass_png(
    mesh: &PolyMesh,
    path: &Path,
    size: usize,
    view: &str,
    pass: ShadingPass,
) -> Result<PassReport, String> {
    let (bytes, report) = render_pass_png_bytes(mesh, size, view, pass)?;
    let f = File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    let mut w = BufWriter::new(f);
    w.write_all(&bytes).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())?;
    Ok(report)
}

/// Same cameras, viewports and labels as `render_quad_png_bytes` / `render_view_png_bytes`.
fn pass_views(size: usize, view: &str) -> Result<(Vec<ViewSpec<'static>>, bool), String> {
    let half = (size / 2) as i32;
    let s = size as i32;
    let full = (0, 0, s, s);
    let front = || OrthoCam::from_dir(Vec3::new(0.0, 1.0, 0.0), Vec3::Z);
    let right = || OrthoCam::from_dir(Vec3::new(-1.0, 0.0, 0.0), Vec3::Z);
    let top = || OrthoCam::from_dir(Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
    let iso = || OrthoCam::from_dir(Vec3::new(-1.0, 1.0, -0.78), Vec3::Z);
    let views: Vec<ViewSpec<'static>> = match view.to_ascii_lowercase().as_str() {
        "quad" | "all" => {
            return Ok((
                vec![
                    ("F", front(), (0, 0, half, half), None),
                    ("R", right(), (half, 0, s, half), None),
                    ("T", top(), (0, half, half, s), None),
                    ("ISO", iso(), (half, half, s, s), None),
                ],
                true,
            ))
        }
        "front" | "f" => vec![("FRONT", front(), full, None)],
        "back" | "b" => vec![(
            "BACK",
            OrthoCam::from_dir(Vec3::new(0.0, -1.0, 0.0), Vec3::Z),
            full,
            None,
        )],
        "right" | "r" => vec![("RIGHT", right(), full, None)],
        "left" | "l" => vec![(
            "LEFT",
            OrthoCam::from_dir(Vec3::new(1.0, 0.0, 0.0), Vec3::Z),
            full,
            None,
        )],
        "top" | "t" => vec![("TOP", top(), full, None)],
        "iso" | "hero" => vec![("ISO", iso(), full, None)],
        other => {
            return Err(format!(
                "unknown render view '{other}' (expected quad|front|back|right|left|top|iso)"
            ))
        }
    };
    Ok((views, false))
}

struct PassTri {
    verts: [usize; 3],
    face_n: Vec3,
    corner_n: [Vec3; 3],
    double_sided: bool,
}

/// Triangles with shading normals, mirroring the studio renderer's triangulation.
fn collect_tris(mesh: &PolyMesh) -> Vec<PassTri> {
    let corner_normals = mesh.smooth_angle_deg.map(|_| mesh.compute_corner_normals());
    let mut tris = Vec::with_capacity(mesh.faces.len() * 2);
    for (fi, f) in mesh.faces.iter().enumerate() {
        let n = mesh.face_normal(fi);
        if n.len_sq() <= 1e-18 {
            continue;
        }
        let double_sided = mesh
            .materials
            .get(f.mat_id as usize)
            .map(|m| m.double_sided)
            .unwrap_or(false);
        if let Some(ref all_cn) = corner_normals {
            let cn = &all_cn[fi];
            for [ca, cb, cc] in mesh.triangulate_face_corners(fi) {
                tris.push(PassTri {
                    verts: [f.verts[ca], f.verts[cb], f.verts[cc]],
                    face_n: n,
                    corner_n: [cn[ca], cn[cb], cn[cc]],
                    double_sided,
                });
            }
        } else {
            for tri in mesh.triangulate_face(fi) {
                tris.push(PassTri {
                    verts: tri,
                    face_n: n,
                    corner_n: [n, n, n],
                    double_sided,
                });
            }
        }
    }
    tris
}

/// Geometry buffer: normalised view depth (2.0 = background, like the studio z-buffer) and the
/// interpolated world-space shading normal per pixel.
struct GBuffer {
    w: usize,
    zbuf: Vec<f32>,
    nbuf: Vec<[f32; 3]>,
}

impl GBuffer {
    /// Rasterise one triangle with the studio renderer's coverage rule (pixel centres, `-1e-4`
    /// edge tolerance, convex early-out), interpolating depth and normal.
    fn raster(&mut self, p: [[f32; 3]; 3], n: [[f32; 3]; 3], vp: (i32, i32, i32, i32)) {
        let [p0, p1, p2] = p;
        let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
        let abs_area = area.abs();
        if abs_area < 1e-4 {
            return;
        }
        let min_x = p0[0].min(p1[0]).min(p2[0]).floor() as i32;
        let max_x = p0[0].max(p1[0]).max(p2[0]).ceil() as i32;
        let min_y = p0[1].min(p1[1]).min(p2[1]).floor() as i32;
        let max_y = p0[1].max(p1[1]).max(p2[1]).ceil() as i32;
        let x0 = min_x.max(vp.0);
        let x1 = max_x.min(vp.2 - 1);
        let y0 = min_y.max(vp.1);
        let y1 = max_y.min(vp.3 - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }
        let sign = area.signum();
        let inv_area = 1.0 / abs_area;
        // Edge functions are evaluated directly per pixel (not accumulated incrementally like
        // the studio rasteriser): a shared edge then yields exactly negated values in its two
        // triangles, so adjacent triangles leave no one-pixel cracks for a pass to show as
        // false "background" seams.
        let edge = |a: [f32; 3], b: [f32; 3], px: f32, py: f32| {
            ((a[0] - px) * (b[1] - py) - (b[0] - px) * (a[1] - py)) * sign
        };
        for y in y0..=y1 {
            let row = y as usize * self.w;
            let py = y as f32 + 0.5;
            let mut entered = false;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let w0 = edge(p1, p2, px, py);
                let w1 = edge(p2, p0, px, py);
                let w2 = edge(p0, p1, px, py);
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    entered = true;
                    let (b0, b1, b2) = (w0 * inv_area, w1 * inv_area, w2 * inv_area);
                    let z = b0 * p0[2] + b1 * p1[2] + b2 * p2[2];
                    let idx = row + x as usize;
                    if z < self.zbuf[idx] {
                        self.zbuf[idx] = z;
                        self.nbuf[idx] = [
                            b0 * n[0][0] + b1 * n[1][0] + b2 * n[2][0],
                            b0 * n[0][1] + b1 * n[1][1] + b2 * n[2][1],
                            b0 * n[0][2] + b1 * n[1][2] + b2 * n[2][2],
                        ];
                    }
                } else if entered {
                    break;
                }
            }
        }
    }
}

struct PassBuffers {
    size: usize,
    height: usize,
    rgb: Vec<u8>,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "coverage buffer is only inspected by tests")
    )]
    zbuf: Vec<f32>,
    report: PassReport,
}

fn unit3(n: [f32; 3]) -> [f32; 3] {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l > 1e-12 {
        [n[0] / l, n[1] / l, n[2] / l]
    } else {
        [0.0, 0.0, 0.0]
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn render_pass_buffers(
    mesh: &PolyMesh,
    size: usize,
    view: &str,
    pass: ShadingPass,
) -> Result<PassBuffers, String> {
    if mesh.faces.is_empty() || mesh.verts.is_empty() {
        return Err("cannot render empty mesh".into());
    }
    let size = size.clamp(128, 2048);
    let (views, crosshairs) = pass_views(size, view)?;
    rasterise_pass(mesh, size, size, &views, crosshairs, pass)
}

/// Rasterise and shade `views` into a `width x height` image. A view with a fixed
/// [`super::Framing`] (framed views) uses the caller's centre, scale and depth range and gets
/// no label; the others are framed exactly like the studio renderer (`render_views`).
fn rasterise_pass(
    mesh: &PolyMesh,
    width: usize,
    height: usize,
    views: &[ViewSpec<'_>],
    crosshairs: bool,
    pass: ShadingPass,
) -> Result<PassBuffers, String> {
    if mesh.faces.is_empty() || mesh.verts.is_empty() {
        return Err("cannot render empty mesh".into());
    }
    let tris = collect_tris(mesh);

    let mut gb = GBuffer {
        w: width,
        zbuf: vec![2.0; width * height],
        nbuf: vec![[0.0; 3]; width * height],
    };
    let mut fb = Framebuffer {
        w: width,
        h: height,
        rgb: vec![0; width * height * 3],
        zbuf: Vec::new(),
    };
    let bg = if matches!(pass, ShadingPass::Zebra { .. }) {
        BG_ZEBRA
    } else {
        BG_DARK
    };
    let mut proj: Vec<[f32; 3]> = vec![[0.0; 3]; mesh.verts.len()];
    let mut report_views = Vec::with_capacity(views.len());

    for (label, cam, vp, fixed) in views {
        let vpw = (vp.2 - vp.0) as f64;
        let vph = (vp.3 - vp.1) as f64;
        let (u_mid, v_mid, d_min, d_span, scale, cx, cy);
        if let Some(fr) = fixed {
            // Framed view: same centre, scale and depth range as `render_framed_rgb`.
            u_mid = fr.u_mid;
            v_mid = fr.v_mid;
            d_min = fr.d_min;
            d_span = fr.d_span.max(1e-4);
            scale = fr.scale;
            cx = vp.0 as f64 + 0.5 * vpw;
            cy = vp.1 as f64 + 0.5 * vph;
        } else {
            // Framing identical to the studio renderer (render_views_to_png).
            let (u_min, u_max, v_min, v_max, bd_min, bd_max) =
                project_view_bounds(&mesh.verts, cam);
            u_mid = 0.5 * (u_min + u_max);
            v_mid = 0.5 * (v_min + v_max);
            let u_span = (u_max - u_min).max(1e-4);
            let v_span = (v_max - v_min).max(1e-4);
            d_min = bd_min;
            d_span = (bd_max - bd_min).max(1e-4);
            let label_pad = 22.0f64.min(vph * 0.12);
            scale = (0.86 * vpw / u_span).min(0.86 * (vph - label_pad) / v_span);
            cx = vp.0 as f64 + 0.5 * vpw;
            cy = vp.1 as f64 + 0.5 * label_pad + 0.5 * vph;
        }
        let inv_d_span = 1.0 / d_span;
        for (dst, &p) in proj.iter_mut().zip(&mesh.verts) {
            let sx = cx + (p.dot(cam.right) - u_mid) * scale;
            let sy = cy - (p.dot(cam.up) - v_mid) * scale;
            let sz = (p.dot(cam.fwd) - d_min) * inv_d_span;
            *dst = [sx as f32, sy as f32, sz as f32];
        }

        for t in &tris {
            let back_facing = t.face_n.dot(cam.fwd) > 0.05;
            if back_facing && !t.double_sided {
                continue;
            }
            let flip = if back_facing { -1.0 } else { 1.0 };
            let cn = |i: usize| (t.corner_n[i] * flip).to_f32_array();
            gb.raster(
                [proj[t.verts[0]], proj[t.verts[1]], proj[t.verts[2]]],
                [cn(0), cn(1), cn(2)],
                *vp,
            );
        }

        shade_viewport(&mut fb, &gb, *vp, cam, pass, bg);
        if !label.is_empty() {
            fb.draw_label(vp.0 + 8, vp.1 + 8, label);
        }
        report_views.push(PassView {
            label: if label.is_empty() {
                "FRAME".to_string()
            } else {
                (*label).to_string()
            },
            dir: cam.fwd.to_array(),
            near: d_min,
            far: d_min + d_span,
        });
    }

    if crosshairs {
        let half_w = (width / 2) as i32;
        let half_h = (height / 2) as i32;
        let [r, g, b] = CROSSHAIR_RGB;
        for i in 0..width as i32 {
            fb.set_px(i, half_h, r, g, b);
        }
        for i in 0..height as i32 {
            fb.set_px(half_w, i, r, g, b);
        }
    }

    Ok(PassBuffers {
        size: width,
        height,
        rgb: fb.rgb,
        zbuf: gb.zbuf,
        report: PassReport {
            pass,
            size: width,
            height,
            smooth_angle_deg: mesh.smooth_angle_deg,
            views: report_views,
        },
    })
}

fn shade_viewport(
    fb: &mut Framebuffer,
    gb: &GBuffer,
    vp: (i32, i32, i32, i32),
    cam: &OrthoCam,
    pass: ShadingPass,
    bg: [u8; 3],
) {
    let w = fb.w;
    let fwd = cam.fwd.to_f32_array();
    // Stripe axis tilted between camera up and right so both horizontal and vertical
    // curvature produce stripes (a single-axis environment misses curvature parallel to it).
    let axis = (cam.up * 0.8 + cam.right * 0.6).to_f32_array();
    for y in vp.1.max(0) as usize..vp.3.max(0) as usize {
        for x in vp.0.max(0) as usize..vp.2.max(0) as usize {
            let idx = y * w + x;
            let z = gb.zbuf[idx];
            let rgb = if z > 1.5 {
                bg
            } else {
                match pass {
                    ShadingPass::Depth { contours } => {
                        if contours > 0 && depth_contour_at(gb, x, y, vp, contours) {
                            CONTOUR_RGB
                        } else {
                            let g = (DEPTH_NEAR_GREY
                                - z.clamp(0.0, 1.0) * (DEPTH_NEAR_GREY - DEPTH_FAR_GREY))
                                .round() as u8;
                            [g, g, g]
                        }
                    }
                    ShadingPass::Normal => {
                        let n = unit3(gb.nbuf[idx]);
                        [
                            ((n[0] + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8,
                            ((n[1] + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8,
                            ((n[2] + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8,
                        ]
                    }
                    ShadingPass::Zebra { stripes } => {
                        let n = unit3(gb.nbuf[idx]);
                        // Reflect the view ray about the normal; stripe on the reflected angle.
                        let vn = dot3(fwd, n);
                        let r = [
                            fwd[0] - 2.0 * vn * n[0],
                            fwd[1] - 2.0 * vn * n[1],
                            fwd[2] - 2.0 * vn * n[2],
                        ];
                        let phi =
                            dot3(r, axis).clamp(-1.0, 1.0).acos() * std::f32::consts::FRAC_1_PI;
                        // +0.5 phase keeps camera-facing planes (phi = 0.5) mid-band, not on an edge.
                        let band = (phi * 2.0 * stripes as f32 + 0.5).floor() as i64;
                        if band % 2 == 0 {
                            ZEBRA_LIGHT
                        } else {
                            ZEBRA_DARK
                        }
                    }
                }
            };
            let ci = idx * 3;
            fb.rgb[ci..ci + 3].copy_from_slice(&rgb);
        }
    }
}

/// True where the iso-depth band index changes between this pixel and its right/lower neighbour.
fn depth_contour_at(
    gb: &GBuffer,
    x: usize,
    y: usize,
    vp: (i32, i32, i32, i32),
    contours: u32,
) -> bool {
    let k = (contours + 1) as f32;
    let band = |z: f32| (z.clamp(0.0, 1.0) * k).floor().min(k - 1.0);
    let here = band(gb.zbuf[y * gb.w + x]);
    let check = |nx: usize, ny: usize| {
        let nz = gb.zbuf[ny * gb.w + nx];
        nz <= 1.5 && band(nz) != here
    };
    (x + 1 < vp.2 as usize && check(x + 1, y)) || (y + 1 < vp.3 as usize && check(x, y + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{boolean_op, BoolOp};
    use crate::primitives::{make_box, make_sphere};
    use crate::render::{render_view_png_bytes, RENDER_POOL};

    const PNG_MAGIC: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

    fn px(buf: &PassBuffers, x: usize, y: usize) -> [u8; 3] {
        let i = (y * buf.size + x) * 3;
        [buf.rgb[i], buf.rgb[i + 1], buf.rgb[i + 2]]
    }

    /// 2 x 1 x 2 box (front face at y = -0.5) with a 0.2-deep, 0.8 x 0.8 pocket in the front face.
    fn pocketed_box() -> PolyMesh {
        let body = make_box(2.0, 1.0, 2.0, 1);
        let mut tool = make_box(0.8, 0.4, 0.8, 2);
        tool.translate(Vec3::new(0.0, -0.5, 0.0));
        boolean_op(&body, &tool, BoolOp::Difference, None, 3).expect("pocket cut")
    }

    #[test]
    fn parse_pass_names_and_stripe_rules() {
        assert_eq!(ShadingPass::parse("studio", None), Ok(None));
        assert_eq!(
            ShadingPass::parse("DEPTH", None),
            Ok(Some(ShadingPass::Depth { contours: 0 }))
        );
        assert_eq!(
            ShadingPass::parse("depth", Some(5)),
            Ok(Some(ShadingPass::Depth { contours: 5 }))
        );
        assert_eq!(
            ShadingPass::parse("normal", None),
            Ok(Some(ShadingPass::Normal))
        );
        assert_eq!(
            ShadingPass::parse("zebra", None),
            Ok(Some(ShadingPass::Zebra {
                stripes: DEFAULT_ZEBRA_STRIPES
            }))
        );
        assert_eq!(
            ShadingPass::parse("zebra", Some(30)),
            Ok(Some(ShadingPass::Zebra { stripes: 30 }))
        );
        assert!(ShadingPass::parse("zebra", Some(0)).is_err());
        assert!(ShadingPass::parse("zebra", Some(MAX_STRIPES + 1)).is_err());
        assert!(ShadingPass::parse("normal", Some(4)).is_err());
        assert!(ShadingPass::parse("studio", Some(4)).is_err());
        let err = ShadingPass::parse("xray", None).expect_err("unknown pass");
        assert!(err.contains(PASS_NAMES), "{err}");
    }

    #[test]
    fn passes_cover_exactly_the_studio_silhouette_in_every_view() {
        let mut mesh = pocketed_box();
        let ball = {
            let mut s = make_sphere(0.6, 24, 16, 4);
            s.translate(Vec3::new(1.6, 0.0, 0.4));
            s
        };
        mesh.append_mesh(&ball);
        for view in ["quad", "front", "back", "right", "left", "top", "iso"] {
            render_view_png_bytes(&mesh, 256, view).expect("studio render");
            let studio_mask: Vec<bool> =
                RENDER_POOL.with(|p| p.borrow().zbuf.iter().map(|&z| z <= 1.5).collect());
            for pass in [
                ShadingPass::Depth { contours: 0 },
                ShadingPass::Normal,
                ShadingPass::Zebra { stripes: 12 },
            ] {
                let out = render_pass_buffers(&mesh, 256, view, pass).expect("pass render");
                let pass_mask: Vec<bool> = out.zbuf.iter().map(|&z| z <= 1.5).collect();
                assert_eq!(studio_mask.len(), pass_mask.len());
                let covered = pass_mask.iter().filter(|&&m| m).count();
                assert!(
                    covered > 1000,
                    "{view}/{}: too few covered pixels ({covered})",
                    pass.name()
                );
                // Same framing: every studio pixel is covered. The pass may additionally fill the
                // studio rasteriser's one-pixel cracks along shared edges, never more.
                let lost = studio_mask
                    .iter()
                    .zip(&pass_mask)
                    .filter(|(s, p)| **s && !**p)
                    .count();
                let extra = studio_mask
                    .iter()
                    .zip(&pass_mask)
                    .filter(|(s, p)| !**s && **p)
                    .count();
                assert_eq!(
                    lost,
                    0,
                    "{view}/{}: pass lost studio-covered pixels",
                    pass.name()
                );
                assert!(
                    extra * 100 <= covered,
                    "{view}/{}: {extra} extra pixels is more than crack filling",
                    pass.name()
                );
            }
        }
    }

    #[test]
    fn shared_edges_leave_no_background_cracks() {
        // A face with a pocket is triangulated into long slivers whose shared diagonals crack
        // under incremental edge stepping; the pass rasteriser must close them.
        let mesh = pocketed_box();
        let out = render_pass_buffers(&mesh, 512, "front", ShadingPass::Depth { contours: 0 })
            .expect("depth");
        let n = out.size;
        let covered: Vec<bool> = out.zbuf.iter().map(|&z| z <= 1.5).collect();
        let holes = (1..n - 1)
            .flat_map(|y| (1..n - 1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let c = |xx: usize, yy: usize| covered[yy * n + xx];
                !c(x, y) && ((c(x - 1, y) && c(x + 1, y)) || (c(x, y - 1) && c(x, y + 1)))
            })
            .count();
        assert_eq!(holes, 0, "background pixels pinched between covered pixels");
    }

    #[test]
    fn depth_pass_shows_pocket_darker_and_reports_model_near_far() {
        let mesh = pocketed_box();
        let out = render_pass_buffers(&mesh, 256, "front", ShadingPass::Depth { contours: 0 })
            .expect("depth");
        let v = &out.report.views[0];
        assert_eq!(v.label, "FRONT");
        assert!(
            (v.dir[1] - 1.0).abs() < 1e-9,
            "front view looks along +Y: {:?}",
            v.dir
        );
        assert!(
            (v.near + 0.5).abs() < 1e-6 && (v.far - 0.5).abs() < 1e-6,
            "near/far {} {}",
            v.near,
            v.far
        );

        // Frame centre (label padding shifts it down 11 px). Its row crosses the front face
        // (y=-0.5, white), the pocket floor (y=-0.3) and the background (black).
        let n = out.size;
        let mid_y = n / 2 + 11;
        let row: Vec<u8> = (0..n).map(|x| px(&out, x, mid_y)[0]).collect();
        let centre = row[n / 2];
        let expected_floor =
            (DEPTH_NEAR_GREY - 0.2 * (DEPTH_NEAR_GREY - DEPTH_FAR_GREY)).round() as u8;
        assert!(
            centre.abs_diff(expected_floor) <= 2,
            "pocket floor grey {centre}, expected ~{expected_floor}"
        );
        assert!(
            row.contains(&255),
            "front face should be pure white somewhere on the row"
        );
        assert_eq!(px(&out, 2, n - 3), BG_DARK, "corner is background");
        let text = out.report.summary();
        assert!(
            text.contains("pass=depth") && text.contains("near=-0.5000 far=0.5000"),
            "{text}"
        );
    }

    #[test]
    fn depth_contours_draw_lines_only_when_requested() {
        let mesh = make_sphere(1.0, 32, 24, 1);
        let plain = render_pass_buffers(&mesh, 256, "front", ShadingPass::Depth { contours: 0 })
            .expect("plain");
        let lined = render_pass_buffers(&mesh, 256, "front", ShadingPass::Depth { contours: 4 })
            .expect("lined");
        let count = |b: &PassBuffers| b.rgb.chunks_exact(3).filter(|c| *c == CONTOUR_RGB).count();
        assert_eq!(count(&plain), 0);
        assert!(
            count(&lined) > 100,
            "expected contour rings, got {} red pixels",
            count(&lined)
        );
    }

    #[test]
    fn normal_pass_encodes_world_axes() {
        let mesh = make_box(1.0, 1.0, 1.0, 1);
        let centre = |view: &str| {
            let out = render_pass_buffers(&mesh, 256, view, ShadingPass::Normal).expect("normal");
            // Centre of the framed box (label padding shifts the frame down by 11 px).
            px(&out, 128, 128 + 11)
        };
        assert_eq!(centre("front"), [128, 0, 128], "front face normal is -Y");
        assert_eq!(centre("top"), [128, 128, 255], "top face normal is +Z");
        assert_eq!(centre("right"), [255, 128, 128], "right face normal is +X");
        assert_eq!(centre("left"), [0, 128, 128], "left face normal is -X");
    }

    fn zebra_transitions_on_row(out: &PassBuffers, y: usize) -> usize {
        let row: Vec<[u8; 3]> = (0..out.size).map(|x| px(out, x, y)).collect();
        row.windows(2)
            .filter(|w| w[0] != BG_ZEBRA && w[1] != BG_ZEBRA && w[0] != w[1])
            .count()
    }

    #[test]
    fn zebra_stripes_follow_curvature_and_stripe_count() {
        let sphere = make_sphere(1.0, 48, 32, 1);
        let few = render_pass_buffers(&sphere, 256, "front", ShadingPass::Zebra { stripes: 4 })
            .expect("few");
        let many = render_pass_buffers(&sphere, 256, "front", ShadingPass::Zebra { stripes: 16 })
            .expect("many");
        let y = 128 + 11;
        let (t_few, t_many) = (
            zebra_transitions_on_row(&few, y),
            zebra_transitions_on_row(&many, y),
        );
        assert!(
            t_few >= 2,
            "sphere must show stripes, got {t_few} transitions"
        );
        assert!(
            t_many > t_few * 2,
            "more stripes => more transitions ({t_few} vs {t_many})"
        );

        // A flat face reflects one direction under an orthographic camera: one uniform tone.
        let cube = make_box(1.0, 1.0, 1.0, 1);
        let flat = render_pass_buffers(&cube, 256, "front", ShadingPass::Zebra { stripes: 16 })
            .expect("cube");
        assert_eq!(
            zebra_transitions_on_row(&flat, y),
            0,
            "flat face must not be striped"
        );
    }

    #[test]
    fn zebra_reveals_facets_on_flat_shaded_mesh() {
        let smooth = make_sphere(1.0, 12, 8, 1);
        let mut faceted = smooth.clone();
        faceted.smooth_angle_deg = None;
        let pass = ShadingPass::Zebra { stripes: 8 };
        let a = render_pass_buffers(&smooth, 256, "iso", pass).expect("smooth");
        let b = render_pass_buffers(&faceted, 256, "iso", pass).expect("faceted");
        assert_ne!(a.rgb, b.rgb, "flat shading must change the stripe image");
        assert!(
            b.report.summary().contains("flat-shaded"),
            "{}",
            b.report.summary()
        );
        assert!(
            a.report.summary().contains("smoothed below 35 deg"),
            "{}",
            a.report.summary()
        );
    }

    #[test]
    fn passes_are_deterministic_valid_pngs_and_reject_bad_input() {
        let mesh = pocketed_box();
        for pass in [
            ShadingPass::Depth { contours: 3 },
            ShadingPass::Normal,
            ShadingPass::Zebra { stripes: 9 },
        ] {
            let (a, ra) = render_pass_png_bytes(&mesh, 300, "quad", pass).expect("first");
            let (b, rb) = render_pass_png_bytes(&mesh, 300, "quad", pass).expect("second");
            assert_eq!(&a[..8], &PNG_MAGIC);
            assert_eq!(
                a,
                b,
                "{} pass must be byte-identical across runs",
                pass.name()
            );
            assert_eq!(ra, rb);
            assert_eq!(ra.size, 300);
            let labels: Vec<&str> = ra.views.iter().map(|v| v.label.as_str()).collect();
            assert_eq!(labels, ["F", "R", "T", "ISO"]);
        }
        assert!(render_pass_png_bytes(&mesh, 256, "bottom", ShadingPass::Normal).is_err());
        assert!(render_pass_png_bytes(&PolyMesh::new(), 256, "quad", ShadingPass::Normal).is_err());
        let (_, r) =
            render_pass_png_bytes(&mesh, 10, "front", ShadingPass::Normal).expect("clamped");
        assert_eq!(r.size, 128, "size clamps like the studio renderer");
    }
    #[test]
    fn framed_pass_uses_the_framed_camera() {
        use crate::render::{render_framed_depth, resolve_frame, Frame};
        let mesh = pocketed_box();
        let frame = Frame {
            dir: Vec3::new(0.0, 0.0, -1.0),
            px: Some((240, 160)),
            ..Frame::default()
        };
        let cam = resolve_frame(&frame, &[&mesh], 512).expect("camera");
        let out = render_pass_framed_buffers(&mesh, &cam, ShadingPass::Depth { contours: 0 })
            .expect("framed depth pass");
        assert_eq!((out.size, out.height), (240, 160));
        assert_eq!(out.rgb.len(), 240 * 160 * 3);
        assert_eq!((out.report.size, out.report.height), (240, 160));
        assert_eq!(out.report.views.len(), 1);
        assert_eq!(out.report.views[0].label, "FRAME");
        assert!(out.report.summary().contains("240x160"));
        // Coverage agrees with the framed depth buffer of the studio renderer (same camera).
        let depth = render_framed_depth(&mesh, &cam);
        let mismatched = depth
            .iter()
            .zip(&out.zbuf)
            .filter(|(d, z)| d.is_finite() != (**z < 1.5))
            .count();
        let covered = depth.iter().filter(|d| d.is_finite()).count();
        assert!(covered > 1000, "box should fill a good part of the frame");
        assert!(
            mismatched * 100 < covered,
            "framed pass coverage differs from framed depth: {mismatched} of {covered} px"
        );
        // A tighter frame width magnifies: fewer background pixels.
        let zoom = Frame {
            width: Some(0.2),
            ..frame
        };
        let cam2 = resolve_frame(&zoom, &[&mesh], 512).expect("zoom camera");
        let out2 = render_pass_framed_buffers(&mesh, &cam2, ShadingPass::Normal).expect("zoom");
        let bg2 = out2.zbuf.iter().filter(|z| **z > 1.5).count();
        let bg1 = out.zbuf.iter().filter(|z| **z > 1.5).count();
        assert!(
            bg2 < bg1,
            "zoomed frame should show less background ({bg2} vs {bg1})"
        );
    }
}
