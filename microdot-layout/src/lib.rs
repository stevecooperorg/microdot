//! Layered layout geometry for borrowed directed graphs. Coordinates increase
//! rightwards and downwards from the drawing's top-left corner.
//!
//! ```
//! use microdot_layout::{layout, LayoutOptions, Size};
//! use petgraph::graph::DiGraph;
//!
//! let mut graph = DiGraph::new();
//! let read = graph.add_node("read");
//! let write = graph.add_node("write");
//! let edge = graph.add_edge(read, write, ());
//! let mut options = LayoutOptions::default();
//! options.edge_labels.insert(edge, Size::new(32.0, 12.0));
//! let drawing = layout(&graph, &options, |_| Size::new(80.0, 24.0))?;
//! assert!(drawing.nodes[&read].y < drawing.nodes[&write].y);
//! assert_eq!(drawing.edges[&edge].label.unwrap().width, 32.0);
//! # Ok::<(), microdot_layout::LayoutError>(())
//! ```
mod curves;
pub use curves::CubicBezier;
mod geometry;
mod layers;
mod position;
mod routing;
mod simplex;

pub use geometry::{Point, Rect, Size};
use petgraph::graph::{DefaultIx, DiGraph, EdgeIndex, IndexType, NodeIndex};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    TopToBottom,
    LeftToRight,
}

/// A nonempty, disjoint group of nodes, with optional upright title dimensions.
#[derive(Clone, Debug)]
pub struct Cluster<Ix: IndexType = DefaultIx> {
    pub nodes: Vec<NodeIndex<Ix>>,
    pub title: Option<Size>,
}

#[derive(Clone, Debug)]
pub struct LayoutOptions<Ix: IndexType = DefaultIx> {
    pub direction: Direction,
    pub clusters: Vec<Cluster<Ix>>,
    pub edge_labels: BTreeMap<EdgeIndex<Ix>, Size>,
}

impl<Ix: IndexType> Default for LayoutOptions<Ix> {
    fn default() -> Self {
        Self {
            direction: Direction::default(),
            clusters: Vec::new(),
            edge_labels: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EdgeLayout {
    /// Boundary-to-boundary polyline in original source-to-target order.
    pub points: Vec<Point>,
    /// Obstacle-aware, connected cubic segments in the same source-to-target order.
    pub curves: Vec<CubicBezier>,
    pub label: Option<Rect>,
}

impl EdgeLayout {
    /// Reverse both representations of the route while preserving the label.
    pub fn reverse(&mut self) {
        self.points.reverse();
        self.curves.reverse();
        for curve in &mut self.curves {
            std::mem::swap(&mut curve.start, &mut curve.end);
            std::mem::swap(&mut curve.control1, &mut curve.control2);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterLayout {
    pub bounds: Rect,
    pub title: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout<Ix: IndexType = DefaultIx> {
    pub nodes: BTreeMap<NodeIndex<Ix>, Rect>,
    pub edges: BTreeMap<EdgeIndex<Ix>, EdgeLayout>,
    /// Same order as the input cluster list.
    pub clusters: Vec<ClusterLayout>,
    pub bounds: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    InvalidNodeSize(usize),
    InvalidEdgeLabel(usize),
    InvalidClusterTitle(usize),
    UnknownEdge(usize),
    UnknownNode(usize),
    RepeatedClusterMember(usize),
    EmptyCluster(usize),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNodeSize(i) => write!(f, "invalid dimensions for node {i}"),
            Self::InvalidEdgeLabel(i) => write!(f, "invalid label dimensions for edge {i}"),
            Self::InvalidClusterTitle(i) => write!(f, "invalid title dimensions for cluster {i}"),
            Self::UnknownEdge(i) => write!(f, "label refers to missing edge {i}"),
            Self::UnknownNode(i) => write!(f, "cluster refers to missing node {i}"),
            Self::RepeatedClusterMember(i) => {
                write!(f, "node {i} occurs in multiple cluster entries")
            }
            Self::EmptyCluster(i) => write!(f, "cluster {i} has no members"),
        }
    }
}
impl std::error::Error for LayoutError {}

/// Lay out a graph snapshot. Use the returned indices before removing graph
/// elements. Measured sizes must be positive and finite, up to one billion
/// caller units per side. The layout reserves fixed clearances in the same units.
pub fn layout<N, E, Ix: IndexType>(
    graph: &DiGraph<N, E, Ix>,
    options: &LayoutOptions<Ix>,
    mut node_size: impl FnMut(NodeIndex<Ix>) -> Size,
) -> Result<Layout<Ix>, LayoutError> {
    let direction = options.direction;
    let measure = |s: Size, error| {
        let valid = |v: f64| v > 0.0 && v <= 1e9;
        if valid(s.width) && valid(s.height) {
            Ok(s.oriented(direction))
        } else {
            Err(error)
        }
    };
    let mut sizes: Vec<_> = graph
        .node_indices()
        .map(|i| measure(node_size(i), LayoutError::InvalidNodeSize(i.index())))
        .collect::<Result<_, _>>()?;
    let n = sizes.len();
    let mut groups = vec![None; n];
    let mut titles = Vec::new();
    for (g, cluster) in options.clusters.iter().enumerate() {
        if cluster.nodes.is_empty() {
            return Err(LayoutError::EmptyCluster(g));
        }
        for &node in &cluster.nodes {
            let slot = groups
                .get_mut(node.index())
                .ok_or(LayoutError::UnknownNode(node.index()))?;
            if slot.replace(g).is_some() {
                return Err(LayoutError::RepeatedClusterMember(node.index()));
            }
        }
        titles.push(
            cluster
                .title
                .map(|s| measure(s, LayoutError::InvalidClusterTitle(g)))
                .transpose()?,
        );
    }

    let mut labels = vec![None; graph.edge_count()];
    for (&edge, &size) in &options.edge_labels {
        let slot = labels
            .get_mut(edge.index())
            .ok_or(LayoutError::UnknownEdge(edge.index()))?;
        *slot = Some(measure(size, LayoutError::InvalidEdgeLabel(edge.index()))?);
    }
    let endpoints: Vec<_> = graph
        .edge_indices()
        .map(|e| {
            let (a, b) = graph.edge_endpoints(e).unwrap();
            (a.index(), b.index())
        })
        .collect();
    let labelled: Vec<_> = labels.iter().map(Option::is_some).collect();
    let mut layers = layers::build(n, &endpoints, &labelled);
    layers.prepare_geometry(&endpoints, &labels, &mut sizes, &mut groups);
    let placement = position::place(&layers, &sizes, &groups, &titles, direction);
    let rects = &placement.rects;
    let obstacles: Vec<_> = rects
        .iter()
        .copied()
        .filter(|r| r.width > 0.0 && r.height > 0.0)
        .chain(placement.titles.iter().flatten().copied())
        .collect();
    let mut drawing = Layout {
        nodes: graph
            .node_indices()
            .map(|i| (i, rects[i.index()]))
            .collect(),
        edges: BTreeMap::new(),
        clusters: placement
            .clusters
            .iter()
            .zip(&placement.titles)
            .map(|(bounds, title)| ClusterLayout {
                bounds: bounds.expect("nonempty cluster has bounds"),
                title: *title,
            })
            .collect(),
        bounds: Rect::default(),
    };
    for e in graph.edge_indices() {
        let path = &layers.paths[e.index()];
        let label = layers.labels[e.index()].map(|id| rects[id]);
        let points = routing::route(path, rects, label, &obstacles);
        let curves = curves::fit(&points, &obstacles);
        drawing.edges.insert(
            e,
            EdgeLayout {
                points,
                curves,
                label,
            },
        );
    }
    drawing.finish(direction);
    Ok(drawing)
}

impl layers::Layers {
    fn prepare_geometry(
        &mut self,
        endpoints: &[(usize, usize)],
        labels: &[Option<Size>],
        sizes: &mut Vec<Size>,
        groups: &mut Vec<Option<usize>>,
    ) {
        let n = sizes.len();
        let vertex_count = self.rows.iter().map(Vec::len).sum();
        sizes.resize(vertex_count, Size::default());
        groups.resize(vertex_count, None);
        let mut loop_labels = vec![Vec::new(); n];
        for (e, &(a, b)) in endpoints.iter().enumerate() {
            if a == b {
                if let Some(size) = labels[e] {
                    let id = sizes.len();
                    sizes.push(size);
                    groups.push(groups[a]);
                    loop_labels[a].push(id);
                    self.labels[e] = Some(id);
                }
            } else {
                let path = &self.paths[e];
                if groups[a] == groups[b] {
                    for &id in &path[1..path.len() - 1] {
                        groups[id] = groups[a];
                    }
                }
                if let Some(id) = self.labels[e] {
                    sizes[id] = labels[e].unwrap();
                }
            }
        }
        for row in &mut self.rows {
            let mut expanded = Vec::new();
            for &id in row.iter() {
                expanded.push(id);
                if id < n {
                    expanded.append(&mut loop_labels[id]);
                }
            }
            *row = expanded;
        }
    }
}
