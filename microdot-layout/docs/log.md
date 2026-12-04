---
title: "microdot-layout: kickoff log"
author: Steve Cooper
---

# 2026-12-03

**User.** Requested a Rust crate implementing a small subset of Graphviz layout using petgraph. The intended consumer needs rectangle and arrow positions and can render its own SVG. The user identified the local Graphviz checkout as a reference and asked for explicit decisions about which features earn a place.

**Agent.** Proposed caller-supplied dimensions, rectangle and edge-path results keyed by graph indices, and arrowhead placement by the renderer. The local [dot pipeline](../../out/graphviz/lib/dotgen/dotinit.c) separates rank assignment, crossing reduction, coordinate assignment, and edge routing. Proposed evaluating each independently and asked to use the name and directory `microdot-layout`.

**User.** Confirmed the proposed name and directory.

**Agent.** Opened the [memorandum](memorandum-of-understanding.md). For cycles involving distinct nodes, a DAG-only engine could return an error. An engine that accepts cycles could group strongly connected nodes for ranking or temporarily reverse selected edges for ranking. Microdot already groups strongly connected nodes in [ordered_nodes](../../microdot-core/src/graph.rs). Graphviz breaks cycles in its working graph before [rank assignment](../../out/graphviz/lib/dotgen/rank.c). Recommended accepting cycles to preserve the ability to draw each original relationship. The input contract and choice of algorithm remain open.

**User.** Observed that Graphviz appears to break cycles internally and draw the affected edges backwards.

**Agent.** Verified that dot reverses DFS back edges in its [working graph](../../out/graphviz/lib/dotgen/acyclic.c) and [normalizes spline direction](../../out/graphviz/lib/dotgen/dotsplines.c) from original tail to head. Proposed making cycle support an observable requirement while leaving the internal ranking algorithm open.

**User.** Confirmed that cycles involving distinct nodes are valid v1 input and that every returned edge path runs from its original source to its original target. The cycle-breaking algorithm remains open.

**Agent.** Checked how [dot routes self-loops](../../out/graphviz/lib/dotgen/dotsplines.c). A visible self-loop needs a path outside its own rectangle. Proposed returning a layout error identifying the self-loop in v1. This scope decision is open.

# 2026-12-04

**User.** Rejected the proposed cut because self-loops are potentially useful.

**Agent.** Recorded self-loop support, leaving the shape and attachment points open. Raised the ownership of node sizing. Microdot already [wraps label text and prepares node dimensions](../../microdot/src/graphviz.rs). Recommended that callers supply each rectangle’s final width and height so layout can work from geometry alone. Node sizing remains open.

**User.** Described a separate component composing each rectangle’s contents and determining its width and height. Asked whether graph layout then deals only with the boundaries.

**Agent.** Confirmed that dimensions are fixed inputs to graph layout. The caller can measure contents or supply sizes directly. Proposed letting the engine choose edge attachment points on rectangle boundaries. Caller-specified ports remain an open decision.

**User.** Agreed that simple, engine-selected connection points suffice.

**Agent.** Recorded node-to-node connections with automatic boundary attachment. Proposed representing each edge route as an ordered sequence of points joined by straight segments. The route representation remains open.

**User.** Confirmed polylines for all v1 edges.

**Agent.** Recorded the polyline contract and proposed requiring routes to avoid the interiors of unrelated rectangles, so an edge remains visible when another node lies between its endpoints. This guarantee remains open.

**User.** Confirmed that every edge must avoid the interiors of unrelated node rectangles.

**Agent.** Recorded the guarantee for every polyline segment. Checked Microdot’s [direction model](../../microdot-core/src/direction.rs), which defines four directions and defaults to top-to-bottom. Proposed top-to-bottom alone for v1. Direction support remains open.

**User.** Asked whether swapping node dimensions allows a top-to-bottom engine to produce left-to-right layouts.

**Agent.** Worked through a non-square rectangle in screen coordinates. Swapping the input dimensions before placement and transposing all output geometry restores the measured dimensions and maps downward flow to rightward flow. The same transform preserves boundary attachments and obstacle avoidance. Recommended exposing top-to-bottom and left-to-right through one engine. Direction support remains open.

**User.** Chose one layout algorithm with pre- and post-transforms for top-to-bottom and left-to-right flow.

**Agent.** Recorded the two orientations and their shared algorithm. Proposed returning geometry separately from the graph, using the input graph’s node and edge indices for lookup. Microdot already [maps petgraph node indices to application IDs](../../microdot-core/src/pet.rs). The result interface remains open.

**User.** Confirmed that layout borrows the graph and returns geometry keyed by its existing node and edge indices.

**Agent.** Recorded the lookup interface. Graphviz has [routing logic for spacing multiple edges](../../out/graphviz/lib/dotgen/dotsplines.c). Proposed allowing parallel edges to share geometry while preserving lookup by each edge’s index. Visual separation remains open.

**User.** Confirmed that parallel edges may share a polyline in v1.

**Agent.** Recorded the shared-route allowance. Graphviz uses [median-based ordering and local swaps](../../out/graphviz/lib/dotgen/mincross.c) during crossing reduction. Proposed retaining a simple ordering pass to reduce crossings within the layered layout. The choice remains open.

**User.** Confirmed crossing reduction and directed the project to follow Graphviz’s layout.

**Agent.** Recorded dot’s layered pipeline and checked the alternating rank sweeps, median ordering, and local swaps in [mincross_step](../../out/graphviz/lib/dotgen/mincross.c). Raised the separate choice between earliest-feasible ranks and dot’s [network-simplex ranking](../../out/graphviz/lib/dotgen/rank.c), which can move a source nearer its targets. Recommended keeping the latter for the supported graph subset.

**User.** Confirmed network-simplex rank assignment for v1.

**Agent.** Recorded the ranking objective. Graphviz [initialises ordinary edge weights and minimum rank spans](../../out/graphviz/lib/dotgen/dotinit.c) to one. Proposed fixing those values for each non-loop input edge during ranking and leaving application edge data opaque. Per-edge configuration remains open.

**User.** Confirmed fixed unit ranking weight and minimum span for every non-loop input edge.

**Agent.** Recorded the ranking rule. Graphviz has [optional component packing](../../out/graphviz/lib/dotgen/dotinit.c). Proposed laying out each weakly connected component independently, treating an isolated node as a component, and placing their full drawing bounds side by side before the orientation transform. Component placement remains open.

**User.** Asked how Graphviz places disconnected components.

**Agent.** Traced the default dot path. It ranks and orders components, [merges their rank lists](../../out/graphviz/lib/dotgen/mincross.c), and assigns coordinates across the drawing. With packing enabled, dot can instead lay out each component in full and then translate the finished drawings. Tested the installed dot with two chains and an isolated node. Their first nodes shared one row. Recommended using shared ranks in v1 and leaving component packing out of scope. The decision remains open.

**User.** Chose dot’s default for disconnected graphs.

**Agent.** Recorded shared ranks and whole-graph placement, including isolated nodes. Proposed keeping the input flat and omitting caller-defined clusters and same-rank groups. Graphviz’s [recursive cluster ordering](../../out/graphviz/lib/dotgen/mincross.c) illustrates the extra layout work that grouping can require. This scope decision remains open.

**User.** Requested subgraph support.

**Agent.** Checked the [existing subgraph example](../../examples/subgraphs.txt) and [Microdot exporter](../../microdot/src/graphviz.rs). The example moves from development to testing and back, and the exporter emits each tagged group as a labelled Graphviz cluster. Proposed one level of disjoint clusters, with a returned enclosing rectangle per cluster and ordinary node-to-node edges across cluster boundaries. The exact subgraph contract remains open.

**User.** Confirmed that one level is sufficient.

**Agent.** Recorded disjoint clusters and their enclosing rectangles. Microdot emits a label for each cluster, and [dot accounts for cluster label dimensions during placement](../../out/graphviz/lib/dotgen/position.c). Proposed accepting an optional measured title size and reserving space at the top of the cluster in either orientation. Title handling remains open.

**User.** Confirmed support for optional premeasured cluster titles.

**Agent.** Recorded top placement in both orientations and widening for long titles. Microdot’s [interactive exporter](../../microdot/src/graphviz.rs) labels edges with their IDs, while presentation mode omits them. Graphviz [reserves extra ranks for edge labels](../../out/graphviz/lib/dotgen/rank.c). Asked whether v1 needs reserved label space to keep interactive edge IDs legible.

**User.** Confirmed that edge labels should be measured and included.

**Agent.** Recorded measured label sizes as optional edge inputs and placed label rectangles as outputs. Proposed one ordinary label per edge, matching Microdot’s interactive exporter. Graphviz also handles [source-end and target-end labels](../../out/graphviz/lib/dotgen/dotsplines.c) separately. Their inclusion remains open.

**User.** Confirmed a single optional label per edge.

**Agent.** Recorded the label limit. Checked [dot’s coordinate assignment](../../out/graphviz/lib/dotgen/position.c), which builds an auxiliary constraint graph and runs network simplex after rank ordering. Proposed reusing the ranking solver for this stage so placement can favour alignment while respecting rectangle widths and separation. The choice remains open.

**User.** Confirmed reuse of network simplex for coordinate assignment.

**Agent.** Recorded the second solver pass and returned to the open choice of cycle-breaking algorithm. Proposed following [dot’s depth-first search](../../out/graphviz/lib/dotgen/acyclic.c), reversing back edges in the working graph and preserving the caller’s original edge directions in the returned routes.

**User.** Confirmed the depth-first back-edge rule for cycle breaking.

**Agent.** Recorded the rule for non-loop edges. Raised the dependency boundary: implementing the retained algorithms in Rust lets downstream users build and run the crate without Graphviz. Proposed keeping the checkout as a development reference.

**User.** Confirmed that the crate should build and run independently of Graphviz.

**Agent.** Recorded the Rust implementation and the checkout’s development-only role. This resolves the last open question in the memorandum.
