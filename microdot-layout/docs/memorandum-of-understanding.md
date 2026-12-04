---
title: "microdot-layout: memorandum of understanding"
author: Steve Cooper
---

# Purpose

`microdot-layout` computes geometry for an in-memory graph. Its result lets a separate renderer draw nodes as rectangles and place arrows between them.

# Intended design

The Rust crate uses petgraph as its graph representation. Layout starts with the graph in memory and ends with geometry. File I/O, DOT serialization and parsing, and SVG generation are outside the layout crate.

The crate implements the retained layout algorithms in Rust. Consumers can build and run it without the Graphviz executable, headers, native libraries, or source checkout. The Graphviz checkout serves as a development reference and may be used for optional comparisons.

Layout borrows the input graph and returns geometry separately. Callers look up each node’s rectangle by its original `NodeIndex` and each edge’s polyline by its original `EdgeIndex`. Node and edge weights retain the caller’s own types.

The caller supplies each node’s outer width and height. A separate component can determine those dimensions by composing and measuring the contents. The layout engine treats the supplied dimensions as fixed, places the rectangles, and routes edges to their boundaries.

An edge connects its source node to its target node. The engine chooses both attachment points on the rectangle boundaries, including for self-loops. Caller-specified ports are outside the v1 interface.

Edges with the same source and target may follow the same polyline. Each remains individually addressable by its original edge index.

Each edge has at most one label, placed alongside its route. Source-end and target-end labels are outside v1. The caller supplies the label’s measured width and height. Layout reserves space for it and returns its placed rectangle alongside the polyline under the original edge index. The rectangle retains the supplied dimensions in both flow directions. The renderer draws the label. This applies to self-loops and parallel edges as well.

Each edge exposes its routed polyline and a connected sequence of cubic Bézier segments. Both run from the source attachment point to the target attachment point. Curves stay clear of node interiors, measured edge labels, and cluster titles. Tight passages can retain straight segments or sharp bends. The final tangent gives the renderer the arrowhead direction.

Version 1 accepts directed cycles, including self-loops. Before ranking, the engine traverses the non-loop edges of its working graph depth first. An edge to a node on the active search path is a back edge. The engine reverses it in the working graph for layout. Every returned route follows the original edge direction, including edges that point back toward an earlier rank. A self-loop leaves its node’s rectangle and returns to its boundary.

Version 1 supports top-to-bottom and left-to-right flow through one top-to-bottom layout algorithm. For left-to-right flow, the engine swaps each node’s width and height before placement and routing. It then swaps the x and y coordinates of every rectangle corner and every polyline point, preserving the order of points along each edge. The returned rectangles have the caller’s original dimensions in either orientation.

The engine follows Graphviz dot’s layered layout. It assigns nodes to ranks, orders nodes within each rank to reduce edge crossings, assigns rectangle coordinates, and routes edges. Rank assignment uses network simplex to minimise the total weighted span of edges across ranks, subject to their minimum rank separations. Crossing reduction uses sweeps through the ranks guided by median neighbour positions, with local swaps to refine the order.

Each non-loop input edge contributes a ranking weight of one and a minimum span of one rank in its working direction. Longer spans are allowed. These values are fixed internally. Self-loops contribute no rank constraint.

After crossing reduction fixes the order within each rank, coordinate assignment reuses network simplex on an auxiliary constraint graph. In top-to-bottom layout this pass chooses horizontal positions. It favours alignment of connected nodes while preserving the chosen order and the separation required by their rectangle widths.

Disconnected graphs follow dot’s default. The engine ranks and orders each weakly connected component, treating an isolated node as a component of one. It merges the component rank lists before placing rectangles and routing edges in one shared coordinate system. Separate component packing is outside v1.

Caller-defined subgraphs form one level of disjoint clusters. Each node belongs to at most one cluster. Layout returns an enclosing rectangle for each cluster. Edges between clusters connect their original nodes and can cross cluster boundaries.

The caller may supply a measured width and height for a cluster title. Layout reserves that space at the top of the cluster in the final drawing for either flow direction and widens the enclosing rectangle when needed. The renderer draws the title.

# Choices taken without a survey

Petgraph is a project requirement. The choice follows the requested representation and its existing use in Microdot. Alternative graph libraries have not been evaluated. The geometry boundary follows the user's rendering use case without a comparative survey of renderer architectures.
