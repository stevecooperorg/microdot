//! Persist the editable graph, ordered node list and native SVG.

use crate::svg::render_graph;
use crate::json::JsonExporter;
use crate::util::write_if_different;
use anyhow::{anyhow, Result};
use microdot_core::graph::Graph;
use std::path::Path;
use std::sync::{Arc, RwLock};
use tokio::sync::mpsc::UnboundedSender;

/// Notify live viewers once their SVG is ready on disk.
pub fn persist_graph(
    json_file: &Path,
    graph: &Graph,
    compile_svg: bool,
    reload_tx: Option<&UnboundedSender<()>>,
) -> Result<String> {
    save_graph_files(json_file, graph)?;
    if !compile_svg {
        return Ok(format!("saved {}", json_file.display()));
    }
    let svg_path = json_file.with_extension("svg");
    write_if_different(&svg_path, render_graph(graph)?)?;
    if let Some(tx) = reload_tx {
        let _ = tx.send(());
    }
    Ok(format!("saved {}", svg_path.display()))

}

/// Persist from shared graph lock.
pub fn persist_locked(
    json_file: &Path,
    graph: &Arc<RwLock<Graph>>,
    compile_svg: bool,
    reload_tx: Option<&UnboundedSender<()>>,
) -> Result<String> {
    let graph = match graph.read() {
        Ok(graph) => graph,
        Err(e) => return Err(anyhow!(e.to_string())),
    };
    persist_graph(json_file, &graph, compile_svg, reload_tx)
}

fn save_graph_files(json_file: &Path, graph: &Graph) -> Result<()> {
    let mut json_exporter = JsonExporter::new();
    let json = json_exporter.export_json(graph);
    write_if_different(json_file, json)?;

    let mut list = String::new();
    for node in graph.ordered_nodes() {
        list.push_str(&node.label().to_string().replace(['\r', '\n'], " "));
        list.push('\n');
    }
    write_if_different(json_file.with_extension("nodes.txt"), list)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use microdot_core::Label;

    #[test]
    fn saves_nodes_in_downstream_order_even_with_cycles() {
        let dir = tempfile::tempdir().unwrap();
        let json = dir.path().join("plan.json");
        let list = dir.path().join("plan.nodes.txt");
        let mut graph = Graph::new();
        let mut add = |label| graph.insert_node(Label::new(label)).0;
        let sink = add("End");
        let a = add("Cycle A");
        let source = add("Start");
        let b = add("Cycle B");
        add("Isolated");
        graph.link_edge(&source, &b);
        graph.link_edge(&a, &b);
        graph.link_edge(&b, &a);
        graph.link_edge(&a, &sink);

        persist_graph(&json, &graph, false, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(&list).unwrap(),
            "Start\nIsolated\nCycle A\nCycle B\nEnd\n"
        );

        persist_graph(&json, &Graph::new(), false, None).unwrap();
        assert_eq!(std::fs::read_to_string(list).unwrap(), "");
    }
}
