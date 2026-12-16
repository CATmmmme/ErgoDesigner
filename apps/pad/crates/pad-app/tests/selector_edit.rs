//! selector 영역 편집(G3, design-plan 5절): 영역 넣기(insert_region kind=selector)·입력 핀 고치기(set_selector)·undo/redo·저널·도구 목록.
//! 가짜 엔진으로 앱 명령의 모양과 엔진 호출을, 실제 묶음 엔진(`PAD_ENGINE_DIR`, 없으면 건너뜀)으로 볼나사 한 번을 본다. 창 없음.
mod common;
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

type TestResult = Result<(), Box<dyn StdError>>;
type Calls = Arc<Mutex<Vec<String>>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-seledit", name)
}

const REPLY: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","verdict_color":"ok",
  "headline":"사용할 수 있습니다","items":[{"key":"buckling","name":"좌굴","value":500.0,"unit":"N","status":"pass","value_state":"finite"}]}"#;

struct Fake {
    calls: Calls,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "ballscrew").then(|| ToolInfo {
            pins: BTreeMap::from([("mass_kg".into(), "kg".into())]),
            catalog_sha256: Some("ab12".into()),
            input_keys: None,
        })
    }
    fn tool_list(&self) -> Vec<Value> {
        vec![json!({"id": "ballscrew", "title": "볼스크류 선정기", "maker": "THK", "status": "검증 완료",
                    "inputs": [{"key": "mass_kg", "kind": "number", "label": "반송 질량", "unit": "kg", "value": 100.0}]})]
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push(input.to_owned());
        Ok(REPLY.to_owned())
    }
}

/// 새 문서 + 가짜 엔진. 경로 없는 문서의 저널이 갈 앱 데이터 폴더를 준다.
fn fresh(name: &str) -> Result<(Docs, String, Calls), Box<dyn StdError>> {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut docs = Docs::default();
    docs.set_data_dir(dir(name)?);
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: calls.clone() })))?;
    let s = docs.new_doc()?;
    let id = s["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, calls))
}

fn insert(docs: &mut Docs, id: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(docs.apply(id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "ballscrew"}))?)
}

#[test]
fn golden_insert_selector_region_records_pins_and_computes_with_engine_defaults() -> TestResult {
    let (mut docs, id, calls) = fresh("insert")?;
    let u = insert(&mut docs, &id)?;
    let view = &u["changed"][0];
    assert_eq!((view["kind"].as_str(), view["id"].as_str()), (Some("selector"), Some("r1")));
    // 핀(엔진 판·카탈로그 지문)이 영역에 박히고, 입력은 비어 있다.
    assert_eq!(view["selector"]["tool_id"], "ballscrew");
    assert_eq!(view["selector"]["inputs"], json!([]));
    assert_eq!(view["selector"]["pins"], json!({"selector_version": "v-fake", "catalog_sha256": "ab12"}));
    // 입력이 비면 엔진에 빈 객체가 가서 엔진 기본값으로 계산된다.
    assert_eq!(serde_json::from_str::<Value>(calls.lock().map_err(|e| e.to_string())?.first().ok_or("호출 없음")?)?, json!({}));
    assert_eq!(u["results"]["r1"]["selector"]["validity"], "complete");
    assert_eq!(u["focus"], "r1");
    Ok(())
}

#[test]
fn edge_insert_selector_needs_tool_id_a_bound_engine_and_a_known_tool() -> TestResult {
    let (mut docs, id, _) = fresh("insert-bad")?;
    let no_id = docs.apply(&id, &json!({"op": "insert_region", "kind": "selector"}));
    assert!(no_id.is_err_and(|e| e.contains("tool_id")));
    let unknown = docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "nope"}));
    assert!(unknown.is_err_and(|e| e.contains("nope")));
    // 거절된 편집은 문서와 undo 스택을 건드리지 않는다.
    let s = docs.print_snapshot(&id)?;
    assert_eq!(s["regions"], json!([]));
    assert_eq!(s["can_undo"], false);
    // 엔진이 없는 앱.
    let mut bare = Docs::default();
    bare.set_data_dir(dir("insert-bare")?);
    let s = bare.new_doc()?;
    let bid = s["id"].as_str().ok_or("id 없음")?;
    let none = bare.apply(bid, &json!({"op": "insert_region", "kind": "selector", "tool_id": "ballscrew"}));
    assert!(none.is_err_and(|e| e.contains("엔진")));
    Ok(())
}

#[test]
fn regression_set_selector_sends_changed_pins_and_undo_redo_restore() -> TestResult {
    let (mut docs, id, calls) = fresh("set")?;
    insert(&mut docs, &id)?;
    let set = json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "mass_kg", "text": "200 kg"}], "selection": null});
    let u = docs.apply(&id, &set)?;
    assert_eq!(u["changed"][0]["selector"]["inputs"], json!([{"pin": "mass_kg", "text": "200 kg"}]));
    assert_eq!(u["dirty"], true);
    let sent: Vec<Value> = calls.lock().map_err(|e| e.to_string())?.iter().map(|c| serde_json::from_str(c)).collect::<Result<_, _>>()?;
    assert_eq!(sent.last(), Some(&json!({"mass_kg": 200})), "단위를 도구 단위(kg)로 환산해 보낸다");
    let u = docs.undo(&id)?;
    assert_eq!(u["changed"][0]["selector"]["inputs"], json!([]), "undo 로 핀이 다시 빈다");
    let u = docs.redo(&id)?;
    assert_eq!(u["changed"][0]["selector"]["inputs"], json!([{"pin": "mass_kg", "text": "200 kg"}]));
    Ok(())
}

#[test]
fn edge_set_selector_rejects_bad_ops_without_touching_the_document() -> TestResult {
    let (mut docs, id, _) = fresh("set-bad")?;
    insert(&mut docs, &id)?;
    docs.apply(&id, &json!({"op": "insert_region", "after": "r1"}))?; // r2 = 수식 영역
    for (op, why) in [
        (json!({"op": "set_selector", "region": "r1"}), "inputs"),
        (json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "", "text": "1"}]}), "pin"),
        (json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "a", "text": 1}]}), "text"),
        (json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "a", "text": "1"}, {"pin": "a", "text": "2"}]}), "두 번"),
        (json!({"op": "set_selector", "region": "r2", "inputs": []}), "셀렉터 영역이 아닙니다"),
        (json!({"op": "set_selector", "region": "nope", "inputs": []}), "nope"),
    ] {
        let err = docs.apply(&id, &op).err().ok_or("거절되어야 한다")?;
        assert!(err.contains(why), "{op}: {err}");
    }
    let s = docs.print_snapshot(&id)?;
    assert_eq!(s["regions"][0]["selector"]["inputs"], json!([]));
    Ok(())
}

#[test]
fn regression_set_selector_survives_journal_recovery() -> TestResult {
    let (mut docs, id, _) = fresh("journal")?;
    insert(&mut docs, &id)?;
    docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "mass_kg", "text": "200 kg"}], "selection": {"model": "BNK"}}))?;
    let now = docs.document(&id).cloned().ok_or("문서 없음")?;
    let journal = fs::read_dir(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-seledit-journal").join("journals"))?.filter_map(Result::ok).map(|e| e.path()).next().ok_or("저널 없음")?;
    let rec = pad_file::Journal::recover(&journal)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, now, "저널 복구 == 메모리");
    Ok(())
}

#[test]
fn golden_selector_tools_lists_what_the_bound_engine_lists() -> TestResult {
    let (docs, _, _) = fresh("tools")?;
    assert_eq!(docs.selector_tools()[0]["title"], "볼스크류 선정기");
    assert_eq!(docs.selector_tools()[0]["inputs"][0]["key"], "mass_kg");
    assert_eq!(Docs::default().selector_tools(), json!([]));
    Ok(())
}

/// 실제 묶음 엔진: 볼나사 영역 넣기 → 입력 고치기 → 결과 표(항목) 한 번. 입력 단위·출처 필드가 실제 응답 모양인지도 본다.
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_ballscrew_insert_edit_and_read_the_result_table() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 실제 엔진 통합 시험");
        return Ok(());
    };
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &dir("real-log")?);
    let mut docs = Docs::default();
    docs.set_data_dir(dir("real")?);
    docs.set_selector(Arc::new(CachedSelector::new(common::bound(&selector, &engine_dir))))?;
    let tools = docs.selector_tools();
    let ball = tools.as_array().ok_or("목록 없음")?.iter().find(|t| t["id"] == "ballscrew").ok_or("볼스크류 없음")?;
    assert_eq!((ball["title"].as_str(), ball["status"].as_str()), (Some("볼스크류 선정기"), Some("검증 완료")));
    let mass = ball["inputs"].as_array().ok_or("입력 없음")?.iter().find(|i| i["key"] == "mass_kg").ok_or("mass_kg 없음")?;
    assert_eq!((mass["label"].as_str(), mass["unit"].as_str(), mass["value"].as_f64()), (Some("반송 질량"), Some("kg"), Some(100.0)));
    assert!(tools.as_array().ok_or("목록 없음")?.iter().all(|t| t["id"] != "nodeflow"), "입력 명세 없는 도구는 목록에 없다");

    let s = docs.new_doc()?;
    let id = s["id"].as_str().ok_or("id 없음")?.to_owned();
    let first = docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "ballscrew"}))?;
    let shown = &first["results"]["r1"]["selector"];
    assert_eq!(shown["validity"], "complete", "{}", first["results"]["r1"]);
    assert!(first["changed"][0]["selector"]["pins"]["catalog_sha256"].as_str().is_some_and(|h| h.len() == 64));
    let default_load = shown["report"]["items"].as_array().ok_or("items 없음")?.iter().find(|i| i["key"] == "buckling").ok_or("buckling 없음")?["value"].as_f64();

    // 입력을 고친다: 질량 100 kg → 400 kg. 같은 사례 입력으로 질량만 바꾸므로 판정 근거인 하중이 달라진다.
    let edit = json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "mass_kg", "text": "400 kg"}]});
    let second = docs.apply(&id, &edit)?;
    selector.shutdown();
    let table = &second["results"]["r1"]["selector"];
    assert_eq!(table["validity"], "complete", "{}", second["results"]["r1"]);
    let item = table["report"]["items"].as_array().ok_or("items 없음")?.iter().find(|i| i["key"] == "buckling").ok_or("buckling 없음")?;
    assert_ne!(item["value"].as_f64(), default_load, "질량을 바꾸면 항목 값이 달라진다");
    // 항목 한 줄에 표가 쓰는 필드가 모두 있다(표시 전용 글: value_text/allowed_text, 출처: source_refs).
    for key in ["name", "unit", "status", "comparison", "value_text", "allowed_text"] {
        assert!(item[key].is_string(), "{key}: {item}");
    }
    let refs = item["source_refs"].as_array().ok_or("source_refs 없음")?;
    assert!(refs.iter().all(|r| r["formula_id"].is_string() && r["page_pdf"].is_number() && r["page_printed"].is_string()), "{refs:?}");
    Ok(())
}

#[test]
fn golden_print_snapshot_carries_specs_of_the_tools_the_document_uses() -> TestResult {
    let (mut docs, id, _) = fresh("print-tools")?;
    // 셀렉터 영역이 없는 문서는 도구 명세가 비어 있다(인쇄 화면은 영역에 든 도구만 안다).
    assert_eq!(docs.print_snapshot(&id)?["tools"], json!([]));
    insert(&mut docs, &id)?;
    let tools = &docs.print_snapshot(&id)?["tools"];
    assert_eq!(tools.as_array().map(Vec::len), Some(1));
    assert_eq!(tools[0]["id"], "ballscrew");
    assert_eq!(tools[0]["title"], "볼스크류 선정기");
    assert_eq!(tools[0]["inputs"][0]["label"], "반송 질량");
    Ok(())
}

/// 실제 묶음 엔진: 편집칸으로 내는 모든 입력 키가 계산 계약(`input_keys`)에 든다 — 볼나사 `advanced`·너트 `scene_kind` 를 보내면 엔진이 `unknown_key` 로 거절한다.
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_edit_fields_stay_inside_the_calc_contract() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 실제 엔진 통합 시험");
        return Ok(());
    };
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &dir("real-contract-log")?);
    let bound = common::bound(&selector, &engine_dir);
    let list = bound.tool_list();
    assert!(!list.is_empty());
    for t in &list {
        let id = t["id"].as_str().ok_or("id 없음")?;
        let keys = bound.tool(id).and_then(|i| i.input_keys).ok_or_else(|| format!("{id}: input_keys 없음"))?;
        for i in t["inputs"].as_array().ok_or("inputs 없음")? {
            let k = i["key"].as_str().ok_or("key 없음")?;
            assert!(keys.contains(k), "{id}: 편집칸 {k} 가 계산 계약 밖");
        }
    }
    selector.shutdown();
    Ok(())
}

/// 콤보박스가 저장하는 글(`app.js` choiceText)이 실제 패드 평가기를 지나 엔진 입력 값이 된다: 글·수·단위 수·참거짓. `true` 라 쓰면 이름으로 읽혀 undefined_name(옛 결함).
struct Choices {
    calls: Calls,
}

impl SelectorEngine for Choices {
    fn version(&self) -> String {
        "v-choices".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "ballscrew").then(|| ToolInfo {
            pins: BTreeMap::from([("mode".into(), String::new()), ("flag".into(), String::new()), ("count".into(), String::new()), ("rot".into(), "°".into())]),
            catalog_sha256: None,
            input_keys: None,
        })
    }
    fn tool_list(&self) -> Vec<Value> {
        vec![json!({"id": "ballscrew", "title": "t", "maker": "x", "status": "검증 완료", "inputs": []})]
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push(input.to_owned());
        Ok(REPLY.to_owned())
    }
}

#[test]
fn regression_combobox_saved_texts_evaluate_to_the_option_values() -> TestResult {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut docs = Docs::default();
    docs.set_data_dir(dir("combo")?);
    docs.set_selector(Arc::new(CachedSelector::new(Choices { calls: calls.clone() })))?;
    let s = docs.new_doc()?;
    let id = s["id"].as_str().ok_or("id 없음")?.to_owned();
    insert(&mut docs, &id)?;
    let pins = |texts: [&str; 4]| json!([{"pin": "mode", "text": texts[0]}, {"pin": "flag", "text": texts[1]}, {"pin": "count", "text": texts[2]}, {"pin": "rot", "text": texts[3]}]);
    for (flag, want) in [("1 < 2", true), ("2 < 1", false)] {
        let u = docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": pins(["\"any\"", flag, "3", "90 °"]), "selection": null}))?;
        assert_eq!(u["results"]["r1"]["selector"]["validity"], "complete", "{flag}: {u}");
        let sent: Value = serde_json::from_str(calls.lock().map_err(|e| e.to_string())?.last().ok_or("호출 없음")?)?;
        assert_eq!(sent, json!({"mode": "any", "flag": want, "count": 3, "rot": 90}), "{flag}");
    }
    // 옛 결함: `true` 는 참거짓이 아니라 이름으로 읽혀 오류다.
    let bad = docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": pins(["\"any\"", "true", "3", "90 °"]), "selection": null}))?;
    assert_ne!(bad["results"]["r1"]["selector"]["validity"], "complete", "{bad}");
    Ok(())
}
