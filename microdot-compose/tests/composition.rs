//! Renderer-facing checks against the flattened, node-local display list.
use microdot_compose::{
    compose, Anchor, Color, Element, FontCollection, ImageAsset, Insets, Paint, Rect, Shape, Size,
    TextStyle, Width,
};

fn width(min: f32, max: f32) -> Width {
    Width { min, max }
}

fn tile(width: f32, height: f32) -> Element {
    Element::shape(
        Shape::Rectangle { radius: 0.0 },
        Size::new(width, height),
        Color::rgb(26, 51, 77),
    )
}

fn bounds(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn outer_width_limits_include_padding_and_wrap_rows_as_units() {
    let card = || {
        Element::column(
            vec![
                tile(42., 10.),
                Element::row(vec![tile(30., 6.), tile(30., 6.), tile(30., 6.)], 4.),
            ],
            5.,
        )
        .padding(Insets::all(6.))
        .background(Color::rgb(250, 249, 243), 5.)
    };
    let fonts = FontCollection::default();
    let narrow = compose(&card(), width(0., 80.), &fonts).unwrap();
    assert_eq!(narrow.size, Size::new(76., 43.));
    let rectangles: Vec<_> = narrow
        .items
        .iter()
        .map(|item| match item {
            Paint::Shape { rect, .. } => *rect,
            _ => panic!("expected only the card background and its tiles"),
        })
        .collect();
    assert_eq!(
        rectangles,
        [
            bounds(0., 0., 76., 43.),
            bounds(6., 6., 42., 10.),
            bounds(6., 21., 30., 6.),
            bounds(40., 21., 30., 6.),
            bounds(6., 31., 30., 6.),
        ]
    );
    let wide = compose(&card(), width(120., 120.), &fonts).unwrap();
    assert_eq!(wide.size, Size::new(120., 33.));
    assert!(matches!(&wide.items[0], Paint::Shape { rect, .. } if *rect == bounds(0.,0.,120.,33.)));
}

#[test]
fn image_overlay_and_nested_clips_use_scoped_node_local_geometry() {
    let illustration = Element::image(
        ImageAsset {
            reference: "chapter-2".into(),
            intrinsic: Size::new(300., 200.),
        },
        240.,
    );
    let card = Element::column(
        vec![
            illustration
                .overlay(tile(15., 8.).clip(1.), Anchor::BottomRight, 4.)
                .clip(6.),
            tile(12., 3.),
        ],
        5.,
    )
    .padding(Insets::all(10.));
    let drawing = compose(&card, width(0., 170.), &FontCollection::default()).unwrap();
    assert_eq!(drawing.size, Size::new(170., 128.));
    assert!(matches!(drawing.items.as_slice(), [
        Paint::PushClip { rect: outer, radius: 6. },
        Paint::Image { rect: image, reference },
        Paint::PushClip {rect: inner,radius: 1.},
        Paint::Shape {rect: badge,..},
        Paint::PopClip,
        Paint::PopClip,
        Paint::Shape {rect: caption,..},
    ] if *image == bounds(10.,10.,150.,100.) && image == outer && reference == "chapter-2"
        && *badge == bounds(141.,98.,15.,8.) && inner == badge && *caption == bounds(10.,115.,12.,3.)));
}

#[test]
fn rejects_invalid_geometry_without_a_renderer() {
    let fonts = FontCollection::default();
    for limits in [width(21., 20.), width(-1., 40.), width(0., f32::NAN)] {
        assert!(compose(&tile(5., 5.), limits, &fonts).is_err());
    }
    let image = Element::image(
        ImageAsset {
            reference: "bad".into(),
            intrinsic: Size::new(0., 10.),
        },
        50.,
    );
    assert!(compose(&image, width(0., 80.), &fonts).is_err());
    assert!(compose(&tile(5., f32::NAN), width(0., 80.), &fonts).is_err());
}

#[test]
fn text_lines_retain_face_and_glyph_placement_after_translation() {
    let mut fonts = FontCollection::default();
    fonts
        .add("Body", 400, include_bytes!("fonts/Tuffy.ttf").to_vec(), 0)
        .unwrap();
    let style = TextStyle {
        family: "Body".into(),
        weight: 400,
        size: 16.,
        color: Color::rgb(5, 10, 15),
    };
    let title = || Element::text("Measured title wraps across lines", style.clone());
    let reference = compose(&title(), width(100., 100.), &fonts).unwrap();
    let card =
        Element::column(vec![tile(3., 7.), title(), tile(8., 4.)], 5.).padding(Insets::all(6.));
    let actual = compose(&card, width(112., 112.), &fonts).unwrap();
    fn runs(items: &[Paint]) -> Vec<&microdot_compose::TextRun> {
        items
            .iter()
            .filter_map(|op| {
                if let Paint::Text(run) = op {
                    Some(run)
                } else {
                    None
                }
            })
            .collect()
    }
    let orig = runs(&reference.items);
    let shifted = runs(&actual.items);
    assert!(orig.len() >= 2);
    assert_eq!(orig.len(), shifted.len());
    for (before, after) in orig.iter().zip(&shifted) {
        assert_eq!(before.text, after.text);
        assert_eq!(before.face, after.face);
        assert_eq!(before.source_start, after.source_start);
        assert_eq!(after.baseline.x, before.baseline.x + 6.);
        assert!((after.baseline.y - before.baseline.y - 18.).abs() < 0.001);
        assert!(!after.glyphs.is_empty());
        assert_eq!(before.glyphs.len(), after.glyphs.len());
        for (a, b) in before.glyphs.iter().zip(&after.glyphs) {
            assert_eq!(a.id, b.id);
            assert_eq!(a.advance, b.advance);
            assert!((b.position.x - a.position.x - 6.).abs() < 0.001);
            assert!((b.position.y - a.position.y - 18.).abs() < 0.001);
        }
    }
    assert!(matches!(actual.items.last(), Some(Paint::Shape {rect,..})
        if (rect.y - (18. + reference.size.height + 5.)).abs() < 0.001));
}
