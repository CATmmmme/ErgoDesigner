//! W6-3 P2-X6 배포용 저장: 보호 구역의 영역이 정적 영역으로 바뀐 사본에 식이 없고, 결과는 보이며, 원본은 그대로임을 고정한다.
//! 결과 모양(`shown`)은 pad-app 의 `result_json` 을 흉내 낸 것이다 — 대입값 줄(`steps`)을 일부러 붙여 사본에서 빠지는지 본다.
use pad_core::{EditOp, Engine, Evaluation, Value};
use pad_file::{Error, FORMAT_VERSION, Warning, export_protected, from_str, read, seal, to_string};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::{error::Error as StdError, fs, io, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

fn units() -> UnitTable {
    UnitTable::builtin()
}

fn shown(_: &str, e: &Evaluation) -> Json {
    match &e.value {
        Value::Error { msg, .. } => json!({"error": msg}),
        v => json!({"text": format!("{v:?}"), "steps": "STEPS_LEAK"}),
    }
}

fn scratch(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/protect-tests").join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(fs::canonicalize(dir)?)
}

/// 보호 구역 식 문자열(사본에 0건이어야 한다).
const SECRETS: [&str; 4] = ["1234.5 m * 2", "sq_leak / 8", "half_leak * 5 =", "[1, 2; 3, 4] * 555"];

fn doc_text(protected: bool) -> String {
    let area = if protected { json!({"protected": true}) } else { json!({}) };
    serde_json::to_string_pretty(&json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI", "page": {"size": "A4", "orientation": "portrait"}},
        "sections": [
            {"id": "open", "kind": "flow", "regions": [
                {"id": "o1", "type": "math", "calc_on": true, "source": "base := 4 m"},
                {"id": "o2", "type": "math", "calc_on": true, "source": "use_open := base * 3"}
            ], "children": []},
            {"id": "locked", "kind": "flow", "area": area, "regions": [
                {"id": "l1", "type": "math", "calc_on": true, "source": "sq_leak := 1234.5 m * 2"},
                {"id": "l2", "type": "math", "calc_on": true, "source": "half_leak := sq_leak / 8"},
                {"id": "l3", "type": "math", "calc_on": true, "source": SECRETS[2], "tags": ["보기"], "memo": "손 메모"},
                {"id": "l4", "type": "math", "calc_on": true, "source": "mat_leak := [1, 2; 3, 4] * 555"},
                {"id": "l6", "type": "text", "calc_on": true, "body": r#"{"type":"doc"}"#}
            ], "children": [
                {"id": "inner", "kind": "flow", "regions": [{"id": "l7", "type": "math", "calc_on": true, "source": "deep_leak := half_leak + 1 m"}], "children": []}
            ]}
        ]
    }))
    .unwrap_or_default()
}

fn solved(text: &str) -> Result<Engine, Box<dyn StdError>> {
    let (doc, warnings) = from_str(text)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units());
    Ok(engine)
}

fn sealed_text(engine: &Engine) -> Result<String, Box<dyn StdError>> {
    Ok(to_string(&seal(engine, &shown, &units())?)?)
}

#[test]
fn golden_seal_removes_every_formula_keeps_results_and_leaves_open_part() -> TestResult {
    let engine = solved(&doc_text(true))?;
    let text = sealed_text(&engine)?;
    // 식 원문: 스칼라·평가·행렬·표 셀 식이 모두 0건. 원본 식 `sq_leak := 1234.5 m * 2` 전체도 없다.
    for secret in SECRETS.iter().chain(&["sq_leak := 1234.5 m * 2", "half_leak := sq_leak / 8", "deep_leak := half_leak + 1 m", "mat_leak := ", "STEPS_LEAK"]) {
        assert!(!text.contains(secret), "식이 남음: {secret}\n{text}");
    }
    // 보호 구역 밖은 그대로(받는 쪽이 다시 계산한다).
    assert!(text.contains("base := 4 m") && text.contains("use_open := base * 3"));
    let (back, warnings) = from_str(&text)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(back.meta.protected);
    assert_eq!(back.meta.format_version, FORMAT_VERSION);
    let kinds: Vec<_> = back.sections[1].regions.iter().map(|r| pad_core::regions::name(&r.body)).collect();
    assert_eq!(kinds, ["frozen", "frozen", "frozen", "frozen", "text"]);
    assert_eq!(pad_core::regions::name(&back.sections[1].children[0].regions[0].body), "frozen", "하위 구역도 보호");
    // 영역 id·공통 키·글 영역은 그대로.
    let l3 = &back.sections[1].regions[2];
    assert_eq!((l3.id.as_str(), l3.tags.as_slice(), l3.memo.as_str()), ("l3", ["보기".to_owned()].as_slice(), "손 메모"));
    // 이름별 값: 리터럴이 되는 것(스칼라·행렬)은 값.
    let values = |i: usize| -> Result<Json, Box<dyn StdError>> {
        let pad_core::RegionBody::Frozen(spec) = &back.sections[1].regions[i].body else { return Err("정적 영역이 아님".into()) };
        Ok(serde_json::from_str(spec.get("values").ok_or("values 없음")?)?)
    };
    assert_eq!(values(0)?, json!({"sq_leak": "2469 m"}));
    assert_eq!(values(2)?, json!({}));
    assert_eq!(values(3)?, json!({"mat_leak": "[555, 1110; 1665, 2220]"}));

    // 결과 줄은 저장 시점 결과 그대로(대입값 줄만 빠짐).
    let pad_core::RegionBody::Frozen(spec) = &back.sections[1].regions[0].body else { return Err("정적 영역이 아님".into()) };
    let result: Json = serde_json::from_str(spec.get("result").ok_or("result 없음")?)?;
    assert!(result.get("text").is_some() && result.get("steps").is_none());
    Ok(())
}

#[test]
fn regression_hash_tracks_input_only() -> TestResult {
    let hash = |text: &str, id: &str| -> Result<String, Box<dyn StdError>> {
        let (doc, _) = from_str(&sealed_text(&solved(text)?)?)?;
        let region = doc.sections[1].regions.iter().find(|r| r.id == id).ok_or("영역 없음")?;
        let pad_core::RegionBody::Frozen(spec) = &region.body else { return Err("정적 영역이 아님".into()) };
        Ok(spec.get("sha256").ok_or("sha256 없음")?.to_owned())
    };
    let base = doc_text(true);
    assert_eq!(hash(&base, "l1")?, hash(&base, "l1")?, "같은 입력은 같은 해시");
    assert_ne!(hash(&base, "l1")?, hash(&base.replace("1234.5 m * 2", "1234.5 m * 3"), "l1")?, "식이 다르면 해시가 다름");
    assert_ne!(hash(&base, "l1")?, hash(&base, "l2")?);
    // 화면 배치(tags·memo)만 바뀌면 해시는 그대로.
    assert_eq!(hash(&base, "l3")?, hash(&base.replace("손 메모", "다른 메모"), "l3")?);
    Ok(())
}

#[test]
fn integration_export_reopen_resave_undo_and_reseal_never_bring_formulas_back() -> TestResult {
    let dir = scratch("reopen")?;
    let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
    let original = doc_text(true);
    fs::write(&src, &original)?;
    let engine = solved(&original)?;
    export_protected(&engine, &shown, &units(), Some(&src), &dest, &|| Ok(()))?;
    assert_eq!(fs::read_to_string(&src)?, original, "원본은 덮어쓰지 않는다");
    let exported = fs::read_to_string(&dest)?;
    assert!(SECRETS.iter().all(|s| !exported.contains(s)));

    // 열어 다시 저장·다른 이름 저장: 같은 바이트, 식 없음.
    let (doc, warnings) = read(&dest)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let again = dir.join("again.odpad");
    pad_file::write(&again, &doc)?;
    assert_eq!(fs::read_to_string(&again)?, exported);

    // 되돌리기·편집: 정적 영역은 구역 보호를 풀어도 고칠 수 없고, 보호 구역에는 영역을 더할 수 없다. 되돌리면 열었을 때 그대로.
    let mut reopened = Engine::new(doc.clone());
    reopened.recompute_all(&(), &units());
    let area_off = EditOp::SetArea { section: "locked".into(), area: Default::default() };
    assert!(reopened.apply(EditOp::SetSource { region: "l1".into(), source: "sq_leak := 1".into() }, &(), &units()).is_err());
    assert!(reopened.apply(EditOp::DeleteRegion { region: "l2".into() }, &(), &units()).is_err());
    reopened.apply(area_off, &(), &units())?;
    assert!(reopened.apply(EditOp::SetSource { region: "l1".into(), source: "sq_leak := 1".into() }, &(), &units()).is_err(), "구역 보호를 풀어도 정적 영역은 그대로");
    reopened.undo(&(), &units());
    assert!(reopened.undo(&(), &units()).is_none(), "되돌릴 편집은 보호 풀기 하나뿐이었다");
    assert_eq!(reopened.document(), &doc);
    assert_eq!(to_string(reopened.document())?, exported);

    // 배포용 문서를 다시 배포용으로 저장해도 같다(해시 불변).
    assert_eq!(sealed_text(&reopened)?, exported);
    let third = dir.join("third.odpad");
    export_protected(&reopened, &shown, &units(), Some(&dest), &third, &|| Ok(()))?;
    assert_eq!(fs::read_to_string(&third)?, exported);
    Ok(())
}

/// 셸이 말하는 8.3 짧은 경로(`for %~s`). 짧은 이름이 없는 볼륨이면 원래 경로 그대로다.
#[cfg(windows)]
fn short_name(path: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("cmd").raw_arg(format!("/C for %I in (\"{}\") do @echo %~sI", path.display())).output()?;
    let short = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok(if short.is_empty() || !Path::new(&short).exists() { path.to_owned() } else { PathBuf::from(short) })
}

#[test]
fn edge_destination_equal_to_source_is_refused_in_every_spelling() -> TestResult {
    let dir = scratch("same")?;
    fs::create_dir_all(dir.join("sub"))?;
    let src = dir.join("Orig.odpad");
    let original = doc_text(true);
    fs::write(&src, &original)?;
    let engine = solved(&original)?;
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut spellings = vec![src.clone(), dir.join(".").join("Orig.odpad"), dir.join("sub").join("..").join("Orig.odpad")];
    #[cfg(windows)]
    {
        spellings.push(dir.join("ORIG.ODPAD"));
        spellings.push(dir.join("orig.odpad"));
        // 8.3 짧은 이름: 볼륨이 짧은 이름을 만들지 않으면 긴 이름과 같아 위 철자와 같은 시험이 된다.
        let long = dir.join("A long file name for short alias.odpad");
        fs::write(&long, &original)?;
        let short = short_name(&long)?;
        eprintln!("8.3 시험 철자: {}", short.display());
        let err = export_protected(&engine, &shown, &units(), Some(&long), &short, &|| Ok(()));
        assert!(matches!(err, Err(Error::Invalid { .. })), "{}: {err:?}", short.display());
        assert_eq!(fs::read_to_string(&long)?, original);
    }
    for dest in spellings {
        let err = export_protected(&engine, &shown, &units(), Some(&src), &dest, &|| Ok(()));
        assert!(matches!(err, Err(Error::Invalid { .. })), "{}: {err:?}", dest.display());
        assert_eq!(fs::read_to_string(&src)?, original, "{}: 원본이 바뀜", dest.display());
    }
    // 존재하지 않는 폴더를 거치는 철자는 같은 파일인지 알 수 없어 거부한다.
    assert!(export_protected(&engine, &shown, &units(), Some(&src), &dir.join("nope").join("..").join("Orig.odpad"), &|| Ok(())).is_err());
    assert_eq!(fs::read_to_string(&src)?, original);
    // 다른 이름은 된다.
    export_protected(&engine, &shown, &units(), Some(&src), &dir.join("Other.odpad"), &|| Ok(()))?;
    Ok(())
}

#[test]
fn regression_existing_destination_keeps_outside_change_guard() -> TestResult {
    let dir = scratch("guard")?;
    let (src, dest) = (dir.join("a.odpad"), dir.join("b.odpad"));
    let original = doc_text(true);
    fs::write(&src, &original)?;
    fs::write(&dest, "바깥 프로그램이 쓴 내용")?;
    let engine = solved(&original)?;
    let err = export_protected(&engine, &shown, &units(), Some(&src), &dest, &|| Err(io::Error::other("바깥 변경")));
    assert!(err.is_err());
    assert_eq!(fs::read_to_string(&dest)?, "바깥 프로그램이 쓴 내용", "확인이 거절하면 대상을 덮지 않는다");
    assert_eq!(fs::read_dir(&dir)?.count(), 2, "임시 파일이 남음");
    export_protected(&engine, &shown, &units(), Some(&src), &dest, &|| Ok(()))?;
    assert!(fs::read_to_string(&dest)?.contains("\"type\": \"frozen\""));
    Ok(())
}

#[test]
fn edge_protected_region_without_a_fresh_result_refuses_and_names_it() -> TestResult {
    let dir = scratch("refuse")?;
    let dest = dir.join("out.odpad");
    let text = doc_text(true);
    // 계산 안 됨.
    let (doc, _) = from_str(&text)?;
    let err = export_protected(&Engine::new(doc), &shown, &units(), None, &dest, &|| Ok(())).err().ok_or("거부해야 함")?;
    assert!(err.to_string().contains("l1") && err.to_string().contains("l4"), "{err}");
    // 오류 결과·계산 끈 영역·모르는 종류·숨김 조건 구역.
    let broken = text.replace("\"deep_leak := half_leak + 1 m\"", "\"deep_leak := 1 / \\\"문자\\\"\"");
    let err = seal(&solved(&broken)?, &shown, &units()).err().ok_or("오류 결과는 거부해야 함")?;
    assert!(err.to_string().contains("l7") && err.to_string().contains("오류"), "{err}");
    let mut value: Json = serde_json::from_str(&text)?;
    value["sections"][1]["regions"][1]["calc_on"] = json!(false);
    let err = seal(&solved(&value.to_string())?, &shown, &units()).err().ok_or("계산 끈 영역은 거부해야 함")?;
    assert!(err.to_string().contains("l2"), "{err}");
    let mut value: Json = serde_json::from_str(&text)?;
    value["sections"][1]["regions"][4] = json!({"id": "u1", "type": "hologram", "calc_on": true});
    let (doc, _) = from_str(&value.to_string())?;
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units());
    let err = seal(&engine, &shown, &units()).err().ok_or("모르는 종류는 거부해야 함")?;
    assert!(err.to_string().contains("u1"), "{err}");
    let mut value: Json = serde_json::from_str(&text)?;
    value["sections"][1]["kind"] = json!("hidden_if");
    value["sections"][1]["hidden_if"] = json!("base > 1 m");
    let err = seal(&solved(&value.to_string())?, &shown, &units()).err().ok_or("숨김 조건 구역은 거부해야 함")?;
    assert!(err.to_string().contains("locked"), "{err}");
    // 계산하지 않은 편집이 쌓인 엔진.
    let mut engine = solved(&text)?;
    engine.set_manual(true, &(), &units());
    engine.apply(EditOp::SetSource { region: "o1".into(), source: "base := 5 m".into() }, &(), &units())?;
    assert!(engine.stale());
    assert!(seal(&engine, &shown, &units()).is_err());
    assert!(!dest.exists(), "거부한 저장은 파일을 만들지 않는다");
    Ok(())
}

#[test]
fn golden_minor_version_1_7_is_current_and_protected_copy_is_written_as_current() -> TestResult {
    assert_eq!(FORMAT_VERSION, (1, 7));
    // 1.6 문서(보호 구역 포함)는 알림 없이 열리고 바이트 그대로 돌아온다.
    let text = doc_text(true);
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.is_empty() && !doc.meta.protected);
    assert_eq!(to_string(&doc)?, format!("{text}\n"));
    // 배포용 사본도 현재 판(1.7)으로 나가고(1.5 분기는 W7-1 에서 없앰), 이 앱은 알림 없이 연다.
    let sealed = sealed_text(&solved(&text)?)?;
    let v: Json = serde_json::from_str(&sealed)?;
    assert_eq!((v["meta"]["format_version"]["minor"].as_u64(), v["meta"]["protected"].as_bool()), (Some(7), Some(true)));
    let (_, warnings) = from_str(&sealed)?;
    assert!(!warnings.iter().any(|w| matches!(w, Warning::NewerMinor { .. } | Warning::OlderVersion { .. })));
    Ok(())
}

/// W7-1: 물결 6 이 쓴 1.5 배포용 사본은 현재 판(1.6)에서 '옛 부 판'일 뿐이다 — 읽을 수 있고 모르는 것 없이 저장하면 판 숫자만 1.7 로 오른다.
#[test]
fn regression_w7_protected_copy_of_1_5_opens_and_resaves_with_only_the_version_changed() -> TestResult {
    let current = sealed_text(&solved(&doc_text(true))?)?;
    let mut old: Json = serde_json::from_str(&current)?;
    old["meta"]["format_version"]["minor"] = json!(5);
    let old_text = serde_json::to_string_pretty(&old)? + "\n";
    let (doc, warnings) = from_str(&old_text)?;
    assert!(doc.meta.protected);
    assert!(!warnings.iter().any(|w| matches!(w, Warning::NewerMinor { .. } | Warning::UnknownRegion { .. } | Warning::UnknownKeys { .. })), "{warnings:?}");
    assert_eq!(warnings.iter().filter(|w| matches!(w, Warning::OlderVersion { .. })).count(), 1, "파일 층은 옛 판을 알리고 앱 층이 같은 주 판이면 거른다");
    assert_eq!(to_string(&doc)?, current, "판 숫자만 1.7 로 오른다");
    Ok(())
}

/// 옛 판 프로그램이 1.5 정적 영역을 '모르는 영역'으로 보존하는 길의 대리 시험: 종류 이름만 이 앱이 모르는 이름으로 바꾼 같은 모양은 원문 그대로 왕복한다.
/// (실제 옛 판 바이너리 8b68dad 로 연 결과는 보고서에 따로 적는다.)
#[test]
fn regression_unknown_region_with_frozen_shape_roundtrips_byte_for_byte() -> TestResult {
    let sealed = sealed_text(&solved(&doc_text(true))?)?;
    let old_view = sealed.replace("\"type\": \"frozen\"", "\"type\": \"frozen_unknown_to_old\"");
    let (doc, warnings) = from_str(&old_view)?;
    assert_eq!(warnings.iter().filter(|w| matches!(w, Warning::UnknownRegion { .. })).count(), 5, "{warnings:?}");
    assert_eq!(to_string(&doc)?, old_view);
    Ok(())
}

// ---- 결함 찾기 1회차 고치기(rv1-w6-x6): 사본 폴더(문서·자산·옆 파일) 전체 바이트에 식 표지가 없어야 한다 ----

const MARK: &str = "LEAK_MARK_7731";

/// 폴더 아래 모든 파일의 바이트를 이어 붙인다(문서·자산·옆 파일 전부).
fn folder_bytes(dir: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            out.extend(folder_bytes(&path)?);
        } else {
            out.extend(fs::read(&path)?);
        }
    }
    Ok(out)
}

fn has_mark(bytes: &[u8]) -> bool {
    bytes.windows(MARK.len()).any(|w| w == MARK.as_bytes())
}

/// 경고를 따지지 않고 계산까지 마친 엔진(1.6 문서처럼 알림이 나오는 입력용).
fn engine_of(value: &Json) -> Result<Engine, Box<dyn StdError>> {
    let (doc, _) = from_str(&value.to_string())?;
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units());
    Ok(engine)
}

fn base_value() -> Result<Json, Box<dyn StdError>> {
    Ok(serde_json::from_str(&doc_text(true))?)
}

#[test]
fn regression_x6_symbolic_result_refuses_and_lists_every_region() -> TestResult {
    let dir = scratch("symbolic")?;
    let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
    fs::write(&src, doc_text(true))?;
    let engine = solved(&doc_text(true))?;
    let symbolic = |_: &str, _: &Evaluation| json!({"text": format!("{MARK} + 1"), "symbolic": {"latex": format!("{MARK}+1"), "note": MARK, "validity": "complete"}});
    let err = export_protected(&engine, &symbolic, &units(), Some(&src), &dest, &|| Ok(())).err().ok_or("기호 결과는 거절해야 함")?;
    let message = err.to_string();
    for id in ["l1", "l2", "l3", "l4", "l7"] {
        assert!(message.contains(&format!("영역 {id}")), "{id} 가 나열되지 않음: {message}");
    }
    assert!(!dest.exists(), "거절은 사본을 쓰기 전에");
    Ok(())
}

#[test]
fn regression_x6_result_keeps_only_the_displayed_text() -> TestResult {
    let engine = solved(&doc_text(true))?;
    let noisy = |_: &str, _: &Evaluation| {
        json!({"text": "5 m", "steps": MARK, "selector": {"report": MARK}, "mechanism": {"source": MARK}, "note": MARK, "origin": MARK, "extra_future": {"a": [MARK]}})
    };
    let text = to_string(&seal(&engine, &noisy, &units())?)?;
    assert!(!text.contains(MARK), "허용 목록 밖 키가 남음\n{text}");
    assert!(text.contains("\"text\": \"5 m\""));
    Ok(())
}

#[test]
fn regression_x6_neighbor_storage_of_protected_area_is_dropped() -> TestResult {
    let dir = scratch("neighbor")?;
    let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
    let mut value = base_value()?;
    value["meta"]["format_version"]["minor"] = json!(5);
    value["sections"][1]["saved_source"] = json!(MARK); // 보호 구역 자체의 모르는 키
    value["sections"][1]["children"][0]["saved_source"] = json!(MARK);
    value["sections"][1]["regions"][4]["future_text_key"] = json!(MARK); // 글 영역의 모르는 키
    value["sections"][1]["regions"].as_array_mut().ok_or("영역 배열")?.push(json!({
        "id": "fz", "type": "frozen", "calc_on": true, "kind": "math", "sha256": "a".repeat(64),
        "result": {"text": "5 m", "steps": MARK, "selector": {"report": MARK}}, "values": {}, "source": MARK
    }));
    fs::write(&src, serde_json::to_string_pretty(&value)?)?;
    let engine = engine_of(&value)?;
    export_protected(&engine, &shown, &units(), Some(&src), &dest, &|| Ok(()))?;
    let text = fs::read_to_string(&dest)?;
    assert!(!text.contains(MARK), "보호 구역 주변 저장 공간에 원문이 남음\n{text}");
    assert!(text.contains("손 메모") && text.contains("\"보기\""), "메모·태그는 화면에 보이는 글이라 남긴다");
    assert!(text.contains(r#"{\"type\":\"doc\"}"#), "글 영역 본문은 남긴다");
    Ok(())
}

#[test]
fn regression_x6_document_level_unknown_keys_refuse_when_something_is_protected() -> TestResult {
    let dir = scratch("doclevel")?;
    let engine_for = |at: &str| -> Result<Engine, Box<dyn StdError>> {
        let mut value = base_value()?;
        match at {
            "meta" => value["meta"]["future_flag"] = json!(MARK),
            "root" => value["future_root"] = json!(MARK),
            "page" => value["meta"]["page"]["future_page"] = json!(MARK),
            _ => value["meta"]["format_version"]["future_ver"] = json!(MARK),
        }
        engine_of(&value)
    };
    for at in ["meta", "root", "page", "version"] {
        let dest = dir.join(format!("{at}.odpad"));
        let err = export_protected(&engine_for(at)?, &shown, &units(), None, &dest, &|| Ok(()));
        assert!(err.is_err(), "{at}: 보호 구역이 있는데 문서 수준 모르는 키가 있으면 거절");
        assert!(!dest.exists(), "{at}");
    }
    // 보호 구역이 없으면 거절하지 않는다(굳힐 것이 없다).
    let mut value = serde_json::from_str::<Json>(&doc_text(false))?;
    value["meta"]["future_flag"] = json!("x");
    export_protected(&engine_of(&value)?, &shown, &units(), None, &dir.join("none.odpad"), &|| Ok(()))?;
    Ok(())
}

fn asset_with_mark(source: &Path) -> Result<String, Box<dyn StdError>> {
    let bytes = format!("PNG-not-referenced {MARK}").into_bytes();
    let id = pad_file::assets::id_of(&bytes);
    let assets = pad_file::assets::dir_of(source);
    fs::create_dir_all(&assets)?;
    fs::write(assets.join(&id), bytes)?;
    Ok(id)
}

#[test]
fn regression_x6_unreferenced_assets_are_not_copied_even_when_other_data_is_unknown() -> TestResult {
    let dir = scratch("assets")?;
    let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
    let mut value = base_value()?;
    // 보호 밖 영역에 모르는 키 하나 — 일반 '다른 이름 저장'은 이것만으로 자산 폴더를 통째로 복사한다.
    value["sections"][0]["regions"][0]["future_key"] = json!(1);
    fs::write(&src, serde_json::to_string_pretty(&value)?)?;
    asset_with_mark(&src)?;
    export_protected(&engine_of(&value)?, &shown, &units(), Some(&src), &dest, &|| Ok(()))?;
    let copied = pad_file::assets::dir_of(&dest);
    assert!(!copied.exists() || !has_mark(&folder_bytes(&copied)?), "미참조 자산이 사본에 복사됨");
    assert!(!has_mark(&fs::read(&dest)?));
    Ok(())
}

#[test]
fn regression_x6_unknown_region_outside_protection_with_assets_refuses_before_writing() -> TestResult {
    let dir = scratch("assets-unknown")?;
    let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
    let mut value = base_value()?;
    value["sections"][0]["regions"].as_array_mut().ok_or("영역 배열")?.push(json!({"id": "u9", "type": "hologram", "calc_on": true}));
    fs::write(&src, serde_json::to_string_pretty(&value)?)?;
    asset_with_mark(&src)?;
    let err = export_protected(&engine_of(&value)?, &shown, &units(), Some(&src), &dest, &|| Ok(())).err().ok_or("자산을 가릴 수 없으면 거절해야 함")?;
    assert!(err.to_string().contains("u9"), "{err}");
    assert!(!dest.exists() && !pad_file::assets::dir_of(&dest).exists(), "거절은 한 바이트도 쓰기 전에");
    Ok(())
}

/// 보호 밖 그림이 `select` 만으로 자산 B 를 가리키면(정적 id 없음) 대상 폴더에 이미 있던 B 를 지우지 않는다 — 원본 경로가 없거나 원본에 자산이 없어도.
#[test]
fn regression_x6_select_image_keeps_existing_destination_asset_without_source_assets() -> TestResult {
    for with_source in [false, true] {
        let dir = scratch(if with_source { "keep-asset-src" } else { "keep-asset-none" })?;
        let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
        let bytes = format!("PNG-referenced-by-select {MARK}").into_bytes();
        let id = pad_file::assets::id_of(&bytes);
        let mut value = base_value()?;
        value["sections"][0]["regions"].as_array_mut().ok_or("영역 배열")?.push(json!({"id": "img", "type": "image", "calc_on": true, "select": format!("\"{id}\"")}));
        fs::write(&dest, serde_json::to_string_pretty(&value)?)?; // 이전 실행에서 저장된 대상
        let assets = pad_file::assets::dir_of(&dest);
        fs::create_dir_all(&assets)?;
        fs::write(assets.join(&id), &bytes)?;
        let source = if with_source {
            fs::write(&src, serde_json::to_string_pretty(&value)?)?; // 원본 폴더에는 자산이 없다
            Some(src.as_path())
        } else {
            None
        };
        export_protected(&engine_of(&value)?, &shown, &units(), source, &dest, &|| Ok(()))?;
        assert!(assets.join(&id).exists(), "with_source={with_source}: 선택식이 가리키는 대상 자산이 지워짐");
    }
    Ok(())
}

#[test]
fn regression_x6_existing_journal_or_results_next_to_destination_refuses() -> TestResult {
    for suffix in [".journal", ".results.json"] {
        let dir = scratch("sidefile")?;
        let (src, dest) = (dir.join("orig.odpad"), dir.join("dist.odpad"));
        fs::write(&src, doc_text(true))?;
        let side = dir.join(format!("dist.odpad{suffix}"));
        fs::write(&side, format!("옛 원문 {MARK}"))?;
        let err = export_protected(&solved(&doc_text(true))?, &shown, &units(), Some(&src), &dest, &|| Ok(())).err().ok_or("옆 파일이 있으면 거절해야 함")?;
        assert!(err.to_string().contains(&format!("dist.odpad{suffix}")), "{err}");
        assert!(!dest.exists(), "거절은 사본을 쓰기 전에");
        assert_eq!(fs::read_to_string(&side)?, format!("옛 원문 {MARK}"), "옆 파일은 지우지 않는다(복구 기록일 수 있다)");
    }
    Ok(())
}

#[test]
fn regression_x6_asset_folders_that_collide_are_refused() -> TestResult {
    let dir = scratch("collide")?;
    let (src, dest) = (dir.join("calc.odpad"), dir.join("calc.copy"));
    fs::write(&src, doc_text(true))?;
    let id = asset_with_mark(&src)?;
    let err = export_protected(&solved(&doc_text(true))?, &shown, &units(), Some(&src), &dest, &|| Ok(()));
    assert!(err.is_err() && !dest.exists());
    assert!(pad_file::assets::dir_of(&src).join(id).exists(), "원본 자산은 그대로");
    Ok(())
}

#[test]
fn regression_x6_minor_version_never_goes_down() -> TestResult {
    let dir = scratch("version")?;
    // 1.7 입력을 배포해도 1.7 유지.
    let mut value = base_value()?;
    value["meta"]["format_version"]["minor"] = json!(7);
    let dest = dir.join("v16.odpad");
    export_protected(&engine_of(&value)?, &shown, &units(), None, &dest, &|| Ok(()))?;
    let v: Json = serde_json::from_str(&fs::read_to_string(&dest)?)?;
    assert_eq!((v["meta"]["format_version"]["minor"].as_u64(), v["meta"]["protected"].as_bool()), (Some(7), Some(true)));
    // 표지가 꺼졌어도 정적 영역이 있는 문서는 현재 판(1.7)으로 쓴다.
    let mut flagless: Json = serde_json::from_str(&sealed_text(&solved(&doc_text(true))?)?)?;
    flagless["meta"].as_object_mut().ok_or("meta")?.shift_remove("protected");
    let (doc, _) = from_str(&flagless.to_string())?;
    assert!(!doc.meta.protected);
    let again: Json = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(again["meta"]["format_version"]["minor"].as_u64(), Some(7), "frozen 이 있는데 옛 판으로 쓰임");
    Ok(())
}
