//! 대입값 보이기 앱 쪽(지시서 craft-items 3항): 화면 명령 set_show_steps, 영역 보기의 show_steps, 결과의 steps, 되돌리기, 저장·다시 열기.
//! 정답은 정의한 값에서 손으로 낸 글이다.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "대입", "format_version": { "major": 1, "minor": 1 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow",
      "regions": [
        { "id": "r1", "type": "math", "calc_on": true, "source": "w := 2 kg" },
        { "id": "r2", "type": "math", "calc_on": true, "source": "a := 3 m/s^2" },
        { "id": "r3", "type": "math", "calc_on": true, "source": "F := w*a" },
        { "id": "r4", "type": "text", "calc_on": false }
      ],
      "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf, Value), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-steps-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let summary = docs.open(&path)?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path, summary))
}

fn toggle(region: &str, on: bool) -> Value {
    json!({ "op": "set_show_steps", "region": region, "on": on })
}

fn view<'a>(summary: &'a Value, id: &str) -> Option<&'a Value> {
    summary["regions"].as_array()?.iter().find(|r| r["id"] == id)
}

#[test]
fn golden_old_document_opens_with_steps_off_then_toggle_shows_the_line() -> TestResult {
    let (mut docs, id, _, summary) = opened("toggle")?;
    assert_eq!(view(&summary, "r3").ok_or("r3")?["show_steps"], false, "옛 문서는 꺼진 채");
    assert!(summary["results"]["r3"].get("steps").is_none());
    let u = docs.apply(&id, &toggle("r3", true))?;
    assert_eq!(u["changed"][0]["show_steps"], true);
    assert_eq!(u["results"]["r3"]["steps"], "(2 kg)*(3 m/s^2)");
    assert_eq!(u["results"]["r3"]["text"], "6 (SI 단위)", "값은 그대로: 2 kg × 3 m/s² = 6 N, 환산 없이 SI 수치");
    let u = docs.undo(&id)?;
    assert_eq!(u["changed"][0]["show_steps"], false);
    assert!(u["results"]["r3"].get("steps").is_none(), "{u}");
    Ok(())
}

#[test]
fn regression_toggle_survives_save_and_reopen_and_bad_input_is_an_error() -> TestResult {
    let (mut docs, id, path, _) = opened("save")?;
    docs.apply(&id, &toggle("r3", true))?;
    docs.save(&id)?;
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved["meta"]["format_version"]["minor"], 7);
    assert_eq!(saved["sections"][0]["regions"][2]["show_steps"], true);
    assert!(saved["sections"][0]["regions"][0].get("show_steps").is_none());
    let mut again = Docs::default();
    again.set_data_dir(path.with_file_name("data2"));
    let summary = again.open(&path)?;
    assert_eq!(view(&summary, "r3").ok_or("r3")?["show_steps"], true);
    assert_eq!(summary["results"]["r3"]["steps"], "(2 kg)*(3 m/s^2)");
    assert!(docs.apply(&id, &json!({ "op": "set_show_steps", "region": "r3", "on": "yes" })).is_err());
    assert!(docs.apply(&id, &toggle("r4", true)).is_err(), "글 영역에는 켤 수 없다");
    Ok(())
}
