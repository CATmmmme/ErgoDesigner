//! R0685: 셀렉터 영역이 든 문서를 내보내면(Markdown·docx 글) 엔진 응답의 카드·항목 표가 자리표시 대신 나간다 — 앱 길(`Shown` 평가 값 → `export::selector_report`)을 가짜 엔진으로 확인. 창 없음.
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{collections::BTreeMap, error::Error as StdError, fs, path::PathBuf, sync::Arc};

type TestResult = Result<(), Box<dyn StdError>>;

const REPLY: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","headline":"카드 한 장",
  "items":[],"card":{"id":"c1","title":"O링 P10","summary":"요약 한 줄","body":["본문"],
  "tables":[{"title":"치수","columns":["호칭","내경"],"rows":[["P10","9.8"],["P11","10.8"]]}],
  "refs":[{"book":"JIS B 2401","where":"표 1","checked":false}]}}"#;

struct Fake;

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "cards").then(ToolInfo::default).map(|mut i| {
            i.pins = BTreeMap::new();
            i
        })
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok(REPLY.to_owned())
    }
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-docexport-sel", name)
}

fn with_card(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.set_selector(Arc::new(CachedSelector::new(Fake)))?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &json!({"op": "insert_region", "kind": "selector", "tool_id": "cards"}))?;
    Ok((docs, id, d))
}

/// 열린 문서를 Markdown 파일로 내보내 그 글을 읽는다(저장 대화상자에서 고른 경로로 승인한 뒤).
fn md_text(docs: &mut Docs, id: &str, dir: &std::path::Path) -> Result<String, Box<dyn StdError>> {
    let path = dir.join("text.md");
    docs.approve_picked_any(Some(path.clone()), &["md"], true)?;
    docs.export_doc(id, "md", path.to_string_lossy().as_ref())?;
    Ok(fs::read_to_string(path)?)
}

#[test]
fn card_region_goes_to_the_markdown_and_the_files() -> TestResult {
    let (mut docs, id, dir) = with_card("card")?;
    let md = md_text(&mut docs, &id, &dir)?;
    for p in ["O링 P10", "요약 한 줄", "| 호칭 | 내경 |", "| P11 | 10.8 |", "JIS B 2401 · 표 1 (확인 전)"] {
        assert!(md.contains(p), "{p}:\n{md}");
    }
    assert!(!md.contains("옮기지 못한 영역"), "{md}");
    for format in ["md", "docx"] {
        let path = dir.join(format!("out.{format}"));
        docs.approve_picked_any(Some(path.clone()), &[format], true)?;
        let out: Value = docs.export_doc(&id, format, path.to_string_lossy().as_ref())?;
        assert_eq!(out["skipped"], json!([]), "{out}");
    }
    Ok(())
}

#[test]
fn a_tool_the_engine_does_not_have_leaves_one_visible_line() -> TestResult {
    let d = dir("none")?;
    let text = json!({
        "id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}},
        "sections": [{"id": "s1", "kind": "flow", "children": [], "regions": [{"id": "r1", "type": "selector", "tool_id": "unknown_tool", "inputs": {}}]}]
    });
    let path = d.join("a.odpad");
    fs::write(&path, text.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.set_selector(Arc::new(CachedSelector::new(Fake)))?;
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    let md = md_text(&mut docs, &id, &d)?;
    assert!(md.contains(r"selector(unknown\_tool) — 계산 결과가 없습니다"), "{md}");
    Ok(())
}
