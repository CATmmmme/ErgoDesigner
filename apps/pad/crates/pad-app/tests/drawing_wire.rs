//! P2 도면 연결 통합 시험(앱 경계, 창 없음): 도면 영역의 식·구속·내보내기가 문서 재계산에 들어가고(손계산 기대값),
//! 편집은 op 한 번에 저장·되돌리기 되며, 화면 명령 solve·drag 가 풀린 좌표를 돌려준다. 단위는 도면 좌표 mm.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-drawing", name)
}

fn shapes(label: &str) -> Value {
    json!([
        {"id": "S1", "type": "line", "p1": [0.0, 0.0], "p2": [30.0, 0.0]},
        {"id": "S2", "type": "dim", "p1": [0.0, 0.0], "p2": [30.0, 0.0], "at": [0.0, 5.0], "label_expr": label, "driving": "a"},
        {"id": "S3", "type": "circle", "c": [50.0, 0.0], "r": 5.0}
    ])
}

fn constraints() -> Value {
    json!([
        {"id": "F", "kind": "fix", "of": ["S1.p1"], "at": [0, 0]},
        {"id": "H", "kind": "horizontal", "of": ["S1"]},
        {"id": "D1", "kind": "coincident", "of": ["S2.p1", "S1.p1"]},
        {"id": "D2", "kind": "coincident", "of": ["S2.p2", "S1.p2"]}
    ])
}

fn doc() -> Value {
    json!({"id": "d1", "meta": {"title": "도면", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"}, "sections": [
        {"id": "s1", "kind": "flow", "children": [], "regions": [
            {"id": "m1", "type": "math", "calc_on": true, "source": "a := 40 mm"},
            {"id": "d", "type": "drawing", "calc_on": true, "shapes": [], "constraints": []},
            {"id": "m2", "type": "math", "calc_on": true, "source": "b := w + 10 mm"},
            {"id": "m3", "type": "math", "calc_on": true, "source": "c := area"}
        ]}]})
}

fn set_op(spec: &Value) -> Value {
    json!({"op": "kind", "kind": "drawing", "name": "set", "region": "d", "spec": spec})
}

fn text<'a>(r: &'a Value, id: &str) -> &'a str {
    r["results"][id]["text"].as_str().unwrap_or("")
}

#[test]
fn integration_drawing_edit_is_one_op_and_recompute_reaches_formulas_below() -> TestResult {
    let root = dir("recompute")?;
    let path = root.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(&doc().to_string())?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let summary = docs.open_from_web(path.to_string_lossy().as_ref())?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    assert!(text(&summary, "m3").contains("error") || summary["results"]["m3"]["error"].is_string(), "아직 이름 area 가 없다: {}", summary["results"]["m3"]);

    let spec = json!({"shapes": shapes("a / mm"), "constraints": constraints(),
        "exports": {"w": "S2", "area": {"measure": "area", "of": ["S3"]}}});
    let patch = docs.apply(&id, &set_op(&spec))?;
    let results = &patch["results"];
    let drawing = &results["d"]["drawing"];
    assert_eq!(drawing["solve"]["status"], "under", "{}", results["d"]);
    assert!((drawing["solve"]["shapes"][0]["p2"][0].as_f64().ok_or("x")? - 40.0).abs() < 1e-6, "구동 치수 a=40 mm 가 끝점을 옮긴다");
    let label = drawing["values"].as_array().and_then(|v| v.iter().find(|x| x["field"] == "label_expr")).ok_or("label_expr 값 없음")?;
    assert_eq!(label["text"], "40", "{label}");
    let names: Vec<&str> = drawing["names"].as_array().ok_or("names 없음")?.iter().filter_map(|n| n["name"].as_str()).collect();
    assert_eq!(names, vec!["w", "area"]);
    // 아래 식: w=40 mm → b=50 mm=0.05 m, area=25π mm²=7.85e-5 m².
    let m2 = results["m2"]["text"].as_str().unwrap_or("");
    assert!(m2.starts_with("0.05"), "{}", results["m2"]);
    assert!(results["m3"]["text"].as_str().unwrap_or("").contains("0.0000785398"), "{}", results["m3"]);
    assert!(!results["d"].to_string().contains("(미평가)"));

    // op 하나 = 되돌리기 한 번.
    let undone = docs.undo(&id)?;
    assert!(undone["results"]["d"]["drawing"]["names"].as_array().is_none_or(|n| n.is_empty()), "{}", undone["results"]["d"]);

    // 다시 하고 저장 → 다시 열기: 도형·구속·내보내기가 그대로고 같은 값이 나온다.
    docs.redo(&id)?;
    docs.save(&id)?;
    drop(docs);
    let mut again = Docs::default();
    again.set_data_dir(root.join("data2"));
    again.approve_picked(Some(path.clone()), "odpad", false)?;
    let reopened = again.open_from_web(path.to_string_lossy().as_ref())?;
    assert!((reopened["results"]["d"]["drawing"]["solve"]["shapes"][0]["p2"][0].as_f64().ok_or("x")? - 40.0).abs() < 1e-6, "{}", reopened["results"]["d"]);
    assert!(reopened["results"]["m3"]["text"].as_str().unwrap_or("").contains("0.0000785398"));
    Ok(())
}

#[test]
fn integration_solve_and_drag_commands_return_solved_shapes_without_touching_the_document() -> TestResult {
    let root = dir("commands")?;
    let path = root.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(&doc().to_string())?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id")?.to_owned();
    let spec = json!({"shapes": shapes("a / mm"), "constraints": constraints()});
    // 다시 풀기: 구동 치수 50 → 끝점 (50, 0).
    let solved = docs.kind_call(&id, "drawing", "solve", &json!({"spec": spec, "driving": {"S2": 50.0}}))?;
    assert!((solved["shapes"][0]["p2"][0].as_f64().ok_or("x")? - 50.0).abs() < 1e-6, "{solved}");
    assert_eq!(solved["constrained"], true);
    // 끌기: 수평·고정 구속 안에서 S1.p2 를 (20, 0) 으로 끈다. 구속 밖(20, 15)이면 모순이라 마지막 해가 그대로다.
    let dragged = docs.kind_call(&id, "drawing", "drag", &json!({"spec": {"shapes": [shapes("")[0]], "constraints": [constraints()[0], constraints()[1]]}, "ref": "S1.p2", "target": [20.0, 0.0]}))?;
    let p2 = &dragged["shapes"][0]["p2"];
    assert!((p2[0].as_f64().ok_or("x")? - 20.0).abs() < 1e-6 && p2[1].as_f64().ok_or("y")?.abs() < 1e-6, "{dragged}");
    let off = docs.kind_call(&id, "drawing", "drag", &json!({"spec": {"shapes": [shapes("")[0]], "constraints": [constraints()[0], constraints()[1]]}, "ref": "S1.p2", "target": [20.0, 15.0]}))?;
    assert_eq!(off["status"], "conflict");
    assert_eq!(off["shapes"][0]["p2"][0], 30.0, "마지막 해 유지");
    // 잘못된 인수는 오류 문자열.
    assert!(docs.kind_call(&id, "drawing", "drag", &json!({"spec": spec, "ref": "S1.p2"})).is_err());
    assert!(docs.kind_call(&id, "drawing", "solve", &json!({})).is_err());
    // 문서는 그대로 — 영역 본문이 비어 있어 이름 w 가 없다.
    let summary = docs.summary_of(&id)?;
    assert!(summary["results"]["d"]["drawing"]["names"].as_array().is_none_or(|n| n.is_empty()), "{}", summary["results"]["d"]);
    Ok(())
}

/// DXF 내보내기는 화면·측정값과 같은 풀린 좌표로 나간다: 저장 본문은 30 mm 인데 구동 식(a = 40 mm)이 푼 도형은 40 mm.
#[test]
fn regression_dxf_export_uses_the_solved_coordinates_shown_on_screen() -> TestResult {
    let root = dir("dxf-solved")?;
    let path = root.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(&doc().to_string())?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id")?.to_owned();
    let spec = json!({"shapes": shapes("a / mm"), "constraints": constraints(), "exports": {"w": "S2"}});
    docs.apply(&id, &set_op(&spec))?;
    let saved = docs.summary_of(&id)?["regions"].as_array().and_then(|r| r.iter().find(|v| v["id"] == "d")).ok_or("영역 d")?["spec"]["shapes"][0]["p2"][0].clone();
    assert_eq!(saved, 30.0, "저장 본문은 풀리기 전 좌표 그대로");
    let out = root.join("out.dxf");
    docs.approve_picked_any(Some(out.clone()), &["dxf"], true)?;
    docs.dxf_export(&id, "d", out.to_string_lossy().as_ref())?;
    // 내보낸 파일을 다시 읽어 선의 끝점을 본다(가져오기가 더한 선은 S1 이 아닌 새 도형).
    docs.approve_picked_any(Some(out.clone()), &["dxf"], false)?;
    docs.dxf_import(&id, "d", out.to_string_lossy().as_ref())?;
    let summary = docs.summary_of(&id)?;
    let shapes = summary["regions"].as_array().and_then(|r| r.iter().find(|v| v["id"] == "d")).ok_or("영역 d")?["spec"]["shapes"].as_array().ok_or("shapes")?.clone();
    let lines: Vec<f64> = shapes.iter().skip(3).filter(|s| s["type"] == "line").flat_map(|s| [s["p1"][0].as_f64(), s["p2"][0].as_f64()]).flatten().collect();
    assert!(lines.iter().any(|x| (x - 40.0).abs() < 1e-6), "DXF 선이 화면과 같은 40 mm 여야 한다: {lines:?}");
    assert!(!lines.iter().any(|x| (x - 30.0).abs() < 1e-6), "저장 본문의 30 mm 가 나가면 안 된다: {lines:?}");
    Ok(())
}
