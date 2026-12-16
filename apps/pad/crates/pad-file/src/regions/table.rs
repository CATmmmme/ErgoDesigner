//! 표 영역(design-plan 2.1): `columns[{name, unit}]`·`cells[][]`. 셀은 항상 문자열, 행 길이 = 열 수 — 어긋나면 `Error::Invalid`(표 초안 1.1).
//! 두 키는 비어 있어도 항상 쓴다(새 표의 정본 모양). 열 객체의 모르는 키는 열마다 `extra` 로 보존한다.
use crate::Result;
use crate::decode::{Ctx, invalid, take_str};
use crate::encode::append_extra;
use pad_core::regions::table::{Column, MAX_COLUMNS, MAX_ROWS, Spec, check_table};
use serde_json::{Map, Value, json};

pub(super) fn decode(map: &mut Map<String, Value>, at: &str, cx: &mut Ctx) -> Result<Spec> {
    let mut spec = Spec::default();
    match map.shift_remove("columns") {
        None | Some(Value::Null) => {}
        Some(Value::Array(items)) => {
            if items.len() > MAX_COLUMNS {
                return Err(invalid(&format!("{at}.columns"), "64열 상한을 넘었습니다"));
            }
            for (i, item) in items.into_iter().enumerate() {
                let here = format!("{at}.columns[{i}]");
                let Value::Object(mut o) = item else {
                    return Err(invalid(&here, "객체여야 합니다"));
                };
                let name = take_str(&mut o, "name", &here)?
                    .ok_or_else(|| invalid(&format!("{here}.name"), "문자열이 있어야 합니다"))?;
                let unit = take_str(&mut o, "unit", &here)?;
                spec.columns.push(Column {
                    name,
                    unit,
                    extra: cx.leftover(o, &here),
                });
            }
        }
        Some(_) => return Err(invalid(&format!("{at}.columns"), "배열이어야 합니다")),
    }
    match map.shift_remove("cells") {
        None | Some(Value::Null) => {}
        Some(Value::Array(rows)) => {
            if rows.len() > MAX_ROWS {
                return Err(invalid(&format!("{at}.cells"), "1,000행 상한을 넘었습니다"));
            }
            for (r, row) in rows.into_iter().enumerate() {
                let Value::Array(cells) = row else {
                    return Err(invalid(&format!("{at}.cells[{r}]"), "배열이어야 합니다"));
                };
                let mut out = Vec::with_capacity(cells.len());
                for (c, cell) in cells.into_iter().enumerate() {
                    match cell {
                        Value::String(s) => out.push(s),
                        _ => {
                            return Err(invalid(
                                &format!("{at}.cells[{r}][{c}]"),
                                "셀은 문자열이어야 합니다",
                            ));
                        }
                    }
                }
                spec.cells.push(out);
            }
        }
        Some(_) => return Err(invalid(&format!("{at}.cells"), "배열이어야 합니다")),
    }
    check_table(&spec).map_err(|why| invalid(&format!("{at}.cells"), &why))?;
    Ok(spec)
}

pub(super) fn encode(spec: &Spec, map: &mut Map<String, Value>, at: &str) -> Result<()> {
    check_table(spec).map_err(|why| invalid(&format!("{at}.cells"), &why))?;
    let mut columns = Vec::with_capacity(spec.columns.len());
    for (i, c) in spec.columns.iter().enumerate() {
        let mut o = Map::new();
        o.insert("name".into(), json!(c.name));
        if let Some(unit) = &c.unit {
            o.insert("unit".into(), json!(unit));
        }
        append_extra(&mut o, &c.extra, &format!("{at}.columns[{i}]"))?;
        columns.push(Value::Object(o));
    }
    map.insert("columns".into(), Value::Array(columns));
    map.insert("cells".into(), json!(spec.cells));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_core::regions::table::Op;
    use pad_core::{Document, Region, RegionBody, Section, apply_op};
    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

    fn spec() -> Spec {
        Spec {
            columns: vec![Column {
                name: "L".into(),
                unit: Some("mm".into()),
                extra: "{\"fmt\":\"0.00\"}".into(),
            }],
            cells: vec![vec!["12.50".into()], vec!["=2 L[ROW]".into()]],
        }
    }
    fn doc(s: Spec) -> Document {
        Document {
            id: "d".into(),
            sections: vec![Section {
                id: "s".into(),
                regions: vec![Region {
                    id: "t".into(),
                    body: RegionBody::Table(s),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn regression_golden_roundtrip_keeps_spelling_unit_and_unknown_header_keys() -> TestResult {
        let base = doc(spec());
        let text = crate::to_string(&base)?;
        let (read, _) = crate::from_str(&text)?;
        assert_eq!(crate::to_string(&read)?, text);
        assert_eq!(
            read.sections[0].regions[0].body,
            base.sections[0].regions[0].body
        );
        Ok(())
    }

    #[test]
    fn edge_decode_rejects_shape_types_and_limits_with_location() -> TestResult {
        for (cells, columns, location) in [
            (json!([[1]]), json!([{"name":"x"}]), "cells[0][0]"),
            (json!([["1", "2"]]), json!([{"name":"x"}]), "cells"),
            (
                json!(vec![vec!["0"]; MAX_ROWS + 1]),
                json!([{"name":"x"}]),
                "cells",
            ),
            (
                json!([]),
                json!(vec![json!({"name":"x"}); MAX_COLUMNS + 1]),
                "columns",
            ),
            (json!([["가".repeat(4097)]]), json!([{"name":"x"}]), "cells"),
        ] {
            let Value::Object(mut map) = json!({"columns":columns, "cells":cells}) else {
                return Err("객체 아님".into());
            };
            let mut cx = Ctx {
                warnings: Vec::new(),
            };
            let err = decode(&mut map, "table", &mut cx)
                .err()
                .ok_or("거절되지 않음")?;
            assert!(
                err.to_string().contains(&format!("table.{location}")),
                "{err}"
            );
        }
        Ok(())
    }

    #[test]
    fn regression_set_cells_and_inverse_use_existing_journal_replay() -> TestResult {
        let base = doc(spec());
        let change = Op::SetCells {
            row: 0,
            col: 0,
            block: vec![vec!["7".into()]],
            resize: Some((1, 1)),
        }
        .edit("t", &spec())?;
        let mut edited = base.clone();
        let inverse = apply_op(&mut edited, change.clone())?;
        // 저널은 삭제하지 않고 무시되는 target 안에 시험 증거로 남긴다(지시서: 삭제 금지).
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        std::fs::create_dir_all(&folder)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = folder.join(format!(
            "table-replay-{}-{nonce}.journal",
            std::process::id()
        ));
        let mut journal = crate::Journal::start(&path, &base)?;
        journal.append(&[change])?;
        drop(journal);
        let changed = crate::Journal::recover(&path)?.ok_or("저널 없음")?;
        assert_eq!(crate::to_string(&changed.doc)?, crate::to_string(&edited)?);
        // 실제 apply_op 가 반환한 역 op 도 정상 append 경계로 기록한다.
        let undo_path = folder.join(format!("table-undo-{}-{nonce}.journal", std::process::id()));
        let mut undo_journal = crate::Journal::start(&undo_path, &edited)?;
        undo_journal.append(&[inverse])?;
        drop(undo_journal);
        let undone = crate::Journal::recover(&undo_path)?.ok_or("역 op 저널 없음")?;
        assert_eq!(crate::to_string(&undone.doc)?, crate::to_string(&base)?);
        Ok(())
    }

    #[test]
    fn edge_encode_checks_before_writing_invalid_table() {
        let mut bad = spec();
        bad.cells[0].push("1".into());
        assert!(encode(&bad, &mut Map::new(), "table").is_err());
        assert!(crate::to_string(&doc(bad)).is_err());
    }
}
