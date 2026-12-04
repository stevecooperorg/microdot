//! Regenerate with `cargo test -p microdot --test application_graph_previews`.
#[path = "../../microdot-nodes/tests/preview/fonts.rs"]
mod fonts;
use libmicrodot::svg::render_drawing;

use libmicrodot::graph_layout::layout_graph;
use microdot_core::{graph::Graph, Direction, Label};
use microdot_layout::{Point, Rect};
use microdot_nodes::{DisplayMode, Families, Template};
use std::{fs, path::Path};

fn on_boundary(p: Point, r: Rect) -> bool {
    ((p.x == r.x || p.x == r.right()) && (r.y..=r.bottom()).contains(&p.y))
        || ((p.y == r.y || p.y == r.bottom()) && (r.x..=r.right()).contains(&p.x))
}

#[test]
fn preview_application_graph() {
    let mut source = Graph::new();
    let (plan, _) = source.insert_node(Label::new("Plan survey"));
    let (water, _) = source.insert_node(Label::new(
        "Collect northern ridge water samples $sites=3 #Water #SG_Fieldwork",
    ));
    let (soil, _) = source.insert_node(Label::new("Record soil conditions #Soil #SG_Fieldwork"));
    let (report, _) = source.insert_node(Label::new("Publish findings"));
    for (a, b) in [
        (&plan, &water),
        (&plan, &soil),
        (&water, &report),
        (&soil, &report),
        (&report, &report),
    ] {
        source.link_edge(a, b);
    }
    let fonts = fonts::preview_fonts();
    let families = Families {
        text: "Body",
        display: "Headline",
    };
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/graph-previews");
    fs::create_dir_all(&out).unwrap();
    for dir in [Direction::TB, Direction::LR, Direction::BT, Direction::RL] {
        source.set_direction(dir);
        let drawing = layout_graph(
            &source,
            Template::Business,
            DisplayMode::Interactive,
            families,
            &fonts,
        )
        .unwrap();
        let graph = &drawing.graph;
        let geo = &drawing.geometry;
        assert_eq!(geo.nodes.len(), 4);
        assert_eq!(geo.edges.len(), 5);
        assert_eq!(geo.clusters.len(), 1);
        assert_eq!(drawing.clusters[0].0.to_string(), "Fieldwork");
        let bounds = geo.clusters[0].bounds;
        assert!(geo.clusters[0].title.is_some());
        for (&i, &rect) in &geo.nodes {
            assert_eq!(rect.width, f64::from(graph[i].scene.size.width));
            assert_eq!(rect.height, f64::from(graph[i].scene.size.height));
            // Measure the inter-rank gap at the Fieldwork border on both
            // sides, including when the application reverses the flow.
            if graph[i].id == plan || graph[i].id == report {
                let (before, after) = if graph[i].id == plan {
                    (rect, bounds)
                } else {
                    (bounds, rect)
                };
                let gap = match dir {
                    Direction::TB => after.y - before.bottom(),
                    Direction::BT => before.y - after.bottom(),
                    Direction::LR => after.x - before.right(),
                    Direction::RL => before.x - after.right(),
                };
                assert!(gap >= 32. - 1e-8, "Fieldwork gap in {dir:?}: {gap}");
            }
            let inside = rect.x >= bounds.x
                && rect.y >= bounds.y
                && rect.right() <= bounds.right()
                && rect.bottom() <= bounds.bottom();
            assert_eq!(inside, [&water, &soil].contains(&&graph[i].id));
        }
        for ((id, from, to), (&i, route)) in source.edge_snapshots().into_iter().zip(&geo.edges) {
            let (a, b) = graph.edge_endpoints(i).unwrap();
            assert_eq!((&graph[i], &graph[a].id, &graph[b].id), (&id, &from, &to));
            let (a, b) = (geo.nodes[&a], geo.nodes[&b]);
            assert_eq!(route.curves.first().unwrap().start, route.points[0]);
            assert_eq!(
                route.curves.last().unwrap().end,
                *route.points.last().unwrap()
            );
            assert!(on_boundary(route.points[0], a));
            assert!(on_boundary(*route.points.last().unwrap(), b));
            if from != to {
                assert!(match dir {
                    Direction::TB => a.bottom() < b.y,
                    Direction::BT => b.bottom() < a.y,
                    Direction::LR => a.right() < b.x,
                    Direction::RL => b.right() < a.x,
                });
            }
        }
        let document = render_drawing(&drawing, &fonts);
        resvg::usvg::Tree::from_str(&document, &Default::default()).unwrap();
        fs::write(
            out.join(format!("survey-{}.svg", dir.to_string().to_lowercase())),
            document,
        )
        .unwrap();
    }
}
