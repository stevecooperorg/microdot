//! Integer network simplex for rank and coordinate assignment.
//!
//! Each arc requires `x[to] - x[from] >= min` and adds
//! `weight * (x[to] - x[from])` to the objective. The two layout stages
//! construct different constraint graphs but minimise this same linear cost.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Constraint {
    pub from: usize,
    pub to: usize,
    pub min: i64,
    pub weight: i64,
}

/// Solve an acyclic system of constraints with nonnegative weights.
/// Absolute positions are arbitrary up to translation of each component.
/// The caller chooses units such that the resulting positions fit in an i64.
pub(crate) fn solve(n: usize, edges: &[Constraint]) -> Vec<i64> {
    solve_inner(n, edges, false)
}

/// Balance zero-cost cuts after minimisation for horizontal positioning.
pub(crate) fn solve_balanced(n: usize, edges: &[Constraint]) -> Vec<i64> {
    solve_inner(n, edges, true)
}

fn solve_inner(n: usize, edges: &[Constraint], balance_positions: bool) -> Vec<i64> {
    // A zero-cost arc from a common root to every vertex fixes the lower bound
    // at zero. Any feasible drawing can meet that bound by translation. This
    // also gives isolated vertices and disconnected components a single basis.
    let root = n;
    let mut arcs = edges.to_vec();
    arcs.extend((0..n).map(|to| Constraint {
        from: root,
        to,
        min: 0,
        weight: 0,
    }));

    let (mut position, mut basic) = initial_tree(n, edges);
    let mut balance = vec![0_i128; n + 1];
    for arc in edges {
        balance[arc.from] -= i128::from(arc.weight);
        balance[arc.to] += i128::from(arc.weight);
    }

    loop {
        let tree = Tree::from_basis(&arcs, &basic, root);
        let Some((child, leaving, direction)) = tree.improving_cut(&arcs, &balance) else {
            break;
        };
        let subtree = tree.subtree(child);
        // Move this subtree until the first constraint becomes tight. Bland's
        // rule (smallest arc index for each pivot tie) avoids cycling when
        // several arcs are tight and the permitted step is zero.
        let (step, entering) = arcs
            .iter()
            .enumerate()
            .filter(|(_, arc)| {
                let from_inside = subtree.contains(&tree.preorder[arc.from]);
                let to_inside = subtree.contains(&tree.preorder[arc.to]);
                if direction > 0 {
                    from_inside && !to_inside
                } else {
                    to_inside && !from_inside
                }
            })
            .map(|(id, arc)| {
                let slack = position[arc.to] - position[arc.from] - i128::from(arc.min);
                (slack, id)
            })
            .min()
            .expect("a cost-improving cut has a positive-weight arc limiting its movement");
        for &vertex in &tree.order[subtree] {
            position[vertex] += direction * step;
        }
        basic[leaving] = false;
        basic[entering] = true;
    }

    if balance_positions {
        let tree = Tree::from_basis(&arcs, &basic, root);
        let mut slopes = balance.clone();
        for &child in tree.order[1..].iter().rev() {
            slopes[tree.parent[child]] += slopes[child];
        }
        for &child in &tree.order[1..] {
            if slopes[child] != 0 {
                continue;
            }
            let subtree = tree.subtree(child);
            let edge = &arcs[tree.parent_arc[child]];
            let direction = if edge.to == child { 1 } else { -1 };
            let slack = arcs
                .iter()
                .filter(|arc| {
                    let from_inside = subtree.contains(&tree.preorder[arc.from]);
                    let to_inside = subtree.contains(&tree.preorder[arc.to]);
                    if direction > 0 {
                        from_inside && !to_inside
                    } else {
                        to_inside && !from_inside
                    }
                })
                .map(|arc| position[arc.to] - position[arc.from] - i128::from(arc.min))
                .min();
            if let Some(step) = slack {
                for &vertex in &tree.order[subtree] {
                    position[vertex] += direction * (step / 2);
                }
            }
        }
    }

    position[..n]
        .iter()
        .map(|&x| i64::try_from(x).expect("layout coordinate exceeds i64"))
        .collect()
}

/// Longest paths from the artificial root give a feasible initial potential.
/// One tight predecessor for every vertex gives a spanning tree immediately.
fn initial_tree(n: usize, edges: &[Constraint]) -> (Vec<i128>, Vec<bool>) {
    let mut outgoing = vec![Vec::new(); n];
    let mut indegree = vec![0; n];
    for (id, arc) in edges.iter().enumerate() {
        outgoing[arc.from].push(id);
        indegree[arc.to] += 1;
    }
    let mut ready: VecDeque<_> = (0..n).filter(|&v| indegree[v] == 0).collect();
    let mut position = vec![0; n + 1];
    let mut predecessor: Vec<_> = (edges.len()..edges.len() + n).collect();
    let mut visited = 0;
    while let Some(vertex) = ready.pop_front() {
        visited += 1;
        for &id in &outgoing[vertex] {
            let arc = edges[id];
            let candidate = position[vertex] + i128::from(arc.min);
            if candidate > position[arc.to]
                || (candidate == position[arc.to] && id < predecessor[arc.to])
            {
                position[arc.to] = candidate;
                predecessor[arc.to] = id;
            }
            indegree[arc.to] -= 1;
            if indegree[arc.to] == 0 {
                ready.push_back(arc.to);
            }
        }
    }
    assert_eq!(visited, n, "cyclic layout constraints");
    let mut basic = vec![false; edges.len() + n];
    for id in predecessor {
        basic[id] = true;
    }
    (position, basic)
}

struct Tree {
    order: Vec<usize>,
    preorder: Vec<usize>,
    size: Vec<usize>,
    parent: Vec<usize>,
    parent_arc: Vec<usize>,
}

impl Tree {
    fn from_basis(arcs: &[Constraint], basic: &[bool], root: usize) -> Self {
        let n = root + 1;
        let mut neighbours = vec![Vec::new(); n];
        for (id, arc) in arcs.iter().enumerate().filter(|(id, _)| basic[*id]) {
            neighbours[arc.from].push((arc.to, id));
            neighbours[arc.to].push((arc.from, id));
        }

        let mut tree = Self {
            order: Vec::with_capacity(n),
            preorder: vec![0; n],
            size: vec![1; n],
            parent: vec![root; n],
            parent_arc: vec![usize::MAX; n],
        };
        let mut stack = vec![root];
        while let Some(vertex) = stack.pop() {
            tree.preorder[vertex] = tree.order.len();
            tree.order.push(vertex);
            for &(next, id) in &neighbours[vertex] {
                if next != tree.parent[vertex] {
                    tree.parent[next] = vertex;
                    tree.parent_arc[next] = id;
                    stack.push(next);
                }
            }
        }
        for &vertex in tree.order[1..].iter().rev() {
            tree.size[tree.parent[vertex]] += tree.size[vertex];
        }
        tree
    }

    fn subtree(&self, vertex: usize) -> std::ops::Range<usize> {
        self.preorder[vertex]..self.preorder[vertex] + self.size[vertex]
    }

    fn improving_cut(&self, arcs: &[Constraint], balance: &[i128]) -> Option<(usize, usize, i128)> {
        // Summing vertex balances cancels the objective coefficients of arcs
        // internal to a subtree. What remains is its cost per unit movement.
        let mut slope = balance.to_vec();
        let mut improving = None;
        for &child in self.order[1..].iter().rev() {
            let id = self.parent_arc[child];
            let direction = if arcs[id].to == child { 1 } else { -1 };
            if slope[child] * direction < 0 {
                let candidate = (id, child, direction);
                improving = Some(improving.map_or(candidate, |best| candidate.min(best)));
            }
            slope[self.parent[child]] += slope[child];
        }
        improving.map(|(id, child, direction)| (child, id, direction))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(from: usize, to: usize, min: i64, weight: i64) -> Constraint {
        Constraint {
            from,
            to,
            min,
            weight,
        }
    }

    fn cost(positions: &[i64], arcs: &[Constraint]) -> Option<i64> {
        arcs.iter().try_fold(0, |sum, arc| {
            let length = positions[arc.to] - positions[arc.from];
            (length >= arc.min).then_some(sum + length * arc.weight)
        })
    }

    #[test]
    fn moves_short_branch_down_to_its_target_and_handles_isolates() {
        let edges = [
            arc(0, 1, 1, 1),
            arc(1, 2, 1, 1),
            arc(2, 3, 1, 1),
            arc(4, 3, 1, 1),
        ];
        assert_eq!(solve(6, &edges), [0, 1, 2, 3, 2, 0]);
        assert!(solve(0, &[]).is_empty());
    }

    #[test]
    fn agrees_with_exhaustive_search_on_small_coordinate_systems() {
        // Unit-magnitude constraints over four vertices have an optimal tight
        // tree of width at most three. Enumerate every drawing in that box.
        let mut seed = 41_u32;
        let mut sample = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed >> 16
        };
        for _ in 0..500 {
            let mut edges = Vec::new();
            for from in 0..4 {
                for to in from + 1..4 {
                    for _ in 0..sample() % 3 {
                        edges.push(arc(
                            from,
                            to,
                            i64::from(sample() % 3) - 1,
                            i64::from(sample() % 4),
                        ));
                    }
                }
            }
            let best = (0..256_u32)
                .filter_map(|bits| {
                    let positions: [i64; 4] =
                        std::array::from_fn(|i| i64::from((bits >> (2 * i)) & 3));
                    cost(&positions, &edges)
                })
                .min();
            let balanced = solve_balanced(4, &edges);
            assert_eq!(
                cost(&balanced, &edges),
                best,
                "balanced {balanced:?}, {edges:?}"
            );
            let positions = solve(4, &edges);
            assert_eq!(cost(&positions, &edges), best, "{positions:?}, {edges:?}");
        }
    }
}
