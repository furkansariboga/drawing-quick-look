//! The part of Drawing Quick Look that reads untrusted files and does the math.
//! `unsafe` is allowed only in `ffi`, at the border to C.
#![deny(unsafe_code)]
#![allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)] // math, and NaN

pub mod camera;
pub mod color;
mod document;
mod dos;
mod draw;
#[allow(unsafe_code)]
mod ffi;
mod fill;
mod geom;
mod layout;
mod load;
mod model;
pub mod raster;
mod tags;
mod text;

pub use load::{load, load_bytes};
pub use model::{Error, LoadOptions, Model, Outline, Result, Segment, Vertex, DOT};
pub use text::{Family, Font};
