//! Framed views: arbitrary orthographic camera (direction, target, frame width, pixel size).

use forma_core::math::Vec3;
use forma_core::mesh::PolyMesh;
use forma_core::primitives::make_box;
use forma_core::render::{
    is_frame_spec, render_framed_depth, render_framed_png_bytes, render_framed_rgb,
    render_view_png_bytes, resolve_frame, Frame,
};

fn png_size(png: &[u8]) -> (u32, u32) {
    assert_eq!(
        &png[..8],
        &[137, 80, 78, 71, 13, 10, 26, 10],
        "invalid PNG signature"
    );
    assert_eq!(&png[12..16], b"IHDR");
    let w = u32::from_be_bytes(png[16..20].try_into().expect("width"));
    let h = u32::from_be_bytes(png[20..24].try_into().expect("height"));
    (w, h)
}

fn plate() -> PolyMesh {
    // 4 x 2 x 0.4 plate centred at the origin.
    make_box(4.0, 2.0, 0.4, 0)
}

fn covered(depth: &[f32], w: usize, x: usize, y: usize) -> bool {
    depth[y * w + x].is_finite()
}

#[test]
fn frame_spec_detection_and_parsing() {
    assert!(is_frame_spec("frame"));
    assert!(is_frame_spec("  FRAME dir=top"));
    assert!(!is_frame_spec("front"));
    assert!(!is_frame_spec("framed"));
    assert!(!is_frame_spec("quad"));

    let f = Frame::parse("frame dir=top target=(1.4,0.5,0) width=0.8 px=640x480 up=0,1,0")
        .expect("parse");
    assert_eq!(f.dir, Vec3::new(0.0, 0.0, -1.0));
    assert_eq!(f.target, Some(Vec3::new(1.4, 0.5, 0.0)));
    assert_eq!(f.width, Some(0.8));
    assert_eq!(f.px, Some((640, 480)));
    assert_eq!(f.up, Some(Vec3::new(0.0, 1.0, 0.0)));

    let d = Frame::parse("frame").expect("defaults");
    assert_eq!(d, Frame::default());
    let v = Frame::parse("frame dir=1,-2,0.5 at=0,0,0 w=2 size=300").expect("aliases");
    assert_eq!(v.dir, Vec3::new(1.0, -2.0, 0.5));
    assert_eq!(v.width, Some(2.0));
    assert_eq!(v.px, Some((300, 300)));

    for bad in [
        "front",
        "frame dir=up",
        "frame dir=1,2",
        "frame dir=0,0,0",
        "frame width=0",
        "frame width=-1",
        "frame width=inf",
        "frame target=1,nan,0",
        "frame px=0x10",
        "frame zoom=2",
        "frame dir",
    ] {
        assert!(Frame::parse(bad).is_err(), "'{bad}' should be rejected");
    }
}

#[test]
fn framed_view_places_target_at_centre_with_requested_width() {
    let mesh = plate();
    // Look down at the plate's +X edge (x = 2) with a 1-unit-wide, 100 px frame:
    // the edge must fall exactly on the centre column.
    let frame = Frame::parse("frame dir=top target=2,0,0 width=1 px=100x60").expect("parse");
    let cam = resolve_frame(&frame, &[&mesh], 512).expect("resolve");
    assert_eq!((cam.width, cam.height), (100, 60));
    assert!((cam.px_per_unit - 100.0).abs() < 1e-9);
    assert!((cam.frame_height() - 0.6).abs() < 1e-9);

    let depth = render_framed_depth(&mesh, &cam);
    assert_eq!(depth.len(), 100 * 60);
    for y in 0..60 {
        assert!(
            covered(&depth, 100, 49, y),
            "column 49 row {y} should see the plate"
        );
        assert!(
            !covered(&depth, 100, 50, y),
            "column 50 row {y} should be past the edge"
        );
    }
    // Top view looks along -Z, so the top face (z = 0.2) is at depth -0.2.
    assert!(
        (depth[30 * 100 + 10] as f64 + 0.2).abs() < 1e-4,
        "depth {}",
        depth[30 * 100 + 10]
    );

    // Pixel <-> model round trip.
    let p = cam.pixel_to_world(10.5, 30.5, -0.2);
    assert!(
        (p.z - 0.2).abs() < 1e-9 && (p.x - 1.605).abs() < 1e-9 && (p.y - (-0.005)).abs() < 1e-9,
        "{p:?}"
    );
    let (x, y) = cam.world_to_pixel(p);
    assert!((x - 10.5).abs() < 1e-9 && (y - 30.5).abs() < 1e-9);
}

#[test]
fn framed_view_is_right_handed() {
    // A block that sits entirely on +X, +Y, +Z of the origin.
    let mut mesh = make_box(1.0, 1.0, 1.0, 0);
    mesh.translate(Vec3::new(1.0, 1.0, 1.0));
    let half = |spec: &str| {
        let cam =
            resolve_frame(&Frame::parse(spec).expect("parse"), &[&mesh], 64).expect("resolve");
        let depth = render_framed_depth(&mesh, &cam);
        let (w, h) = (cam.width, cam.height);
        let (mut right, mut left, mut upper, mut lower) = (0, 0, 0, 0);
        for y in 0..h {
            for x in 0..w {
                if covered(&depth, w, x, y) {
                    if x >= w / 2 {
                        right += 1
                    } else {
                        left += 1
                    }
                    if y < h / 2 {
                        upper += 1
                    } else {
                        lower += 1
                    }
                }
            }
        }
        (right, left, upper, lower)
    };
    // Front (looking +Y): +X is screen-right, +Z is screen-up.
    let (r, l, u, d) = half("frame dir=front target=0,0,0 width=6");
    assert!(
        r > 0 && l == 0 && u > 0 && d == 0,
        "front: r={r} l={l} u={u} d={d}"
    );
    // Top (looking -Z): +X right, +Y up.
    let (r, l, u, d) = half("frame dir=top target=0,0,0 width=6");
    assert!(
        r > 0 && l == 0 && u > 0 && d == 0,
        "top: r={r} l={l} u={u} d={d}"
    );
    // Back (looking -Y): +X is screen-left.
    let (r, l, _, _) = half("frame dir=back target=0,0,0 width=6");
    assert!(r == 0 && l > 0, "back: r={r} l={l}");
}

#[test]
fn extreme_zoom_keeps_coverage_and_feature_edges() {
    let mesh = plate();
    // 1/4000 of the plate's length: the front-view corner at x=2, z=0.2 sits at the image centre.
    let frame = Frame::parse("frame dir=front target=2,0,0.2 width=0.001 px=128").expect("parse");
    let cam = resolve_frame(&frame, &[&mesh], 512).expect("resolve");
    let depth = render_framed_depth(&mesh, &cam);
    let n = depth.iter().filter(|d| d.is_finite()).count();
    assert_eq!(
        n,
        64 * 64,
        "exactly the lower-left quadrant must be covered"
    );
    assert!(
        covered(&depth, 128, 63, 64)
            && !covered(&depth, 128, 64, 64)
            && !covered(&depth, 128, 63, 63)
    );

    // The plate's silhouette edges are thousands of pixels long here; they must still be drawn
    // (clipped to the viewport) rather than skipped.
    let rgb = render_framed_rgb(&mesh, &cam).expect("rgb");
    let dark = |x: usize, y: usize| {
        let i = (y * 128 + x) * 3;
        (rgb[i] as u32 + rgb[i + 1] as u32 + rgb[i + 2] as u32) < 3 * 90
    };
    let edge_px = (70..128).filter(|&y| (62..=65).any(|x| dark(x, y))).count();
    assert!(
        edge_px > 50,
        "vertical edge below the corner should be outlined, got {edge_px} rows"
    );
}

#[test]
fn framed_png_is_deterministic_sized_and_reachable_from_view_strings() {
    let mesh = plate();
    let a = render_view_png_bytes(
        &mesh,
        256,
        "frame dir=-1,1,-1 target=1.4,0.5,0.2 width=0.6 px=240x160",
    )
    .expect("framed via view string");
    let b = render_view_png_bytes(
        &mesh,
        256,
        "frame dir=-1,1,-1 target=1.4,0.5,0.2 width=0.6 px=240x160",
    )
    .expect("framed via view string");
    assert_eq!(a, b, "framed renders must be byte-identical");
    assert_eq!(png_size(&a), (240, 160));

    // Without px the caller's size is used; sizes are clamped to 16..=2048.
    assert_eq!(
        png_size(&render_view_png_bytes(&mesh, 200, "frame dir=top").expect("png")),
        (200, 200)
    );
    let cam = resolve_frame(
        &Frame::parse("frame px=4x5000").expect("parse"),
        &[&mesh],
        512,
    )
    .expect("resolve");
    assert_eq!((cam.width, cam.height), (16, 2048));
    assert_eq!(
        png_size(&render_framed_png_bytes(&mesh, &cam).expect("png")),
        (16, 2048)
    );

    // Auto-fit frames the whole model like the named views do, and differs from them only by
    // the label, so a framed `top` is not byte-identical to the studio `top`.
    let studio = render_view_png_bytes(&mesh, 256, "top").expect("top");
    let framed = render_view_png_bytes(&mesh, 256, "frame dir=top").expect("framed top");
    assert_ne!(studio, framed);

    // Errors surface as Err, not panics.
    assert!(render_view_png_bytes(&mesh, 256, "frame dir=0,0,1 up=0,0,2").is_err());
    assert!(render_view_png_bytes(&PolyMesh::new(), 256, "frame").is_err());
}
