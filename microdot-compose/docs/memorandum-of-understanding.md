---
title: "microdot-compose: memorandum of understanding"
author: Steve Cooper
---

# Purpose

`microdot-compose` is a separate Rust crate for composing the contents of a graph node. Its purpose is to give node designers control over visual hierarchy and the arrangement of content beyond the HTML tables available in Graphviz.

# Intended design

Composition determines the node’s outer dimensions. The graph layout engine uses those dimensions to place the node among its neighbours.

The application orchestrates composition. It selects a template, supplies node data, and passes the composed node’s dimensions to graph layout.

`microdot-nodes` is a separate workspace crate. The `microdot` application calls its Rust-authored business, story and compact templates. These templates own the visual design and use `microdot-compose` to express it through typography, colour, shapes, imagery and spacing.

All three templates accept the same node content through a common interface. The application can switch templates for an existing node by changing the template selection. Each template decides which parts of the content to show and how to arrange them.

Each template also receives a separate view context. The node ID, title, tags and variables belong to the content. Display mode and highlight state belong to the view context. The template uses both inputs to choose the node’s appearance.

`microdot-compose` provides the low-level operations those templates use. It arranges text, images and shapes, applies colours, and measures and wraps text using the chosen fonts. For example, the template chooses a font family and the available width for a title. The engine determines the line breaks and resulting height.

Rust templates describe each node as a tree of nested elements. The engine measures and positions the children and derives the enclosing dimensions. For a title above a row of badges, an extra title line moves the badge row down and increases the enclosing card’s height.

Each template sets a minimum and maximum outer node width, including padding. The engine sizes the node to its content within those limits and wraps content to the available inner width. Equal limits give the template a fixed card width. The measured content determines the card’s height.

A template can anchor an overlay within a measured base element. The base determines the group’s outer size and the overlay is painted above it. As the base resizes, the overlay follows its anchor and surrounding elements use the base’s dimensions.

A template can clip a group’s painted contents to a rounded rectangle. Measurement determines the group’s bounds before clipping. The display list scopes the clip to that group so subsequent siblings draw normally.

The engine resolves the template tree into a renderer-independent Rust value containing the node’s outer size and a display list in paint order. Each drawing operation positions text, an image or a shape relative to the node’s top-left corner. Text includes the composed lines and their baselines. A renderer places the composition at the origin assigned by graph layout and draws the list from first to last. The initial deliverable is the measured composition. SVG rendering is a later consumer.

The application supplies the font collection. A template requests a family, weight and size. The engine resolves the face and shapes the text during composition. Each measured text run carries its original text, resolved font face, baseline, and the glyph IDs and positions used for measurement. A renderer can draw the positioned glyphs with that face and use the original text for search or accessibility.

The application supplies each image as an asset reference and its intrinsic width and height. The engine uses those dimensions when sizing the image and includes the reference and destination rectangle in the measured composition. The renderer uses the reference to draw the image at that placement.

# Choices taken without a survey

The crate boundary follows the project’s modularity goal and the existing layout engine’s measured-node interface. Alternative packaging arrangements have not been surveyed.
