//! W6 통합 2단계: 배포용 저장(x6)이 앱 명령(`save_protected_from_web`)에 이어졌는지. 원본은 그대로, 사본에는 식이 없고, 사본을 열면 아래 영역이 원본과 같은 결과를 낸다.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-protect-wire", name)
}

fn math(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "calc_on": true, "source": source})
}

/// 보호 구역(`locked`)의 식은 SECRETS 글이고, 그 아래 구역(`below`)이 그 이름을 읽는다.
const SECRETS: [&str; 2] = ["1234.5 m * 2", "sq_leak / 8"];

fn write(path: &Path) -> TestResult {
    let text = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [
            // 단계 구역(sequential)의 정의는 부모 구역이 읽는다 — 보호 구역은 자식 단계 구역, 그 이름을 읽는 영역은 부모에 둔다.
            {"id": "open", "kind": "flow", "regions": [
                math("o1", "base := 4 m"), math("o2", "use_open := base * 3"), math("b1", "after := half_leak * 2"), math("b2", "turned := turn * 2")
            ], "children": [
                {"id": "locked", "kind": "sequential", "area": {"protected": true}, "regions": [
                    math("l1", &format!("sq_leak := {}", SECRETS[0])), math("l2", &format!("half_leak := {}", SECRETS[1])), math("l3", "turn := 20 °C")
                ], "children": []}
            ]}
        ]});
    fs::write(path, serde_json::to_string_pretty(&text)?)?;
    Ok(())
}

fn text(v: &Value, region: &str) -> String {
    v["results"][region]["text"].as_str().or_else(|| v["results"][region]["error"].as_str()).unwrap_or("").to_owned()
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn names(root: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut all: Vec<String> = fs::read_dir(root)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<_, _>>()?;
    all.sort();
    Ok(all)
}

#[test]
fn golden_protected_save_copy_shows_same_results_without_formulas() -> TestResult {
    let root = dir("golden")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write(&src)?;
    let original = fs::read(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    let before = docs.summary_of(&id)?;
    assert!(text(&before, "b1").starts_with("617.25"), "{before}");
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    let reply = docs.save_protected_from_web(&id, &s(&dest))?;
    assert!(reply["path"].as_str().is_some(), "{reply}");

    assert_eq!(fs::read(&src)?, original, "원본 파일은 바뀌지 않는다");
    assert_eq!(names(&root)?, ["a.odpad", "copy.odpad"], "저널·결과 파일을 만들지 않는다");
    let copy = fs::read_to_string(&dest)?;
    for secret in SECRETS.iter().chain(&["sq_leak :=", "half_leak :="]) {
        assert!(!copy.contains(secret), "사본에 식이 남음: {secret}");
    }
    assert!(copy.contains("\"frozen\""), "{copy}");

    let mut other = Docs::default();
    let cid = other.open(&dest)?["id"].as_str().ok_or("id")?.to_owned();
    let after = other.summary_of(&cid)?;
    assert_eq!(text(&after, "b1"), text(&before, "b1"), "아래 영역은 원본과 같은 결과: {after}");
    assert!(text(&after, "o2").starts_with("12"), "{after}");
    assert_eq!(text(&after, "l2"), text(&before, "l2"), "보호 영역은 저장된 결과가 그대로 보인다");
    assert!(copy.matches("\"frozen\"").count() >= 3);
    assert_eq!(names(&root)?, ["a.odpad", "copy.odpad"], "사본을 열어도 옆 파일을 만들지 않는다");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

/// W7-1: 물결 6 이 쓴 1.5 배포용 사본은 이 앱(1.7)에서 알림 없이 열리고, 저장하면 정적 영역·표지는 그대로 판 숫자만 1.7 이 된다.
#[test]
fn regression_w7_protected_copy_of_1_5_opens_without_notice_and_saves_as_1_7() -> TestResult {
    let root = dir("v15")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    docs.save_protected_from_web(&id, &s(&dest))?;
    let mut copy: Value = serde_json::from_str(&fs::read_to_string(&dest)?)?;
    assert_eq!(copy["meta"]["format_version"]["minor"], 7, "지금 앱의 배포용 사본은 현재 판");
    copy["meta"]["format_version"]["minor"] = json!(5);
    let old = root.join("wave6.odpad");
    fs::write(&old, serde_json::to_string_pretty(&copy)?)?;
    let mut other = Docs::default();
    let opened = other.open(&old)?;
    assert_eq!(opened["warnings"], json!([]), "{opened}");
    let oid = opened["id"].as_str().ok_or("id")?.to_owned();
    assert!(text(&other.summary_of(&oid)?, "b1").starts_with("617.25"), "아래 영역은 저장된 결과를 읽는다");
    other.save(&oid)?;
    let saved: Value = serde_json::from_str(&fs::read_to_string(&old)?)?;
    copy["meta"]["format_version"]["minor"] = json!(7);
    assert_eq!(saved["meta"]["format_version"], copy["meta"]["format_version"]);
    assert_eq!(saved["meta"]["protected"], json!(true));
    assert_eq!(saved["sections"], copy["sections"], "정적 영역은 그대로");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn edge_unreadable_value_below_is_protected_value_error() -> TestResult {
    let root = dir("null")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    docs.save_protected_from_web(&id, &s(&dest))?;
    let mut other = Docs::default();
    let cid = other.open(&dest)?["id"].as_str().ok_or("id")?.to_owned();
    let after = other.summary_of(&cid)?;
    let msg = text(&after, "b2");
    assert!(msg.contains("보호된 영역의 값은 읽을 수 없습니다"), "섭씨처럼 글로 못 굳히는 값은 읽을 때 명시 오류: {after}");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn regression_refuses_without_writing_when_side_files_exist_or_same_file() -> TestResult {
    let root = dir("refuse")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    // 저장 대화상자를 거치지 않은 경로는 받지 않는다.
    assert!(docs.save_protected_from_web(&id, &s(&dest)).is_err());
    assert!(!dest.exists());
    // 같은 파일
    docs.approve_picked(Some(src.clone()), "odpad", true)?;
    let same = docs.save_protected_from_web(&id, &s(&src)).err().ok_or("같은 파일은 거절")?;
    assert!(same.contains("같은 파일"), "{same}");
    // 옆 저널
    fs::write(root.join("copy.odpad.journal"), "old")?;
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    let side = docs.save_protected_from_web(&id, &s(&dest)).err().ok_or("옆 파일이 있으면 거절")?;
    assert!(side.contains("copy.odpad.journal"), "거절 글에 파일 이름: {side}");
    assert!(!dest.exists(), "거절하면 사본을 한 바이트도 쓰지 않는다");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

fn secret_free(root: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut leaked = Vec::new();
    for name in names(root)?.into_iter().filter(|n| n.starts_with("copy.odpad")) {
        let body = fs::read_to_string(root.join(&name))?;
        for secret in SECRETS.iter().chain(&["sq_leak :=", "half_leak :="]) {
            if body.contains(secret) {
                leaked.push(format!("{name}: {secret}"));
            }
        }
    }
    Ok(leaked)
}

/// 사본을 열어 고치면 생기는 저널·결과 파일에도 원본 식이 없다. 메모·태그·키워드 숨김도 정적 영역(그리고 원본의 잠긴 구역)에는 거절된다.
#[test]
fn regression_copy_side_files_carry_no_formula_and_metadata_ops_obey_lock() -> TestResult {
    let root = dir("leak")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    let meta = |region: &str| json!({"op": "set_metadata", "region": region, "tags": ["검토"], "memo": "손 메모"});
    let hide = |region: &str| json!({"op": "set_hide_keywords", "region": region, "on": true});
    for op in [meta("l1"), hide("l1")] {
        assert!(docs.apply(&id, &op).is_err(), "원본의 잠긴 구역은 메모·키워드 숨김도 거절: {op}");
    }
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    docs.save_protected_from_web(&id, &s(&dest))?;

    let mut other = Docs::default();
    let cid = other.open(&dest)?["id"].as_str().ok_or("id")?.to_owned();
    for op in [meta("l2"), hide("l2"), json!({"op": "set_source", "region": "l2", "source": "x := 1"})] {
        let err = other.apply(&cid, &op).err().ok_or_else(|| format!("정적 영역은 거절: {op}"))?;
        assert!(!err.is_empty());
    }
    // 열린 구역은 메모·키워드 숨김이 된다(저널이 생긴다).
    other.apply(&cid, &meta("o1"))?;
    other.apply(&cid, &hide("o1"))?;
    other.apply(&cid, &json!({"op": "set_source", "region": "o1", "source": "base := 5 m"}))?;
    let after = other.summary_of(&cid)?;
    assert!(text(&after, "b1").starts_with("617.25"), "정적 영역 값은 그대로 읽힌다: {after}");
    let leaked = secret_free(&root)?;
    assert!(leaked.is_empty(), "사본 옆 파일에 원본 식이 샘: {leaked:?}");
    assert!(names(&root)?.iter().any(|n| n == "copy.odpad.journal"), "편집하면 저널이 생긴다(검사 대상이 있다): {:?}", names(&root)?);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// Codex w6-int 1차 2번: 보호 구역 안 include 가 가져온 정의는 사본에 담기지 않아 사본의 아래 영역이 그 이름을 잃었다 — 쓰기 전에 거절한다.
fn write_include(path: &Path, spec: &Value) -> TestResult {
    let mut inc = json!({"id": "n1", "type": "include", "calc_on": true});
    inc.as_object_mut().ok_or("obj")?.extend(spec.as_object().ok_or("obj")?.clone());
    let text = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "open", "kind": "flow", "regions": [math("y", "y := x * 2")], "children": [
            {"id": "locked", "kind": "sequential", "area": {"protected": true}, "regions": [inc], "children": []}
        ]}]});
    fs::write(path, text.to_string())?;
    Ok(())
}

fn refuse_included(name: &str, spec: Value, defs: bool) -> TestResult {
    let root = dir(name)?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    fs::write(root.join("b.odpad"), json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": [math("r1", "x := 3 m")], "children": []}]}).to_string())?;
    write_include(&src, &spec)?;
    let original = fs::read(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    if defs {
        let pad_app::IncludeStep::Run(job) = docs.include_begin(&id, "load", &json!({"region": "n1"}))? else { return Err("읽기 작업이어야 한다".into()) };
        let reply = job.run();
        docs.include_apply(&job, reply)?;
    }
    assert!(text(&docs.summary_of(&id)?, "y").starts_with('6'), "원본의 y 는 6 m");
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    let why = docs.save_protected_from_web(&id, &s(&dest)).err().ok_or("보호 구역 안 include 의 정의는 사본에 못 담으니 거절")?;
    assert!(why.contains("n1") && why.contains("include"), "어느 영역 때문인지 알린다: {why}");
    assert!(!dest.exists(), "거절하면 사본을 한 바이트도 쓰지 않는다");
    assert_eq!(names(&root)?, ["a.odpad", "b.odpad"]);
    assert_eq!(fs::read(&src)?, original);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn regression_protected_include_defs_refuses_export_instead_of_losing_names() -> TestResult {
    refuse_included("inc-defs", json!({"path": "b.odpad", "mode": "defs"}), true)
}

#[test]
fn regression_protected_include_values_refuses_export_instead_of_losing_names() -> TestResult {
    refuse_included("inc-values", json!({"path": "b.odpad", "mode": "values", "cached_at": {"at": "2026-11-13T00:00:00Z", "values": {"x": "(3e0 m)"}}}), false)
}

// 아직 읽히지 않은(include_loaded 없음) 보호 구역 안 defs include 는 이름이 얼마나 올지 알 수 없어 쓰기 전에 거절한다(Codex w6-int 2차 '원래 있던 것').
#[test]
fn regression_protected_include_not_read_yet_refuses_export() -> TestResult {
    let root = dir("inc-unread")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write_include(&src, &json!({"path": "b.odpad", "mode": "defs"}))?;
    let original = fs::read(&src)?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    let why = docs.save_protected_from_web(&id, &s(&dest)).err().ok_or("아직 읽지 않은 defs include 는 거절")?;
    assert!(why.contains("n1") && why.contains("읽히지 않"), "어느 영역이 아직 읽히지 않았는지 알린다: {why}");
    assert!(!dest.exists(), "거절하면 사본을 한 바이트도 쓰지 않는다");
    assert_eq!(names(&root)?, ["a.odpad"]);
    assert_eq!(fs::read(&src)?, original);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 읽었는데 가져온 정의가 0줄이면 이름을 주지 않으므로 지나간다.
#[test]
fn edge_protected_include_read_with_no_names_still_exports() -> TestResult {
    let root = dir("inc-empty")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    fs::write(root.join("b.odpad"), json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"}, "sections": [{"id": "s1", "kind": "flow", "regions": [], "children": []}]}).to_string())?;
    write_include(&src, &json!({"path": "b.odpad", "mode": "defs"}))?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    let pad_app::IncludeStep::Run(job) = docs.include_begin(&id, "load", &json!({"region": "n1"}))? else { return Err("읽기 작업이어야 한다".into()) };
    let reply = job.run();
    docs.include_apply(&job, reply)?;
    docs.approve_picked(Some(dest.clone()), "odpad", true).and_then(|_| docs.save_protected_from_web(&id, &s(&dest)).map(|_| ()))?;
    assert!(dest.exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 경로가 빈 include 는 이름을 주지 않아 새 검사(읽히지 않음)에 걸리지 않는다 — 기존 결과 오류 거절이 그대로 막는다.
#[test]
fn edge_protected_include_with_empty_path_is_not_an_unread_refusal() -> TestResult {
    let root = dir("inc-nopath")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    write_include(&src, &json!({"path": "", "mode": "defs"}))?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    let why = docs.approve_picked(Some(dest.clone()), "odpad", true).and_then(|_| docs.save_protected_from_web(&id, &s(&dest))).err().ok_or("경로 오류는 원래대로 거절")?;
    assert!(why.contains("비었습니다") && !why.contains("읽히지 않"), "읽기 전 거절이 아니라 기존 결과 오류 거절 그대로: {why}");
    assert!(!dest.exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// Codex w6-int 1차 6번: 사본의 굳은 결과 글은 원본 화면과 같아야 한다(영역별 result_format 적용). 값(values)은 서식과 따로다.
#[test]
fn regression_protected_copy_keeps_result_format_text() -> TestResult {
    let root = dir("fmt")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    let with = |id: &str, source: &str, format: Value| json!({"id": id, "type": "math", "calc_on": true, "source": source, "result_format": format});
    let text_doc = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "area": {"protected": true}, "regions": [
            with("fx", "x1 := 1 / 3", json!({"notation": "fixed", "digits": 3})),
            with("rd", "x2 := 255", json!({"notation": "radix", "base": 16})),
            with("fr", "x3 := 1 / 3", json!({"notation": "fraction"})),
            with("un", "1 / 3 m = mm", json!({"notation": "fixed", "digits": 2})),
            with("mx", "x5 := [1, 2; 3, 4]", json!({"notation": "fixed", "digits": 1})),
        ], "children": []},
        {"id": "s2", "kind": "flow", "regions": [math("down", "down := x1 * 3")], "children": []}]});
    fs::write(&src, text_doc.to_string())?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    let before = docs.summary_of(&id)?;
    assert_eq!(text(&before, "fx"), "0.333", "{before}");
    assert!(text(&before, "mx").starts_with("[1.0"), "{before}");
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    docs.save_protected_from_web(&id, &s(&dest))?;
    let mut other = Docs::default();
    let cid = other.open(&dest)?["id"].as_str().ok_or("id")?.to_owned();
    let after = other.summary_of(&cid)?;
    for region in ["fx", "rd", "fr", "un", "mx"] {
        assert_eq!(text(&after, region), text(&before, region), "{region}: 사본 결과 글이 원본 화면과 같아야 한다");
    }
    assert_eq!(text(&after, "down"), text(&before, "down"), "서식은 값에 닿지 않는다: 아래 영역은 정확한 값으로 계산");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 화면 연기 48 의 사본 열기 응답은 이 시험이 실제 내보내기→열기로 만든 모양의 보관본이다(손으로 쓴 모의가 실제 응답과 어긋나지 않게). 다시 만들려면 UPDATE_FIXTURE=1.
#[test]
fn golden_frozen_copy_view_matches_smoke_fixture() -> TestResult {
    let root = dir("fixture")?;
    let (src, dest) = (root.join("a.odpad"), root.join("copy.odpad"));
    let text_doc = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s", "kind": "flow", "area": {"protected": true}, "regions": [math("f1", "x := 6 m * 2")], "children": []}]});
    fs::write(&src, text_doc.to_string())?;
    let mut docs = Docs::default();
    let id = docs.open(&src)?["id"].as_str().ok_or("id")?.to_owned();
    docs.approve_picked(Some(dest.clone()), "odpad", true)?;
    docs.save_protected_from_web(&id, &s(&dest))?;
    let mut other = Docs::default();
    let cid = other.open(&dest)?["id"].as_str().ok_or("id")?.to_owned();
    let after = other.summary_of(&cid)?;
    let actual = json!({"regions": after["regions"], "results": after["results"]});
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frozen_copy_view.json");
    if std::env::var("UPDATE_FIXTURE").is_ok() {
        fs::write(&file, serde_json::to_string_pretty(&actual)? + "\n")?;
    }
    let stored: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    assert_eq!(stored, actual, "사본을 연 응답의 모양이 보관본(화면 연기 48 이 쓴다)과 다르다 — UPDATE_FIXTURE=1 로 다시 만들고 화면 연기를 확인하세요");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
