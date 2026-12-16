//! 설정 내보내기·가져오기 — 파이썬 원본(1.43.2)과의 왕복. 원본 폴더·파이썬이 있어야 하므로 평소에는 건너뛴다(`#[ignore]`).
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일):
//!   cargo test -p drawbom-core --test settings_python_roundtrip -- --ignored
//! 값은 모두 지어낸 것이다.
//!
//! ① 같은 지어낸 자료로 파이썬과 이 판이 각각 내보낸 zip 이 manifest 의 판 이름 말고는 한 글자도 다르지 않다(섹션·파일 바이트·검사값·키 순서)
//! ② 파이썬이 내보낸 zip 을 이 판이 읽어 적용하면 파이썬이 적용한 것과 설정·파일이 같다
//! ③ 이 판이 내보낸 zip 을 파이썬이 읽어 적용하면 이 판이 적용한 것과 같다

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use drawbom_core::{settings, settings_io as sio};
use serde_json::{json, Value};

mod python_common;

static LOCK: Mutex<()> = Mutex::new(());

fn python(user_dir: &Path, code: &str) -> String {
    let (refdir, py) = python_common::original();
    let out = Command::new(py)
        .current_dir(&refdir)
        .env("DRAWBOM_USER_DIR", user_dir)
        .env_remove("DRAWBOM_TODO_DIR")
        .env("PYTHONIOENCODING", "utf-8")
        .args(["-c", code])
        .output()
        .expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// 지어낸 자료를 사용자 자리에 채우는 파이썬 코드(이 판의 `fill_rust` 와 같은 값)
const FILL_PY: &str = r##"
from pathlib import Path
from drawbom.core import paths, settings
settings.update_section("bom_compare", {"last_export_dir": "C:/가짜/out"})
settings.update_section("bom_compare#2", {"last_export_dir": "C:/가짜/out2"})
settings.update_section("drawing_path", {"excel": "C:/가짜/목록.xlsx", "dirs": ["C:/가짜/d1", "C:/가짜/d2"], "last_distribute": "C:/가짜/배포"})
settings.update_section("classify", {"class_map": {"가공": "C:/가짜/가공"}})
settings.update_section("ui", {"font_scale": 1.2, "migration_notice_shown": True, "update_dir": "C:/가짜/업데이트"})
settings.update_section("clock", {"color": "#112233", "desktop": {"on": True}})
root = paths.user_root()
(root / "data/todo/tasks").mkdir(parents=True)
(root / "data/todo/board.json").write_text('{"columns": []}', "utf-8")
(root / "data/todo/tasks/t1.json").write_text('{"id": "t1", "title": "가짜"}', "utf-8")
(root / "data/todo/tasks/t1.json.123.tmp").write_text("임시", "utf-8")
(root / "data/drawing_search").mkdir(parents=True)
(root / "data/drawing_search/index.json").write_text('{"rows": []}', "utf-8")
"##;

fn fill_rust(root: &Path) {
    settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/out"}), None).unwrap();
    settings::update_section("bom_compare#2", &json!({"last_export_dir": "C:/가짜/out2"}), None).unwrap();
    settings::update_section("drawing_path", &json!({"excel": "C:/가짜/목록.xlsx", "dirs": ["C:/가짜/d1", "C:/가짜/d2"], "last_distribute": "C:/가짜/배포"}), None).unwrap();
    settings::update_section("classify", &json!({"class_map": {"가공": "C:/가짜/가공"}}), None).unwrap();
    settings::update_section("ui", &json!({"font_scale": 1.2, "migration_notice_shown": true, "update_dir": "C:/가짜/업데이트"}), None).unwrap();
    settings::update_section("clock", &json!({"color": "#112233", "desktop": {"on": true}}), None).unwrap();
    fs::create_dir_all(root.join("data/todo/tasks")).unwrap();
    fs::write(root.join("data/todo/board.json"), r#"{"columns": []}"#).unwrap();
    fs::write(root.join("data/todo/tasks/t1.json"), r#"{"id": "t1", "title": "가짜"}"#).unwrap();
    fs::write(root.join("data/todo/tasks/t1.json.123.tmp"), "임시").unwrap();
    fs::create_dir_all(root.join("data/drawing_search")).unwrap();
    fs::write(root.join("data/drawing_search/index.json"), r#"{"rows": []}"#).unwrap();
}

fn members(p: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(fs::File::open(p).unwrap()).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let mut b = vec![];
        e.read_to_end(&mut b).unwrap();
        out.insert(e.name().unwrap().to_string(), b);
    }
    out
}

fn manifest_without_version(m: &BTreeMap<String, Vec<u8>>) -> Value {
    let mut v: Value = serde_json::from_slice(&m["manifest.json"]).unwrap();
    v["app_version"] = json!("-");
    v
}

fn opts() -> BTreeMap<String, bool> {
    [("search_index".to_string(), true)].into()
}

const NOW_PY: &str = "dt.datetime(2026, 9, 28, 10, 0, 0)";

fn py_export(user: &Path, zip: &Path) {
    let code = format!(
        "{FILL_PY}\nimport datetime as dt\nfrom drawbom.core import settings_io as sio\nsio.export_zip(r\"{}\", None, options={{\"search_index\": True}}, now={NOW_PY})\n",
        zip.display()
    );
    python(user, &code);
}

fn dt_now() -> chrono::NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2026, 9, 28).unwrap().and_hms_opt(10, 0, 0).unwrap()
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn exports_are_identical_to_python() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let (pu, ru) = (d.path().join("py"), d.path().join("rs"));
    let pz = d.path().join("py.zip");
    py_export(&pu, &pz);
    std::env::set_var("ERGOHUB_USER_DIR", &ru);
    std::env::remove_var("ERGOHUB_TODO_DIR");
    fill_rust(&ru);
    let rz = d.path().join("rs.zip");
    sio::export_zip(&rz, None, &opts(), Some(dt_now())).unwrap();
    std::env::remove_var("ERGOHUB_USER_DIR");
    let (pm, rm) = (members(&pz), members(&rz));
    assert_eq!(pm.keys().collect::<Vec<_>>(), rm.keys().collect::<Vec<_>>(), "zip 항목 목록");
    for (k, v) in &pm {
        if k != "manifest.json" {
            assert_eq!(String::from_utf8_lossy(v), String::from_utf8_lossy(&rm[k]), "항목 {k}");
        }
    }
    assert_eq!(manifest_without_version(&pm), manifest_without_version(&rm));
    // 키 순서까지(파이썬 dict 순서) — 글자 그대로 비교
    let norm = |m: &BTreeMap<String, Vec<u8>>| String::from_utf8(m["manifest.json"].clone()).unwrap().replace(&format!("\"{}\"", env!("CARGO_PKG_VERSION")), "\"-\"").replace("\"1.43.2\"", "\"-\"");
    assert_eq!(norm(&pm), norm(&rm));
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn rust_reads_python_export_and_python_reads_rust_export() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let d = tempfile::tempdir().unwrap();
    let t = d.path();
    // ② 파이썬 내보내기 → 파이썬 가져오기(기준) / 이 판 가져오기
    let pz = t.join("py.zip");
    py_export(&t.join("py"), &pz);
    let apply_py = r#"
import json
from drawbom.core import settings, settings_io as sio
b = sio.read_bundle(r"ZIP")
res = sio.apply(b, backup=False)
d = settings.load()
print(json.dumps({k: d[k] for k in sorted(d)}, ensure_ascii=False))
"#;
    let want: Value = serde_json::from_str(python(&t.join("pyB"), &apply_py.replace("ZIP", &pz.display().to_string())).trim()).unwrap();
    let rb = t.join("rsB");
    std::env::set_var("ERGOHUB_USER_DIR", &rb);
    std::env::remove_var("ERGOHUB_TODO_DIR");
    let b = sio::read_bundle(&pz).expect("이 판이 파이썬 zip 을 읽는다");
    assert_eq!(b.tools(), sio::TOOL_ORDER);
    let res = sio::apply(&b, None, "replace", false, None).unwrap();
    let got = settings::load(None);
    for (k, v) in want.as_object().unwrap() {
        assert_eq!(&got[k], v, "섹션 {k}");
    }
    let mut files = res.files.clone();
    files.sort();
    assert_eq!(files, vec!["data/drawing_search/index.json", "data/todo/board.json", "data/todo/tasks/t1.json"]);
    for rel in &files {
        assert_eq!(fs::read(rb.join(rel)).unwrap(), fs::read(t.join("pyB").join(rel)).unwrap(), "{rel}");
    }
    // ③ 이 판 내보내기 → 파이썬 가져오기 / 이 판 가져오기
    let ra = t.join("rsA");
    std::env::set_var("ERGOHUB_USER_DIR", &ra);
    fill_rust(&ra);
    let rz = t.join("rs.zip");
    sio::export_zip(&rz, None, &opts(), Some(dt_now())).unwrap();
    std::env::set_var("ERGOHUB_USER_DIR", t.join("rsC"));
    sio::apply(&sio::read_bundle(&rz).unwrap(), None, "replace", false, None).unwrap();
    let mine = settings::load(None);
    std::env::remove_var("ERGOHUB_USER_DIR");
    let theirs: Value = serde_json::from_str(python(&t.join("pyC"), &apply_py.replace("ZIP", &rz.display().to_string())).trim()).unwrap();
    for (k, v) in theirs.as_object().unwrap() {
        assert_eq!(&mine[k], v, "섹션 {k}");
    }
    assert_eq!(fs::read(t.join("pyC/data/todo/tasks/t1.json")).unwrap(), fs::read(t.join("rsC/data/todo/tasks/t1.json")).unwrap());
}
