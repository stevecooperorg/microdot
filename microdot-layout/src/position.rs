//! Horizontal node centres and cluster boundaries are variables of the
//! auxiliary simplex problem. Cluster intervals divide each rank into bands.

use crate::layers::Layers;
use crate::simplex::{solve, Constraint};
use crate::{Direction, Rect, Size};

const NODE_GAP: f64 = 20.0;
const RANK_GAP: f64 = 32.0;
const PADDING: f64 = 12.0;

pub(crate) struct Placement {
    pub rects: Vec<Rect>,
    pub clusters: Vec<Option<Rect>>,
    pub titles: Vec<Option<Rect>>,
}

#[derive(Clone, Copy)]
struct Borders {
    left: usize,
    right: usize,
    left_inset: f64,
}

struct Horizontal {
    variables: usize,
    constraints: Vec<Constraint>,
}

impl Horizontal {
    fn variable(&mut self) -> usize {
        let id = self.variables;
        self.variables += 1;
        id
    }

    fn separate(&mut self, left: usize, right: usize, min: f64, weight: i64) {
        self.constraints.push(Constraint {
            from: left,
            to: right,
            // Round upwards to preserve fractional rectangle widths.
            min: min.ceil() as i64,
            weight,
        });
    }

    fn align(&mut self, u: usize, v: usize) {
        if u == v {
            return;
        }
        // The optimal anchor lies at min(x_u, x_v), so these constraints
        // contribute |x_u - x_v| to the objective.
        let anchor = self.variable();
        self.separate(anchor, u, 0.0, 1);
        self.separate(anchor, v, 0.0, 1);
    }
}

fn cluster_bands(
    horizontal: &mut Horizontal,
    layers: &Layers,
    groups: &[Option<usize>],
    titles: &[Option<Size>],
    direction: Direction,
) -> (Vec<Borders>, Vec<Option<usize>>) {
    let mut bands: Vec<Borders> = Vec::new();
    let mut band_of = vec![None; titles.len()];
    for &v in layers.rows.iter().flatten() {
        let Some(group) = groups[v] else { continue };
        if band_of[group].is_some() {
            continue;
        }
        let left = horizontal.variable();
        let right = horizontal.variable();
        if let Some(previous) = bands.last() {
            horizontal.separate(previous.right, left, NODE_GAP, 0);
        }
        let mut left_inset = PADDING;
        let mut min_width = 2.0 * PADDING;
        if let Some(size) = titles[group] {
            match direction {
                Direction::TopToBottom => min_width += size.width,
                Direction::LeftToRight => left_inset += size.width + PADDING,
            }
        }
        horizontal.separate(left, right, min_width, 1);
        band_of[group] = Some(bands.len());
        bands.push(Borders {
            left,
            right,
            left_inset,
        });
    }
    (bands, band_of)
}

fn constrain_rank(
    horizontal: &mut Horizontal,
    row: &[usize],
    sizes: &[Size],
    groups: &[Option<usize>],
    bands: &[Borders],
    band_of: &[Option<usize>],
) {
    // Odd slots hold clusters and even slots the gaps between them. Keep
    // free nodes in the gap after their nearest preceding cluster.
    let mut free_slot = 0;
    let mut ordered = Vec::with_capacity(row.len());
    for &node in row {
        let slot = match groups[node].and_then(|group| band_of[group]) {
            Some(band) => {
                let slot = 2 * band + 1;
                free_slot = free_slot.max(slot + 1);
                slot
            }
            None => free_slot,
        };
        ordered.push((slot, node));
    }
    ordered.sort_by_key(|&(slot, _)| slot);
    for run in ordered.chunk_by(|a, b| a.0 == b.0) {
        let (slot, first) = run[0];
        let last = run[run.len() - 1].1;
        for pair in run.windows(2) {
            let (u, v) = (pair[0].1, pair[1].1);
            let gap = sizes[u].width / 2.0 + NODE_GAP + sizes[v].width / 2.0;
            horizontal.separate(u, v, gap, 0);
        }
        let band = slot / 2;
        if slot % 2 == 1 {
            let b = bands[band];
            horizontal.separate(b.left, first, b.left_inset + sizes[first].width / 2.0, 0);
            horizontal.separate(last, b.right, sizes[last].width / 2.0 + PADDING, 0);
        } else {
            if band > 0 {
                horizontal.separate(
                    bands[band - 1].right,
                    first,
                    NODE_GAP + sizes[first].width / 2.0,
                    0,
                );
            }
            if let Some(b) = bands.get(band) {
                horizontal.separate(last, b.left, sizes[last].width / 2.0 + NODE_GAP, 0);
            }
        }
    }
}

pub(crate) fn place(
    layers: &Layers,
    sizes: &[Size],
    groups: &[Option<usize>],
    titles: &[Option<Size>],
    direction: Direction,
) -> Placement {
    let mut horizontal = Horizontal {
        variables: sizes.len(),
        constraints: Vec::new(),
    };
    let (bands, band_of) = cluster_bands(&mut horizontal, layers, groups, titles, direction);
    for row in &layers.rows {
        constrain_rank(&mut horizontal, row, sizes, groups, &bands, &band_of);
    }
    for path in &layers.paths {
        for pair in path.windows(2) {
            horizontal.align(pair[0], pair[1]);
        }
    }
    let x = solve(horizontal.variables, &horizontal.constraints);
    let mut rects: Vec<_> = sizes
        .iter()
        .enumerate()
        .map(|(node, size)| Rect {
            x: x[node] as f64 - size.width / 2.0,
            y: 0.0,
            width: size.width,
            height: size.height,
        })
        .collect();
    let mut vertical_extents = vec![(f64::INFINITY, f64::NEG_INFINITY); bands.len()];
    let mut top = 0.0;
    for row in &layers.rows {
        let height = row.iter().map(|&v| sizes[v].height).fold(0.0, f64::max);
        for &v in row {
            let rect = &mut rects[v];
            rect.y = top + (height - rect.height) / 2.0;
            if let Some(band) = groups[v].and_then(|g| band_of[g]) {
                let (lo, hi) = &mut vertical_extents[band];
                *lo = lo.min(rect.y);
                *hi = hi.max(rect.y + rect.height);
            }
        }
        top += height + RANK_GAP;
    }

    let mut cluster_rects = vec![None; titles.len()];
    let mut title_rects = vec![None; titles.len()];
    for (group, band) in band_of.into_iter().enumerate() {
        let Some(band) = band else { continue };
        let b = bands[band];
        let (lo, hi) = vertical_extents[band];
        let mut cluster = Rect {
            x: x[b.left] as f64,
            y: lo - PADDING,
            width: (x[b.right] - x[b.left]) as f64,
            height: hi - lo + 2.0 * PADDING,
        };
        if let Some(size) = titles[group] {
            title_rects[group] = Some(reserve_title(&mut cluster, size, direction));
        }
        cluster_rects[group] = Some(cluster);
    }
    Placement {
        rects,
        clusters: cluster_rects,
        titles: title_rects,
    }
}

/// Canonical left becomes the top after the left-to-right transpose.
fn reserve_title(cluster: &mut Rect, size: Size, direction: Direction) -> Rect {
    let (x, y) = match direction {
        Direction::TopToBottom => {
            let header = PADDING + size.height;
            cluster.y -= header;
            cluster.height += header;
            (
                cluster.x + (cluster.width - size.width) / 2.0,
                cluster.y + PADDING,
            )
        }
        Direction::LeftToRight => {
            let extra = (size.height + 2.0 * PADDING - cluster.height).max(0.0);
            cluster.y -= extra / 2.0;
            cluster.height += extra;
            (
                cluster.x + PADDING,
                cluster.y + (cluster.height - size.height) / 2.0,
            )
        }
    };
    Rect {
        x,
        y,
        width: size.width,
        height: size.height,
    }
}
