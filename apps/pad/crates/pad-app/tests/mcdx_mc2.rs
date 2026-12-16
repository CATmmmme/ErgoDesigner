//! W8-5 P5-MC2 앱 명령: `.mcdx` 가져오기(변환 보고서) → '의존성 순서로 바꾸기' 미리보기 → 적용(편집 하나) → 되돌리기 한 번. 창 없음.
//! 시험용 `.mcdx` 는 이 파일이 zip 으로 직접 만든다(pad-file 의 mcdx_mc2.rs 와 같은 최소 XML, 받은 예제 파일은 저장소에 없다).
use pad_app::Docs;
use serde_json::Value;
use std::{
    error::Error as StdError,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn StdError>>;

const WS_NS: &str = r#"xmlns="http://schemas.mathsoft.com/worksheet50" xmlns:ml="http://schemas.mathsoft.com/math50" xmlns:u="http://schemas.mathsoft.com/units10""#;
const REL_TYPE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

fn mcdx_of(regions: &str) -> Vec<u8> {
    let ws = format!(r#"<?xml version="1.0" encoding="utf-8"?><worksheet msg-id="NoMessage" {WS_NS}><regions>{regions}</regions></worksheet>"#);
    let rels = format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="{REL_TYPE}" Target="/mathcad/worksheet.xml" Id="R0"/></Relationships>"#);
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [("_rels/.rels", rels.as_bytes()), ("mathcad/worksheet.xml", ws.as_bytes())] {
        w.start_file(name, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).expect("start_file");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish").into_inner()
}

fn ident(name: &str) -> String {
    format!(r#"<ml:id labels="VARIABLE" xml:space="preserve">{name}</ml:id>"#)
}

fn term(t: &str) -> String {
    if t.chars().all(|c| c.is_ascii_digit()) { format!("<ml:real>{t}</ml:real>") } else { ident(t) }
}

fn op(name: &str, a: &str, b: &str) -> String {
    format!("<ml:apply><ml:{name} />{}{}</ml:apply>", term(a), term(b))
}

fn def(line: u32, name: &str, rhs: &str) -> String {
    let math = format!(r#"<math resultRef="0"><ml:define>{}{rhs}</ml:define></math>"#, ident(name));
    format!(r#"<region region-id="{line}" top="{}" left="0" actualWidth="90" actualHeight="25">{math}</region>"#, f64::from(line) * 19.2)
}

/// z := w*2 (w 는 뒤에서 정의) · a := 2 · b := a*3 · a := 5 · c := a+b · w := 7 · d := c+w
fn order_dependent() -> Vec<u8> {
    mcdx_of(&[def(1, "z", &op("mult", "w", "2")), def(2, "a", &term("2")), def(3, "b", &op("mult", "a", "3")), def(4, "a", &term("5")), def(5, "c", &op("plus", "a", "b")), def(6, "w", &term("7")), def(7, "d", &op("plus", "c", "w"))].concat())
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-mcdx", name)
}

fn app(name: &str) -> Result<(Docs, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    Ok((docs, d))
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// 파일을 쓰고 열기 대화상자가 고른 것처럼 인정한 뒤 가져온다. 열린 문서의 요약도 함께 돌려준다.
fn import(docs: &mut Docs, d: &Path, name: &str, bytes: &[u8]) -> Result<(Value, Value), Box<dyn StdError>> {
    let path = d.join(name);
    fs::write(&path, bytes)?;
    docs.approve_picked_any(Some(path.clone()), &["mcdx"], false)?;
    let out = docs.mcdx_import(&s(&path))?;
    let pending = docs.take_pending(&[], d);
    let opened = pending.last().ok_or("대기열 비어 있음")?["opened"].clone();
    Ok((out, opened))
}

#[test]
fn golden_import_preview_apply_undo_flow() -> TestResult {
    let (mut docs, d) = app("golden")?;
    let (out, opened) = import(&mut docs, &d, "예.mcdx", &order_dependent())?;
    let id = out["id"].as_str().ok_or("id 없음")?.to_owned();
    // 변환 보고서: 영역 수·정의 수·재정의 수가 있고 문서는 열기 대기열에 새 문서(저장 안 함·실행 신뢰 없음)로 쌓인다.
    assert_eq!((out["report"]["regions"].as_u64(), out["report"]["definitions"].as_u64(), out["report"]["redefinitions"].as_u64()), (Some(7), Some(7), Some(1)));
    // MC1 은 z 의 w 를 '참조 미해소(G1)'로 보고한다 — 바꾸기 미리보기가 같은 영역을 '앞 정의 없음'으로 다시 짚는다.
    assert_eq!((out["report"]["items"][0]["code"].as_str(), out["report"]["items"][0]["region"].as_str(), out["report"]["items"].as_array().map(Vec::len)), (Some("G1"), Some("r1"), Some(1)));
    // 판 5단계(보드 설계서 15.3): 가져온 문서는 새 판이다 — 보드 층이 있고 출처가 board.imported 에 남는다.
    assert!(opened["board"].is_object(), "판으로 열림: {}", opened["board"]);
    let from = opened["board"]["imported"][0]["from"].as_str().unwrap_or_default();
    assert_eq!(from, "예.mcdx", "출처는 파일 이름만(상대 경로) — 절대 경로를 판에 박지 않는다: {from}");
    assert!(out["report"]["board"]["cards"].as_u64().is_some(), "{}", out["report"]);
    assert_eq!(opened["id"], out["id"]);
    assert_eq!(opened["title"], "예");
    assert_eq!((opened["dirty"].as_bool(), opened["trust"]["trusted"].as_bool(), opened["can_undo"].as_bool()), (Some(true), Some(false), Some(false)));
    assert_eq!(opened["regions"].as_array().map(Vec::len), Some(7));
    // z 는 뒤에서 정의된 w 를 먼저 읽어 원문에서는 오류다.
    assert!(opened["results"]["r1"].get("error").is_some(), "{}", opened["results"]["r1"]);

    // 미리보기: 문서·되돌리기 기록은 그대로, 달라지는 영역은 z 하나(오류 → 14).
    let preview = docs.mcdx_reorder_preview(&id)?;
    assert_eq!(preview["empty"], false);
    let changes = preview["changes"].as_array().ok_or("changes 없음")?;
    assert_eq!(changes.len(), 1, "{preview}");
    assert_eq!((changes[0]["region"].as_str(), changes[0]["text"].as_str(), changes[0]["after"].as_str()), (Some("r1"), Some("z := w*2"), Some("14")));
    assert!(changes[0]["before"].as_str().is_some_and(|b| b.starts_with("오류")), "{preview}");
    assert_eq!(preview["forward"][0]["name"], "w");
    assert_eq!(preview["kept"][0]["names"][0], "a");
    assert_eq!(docs.summary_of(&id)?["can_undo"], false, "미리보기는 문서를 바꾸지 않는다");

    // 적용: 편집 하나(되돌리기 가능), z 가 14 로, 보고가 응답에 같이 온다.
    let token = preview["token"].as_str().ok_or("token 없음")?.to_owned();
    let update = docs.mcdx_reorder_apply(&id, &token)?;
    assert_eq!((update["can_undo"].as_bool(), update["dirty"].as_bool()), (Some(true), Some(true)));
    assert_eq!(update["report"]["token"], preview["token"]);
    let after = docs.summary_of(&id)?;
    assert!(after["results"]["r1"]["text"].as_str().is_some_and(|t| t.trim() == "14"), "z 의 결과가 14 로: {}", after["results"]["r1"]);
    // 한 번 되돌리면 원래대로, 더 되돌릴 것은 없다.
    let undone = docs.undo(&id)?;
    assert_eq!(undone["can_undo"], false);
    assert_eq!(docs.summary_of(&id)?["results"]["r1"], opened["results"]["r1"]);
    Ok(())
}

#[test]
fn edge_stale_token_and_nothing_to_convert_are_refused() -> TestResult {
    let (mut docs, d) = app("stale")?;
    let (out, _) = import(&mut docs, &d, "a.mcdx", &order_dependent())?;
    let id = out["id"].as_str().ok_or("id 없음")?.to_owned();
    let token = docs.mcdx_reorder_preview(&id)?["token"].as_str().ok_or("token 없음")?.to_owned();
    // 미리본 뒤 문서를 고치면 같은 token 은 거절된다.
    docs.apply(&id, &serde_json::json!({"op": "set_source", "region": "r1", "source": "z := w*3"}))?;
    assert!(docs.mcdx_reorder_apply(&id, &token).is_err_and(|e| e.contains("다시 미리보기")));
    assert!(docs.mcdx_reorder_apply(&id, "엉뚱한 지문").is_err());
    // 영역 전체가 재정의 구간 하나인 문서: 바꿀 것이 없다.
    let one = mcdx_of(&[def(1, "a", &term("2")), def(2, "b", &op("mult", "a", "3")), def(3, "a", &term("5")), def(4, "c", &op("plus", "a", "b"))].concat());
    let (out, _) = import(&mut docs, &d, "b.mcdx", &one)?;
    let id = out["id"].as_str().ok_or("id 없음")?.to_owned();
    let preview = docs.mcdx_reorder_preview(&id)?;
    assert_eq!((preview["empty"].as_bool(), preview["changes"].as_array().map(Vec::len)), (Some(true), Some(0)));
    assert!(docs.mcdx_reorder_apply(&id, preview["token"].as_str().unwrap_or("")).is_err_and(|e| e.contains("바꿀 것이 없습니다")));
    assert!(docs.mcdx_reorder_preview("d999").is_err(), "열려 있지 않은 문서");
    Ok(())
}

/// 결함 찾기 1회차 2: 같은 내용의 다른 문서에는 미리본 token 이 통하지 않고, 미리보기 JSON 은 견줄 수 없는 영역·건너뛴 섹션 개수 칸을 갖는다.
#[test]
fn regression_token_is_bound_to_the_previewed_document() -> TestResult {
    let (mut docs, d) = app("token")?;
    let (a, _) = import(&mut docs, &d, "a.mcdx", &order_dependent())?;
    let (b, _) = import(&mut docs, &d, "a.mcdx", &order_dependent())?;
    let (a, b) = (a["id"].as_str().ok_or("id 없음")?.to_owned(), b["id"].as_str().ok_or("id 없음")?.to_owned());
    let preview = docs.mcdx_reorder_preview(&a)?;
    assert_eq!((preview["skipped"].as_u64(), preview["uncomparable"].as_array().map(Vec::len)), (Some(0), Some(0)), "{preview}");
    let token = preview["token"].as_str().ok_or("token 없음")?.to_owned();
    assert!(docs.mcdx_reorder_apply(&b, &token).is_err_and(|e| e.contains("다시 미리보기")), "다른 문서에는 적용되지 않는다");
    assert_eq!(docs.summary_of(&b)?["can_undo"], false);
    assert!(docs.mcdx_reorder_apply(&a, &token).is_ok(), "미리본 문서에는 적용된다");
    Ok(())
}

#[test]
fn edge_only_dialog_picked_mcdx_once_and_broken_files_make_no_document() -> TestResult {
    let (mut docs, d) = app("scope")?;
    let path = d.join("a.mcdx");
    fs::write(&path, order_dependent())?;
    assert!(docs.mcdx_import(&s(&path)).is_err_and(|e| e.contains("거절")), "대화상자를 거치지 않은 경로는 거절");
    docs.approve_picked_any(Some(path.clone()), &["mcdx"], false)?;
    assert!(docs.mcdx_import(&s(&path)).is_ok());
    assert!(docs.mcdx_import(&s(&path)).is_err_and(|e| e.contains("거절")), "한 번 쓰면 인정이 소비된다");
    assert!(docs.mcdx_import("a.mcdx").is_err_and(|e| e.contains(".mcdx")), "상대 경로");
    let txt = d.join("b.txt");
    fs::write(&txt, order_dependent())?;
    assert!(docs.mcdx_import(&s(&txt)).is_err_and(|e| e.contains(".mcdx")), "다른 확장자");
    docs.take_pending(&[], &d);
    for (name, bytes, code) in [("빈.mcdx", Vec::new(), "mcdx"), ("깨진.mcdx", b"PK\x03\x04 not a zip".to_vec(), "mcdx"), ("글.mcdx", b"hello".to_vec(), "mcdx")] {
        let p = d.join(name);
        fs::write(&p, bytes)?;
        docs.approve_picked_any(Some(p.clone()), &["mcdx"], false)?;
        let r = docs.mcdx_import(&s(&p));
        assert!(r.as_ref().is_err_and(|e| e.contains(code)), "{name}: {r:?}");
    }
    assert!(docs.take_pending(&[], &d).is_empty(), "실패한 가져오기는 문서를 만들지 않는다");
    Ok(())
}
