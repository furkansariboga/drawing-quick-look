//! A DXF file as objects: header, tables, blocks and entities.

use crate::geom::{Vec3, MAX_DEGREE};
use crate::layout::Columns;
use crate::model::{LoadOptions, Result};
use crate::tags::{Tag, Tags};
use crate::text::{CodePage, Font};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    ByLayer,
    ByBlock,
    Aci(u8),
    Rgb([u8; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Linetype {
    ByLayer,
    ByBlock,
    /// Index into `Document::linetypes`
    Own(u32),
}

pub struct Layer {
    pub visible: bool,
    pub frozen: bool,
    pub color: Color,
    pub linetype: Linetype,
}

pub struct Style {
    pub font: Font,
    pub width: f64,
    pub oblique: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PathVertex {
    pub point: Vec3,
    pub bulge: f64,
    pub widths: [f64; 2],
}

#[derive(Default)]
pub struct Path {
    pub vertices: Vec<PathVertex>,
    pub closed: bool,
    pub smooth: bool,
    pub thickness: f64,
}

pub struct Text {
    pub content: String,
    pub at: Vec3,
    pub second: Option<Vec3>,
    pub height: f64,
    /// In degrees.
    pub rotation: f64,
    pub width: f64,
    pub oblique: f64,
    pub mirrored: [bool; 2],
    pub align: [i64; 2],
    pub style: String,
}

pub struct MText {
    pub content: String,
    pub at: Vec3,
    pub direction: Vec3,
    pub height: f64,
    pub width: f64,
    /// 1 to 9: from top left to bottom right
    pub attachment: i64,
    pub line_spacing: f64,
    pub style: String,
    pub columns: Option<Columns>,
}

pub struct Insert {
    pub block: String,
    pub at: Vec3,
    pub scale: Vec3,
    pub rotation: f64,
    pub columns: i64,
    pub rows: i64,
    pub spacing: [f64; 2],
    pub attributes: Vec<Entity>,
}

#[derive(Debug)]
pub enum Edge {
    Line([f64; 2], [f64; 2]),
    /// Center, both axes, and angles in radians.
    Arc([f64; 2], [f64; 2], [f64; 2], f64, f64),
    Spline { degree: usize, knots: Vec<f64>, points: Vec<Vec3>, weights: Vec<f64> },
    Polyline(Vec<PathVertex>, bool),
}

#[derive(Debug, Default)]
pub struct PatternLine {
    pub angle: f64,
    pub base: [f64; 2],
    pub offset: [f64; 2],
    pub dashes: Vec<f64>,
}

#[derive(Default)]
pub struct Hatch {
    pub elevation: f64,
    /// Areas inside of others: 0 every second one is a hole, 1 only the
    /// outermost ring is filled, 2 there are no holes.
    pub style: i64,
    pub solid: bool,
    pub loops: Vec<Vec<Edge>>,
    pub pattern: Vec<PatternLine>,
    pub gradient: Option<[u8; 3]>,
}

pub enum Kind {
    Line(Vec3, Vec3, f64),
    Point(Vec3),
    /// Center, radius, start and end in degrees, thickness.
    Arc(Box<(Vec3, f64, f64, f64, f64)>),
    /// Center, long axis, ratio, start and end in radians. In world coordinates.
    Ellipse(Box<(Vec3, Vec3, f64, f64, f64)>),
    Spline(Box<Spline>),
    Path(Box<Path>),
    Text(Box<Text>),
    MText(Box<MText>),
    Insert(Box<Insert>),
    /// A block whose content is in world coordinates already.
    Picture(Box<(String, Vec3)>),
    /// The same, and what to use without the block, which can come later in the
    /// file. Replaced when everything is read.
    Unresolved(Box<(String, Vec3, Parsed, &'static str)>),
    Hatch(Box<Hatch>),
    /// Corners in drawing order, edges that are not visible, and whether it is a
    /// flat area (SOLID) or a face of a body (3DFACE).
    Face(Box<([Vec3; 4], u8, bool, f64)>),
    Mesh(Box<Mesh>),
    Leader(Box<Path>, f64),
    MultiLeader(Box<MultiLeader>),
    /// A line without an end, on one or both sides.
    Endless(Vec3, Vec3, bool),
    /// A dimension without its picture: the measured points, a point on the
    /// dimension line, the angle, and the text.
    PlainDimension(Box<PlainDimension>),
}

#[derive(Default)]
pub struct Spline {
    pub degree: usize,
    pub closed: bool,
    pub knots: Vec<f64>,
    pub weights: Vec<f64>,
    pub control: Vec<Vec3>,
    pub fit: Vec<Vec3>,
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vec3>,
    /// Vertices of each face; the sign bit of each entry marks a hidden edge.
    pub faces: Vec<(Vec<u32>, u8)>,
}

#[derive(Default)]
pub struct MultiLeader {
    pub lines: Vec<Vec<Vec3>>,
    pub arrow: f64,
    pub text: Option<Box<MText>>,
}

pub struct PlainDimension {
    pub from: Vec3,
    pub to: Vec3,
    pub line: Vec3,
    /// `None`: parallel to the measured points
    pub angle: Option<f64>,
    pub text: String,
}

pub struct Entity {
    pub layer: u32,
    pub color: Color,
    pub linetype: Linetype,
    pub linetype_scale: f32,
    pub normal: Vec3,
    pub kind: Kind,
}

#[derive(Default)]
pub struct Block {
    pub base: Vec3,
    pub entities: Vec<Entity>,
}

pub struct Document {
    pub unit: &'static str,
    pub linetype_scale: f64,
    pub arrow_size: f64,
    pub text_size: f64,
    pub layers: Vec<Layer>,
    pub linetypes: Vec<Vec<f64>>,
    pub styles: HashMap<String, Style>,
    pub blocks: HashMap<String, Block>,
    pub model_space: Vec<Entity>,
    pub paper_space: Vec<Entity>,
    /// Kinds of objects that can't be shown, and how many there are.
    pub unsupported: BTreeMap<&'static str, usize>,
    pub damaged_objects: usize,
    /// The file ends too early, or has something else in it.
    pub incomplete: bool,
    pub out_of_time: bool,
    /// Whether anything looked like a DXF file.
    pub recognized: bool,
    layer_names: HashMap<String, u32>,
    linetype_names: HashMap<String, u32>,
    code_page: CodePage,
}

/// The values of one object.
struct Fields<'t, 'a> {
    tags: &'t [Tag<'a>],
    code_page: CodePage,
}

impl<'a> Fields<'_, 'a> {
    fn find(&self, code: i32) -> Option<&Tag<'a>> {
        self.tags.iter().find(|t| t.code == code)
    }
    /// `None` when it is there but not a number, so that damaged objects are left out.
    fn number(&self, code: i32, default: f64) -> Option<f64> {
        self.find(code).map_or(Some(default), Tag::number)
    }
    fn integer(&self, code: i32, default: i64) -> i64 {
        self.find(code).and_then(Tag::integer).unwrap_or(default)
    }
    fn point(&self, code: i32) -> Option<Vec3> {
        self.find(code)?;
        Some([self.number(code, 0.0)?, self.number(code + 10, 0.0)?, self.number(code + 20, 0.0)?])
    }
    fn string(&self, code: i32) -> String {
        self.find(code).map(|t| self.code_page.decode(t.bytes())).unwrap_or_default()
    }
    fn name(&self, code: i32) -> String {
        key(&self.string(code))
    }
    fn numbers(&self, code: i32) -> Option<Vec<f64>> {
        self.tags.iter().filter(|t| t.code == code).map(Tag::number).collect()
    }
    fn points(&self, code: i32) -> Option<Vec<Vec3>> {
        let mut out: Vec<Vec3> = vec![];
        for t in self.tags {
            if t.code == code {
                out.push([t.number()?, 0.0, 0.0]);
            } else if t.code == code + 10 || t.code == code + 20 {
                if let Some(p) = out.last_mut() {
                    p[((t.code - code) / 10) as usize] = t.number()?;
                }
            }
        }
        Some(out)
    }
    /// 3 holds the parts before the last one, which is in 1.
    fn long_string(&self) -> String {
        let parts: Vec<u8> = self.tags.iter().filter(|t| t.code == 3 || t.code == 1).flat_map(|t| t.bytes()).copied().collect();
        self.code_page.decode(&parts)
    }
}

/// Names are not case-sensitive. Real ones have up to 255 characters, and very
/// long ones would make every use of a block slow.
fn key(name: &str) -> String {
    name.trim().chars().take(1000).collect::<String>().to_uppercase()
}

fn rgb(n: i64) -> [u8; 3] {
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn color(fields: &Fields) -> Color {
    if let Some(n) = fields.find(420).and_then(Tag::integer) {
        return Color::Rgb(rgb(n));
    }
    match fields.find(62).and_then(Tag::integer) {
        Some(0) => Color::ByBlock,
        Some(n @ 1..=255) => Color::Aci(n as u8),
        _ => Color::ByLayer,
    }
}

fn unit_name(code: i64) -> &'static str {
    match code {
        1 => "in",
        2 => "ft",
        3 => "mi",
        4 => "mm",
        5 => "cm",
        6 => "m",
        7 => "km",
        8 => "µin",
        9 => "mil",
        10 => "yd",
        11 => "Å",
        12 => "nm",
        13 => "µm",
        14 => "dm",
        15 => "dam",
        16 => "hm",
        21 => "US ft",
        22 => "US in",
        23 => "US yd",
        24 => "US mi",
        _ => "",
    }
}

/// Objects without a picture of their own: nothing is missing without them.
const INVISIBLE: &[&str] = &["VIEWPORT", "SEQEND", "ENDBLK", "LIGHT", "SUN", "CAMERA", "SECTIONOBJECT", "GEOPOSITIONMARKER", "LAYOUTPRINTCONFIG"];

fn unsupported_name(kind: &str) -> &'static str {
    match kind {
        "3DSOLID" => "3D solid (ACIS)",
        "BODY" | "REGION" => "region or body (ACIS)",
        "SURFACE" | "EXTRUDEDSURFACE" | "LOFTEDSURFACE" | "REVOLVEDSURFACE" | "SWEPTSURFACE" | "PLANESURFACE" | "NURBSURFACE" => "surface (ACIS)",
        "IMAGE" => "image",
        "WIPEOUT" => "wipeout",
        "PDFUNDERLAY" | "DWFUNDERLAY" | "DGNUNDERLAY" | "PDFREFERENCE" => "underlay",
        "OLEFRAME" | "OLE2FRAME" => "OLE object",
        "SHAPE" => "shape",
        "DIMENSION" | "ARC_DIMENSION" | "LARGE_RADIAL_DIMENSION" => "dimension",
        "ACAD_PROXY_ENTITY" | "ACAD_ZOMBIE_ENTITY" => "object of another program",
        _ => "unknown object",
    }
}

pub enum Parsed {
    Entity(Kind),
    Nothing,
    Damaged,
    Unsupported,
}

pub fn read(data: &[u8], options: &LoadOptions, start: Instant) -> Result<Document> {
    let mut document = Document {
        unit: "",
        linetype_scale: 1.0,
        arrow_size: 0.18,
        text_size: 0.18,
        layers: vec![],
        linetypes: vec![],
        styles: HashMap::new(),
        blocks: HashMap::new(),
        model_space: vec![],
        paper_space: vec![],
        unsupported: BTreeMap::new(),
        damaged_objects: 0,
        incomplete: false,
        out_of_time: false,
        recognized: false,
        layer_names: HashMap::new(),
        linetype_names: HashMap::new(),
        code_page: CodePage::new("", ""),
    };
    let mut reader = Reader { tags: Tags::new(data), next: None, options, start, count: 0, stored: 0, stopped: None, buffer: vec![], embedded: vec![] };
    reader.advance();
    reader.file(&mut document);
    if let Some(Stop::Cancelled) = reader.stopped {
        return Err(crate::model::Error::Cancelled);
    }
    document.resolve();
    document.out_of_time = reader.stopped.is_some();
    document.incomplete = reader.tags.damaged || !document.incomplete;
    Ok(document)
}

/// Enough for a line with millions of corners.
const MAX_TAGS_PER_OBJECT: usize = 12_000_000;

enum Stop {
    Cancelled,
    Time,
}

struct Reader<'a, 'o> {
    tags: Tags<'a>,
    next: Option<Tag<'a>>,
    options: &'o LoadOptions<'o>,
    start: Instant,
    count: usize,
    stored: usize,
    stopped: Option<Stop>,
    buffer: Vec<Tag<'a>>,
    /// The first tags of an object inside of the object.
    embedded: Vec<Tag<'a>>,
}

impl<'a> Reader<'a, '_> {
    fn advance(&mut self) {
        self.count += 1;
        if self.count.is_multiple_of(65536) {
            if (self.options.cancelled)() {
                self.stopped = Some(Stop::Cancelled);
            } else if self.start.elapsed() > self.options.max_time / 2 {
                self.stopped = Some(Stop::Time);
            }
        }
        self.next = if self.stopped.is_some() { None } else { self.tags.next() };
    }

    /// What was read so far is shown.
    fn too_much(&mut self) {
        self.stopped.get_or_insert(Stop::Time);
        self.next = None;
    }

    fn at(&self, name: &str) -> bool {
        self.next.is_some_and(|t| t.is(0, name))
    }

    /// Reads the object at the current 0 tag into `buffer`, and returns its name.
    fn object(&mut self) -> &'a [u8] {
        let name = self.next.map_or(&b""[..], |t| t.bytes().trim_ascii());
        self.buffer.clear();
        self.embedded.clear();
        self.stored += 1;
        if self.stored > self.options.max_pieces {
            self.too_much(); // more can't be shown anyway
        }
        let (mut in_group, mut embedded) = (false, false);
        loop {
            self.advance();
            let Some(t) = self.next.filter(|t| t.code != 0) else { return name };
            if t.code == 102 {
                in_group = t.bytes().trim_ascii_start().starts_with(b"{");
            }
            // Further data of the same codes, which would look like the object's own.
            embedded |= t.code == 101;
            if embedded && t.code != 101 && self.embedded.len() < 1000 {
                self.embedded.push(t);
            }
            if !in_group && !embedded && t.code < 1000 && t.code != 102 {
                self.buffer.push(t);
                if self.buffer.len() > MAX_TAGS_PER_OBJECT {
                    self.too_much();
                }
            }
        }
    }

    fn file(&mut self, d: &mut Document) {
        while let Some(t) = self.next {
            if t.is(0, "SECTION") {
                self.advance();
                let Some(name) = self.next.filter(|t| t.code == 2) else { continue };
                let name = name.bytes().trim_ascii().to_ascii_uppercase();
                match &name[..] {
                    b"HEADER" => self.header(d),
                    b"TABLES" => self.tables(d),
                    b"BLOCKS" => self.blocks(d),
                    b"ENTITIES" => {
                        d.recognized = true;
                        self.advance();
                        let (model, paper) = self.entities(d, &["ENDSEC", "EOF", "SECTION"]);
                        d.model_space.extend(model);
                        d.paper_space.extend(paper);
                    }
                    // Classes, objects and the preview picture.
                    _ => {
                        self.advance();
                        while self.next.is_some() && !self.at("ENDSEC") && !self.at("SECTION") && !self.at("EOF") {
                            self.advance();
                        }
                    }
                }
                d.recognized |= !name.is_empty();
            } else if t.is(0, "EOF") {
                d.incomplete = true; // for now: the end was found, see `read`
                self.next = None;
                return;
            } else {
                self.advance();
            }
        }
    }

    fn header(&mut self, d: &mut Document) {
        let (mut version, mut page) = (String::new(), String::new());
        let mut variable: &[u8] = b"";
        let mut dimension_scale = 1.0;
        self.advance();
        while let Some(t) = self.next.filter(|t| t.code != 0) {
            let positive = || t.number().filter(|n| *n > 0.0);
            match (t.code, variable) {
                (9, _) => variable = t.bytes().trim_ascii(),
                (1, b"$ACADVER") => version = String::from_utf8_lossy(t.bytes().trim_ascii()).into(),
                (3, b"$DWGCODEPAGE") => page = String::from_utf8_lossy(t.bytes()).into(),
                (70, b"$INSUNITS") => d.unit = unit_name(t.integer().unwrap_or(0)),
                (40, b"$LTSCALE") => d.linetype_scale = positive().unwrap_or(1.0),
                (40, b"$DIMSCALE") => dimension_scale = positive().unwrap_or(1.0),
                (40, b"$DIMASZ") => d.arrow_size = positive().unwrap_or(0.18),
                (40, b"$DIMTXT") => d.text_size = positive().unwrap_or(0.18),
                _ => {}
            }
            self.advance();
        }
        d.arrow_size *= dimension_scale;
        d.text_size *= dimension_scale;
        d.code_page = CodePage::new(&page, &version);
    }

    fn tables(&mut self, d: &mut Document) {
        self.advance();
        while self.next.is_some() && !self.at("ENDSEC") && !self.at("SECTION") && !self.at("EOF") {
            if self.next.is_some_and(|t| t.code != 0) {
                self.advance();
                continue;
            }
            let name = self.object();
            let tags = std::mem::take(&mut self.buffer);
            let f = Fields { tags: &tags, code_page: d.code_page };
            match &name.to_ascii_uppercase()[..] {
                b"LAYER" => {
                    let number = f.integer(62, 7);
                    let color = match f.find(420).and_then(Tag::integer) {
                        Some(n) => Color::Rgb(rgb(n)),
                        None => Color::Aci(number.unsigned_abs().clamp(1, 255) as u8),
                    };
                    let linetype = d.linetype(&f.name(6));
                    let frozen = f.integer(70, 0) & 1 != 0;
                    let index = d.layer(&f.name(2));
                    d.layers[index as usize] = Layer { visible: number >= 0, frozen, color, linetype };
                }
                b"LTYPE" => {
                    let index = d.linetype_index(&f.name(2));
                    d.linetypes[index as usize] = f.numbers(49).filter(|p| p.len() <= 64).unwrap_or_default();
                }
                b"STYLE" => {
                    let file = f.string(3);
                    let style = Style {
                        font: Font::named(&file),
                        width: f.number(41, 1.0).filter(|w| (0.01..=100.0).contains(w)).unwrap_or(1.0),
                        oblique: f.number(50, 0.0).filter(|o| o.abs() < 85.0).unwrap_or(0.0),
                    };
                    d.styles.insert(f.name(2), style);
                }
                _ => {}
            }
            self.buffer = tags;
        }
    }

    fn blocks(&mut self, d: &mut Document) {
        self.advance();
        while self.next.is_some() && !self.at("ENDSEC") && !self.at("SECTION") && !self.at("EOF") {
            if !self.at("BLOCK") {
                self.advance();
                continue;
            }
            self.object();
            let f = Fields { tags: &self.buffer, code_page: d.code_page };
            let name = f.name(2);
            let base = f.point(10).unwrap_or_default();
            let external = f.integer(70, 0) & 4 != 0;
            let (mut entities, paper) = self.entities(d, &["ENDBLK", "BLOCK", "ENDSEC", "SECTION", "EOF"]);
            entities.extend(paper);
            if external && entities.is_empty() {
                *d.unsupported.entry("external reference").or_default() += 1;
            }
            // Some files repeat the entities of the model space here.
            if !name.starts_with("*MODEL_SPACE") && !name.starts_with("*PAPER_SPACE") && !name.starts_with("$MODEL_SPACE") {
                d.blocks.insert(name, Block { base, entities });
            } else if name == "*MODEL_SPACE" && d.model_space.is_empty() {
                d.model_space = entities;
            }
        }
    }

    /// Reads up to an object with one of the names in `end`: model and paper space.
    fn entities(&mut self, d: &mut Document, end: &[&str]) -> (Vec<Entity>, Vec<Entity>) {
        let mut spaces = (vec![], vec![]);
        while let Some(t) = self.next {
            if t.code != 0 {
                self.advance();
                continue;
            }
            if end.iter().any(|e| t.is(0, e)) {
                break;
            }
            let (entity, paper) = self.entity(d);
            if let Some(e) = entity {
                if paper {
                    spaces.1.push(e);
                } else {
                    spaces.0.push(e);
                }
            }
        }
        spaces
    }

    fn entity(&mut self, d: &mut Document) -> (Option<Entity>, bool) {
        let name = String::from_utf8_lossy(self.object()).to_uppercase();
        let tags = std::mem::take(&mut self.buffer);
        let f = Fields { tags: &tags, code_page: d.code_page };
        let paper = f.integer(67, 0) == 1;
        let hidden = f.integer(60, 0) == 1;
        let mut entity = Entity {
            layer: d.layer(&f.name(8)),
            color: color(&f),
            linetype: d.linetype(&f.name(6)),
            linetype_scale: f.number(48, 1.0).filter(|s| *s > 0.0).unwrap_or(1.0) as f32,
            normal: f.point(210).filter(|n| crate::geom::unit(*n).is_some()).unwrap_or([0.0, 0.0, 1.0]),
            kind: Kind::Point([0.0; 3]),
        };
        // What follows belongs to the object: vertices or attributes.
        let mut children = vec![];
        let mut vertices = vec![];
        if name == "POLYLINE" || ((name == "INSERT" || name == "MINSERT") && f.integer(66, 0) == 1) {
            loop {
                if self.at("VERTEX") {
                    self.object();
                    vertices.push(vertex(&Fields { tags: &self.buffer, code_page: d.code_page }));
                } else if self.at("ATTRIB") {
                    children.extend(self.entity(d).0);
                } else {
                    if self.at("SEQEND") {
                        self.object();
                    }
                    break;
                }
            }
        }
        let parsed = match &name[..] {
            "POLYLINE" => polyline(&f, vertices),
            "INSERT" | "MINSERT" => insert(&f, children),
            _ => simple(&name, &f, d),
        };
        self.buffer = tags;
        let mut parsed = parsed;
        if let Parsed::Entity(Kind::MText(text)) = &mut parsed {
            columns(&self.embedded, text);
        }
        match parsed {
            _ if hidden => (None, paper),
            Parsed::Entity(kind) => {
                entity.kind = kind;
                (Some(entity), paper)
            }
            Parsed::Nothing => (None, paper),
            Parsed::Damaged => {
                d.damaged_objects += 1;
                (None, paper)
            }
            Parsed::Unsupported => {
                *d.unsupported.entry(unsupported_name(&name)).or_default() += 1;
                (None, paper)
            }
        }
    }
}

impl Document {
    /// Finds the pictures of dimensions and tables, now that all blocks are known.
    fn resolve(&mut self) {
        let known: HashMap<String, bool> = self.blocks.iter().map(|(name, b)| (name.clone(), !b.entities.is_empty())).collect();
        let (damaged, unsupported) = (&mut self.damaged_objects, &mut self.unsupported);
        let lists = self.blocks.values_mut().map(|b| &mut b.entities).chain([&mut self.model_space, &mut self.paper_space]);
        for list in lists {
            list.retain_mut(|e| {
                let Kind::Unresolved(u) = &mut e.kind else { return true };
                let (block, at, otherwise, name) = std::mem::replace(&mut **u, (String::new(), [0.0; 3], Parsed::Nothing, ""));
                if known.get(&block) == Some(&true) {
                    e.kind = Kind::Picture(Box::new((block, at)));
                    return true;
                }
                match otherwise {
                    Parsed::Entity(kind) => {
                        e.kind = kind;
                        return true;
                    }
                    Parsed::Damaged => *damaged += 1,
                    Parsed::Unsupported if name == "table" && known.contains_key(&block) => {} // it is empty
                    Parsed::Unsupported => *unsupported.entry(name).or_default() += 1,
                    Parsed::Nothing => {}
                }
                false
            });
        }
    }
    fn layer(&mut self, name: &str) -> u32 {
        let name = if name.is_empty() { "0" } else { name };
        if let Some(&i) = self.layer_names.get(name) {
            return i;
        }
        let i = self.layers.len() as u32;
        self.layer_names.insert(name.to_owned(), i);
        self.layers.push(Layer { visible: true, frozen: false, color: Color::Aci(7), linetype: Linetype::ByLayer });
        i
    }
    pub fn is_layer_zero(&self, index: u32) -> bool {
        self.layer_names.get("0") == Some(&index)
    }
    fn linetype_index(&mut self, name: &str) -> u32 {
        if let Some(&i) = self.linetype_names.get(name) {
            return i;
        }
        let i = self.linetypes.len() as u32;
        self.linetype_names.insert(name.to_owned(), i);
        self.linetypes.push(vec![]);
        i
    }
    fn linetype(&mut self, name: &str) -> Linetype {
        match name {
            "" | "BYLAYER" => Linetype::ByLayer,
            "BYBLOCK" => Linetype::ByBlock,
            _ => Linetype::Own(self.linetype_index(name)),
        }
    }
}

fn style_of(f: &Fields) -> String {
    let name = f.name(7);
    if name.is_empty() {
        "STANDARD".into()
    } else {
        name
    }
}

/// `None` inside: a number is damaged.
fn simple(name: &str, f: &Fields, d: &Document) -> Parsed {
    let kind = match name {
        "LINE" => line(f),
        "POINT" => f.point(10).map(Kind::Point),
        "CIRCLE" => arc(f, 0.0, 360.0),
        "ARC" => f.number(50, 0.0).zip(f.number(51, 360.0)).and_then(|(a, b)| arc(f, a, b)),
        "ELLIPSE" => ellipse(f),
        "SPLINE" | "HELIX" => spline(f),
        "LWPOLYLINE" => light_polyline(f),
        "TEXT" => text(f, 73),
        "ATTRIB" if f.integer(70, 0) & 1 != 0 => return Parsed::Nothing,
        "ATTRIB" => text(f, 74),
        // The place of a text that every use of the block fills in.
        "ATTDEF" if f.integer(70, 0) & 2 == 0 || f.integer(70, 0) & 1 != 0 => return Parsed::Nothing,
        "ATTDEF" => text(f, 74),
        "MTEXT" => mtext(f),
        "HATCH" | "MPOLYGON" => hatch(f),
        "SOLID" | "TRACE" => face(f, true),
        "3DFACE" => face(f, false),
        "MESH" => mesh(f),
        "DIMENSION" | "ARC_DIMENSION" | "LARGE_RADIAL_DIMENSION" => {
            Some(Kind::Unresolved(Box::new((f.name(2), [0.0; 3], plain_dimension(f), "dimension"))))
        }
        "ACAD_TABLE" => f.point(10).map(|p| Kind::Unresolved(Box::new((f.name(2), p, Parsed::Unsupported, "table")))),
        "LEADER" => leader(f),
        "MULTILEADER" | "MLEADER" => multileader(f),
        "MLINE" => mline(f),
        "XLINE" | "RAY" => f.point(10).zip(f.point(11)).map(|(p, v)| Kind::Endless(p, v, name == "XLINE")),
        "TOLERANCE" => tolerance(f, d),
        _ if INVISIBLE.contains(&name) => return Parsed::Nothing,
        _ => return Parsed::Unsupported,
    };
    kind.map_or(Parsed::Damaged, Parsed::Entity)
}

fn line(f: &Fields) -> Option<Kind> {
    Some(Kind::Line(f.point(10)?, f.point(11)?, f.number(39, 0.0)?))
}

fn arc(f: &Fields, start: f64, end: f64) -> Option<Kind> {
    let radius = f.number(40, 0.0).filter(|r| *r > 0.0)?;
    Some(Kind::Arc(Box::new((f.point(10)?, radius, start, end, f.number(39, 0.0)?))))
}

fn ellipse(f: &Fields) -> Option<Kind> {
    let ratio = f.number(40, 1.0).filter(|r| *r != 0.0 && r.abs() <= 1e6)?;
    Some(Kind::Ellipse(Box::new((f.point(10)?, f.point(11)?, ratio, f.number(41, 0.0)?, f.number(42, std::f64::consts::TAU)?))))
}

fn spline(f: &Fields) -> Option<Kind> {
    let degree = f.integer(71, 3);
    let s = Spline {
        degree: usize::try_from(degree).ok().filter(|d| (1..=MAX_DEGREE).contains(d))?,
        closed: f.integer(70, 0) & 1 != 0,
        knots: f.numbers(40)?,
        weights: f.numbers(41)?,
        control: f.points(10)?,
        fit: f.points(11)?,
    };
    (s.control.len() > 1 || s.fit.len() > 1).then(|| Kind::Spline(Box::new(s)))
}

fn light_polyline(f: &Fields) -> Option<Kind> {
    let elevation = f.number(38, 0.0)?;
    let width = f.number(43, 0.0)?;
    let mut path = Path { closed: f.integer(70, 0) & 1 != 0, thickness: f.number(39, 0.0)?, ..Path::default() };
    for t in f.tags {
        if t.code == 10 {
            path.vertices.push(PathVertex { point: [t.number()?, 0.0, elevation], bulge: 0.0, widths: [width; 2] });
        } else if let Some(v) = path.vertices.last_mut() {
            match t.code {
                20 => v.point[1] = t.number()?,
                40 => v.widths[0] = t.number()?,
                41 => v.widths[1] = t.number()?,
                42 => v.bulge = t.number()?,
                _ => {}
            }
        }
    }
    (!path.vertices.is_empty()).then(|| Kind::Path(Box::new(path)))
}

struct RawVertex {
    point: Option<Vec3>,
    flags: i64,
    bulge: f64,
    widths: [Option<f64>; 2],
    face: [i64; 4],
}

fn vertex(f: &Fields) -> RawVertex {
    RawVertex {
        point: f.point(10),
        flags: f.integer(70, 0),
        bulge: f.number(42, 0.0).unwrap_or(0.0),
        widths: [40, 41].map(|c| f.find(c).and_then(Tag::number)),
        face: [71, 72, 73, 74].map(|c| f.integer(c, 0)),
    }
}

fn polyline(f: &Fields, vertices: Vec<RawVertex>) -> Parsed {
    let flags = f.integer(70, 0);
    if vertices.is_empty() {
        return Parsed::Nothing;
    }
    let result = (|| {
        if flags & 64 != 0 {
            let mut mesh = Mesh::default();
            for v in &vertices {
                if v.flags & 64 != 0 {
                    mesh.vertices.push(v.point?);
                    continue;
                }
                let corners: Vec<i64> = v.face.iter().copied().take_while(|i| *i != 0).collect();
                let hidden = corners.iter().enumerate().fold(0, |bits, (i, c)| bits | (u8::from(*c < 0) << i));
                let corners: Vec<u32> = corners.iter().map(|c| u32::try_from(c.unsigned_abs() - 1).unwrap_or(u32::MAX)).collect();
                if corners.len() > 1 {
                    mesh.faces.push((corners, hidden));
                }
            }
            return Some(Kind::Mesh(Box::new(mesh)));
        }
        if flags & 16 != 0 {
            // The control points of a smooth surface are only its frame.
            let smooth = flags & 4 != 0;
            let points: Option<Vec<Vec3>> = vertices.iter().filter(|v| !smooth || v.flags & 16 == 0).map(|v| v.point).collect();
            let (m, n) = if smooth { (f.integer(73, 0), f.integer(74, 0)) } else { (f.integer(71, 0), f.integer(72, 0)) };
            return grid(points?, m, n, flags & 1 != 0, flags & 32 != 0);
        }
        let default = [f.number(40, 0.0)?, f.number(41, 0.0)?];
        let elevation = f.number(30, 0.0)?;
        let flat = flags & 8 == 0;
        let mut path = Path { closed: flags & 1 != 0, thickness: f.number(39, 0.0)?, ..Path::default() };
        for v in vertices.iter().filter(|v| v.flags & 16 == 0) {
            let mut point = v.point?;
            if flat && point[2] == 0.0 {
                point[2] = elevation;
            }
            let widths = [v.widths[0].unwrap_or(default[0]), v.widths[1].unwrap_or(default[1])];
            path.vertices.push(PathVertex { point, bulge: v.bulge, widths });
        }
        Some(Kind::Path(Box::new(path)))
    })();
    result.map_or(Parsed::Damaged, Parsed::Entity)
}

fn grid(points: Vec<Vec3>, m: i64, n: i64, closed_m: bool, closed_n: bool) -> Option<Kind> {
    let (m, n) = (usize::try_from(m).ok()?, usize::try_from(n).ok()?);
    if m < 2 || n < 2 || m.checked_mul(n)? > points.len() {
        return None;
    }
    let mut mesh = Mesh { vertices: points, faces: vec![] };
    for i in 0..(if closed_m { m } else { m - 1 }) {
        for j in 0..(if closed_n { n } else { n - 1 }) {
            let at = |i: usize, j: usize| (i % m * n + j % n) as u32;
            mesh.faces.push((vec![at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)], 0));
        }
    }
    Some(Kind::Mesh(Box::new(mesh)))
}

fn insert(f: &Fields, attributes: Vec<Entity>) -> Parsed {
    let result = (|| {
        Some(Kind::Insert(Box::new(Insert {
            block: f.name(2),
            at: f.point(10)?,
            scale: [f.number(41, 1.0)?, f.number(42, 1.0)?, f.number(43, 1.0)?].map(|s| if s == 0.0 { 1.0 } else { s }),
            rotation: f.number(50, 0.0)?,
            columns: f.integer(70, 1).max(1),
            rows: f.integer(71, 1).max(1),
            spacing: [f.number(44, 0.0)?, f.number(45, 0.0)?],
            attributes,
        })))
    })();
    result.map_or(Parsed::Damaged, Parsed::Entity)
}

fn text(f: &Fields, vertical: i32) -> Option<Kind> {
    let flags = f.integer(71, 0);
    let content = f.string(1);
    Some(Kind::Text(Box::new(Text {
        content,
        at: f.point(10)?,
        second: f.point(11),
        height: f.number(40, 1.0).filter(|h| *h > 0.0)?,
        rotation: f.number(50, 0.0)?,
        width: f.number(41, 1.0).filter(|w| (0.001..=1000.0).contains(w)).unwrap_or(1.0),
        oblique: f.number(51, 0.0)?,
        mirrored: [flags & 2 != 0, flags & 4 != 0],
        align: [f.integer(72, 0), f.integer(vertical, 0)],
        style: style_of(f),
    })))
}

fn mtext(f: &Fields) -> Option<Kind> {
    // The later one of direction and angle counts.
    let mut direction = [1.0, 0.0, 0.0];
    for t in f.tags {
        if t.code == 11 {
            direction = f.point(11)?;
        } else if t.code == 50 {
            let (s, c) = crate::geom::radians(t.number()?).sin_cos();
            direction = [c, s, 0.0];
        }
    }
    Some(Kind::MText(Box::new(MText {
        content: f.long_string(),
        at: f.point(10)?,
        direction,
        height: f.number(40, 1.0).filter(|h| *h > 0.0)?,
        width: f.number(41, 0.0)?,
        attachment: f.integer(71, 1),
        line_spacing: f.number(44, 1.0)?.clamp(0.25, 4.0),
        style: style_of(f),
        columns: None,
    })))
}

/// From the object inside of MTEXT that files since 2018 have.
fn columns(tags: &[Tag], text: &mut MText) {
    let f = Fields { tags, code_page: CodePage::new("", "") };
    let number = |code: i32| f.number(code, 0.0).unwrap_or(0.0).max(0.0);
    let kind = f.integer(71, 0);
    if !(1..=2).contains(&kind) || number(44) <= 0.0 {
        return;
    }
    let mut heights = f.numbers(46).unwrap_or_default();
    if heights.iter().all(|h| *h <= 0.0) {
        heights = vec![number(41)];
    }
    text.width = number(44);
    // 0: as many as needed.
    let count = usize::try_from(f.integer(72, 0)).ok().filter(|n| *n > 0).unwrap_or(1000).min(1000);
    text.columns = Some(Columns { count, gutter: number(45), heights });
}

fn tolerance(f: &Fields, d: &Document) -> Option<Kind> {
    // Shown as text: the symbols of the frame come from a special font.
    let content = f.string(1).replace("%%v", " | ").replace("^J", "\\P");
    Some(Kind::MText(Box::new(MText {
        content,
        at: f.point(10)?,
        direction: f.point(11).unwrap_or([1.0, 0.0, 0.0]),
        height: d.text_size,
        width: 0.0,
        attachment: 4,
        line_spacing: 1.0,
        style: "STANDARD".into(),
        columns: None,
    })))
}

fn face(f: &Fields, flat: bool) -> Option<Kind> {
    let (a, b, c) = (f.point(10)?, f.point(11)?, f.point(12)?);
    let last = if f.find(13).is_some() { f.point(13)? } else { c };
    let hidden = if flat { 0 } else { f.integer(70, 0) as u8 & 15 };
    let corners = if flat { [a, b, last, c] } else { [a, b, c, last] };
    Some(Kind::Face(Box::new((corners, hidden, flat, f.number(39, 0.0)?))))
}

fn mesh(f: &Fields) -> Option<Kind> {
    let mut mesh = Mesh { vertices: f.points(10)?, faces: vec![] };
    // 93 is the length of the list that follows in 90: a count, then its vertices.
    let start = f.tags.iter().position(|t| t.code == 93)?;
    let length = usize::try_from(f.tags[start].integer()?).ok()?;
    let mut list = f.tags[start + 1..].iter().take_while(|t| t.code == 90).take(length).map(|t| t.integer().unwrap_or(-1));
    while let Some(n) = list.next() {
        let n = usize::try_from(n).ok()?;
        let corners: Vec<u32> = list.by_ref().take(n).map(|i| u32::try_from(i).unwrap_or(u32::MAX)).collect();
        if corners.len() == n && n > 2 {
            mesh.faces.push((corners, 0));
        }
    }
    Some(Kind::Mesh(Box::new(mesh)))
}

fn path_of(points: Vec<Vec3>) -> Path {
    Path { vertices: points.into_iter().map(|point| PathVertex { point, ..PathVertex::default() }).collect(), ..Path::default() }
}

fn leader(f: &Fields) -> Option<Kind> {
    let mut path = path_of(f.points(10)?);
    path.smooth = f.integer(72, 0) == 1;
    (path.vertices.len() > 1).then(|| Kind::Leader(Box::new(path), if f.integer(71, 1) == 0 { 0.0 } else { 1.0 }))
}

fn multileader(f: &Fields) -> Option<Kind> {
    #[derive(PartialEq)]
    enum In {
        Object,
        Context,
        Leader,
        Line,
    }
    let mut state = In::Object;
    let mut result = MultiLeader { arrow: 1.0, ..MultiLeader::default() };
    let mut content = None;
    let mut text = MText {
        content: String::new(),
        at: [0.0; 3],
        direction: [1.0, 0.0, 0.0],
        height: 0.0,
        width: 0.0,
        attachment: 1,
        line_spacing: 1.0,
        style: "STANDARD".into(),
        columns: None,
    };
    // The end of the horizontal piece, and the lines that lead there.
    let (mut landing, mut dogleg, mut length) = (None, [0.0; 3], 0.0);
    let mut first = 0;
    for t in f.tags {
        let axis = |p: &mut Vec3, base: i32| -> Option<()> {
            p[((t.code - base) / 10) as usize] = t.number()?;
            Some(())
        };
        match (&state, t.code) {
            (In::Object, 300) => state = In::Context,
            (In::Object, 42) => result.arrow = t.number()?,
            (In::Context, 302) => {
                state = In::Leader;
                (landing, dogleg, length, first) = (None, [0.0; 3], 0.0, result.lines.len());
            }
            (In::Context, 301) => state = In::Object,
            (In::Context, 304) => content = Some(f.code_page.decode(t.bytes())),
            (In::Context, 41) => text.height = t.number()?,
            (In::Context, 12 | 22 | 32) => axis(&mut text.at, 12)?,
            (In::Context, 13 | 23 | 33) => axis(&mut text.direction, 13)?,
            (In::Context, 43) => text.width = t.number()?,
            (In::Context, 171) => text.attachment = t.integer().unwrap_or(1).clamp(1, 3),
            (In::Leader, 304) => {
                state = In::Line;
                result.lines.push(vec![]);
            }
            (In::Leader, 10 | 20 | 30) => axis(landing.get_or_insert([0.0; 3]), 10)?,
            (In::Leader, 11 | 21 | 31) => axis(&mut dogleg, 11)?,
            (In::Leader, 40) => length = t.number()?,
            (In::Leader, 303) => {
                state = In::Context;
                if let Some(end) = landing {
                    for line in &mut result.lines[first..] {
                        line.push(end);
                        line.push(crate::geom::add(end, dogleg, length));
                    }
                }
            }
            (In::Line, 10) => result.lines.last_mut()?.push([t.number()?, 0.0, 0.0]),
            (In::Line, 20 | 30) => axis(result.lines.last_mut()?.last_mut()?, 10)?,
            (In::Line, 305) => state = In::Leader,
            _ => {}
        }
    }
    if let Some(content) = content.filter(|_| text.height > 0.0) {
        text.content = content;
        result.text = Some(Box::new(text));
    }
    (!result.lines.is_empty() || result.text.is_some()).then(|| Kind::MultiLeader(Box::new(result)))
}

fn mline(f: &Fields) -> Option<Kind> {
    // Vertices are in 11; the directions of the corner lines in 13, and the
    // offsets of each element along them come first in its list in 41.
    let mut corners: Vec<(Vec3, Vec3, Vec<f64>)> = vec![];
    let mut fresh = false;
    for t in f.tags {
        match t.code {
            11 => corners.push(([t.number()?, 0.0, 0.0], [0.0; 3], vec![])),
            21 | 31 => corners.last_mut()?.0[(t.code / 10 - 1) as usize] = t.number()?,
            13 | 23 | 33 => {
                if let Some(c) = corners.last_mut() {
                    c.1[(t.code / 10 - 1) as usize] = t.number()?;
                }
            }
            74 => fresh = true,
            41 if fresh => {
                fresh = false;
                if let Some(c) = corners.last_mut() {
                    c.2.push(t.number()?);
                }
            }
            _ => {}
        }
    }
    let elements = corners.iter().map(|c| c.2.len()).min()?;
    let mut mesh = MultiLeader::default();
    for e in 0..elements.max(1) {
        let mut line: Vec<Vec3> = corners.iter().map(|(p, m, o)| crate::geom::add(*p, *m, o.get(e).copied().unwrap_or(0.0))).collect();
        if f.integer(71, 0) & 2 != 0 {
            line.extend(line.first().copied());
        }
        mesh.lines.push(line);
    }
    Some(Kind::MultiLeader(Box::new(mesh)))
}

fn plain_dimension(f: &Fields) -> Parsed {
    let kind = f.integer(70, 0) & 15;
    if kind > 1 {
        return Parsed::Unsupported;
    }
    let result = (|| {
        let angle = if kind == 0 { Some(f.number(50, 0.0)?) } else { None };
        let (from, to, line) = (f.point(13)?, f.point(14)?, f.point(10)?);
        Some(Kind::PlainDimension(Box::new(PlainDimension { from, to, line, angle, text: f.string(1) })))
    })();
    result.map_or(Parsed::Damaged, Parsed::Entity)
}

fn hatch(f: &Fields) -> Option<Kind> {
    let mut h = Hatch { solid: f.integer(70, 0) == 1, ..Hatch::default() };
    let mut tags = f.tags.iter().peekable();
    // Everything before the boundaries.
    while let Some(t) = tags.next_if(|t| t.code != 91) {
        if t.code == 30 {
            h.elevation = t.number()?;
        }
    }
    tags.next()?;
    while let Some(start) = tags.next_if(|t| t.code == 92) {
        let polyline = start.integer()? & 2 != 0;
        let mut edges = vec![];
        if polyline {
            let (mut vertices, mut closed) = (vec![], true);
            while let Some(t) = tags.next_if(|t| t.code != 97 && t.code != 92 && t.code != 75) {
                match t.code {
                    73 => closed = t.integer()? != 0,
                    10 => vertices.push(PathVertex { point: [t.number()?, 0.0, 0.0], ..PathVertex::default() }),
                    20 => vertices.last_mut()?.point[1] = t.number()?,
                    42 => vertices.last_mut()?.bulge = t.number()?,
                    _ => {}
                }
            }
            edges.push(Edge::Polyline(vertices, closed));
        } else {
            tags.next_if(|t| t.code == 93);
            let mut other_angles = vec![];
            while let Some(kind) = tags.next_if(|t| t.code == 72) {
                let mut own = vec![];
                // The fit data of a spline also starts with 97; it is not needed.
                while let Some(t) = tags.next_if(|t| t.code != 72 && t.code != 92 && t.code != 97 && t.code != 75) {
                    own.push(*t);
                }
                let own = Fields { tags: &own, code_page: f.code_page };
                if let Some((edge, other)) = edge(kind.integer()?, &own) {
                    other_angles.extend(other.map(|o| (edges.len(), o)));
                    edges.push(edge);
                }
                if kind.integer() == Some(4) {
                    while tags.next_if(|t| matches!(t.code, 97 | 11 | 21 | 12 | 22 | 13 | 23)).is_some() {}
                }
            }
            connect(&mut edges, other_angles);
        }
        // The objects that the boundary came from.
        while tags.next_if(|t| t.code == 97 || t.code == 330).is_some() {}
        h.loops.push(edges);
    }
    let mut colors = 0;
    for t in tags {
        match t.code {
            75 => h.style = t.integer().unwrap_or(0),
            53 => h.pattern.push(PatternLine { angle: t.number()?, ..PatternLine::default() }),
            43 | 44 | 45 | 46 | 49 => {
                let Some(p) = h.pattern.last_mut() else { continue };
                let n = t.number()?;
                match t.code {
                    43 => p.base[0] = n,
                    44 => p.base[1] = n,
                    45 => p.offset[0] = n,
                    46 => p.offset[1] = n,
                    _ => p.dashes.push(n),
                }
            }
            // A gradient appears as the average of its colors.
            421 => {
                let [r, g, b] = rgb(t.integer()?);
                h.gradient = Some(match h.gradient {
                    Some(old) if colors > 0 => [(old[0] / 2) + r / 2, (old[1] / 2) + g / 2, (old[2] / 2) + b / 2],
                    _ => [r, g, b],
                });
                colors += 1;
            }
            _ => {}
        }
    }
    Some(Kind::Hatch(Box::new(h)))
}

/// An arc of an ellipse also gets the angles of its other possible meaning.
fn edge(kind: i64, f: &Fields) -> Option<(Edge, Option<(f64, f64)>)> {
    let flat = |code: i32| f.point(code).map(|p| [p[0], p[1]]);
    // Clockwise edges have their angles measured the other way round.
    let angles = |to_radians: f64| -> Option<(f64, f64)> {
        let (a, b) = (f.number(50, 0.0)? * to_radians, f.number(51, 360.0)? * to_radians);
        let b = if (b - a).abs() >= std::f64::consts::TAU - 1e-6 { a + std::f64::consts::TAU } else { crate::geom::after(a, b) };
        Some(if f.integer(73, 1) == 0 { (-a, -b) } else { (a, b) })
    };
    let degrees = std::f64::consts::PI / 180.0;
    let mut other = None;
    let edge = match kind {
        1 => Some(Edge::Line(flat(10)?, flat(11)?)),
        2 => {
            let r = f.number(40, 0.0)?;
            let (a, b) = angles(degrees)?;
            Some(Edge::Arc(flat(10)?, [r, 0.0], [0.0, r], a, b))
        }
        3 => {
            let (axis, ratio) = (flat(11)?, f.number(40, 1.0)?);
            let (mut a, mut b) = angles(degrees)?;
            if ratio > 0.0 && (b - a).abs() < std::f64::consts::TAU - 1e-6 {
                // True angles in the drawing, and not the parameter of the curve.
                other = Some((a, b));
                let parameter = |a: f64| (a.sin() / ratio).atan2(a.cos());
                let sweep = crate::geom::after(parameter(a) * (b - a).signum(), parameter(b) * (b - a).signum()) - parameter(a) * (b - a).signum();
                let sign = (b - a).signum();
                a = parameter(a);
                b = a + sweep * sign;
            }
            Some(Edge::Arc(flat(10)?, axis, [-axis[1] * ratio, axis[0] * ratio], a, b))
        }
        4 => Some(Edge::Spline {
            degree: usize::try_from(f.integer(94, 3)).ok()?,
            knots: f.numbers(40)?,
            points: f.points(10)?,
            weights: f.numbers(42)?,
        }),
        _ => None,
    };
    edge.map(|e| (e, other))
}

/// Some programs write the parameter of the curve instead of the angle. Takes
/// what fits to the edges before and after.
fn connect(edges: &mut [Edge], other_angles: Vec<(usize, (f64, f64))>) {
    let ends = |e: &Edge| -> Option<[[f64; 2]; 2]> {
        match e {
            Edge::Line(a, b) => Some([*a, *b]),
            Edge::Arc(c, x, y, a, b) => Some([a, b].map(|t| [0, 1].map(|k| c[k] + x[k] * t.cos() + y[k] * t.sin()))),
            Edge::Spline { points, .. } => Some([points.first()?, points.last()?].map(|p| [p[0], p[1]])),
            Edge::Polyline(..) => None,
        }
    };
    let n = edges.len();
    for (i, (a, b)) in other_angles {
        let Edge::Arc(c, x, y, ..) = edges[i] else { continue };
        let changed = Edge::Arc(c, x, y, a, b);
        let near: Vec<[f64; 2]> = [(i + n - 1) % n, (i + 1) % n].iter().filter(|j| **j != i).filter_map(|j| ends(&edges[*j])).flatten().collect();
        let gap = |e: &Edge| -> f64 {
            let to = |p: [f64; 2]| near.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1])).fold(f64::INFINITY, f64::min);
            ends(e).map_or(f64::INFINITY, |[p, q]| to(p) + to(q))
        };
        if gap(&changed) < gap(&edges[i]) * 0.5 {
            edges[i] = changed;
        }
    }
}
