use crate::*;

/// Measure the element tree with application-supplied resources and resolve its
/// local coordinates into one display list. Empty groups measure zero by zero
/// before applying width limits. Dimensions and gaps must be finite.
pub fn compose(root: &Element, width: Width, fonts: &FontCollection) -> Result<Composition, Error> {
    nonnegative(width.min)?;
    nonnegative(width.max)?;
    if width.min > width.max {
        return Err(Error::Invalid("minimum width exceeds maximum width"));
    }
    let frame = measure(root, width, fonts)?;
    let mut items = Vec::new();
    let size = frame.size;
    frame.paint(Point::default(), &mut items);
    Ok(Composition { size, items })
}

fn nonnegative(v: f32) -> Result<(), Error> {
    if v.is_finite() && v >= 0.0 {
        Ok(())
    } else {
        Err(Error::Invalid(
            "layout dimensions must be finite and nonnegative",
        ))
    }
}

#[derive(Default)]
struct Frame {
    size: Size,
    paint_before: Vec<Paint>,
    children: Vec<(Point, Frame)>,
    pop_clip: bool,
}

impl Frame {
    fn rect(&self) -> Rect {
        Rect {
            x: 0.,
            y: 0.,
            width: self.size.width,
            height: self.size.height,
        }
    }
    fn paint(self, origin: Point, list: &mut Vec<Paint>) {
        for mut item in self.paint_before {
            match &mut item {
                Paint::Image { rect, .. }
                | Paint::Shape { rect, .. }
                | Paint::PushClip { rect, .. } => {
                    rect.x += origin.x;
                    rect.y += origin.y;
                }
                Paint::Text(run) => run.translate(origin.x, origin.y),
                Paint::PopClip => {}
            }
            list.push(item);
        }
        for (p, child) in self.children {
            child.paint(
                Point {
                    x: origin.x + p.x,
                    y: origin.y + p.y,
                },
                list,
            );
        }
        if self.pop_clip {
            list.push(Paint::PopClip);
        }
    }

    fn wrap(self, offset: Point, size: Size) -> Self {
        Self {
            size,
            children: vec![(offset, self)],
            ..Self::default()
        }
    }
}

fn radius_for(radius: f32, size: Size) -> Result<f32, Error> {
    nonnegative(radius)?;
    Ok(radius.min(size.width / 2.).min(size.height / 2.))
}

fn measure(element: &Element, width: Width, fonts: &FontCollection) -> Result<Frame, Error> {
    let mut frame = match &element.0 {
        Item::Text(value, style) => {
            let (size, runs) = text::measure(fonts, value, style, width.max)?;
            Frame {
                size,
                paint_before: runs.into_iter().map(Paint::Text).collect(),
                ..Frame::default()
            }
        }
        Item::Image(asset, preferred) => {
            nonnegative(*preferred)?;
            let intrinsic = asset.intrinsic;
            if !intrinsic.width.is_finite()
                || intrinsic.width <= 0.
                || !intrinsic.height.is_finite()
                || intrinsic.height <= 0.
            {
                return Err(Error::Invalid(
                    "an image requires positive finite intrinsic dimensions",
                ));
            }
            let w = preferred.min(width.max);
            let size = Size::new(
                w,
                (f64::from(w) * f64::from(intrinsic.height) / f64::from(intrinsic.width)) as f32,
            );
            let mut result = Frame {
                size,
                ..Frame::default()
            };
            result.paint_before.push(Paint::Image {
                reference: asset.reference.clone(),
                rect: result.rect(),
            });
            result
        }
        Item::Shape(shape, size, color) => {
            nonnegative(size.width)?;
            nonnegative(size.height)?;
            let size = Size::new(size.width.min(width.max), size.height);
            let shape = match shape {
                Shape::Rectangle { radius } => Shape::Rectangle {
                    radius: radius_for(*radius, size)?,
                },
                Shape::Ellipse => Shape::Ellipse,
            };
            let mut result = Frame {
                size,
                ..Frame::default()
            };
            result.paint_before.push(Paint::Shape {
                shape,
                rect: result.rect(),
                color: *color,
            });
            result
        }
        Item::Column(children, gap) => group(children, *gap, width.max, fonts, false)?,
        Item::Row(children, gap) => group(children, *gap, width.max, fonts, true)?,
        Item::Padding(child, p) => {
            for value in [p.top, p.right, p.bottom, p.left] {
                nonnegative(value)?;
            }
            let horizontal = p.left + p.right;
            if horizontal > width.max {
                return Err(Error::Invalid("padding exceeds available width"));
            }
            let inner = Width {
                min: (width.min - horizontal).max(0.),
                max: width.max - horizontal,
            };
            let child = measure(child, inner, fonts)?;
            let size = Size::new(
                child.size.width + horizontal,
                child.size.height + p.top + p.bottom,
            );
            child.wrap(
                Point {
                    x: p.left,
                    y: p.top,
                },
                size,
            )
        }
        Item::Clip(child, radius) | Item::Background(child, _, radius) => {
            let child = measure(child, width, fonts)?;
            let size = child.size;
            let mut result = child.wrap(Point::default(), size);
            let rect = result.rect();
            let radius = radius_for(*radius, size)?;
            let item = match element.0 {
                Item::Background(_, color, _) => Paint::Shape {
                    shape: Shape::Rectangle { radius },
                    rect,
                    color,
                },
                _ => {
                    result.pop_clip = true;
                    Paint::PushClip { rect, radius }
                }
            };
            result.paint_before.push(item);
            result
        }
        Item::Overlay {
            base,
            child,
            anchor,
            inset,
        } => {
            nonnegative(*inset)?;
            let base = measure(base, width, fonts)?;
            let size = base.size;
            let avail = Width {
                min: 0.,
                max: size.width - 2. * inset,
            };
            let height = size.height - 2. * inset;
            if avail.max < 0. || height < 0. {
                return Err(Error::Invalid("overlay inset exceeds base dimensions"));
            }
            let child = measure(child, avail, fonts)?;
            if child.size.height > height {
                return Err(Error::Invalid("overlay exceeds base height"));
            }
            let dx = size.width - child.size.width;
            let dy = size.height - child.size.height;
            let (x, y) = match anchor {
                Anchor::TopLeft => (*inset, *inset),
                Anchor::TopRight => (dx - inset, *inset),
                Anchor::BottomLeft => (*inset, dy - inset),
                Anchor::BottomRight => (dx - inset, dy - inset),
                Anchor::Center => (dx / 2., dy / 2.),
            };
            let mut result = base.wrap(Point::default(), size);
            result.children.push((Point { x, y }, child));
            result
        }
    };
    nonnegative(frame.size.width)?;
    nonnegative(frame.size.height)?;
    frame.size.width = frame.size.width.max(width.min);
    Ok(frame)
}

fn group(
    children: &[Element],
    gap: f32,
    max: f32,
    fonts: &FontCollection,
    wrap: bool,
) -> Result<Frame, Error> {
    nonnegative(gap)?;
    let mut frame = Frame::default();
    let mut x = 0.;
    let mut y = 0.;
    let mut line_height = 0.;
    let mut line_empty = true;
    for child in children {
        let child = measure(child, Width { min: 0., max }, fonts)?;
        if !line_empty && (!wrap || x + gap + child.size.width > max) {
            y += line_height + gap;
            x = 0.;
            line_height = 0.;
            line_empty = true;
        }
        if !line_empty {
            x += gap;
        }
        let pos = Point { x, y };
        x += child.size.width;
        line_height = f32::max(line_height, child.size.height);
        frame.size.width = frame.size.width.max(x);
        frame.children.push((pos, child));
        line_empty = false;
    }
    frame.size.height = y + line_height;
    Ok(frame)
}
