//! 바깥 변경 확인의 경합 시험(R0568 결함 찾기 1회차 1·2번): 열기·저장·교체 직전 틈에 바깥이 파일을 바꿔도 정상 기준으로 삼거나 덮지 않는다.
use super::{CHANGED_ON_DISK, Docs, HOOK};
use std::{fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn dir(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let d = std::env::temp_dir().join(format!("pad-app-exthook-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    Ok(d)
}

/// 새 문서를 저장해 두고 그 경로를 돌려준다.
fn saved_file(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let a = dir(name)?.join("a.odpad");
    let mut maker = Docs::default();
    let id = maker.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    maker.save_as(&id, &a)?;
    Ok(a)
}

/// 바깥이 같은 파일을 다른 내용으로 쓴다.
fn outside(path: &Path) {
    let text = fs::read_to_string(path).unwrap_or_default().replace("\"units_system\"", "\"x_outside\": 1, \"units_system\"");
    let _ = fs::write(path, text); // 실패하면 아래 단언이 알린다
}

fn with_hook(at: &'static str, f: impl Fn(&Path) + 'static) {
    HOOK.with(|h| *h.borrow_mut() = Some((at, Box::new(f))));
}

fn clear_hook() {
    HOOK.with(|h| *h.borrow_mut() = None);
}

/// 끝난 시험의 임시 폴더를 지운다(실패하면 남겨 조사한다).
fn cleanup(file: &Path) {
    if let Some(d) = file.parent() {
        let _ = fs::remove_dir_all(d);
    }
}

fn is_changed(r: Result<serde_json::Value, String>) -> bool {
    r.err().is_some_and(|e| e.starts_with(CHANGED_ON_DISK))
}

#[test]
fn regression_change_between_read_and_open_is_not_the_baseline() -> TestResult {
    let a = saved_file("open")?;
    let mut docs = Docs::default();
    with_hook("opened", outside); // 읽은 뒤(계산 중) 바깥이 바꿈
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    clear_hook();
    assert!(is_changed(docs.save(&id)), "읽은 내용과 다른 파일을 정상 기준으로 삼았다");
    cleanup(&a);
    Ok(())
}

#[test]
fn regression_change_after_write_is_not_the_baseline() -> TestResult {
    let a = saved_file("saved")?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    with_hook("saved", outside); // 쓴 뒤 뒤처리 사이에 바깥이 바꿈
    docs.save(&id)?;
    clear_hook();
    assert!(is_changed(docs.save(&id)), "쓴 내용과 다른 파일을 정상 기준으로 삼았다");
    cleanup(&a);
    Ok(())
}

#[test]
fn regression_change_just_before_replace_is_refused_and_kept() -> TestResult {
    let a = saved_file("commit")?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    with_hook("commit", outside); // 검사 뒤 교체 직전에 바깥이 바꿈
    let r = docs.save(&id);
    clear_hook();
    let kept = fs::read_to_string(&a)?;
    assert!(is_changed(r), "교체 직전 바깥 변경을 덮었다");
    assert!(kept.contains("x_outside"), "거절했으면 바깥 내용이 그대로여야 한다");
    cleanup(&a);
    Ok(())
}

/// 표 하나가 든 문서를 저장해 연다.
fn table_doc(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn std::error::Error>> {
    let text = serde_json::json!({"id": "d1", "meta": {"title": "표", "format_version": {"major": 1, "minor": 7}},
        "sections": [{"id": "s1", "kind": "flow", "children": [], "regions": [{"id": "t", "type": "table", "columns": [{"name": "a"}], "cells": [["1"]]}]}]})
    .to_string();
    let path = dir(name)?.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    Ok((docs, id, path))
}

#[test]
fn regression_xlsx_export_does_not_overwrite_a_file_changed_by_another_program_during_save() -> TestResult {
    let (mut docs, id, a) = table_doc("xlsx")?;
    let x = a.with_file_name("out.xlsx");
    fs::write(&x, b"old")?;
    with_hook("xlsx_commit", |p| {
        let _ = fs::write(p, b"outside edit made while exporting"); // 내보내는 도중 바깥(엑셀 등)이 같은 파일을 저장
    });
    let r = docs.table_to_xlsx(&id, "t", "out.xlsx", true);
    clear_hook();
    assert!(r.is_err(), "바깥이 바꾼 파일을 덮고도 성공으로 답했다: {r:?}");
    assert_eq!(fs::read(&x)?, b"outside edit made while exporting", "바깥 내용이 그대로여야 한다");
    let leftovers = fs::read_dir(x.parent().ok_or("부모")?)?.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
    assert_eq!(leftovers, 0, "임시 파일이 남았다");
    cleanup(&a);
    Ok(())
}
