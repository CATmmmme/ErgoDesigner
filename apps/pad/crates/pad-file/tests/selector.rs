//! selector 영역 읽기·쓰기 시험(design-plan 2.1 selector 표). 기대 글은 표의 키 순서에서 직접 정한다.
use pad_core::{RegionBody, SelectorPins, SelectorSpec};
use pad_file::{Error, Warning, from_str, to_string};
use std::error::Error as StdError;

type TestResult = Result<(), Box<dyn StdError>>;

// 키 순서: id, type, calc_on, tool_id, inputs, options, selection, pins. 모르는 키(영역·핀)와 입력 핀 순서는
// 일부러 사전순이 아니다. options·selection 은 모델이 해석하지 않는 JSON 원문이다.
const FILE: &str = r#"{
  "id": "d1",
  "meta": {
    "title": "볼나사",
    "format_version": {
      "major": 1,
      "minor": 7
    },
    "units_system": "SI",
    "page": {
      "size": "A4",
      "orientation": "portrait"
    }
  },
  "sections": [
    {
      "id": "s1",
      "kind": "flow",
      "regions": [
        {
          "id": "R",
          "type": "selector",
          "calc_on": true,
          "tool_id": "ballscrew",
          "inputs": {
            "stroke_mm": "0.6 m",
            "mass_kg": "mass",
            "speed_m_s": "0.5 m/s"
          },
          "options": {
            "z": 1.50,
            "a": [
              true,
              null
            ]
          },
          "selection": {
            "model": "BSS1530"
          },
          "pins": {
            "selector_version": "v0.1.0-engine-20261107-2049",
            "catalog_sha256": "ab12",
            "later": {
              "y": 2,
              "x": 1
            }
          },
          "ui": {
            "open": true
          }
        },
        {
          "id": "mass",
          "type": "math",
          "calc_on": true,
          "source": "mass := 100 kg"
        }
      ],
      "children": []
    }
  ]
}
"#;

fn selector(text: &str) -> Result<SelectorSpec, Box<dyn StdError>> {
    let (doc, _) = from_str(text)?;
    match &doc.sections[0].regions[0].body {
        RegionBody::Selector(spec) => Ok(spec.clone()),
        other => Err(format!("selector 가 아님: {other:?}").into()),
    }
}

#[test]
fn p5_selector_region_reads_into_the_model() -> TestResult {
    let (doc, warnings) = from_str(FILE)?;
    // 알려진 영역 종류 + 영역·핀의 모르는 키는 경고(보존)일 뿐 오류가 아니다.
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { at, keys }
        if at == "sections[0].regions[0]" && keys == &["ui"])));
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { at, keys }
        if at == "sections[0].regions[0].pins" && keys == &["later"])));
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { .. })));
    let RegionBody::Selector(spec) = &doc.sections[0].regions[0].body else {
        return Err("selector 영역이 아님".into());
    };
    assert_eq!(spec.tool_id, "ballscrew");
    // 입력 핀은 문서에 적힌 순서 그대로.
    let pins: Vec<&str> = spec.inputs.iter().map(|(pin, _)| pin.as_str()).collect();
    assert_eq!(pins, ["stroke_mm", "mass_kg", "speed_m_s"]);
    assert_eq!(spec.inputs[1].1, "mass");
    assert_eq!(spec.selection, r#"{"model":"BSS1530"}"#);
    let p = spec.pins.as_ref().ok_or("pins 없음")?;
    assert_eq!((p.selector_version.as_str(), p.catalog_sha256.as_str()), ("v0.1.0-engine-20261107-2049", "ab12"));
    Ok(())
}

#[test]
fn p5_selector_region_writes_back_byte_for_byte_including_unknown_keys() -> TestResult {
    let (doc, _) = from_str(FILE)?;
    let text = to_string(&doc)?;
    assert_eq!(text, FILE, "selector 영역이 원문 그대로(키 순서·모르는 키·숫자 1.50 포함) 돌아오지 않음");
    assert_eq!(to_string(&from_str(&text)?.0)?, FILE, "멱등이 아님");
    Ok(())
}

#[test]
fn p5_explicit_null_options_and_selection_round_trip() -> TestResult {
    // 리뷰 낮음: 명시한 null 은 없는 키와 다른 원문이다 — 지우지 않고 되살린다. 키가 없으면 여전히 쓰지 않는다.
    let with_null = FILE.replace(
        "          \"options\": {\n            \"z\": 1.50,\n            \"a\": [\n              true,\n              null\n            ]\n          },\n          \"selection\": {\n            \"model\": \"BSS1530\"\n          },\n",
        "          \"options\": null,\n          \"selection\": null,\n",
    );
    assert_ne!(with_null, FILE, "시험 입력을 만들지 못함");
    let (doc, _) = from_str(&with_null)?;
    let text = to_string(&doc)?;
    assert_eq!(text, with_null);
    assert_eq!(to_string(&from_str(&text)?.0)?, with_null, "멱등이 아님");
    Ok(())
}

#[test]
fn p5_optional_parts_are_omitted_and_canonical_order_is_fixed() -> TestResult {
    // 키 순서가 달라도, options·selection·pins 가 없어도 읽고, 쓰면 표 순서로 정리된다.
    let loose = r#"{"id":"d","meta":{"format_version":{"major":1,"minor":7}},"sections":[{"id":"s","kind":"flow","regions":[
      {"inputs":{"a":"1 kg"},"tool_id":"t","calc_on":false,"type":"selector","id":"R"}],"children":[]}]}"#;
    let (doc, warnings) = from_str(loose)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(!doc.sections[0].regions[0].calc_on);
    let text = to_string(&doc)?;
    let want = ["\"id\": \"R\"", "\"type\": \"selector\"", "\"calc_on\": false", "\"tool_id\": \"t\"", "\"inputs\""];
    let mut at = 0;
    for key in want {
        at += text[at..].find(key).ok_or_else(|| format!("{key} 가 순서대로 없음\n{text}"))?;
    }
    assert!(!text.contains("options") && !text.contains("selection") && !text.contains("pins"));
    assert_eq!(selector(&text)?, selector(loose)?);
    Ok(())
}

#[test]
fn p5_selector_model_edits_reach_the_file() -> TestResult {
    let (mut doc, _) = from_str(FILE)?;
    let RegionBody::Selector(spec) = &mut doc.sections[0].regions[0].body else {
        return Err("selector 영역이 아님".into());
    };
    spec.pins = Some(SelectorPins { selector_version: "v2".into(), catalog_sha256: "cd34".into(), extra: String::new() });
    spec.inputs.push(("support_span_mm".into(), "1 m".into()));
    let text = to_string(&doc)?;
    let back = selector(&text)?;
    assert_eq!(back.inputs.last(), Some(&("support_span_mm".to_owned(), "1 m".to_owned())));
    // 새 핀 값에는 옛 핀의 모르는 키(later)가 따라오지 않는다.
    assert!(text.contains("\"cd34\"") && !text.contains("\"later\""), "{text}");
    Ok(())
}

#[test]
fn p5_bad_selector_regions_are_errors_not_panics() {
    let wrap = |region: &str| {
        format!(r#"{{"id":"d","meta":{{"format_version":{{"major":1,"minor":7}}}},"sections":[{{"id":"s","kind":"flow","regions":[{region}],"children":[]}}]}}"#)
    };
    for region in [
        r#"{"id":"R","type":"selector","inputs":{}}"#,
        r#"{"id":"R","type":"selector","tool_id":"t","inputs":{"a":1}}"#,
        r#"{"id":"R","type":"selector","tool_id":"t","inputs":[]}"#,
        r#"{"id":"R","type":"selector","tool_id":"t","pins":{"selector_version":"v"}}"#,
        r#"{"id":"R","type":"selector","tool_id":"t","pins":3}"#,
        r#"{"id":"R","type":"selector","tool_id":7}"#,
    ] {
        assert!(matches!(from_str(&wrap(region)), Err(Error::Invalid { .. })), "{region}");
    }
}

// R0685 판 1.7: 쓴 줄 `used`·선정 이유 `reason`. 키 순서는 pins 다음에 used, reason 이고 모르는 키(영역·쓴 줄 안)는 그 뒤에 그대로 남는다.
const EVIDENCE_REGION: &str = r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"matbook","inputs":{"load":"5 kN"},"pins":{"selector_version":"v1","catalog_sha256":"ab"},"used":[{"table":"치수","table_index":0,"row":3,"columns":["호칭","내경"],"cells":["P10","9.80"]},{"table":"","table_index":2,"row":0,"columns":[],"cells":[]}],"reason":"축 외경 9.8 에 맞음"}"#;

fn evidence_file(region: &str) -> String {
    format!(r#"{{"id":"d","meta":{{"format_version":{{"major":1,"minor":7}}}},"sections":[{{"id":"s","kind":"flow","regions":[{region}],"children":[]}}]}}"#)
}

fn region_json(text: &str) -> Result<serde_json::Value, Box<dyn StdError>> {
    let v: serde_json::Value = serde_json::from_str(text)?;
    Ok(v["sections"][0]["regions"][0].clone())
}

#[test]
fn r0685_used_and_reason_read_and_write_in_fixed_key_order() -> TestResult {
    let (doc, warnings) = from_str(&evidence_file(EVIDENCE_REGION))?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let RegionBody::Selector(spec) = &doc.sections[0].regions[0].body else { return Err("selector 아님".into()) };
    assert_eq!(spec.reason, "축 외경 9.8 에 맞음");
    assert_eq!(spec.used.len(), 2);
    let u = &spec.used[0];
    assert_eq!((u.table.as_str(), u.table_index, u.row), ("치수", 0, 3));
    assert_eq!((u.columns.as_slice(), u.cells.as_slice()), (["호칭".to_owned(), "내경".to_owned()].as_slice(), ["P10".to_owned(), "9.80".to_owned()].as_slice()), "칸 값은 글 그대로(9.80 이 9.8 이 되지 않는다)");
    // 되쓰기: 키 순서가 pins → used → reason, 쓴 줄 안은 table, table_index, row, columns, cells.
    let text = to_string(&doc)?;
    let region = region_json(&text)?;
    let keys: Vec<&str> = region.as_object().ok_or("객체 아님")?.keys().map(String::as_str).collect();
    assert_eq!(keys, ["id", "type", "calc_on", "tool_id", "inputs", "pins", "used", "reason"]);
    let row_keys: Vec<&str> = region["used"][0].as_object().ok_or("객체 아님")?.keys().map(String::as_str).collect();
    assert_eq!(row_keys, ["table", "table_index", "row", "columns", "cells"]);
    assert_eq!(region["used"][0]["cells"][1], "9.80");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등이 아님");
    Ok(())
}

#[test]
fn r0685_empty_used_and_reason_write_no_keys_and_old_documents_are_unchanged() -> TestResult {
    // 1.7 이전 꼴(키 없음)은 열어도 경고가 없고, 되쓰면 used·reason 이 생기지 않는다. 빈 배열·빈 글·null 도 키 없이 돌아온다.
    for region in [
        r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{}}"#,
        r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{},"used":[],"reason":""}"#,
        r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{},"used":null}"#,
    ] {
        let (doc, warnings) = from_str(&evidence_file(region))?;
        assert!(warnings.is_empty(), "{warnings:?}");
        let out = region_json(&to_string(&doc)?)?;
        assert!(out.get("used").is_none() && out.get("reason").is_none(), "{out}");
    }
    // 같은 문서를 정리된 글로 두 번 써도 같다.
    let (doc, _) = from_str(&evidence_file(r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{}}"#))?;
    assert_eq!(to_string(&from_str(&to_string(&doc)?)?.0)?, to_string(&doc)?);
    Ok(())
}

#[test]
fn r0685_older_minor_documents_open_and_newer_unknown_keys_are_kept() -> TestResult {
    // 1.6 문서: 열린다(OlderVersion 경고만), used·reason 은 비어 있다.
    let old = evidence_file(r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{}}"#).replace("\"minor\":7", "\"minor\":6");
    let (doc, warnings) = from_str(&old)?;
    assert!(warnings.iter().all(|w| matches!(w, Warning::OlderVersion { .. })), "{warnings:?}");
    let RegionBody::Selector(spec) = &doc.sections[0].regions[0].body else { return Err("selector 아님".into()) };
    assert!(spec.used.is_empty() && spec.reason.is_empty());
    // 쓴 줄 안·영역의 모르는 키(1.8 이후가 더할 것)는 영역 extra 로 남아 되써진다.
    let future = evidence_file(&EVIDENCE_REGION.replace("\"reason\"", "\"later\":{\"b\":1,\"a\":2},\"reason\""));
    let (doc, warnings) = from_str(&future)?;
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { keys, .. } if keys == &["later"])), "{warnings:?}");
    let back = region_json(&to_string(&doc)?)?;
    assert_eq!(back["later"], serde_json::json!({"b": 1, "a": 2}));
    assert_eq!(back["reason"], "축 외경 9.8 에 맞음");
    Ok(())
}

#[test]
fn r0685_bad_used_shapes_are_rejected_without_echoing_values() -> TestResult {
    for (used, why) in [
        (r#""P10""#, "used"),
        (r#"["P10"]"#, "used"),
        (r#"[{"table":"t","table_index":-1,"row":0,"columns":[],"cells":[]}]"#, "table_index"),
        (r#"[{"table":"t","table_index":0,"row":1.5,"columns":[],"cells":[]}]"#, "row"),
        (r#"[{"table":7,"table_index":0,"row":0,"columns":[],"cells":[]}]"#, "table"),
        (r#"[{"table":"비밀값","table_index":0,"row":0,"columns":"x","cells":[]}]"#, "columns"),
        (r#"[{"table":"비밀값","table_index":0,"row":0,"columns":[],"cells":[1]}]"#, "cells"),
        (r#"[{"table":"비밀값","table_index":0,"row":0,"columns":[]}]"#, "cells"),
    ] {
        let text = evidence_file(&format!(r#"{{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{{}},"used":{used}}}"#));
        let err = from_str(&text).err().ok_or_else(|| format!("거절되어야 한다: {used}"))?;
        let msg = err.to_string();
        assert!(matches!(err, Error::Invalid { .. }) && msg.contains(why), "{used}: {msg}");
        assert!(!msg.contains("비밀값"), "오류 글에 문서 값이 실렸다: {msg}");
    }
    let bad_reason = evidence_file(r#"{"id":"R","type":"selector","calc_on":true,"tool_id":"t","inputs":{},"reason":3}"#);
    assert!(from_str(&bad_reason).is_err());
    Ok(())
}
