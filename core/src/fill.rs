//! Areas: triangles for filled ones, and lines for hatch patterns.

use crate::document::PatternLine;
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{FillGeometryBuilder, FillOptions, FillRule, FillTessellator, FillVertex, GeometryBuilder, GeometryBuilderError, VertexId};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

pub type Point = [f64; 2];

const MAX_CORNERS: usize = 300_000;
const EXTENT: f64 = 1000.0;

#[derive(Default)]
pub struct Triangles {
    pub vertices: Vec<Point>,
    pub indices: Vec<u32>,
}

/// Longer than any sensible area takes.
const MAX_TIME: Duration = Duration::from_secs(3);

/// Collects the triangles, and gives up on outlines that cross themselves far too often.
struct Output {
    vertices: Vec<[f32; 2]>,
    indices: Vec<u32>,
    max_vertices: usize,
    start: Instant,
}
impl GeometryBuilder for Output {
    fn add_triangle(&mut self, a: VertexId, b: VertexId, c: VertexId) {
        self.indices.extend([a.0, b.0, c.0]);
    }
}
impl FillGeometryBuilder for Output {
    fn add_fill_vertex(&mut self, v: FillVertex) -> Result<VertexId, GeometryBuilderError> {
        let n = self.vertices.len();
        if n >= self.max_vertices || (n % 256 == 255 && self.start.elapsed() > MAX_TIME) {
            return Err(GeometryBuilderError::TooManyVertices);
        }
        self.vertices.push(v.position().to_array());
        Ok(VertexId(n as u32))
    }
}

/// `overlaps`: contours in the same direction add up, as in fonts. Otherwise
/// every contour inside of another one is a hole.
pub fn triangulate(contours: &[Vec<Point>], overlaps: bool) -> Option<Triangles> {
    let corners = contours.iter().map(Vec::len).sum::<usize>();
    if !(3..=MAX_CORNERS).contains(&corners) {
        return None;
    }
    // The tessellator works with small numbers of single precision.
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in contours.iter().flatten() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if !(size > 0.0 && size.is_finite()) {
        return None;
    }
    let scale = EXTENT / size;
    let small = |p: &Point| point(((p[0] - lo[0]) * scale) as f32, ((p[1] - lo[1]) * scale) as f32);
    let mut path = Path::builder();
    for contour in contours.iter().filter(|c| c.len() > 2) {
        path.begin(small(&contour[0]));
        for p in &contour[1..] {
            path.line_to(small(p));
        }
        path.end(true);
    }
    let path = path.build();
    let rule = if overlaps { FillRule::NonZero } else { FillRule::EvenOdd };
    let mut out = Output { vertices: vec![], indices: vec![], max_vertices: corners * 8 + 1000, start: Instant::now() };
    // The library should not panic. If it does, the area is left out.
    let done = catch_unwind(AssertUnwindSafe(|| {
        FillTessellator::new()
            .tessellate_path(&path, &FillOptions::default().with_fill_rule(rule), &mut out)
            .is_ok()
    }));
    if !done.unwrap_or(false) || out.indices.iter().any(|&i| i as usize >= out.vertices.len()) {
        return None;
    }
    let vertices = out.vertices.iter().map(|p| [lo[0] + f64::from(p[0]) / scale, lo[1] + f64::from(p[1]) / scale]).collect();
    Some(Triangles { vertices, indices: out.indices })
}

/// Whether every corner of `a` is inside of `b`.
pub fn is_inside(a: &[Point], b: &[Point]) -> bool {
    a.iter().all(|p| {
        let crosses = |(q, r): (&Point, &Point)| (q[1] > p[1]) != (r[1] > p[1]) && p[0] < q[0] + (r[0] - q[0]) * (p[1] - q[1]) / (r[1] - q[1]);
        b.iter().zip(b.iter().cycle().skip(1)).filter(|e| crosses(*e)).count() % 2 == 1
    })
}

const MAX_CROSSINGS: f64 = 100_000.0;
const MAX_DASHES: f64 = 100_000.0;
/// Real patterns have a handful.
const MAX_DASHES_PER_PERIOD: usize = 64;

/// Cuts the lines of a pattern at the contours.
pub fn pattern(contours: &[Vec<Point>], line: &PatternLine, out: &mut Vec<(Point, Point)>) {
    let (s, c) = (line.angle % 360.0).to_radians().sin_cos();
    let across = |p: Point| -s * p[0] + c * p[1];
    let along = |p: Point| c * p[0] + s * p[1];
    let spacing = across(line.offset);
    if !(spacing.abs() > 1e-12) {
        return;
    }
    let edges = || contours.iter().filter(|c| c.len() > 2).flat_map(|c| c.iter().zip(c.iter().cycle().skip(1)).take(c.len()));
    let row = |p: &Point| across([p[0] - line.base[0], p[1] - line.base[1]]) / spacing;
    // A pattern that is too fine to be seen gets fewer lines.
    let expected: f64 = edges().map(|(a, b)| (row(a) - row(b)).abs()).sum();
    if !expected.is_finite() {
        return;
    }
    let step = (expected / MAX_CROSSINGS).ceil().max(1.0);
    let mut crossings: Vec<(f64, f64)> = vec![];
    for (a, b) in edges() {
        let (ra, rb) = (row(a) / step, row(b) / step);
        // Half open, so that a line through a corner counts it once.
        let (lo, hi) = (ra.min(rb).ceil(), ra.max(rb).ceil());
        let mut r = lo;
        while r < hi {
            let t = (r - ra) / (rb - ra);
            crossings.push((r * step, along([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])));
            r += 1.0;
        }
    }
    crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let period: f64 = line.dashes.iter().map(|d| d.abs()).sum();
    let total: f64 = crossings.chunks_exact(2).map(|w| w[1].1 - w[0].1).sum();
    let dashed = period > 0.0 && line.dashes.len() <= MAX_DASHES_PER_PERIOD && total / period * (line.dashes.len() as f64) < MAX_DASHES;
    for pair in crossings.chunks_exact(2) {
        let (row, from, to) = (pair[0].0, pair[0].1, pair[1].1);
        if pair[1].0 != row {
            continue;
        }
        let origin = [line.base[0] + line.offset[0] * row, line.base[1] + line.offset[1] * row];
        let start = along(origin);
        let at = |t: f64| [origin[0] + c * (t - start), origin[1] + s * (t - start)];
        if !dashed {
            out.push((at(from), at(to)));
            continue;
        }
        let mut t = start + ((from - start) / period).floor() * period;
        while t < to {
            let before = t;
            for d in &line.dashes {
                let end = t + d.abs();
                if *d >= 0.0 && end >= from && t <= to {
                    out.push((at(t.max(from)), at(end.min(to))));
                }
                t = end;
            }
            if !(t > before) {
                break; // too small to make a difference at this place
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(lo: f64, hi: f64) -> Vec<Point> {
        vec![[lo, lo], [hi, lo], [hi, hi], [lo, hi]]
    }
    fn area(t: &Triangles) -> f64 {
        let p = |i: u32| t.vertices[i as usize];
        t.indices
            .chunks_exact(3)
            .map(|t| {
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
            })
            .sum()
    }

    #[test]
    fn holes_stay_empty_far_from_the_origin() {
        let o = 4.0e6;
        let t = triangulate(&[square(o, o + 10.0), square(o + 2.0, o + 4.0)], false).unwrap();
        assert!((area(&t) - 96.0).abs() < 1e-2);
        let t = triangulate(&[square(0.0, 10.0), square(2.0, 4.0)], true).unwrap();
        assert!((area(&t) - 100.0).abs() < 1e-2);
    }

    #[test]
    fn a_crossing_outline() {
        let t = triangulate(&[vec![[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]]], false).unwrap();
        assert!((area(&t) - 2.0).abs() < 1e-2);
    }

    #[test]
    fn pattern_lines_stop_at_holes() {
        let line = PatternLine { angle: 0.0, base: [0.0, 0.5], offset: [0.0, 1.0], dashes: vec![] };
        let mut out = vec![];
        pattern(&[square(0.0, 10.0), square(2.0, 4.0)], &line, &mut out);
        assert_eq!(out.len(), 12);
        let total: f64 = out.iter().map(|(a, b)| b[0] - a[0]).sum();
        assert!((total - 96.0).abs() < 1e-9);
        // Dashes of 1, gaps of 1: half of it.
        out.clear();
        pattern(&[square(0.0, 10.0)], &PatternLine { dashes: vec![1.0, -1.0], ..line }, &mut out);
        let total: f64 = out.iter().map(|(a, b)| b[0] - a[0]).sum();
        assert!((total - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_far_too_fine_pattern() {
        let line = PatternLine { angle: 45.0, base: [0.0; 2], offset: [1e-9, 1e-9], dashes: vec![1e-12, -1e-12] };
        let mut out = vec![];
        pattern(&[square(0.0, 10.0)], &line, &mut out);
        assert!(out.len() <= 200_000);
        pattern(&[square(0.0, 10.0)], &PatternLine { offset: [0.0, 1.0], angle: 0.0, ..line }, &mut out);
        assert!(out.len() <= 400_000);
    }
}
