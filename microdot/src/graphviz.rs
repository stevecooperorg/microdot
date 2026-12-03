use crate::btreemap;
use crate::util::write_if_different;
use anyhow::{anyhow, Context, Result};
use askama::Template;
use command_macros::cmd;
use hyphenation::{Language, Load, Standard};
use microdot_colors::colors::{Color, ColorScheme, Colors};
use microdot_core::exporter::{Exporter, NodeHighlight};
use microdot_core::graph::Graph;
use microdot_core::hash::HashTag;
use microdot_core::labels::NodeInfo;
use microdot_core::util::generate_hash;
use microdot_core::{Direction, Id, Label};
use once_cell::sync::OnceCell;
use regex::Regex;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use textwrap::wrap_algorithms::{wrap_optimal_fit, Penalties};
use textwrap::{fill, Options, WordSplitter};

#[derive(Copy, Clone)]
pub enum DisplayMode {
    Interactive,
    Presentation,
}

/// Lay out DOT source with Graphviz (`-Tplain`) and return node positions.
pub fn layout_dot_plain(dot_source: &str) -> Result<PlainLayout> {
    dot::DotCompiler::layout_plain(dot_source)
}

pub fn compile(path: &Path) -> Result<()> {
    let input_str = std::fs::read_to_string(path)?;
    let out_file = path.with_extension("svg");
    let svg = dot::DotCompiler::compile_dot_str(input_str)?;
    write_if_different(out_file, svg)?;
    Ok(())
}

#[derive(Template)]
#[template(path = "image_page.html")]
pub struct ImagePage {
    image_title: String,
    image_url: String,
}

impl ImagePage {
    pub fn new(image_title: impl Into<String>, image_url: impl Into<String>) -> Self {
        Self {
            image_title: image_title.into(),
            image_url: image_url.into(),
        }
    }
}

#[derive(Clone)]
pub struct GraphVizRenderOptions {
    /// Text wrap length for horizontal direction (TB/LR)
    pub wrap_length_horizontal: usize,
    /// Text wrap length for vertical direction (TB/RL)
    pub wrap_length_vertical: usize,
    /// Minimum node width for horizontal direction
    pub node_width_horizontal: f32,
    /// Minimum node width for vertical direction
    pub node_width_vertical: f32,
    /// Minimum node height
    pub node_height: f32,
    /// Rank separation (spacing between ranks/layers)
    pub rank_separation: f32,
    /// Node separation (spacing between nodes in the same rank)
    pub node_separation: f32,
    /// Hyphenation minimum word length (before, after)
    pub hyphenation_minima: (usize, usize),
}

impl Default for GraphVizRenderOptions {
    fn default() -> Self {
        Self {
            wrap_length_horizontal: 40,
            wrap_length_vertical: 25,
            node_width_horizontal: 4.0,
            node_width_vertical: 2.5,
            node_height: 1.0,
            rank_separation: 0.75,
            node_separation: 0.5,
            hyphenation_minima: (3, 3),
        }
    }
}

impl GraphVizRenderOptions {
    pub fn compact() -> Self {
        Self {
            wrap_length_horizontal: 25,
            wrap_length_vertical: 15,
            node_width_horizontal: 2.0,
            node_width_vertical: 1.0,
            node_height: 1.0,
            rank_separation: 0.5,
            node_separation: 0.25,
            hyphenation_minima: (3, 3),
        }
    }
}


pub struct GraphVizExporter {
    nodes: Vec<NodeHtmlLabelViewModel>,
    subgraphs: BTreeMap<HashTag, Vec<NodeHtmlLabelViewModel>>,
    edges: Vec<EdgeViewModel>,
    direction: Direction,
    display_mode: DisplayMode,
    render_options: GraphVizRenderOptions,
}

fn template(template_str: &str, variables: &BTreeMap<&str, String>) -> String {
    let mut result = template_str.to_string();
    for (k, v) in variables.iter() {
        let search_for = format!("${{{}}}", k);
        result = result.replace(&search_for, v);
    }
    result
}

impl Exporter for GraphVizExporter {
    fn set_direction(&mut self, direction: Direction) {
        self.direction = direction;
    }

    fn add_node(&mut self, id: &Id, label: &Label, highlight: NodeHighlight) {
        // TODO: probably horrific perf.

        let wrap_size = if self.direction.to_bool() {
            self.render_options.wrap_length_horizontal
        } else {
            self.render_options.wrap_length_vertical
        };
        let wrapping_options = {
            let mut dictionary = Standard::from_embedded(Language::EnglishUS).unwrap();
            dictionary.minima = (
                self.render_options.hyphenation_minima.0,
                self.render_options.hyphenation_minima.1,
            );
            let splitter = WordSplitter::Hyphenation(dictionary);
            Options::new(wrap_size).word_splitter(splitter)
        };

        let NodeInfo {
            label: label_text,
            tags,
            variables,
            subgraph,
        } = NodeInfo::parse(label);

        let id = match self.display_mode {
            DisplayMode::Interactive => id.to_string(),
            DisplayMode::Presentation => "".to_string(),
        };

        let label_text = fill(&label_text, wrapping_options);

        let bgcolor = match highlight {
            NodeHighlight::Normal => Colors::white(),
            NodeHighlight::SearchResult => Color::from_rgb(208, 204, 204),
            NodeHighlight::CurrentNode => Colors::white(),
        };

        let mut hash_tags: Vec<_> = vec![];
        for tag in &tags {
            let label = tag.to_string();
            let bgcolor = tag_adjust(ColorScheme::series(tag.hash()).get_fill_color());
            let model = HashTagViewModel { label, bgcolor };
            hash_tags.push(model);
        }

        for var in variables.iter() {
            let label = format!("{}", var);
            let bgcolor =
                tag_adjust(ColorScheme::series(generate_hash(&var.name)).get_fill_color());
            let model = HashTagViewModel { label, bgcolor };
            hash_tags.push(model);
        }

        let (width_in, height_in) = self.node_box_inches();
        // Graphviz HTML WIDTH and HEIGHT are in points. The node width and
        // height attributes are the same size in inches.
        let table_width = inches_to_points(width_in);
        let table_height = inches_to_points(height_in);
        let valign = if hash_tags.is_empty() {
            "MIDDLE"
        } else {
            "BOTTOM"
        };

        let label_vm = NodeHtmlLabelViewModel {
            id,
            label: escape_label(&label_text),
            label_wrapped: to_dot_label_string(&label_text),
            hash_tags,
            bgcolor,
            table_width,
            table_height,
            valign: valign.to_string(),
        };

        let target = match subgraph {
            Some(subgraph_id) => self.subgraphs.entry(subgraph_id).or_default(),
            None => &mut self.nodes,
        };

        target.push(label_vm);
    }

    fn add_edge(&mut self, id: &Id, from: &Id, to: &Id) {
        let edge_vm = EdgeViewModel {
            display_mode: self.display_mode,
            id: id.clone(),
            from: from.clone(),
            to: to.clone(),
        };

        self.edges.push(edge_vm);
    }
}

struct EdgeViewModel {
    display_mode: DisplayMode,
    id: Id,
    from: Id,
    to: Id,
}

impl Display for EdgeViewModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {} -> {}", self.id, self.from, self.to)
    }
}

impl Template for EdgeViewModel {
    fn render_into(&self, writer: &mut (impl std::fmt::Write + ?Sized)) -> askama::Result<()> {
        let edge_params = btreemap! {
            "id" => self.id.to_string(),
            "escaped_id" => escape_id(self.id.to_string()),
            "escaped_from" => escape_id(self.from.to_string()),
            "escaped_to" => escape_id(self.to.to_string()),
        };

        let line = match self.display_mode {
            DisplayMode::Interactive => template(
                r#"    ${escaped_from} -> ${escaped_to} [label=${escaped_id}];"#,
                &edge_params,
            ),
            DisplayMode::Presentation => {
                template(r#"    ${escaped_from} -> ${escaped_to};"#, &edge_params)
            }
        };

        writer.write_str(&line)?;
        Ok(())
    }

    const EXTENSION: Option<&'static str> = None;
    const SIZE_HINT: usize = 0;
    const MIME_TYPE: &'static str = "";
}

impl GraphVizExporter {
    pub fn new(display_mode: DisplayMode) -> Self {
        Self::with_options(display_mode, GraphVizRenderOptions::compact())
    }

    pub fn with_options(display_mode: DisplayMode, render_options: GraphVizRenderOptions) -> Self {
        Self {
            direction: Direction::TB,
            nodes: Default::default(),
            edges: Default::default(),
            subgraphs: Default::default(),
            display_mode,
            render_options,
        }
    }

    fn build(&self) -> String {
        let mut built = String::new();
        for node in &self.nodes {
            let line = node.render().unwrap();
            built.push_str(&line);
            built.push('\n');
        }

        for (subgraph_id, nodes) in self.subgraphs.iter() {
            let bgcolor = subgraph_adjust(ColorScheme::series(subgraph_id.hash()).get_fill_color());
            let color = Color::from_rgb(255, 255, 255);
            built.push_str(&format!(
                "  subgraph cluster_{} {{\n",
                subgraph_id.to_string().replace('#', "")
            ));
            built.push_str(&format!("  label=\"{}\"", subgraph_id));
            built.push('\n');
            built.push_str(&format!("  bgcolor=\"{}\"", bgcolor));
            built.push('\n');
            built.push_str(&format!("  fontcolor=\"{}\"", color));
            built.push('\n');
            for node in nodes {
                let line = node.render().unwrap();
                built.push_str(&line);
                built.push('\n');
            }
            built.push_str("  }\n");
        }

        built.push('\n');

        for edge in &self.edges {
            let line = edge.render().unwrap();
            built.push_str(&line);
            built.push('\n');
        }

        built
    }

    pub fn export_dot(&mut self, graph: &Graph) -> String {
        graph.export(self);

        let rank_dir = self.direction.to_string().to_string();
        let edge_color = ColorScheme::normal().get_stroke_color();
        let inner_content = self.build();

        let (width, _) = self.node_box_inches();
        let vm = GraphViewModel {
            rank_dir,
            edge_color,
            inner_content,
            width,
            rank_separation: self.render_options.rank_separation,
            node_separation: self.render_options.node_separation,
            node_height: self.render_options.node_height,
        };
        vm.render().unwrap()
    }

    fn node_box_inches(&self) -> (f32, f32) {
        let width = if self.direction.to_bool() {
            self.render_options.node_width_horizontal
        } else {
            self.render_options.node_width_vertical
        };
        (width, self.render_options.node_height)
    }
}

fn inches_to_points(inches: f32) -> u32 {
    (inches * 72.0).round() as u32
}

fn to_dot_label_string(label: &str) -> String {
    format!("\"{}\"", label.replace('\n', "\\n").replace('"', "\\\""))
}

fn tag_adjust(color: Color) -> Color {
    color.mix(Colors::white()).mute(1.0f64, 0.9f64)
}

fn subgraph_adjust(color: Color) -> Color {
    color.mute(1.0f64, 0.6f64)
}

fn escape_label(label: &str) -> String {
    label
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_id<S: Into<String>>(id: S) -> String {
    let id: String = id.into();
    format!("\"{}\"", id.replace('"', "\\\""))
}

#[allow(dead_code)]
fn prepare_label(label: &str, wrap: f64) -> String {
    let splitter = textwrap::WordSeparator::UnicodeBreakProperties;
    let fragments: Vec<_> = splitter.find_words(label).collect();
    let lines = match wrap_optimal_fit(&fragments, &[wrap], &Penalties::new()) {
        Ok(lines) => lines,
        Err(_) => return "<wrap failed>".into(),
    };
    let mut res = String::new();
    for line in &lines {
        let words = line.iter().map(|w| w.word).collect::<Vec<_>>().join(" ");
        res.push_str(&words);
        res.push('\n');
    }
    if !lines.is_empty() {
        res.truncate(res.len() - 1)
    }
    res
}

#[derive(Template)]
#[template(path = "node.html")]
#[allow(dead_code)]
struct NodeHtmlLabelViewModel {
    id: String,
    label: String,
    label_wrapped: String,
    hash_tags: Vec<HashTagViewModel>,
    bgcolor: Color,
    /// Minimum table width in points, matching the node width.
    table_width: u32,
    /// Minimum table height in points, matching the node height.
    table_height: u32,
    /// BOTTOM when the node has tags, so the bars sit on the border.
    valign: String,
}

#[derive(Template)]
#[template(path = "hashtag.html")]
struct HashTagViewModel {
    label: String,
    bgcolor: Color,
}

#[derive(Template)]
#[template(path = "graph.txt")]
struct GraphViewModel {
    rank_dir: String,
    edge_color: Color,
    inner_content: String,
    width: f32,
    rank_separation: f32,
    node_separation: f32,
    node_height: f32,
}

mod dot {
    use super::*;

    pub fn installed_graphviz_version() -> Option<String> {
        static INSTANCE: OnceCell<Option<String>> = OnceCell::new();
        INSTANCE
            .get_or_init(installed_graphviz_version_inner)
            .clone()
    }

    fn installed_graphviz_version_inner() -> Option<String> {
        // dot - graphviz version 2.49.1 (20210923.0004)
        let stderr = match cmd!(dot("-V")).output().ok() {
            Some(output) => output.stderr,
            None => return None,
        };
        let stderr = String::from_utf8_lossy(&stderr).to_string();
        let rx = Regex::new(r"^dot - graphviz version (?P<ver>[0-9\.]+)").expect("not a valid rx");
        let caps = rx.captures(&stderr).map(|c| {
            c.name("ver")
                .expect("should have named group")
                .as_str()
                .into()
        });
        caps
    }

    pub struct DotCompiler {}

    impl DotCompiler {
        pub fn compile_dot_str<S: AsRef<str>>(input: S) -> Result<String> {
            Self::compile_format(input, "svg")
        }

        /// Run `dot -T{format}` on a DOT document and return stdout as UTF-8.
        pub fn compile_format<S: AsRef<str>>(input: S, format: &str) -> Result<String> {
            if installed_graphviz_version().is_none() {
                return Err(anyhow::Error::msg("graphviz not installed"));
            }

            let mut child = Command::new("dot")
                .arg(format!("-T{}", format))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;

            let child_stdin = child.stdin.as_mut().unwrap();
            child_stdin.write_all(input.as_ref().as_bytes())?;

            let output = child.wait_with_output()?;

            let Output {
                status,
                stderr,
                stdout,
            } = output;

            if status.success() {
                let stdout = std::str::from_utf8(&stdout)
                    .context("converting graphviz output to utf8")?
                    .to_string();
                Ok(stdout)
            } else {
                let stderr = String::from_utf8_lossy(&stderr).to_string();
                Err(anyhow!(stderr))
            }
        }

        /// Lay out a DOT document with Graphviz and parse `-Tplain` positions.
        pub fn layout_plain<S: AsRef<str>>(input: S) -> Result<super::PlainLayout> {
            let plain = Self::compile_format(input, "plain")?;
            super::parse_plain(&plain)
        }
    }
}

/// Node position from Graphviz `-Tplain` (inches; centre of the node).
#[derive(Debug, Clone)]
pub struct PlainNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Graph bounding box from Graphviz `-Tplain` (inches).
#[derive(Debug, Clone)]
pub struct PlainLayout {
    pub width: f64,
    pub height: f64,
    pub nodes: Vec<PlainNode>,
}

/// Parse Graphviz plain output (`dot -Tplain`).
pub fn parse_plain(plain: &str) -> Result<PlainLayout> {
    let mut width = 0.0;
    let mut height = 0.0;
    let mut nodes = Vec::new();

    for line in plain.lines() {
        let parts = tokenize_plain_line(line);
        if parts.is_empty() {
            continue;
        }
        match parts[0].as_str() {
            "graph" => {
                // graph scale width height
                if parts.len() >= 4 {
                    width = parts[2].parse().unwrap_or(0.0);
                    height = parts[3].parse().unwrap_or(0.0);
                }
            }
            "node" => {
                // node name x y xsize ysize label style color fillcolor
                if parts.len() < 6 {
                    continue;
                }
                let id = parts[1].clone();
                let x: f64 = parts[2].parse().context("plain node x")?;
                let y: f64 = parts[3].parse().context("plain node y")?;
                let w: f64 = parts[4].parse().context("plain node width")?;
                let h: f64 = parts[5].parse().context("plain node height")?;
                nodes.push(PlainNode {
                    id,
                    x,
                    y,
                    width: w,
                    height: h,
                });
            }
            "edge" | "stop" => {}
            _ => {}
        }
    }

    Ok(PlainLayout {
        width,
        height,
        nodes,
    })
}

/// Split a plain-format line, respecting double-quoted fields.
fn tokenize_plain_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
            }
            ' ' | '\t' if !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            '\\' if in_quotes => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::JsonImporter;
    use crate::util::{compile_input_string_content, git_root};

    #[test]
    fn runs_node_template() {
        let lines = [
            "this is the first",
            "line in the thing",
            "and here is a third",
        ];
        let label = NodeHtmlLabelViewModel {
            id: "n99".into(),
            label: lines.join("\n"),
            label_wrapped: to_dot_label_string(&lines.join("\n")),
            hash_tags: vec![
                HashTagViewModel {
                    bgcolor: Color::from_rgb(255, 0, 0),
                    label: "#hash1".into(),
                },
                HashTagViewModel {
                    bgcolor: Color::from_rgb(0, 255, 0),
                    label: "#hash2".into(),
                },
            ],
            bgcolor: Colors::white(),
            table_width: 180,
            table_height: 72,
            valign: "BOTTOM".into(),
        };

        let rendered = label.render().unwrap();
        assert!(rendered.contains(r#"WIDTH="180""#));
        assert!(rendered.contains(r#"CELLPADDING="8""#));
        assert!(rendered.contains(r#"VALIGN="BOTTOM""#));
        assert!(!rendered.contains("COLSPAN"));
    }

    #[test]
    fn tag_bars_reach_the_node_edges() {
        let label = NodeHtmlLabelViewModel {
            id: "n1".into(),
            label: "short".into(),
            label_wrapped: to_dot_label_string("short"),
            hash_tags: vec![
                HashTagViewModel {
                    bgcolor: Color::from_rgb(255, 146, 146),
                    label: "#TAG1".into(),
                },
                HashTagViewModel {
                    bgcolor: Color::from_rgb(104, 199, 255),
                    label: "t=10 minutes".into(),
                },
            ],
            bgcolor: Colors::white(),
            table_width: 180,
            table_height: 72,
            valign: "BOTTOM".into(),
        };

        let dot = format!(
            r#"digraph {{
                node [fontname="helvetica" shape=box style=filled margin=0 width=2.5 height=1];
                {}
            }}"#,
            label.render().unwrap()
        );
        let svg = dot::DotCompiler::compile_dot_str(&dot).expect("graphviz svg");
        let node = svg_node_polygons(&svg, "n1");
        let tags: Vec<_> = node
            .iter()
            .filter(|poly| poly.fill != "#ffffff" && poly.fill != "white")
            .collect();
        assert_eq!(tags.len(), 2, "expected one polygon per tag, svg:\n{svg}");

        let shape = &node[0];
        for tag in &tags {
            assert!(
                (tag.x0 - shape.x0).abs() < 1.0 && (tag.x1 - shape.x1).abs() < 1.0,
                "tag {} does not span the node width: {:?} vs {:?}",
                tag.fill,
                tag,
                shape
            );
        }
        let bottom = tags
            .iter()
            .max_by(|a, b| a.y1.partial_cmp(&b.y1).unwrap())
            .unwrap();
        assert!(
            (bottom.y1 - shape.y1).abs() < 1.0,
            "bottom tag does not meet the node border: {:?} vs {:?}",
            bottom,
            shape
        );

        let text_x = svg_text_x(&svg, "short").expect("label text");
        assert!(
            text_x - shape.x0 >= 6.0,
            "label text should stay inset from the border, x={text_x} node={}",
            shape.x0
        );
    }

    #[derive(Debug)]
    struct SvgPoly {
        fill: String,
        x0: f32,
        x1: f32,
        y1: f32,
    }

    fn svg_node_polygons(svg: &str, id: &str) -> Vec<SvgPoly> {
        let marker = format!("<title>{id}</title>");
        let start = svg.find(&marker).expect("node title");
        let rest = &svg[start..];
        let end = rest.find("</g>").expect("node group");
        let body = &rest[..end];
        let mut polys = Vec::new();
        for chunk in body.split("<polygon").skip(1) {
            let attrs = chunk.split("/>").next().unwrap_or(chunk);
            let fill = attr(attrs, "fill").unwrap_or_default();
            let points = attr(attrs, "points").expect("polygon points");
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for tok in points.split_whitespace() {
                let (x, y) = tok.split_once(',').expect("point");
                xs.push(x.parse::<f32>().unwrap());
                ys.push(y.parse::<f32>().unwrap());
            }
            polys.push(SvgPoly {
                fill,
                x0: xs.iter().copied().fold(f32::MAX, f32::min),
                x1: xs.iter().copied().fold(f32::MIN, f32::max),
                y1: ys.iter().copied().fold(f32::MIN, f32::max),
            });
        }
        polys
    }

    fn svg_text_x(svg: &str, text: &str) -> Option<f32> {
        for chunk in svg.split("<text").skip(1) {
            if chunk.contains(text) {
                let attrs = chunk.split('>').next().unwrap_or(chunk);
                return attr(attrs, "x").and_then(|v| v.parse().ok());
            }
        }
        None
    }

    fn attr(attrs: &str, name: &str) -> Option<String> {
        let key = format!("{name}=\"");
        let start = attrs.find(&key)? + key.len();
        let rest = &attrs[start..];
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }

    #[test]
    fn converts_to_dot_label_string() {
        assert_eq!(r#""abc""#, to_dot_label_string("abc"));
        assert_eq!(r#""a\"bc""#, to_dot_label_string(r#"a"bc"#));
        assert_eq!(r#""a\nbc""#, to_dot_label_string("a\nbc"));
    }

    #[test]
    fn escapes_html_codes_in_label() {
        assert_eq!(r#"abc"#, escape_label("abc"));
        assert_eq!(r#"foo &lt;bar&gt;"#, escape_label(r#"foo <bar>"#));
        assert_eq!(r#"a&amp;b"#, escape_label("a&b"));
    }

    #[test]
    fn prepares_label() {
        let instr =
            "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Cras ut egestas velit.";
        let outstr = r#"Lorem ipsum dolor sit amet,
consectetur adipiscing elit.
Cras ut egestas velit."#;

        assert_eq!(outstr, prepare_label(instr, 30.0f64));
    }

    #[test]
    fn test_graphviz_compiles() {
        let dot_file = dirs::home_dir()
            .unwrap()
            .join("src/github.com/stevecooperorg/microdot/test_data/exports_graph.dot");

        assert!(
            dot_file.exists(),
            "dot file does not exist: '{}'",
            dot_file.to_string_lossy()
        );

        let compile_result = compile(&dot_file);
        assert!(compile_result.is_ok());
    }

    #[test]
    fn test_graphviz_compile_fellowship() {
        compile_input_string_content(git_root().unwrap().join("examples/fellowship.txt"));
    }

    #[test]
    fn test_graphviz_compile_subgraphs() {
        compile_input_string_content(git_root().unwrap().join("examples/subgraphs.txt"));
    }

    #[test]
    fn test_graphviz_compile_variables() {
        compile_input_string_content(git_root().unwrap().join("examples/variables.txt"));
    }

    #[test]
    fn test_graphviz_compile_bit_of_everything() {
        compile_input_string_content(git_root().unwrap().join("examples/bit_of_everything.txt"));
    }

    #[test]
    fn test_graphviz_compile_business() {
        compile_input_string_content(git_root().unwrap().join("examples/business_example_1.txt"));
    }

    #[test]
    fn test_graphviz_compile_readme_example_1() {
        compile_input_string_content(git_root().unwrap().join("examples/readme_example_1.txt"));
    }

    #[test]
    fn test_graphviz_installed() {
        let version = dot::installed_graphviz_version().expect("could not find graphviz version");
        let major_version = *version
            .split('.')
            .collect::<Vec<_>>()
            .first()
            .expect("could not find major version");
        let major_version: u32 = major_version.parse().expect("could not parse as number");

        assert!(
            major_version >= 3,
            "need a recent version of graphviz - have {}",
            major_version
        );
    }

    #[test]
    fn parses_plain_layout() {
        let plain = "\
graph 1 1.5 2.0
node n0 0.5 1.5 0.75 0.5 hello solid black lightgrey
node n1 0.5 0.5 0.75 0.5 world solid black lightgrey
stop
";
        let layout = parse_plain(plain).expect("plain");
        assert!((layout.width - 1.5).abs() < 1e-9);
        assert!((layout.height - 2.0).abs() < 1e-9);
        assert_eq!(layout.nodes.len(), 2);
        assert_eq!(layout.nodes[0].id, "n0");
        assert!((layout.nodes[0].x - 0.5).abs() < 1e-9);
    }

    #[test]
    fn test_from_env_var() {
        let json_file = std::env::var("MICRODOT_EXTERNAL_JSON_FILE").unwrap_or_default();

        if json_file.is_empty() {
            return;
        }

        let json_file = Path::new(&json_file);
        if !json_file.exists() {
            panic!("json file does not exist: {}", json_file.to_string_lossy());
        }

        let graph = JsonImporter::load(json_file).expect("could not load json file");

        // export the graph to a dot string
        let mut dot_exporter = GraphVizExporter::new(DisplayMode::Interactive);
        let dot = dot_exporter.export_dot(&graph);

        let _ = dot::DotCompiler::compile_dot_str(dot).and_then(|string| {
            let out_file = json_file.with_extension("svg");
            write_if_different(out_file, string)?;
            Ok(())
        });
    }
}
