//! X12a 신뢰 목록·쓰기 승인(결함 찾기 pad-x12a 1회차): 승인의 용도·문서 묶음, 다른 이름 저장과 신뢰, 경로 변형, 다른 판의 trusted.json.
use pad_app::Docs;
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-trust-x12a", name)
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn make_doc(path: &Path) -> TestResult {
    fs::create_dir_all(path.parent().ok_or("부모 없음")?)?;
    let mut maker = Docs::default();
    let id = maker.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    maker.save_as(&id, path)?;
    Ok(())
}

fn new_id(docs: &mut Docs) -> Result<String, Box<dyn StdError>> {
    Ok(docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn open(docs: &mut Docs, p: &Path) -> Result<String, Box<dyn StdError>> {
    docs.approve_picked(Some(p.to_path_buf()), "odpad", false)?;
    Ok(docs.open_from_web(s(p).as_str())?["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn trust_of(docs: &mut Docs, p: &Path, folder: bool) -> Result<String, Box<dyn StdError>> {
    let id = open(docs, p)?;
    let approved = docs.trust_path(&id)?;
    docs.trust_document(&id, &approved, folder)?;
    Ok(id)
}

#[test]
fn regression_document_save_dialog_approval_is_not_a_code_write_approval() -> TestResult {
    let root = dir("save-dialog")?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let id = new_id(&mut docs)?;
    let target = root.join("doc.odpad");
    docs.approve_picked(Some(target.clone()), "odpad", true)?;
    docs.save_as_from_web(&id, s(&target).as_str())?;
    assert!(docs.take_write_approval(&id, s(&target).as_str(), 0).is_err());
    // 쓰기 승인 쪽도 문서 저장으로 흘러가지 않는다.
    let other = root.join("other.odpad");
    docs.approve_code_write(&id, Some(other.clone()), &["odpad"], 0)?;
    assert!(docs.save_as_from_web(&id, s(&other).as_str()).is_err());
    Ok(())
}

#[test]
fn regression_code_write_approval_is_bound_to_its_document_and_single_use() -> TestResult {
    let root = dir("bound")?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let (a, b) = (new_id(&mut docs)?, new_id(&mut docs)?);
    let out = root.join("out.csv");
    docs.approve_code_write(&a, Some(out.clone()), &["csv"], 0)?;
    assert!(docs.take_write_approval(&b, s(&out).as_str(), 0).is_err(), "다른 문서가 소비하지 못한다");
    assert!(docs.take_write_approval(&a, s(&out).as_str(), 0).is_ok());
    assert!(docs.take_write_approval(&a, s(&out).as_str(), 0).is_err(), "한 번만");
    Ok(())
}

#[test]
fn edge_closing_a_document_drops_its_code_write_approval() -> TestResult {
    let root = dir("close")?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let a = new_id(&mut docs)?;
    let out = root.join("out.csv");
    docs.approve_code_write(&a, Some(out), &["csv"], 0)?;
    docs.close(&a)?;
    assert!(docs.take_write_approval(&a, s(&root.join("out.csv")).as_str(), 0).is_err());
    Ok(())
}

#[test]
fn edge_document_save_approval_is_consumed_by_the_save() -> TestResult {
    let root = dir("consume")?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let (a, b) = (new_id(&mut docs)?, new_id(&mut docs)?);
    let target = root.join("doc.odpad");
    docs.approve_picked(Some(target.clone()), "odpad", true)?;
    docs.save_as_from_web(&a, s(&target).as_str())?;
    let err = docs.save_as_from_web(&b, s(&target).as_str()).err().ok_or("두 번째 저장이 통과함")?;
    assert!(err.contains("거절"), "{err}");
    Ok(())
}

#[test]
fn regression_save_as_into_trusted_folder_does_not_grant_trust() -> TestResult {
    let root = dir("save-as")?;
    let (anchor, evil) = (root.join("safe/anchor.odpad"), root.join("dl/evil.odpad"));
    make_doc(&anchor)?;
    make_doc(&evil)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    trust_of(&mut docs, &anchor, true)?;
    let id = open(&mut docs, &evil)?;
    assert!(!docs.is_trusted(&id)?);
    let to = root.join("safe/evil.odpad");
    docs.approve_picked(Some(to.clone()), "odpad", true)?;
    let saved = docs.save_as_from_web(&id, s(&to).as_str())?;
    assert!(!docs.is_trusted(&id)?);
    assert_eq!(saved["trust"]["trusted"], false);
    let approved = docs.trust_path(&id)?;
    docs.trust_document(&id, &approved, false)?;
    assert!(docs.is_trusted(&id)?, "사용자가 '신뢰'를 누르면 신뢰된다");
    Ok(())
}

#[test]
fn edge_new_document_stays_trusted_after_save_as() -> TestResult {
    let root = dir("local")?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let id = new_id(&mut docs)?;
    let target = root.join("mine.odpad");
    docs.approve_picked(Some(target.clone()), "odpad", true)?;
    assert_eq!(docs.save_as_from_web(&id, s(&target).as_str())?["trust"]["trusted"], true);
    Ok(())
}

#[test]
fn regression_trusted_folder_path_variants_and_neighbours() -> TestResult {
    let root = dir("variants")?;
    let long = root.join("trusted folder long name");
    let anchor = long.join("anchor.odpad");
    let (b, sibling, parent) = (long.join("b.odpad"), root.join("trusted folder long name2/c.odpad"), root.join("d.odpad"));
    for p in [&anchor, &b, &sibling, &parent] {
        make_doc(p)?;
    }
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    trust_of(&mut docs, &anchor, true)?;
    #[cfg(windows)] // 대소문자 무시 파일계·`\\?\` 접두어는 윈도 전용
    let variants = [
        PathBuf::from(s(&b).to_uppercase()),
        PathBuf::from(format!(r"\\?\{}", s(&b))),
        PathBuf::from(s(&b).replace('\\', "/")),
    ];
    #[cfg(not(windows))] // 리눅스: 대소문자는 다른 파일, 같은 파일의 변형은 `..` 를 낀 경로
    let variants = [b.clone(), long.join("../trusted folder long name/b.odpad")];
    for v in &variants {
        let mut again = Docs::default();
        again.set_data_dir(root.join("data"));
        let id = open(&mut again, v)?;
        assert!(again.is_trusted(&id)?, "변형에서 신뢰를 잃음: {}", v.display());
    }
    for v in [&sibling, &parent] {
        let mut again = Docs::default();
        again.set_data_dir(root.join("data"));
        let id = open(&mut again, v)?;
        assert!(!again.is_trusted(&id)?, "이웃·부모로 번짐: {}", v.display());
    }
    Ok(())
}

#[test]
fn edge_foreign_version_trusted_json_is_backed_up_not_lost() -> TestResult {
    let root = dir("foreign")?;
    let b = root.join("y/b.odpad");
    make_doc(&b)?;
    let data = root.join("data");
    fs::create_dir_all(&data)?;
    let v2 = serde_json::json!({"version": 2, "folders": [s(&root.join("x"))], "documents": []}).to_string();
    fs::write(data.join("trusted.json"), &v2)?;
    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    trust_of(&mut docs, &b, false)?;
    assert_eq!(fs::read_to_string(data.join("trusted.json.bak"))?, v2);
    Ok(())
}
