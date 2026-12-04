---
title: "microdot-compose: kickoff log"
author: Steve Cooper
---

# Purpose

This log records the kickoff conversation. The [memorandum of understanding](memorandum-of-understanding.md) contains the current design.

# 2026-12-04

**User.** Proposed node composition as its own crate. Graphviz’s HTML capabilities have limited node design. The user wants more visually appealing designs and more powerful composition.

**Agent.** Proposed measuring a composition once and using its bounds for graph layout and its positioned contents for rendering. A task card with a status stripe, title and wrapping tags illustrated the proposal. Raised the choice of who authors designs and suggested the name and directory `microdot-compose`.

**User.** Confirmed the name and kickoff directory.

**Agent.** Opened the kickoff documents. Today the [node template](../../microdot/templates/node.html) places the ID and label in a table and the [tag template](../../microdot/templates/hashtag.html) gives each tag its own row. The [layout API](../../microdot-layout/src/lib.rs) already accepts measured node sizes. Proposed that Rust callers author v1 designs from reusable elements, and asked whether diagram authors need to define an arrangement without rebuilding the application. The authoring interface remains open.

**User.** Confirmed Rust-authored designs for v1.

**Agent.** Raised ownership of the built-in node designs. Microdot already [interprets tags and variables](../../microdot-core/src/labels.rs) and [chooses their visual treatment](../../microdot/src/graphviz.rs). Proposed keeping those choices in the application and using the composition crate for reusable elements and their arrangement. This distribution of responsibilities remains open.

**User.** Required a split between the low-level composition engine and a Rust library of professionally designed node templates. Described the application requesting a business template with data, proposed the crate name `microdot-nodes` for the business, story and compact designs, and assigned text, image and shape layout to `microdot-compose`.

**Agent.** Recorded orchestration, template design and composition as separate responsibilities. Recommended packaging the template library as `microdot-nodes`, so a template can be exercised with sample data independently of the application and the engine can be used independently of Microdot’s designs. Crate packaging remains open.

**User.** Confirmed the separate `microdot-nodes` workspace crate and the dependency direction from the application through its templates to the composition engine.

**Agent.** Checked the existing [parsed node fields](../../microdot-core/src/labels.rs) and [exporter's node ID and highlight state](../../microdot-core/src/exporter.rs). Proposed that the three built-in templates accept the same node content so a caller can change the design for an existing node. Whether templates need distinct input types remains open.

**User.** Confirmed a common interface for the three templates.

**Agent.** Recorded interchangeable templates over the same content. The [current exporter](../../microdot/src/graphviz.rs) consults display mode for ID visibility and highlight state for node colour. Proposed passing these transient choices as a separate view context alongside the shared content. The input types remain open.

**User.** Confirmed that templates receive view context separately from node content.

**Agent.** Recorded the split. Raised the engine’s output contract: it could produce a measured SVG fragment directly or return a Rust value containing the outer size and positioned drawing elements. Recommended the latter so the renderer can draw the engine’s measured lines at their assigned positions. The output representation remains open.

**User.** Confirmed a renderer-independent measured Rust value. The ability to choose another renderer matters, and the SVG renderer can come later.

**Agent.** Recorded node-local coordinates, measured text lines and baselines, and deferred SVG rendering. Raised the source of fonts used for measurement. Proposed an application-supplied font collection so templates and renderers can refer to the same faces. Font sourcing remains open.

**User.** Confirmed that the application supplies the font collection, templates request family, weight and size, and the result identifies the face used for measurement.

**Agent.** Raised the template authoring model. A template could calculate coordinates directly or assemble nested elements whose sizes the engine resolves. Recommended nested composition so a wrapped title can move the content below it automatically. The authoring model remains open.

**User.** Confirmed that Rust templates describe nodes by nesting elements that the engine measures and positions.

**Agent.** Raised the width contract. The current [Graphviz exporter](../../microdot/src/graphviz.rs) configures minimum node widths and character wrap lengths separately. Proposed measuring the nested content under a template-defined width range, allowing short cards to fit their contents and longer cards to wrap and grow taller. Width policy remains open.

**User.** Confirmed template-defined minimum and maximum outer widths.

**Agent.** Recorded the width range and equal limits for fixed-width cards. Proposed that the application supply an image reference and intrinsic dimensions, so composition can size an image and pass its reference and placement to a renderer. Image sourcing remains open.

**User.** Confirmed that the application supplies each image’s asset reference and intrinsic dimensions.

**Agent.** Recorded the application, engine and renderer responsibilities for images. Proposed a sizing rule for layered designs: a base element determines the bounds and a template can anchor decorations inside them. A badge on a story illustration illustrates the choice. Overlay support remains open.

**User.** Confirmed anchored overlays in v1. The base determines the group’s outer size.

**Agent.** Raised whether renderers need the template’s layout hierarchy after measurement. Proposed a display list in paint order, using node-local coordinates, so a renderer can draw the illustration, badge background and badge text in sequence. The output structure remains open.

**User.** Confirmed a display list in paint order.

**Agent.** Recorded that the engine resolves the element tree into positioned drawing operations. Raised whether v1 should carry a rounded-rectangle clip for a group, using an illustration that reaches a story card’s rounded corners as the example. Clip support remains open.

**User.** Confirmed rounded-rectangle clipping for groups in v1.

**Agent.** Recorded the clip as a paint operation scoped to the group after measurement. Raised the remaining text output choice: renderers can shape each measured line themselves, or the engine can supply glyph positions along with the original text and resolved face. Recommended the latter for consistent typography across renderers.

**User.** Confirmed that each measured text run includes its positioned glyphs, original text, resolved font face and baseline.

**Agent.** Recorded text shaping as the engine’s responsibility. This settles the last open question in the memorandum. The agreed first deliverable spans the composition engine and the three Rust node templates, with SVG rendering deferred.
