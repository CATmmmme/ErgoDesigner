//! 바로가기 파일 호환 시험(항상 돈다) — 파이썬 원본 `shortcuts.save` 가 쓴 파일(`tests/fixtures/shortcuts/python_saved.json`, 지어낸 값, 읽고 다시 저장한 정규 모양)을
//! Rust 가 읽고 그대로 저장하면 글자 하나까지 같아야 한다. 모르는 최상위 키(`메모`)와 키 순서·들여쓰기·한글(이스케이프 없음)·줄바꿈 끝이 그대로여야 한다.
//! 원본 실행 파일이 필요한 쪽(편집 뒤 왕복)은 `shortcuts_roundtrip.rs`(`--ignored`).

use drawbom_core::tools::shortcuts::{self as sc, ops};
use serde_json::json;

#[test]
fn python_saved_file_loads_and_saves_byte_equal() {
    let fixture = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/shortcuts/python_saved.json")).expect("표본 파일");
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_USER_DIR", dir.path());
    std::env::set_var("ERGOHUB_LEGACY_DIR", dir.path().join("없음"));
    let path = sc::data_path().unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &fixture).unwrap();

    let (data, warning) = sc::load(None, false);
    assert_eq!(warning, "");
    assert_eq!(data["메모"], json!({"남기기": [1, 2, {"a": null}]}), "모르는 최상위 키는 그대로");
    assert_eq!(data["columns"], "3");
    let cats = data["categories"].as_array().unwrap();
    assert_eq!(cats.len(), 3);
    assert_eq!(cats[0]["items"][1]["note"], "자주 씀\n두 줄째");
    assert_eq!(cats[0]["items"][3]["icon"]["copy"], "s0000004.png");
    assert_eq!(cats[1]["items"][0]["name"].as_str().unwrap().chars().count(), 60, "이름은 60자까지(원본 NAME_MAX)");

    sc::save(&data, None, false).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), fixture, "읽고 그대로 저장하면 원본이 쓴 글과 같다");

    // 편집 하나 — 키 순서·모르는 키는 그대로, 바뀐 곳만 다르다
    let mut d = data.clone();
    let r = ops::apply(&mut d, &serde_json::from_value::<ops::Op>(json!({"op": "set_labels", "keys": [[0, 0]], "label": "blue"})).unwrap());
    assert_eq!(r, json!(1));
    sc::save(&d, None, false).unwrap();
    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(after, fixture.replacen("\"id\": \"s00000010\"\n", "\"id\": \"s00000010\",\n          \"label\": \"blue\"\n", 1));
}
