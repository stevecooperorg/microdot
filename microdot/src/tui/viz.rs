//! TUI graph preview: Microdot positions nodes and the terminal renderer paints character cells.

use super::theme::Theme;
use crate::graph_layout::{layout_graph, GraphDrawing};
use crate::svg::{FAMILIES, FONTS};
use microdot_nodes::DisplayMode;
use microdot_core::graph::Graph;
use microdot_core::Id;
use microdot_termgraph::{
    display_label, node_box_width, BoxBorder, CellRoute, ClusterBox, LabelMode, PlacedEdge, PlacedNode, Scene, NODE_BOX_HEIGHT,
};
use std::collections::HashMap;
use microdot_layout::{Point, Rect};

// The 256-unit Business card leaves room for a truncated terminal label
// and its border. Terminal cells are roughly twice as tall as they are wide.
const CELL_WIDTH: f64 = 8.;
const CELL_HEIGHT: f64 = 16.;

pub struct VizState {
    pub scene: Option<Scene>,
    pub label_mode: LabelMode,
    theme: Theme,
    structure_epoch: u64,
    last_built_epoch: u64,
    last_error: Option<String>,
}

impl VizState {
    pub fn new(theme: Theme) -> Self {
        Self {
            scene: None,
            label_mode: LabelMode::Truncate(24),
            theme,
            structure_epoch: 0,
            last_built_epoch: u64::MAX,
            last_error: None,
        }
    }

    pub fn mark_structure_changed(&mut self) {
        self.structure_epoch = self.structure_epoch.wrapping_add(1);
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn rebuild_if_needed(&mut self, graph: &Graph) {
        if self.last_built_epoch == self.structure_epoch && self.scene.is_some() {
            return;
        }
        self.rebuild(graph);
    }

    pub fn rebuild(&mut self, graph: &Graph) {
        if graph.node_snapshots().is_empty() {
            self.scene = None;
            self.last_error = None;
            self.last_built_epoch = self.structure_epoch;
            return;
        }

        match layout_graph(graph, crate::node_composition::template_for_style(graph.style()), DisplayMode::Interactive, FAMILIES, &FONTS) {
            Ok(layout) => {
                self.scene = Some(scene_from_layout(
                    graph,
                    &layout,
                    self.label_mode,
                    self.theme,
                ));
                self.last_error = None;
            }
            Err(e) => {
                self.scene = None;
                self.last_error = Some(format!("layout failed: {e}"));
            }
        }
        self.last_built_epoch = self.structure_epoch;
    }

    pub fn apply_highlights(
        &mut self,
        selected_node: Option<&Id>,
        selected_edge: Option<&Id>,
        search_hits: &[Id],
    ) {
        let Some(scene) = self.scene.as_mut() else {
            return;
        };
        let theme = self.theme;
        let default_node = theme.default_node_style();
        let default_edge = theme.default_edge_style();
        for node in &mut scene.nodes {
            node.style = default_node.clone();
        }
        for edge in &mut scene.edges {
            edge.style = default_edge.clone();
        }

        let hit_ids: std::collections::HashSet<String> =
            search_hits.iter().map(|id| id.to_string()).collect();

        for node in &mut scene.nodes {
            if hit_ids.contains(&node.id) {
                node.style.border_color = theme.search_node_border;
                node.style.text_color = theme.search_node_text;
            }
            if selected_node.is_some_and(|id| id.to_string() == node.id) {
                node.style.border = BoxBorder::Rounded;
                node.style.border_color = theme.selected_node_border;
                node.style.text_color = theme.selected_node_text;
            }
        }

        if let Some(eid) = selected_edge {
            if let Some(edge) = scene.edge_mut(&eid.to_string()) {
                edge.style.line_color = theme.selected_edge;
                edge.style.text_color = theme.selected_edge;
            }
        }
    }

    pub fn set_truncate(&mut self) {
        self.label_mode = LabelMode::Truncate(24);
        self.mark_structure_changed();
    }

    pub fn set_numeric_ids(&mut self) {
        self.label_mode = LabelMode::Ids;
        self.mark_structure_changed();
    }
}

fn scene_from_layout(
    graph: &Graph,
    layout: &GraphDrawing,
    label_mode: LabelMode,
    theme: Theme,
) -> Scene {
    let labels: HashMap<String, String> = graph
        .node_snapshots()
        .into_iter()
        .map(|(id, label)| (id.to_string(), label.to_string()))
        .collect();

    let mut scene = Scene::new();
    scene.label_mode = label_mode;
    scene.padding = 1;

    let node_style = theme.default_node_style();
    let edge_style = theme.default_edge_style();

    for (&index, rect) in &layout.geometry.nodes {
        let id = layout.graph[index].id.to_string();
        let mut node = PlacedNode {
            label: labels[&id].clone(),
            id,
            x: 0,
            y: 0,
            style: node_style.clone(),
        };
        let width = node_box_width(&display_label(&node, label_mode));
        let center = rect.center();
        node.x = (center.x / CELL_WIDTH - width as f64 / 2.).round().max(0.) as usize;
        node.y = (center.y / CELL_HEIGHT - NODE_BOX_HEIGHT as f64 / 2.).round().max(0.) as usize;
        scene.nodes.push(node);
    }

    for ((name, _), cluster) in layout.clusters.iter().zip(&layout.geometry.clusters) {
        let bounds = cluster.bounds;
        let (r, g, b) = microdot_colors::colors::color_for_name(&name.to_string()).to_rgb();
        scene.clusters.push(ClusterBox {
            color: ratatui::style::Color::Rgb(r, g, b),
            left: col(bounds.x), top: row(bounds.y), right: col(bounds.right()), bottom: row(bounds.bottom()),
            title: name.to_string(), title_at: cluster.title.map(|r| (col(r.x),row(r.y))),
        });
    }
    for (&edge, route) in &layout.geometry.edges {
        let id = layout.graph[edge].to_string();
        let (source, target) = layout.graph.edge_endpoints(edge).unwrap();
        let port = |index: petgraph::graph::NodeIndex, point| {
            terminal_port(&scene.nodes[index.index()], label_mode, layout.geometry.nodes[&index], point)
        };
        let mut points = vec![port(source,route.points[0])];
        points.extend(route.points.iter().map(|p| (col(p.x),row(p.y))));
        points.push(port(target,*route.points.last().unwrap()));
        points.dedup();
        scene.routes.insert(id.clone(), CellRoute { points, label_at: route.label.map(|r| (col(r.x),row(r.center().y))) });
        scene.edges.push(PlacedEdge {
            from: layout.graph[source].id.to_string(), to: layout.graph[target].id.to_string(),
            label: id.clone(), id, style: edge_style.clone(), parallel_offset: 0,
        });
    }
    scene
}

fn col(value: f64) -> usize { (value / CELL_WIDTH).round() as usize }
fn row(value: f64) -> usize { (value / CELL_HEIGHT).round() as usize }

// Join the routed card boundary to the corresponding face of its smaller text box.
fn terminal_port(node: &PlacedNode, mode: LabelMode, rect: Rect, point: Point) -> (usize,usize) {
    let width = node_box_width(&display_label(node,mode));
    if (point.y - rect.y).abs() < 1e-6 {
        (node.x + width / 2, node.y.saturating_sub(1))
    } else if (point.y - rect.bottom()).abs() < 1e-6 {
        (node.x + width / 2, node.y + NODE_BOX_HEIGHT)
    } else if (point.x - rect.x).abs() < 1e-6 {
        (node.x.saturating_sub(1), node.y + 1)
    } else {
        (node.x + width, node.y + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use microdot_core::Label;

    #[test]
    fn native_layout_builds_scene() {
        let mut graph = Graph::new();
        let (a, _) = graph.insert_node(Label::new("A"));
        let (b, _) = graph.insert_node(Label::new("B"));
        graph.link_edge(&a, &b);

        let mut viz = VizState::new(Theme::night());
        viz.rebuild(&graph);
        let scene = viz.scene.unwrap();
        assert!(scene.nodes[0].y < scene.nodes[1].y);
        assert_eq!(scene.nodes.len(), 2);
        assert_eq!(scene.edges.len(), 1);
    }
}
