//! 노드 편집기 프로젝트 탭(W5-11 P5-NF2, `.mdproj` v1): 열고 그대로 저장하면 바이트가 같다, 못 여는 파일은 이유와 함께 거절, 경로 범위,
//! 신뢰·엔진 없음 안내, 엔진 `nodeflow` 도구 호출. 창 없음.
//! 실제 엔진 시험은 `PAD_ENGINE_DIR` 가 있을 때만 돈다(없으면 건너뜀).
mod common;
use pad_app::{Docs, Shared, project_calc};
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

type TestResult = Result<(), Box<dyn StdError>>;

/// project.rs `MAX_BYTES`(16 MiB).
const MAX: u64 = 16 << 20;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-project", name)
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// 고정 파일(저장소가 줄끝을 바꿔도 같은 시험이 되게 LF 로 맞춘다).
fn fixture(name: &str) -> Result<String, Box<dyn StdError>> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name);
    Ok(fs::read_to_string(p)?.replace("\r\n", "\n"))
}

/// 대화상자 인정을 거쳐 연다(웹이 하는 순서 그대로).
fn open(docs: &mut Docs, p: &Path) -> Result<Value, Box<dyn StdError>> {
    docs.approve_picked_any(Some(p.to_path_buf()), &["odpad", "mdproj"], false)?;
    Ok(docs.project_open(s(p).as_str())?)
}

fn id_of(v: &Value) -> Result<String, Box<dyn StdError>> {
    Ok(v["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn write(root: &Path, name: &str, text: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let p = root.join(name);
    fs::write(&p, text)?;
    Ok(p)
}

fn valid() -> String {
    json!({"format": "odyssey-selector-project", "format_version": 1, "graph": {"nodes": [{"id": "n1", "kind": "number", "params": {}}], "links": []}}).to_string()
}

#[test]
fn regression_open_then_save_unchanged_keeps_bytes_and_order() -> TestResult {
    for (name, label) in [("nf_basic.mdproj", "basic"), ("nf_unknown.mdproj", "unknown"), ("nf_numbers.mdproj", "numbers")] {
        let root = dir(&format!("roundtrip-{label}"))?;
        let original = fixture(name)?;
        let path = write(&root, "a.mdproj", &original)?;
        let mut docs = Docs::default();
        let opened = open(&mut docs, &path)?;
        assert_eq!(opened["kind"], "project");
        assert_eq!(opened["title"], "a");
        let text = opened["text"].as_str().ok_or("text 없음")?;
        assert_eq!(text, original, "화면에는 파일 글자 그대로 간다");
        docs.project_save(&id_of(&opened)?, text)?;
        assert_eq!(fs::read_to_string(&path)?, original, "{name}: 바이트 같음(모르는 노드·키·순서·숫자 글자 보존)");
    }
    Ok(())
}

#[test]
fn regression_unknown_node_and_keys_survive_a_web_roundtrip_through_json() -> TestResult {
    // 화면은 파일 글자를 JSON 으로 읽고 다시 serialize 해 보낸다 — 순서를 지킨 채 다시 직렬화해도 같아야 한다(preserve_order).
    let root = dir("unknown")?;
    let original = fixture("nf_unknown.mdproj")?;
    let path = write(&root, "u.mdproj", &original)?;
    let mut docs = Docs::default();
    let opened = open(&mut docs, &path)?;
    let parsed: Value = serde_json::from_str(opened["text"].as_str().ok_or("text 없음")?)?;
    let again = format!("{}\n", serde_json::to_string_pretty(&parsed)?);
    docs.project_save(&id_of(&opened)?, &again)?;
    assert_eq!(fs::read_to_string(&path)?, original);
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved["graph"]["nodes"][1]["kind"], "tool:acme_widget");
    assert_eq!(saved["catalog"]["acme"]["sha256"], "abababababababab");
    Ok(())
}

#[test]
fn regression_legacy_format_name_opens_with_a_note_and_saves_with_the_new_name() -> TestResult {
    let root = dir("legacy")?;
    let old = valid().replace("odyssey-selector-project", "mdesign-project");
    let path = write(&root, "o.mdproj", &old)?;
    let mut docs = Docs::default();
    let opened = open(&mut docs, &path)?;
    assert_eq!(opened["warnings"].as_array().map(Vec::len), Some(1));
    docs.project_save(&id_of(&opened)?, &old)?;
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved["format"], "odyssey-selector-project");
    Ok(())
}

#[test]
fn edge_files_that_are_not_openable_projects_are_refused_with_a_reason_and_no_tab() -> TestResult {
    let root = dir("refuse")?;
    let ok = valid();
    let cases: Vec<(&str, String, &str)> = vec![
        ("v3", ok.replace("\"format_version\":1", "\"format_version\":3"), "더 새 판(3)"),
        ("v0", ok.replace("\"format_version\":1", "\"format_version\":0"), "format_version"),
        ("v1.0", ok.replace("\"format_version\":1", "\"format_version\":1.0"), "format_version"),
        ("vstr", ok.replace("\"format_version\":1", "\"format_version\":\"1\""), "format_version"),
        ("vbool", ok.replace("\"format_version\":1", "\"format_version\":true"), "format_version"),
        ("vnone", ok.replace("\"format_version\":1,", ""), "format_version"),
        ("broken", "{\"format\": ".into(), "JSON"),
        ("empty", String::new(), "JSON"),
        ("array", "[1,2]".into(), "프로젝트 파일이 아닙니다"),
        ("format", ok.replace("odyssey-selector-project", "something-else"), "프로젝트 파일이 아닙니다"),
        ("nograph", ok.replace("\"graph\"", "\"grph\""), "graph"),
        ("nodes", ok.replace("\"nodes\":[{\"id\":\"n1\",\"kind\":\"number\",\"params\":{}}]", "\"nodes\":{}"), "graph.nodes"),
        ("noid", ok.replace("\"id\":\"n1\"", "\"id\":\"\""), "노드 id"),
        ("links", ok.replace("\"links\":[]", "\"links\":7"), "graph.links"),
    ];
    let mut docs = Docs::default();
    for (label, text, reason) in &cases {
        let path = write(&root, &format!("{label}.mdproj"), text)?;
        let err = open(&mut docs, &path).err().ok_or(format!("{label}: 열리면 안 된다"))?.to_string();
        assert!(err.contains(reason), "{label}: 이유 글 {reason:?} 가 없다: {err}");
    }
    // 거절한 파일은 탭을 만들지 않는다 — 다음 열기가 p1 부터 매겨진다.
    let good = write(&root, "good.mdproj", &ok)?;
    assert_eq!(id_of(&open(&mut docs, &good)?)?, "p1");
    Ok(())
}

#[test]
fn edge_size_over_the_cap_is_refused_and_exactly_the_cap_is_not() -> TestResult {
    let root = dir("cap")?;
    let mut docs = Docs::default();
    let body = valid();
    let pad = |n: usize| format!("{}{}", body, " ".repeat(n));
    let cap = usize::try_from(MAX)?;
    let at_cap = write(&root, "at.mdproj", &pad(cap - body.len()))?;
    assert!(open(&mut docs, &at_cap).is_ok(), "상한 그대로는 열린다");
    let over = write(&root, "over.mdproj", &pad(cap + 1 - body.len()))?;
    let err = open(&mut docs, &over).err().ok_or("상한 초과는 열리면 안 된다")?.to_string();
    assert!(err.contains("너무 큽니다"), "{err}");
    // 저장 쪽도 같은 상한: 화면이 큰 글을 보내도 파일은 그대로.
    let id = id_of(&open(&mut docs, &at_cap)?)?;
    assert!(docs.project_save(&id, &pad(cap + 1 - body.len())).is_err());
    assert_eq!(fs::metadata(&at_cap)?.len(), cap as u64);
    Ok(())
}

#[test]
fn regression_bad_text_from_the_screen_never_replaces_the_file() -> TestResult {
    let root = dir("badsave")?;
    let original = fixture("nf_basic.mdproj")?;
    let path = write(&root, "k.mdproj", &original)?;
    let mut docs = Docs::default();
    let id = id_of(&open(&mut docs, &path)?)?;
    for bad in ["", "{", "[]", &original.replace("\"format_version\": 1", "\"format_version\": 3")] {
        assert!(docs.project_save(&id, bad).is_err());
    }
    assert!(docs.project_save("p99", &original).is_err(), "열려 있지 않은 탭");
    assert_eq!(fs::read_to_string(&path)?, original);
    let leftovers = fs::read_dir(&root)?.count();
    assert_eq!(leftovers, 1, "임시 파일이 남지 않는다");
    Ok(())
}

#[test]
fn regression_path_scope_applies_like_documents() -> TestResult {
    let root = dir("scope")?;
    let path = write(&root, "s.mdproj", &valid())?;
    let mut docs = Docs::default();
    // 인정 없이 웹이 넘긴 경로는 거절.
    let err = docs.project_open(s(&path).as_str()).err().ok_or("인정 없는 경로는 열리면 안 된다")?;
    assert!(err.contains("거절"), "{err}");
    // .odpad 나 상대 경로는 이 명령이 받지 않는다.
    let doc = write(&root, "d.odpad", "{}")?;
    docs.approve_picked_any(Some(doc.clone()), &["odpad", "mdproj"], false)?;
    assert!(docs.project_open(s(&doc).as_str()).is_err());
    assert!(docs.project_open("rel.mdproj").is_err());
    // 인정을 거치면 열리고, 같은 파일을 또 열면 같은 탭을 가리킨다.
    let first = open(&mut docs, &path)?;
    let again = open(&mut docs, &path)?;
    assert_eq!(id_of(&first)?, id_of(&again)?);
    assert_eq!(again["already"], true);
    assert!(again.get("text").is_none());
    // 닫으면 같은 탭은 없어지고, 다시 열면 새 번호다.
    docs.project_close(&id_of(&first)?)?;
    assert!(docs.project_close(&id_of(&first)?).is_err());
    let reopened = open(&mut docs, &path)?;
    assert_ne!(id_of(&reopened)?, id_of(&first)?);
    assert!(reopened["text"].is_string());
    Ok(())
}

#[test]
fn regression_queue_open_and_dropped_files_become_project_items() -> TestResult {
    let root = dir("queue")?;
    let proj = write(&root, "q.mdproj", &valid())?;
    let broken = write(&root, "b.mdproj", "{")?;
    let other = write(&root, "x.txt", "x")?;
    let mut docs = Docs::default();
    assert!(!docs.queue_dropped(std::slice::from_ref(&other)), "다른 확장자는 쌓지 않는다");
    assert!(docs.queue_dropped(&[other, proj.clone(), broken]));
    let items = docs.take_pending(&[], &root);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["project"]["kind"], "project");
    assert!(items[0]["project"]["text"].is_string());
    assert!(items[1]["error"].as_str().is_some_and(|e| e.contains("JSON")), "{:?}", items[1]);
    // Rust 쪽 길은 그 경로를 인정에 넣어 지난번 탭 목록 복원·재열기가 된다.
    let id = id_of(&items[0]["project"])?;
    docs.project_close(&id)?;
    assert!(docs.project_open(s(&proj).as_str()).is_ok());
    Ok(())
}

#[test]
fn regression_second_launch_and_startup_arguments_open_a_mdproj() -> TestResult {
    let root = dir("args")?;
    let proj = write(&root, "arg.mdproj", &valid())?;
    let args = |p: &Path| vec!["pad.exe".to_string(), s(p)];
    // 실행 중인 앱에 온 두 번째 실행의 인자: 인자 처리 함수(queue_args)부터 거쳐 프로젝트 항목이 쌓인다.
    let mut docs = Docs::default();
    assert!(!docs.queue_args(&["pad.exe".into(), "x.txt".into()], &root), "열 파일이 없는 인자는 쌓지 않는다");
    assert!(docs.queue_args(&args(&proj), &root));
    let items = docs.take_pending(&[], &root);
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["project"]["kind"], "project", "{items:?}");
    assert!(items[0]["project"]["text"].is_string());
    // 첫 실행의 인자도 같은 길(.odpad 로 열려다 거절되지 않는다).
    let mut docs = Docs::default();
    let items = docs.take_pending(&args(&proj), &root);
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["project"]["kind"], "project", "{items:?}");
    Ok(())
}

#[test]
fn regression_bom_file_gives_the_screen_a_bom_free_text_and_keeps_the_bom_on_save() -> TestResult {
    let root = dir("bom")?;
    let original = fixture("nf_basic.mdproj")?;
    let path = write(&root, "bom.mdproj", &format!("\u{feff}{original}"))?;
    let mut docs = Docs::default();
    let opened = open(&mut docs, &path)?;
    let text = opened["text"].as_str().ok_or("text 없음")?;
    assert_eq!(text, original, "화면의 JSON.parse 가 거절하지 않게 BOM 을 뗀 글");
    docs.project_save(&id_of(&opened)?, text)?;
    assert_eq!(fs::read_to_string(&path)?, format!("\u{feff}{original}"), "저장해도 BOM 은 원래대로(나머지 바이트 같음)");
    // 화면이 BOM 이 붙은 글을 보내는 일은 없다 — 보내면 거절하고 파일은 그대로.
    assert!(docs.project_save(&id_of(&opened)?, &format!("\u{feff}{original}")).is_err());
    Ok(())
}

#[test]
fn edge_dropped_docs_keeps_order_and_only_openable_extensions() {
    let got = pad_app::dropped_docs(&[PathBuf::from("a.ODPAD"), PathBuf::from("b.png"), PathBuf::from("c.MdProj")]);
    assert_eq!(got, vec![PathBuf::from("a.ODPAD"), PathBuf::from("c.MdProj")]);
}

struct Fake {
    seen: Arc<Mutex<Vec<(String, String)>>>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, _tool_id: &str) -> Option<ToolInfo> {
        None
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.seen.lock().map_err(|e| e.to_string())?.push((tool_id.to_owned(), input.to_owned()));
        Ok(r#"{"ok":true,"nodes":{"n1":{"outputs":{"value":3.0}}},"unsupported":[],"warnings":[]}"#.into())
    }
}

/// 신뢰까지 마친 프로젝트 탭 하나를 가진 공유 상태.
fn trusted_state(name: &str, engine: Option<Fake>) -> Result<(Shared, String, String), Box<dyn StdError>> {
    let root = dir(name)?;
    // 선정기 노드(`tool:`)가 든 프로젝트 — 내장 노드만 있으면 엔진 없이 Rust 가 계산한다(NF3).
    let text = valid().replace(r#""kind":"number""#, r#""kind":"tool:fake""#);
    assert!(text.contains("tool:fake"), "시험 글이 바뀌었다");
    let path = write(&root, "t.mdproj", &text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    if let Some(f) = engine {
        docs.set_selector(Arc::new(CachedSelector::new(f)))?;
    }
    let id = id_of(&open(&mut docs, &path)?)?;
    Ok((Mutex::new(docs), id, text))
}

fn trust(shared: &Shared, id: &str) -> TestResult {
    let mut docs = shared.lock().map_err(|e| e.to_string())?;
    let approved = docs.trust_path(id)?;
    let summary = docs.trust_document(id, &approved, false)?;
    assert_eq!(summary["kind"], "project");
    assert_eq!(summary["trusted"], true);
    Ok(())
}

/// M8-S4·S8: 엔진 없이 웹 평가 — 선정기 노드(`tool:`)는 도구를 부르지 않고 '웹 미지원' 으로 빼며, 신뢰·엔진 유무와 무관하다. 열려 있지 않은 탭은 거절한다.
#[test]
fn regression_web_calc_never_calls_the_engine_and_marks_selector_nodes_unsupported() -> TestResult {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (shared, id, text) = trusted_state("webcalc", Some(Fake { seen: seen.clone() }))?;
    assert!(!shared.lock().map_err(|e| e.to_string())?.project_trusted(&id)?);
    let reply: Value = serde_json::from_str(&project_calc(&shared, &id, &text)?)?;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["unsupported"], json!(["n1"]), "선정기 노드 id 가 웹 미지원으로 빠진다");
    assert!(seen.lock().map_err(|e| e.to_string())?.is_empty(), "웹 평가는 엔진을 부르지 않는다");
    assert!(project_calc(&shared, "p99", &text).is_err(), "열려 있지 않은 탭");
    Ok(())
}

/// 통합(NF3): 열기 → 프로젝트 계산 명령까지. 내장 노드만 있는 프로젝트는 신뢰 밖이어도·엔진이 없어도(있어도 부르지 않고) Rust 가 계산하고,
/// 상한을 넘는 글은 그래도 거절하며, 열려 있지 않은 탭은 거절한다.
#[test]
fn regression_builtin_project_is_calculated_in_rust_without_trust_or_engine() -> TestResult {
    let root = dir("builtin")?;
    let text = fixture("nf_basic.mdproj")?;
    let path = write(&root, "b.mdproj", &text)?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.set_selector(Arc::new(CachedSelector::new(Fake { seen: seen.clone() })))?;
    let id = id_of(&open(&mut docs, &path)?)?;
    let shared: Shared = Mutex::new(docs);
    assert!(!shared.lock().map_err(|e| e.to_string())?.project_trusted(&id)?, "신뢰하지 않은 위치");
    let reply: Value = serde_json::from_str(&project_calc(&shared, &id, &text)?)?;
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["nodes"]["n5"]["out"]["result"], 14.0, "(3+4)×2");
    assert_eq!(reply["nodes"]["n6"]["in"]["value"], 14.0);
    assert!(seen.lock().map_err(|e| e.to_string())?.is_empty(), "내장 노드만이면 엔진을 부르지 않는다");
    let huge = format!("{text}{}", " ".repeat(usize::try_from(MAX)?));
    assert!(project_calc(&shared, &id, &huge).is_err(), "상한 초과는 내장 노드여도 거절");
    assert!(project_calc(&shared, "p99", &text).is_err(), "열려 있지 않은 탭");
    Ok(())
}

#[test]
fn edge_calc_over_the_cap_is_refused_before_the_engine() -> TestResult {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (shared, id, text) = trusted_state("calccap", Some(Fake { seen: seen.clone() }))?;
    trust(&shared, &id)?;
    let huge = format!("{text}{}", " ".repeat(usize::try_from(MAX)?));
    assert!(project_calc(&shared, &id, &huge).is_err());
    assert!(seen.lock().map_err(|e| e.to_string())?.is_empty());
    Ok(())
}

/// 실제 엔진(`PAD_ENGINE_DIR`)에서 (3+4)×2 프로젝트를 계산해 노드에 값이 실린다.
#[cfg(feature = "py-oracle")]
#[test]
fn golden_real_engine_calculates_the_basic_project() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("PAD_ENGINE_DIR 없음 — 실제 엔진 시험은 건너뜀");
        return Ok(());
    };
    let root = dir("real")?;
    let text = fixture("nf_basic.mdproj")?;
    let path = write(&root, "r.mdproj", &text)?;
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &dir("real-log")?);
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.set_selector(Arc::new(CachedSelector::new(common::bound(&selector, &engine_dir))))?;
    let id = id_of(&open(&mut docs, &path)?)?;
    let shared: Shared = Mutex::new(docs);
    trust(&shared, &id)?;
    let reply = project_calc(&shared, &id, &text);
    selector.shutdown();
    let reply: Value = serde_json::from_str(&reply?)?;
    assert_eq!(reply["ok"], true, "{reply}");
    let shown = reply["nodes"].to_string();
    assert!(shown.contains("14"), "(3+4)×2 = 14 가 노드 결과에 있다: {shown}");
    Ok(())
}
