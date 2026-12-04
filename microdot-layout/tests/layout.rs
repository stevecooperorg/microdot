//! Geometry checks through the same interface a renderer uses.
use microdot_layout::{layout, Cluster, Direction, Layout, LayoutOptions, Point, Rect, Size};
use petgraph::graph::{DiGraph, NodeIndex};

const EPS: f64 = 1e-8;

fn has_point(r: Rect, p: Point) -> bool {
    p.x >= r.x - EPS
        && p.x <= r.x + r.width + EPS
        && p.y >= r.y - EPS
        && p.y <= r.y + r.height + EPS
}

fn encloses(outer: Rect, inner: Rect) -> bool {
    has_point(
        outer,
        Point {
            x: inner.x,
            y: inner.y,
        },
    ) && has_point(
        outer,
        Point {
            x: inner.x + inner.width,
            y: inner.y + inner.height,
        },
    )
}

fn boundary(r: Rect, p: Point) -> bool {
    has_point(r, p)
        && [
            p.x - r.x,
            p.x - r.x - r.width,
            p.y - r.y,
            p.y - r.y - r.height,
        ]
        .iter()
        .any(|d| d.abs() <= EPS)
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width - EPS
        && b.x < a.x + a.width - EPS
        && a.y < b.y + b.height - EPS
        && b.y < a.y + a.height - EPS
}

// Intersect the segment parameter interval with both open coordinate slabs.
// Handles diagonal routes as well as orthogonal ones. A segment along the
// perimeter stays clear of the interior.
fn crosses_interior(a: Point, b: Point, r: Rect) -> bool {
    let mut enter = 0.0_f64;
    let mut leave = 1.0_f64;
    for (start, delta, low, high) in [
        (a.x, b.x - a.x, r.x, r.x + r.width),
        (a.y, b.y - a.y, r.y, r.y + r.height),
    ] {
        let low = low + EPS;
        let high = high - EPS;
        if delta == 0.0 {
            if start <= low || start >= high {
                return false;
            }
        } else {
            let t1 = (low - start) / delta;
            let t2 = (high - start) / delta;
            enter = enter.max(t1.min(t2));
            leave = leave.min(t1.max(t2));
        }
    }
    enter < leave
}

fn validate(graph: &DiGraph<Size, usize>, options: &LayoutOptions, drawing: &Layout) {
    assert_eq!(drawing.nodes.len(), graph.node_count());
    assert_eq!(drawing.edges.len(), graph.edge_count());
    assert_eq!(drawing.clusters.len(), options.clusters.len());
    let mut occupied = Vec::new();
    for id in graph.node_indices() {
        let node = drawing.nodes[&id];
        assert_eq!(
            (node.width, node.height),
            (graph[id].width, graph[id].height)
        );
        occupied.push(node);
    }
    for (input, cluster) in options.clusters.iter().zip(&drawing.clusters) {
        assert!(encloses(drawing.bounds, cluster.bounds));
        for &id in &input.nodes {
            assert!(encloses(cluster.bounds, drawing.nodes[&id]));
        }
        for id in graph.node_indices().filter(|id| !input.nodes.contains(id)) {
            assert!(!overlaps(cluster.bounds, drawing.nodes[&id]));
        }
        assert_eq!(cluster.title.is_some(), input.title.is_some());
        if let (Some(rect), Some(size)) = (cluster.title, input.title) {
            assert_eq!((rect.width, rect.height), (size.width, size.height));
            assert!(encloses(cluster.bounds, rect));
            for &id in &input.nodes {
                assert!(rect.y + rect.height <= drawing.nodes[&id].y + EPS);
            }
            occupied.push(rect);
        }
    }

    for id in graph.edge_indices() {
        let (u, v) = graph.edge_endpoints(id).unwrap();
        let edge = &drawing.edges[&id];
        assert_eq!(edge.label.is_some(), options.edge_labels.contains_key(&id));
        if let Some(label) = edge.label {
            let size = options.edge_labels[&id];
            assert_eq!((label.width, label.height), (size.width, size.height));
            occupied.push(label);
        }
        let points = &edge.points;
        assert!(points.len() >= 2);
        assert!(
            boundary(drawing.nodes[&u], points[0]),
            "tail of {id:?}: {points:?}"
        );
        assert!(
            boundary(drawing.nodes[&v], *points.last().unwrap()),
            "head of {id:?}: {points:?}"
        );
        let last = points[points.len() - 1];
        let penultimate = points[points.len() - 2];
        assert!(last.x != penultimate.x || last.y != penultimate.y);
        if u == v {
            assert!(
                points.iter().any(|&p| !has_point(drawing.nodes[&u], p)),
                "self-loop never leaves its rectangle"
            );
        }
        for &p in points {
            assert!(has_point(drawing.bounds, p));
        }
    }
    // A renderer may draw edges after boxes. No segment may pass through
    // any node, the measured label of any edge, or a cluster title.
    for (id, edge) in &drawing.edges {
        let mut previous = edge.points[0];
        for curve in &edge.curves {
            assert_eq!(curve.start, previous);
            for p in [curve.start, curve.control1, curve.control2, curve.end] {
                assert!(has_point(drawing.bounds, p));
            }
            for step in 1..=32 {
                let t = f64::from(step) / 32.;
                let u = 1. - t;
                let coordinate = |a, b, c, d| {
                    u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d
                };
                let p = Point {
                    x: coordinate(
                        curve.start.x,
                        curve.control1.x,
                        curve.control2.x,
                        curve.end.x,
                    ),
                    y: coordinate(
                        curve.start.y,
                        curve.control1.y,
                        curve.control2.y,
                        curve.end.y,
                    ),
                };
                for r in &occupied {
                    assert!(
                        !(p.x > r.x + EPS
                            && p.x < r.right() - EPS
                            && p.y > r.y + EPS
                            && p.y < r.bottom() - EPS),
                        "curve on edge {id:?} enters {r:?}"
                    );
                }
            }
            previous = curve.end;
        }
        assert_eq!(Some(&previous), edge.points.last());
        for &rect in &occupied {
            for segment in edge.points.windows(2) {
                assert!(
                    !crosses_interior(segment[0], segment[1], rect),
                    "edge {id:?} crosses occupied rectangle {rect:?}: {segment:?}"
                );
            }
        }
    }
    for (i, &rect) in occupied.iter().enumerate() {
        assert!(encloses(drawing.bounds, rect));
        for &other in &occupied[..i] {
            assert!(!overlaps(rect, other), "overlap: {rect:?} / {other:?}");
        }
    }
}

fn nodes(graph: &mut DiGraph<Size, usize>, count: usize) -> Vec<NodeIndex> {
    (0..count)
        .map(|i| {
            graph.add_node(Size::new(
                23.5 + (i * 17 % 91) as f64,
                10.75 + (i * 13 % 37) as f64,
            ))
        })
        .collect()
}

#[test]
fn clusters_cycles_loops_parallel_edges_and_isolates_in_both_directions() {
    let mut graph = DiGraph::new();
    let n = nodes(&mut graph, 10);
    let mut options = LayoutOptions {
        clusters: vec![
            Cluster {
                nodes: vec![n[0], n[1], n[5]],
                title: Some(Size::new(175.5, 14.25)),
            },
            Cluster {
                nodes: vec![n[2], n[3], n[4]],
                title: Some(Size::new(71.0, 19.0)),
            },
        ],
        ..LayoutOptions::default()
    };
    for (i, &(u, v)) in [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 4),
        (4, 5),
        (5, 1), // cross-cluster cycle
        (3, 3),
        (3, 3),
        (1, 2), // labelled self-loops and a parallel edge
        (0, 5),
        (6, 7),
        (0, 8), // long edge, separate component, ungrouped node
    ]
    .iter()
    .enumerate()
    {
        let id = graph.add_edge(n[u], n[v], i);
        if i % 2 == 0 || i == 7 {
            options
                .edge_labels
                .insert(id, Size::new(43.25 + i as f64, 11.5));
        }
    }
    for direction in [Direction::TopToBottom, Direction::LeftToRight] {
        options.direction = direction;
        let drawing = layout(&graph, &options, |id| graph[id]).unwrap();
        validate(&graph, &options, &drawing);
    }
}

#[test]
fn varied_topologies_respect_geometry() {
    // Fixed integer recurrence makes failures reproducible. Includes loops,
    // opposite-direction edges, and duplicates without filtering them out.
    let mut state = 42_u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 12) as usize
    };
    for sample in 0..96 {
        let mut graph = DiGraph::new();
        let n = nodes(&mut graph, 4 + next() % 8);
        let mut options = LayoutOptions {
            direction: if sample % 2 == 0 {
                Direction::TopToBottom
            } else {
                Direction::LeftToRight
            },
            ..LayoutOptions::default()
        };
        let group: Vec<_> = n.iter().copied().step_by(3).collect();
        options.clusters.push(Cluster {
            nodes: group,
            title: (sample % 3 == 0).then(|| Size::new(120.0, 16.0)),
        });
        for i in 0..2 * n.len() {
            let id = graph.add_edge(n[next() % n.len()], n[next() % n.len()], i);
            if next() % 3 == 0 {
                options
                    .edge_labels
                    .insert(id, Size::new(10.5 + (next() % 61) as f64, 14.0));
            }
        }
        let drawing = layout(&graph, &options, |id| graph[id]).unwrap();
        validate(&graph, &options, &drawing);
    }
}

#[test]
fn transpose_preserves_asymmetric_measurements_and_route_order() {
    let mut graph = DiGraph::new();
    let n = nodes(&mut graph, 5);
    for (u, v) in [(0, 1), (1, 2), (0, 3), (3, 2), (2, 0), (3, 3), (0, 4)] {
        graph.add_edge(n[u], n[v], 0);
    }
    let options = LayoutOptions::default();
    let vertical = layout(&graph, &options, |id| {
        Size::new(graph[id].height, graph[id].width)
    })
    .unwrap();
    let horizontal = layout(
        &graph,
        &LayoutOptions {
            direction: Direction::LeftToRight,
            ..options
        },
        |id| graph[id],
    )
    .unwrap();
    for id in graph.node_indices() {
        let a = vertical.nodes[&id];
        let b = horizontal.nodes[&id];
        assert_eq!((a.x, a.y, a.width, a.height), (b.y, b.x, b.height, b.width));
    }
    for id in graph.edge_indices() {
        let a = &vertical.edges[&id].points;
        let b = &horizontal.edges[&id].points;
        assert_eq!(a.len(), b.len());
        for (p, q) in a.iter().zip(b) {
            assert_eq!((p.x, p.y), (q.y, q.x));
        }
    }
}

#[test]
fn empty_and_removed_elements_use_current_graph_indices() {
    let mut graph: DiGraph<(), ()> = DiGraph::new();
    let options = LayoutOptions::default();
    assert_eq!(
        layout(&graph, &options, |_| unreachable!()).unwrap().bounds,
        Rect::default()
    );
    let a = graph.add_node(());
    let b = graph.add_node(());
    let c = graph.add_node(());
    graph.add_edge(a, b, ());
    graph.add_edge(c, a, ());
    graph.remove_node(b);
    let result = layout(&graph, &options, |_| Size::new(10., 10.)).unwrap();
    assert_eq!(result.nodes.len(), 2);
    let edge = graph.edge_indices().next().unwrap();
    let (u, v) = graph.edge_endpoints(edge).unwrap();
    assert!(boundary(result.nodes[&u], result.edges[&edge].points[0]));
    assert!(boundary(
        result.nodes[&v],
        *result.edges[&edge].points.last().unwrap()
    ));
}

#[test]
fn invalid_measurements_and_membership_report_the_offending_index() {
    use microdot_layout::LayoutError;
    use petgraph::graph::EdgeIndex;
    let mut graph: DiGraph<(), ()> = DiGraph::new();
    let n = graph.add_node(());
    let e = graph.add_edge(n, n, ());
    let mut opt = LayoutOptions::default();
    let size = |_| Size::new(10., 20.);
    let run = |opt: &LayoutOptions| layout(&graph, opt, size).unwrap_err();
    assert_eq!(
        layout(&graph, &opt, |_| Size::new(f64::NAN, 2.)).unwrap_err(),
        LayoutError::InvalidNodeSize(0)
    );
    opt.edge_labels.insert(e, Size::new(0., 1.));
    assert_eq!(run(&opt), LayoutError::InvalidEdgeLabel(0));
    opt.edge_labels.clear();
    opt.edge_labels.insert(EdgeIndex::new(1), size(n));
    assert_eq!(run(&opt), LayoutError::UnknownEdge(1));
    opt.edge_labels.clear();
    opt.clusters.push(Cluster {
        nodes: vec![],
        title: None,
    });
    assert_eq!(run(&opt), LayoutError::EmptyCluster(0));
    opt.clusters[0].nodes.push(NodeIndex::new(1));
    assert_eq!(run(&opt), LayoutError::UnknownNode(1));
    opt.clusters[0].nodes = vec![n];
    opt.clusters[0].title = Some(Size::new(1., f64::INFINITY));
    assert_eq!(run(&opt), LayoutError::InvalidClusterTitle(0));
    opt.clusters[0].title = None;
    opt.clusters.push(Cluster {
        nodes: vec![n],
        title: None,
    });
    assert_eq!(run(&opt), LayoutError::RepeatedClusterMember(0));
}

#[test]
fn cluster_decoration_separates_external_ranks_only() {
    let mut graph = DiGraph::<(), ()>::new();
    let nodes: Vec<_> = (0..4).map(|_| graph.add_node(())).collect();
    for pair in nodes.windows(2) {
        graph.add_edge(pair[0], pair[1], ());
    }
    for direction in [Direction::TopToBottom, Direction::LeftToRight] {
        let interval = |rect: Rect| match direction {
            Direction::TopToBottom => (rect.y, rect.bottom()),
            Direction::LeftToRight => (rect.x, rect.right()),
        };
        let mut options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let size = |_| Size::new(32., 24.);
        let plain = layout(&graph, &options, size).unwrap();
        let gap = interval(plain.nodes[&nodes[1]]).0 - interval(plain.nodes[&nodes[0]]).1;
        for title in [None, Some(Size::new(240., 100.))] {
            options.clusters = vec![Cluster {
                nodes: nodes[1..3].to_vec(),
                title,
            }];
            let drawing = layout(&graph, &options, size).unwrap();
            let (start, end) = interval(drawing.clusters[0].bounds);
            let node = |i: usize| interval(drawing.nodes[&nodes[i]]);
            assert_eq!(start - node(0).1, gap);
            assert_eq!(node(3).0 - end, gap);
            assert_eq!(node(2).0 - node(1).1, gap);
        }
    }
}

#[test]
fn clusters_on_distinct_ranks_can_share_a_column() {
    let mut graph = DiGraph::<(), ()>::new();
    let source = graph.add_node(());
    let branch_a = graph.add_node(());
    let branch_b = graph.add_node(());
    let sink = graph.add_node(());
    for (a, b) in [
        (source, branch_a),
        (source, branch_b),
        (branch_a, sink),
        (branch_b, sink),
    ] {
        graph.add_edge(a, b, ());
    }
    for direction in [Direction::TopToBottom, Direction::LeftToRight] {
        let options = LayoutOptions {
            direction,
            clusters: [source, branch_a, branch_b, sink]
                .iter()
                .map(|&node| Cluster {
                    nodes: vec![node],
                    title: Some(Size::new(20., 10.)),
                })
                .collect(),
            ..Default::default()
        };
        let drawing = layout(&graph, &options, |_| Size::new(50., 30.)).unwrap();
        let cross = |r: Rect| {
            if direction == Direction::TopToBottom {
                (r.x, r.right())
            } else {
                (r.y, r.bottom())
            }
        };
        let overlap = |a: Rect, b: Rect| {
            let (a0, a1) = cross(a);
            let (b0, b1) = cross(b);
            a0 < b1 && b0 < a1
        };
        let clusters = &drawing.clusters;
        assert!(!overlap(clusters[1].bounds, clusters[2].bounds));
        assert!(
            overlap(clusters[0].bounds, clusters[1].bounds)
                || overlap(clusters[0].bounds, clusters[2].bounds)
        );
        assert!(
            overlap(clusters[3].bounds, clusters[1].bounds)
                || overlap(clusters[3].bounds, clusters[2].bounds)
        );
    }
}

#[test]
fn balances_symmetric_branch_and_merge() {
    let mut graph = DiGraph::<(), ()>::new();
    let n: Vec<_> = (0..4).map(|_| graph.add_node(())).collect();
    for (a, b) in [(0, 1), (0, 2), (1, 3), (2, 3)] {
        graph.add_edge(n[a], n[b], ());
    }
    for direction in [Direction::TopToBottom, Direction::LeftToRight] {
        let options = LayoutOptions {
            direction,
            ..Default::default()
        };
        let drawing = layout(&graph, &options, |_| Size::new(40., 40.)).unwrap();
        let cross = |id| {
            let p = drawing.nodes[&id].center();
            if direction == Direction::TopToBottom {
                p.x
            } else {
                p.y
            }
        };
        let midpoint = (cross(n[1]) + cross(n[2])) / 2.;
        assert!((cross(n[0]) - midpoint).abs() <= 1.);
        assert!((cross(n[3]) - midpoint).abs() <= 1.);
    }
}
