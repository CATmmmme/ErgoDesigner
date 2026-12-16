//! Codex 1차 검토 6건(briefs/p1-file-review.out)의 재현 시험 — 입력은 검토문 그대로.
use pad_core::{DocMeta, Document, Region, RegionBody, Section, SectionKind};
use pad_file::{from_str, read, to_string, write};
use serde_json::Value;
use std::{error::Error as StdError, fs, path::PathBuf, thread};

type TestResult = Result<(), Box<dyn StdError>>;

fn wrap(regions: &str) -> String {
    format!(
        r#"{{"meta":{{"format_version":{{"major":1,"minor":7}}}},"sections":[{{"id":"s","kind":"flow","regions":{regions},"children":[]}}]}}"#
    )
}

fn regions_of(text: &str) -> Result<Vec<Value>, Box<dyn StdError>> {
    let v: Value = serde_json::from_str(text)?;
    Ok(v["sections"][0]["regions"].as_array().ok_or("regions 없음")?.clone())
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: source.into() }, extra: String::new(), ..Default::default() }
}

fn doc_of(regions: Vec<Region>) -> Document {
    Document {
        id: "d".into(),
        meta: DocMeta { title: "t".into(), format_version: pad_file::FORMAT_VERSION, ..DocMeta::default() },
        sections: vec![Section { id: "s".into(), name: None, kind: SectionKind::Flow, regions, children: vec![], extra: String::new(), ..Default::default() }],
        board: String::new(),
    }
}

// ---- 1. 동시 저장이 임시 파일을 공유 ----
#[test]
fn r1_concurrent_saves_to_one_path_never_corrupt_the_file() -> TestResult {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-review1-concurrent");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    let big = doc_of((0..400).map(|i| math(&format!("r{i}"), "sigma_b := M * c / I")).collect());
    let small = doc_of(vec![math("r", "a := 1")]);
    write(&path, &small)?;
    thread::scope(|s| {
        for t in 0..8 {
            let (path, big, small) = (&path, &big, &small);
            s.spawn(move || {
                for i in 0..150 {
                    // 동시 rename 이 운영체제에서 거부될 수 있어 Err 는 허용, 결과 파일만 본다
                    let _ = write(path, if (i + t) % 2 == 0 { big } else { small });
                }
            });
        }
    });
    let (back, _) = read(&path)?;
    assert!(back == big || back == small, "저장 결과가 두 문서 어느 쪽도 아님");
    assert_eq!(fs::read_dir(&d)?.count(), 1, "임시 파일이 남음");
    Ok(())
}

#[test]
fn r1_save_never_opens_someone_elses_temp_file() -> TestResult {
    // 옛 구현의 임시 이름(<이름>.<pid>.tmp)에 남의 쓰기 중 파일이 있는 상황
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-review1-foreign-tmp");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let foreign = d.join(format!("a.odpad.{}.tmp", std::process::id()));
    fs::write(&foreign, "남의 쓰기 중 내용")?;
    write(d.join("a.odpad"), &doc_of(vec![math("r", "a := 1")]))?;
    assert_eq!(fs::read_to_string(&foreign)?, "남의 쓰기 중 내용");
    assert_eq!(fs::read_dir(&d)?.count(), 2);
    Ok(())
}

// ---- 2. 중복 id 중 일부에만 모르는 키 ----
#[test]
fn r2_duplicate_ids_unknown_key_stays_on_its_own_node() -> TestResult {
    let text = wrap(r#"[{"id":"r","type":"math","source":"a"},{"id":"r","type":"math","source":"b","layout":{"x":10}}]"#);
    let out = to_string(&from_str(&text)?.0)?;
    let regions = regions_of(&out)?;
    assert!(regions[0].get("layout").is_none(), "{out}");
    assert_eq!(regions[1]["layout"]["x"], 10, "{out}");
    Ok(())
}

// ---- 3. id 변경·삭제 뒤 id 재사용 ----
#[test]
fn r3_id_change_keeps_unknown_keys() -> TestResult {
    let text = wrap(r#"[{"id":"r1","type":"math","source":"a","layout":{"x":10}}]"#);
    let (mut doc, _) = from_str(&text)?;
    doc.sections[0].regions[0].id = "r2".into();
    let regions = regions_of(&to_string(&doc)?)?;
    assert_eq!(regions[0]["id"], "r2");
    assert_eq!(regions[0]["layout"]["x"], 10);
    Ok(())
}

#[test]
fn r3_deleted_regions_keys_do_not_attach_to_a_new_region_with_the_same_id() -> TestResult {
    let text = wrap(r#"[{"id":"r1","type":"math","source":"a","layout":{"x":10}}]"#);
    let (mut doc, _) = from_str(&text)?;
    doc.sections[0].regions.remove(0);
    doc.sections[0].regions.push(math("r1", "b"));
    let out = to_string(&doc)?;
    assert!(!out.contains("layout"), "{out}");
    Ok(())
}

// ---- 4. 모르는 영역의 변경된 id·calc_on ----
#[test]
fn r4_unknown_region_saves_current_id_and_calc_on() -> TestResult {
    let text = wrap(r#"[{"id":"u","type":"plot3","calc_on":true,"z":1}]"#);
    let (mut doc, _) = from_str(&text)?;
    let mut copy = doc.sections[0].regions[0].clone();
    copy.id = "u2".into();
    copy.calc_on = false;
    doc.sections[0].regions.push(copy);
    let regions = regions_of(&to_string(&doc)?)?;
    assert_eq!(regions[0]["id"], "u");
    assert_eq!(regions[1]["id"], "u2");
    assert_eq!(regions[1]["calc_on"], false);
    assert_eq!(regions[1]["z"], 1);
    Ok(())
}

// ---- 5. 큰 정수·숫자 표기 ----
#[test]
fn r5_unknown_numbers_keep_their_original_text() -> TestResult {
    let text = wrap(r#"[{"id":"u","type":"plot3","big":18446744073709551617,"e":1e5,"f":1.50,"neg":-9223372036854775809},{"id":"m","type":"math","source":"a","k":123456789012345678901234567890}]"#);
    let out = to_string(&from_str(&text)?.0)?;
    for lit in ["18446744073709551617", "1.50", "-9223372036854775809", "123456789012345678901234567890"] {
        assert!(out.contains(lit), "{lit} 가 사라짐:\n{out}");
    }
    // 지수 표기는 serde_json 파서가 `1e+5` 로 정규화한다 — 값은 같고 큰 정수·소수 자릿수는 글자 그대로다.
    assert!(out.contains("1e5") || out.contains("1e+5"), "{out}");
    Ok(())
}

// ---- 6. format_version 안의 모르는 키 ----
#[test]
fn r6_unknown_key_inside_format_version_is_kept_and_warned() -> TestResult {
    let text = r#"{"meta":{"format_version":{"major":1,"minor":7,"future_flag":true}},"sections":[]}"#;
    let (doc, warnings) = from_str(text)?;
    assert!(warnings.iter().any(|w| w.to_string().contains("future_flag")), "{warnings:?}");
    let v: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(v["meta"]["format_version"]["future_flag"], true);
    assert_eq!(v["meta"]["format_version"]["minor"], 7);
    Ok(())
}
