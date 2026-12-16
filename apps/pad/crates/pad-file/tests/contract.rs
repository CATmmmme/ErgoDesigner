//! design-plan 2.2절 계약 시험 — 구현자 시험(file.rs)과 따로, 규칙 문장에서 출발한다.
use pad_core::{DocMeta, Document, Region, RegionBody, Section, SectionKind};
use pad_file::{Error, Warning, from_str, read, to_string, write};
use serde_json::Value;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-contract", name)
}

fn doc(sections: Vec<Section>) -> Document {
    Document {
        id: "d".into(),
        meta: DocMeta { title: "t".into(), format_version: pad_file::FORMAT_VERSION, units_system: "SI".into(), ..DocMeta::default() },
        sections,
        board: String::new(),
    }
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: source.into() }, extra: String::new(), ..Default::default() }
}

fn section(id: &str, regions: Vec<Region>, children: Vec<Section>) -> Section {
    Section { id: id.into(), name: None, kind: SectionKind::Flow, regions, children, extra: String::new(), ..Default::default() }
}

const MIN: &str = r#""meta":{"format_version":{"major":1,"minor":1}}"#;

// ---- 출력 형식 ----

#[test]
fn output_has_no_bom_no_cr_two_space_indent() -> TestResult {
    let d = doc(vec![section("s", vec![math("r", "a := 1\r\nb")], vec![])]);
    let text = to_string(&d)?;
    assert!(!text.starts_with('\u{feff}'));
    assert!(!text.contains('\r'), "source 안 CR 도 이스케이프돼야 함");
    assert!(text.ends_with("}\n"));
    for line in text.lines().skip(1) {
        let lead = line.len() - line.trim_start_matches(' ').len();
        assert_eq!(lead % 2, 0, "들여쓰기가 2칸 배수가 아님: {line:?}");
        assert!(!line.starts_with('\t'));
    }
    let path = dir("bytes")?.join("a.odpad");
    write(&path, &d)?;
    let bytes = fs::read(&path)?;
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]) && !bytes.contains(&b'\r'));
    Ok(())
}

#[test]
fn writing_twice_gives_identical_bytes() -> TestResult {
    let d = doc(vec![section("s", vec![math("r", "x := 1")], vec![section("c", vec![], vec![])])]);
    let p = dir("twice")?.join("a.odpad");
    write(&p, &d)?;
    let first = fs::read(&p)?;
    write(&p, &d)?;
    assert_eq!(first, fs::read(&p)?);
    write(&p, &read(&p)?.0)?;
    assert_eq!(first, fs::read(&p)?);
    Ok(())
}

#[test]
fn key_order_is_fixed_regardless_of_input_order() -> TestResult {
    let a = r#"{"id":"d","meta":{"title":"t","units_system":"SI","format_version":{"major":1,"minor":1}},"sections":[{"id":"s","name":"n","kind":"flow","children":[],"regions":[{"id":"r","type":"math","calc_on":true,"source":"a"}]}]}"#;
    let b = r#"{"sections":[{"regions":[{"source":"a","calc_on":true,"type":"math","id":"r"}],"children":[],"kind":"flow","name":"n","id":"s"}],"meta":{"format_version":{"minor":1,"major":1},"units_system":"SI","title":"t"},"id":"d"}"#;
    assert_eq!(to_string(&from_str(a)?.0)?, to_string(&from_str(b)?.0)?);
    Ok(())
}

// ---- 식은 source 한 줄 ----

#[test]
fn math_region_stores_only_source_text() -> TestResult {
    let text = to_string(&doc(vec![section("s", vec![math("r", "sigma_b := M * c / I")], vec![])]))?;
    let v: Value = serde_json::from_str(&text)?;
    let region = &v["sections"][0]["regions"][0];
    assert_eq!(region["source"], "sigma_b := M * c / I");
    let mut keys: Vec<&str> = region.as_object().ok_or("객체 아님")?.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["calc_on", "id", "source", "type"], "AST·결과·LaTeX 키가 섞임");
    for forbidden in ["ast", "latex", "result", "value"] {
        assert!(!text.to_lowercase().contains(&format!("\"{forbidden}\"")), "{forbidden}");
    }
    Ok(())
}

// ---- 원자 저장 ----

#[test]
fn no_temp_files_after_success_overwrite() -> TestResult {
    let d = dir("atomic-ok")?;
    let p = d.join("a.odpad");
    for i in 0..3 {
        write(&p, &doc(vec![section("s", vec![math("r", &format!("a := {i}"))], vec![])]))?;
    }
    let names: Vec<_> = fs::read_dir(&d)?.map(|e| e.map(|e| e.file_name())).collect::<Result<_, _>>()?;
    assert_eq!(names, ["a.odpad"]);
    Ok(())
}

#[test]
fn encode_failure_keeps_original_bytes_and_no_temp() -> TestResult {
    let d = dir("atomic-fail")?;
    let p = d.join("a.odpad");
    write(&p, &doc(vec![section("s", vec![math("r", "a := 1")], vec![])]))?;
    let before = fs::read(&p)?;
    let mut bad = doc(vec![section("s", vec![math("r", "a := 2")], vec![])]);
    bad.meta.root_extra = "{깨짐".into();
    assert!(write(&p, &bad).is_err());
    assert_eq!(before, fs::read(&p)?);
    assert_eq!(fs::read_dir(&d)?.count(), 1);
    Ok(())
}

#[cfg(windows)]
#[test]
fn replace_failure_on_readonly_target_keeps_original_and_no_temp() -> TestResult {
    let d = dir("atomic-ro")?;
    let p = d.join("a.odpad");
    write(&p, &doc(vec![section("s", vec![math("r", "a := 1")], vec![])]))?;
    let before = fs::read(&p)?;
    let mut perm = fs::metadata(&p)?.permissions();
    perm.set_readonly(true);
    fs::set_permissions(&p, perm)?;
    let res = write(&p, &doc(vec![section("s", vec![math("r", "a := 2")], vec![])]));
    let mut perm = fs::metadata(&p)?.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(&p, perm)?;
    assert!(res.is_err(), "읽기 전용 대상 교체가 성공함");
    assert_eq!(before, fs::read(&p)?);
    assert_eq!(fs::read_dir(&d)?.count(), 1, "임시 파일이 남음");
    Ok(())
}

// ---- 판 ----

fn versioned(major: u32, minor: u32, extra_root: &str) -> String {
    format!(
        r#"{{"id":"d","meta":{{"title":"t","format_version":{{"major":{major},"minor":{minor}}},"units_system":"SI"}},"sections":[{{"id":"s","kind":"flow","regions":[{{"id":"r1","type":"math","calc_on":true,"source":"a := 1"}},{{"id":"r2","type":"hologram","calc_on":true,"payload":{{"z":1,"a":[3,2,1]}}}}],"children":[],"future_key":{{"k":"v"}}}}]{extra_root}}}"#
    )
}

#[test]
fn newer_major_is_rejected_and_file_is_untouched() -> TestResult {
    let p = dir("major")?.join("a.odpad");
    fs::write(&p, versioned(2, 0, ""))?;
    let before = fs::read(&p)?;
    assert!(matches!(read(&p), Err(Error::UnsupportedMajor { file: (2, 0) })));
    assert_eq!(before, fs::read(&p)?);
    Ok(())
}

#[test]
fn newer_minor_opens_with_warning_and_unknowns_survive_edit_of_other_region() -> TestResult {
    let (mut d, warnings) = from_str(&versioned(1, 11, r#","styles":{"b":1,"a":2}"#))?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 11) }));
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { kind, .. } if kind == "hologram")));
    d.sections[0].regions[0].body = RegionBody::Math { source: "a := 99".into() };
    let p = dir("minor")?.join("a.odpad");
    write(&p, &d)?;
    let raw = fs::read_to_string(&p)?;
    let v: Value = serde_json::from_str(&raw)?;
    assert_eq!(v["sections"][0]["regions"][0]["source"], "a := 99");
    assert_eq!(v["sections"][0]["regions"][1]["payload"], serde_json::json!({"z":1,"a":[3,2,1]}));
    assert_eq!(v["sections"][0]["future_key"], serde_json::json!({"k":"v"}));
    assert_eq!(v["styles"], serde_json::json!({"b":1,"a":2}));
    assert!(raw.find("\"z\"") < raw.find("\"a\": ["), "모르는 객체 안 키 순서가 바뀜");
    let (_, again) = read(&p)?;
    assert!(again.iter().any(|w| matches!(w, Warning::UnknownRegion { .. })));
    Ok(())
}

#[test]
fn older_version_opens_and_save_upgrades_to_current() -> TestResult {
    let (d, warnings) = from_str(&versioned(0, 5, ""))?;
    assert!(warnings.contains(&Warning::OlderVersion { file: (0, 5) }));
    let v: Value = serde_json::from_str(&to_string(&d)?)?;
    let fv = &v["meta"]["format_version"];
    assert_eq!((fv["major"].as_u64(), fv["minor"].as_u64()), (Some(1), Some(7)));
    Ok(())
}

// ---- 경계 ----

#[test]
fn empty_document_roundtrips() -> TestResult {
    let d = doc(vec![]);
    let (back, w) = from_str(&to_string(&d)?)?;
    assert_eq!(back, d);
    assert!(w.is_empty());
    Ok(())
}

#[test]
fn hangul_emoji_and_control_chars_roundtrip() -> TestResult {
    let nasty = "한글 😀 𝛼 \u{1}\u{7}\u{1f}\t\n\r\"\\/ \u{2028}\u{0}끝";
    let mut s = section("한글-id", vec![math("r😀", nasty)], vec![]);
    s.name = Some(nasty.into());
    let mut d = doc(vec![s]);
    d.meta.title = nasty.into();
    let text = to_string(&d)?;
    assert!(!text.contains('\r') && !text.contains('\t'));
    assert!(text.chars().all(|c| c == '\n' || !c.is_control()), "제어 문자가 이스케이프되지 않고 그대로 나감");
    let (back, _) = from_str(&text)?;
    assert_eq!(back, d);
    let p = dir("nasty")?.join("a.odpad");
    write(&p, &d)?;
    assert_eq!(read(&p)?.0, d);
    Ok(())
}

#[test]
fn large_document_4000_regions_roundtrip() -> TestResult {
    let regions = (0..4000).map(|i| math(&format!("r{i}"), &format!("v{i} := {i} * 2"))).collect();
    let d = doc(vec![section("s", regions, vec![])]);
    let p = dir("large")?.join("a.odpad");
    write(&p, &d)?;
    let (back, w) = read(&p)?;
    assert_eq!(back, d);
    assert!(w.is_empty());
    assert_eq!(to_string(&back)?, fs::read_to_string(&p)?);
    Ok(())
}

// ---- 잘못된 입력 ----

#[test]
fn truncated_json_never_panics() -> TestResult {
    let full = to_string(&doc(vec![section("한", vec![math("r", "a := 1")], vec![])]))?;
    let body = full.trim_end();
    for (i, _) in body.char_indices() {
        assert!(from_str(&body[..i]).is_err(), "잘린 입력({i}바이트)이 성공함");
    }
    Ok(())
}

#[test]
fn malformed_structures_are_errors() {
    let cases = [
        "[]".to_string(),
        "[{\"meta\":{}}]".to_string(),
        "null".to_string(),
        "\"문자열\"".to_string(),
        "42".to_string(),
        r#"{"sections":[]}"#.to_string(),
        r#"{"meta":{"title":"t"},"sections":[]}"#.to_string(),
        r#"{"meta":{"format_version":"1.0"},"sections":[]}"#.to_string(),
        r#"{"meta":{"format_version":1},"sections":[]}"#.to_string(),
        r#"{"meta":{"format_version":{"major":"1","minor":1}},"sections":[]}"#.to_string(),
        r#"{"meta":{"format_version":{"major":1}},"sections":[]}"#.to_string(),
        format!(r#"{{{MIN},"sections":[{{"id":"s","kind":"flow","regions":[{{"id":"r","calc_on":true,"source":"a"}}],"children":[]}}]}}"#),
        format!(r#"{{{MIN},"sections":[{{"id":"s","kind":"flow","regions":[{{"id":"r","type":7}}],"children":[]}}]}}"#),
        format!(r#"{{{MIN},"sections":[{{"id":"s","kind":"flow","regions":[{{"id":"r","type":"math"}}],"children":[]}}]}}"#),
    ];
    for c in &cases {
        assert!(from_str(c).is_err(), "오류여야 함: {c}");
    }
}

// ---- 중첩 깊이: 쓴 파일은 같은 앱이 다시 열 수 있어야 한다 ----

fn nested(levels: usize) -> Document {
    let mut s = section(&format!("s{}", levels - 1), vec![math("r", "a := 1")], vec![]);
    for i in (0..levels - 1).rev() {
        s = section(&format!("s{i}"), vec![], vec![s]);
    }
    doc(vec![s])
}

#[test]
fn deeply_nested_sections_200_write_is_rejected_and_original_untouched() -> TestResult {
    let d = dir("deep200")?;
    let path = d.join("a.odpad");
    write(&path, &doc(vec![section("s", vec![math("r", "a := 1")], vec![])]))?;
    let before = fs::read(&path)?;

    let deep = nested(200);
    assert!(matches!(to_string(&deep), Err(Error::Invalid { .. })));
    let err = write(&path, &deep).map(|_| ()).unwrap_err();
    assert!(matches!(err, Error::Invalid { .. }));
    assert!(err.to_string().contains("섹션 중첩이 너무 깊음"), "{err}");
    assert_eq!(fs::read(&path)?, before);
    assert_eq!(fs::read_dir(&d)?.count(), 1, "임시 파일이 남음");

    let fresh = d.join("new.odpad");
    assert!(write(&fresh, &deep).is_err());
    assert!(!fresh.exists());
    assert_eq!(fs::read_dir(&d)?.count(), 1, "임시 파일이 남음");
    Ok(())
}

#[test]
fn deepest_writable_nesting_roundtrips_and_one_more_is_rejected() -> TestResult {
    // 한도 유도: encode.rs MAX_JSON_DEPTH(127) → 영역이 있는 섹션은 5+2n ≤ 127 → n ≤ 61 → 62단
    let max = nested(62);
    let (back, warnings) = from_str(&to_string(&max)?)?;
    assert_eq!(back, max);
    assert!(warnings.is_empty());
    assert!(matches!(to_string(&nested(63)), Err(Error::Invalid { .. })));

    // 영역이 없는 맨 끝 섹션도 같은 단수까지(빈 children 배열이 4+2n)
    let mut s = section("leaf", vec![], vec![]);
    for i in (0..61).rev() {
        s = section(&format!("s{i}"), vec![], vec![s]);
    }
    let empty_leaf = doc(vec![s]);
    assert_eq!(from_str(&to_string(&empty_leaf)?)?.0, empty_leaf);
    Ok(())
}

#[test]
fn reading_too_deep_file_says_sections_nest_too_deep() {
    let n = 200;
    let text = format!(
        "{{{MIN},\"sections\":{}[]{}}}",
        r#"[{"id":"s","kind":"flow","regions":[],"children":"#.repeat(n),
        "}]".repeat(n)
    );
    let err = from_str(&text).map(|_| ()).unwrap_err();
    assert!(matches!(err, Error::Invalid { .. }), "{err}");
    assert!(err.to_string().contains("섹션 중첩이 너무 깊음"), "{err}");
}

#[test]
fn text_body_depth_counts_toward_the_same_limit() -> TestResult {
    // 최상위 섹션의 영역 객체는 JSON 5단 → 본문 배열은 122겹까지가 127단
    let text_doc = |arrays: usize| {
        let body = format!("{}0{}", "[".repeat(arrays), "]".repeat(arrays));
        let mut d = nested(1);
        d.sections[0].regions = vec![Region { id: "t".into(), calc_on: true, show_steps: false, body: RegionBody::Text(body), extra: String::new(), ..Default::default() }];
        d
    };
    let ok = text_doc(122);
    assert_eq!(from_str(&to_string(&ok)?)?.0, ok);
    assert!(matches!(to_string(&text_doc(123)), Err(Error::Invalid { .. })));
    Ok(())
}
