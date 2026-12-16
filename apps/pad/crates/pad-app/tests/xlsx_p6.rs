//! P6b xlsx 를 표로 가져오기·표를 xlsx 로 내보내기 통합 시험(pad-app): 표 → xlsx → 표 왕복이 같은 값, 수식 칸 알림, 문서 폴더 밖 경로 거절,
//! 있는 파일은 `overwrite=false` 면 거절하고 내용이 안 바뀜(`true` 일 때만 덮음), 되돌리기 한 번에 새 표 영역이 사라짐, `=` 식 칸은 계산값으로 나감. 창 없음.
use pad_app::Docs;
use pad_core::{Document, RegionBody, regions::table};
use pad_file::xlsx;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn open(name: &str, regions: &Value) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let text = json!({
        "id": "d1",
        "meta": { "title": "표", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": regions }]
    })
    .to_string();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-xlsx-p6-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, d))
}

fn tables(doc: &Document) -> Vec<(String, table::Spec)> {
    doc.sections
        .iter()
        .flat_map(|s| &s.regions)
        .filter_map(|r| if let RegionBody::Table(spec) = &r.body { Some((r.id.clone(), spec.clone())) } else { None })
        .collect()
}

fn plain_table() -> Value {
    json!([{ "id": "t", "type": "table", "columns": [{ "name": "길이", "unit": "mm" }, { "name": "힘" }], "cells": [["1", "2"], ["3.5", "4"]] }])
}

fn all_tables(docs: &Docs, id: &str) -> Result<Vec<(String, table::Spec)>, Box<dyn StdError>> {
    Ok(tables(docs.document(id).ok_or("문서 없음")?))
}

#[test]
fn golden_table_round_trips_through_xlsx_as_one_undoable_edit() -> TestResult {
    let (mut docs, id, dir) = open("round", &plain_table())?;
    let out = docs.table_to_xlsx(&id, "t", "out.xlsx", false)?;
    assert_eq!((out["rows"].as_u64(), out["columns"].as_u64(), out["replaced"].as_bool()), (Some(2), Some(2), Some(false)), "{out}");
    let before = all_tables(&docs, &id)?;
    assert!(docs.xlsx_to_table(&id, "out.xlsx", None, None)?.get("notice").is_none(), "수식이 없으면 알림 없음");
    let after = all_tables(&docs, &id)?;
    assert_eq!(after.len(), 2);
    let (orig, copy) = (&before[0].1, after.iter().find(|(n, _)| n != "t").map(|(_, s)| s).ok_or("새 표 없음")?);
    assert_eq!(copy, orig, "표 → xlsx → 표가 같은 값");
    docs.undo(&id)?;
    assert_eq!(all_tables(&docs, &id)?, before, "되돌리기 한 번에 새 영역이 사라진다");
    assert!(dir.join("out.xlsx").is_file());
    Ok(())
}

#[test]
fn golden_formula_cells_are_exported_as_values_and_imported_with_a_notice() -> TestResult {
    let regions = json!([{ "id": "t", "type": "table", "columns": [{ "name": "a", "unit": "mm" }, { "name": "b", "unit": "mm" }], "cells": [["1", "=2 mm * 3"], ["2", "=1 mm + 1 mm"]] }]);
    let (mut docs, id, dir) = open("formula", &regions)?;
    docs.table_to_xlsx(&id, "t", "f.xlsx", false)?;
    let book = xlsx::read(&fs::read(dir.join("f.xlsx"))?)?;
    let b: Vec<_> = book.sheets[0].cells.iter().filter(|c| c.col == 1 && c.row >= 2).map(|c| c.value.clone()).collect();
    assert_eq!(b, [xlsx::Value::Number(6.0), xlsx::Value::Number(2.0)], "식 칸은 계산값으로 나간다");
    // 수식 칸이 든 xlsx(저장된 결과값 없음)를 가져오면 값으로 들어오고 수를 알린다.
    let sheet = pad_core::regions::sheet::Spec { fields: vec![("cells".into(), r#"{"A1":"x","A2":"3","B2":"=A2*2"}"#.into())] };
    fs::write(dir.join("g.xlsx"), xlsx::write_sheet(&sheet)?)?;
    let update = docs.xlsx_to_table(&id, "g.xlsx", None, None)?;
    assert_eq!(update["notice"], "수식 칸 1개는 값으로 가져옴", "{update}");
    Ok(())
}

#[test]
fn edge_paths_outside_the_document_folder_are_refused() -> TestResult {
    let (mut docs, id, dir) = open("outside", &plain_table())?;
    let parent = dir.parent().ok_or("부모")?.to_path_buf();
    fs::write(parent.join("x.xlsx"), xlsx::write_table(&table::Spec::default(), &[])?)?;
    for bad in ["../x.xlsx", "/tmp/x.xlsx", "C:/x.xlsx", "x.xlsx:s", "a.odpad", "nope.xlsx"] {
        assert!(docs.xlsx_to_table(&id, bad, None, None).is_err(), "가져오기 {bad}");
    }
    let before = fs::read_dir(&parent)?.count();
    for bad in ["../w.xlsx", "/tmp/orca-p6-w.xlsx", "C:/w.xlsx", "w.xlsx:s", "a.odpad", "w.csv", "sub/w.xlsx"] {
        assert!(docs.table_to_xlsx(&id, "t", bad, true).is_err(), "내보내기 {bad}");
    }
    assert!(!parent.join("w.xlsx").exists() && !std::path::Path::new("/tmp/orca-p6-w.xlsx").exists());
    assert_eq!(fs::read_dir(&parent)?.count(), before);
    assert!(docs.table_to_xlsx(&id, "nope", "w.xlsx", false).is_err(), "없는 영역");
    Ok(())
}

#[test]
fn golden_existing_file_is_replaced_only_when_overwrite_is_true() -> TestResult {
    let (mut docs, id, dir) = open("overwrite", &plain_table())?;
    fs::write(dir.join("keep.xlsx"), b"keep me")?;
    let err = docs.table_to_xlsx(&id, "t", "keep.xlsx", false).err().ok_or("거절돼야 함")?;
    assert!(err.starts_with("파일이 이미 있습니다: "), "{err}");
    assert_eq!(fs::read(dir.join("keep.xlsx"))?, b"keep me", "거절은 내용을 바꾸지 않는다");
    let out = docs.table_to_xlsx(&id, "t", "keep.xlsx", true)?;
    assert_eq!(out["replaced"], true, "{out}");
    assert!(xlsx::read(&fs::read(dir.join("keep.xlsx"))?).is_ok());
    // 대화상자가 주는 절대 경로는 문서 폴더 아래일 때만 받는다(같은 검사를 지난다).
    let abs = fs::canonicalize(&dir)?.join("abs.xlsx");
    docs.table_to_xlsx(&id, "t", abs.to_str().ok_or("경로")?, false)?;
    assert!(abs.is_file());
    assert!(docs.xlsx_to_table(&id, abs.to_str().ok_or("경로")?, None, None).is_ok());
    Ok(())
}

#[test]
fn edge_sheet_choice_and_missing_sheet() -> TestResult {
    let (mut docs, id, dir) = open("sheet", &plain_table())?;
    docs.table_to_xlsx(&id, "t", "s.xlsx", false)?;
    let book = xlsx::read(&fs::read(dir.join("s.xlsx"))?)?;
    let name = book.sheets[0].name.clone();
    assert!(docs.xlsx_to_table(&id, "s.xlsx", Some(&name), None).is_ok());
    let err = docs.xlsx_to_table(&id, "s.xlsx", Some("없는 시트"), None).err().ok_or("거절돼야 함")?;
    assert!(err.contains("없는 시트"), "{err}");
    Ok(())
}

#[test]
fn regression_stale_table_is_refused_without_touching_files() -> TestResult {
    let (mut docs, id, dir) = open("stale", &plain_table())?;
    docs.calc_set_auto(&id, false)?;
    docs.apply(&id, &json!({ "op": "kind", "kind": "table", "region": "t", "spec": { "columns": [{ "name": "길이", "unit": "mm" }, { "name": "힘" }], "cells": [["=2+2", "2"]] } }))?;
    assert_eq!(docs.calc_state(&id)?["stale"], true);
    let err = docs.table_to_xlsx(&id, "t", "s.xlsx", false).err().ok_or("계산하지 않은 표는 거절돼야 함")?;
    assert!(err.contains("계산하지 않은 편집이 있습니다"), "{err}");
    assert!(!dir.join("s.xlsx").exists(), "거절은 파일을 만들지 않는다");
    docs.calc_now(&id, false)?;
    docs.table_to_xlsx(&id, "t", "s.xlsx", false)?;
    assert!(dir.join("s.xlsx").is_file(), "계산한 뒤에는 내보내진다");
    Ok(())
}

#[cfg(unix)]
#[test]
fn regression_absolute_path_to_a_file_link_is_refused_like_a_relative_one() -> TestResult {
    let (mut docs, id, dir) = open("link", &plain_table())?;
    fs::write(dir.join("real.xlsx"), b"keep me")?;
    std::os::unix::fs::symlink(dir.join("real.xlsx"), dir.join("alias.xlsx"))?;
    let abs = fs::canonicalize(&dir)?.join("alias.xlsx");
    let abs = abs.to_str().ok_or("경로")?;
    assert!(docs.table_to_xlsx(&id, "t", "alias.xlsx", true).is_err(), "상대 경로는 링크를 거절");
    assert!(docs.table_to_xlsx(&id, "t", abs, true).is_err(), "절대 경로도 같다");
    assert_eq!(fs::read(dir.join("real.xlsx"))?, b"keep me", "원본은 안 바뀐다");
    Ok(())
}
