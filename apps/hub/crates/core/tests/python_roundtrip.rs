//! 파이썬 원본과의 왕복 확인 — 원본 `settings.save` 가 쓴 파일을 Rust 가 읽고 한 섹션을 고쳐 쓴 뒤, 원본 `settings.load` 가
//! 다시 읽어 나머지 섹션이 그대로인지 본다. 파이썬 원본 폴더·실행 파일이 있어야 하므로 평소에는 건너뛴다(`#[ignore]`).
//!
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일):
//!   cargo test -p drawbom-core --test python_roundtrip -- --ignored
//! 값은 모두 지어낸 것이다.

use std::path::PathBuf;
use std::process::Command;

use drawbom_core::{labeltags, settings};
use serde_json::{json, Value};

mod python_common;

fn python(refdir: &str, py: &str, user_dir: &std::path::Path, code: &str) -> String {
    let out = Command::new(py)
        .current_dir(refdir)
        .env("DRAWBOM_USER_DIR", user_dir)
        .env("PYTHONIOENCODING", "utf-8")
        .args(["-c", code])
        .output()
        .expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn rust_edit_keeps_other_sections_for_python_original() {
    let (refdir, py) = python_common::original();
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_USER_DIR", dir.path());

    // 1) 원본이 지어낸 값으로 저장(모르는 섹션·모르는 키·한글·실수 포함)
    python(
        &refdir,
        &py,
        dir.path(),
        r#"
from drawbom.core import settings
d = settings.defaults()
d["drawing_path"]["dirs"] = ["X:/지어낸/d1", "X:/지어낸/d2"]
d["drawing_path"]["future_key"] = {"x": [1, 2.5, 1e-07]}
d["bom_compare"]["last_export_dir"] = "X:/지어낸/out"
d["bom_compare"]["my_extra"] = 7
d["todo"]["page"] = "board"
d["unknown_section"] = {"k": [1, 2.5], "t": "한글 \"따옴표\""}
settings.save(d)
"#,
    );
    let load = "import json,sys\nfrom drawbom.core import settings\nprint(json.dumps(settings.load(), ensure_ascii=False, sort_keys=True))";
    let before: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), load)).unwrap();

    // 2) Rust 가 읽고(전체) 한 섹션만 고쳐 쓴다 — 쓰기 전 원본은 .prev 한 벌
    let mine = settings::load(None);
    assert_eq!(mine["bom_compare"]["last_export_dir"], "X:/지어낸/out");
    settings::update_section("bom_compare", &json!({"last_export_dir": "X:/지어낸/새 출력", "status_filter": "변경"}), None).unwrap();

    // 3) 원본이 다시 읽는다 — 고친 섹션만 달라지고 나머지는 그대로
    let after: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), load)).unwrap();
    let mut want = before.clone();
    want["bom_compare"]["last_export_dir"] = json!("X:/지어낸/새 출력");
    want["bom_compare"]["status_filter"] = json!("변경");
    assert_eq!(after, want);
    assert_eq!(after["unknown_section"], before["unknown_section"]);
    assert_eq!(after["bom_compare"]["my_extra"], 7);
    assert!(PathBuf::from(dir.path()).join("settings.json.prev").exists());

    // 4) 라벨 색상(labeltags)도 같은 파일 — Rust 가 고치고 원본 설정은 그대로
    let labels_before = labeltags::load();
    labeltags::save(&labels_before).unwrap();
    let again: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), load)).unwrap();
    assert_eq!(again["drawing_path"], after["drawing_path"]);
    assert_eq!(again["unknown_section"], after["unknown_section"]);

    // 5) 틀이 쓰는 길(replace_in_section: 작업 공간은 키를 통째로 — 옛 판의 `ui.bg` 는 지금 쓰지 않지만 모르는 키로 그대로 남아야 한다) + 경계 기억(update_section 합침) — 원본이 그대로 읽고 모르는 섹션·모르는 ui 키는 남는다
    settings::update_section("ui", &json!({"keep_me": "그대로"}), None).unwrap();
    let ws = json!({"version": 1, "split": {"on": true, "ratio": 0.4}, "panes": {"left": ["shortcuts"], "right": ["todo"]}, "active": {"left": "shortcuts", "right": "todo"}, "focus": "left",
        "instances": {"shortcuts": {"tool": "shortcuts", "num": 1, "label": "", "hide_paren": false, "color": "teal", "pinned": true}, "todo": {"tool": "todo", "num": 1, "label": "주간", "hide_paren": false, "color": null, "pinned": false}}});
    settings::replace_in_section("ui", &json!({"workspace": ws, "bg": {"on": true, "x": 0.25}}), None).unwrap();
    settings::update_section("ui", &json!({"splits": {"todo.board": 0.37}}), None).unwrap();
    settings::update_section("ui", &json!({"splits": {"todo.list": 120}, "columns": {"todo.grid": [80, 120.5]}}), None).unwrap();
    let ui: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), "import json\nfrom drawbom.core import settings\nprint(json.dumps(settings.load()[\"ui\"], ensure_ascii=False))")).unwrap();
    assert_eq!(ui["workspace"], ws);
    assert_eq!(ui["bg"], json!({"on": true, "x": 0.25}));
    assert_eq!(ui["splits"], json!({"todo.board": 0.37, "todo.list": 120}), "경계 기억은 합쳐 쌓인다");
    assert_eq!(ui["columns"]["todo.grid"], json!([80, 120.5]));
    assert_eq!(ui["keep_me"], "그대로");
    let last: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), load)).unwrap();
    assert_eq!(last["unknown_section"], after["unknown_section"], "ui 를 고쳐도 모르는 섹션은 그대로");
}
