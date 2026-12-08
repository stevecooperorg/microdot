use crate::graph_layout::{layout_graph, GraphDrawing};
use anyhow::Result;
use microdot_compose::{Composition, FontCollection};
use microdot_core::graph::Graph;
use microdot_layout::Rect;
use microdot_nodes::{DisplayMode, Families};
use std::{fmt::Write, sync::LazyLock};

pub(crate) static FONTS: LazyLock<FontCollection> = LazyLock::new(|| {
    let mut fonts = FontCollection::default();
    fonts
        .add(
            "Body",
            400,
            include_bytes!("../assets/fonts/Tuffy.ttf").to_vec(),
            0,
        )
        .expect("bundled Tuffy font is valid");
    fonts
});
pub(crate) const FAMILIES: Families<'static> = Families {
    text: "Body",
    display: "Body",
};

pub fn render_graph(graph: &Graph) -> Result<String> {
    let drawing = layout_graph(
        graph,
        crate::node_composition::template_for_style(graph.style()),
        DisplayMode::Interactive,
        FAMILIES,
        &FONTS,
    )?;
    Ok(render_drawing(&drawing, &FONTS))
}

pub fn render_drawing(drawing: &GraphDrawing, fonts: &FontCollection) -> String {
    let geometry = &drawing.geometry;
    let mut body = String::from(
        r##"<defs><marker id="arrow" viewBox="0 0 8 8" refX="8" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto"><path d="M0 0L8 4L0 8Z" fill="#465858"/></marker></defs><rect width="100%" height="100%" fill="white"/><g transform="translate(12 12)">"##,
    );
    let place = |name: String, scene: &Composition, r: Rect| {
        let card = microdot_svg::paint(scene, fonts, &name, str::to_owned);
        format!(r#"<g transform="translate({} {})">{card}</g>"#, r.x, r.y)
    };
    for (i, cluster) in geometry.clusters.iter().enumerate() {
        let r = cluster.bounds;
        let palette = microdot_colors::colors::color_for_name(&drawing.clusters[i].0.to_string());
        let fill = palette.interpolate(microdot_colors::colors::Colors::white(), 0.86);
        let stroke = palette.interpolate(microdot_colors::colors::Colors::white(), 0.3);
        writeln!(
            body,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="6" fill="{}" stroke="{}"/>"#,
            r.x, r.y, r.width, r.height, fill, stroke
        )
        .unwrap();
        if let (Some(title), Some(rect)) = (&drawing.clusters[i].1, cluster.title) {
            body.push_str(&place(format!("cluster-{i}"), title, rect));
        }
    }
    for (&index, edge) in &geometry.edges {
        let start = edge.points[0];
        let mut path = format!("M{} {}", start.x, start.y);
        for c in &edge.curves {
            write!(
                path,
                " C{} {} {} {} {} {}",
                c.control1.x, c.control1.y, c.control2.x, c.control2.y, c.end.x, c.end.y
            )
            .unwrap();
        }
        writeln!(body, r##"<path d="{path}" fill="none" stroke="#465858" stroke-width="1.5" stroke-linejoin="round" marker-end="url(#arrow)"/>"##).unwrap();
        if let Some(rect) = edge.label {
            body.push_str(&place(
                format!("edge-{}", index.index()),
                &drawing.edge_labels[&index],
                rect,
            ));
        }
    }
    for (&i, &rect) in &geometry.nodes {
        body.push_str(&place(
            format!("node-{}", i.index()),
            &drawing.graph[i].scene,
            rect,
        ));
    }
    body.push_str("</g>");
    microdot_svg::document(
        geometry.bounds.width as f32 + 24.,
        geometry.bounds.height as f32 + 24.,
        &body,
    )
}

use microdot_core::CommandResult;
use std::path::Path;

const GAPPLIN_PATH: &str = "/Applications/Gapplin.app/Contents/MacOS/Gapplin";

pub fn open_in_gapplin(svg_path: &Path) -> CommandResult {
    let viewer = GAPPLIN_PATH;
    let svg_path = &svg_path.to_string_lossy().to_string();
    if Path::new(viewer).exists() {
        let mut cmd = std::process::Command::new(viewer);
        cmd.arg(svg_path);
        match cmd.spawn() {
            Ok(_) => CommandResult::new(format!("Opened {} in {}", svg_path, viewer)),
            Err(e) => {
                CommandResult::new(format!("Could not open {} in {}: {}", svg_path, viewer, e))
            }
        }
    } else {
        CommandResult::new(format!("Could not open {} in {}", svg_path, viewer))
    }
}
