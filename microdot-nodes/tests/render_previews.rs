//! Regenerate with `cargo test -p microdot-nodes --test render_previews`.
#[path = "preview/svg.rs"]
mod svg;

use base64::{engine::general_purpose::STANDARD, Engine};
use microdot_compose::{FontCollection, ImageAsset, Size};
use microdot_nodes::{Families, NodeContent, Template, ViewContext};
use std::{fmt::Write, fs, path::Path};

fn preview_fonts() -> FontCollection {
    let mut fonts = FontCollection::default();
    let system = Path::new("/System/Library/Fonts/Supplemental");
    for (family, regular, bold) in [
        ("Body", "Arial.ttf", "Arial Bold.ttf"),
        ("Headline", "Georgia.ttf", "Georgia Bold.ttf"),
    ] {
        // Use the local sans/serif pairing when available. The repository
        // fixture keeps the test runnable on hosts without system fonts.
        if system.join(regular).is_file() && system.join(bold).is_file() {
            for (weight, file) in [(400, regular), (700, bold)] {
                fonts
                    .add(family, weight, fs::read(system.join(file)).unwrap(), 0)
                    .unwrap();
            }
        } else {
            fonts
                .add(
                    family,
                    400,
                    include_bytes!("../../microdot-compose/tests/fonts/Tuffy.ttf").to_vec(),
                    0,
                )
                .unwrap();
        }
    }
    fonts
}

#[test]
fn render_template_previews() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/node-previews");
    fs::create_dir_all(&out).unwrap();
    let fonts = preview_fonts();
    let families = Families {
        text: "Body",
        display: "Headline",
    };
    let node = NodeContent {
        id: "FIELD-07".into(),
        title: "Survey the northern ridge".into(),
        tags: vec!["Fieldwork".into(), "Spring survey".into()],
        variables: vec![
            ("Lead".into(), "Maya Chen".into()),
            ("Site".into(), "North basin".into()),
        ],
        image: Some(ImageAsset {
            reference: "ridge".into(),
            intrinsic: Size::new(480., 240.),
        }),
    };
    let image = format!(
        "data:image/svg+xml;base64,{}",
        STANDARD.encode(include_bytes!("preview/ridge.svg"))
    );
    let mut sheet = String::new();
    let mut x = 20.;
    let mut height = 0_f32;
    for (name, design) in [
        ("business", Template::Business),
        ("story", Template::Story),
        ("compact", Template::Compact),
    ] {
        let card = design
            .compose(&node, ViewContext::default(), families, &fonts)
            .unwrap();
        let body = svg::paint(&card, &fonts, name, |reference| {
            assert_eq!(reference, "ridge");
            image.clone()
        });
        assert!(body.contains("<path "), "expected outlined text in {name}");
        if name == "story" {
            assert!(body.contains("<image ") && body.contains("<clipPath "));
        }
        fs::write(
            out.join(format!("{name}.svg")),
            svg::document(card.size.width, card.size.height, &body),
        )
        .unwrap();
        writeln!(sheet,r##"<text x="{x}" y="25" font-family="sans-serif" font-size="12" fill="#475955">{}</text><g transform="translate({x} 40)">{body}</g>"##,name.to_uppercase()).unwrap();
        x += card.size.width + 20.;
        height = height.max(card.size.height);
    }
    let sheet = format!(r##"<rect width="100%" height="100%" fill="#eeefeb"/>{sheet}"##);
    fs::write(
        out.join("overview.svg"),
        svg::document(x, height + 60., &sheet),
    )
    .unwrap();
}
