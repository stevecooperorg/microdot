use crate::{Direction, Layout};
use petgraph::graph::IndexType;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    pub(crate) fn oriented(self, direction: Direction) -> Self {
        match direction {
            Direction::TopToBottom => self,
            Direction::LeftToRight => Self::new(self.height, self.width),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn right(self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(self) -> f64 {
        self.y + self.height
    }
    pub fn center(self) -> Point {
        Point {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }
}

impl<Ix: IndexType> Layout<Ix> {
    /// Normalize once, after loop detours and cluster decorations are known.
    pub(crate) fn finish(&mut self, direction: Direction) {
        if self.nodes.is_empty() {
            return;
        }
        let mut min = Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut max = Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        let mut include = |p: Point| {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        };
        for r in self
            .nodes
            .values()
            .chain(self.edges.values().filter_map(|e| e.label.as_ref()))
            .chain(self.clusters.iter().map(|c| &c.bounds))
        {
            include(Point { x: r.x, y: r.y });
            include(Point {
                x: r.right(),
                y: r.bottom(),
            });
        }
        for edge in self.edges.values() {
            for &p in &edge.points {
                include(p);
            }
        }
        let point = |p: Point| {
            let (x, y) = (p.x - min.x, p.y - min.y);
            match direction {
                Direction::TopToBottom => Point { x, y },
                Direction::LeftToRight => Point { x: y, y: x },
            }
        };
        let rect = |r: &mut Rect| {
            let p = point(Point { x: r.x, y: r.y });
            let size = Size::new(r.width, r.height).oriented(direction);
            *r = Rect {
                x: p.x,
                y: p.y,
                width: size.width,
                height: size.height,
            };
        };
        for r in self.nodes.values_mut() {
            rect(r);
        }
        for edge in self.edges.values_mut() {
            for p in &mut edge.points {
                *p = point(*p);
            }
            // All controls lie within the original route bounds.
            for curve in &mut edge.curves {
                *curve = curve.map(point);
            }
            if let Some(r) = &mut edge.label {
                rect(r);
            }
        }
        for cluster in &mut self.clusters {
            rect(&mut cluster.bounds);
            if let Some(r) = &mut cluster.title {
                rect(r);
            }
        }
        let end = point(max);
        self.bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: end.x,
            height: end.y,
        };
    }
}
