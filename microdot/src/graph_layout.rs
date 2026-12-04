//! Measured node scenes and graph geometry for application renderers.
use crate::node_composition::{compose_nodes, ComposedNode};
use anyhow::Result;
use microdot_compose::{compose, Color, Composition, Element, FontCollection, TextStyle, Width};
use microdot_core::{graph::Graph, hash::HashTag, Direction, Id};
use microdot_layout::{layout, Cluster, Layout, LayoutOptions, Size};
use microdot_nodes::{DisplayMode, Families, Template};
use petgraph::graph::{DiGraph, EdgeIndex};
use std::collections::BTreeMap;

pub struct GraphDrawing {
    /// Node and edge indices correspond to the geometry. Edges retain their application IDs.
    pub graph: DiGraph<ComposedNode, Id>,
    pub geometry: Layout,
    pub edge_labels: BTreeMap<EdgeIndex, Composition>,
    /// Same order as the geometry's clusters. An unnamed group has no title scene.
    pub clusters: Vec<(HashTag, Option<Composition>)>,
}

fn measured(scene: &Composition) -> Size {
    Size::new(scene.size.width.into(), scene.size.height.into())
}

fn label_scene(label: &str, size: f32, families: Families<'_>, fonts: &FontCollection) -> Result<Composition> {
    let element = Element::text(label, TextStyle {
        family: families.text.into(), weight: 600, size, color: Color::rgb(51, 76, 72),
    });
    Ok(compose(&element, Width { min: 0., max: 288. }, fonts)?)
}

pub fn layout_graph(
    source: &Graph,
    template: Template,
    mode: DisplayMode,
    families: Families<'_>,
    fonts: &FontCollection,
) -> Result<GraphDrawing> {
    let mut graph = DiGraph::new();
    let mut indices = BTreeMap::new();
    let mut groups = BTreeMap::<HashTag, Vec<_>>::new();
    for node in compose_nodes(source, template, mode, families, fonts)? {
        let i = graph.add_node(node);
        indices.insert(graph[i].id.clone(), i);
        if let Some(group) = &graph[i].subgraph {
            groups.entry(group.clone()).or_default().push(i);
        }
    }
    for (id, from, to) in source.edge_snapshots() {
        graph.add_edge(indices[&from], indices[&to], id);
    }
    let mut options = LayoutOptions {
        direction: match source.direction() {
            Direction::TB | Direction::BT => microdot_layout::Direction::TopToBottom,
            Direction::LR | Direction::RL => microdot_layout::Direction::LeftToRight,
        },
        ..Default::default()
    };
    let mut edge_labels = BTreeMap::new();
    if mode == DisplayMode::Interactive {
        for edge in graph.edge_indices() {
            let label = label_scene(&graph[edge].to_string(), 12., families, fonts)?;
            options.edge_labels.insert(edge, measured(&label));
            edge_labels.insert(edge, label);
        }
    }
    let mut clusters = Vec::new();
    for (group, nodes) in groups {
        let name = group.to_string();
        let title = if name.is_empty() {
            None
        } else {
            Some(label_scene(&name, 14., families, fonts)?)
        };
        options.clusters.push(Cluster {
            nodes,
            title: title.as_ref().map(measured),
        });
        clusters.push((group, title));
    }

    // Rank reversed flows with the same engine, keeping text and titles upright.
    // Reversing in place preserves edge indices, including parallel edges.
    let reverse = matches!(source.direction(), Direction::BT | Direction::RL);
    if reverse {
        graph.reverse();
    }
    let mut geometry = layout(&graph, &options, |i| measured(&graph[i].scene))?;
    if reverse {
        graph.reverse();
        for edge in geometry.edges.values_mut() {
            edge.reverse();
        }
    }
    Ok(GraphDrawing {
        graph,
        geometry,
        edge_labels,
        clusters,
    })
}
