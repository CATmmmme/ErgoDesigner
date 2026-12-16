//! 바로가기 규칙 시험 — 원본 tests/test_drawbom_shortcuts.py·test_drawbom_tab_shortcuts.py(순수 부분)·test_drawbom_v060.py(PNG·core)의 기대값을 옮겼다.
//! 데이터는 모두 가짜. 사용자 자리 `ERGOHUB_USER_DIR`·옛 런처 자리 `ERGOHUB_LAUNCHER_DIR` 는 임시 폴더.
//! 윈도 경로 규칙(드라이브 글자·역슬래시)은 리눅스에서 [`Flavor::Win`] 으로 글자만 시험한다 — 파일이 필요한 시험은 이 PC 규칙(`CUR`).

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tempfile::TempDir;

use super::icons::{self, IconBackend, IconInfo, Rgba};
use super::launch::{launch, reveal, reveal_path, split_args, Launcher};
use super::ops::{apply_op, Op};
use super::pathfn::{self, Flavor, CUR};
use super::png;
use super::status::{expandvars, link_status_with};
use super::*;
use crate::testutil::EnvGuard;

// ════════════════════════════════════════════════════════════════════════
//  공용
// ════════════════════════════════════════════════════════════════════════
fn item(name: &str, kind: &str, target: &str) -> Value {
    json!({"name": name, "kind": kind, "target": target, "args": "", "workdir": "", "badge": ""})
}

fn obj(v: Value) -> Obj {
    v.as_object().expect("객체").clone()
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// 환경 변수를 임시 폴더로 돌려 둔 자리 — 쥐고 있는 동안 다른 환경 시험은 기다린다.
struct Env {
    _g: EnvGuard,
    tmp: TempDir,
    user: PathBuf,
    launcher: PathBuf,
}

fn env() -> Env {
    let tmp = tempfile::Builder::new().prefix("drawbom_sc_").tempdir().expect("임시 폴더");
    let user = tmp.path().join("user");
    let legacy = tmp.path().join("legacy");
    let launcher = tmp.path().join("OfficeLauncher");
    let g = EnvGuard::new(&[
        (paths::ENV_USER_DIR, Some(&s(&user))),
        (paths::ENV_LEGACY_DIR, Some(&s(&legacy))),
        (ENV_LAUNCHER_DIR, Some(&s(&launcher))),
    ]);
    Env { _g: g, tmp, user, launcher }
}

impl Env {
    fn write_launcher(&self, data: &Value) -> PathBuf {
        std::fs::create_dir_all(&self.launcher).expect("폴더");
        let p = self.launcher.join("launcher.json");
        std::fs::write(&p, serde_json::to_string_pretty(data).expect("글")).expect("쓰기");
        p
    }
}

/// 옛 런처 launcher.json 모양의 가짜 — 관리 카테고리 + 사용자 카테고리 2개.
fn fake_launcher(n1: usize, n2: usize, managed: bool) -> Value {
    let mut cats: Vec<Value> = Vec::new();
    if managed {
        cats.push(json!({"name": "설계 도구", "managed": true, "items": [item("도구", "cmd", "python x.py")]}));
    }
    cats.push(json!({"name": "가짜 폴더들", "items": (0..n1).map(|i| item(&format!("폴더{i}"), "folder", &format!("D:/가짜/폴더{i}"))).collect::<Vec<_>>()}));
    cats.push(json!({"name": "가짜 파일들", "items": (0..n2).map(|i| item(&format!("파일{i}"), "file", &format!("D:/가짜/파일{i}.xlsx"))).collect::<Vec<_>>()}));
    json!({"version": 1, "columns": "자동", "size": "크게", "categories": cats,
           "todo_panel": {"on": true, "width": 300}, "tab_split": {"on": false, "ratio": 0.5}})
}

fn env_get(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

// ════════════════════════════════════════════════════════════════════════
//  형식·읽기·저장 (원본 FormatTest)
// ════════════════════════════════════════════════════════════════════════
#[test]
fn roundtrip_compatible() {
    let _e = env();
    let mut a = obj(item("하나", "folder", "C:/가짜"));
    a.insert("badge".into(), json!("가"));
    let mut b = obj(item("둘", "url", "example.com"));
    b.insert("note".into(), json!("메모"));
    let raw = json!({"version": 1, "columns": "3", "size": "작게", "future": {"a": 1},
                     "categories": [{"name": "가", "items": [a, b]}]});
    let data = normalize(&raw, true).unwrap();
    let p = save(&data, None, false).unwrap();
    assert_eq!(p, data_path().unwrap());
    let (back, warn) = load(None, false);
    assert_eq!(warn, "");
    assert_eq!(back, data);
    assert_eq!(back["future"], json!({"a": 1}), "모르는 최상위 키는 그대로");
    let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    let keys: Vec<&String> = on_disk["categories"][0]["items"][0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["name", "kind", "target", "args", "workdir", "badge"], "옛 키 순서");
    assert_eq!(on_disk["categories"][0]["items"][1]["note"], "메모");
    assert!(on_disk["categories"][0]["items"][0].get("note").is_none(), "빈 메모는 안 쓴다");
    let tmps: Vec<_> = std::fs::read_dir(p.parent().unwrap()).unwrap().filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
    assert!(tmps.is_empty());
    // 파일 끝은 줄바꿈 하나(json.dumps + "\n")
    assert!(std::fs::read_to_string(&p).unwrap().ends_with("}\n"));
}

#[test]
fn normalize_rules() {
    let raw = json!({"categories": [
        {"name": "가".repeat(50), "items": [{"name": "", "kind": "모름", "badge": "ABC", "extra": 1},
                                             {"name": "n".repeat(80), "kind": "cmd", "target": 3}, "문자열"]},
        {"name": "관리", "managed": true, "items": [item("x", "file", "")]}, 7],
        "size": "거대", "columns": 3});
    let d = normalize(&raw, true).unwrap();
    assert_eq!(d["size"], "보통");
    assert_eq!(d["columns"], "3");
    assert_eq!(d["categories"].as_array().unwrap().len(), 1, "managed·이상한 값 빠짐");
    assert_eq!(d["categories"][0]["name"].as_str().unwrap().chars().count(), 40);
    let items = d["categories"][0]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let (a, b) = (&items[0], &items[1]);
    assert_eq!((a["name"].as_str().unwrap(), a["kind"].as_str().unwrap(), a["badge"].as_str().unwrap()), ("이름없음", "folder", "AB"));
    assert!(a.get("extra").is_none());
    assert_eq!((b["name"].as_str().unwrap().chars().count(), b["target"].as_str().unwrap()), (60, "3"));
    assert_eq!(normalize(&json!({"categories": []}), true).unwrap()["categories"], default_data()["categories"]);
    assert_eq!(normalize_columns(Some(&json!("자동"))), "자동");
    assert_eq!(normalize_columns(Some(&json!("9"))), "자동");
    assert!(normalize(&json!({"columns": "자동"}), true).is_err());
}

#[test]
fn missing_and_broken() {
    let _e = env();
    let (d, w) = load(None, false);
    assert_eq!((d, w), (default_data(), String::new()));
    let p = data_path().unwrap();
    std::fs::write(&p, "{ 깨짐").unwrap();
    let (d, w) = load(None, false);
    assert_eq!(d, default_data());
    assert!(w.contains("읽지 못해"));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ 깨짐", "읽기만으로는 안 덮음");
    save(&d, None, true).unwrap();
    let bro = p.with_file_name(format!("{}.broken", p.file_name().unwrap().to_string_lossy()));
    assert_eq!(std::fs::read_to_string(bro).unwrap(), "{ 깨짐");
    assert_eq!(load(None, false).1, "");
    std::fs::write(&p, r#"{"version": 1}"#).unwrap(); // categories 없음
    assert!(!load(None, false).1.is_empty());
}

#[test]
fn save_strips_managed() {
    let _e = env();
    let mut d = default_data();
    d["categories"].as_array_mut().unwrap().insert(0, json!({"name": "관리", "managed": true, "items": []}));
    save(&d, None, false).unwrap();
    let back: Value = serde_json::from_str(&std::fs::read_to_string(data_path().unwrap()).unwrap()).unwrap();
    let names: Vec<&str> = back["categories"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(!names.contains(&"관리"));
}

#[test]
fn import_launcher_rules() {
    let e = env();
    let src = e.write_launcher(&fake_launcher(5, 10, true));
    let before = std::fs::read(&src).unwrap();
    let (data, info) = import_launcher(Some(&src)).unwrap();
    assert_eq!(info, json!({"categories": 2, "items": 15, "managed_skipped": 1}));
    let names: Vec<&str> = data["categories"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["가짜 폴더들", "가짜 파일들"]);
    assert!(data.get("todo_panel").is_none());
    assert!(data.get("tab_split").is_none());
    assert_eq!(data["size"], "크게");
    assert_eq!(std::fs::read(&src).unwrap(), before, "원본은 읽기만");
    let bad = e.write_launcher(&json!({"categories": "x"}));
    assert!(import_launcher(Some(&bad)).is_err());
}

#[test]
fn legacy_path_env() {
    let mut e = env();
    assert_eq!(legacy_launcher_path(), e.launcher.join("launcher.json"));
    e._g.set(ENV_LAUNCHER_DIR, Some(""));
    assert!(legacy_launcher_path().starts_with(&e.user), "시험 자리 — 실물을 안 본다");
    e._g.set(ENV_LAUNCHER_DIR, None);
    e._g.set(paths::ENV_USER_DIR, None);
    e._g.set(paths::ENV_LEGACY_DIR, None);
    let ad = e.tmp.path().join("appdata");
    e._g.set("APPDATA", Some(&s(&ad)));
    assert_eq!(legacy_launcher_path(), ad.join("OfficeLauncher").join("launcher.json"));
}

// ════════════════════════════════════════════════════════════════════════
//  항목·카테고리 조작 (원본 EditTest)
// ════════════════════════════════════════════════════════════════════════
fn edit_data() -> Value {
    normalize(&json!({"categories": [{"name": "A", "items": [item("a0", "file", ""), item("a1", "file", ""), item("a2", "file", "")]},
                                      {"name": "B", "items": [item("b0", "file", "")]}]}), true)
    .unwrap()
}

fn names(d: &Value, ci: usize) -> Vec<String> {
    d["categories"][ci]["items"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn item_ops() {
    let mut d = edit_data();
    assert_eq!(move_item(&mut d, 0, 0, 1), Some(1));
    assert_eq!(names(&d, 0), ["a1", "a0", "a2"]);
    assert_eq!(move_item(&mut d, 0, 1, 1_000_000), Some(2)); // 맨 뒤로
    assert_eq!(names(&d, 0), ["a1", "a2", "a0"]);
    assert_eq!(move_item(&mut d, 0, 0, -1), Some(0)); // 끝이면 그대로
    assert_eq!(move_item_to(&mut d, 0, 0, 1), Some((1, 1)));
    assert_eq!(names(&d, 1), ["b0", "a1"]);
    assert_eq!(move_item_to(&mut d, 0, 0, 0), Some((0, 0))); // 같은 카테고리는 그대로
    assert_eq!(duplicate_item(&mut d, 1, 0), Some(1));
    assert_eq!(names(&d, 1), ["b0", "b0 사본", "a1"]);
    assert_eq!(delete_item(&mut d, 1, 1).unwrap()["name"], "b0 사본");
    assert_eq!(add_item(&mut d, Some(1), &obj(item("새", "이상", "")), None), (1, 2));
    assert_eq!(d["categories"][1]["items"][2]["kind"], "folder");
    assert_eq!(add_item(&mut d, Some(1), &obj(item("앞", "file", "")), Some(0)), (1, 0));
    // 수정: 같은 카테고리는 제자리, 다른 카테고리는 끝으로(옛 edit_item)
    assert_eq!(update_item(&mut d, 0, 0, &obj(item("고침", "file", "")), None), Some((0, 0)));
    assert_eq!(names(&d, 0)[0], "고침");
    assert_eq!(update_item(&mut d, 0, 0, &obj(item("옮김", "file", "")), Some(1)), Some((1, 4)));
    assert_eq!(names(&d, 1).last().unwrap(), "옮김");
    // 틀린 번호는 None
    assert_eq!(update_item(&mut d, 9, 0, &obj(item("x", "file", "")), None), None);
    assert!(delete_item(&mut d, 0, 99).is_none());
}

#[test]
fn category_ops() {
    let mut d = edit_data();
    assert_eq!(add_category(&mut d, "  C  "), 2);
    assert_eq!(add_category(&mut d, &"가".repeat(60)), 3);
    assert_eq!(d["categories"][3]["name"].as_str().unwrap().chars().count(), 40);
    assert!(rename_category(&mut d, 2, "씨"));
    assert!(!rename_category(&mut d, 2, "  "));
    assert_eq!(move_category(&mut d, 2, -1), 1);
    let cn: Vec<&str> = d["categories"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).take(3).collect();
    assert_eq!(cn, ["A", "씨", "B"]);
    assert_eq!(move_category(&mut d, 0, -1), 0);
    assert_eq!(delete_category(&mut d, 1).unwrap()["name"], "씨");
    assert_eq!(ensure_category(&mut d, Some(99)), 0);
    let mut e = json!({"categories": []});
    assert_eq!(ensure_category(&mut e, None), 0);
    assert_eq!(e["categories"][0]["name"], NEW_CAT_NAME);
    // 끌어 순서 바꾸기(0.7.0)
    let mut f = edit_data();
    assert_eq!(move_category_to(&mut f, 0, 1), 1);
    assert_eq!(f["categories"][0]["name"], "B");
    assert_eq!(move_category_to(&mut f, 0, 9), 0, "범위 밖은 그대로");
}

#[test]
fn filter_and_columns() {
    let mut d = edit_data();
    d["categories"][1]["items"][0]["target"] = json!("D:/가짜/도면함");
    assert_eq!(filter_items(&d, "", "").len(), 4);
    assert_eq!(filter_items(&d, "A1", ""), [(0, 1)]);
    assert_eq!(filter_items(&d, "도면", ""), [(1, 0)], "대상도 본다");
    assert_eq!(auto_columns(8.0 + 3.0 * 174.0, 164.0, 10.0, 8.0), 3); // 옛 (w-8)//(tw+10)
    assert_eq!(auto_columns(10.0, 164.0, 10.0, 8.0), 1);
    assert_eq!(columns_for("4", 100.0, 164.0, 10.0, 8.0), 4);
    assert_eq!(columns_for("자동", 8.0 + 2.0 * 174.0, 164.0, 10.0, 8.0), 2);
    // 색상 라벨 거르기
    set_labels(&mut d, &[(0, 0)], Some("red"));
    assert_eq!(filter_items(&d, "", "red"), [(0, 0)]);
    assert_eq!(filter_items(&d, "a", "red"), [(0, 0)]);
    assert!(filter_items(&d, "b0", "red").is_empty());
}

// ════════════════════════════════════════════════════════════════════════
//  경로 -> 항목 (원본 PathItemTest)
// ════════════════════════════════════════════════════════════════════════
fn isdir(p: &str) -> bool {
    Path::new(p).is_dir()
}

#[test]
fn item_from_path_real_files() {
    let e = env();
    let t = e.tmp.path();
    let d = t.join("가짜 폴더");
    std::fs::create_dir(&d).unwrap();
    let f = t.join("목록.xlsx");
    std::fs::write(&f, b"").unwrap();
    let lnk = t.join("프로그램.lnk");
    std::fs::write(&lnk, b"L\x00\x00\x00").unwrap();
    let url = t.join("포털.url");
    std::fs::write(&url, "[InternetShortcut]\nURL=https://portal.example.com/a\n").unwrap();
    let bad = t.join("빈.url");
    std::fs::write(&bad, "그냥 글").unwrap();
    let get = |p: &str| item_from_path(p, &isdir, CUR).unwrap();
    let it = get(&format!("{}/", s(&d)));
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap(), it["target"].as_str().unwrap()), ("가짜 폴더", "folder", s(&d).as_str()));
    let it = get(&format!("\"{}\"", s(&f)));
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap()), ("목록.xlsx", "file"));
    let it = get(&s(&lnk));
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap(), it["target"].as_str().unwrap()), ("프로그램", "file", s(&lnk).as_str()));
    let it = get(&s(&url));
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap(), it["target"].as_str().unwrap()), ("포털", "url", "https://portal.example.com/a"));
    let it = get(&s(&bad));
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap()), ("빈", "file"));
    let it = get("www.example.com");
    assert_eq!((it["kind"].as_str().unwrap(), it["target"].as_str().unwrap()), ("url", "www.example.com"));
    assert!(item_from_path("  ", &isdir, CUR).is_none());
    assert_eq!(guess_kind("https://a", &|_| false), "url");
    // 키 순서(저장 형식) — 끌어놓은 항목도 옛 키 순서
    let keys: Vec<String> = get(&s(&f)).keys().cloned().collect();
    assert_eq!(keys, ["name", "kind", "target", "args", "workdir", "badge"]);
}

#[test]
fn item_from_path_windows_rules() {
    let get = |p: &str, dir: bool| item_from_path(p, &move |_| dir, Flavor::Win).unwrap();
    let it = get(r"C:\가짜\x.txt", false);
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap(), it["target"].as_str().unwrap()), ("x.txt", "file", r"C:\가짜\x.txt"));
    let it = get("C:/가짜/폴더/", true);
    assert_eq!((it["name"].as_str().unwrap(), it["kind"].as_str().unwrap(), it["target"].as_str().unwrap()), ("폴더", "folder", r"C:\가짜\폴더"));
    let it = get(r"\\서버\공유\a.lnk", false);
    assert_eq!((it["name"].as_str().unwrap(), it["target"].as_str().unwrap()), ("a", r"\\서버\공유\a.lnk"));
    let it = get(r"D:\", true); // 드라이브 루트 — 이름이 비면 경로 자체
    assert_eq!(it["name"], r"D:\");
}

#[test]
fn add_paths_rules() {
    let e = env();
    let mut d = normalize(&json!({"categories": [{"name": "A", "items": []}, {"name": "B", "items": []}]}), true).unwrap();
    let t = s(e.tmp.path());
    assert_eq!(add_paths(&mut d, &[t, String::new(), "C:/가짜/x.txt".into()], Some(1), &isdir, CUR), (1, 2));
    assert_eq!(add_paths(&mut d, &["C:/가짜/y.txt".into()], None, &isdir, CUR), (0, 1));
    let mut f = json!({"categories": []});
    assert_eq!(add_paths(&mut f, &["C:/가짜/z.txt".into()], None, &isdir, CUR), (0, 1));
    assert_eq!(f["categories"][0]["name"], NEW_CAT_NAME);
    assert!(all_ids(&d).len() >= 3, "끌어놓은 항목에도 id 가 붙는다");
}

// ════════════════════════════════════════════════════════════════════════
//  실행 (가짜 Launcher — 원본 LaunchTest)
// ════════════════════════════════════════════════════════════════════════
type Call = (String, Vec<String>, Option<String>);

#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<Call>>,
    win: bool,
    fail: bool,
}

impl Fake {
    fn rec(&self, kind: &str, args: Vec<String>, cwd: Option<&str>) -> io::Result<()> {
        if self.fail {
            return Err(io::Error::other("막힘"));
        }
        self.calls.borrow_mut().push((kind.into(), args, cwd.map(str::to_string)));
        Ok(())
    }
    fn take(&self) -> Vec<Call> {
        std::mem::take(&mut *self.calls.borrow_mut())
    }
}

impl Launcher for Fake {
    fn startfile(&mut self, path: &str, cwd: Option<&str>) -> io::Result<()> {
        self.rec("start", vec![path.into()], cwd)
    }
    fn popen_args(&mut self, args: &[String], cwd: Option<&str>) -> io::Result<()> {
        self.rec("args", args.to_vec(), cwd)
    }
    fn popen_shell(&mut self, line: &str, cwd: Option<&str>) -> io::Result<()> {
        self.rec("shell", vec![line.into()], cwd)
    }
    fn browser(&mut self, url: &str) -> io::Result<()> {
        self.rec("web", vec![url.into()], None)
    }
    fn explorer_select(&mut self, path: &str) -> io::Result<()> {
        self.rec("select", vec![path.into()], None)
    }
    fn is_windows(&self) -> bool {
        self.win
    }
}

fn call(kind: &str, args: &[&str], cwd: Option<&str>) -> Call {
    (kind.into(), args.iter().map(|a| a.to_string()).collect(), cwd.map(str::to_string))
}

struct Files {
    e: Env,
    dir: String,
    file: String,
    exe: String,
}

fn files() -> Files {
    let e = env();
    let dir = e.tmp.path().join("폴더");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("자료.xlsx");
    std::fs::write(&file, b"").unwrap();
    let exe = dir.join("도구.exe");
    std::fs::write(&exe, b"").unwrap();
    Files { dir: s(&dir), file: s(&file), exe: s(&exe), e }
}

fn it(kind: &str, target: &str, args: &str, workdir: &str) -> Value {
    json!({"name": "x", "kind": kind, "target": target, "args": args, "workdir": workdir, "badge": ""})
}

#[test]
fn launch_url() {
    let mut f = Fake::default();
    assert!(launch(&it("url", "example.com", "", ""), &mut f, CUR).0);
    assert_eq!(f.take(), [call("web", &["https://example.com"], None)]);
    launch(&it("url", "ftp://a.b/c", "", ""), &mut f, CUR);
    assert_eq!(f.take(), [call("web", &["ftp://a.b/c"], None)]);
}

#[test]
fn launch_cmd() {
    let x = files();
    let mut f = Fake::default();
    let (ok, _m) = launch(&it("cmd", &format!("\"{}\" --a", x.exe), "b c", ""), &mut f, CUR);
    assert!(ok);
    assert_eq!(f.take(), [call("shell", &[&format!("\"{}\" --a b c", x.exe)], Some(&x.dir))]);
    launch(&it("cmd", "echo 가짜", "", &x.dir), &mut f, CUR);
    assert_eq!(f.take()[0].2.as_deref(), Some(x.dir.as_str()));
    launch(&it("cmd", "echo 가짜", "", &s(&x.e.tmp.path().join("없음"))), &mut f, CUR);
    assert_eq!(f.take()[0].2, None, "없는 작업 폴더는 무시");
}

#[test]
fn launch_folder() {
    let x = files();
    let mut f = Fake::default();
    assert!(launch(&it("folder", &x.dir, "", ""), &mut f, CUR).0);
    assert_eq!(f.take(), [call("start", &[&x.dir], Some(&x.dir))]);
    launch(&it("folder", &x.file, "", ""), &mut f, CUR); // 파일이면 상위 폴더
    assert_eq!(f.take(), [call("start", &[&x.dir], Some(&x.dir))]);
}

#[test]
fn launch_file() {
    let x = files();
    let mut f = Fake::default();
    launch(&it("file", &x.file, "", ""), &mut f, CUR);
    assert_eq!(f.take(), [call("start", &[&x.file], Some(&x.dir))]);
    launch(&it("file", &x.exe, "", ""), &mut f, CUR);
    assert_eq!(f.take(), [call("args", &[&x.exe], Some(&x.dir))]);
    let tmp = s(x.e.tmp.path());
    launch(&it("file", &x.file, "-a \"b c\"", &tmp), &mut f, CUR);
    assert_eq!(f.take(), [call("args", &[&x.file, "-a", "b c"], Some(&tmp))]);
}

#[test]
fn launch_errors() {
    let mut f = Fake::default();
    let (ok, m) = launch(&it("file", "", "", ""), &mut f, CUR);
    assert_eq!((ok, m.as_str(), f.take().len()), (false, "실행할 대상이 비어 있습니다.", 0));
    let (ok, m) = launch(&it("file", "Z:/가짜/없음.xlsx", "", ""), &mut f, CUR);
    assert!(!ok);
    assert!(m.contains("경로를 찾을 수 없습니다"));
    assert!(m.contains("네트워크 드라이브"));
    assert!(f.take().is_empty());
    let mut boom = Fake { fail: true, ..Default::default() };
    assert_eq!(launch(&it("cmd", "echo", "", ""), &mut boom, CUR), (false, "OSError: 막힘".to_string()));
    let pending = json!({"name": "p", "pending": true, "note": "준비 중 도구"});
    assert_eq!(launch(&pending, &mut boom, CUR), (false, "준비 중 도구".to_string()));
}

#[test]
fn reveal_rules() {
    let x = files();
    let item_file = it("file", &x.file, "", "");
    let mut w = Fake { win: true, ..Default::default() };
    assert!(reveal(&item_file, &mut w, CUR).0);
    assert_eq!(w.take(), [call("select", &[&pathfn::normpath(&x.file, CUR)], None)]);
    let mut p = Fake::default(); // 윈도가 아니면 상위 폴더만 연다
    assert!(reveal(&item_file, &mut p, CUR).0);
    assert_eq!(p.take(), [call("start", &[&x.dir], None)]);
    assert!(!reveal(&it("url", "example.com", "", ""), &mut p, CUR).0);
    assert_eq!(reveal_path(&it("cmd", "echo 가", "", ""), CUR), None);
    assert_eq!(reveal_path(&it("cmd", &format!("\"{}\" -a", x.exe), "", ""), CUR), Some(x.exe.clone()));
    // 대상이 없으면 상위 폴더
    let gone = format!("{}/없음.txt", x.dir);
    let (ok, _m) = reveal(&it("file", &gone, "", ""), &mut w, CUR);
    assert!(ok);
    assert_eq!(w.take(), [call("start", &[&x.dir], Some(&x.dir))]);
}

#[test]
fn link_status_rules() {
    let x = files();
    let st = |i: Value| link_status_with(&i, CUR, &env_get);
    let gone = s(&x.e.tmp.path().join("없음"));
    assert_eq!(st(it("folder", &x.dir, "", "")).state, "ok");
    assert_eq!(st(it("folder", &x.file, "", "")).state, "warn");
    assert_eq!(st(it("folder", &gone, "", "")).state, "bad");
    assert_eq!(st(it("file", &x.file, "", "")).state, "ok");
    assert_eq!(st(it("file", &x.dir, "", "")).state, "warn");
    assert_eq!(st(it("file", "", "", "")).text, "대상 비어 있음");
    assert_eq!(st(it("url", "a", "", "")).state, "na");
    assert_eq!(st(it("cmd", "echo 가", "", "")).state, "ok");
    assert_eq!(st(it("cmd", &format!("{gone}.exe"), "", "")).state, "bad");
    assert_eq!(st(it("cmd", "없는명령zz", "", "")).state, "warn");
    let sw = st(it("file", &x.file, "", &gone));
    assert_eq!((sw.state, sw.workdir), ("warn", Some(false)));
    assert!(sw.text.contains("작업폴더 없음"));
        assert!(!st(it("file", "%NOPE_ZZ%/없음.txt", "", "")).text.contains("환경변수"), "모르는 이름은 펼쳐도 그대로라 안내 없음");
}

#[test]
fn link_status_env_hint_and_cmd_paths() {
    let get = |k: &str| (k == "ZZ_DIR").then(|| "C:/x".to_string());
    let st = link_status_with(&it("file", "%ZZ_DIR%/없음.txt", "", ""), CUR, &get);
    assert_eq!(st.state, "bad");
    assert!(st.text.ends_with("(환경변수는 펼치지 않음)"));
    // 윈도 규칙 — cmd 내장 명령·경로 모양
    let w = |t: &str| link_status_with(&it("cmd", t, "", ""), Flavor::Win, &|_| None).state;
    assert_eq!(w("DIR /b"), "ok");
    assert_eq!(w(r"C:\없는\도구.exe -a"), "bad");
    assert_eq!(w(""), "bad");
}

// ════════════════════════════════════════════════════════════════════════
//  글자 규칙 — ntpath/posixpath·expandvars·split_args
// ════════════════════════════════════════════════════════════════════════
#[test]
fn path_rules_windows() {
    let w = Flavor::Win;
    assert_eq!(pathfn::normpath("C:/가짜//a/../b/", w), r"C:\가짜\b");
    assert_eq!(pathfn::normpath(r"C:\a\.\b", w), r"C:\a\b");
    assert_eq!(pathfn::normpath("", w), ".");
    assert_eq!(pathfn::normpath(r"\\서버\공유\a\..\b", w), r"\\서버\공유\b");
    assert_eq!(pathfn::basename(r"C:\a\b.txt", w), "b.txt");
    assert_eq!(pathfn::basename("C:", w), "");
    assert_eq!(pathfn::dirname(r"C:\a\b.txt", w), r"C:\a");
    assert_eq!(pathfn::dirname(r"C:\a", w), "C:\\");
    assert_eq!(pathfn::splitext("a.b.TXT", w), ("a.b".to_string(), ".TXT".to_string()));
    assert_eq!(pathfn::splitext(".bashrc", w), (".bashrc".to_string(), String::new()));
    assert_eq!(pathfn::splitext(r"C:\a.b\c", w).1, "");
    assert!(pathfn::isabs(r"C:\a", w));
    assert!(pathfn::isabs(r"\\서버\공유\a", w));
    assert!(!pathfn::isabs(r"\a", w), "3.13 규칙 — 드라이브 없는 \\a 는 절대가 아니다");
    assert!(!pathfn::isabs("a/b", w));
    assert_eq!(pathfn::join(r"C:\a", "b", w), r"C:\a\b");
    assert_eq!(pathfn::join(r"C:\a", r"D:\b", w), r"D:\b");
    assert_eq!(pathfn::join(r"C:\a", r"\b", w), r"C:\b");
    assert_eq!(pathfn::abspath("x", r"C:\w", w), r"C:\w\x");
    assert_eq!(pathfn::splitdrive(r"\\서버\공유", w), (r"\\서버\공유".to_string(), String::new()));
    assert_eq!(pathfn::splitdrive(r"\\서버\공유\a", w), (r"\\서버\공유".to_string(), r"\a".to_string()));
}

#[test]
fn path_rules_posix() {
    let p = Flavor::Posix;
    assert_eq!(pathfn::normpath("/a//b/../c/", p), "/a/c");
    assert_eq!(pathfn::normpath("//a", p), "//a", "포직스는 맨 앞 두 개를 그대로 둔다");
    assert_eq!(pathfn::normpath("///a", p), "/a");
    assert_eq!(pathfn::basename("/a/b.txt", p), "b.txt");
    assert_eq!(pathfn::dirname("/a/b.txt", p), "/a");
    assert_eq!(pathfn::dirname("/a", p), "/");
    assert!(pathfn::isabs("/a", p));
    assert_eq!(pathfn::join("/a", "/b", p), "/b");
}

#[test]
fn expandvars_rules() {
    let get = |k: &str| match k {
        "A" => Some("값".to_string()),
        "B-C" => Some("대시".to_string()),
        _ => None,
    };
    assert_eq!(expandvars("%A%/x", &get), "값/x");
    assert_eq!(expandvars("$A/x", &get), "값/x");
    assert_eq!(expandvars("${A}/x", &get), "값/x");
    assert_eq!(expandvars("%NOPE%/x", &get), "%NOPE%/x", "모르는 이름은 그대로");
    assert_eq!(expandvars("$NOPE", &get), "$NOPE");
    assert_eq!(expandvars("${NOPE}", &get), "${NOPE}");
    assert_eq!(expandvars("100%%", &get), "100%");
    assert_eq!(expandvars("$$A", &get), "$A");
    assert_eq!(expandvars("'%A%' %A%", &get), "'%A%' 값", "작은따옴표 안은 펼치지 않는다");
    assert_eq!(expandvars("$B-C", &get), "대시", "ntpath 는 - 도 이름 글자");
    assert_eq!(expandvars("%A", &get), "%A");
    assert_eq!(expandvars("plain", &get), "plain");
}

#[test]
fn split_args_rules() {
    assert_eq!(split_args(r#"-a "b c" 'd e' f"#), ["-a", "b c", "d e", "f"]);
    assert_eq!(split_args("  "), Vec::<String>::new());
    assert_eq!(split_args(r#""x"y"#), ["xy"]);
}

// ════════════════════════════════════════════════════════════════════════
//  id·라벨·아이콘·보기 크기 (원본 ShortcutCoreTest)
// ════════════════════════════════════════════════════════════════════════
#[test]
fn ids_migrate_labels() {
    let _e = env();
    let raw = json!({"version": 1, "categories": [{"name": "가", "items": [
        {"name": "하나", "kind": "folder", "target": "C:/가짜"},
        {"name": "둘", "kind": "url", "target": "x.example.com", "badge": "둘셋넷",
         "label": "blue", "icon": {"kind": "badge", "text": "배지", "color": "#123456"}}]}]});
    let p = data_path().unwrap();
    std::fs::write(&p, serde_json::to_string(&raw).unwrap()).unwrap();
    let (d0, _w) = load(None, false);
    assert!(d0["categories"][0]["items"].as_array().unwrap().iter().all(|i| i.get("id").is_none()), "기본 읽기는 파일을 안 바꿈");
    let (mut d, _w) = load(None, true);
    let ids: Vec<String> = d["categories"][0]["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect();
    assert!(ids.iter().all(|i| i.starts_with('s') && i.len() == 9));
    let again: Vec<String> = load(None, false).0["categories"][0]["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids, again, "저장됨");
    let two = d["categories"][0]["items"][1].clone();
    assert_eq!(two["badge"], "둘셋");
    assert_eq!(two["icon"], json!({"kind": "badge", "text": "배지", "color": "#123456"}));
    assert_eq!(badge_of(&two).unwrap()["text"], "배지");
    assert_eq!(badge_of(&json!({"badge": "옛"})), Some(json!({"kind": "badge", "text": "옛", "color": null})));
    assert_eq!(badge_of(&json!({"icon": {"kind": "file", "path": "a"}, "badge": "옛"})), None);
    update_item(&mut d, 0, 1, &obj(json!({"name": "둘 고침", "kind": "url", "target": "y"})), None);
    assert_eq!(d["categories"][0]["items"][1]["id"], ids[1].as_str(), "고쳐도 id 그대로");
    assert_eq!(d["categories"][0]["items"][1]["label"], "blue", "편집 창이 안 준 키 유지");
    assert_eq!(d["categories"][0]["items"][1]["icon"]["text"], "배지");
    // 키가 null 이면 지운 것
    update_item(&mut d, 0, 1, &obj(json!({"name": "둘", "kind": "url", "target": "y", "label": null, "icon": null})), None);
    assert!(d["categories"][0]["items"][1].get("label").is_none());
    assert!(d["categories"][0]["items"][1].get("icon").is_none());
    duplicate_item(&mut d, 0, 0);
    assert_ne!(d["categories"][0]["items"][1]["id"], ids[0].as_str());
    assert_eq!(set_labels(&mut d, &[(0, 0), (0, 1)], Some("red")), 2);
    let hit: Vec<String> = filter_items(&d, "", "red").iter().map(|&(c, i)| d["categories"][c]["items"][i]["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(hit, ["하나", "하나 사본"]);
    assert_eq!(set_labels(&mut d, &[(0, 0)], Some("")), 1);
    assert!(d["categories"][0]["items"][0].get("label").is_none());
    assert_eq!(set_labels(&mut d, &[(0, 0)], None), 0, "이미 없으면 센 것 없음");
    assert_eq!(normalize_icon(Some(&json!({"kind": "file", "path": "", "copy": ""}))), None);
    assert_eq!(
        normalize_icon(Some(&json!({"kind": "file", "path": "a.dll", "index": "x", "copy": "../a.png"}))),
        Some(json!({"kind": "file", "path": "a.dll", "index": 0}))
    );
    assert_eq!(normalize_icon(Some(&json!({"kind": "badge", "text": "가", "color": "모름"}))).unwrap()["color"], "blue");
    assert_eq!(normalize_icon(Some(&json!({"kind": "badge", "text": "  ", "color": "red"}))), None);
    assert_eq!(
        normalize_icon(Some(&json!({"kind": "file", "path": "", "copy": "s0000abcd.png", "index": 3}))),
        Some(json!({"kind": "file", "path": "", "index": 3, "copy": "s0000abcd.png"}))
    );
}

#[test]
fn view_dims() {
    assert_eq!(view_tile("icons", "보통", 1.0), (40, 40, 24));
    assert_eq!(view_tile("icon_names", "보통", 1.0).0, 64);
    let l = view_tile("list", "보통", 1.0);
    assert_eq!((l.0, l.1), (170, 24));
    assert_eq!(view_tile("list", "크게", 2.0).0, (170.0 * 1.2 * 2.0) as i64);
    assert_eq!(view_tile("buttons", "보통", 1.0), (164, 92, 19));
    // 탭 순수 함수(tile_size) — k = 글자 크기 / 14
    assert_eq!(view_tile("buttons", "보통", 14.0 / 14.0), (164, 92, 19));
    assert_eq!(view_tile("buttons", "크게", 28.0 / 14.0), (412, 224, 48));
    assert_eq!(view_tile("buttons", "모름", 1.0), (164, 92, 19));
    // view_columns — 모든 보기가 열 수 설정을 따른다 / 자동은 (칸 폭 - 8) // (타일 폭 + 간격)
    for v in VIEWS {
        assert_eq!(columns_for("3", 1000.0, 40.0, 6.0, 8.0), 3, "{v}");
    }
    assert_eq!(columns_for("자동", 700.0, 170.0, 10.0, 8.0), 3);
    assert_eq!(columns_for("자동", 700.0, 40.0, 6.0, 8.0), 15);
    assert_eq!(columns_for("2", 700.0, 164.0, 10.0, 8.0), 2);
}

#[test]
fn ids_unique_and_icon_copy_name() {
    let mut d = json!({"categories": [{"name": "A", "items": [
        {"name": "x", "kind": "file", "id": "s00000001"}, {"name": "y", "kind": "file", "id": "s00000001"}, {"name": "z", "kind": "file"}]}]});
    assert_eq!(ensure_ids(&mut d), 2, "겹침·없음 둘을 새로 붙임");
    assert_eq!(all_ids(&d).len(), 3);
    assert_eq!(d["categories"][0]["items"][0]["id"], "s00000001", "먼저 나온 것이 유지");
    let mut seq = vec![7u32, 7, 9].into_iter();
    let taken: HashSet<String> = ["s00000007".to_string()].into();
    assert_eq!(new_item_id_with(&taken, &mut || seq.next().unwrap()), "s00000009");
    assert!(is_copy_name("s0000abcd.png") && !is_copy_name("../a.png") && !is_copy_name("a.PNG") && !is_copy_name(".png"));
    assert!(is_id("s0123abcf") && !is_id("s0123ABCF") && !is_id("0123abcf") && !is_id("s0123abc"));
    assert!(is_hex("#12aBcd") && !is_hex("#12abc") && !is_hex("12abcdef"));
}

// ════════════════════════════════════════════════════════════════════════
//  화면이 부르는 편집 동작 (ops) — 끌어 옮기기 기대값은 원본 탭 시험의 ABCD
// ════════════════════════════════════════════════════════════════════════
fn abcd() -> (Value, Vec<String>) {
    let abcd_items: Vec<Value> = ["A", "B", "C", "D"].iter().map(|n| item(n, "folder", "C:/가짜")).collect();
    let mut d = json!({"categories": [{"name": "가", "items": abcd_items}, {"name": "나", "items": []}]});
    ensure_ids(&mut d);
    let ids = d["categories"][0]["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_string()).collect();
    (d, ids)
}

fn letters(d: &Value, ci: usize) -> String {
    names(d, ci).concat()
}

#[test]
fn move_ids_drag_cases() {
    let (mut d, ids) = abcd();
    // B 를 A 뒤에 놓으면 제자리 — A 다음 형제(C) 앞으로 = B 가 이미 거기
    assert_eq!(move_ids(&mut d, &[ids[1].clone()], 0, Some(&ids[2])), 1);
    assert_eq!(letters(&d, 0), "ABCD");
    // B·D 를 같이 끌어 A 뒤(= C 앞)에 — 고른 순서대로
    assert_eq!(move_ids(&mut d, &[ids[1].clone(), ids[3].clone()], 0, Some(&ids[2])), 2);
    assert_eq!(letters(&d, 0), "ABDC");
    // 고른 순서 그대로(D 먼저)
    let (mut d, ids) = abcd();
    assert_eq!(move_ids(&mut d, &[ids[3].clone(), ids[0].clone()], 0, None), 2);
    assert_eq!(letters(&d, 0), "BCDA", "앞 id 가 먼저 들어간다 — 끝으로");
    // 다른 카테고리 끝으로
    let (mut d, ids) = abcd();
    assert_eq!(move_ids(&mut d, &[ids[0].clone(), ids[2].clone()], 1, None), 2);
    assert_eq!((letters(&d, 0), letters(&d, 1)), ("BD".to_string(), "AC".to_string()));
    // 앞 기준이 옮기는 것이면 끝으로
    let (mut d, ids) = abcd();
    assert_eq!(move_ids(&mut d, &[ids[0].clone()], 0, Some(&ids[0])), 1);
    assert_eq!(letters(&d, 0), "BCDA");
    // 없는 카테고리·없는 id 는 0
    assert_eq!(move_ids(&mut d, &["s00000000".into()], 0, None), 0);
    assert_eq!(move_ids(&mut d, &[ids[1].clone()], 9, None), 0);
}

#[test]
fn ops_apply() {
    let (mut d, ids) = abcd();
    let run = |d: &mut Value, v: Value| apply_op(d, &serde_json::from_value::<Op>(v).expect("동작"), Flavor::Posix);
    assert_eq!(run(&mut d, json!({"op": "set_option", "key": "size", "value": "작게"})), json!(true));
    assert_eq!(d["size"], "작게");
    assert_eq!(run(&mut d, json!({"op": "set_option", "key": "size", "value": "거대"})), json!(false));
    assert_eq!(d["size"], "작게");
    run(&mut d, json!({"op": "set_option", "key": "columns", "value": "9"}));
    assert_eq!(d["columns"], "자동");
    run(&mut d, json!({"op": "set_option", "key": "columns", "value": "4"}));
    assert_eq!(d["columns"], "4");
    assert_eq!(run(&mut d, json!({"op": "add_item", "ci": 1, "item": item("새", "file", "x"), "index": null})), json!({"ci": 1, "ii": 0}));
    assert_eq!(run(&mut d, json!({"op": "move_item", "ci": 0, "ii": 0, "delta": 1})), json!(1));
    assert_eq!(letters(&d, 0), "BACD");
    assert_eq!(run(&mut d, json!({"op": "move_item_to", "ci": 0, "ii": 0, "cj": 1})), json!({"ci": 1, "ii": 1}));
    assert_eq!(run(&mut d, json!({"op": "duplicate_item", "ci": 1, "ii": 1})), json!(2));
    assert_eq!(run(&mut d, json!({"op": "delete_item", "ci": 1, "ii": 2}))["name"], "B 사본");
    assert_eq!(run(&mut d, json!({"op": "delete_item", "ci": 1, "ii": 9})), Value::Null);
    assert_eq!(run(&mut d, json!({"op": "set_labels", "keys": [[0, 0], [0, 1]], "label": "green"})), json!(2));
    assert_eq!(run(&mut d, json!({"op": "set_labels", "keys": [[0, 0]], "label": null})), json!(1));
    assert_eq!(run(&mut d, json!({"op": "add_category", "name": "다"})), json!(2));
    assert_eq!(run(&mut d, json!({"op": "rename_category", "ci": 2, "name": "라"})), json!(true));
    assert_eq!(run(&mut d, json!({"op": "move_category", "ci": 2, "delta": -1})), json!(1));
    assert_eq!(run(&mut d, json!({"op": "move_category_to", "ci": 1, "cj": 0})), json!(0));
    assert_eq!(d["categories"][0]["name"], "라");
    assert_eq!(run(&mut d, json!({"op": "delete_category", "ci": 0}))["name"], "라");
    assert_eq!(run(&mut d, json!({"op": "delete_category", "ci": 9})), Value::Null);
    let id1 = d["categories"][0]["items"][1]["id"].as_str().unwrap().to_string();
    assert_eq!(run(&mut d, json!({"op": "move_ids", "ids": [id1], "cj": 1, "before_id": null})), json!(1));
    assert_eq!(run(&mut d, json!({"op": "none"})), Value::Null);
    // 아이콘
    assert_eq!(run(&mut d, json!({"op": "set_icon", "ci": 0, "ii": 0, "icon": {"kind": "badge", "text": "가나다", "color": "red"}})), json!(true));
    assert_eq!(d["categories"][0]["items"][0]["icon"], json!({"kind": "badge", "text": "가나", "color": "red"}));
    assert_eq!(run(&mut d, json!({"op": "set_icon", "ci": 0, "ii": 0, "icon": null})), json!(true));
    assert!(d["categories"][0]["items"][0].get("icon").is_none());
    assert_eq!(run(&mut d, json!({"op": "set_icon", "ci": 9, "ii": 0, "icon": null})), json!(false));
    let _ = ids;
    // 끌어놓은 경로
    let r = run(&mut d, json!({"op": "add_paths", "paths": ["/가짜/a.txt", "", "/가짜/b.txt"], "ci": 1}));
    assert_eq!(r, json!({"ci": 1, "n": 2}));
    assert!(serde_json::from_value::<Op>(json!({"op": "모름"})).is_err());
}

// ════════════════════════════════════════════════════════════════════════
//  PNG (원본 test_drawbom_v060 PngTest)
// ════════════════════════════════════════════════════════════════════════
fn rgba_pattern(w: u32, h: u32) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..h {
        for x in 0..w {
            v.extend_from_slice(&[((x * 37) % 256) as u8, ((y * 53) % 256) as u8, ((x * y) % 256) as u8, if (x + y) % 3 != 0 { 255 } else { 128 }]);
        }
    }
    v
}

/// 시험용 PNG 만들기 설정 — 기본은 8bit RGBA·인터레이스 없음.
struct Spec<'a> {
    ctype: u8,
    plte: Option<&'a [u8]>,
    trns: Option<&'a [u8]>,
    depth: u8,
    interlace: u8,
}

impl Default for Spec<'_> {
    fn default() -> Self {
        Spec { ctype: 6, plte: None, trns: None, depth: 8, interlace: 0 }
    }
}

fn mk_png(w: u32, h: u32, raw: &[u8], sp: &Spec) -> Vec<u8> {
    let mut out = png::SIGNATURE.to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[sp.depth, sp.ctype, 0, 0, sp.interlace]);
    png::chunk(&mut out, b"IHDR", &ihdr);
    if let Some(p) = sp.plte {
        png::chunk(&mut out, b"PLTE", p);
    }
    if let Some(t) = sp.trns {
        png::chunk(&mut out, b"tRNS", t);
    }
    png::chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(raw, 6));
    png::chunk(&mut out, b"IEND", b"");
    out
}

#[test]
fn png_roundtrip_and_filters() {
    let e = env();
    let (w, h) = (7u32, 5u32);
    let px = rgba_pattern(w, h);
    let p = png::write_png(&e.tmp.path().join("a.png"), w, h, &px).unwrap();
    assert_eq!(png::read_png(&p).unwrap(), (w, h, px.clone()));
    let stride = (w * 4) as usize;
    for ft in 0..5u8 {
        let mut raw: Vec<u8> = Vec::new();
        let mut prev = vec![0u8; stride];
        for y in 0..h as usize {
            let line = &px[y * stride..(y + 1) * stride];
            raw.push(ft);
            for x in 0..stride {
                let a = if x >= 4 { line[x - 4] as i32 } else { 0 };
                let b = prev[x] as i32;
                let c = if x >= 4 { prev[x - 4] as i32 } else { 0 };
                let pred = match ft {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => (a + b) >> 1,
                    _ => {
                        let pp = a + b - c;
                        let (pa, pb, pc) = ((pp - a).abs(), (pp - b).abs(), (pp - c).abs());
                        if pa <= pb && pa <= pc {
                            a
                        } else if pb <= pc {
                            b
                        } else {
                            c
                        }
                    }
                };
                raw.push((line[x] as i32 - pred) as u8);
            }
            prev = line.to_vec();
        }
        assert_eq!(png::decode_png(&mk_png(w, h, &raw, &Spec::default())).unwrap(), (w, h, px.clone()), "필터 {ft}");
    }
}

#[test]
fn png_other_color_types() {
    let rgb = [0u8, 10, 20, 30, 40, 50, 60]; // 줄 필터 0 + RGB 2픽셀
    assert_eq!(png::decode_png(&mk_png(2, 1, &rgb, &Spec { ctype: 2, ..Default::default() })).unwrap().2, [10, 20, 30, 255, 40, 50, 60, 255]);
    let gray = [0u8, 7, 200];
    assert_eq!(png::decode_png(&mk_png(2, 1, &gray, &Spec { ctype: 0, ..Default::default() })).unwrap().2, [7, 7, 7, 255, 200, 200, 200, 255]);
    let pal = [0u8, 1, 0];
    let out = png::decode_png(&mk_png(2, 1, &pal, &Spec { ctype: 3, plte: Some(&[1, 2, 3, 9, 8, 7]), trns: Some(&[255, 0]), ..Default::default() })).unwrap().2;
    assert_eq!(out, [9, 8, 7, 0, 1, 2, 3, 255]);
    let ga = [0u8, 100, 50, 200, 255]; // 회색+알파 2픽셀
    assert_eq!(png::decode_png(&mk_png(2, 1, &ga, &Spec { ctype: 4, ..Default::default() })).unwrap().2, [100, 100, 100, 50, 200, 200, 200, 255]);
}

#[test]
fn png_rejects() {
    assert!(png::decode_png(b"not a png").is_err());
    assert!(png::decode_png(&mk_png(2, 2, &[0u8; 40], &Spec { depth: 16, ..Default::default() })).is_err(), "16bit 은 해석 못 함");
    assert!(png::decode_png(&mk_png(2, 2, &[0u8; 40], &Spec { interlace: 1, ..Default::default() })).is_err(), "인터레이스는 해석 못 함");
    // 크기가 모자란 자료
    assert!(png::decode_png(&mk_png(4, 4, &[0u8; 5], &Spec::default())).is_err());
}

#[test]
fn png_encode_known_bytes_and_fit() {
    let b = png::encode_png(1, 1, &[1, 2, 3, 4]).unwrap();
    assert_eq!(&b[..8], &png::SIGNATURE);
    assert_eq!(&b[b.len() - 12..], &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82], "IEND 와 그 CRC");
    assert_eq!(png::decode_png(&b).unwrap(), (1, 1, vec![1, 2, 3, 4]));
    assert!(png::encode_png(2, 2, &[0; 3]).is_err());
    assert_eq!(png::fit_size(3200, 1600, png::DISPLAY_MAX), (1600, 800));
    assert_eq!(png::fit_size(100, 50, png::DISPLAY_MAX), (100, 50));
    let (w, h, px) = png::fit_rgba(40, 20, &rgba_pattern(40, 20), 10);
    assert_eq!((w, h, px.len()), (10, 5, 10 * 5 * 4));
    assert_eq!(png::base64(b"Man"), "TWFu");
    assert_eq!(png::base64(b"Ma"), "TWE=");
    assert_eq!(png::base64(b"M"), "TQ==");
    assert!(png::data_url(&b).starts_with("data:image/png;base64,"));
}

// ════════════════════════════════════════════════════════════════════════
//  아이콘 (가짜 IconBackend — 윈도 실물은 확인 못 한 것으로 따로 적는다)
// ════════════════════════════════════════════════════════════════════════
struct FakeIcons {
    count: u32,
    calls: RefCell<Vec<String>>,
}

impl IconBackend for FakeIcons {
    fn count(&self, path: &str) -> u32 {
        self.calls.borrow_mut().push(format!("count {path}"));
        self.count
    }
    fn extract(&self, path: &str, index: u32, size: u32) -> Option<Rgba> {
        self.calls.borrow_mut().push(format!("extract {path} {index} {size}"));
        (index < self.count).then(|| Rgba { w: size, h: size, data: rgba_pattern(size, size) })
    }
    fn shell_icon(&self, path: &str) -> Option<Rgba> {
        self.calls.borrow_mut().push(format!("shell {path}"));
        Some(Rgba { w: 2, h: 2, data: vec![255; 16] })
    }
}

fn fake_icons(count: u32) -> FakeIcons {
    FakeIcons { count, calls: RefCell::new(Vec::new()) }
}

#[test]
fn scan_items_status_and_shell_icons() {
    let x = files();
    let b = fake_icons(3);
    let gone = s(&x.e.tmp.path().join("없음"));
    let entries = vec![
        ("a".to_string(), it("folder", &x.dir, "", "")),
        ("b".to_string(), it("file", &gone, "", "")),
        ("c".to_string(), it("url", "example.com", "", "")),
        ("d".to_string(), it("file", &x.dir, "", "")), // 폴더인데 file → warn → 아이콘 있음
        ("e".to_string(), it("cmd", "echo", "", "")),
    ];
    let out = icons::scan_items(&entries, true, &b, CUR, &env_get);
    let st: Vec<(&str, &str, bool)> = out.iter().map(|o| (o.key.as_str(), o.status.state, o.icon.is_some())).collect();
    assert_eq!(st, [("a", "ok", true), ("b", "bad", false), ("c", "na", false), ("d", "warn", true), ("e", "ok", false)]);
    let shells: Vec<String> = b.calls.borrow().iter().filter(|c| c.starts_with("shell ")).cloned().collect();
    assert_eq!(shells.len(), 2);
    b.calls.borrow_mut().clear();
    let out = icons::scan_items(&entries, false, &b, CUR, &env_get); // 아이콘 끄면 상태만
    assert!(out.iter().all(|o| o.icon.is_none()));
    assert!(b.calls.borrow().is_empty());
}

#[test]
fn icon_info_thumbs_apply() {
    let e = env();
    let b = fake_icons(300);
    assert_eq!(icons::icon_info("C:/가짜/a.dll", &b), IconInfo::Count(300));
    let thumbs = icons::icon_thumbs("C:/가짜/a.dll", 230, 40, &b);
    assert_eq!(thumbs.len(), 10, "격자는 240 개까지");
    assert!(thumbs.iter().all(|t| t.as_deref().is_some_and(|u| u.starts_with("data:image/png;base64,"))));
    assert!(b.calls.borrow().iter().any(|c| c == "extract C:/가짜/a.dll 230 32"));
    // PNG 파일 안내
    let pngp = e.tmp.path().join("p.png");
    png::write_png(&pngp, 3, 2, &rgba_pattern(3, 2)).unwrap();
    assert_eq!(icons::icon_info(&s(&pngp), &b), IconInfo::Png { w: 3, h: 2 });
    let badp = e.tmp.path().join("q.png");
    std::fs::write(&badp, b"x").unwrap();
    assert!(matches!(icons::icon_info(&s(&badp), &b), IconInfo::PngBad(_)));
    // 적용 — 48px 로 꺼내 사본 저장, id 가 없으면 새로
    let dir = e.tmp.path().join("icons");
    std::fs::create_dir(&dir).unwrap();
    let data = json!({"categories": []});
    let (icon, sid) = icons::apply_file_icon(&data, Some("s000000a1"), "C:/가짜/a.dll", 4, &b, &dir).unwrap();
    assert_eq!(sid, "s000000a1");
    assert_eq!(icon, json!({"kind": "file", "path": "C:/가짜/a.dll", "index": 4, "copy": "s000000a1.png"}));
    assert!(b.calls.borrow().iter().any(|c| c == "extract C:/가짜/a.dll 4 48"));
    let saved = png::read_png(&dir.join("s000000a1.png")).unwrap();
    assert_eq!((saved.0, saved.1), (48, 48));
    let (_icon, sid2) = icons::apply_file_icon(&data, None, "C:/가짜/a.dll", 0, &b, &dir).unwrap();
    assert!(is_id(&sid2) && dir.join(format!("{sid2}.png")).is_file());
    // 못 꺼내는 번호
    let err = icons::apply_file_icon(&data, None, "C:/가짜/a.dll", 999, &b, &dir).unwrap_err();
    assert_eq!(err, "이 번호의 아이콘을 꺼내지 못했습니다");
    // PNG 파일은 128 안으로 줄여 사본
    let big = e.tmp.path().join("big.png");
    png::write_png(&big, 300, 100, &vec![200u8; 300 * 100 * 4]).unwrap();
    let (_i, sid3) = icons::apply_file_icon(&data, Some("s000000b2"), &s(&big), 0, &b, &dir).unwrap();
    let r = png::read_png(&dir.join(format!("{sid3}.png"))).unwrap();
    assert_eq!((r.0, r.1), (128, 43));
    // 저장된 사본은 읽어 화면으로
    assert!(icons::copy_data_url(&dir.join("s000000a1.png")).unwrap().starts_with("data:image/png;base64,"));
    assert!(icons::copy_data_url(&dir.join("없음.png")).is_none());
}

#[test]
fn icon_summary_text() {
    let label = |c: &str| (c == "red").then(|| "빨강".to_string());
    assert_eq!(icons::icon_summary(None, &label, Flavor::Win), "기본(셸 아이콘)");
    assert_eq!(icons::icon_summary(Some(&json!({"kind": "badge", "text": "가", "color": "red"})), &label, Flavor::Win), "글자 배지 '가' (빨강)");
    assert_eq!(icons::icon_summary(Some(&json!({"kind": "badge", "text": "가", "color": "#123456"})), &label, Flavor::Win), "글자 배지 '가' (#123456)");
    assert_eq!(icons::icon_summary(Some(&json!({"kind": "file", "path": r"C:\a\b.dll", "index": 4})), &label, Flavor::Win), "파일 아이콘: b.dll #4");
    assert_eq!(icons::icon_summary(Some(&json!({"kind": "file", "path": "x.png", "index": 0})), &label, Flavor::Win), "파일 아이콘: x.png");
    assert!(icons::system_libraries().iter().all(|l| l.contains("System32")) && icons::system_libraries()[0].ends_with("shell32.dll"));
}
