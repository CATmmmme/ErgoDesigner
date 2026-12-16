//! 바로가기 파일의 파이썬 원본 왕복 확인 — 원본 `shortcuts.save` 가 쓴 `data/shortcuts.json` 을 Rust 가 읽고 고쳐 쓴 뒤, 원본이 다시 읽어
//! 같은 데이터인지, 원본이 같은 데이터를 다시 저장한 글과 글자 하나까지 같은지 본다. 원본 폴더·실행 파일이 있어야 하므로 평소에는 건너뛴다(`#[ignore]`).
//!
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일):
//!   cargo test -p drawbom-core --test shortcuts_roundtrip -- --ignored
//! 값은 모두 지어낸 것이다.

use std::process::Command;

use drawbom_core::tools::shortcuts::{self as sc, ops};
use serde_json::{json, Value};

mod python_common;

fn python(refdir: &str, py: &str, user_dir: &std::path::Path, code: &str) -> String {
    let out = Command::new(py)
        .current_dir(refdir)
        .env("DRAWBOM_USER_DIR", user_dir)
        .env("DRAWBOM_LEGACY_DIR", user_dir.join("없음"))
        .env("PYTHONIOENCODING", "utf-8")
        .args(["-c", code])
        .output()
        .expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn rust_edit_is_readable_and_byte_equal_for_python_original() {
    let (refdir, py) = python_common::original();
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_USER_DIR", dir.path());
    std::env::set_var("ERGOHUB_LEGACY_DIR", dir.path().join("없음"));

    // 1) 원본이 지어낸 값으로 저장 — 모르는 최상위 키·메모·라벨·아이콘(배지·파일)·id·한글·긴 이름
    python(
        &refdir,
        &py,
        dir.path(),
        r##"
from drawbom.core import shortcuts as sc
raw = {"version": 1, "columns": "3", "size": "작게", "future": {"a": [1, 2.5, 1e-07], "t": "한글 \"따옴표\""},
       "categories": [
         {"name": "가짜 폴더", "items": [
            {"name": "하나", "kind": "folder", "target": "X:/지어낸/하나", "args": "", "workdir": "", "badge": "가나다", "note": "메모"},
            {"name": "둘", "kind": "url", "target": "example.com", "label": "blue",
             "icon": {"kind": "badge", "text": "배지", "color": "#123456"}},
            {"name": "셋", "kind": "file", "target": "X:/지어낸/셋.exe", "args": "-a \"b c\"",
             "icon": {"kind": "file", "path": "X:/지어낸/a.dll", "index": 4, "copy": "s0000abcd.png"}}]},
         {"name": "비어 있음", "items": []},
         {"name": "관리", "managed": True, "items": []}]}
d = sc.normalize(raw)
sc.ensure_ids(d)
sc.save(d)
"##,
    );
    let dump = "import json\nfrom drawbom.core import shortcuts as sc\nprint(json.dumps(sc.load()[0], ensure_ascii=False))";
    let before: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), dump)).unwrap();

    // 2) Rust 가 읽는다 — 원본이 읽은 것과 같다(키 순서까지는 Value 비교가 안 보므로 글로도 비교)
    let (mine, warn) = sc::load(None, false);
    assert_eq!(warn, "");
    assert_eq!(mine, before);
    assert_eq!(mine["future"]["a"][2].to_string(), "1e-07", "숫자는 원문 그대로(arbitrary_precision)");
    assert_eq!(mine["categories"].as_array().unwrap().len(), 2, "managed 는 읽을 때 빠진다");
    // 원본이 읽고 다시 저장한 글 = Rust 가 읽고 쓴 글(원본이 처음 쓴 글은 id 를 맨 끝에 붙인 순서라 다르다 — 다시 읽으면 normalize 순서)
    let resave = |name: &str| {
        let code = format!("import os\nfrom pathlib import Path\nfrom drawbom.core import shortcuts as sc\nd, w = sc.load()\nassert w == ''\nsc.save(d, Path(os.environ['ERGOHUB_USER_DIR']) / '{name}')");
        python(&refdir, &py, dir.path(), &code);
        std::fs::read_to_string(dir.path().join(name)).expect("원본이 다시 저장한 파일")
    };
    assert_eq!(sc::to_json(&mine), resave("resaved0.json"), "읽고 그대로 쓰면 원본이 다시 저장한 글과 같다");

    // 3) Rust 가 편집하고 저장
    let mut d = mine.clone();
    let run = |d: &mut Value, v: Value| ops::apply(d, &serde_json::from_value::<ops::Op>(v).unwrap());
    run(&mut d, json!({"op": "add_item", "ci": 1, "item": {"name": "새 버튼", "kind": "cmd", "target": "echo 가짜", "args": "", "workdir": "", "badge": ""}, "index": null}));
    run(&mut d, json!({"op": "update_item", "ci": 0, "ii": 0, "item": {"name": "하나 고침", "kind": "folder", "target": "X:/지어낸/하나2", "args": "", "workdir": "", "badge": "나", "note": ""}, "to_ci": null}));
    run(&mut d, json!({"op": "move_item", "ci": 0, "ii": 2, "delta": -1}));
    run(&mut d, json!({"op": "set_labels", "keys": [[0, 0]], "label": "red"}));
    run(&mut d, json!({"op": "set_option", "key": "columns", "value": "자동"}));
    run(&mut d, json!({"op": "add_category", "name": "새 분류"}));
    sc::save(&d, None, false).unwrap();

    // 4) 원본이 다시 읽는다 — Rust 가 가진 것과 같고, 원본이 같은 데이터를 다시 저장한 글과 글자까지 같다
    let after: Value = serde_json::from_str(&python(&refdir, &py, dir.path(), dump)).unwrap();
    assert_eq!(after, d);
    assert_eq!(after["future"], before["future"], "모르는 최상위 키는 그대로");
    let mine_text = std::fs::read_to_string(sc::data_path().unwrap()).unwrap();
    let theirs = resave("resaved.json");
    assert_eq!(mine_text, theirs);
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn png_copy_is_readable_by_python_original_and_back() {
    use drawbom_core::tools::shortcuts::png;
    let (refdir, py) = python_common::original();
    let dir = tempfile::tempdir().unwrap();
    let (w, h) = (9u32, 6u32);
    let px: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| [(x * 37 % 256) as u8, (y * 53 % 256) as u8, (x * y % 256) as u8, if (x + y) % 3 != 0 { 255 } else { 128 }])).collect();
    // Rust 가 쓴 사본을 원본이 읽는다
    let mine = dir.path().join("mine.png");
    png::write_png(&mine, w, h, &px).unwrap();
    let hex = |b: &[u8]| b.iter().map(|v| format!("{v:02x}")).collect::<String>();
    let code = format!("from drawbom.core import pngio\nw, h, px = pngio.read_png(r'{}')\nprint(w, h, px.hex())", mine.display());
    let got = python(&refdir, &py, dir.path(), &code);
    assert_eq!(got.trim(), format!("{w} {h} {}", hex(&px)));
    // 원본이 쓴 사본을 Rust 가 읽는다
    let theirs = dir.path().join("theirs.png");
    let code = format!(
        "from drawbom.core import pngio\npx = bytes(v for y in range({h}) for x in range({w}) for v in ((x*37)%256, (y*53)%256, (x*y)%256, 255 if (x+y)%3 else 128))\npngio.write_png(r'{}', {w}, {h}, px)",
        theirs.display()
    );
    python(&refdir, &py, dir.path(), &code);
    assert_eq!(png::read_png(&theirs).unwrap(), (w, h, px));
}
