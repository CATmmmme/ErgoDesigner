//! W8-10 P2-L6 내 선정기 편집 뒤쪽(pad-app `mysel.rs` 의 `MySel::save`·`open` 의 `hash`) 시험: 새로 만들기·고치기·충돌·stale·엔진 검사 실패·id 불일치·나쁜 id·엔진 없음·첨부 PDF 보존·쓰기 실패.
//! 엔진은 `mysel_l5.rs` 와 같은 가짜(`check` 는 정의를 그대로 돌려주고 `"bad": true` 면 문제 하나). 정의·값·PDF 는 지어낸 '시험용'. 시험 폴더는 끝나면 지운다. 창 없음.
use pad_app::mysel::MySel;
use pad_core::{SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
};

type TestResult = Result<(), Box<dyn StdError>>;

struct Tmp {
    root: PathBuf,
    store: PathBuf,
}

impl Tmp {
    fn new(name: &str) -> Result<Tmp, Box<dyn StdError>> {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-l6-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;
        Ok(Tmp { store: root.join("store"), root })
    }
    fn file(&self, id: &str) -> PathBuf {
        self.store.join(format!("{id}.mdsel"))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct Fake;

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "mysel").then(ToolInfo::default)
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        let request: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
        let reply = match serde_json::from_str::<Value>(request["definition"].as_str().unwrap_or_default()) {
            Ok(def) => {
                let problems = if def["bad"] == true { json!(["시험용 문제"]) } else { json!([]) };
                json!({ "ok": true, "op": "check", "problems": problems, "definition": def, "initial": { "x": "2" } })
            }
            Err(_) => json!({ "ok": true, "op": "check", "problems": ["JSON 이 아닙니다"], "definition": null, "initial": null }),
        };
        Ok(reply.to_string())
    }
}

fn def(id: &str, name: &str) -> String {
    format!("{{\"format\":\"test/1\",\"id\":{},\"name\":{},\"note\":\"시험용\"}}", json!(id), json!(name))
}

fn status(reply: &Value) -> &str {
    reply["status"].as_str().unwrap_or_default()
}

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                out.extend(files_under(&e.path()).into_iter().map(|f| format!("{name}/{f}")));
            } else {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

/// 새로 만들어 두고 그 `open` 지문을 돌려준다.
fn make(my: &MySel, id: &str, text: &str) -> Result<String, Box<dyn StdError>> {
    let reply = my.save(None, text, None)?;
    assert_eq!(status(&reply), "saved", "{reply}");
    Ok(serde_json::from_str::<Value>(&my.open(id)?)?["hash"].as_str().ok_or("hash")?.to_owned())
}

// ---- golden ----

#[test]
fn golden_create_then_open_returns_text_and_hash_then_edit_replaces() -> TestResult {
    let t = Tmp::new("golden")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let text = def("t.one", "시험용 하나");
    let reply = my.save(None, &text, None)?;
    assert_eq!(reply, json!({ "status": "saved", "id": "t.one", "name": "시험용 하나", "hash": sha(&text), "created": true, "problems": [] }));
    assert_eq!(fs::read(t.file("t.one"))?, text.as_bytes(), "받은 글 그대로");
    assert_eq!(my.list()?["items"], json!([{ "id": "t.one", "name": "시험용 하나", "pdfs": [] }]), "목록 필드는 그대로");
    let opened: Value = serde_json::from_str(&my.open("t.one")?)?;
    assert_eq!((opened["hash"].clone(), opened["definition"]["name"].clone(), opened["ok"].clone()), (json!(sha(&text)), json!("시험용 하나"), json!(true)));
    assert_eq!(opened["text"], json!(text), "저장된 원본 글 그대로");

    let next = def("t.one", "시험용 둘");
    let reply = my.save(Some("t.one"), &next, Some(&sha(&text)))?;
    assert_eq!(reply, json!({ "status": "saved", "id": "t.one", "name": "시험용 둘", "hash": sha(&next), "created": false, "problems": [] }));
    let opened: Value = serde_json::from_str(&my.open("t.one")?)?;
    assert_eq!((opened["hash"].clone(), opened["definition"]["name"].clone()), (json!(sha(&next)), json!("시험용 둘")), "open 이 새 글을 돌려줌");
    assert_eq!(fs::read(t.store.join("replaced/t.one_1.mdsel"))?, text.as_bytes(), "옛 글은 replaced/ 에 복사");
    assert_eq!(files_under(&t.store), ["replaced/t.one_1.mdsel", "t.one.mdsel"], "임시 파일 남지 않음");
    // 같은 글로 다시 저장하면 쓰지도 백업하지도 않는다.
    assert_eq!(status(&my.save(Some("t.one"), &next, Some(&sha(&next)))?), "saved");
    assert_eq!(files_under(&t.store), ["replaced/t.one_1.mdsel", "t.one.mdsel"]);
    Ok(())
}

// ---- 새로 만들기 ----

#[test]
fn create_with_existing_id_is_conflict_and_keeps_the_old_file() -> TestResult {
    let t = Tmp::new("conflict")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let first = def("t.dup", "먼저");
    make(&my, "t.dup", &first)?;
    let reply = my.save(None, &def("t.dup", "나중"), None)?;
    assert_eq!(reply, json!({ "status": "conflict", "id": "t.dup", "name": "나중" }));
    assert_eq!(fs::read(t.file("t.dup"))?, first.as_bytes());
    assert_eq!(files_under(&t.store), ["t.dup.mdsel"]);
    Ok(())
}

#[test]
fn create_without_a_usable_id_is_invalid_and_writes_nothing() -> TestResult {
    let t = Tmp::new("noid")?;
    let my = MySel::new(&t.store, Some(&Fake));
    for text in ["{\"format\":\"test/1\",\"name\":\"id 없음\"}".to_owned(), def("../evil", "경로"), def("a/b", "슬래시"), def("CON", "장치 이름"), "{".to_owned()] {
        let reply = my.save(None, &text, None)?;
        assert_eq!(status(&reply), "invalid", "{text}: {reply}");
        assert!(reply["problems"].as_array().is_some_and(|p| !p.is_empty()), "{reply}");
    }
    assert!(!t.store.exists(), "아무것도 만들지 않는다");
    Ok(())
}

#[test]
fn oversized_text_is_invalid() -> TestResult {
    let t = Tmp::new("big")?;
    let mut my = MySel::new(&t.store, Some(&Fake));
    my.limits.definition = 50;
    let reply = my.save(None, &def("t.big", &"가".repeat(40)), None)?;
    assert_eq!(status(&reply), "invalid", "{reply}");
    assert!(!t.store.exists());
    Ok(())
}

// ---- 고치기 ----

#[test]
fn engine_check_failure_changes_nothing() -> TestResult {
    let t = Tmp::new("check-fail")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let text = def("t.chk", "시험용");
    let hash = make(&my, "t.chk", &text)?;
    let bad = "{\"format\":\"test/1\",\"id\":\"t.chk\",\"name\":\"고침\",\"bad\":true}";
    let reply = my.save(Some("t.chk"), bad, Some(&hash))?;
    assert_eq!(reply, json!({ "status": "invalid", "problems": ["시험용 문제"] }));
    assert_eq!(status(&my.save(None, &bad.replace("t.chk", "t.new"), None)?), "invalid");
    assert_eq!(fs::read(t.file("t.chk"))?, text.as_bytes());
    assert_eq!(files_under(&t.store), ["t.chk.mdsel"], "백업도 새 파일도 없음");
    Ok(())
}

#[test]
fn stale_expected_does_not_overwrite_a_changed_file() -> TestResult {
    let t = Tmp::new("stale")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let hash = make(&my, "t.st", &def("t.st", "열 때"))?;
    // 다른 창이 그 사이 바꾼 것
    let other = def("t.st", "다른 창");
    assert_eq!(status(&my.save(Some("t.st"), &other, Some(&hash))?), "saved");
    let reply = my.save(Some("t.st"), &def("t.st", "내 고침"), Some(&hash))?;
    assert_eq!(reply, json!({ "status": "stale", "id": "t.st", "hash": sha(&other) }), "지금 저장본 지문을 알려 준다");
    assert_eq!(fs::read(t.file("t.st"))?, other.as_bytes());
    assert_eq!(files_under(&t.store), ["replaced/t.st_1.mdsel", "t.st.mdsel"], "stale 은 백업도 안 만든다");
    Ok(())
}

#[test]
fn edit_with_a_different_inner_id_is_refused() -> TestResult {
    let t = Tmp::new("inner-id")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let text = def("t.a", "에이");
    let hash = make(&my, "t.a", &text)?;
    let reply = my.save(Some("t.a"), &def("t.b", "비"), Some(&hash))?;
    assert_eq!(status(&reply), "invalid", "{reply}");
    assert!(reply["problems"][0].as_str().is_some_and(|p| p.contains("t.b") && p.contains("t.a")), "{reply}");
    assert_eq!(files_under(&t.store), ["t.a.mdsel"]);
    assert_eq!(fs::read(t.file("t.a"))?, text.as_bytes());
    Ok(())
}

#[test]
fn edit_of_a_missing_definition_or_without_expected_is_an_error() -> TestResult {
    let t = Tmp::new("missing")?;
    let my = MySel::new(&t.store, Some(&Fake));
    assert!(my.save(Some("t.none"), &def("t.none", "없음"), Some("x")).is_err());
    assert!(!t.store.exists(), "없는 정의를 고치려다 새로 만들지 않는다");
    make(&my, "t.has", &def("t.has", "있음"))?;
    assert!(my.save(Some("t.has"), &def("t.has", "고침"), None).is_err(), "expected 없이는 고치지 않는다");
    assert_eq!(files_under(&t.store), ["t.has.mdsel"]);
    Ok(())
}

#[test]
fn bad_id_argument_is_an_error() -> TestResult {
    let t = Tmp::new("bad-id")?;
    let my = MySel::new(&t.store, Some(&Fake));
    make(&my, "t.ok", &def("t.ok", "정상"))?;
    for bad in ["../t.ok", "a/b", "..", "", "t.ok ", "NUL", &"a".repeat(65)] {
        assert!(my.save(Some(bad), &def("t.ok", "x"), Some("x")).is_err(), "{bad:?}");
    }
    assert_eq!(files_under(&t.store), ["t.ok.mdsel"]);
    Ok(())
}

// ---- 엔진 없음 ----

#[test]
fn no_engine_refuses_to_save_without_checking() -> TestResult {
    let t = Tmp::new("no-engine")?;
    let my = MySel::new(&t.store, None);
    assert!(my.save(None, &def("t.x", "x"), None).is_err());
    assert!(my.save(Some("t.x"), &def("t.x", "x"), Some("x")).is_err());
    assert!(!t.store.exists());
    Ok(())
}

// ---- 첨부·쓰기 실패 ----

#[test]
fn save_leaves_attached_pdfs_alone() -> TestResult {
    let t = Tmp::new("pdf")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let hash = make(&my, "t.pdf", &def("t.pdf", "첨부"))?;
    let folder = t.store.join("t.pdf/pdf");
    fs::create_dir_all(&folder)?;
    let data = "%PDF-1.4\n시험용\n%%EOF\n".as_bytes();
    fs::write(folder.join("g.pdf"), data)?;
    let before = files_under(&t.store);
    assert_eq!(status(&my.save(Some("t.pdf"), &def("t.pdf", "첨부 고침"), Some(&hash))?), "saved");
    assert_eq!(fs::read(folder.join("g.pdf"))?, data);
    let after = files_under(&t.store);
    assert_eq!(after.iter().filter(|f| !before.contains(f)).collect::<Vec<_>>(), ["replaced/t.pdf_1.mdsel"], "더해진 것은 백업뿐");
    assert!(before.iter().all(|f| after.contains(f)));
    Ok(())
}

#[test]
fn write_failure_keeps_the_old_file() -> TestResult {
    let t = Tmp::new("write-fail")?;
    let my = MySel::new(&t.store, Some(&Fake));
    let text = def("t.wf", "옛것");
    let hash = make(&my, "t.wf", &text)?;
    // 임시 파일 자리를 폴더로 막아 쓰기를 실패시킨다.
    fs::create_dir(t.store.join("t.wf.mdsel.tmp"))?;
    assert!(my.save(Some("t.wf"), &def("t.wf", "새것"), Some(&hash)).is_err());
    assert_eq!(fs::read(t.file("t.wf"))?, text.as_bytes(), "옛 파일 그대로");
    let opened: Value = serde_json::from_str(&my.open("t.wf")?)?;
    assert_eq!(opened["hash"], json!(sha(&text)));
    Ok(())
}
