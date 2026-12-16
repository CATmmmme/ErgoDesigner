//! P3-C3 파일 계약(판 1.4): 새 종류 4개 왕복(모르는 키 포함)·옛 판(1.3) 열기·부 판 숫자·키워드 숨김 키·저널 5판과 옛 4판 읽기·모르는 종류 보존.
use pad_core::{EditOp, KindOp, RawSpec, RegionBody, SetSpec};
use pad_file::{Error, FORMAT_VERSION, Journal, Warning, from_str, kind_op_from_json, to_string};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn pretty(v: &Value) -> Result<String, serde_json::Error> {
    Ok(serde_json::to_string_pretty(v)? + "\n")
}

fn doc_json(minor: u64, regions: Value) -> Value {
    json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": minor}, "units_system": "SI", "page": {"size": "A4", "orientation": "portrait"}},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]
    })
}

/// 종류별 대표 영역: 알려진 키 + 모르는 키(`zz`).
fn p3_regions() -> Value {
    json!([
        {"id": "p1", "type": "program", "calc_on": true, "source": "s ← 0\nfor i in 1..n\n  s ← s + i\nend\nreturn s", "name": "f(n)", "zz": 1},
        {"id": "v1", "type": "solve", "calc_on": true, "source": "sol := find(x, y)", "section": "s2", "zz": {"b": 1, "a": [2.50]}},
        {"id": "g1", "type": "plot", "calc_on": true, "kind": "xy", "traces": [{"x": "t", "y": "2*t", "style": {"color": "red"}}], "axes": {"x": {"log": true}}, "legend": true, "markers": [], "zz": null},
        {"id": "a1", "type": "analysis", "calc_on": true, "kind": "beam", "engine": "orca-solver", "model": {"L": "2 m"}, "options": {}, "result": null, "pins": {"solver_tag": "x"}, "zz": "q"}
    ])
}

/// 1.3 에서 이미 있던 종류(도면 구속·exports, 기구 params)와 수식.
fn c1_regions() -> Value {
    json!([
        {"id": "d1", "type": "drawing", "calc_on": true, "shapes": [{"id": "l1", "kind": "line"}], "constraints": [{"id": "c1", "kind": "horizontal", "of": ["l1"]}], "exports": {"L": "dim1"}, "scale": 1, "snap": true, "zz": [1]},
        {"id": "k1", "type": "mechanism", "calc_on": true, "kind": "four_bar", "params": {"a": "10 mm"}, "source": "문헌 p.3", "diagram": "qualitative", "zz": 2},
        {"id": "m1", "type": "math", "calc_on": true, "source": "a := 1", "zz": 3}
    ])
}

#[test]
fn golden_format_minor_is_4_and_new_kinds_roundtrip_with_unknown_keys() -> TestResult {
    assert_eq!(FORMAT_VERSION, (1, 7));
    let text = pretty(&doc_json(7, p3_regions()))?;
    let (doc, warnings) = from_str(&text)?;
    assert_eq!(warnings.iter().filter(|w| matches!(w, Warning::UnknownKeys { .. })).count(), 4, "{warnings:?}");
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { .. } | Warning::NewerMinor { .. } | Warning::OlderVersion { .. })));
    let names: Vec<_> = doc.sections[0].regions.iter().map(|r| pad_core::regions::name(&r.body)).collect();
    assert_eq!(names, ["program", "solve", "plot", "analysis"]);
    assert_eq!(to_string(&doc)?, text, "저장 → 열기 → 저장이 원문 그대로(모르는 키·키 순서·숫자 표기·줄바꿈 글 포함)");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등");
    let RegionBody::Plot(plot) = &doc.sections[0].regions[2].body else { return Err("그래프가 아님".into()) };
    assert_eq!(plot.get("kind"), Some("\"xy\""));
    assert_eq!(doc.sections[0].regions[1].extra, r#"{"zz":{"b":1,"a":[2.5]}}"#);
    Ok(())
}

#[test]
fn regression_v13_file_opens_and_resave_keeps_unknown_keys_and_only_the_minor_changes() -> TestResult {
    let old = pretty(&doc_json(3, c1_regions()))?;
    let (doc, warnings) = from_str(&old)?;
    assert!(warnings.contains(&Warning::OlderVersion { file: (1, 3) }), "{warnings:?}");
    assert_eq!(warnings.iter().filter(|w| matches!(w, Warning::UnknownKeys { .. })).count(), 3);
    assert_eq!(to_string(&doc)?, pretty(&doc_json(7, c1_regions()))?, "1.3 저장은 판 숫자만 7 로 올라간다");
    Ok(())
}

#[test]
fn regression_newer_minor_with_new_kinds_is_kept_byte_for_byte() -> TestResult {
    let text = pretty(&doc_json(11, p3_regions()))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 11) }));
    assert_eq!(to_string(&doc)?, text);
    Ok(())
}

#[test]
fn regression_unrelated_unknown_type_still_kept_raw() -> TestResult {
    let region = json!({"id": "x", "type": "hologram", "calc_on": false, "kind": "xy"});
    let text = pretty(&doc_json(7, json!([region])))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.contains(&Warning::UnknownRegion { id: "x".into(), kind: "hologram".into() }));
    assert_eq!(to_string(&doc)?, text);
    Ok(())
}

#[test]
fn edge_future_plot_kind_and_odd_values_open_without_the_edit_check() -> TestResult {
    // 파일을 열 때는 plot::check 를 거치지 않는다 — 5단계(hexbin …)나 더 새 판이 쓴 값도 그대로 되쓴다.
    let region = json!({"id": "g", "type": "plot", "calc_on": true, "kind": "hexbin", "traces": "later", "axes": 5});
    let text = pretty(&doc_json(7, json!([region])))?;
    let (doc, _) = from_str(&text)?;
    assert_eq!(to_string(&doc)?, text);
    Ok(())
}

#[test]
fn regression_hide_keywords_reads_only_the_exact_show_shape_and_writes_only_when_on() -> TestResult {
    let region = |extra: Value| {
        let mut r = json!({"id": "m", "type": "math", "calc_on": true, "source": "x -> simplify"});
        if let (Value::Object(m), Value::Object(e)) = (&mut r, extra) {
            m.extend(e);
        }
        r
    };
    // 켠 영역: 모델 true, 파일은 show 한 칸으로 되돌아온다.
    // 파일 쓰기 순서: 공통 id·type·calc_on, show_steps, show(키워드), 본문 키.
    let on = json!({"id": "m", "type": "math", "calc_on": true, "show": {"keywords": false}, "source": "x -> simplify"});
    let text = pretty(&doc_json(7, json!([on])))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(doc.sections[0].regions[0].hide_keywords);
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { .. })), "{warnings:?}");
    assert_eq!(to_string(&doc)?, text);
    // 키가 없으면 꺼짐이고 쓰지 않는다.
    let plain = pretty(&doc_json(7, json!([region(json!({}))])))?;
    let (doc, _) = from_str(&plain)?;
    assert!(!doc.sections[0].regions[0].hide_keywords);
    assert_eq!(to_string(&doc)?, plain);
    // 그 밖의 show 모양(기본값 true·다른 키 동반·다른 형)은 모르는 키로 그대로 보존하고 모델은 꺼짐.
    for show in [json!({"keywords": true}), json!({"keywords": false, "steps": true}), json!({"keywords": "no"}), json!(5), json!({})] {
        let text = pretty(&doc_json(7, json!([region(json!({ "show": show }))])))?;
        let (doc, _) = from_str(&text)?;
        assert!(!doc.sections[0].regions[0].hide_keywords, "{show}");
        assert_eq!(to_string(&doc)?, text, "{show}");
    }
    // 수식 영역이 아니면 같은 이름 키도 모르는 키다.
    let text = pretty(&doc_json(7, json!([{"id": "t", "type": "text", "calc_on": true, "body": {}, "show": {"keywords": false}}])))?;
    let (doc, _) = from_str(&text)?;
    assert!(!doc.sections[0].regions[0].hide_keywords);
    assert_eq!(to_string(&doc)?, text);
    // 모델에서 켜면 쓰이고 다시 열면 켜져 있다.
    let (mut doc, _) = from_str(&plain)?;
    doc.sections[0].regions[0].hide_keywords = true;
    assert_eq!(from_str(&to_string(&doc)?)?.0, doc);
    Ok(())
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-regions-c3", name)
}

fn raw(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() }
}

#[test]
fn regression_kind_ops_of_new_kinds_roundtrip_through_json_and_the_journal() -> TestResult {
    let d = dir("journal")?;
    let (base, _) = from_str(&pretty(&doc_json(7, p3_regions()))?)?;
    let ops = vec![
        EditOp::Kind { region: "p1".into(), op: KindOp::Program(SetSpec(raw(&[("source", "\"return 1\""), ("name", "\"y\"")]))) },
        EditOp::Kind { region: "v1".into(), op: KindOp::Solve(SetSpec(raw(&[("source", "\"minimize(f, x)\"")]))) },
        EditOp::Kind { region: "g1".into(), op: KindOp::Plot(SetSpec(raw(&[("kind", "\"scatter\""), ("traces", r#"[{"x":"a","y":"b"}]"#)]))) },
        EditOp::Kind { region: "a1".into(), op: KindOp::Analysis(SetSpec(raw(&[("kind", "\"plate\""), ("model", r#"{"t":"10 mm"}"#)]))) },
    ];
    let path = d.join("a.odpad.journal");
    let mut journal = Journal::start(&path, &base)?;
    let mut expected = base.clone();
    for op in &ops {
        op.clone().replay(&mut expected)?; // 해석 영역의 옛 저널 줄도 복구한다(새 편집은 apply_op 가 거절하지만 저널 재생은 막지 않는다, 2026-11-25)
    }
    journal.append(&ops)?;
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (4, true));
    assert_eq!(rec.doc, expected);
    // 화면이 보내는 JSON(저널 줄과 같은 모양)도 같은 op 로 읽힌다.
    let line = json!({"kind": "plot", "region": "g1", "spec": {"kind": "xy", "traces": [{"x": "t", "y": "t"}]}});
    let op = kind_op_from_json(line)?;
    assert!(matches!(op, EditOp::Kind { op: KindOp::Plot(_), .. }));
    journal.clear()?;
    Ok(())
}

#[test]
fn regression_journal_v4_head_is_still_read_and_other_versions_are_refused() -> TestResult {
    let d = dir("v4")?;
    let (base, _) = from_str(&pretty(&doc_json(7, p3_regions()))?)?;
    let path = d.join("a.odpad.journal");
    let op = EditOp::Kind { region: "p1".into(), op: KindOp::Program(SetSpec(raw(&[("source", "\"return 3\"")]))) };
    let mut journal = Journal::start(&path, &base)?;
    journal.append(std::slice::from_ref(&op))?;
    drop(journal);
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("\"journal\":12"), "새 저널은 12판");
    let old = d.join("old.journal");
    fs::write(&old, text.replacen("\"journal\":12", "\"journal\":4", 1))?;
    let rec = Journal::recover(&old)?.ok_or("저널 없음")?;
    assert_eq!(rec.applied, 1, "옛 4판 머리도 읽는다");
    let future = d.join("future.journal");
    fs::write(&future, text.replacen("\"journal\":12", "\"journal\":13", 1))?;
    assert!(matches!(Journal::recover(&future), Err(Error::Invalid { .. })), "모르는 새 판은 거절(파일 그대로)");
    Ok(())
}

#[test]
fn edge_journal_lines_with_bad_new_kind_specs_are_rejected() -> TestResult {
    let d = dir("malformed")?;
    let (base, _) = from_str(&pretty(&doc_json(7, p3_regions()))?)?;
    let path = d.join("a.odpad.journal");
    drop(Journal::start(&path, &base)?);
    let head = fs::read_to_string(&path)?;
    let cases = [
        json!({"op": "kind", "kind": "solve", "name": "set", "region": "v1", "spec": {"nope": 1}}),
        json!({"op": "kind", "kind": "plot", "name": "set", "region": "g1", "spec": {"nope": 1}}),
        json!({"op": "kind", "kind": "analysis", "name": "set", "region": "p1", "spec": {"kind": "beam"}}),
        json!({"op": "kind", "kind": "program", "name": "other", "region": "p1", "spec": {}}),
    ];
    for (i, line) in cases.iter().enumerate() {
        let p = d.join(format!("c{i}.journal"));
        fs::write(&p, format!("{head}{line}\n"))?;
        let r = Journal::recover(&p)?.ok_or("저널 없음")?;
        assert_eq!((r.applied, r.warnings.len()), (0, 1), "case {i}: {:?}", r.warnings);
    }
    // pad-c3 1: 종류 이름(hexbin)은 새 편집 검사의 몫이다 — 파일이 허용하는 값으로 되돌린 undo 의 저널 줄이므로 복구는 받아들인다.
    let p = d.join("hexbin.journal");
    fs::write(&p, format!("{head}{}\n", json!({"op": "kind", "kind": "plot", "name": "set", "region": "g1", "spec": {"kind": "hexbin"}})))?;
    let r = Journal::recover(&p)?.ok_or("저널 없음")?;
    assert_eq!((r.applied, r.warnings.len()), (1, 0), "{:?}", r.warnings);
    Ok(())
}

/// 해석 기능을 걷은 뒤(2026-11-25)에도 해석 영역이 든 옛 문서의 저장 내용(`kind`·`engine`·`model`·`options`·`result`·`pins`)은 열기 → 저장에서 한 글자도 바뀌지 않고,
/// 그 영역을 고치는 옛 저널 줄(`kind` op)은 복구에서 그대로 적용된다(새 편집만 거절 — 저널 판은 올리지 않았다).
#[test]
fn regression_removed_analysis_feature_keeps_saved_regions_and_old_journal_lines() -> TestResult {
    let saved = json!({
        "id": "a1", "type": "analysis", "calc_on": true, "kind": "beam", "engine": "orca-solver",
        "model": {"support": "cantilever", "length_mm": "200 mm", "width_mm": 10, "load_N": "100 N", "E_MPa": "210 GPa"},
        "options": {"mesh": {"nx": 20, "ny": 4, "nz": 4}},
        "result": {"template": "beam", "input": {"length_mm": 200.0}, "data": {"summary": {"max_displacement_mm": 1.52123, "max_von_mises_MPa": 120.4}, "mesh": {"element": "C3D10", "nodes": 100, "elements": 40}, "notes": ["선형 등방 소변형 모델"]}, "ms": 812},
        "pins": {"solver_tag": "0.4.0", "exe_version": "0.4.0"}, "zz": [1]
    });
    let text = pretty(&doc_json(7, json!([saved])))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { .. } | Warning::NewerMinor { .. } | Warning::OlderVersion { .. })), "{warnings:?}");
    let RegionBody::Analysis(spec) = &doc.sections[0].regions[0].body else { return Err("해석 영역이 아님".into()) };
    for key in ["kind", "engine", "model", "options", "result", "pins"] {
        assert!(spec.get(key).is_some(), "{key} 를 잃었다");
    }
    assert_eq!(to_string(&doc)?, text, "열기 → 저장이 원문 그대로");
    assert_eq!(to_string(&from_str(&to_string(&doc)?)?.0)?, text, "멱등");

    let d = dir("analysis-journal")?;
    let path = d.join("a.odpad.journal");
    drop(Journal::start(&path, &doc)?);
    let head = fs::read_to_string(&path)?;
    let line = json!({"op": "kind", "kind": "analysis", "name": "set", "region": "a1", "spec": {"kind": "plate", "engine": "orca-solver", "model": {"length_mm": 100}, "result": {"data": {"summary": {"max_displacement_mm": 0.5}}}}});
    fs::write(&path, format!("{head}{line}\n"))?;
    let r = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((r.applied, r.warnings.len()), (1, 0), "{:?}", r.warnings);
    let RegionBody::Analysis(spec) = &r.doc.sections[0].regions[0].body else { return Err("해석 영역이 아님".into()) };
    assert_eq!(spec.get("kind"), Some("\"plate\""));
    assert_eq!(spec.get("result"), Some(r#"{"data":{"summary":{"max_displacement_mm":0.5}}}"#));
    Ok(())
}
