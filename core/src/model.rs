use crate::color::Paint;
use crate::text::Font;
use std::borrow::Cow;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    Message(Cow<'static, str>),
}
pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Cancelled => f.write_str("Cancelled."),
            Error::Message(text) => f.write_str(text),
        }
    }
}
impl std::error::Error for Error {}
impl From<&'static str> for Error {
    fn from(text: &'static str) -> Self {
        Error::Message(text.into())
    }
}

/// The outline of a character. Capital letters are 1 high.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    pub advance: f32,
    pub contours: Vec<Vec<[f32; 2]>>,
}

pub struct LoadOptions<'a> {
    pub cancelled: &'a dyn Fn() -> bool,
    /// After this time, what is there so far is shown.
    pub max_time: Duration,
    /// Lines and triangles, together.
    pub max_pieces: usize,
    /// Draws characters. Without it, text appears as boxes.
    pub font: &'a dyn Fn(char, Font) -> Option<Outline>,
}
impl Default for LoadOptions<'_> {
    fn default() -> Self {
        LoadOptions { cancelled: &|| false, max_time: Duration::from_secs(30), max_pieces: 6_000_000, font: &|_, _| None }
    }
}

/// Set in `Segment::color`: a point, which is drawn as a dot.
pub const DOT: u32 = 1 << 16;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub a: [f32; 3],
    pub b: [f32; 3],
    /// Index into the palette, and flags.
    pub color: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: u32,
}

/// A drawing, ready to be shown. Positions are relative to `center`.
#[derive(Default)]
pub struct Model {
    pub segments: Vec<Segment>,
    pub vertices: Vec<Vertex>,
    /// Triangles: first `face_count` indices of shaded faces, then `fill_count`
    /// of flat areas below the lines, then text above them.
    pub indices: Vec<u32>,
    pub face_count: usize,
    pub fill_count: usize,
    pub palette: Vec<Paint>,
    pub center: [f64; 3],
    pub size: [f64; 3],
    pub unit: &'static str,
    /// Has depth, so it is worth to be turned.
    pub is_3d: bool,
    /// Objects of the drawing, with those in blocks counted once.
    pub object_count: usize,
    pub layer_count: usize,
    /// What the user should know: things that are not shown. Can be empty.
    pub note: String,
}
