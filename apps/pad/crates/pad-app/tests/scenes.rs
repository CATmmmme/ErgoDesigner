//! 장면 읽기(src/scenes.rs, P2-L2) 시험(M8-S9 — 엔진 폴더가 없어져 주인 폴더 `Home` 을 직접 만들어 읽는 함수를 시험하고, 진짜 팩 길은 시험 팩 MINI 로 본다): 허용 경로 읽기, 목록 밖·다른 도구·`..`·절대경로 거절, 장면 없는 도구는 없음, 크기 상한, 목록과 다른 파일 거절.
use pad_app::scenes::{Home, MAX_SCENE_BYTES, SceneReader, figure_in, read_in, safe_scene_path, scene_refs};
use pad_sel::pack::{Consent, PackStore};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

struct Work(PathBuf);
impl Work {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pad-app-scenes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn put(root: &std::path::Path, rel: &str, text: &str) -> TestResult {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().ok_or("부모 없음")?)?;
    fs::write(p, text)?;
    Ok(())
}

/// 주인 폴더 하나를 읽는 시험용 읽기(`SceneReader` 가 팩 폴더에서 찾는 `Home` 과 같은 것).
struct Reader(Home);
impl Reader {
    fn read(&self, tool: &str, path: &str) -> Result<Option<String>, String> {
        read_in(&self.0, tool, path)
    }
    fn figure(&self, tool: &str) -> Result<Option<String>, String> {
        figure_in(&self.0, tool)
    }
    /// 이 폴더 밑 `packs/` 의 팩 기구 설명 — 폴더가 없으면 빈 객체.
    fn mech_info(&self) -> Value {
        SceneReader::new(PackStore::new(&self.0.root.join("packs"))).mech_info()
    }
}

/// 도구 a(장면 둘: 객체 안·배열 안), b(장면 하나), c(장면 없음)가 든 가짜 엔진 폴더. files 행 크기는 실제 파일과 같다.
fn engine(work: &Work, bad_row: bool) -> Result<Reader, Box<dyn StdError>> {
    let r = &work.0;
    let spec = |id: &str, body: Value| json!({"id": id, "inputs": [], "scene": body}).to_string();
    put(r, "data/tools/a/tool.json", &spec("a", json!({"path": "scene/tools/a/x.json", "by_input": [{"model": {"A": "scene/tools/a/y.json"}}]})))?;
    put(r, "data/tools/b/tool.json", &spec("b", json!({"path": "scene/tools/b/z.json"})))?;
    put(r, "data/tools/c/tool.json", &spec("c", json!(null)))?;
    let scenes = [("a/x", "{\"n\":1}"), ("a/y", "{\"n\":2}"), ("b/z", "{\"n\":3}")];
    let mut sizes = std::collections::BTreeMap::new();
    for (name, text) in scenes {
        put(r, &format!("data/scene/tools/{name}.json"), text)?;
        let bytes = if bad_row && name == "a/y" { 99 } else { text.len() };
        sizes.insert(format!("data/scene/tools/{name}.json"), bytes as u64);
    }
    put(r, "data/scene/tools/a/secret.json", "{\"n\":9}")?; // 묶음엔 있지만 tool.json 이 안 가리킴
    put(r, "data/other.txt", "x")?;
    Ok(Reader(Home { root: r.clone(), sizes }))
}

#[test]
fn golden_allowed_paths_are_read_exactly() -> TestResult {
    let w = Work::new("ok");
    let s = engine(&w, false)?;
    assert_eq!(s.read("a", "scene/tools/a/x.json")?.as_deref(), Some("{\"n\":1}"));
    assert_eq!(s.read("a", "scene/tools/a/y.json")?.as_deref(), Some("{\"n\":2}"), "by_input 안의 경로도 목록");
    assert_eq!(s.read("b", "scene/tools/b/z.json")?.as_deref(), Some("{\"n\":3}"));
    Ok(())
}

#[test]
fn edge_paths_outside_the_tool_list_are_refused() -> TestResult {
    let w = Work::new("deny");
    let s = engine(&w, false)?;
    for (tool, path) in [
        ("a", "scene/tools/a/secret.json"),   // 묶음에 있어도 목록 밖
        ("a", "scene/tools/b/z.json"),        // 다른 도구의 경로
        ("a", "scene/tools/a/../b/z.json"),   // ..
        ("a", "../manifest.json"),
        ("a", "/etc/passwd"),
        ("a", "C:/Windows/win.ini"),
        ("a", "scene\\tools\\a\\x.json"),
        ("a", "data/other.txt"),
        ("a", "scene/tools/a/x.json/"),
        ("a", "scene//tools/a/x.json"),
        ("a", ""),
    ] {
        assert!(s.read(tool, path).is_err(), "{tool} {path:?} 는 거절돼야 한다");
    }
    Ok(())
}

#[test]
fn edge_tool_without_scene_or_unknown_tool_is_none() -> TestResult {
    let w = Work::new("none");
    let s = engine(&w, false)?;
    assert_eq!(s.read("c", "scene/tools/c/q.json")?, None, "장면 없는 도구");
    assert_eq!(s.read("nope", "scene/tools/a/x.json")?, None, "모르는 도구");
    Ok(())
}

#[test]
fn edge_size_cap_and_listing_mismatch_are_refused() -> TestResult {
    let w = Work::new("size");
    let s = engine(&w, true)?;
    assert!(s.read("a", "scene/tools/a/y.json").is_err(), "files 행 크기와 다른 파일");
    assert!(s.read("a", "scene/tools/a/x.json").is_ok());
    assert_eq!(MAX_SCENE_BYTES, 8 * 1024 * 1024);
    let w2 = Work::new("big");
    engine(&w2, false)?;
    let big = "x".repeat(usize::try_from(MAX_SCENE_BYTES)? + 1);
    put(&w2.0, "data/scene/tools/a/x.json", &big)?;
    let s2 = Reader(Home { root: w2.0.clone(), sizes: [("data/scene/tools/a/x.json".to_owned(), big.len() as u64)].into() }); // 행 크기를 같게 — 상한만 넘는다
    let err = s2.read("a", "scene/tools/a/x.json").err().unwrap_or_default();
    assert!(err.contains("너무 큼"), "{err}");
    Ok(())
}

#[test]
fn regression_ref_rule_matches_selector_and_path_safety() {
    let spec = json!({"scene": {"path": "scene/a.json", "x": [{"k": "scene/b/c.json"}], "note": "scene/readme.md"}, "other": "xscene/d.json", "n": 3});
    assert_eq!(scene_refs(&spec).into_iter().collect::<Vec<_>>(), ["scene/a.json", "scene/b/c.json"]);
    assert!(safe_scene_path("scene/tools/ballscrew_fixed_free.json") && !safe_scene_path("scene/..json/../a.json") && !safe_scene_path("scene/a.txt"));
}

/// cmd 의 mklink·rmdir 는 `/` 섞인 경로를 못 읽는다.
fn win(p: &std::path::Path) -> String {
    p.to_string_lossy().replace('/', "\\")
}

/// 디렉터리 링크(Windows 정션)를 `link` 에 만든다. 못 만들면 false(시험은 건너뜀).
fn make_junction(link: &std::path::Path, target: &std::path::Path) -> bool {
    cfg!(windows) && std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(win(link)).arg(win(target)).output().is_ok_and(|o| o.status.success())
}

/// 연결만 뗀다(대상은 지우지 않는다).
fn drop_junction(link: &std::path::Path) {
    let _ = std::process::Command::new("cmd").args(["/c", "rmdir"]).arg(win(link)).output();
}

#[test]
fn edge_link_that_leaves_data_scene_is_refused() -> TestResult {
    let w = Work::new("link");
    let s = engine(&w, false)?;
    let outside = w.0.join("outside");
    put(&outside, "z.json", "{\"n\":3}")?; // 도구 b 의 장면과 같은 크기 — 목록 대조만으로는 못 거른다
    let link = w.0.join("data/scene/tools/b");
    fs::remove_dir_all(&link)?;
    if !make_junction(&link, &outside) {
        eprintln!("건너뜀: 디렉터리 링크를 만들 수 없음");
        return Ok(());
    }
    let got = s.read("b", "scene/tools/b/z.json");
    drop_junction(&link);
    assert!(got.is_err(), "링크로 data/scene 밖을 읽으면 안 된다: {got:?}");
    assert_eq!(s.read("a", "scene/tools/a/x.json")?.as_deref(), Some("{\"n\":1}"), "범위 안 장면은 그대로 읽힌다");
    Ok(())
}

/// 진짜 PackStore: 시험 키로 서명한 wasm 팩 `MINI`(장면 하나 — pad-sel 시험 자료, `scripts/make_test_packs.py mini`)를 설치해 SceneReader 로 읽는다. 변조한 팩은 읽지 않는다.
#[test]
fn regression_real_pack_scene_is_read_and_a_tampered_pack_is_not() -> TestResult {
    let w = Work::new("pack");
    let odpack = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs/MINI-s1.odpack");
    let manifest = pad_sel::Manifest::wasm_host();
    let store = PackStore::with_keys(&w.0.join("packs"), &[]); // 우리 키 목록을 비워 시험 키가 개인 키로 보이게
    let mut result = store.install(&odpack, &manifest, Consent::default()).map_err(|e| e.to_string())?;
    if let Err(hold) = &result {
        result = store.install(&odpack, &manifest, hold.consent().ok_or("허락할 수 없는 멈춤")?).map_err(|e| e.to_string())?;
    }
    result.map_err(|h| format!("설치가 멈춤: {h:?}"))?;
    let dir = store.scan(&manifest).into_iter().find(|p| p.is_ok()).ok_or("정상 팩 없음")?.dir;
    let reader = SceneReader::new(store);
    assert_eq!(reader.read("mini", "scene/tools/mini/x.json")?.as_deref(), Some("{\"n\":1}"), "정상 팩에서 읽힘");
    assert!(reader.read("mini", "scene/tools/mini/other.json").is_err(), "tool.json 이 안 가리킨 경로");
    assert_eq!(reader.read("nope", "scene/tools/mini/x.json")?, None, "팩에 없는 도구");
    fs::write(dir.join("data/scene/tools/mini/x.json"), "{\"n\":2}")?; // 같은 크기, 다른 내용 — files 행 지문이 어긋난다
    assert_eq!(reader.read("mini", "scene/tools/mini/x.json")?, None, "files 행이 어긋난 팩에서는 읽지 않는다");
    Ok(())
}

// ---- BOOK 팩 기구 설명(mech_info_in) — 지어낸 글만 쓴다(교재 글은 시험에도 싣지 않는다, note-0363).
use pad_app::scenes::{MAX_MECH_FILES, MAX_MECH_FILE_BYTES, MECH_CONTENT_DIR, UNCHECKED_MARK, mech_info_in};

fn mech_home(w: &Work, files: &[(&str, String)]) -> Result<Home, Box<dyn StdError>> {
    let mut sizes = std::collections::BTreeMap::new();
    for (name, text) in files {
        put(&w.0, &format!("{MECH_CONTENT_DIR}/{name}"), text)?;
        sizes.insert(format!("{MECH_CONTENT_DIR}/{name}"), text.len() as u64);
    }
    Ok(Home { root: w.0.clone(), sizes })
}

fn mech_run(home: &Home) -> Value {
    let mut out = serde_json::Map::new();
    mech_info_in(home, &mut out);
    Value::Object(out)
}

#[test]
fn golden_mech_info_reads_id_summary_and_source_line() -> TestResult {
    let w = Work::new("mech-ok");
    let a = json!({"id": "worm", "summary": " 웜 설명 ", "refs": [{"book": "가짜책", "where": "3장", "url": "http://example.invalid/x", "checked": true}, {"book": "다른책", "where": "", "url": "", "checked": false}]});
    let b = json!({"summary": "이름에서 id", "refs": []}); // id 없음 → 12_toggle.json 의 toggle
    let home = mech_home(&w, &[("01_worm.json", a.to_string()), ("12_toggle.json", b.to_string())])?;
    assert_eq!(mech_run(&home), json!({"worm": {"summary": "웜 설명", "source": format!("가짜책 · 3장 / 다른책 ({UNCHECKED_MARK})")}, "toggle": {"summary": "이름에서 id", "source": ""}}));
    assert!(!mech_run(&home).to_string().contains("example.invalid"), "주소는 넣지 않는다");
    Ok(())
}

#[test]
fn golden_mech_info_marks_only_refs_whose_checked_is_false() -> TestResult {
    let w = Work::new("mech-checked");
    let refs = json!([
        {"book": "책가", "where": "1장", "checked": false},
        {"book": "책나", "where": "2장", "checked": true},
        {"book": "책다", "where": "3장"},
        {"book": "책라", "where": "4장", "checked": "false"},
        {"book": "", "where": "", "checked": false},
    ]);
    let home = mech_home(&w, &[("01_a.json", json!({"id": "a", "summary": "s", "refs": refs}).to_string())])?;
    assert_eq!(UNCHECKED_MARK, "쪽 확인 전", "선정기 mechbook.py 의 근거 표시와 같은 말");
    assert_eq!(mech_run(&home)["a"]["source"], json!(format!("책가 · 1장 ({UNCHECKED_MARK}) / 책나 · 2장 / 책다 · 3장 / 책라 · 4장")));
    Ok(())
}

#[test]
fn edge_mech_info_missing_folder_broken_json_and_bad_ids_give_nothing() -> TestResult {
    let w = Work::new("mech-none");
    let none = Home { root: w.0.clone(), sizes: Default::default() };
    assert_eq!(mech_run(&none), json!({}), "폴더가 없음");
    let home = mech_home(&w, &[
        ("01_broken.json", "{not json".into()),
        ("02_empty.json", json!({"id": "empty", "summary": "", "refs": []}).to_string()),
        ("03_bad.json", json!({"id": "../evil", "summary": "x"}).to_string()),
        ("04_upper.json", json!({"id": "Worm", "summary": "x"}).to_string()),
        ("05_text.json", json!({"id": "num", "summary": 7, "refs": "x"}).to_string()),
        ("06_ok.json", json!({"id": "ok", "summary": "남는 것"}).to_string()),
    ])?;
    assert_eq!(mech_run(&home), json!({"ok": {"summary": "남는 것", "source": ""}}));
    Ok(())
}

#[test]
fn edge_mech_info_size_count_and_listing_limits() -> TestResult {
    let w = Work::new("mech-cap");
    let big = json!({"id": "big", "summary": "x".repeat(usize::try_from(MAX_MECH_FILE_BYTES)?)}).to_string();
    let files = vec![("00_big.json", big), ("01_small.json", json!({"id": "small", "summary": "작음"}).to_string())];
    let mut home = mech_home(&w, &files)?;
    assert_eq!(mech_run(&home), json!({"small": {"summary": "작음", "source": ""}}), "파일당 상한 초과는 건너뜀");
    home.sizes.insert(format!("{MECH_CONTENT_DIR}/01_small.json"), 1); // files 행 크기와 다른 파일
    assert_eq!(mech_run(&home), json!({}));
    let names: Vec<String> = (0..MAX_MECH_FILES + 6).map(|i| format!("{i:03}_m{i}.json")).collect();
    let files: Vec<(&str, String)> = names.iter().map(|n| (n.as_str(), json!({"summary": "s"}).to_string())).collect();
    let w2 = Work::new("mech-many");
    let many = mech_run(&mech_home(&w2, &files)?);
    assert_eq!(many.as_object().map(|m| m.len()), Some(MAX_MECH_FILES), "개수 상한");
    Ok(())
}

#[test]
fn edge_mech_info_ignores_unlisted_files_and_escaping_rows() -> TestResult {
    let w = Work::new("mech-scope");
    let mut home = mech_home(&w, &[("01_a.json", json!({"id": "a", "summary": "목록 안"}).to_string())])?;
    put(&w.0, &format!("{MECH_CONTENT_DIR}/02_b.json"), &json!({"id": "b", "summary": "목록 밖"}).to_string())?; // files 행에 없음
    put(&w.0, "app/mdesign/tools/mechbook/secret.json", &json!({"id": "c", "summary": "폴더 밖"}).to_string())?;
    let leak = json!({"id": "c", "summary": "폴더 밖"}).to_string();
    home.sizes.insert(format!("{MECH_CONTENT_DIR}/../secret.json"), leak.len() as u64);
    home.sizes.insert(format!("{MECH_CONTENT_DIR}/sub/x.json"), 1);
    assert_eq!(mech_run(&home), json!({"a": {"summary": "목록 안", "source": ""}}));
    Ok(())
}

#[test]
fn edge_mech_info_without_packs_is_an_empty_object() -> TestResult {
    let w = Work::new("mech-nopack");
    let s = engine(&w, false)?;
    assert_eq!(s.mech_info(), json!({}), "팩 폴더 없음");
    Ok(())
}

// ---- 계산 도구 구조 그림(figure_in, R-toolfigs) — 그림 글은 선정기 볼나사 구조 그림(우리가 그린 그림) 묶은 꼴을 쓴다.
use pad_app::scenes::MAX_FIGURE_BYTES;

const FIGURE_FIXTURE: &str = include_str!("fixtures/toolfig/ballscrew_figure.json");

/// 도구 a(폴더 a, 그림 있음)·d(폴더 dir_d — 폴더 이름이 도구 이름과 다름, 그림 있음)·b(그림 없음). files 행은 `rows` 가 정한다: (경로, 바이트).
fn figure_engine(w: &Work, rows: &[(&str, u64)]) -> Result<Reader, Box<dyn StdError>> {
    let r = &w.0;
    put(r, "data/tools/a/tool.json", &json!({"id": "a", "inputs": []}).to_string())?;
    put(r, "data/tools/dir_d/tool.json", &json!({"id": "legacy_d", "web_id": "d", "inputs": []}).to_string())?;
    put(r, "data/tools/b/tool.json", &json!({"id": "b", "inputs": []}).to_string())?;
    put(r, "data/tools/a/figure.json", FIGURE_FIXTURE)?;
    put(r, "data/tools/dir_d/figure.json", "{\"id\":\"d\"}")?;
    Ok(Reader(Home { root: r.clone(), sizes: rows.iter().map(|(p, n)| ((*p).to_owned(), *n)).collect() }))
}

fn figure_rows() -> [(&'static str, u64); 2] {
    [("data/tools/a/figure.json", FIGURE_FIXTURE.len() as u64), ("data/tools/dir_d/figure.json", 10)]
}

#[test]
fn golden_figure_is_read_exactly_for_the_tool_whose_folder_holds_it() -> TestResult {
    let w = Work::new("fig-ok");
    let s = figure_engine(&w, &figure_rows())?;
    assert_eq!(s.figure("a")?.as_deref(), Some(FIGURE_FIXTURE));
    assert_eq!(s.figure("d")?.as_deref(), Some("{\"id\":\"d\"}"), "폴더 이름이 도구 이름과 달라도 도구의 폴더에서 읽는다");
    let v: Value = serde_json::from_str(FIGURE_FIXTURE)?;
    assert!(["id", "title", "caption", "svg"].iter().all(|k| v[*k].as_str().is_some_and(|t| !t.is_empty())));
    assert!(u64::try_from(FIGURE_FIXTURE.len())? < MAX_FIGURE_BYTES, "시험 그림은 상한 안");
    Ok(())
}

#[test]
fn edge_tool_without_figure_or_unknown_tool_is_none() -> TestResult {
    let w = Work::new("fig-none");
    let s = figure_engine(&w, &figure_rows())?;
    assert_eq!(s.figure("b")?, None, "그림 없는 도구(파일도 files 행도 없음)");
    assert_eq!(s.figure("nope")?, None, "모르는 도구");
    Ok(())
}

#[test]
fn edge_figure_listing_mismatch_is_refused() -> TestResult {
    let w = Work::new("fig-size");
    let s = figure_engine(&w, &[("data/tools/a/figure.json", 5), ("data/tools/dir_d/figure.json", 10)])?;
    let err = s.figure("a").err().unwrap_or_default();
    assert!(err.contains("묶음 목록과 다름"), "크기가 다른 파일: {err}");
    let w2 = Work::new("fig-unlisted");
    let s2 = figure_engine(&w2, &[("data/tools/dir_d/figure.json", 10)])?;
    assert!(s2.figure("a").err().unwrap_or_default().contains("묶음 목록에 없음"), "files 행 없이 파일만 있음");
    let w3 = Work::new("fig-gone");
    let s3 = figure_engine(&w3, &figure_rows())?;
    fs::remove_file(w3.0.join("data/tools/a/figure.json"))?;
    assert!(s3.figure("a").is_err(), "files 행만 있고 파일이 없음");
    Ok(())
}

#[test]
fn edge_figure_over_the_cap_is_refused() -> TestResult {
    let w = Work::new("fig-big");
    let big = "x".repeat(usize::try_from(MAX_FIGURE_BYTES)? + 1);
    let s = figure_engine(&w, &[("data/tools/a/figure.json", big.len() as u64)])?;
    put(&w.0, "data/tools/a/figure.json", &big)?; // 행 크기와 같게 — 상한만 넘는다
    let err = s.figure("a").err().unwrap_or_default();
    assert!(err.contains("너무 큼"), "{err}");
    Ok(())
}

#[cfg(unix)]
#[test]
fn edge_figure_link_that_leaves_the_tool_folder_is_refused() -> TestResult {
    let w = Work::new("fig-link");
    let s = figure_engine(&w, &figure_rows())?;
    let outside = w.0.join("outside.json");
    fs::write(&outside, FIGURE_FIXTURE)?; // 같은 크기 — 목록 대조만으로는 못 거른다
    fs::remove_file(w.0.join("data/tools/a/figure.json"))?;
    std::os::unix::fs::symlink(&outside, w.0.join("data/tools/a/figure.json"))?;
    let err = s.figure("a").err().unwrap_or_default();
    assert!(err.contains("밖을 가리킴"), "{err}");
    assert_eq!(s.figure("d")?.as_deref(), Some("{\"id\":\"d\"}"), "다른 도구는 그대로");
    Ok(())
}
