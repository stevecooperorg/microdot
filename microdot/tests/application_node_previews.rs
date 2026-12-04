//! Regenerate with `cargo test -p microdot --test application_node_previews`.
#[path = "../../microdot-nodes/tests/preview/fonts.rs"]
mod fonts;
use microdot_svg as svg;

use libmicrodot::node_composition::compose_nodes;
use microdot_compose::Paint;
use microdot_core::{graph::Graph, hash::HashTag, Label};
use microdot_nodes::{DisplayMode, Families, Template};
use std::{fmt::Write, fs, path::Path};

#[test]
fn preview_application_nodes() {
    let mut graph = Graph::new();
    let (start, _) = graph.insert_node(Label::new("Plan survey"));
    let long_title = "Collect water samples from the northern ridge before the winter freeze";
    let (survey, _) = graph.insert_node(Label::new(format!(
        "{long_title} $lead=Maya $sites=3 #Fieldwork #Water #SG_North"
    )));
    let (finish, _) = graph.insert_node(Label::new("Publish findings"));
    graph.link_edge(&start, &survey);
    graph.link_edge(&survey, &finish);
    graph.select_node(&finish);
    graph.highlight_search_results(Label::new("water samples"));

    let fonts = fonts::preview_fonts();
    let families = Families {
        text: "Body",
        display: "Headline",
    };
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/node-previews/application");
    fs::create_dir_all(&out).unwrap();
    for (design, name) in [
        (Template::Business, "business"),
        (Template::Story, "story"),
        (Template::Compact, "compact"),
    ] {
        let nodes =
            compose_nodes(&graph, design, DisplayMode::Interactive, families, &fonts).unwrap();
        assert_eq!(
            nodes.iter().map(|n| &n.id).collect::<Vec<_>>(),
            [&start, &survey, &finish]
        );
        assert!(nodes[0].subgraph.is_none());
        assert_eq!(nodes[1].subgraph, Some(HashTag::new("North")));
        let mut sheet = String::new();
        let mut x = 12.;
        let mut height = 0_f32;
        for (i, node) in nodes.iter().enumerate() {
            let size = node.scene.size;
            assert!(size.width.is_finite() && size.width > 0.);
            assert!(size.height.is_finite() && size.height > 0.);
            if design == Template::Business {
                let runs = node
                    .scene
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        Paint::Text(run) => Some(run.text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let title = ["Plan survey", long_title, "Publish findings"][i];
                let mut expected = format!("{} {title}", node.id);
                if i == 1 {
                    expected.push_str(" lead Maya sites 3 #Fieldwork #Water");
                }
                assert_eq!(
                    runs.join(" ").split_whitespace().collect::<Vec<_>>(),
                    expected.split_whitespace().collect::<Vec<_>>()
                );
            }
            let body = svg::paint(
                &node.scene,
                &fonts,
                &format!("node-{i}"),
                |_| unreachable!(),
            );
            writeln!(sheet, r#"<g transform="translate({x} 12)">{body}</g>"#).unwrap();
            x += size.width + 12.;
            height = height.max(size.height);
        }
        fs::write(
            out.join(format!("{name}.svg")),
            svg::document(x, height + 24., &sheet),
        )
        .unwrap();
    }
}
