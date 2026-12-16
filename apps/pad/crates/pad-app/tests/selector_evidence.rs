//! R0685: 셀렉터 영역의 쓴 줄(`used`)·선정 이유(`reason`) 편집 — op `set_selector_evidence` 적용·되돌리기·다시 하기·저널 복구,
//! `set_selector` 가 둘을 지우지 않는 것, 카드 입력 핀(`card`)이 바뀌면 `used` 만 비우고 `reason` 은 남기는 것(한 번의 되돌리기로 둘 다 복원), 거절, 화면용 모양.
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{collections::BTreeMap, error::Error as StdError, fs, path::PathBuf, sync::Arc};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-seleview", name)
}

/// 카드를 내는 도구(표 하나) 하나만 아는 가짜 엔진. 계산 결과는 이 시험이 보는 것이 아니다.
struct Fake;

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "matbook").then(|| ToolInfo { pins: BTreeMap::new(), catalog_sha256: Some("ab12".into()), input_keys: None })
    }
    fn tool_list(&self) -> Vec<Value> {
        vec![json!({"id": "matbook", "title": "구매품 팩", "maker": "", "status": "검증 완료", "inputs": []})]
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok(r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","items":[]}"#.to_owned())
    }
}

fn fresh(name: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let mut docs = Docs::default();
    docs.set_data_dir(dir(name)?);
    docs.set_selector(Arc::new(CachedSelector::new(Fake)))?;
    let s = docs.new_doc()?;
    let id = s["id"].as_str().ok_or("id 없음")?.to_owned();
    docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "matbook"}))?;
    Ok((docs, id))
}

fn used_rows() -> Value {
    json!([
        {"table": "치수", "table_index": 0, "row": 3, "columns": ["호칭", "내경"], "cells": ["P10", "9.80"]},
        {"table": "치수", "table_index": 0, "row": 4, "columns": ["호칭", "내경"], "cells": ["P11", "10.80"]}
    ])
}

fn view(u: &Value) -> &Value {
    &u["changed"][0]["selector"]
}

#[test]
fn r0685_view_has_empty_used_and_reason_by_default() -> TestResult {
    let (mut docs, id) = fresh("view")?;
    let s = docs.print_snapshot(&id)?;
    assert_eq!(s["regions"][0]["selector"]["used"], json!([]));
    assert_eq!(s["regions"][0]["selector"]["reason"], "");
    let u = docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": used_rows(), "reason": "내경이 맞음"}))?;
    // 화면 모양: 값은 저장한 그대로(9.80 이 9.8 이 되지 않는다), 키는 table, table_index, row, columns, cells.
    assert_eq!(view(&u)["used"], used_rows());
    assert_eq!(view(&u)["reason"], "내경이 맞음");
    assert_eq!(u["dirty"], true);
    Ok(())
}

#[test]
fn r0685_evidence_edit_undo_redo_and_partial_keys() -> TestResult {
    let (mut docs, id) = fresh("undo")?;
    docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": used_rows(), "reason": "첫째"}))?;
    // reason 만 보내면 used 는 그대로, used 만 보내면 reason 은 그대로.
    let u = docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "reason": "둘째"}))?;
    assert_eq!((view(&u)["used"].clone(), view(&u)["reason"].clone()), (used_rows(), json!("둘째")));
    let u = docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": []}))?;
    assert_eq!((view(&u)["used"].clone(), view(&u)["reason"].clone()), (json!([]), json!("둘째")));
    let u = docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "reason": ""}))?;
    assert_eq!(view(&u)["reason"], "");
    // 되돌리기·다시 하기가 한 걸음씩 되짚는다.
    let u = docs.undo(&id)?;
    assert_eq!(view(&u)["reason"], "둘째");
    let u = docs.undo(&id)?;
    assert_eq!(view(&u)["used"], used_rows());
    let u = docs.redo(&id)?;
    assert_eq!(view(&u)["used"], json!([]));
    // 계산을 다시 하지 않는 편집이라 결과 표는 그대로 오른다(타이핑한 이유가 계산 비용을 만들지 않는다).
    Ok(())
}

#[test]
fn r0685_set_selector_keeps_used_and_reason_when_the_card_is_unchanged() -> TestResult {
    let (mut docs, id) = fresh("keep")?;
    docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": "\"o-ring\""}]}))?;
    docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": used_rows(), "reason": "남아야 함"}))?;
    // 카드 말고 다른 핀만 바뀐다.
    let u = docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": " \"o-ring\" "}, {"pin": "load", "text": "\"5\""}]}))?;
    assert_eq!((view(&u)["used"].clone(), view(&u)["reason"].clone()), (used_rows(), json!("남아야 함")));
    Ok(())
}

#[test]
fn r0685_card_change_clears_used_keeps_reason_and_one_undo_restores_both() -> TestResult {
    let (mut docs, id) = fresh("card")?;
    docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": "\"o-ring A\""}]}))?;
    docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": used_rows(), "reason": "A 를 고른 까닭"}))?;
    let u = docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": "\"o-ring B\""}]}))?;
    assert_eq!(view(&u)["inputs"], json!([{"pin": "card", "text": "\"o-ring B\""}]));
    assert_eq!(view(&u)["used"], json!([]), "다른 카드의 줄 번호는 뜻이 없어 비운다");
    assert_eq!(view(&u)["reason"], "A 를 고른 까닭", "이유 글은 사용자가 쓴 글이라 남긴다");
    // 한 번의 되돌리기로 카드와 쓴 줄이 함께 돌아온다.
    let u = docs.undo(&id)?;
    assert_eq!(view(&u)["inputs"], json!([{"pin": "card", "text": "\"o-ring A\""}]));
    assert_eq!(view(&u)["used"], used_rows());
    let u = docs.redo(&id)?;
    assert_eq!(view(&u)["used"], json!([]));
    // 쓴 줄이 없을 때 카드를 바꾸면 이유만 있어도 아무것도 더 지우지 않는다.
    let u = docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": "\"o-ring C\""}]}))?;
    assert_eq!(view(&u)["reason"], "A 를 고른 까닭");
    Ok(())
}

#[test]
fn r0685_evidence_survives_journal_recovery_including_the_card_change() -> TestResult {
    let (mut docs, id) = fresh("journal")?;
    docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": "\"o-ring A\""}]}))?;
    docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": used_rows(), "reason": "까닭 \"한 줄\""}))?;
    docs.apply(&id, &json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "card", "text": "\"o-ring B\""}]}))?;
    docs.apply(&id, &json!({"op": "set_selector_evidence", "region": "r1", "used": used_rows()}))?;
    docs.undo(&id)?;
    let now = docs.document(&id).cloned().ok_or("문서 없음")?;
    let journal = fs::read_dir(dir_of("journal").join("journals"))?.filter_map(Result::ok).map(|e| e.path()).next().ok_or("저널 없음")?;
    let rec = pad_file::Journal::recover(&journal)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, now, "저널 복구 == 메모리");
    assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
    Ok(())
}

fn dir_of(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-seleview-{name}"))
}

#[test]
fn r0685_bad_evidence_ops_are_rejected_without_touching_the_document() -> TestResult {
    let (mut docs, id) = fresh("bad")?;
    docs.apply(&id, &json!({"op": "insert_region", "after": "r1"}))?; // r2 = 수식 영역
    let row = |extra: Value| {
        let mut r = json!({"table": "t", "table_index": 0, "row": 0, "columns": ["a"], "cells": ["1"]});
        if let (Some(o), Some(e)) = (r.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        json!([r])
    };
    // 줄 수 상한은 표 영역과 같은 1000줄이다(글 길이 상한 64 MiB 는 같은 오류로 막힌다).
    let many = Value::Array((0..1001).map(|i| json!({"table": "t", "table_index": 0, "row": i, "columns": [], "cells": []})).collect());
    for (op, why) in [
        (json!({"op": "set_selector_evidence", "region": "r2", "reason": "x"}), "셀렉터 영역이 아닙니다"),
        (json!({"op": "set_selector_evidence", "region": "nope", "reason": "x"}), "nope"),
        (json!({"op": "set_selector_evidence", "region": "r1", "used": "P10"}), "used"),
        (json!({"op": "set_selector_evidence", "region": "r1", "used": row(json!({"row": -1}))}), "row"),
        (json!({"op": "set_selector_evidence", "region": "r1", "used": row(json!({"cells": [1]}))}), "cells"),
        (json!({"op": "set_selector_evidence", "region": "r1", "reason": 3}), "reason"),
        (json!({"op": "set_selector_evidence", "region": "r1", "used": many}), "너무"),
    ] {
        let err = docs.apply(&id, &op).err().ok_or_else(|| format!("거절되어야 한다: {why}"))?;
        assert!(err.contains(why), "{why}: {err}");
    }
    let s = docs.print_snapshot(&id)?;
    assert_eq!((s["regions"][0]["selector"]["used"].clone(), s["regions"][0]["selector"]["reason"].clone()), (json!([]), json!("")));
    Ok(())
}
