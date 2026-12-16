//! selector 영역 앱 시험(창 없음): 화면 응답 모양(View·결과)과 엔진 연결. 가짜 엔진으로 모양을, 실제 엔진으로 한 사례를 본다.
//! 실제 엔진 시험은 `PAD_ENGINE_DIR`(scripts/bundle_selector.py 산출 폴더)가 있을 때만 돈다(없으면 건너뜀).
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

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-sel", name)
}

// 볼나사 사례: 영역 id R, 입력 핀 순서는 일부러 사전순이 아니다. 단위가 붙은 식(0.6 m)은 도구 단위(mm)로 환산돼 나간다.
const FILE: &str = r#"{
  "id": "d1",
  "meta": {
    "title": "볼나사",
    "format_version": {
      "major": 1,
      "minor": 0
    },
    "units_system": "SI"
  },
  "sections": [
    {
      "id": "s1",
      "kind": "flow",
      "regions": [
        {
          "id": "R",
          "type": "selector",
          "calc_on": true,
          "tool_id": "ballscrew",
          "inputs": {
            "stroke_mm": "0.6 m",
            "mass_kg": "mass"
          }
        },
        {
          "id": "mass",
          "type": "math",
          "calc_on": true,
          "source": "mass := 100 kg"
        },
        {
          "id": "force",
          "type": "math",
          "calc_on": true,
          "source": "force := R.buckling + 50 N"
        }
      ],
      "children": []
    }
  ]
}
"#;

const REPLY: &str = r#"{"ok":true,"verdict":"ng","complete":true,"verdict_label":"부적합","verdict_color":"error",
  "headline":"사용할 수 없습니다","items":[{"key":"buckling","value":500.0,"unit":"N","status":"pass","value_state":"finite"}]}"#;

struct Fake {
    calls: Arc<Mutex<Vec<String>>>,
    reply: String,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "ballscrew").then(|| ToolInfo {
            pins: BTreeMap::from([("mass_kg".into(), "kg".into()), ("stroke_mm".into(), "mm".into())]),
            catalog_sha256: Some("ab12".into()),
            input_keys: None,
        })
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push(input.to_owned());
        Ok(self.reply.clone())
    }
}

fn open_with(fake: Option<Fake>, name: &str) -> Result<(Docs, Value), Box<dyn StdError>> {
    let path = dir(name)?.join("a.odpad");
    let (doc, _) = pad_file::from_str(FILE)?;
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    if let Some(f) = fake {
        docs.set_selector(Arc::new(CachedSelector::new(f)))?;
    }
    let summary = docs.open(&path)?;
    Ok((docs, summary))
}

#[test]
fn p5_view_and_result_shape_for_the_screen() -> TestResult {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (_, s) = open_with(Some(Fake { calls: calls.clone(), reply: REPLY.into() }), "shape")?;
    let r = &s["regions"][0];
    assert_eq!((r["id"].as_str(), r["kind"].as_str(), r["source"].as_str()), (Some("R"), Some("selector"), Some("")));
    assert_eq!(r["latex"], Value::Null);
    // 입력 핀은 문서에 적힌 순서의 {pin, text} 배열. 핀 저장값(pins)이 없으면 null.
    assert_eq!(
        r["selector"],
        json!({"tool_id": "ballscrew", "inputs": [{"pin": "stroke_mm", "text": "0.6 m"}, {"pin": "mass_kg", "text": "mass"}],
               "options": null, "selection": null, "pins": null, "used": [], "reason": ""})
    );
    let shown = &s["results"]["R"];
    assert_eq!(shown["text"], "사용할 수 없습니다");
    assert_eq!(shown["selector"]["validity"], "complete");
    assert_eq!(shown["selector"]["verdict"], "ng");
    assert_eq!(shown["selector"]["complete"], true);
    assert_eq!(shown["selector"]["verdict_color"], "error");
    assert_eq!(shown["selector"]["report"]["items"][0]["key"], "buckling");
    // 하류 식은 R.buckling(500 N) + 50 N = 550 N 을 평소 수식 결과 모양으로 받는다.
    assert!(s["results"]["force"]["text"].as_str().is_some_and(|t| t.starts_with("550")), "{}", s["results"]["force"]);
    // 엔진에는 도구 단위 숫자: 100 kg → 100, 0.6 m → 600 mm.
    let sent: Value = serde_json::from_str(calls.lock().map_err(|e| e.to_string())?.first().ok_or("호출 없음")?)?;
    assert_eq!(sent, json!({"mass_kg": 100, "stroke_mm": 600}));
    // 3D 도식 입력(화면 결과에만): 엔진에 보낸 도구 단위 입력 그대로.
    assert_eq!(shown["selector"]["inputs"], sent);
    Ok(())
}

#[test]
fn p5_scene_inputs_follow_the_engine_input_and_stay_off_error_and_unsupported_results() -> TestResult {
    // 빈 핀은 null 로 간다. 입력 식의 오류·엔진 없음(unsupported)·엔진 오류 응답에는 inputs 가 없다.
    let file = FILE.replace("\"mass_kg\": \"mass\"", "\"mass_kg\": \"\"");
    let path = dir("scene-inputs")?.join("a.odpad");
    let (doc, _) = pad_file::from_str(&file)?;
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::default(), reply: REPLY.into() })))?;
    let s = docs.open(&path)?;
    assert_eq!(s["results"]["R"]["selector"]["inputs"], json!({"mass_kg": null, "stroke_mm": 600}), "{}", s["results"]["R"]);
    let (_, none) = open_with(None, "scene-none")?;
    assert!(none["results"]["R"]["selector"].get("inputs").is_none(), "{}", none["results"]["R"]);
    let refused = REPLY.replace("{\"ok\":true,", "{\"ok\":false,\"error\":{\"code\":\"bad\",\"message\":\"m\"},");
    let (_, bad) = open_with(Some(Fake { calls: Arc::default(), reply: refused }), "scene-bad")?;
    assert!(bad["results"]["R"].get("selector").is_none() && bad["results"]["R"]["error"].is_string(), "{}", bad["results"]["R"]);
    Ok(())
}

#[test]
fn regression_scene_inputs_are_not_saved_into_the_protected_copy() -> TestResult {
    // 배포용 저장(frozen)은 화면 전용 입력을 담지 않는다: 원본 화면에는 있고, 사본(저장된 결과)을 열면 없다.
    let file = FILE.replace("\"sections\": [", "\"sections\": [{\"id\":\"p\",\"kind\":\"flow\",\"regions\":[],\"children\":[{\"id\":\"lock\",\"kind\":\"sequential\",\"area\":{\"protected\":true},\"regions\":[{\"id\":\"S\",\"type\":\"selector\",\"calc_on\":true,\"tool_id\":\"ballscrew\",\"inputs\":{\"stroke_mm\":\"0.6 m\"}}],\"children\":[]}]},");
    let root = fs::canonicalize(dir("scene-protected")?)?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    let (doc, _) = pad_file::from_str(&file)?;
    pad_file::write(&src, &doc)?;
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::default(), reply: REPLY.into() })))?;
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    assert!(docs.summary_of(&id)?["results"]["S"]["selector"]["inputs"].is_object());
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    docs.save_protected_from_web(&id, dest.to_str().ok_or("경로")?)?;
    let copy = fs::read_to_string(&dest)?;
    assert!(copy.contains("\"frozen\"") && !copy.contains("600") && !copy.contains("inputs_json"), "도구 단위 입력(600 mm)이 저장된 결과에 없다: {copy}");
    let mut other = Docs::default();
    let cid = other.open(&dest)?["id"].as_str().ok_or("id")?.to_owned();
    assert!(other.summary_of(&cid)?["results"]["S"]["selector"].get("inputs").is_none());
    Ok(())
}

#[test]
fn regression_scene_inputs_are_not_a_formula_field_and_stay_out_of_everything_downstream() -> TestResult {
    // 도식 입력은 평가 값이 아니다: `S.inputs_json` 은 다른 없는 필드와 같은 오류이고, 그 아래 영역·보호 사본·인쇄 초기 자료·저널·결과 옆 파일에 도구 단위 입력(600 mm)이 없다.
    let file = FILE.replace("\"sections\": [", "\"sections\": [{\"id\":\"p\",\"kind\":\"flow\",\"regions\":[],\"children\":[{\"id\":\"lock\",\"kind\":\"sequential\",\"area\":{\"protected\":true},\"regions\":[{\"id\":\"S\",\"type\":\"selector\",\"calc_on\":true,\"tool_id\":\"ballscrew\",\"inputs\":{\"stroke_mm\":\"0.6 m\"}},{\"id\":\"x\",\"type\":\"math\",\"calc_on\":true,\"source\":\"x := S.inputs_json\"},{\"id\":\"y\",\"type\":\"math\",\"calc_on\":true,\"source\":\"y := S.nope\"}],\"children\":[]}]},");
    let root = fs::canonicalize(dir("scene-downstream")?)?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    let (doc, _) = pad_file::from_str(&file)?;
    pad_file::write(&src, &doc)?;
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::default(), reply: REPLY.into() })))?;
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    let s = docs.summary_of(&id)?;
    assert_eq!(s["results"]["S"]["selector"]["inputs"], json!({"stroke_mm": 600}), "화면 응답에는 그대로");
    assert_eq!(s["results"]["x"]["code"], "missing_field", "{}", s["results"]["x"]);
    assert_eq!(s["results"]["x"]["code"], s["results"]["y"]["code"]);
    let print = docs.print_snapshot(&id)?;
    assert!(print["results"]["S"]["selector"].is_object() && print["results"]["S"]["selector"].get("inputs").is_none(), "{}", print["results"]["S"]);
    assert!(!print.to_string().contains("600"), "인쇄 초기 자료: {print}");
    docs.apply(&id, &json!({"op": "insert_region", "after": "force"}))?;
    let journal = fs::read_to_string(root.join("a.odpad.journal"))?;
    assert!(!journal.contains("600"), "저널: {journal}");
    docs.save(&id)?;
    assert!(fs::read_to_string(pad_app::results_path(&src)).map_or(true, |t| !t.contains("600")), "결과 옆 파일");
    // 보호 사본: 고치기 전에는 x 가 입력 JSON 글이라 frozen.result·values 에 굳었다. 이제 x 는 오류라 배포용 저장이 거절하고 사본을 만들지 않는다.
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    let refused = docs.save_protected_from_web(&id, dest.to_str().ok_or("경로")?).err().ok_or("오류 영역이 있는데 배포용 저장이 됐다")?;
    assert!(refused.contains("영역 x") && !refused.contains("600"), "{refused}");
    assert!(!dest.exists());
    Ok(())
}

#[test]
fn p5_edit_upstream_recalculates_and_same_input_is_cached() -> TestResult {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (mut docs, s) = open_with(Some(Fake { calls: calls.clone(), reply: REPLY.into() }), "edit")?;
    let id = s["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(calls.lock().map_err(|e| e.to_string())?.len(), 1);
    // 입력과 관계없는 식 편집 → 엔진 재호출 없음.
    docs.apply(&id, &json!({"op": "insert_region", "after": "force"}))?;
    assert_eq!(calls.lock().map_err(|e| e.to_string())?.len(), 1);
    // 입력 식이 읽는 정의를 바꾸면 새 입력으로 한 번 더. 되돌리면 같은 입력이라 캐시(재호출 없음).
    docs.apply(&id, &json!({"op": "set_source", "region": "mass", "source": "mass := 200 kg"}))?;
    assert_eq!(calls.lock().map_err(|e| e.to_string())?.len(), 2);
    docs.undo(&id)?;
    assert_eq!(calls.lock().map_err(|e| e.to_string())?.len(), 2, "같은 입력은 엔진을 다시 부르지 않는다");
    Ok(())
}

#[test]
fn p5_no_engine_bound_is_unsupported_not_a_crash() -> TestResult {
    let (_, s) = open_with(None, "none")?;
    let shown = &s["results"]["R"];
    assert_eq!(shown["selector"]["validity"], "unsupported");
    assert_eq!(shown["selector"]["verdict"], "unsupported");
    assert_eq!(shown["selector"]["report"], Value::Null);
    // 하류는 오류 값(조용한 0 금지): unsupported 값에는 항목 필드가 없으므로 R.buckling 은 missing_field.
    assert_eq!(s["results"]["force"]["code"], "missing_field");
    Ok(())
}

/// 공개판 엔진(제조사 자료 도구 없음): 노드 편집기만 있다.
struct PublicEngine;

impl SelectorEngine for PublicEngine {
    fn version(&self) -> String {
        "v-public".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "nodeflow").then(|| ToolInfo { pins: BTreeMap::new(), catalog_sha256: None, input_keys: None })
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Err("엔진에 없는 도구는 부르지 않는다".into())
    }
}

#[test]
fn p5_public_edition_document_with_a_missing_tool_opens_with_a_korean_notice() -> TestResult {
    // 공개판 설치본에는 제조사 자료 도구가 없다 — 그 도구를 쓰는 문서도 멈추지 않고 열리고, 영역이 이유를 한국어로 알린다.
    let path = dir("public")?.join("a.odpad");
    let (doc, _) = pad_file::from_str(FILE)?;
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(PublicEngine)))?;
    let s = docs.open(&path)?;
    assert_eq!(s["results"]["R"]["selector"]["validity"], "unsupported");
    let text = s["results"]["R"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("ballscrew") && text.contains("가 없습니다") && text.contains("팩을 가져오세요"), "{text}");
    assert_eq!(s["results"]["force"]["code"], "missing_field", "하류는 조용한 0 이 아니라 오류 값");
    Ok(())
}

#[test]
fn p5_not_complete_result_keeps_report_and_marks_validity() -> TestResult {
    let reply = REPLY.replace("\"complete\":true", "\"complete\":false");
    let (_, s) = open_with(Some(Fake { calls: Arc::default(), reply }), "partial")?;
    assert_eq!(s["results"]["R"]["selector"]["validity"], "partial");
    assert_eq!(s["results"]["R"]["selector"]["report"]["complete"], false);
    assert_eq!(s["results"]["force"]["code"], "incomplete_input");
    Ok(())
}

#[test]
fn p5_set_selector_recomputes_open_documents() -> TestResult {
    // 리뷰 중간 6: 엔진을 나중에 묶거나 바꾸면 이미 열린 문서의 셀렉터 결과와 하류가 옛 값으로 남지 않는다.
    let (mut docs, s) = open_with(None, "rebind")?;
    assert_eq!(s["results"]["R"]["selector"]["validity"], "unsupported");
    let path = PathBuf::from(s["path"].as_str().ok_or("path 없음")?);
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::default(), reply: REPLY.into() })))?;
    let s = docs.open(&path)?;
    assert_eq!(s["results"]["R"]["selector"]["validity"], "complete");
    assert!(s["results"]["force"]["text"].as_str().is_some_and(|t| t.starts_with("550")), "{}", s["results"]["force"]);
    // 엔진을 바꾸면 하류도 새 값으로.
    let other = REPLY.replace("500.0", "700.0");
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calls: Arc::default(), reply: other })))?;
    let s = docs.open(&path)?;
    assert!(s["results"]["force"]["text"].as_str().is_some_and(|t| t.starts_with("750")), "{}", s["results"]["force"]);
    Ok(())
}

/// 실제 엔진 한 영역을 열어 결과 요약을 돌려준다.
#[cfg(feature = "py-oracle")]
fn real_open(file: &str, name: &str) -> Result<Option<Value>, Box<dyn StdError>> {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 실제 엔진 통합 시험");
        return Ok(None);
    };
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &dir(&format!("{name}-log"))?);
    let path = dir(name)?.join("a.odpad");
    let (doc, _) = pad_file::from_str(file)?;
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(common::bound(&selector, &engine_dir))))?;
    let s = docs.open(&path)?;
    selector.shutdown();
    Ok(Some(s))
}

#[cfg(feature = "py-oracle")]
fn one_region_file(region: &str) -> String {
    FILE.replace(&FILE[FILE.find("        {\n          \"id\": \"R\"").unwrap_or(0)..FILE.find("      ],\n      \"children\"").unwrap_or(0)], region)
}

/// 리뷰 높음 1(실제 엔진): 로드엔드 10000 rpm 은 엔진에 10000 으로 가서 적합(옛 환산은 62831.853 → 부적합).
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_rod_end_rpm_is_sent_as_revolutions_per_minute() -> TestResult {
    let region = r#"        {
          "id": "R",
          "type": "selector",
          "calc_on": true,
          "tool_id": "rod_end",
          "inputs": {
            "P_N": "150 N",
            "n_rpm": "10000 rpm"
          }
        }
"#;
    let Some(s) = real_open(&one_region_file(region), "real-rod")? else { return Ok(()) };
    let shown = &s["results"]["R"]["selector"];
    assert_eq!((shown["validity"].as_str(), shown["verdict"].as_str()), (Some("complete"), Some("ok")), "{}", s["results"]["R"]);
    Ok(())
}

/// 2차 높음 1(실제 엔진): 분당 왕복수 `60/min` 도 `60 rpm` 도 60 으로 가서 수명 240 h·부적합이다(rpm 으로 풀어 9.549 가 되면 1507.964 h·적합).
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_linear_pack_cycles_per_min_is_sent_as_count_per_minute() -> TestResult {
    for (n, text) in [("a", "60/min"), ("b", "60 rpm")] {
        let region = format!(
            r#"        {{
          "id": "R",
          "type": "selector",
          "calc_on": true,
          "tool_id": "linear_pack",
          "inputs": {{
            "P_radial_N": "100 N",
            "stroke_mm": "50 mm",
            "speed_m_s": "0.2 m/s",
            "cycles_per_min": "{text}",
            "required_life_h": "1000 h"
          }}
        }}
"#
        );
        let Some(s) = real_open(&one_region_file(&region), &format!("real-pack-{n}"))? else { return Ok(()) };
        let shown = &s["results"]["R"]["selector"];
        assert_eq!((shown["validity"].as_str(), shown["verdict"].as_str()), (Some("complete"), Some("ng")), "{text}: {}", s["results"]["R"]);
        let life = shown["report"]["items"].as_array().ok_or("items 없음")?.iter().find(|i| i["key"] == "life_h_radial").ok_or("수명 항목 없음")?;
        assert_eq!(life["value"], 240.0, "{text}");
    }
    Ok(())
}

/// 2차 중간 2(실제 엔진): LM가이드는 `series` 키를 받지 않는다 — selection.series 는 떼고 model 만 보내 계산이 끝난다.
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_lmguide_selection_series_is_dropped_for_tools_without_it() -> TestResult {
    let region = r#"        {
          "id": "R",
          "type": "selector",
          "calc_on": true,
          "tool_id": "lmguide",
          "inputs": {
            "model": "\"SHS 15C\""
          },
          "selection": {
            "series": "SHS",
            "model": "SHS 15C"
          }
        }
"#;
    let Some(s) = real_open(&one_region_file(region), "real-lm")? else { return Ok(()) };
    assert_eq!(s["results"]["R"]["selector"]["validity"], "complete", "{}", s["results"]["R"]);
    Ok(())
}

/// 리뷰 높음 2(실제 엔진): selection.model 이 calc 입력에 실려 결과 모델이 그 모델이 된다.
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_ballscrew_selection_model_is_used() -> TestResult {
    let region = r#"        {
          "id": "R",
          "type": "selector",
          "calc_on": true,
          "tool_id": "ballscrew",
          "inputs": {
            "mass_kg": "100 kg",
            "speed_m_s": "0.5 m/s",
            "stroke_mm": "0.6 m",
            "support_span_mm": "0.7 m",
            "external_force_N": "0 N",
            "accel_time_s": "0.1 s"
          },
          "selection": {
            "model": "BNK 0401-3G0+77LC3Y"
          }
        }
"#;
    let Some(s) = real_open(&one_region_file(region), "real-model")? else { return Ok(()) };
    let shown = &s["results"]["R"]["selector"];
    assert_eq!(shown["validity"], "complete", "{}", s["results"]["R"]);
    assert_eq!(shown["report"]["model"], "BNK 0401-3G0+77LC3Y");
    Ok(())
}

/// 실제 묶음 엔진: 볼나사 한 사례를 영역 → 엔진(보조 프로세스) → `R.buckling` → 하류 식까지.
#[cfg(feature = "py-oracle")]
#[test]
fn real_engine_ballscrew_region_feeds_downstream() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 실제 엔진 통합 시험");
        return Ok(());
    };
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &dir("real-log")?);
    // 셀렉터 시험 사례와 같은 입력(질량 100 kg·속도 0.5 m/s·행정 600 mm·지지 간격 700 mm·외력 0·가속 시간 0.1 s).
    let file = FILE
        .replace(r#""mass_kg": "mass""#, r#""mass_kg": "mass", "speed_m_s": "0.5 m/s", "support_span_mm": "0.7 m", "external_force_N": "0 N", "accel_time_s": "0.1 s""#);
    let path = dir("real")?.join("a.odpad");
    let (doc, _) = pad_file::from_str(&file)?;
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(common::bound(&selector, &engine_dir))))?;
    let s = docs.open(&path)?;
    selector.shutdown();
    let shown = &s["results"]["R"]["selector"];
    assert_eq!(shown["validity"], "complete", "{}", s["results"]["R"]);
    // 엔진이 낸 buckling 500 N(셀렉터 응답)이 하류 식에 들어가 550 N.
    let buckling = shown["report"]["items"].as_array().ok_or("items 없음")?.iter().find(|i| i["key"] == "buckling").ok_or("buckling 없음")?;
    assert_eq!(buckling["unit"], "N");
    let text = s["results"]["force"]["text"].as_str().ok_or("force 결과 없음")?;
    assert!(text.starts_with("550"), "{text}");
    Ok(())
}
