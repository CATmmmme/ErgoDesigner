//! R-pad-cliunit 3차: 화면 영역 보기의 `reads` — 수식이 아닌 영역(표·검증·그래프)은 문서가 정의한 이름이면 단위 이름과 같아도(`F` 패럿) 변수라서 남고, 정의가 없는 단위 이름(`N`)은 빠진다(엔진 kind·block 판정과 같은 규칙).
//! 수식 영역은 기준 커밋(15ffb06) 방식 — 단위 표만 본다(엔진은 위치·범위까지 봐서 보이지 않는 정의를 변수로 치지 않는다).
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const DOC: &str = r#"{"id":"d1","meta":{"title":"t","format_version":{"major":1,"minor":7},"units_system":"SI"},
"sections":[{"id":"s1","name":"본문","kind":"flow","regions":[
 {"id":"r1","type":"math","calc_on":true,"source":"F := 3 N"},
 {"id":"r2","type":"math","calc_on":true,"source":"G := F * 2 + 1 N"},
 {"id":"r3","type":"table"},{"id":"r4","type":"verify"},{"id":"r5","type":"plot"}],"children":[]}]}"#;

fn region<'a>(summary: &'a Value, id: &str) -> Result<&'a Value, Box<dyn StdError>> {
    summary["regions"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == id)).ok_or_else(|| format!("영역 {id} 없음").into())
}

fn names(v: &Value, key: &str) -> Vec<String> {
    v[key].as_array().map_or_else(Vec::new, |a| a.iter().filter_map(|n| n.as_str().map(str::to_owned)).collect())
}

#[test]
fn regression_reads_keep_defined_names_that_equal_unit_names() -> TestResult {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("reads-unit-name");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let a = d.join("a.odpad");
    pad_file::write(&a, &pad_file::from_str(DOC)?.0)?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &json!({"op": "kind", "kind": "table", "region": "r3", "spec": {"columns": [{"name": "T", "unit": "mm"}], "cells": [["=F/(2 N)"], ["=3 mm"]]}}))?;
    docs.apply(&id, &json!({"op": "kind", "kind": "verify", "region": "r4", "spec": {"target": "F / (2 mm)", "reference": "1 N/mm", "tol": "2 N/mm", "tol_source": "표 3"}}))?;
    docs.apply(&id, &json!({"op": "kind", "kind": "plot", "region": "r5", "spec": {"kind": "xy", "traces": [{"x": "F*1 mm", "y": "2*F/(1 N)"}]}}))?;
    let summary = docs.summary_of(&id)?;
    for rid in ["r3", "r4", "r5"] {
        let reads = names(region(&summary, rid)?, "reads");
        assert!(reads.iter().any(|n| n == "F"), "{rid} reads 에 정의된 변수 F: {reads:?}");
        assert!(reads.iter().all(|n| n != "N" && n != "mm"), "{rid} reads 에 단위 이름: {reads:?}");
    }
    assert_eq!(names(region(&summary, "r1")?, "defines"), ["F"]);
    // 정의가 사라지면 F 는 다시 단위(패럿)라 reads 에서 빠진다 — 문서가 바뀌면 화면 보기도 따라 바뀐다.
    docs.apply(&id, &json!({"op": "set_source", "region": "r1", "source": "k := 3 N"}))?;
    let summary = docs.summary_of(&id)?;
    assert!(!names(region(&summary, "r3")?, "reads").iter().any(|n| n == "F"), "정의가 사라지면 단위");
    Ok(())
}

/// Codex 1회차 1번: `L := 2 m` 다음 `m := 3 kg` — 엔진은 첫 줄의 `m` 을 미터로 계산하므로 첫 줄 수식 reads 에 변수 `m` 이 없어야 한다.
#[test]
fn regression_math_reads_ignore_later_definition_of_unit_name() -> TestResult {
    const LATER: &str = r#"{"id":"d2","meta":{"title":"t","format_version":{"major":1,"minor":7},"units_system":"SI"},
"sections":[{"id":"s1","name":"본문","kind":"flow","regions":[
 {"id":"r1","type":"math","calc_on":true,"source":"L := 2 m"},
 {"id":"r2","type":"math","calc_on":true,"source":"m := 3 kg"}],"children":[]}]}"#;
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("reads-unit-name-later");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let a = d.join("a.odpad");
    pad_file::write(&a, &pad_file::from_str(LATER)?.0)?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    let summary = docs.summary_of(&id)?;
    let reads = names(region(&summary, "r1")?, "reads");
    assert!(reads.iter().all(|n| n != "m"), "r1 reads 에 뒤에 정의된 m: {reads:?}");
    Ok(())
}
