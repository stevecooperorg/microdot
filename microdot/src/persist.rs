//! Persist JSON, DOT and an ordered node list and optionally compile SVG.

use crate::graphviz::{self, DisplayMode, GraphVizExporter};
use crate::json::JsonExporter;
use crate::util::write_if_different;
use anyhow::{anyhow, Result};
use microdot_core::graph::Graph;
use microdot_core::CommandResult;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::sync::mpsc::UnboundedSender;

/// Write JSON, DOT and the node list beside `json_file`. When `compile_svg` is true, run Graphviz
/// and optionally notify a live-preview channel.
pub fn persist_graph(
    json_file: &Path,
    graph: &Graph,
    compile_svg: bool,
    reload_tx: Option<&UnboundedSender<()>>,
) -> Result<String> {
    let interactive_dot_file = save_graph_files(json_file, graph)?;
    if !compile_svg {
        return Ok(format!(
            "saved json/dot: {}",
            interactive_dot_file.to_string_lossy()
        ));
    }
    Ok(compile_dot(interactive_dot_file, reload_tx).to_string())
}

/// Persist from shared graph lock (acquires write lock).
pub fn persist_locked(
    json_file: &Path,
    graph: &Arc<RwLock<Graph>>,
    compile_svg: bool,
    reload_tx: Option<&UnboundedSender<()>>,
) -> Result<String> {
    let graph = match graph.write() {
        Ok(graph) => graph,
        Err(e) => return Err(anyhow!(e.to_string())),
    };
    persist_graph(json_file, &graph, compile_svg, reload_tx)
}

pub(crate) fn save_graph_files(json_file: &Path, graph: &Graph) -> Result<PathBuf> {
    let mut json_exporter = JsonExporter::new();
    let json = json_exporter.export_json(graph);
    write_if_different(json_file, json)?;

    let mut dot_exporter = GraphVizExporter::new(DisplayMode::Interactive);
    let interactive_dot = dot_exporter.export_dot(graph);
    let interactive_dot_file = json_file.with_extension("dot");
    write_if_different(&interactive_dot_file, interactive_dot)?;

    let mut list = String::new();
    for node in graph.ordered_nodes() {
        list.push_str(&node.label().to_string().replace(['\r', '\n'], " "));
        list.push('\n');
    }
    write_if_different(json_file.with_extension("nodes.txt"), list)?;

    Ok(interactive_dot_file)
}

fn compile_dot(
    interactive_dot_file: PathBuf,
    reload_tx: Option<&UnboundedSender<()>>,
) -> CommandResult {
    let svg_compile = graphviz::compile(&interactive_dot_file);

    if svg_compile.is_ok() {
        if let Some(tx) = reload_tx {
            let _ = tx.send(());
        }
    }

    let msg = match svg_compile {
        Ok(_) => format!(
            "compiled interactive dot: {}",
            interactive_dot_file.to_string_lossy()
        ),
        Err(e) => format!("failed to compile interactive dot to svg: {}", e),
    };

    CommandResult::new(msg)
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
