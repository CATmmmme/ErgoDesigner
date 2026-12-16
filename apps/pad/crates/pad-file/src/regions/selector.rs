//! 셀렉터 영역: design-plan 2.1 tool_id·inputs{핀: 식 글}·options·selection·pins{selector_version, catalog_sha256}. 판 1.7 에서 쓴 줄 `used`·선정 이유 `reason`(R0685), 판 1.8 에서 작업대 상태 `workbench`(R0716 ②-B)가 더해졌다.
use crate::decode::{Ctx, invalid, take_raw, take_str};
use crate::encode::{append_extra, parse_raw};
use crate::Result;
use pad_core::{RegionBody, SelectorPins, SelectorSpec, UsedRow};
use serde_json::{Map, Value, json};

pub(super) fn decode(map: &mut Map<String, Value>, at: &str, cx: &mut Ctx) -> Result<RegionBody> {
    let tool_id = take_str(map, "tool_id", at)?
        .ok_or_else(|| invalid(&format!("{at}.tool_id"), "selector 영역에는 tool_id 가 있어야 합니다"))?;
    let inputs = match map.shift_remove("inputs") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(o)) => o
            .into_iter()
            .map(|(pin, v)| match v {
                Value::String(s) => Ok((pin, s)),
                _ => Err(invalid(&format!("{at}.inputs.{pin}"), "식은 문자열이어야 합니다")),
            })
            .collect::<Result<_>>()?,
        Some(_) => return Err(invalid(&format!("{at}.inputs"), "객체여야 합니다")),
    };
    let pins = match map.shift_remove("pins") {
        None | Some(Value::Null) => None,
        Some(Value::Object(mut o)) => {
            let here = format!("{at}.pins");
            let selector_version = take_str(&mut o, "selector_version", &here)?
                .ok_or_else(|| invalid(&format!("{here}.selector_version"), "문자열이 있어야 합니다"))?;
            let catalog_sha256 = take_str(&mut o, "catalog_sha256", &here)?
                .ok_or_else(|| invalid(&format!("{here}.catalog_sha256"), "문자열이 있어야 합니다"))?;
            Some(SelectorPins { selector_version, catalog_sha256, extra: cx.leftover(o, &here) })
        }
        Some(_) => return Err(invalid(&format!("{at}.pins"), "객체여야 합니다")),
    };
    let used = match map.shift_remove("used") {
        None | Some(Value::Null) => Vec::new(),
        Some(v) => used_from_json(&v).map_err(|m| invalid(&format!("{at}.used"), &m))?,
    };
    let reason = take_str(map, "reason", at)?.unwrap_or_default();
    // `workbench: null` 은 없는 것과 같다(키를 쓰지 않으니 저장하면 사라진다).
    let workbench = match take_raw(map, "workbench") {
        raw if raw == "null" => String::new(),
        raw => raw,
    };
    Ok(RegionBody::Selector(SelectorSpec { tool_id, inputs, options: take_raw(map, "options"), selection: take_raw(map, "selection"), pins, used, reason, workbench }))
}

/// `used` 배열(파일·편집·저널 공통 꼴) → 쓴 줄 목록. 줄마다 `{table, table_index, row, columns, cells}` 가 모두 있어야 한다. 오류 글에 값은 싣지 않는다.
pub(crate) fn used_from_json(v: &Value) -> std::result::Result<Vec<UsedRow>, String> {
    let Value::Array(list) = v else { return Err("배열이어야 합니다".into()) };
    list.iter()
        .enumerate()
        .map(|(i, row)| {
            let Value::Object(o) = row else { return Err(format!("[{i}] 객체여야 합니다")) };
            let text = |key: &str| match o.get(key) {
                Some(Value::String(s)) => Ok(s.clone()),
                _ => Err(format!("[{i}].{key} 는 글이어야 합니다")),
            };
            let index = |key: &str| match o.get(key) {
                Some(Value::Number(n)) => n.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| format!("[{i}].{key} 는 0 이상의 정수여야 합니다")),
                _ => Err(format!("[{i}].{key} 는 0 이상의 정수여야 합니다")),
            };
            let texts = |key: &str| match o.get(key) {
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|c| c.as_str().map(str::to_owned).ok_or_else(|| format!("[{i}].{key} 는 글의 배열이어야 합니다")))
                    .collect::<std::result::Result<Vec<_>, _>>(),
                _ => Err(format!("[{i}].{key} 는 글의 배열이어야 합니다")),
            };
            Ok(UsedRow { table: text("table")?, table_index: index("table_index")?, row: index("row")?, columns: texts("columns")?, cells: texts("cells")? })
        })
        .collect()
}

/// 쓴 줄 목록 → `used` 배열(키 순서 고정: table, table_index, row, columns, cells).
pub(crate) fn used_to_json(rows: &[UsedRow]) -> Value {
    Value::Array(
        rows.iter()
            .map(|u| json!({ "table": u.table, "table_index": u.table_index, "row": u.row, "columns": u.columns, "cells": u.cells }))
            .collect(),
    )
}

/// 키 순서는 design-plan 2.1 표 순서(tool_id, inputs, options, selection, pins)에 used, reason, workbench 를 이어 고정한다.
pub(super) fn encode(spec: &SelectorSpec, map: &mut Map<String, Value>, at: &str) -> Result<()> {
    map.insert("tool_id".into(), json!(spec.tool_id));
    let inputs: Map<String, Value> = spec.inputs.iter().map(|(pin, text)| (pin.clone(), json!(text))).collect();
    map.insert("inputs".into(), Value::Object(inputs));
    for (key, raw) in [("options", &spec.options), ("selection", &spec.selection)] {
        if !raw.is_empty() {
            map.insert(key.into(), parse_raw(raw, &format!("{at}.{key}"))?);
        }
    }
    if let Some(pins) = &spec.pins {
        let mut o = Map::new();
        o.insert("selector_version".into(), json!(pins.selector_version));
        o.insert("catalog_sha256".into(), json!(pins.catalog_sha256));
        append_extra(&mut o, &pins.extra, &format!("{at}.pins"))?;
        map.insert("pins".into(), Value::Object(o));
    }
    // 비면 키를 쓰지 않는다(1.7 이전 문서가 글자 그대로 되써진다).
    if !spec.used.is_empty() {
        map.insert("used".into(), used_to_json(&spec.used));
    }
    if !spec.reason.is_empty() {
        map.insert("reason".into(), json!(spec.reason));
    }
    if !spec.workbench.is_empty() {
        map.insert("workbench".into(), parse_raw(&spec.workbench, &format!("{at}.workbench"))?);
    }
    Ok(())
}
