//! 블록 영역 연결(W6-1 P2-B1 통합): 인스턴스 결과에 `block` 보고가 실리고 다른 영역 결과에는 실리지 않는다.
use pad_app::Docs;
use serde_json::Value;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "블록", "format_version": { "major": 1, "minor": 3 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [
      { "id": "inst", "type": "block", "def": "bd", "inputs": { "a": "4 m" } },
      { "id": "plain", "type": "math", "source": "r := inst.area" }
    ], "children": [] },
    { "id": "bd", "kind": "flow", "regions": [
      { "id": "l1", "type": "math", "source": "a := 2 m" },
      { "id": "l2", "type": "math", "source": "b := 3 m" },
      { "id": "l3", "type": "math", "source": "area := a * b" }
    ], "children": [] }
  ]
}
"#;

fn opened() -> Result<(Docs, Value), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-block");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let summary = docs.open(&path)?;
    Ok((docs, summary))
}

#[test]
fn integration_block_instance_result_carries_the_block_report() -> TestResult {
    let (_, s) = opened()?;
    let block = &s["results"]["inst"]["block"];
    assert_eq!(block["ok"], true, "{}", s["results"]);
    let fields = block["fields"].as_array().ok_or("fields")?;
    let area = fields.iter().find(|f| f["name"] == "area").ok_or("area 필드")?;
    assert!(area["text"].as_str().is_some_and(|t| t.starts_with("12")), "a=4 m, b=3 m → 12 m²: {area}");
    assert!(s["results"]["plain"]["block"].is_null(), "블록이 아닌 영역에는 block 보고가 없다");
    Ok(())
}
