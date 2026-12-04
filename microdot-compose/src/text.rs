//! Text measurement uses exactly the faces and glyph placements exposed to painters.
use std::ops::Range;
use std::sync::Arc;

use rustybuzz::{Direction, Face, UnicodeBuffer};
use unicode_bidi::ParagraphBidiInfo;
use unicode_linebreak::linebreaks;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use crate::{Color, Error, Point, Size};

/// Stable within the application-supplied font collection that produced a drawing.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FaceId(usize);

#[derive(Clone, Debug)]
struct RegisteredFace {
    family: String,
    weight: u16,
    bytes: Arc<[u8]>,
    index: u32,
}

/// Faces are resolved by family, then distance from the requested weight.
/// Registration order breaks ties and supplies fallback faces for missing characters.
#[derive(Clone, Debug, Default)]
pub struct FontCollection {
    faces: Vec<RegisteredFace>,
}

impl FontCollection {
    pub fn add(
        &mut self,
        family: &str,
        weight: u16,
        bytes: Vec<u8>,
        index: u32,
    ) -> Result<FaceId, Error> {
        if family.trim().is_empty() || !(1..=1000).contains(&weight) {
            return Err(Error::Invalid(
                "font registration requires a family and weight in 1..=1000",
            ));
        }
        Face::from_slice(&bytes, index).ok_or(Error::Invalid("invalid font data or face index"))?;
        let id = FaceId(self.faces.len());
        self.faces.push(RegisteredFace {
            family: family.to_owned(),
            weight,
            bytes: bytes.into(),
            index,
        });
        Ok(id)
    }

    /// Original OpenType data and collection index for a renderer to open.
    pub fn face_data(&self, face: FaceId) -> Option<(&[u8], u32)> {
        self.faces.get(face.0).map(|f| (f.bytes.as_ref(), f.index))
    }

    fn primary(&self, style: &TextStyle) -> Result<FaceId, Error> {
        self.faces
            .iter()
            .enumerate()
            .filter(|(_, f)| f.family.eq_ignore_ascii_case(&style.family))
            .min_by_key(|(_, f)| f.weight.abs_diff(style.weight))
            .map(|(i, _)| FaceId(i))
            .ok_or_else(|| Error::MissingFont(style.family.clone()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    pub family: String,
    pub weight: u16,
    pub size: f32,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub id: u32,
    /// UTF-8 byte offset of the glyph cluster within this run's logical text.
    pub cluster: usize,
    /// Glyph origin in node-local, y-down units, including shaping offsets.
    pub position: Point,
    pub advance: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub text: String,
    /// Byte offset in the template text before wrapping or bidi reordering.
    pub source_start: usize,
    pub face: FaceId,
    pub font_size: f32,
    pub color: Color,
    pub baseline: Point,
    /// In visual painting order. Glyphs can share a source cluster.
    pub glyphs: Vec<Glyph>,
}

impl TextRun {
    pub(crate) fn translate(&mut self, dx: f32, dy: f32) {
        self.baseline.x += dx;
        self.baseline.y += dy;
        for glyph in &mut self.glyphs {
            glyph.position.x += dx;
            glyph.position.y += dy;
        }
    }
}

struct Shaper<'a> {
    faces: Vec<Face<'a>>,
    primary: FaceId,
    style: &'a TextStyle,
}

#[derive(Clone)]
struct Span {
    range: Range<usize>,
    face: FaceId,
    script: Script,
}

impl Shaper<'_> {
    fn face_for(&self, cluster: &str) -> FaceId {
        // These formatting characters affect shaping without requiring their
        // own visible glyph (joiners and variation selectors in particular).
        let covered = |f: &Face<'_>| {
            cluster.chars().all(|c|
            matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}') || f.glyph_index(c).is_some())
        };
        if covered(&self.faces[self.primary.0]) {
            return self.primary;
        }
        self.faces
            .iter()
            .position(covered)
            .map(FaceId)
            .unwrap_or(self.primary)
    }

    fn spans(&self, text: &str, range: Range<usize>) -> Vec<Span> {
        let mut spans: Vec<Span> = Vec::new();
        for (offset, cluster) in text[range.clone()].grapheme_indices(true) {
            let start = range.start + offset;
            let end = start + cluster.len();
            let face = self.face_for(cluster);
            let script = cluster
                .chars()
                .map(|c| c.script())
                .find(|s| !matches!(s, Script::Common | Script::Inherited | Script::Unknown));
            if let Some(last) = spans.last_mut() {
                if last.face == face
                    && script.is_none_or(|s| last.script == Script::Common || last.script == s)
                {
                    last.range.end = end;
                    if let Some(s) = script {
                        last.script = s;
                    }
                    continue;
                }
            }
            spans.push(Span {
                range: start..end,
                face,
                script: script.unwrap_or(Script::Common),
            });
        }
        spans
    }

    fn append_run(
        &self,
        line: &mut Line,
        text: &str,
        span: Span,
        rtl: bool,
        paragraph_start: usize,
    ) {
        let face = &self.faces[span.face.0];
        let scale = self.style.size / face.units_per_em() as f32;
        let mut buffer = UnicodeBuffer::new();
        let slice = &text[span.range.clone()];
        buffer.push_str(slice);
        buffer.set_direction(if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        if let Ok(script) = span.script.short_name().parse() {
            buffer.set_script(script);
        }
        buffer.guess_segment_properties();
        let shaped = rustybuzz::shape(face, &[], buffer);
        let baseline = Point {
            x: line.width,
            y: 0.0,
        };
        let mut glyphs = Vec::with_capacity(shaped.len());
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let advance = pos.x_advance as f32 * scale;
            glyphs.push(Glyph {
                id: info.glyph_id,
                cluster: info.cluster as usize,
                position: Point {
                    x: line.width + pos.x_offset as f32 * scale,
                    y: -(pos.y_offset as f32) * scale,
                },
                advance,
            });
            line.width += advance;
        }
        line.include_metrics(face, scale);
        line.runs.push(TextRun {
            text: slice.to_owned(),
            source_start: paragraph_start + span.range.start,
            face: span.face,
            font_size: self.style.size,
            color: self.style.color,
            baseline,
            glyphs,
        });
    }

    fn line(
        &self,
        bidi: &ParagraphBidiInfo<'_>,
        range: Range<usize>,
        paragraph_start: usize,
    ) -> Line {
        let mut line = Line::default();
        let primary = &self.faces[self.primary.0];
        line.include_metrics(primary, self.style.size / primary.units_per_em() as f32);
        if range.is_empty() {
            return line;
        }
        if bidi.is_pure_ltr {
            for span in self.spans(bidi.text, range) {
                self.append_run(&mut line, bidi.text, span, false, paragraph_start);
            }
        } else {
            // The bidi library returns levels for the whole supplied paragraph.
            // Keep its resolved paragraph context, but copy only this line's
            // levels for UAX #9's line-specific whitespace reset and ordering.
            let fragment = ParagraphBidiInfo {
                text: &bidi.text[range.clone()],
                levels: bidi.levels[range.clone()].to_vec(),
                original_classes: bidi.original_classes[range.clone()].to_vec(),
                paragraph_level: bidi.paragraph_level,
                is_pure_ltr: false,
            };
            let (levels, runs) = fragment.visual_runs(0..fragment.text.len());
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                let mut spans = self.spans(fragment.text, run);
                if rtl {
                    spans.reverse();
                }
                for span in spans {
                    self.append_run(
                        &mut line,
                        fragment.text,
                        span,
                        rtl,
                        paragraph_start + range.start,
                    );
                }
            }
        }
        line
    }
}

#[derive(Default)]
struct Line {
    runs: Vec<TextRun>,
    width: f32,
    ascent: f32,
    descent: f32,
    gap: f32,
}

impl Line {
    fn include_metrics(&mut self, face: &Face<'_>, scale: f32) {
        self.ascent = self.ascent.max(f32::from(face.ascender()) * scale);
        self.descent = self.descent.max(-f32::from(face.descender()) * scale);
        self.gap = self.gap.max(f32::from(face.line_gap()) * scale);
    }

    fn emit(self, size: &mut Size, output: &mut Vec<TextRun>) {
        let baseline = size.height + self.ascent;
        for mut run in self.runs {
            run.translate(0.0, baseline);
            output.push(run);
        }
        size.width = size.width.max(self.width);
        size.height += self.ascent + self.descent + self.gap;
    }
}

/// Probe progressively longer prefixes, then narrow the first failing interval.
/// Each candidate is shaped as a whole line, preserving boundary-sensitive forms.
fn fitting_line(
    ends: &[usize],
    max_width: f32,
    mut shape: impl FnMut(usize) -> Line,
) -> Option<(usize, Line)> {
    let first = shape(*ends.first()?);
    if first.width > max_width {
        return None;
    }
    let mut best = (0, first);
    let mut step = 1usize;
    let last = ends.len() - 1;
    while best.0 < last {
        let index = best.0.saturating_add(step).min(last);
        let line = shape(ends[index]);
        if line.width <= max_width {
            best = (index, line);
            step = step.saturating_mul(2);
        } else {
            let mut hi = index;
            while best.0 + 1 < hi {
                let middle = best.0 + (hi - best.0) / 2;
                let line = shape(ends[middle]);
                if line.width <= max_width {
                    best = (middle, line);
                } else {
                    hi = middle;
                }
            }
            break;
        }
    }
    Some((ends[best.0], best.1))
}

fn paragraph(
    shaper: &Shaper<'_>,
    text: &str,
    offset: usize,
    max_width: f32,
    size: &mut Size,
    output: &mut Vec<TextRun>,
) -> Result<(), Error> {
    let bidi = ParagraphBidiInfo::new(text, None);
    if text.is_empty() {
        shaper.line(&bidi, 0..0, offset).emit(size, output);
        return Ok(());
    }
    let graphemes: Vec<_> = text
        .grapheme_indices(true)
        .map(|(i, g)| i + g.len())
        .collect();
    let breaks: Vec<_> = linebreaks(text)
        .map(|(end, _)| end)
        .filter(|b| graphemes.binary_search(b).is_ok())
        .collect();
    let mut start = 0;
    while start < text.len() {
        let shape = |end| shaper.line(&bidi, start..end, offset);
        let candidates = &graphemes[graphemes.partition_point(|&i| i <= start)..];
        // Probe grapheme boundaries first. Probing the next legal break first
        // would reshape the entire remainder of a long URL on every line.
        let (fit, mut line) = fitting_line(candidates, max_width, shape).ok_or(Error::Invalid(
            "a grapheme exceeds the available text width",
        ))?;
        let mut end = fit;
        if fit < text.len() {
            let last_break = breaks.partition_point(|&i| i <= fit);
            let next_break = breaks[last_break];
            let after = &text[fit..next_break];
            if after.starts_with([' ', '\t']) && after.bytes().all(|b| b == b' ' || b == b'\t') {
                // A break space that hangs past the width has no painted ink.
                // Keep it in logical source text for accessibility and offsets.
                if let Some(run) = line.runs.iter_mut().max_by_key(|r| r.source_start) {
                    run.text.push_str(after);
                }
                end = next_break;
            } else if let Some(&soft) = breaks[..last_break].last().filter(|&&b| b > start) {
                end = soft;
                if end != fit {
                    line = shape(end);
                }
            }
        }
        line.emit(size, output);
        start = end;
    }
    Ok(())
}

pub(crate) fn measure(
    fonts: &FontCollection,
    text: &str,
    style: &TextStyle,
    max_width: f32,
) -> Result<(Size, Vec<TextRun>), Error> {
    if !style.size.is_finite() || style.size <= 0.0 || !(1..=1000).contains(&style.weight) {
        return Err(Error::Invalid("invalid font size or weight"));
    }
    if max_width.is_nan() || max_width < 0.0 {
        return Err(Error::Invalid("invalid text width"));
    }
    let shaper = Shaper {
        primary: fonts.primary(style)?,
        faces: fonts
            .faces
            .iter()
            .map(|f| Face::from_slice(&f.bytes, f.index).expect("validated during registration"))
            .collect(),
        style,
    };
    let mut size = Size {
        width: 0.0,
        height: 0.0,
    };
    let mut runs = Vec::new();
    let mut offset = 0;
    for (start, g) in text.grapheme_indices(true) {
        if matches!(
            g,
            "\r\n" | "\r" | "\n" | "\u{b}" | "\u{c}" | "\u{85}" | "\u{2028}" | "\u{2029}"
        ) {
            paragraph(
                &shaper,
                &text[offset..start],
                offset,
                max_width,
                &mut size,
                &mut runs,
            )?;
            offset = start + g.len();
        }
    }
    paragraph(
        &shaper,
        &text[offset..],
        offset,
        max_width,
        &mut size,
        &mut runs,
    )?;
    if !size.width.is_finite() || !size.height.is_finite() {
        return Err(Error::Invalid("text dimensions exceed representable range"));
    }
    Ok((size, runs))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUFFY: &[u8] = include_bytes!("../tests/fonts/Tuffy.ttf");

    fn font_and_style() -> (FontCollection, TextStyle) {
        let mut fonts = FontCollection::default();
        fonts.add("Body", 400, TUFFY.to_vec(), 0).unwrap();
        (
            fonts,
            TextStyle {
                family: "Body".into(),
                weight: 400,
                size: 16.,
                color: Color::rgb(12, 12, 12),
            },
        )
    }

    #[test]
    fn uses_registered_family_weight_and_original_font_data() {
        let (mut fonts, mut style) = font_and_style();
        let bold = fonts.add("Body", 700, TUFFY.to_vec(), 0).unwrap();
        style.weight = 650;
        let (_, runs) = measure(&fonts, "test", &style, 120.).unwrap();
        assert_eq!(runs[0].face, bold);
        assert_eq!(fonts.face_data(bold), Some((TUFFY, 0)));
        style.family = "Unregistered".into();
        assert!(matches!(
            measure(&fonts, "test", &style, 120.),
            Err(Error::MissingFont(_))
        ));
        assert!(fonts.add("broken", 400, vec![1, 2], 0).is_err());
    }

    #[test]
    fn exact_fit_keeps_break_spaces_in_source_and_line_heights_visible() {
        let (fonts, style) = font_and_style();
        let (word, _) = measure(&fonts, "Go", &style, 100.).unwrap();
        let (size, runs) = measure(&fonts, "Go Go\r\n\nGo", &style, word.width).unwrap();
        assert_eq!(size.width, word.width);
        assert!((size.height - 4. * word.height).abs() < 0.001);
        assert_eq!(
            runs.iter()
                .map(|r| (r.text.as_str(), r.source_start))
                .collect::<Vec<_>>(),
            [("Go ", 0), ("Go", 3), ("Go", 8)]
        );
    }

    #[test]
    fn mixed_scripts_preserve_logical_text_and_visual_glyph_order() {
        // Tuffy includes Phoenician, a right-to-left script.
        let (fonts, style) = font_and_style();
        let text = "ID 𐤀𐤁";
        let (_, runs) = measure(&fonts, text, &style, 100.).unwrap();
        let rtl = runs.iter().find(|r| r.text == "𐤀𐤁").unwrap();
        assert_eq!(rtl.source_start, 3);
        assert_eq!(rtl.glyphs.len(), 2);
        assert_eq!(rtl.glyphs[0].cluster, 4);
        assert_eq!(rtl.glyphs[1].cluster, 0);
        assert!(rtl.glyphs.iter().all(|g| g.id != 0));
        assert!(rtl.glyphs[0].position.x < rtl.glyphs[1].position.x);
    }

    #[test]
    fn emergency_breaks_respect_combining_sequences() {
        let (fonts, style) = font_and_style();
        let unit = "e\u{301}";
        let (single, _) = measure(&fonts, unit, &style, 100.).unwrap();
        let (_, runs) = measure(&fonts, &unit.repeat(12), &style, single.width).unwrap();
        assert_eq!(runs.len(), 12);
        for (i, run) in runs.iter().enumerate() {
            assert_eq!(run.text, unit);
            assert_eq!(run.source_start, i * unit.len());
        }
        assert!(measure(&fonts, unit, &style, 0.).is_err());
    }
}
