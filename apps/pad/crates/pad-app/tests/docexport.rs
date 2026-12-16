//! 문서 내보내기 명령(`Docs::export_doc`, 앱 명령 `doc_export`) 시험: 네 형식이 비어 있지 않은 파일을 쓰고 결과 글이 들어가며,
//! 모르는 형식·확장자 불일치·대화상자가 안 고른 경로·계산 안 한 편집은 파일을 만들지 않고 오류. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn open(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let regions = json!([
        { "id": "r1", "type": "math", "source": "x := 2 m" },
        { "id": "t", "type": "table", "columns": [{ "name": "길이", "unit": "mm" }], "cells": [["1"], ["2"]] }
    ]);
    let text = json!({
        "id": "d1",
        "meta": { "title": "내보내기", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": regions }]
    })
    .to_string();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-docexport-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, d))
}

/// 저장 대화상자가 `file` 을 골랐다고 치고 내보낸다.
fn export(docs: &mut Docs, id: &str, dir: &std::path::Path, format: &str, file: &str) -> Result<Value, String> {
    let path = dir.join(file);
    docs.approve_picked_any(Some(path.clone()), &[format], true)?;
    docs.export_doc(id, format, path.to_string_lossy().as_ref())
}

#[test]
fn golden_four_formats_write_non_empty_files_with_the_shown_result() -> TestResult {
    let (mut docs, id, dir) = open("four")?;
    for format in ["docx", "tex", "md", "html"] {
        let out = export(&mut docs, &id, &dir, format, &format!("out.{format}"))?;
        assert_eq!(out["format"], format, "{out}");
        let bytes = fs::read(dir.join(format!("out.{format}")))?;
        assert!(!bytes.is_empty() && out["bytes"].as_u64() == Some(bytes.len() as u64), "{format}: {out}");
        if format == "docx" {
            assert_eq!(&bytes[..2], b"PK", "docx 는 zip");
        } else {
            let text = String::from_utf8(bytes)?;
            assert!(text.contains("결과: 2"), "{format}: 결과 글이 들어간다\n{text}");
        }
    }
    Ok(())
}

#[test]
fn edge_unknown_format_wrong_extension_and_unpicked_path_write_nothing() -> TestResult {
    let (mut docs, id, dir) = open("refuse")?;
    let err = export(&mut docs, &id, &dir, "docx", "a.docx").and_then(|_| export(&mut docs, &id, &dir, "pdf", "a.pdf")).unwrap_err();
    assert!(err.contains("모르는 내보내기 형식"), "{err}");
    let png = dir.join("b.md");
    docs.approve_picked_any(Some(png.clone()), &["md"], true)?;
    let err = docs.export_doc(&id, "tex", png.to_string_lossy().as_ref()).unwrap_err();
    assert!(err.contains(".tex"), "확장자가 다르면 거절: {err}");
    let never = dir.join("never.html");
    let err = docs.export_doc(&id, "html", never.to_string_lossy().as_ref()).unwrap_err();
    assert!(err.contains("저장 대화상자"), "{err}");
    assert!(!never.exists() && !png.exists());
    Ok(())
}

/// 결함 1: 표시 경로 `a.html` 이 `a.odpad` 로 가는 링크여도 계산서를 덮지 않는다.
#[cfg(unix)]
#[test]
fn regression_symlink_to_document_is_refused_and_document_kept() -> TestResult {
    let (mut docs, id, dir) = open("symlink")?;
    let before = fs::read(dir.join("a.odpad"))?;
    std::os::unix::fs::symlink(dir.join("a.odpad"), dir.join("a.html"))?;
    let err = export(&mut docs, &id, &dir, "html", "a.html").unwrap_err();
    assert!(err.contains(".html"), "{err}");
    assert_eq!(fs::read(dir.join("a.odpad"))?, before, "원본 문서가 그대로");
    Ok(())
}

/// 결함 3: 그림 든 문서를 다른 폴더로 html·md 내보내면 `<이름>.assets/<id>` 가 같이 간다, 못 옮기면 알림.
#[test]
fn regression_export_to_other_folder_copies_used_assets() -> TestResult {
    const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-docexport-assets");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("out"))?;
    let a = d.join("a.odpad");
    let id = pad_file::assets::put(&a, PNG)?;
    let text = json!({
        "id": "d1", "meta": { "title": "t", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": [{ "id": "img", "type": "image", "calc": false, "asset_id": id, "alt": "도면" }] }]
    });
    fs::write(&a, text.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let did = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    let out = d.join("out");
    for format in ["html", "md"] {
        let r = export(&mut docs, &did, &out, format, &format!("a.{format}"))?;
        assert!(r.get("notice").is_none(), "{r}");
        assert_eq!(fs::read(out.join("a.assets").join(&id))?, PNG, "{format}");
    }
    fs::remove_file(out.join("a.assets").join(&id))?;
    fs::remove_file(d.join("a.assets").join(&id))?;
    let r = export(&mut docs, &did, &out, "html", "b.html")?;
    assert!(r["notice"].as_str().is_some_and(|n| n.contains("그림 1개를 옮기지 못했습니다")), "{r}");
    Ok(())
}

/// 회귀: 대상 `<이름>.assets/<id>` 에 내용이 다른 파일이 있으면 덮지 않고 못 옮긴 그림으로 알린다.
#[test]
fn regression_export_does_not_overwrite_different_existing_asset() -> TestResult {
    const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-docexport-assets-keep");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("out").join("a.assets"))?;
    let a = d.join("a.odpad");
    let id = pad_file::assets::put(&a, PNG)?;
    let text = json!({
        "id": "d1", "meta": { "title": "t", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": [{ "id": "img", "type": "image", "calc": false, "asset_id": id, "alt": "도면" }] }]
    });
    fs::write(&a, text.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let did = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    let out = d.join("out");
    fs::write(out.join("a.assets").join(&id), b"mine")?;
    let r = export(&mut docs, &did, &out, "html", "a.html")?;
    assert!(r["notice"].as_str().is_some_and(|n| n.contains("그림 1개를 옮기지 못했습니다")), "{r}");
    assert_eq!(fs::read(out.join("a.assets").join(&id))?, b"mine", "기존 파일이 그대로");
    fs::write(out.join("a.assets").join(&id), PNG)?;
    let r = export(&mut docs, &did, &out, "md", "a.md")?;
    assert!(r.get("notice").is_none(), "같은 내용이면 알림 없음: {r}");
    Ok(())
}
