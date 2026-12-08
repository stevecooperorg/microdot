use libmicrodot::{dispatch::dispatch_command, json::{JsonExporter, JsonImporter}, parser::parse_line, persist::persist_graph};
use microdot_core::{graph::Graph, Label, Line, NodeStyle};
use std::sync::{Arc, RwLock};

#[test]
fn commands_report_options_and_persist_styles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("graph.json");
    let graph = Arc::new(RwLock::new(Graph::new()));
    graph.write().unwrap().insert_node(Label::new("A sample task #tag"));

    for command in ["style", "style missing"] {
        let result = dispatch_command(parse_line(Line::new(command)), &graph, &path);
        assert!(!result.dirty);
        assert!(result.messages.join(" ").contains("business, story, compact"));
        assert_eq!(graph.read().unwrap().style(), NodeStyle::Business);
    }

    let mut outputs = Vec::new();
    for (name, style) in [("business", NodeStyle::Business), ("STORY", NodeStyle::Story), ("compact", NodeStyle::Compact)] {
        let command = format!("style {name}");
        let result = dispatch_command(parse_line(Line::new(command)), &graph, &path);
        assert!(result.dirty);
        let locked = graph.read().unwrap();
        assert_eq!(locked.style(), style);
        persist_graph(&path, &locked, true, None).unwrap();
        outputs.push(std::fs::read_to_string(path.with_extension("svg")).unwrap());
        let imported = JsonImporter::load(&path).unwrap();
        assert_eq!(imported.style(), style);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&JsonExporter::new().export_json(&imported)).unwrap()["style"], style.name());
    }
    assert_ne!(outputs[0], outputs[1]);
    assert_ne!(outputs[1], outputs[2]);
}

#[test]
fn older_graphs_default_to_business() {
    for extra in ["", r#", "is_left_right": true"#, r#", "direction": "RL""#] {
        let json = format!(r#"{{"nodes":[],"edges":[]{extra}}}"#);
        assert_eq!(JsonImporter::new(json).import().unwrap().style(), NodeStyle::Business);
    }
}
