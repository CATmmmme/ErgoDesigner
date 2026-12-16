//! pad-i1 1회차 결함 1·2 재현 시험 — 앱의 저장·다른 이름 저장이 그림 자산을 잃지 않는다.
use pad_app::Docs;
use pad_file::assets;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("image-assets", name)
}

fn doc_text(id: &str) -> String {
    format!(
        r#"{{"id":"d1","meta":{{"title":"t","format_version":{{"major":1,"minor":0}},"units_system":"SI"}},
"sections":[{{"id":"s1","name":"본문","kind":"flow","regions":[{{"id":"img","type":"image","calc":false,"asset_id":"{id}","alt":"도면"}}],"children":[]}}]}}"#
    )
}

/// 결함 1: 그림 든 문서를 다른 이름으로 저장하면 원본 `.assets` 에서 복사한다.
#[test]
fn regression_save_as_document_with_image_copies_assets() -> TestResult {
    let d = dir("saveas")?;
    let (a, b) = (d.join("a.odpad"), d.join("b.odpad"));
    let id = assets::put(&a, PNG)?;
    pad_file::write(&a, &pad_file::from_str(&doc_text(&id))?.0)?;
    let mut docs = Docs::default();
    let did = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    let saved = docs.save_as(&did, &b)?;
    assert_eq!(assets::read(&b, &id)?, PNG);
    assert!(saved["warnings"].as_array().is_none_or(|w| w.is_empty()), "{saved}");
    Ok(())
}

/// 결함 2: `.odpad` 만 옮긴 문서(자산 폴더 없음)도 저장·다른 이름 저장이 되고 경고만 낸다.
#[test]
fn edge_moved_odpad_without_assets_saves_with_warning() -> TestResult {
    let d = dir("moved")?;
    let a = d.join("a.odpad");
    let id = assets::put(&a, PNG)?;
    pad_file::write(&a, &pad_file::from_str(&doc_text(&id))?.0)?;
    let mail = d.join("mail");
    fs::create_dir_all(&mail)?;
    let x = mail.join("x.odpad");
    fs::copy(&a, &x)?;
    let mut docs = Docs::default();
    let did = docs.open(&x)?["id"].as_str().ok_or("id")?.to_owned();
    let saved = docs.save(&did)?;
    assert!(saved["warnings"].to_string().contains("그림 자산 1개"), "{saved}");
    docs.save_as(&did, &mail.join("y.odpad"))?;
    assert!(assets::referenced(&pad_file::read(mail.join("y.odpad"))?.0).contains(&id));
    Ok(())
}
