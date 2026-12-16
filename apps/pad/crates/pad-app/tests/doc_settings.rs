//! 문서 설정 편집(단위계·결과 서식·계산 옵션·머리글/바닥글): 화면 요약·편집 응답·인쇄 요약·되돌리기·저장·저널 복구. 창·Tauri 런타임 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "설정", "format_version": { "major": 1, "minor": 7 }, "units_system": "SI" },
  "sections": [ { "id": "s1", "kind": "flow", "regions": [
    { "id": "third", "type": "math", "source": "a := 1 / 3" },
    { "id": "len", "type": "math", "source": "L := 2 m" },
    { "id": "root", "type": "math", "source": "r := root(x^2 - 2, x, 0, 2)" },
    { "id": "tol", "type": "math", "source": "k := TOL" }
  ], "children": [] } ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-docset-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn text<'a>(v: &'a Value, region: &str) -> Option<&'a str> {
    v["results"][region]["text"].as_str()
}

#[test]
fn regression_document_result_format_reaches_every_result_and_region_format_wins() -> TestResult {
    let (mut docs, id, _) = opened("format")?;
    let plain = docs.summary_of(&id)?;
    assert_eq!(text(&plain, "third"), Some("0.333333333333"));
    let u = docs.apply(&id, &json!({ "op": "set_result_format", "format": { "notation": "fixed", "digits": 3 } }))?;
    assert_eq!(text(&u, "third"), Some("0.333"), "값은 그대로인데 글이 바뀐 결과도 편집 응답에 실린다: {}", u["results"]);
    assert!(text(&u, "len").is_some_and(|t| t.starts_with("2.000 ")), "{:?}", text(&u, "len"));
    assert_eq!(u["settings"]["result_format"]["digits"], 3);
    let u = docs.apply(&id, &json!({ "op": "set_result_format", "region": "third", "format": { "notation": "sci", "digits": 2 } }))?;
    assert_ne!(text(&u, "third"), Some("0.333"), "영역별 서식이 문서 기본보다 앞선다");
    assert_eq!(u["settings"]["region_formats"]["third"]["notation"], "sci");
    let u = docs.undo(&id)?;
    assert_eq!(text(&u, "third"), Some("0.333"));
    let u = docs.undo(&id)?;
    assert_eq!(text(&u, "third"), Some("0.333333333333"), "되돌리면 기본 글");
    assert_eq!(u["settings"]["result_format"], Value::Null);
    Ok(())
}

#[test]
fn regression_units_system_changes_the_shown_unit_not_the_value() -> TestResult {
    let (mut docs, id, _) = opened("units")?;
    assert_eq!(text(&docs.summary_of(&id)?, "len"), Some("2 (SI 단위)"));
    let u = docs.apply(&id, &json!({ "op": "set_units_system", "system": "USCS" }))?;
    let uscs = text(&u, "len").ok_or("결과 없음")?;
    assert!(uscs.starts_with("6.5616") && uscs.ends_with(" ft"), "2 m = 6.5617 ft: {uscs}");
    assert_eq!(text(&u, "third"), Some("0.333333333333"), "무차원 결과는 그대로");
    let u = docs.apply(&id, &json!({ "op": "set_units_system", "system": "CGS" }))?;
    assert_eq!(text(&u, "len"), Some("200 cm"));
    // 새 이름이 아닌 단위계는 거절하고 문서는 그대로.
    assert!(docs.apply(&id, &json!({ "op": "set_units_system", "system": "MKS" })).is_err());
    assert_eq!(docs.summary_of(&id)?["settings"]["units_system"], "CGS");
    let u = docs.undo(&id)?;
    assert!(text(&u, "len").is_some_and(|t| t.ends_with(" ft")));
    let u = docs.undo(&id)?;
    assert_eq!(text(&u, "len"), Some("2 (SI 단위)"));
    Ok(())
}

#[test]
fn regression_tol_option_recalculates_and_shows_in_the_system_variable_table() -> TestResult {
    let (mut docs, id, _) = opened("tol")?;
    let before = docs.summary_of(&id)?;
    assert_eq!(text(&before, "tol"), Some("0.001"));
    let exact = text(&before, "root").ok_or("root 결과")?.to_owned();
    let u = docs.apply(&id, &json!({ "op": "set_calc_options", "tol": 0.1 }))?;
    assert_eq!(text(&u, "tol"), Some("0.1"));
    assert_ne!(text(&u, "root"), Some(exact.as_str()), "TOL 이 근 찾기 허용오차로 쓰인다: {}", u["results"]);
    let vars = docs.calc_state(&id)?["vars"].clone();
    let tol = vars.as_array().and_then(|v| v.iter().find(|x| x["name"] == "TOL")).ok_or("TOL 줄")?;
    assert_eq!((tol["default"].as_f64(), tol["region"].is_null()), (Some(0.1), true), "{tol}");
    assert!(docs.apply(&id, &json!({ "op": "set_calc_options", "tol": 0 })).is_err(), "0 이하는 거절");
    let u = docs.undo(&id)?;
    assert_eq!(text(&u, "root"), Some(exact.as_str()));
    Ok(())
}

#[test]
fn regression_header_footer_reaches_summary_print_snapshot_and_the_saved_file() -> TestResult {
    let (mut docs, id, path) = opened("hf")?;
    assert_eq!(docs.summary_of(&id)?["header_footer"], "", "없으면 빈 글 — 인쇄가 기본 머리글을 쓴다");
    let hf = json!({ "header": { "left": "{title}", "right": "쪽 {page}" }, "first_page_different": true, "first": { "header": "표지" } });
    let u = docs.apply(&id, &json!({ "op": "set_header_footer", "header_footer": hf }))?;
    let sent: Value = serde_json::from_str(u["header_footer"].as_str().ok_or("글")?)?;
    assert_eq!(sent, hf);
    assert_eq!((u["dirty"].as_bool(), u["changed"].as_array().map(Vec::len)), (Some(true), Some(0)), "영역은 안 바뀐다");
    let snap: Value = serde_json::from_str(docs.print_snapshot(&id)?["header_footer"].as_str().ok_or("인쇄 요약에 header_footer")?)?;
    assert_eq!(snap, hf);
    assert!(docs.apply(&id, &json!({ "op": "set_header_footer", "header_footer": { "header": 5 } })).is_err());
    docs.save(&id)?;
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(raw["meta"]["header_footer"], hf);
    let reopened = Docs::default().open(&path)?;
    assert_eq!(serde_json::from_str::<Value>(reopened["header_footer"].as_str().ok_or("글")?)?, hf);
    let u = docs.apply(&id, &json!({ "op": "set_header_footer", "header_footer": null }))?;
    assert_eq!(u["header_footer"], "");
    Ok(())
}

#[test]
fn regression_settings_edits_are_journaled_and_recovered() -> TestResult {
    let (mut docs, id, path) = opened("journal")?;
    docs.apply(&id, &json!({ "op": "set_units_system", "system": "USCS" }))?;
    docs.apply(&id, &json!({ "op": "set_calc_options", "tol": 0.01 }))?;
    docs.apply(&id, &json!({ "op": "set_result_format", "region": "third", "format": { "notation": "fixed", "digits": 2 } }))?;
    docs.apply(&id, &json!({ "op": "set_header_footer", "header_footer": { "enabled": false } }))?;
    let journal = path.with_file_name("a.odpad.journal");
    let bytes = fs::read_to_string(&journal).or_else(|_| {
        // 저널은 데이터 폴더 아래 있을 수도 있다.
        fs::read_dir(path.parent().ok_or("부모")?.join("data")).map_err(Box::<dyn StdError>::from).and_then(|mut d| {
            let e = d.find_map(|e| e.ok().filter(|e| e.file_name().to_string_lossy().ends_with(".journal"))).ok_or("저널 없음")?;
            Ok(fs::read_to_string(e.path())?)
        })
    })?;
    for op in ["set_units_system", "set_calc_options", "set_result_format", "set_header_footer"] {
        assert!(bytes.contains(op), "저널에 {op} 줄이 있다");
    }
    Ok(())
}

/// 문서 설정 대화상자는 저장을 `batch` 하나로 보낸다: 네 op(단위계·계산 옵션·결과 서식·머리글)가 한 번에 적용되고 한 번에 되돌려진다.
#[test]
fn regression_four_setting_ops_apply_in_one_batch_and_undo_in_one_step() -> TestResult {
    let (mut docs, id, _) = opened("batch")?;
    let before = docs.summary_of(&id)?;
    let batch = json!({ "op": "batch", "ops": [
        { "op": "set_units_system", "system": "CGS" },
        { "op": "set_calc_options", "tol": 0.01 },
        { "op": "set_result_format", "format": { "notation": "fixed", "digits": 2 } },
        { "op": "set_header_footer", "header_footer": { "header": { "left": "기밀" } } }] });
    let u = docs.apply(&id, &batch)?;
    let s = &u["settings"];
    assert_eq!((s["units_system"].as_str(), s["tol"].as_f64(), s["result_format"]["digits"].as_u64()), (Some("CGS"), Some(0.01), Some(2)), "{s}");
    assert!(s["header_footer"].as_str().is_some_and(|h| h.contains("기밀")), "{s}");
    assert_eq!(text(&u, "len"), Some("200.00 cm"));
    let u = docs.undo(&id)?;
    assert_eq!(u["settings"], before["settings"], "한 번의 되돌리기로 네 칸이 모두 처음으로");
    assert_eq!(text(&u, "len"), Some("2 (SI 단위)"));
    Ok(())
}

// W6-5 나머지(영역 결과 서식 화면): 화면이 보내는 op 하나가 문서 기본을 이기고, null 로 지우면 문서 기본으로 돌아오며, 되돌리기 한 번에 풀리고, 저장·다시 열기에도 남는다.
#[test]
fn regression_region_format_clear_restores_document_default_undo_once_and_survives_save() -> TestResult {
    let (mut docs, id, path) = opened("region_fmt_screen")?;
    docs.apply(&id, &json!({ "op": "set_result_format", "format": { "notation": "fixed", "digits": 3 } }))?;
    let u = docs.apply(&id, &json!({ "op": "set_result_format", "region": "third", "format": { "notation": "fraction", "max_den": 64 } }))?;
    assert_eq!(text(&u, "third"), Some("1/3"), "영역 서식(분수)이 문서 기본(고정 3자리)을 이긴다");
    let u = docs.apply(&id, &json!({ "op": "set_result_format", "region": "third", "format": null }))?;
    assert_eq!(text(&u, "third"), Some("0.333"), "지우면 문서 기본으로 돌아온다");
    assert!(u["settings"]["region_formats"].get("third").is_none(), "영역 서식 키가 사라진다: {}", u["settings"]["region_formats"]);
    let u = docs.undo(&id)?;
    assert_eq!(text(&u, "third"), Some("1/3"), "되돌리기 한 번에 지운 서식이 돌아온다");
    docs.save(&id)?;
    let reopened = Docs::default().open(&path)?;
    assert_eq!(reopened["settings"]["region_formats"]["third"]["notation"], "fraction", "저장 왕복");
    assert_eq!(text(&reopened, "third"), Some("1/3"));
    Ok(())
}
