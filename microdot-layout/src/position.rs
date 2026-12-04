//! Horizontal node centres and cluster boundaries are variables of the
//! auxiliary simplex problem. Cluster intervals divide each rank into bands.

use crate::layers::Layers;
use crate::simplex::{solve_balanced, Constraint};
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
    first_rank: usize,
    last_rank: usize,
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
        let first_rank = layers
            .rows
            .iter()
            .position(|row| row.iter().any(|&n| groups[n] == Some(group)))
            .unwrap();
        let last_rank = layers
            .rows
            .iter()
            .rposition(|row| row.iter().any(|&n| groups[n] == Some(group)))
            .unwrap();
        for previous in &bands {
            if previous.first_rank <= last_rank && first_rank <= previous.last_rank {
                horizontal.separate(previous.right, left, NODE_GAP, 0);
            }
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
            first_rank,
            last_rank,
        });
    }
    (bands, band_of)
}

fn constrain_rank(
    horizontal: &mut Horizontal,
    row: &[usize],
    rank: usize,
    sizes: &[Size],
    groups: &[Option<usize>],
    bands: &[Borders],
    band_of: &[Option<usize>],
) {
    // Odd slots hold clusters and even slots the gaps between them. Keep
    // free nodes in the gap after their nearest preceding cluster.
    let active: Vec<usize> = bands
        .iter()
        .enumerate()
        .filter_map(|(i, b)| (b.first_rank <= rank && rank <= b.last_rank).then_some(i))
        .collect();
    let mut free_slot = 0;
    let mut ordered = Vec::with_capacity(row.len());
    for &node in row {
        let slot = match groups[node].and_then(|group| band_of[group]) {
            Some(band) => {
                let slot = 2 * active.iter().position(|&i| i == band).unwrap() + 1;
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
            let b = bands[active[band]];
            horizontal.separate(b.left, first, b.left_inset + sizes[first].width / 2.0, 0);
            horizontal.separate(last, b.right, sizes[last].width / 2.0 + PADDING, 0);
        } else {
            if band > 0 {
                horizontal.separate(
                    bands[active[band - 1]].right,
                    first,
                    NODE_GAP + sizes[first].width / 2.0,
                    0,
                );
            }
            if let Some(b) = active.get(band).map(|&i| &bands[i]) {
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
    for (rank, row) in layers.rows.iter().enumerate() {
        constrain_rank(&mut horizontal, row, rank, sizes, groups, &bands, &band_of);
    }
    for path in &layers.paths {
        for pair in path.windows(2) {
            horizontal.align(pair[0], pair[1]);
        }
    }
    let x = solve_balanced(horizontal.variables, &horizontal.constraints);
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
    let spans = place_ranks(&layers.rows, &mut rects, groups, titles, direction);

    let mut cluster_rects = vec![None; titles.len()];
    let mut title_rects = vec![None; titles.len()];
    for (group, band) in band_of.into_iter().enumerate() {
        let Some(band) = band else { continue };
        let b = bands[band];
        let span = &spans[group];
        let (lo, hi) = (span.top, span.bottom);
        let (leading, trailing) = cluster_insets(hi - lo, titles[group], direction);
        let cluster = Rect {
            x: x[b.left] as f64,
            y: lo - leading,
            width: (x[b.right] - x[b.left]) as f64,
            height: hi - lo + leading + trailing,
        };
        if let Some(size) = titles[group] {
            let (x, y) = match direction {
                Direction::TopToBottom => (
                    cluster.x + (cluster.width - size.width) / 2.,
                    cluster.y + PADDING,
                ),
                Direction::LeftToRight => (
                    cluster.x + PADDING,
                    cluster.y + (cluster.height - size.height) / 2.,
                ),
            };
            title_rects[group] = Some(Rect {
                x,
                y,
                width: size.width,
                height: size.height,
            });
        }
        cluster_rects[group] = Some(cluster);
    }
    Placement {
        rects,
        clusters: cluster_rects,
        titles: title_rects,
    }
}

struct ClusterSpan {
    first: usize,
    last: usize,
    top: f64,
    bottom: f64,
}

// Measure undecorated rows first. Only the part of a cluster extending past
// its first or last row consumes extra space between ranks. Side-by-side
// clusters share that space, so take the maximum overhang on each side.
fn place_ranks(
    rows: &[Vec<usize>],
    rects: &mut [Rect],
    groups: &[Option<usize>],
    titles: &[Option<Size>],
    direction: Direction,
) -> Vec<ClusterSpan> {
    let mut spans: Vec<_> = titles
        .iter()
        .map(|_| ClusterSpan {
            first: usize::MAX,
            last: 0,
            top: f64::INFINITY,
            bottom: f64::NEG_INFINITY,
        })
        .collect();
    let mut limits = Vec::with_capacity(rows.len());
    let mut top = 0.;
    for (rank, row) in rows.iter().enumerate() {
        let height = row.iter().map(|&v| rects[v].height).fold(0., f64::max);
        for &v in row {
            let rect = &mut rects[v];
            rect.y = top + (height - rect.height) / 2.;
            if let Some(group) = groups[v] {
                let span = &mut spans[group];
                span.first = span.first.min(rank);
                span.last = rank;
                span.top = span.top.min(rect.y);
                span.bottom = span.bottom.max(rect.bottom());
            }
        }
        limits.push((top, top + height));
        top += height + RANK_GAP;
    }

    let mut before = vec![0_f64; rows.len()];
    let mut after = before.clone();
    for (span, &title) in spans.iter().zip(titles) {
        let (leading, trailing) = cluster_insets(span.bottom - span.top, title, direction);
        before[span.first] = before[span.first].max(limits[span.first].0 - (span.top - leading));
        after[span.last] = after[span.last].max(span.bottom + trailing - limits[span.last].1);
    }
    let mut offset = 0.;
    for (rank, row) in rows.iter().enumerate() {
        offset += before[rank];
        for &v in row {
            rects[v].y += offset;
        }
        before[rank] = offset;
        offset += after[rank];
    }
    for span in &mut spans {
        span.top += before[span.first];
        span.bottom += before[span.last];
    }
    spans
}

/// Canonical left becomes the top after the left-to-right transpose.
fn cluster_insets(content_height: f64, title: Option<Size>, direction: Direction) -> (f64, f64) {
    match (title, direction) {
        (Some(size), Direction::TopToBottom) => (2. * PADDING + size.height, PADDING),
        (Some(size), Direction::LeftToRight) => {
            let inset = PADDING + (size.height - content_height).max(0.) / 2.;
            (inset, inset)
        }
        _ => (PADDING, PADDING),
    }
}
