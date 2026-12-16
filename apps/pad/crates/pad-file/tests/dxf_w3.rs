//! P3-W3 DXF 가져오기·내보내기: 엔티티별 왕복, 모르는 엔티티 보고, 덮어쓰기 거절, 깨진 DXF 오류.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use ::dxf::{
    Drawing, Point, Vector,
    entities::{Arc, Circle, Entity, EntityType, Line, LwPolyline, ModelPoint, Text},
    LwPolylineVertex,
    enums::AcadVersion,
};
use pad_file::dxf::{DxfError, export_bytes, export_file, import_bytes, import_file};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pad_dxf_w3_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn new_drawing() -> Drawing {
    let mut d = Drawing::new();
    d.header.version = AcadVersion::R2000; // 크레이트 기본 R12 는 LWPOLYLINE 을 쓰지 않는다
    d
}

fn save(entities: Vec<EntityType>) -> Vec<u8> {
    let mut d = new_drawing();
    for e in entities {
        d.add_entity(Entity::new(e));
    }
    let mut b = Vec::new();
    d.save(&mut b).unwrap();
    b
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// 호의 양 끝점(순서 무관 비교용).
fn arc_ends(s: &Value) -> Vec<[f64; 2]> {
    let (c, r) = (s["c"].as_array().unwrap(), s["r"].as_f64().unwrap());
    let (cx, cy) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
    let a0 = s["start"].as_f64().unwrap().to_radians();
    let a1 = a0 + s["sweep"].as_f64().unwrap().to_radians();
    let mut v = vec![[cx + r * a0.cos(), cy + r * a0.sin()], [cx + r * a1.cos(), cy + r * a1.sin()]];
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v
}

fn assert_arc_equiv(a: &Value, b: &Value) {
    assert!(near(a["r"].as_f64().unwrap(), b["r"].as_f64().unwrap()));
    // 크레이트가 실수를 소수 12자리로 써서 계산으로 얻은 좌표는 1e-12 안에서만 같다
    for i in 0..2 {
        assert!(near(a["c"][i].as_f64().unwrap(), b["c"][i].as_f64().unwrap()), "{a} {b}");
    }
    assert!(near(a["sweep"].as_f64().unwrap().abs(), b["sweep"].as_f64().unwrap().abs()), "{a} {b}");
    for (p, q) in arc_ends(a).iter().zip(arc_ends(b)) {
        assert!(near(p[0], q[0]) && near(p[1], q[1]), "{a} {b}");
    }
}

fn export_shapes(shapes: &Value) -> Vec<u8> {
    export_bytes(&shapes.to_string()).unwrap().0
}

#[test]
fn line_circle_arc_roundtrip_exactly() {
    let shapes = json!([
        {"id":"S1","type":"line","p1":[0.0,0.0],"p2":[12.5,-3.25]},
        {"id":"S2","type":"circle","c":[1.5,2.5],"r":4.0},
        {"id":"S3","type":"arc","c":[0.0,0.0],"r":4.0,"start":350.0,"sweep":100.0},
        {"id":"S4","type":"arc","c":[-3.0,7.0],"r":0.125,"start":10.0,"sweep":90.0},
    ]);
    let (bytes, out) = export_bytes(&shapes.to_string()).unwrap();
    assert_eq!(out.version, "AC1015");
    assert!(String::from_utf8_lossy(&bytes).contains("AC1015"));
    assert!(out.lost.is_empty() && out.converted.is_empty());
    let back = import_bytes(&bytes, 1).unwrap();
    assert_eq!(back.report.version, "AC1015");
    assert!(back.report.lost.is_empty() && back.report.notes.is_empty());
    assert_eq!(back.shapes, shapes.as_array().unwrap().clone());
    assert_eq!(back.report.counts["arc"], 2);
}

#[test]
fn negative_sweep_arc_roundtrips_as_same_geometry() {
    let arc = json!({"id":"S1","type":"arc","c":[2.0,3.0],"r":5.0,"start":350.0,"sweep":-270.0});
    let back = import_bytes(&export_shapes(&json!([arc])), 1).unwrap();
    assert_eq!(back.shapes.len(), 1);
    assert_arc_equiv(&arc, &back.shapes[0]);
    assert!(back.shapes[0]["sweep"].as_f64().unwrap() > 0.0);
}

#[test]
fn full_turn_arc_exports_as_circle_and_reports_it() {
    let (bytes, out) = export_bytes(&json!([{"id":"S1","type":"arc","c":[0,0],"r":2,"start":0,"sweep":360}]).to_string()).unwrap();
    assert_eq!(out.converted.len(), 1);
    assert_eq!(import_bytes(&bytes, 1).unwrap().shapes[0]["type"], "circle");
}

#[test]
fn export_reports_dim_unknown_and_malformed_shapes() {
    let shapes = json!([
        {"id":"S1","type":"line","p1":[0,0],"p2":[1,1]},
        {"id":"S2","type":"dim","p1":[0,0],"p2":[10,0],"at":[0,4]},
        {"id":"S3","type":"future-shape","data":[1]},
        {"id":"S4","type":"circle","c":[0,0],"r":-1},
        {"id":"S5","type":"line","p1":[0,0]},
    ]);
    let (bytes, out) = export_bytes(&shapes.to_string()).unwrap();
    let kinds: Vec<_> = out.lost.iter().map(|i| (i.kind.as_str(), i.count)).collect();
    assert_eq!(kinds, [("circle", 1), ("dim", 1), ("future-shape", 1), ("line", 1)]);
    assert_eq!(out.counts["line"], 1);
    assert_eq!(import_bytes(&bytes, 1).unwrap().shapes.len(), 1);
}

#[test]
fn export_rejects_non_array_and_bad_json() {
    assert!(matches!(export_bytes("{}"), Err(DxfError::BadShapes(_))));
    assert!(matches!(export_bytes("[1,"), Err(DxfError::BadShapes(_))));
}

#[test]
fn lwpolyline_with_bulges_becomes_lines_and_arcs() {
    let v = |x, y, bulge| LwPolylineVertex { x, y, bulge, ..Default::default() };
    // 반원(bulge 1, 반시계)과 아래로 가는 반원(bulge -1, 시계) 그리고 직선
    let bytes = save(vec![EntityType::LwPolyline(LwPolyline { vertices: vec![v(0.0, 0.0, 1.0), v(2.0, 0.0, -1.0), v(4.0, 0.0, 0.0), v(4.0, 3.0, 0.0)], ..Default::default() })]);
    let r = import_bytes(&bytes, 1).unwrap();
    assert_eq!(r.shapes.len(), 3);
    assert_eq!(r.report.converted[0].kind, "LWPOLYLINE");
    let a0 = &r.shapes[0];
    assert!(near(a0["r"].as_f64().unwrap(), 1.0) && near(a0["sweep"].as_f64().unwrap(), 180.0) && near(a0["start"].as_f64().unwrap(), 180.0));
    assert!(near(a0["c"][0].as_f64().unwrap(), 1.0) && near(a0["c"][1].as_f64().unwrap(), 0.0));
    let a1 = &r.shapes[1];
    assert!(near(a1["sweep"].as_f64().unwrap(), -180.0) && near(a1["c"][0].as_f64().unwrap(), 3.0) && near(a1["start"].as_f64().unwrap(), 180.0));
    assert_eq!(r.shapes[2], json!({"id":"S3","type":"line","p1":[4.0,0.0],"p2":[4.0,3.0]}));
}

#[test]
fn lwpolyline_quarter_bulge_arc_hits_both_vertices() {
    // bulge = tan(90°/4): (1,0)→(0,1) 은 원점 중심 반지름 1 의 1/4 호
    let b = (std::f64::consts::FRAC_PI_2 / 4.0).tan();
    let v = |x, y, bulge| LwPolylineVertex { x, y, bulge, ..Default::default() };
    let bytes = save(vec![EntityType::LwPolyline(LwPolyline { vertices: vec![v(1.0, 0.0, b), v(0.0, 1.0, 0.0)], ..Default::default() })]);
    let s = &import_bytes(&bytes, 1).unwrap().shapes[0];
    assert!(near(s["c"][0].as_f64().unwrap(), 0.0) && near(s["c"][1].as_f64().unwrap(), 0.0));
    assert!(near(s["r"].as_f64().unwrap(), 1.0) && near(s["start"].as_f64().unwrap(), 0.0) && near(s["sweep"].as_f64().unwrap(), 90.0));
}

#[test]
fn closed_lwpolyline_adds_closing_segment_and_open_one_does_not() {
    let v = |x, y| LwPolylineVertex { x, y, ..Default::default() };
    let rect = |flags| save(vec![EntityType::LwPolyline(LwPolyline { flags, vertices: vec![v(0.0, 0.0), v(4.0, 0.0), v(4.0, 3.0), v(0.0, 3.0)], ..Default::default() })]);
    let closed = import_bytes(&rect(1), 1).unwrap().shapes;
    assert_eq!(closed.len(), 4);
    assert_eq!(closed[3]["p1"], json!([0.0, 3.0]));
    assert_eq!(closed[3]["p2"], json!([0.0, 0.0]));
    assert_eq!(import_bytes(&rect(0), 1).unwrap().shapes.len(), 3);
}

#[test]
fn polyline_pieces_roundtrip_through_export() {
    let v = |x, y, bulge| LwPolylineVertex { x, y, bulge, ..Default::default() };
    let first = import_bytes(&save(vec![EntityType::LwPolyline(LwPolyline { flags: 1, vertices: vec![v(0.0, 0.0, 0.5), v(4.0, 0.0, 0.0), v(4.0, 3.0, -0.3)], ..Default::default() })]), 1).unwrap().shapes;
    let second = import_bytes(&export_shapes(&Value::Array(first.clone())), 1).unwrap().shapes;
    assert_eq!(first.len(), second.len());
    for (a, b) in first.iter().zip(&second) {
        match a["type"].as_str().unwrap() {
            "arc" => assert_arc_equiv(a, b),
            _ => assert_eq!(a, b),
        }
    }
}

#[test]
fn mirrored_normal_flips_x_and_arc_direction() {
    let down = Vector::new(0.0, 0.0, -1.0);
    // OCS 에서 중심 (3,2), 반시계 0°→90° 인 호는 WCS 에서 중심 (-3,2), 90°→180° 이다.
    let bytes = save(vec![
        EntityType::Arc(Arc { center: Point::new(3.0, 2.0, 0.0), radius: 5.0, start_angle: 0.0, end_angle: 90.0, normal: down.clone(), ..Default::default() }),
        EntityType::Circle(Circle { center: Point::new(3.0, 2.0, 0.0), radius: 1.0, normal: down, ..Default::default() }),
    ]);
    let r = import_bytes(&bytes, 1).unwrap();
    assert_eq!(r.shapes[0]["c"], json!([-3.0, 2.0]));
    assert!(near(r.shapes[0]["start"].as_f64().unwrap(), 90.0) && near(r.shapes[0]["sweep"].as_f64().unwrap(), 90.0));
    assert_eq!(r.shapes[1]["c"], json!([-3.0, 2.0]));
}

#[test]
fn unsupported_and_3d_entities_are_reported_not_dropped_silently() {
    let tilted = Vector::new(1.0, 0.0, 0.0);
    let bytes = save(vec![
        EntityType::Line(Line { p1: Point::new(0.0, 0.0, 0.0), p2: Point::new(5.0, 0.0, 0.0), ..Default::default() }),
        EntityType::Line(Line { p1: Point::new(0.0, 0.0, 1.0), p2: Point::new(5.0, 0.0, 2.0), ..Default::default() }),
        EntityType::Line(Line { p1: Point::new(1.0, 1.0, 0.0), p2: Point::new(1.0, 1.0, 0.0), ..Default::default() }),
        EntityType::Text(Text { value: "치수".into(), text_height: 2.5, ..Default::default() }),
        EntityType::ModelPoint(ModelPoint { location: Point::new(1.0, 1.0, 0.0), ..Default::default() }),
        EntityType::Circle(Circle { radius: 3.0, normal: tilted, ..Default::default() }),
        EntityType::Circle(Circle { radius: 0.0, ..Default::default() }),
    ]);
    let r = import_bytes(&bytes, 1).unwrap();
    assert_eq!(r.shapes.len(), 1);
    let lost: Vec<_> = r.report.lost.iter().map(|i| (i.kind.as_str(), i.count, i.reason.as_str())).collect();
    assert_eq!(lost.len(), 6, "{lost:?}");
    assert!(lost.contains(&("LINE", 1, "Z 좌표가 0 이 아님(3차원)")) && lost.contains(&("LINE", 1, "길이 0")));
    assert!(lost.contains(&("CIRCLE", 1, "법선이 기울어짐(3차원 평면)")) && lost.contains(&("CIRCLE", 1, "반지름이 0 이하이거나 유한하지 않음")));
    assert!(lost.contains(&("TEXT", 1, "지원하지 않는 요소")) && lost.contains(&("MODELPOINT", 1, "지원하지 않는 요소")));
    // 가져온 것 + 잃은 것 = 원본 요소 수
    assert_eq!(r.shapes.len() as u32 + r.report.lost.iter().map(|i| i.count).sum::<u32>(), 7);
}

#[test]
fn paper_space_entity_is_lost_with_reason() {
    let mut d = new_drawing();
    let mut e = Entity::new(EntityType::Line(Line { p2: Point::new(1.0, 0.0, 0.0), ..Default::default() }));
    e.common.is_in_paper_space = true;
    d.add_entity(e);
    let mut b = Vec::new();
    d.save(&mut b).unwrap();
    let r = import_bytes(&b, 1).unwrap();
    assert!(r.shapes.is_empty());
    assert!(r.report.lost[0].reason.contains("도면 공간"));
}

#[test]
fn mixed_layers_leave_a_note_and_ids_start_at_next_id() {
    let mut d = new_drawing();
    for layer in ["0", "벽"] {
        let mut e = Entity::new(EntityType::Line(Line { p2: Point::new(1.0, 0.0, 0.0), ..Default::default() }));
        e.common.layer = layer.into();
        d.add_entity(e);
    }
    let mut b = Vec::new();
    d.save(&mut b).unwrap();
    let r = import_bytes(&b, 40).unwrap();
    assert_eq!(r.shapes[0]["id"], "S40");
    assert_eq!(r.shapes[1]["id"], "S41");
    assert!(r.report.notes.iter().any(|n| n.contains("레이어 2개")));
}

#[test]
fn binary_dxf_is_refused_with_a_clear_message() {
    // 바이너리는 원문 사전 검사(깨진 요소·중첩·모르는 요소 세기)를 할 수 없어 받지 않는다.
    let mut d = new_drawing();
    d.add_entity(Entity::new(EntityType::Circle(Circle { center: Point::new(1.0, 2.0, 0.0), radius: 3.0, ..Default::default() })));
    let mut b = Vec::new();
    d.save_binary(&mut b).unwrap();
    let err = import_bytes(&b, 1).err().unwrap().to_string();
    assert!(err.contains("바이너리"), "{err}");
}

#[test]
fn broken_dxf_is_an_error_not_a_partial_import() {
    let good = export_shapes(&json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,1]}, {"id":"S2","type":"circle","c":[0,0],"r":1}]));
    for bad in [&b""[..], b"not a dxf at all", b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nabc\n", b"AutoCAD DXB 1.0\r\n\x1a\0"] {
        assert!(matches!(import_bytes(bad, 1), Err(DxfError::Parse(_))), "{:?}", String::from_utf8_lossy(bad));
    }
    // 어디서 잘려도(EOF 앞) 일부만 성공하지 않는다
    for cut in (1..good.len() - 8).step_by(13) {
        assert!(import_bytes(&good[..cut], 1).is_err(), "cut {cut}");
    }
    // 짝이 안 맞는 EOF
    assert!(import_bytes(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n999\nEOF", 1).is_err());
}

#[test]
fn mutated_dxf_never_panics() {
    let good = export_shapes(&json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,1]}, {"id":"S2","type":"arc","c":[0,0],"r":1,"start":0,"sweep":90}]));
    let mut seed = 12345u32;
    for _ in 0..300 {
        let mut m = good.clone();
        for _ in 0..3 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let i = (seed >> 8) as usize % m.len();
            m[i] = (seed >> 24) as u8;
        }
        let _ = import_bytes(&m, 1); // Ok 든 Err 든 패닉만 아니면 된다
    }
}

#[test]
fn export_file_creates_new_file_and_refuses_overwrite() {
    let shapes = json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,1]}]).to_string();
    let dest = tmp("new.dxf");
    let _ = fs::remove_file(&dest);
    let report = export_file(&dest, &shapes, None).unwrap();
    assert_eq!(report.counts["line"], 1);
    let first = fs::read(&dest).unwrap();
    assert_eq!(import_file(&dest, 1).unwrap().shapes.len(), 1);

    // 이미 있는 파일(직전에 내보낸 것이든 남의 것이든)은 거절하고 내용을 그대로 둔다
    let other = json!([{"id":"S9","type":"circle","c":[0,0],"r":5}]).to_string();
    assert!(matches!(export_file(&dest, &other, None), Err(DxfError::DestExists)));
    assert_eq!(fs::read(&dest).unwrap(), first);
    let _ = fs::remove_file(&dest);
}

#[test]
fn export_file_refuses_source_and_bad_extension() {
    let shapes = json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,1]}]).to_string();
    let src = tmp("src.dxf");
    fs::write(&src, b"original").unwrap();
    assert!(matches!(export_file(&src, &shapes, Some(&src)), Err(DxfError::SameAsSource)));
    // 같은 파일을 다른 표기(./ 끼움)로 가리켜도 거절
    let alias = src.parent().unwrap().join(".").join("src.dxf");
    assert!(matches!(export_file(&alias, &shapes, Some(&src)), Err(DxfError::SameAsSource)));
    assert_eq!(fs::read(&src).unwrap(), b"original");

    let odpad = tmp("doc.odpad");
    fs::write(&odpad, b"doc").unwrap();
    assert!(matches!(export_file(&odpad, &shapes, Some(&odpad)), Err(DxfError::BadExtension)));
    assert!(matches!(export_file(tmp("x.txt"), &shapes, None), Err(DxfError::BadExtension)));
    assert_eq!(fs::read(&odpad).unwrap(), b"doc");
    assert!(!tmp("x.txt").exists());
    let _ = fs::remove_file(&src);
    let _ = fs::remove_file(&odpad);
}

#[test]
fn bad_shapes_do_not_leave_a_file_behind() {
    let dest = tmp("bad.dxf");
    let _ = fs::remove_file(&dest);
    assert!(matches!(export_file(&dest, "{", None), Err(DxfError::BadShapes(_))));
    assert!(!dest.exists());
}

#[test]
fn report_json_has_the_fields_the_screen_reads() {
    let r = import_bytes(&save(vec![EntityType::Text(Text::default())]), 1).unwrap().report.to_json();
    assert_eq!(r["version"], "AC1015");
    assert_eq!(r["lost"][0], json!({"kind":"TEXT","count":1,"reason":"지원하지 않는 요소"}));
    assert!(r["counts"].is_object() && r["converted"].is_array() && r["notes"].is_array());
}

// ---- Codex 1차 결함 고침(2026-11-10) ----

/// 손으로 쓴 ASCII DXF: ENTITIES 구역 하나.
fn ascii(body: &str) -> Vec<u8> {
    format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n").into_bytes()
}

const LINE01: &str = "0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n";

#[test]
fn f1_export_goes_through_a_private_temp_file_and_leaves_nothing_behind() {
    let dir = tmp("f1dir");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let shapes = json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,1]}]).to_string();
    let dest = dir.join("a.dxf");
    export_file(&dest, &shapes, None).unwrap();
    assert!(matches!(export_file(&dest, &shapes, None), Err(DxfError::DestExists)));
    // 거절·성공 어느 쪽이든 임시 파일이 남지 않고, 남의 파일은 그대로다
    let other = dir.join("b.dxf.tmp");
    fs::write(&other, b"mine").unwrap();
    export_file(dir.join("b.dxf"), &shapes, None).unwrap();
    let mut names: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["a.dxf", "b.dxf", "b.dxf.tmp"]);
    assert_eq!(fs::read(&other).unwrap(), b"mine");
    // 대상이 폴더여도 건드리지 않고 거절
    fs::create_dir(dir.join("d.dxf")).unwrap();
    assert!(export_file(dir.join("d.dxf"), &shapes, None).is_err());
    assert!(dir.join("d.dxf").is_dir());
    // 없는 폴더로는 임시 파일도 만들지 못하고 실패
    assert!(matches!(export_file(dir.join("no").join("x.dxf"), &shapes, None), Err(DxfError::Io(_))));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn f2_deep_extension_groups_are_refused_before_the_reader_recurses() {
    let mut body = String::from(LINE01);
    body.push_str("102\n{A\n".repeat(5000).as_str());
    let err = import_bytes(&ascii(&body), 1).err().unwrap().to_string();
    assert!(err.contains("중첩"), "{err}");
    // 상한 안(적당한 깊이)은 읽힌다
    let ok = "0\nLINE\n102\n{A\n10\n0\n20\n0\n11\n1\n21\n1\n102\n}\n";
    assert!(import_bytes(&ascii(ok), 1).is_ok());
}

#[test]
fn f2_oversized_input_is_refused_from_bytes_and_from_a_file() {
    let big = vec![b' '; pad_file::dxf::MAX_IMPORT_BYTES as usize + 1];
    assert!(import_bytes(&big, 1).err().unwrap().to_string().contains("너무 큽니다"));
    let path = tmp("big.dxf");
    let f = fs::File::create(&path).unwrap();
    f.set_len(pad_file::dxf::MAX_IMPORT_BYTES + 1).unwrap();
    drop(f);
    assert!(import_file(&path, 1).err().unwrap().to_string().contains("너무 큽니다"));
    let _ = fs::remove_file(&path);
}

#[test]
fn f2_too_many_distinct_entity_names_are_refused() {
    let body: String = (0..300).map(|i| format!("0\nKIND{i}\n")).collect();
    assert!(import_bytes(&ascii(&body), 1).err().unwrap().to_string().contains("너무 많습니다"));
}

#[test]
fn f3_broken_last_entity_is_an_error_not_a_partial_success() {
    let bad_last = ascii(&format!("{LINE01}0\nCIRCLE\n10\n0\n20\n0\n40\nabc\n"));
    assert!(import_bytes(&bad_last, 1).is_err());
    let bad_middle = ascii(&format!("0\nCIRCLE\n10\n0\n20\n0\n40\nabc\n{LINE01}"));
    assert!(import_bytes(&bad_middle, 1).is_err());
    // 멀쩡하면 같은 꼴이 읽힌다
    let good = ascii(&format!("{LINE01}0\nCIRCLE\n10\n0\n20\n0\n40\n2\n"));
    assert_eq!(import_bytes(&good, 1).unwrap().shapes.len(), 2);
}

#[test]
fn f4_entities_the_reader_skips_are_reported_by_their_dxf_name() {
    let r = import_bytes(&ascii(&format!("{LINE01}0\nMLEADER\n10\n0\n0\nMLEADER\n0\nWIPEOUT\n10\n0\n")), 1).unwrap();
    assert_eq!(r.shapes.len(), 1);
    let lost: Vec<_> = r.report.lost.iter().map(|i| (i.kind.as_str(), i.count)).collect();
    assert_eq!(lost, [("MLEADER", 2), ("WIPEOUT", 1)], "{:?}", r.report.lost);
    // 읽힌 모르는 요소(TEXT)와 못 읽은 요소(MLEADER)가 섞여도 합이 맞는다
    let r = import_bytes(&ascii(&format!("{LINE01}0\nTEXT\n1\nabc\n0\nMLEADER\n")), 1).unwrap();
    assert_eq!(r.report.lost.iter().map(|i| i.count).sum::<u32>(), 2);
}

#[test]
fn f4_polyline_old_style_is_reported_once() {
    let r = import_bytes(&ascii(&format!("{LINE01}0\nPOLYLINE\n66\n1\n0\nVERTEX\n10\n0\n20\n0\n0\nVERTEX\n10\n1\n20\n1\n0\nSEQEND\n")), 1).unwrap();
    assert_eq!(r.shapes.len(), 1);
    assert_eq!(r.report.lost.iter().map(|i| (i.kind.as_str(), i.count)).collect::<Vec<_>>(), [("POLYLINE", 1)]);
}

#[test]
fn f5_closed_two_vertex_polyline_makes_a_full_circle_of_two_arcs() {
    let v = |x, bulge| LwPolylineVertex { x, y: 0.0, bulge, ..Default::default() };
    let r = import_bytes(&save(vec![EntityType::LwPolyline(LwPolyline { flags: 1, vertices: vec![v(0.0, 1.0), v(2.0, 1.0)], ..Default::default() })]), 1).unwrap();
    assert_eq!(r.shapes.len(), 2);
    for s in &r.shapes {
        assert!(near(s["sweep"].as_f64().unwrap(), 180.0) && near(s["r"].as_f64().unwrap(), 1.0) && near(s["c"][0].as_f64().unwrap(), 1.0));
    }
    assert!(near(r.shapes[0]["start"].as_f64().unwrap(), 180.0) && near(r.shapes[1]["start"].as_f64().unwrap(), 0.0));
}

#[test]
fn f6_thickness_is_reported_as_a_conversion() {
    let bytes = save(vec![
        EntityType::Line(Line { p2: Point::new(1.0, 0.0, 0.0), thickness: 5.0, ..Default::default() }),
        EntityType::Circle(Circle { radius: 1.0, thickness: 2.0, ..Default::default() }),
        EntityType::Arc(Arc { radius: 1.0, end_angle: 90.0, thickness: 3.0, ..Default::default() }),
        EntityType::Line(Line { p2: Point::new(2.0, 0.0, 0.0), ..Default::default() }),
        EntityType::LwPolyline(LwPolyline {
            thickness: 4.0,
            vertices: vec![LwPolylineVertex { x: 0.0, y: 0.0, ..Default::default() }, LwPolylineVertex { x: 1.0, y: 1.0, ..Default::default() }],
            ..Default::default()
        }),
    ]);
    let r = import_bytes(&bytes, 1).unwrap();
    assert_eq!(r.shapes.len(), 5);
    let thick: Vec<_> = r.report.converted.iter().filter(|i| i.reason.contains("두께")).map(|i| (i.kind.as_str(), i.count)).collect();
    assert_eq!(thick, [("ARC", 1), ("CIRCLE", 1), ("LINE", 1), ("LWPOLYLINE", 1)]);
}

#[test]
fn f7_overflowing_bulge_arc_is_lost_not_saved_as_null() {
    let v = |x, bulge| LwPolylineVertex { x, y: 0.0, bulge, ..Default::default() };
    let r = import_bytes(&save(vec![EntityType::LwPolyline(LwPolyline { vertices: vec![v(1e308, 1.0), v(-1e308, 0.0)], ..Default::default() })]), 1).unwrap();
    assert!(r.shapes.is_empty(), "{:?}", r.shapes);
    assert!(r.report.lost.iter().any(|i| i.kind == "LWPOLYLINE" && i.reason.contains("유한하지 않음")));
    // 보통 크기 좌표는 그대로 호가 되고 null 이 없다
    let ok = import_bytes(&save(vec![EntityType::LwPolyline(LwPolyline { vertices: vec![v(1e6, 1.0), v(-1e6, 0.0)], ..Default::default() })]), 1).unwrap();
    assert!(!ok.shapes[0].to_string().contains("null"));
}

#[test]
fn f8_non_default_color_or_linetype_leaves_a_note_even_on_one_layer() {
    let mut d = new_drawing();
    let mut e = Entity::new(EntityType::Line(Line { p2: Point::new(1.0, 0.0, 0.0), ..Default::default() }));
    e.common.color = ::dxf::Color::from_index(1);
    d.add_entity(e);
    let mut b = Vec::new();
    d.save(&mut b).unwrap();
    assert!(import_bytes(&b, 1).unwrap().report.notes.iter().any(|n| n.contains("색 또는 선 종류")));
    let mut d = new_drawing();
    let mut e = Entity::new(EntityType::Line(Line { p2: Point::new(2.0, 0.0, 0.0), ..Default::default() }));
    e.common.line_type_name = "DASHED".into();
    d.add_entity(e);
    let mut b = Vec::new();
    d.save(&mut b).unwrap();
    assert!(import_bytes(&b, 1).unwrap().report.notes.iter().any(|n| n.contains("색 또는 선 종류")));
    // 기본값만 있으면 알림 없음
    let plain = save(vec![EntityType::Line(Line { p2: Point::new(1.0, 0.0, 0.0), ..Default::default() })]);
    assert!(import_bytes(&plain, 1).unwrap().report.notes.is_empty());
}

// ---- Codex 2차 회귀 고침(2026-11-10) ----

#[test]
fn g1_mtext_after_attdef_is_merged_by_the_reader_and_not_a_broken_file() {
    let attdef = "0\nATTDEF\n10\n0\n20\n0\n1\ndef\n";
    for body in [
        format!("{attdef}0\nMTEXT\n1\nabc\n{LINE01}"),
        // 사이에 판독기가 버리는 요소가 끼어도 판독기는 ATTDEF 와 MTEXT 를 합친다
        format!("{attdef}0\nMLEADER\n10\n0\n0\nMTEXT\n1\nabc\n{LINE01}"),
        // 합쳐진 뒤의 MTEXT 는 그대로 센다
        format!("{attdef}0\nMTEXT\n1\nabc\n0\nMTEXT\n1\nxyz\n{LINE01}"),
    ] {
        let r = import_bytes(&ascii(&body), 1).unwrap_or_else(|e| panic!("{e}: {body:?}"));
        assert_eq!(r.shapes.len(), 1, "{body:?}");
    }
}

#[test]
fn g2_a_readable_dimension_is_reported_once() {
    let bytes = save(vec![
        EntityType::RotatedDimension(::dxf::entities::RotatedDimension::default()),
        EntityType::Line(Line { p2: Point::new(1.0, 0.0, 0.0), ..Default::default() }),
    ]);
    let r = import_bytes(&bytes, 1).unwrap();
    assert_eq!(r.shapes.len(), 1);
    assert_eq!(r.report.lost.iter().map(|i| (i.kind.as_str(), i.count)).collect::<Vec<_>>(), [("ROTATEDDIMENSION", 1)], "{:?}", r.report.lost);
    // 판독기가 하위 클래스를 몰라 버린 치수는 DIMENSION 으로 한 번 보고하고 파일을 거절하지 않는다
    let r = import_bytes(&ascii(&format!("0\nDIMENSION\n100\nAcDbDimension\n{LINE01}")), 1).unwrap();
    assert_eq!(r.shapes.len(), 1);
    assert_eq!(r.report.lost.iter().map(|i| (i.kind.as_str(), i.count)).collect::<Vec<_>>(), [("DIMENSION", 1)]);
}

#[test]
fn g3_very_long_destination_names_still_export() {
    let dir = tmp("g3dir");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dest = dir.join(format!("{}.dxf", "가".repeat(80))); // 이름 길이 한계 부근(UTF-16 84자, UTF-8 244바이트)
    let long_ascii = dir.join(format!("{}.dxf", "a".repeat(250)));
    let shapes = json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,1]}]).to_string();
    export_file(&dest, &shapes, None).unwrap();
    export_file(&long_ascii, &shapes, None).unwrap();
    assert_eq!(import_file(&long_ascii, 1).unwrap().shapes.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}
