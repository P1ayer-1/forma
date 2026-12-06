use std::io::Write;
use std::process::{Command, Stdio};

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

fn png_size(png: &[u8]) -> (u32, u32) {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "not a PNG");
    let w = u32::from_be_bytes(png[16..20].try_into().expect("width"));
    let h = u32::from_be_bytes(png[20..24].try_into().expect("height"));
    (w, h)
}

const PLATE: &str = "plate = box(4, 2, 0.4) | cut(cyl(0.25, 1), at=(1.4, 0.5, 0))\n";

#[test]
fn framed_view_flags_render_one_camera_and_echo_it() {
    let dir = std::env::temp_dir().join(format!("forma_framed_cli_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create test directory");
    let png = dir.join("hole.png");
    let png_s = png.to_str().expect("PNG path");

    // Named --view acts as the preset direction; WxH size is honoured.
    let (code, stdout, stderr) = run_forma(
        &[
            "render",
            "--view",
            "top",
            "--target",
            "1.4,0.5,0",
            "--frame-width",
            "0.8",
            "--size",
            "640x480",
            "--out",
            png_s,
            "-",
        ],
        PLATE,
    );
    assert_eq!(code, 0, "{stderr}");
    let line = stdout
        .lines()
        .find(|l| l.starts_with("frame: "))
        .expect("frame line");
    assert!(line.contains("target=[1.4000,0.5000,0.0000]"), "{line}");
    assert!(
        line.contains("width=0.8000 height=0.6000 px=640x480 scale=800.00px/unit"),
        "{line}"
    );
    let first = std::fs::read(&png).expect("framed PNG");
    assert_eq!(png_size(&first), (640, 480));

    // The equivalent --view "frame ..." string produces the same bytes.
    let (code, _, stderr) = run_forma(
        &[
            "render",
            "--view",
            "frame dir=top target=1.4,0.5,0 width=0.8 px=640x480",
            "--out",
            png_s,
            "-",
        ],
        PLATE,
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(std::fs::read(&png).expect("framed PNG"), first);

    // eval --json carries the camera in a "frame" key.
    let (code, stdout, stderr) = run_forma(
        &[
            "eval",
            "--json",
            "--render",
            png_s,
            "--dir",
            "-1,1,-1",
            "--target",
            "1.4,0.5,0.2",
            "--frame-width",
            "0.6",
            "-",
        ],
        PLATE,
    );
    assert_eq!(code, 0, "{stderr}");
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("one JSON object");
    assert_eq!(value["ok"], true);
    assert!(value["frame"]
        .as_str()
        .expect("frame string")
        .contains("px=512x512"));

    // Without framing flags nothing changes: no frame line, studio size.
    let (code, stdout, stderr) = run_forma(
        &[
            "render", "--size", "256", "--view", "top", "--out", png_s, "-",
        ],
        PLATE,
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(!stdout.contains("frame:"), "{stdout}");
    assert_eq!(
        png_size(&std::fs::read(&png).expect("studio PNG")),
        (256, 256)
    );

    std::fs::remove_file(&png).expect("remove PNG");
    std::fs::remove_dir(&dir).expect("remove test directory");
}

#[test]
fn framed_view_usage_errors_exit_2() {
    for args in [
        vec![
            "render", "--view", "quad", "--target", "0,0,0", "--out", "x.png", "-",
        ],
        vec!["render", "--size", "10x", "--out", "x.png", "-"],
        vec!["render", "--frame-width", "-1", "--out", "x.png", "-"],
        vec!["render", "--dir", "0,0,0", "--out", "x.png", "-"],
        vec!["render", "--target", "1,2", "--out", "x.png", "-"],
        vec![
            "render",
            "--view",
            "frame dir=top zoom=2",
            "--out",
            "x.png",
            "-",
        ],
        vec!["render", "--dir", "--out", "x.png"],
    ] {
        let (code, _, stderr) = run_forma(&args, PLATE);
        assert_eq!(code, 2, "{args:?}: {stderr}");
        assert!(stderr.starts_with("ERR: "), "{args:?}: {stderr}");
    }
}
