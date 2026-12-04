//! Rust-authored node templates for Microdot.
//!
//! Supply the same content and view context to any template. Register the two
//! family names in the application's font collection before composing. They can
//! name the same family if only one is available.
//!
//! Compose the cards first, then pass their measured dimensions to graph layout.
//! Each display list uses its own local origin; the returned node rectangle
//! gives the renderer the translation for that card.
//!
//! ```
//! use microdot_compose::FontCollection;
//! use microdot_nodes::{Families, NodeContent, Template, ViewContext};
//! use microdot_layout::{layout, LayoutOptions, Size};
//! use petgraph::graph::DiGraph;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut fonts = FontCollection::default();
//! # let font_bytes = include_bytes!("../../microdot-compose/tests/fonts/Tuffy.ttf").to_vec();
//! fonts.add("Body", 400, font_bytes, 0)?;
//! let families = Families { text: "Body", display: "Body" };
//! let mut graph = DiGraph::new();
//! for (id, title) in [("n1", "Prepare release"), ("n2", "Approve release")] {
//!     let data = NodeContent { id: id.into(), title: title.into(), ..Default::default() };
//!     graph.add_node(Template::Business.compose(&data, ViewContext::default(), families, &fonts)?);
//! }
//! let mut nodes = graph.node_indices();
//! let (prepare, approve) = (nodes.next().unwrap(), nodes.next().unwrap());
//! graph.add_edge(prepare, approve, ());
//! let drawing = layout(&graph, &LayoutOptions::default(), |node| {
//!     let size = graph[node].size;
//!     Size::new(size.width.into(), size.height.into())
//! })?;
//! assert!(drawing.nodes[&approve].y > drawing.nodes[&prepare].y);
//! # Ok(()) }
//! ```
use microdot_compose::{
    compose, Anchor, Color, Composition, Element, Error, FontCollection, ImageAsset, Insets,
    TextStyle, Width,
};

/// Application data for one node. Variables retain their presentation order.
#[derive(Clone, Debug, Default)]
pub struct NodeContent {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub variables: Vec<(String, String)>,
    pub image: Option<ImageAsset>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayMode {
    #[default]
    Interactive,
    Presentation,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Highlight {
    #[default]
    Normal,
    SearchResult,
    CurrentNode,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ViewContext {
    pub mode: DisplayMode,
    pub highlight: Highlight,
}

/// Names under which the application registered its text and display faces.
/// Story uses the display family for its headline. All metadata uses the text family.
#[derive(Clone, Copy, Debug)]
pub struct Families<'a> {
    pub text: &'a str,
    pub display: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Business,
    Story,
    Compact,
}

impl Template {
    /// Measure and position a node, returning a renderer-independent display list.
    pub fn compose(
        self,
        node: &NodeContent,
        view: ViewContext,
        families: Families<'_>,
        fonts: &FontCollection,
    ) -> Result<Composition, Error> {
        let card = Card {
            node,
            view,
            families,
        };
        let (element, width) = match self {
            Self::Business => (
                card.business(),
                Width {
                    min: 256.,
                    max: 256.,
                },
            ),
            Self::Story => (
                card.story(fonts)?,
                Width {
                    min: 192.,
                    max: STORY_WIDTH,
                },
            ),
            Self::Compact => (
                card.compact(),
                Width {
                    min: 60.,
                    max: 180.,
                },
            ),
        };
        compose(&element, width, fonts)
    }
}

const STORY_WIDTH: f32 = 288.;
const INK: Color = Color::rgb(29, 43, 45);
const PAPER: Color = Color::rgb(253, 247, 236);
const WHITE: Color = Color::rgb(255, 255, 255);

struct Card<'a> {
    node: &'a NodeContent,
    view: ViewContext,
    families: Families<'a>,
}

fn text(value: &str, family: &str, size: f32, weight: u16, color: Color) -> Element {
    Element::text(
        value,
        TextStyle {
            family: family.into(),
            weight,
            size,
            color,
        },
    )
}

fn pill(label: Element, fill: Color) -> Element {
    label
        .padding(Insets {
            top: 3.,
            right: 7.,
            bottom: 3.,
            left: 7.,
        })
        .background(fill, 8.)
}

impl Card<'_> {
    fn id(&self) -> Option<&str> {
        (self.view.mode == DisplayMode::Interactive && !self.node.id.is_empty())
            .then_some(self.node.id.as_str())
    }

    fn accent(&self, normal: Color) -> Color {
        match self.view.highlight {
            Highlight::Normal => normal,
            Highlight::SearchResult => Color::rgb(148, 76, 7),
            Highlight::CurrentNode => Color::rgb(49, 66, 158),
        }
    }

    fn body_text(&self, value: &str, size: f32, weight: u16, color: Color) -> Element {
        text(value, self.families.text, size, weight, color)
    }

    fn tags(&self) -> Option<Element> {
        let tags: Vec<_> = self
            .node
            .tags
            .iter()
            .map(|tag| {
                let palette = microdot_colors::colors::color_for_name(tag);
                let (r, g, b) = palette
                    .interpolate(microdot_colors::colors::Colors::white(), 0.72)
                    .to_rgb();
                pill(self.body_text(tag, 11., 600, INK), Color::rgb(r, g, b))
            })
            .collect();
        (!tags.is_empty()).then(|| Element::row(tags, 5.))
    }

    /// A fixed-width ink-on-mist card. The variables form a compact fact sheet.
    fn business(&self) -> Element {
        let accent = self.accent(Color::rgb(21, 94, 91));
        let mut fields = Vec::new();
        if let Some(id) = self.id() {
            fields.push(self.body_text(id, 11., 600, accent));
        }
        fields.push(self.body_text(&self.node.title, 20., 700, INK));
        if !self.node.variables.is_empty() {
            let facts = self
                .node
                .variables
                .iter()
                .map(|(name, value)| {
                    Element::row(
                        vec![
                            self.body_text(name, 12., 600, accent),
                            self.body_text(value, 12., 400, INK),
                        ],
                        6.,
                    )
                })
                .collect();
            fields.push(Element::column(facts, 4.));
        }
        if let Some(tags) = self.tags() {
            fields.push(tags);
        }
        Element::column(fields, 9.)
            .padding(Insets::all(15.))
            .background(Color::rgb(246, 250, 248), 6.)
            .padding(Insets {
                top: 4.,
                right: 1.,
                bottom: 1.,
                left: 1.,
            })
            .background(accent, 7.)
    }

    /// An editorial card with an optional full-bleed illustration and serif headline.
    fn story(&self, fonts: &FontCollection) -> Result<Element, Error> {
        let accent = self.accent(Color::rgb(113, 58, 38));
        let mut sections = Vec::new();
        let mut body = Vec::new();
        let mut body_id = self.id();
        if let Some(asset) = &self.node.image {
            let mut image = Element::image(asset.clone(), STORY_WIDTH);
            // Measure the potential overlay using the same width and supplied
            // font as the final card. Panoramas and multi-line IDs use the body
            // when they leave too little space for a complete badge.
            if let Some(id) = body_id {
                const INSET: f32 = 8.;
                let hero = compose(
                    &image,
                    Width {
                        min: 0.,
                        max: STORY_WIDTH,
                    },
                    fonts,
                )?
                .size;
                let badge = pill(self.body_text(id, 11., 600, WHITE), accent);
                let available = Width {
                    min: 0.,
                    max: hero.width - 2. * INSET,
                };
                let badge_size = compose(&badge, available, fonts)?.size;
                if badge_size.height <= hero.height - 2. * INSET {
                    image = image.overlay(badge, Anchor::BottomLeft, INSET);
                    body_id = None;
                }
            }
            sections.push(image);
        }
        if let Some(id) = body_id {
            body.push(self.body_text(id, 11., 600, accent));
        }
        body.push(text(
            &self.node.title,
            self.families.display,
            24.,
            600,
            accent,
        ));
        if let Some(tags) = self.tags() {
            body.push(tags);
        }
        for (name, value) in &self.node.variables {
            body.push(self.body_text(&format!("{name} · {value}"), 12., 400, INK));
        }
        sections.push(Element::column(body, 7.).padding(Insets::all(14.)));
        Ok(Element::column(sections, 0.)
            .background(PAPER, 12.)
            .clip(12.))
    }

    /// A narrow, content-sized label intended for dense diagrams.
    fn compact(&self) -> Element {
        let fill = self.accent(INK);
        let mut items = Vec::new();
        if let Some(id) = self.id() {
            items.push(self.body_text(id, 10., 500, Color::rgb(229, 227, 220)));
        }
        items.push(self.body_text(&self.node.title, 13., 600, WHITE));
        Element::row(items, 6.)
            .padding(Insets {
                top: 6.,
                right: 9.,
                bottom: 6.,
                left: 9.,
            })
            .background(fill, 5.)
    }
}
