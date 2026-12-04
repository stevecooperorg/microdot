//! SVG painter for shaped text, images and geometry in a measured composition.
use microdot_compose::{Color, Composition, FontCollection, Paint, Rect, Shape};
use std::fmt::Write;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

#[derive(Default)]
struct Path(String);

impl OutlineBuilder for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        write!(self.0, "M{x} {y}").unwrap();
    }
    fn line_to(&mut self, x: f32, y: f32) {
        write!(self.0, "L{x} {y}").unwrap();
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        write!(self.0, "Q{x1} {y1} {x} {y}").unwrap();
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        write!(self.0, "C{x1} {y1} {x2} {y2} {x} {y}").unwrap();
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}

fn fill(c: Color) -> String {
    format!(
        r##"fill="#{:02x}{:02x}{:02x}" fill-opacity="{}""##,
        c.r,
        c.g,
        c.b,
        f32::from(c.a) / 255.
    )
}
fn rect(r: Rect) -> String {
    format!(
        r#"x="{}" y="{}" width="{}" height="{}""#,
        r.x, r.y, r.width, r.height
    )
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Group IDs are scoped by card name so the same markup also works in a sheet.
pub fn paint(
    card: &Composition,
    fonts: &FontCollection,
    name: &str,
    image_uri: impl Fn(&str) -> String,
) -> String {
    let name = escape(name);
    let mut out = String::new();
    for (i, item) in card.items.iter().enumerate() {
        match item {
            Paint::Shape{rect:r,color,shape:Shape::Rectangle{radius}} => writeln!(out,r#"<rect {} rx="{radius}" {}/>"#,rect(*r),fill(*color)).unwrap(),
            Paint::Shape{rect:r,color,shape:Shape::Ellipse} => writeln!(out,r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" {}/>"#,r.x+r.width/2.,r.y+r.height/2.,r.width/2.,r.height/2.,fill(*color)).unwrap(),
            Paint::Image{rect:r,reference} => writeln!(out,r#"<image {} xlink:href="{}"/>"#,rect(*r),escape(&image_uri(reference))).unwrap(),
            Paint::PushClip{rect:r,radius} => writeln!(out,r#"<defs><clipPath id="{name}-clip-{i}"><rect {} rx="{radius}"/></clipPath></defs><g clip-path="url(#{name}-clip-{i})">"#,rect(*r)).unwrap(),
            Paint::PopClip => out.push_str("</g>\n"),
            Paint::Text(run)=>{
                let (bytes,index)=fonts.face_data(run.face).expect("resolved font");
                let face=Face::parse(bytes,index).expect("registered face");
                let scale=run.font_size/f32::from(face.units_per_em());
                writeln!(out,r#"<g {} aria-label="{}">"#,fill(run.color),escape(&run.text)).unwrap();
                for g in &run.glyphs {
                    let mut path=Path::default();
                    if face.outline_glyph(GlyphId(g.id.try_into().unwrap()),&mut path).is_some(){
                        writeln!(out,r#"<path transform="translate({} {}) scale({} {})" d="{}"/>"#,g.position.x,g.position.y,scale,-scale,path.0).unwrap();
                    }
                }
                out.push_str("</g>\n");
            }
        }
    }
    out
}

pub fn document(width: f32, height: f32, content: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{content}</svg>"#
    )
}
