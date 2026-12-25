//! What each kind of object looks like.
mod fixtures;

use drawing_core::color::Paint;
use drawing_core::{load_bytes, raster, Error, LoadOptions, Model, DOT};
use fixtures::{area, block, draw, draw_with, entities, file, length, lines, section};
use std::f64::consts::PI;

#[track_caller]
fn near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() < tolerance, "{a} is not {b}");
}
fn paint_of_line(m: &Model, i: usize) -> Paint {
    m.palette[(m.segments[i].color & 0xFFFF) as usize]
}

#[test]
fn a_line_with_its_unit() {
    let data = file(&(section("HEADER", "9=$INSUNITS;70=1") + &section("ENTITIES", "0=LINE;8=0;10=10;20=20;11=13;21=24") + "0=EOF"));
    let m = fixtures::load(&data).unwrap();
    assert_eq!((m.size, m.unit, m.is_3d, &m.note[..]), ([3.0, 4.0, 0.0], "in", false, ""));
    assert_eq!(lines(&m), [[[10.0, 20.0, 0.0], [13.0, 24.0, 0.0]]]);
}

#[test]
fn circles_and_arcs() {
    let m = draw("0=CIRCLE;10=1;20=2;40=5").unwrap();
    near(length(&m), 10.0 * PI, 1e-2);
    near(m.size[0], 10.0, 1e-4);
    // From 270 over 0 to 90 degrees.
    let m = draw("0=ARC;10=0;20=0;40=5;50=270;51=90").unwrap();
    near(length(&m), 5.0 * PI, 1e-2);
    near(m.size[0], 5.0, 1e-9);
    // Seen from behind, it opens to the other side.
    let m = draw("0=ARC;10=0;20=0;40=5;50=270;51=90;210=0;220=0;230=-1").unwrap();
    near(m.center[0], -2.5, 1e-9);
}

#[test]
fn ellipses() {
    let m = draw("0=ELLIPSE;10=0;20=0;11=0;21=6;40=0.5;41=0;42=6.283185307179586").unwrap();
    near(m.size[0], 6.0, 1e-3);
    near(m.size[1], 12.0, 1e-3);
    let half = draw("0=ELLIPSE;10=0;20=0;11=6;21=0;40=0.5;41=0;42=3.141592653589793").unwrap();
    near(half.size[1], 3.0, 1e-3);
    near(half.center[1], 1.5, 1e-3);
}

#[test]
fn polylines() {
    let m = draw("0=LWPOLYLINE;90=3;70=1;10=0;20=0;10=3;20=0;10=3;20=4").unwrap();
    near(length(&m), 12.0, 1e-6);
    // Two half circles make a slot end.
    let m = draw("0=LWPOLYLINE;90=2;70=1;10=0;20=0;42=1;10=2;20=0;42=1").unwrap();
    near(length(&m), 2.0 * PI, 1e-2);
    near(m.size[1], 2.0, 1e-3);
    let old = draw("0=POLYLINE;66=1;70=8;0=VERTEX;10=0;20=0;30=0;0=VERTEX;10=0;20=3;30=4;0=SEQEND;0=POINT;10=9;20=0").unwrap();
    near(length(&old), 5.0, 1e-6);
    assert!(old.is_3d);
}

#[test]
fn wide_polylines_become_areas() {
    let m = draw("0=LWPOLYLINE;90=3;70=0;43=2;10=0;20=0;10=10;20=0;10=10;20=10").unwrap();
    // Two strips that meet in the corner.
    near(area(&m, 0..m.indices.len()), 40.0, 1e-3);
    near(m.size[0], 11.0, 1e-5);
}

#[test]
fn splines() {
    let bezier = "0=SPLINE;70=8;71=3;40=0;40=0;40=0;40=0;40=1;40=1;40=1;40=1;10=0;20=0;10=0;20=4;10=4;20=4;10=4;20=0";
    let m = draw(bezier).unwrap();
    near(m.size[0], 4.0, 1e-9);
    near(m.size[1], 3.0, 1e-3);
    assert!(draw("0=SPLINE;70=8;71=3;11=0;21=0;11=3;21=1;11=5;21=0").is_ok());
    // Too few knots: left out, and the user is told.
    let m = draw("0=SPLINE;71=3;40=0;10=0;20=0;10=1;20=1;0=POINT;10=0;20=0").unwrap();
    assert_eq!(m.note, "Left out: 1 damaged object.");
}

#[test]
fn blocks() {
    let b = block("B", "0=LINE;8=0;10=0;20=0;11=1;21=0").replace("10=0;20=0;0=LINE", "10=1;20=0;0=LINE");
    let m = draw_with(&b, &[], "0=INSERT;8=0;2=b;10=10;20=5;41=2;50=90").unwrap();
    // The base point is the far end of the line.
    assert_eq!(lines(&m), [[[10.0, 3.0, 0.0], [10.0, 5.0, 0.0]]]);
    let m = draw_with(&b, &[], "0=INSERT;8=0;2=B;10=0;20=0;70=4;71=3;44=10;45=20").unwrap();
    assert_eq!(m.segments.len(), 12);
    assert_eq!(m.size, [31.0, 40.0, 0.0]);
    let outer = block("O", "0=INSERT;8=0;2=B;10=0;20=0;41=3;0=INSERT;8=0;2=B;10=5;20=0;42=-1");
    let m = draw_with(&(b + &outer), &[], "0=INSERT;8=0;2=O;10=0;20=0;41=2").unwrap();
    near(length(&m), 8.0, 1e-6);
    let m = draw_with("", &[], "0=INSERT;8=0;2=GONE;10=0;20=0;0=POINT;10=0;20=0").unwrap();
    assert_eq!(m.note, "Not shown: 1 × missing block.");
}

#[test]
fn colors_from_layers_and_blocks() {
    let b = block("B", "0=LINE;8=0;10=0;20=0;11=1;21=0;0=LINE;8=0;62=0;10=0;20=0;11=1;21=0;0=LINE;8=C;10=0;20=0;11=1;21=0;0=LINE;8=0;420=1193046;10=0;20=0;11=1;21=0");
    let m = draw_with(&b, &["A,1,0", "C,5,0"], "0=INSERT;8=A;62=3;2=B;10=0;20=0;0=LINE;8=0;10=0;20=0;11=1;21=0").unwrap();
    let line = Paint::Line;
    assert_eq!(
        (0..5).map(|i| paint_of_line(&m, i)).collect::<Vec<_>>(),
        // By the layer of the insert, by block, by its own layer, true color, and black or white.
        [line([255, 0, 0]), line([0, 255, 0]), line([0, 0, 255]), line([0x12, 0x34, 0x56]), Paint::Foreground]
    );
}

#[test]
fn layers_that_are_off_or_frozen() {
    let on = "0=LINE;8=ON;10=0;20=0;11=1;21=0;";
    let layers = ["ON,1,0", "OFF,-1,0", "ICE,1,1"];
    let b = block("B", &format!("{on}0=LINE;8=0;10=0;20=0;11=1;21=0"));
    let count = |tags: &str| draw_with(&b, &layers, &format!("{on}{tags}")).unwrap().segments.len();
    assert_eq!(count("0=LINE;8=OFF;10=0;20=0;11=1;21=0;0=LINE;8=ice;10=0;20=0;11=1;21=0;0=LINE;8=ON;60=1;10=0;20=0;11=9;21=0"), 1);
    // Off hides what is on layer 0 of a block, frozen hides all of it.
    assert_eq!(count("0=INSERT;8=OFF;2=B;10=0;20=0"), 2);
    assert_eq!(count("0=INSERT;8=ICE;2=B;10=0;20=0"), 1);
}

#[test]
fn line_types() {
    let tables = section("TABLES", "0=TABLE;2=LTYPE;0=LTYPE;2=D;40=2;49=1;49=-1;0=ENDTAB");
    let get = |tags: &str| fixtures::load(&file(&(tables.clone() + &section("ENTITIES", tags) + "0=EOF"))).unwrap();
    let m = get("0=LINE;8=0;6=d;10=0;20=0;11=20;21=0");
    assert_eq!(m.segments.len(), 10);
    near(length(&m), 10.0, 1e-5);
    near(length(&get("0=LINE;8=0;6=D;48=2;10=0;20=0;11=20;21=0")), 10.0, 1e-5);
    // Too short, and far too long to show any gaps.
    assert_eq!(get("0=LINE;8=0;6=D;10=0;20=0;11=1.5;21=0").segments.len(), 1);
    assert_eq!(get("0=LINE;8=0;6=D;10=0;20=0;11=1000000;21=0").segments.len(), 1);
}

#[test]
fn hatches() {
    let ring = "0=HATCH;10=0;20=0;30=0;2=SOLID;70=1;91=2;92=3;72=0;73=1;93=4;10=0;20=0;10=10;20=0;10=10;20=10;10=0;20=10;97=0;\
                92=1;93=1;72=2;10=5;20=5;40=3;50=0;51=360;73=1;97=0;75=0;76=1;98=0";
    let m = draw(ring).unwrap();
    near(area(&m, 0..m.fill_count), 100.0 - 9.0 * PI, 1e-2);
    // Edges that don't follow each other's direction.
    let mixed = "0=HATCH;30=0;2=SOLID;70=1;91=1;92=1;93=3;72=1;10=4;20=0;11=0;21=0;72=1;10=4;20=0;11=4;21=3;72=1;10=0;20=0;11=4;21=3;97=0;75=0";
    let m = draw(mixed).unwrap();
    near(area(&m, 0..m.fill_count), 6.0, 1e-3);
    // A clockwise quarter: AutoCAD mirrors its angles.
    let quarter = "0=HATCH;30=0;2=SOLID;70=1;91=1;92=1;93=3;72=1;10=0;20=0;11=2;21=0;72=2;10=0;20=0;40=2;50=0;51=90;73=0;72=1;10=0;20=-2;11=0;21=0;97=0;75=0";
    let m = draw(quarter).unwrap();
    near(area(&m, 0..m.fill_count), PI, 1e-2);
    near(m.center[1], -1.0, 1e-3);
}

#[test]
fn faces_and_meshes() {
    let flat = draw("0=3DFACE;10=0;20=0;11=2;21=0;12=2;22=2;13=0;23=2").unwrap();
    assert_eq!((flat.segments.len(), flat.indices.len(), flat.is_3d), (4, 0, false)); // only its outline
    let m = draw("0=3DFACE;10=0;20=0;30=0;11=2;21=0;31=0;12=2;22=2;32=5;13=0;23=2;33=5;70=1").unwrap();
    assert_eq!((m.segments.len(), m.face_count, m.is_3d), (3, 6, true));
    let grid: String = (0..4).map(|i| format!("0=VERTEX;70=64;10={};20={};30={i};", i % 2, i / 2)).collect();
    let m = draw(&format!("0=POLYLINE;66=1;70=16;71=2;72=2;{grid}0=SEQEND")).unwrap();
    assert_eq!((m.segments.len(), m.face_count), (4, 6));
}

#[test]
fn thickness_makes_walls() {
    let m = draw("0=LINE;10=0;20=0;11=4;21=0;39=3").unwrap();
    assert_eq!((m.size, m.face_count, m.segments.len()), ([4.0, 0.0, 3.0], 6, 4));
}

#[test]
fn texts() {
    // Without a font, each character is a box: 0.05 to 0.65 of 0.75, as high as a capital.
    let m = draw("0=TEXT;10=100;20=50;40=10;1=ab").unwrap();
    near(m.size[0], 13.5, 1e-3);
    near(m.size[1], 10.0, 1e-3);
    near(m.center[1], 55.0, 1e-3);
    let m = draw("0=TEXT;10=0;20=0;40=10;1=ab;72=1;73=2;11=100;21=50").unwrap();
    near(m.center[0], 99.75, 1e-3);
    near(m.center[1], 50.0, 1e-3);
    let m = draw("0=TEXT;10=0;20=0;40=10;1=abcd;50=90").unwrap();
    assert!(m.size[1] > 2.0 * m.size[0]);
    let m = draw("0=TEXT;10=0;20=0;40=10;1=ab;72=5;11=150;21=0").unwrap();
    near(m.size[0], 135.0, 1e-2);
    near(m.size[1], 10.0, 1e-3);
    let m = draw("0=MTEXT;10=0;20=0;40=2;71=1;1=a\\Pb").unwrap();
    near(m.size[1], 2.0 + 10.0 / 3.0, 1e-3);
    near(m.center[1], -m.size[1] / 2.0, 1e-3);
}

#[test]
fn attributes_are_shown_and_their_templates_are_not() {
    let b = block("B", "0=ATTDEF;8=0;10=0;20=0;40=1;1=default;2=T;70=0;0=POINT;8=0;10=0;20=0");
    let get = |tags: &str| draw_with(&b, &[], tags).unwrap().indices.len();
    assert_eq!(get("0=INSERT;8=0;2=B;10=0;20=0"), 0);
    assert_eq!(get("0=INSERT;8=0;66=1;2=B;10=0;20=0;0=ATTRIB;8=0;10=0;20=0;40=1;1=ab;2=T;70=0;0=SEQEND"), 12);
    assert_eq!(get("0=INSERT;8=0;66=1;2=B;10=0;20=0;0=ATTRIB;8=0;10=0;20=0;40=1;1=ab;2=T;70=1;0=SEQEND"), 0);
}

#[test]
fn dimensions() {
    let b = block("*D1", "0=LINE;8=0;10=7;20=7;11=9;21=7");
    let m = draw_with(&b, &[], "0=DIMENSION;8=0;2=*D1;10=100;20=100;70=32").unwrap();
    assert_eq!(lines(&m), [[[7.0, 7.0, 0.0], [9.0, 7.0, 0.0]]]);
    let m = draw("0=DIMENSION;8=0;2=*D9;70=0;50=0;10=10;20=5;13=0;23=0;14=10;24=1").unwrap();
    assert_eq!(m.segments.len(), 3);
    assert_eq!(m.note, "");
    assert!(m.indices.len() > 12); // arrows and the number
}

#[test]
fn lines_without_an_end_do_not_change_the_size() {
    let m = draw("0=LINE;10=0;20=0;11=4;21=0;0=XLINE;10=1;20=0;11=0;21=1;0=RAY;10=1;20=0;11=0;21=1;0=RAY;10=1;20=900;11=0;21=1").unwrap();
    assert_eq!((m.size, m.segments.len()), ([4.0, 0.0, 0.0], 3));
    let l = lines(&m);
    near(l[1][0][1], -l[1][1][1], 1e-3);
    near(l[2][0][1], 0.0, 1e-3);
    assert!(draw("0=XLINE;10=5;20=5;11=1;21=0").is_ok());
}

#[test]
fn points_are_dots() {
    let m = draw("0=POINT;10=3;20=4").unwrap();
    assert!(m.segments[0].color & DOT != 0);
    let picture = raster::render(&m, 64, 64, false);
    assert!(picture.chunks(4).any(|p| p[0] < 100));
}

#[test]
fn what_is_missing_is_told() {
    let m = draw("0=3DSOLID;8=0;0=3DSOLID;8=0;0=IMAGE;8=0;10=0;20=0;0=VIEWPORT;8=0;0=NEWTHING;8=0;0=POINT;10=0;20=0").unwrap();
    assert_eq!(m.note, "Not shown: 2 × 3D solid (ACIS), 1 × image, 1 × unknown object.");
    let e = draw("0=REGION;8=0").err().unwrap();
    assert_eq!(e.to_string(), "There is nothing to show in this drawing. Not shown: 1 × region or body (ACIS).");
    assert_eq!(draw("0=ENDSEC").err().unwrap().to_string(), "This drawing is empty.");
}

#[test]
fn paper_is_only_shown_when_there_is_no_model() {
    let paper = "0=LINE;8=0;67=1;10=0;20=0;11=7;21=0;";
    assert_eq!(draw(paper).unwrap().size[0], 7.0);
    assert_eq!(draw(&format!("{paper}0=LINE;8=0;10=0;20=0;11=2;21=0")).unwrap().size[0], 2.0);
}

#[test]
fn text_and_binary_files_are_the_same() {
    let text = fixtures::everything();
    let a = fixtures::load(&text).unwrap();
    assert_eq!((a.unit, a.is_3d, &a.note[..]), ("mm", true, "Not shown: 1 × 3D solid (ACIS)."));
    for wide in [true, false] {
        let b = fixtures::load(&fixtures::binary(&text, wide)).unwrap();
        assert_eq!((a.size, a.segments.len(), a.indices.len(), &a.note), (b.size, b.segments.len(), b.indices.len(), &b.note));
    }
    let windows: Vec<u8> = text.iter().flat_map(|&b| if b == b'\n' { vec![b'\r', b'\n'] } else { vec![b] }).collect();
    assert_eq!(fixtures::load(&windows).unwrap().segments.len(), a.segments.len());
}

#[test]
fn far_from_the_origin_nothing_shakes() {
    let m = draw("0=CIRCLE;10=4500000.25;20=5400000.5;40=0.01").unwrap();
    near(m.size[0], 0.02, 1e-8);
    for s in &m.segments {
        near(f64::from(s.a[0]).hypot(f64::from(s.a[1])), 0.01, 1e-7);
    }
}

#[test]
fn errors() {
    let text = |data: &[u8]| load_bytes(data, &LoadOptions::default()).err().unwrap().to_string();
    assert_eq!(text(b""), "The file is empty.");
    assert_eq!(text(b"hello\nworld\n"), "This is not a DXF file, or it is damaged.");
    assert!(text(b"AC1032\0\0\0").contains("DWG"));
    let options = LoadOptions { cancelled: &|| true, ..LoadOptions::default() };
    assert_eq!(load_bytes(&entities("0=POINT;10=0;20=0"), &options).err(), Some(Error::Cancelled));
}

#[test]
fn a_picture_with_depth() {
    // A face hides the line behind it.
    let face = "0=3DFACE;8=0;62=1;10=0;20=0;30=0;11=9;21=0;31=0;12=9;22=9;32=0;13=0;23=9;33=0;";
    let m = draw(&format!("{face}0=LINE;62=5;10=1;20=1;30=-1;11=8;21=8;31=-1")).unwrap();
    let picture = raster::render(&m, 100, 100, true);
    let blue = |p: &[u8]| p[2] > 100;
    assert!(!picture.chunks(4).any(blue));
    let m = draw(&format!("{face}0=LINE;62=5;10=1;20=1;30=1;11=8;21=8;31=1")).unwrap();
    assert!(raster::render(&m, 100, 100, true).chunks(4).any(blue));
}

#[test]
fn a_picture_that_comes_after_its_dimension() {
    let b = block("PART", "0=LINE;8=0;10=0;20=0;11=10;21=0;0=DIMENSION;8=0;2=*D1;70=4;10=0;20=0;0=ACAD_TABLE;8=0;2=*T1;10=20;20=1")
        + &block("*D1", "0=LINE;8=0;10=0;20=0;11=0;21=8")
        + &block("*T1", "0=LINE;8=0;10=0;20=0;11=5;21=0");
    let m = draw_with(&b, &[], "0=INSERT;8=0;2=PART;10=0;20=0").unwrap();
    assert_eq!((m.segments.len(), m.size, &m.note[..]), (3, [25.0, 8.0, 0.0], ""));
    let m = draw("0=POINT;10=0;20=0;0=DIMENSION;2=*D7;70=4;10=0;20=0;0=ACAD_TABLE;2=*T7;10=0;20=0").unwrap();
    assert_eq!(m.note, "Not shown: 1 × dimension, 1 × table.");
}

#[test]
fn a_hatch_with_a_piece_of_an_ellipse() {
    // From 0 to 30 degrees, as an angle and as the parameter of the curve.
    let hatch = |x: f64, y: f64, direction: i32| {
        format!("0=HATCH;30=0;70=1;91=1;92=1;93=3;72=3;10=0;20=0;11=10;21=0;40=0.2;50=0;51=30;73={direction};72=1;10={x};20={y};11=0;21=0;72=1;10=0;20=0;11=10;21=0;97=0;75=0")
    };
    let sector = |parameter: f64| 10.0 * 2.0 * parameter / 2.0;
    let angle = PI / 6.0;
    let same = (angle.sin() / 0.2).atan2(angle.cos());
    for (direction, sign) in [(1, 1.0), (0, -1.0)] {
        for parameter in [same, angle] {
            let m = draw(&hatch(10.0 * parameter.cos(), 2.0 * parameter.sin() * sign, direction)).unwrap();
            near(area(&m, 0..m.fill_count), sector(parameter), 1e-2);
        }
    }
}

#[test]
fn styles_of_hatches_with_islands() {
    let square = |s: i32| format!("92=3;72=0;73=1;93=4;10=-{s};20=-{s};10={s};20=-{s};10={s};20={s};10=-{s};20={s};97=0;");
    for (style, expected) in [(0, 400.0 - 196.0 + 64.0), (1, 400.0 - 196.0), (2, 400.0)] {
        let m = draw(&format!("0=HATCH;30=0;70=1;91=3;{}{}{}75={style};76=1", square(10), square(7), square(4))).unwrap();
        near(area(&m, 0..m.fill_count), expected, 1e-2);
    }
}

#[test]
fn a_wide_line_is_visible_from_far_away() {
    let m = draw("0=LWPOLYLINE;90=4;70=1;43=0.001;10=0;20=0;10=100;20=0;10=100;20=100;10=0;20=100").unwrap();
    near(length(&m), 400.0, 1e-3);
}

#[test]
fn flat_faces_without_edges_are_areas() {
    let m = draw("0=3DFACE;10=0;20=0;11=2;21=0;12=2;22=2;13=0;23=2;70=15").unwrap();
    assert_eq!((m.face_count, m.fill_count), (0, 6));
}

#[test]
fn a_spline_without_usable_knots() {
    let points = "10=0;20=0;10=0;20=9;10=9;20=9;10=9;20=0;";
    let open = draw(&format!("0=SPLINE;70=0;71=3;40=0;40=1;{points}")).unwrap();
    let l = lines(&open);
    assert_eq!((l[0][0], l[l.len() - 1][1]), ([0.0; 3], [9.0, 0.0, 0.0]));
    let closed = draw(&format!("0=SPLINE;70=7;71=3;40=0;40=1;40=2;40=3;40=4;41=3;41=1;41=1;41=1;{points}")).unwrap();
    let l = lines(&closed);
    assert!((0..2).all(|k| (l[0][0][k] - l[l.len() - 1][1][k]).abs() < 1e-3) && closed.note.is_empty());
}

#[test]
fn a_text_in_columns() {
    let text = "0=MTEXT;10=0;20=0;40=1;41=5;71=1;1=a\\Pb\\Pc\\Pd;101=Embedded Object;70=1;10=1;20=0;40=5;41=3;42=11;43=3;71=2;72=2;44=5;45=1;73=0;74=0;46=3;46=3";
    // Two lines in each column. A box starts at 0.05 and ends at 0.65.
    let m = draw(text).unwrap();
    near(m.size[0], 6.6, 1e-3);
    near(m.size[1], 1.0 + 5.0 / 3.0, 1e-3);
}

#[test]
fn an_empty_section_at_the_end() {
    let m = fixtures::load(&file("0=SECTION;2=ENTITIES;0=POINT;10=0;20=0;0=ENDSEC;0=SECTION;0=EOF")).unwrap();
    assert_eq!(m.note, "");
}
