use libmicrodot::{json::JsonImporter, svg::render_graph};
use std::{fs, process::{Command, Stdio}};

#[test]
fn startup_replaces_stale_svg_from_saved_graph() {
    let dir = tempfile::tempdir().unwrap();
    let json = dir.path().join("graph.json");
    let svg = dir.path().join("graph.svg");
    let history = dir.path().join("history");
    fs::write(&json, r#"{"nodes":[{"id":"n0","label":"Saved task"}],"edges":[],"style":"compact"}"#).unwrap();
    fs::write(&svg, "stale diagram").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_microdot"))
        .args(["--file", json.to_str().unwrap(), "--history", history.to_str().unwrap()])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let loaded = JsonImporter::new(fs::read_to_string(&json).unwrap()).import().unwrap();
    let rendered = fs::read_to_string(&svg).unwrap();
    assert_eq!(rendered, render_graph(&loaded).unwrap());
    assert!(rendered.contains("Saved task"));
}
