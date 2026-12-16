//! R4 기구 도식 선택 왕복(앱 경계, 창 없음): 갤러리가 보내는 `{op:"kind", kind:"mechanism", spec:{figure,diagram}}` 를 받고,
//! 화면 view 의 `spec` 에 `figure` 가 실려 오며, 저장 → 다시 열기 뒤에도 같은 도식이 뜨고, 엔진 재계산이 오류를 만들지 않는다.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-mechfig", name)
}

fn open(docs: &mut Docs, path: &std::path::Path) -> Result<String, Box<dyn StdError>> {
    docs.approve_picked(Some(path.to_path_buf()), "odpad", false)?;
    let summary = docs.open_from_web(path.to_string_lossy().as_ref())?;
    Ok(summary["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn region<'a>(summary: &'a Value, id: &str) -> Result<&'a Value, Box<dyn StdError>> {
    Ok(summary["regions"].as_array().and_then(|r| r.iter().find(|v| v["id"] == id)).ok_or("영역 없음")?)
}

#[test]
fn regression_picked_figure_round_trips_through_save_and_reopen_without_an_error_result() -> TestResult {
    let root = dir("roundtrip")?;
    let path = root.join("a.odpad");
    let doc = json!({"id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": [{"id": "m1", "type": "mechanism", "calc_on": true}], "children": []}]});
    pad_file::write(&path, &pad_file::from_str(&doc.to_string())?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let id = open(&mut docs, &path)?;
    // 갤러리에서 계산 없는 기구(볼나사)를 고른다 — 이전에는 spec 의 모르는 키 'figure' 로 op 가 거절됐다.
    let update = docs.apply(&id, &json!({"op": "kind", "kind": "mechanism", "region": "m1", "spec": {"figure": "ball_screw", "diagram": "qualitative"}}))?;
    let shown = update["changed"].as_array().and_then(|c| c.iter().find(|v| v["id"] == "m1")).ok_or("바뀐 영역 없음")?;
    assert_eq!(shown["spec"]["figure"], "ball_screw", "화면 view 에 figure 가 실려야 도식을 다시 그린다: {shown}");
    assert_ne!(update["results"]["m1"]["code"], "unknown_kind", "{}", update["results"]["m1"]);
    docs.save(&id)?;
    let mut again = Docs::default();
    again.set_data_dir(root.join("data2"));
    let id2 = open(&mut again, &path)?;
    let summary = again.summary_of(&id2)?;
    let view = region(&summary, "m1")?;
    assert_eq!(view["spec"]["figure"], "ball_screw");
    assert_eq!(view["spec"]["diagram"], "qualitative");
    assert!(view["spec"].get("kind").is_none());
    let result = &summary["results"]["m1"];
    assert!(result["code"].is_null() || result["code"] == "unsupported", "계산 없는 기구는 오류 값이 아니다: {result}");
    Ok(())
}

#[test]
fn golden_insert_mechanism_with_figure_gallery_keeps_it_through_save_and_reopen_and_rejects_bad_ids() -> TestResult {
    let root = dir("spread")?;
    let path = root.join("a.odpad");
    let doc = json!({"id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": [{"id": "m1", "type": "math", "source": "a := 1"}], "children": []}]});
    pad_file::write(&path, &pad_file::from_str(&doc.to_string())?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let id = open(&mut docs, &path)?;
    // 메커니즘북 펼쳐보기: 기구 영역이 figure "gallery" 를 지닌 채 들어간다(종류 표지, 엔진 호출 없음).
    let u = docs.apply(&id, &json!({"op": "insert_region", "after": "m1", "kind": "mechanism", "figure": "gallery"}))?;
    let new_id = u["changed"][0]["id"].as_str().ok_or("id")?.to_owned();
    assert_eq!(region(&docs.summary_of(&id)?, &new_id)?["spec"], json!({"figure": "gallery"}));
    assert!(docs.apply(&id, &json!({"op": "insert_region", "kind": "mechanism", "figure": "Bad Id"})).is_err());
    docs.save(&id)?;
    let mut again = Docs::default();
    again.set_data_dir(root.join("data2"));
    let id2 = open(&mut again, &path)?;
    let summary = again.summary_of(&id2)?;
    assert_eq!(region(&summary, &new_id)?["spec"]["figure"], "gallery");
    let result = &summary["results"][&new_id];
    assert!(result["code"].is_null() || result["code"] == "unsupported", "{result}");
    Ok(())
}
