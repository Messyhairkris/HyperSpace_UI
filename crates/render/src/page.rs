//! A card as the page of a document: what is on it with every letter at its place, for something that writes files and
//! knows no fonts and no line breaks of its own.
//!
//! The front end that draws cards makes a [`Page`], because it alone knows where its letters stand; a [`Binder`] puts
//! pages into a file (`hs-pdf`). So what is printed is what was seen, and neither knows the other.

use std::ops::Range;
use std::sync::Arc;

use hs_geom::{Affine, Color, Rect, Size};

use crate::DrawCmd;

/// The bytes of a font or a picture, shared between pages.
pub type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// A font: a file, which of the fonts in it, and how heavy when it has more than one weight.
#[derive(Clone)]
pub struct Face {
    pub bytes: Bytes,
    pub index: u32,
    pub weight: Option<f32>,
}

/// One sign of a font, where it stands and which part of the text it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub glyph: u32,
    /// The left end of its foot, on the line it stands on.
    pub x: f64,
    pub y: f64,
    /// Bytes of the text it belongs to. An "fi" drawn as one sign has both letters.
    pub text: Range<usize>,
}

/// Letters of one font, size and colour on one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Letters {
    /// Which of the page's faces.
    pub face: usize,
    pub size: f64,
    pub color: Color,
    pub text: String,
    pub all: Vec<Letter>,
    /// Drawn this much thicker, for a font that has no bold letters.
    pub thicker: f64,
    /// Leaned over, for a font that has no slanted ones.
    pub leans: bool,
}

#[derive(Clone)]
pub enum Mark {
    /// A shape: any command but a text, a picture or a shadow.
    Shape(DrawCmd),
    /// Letters, turned about a point (radians clockwise).
    Letters { letters: Letters, angle: f64, about: hs_geom::Point },
    /// A picture (PNG or JPEG) whose corners go where `place` puts those of the square from 0, 0 to 1, 1.
    Picture { bytes: Bytes, place: Affine, opacity: f64 },
}

/// Something on a page, seen only inside `clip` where there is one.
#[derive(Clone)]
pub struct Item {
    pub mark: Mark,
    pub clip: Option<Rect>,
}

/// A card as a page, in card units.
#[derive(Clone, Default)]
pub struct Page {
    pub size: Size,
    pub items: Vec<Item>,
    pub faces: Vec<Face>,
    /// Where a click leads to another page: its number in the document, from 0.
    pub links: Vec<(Rect, usize)>,
}

/// Puts pages into a file.
pub trait Binder {
    fn add(&mut self, page: &Page) -> Result<(), String>;
    /// The whole file.
    fn finish(self: Box<Self>) -> Result<Vec<u8>, String>;
}
