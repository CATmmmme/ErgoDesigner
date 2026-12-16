//! 도면 수정 시험 — 원본 `tests/test_drawbom_v1430_dwgedit_rules.py`·`test_drawbom_v1420_dwgedit.py`·`..._acad.py` 의 기대값을 옮김.
//! AutoCAD·cadbridge 없이 돈다(가짜 [`Env`]). 표본 도면은 지어낸 바이트: 파일 머리 6글자 + cadbridge JSON 모양의 글.
//! 가짜 콘솔은 스크립트의 `(dwe-end … "<연 도면 이름>_out.rec" … "<연 도면 이름>_out.dwg")` 를 보고 연 도면 옆에
//! 결과(머리 AC1015 + 시험이 정한 '고친 뒤' JSON)와 LISP 기록(끝 줄 `end 1` 포함)을 쓴다. 규칙 파일은 임시 폴더에만 쓴다.
//!
//! 못 옮긴 시험(까닭은 docs/tools/dwg_edit.md): 다른 프로세스가 실행 잠금을 쥔 시험 둘·죽은 프로세스 잠금 시험(자식 프로세스 필요 — 같은 프로세스 잠금 시험만 옮김),
//! 미리 놓인 하드링크 시험 셋(`tempfile.mkdtemp` 바꿔치기 — 새 파일만 만드는 복사·스크립트 시험으로 대신), 복사 도중 끊김·엑셀 저장 실패·`os.rename` 실패(바꿔칠 자리 없음),
//! 실제 AutoCAD 콘솔 통합 시험(`test_drawbom_v1420_dwgedit_acad.py` — 콘솔 없음).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Value};
use tempfile::TempDir;

use super::acad::{self, Env};
use super::pipeline::{self, DwgError, Job, NoJob, RunOptions, RunResult};
use super::rulekinds::{self, Kind, KindSel, NEW_FORMAT, NO_REC};
use super::rules::{self as R, TextRule};
use super::saveas;
use crate::testutil::EnvGuard;
use crate::tools::bom_check::dwg::RunError;

// ---------- 표본 ----------

fn layer(name: &str, color: i64, lt: &str, locked: bool) -> Value {
    json!({"name": name, "color": color, "linetype": lt, "on": true, "frozen": false, "locked": locked})
}

fn lay(name: &str) -> Value {
    layer(name, 7, "Continuous", false)
}

fn lay_c(name: &str, color: i64) -> Value {
    layer(name, color, "Continuous", false)
}

fn ent(handle: &str, layer: &str) -> Value {
    json!({"type": "LINE", "handle": handle, "layer": layer, "color": "BYLAYER", "linetype": "BYLAYER"})
}

fn text(s: &str, kind: &str, handle: &str) -> Value {
    let mut e = json!({"type": kind, "handle": handle, "layer": "0", "color": "BYLAYER", "linetype": "BYLAYER"});
    if kind == "MTEXT" {
        let plain = Regex::new(r"\\[A-Za-z][^;]*;|[{}]").unwrap().replace_all(s, "").into_owned();
        e["raw"] = json!(s);
        e["text"] = json!(plain);
    } else {
        e["text"] = json!(s);
    }
    e
}

fn tx(s: &str) -> Value {
    text(s, "TEXT", &format!("t_{s}"))
}

fn mtx(s: &str) -> Value {
    text(s, "MTEXT", &format!("m_{s}"))
}

fn drawing(layers: &[Value], ents: &[Value], blocks: &[Value]) -> Value {
    let mut ls = vec![lay("0")];
    ls.extend(layers.iter().cloned());
    json!({"version": "AC1015", "layers": ls, "modelspace": ents, "blocks": [{"name": "BLK", "base": [0, 0, 0], "flags": 0, "entities": blocks}]})
}

fn lay_rules() -> Value {
    json!({"레이어": [{"이름": "old1", "새_이름": "NEW1"}, {"이름": "A", "새_이름": "TARGET", "색": 5}, {"이름": "한글", "선_종류": "CENTER"}]})
}

fn txt_rules() -> Value {
    json!({"글자": [{"찾기": "abc", "바꾸기": "DEF", "일치": "완전"}, {"찾기": "가나", "바꾸기": "다라", "일치": "부분"}]})
}

fn lay_src() -> Value {
    drawing(
        &[lay("OLD1"), lay_c("TARGET", 2), layer("a", 4, "Continuous", true), lay_c("한글", 3), lay_c("A21", 1)],
        &[ent("h1", "OLD1"), ent("h2", "a"), ent("h3", "A21")],
        &[ent("h4", "a")],
    )
}

/// LAY_RULES 를 다 적용한 상태(개체 레이어도).
fn fixed_layers(data: &Value) -> Value {
    let mv = |e: &Value| -> Value {
        let mut e = e.clone();
        let l = e["layer"].as_str().unwrap_or("").to_string();
        e["layer"] = json!(match l.as_str() {
            "OLD1" => "NEW1".to_string(),
            "a" => "TARGET".to_string(),
            _ => l,
        });
        e
    };
    let out = drawing(&[lay("NEW1"), lay_c("TARGET", 5), layer("한글", 3, "CENTER", false), lay_c("A21", 1)], &[], &[]);
    let mut d = data.clone();
    d["layers"] = out["layers"].clone();
    d["modelspace"] = json!(data["modelspace"].as_array().unwrap().iter().map(mv).collect::<Vec<_>>());
    d["blocks"] = json!(data["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            let mut b = b.clone();
            b["entities"] = json!(b["entities"].as_array().unwrap().iter().map(mv).collect::<Vec<_>>());
            b
        })
        .collect::<Vec<_>>());
    d
}

const R2000: &str = "R2000 (AC1015)";

fn write_dwg(path: &Path, data: &Value, head: &[u8]) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut b = head.to_vec();
    b.extend(serde_json::to_vec(data).unwrap());
    fs::write(path, b).unwrap();
    path.to_path_buf()
}

fn dw(path: &Path, data: &Value) -> PathBuf {
    write_dwg(path, data, b"AC1015")
}

fn fake_read(path: &Path) -> Result<Value, String> {
    let b = fs::read(path).map_err(|e| e.to_string())?;
    if b.len() < 6 || &b[..6] != b"AC1015" {
        return Err("cadbridge 로 읽지 못했습니다: R2004 이후 형식".into());
    }
    serde_json::from_slice(&b[6..]).map_err(|e| e.to_string())
}

fn utf16(s: &str) -> Vec<u8> {
    let mut v = vec![0xff, 0xfe];
    for u in s.encode_utf16() {
        v.extend(u.to_le_bytes());
    }
    v
}

/// 시험이 정한 '고친 뒤' JSON 과 LISP 기록.
type After = Box<dyn Fn(&Value) -> Value + Send + Sync>;

enum RecOut {
    None,
    Map(Vec<(&'static str, i64)>),
    Text(String),
}

struct Lisp {
    after: After,
    rec: RecOut,
}

type CopyHook = Box<dyn Fn(&Path) + Send + Sync>;

#[derive(Default)]
struct Fake {
    exe: PathBuf,
    /// 저장 형식 바꾸기용 콘솔 모드: ok · bad(AC1018 로 저장) · tiny(머리 6바이트만) · code(저장하고 종료 코드 1) · nosave · timeout
    mode: Mutex<String>,
    lisp: Mutex<Option<Lisp>>,
    /// `readable` 결과: Some(Some("")) = 읽힘(기본) · Some(Some(글)) = 실패 · Some(None)/None = 변환기 없음
    readable: Mutex<Option<Option<String>>>,
    read_error_out: AtomicBool,
    read_error_all: Mutex<Option<String>>,
    calls: Mutex<Vec<(PathBuf, String)>>,
    listings: Mutex<Vec<Vec<String>>>,
    fail_saves: Mutex<Vec<usize>>,
    fail_all_saves: AtomicBool,
    on_copy: Mutex<Option<CopyHook>>,
}

impl Fake {
    fn new(exe: &Path) -> Fake {
        Fake { exe: exe.to_path_buf(), mode: Mutex::new("ok".into()), ..Fake::default() }
    }

    fn calls(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    fn set_readable(&self, r: Option<&str>) {
        *self.readable.lock().unwrap() = Some(r.map(str::to_string));
    }
}

impl Env for Fake {
    fn read_drawing(&self, path: &Path) -> Result<Value, String> {
        if let Some(e) = self.read_error_all.lock().unwrap().clone() {
            return Err(e);
        }
        if self.read_error_out.load(Ordering::SeqCst) && path.file_name().is_some_and(|n| n.to_string_lossy().ends_with("_out.dwg")) {
            return Err("cadbridge 로 읽지 못했습니다: 잠깐 실패".into());
        }
        fake_read(path)
    }

    fn readable(&self, _path: &Path, _work: &Path) -> Option<String> {
        match self.readable.lock().unwrap().clone() {
            None => Some(String::new()),
            Some(r) => r,
        }
    }

    fn console_path(&self, _configured: Option<&str>) -> Option<PathBuf> {
        Some(self.exe.clone())
    }

    fn run(&self, cmd: &[String], _timeout: Duration) -> Result<(i32, Vec<u8>), RunError> {
        let (dwgp, scr) = (PathBuf::from(&cmd[2]), PathBuf::from(&cmd[4]));
        let body = fs::read_to_string(&scr).unwrap();
        self.calls.lock().unwrap().push((dwgp.clone(), body.clone()));
        let mut names: Vec<String> = fs::read_dir(dwgp.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        self.listings.lock().unwrap().push(names);
        let stem = dwgp.file_stem().unwrap().to_string_lossy().into_owned();
        let dir = dwgp.parent().unwrap().to_path_buf();
        if let Some(l) = self.lisp.lock().unwrap().as_ref() {
            let re = Regex::new(r#"\(dwe-end \(strcat \(getvar "DWGPREFIX"\) "(\w+)\.rec"\) \(strcat \(getvar "DWGPREFIX"\) "(\w+)\.dwg"\)\)"#).unwrap();
            let m = re.captures(&body).expect("dwe-end 줄");
            assert_eq!(&m[2], format!("{stem}_out"));
            let before: Value = serde_json::from_slice(&fs::read(&dwgp).unwrap()[6..]).unwrap();
            dw(&dir.join(format!("{}.dwg", &m[2])), &(l.after)(&before));
            let rec_path = dir.join(format!("{}.rec", &m[1]));
            match &l.rec {
                RecOut::None => {}
                RecOut::Text(t) => fs::write(rec_path, t).unwrap(),
                RecOut::Map(kv) => fs::write(rec_path, kv.iter().map(|(k, v)| format!("{k} {v}\n")).collect::<String>() + "end 1\n").unwrap(),
            }
            return Ok((0, utf16("Command:\n")));
        }
        let mode = self.mode.lock().unwrap().clone();
        if mode == "timeout" {
            return Err(RunError::Timeout);
        }
        let want = format!("(command \"_.SAVEAS\" \"2000\" (strcat (getvar \"DWGPREFIX\") \"{stem}_out.dwg\"))");
        if mode == "nosave" || !body.lines().any(|l| l == want) {
            return Ok((0, utf16("; error: 가짜 실패\n")));
        }
        let out = dir.join(format!("{stem}_out.dwg"));
        let src = fs::read(&dwgp).unwrap();
        if mode == "tiny" {
            fs::write(&out, b"AC1015").unwrap();
        } else {
            let mut b = if mode == "bad" { b"AC1018".to_vec() } else { b"AC1015".to_vec() };
            b.extend(&src[6..]);
            fs::write(&out, b).unwrap();
        }
        Ok((i32::from(mode == "code"), utf16("Command: _.SAVEAS\n")))
    }

    fn save_state_hook(&self, nth: usize) -> Result<(), String> {
        if self.fail_all_saves.load(Ordering::SeqCst) {
            return Err("디스크 가득(가짜)".into());
        }
        if self.fail_saves.lock().unwrap().contains(&nth) {
            return Err("확정 저장 실패(가짜)".into());
        }
        Ok(())
    }

    fn after_copy(&self, src: &Path) {
        if let Some(f) = self.on_copy.lock().unwrap().as_ref() {
            f(src);
        }
    }
}

/// 몇 번 확인을 통과시킨 뒤 중지하는 가짜 [`Job`](원본 `FakeJob.cancel_after`).
struct FakeJob {
    cancel_after: Option<usize>,
    checks: Mutex<usize>,
    logs: Mutex<Vec<String>>,
    last_progress: Mutex<f64>,
}

impl FakeJob {
    fn new(cancel_after: Option<usize>) -> FakeJob {
        FakeJob { cancel_after, checks: Mutex::new(0), logs: Mutex::new(vec![]), last_progress: Mutex::new(0.0) }
    }
}

impl Job for FakeJob {
    fn progress(&self, frac: f64, _text: &str) {
        *self.last_progress.lock().unwrap() = frac;
    }
    fn log(&self, msg: &str) {
        self.logs.lock().unwrap().push(msg.to_string());
    }
    fn cancelled(&self) -> bool {
        let mut c = self.checks.lock().unwrap();
        *c += 1;
        self.cancel_after.is_some_and(|n| *c > n)
    }
}

struct Base {
    _tmp: TempDir,
    root: PathBuf,
    src: PathBuf,
    out: PathBuf,
    env: Fake,
}

impl Base {
    fn new() -> Base {
        let tmp = tempfile::tempdir().unwrap();
        let root = pipeline::plain(tmp.path()); // 제품과 같은 모양(윈도 `\\?\` 접두 없음)
        let (src, out) = (root.join("src"), root.join("out"));
        fs::create_dir(&src).unwrap();
        let exe = root.join("fake_accoreconsole.exe");
        fs::write(&exe, b"").unwrap();
        let env = Fake::new(&exe);
        Base { _tmp: tmp, root, src, out, env }
    }

    fn opts(&self) -> RunOptions {
        RunOptions { workers: Some(1), console: Some(self.env.exe.to_string_lossy().into_owned()), ..RunOptions::default() }
    }

    fn lisp(&self, after: impl Fn(&Value) -> Value + Send + Sync + 'static, rec: RecOut) {
        *self.env.lisp.lock().unwrap() = Some(Lisp { after: Box::new(after), rec });
    }

    fn run(&self, sel: KindSel, rules: Option<&Value>, out: Option<&Path>) -> Result<RunResult, DwgError> {
        pipeline::run(&self.env, &NoJob, &self.src, out.unwrap_or(&self.out), sel, rules, &self.opts())
    }

    fn run_kind(&self, sel: KindSel, rules: &Value, out: Option<&Path>) -> RunResult {
        self.run(sel, Some(rules), out).unwrap()
    }

    fn run_edit(&self) -> RunResult {
        self.run(KindSel::SaveAs, None, None).unwrap()
    }

    fn run_edit_with(&self, job: &dyn Job, workers: usize, src: Option<&Path>, out: Option<&Path>) -> Result<RunResult, DwgError> {
        let opts = RunOptions { workers: Some(workers), ..self.opts() };
        pipeline::run(&self.env, job, src.unwrap_or(&self.src), out.unwrap_or(&self.out), KindSel::SaveAs, None, &opts)
    }
}

fn dwg(path: &Path, head: &[u8], body: &[u8]) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut b = head.to_vec();
    b.extend([0u8; 10]);
    let body = if body.is_empty() { path.file_name().unwrap().to_string_lossy().into_owned().into_bytes() } else { body.to_vec() };
    for _ in 0..5 {
        b.extend(&body);
    }
    fs::write(path, b).unwrap();
    path.to_path_buf()
}

fn errors(data: &Value) -> String {
    R::validate(data).expect_err("틀린 규칙이어야 함").0
}

fn folder_err<T: std::fmt::Debug>(r: Result<T, DwgError>) -> String {
    match r {
        Err(DwgError::Folder(m)) => m,
        other => panic!("FolderError 여야 함: {other:?}"),
    }
}

fn rec_of<'a>(res: &'a RunResult, rel: &str) -> &'a pipeline::Rec {
    res.rec(rel).unwrap_or_else(|| panic!("기록 없음: {rel}"))
}

fn rs<'a>(rec: &'a pipeline::Rec, k: &str) -> &'a str {
    rec.get(k).and_then(Value::as_str).unwrap_or("")
}

fn ri(rec: &pipeline::Rec, k: &str) -> i64 {
    rec.get(k).and_then(Value::as_i64).unwrap_or(-999)
}

fn snapshot(root: &Path) -> HashMap<String, String> {
    use sha2::{Digest, Sha256};
    let mut out = HashMap::new();
    fn walk(base: &Path, dir: &Path, out: &mut HashMap<String, String>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                out.insert(rel, "폴더".into());
                walk(base, &p, out);
            } else {
                out.insert(rel, Sha256::digest(fs::read(&p).unwrap()).iter().map(|b| format!("{b:02x}")).collect());
            }
        }
    }
    walk(root, root, &mut out);
    out
}

fn rows(rs: &[(&str, &str, &str)]) -> Vec<TextRule> {
    R::validate(&json!({"글자": rs.iter().map(|(f, r, m)| json!({"찾기": f, "바꾸기": r, "일치": m})).collect::<Vec<_>>()})).unwrap().texts
}

fn bind(sel: KindSel, rules: &Value) -> Kind {
    Kind::bind(sel, Some(rules)).unwrap()
}

// ---------- 규칙 파일 ----------

fn user_env(root: &Path) -> EnvGuard {
    EnvGuard::new(&[("ERGOHUB_USER_DIR", Some(root.join("user").to_str().unwrap()))])
}

#[test]
fn golden_규칙_파일_쓰고_읽기() {
    let b = Base::new();
    let _g = user_env(&b.root);
    let data = json!({"레이어": [{"이름": 0, "색": 3}, {"이름": "옛", "새_이름": "새", "색": null, "선_종류": ""}], "글자": [{"찾기": 100, "바꾸기": "백", "일치": "부분"}]});
    let path = R::save_rules(&data, None).unwrap();
    assert_eq!(path, b.root.join("user").join("dwgedit").join("규칙.yaml"));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("옛"), "한글을 그대로 적음: {text}");
    let got = R::load_rules(None).unwrap();
    assert_eq!(
        serde_json::to_value(&got).unwrap(),
        json!({"레이어": [{"이름": "0", "새_이름": null, "색": 3, "선_종류": null}, {"이름": "옛", "새_이름": "새", "색": null, "선_종류": null}],
               "글자": [{"찾기": "100", "바꾸기": "백", "일치": "부분"}]})
    );
}

#[test]
fn edge_파일이_없으면_빈_규칙_깨졌으면_rule_error() {
    let b = Base::new();
    let _g = user_env(&b.root);
    assert_eq!(R::load_rules(None).unwrap(), R::Rules::default());
    let p = b.root.join("bad.yaml");
    fs::write(&p, "레이어: [").unwrap();
    assert!(R::load_rules(Some(&p)).unwrap_err().0.contains("규칙 파일을 읽지 못했습니다"));
}

#[test]
fn regression_틀린_규칙은_저장하지_않음() {
    let b = Base::new();
    let _g = user_env(&b.root);
    let p = R::save_rules(&lay_rules(), None).unwrap();
    let before = fs::read(&p).unwrap();
    assert!(R::save_rules(&json!({"레이어": [{"이름": "A"}]}), None).is_err());
    assert_eq!(fs::read(&p).unwrap(), before);
}

#[test]
fn edge_목록이_아닌_칸은_거부_null_만_빈_규칙() {
    for bad in [json!(false), json!(0), json!({}), json!("A"), json!(1.5)] {
        assert!(errors(&json!({"레이어": bad})).contains("레이어: 줄 목록이어야 합니다"), "{bad}");
    }
    assert_eq!(R::validate(&json!({"레이어": null, "글자": []})).unwrap(), R::Rules::default());
}

#[test]
fn edge_레이어_거부_조건() {
    let cases: Vec<(Value, &str)> = vec![
        (json!([{"이름": "", "색": 1}]), "1번째 줄: 이름이 비었습니다"),
        (json!([{"이름": "A", "색": 1}, {"이름": "a", "색": 2}]), "2번째 줄: 이름 'a' 이 1번째 줄과 겹칩니다"),
        (json!([{"이름": "0", "새_이름": "X"}]), "레이어 '0' 은 이름을 바꿀 수 없습니다"),
        (json!([{"이름": "DEFPOINTS", "새_이름": "X"}]), "이름을 바꿀 수 없습니다"),
        (json!([{"이름": "A", "색": 0}]), "색은 1~255 정수"),
        (json!([{"이름": "A", "색": 256}]), "색은 1~255 정수"),
        (json!([{"이름": "A", "색": "3"}]), "색은 1~255 정수"),
        (json!([{"이름": "A", "색": true}]), "색은 1~255 정수"),
        (json!([{"이름": "A", "색": 2.5}]), "색은 1~255 정수"),
        (json!([{"이름": "A"}]), "모두 비어 바꿀 것이 없습니다"),
        (json!([{"이름": "A", "새_이름": "B"}, {"이름": "b", "새_이름": "C"}]), "1번째 줄: 새 이름 'B' 이 2번째 줄에서 다시 바뀝니다"),
        (json!([{"이름": "A", "새_이름": "B"}, {"이름": "B", "새_이름": "A"}]), "다시 바뀝니다"),
        (json!([{"이름": "A", "새_이름": "B", "색": 1}, {"이름": "B", "색": 2}]), "레이어 'B' 의 색가 1번째 줄과 다릅니다"),
        (json!([{"이름": "A", "새_이름": "B/C"}]), "못 쓰는 글자 /"),
        (json!([{"이름": "A", "모양": 1, "색": 1}]), "모르는 항목 '모양'"),
    ];
    for (rows, want) in cases {
        let got = errors(&json!({"레이어": rows}));
        assert!(got.contains(want), "{rows} → {got} (기대 {want})");
    }
}

#[test]
fn edge_글자_거부_조건() {
    let cases: Vec<(Value, &str)> = vec![
        (json!([{"찾기": "", "바꾸기": "x", "일치": "완전"}]), "1번째 줄: 찾을 글자가 비었습니다"),
        (json!([{"찾기": "a", "바꾸기": "x", "일치": "완전"}, {"찾기": "A", "바꾸기": "y", "일치": "부분"}]), "2번째 줄: 찾을 글자 'A' 가 1번째 줄과 겹칩니다(영문 대소문자 무시)"),
        (json!([{"찾기": "a", "바꾸기": null, "일치": "완전"}]), "바꿀 글자가 비었습니다"),
        (json!([{"찾기": "a", "바꾸기": "a", "일치": "부분"}]), "찾을 글자와 바꿀 글자가 같습니다"),
        (json!([{"찾기": "a", "바꾸기": "b", "일치": "전부"}]), "일치는 '완전' 또는 '부분'"),
        (json!([{"찾기": "a", "바꾸기": "b", "일치": null}]), "일치는 '완전' 또는 '부분'"),
        (json!([{"찾기": "a", "바꾸기": "ab", "일치": "부분"}]), "1번째 줄: 바꾼 글자 'ab' 가 1번째 줄 규칙에 다시 걸립니다"),
        (json!([{"찾기": "a", "바꾸기": "b", "일치": "부분"}, {"찾기": "B", "바꾸기": "c", "일치": "완전"}]), "다시 걸립니다"),
        (json!([{"찾기": "x", "바꾸기": "aBc", "일치": "부분"}, {"찾기": "b", "바꾸기": "z", "일치": "부분"}]), "다시 걸립니다"),
        (json!([{"찾기": "a\nb", "바꾸기": "c", "일치": "부분"}]), "줄바꿈은 쓸 수 없습니다"),
    ];
    for (rows, want) in cases {
        let got = errors(&json!({"글자": rows}));
        assert!(got.contains(want), "{rows} → {got} (기대 {want})");
    }
    assert!(errors(&json!({"블록": []})).contains("모르는 칸 '블록'"));
}

#[test]
fn golden_허용되는_규칙() {
    let ok = R::validate(&json!({
        "레이어": [{"이름": "A", "새_이름": "B"}, {"이름": "B", "색": 3}, {"이름": "c", "새_이름": "C"}, {"이름": "D", "새_이름": "B"}, {"이름": "E", "새_이름": "E", "색": 1}],
        "글자": [{"찾기": "a", "바꾸기": "b", "일치": "완전"}, {"찾기": "ab", "바꾸기": "b", "일치": "완전"}, {"찾기": "lower", "바꾸기": "LOWER", "일치": "부분"}]
    }))
    .unwrap(); // 대소문자만 다른 규칙은 허용
    assert_eq!(ok.layers[4].new_name, None); // 새 이름이 같으면 이름은 안 바꿈
    assert_eq!(ok.texts.len(), 3);
}

#[test]
fn regression_규칙_지문은_내용으로() {
    let a = bind(KindSel::Layers, &lay_rules()).fingerprint().to_string();
    assert_eq!(a, bind(KindSel::Layers, &serde_json::from_str(&lay_rules().to_string()).unwrap()).fingerprint());
    let mut more = lay_rules();
    more["레이어"].as_array_mut().unwrap().push(json!({"이름": "Z", "색": 1}));
    assert_ne!(a, bind(KindSel::Layers, &more).fingerprint());
    let mut both = lay_rules();
    both["글자"] = txt_rules()["글자"].clone();
    assert_eq!(bind(KindSel::Layers, &both).fingerprint(), a); // 다른 종류 규칙은 지문에 안 듦
    assert_eq!(a.len(), 16);
}

/// 지문은 파이썬 `hashlib.sha256(json.dumps(rows, ensure_ascii=False, sort_keys=True))[:16]` 과 같은 글자를 해시한다(키 정렬·구분자).
#[test]
fn golden_지문_글은_파이썬_json_dumps_꼴() {
    let r = R::validate(&json!({"레이어": [{"이름": "A", "새_이름": "B", "색": 5}]})).unwrap();
    let rows: Vec<Value> = r.layers.iter().map(|x| serde_json::to_value(x).unwrap()).collect();
    assert_eq!(R::py_dumps(&Value::Array(rows)), r#"[{"새_이름": "B", "색": 5, "선_종류": null, "이름": "A"}]"#);
    assert_eq!(R::py_dumps(&json!({"b": "가\"\n", "a": [1, 2]})), "{\"a\": [1, 2], \"b\": \"가\\\"\\n\"}");
}

// ---------- 글자 바꾸기 엔진 ----------

#[test]
fn golden_영문_대소문자_무시() {
    let (full, part) = (rows(&[("abc", "DEF", "완전")]), rows(&[("abc", "x", "부분")]));
    assert_eq!(["ABC", "Abc", "abcd"].map(|s| R::apply(&full, s, false).0), ["DEF", "DEF", "abcd"]);
    assert_eq!(R::apply(&part, "ABC-aBc 한글abc", false).0, "x-x 한글x");
}

#[test]
fn edge_대소문자만_바꾸는_규칙은_이미_같은_곳을_세지_않음() {
    let r = rows(&[("lower", "LOWER", "부분")]);
    assert_eq!(R::apply(&r, "lower Lower LOWER", false), ("LOWER LOWER LOWER".to_string(), vec![true]));
    assert_eq!(R::apply(&r, "LOWER", false), ("LOWER".to_string(), vec![false]));
    assert_eq!(R::apply(&rows(&[("abc", "ABC", "완전")]), "ABC", false), ("ABC".to_string(), vec![false]));
}

#[test]
fn edge_코드는_바꾸지_않음() {
    let r = rows(&[("p", "Q", "부분"), ("c", "x", "부분"), ("1", "9", "부분")]);
    assert_eq!(R::apply(&r, "A\\PpB", true).0, "A\\PQB"); // 문단 나눔 \P
    assert_eq!(R::apply(&r, "A\\PpB", false).0, "A\\QQB"); // 한 줄 글자의 \P 는 그냥 글
    assert_eq!(R::apply(&r, "%%c20 c %%C %%p1 %%130 %%%c", false).0, "%%c20 x %%C %%p9 %%130 %%%x");
    assert_eq!(R::apply(&r, "%%", false).0, "%%");
    assert_eq!(R::apply(&rows(&[("%%c20", "D20", "완전")]), "%%C20", false).0, "D20"); // 완전 일치는 전체로
    assert_eq!(R::apply(&rows(&[("a.b", "X", "부분")]), "a-b a.b", false).0, "a-b X"); // 패턴이 아니라 글자 그대로
}

fn rep(r: &[TextRule], s: &str, mt: bool) -> (String, Vec<bool>, bool) {
    R::replace(r, s, mt)
}

fn t(s: &str, per: &[bool], bad: bool) -> (String, Vec<bool>, bool) {
    (s.to_string(), per.to_vec(), bad)
}

#[test]
fn edge_코드가_생기거나_없어지면_바꾸지_않음() {
    let part = rows(&[("old", "%", "부분")]);
    assert_eq!(rep(&part, "old%p", false), t("old%p", &[false], true)); // 새 %%p(±)가 생김
    assert_eq!(rep(&part, "%old%c", false), t("%old%c", &[false], true));
    assert_eq!(rep(&part, "%%c old", false), t("%%c %", &[true], false)); // 코드 목록 그대로면 바꿈
    let full = rows(&[("a\\pb", "X", "완전")]);
    assert_eq!(rep(&full, "A\\PB", true), t("A\\PB", &[false], true)); // \P 가 사라짐
    assert_eq!(rep(&full, "A\\PB", false), t("X", &[true], false)); // 한 줄 글자의 \P 는 그냥 글
    assert_eq!(rep(&rows(&[("%%c20", "D20", "완전")]), "%%C20", false), t("%%C20", &[false], true));
}

#[test]
fn golden_여러_줄_글자에_넣는_바꿀_글자는_서식이_안_되게() {
    let r = rows(&[("old", "N{1}\\", "부분")]);
    assert_eq!(R::apply(&r, "OLD\\Pold", true).0, "N\\{1\\}\\\\\\PN\\{1\\}\\\\");
}

#[test]
fn golden_바꿀_글자에_적은_코드는_바꿈() {
    let (part, full) = (rows(&[("Ø20", "%%c20", "부분")]), rows(&[("Ø20", "%%c20", "완전")]));
    assert_eq!(rep(&part, "구멍 Ø20, ø20", false), t("구멍 %%c20, ø20", &[true], false)); // 영문 밖 글자는 대소문자 가름
    assert_eq!(rep(&part, "A Ø20\\PB", true), t("A %%c20\\PB", &[true], false));
    assert_eq!(rep(&full, "Ø20", false), t("%%c20", &[true], false));
    assert_eq!(rep(&full, "Ø20", true), t("%%c20", &[true], false));
    assert_eq!(rep(&rows(&[("±", "%%p", "부분"), ("deg", "%%d", "부분")]), "1± 30deg %%c", false), t("1%%p 30%%d %%c", &[true, true], false));
}

#[test]
fn regression_코드가_이미_있는_글의_다른_부분_바꾸기() {
    assert_eq!(rep(&rows(&[("Ø20", "%%c20", "부분")]), "%%c20 Ø20", false), t("%%c20 %%c20", &[true], false));
    assert_eq!(rep(&rows(&[("x", "y", "부분")]), "%%c20 x %%p", false), t("%%c20 y %%p", &[true], false));
    // 바꿔 넣은 코드는 뒤 규칙이 건드리지 않음(c→x 가 %%c 를 %%x 로 만들지 않음), 바꿔 넣은 글과 옆 글에 걸쳐 찾기는 그대로
    let r = rows(&[("Ø", "%%c", "부분"), ("c", "x", "부분")]);
    assert_eq!(rep(&r, "Ø20 c", false), t("%%c20 x", &[true, true], false));
    assert_eq!(rep(&rows(&[("a", "b", "부분"), ("bc", "z", "부분")]), "ac", false), t("z", &[true, true], false));
}

#[test]
fn edge_바꿀_글자_앞뒤_퍼센트가_주변과_합쳐지면_막음() {
    let cases = [(("a", "%%c%", "부분"), "a%c", "%%c%%c"), (("a", "%d", "부분"), "%a", "%%d"), (("a", "%%p", "부분"), "x%a", "x%%%p")];
    for (rule, s, joined) in cases {
        assert_eq!(R::apply(&rows(&[rule]), s, false).0, joined);
        assert_eq!(rep(&rows(&[rule]), s, false), t(s, &[false], true));
    }
}

#[test]
fn regression_코드를_지우거나_만드는_예는_여전히_막음() {
    assert_eq!(rep(&rows(&[("old", "%", "부분")]), "old%p", false), t("old%p", &[false], true));
    assert_eq!(rep(&rows(&[("%%c20", "D20", "완전")]), "%%c20", false), t("%%c20", &[false], true));
    assert_eq!(rep(&rows(&[("a\\pb", "X", "완전")]), "A\\PB", true), t("A\\PB", &[false], true));
    assert_eq!(rep(&rows(&[("%%c20", "%%p20", "완전")]), "%%c20", false), t("%%c20", &[false], true));
    assert_eq!(rep(&rows(&[("%%c20", "%%c25", "완전")]), "%%c20", false), t("%%c25", &[true], false));
    // 앞 규칙이 넣은 코드를 뒤 완전 일치가 지움
    assert_eq!(rep(&rows(&[("Ø", "%%c", "부분"), ("%%c20", "D20", "완전")]), "Ø20", false), t("Ø20", &[false, false], true));
}

#[test]
fn edge_바꿀_글자의_잘못된_코드는_저장_거부() {
    for r in ["%%x20", "5%%", "%%c%%12", "%%"] {
        let e = R::validate(&json!({"글자": [{"찾기": "a", "바꾸기": r, "일치": "부분"}]})).unwrap_err().0;
        assert!(e.contains("1번째 줄: 바꿀 글자의 특수 기호 코드는"), "{r}: {e}");
    }
    let list: Vec<Value> = ["%%c20", "50%", "%%%", "%%130", "%%D%%P%%U%%O", "%%%%"].iter().enumerate().map(|(n, r)| json!({"찾기": format!("f{n}"), "바꾸기": r, "일치": "부분"})).collect();
    let ok = R::validate(&json!({ "글자": list })).unwrap();
    assert_eq!(ok.texts.len(), 6);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("규칙.yaml");
    assert!(R::save_rules(&json!({"글자": [{"찾기": "a", "바꾸기": "%%x", "일치": "부분"}]}), Some(&p)).is_err());
    assert!(!p.exists());
}

#[test]
fn golden_판정도_바꿀_글자에_적은_코드는_바꿈() {
    let k = bind(KindSel::Texts, &json!({"글자": [{"찾기": "Ø20", "바꾸기": "%%c20", "일치": "부분"}]}));
    let (n, _why, expect) = k.plan(&drawing(&[], &[text("Ø20", "TEXT", "a"), text("%%c20 Ø20", "TEXT", "b"), text("%Ø20", "TEXT", "c")], &[]));
    assert_eq!((n["바꾼 글자"].as_i64(), n["못 바꾼 글자"].as_i64()), (Some(2), Some(1))); // %Ø20 → %%%c20 은 막음
    let Some(rulekinds::Expect::Texts { text, .. }) = expect else { panic!() };
    assert_eq!((text["a"].as_str(), text["b"].as_str(), text["c"].as_str()), ("%%c20", "%%c20 %%c20", "%Ø20"));
    let lisp = k.script("x_out.dwg").join("\n");
    assert!(lisp.contains(&format!("(vl-string-search c \"{}\")", R::CODE_CHARS))); // 코드 정의는 rules 한 곳
    assert!(lisp.contains("(dwe-split r mt)")); // 바꿀 글자의 코드도 같은 정의로 나눔
    assert!(lisp.contains("(dwe-split (cadr r) mt)"));
    assert!(lisp.contains("(dwe-keeps (dwe-codes ps) (dwe-codes q))")); // 완전 일치는 원래 코드가 순서대로 남는가
}

#[test]
fn regression_코드_대소문자는_같은_코드() {
    assert_eq!(rep(&rows(&[("%%c20", "%%c25", "완전")]), "%%C20", false), t("%%c25", &[true], false));
    assert_eq!(rep(&rows(&[("x", "y", "부분")]), "%%C20 x", false), t("%%C20 y", &[true], false));
    assert_eq!(rep(&rows(&[("%%c20", "%%p20", "완전")]), "%%C20", false), t("%%C20", &[false], true));
}

#[test]
fn golden_완전_일치는_원래_코드가_순서대로_남으면_코드를_더_적어도_바꿈() {
    assert_eq!(rep(&rows(&[("%%c20", "%%c20 %%p", "완전")]), "%%c20", false), t("%%c20 %%p", &[true], false));
    assert_eq!(rep(&rows(&[("%%c20", "%%p %%C20", "완전")]), "%%c20", false), t("%%p %%C20", &[true], false));
    assert_eq!(rep(&rows(&[("%%c1 %%d2", "%%c1 %%p %%d2", "완전")]), "%%c1 %%d2", false), t("%%c1 %%p %%d2", &[true], false));
    assert_eq!(rep(&rows(&[("%%d1 %%c2", "%%c1 %%d2", "완전")]), "%%d1 %%c2", false), t("%%d1 %%c2", &[false], true)); // 순서가 바뀜
}

#[test]
fn edge_여러_줄_글자는_바꿀_글자의_p_도_문단_코드() {
    let full = rows(&[("a\\pb", "C\\PD", "완전")]);
    assert_eq!(rep(&full, "A\\PB", true), t("C\\PD", &[true], false));
    assert_eq!(rep(&full, "A\\PB", false), t("C\\PD", &[true], false)); // 한 줄 글자는 그냥 글
    assert_eq!(rep(&rows(&[("a\\pb\\pc", "X\\PY", "완전")]), "A\\PB\\PC", true), t("A\\PB\\PC", &[false], true)); // \P 하나가 사라짐
    let part = rows(&[("x", "1\\P2", "부분")]);
    assert_eq!(rep(&part, "x\\Pz", true), t("1\\P2\\Pz", &[true], false)); // 여러 줄 글자: 문단 나눔
    assert_eq!(rep(&part, "x", false), t("1\\P2", &[true], false)); // 한 줄 글자: 글자 그대로
}

// ---------- 판정(미리 보기) ----------

fn preview(b: &Base, sel: KindSel, rules: Option<&Value>) -> Result<Vec<serde_json::Map<String, Value>>, DwgError> {
    pipeline::preview(&b.env, &NoJob, &b.src, sel, rules)
}

#[test]
fn golden_레이어_판정_미리_보기() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    dw(&b.src.join("same.dwg"), &drawing(&[lay("NEW1"), layer("한글", 1, "center", false)], &[], &[]));
    let rows: HashMap<String, _> = preview(&b, KindSel::Layers, Some(&lay_rules())).unwrap().into_iter().map(|r| (r["도면"].as_str().unwrap().to_string(), r)).collect();
    assert_eq!(
        Value::Object(rows["a.dwg"].clone()),
        json!({"도면": "a.dwg", "바꿀 것": "바꿈", "이유": "레이어 이름 1·합침 1·색 1·선 종류 1", "원래 형식": R2000, "이름 바꿈": 1, "합침": 1, "색": 1, "선 종류": 1})
    );
    assert_eq!(rows["same.dwg"]["바꿀 것"], "그대로"); // 이미 규칙 값(대소문자 무시)과 같음
    assert_eq!(rows["same.dwg"]["이유"], "규칙에 걸리는 것 없음 — 그대로");
}

#[test]
fn edge_대소문자만_바꾸는_이름은_이미_같으면_그대로() {
    let k = bind(KindSel::Layers, &json!({"레이어": [{"이름": "abc", "새_이름": "ABC", "색": 2}, {"이름": "X", "새_이름": "Y"}]}));
    assert_eq!(k.plan(&drawing(&[lay_c("abc", 2)], &[], &[])).0["이름 바꿈"], 1);
    let (n, why, _) = k.plan(&drawing(&[lay_c("ABC", 2)], &[], &[]));
    assert_eq!((n["이름 바꿈"].as_i64(), n["합침"].as_i64(), n["색"].as_i64(), n["선 종류"].as_i64(), why.as_str()), (Some(0), Some(0), Some(0), Some(0), ""));
    assert!(k.script("x_out.dwg").join("\n").contains("((/= old new)")); // LISP 도 정확히 같으면 안 바꿈
}

#[test]
fn golden_글자_판정() {
    let b = Base::new();
    let long = format!("ABC{}", "x".repeat(300));
    let mut attdef = tx("ABC");
    attdef["type"] = json!("ATTDEF");
    dw(&b.src.join("t.dwg"), &drawing(&[], &[tx("Abc"), tx("ABCD"), tx("가나 가나"), mtx("OLD\\P가나"), mtx("{\\fArial;가나}"), mtx(&format!("{long}가나")), attdef], &[]));
    let rows = preview(&b, KindSel::Texts, Some(&txt_rules())).unwrap();
    assert_eq!(
        Value::Object(rows[0].clone()),
        json!({"도면": "t.dwg", "바꿀 것": "바꿈", "이유": "글자 3곳(1번 1·2번 2), 서식 든 글자 2곳은 못 바꿈", "원래 형식": R2000, "바꾼 글자": 3, "못 바꾼 글자": 2})
    );
}

#[test]
fn edge_새_형식은_미리_보기_없이_실행만() {
    let b = Base::new();
    write_dwg(&b.src.join("n.dwg"), &lay_src(), b"AC1032");
    *b.env.read_error_all.lock().unwrap() = Some("읽으면 안 됨".into());
    let rows = preview(&b, KindSel::Layers, Some(&lay_rules())).unwrap();
    assert_eq!((rows[0]["바꿀 것"].as_str(), rows[0]["이유"].as_str(), rows[0]["원래 형식"].as_str()), (Some(NEW_FORMAT), Some("R2018 (AC1032) — 미리 보기 없이 실행만 됨"), Some("R2018 (AC1032)")));
}

#[test]
fn edge_규칙이_없거나_틀리면_시작하지_않음() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    assert!(folder_err(preview(&b, KindSel::Layers, Some(&txt_rules()))).contains("레이어 정리 규칙이 없습니다"));
    assert!(folder_err(b.run(KindSel::Texts, None, None)).contains("글자 찾아 바꾸기 규칙이 없습니다"));
    assert!(folder_err(b.run(KindSel::Layers, Some(&json!({"레이어": [{"이름": "A", "색": 0}]})), None)).contains("색은 1~255"));
    assert!(!b.out.exists());
}

#[test]
fn edge_r2000_인데_못_읽으면_오류_줄() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    *b.env.read_error_all.lock().unwrap() = Some("cadbridge 로 읽지 못했습니다: 깨짐".into());
    let rows = preview(&b, KindSel::Layers, Some(&lay_rules())).unwrap();
    assert_eq!((rows[0]["바꿀 것"].as_str(), rows[0]["이유"].as_str()), (Some("오류"), Some("cadbridge 로 읽지 못했습니다: 깨짐")));
}

// ---------- LISP ----------

#[test]
fn golden_lisp_은_ascii_만_한글은_chr() {
    let k = bind(KindSel::Texts, &json!({"글자": [{"찾기": "가\"\\", "바꾸기": "{나}", "일치": "부분"}]}));
    let lines = k.script("d0001_out.dwg");
    assert!(lines.iter().all(|l| l.is_ascii()));
    assert!(lines.join("\n").contains("(list (list (strcat (chr 44032) \"\\\"\\\\\") (strcat \"{\" (chr 45208) \"}\") nil))"));
    assert_eq!(
        lines.last().unwrap(),
        "(progn (dwe-start '(\"text\")) (dwe-texts) (dwe-end (strcat (getvar \"DWGPREFIX\") \"d0001_out.rec\") (strcat (getvar \"DWGPREFIX\") \"d0001_out.dwg\")))"
    );
    let bal: i64 = lines.iter().map(|l| l.matches('(').count() as i64 - l.matches(')').count() as i64).sum();
    assert_eq!(bal, 0); // 괄호 짝(글자 안 괄호는 짝지어 둠)
}

#[test]
fn edge_lisp_기록_읽기() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.rec");
    for (body, want) in [("text 1\nend 1\n", true), ("text 1\nend 1\ntext 0\n", false), ("text 1\ntext 0\nend 1\n", false), ("end 1\n", false), ("text 1\nend 2\n", false), ("text -1\nend 1\n", false)] {
        fs::write(&p, body).unwrap();
        let got = rulekinds::read_record(&p, &["text"]);
        assert_eq!(got.is_some(), want, "{body:?}");
        if want {
            assert_eq!(got.unwrap(), HashMap::from([("text".to_string(), 1), ("end".to_string(), 1)]));
        }
    }
    assert!(rulekinds::read_record(&dir.path().join("없음.rec"), &["text"]).is_none());
}

#[test]
fn edge_레이어_이름은_영문만_대소문자_무시() {
    assert_eq!(R::key("Layer-Ä"), "layer-Ä");
    assert_ne!(R::key("é"), R::key("É"));
    assert_eq!(R::validate(&json!({"레이어": [{"이름": "é", "색": 1}, {"이름": "É", "색": 2}]})).unwrap().layers[1].name, "É");
    assert!(errors(&json!({"레이어": [{"이름": "Ab", "색": 1}, {"이름": "aB", "색": 2}]})).contains("겹칩니다"));
    let k = bind(KindSel::Layers, &json!({"레이어": [{"이름": "é", "색": 2}, {"이름": "abc", "새_이름": "Z"}]}));
    let (n, _, _) = k.plan(&drawing(&[lay_c("É", 1), lay("ABC")], &[], &[]));
    assert_eq!((n["색"].as_i64(), n["이름 바꿈"].as_i64()), (Some(0), Some(1))); // É 는 다른 레이어, ABC 는 abc 와 같은 레이어
    let lisp = k.script("x_out.dwg").join("\n");
    assert!(!lisp.contains("strcase")); // strcase 는 영문 밖 글자도 바꿈(콘솔 확인) — dwe-low 만
    assert!(lisp.contains("(setq e1 (dwe-find (car r)))"));
}

#[test]
fn edge_lisp_str() {
    assert_eq!(rulekinds::lisp_str(""), "\"\"");
    assert_eq!(rulekinds::lisp_str("A한"), "(strcat \"A\" (chr 54620))");
    let lay = bind(KindSel::Layers, &json!({"레이어": [{"이름": "레이어 1", "새_이름": "B", "색": 3}]})).script("x_out.dwg");
    assert!(lay.join("\n").contains("(list (list (strcat (chr 47112) (chr 51060) (chr 50612) \" 1\") \"B\" 3 nil)"));
}

#[test]
fn regression_레이어_이름을_패턴으로_넘기지_않음() {
    let lisp = bind(KindSel::Layers, &json!({"레이어": [{"이름": "A#1", "새_이름": "B"}]})).script("x_out.dwg").join("\n");
    assert!(!lisp.contains("wcmatch"));
    assert!(lisp.contains("(command \"_.-PURGE\" \"_LA\" (dwe-esc old) \"_N\")")); // 패턴 글자를 역따옴표로 막음
    assert!(!lisp.contains("ssget")); // 개체는 이름을 직접 견줌
    assert!(lisp.contains("(vl-string-search c \"#@.*?~[]-,`\")"));
    let texts = bind(KindSel::Texts, &txt_rules()).script("x_out.dwg").join("\n");
    assert_eq!(texts.matches("wcmatch").count(), 1); // 패턴은 고정('###' — 도면 글자의 %%nnn 코드 찾기)뿐
    assert!(texts.contains("(wcmatch (substr s (+ i 2) 3) \"###\")"));
    assert!(texts.contains("(vl-string-search lf lt i)")); // 찾기는 글자 그대로
}

// ---------- 실행(가짜 콘솔) ----------

fn lay_rec() -> Vec<(&'static str, i64)> {
    vec![("rename", 1), ("merge", 1), ("color", 1), ("ltype", 1), ("hit1", 1), ("hit2", 1)]
}

fn zero() -> Vec<(&'static str, i64)> {
    vec![("rename", 0), ("merge", 0), ("color", 0), ("ltype", 0)]
}

fn fixed(d: &Value) -> Value {
    fixed_layers(d)
}

#[test]
fn golden_레이어_정리_실행() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    b.lisp(fixed, RecOut::Map(lay_rec()));
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let rec = rec_of(&res, "a.dwg");
    assert_eq!((rs(rec, "결과"), rs(rec, "이유"), rs(rec, "원래 형식")), ("수정됨", "레이어 이름 1·합침 1·색 1·선 종류 1; 결과 다시 읽어 확인", R2000));
    assert_eq!(&fs::read(b.out.join("a.dwg")).unwrap()[..6], b"AC1015");
    let st: Value = serde_json::from_str(&fs::read_to_string(b.out.join("_작업").join("state.json")).unwrap()).unwrap();
    assert_eq!(st["규칙 지문"], bind(KindSel::Layers, &lay_rules()).fingerprint());
    assert!(res.excel.as_ref().is_some_and(|p| p.is_file()));
}

#[test]
fn regression_규칙이_바뀌면_같은_결과_폴더로_이어_하지_않음() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    b.lisp(fixed, RecOut::Map(lay_rec()));
    b.run_kind(KindSel::Layers, &lay_rules(), None);
    let n = b.env.calls();
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None); // 같은 규칙: 이어 하기(건너뜀)
    assert_eq!((b.env.calls() - n, rs(rec_of(&res, "a.dwg"), "결과")), (0, "수정됨"));
    let mut changed = lay_rules();
    changed["레이어"].as_array_mut().unwrap().push(json!({"이름": "Z", "색": 1}));
    assert!(folder_err(b.run(KindSel::Layers, Some(&changed), None)).contains("규칙이 바뀌었습니다 — 새 결과 폴더를 고르세요"));
    assert!(folder_err(b.run(KindSel::Texts, Some(&txt_rules()), None)).contains("다른 작업"));
}

#[test]
fn regression_계획으로만_알_수_있는_사람_확인은_다시_실행해도_풀지_않음() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    let mut r = lay_rec();
    r[1] = ("merge", 0);
    b.lisp(fixed, RecOut::Map(r));
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let first = rec_of(&res, "a.dwg").clone();
    assert_eq!(rs(&first, "결과"), "사람 확인 필요");
    assert!(rs(&first, "이유").contains("계획과 바꾼 개수가 다름: 합침 계획 1·실제 0"));
    b.lisp(fixed, RecOut::Map(lay_rec()));
    let n = b.env.calls();
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let again = rec_of(&res, "a.dwg");
    assert_eq!((rs(again, "결과"), rs(again, "이유"), b.env.calls() - n), ("사람 확인 필요", rs(&first, "이유"), 0));
}

#[test]
fn regression_결과_상태로_본_사람_확인은_다시_검사() {
    let b = Base::new();
    let p = dw(&b.src.join("t.dwg"), &drawing(&[], &[mtx("{\\fArial;가나}")], &[]));
    b.lisp(|d| d.clone(), RecOut::None);
    let res = b.run_kind(KindSel::Texts, &txt_rules(), None);
    assert_eq!(rs(rec_of(&res, "t.dwg"), "결과"), "사람 확인 필요");
    let st: Value = serde_json::from_str(&fs::read_to_string(b.out.join("_작업").join("state.json")).unwrap()).unwrap();
    assert_eq!(st["파일"]["t.dwg"]["다시 검사"], "통과");
    assert_eq!(fs::read(b.out.join("t.dwg")).unwrap(), fs::read(p).unwrap());
}

#[test]
fn edge_바꿀_것_없으면_콘솔_없이_통과() {
    let b = Base::new();
    let p = dw(&b.src.join("a.dwg"), &drawing(&[lay("NEW1")], &[], &[]));
    b.lisp(fixed, RecOut::Map(lay_rec()));
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    assert_eq!((rs(rec_of(&res, "a.dwg"), "결과"), b.env.calls()), ("통과", 0));
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), fs::read(p).unwrap());
}

#[test]
fn edge_새_형식에서_바꾼_것이_없으면_원본_그대로_통과() {
    let b = Base::new();
    let p = write_dwg(&b.src.join("n.dwg"), &drawing(&[lay("OTHER")], &[], &[]), b"AC1032");
    b.lisp(|d| d.clone(), RecOut::Map(zero().into_iter().chain([("end_", 0)]).take(4).collect()));
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let rec = rec_of(&res, "n.dwg");
    assert_eq!((rs(rec, "결과"), b.env.calls(), rs(rec, "원래 형식")), ("통과", 1, "R2018 (AC1032)"), "{}", rs(rec, "이유"));
    assert_eq!(fs::read(b.out.join("n.dwg")).unwrap(), fs::read(p).unwrap()); // 형식도 그대로(AC1032)
}

#[test]
fn edge_lisp_기록이_없거나_깨지면_통과로_두지_않음() {
    let b = Base::new();
    write_dwg(&b.src.join("n.dwg"), &drawing(&[lay("OTHER")], &[], &[]), b"AC1032");
    dw(&b.src.join("a.dwg"), &lay_src());
    let full = "rename 0\nmerge 0\ncolor 0\nltype 0\n";
    let bads: Vec<Option<String>> = vec![
        None,
        Some(String::new()),
        Some(full.to_string()),
        Some("rename x\nend 1\n".into()),
        Some("rename 0\nend 1\n".into()),
        Some(format!("rename 1\n{full}end 1\n")), // 같은 열쇠 두 번
        Some(format!("{full}end 1\nrename 1\n")), // end 1 뒤에 줄
        Some(format!("{full}end 1\nend 1\n")),
    ];
    for (i, bad) in bads.into_iter().enumerate() {
        b.lisp(|d| if d.to_string().contains("h1") { fixed_layers(d) } else { d.clone() }, bad.map_or(RecOut::None, RecOut::Text));
        let out = b.root.join(format!("out{i}"));
        let res = b.run_kind(KindSel::Layers, &lay_rules(), Some(&out));
        for r in ["n.dwg", "a.dwg"] {
            assert_eq!(rs(rec_of(&res, r), "결과"), "사람 확인 필요", "{i} {r}");
            assert!(rs(rec_of(&res, r), "이유").contains(NO_REC), "{i} {r}");
        }
        assert_eq!(&fs::read(out.join("n.dwg")).unwrap()[..6], b"AC1015"); // 원본을 놓지 않음
    }
}

#[test]
fn edge_새_형식에서_바꾸면_r2000_으로_수정됨() {
    let b = Base::new();
    write_dwg(&b.src.join("n.dwg"), &lay_src(), b"AC1032");
    b.lisp(fixed, RecOut::Map(lay_rec()));
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let rec = rec_of(&res, "n.dwg");
    assert_eq!((rs(rec, "결과"), ri(rec, "합침")), ("수정됨", 1), "{}", rs(rec, "이유"));
    assert_eq!(&fs::read(b.out.join("n.dwg")).unwrap()[..6], b"AC1015");
}

#[test]
fn edge_새_형식에서_옛_레이어가_있었는데_새_이름_레이어가_없으면_사람_확인() {
    let b = Base::new();
    write_dwg(&b.src.join("n.dwg"), &lay_src(), b"AC1032");
    b.lisp(
        |d| {
            let mut x = fixed_layers(d);
            x["layers"] = json!([lay("0"), lay_c("TARGET", 5), layer("한글", 3, "CENTER", false)]);
            x
        },
        RecOut::Map(lay_rec()),
    );
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    assert_eq!(rs(rec_of(&res, "n.dwg"), "결과"), "사람 확인 필요");
    assert!(rs(rec_of(&res, "n.dwg"), "이유").contains("새 이름 레이어 'NEW1' 이 결과에 없음"));
}

#[test]
fn edge_옛_레이어가_남거나_못_지우면_사람_확인() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    b.lisp(
        |d| {
            let mut x = fixed_layers(d);
            x["layers"].as_array_mut().unwrap().push(lay_c("A", 4));
            x
        },
        RecOut::Map(lay_rec().into_iter().chain([("left", 1)]).collect()),
    );
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let why = rs(rec_of(&res, "a.dwg"), "이유").to_string();
    assert_eq!(rs(rec_of(&res, "a.dwg"), "결과"), "사람 확인 필요");
    for want in ["옛 이름 레이어 'A' 이 남음", "합친 뒤 옛 레이어 1개를 지우지 못함", "레이어 표 1곳이 계획과 다름(예: A)"] {
        assert!(why.contains(want), "{want} ← {why}");
    }
}

#[test]
fn edge_핸들로_견줘_규칙에_없는_것이_바뀌면_사람_확인() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    type Case = (&'static str, fn(&Value) -> Value);
    let cases: Vec<Case> = vec![
        ("개체 레이어 1곳이 계획과 다름", |d| {
            let mut x = fixed_layers(d);
            for e in x["modelspace"].as_array_mut().unwrap() {
                if e["handle"] == "h3" {
                    e["layer"] = json!("TARGET");
                }
            }
            x
        }),
        ("레이어 표 1곳이 계획과 다름(예: A21)", |d| {
            let mut x = fixed_layers(d);
            x["layers"].as_array_mut().unwrap().pop();
            x
        }),
        ("레이어 표 1곳이 계획과 다름(예: NEW1)", |d| {
            let mut x = fixed_layers(d);
            let ls: Vec<Value> = x["layers"].as_array().unwrap().iter().filter(|l| l["name"] != "NEW1").cloned().collect();
            x["layers"] = json!(ls);
            x
        }),
    ];
    for (i, (want, after)) in cases.into_iter().enumerate() {
        b.lisp(after, RecOut::Map(lay_rec()));
        let res = b.run_kind(KindSel::Layers, &lay_rules(), Some(&b.root.join(format!("out{i}"))));
        assert_eq!(rs(rec_of(&res, "a.dwg"), "결과"), "사람 확인 필요");
        assert!(rs(rec_of(&res, "a.dwg"), "이유").contains(want), "{want} ← {}", rs(rec_of(&res, "a.dwg"), "이유"));
    }
}

#[test]
fn edge_선_종류를_못_불러오면_사람_확인() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    b.lisp(
        |d| {
            let mut x = fixed_layers(d);
            x["layers"] = json!([lay("0"), lay("NEW1"), lay_c("TARGET", 5), lay_c("한글", 3), lay_c("A21", 1)]);
            x
        },
        RecOut::Map(lay_rec().into_iter().map(|(k, v)| if k == "ltype" { (k, 0) } else { (k, v) }).chain([("ltfail", 1)]).collect()),
    );
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let rec = rec_of(&res, "a.dwg");
    assert_eq!(rs(rec, "결과"), "사람 확인 필요");
    assert!(rs(rec, "이유").contains("레이어 '한글' 선 종류 Continuous(규칙 CENTER)"));
    assert!(rs(rec, "이유").contains("선 종류 1개를 표준 선 종류 파일에서 불러오지 못함"));
    assert!(!rs(rec, "이유").contains("계획과"), "못 불러온 것은 따로 알림(규칙이 정한 칸은 표 비교에서 뺌)");
}

#[test]
fn golden_글자_실행과_서식_든_글자() {
    let b = Base::new();
    dw(&b.src.join("t.dwg"), &drawing(&[], &[text("ABC", "TEXT", "a"), text("{\\fArial;가나}", "MTEXT", "b")], &[]));
    b.lisp(|d| json!({"version": "AC1015", "layers": d["layers"], "modelspace": [text("DEF", "TEXT", "a"), d["modelspace"][1]], "blocks": d["blocks"]}), RecOut::Map(vec![("text", 1)]));
    let res = b.run_kind(KindSel::Texts, &txt_rules(), None);
    let rec = rec_of(&res, "t.dwg");
    assert_eq!((rs(rec, "결과"), ri(rec, "바꾼 글자"), ri(rec, "못 바꾼 글자"), rs(rec, "원래 형식")), ("사람 확인 필요", 1, 1, R2000), "{}", rs(rec, "이유"));
    assert!(rs(rec, "이유").contains("서식이 있거나 긴 여러 줄 글자 1곳은 못 바꿈"));
}

#[test]
fn edge_대소문자만_바꾸는_규칙_다시_실행하면_통과() {
    let b = Base::new();
    dw(&b.src.join("t.dwg"), &drawing(&[], &[text("LOWER 값", "TEXT", "a"), text("ABC", "TEXT", "b")], &[]));
    b.lisp(|d| d.clone(), RecOut::Map(vec![("text", 0)]));
    let res = b.run_kind(KindSel::Texts, &json!({"글자": [{"찾기": "lower", "바꾸기": "LOWER", "일치": "부분"}]}), None);
    assert_eq!((rs(rec_of(&res, "t.dwg"), "결과"), b.env.calls()), ("통과", 0));
}

#[test]
fn edge_핸들로_견줘_계획에_없는_글자가_바뀌면_사람_확인() {
    let b = Base::new();
    dw(&b.src.join("t.dwg"), &drawing(&[], &[text("ABC", "TEXT", "a"), text("그대로", "TEXT", "b")], &[]));
    b.lisp(|d| json!({"layers": d["layers"], "modelspace": [text("DEF", "TEXT", "a"), text("바뀜", "TEXT", "b")], "blocks": d["blocks"]}), RecOut::Map(vec![("text", 1)]));
    let res = b.run_kind(KindSel::Texts, &txt_rules(), None);
    assert_eq!(rs(rec_of(&res, "t.dwg"), "결과"), "사람 확인 필요");
    assert!(rs(rec_of(&res, "t.dwg"), "이유").contains("글자 1곳이 계획과 다름"));
}

#[test]
fn edge_서식_든_글자만_있으면_그대로_복사하고_사람_확인() {
    let b = Base::new();
    let p = dw(&b.src.join("t.dwg"), &drawing(&[], &[mtx("{\\fArial;가나}")], &[]));
    b.lisp(|d| d.clone(), RecOut::Map(vec![("text", 0)]));
    let res = b.run_kind(KindSel::Texts, &txt_rules(), None);
    assert_eq!((rs(rec_of(&res, "t.dwg"), "결과"), b.env.calls()), ("사람 확인 필요", 0));
    assert_eq!(fs::read(b.out.join("t.dwg")).unwrap(), fs::read(p).unwrap());
}

#[test]
fn edge_글자가_안_바뀌면_r2000_은_핸들_비교_새_형식은_남은_글자로_사람_확인() {
    let b = Base::new();
    dw(&b.src.join("t.dwg"), &drawing(&[], &[tx("가나")], &[]));
    write_dwg(&b.src.join("n.dwg"), &drawing(&[], &[tx("가나")], &[]), b"AC1032");
    b.lisp(|d| d.clone(), RecOut::Map(vec![("text", 1)]));
    let res = b.run_kind(KindSel::Texts, &txt_rules(), None);
    let (r2000, new) = (rs(rec_of(&res, "t.dwg"), "이유"), rs(rec_of(&res, "n.dwg"), "이유"));
    assert!(r2000.contains("글자 1곳이 계획과 다름"), "{r2000}");
    assert!(!r2000.contains("남음")); // R2000 은 규칙을 다시 적용하지 않고 계획과 견줌
    assert!(new.contains("규칙에 걸리는 글자가 1곳 남음"), "{new}"); // 새 형식은 계획이 없어 다시 적용해 봄
}

#[test]
fn regression_규칙_순서상_정상인_결과는_경고하지_않음() {
    let b = Base::new();
    let rows_ = json!({"글자": [{"찾기": "xb", "바꾸기": "z", "일치": "완전"}, {"찾기": "a", "바꾸기": "x", "일치": "부분"}]});
    dw(&b.src.join("t.dwg"), &drawing(&[], &[text("ab", "TEXT", "a")], &[]));
    b.lisp(|d| json!({"layers": d["layers"], "modelspace": [text("xb", "TEXT", "a")], "blocks": d["blocks"]}), RecOut::Map(vec![("text", 1)]));
    let res = b.run_kind(KindSel::Texts, &rows_, None);
    assert_eq!(rs(rec_of(&res, "t.dwg"), "결과"), "수정됨", "{}", rs(rec_of(&res, "t.dwg"), "이유"));
}

#[test]
fn edge_블록_정의_안_글자와_속성_정의가_바뀌면_사람_확인() {
    let b = Base::new();
    let mut attdef = text("가나", "TEXT", "d");
    attdef["type"] = json!("ATTDEF");
    let mut src = drawing(&[], &[text("ABC", "TEXT", "a"), attdef.clone()], &[]);
    src["blocks"] = json!([{"name": "B", "entities": [text("ABC", "TEXT", "b")]}]);
    dw(&b.src.join("t.dwg"), &src);
    b.lisp(
        move |d| {
            let mut a2 = text("다라", "TEXT", "d");
            a2["type"] = json!("ATTDEF");
            json!({"layers": d["layers"], "modelspace": [text("DEF", "TEXT", "a"), a2], "blocks": [{"name": "B", "entities": [text("DEF", "TEXT", "b")]}]})
        },
        RecOut::Map(vec![("text", 1)]),
    );
    let res = b.run_kind(KindSel::Texts, &txt_rules(), None);
    let why = rs(rec_of(&res, "t.dwg"), "이유");
    assert_eq!(rs(rec_of(&res, "t.dwg"), "결과"), "사람 확인 필요");
    assert!(why.contains("블록 정의 안 글자 1곳이 바뀜"), "{why}");
    assert!(why.contains("글자 1곳이 계획과 다름"), "모형 공간 ATTDEF 도 대상이 아님: {why}");
}

#[test]
fn golden_바꾸면_특수_기호_코드가_생기거나_깨지는_글자는_그대로_두고_사람_확인() {
    let b = Base::new();
    let rows_ = json!({"글자": [{"찾기": "old", "바꾸기": "%", "일치": "부분"}, {"찾기": "x\\Py", "바꾸기": "XY", "일치": "완전"}]});
    let p = dw(&b.src.join("t.dwg"), &drawing(&[], &[tx("old%p"), text("x\\Py", "MTEXT", "m1"), tx("%%c old")], &[]));
    let prev = preview(&b, KindSel::Texts, Some(&rows_)).unwrap();
    assert_eq!((prev[0]["바꾼 글자"].as_i64(), prev[0]["못 바꾼 글자"].as_i64()), (Some(1), Some(2)));
    assert!(prev[0]["이유"].as_str().unwrap().contains("바꾸면 특수 기호 코드가 생기거나 깨지는 글자 2곳은 못 바꿈"));
    b.lisp(
        |d| {
            let mut x = d.clone();
            x["modelspace"][2]["text"] = json!("%%c %");
            x
        },
        RecOut::Map(vec![("text", 1), ("broken", 2)]),
    );
    let res = b.run_kind(KindSel::Texts, &rows_, None);
    let rec = rec_of(&res, "t.dwg");
    assert_eq!((rs(rec, "결과"), ri(rec, "바꾼 글자"), ri(rec, "못 바꾼 글자")), ("사람 확인 필요", 1, 2), "{}", rs(rec, "이유"));
    assert!(rs(rec, "이유").contains("바꾸면 특수 기호 코드가 생기거나 깨짐 2곳"));
    assert!(!rs(rec, "이유").contains("계획과"));
    assert!(p.is_file());
}

#[test]
fn regression_결과_검사는_실행_때_안_걸린_앞_규칙의_코드_삭제로_막지_않음() {
    let b = Base::new();
    let rows_ = json!({"글자": [{"찾기": "%%c20", "바꾸기": "D20", "일치": "완전"}, {"찾기": "Ø", "바꾸기": "%%c", "일치": "부분"}]});
    assert_eq!(rep(&R::validate(&rows_).unwrap().texts, "Ø20", false), t("%%c20", &[false, true], false));
    write_dwg(&b.src.join("n.dwg"), &drawing(&[], &[text("Ø20", "TEXT", "a")], &[]), b"AC1032");
    dw(&b.src.join("t.dwg"), &drawing(&[], &[text("Ø20", "TEXT", "a")], &[]));
    b.lisp(|d| json!({"layers": d["layers"], "modelspace": [text("%%c20", "TEXT", "a")], "blocks": d["blocks"]}), RecOut::Map(vec![("text", 1), ("broken", 0)]));
    let res = b.run_kind(KindSel::Texts, &rows_, None);
    for name in ["n.dwg", "t.dwg"] {
        let rec = rec_of(&res, name);
        assert_eq!((rs(rec, "결과"), ri(rec, "바꾼 글자"), ri(rec, "못 바꾼 글자")), ("수정됨", 1, 0), "{}", rs(rec, "이유"));
    }
}

#[test]
fn edge_코드_때문에_못_바꾼_글자는_이번_기록과_판정으로_셈() {
    let b = Base::new();
    let rows_ = json!({"글자": [{"찾기": "old", "바꾸기": "%", "일치": "부분"}]});
    write_dwg(&b.src.join("n.dwg"), &drawing(&[], &[tx("old%p")], &[]), b"AC1032"); // 새 형식: LISP 기록 broken
    dw(&b.src.join("t.dwg"), &drawing(&[], &[tx("old%p")], &[])); // R2000: 바꿀 것 없어 원본 그대로
    b.lisp(|d| d.clone(), RecOut::Map(vec![("text", 0), ("broken", 1)]));
    let res = b.run_kind(KindSel::Texts, &rows_, None);
    assert_eq!(b.env.calls(), 1);
    for name in ["n.dwg", "t.dwg"] {
        let rec = rec_of(&res, name);
        assert_eq!((rs(rec, "결과"), ri(rec, "못 바꾼 글자")), ("사람 확인 필요", 1), "{}", rs(rec, "이유"));
        assert!(rs(rec, "이유").contains("바꾸면 특수 기호 코드가 생기거나 깨짐 1곳"));
        assert!(!rec.contains_key("다시 검사"), "결과 상태로는 알 수 없음 — 다시 검사로 풀지 않음");
    }
}

#[test]
fn regression_고친_결과를_못_읽으면_다시_실행해도_풀지_않음() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    b.lisp(fixed, RecOut::Map(lay_rec()));
    b.env.read_error_out.store(true, Ordering::SeqCst);
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    let first = rec_of(&res, "a.dwg");
    assert_eq!(rs(first, "결과"), "사람 확인 필요");
    assert!(rs(first, "이유").contains("결과를 cadbridge 로 읽지 못했습니다"));
    b.env.read_error_out.store(false, Ordering::SeqCst);
    let n = b.env.calls();
    let res = b.run_kind(KindSel::Layers, &lay_rules(), None);
    assert_eq!((rs(rec_of(&res, "a.dwg"), "결과"), b.env.calls() - n), ("사람 확인 필요", 0));
}

#[test]
fn regression_원본_폴더에_쓰지_않음_규칙_작업() {
    let b = Base::new();
    dw(&b.src.join("a.dwg"), &lay_src());
    write_dwg(&b.src.join("하위").join("n.dwg"), &lay_src(), b"AC1032");
    let before = snapshot(&b.src);
    b.lisp(fixed, RecOut::Map(lay_rec()));
    b.run_kind(KindSel::Layers, &lay_rules(), None);
    assert_eq!(snapshot(&b.src), before); // 이름과 내용 모두 그대로
}

// ---------- 저장 형식 바꾸기 틀(원본 test_drawbom_v1420_dwgedit) ----------

fn set_mode(b: &Base, m: &str) {
    *b.env.mode.lock().unwrap() = m.to_string();
}

#[test]
fn regression_원본_폴더에_쓰지_않음() {
    let b = Base::new();
    dwg(&b.src.join("새.dwg"), b"AC1032", b"");
    dwg(&b.src.join("옛.dwg"), b"AC1015", b"");
    dwg(&b.src.join("하위").join("깊이").join("또.dwg"), b"AC1018", b"");
    fs::write(b.src.join("아님.dwg"), b"PK\x03\x04 zip").unwrap();
    fs::write(b.src.join("메모.txt"), "x").unwrap();
    let before = snapshot(&b.src);
    for mode in ["ok", "bad", "tiny", "code", "nosave", "timeout"] {
        set_mode(&b, mode);
        let _ = b.run_edit_with(&NoJob, 2, None, Some(&b.root.join(format!("out_{mode}"))));
    }
    assert_eq!(snapshot(&b.src), before);
}

#[test]
fn regression_결과_폴더가_도면_폴더와_겹치면_거부() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    let before = snapshot(&b.src);
    for out in [b.src.clone(), b.src.join("결과"), b.root.clone()] {
        assert!(matches!(b.run_edit_with(&NoJob, 1, None, Some(&out)), Err(DwgError::Folder(_))), "{}", out.display());
    }
    assert_eq!(snapshot(&b.src), before);
    let mut names: Vec<String> = fs::read_dir(&b.root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["fake_accoreconsole.exe", "src"]);
}

#[test]
fn regression_확장_경로_표기도_겹침으로_본다() {
    assert_eq!(pipeline::strip_extended(r"\\?\C:\a\b"), r"C:\a\b");
    assert_eq!(pipeline::strip_extended(r"\\?\UNC\srv\share"), r"\\srv\share");
    assert_eq!(pipeline::strip_extended(r"\\?\unc\srv\share"), r"\\srv\share");
    assert_eq!(pipeline::strip_extended("/a/b"), "/a/b");
}

#[test]
fn regression_이어_하기_원본이_바뀌면_다시_하고_지난_결과는_덮지_않음() {
    let b = Base::new();
    let a = dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    let bb = dwg(&b.src.join("b.dwg"), b"AC1015", b"");
    b.run_edit();
    let first = snapshot(&b.out);
    let mut bytes = fs::read(&a).unwrap();
    bytes.extend(b"more"); // 크기가 바뀜
    fs::write(&a, bytes).unwrap();
    let old_mtime = fs::metadata(&bb).unwrap().modified().unwrap();
    let mut c = fs::read(&bb).unwrap();
    for x in c.iter_mut().skip(6) {
        *x = 1;
    }
    fs::write(&bb, c).unwrap(); // 크기는 같고 내용·수정 시각만 바뀜
    fs::File::options().write(true).open(&bb).unwrap().set_modified(old_mtime + Duration::from_secs(5)).unwrap();
    let n = b.env.calls();
    let res = b.run_edit();
    assert_eq!(b.env.calls() - n, 1);
    for r in ["a.dwg", "b.dwg"] {
        let rec = rec_of(&res, r);
        assert_eq!(rs(rec, "결과"), "오류", "{rec:?}");
        assert!(rs(rec, "이유").contains("지난 실행 뒤 원본이 바뀜"));
        assert!(rs(rec, "이유").contains("덮어쓰지 않습니다"));
        assert_eq!(snapshot(&b.out)[r], first[r]);
    }
}

#[test]
fn regression_이어_하기_수정_시각만_바뀐_통과_도면은_그대로() {
    let b = Base::new();
    let p = dwg(&b.src.join("b.dwg"), b"AC1015", b"");
    b.run_edit();
    let m = fs::metadata(&p).unwrap().modified().unwrap();
    fs::File::options().write(true).open(&p).unwrap().set_modified(m + Duration::from_secs(5)).unwrap();
    let res = b.run_edit();
    assert_eq!(rs(rec_of(&res, "b.dwg"), "결과"), "통과");
    assert!(fs::read_to_string(res.log).unwrap().contains("b.dwg: 지난 실행 뒤 원본이 바뀜 — 다시 합니다"));
}

#[test]
fn regression_이어_하기_결과가_지워지거나_바뀌면() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    dwg(&b.src.join("b.dwg"), b"AC1032", b"");
    b.run_edit();
    fs::remove_file(b.out.join("a.dwg")).unwrap();
    fs::write(b.out.join("b.dwg"), b"user file").unwrap();
    let n = b.env.calls();
    let res = b.run_edit();
    assert_eq!(b.env.calls() - n, 2);
    assert_eq!(rs(rec_of(&res, "a.dwg"), "결과"), "수정됨");
    assert_eq!(&fs::read(b.out.join("a.dwg")).unwrap()[..6], b"AC1015");
    let rec = rec_of(&res, "b.dwg");
    assert_eq!(rs(rec, "결과"), "오류");
    assert!(rs(rec, "이유").contains("지난 결과 파일이 바뀜"));
    assert_eq!(fs::read(b.out.join("b.dwg")).unwrap(), b"user file");
    let n = b.env.calls();
    let res3 = b.run_edit(); // 다시 하면 a 는 건너뛴다
    assert_eq!((b.env.calls() - n, rs(rec_of(&res3, "a.dwg"), "결과")), (1, "수정됨"));
}

#[test]
fn regression_같은_프로세스의_다른_실행도_거부() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    fs::create_dir_all(b.out.join("_작업")).unwrap();
    let f = fs::OpenOptions::new().read(true).append(true).create(true).open(b.out.join("_작업").join("run.lock")).unwrap();
    f.try_lock().unwrap();
    let e = folder_err(b.run(KindSel::SaveAs, None, None));
    assert!(e.contains("이 결과 폴더로 이미 실행 중입니다"), "{e}");
    assert!(!b.out.join("a.dwg").exists());
    f.unlock().unwrap();
    drop(f);
    let res = b.run_edit();
    assert_eq!(rs(rec_of(&res, "a.dwg"), "결과"), "수정됨");
}

#[test]
fn regression_6바이트_결과와_읽기_실패는_사람_확인_필요() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "tiny");
    b.env.set_readable(Some("가짜: 도면을 읽지 못함"));
    let res = b.run_edit();
    let rec = rec_of(&res, "a.dwg");
    assert_eq!(rs(rec, "결과"), "사람 확인 필요");
    assert!(rs(rec, "이유").contains("cadbridge 로 읽지 못했습니다: 가짜: 도면을 읽지 못함"));
    assert_eq!(res.count("사람 확인 필요"), 1);
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), b"AC1015");
}

#[test]
fn regression_새_파일로만_만든다() {
    // 원본의 '미리 놓인 하드링크' 시험 셋 대신: 작업용 복사본·스크립트·콘솔 출력이 이미 있는 이름이면 열어 덮지 않고 오류가 난다.
    let b = Base::new();
    let a = dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    let before = snapshot(&b.src);
    let target = b.root.join("planted");
    fs::write(&target, b"planted").unwrap();
    let scr = b.root.join("x.scr");
    fs::hard_link(&target, &scr).unwrap();
    let e = acad::run_console(&b.env, &b.env.exe, &a, &["(princ)".to_string()], &scr, 1).unwrap_err();
    assert!(!e.0.is_empty());
    assert_eq!(fs::read(&target).unwrap(), b"planted"); // 스크립트를 못 만들어 콘솔을 띄우지 않음
    assert_eq!(b.env.calls(), 0);
    assert_eq!(snapshot(&b.src), before);
}

#[test]
fn regression_상태_저장_실패가_드러남() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    dwg(&b.src.join("b.dwg"), b"AC1032", b"");
    b.env.fail_all_saves.store(true, Ordering::SeqCst);
    let res = b.run_edit();
    assert_eq!(b.env.calls(), 1);
    assert_eq!(res.failures.len(), 1);
    assert!(res.failures[0].contains("디스크 가득(가짜)"));
    let rec = rec_of(&res, "a.dwg");
    assert_eq!(rs(rec, "결과"), "오류");
    assert!(rs(rec, "이유").contains("상태 파일을 저장하지 못해 끝난 것으로 치지 않습니다"));
    assert!(rs(rec, "이유").contains("상태 파일에 배치 예정을 적지 못해 결과를 옮기지 않았습니다"));
    assert!(!b.out.join("a.dwg").exists(), "배치 예정을 못 적으면 옮기지 않는다");
    assert_eq!((res.order.clone(), res.remaining, res.count("오류")), (vec!["a.dwg".to_string()], 1, 1));
    assert!(fs::read_to_string(&res.log).unwrap().contains("상태 파일을 저장하지 못해"));
}

#[test]
fn regression_옮긴_뒤_상태_확정_실패는_다음_실행에서_다시_검사만() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    *b.env.fail_saves.lock().unwrap() = vec![2];
    let res = b.run_edit();
    assert_eq!((rs(rec_of(&res, "a.dwg"), "결과"), res.failures.len()), ("오류", 1));
    let placed = fs::read(b.out.join("a.dwg")).unwrap();
    b.env.fail_saves.lock().unwrap().clear();
    let n = b.env.calls();
    let res2 = b.run_edit();
    let rec = rec_of(&res2, "a.dwg");
    assert_eq!((rs(rec, "결과"), b.env.calls() - n), ("수정됨", 0)); // 다시 변환하지 않고 인정
    assert!(rs(rec, "이유").contains("다시 확인해 읽힘"));
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), placed);
    assert!(!fs::read_to_string(b.out.join("_작업").join("state.json")).unwrap().contains("배치 예정"));
    let res3 = b.run_edit();
    assert_eq!((rs(rec_of(&res3, "a.dwg"), "결과"), b.env.calls() - n), ("수정됨", 0));
}

#[test]
fn regression_옮긴_뒤_상태_확정_실패_뒤_결과가_바뀌면_오류() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    *b.env.fail_saves.lock().unwrap() = vec![2];
    b.run_edit();
    fs::write(b.out.join("a.dwg"), b"user file").unwrap();
    b.env.fail_saves.lock().unwrap().clear();
    let n = b.env.calls();
    let res = b.run_edit();
    let rec = rec_of(&res, "a.dwg");
    assert_eq!((rs(rec, "결과"), b.env.calls() - n), ("오류", 0));
    assert!(rs(rec, "이유").contains("덮어쓰지 않습니다"));
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), b"user file");
}

#[test]
fn regression_원본이_바뀐_도면을_처리_전에_중지하면_성공으로_안_셈() {
    let b = Base::new();
    let a = dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    dwg(&b.src.join("b.dwg"), b"AC1032", b"");
    b.run_edit();
    let mut bytes = fs::read(&a).unwrap();
    bytes.extend(b"more");
    fs::write(&a, bytes).unwrap();
    let n = b.env.calls();
    let res = b.run_edit_with(&FakeJob::new(Some(0)), 1, None, None).unwrap();
    assert_eq!((res.stopped, res.remaining, b.env.calls() - n), (true, 1, 0));
    assert_eq!((res.order.clone(), res.records.keys().cloned().collect::<Vec<_>>()), (vec!["b.dwg".to_string()], vec!["b.dwg".to_string()]));
    assert_eq!(res.counts.iter().map(|(_, c)| *c).collect::<Vec<_>>(), [0, 1, 0, 0]);
}

#[test]
fn regression_깨진_r2000_입력은_사람_확인_필요() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1015", b"");
    b.env.set_readable(Some("가짜: 머리만 남음"));
    let res = b.run_edit();
    let rec = rec_of(&res, "a.dwg");
    assert_eq!((rs(rec, "결과"), b.env.calls()), ("사람 확인 필요", 0));
    assert!(rs(rec, "이유").contains("cadbridge 로 읽지 못했습니다: 가짜: 머리만 남음"));
    assert!(b.out.join("a.dwg").is_file());
}

#[test]
fn regression_복사_중_원본이_바뀌면_오류_결과_없음() {
    let b = Base::new();
    let a = dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    let a2 = a.clone();
    *b.env.on_copy.lock().unwrap() = Some(Box::new(move |p| {
        if p == a2 {
            let mut x = b"AC1015".to_vec();
            x.extend(&fs::read(&a2).unwrap()[6..]);
            x.push(b'x');
            fs::write(&a2, x).unwrap(); // 다른 프로그램이 복사 직후 저장
        }
    }));
    let res = b.run_edit();
    let rec = rec_of(&res, "a.dwg");
    assert_eq!((rs(rec, "결과"), rs(rec, "이유"), b.env.calls()), ("오류", "처리 중 원본이 바뀜 — 다시 실행하면 다시 처리", 0));
    assert!(!b.out.join("a.dwg").exists());
    *b.env.on_copy.lock().unwrap() = None;
    let res2 = b.run_edit(); // 다시 실행하면 바뀐 원본(이제 R2000)으로 다시 판정
    assert_eq!(rs(rec_of(&res2, "a.dwg"), "결과"), "통과");
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), fs::read(&a).unwrap());
}

#[test]
fn regression_사람_확인_필요는_다시_실행에서_읽히면_풀림() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    dwg(&b.src.join("b.dwg"), b"AC1015", b"");
    b.env.set_readable(Some("가짜: 잠깐 안 됨"));
    b.run_edit();
    let before = snapshot(&b.out);
    b.env.set_readable(Some(""));
    let n = b.env.calls();
    let res = b.run_edit();
    assert_eq!((rs(rec_of(&res, "a.dwg"), "결과"), rs(rec_of(&res, "b.dwg"), "결과")), ("수정됨", "통과"));
    assert!(res.records.values().all(|v| v["이유"].as_str().unwrap().contains("다시 확인해 읽힘")));
    assert_eq!(b.env.calls() - n, 0);
    let after = snapshot(&b.out);
    assert_eq!((&after["a.dwg"], &after["b.dwg"]), (&before["a.dwg"], &before["b.dwg"]));
}

#[test]
fn regression_수식_모양_이름은_글자_셀로_들어간다() {
    // 엑셀 셀이 수식이 아니라 글자인지는 openpyxl 로 읽어 보는 #[ignore] 시험(crates/core/tests/dwg_edit_roundtrip.rs)이 본다 — 여기서는 이름이 그대로 기록되는지.
    let b = Base::new();
    for name in ["=1+1.dwg", "+A.dwg", "-B.dwg", "@C.dwg"] {
        dwg(&b.src.join(name), b"AC1015", b"");
    }
    let res = b.run_edit();
    let mut got = res.order.clone();
    got.sort();
    assert_eq!(got, ["+A.dwg", "-B.dwg", "=1+1.dwg", "@C.dwg"]);
    assert!(res.excel.unwrap().is_file());
}

#[test]
fn regression_남음은_지난_오류_도면도_센다() {
    let b = Base::new();
    for k in 0..3 {
        dwg(&b.src.join(format!("{k}.dwg")), b"AC1032", b"");
    }
    set_mode(&b, "timeout");
    let res = b.run_edit();
    assert_eq!((res.count("오류"), res.remaining), (3, 0));
    let n = b.env.calls();
    let res2 = b.run_edit_with(&FakeJob::new(Some(0)), 1, None, None).unwrap();
    assert_eq!((res2.stopped, res2.remaining, b.env.calls() - n), (true, 3, 0));
    assert_eq!((res2.order.len(), res2.records.len(), res2.counts.iter().map(|(_, c)| c).sum::<usize>()), (0, 0, 0)); // 다시 할 도면은 남음에만
}

#[test]
fn edge_이미_r2000_은_통과_그대로_복사() {
    let b = Base::new();
    let p = dwg(&b.src.join("a.dwg"), b"AC1015", b"");
    let res = b.run_edit();
    let r = rec_of(&res, "a.dwg");
    assert_eq!((rs(r, "결과"), rs(r, "원래 형식"), rs(r, "바꾼 형식")), ("통과", R2000, ""));
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), fs::read(p).unwrap());
    assert_eq!(b.env.calls(), 0);
}

#[test]
fn edge_dwg_아님과_빈_파일은_오류() {
    let b = Base::new();
    fs::write(b.src.join("zip.dwg"), b"PK\x03\x04....").unwrap();
    fs::write(b.src.join("빈.dwg"), b"").unwrap();
    let res = b.run_edit();
    for name in ["zip.dwg", "빈.dwg"] {
        let r = rec_of(&res, name);
        assert_eq!(rs(r, "결과"), "오류");
        assert!(rs(r, "이유").contains("DWG 파일이 아닙니다"));
        assert!(!b.out.join(name).exists());
    }
    assert_eq!(b.env.calls(), 0);
}

#[test]
fn edge_콘솔_시간_초과는_오류() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "timeout");
    let res = b.run_edit();
    let r = rec_of(&res, "a.dwg");
    assert_eq!(rs(r, "결과"), "오류");
    assert!(rs(r, "이유").contains("끝나지 않아"));
    assert!(!b.out.join("a.dwg").exists());
}

#[test]
fn edge_결과_머리가_다르면_오류() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "bad");
    let res = b.run_edit();
    let r = rec_of(&res, "a.dwg");
    assert_eq!((rs(r, "결과"), rs(r, "이유")), ("오류", "저장한 파일이 R2000 이 아닙니다: R2004 (AC1018)"));
    assert!(!b.out.join("a.dwg").exists());
}

#[test]
fn edge_콘솔_비정상_종료는_사람_확인_필요() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "code");
    let res = b.run_edit();
    let r = rec_of(&res, "a.dwg");
    assert_eq!(rs(r, "결과"), "사람 확인 필요");
    assert!(rs(r, "이유").contains("AutoCAD 콘솔이 비정상 종료했습니다(종료 코드 1)"));
}

#[test]
fn edge_cadbridge_없으면_머리만_보고_적음() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    b.env.set_readable(None);
    let res = b.run_edit();
    let r = rec_of(&res, "a.dwg");
    assert_eq!(rs(r, "결과"), "수정됨");
    assert!(rs(r, "이유").contains("읽기 확인 안 함"));
}

#[test]
fn edge_콘솔_비정상_종료의_사람_확인_필요는_다시_검사로_풀지_않음() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "code");
    b.run_edit();
    set_mode(&b, "ok");
    let n = b.env.calls();
    let res = b.run_edit();
    assert_eq!((rs(rec_of(&res, "a.dwg"), "결과"), b.env.calls() - n), ("사람 확인 필요", 0));
    assert!(fs::read_to_string(&res.log).unwrap().contains("이미 끝남(사람 확인 필요) — 건너뜀"));
}

#[test]
fn edge_사람_확인_필요_다시_검사에서_여전히_못_읽거나_변환기_없으면_그대로() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    b.env.set_readable(Some("가짜: 못 읽음"));
    let first = rs(rec_of(&b.run_edit(), "a.dwg"), "이유").to_string();
    for read in [Some("가짜: 또 못 읽음"), None] {
        b.env.set_readable(read);
        let n = b.env.calls();
        let res = b.run_edit();
        let rec = rec_of(&res, "a.dwg");
        assert_eq!((rs(rec, "결과"), rs(rec, "이유"), b.env.calls() - n), ("사람 확인 필요", first.as_str(), 0), "{read:?}");
    }
    b.env.set_readable(Some("")); // 나중에 읽히면 풀린다
    assert_eq!(rs(rec_of(&b.run_edit(), "a.dwg"), "결과"), "수정됨");
}

#[test]
fn edge_저장되지_않으면_콘솔_오류_줄을_이유로() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "nosave");
    let res = b.run_edit();
    let r = rec_of(&res, "a.dwg");
    assert_eq!(rs(r, "결과"), "오류");
    assert!(rs(r, "이유").contains("; error: 가짜 실패"));
}

#[test]
fn edge_하위_폴더와_다른_폴더의_같은_이름() {
    let b = Base::new();
    let a = dwg(&b.src.join("가").join("x.dwg"), b"AC1032", b"first");
    let c = dwg(&b.src.join("나").join("다").join("x.dwg"), b"AC1032", b"second");
    let res = b.run_edit_with(&NoJob, 2, None, None).unwrap();
    assert_eq!(res.order, ["가/x.dwg", "나/다/x.dwg"]);
    for (p, r) in [(&a, "가/x.dwg"), (&c, "나/다/x.dwg")] {
        let got = fs::read(b.out.join(r)).unwrap();
        assert_eq!((&got[..6], &got[6..]), (&b"AC1015"[..], &fs::read(p).unwrap()[6..]));
        assert_eq!(rs(rec_of(&res, r), "결과"), "수정됨");
    }
    let dirs: std::collections::HashSet<PathBuf> = b.env.calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
    assert_eq!(dirs.len(), 2);
}

#[test]
fn edge_한글_폴더_이름_스크립트는_ascii() {
    let b = Base::new();
    let (src, out) = (b.root.join("도면 폴더").join("하위 폴더"), b.root.join("결과 폴더(한글)"));
    dwg(&src.join("한글 도면.dwg"), b"AC1032", b"");
    let res = b.run_edit_with(&NoJob, 1, Some(&src), Some(&out)).unwrap();
    assert_eq!(rs(rec_of(&res, "한글 도면.dwg"), "결과"), "수정됨");
    assert_eq!(&fs::read(out.join("한글 도면.dwg")).unwrap()[..6], b"AC1015");
    let calls = b.env.calls.lock().unwrap();
    let (dwgp, body) = &calls[0];
    assert!(dwgp.file_name().unwrap().to_string_lossy().is_ascii() && body.is_ascii() && dwgp.parent().unwrap().file_name().unwrap().to_string_lossy().is_ascii());
    assert_eq!(dwgp.parent().unwrap().parent().unwrap(), pipeline::plain(&out).join("_작업"));
    assert!(dwgp.parent().unwrap().file_name().unwrap().to_string_lossy().starts_with("run_"));
}

#[test]
fn edge_실행마다_새_작업_폴더() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "timeout");
    b.run_edit();
    set_mode(&b, "ok");
    b.run_edit();
    let calls = b.env.calls.lock().unwrap();
    let (d1, d2) = (calls[0].0.parent().unwrap().to_path_buf(), calls[1].0.parent().unwrap().to_path_buf());
    assert_ne!(d1, d2);
    for d in [&d1, &d2] {
        assert!(d.file_name().unwrap().to_string_lossy().len() > "run_YYYYmmdd_HHMMSS_".len(), "{}", d.display()); // 시각 뒤 임의 글자
    }
    assert_eq!(b.env.listings.lock().unwrap()[1], ["d0001.dwg", "d0001.scr"]); // 콘솔이 돌 때 결과 이름 자리는 비어 있다
}

#[test]
fn edge_중지_뒤_이어_하기() {
    let b = Base::new();
    for k in 0..3 {
        dwg(&b.src.join(format!("{k}.dwg")), b"AC1032", b"");
    }
    let res = b.run_edit_with(&FakeJob::new(Some(1)), 1, None, None).unwrap();
    assert_eq!((res.stopped, res.remaining, res.order.clone()), (true, 2, vec!["0.dwg".to_string()]));
    assert_eq!(b.env.calls(), 1);
    assert!(res.excel.as_ref().unwrap().is_file());
    let res2 = b.run_edit();
    assert_eq!((res2.stopped, res2.remaining, res2.order.clone()), (false, 0, vec!["0.dwg".into(), "1.dwg".into(), "2.dwg".into()]));
    assert_eq!(b.env.calls(), 3);
    assert_ne!(res.excel, res2.excel);
    assert!(res2.records.values().all(|r| r["결과"] == "수정됨"));
    assert!(res2.failures.is_empty());
}

#[test]
fn edge_오류_도면은_다시_실행하면_다시_한다() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    set_mode(&b, "timeout");
    b.run_edit();
    set_mode(&b, "ok");
    let n = b.env.calls();
    let res = b.run_edit();
    assert_eq!((rs(rec_of(&res, "a.dwg"), "결과"), b.env.calls() - n), ("수정됨", 1));
}

#[test]
fn edge_결과_폴더의_다른_파일은_덮어쓰지_않음() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1015", b"");
    fs::create_dir(&b.out).unwrap();
    fs::write(b.out.join("a.dwg"), b"user file").unwrap();
    let res = b.run_edit();
    assert_eq!(rs(rec_of(&res, "a.dwg"), "결과"), "오류");
    assert_eq!(fs::read(b.out.join("a.dwg")).unwrap(), b"user file");
}

#[test]
fn edge_엑셀_제어_문자와_긴_글은_셀에_맞게_다듬는다() {
    // 다듬은 글(제어 문자 제거·셀 한도)은 openpyxl 로 읽어 보는 #[ignore] 시험이 본다. 여기서는 파일이 만들어지는지.
    let dir = tempfile::tempdir().unwrap();
    let mut recs = serde_json::Map::new();
    recs.insert("a".into(), json!({"도면": "a\u{1}b\u{1f}.dwg", "결과": "오류", "이유": "가".repeat(40000), "걸린 시간": 1}));
    let path = pipeline::write_excel(&dir.path().join("x.xlsx"), &["원래 형식", "바꾼 형식"], &recs, &["a".to_string()], &[("오류".to_string(), 1)], 0, &[]).unwrap();
    assert!(path.is_file());
}

#[test]
fn edge_빈_폴더() {
    let b = Base::new();
    assert!(matches!(b.run(KindSel::SaveAs, None, None), Err(DwgError::Folder(_))));
    assert_eq!(preview(&b, KindSel::SaveAs, None).unwrap().len(), 0);
}

#[test]
fn edge_autocad_없으면_시작하지_않음() {
    struct NoAcad(Fake);
    impl Env for NoAcad {
        fn read_drawing(&self, p: &Path) -> Result<Value, String> {
            self.0.read_drawing(p)
        }
        fn readable(&self, p: &Path, w: &Path) -> Option<String> {
            self.0.readable(p, w)
        }
        fn console_path(&self, _c: Option<&str>) -> Option<PathBuf> {
            None
        }
        fn run(&self, c: &[String], t: Duration) -> Result<(i32, Vec<u8>), RunError> {
            self.0.run(c, t)
        }
    }
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    let env = NoAcad(Fake::new(&b.env.exe));
    let e = pipeline::run(&env, &NoJob, &b.src, &b.out, KindSel::SaveAs, None, &RunOptions::default()).unwrap_err();
    assert!(matches!(&e, DwgError::AutoCad(m) if m.contains("AutoCAD 를 찾지 못했습니다")), "{e:?}");
    assert!(!b.out.exists());
}

#[test]
fn golden_형식_이름_표() {
    let dir = tempfile::tempdir().unwrap();
    let table = [
        ("AC1009", "R11/R12 (AC1009)"),
        ("AC1014", "R14 (AC1014)"),
        ("AC1015", "R2000 (AC1015)"),
        ("AC1018", "R2004 (AC1018)"),
        ("AC1021", "R2007 (AC1021)"),
        ("AC1024", "R2010 (AC1024)"),
        ("AC1027", "R2013 (AC1027)"),
        ("AC1032", "R2018 (AC1032)"),
        ("AC1099", "알 수 없는 판 (AC1099)"),
    ];
    for (head, name) in table {
        let p = dwg(&dir.path().join(format!("{head}.dwg")), head.as_bytes(), b"");
        assert_eq!(saveas::format_name(&saveas::head_of(&p).unwrap()).unwrap(), name);
    }
    for bad in [&b"PK\x03\x04ab"[..], b"", b"\xff\xfeAC10"] {
        let p = dir.path().join("bad.dwg");
        fs::write(&p, bad).unwrap();
        assert!(saveas::format_name(&saveas::head_of(&p).unwrap()).is_err());
    }
}

#[test]
fn golden_콘솔_출력_해독() {
    let le = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let with_bom = |s: &str| [vec![0xff, 0xfe], le(s)].concat();
    let samples: Vec<(Vec<u8>, &str)> = vec![
        (with_bom("Command: SAVEAS\r\n"), "Command: SAVEAS\r\n"), // BOM 있는 UTF-16
        (le("Command: SAVEAS\r\n"), "Command: SAVEAS\r\n"),      // BOM 없는 UTF-16LE(콘솔 기본)
        (le("명령: 저장 한글\r\n"), "명령: 저장 한글\r\n"),
        (b"Command: x\r\n".to_vec(), "Command: x\r\n"), // ascii(짝수 길이)
        (b"Command: SAVEAS 2000\n".to_vec(), "Command: SAVEAS 2000\n"),
        ("명령: 저장".as_bytes().to_vec(), "명령: 저장"),
        ([vec![0xef, 0xbb, 0xbf], "명령".as_bytes().to_vec()].concat(), "명령"),
        (encoding_rs::EUC_KR.encode("명령: 저장").0.into_owned(), "명령: 저장"), // cp949
        (vec![], ""),
    ];
    for (raw, want) in samples {
        assert_eq!(acad::decode(&raw), want, "{raw:?}");
    }
}

fn sample(b: &Base) {
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    dwg(&b.src.join("b.dwg"), b"AC1015", b"");
    dwg(&b.src.join("sub").join("c.dwg"), b"AC1018", b"");
    fs::write(b.src.join("d.dwg"), b"hello world").unwrap();
}

#[test]
fn golden_결과_분류와_요약() {
    let b = Base::new();
    sample(&b);
    let res = b.run_edit_with(&NoJob, 2, None, None).unwrap();
    assert_eq!(res.order, ["a.dwg", "b.dwg", "d.dwg", "sub/c.dwg"]);
    assert_eq!(res.counts, [("통과".to_string(), 1), ("수정됨".to_string(), 2), ("사람 확인 필요".to_string(), 0), ("오류".to_string(), 1)]);
    assert_eq!((res.remaining, res.stopped, res.failures.len()), (0, false, 0));
    assert_eq!(rs(rec_of(&res, "a.dwg"), "이유"), "R2018 (AC1032) → R2000; 결과 파일 머리 AC1015·cadbridge 읽기 확인");
    assert_eq!(rs(rec_of(&res, "b.dwg"), "이유"), "이미 R2000 — 그대로 복사; 결과 파일 머리 AC1015·cadbridge 읽기 확인");
    assert_eq!(rs(rec_of(&res, "d.dwg"), "이유"), "DWG 파일이 아닙니다(파일 머리 'hello ')");
    assert_eq!((rs(rec_of(&res, "a.dwg"), "바꾼 형식"), rs(rec_of(&res, "b.dwg"), "바꾼 형식")), ("R2000 (AC1015)", ""));
    assert!(res.log.file_name().unwrap().to_string_lossy().starts_with("실행기록_"));
    assert!(res.excel.as_ref().unwrap().file_name().unwrap().to_string_lossy().starts_with("도면수정_결과_"));
    assert!(fs::read_to_string(&res.log).unwrap().contains("a.dwg: 수정됨"));
    let st = fs::read_to_string(b.out.join("_작업").join("state.json")).unwrap();
    assert!(st.contains("\"원본 지문\"") && st.contains("\"결과 지문\""));
    assert!(st.contains("\n \"작업 종류\": \"저장 형식 바꾸기\""), "들여쓰기 1칸(json indent=1): {st}");
}

#[test]
fn golden_다시_검사와_그대로_복사_이유() {
    let b = Base::new();
    dwg(&b.src.join("a.dwg"), b"AC1032", b"");
    dwg(&b.src.join("b.dwg"), b"AC1015", b"");
    dwg(&b.src.join("c.dwg"), b"AC1015", b"");
    b.env.set_readable(Some("못 읽음"));
    b.run_edit();
    fs::remove_file(b.out.join("c.dwg")).unwrap(); // c 는 다시 처리(cadbridge 없음)
    b.env.set_readable(None);
    b.run_edit();
    b.env.set_readable(Some(""));
    let res = b.run_edit();
    let got: Vec<(String, String)> = ["a.dwg", "b.dwg", "c.dwg"].iter().map(|r| (rs(rec_of(&res, r), "결과").to_string(), rs(rec_of(&res, r), "이유").to_string())).collect();
    assert_eq!(
        got,
        [
            ("수정됨".to_string(), "R2018 (AC1032) → R2000; 결과 파일 머리 AC1015 확인; cadbridge 로 읽지 못했습니다: 못 읽음 → 다시 확인해 읽힘".to_string()),
            ("통과".to_string(), "이미 R2000 — 그대로 복사; 결과 파일 머리 AC1015 확인; cadbridge 로 읽지 못했습니다: 못 읽음 → 다시 확인해 읽힘".to_string()),
            ("통과".to_string(), "이미 R2000 — 그대로 복사; 결과 파일 머리 AC1015 확인(읽기 확인 안 함 — 변환기 cadbridge.exe 없음)".to_string()),
        ]
    );
    let st = fs::read_to_string(b.out.join("_작업").join("state.json")).unwrap();
    assert!(!st.contains("다시 검사") && !st.contains("배치 예정"));
}

#[test]
fn golden_미리_보기() {
    let b = Base::new();
    sample(&b);
    let job = FakeJob::new(None);
    let rows = pipeline::preview(&b.env, &job, &b.src, KindSel::SaveAs, None).unwrap();
    let want = json!([
        {"도면": "a.dwg", "바꿀 것": "바꿈", "이유": "R2018 (AC1032) → R2000", "원래 형식": "R2018 (AC1032)", "바꾼 형식": ""},
        {"도면": "b.dwg", "바꿀 것": "그대로", "이유": "이미 R2000 — 그대로 복사", "원래 형식": "R2000 (AC1015)", "바꾼 형식": ""},
        {"도면": "d.dwg", "바꿀 것": "오류", "이유": "DWG 파일이 아닙니다(파일 머리 'hello ')", "원래 형식": "", "바꾼 형식": ""},
        {"도면": "sub/c.dwg", "바꿀 것": "바꿈", "이유": "R2004 (AC1018) → R2000", "원래 형식": "R2004 (AC1018)", "바꾼 형식": ""}
    ]);
    assert_eq!(Value::Array(rows.into_iter().map(Value::Object).collect()), want);
    assert_eq!(*job.last_progress.lock().unwrap(), 1.0);
    assert!(!b.out.exists());
}

#[test]
fn edge_미리_보기_중지는_멈춤으로() {
    let b = Base::new();
    sample(&b);
    assert_eq!(pipeline::preview(&b.env, &FakeJob::new(Some(1)), &b.src, KindSel::SaveAs, None), Err(DwgError::Cancelled));
}

#[test]
fn edge_콘솔_찾기는_가장_새_판() {
    let dir = tempfile::tempdir().unwrap();
    for y in ["AutoCAD 2023", "AutoCAD 2025", "AutoCAD 2024", "AutoCAD LT 2026", "기타"] {
        fs::create_dir_all(dir.path().join(y)).unwrap();
        fs::write(dir.path().join(y).join("accoreconsole.exe"), b"").unwrap();
    }
    fs::create_dir_all(dir.path().join("AutoCAD 2030")).unwrap(); // 콘솔 없는 판
    assert_eq!(acad::newest_console(dir.path()).unwrap(), dir.path().join("AutoCAD 2025").join("accoreconsole.exe"));
    assert_eq!(acad::newest_console(&dir.path().join("없음")), None);
    let mut g = EnvGuard::new(&[("ProgramFiles", Some(dir.path().to_str().unwrap()))]);
    g.set("ProgramFiles", Some(dir.path().to_str().unwrap()));
    let cfg = dir.path().join("직접.exe");
    assert_eq!(acad::console_path(None), None, "ProgramFiles\\Autodesk 가 없으면 못 찾음");
    fs::write(&cfg, b"").unwrap();
    assert_eq!(acad::console_path(Some(cfg.to_str().unwrap())), Some(cfg.clone())); // 설정에 적은 파일이 먼저
    assert_eq!(acad::console_errors("a\n; 오류: x\n  ; Error: y \nz"), ["; 오류: x", "; Error: y"]);
}

// ---------- 화면 쪽 순수 함수(원본 test_drawbom_v1430_dwgedit_tab·v1420 tab) ----------

mod tab {
    use super::*;
    use crate::tools::dwg_edit::view as V;

    fn vv(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
    }

    fn rec(name: &str, result: &str, why: &str, fmt: &str) -> serde_json::Map<String, Value> {
        let mut m = serde_json::Map::new();
        for (k, v) in [("도면", name), ("결과", result), ("이유", why), ("원래 형식", fmt)] {
            m.insert(k.into(), json!(v));
        }
        m
    }

    fn sketch() -> Vec<serde_json::Map<String, Value>> {
        vec![
            rec("A-001.dwg", "수정됨", "R2018 (AC1032) → R2000; 결과 파일 머리 AC1015 확인", "R2018 (AC1032)"),
            rec("A-003.dwg", "통과", "이미 R2000 — 그대로 복사", "R2000 (AC1015)"),
            rec("메모.dwg", "오류", "DWG 파일이 아닙니다(파일 머리 'hello?')", ""),
            rec("B-002.dwg", "사람 확인 필요", "확인 필요", "R2010 (AC1024)"),
        ]
    }

    fn result(rows: &[serde_json::Map<String, Value>], counts: Value, remaining: i64, fails: Option<Vec<&str>>) -> Value {
        let recs: serde_json::Map<String, Value> = rows.iter().map(|r| (r["도면"].as_str().unwrap().to_string(), Value::Object(r.clone()))).collect();
        let order: Vec<Value> = rows.iter().map(|r| r["도면"].clone()).collect();
        let mut v = json!({"기록": recs, "순서": order, "요약": counts, "중지": false, "남음": remaining, "엑셀": "x.xlsx", "실행기록": "x.log"});
        if let Some(f) = fails {
            v["실패"] = json!(f);
        }
        v
    }

    #[test]
    fn golden_표_요약_경고_줄() {
        let res = result(&sketch(), json!({"통과": 20, "수정됨": 15, "사람 확인 필요": 0, "오류": 1}), 0, None);
        let rows = V::run_rows(&res);
        let vals: Vec<Vec<String>> = rows.iter().map(V::row_values).collect();
        assert_eq!(vals[0], ["수정됨", "A-001.dwg", "R2018 (AC1032)", "R2018 (AC1032) → R2000; 결과 파일 머리 AC1015 확인"]);
        assert_eq!(vals[2], ["오류", "메모.dwg", "", "DWG 파일이 아닙니다(파일 머리 'hello?')"]);
        assert_eq!(V::summary_line(&rows, false, Some(&res), &V::where_text("결과 폴더", "/x/결과")), "통과 20 · 수정됨 15 · 오류 1 · 결과 폴더: 결과");
        assert_eq!(V::run_status(&res), ("통과 20 · 수정됨 15 · 오류 1".to_string(), "warn"));
        let bad: Vec<bool> = rows.iter().map(|r| V::BAD.contains(&r["결과"].as_str().unwrap())).collect();
        assert_eq!(bad, [false, false, true, true]);
    }

    #[test]
    fn regression_실행_문제는_오류로_보임() {
        let clean = json!({"통과": 2, "수정됨": 0, "사람 확인 필요": 0, "오류": 0});
        let rows = &sketch()[1..2];
        for (fails, status) in [
            (vec!["상태 파일을 저장하지 못했습니다: 디스크 가득"], "실행 중 문제가 있었습니다 — 상태 파일을 저장하지 못했습니다: 디스크 가득"),
            (vec!["첫 문제", "둘째", "셋째"], "실행 중 문제가 있었습니다 — 첫 문제 외 2건"),
        ] {
            let n = fails.len();
            let res = result(rows, clean.clone(), 0, Some(fails));
            assert_eq!(V::run_status(&res), (status.to_string(), "error"));
            assert_eq!(V::summary_line(&V::run_rows(&res), false, Some(&res), "결과 폴더: 결과"), format!("통과 2 · 실행 문제 {n} · 결과 폴더: 결과"));
        }
        let res = result(rows, clean, 0, Some(vec![])); // 빈 목록이면 정상
        assert_eq!(V::run_status(&res), ("통과 2".to_string(), "ok"));
        assert_eq!(V::summary_line(&V::run_rows(&res), false, Some(&res), "결과 폴더: 결과"), "통과 2 · 결과 폴더: 결과");
    }

    #[test]
    fn edge_사람_확인_줄은_경고_거르기_요약() {
        let human = vec![rec("C-1.dwg", "사람 확인 필요", "결과 파일을 읽어 확인하지 못했습니다", "R2018 (AC1032)"), rec("C-2.dwg", "사람 확인 필요", "x", "R2013 (AC1027)"), sketch()[1].clone()];
        let res = result(&human, json!({"통과": 1, "수정됨": 0, "사람 확인 필요": 2, "오류": 0}), 0, None);
        assert_eq!(V::summary_line(&human, false, Some(&res), "결과 폴더: 결과"), "통과 1 · 사람 확인 필요 2 · 결과 폴더: 결과");
        assert_eq!(V::run_status(&res), ("통과 1 · 사람 확인 필요 2".to_string(), "warn"));
        assert_eq!(V::filter_rows(&human, "사람 확인 필요"), [0, 1]);
    }

    #[test]
    fn edge_옛_결과는_실패_칸이_없고_남음은_표에_없는_도면도_센다() {
        let res = result(&sketch()[1..2], json!({"통과": 1}), 3, None);
        assert!(res.get("실패").is_none());
        let want = "통과 1 · 남은 도면 3 — 다시 [실행]하면 이어서";
        assert_eq!(V::run_status(&res), (want.to_string(), "warn"));
        assert_eq!(V::summary_line(&V::run_rows(&res), false, Some(&res), "결과 폴더: 결과"), format!("{want} · 결과 폴더: 결과"));
        assert_eq!(V::run_rows(&res).len(), 1);
        let none = {
            let mut r = result(&sketch()[1..2], json!({"통과": 1}), 0, None);
            r["엑셀"] = Value::Null;
            r
        };
        assert_eq!(V::run_status(&none), (V::NO_EXCEL.to_string(), "warn"));
    }

    #[test]
    fn edge_거르기_항목은_미리_보기와_실행을_따름() {
        assert_eq!(V::filter_items(false), ["전체", "통과", "수정됨", "사람 확인 필요", "오류"]);
        assert_eq!(V::filter_items(true), ["전체", "바꿈", "그대로", "새 형식", "오류"]);
        assert_eq!(V::PREVIEW, ["바꿈", "그대로", "새 형식", "오류"]);
        let rows = sketch();
        assert_eq!(V::filter_rows(&rows, "오류"), [2]);
        assert_eq!(V::filter_rows(&rows, "전체").len(), 4);
    }

    #[test]
    fn golden_새_형식_미리_보기_표() {
        let rows = vec![
            json!({"도면": "A.dwg", "바꿀 것": "새 형식", "이유": "R2018 (AC1032) — 미리 보기 없이 실행만 됨", "원래 형식": "R2018 (AC1032)", "이름 바꿈": "", "합침": "", "색": "", "선 종류": ""}),
            json!({"도면": "B.dwg", "바꿀 것": "바꿈", "이유": "레이어 이름 1", "원래 형식": "R2000 (AC1015)", "이름 바꿈": 1, "합침": 0, "색": 0, "선 종류": 0}),
        ];
        let rows: Vec<_> = rows.into_iter().map(|v| v.as_object().unwrap().clone()).collect();
        let pv = V::preview_rows(&rows);
        let vals: Vec<Vec<String>> = pv.iter().map(V::row_values).collect();
        assert_eq!(vals, [["새 형식", "A.dwg", "R2018 (AC1032)", "R2018 (AC1032) — 미리 보기 없이 실행만 됨"], ["바꿈", "B.dwg", "R2000 (AC1015)", "레이어 이름 1"]]);
        assert_eq!(V::summary_line(&pv, true, None, &V::where_text("도면 폴더", "/a/도면")), "미리 보기 · 바꿈 1 · 새 형식 1 · 도면 폴더: 도면");
        assert_eq!(V::summary_line(&[], true, None, ""), "미리 보기 · DWG 0");
        assert_eq!(V::where_text("결과 폴더", "/"), "결과 폴더: /"); // 폴더 이름이 없으면 경로 그대로
    }

    #[test]
    fn golden_도움말은_실제_단추를_부름() {
        let named: std::collections::BTreeSet<&str> = Regex::new(r"\[([^\]]+)\]").unwrap().captures_iter(V::HELP).map(|c| c.get(1).unwrap().as_str()).collect();
        assert_eq!(named, ["규칙 편집…", "미리 보기", "붙여넣기", "실행", "저장", "중지", "찾아보기", "결과 엑셀 열기", "결과 폴더 열기"].into_iter().collect());
        assert_eq!(V::HELP.lines().count(), 12);
        assert!(V::HELP.lines().last().unwrap().starts_with("9. 결과 폴더에 같은 이름의 다른 파일이 있어 '오류'가 난 도면은"));
        for w in ["_작업", "AutoCAD", "R2000", "BOM 검사", "결과 엑셀", "실행 기록", "읽기만", "다른 곳으로 옮기거나 새 결과 폴더를"] {
            assert!(V::HELP.contains(w), "{w}");
        }
        assert!(!Regex::new(r"\d+\.\d+\.\d+|cadbridge|accoreconsole|20\d\d-|\?").unwrap().is_match(V::HELP));
    }

    #[test]
    fn edge_글자_칸은_공백을_지키고_레이어_칸은_자른다() {
        assert_eq!(
            Value::Array(V::rows_to_rules("글자", &vv(&[&["ABC ", " X", " 부분 "], &["   ", "x", ""]]))),
            json!([{"찾기": "ABC ", "바꾸기": " X", "일치": "부분"}, {"찾기": null, "바꾸기": "x", "일치": "완전"}])
        );
        assert_eq!(Value::Array(V::rows_to_rules("레이어", &vv(&[&[" A ", " B ", " 3 ", " DASHED "]]))), json!([{"이름": "A", "새_이름": "B", "색": 3, "선_종류": "DASHED"}]));
        assert_eq!(V::paste_rows("ABC \t X\t 부분\n", "글자").unwrap(), vv(&[&["ABC ", " X", "부분"]]));
        assert_eq!(V::paste_rows(" A \t B \t 3 \n", "레이어").unwrap(), vv(&[&["A", "B", "3", ""]]));
    }

    #[test]
    fn edge_따옴표_붙여넣기() {
        let text = "\"A\"\"B\"\t\"B\tC\"\t부분\r\n\"줄\n바꿈\"\tX\r\n";
        assert_eq!(V::paste_rows(text, "글자").unwrap(), vv(&[&["A\"B", "B\tC", "부분"], &["줄\n바꿈", "X", ""]]));
        assert_eq!(V::paste_rows("\" A \"\t\"B\"\"1\"\r\n", "레이어").unwrap(), vv(&[&["A", "B\"1", "", ""]]));
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.yaml");
        let rows = vv(&[&["A\"B", "B\tC", "부분"], &["줄\n바꿈", "X", "완전"]]);
        let e = V::save_section("글자", &rows, Some(&p)).unwrap_err(); // 칸 안 줄바꿈은 패키지 검사 글
        assert!(e.contains("글자 2번째 줄: 찾기에 줄바꿈은 쓸 수 없습니다"), "{e}");
        assert!(!p.exists());
    }

    #[test]
    fn edge_붙여넣기_줄_나누기() {
        let text = "A\tB\t3\tDASHED\r\n\r\n  \t \nC\tD\nE\t\t\t\t넘는 칸\n레이어 이름\t새 이름\t색 번호\t선 종류\n";
        assert_eq!(V::paste_rows(text, "레이어").unwrap(), vv(&[&["A", "B", "3", "DASHED"], &["C", "D", "", ""], &["E", "", "", ""]]));
        assert_eq!(V::paste_rows("가\t나\n다\t라\t부분\n\t\t완전\n", "글자").unwrap(), vv(&[&["가", "나", ""], &["다", "라", "부분"]])); // 일치만 있는 줄은 빈 줄
        assert!(V::paste_rows("", "글자").unwrap().is_empty());
        assert_eq!(V::paste_rows("한 칸", "글자").unwrap(), vv(&[&["한 칸", "", ""]]));
    }

    #[test]
    fn edge_표_줄과_규칙() {
        let rows = vv(&[&["A", "", "07", " "], &["B", "C", "빨강", "DASHED"], &["D", "", "", ""]]);
        assert_eq!(
            Value::Array(V::rows_to_rules("레이어", &rows)),
            json!([{"이름": "A", "새_이름": null, "색": 7, "선_종류": null}, {"이름": "B", "새_이름": "C", "색": "빨강", "선_종류": "DASHED"}, {"이름": "D", "새_이름": null, "색": null, "선_종류": null}])
        );
        assert_eq!(Value::Array(V::rows_to_rules("글자", &vv(&[&["가", "나", ""], &["x", "", "부분"]]))), json!([{"찾기": "가", "바꾸기": "나", "일치": "완전"}, {"찾기": "x", "바꾸기": null, "일치": "부분"}]));
        let rules = R::validate(&json!({"레이어": [{"이름": "OLD", "새_이름": "NEW", "색": 3}, {"이름": "치수", "선_종류": "DASHED"}], "글자": [{"찾기": "가", "바꾸기": "나", "일치": "부분"}]})).unwrap();
        assert_eq!(V::rules_to_rows("레이어", &rules), vv(&[&["OLD", "NEW", "3", ""], &["치수", "", "", "DASHED"]]));
        let back = V::rows_to_rules("레이어", &V::rules_to_rows("레이어", &rules));
        assert_eq!(R::validate(&json!({"레이어": back})).unwrap().layers, rules.layers); // 왕복
        let back = V::rows_to_rules("글자", &V::rules_to_rows("글자", &rules));
        assert_eq!(R::validate(&json!({"글자": back})).unwrap().texts, rules.texts);
    }

    fn rules_fixture() -> Value {
        json!({"레이어": [{"이름": "OLD", "새_이름": "NEW", "색": 3}, {"이름": "치수", "선_종류": "DASHED"}], "글자": [{"찾기": "가", "바꾸기": "나", "일치": "부분"}]})
    }

    #[test]
    fn regression_저장은_다른_작업_규칙을_지킴() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.yaml");
        R::save_rules(&rules_fixture(), Some(&p)).unwrap();
        assert_eq!(V::save_section("글자", &vv(&[&["가", "다", "완전"]]), Some(&p)), Ok(1));
        let got = serde_json::to_value(R::load_rules(Some(&p)).unwrap()).unwrap();
        assert_eq!(got["글자"], json!([{"찾기": "가", "바꾸기": "다", "일치": "완전"}]));
        assert_eq!(got["레이어"], serde_json::to_value(R::validate(&rules_fixture()).unwrap()).unwrap()["레이어"]); // 다른 작업의 규칙은 그대로
        assert_eq!(V::save_section("레이어", &vv(&[&["OLD", "NEW", "5", ""]]), Some(&p)), Ok(1));
        let got = serde_json::to_value(R::load_rules(Some(&p)).unwrap()).unwrap();
        assert_eq!(got["레이어"], json!([{"이름": "OLD", "새_이름": "NEW", "색": 5, "선_종류": null}]));
        assert_eq!(got["글자"], json!([{"찾기": "가", "바꾸기": "다", "일치": "완전"}]));
    }

    #[test]
    fn regression_틀린_규칙은_저장하지_않고_줄_번호는_빈_줄을_뺀_표와_맞음() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.yaml");
        R::save_rules(&rules_fixture(), Some(&p)).unwrap();
        let before = fs::read(&p).unwrap();
        let rows = vv(&[&["OLD", "NEW", "빨강", ""], &["치수", "", "", "DASHED"], &["", "X", "", ""]]);
        let e = V::save_section("레이어", &rows, Some(&p)).unwrap_err();
        assert!(e.contains("레이어 1번째 줄: 색은 1~255 정수여야 합니다(지금 '빨강')"), "{e}");
        assert!(e.contains("레이어 3번째 줄: 이름이 비었습니다"), "{e}"); // 이름 없이 새 이름만 있는 줄은 빈 줄이 아니다
        assert_eq!(fs::read(&p).unwrap(), before);
    }

    #[test]
    fn regression_저장_직전_파일을_다시_읽어_깨졌으면_저장하지_않음() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.yaml");
        fs::write(&p, "레이어: [\n").unwrap();
        let e = V::save_section("글자", &vv(&[&["가", "마", "완전"]]), Some(&p)).unwrap_err();
        assert!(e.starts_with("규칙 파일을 다시 읽지 못해 저장하지 않았습니다 — 규칙 파일을 읽지 못했습니다"), "{e}");
        assert_eq!(fs::read_to_string(&p).unwrap(), "레이어: [\n");
    }

    #[test]
    fn edge_빈_줄은_빼고_저장하고_글자_칸_공백은_왕복() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("r.yaml");
        assert_eq!(V::save_section("글자", &vv(&[&["", "", "완전"], &["C", "D", "부분"], &["", "", "완전"]]), Some(&p)), Ok(1));
        assert_eq!(serde_json::to_value(R::load_rules(Some(&p)).unwrap()).unwrap()["글자"], json!([{"찾기": "C", "바꾸기": "D", "일치": "부분"}]));
        assert_eq!(V::save_section("글자", &vv(&[&["ABC ", " X", "완전"]]), Some(&p)), Ok(1));
        let rows = V::rules_to_rows("글자", &R::load_rules(Some(&p)).unwrap());
        assert_eq!(rows, vv(&[&["ABC ", " X", "완전"]]));
        let e = V::save_section("글자", &vv(&[&["  ", " X", "완전"]]), Some(&p)).unwrap_err(); // 공백만이면 빈 칸 — 검사 글
        assert!(e.contains("글자 1번째 줄: 찾을 글자가 비었습니다"), "{e}");
    }

    #[test]
    fn golden_창_모양_열과_안내() {
        assert_eq!(V::columns("레이어").iter().map(|c| c.0).collect::<Vec<_>>(), ["레이어 이름", "새 이름", "색 번호", "선 종류"]);
        assert_eq!(V::columns("글자").iter().map(|c| c.0).collect::<Vec<_>>(), ["찾을 글자", "바꿀 글자", "일치"]);
        assert!(V::info("레이어").contains("새 이름의 레이어가 이미 있으면 그 레이어로 합칩니다"));
        assert!(V::info("글자").contains("서식이 든 여러 줄 글자는 바꾸지 않고 '사람 확인 필요'로 남깁니다"));
    }
}
