//! Exercise the three authored designs through the same rendering entry point.
use microdot_compose::{Composition, FontCollection, ImageAsset, Paint, Size};
use microdot_nodes::{DisplayMode, Families, Highlight, NodeContent, Template, ViewContext};

const FAMILIES: Families<'static> = Families {
    text: "Body",
    display: "Headline",
};

fn fonts() -> FontCollection {
    let mut fonts = FontCollection::default();
    let bytes = include_bytes!("../../microdot-compose/tests/fonts/Tuffy.ttf");
    for family in [FAMILIES.text, FAMILIES.display] {
        fonts.add(family, 400, bytes.to_vec(), 0).unwrap();
    }
    fonts
}

fn content() -> NodeContent {
    NodeContent {
        id: "n27".into(),
        title: "Approve release".into(),
        tags: vec!["blocked".into(), "review".into()],
        variables: vec![("Owner".into(), "Jo".into())],
        image: Some(ImageAsset {
            reference: "release-photo".into(),
            intrinsic: Size::new(300., 200.),
        }),
    }
}

fn words(drawing: &Composition) -> String {
    drawing
        .items
        .iter()
        .filter_map(|item| match item {
            Paint::Text(run) => Some(run.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn same_data_gives_three_distinct_designs() {
    let fonts = fonts();
    let node = content();
    let render = |design: Template| {
        design
            .compose(&node, ViewContext::default(), FAMILIES, &fonts)
            .unwrap()
    };
    let business = render(Template::Business);
    let story = render(Template::Story);
    let compact = render(Template::Compact);
    for card in [&business, &story, &compact] {
        assert!(words(card).contains("Approve release"));
        assert!(words(card).contains("n27"));
        assert!(card.size.height > 0.);
    }
    assert_eq!(business.size.width, 256.);
    assert!(words(&business).contains("Owner Jo"));
    assert!(words(&business).contains("blocked"));
    assert!(compact.size.width <= 180.);
    assert!(compact.size.height < business.size.height);
    assert!(!words(&compact).contains("blocked"));
    assert_eq!(story.size.width, 288.);
    let image = story
        .items
        .iter()
        .position(
            |item| matches!(item, Paint::Image { reference, .. } if reference == "release-photo"),
        )
        .unwrap();
    let id = story
        .items
        .iter()
        .position(|item| matches!(item, Paint::Text(run) if run.text == "n27"))
        .unwrap();
    let title = story
        .items
        .iter()
        .position(|item| matches!(item, Paint::Text(run) if run.text.contains("Approve")))
        .unwrap();
    assert!(image < id && id < title);
    assert!(matches!(story.items.first(), Some(Paint::PushClip { .. })));
    assert!(matches!(story.items.last(), Some(Paint::PopClip)));
}

#[test]
fn presentation_and_highlighting_are_independent_of_content() {
    let fonts = fonts();
    let node = content();
    for template in [Template::Business, Template::Story, Template::Compact] {
        let presentation = ViewContext {
            mode: DisplayMode::Presentation,
            highlight: Highlight::Normal,
        };
        let render = |highlight| {
            template
                .compose(
                    &node,
                    ViewContext {
                        highlight,
                        ..presentation
                    },
                    FAMILIES,
                    &fonts,
                )
                .unwrap()
        };
        let plain = render(Highlight::Normal);
        assert!(!words(&plain).contains("n27"));
        // A transient selection changes ink without moving nodes in the graph.
        for highlight in [Highlight::CurrentNode, Highlight::SearchResult] {
            let highlighted = render(highlight);
            assert_eq!(words(&plain), words(&highlighted));
            assert_eq!(plain.size, highlighted.size);
            let colors = |c: &Composition| {
                c.items
                    .iter()
                    .filter_map(|item| match item {
                        Paint::Text(run) => Some(run.color),
                        Paint::Shape { color, .. } => Some(*color),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            assert_ne!(colors(&plain), colors(&highlighted));
        }
    }
}

#[test]
fn story_keeps_id_in_the_text_when_artwork_is_absent_or_shallow() {
    let fonts = fonts();
    let mut node = content();
    for image in [
        None,
        Some(ImageAsset {
            reference: "panorama".into(),
            intrinsic: Size::new(300., 10.),
        }),
    ] {
        node.image = image;
        let story = Template::Story
            .compose(&node, ViewContext::default(), FAMILIES, &fonts)
            .unwrap();
        let y = story
            .items
            .iter()
            .find_map(|op| match op {
                Paint::Text(run) if run.text == node.id => Some(run.baseline.y),
                _ => None,
            })
            .unwrap();
        if let Some(bottom) = story.items.iter().find_map(|op| match op {
            Paint::Image { rect, .. } => Some(rect.y + rect.height),
            _ => None,
        }) {
            assert!(y > bottom);
        }
    }
}

#[test]
fn oversized_badge_places_id_below_the_image() {
    let mut node = content();
    node.id = "review ".repeat(180);
    let story = Template::Story
        .compose(&node, ViewContext::default(), FAMILIES, &fonts())
        .unwrap();
    let image = story
        .items
        .iter()
        .find_map(|op| match op {
            Paint::Image { rect, .. } => Some(*rect),
            _ => None,
        })
        .unwrap();
    let id_lines: Vec<_> = story
        .items
        .iter()
        .filter_map(|op| match op {
            Paint::Text(run) if run.text.contains("review ") => Some(run.baseline.y),
            _ => None,
        })
        .collect();
    assert!(id_lines.len() > 1);
    assert!(id_lines.iter().all(|&y| y >= image.y + image.height));
}

#[test]
fn repeated_tags_use_the_same_palette_color_across_templates() {
    let fonts = fonts();
    let node = content();
    let tag_color = |template: Template| {
        let card = template
            .compose(&node, ViewContext::default(), FAMILIES, &fonts)
            .unwrap();
        let index = card
            .items
            .iter()
            .position(|item| matches!(item, Paint::Text(run) if run.text == "blocked"))
            .unwrap();
        match &card.items[index - 1] {
            Paint::Shape { color, .. } => *color,
            other => panic!("expected tag background, got {other:?}"),
        }
    };
    assert_eq!(tag_color(Template::Business), tag_color(Template::Story));
    let (r, g, b) = microdot_colors::colors::color_for_name("blocked")
        .interpolate(microdot_colors::colors::Colors::white(), 0.72)
        .to_rgb();
    assert_eq!(
        tag_color(Template::Business),
        microdot_compose::Color::rgb(r, g, b)
    );
}
