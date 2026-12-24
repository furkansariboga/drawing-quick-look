//! Small drawings, written as "code=value;code=value;…". In a value, ~ stands for a semicolon.
#![allow(dead_code)] // every test file uses a part of this

use drawing_core::{load_bytes, LoadOptions, Model, Result};

pub fn file(tags: &str) -> Vec<u8> {
    let mut out = String::new();
    for t in tags.split(';').map(str::trim).filter(|t| !t.is_empty()) {
        let (code, value) = t.split_once('=').unwrap();
        out += &format!("{code:>3}\n{}\n", value.replace('~', ";"));
    }
    out.into_bytes()
}
pub fn section(name: &str, tags: &str) -> String {
    format!("0=SECTION;2={name};{tags};0=ENDSEC;")
}
pub fn entities(tags: &str) -> Vec<u8> {
    file(&(section("ENTITIES", tags) + "0=EOF"))
}
pub fn block(name: &str, tags: &str) -> String {
    format!("0=BLOCK;8=0;2={name};70=0;10=0;20=0;{tags};0=ENDBLK;")
}
pub fn load(data: &[u8]) -> Result<Model> {
    check(load_bytes(data, &LoadOptions::default()))
}
/// A drawing with nothing but these entities.
pub fn draw(tags: &str) -> Result<Model> {
    load(&entities(tags))
}
/// With blocks, and layers as "name,color,flags".
pub fn draw_with(blocks: &str, layers: &[&str], tags: &str) -> Result<Model> {
    let layers: String = layers
        .iter()
        .map(|l| {
            let p: Vec<&str> = l.split(',').collect();
            format!("0=LAYER;2={};62={};70={};6=CONTINUOUS;", p[0], p[1], p[2])
        })
        .collect();
    let tables = section("TABLES", &format!("0=TABLE;2=LAYER;{layers}0=ENDTAB"));
    load(&file(&(tables + &section("BLOCKS", blocks) + &section("ENTITIES", tags) + "0=EOF")))
}

/// What holds for every result.
pub fn check(result: Result<Model>) -> Result<Model> {
    let m = result?;
    assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
    assert!(m.vertices.iter().flat_map(|v| v.position).all(f32::is_finite));
    assert!(m.segments.iter().flat_map(|s| s.a.into_iter().chain(s.b)).all(f32::is_finite));
    let colors = m.vertices.iter().map(|v| v.color).chain(m.segments.iter().map(|s| s.color));
    assert!(colors.into_iter().all(|c| ((c & 0xFFFF) as usize) < m.palette.len()));
    assert!(m.face_count + m.fill_count <= m.indices.len());
    assert!(m.face_count % 3 == 0 && m.fill_count % 3 == 0 && m.indices.len() % 3 == 0);
    assert!(m.size.iter().chain(&m.center).all(|c| c.is_finite()));
    Ok(m)
}

/// Both ends of every line, in the coordinates of the file.
pub fn lines(m: &Model) -> Vec<[[f64; 3]; 2]> {
    let place = |p: [f32; 3]| [0, 1, 2].map(|k| ((f64::from(p[k]) + m.center[k]) * 1e4).round() / 1e4);
    m.segments.iter().map(|s| [place(s.a), place(s.b)]).collect()
}
pub fn length(m: &Model) -> f64 {
    lines(m).iter().map(|[a, b]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()).sum()
}
/// Of the triangles in a range of indices, seen from above.
pub fn area(m: &Model, range: std::ops::Range<usize>) -> f64 {
    let p = |i: u32| m.vertices[i as usize].position.map(f64::from);
    m.indices[range]
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
        })
        .sum()
}

/// One of everything, for the tests with damage.
pub fn everything() -> Vec<u8> {
    let header = section("HEADER", "9=$ACADVER;1=AC1015;9=$DWGCODEPAGE;3=ANSI_1254;9=$INSUNITS;70=4;9=$LTSCALE;40=0.5");
    let tables = section(
        "TABLES",
        "0=TABLE;2=LTYPE;0=LTYPE;2=DASH;70=0;40=3;49=2;49=-1;49=0;49=-0.5;0=ENDTAB;0=TABLE;2=LAYER;0=LAYER;2=0;70=0;62=7;6=CONTINUOUS;\
         0=LAYER;2=A;70=0;62=3;6=DASH;0=ENDTAB;0=TABLE;2=STYLE;0=STYLE;2=S;3=times.ttf;41=0.9;50=10;0=ENDTAB",
    );
    let blocks = section(
        "BLOCKS",
        &(block("B", "0=LINE;8=0;10=0;20=0;11=4;21=3;0=CIRCLE;8=0;62=0;10=1;20=1;40=2")
            + &block("N", "0=INSERT;8=A;2=B;10=1;20=1;41=2;42=-1;50=30;70=3;71=2;44=5;45=6;0=TEXT;8=0;10=0;20=0;40=1;1=x")
            + &block("*D1", "0=LINE;8=0;10=0;20=0;11=9;21=0;0=SOLID;8=0;10=0;20=0;11=1;21=0;12=0;22=1;13=1;23=1")),
    );
    let mesh: String = (0..9).map(|i| format!("0=VERTEX;8=0;10={};20={};30={};70=64;", i % 3, i / 3, i % 2)).collect();
    let entities = section(
        "ENTITIES",
        &format!(
            "0=LINE;8=A;10=0;20=0;30=1;11=50;21=20;31=2;39=3;210=0;220=0.6;230=0.8;\
             0=POINT;8=0;10=1;20=2;0=CIRCLE;8=A;10=5;20=5;40=3;39=1;0=ARC;8=0;10=5;20=5;40=3;50=300;51=40;210=0;220=0;230=-1;\
             0=ELLIPSE;8=0;10=5;20=5;11=4;21=1;40=0.5;41=0;42=4;\
             0=SPLINE;8=0;70=4;71=3;40=0;40=0;40=0;40=0;40=1;40=2;40=2;40=2;40=2;41=1;41=2;41=1;41=1;41=1;10=0;20=0;10=1;20=4;10=3;20=4;10=5;20=1;10=8;20=0;\
             0=SPLINE;8=0;70=1;71=3;11=0;21=0;11=3;21=3;11=6;21=0;0=LWPOLYLINE;8=A;90=3;70=1;43=0;10=0;20=0;42=0.5;10=9;20=0;42=-1;10=9;20=9;\
             0=LWPOLYLINE;8=0;90=3;70=1;39=2;10=0;20=0;40=1;41=2;10=9;20=0;42=1;10=9;20=9;\
             0=POLYLINE;8=0;66=1;70=16;71=3;72=3;{mesh}0=SEQEND;\
             0=POLYLINE;8=0;66=1;70=64;0=VERTEX;70=192;10=0;20=0;0=VERTEX;70=192;10=1;20=0;30=3;0=VERTEX;70=192;10=1;20=1;0=VERTEX;70=128;10=0;20=0;71=1;72=-2;73=3;0=SEQEND;\
             0=TEXT;8=0;10=1;20=1;40=2;1=%%cAb\u{11f};50=20;41=0.8;51=10;72=4;11=5;21=5;7=S;71=2;0=TEXT;8=0;10=1;20=1;40=2;1=fit;72=5;11=9;21=9;\
             0=MTEXT;8=0;10=1;20=1;40=2;41=12;71=5;1={{\\fArial|b1~Bold}} \\C1~\\H2x~words to wrap\\P\\S1/2~ \\U+0130\\pxqc~end;11=1;21=1;44=1.2;\
             0=INSERT;8=A;66=1;2=N;10=20;20=20;50=45;41=0.5;0=ATTRIB;8=0;10=1;20=1;40=1;1=t;2=T;70=0;0=SEQEND;\
             0=HATCH;8=0;10=0;20=0;30=0;2=SOLID;70=1;91=2;92=3;72=1;73=1;93=3;10=0;20=0;42=0.3;10=9;20=0;42=0;10=9;20=9;42=0;97=0;\
             92=1;93=3;72=1;10=3;20=1;11=6;21=1;72=2;10=5;20=1;40=1;50=0;51=90;73=1;72=1;10=5;20=2;11=3;21=1;97=0;75=0;76=1;98=0;\
             0=HATCH;8=A;10=0;20=0;30=0;2=P;70=0;91=1;92=1;93=2;72=3;10=5;20=5;11=4;21=0;40=0.5;50=0;51=360;73=0;\
             72=4;94=2;73=0;74=0;95=6;96=3;40=0;40=0;40=0;40=1;40=1;40=1;10=0;20=0;10=3;20=3;10=5;20=0;97=0;75=0;76=1;52=0;41=1;77=0;78=2;\
             53=45;43=0;44=0;45=-0.5;46=0.5;79=2;49=1;49=-0.5;53=0;43=0;44=0;45=0;46=1;79=0;98=0;\
             0=SOLID;8=0;10=0;20=0;11=5;21=0;12=0;22=5;13=5;23=5;39=1;0=3DFACE;8=0;10=0;20=0;30=0;11=5;21=0;31=1;12=5;22=5;32=2;13=0;23=5;33=1;70=2;\
             0=MESH;8=0;92=4;10=0;20=0;30=0;10=3;20=0;30=0;10=3;20=3;30=1;10=0;20=3;30=2;93=5;90=4;90=0;90=1;90=2;90=3;94=0;\
             0=DIMENSION;8=0;2=*D1;70=32;10=1;20=1;0=DIMENSION;8=0;70=0;50=30;10=9;20=9;13=0;23=0;14=9;24=1;1=<> mm;\
             0=LEADER;8=0;71=1;72=1;10=0;20=0;10=5;20=5;10=9;20=5;\
             0=MULTILEADER;8=0;300=CONTEXT_DATA{{;10=5;20=5;41=2;304=note;12=6;22=6;13=1;23=0;43=0;171=1;302=LEADER{{;10=5;20=5;11=1;21=0;40=2;304=LEADER_LINE{{;10=0;20=0;305=}};303=}};301=}};42=1;\
             0=MLINE;8=0;71=1;11=0;21=0;12=1;22=0;13=0;23=1;74=1;41=0.5;75=0;11=9;21=0;12=1;22=0;13=0;23=1;74=1;41=0.5;75=0;\
             0=XLINE;8=0;10=1;20=1;11=1;21=2;0=RAY;8=0;10=1;20=1;11=1;21=0;0=TOLERANCE;8=0;10=1;20=1;1=a%%vb;11=1;21=0;0=3DSOLID;8=0;70=1;1=abc"
        ),
    );
    let mut data = file(&(header + &tables + &blocks + &entities + "0=EOF"));
    // As a program in Turkey wrote it: not UTF-8.
    let at = data.windows(2).position(|w| w == "\u{11f}".as_bytes()).unwrap();
    data.splice(at..at + 2, [0xf0]);
    data
}

/// The same tags as a binary file.
pub fn binary(text: &[u8], wide: bool) -> Vec<u8> {
    let mut out = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
    let lines: Vec<&[u8]> = text.split(|&b| b == b'\n').collect();
    for pair in lines.chunks_exact(2) {
        let code: i32 = std::str::from_utf8(pair[0]).unwrap().trim().parse().unwrap();
        let number = || std::str::from_utf8(pair[1]).unwrap().parse::<f64>().unwrap();
        if wide {
            out.extend((code as i16).to_le_bytes());
        } else if code < 255 {
            out.push(code as u8);
        } else {
            out.push(255);
            out.extend((code as i16).to_le_bytes());
        }
        match code {
            10..=59 | 210..=239 => out.extend(number().to_le_bytes()),
            60..=79 | 170..=179 => out.extend((number() as i16).to_le_bytes()),
            90..=99 => out.extend((number() as i32).to_le_bytes()),
            _ => {
                out.extend(pair[1]);
                out.push(0);
            }
        }
    }
    out
}

/// xorshift: the same damage in every run.
pub struct Random(pub u64);
impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % n.max(1)
    }
}

/// A damaged copy.
pub fn damage(good: &[u8], random: &mut Random) -> Vec<u8> {
    let mut s = good.to_vec();
    match random.below(6) {
        0 => s.truncate(random.below(good.len())),
        1 => {
            let start = random.below(s.len());
            let end = (start + 1 + random.below(60)).min(s.len());
            s.drain(start..end);
        }
        2 => {
            // A part of the file, once more somewhere else.
            let start = random.below(s.len());
            let end = (start + 1 + random.below(600)).min(s.len());
            let part = s[start..end].to_vec();
            let at = random.below(s.len());
            s.splice(at..at, part);
        }
        3 | 4 if !good.starts_with(b"AutoCAD") => {
            // Lines with other numbers or words.
            const NASTY: &[&str] = &[
                "0", "1", "-1", "2", "7", "70", "1e308", "-1e300", "1e15", "1e-300", "nan", "inf", "32767", "2147483647", "-2147483648",
                "9223372036854775807", "99999999999999999999", "", "  10", "INSERT", "POLYLINE", "HATCH", "N", "B", "SECTION", "ENDSEC", "EOF", "BLOCK", "0.0000001", "360",
            ];
            let mut lines: Vec<&[u8]> = s.split(|&b| b == b'\n').collect();
            for _ in 0..=random.below(6) {
                let i = random.below(lines.len());
                lines[i] = NASTY[random.below(NASTY.len())].as_bytes();
            }
            s = lines.join(&b'\n');
        }
        kind => {
            for _ in 0..=random.below(8) {
                let i = random.below(s.len());
                let likely = b"0-9.<>/\"\n e\\;%{}^";
                s[i] = if kind == 5 { random.below(256) as u8 } else { likely[random.below(likely.len())] };
            }
        }
    }
    s
}
