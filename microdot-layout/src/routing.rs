//! Route edges along shortest paths through visible obstacle corners.
use crate::{Point, Rect};

fn point(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// Intersect the open slabs of a rectangle with the segment's parameter interval.
/// A segment on a boundary is allowed, including at its attachment point.
fn blocked(a: Point, b: Point, r: Rect) -> bool {
    let mut low: f64 = 0.0;
    let mut high: f64 = 1.0;
    for (start, end, min, max) in [(a.x, b.x, r.x, r.right()), (a.y, b.y, r.y, r.bottom())] {
        if start == end {
            if start <= min || start >= max {
                return false;
            }
        } else {
            let t1 = (min - start) / (end - start);
            let t2 = (max - start) / (end - start);
            low = low.max(t1.min(t2));
            high = high.min(t1.max(t2));
        }
    }
    low < high
}

fn clear(a: Point, b: Point, obstacles: &[Rect]) -> bool {
    !obstacles.iter().any(|&r| blocked(a, b, r))
}

// A shortest path around axis-aligned rectangles bends only at their corners.
// Dijkstra on the visibility graph minimises Euclidean length, not bend count.
fn connect(points: &mut Vec<Point>, end: Point, obstacles: &[Rect]) {
    let start = *points.last().unwrap();
    if start == end {
        return;
    }
    if clear(start, end, obstacles) {
        points.push(end);
        return;
    }
    let mut vertices = vec![start, end];
    for r in obstacles {
        vertices.extend([
            point(r.x, r.y),
            point(r.right(), r.y),
            point(r.x, r.bottom()),
            point(r.right(), r.bottom()),
        ]);
    }
    let n = vertices.len();
    let mut distances = vec![f64::INFINITY; n];
    let mut previous = vec![usize::MAX; n];
    let mut visited = vec![false; n];
    distances[0] = 0.;
    for _ in 0..n {
        let Some(current) = (0..n)
            .filter(|&i| !visited[i] && distances[i].is_finite())
            .min_by(|&a, &b| distances[a].total_cmp(&distances[b]))
        else {
            break;
        };
        if current == 1 {
            break;
        }
        visited[current] = true;
        for next in 1..n {
            if visited[next] || !clear(vertices[current], vertices[next], obstacles) {
                continue;
            }
            let a = vertices[current];
            let b = vertices[next];
            let candidate = distances[current] + (a.x - b.x).hypot(a.y - b.y);
            if candidate < distances[next] {
                distances[next] = candidate;
                previous[next] = current;
            }
        }
    }
    assert!(distances[1].is_finite(), "no route between edge endpoints");
    let mut route = Vec::new();
    let mut current = 1;
    while current != 0 {
        route.push(vertices[current]);
        current = previous[current];
    }
    points.extend(route.into_iter().rev());
}

fn loop_points(r: Rect, label: Option<Rect>) -> Vec<Point> {
    let center = r.center();
    if let Some(label) = label {
        // Travel out above the intervening boxes, around the far side of the
        // label and back below them. Distinct loop labels remain traceable.
        let top = r.y.min(label.y) - 8.0;
        let bottom = r.bottom().max(label.bottom()) + 8.0;
        let far = label.right() + 4.0;
        return vec![
            point(center.x, r.y),
            point(center.x, top),
            point(far, top),
            point(far, label.center().y),
            point(far, bottom),
            point(center.x, bottom),
            point(center.x, r.bottom()),
        ];
    }
    let top = r.y + r.height * 0.25;
    let bottom = r.y + r.height * 0.75;
    let side = r.right() + 8.0;
    vec![
        point(r.right(), top),
        point(side, top),
        point(side, bottom),
        point(r.right(), bottom),
    ]
}

pub(crate) fn route(
    path: &[usize],
    rects: &[Rect],
    label: Option<Rect>,
    obstacles: &[Rect],
) -> Vec<Point> {
    let source = rects[path[0]];
    let target = rects[*path.last().unwrap()];
    let anchors = if path.first() == path.last() {
        loop_points(source, label)
    } else {
        let down = source.center().y < target.center().y;
        let mut anchors = vec![point(
            source.center().x,
            if down { source.bottom() } else { source.y },
        )];
        anchors.push(point(
            target.center().x,
            if down { target.y } else { target.bottom() },
        ));
        anchors
    };
    let mut points = vec![anchors[0]];
    for b in anchors.into_iter().skip(1) {
        connect(&mut points, b, obstacles);
    }
    let mut simplified: Vec<Point> = Vec::new();
    for p in points {
        if simplified.last() == Some(&p) {
            continue;
        }
        while simplified.len() >= 2 {
            let n = simplified.len();
            let (a, b) = (simplified[n - 2], simplified[n - 1]);
            let between = |a: f64, b: f64, c: f64| b >= a.min(c) && b <= a.max(c);
            if (a.x == b.x && b.x == p.x && between(a.y, b.y, p.y))
                || (a.y == b.y && b.y == p.y && between(a.x, b.x, p.x))
            {
                simplified.pop();
            } else {
                break;
            }
        }
        simplified.push(p);
    }
    simplified
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortest_detour_uses_visible_corners() {
        let wall = Rect { x: 4., y: -2., width: 2., height: 4. };
        let mut result = vec![point(0., 0.)];
        connect(&mut result, point(10., 0.), &[wall]);
        let length: f64 = result.windows(2)
            .map(|pair| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y))
            .sum();
        assert!((length - (2. * 20_f64.sqrt() + 2.)).abs() < 1e-9);
    }

    #[test]
    fn detours_around_blocked_straight_line_and_both_elbows() {
        // All three fast paths cross the wall, so routing must leave the
        // endpoint bounding box. Its sides still form a connected grid.
        let wall = Rect {
            x: 4.0,
            y: -2.0,
            width: 2.0,
            height: 4.0,
        };
        let mut result = vec![point(0.0, 0.0)];
        connect(&mut result, point(10.0, 0.0), &[wall]);
        assert_eq!(result.last(), Some(&point(10.0, 0.0)));
        assert!(result.iter().any(|p| p.y.abs() >= 2.0));
        assert!(result.windows(2).all(|s| clear(s[0], s[1], &[wall])));
    }
}
