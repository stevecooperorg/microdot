//! Route between successive rank waypoints. Most pairs have direct visibility.
//! For blocked pairs, obstacle sides define a finite rectilinear visibility grid.
use crate::{Point, Rect};
use std::collections::{HashMap, VecDeque};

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

fn axis(start: f64, end: f64, limits: impl Iterator<Item = [f64; 2]>) -> Vec<f64> {
    let mut coordinates = vec![start, end];
    coordinates.extend(limits.flatten());
    coordinates.sort_by(f64::total_cmp);
    coordinates.dedup_by(|a, b| *a == *b);
    coordinates
}

fn detour(start: Point, end: Point, obstacles: &[Rect]) -> Vec<Point> {
    let xs = axis(start.x, end.x, obstacles.iter().map(|r| [r.x, r.right()]));
    let ys = axis(start.y, end.y, obstacles.iter().map(|r| [r.y, r.bottom()]));
    let index = |values: &[f64], v: f64| {
        values
            .binary_search_by(|w| w.partial_cmp(&v).unwrap())
            .unwrap()
    };
    let cell = |p: Point| (index(&xs, p.x), index(&ys, p.y));
    let coord = |(x, y): (usize, usize)| point(xs[x], ys[y]);
    let source = cell(start);
    let target = cell(end);
    let mut parent = HashMap::from([(source, source)]);
    let mut queue = VecDeque::from([source]);
    while let Some((x, y)) = queue.pop_front() {
        if (x, y) == target {
            break;
        }
        for next in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if next.0 >= xs.len() || next.1 >= ys.len() || parent.contains_key(&next) {
                continue;
            }
            if clear(coord((x, y)), coord(next), obstacles) {
                parent.insert(next, (x, y));
                queue.push_back(next);
            }
        }
    }
    // Placement separates the obstacle interiors, so their boundaries always
    // provide a path between any two unoccupied endpoints.
    let mut current = target;
    let mut result = Vec::new();
    while current != source {
        result.push(coord(current));
        current = parent[&current];
    }
    result.reverse();
    result
}

fn connect(points: &mut Vec<Point>, b: Point, obstacles: &[Rect]) {
    let a = *points.last().unwrap();
    if a == b {
        return;
    }
    if clear(a, b, obstacles) {
        points.push(b);
        return;
    }
    let middle = (a.y + b.y) / 2.0;
    for (c, d) in [
        (point(a.x, middle), point(b.x, middle)),
        (point(a.x, b.y), b),
        (point(b.x, a.y), b),
    ] {
        if clear(a, c, obstacles) && clear(c, d, obstacles) && clear(d, b, obstacles) {
            points.extend([c, d, b]);
            return;
        }
    }
    points.extend(detour(a, b, obstacles));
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
        for &v in &path[1..path.len() - 1] {
            let r = rects[v];
            // The labelled virtual vertex occupies a whole rectangle on its
            // rank. Pass just to its left, leaving clearance for its content.
            anchors.push(point(
                if r.width == 0.0 { r.x } else { r.x - 4.0 },
                r.center().y,
            ));
        }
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
