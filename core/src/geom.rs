//! Vectors, transforms, and curves as points.

use std::f64::consts::{PI, TAU};

pub type Vec3 = [f64; 3];

/// Coordinates beyond this are damage, not a drawing.
pub const MAX_COORDINATE: f64 = 1e15;

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// a + b * s
pub fn add(a: Vec3, b: Vec3, s: f64) -> Vec3 {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
pub fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
pub fn distance(a: Vec3, b: Vec3) -> f64 {
    length(add(a, b, -1.0))
}
pub fn unit(a: Vec3) -> Option<Vec3> {
    let l = length(a);
    (l > 1e-300 && l.is_finite()).then(|| a.map(|c| c / l))
}
pub fn is_sane(p: Vec3) -> bool {
    p.iter().all(|c| c.abs() <= MAX_COORDINATE) // false for NaN
}

/// An affine transform: three columns and an offset.
#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
    pub offset: Vec3,
}

pub const IDENTITY: Transform = Transform { x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0], offset: [0.0; 3] };

impl Transform {
    pub fn vector(&self, v: Vec3) -> Vec3 {
        add(add(self.x.map(|c| c * v[0]), self.y, v[1]), self.z, v[2])
    }
    pub fn point(&self, p: Vec3) -> Vec3 {
        add(self.vector(p), self.offset, 1.0)
    }
    /// First `inner`, then `self`.
    pub fn then_inside(&self, inner: &Transform) -> Transform {
        Transform { x: self.vector(inner.x), y: self.vector(inner.y), z: self.vector(inner.z), offset: self.point(inner.offset) }
    }
    pub fn translation(offset: Vec3) -> Transform {
        Transform { offset, ..IDENTITY }
    }
    pub fn scale(s: Vec3) -> Transform {
        Transform { x: [s[0], 0.0, 0.0], y: [0.0, s[1], 0.0], z: [0.0, 0.0, s[2]], offset: [0.0; 3] }
    }
    pub fn turn(radians: f64) -> Transform {
        let (s, c) = radians.sin_cos();
        Transform { x: [c, s, 0.0], y: [-s, c, 0.0], ..IDENTITY }
    }
    /// The coordinate system of a flat object: AutoCAD's "arbitrary axis algorithm".
    pub fn object(normal: Vec3) -> Transform {
        if normal == [0.0, 0.0, 1.0] {
            return IDENTITY;
        }
        let Some(z) = unit(normal) else { return IDENTITY };
        let start = if z[0].abs() < 1.0 / 64.0 && z[1].abs() < 1.0 / 64.0 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let Some(x) = unit(cross(start, z)) else { return IDENTITY };
        Transform { x, y: cross(z, x), z, offset: [0.0; 3] }
    }
}

/// How finely curves are drawn: points on a full circle.
#[derive(Clone, Copy)]
pub struct Detail(pub usize);

impl Detail {
    pub fn steps(self, sweep: f64) -> usize {
        ((sweep.abs() / TAU * self.0 as f64).ceil() as usize).clamp(2, 4 * self.0.max(1))
    }
}

/// From `start` to `end` in radians, in either direction.
pub fn arc(center: Vec3, x_axis: Vec3, y_axis: Vec3, start: f64, end: f64, detail: Detail, out: &mut Vec<Vec3>) {
    let sweep = (end - start).clamp(-2.0 * TAU, 2.0 * TAU);
    let steps = detail.steps(sweep);
    for i in 0..=steps {
        let (s, c) = (start + sweep * i as f64 / steps as f64).sin_cos();
        out.push(add(add(center, x_axis, c), y_axis, s));
    }
}

/// An end angle that is not before the start angle, at most one turn later.
pub fn after(start: f64, end: f64) -> f64 {
    let sweep = (end - start).rem_euclid(TAU);
    if sweep < 1e-9 {
        start + TAU
    } else {
        start + sweep
    }
}

/// The points after `a` up to and including `b`, on the arc that `bulge` describes.
pub fn bulge(a: Vec3, b: Vec3, bulge: f64, detail: Detail, out: &mut Vec<Vec3>) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let chord = dx.hypot(dy);
    if bulge.abs() < 1e-9 || bulge.abs() > 1e9 || !(chord > 0.0) {
        out.push(b);
        return;
    }
    let sweep = 4.0 * bulge.atan();
    // From the middle of the chord to the center, along its left normal.
    let h = (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = [(a[0] + b[0]) / 2.0 - dy * h, (a[1] + b[1]) / 2.0 + dx * h, a[2]];
    let (rx, ry) = (a[0] - center[0], a[1] - center[1]);
    let steps = detail.steps(sweep);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let (s, c) = (sweep * t).sin_cos();
        out.push([center[0] + rx * c - ry * s, center[1] + rx * s + ry * c, a[2] + (b[2] - a[2]) * t]);
    }
    out.push(b);
}

pub struct Nurbs<'a> {
    pub degree: usize,
    pub knots: &'a [f64],
    pub points: &'a [Vec3],
    /// Empty: all are 1.
    pub weights: &'a [f64],
}

pub const MAX_DEGREE: usize = 25;

impl Nurbs<'_> {
    fn is_valid(&self) -> bool {
        let n = self.points.len();
        (1..=MAX_DEGREE).contains(&self.degree)
            && n > self.degree
            && self.knots.len() > n + self.degree
            && self.knots.windows(2).all(|k| k[0] <= k[1])
            && self.knots[n] > self.knots[self.degree]
    }

    /// Nothing when the curve is damaged.
    pub fn flatten(&self, detail: Detail, out: &mut Vec<Vec3>) -> bool {
        if !self.is_valid() {
            return false;
        }
        let (p, n) = (self.degree, self.points.len());
        let per_span = if p == 1 { 1 } else { (detail.0 / 12).clamp(4, 24) };
        let mut work = [[0.0; 4]; MAX_DEGREE + 1];
        for span in p..n {
            let (from, to) = (self.knots[span], self.knots[span + 1]);
            if !(to > from) {
                continue;
            }
            for i in usize::from(!out.is_empty())..=per_span {
                let u = from + (to - from) * i as f64 / per_span as f64;
                for (j, w) in work[..=p].iter_mut().enumerate() {
                    let k = span - p + j;
                    let weight = self.weights.get(k).copied().unwrap_or(1.0);
                    let [x, y, z] = self.points[k].map(|c| c * weight);
                    *w = [x, y, z, weight];
                }
                for r in 1..=p {
                    for j in (r..=p).rev() {
                        let k = span - p + j;
                        let width = self.knots[k + 1 + p - r] - self.knots[k];
                        let a = if width > 0.0 { (u - self.knots[k]) / width } else { 0.0 };
                        for c in 0..4 {
                            work[j][c] = work[j - 1][c] * (1.0 - a) + work[j][c] * a;
                        }
                    }
                }
                let [x, y, z, w] = work[p];
                let q = [x / w, y / w, z / w];
                if is_sane(q) {
                    out.push(q);
                }
            }
        }
        out.len() > 1
    }
}

/// A smooth curve through points (centripetal Catmull-Rom).
pub fn through(points: &[Vec3], closed: bool, detail: Detail, out: &mut Vec<Vec3>) {
    let n = points.len();
    if n < 3 {
        out.extend(points);
        return;
    }
    let at = |i: isize| -> Vec3 {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else if i < 0 {
            add(points[0], add(points[1], points[0], -1.0), -1.0)
        } else if i as usize >= n {
            add(points[n - 1], add(points[n - 2], points[n - 1], -1.0), -1.0)
        } else {
            points[i as usize]
        }
    };
    let steps = (detail.0 / 12).clamp(4, 24);
    out.push(points[0]);
    for i in 0..(if closed { n } else { n - 1 }) as isize {
        let p = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        let mut t = [0.0; 4];
        for k in 1..4 {
            t[k] = t[k - 1] + distance(p[k - 1], p[k]).sqrt().max(1e-12);
        }
        let mix = |a: Vec3, b: Vec3, ta: f64, tb: f64, u: f64| add(a.map(|c| c * (tb - u) / (tb - ta)), b, (u - ta) / (tb - ta));
        for s in 1..=steps {
            let u = t[1] + (t[2] - t[1]) * s as f64 / steps as f64;
            let a = [mix(p[0], p[1], t[0], t[1], u), mix(p[1], p[2], t[1], t[2], u), mix(p[2], p[3], t[2], t[3], u)];
            let b = [mix(a[0], a[1], t[0], t[2], u), mix(a[1], a[2], t[1], t[3], u)];
            out.push(mix(b[0], b[1], t[1], t[2], u));
        }
    }
}

pub fn radians(degrees: f64) -> f64 {
    (degrees % 360.0) * PI / 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bulge_of_one_is_a_half_circle() {
        let mut points = vec![[0.0; 3]];
        bulge([0.0; 3], [2.0, 0.0, 0.0], 1.0, Detail(64), &mut points);
        for p in &points {
            assert!((distance(*p, [1.0, 0.0, 0.0]) - 1.0).abs() < 1e-12);
        }
        // Positive: counterclockwise, so it runs below a chord toward +X.
        assert!(points[points.len() / 2][1] < -0.99);
    }

    #[test]
    fn a_rational_spline_draws_an_exact_circle() {
        let w = 0.5f64.sqrt();
        let points = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        let mut out = vec![];
        let curve = Nurbs { degree: 2, knots: &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0], points: &points, weights: &[1.0, w, 1.0] };
        assert!(curve.flatten(Detail(96), &mut out));
        assert!(out.iter().all(|p| (length(*p) - 1.0).abs() < 1e-12));
        assert_eq!((out[0], out[out.len() - 1]), (points[0], points[2]));
    }

    #[test]
    fn the_object_system_of_a_mirrored_object() {
        let t = Transform::object([0.0, 0.0, -1.0]);
        assert_eq!(t.point([3.0, 2.0, 1.0]), [-3.0, 2.0, -1.0]);
    }

    #[test]
    fn a_smooth_curve_hits_its_points() {
        let points = [[0.0; 3], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0], [5.0, 1.0, 0.0]];
        let mut out = vec![];
        through(&points, false, Detail(96), &mut out);
        for p in points {
            assert!(out.iter().any(|q| distance(p, *q) < 1e-9));
        }
    }
}
