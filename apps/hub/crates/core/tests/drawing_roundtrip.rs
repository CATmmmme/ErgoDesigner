//! 도면 복사·검색 — 파이썬 원본과 같은 입력으로 돌려 결과를 맞춰 보는 시험(원본 폴더·파이썬이 있어야 하므로 평소에는 건너뛴다 — `#[ignore]`).
//!
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일(openpyxl 필요)):
//!   cargo test -p drawbom-core --test drawing_roundtrip -- --ignored --nocapture
//! 값은 모두 지어낸 것이다(tests/fixtures/drawing_path/make_fixtures.py 가 만든 폴더·엑셀).
//!
//! 또 하나의 시험 `run_case`(`DRAWBOM_CASE`·`DRAWBOM_WORK` 환경변수)는 파이썬 시험 도구(run_py_process.py)가 같은 사례를 Rust 로 돌릴 때 부른다.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use drawbom_core::tools::drawing_index::inventory::InvEnv;
use drawbom_core::tools::drawing_path as dp;
use drawbom_core::tools::drawing_path::process;
use serde_json::{json, Value};

mod python_common;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/drawing_path")
}

fn fix(v: &Value, work: &Path) -> Value {
    match v {
        Value::String(s) if s.starts_with("@/") => Value::String(work.join(&s[2..]).to_string_lossy().into_owned()),
        Value::Array(a) => Value::Array(a.iter().map(|x| fix(x, work)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), fix(x, work))).collect()),
        other => other.clone(),
    }
}

/// 사례 하나를 Rust 로 돌려 `rs_result.json` 에 남긴다
fn run(case_path: &Path, work: &Path) {
    std::env::set_var("ERGOHUB_USER_DIR", work.join("_user_rs"));
    let case = fix(&serde_json::from_slice::<Value>(&std::fs::read(case_path).unwrap()).unwrap(), work);
    let mut logs: Vec<String> = Vec::new();
    let stop = Arc::new(AtomicBool::new(false));
    let env = InvEnv::default();
    let result: Value = match case["op"].as_str().unwrap() {
        "process" => {
            let cfg = dp::process_cfg(&case["cfg"]);
            let r = process::process(&cfg, &mut |m| logs.push(m.to_string()), &stop, &mut |_, _| {}, &env).expect("process");
            serde_json::to_value(r).unwrap()
        }
        "distribute" => {
            let classify = case.get("classify").cloned().unwrap_or(json!({}));
            let cfg = dp::distribute_cfg(&case["cfg"], &classify, Some(case.get("date_dir").and_then(|v| v.as_str()).unwrap_or("")), case.get("dup").and_then(|v| v.as_str()), None);
            let mapping = dp::class_map_of(&json!({"class_map": case["mapping"]}));
            let r = process::distribute(&cfg, &mapping, &mut |m| logs.push(m.to_string()), &stop, &mut |_, _| {}, &env).expect("distribute");
            serde_json::to_value(r).unwrap()
        }
        "read_classes" => {
            let classify = case.get("classify").cloned().unwrap_or(json!({}));
            let cfg = dp::distribute_cfg(&case["cfg"], &classify, Some(""), None, None);
            let r = process::read_classes(&cfg).expect("read_classes");
            Value::Object(r.into_iter().map(|(k, v)| (k, json!(v))).collect())
        }
        o => panic!("op? {o}"),
    };
    std::fs::write(work.join("rs_result.json"), serde_json::to_vec_pretty(&json!({"result": result, "log": logs})).unwrap()).unwrap();
}

#[test]
#[ignore = "파이썬 시험 도구가 부를 때만(DRAWBOM_CASE·DRAWBOM_WORK)"]
fn run_case() {
    let (Ok(case), Ok(work)) = (std::env::var("DRAWBOM_CASE"), std::env::var("DRAWBOM_WORK")) else { return };
    run(Path::new(&case), Path::new(&work));
}

fn python(py: &str, args: &[&str]) -> String {
    let out = Command::new(py).env("PYTHONIOENCODING", "utf-8").args(args).output().expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}\n{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    String::from_utf8(out.stdout).unwrap()
}

/// 한 사례를 원본·Rust 양쪽에 각자 복사본에서 돌리고 엑셀·결과를 비교한다(compare_xlsx.py). 같으면 비교 도구가 빈 목록을 낸다.
fn both(name: &str, case: &Value, steps: &[(&str, Value)]) -> String {
    both_mode(name, case, steps, "")
}

/// `mode` "excel" = 엑셀이 저장한 모양(공유 문자열·접두어 속성·확장 목록·계산 결과 캐시)으로 바꾼 시험 자료
fn both_mode(name: &str, case: &Value, steps: &[(&str, Value)], mode: &str) -> String {
    let (refdir, py) = python_common::original();
    let fx = fixture_dir();
    let root = tempfile::tempdir().unwrap();
    let make = |side: &str| -> PathBuf {
        let w = root.path().join(side);
        std::fs::create_dir_all(&w).unwrap();
        python(&py, &[fx.join("make_fixtures.py").to_str().unwrap(), w.to_str().unwrap(), mode]);
        w
    };
    let (wp, wr) = (make("py"), make("rs"));
    let mut cases = vec![("", case.clone())];
    cases.extend(steps.iter().map(|(n, c)| (*n, c.clone())));
    for (i, (_, c)) in cases.iter().enumerate() {
        for (side, w) in [("py", &wp), ("rs", &wr)] {
            let cp = w.join(format!("case{i}.json"));
            std::fs::write(&cp, serde_json::to_vec(c).unwrap()).unwrap();
            if side == "py" {
                python(&py, &[fx.join("run_py_process.py").to_str().unwrap(), &refdir, w.to_str().unwrap(), cp.to_str().unwrap()]);
            } else {
                run(&cp, w);
            }
            std::fs::rename(w.join(format!("{}_result.json", side)), w.join(format!("{side}_result{i}.json"))).unwrap();
            if side == "rs" {
                let r: Value = serde_json::from_slice(&std::fs::read(w.join(format!("rs_result{i}.json"))).unwrap()).unwrap();
                println!("  [{name} #{i}] Rust 결과: {}", r["result"]);
            }
        }
    }
    let report = python(&py, &[fx.join("compare_xlsx.py").to_str().unwrap(), wp.to_str().unwrap(), wr.to_str().unwrap(), name]);
    println!("== {name}\n{report}");
    report
}

fn proc_case(over: Value) -> Value {
    let mut cfg = json!({"excel": "@/list.xlsx", "dirs": ["@/tree/루트1", "@/tree/루트2"], "recursive": true, "exts": ".pdf, .dwg", "header_text": "도면번호", "source_col": "E",
        "write_col": "K", "status_col": "", "path_type": "file", "hyperlink": true, "strip_paren": true, "do_copy": true, "copy_dir": "도면파일", "dup_action": "keep_first",
        "copy_all": false, "excl_kws": "폐기", "excl_mode": "search"});
    for (k, v) in over.as_object().unwrap() {
        cfg[k] = v.clone();
    }
    json!({"op": "process", "cfg": cfg})
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn process_matches_python_original() {
    let r = both("기본", &proc_case(json!({})), &[]);
    assert!(r.contains("차이 없음"), "{r}");
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn process_variants_match_python_original() {
    let variants = [
        ("복사 끔·폴더 경로·하이퍼링크 끔", proc_case(json!({"do_copy": false, "path_type": "folder", "hyperlink": false}))),
        ("모두 복사·이름 바꿔 보관·상태 열 지정", proc_case(json!({"copy_all": true, "dup_action": "rename", "status_col": "L"}))),
        ("복사만 제외·덮어쓰기", proc_case(json!({"excl_mode": "copy", "overwrite_excel": true, "dup_action": "overwrite"}))),
        ("머리글 자동·시트 지정", proc_case(json!({"source_col": "", "sheet": "도면목록"}))),
    ];
    for (n, c) in variants {
        let r = both(n, &c, &[]);
        assert!(r.contains("차이 없음"), "{n}: {r}");
    }
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn rerun_and_distribute_match_python_original() {
    // 1차(복사 모두) → 같은 파일을 덮어써 2차(줄 묶음·단계 열 다시 쓰기) → 분류 읽기 → 배포
    let first = proc_case(json!({"copy_all": true, "overwrite_excel": true}));
    let second = proc_case(json!({"copy_all": true, "overwrite_excel": true, "do_copy": true}));
    let classify = json!({"op": "read_classes", "cfg": {"excel": "@/list.xlsx", "source_col": "E", "write_col": "K", "header_text": "도면번호"}, "classify": {"class_col": "I", "path_col": "K"}});
    let dist = json!({"op": "distribute", "cfg": {"excel": "@/list.xlsx", "source_col": "E", "write_col": "K", "header_text": "도면번호"},
        "classify": {"work_dir": "@/도면파일", "class_col": "I", "path_col": "K"}, "mapping": {"가공": "@/배포/가공", "구매": "@/배포/구매"}, "date_dir": "T1", "dup": "overwrite"});
    let r = both("재실행·배포", &first, &[("2차", second), ("분류", classify), ("배포", dist)]);
    assert!(r.contains("차이 없음"), "{r}");
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn excel_style_file_matches_python_original() {
    // 공유 문자열·x14ac 접두어 속성·확장 목록·계산 결과 캐시가 있는 파일(엑셀이 저장한 모양에 가깝다)
    let first = proc_case(json!({"copy_all": true, "overwrite_excel": true}));
    let second = proc_case(json!({"copy_all": true, "overwrite_excel": true}));
    let r = both_mode("엑셀 모양 파일", &first, &[("2차", second)], "excel");
    assert!(r.contains("차이 없음"), "{r}");
}
