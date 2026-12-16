//! `batch` op JSON(secops 2차): 안쪽 op 를 앞 op 가 적용된 문서 위에서 차례로 해석한다 — 뒤 op 가 앞 op 를 덮지 않고, 중간 실패는 묶음 전체를 거절한다.
use pad_core::{Document, RegionBody, apply_op};
use pad_file::from_str;
use pad_file::opjson::{find_section, parse_op};
use serde_json::{Value, json};
use std::error::Error as StdError;

type TestResult = Result<(), Box<dyn StdError>>;

fn doc() -> Result<Document, Box<dyn StdError>> {
    let raw = json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 3}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": [{"id": "r1", "type": "math", "source": "a := 2 m"}], "children": []}]
    });
    Ok(from_str(&raw.to_string())?.0)
}

fn run(doc: &mut Document, ops: Value) -> Result<(), String> {
    let (edit, _) = parse_op(doc, &json!({"op": "batch", "ops": ops}), None).map_err(|e| e.msg)?;
    apply_op(doc, edit).map(|_| ()).map_err(|e| e.to_string())
}

fn source(doc: &Document) -> Option<String> {
    match &find_section(&doc.sections, "s1")?.regions.first()?.body {
        RegionBody::Math { source } => Some(source.clone()),
        _ => None,
    }
}

#[test]
fn regression_later_section_op_does_not_restore_earlier_region_edit() -> TestResult {
    let mut d = doc()?;
    run(&mut d, json!([{"op": "set_source", "region": "r1", "source": "a := 9 m"}, {"op": "set_section_name", "section": "s1", "name": "새 이름"}]))?;
    assert_eq!(source(&d).as_deref(), Some("a := 9 m"), "이름 바꾸기가 앞 편집을 되돌리면 안 된다");
    assert_eq!(find_section(&d.sections, "s1").and_then(|s| s.name.as_deref()), Some("새 이름"));
    Ok(())
}

#[test]
fn regression_later_area_op_keeps_earlier_protection() -> TestResult {
    let mut d = doc()?;
    run(&mut d, json!([{"op": "set_area", "section": "s1", "protected": true}, {"op": "set_area", "section": "s1", "collapsed": true}]))?;
    let area = find_section(&d.sections, "s1").ok_or("s1")?.area;
    assert!(area.protected && area.collapsed, "{area:?}");
    Ok(())
}

#[test]
fn edge_batch_ops_run_the_protection_check_one_by_one() -> TestResult {
    let mut d = doc()?;
    let err = run(&mut d, json!([{"op": "set_area", "section": "s1", "protected": true}, {"op": "set_source", "region": "r1", "source": "a := 9 m"}])).err().ok_or("보호 구역 안 편집은 거절")?;
    assert!(err.contains("보호"), "{err}");
    assert_eq!(source(&d).as_deref(), Some("a := 2 m"));
    assert!(!find_section(&d.sections, "s1").ok_or("s1")?.area.protected, "중간 실패는 묶음 전체를 적용 전으로 둔다");
    Ok(())
}

#[test]
fn edge_middle_failure_leaves_document_untouched_and_nested_batch_is_refused() -> TestResult {
    let mut d = doc()?;
    assert!(run(&mut d, json!([{"op": "set_source", "region": "r1", "source": "a := 9 m"}, {"op": "set_source", "region": "없음", "source": "x := 1"}, {"op": "set_section_name", "section": "s1", "name": "n"}])).is_err());
    assert_eq!(source(&d).as_deref(), Some("a := 2 m"));
    let err = parse_op(&d, &json!({"op": "batch", "ops": [{"op": "batch", "ops": []}]}), None).err().ok_or("중첩 묶음은 거절")?;
    assert_eq!(err.code, "bad_ops");
    Ok(())
}
