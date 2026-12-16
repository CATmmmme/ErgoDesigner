//! W7-12 P2-L5a 내 선정기(pad-app `mysel.rs`) 시험: `.mdsel`·`.mdpack` 가져오기·목록·내보내기, 엔진 `check`·`run` 요청 모양, 원본 PDF 첨부, 조작된 zip·이상한 id 거절, 엔진 없음.
//! 엔진은 `check`·`run` 요청을 기록하는 가짜(정의를 그대로 정규화한 것으로 돌려줌)이고, 실제 엔진 시험 1건은 `PAD_ENGINE_DIR` 의 manifest 에 `mysel` 이 있을 때만 돈다. 창 없음.
//! 정의·값·PDF 는 모두 지어낸 '시험용'이다(카탈로그·표준 수치 아님). 시험 폴더는 끝나면 지운다.
mod common;

use pad_app::{
    Docs,
    mysel::{Limits, MySel, id_ok},
};
use pad_core::{SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    error::Error as StdError,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
#[cfg(feature = "py-oracle")]
use std::sync::Arc;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn StdError>>;

/// 계산 팩이 없을 때의 안내.
const NO_PACK: &str = "내 선정기 계산 팩(MYSEL)이 없거나 손상됐습니다. '팩 가져오기' 단추로 MYSEL 팩(.odpack)을 설치하세요.";

/// 시험 폴더: `<root>/in` 에 입력 파일, `<root>/out` 에 내보내기, `<root>/store` 가 내 선정기 폴더(처음엔 없다). 끝나면 지운다.
struct Tmp {
    root: PathBuf,
    store: PathBuf,
}

impl Tmp {
    fn new(name: &str) -> Result<Tmp, Box<dyn StdError>> {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-l5-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("in"))?;
        fs::create_dir_all(root.join("out"))?;
        Ok(Tmp { store: root.join("store"), root })
    }
    fn input(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, Box<dyn StdError>> {
        let path = self.root.join("in").join(name);
        fs::write(&path, bytes)?;
        Ok(path)
    }
    fn out(&self, name: &str) -> PathBuf {
        self.root.join("out").join(name)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// 가짜 엔진: `check` 는 정의를 그대로 정규화한 것으로(`"bad": true` 면 문제 하나), `run` 은 받은 입력을 알려 준다.
struct Fake {
    has_tool: bool,
    /// `mysel` 이 없는 엔진이 내는 `unknown_tool` 응답을 흉내 낸다(도구 목록에는 있는 채로).
    unknown: bool,
    seen: Mutex<Vec<Value>>,
}

impl Fake {
    fn new() -> Fake {
        Fake { has_tool: true, unknown: false, seen: Mutex::new(Vec::new()) }
    }
    fn seen(&self) -> Vec<Value> {
        self.seen.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (self.has_tool && tool_id == "mysel").then(ToolInfo::default)
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        assert_eq!(tool_id, "mysel");
        let request: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
        self.seen.lock().map_err(|e| e.to_string())?.push(request.clone());
        if self.unknown {
            return Ok(json!({ "ok": false, "error": { "code": "unknown_tool", "message": "x" } }).to_string());
        }
        let parsed = serde_json::from_str::<Value>(request["definition"].as_str().unwrap_or_default());
        let reply = match (request["op"].as_str(), parsed) {
            (Some("check"), Ok(def)) => {
                let problems = if def["bad"] == true { json!(["시험용 문제"]) } else { json!([]) };
                json!({ "ok": true, "op": "check", "problems": problems, "definition": def, "initial": { "x": "2" } })
            }
            (Some("check"), Err(_)) => json!({ "ok": true, "op": "check", "problems": ["JSON 이 아닙니다"], "definition": null, "initial": null }),
            (Some("run"), Ok(def)) => json!({ "ok": true, "op": "run", "definition_id": def["id"], "rows": [], "counts": { "적합": 1, "보류": 0, "제외": 0 } }),
            _ => json!({ "ok": false, "error": { "code": "invalid_op", "message": "시험용" } }),
        };
        Ok(reply.to_string())
    }
}

/// 시험용 정의 글(키 순서·숫자 표기가 눈에 띄게: 1.50·f64 로 못 담는 큰 정수).
fn def(id: &str, name: &str) -> String {
    format!("{{\"format\":\"test/1\",\"id\":{},\"name\":{},\"zeta\":1.50,\"alpha\":{{\"b\":2,\"a\":[3,12345678901234567890123]}},\"note\":\"시험용\"}}", json!(id), json!(name))
}

/// 첨부 지문을 단 정의 글.
fn def_with_pdf(id: &str, pdf: &str, sha: &str) -> String {
    format!("{{\"format\":\"test/1\",\"id\":{},\"name\":\"시험용 이름\",\"sources\":[{{\"id\":\"P1\",\"pdf\":{},\"sha256\":{}}}]}}", json!(id), json!(pdf), json!(sha))
}

fn pdf(tag: &str) -> Vec<u8> {
    format!("%PDF-1.4\n시험용 {tag}\n%%EOF\n").into_bytes()
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// zip 한 개(항목은 이름이 뭐든 그대로 넣는다).
fn zip_of(entries: &[(&str, &[u8])]) -> Result<Vec<u8>, Box<dyn StdError>> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in entries {
        w.start_file(*name, options)?;
        w.write_all(bytes)?;
    }
    Ok(w.finish()?.into_inner())
}

fn status(reply: &Value) -> &str {
    reply["status"].as_str().unwrap_or_default()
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

/// 정의 `id` 를 `<store>/<id>.mdsel` 로 들여 둔다.
fn put(t: &Tmp, engine: &Fake, text: &str, id: &str) -> TestResult {
    let src = t.input(&format!("{id}.mdsel"), text.as_bytes())?;
    let reply = MySel::new(&t.store, Some(engine)).import(&src, false)?;
    assert_eq!(status(&reply), "imported", "{reply}");
    Ok(())
}

// ---- golden ----

#[test]
fn golden_mdsel_import_list_export_bytes_are_the_stored_text() -> TestResult {
    let t = Tmp::new("golden-mdsel")?;
    let engine = Fake::new();
    let text = def("t.one", "시험용 하나");
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(text.as_bytes());
    let src = t.input("one.mdsel", &with_bom)?;
    let my = MySel::new(&t.store, Some(&engine));
    let reply = my.import(&src, false)?;
    assert_eq!((status(&reply), reply["id"].as_str(), reply["name"].as_str(), reply["pdf_count"].as_u64()), ("imported", Some("t.one"), Some("시험용 하나"), Some(0)), "{reply}");
    assert_eq!(fs::read(t.store.join("t.one.mdsel"))?, text.as_bytes(), "BOM 은 떼고 원문 그대로");
    let list = my.list()?;
    assert_eq!(list["items"], json!([{ "id": "t.one", "name": "시험용 하나", "pdfs": [] }]));
    assert_eq!(list["errors"], json!([]));
    let dest = t.out("copy.mdsel");
    assert_eq!(my.export("t.one", &dest, false)?, json!({ "format": "mdsel", "pdf_count": 0 }));
    assert_eq!(fs::read(&dest)?, text.as_bytes());
    assert_eq!(status(&my.import(&dest, false)?), "same", "내보낸 것을 다시 들이면 같다");
    Ok(())
}

#[test]
fn golden_mdpack_import_unpacks_the_pdf_and_export_roundtrips_to_same() -> TestResult {
    let t = Tmp::new("golden-mdpack")?;
    let engine = Fake::new();
    let data = pdf("가");
    let text = def_with_pdf("t.pack", "g.pdf", &sha(&data));
    // 디렉터리 항목은 건너뛴다(셀렉터처럼).
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    w.add_directory("pdf/", options)?;
    w.start_file("definition.mdsel", options)?;
    w.write_all(text.as_bytes())?;
    w.start_file("pdf/g.pdf", options)?;
    w.write_all(&data)?;
    let src = t.input("p.mdpack", &w.finish()?.into_inner())?;
    let my = MySel::new(&t.store, Some(&engine));
    let reply = my.import(&src, false)?;
    assert_eq!((status(&reply), reply["pdf_count"].as_u64(), reply["warnings"].clone()), ("imported", Some(1), json!([])), "{reply}");
    assert_eq!(fs::read(t.store.join("t.pack").join("pdf").join("g.pdf"))?, data);
    assert_eq!(my.list()?["items"], json!([{ "id": "t.pack", "name": "시험용 이름", "pdfs": [{ "id": "P1", "pdf": "g.pdf", "present": true }] }]));
    let dest = t.out("p.mdpack");
    assert_eq!(my.export("t.pack", &dest, true)?, json!({ "format": "mdpack", "pdf_count": 1 }));
    let mut archive = ZipArchive::new(fs::File::open(&dest)?)?;
    let mut names: Vec<String> = (0..archive.len()).map(|i| archive.by_index(i).and_then(|f| f.name().map(|n| n.into_owned()))).collect::<Result<_, _>>()?;
    names.sort();
    assert_eq!(names, ["definition.mdsel", "pdf/g.pdf"]);
    let again = my.import(&dest, false)?;
    assert_eq!((status(&again), again["pdf_count"].as_u64()), ("same", Some(1)), "{again}");
    // 첨부가 없으면 include_pdf 라도 .mdsel 로만 내보낼 수 있다.
    put(&t, &engine, &def("t.plain", "시험용"), "t.plain")?;
    assert!(my.export("t.plain", &t.out("plain.mdpack"), true).is_err());
    assert_eq!(my.export("t.plain", &t.out("plain.mdsel"), true)?["format"], "mdsel");
    Ok(())
}

#[test]
fn golden_run_and_open_send_the_stored_text_and_return_the_engine_reply_as_is() -> TestResult {
    let t = Tmp::new("golden-run")?;
    let engine = Fake::new();
    let text = def("t.run", "시험용 계산");
    put(&t, &engine, &text, "t.run")?;
    let my = MySel::new(&t.store, Some(&engine));
    let values = "{\"x\":\"3\"}";
    let reply = my.run("t.run", Some(values))?;
    let sent = engine.seen().last().cloned().unwrap_or_default();
    assert_eq!(sent, json!({ "op": "run", "definition": text, "values": values }));
    assert_eq!(serde_json::from_str::<Value>(&reply)?["definition_id"], "t.run");
    my.run("t.run", None)?;
    assert_eq!(engine.seen().last().map(|s| s["values"].clone()), Some(Value::Null), "값 없음은 null — 엔진이 초기값으로 계산");
    let opened: Value = serde_json::from_str(&my.open("t.run")?)?;
    assert_eq!((opened["ok"].clone(), opened["initial"]["x"].clone(), opened["definition"]["id"].clone()), (json!(true), json!("2"), json!("t.run")));
    assert_eq!(engine.seen().last().map(|s| s["op"].clone()), Some(json!("check")));
    assert!(my.run("t.nope", None).is_err());
    assert!(my.run("../t.run", None).is_err(), "id 는 파일 이름이라 경로 모양이면 거절");
    Ok(())
}

// ---- regression ----

#[test]
fn regression_conflict_changes_nothing_and_replace_keeps_the_old_file() -> TestResult {
    let t = Tmp::new("regress-conflict")?;
    let engine = Fake::new();
    let (a, b, c) = (def("t.c", "시험용 A"), def("t.c", "시험용 B"), def("t.c", "시험용 C"));
    put(&t, &engine, &a, "t.c")?;
    let my = MySel::new(&t.store, Some(&engine));
    let conflict = my.import(&t.input("b.mdsel", b.as_bytes())?, false)?;
    assert_eq!((status(&conflict), conflict["id"].as_str()), ("conflict", Some("t.c")), "{conflict}");
    assert_eq!(fs::read(t.store.join("t.c.mdsel"))?, a.as_bytes());
    assert!(!t.store.join("replaced").exists());
    // base_hash 만 다른 같은 정의는 same.
    let with_hash = a.replacen("\"note\"", "\"base_hash\":\"abc\",\"note\"", 1);
    assert_eq!(status(&my.import(&t.input("h.mdsel", with_hash.as_bytes())?, false)?), "same");
    let replaced = my.import(&t.input("b2.mdsel", b.as_bytes())?, true)?;
    assert_eq!(status(&replaced), "imported", "{replaced}");
    assert_eq!(fs::read(t.store.join("t.c.mdsel"))?, b.as_bytes());
    assert_eq!(fs::read(t.store.join("replaced").join("t.c_1.mdsel"))?, a.as_bytes());
    my.import(&t.input("c.mdsel", c.as_bytes())?, true)?;
    assert_eq!(fs::read(t.store.join("replaced").join("t.c_2.mdsel"))?, b.as_bytes(), "번호는 이어서");
    Ok(())
}

#[test]
fn regression_attach_pdf_keeps_other_keys_and_their_order() -> TestResult {
    let t = Tmp::new("regress-attach")?;
    let engine = Fake::new();
    let text = def("t.att", "시험용");
    put(&t, &engine, &text, "t.att")?;
    let my = MySel::new(&t.store, Some(&engine));
    let data = pdf("나");
    let src = t.input("g.pdf", &data)?;
    let reply = my.attach_pdf("t.att", &src)?;
    let entry = json!({ "id": "P1", "pdf": "g.pdf", "desc": "첨부한 원본 PDF", "sha256": sha(&data) });
    assert_eq!(reply, json!({ "id": "t.att", "source": entry, "moved_old": false }));
    let stored = fs::read_to_string(t.store.join("t.att.mdsel"))?;
    let after: Value = serde_json::from_str(&stored)?;
    let keys: Vec<&String> = after.as_object().ok_or("객체 아님")?.keys().collect();
    assert_eq!(keys, ["format", "id", "name", "sources", "zeta", "alpha", "note"], "sources 는 schema.to_dict 자리(name 다음), 나머지 순서 그대로");
    assert_eq!(after["sources"], json!([entry]));
    let alpha_keys: Vec<&String> = after["alpha"].as_object().ok_or("객체 아님")?.keys().collect();
    assert_eq!(alpha_keys, ["b", "a"], "안쪽 키 순서도 그대로");
    assert!(stored.contains("\"zeta\": 1.50") && stored.contains("12345678901234567890123"), "숫자 표기 그대로(1.50·큰 정수): {stored}");
    assert!(stored.starts_with("{\n \"format\""), "들여쓰기 한 칸: {stored}");
    assert!(stored.ends_with("}\n"));
    assert_eq!(fs::read(t.store.join("t.att").join("pdf").join("g.pdf"))?, data);
    assert_eq!(fs::read(t.store.join("replaced").join("t.att_1.mdsel"))?, text.as_bytes(), "고쳐 쓰기 전 글은 replaced 에");
    let sent = engine.seen().last().cloned().unwrap_or_default();
    assert_eq!((sent["op"].clone(), sent["definition"].as_str()), (json!("check"), Some(stored.as_str())), "쓴 글을 엔진 check 로 봤다");
    // 같은 파일을 다시 붙여도 글이 그대로면 아무것도 새로 만들지 않는다.
    let before = files_under(&t.store);
    my.attach_pdf("t.att", &src)?;
    assert_eq!(files_under(&t.store), before);
    assert_eq!(fs::read_to_string(t.store.join("t.att.mdsel"))?, stored);
    Ok(())
}

#[test]
fn regression_attach_of_a_different_pdf_with_the_same_name_moves_the_old_one() -> TestResult {
    let t = Tmp::new("regress-attach-other")?;
    let engine = Fake::new();
    put(&t, &engine, &def("t.two", "시험용"), "t.two")?;
    let my = MySel::new(&t.store, Some(&engine));
    let (first, second) = (pdf("하나"), pdf("둘"));
    my.attach_pdf("t.two", &t.input("g.pdf", &first)?)?;
    let reply = my.attach_pdf("t.two", &t.input("g.pdf", &second)?)?;
    assert_eq!(reply["moved_old"], true, "{reply}");
    assert_eq!(fs::read(t.store.join("t.two").join("pdf").join("g.pdf"))?, second);
    assert_eq!(fs::read(t.store.join("t.two").join("pdf_replaced").join("1_g.pdf"))?, first);
    let stored: Value = serde_json::from_str(&fs::read_to_string(t.store.join("t.two.mdsel"))?)?;
    assert_eq!(stored["sources"], json!([{ "id": "P1", "pdf": "g.pdf", "desc": "첨부한 원본 PDF", "sha256": sha(&second) }]), "같은 이름은 항목을 갱신");
    // 이름이 다른 PDF 는 다음 번호 항목.
    my.attach_pdf("t.two", &t.input("h.pdf", &first)?)?;
    let stored: Value = serde_json::from_str(&fs::read_to_string(t.store.join("t.two.mdsel"))?)?;
    assert_eq!(stored["sources"][1]["id"], "P2");
    Ok(())
}

#[test]
fn regression_export_never_overwrites_an_existing_file() -> TestResult {
    let t = Tmp::new("regress-export")?;
    let engine = Fake::new();
    put(&t, &engine, &def("t.ex", "시험용"), "t.ex")?;
    let my = MySel::new(&t.store, Some(&engine));
    let dest = t.out("e.mdsel");
    fs::write(&dest, "남의 파일")?;
    assert!(my.export("t.ex", &dest, false).is_err());
    assert_eq!(fs::read_to_string(&dest)?, "남의 파일");
    assert!(my.export("t.ex", &t.out("e.txt"), false).is_err(), "확장자가 모양과 맞아야");
    assert!(!t.out("e.txt").exists());
    Ok(())
}

#[test]
fn regression_list_reports_unreadable_files_separately() -> TestResult {
    let t = Tmp::new("regress-list")?;
    let engine = Fake::new();
    put(&t, &engine, &def("t.b", "시험용 B"), "t.b")?;
    put(&t, &engine, &def("t.a", "시험용 A"), "t.a")?;
    fs::write(t.store.join("bad.mdsel"), "JSON 아님")?;
    fs::write(t.store.join("other.mdsel"), def("t.zzz", "이름이 안 맞음"))?;
    let list = MySel::new(&t.store, None).list()?;
    let ids: Vec<&str> = list["items"].as_array().ok_or("목록 아님")?.iter().filter_map(|i| i["id"].as_str()).collect();
    assert_eq!(ids, ["t.a", "t.b"], "파일 이름 순");
    let bad: Vec<&str> = list["errors"].as_array().ok_or("목록 아님")?.iter().filter_map(|e| e["file"].as_str()).collect();
    assert_eq!(bad, ["bad.mdsel", "other.mdsel"]);
    assert_eq!(MySel::new(&t.root.join("nowhere"), None).list()?, json!({ "items": [], "errors": [] }), "폴더가 없으면 빈 목록");
    Ok(())
}

// ---- edge ----

/// 가져오기가 `invalid` 로 거절하고 저장 폴더에 아무것도 만들지 않았는지.
fn assert_rejected(t: &Tmp, engine: &Fake, src: &Path, limits: Option<Limits>, why: &str) -> TestResult {
    let mut my = MySel::new(&t.store, Some(engine));
    if let Some(l) = limits {
        my.limits = l;
    }
    let reply = my.import(src, false)?;
    assert_eq!(status(&reply), "invalid", "{why}: {reply}");
    assert!(reply["problems"].as_array().is_some_and(|p| !p.is_empty()), "{why}: 이유가 있어야 한다");
    assert!(!t.store.exists(), "{why}: 폴더에 아무것도 안 생겨야 한다: {:?}", files_under(&t.store));
    Ok(())
}

#[test]
fn edge_bad_pack_entries_are_rejected_without_leaving_anything() -> TestResult {
    let engine = Fake::new();
    let good = def("t.zip", "시험용");
    let g = good.as_bytes();
    let p = pdf("다");
    type Entries<'a> = Vec<(&'a str, &'a [u8])>;
    let cases: Vec<(&str, Entries)> = vec![
        ("상위 경로 항목", vec![("definition.mdsel", g), ("../x.mdsel", b"x")]),
        ("하위 폴더 pdf", vec![("definition.mdsel", g), ("pdf/a/b.pdf", &p)]),
        ("맨 앞 점", vec![("definition.mdsel", g), ("pdf/..pdf", &p)]),
        ("드라이브 글자", vec![("definition.mdsel", g), ("C:x.pdf", &p)]),
        ("이름 속 콜론", vec![("definition.mdsel", g), ("pdf/c:x.pdf", &p)]),
        ("역슬래시", vec![("definition.mdsel", g), ("pdf/a\\b.pdf", &p)]),
        ("대소문자만 다른 중복", vec![("definition.mdsel", g), ("pdf/A.pdf", &p), ("pdf/a.pdf", &p)]),
        ("허용 밖 항목", vec![("definition.mdsel", g), ("readme.txt", b"x")]),
        ("pdf 아닌 확장자", vec![("definition.mdsel", g), ("pdf/a.txt", b"x")]),
        ("정의 없음", vec![("pdf/a.pdf", &p)]),
    ];
    for (why, entries) in cases {
        let t = Tmp::new("edge-pack")?;
        let src = t.input("bad.mdpack", &zip_of(&entries)?)?;
        assert_rejected(&t, &engine, &src, None, why)?;
    }
    // 심볼릭 링크 항목
    let t = Tmp::new("edge-pack-link")?;
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file("definition.mdsel", SimpleFileOptions::default())?;
    w.write_all(g)?;
    w.add_symlink("pdf/l.pdf", "target", SimpleFileOptions::default())?;
    let src = t.input("link.mdpack", &w.finish()?.into_inner())?;
    assert_rejected(&t, &engine, &src, None, "심볼릭 링크 항목")?;
    // zip 이 아닌 파일
    let t = Tmp::new("edge-pack-notzip")?;
    let src = t.input("junk.mdpack", "zip 아님".as_bytes())?;
    assert_rejected(&t, &engine, &src, None, "zip 아님")
}

#[test]
fn edge_pack_size_limits() -> TestResult {
    let engine = Fake::new();
    let g = def("t.big", "시험용");
    let p = pdf("라");
    // 정의 2 MiB + 1
    let t = Tmp::new("edge-size-def")?;
    let big = vec![b' '; (2 << 20) + 1];
    let src = t.input("big.mdpack", &zip_of(&[("definition.mdsel", &big)])?)?;
    assert_rejected(&t, &engine, &src, None, "정의 2 MiB+1(묶음)")?;
    let src = t.input("big.mdsel", &big)?;
    assert_rejected(&t, &engine, &src, None, "정의 2 MiB+1(.mdsel)")?;
    // 합계 상한(시험에서 낮춘다)
    let t = Tmp::new("edge-size-total")?;
    let src = t.input("p.mdpack", &zip_of(&[("definition.mdsel", g.as_bytes()), ("pdf/a.pdf", &p), ("pdf/b.pdf", &p)])?)?;
    let total = u64::try_from(g.len() + 2 * p.len())?;
    assert_rejected(&t, &engine, &src, Some(Limits { pack: total - 1, ..Limits::default() }), "풀린 크기 합계 초과")?;
    let ok = MySel { limits: Limits { pack: total, ..Limits::default() }, ..MySel::new(&t.store, Some(&engine)) };
    assert_eq!(status(&ok.import(&src, false)?), "imported", "상한 딱 맞으면 통과");
    // 알린 크기보다 더 풀리는 항목: 가운데 디렉터리의 '풀린 크기'를 실제보다 작게 고친다.
    let t = Tmp::new("edge-size-declared")?;
    let long = vec![b'a'; 20_000];
    let mut raw = zip_of(&[("definition.mdsel", g.as_bytes()), ("pdf/a.pdf", &[b"%PDF-".as_slice(), &long].concat())])?;
    let at = raw.windows(4).enumerate().filter(|(_, w)| *w == [0x50, 0x4B, 0x01, 0x02]).map(|(i, _)| i).nth(1).ok_or("가운데 디렉터리 없음")?;
    raw[at + 24..at + 28].copy_from_slice(&100u32.to_le_bytes());
    let src = t.input("lie.mdpack", &raw)?;
    assert_rejected(&t, &engine, &src, None, "알린 크기보다 큰 항목")
}

#[test]
fn edge_ids_outside_the_pattern_are_rejected() -> TestResult {
    let engine = Fake::new();
    for id in ["../a", "", &"a".repeat(65), "a b", ".hidden", "a/b", "a\\b", "한글"] {
        let t = Tmp::new("edge-id")?;
        let src = t.input("x.mdsel", def(id, "시험용").as_bytes())?;
        assert_rejected(&t, &engine, &src, None, &format!("id {id:?}"))?;
    }
    assert!(id_ok(&"a".repeat(64)) && id_ok("A_b.c-1") && !id_ok("_a"));
    // 엔진이 문제를 보고한 정의·JSON 이 아닌 글·UTF-8 이 아닌 글
    let t = Tmp::new("edge-id-problems")?;
    let src = t.input("bad.mdsel", json!({ "id": "t.bad", "name": "n", "bad": true }).to_string().as_bytes())?;
    assert_rejected(&t, &engine, &src, None, "엔진이 문제를 찾음")?;
    let src = t.input("junk.mdsel", "JSON 아님".as_bytes())?;
    assert_rejected(&t, &engine, &src, None, "JSON 아님")?;
    let src = t.input("latin.mdsel", &[0xFF, 0xFE, b'{'])?;
    assert_rejected(&t, &engine, &src, None, "UTF-8 아님")
}

#[test]
fn edge_attach_refuses_non_pdf_and_changes_nothing() -> TestResult {
    let t = Tmp::new("edge-attach")?;
    let engine = Fake::new();
    let text = def("t.bad", "시험용");
    put(&t, &engine, &text, "t.bad")?;
    let my = MySel::new(&t.store, Some(&engine));
    let before = files_under(&t.store);
    for (name, bytes) in [("fake.pdf", "PDF 아님".as_bytes()), ("note.txt", b"%PDF-1.4"), (".hid.pdf", b"%PDF-1.4")] {
        assert!(my.attach_pdf("t.bad", &t.input(name, bytes)?).is_err(), "{name}");
    }
    assert!(my.attach_pdf("t.none", &t.input("a.pdf", &pdf("마"))?).is_err(), "없는 정의");
    let mut small = MySel::new(&t.store, Some(&engine));
    small.limits.pack = 10;
    assert!(small.attach_pdf("t.bad", &t.input("big.pdf", &pdf("바"))?).is_err(), "크기 상한");
    assert_eq!(files_under(&t.store), before);
    assert_eq!(fs::read(t.store.join("t.bad.mdsel"))?, text.as_bytes());
    // 첨부 뒤 정의를 엔진이 거절하면(여기선 정의가 이미 문제 상태) 아무것도 쓰지 않는다.
    fs::write(t.store.join("t.sick.mdsel"), json!({ "id": "t.sick", "name": "n", "bad": true }).to_string())?;
    assert!(my.attach_pdf("t.sick", &t.input("g.pdf", &pdf("사"))?).is_err());
    assert!(!t.store.join("t.sick").exists());
    Ok(())
}

#[test]
fn edge_pack_pdf_with_wrong_hash_or_name_clash_is_not_unpacked_but_warned() -> TestResult {
    let engine = Fake::new();
    let (data, other) = (pdf("아"), pdf("자"));
    // 지문이 정의와 다르다
    let t = Tmp::new("edge-hash")?;
    let src = t.input("h.mdpack", &zip_of(&[("definition.mdsel", def_with_pdf("t.h", "g.pdf", &sha(&other)).as_bytes()), ("pdf/g.pdf", &data)])?)?;
    let reply = MySel::new(&t.store, Some(&engine)).import(&src, false)?;
    assert_eq!((status(&reply), reply["pdf_count"].as_u64()), ("imported", Some(0)), "{reply}");
    assert!(reply["warnings"][0].as_str().is_some_and(|w| w.contains("지문")), "{reply}");
    assert!(!t.store.join("t.h").exists(), "안 풀었다");
    // %PDF- 가 없는 항목
    let t = Tmp::new("edge-notpdf")?;
    let src = t.input("n.mdpack", &zip_of(&[("definition.mdsel", def("t.n", "시험용").as_bytes()), ("pdf/g.pdf", "PDF 아님".as_bytes())])?)?;
    let reply = MySel::new(&t.store, Some(&engine)).import(&src, false)?;
    assert_eq!(reply["pdf_count"], 0, "{reply}");
    assert!(reply["warnings"][0].as_str().is_some_and(|w| w.contains("PDF 가 아니라")), "{reply}");
    // 같은 이름의 다른 파일이 이미 있다
    let t = Tmp::new("edge-clash")?;
    fs::create_dir_all(t.store.join("t.k").join("pdf"))?;
    fs::write(t.store.join("t.k").join("pdf").join("g.pdf"), &other)?;
    let src = t.input("k.mdpack", &zip_of(&[("definition.mdsel", def("t.k", "시험용").as_bytes()), ("pdf/g.pdf", &data)])?)?;
    let reply = MySel::new(&t.store, Some(&engine)).import(&src, false)?;
    assert_eq!(reply["pdf_count"], 0, "{reply}");
    assert!(reply["warnings"][0].as_str().is_some_and(|w| w.contains("다른 파일")), "{reply}");
    assert_eq!(fs::read(t.store.join("t.k").join("pdf").join("g.pdf"))?, other, "있던 파일은 그대로");
    Ok(())
}

#[test]
fn edge_without_engine_or_without_the_mysel_tool_nothing_is_touched() -> TestResult {
    let t = Tmp::new("edge-engine")?;
    let src = t.input("a.mdsel", def("t.e", "시험용").as_bytes())?;
    let none = MySel::new(&t.store, None);
    for err in [none.import(&src, false).err(), none.open("t.e").err(), none.run("t.e", None).err()] {
        assert_eq!(err.as_deref(), Some(NO_PACK));
    }
    assert!(none.attach_pdf("t.e", &t.input("g.pdf", &pdf("차"))?).is_err());
    let old = Fake { has_tool: false, ..Fake::new() };
    let my = MySel::new(&t.store, Some(&old));
    assert_eq!(my.import(&src, false).err().as_deref(), Some(NO_PACK));
    assert_eq!(my.run("t.e", None).err().as_deref(), Some(NO_PACK));
    let unknown = Fake { unknown: true, ..Fake::new() };
    assert_eq!(MySel::new(&t.store, Some(&unknown)).import(&src, false).err().as_deref(), Some(NO_PACK), "도구 목록엔 있는데 unknown_tool 로 답해도 같은 안내");
    assert!(old.seen().is_empty(), "mysel 이 없는 엔진은 부르지 않는다");
    assert!(!t.store.exists());
    assert_eq!(none.list()?["items"], json!([]), "목록은 엔진 없이도 된다");
    Ok(())
}

// ---- 앱 쪽 경로 인정 ----

#[test]
fn edge_only_dialog_picked_paths_are_accepted_once() -> TestResult {
    let t = Tmp::new("edge-pick")?;
    let src = t.input("a.mdsel", b"x")?;
    let shown = src.to_string_lossy().into_owned();
    let mut docs = Docs::default();
    assert!(docs.mysel_pick(shown.as_str(), &["mdsel", "mdpack"], false).is_err(), "고르지 않은 경로");
    assert_eq!(docs.approve_picked_any(Some(src.clone()), &["mdsel", "mdpack"], false)?.as_deref(), Some(shown.as_str()));
    assert!(docs.mysel_pick(shown.as_str(), &["pdf"], false).is_err(), "확장자가 다르면");
    let real = docs.mysel_pick(shown.as_str(), &["mdsel", "mdpack"], false)?;
    assert!(docs.mysel_pick(shown.as_str(), &["mdsel", "mdpack"], false).is_err(), "한 번만");
    docs.mysel_keep(&real);
    docs.mysel_pick(shown.as_str(), &["mdsel", "mdpack"], false)?;
    assert!(docs.mysel_pick("a.mdsel", &["mdsel"], false).is_err(), "상대 경로");
    // 저장 인정은 열기 인정과 따로다.
    let dest = t.out("e.mdsel");
    let dest_text = dest.to_string_lossy().into_owned();
    docs.approve_picked_any(Some(dest), &["mdsel", "mdpack"], false)?;
    assert!(docs.mysel_pick(dest_text.as_str(), &["mdsel"], true).is_err());
    assert!(docs.selector_engine().is_none());
    Ok(())
}

// ---- 실제 엔진 ----

/// 실제 엔진(`PAD_ENGINE_DIR`)의 manifest 에 `mysel` 이 있을 때만: 지어낸 정의를 들이고 열고 계산하고 PDF 를 붙인다. 없으면 건너뜀(옛 엔진은 `mysel` 이 없다).
#[cfg(feature = "py-oracle")]
#[test]
fn golden_real_engine_imports_opens_runs_and_attaches() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 실제 엔진 내 선정기 시험");
        return Ok(());
    };
    let manifest: Value = serde_json::from_str(&fs::read_to_string(engine_dir.join("manifest.json"))?)?;
    if !manifest["tools"].as_array().is_some_and(|t| t.iter().any(|n| n == "mysel")) {
        eprintln!("건너뜀: 이 엔진 manifest 에 mysel 이 없다 — 실제 엔진 내 선정기 시험");
        return Ok(());
    }
    let t = Tmp::new("real")?;
    let text = json!({
        "format": "mdesign.selector/1", "id": "test.l5real", "name": "시험용 내 선정기",
        "inputs": [{ "key": "x", "label": "시험용 입력", "initial": 2 }],
        "tables": { "parts": { "kind": "rows", "key": "model", "columns": [{ "key": "model" }, { "key": "n" }], "rows": [["시험용 A", 1], ["시험용 B", 3]] } },
        "calc": [{ "key": "y", "label": "시험용 계산", "scope": "row", "expr": "x + row.n" }],
        "checks": [{ "key": "test", "label": "시험용 판정", "pass": "y >= 4" }],
        "select": { "mode": "each_row", "table": "parts" }
    })
    .to_string();
    let selector = Arc::new(pad_sel::Selector::default());
    fs::create_dir_all(t.root.join("log"))?;
    common::configure(&selector, &engine_dir, &t.root.join("log"));
    let engine = common::bound(&selector, &engine_dir);
    let result = (|| -> TestResult {
        let my = MySel::new(&t.store, Some(&engine));
        let reply = my.import(&t.input("r.mdsel", text.as_bytes())?, false)?;
        assert_eq!((status(&reply), reply["problems"].clone()), ("imported", json!([])), "{reply}");
        let opened: Value = serde_json::from_str(&my.open("test.l5real")?)?;
        assert_eq!((opened["ok"].clone(), opened["problems"].clone(), opened["definition"]["id"].clone()), (json!(true), json!([]), json!("test.l5real")), "{opened}");
        let run: Value = serde_json::from_str(&my.run("test.l5real", None)?)?;
        assert_eq!(run["ok"], true, "{run}");
        assert_eq!(run["rows"].as_array().map(Vec::len), Some(2), "{run}");
        let run: Value = serde_json::from_str(&my.run("test.l5real", Some("{\"x\": 5}"))?)?;
        assert_eq!(run["ok"], true, "{run}");
        let attached = my.attach_pdf("test.l5real", &t.input("g.pdf", &pdf("카"))?)?;
        assert_eq!(attached["source"]["id"], "P1", "{attached}");
        let again = my.open("test.l5real")?;
        assert_eq!(serde_json::from_str::<Value>(&again)?["problems"], json!([]), "첨부한 정의도 엔진 검사 통과");
        let dest = t.out("r.mdpack");
        assert_eq!(my.export("test.l5real", &dest, true)?["pdf_count"], 1);
        assert_eq!(status(&my.import(&dest, false)?), "same");
        Ok(())
    })();
    selector.shutdown();
    result
}

// ---- w7-l5a 결함 찾기 1차(rv1) 재현·회귀 ----

/// F1: PDF 를 놓은 뒤 정의 저장이 실패하면 옛 PDF·옛 정의가 그대로여야 한다(정의의 임시 경로를 디렉터리로 막아 마지막 쓰기만 실패시킨다).
#[test]
fn regression_attach_definition_write_failure_keeps_old_pdf_and_definition() -> TestResult {
    let t = Tmp::new("rv1-attach-rollback")?;
    let engine = Fake::new();
    put(&t, &engine, &def("t.rollback", "시험용"), "t.rollback")?;
    let my = MySel::new(&t.store, Some(&engine));
    let (first, second) = (pdf("옛 PDF"), pdf("새 PDF"));
    let src = t.input("g.pdf", &first)?;
    my.attach_pdf("t.rollback", &src)?;
    let definition = t.store.join("t.rollback.mdsel");
    let before = fs::read(&definition)?;
    fs::create_dir(t.store.join("t.rollback.mdsel.tmp"))?;
    fs::write(&src, &second)?;
    assert!(my.attach_pdf("t.rollback", &src).is_err());
    assert_eq!(fs::read(&definition)?, before);
    let active = t.store.join("t.rollback").join("pdf").join("g.pdf");
    assert_eq!(fs::read(active)?, first, "실패한 첨부 뒤에도 활성 PDF 는 기존 정의의 지문과 맞아야 한다");
    // 새 PDF 는 지우지 않고 pdf_replaced 로 옮겨 둔다.
    let parked = t.store.join("t.rollback").join("pdf_replaced");
    assert_eq!(files_under(&parked), ["2_g.pdf"], "옛 PDF 는 제자리로, 새 PDF 는 치워 둔다");
    assert_eq!(fs::read(parked.join("2_g.pdf"))?, second);
    Ok(())
}

/// F2: 같은 id 에 첨부 두 건이 겹쳐도 둘 다 sources 에 남아야 한다. A 가 옛 정의를 읽은 뒤 멈춘 사이 B 가 시작한다(잠금이 있으면 B 는 A 가 끝날 때까지 기다린다).
#[test]
fn regression_two_successful_attachments_must_keep_both_sources() -> TestResult {
    use std::{sync::mpsc, time::Duration};
    struct Hold {
        fake: Fake,
        read: Mutex<mpsc::Sender<()>>,
        go: Mutex<mpsc::Receiver<()>>,
    }
    impl SelectorEngine for Hold {
        fn version(&self) -> String { self.fake.version() }
        fn tool(&self, id: &str) -> Option<ToolInfo> { self.fake.tool(id) }
        fn calc(&self, id: &str, input: &str) -> Result<String, String> {
            let result = self.fake.calc(id, input);
            self.read.lock().map_err(|e| e.to_string())?.send(()).map_err(|e| e.to_string())?;
            let _ = self.go.lock().map_err(|e| e.to_string())?.recv_timeout(Duration::from_millis(400));
            result
        }
    }
    let t = Tmp::new("rv1-overlap")?;
    let fake = Fake::new();
    put(&t, &fake, &def("t.overlap", "시험용"), "t.overlap")?;
    let (a, b) = (t.input("a.pdf", &pdf("가"))?, t.input("b.pdf", &pdf("나"))?);
    let ((read_tx, read_rx), (go_tx, go_rx)) = (mpsc::channel(), mpsc::channel());
    let slow = Hold { fake: Fake::new(), read: Mutex::new(read_tx), go: Mutex::new(go_rx) };
    let (ra, rb) = std::thread::scope(|s| {
        let one = s.spawn(|| MySel::new(&t.store, Some(&slow)).attach_pdf("t.overlap", &a));
        let _ = read_rx.recv_timeout(Duration::from_secs(10));
        let two = s.spawn(|| MySel::new(&t.store, Some(&fake)).attach_pdf("t.overlap", &b));
        let rb = two.join().unwrap_or_else(|_| Err("B 패닉".into()));
        let _ = go_tx.send(());
        (one.join().unwrap_or_else(|_| Err("A 패닉".into())), rb)
    });
    assert!(ra.is_ok() && rb.is_ok(), "{ra:?} / {rb:?}");
    let saved: Value = serde_json::from_str(&fs::read_to_string(t.store.join("t.overlap.mdsel"))?)?;
    let names: Vec<&str> = saved["sources"].as_array().ok_or("목록 아님")?.iter().filter_map(|s| s["pdf"].as_str()).collect();
    assert!(names.contains(&"a.pdf") && names.contains(&"b.pdf"), "{saved}");
    Ok(())
}

/// F3: 완전히 같은 이름의 zip 항목이 두 번 있는 묶음은 거절한다(로컬·중앙 헤더의 이름을 같은 길이로 바꿔 만든다).
#[test]
fn regression_pack_exact_duplicate_names_are_rejected() -> TestResult {
    let engine = Fake::new();
    let (text, data) = (def("t.dups", "시험용"), pdf("가"));
    let mut exact = zip_of(&[("definition.mdsel", text.as_bytes()), ("pdf/a.pdf", &data), ("pdf/b.pdf", &data)])?;
    let needle = b"pdf/b.pdf";
    let offsets: Vec<usize> = exact.windows(needle.len()).enumerate().filter(|(_, w)| *w == needle.as_slice()).map(|(i, _)| i).collect();
    assert_eq!(offsets.len(), 2, "로컬·중앙 헤더 각각 한 번");
    for at in offsets {
        exact[at + 4] = b'a';
    }
    let t = Tmp::new("rv1-dups-exact")?;
    let src = t.input("x.mdpack", &exact)?;
    assert_rejected(&t, &engine, &src, None, "같은 이름 두 번")
}

/// F4: Windows 에서 못 쓰는 PDF 이름·id 는 아무것도 쓰기 전에 거절한다(모든 OS 같은 규칙).
#[test]
fn edge_unusable_windows_names_are_rejected_before_any_write() -> TestResult {
    let engine = Fake::new();
    let (text, data) = (def("t.winname", "시험용"), pdf("가"));
    for bad in ["bad?.pdf", "a*b.pdf", "q\".pdf", "a<b.pdf", "a>b.pdf", "a|b.pdf", "CON.pdf", "nul.pdf", "Com1.pdf", "lpt9.pdf", "aux.x.pdf", "prn .pdf", "a\u{7}b.pdf"] {
        let t = Tmp::new("rv1-windows-name")?;
        let src = t.input("bad.mdpack", &zip_of(&[("definition.mdsel", text.as_bytes()), (&format!("pdf/{bad}"), &data)])?)?;
        assert_rejected(&t, &engine, &src, None, &format!("PDF 이름 {bad:?}"))?;
    }
    for id in ["a.", "CON", "nul", "Lpt1", "a.."] {
        let t = Tmp::new("rv1-windows-id")?;
        let src = t.input("x.mdsel", def(id, "시험용").as_bytes())?;
        assert_rejected(&t, &engine, &src, None, &format!("id {id:?}"))?;
        assert!(!id_ok(id), "{id:?}");
    }
    assert!(id_ok("com10") && id_ok("console") && id_ok("a.b") && id_ok("CON1x"));
    // 첨부할 파일 이름도 같다.
    let t = Tmp::new("rv1-windows-attach")?;
    put(&t, &engine, &text, "t.winname")?;
    let src = t.input("NUL.pdf", &data)?;
    assert!(MySel::new(&t.store, Some(&engine)).attach_pdf("t.winname", &src).is_err());
    assert!(!t.store.join("t.winname").exists());
    Ok(())
}

/// F5: 묶음 교체에서 뒤쪽 PDF 임시 파일을 못 써도 정의는 옛것 그대로이고 앞 PDF 도 놓이지 않는다.
#[test]
fn regression_pack_second_write_failure_keeps_the_old_definition() -> TestResult {
    let t = Tmp::new("rv1-pack-rollback")?;
    let engine = Fake::new();
    let old = def("t.tx", "옛 정의");
    put(&t, &engine, &old, "t.tx")?;
    let folder = t.store.join("t.tx").join("pdf");
    fs::create_dir_all(folder.join("b.pdf.tmp"))?;
    let data = pdf("가");
    let src = t.input("new.mdpack", &zip_of(&[("definition.mdsel", def("t.tx", "새 정의").as_bytes()), ("pdf/a.pdf", &data), ("pdf/b.pdf", &data)])?)?;
    assert!(MySel::new(&t.store, Some(&engine)).import(&src, true).is_err());
    assert_eq!(fs::read(t.store.join("t.tx.mdsel"))?, old.as_bytes(), "실패한 묶음 교체는 기존 활성 정의를 유지해야 한다");
    assert!(!folder.join("a.pdf").exists(), "첫 PDF 만 놓으면 안 된다");
    Ok(())
}

/// F6: 내보내기 합계 상한에도 정의 바이트가 들어가 가져오기와 같은 경계에서 거절한다.
#[test]
fn regression_export_counts_the_definition_in_the_pack_limit() -> TestResult {
    let t = Tmp::new("rv1-export-total")?;
    let engine = Fake::new();
    let data = pdf("가");
    put(&t, &engine, &def_with_pdf("t.total", "g.pdf", &sha(&data)), "t.total")?;
    let folder = t.store.join("t.total").join("pdf");
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("g.pdf"), &data)?;
    let mut my = MySel::new(&t.store, Some(&engine));
    my.limits.pack = u64::try_from(data.len())?;
    let dest = t.out("too-big.mdpack");
    assert!(my.export("t.total", &dest, true).is_err(), "PDF 만으로 상한에 찼으므로 정의를 넣는 묶음은 거절해야 한다");
    assert!(!dest.exists());
    Ok(())
}

/// F7: 검증한 바이트만 설치한다(엔진 왕복 중 원본이 바뀌어도).
#[test]
fn regression_attach_installs_only_the_bytes_it_validated() -> TestResult {
    struct Swap {
        fake: Fake,
        path: PathBuf,
        replacement: Vec<u8>,
    }
    impl SelectorEngine for Swap {
        fn version(&self) -> String { self.fake.version() }
        fn tool(&self, id: &str) -> Option<ToolInfo> { self.fake.tool(id) }
        fn calc(&self, id: &str, input: &str) -> Result<String, String> {
            fs::write(&self.path, &self.replacement).map_err(|e| e.to_string())?;
            self.fake.calc(id, input)
        }
    }
    let t = Tmp::new("rv1-source-swap")?;
    put(&t, &Fake::new(), &def("t.snapshot", "시험용"), "t.snapshot")?;
    let original = pdf("검증할 원본");
    let src = t.input("g.pdf", &original)?;
    let engine = Swap { fake: Fake::new(), path: src.clone(), replacement: vec![b'x'; original.len() + 100] };
    let mut my = MySel::new(&t.store, Some(&engine));
    my.limits.pack = u64::try_from(original.len())?;
    let result = my.attach_pdf("t.snapshot", &src);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fs::read(t.store.join("t.snapshot").join("pdf").join("g.pdf"))?, original);
    let saved: Value = serde_json::from_str(&fs::read_to_string(t.store.join("t.snapshot.mdsel"))?)?;
    assert_eq!(saved["sources"][0]["sha256"], sha(&original).as_str());
    Ok(())
}

/// F8: 같은 경로에 이미 있는 정의의 id 가 들이는 id 와 글자 그대로 같지 않으면 바꾸기도 거절한다(대소문자 구분 없는 폴더).
#[cfg(windows)]
#[test]
fn regression_case_only_other_id_cannot_be_replaced() -> TestResult {
    let t = Tmp::new("rv1-case-id")?;
    let engine = Fake::new();
    let old = def("t.case", "원래 정의");
    put(&t, &engine, &old, "t.case")?;
    let src = t.input("incoming.mdsel", def("t.CASE", "다른 id 의 정의").as_bytes())?;
    let reply = MySel::new(&t.store, Some(&engine)).import(&src, true)?;
    assert_eq!(status(&reply), "invalid", "{reply}");
    assert_eq!(fs::read(t.store.join("t.case.mdsel"))?, old.as_bytes(), "대소문자만 다른 id 의 교체도 기존 정의를 바꾸면 안 된다");
    assert!(!t.store.join("replaced").exists());
    Ok(())
}

/// 항목 수 상한: 디렉터리 항목만 1,001 개여도 거절한다.
#[test]
fn edge_pack_entry_count_limit() -> TestResult {
    let engine = Fake::new();
    let text = def("t.many", "시험용");
    let build = |entries: usize| -> Result<Vec<u8>, Box<dyn StdError>> {
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        w.start_file("definition.mdsel", options)?;
        w.write_all(text.as_bytes())?;
        for i in 1..entries {
            w.add_directory(format!("d{i}/"), options)?;
        }
        Ok(w.finish()?.into_inner())
    };
    let t = Tmp::new("rv1-many")?;
    assert_rejected(&t, &engine, &t.input("many.mdpack", &build(1001)?)?, None, "항목 1,001 개")?;
    let reply = MySel::new(&t.store, Some(&engine)).import(&t.input("ok.mdpack", &build(1000)?)?, false)?;
    assert_eq!(status(&reply), "imported", "1,000 개는 통과: {reply}");
    Ok(())
}
