//! 선정기 영역의 호환 형번 절(`compat`)·일부 조건 후보 목록(`cand_list`)을 엔진에 따로 물어 보고서에 끼우는 길(R0741 결함 찾기 7·8, 2회차 2·3).
//! 재계산은 이 둘을 만들지 않는다(응답 120~300 KB). 화면은 펼칠 때만 부르고, **인쇄·내보내기**는 전부 싣는다 — 앱(`pad_app`)과 명령줄(`pad_cli`)이 같은 글을 만들도록 여기 한 벌만 둔다.
//! 엔진을 부르는 일은 길다(wasmi 50~90 ms·영역마다 둘) — 앱은 문서 잠금 밖에서 [`collect`] 를 돌린다. 이 모듈은 잠금·문서를 모른다.
use crate::SelectorEngine;
use serde_json::{Value as Json, json};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// 영역 하나가 엔진에 보낸 입력(도구 id, 입력 JSON 글) — 같은 쌍은 한 번만 묻는다.
pub type Ask = (String, String);

/// 후보 목록 입력: 빈 칸(null)을 빼고 `partial: true` 를 더한다. 엔진이 '든 키' 를 넣은 조건으로 읽기 때문에 null 을 남기면 안 넣은 칸이 넣은 칸으로 읽힌다.
pub fn partial_input(input: &str) -> Result<Arc<str>, String> {
    let mut map: serde_json::Map<String, Json> = serde_json::from_str(input).map_err(|_| "후보 입력이 JSON 객체가 아닙니다".to_owned())?;
    map.retain(|_, v| !v.is_null());
    map.insert("partial".into(), Json::Bool(true));
    Ok(Json::Object(map).to_string().into())
}

/// 후보 목록 응답: `{input, partial: {given, missing, sort}, rows: [{model, verdict, verdict_label, verdict_color, margin, missing, ratio_text, pending, error}]}`.
/// 줄은 엔진이 정렬한 순서 그대로이고(여유 작은 순 — 정렬·여유 계산은 엔진 몫) 화면이 그리는 칸만 고른다.
pub fn partial_reply(input: &str, reply: &Json, rows: &[Json]) -> Json {
    const KEYS: [&str; 9] = ["model", "verdict", "verdict_label", "verdict_color", "margin", "missing", "ratio_text", "pending", "error"];
    let rows: Vec<Json> = rows.iter().map(|r| Json::Object(KEYS.iter().map(|k| ((*k).to_owned(), r[*k].clone())).collect())).collect();
    json!({ "input": serde_json::from_str::<Json>(input).unwrap_or(Json::Null), "partial": reply["partial"], "rows": rows })
}

/// 호환 절 입력: 영역이 엔진에 보낸 입력 그대로에 `compat: true` 만 더한다(재계산 길에는 얹지 않는다 — 결함 찾기 7).
pub fn compat_input(input: &str) -> Result<Arc<str>, String> {
    let mut map: serde_json::Map<String, Json> = serde_json::from_str(input).map_err(|_| "호환 입력이 JSON 객체가 아닙니다".to_owned())?;
    map.insert("compat".into(), Json::Bool(true));
    Ok(Json::Object(map).to_string().into())
}

/// 호환 절 응답: 엔진 `calc` 응답의 `compat` 절만 `{input, compat}` 로 낸다. 엔진이 거절했거나 절이 없으면 사람이 읽을 오류.
pub fn compat_reply(input: &str, text: &str) -> Result<Json, String> {
    let reply: Json = serde_json::from_str(text).map_err(|_| "선정기 엔진 응답이 JSON 이 아닙니다".to_owned())?;
    if reply["ok"] != true {
        return Err(reply["error"]["message"].as_str().unwrap_or("호환 계산이 실패했습니다").to_owned());
    }
    if !reply["compat"].is_object() {
        return Err("이 엔진은 호환 형번 절을 만들지 않았습니다".into());
    }
    Ok(json!({ "input": serde_json::from_str::<Json>(input).unwrap_or(Json::Null), "compat": reply["compat"] }))
}

/// 후보 목록 응답을 엔진 글에서 읽는다 — 판정이 하나라도 난 줄이 있을 때만 `Some`(전부 '판정 못 함' 이면 문서에 쓸 내용이 없다).
fn cand_list(input: &str, text: &str) -> Result<Option<Json>, String> {
    let reply: Json = serde_json::from_str(text).map_err(|_| "선정기 엔진 응답이 JSON 이 아닙니다".to_owned())?;
    if reply["ok"] != true {
        return Err(reply["error"]["message"].as_str().unwrap_or("후보 계산이 실패했습니다").to_owned());
    }
    let rows = reply["candidates"].as_array().ok_or("선정기 엔진 응답에 후보 목록이 없습니다")?;
    let list = partial_reply(input, &reply, rows);
    Ok(list["rows"].as_array().is_some_and(|r| r.iter().any(|r| r["verdict"] != "unjudged")).then(|| json!({ "partial": list["partial"], "rows": list["rows"] })))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Compat,
    Partial,
}

/// 묻는 일 하나(쌍 × 종류)의 결과 조각: `compat` · `compat_error` · `cand_list` · `cand_list_error` 중 해당하는 키 하나(후보 목록이 전부 '판정 못 함' 이면 빈 객체).
fn ask_one(engine: &dyn SelectorEngine, kind: Kind, (tool, input): &Ask) -> Json {
    match kind {
        Kind::Compat => match compat_input(input).and_then(|wire| engine.calc(tool, &wire)).and_then(|text| compat_reply(input, &text)) {
            Ok(reply) => json!({ "compat": reply["compat"] }),
            Err(why) => json!({ "compat_error": why }),
        },
        Kind::Partial => match partial_input(input).and_then(|wire| engine.candidates(tool, &wire)).and_then(|text| cand_list(input, &text)) {
            Ok(Some(list)) => json!({ "cand_list": list }),
            Ok(None) => json!({}),
            Err(why) => json!({ "cand_list_error": why }),
        },
    }
}

/// 이 도구는 호환 절·후보 목록을 지원하는가 — `(compat, partial)`. 엔진 도구 목록의 `partial` 선언과 `has_compat`.
pub fn wants(engine: &dyn SelectorEngine, tool: &str) -> (bool, bool) {
    (engine.has_compat(tool), engine.tool_list().iter().any(|t| t["id"] == tool && t["partial"] == true))
}

/// 같은 쌍은 한 번만 묻고 영역들을 한꺼번에(동시 `PARALLEL` 개까지) 돌린다 — 영역이 여럿이어도 엔진 호출이 겹쳐 돈다(엔진이 안에서 줄 세우면 그만큼 순서대로).
/// 반환은 쌍 → 조각(위 [`ask_one`] 두 개를 합친 객체). 도구가 지원하지 않는 종류는 묻지 않는다.
pub fn collect(engine: &dyn SelectorEngine, asks: &[Ask]) -> HashMap<Ask, Json> {
    const PARALLEL: usize = 4;
    let mut unique: Vec<&Ask> = Vec::new();
    for a in asks {
        if !unique.contains(&a) {
            unique.push(a);
        }
    }
    let list = engine.tool_list();
    let mut units: Vec<(usize, Kind)> = Vec::new();
    for (i, (tool, _)) in unique.iter().enumerate() {
        if engine.has_compat(tool) {
            units.push((i, Kind::Compat));
        }
        if list.iter().any(|t| t["id"] == tool.as_str() && t["partial"] == true) {
            units.push((i, Kind::Partial));
        }
    }
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Json)>> = Mutex::new(Vec::new());
    let work = || {
        while let Some(&(i, kind)) = units.get(next.fetch_add(1, Ordering::SeqCst)) {
            let piece = ask_one(engine, kind, unique[i]);
            if let Ok(mut done) = done.lock() {
                done.push((i, piece));
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..units.len().min(PARALLEL) {
            scope.spawn(work);
        }
        work();
    });
    let mut out: HashMap<Ask, Json> = unique.iter().map(|a| ((*a).clone(), json!({}))).collect();
    for (i, piece) in done.into_inner().unwrap_or_default() {
        if let (Some(into), Some(from)) = (out.get_mut(unique[i]).and_then(Json::as_object_mut), piece.as_object()) {
            into.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
    }
    out
}

/// 조각의 키를 보고서(`report`)에 끼운다. 보고서가 객체가 아니면(엔진이 보고서를 안 낸 영역) 끼울 곳이 없어 그대로 둔다.
pub fn merge(report: &mut Json, piece: &Json) {
    if let (Some(into), Some(from)) = (report.as_object_mut(), piece.as_object()) {
        into.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
}
