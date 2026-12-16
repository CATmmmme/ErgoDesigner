//! W9-3 P5-UF2 통합 시험(pad-app): 신뢰한 문서의 `wasm_call` 이 문서 폴더의 .wasm 으로 값이 되고, 신뢰하지 않은 문서는 실행하지 않고,
//! 폴더 밖·절대·`..`·링크·확장자·크기 위반 경로는 읽지 않는다(include 와 같은 `check_rel`·`open_as`). 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}, process::Command};

type TestResult = Result<(), Box<dyn StdError>>;

/// (f64, f64) → f64 `add` 하나를 내보내는 가장 작은 모듈(손으로 쓴 바이트).
const ADD_WASM: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // 머리글
    0x01, 0x07, 0x01, 0x60, 0x02, 0x7c, 0x7c, 0x01, 0x7c, // 타입: (f64 f64) -> f64
    0x03, 0x02, 0x01, 0x00, // 함수 하나
    0x07, 0x07, 0x01, 0x03, b'a', b'd', b'd', 0x00, 0x00, // 내보내기 "add"
    0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0xa0, 0x0b, // 코드: local.get 0, local.get 1, f64.add
];

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-wasm", name)
}

fn doc_text(sources: &[(&str, &str)]) -> String {
    let regions: Vec<Value> = sources.iter().map(|(id, s)| json!({"id": id, "type": "math", "source": s})).collect();
    json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]}).to_string()
}

fn open(root: &Path, sources: &[(&str, &str)]) -> Result<(Docs, String), Box<dyn StdError>> {
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(sources))?;
    let mut docs = Docs::default();
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn shown(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region].to_string())
}

fn text(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region]["text"].as_str().unwrap_or("?").to_owned())
}

fn link_dir(link: &Path, target: &Path) -> TestResult {
    #[cfg(windows)]
    {
        let out = Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output()?;
        if !out.status.success() {
            return Err(format!("정션을 만들지 못함: {}", String::from_utf8_lossy(&out.stdout)).into());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("true").output()?;
        std::os::unix::fs::symlink(target, link)?;
    }
    Ok(())
}

#[test]
fn golden_wasm_call_value_follows_the_file_after_refresh() -> TestResult {
    let root = dir("read")?;
    fs::write(root.join("plug.wasm"), ADD_WASM)?;
    let (mut docs, id) = open(&root, &[("s", "s := wasm_call(\"plug.wasm\", \"add\", 2, 3.5)"), ("t", "t := s * 2")])?;
    assert_ne!(text(&docs, &id, "s")?, "5.5", "읽기 전에는 값이 아니다");
    let sync = docs.files_sync(&id)?;
    assert_eq!((sync["status"].as_str(), sync["reads"].as_u64()), (Some("ok"), Some(1)), "{sync}");
    assert_eq!((text(&docs, &id, "s")?, text(&docs, &id, "t")?), ("5.5".into(), "11".into()));
    let mut sub = ADD_WASM.to_vec();
    let at = sub.iter().rposition(|b| *b == 0xa0).ok_or("f64.add 를 못 찾음")?;
    sub[at] = 0xa1; // f64.sub
    fs::write(root.join("plug.wasm"), &sub)?;
    docs.files_sync(&id)?;
    assert_eq!(text(&docs, &id, "s")?, "-1.5", "파일이 바뀌면 다시 계산된다");
    fs::write(root.join("plug.wasm"), b"\0asm garbage")?;
    docs.files_sync(&id)?;
    assert!(shown(&docs, &id, "s")?.contains("wasm_error"), "{}", shown(&docs, &id, "s")?);
    Ok(())
}

#[test]
fn regression_untrusted_document_does_not_run_the_plugin() -> TestResult {
    let root = dir("untrusted")?;
    fs::write(root.join("plug.wasm"), ADD_WASM)?;
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(&[("s", "s := wasm_call(\"plug.wasm\", \"add\", 2, 3)")]))?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(docs.is_trusted(&id), Ok(false));
    assert_eq!(docs.files_sync(&id)?["status"], "untrusted");
    let seen = docs.summary_of(&id)?["results"].to_string();
    assert!(seen.contains("unsupported"), "{seen}");
    assert_ne!(text(&docs, &id, "s")?, "5", "실행하지 않았다");
    Ok(())
}

#[test]
fn edge_bad_paths_and_sizes_are_not_read() -> TestResult {
    let root = dir("paths")?;
    let outside = dir("paths-outside")?;
    fs::write(outside.join("secret.wasm"), ADD_WASM)?;
    fs::write(root.join("ok.wasm"), ADD_WASM)?;
    fs::write(root.join("ok.txt"), ADD_WASM)?;
    fs::write(root.join("big.wasm"), vec![0u8; pad_core::files::MAX_WASM_BYTES + 1])?;
    link_dir(&root.join("link"), &outside)?;
    let bad = ["../secret.wasm", "C:/secret.wasm", "ok.wasm:stream", "CON.wasm", "sub/../ok.wasm", "/secret.wasm", "link/secret.wasm", "ok.txt", "a.odpad", "big.wasm"];
    let sources: Vec<(String, String)> = bad.iter().enumerate().map(|(i, p)| (format!("r{i}"), format!("r{i} := wasm_call(\"{p}\", \"add\", 1, 2)"))).collect();
    let borrowed: Vec<(&str, &str)> = sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (mut docs, id) = open(&root, &borrowed)?;
    docs.files_sync(&id)?;
    for (i, path) in bad.iter().enumerate() {
        let r = shown(&docs, &id, &format!("r{i}"))?;
        assert!(r.contains("file_error"), "{path}: 읽히면 안 된다 {r}");
        assert!(!r.contains("\"text\":\"3\""), "{path}: 실행됐다 {r}");
    }
    // 같은 모듈이 폴더 안에서는 실행된다(위 거절이 파일 탓이 아니라 경로 탓이라는 대조).
    let (mut docs, id) = open(&root, &[("g", "g := wasm_call(\"ok.wasm\", \"add\", 1, 2)")])?;
    docs.files_sync(&id)?;
    assert_eq!(text(&docs, &id, "g")?, "3");
    let _ = fs::remove_dir(root.join("link"));
    Ok(())
}
