//! 옛 셀렉터 작업 파일(.odsel.json) 가져오기(W5-12 P2-L4): 파일 → 새 문서의 selector 영역 → 엔진이 받는 입력이 옛 값과 같다.
//! 가짜 엔진으로 값 변환(단위·분당 회수·글)을 실제 평가 경로로 확인한다. 형식은 OdysseySelector work-store.js 의 `toFile` 과 같은 모양(공개 값 예시). 창 없음.
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

type TestResult = Result<(), Box<dyn StdError>>;
type Calls = Arc<Mutex<Vec<String>>>;

const REPLY: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","verdict_color":"ok","headline":"사용할 수 있습니다","items":[]}"#;

struct Fake(Calls);

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "ballscrew").then(|| ToolInfo {
            pins: BTreeMap::from([("mass_kg".into(), "kg".into()), ("speed_rpm".into(), "min⁻¹".into()), ("lead_mm".into(), "mm".into()), ("torque".into(), "N·m".into())]),
            catalog_sha256: Some("ab12".into()),
            input_keys: Some(BTreeSet::from(["model".to_owned()])),
        })
    }
    fn tool_list(&self) -> Vec<Value> {
        vec![json!({"id": "ballscrew", "title": "볼스크류", "maker": "", "status": "", "inputs": [
            {"key": "mass_kg", "kind": "number", "label": "질량", "unit": "kg", "value": 100},
            {"key": "speed_rpm", "kind": "number", "label": "회전수", "unit": "min⁻¹", "value": 1000},
            {"key": "lead_mm", "kind": "number", "label": "리드", "unit": "mm", "value": 10},
            {"key": "torque", "kind": "number", "label": "토크", "unit": "N·m", "value": 1},
            {"key": "load_mode", "kind": "segmented", "label": "판정", "value": "min"},
            {"key": "end_filter", "kind": "segmented", "label": "끝면", "value": null},
        ]})]
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        self.0.lock().map_err(|e| e.to_string())?.push(input.to_owned());
        Ok(REPLY.to_owned())
    }
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-odsel", name)
}

fn app(name: &str) -> Result<(Docs, PathBuf, Calls), Box<dyn StdError>> {
    let calls = Calls::default();
    let d = dir(name)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.set_selector(Arc::new(CachedSelector::new(Fake(calls.clone()))))?;
    Ok((docs, d, calls))
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// 파일을 쓰고 열기 대화상자가 고른 것처럼 인정한 뒤 가져온다.
fn import(docs: &mut Docs, path: &Path, text: &str) -> Result<Value, String> {
    fs::write(path, text).map_err(|e| e.to_string())?;
    docs.approve_picked_any(Some(path.to_path_buf()), &["json"], false)?;
    docs.odsel_import(&s(path))
}

fn work(extra: Value) -> String {
    let mut w = json!({"schema": "odyssey-selector.work/1", "tool": "ballscrew", "name": "예시 작업", "created": "2026-10-20 09:00", "updated": "2026-10-21 10:00",
        "model": null, "input": {}, "input_full": null, "changed": null, "revisions": {"calc": "k1", "catalog": "c1"}, "result_summary": {"verdict": "ok"}});
    if let (Some(a), Some(b)) = (w.as_object_mut(), extra.as_object()) {
        a.extend(b.clone());
    }
    w.to_string()
}

fn last_call(calls: &Calls) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(calls.lock().map_err(|e| e.to_string())?.last().ok_or("엔진 호출 없음")?)?)
}

#[test]
fn golden_old_work_becomes_selector_region_and_engine_gets_the_same_numbers() -> TestResult {
    let (mut docs, d, calls) = app("golden")?;
    let text = work(json!({"model": "M-1", "input": {"mass_kg": 120}, "changed": ["mass_kg"], "input_full": {
        "mass_kg": 120, "speed_rpm": 1500, "lead_mm": 10.5, "torque": 2.5, "load_mode": "match", "end_filter": null, "posture": "horizontal"}}));
    let path = d.join("작업.odsel.json");
    let out = import(&mut docs, &path, &text)?;
    // 엔진이 받은 입력 = 옛 값(도구 단위 그대로). 빈 값(null)은 보내지 않고 엔진 기본값에 맡긴다.
    assert_eq!(last_call(&calls)?, json!({"mass_kg": 120, "speed_rpm": 1500, "lead_mm": 10.5, "torque": 2.5, "load_mode": "match", "model": "M-1"}));
    let notes = out["notes"].to_string();
    for needle in ["예시 작업", "posture", "end_filter", "M-1", "결과 요약"] {
        assert!(notes.contains(needle), "{needle} 가 보고에 없음: {notes}");
    }
    // 열기 대기열에 새 문서가 쌓이고, 경고로 같은 보고가 보인다.
    let pending = docs.take_pending(&[], &d);
    let opened = &pending.last().ok_or("대기열 비어 있음")?["opened"];
    assert_eq!(opened["id"], out["id"]);
    assert_eq!(opened["regions"][0]["kind"], "selector");
    assert_eq!(opened["regions"][0]["selector"]["tool_id"], "ballscrew");
    assert_eq!(opened["regions"][0]["selector"]["inputs"][0], json!({"pin": "mass_kg", "text": "120 kg"}));
    assert_eq!(opened["warnings"], out["notes"]);
    // 원본은 읽기만 했다.
    assert_eq!(fs::read_to_string(&path)?, text);
    Ok(())
}

#[test]
fn golden_work_with_changed_cells_only_and_legacy_schema() -> TestResult {
    let (mut docs, d, calls) = app("legacy")?;
    let text = work(json!({"schema": "mdesign.work/1", "input": {"lead_mm": 16}, "revisions": {}, "result_summary": null}));
    let out = import(&mut docs, &d.join("옛.mdwork.json"), &text)?;
    assert_eq!(last_call(&calls)?, json!({"lead_mm": 16}));
    assert!(out["notes"].to_string().contains("바뀐 칸만"));
    Ok(())
}

#[test]
fn edge_only_dialog_picked_json_once() -> TestResult {
    let (mut docs, d, _) = app("scope")?;
    let path = d.join("a.odsel.json");
    fs::write(&path, work(json!({})))?;
    let no_pick = docs.odsel_import(&s(&path));
    assert!(no_pick.is_err_and(|e| e.contains("거절")), "대화상자를 거치지 않은 경로는 거절");
    docs.approve_picked_any(Some(path.clone()), &["json"], false)?;
    assert!(docs.odsel_import(&s(&path)).is_ok());
    assert!(docs.odsel_import(&s(&path)).is_err_and(|e| e.contains("거절")), "한 번 쓰면 인정이 소비된다");
    assert!(docs.odsel_import("a.odsel.json").is_err_and(|e| e.contains(".json")), "상대 경로");
    let txt = d.join("b.txt");
    fs::write(&txt, work(json!({})))?;
    assert!(docs.odsel_import(&s(&txt)).is_err_and(|e| e.contains(".json")), "다른 확장자");
    Ok(())
}

#[test]
fn edge_broken_unknown_empty_and_huge_files_make_no_document() -> TestResult {
    let (mut docs, d, _) = app("bad")?;
    let huge = "x".repeat(1_100_000);
    let cases = [
        ("깨진.json", "{oops".to_owned(), "JSON"),
        ("빈.json", String::new(), "JSON"),
        ("판.json", work(json!({"schema": "odyssey-selector.work/9"})), "모르는 파일 종류"),
        ("도구.json", work(json!({"tool": "nope"})), "nope"),
        ("입력.json", work(json!({"input": [1]})), "input"),
        ("거대.json", huge, "너무 큽니다"),
    ];
    for (name, text, why) in cases {
        let r = import(&mut docs, &d.join(name), &text);
        assert!(r.as_ref().is_err_and(|e| e.contains(why)), "{name}: {r:?}");
    }
    assert!(docs.take_pending(&[], &d).is_empty(), "실패한 가져오기는 문서를 만들지 않는다");
    // 엔진이 없는 앱: 도구를 알 수 없어 거절.
    let mut bare = Docs::default();
    bare.set_data_dir(d.join("bare"));
    assert!(import(&mut bare, &d.join("엔진없음.json"), &work(json!({}))).is_err_and(|e| e.contains("ballscrew")));
    Ok(())
}

#[test]
fn regression_unconvertible_values_are_reported_not_dropped() -> TestResult {
    let (mut docs, d, calls) = app("report")?;
    let text = work(json!({"input_full": {"mass_kg": 50, "load_mode": ["a"], "scene_kind": "x"}}));
    let out = import(&mut docs, &d.join("보고.json"), &text)?;
    let notes = out["notes"].to_string();
    assert!(notes.contains("load_mode(수·글·참거짓이 아님)") && notes.contains("scene_kind"), "{notes}");
    assert_eq!(last_call(&calls)?, json!({"mass_kg": 50}));
    Ok(())
}
