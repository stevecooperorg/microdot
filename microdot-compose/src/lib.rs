//! Measured node composition in local, top-left coordinates. Templates describe
//! a tree of elements; [`compose`] returns its bounds and a display list in
//! back-to-front paint order. All measurements use the same logical units.
//!
//! ```
//! use microdot_compose::*;
//! let badge = Element::shape(Shape::Ellipse, Size::new(10., 10.), Color::rgb(238, 190, 80));
//! let card = Element::image(ImageAsset {
//!     reference: "cover".into(), intrinsic: Size::new(600., 400.),
//! }, 180.).overlay(badge, Anchor::BottomLeft, 8.).clip(12.);
//! let result = compose(&card, Width { min: 0., max: 180. }, &FontCollection::default())?;
//! assert_eq!(result.size, Size::new(180., 120.));
//! # Ok::<(), Error>(())
//! ```
mod engine;
mod text;
pub use engine::compose;
pub use text::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}
impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}
impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

/// Inclusive limits on the complete element, including decoration and padding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Width {
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}
impl Insets {
    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageAsset {
    pub reference: String,
    pub intrinsic: Size,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Rectangle { radius: f32 },
    Ellipse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopRight,
    Center,
    BottomLeft,
    BottomRight,
}

/// Rust-authored layout tree. Builder methods wrap their receiver, so
/// `text.padding(...).background(...)` paints behind the entire padded area.
#[derive(Clone, Debug)]
pub struct Element(Item);

#[derive(Clone, Debug)]
enum Item {
    Text(String, TextStyle),
    Image(ImageAsset, f32),
    Shape(Shape, Size, Color),
    Column(Vec<Element>, f32),
    Row(Vec<Element>, f32),
    Padding(Box<Element>, Insets),
    Background(Box<Element>, Color, f32),
    Clip(Box<Element>, f32),
    Overlay {
        base: Box<Element>,
        child: Box<Element>,
        anchor: Anchor,
        inset: f32,
    },
}

impl Element {
    pub fn text(value: impl Into<String>, style: TextStyle) -> Self {
        Self(Item::Text(value.into(), style))
    }
    /// Use the preferred width up to the available width; retain the image aspect ratio.
    pub fn image(asset: ImageAsset, width: f32) -> Self {
        Self(Item::Image(asset, width))
    }
    pub fn shape(shape: Shape, size: Size, color: Color) -> Self {
        Self(Item::Shape(shape, size, color))
    }
    /// Children are left aligned and separated by the given vertical gap.
    pub fn column(children: Vec<Self>, gap: f32) -> Self {
        Self(Item::Column(children, gap))
    }
    /// Children flow left to right and wrap as whole elements; gap applies on both axes.
    pub fn row(children: Vec<Self>, gap: f32) -> Self {
        Self(Item::Row(children, gap))
    }
    pub fn padding(self, insets: Insets) -> Self {
        Self(Item::Padding(Box::new(self), insets))
    }
    pub fn background(self, color: Color, radius: f32) -> Self {
        Self(Item::Background(Box::new(self), color, radius))
    }
    pub fn clip(self, radius: f32) -> Self {
        Self(Item::Clip(Box::new(self), radius))
    }
    /// Measure the base first and anchor the decoration inside its inset bounds.
    /// An overlay too tall for its allotted rectangle is a composition error.
    pub fn overlay(self, child: Self, anchor: Anchor, inset: f32) -> Self {
        Self(Item::Overlay {
            base: Box::new(self),
            child: Box::new(child),
            anchor,
            inset,
        })
    }
}

#[derive(Clone, Debug)]
pub enum Paint {
    Text(TextRun),
    Image {
        reference: String,
        rect: Rect,
    },
    Shape {
        shape: Shape,
        rect: Rect,
        color: Color,
    },
    /// Save the current clip and intersect it with this rounded rectangle.
    PushClip {
        rect: Rect,
        radius: f32,
    },
    /// Restore the clip that preceded the matching push.
    PopClip,
}

#[derive(Clone, Debug)]
pub struct Composition {
    pub size: Size,
    pub items: Vec<Paint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid(&'static str),
    MissingFont(String),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(msg) => f.write_str(msg),
            Self::MissingFont(family) => write!(f, "no supplied font for family {family:?}"),
        }
    }
}
impl std::error::Error for Error {}
