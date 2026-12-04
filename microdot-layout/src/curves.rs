//! Fit cubic segments to a routed polyline in top-to-bottom layout coordinates.
use crate::{Point, Rect};

/// A cubic Bézier in traversal order. Its end tangent orients the arrowhead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier {
    pub start: Point,
    pub control1: Point,
    pub control2: Point,
    pub end: Point,
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
    }
}

impl CubicBezier {
    pub(crate) fn map(self, f: impl Fn(Point) -> Point) -> Self {
        Self {
            start: f(self.start),
            control1: f(self.control1),
            control2: f(self.control2),
            end: f(self.end),
        }
    }

    fn line(start: Point, end: Point) -> Self {
        Self {
            start,
            control1: lerp(start, end, 1. / 3.),
            control2: lerp(start, end, 2. / 3.),
            end,
        }
    }

    // A Bézier lies inside the convex hull of its controls. If its box
    // overlaps an obstacle, subdivide to get tighter boxes. Uncertain fits
    // fall back to the original clear segment.
    fn avoids(self, r: Rect, depth: usize) -> bool {
        let pts = [self.start, self.control1, self.control2, self.end];
        if pts.iter().all(|p| p.x <= r.x)
            || pts.iter().all(|p| p.x >= r.right())
            || pts.iter().all(|p| p.y <= r.y)
            || pts.iter().all(|p| p.y >= r.bottom())
        {
            return true;
        }
        if depth == 0 {
            return false;
        }
        let a = lerp(self.start, self.control1, 0.5);
        let b = lerp(self.control1, self.control2, 0.5);
        let c = lerp(self.control2, self.end, 0.5);
        let d = lerp(a, b, 0.5);
        let e = lerp(b, c, 0.5);
        let mid = lerp(d, e, 0.5);
        Self {
            start: self.start,
            control1: a,
            control2: d,
            end: mid,
        }
        .avoids(r, depth - 1)
            && Self {
                start: mid,
                control1: e,
                control2: c,
                end: self.end,
            }
            .avoids(r, depth - 1)
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

pub(crate) fn fit(points: &[Point], obstacles: &[Rect]) -> Vec<CubicBezier> {
    let mut curves = Vec::new();
    let mut start = points[0];
    let end = *points.last().unwrap();
    let clear = |curve: CubicBezier| obstacles.iter().all(|&r| curve.avoids(r, 8));
    for triple in points.windows(3) {
        let (a, b, c) = (triple[0], triple[1], triple[2]);
        let incoming = distance(a, b);
        let outgoing = distance(b, c);
        let mut trim = 32_f64.min(incoming * 0.5).min(outgoing * 0.5);
        let mut corner = None;
        while trim >= 0.25 {
            let entry = lerp(b, a, trim / incoming);
            let exit = lerp(b, c, trim / outgoing);
            // Degree-elevated quadratic through the two tangent points.
            let curve = CubicBezier {
                start: entry,
                control1: lerp(entry, b, 2. / 3.),
                control2: lerp(exit, b, 2. / 3.),
                end: exit,
            };
            if clear(curve) {
                corner = Some(curve);
                break;
            }
            trim *= 0.5;
        }
        let entry = corner.map_or(b, |curve| curve.start);
        if start != entry {
            curves.push(CubicBezier::line(start, entry));
        }
        start = entry;
        if let Some(curve) = corner {
            curves.push(curve);
            start = curve.end;
        }
    }
    if start != end {
        curves.push(CubicBezier::line(start, end));
    }
    curves
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_connection_stays_straight() {
        let start = Point { x: 0., y: 0. };
        let end = Point { x: 100., y: 100. };
        assert_eq!(fit(&[start, end], &[]), [CubicBezier::line(start, end)]);
    }
}
