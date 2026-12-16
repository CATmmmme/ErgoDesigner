//! 기호 연결 앱 쪽(W5-6 S6): 실제 SymPy 보조로 `->` 영역 풀이·이어 쓰기, 시간 초과 문구, 옆 파일(`.results.json`)의 묵은 값 흐림·인쇄 막음,
//! 보조 없음 안내, 문서를 닫을 때 보조 끄기. 파이썬 위치: 환경변수 `PAD_SYM_PYTHON`, 없으면 `py -3` 의 `sys.executable`(pad-sym 시험과 같다).
use pad_app::{Docs, SymHost};
use pad_sym::{Config, TIMEOUT_NOTE};
use serde_json::Value;
use std::{error::Error as StdError, fs, path::PathBuf, process::Command, sync::Arc, time::Duration};

type TestResult = Result<(), Box<dyn StdError>>;

fn python() -> PathBuf {
    if let Ok(p) = std::env::var("PAD_SYM_PYTHON") {
        return p.into();
    }
    let out = Command::new("py").args(["-3", "-c", "import sys;print(sys.executable)"]).output().unwrap_or_else(|e| panic!("py -3 실행 실패: {e}"));
    String::from_utf8_lossy(&out.stdout).trim().into()
}

fn host(timeout_ms: u64) -> Arc<SymHost> {
    Arc::new(SymHost::new(Some(Config {
        python: python(),
        script: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../py/sympy_sidecar.py"),
        timeout: Duration::from_millis(timeout_ms),
        cache_capacity: 100,
    })))
}

fn doc_json(regions: &[(&str, &str)]) -> String {
    let regions: Vec<Value> = regions.iter().map(|(id, src)| serde_json::json!({ "id": id, "type": "math", "calc_on": true, "source": src })).collect();
    serde_json::json!({
        "id": "d1",
        "meta": { "title": "기호", "format_version": { "major": 1, "minor": 1 }, "units_system": "SI" },
        "sections": [{ "id": "s1", "kind": "flow", "regions": regions, "children": [] }]
    })
    .to_string()
}

fn work_dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-sym-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    Ok(d)
}

fn opened(dir: &std::path::Path, host: Arc<SymHost>, regions: &[(&str, &str)]) -> Result<(Docs, String, PathBuf, Value), Box<dyn StdError>> {
    let path = dir.join("a.odpad");
    if !path.exists() {
        fs::write(&path, doc_json(regions))?;
    }
    let mut docs = Docs::default();
    docs.set_data_dir(dir.join("data"));
    docs.set_symbolic(host)?;
    let summary = docs.open(&path)?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path, summary))
}

#[test]
fn golden_solutions_continue_into_numeric_and_close_stops_helper() -> TestResult {
    // x² = a+1, a := 3 → x = ±2 (손 계산), 두 근의 곱 = −4. 해 목록이 수치 계산에 이어진다.
    let host = host(60_000);
    let dir = work_dir("solve")?;
    let regions = [("r1", "a := 3"), ("r2", "s := x^2 == a + 1 -> solve, x"), ("r3", "p := s[0] * s[1]")];
    let (mut docs, id, _, summary) = opened(&dir, host.clone(), &regions)?;
    assert!(summary["results"]["r3"]["text"].as_str().is_some_and(|t| t.starts_with("-4")), "{}", summary["results"]);
    assert!(host.pid().is_some(), "처음 필요할 때 보조를 띄웠다");
    docs.close(&id)?;
    assert_eq!(host.pid(), None, "마지막 문서를 닫으면 보조도 꺼진다");
    Ok(())
}

#[test]
fn regression_timeout_reports_guidance_and_kills_helper() -> TestResult {
    // (x+y+z)^250 의 전개는 이 PC 에서 8 s 걸렸다(3 s 제한보다 길다).
    let host = host(3_000);
    let dir = work_dir("timeout")?;
    let (_docs, _id, _, summary) = opened(&dir, host.clone(), &[("r1", "(x + y + z)^250 -> expand")])?;
    assert_eq!(summary["results"]["r1"]["code"], "timeout", "{}", summary["results"]);
    assert_eq!(summary["results"]["r1"]["error"], TIMEOUT_NOTE);
    assert_eq!(host.pid(), None, "시간 초과면 프로세스 트리를 끈다");
    Ok(())
}

#[test]
fn regression_side_file_opens_stale_blocks_print_until_recalculated() -> TestResult {
    let dir = work_dir("stale")?;
    let regions = [("r1", "(x + 1)^3 -> expand")];
    // 1) 풀고 저장 → 옆 파일.
    let first = host(60_000);
    let (mut docs, id, path, summary) = opened(&dir, first, &regions)?;
    assert!(summary["results"]["r1"]["text"].as_str().is_some_and(|t| t.contains("x^3")), "{}", summary["results"]);
    assert!(summary["results"]["r1"].get("stale").is_none());
    docs.save(&id)?;
    let side = pad_app::results_path(&path);
    assert!(side.is_file(), "{} 가 저장 때 만들어진다", side.display());
    drop(docs);
    // 2) 새 앱처럼 다시 열기 → 옆 파일 값이 묵은 값(stale)으로, 보조는 아직 안 뜸. 인쇄는 막힌다.
    let second = host(60_000);
    let (mut docs, id, _, summary) = opened(&dir, second.clone(), &regions)?;
    assert_eq!(summary["results"]["r1"]["stale"], true, "{}", summary["results"]);
    assert!(summary["results"]["r1"]["text"].as_str().is_some_and(|t| t.contains("x^3")));
    assert_eq!(second.pid(), None, "묵은 값을 보여 주는 동안 보조를 띄우지 않는다");
    let blocked = docs.print_snapshot(&id).err().ok_or("묵은 값이 있는데 인쇄가 막히지 않음")?;
    assert!(blocked.contains("검증되지 않았"), "{blocked}");
    // 3) 전체 다시 계산(F5) → 보조에 다시 물어 확정, 흐림 해제, 인쇄 가능.
    let now = docs.calc_now(&id, true)?;
    assert!(now["results"]["r1"].get("stale").is_none_or(Value::is_null) || now["results"]["r1"]["stale"] != true, "{now}");
    let again = docs.summary_of(&id)?;
    assert!(again["results"]["r1"].get("stale").is_none(), "{}", again["results"]);
    assert!(second.pid().is_some());
    docs.print_snapshot(&id)?;
    Ok(())
}

#[test]
fn edge_missing_helper_is_unsupported_with_install_guidance() -> TestResult {
    let dir = work_dir("missing")?;
    let (_docs, _id, _, summary) = opened(&dir, Arc::new(SymHost::new(None)), &[("r1", "x^2 -> expand")])?;
    assert_eq!(summary["results"]["r1"]["code"], "unsupported", "{}", summary["results"]);
    assert_eq!(summary["results"]["r1"]["error"], pad_core::NO_ENGINE);
    Ok(())
}

/// 저장해 옆 파일을 만든 뒤 그 경로를 돌려준다.
fn saved_side(dir: &std::path::Path, regions: &[(&str, &str)]) -> Result<PathBuf, Box<dyn StdError>> {
    let (mut docs, id, path, _) = opened(dir, host(60_000), regions)?;
    docs.save(&id)?;
    Ok(pad_app::results_path(&path))
}

fn side_entries(side: &std::path::Path) -> Result<serde_json::Map<String, Value>, Box<dyn StdError>> {
    let v: Value = serde_json::from_str(&fs::read_to_string(side)?)?;
    Ok(v["entries"].as_object().ok_or("entries 없음")?.clone())
}

#[cfg(windows)] // 링크·접합을 윈도 API 로 만든다 — 그 밖의 OS 에서는 컴파일에서 뺀다
#[test]
fn regression_save_does_not_follow_linked_side_file() -> TestResult {
    // 옆 파일 자리에 링크를 심어 두면 저장이 링크 너머 원본을 덮어쓰던 결함(Codex pad-s6 1 ①).
    let dir = work_dir("link")?;
    let victim = dir.join("victim.txt");
    fs::write(&victim, "원본")?;
    let side = pad_app::results_path(&dir.join("a.odpad"));
    // 기호 링크는 권한이 필요하다 — 안 되면 권한이 필요 없는 디렉터리 접합(junction, 같은 재분석 지점 계열)으로 대신한다.
    let junction = std::os::windows::fs::symlink_file(&victim, &side).is_err();
    let guarded = dir.join("guarded");
    if junction {
        fs::create_dir(&guarded)?;
        let made = Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(side.to_string_lossy().replace('/', "\\")).arg(guarded.to_string_lossy().replace('/', "\\")).output()?;
        assert!(made.status.success(), "접합 만들기 실패: {}", String::from_utf8_lossy(&made.stderr));
    }
    let (mut docs, id, _, _) = opened(&dir, host(60_000), &[("r1", "(x + 1)^3 -> expand")])?;
    let _ = docs.save(&id); // 경고만 낼 뿐 문서 저장 자체는 막지 않는다
    assert_eq!(fs::read_to_string(&victim)?, "원본", "링크 너머 원본은 그대로");
    assert_eq!(fs::read_dir(&guarded).map_or(0, Iterator::count), 0, "접합 너머에도 아무것도 안 쓴다");
    assert!(fs::symlink_metadata(&side)?.file_type().is_symlink() || junction, "링크도 그대로");
    if junction {
        fs::remove_dir(&side)?; // 접합만 뗀다(대상은 건드리지 않는다)
    }
    Ok(())
}

#[test]
fn regression_side_file_keeps_only_this_documents_entries() -> TestResult {
    // 앱 전체 캐시가 아니라 이 문서가 물은 것만 쓴다 — 다른(닫은) 문서의 값이 새지 않는다(② ).
    let dir = work_dir("per-doc")?;
    let other = dir.join("b.odpad");
    fs::write(&other, doc_json(&[("r1", "(x + 2)^3 -> expand")]))?;
    let host = host(60_000);
    let (mut docs, id, path, _) = opened(&dir, host, &[("r1", "(x + 1)^3 -> expand")])?;
    let other_id = docs.open(&other)?["id"].as_str().ok_or("id 없음")?.to_owned();
    docs.close(&other_id)?;
    docs.save(&id)?;
    let entries = side_entries(&pad_app::results_path(&path))?;
    assert_eq!(entries.len(), 1, "{entries:?}");
    Ok(())
}

#[test]
fn edge_tampered_dim_is_dropped_without_panic() -> TestResult {
    // 차원 지수 [-2147483648,-1] 은 Ratio::new 에서 패닉이던 결함(④). 그 항목만 버려지고 문서는 열린다.
    let dir = work_dir("tamper")?;
    let side = saved_side(&dir, &[("r1", "(x + 1)^3 -> expand")])?;
    let mut file: Value = serde_json::from_str(&fs::read_to_string(&side)?)?;
    if let Some(entries) = file["entries"].as_object_mut() {
        for v in entries.values_mut() {
            v["dim"] = Value::Array(vec![serde_json::json!([-2147483648i64, -1]); 8]);
        }
    }
    fs::write(&side, file.to_string())?;
    let (_docs, _id, _, summary) = opened(&dir, Arc::new(SymHost::new(None)), &[("r1", "(x + 1)^3 -> expand")])?;
    assert_eq!(summary["results"]["r1"]["code"], "unsupported", "조작된 항목은 묵은 값으로도 안 올라온다: {}", summary["results"]);
    Ok(())
}

#[test]
fn regression_write_results_is_atomic_and_keeps_old_on_failure() -> TestResult {
    // 임시 파일 → sync → rename: 새 쓰기가 못 끝나면 이전 결과가 남고, 끝나면 임시 파일이 없다(⑤).
    let dir = work_dir("atomic")?;
    let doc = dir.join("a.odpad");
    let side = pad_app::results_path(&doc);
    fs::write(&side, "이전")?;
    let temps: Vec<PathBuf> = (0..16).map(|n| temp_of(&side, n)).collect();
    for t in &temps {
        fs::create_dir(t)?; // 임시 파일 자리를 모두 막아 쓰기를 실패시킨다
    }
    assert!(pad_app::write_results(&doc, &serde_json::json!({ "n": 1 })).is_err());
    assert_eq!(fs::read_to_string(&side)?, "이전", "실패해도 이전 결과가 남는다");
    for t in &temps {
        fs::remove_dir(t)?;
    }
    pad_app::write_results(&doc, &serde_json::json!({ "n": 2 }))?;
    assert_eq!(fs::read_to_string(&side)?, r#"{"n":2}"#);
    assert!(temps.iter().all(|t| !t.exists()), "임시 파일이 남지 않는다");
    Ok(())
}

/// write_results 가 쓰는 임시 파일 이름(`<옆 파일>.<pid>.<순번>.tmp`).
fn temp_of(side: &std::path::Path, n: u32) -> PathBuf {
    let mut name = side.to_path_buf().into_os_string();
    name.push(format!(".{}.{n}.tmp", std::process::id()));
    PathBuf::from(name)
}

#[test]
fn regression_write_results_never_deletes_a_foreign_temp_file() -> TestResult {
    // 고정 임시 이름이 이미 있으면 소유 확인 없이 지우던 결함(Codex pad-s6 2 ①): 남의 파일은 두고 다음 번호를 쓴다.
    let dir = work_dir("foreign-tmp")?;
    let doc = dir.join("a.odpad");
    let side = pad_app::results_path(&doc);
    let mut legacy = side.clone().into_os_string();
    legacy.push(".tmp");
    let (legacy, taken) = (PathBuf::from(legacy), temp_of(&side, 0));
    fs::write(&legacy, "남의 것")?;
    fs::write(&taken, "남의 것 2")?;
    pad_app::write_results(&doc, &serde_json::json!({ "n": 3 }))?;
    assert_eq!(fs::read_to_string(&side)?, r#"{"n":3}"#);
    assert_eq!(fs::read_to_string(&legacy)?, "남의 것");
    assert_eq!(fs::read_to_string(&taken)?, "남의 것 2");
    assert!(!temp_of(&side, 1).exists(), "내가 만든 임시만 정리된다");
    Ok(())
}

#[test]
fn regression_write_results_refuses_over_the_byte_cap_and_keeps_old() -> TestResult {
    // 읽기는 16 MiB 를 넘으면 버리는데 쓰기는 한도가 없던 결함(Codex pad-s6 2 ②): 쓰기도 같은 상한을 지키고 이전 결과를 남긴다.
    let dir = work_dir("cap")?;
    let doc = dir.join("a.odpad");
    let side = pad_app::results_path(&doc);
    fs::write(&side, "이전")?;
    let big = serde_json::json!({ "x": "a".repeat((16 << 20) + 1) });
    let err = pad_app::write_results(&doc, &big).err().ok_or("상한을 넘었는데 쓰기가 통과함")?;
    assert!(err.contains("상한"), "{err}");
    assert_eq!(fs::read_to_string(&side)?, "이전");
    Ok(())
}
