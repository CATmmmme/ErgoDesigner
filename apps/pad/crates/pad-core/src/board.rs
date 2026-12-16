//! 프로젝트 보드 배치 층(`Document.board`, 파일 판 1.10) 편집 — `EditOp::SetBoard` 의 몸.
//! 설계: apps/pad/docs/보드-설계.md 2.2·2.6. 보드는 JSON 원문 한 덩이로 문서에 실리고, 이 모듈은 그 원문에 조각(patch)을 입혀 새 원문과 **정확한 역 조각**을 낸다.
//!
//! 조각 꼴(JSON 객체, 키는 넷뿐):
//! - `nodes`·`edges`: `{<id>: {…}|null}` — 객체는 같은 id 의 카드·선을 통째 바꾸거나(없으면 뒤에 더함) null 은 지운다.
//! - `imported`: 가져오기 기록 배열 통째 교체.
//! - `whole`: 보드 전체 교체(null = 보드 없음). 다른 키와 함께 쓸 수 없다.
//!
//! 원문은 늘 `serde_json::Value::to_string()` 꼴(정규형)이어야 한다 — 디코더·가져오기·이 모듈이 그렇게 쓴다. 역 조각은 적용해 보아 옛 원문과 바이트까지 같을 때만 쓰고, 아니면 `whole` 로 되돌린다.
use serde_json::{Map, Value};

/// 보드 원문 상한(바이트) `[AI 제안]` — 카드 수백 장(장당 약 0.3~1 KB)에 넉넉하고 문서·저널 한 줄이 끝없이 커지지 않는 값.
pub const MAX_BOARD_BYTES: usize = 1024 * 1024;
/// 보드 조각(저널 한 줄에 실리는 글) 상한(바이트) `[AI 제안]` — `whole` 이 한 줄에 들어가야 해서 보드 상한과 같다.
pub const MAX_PATCH_BYTES: usize = MAX_BOARD_BYTES;

/// 새 보드 파일(`new x.odboard`)의 보드 원문 — 카드도 선도 없는 보드.
pub const EMPTY_BOARD: &str = r#"{"v":1,"nodes":[],"edges":[]}"#;
/// 보드 JSON 중첩 깊이 상한 `[AI 제안]` — 파일을 읽는 JSON 해석기의 깊이 한계(128, 문서 몸 아래에 보드가 들어 한두 겹 더 든다)보다 한참 아래라, 편집한 보드를 쓴 파일이 다시 안 읽히는 일이 없다.
pub const MAX_BOARD_DEPTH: usize = 64;

fn depth(v: &Value) -> usize {
    match v {
        Value::Object(m) => 1 + m.values().map(depth).max().unwrap_or(0),
        Value::Array(a) => 1 + a.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

fn parse_object(text: &str, what: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(format!("{what}은 JSON 객체여야 합니다")),
    }
}

/// 보드 모양 검사: 객체, `nodes`·`edges` 는 `id`(비지 않은 글, 겹치지 않음)가 있는 객체의 배열, `imported` 는 배열.
pub fn check_shape(board: &Map<String, Value>) -> Result<(), String> {
    for key in ["nodes", "edges"] {
        match board.get(key) {
            None => {}
            Some(Value::Array(items)) => {
                let mut seen = std::collections::HashSet::new();
                for item in items {
                    let id = item.get("id").and_then(Value::as_str).filter(|id| !id.is_empty());
                    let Some(id) = id.filter(|_| item.is_object()) else {
                        return Err(format!("보드의 {key} 항목은 id 가 있는 객체여야 합니다"));
                    };
                    if !seen.insert(id) {
                        return Err(format!("보드의 {key} id {id}가 두 번 나옵니다"));
                    }
                }
            }
            Some(_) => return Err(format!("보드의 {key} 는 배열이어야 합니다")),
        }
    }
    if board.get("imported").is_some_and(|v| !v.is_array()) {
        return Err("보드의 imported 는 배열이어야 합니다".into());
    }
    Ok(())
}

fn items<'a>(board: &'a mut Map<String, Value>, key: &str) -> Result<&'a mut Vec<Value>, String> {
    let slot = board.entry(key).or_insert_with(|| Value::Array(Vec::new()));
    slot.as_array_mut().ok_or_else(|| format!("보드의 {key} 는 배열이어야 합니다"))
}

fn id_of(item: &Value) -> Option<&str> {
    item.get("id").and_then(Value::as_str)
}

/// 조각 한 칸(`nodes` 또는 `edges`)을 입힌다. 돌려주는 값은 (지움이 있었나, 바뀐 id 마다 옛 값 — 없었으면 null).
fn apply_slot(board: &mut Map<String, Value>, key: &str, patch: &Value, check: bool) -> Result<(bool, Map<String, Value>), String> {
    let Value::Object(changes) = patch else { return Err(format!("조각의 {key} 는 {{id: 객체|null}} 이어야 합니다")) };
    let list = items(board, key)?;
    let mut removed = false;
    let mut old = Map::new();
    for (id, new) in changes {
        let at = list.iter().position(|item| id_of(item) == Some(id.as_str()));
        match new {
            Value::Null => {
                if let Some(at) = at {
                    old.insert(id.clone(), list.remove(at));
                    removed = true;
                }
            }
            Value::Object(fields) => {
                if check && fields.get("id").and_then(Value::as_str) != Some(id.as_str()) {
                    return Err(format!("조각의 {key} {id}: 안쪽 id 가 키와 같아야 합니다"));
                }
                let mut value = new.clone();
                if let Value::Object(m) = &mut value {
                    m.entry("id").or_insert_with(|| Value::String(id.clone()));
                }
                match at {
                    Some(at) => old.insert(id.clone(), std::mem::replace(&mut list[at], value)),
                    None => {
                        list.push(value);
                        old.insert(id.clone(), Value::Null)
                    }
                };
            }
            _ => return Err(format!("조각의 {key} {id} 는 객체나 null 이어야 합니다")),
        }
    }
    Ok((removed, old))
}

/// `old`(빈 글 = 보드 없음)에 `patch` 를 입혀 (새 원문, 역 조각)을 낸다. `check` 면 새 편집 검사(조각·결과 모양·상한)를 한다 — 되돌리기·재실행은 `check=false` 라 파일에서 온 옛 원문도 되돌릴 수 있다.
pub fn apply_patch(old: &str, patch: &str, check: bool) -> Result<(String, String), String> {
    let (new, inverse) = apply_once(old, patch, check)?;
    // 역 조각이 옛 원문을 바이트까지 되살리는지 본다 — 아니면 통째 교체로 바꾼다.
    if matches!(apply_once(&new, &inverse, false), Ok((back, _)) if back == old) {
        return Ok((new, inverse));
    }
    Ok((new, whole_patch(old)))
}

fn whole_patch(board: &str) -> String {
    let mut m = Map::new();
    m.insert("whole".into(), if board.is_empty() { Value::Null } else { serde_json::from_str(board).unwrap_or(Value::Null) });
    Value::Object(m).to_string()
}

/// 들어오는 조각의 깊이 검사 — 새로 들어오거나 바뀌는 값만 본다. 이미 보드에 있던 항목의 안 바뀐 칸(파일에서 온 깊은 `view` 등)은 그 항목을 통째 다시 보내도 건드리지 않은 것으로 친다.
fn check_patch_depth(board: &Map<String, Value>, patch: &Map<String, Value>) -> Result<(), String> {
    let mut deepest = 0;
    for key in ["nodes", "edges"] {
        let Some(Value::Object(changes)) = patch.get(key) else { continue };
        let old_list = board.get(key).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        for (id, new) in changes {
            // 보드 → 배열 → 항목 → 칸 이므로 항목은 둘, 칸 값은 셋 더한다.
            let old = old_list.iter().find(|item| id_of(item) == Some(id.as_str()));
            deepest = deepest.max(match (new, old) {
                (Value::Object(fields), Some(Value::Object(was))) => fields.iter().filter(|(k, v)| was.get(*k) != Some(*v)).map(|(_, v)| 3 + depth(v)).max().unwrap_or(0),
                _ => 2 + depth(new),
            });
        }
    }
    if let Some(imported) = patch.get("imported") {
        deepest = deepest.max(1 + depth(imported));
    }
    if deepest > MAX_BOARD_DEPTH {
        return Err(format!("보드의 중첩이 너무 깊습니다 (상한 {MAX_BOARD_DEPTH} 겹)"));
    }
    Ok(())
}

fn apply_once(old: &str, patch: &str, check: bool) -> Result<(String, String), String> {
    if check && patch.len() > MAX_PATCH_BYTES {
        return Err("보드 조각이 너무 큽니다".into());
    }
    let patch = parse_object(patch, "보드 조각")?;
    if check && let Some(key) = patch.keys().find(|k| !matches!(k.as_str(), "nodes" | "edges" | "imported" | "whole")) {
        return Err(format!("보드 조각에 모르는 키 {key} 가 있습니다"));
    }
    // 새 편집 검사는 들어오는 조각(바뀐 노드·선·imported)에만 건다 — 파일에서 온 이상한 보드(깊은 카드·상한을 넘는 크기)도 그 자리를 건드리지 않는 편집(영역 삭제·다른 카드 고침)은 막지 않는다.
    // 통째 교체(`whole`)는 들어오는 것이 보드 전체라 모양·깊이·크기를 모두 본다. 크기는 보드가 커질 때만 본다(줄이는 편집은 늘 허용).
    let finish = |board: Map<String, Value>, whole: bool| -> Result<String, String> {
        if check && whole {
            check_shape(&board)?;
            if 1 + board.values().map(depth).max().unwrap_or(0) > MAX_BOARD_DEPTH {
                return Err(format!("보드의 중첩이 너무 깊습니다 (상한 {MAX_BOARD_DEPTH} 겹)"));
            }
        }
        let text = Value::Object(board).to_string();
        if check && text.len() > MAX_BOARD_BYTES && (whole || text.len() > old.len()) {
            return Err(format!("보드가 너무 큽니다 (상한 {MAX_BOARD_BYTES} 바이트)"));
        }
        Ok(text)
    };
    if let Some(whole) = patch.get("whole") {
        if check && patch.len() != 1 {
            return Err("조각의 whole 은 다른 키와 함께 쓸 수 없습니다".into());
        }
        return match whole {
            Value::Null => Ok((String::new(), whole_patch(old))),
            Value::Object(m) => Ok((finish(m.clone(), true)?, whole_patch(old))),
            _ => Err("조각의 whole 은 보드 객체나 null 이어야 합니다".into()),
        };
    }
    let mut board = if old.is_empty() { parse_object(EMPTY_BOARD, "보드")? } else { parse_object(old, "보드")? };
    if check {
        check_patch_depth(&board, &patch)?;
    }
    let mut inverse = Map::new();
    let mut any_removed = false;
    for key in ["nodes", "edges"] {
        if let Some(slot) = patch.get(key) {
            let (removed, was) = apply_slot(&mut board, key, slot, check)?;
            any_removed |= removed;
            inverse.insert(key.into(), Value::Object(was));
        }
    }
    if let Some(imported) = patch.get("imported") {
        if !imported.is_array() {
            return Err("조각의 imported 는 배열이어야 합니다".into());
        }
        let was = board.insert("imported".into(), imported.clone()).unwrap_or_else(|| Value::Array(Vec::new()));
        inverse.insert("imported".into(), was);
    }
    let text = finish(board, false)?;
    // 지움·빈 보드에서 시작한 편집은 순서·부재를 조각으로 못 되살리므로 통째 교체로 되돌린다.
    let inverse = if any_removed || old.is_empty() { whole_patch(old) } else { Value::Object(inverse).to_string() };
    Ok((text, inverse))
}

/// 보드 원문의 모양만 검사한다(디코더가 파일에서 읽을 때·가져오기가 만들 때).
pub fn check_text(board: &str) -> Result<(), String> {
    check_shape(&parse_object(board, "보드")?)
}

#[cfg(test)]
#[allow(clippy::expect_used)] // 시험 도우미: 실패하면 그 자리에서 멈추는 것이 목적이다
mod tests {
    use super::*;

    fn patch(nodes: &str) -> String {
        format!(r#"{{"nodes":{nodes}}}"#)
    }

    #[test]
    fn add_replace_remove_and_inverse_are_exact() {
        let (b1, inv1) = apply_patch("", &patch(r#"{"c1":{"id":"c1","x":1,"y":2}}"#), true).expect("add");
        assert!(b1.contains(r#""c1""#));
        // 빈 보드에서 시작 → 역은 통째 교체(null) 로 보드가 없어진다.
        let (back, _) = apply_patch(&b1, &inv1, false).expect("undo");
        assert_eq!(back, "");
        let (b2, inv2) = apply_patch(&b1, &patch(r#"{"c1":{"id":"c1","x":9,"y":2},"c2":{"id":"c2","x":0,"y":0}}"#), true).expect("edit");
        let (back, redo) = apply_patch(&b2, &inv2, false).expect("undo edit");
        assert_eq!(back, b1);
        let (again, _) = apply_patch(&back, &redo, false).expect("redo");
        assert_eq!(again, b2);
        let (b3, inv3) = apply_patch(&b2, &patch(r#"{"c1":null}"#), true).expect("remove");
        assert!(!b3.contains(r#""x":9"#));
        let (back, _) = apply_patch(&b3, &inv3, false).expect("undo remove");
        assert_eq!(back, b2);
    }

    #[test]
    fn bad_patches_are_rejected_only_for_new_edits() {
        for bad in [r#"[]"#, r#"{"nodes":[]}"#, r#"{"nodes":{"c1":{"id":"c2"}}}"#, r#"{"zzz":1}"#, r#"{"whole":{}, "nodes":{}}"#, r#"{"nodes":{"c1":5}}"#] {
            assert!(apply_patch("", bad, true).is_err(), "{bad}");
        }
        assert!(apply_patch("", r#"{"zzz":1}"#, false).is_ok());
    }

    #[test]
    fn size_limit_applies_to_new_edits() {
        let big = format!(r#"{{"nodes":{{"c1":{{"id":"c1","t":"{}"}}}}}}"#, "x".repeat(MAX_BOARD_BYTES));
        assert!(apply_patch("", &big, true).is_err());
    }

    #[test]
    fn depth_limit_applies_to_new_edits_only() {
        let nest = |k: usize| format!(r#"{{"nodes":{{"c1":{{"id":"c1","deep":{}1{}}}}}}}"#, r#"{"a":"#.repeat(k), "}".repeat(k));
        assert!(apply_patch("", &nest(MAX_BOARD_DEPTH), true).is_err(), "한계를 넘는 깊이");
        let (ok, _) = apply_patch("", &nest(MAX_BOARD_DEPTH - 4), true).expect("한계 안");
        // 이미 있는 깊은 보드(파일에서 온 것)는 되돌리기·재실행(check=false)이 막지 않는다.
        assert!(apply_patch(&ok, r#"{"nodes":{"c2":{"id":"c2"}}}"#, false).is_ok());
    }

    #[test]
    fn checks_apply_to_the_incoming_patch_not_to_the_whole_board() {
        // 파일에서 온 깊은 카드와 꼴이 틀린 imported 가 이미 든 보드.
        let deep = format!(r#"{{"id":"c1","view":{}1{}}}"#, r#"{"a":"#.repeat(80), "}".repeat(80));
        let old = format!(r#"{{"v":1,"nodes":[{deep},{{"id":"c2","x":0}}],"edges":[],"imported":{{"from":"x"}}}}"#);
        // 다른 카드를 고치거나 지우는 편집은 막히지 않는다.
        assert!(apply_patch(&old, r#"{"nodes":{"c2":{"id":"c2","x":5}}}"#, true).is_ok());
        assert!(apply_patch(&old, r#"{"nodes":{"c2":null}}"#, true).is_ok());
        // 깊은 카드를 통째 다시 보내도 안 바뀐 깊은 칸은 새 편집으로 세지 않는다(영역 삭제가 카드를 통째 바꾼다). 칸을 바꾸면 검사한다.
        let resend = format!(r#"{{"nodes":{{"c1":{{"id":"c1","view":{}1{},"x":9}}}}}}"#, r#"{"a":"#.repeat(80), "}".repeat(80));
        assert!(apply_patch(&old, &resend, true).is_ok());
        let deeper = format!(r#"{{"nodes":{{"c1":{{"id":"c1","view":1,"t":{}1{}}}}}}}"#, r#"{"a":"#.repeat(70), "}".repeat(70));
        assert!(apply_patch(&old, &deeper, true).is_err());
        // 들어오는 조각이 깊거나 imported 가 배열이 아니면 막힌다.
        let nest = format!(r#"{{"nodes":{{"c3":{{"id":"c3","v":{}1{}}}}}}}"#, r#"{"a":"#.repeat(70), "}".repeat(70));
        assert!(apply_patch(&old, &nest, true).is_err());
        assert!(apply_patch(&old, r#"{"imported":{"a":1}}"#, true).is_err());
    }

    #[test]
    fn duplicate_ids_in_whole_are_rejected() {
        let dup = r#"{"whole":{"v":1,"nodes":[{"id":"c1"},{"id":"c1"}],"edges":[]}}"#;
        assert!(apply_patch("", dup, true).is_err());
    }
}
