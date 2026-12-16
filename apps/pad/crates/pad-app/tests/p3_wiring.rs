//! 물결 5 통합 시험(앱 경계, 창 없음): program 함수·solve 블록이 문서 평가에서 다른 영역에 쓰이고(신뢰 문서만 코드 실행),
//! 그래프 영역이 PLT1 프레임을 내고, DXF 가져오기·내보내기 명령이 대화상자 인정 경로로만 돌며, 기구 영역 보고가 화면 결과에 실린다.
//! 기대값은 손계산이다(f(3)=3²+k, √k, 기구 값은 가짜 엔진 응답 그대로).
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-p3", name)
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn doc_json(sections: Value) -> Value {
    json!({"id": "d1", "meta": {"title": "통합", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"}, "sections": sections})
}

fn flow(regions: Value) -> Value {
    json!({"id": "s1", "kind": "flow", "regions": regions, "children": []})
}

/// 문서를 파일로 쓰고 연다(`trust` 면 그 문서를 신뢰한다). 요약과 id 를 돌려준다.
fn open(docs: &mut Docs, root: &Path, doc: &Value, trust: bool) -> Result<(String, Value), Box<dyn StdError>> {
    let path = root.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(&doc.to_string())?.0)?;
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let summary = docs.open_from_web(s(&path).as_str())?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    if trust {
        let approved = docs.trust_path(&id)?;
        let shown = docs.trust_document(&id, &approved, false)?;
        return Ok((id, shown));
    }
    Ok((id, summary))
}

fn app(root: &Path) -> Docs {
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs
}

fn text<'a>(summary: &'a Value, region: &str) -> &'a str {
    summary["results"][region]["text"].as_str().unwrap_or("")
}

#[test]
fn integration_program_function_and_solve_block_reach_other_regions_only_in_trusted_documents() -> TestResult {
    let root = dir("program")?;
    let doc = doc_json(json!([
        flow(json!([
            {"id": "k", "type": "math", "calc_on": true, "source": "k := 2"},
            {"id": "p", "type": "program", "calc_on": true, "source": "return x^2 + k", "name": "f(x)"},
            {"id": "y", "type": "math", "calc_on": true, "source": "y := f(3)"},
            {"id": "sol", "type": "solve", "calc_on": true, "source": "r := find(x)", "section": "sv"},
            {"id": "z", "type": "math", "calc_on": true, "source": "z := r + 1"}
        ])),
        {"id": "sv", "kind": "solve", "regions": [
            {"id": "sv1", "type": "math", "calc_on": true, "source": "x := 1"},
            {"id": "sv2", "type": "math", "calc_on": true, "source": "x^2 == k"}
        ], "children": []}
    ]));
    // 신뢰 전: 코드 영역은 실행하지 않아 f(3) 은 오류 값이다(조용한 0 금지).
    let mut docs = app(&root);
    let (id, before) = open(&mut docs, &root, &doc, false)?;
    assert!(before["results"]["y"]["error"].is_string(), "{}", before["results"]["y"]);
    // 신뢰 뒤: f(3) = 3² + 2 = 11, 솔브 r = √2 → z = √2 + 1.
    let after = docs.trust_document(&id, &docs.trust_path(&id)?, false)?;
    assert!(text(&after, "y").starts_with("11"), "{}", after["results"]["y"]);
    let z: f64 = text(&after, "z").split_whitespace().next().unwrap_or("").parse()?;
    assert!((z - (2f64.sqrt() + 1.0)).abs() < 1e-3, "{}", after["results"]["z"]);
    // 구역 줄 편집이 솔브 영역을 다시 풀게 한다: x^2 == 9 → r = 3 → z = 4.
    let edit = docs.apply(&id, &json!({"op": "set_source", "region": "sv2", "source": "x^2 == 9"}))?;
    let z: f64 = text(&edit, "z").split_whitespace().next().unwrap_or("").parse()?;
    assert!((z - 4.0).abs() < 1e-3, "{}", edit["results"]["z"]);
    Ok(())
}

#[test]
fn integration_plot_region_bin_is_a_plt1_frame_from_the_documents_names() -> TestResult {
    let root = dir("plot")?;
    let doc = doc_json(json!([flow(json!([
        {"id": "t", "type": "math", "calc_on": true, "source": "t := 0..4"},
        {"id": "g", "type": "plot", "calc_on": true, "kind": "xy", "traces": [{"x": "t", "y": "2*t"}]}
    ]))]));
    let mut docs = app(&root);
    let (id, _) = open(&mut docs, &root, &doc, false)?;
    let frame = docs.kind_call_bin(&id, "plot", "frame", &json!({"region": "g"}))?;
    assert_eq!(&frame[..4], b"PLT1");
    let head_len = u32::from_le_bytes(frame[4..8].try_into()?) as usize;
    let head: Value = serde_json::from_slice(&frame[8..8 + head_len])?;
    let n = head["series"][0]["n"].as_u64().ok_or("점 수 없음")?;
    assert_eq!(n, 5, "{head}");
    // 점 (x0, y0, x1, y1, ...) f64 LE: 두 번째 점은 (1, 2).
    let body = &frame[(8 + head_len).next_multiple_of(8)..];
    let pt = |i: usize| -> Result<f64, Box<dyn StdError>> { Ok(f64::from_le_bytes(body[i * 8..i * 8 + 8].try_into()?)) };
    assert_eq!((pt(2)?, pt(3)?), (1.0, 2.0));
    // 그래프 영역이 아닌 id 는 오류.
    assert!(docs.kind_call_bin(&id, "plot", "frame", &json!({"region": "t"})).is_err());
    Ok(())
}

fn drawing_doc() -> Value {
    doc_json(json!([flow(json!([{"id": "d1", "type": "drawing", "calc_on": true, "constraints": [],
        "shapes": [{"id": "S1", "type": "line", "p1": [0.0, 0.0], "p2": [4.0, 3.0]}, {"id": "S2", "type": "circle", "c": [1.0, 1.0], "r": 2.0}]}]))]))
}

#[test]
fn integration_dxf_round_trip_commands_use_dialog_paths_and_keep_the_original() -> TestResult {
    let root = dir("dxf")?;
    let mut docs = app(&root);
    let (id, _) = open(&mut docs, &root, &drawing_doc(), false)?;
    let before = fs::read(root.join("a.odpad"))?;
    // 내보내기: 대화상자를 거치지 않은 경로는 거절, 거친 경로는 새 파일 한 개.
    let out = root.join("out.dxf");
    assert!(docs.dxf_export(&id, "d1", s(&out).as_str()).is_err_and(|e| e.contains("거절")));
    docs.approve_picked_any(Some(out.clone()), &["dxf"], true)?;
    let exported = docs.dxf_export(&id, "d1", s(&out).as_str())?;
    assert_eq!(exported["report"]["counts"]["line"], 1, "{exported}");
    assert_eq!(exported["report"]["counts"]["circle"], 1, "{exported}");
    assert!(fs::read_to_string(&out)?.contains("AC1015"));
    // 인정은 한 번만 쓰이고, 있는 파일은 저장 인정조차 받지 못한다(덮어쓰기 없음).
    assert!(docs.dxf_export(&id, "d1", s(&out).as_str()).is_err());
    docs.approve_picked_any(Some(out.clone()), &["dxf"], true)?;
    assert!(docs.dxf_export(&id, "d1", s(&out).as_str()).is_err(), "있는 파일은 덮어쓰지 않는다");
    // 가져오기: 방금 낸 파일을 읽어 도형을 더한다(S3, S4). 편집 응답이라 되돌리기가 된다.
    docs.approve_picked_any(Some(out.clone()), &["dxf"], false)?;
    let imported = docs.dxf_import(&id, "d1", s(&out).as_str())?;
    assert_eq!(imported["report"]["counts"]["line"], 1, "{imported}");
    let shapes = |docs: &Docs| -> Result<Value, Box<dyn StdError>> {
        let summary = docs.summary_of(&id)?;
        Ok(summary["regions"][0]["spec"]["shapes"].clone())
    };
    assert_eq!(shapes(&docs)?.as_array().map(Vec::len), Some(4), "{}", shapes(&docs)?);
    docs.undo(&id)?;
    assert_eq!(shapes(&docs)?.as_array().map(Vec::len), Some(2));
    // 원본 문서 파일은 건드리지 않았다. 도면 영역이 아닌 id·모르는 확장자는 거절.
    assert_eq!(fs::read(root.join("a.odpad"))?, before);
    assert!(docs.dxf_export(&id, "nope", s(&root.join("n.dxf")).as_str()).is_err());
    assert!(docs.dxf_import(&id, "d1", s(&root.join("x.txt")).as_str()).is_err_and(|e| e.contains(".dxf")));
    Ok(())
}

/// 기구 가짜 엔진: 응답 모양은 OdysseySelector docs/mechanism_calc.md 계약(gear_train 출력 네 개 + 출처).
struct Mech;

impl SelectorEngine for Mech {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "mechanism_calc").then(ToolInfo::default)
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        let sent: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
        assert_eq!(sent["mechanism"], "gear_train");
        assert_eq!(sent["input_speed_rad_s"], 100.0, "입력 식이 엔진 단위 수치로 나간다");
        let src = json!({"book": "시험용", "pages": "1", "equations": "(1)"});
        Ok(json!({
            "ok": true, "tool": "mechanism_calc", "mechanism": "gear_train", "input": sent,
            "values": {"speed_ratio": 2.0, "torque_ratio": 0.5, "output_speed_rad_s": 50.0, "output_torque_Nm": 8.0},
            "source": {"speed_ratio": src, "torque_ratio": src, "output_speed_rad_s": src, "output_torque_Nm": src},
            "notes": []
        })
        .to_string())
    }
}

#[test]
fn integration_mechanism_report_is_carried_in_the_screen_results() -> TestResult {
    let root = dir("mech")?;
    let doc = doc_json(json!([flow(json!([
        {"id": "w", "type": "math", "calc_on": true, "source": "w := 100 rad/s"},
        {"id": "m", "type": "mechanism", "calc_on": true, "kind": "gear_train", "diagram": "quantitative",
         "params": {"stage_count": "1", "stage1_driver_teeth": "20", "stage1_driven_teeth": "40", "input_speed_rad_s": "w"}}
    ]))]));
    let mut docs = app(&root);
    docs.set_selector(Arc::new(CachedSelector::new(Mech)))?;
    // 신뢰 전에는 엔진이 묶이지 않은 것으로 본다(unsupported 보고, 오류 아님).
    let (id, _) = open(&mut docs, &root, &doc, false)?;
    let shown = docs.summary_of(&id)?;
    assert!(shown["results"]["m"].get("mechanism").is_none_or(|m| m["ok"] == false), "{}", shown["results"]["m"]);
    let trusted = docs.trust_document(&id, &docs.trust_path(&id)?, false)?;
    let report = &trusted["results"]["m"]["mechanism"];
    assert_eq!(report["ok"], true, "{}", trusted["results"]["m"]);
    assert_eq!(report["mechanism"], "gear_train");
    assert_eq!(report["values"][0], json!({"key": "speed_ratio", "unit": "", "value": 2.0}));
    assert_eq!(report["values"][3]["key"], "output_torque_Nm");
    assert!(report["source"]["speed_ratio"].is_object(), "출처가 화면까지 간다");
    assert!(trusted["results"]["m"]["text"].as_str().is_some_and(|t| t.contains("gear_train")));
    Ok(())
}
