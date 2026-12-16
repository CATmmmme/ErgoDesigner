//! R0741: 호환 형번 절(`compat`)과 후보 목록(`partial`)은 재계산이 만들지 않고, 내보낼 때 엔진에 따로 물어 싣는다(결함 찾기 7·8) — 형번 표·형번별 항목 표·주의·해석[AI 제안]·후보 목록이 같이 나간다.
//! 앱 길을 가짜 엔진으로 확인. 창 없음.
//! 숫자·형번은 지어낸 값이다(카탈로그 값 아님).
use pad_app::{Docs, Extras, ExtrasPlan};
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::json;
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

type TestResult = Result<(), Box<dyn StdError>>;

const REPLY: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","headline":"가짜 형번 A 적합","items":[],
  "compat":{"v":1,"from":"THK","to":"IKO","count":2,"notes":["호환 = 레일 치수가 같음(허용차 0).","해석[AI 제안]: 모멘트 이름 짝짓기를 가정했다."],
   "items":[
    {"maker":"IKO","series":"XX","model":"XX 11","aliases":["XX 11 S"],
     "compared":[{"id":"rail_width","label":"레일 폭","thk_symbol":"W1","iko_symbol":"W","value":11.0}],
     "others":[{"name":"조립 높이","thk":{"symbol":"M","value":9.5},"iko":{"symbols":["H"],"values":{"H":9.5}},"same":true},
               {"name":"블록 길이","thk":{"symbol":"L","value":20.0},"iko":{"symbols":["L1","L4"],"values":{"L1":22.0,"L4":null}},"same":null}],
     "result":{"verdict":"ng","verdict_label":"부적합","headline":"XX 11: 가짜 계산 결과",
       "items":[{"key":"fs","name":"정적안전계수 fs","value":0.8,"value_text":"0.80","allowed_text":"≥ 1","comparison":"ge","status":"fail","status_label":"부적합","value_state":"finite"},
                {"key":"Lh","name":"수명 Lh","value":1200.0,"value_text":"1,200","unit":"h","status":"info","status_label":"참고","value_state":"finite"},
                {"key":"u1_Pm","name":"유닛 1 평균하중 Pm","value":9.0,"value_text":"9","status":"info","status_label":"참고","value_state":"finite"}],
       "cautions":["가짜 주의: 유닛 둘의 수명이 다릅니다"],
       "notes":["해석[AI 제안]: 모멘트 이름 짝짓기를 가정했다.","해석[AI 제안]: 하중계수 fw 는 1.5 구간으로 골랐다(가짜)"]},"error":null},
    {"maker":"IKO","series":"XX","model":"XX 12","aliases":[],"compared":[],"others":[],"result":null,"error":"가짜 까닭으로 옮기지 못함"}]}}"#;

/// 후보 목록(가짜): 가정한 칸 둘·계열 좁힘·영문 내부 이름(`stroke_mm`)이 든 모자란 조건 — 문서에는 한글 이름으로 나가야 한다.
const CANDS: &str = r#"{"ok":true,"candidates":[
  {"model":"XX 11","verdict":"partial","verdict_label":"일부만 판정","verdict_color":"warn","margin":1.46,"missing":["stroke_mm","MA_N_mm"],"ratio_text":"2.92","pending":true,"error":null,"graph":{}},
  {"model":"XX 12","verdict":"ng","verdict_label":"부적합","verdict_color":"fail","margin":0.5,"missing":[],"ratio_text":"0.5","pending":false,"error":null,"graph":{}},
  {"model":"XX 13","verdict":"unjudged","verdict_label":"판정 못 함","verdict_color":"none","margin":null,"missing":["P_direct_N"],"ratio_text":"","pending":true,"error":null,"graph":{}}],
 "partial":{"given":["P_direct_N"],"missing":{"load":[],"life":["stroke_mm"]},"assumed":[{"key":"MA_N_mm","value":0.0},{"key":"vibration_or_impact","value":false},{"key":"mount_type","value":"1_block"}],"series":"XX","sort":"margin_asc"}}"#;

/// 가짜 엔진: compat·partial 선언이 있는 도구 `lm`. 호환 절은 요청에 `compat: true` 가 있을 때만 싣는다(재계산에는 없다). 받은 입력을 모두 적는다.
#[derive(Default)]
struct Fake {
    calls: Arc<Mutex<Vec<(String, String)>>>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "lm").then(ToolInfo::default).map(|mut i| {
            i.pins = BTreeMap::from([("P_direct_N".to_owned(), "N".to_owned())]);
            i
        })
    }
    fn has_compat(&self, tool_id: &str) -> bool {
        tool_id == "lm"
    }
    fn tool_list(&self) -> Vec<serde_json::Value> {
        vec![json!({"id": "lm", "title": "가짜 LM", "maker": "가짜", "compat": true, "partial": true,
            "inputs": [{"key": "stroke_mm", "label": "스트로크"}, {"key": "P_direct_N", "label": "직접 하중 P"}, {"key": "MA_N_mm", "label": "모멘트 MA"}, {"key": "vibration_or_impact", "label": "진동·충격"},
            {"key": "mount_type", "label": "설치 방식", "options": [{"value": "4_block", "label": "4블록"}, {"value": "1_block", "label": "1블록"}]}]})]
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push((tool_id.into(), input.into()));
        let mut reply: serde_json::Value = serde_json::from_str(REPLY).map_err(|e| e.to_string())?;
        if !input.contains("\"compat\":true") {
            reply.as_object_mut().map(|o| o.remove("compat"));
        }
        Ok(reply.to_string())
    }
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push((format!("{tool_id}:candidates"), input.into()));
        Ok(CANDS.to_owned())
    }
}

mod tmp_dir;

type Calls = Arc<Mutex<Vec<(String, String)>>>;

/// 인쇄·내보내기가 호환 절·후보 목록을 싣는 3단계 중 ①·②: 일감을 복사하고(잠금 안) 엔진에 묻는다(잠금 밖). ③ 은 `print_snapshot_with`·`export_doc_with`.
fn extras_of(docs: &Docs, id: &str) -> Result<Extras, String> {
    Ok(docs.extras_plan(id)?.map(ExtrasPlan::run).unwrap_or_default())
}

/// 문서를 만들어 셀렉터 영역을 넣고(재계산이 돈다) `format` 으로 내보낸다. 엔진이 받은 요청도 돌려준다.
fn export_with_calls(format: &str) -> Result<(String, Calls), Box<dyn StdError>> {
    export_explain(format, true)
}

/// `export_with_calls` 에 '팩 결과 설명 보이기'(R0749) 를 더한 것 — `explain=false` 면 [AI 제안]·가정·근거·사유 글을 빼고 내보낸다.
fn export_explain(format: &str, explain: bool) -> Result<(String, Calls), Box<dyn StdError>> {
    static N: AtomicUsize = AtomicUsize::new(0); // 시험은 병렬로 돌므로 폴더가 겹치지 않게 한다
    let d: PathBuf = tmp_dir::temp_dir("pad-app-docexport-compat", &format!("{format}-{}", N.fetch_add(1, Ordering::SeqCst)))?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let calls: Calls = Arc::default();
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::clone(&calls) })))?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "lm"}))?;
    let recalcs = calls.lock().map_err(|e| e.to_string())?.len();
    assert!(recalcs >= 1, "영역을 넣으면 재계산이 엔진을 부른다");
    let path = d.join(format!("text.{format}"));
    docs.approve_picked_any(Some(path.clone()), &[format], true)?;
    let extras = extras_of(&docs, &id)?.with_explain(explain);
    docs.export_doc_with(&id, format, path.to_string_lossy().as_ref(), &extras)?;
    Ok((fs::read_to_string(path)?, calls))
}

fn export(format: &str) -> Result<String, Box<dyn StdError>> {
    Ok(export_with_calls(format)?.0)
}

#[test]
fn recalculation_does_not_ask_for_compat_but_export_does_once() -> TestResult {
    let (_, calls) = export_with_calls("md")?;
    let calls = calls.lock().map_err(|e| e.to_string())?;
    let with_compat: Vec<_> = calls.iter().filter(|(t, i)| t == "lm" && i.contains("\"compat\":true")).collect();
    assert_eq!(with_compat.len(), 1, "compat 요청은 내보낼 때 한 번뿐이다: {calls:?}");
    assert!(calls.iter().filter(|(t, _)| t == "lm").count() >= 2, "재계산(compat 없음)과 내보내기(compat)가 따로다");
    assert!(calls.iter().any(|(t, i)| t == "lm:candidates" && i.contains("\"partial\":true")), "후보 목록도 내보낼 때 부른다");
    Ok(())
}

#[test]
fn hiding_the_explanation_drops_only_the_four_kinds_from_the_markdown() -> TestResult {
    let on = export_explain("md", true)?.0;
    let off = export_explain("md", false)?.0;
    assert_eq!(on, export("md")?, "보임이 기본 — 인자 없는 내보내기와 같다");
    let plain = |t: &str| t.replace('\\', "");
    let (on_p, off_p) = (plain(&on), plain(&off));
    for hidden in ["해석[AI 제안]: 모멘트 이름 짝짓기를 가정했다.", "호환 = 레일 치수가 같음(허용차 0).", "가정:"] {
        assert!(on_p.contains(hidden), "보임에는 있어야 한다: {hidden}\n{on_p}");
        assert!(!off_p.contains(hidden), "숨김에서는 빠져야 한다: {hidden}\n{off_p}");
    }
    for kept in ["XX 11 같은 조건 계산", "정적안전계수 fs", "수명 Lh", "가짜 주의: 유닛 둘의 수명이 다릅니다", "XX 11"] {
        assert!(off_p.contains(kept), "값·주의는 남아야 한다: {kept}\n{off_p}");
    }
    assert!(off.len() < on.len());
    Ok(())
}

#[test]
fn print_snapshot_marks_explain_false_only_when_hidden() -> TestResult {
    let d: PathBuf = tmp_dir::temp_dir("pad-app-docexport-compat", "explain-snapshot")?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::default() })))?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "lm"}))?;
    let shown = docs.print_snapshot_with(&id, &extras_of(&docs, &id)?)?;
    assert!(shown.get("explain").is_none(), "기본 스냅숏에는 새 열쇠가 없다(옛 꼴과 같다): {shown}");
    let hidden = docs.print_snapshot_with(&id, &extras_of(&docs, &id)?.with_explain(false))?;
    assert_eq!(hidden["explain"], json!(false));
    assert_eq!(hidden["results"], shown["results"], "값·판정은 그대로(숨김은 그리는 단계)");
    Ok(())
}

#[test]
fn per_model_items_cautions_and_chosen_values_reach_markdown() -> TestResult {
    let md = export("md")?;
    for p in [
        "XX 11 같은 조건 계산",
        "정적안전계수 fs",
        "수명 Lh",
        "가짜 주의: 유닛 둘의 수명이 다릅니다",
        "하중계수 fw 는 1.5 구간으로 골랐다(가짜)", // 이 형번에만 해당하는 [AI 제안] 해석(고른 값)
    ] {
        assert!(md.contains(p), "{p}:\n{md}");
    }
    assert!(!md.contains("유닛 1 평균하중"), "유닛별 중간 줄은 문서에 싣지 않는다:\n{md}");
    assert_eq!(md.matches("모멘트 이름 짝짓기를 가정했다").count(), 1, "절 전체에 같은 해석 글은 한 번만:\n{md}");
    Ok(())
}

#[test]
fn candidate_list_reaches_markdown_with_korean_names_and_assumptions() -> TestResult {
    let md = export("md")?;
    for p in [
        "후보 목록 · 3개",
        "넣은 조건 1칸",
        "계열 XX 만",
        "가정: 모멘트 MA 0 · 진동·충격 끔 · 설치 방식 1블록", // 선택지 값은 도구 정의의 이름표로(2회차 6)
        "수명 조건이 모자라 수명 항목은 판정 못 함: 스트로크",
        "XX 11",
        "일부만 판정",
        "1.46",
        "판정 못 함: 스트로크, 모멘트 MA",
        "부적합",
        "판정 못 함: 직접 하중 P",
    ] {
        assert!(md.contains(p), "{p}:\n{md}");
    }
    for english in ["stroke_mm", "MA_N_mm", "P_direct_N", "vibration_or_impact", "mount_type", "1_block"] {
        assert!(!md.contains(english), "영문 내부 이름 {english} 이 문서에 남았다:\n{md}");
    }
    Ok(())
}

#[test]
fn compat_table_and_ai_notes_reach_markdown() -> TestResult {
    let md = export("md")?;
    for p in [
        "호환 IKO 형번 · 2개 (레일 치수 같음)",
        "| 형번 | 같은 치수 | 그 밖 치수 | 판정 | 같은 조건 계산 |",
        "XX 11 (XX 11 S)",
        "레일 폭 W1=W 11 mm",
        "조립 높이 같음 (THK M 9.5 / IKO H 9.5)",
        "블록 길이 짝 없음 (THK L 20 / IKO L1 22 · L4 —)",
        "계산 못 함: 가짜 까닭으로 옮기지 못함",
        r"해석\[AI 제안\]: 모멘트 이름 짝짓기를 가정했다.", // Markdown 이 대괄호를 이스케이프한다
    ] {
        assert!(md.contains(p), "{p}:\n{md}");
    }
    Ok(())
}

#[test]
fn compat_reaches_html_too() -> TestResult {
    let html = export("html")?;
    assert!(html.contains("호환 IKO 형번") && html.contains("[AI 제안]"), "{html}");
    Ok(())
}

#[test]
fn compat_job_and_print_snapshot_ask_for_compat_only_when_needed() -> TestResult {
    let d: PathBuf = tmp_dir::temp_dir("pad-app-docexport-compat", "job")?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let calls: Calls = Arc::default();
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::clone(&calls) })))?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    let done = docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "lm"}))?;
    let region = done["focus"].as_str().ok_or("focus")?.to_owned();
    // 재계산이 화면에 준 결과에는 호환 절이 없다(응답 120~300 KB 를 입력마다 싣지 않는다).
    let shown = &done["summary"]["results"][&region]["selector"]["report"];
    assert!(shown.get("compat").is_none() && shown.get("cand_list").is_none(), "재계산 결과에 호환 절·후보 목록이 있다: {shown}");
    // 절을 펼칠 때: 같은 입력에 compat 만 더한 한 번 일. 응답 input 은 영역 입력 그대로(compat 없음).
    let reply = docs.compat_job(&id, &region)?.run()?;
    assert_eq!(reply["compat"]["count"], 2);
    assert!(reply["input"].get("compat").is_none(), "화면이 지금 입력과 견주는 열쇠에 compat 가 섞였다: {}", reply["input"]);
    // 인쇄: 한 번 물어 보고서에 끼운다.
    let snap = docs.print_snapshot_with(&id, &extras_of(&docs, &id)?)?;
    let report = &snap["results"][&region]["selector"]["report"];
    assert_eq!(report["compat"]["count"], 2, "{report}");
    assert_eq!(report["cand_list"]["rows"].as_array().map(Vec::len), Some(3), "{report}");
    assert!(calls.lock().map_err(|e| e.to_string())?.iter().filter(|(t, i)| t == "lm" && i.contains("\"compat\":true")).count() >= 1, "엔진 캐시가 같은 요청을 한 번만 보낸다");
    // compat 선언이 없는 도구는 거절.
    assert!(docs.compat_job(&id, "없는영역").is_err());
    Ok(())
}

/// 영역 둘을 넣은 문서(입력이 같다). 엔진이 부를 때마다 `held` 에 '문서 잠금이 쥐여 있었는가' 를 센다 — 잠금 밖에서 불렸다면 0.
struct Rig {
    shared: Arc<Mutex<Docs>>,
    id: String,
    regions: Vec<String>,
    calls: Calls,
    held: Arc<AtomicUsize>,
}

/// 잠금 안에서 불렸는지 재는 가짜 엔진: 부를 때 문서 잠금을 잡아 보고 못 잡으면(= 누군가 쥐고 있다) 센다.
struct Probe {
    inner: Fake,
    docs: Arc<std::sync::OnceLock<Arc<Mutex<Docs>>>>,
    held: Arc<AtomicUsize>,
}

impl Probe {
    fn probe(&self) {
        if let Some(docs) = self.docs.get()
            && docs.try_lock().is_err()
        {
            self.held.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl SelectorEngine for Probe {
    fn version(&self) -> String {
        self.inner.version()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.inner.tool(tool_id)
    }
    fn has_compat(&self, tool_id: &str) -> bool {
        self.inner.has_compat(tool_id)
    }
    fn tool_list(&self) -> Vec<serde_json::Value> {
        self.inner.tool_list()
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        if input.contains("\"compat\":true") {
            self.probe();
        }
        self.inner.calc(tool_id, input)
    }
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.probe();
        self.inner.candidates(tool_id, input)
    }
}

fn rig(name: &str, regions: usize) -> Result<Rig, Box<dyn StdError>> {
    let d: PathBuf = tmp_dir::temp_dir("pad-app-docexport-compat", name)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let calls: Calls = Arc::default();
    let held = Arc::new(AtomicUsize::new(0));
    let slot = Arc::new(std::sync::OnceLock::new());
    docs.set_selector(Arc::new(CachedSelector::new(Probe { inner: Fake { calls: Arc::clone(&calls) }, docs: Arc::clone(&slot), held: Arc::clone(&held) })))?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    let mut ids = Vec::new();
    for _ in 0..regions {
        let done = docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "lm"}))?;
        ids.push(done["focus"].as_str().ok_or("focus")?.to_owned());
    }
    let shared = Arc::new(Mutex::new(docs));
    slot.set(Arc::clone(&shared)).map_err(|_| "slot")?;
    Ok(Rig { shared, id, regions: ids, calls, held })
}

fn asked(calls: &Calls) -> (usize, usize) {
    let calls = calls.lock().map(|c| c.clone()).unwrap_or_default();
    (calls.iter().filter(|(t, i)| t == "lm" && i.contains("\"compat\":true")).count(), calls.iter().filter(|(t, _)| t == "lm:candidates").count())
}

/// 2회차 2: 인쇄는 잠금 안에서 엔진을 부르지 않는다 — 일감 복사(잠금 안) → 엔진(잠금 밖) → 끼우기(잠금 안). 영역이 셋이어도 같은 입력은 한 번만 묻는다.
#[test]
fn print_asks_the_engine_outside_the_lock_once_for_all_regions() -> TestResult {
    let r = rig("print-outside", 3)?;
    let before = asked(&r.calls);
    let plan = r.shared.lock().map_err(|e| e.to_string())?.extras_plan(&r.id)?; // ① 잠금 안: 복사만
    assert_eq!(asked(&r.calls), before, "일감을 복사하는 동안 엔진을 불렀다");
    let extras = plan.map(ExtrasPlan::run).unwrap_or_default(); // ② 잠금 밖
    let after = asked(&r.calls);
    assert_eq!((after.0 - before.0, after.1 - before.1), (1, 1), "같은 입력의 영역 셋을 호환 1·후보 1 번으로 물었어야 한다");
    let snap = r.shared.lock().map_err(|e| e.to_string())?.print_snapshot_with(&r.id, &extras)?; // ③ 잠금 안: 끼우기만
    assert_eq!(asked(&r.calls), after, "끼우는 동안 엔진을 불렀다");
    assert_eq!(r.held.load(Ordering::SeqCst), 0, "엔진이 문서 잠금이 쥐여 있는 채로 불렸다");
    for region in &r.regions {
        let report = &snap["results"][region]["selector"]["report"];
        assert_eq!(report["compat"]["count"], 2, "{region}: {report}");
        assert_eq!(report["cand_list"]["rows"].as_array().map(Vec::len), Some(3), "{region}: {report}");
    }
    Ok(())
}

/// 잠금 안에서 곧바로 부르는 `print_snapshot`·`export_doc` 은 엔진을 부르지 않는다(그러면 화면 전체가 선다) — 호환 절 없이 나간다.
#[test]
fn plain_print_snapshot_and_export_doc_do_not_call_the_engine() -> TestResult {
    let r = rig("plain", 2)?;
    let before = r.calls.lock().map_err(|e| e.to_string())?.len();
    let snap = r.shared.lock().map_err(|e| e.to_string())?.print_snapshot(&r.id)?;
    assert!(snap["results"][&r.regions[0]]["selector"]["report"].get("compat").is_none());
    let path = tmp_dir::temp_dir("pad-app-docexport-compat", "plain-out")?.join("plain.md");
    let mut docs = r.shared.lock().map_err(|e| e.to_string())?;
    docs.approve_picked_any(Some(path.clone()), &["md"], true)?;
    docs.export_doc(&r.id, "md", path.to_string_lossy().as_ref())?;
    assert_eq!(r.calls.lock().map_err(|e| e.to_string())?.len(), before, "잠금 안 인쇄·내보내기가 엔진을 불렀다");
    assert!(!fs::read_to_string(&path)?.contains("호환 IKO"), "묻지 않았는데 호환 절이 실렸다");
    Ok(())
}

/// 계산하는 동안 문서가 바뀌어 영역 입력이 달라졌으면 옛 결과를 끼우지 않고 까닭을 남긴다.
#[test]
fn input_changed_while_asking_leaves_a_reason_instead_of_old_results() -> TestResult {
    let r = rig("changed", 1)?;
    let extras = {
        let docs = r.shared.lock().map_err(|e| e.to_string())?;
        docs.extras_plan(&r.id)?
    }
    .map(ExtrasPlan::run)
    .unwrap_or_default();
    let mut docs = r.shared.lock().map_err(|e| e.to_string())?;
    docs.apply(&r.id, &json!({"op": "set_selector", "region": r.regions[0], "inputs": [{"pin": "P_direct_N", "text": "123 N"}], "selection": null}))?;
    let snap = docs.print_snapshot_with(&r.id, &extras)?;
    let report = &snap["results"][&r.regions[0]]["selector"]["report"];
    assert!(report.get("compat").is_none() && report.get("cand_list").is_none(), "옛 입력의 결과가 끼었다: {report}");
    assert!(report["compat_error"].as_str().is_some_and(|e| e.contains("문서가 바뀌었습니다")), "{report}");
    assert!(report["cand_list_error"].as_str().is_some_and(|e| e.contains("문서가 바뀌었습니다")), "{report}");
    Ok(())
}

/// 대조 시험: 잠금을 쥔 채 `run` 을 부르면 위 시험의 측정(`held`)이 실제로 잡는다 — 측정이 늘 0 을 내는 빈 시험이 아님을 보인다(예전 길이 이랬다).
#[test]
fn control_the_probe_sees_engine_calls_made_while_the_lock_is_held() -> TestResult {
    let r = rig("control", 1)?;
    let docs = r.shared.lock().map_err(|e| e.to_string())?;
    let _ = docs.extras_plan(&r.id)?.map(ExtrasPlan::run); // 잠금 안에서 엔진을 부르는 잘못된 길
    assert!(r.held.load(Ordering::SeqCst) >= 2, "잠금 안 호출을 못 잡았다: {}", r.held.load(Ordering::SeqCst));
    Ok(())
}
