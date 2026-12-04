//! Rank assignment and crossing reduction on a private copy of the topology.

use crate::simplex::{solve, Constraint};
use petgraph::unionfind::UnionFind;

pub(crate) struct Layers {
    /// Original vertices use their input indices. Intermediate vertices follow.
    pub rows: Vec<Vec<usize>>,
    /// Vertices met along each edge, in the original direction.
    pub paths: Vec<Vec<usize>>,
    pub labels: Vec<Option<usize>>,
}

/// A stack frame holds the index of the next outgoing edge to inspect. This
/// reproduces recursive DFS discovery order without growing the call stack.
fn working_edges(n: usize, edges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut working = edges.to_vec();
    let mut outgoing = vec![Vec::new(); n];
    for (i, &(u, v)) in edges.iter().enumerate() {
        if u != v {
            outgoing[u].push(i);
        }
    }

    let mut seen = vec![false; n];
    let mut active = vec![false; n];
    let mut stack = Vec::new();
    for root in 0..n {
        if seen[root] {
            continue;
        }
        stack.push((root, 0));
        seen[root] = true;
        active[root] = true;
        while let Some((u, next)) = stack.last_mut() {
            let Some(&i) = outgoing[*u].get(*next) else {
                active[*u] = false;
                stack.pop();
                continue;
            };
            *next += 1;
            let v = edges[i].1;
            if active[v] {
                working[i] = (v, *u);
            } else if !seen[v] {
                seen[v] = true;
                active[v] = true;
                stack.push((v, 0));
            }
        }
    }
    working
}

pub(crate) fn build(n: usize, edges: &[(usize, usize)], labelled: &[bool]) -> Layers {
    let working = working_edges(n, edges);
    let mut sets = UnionFind::new(n);
    let mut constraints = Vec::new();
    for (from, to) in working {
        if from != to {
            sets.union(from, to);
            constraints.push(Constraint {
                from,
                to,
                min: 1,
                weight: 1,
            });
        }
    }
    let solution = solve(n, &constraints);
    // Align independent components on shared ranks. Preserve their input
    // order when merging their rank lists after crossing reduction.
    let mut minimum = vec![i64::MAX; n];
    let mut first = vec![usize::MAX; n];
    let mut components = Vec::with_capacity(n);
    for (id, &rank) in solution.iter().enumerate() {
        let root = sets.find_mut(id);
        minimum[root] = minimum[root].min(rank);
        first[root] = first[root].min(id);
        components.push(first[root]);
    }
    let ranks: Vec<_> = solution
        .iter()
        .enumerate()
        .map(|(id, &rank)| (rank - minimum[sets.find(id)]) as usize)
        .collect();
    // Index half-ranks so a label can sit strictly between *any* pair of
    // distinct ranks. Allocate half-rank rows only when a label occupies one.
    let mut half_rows = ranks
        .iter()
        .max()
        .map_or_else(Vec::new, |max| vec![0; 2 * max + 1]);
    for (&(u, v), &label) in edges.iter().zip(labelled) {
        if label && u != v {
            half_rows[ranks[u] + ranks[v]] = 1;
        }
    }
    let mut row_count = 0;
    for (half_rank, row) in half_rows.iter_mut().enumerate() {
        if half_rank % 2 == 0 || *row != 0 {
            *row = row_count;
            row_count += 1;
        }
    }

    let mut rows = vec![Vec::new(); row_count];
    for (id, &rank) in ranks.iter().enumerate() {
        rows[half_rows[2 * rank]].push(id);
    }
    let mut paths = Vec::with_capacity(edges.len());
    let mut labels = vec![None; edges.len()];
    let mut incoming = vec![Vec::new(); n];
    let mut outgoing = vec![Vec::new(); n];
    for (i, &(u, v)) in edges.iter().enumerate() {
        if u == v {
            paths.push(vec![u, u]);
            continue;
        }
        let (top, bottom) = if ranks[u] < ranks[v] { (u, v) } else { (v, u) };
        let start = half_rows[2 * ranks[top]];
        let end = half_rows[2 * ranks[bottom]];
        let label_row = labelled[i].then(|| half_rows[ranks[u] + ranks[v]]);
        let mut path = vec![top];
        for (offset, row) in rows[start + 1..end].iter_mut().enumerate() {
            let id = components.len();
            row.push(id);
            components.push(components[u]);
            incoming.push(Vec::new());
            outgoing.push(Vec::new());
            path.push(id);
            if label_row == Some(start + 1 + offset) {
                labels[i] = Some(id);
            }
        }
        path.push(bottom);
        for segment in path.windows(2) {
            outgoing[segment[0]].push(segment[1]);
            incoming[segment[1]].push(segment[0]);
        }
        if u != top {
            path.reverse();
        }
        paths.push(path);
    }
    order(&mut rows, &incoming, &outgoing, &components);
    Layers {
        rows,
        paths,
        labels,
    }
}

/// Count inversions between two consecutive ranks with a Fenwick tree.
/// Insert all edges from a source together to exclude shared endpoints.
fn crossings(rows: &[Vec<usize>], outgoing: &[Vec<usize>], pos: &[usize]) -> u64 {
    let mut total = 0;
    for pair in rows.windows(2) {
        let mut tree = vec![0u64; pair[1].len() + 1];
        let mut seen = 0;
        for &source in &pair[0] {
            for &target in &outgoing[source] {
                let mut prefix = 0;
                let mut i = pos[target] + 1;
                while i > 0 {
                    prefix += tree[i];
                    i &= i - 1;
                }
                total += seen - prefix;
            }
            for &target in &outgoing[source] {
                let mut i = pos[target] + 1;
                while i < tree.len() {
                    tree[i] += 1;
                    i += i & i.wrapping_neg();
                }
                seen += 1;
            }
        }
    }
    total
}

/// Count crossings contributed by neighbours of adjacent vertices a and b
/// with a on the left. Equal target positions meet at a common endpoint.
fn pair_crossings(a: &[usize], b: &[usize]) -> u64 {
    let mut smaller = 0;
    let mut count = 0;
    for &x in a {
        while smaller < b.len() && b[smaller] < x {
            smaller += 1;
        }
        count += smaller as u64;
    }
    count
}

fn neighbour_positions(vertices: &[usize], pos: &[usize]) -> Vec<usize> {
    let mut positions: Vec<_> = vertices.iter().map(|&v| pos[v]).collect();
    positions.sort_unstable();
    positions
}

fn refine(
    row: &mut [usize],
    incoming: &[Vec<usize>],
    outgoing: &[Vec<usize>],
    pos: &mut [usize],
    components: &[usize],
) {
    for i in 1..row.len() {
        let (a, b) = (row[i - 1], row[i]);
        if components[a] != components[b] {
            continue;
        }
        let mut before = 0;
        let mut after = 0;
        for neighbours in [incoming, outgoing] {
            let left = neighbour_positions(&neighbours[a], pos);
            let right = neighbour_positions(&neighbours[b], pos);
            before += pair_crossings(&left, &right);
            after += pair_crossings(&right, &left);
        }
        if after < before {
            row.swap(i - 1, i);
            pos.swap(a, b);
        }
    }
}

fn order(
    rows: &mut Vec<Vec<usize>>,
    incoming: &[Vec<usize>],
    outgoing: &[Vec<usize>],
    components: &[usize],
) {
    let mut pos = vec![0; components.len()];
    for row in rows.iter_mut() {
        row.sort_by_key(|&v| components[v]);
        for (i, &v) in row.iter().enumerate() {
            pos[v] = i;
        }
    }
    let mut best_score = crossings(rows, outgoing, &pos);
    if best_score == 0 {
        return;
    }
    let mut best = rows.clone();
    for sweep in 0..8 {
        let down = sweep % 2 == 0;
        let neighbours = if down { incoming } else { outgoing };
        for step in 1..rows.len() {
            let index = if down { step } else { rows.len() - 1 - step };
            let row = &mut rows[index];
            row.sort_by_cached_key(|&v| {
                let positions = neighbour_positions(&neighbours[v], &pos);
                let n = positions.len();
                let twice_median = if n == 0 {
                    2 * pos[v]
                } else {
                    positions[(n - 1) / 2] + positions[n / 2]
                };
                (components[v], twice_median)
            });
            for (i, &v) in row.iter().enumerate() {
                pos[v] = i;
            }
        }
        for row in rows.iter_mut() {
            refine(row, incoming, outgoing, &mut pos, components);
        }
        let score = crossings(rows, outgoing, &pos);
        if score == 0 {
            return;
        }
        if score < best_score {
            best_score = score;
            best.clone_from(rows);
        }
    }
    *rows = best;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduces_crossings_without_reversing_original_edges() {
        // A shared source joins both arms, so their order is free to change.
        let layout = build(5, &[(0, 1), (0, 2), (1, 4), (2, 3)], &[false; 4]);
        let (middle, bottom) = (&layout.rows[1], &layout.rows[2]);
        assert_eq!(middle[0] == 1, bottom[0] == 4);
        assert_eq!(layout.paths[2], vec![1, 4]);
    }

    #[test]
    fn reversed_edge_retains_its_label_and_loop_uses_no_rank() {
        let edges = [(0, 1), (1, 2), (2, 0), (1, 1)];
        assert_eq!(working_edges(3, &edges), [(0, 1), (1, 2), (0, 2), (1, 1)]);
        let layout = build(3, &edges, &[false, false, true, true]);
        assert_eq!(layout.rows.len(), 3);
        assert_eq!(layout.paths[2], vec![2, layout.labels[2].unwrap(), 0]);
        assert_eq!(layout.labels[3], None);
        assert_eq!(layout.paths[3], vec![1, 1]);
    }

    #[test]
    fn merges_components_and_gives_parallel_labels_their_own_slots() {
        let layout = build(5, &[(0, 1), (2, 3), (0, 1)], &[true, false, true]);
        assert_eq!(layout.rows[0], [0, 2, 4]);
        assert_eq!(layout.rows[2], [1, 3]);
        assert_ne!(layout.labels[0].unwrap(), layout.labels[2].unwrap());
        assert_eq!(layout.paths[1].len(), 3);
    }
}
