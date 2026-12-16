//! 도면 복사 core 시험 — 원본 tests/test_drawbom_drawing_path.py(순수 함수·설정 cfg·process·검색 폴더 우선·distribute·분류 제외·머리글·배포 후 열기 줄)를 옮긴 것.
//! 데이터는 모두 가짜(임시 폴더 트리, rust_xlsxwriter 로 만든 엑셀). 색인 파일·설정 파일은 임시 폴더를 가리켜 사용자 자료를 읽지 않는다.
//!
//! 옮기지 않은 것과 이유:
//! - `CfgTest.test_process_cfg_from_defaults` 의 "cfg 키 집합 == 설정 기본 키 + 셋" — Rust 는 구조체라 키 집합이 없다(값만 확인).
//! - `test_class_excluded_rules` 의 `mock.patch(CLASS_EXCL_MATCH)` — Rust 는 상수라 바꿀 수 없다(`how` 인자 "exact" 로만).
//! - `test_distribute_class_excl` 의 "키가 없는 옛 cfg 도 동작" — Rust `DistributeCfg` 는 구조체라 키가 빠질 수 없다.
//! - `OpenAfterDistributeTest` 1·1b~5·startfile_error(탐색기·COM 가짜 꽂기) — 열기 줄은 `explorer/tests.rs`(22건, 상한 시험 포함)가 맡는다.
//!   `test_4_win_path`·`test_6_read_classmap_ini` 만 여기서 옮긴다.
//! - tests/test_drawbom_v1370_copier.py 의 `CopierDialogTest`(dearpygui 창 — 제외 폴더 창·검색기 규칙 창·이관 한 번 저장·저장 실패 안내)는 화면 시험이다.
//!   웹 화면은 tests/web/drawing_path_check.mjs·drawing_index_check.mjs 가 맡는다(이관·실패 안내의 core 몫 — `exclusion_cfg` 왕복 — 은 아래에서 옮김).
//! - `NoGuiImportTest` — Rust core 는 화면 크레이트에 의존하지 않는다(Cargo.toml 이 보증).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::{json, Value};

use super::index::{build_direct_index, find_files_in, CopyIndex, FileIndex, IndexCfg};
use super::process::{self, DistributeResult, ProcessResult};
use super::xlsx::{Sheet, Xlsx};
use super::*;
use crate::testutil::{os, set_mtime};
use crate::tools::drawing_index::inventory::InvEnv;
use crate::tools::drawing_index::search as ds;
use crate::tools::drawing_index::{rules_from_value, save_rules};

// ── 도우미 ────────────────────────────────────────────────────────────────

fn touch(path: &Path, data: &[u8]) -> String {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
    p(path)
}

fn p(path: &Path) -> String {
    os(path)
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn at(secs: f64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(secs)
}

/// 원본 `_idx` — 경로 목록으로 색인을 만든다
fn idx_of(names: &[&str]) -> FileIndex {
    let mut idx = FileIndex::default();
    for full in names {
        let fname = basename(full);
        let stem = splitext(&fname).0;
        let n = normalize(&stem);
        idx.by_name.entry(fname.to_lowercase()).or_default().push(full.to_string());
        idx.by_stem.entry(stem.to_lowercase()).or_default().push(full.to_string());
        idx.by_norm.entry(n.clone()).or_default().push(full.to_string());
        idx.flat.push((n, full.to_string()));
    }
    idx
}

fn find(key: &str, idx: &FileIndex, strip: bool) -> (Vec<String>, String) {
    find_files_in(key, idx, strip, &norm_subst(None))
}

fn found(paths: &[&str], how: &str) -> (Vec<String>, String) {
    (paths.iter().map(|x| x.to_string()).collect(), how.to_string())
}

fn section(over: Value) -> Value {
    let mut d = crate::settings::defaults()["drawing_path"].clone();
    for (k, v) in over.as_object().unwrap() {
        d[k] = v.clone();
    }
    d
}

/// 시험 환경 — 임시 폴더 하나, 설정·색인 파일은 그 안
struct Env {
    _tmp: tempfile::TempDir,
    base: PathBuf,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        Env { base: tmp.path().to_path_buf(), _tmp: tmp }
    }

    fn inv(&self) -> InvEnv {
        InvEnv { index_file: Some(self.base.join("index.json")), settings_path: Some(self.base.join("settings.json")) }
    }

    fn run(&self, sec: &Value, logs: &mut Vec<String>) -> Result<ProcessResult, String> {
        let stop = Arc::new(AtomicBool::new(false));
        process::process(&process_cfg(sec), &mut |m| logs.push(m.to_string()), &stop, &mut |_, _| {}, &self.inv())
    }

    fn run_quiet(&self, sec: &Value) -> Result<ProcessResult, String> {
        self.run(sec, &mut Vec::new())
    }
}

/// 엑셀 만들기 — `cells` = (행, 열, 글자) 1 부터, `notes` = (행, 열, 메모 글자)
fn make_book(path: &Path, cells: &[(u32, u16, &str)], notes: &[(u32, u16, &str)]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    for (r, c, t) in cells {
        ws.write_string(r - 1, c - 1, *t).unwrap();
    }
    for (r, c, t) in notes {
        ws.insert_note(r - 1, c - 1, &rust_xlsxwriter::Note::new(*t).set_author("x").add_author_prefix(false)).unwrap();
    }
    wb.save(path).unwrap();
}

struct Book {
    wb: Xlsx,
    ws: Sheet,
}

impl Book {
    fn open(path: &str) -> Book {
        let mut wb = Xlsx::open(Path::new(path)).unwrap();
        let ws = wb.load_sheet(None).unwrap();
        Book { wb, ws }
    }

    fn v(&self, r: u32, c: u32) -> Option<String> {
        self.ws.value(&self.wb, r, c).map(|v| v.py_str())
    }

    fn link(&self, r: u32, c: u32) -> Option<String> {
        self.ws.hyperlink(r, c).and_then(|h| h.target.clone())
    }

    fn note(&self, r: u32, c: u32) -> Option<String> {
        self.ws.comment(r, c).map(|c| c.text.clone())
    }
}

fn sv(x: &str) -> Option<String> {
    Some(x.to_string())
}

// ═══════════════════════════════════════════════════════════════════════
//  순수 함수
// ═══════════════════════════════════════════════════════════════════════
#[test]
fn normalize_and_strip_paren() {
    assert_eq!(normalize("AB-10 01_x.Y"), "ab1001xy");
    assert_eq!(normalize("가나-1"), "가나1");
    assert_eq!(strip_paren("AB-1 (도면)"), "AB-1");
    assert_eq!(strip_paren("AB-1（전각）X"), "AB-1X");
    assert_eq!(strip_paren("A (b (c) d) E"), "A E"); // 안쪽부터 반복 제거
    assert_eq!(strip_paren("A   B"), "A B");
}

#[test]
fn excluded_names_and_paths() {
    assert!(name_excluded("OLD_폐기_1", &s(&["폐기"]), &[]));
    assert!(name_excluded("Obsolete", &s(&["obs"]), &[]));
    assert!(!name_excluded("사용", &s(&["폐기", ""]), &[]));
    let root = "r/top";
    assert!(!path_excluded(root, root, &s(&["폐기"]), &[]));
    assert!(path_excluded("r/top/a/폐기본/b", root, &s(&["폐기"]), &[]));
    assert!(!path_excluded("r/top/a", root, &s(&["폐기"]), &[]));
    // 정확히 같음(exact) 목록은 이름 전체가 같을 때만
    assert!(name_excluded("Old", &[], &s(&["old"])));
    assert!(!name_excluded("Old2", &[], &s(&["old"])));
}

#[test]
fn find_files_stages() {
    let idx = idx_of(&["d\\AB-1001.pdf", "d\\CD 2001 A.pdf", "d\\EF3001_rev2.pdf", "d\\X-GH4001.pdf"]);
    assert_eq!(find("AB-1001.pdf", &idx, true), found(&["d\\AB-1001.pdf"], "완전일치"));
    assert_eq!(find("ab-1001", &idx, true).1, "이름일치");
    assert_eq!(find("CD-2001-A", &idx, true).1, "정규화일치");
    assert_eq!(find("EF3001", &idx, true).1, "앞부분일치");
    assert_eq!(find("GH4001", &idx, true).1, "부분일치");
    assert_eq!(find("AB-1001 (도면)", &idx, true).1, "이름일치·괄호제외");
    // 괄호 제외를 끄면 정규화 "ab1001도면" 이 어디에도 없다
    assert_eq!(find("AB-1001 (도면)", &idx, false), found(&[], ""));
    assert_eq!(find("  ", &idx, true), found(&[], ""));
    assert_eq!(find("Z", &idx, true), found(&[], "")); // 1글자는 부분일치 안 함
}

#[test]
fn o_variants_both_ways() {
    assert_eq!(o_variants("ABC-O000-12"), s(&["ABC-O00-12"]));
    assert_eq!(o_variants("ABC-O00-12"), s(&["ABC-O000-12"]));
    assert_eq!(o_variants("abc-o000-12"), s(&["abc-o00-12"])); // 대소문자 유지
    assert!(o_variants("ABC-O0000-12").is_empty()); // 경계: 0 이 넷
    assert!(o_variants("ABC-O001").is_empty()); // O00 뒤 숫자
    assert!(o_variants("ABC-0000-12").is_empty()); // 영문 O 없음
    assert_eq!(o_variants("XO000"), s(&["XO00"])); // 끝에 붙어도
}

#[test]
fn drop_last_alpha_rules() {
    assert_eq!(drop_last_alpha("AB-1001A"), Some("AB-1001".into()));
    assert_eq!(drop_last_alpha("AB-1001AB"), Some("AB-1001A".into())); // 한 글자만
    assert_eq!(drop_last_alpha("AB-1001-b"), Some("AB-1001-".into()));
    assert_eq!(drop_last_alpha("AB-1001"), None); // 끝 숫자
    assert_eq!(drop_last_alpha("AB-1001A(1)"), None); // 끝 괄호
    assert_eq!(drop_last_alpha("AB-1001가"), None); // 영문자 아님
    assert_eq!(drop_last_alpha("Z"), None); // 빼면 빈 값
}

#[test]
fn find_files_o_equiv() {
    let t = TAG_O_EQUIV;
    let idx = idx_of(&["d\\ABC-O00-12.pdf", "d\\QR-O000-7.pdf"]);
    // 엑셀 O000 -> 파일 O00, 엑셀 O00 -> 파일 O000 (양방향), 대소문자 무시
    assert_eq!(find("ABC-O000-12", &idx, true), found(&["d\\ABC-O00-12.pdf"], &format!("이름일치{t}")));
    assert_eq!(find("qr-o00-7", &idx, true), found(&["d\\QR-O000-7.pdf"], &format!("이름일치{t}")));
    assert_eq!(find("ABC-O000-12.PDF", &idx, true).1, format!("완전일치{t}"));
    assert_eq!(find("ABC O000 12", &idx, true).1, format!("정규화일치{t}"));
    assert_eq!(find("ABC-O000-12 (도면)", &idx, true).1, format!("이름일치·괄호제외{t}"));
    // 경계: O0000 은 O000·O00 과 같지 않다
    assert_eq!(find("ABC-O0000-12", &idx, true), found(&[], ""));
    // 옛 단계로 찾으면 동등 규칙을 쓰지 않는다(둘 다 있어도 원래 파일만)
    let idx2 = idx_of(&["d\\ABC-O00-12.pdf", "d\\ABC-O000-12.pdf"]);
    assert_eq!(find("ABC-O000-12", &idx2, true), found(&["d\\ABC-O000-12.pdf"], "이름일치"));
    assert_eq!(find("ABC-O00-12", &idx2, true), found(&["d\\ABC-O00-12.pdf"], "이름일치"));
}

#[test]
fn find_files_alpha_drop() {
    let t = TAG_ALPHA_DROP;
    let idx = idx_of(&["d\\KL-5001.pdf", "d\\KL-5002A.pdf", "d\\KL-5003B.pdf", "d\\ABC-O00-9.pdf"]);
    assert_eq!(find("KL-5001A", &idx, true), found(&["d\\KL-5001.pdf"], &format!("이름일치{t}")));
    assert_eq!(find("kl-5001b", &idx, true).1, format!("이름일치{t}"));
    assert_eq!(find("KL-5002AB", &idx, true), found(&["d\\KL-5002A.pdf"], &format!("이름일치{t}")));
    assert_eq!(find("KL-5001 A", &idx, true).1, format!("이름일치{t}")); // 공백 뒤 한 글자
    // 두 글자는 빼지 않는다: KL-5001AB -> KL-5001A 로만 재검색 -> 없음
    assert_eq!(find("KL-5001AB", &idx, true), found(&[], ""));
    // 끝이 숫자·괄호면 미적용
    assert_eq!(find("KL-50011", &idx, true), found(&[], ""));
    assert_eq!(find("KL-5001A(1)", &idx, false), found(&[], ""));
    // 괄호 제외(옛 단계)로 찾으면 그걸로 끝 — 조항 2 표시 없음
    assert_eq!(find("KL-5002A (도면)", &idx, true).1, "이름일치·괄호제외");
    // 옛 단계로 찾으면 조항 2 미적용: KL-5003B 는 그대로 찾는다
    assert_eq!(find("KL-5003B", &idx, true), found(&["d\\KL-5003B.pdf"], "이름일치"));
    // 앞부분일치로 찾히면 조항 2 로 가지 않는다(KL-5002 -> KL-5002A 앞부분)
    assert_eq!(find("KL-5002", &idx, true).1, "앞부분일치");
    // 조항 2 뒤 조항 1 까지
    assert_eq!(find("ABC-O000-9C", &idx, true), found(&["d\\ABC-O00-9.pdf"], &format!("이름일치{TAG_O_EQUIV}{t}")));
}

#[test]
fn match_notes_texts() {
    assert!(match_notes("이름일치").is_empty());
    assert_eq!(match_notes(&format!("이름일치{TAG_ALPHA_DROP}")), s(&["끝 알파벳 제외로 찾음"]));
    assert_eq!(match_notes(&format!("완전일치{TAG_O_EQUIV}{TAG_ALPHA_DROP}")), s(&[NOTE_O_EQUIV, NOTE_ALPHA_DROP]));
}

#[test]
fn copy_one_actions() {
    let e = Env::new();
    let src = touch(&e.base.join("s/A.pdf"), b"new-content");
    let dest = e.base.join("d");
    std::fs::create_dir_all(&dest).unwrap();
    let d = p(&dest);
    assert_eq!(copy_one(&src, &d, "keep_first"), ("복사완료".to_string(), true));
    assert_eq!(copy_one(&src, &d, "keep_first"), ("이미 있음".to_string(), true));
    touch(&dest.join("A.pdf"), b"other"); // 동명 다른 파일
    assert_eq!(copy_one(&src, &d, "keep_first"), ("동명이 파일 - 최초본 유지".to_string(), true));
    assert_eq!(copy_one(&src, &d, "rename"), ("복사완료 → A(1).pdf".to_string(), true));
    assert_eq!(copy_one(&src, &d, "overwrite"), ("덮어씀".to_string(), true));
    assert_eq!(std::fs::read(dest.join("A.pdf")).unwrap(), b"new-content");
    assert_eq!(unique_path(&d, "A.pdf"), p(&dest.join("A(2).pdf")));
    let (msg, ok) = copy_one(&p(&e.base.join("없음.pdf")), &d, "keep_first");
    assert!(!ok);
    assert!(msg.starts_with("복사실패("), "{msg}");
}

#[test]
fn same_size_and_second_still_obeys_collision_action() {
    let e = Env::new();
    let src = touch(&e.base.join("source/A.pdf"), b"NEW!");
    let dest_dir = e.base.join("dest");
    let dst = touch(&dest_dir.join("A.pdf"), b"OLD!");
    set_mtime(Path::new(&src), at(100.1));
    set_mtime(Path::new(&dst), at(100.9));
    assert!(!same_file(Path::new(&src), Path::new(&dst)));
    let dd = p(&dest_dir);
    assert_eq!(copy_one(&src, &dd, "keep_first"), ("동명이 파일 - 최초본 유지".to_string(), true));
    assert_eq!(std::fs::read(&dst).unwrap(), b"OLD!");
    assert_eq!(copy_one(&src, &dd, "rename"), ("복사완료 → A(1).pdf".to_string(), true));
    assert_eq!(std::fs::read(dest_dir.join("A(1).pdf")).unwrap(), b"NEW!");
    assert_eq!(copy_one(&src, &dd, "overwrite"), ("덮어씀".to_string(), true));
    assert_eq!(std::fs::read(&dst).unwrap(), b"NEW!");
    assert!(same_file(Path::new(&src), Path::new(&dst)));
    assert_eq!(copy_one(&src, &dd, "overwrite"), ("이미 있음".to_string(), true));
}

#[test]
fn copy_matched_messages() {
    let e = Env::new();
    let a = touch(&e.base.join("1/A.pdf"), b"x");
    let b = touch(&e.base.join("2/B.pdf"), b"x");
    let out = e.base.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let o = p(&out);
    let mut cfg = process_cfg(&json!({"copy_all": false, "dup_action": "keep_first"}));
    let ex: HashSet<String> = [a.clone()].into();
    assert_eq!(copy_matched(std::slice::from_ref(&a), &o, &cfg, &ex), ("제외폴더 - 복사안함 (1건)".to_string(), CopyCode::Excluded));
    assert_eq!(copy_matched(&[a.clone(), b.clone()], &o, &cfg, &HashSet::new()), ("복사완료 / (중복 2건 중 1건만 복사)".to_string(), CopyCode::Ok));
    assert_eq!(copy_matched(std::slice::from_ref(&a), &o, &cfg, &HashSet::new()), ("이미 있음".to_string(), CopyCode::Skip));
    cfg.copy_all = true;
    assert_eq!(copy_matched(&[a, b], &o, &cfg, &ex), ("복사완료 / (제외폴더 1건 뺌)".to_string(), CopyCode::Ok));
}

// ═══════════════════════════════════════════════════════════════════════
//  cfg 만들기
// ═══════════════════════════════════════════════════════════════════════
#[test]
fn process_cfg_from_defaults() {
    let cfg = process_cfg(&crate::settings::defaults()["drawing_path"]);
    assert_eq!(cfg.not_found, NOT_FOUND_TEXT);
    assert_eq!(cfg.header_text, "도면번호");
    assert_eq!(cfg.dup_action, "keep_first");
    assert_eq!(cfg.excl_mode, "search");
    assert_eq!(cfg.path_type, "file");
}

#[test]
fn process_cfg_fallbacks_and_labels() {
    let cfg = process_cfg(&json!({"excel": " \"x.xlsx\" ", "header_text": "", "write_col": "", "copy_dir": "", "dup_action": "이름(1) 로 둘 다 보관", "excl_mode": "모름", "path_type": "폴더 경로"}));
    assert_eq!(cfg.excel, "x.xlsx");
    assert_eq!((cfg.header_text.as_str(), cfg.write_col.as_str(), cfg.copy_dir.as_str()), ("도면번호", "K", "도면파일"));
    assert_eq!((cfg.dup_action.as_str(), cfg.excl_mode.as_str(), cfg.path_type.as_str()), ("rename", "search", "folder"));
    assert_eq!(label_of(&DUP_LABELS, "overwrite"), "나중 파일로 덮어쓰기");
    assert_eq!(label_of(&EXCL_LABELS, "???"), "검색에서 제외 (권장)");
}

#[test]
fn distribute_cfg_fixups() {
    let d = crate::settings::defaults();
    let mut dp = d["drawing_path"].clone();
    dp["excel"] = json!("x/목록.xlsx");
    dp["source_col"] = json!("");
    dp["write_col"] = json!("M");
    let cfg = distribute_cfg(&dp, &d["classify"], None, None, None);
    assert_eq!(cfg.work_dir, os("x/도면파일"));
    assert_eq!((cfg.source_col.as_str(), cfg.class_col.as_str(), cfg.path_col.as_str()), ("E", "I", "M"));
    assert_eq!(cfg.dup_action, "overwrite");
    assert_eq!(cfg.date_dir, chrono::Local::now().format("%m%d").to_string());
    assert!(!cfg.work_recursive);
    let mut cl = d["classify"].clone();
    cl["work_dir"] = json!("w/x/");
    cl["path_col"] = json!("P");
    let cfg2 = distribute_cfg(&dp, &cl, Some(""), Some("keep_first"), None);
    // 드라이브 글자가 없어도 윈도 경로 규칙(`os.path.normpath` 가 윈도에서 내는 값)으로 정리한다
    assert_eq!(cfg2.work_dir, "w\\x");
    assert_eq!((cfg2.path_col.as_str(), cfg2.date_dir.as_str(), cfg2.dup_action.as_str()), ("P", "", "keep_first"));
}

#[test]
fn class_map_of_normalizes_and_drops_blank() {
    let m = class_map_of(&json!({"class_map": {"가분류": "Z:/분류/가/", "빈값": "  "}}));
    assert_eq!(m, vec![("가분류".to_string(), "Z:\\분류\\가".to_string())]);
}

// ═══════════════════════════════════════════════════════════════════════
//  process — 찾기 → 경로 기록 → 복사
// ═══════════════════════════════════════════════════════════════════════
struct ProcFx {
    e: Env,
    search: PathBuf,
    xlsx: PathBuf,
    files: BTreeMap<&'static str, String>,
    rows: BTreeMap<&'static str, u32>,
}

const KEYS: [Option<&str>; 9] = [Some("AB-1001"), Some("AB-1002"), Some("AB-1003"), Some("CD-2001-A"), Some("EF3001"), Some("GH4001"), Some("AB-1001 (도면)"), None, Some("ZZ-9999")];

impl ProcFx {
    fn new(extra_cells: &[(u32, u16, &str)], notes: &[(u32, u16, &str)]) -> ProcFx {
        let e = Env::new();
        let search = e.base.join("검색");
        let rel = [
            ("ab1001", "기계/AB-1001.pdf"),
            ("ab1002d", "기계/AB-1002.dwg"),
            ("ab1002p", "전기/AB-1002.pdf"),
            ("ab1003", "기계/폐기/AB-1003.pdf"),
            ("cd2001", "기계/CD 2001 A.pdf"),
            ("ef3001", "전기/EF3001_rev2.pdf"),
            ("gh4001", "전기/X-GH4001.pdf"),
            ("txt", "기계/ZZ-9999.txt"),
        ];
        let files: BTreeMap<&'static str, String> = rel.iter().map(|(k, r)| (*k, touch(&search.join(r), b"x"))).collect();
        let xlsx = e.base.join("목록/도면목록.xlsx");
        let mut cells: Vec<(u32, u16, &str)> = vec![(1, 1, "가짜 발주 목록"), (3, 5, "도면번호")];
        let mut rows = BTreeMap::new();
        for (i, k) in KEYS.iter().enumerate() {
            if let Some(k) = k {
                cells.push((i as u32 + 4, 5, *k));
                rows.insert(*k, i as u32 + 4);
            }
        }
        cells.extend_from_slice(extra_cells);
        make_book(&xlsx, &cells, notes);
        ProcFx { e, search, xlsx, files, rows }
    }

    fn sec(&self, over: Value) -> Value {
        section({
            let mut o = json!({"excel": p(&self.xlsx), "dirs": [p(&self.search)]});
            for (k, v) in over.as_object().unwrap() {
                o[k] = v.clone();
            }
            o
        })
    }

    fn dir(&self) -> PathBuf {
        self.xlsx.parent().unwrap().to_path_buf()
    }
}

#[test]
fn process_end_to_end() {
    let fx = ProcFx::new(&[], &[]);
    let mut logs: Vec<String> = Vec::new();
    let mut prog: Vec<(usize, usize)> = Vec::new();
    let stop = Arc::new(AtomicBool::new(false));
    let res = process::process(&process_cfg(&fx.sec(json!({}))), &mut |m| logs.push(m.to_string()), &stop, &mut |i, n| prog.push((i, n)), &fx.e.inv()).unwrap();
    let out = p(&fx.dir().join("도면목록_경로추가.xlsx"));
    assert_eq!(res.out, out);
    assert_eq!(res.copy_dir, p(&fx.dir().join("도면파일")));
    assert_eq!((res.ok, res.multi, res.miss), (5, 1, 2));
    assert_eq!((res.cp_ok, res.cp_skip, res.cp_excl, res.cp_fail), (5, 1, 0, 0));
    assert_eq!(*prog.last().unwrap(), (8, 8)); // 빈 행은 처리할 묶음 수에서 뺀다

    let b = Book::open(&out);
    let (k, l, m) = (11, 12, 13);
    assert_eq!(b.v(3, k), sv("파일 위치"));
    assert_eq!(b.v(3, l), sv("경로1"));
    assert_eq!(b.v(3, m), sv("복사 여부"));
    assert_eq!((res.step_cols, res.rows_added), (1, 0));
    let r = &fx.rows;
    let f = &fx.files;
    assert_eq!(b.v(r["AB-1001"], k), Some(f["ab1001"].clone()));
    assert_eq!(b.link(r["AB-1001"], k), Some(f["ab1001"].clone()));
    assert_eq!(b.v(r["AB-1001"], l), sv("기계"));
    assert_eq!(b.v(r["AB-1001"], m), sv("복사완료"));
    let multi = b.v(r["AB-1002"], k).unwrap();
    // 받아 둔 원본 하나만 경로에 기록 — 같은 이름이 둘이면 폴더를 읽은 순서가 앞선 쪽(윈도 NTFS 는 가나다 순이라 원본 시험은 기계 폴더 쪽으로 못 박았다.
    // 리눅스 파일 시스템은 순서가 정해져 있지 않아 직접 검색 색인이 내는 첫 후보와 맞춘다)
    let want = build_direct_index(&IndexCfg::from_process(&process_cfg(&fx.sec(json!({})))), &mut |_| {}, None, None).unwrap().0;
    let first = find("AB-1002", &want, true).0[0].clone();
    assert!(first == f["ab1002d"] || first == f["ab1002p"]);
    assert_eq!(multi, first);
    assert!(b.v(r["AB-1002"], m).unwrap().contains(&format!("(중복 2건 중 1건만 복사 — {})", p(&fx.search))), "{:?}", b.v(r["AB-1002"], m));
    assert_eq!(b.v(r["AB-1003"], k), sv("※ 파일 없음")); // 폐기 폴더 검색 제외
    assert_eq!(b.v(r["AB-1003"], m), sv("파일 없음"));
    assert_eq!(b.v(r["CD-2001-A"], k), Some(f["cd2001"].clone()));
    assert_eq!(b.v(r["EF3001"], k), Some(f["ef3001"].clone()));
    assert_eq!(b.v(r["GH4001"], k), Some(f["gh4001"].clone()));
    assert_eq!(b.v(r["AB-1001 (도면)"], m), sv("이미 있음"));
    assert_eq!(b.v(r["ZZ-9999"], k), sv("※ 파일 없음")); // .txt 는 확장자 제외
    assert_eq!(Book::open(&p(&fx.xlsx)).v(4, k), None); // 원본 그대로

    let mut copied: Vec<String> = std::fs::read_dir(&res.copy_dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    copied.sort();
    let mut want = s(&["AB-1001.pdf", "CD 2001 A.pdf", "EF3001_rev2.pdf", "X-GH4001.pdf", &basename(&multi)]);
    want.sort();
    assert_eq!(copied, want);
    let joined = logs.join("\n");
    assert!(joined.contains("이름일치·괄호제외"), "{joined}");
    assert!(joined.contains("[제외] '폐기' 폴더 1개 건너뜀"), "{joined}");
}

#[test]
fn exclude_copy_mode_folder_path_overwrite() {
    let fx = ProcFx::new(&[], &[]);
    let res = fx.e.run_quiet(&fx.sec(json!({"excl_mode": "copy", "path_type": "folder", "overwrite_excel": true, "hyperlink": false, "status_col": "M", "copy_dir": "복사본"}))).unwrap();
    assert_eq!(res.out, p(&fx.xlsx));
    assert_eq!(res.cp_excl, 1);
    let b = Book::open(&p(&fx.xlsx));
    let r = &fx.rows;
    assert_eq!(b.v(3, 11), sv("폴더 위치"));
    assert_eq!(b.v(3, 12), sv("경로1"));
    assert_eq!(b.v(r["AB-1003"], 11), None); // 복사 제외 원본은 경로·단계 모두 비움
    assert_eq!(b.v(r["AB-1003"], 12), None);
    assert_eq!(b.v(3, 14), sv("복사 여부")); // 지정한 M열도 단계 열 하나만큼 이동
    assert_eq!(b.v(r["AB-1003"], 14), sv("제외폴더 - 복사안함 (1건)"));
    assert_eq!(b.link(r["AB-1001"], 11), None);
    assert!(!Path::new(&res.copy_dir).join("AB-1003.pdf").exists());
}

#[test]
fn header_search_without_source_col_and_no_copy() {
    let fx = ProcFx::new(&[], &[]);
    let res = fx.e.run_quiet(&fx.sec(json!({"source_col": "", "do_copy": false}))).unwrap();
    assert_eq!(res.copy_dir, "");
    assert_eq!(res.ok + res.multi, 6);
    assert!(!fx.dir().join("도면파일").is_dir());
}

#[test]
fn skip_if_filled() {
    let fx = ProcFx::new(&[(4, 11, "이미 적음")], &[]);
    let res = fx.e.run_quiet(&fx.sec(json!({"skip_if_filled": true, "do_copy": false}))).unwrap();
    assert_eq!(Book::open(&res.out).v(fx.rows["AB-1001"], 11), sv("이미 적음"));
}

#[test]
fn errors_and_stop() {
    let fx = ProcFx::new(&[], &[]);
    let err = |over: Value| fx.e.run_quiet(&fx.sec(over)).unwrap_err();
    assert!(err(json!({"excel": p(&fx.e.base.join("없음.xlsx"))})).contains("엑셀 파일이 없습니다"));
    assert!(err(json!({"dirs": []})).contains("검색할 폴더"));
    assert!(err(json!({"exts": ".step"})).contains("검색된 파일이 없습니다"));
    // 색인 전에 멈추면 색인이 비어 있다
    let stop = Arc::new(AtomicBool::new(true));
    let e = process::process(&process_cfg(&fx.sec(json!({}))), &mut |_| {}, &stop, &mut |_, _| {}, &fx.e.inv()).unwrap_err();
    assert!(e.contains("검색된 파일이 없습니다"), "{e}");
}

#[test]
fn non_recursive() {
    let fx = ProcFx::new(&[], &[]);
    touch(&fx.search.join("AB-1001.pdf"), b"x");
    let res = fx.e.run_quiet(&fx.sec(json!({"recursive": false, "do_copy": false}))).unwrap();
    assert_eq!(res.ok + res.multi, 2); // AB-1001 두 행만
}

#[test]
fn user_rules_display() {
    // 조항 1·2 로 찾은 행: 로그 표시·복사여부 열 문구·경로 칸 메모·결과 수
    let fx = ProcFx::new(
        &[(13, 5, "KL-5001A"), (14, 5, "MN-O000-3"), (15, 5, "KL-5009A")],
        &[(4, 11, &format!("{NOTE_PREFIX}지난 실행")), (12, 11, "사용자 메모")],
    );
    touch(&fx.search.join("기계/KL-5001.pdf"), b"x");
    touch(&fx.search.join("기계/MN-O00-3.pdf"), b"x");
    let mut logs: Vec<String> = Vec::new();
    let res = fx.e.run(&fx.sec(json!({})), &mut logs).unwrap();
    assert_eq!((res.o_equiv, res.alpha_drop), (1, 1));
    assert_eq!((res.ok, res.multi, res.miss), (7, 1, 3));
    let out = Book::open(&res.out);
    assert_eq!(out.v(13, 11), Some(p(&fx.search.join("기계/KL-5001.pdf"))));
    assert_eq!(out.v(3, 12), sv("경로1"));
    assert_eq!(out.v(3, 13), sv("복사 여부"));
    assert_eq!(out.v(13, 13), sv("복사완료 / 끝 알파벳 제외로 찾음"));
    assert_eq!(out.note(13, 11), Some(format!("{NOTE_PREFIX}{NOTE_ALPHA_DROP}")));
    assert_eq!(out.v(14, 13), Some(format!("복사완료 / {NOTE_O_EQUIV}")));
    assert_eq!(out.v(15, 11), sv("※ 파일 없음"));
    assert_eq!(out.note(15, 11), None);
    assert_eq!(out.note(4, 11), None); // 옛 단계 -> 우리 메모 지움
    assert_eq!(out.note(12, 11), sv("사용자 메모"));
    let joined = logs.join("\n");
    assert!(joined.contains(&format!("{:<22} → 이름일치{TAG_ALPHA_DROP}", "KL-5001A")), "{joined}");
    assert!(joined.contains(&format!("→ 이름일치{TAG_O_EQUIV}")), "{joined}");
}

// ═══════════════════════════════════════════════════════════════════════
//  같은 도면이 여러 검색 폴더에 있을 때 — 목록 위쪽 폴더 우선, 결과 문구에 검색 폴더 [사용자 2026-11-13]
// ═══════════════════════════════════════════════════════════════════════
const STAGES: [(&str, &str, &str); 5] = [("E-1.dwg", "E-1.dwg", "완전일치"), ("S-1", "S-1.dwg", "이름일치"), ("N 1", "N-1.dwg", "정규화일치"), ("P-1", "P-1_rev.dwg", "앞부분일치"), ("Q-1", "X-Q-1.dwg", "부분일치")];

struct PrioFx {
    e: Env,
    tree: PathBuf,
    r1: PathBuf,
    r2: PathBuf,
    n: std::cell::Cell<u32>,
}

impl PrioFx {
    fn new() -> PrioFx {
        let e = Env::new();
        let tree = e.base.join("검색");
        PrioFx { r1: tree.join("앞"), r2: tree.join("뒤"), tree, e, n: std::cell::Cell::new(0) }
    }

    fn put(&self, root: &Path, rel: &str) -> String {
        touch(&root.join(rel), p(root).as_bytes())
    }

    fn put_data(&self, root: &Path, rel: &str, data: &[u8]) -> String {
        touch(&root.join(rel), data)
    }

    fn cfg(&self, dirs: &[&Path], over: Value) -> ProcessCfg {
        let mut sec = json!({"dirs": dirs.iter().map(|d| p(d)).collect::<Vec<_>>(), "exts": "dwg", "excl_kws": "", "copy_all": false});
        for (k, v) in over.as_object().unwrap() {
            sec[k] = v.clone();
        }
        process_cfg(&sec)
    }

    fn direct(&self, cfg: &ProcessCfg) -> (FileIndex, HashSet<String>) {
        build_direct_index(&IndexCfg::from_process(cfg), &mut |_| {}, None, None).unwrap()
    }

    /// 찾아서 새 빈 폴더에 복사 — (결과 문구, 받아 둔 원본, 매칭 방식, 복사본 내용)
    fn copy(&self, key: &str, find: &mut dyn FnMut(&str) -> (Vec<String>, String), excluded: &HashSet<String>, cfg: &ProcessCfg) -> (String, Vec<String>, String, Vec<u8>) {
        let (paths, how) = find(key);
        self.n.set(self.n.get() + 1);
        let dest = self.e.base.join(format!("out{}", self.n.get()));
        std::fs::create_dir_all(&dest).unwrap();
        let (msg, _code, got) = copy_each(&paths, &p(&dest), cfg, excluded);
        let data = std::fs::read(dest.join(basename(&got[0]))).unwrap();
        (msg, got, how, data)
    }

    fn all_stages(&self) {
        for (_k, name, _st) in STAGES {
            for root in [&self.r1, &self.r2] {
                self.put(root, &format!("하위/{name}"));
            }
        }
    }

    /// 순서를 뒤집으면 복사 원본이 바뀐다(단계마다)
    fn check_order(&self, build: &mut dyn FnMut(&ProcessCfg) -> CopyOrDirect) {
        for order in [[&self.r1, &self.r2], [&self.r2, &self.r1]] {
            let cfg = self.cfg(&[order[0], order[1]], json!({}));
            let mut b = build(&cfg);
            for (key, _name, stage) in STAGES {
                let ex = b.excluded();
                let (msg, got, how, data) = self.copy(key, &mut |k| b.find(k), &ex, &cfg);
                assert_eq!(how, stage);
                assert!(got[0].starts_with(&format!("{}{}", p(order[0]), std::path::MAIN_SEPARATOR)), "{} / {}", got[0], p(order[0]));
                assert_eq!(data, p(order[0]).as_bytes());
                assert!(msg.ends_with(&format!("(중복 2건 중 1건만 복사 — {})", p(order[0]))), "{msg}");
            }
        }
    }
}

enum CopyOrDirect {
    Direct(Box<(FileIndex, HashSet<String>)>),
    Shared(Box<CopyIndex>),
}

impl CopyOrDirect {
    fn excluded(&self) -> HashSet<String> {
        match self {
            CopyOrDirect::Direct(d) => d.1.clone(),
            CopyOrDirect::Shared(c) => c.excluded.clone(),
        }
    }

    fn find(&mut self, key: &str) -> (Vec<String>, String) {
        match self {
            CopyOrDirect::Direct(d) => find(key, &d.0, true),
            CopyOrDirect::Shared(c) => c.find_files(key, true, None, &mut |_| {}),
        }
    }
}

#[test]
fn regression_dup_note_names_search_folder() {
    let fx = PrioFx::new();
    let a = fx.put(&fx.r1, "A-1.dwg");
    let b = fx.put(&fx.r2, "x/A-1.dwg");
    let dest = fx.e.base.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    // 목록 글자(역슬래시)로 적는다
    let cfg = process_cfg(&json!({"copy_all": false, "dup_action": "keep_first", "dirs": [p(&fx.r2).replace('\\', "/"), p(&fx.r1)]}));
    let (msg, code, got) = copy_each(&[b.clone(), a], &p(&dest), &cfg, &HashSet::new());
    assert_eq!((msg, code, got), (format!("복사완료 / (중복 2건 중 1건만 복사 — {})", p(&fx.r2)), CopyCode::Ok, vec![b]));
}

#[test]
fn regression_process_excel_and_log_same_note() {
    let fx = PrioFx::new();
    fx.put(&fx.r1, "A-1.dwg");
    fx.put(&fx.r2, "A-1.dwg");
    let xlsx = fx.e.base.join("목록.xlsx");
    make_book(&xlsx, &[(1, 5, "도면번호"), (2, 5, "A-1")], &[]);
    let sec = section(json!({"excel": p(&xlsx), "dirs": [p(&fx.r2), p(&fx.r1)], "exts": "dwg"}));
    let mut logs: Vec<String> = Vec::new();
    let res = fx.e.run(&sec, &mut logs).unwrap();
    let note = format!("복사완료 / (중복 2건 중 1건만 복사 — {})", p(&fx.r2));
    let b = Book::open(&res.out);
    let row: Vec<Option<String>> = (1..=b.ws.max_column()).map(|c| b.v(2, c)).collect();
    assert!(row.contains(&Some(note.clone())), "{row:?}");
    assert!(row.contains(&Some(p(&fx.r2.join("A-1.dwg")))), "{row:?}");
    assert!(logs.iter().any(|l| l.ends_with(&format!("|  {note}"))), "{logs:?}");
}

#[test]
fn edge_single_search_folder_names_it() {
    let fx = PrioFx::new();
    fx.put(&fx.r1, "가/A-1.dwg");
    fx.put(&fx.r1, "나/A-1.dwg");
    let cfg = fx.cfg(&[&fx.r1], json!({}));
    let (idx, excl) = fx.direct(&cfg);
    let (msg, got, _how, _d) = fx.copy("A-1", &mut |k| find(k, &idx, true), &excl, &cfg);
    assert_eq!(msg, format!("복사완료 / (중복 2건 중 1건만 복사 — {})", p(&fx.r1)));
    assert_eq!(got, find("A-1", &idx, true).0[..1].to_vec());
}

#[test]
fn edge_copy_all_has_no_folder_note() {
    let fx = PrioFx::new();
    fx.put_data(&fx.r1, "A-1.dwg", b"1");
    fx.put_data(&fx.r2, "A-1.dwg", b"2");
    let cfg = fx.cfg(&[&fx.r1, &fx.r2], json!({"copy_all": true, "dup_action": "rename"}));
    let (idx, excl) = fx.direct(&cfg);
    let (msg, got, _how, _d) = fx.copy("A-1", &mut |k| find(k, &idx, true), &excl, &cfg);
    assert_eq!(msg, "복사완료 / 복사완료 → A-1(1).dwg");
    assert_eq!(got.len(), 2);
}

#[test]
fn edge_excluded_front_folder_falls_to_next() {
    let fx = PrioFx::new();
    fx.put(&fx.r1, "old/A-1.dwg");
    fx.put(&fx.r2, "A-1.dwg");
    let r3 = fx.tree.join("셋째");
    fx.put(&r3, "A-1.dwg");
    let cfg = fx.cfg(&[&fx.r1, &fx.r2, &r3], json!({"excl_kws": "old", "excl_mode": "copy"}));
    let (idx, excl) = fx.direct(&cfg);
    let (msg, got, _how, data) = fx.copy("A-1", &mut |k| find(k, &idx, true), &excl, &cfg);
    assert_eq!(msg, format!("복사완료 / (제외폴더 1건 뺌) / (중복 2건 중 1건만 복사 — {})", p(&fx.r2)));
    assert_eq!((got, data), (vec![p(&fx.r2.join("A-1.dwg"))], p(&fx.r2).into_bytes()));
}

#[test]
fn edge_duplicates_inside_one_folder_keep_walk_order() {
    let fx = PrioFx::new();
    fx.put(&fx.r2, "가/A-1.dwg");
    fx.put(&fx.r2, "나/A-1.dwg");
    let cfg = fx.cfg(&[&fx.r1, &fx.r2], json!({})); // 앞 폴더에는 없음
    let (idx, excl) = fx.direct(&cfg);
    let (msg, got, _how, _d) = fx.copy("A-1", &mut |k| find(k, &idx, true), &excl, &cfg);
    assert_eq!(msg, format!("복사완료 / (중복 2건 중 1건만 복사 — {})", p(&fx.r2)));
    assert_eq!(got, find("A-1", &idx, true).0[..1].to_vec()); // 같은 폴더 안 순서는 열거 순서 그대로
}

#[test]
fn edge_nested_search_folders_name_upper_one() {
    let fx = PrioFx::new();
    let inner = fx.r1.join("B");
    fx.put(&inner, "X.dwg");
    for order in [[&fx.r1, &inner], [&inner, &fx.r1]] {
        let cfg = fx.cfg(&[order[0], order[1]], json!({}));
        let (idx, excl) = fx.direct(&cfg);
        let (msg, got, _how, _d) = fx.copy("X", &mut |k| find(k, &idx, true), &excl, &cfg);
        assert_eq!(msg, format!("복사완료 / (중복 2건 중 1건만 복사 — {})", p(order[0])));
        // 경로 단계 열은 그대로 가장 안쪽 검색 폴더 기준
        assert!(path_steps(&got[0], &[p(order[0]), p(order[1])], false).is_empty());
    }
}

#[test]
fn golden_direct_index_follows_folder_order() {
    let fx = PrioFx::new();
    fx.all_stages();
    fx.check_order(&mut |cfg| {
        let (i, e) = fx.direct(cfg);
        CopyOrDirect::Direct(Box::new((i, e)))
    });
}

fn shared_fx() -> PrioFx {
    let fx = PrioFx::new();
    let settings = fx.e.base.join("settings.json");
    let rules = rules_from_value(&json!({"exclude_classes": [], "exclude_keywords": []}));
    save_rules(&rules, Some(&settings)).unwrap();
    fx.all_stages();
    fx
}

fn scan_reversed(fx: &PrioFx) {
    let rules = rules_from_value(&json!({"exclude_classes": [], "exclude_keywords": []}));
    // 공유 색인은 뒤집힌 순서로 만든다
    ds::scan(&[p(&fx.r2), p(&fx.r1)], &rules, None, None, None, &|_: &str| (true, String::new()), true, Some(&fx.e.base.join("index.json"))).unwrap();
}

#[test]
fn golden_shared_index_follows_folder_order() {
    let fx = shared_fx();
    scan_reversed(&fx);
    fx.check_order(&mut |cfg| {
        let ci = CopyIndex::build(&IndexCfg::from_process(cfg), &mut |_| {}, Some(Arc::new(AtomicBool::new(false))), &fx.e.inv()).unwrap();
        assert_eq!(ci.inventory.read, 0, "공유 색인 재사용");
        CopyOrDirect::Shared(Box::new(ci))
    });
}

#[test]
fn golden_legacy_shared_index_follows_folder_order() {
    let fx = shared_fx();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    for d in [fx.tree.clone(), fx.r1.clone(), fx.r2.clone(), fx.r1.join("하위"), fx.r2.join("하위")] {
        set_mtime(&d, old);
    }
    scan_reversed(&fx);
    // 옛 DWG 목록만 있는 색인(중복 순서는 다시 확인)
    let ip = fx.e.base.join("index.json");
    let mut raw: Value = serde_json::from_slice(&std::fs::read(&ip).unwrap()).unwrap();
    raw.as_object_mut().unwrap().shift_remove(crate::tools::drawing_index::inventory::KEY);
    std::fs::write(&ip, serde_json::to_string(&raw).unwrap()).unwrap();
    fx.check_order(&mut |cfg| {
        let ci = CopyIndex::build(&IndexCfg::from_process(cfg), &mut |_| {}, Some(Arc::new(AtomicBool::new(false))), &fx.e.inv()).unwrap();
        assert!(ci.inventory.legacy && ci.inventory.reused > 0);
        CopyOrDirect::Shared(Box::new(ci))
    });
}

// ═══════════════════════════════════════════════════════════════════════
//  distribute
// ═══════════════════════════════════════════════════════════════════════
fn dist_cfg(excel: &Path, work: &Path) -> DistributeCfg {
    DistributeCfg {
        excel: p(excel),
        work_dir: p(work),
        source_col: "E".into(),
        class_col: "I".into(),
        path_col: String::new(),
        result_col: String::new(),
        header_text: "도면번호".into(),
        strip_paren: true,
        dup_action: "keep_first".into(),
        overwrite_excel: false,
        date_dir: String::new(),
        work_recursive: false,
        class_excl_kws: String::new(),
    }
}

fn distribute(e: &Env, cfg: &DistributeCfg, mapping: &[(String, String)], logs: &mut Vec<String>) -> Result<DistributeResult, String> {
    let stop = Arc::new(AtomicBool::new(false));
    process::distribute(cfg, mapping, &mut |m| logs.push(m.to_string()), &stop, &mut |_, _| {}, &e.inv())
}

fn map_of(pairs: &[(&str, &Path)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), p(v))).collect()
}

#[test]
fn selftest0_made_dirs() {
    let e = Env::new();
    let work = e.base.join("작업");
    touch(&work.join("DWG-001.pdf"), b"x");
    let out_a = e.base.join("A그룹_폴더");
    let out_b = e.base.join("B그룹_폴더"); // 이 분류는 작업 폴더에 파일이 없다
    let xlsx = e.base.join("in.xlsx");
    make_book(&xlsx, &[(1, 5, "도면번호"), (1, 9, "분류"), (2, 5, "DWG-001"), (2, 9, "A그룹"), (3, 5, "DWG-002"), (3, 9, "B그룹")], &[]);
    let res = distribute(&e, &dist_cfg(&xlsx, &work), &map_of(&[("A그룹", &out_a), ("B그룹", &out_b)]), &mut Vec::new()).unwrap();
    assert_eq!(res.made_dirs, vec![p(&out_a)]);
    assert_eq!(res.folders, res.made_dirs.len());
    assert!(!out_b.is_dir());
    assert!(out_a.join("DWG-001.pdf").is_file());
    assert_eq!(res.out, p(&e.base.join("in_분류완료.xlsx")));
}

#[test]
fn distribute_full() {
    let e = Env::new();
    let td = &e.base;
    let work = td.join("목록/도면파일");
    for n in ["AB-1001.pdf", "CD 2001 A.pdf", "경로열파일.pdf", "하위/EF-1.pdf"] {
        touch(&work.join(n), b"x"); // 작업 폴더는 하위 안 봄
    }
    let xlsx = td.join("목록/목록_경로추가.xlsx");
    let rows: [(&str, Option<&str>, Option<&str>); 6] = [
        ("AB-1001", Some("가공"), Some("Z:\\가짜\\AB-1001.pdf")),
        ("CD-2001-A", Some("가공"), Some("※ 파일 없음")), // 경로 열 무시 -> 번호 매칭
        ("XX-0001", Some("구매"), Some("Z:\\가짜\\경로열파일.pdf")), // 경로 열의 파일명 우선
        ("EF-1", Some("구매"), None),
        ("GG-1", Some("미지정분류"), None),
        ("HH-1", None, None),
    ];
    let mut cells: Vec<(u32, u16, &str)> = vec![(1, 1, "제목"), (2, 5, "도면번호"), (2, 9, "분류명칭"), (2, 11, "파일 위치")];
    for (i, (k, c, pth)) in rows.iter().enumerate() {
        let r = i as u32 + 3;
        cells.push((r, 5, k));
        if let Some(c) = c {
            cells.push((r, 9, c));
        }
        if let Some(pth) = pth {
            cells.push((r, 11, pth));
        }
    }
    make_book(&xlsx, &cells, &[]);

    let d = crate::settings::defaults();
    let mut sec = d["drawing_path"].clone();
    sec["excel"] = json!(p(&xlsx));
    let cfg = distribute_cfg(&sec, &d["classify"], Some("09/28"), None, None);
    let mapping = class_map_of(&json!({"class_map": {"가공": p(&td.join("배포/가공")), "구매": p(&td.join("배포/구매"))}}));
    let classes: BTreeMap<String, u32> = process::read_classes(&cfg).unwrap().into_iter().collect();
    assert_eq!(classes, BTreeMap::from([("가공".to_string(), 2), ("구매".to_string(), 2), ("미지정분류".to_string(), 1)]));

    let mut logs = Vec::new();
    let res = distribute(&e, &cfg, &mapping, &mut logs).unwrap();
    assert_eq!(res.out, p(&xlsx).replace("_경로추가.xlsx", "_경로추가_분류완료.xlsx"));
    assert_eq!((res.ok, res.skip, res.fail, res.nomap, res.nofile, res.noclass), (3, 0, 0, 1, 1, 1));
    let (ga, gu) = (td.join("배포/가공/0928"), td.join("배포/구매/0928"));
    assert_eq!(res.made_dirs, vec![p(&ga), p(&gu)]);
    let ls = |d: &Path| {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    };
    assert_eq!(ls(&ga), s(&["AB-1001.pdf", "CD 2001 A.pdf"]));
    assert_eq!(ls(&gu), s(&["경로열파일.pdf"]));

    let b = Book::open(&res.out);
    let m = 13; // 경로열 K + 2
    assert_eq!(b.v(2, m), sv("분류 복사"));
    assert_eq!(b.v(3, m), sv("복사완료 → 가공\\0928"));
    assert_eq!(b.v(6, m), sv("작업 파일 없음"));
    assert_eq!(b.v(7, m), sv("폴더 미지정"));
    assert_eq!(b.v(8, m), sv("분류 없음"));

    // 다시 돌리면(같은 파일) 이미 있음, 결과 파일 이름은 _분류완료 를 겹치지 않는다
    let mut cfg2 = cfg.clone();
    cfg2.excel = res.out.clone();
    let res2 = distribute(&e, &cfg2, &mapping, &mut Vec::new()).unwrap();
    assert_eq!(res2.out, res.out);
    assert_eq!(res2.skip, 3);
}

#[test]
fn class_excluded_rules() {
    // 부분 일치(기본) — 분류명칭에 단어가 들어 있으면 그 단어
    assert_eq!(CLASS_EXCL_MATCH, "partial");
    let kw = |t: &str| split_kws(t);
    assert_eq!(class_excluded("가짜업체A(외주)", &kw("외주"), None), sv("외주"));
    assert_eq!(class_excluded("가짜업체A", &kw("외주"), None), None);
    // | 와 쉼표 모두 구분자, 앞뒤 공백 무시, 첫 번째로 걸린 단어
    assert_eq!(split_kws(" 외주 | 보류, 샘플 ,, | "), s(&["외주", "보류", "샘플"]));
    assert_eq!(class_excluded("보류-가짜", &kw("외주|보류"), None), sv("보류"));
    assert_eq!(class_excluded("샘플가짜", &kw("외주, 샘플"), None), sv("샘플"));
    // 빈 칸이면 미적용
    assert_eq!(class_excluded("외주", &kw(""), None), None);
    assert_eq!(class_excluded("외주", &kw(" | , "), None), None);
    // 목록도 받는다(빈 항목은 무시)
    assert_eq!(class_excluded("가짜외주", &s(&["", "외주"]), None), sv("외주"));
    // 정확히 같음 — 인자로
    assert_eq!(class_excluded("가짜외주", &kw("외주"), Some("exact")), None);
    assert_eq!(class_excluded(" 외주 ", &kw("외주"), Some("exact")), sv("외주"));
    assert_eq!(class_excl_text("외주"), "제외(분류명칭: 외주)");
}

#[test]
fn distribute_class_excl() {
    let e = Env::new();
    let td = &e.base;
    let work = td.join("작업");
    for n in ["AA-1", "BB-1", "CC-1", "DD-1"] {
        touch(&work.join(format!("{n}.pdf")), b"x");
    }
    let xlsx = td.join("in.xlsx");
    let rows = [("AA-1", "가짜가공"), ("BB-1", "가짜외주사"), ("CC-1", "보류업체"), ("DD-1", "가짜외주사")];
    let mut cells: Vec<(u32, u16, &str)> = vec![(1, 5, "도면번호"), (1, 9, "분류")];
    for (i, (k, c)) in rows.iter().enumerate() {
        cells.push((i as u32 + 2, 5, k));
        cells.push((i as u32 + 2, 9, c));
    }
    make_book(&xlsx, &cells, &[]);
    let out = td.join("배포");
    let mapping = map_of(&[("가짜가공", &out.join("가공")), ("가짜외주사", &out.join("외주")), ("보류업체", &out.join("보류"))]);
    let d = crate::settings::defaults();
    assert_eq!(d["classify"]["class_excl_kws"], json!(""));
    let mut sec = d["drawing_path"].clone();
    sec["excel"] = json!(p(&xlsx));
    let mut cl = d["classify"].clone();
    cl["work_dir"] = json!(p(&work));
    cl["class_excl_kws"] = json!("외주, 보류");
    let cfg = distribute_cfg(&sec, &cl, Some(""), None, None);
    assert_eq!(cfg.class_excl_kws, "외주, 보류");
    let mut logs = Vec::new();
    let res = distribute(&e, &cfg, &mapping, &mut logs).unwrap();
    assert_eq!((res.ok, res.excl, res.nomap), (1, 3, 0));
    assert_eq!(res.made_dirs, vec![p(&out.join("가공"))]);
    assert!(!out.join("외주").is_dir());
    let b = Book::open(&res.out);
    let m = 13; // 결과 열 기본 = 경로 열 K + 2
    assert!(b.v(2, m).unwrap().starts_with("복사완료 → 가짜가공"), "{:?}", b.v(2, m));
    assert_eq!(b.v(3, m), sv("제외(분류명칭: 외주)"));
    assert_eq!(b.v(4, m), sv("제외(분류명칭: 보류)"));
    assert_eq!(b.v(5, m), sv("제외(분류명칭: 외주)"));
    assert!(logs.iter().any(|l| l.contains("제외(분류명칭: 외주) (가짜외주사)")), "{logs:?}");
    assert!(logs.iter().any(|l| l.starts_with("[제외] 분류명칭에")), "{logs:?}");
    // 빈 칸이면 미적용 — 모두 배포
    cl["class_excl_kws"] = json!("");
    let mut cfg0 = distribute_cfg(&sec, &cl, Some(""), None, None);
    cfg0.overwrite_excel = false;
    let mut logs0 = Vec::new();
    let res0 = distribute(&e, &cfg0, &mapping, &mut logs0).unwrap();
    assert_eq!((res0.ok + res0.skip, res0.excl), (4, 0));
    assert!(!logs0.iter().any(|l| l.starts_with("[제외]")), "{logs0:?}");
}

#[test]
fn distribute_errors() {
    let e = Env::new();
    let td = &e.base;
    let xlsx = td.join("a.xlsx");
    make_book(&xlsx, &[], &[]);
    let base = dist_cfg(&xlsx, td);
    let one = map_of(&[("a", td)]);
    let err = |cfg: &DistributeCfg, m: &[(String, String)]| distribute(&e, cfg, m, &mut Vec::new()).unwrap_err();
    assert!(err(&DistributeCfg { excel: p(&td.join("x.xlsx")), ..base.clone() }, &one).contains("엑셀 파일이 없습니다"));
    assert!(err(&DistributeCfg { work_dir: p(&td.join("없음")), ..base.clone() }, &one).contains("작업 폴더가 없습니다"));
    assert!(err(&base, &[]).contains("분류명칭별 폴더"));
    let empty = td.join("빈폴더");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(err(&DistributeCfg { work_dir: p(&empty), ..base.clone() }, &one).contains("작업 폴더에 파일이 없습니다"));
}

#[test]
fn find_header_scans_30_rows() {
    let e = Env::new();
    let a = e.base.join("a.xlsx");
    make_book(&a, &[(5, 7, "도면번호(품번)")], &[]);
    let (wb, ws) = {
        let mut wb = Xlsx::open(&a).unwrap();
        let ws = wb.load_sheet(None).unwrap();
        (wb, ws)
    };
    assert_eq!(process::find_header(&wb, &ws, "", "도면번호").unwrap(), (7, 5));
    assert_eq!(process::find_header(&wb, &ws, "E", "도면번호").unwrap(), (5, 5));
    let b = e.base.join("b.xlsx");
    make_book(&b, &[(40, 1, "도면번호")], &[]);
    let mut wb2 = Xlsx::open(&b).unwrap();
    let ws2 = wb2.load_sheet(None).unwrap();
    assert_eq!(process::find_header(&wb2, &ws2, "", "도면번호").unwrap(), (5, 1)); // 30행 밖은 보지 않는다
}

// ═══════════════════════════════════════════════════════════════════════
//  배포 후 열기 줄 중 이 크레이트의 몫(옛 selftest [1]·[4]·[6])
// ═══════════════════════════════════════════════════════════════════════
#[test]
fn win_path_normalizes_drive_paths() {
    for (src, exp) in [("Z:/a/b", "Z:\\a\\b"), ("Z:/a\\b", "Z:\\a\\b"), ("Z:/a/b/", "Z:\\a\\b"), ("Z:\\a\\b\\", "Z:\\a\\b"), ("", "")] {
        assert_eq!(win_path(src), exp, "{src}");
    }
}

#[test]
fn read_classmap_ini_old_file() {
    let e = Env::new();
    let ini = e.base.join("classmap.ini");
    std::fs::write(&ini, "[분류폴더]\n가분류 = Z:/분류/가\n나분류 = Z:/분류/나/\n[설정]\nWORK_DIR = Z:/작업폴더\nCLASS_COL = I\n").unwrap();
    let (mapping, conf) = process::read_classmap_ini(&ini);
    assert_eq!(mapping, vec![("가분류".to_string(), "Z:\\분류\\가".to_string()), ("나분류".to_string(), "Z:\\분류\\나".to_string())]);
    assert_eq!(conf["WORK_DIR"], "Z:\\작업폴더");
    assert_eq!(conf["CLASS_COL"], "I");
    let (m0, c0) = process::read_classmap_ini(&e.base.join("없음.ini"));
    assert!(m0.is_empty());
    assert_eq!(c0, BTreeMap::from([("WORK_DIR", String::new()), ("CLASS_COL", "I".to_string()), ("PATH_COL", String::new()), ("RESULT_COL", String::new())]));
}

// ═══════════════════════════════════════════════════════════════════════
//  복사기 전용 두 목록·옛 설정 이관(원본 test_drawbom_v1370_copier.py CopierCoreTest)
// ═══════════════════════════════════════════════════════════════════════
fn excl_section(e: &Exclusion) -> Value {
    json!({"excl_exact": e.exact, "excl_contains": e.contains, "excl_kws": e.kws, "excl_kws_last_written": e.kws_last_written})
}

fn excl(exact: &[&str], contains: &[&str], kws: &str) -> Exclusion {
    Exclusion { exact: s(exact), contains: s(contains), kws: kws.to_string(), kws_last_written: kws.to_string() }
}

#[test]
fn v1370_legacy_migrates_to_contains_with_same_results() {
    let e = Env::new();
    let root = e.base.join("도면");
    for folder in ["", "폐기본", "OLD_data", "사용"] {
        touch(&root.join(folder).join("A.dwg"), b"fake");
    }
    for mode in ["search", "copy"] {
        let legacy = json!({"dirs": [p(&root)], "exts": "dwg", "excl_kws": " 폐기, OLD | ", "excl_mode": mode});
        let cfg = process_cfg(&legacy);
        assert!(cfg.excl.exact.is_empty());
        assert_eq!(cfg.excl.contains, s(&["폐기", "OLD"]));
        // 옛 설정 그대로(두 목록 없이 excl_kws 만)의 색인과 이관한 cfg 의 색인이 같다
        let (idx, excluded) = build_direct_index(&IndexCfg::from_process(&cfg), &mut |_| {}, None, None).unwrap();
        let again = process_cfg(&legacy);
        let (idx2, excluded2) = build_direct_index(&IndexCfg::from_process(&again), &mut |_| {}, None, None).unwrap();
        assert_eq!(idx.flat, idx2.flat);
        assert_eq!(excluded, excluded2);
        assert_eq!(idx.flat.len(), if mode == "search" { 2 } else { 4 }, "{mode}");
        assert_eq!(excluded.len(), if mode == "search" { 0 } else { 2 }, "{mode}");
    }
}

#[test]
fn v1370_empty_whitespace_and_authoritative_empty_lists() {
    for value in [Value::Null, json!(""), json!("  , | "), json!([])] {
        assert_eq!(exclusion_cfg(&json!({"excl_kws": value})), Exclusion::default(), "{value}");
    }
    assert_eq!(exclusion_cfg(&json!({"excl_kws": "폐기", "excl_contains": [], "excl_exact": [" ", " OLD "]})), excl(&["OLD"], &[], "OLD"));
}

#[test]
fn v1370_case_and_same_word_in_both_lists() {
    let rules = exclusion_cfg(&json!({"excl_exact": " OLD , 공용 ", "excl_contains": "old|폐기"}));
    let (contains, exact) = (&rules.contains, &rules.exact);
    assert!(name_excluded("old", &[], exact));
    assert!(!name_excluded("OLD_data", &[], exact));
    assert!(name_excluded("OLD_data", contains, exact));
    assert!(!name_excluded("공용자료", contains, exact));
    let e = Env::new();
    let root = p(&e.base);
    assert!(path_excluded(&p(&e.base.join("공용/child")), &root, contains, exact));
    assert!(!path_excluded(&root, &root, contains, exact));
}

#[test]
fn v1370_settings_shape_and_legacy_mirror() {
    let e = Env::new();
    let sp = e.base.join("settings.json");
    let rules = exclusion_cfg(&json!({"excl_exact": ["OLD"], "excl_contains": ["폐기", "backup"]}));
    assert_eq!(rules, excl(&["OLD"], &["폐기", "backup"], "OLD|폐기|backup"));
    crate::settings::update_section("drawing_path", &excl_section(&rules), Some(&sp)).unwrap();
    let raw: Value = serde_json::from_slice(&std::fs::read(&sp).unwrap()).unwrap();
    for (k, v) in excl_section(&rules).as_object().unwrap() {
        assert_eq!(&raw["drawing_path"][k], v, "{k}");
    }
    let old_words = split_kws(raw["drawing_path"]["excl_kws"].as_str().unwrap());
    assert!(name_excluded("BACKUP_2026", &old_words, &[]));
    assert!(name_excluded("OLD_data", &old_words, &[]));
    assert!(!name_excluded("OLD_data", &rules.contains, &rules.exact));
}

#[test]
fn v1370_legacy_edits_round_trip_add_remove_and_clear() {
    let e = Env::new();
    let sp = e.base.join("settings.json");
    let original = exclusion_cfg(&json!({"excl_exact": ["OLD", "공용"], "excl_contains": ["폐기"]}));
    for (legacy, exact, contains) in [("OLD|공용|폐기|보류", s(&["OLD", "공용"]), s(&["폐기", "보류"])), ("공용|보류", s(&["공용"]), s(&["보류"])), ("", vec![], vec![])] {
        let mut base = excl_section(&original);
        base["keep"] = json!("그대로");
        crate::settings::update_section("drawing_path", &base, Some(&sp)).unwrap();
        crate::settings::update_section("drawing_path", &json!({"excl_kws": legacy}), Some(&sp)).unwrap();
        let restored = exclusion_cfg(&crate::settings::get_section("drawing_path", Some(&sp)));
        assert_eq!(restored.exact, exact, "{legacy:?}");
        assert_eq!(restored.contains, contains, "{legacy:?}");
        crate::settings::update_section("drawing_path", &excl_section(&restored), Some(&sp)).unwrap();
        let reloaded = crate::settings::get_section("drawing_path", Some(&sp));
        assert_eq!(exclusion_cfg(&reloaded), restored);
        assert_eq!(reloaded["keep"], json!("그대로"));
        assert_eq!(reloaded["excl_kws_last_written"], reloaded["excl_kws"]);
    }
}

#[test]
fn v1370_mirror_union_and_legacy_case_preserve_exact() {
    let rules = exclusion_cfg(&json!({"excl_exact": ["OLD"], "excl_contains": ["OLD", "폐기"]}));
    assert_eq!(rules.kws, "OLD|폐기");
    assert_eq!(exclusion_cfg(&excl_section(&rules)), rules);
    let mut sec = excl_section(&rules);
    sec["excl_kws"] = json!("old|보류");
    let changed = exclusion_cfg(&sec);
    assert_eq!(changed.exact, s(&["old"]));
    assert_eq!(changed.contains, s(&["보류"]));
}

#[test]
fn v1370_exact_and_contains_direct_and_shared_inventory() {
    let e = Env::new();
    let root = e.base.join("OLD");
    for rel in ["ROOT.dwg", "old/A.dwg", "old/deep/B.dwg", "OLD_data/C.dwg", "폐기본/D.dwg"] {
        touch(&root.join(rel), b"fake");
    }
    let rules = rules_from_value(&json!({"exclude_classes": [], "exclude_keywords": []}));
    save_rules(&rules, Some(&e.base.join("settings.json"))).unwrap();
    ds::scan(&[p(&root)], &rules, None, None, None, &|_: &str| (true, String::new()), true, Some(&e.base.join("index.json"))).unwrap();
    for mode in ["search", "copy"] {
        for recursive in [true, false] {
            let cfg = process_cfg(&json!({"dirs": [p(&root)], "exts": "dwg", "recursive": recursive, "excl_mode": mode, "excl_exact": ["OLD"], "excl_contains": ["폐기"]}));
            let icfg = IndexCfg::from_process(&cfg);
            let (direct, excluded) = build_direct_index(&icfg, &mut |_| {}, None, None).unwrap();
            let shared = CopyIndex::build(&icfg, &mut |_| {}, Some(Arc::new(AtomicBool::new(false))), &e.inv()).unwrap();
            assert_eq!(shared.idx.flat, direct.flat, "{mode} {recursive}");
            assert_eq!(shared.excluded, excluded, "{mode} {recursive}");
            let names: HashSet<String> = direct.flat.iter().map(|(_, pth)| basename(pth)).collect();
            assert!(names.contains("ROOT.dwg"));
            if recursive {
                let want: HashSet<String> = if mode == "search" { s(&["ROOT.dwg", "C.dwg"]) } else { s(&["ROOT.dwg", "A.dwg", "B.dwg", "C.dwg", "D.dwg"]) }.into_iter().collect();
                assert_eq!(names, want, "{mode}");
                assert_eq!(excluded.len(), if mode == "search" { 0 } else { 3 }, "{mode}");
            }
        }
    }
}

#[test]
fn v1370_legacy_inventory_exact_cannot_cover_contains_rule() {
    for (key, can_reuse) in [("exclude_classes", true), ("exclude_keywords", false)] {
        let e = Env::new();
        let root = e.base.join("도면");
        for folder in ["OLD", "OLD_data", "keep"] {
            touch(&root.join(folder).join("A.dwg"), b"fake");
        }
        let mut raw_rules = json!({"exclude_classes": [], "exclude_keywords": []});
        raw_rules[key] = json!(["OLD"]);
        let rules = rules_from_value(&raw_rules);
        save_rules(&rules, Some(&e.base.join("settings.json"))).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for d in [root.clone(), root.join("OLD"), root.join("OLD_data"), root.join("keep")] {
            set_mtime(&d, old);
        }
        let ip = e.base.join("index.json");
        let mut raw = ds::scan(&[p(&root)], &rules, None, None, None, &|_: &str| (true, String::new()), true, Some(&ip)).unwrap().index.unwrap().to_json();
        raw.as_object_mut().unwrap().shift_remove(crate::tools::drawing_index::inventory::KEY);
        std::fs::write(&ip, serde_json::to_string(&raw).unwrap()).unwrap();
        let cfg = process_cfg(&json!({"dirs": [p(&root)], "exts": "dwg", "excl_exact": ["old"], "excl_contains": []}));
        let icfg = IndexCfg::from_process(&cfg);
        let shared = CopyIndex::build(&icfg, &mut |_| {}, Some(Arc::new(AtomicBool::new(false))), &e.inv()).unwrap();
        assert_eq!(shared.inventory.legacy, can_reuse, "{key}");
        let (direct, direct_excluded) = build_direct_index(&icfg, &mut |_| {}, None, None).unwrap();
        let a: HashSet<_> = shared.idx.flat.iter().cloned().collect();
        let b: HashSet<_> = direct.flat.iter().cloned().collect();
        assert_eq!(a, b, "{key}");
        assert_eq!(shared.excluded, direct_excluded, "{key}");
    }
}

// ── 허브 도면 복사 결함(다른 PC 2026-11-30) — '완료' 인데 폴더만 생기고 비어 있음·엑셀 그대로 ────────────────────────────
// 원인: 찾은 도면이 0개여도(도면번호를 읽은 행이 없거나 모두 미발견) 복사 폴더를 먼저 만들어 두고 '완료' 로만 끝났다 — 이유도 알리지 않았다.
// 복사 실패(분류 배포)도 폴더를 만든 뒤 실패해 빈 폴더만 남았다.

/// 도면번호 열 글자(기본 E)와 실제 머리글 열이 달라 읽은 행이 0개인 엑셀 + 파일이 있는 검색 폴더
fn zero_rows_fx() -> (Env, PathBuf, PathBuf) {
    let e = Env::new();
    let search = e.base.join("검색");
    touch(&search.join("기계/AB-1001.pdf"), b"");
    touch(&search.join("기계/AB-1002.dwg"), b"");
    let xlsx = e.base.join("목록/도면목록.xlsx");
    // 머리글·도면번호가 C열에 있다(기본 도면번호 열 E 는 비어 있음)
    make_book(&xlsx, &[(1, 3, "도면번호"), (2, 3, "AB-1001"), (3, 3, "AB-1002")], &[]);
    (e, search, xlsx)
}

#[test]
fn zero_rows_read_is_not_a_plain_done_and_leaves_no_empty_copy_folder() {
    let (e, search, xlsx) = zero_rows_fx();
    let sec = section(json!({"excel": p(&xlsx), "dirs": [p(&search)], "source_col": "E"}));
    let r = e.run_quiet(&sec).unwrap();
    assert_eq!((r.ok, r.multi, r.miss), (0, 0, 0));
    assert!(!Path::new(&r.copy_dir).exists(), "복사한 파일이 없는데 빈 복사 폴더가 남았다: {}", r.copy_dir);
    let s = ui::process_summary(&r);
    assert!(s.msg.contains("처리한 도면번호가 없습니다"), "{}", s.msg);
}

#[test]
fn all_missing_is_not_a_plain_done_and_leaves_no_empty_copy_folder() {
    let (e, search, xlsx) = zero_rows_fx();
    // 도면번호 열을 바로 맞췄지만 검색 폴더에 그 이름이 없다
    let sec = section(json!({"excel": p(&xlsx), "dirs": [p(&search)], "source_col": "C", "exts": ".dxf"}));
    let r = e.run_quiet(&sec);
    // 확장자가 .dxf 인 파일이 없으면 색인이 비어 오류로 끝난다 — 그 경우는 이미 오류 안내가 있다
    assert!(r.is_err());
    touch(&search.join("기계/ZZ-1.dxf"), b"");
    let r = e.run_quiet(&sec).unwrap();
    assert_eq!((r.ok, r.multi, r.miss), (0, 0, 2));
    assert!(!Path::new(&r.copy_dir).exists(), "복사한 파일이 없는데 빈 복사 폴더가 남았다: {}", r.copy_dir);
    let s = ui::process_summary(&r);
    assert!(s.msg.contains("찾은 도면이 0개"), "{}", s.msg);
}

#[test]
fn pre_existing_empty_copy_folder_is_kept() {
    let (e, search, xlsx) = zero_rows_fx();
    let dir = xlsx.parent().unwrap().join("도면파일");
    std::fs::create_dir_all(&dir).unwrap();
    let sec = section(json!({"excel": p(&xlsx), "dirs": [p(&search)], "source_col": "E"}));
    e.run_quiet(&sec).unwrap();
    assert!(dir.is_dir(), "사용자가 만들어 둔 폴더는 지우지 않는다");
}

#[cfg(unix)]
#[test]
fn distribute_copy_failure_leaves_no_empty_folder_and_warns() {
    use std::os::unix::fs::PermissionsExt;
    let e = Env::new();
    let work = e.base.join("작업");
    let src = touch(&work.join("AB-1001.pdf"), b"x");
    let xlsx = e.base.join("목록/분류.xlsx");
    make_book(&xlsx, &[(1, 5, "도면번호"), (1, 9, "분류명칭"), (2, 5, "AB-1001"), (2, 9, "가공")], &[]);
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&src).is_ok() {
        return; // 권한을 무시하는 사용자(root)면 실패를 못 만든다
    }
    let dest = e.base.join("배포/가공");
    let classify = json!({"work_dir": p(&work), "class_map": {"가공": p(&dest)}});
    let cfg = distribute_cfg(&section(json!({"excel": p(&xlsx)})), &classify, Some(""), Some("overwrite"), None);
    let stop = Arc::new(AtomicBool::new(false));
    let r = process::distribute(&cfg, &class_map_of(&classify), &mut |_| {}, &stop, &mut |_, _| {}, &e.inv()).unwrap();
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!((r.ok, r.skip, r.fail), (0, 0, 1));
    assert!(!dest.exists(), "복사에 실패했는데 빈 배포 폴더가 남았다");
    let s = ui::distribute_summary(&r, None, &[]);
    assert!(s.msg.contains("복사된 파일이 0개"), "{}", s.msg);
}

#[test]
fn distribute_nothing_copied_warns_with_reasons() {
    let e = Env::new();
    let work = e.base.join("작업");
    touch(&work.join("기타.pdf"), b"x");
    let xlsx = e.base.join("목록/분류.xlsx");
    make_book(&xlsx, &[(1, 5, "도면번호"), (1, 9, "분류명칭"), (2, 5, "AB-1001"), (2, 9, "가공")], &[]);
    let classify = json!({"work_dir": p(&work), "class_map": {"가공": p(&e.base.join("배포/가공"))}});
    let cfg = distribute_cfg(&section(json!({"excel": p(&xlsx)})), &classify, Some(""), Some("overwrite"), None);
    let stop = Arc::new(AtomicBool::new(false));
    let r = process::distribute(&cfg, &class_map_of(&classify), &mut |_| {}, &stop, &mut |_, _| {}, &e.inv()).unwrap();
    assert_eq!((r.ok, r.skip, r.nofile), (0, 0, 1));
    let s = ui::distribute_summary(&r, None, &[]);
    assert!(s.msg.contains("복사된 파일이 0개") && s.msg.contains("작업파일 없음 1"), "{}", s.msg);
}
