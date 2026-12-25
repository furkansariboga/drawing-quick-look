//! Damaged and malicious files must give an error or a part of the drawing. They
//! must never panic, hang, or use memory without a limit.
mod fixtures;

use drawing_core::{load, load_bytes, raster, LoadOptions, Model, Result};
use fixtures::{block, damage, draw, draw_with, entities, file, section, Random};
use std::path::Path;
use std::time::{Duration, Instant};

fn read(data: &[u8]) -> Result<Model> {
    let options = LoadOptions { max_pieces: 200_000, max_time: Duration::from_secs(5), ..LoadOptions::default() };
    fixtures::check(load_bytes(data, &options))
}

fn damaged(good: &[u8], seed: u64) {
    let mut random = Random(seed);
    let start = Instant::now();
    let mut shown = 0;
    for i in 0..1500 {
        let data = damage(good, &mut random);
        let one = Instant::now();
        if let Ok(m) = read(&data) {
            shown += 1;
            if i % 50 == 0 {
                raster::render(&m, 64, 48, false);
            }
        }
        assert!(one.elapsed().as_secs() < 8, "round {i} took {:?}", one.elapsed());
    }
    assert!(shown > 500, "only {shown} could be shown in {:?}", start.elapsed());
}

#[test]
fn damaged_text_file() {
    damaged(&fixtures::everything(), 0x1234_5678_9ABC_DEF1);
}
#[test]
fn damaged_binary_file() {
    damaged(&fixtures::binary(&fixtures::everything(), true), 0x0FED_CBA9_8765_4321);
}
#[test]
fn damaged_old_binary_file() {
    damaged(&fixtures::binary(&fixtures::everything(), false), 0x5555_1234_AAAA_4321);
}

#[test]
fn cut_off_at_every_place() {
    let good = fixtures::everything();
    for n in (0..good.len()).step_by(7) {
        let _ = read(&good[..n]);
    }
    let binary = fixtures::binary(&good, true);
    for n in (0..binary.len()).step_by(7) {
        let _ = read(&binary[..n]);
    }
    let m = read(&good[..good.len() - 700]).unwrap();
    assert!(m.note.contains("The end of the file is missing or damaged."));
}

#[test]
fn nonsense() {
    assert!(load(Path::new("/nonexistent/a.dxf"), &LoadOptions::default()).is_err());
    assert!(load(Path::new("/"), &LoadOptions::default()).is_err());
    for data in [&b"\n"[..], &[0; 1000], &[255; 1000], b"0\n", b"0\nSECTION\n", b"AutoCAD Binary DXF\r\n\x1a\0", b"AutoCAD Binary DXF\r\n\x1a\0\0", b"\xef\xbb\xbf"] {
        assert!(read(data).is_err());
    }
}

#[test]
fn blocks_that_contain_themselves() {
    let b = block("A", "0=LINE;8=0;10=0;20=0;11=1;21=0;0=INSERT;8=0;2=B;10=1;20=0;0=INSERT;8=0;2=A;10=1;20=0") + &block("B", "0=INSERT;8=0;2=A;10=0;20=1;0=INSERT;8=0;2=B;10=1;20=0");
    let start = Instant::now();
    let _ = draw_with(&b, &[], "0=INSERT;8=0;2=A;10=0;20=0;0=LINE;8=0;10=0;20=0;11=1;21=0").unwrap();
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn a_bomb_of_blocks_and_arrays() {
    // 10 inserts in each of 20 levels, of a line, and of nothing at all.
    for bottom in ["0=LINE;8=0;10=0;20=0;11=1;21=0", "0=SEQEND"] {
        let mut b = block("L0", bottom);
        for i in 1..20 {
            b += &block(&format!("L{i}"), &format!("0=INSERT;8=0;2=L{};10=1;20=0;", i - 1).repeat(10));
        }
        let data = file(&(section("BLOCKS", &b) + &section("ENTITIES", "0=POINT;10=0;20=0;0=INSERT;8=0;2=L19;10=0;20=0") + "0=EOF"));
        let start = Instant::now();
        let m = read(&data).unwrap();
        assert!(m.note.contains("only a part"), "{}", m.note);
        assert!(start.elapsed().as_secs() < 8 && m.segments.len() <= 200_001);
    }
    let b = block("E", "0=SEQEND");
    let huge = "0=POINT;10=0;20=0;0=INSERT;8=0;2=E;10=0;20=0;70=2147483647;71=2147483647;44=1;45=1";
    let start = Instant::now();
    let data = file(&(section("BLOCKS", &b) + &section("ENTITIES", huge) + "0=EOF"));
    assert!(read(&data).is_ok());
    assert!(start.elapsed().as_secs() < 8);
}

#[test]
fn numbers_that_are_no_coordinates() {
    for bad in ["nan", "inf", "-inf", "1e999", "1e300", "x", ""] {
        let m = draw(&format!("0=POINT;10=0;20=0;0=LINE;10=0;20=0;11={bad};21=1;0=CIRCLE;10=0;20=0;40={bad}")).unwrap();
        assert_eq!((m.segments.len(), m.size), (1, [0.0; 3]), "{bad}");
        assert_eq!(m.note, "Left out: 2 damaged objects.");
    }
    // Sane numbers whose product is not.
    let b = block("B", "0=LINE;8=0;10=0;20=0;11=1e15;21=1e15");
    let m = draw_with(&b, &[], "0=POINT;10=0;20=0;0=INSERT;8=0;2=B;10=0;20=0;41=1e15;42=1e15").unwrap();
    assert_eq!(m.segments.len(), 1);
}

#[test]
fn counts_that_promise_more_than_the_file_holds() {
    for tags in [
        "0=LWPOLYLINE;90=2147483647;70=1;10=0;20=0;10=1;20=1",
        "0=POLYLINE;66=1;70=16;71=32767;72=32767;0=VERTEX;10=0;20=0;0=SEQEND",
        "0=MESH;10=0;20=0;93=2147483647;90=2147483647;90=0",
        "0=HATCH;30=0;70=1;91=2147483647;92=2;93=2147483647;10=0;20=0",
        "0=POLYLINE;66=1;70=64;0=VERTEX;70=192;10=0;20=0;0=VERTEX;70=128;71=-32768;72=9;73=32767;0=SEQEND",
        "0=SPLINE;71=32767;40=0;10=0;20=0;10=1;20=1",
    ] {
        assert!(draw(&format!("0=POINT;10=0;20=0;{tags}")).is_ok(), "{tags}");
    }
}

#[test]
fn tiny_steps() {
    let tables = section("TABLES", "0=TABLE;2=LTYPE;0=LTYPE;2=D;49=1e-14;49=-1e-14;0=LTYPE;2=E;49=0;49=0;0=LTYPE;2=F;49=0;49=-1;0=ENDTAB");
    let line = |t: &str| format!("0=LINE;8=0;6={t};10=1000000;20=0;11=1000009;21=0;");
    let hatch = "0=HATCH;30=0;70=0;91=1;92=3;72=0;73=1;93=4;10=0;20=0;10=1000;20=0;10=1000;20=1000;10=0;20=1000;97=0;75=0;78=1;53=45;43=0;44=0;45=1e-9;46=1e-9;79=2;49=1e-12;49=-1e-12";
    let start = Instant::now();
    let data = file(&(tables + &section("ENTITIES", &(line("D") + &line("E") + &line("F") + hatch)) + "0=EOF"));
    let m = read(&data).unwrap();
    assert!(m.segments.len() < 150_000);
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn long_text_and_deep_braces() {
    let text = format!("0=MTEXT;10=0;20=0;40=1;41=5;1={}{}", "{\\H2x\\S".repeat(20_000), "a b ".repeat(20_000));
    let _ = read(&entities(&text));
    let words = format!("0=MTEXT;10=0;20=0;40=1;41=5;1={}", "a b ".repeat(24_000));
    let start = Instant::now();
    assert!(read(&entities(&words)).is_ok());
    assert!(start.elapsed().as_secs() < 5);
}

#[test]
fn an_outline_with_many_crossings() {
    let mut random = Random(77);
    let corners: String = (0..3000).map(|_| format!("10={};20={};", random.below(10_000), random.below(10_000))).collect();
    let start = Instant::now();
    let _ = read(&entities(&format!("0=POINT;10=0;20=0;0=HATCH;30=0;70=1;91=1;92=3;72=0;73=1;93=3000;{corners}97=0;75=0")));
    assert!(start.elapsed().as_secs() < 6, "{:?}", start.elapsed());
}

#[test]
fn a_pattern_with_very_many_dashes() {
    let dashes = "49=1;49=-1;".repeat(20_000);
    let hatch = format!("0=HATCH;30=0;70=0;91=1;92=3;72=0;73=1;93=4;10=0;20=0;10=0.001;20=0;10=0.001;20=1000;10=0;20=1000;97=0;75=0;78=1;53=0;43=0;44=0;45=0;46=0.02;79=40000;{dashes}");
    let start = Instant::now();
    assert!(read(&entities(&hatch)).is_ok());
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
}

#[test]
fn slow_areas_stop_in_time() {
    let mut random = Random(77);
    let corners: String = (0..3000).map(|_| format!("10={};20={};", random.below(10_000), random.below(10_000))).collect();
    let b = block("S", &format!("0=HATCH;8=0;30=0;70=1;91=1;92=3;72=0;73=1;93=3000;{corners}97=0;75=0"));
    let data = file(&(section("BLOCKS", &b) + &section("ENTITIES", "0=POINT;10=0;20=0;0=INSERT;8=0;2=S;10=0;20=0;70=1000;44=1") + "0=EOF"));
    let start = Instant::now();
    let options = LoadOptions { max_time: Duration::from_millis(500), ..LoadOptions::default() };
    let _ = fixtures::check(load_bytes(&data, &options));
    // One more area may take its 3 seconds.
    assert!(start.elapsed().as_secs() < 6, "{:?}", start.elapsed());
}

#[test]
fn areas_on_top_of_each_other() {
    let b = block("S", "0=SOLID;8=0;10=0;20=0;11=100;21=0;12=0;22=100;13=100;23=100");
    let data = file(&(section("BLOCKS", &b) + &section("ENTITIES", "0=INSERT;8=0;2=S;10=0;20=0;70=300;71=300;44=0.0001;45=0.0001") + "0=EOF"));
    let m = read(&data).unwrap();
    assert!(m.indices.len() < 3000 && m.note.contains("only a part"));
}

#[test]
fn more_objects_than_can_be_shown() {
    let options = LoadOptions { max_pieces: 1000, ..LoadOptions::default() };
    let m = fixtures::check(load_bytes(&entities(&"0=POINT;10=1;20=1;".repeat(3000)), &options)).unwrap();
    assert!(m.object_count <= 1001 && m.note.contains("only a part"), "{} {}", m.object_count, m.note);
    let corners = "0=VERTEX;10=1;20=1;".repeat(3000);
    let m = fixtures::check(load_bytes(&entities(&format!("0=POINT;10=0;20=0;0=POLYLINE;66=1;{corners}0=SEQEND")), &options)).unwrap();
    assert!(m.note.contains("only a part"), "{}", m.note);
}

#[test]
fn a_very_long_name() {
    let name = "X".repeat(90_000);
    let b = block(&name, "0=SEQEND") + &block("M", &format!("0=INSERT;2={name};10=0;20=0"));
    let start = Instant::now();
    let data = file(&(section("BLOCKS", &b) + &section("ENTITIES", "0=POINT;10=0;20=0;0=INSERT;2=M;10=0;20=0;70=300;71=300") + "0=EOF"));
    assert!(read(&data).is_ok());
    assert!(start.elapsed().as_secs() < 1, "{:?}", start.elapsed());
}

#[test]
fn heavy_objects_that_draw_nothing() {
    // Coordinates and corners that are left out, 100,000 times.
    let far = "10=1e15;20=1e15;".repeat(20_000);
    let faces = "90=3;90=70000;90=70001;90=70002;".repeat(5_000);
    let objects = [
        format!("0=LWPOLYLINE;8=0;{far}"),
        format!("0=LEADER;8=0;{far}"),
        format!("0=MESH;8=0;10=0;20=0;93=20000;{faces}"),
        format!("0=MULTILEADER;8=0;300=C;302=L;304=N;{far}305=;303=;301="),
        format!("0=SPLINE;8=0;71=3;{}", far.replace("10=", "11=").replace("20=", "21=")),
        format!("0=MTEXT;8=0;10=0;20=0;40=1;1={}", " \\P".repeat(20_000)),
    ];
    let options = LoadOptions { max_time: Duration::from_millis(300), ..LoadOptions::default() };
    for o in objects {
        let b = block("S", &o);
        let data = file(&(section("BLOCKS", &b) + &section("ENTITIES", "0=POINT;10=0;20=0;0=INSERT;8=0;2=S;10=0;20=0;41=10;42=10;70=1000;71=100;44=1;45=1") + "0=EOF"));
        let start = Instant::now();
        let _ = fixtures::check(load_bytes(&data, &options));
        assert!(start.elapsed().as_secs() < 2, "{} took {:?}", &o[..12], start.elapsed());
    }
}

#[test]
fn many_dashes_do_not_push_out_other_lines() {
    let tables = section("TABLES", "0=TABLE;2=LTYPE;0=LTYPE;2=D;49=0.5;49=-0.1;0=ENDTAB");
    let line: String = (0..400).map(|y| format!("0=LINE;8=0;6=D;10=0;20={y};11=1000;21={y};")).collect();
    let options = LoadOptions { max_pieces: 100_000, ..LoadOptions::default() };
    let m = fixtures::check(load_bytes(&file(&(tables + &section("ENTITIES", &line) + "0=EOF")), &options)).unwrap();
    assert_eq!((m.size[1], &m.note[..]), (399.0, ""));
}

/// Runs for DRAWING_FUZZ_SECONDS on the files in DRAWING_FUZZ_FILES, on 4 threads:
/// cargo test --release --test hostile fuzz -- --ignored --nocapture
#[test]
#[ignore = "takes as long as you want"]
fn fuzz() {
    let folder = std::env::var("DRAWING_FUZZ_FILES").expect("DRAWING_FUZZ_FILES");
    let seconds: u64 = std::env::var("DRAWING_FUZZ_SECONDS").map_or(60, |s| s.parse().unwrap());
    let mut files: Vec<Vec<u8>> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| std::fs::read(e.unwrap().path()).unwrap())
        .filter(|d| d.len() < 200_000)
        .collect();
    files.push(fixtures::everything());
    files.push(fixtures::binary(&fixtures::everything(), true));
    let start = Instant::now();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
    println!("seed {seed}");
    let total: usize = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let files = &files;
                s.spawn(move || {
                    let mut random = Random((seed ^ (t * 0x9E37_79B9_7F4A_7C15)) | 1);
                    let mut rounds = 0;
                    while start.elapsed().as_secs() < seconds {
                        let mut data = files[random.below(files.len())].clone();
                        for _ in 0..=random.below(3) {
                            if !data.is_empty() {
                                data = damage(&data, &mut random);
                            }
                        }
                        let one = Instant::now();
                        let result = std::panic::catch_unwind(|| {
                            if let Ok(m) = read(&data) {
                                raster::render(&m, 64, 48, false);
                            }
                        });
                        if result.is_err() || one.elapsed().as_secs() > 8 {
                            let path = std::env::temp_dir().join(format!("drawing-fuzz-{t}-{rounds}.dxf"));
                            std::fs::write(&path, &data).unwrap();
                            panic!("{path:?} took {:?}", one.elapsed());
                        }
                        rounds += 1;
                    }
                    rounds
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).sum()
    });
    println!("{total} damaged files in {:?}", start.elapsed());
}
