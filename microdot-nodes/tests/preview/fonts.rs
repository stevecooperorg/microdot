use microdot_compose::FontCollection;
use std::{fs, path::Path};

pub fn preview_fonts() -> FontCollection {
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
                    include_bytes!("../../../microdot-compose/tests/fonts/Tuffy.ttf").to_vec(),
                    0,
                )
                .unwrap();
        }
    }
    fonts
}
