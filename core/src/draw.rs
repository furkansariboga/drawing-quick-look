//! Turns the objects of a drawing into lines and triangles.

use crate::color::{self, Paint};
use crate::document::{Block, Color, Document, Edge, Entity, Hatch, Insert, Kind, Linetype, MText, Mesh, MultiLeader, Path, PathVertex, PlainDimension, Spline, Style, Text};
use crate::fill;
use crate::geom::{self, add, cross, distance, dot, unit, Detail, Nurbs, Transform, Vec3};
use crate::layout::{lay_out, Glyphs, Laid, Paragraphs};
use crate::model::{Error, LoadOptions, Model, Result, Segment, Vertex, DOT};
use crate::text::{self, Font, Format, TextColor};
use std::collections::HashMap;
use std::time::Instant;

const MAX_DEPTH: usize = 24;
/// Objects, including repeated ones that draw nothing.
const MAX_VISITS: usize = 30_000_000;
const MAX_DASHES_PER_PATH: f64 = 5_000.0;
/// How often areas may cover the whole drawing.
const MAX_OVERDRAW: f64 = 300.0;
/// Meshes with more faces show only the edges between faces that differ in direction.
const MAX_FACES_WITH_ALL_EDGES: usize = 2_000;

/// What objects inside of a block take from the place where it is inserted.
#[derive(Clone, Copy)]
struct Context<'d> {
    transform: Transform,
    layer: Option<u32>,
    color: Color,
    linetype: Option<&'d [f64]>,
    depth: usize,
}

#[derive(Clone, Copy)]
struct Look<'d> {
    color: Color,
    line: u32,
    dashes: &'d [f64],
    dash_scale: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Face,
    Fill,
    Text,
}

struct Drawer<'d> {
    document: &'d Document,
    options: &'d LoadOptions<'d>,
    start: Instant,
    glyphs: Glyphs<'d>,
    detail: Detail,
    segments: Vec<Segment>,
    /// Of faces. Their color depends on whether the faces are shown.
    edges: Vec<Segment>,
    vertices: Vec<Vertex>,
    indices: [Vec<u32>; 3],
    palette: Vec<Paint>,
    palette_index: HashMap<Paint, u32>,
    endless: Vec<(Vec3, Vec3, bool, u32)>,
    origin: Option<Vec3>,
    low: Vec3,
    high: Vec3,
    visits: usize,
    damaged: usize,
    missing_blocks: usize,
    too_large: bool,
    stopped: bool,
    cancelled: bool,
    points: Vec<Vec3>,
}

/// Curves in a block, with those of the blocks inside of it.
fn count_curves<'d>(d: &'d Document, entities: &'d [Entity], known: &mut HashMap<&'d str, f64>, depth: usize) -> f64 {
    let mut sum = 0.0;
    for e in entities {
        sum += match &e.kind {
            Kind::Arc(_) | Kind::Ellipse(_) => 1.0,
            Kind::Spline(s) => (s.control.len().max(s.fit.len()) as f64 / 8.0).max(1.0),
            Kind::Path(p) => p.vertices.iter().filter(|v| v.bulge != 0.0).count() as f64 / 3.0,
            Kind::Insert(i) if depth < MAX_DEPTH => {
                let Some((name, block)) = d.blocks.get_key_value(&i.block) else { continue };
                let inner = match known.get(&name[..]) {
                    Some(n) => *n,
                    None => {
                        known.insert(name, 0.0); // for blocks that contain themselves
                        let n = count_curves(d, &block.entities, known, depth + 1);
                        known.insert(name, n);
                        n
                    }
                };
                inner * i.columns as f64 * i.rows as f64
            }
            _ => 0.0,
        };
    }
    sum
}

pub fn draw(document: &Document, options: &LoadOptions, start: Instant) -> Result<Model> {
    let space = if document.model_space.is_empty() { &document.paper_space } else { &document.model_space };
    let curves = count_curves(document, space, &mut HashMap::new(), 0);
    let detail = match curves {
        c if c < 1_000.0 => 720,
        c if c < 5_000.0 => 360,
        c if c < 20_000.0 => 180,
        c if c < 60_000.0 => 72,
        _ => 36,
    };
    let mut drawer = Drawer {
        document,
        options,
        start,
        glyphs: Glyphs::new(options.font),
        detail: Detail(detail),
        segments: vec![],
        edges: vec![],
        vertices: vec![],
        indices: [vec![], vec![], vec![]],
        palette: vec![],
        palette_index: HashMap::new(),
        endless: vec![],
        origin: None,
        low: [f64::INFINITY; 3],
        high: [f64::NEG_INFINITY; 3],
        visits: 0,
        damaged: 0,
        missing_blocks: 0,
        too_large: false,
        stopped: false,
        cancelled: false,
        points: vec![],
    };
    drawer.space(space);
    if drawer.is_empty() && !document.model_space.is_empty() {
        drawer.space(&document.paper_space);
    }
    drawer.finish(space.len())
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl<'d> Drawer<'d> {
    fn space(&mut self, entities: &'d [Entity]) {
        let context = Context { transform: geom::IDENTITY, layer: None, color: Color::Aci(7), linetype: None, depth: 0 };
        for e in entities {
            self.entity(e, &context);
        }
    }

    fn is_empty(&self) -> bool {
        self.segments.is_empty() && self.edges.is_empty() && self.vertices.is_empty() && self.endless.is_empty()
    }

    fn finish(mut self, object_count: usize) -> Result<Model> {
        if self.cancelled {
            return Err(Error::Cancelled);
        }
        if self.is_empty() {
            let note = self.note();
            let text = if note.is_empty() { "This drawing is empty.".into() } else { format!("There is nothing to show in this drawing. {note}") };
            return Err(Error::Message(text.into()));
        }
        if self.origin.is_none() {
            // Only lines without an end: show the part around their start.
            for i in 0..self.endless.len() {
                let p = self.endless[i].0;
                self.stretch(p);
            }
        }
        let origin = self.origin.unwrap_or_default();
        let size = [0, 1, 2].map(|k| self.high[k] - self.low[k]);
        let center = [0, 1, 2].map(|k| self.low[k] + size[k] / 2.0);
        let reach = geom::length(size).max(if self.segments.is_empty() && self.edges.is_empty() { 1.0 } else { 0.0 });
        for (p, direction, both, color) in std::mem::take(&mut self.endless) {
            let Some(v) = unit(direction) else { continue };
            // The part inside of a ball around the drawing.
            let to_center = add(center, p, -1.0);
            let middle = dot(to_center, v);
            let off = distance(center, add(p, v, middle));
            if off >= reach {
                continue;
            }
            let half = (reach * reach - off * off).sqrt();
            let from = if both { middle - half } else { (middle - half).max(0.0) };
            if from < middle + half {
                let place = |t: f64| [0, 1, 2].map(|k| (p[k] + v[k] * t - origin[k]) as f32);
                self.segments.push(Segment { a: place(from), b: place(middle + half), color });
            }
        }
        let is_3d = size[2] > size[0].max(size[1]) * 1e-4;
        self.limit_overdraw(size);
        let [mut faces, mut fills, texts] = std::mem::take(&mut self.indices);
        if !is_3d && fills.is_empty() && texts.is_empty() && self.segments.is_empty() && self.edges.is_empty() {
            std::mem::swap(&mut faces, &mut fills); // there is nothing else to see
        }
        let mut indices = if is_3d { faces } else { vec![] };
        let face_count = indices.len();
        let mut edges = std::mem::take(&mut self.edges);
        if face_count > 0 {
            let edge = self.paint(Paint::Edge);
            edges.iter_mut().for_each(|e| e.color = edge);
        }
        self.segments.append(&mut edges);
        let fill_count = fills.len();
        indices.extend(fills);
        indices.extend(texts);
        let shift = [0, 1, 2].map(|k| (origin[k] - center[k]) as f32);
        let moved = |p: [f32; 3]| [0, 1, 2].map(|k| p[k] + shift[k]);
        for s in &mut self.segments {
            (s.a, s.b) = (moved(s.a), moved(s.b));
        }
        for v in &mut self.vertices {
            v.position = moved(v.position);
        }
        let note = self.note();
        Ok(Model {
            segments: self.segments,
            vertices: self.vertices,
            indices,
            face_count,
            fill_count,
            palette: self.palette,
            center,
            size,
            unit: self.document.unit,
            is_3d,
            object_count,
            layer_count: self.document.layers.len(),
            note,
        })
    }

    /// Thousands of areas on top of each other would keep the graphics chip busy for minutes.
    fn limit_overdraw(&mut self, size: Vec3) {
        let whole = (size[0] * size[1]).max(size[1] * size[2]).max(size[2] * size[0]);
        if !(whole > 0.0) {
            return;
        }
        let mut left = whole * MAX_OVERDRAW;
        for list in &mut self.indices {
            let position = |i: u32| self.vertices[i as usize].position.map(f64::from);
            let mut keep = 0;
            for t in list.chunks_exact(3) {
                let a = position(t[0]);
                left -= geom::length(cross(add(position(t[1]), a, -1.0), add(position(t[2]), a, -1.0))) / 2.0;
                if left < 0.0 {
                    break;
                }
                keep += 3;
            }
            if keep < list.len() {
                list.truncate(keep);
                self.too_large = true;
            }
        }
    }

    fn note(&self) -> String {
        let d = self.document;
        let mut parts = vec![];
        let mut missing: Vec<String> = d.unsupported.iter().map(|(name, n)| format!("{n} × {name}")).collect();
        if self.missing_blocks > 0 {
            missing.push(format!("{} × missing block", self.missing_blocks));
        }
        if !missing.is_empty() {
            parts.push(format!("Not shown: {}.", missing.join(", ")));
        }
        let damaged = d.damaged_objects + self.damaged;
        if damaged > 0 {
            parts.push(format!("Left out: {}.", counted(damaged, "damaged object", "damaged objects")));
        }
        if d.incomplete && !d.out_of_time {
            parts.push("The end of the file is missing or damaged.".into());
        }
        if self.too_large || self.stopped || d.out_of_time {
            parts.push("This drawing is very large: only a part of it is shown.".into());
        }
        parts.join(" ")
    }

    /// Whether to give up. Called for every object, also inside of blocks.
    fn stop(&mut self) -> bool {
        self.visits += 1;
        if self.visits.is_multiple_of(1024) {
            self.check_time();
        }
        if self.pieces() >= self.options.max_pieces {
            self.too_large = true;
        }
        self.stopped || self.too_large
    }
    fn check_time(&mut self) {
        if (self.options.cancelled)() {
            self.cancelled = true;
            self.stopped = true;
        }
        if self.start.elapsed() > self.options.max_time || self.visits > MAX_VISITS {
            self.stopped = true;
        }
    }
    fn pieces(&self) -> usize {
        self.segments.len() + self.edges.len() + self.indices.iter().map(Vec::len).sum::<usize>() / 3
    }

    fn paint(&mut self, paint: Paint) -> u32 {
        if let Some(&i) = self.palette_index.get(&paint) {
            return i;
        }
        if self.palette.len() >= 65_000 {
            return 0;
        }
        self.palette.push(paint);
        self.palette_index.insert(paint, self.palette.len() as u32 - 1);
        self.palette.len() as u32 - 1
    }
    fn line_paint(&mut self, c: Color) -> u32 {
        self.paint(match c {
            Color::Aci(7) | Color::ByLayer | Color::ByBlock => Paint::Foreground,
            Color::Aci(i) => Paint::Line(color::aci(i)),
            Color::Rgb(c) => Paint::Line(c),
        })
    }
    fn face_paint(&mut self, c: Color) -> u32 {
        self.paint(match c {
            Color::Aci(7) | Color::ByLayer | Color::ByBlock => Paint::Material,
            Color::Aci(i) => Paint::Face(color::aci(i)),
            Color::Rgb(c) => Paint::Face(c),
        })
    }
    fn fill_paint(&mut self, c: Color) -> u32 {
        self.paint(match c {
            Color::Aci(7) | Color::ByLayer | Color::ByBlock => Paint::Foreground,
            Color::Aci(i) => Paint::Fill(color::aci(i)),
            Color::Rgb(c) => Paint::Fill(c),
        })
    }

    // Output. Points are in world coordinates.

    fn stretch(&mut self, p: Vec3) -> [f32; 3] {
        let origin = *self.origin.get_or_insert(p);
        for k in 0..3 {
            self.low[k] = self.low[k].min(p[k]);
            self.high[k] = self.high[k].max(p[k]);
        }
        [0, 1, 2].map(|k| (p[k] - origin[k]) as f32)
    }
    fn segment(&mut self, a: Vec3, b: Vec3, color: u32) {
        if geom::is_sane(a) && geom::is_sane(b) && self.segments.len() < self.options.max_pieces {
            let (a, b) = (self.stretch(a), self.stretch(b));
            self.segments.push(Segment { a, b, color });
        }
    }
    fn edge(&mut self, a: Vec3, b: Vec3, color: u32) {
        if geom::is_sane(a) && geom::is_sane(b) && self.edges.len() < self.options.max_pieces {
            let (a, b) = (self.stretch(a), self.stretch(b));
            self.edges.push(Segment { a, b, color });
        }
    }
    fn polygon(&mut self, corners: &[Vec3], layer: Layer, color: u32) {
        if corners.len() < 3 || !corners.iter().all(|p| geom::is_sane(*p)) || self.vertices.len() > self.options.max_pieces * 3 {
            return;
        }
        let first = self.vertices.len() as u32;
        for p in corners {
            let position = self.stretch(*p);
            self.vertices.push(Vertex { position, color });
        }
        for i in 1..corners.len() as u32 - 1 {
            self.indices[layer as usize].extend([first, first + i, first + i + 1]);
        }
    }
    fn triangles(&mut self, area: &fill::Triangles, place: impl Fn([f64; 2]) -> Vec3, layer: Layer, color: u32) {
        let first = self.vertices.len() as u32;
        if self.vertices.len() + area.vertices.len() > self.options.max_pieces * 3 || !area.vertices.iter().all(|p| geom::is_sane(place(*p))) {
            return;
        }
        for p in &area.vertices {
            let position = self.stretch(place(*p));
            self.vertices.push(Vertex { position, color });
        }
        self.indices[layer as usize].extend(area.indices.iter().map(|i| first + i));
    }

    /// A line through points in world coordinates, with its line type.
    fn stroke(&mut self, points: &[Vec3], look: &Look) {
        let period = look.dashes.iter().map(|d| d.abs()).sum::<f64>() * look.dash_scale;
        let length: f64 = points.windows(2).map(|w| distance(w[0], w[1])).sum();
        // Like other programs: no gaps in what is shorter than one period.
        let dashed = period > 0.0 && length > period && length / period * (look.dashes.len() as f64) < MAX_DASHES_PER_PATH
            // Rather all lines without gaps than only a part of them.
            && self.segments.len() < self.options.max_pieces / 2;
        if !dashed || look.dashes.iter().all(|d| *d >= 0.0) {
            for w in points.windows(2) {
                self.segment(w[0], w[1], look.line);
            }
            return;
        }
        let size = |i: usize| look.dashes[i].abs() * look.dash_scale;
        let (mut index, mut left) = (0, size(0));
        for w in points.windows(2) {
            let total = distance(w[0], w[1]);
            let mut done = 0.0;
            while done < total {
                // Dots, and dashes that ended exactly at a corner.
                let mut turns = 0;
                while left <= 0.0 && turns <= look.dashes.len() {
                    index = (index + 1) % look.dashes.len();
                    left = size(index);
                    turns += 1;
                    if left == 0.0 && look.dashes[index] >= 0.0 {
                        let p = add(w[0], add(w[1], w[0], -1.0), done / total);
                        self.segment(p, p, look.line);
                    }
                }
                let step = left.min(total - done);
                if !(done + step > done) {
                    break;
                }
                if look.dashes[index] >= 0.0 {
                    let v = add(w[1], w[0], -1.0);
                    self.segment(add(w[0], v, done / total), add(w[0], v, (done + step) / total), look.line);
                }
                done += step;
                left -= step;
            }
        }
    }

    /// A line in the coordinates of `t`. With a thickness, it becomes a wall.
    fn curve(&mut self, points: &[Vec3], t: &Transform, thickness: f64, look: &Look) {
        let mut placed: Vec<Vec3> = points.iter().map(|p| t.point(*p)).collect();
        self.stroke(&placed, look);
        if thickness == 0.0 {
            return;
        }
        let up = t.vector([0.0, 0.0, thickness]);
        let color = self.face_paint(look.color);
        for w in placed.windows(2) {
            self.polygon(&[w[0], w[1], add(w[1], up, 1.0), add(w[0], up, 1.0)], Layer::Face, color);
        }
        for (i, p) in placed.iter().enumerate() {
            let corner = i == 0 || i + 1 == placed.len() || {
                let a = unit(add(*p, placed[i - 1], -1.0));
                let b = unit(add(placed[i + 1], *p, -1.0));
                a.zip(b).is_some_and(|(a, b)| dot(a, b) < 0.94)
            };
            if corner {
                self.segment(*p, add(*p, up, 1.0), look.line);
            }
        }
        placed.iter_mut().for_each(|p| *p = add(*p, up, 1.0));
        self.stroke(&placed, look);
    }

    // Objects

    fn look(&mut self, e: &Entity, c: &Context<'d>) -> Option<Look<'d>> {
        let d = self.document;
        let index = if d.is_layer_zero(e.layer) { c.layer.unwrap_or(e.layer) } else { e.layer };
        let layer = d.layers.get(index as usize)?;
        // The content of a block may be on other layers than the block itself.
        if layer.frozen || (!layer.visible && !matches!(e.kind, Kind::Insert(_))) {
            return None;
        }
        let color = match e.color {
            Color::ByLayer => layer.color,
            Color::ByBlock => c.color,
            own => own,
        };
        let pattern = |i: u32| d.linetypes.get(i as usize).map_or(&[][..], |p| p);
        let dashes = match (e.linetype, layer.linetype) {
            (Linetype::Own(i), _) | (Linetype::ByLayer, Linetype::Own(i)) => pattern(i),
            (Linetype::ByBlock, _) => c.linetype.unwrap_or(&[]),
            _ => &[],
        };
        let line = self.line_paint(color);
        Some(Look { color, line, dashes, dash_scale: d.linetype_scale * f64::from(e.linetype_scale) })
    }

    fn entity(&mut self, e: &'d Entity, c: &Context<'d>) {
        if self.stop() {
            return;
        }
        let Some(look) = self.look(e, c) else { return };
        // One of these can take as long as thousands of others.
        let heavy = match &e.kind {
            Kind::Hatch(_) | Kind::Mesh(_) | Kind::MultiLeader(_) => true,
            Kind::Leader(p, _) => p.vertices.len() > 1000,
            Kind::MText(t) => t.content.len() > 1000,
            Kind::Text(t) => t.content.len() > 1000,
            Kind::Spline(s) => s.control.len().max(s.fit.len()) > 1000,
            Kind::Path(p) => p.vertices.len() > 1000,
            _ => false,
        };
        if heavy {
            self.check_time();
            if self.stopped {
                return;
            }
        }
        let world = c.transform;
        let object = world.then_inside(&Transform::object(e.normal));
        let mut points = std::mem::take(&mut self.points);
        points.clear();
        match &e.kind {
            Kind::Line(a, b, thickness) => {
                // Lines are in world coordinates; only a wall follows the normal.
                let up = unit(e.normal).unwrap_or([0.0, 0.0, 1.0]);
                let t = Transform { x: add(*b, *a, -1.0), y: [0.0; 3], z: up, offset: *a };
                self.curve(&[[0.0; 3], [1.0, 0.0, 0.0]], &world.then_inside(&t), *thickness, &look);
            }
            Kind::Point(p) => {
                let p = world.point(*p);
                self.segment(p, p, look.line | DOT);
            }
            Kind::Arc(arc) => {
                let (center, r, a, b, thickness) = **arc;
                let (a, b) = (geom::radians(a), if b - a == 360.0 { geom::radians(a) + std::f64::consts::TAU } else { geom::after(geom::radians(a), geom::radians(b)) });
                geom::arc(center, [r, 0.0, 0.0], [0.0, r, 0.0], a, b, self.detail, &mut points);
                self.curve(&points, &object, thickness, &look);
            }
            Kind::Ellipse(ellipse) => {
                let (center, long, ratio, a, b) = **ellipse;
                let short = unit(e.normal).map_or([0.0; 3], |n| cross(n, long).map(|c| c * ratio));
                let b = if (b - a).abs() >= std::f64::consts::TAU - 1e-9 { a + std::f64::consts::TAU } else { geom::after(a, b) };
                geom::arc(center, long, short, a, b, self.detail, &mut points);
                self.curve(&points, &world, 0.0, &look);
            }
            Kind::Spline(s) => {
                if self.spline(s, &mut points) {
                    self.curve(&points, &world, 0.0, &look);
                } else {
                    self.damaged += 1;
                }
            }
            Kind::Path(path) => self.path(path, &object, &look, &mut points),
            Kind::Text(t) => self.text(t, &object, &look),
            Kind::MText(t) => self.mtext(t, e.normal, &world, &look),
            Kind::Insert(i) => self.insert(i, e, &object, c, &look),
            Kind::Picture(picture) => {
                let (name, at) = &**picture;
                if let Some(block) = self.document.blocks.get(name) {
                    let inner = Transform::translation(add(*at, block.base, -1.0));
                    self.block(block, world.then_inside(&inner), e, c, &look);
                }
            }
            Kind::Unresolved(_) => {} // there are none left
            Kind::Hatch(h) => self.hatch(h, &object, &look),
            Kind::Face(face) => {
                let (corners, hidden, flat, thickness) = **face;
                let t = if flat { &object } else { &world };
                let p = corners.map(|p| t.point(p));
                if flat {
                    // Mostly arrowheads and other parts of the line work.
                    let color = look.line;
                    let up = t.vector([0.0, 0.0, thickness]);
                    self.polygon(&p, Layer::Fill, color);
                    if thickness != 0.0 {
                        let side = self.face_paint(look.color);
                        self.polygon(&p.map(|p| add(p, up, 1.0)), Layer::Fill, color);
                        for i in 0..4 {
                            let (a, b) = (p[i], p[(i + 1) % 4]);
                            self.polygon(&[a, b, add(b, up, 1.0), add(a, up, 1.0)], Layer::Face, side);
                        }
                    }
                } else {
                    let color = self.face_paint(look.color);
                    self.polygon(&p, Layer::Face, color);
                    for i in 0..4 {
                        if hidden >> i & 1 == 0 && p[i] != p[(i + 1) % 4] {
                            self.edge(p[i], p[(i + 1) % 4], look.line);
                        }
                    }
                }
            }
            Kind::Mesh(m) => self.mesh(m, &world, &look),
            Kind::Leader(path, arrow) => {
                let corners: Vec<Vec3> = path.vertices.iter().map(|v| v.point).collect();
                if path.smooth {
                    geom::through(&corners, false, self.detail, &mut points);
                } else {
                    points.extend(&corners);
                }
                self.arrow(&corners, arrow * self.document.arrow_size, &world, &look);
                self.curve(&points, &world, 0.0, &look);
            }
            Kind::MultiLeader(m) => self.multileader(m, &world, &look),
            Kind::Endless(p, v, both) => {
                let (p, v) = (world.point(*p), world.vector(*v));
                if geom::is_sane(p) && unit(v).is_some() {
                    self.endless.push((p, v, *both, look.line));
                }
            }
            Kind::PlainDimension(d) => self.dimension(d, &world, &look),
        }
        self.points = points;
    }

    fn insert(&mut self, i: &'d Insert, e: &'d Entity, object: &Transform, c: &Context<'d>, look: &Look<'d>) {
        for a in &i.attributes {
            self.entity(a, &Context { color: look.color, linetype: Some(look.dashes), ..*c });
        }
        let Some(block) = self.document.blocks.get(&i.block) else {
            self.missing_blocks += 1;
            return;
        };
        let place = object.then_inside(&Transform::translation(i.at)).then_inside(&Transform::turn(geom::radians(i.rotation)));
        let inner = Transform::scale(i.scale).then_inside(&Transform::translation(block.base.map(|c| -c)));
        for row in 0..i.rows {
            for column in 0..i.columns {
                if self.stop() {
                    return;
                }
                let step = Transform::translation([column as f64 * i.spacing[0], row as f64 * i.spacing[1], 0.0]);
                self.block(block, place.then_inside(&step).then_inside(&inner), e, c, look);
            }
        }
    }

    fn block(&mut self, block: &'d Block, transform: Transform, e: &Entity, c: &Context<'d>, look: &Look<'d>) {
        if c.depth >= MAX_DEPTH {
            self.damaged += 1;
            self.stopped |= self.damaged > 1000; // blocks that contain themselves
            return;
        }
        let layer = if self.document.is_layer_zero(e.layer) { c.layer } else { Some(e.layer) };
        let inner = Context { transform, layer, color: look.color, linetype: Some(look.dashes), depth: c.depth + 1 };
        for e in &block.entities {
            if self.stopped || self.too_large {
                return;
            }
            self.entity(e, &inner);
        }
    }

    fn spline(&self, s: &Spline, out: &mut Vec<Vec3>) -> bool {
        if s.control.len() > 1 {
            let curve = Nurbs { degree: s.degree, knots: &s.knots, points: &s.control, weights: &s.weights };
            if curve.flatten(self.detail, out) {
                return true;
            }
            out.clear();
        }
        if s.fit.len() > 1 {
            let closed = s.closed && s.fit.first() != s.fit.last();
            geom::through(&s.fit, closed, self.detail, out);
            return true;
        }
        // Without usable knots, the control points still give the shape.
        let mut control = s.control.clone();
        let mut weights = s.weights.clone();
        let degree = s.degree;
        if control.len() <= degree {
            return false;
        }
        let n = control.len() + if s.closed { degree } else { 0 };
        let knots: Vec<f64> = if s.closed {
            control.extend_from_within(..degree);
            weights.resize(s.control.len(), 1.0);
            weights.extend_from_within(..degree);
            (0..=n + degree).map(|i| i as f64).collect()
        } else {
            (0..=n + degree).map(|i| i.clamp(degree, n) as f64).collect()
        };
        Nurbs { degree, knots: &knots, points: &control, weights: &weights }.flatten(self.detail, out)
    }

    fn path(&mut self, path: &Path, t: &Transform, look: &Look, points: &mut Vec<Vec3>) {
        let v = &path.vertices;
        let Some(first) = v.first() else { return };
        if v.iter().any(|v| v.widths[0] > 0.0 || v.widths[1] > 0.0) {
            self.wide_path(path, t, look);
            return;
        }
        flatten(v, path.closed, self.detail, points);
        if points.len() == 1 {
            points.push(first.point);
        }
        self.curve(points, t, path.thickness, look);
    }

    /// An area along the path, with corners that meet.
    fn wide_path(&mut self, path: &Path, t: &Transform, look: &Look) {
        let n = path.vertices.len();
        // The middle line, and half of the width at the start and end of each piece.
        let mut pieces: Vec<(Vec3, Vec3, f64, f64)> = vec![];
        for i in 0..(if path.closed { n } else { n.saturating_sub(1) }) {
            let (a, b) = (&path.vertices[i], &path.vertices[(i + 1) % n]);
            let mut points = vec![a.point];
            geom::bulge(a.point, b.point, a.bulge, self.detail, &mut points);
            let [from, to] = a.widths.map(|w| w.max(0.0) / 2.0);
            let steps = (points.len() - 1) as f64;
            for (k, w) in points.windows(2).enumerate() {
                if w[0] != w[1] {
                    let width = |k: usize| from + (to - from) * k as f64 / steps;
                    pieces.push((w[0], w[1], width(k), width(k + 1)));
                }
            }
        }
        let side = |p: &(Vec3, Vec3, f64, f64)| unit([p.0[1] - p.1[1], p.1[0] - p.0[0], 0.0]).unwrap_or_default();
        // Between two pieces, both sides meet at the corner unless it is very sharp.
        let joint = |a: Vec3, b: Vec3| {
            let sum = add(a, b, 1.0);
            let k = dot(sum, sum) / 2.0;
            if k > 0.3 {
                sum.map(|c| c / k)
            } else {
                b
            }
        };
        for i in 0..pieces.len() {
            let p = pieces[i];
            let own = side(&p);
            let neighbor = |j: usize| pieces.get(j).map(side);
            let around = path.closed && pieces.len() > 2;
            let before = if i > 0 { neighbor(i - 1) } else if around { neighbor(pieces.len() - 1) } else { None };
            let after = if i + 1 < pieces.len() { neighbor(i + 1) } else if around { neighbor(0) } else { None };
            let start = before.map_or(own, |s| joint(s, own));
            let end = after.map_or(own, |s| joint(s, own));
            let corners = [add(p.0, start, p.2), add(p.1, end, p.3), add(p.1, end, -p.3), add(p.0, start, -p.2)].map(|c| t.point(c));
            self.polygon(&corners, Layer::Fill, look.line);
            // From far away, only this line is wide enough to be seen.
            self.segment(t.point(p.0), t.point(p.1), look.line);
        }
    }

    fn arrow(&mut self, corners: &[Vec3], size: f64, t: &Transform, look: &Look) {
        let [tip, next, ..] = corners else { return };
        let Some(v) = unit(add(*next, *tip, -1.0)) else { return };
        let size = size.min(distance(*tip, *next) / 2.0);
        if size > 0.0 {
            let side = unit(cross([0.0, 0.0, 1.0], v)).unwrap_or([1.0, 0.0, 0.0]);
            let back = add(*tip, v, size);
            self.polygon(&[*tip, add(back, side, size / 6.0), add(back, side, -size / 6.0)].map(|p| t.point(p)), Layer::Text, look.line);
        }
    }

    fn multileader(&mut self, m: &MultiLeader, t: &Transform, look: &Look) {
        for line in &m.lines {
            self.arrow(line, m.arrow, t, look);
            self.curve(line, t, 0.0, look);
        }
        if let Some(text) = &m.text {
            self.mtext(text, [0.0, 0.0, 1.0], t, look);
        }
    }

    fn dimension(&mut self, d: &PlainDimension, t: &Transform, look: &Look) {
        let along = match d.angle {
            Some(a) => {
                let (s, c) = geom::radians(a).sin_cos();
                [c, s, 0.0]
            }
            None => match unit(add(d.to, d.from, -1.0)) {
                Some(v) => v,
                None => return,
            },
        };
        let across = [-along[1], along[0], 0.0];
        let on_line = |p: Vec3| add(p, across, dot(add(d.line, p, -1.0), across));
        let (a, b) = (on_line(d.from), on_line(d.to));
        for (p, q) in [(d.from, a), (d.to, b), (a, b)] {
            self.curve(&[p, q], t, 0.0, look);
        }
        self.arrow(&[a, b], self.document.arrow_size, t, look);
        self.arrow(&[b, a], self.document.arrow_size, t, look);
        let measured = format!("{:.3}", distance(a, b));
        let measured = measured.trim_end_matches('0').trim_end_matches('.');
        let content = if d.text.trim().is_empty() { measured.to_owned() } else { d.text.replace("<>", measured) };
        let flip = if along[0] < -1e-9 || (along[0].abs() <= 1e-9 && along[1] < 0.0) { -1.0 } else { 1.0 };
        let text = MText {
            content,
            at: add(add(a, add(b, a, -1.0), 0.5), across, self.document.text_size * 0.4 * flip),
            direction: along.map(|c| c * flip),
            height: self.document.text_size,
            width: 0.0,
            attachment: 8,
            line_spacing: 1.0,
            style: "STANDARD".into(),
            columns: None,
        };
        self.mtext(&text, [0.0, 0.0, 1.0], t, look);
    }

    fn mesh(&mut self, m: &Mesh, t: &Transform, look: &Look) {
        let points: Vec<Vec3> = m.vertices.iter().map(|p| t.point(*p)).collect();
        let color = self.face_paint(look.color);
        let sparse = m.faces.len() > MAX_FACES_WITH_ALL_EDGES;
        // Each edge once: the direction of the first face there, and whether to show it.
        let mut edges: HashMap<(u32, u32), (Vec3, bool)> = HashMap::new();
        let mut order = vec![];
        for (corners, hidden) in &m.faces {
            if self.stop() {
                return;
            }
            let Some(p) = corners.iter().map(|i| points.get(*i as usize).copied()).collect::<Option<Vec<Vec3>>>() else {
                self.damaged += 1;
                continue;
            };
            self.polygon(&p, Layer::Face, color);
            let normal = if p.len() > 2 { unit(cross(add(p[1], p[0], -1.0), add(p[2], p[0], -1.0))) } else { None }.unwrap_or_default();
            let n = corners.len();
            for i in 0..(if n == 2 { 1 } else { n }) {
                let (a, b) = (corners[i], corners[(i + 1) % n]);
                let shown = i > 7 || hidden >> i & 1 == 0;
                edges
                    .entry((a.min(b), a.max(b)))
                    .and_modify(|e| e.1 = if sparse { shown && dot(e.0, normal).abs() < 0.9 } else { e.1 || shown })
                    .or_insert_with(|| {
                        order.push((a.min(b), a.max(b)));
                        (normal, shown)
                    });
            }
        }
        for key in order {
            if edges[&key].1 {
                self.edge(points[key.0 as usize], points[key.1 as usize], look.line);
            }
        }
    }

    // Areas

    fn hatch(&mut self, h: &Hatch, t: &Transform, look: &Look) {
        let mut contours: Vec<Vec<[f64; 2]>> = vec![];
        for edges in &h.loops {
            let mut contour: Vec<[f64; 2]> = vec![];
            for (i, e) in edges.iter().enumerate() {
                let mut points = vec![];
                self.edge_points(e, &mut points);
                let (Some(&start), Some(&end)) = (points.first(), points.last()) else { continue };
                let far = |a: [f64; 2], b: Vec3| (a[0] - b[0]).hypot(a[1] - b[1]);
                match contour.last() {
                    Some(&last) if far(last, end) < far(last, start) => {
                        // The first edge may be the one that points the wrong way.
                        if i == 1 && far(contour[0], start) < far(last, end) {
                            contour.reverse();
                        } else {
                            points.reverse();
                        }
                    }
                    Some(&last) if i == 1 && far(contour[0], start) < far(last, start) => contour.reverse(),
                    _ => {}
                }
                contour.extend(points.iter().map(|p| [p[0], p[1]]));
            }
            if contour.iter().flatten().all(|c| c.abs() <= geom::MAX_COORDINATE) && contour.len() > 2 {
                contours.push(contour);
            }
        }
        if contours.is_empty() {
            return;
        }
        let corners = contours.iter().map(Vec::len).sum::<usize>();
        if matches!(h.style, 1 | 2) && corners.saturating_mul(contours.len()) < 20_000_000 {
            let depth = |a: &Vec<[f64; 2]>| contours.iter().filter(|b| !std::ptr::eq(a, *b) && fill::is_inside(a, b)).count() as i64;
            let keep: Vec<bool> = contours.iter().map(|c| depth(c) <= 2 - h.style).collect();
            let mut keep = keep.into_iter();
            contours.retain(|_| keep.next() == Some(true));
        }
        let place = |p: [f64; 2]| t.point([p[0], p[1], h.elevation]);
        if h.solid || h.gradient.is_some() || h.pattern.is_empty() {
            let color = match h.gradient {
                Some(c) => self.paint(Paint::Fill(c)),
                None => self.fill_paint(look.color),
            };
            match fill::triangulate(&contours, false) {
                Some(area) => self.triangles(&area, place, Layer::Fill, color),
                None => self.damaged += 1,
            }
            return;
        }
        let mut lines = vec![];
        for line in h.pattern.iter().take(64) {
            self.check_time();
            if self.stop() {
                return;
            }
            lines.clear();
            fill::pattern(&contours, line, &mut lines);
            for (a, b) in &lines {
                self.segment(place(*a), place(*b), look.line);
            }
        }
    }

    fn edge_points(&self, e: &Edge, out: &mut Vec<Vec3>) {
        let deep = |p: &[f64; 2]| [p[0], p[1], 0.0];
        match e {
            Edge::Line(a, b) => out.extend([deep(a), deep(b)]),
            Edge::Arc(center, x, y, a, b) => geom::arc(deep(center), deep(x), deep(y), *a, *b, self.detail, out),
            Edge::Spline { degree, knots, points, weights } => {
                if !(Nurbs { degree: *degree, knots, points, weights }).flatten(self.detail, out) {
                    out.clear();
                    out.extend(points);
                }
            }
            Edge::Polyline(vertices, closed) => flatten(vertices, *closed, self.detail, out),
        }
    }

    // Text

    fn style(&self, name: &str) -> (Format, f64) {
        let plain = Style { font: Font::named("txt"), width: 1.0, oblique: 0.0 };
        let style = self.document.styles.get(name).unwrap_or(&plain);
        (Format { oblique: style.oblique, ..Format::new(style.font) }, style.width)
    }

    fn text(&mut self, text: &Text, object: &Transform, look: &Look) {
        let (format, _) = self.style(&text.style);
        let format = Format { width: text.width, oblique: text.oblique.clamp(-80.0, 80.0), ..format };
        let items = text::plain(text.content.trim_end(), format);
        let paragraphs = Paragraphs { height: text.height, width: 0.0, attachment: 0, spacing: 1.0, columns: None };
        let laid = lay_out(&items, &mut self.glyphs, &paragraphs);
        let (w, h) = (laid.width, text.height);
        let [across, up] = text.align;
        let mut at = text.at;
        let mut turn = geom::radians(text.rotation);
        let mut scale = [1.0, 1.0, 1.0];
        let mut shift = [0.0; 3];
        match (across, text.second) {
            (3 | 5, Some(end)) => {
                let (dx, dy) = (end[0] - at[0], end[1] - at[1]);
                let length = dx.hypot(dy);
                if length > 0.0 && w > 0.0 {
                    turn = dy.atan2(dx);
                    scale = if across == 3 { [length / w, length / w, 1.0] } else { [length / w, 1.0, 1.0] };
                }
            }
            (0, _) if up == 0 => {}
            (_, second) => {
                at = second.unwrap_or(at);
                shift[0] = match across {
                    1 | 4 => -w / 2.0,
                    2 => -w,
                    _ => 0.0,
                };
                shift[1] = match up {
                    1 => h * 0.33,
                    2 => -h / 2.0,
                    3 => -h,
                    _ if across == 4 => -h / 2.0,
                    _ => 0.0,
                };
            }
        }
        for (k, mirrored) in text.mirrored.into_iter().enumerate() {
            if mirrored {
                scale[k] = -scale[k];
            }
        }
        let t = object
            .then_inside(&Transform::translation(at))
            .then_inside(&Transform::turn(turn))
            .then_inside(&Transform::scale(scale))
            .then_inside(&Transform::translation(shift));
        self.laid(&laid, &t, look);
    }

    fn mtext(&mut self, text: &MText, normal: Vec3, world: &Transform, look: &Look) {
        let (format, width) = self.style(&text.style);
        let items = text::formatted(&text.content, Format { width, ..format }, text.height);
        let attachment = if (1..=9).contains(&text.attachment) { text.attachment } else { 1 };
        let paragraphs = Paragraphs { height: text.height, width: text.width.max(0.0), attachment, spacing: text.line_spacing, columns: text.columns.as_ref() };
        let laid = lay_out(&items, &mut self.glyphs, &paragraphs);
        let z = unit(normal).unwrap_or([0.0, 0.0, 1.0]);
        let x = unit(add(text.direction, z, -dot(text.direction, z))).unwrap_or(Transform::object(z).x);
        let t = world.then_inside(&Transform { x, y: cross(z, x), z, offset: text.at });
        self.laid(&laid, &t, look);
    }

    fn laid(&mut self, laid: &Laid, t: &Transform, look: &Look) {
        let own = self.line_paint(look.color);
        for g in &laid.glyphs {
            if self.stop() {
                return;
            }
            let color = self.text_color(g.color, own);
            let place = |p: [f64; 2]| {
                let y = p[1] * g.height;
                t.point([g.at[0] + p[0] * g.height * g.width + y * g.slant, g.at[1] + y, 0.0])
            };
            let glyph = g.glyph.clone();
            self.triangles(&glyph.area, place, Layer::Text, color);
        }
        for r in &laid.rules {
            let color = self.text_color(r.color, own);
            self.segment(t.point([r.from[0], r.from[1], 0.0]), t.point([r.to[0], r.to[1], 0.0]), color);
        }
    }
    fn text_color(&mut self, color: Option<TextColor>, own: u32) -> u32 {
        match color {
            None | Some(TextColor::Aci(0 | 256)) => own,
            Some(TextColor::Aci(n)) => self.line_paint(Color::Aci(n.clamp(1, 255) as u8)),
            Some(TextColor::Rgb(c)) => self.line_paint(Color::Rgb(c)),
        }
    }
}

fn flatten(vertices: &[PathVertex], closed: bool, detail: Detail, out: &mut Vec<Vec3>) {
    let Some(first) = vertices.first() else { return };
    out.push(first.point);
    for w in vertices.windows(2) {
        geom::bulge(w[0].point, w[1].point, w[0].bulge, detail, out);
    }
    if let Some(last) = vertices.last().filter(|_| closed && vertices.len() > 1) {
        geom::bulge(last.point, first.point, last.bulge, detail, out);
    }
}
