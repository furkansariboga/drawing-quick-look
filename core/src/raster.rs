//! Draws a still picture without a GPU: for thumbnails, and for tests.

use crate::camera::Camera;
use crate::color;
use crate::model::{Model, DOT};
use std::time::{Duration, Instant};

const MAX_SIZE: u32 = 2048;
/// After this time, the picture stays as it is.
const MAX_TIME: Duration = Duration::from_secs(6);

struct Canvas {
    width: usize,
    height: usize,
    color: Vec<[u8; 3]>,
    /// Empty for flat drawings, where the order decides.
    depth: Vec<f32>,
    /// Pixels since the clock was last looked at.
    work: usize,
    start: Instant,
    late: bool,
}

/// x and y in pixels, and the depth toward the viewer.
type Point = [f64; 3];

impl Canvas {
    fn is_late(&mut self, pixels: usize) -> bool {
        self.work += pixels;
        if self.work > 5_000_000 {
            self.work = 0;
            self.late |= self.start.elapsed() > MAX_TIME;
        }
        self.late
    }

    fn dot(&mut self, x: usize, y: usize, z: f64, color: [u8; 3]) {
        let i = y * self.width + x;
        if let Some(depth) = self.depth.get_mut(i) {
            if z as f32 <= *depth {
                return;
            }
            *depth = z as f32;
        }
        self.color[i] = color;
    }

    fn triangle(&mut self, p: [Point; 3], bias: f64, color: [u8; 3]) {
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area == 0.0 || !area.is_finite() {
            return;
        }
        // Float to integer casts saturate, so this can't leave the canvas.
        let range = |k: usize, size: usize| {
            let lo = p.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min).floor() as usize;
            let hi = p.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max).ceil() as usize;
            lo..hi.min(size)
        };
        let columns = range(0, self.width);
        if self.is_late(columns.len() * range(1, self.height).len() + 50) {
            return;
        }
        for y in range(1, self.height) {
            let py = y as f64 + 0.5;
            // The part of the row inside of all three sides.
            let (mut lo, mut hi) = (columns.start as f64, columns.end as f64);
            for (a, b) in [(p[1], p[2]), (p[2], p[0]), (p[0], p[1])] {
                let slope = (a[1] - b[1]) / area;
                let start = (a[0] * (b[1] - py) - b[0] * (a[1] - py)) / area; // at x = 0
                if slope > 0.0 {
                    lo = lo.max(-start / slope - 0.5);
                } else if slope < 0.0 {
                    hi = hi.min(-start / slope - 0.5);
                } else if start < 0.0 {
                    hi = lo;
                }
            }
            for x in lo.ceil() as usize..(hi.ceil() as usize).min(columns.end) {
                let px = x as f64 + 0.5;
                let w0 = ((p[1][0] - px) * (p[2][1] - py) - (p[2][0] - px) * (p[1][1] - py)) / area;
                let w1 = ((p[2][0] - px) * (p[0][1] - py) - (p[0][0] - px) * (p[2][1] - py)) / area;
                let z = w0 * p[0][2] + w1 * p[1][2] + (1.0 - w0 - w1) * p[2][2];
                self.dot(x, y, z + bias, color);
            }
        }
    }

    fn line(&mut self, a: Point, b: Point, width: f64, bias: f64, color: [u8; 3]) {
        // Only the part near the canvas.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (k, size) in [(0, self.width as f64), (1, self.height as f64)] {
            let d = b[k] - a[k];
            let (lo, hi) = (-width - a[k], size + width - a[k]);
            if d == 0.0 {
                if lo > 0.0 || hi < 0.0 {
                    return;
                }
                continue;
            }
            from = from.max((lo / d).min(hi / d));
            to = to.min((lo / d).max(hi / d));
        }
        if !(from <= to) {
            return;
        }
        let steps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()) * (to - from)).ceil().clamp(1.0, 20_000.0);
        let half = width / 2.0;
        if self.is_late(steps as usize * (width * width).ceil() as usize + 50) {
            return;
        }
        for s in 0..=steps as usize {
            let t = from + (to - from) * s as f64 / steps;
            let [x, y, z] = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            let range = |c: f64, size: usize| (c - half).round().max(0.0) as usize..((c + half).round().max(0.0) as usize).min(size);
            for y in range(y, self.height) {
                for x in range(x, self.width) {
                    self.dot(x, y, z + bias, color);
                }
            }
        }
    }
}

/// RGBA on the background, top row first. The size is limited to 2048 x 2048.
pub fn render(model: &Model, width: u32, height: u32, dark: bool) -> Vec<u8> {
    let (out_width, out_height) = (width.clamp(1, MAX_SIZE) as usize, height.clamp(1, MAX_SIZE) as usize);
    // Pixels per output pixel, in each direction.
    let scale = if out_width.max(out_height) > 600 { 2 } else { 4 };
    let (w, h) = (out_width * scale, out_height * scale);
    let background = if dark { color::DARK_BACKGROUND } else { color::LIGHT_BACKGROUND };
    let depth = if model.is_3d { vec![f32::NEG_INFINITY; w * h] } else { vec![] };
    let mut canvas = Canvas { width: w, height: h, color: vec![background; w * h], depth, work: 0, start: Instant::now(), late: false };
    let palette: Vec<[u8; 3]> = model.palette.iter().map(|p| color::shown(*p, dark)).collect();
    let paint = |c: u32| palette.get((c & 0xFFFF) as usize).copied().unwrap_or([128; 3]);

    let mut camera = Camera::default();
    camera.set_model(model.size, model.is_3d);
    camera.set_viewport(w as f64, h as f64);
    let axes = [camera.right(), camera.up(), camera.back()];
    let turn = |v: [f64; 3]| axes.map(|a| (0..3).map(|k| a[k] * v[k]).sum::<f64>());
    let zoom = camera.points_per_unit();
    let place = |p: [f32; 3]| {
        let [x, y, z] = turn(p.map(f64::from));
        [w as f64 / 2.0 + x * zoom, h as f64 / 2.0 - y * zoom, z]
    };
    let lift = camera.radius() * 0.004;
    let line_width = (out_width.max(out_height) as f64 / 256.0).clamp(0.75, 1.6) * scale as f64;

    let triangles = |canvas: &mut Canvas, indices: &[u32], shaded: bool, bias: f64| {
        for t in indices.chunks_exact(3) {
            let v = [t[0], t[1], t[2]].map(|i| model.vertices[i as usize]);
            let p = v.map(|v| place(v.position));
            let mut color = paint(v[0].color);
            if shaded {
                let q = v.map(|v| turn(v.position.map(f64::from)));
                let (a, b) = (crate::geom::add(q[1], q[0], -1.0), crate::geom::add(q[2], q[0], -1.0));
                let n = crate::geom::unit(crate::geom::cross(a, b)).unwrap_or([0.0, 0.0, 1.0]);
                let n = if n[2] < 0.0 { n.map(|c| -c) } else { n };
                let light = 0.45 + 0.6 * (-0.35 * n[0] + 0.5 * n[1] + 0.79 * n[2]).clamp(0.0, 1.0);
                color = color.map(|c| (f64::from(c) * light) as u8);
            }
            canvas.triangle(p, bias, color);
        }
    };
    let (faces, rest) = model.indices.split_at(model.face_count);
    let (fills, texts) = rest.split_at(model.fill_count);
    triangles(&mut canvas, faces, true, 0.0);
    triangles(&mut canvas, fills, false, lift * 0.5);
    for s in &model.segments {
        let width = if s.color & DOT != 0 { line_width * 2.5 } else { line_width };
        canvas.line(place(s.a), place(s.b), width, lift, paint(s.color));
    }
    triangles(&mut canvas, texts, false, lift);

    let mut pixels = Vec::with_capacity(out_width * out_height * 4);
    let samples = (scale * scale) as u32;
    for y in 0..out_height {
        for x in 0..out_width {
            let mut sum = [0u32; 3];
            for j in 0..scale {
                let start = (y * scale + j) * w + x * scale;
                for p in &canvas.color[start..start + scale] {
                    for k in 0..3 {
                        sum[k] += u32::from(p[k]);
                    }
                }
            }
            pixels.extend(sum.map(|s| (s / samples) as u8));
            pixels.push(255);
        }
    }
    pixels
}
