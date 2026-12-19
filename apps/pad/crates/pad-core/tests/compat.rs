//! 셀렉터 영역의 재계산 요청 모양: 엔진에는 영역 입력만 한 번 보낸다(호환 찾기 기능은 걷었다 — 요청에 `compat` 키가 다시 생기지 않는다).
//! 엔진은 가짜다 — 정답은 요청 모양(입력 키)이다.
use pad_core::{Document, Environment, Evaluation, Region, RegionBody, Section, SectionKind, SelectorEngine, SelectorSpec, ToolInfo, Value, evaluate_document};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

const OK: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"충족","verdict_color":"ok","headline":"가능","items":[]}"#;

/// 가짜 엔진: 도구 둘(`lm`·`plain`). 받은 입력을 모두 적는다.
struct Fake {
    calls: Mutex<Vec<(String, String)>>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v1".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        let pins = BTreeMap::from([("P_direct_N".to_owned(), "N".to_owned())]);
        matches!(tool_id, "lm" | "plain").then(|| ToolInfo { pins, catalog_sha256: Some("ab".into()), input_keys: None })
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.calls.lock().map_err(|e| e.to_string())?.push((tool_id.into(), input.into()));
        Ok(OK.into())
    }
}

struct Env(Arc<Fake>);

impl Environment for Env {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }
    fn selector(&self) -> Option<&dyn SelectorEngine> {
        Some(&*self.0)
    }
    fn lookup(&self, _: &pad_parse::Name) -> Option<Value> {
        None
    }
}

fn run(tool: &str, f: &Arc<Fake>) -> BTreeMap<String, Evaluation> {
    let region = Region {
        id: "R".into(),
        calc_on: true,
        body: RegionBody::Selector(SelectorSpec { tool_id: tool.into(), inputs: vec![("P_direct_N".into(), "5000 N".into())], ..SelectorSpec::default() }),
        ..Default::default()
    };
    let doc = Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions: vec![region], ..Section::default() }], ..Document::default() };
    evaluate_document(&doc, &Env(f.clone()), &UnitTable::builtin()).regions
}

fn sent(f: &Fake) -> Json {
    let calls = f.calls.lock().unwrap_or_else(|e| e.into_inner());
    serde_json::from_str(&calls[0].1).unwrap_or(Json::Null)
}

#[test]
fn regression_recalculation_sends_only_the_region_inputs() {
    let f = Arc::new(Fake { calls: Mutex::new(Vec::new()) });
    let r = run("lm", &f);
    assert_eq!(sent(&f), json!({"P_direct_N": 5000}), "재계산 요청에는 영역 입력뿐");
    assert_eq!(r["R"].scene_inputs.as_deref().and_then(|t| serde_json::from_str::<Json>(t).ok()), Some(json!({"P_direct_N": 5000})));
    assert_eq!(f.calls.lock().map(|c| c.len()).unwrap_or(0), 1, "엔진은 한 번만 부른다");
}

#[test]
fn regression_plain_tool_sends_the_same_request() {
    let f = Arc::new(Fake { calls: Mutex::new(Vec::new()) });
    run("plain", &f);
    assert_eq!(sent(&f), json!({"P_direct_N": 5000}));
}
