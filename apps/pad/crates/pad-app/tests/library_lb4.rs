//! W7-9 LB4 통합 시험(pad-app): 앱이 시작 때 정하는 기본 라이브러리 폴더(`default_library_dir`) — 없을 때는 만들지 않고 빈 것으로 보고(`lib_missing`),
//! 메뉴 '라이브러리 폴더 열기'(`library_dir_ensure`)가 그때 만들며, 사용자가 넣은 CSV(행 이름·열 이름·단위 줄, docs/manual-test.md 의 '라이브러리 표 CSV')를 `lib()` 가 읽는다.
//! 창 없음. 표 값은 모두 지어낸 '시험용' 값이다(규격 표 값 아님).
use pad_app::{Docs, default_library_dir};
use serde_json::json;
use std::{error::Error as StdError, fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

type TestResult = Result<(), Box<dyn StdError>>;

/// 시험 뿌리 폴더(앱 로컬 데이터 폴더 자리). 시험마다 따로, 지우지 않는다(CARGO_TARGET_TMPDIR 아래).
fn app_local(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-lb4-{name}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(root.join("doc"))?;
    Ok(fs::canonicalize(root)?)
}

/// docs/manual-test.md 에 적은 사용자 표 모양: 1열 행 이름, 1행 열 이름, 2행 단위 줄(모두 글이면), 3행부터 자료.
const SECTION_TABLE: &str = "이름,A,Ix,Iy,비고\n,mm^2,cm^4,cm^4,\n시험단면1,1200,150,40,시험용\n시험단면2,2000,420,95,시험용\n";

fn open_with(root: &Path, source: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let path = root.join("doc").join("a.odpad");
    let regions = json!([{"id": "n", "type": "math", "source": source}]);
    let doc = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]});
    fs::write(&path, doc.to_string())?;
    let mut docs = Docs::default();
    docs.set_library_dir(default_library_dir(root));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn shown(docs: &Docs, id: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"]["n"].to_string())
}

#[test]
fn default_folder_is_library_under_the_app_data_folder_and_is_not_created_at_start() -> TestResult {
    let root = app_local("default")?;
    assert_eq!(default_library_dir(&root), root.join("library"));
    assert!(!root.join("library").exists(), "시작 때 폴더를 만들지 않는다");
    Ok(())
}

#[test]
fn golden_missing_default_folder_reads_as_empty_then_the_menu_creates_it_and_lib_reads_the_user_csv() -> TestResult {
    let root = app_local("flow")?;
    let (mut docs, id) = open_with(&root, "n := lib(\"단면표\", \"시험단면2\", \"Ix\") to mm^4")?;
    // 폴더가 없으면 표가 없는 것 — 오류 값이고 폴더는 만들어지지 않는다.
    let sync = docs.files_sync(&id)?;
    assert_eq!(sync["status"], "ok", "{sync}");
    let before = shown(&docs, &id)?;
    assert!(before.contains("lib_missing"), "빈 것으로 본다: {before}");
    assert!(!root.join("library").exists(), "읽기만으로는 폴더를 만들지 않는다");
    // 메뉴 '라이브러리 폴더 열기': 이때 만든다(여러 번 불러도 같다).
    let dir = docs.library_dir_ensure()?;
    assert_eq!(dir, root.join("library"));
    assert!(dir.is_dir());
    assert_eq!(docs.library_dir_ensure()?, dir);
    // 사용자가 넣은 CSV: 열 단위 cm^4 가 적용돼 420 cm^4 = 4.2e6 mm^4.
    fs::write(dir.join("단면표.csv"), SECTION_TABLE)?;
    docs.files_sync(&id)?;
    let after = shown(&docs, &id)?;
    assert!(after.contains("4200000"), "420 cm^4 = 4200000 mm^4: {after}");
    Ok(())
}

#[test]
fn edge_library_folder_not_set_is_an_error_for_the_menu() {
    assert!(Docs::default().library_dir_ensure().is_err(), "폴더를 모르면 메뉴는 오류");
}
