//! meta.page(용지 방향, 파일 판 1.1~): 왕복·없는 칸·모르는 값·모르는 키 보존·저널.
use pad_core::{DocMeta, Document, EditOp, Orientation, apply_op};
use pad_file::{FORMAT_VERSION, Journal, Warning, from_str, to_string};
use serde_json::Value;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn file(meta_tail: &str, minor: u32) -> String {
    format!(r#"{{"id":"d","meta":{{"title":"t","format_version":{{"major":1,"minor":{minor}}},"units_system":"SI"{meta_tail}}},"sections":[]}}"#)
}

fn page_of(doc: &Document) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str::<Value>(&to_string(doc)?)?["meta"]["page"].clone())
}

#[test]
fn golden_format_version_is_1_4_because_show_steps_is_a_new_key() {
    assert_eq!(FORMAT_VERSION, (1, 7));
}

#[test]
fn regression_landscape_roundtrips_through_text() -> TestResult {
    let doc = Document { id: "d".into(), meta: DocMeta { orientation: Orientation::Landscape, format_version: FORMAT_VERSION, ..DocMeta::default() }, sections: vec![], board: String::new() };
    let text = to_string(&doc)?;
    assert!(text.contains("\"page\": {\n      \"size\": \"A4\",\n      \"orientation\": \"landscape\"\n    }"), "{text}");
    let (back, warnings) = from_str(&text)?;
    assert_eq!(back, doc);
    assert!(warnings.is_empty(), "{warnings:?}");
    Ok(())
}

#[test]
fn edge_missing_page_is_portrait_and_saving_adds_it() -> TestResult {
    // 1.0 파일(page 없음): 세로로 열리고 옛 판 경고 하나뿐, 저장하면 page 가 생기고 1.1 로 올라간다.
    let (doc, warnings) = from_str(&file("", 0))?;
    assert_eq!(doc.meta.orientation, Orientation::Portrait);
    assert_eq!(warnings, vec![Warning::OlderVersion { file: (1, 0) }]);
    let v: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(v["meta"]["page"], serde_json::json!({"size": "A4", "orientation": "portrait"}));
    assert_eq!(v["meta"]["format_version"]["minor"], 7);
    // 1.1 파일인데 orientation 칸만 없어도 세로, 경고 없음.
    let (doc, warnings) = from_str(&file(r#","page":{"size":"A4"}"#, 7))?;
    assert_eq!(doc.meta.orientation, Orientation::Portrait);
    assert!(warnings.is_empty(), "{warnings:?}");
    Ok(())
}

#[test]
fn edge_unknown_orientation_warns_and_opens_portrait() -> TestResult {
    for bad in [r#""diagonal""#, "3", r#""Landscape""#] {
        let (doc, warnings) = from_str(&file(&format!(r#","page":{{"size":"A4","orientation":{bad}}}"#), 7))?;
        assert_eq!(doc.meta.orientation, Orientation::Portrait, "{bad}");
        assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownPageValue { key, .. } if key == "orientation")), "{bad}: {warnings:?}");
        assert_eq!(page_of(&doc)?["orientation"], "portrait", "{bad}: 저장은 세로로");
    }
    // 명시한 null 은 없는 칸과 같다.
    let (doc, warnings) = from_str(&file(r#","page":{"orientation":null}"#, 7))?;
    assert_eq!((doc.meta.orientation, warnings.is_empty()), (Orientation::Portrait, true));
    Ok(())
}

#[test]
fn edge_page_that_is_not_an_object_warns_and_opens_portrait() -> TestResult {
    let (doc, warnings) = from_str(&file(r#","page":"landscape""#, 7))?;
    assert_eq!(doc.meta.orientation, Orientation::Portrait);
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownPageValue { key, .. } if key == "page")), "{warnings:?}");
    Ok(())
}

#[test]
fn regression_unknown_size_and_future_keys_inside_page_survive_a_save() -> TestResult {
    // 옛 판이 새 판 파일을 열 때와 같은 길: 모르는 칸은 경고를 띄우고 원문 그대로 되쓴다.
    let (doc, warnings) = from_str(&file(r#","page":{"size":"A3","orientation":"landscape","margins_mm":{"top":20,"left":15}}"#, 7))?;
    // 모르는 크기에서는 방향도 세로로 다룬다(design-plan §2.2) — 쪽 크기는 A4 로 쓰이므로 가로 297×210 이 되면 안 된다. 원문은 저장 때 그대로.
    assert_eq!(doc.meta.orientation, Orientation::Portrait);
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownPageValue { key, value } if key == "size" && value == "\"A3\"")), "{warnings:?}");
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { at, keys } if at == "meta.page" && keys == &["margins_mm"])), "{warnings:?}");
    assert_eq!(
        page_of(&doc)?,
        serde_json::json!({"size": "A3", "orientation": "landscape", "margins_mm": {"top": 20, "left": 15}}),
    );
    Ok(())
}

#[test]
fn edge_non_string_or_empty_size_is_kept_verbatim_and_opens_portrait() -> TestResult {
    // Codex 1차(pad-oneline-page): 빈 문자열·숫자 크기가 저장 때 "A4" 로 바뀌면 안 된다.
    for size in [r#""""#, "5", "[210,297]", "true"] {
        let page = format!(r#"{{"size":{size},"orientation":"landscape"}}"#);
        let (doc, warnings) = from_str(&file(&format!(r#","page":{page}"#), 7))?;
        assert_eq!(doc.meta.orientation, Orientation::Portrait, "{size}");
        assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownPageValue { key, .. } if key == "size")), "{size}: {warnings:?}");
        assert_eq!(page_of(&doc)?, serde_json::from_str::<Value>(&page)?, "{size}: 저장 때 원문 그대로");
    }
    Ok(())
}

#[test]
fn regression_page_is_not_reported_as_an_unknown_meta_key() -> TestResult {
    let (_, warnings) = from_str(&file(r#","page":{"size":"A4","orientation":"landscape"}"#, 7))?;
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { at, .. } if at == "meta")), "{warnings:?}");
    Ok(())
}

#[test]
fn regression_set_page_survives_journal_recovery() -> TestResult {
    let dir = std::env::temp_dir().join(format!("pad-file-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("a.odpad.journal");
    let result = (|| -> TestResult {
        let mut base = from_str(&file("", 2))?.0;
        let mut journal = Journal::start(&path, &base)?;
        let op = EditOp::SetPage { orientation: Orientation::Landscape };
        let inverse = apply_op(&mut base, op.clone())?;
        journal.append(&[op])?;
        journal.append(std::slice::from_ref(&inverse))?; // 되돌리기도 적용된 op 로 남는다
        journal.append(&[EditOp::SetPage { orientation: Orientation::Landscape }])?;
        drop(journal);
        let rec = Journal::recover(&path)?.ok_or("저널이 없음")?;
        assert_eq!((rec.applied, rec.doc.meta.orientation), (3, Orientation::Landscape));
        assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[test]
fn edge_journal_rejects_an_unknown_orientation_op() -> TestResult {
    let dir = std::env::temp_dir().join(format!("pad-file-page-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("b.odpad.journal");
    let result = (|| -> TestResult {
        let base = from_str(&file("", 2))?.0;
        let head = serde_json::json!({"journal": 1, "base": to_string(&base)?}).to_string();
        std::fs::write(&path, format!("{head}\n{{\"op\":\"set_page\",\"orientation\":\"diagonal\"}}\n"))?;
        let rec = Journal::recover(&path)?.ok_or("저널이 없음")?;
        assert_eq!(rec.applied, 0, "모르는 방향 줄은 적용하지 않는다");
        assert!(!rec.warnings.is_empty());
        assert_eq!(rec.doc.meta.orientation, Orientation::Portrait);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}
