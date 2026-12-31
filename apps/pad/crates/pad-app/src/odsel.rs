//! 옛 셀렉터 작업 파일 가져오기(W5-12 P2-L4, Q-O ① `[사용자 2026-11-10]` — 가져오기만, 패드에서 .odsel 저장은 하지 않는다).
//! 형식은 OdysseySelector `webapp/ui/work-store.js` 의 `.odsel.json`(schema `odyssey-selector.work/1`, 옛 `mdesign.work/1`)이다.
//! 파일은 읽기만 한다. 새 문서 하나를 만들어 그 도구의 셀렉터 영역(입력 핀 식 + `selection.model`)으로 바꿔 넣고 열기 대기열에 쌓는다.
//! 바꾸지 못한 칸·가져오지 않은 항목은 문서를 열 때 보이는 경고(`warnings`)에 적는다 — 조용히 버리지 않는다.
use pad_core::SelectorEngine;
use crate::{Docs, Resolved, doc_name_ok, lex_key};
use pad_parse::{Expr, Source, print};
use serde_json::{Value as Json, json};
use std::{fs, io::Read, path::Path};

/// 파일 크기 상한 `[사용자 2026-11-10]` — 작업 파일은 입력 몇십 칸이라 수 KB 이고, 이보다 크면 작업 파일이 아니라고 본다. 계산 값은 아니다.
pub const MAX_BYTES: usize = 1 << 20;

/// work-store.js `WORK_SCHEMA`·`LEGACY_WORK_SCHEMAS`.
const SCHEMAS: [&str; 2] = ["odyssey-selector.work/1", "mdesign.work/1"];
/// work-store.js `toFile` 이 쓰는 최상위 키 전부. 이 밖의 키는 보고서에 모르는 항목으로 적는다.
const KNOWN: [&str; 11] = ["schema", "tool", "name", "created", "updated", "model", "input", "input_full", "changed", "revisions", "result_summary"];

/// 가져온 결과: 만들 영역(도구·핀 식·selection)과 사용자에게 알릴 줄들.
#[derive(Debug, PartialEq)]
pub struct Imported {
    pub tool_id: String,
    pub inputs: Vec<(String, String)>,
    pub selection: Json,
    pub notes: Vec<String>,
}

/// 도구 명세의 단위 글 → 패드 식에 붙일 단위 글(None = 무차원). `pad-core/src/selector.rs` `tool_unit` 과 같은 별칭 표다
/// (거기서 같은 글을 단위로 읽으므로 어긋나면 `golden_` 시험이 값 차이로 잡는다). 분당 횟수 표기는 `rpm` 으로 쓴다 — `pin_json` 이 회수로 되돌린다.
fn pad_unit(label: &str) -> Option<String> {
    Some(match label.trim() {
        "" | "개" | "회" | "링크" | "T" => return None,
        "min⁻¹" | "r/min" | "RPM" | "rpm" | "회/min" => "rpm".into(),
        "mNm" => "mN*m".into(),
        "sec" => "s".into(),
        "시간" => "h".into(),
        t => t.replace("⁻¹", "^-1").replace('²', "^2").replace('³', "^3").replace('·', "*").replace('℃', "°C"),
    })
}

/// 옛 입력값 하나 → 핀 식 글. Ok(None) = 빈 값(null, 엔진 기본값에 맡긴다). 수는 `number` 칸이면 도구 단위를 붙인다(옛 값은 도구 단위 그대로였다).
fn pin_text(spec: &Json, v: &Json) -> Result<Option<String>, &'static str> {
    match v {
        Json::Null => Ok(None),
        Json::Bool(b) => Ok(Some(b.to_string())),
        Json::Number(n) => {
            let unit = if spec["kind"] == "number" { spec["unit"].as_str().and_then(pad_unit) } else { None };
            Ok(Some(unit.map_or_else(|| n.to_string(), |u| format!("{n} {u}"))))
        }
        Json::String(s) => Ok(Some(print(&Source::Fragment(Expr::Str(s.clone()))))),
        _ => Err("수·글·참거짓이 아님"),
    }
}

fn shape(o: &serde_json::Map<String, Json>, key: &str, ok: impl Fn(&Json) -> bool, what: &str) -> Result<(), String> {
    match o.get(key) {
        None | Some(Json::Null) => Ok(()),
        Some(v) if ok(v) => Ok(()),
        Some(_) => Err(format!("{key} 가 {what}이(가) 아닙니다.")),
    }
}

/// 파일 글자 → 가져온 결과. `tools` 는 `selector_tools` 응답(도구 id·입력 명세), `engine` 은 없는 도구의 까닭을 묻는 데 쓴다. 문서는 건드리지 않는다.
pub fn parse(text: &str, tools: &[Json], engine: Option<&dyn SelectorEngine>) -> Result<Imported, String> {
    if text.len() > MAX_BYTES {
        return Err(format!("작업 파일이 너무 큽니다({} MB 넘음)", MAX_BYTES >> 20));
    }
    let root: Json = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("JSON 형식이 아닙니다: {e}"))?;
    let o = root.as_object().ok_or("작업 파일의 모양이 아닙니다(맨 위가 표가 아님)")?;
    if !o.get("schema").and_then(Json::as_str).is_some_and(|s| SCHEMAS.contains(&s)) {
        return Err(format!("모르는 파일 종류입니다(schema {})", o.get("schema").map_or_else(|| "없음".to_owned(), Json::to_string)));
    }
    let tool_id = o.get("tool").and_then(Json::as_str).filter(|s| !s.is_empty()).ok_or("선정기(tool)가 없습니다")?;
    let tool = tools.iter().find(|t| t["id"] == tool_id).ok_or_else(|| {
        engine.map_or_else(|| format!("계산 항목 '{tool_id}' 가 없습니다 — 그 계산 항목의 팩을 가져오세요"), |e| pad_core::missing_tool_text(e, tool_id, false))
    })?;
    let name = o.get("name").and_then(Json::as_str).ok_or("이름(name)이 글자가 아닙니다")?.trim();
    let model = match o.get("model") {
        None | Some(Json::Null) => None,
        Some(Json::String(m)) => Some(m.as_str()),
        Some(_) => return Err("형번(model)이 글자가 아닙니다".into()),
    };
    let input = o.get("input").and_then(Json::as_object).ok_or("입력(input)이 표가 아닙니다")?;
    shape(o, "input_full", Json::is_object, "표")?;
    shape(o, "changed", |v| v.as_array().is_some_and(|a| a.iter().all(Json::is_string)), "글자 목록")?;
    shape(o, "revisions", |v| v.as_object().is_some_and(|m| m.values().all(Json::is_string)), "글자 표")?;
    shape(o, "result_summary", Json::is_object, "표")?;

    let mut notes = vec![format!("옛 선정기 작업 '{}' 을(를) 가져왔습니다.", if name.is_empty() { "이름 없는 작업" } else { name })];
    let full = o.get("input_full").and_then(Json::as_object);
    let src = full.unwrap_or(input);
    if full.is_none() {
        notes.push("옛 작업이 바뀐 칸만 담고 있어, 나머지 칸은 지금 엔진 기본값으로 계산합니다.".into());
    }
    let specs: &[Json] = tool["inputs"].as_array().map_or(&[], Vec::as_slice);
    let (mut inputs, mut blank, mut bad) = (Vec::new(), Vec::new(), Vec::new());
    for spec in specs {
        let Some(key) = spec["key"].as_str() else { continue };
        let Some(v) = src.get(key) else { continue };
        match pin_text(spec, v) {
            Ok(Some(t)) => inputs.push((key.to_owned(), t)),
            Ok(None) => blank.push(key.to_owned()),
            Err(why) => bad.push(format!("{key}({why})")),
        }
    }
    let mut unknown: Vec<String> = src.keys().filter(|k| !specs.iter().any(|s| s["key"] == k.as_str())).cloned().collect();
    unknown.sort_unstable();
    for (list, what) in [(unknown, "이 도구의 입력 칸이 아니어서 가져오지 못한 칸"), (blank, "빈 값(null)이라 엔진 기본값으로 둔 칸"), (bad, "값을 식으로 바꾸지 못한 칸")] {
        if !list.is_empty() {
            notes.push(format!("{what}: {}", list.join(", ")));
        }
    }
    let selection = model.map_or(Json::Null, |m| json!({ "model": m }));
    if let Some(m) = model {
        notes.push(format!("형번 {m} 을(를) 선택(selection)에 넣었습니다."));
    }
    if ["revisions", "result_summary"].iter().any(|k| o.get(*k).and_then(Json::as_object).is_some_and(|m| !m.is_empty())) {
        notes.push("옛 판(revisions)·결과 요약은 가져오지 않고, 지금 엔진으로 새로 계산했습니다.".into());
    }
    let mut extra: Vec<&str> = o.keys().map(String::as_str).filter(|k| !KNOWN.contains(k)).collect();
    extra.sort_unstable();
    if !extra.is_empty() {
        notes.push(format!("모르는 항목은 가져오지 않았습니다: {}", extra.join(", ")));
    }
    Ok(Imported { tool_id: tool_id.to_owned(), inputs, selection, notes })
}

/// 상한까지만 읽는다(거대 파일이 메모리를 채우지 않게). 파일은 열어 읽기만 한다.
fn read_capped(path: &Path) -> Result<String, String> {
    let fail = |e: std::io::Error| format!("{}: 읽지 못했습니다: {e}", path.display());
    let mut bytes = Vec::new();
    fs::File::open(path).map_err(fail)?.take(u64::try_from(MAX_BYTES + 1).unwrap_or(u64::MAX)).read_to_end(&mut bytes).map_err(fail)?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("작업 파일이 너무 큽니다({} MB 넘음)", MAX_BYTES >> 20));
    }
    String::from_utf8(bytes).map_err(|_| "UTF-8 글이 아니라 작업 파일로 읽을 수 없습니다".to_owned())
}

impl Docs {
    /// 대화상자(`dialog_pick`, 확장자 json)가 고른 `.json` 한 개를 가져와 셀렉터 영역이 든 새 문서로 열기 대기열에 쌓는다.
    /// 응답 `{id, notes}`. 웹은 이어서 `doc-pending` 을 알려 대기열을 비운다. 실패하면 문서를 만들지 않는다(만든 뒤 실패하면 닫는다).
    pub fn odsel_import(&mut self, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        if !doc_name_ok(Path::new(&path.text), "json") {
            return Err(format!("{}: 절대 경로의 .json 파일이 아닙니다", path.text));
        }
        // 열기 대화상자가 고른 경로만, 한 번만(고른 파일 밖을 웹이 읽게 하지 않는다).
        if !self.open_ok.remove(&lex_key(&path.real)) {
            return Err(format!("{}: 열기 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        let tools = self.selector_tools();
        let imported = parse(&read_capped(&path.real)?, tools.as_array().map_or(&[], Vec::as_slice), self.selector.as_deref())?;
        let id = self.new_doc()?["id"].as_str().ok_or("새 계산서 id 가 없습니다")?.to_owned();
        if let Err(e) = self.fill(&id, &imported) {
            let _ = self.close(&id);
            return Err(e);
        }
        let summary = self.summary(&id, imported.notes.clone())?;
        self.pending.push(json!({ "opened": summary }));
        Ok(json!({ "id": id, "notes": imported.notes }))
    }

    fn fill(&mut self, id: &str, imported: &Imported) -> Result<(), String> {
        let region = self.apply(id, &json!({ "op": "insert_region", "kind": "selector", "tool_id": imported.tool_id }))?["focus"]
            .as_str()
            .ok_or("넣은 영역 id 가 없습니다")?
            .to_owned();
        if imported.inputs.is_empty() && imported.selection.is_null() {
            return Ok(());
        }
        let inputs: Vec<Json> = imported.inputs.iter().map(|(pin, text)| json!({ "pin": pin, "text": text })).collect();
        self.apply(id, &json!({ "op": "set_selector", "region": region, "inputs": inputs, "selection": imported.selection }))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<Json> {
        vec![json!({"id": "t1", "inputs": [
            {"key": "mass", "kind": "number", "unit": "kg", "value": 1},
            {"key": "speed", "kind": "number", "unit": "min⁻¹", "value": 1},
            {"key": "torque", "kind": "number", "unit": "N·m", "value": 1},
            {"key": "count", "kind": "segmented", "unit": "", "value": 1},
            {"key": "mode", "kind": "segmented", "value": "min"},
        ]})]
    }

    fn file(extra: Json) -> String {
        let mut base = json!({"schema": "odyssey-selector.work/1", "tool": "t1", "name": "예", "model": null, "input": {}});
        if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
            b.extend(e.clone());
        }
        base.to_string()
    }

    #[test]
    fn unit_aliases_follow_the_engine_table() {
        assert_eq!(pad_unit("N·m").as_deref(), Some("N*m"));
        assert_eq!(pad_unit("min⁻¹").as_deref(), Some("rpm"));
        assert_eq!(pad_unit("mm²").as_deref(), Some("mm^2"));
        assert_eq!(pad_unit("개"), None);
    }

    #[test]
    fn golden_values_become_pin_expressions_in_tool_order() -> Result<(), String> {
        let got = parse(&file(json!({"input_full": {"mode": "min", "torque": 2.5, "mass": 100, "count": 2, "speed": 1500}, "model": "M-1"})), &tools(), None)?;
        let texts: Vec<_> = got.inputs.iter().map(|(p, t)| format!("{p}={t}")).collect();
        assert_eq!(texts, ["mass=100 kg", "speed=1500 rpm", "torque=2.5 N*m", "count=2", "mode=\"min\""]);
        assert_eq!(got.selection, json!({"model": "M-1"}));
        Ok(())
    }

    #[test]
    fn edge_bad_files_are_errors_not_silent() {
        let empty = pad_sel::bound::PackCatalog::from_packs(&[]);
        let bad = |t: &str| parse(t, &tools(), Some(&empty)).err().unwrap_or_default();
        assert!(bad("{oops").contains("JSON"));
        assert!(bad("").contains("JSON"));
        assert!(bad("[1]").contains("모양"));
        assert!(bad(&file(json!({"schema": "odyssey-selector.work/9"}))).contains("모르는 파일 종류"));
        assert!(bad(&json!({"format": "mdesign.selection"}).to_string()).contains("모르는 파일 종류"));
        assert!(bad(&file(json!({"tool": "other"}))).contains("그 계산 항목의 팩을 가져오세요"));
        assert_eq!(bad(&file(json!({"tool": "ballscrew"}))), "계산 항목 'ballscrew' 는 걷은 옛 도구라 새로 계산할 수 없습니다", "걷은 옛 도구는 팩을 권하지 않는다");
        assert!(bad(&file(json!({"input": [1]}))).contains("input"));
        assert!(bad(&file(json!({"revisions": {"a": 1}}))).contains("revisions"));
        assert!(bad(&file(json!({"model": 3}))).contains("model"));
        assert!(bad(&"x".repeat(MAX_BYTES + 1)).contains("너무 큽니다"));
        assert!(bad(&format!("{}1{}", "[".repeat(5000), "]".repeat(5000))).contains("JSON"), "깊은 중첩도 오류");
    }

    #[test]
    fn edge_unconvertible_unknown_and_empty_values_are_reported() -> Result<(), String> {
        let text = file(json!({"input": {"mass": null, "count": [1], "mode": "a\"b\\", "posture": "x"}, "extra_key": 1, "result_summary": {"v": 1}}));
        let got = parse(&text, &tools(), None)?;
        assert_eq!(got.inputs, [("mode".to_owned(), "\"a\\\"b\\\\\"".to_owned())], "따옴표·역슬래시는 패드 글자 규칙대로 escape");
        let all = got.notes.join("\n");
        for needle in ["posture", "mass", "count(수·글·참거짓이 아님)", "extra_key", "바뀐 칸만", "결과 요약"] {
            assert!(all.contains(needle), "{needle} 가 보고에 없음: {all}");
        }
        Ok(())
    }

    #[test]
    fn regression_legacy_schema_bom_and_missing_optional_keys() -> Result<(), String> {
        let text = format!("\u{feff}{}", file(json!({"schema": "mdesign.work/1"})));
        let got = parse(&text, &tools(), None)?;
        assert!(got.inputs.is_empty() && got.selection.is_null());
        Ok(())
    }
}
