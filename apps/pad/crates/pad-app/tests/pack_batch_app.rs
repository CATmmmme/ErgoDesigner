//! 팩 여러 개 한 번에 넣고 빼기의 앱 쪽 시험(창 없음): `PackHost::import_batch`·`remove_many`·`odpacks_in`.
//! 팩 모양·되돌림의 세부는 pad-sel 의 pack_batch 시험이 보고, 여기서는 앱 층 — 한 창에 모은 확인 문구, 열린 문서의 다시 계산, 결과 글에 경로가 없는 것, 폴더 읽기를 본다.
use pad_app::{BatchImport, PackHost, Shared, odpacks_in};
use pad_sel::pack::{BatchConsent, PackStore};
use serde_json::Value;
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
};

type TestResult = Result<(), Box<dyn StdError>>;

const FILE: &str = r#"{"id":"d1","meta":{"title":"팩 시험","format_version":{"major":1,"minor":0},"units_system":"SI"},
 "sections":[{"id":"s1","kind":"flow","regions":[
  {"id":"R","type":"selector","calc_on":true,"tool_id":"mini","inputs":{"x":"3 mm"}}],"children":[]}]}
"#;

struct Work(PathBuf);
impl Work {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pad-app-batch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sel_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures")
}

fn batch(name: &str) -> PathBuf {
    sel_fixtures().join("packs-batch").join(name)
}

struct Fx {
    host: PackHost,
    docs: Shared,
    sheet: PathBuf,
    work: Work,
}

/// 팩 폴더는 비어 있고, 믿는 키는 시험 묶음 키(`batch`) 하나 — 시험 키(`MINI`)는 처음 보는 개인 키다.
fn fx(name: &str) -> Result<Fx, Box<dyn StdError>> {
    let work = Work::new(name);
    fs::create_dir_all(&work.0)?;
    let key = fs::read_to_string(batch("batch.pub"))?.lines().nth(1).unwrap_or_default().to_string();
    let host = PackHost::new(PackStore::with_keys(&work.0.join("packs"), &[&key]));
    let docs = Shared::default();
    docs.lock().map_err(|e| e.to_string())?.set_selector(host.engine())?;
    let sheet = work.0.join("a.odpad");
    let (doc, _) = pad_file::from_str(FILE)?;
    pad_file::write(&sheet, &doc)?;
    Ok(Fx { host, docs, sheet, work })
}

/// 묻는 대로 모두 허락하며 끝까지 간다(확인 창이 뜨고 사용자가 '예' 를 누른 것과 같다). 물은 글들을 함께 돌려준다.
fn go(f: &Fx, files: &[PathBuf]) -> Result<(Value, Vec<String>), Box<dyn StdError>> {
    let mut consent = BatchConsent::default();
    let mut texts = Vec::new();
    for _ in 0..4 {
        match f.host.import_batch(&f.docs, files, &consent)? {
            BatchImport::Done(v) => return Ok((v, texts)),
            BatchImport::Ask { text, consent: allowed } => {
                texts.push(text);
                consent = allowed;
            }
        }
    }
    Err("확인이 끝나지 않음".into())
}

fn names(f: &Fx) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut v: Vec<String> = f.host.list()?.as_array().map(|a| a.iter().filter_map(|p| p["name"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
    v.sort();
    Ok(v)
}

fn status(done: &Value, file: &str) -> String {
    done["lines"].as_array().and_then(|l| l.iter().find(|x| x["file"] == file)).and_then(|x| x["status"].as_str()).unwrap_or("?").to_owned()
}

#[test]
fn golden_three_packs_in_one_go_recalculate_the_open_document_and_two_come_out_in_one_go() -> TestResult {
    let f = fx("golden")?;
    let opened = f.docs.lock().map_err(|e| e.to_string())?.open(&f.sheet)?;
    let id = opened["id"].as_str().ok_or("문서 id 없음")?.to_owned();
    assert_eq!(opened["results"]["R"]["selector"]["validity"], "unsupported");
    let files = vec![sel_fixtures().join("packs/MINI-s1.odpack"), batch("NEWA-s1.odpack"), batch("NEWB-s1.odpack")];
    let (done, asked) = go(&f, &files)?;
    assert_eq!(asked.len(), 1, "확인은 한 번뿐: {asked:?}");
    assert!(asked[0].contains("처음 보는 만든 이") && asked[0].contains("MINI"), "{}", asked[0]);
    assert_eq!(done["counts"]["installed"], 3, "{done}");
    assert_eq!(names(&f)?, ["MINI", "NEWA", "NEWB"]);
    let after = f.docs.lock().map_err(|e| e.to_string())?.summary_of(&id)?;
    assert_eq!(after["results"]["R"]["selector"]["validity"], "complete", "열려 있던 문서가 새 엔진으로 다시 계산됨: {after}");
    // 빼기도 한 번에 — 문서는 다시 unsupported.
    f.host.remove_many(&f.docs, &["MINI".into(), "NEWA".into()])?;
    assert_eq!(names(&f)?, ["NEWB"]);
    let gone = f.docs.lock().map_err(|e| e.to_string())?.summary_of(&id)?;
    assert_eq!(gone["results"]["R"]["selector"]["validity"], "unsupported", "{gone}");
    Ok(())
}

#[test]
fn regression_old_pack_split_between_new_packs_is_removed_after_one_question_and_uncovered_stays() -> TestResult {
    let f = fx("split")?;
    go(&f, &[batch("OLDALL-s1.odpack")])?;
    // 새 팩 하나만으로는 옛 팩의 도구를 다 덮지 못한다 — 옛 팩은 남고, 실패 이유에 남는 도구 이름이 있다.
    let (partial, _) = go(&f, &[batch("NEWA-s1.odpack")])?;
    assert_eq!(status(&partial, "NEWA-s1.odpack"), "failed", "{partial}");
    assert!(partial.to_string().contains("trap"), "{partial}");
    assert_eq!(names(&f)?, ["OLDALL"]);
    // 둘이 같이 오면 도구를 다 덮으므로 한 번 묻고 옛 팩을 뺀다.
    let (done, asked) = go(&f, &[batch("NEWA-s1.odpack"), batch("NEWB-s1.odpack")])?;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].contains("옛 팩 OLDALL 를 빼고 새 팩 2 개를 넣습니다"), "{}", asked[0]);
    assert_eq!(done["removed"][0]["name"], "OLDALL", "{done}");
    assert_eq!(names(&f)?, ["NEWA", "NEWB"]);
    Ok(())
}

#[test]
fn edge_result_text_has_no_paths_and_a_broken_file_does_not_stop_the_rest() -> TestResult {
    let f = fx("broken")?;
    let junk = f.work.0.join("junk.odpack");
    fs::write(&junk, b"not a pack")?;
    let (done, _) = go(&f, &[junk, batch("KEEP-s1.odpack")])?;
    assert_eq!((status(&done, "junk.odpack"), status(&done, "KEEP-s1.odpack")), ("failed".into(), "installed".into()), "{done}");
    let shown = done.to_string();
    assert!(!shown.contains(f.work.0.to_string_lossy().as_ref()) && !shown.contains("/tmp"), "경로가 나가면 안 됨: {shown}");
    assert_eq!(names(&f)?, ["KEEP"]);
    Ok(())
}

#[test]
fn edge_same_pack_twice_and_empty_list_change_nothing() -> TestResult {
    let f = fx("twice")?;
    let (done, _) = go(&f, &[batch("KEEP-s1.odpack"), batch("KEEP-s1.odpack")])?;
    assert_eq!((done["counts"]["installed"].as_u64(), done["counts"]["unchanged"].as_u64()), (Some(1), Some(1)), "{done}");
    let (none, _) = go(&f, &[])?;
    assert_eq!(none["lines"].as_array().map(Vec::len), Some(0), "{none}");
    assert_eq!(names(&f)?, ["KEEP"]);
    assert_eq!(f.host.remove_many(&f.docs, &["KEEP".into(), "NOPE".into()]).is_err(), true, "없는 이름이 섞이면 아무것도 지우지 않음");
    assert_eq!(names(&f)?, ["KEEP"]);
    Ok(())
}

#[test]
fn edge_folder_listing_takes_only_odpack_files_sorted_and_an_empty_folder_gives_nothing() -> TestResult {
    let w = Work::new("folder");
    let dir = w.0.join("in");
    fs::create_dir_all(dir.join("sub.odpack"))?; // 이름만 같은 폴더는 팩이 아니다
    assert!(odpacks_in(&dir)?.is_empty(), "빈 폴더");
    for n in ["b.odpack", "A.ODPACK", "notes.txt", "c.odpack.bak"] {
        fs::write(dir.join(n), b"x")?;
    }
    let got: Vec<String> = odpacks_in(&dir)?.iter().filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    assert_eq!(got, ["A.ODPACK", "b.odpack"]);
    assert!(odpacks_in(&w.0.join("missing")).is_err());
    Ok(())
}
