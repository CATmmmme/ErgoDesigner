//! 같은 팩 폴더를 앱과 콘솔(`pad-cli`)이 함께 쓸 때(M8-R1 B3): 콘솔이 `PackSet` 을 열 때 앱의 진행 중인 설치(`.staging-*`·`.old-*`)를 치우면 안 된다.
//! 폴더의 주인(앱)만 시작 때 `PackSet::sweep_leftovers` 로 멈춘 흔적을 정리한다. 팩은 시험 키로 서명한 가짜 팩(`tests/fixtures/packs/`).
#![cfg(feature = "wasm")]
use pad_sel::packset::PackSet;
use pad_sel::pack::{Consent, PackStore, Stage};
use pad_sel::Manifest;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs").join(name)
}

/// 새 팩 폴더와 그 폴더를 가리키는 저장소(같은 폴더를 두 번 열면 두 '프로세스' 를 흉내 낸다).
fn root(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-sel-packset-cleanup").join(name).join("packs");
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(&root);
    root
}

fn open(root: &Path) -> PackStore {
    let key = fs::read_to_string(fixture("test.pub")).unwrap_or_default();
    PackStore::with_keys(root, &[key.lines().nth(1).unwrap_or_default()])
}

fn names(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// 앱이 풀어 두고(확인 끝) 바꿔 끼우기 직전인데 콘솔이 같은 폴더로 `PackSet` 을 열었다 — 앱의 설치는 그대로 끝나야 한다.
#[test]
fn a_console_opening_the_folder_does_not_break_an_install_in_progress() {
    let root = root("staging");
    let app = open(&root);
    let Ok(Stage::Ready(staged)) = app.stage(&fixture("WASMA-s1.odpack"), &Manifest::wasm_host(), Consent::default()) else { panic!("풀기 실패") };
    assert!(names(&root).iter().any(|n| n.starts_with(".staging-")), "앱의 임시 폴더가 있어야 한다");
    let _console = PackSet::new(open(&root));
    assert!(names(&root).iter().any(|n| n.starts_with(".staging-")), "콘솔이 앱의 임시 폴더를 지웠다: {:?}", names(&root));
    assert!(matches!(staged.commit(), Ok(Ok(_))), "앱의 설치가 콘솔 때문에 실패했다");
    assert_eq!(names(&root), ["WASMA"]);
}

/// 앱이 `<이름>` 을 `.old-<이름>` 으로 옮긴 사이(교체 중)에 콘솔이 열어도 `.old-` 를 제자리로 되돌려 놓으면 안 된다 — 앱이 곧 새 팩을 그 자리에 놓는다.
#[test]
fn a_console_opening_the_folder_does_not_move_an_old_pack_back_during_a_replacement() {
    let root = root("old");
    let app = open(&root);
    assert!(matches!(app.install(&fixture("WASMA-s1.odpack"), &Manifest::wasm_host(), Consent::default()), Ok(Ok(_))));
    fs::rename(root.join("WASMA"), root.join(".old-WASMA")).unwrap_or_else(|e| panic!("{e}"));
    let _console = PackSet::new(open(&root));
    assert_eq!(names(&root), [".old-WASMA"], "콘솔이 교체 중인 폴더를 되돌렸다");
}

/// 폴더의 주인(앱)은 시작 때 멈춘 흔적을 치운다: 풀다 만 임시 폴더는 지우고, 교체하다 멈춘 `.old-<이름>` 은 되돌린다.
#[test]
fn the_owner_sweeps_leftovers_at_start() {
    let root = root("sweep");
    let app = open(&root);
    assert!(matches!(app.install(&fixture("WASMA-s1.odpack"), &Manifest::wasm_host(), Consent::default()), Ok(Ok(_))));
    fs::rename(root.join("WASMA"), root.join(".old-WASMA")).unwrap_or_else(|e| panic!("{e}"));
    fs::create_dir_all(root.join(".staging-1-1/app")).unwrap_or_else(|e| panic!("{e}"));
    let set = PackSet::new(open(&root));
    assert_eq!(names(&root), [".old-WASMA", ".staging-1-1"], "여는 것만으로는 그대로");
    set.sweep_leftovers();
    assert_eq!(names(&root), ["WASMA"]);
    assert_eq!(set.packs().len(), 1, "정리 뒤 목록이 새로 읽힌다");
}
