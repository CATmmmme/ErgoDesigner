//! 셀렉터 '계산서' 열기 계약(P1 G6, design-plan 5절 240줄): 셀렉터가 임시 폴더에 쓴 `.odpad` 를 패드가 열면 경로 없는 문서로 바꾸고 원본을 지운다.
//! 지우는 조건은 모두 함께일 때뿐이다 — (a) 연 파일의 부모 폴더가 임시 폴더(`Docs::set_sheet_dir`, 기본 `<OS 임시>/OdysseySelector/calc-sheets`)이고
//! 그 폴더와 위 두 단계에 링크·정션이 없으며, (b) 연 핸들로 쥔(읽기만 공유 — 쥔 동안 남이 바꾸거나 지우거나 이름을 바꿀 수 없음) 그 파일의
//! 머리말 meta 에 임시 표지 `"origin": "selector-calc-sheet"` 가 있다. 지우기는 그 핸들로만 한다(이름 바꾸기·되돌리기 없음).
//! 가짜 엔진으로 계약을 본다. 창 없음.
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

type TestResult = Result<(), Box<dyn StdError>>;

const ORIGIN: &str = "selector-calc-sheet";

/// 가짜 엔진. `intrude` 에 경로를 넣어 두면 첫 계산 중(= 열기가 파일을 쥔 동안)에 그 경로를 쓰기·지우기·이름 바꾸기·덧붙여 열기로 건드려 보고,
/// 넷 모두 막혔는지(실패했는지)를 `blocked` 에 남겨 열기 도중 다른 프로세스가 같은 경로를 바꾸려는 경쟁을 흉내 낸다.
#[derive(Default)]
struct Fake {
    intrude: Mutex<Option<PathBuf>>,
    blocked: Mutex<Vec<bool>>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "ballscrew").then(|| ToolInfo {
            pins: BTreeMap::from([("mass_kg".into(), "kg".into())]),
            catalog_sha256: Some("ab12".into()),
            input_keys: None,
        })
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        if let Some(path) = self.intrude.lock().ok().and_then(|mut s| s.take()) {
            let tries = [
                fs::write(&path, "intruder").is_err(),
                fs::remove_file(&path).is_err(),
                fs::rename(&path, path.with_extension("moved")).is_err(),
                fs::OpenOptions::new().append(true).open(&path).is_err(),
            ];
            if let Ok(mut b) = self.blocked.lock() {
                *b = tries.to_vec();
            }
        }
        Ok(r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","verdict_color":"ok","headline":"사용할 수 있습니다","items":[]}"#.into())
    }
}

/// 시험마다 따로 쓰는 폴더 셋: 임시 폴더(`sheets`)와 그 밖의 폴더(`elsewhere`), 앱 데이터 폴더(`data`).
struct Dirs {
    sheets: PathBuf,
    elsewhere: PathBuf,
    data: PathBuf,
}

fn dirs(name: &str) -> Result<Dirs, Box<dyn StdError>> {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-sheet-{name}"));
    let _ = fs::remove_dir_all(&root);
    let d = Dirs { sheets: root.join("calc-sheets"), elsewhere: root.join("elsewhere"), data: root.join("data") };
    for p in [&d.sheets, &d.elsewhere, &d.data] {
        fs::create_dir_all(p)?;
    }
    Ok(d)
}

fn docs_with(d: &Dirs, engine: Option<Arc<dyn SelectorEngine>>) -> Result<Docs, Box<dyn StdError>> {
    let mut docs = Docs::default();
    docs.set_data_dir(d.data.clone());
    docs.set_sheet_dir(d.sheets.clone());
    if let Some(e) = engine {
        docs.set_selector(e)?;
    }
    Ok(docs)
}

fn fake_docs(d: &Dirs) -> Result<Docs, Box<dyn StdError>> {
    docs_with(d, Some(Arc::new(CachedSelector::new(Fake::default()))))
}

/// 폴더 안 파일 이름 목록(정렬) - 열기가 이름을 바꾸거나 파일을 더하지 않았는지 본다.
fn names(dir: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut v = fs::read_dir(dir)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<Vec<_>, _>>()?;
    v.sort();
    Ok(v)
}

/// 시험 안에서 만든 정션(재분석 지점). 지울 때 `rmdir` 로 연결만 뗀다 — 대상은 그대로(Remove-Item -Recurse 는 대상까지 지운다).
#[cfg(windows)]
struct Junction(PathBuf);

#[cfg(windows)]
impl Junction {
    fn new(link: &Path, target: &Path) -> Result<Junction, Box<dyn StdError>> {
        let win = |p: &Path| p.to_string_lossy().replace('/', "\\");
        let out = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &win(link), &win(target)]).output()?;
        if !out.status.success() {
            return Err(format!("mklink 실패: {}", String::from_utf8_lossy(&out.stdout)).into());
        }
        Ok(Junction(link.to_path_buf()))
    }
}

#[cfg(windows)]
impl Drop for Junction {
    fn drop(&mut self) {
        let _ = std::process::Command::new("cmd").args(["/c", "rmdir", &self.0.to_string_lossy().replace('/', "\\")]).output();
    }
}

/// 셀렉터 생성기가 쓰는 모양의 계산서: 머리말(글) + 입력 영역(수식) + selector 영역. `origin` 이 None 이면 표지가 없다.
fn sheet_text(origin: Option<&str>) -> String {
    let mut meta = json!({"title": "볼스크류 계산서", "format_version": {"major": 1, "minor": 0}, "units_system": "SI"});
    if let Some(o) = origin {
        meta["origin"] = json!(o);
    }
    json!({
        "id": "sheet",
        "meta": meta,
        "sections": [{"id": "s1", "kind": "flow", "regions": [
            {"id": "head", "type": "text", "calc_on": false, "body": {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "머리말"}]}]}},
            {"id": "mass", "type": "math", "calc_on": true, "source": "mass := 100 kg"},
            {"id": "R", "type": "selector", "calc_on": true, "tool_id": "ballscrew", "inputs": {"mass_kg": "mass"}}
        ]}]
    })
    .to_string()
}

fn write(dir: &Path, name: &str, text: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let p = dir.join(name);
    fs::write(&p, text)?;
    Ok(p)
}

#[cfg(windows)] // 쓰는 시험이 모두 윈도 전용
fn id_of(summary: &Value) -> Result<&str, Box<dyn StdError>> {
    Ok(summary["id"].as_str().ok_or("id 없음")?)
}

fn warnings_text(summary: &Value) -> String {
    summary["warnings"].to_string()
}

#[cfg(windows)] // 계산서를 연 핸들로 쥐고 지우는 건 윈도 전용(held.rs, 리눅스는 쥐지 않고 보통 열기)
#[test]
fn golden_marked_sheet_in_the_temp_folder_opens_untitled_and_the_file_is_deleted() -> TestResult {
    let d = dirs("golden")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    let s = docs.open(&p)?;
    assert!(s["path"].is_null(), "경로 없는 문서: {s}");
    assert_eq!(s["dirty"], true, "원본이 사라졌으므로 저장 안 한 상태");
    assert_eq!(s["results"]["R"]["selector"]["validity"], "complete", "{}", s["results"]["R"]);
    assert!(!p.exists(), "원본 임시 파일은 열기 성공 직후 지운다");
    // 임시 표지는 문서에서 빠지고, 표지 때문의 '모르는 키' 경고도 없다.
    let text = pad_file::to_string(docs.document(id_of(&s)?).ok_or("문서 없음")?)?;
    assert!(!text.contains("origin") && !text.contains(ORIGIN), "{text}");
    assert!(!warnings_text(&s).contains("origin"), "{s}");
    Ok(())
}

#[cfg(windows)] // 계산서를 연 핸들로 쥐고 지우는 건 윈도 전용(held.rs, 리눅스는 쥐지 않고 보통 열기)
#[test]
fn regression_the_sheet_region_gets_the_current_engine_pins_when_it_had_none() -> TestResult {
    let d = dirs("pins")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    let s = docs.open(&p)?;
    let region = s["regions"].as_array().ok_or("영역 없음")?.iter().find(|r| r["id"] == "R").ok_or("R 없음")?;
    assert_eq!(region["selector"]["pins"], json!({"selector_version": "v-fake", "catalog_sha256": "ab12"}));
    Ok(())
}

#[test]
fn edge_only_one_of_the_two_conditions_opens_it_as_a_normal_file_and_keeps_it() -> TestResult {
    let d = dirs("one-of-two")?;
    let mut docs = fake_docs(&d)?;
    // (a) 임시 폴더 안이지만 표지 없음.
    let unmarked = write(&d.sheets, "unmarked.odpad", &sheet_text(None))?;
    let s = docs.open(&unmarked)?;
    assert_eq!(s["path"].as_str(), Some(unmarked.to_string_lossy().as_ref()));
    assert_eq!(s["dirty"], false);
    assert!(unmarked.exists());
    // (b) 표지는 있지만 임시 폴더 밖.
    let outside = write(&d.elsewhere, "marked.odpad", &sheet_text(Some(ORIGIN)))?;
    let s = docs.open(&outside)?;
    assert_eq!(s["path"].as_str(), Some(outside.to_string_lossy().as_ref()));
    assert!(outside.exists());
    // 보통 파일로 열었으므로 표지는 그대로 보존된다(모르는 키 경고로 알린다).
    assert!(warnings_text(&s).contains("origin"), "{s}");
    // 표지 값이 다르면 표지가 아니다.
    let other = write(&d.sheets, "other.odpad", &sheet_text(Some("something-else")))?;
    docs.open(&other)?;
    assert!(other.exists());
    // 임시 폴더의 하위 폴더는 임시 폴더가 아니다(부모가 정확히 그 폴더일 때만).
    fs::create_dir_all(d.sheets.join("sub"))?;
    let nested = write(&d.sheets.join("sub"), "n.odpad", &sheet_text(Some(ORIGIN)))?;
    docs.open(&nested)?;
    assert!(nested.exists());
    // 표지 없는 파일은 이름도 내용도 그대로이고 다른 파일이 생기지 않았다(이름 바꾸기 없음).
    assert_eq!(names(&d.sheets)?, ["other.odpad", "sub", "unmarked.odpad"]);
    assert_eq!(fs::read_to_string(&unmarked)?, sheet_text(None));
    Ok(())
}

#[test]
fn edge_a_file_that_fails_to_decode_is_not_deleted() -> TestResult {
    let d = dirs("bad")?;
    let mut docs = fake_docs(&d)?;
    // 표지는 있지만 JSON 이 끊긴 파일.
    let cut = write(&d.sheets, "cut.odpad", &sheet_text(Some(ORIGIN))[..60])?;
    assert!(docs.open(&cut).is_err());
    assert!(cut.exists());
    // 구조 오류(모르는 구역 종류).
    let bad = sheet_text(Some(ORIGIN)).replace("\"flow\"", "\"nope\"");
    let invalid = write(&d.sheets, "invalid.odpad", &bad)?;
    assert!(docs.open(&invalid).is_err_and(|e| e.contains("nope")));
    assert!(invalid.exists());
    assert_eq!(names(&d.sheets)?, ["cut.odpad", "invalid.odpad"], "읽기 실패면 아무것도 바꾸지 않는다");
    Ok(())
}

#[cfg(windows)] // 계산서를 연 핸들로 쥐고 지우는 건 윈도 전용(held.rs, 리눅스는 쥐지 않고 보통 열기)
#[test]
fn regression_save_asks_for_a_new_path_and_the_saved_file_has_no_temp_mark() -> TestResult {
    let d = dirs("save")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    let s = docs.open(&p)?;
    let id = id_of(&s)?.to_owned();
    assert!(docs.save(&id).is_err_and(|e| e.contains("다른 이름")), "경로가 없으니 새 경로를 묻는다");
    let target = d.elsewhere.join("saved.odpad");
    let saved = docs.save_as(&id, &target)?;
    assert_eq!(saved["dirty"], false);
    let text = fs::read_to_string(&target)?;
    assert!(!text.contains("origin") && !text.contains(ORIGIN), "{text}");
    // 저장본은 보통 파일이다: 다시 열어도 지워지지 않는다.
    let mut again = fake_docs(&d)?;
    again.open(&target)?;
    assert!(target.exists());
    Ok(())
}

#[cfg(windows)] // 계산서를 연 핸들로 쥐고 지우는 건 윈도 전용(held.rs, 리눅스는 쥐지 않고 보통 열기)
#[test]
fn regression_the_same_sheet_delivered_twice_opens_one_document() -> TestResult {
    let d = dirs("twice")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    // 실행 인자로 한 번, 두 번째 실행의 대기열로 한 번.
    let args = vec!["ergo-pad.exe".to_owned(), p.to_string_lossy().into_owned()];
    docs.queue_open(&p);
    let items = docs.take_pending(&args, &d.elsewhere);
    assert_eq!(items.len(), 2, "{items:?}");
    // 대기열 항목은 쌓을 때 먼저 열리고 실행 인자 항목은 맨 앞에 붙는다 — 어느 쪽이 먼저 열렸든 문서는 하나이고 뒤에 온 쪽이 경고를 받는다.
    let (first, second) = (&items[0]["opened"], &items[1]["opened"]);
    assert!(first.is_object() && second.is_object(), "둘 다 열기 결과: {items:?}");
    assert_eq!(first["id"], second["id"], "같은 문서");
    assert!(warnings_text(first).contains("이미 열려 있는 문서입니다") != warnings_text(second).contains("이미 열려 있는 문서입니다"), "{items:?}");
    // 문서 하나만 열려 있다 — 새 문서 id 가 d2 로 이어진다.
    assert_eq!(docs.new_doc()?["id"], "d2");
    // 문서를 닫은 뒤 같은 경로가 또 오면(파일은 이미 없음) 읽기 오류로 알린다.
    docs.close(id_of(first)?)?;
    assert!(docs.open(&p).is_err());
    Ok(())
}

#[cfg(windows)] // 계산서를 연 핸들로 쥐고 지우는 건 윈도 전용(held.rs, 리눅스는 쥐지 않고 보통 열기)
#[test]
fn regression_a_new_file_with_a_used_name_is_read_not_mistaken_for_the_old_sheet() -> TestResult {
    let d = dirs("reuse-name")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    let first = docs.open(&p)?;
    fs::write(&p, sheet_text(Some(ORIGIN)))?;
    let second = docs.open(&p)?;
    assert_ne!(first["id"], second["id"], "파일이 다시 생겼으면 새 문서로 연다");
    assert!(!p.exists());
    Ok(())
}

#[test]
fn edge_a_marked_file_without_the_odpad_extension_is_not_deleted() -> TestResult {
    let d = dirs("ext")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.txt", &sheet_text(Some(ORIGIN)))?;
    let s = docs.open(&p)?;
    assert!(s["path"].is_string());
    assert!(p.exists());
    Ok(())
}

/// Codex 1차 2(높음): `<임시>`·`<임시>/OdysseySelector`·`calc-sheets` 중 하나라도 링크·정션이면 그 아래 표지 파일은 지우지 않고 보통 파일로 연다 —
/// 정규화하면 바깥 폴더가 '임시 폴더'로 보여 바깥 파일을 지울 수 있다.
#[cfg(windows)]
#[test]
fn regression_a_link_in_the_temp_folder_chain_keeps_the_file_and_opens_it_normally() -> TestResult {
    for linked in ["top", "middle", "dir"] {
        let d = dirs(&format!("link-{linked}"))?;
        let root = d.elsewhere.parent().ok_or("root")?.to_path_buf();
        let real = root.join("outside").join("OdysseySelector").join("calc-sheets");
        fs::create_dir_all(&real)?;
        let sheet_dir = root.join("tmp").join("OdysseySelector").join("calc-sheets");
        let (link, target) = match linked {
            "top" => (root.join("tmp"), root.join("outside")),
            "middle" => {
                fs::create_dir_all(root.join("tmp"))?;
                (root.join("tmp").join("OdysseySelector"), root.join("outside").join("OdysseySelector"))
            }
            _ => {
                fs::create_dir_all(root.join("tmp").join("OdysseySelector"))?;
                (sheet_dir.clone(), real.clone())
            }
        };
        let _junction = Junction::new(&link, &target)?;
        let victim = write(&real, "v.odpad", &sheet_text(Some(ORIGIN)))?;
        let mut docs = Docs::default();
        docs.set_data_dir(d.data.clone());
        docs.set_sheet_dir(sheet_dir.clone());
        docs.set_selector(Arc::new(CachedSelector::new(Fake::default())))?;
        let s = docs.open(&sheet_dir.join("v.odpad"))?;
        assert!(s["path"].is_string(), "{linked}: 보통 문서로 열린다 {s}");
        assert!(victim.exists(), "{linked}: 바깥 폴더의 파일을 지웠다");
        assert_eq!(names(&real)?, ["v.odpad"], "{linked}");
    }
    Ok(())
}

/// Codex 1차 3·2차 1·2: 연 핸들로 쥐는 동안에는 남이 같은 경로를 쓰거나 지우거나 이름을 바꾸거나 덧붙여 열 수 없다(넷 모두 실패) - 이름 바꿔 차지하지
/// 않으므로 차지 이름 충돌·되돌리기 실패가 애초에 없다. 쥔 파일만 지워진다.
#[cfg(windows)]
#[test]
fn regression_while_held_others_cannot_write_delete_rename_or_append_the_same_path() -> TestResult {
    let d = dirs("held")?;
    let fake = Arc::new(Fake::default());
    let mut docs = Docs::default();
    docs.set_data_dir(d.data.clone());
    docs.set_sheet_dir(d.sheets.clone());
    struct Shared(Arc<Fake>);
    impl SelectorEngine for Shared {
        fn version(&self) -> String {
            self.0.version()
        }
        fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
            self.0.tool(tool_id)
        }
        fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
            self.0.calc(tool_id, input)
        }
    }
    docs.set_selector(Arc::new(CachedSelector::new(Shared(fake.clone()))))?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    *fake.intrude.lock().map_err(|e| e.to_string())? = Some(p.clone());
    let s = docs.open(&p)?;
    assert_eq!(*fake.blocked.lock().map_err(|e| e.to_string())?, [true; 4], "쥔 동안 쓰기·지우기·이름 바꾸기·덧붙여 열기가 모두 막힌다");
    assert!(s["path"].is_null(), "{s}");
    assert_eq!(s["title"], "볼스크류 계산서");
    assert_eq!(names(&d.sheets)?, Vec::<String>::new(), "쥔 파일만 지워지고 다른 파일은 없다");
    Ok(())
}

/// 표지 없는 파일도 쥐었다가 놓는다: 열기가 끝난 뒤에는 이름도 내용도 그대로이고 다시 바꿀 수 있다.
#[cfg(windows)]
#[test]
fn edge_an_unmarked_file_is_released_after_opening_and_stays_as_it_was() -> TestResult {
    let d = dirs("released")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "u.odpad", &sheet_text(None))?;
    docs.open(&p)?;
    assert_eq!(fs::read_to_string(&p)?, sheet_text(None));
    fs::write(&p, "다시 쓸 수 있다")?;
    assert_eq!(names(&d.sheets)?, ["u.odpad"]);
    Ok(())
}

/// 실제 경로 비교는 대소문자·`\\?\` 접두 차이를 같게 본다(임시 폴더를 어떻게 적어 주든 그 폴더 안 계산서는 지운다).
#[cfg(windows)]
#[test]
fn edge_the_real_path_compare_ignores_case_and_the_extended_prefix() -> TestResult {
    let d = dirs("realpath")?;
    let base = fs::canonicalize(&d.sheets)?; // `\\?\X:\…`
    let plain = PathBuf::from(base.to_string_lossy().trim_start_matches(r"\\?\"));
    let spellings = [PathBuf::from(plain.to_string_lossy().to_uppercase()), base.clone(), PathBuf::from(plain.to_string_lossy().to_lowercase())];
    for (i, dir) in spellings.into_iter().enumerate() {
        let mut docs = Docs::default();
        docs.set_data_dir(d.data.clone());
        docs.set_sheet_dir(dir.clone());
        docs.set_selector(Arc::new(CachedSelector::new(Fake::default())))?;
        let p = write(&d.sheets, &format!("c{i}.odpad"), &sheet_text(Some(ORIGIN)))?;
        let s = docs.open(&plain.join(format!("C{i}.ODPAD")))?;
        assert!(s["path"].is_null() && !p.exists(), "{}: {s}", dir.display());
    }
    Ok(())
}

/// Codex 2차 3: 소문자로 바꾸면 같아지는 서로 다른 이름 `İ.odpad`·`i̇.odpad` 는 서로 다른 계산서다 - 첫 경로를 다시 받으면 첫 문서를 가리킨다.
#[cfg(windows)]
#[test]
fn regression_names_that_lowercase_to_the_same_text_are_different_sheets() -> TestResult {
    let d = dirs("unicode-case")?;
    let mut docs = fake_docs(&d)?;
    let a = write(&d.sheets, "\u{130}.odpad", &sheet_text(Some(ORIGIN)))?;
    let b = write(&d.sheets, "i\u{307}.odpad", &sheet_text(Some(ORIGIN)).replace("볼스크류 계산서", "둘째"))?;
    let first = docs.open(&a)?;
    let second = docs.open(&b)?;
    assert_ne!(first["id"], second["id"]);
    let again = docs.open(&a)?;
    assert_eq!(again["id"], first["id"], "첫 경로는 첫 문서");
    assert_eq!(again["title"], "볼스크류 계산서");
    Ok(())
}

/// 검토 2(중간): 쥔 뒤 이미 열린 계산서(지우기가 실패해 파일이 남음)면 새 문서를 만들지 않고 그 문서를 돌려준다. 읽기 전용 표지 파일은 삭제 표시가 거부된다
/// (지우기 조건을 넓히지 않는다 - 읽기 전용 무시 없음). 파일은 남고 문서는 하나다.
#[cfg(windows)]
#[test]
#[allow(clippy::permissions_set_readonly_false)] // Windows 전용 시험: 읽기 전용 속성만 끈다(유닉스 권한 문제 없음)
fn regression_a_read_only_sheet_that_cannot_be_deleted_opens_one_document_when_delivered_twice() -> TestResult {
    let d = dirs("readonly")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "ro.odpad", &sheet_text(Some(ORIGIN)))?;
    let mut perm = fs::metadata(&p)?.permissions();
    perm.set_readonly(true);
    fs::set_permissions(&p, perm)?;
    let first = docs.open(&p)?;
    assert!(warnings_text(&first).contains("지우지 못했습니다"), "지우기 갈래를 탔는지: {first}");
    let second = docs.open(&p)?;
    let kept = p.exists();
    let new_id = docs.new_doc()?["id"].clone();
    let mut perm = fs::metadata(&p)?.permissions();
    perm.set_readonly(false);
    fs::set_permissions(&p, perm)?;
    assert_eq!(first["id"], second["id"], "같은 계산서는 열린 문서 하나로");
    assert!(warnings_text(&second).contains("이미 열려 있는 문서입니다"), "{second}");
    assert!(kept, "못 지운 파일은 남는다");
    assert_eq!(new_id, "d2", "문서가 하나만 열려 있다");
    Ok(())
}

/// 검토 1(중간): 이웃 폴더 `calc-ſheets`(U+017F)는 임시 폴더 `calc-sheets` 가 아니다 - 대문자 합침(ſ→S)으로 같게 보고 그 안의 표지 파일을 지우면 안 된다.
#[cfg(windows)]
#[test]
fn regression_a_marked_file_in_the_neighbor_folder_with_a_long_s_is_kept_and_opened_normally() -> TestResult {
    let d = dirs("long-s-folder")?;
    let neighbor = d.sheets.with_file_name("calc-\u{17f}heets");
    fs::create_dir_all(&neighbor)?;
    let victim = write(&neighbor, "v.odpad", &sheet_text(Some(ORIGIN)))?;
    let mut docs = fake_docs(&d)?;
    let s = docs.open(&victim)?;
    assert!(s["path"].is_string(), "보통 문서로 열린다: {s}");
    assert!(victim.exists(), "이웃 폴더의 파일을 지웠다");
    Ok(())
}

/// 검토 1(중간): 키도 실제 경로 글자 그대로라 `ſ.odpad` 와 `S.odpad` 는 다른 파일이다 - 첫 경로를 또 받으면 첫 문서를 가리킨다.
#[cfg(windows)]
#[test]
fn regression_names_that_differ_by_a_long_s_are_different_sheets() -> TestResult {
    let d = dirs("long-s-name")?;
    let mut docs = fake_docs(&d)?;
    let a = write(&d.sheets, "\u{17f}.odpad", &sheet_text(Some(ORIGIN)))?;
    let b = write(&d.sheets, "S.odpad", &sheet_text(Some(ORIGIN)).replace("볼스크류 계산서", "둘째"))?;
    let first = docs.open(&a)?;
    let second = docs.open(&b)?;
    assert_ne!(first["id"], second["id"]);
    let again = docs.open(&a)?;
    assert_eq!(again["id"], first["id"], "첫 경로는 첫 문서");
    assert_eq!(again["title"], "볼스크류 계산서");
    Ok(())
}

/// 다른 프로세스가 읽기 공유로만 쥔 표지 파일은 쥘 수 없어 보통 열기로 가고, 같은 경로를 두 번 받아도 문서는 하나다(보통 열기 경로 - 지우기 갈래 아님).
#[cfg(windows)]
#[test]
fn regression_a_sheet_held_by_another_process_opens_normally_and_twice_gives_one_document() -> TestResult {
    use std::os::windows::fs::OpenOptionsExt;
    let d = dirs("locked")?;
    let mut docs = fake_docs(&d)?;
    let p = write(&d.sheets, "a.odpad", &sheet_text(Some(ORIGIN)))?;
    let hold = fs::OpenOptions::new().read(true).share_mode(1).open(&p)?; // FILE_SHARE_READ 만: 지우기·이름 바꾸기가 막힌다
    let first = docs.open(&p)?;
    let second = docs.open(&p)?;
    assert_eq!(first["id"], second["id"], "같은 계산서는 열린 문서 하나로");
    drop(hold);
    assert_eq!(docs.new_doc()?["id"], "d2", "문서가 하나만 열려 있다");
    Ok(())
}

/// Codex 1차 7(낮음): Windows 파일 이름은 대소문자를 가리지 않으므로, 소비한 `A.odpad` 를 `a.odpad` 로 다시 받아도 열린 문서를 가리킨다.
#[cfg(windows)]
#[test]
fn edge_a_sheet_redelivered_with_different_file_name_case_points_to_the_open_document() -> TestResult {
    let d = dirs("case")?;
    let mut docs = fake_docs(&d)?;
    let upper = write(&d.sheets, "A.odpad", &sheet_text(Some(ORIGIN)))?;
    let first = docs.open(&upper)?;
    assert!(!upper.exists());
    let second = docs.open(&d.sheets.join("a.odpad"))?;
    assert_eq!(first["id"], second["id"]);
    Ok(())
}
