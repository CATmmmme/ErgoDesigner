//! PDF 내보내기 시험(창·WebView2 없음): 인쇄용 요약이 그 순간 판으로 고정되는지, 내보내기 경로 검사, 숨은 창의 준비 신호.
//! 실제 숨은 창과 PrintToPdf 는 앱을 띄워야 해서 여기서 시험하지 않는다(web/print.js 는 tests/print.test.js·print_smoke.mjs).
use pad_app::{Docs, PrintWaits, pdf_path, with_scene_images};
use serde_json::{Value, json};
use std::{error::Error as StdError, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "인쇄", "format_version": { "major": 1, "minor": 0 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "name": "본문", "kind": "flow",
      "regions": [
        { "id": "r1", "type": "math", "source": "a := 2 m" },
        { "id": "r2", "type": "text", "body": { "type": "doc", "content": [ { "type": "paragraph", "content": [ { "type": "text", "text": "안녕" } ] } ] } },
        { "id": "r3", "type": "math", "source": "b := a + 3 m" }
      ],
      "children": [] }
  ]
}
"#;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-print", name)
}

fn opened(name: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let d = dir(name)?;
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn ids(snapshot: &Value) -> Vec<&str> {
    snapshot["regions"].as_array().map_or_else(Vec::new, |r| r.iter().filter_map(|v| v["id"].as_str()).collect())
}

#[test]
fn golden_snapshot_has_every_region_in_flow_order_with_latex_body_and_results() -> TestResult {
    let (docs, id) = opened("golden")?;
    let s = docs.print_snapshot(&id)?;
    assert_eq!(ids(&s), ["r1", "r2", "r3"], "영역 수·순서 = 문서 그대로(가상화 없음)");
    assert_eq!(s["regions"][0]["kind"], "math");
    assert!(s["regions"][0]["latex"].is_string(), "수식 영역은 latex 를 싣는다");
    assert_eq!(s["regions"][1]["kind"], "text");
    assert_eq!(s["regions"][1]["body"]["content"][0]["content"][0]["text"], "안녕");
    assert_eq!(s["results"]["r1"]["text"], "2 (SI 단위)", "결과도 같은 요약에 든다");
    assert_eq!(s["warnings"], json!([]));
    Ok(())
}

#[test]
fn regression_snapshot_is_frozen_at_command_time_and_later_edits_show_in_the_next_one() -> TestResult {
    let (mut docs, id) = opened("frozen")?;
    let before = docs.print_snapshot(&id)?;
    let copy = before.clone();
    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "a := 9 m" }))?;
    docs.apply(&id, &json!({ "op": "delete_region", "region": "r2" }))?;
    assert_eq!(before, copy, "이미 만든 요약은 이후 편집에 닿지 않는다(rev 고정)");
    let after = docs.print_snapshot(&id)?;
    assert_eq!(ids(&after), ["r1", "r3"], "다음 인쇄에는 편집이 반영된다");
    assert_ne!(after["regions"][0]["source"], before["regions"][0]["source"]);
    Ok(())
}

#[test]
fn edge_snapshot_of_unknown_document_is_an_error_not_a_panic() {
    let docs = Docs::default();
    assert!(docs.print_snapshot("d99").is_err());
}

#[test]
fn edge_snapshot_after_close_is_an_error() -> TestResult {
    let (mut docs, id) = opened("closed")?;
    docs.close(&id)?;
    assert!(docs.print_snapshot(&id).is_err());
    Ok(())
}

#[test]
fn regression_pdf_path_accepts_only_absolute_pdf_in_an_existing_folder() -> TestResult {
    let d = dir("path")?;
    let ok = d.join("out.pdf");
    assert_eq!(pdf_path(ok.to_str().ok_or("경로")?)?, ok);
    let upper = d.join("OUT.PDF");
    assert!(pdf_path(upper.to_str().ok_or("경로")?).is_ok(), "확장자 대소문자 무시");
    for bad in ["", "out.pdf", "x/out.pdf"] {
        assert!(pdf_path(bad).is_err(), "절대 경로가 아님: {bad:?}");
    }
    let txt = d.join("out.txt");
    assert!(pdf_path(txt.to_str().ok_or("경로")?).is_err(), "확장자");
    let none = d.join("out");
    assert!(pdf_path(none.to_str().ok_or("경로")?).is_err(), "확장자 없음");
    let missing = d.join("nope").join("out.pdf");
    assert!(pdf_path(missing.to_str().ok_or("경로")?).is_err(), "없는 폴더");
    Ok(())
}

#[test]
fn golden_ready_signal_reaches_the_waiter_once() -> TestResult {
    let waits = PrintWaits::default();
    let (label, rx) = waits.register()?;
    assert!(label.starts_with("print-"));
    waits.ready(&label, None)?;
    assert_eq!(rx.recv()?, Ok(()));
    assert!(waits.ready(&label, None).is_err(), "신호는 한 번만 받는다");
    Ok(())
}

#[test]
fn regression_ready_error_text_reaches_the_waiter_and_labels_are_unique() -> TestResult {
    let waits = PrintWaits::default();
    let (a, rx_a) = waits.register()?;
    let (b, rx_b) = waits.register()?;
    assert_ne!(a, b);
    waits.ready(&b, Some("MathLive 가 올라오지 않았습니다".into()))?;
    assert_eq!(rx_b.recv()?, Err("MathLive 가 올라오지 않았습니다".to_string()));
    assert!(rx_a.try_recv().is_err(), "다른 창의 신호가 섞이지 않는다");
    Ok(())
}

#[test]
fn edge_ready_from_unregistered_forgotten_or_abandoned_windows() -> TestResult {
    let waits = PrintWaits::default();
    assert!(waits.ready("main", None).is_err(), "등록 안 된 창(메인 창 포함)은 신호를 못 낸다");
    let (label, rx) = waits.register()?;
    waits.forget(&label);
    assert!(waits.ready(&label, None).is_err(), "닫힌 창");
    assert!(rx.recv().is_err(), "닫힌 창을 기다리던 쪽은 끊김을 안다");
    let (late, rx) = waits.register()?;
    drop(rx); // 시간 초과로 떠난 뒤 뒤늦게 온 신호
    assert!(waits.ready(&late, None).is_ok());
    Ok(())
}

#[test]
fn edge_scene_images_keep_only_png_data_urls_of_selector_regions() {
    let snapshot = json!({"regions": [{"id": "s1", "kind": "selector"}, {"id": "m1", "kind": "math"}]});
    let png = "data:image/png;base64,iVBORw0KGgo=";
    let images = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    let kept = with_scene_images(snapshot.clone(), images(&[("s1", png), ("m1", png), ("zz", png)]));
    assert_eq!(kept["scene_images"], json!({"s1": png}), "셀렉터 영역 id 만");
    for bad in ["", "data:image/png;base64,", "data:image/svg+xml;base64,AAAA", "http://x/a.png", "data:image/png;base64,AA\"></img><script>", "javascript:alert(1)"] {
        assert!(with_scene_images(snapshot.clone(), images(&[("s1", bad)])).get("scene_images").is_none(), "{bad}");
    }
    let huge = format!("data:image/png;base64,{}", "A".repeat(4 * 1024 * 1024));
    assert!(with_scene_images(snapshot.clone(), images(&[("s1", &huge)])).get("scene_images").is_none(), "상한 초과");
    assert_eq!(with_scene_images(snapshot.clone(), Default::default()), snapshot, "없으면 요약 그대로");
}

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde,
    0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x50, 0x58, 0xf0, 0x1f, 0x00, 0x02, 0xa3, 0x01, 0xc0, 0x10, 0x00, 0x36, 0x34, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];
const PNG_1X1_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNQWPAfAAKjAcAQADY0AAAAAElFTkSuQmCC";

fn image_doc(id: &str) -> String {
    format!(
        r#"{{"id":"d1","meta":{{"title":"t","format_version":{{"major":1,"minor":0}},"units_system":"SI"}},
"sections":[{{"id":"s1","name":"본문","kind":"flow","regions":[{{"id":"img","type":"image","calc":false,"asset_id":"{id}","alt":"도면"}}],"children":[]}}]}}"#
    )
}

/// 결함 2: 문서에 든 그림 자산은 인쇄 요약의 image_src 로 실려 실제 PNG 로 되풀린다. 자산이 없거나 id 가 해시가 아니면 싣지 않는다(바깥 경로를 읽지 않음).
#[test]
fn regression_snapshot_carries_document_image_asset_as_data_url() -> TestResult {
    let d = dir("image")?;
    let path = d.join("a.odpad");
    let id = pad_file::assets::put(&path, PNG_1X1)?;
    pad_file::write(&path, &pad_file::from_str(&image_doc(&id))?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let did = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    let s = docs.print_snapshot(&did)?;
    assert_eq!(s["image_assets"][&id], format!("data:image/png;base64,{PNG_1X1_B64}"));
    assert!(s["regions"][0].get("image_src").is_none(), "영역은 표를 id 로 가리킨다");

    let other = d.join("b.odpad");
    let ghost = "0".repeat(64);
    for bad in [ghost.as_str(), "../a.odpad", "C:/Windows/win.ini"] {
        pad_file::write(&other, &pad_file::from_str(&image_doc(bad))?.0)?;
        let oid = docs.open(&other)?["id"].as_str().ok_or("id")?.to_owned();
        assert!(docs.print_snapshot(&oid)?.get("image_assets").is_none(), "{bad}");
    }
    Ok(())
}

/// 3바이트로 안 나눠지는 길이(10바이트)도 `=` 채움이 맞다.
#[test]
fn edge_data_url_padding_for_ten_byte_png() -> TestResult {
    let d = dir("pad")?;
    let path = d.join("a.odpad");
    let id = pad_file::assets::put(&path, &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76])?;
    pad_file::write(&path, &pad_file::from_str(&image_doc(&id))?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let did = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    assert_eq!(docs.print_snapshot(&did)?["image_assets"][&id], "data:image/png;base64,iVBORw0KGgpydg==");
    Ok(())
}

/// 영역마다 `(asset_id, 추가 칸 JSON 조각)` 인 그림 영역 여러 개가 든 문서.
fn image_regions_doc(regions: &[(&str, &str)]) -> String {
    let list: Vec<String> = regions
        .iter()
        .enumerate()
        .map(|(i, (id, extra))| format!(r#"{{"id":"img{i}","type":"image","calc":false,"asset_id":"{id}","alt":"도면"{extra}}}"#))
        .collect();
    format!(
        r#"{{"id":"d1","meta":{{"title":"t","format_version":{{"major":1,"minor":0}},"units_system":"SI"}},
"sections":[{{"id":"s1","name":"본문","kind":"flow","regions":[{}],"children":[]}}]}}"#,
        list.join(",")
    )
}

fn snapshot_of(d: &std::path::Path, path: &std::path::Path, doc: &str) -> Result<Value, Box<dyn StdError>> {
    pad_file::write(path, &pad_file::from_str(doc)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let did = docs.open(path)?["id"].as_str().ok_or("id")?.to_owned();
    Ok(docs.print_snapshot(&did)?)
}

/// 재현 1(Codex 2회차): 동적 선택식(select)이 있는 그림 영역은 asset_id 자산을 싣지 않는다(다른 그림이 찍히지 않고 대체 글). 빈 select 는 없는 것과 같다.
#[test]
fn regression_selecting_image_region_does_not_carry_its_asset_id_picture() -> TestResult {
    let d = dir("select")?;
    let path = d.join("a.odpad");
    let id = pad_file::assets::put(&path, PNG_1X1)?;
    let s = snapshot_of(&d, &path, &image_regions_doc(&[(&id, r#","select":"picture""#)]))?;
    assert!(s.get("image_assets").is_none(), "선택식 영역만이면 표가 없다");
    let s = snapshot_of(&d, &path, &image_regions_doc(&[(&id, r#","select":"picture""#), (&id, r#","select":"  ""#)]))?;
    assert_eq!(s["image_assets"].as_object().map(|m| m.len()), Some(1), "빈 select 영역은 싣는다");
    assert_eq!(s["regions"][0]["spec"]["select"], "picture", "선택식은 영역에 남아 JS 가 이 영역은 표를 안 쓴다");
    Ok(())
}

/// 재현 2: 8 MiB 넘는 자산은 파일 크기로 읽기 전에 거른다(`read_max` 가 오류) — 요약에도 안 실린다.
#[test]
fn regression_oversize_asset_is_rejected_by_size_before_reading() -> TestResult {
    let d = dir("oversize")?;
    let path = d.join("a.odpad");
    let mut big = PNG_1X1.to_vec();
    big.resize(8 * 1024 * 1024 + 1, 7);
    let id = pad_file::assets::put(&path, &big)?;
    assert!(pad_file::assets::read_max(&path, &id, 8 * 1024 * 1024).is_err(), "상한 초과");
    assert_eq!(pad_file::assets::read_max(&path, &id, big.len() as u64)?.len(), big.len(), "상한 이내는 읽힌다");
    assert_eq!(pad_file::assets::read(&path, &id)?.len(), big.len(), "read 는 그대로");
    let s = snapshot_of(&d, &path, &image_regions_doc(&[(&id, "")]))?;
    assert!(s.get("image_assets").is_none());
    Ok(())
}

/// 재현 3: 같은 자산을 100개 영역이 써도 표에는 한 번만 실린다(영역마다 복사 없음). 서로 다른 큰 자산은 합계 상한(32 MiB)까지만 실린다.
#[test]
fn regression_shared_asset_is_carried_once_and_total_is_capped() -> TestResult {
    let d = dir("shared")?;
    let path = d.join("a.odpad");
    let id = pad_file::assets::put(&path, PNG_1X1)?;
    let many: Vec<(&str, &str)> = (0..100).map(|_| (id.as_str(), "")).collect();
    let s = snapshot_of(&d, &path, &image_regions_doc(&many))?;
    assert_eq!(s["image_assets"].as_object().map(|m| m.len()), Some(1));
    assert_eq!(s["regions"].as_array().map(Vec::len), Some(100));
    assert!(serde_json::to_string(&s)?.matches("data:image/png").count() == 1, "그림 글은 한 번만");

    let ids: Vec<String> = (0..6u8)
        .map(|n| {
            let mut b = PNG_1X1.to_vec();
            b.resize(7 * 1024 * 1024, n);
            pad_file::assets::put(&path, &b)
        })
        .collect::<Result<_, _>>()?;
    let regions: Vec<(&str, &str)> = ids.iter().map(|i| (i.as_str(), "")).collect();
    let s = snapshot_of(&d, &path, &image_regions_doc(&regions))?;
    let carried = s["image_assets"].as_object().map_or(0, |m| m.len());
    assert_eq!(carried, 4, "7 MiB 여섯 장 중 32 MiB 안에 드는 네 장만(나머지는 대체 글)");
    Ok(())
}
