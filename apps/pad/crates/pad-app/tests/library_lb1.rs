//! W7-9 P5-LB1 통합 시험(pad-app): 라이브러리 폴더의 표(csv)가 `lib(표, 행, 열)` 영역의 값이 됨, 저장 안 한 문서에서도 읽힘, 문서 폴더의 같은 이름 csv 는 읽지 않음,
//! `..`·절대 경로·폴더 밖 정션 거절, 폴더 미설정·없는 폴더 오류, 신뢰 안 된 문서는 읽지 않음. 창 없음. 표 값은 모두 지어낸 '시험용' 값이다.
//! 시험 폴더는 시험이 끝나면 지운다(정션은 연결만 떼고 대상은 그대로 — `Tmp::drop`).
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

/// 시험 폴더(`<root>/doc` 문서 폴더, `<root>/lib` 라이브러리, `<root>/outside` 폴더 밖). 끝나면 지운다.
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Result<Tmp, Box<dyn StdError>> {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-lb1-{name}"));
        let _ = fs::remove_dir_all(&root);
        for sub in ["doc", "lib", "outside", "data"] {
            fs::create_dir_all(root.join(sub))?;
        }
        Ok(Tmp(fs::canonicalize(root)?))
    }
    fn doc(&self) -> PathBuf {
        self.0.join("doc")
    }
    fn lib(&self) -> PathBuf {
        self.0.join("lib")
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        // 정션·심볼릭 링크는 연결만 뗀다(remove_dir_all 이 대상까지 지우지 않게 먼저).
        let _ = fs::remove_dir(self.0.join("lib").join("link"));
        let _ = fs::remove_file(self.0.join("lib").join("link"));
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn doc_text(sources: &[(&str, &str)]) -> String {
    let regions: Vec<Value> = sources.iter().map(|(id, s)| json!({"id": id, "type": "math", "source": s})).collect();
    json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]}).to_string()
}

/// 문서를 `<root>/doc/a.odpad` 에 쓰고 연다(신뢰한 문서). `library` 가 Some 이면 그 폴더를 라이브러리로 정한다.
fn open(t: &Tmp, sources: &[(&str, &str)], library: Option<PathBuf>) -> Result<(Docs, String), Box<dyn StdError>> {
    let path = t.doc().join("a.odpad");
    fs::write(&path, doc_text(sources))?;
    let mut docs = Docs::default();
    if let Some(lib) = library {
        docs.set_library_dir(lib);
    }
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn shown(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region].to_string())
}

fn text(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region]["text"].as_str().unwrap_or("?").to_owned())
}

/// 시험용 표: 1행 이름, 2행 단위 줄(빈 칸·글), 3행부터 자료.
const TABLE: &str = "이름,수,Ix,품명\n,,cm^4,\n시험A,7.5,10,시험품\n시험B,8,20,다른 시험품\n";

#[test]
fn golden_lib_value_comes_from_the_library_folder_and_follows_the_file() -> TestResult {
    let t = Tmp::new("read")?;
    fs::write(t.lib().join("t.csv"), TABLE)?;
    fs::create_dir_all(t.lib().join("sub"))?;
    fs::write(t.lib().join("sub").join("u.csv"), "이름,글,수\n시험B,시험 글,3\n")?;
    let (mut docs, id) = open(&t, &[("n", "n := lib(\"t\", \"시험A\", \"수\")"), ("s", "s := lib(\"sub/u\", \"시험B\", \"글\")"), ("i", "i := lib(\"t\", \"시험B\", \"Ix\") to mm^4")], Some(t.lib()))?;
    assert_ne!(text(&docs, &id, "n")?, "7.5", "읽기 전에는 값이 아니다");
    let sync = docs.files_sync(&id)?;
    assert_eq!((sync["status"].as_str(), sync["reads"].as_u64()), (Some("ok"), Some(2)), "{sync}");
    assert_eq!(text(&docs, &id, "n")?, "7.5");
    assert!(shown(&docs, &id, "s")?.contains("시험 글"), "{}", shown(&docs, &id, "s")?);
    assert!(shown(&docs, &id, "i")?.contains("200000"), "20 cm^4 = 200000 mm^4: {}", shown(&docs, &id, "i")?);
    fs::write(t.lib().join("t.csv"), TABLE.replace("7.5", "9.5"))?;
    assert_eq!(text(&docs, &id, "n")?, "7.5", "새로고침 전에는 그대로");
    docs.files_sync(&id)?;
    assert_eq!(text(&docs, &id, "n")?, "9.5", "표 내용이 바뀌면 다시 계산된다");
    Ok(())
}

#[test]
fn regression_unsaved_document_reads_the_library_table() -> TestResult {
    let t = Tmp::new("unsaved")?;
    fs::write(t.lib().join("t.csv"), TABLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(t.0.join("data"));
    docs.set_library_dir(t.lib());
    let id = docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    let made = docs.apply(&id, &json!({"op": "insert_region", "section": "s1"}))?;
    let region = made["focus"].as_str().ok_or("새 영역 id 없음")?.to_owned();
    docs.apply(&id, &json!({"op": "set_source", "region": region, "source": "n := lib(\"t\", \"시험A\", \"수\")"}))?;
    let sync = docs.files_sync(&id)?;
    assert_eq!(sync["status"], "ok", "{sync}");
    assert_eq!(text(&docs, &id, &region)?, "7.5", "저장 안 한 문서에서도 표는 읽힌다");
    Ok(())
}

#[test]
fn regression_a_csv_in_the_document_folder_is_not_read_as_a_library_table() -> TestResult {
    let t = Tmp::new("docfolder")?;
    fs::write(t.doc().join("t.csv"), "이름,수\n시험A,999\n")?;
    fs::write(t.doc().join("only_doc.csv"), "이름,수\n시험A,888\n")?;
    fs::write(t.lib().join("t.csv"), TABLE)?;
    let (mut docs, id) = open(&t, &[("n", "n := lib(\"t\", \"시험A\", \"수\")"), ("o", "o := lib(\"only_doc\", \"시험A\", \"수\")")], Some(t.lib()))?;
    docs.files_sync(&id)?;
    assert_eq!(text(&docs, &id, "n")?, "7.5", "같은 이름이어도 라이브러리 것을 읽는다");
    let o = shown(&docs, &id, "o")?;
    assert!(o.contains("lib_missing") && !o.contains("888"), "문서 폴더에만 있는 표는 없는 표: {o}");
    Ok(())
}

fn link_dir(link: &Path, target: &Path) -> TestResult {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output()?;
        if !out.status.success() {
            return Err(format!("정션을 만들지 못함: {}", String::from_utf8_lossy(&out.stdout)).into());
        }
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[test]
fn edge_dotdot_absolute_and_outside_links_are_rejected() -> TestResult {
    let t = Tmp::new("paths")?;
    fs::write(t.lib().join("t.csv"), TABLE)?;
    fs::write(t.0.join("outside.csv"), "이름,수\n시험A,777\n")?;
    fs::write(t.0.join("outside").join("o.csv"), "이름,수\n시험A,666\n")?;
    link_dir(&t.lib().join("link"), &t.0.join("outside"))?;
    let abs = t.0.join("outside.csv").with_extension("").to_string_lossy().replace('\\', "/");
    let src = |name: &str| format!("lib(\"{name}\", \"시험A\", \"수\")");
    let sources: Vec<(String, String)> = [("a", "../outside"), ("b", abs.as_str()), ("c", "link/o"), ("d", "sub/../../outside"), ("e", "C:x"), ("f", "t.csv:ads")]
        .iter()
        .map(|(id, name)| ((*id).to_owned(), format!("{id} := {}", src(name))))
        .collect();
    let refs: Vec<(&str, &str)> = sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (mut docs, id) = open(&t, &refs, Some(t.lib()))?;
    docs.files_sync(&id)?;
    for region in ["a", "b", "c", "d", "e", "f"] {
        let s = shown(&docs, &id, region)?;
        assert!(s.contains("lib_missing") && !s.contains("777") && !s.contains("666"), "{region}: {s}");
    }
    Ok(())
}

#[test]
fn edge_library_folder_not_set_or_missing_is_that_tables_error() -> TestResult {
    let t = Tmp::new("unset")?;
    let (mut docs, id) = open(&t, &[("n", "n := lib(\"t\", \"시험A\", \"수\")"), ("k", "k := 2 + 3")], None)?;
    let sync = docs.files_sync(&id)?;
    assert_eq!(sync["status"], "ok", "{sync}");
    assert!(shown(&docs, &id, "n")?.contains("라이브러리 폴더가 설정되지 않았습니다"), "{}", shown(&docs, &id, "n")?);
    assert_eq!(text(&docs, &id, "k")?, "5", "다른 영역은 그대로");
    docs.set_library_dir(t.0.join("없는폴더"));
    docs.files_sync(&id)?;
    assert!(shown(&docs, &id, "n")?.contains("lib_missing"), "{}", shown(&docs, &id, "n")?);
    assert!(!t.0.join("없는폴더").exists(), "폴더를 만들지 않는다");
    Ok(())
}

#[test]
fn regression_untrusted_document_does_not_read_the_library() -> TestResult {
    let t = Tmp::new("untrusted")?;
    fs::write(t.lib().join("t.csv"), TABLE)?;
    let path = t.doc().join("a.odpad");
    fs::write(&path, doc_text(&[("n", "n := lib(\"t\", \"시험A\", \"수\")")]))?;
    let mut docs = Docs::default();
    docs.set_data_dir(t.0.join("data"));
    docs.set_library_dir(t.lib());
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(docs.is_trusted(&id), Ok(false));
    assert_eq!(docs.files_sync(&id)?["status"], "untrusted");
    let seen = shown(&docs, &id, "n")?;
    assert!(seen.contains("unsupported") && !seen.contains("7.5"), "{seen}");
    Ok(())
}
