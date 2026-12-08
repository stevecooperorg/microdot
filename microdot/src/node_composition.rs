//! Compose application nodes in local coordinates before graph layout.
use microdot_compose::{Composition, Error, FontCollection};
use microdot_core::exporter::{Exporter, NodeHighlight};
use microdot_core::{graph::Graph, hash::HashTag, labels::NodeInfo, Direction, Id, Label};
use microdot_nodes::{DisplayMode, Families, Highlight, NodeContent, Template, ViewContext};

pub struct ComposedNode {
    pub id: Id,
    pub subgraph: Option<HashTag>,
    pub scene: Composition,
}

struct NodeCollector(Vec<(Id, NodeInfo, Highlight)>);

impl Exporter for NodeCollector {
    fn set_direction(&mut self, _: Direction) {}
    fn add_edge(&mut self, _: &Id, _: &Id, _: &Id) {}

    fn add_node(&mut self, id: &Id, label: &Label, highlight: NodeHighlight) {
        let highlight = match highlight {
            NodeHighlight::Normal => Highlight::Normal,
            NodeHighlight::SearchResult => Highlight::SearchResult,
            NodeHighlight::CurrentNode => Highlight::CurrentNode,
        };
        self.0.push((id.clone(), NodeInfo::parse(label), highlight));
    }
}

/// Returns one measured scene per node in graph export order.
pub fn compose_nodes(
    graph: &Graph,
    template: Template,
    mode: DisplayMode,
    families: Families<'_>,
    fonts: &FontCollection,
) -> Result<Vec<ComposedNode>, Error> {
    let mut nodes = NodeCollector(Vec::new());
    graph.export(&mut nodes);
    nodes
        .0
        .into_iter()
        .map(|(id, info, highlight)| {
            let content = NodeContent {
                id: id.to_string(),
                title: info.label,
                tags: info.tags.iter().map(ToString::to_string).collect(),
                variables: info
                    .variables
                    .iter()
                    .map(|v| (v.name.clone(), v.value.to_string()))
                    .collect(),
                image: None,
            };
            let scene =
                template.compose(&content, ViewContext { mode, highlight }, families, fonts)?;
            Ok(ComposedNode {
                id,
                subgraph: info.subgraph,
                scene,
            })
        })
        .collect()
}

/// The application keeps style choice in the graph and delegates design to templates.
pub fn template_for_style(style: microdot_core::NodeStyle) -> Template {
    match style {
        microdot_core::NodeStyle::Business => Template::Business,
        microdot_core::NodeStyle::Story => Template::Story,
        microdot_core::NodeStyle::Compact => Template::Compact,
    }
}
