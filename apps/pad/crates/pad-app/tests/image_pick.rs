//! 그림 영역 가져오기 명령(src/image.rs): 대화상자 승인·저장 전 문서·형식·상한·자산 읽기, 그리고 선택식이 재계산 결과로 나오는지.
use pad_app::Docs;
use pad_file::assets;
use serde_json::json;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("image-pick", name)
}

const DOC: &str = r#"{"id":"d1","meta":{"title":"t","format_version":{"major":1,"minor":0},"units_system":"SI"},
"sections":[{"id":"s1","name":"본문","kind":"flow","regions":[{"id":"img","type":"image","calc":false}],"children":[]}]}"#;

fn open_named(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let a = d.join("a.odpad");
    pad_file::write(&a, &pad_file::from_str(DOC)?.0)?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    Ok((docs, id, d))
}

fn pick(docs: &mut Docs, path: &std::path::Path) -> Result<String, Box<dyn StdError>> {
    Ok(docs.approve_picked_any(Some(path.to_path_buf()), &["png", "jpg", "jpeg", "gif", "webp"], false)?.ok_or("취소")?)
}

#[test]
fn regression_import_puts_asset_beside_document_and_op_references_it() -> TestResult {
    let (mut docs, id, d) = open_named("import")?;
    let png = d.join("그림.png");
    fs::write(&png, PNG)?;
    let shown = pick(&mut docs, &png)?;
    let asset = docs.image_import(&id, shown.as_str())?["asset_id"].as_str().ok_or("asset_id")?.to_owned();
    assert_eq!(assets::read(&d.join("a.odpad"), &asset)?, PNG);
    assert_eq!(docs.image_load(&id, &asset)?, PNG);
    docs.apply(&id, &json!({"op": "kind", "kind": "image", "region": "img", "spec": {"asset_id": asset, "alt": "도면", "select": ""}}))?;
    docs.save(&id)?;
    assert!(assets::dir_of(&d.join("a.odpad")).join(&asset).exists(), "문서가 가리키는 자산은 저장 뒤에도 남는다");
    Ok(())
}

#[test]
fn edge_pick_approval_is_one_shot_and_required() -> TestResult {
    let (mut docs, id, d) = open_named("approval")?;
    let png = d.join("a.png");
    fs::write(&png, PNG)?;
    let text = png.to_string_lossy().into_owned();
    assert!(docs.image_import(&id, text.as_str()).is_err(), "대화상자가 안 고른 경로");
    let shown = pick(&mut docs, &png)?;
    docs.image_import(&id, shown.as_str())?;
    assert!(docs.image_import(&id, shown.as_str()).is_err(), "승인은 한 번만");
    Ok(())
}

#[test]
fn edge_unsaved_document_is_refused_before_the_dialog_token_is_used() -> TestResult {
    let mut docs = Docs::default();
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    let d = dir("unsaved")?;
    let png = d.join("a.png");
    fs::write(&png, PNG)?;
    let shown = pick(&mut docs, &png)?;
    let err = docs.image_import(&id, shown.as_str()).err().ok_or("거절돼야 한다")?;
    assert!(err.contains("저장하지 않은 문서"), "{err}");
    assert!(docs.image_put(&id, PNG.to_vec()).is_err());
    Ok(())
}

#[test]
fn edge_wrong_format_oversize_and_traversal_are_refused() -> TestResult {
    let (mut docs, id, d) = open_named("refuse")?;
    let bad = d.join("x.png");
    fs::write(&bad, b"not an image")?;
    let shown = pick(&mut docs, &bad)?;
    assert!(docs.image_import(&id, shown.as_str()).err().ok_or("형식")?.contains("지원하지 않는"));
    let big = d.join("big.png");
    let mut bytes = PNG.to_vec();
    bytes.resize(8 * 1024 * 1024 + 1, 0);
    fs::write(&big, &bytes)?;
    let shown = pick(&mut docs, &big)?;
    assert!(docs.image_import(&id, shown.as_str()).err().ok_or("크기")?.contains("MiB"));
    assert!(docs.image_put(&id, bytes).is_err());
    assert!(docs.image_load(&id, "../a.odpad").is_err());
    assert!(docs.image_load(&id, &"0".repeat(64)).is_err(), "없는 자산");
    Ok(())
}

#[test]
fn regression_shrunk_bytes_go_in_through_put_and_read_returns_the_picked_file() -> TestResult {
    let (mut docs, id, d) = open_named("put")?;
    let png = d.join("a.png");
    fs::write(&png, PNG)?;
    let shown = pick(&mut docs, &png)?;
    assert_eq!(docs.image_read(&id, shown.as_str())?, PNG);
    let asset = docs.image_put(&id, PNG.to_vec())?["asset_id"].as_str().ok_or("asset_id")?.to_owned();
    assert_eq!(asset, assets::id_of(PNG));
    Ok(())
}

#[test]
fn regression_select_expression_reaches_the_result_of_the_region() -> TestResult {
    let id = "e".repeat(64);
    let text = DOC.replace(r#"{"id":"img","type":"image","calc":false}"#, &format!(r#"{{"id":"m","type":"math","source":"p := \"{id}\""}},{{"id":"img","type":"image","select":"p"}}"#));
    let mut docs = Docs::default();
    let d = dir("select")?;
    let a = d.join("a.odpad");
    pad_file::write(&a, &pad_file::from_str(&text)?.0)?;
    let did = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    let shown = docs.summary_of(&did)?;
    assert_eq!(shown["results"]["img"]["text"], format!("\"{id}\""), "{}", shown["results"]);
    Ok(())
}
