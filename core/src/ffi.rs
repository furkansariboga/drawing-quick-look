//! The border to C: the interface in `include/drawing_core.h`. All `unsafe` code of the crate is here.
//!
//! Every function trusts its caller to follow the header: pointers are either
//! null or valid, and handles are not used after they were freed.

use crate::camera::{Camera, StandardView};
use crate::color;
use crate::model::{Error, LoadOptions, Model, Outline, Segment, Vertex};
use crate::text::{Family, Font};
use crate::{load, raster};
use std::ffi::{c_char, c_int, c_void, CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::time::Duration;

/// Runs `f`. A panic must not unwind into C.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

type Cancelled = Option<extern "C" fn(*mut c_void) -> bool>;
type GlyphSource = Option<extern "C" fn(u32, u32, *mut f32, usize, *mut f32) -> usize>;

/// Numbers per character: more than the most complicated ones need.
const GLYPH_SPACE: usize = 40_000;

fn outline(source: GlyphSource, space: &mut Vec<f32>, c: char, font: Font) -> Option<Outline> {
    let family = match font.family {
        Family::Sans => 0,
        Family::Thin => 1,
        Family::Serif => 2,
        Family::Mono => 3,
    };
    let style = family | u32::from(font.bold) << 8 | u32::from(font.italic) << 9;
    space.resize(GLYPH_SPACE, 0.0);
    let mut advance = 0.0;
    let n = source?(u32::from(c), style, space.as_mut_ptr(), space.len(), &mut advance);
    // Points, with a NaN after each contour.
    let mut result = Outline { advance, contours: vec![vec![]] };
    for p in space.get(..n)?.chunks_exact(2) {
        if p[0].is_nan() {
            result.contours.push(vec![]);
        } else if let Some(contour) = result.contours.last_mut() {
            contour.push([p[0], p[1]]);
        }
    }
    (advance > 0.0).then_some(result)
}

/// `DQLModel`
pub struct ModelHandle {
    model: Model,
    unit: CString,
    note: CString,
}

#[repr(C)]
pub struct ModelView {
    segments: *const Segment,
    segment_count: usize,
    vertices: *const Vertex,
    vertex_count: usize,
    indices: *const u32,
    index_count: usize,
    face_index_count: usize,
    fill_index_count: usize,
    palette_count: usize,
    size: [f64; 3],
    unit: *const c_char,
    note: *const c_char,
    object_count: usize,
    layer_count: usize,
    is_3d: bool,
}

#[no_mangle]
pub unsafe extern "C" fn dql_model_load(
    path: *const c_char,
    max_seconds: f64,
    glyphs: GlyphSource,
    cancelled: Cancelled,
    context: *mut c_void,
    out: *mut *mut ModelHandle,
    error: *mut c_char,
    error_size: usize,
) -> c_int {
    // SAFETY: the caller passes a C string and a place for the result.
    let path = Path::new(OsStr::from_bytes(unsafe { CStr::from_ptr(path) }.to_bytes()));
    unsafe { *out = std::ptr::null_mut() };
    let is_cancelled = || cancelled.is_some_and(|f| f(context));
    let space = std::cell::RefCell::new(vec![]);
    let font = |c: char, font: Font| outline(glyphs, &mut space.borrow_mut(), c, font);
    let max_time = Duration::try_from_secs_f64(max_seconds).unwrap_or(LoadOptions::default().max_time);
    let options = LoadOptions { cancelled: &is_cancelled, font: &font, max_time, ..LoadOptions::default() };
    match guard(Err("The file is damaged.".into()), || load(path, &options)) {
        Ok(model) => {
            let unit = CString::new(model.unit).unwrap_or_default();
            let note = CString::new(model.note.clone()).unwrap_or_default();
            unsafe { *out = Box::into_raw(Box::new(ModelHandle { model, unit, note })) };
            0
        }
        Err(e) => {
            if !error.is_null() && error_size > 0 {
                let message = e.to_string();
                let mut n = message.len().min(error_size - 1);
                while !message.is_char_boundary(n) {
                    n -= 1;
                }
                // SAFETY: n + 1 <= error_size.
                unsafe {
                    std::ptr::copy_nonoverlapping(message.as_ptr().cast(), error, n);
                    *error.add(n) = 0;
                }
            }
            if e == Error::Cancelled {
                2
            } else {
                1
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dql_model_view(model: *const ModelHandle, view: *mut ModelView) {
    let handle = unsafe { &*model };
    let m = &handle.model;
    let result = ModelView {
        segments: m.segments.as_ptr(),
        segment_count: m.segments.len(),
        vertices: m.vertices.as_ptr(),
        vertex_count: m.vertices.len(),
        indices: m.indices.as_ptr(),
        index_count: m.indices.len(),
        face_index_count: m.face_count,
        fill_index_count: m.fill_count,
        palette_count: m.palette.len(),
        size: m.size,
        unit: handle.unit.as_ptr(),
        note: handle.note.as_ptr(),
        object_count: m.object_count,
        layer_count: m.layer_count,
        is_3d: m.is_3d,
    };
    unsafe { view.write(result) };
}

/// Fills `count` * 4 bytes: RGBA.
#[no_mangle]
pub unsafe extern "C" fn dql_model_palette(model: *const ModelHandle, dark: bool, rgba: *mut u8, count: usize) {
    let palette = unsafe { &(*model).model.palette };
    let out = unsafe { std::slice::from_raw_parts_mut(rgba, count * 4) };
    for (o, p) in out.chunks_exact_mut(4).zip(palette) {
        let [r, g, b] = color::shown(*p, dark);
        o.copy_from_slice(&[r, g, b, 255]);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dql_background(dark: bool, rgb: *mut u8) {
    let c = if dark { color::DARK_BACKGROUND } else { color::LIGHT_BACKGROUND };
    unsafe { std::ptr::copy_nonoverlapping(c.as_ptr(), rgb, 3) };
}

#[no_mangle]
pub unsafe extern "C" fn dql_model_free(model: *mut ModelHandle) {
    if !model.is_null() {
        drop(unsafe { Box::from_raw(model) });
    }
}

#[no_mangle]
pub unsafe extern "C" fn dql_model_thumbnail(model: *const ModelHandle, width: u32, height: u32, pixels: *mut u8, size: usize) -> bool {
    let model = unsafe { &(*model).model };
    let out = unsafe { std::slice::from_raw_parts_mut(pixels, size) };
    guard(false, || {
        let image = raster::render(model, width, height, false);
        if image.len() != out.len() {
            return false;
        }
        out.copy_from_slice(&image);
        true
    })
}

/// `DQLCamera`
pub struct CameraHandle {
    camera: Camera,
    pivot: [f64; 3],
}

#[no_mangle]
pub extern "C" fn dql_camera_new() -> *mut CameraHandle {
    Box::into_raw(Box::new(CameraHandle { camera: Camera::default(), pivot: [0.0; 3] }))
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_free(camera: *mut CameraHandle) {
    if !camera.is_null() {
        drop(unsafe { Box::from_raw(camera) });
    }
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_set_model(camera: *mut CameraHandle, model: *const ModelHandle) {
    let (c, m) = unsafe { (&mut *camera, &(*model).model) };
    c.camera.set_model(m.size, m.is_3d);
    c.pivot = [0.0; 3];
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_set_viewport(camera: *mut CameraHandle, width: f64, height: f64) {
    unsafe { &mut *camera }.camera.set_viewport(width, height);
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_set_standard_view(camera: *mut CameraHandle, view: c_int) {
    let view = match view {
        1 => StandardView::Front,
        2 => StandardView::Back,
        3 => StandardView::Left,
        4 => StandardView::Right,
        5 => StandardView::Top,
        6 => StandardView::Bottom,
        _ => StandardView::Iso,
    };
    unsafe { &mut *camera }.camera.set_standard_view(view);
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_fit(camera: *mut CameraHandle) {
    unsafe { &mut *camera }.camera.fit();
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_begin_rotation(camera: *mut CameraHandle, model: *const ModelHandle, x: f64, y: f64) {
    let (c, m) = unsafe { (&mut *camera, &(*model).model) };
    c.pivot = guard([0.0; 3], || c.camera.pivot(m, x, y));
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_rotate(camera: *mut CameraHandle, dx: f64, dy: f64) {
    let c = unsafe { &mut *camera };
    c.camera.rotate(dx, dy, c.pivot);
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_roll(camera: *mut CameraHandle, radians: f64) {
    unsafe { &mut *camera }.camera.roll(radians);
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_pan(camera: *mut CameraHandle, dx: f64, dy: f64) {
    unsafe { &mut *camera }.camera.pan(dx, dy);
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_zoom(camera: *mut CameraHandle, factor: f64, x: f64, y: f64) {
    unsafe { &mut *camera }.camera.zoom(factor, x, y);
}

#[repr(C)]
pub struct CameraState {
    quaternion: [f64; 4],
    eye: [f64; 3],
    half_height: f64,
    near: f64,
    far: f64,
    radius: f64,
    magnification: f64,
}
#[no_mangle]
pub unsafe extern "C" fn dql_camera_state(camera: *const CameraHandle, state: *mut CameraState) {
    let c = &unsafe { &*camera }.camera;
    let result = CameraState {
        quaternion: c.quaternion(),
        eye: c.eye(),
        half_height: c.half_height(),
        near: c.near(),
        far: c.far(),
        radius: c.radius(),
        magnification: c.magnification(),
    };
    unsafe { state.write(result) };
}
