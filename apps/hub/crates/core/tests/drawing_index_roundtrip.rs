//! 도면 검색 — 파이썬 원본과 같은 폴더 트리에서 색인을 만들어 맞춰 보는 시험(원본 폴더·파이썬이 있어야 하므로 평소에는 건너뛴다 — `#[ignore]`).
//!
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일):
//!   cargo test -p drawbom-core --test drawing_index_roundtrip -- --ignored --nocapture
//! 트리는 tests/fixtures/drawing_index/make_tree.py 가 지어낸 것(회사 자료·실제 이름 없음). 큰 트리 비교는 제품 폴더 수 4000·20000 두 번(`DRAWBOM_BIG_N` 로 하나만 고를 수 있다).
//! 비교 도구(run_py_scan.py)는 리눅스에서 윈도 경로 규칙(ntpath) 대신 posix 로 돌린다 — Rust 는 `/` 로 시작하는 경로에 같은 규칙을 쓴다.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use drawbom_core::tools::drawing_index::search as ds;
use drawbom_core::tools::drawing_index::rules_from_value;
use serde_json::{json, Map, Value};

mod python_common;

fn refdir() -> String {
    python_common::original().0
}

fn py() -> String {
    python_common::original().1
}

fn fx(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/drawing_index").join(name)
}

fn python(args: &[&str]) -> String {
    let out = Command::new(py()).env("PYTHONIOENCODING", "utf-8").args(args).output().expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}\n{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    String::from_utf8(out.stdout).unwrap()
}

fn make_tree(out: &Path, n: usize) -> String {
    python(&[fx("make_tree.py").to_str().unwrap(), out.to_str().unwrap(), &n.to_string()]).trim().to_string()
}

fn read(p: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

fn rules() -> drawbom_core::tools::drawing_index::Rules {
    rules_from_value(&json!({"exclude_classes": ["폐기"], "exclude_keywords": ["old"]}))
}

/// Rust 로 훑어 색인 파일을 쓴다. (색인, 저장까지 걸린 초, 훑기만 걸린 초)
fn rust_scan(root: &str, file: &Path) -> (ds::Index, f64, f64) {
    let t0 = std::time::Instant::now();
    let r = ds::scan(&[root.to_string()], &rules(), None, None::<&AtomicBool>, None, &|_: &str| (true, String::new()), true, Some(file)).unwrap();
    (r.index.unwrap(), t0.elapsed().as_secs_f64(), r.elapsed)
}

/// 시간·걸린 시간은 실행마다 달라 비교에서 뺀다
fn strip(mut v: Value) -> Value {
    let o = v.as_object_mut().unwrap();
    o.shift_remove("created_at");
    o.shift_remove("elapsed");
    o.shift_remove("row_times"); // 수정 시각은 파이썬 판에 없는 칸
    o.shift_remove("dwg_times");
    v
}

fn rust_searches(idx: &ds::Index) -> Map<String, Value> {
    let mut out = Map::new();
    for q in ["가나", "bracket", "ㅂㄹㅋ", "업체:다라", "경로:판재 브라켓", "mk%1", "mk 0", "상사 브라켓", "없는말", "ABC", "핀-0", "old", "폐기"] {
        for dwg in [false, true] {
            let view = if dwg { idx.dwg() } else { idx };
            let r = ds::search(Some(view), q, "", 5000);
            out.insert(format!("{q}|{}", if dwg { "dwg" } else { "row" }), Value::Array(r.hits.iter().map(|&i| json!([view.rows[i][0], view.rows[i][2]])).collect()));
        }
    }
    out
}

fn first_diff(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => {
                        if let Some(d) = first_diff(p, q, &format!("{path}/{k}")) {
                            return Some(d);
                        }
                    }
                    _ => return Some(format!("{path}/{k}: 한쪽에만 있음")),
                }
            }
            None
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{path}: 길이 {} != {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(i, (p, q))| first_diff(p, q, &format!("{path}[{i}]")))
        }
        _ => (a != b).then(|| format!("{path}: {a} != {b}")),
    }
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn scan_matches_python_original() {
    let tmp = tempfile::tempdir().unwrap();
    let w = tmp.path();
    let root = make_tree(w, 60);
    let (py_index, py_result, rs_index) = (w.join("py_index.json"), w.join("py_result.json"), w.join("rs_index.json"));
    python(&[fx("run_py_scan.py").to_str().unwrap(), "scan", &refdir(), &root, py_index.to_str().unwrap(), py_result.to_str().unwrap()]);
    let (idx, _, _) = rust_scan(&root, &rs_index);
    let (a, b) = (strip(read(&py_index)), strip(read(&rs_index)));
    assert!(a == b, "색인 내용이 다름: {}", first_diff(&a, &b, "").unwrap_or_default());
    let want = read(&py_result);
    println!("행 {} · DWG {} — 색인 내용 같음", idx.rows.len(), idx.dwg_rows.as_ref().map(|d| d.len()).unwrap_or(0));
    let got = Value::Object(rust_searches(&idx));
    assert!(want["search"] == got, "검색 결과가 다름: {}", first_diff(&want["search"], &got, "").unwrap_or_default());
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn index_json_roundtrips_between_python_and_rust() {
    let tmp = tempfile::tempdir().unwrap();
    let w = tmp.path();
    let root = make_tree(w, 60);
    let (py_index, py_result, rs_index) = (w.join("py_index.json"), w.join("py_result.json"), w.join("rs_index.json"));
    python(&[fx("run_py_scan.py").to_str().unwrap(), "scan", &refdir(), &root, py_index.to_str().unwrap(), py_result.to_str().unwrap()]);
    // 1) 파이썬이 쓴 색인을 Rust 가 읽고 그대로 다시 쓰면 같다
    let from_py = ds::load_index(&py_index).unwrap();
    let a = read(&py_index);
    let b = from_py.to_json();
    assert!(a == b, "파이썬→Rust: {}", first_diff(&a, &b, "").unwrap_or_default());
    // 2) Rust 가 쓴 색인을 파이썬이 읽고 그대로 다시 쓰면 같다(모르는 키·copy_inventory 포함)
    let (idx, _, _) = rust_scan(&root, &rs_index);
    let again = w.join("py_again.json");
    python(&[fx("run_py_scan.py").to_str().unwrap(), "reload", &refdir(), rs_index.to_str().unwrap(), again.to_str().unwrap()]);
    let (c, d) = (read(&rs_index), read(&again));
    assert!(c == d, "Rust→파이썬: {}", first_diff(&c, &d, "").unwrap_or_default());
    // 3) 같은 색인을 양쪽이 같게 검색한다
    let found = w.join("py_search.json");
    python(&[fx("run_py_scan.py").to_str().unwrap(), "search", &refdir(), rs_index.to_str().unwrap(), found.to_str().unwrap()]);
    let want = read(&found);
    let got = Value::Object(rust_searches(&idx));
    assert!(want == got, "검색: {}", first_diff(&want, &got, "").unwrap_or_default());
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만 — 시간이 걸린다(DRAWBOM_BIG_N)"]
fn big_tree_time_and_content_match_python() {
    let sizes: Vec<usize> = match std::env::var("DRAWBOM_BIG_N").ok().and_then(|v| v.parse().ok()) {
        Some(n) => vec![n],
        None => vec![4000, 20000],
    };
    for n in sizes {
        big_once(n);
    }
}

fn big_once(n: usize) {
    let tmp = tempfile::Builder::new().prefix("drawbom_big_").tempdir().unwrap();
    let w = tmp.path();
    let root = make_tree(w, n);
    let files = std::fs::read_dir(&root).map(|_| walk_count(Path::new(&root))).unwrap();
    let (py_index, py_result, rs_index) = (w.join("py_index.json"), w.join("py_result.json"), w.join("rs_index.json"));
    python(&[fx("run_py_scan.py").to_str().unwrap(), "scan", &refdir(), &root, py_index.to_str().unwrap(), py_result.to_str().unwrap()]);
    let pr = read(&py_result);
    let (idx, secs, scan_secs) = rust_scan(&root, &rs_index);
    let (a, b) = (strip(read(&py_index)), strip(read(&rs_index)));
    println!("제품 폴더 {n}개: 파일 {} · 폴더 {} — 파이썬 {:.3}초(훑기 {:.3}초 + 저장) · Rust {:.3}초(훑기 {:.3}초 + 저장) · 행 {} DWG {}", files.0, files.1, pr["wall"].as_f64().unwrap(), pr["elapsed"].as_f64().unwrap(), secs, scan_secs, idx.rows.len(), idx.dwg_rows.as_ref().map(|d| d.len()).unwrap_or(0));
    assert!(a == b, "색인 내용이 다름: {}", first_diff(&a, &b, "").unwrap_or_default());
    println!("색인 내용 같음(created_at·elapsed 제외)");
}

fn walk_count(root: &Path) -> (usize, usize) {
    let (mut files, mut dirs) = (0, 0);
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        dirs += 1;
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                stack.push(e.path());
            } else {
                files += 1;
            }
        }
    }
    (files, dirs)
}

// ── 엑셀 내보내기(도면위치검색.xlsx) ─────────────────────────────────────────

fn drive_x(d: &str) -> Option<String> {
    (d == "X:").then(|| "\\\\서버\\공유".to_string())
}

/// 같은 입력으로 원본(`build_workbook`)과 Rust 가 만든 통합문서를 openpyxl 로 읽어 맞춰 본다(compare_export.py).
fn export_case(name: &str, rows: &[[String; 4]], link_to_server: bool, max_results: i64) -> String {
    use drawbom_core::tools::drawing_index::export::{build_workbook, ExportMeta};
    let tmp = tempfile::tempdir().unwrap();
    let w = tmp.path();
    let meta = json!({"created_at": "2026-11-22 09:00:00", "root": "X:\\가짜도면 | Y:\\가짜공유", "excl_class": 3, "excl_keyword": 2, "denied": 1, "scanned": 1234, "elapsed": 3.4,
        "roots": [{"root": "X:\\가짜도면", "ok": true, "reason": "", "rows": 40}, {"root": "Y:\\가짜공유", "ok": false, "reason": "연결 안 됨", "rows": 0}]});
    let case = json!({"rows": rows, "meta": meta, "max_results": max_results, "link_to_server": link_to_server, "drives": {"X:": "\\\\서버\\공유"}});
    let src = w.join("case.json");
    std::fs::write(&src, serde_json::to_vec(&case).unwrap()).unwrap();
    let (py_x, rs_x) = (w.join("py.xlsx"), w.join("rs.xlsx"));
    python(&[fx("make_export.py").to_str().unwrap(), &refdir(), src.to_str().unwrap(), py_x.to_str().unwrap()]);
    let m = ExportMeta {
        created_at: "2026-11-22 09:00:00".into(),
        root: "X:\\가짜도면 | Y:\\가짜공유".into(),
        excl_class: 3,
        excl_keyword: 2,
        denied: 1,
        scanned: 1234,
        elapsed: 3.4,
        roots: meta["roots"].as_array().unwrap().clone(),
    };
    let (mut wb, stats) = build_workbook(rows, &m, max_results, link_to_server, Some(&drive_x), None).unwrap();
    wb.save(&rs_x).unwrap();
    println!("[{name}] 링크 종류별: {stats:?}");
    let report = python(&[fx("compare_export.py").to_str().unwrap(), py_x.to_str().unwrap(), rs_x.to_str().unwrap()]);
    println!("== {name}\n{report}");
    report
}

fn export_rows_fixture(n: usize) -> Vec<[String; 4]> {
    let mut rows = Vec::new();
    for i in 0..n {
        let (root, kind) = match i % 5 {
            0..=2 => ("X:\\가짜도면", "X:\\가짜도면\\기계"),
            3 => ("Y:\\가짜공유", "Y:\\가짜공유\\전기"),
            _ => ("\\\\서버\\공유\\도면", "\\\\서버\\공유\\도면\\판재"),
        };
        let name = format!("제품{i:03}");
        // 길이별로 링크 종류가 갈린다: 보통(공백 있음)·긴 이름(60)·아주 긴 이름(140 — 링크 길이 한도를 넘어 윗 폴더·too_long)
        let path = match i {
            _ if i % 11 == 7 => format!("{kind}\\긴 이름 {}\\{name}(업체)", "가".repeat(60)),
            _ if i % 13 == 5 => format!("{kind}\\아주 긴 이름 {}\\{name}(업체)", "나".repeat(140)),
            _ => format!("{kind}\\{name} 공백(업체)"),
        };
        rows.push([name, "업체".to_string(), path, root.to_string()]);
    }
    rows
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn export_workbook_matches_python_original() {
    let rows = export_rows_fixture(40);
    for (name, link, cap) in [("서버 링크 켬", true, 1000), ("서버 링크 끔", false, 1000), ("상한 10", true, 10)] {
        let r = export_case(name, &rows, link, cap);
        assert!(r.contains("차이 없음"), "{name}: {r}");
    }
    let r = export_case("행 하나", &rows[..1], true, 1000);
    assert!(r.contains("차이 없음"), "{r}");
}
