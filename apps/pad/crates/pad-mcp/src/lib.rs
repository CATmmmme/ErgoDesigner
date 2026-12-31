//! 설치된 THK LM 가이드 팩(`lm_calc`)을 화면 없이 부르고 답을 간추린다.
//! 값은 셈하지도 반올림하지도 않는다 — 팩 답의 칸을 옮기고 후보·탈락 목록만 줄인다. 팩 폴더는 읽기만 한다.
use pad_core::SelectorEngine;
use pad_sel::pack::{LoadedPack, PackStore};
use pad_sel::packset::PackSet;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::Path;

const TOOL: &str = "lm_calc";
/// 읽을 줄 아는 팩 답 판 번호.
const CONTRACT: i64 = 1;
const DEFAULT_LIMIT: u64 = 5;
const MAX_LIMIT: u64 = 20;
/// 팩에 넘기는 입력 JSON 글의 크기 상한 — 앱의 `MAX_PREVIEW_BYTES`(`pad-app/src/workbench.rs`)와 같다.
const MAX_INPUT_BYTES: usize = 256 * 1024;

type Object = Map<String, Value>;

pub struct LmTools {
    engine: Box<dyn SelectorEngine>,
}

impl LmTools {
    /// 팩 폴더를 열어 `lm_calc` 를 한 번 불러 본다. 폴더는 치우거나 고치지 않는다.
    pub fn open(packs_dir: &Path) -> Result<Self, String> {
        let set = PackSet::new(PackStore::new(packs_dir));
        let engine = set.engine();
        if engine.tool(TOOL).is_none() {
            let mut why = pad_core::missing_tool_text(&engine, TOOL, false);
            for pack in set.scan().iter().filter(|p| !p.is_ok()).map(LoadedPack::info) {
                why.push_str(&format!(" / 팩 {}: {}", pack.name, pack.state));
            }
            return Err(format!("{why} (도구 {TOOL}, 팩 폴더 {})", packs_dir.display()));
        }
        let tools = Self { engine: Box::new(engine) };
        tools.lm_options()?; // wasm 이 시작하지 못하는 깨진 팩은 여기서 드러난다
        Ok(tools)
    }

    /// 도구 이름과 인자로 부른다 — MCP 서버(`ergo-lm`)와 대조용 `lm_lines` 가 같이 쓴다.
    pub fn call_tool(&self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "lm_options" if args.is_null() || args.as_object().is_some_and(Map::is_empty) => self.lm_options(),
            "lm_options" => Err("lm_options 는 인자가 없습니다".into()),
            "lm_select" => self.lm_select(args),
            "lm_check" => self.lm_check(args),
            _ => Err(format!("모르는 도구입니다: {name}")),
        }
    }

    /// 고를 수 있는 계열·기계·재질 목록.
    pub fn lm_options(&self) -> Result<Value, String> {
        let reply = self.call(&json!({ "choices": true }))?;
        Ok(self.answer(&reply, &["series", "machines", "materials"]).into())
    }

    /// 조건에 맞는 후보. `args` = `{input, pick?, limit?, assumed?}`.
    pub fn lm_select(&self, args: &Value) -> Result<Value, String> {
        let (args, input) = arguments(args, &["input", "pick", "limit", "assumed"])?;
        if input.get("selected").is_some_and(|v| !v.is_null()) {
            return Err("lm_select 의 input 에는 selected 를 넣지 않습니다 — 형번 하나는 lm_check 를 쓰세요".into());
        }
        let pick = match args.get("pick") {
            None => "per_series",
            Some(v) => v.as_str().filter(|p| matches!(*p, "per_series" | "smallest")).ok_or("pick 은 \"per_series\" 나 \"smallest\" 여야 합니다")?,
        };
        let limit = match args.get("limit") {
            None => DEFAULT_LIMIT,
            Some(v) => v.as_u64().filter(|n| (1..=MAX_LIMIT).contains(n)).ok_or_else(|| format!("limit 은 1~{MAX_LIMIT} 의 정수여야 합니다"))?,
        };
        let reply = self.call(&Value::Object(input.clone()))?;
        let all = list(&reply, "candidates")?;
        // 오류나 빠진 조건이 있으면 후보를 내놓지 않는다 — 값을 먼저 물어야 한다.
        let ask = !list(&reply, "errors")?.is_empty() || !list(&reply, "missing")?.is_empty();
        let mut seen = BTreeSet::new();
        let shown: Vec<Value> =
            all.iter().filter(|c| !ask && (pick == "smallest" || seen.insert(c["series"].as_str()))).take(limit as usize).cloned().collect();
        let mut out =
            self.answer(&reply, &["errors", "missing", "warnings", "stages", "recommended", "static_safety", "fW", "other_series", "other_series_count"]);
        if ask {
            out.insert("recommended".into(), Value::Null);
        }
        out.insert("candidate_count".into(), all.len().into());
        out.insert("shown".into(), shown.len().into());
        out.insert("candidates".into(), shown.into());
        out.insert("picked_by".into(), pick.into());
        out.insert("rejected".into(), by_stage(list(&reply, "rejected")?));
        out.insert("assumed".into(), args.get("assumed").cloned().unwrap_or_default());
        Ok(out.into())
    }

    /// 형번 하나의 판정. `args` = `{input, model, series?, steps?, assumed?}`.
    pub fn lm_check(&self, args: &Value) -> Result<Value, String> {
        let (args, input) = arguments(args, &["input", "model", "series", "steps", "assumed"])?;
        let model = args.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()).ok_or("model(형번 글자)이 필요합니다")?;
        let series = match args.get("series") {
            None => None,
            Some(v) => Some(v.as_str().filter(|s| !s.is_empty()).ok_or("series 는 계열 이름 글자여야 합니다")?),
        };
        let steps = match args.get("steps") {
            None => false,
            Some(v) => v.as_bool().ok_or("steps 는 true 나 false 여야 합니다")?,
        };
        let mut input = input.clone();
        let selected = input.entry("selected").or_insert(Value::Null);
        if selected.is_null() {
            *selected = json!({});
        }
        let selected = selected.as_object_mut().ok_or("input.selected 는 항목 묶음이어야 합니다")?;
        for (key, value) in [("model", Some(model)), ("series", series)] {
            let Some(value) = value else { continue };
            let old = selected.get(key).filter(|v| !v.is_null() && v.as_str() != Some(""));
            if old.is_some_and(|old| old.as_str() != Some(value)) {
                return Err(format!("input.selected.{key} 와 {key} 인자가 다릅니다"));
            }
            selected.insert(key.into(), value.into());
        }
        let reply = self.call(&Value::Object(input))?;
        list(&reply, "errors")?; // 계산 답이 아닌 꼴(고르기 목록 등)을 판정으로 내놓지 않는다
        let mut out = self.answer(&reply, &["errors", "missing", "warnings", "focus", "preload", "accuracy", "rail", "order", "static_safety", "fW"]);
        out.insert("premises".into(), reply["report"]["premises"].clone());
        if steps {
            out.insert("steps".into(), reply["report"]["steps"].clone());
        }
        out.insert("assumed".into(), args.get("assumed").cloned().unwrap_or_default());
        Ok(out.into())
    }

    /// 앱의 미리 보기(`PreviewJob::run`)와 같은 길 — 엔진 `calc` 한 번.
    fn call(&self, input: &Value) -> Result<Value, String> {
        let input = input.to_string();
        if input.len() > MAX_INPUT_BYTES {
            return Err("계산 입력이 너무 큽니다".into());
        }
        let text = self.engine.calc(TOOL, &input)?;
        let reply: Value = serde_json::from_str(&text).map_err(|_| "선정기 엔진 응답이 JSON 이 아닙니다".to_owned())?;
        // 입력 오류 답도 ok:false 지만 `error` 칸은 팩 자체 실패에만 있다.
        if let Some(error) = reply.get("error") {
            return Err(match error["message"].as_str() {
                Some(message) => message.to_owned(),
                None => format!("팩 오류: {error}"),
            });
        }
        if reply["contract"].as_i64() != Some(CONTRACT) {
            return Err(format!("팩 답 판(contract {})을 읽을 수 없습니다 — {CONTRACT} 만 압니다", reply["contract"]));
        }
        Ok(reply)
    }

    /// `pack` 과 팩 답에서 그대로 옮긴 칸.
    fn answer(&self, reply: &Value, keys: &[&str]) -> Object {
        let mut out = Map::new();
        out.insert("pack".into(), json!({ "name": self.engine.pack_of(TOOL), "version": self.engine.tool_version(TOOL) }));
        for key in keys {
            out.insert((*key).into(), reply[*key].clone());
        }
        out
    }
}

/// 모르는 인자 이름을 거절하고 `input` 묶음을 꺼낸다.
fn arguments<'a>(args: &'a Value, known: &[&str]) -> Result<(&'a Object, &'a Object), String> {
    let args = args.as_object().ok_or("인자는 JSON 객체여야 합니다")?;
    if let Some(key) = args.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(format!("모르는 인자입니다: {key}"));
    }
    let input = args.get("input").and_then(Value::as_object).ok_or("input(팩 입력 객체)이 필요합니다")?;
    Ok((args, input))
}

fn list<'a>(reply: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    reply[key].as_array().ok_or_else(|| format!("팩 답에 목록 {key} 가 없습니다"))
}

/// 탈락 목록 → 단계마다 `{stage, count, example:{model, reason}}`. 단계 순서는 팩 목록에 처음 나온 순서.
fn by_stage(rejected: &[Value]) -> Value {
    let mut stages: Vec<(&Value, usize, &Value)> = Vec::new();
    for item in rejected {
        match stages.iter_mut().find(|(stage, ..)| **stage == item["stage"]) {
            Some((_, count, _)) => *count += 1,
            None => stages.push((&item["stage"], 1, item)),
        }
    }
    stages
        .into_iter()
        .map(|(stage, count, first)| json!({ "stage": stage, "count": count, "example": { "model": first["model"], "reason": first["reasons"][0] } }))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
