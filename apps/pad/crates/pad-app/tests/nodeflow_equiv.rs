//! 노드 편집기 내장 노드: Rust 평가(`pad_core::nodeflow`)와 실제 엔진 보조의 `nodeflow` 도구가 같은 응답을 내는가(W7-2 P5-NF3 동치 시험).
//! 사례는 pad-core `tests/golden/nodeflow/cases.json`(01~10 이 계획서의 동치 10건, 11~ 은 오류 모양). 엔진: `PAD_ENGINE_DIR` — 없으면 건너뜀(골든은 pad-core 시험이 엔진 없이 돈다).
//! 엔진이 중력가속도 9.8 m/s²(`round`)를 다른 이름으로 알면 그 이름을 `PAD_ENGINE_G_ROUND` 로 준다.
//! `PAD_WRITE_GOLDEN=1` 이면 엔진 응답을 사례 파일에 `engine_reply`·`engine_tag` 로 굳힌다(엔진 판을 올렸을 때).
#![cfg(feature = "py-oracle")]
mod common;
use pad_core::{CachedSelector, SelectorEngine, nodeflow::{evaluate_project, evaluate_project_web}};
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

type TestResult = Result<(), Box<dyn StdError>>;

fn cases_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("pad-core").join("tests").join("golden").join("nodeflow").join("cases.json")
}

fn web_cases_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("pad-core").join("tests").join("golden").join("nodeflow").join("web_cases.json")
}

/// 숫자는 비트 단위, 객체는 키 순서까지 같은가.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(p), Some(q)) => p.to_bits() == q.to_bits(),
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((k1, v1), (k2, v2))| k1 == k2 && same(v1, v2)),
        _ => a == b,
    }
}

#[test]
fn golden_real_engine_and_rust_give_the_same_reply_for_every_case() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 엔진 동치 시험(골든은 pad-core nodeflow 시험이 엔진 없이 돈다)");
        return Ok(());
    };
    let log = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-nodeflow-equiv-log");
    fs::create_dir_all(&log)?;
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &log);
    let engine = CachedSelector::new(common::bound(&selector, &engine_dir));
    let mut file: Value = serde_json::from_str(&fs::read_to_string(cases_path())?)?;
    let write = std::env::var_os("PAD_WRITE_GOLDEN").is_some();
    let g_round = std::env::var("PAD_ENGINE_G_ROUND").unwrap_or_else(|_| "round".into());
    let manifest: Value = serde_json::from_str(&fs::read_to_string(engine_dir.join("manifest.json"))?)?;
    let tag = manifest["selector"]["tag"].as_str().ok_or("manifest 에 selector.tag 없음")?.to_owned();
    let commit = manifest["selector"]["commit"].as_str().ok_or("manifest 에 selector.commit 없음")?.to_owned();
    let mut bad = Vec::new();
    let mut checked = 0;
    for case in file["cases"].as_array_mut().ok_or("cases 없음")? {
        let name = case["name"].as_str().ok_or("name 없음")?.to_owned();
        let text = case["project"].as_str().ok_or("project 없음")?.to_owned();
        let for_engine = text.replace(r#""g": "round""#, &format!(r#""g": "{g_round}""#));
        let reply = engine.calc("nodeflow", &json!({ "project": for_engine }).to_string());
        let reply_text = reply.map_err(|e| format!("{name}: 엔진 호출 실패: {e}"))?;
        let engine_reply: Value = serde_json::from_str(&reply_text)?;
        let Some(rust) = evaluate_project(&text) else {
            bad.push(format!("{name}: Rust 가 엔진 몫으로 넘겼다"));
            continue;
        };
        if !same(&rust, &engine_reply) {
            bad.push(format!("{name}\n  Rust: {rust}\n  엔진: {engine_reply}"));
        }
        if let Some(stored) = case["engine_reply"].as_str().filter(|_| !write)
            && !same(&serde_json::from_str(stored)?, &engine_reply)
        {
            bad.push(format!("{name}: 굳힌 골든이 지금 엔진({tag})과 다르다 — PAD_WRITE_GOLDEN=1 로 다시 굳힌다"));
        }
        case["engine_reply"] = json!(reply_text);
        checked += 1;
    }
    selector.shutdown();
    if write {
        file["engine_tag"] = json!(tag);
        file["engine_commit"] = json!(commit);
        fs::write(cases_path(), serde_json::to_string_pretty(&file)? + "\n")?;
    }
    eprintln!("엔진 {tag}: 사례 {checked}건 대조{}", if write { ", 골든을 다시 썼다" } else { "" });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(checked >= 10, "동치 사례는 10건 이상({checked})");
    Ok(())
}

/// 웹 평가(M8-S4): 선정기 노드를 '웹 미지원' 으로 빼는 사례(`web_cases.json`) — 파이썬 엔진 응답과 Rust `evaluate_project_web` 이 같아야 한다.
/// `PAD_WRITE_GOLDEN=1` 이면 엔진 응답을 `engine_reply` 로 굳힌다(pad-core 시험이 엔진 없이 같은 파일을 읽는다).
#[test]
fn web_cases_real_engine_and_rust_give_the_same_reply() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 웹 평가 엔진 동치 시험(골든은 pad-core nodeflow 시험이 엔진 없이 돈다)");
        return Ok(());
    };
    let log = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-nodeflow-web-log");
    fs::create_dir_all(&log)?;
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &log);
    let engine = CachedSelector::new(common::bound(&selector, &engine_dir));
    let mut file: Value = serde_json::from_str(&fs::read_to_string(web_cases_path())?)?;
    let write = std::env::var_os("PAD_WRITE_GOLDEN").is_some();
    let manifest: Value = serde_json::from_str(&fs::read_to_string(engine_dir.join("manifest.json"))?)?;
    let commit = manifest["selector"]["commit"].as_str().ok_or("manifest 에 selector.commit 없음")?.to_owned();
    let mut bad = Vec::new();
    let mut checked = 0;
    for case in file["cases"].as_array_mut().ok_or("cases 없음")? {
        let name = case["name"].as_str().ok_or("name 없음")?.to_owned();
        let text = case["project"].as_str().ok_or("project 없음")?.to_owned();
        let reply_text = engine.calc("nodeflow", &json!({ "project": text }).to_string()).map_err(|e| format!("{name}: 엔진 호출 실패: {e}"))?;
        let engine_reply: Value = serde_json::from_str(&reply_text)?;
        let rust = evaluate_project_web(&text);
        if !same(&rust, &engine_reply) {
            bad.push(format!("{name}\n  Rust: {rust}\n  엔진: {engine_reply}"));
        }
        if let Some(stored) = case["engine_reply"].as_str().filter(|_| !write)
            && !same(&serde_json::from_str(stored)?, &engine_reply)
        {
            bad.push(format!("{name}: 굳힌 골든이 지금 엔진({commit})과 다르다 — PAD_WRITE_GOLDEN=1 로 다시 굳힌다"));
        }
        case["engine_reply"] = json!(reply_text);
        checked += 1;
    }
    selector.shutdown();
    if write {
        file["engine_commit"] = json!(commit);
        fs::write(web_cases_path(), serde_json::to_string_pretty(&file)? + "\n")?;
    }
    eprintln!("엔진 {commit}: 웹 사례 {checked}건 대조{}", if write { ", 골든을 다시 썼다" } else { "" });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(checked >= 20, "웹 동치 사례는 20건 이상({checked})");
    Ok(())
}
