//! CLI coverage for the agent-feedback render passes (`--pass depth|normal|zebra`, `--stripes`).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PNG_MAGIC: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const PART: &str = "part = box(2, 1, 2) | cut(box(0.8, 0.4, 0.8), at=[(0, -0.5, 0)])\n";

fn run_forma(args: &[&str], stdin_data: &str) -> (i32, String, String) {
    let bin = env!("CARGO_BIN_EXE_forma");
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forma binary");
    // A usage error exits before reading stdin; the write may then fail with EPIPE.
    if let Err(e) = child
        .stdin
        .as_mut()
        .expect("stdin piped")
        .write_all(stdin_data.as_bytes())
    {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "write stdin: {e}");
    }
    let out = child.wait_with_output().expect("wait for forma process");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("forma_passes_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test directory");
    dir
}

#[test]
fn render_passes_write_pngs_and_print_legends() {
    let dir = temp_dir("legend");
    for (pass, needle) in [
        ("depth", "near=-0.5000 far=0.5000"),
        ("normal", "R=+X G=+Y B=+Z"),
        ("zebra", "stripes=12"),
    ] {
        let png = dir.join(format!("{pass}.png"));
        let p = png.to_str().expect("utf-8 path");
        let (code, stdout, stderr) = run_forma(
            &["render", "--pass", pass, "--size", "256", "--out", p],
            PART,
        );
        assert_eq!(code, 0, "{pass}: stderr={stderr}");
        assert!(
            stdout.contains("WT=ok"),
            "{pass}: observation still printed: {stdout}"
        );
        assert!(
            stdout.contains(&format!("pass={pass}")),
            "{pass}: legend missing: {stdout}"
        );
        assert!(
            stdout.contains(needle),
            "{pass}: expected '{needle}' in {stdout}"
        );
        let bytes = std::fs::read(&png).expect("pass PNG written");
        assert_eq!(&bytes[..8], &PNG_MAGIC);
    }
    // Same flags through `eval --render`, single view, custom stripes; JSON keeps stdout pure.
    let png = dir.join("zebra_iso.png");
    let p = png.to_str().expect("utf-8 path");
    let (code, stdout, stderr) = run_forma(
        &[
            "eval",
            "--json",
            "--render",
            p,
            "--view",
            "iso",
            "--pass",
            "zebra",
            "--stripes",
            "20",
        ],
        PART,
    );
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(
        serde_json::from_str::<serde_json::Value>(stdout.trim()).is_ok(),
        "stdout must stay JSON: {stdout}"
    );
    assert!(
        stderr.contains("pass=zebra") && stderr.contains("stripes=20"),
        "stderr={stderr}"
    );
    assert!(png.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn default_and_explicit_studio_pass_render_identical_bytes() {
    let dir = temp_dir("studio");
    let a = dir.join("default.png");
    let b = dir.join("studio.png");
    let (c1, out1, _) = run_forma(&["render", "--out", a.to_str().expect("utf-8")], PART);
    let (c2, _, _) = run_forma(
        &[
            "render",
            "--pass",
            "studio",
            "--out",
            b.to_str().expect("utf-8"),
        ],
        PART,
    );
    assert_eq!((c1, c2), (0, 0));
    assert!(
        !out1.contains("pass="),
        "studio render prints no pass legend: {out1}"
    );
    assert_eq!(std::fs::read(&a).expect("a"), std::fs::read(&b).expect("b"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_pass_flags_exit_with_usage_code() {
    let dir = temp_dir("usage");
    let png = dir.join("x.png");
    let p = png.to_str().expect("utf-8 path");
    for args in [
        vec!["render", "--pass", "xray", "--out", p],
        vec!["render", "--pass", "zebra", "--stripes", "0", "--out", p],
        vec!["render", "--pass", "zebra", "--stripes", "many", "--out", p],
        vec!["render", "--pass", "normal", "--stripes", "4", "--out", p],
        vec!["render", "--out", p, "--pass"],
    ] {
        let (code, _, stderr) = run_forma(&args, PART);
        assert_eq!(code, 2, "{args:?}: stderr={stderr}");
        assert!(stderr.starts_with("ERR:"), "{args:?}: stderr={stderr}");
    }
    assert!(!png.exists(), "no image is written for invalid usage");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn passes_render_through_the_framed_camera() {
    let dir = temp_dir("framed");
    let studio = dir.join("studio.png");
    let depth = dir.join("depth.png");
    let frame = [
        "--view",
        "top",
        "--target",
        "0,0,0",
        "--frame-width",
        "1.2",
        "--size",
        "200x100",
    ];
    let s = studio.to_str().expect("utf-8 path");
    let d = depth.to_str().expect("utf-8 path");
    let (c1, out1, err1) = run_forma(&[&["render"][..], &frame[..], &["--out", s]].concat(), PART);
    assert_eq!(c1, 0, "{err1}");
    assert!(
        out1.contains("frame: dir=[0.0000,0.0000,-1.0000]"),
        "{out1}"
    );
    let (c2, out2, err2) = run_forma(
        &[
            &["render"][..],
            &frame[..],
            &["--pass", "depth", "--stripes", "3", "--out", d],
        ]
        .concat(),
        PART,
    );
    assert_eq!(c2, 0, "{err2}");
    assert!(
        out2.contains("frame: dir=[0.0000,0.0000,-1.0000]"),
        "camera line still printed: {out2}"
    );
    assert!(out2.contains("pass=depth 200x100"), "{out2}");
    assert!(out2.contains("FRAME dir=(+0.00,+0.00,-1.00)"), "{out2}");
    for p in [&studio, &depth] {
        let bytes = std::fs::read(p).expect("png");
        assert_eq!(&bytes[..8], &PNG_MAGIC);
        assert_eq!(
            u32::from_be_bytes(bytes[16..20].try_into().expect("w")),
            200
        );
        assert_eq!(
            u32::from_be_bytes(bytes[20..24].try_into().expect("h")),
            100
        );
    }
    assert_ne!(
        std::fs::read(&studio).expect("studio"),
        std::fs::read(&depth).expect("depth")
    );
    // A frame string works the same way.
    let (c3, out3, err3) = run_forma(
        &[
            "render",
            "--view",
            "frame dir=top width=1.2 px=200x100",
            "--pass",
            "normal",
            "--out",
            d,
        ],
        PART,
    );
    assert_eq!(c3, 0, "{err3}");
    assert!(out3.contains("pass=normal 200x100"), "{out3}");
    let _ = std::fs::remove_dir_all(&dir);
}
