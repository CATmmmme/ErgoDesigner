//! P2-C1 파일 계약(판 1.3): 새 종류 8개 왕복(모르는 키 포함)·옛 판 열기·더 새 부 판·공통 키·구역 area·meta 키·저널 op·자산 hook.
use pad_core::regions::table;
use pad_core::{Area, Canvas, EditOp, KindOp, RegionBody, SetSpec, apply_op};
use pad_file::{Error, FORMAT_VERSION, Journal, Warning, assets, from_str, to_string};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

/// 정본 모양(들여쓰기·LF·키 순서 보존)으로 쓴 JSON 텍스트.
fn pretty(v: &Value) -> Result<String, serde_json::Error> {
    Ok(serde_json::to_string_pretty(v)? + "\n")
}

fn doc_json(minor: u64, regions: Value) -> Value {
    json!({
        "id": "d1",
        "meta": {
            "title": "t",
            "format_version": {"major": 1, "minor": minor},
            "units_system": "SI",
            "page": {"size": "A4", "orientation": "portrait"}
        },
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]
    })
}

/// 종류별 대표 영역: 알려진 키 + 모르는 키(`zz`) + 순서가 일부러 뒤섞인 모르는 키.
fn kind_regions() -> Value {
    json!([
        {"id": "t1", "type": "table", "calc_on": true,
         "columns": [{"name": "x", "unit": "mm", "fmt": "0.0"}, {"name": "y"}],
         "cells": [["1", "=x*2"], ["3", ""]], "zz": {"b": 1, "a": [1, 2.50]}},
        {"id": "i1", "type": "image", "calc_on": true, "asset_id": "abc123", "alt": "그림", "select": "k > 1", "zz": 1},
        {"id": "c1", "type": "control", "calc_on": true, "kind": "slider", "bind": "L", "zz": null},
        {"id": "n1", "type": "include", "calc_on": true, "path": "a/b.odpad", "mode": "defs", "cached_at": "2026-11-09", "zz": "x"},
        {"id": "d1", "type": "drawing", "calc_on": true, "shapes": [{"id": "l1", "kind": "line"}], "constraints": [], "exports": {"L": "dim1"}, "scale": 1, "snap": true, "zz": [1]},
        {"id": "k1", "type": "mechanism", "calc_on": true, "kind": "four_bar", "params": {"a": "10 mm"}, "source": "문헌 p.3", "diagram": "qualitative", "zz": 2},
        {"id": "v1", "type": "verify", "calc_on": true, "reference": {"value": 1.25, "tol": 0.01, "tol_source": "표 3"}, "tol": 0.01, "tol_source": "표 3", "zz": 3},
        {"id": "b1", "type": "block", "calc_on": false, "def": "sec_def", "inputs": {"x": "2 m"}, "zz": 4}
    ])
}

#[test]
fn regression_each_new_kind_roundtrips_with_unknown_keys() -> TestResult {
    let text = pretty(&doc_json(7, kind_regions()))?;
    let (doc, warnings) = from_str(&text)?;
    assert_eq!(warnings.iter().filter(|w| matches!(w, Warning::UnknownKeys { .. })).count(), 9, "영역 8곳 + 표의 열 하나: {warnings:?}");
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { .. } | Warning::NewerMinor { .. } | Warning::OlderVersion { .. })));
    let names: Vec<_> = doc.sections[0].regions.iter().map(|r| pad_core::regions::name(&r.body)).collect();
    assert_eq!(names, ["table", "image", "control", "include", "drawing", "mechanism", "verify", "block"]);
    assert_eq!(to_string(&doc)?, text, "저장 → 열기 → 저장이 원문 그대로(모르는 키·키 순서·숫자 표기 포함)");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등");
    // 알려진 키는 모델에 올라오고 모르는 키는 영역 extra 에 있다.
    let image = &doc.sections[0].regions[1];
    assert!(matches!(&image.body, RegionBody::Image(s) if s.get("asset_id") == Some("\"abc123\"")));
    assert_eq!(image.extra, r#"{"zz":1}"#);
    Ok(())
}

#[test]
fn regression_table_model_and_shape_errors() -> TestResult {
    let (doc, _) = from_str(&pretty(&doc_json(7, kind_regions()))?)?;
    let RegionBody::Table(spec) = &doc.sections[0].regions[0].body else { return Err("표가 아님".into()) };
    assert_eq!((spec.columns.len(), spec.cells.len()), (2, 2));
    assert_eq!(spec.columns[0].unit.as_deref(), Some("mm"));
    assert_eq!(spec.columns[0].extra, r#"{"fmt":"0.0"}"#);
    assert_eq!(spec.columns[1].unit, None);
    assert_eq!(spec.cells[0][1], "=x*2");
    let bad = |region: Value| from_str(&pretty(&doc_json(7, json!([region]))).unwrap_or_default());
    assert!(matches!(bad(json!({"id": "t", "type": "table", "columns": [{"name": "x"}], "cells": [["1", "2"]]})), Err(Error::Invalid { .. })), "행 길이 ≠ 열 수");
    assert!(matches!(bad(json!({"id": "t", "type": "table", "columns": [{"name": "x"}], "cells": [[1]]})), Err(Error::Invalid { .. })), "셀은 문자열");
    assert!(matches!(bad(json!({"id": "t", "type": "table", "columns": [{"unit": "mm"}], "cells": []})), Err(Error::Invalid { .. })), "열 이름 필수");
    assert!(matches!(bad(json!({"id": "t", "type": "table", "columns": "x"})), Err(Error::Invalid { .. })));
    Ok(())
}

#[test]
fn regression_common_keys_area_canvas_and_meta_keys_roundtrip() -> TestResult {
    let mut v = doc_json(
        7,
        json!([{"id": "m1", "type": "math", "calc_on": true, "source": "a := 1", "tags": ["b", "a"], "memo": "메모", "canvas": {"x": 10, "y": 20.5, "w": 80, "h": 30}}]),
    );
    let regions = v["sections"][0]["regions"].clone();
    v["sections"] = json!([{"id": "s1", "kind": "flow", "area": {"collapsed": true, "calc_off": true}, "regions": regions, "children": []}]);
    v["meta"]["calc_options"] = json!({"tol": 1e-9});
    v["meta"]["currency"] = json!("KRW");
    v["meta"]["styles"] = json!({"h1": {"size": 20}});
    v["meta"]["header_footer"] = json!({"header": "머리말"});
    let text = pretty(&v)?;
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let r = &doc.sections[0].regions[0];
    assert_eq!((r.tags.clone(), r.memo.as_str(), r.canvas), (vec!["b".to_owned(), "a".to_owned()], "메모", Some(Canvas { x: 10.0, y: 20.5, w: 80.0, h: 30.0 })));
    assert_eq!(doc.sections[0].area, Area { collapsed: true, protected: false, calc_off: true });
    assert_eq!(doc.meta.currency, "\"KRW\"");
    assert_eq!(to_string(&doc)?, text);
    Ok(())
}

#[test]
fn edge_wrong_typed_common_keys_stay_as_unknown_keys() -> TestResult {
    let region = json!({"id": "m1", "type": "math", "calc_on": true, "source": "a := 1",
        "tags": "x", "memo": 5, "canvas": {"x": "a", "y": 0, "w": 1, "h": 1}});
    let mut v = doc_json(7, json!([region, {"id": "m2", "type": "math", "calc_on": true, "source": "b := 1", "tags": [], "memo": "", "canvas": {"x": 0, "y": 0, "w": -1, "h": 1}, "extra_ok": 1}]));
    v["sections"][0]["area"] = json!({"collapsed": 1});
    let text = pretty(&v)?;
    let (doc, _) = from_str(&text)?;
    let (a, b) = (&doc.sections[0].regions[0], &doc.sections[0].regions[1]);
    assert!(a.tags.is_empty() && a.memo.is_empty() && a.canvas.is_none() && b.canvas.is_none() && b.tags.is_empty());
    assert_eq!(doc.sections[0].area, Area::default());
    assert_eq!(to_string(&doc)?, text, "형식이 틀린 값은 오류 없이 그대로 되쓴다");
    Ok(())
}

#[test]
fn regression_old_versions_open_and_upgrade_without_changing_the_rest() -> TestResult {
    let regions = json!([
        {"id": "m1", "type": "math", "calc_on": true, "show_steps": true, "source": "F := m*a"},
        {"id": "t1", "type": "text", "calc_on": true, "body": {"type": "doc"}},
        {"id": "s1", "type": "selector", "calc_on": true, "tool_id": "x", "inputs": {"p": "1"}}
    ]);
    for minor in [0_u64, 1, 2, 3] {
        let old = pretty(&doc_json(minor, regions.clone()))?;
        let (doc, warnings) = from_str(&old)?;
        assert!(warnings.contains(&Warning::OlderVersion { file: (1, minor as u32) }), "1.{minor}: {warnings:?}");
        assert_eq!(to_string(&doc)?, pretty(&doc_json(7, regions.clone()))?, "1.{minor} 저장은 판 숫자만 7 로 올라간다");
    }
    assert_eq!(FORMAT_VERSION, (1, 7));
    Ok(())
}

#[test]
fn regression_newer_minor_keeps_its_version_and_new_kind_text() -> TestResult {
    let text = pretty(&doc_json(99, kind_regions()))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 99) }));
    assert_eq!(to_string(&doc)?, text, "더 새 부 판은 그 판을 유지하며 원문 그대로");
    Ok(())
}

#[test]
fn regression_unknown_type_is_still_kept_raw() -> TestResult {
    let region = json!({"id": "p", "type": "hologram", "calc_on": false, "traces": [1], "tags": ["x"]});
    let text = pretty(&doc_json(7, json!([region])))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.contains(&Warning::UnknownRegion { id: "p".into(), kind: "hologram".into() }));
    assert_eq!(doc.sections[0].regions[0].tags, ["x"], "모르는 영역의 공통 키는 원문에 두고 값만 모델로 읽는다");
    assert_eq!(to_string(&doc)?, text);
    Ok(())
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-regions-c1", name)
}

#[test]
fn regression_journal_recovers_kind_and_layout_ops() -> TestResult {
    let d = dir("journal")?;
    let (base, _) = from_str(&pretty(&doc_json(7, kind_regions()))?)?;
    let new_table = table::Spec {
        columns: vec![table::Column { name: "q".into(), unit: None, extra: String::new() }],
        cells: vec![vec!["7".into()]],
    };
    let ops = vec![
        EditOp::Kind { region: "t1".into(), op: KindOp::Table(SetSpec(new_table)) },
        EditOp::Kind {
            region: "i1".into(),
            op: KindOp::Image(SetSpec(pad_core::RawSpec { fields: vec![("asset_id".into(), "\"zzz\"".into()), ("alt".into(), "null".into())] })),
        },
        EditOp::SetLayout { region: "c1".into(), canvas: Some(Canvas { x: 1.5, y: 2.0, w: 3.0, h: 4.0 }) },
        EditOp::SetLayout { region: "c1".into(), canvas: None },
    ];
    let path = d.join("a.odpad.journal");
    let mut journal = Journal::start(&path, &base)?;
    let mut expected = base.clone();
    for op in &ops {
        apply_op(&mut expected, op.clone())?;
    }
    journal.append(&ops)?;
    let recovered = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((recovered.applied, recovered.warnings.is_empty()), (4, true));
    assert_eq!(recovered.doc, expected);
    // 역 op 도 저널에 쓸 수 있다(undo 가 적용한 op 를 그대로 덧붙임).
    let mut doc = expected.clone();
    let inverses: Vec<_> = ops.iter().map(|op| apply_op(&mut doc, op.clone())).collect::<Result<_, _>>()?;
    journal.append(&inverses)?;
    assert_eq!(Journal::recover(&path)?.ok_or("저널 없음")?.applied, 8);
    journal.clear()?;
    Ok(())
}

#[test]
fn edge_journal_rejects_malformed_kind_lines() -> TestResult {
    let d = dir("malformed")?;
    let (base, _) = from_str(&pretty(&doc_json(7, kind_regions()))?)?;
    let path = d.join("a.odpad.journal");
    drop(Journal::start(&path, &base)?);
    let head = fs::read_to_string(&path)?;
    let good_spec = json!({"columns": [{"name": "q"}], "cells": [["1"]]});
    let cases = [
        json!({"op": "kind", "kind": "table", "name": "set", "region": "t1", "spec": {"columns": [{"name": "q"}], "cells": [["1", "2"]]}}),
        json!({"op": "kind", "kind": "table", "name": "set", "region": "t1", "spec": {"columns": [], "cells": [], "extra": 1}}),
        json!({"op": "kind", "kind": "table", "name": "other", "region": "t1", "spec": good_spec}),
        json!({"op": "kind", "kind": "hologram", "name": "set", "region": "t1", "spec": {}}),
        json!({"op": "set_layout", "region": "t1", "canvas": {"x": 1}}),
    ];
    for (i, line) in cases.iter().enumerate() {
        let p = d.join(format!("c{i}.journal"));
        fs::write(&p, format!("{head}{line}\n"))?;
        let r = Journal::recover(&p)?.ok_or("저널 없음")?;
        assert_eq!((r.applied, r.warnings.len()), (0, 1), "case {i}: {:?}", r.warnings);
    }
    Ok(())
}

#[test]
fn regression_assets_hook_lists_image_references() -> TestResult {
    let (doc, _) = from_str(&pretty(&doc_json(7, kind_regions()))?)?;
    assert_eq!(assets::referenced(&doc).into_iter().collect::<Vec<_>>(), vec!["abc123".to_owned()]);
    assert_eq!(assets::dir_of(&PathBuf::from("C:/x/보고서.odpad")), PathBuf::from("C:/x/보고서.assets"));
    // 쓰기는 hook 을 거쳐도 문서 결과가 같다.
    let d = dir("write")?;
    let path = d.join("w.odpad");
    pad_file::write(&path, &doc)?;
    assert_eq!(pad_file::read(&path)?.0, doc);
    Ok(())
}

/// pad-c1 1 결함 2: 모르는 종류 영역의 배치·태그·메모 편집이 저장에 반영되고, 원문의 다른 키는 그대로다.
#[test]
fn regression_unknown_region_common_key_edits_survive_save() -> TestResult {
    let region = json!({"id": "p", "type": "hologram", "traces": [1], "memo": "옛", "tags": ["x"], "canvas": {"x": 1, "y": 2, "w": 3, "h": 4}});
    let (mut doc, _) = from_str(&pretty(&doc_json(7, json!([region])))?)?;
    let r = &doc.sections[0].regions[0];
    assert_eq!((r.tags.clone(), r.memo.as_str(), r.canvas), (vec!["x".to_owned()], "옛", Some(Canvas { x: 1.0, y: 2.0, w: 3.0, h: 4.0 })));

    let canvas = Canvas { x: 10.0, y: 20.0, w: 30.0, h: 40.0 };
    apply_op(&mut doc, EditOp::SetLayout { region: "p".into(), canvas: Some(canvas) })?;
    doc.sections[0].regions[0].memo = "새".into();
    doc.sections[0].regions[0].tags.clear();
    let saved: Value = serde_json::from_str(&to_string(&doc)?)?;
    let p = &saved["sections"][0]["regions"][0];
    assert_eq!(p["canvas"], json!({"x": 10, "y": 20, "w": 30, "h": 40}));
    assert_eq!((p["memo"].clone(), p.get("tags"), p["traces"].clone()), (json!("새"), None, json!([1])));

    apply_op(&mut doc, EditOp::SetLayout { region: "p".into(), canvas: None })?;
    let saved: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert!(saved["sections"][0]["regions"][0].get("canvas").is_none());
    Ok(())
}
