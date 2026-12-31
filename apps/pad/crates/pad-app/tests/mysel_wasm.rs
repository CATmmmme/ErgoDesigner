//! 내 선정기를 설치한 `MYSEL` 팩의 wasm 이 계산하는 길 시험: 팩이 없을 때의 안내, 팩으로 가는 길(저장소의 작은 wasm), 진짜 팩으로 들이기·열기·계산·PDF 붙이기·내보내기 전체 흐름, 파이썬 엔진과 응답 글이 같은가.
//! 정의·값·PDF 는 모두 지어낸 '시험용'이다(카탈로그·표준 수치 아님). 진짜 팩 시험은 `PAD_PACKS_TEST_DIR`(시험 키로 서명한 `MYSEL-*.odpack` 이 든 폴더)이 있을 때만 돈다. 파이썬 대조 시험은 `PAD_ENGINE_DIR`(manifest 에 `mysel`)와 `PAD_MYSEL_CORPUS`(한 줄에 요청 글 하나인 jsonl)가 있을 때만 돈다.
mod common;

use pad_app::{Docs, PackHost, mysel::MySel};
use pad_core::SelectorEngine;
use pad_sel::{
    bound::PackCatalog,
    pack::{Consent, LoadedPack, PackMeta, PackState, PackStore},
    packset::PackSet,
    wasm::{Backend, PackSpec, WasmPacks, WasmRouted},
};
use serde_json::{Value, json};
#[cfg(feature = "py-oracle")]
use std::sync::Arc;
use std::{collections::BTreeMap, error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

fn tmp(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-mysel-wasm-{name}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("in"))?;
    fs::create_dir_all(root.join("out"))?;
    Ok(root)
}

/// 지어낸 시험용 정의 한 벌(두 행·계산 한 개·판정 한 개).
fn definition(id: &str) -> String {
    json!({
        "format": "mdesign.selector/1", "id": id, "name": "시험용 내 선정기",
        "inputs": [{ "key": "x", "label": "시험용 입력", "initial": 2 }],
        "tables": { "parts": { "kind": "rows", "key": "model", "columns": [{ "key": "model" }, { "key": "n" }], "rows": [["시험용 A", 1], ["시험용 B", 3]] } },
        "calc": [{ "key": "y", "label": "시험용 계산", "scope": "row", "expr": "x + row.n" }],
        "checks": [{ "key": "test", "label": "시험용 판정", "pass": "y >= 4" }],
        "select": { "mode": "each_row", "table": "parts" }
    })
    .to_string()
}

/// `PAD_PACKS_TEST_DIR` 의 `MYSEL-*.odpack` 을 새 폴더에 설치한 팩 모음. 환경 변수가 없으면 None(건너뜀).
fn real_packs(root: &Path) -> Result<Option<PackSet>, Box<dyn StdError>> {
    let Some(dir) = std::env::var_os("PAD_PACKS_TEST_DIR") else {
        eprintln!("건너뜀: PAD_PACKS_TEST_DIR(서명한 MYSEL .odpack 폴더, 공개 키는 PAD_PACKS_TEST_PUB) 없음 — 내 선정기 진짜 팩 시험");
        return Ok(None);
    };
    let found: Vec<PathBuf> = fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "odpack") && p.file_name().is_some_and(|f| f.to_string_lossy().starts_with("MYSEL-"))).collect();
    if found.is_empty() {
        eprintln!("건너뜀: PAD_PACKS_TEST_DIR 에 MYSEL-*.odpack 가 없다(MYSEL 은 묶음에서 골라야 들어간다) — 내 선정기 진짜 팩 시험");
        return Ok(None);
    }
    let [odpack] = found.as_slice() else { return Err(format!("MYSEL-*.odpack 가 하나여야 한다: {found:?}").into()) };
    let pubkey = fs::read_to_string(std::env::var_os("PAD_PACKS_TEST_PUB").map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs/test.pub"), PathBuf::from))?;
    let set = PackSet::new(PackStore::with_keys(&root.join("packs"), &[pubkey.lines().nth(1).unwrap_or_default().trim()]));
    let done = set.install_pack(odpack, Consent::default())?;
    assert!(done.is_ok(), "MYSEL 팩이 확인 없이 들어가야 한다: {:?}", done.err());
    Ok(Some(set))
}

/// 팩이 없으면 엔진이 필요한 일은 모두 같은 안내로 끝나고 저장 파일은 그대로다. 목록·내보내기는 된다.
#[test]
fn edge_without_the_pack_everything_that_needs_it_says_so_and_the_stored_files_stay() -> TestResult {
    let root = tmp("none")?;
    let store = root.join("store");
    fs::create_dir_all(&store)?;
    let text = definition("test.s5none");
    fs::write(store.join("test.s5none.mdsel"), &text)?;
    fs::write(root.join("in/n.mdsel"), definition("test.s5new"))?;
    fs::write(root.join("in/g.pdf"), "%PDF-1.4\n시험용\n%%EOF\n")?;
    let mut docs = Docs::default();
    docs.set_selector(PackHost::new(PackStore::with_keys(&root.join("packs"), &[])).engine())?;
    let engine = docs.selector_engine();
    let my = MySel::new(&store, engine.as_deref());
    let errors = [
        my.open("test.s5none").err(),
        my.run("test.s5none", None).err(),
        my.import(&root.join("in/n.mdsel"), false).err(),
        my.attach_pdf("test.s5none", &root.join("in/g.pdf")).err(),
        my.save(Some("test.s5none"), &text, Some("지문")).err(),
        my.save(None, &definition("test.s5new"), None).err(),
    ];
    for e in errors {
        assert!(e.as_deref().is_some_and(|m| m.contains("(MYSEL)이 제공되지 않아") && !m.contains("설치하세요")), "{e:?}");
    }
    assert_eq!(fs::read_dir(&store)?.flatten().map(|e| e.file_name()).collect::<Vec<_>>(), ["test.s5none.mdsel"]);
    assert_eq!(fs::read_to_string(store.join("test.s5none.mdsel"))?, text);
    assert_eq!(my.list()?["items"][0]["id"], "test.s5none");
    let dest = root.join("out/n.mdsel");
    my.export("test.s5none", &dest, false)?;
    assert_eq!(fs::read_to_string(&dest)?, text);
    Ok(())
}

/// `mysel` 도구를 가진 팩이 있으면 계산이 그 팩의 wasm 으로 간다: 저장소의 작은 wasm 에서 도구 이름 `nothing` 을 `mysel` 로, 받은 글을 돌려주는 갈래의 첫 글자를 `m` 으로 바꿔 쓴다.
#[test]
fn golden_the_request_goes_to_the_wasm_of_the_pack_that_has_the_tool() -> TestResult {
    let root = tmp("route")?;
    let store = root.join("store");
    fs::create_dir_all(&store)?;
    let text = definition("test.s5route");
    fs::write(store.join("test.s5route.mdsel"), &text)?;
    let mut wasm = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/wasm/minipack.wasm"))?;
    for (from, to) in [(b"\"nothing\"".as_slice(), b"\"mysel\"  ".as_slice()), (b"\x41\xe5\x00\x46", b"\x41\xed\x00\x46")] {
        let at = wasm.windows(from.len()).position(|w| w == from).ok_or("작은 wasm 의 모양이 바뀌었다")?;
        wasm[at..at + to.len()].copy_from_slice(to);
    }
    fs::write(root.join("pack.wasm"), &wasm)?;
    let catalogs = ["CAT_A", "CAT_B"].map(str::to_owned).to_vec();
    for name in &catalogs {
        fs::write(root.join(format!("{name}.json")), "{}")?;
    }
    let meta = PackMeta {
        name: "MYSEL".into(), title: "내 선정기 계산".into(), version: "v".into(), serial: 1, pack_api: 4, tools: vec!["mysel".into()],
        catalogs: BTreeMap::new(), files: Vec::new(), input_keys: Value::Null, wasm: None, signer_key: None, replaces: Vec::new(), screens: Vec::new(),
    };
    let pack = LoadedPack { dir: root.clone(), name: "MYSEL".into(), meta: Some(meta), signer: None, state: PackState::Ok };
    let spec = PackSpec::new("MYSEL", root.join("pack.wasm"), root.clone(), catalogs, ["mysel".to_owned()].into());
    let engine = WasmRouted::with_packs(PackCatalog::from_packs(&[pack]), Some(WasmPacks::start(vec![spec], Backend::preferred(), None, 1)));
    let sent: Value = serde_json::from_str(&MySel::new(&store, Some(&engine)).run("test.s5route", Some("{\"x\": 5}"))?)?;
    assert_eq!(sent, json!({ "op": "run", "definition": text, "values": "{\"x\": 5}" }));
    Ok(())
}

/// 진짜 팩이 밝힌 한도가 내 선정기 계산에 필요한 값이고(연료 600억·호출 깊이 8000·값 스택 1 MiB·호출 스레드 16 MiB), 도구는 `mysel` 하나이며 도구 목록에는 안 나온다.
#[test]
fn golden_real_pack_declares_the_mysel_limits() -> TestResult {
    let root = tmp("limits")?;
    let Some(set) = real_packs(&root)? else { return Ok(()) };
    let packs = set.scan();
    let meta = packs[0].meta.as_ref().ok_or("pack.json 을 읽지 못했다")?;
    let wasm = meta.wasm.as_ref().ok_or("wasm 절이 없다")?;
    assert_eq!((meta.name.as_str(), meta.tools.as_slice()), ("MYSEL", ["mysel".to_owned()].as_slice()));
    assert_eq!((wasm.limits.max_fuel, wasm.limits.max_call_depth, wasm.limits.max_stack_kib, wasm.call_stack_kib), (Some(60_000_000_000), Some(8000), Some(1024), Some(16 << 10)));
    assert!(set.engine().tool_list().is_empty());
    Ok(())
}

/// 진짜 팩으로 가져오기→열기→계산(기본값·바꾼 값)→PDF 붙이기→내보내기→다시 들이기(같음).
#[test]
fn golden_real_pack_imports_opens_runs_attaches_and_exports() -> TestResult {
    let root = tmp("flow")?;
    let Some(set) = real_packs(&root)? else { return Ok(()) };
    let engine = set.engine();
    let store = root.join("store");
    let src = root.join("in/r.mdsel");
    fs::write(&src, definition("test.s5flow"))?;
    let my = MySel::new(&store, Some(&engine));
    let reply = my.import(&src, false)?;
    assert_eq!((reply["status"].clone(), reply["problems"].clone()), (json!("imported"), json!([])), "{reply}");
    let opened: Value = serde_json::from_str(&my.open("test.s5flow")?)?;
    assert_eq!((opened["ok"].clone(), opened["problems"].clone(), opened["definition"]["id"].clone()), (json!(true), json!([]), json!("test.s5flow")), "{opened}");
    let run: Value = serde_json::from_str(&my.run("test.s5flow", None)?)?;
    assert_eq!((run["ok"].clone(), run["rows"].as_array().map(Vec::len)), (json!(true), Some(2)), "{run}");
    let run: Value = serde_json::from_str(&my.run("test.s5flow", Some("{\"x\": 5}"))?)?;
    assert_eq!(run["ok"], true, "{run}");
    let pdf = root.join("in/g.pdf");
    fs::write(&pdf, "%PDF-1.4\n시험용\n%%EOF\n")?;
    assert_eq!(my.attach_pdf("test.s5flow", &pdf)?["source"]["id"], "P1");
    assert_eq!(serde_json::from_str::<Value>(&my.open("test.s5flow")?)?["problems"], json!([]), "첨부한 정의도 검사 통과");
    let dest = root.join("out/r.mdpack");
    assert_eq!(my.export("test.s5flow", &dest, true)?["pdf_count"], 1);
    assert_eq!(my.import(&dest, false)?["status"], "same");
    Ok(())
}

/// 나쁜 정의는 문제 목록과 함께 거절하고 저장소를 건드리지 않는다.
#[test]
fn regression_real_pack_rejects_a_bad_definition_and_stores_nothing() -> TestResult {
    let root = tmp("bad")?;
    let Some(set) = real_packs(&root)? else { return Ok(()) };
    let store = root.join("store");
    let bad = definition("test.s5bad").replace("x + row.n", "x +* row.n");
    fs::write(root.join("in/b.mdsel"), &bad)?;
    let reply = MySel::new(&store, Some(&set.engine())).import(&root.join("in/b.mdsel"), false)?;
    assert_eq!(reply["status"], "invalid", "{reply}");
    assert!(reply["problems"].as_array().is_some_and(|p| !p.is_empty()), "{reply}");
    assert!(!store.join("test.s5bad.mdsel").exists());
    Ok(())
}

/// 문법 오류 글 `식 문법 오류: <글> (식 `…` 의 N번째 글자)` 에서 <글> 은 견주지 않는다(R0632 사용자 2026-11-22, 셀렉터 `scripts/rust_diff.py` 와 같은 규칙) — 식과 자리는 견준다.
fn without_syntax_text(reply: &str) -> String {
    const HEAD: &str = "식 문법 오류: ";
    const TAIL: &str = " (식 `";
    let mut out = String::with_capacity(reply.len());
    let mut rest = reply;
    while let Some(at) = rest.find(HEAD) {
        let (before, after) = rest.split_at(at + HEAD.len());
        out.push_str(&before[..at]);
        out.push_str("식 문법 오류");
        match after.find(TAIL) {
            Some(end) => rest = &after[end..],
            None => {
                rest = after;
                out.push_str(": ");
            }
        }
    }
    out.push_str(rest);
    out
}

/// 글자(문자열 안은 건너뜀)로 센 JSON 괄호 중첩 깊이.
fn nesting(text: &str) -> usize {
    let (mut depth, mut max, mut in_str, mut escaped) = (0usize, 0usize, false, false);
    for c in text.chars() {
        match (in_str, escaped, c) {
            (true, true, _) => escaped = false,
            (true, false, '\\') => escaped = true,
            (true, false, '"') => in_str = false,
            (true, ..) => {}
            (false, _, '"') => in_str = true,
            (false, _, '[' | '{') => {
                depth += 1;
                max = max.max(depth);
            }
            (false, _, ']' | '}') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

#[cfg(feature = "py-oracle")]
/// 요청 안 JSON 글(정의·값)의 가장 깊은 중첩.
fn request_depth(input: &str) -> usize {
    let Ok(request) = serde_json::from_str::<Value>(input) else { return nesting(input) };
    ["definition", "values"].iter().filter_map(|k| request[k].as_str()).map(nesting).max().unwrap_or(0).max(nesting(input))
}

#[cfg(feature = "py-oracle")]
/// 받아들인 차이 네 갈래(R0647: 깊은 JSON · `\N{이름}` · 문법 오류 자리 · `rows_from` 의 거절 글) 중 어디인가. 아니면 None.
fn accepted_difference(input: &str, python: &Result<String, String>, python_text: &str, wasm: &str) -> Option<&'static str> {
    if request_depth(input) > 950 {
        return Some("깊은 JSON");
    }
    // 이스케이프가 겹겹이라 정확한 글자 수 대신 `\` 와 `N{` 가 함께 있는지만 본다(갈래 이름표용, 판정에는 안 쓴다).
    if input.contains("N{") && input.contains('\\') {
        return Some("\\N{이름}");
    }
    // 옛 길은 요청이 JSON 이 아니면 엔진에 보내기 전에 거절한다(`MySel` 은 늘 JSON 을 만들어 보내므로 앱에서는 안 생긴다).
    if python.is_err() && serde_json::from_str::<Value>(input).is_err() {
        return Some("JSON 아닌 요청(옛 길 전송 앞단 거절)");
    }
    if python_text.contains("식 문법 오류") && wasm.contains("식 문법 오류") {
        return Some("문법 오류 자리");
    }
    input.contains("rows_from").then_some("rows_from")
}

/// 요청 글 몇 개를 파이썬 엔진 `mysel` 과 wasm 에 같이 보내 응답 글을 견준다(문법 오류 글은 위 규칙대로). 말뭉치는 `PAD_MYSEL_CORPUS`(없으면 정의 한 벌과 고장 요청 몇 개), 개수는 `PAD_MYSEL_CORPUS_MAX`(기본 300).
/// 같지 않은 줄은 받아들인 네 갈래 안이어야 하고 그 밖의 차이가 하나라도 있으면 실패한다. 갈래별 수는 출력한다.
#[cfg(feature = "py-oracle")]
#[test]
fn golden_wasm_reply_equals_the_python_engine_reply_except_the_accepted_differences() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 파이썬 대조");
        return Ok(());
    };
    let manifest: Value = serde_json::from_str(&fs::read_to_string(engine_dir.join("manifest.json"))?)?;
    if !manifest["tools"].as_array().is_some_and(|t| t.iter().any(|n| n == "mysel")) {
        eprintln!("건너뜀: 이 엔진 manifest 에 mysel 이 없다");
        return Ok(());
    }
    let def = definition("test.s5eq");
    let mut inputs = vec![
        json!({ "op": "check", "definition": def }).to_string(),
        json!({ "op": "run", "definition": def, "values": null }).to_string(),
        json!({ "op": "run", "definition": def, "values": "{\"x\": 5}" }).to_string(),
        json!({ "op": "run", "definition": def, "values": "{\"x\": \"가\"}" }).to_string(),
        json!({ "op": "check", "definition": "{" }).to_string(),
        json!({ "op": "nope" }).to_string(),
        "null".to_owned(),
        "[]".to_owned(),
    ];
    if let Some(path) = std::env::var_os("PAD_MYSEL_CORPUS") {
        let max: usize = std::env::var("PAD_MYSEL_CORPUS_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        for line in fs::read_to_string(path)?.lines().take(max) {
            inputs.push(serde_json::from_str::<Value>(line)?["in"].as_str().ok_or("in 이 글이 아니다")?.to_owned());
        }
    }
    let root = tmp("eq")?;
    let Some(set) = real_packs(&root)? else { return Ok(()) };
    let selector = Arc::new(pad_sel::Selector::default());
    fs::create_dir_all(root.join("log"))?;
    common::configure(&selector, &engine_dir, &root.join("log"));
    let python = common::bound(&selector, &engine_dir);
    let wasm = set.engine();
    let (mut same, mut kinds, mut unexpected) = (0usize, BTreeMap::<&str, usize>::new(), Vec::new());
    for input in &inputs {
        let (p, w) = (python.calc("mysel", input), wasm.calc("mysel", input));
        let (ps, ws) = (p.clone().unwrap_or_else(|e| e), w.clone().unwrap_or_else(|e| e));
        if p.is_ok() == w.is_ok() && without_syntax_text(&ps) == without_syntax_text(&ws) {
            same += 1;
        } else if let Some(kind) = accepted_difference(input, &p, &ps, &ws) {
            *kinds.entry(kind).or_default() += 1;
        } else {
            unexpected.push(format!("{}\n  python={ps:?}\n  wasm={ws:?}", input.chars().take(160).collect::<String>()));
        }
    }
    selector.shutdown();
    eprintln!("같음 {same} · 받아들인 차이 {kinds:?} · 그 밖 {} / 모두 {}건", unexpected.len(), inputs.len());
    assert!(unexpected.is_empty(), "받아들인 갈래 밖의 차이 {}건\n{}", unexpected.len(), unexpected.iter().take(5).cloned().collect::<Vec<_>>().join("\n"));
    Ok(())
}

#[test]
fn unit_syntax_text_is_cut_and_the_rest_kept() {
    assert_eq!(without_syntax_text("a 식 문법 오류: invalid character 'x' (U+0078) (식 `1x` 의 2번째 글자) b"), "a 식 문법 오류 (식 `1x` 의 2번째 글자) b");
    assert_eq!(without_syntax_text("식 문법 오류: 끝"), "식 문법 오류: 끝");
    assert_eq!(without_syntax_text("문법 없음"), "문법 없음");
    assert_eq!(nesting(r#"{"a":[[1],"[[["]}"#), 3);
    assert_eq!(nesting(r#""\"[[""#), 0);
}
