//! 가짜 엔진으로 보는 고르기·간추리기·오류 갈래(진짜 팩 값 대조가 아니다).
use super::*;
use pad_core::ToolInfo;
use std::sync::{Arc, Mutex};

struct Fake {
    reply: String,
    sent: Arc<Mutex<String>>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v1".into()
    }
    fn pack_of(&self, _: &str) -> Option<String> {
        Some("LMCALC".into())
    }
    fn tool(&self, _: &str) -> Option<ToolInfo> {
        None
    }
    fn calc(&self, _: &str, input: &str) -> Result<String, String> {
        *self.sent.lock().unwrap() = input.to_owned();
        Ok(self.reply.clone())
    }
}

fn fake(reply: &str) -> (LmTools, Arc<Mutex<String>>) {
    let sent = Arc::new(Mutex::new(String::new()));
    (LmTools { engine: Box::new(Fake { reply: reply.into(), sent: Arc::clone(&sent) }) }, sent)
}

/// 후보 A1·A2·B1, 탈락 load 2 · size 1.
fn reply(missing: Value) -> String {
    json!({
        "contract": 1, "ok": true, "errors": [], "missing": missing, "warnings": ["w"],
        "candidates": [{"series": "A", "model": "A1"}, {"series": "A", "model": "A2"}, {"series": "B", "model": "B1"}],
        "rejected": [
            {"series": "A", "model": "A0", "stage": "load", "reasons": ["r0", "r1"]},
            {"series": "A", "model": "A9", "stage": "size", "reasons": ["r2"]},
            {"series": "B", "model": "B9", "stage": "load", "reasons": ["r3"]},
        ],
        "recommended": {"series": "A", "model": "A1"},
        "focus": {"model": "A1"},
        "report": {"premises": ["p"], "steps": ["s"]},
    })
    .to_string()
}

fn models(out: &Value) -> Vec<&str> {
    out["candidates"].as_array().unwrap().iter().filter_map(|c| c["model"].as_str()).collect()
}

#[test]
fn select_picks_in_pack_order_and_summarises_rejections() {
    let (tools, _) = fake(&reply(json!([])));
    let out = tools.lm_select(&json!({"input": {}, "assumed": ["fW"]})).unwrap();
    assert_eq!((models(&out), out["picked_by"].as_str()), (vec!["A1", "B1"], Some("per_series")));
    assert_eq!((&out["candidate_count"], &out["shown"], &out["assumed"]), (&json!(3), &json!(2), &json!(["fW"])));
    assert_eq!(out["pack"], json!({"name": "LMCALC", "version": "v1"}));
    assert_eq!(out["recommended"]["model"], "A1");
    assert_eq!(
        out["rejected"],
        json!([{"stage": "load", "count": 2, "example": {"model": "A0", "reason": "r0"}}, {"stage": "size", "count": 1, "example": {"model": "A9", "reason": "r2"}}])
    );
    let out = tools.lm_select(&json!({"input": {}, "pick": "smallest", "limit": 2})).unwrap();
    assert_eq!(models(&out), ["A1", "A2"]);
}

#[test]
fn select_shows_nothing_while_a_condition_is_missing() {
    let (tools, _) = fake(&reply(json!([{"field": "x", "label": "y"}])));
    let out = tools.lm_select(&json!({"input": {}})).unwrap();
    assert_eq!((models(&out), &out["shown"], &out["candidate_count"], &out["recommended"]), (vec![], &json!(0), &json!(3), &Value::Null));
}

#[test]
fn bad_arguments_are_refused() {
    let (tools, _) = fake(&reply(json!([])));
    for args in [
        json!({"input": {}, "path": "x"}),
        json!({}),
        json!({"input": {"selected": {"model": "A1"}}}),
        json!({"input": {}, "pick": "best"}),
        json!({"input": {}, "limit": 0}),
        json!({"input": {}, "limit": 21}),
    ] {
        assert!(tools.lm_select(&args).is_err(), "{args}");
    }
    for args in [
        json!({"input": {}}),
        json!({"input": {}, "model": "A1", "limit": 3}),
        json!({"input": {"selected": {"model": "A2"}}, "model": "A1"}),
        json!({"input": {"selected": {"series": "B"}}, "model": "A1", "series": "A"}),
    ] {
        assert!(tools.lm_check(&args).is_err(), "{args}");
    }
}

#[test]
fn oversized_input_never_reaches_the_pack() {
    let (tools, sent) = fake(&reply(json!([])));
    let big = json!({"input": {"x": "a".repeat(MAX_INPUT_BYTES)}});
    assert!(tools.call_tool("lm_select", &big).is_err_and(|e| e.contains("너무 큽니다")));
    assert!(sent.lock().unwrap().is_empty());
    assert!(tools.call_tool("lm_remove", &Value::Null).is_err_and(|e| e.contains("모르는 도구")));
}

#[test]
fn check_fills_selected_and_copies_the_report() {
    let (tools, sent) = fake(&reply(json!([{"field": "x", "label": "y"}])));
    let out = tools.lm_check(&json!({"input": {"selected": {"preload": "C1"}}, "model": "A1", "series": "A"})).unwrap();
    let sent: Value = serde_json::from_str(&sent.lock().unwrap()).unwrap();
    assert_eq!(sent["selected"], json!({"preload": "C1", "model": "A1", "series": "A"}));
    assert_eq!((&out["focus"]["model"], &out["premises"], out.get("steps")), (&json!("A1"), &json!(["p"]), None));
    let out = tools.lm_check(&json!({"input": {}, "model": "A1", "steps": true})).unwrap();
    assert_eq!(out["steps"], json!(["s"]));
}

#[test]
fn pack_failure_and_unknown_contract_are_errors() {
    let (tools, _) = fake(r#"{"ok":false,"error":{"code":"internal","message":"터짐"},"tool":"lm_calc"}"#);
    assert_eq!(tools.lm_options(), Err("터짐".to_owned()));
    let (tools, _) = fake(r#"{"contract":2,"series":[]}"#);
    assert!(tools.lm_options().is_err_and(|e| e.contains("contract 2")));
}

#[test]
fn pack_numbers_keep_their_text() {
    let (tools, _) = fake(r#"{"contract":1,"series":[1e-07,0.30000000000000004,1.0]}"#);
    assert_eq!(tools.lm_options().unwrap()["series"].to_string(), "[1e-07,0.30000000000000004,1.0]");
}

#[test]
fn open_without_the_pack_says_why() {
    let why = LmTools::open(Path::new("no-such-packs-dir")).err().unwrap();
    assert!(why.contains("lm_calc"), "{why}");
}
