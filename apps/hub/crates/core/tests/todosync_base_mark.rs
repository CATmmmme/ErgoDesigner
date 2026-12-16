//! 이진 영역의 기준 표식 시험(R0726 4a 남은 한계) — 사진 같은 이진 영역이 `state.json` 의 `Rec.base` 에 값을 통째로 싣지 않고 표식(sha256·크기)만 남기며,
//! 합치기·휴지통 판정이 그 표식으로 동작하는 것을 본다. 영역 `BlobArea` 는 지어낸 바이트를 `{"bin": "<16진>"}` 로 엔진에 싣는다(`marks = false` 면 옛 동작 = 값 통째 — 비교용).
//! 서버 찾기·띄우기는 `todosync_second_area.rs` 와 같다(못 찾으면 실패, 건너뛰려면 `TODOSYNC_E2E=skip`). 값은 지어낸 것이고 폴더는 임시 폴더다(127.0.0.1 만).

use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use drawbom_core::todosync::crypto::CHECK_TEXT;
use drawbom_core::todosync::merge::Merged;
use drawbom_core::todosync::{base_mark_matches, base_mark_of, connect_with, is_base_mark, sync_once_with, Area, ErrKind, Env, Merge, Report, Spec, SyncError, Unreadable};
use serde_json::{json, Value};

mod todosync_common;
use todosync_common::server_bin;

const PW: &str = "시험용 볼트 암호 기준 표식 1234";

/// 빈 포트 — 같은 시험 실행 안에서는 한 번 준 포트를 다시 주지 않는다(병렬 시험이 같은 포트를 집지 않게)
fn free_port() -> u16 {
    static GIVEN: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());
    let mut given = GIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        let p = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        if !given.contains(&p) {
            given.push(p);
            return p;
        }
    }
}

/// 임시 폴더에서 도는 서버 한 대
struct Srv {
    bin: PathBuf,
    child: Option<Child>,
    port: u16,
    base: String,
    restarts: u32,
    root: tempfile::TempDir,
}

impl Srv {
    fn start() -> Option<Srv> {
        let Some(bin) = server_bin() else {
            if std::env::var("TODOSYNC_E2E").is_ok_and(|v| v == "skip") {
                eprintln!("건너뜀(TODOSYNC_E2E=skip): 동기화 서버 실행 파일이 없어요");
                return None;
            }
            panic!("동기화 서버 실행 파일을 못 찾았어요 — 환경변수 ERGO_NOTE_SERVER_BIN 에 경로를 주거나 이 파일 머리말의 빌드 명령으로 만드세요(서버 없는 PC 에서 건너뛰려면 TODOSYNC_E2E=skip).");
        };
        let port = free_port();
        let root = tempfile::Builder::new().prefix("hub_sync_e2e_").tempdir().unwrap();
        fs::create_dir_all(root.path().join("web")).unwrap();
        let mut s = Srv { bin, child: None, port, base: format!("http://127.0.0.1:{port}"), restarts: 0, root };
        s.spawn(false);
        let ver = Command::new(&s.bin).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        eprintln!("서버: {} ({ver})", s.bin.display());
        Some(s)
    }

    fn data(&self) -> PathBuf {
        self.root.path().join("srv-data")
    }

    /// 서버를 띄운다. 바로 끝나면(포트를 다른 연결이 쓰는 중 등) 그 까닭을 돌려준다
    fn try_spawn(&mut self) -> Result<(), String> {
        let log = fs::File::create(self.root.path().join(format!("server-{}.log", self.restarts))).unwrap();
        let child = Command::new(&self.bin)
            // 운영 설정 파일을 읽지 않게 없는 파일을 가리키고, 자료 폴더·주소·웹 폴더는 모두 임시 값으로 덮는다
            .args(["--config", self.root.path().join("none.json").to_str().unwrap(), "--data", self.data().to_str().unwrap(), "--host", "127.0.0.1", "--port", &self.port.to_string(), "--web", self.root.path().join("web").to_str().unwrap()])
            .stdin(Stdio::null())
            .stdout(Stdio::from(log.try_clone().unwrap()))
            .stderr(Stdio::from(log))
            .spawn()
            .expect("서버 실행");
        self.child = Some(child);
        let log_path = self.root.path().join(format!("server-{}.log", self.restarts));
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            // 내가 띄운 서버가 살아 있고 그 서버가 답해야 한다(다른 시험의 서버·남의 프로세스가 같은 포트에 답하는 것을 준비 완료로 보지 않는다)
            if let Some(st) = self.child.as_mut().unwrap().try_wait().unwrap() {
                self.child = None;
                self.restarts += 1;
                return Err(format!("서버가 바로 끝났어요({st}): {}", fs::read_to_string(&log_path).unwrap_or_default()));
            }
            if ureq::get(format!("{}/api/info", self.base)).call().is_ok() {
                break;
            }
            assert!(Instant::now() < until, "서버가 뜨지 않았어요: {}", fs::read_to_string(&log_path).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(30));
        }
        self.restarts += 1;
        Ok(())
    }

    /// 시험이 같이 도는 동안 다른 연결의 출발 포트가 같은 번호를 잡을 수 있다 — 포트를 못 열면 잠깐 뒤 다시(처음이면 다른 포트로)
    fn spawn(&mut self, fixed_port: bool) {
        let mut last = String::new();
        for _ in 0..20 {
            match self.try_spawn() {
                Ok(()) => return,
                Err(e) => last = e,
            }
            if fixed_port {
                std::thread::sleep(Duration::from_millis(250));
            } else {
                self.port = free_port();
                self.base = format!("http://127.0.0.1:{}", self.port);
            }
        }
        panic!("{last}");
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// 새 기기 등록 코드 — 서버 PC(127.0.0.1)에서만 받을 수 있다
    fn code(&self) -> String {
        let r = ureq::post(format!("{}/api/pair-code", self.base)).send_empty().expect("pair-code");
        let v: Value = serde_json::from_str(&r.into_body().read_to_string().unwrap()).unwrap();
        v["code"].as_str().unwrap().to_string()
    }
}

impl Drop for Srv {
    fn drop(&mut self) {
        self.stop();
    }
}


// ---------- 가짜 이진 영역 ----------

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// `<id>.bin`(보통)·`<id>.trashed.bin`(휴지통에 있던 것으로 치는 이름) 만 아는 이진 영역 — 서버 판이 이긴다. `marks` 면 `base_mark` 로 표식만, 아니면 옛 동작(값 통째)
struct BlobArea {
    dir: PathBuf,
    marks: bool,
}

impl BlobArea {
    fn is_trashed(rel: &str) -> bool {
        rel.ends_with(".trashed.bin")
    }
}

impl Area for BlobArea {
    fn prefix(&self) -> &str {
        "blob/"
    }
    fn path_ok(&self, rel: &str) -> bool {
        rel.strip_suffix(".bin").is_some_and(|id| !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))
    }
    fn list(&self) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| self.path_ok(n)).collect();
        out.sort();
        out
    }
    fn canonical(&self, _rel: &str, v: &Value) -> Value {
        v.clone()
    }
    fn canonical_bytes(&self, _rel: &str, v: &Value) -> Vec<u8> {
        unhex(v["bin"].as_str().unwrap())
    }
    fn max_file(&self) -> usize {
        8 * 1024 * 1024
    }
    fn max_body(&self) -> u64 {
        20 * 1024 * 1024
    }
    fn decode(&self, _rel: &str, plain: &[u8]) -> Option<Value> {
        Some(json!({ "bin": hex(plain) }))
    }
    fn base_mark(&self, rel: &str, value: &Value) -> Value {
        // 손상돼 읽을 수 없는 값은 패닉하지 않고 그대로 둔다(`Area::base_mark` 의 약속)
        let Some(bin) = value.get("bin").and_then(Value::as_str).filter(|_| self.marks) else { return value.clone() };
        let mut m = base_mark_of(&unhex(bin));
        if Self::is_trashed(rel) {
            m["trash"] = json!(true);
        }
        m
    }
    fn trash(&self, base: &Value) -> bool {
        base.get("trash") == Some(&json!(true))
    }
    fn mass_group(&self, _rel: &str) -> &'static str {
        "사진"
    }
    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        // 표식을 쓰는 영역이면 합치기는 언제나 표식 꼴 기준을 받는다(엔진이 통째 값을 넘기면 시험이 실패한다)
        if self.marks {
            assert!(base.is_none_or(is_base_mark), "표식 영역의 합치기 기준이 통째 값이다: {base:?}");
        }
        let (lb, rb) = (self.canonical_bytes("", local), self.canonical_bytes("", remote));
        let is_base = |bytes: &[u8]| base.is_some_and(|b| if self.marks { base_mark_matches(b, bytes) } else { b == &json!({ "bin": hex(bytes) }) });
        if lb == rb || is_base(&lb) {
            return Merge { merged: Merged { value: remote.clone(), conflicts: vec![] }, prefer_local: false };
        }
        if is_base(&rb) {
            return Merge { merged: Merged { value: local.clone(), conflicts: vec![] }, prefer_local: true };
        }
        Merge { merged: Merged { value: remote.clone(), conflicts: vec!["(파일 전체)".into()] }, prefer_local: false }
    }
    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        match fs::read(self.dir.join(rel)) {
            Ok(raw) => Ok(self.decode(rel, &raw)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(Unreadable),
        }
    }
    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        if self.read(rel).unwrap_or(None).as_ref().map(mac_of).as_deref() != expect {
            return Ok(false);
        }
        fs::create_dir_all(&self.dir).unwrap();
        fs::write(self.dir.join(rel), self.canonical_bytes(rel, value)).unwrap();
        Ok(true)
    }
    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        match self.read(rel) {
            Ok(Some(c)) if mac_of(&c) == expect => {}
            _ => return Ok(false),
        }
        let to = self.dir.join(".trash").join(rel);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(self.dir.join(rel), to).unwrap();
        Ok(true)
    }
    fn conflict_copy(&self, _rel: &str, _loser: &Value, _device: &str, _stamp: &str) -> Option<(String, Value)> {
        None
    }
}

// ---------- 세계: 서버 하나, 기기 여럿 ----------

struct World {
    srv: Srv,
}

impl World {
    fn start() -> Option<World> {
        Some(World { srv: Srv::start()? })
    }
    fn dir(&self, dev: &str) -> PathBuf {
        self.srv.root.path().join(dev).join("blob")
    }
    fn state_json(&self, dev: &str) -> PathBuf {
        self.srv.root.path().join(dev).join("state/state.json")
    }
    fn env(&self, dev: &str) -> Env {
        Env::new(self.srv.root.path().join(dev).join("unused-todo"), self.srv.root.path().join(dev).join("state"))
    }
    fn spec(&self, dev: &str, marks: bool) -> Spec {
        Spec::new(vec![Box::new(BlobArea { dir: self.dir(dev), marks })], CHECK_TEXT).unwrap()
    }
    fn connect(&self, dev: &str, marks: bool) {
        connect_with(&self.env(dev), &self.spec(dev, marks), &self.srv.base, &self.srv.code(), PW, dev).unwrap();
    }
    fn try_sync(&self, dev: &str, marks: bool) -> Result<Report, SyncError> {
        sync_once_with(&self.env(dev), &self.spec(dev, marks))
    }
    fn sync(&self, dev: &str, marks: bool) -> Report {
        self.try_sync(dev, marks).unwrap_or_else(|e| panic!("{dev}: {:?} {}", e.kind, e.msg))
    }
    fn put(&self, dev: &str, name: &str, bytes: &[u8]) {
        fs::create_dir_all(self.dir(dev)).unwrap();
        fs::write(self.dir(dev).join(name), bytes).unwrap();
    }
    fn get(&self, dev: &str, name: &str) -> Vec<u8> {
        fs::read(self.dir(dev).join(name)).unwrap()
    }
    fn state_size(&self, dev: &str) -> u64 {
        fs::metadata(self.state_json(dev)).unwrap().len()
    }
    fn state(&self, dev: &str) -> Value {
        serde_json::from_slice(&fs::read(self.state_json(dev)).unwrap()).unwrap()
    }
}

/// 지어낸 바이트(xorshift) — 압축·반복으로 줄지 않는 `len` 바이트
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed * 2 + 1; // 시드마다 다른 바이트(0 이 되지 않게)
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

const MIB: usize = 1024 * 1024;

#[test]
fn a_one_mib_binary_leaves_only_a_mark_in_state_json() {
    let Some(w) = World::start() else { return };
    w.connect("x", true);
    w.connect("c", false);
    let photo = noise(1, MIB);
    w.put("x", "p1.bin", &photo);
    w.sync("x", true);
    w.sync("c", false);
    assert_eq!(w.get("c", "p1.bin"), photo);
    let (marked, full) = (w.state_size("x"), w.state_size("c"));
    eprintln!("state.json 크기 — 표식 영역 {marked} 바이트 · 통째 영역(옛 동작) {full} 바이트 · 파일 {MIB} 바이트");
    assert!(full > 2 * MIB as u64, "비교용 옛 동작은 값 통째(16진이라 2배 넘게)여야 시험이 뜻이 있다: {full}");
    assert!(marked < 1024, "표식만 남아야 한다: {marked}");
    let base = &w.state("x")["files"]["blob/p1.bin"]["base"];
    assert!(is_base_mark(base) && base.get("bin").is_none(), "{base}");
    assert!(base_mark_matches(base, &photo));
    // 파일이 늘어도 값에 비례하지 않는다 — 1 MiB 짜리 둘을 더 얹어도 표식 몫(수백 바이트)만 는다
    w.put("x", "p2.bin", &noise(2, MIB));
    w.put("x", "p3.bin", &noise(3, MIB));
    w.sync("x", true);
    let more = w.state_size("x");
    eprintln!("1 MiB 셋 — 표식 영역 {more} 바이트");
    assert!(more - marked < 1024, "{marked} → {more}");
    // 같은 상태로 한 번 더 맞춰도 그대로(표식 거듭 적용이 같다)
    let r = w.sync("x", true);
    assert_eq!((r.pushed, r.pulled, r.merged), (0, 0, 0), "{r:?}");
    assert_eq!(w.state_size("x"), more);
}

#[test]
fn one_side_changed_both_changed_and_deleted_are_judged_by_the_mark() {
    let Some(w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d, true);
    }
    w.put("x", "p1.bin", &noise(10, 4096));
    w.put("x", "p2.bin", &noise(11, 4096));
    w.sync("x", true);
    w.sync("y", true);
    // 한쪽만 바뀜 — x 가 고치면 y 가 받고, y 가 고치면 x 가 받는다(양쪽 모두 표식 기준)
    w.put("x", "p1.bin", &noise(12, 4096));
    w.sync("x", true);
    assert_eq!(w.sync("y", true).pulled, 1);
    assert_eq!(w.get("y", "p1.bin"), noise(12, 4096));
    w.put("y", "p1.bin", &noise(13, 5000));
    assert_eq!(w.sync("y", true).pushed, 1);
    assert_eq!(w.sync("x", true).pulled, 1);
    assert_eq!(w.get("x", "p1.bin"), noise(13, 5000));
    // 양쪽 바뀜(충돌) — 서버(먼저 올린 x) 판이 이기고 y 의 판은 conflicts/ 로, 표식 기준으로 '둘 다 기준과 다르다' 를 알아본다
    w.put("x", "p1.bin", &noise(20, 4096));
    w.put("y", "p1.bin", &noise(21, 4096));
    w.sync("x", true);
    let r = w.sync("y", true);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!((r.conflicts[0].path.as_str(), r.conflicts[0].copy.starts_with("conflicts/")), ("blob/p1.bin", true));
    assert_eq!(w.get("y", "p1.bin"), noise(20, 4096));
    w.sync("x", true);
    assert_eq!(w.get("x", "p1.bin"), noise(20, 4096));
    // 삭제 — x 가 지우면 y 는 .trash 로, 표식 기준으로 '고치지 않았다' 가 맞게 판정된다
    fs::remove_file(w.dir("x").join("p2.bin")).unwrap();
    let r = w.sync("x", true);
    assert_eq!(r.deleted_remote, 1, "{r:?}");
    assert_eq!(w.sync("y", true).deleted_local, 1);
    assert_eq!(fs::read(w.dir("y").join(".trash/p2.bin")).unwrap(), noise(11, 4096));
    // 지운 사이 다른 기기가 고쳤다 — 고친 쪽이 되살아난다
    w.put("y", "p3.bin", &noise(30, 2048));
    w.sync("y", true);
    w.sync("x", true);
    w.put("x", "p3.bin", &noise(31, 2048));
    w.sync("x", true);
    fs::remove_file(w.dir("y").join("p3.bin")).unwrap();
    w.sync("y", true);
    assert_eq!(w.get("y", "p3.bin"), noise(31, 2048), "고친 쪽이 이긴다");
    // 고치고 지운 것이 아닌 '기준 그대로 지움' 이 서버에도 반영된다
    assert!(w.state("y")["files"]["blob/p3.bin"]["base"].get("$mark").is_some());
}

#[test]
fn the_trash_judgement_reads_the_mark_so_mass_delete_does_not_count_trash() {
    let Some(w) = World::start() else { return };
    w.connect("x", true);
    for i in 0..4 {
        w.put("x", &format!("t{i}.trashed.bin"), &noise(40 + i, 1024));
    }
    w.sync("x", true);
    assert_eq!(w.state("x")["files"]["blob/t0.trashed.bin"]["base"]["trash"], json!(true));
    // 휴지통에 있던 것 넷을 모두 비워도 '한꺼번에 사라짐' 으로 멈추지 않는다
    for i in 0..4 {
        fs::remove_file(w.dir("x").join(format!("t{i}.trashed.bin"))).unwrap();
    }
    let r = w.sync("x", true);
    assert_eq!(r.deleted_remote, 4, "{r:?}");
    // 보통 파일 넷이 한꺼번에 사라지면 멈춘다
    for i in 0..4 {
        w.put("x", &format!("n{i}.bin"), &noise(50 + i, 1024));
    }
    w.sync("x", true);
    for i in 0..4 {
        fs::remove_file(w.dir("x").join(format!("n{i}.bin"))).unwrap();
    }
    assert_eq!(w.try_sync("x", true).unwrap_err().kind, ErrKind::MassDelete);
}

#[test]
fn an_old_state_json_with_whole_bases_is_read_and_shrinks_on_the_next_run() {
    let Some(w) = World::start() else { return };
    w.connect("o", false);
    w.connect("x", true);
    w.put("o", "p1.bin", &noise(60, MIB));
    w.put("o", "q.trashed.bin", &noise(61, 2048));
    w.sync("o", false);
    let old = w.state("o");
    assert!(old["files"]["blob/p1.bin"]["base"]["bin"].is_string(), "옛 꼴: 값이 통째로 든 state.json");
    let old_size = w.state_size("o");
    assert!(old_size > 2 * MIB as u64);
    // 같은 state.json 을 표식 영역이 읽는다 — 읽히고, 다음 맞춤에서 표식으로 바뀐다(자료는 그대로)
    let r = w.sync("o", true);
    assert_eq!((r.pushed, r.pulled, r.merged, r.deleted_remote), (0, 0, 0, 0), "{r:?}");
    let new = w.state("o");
    assert!(is_base_mark(&new["files"]["blob/p1.bin"]["base"]), "{}", new["files"]["blob/p1.bin"]["base"]);
    assert_eq!(new["files"]["blob/q.trashed.bin"]["base"]["trash"], json!(true), "옛 통째 값에서도 휴지통 표식이 나온다");
    assert_eq!(new["files"]["blob/p1.bin"]["hmac"], old["files"]["blob/p1.bin"]["hmac"]);
    assert_eq!(new["cursor"], old["cursor"]);
    let size = w.state_size("o");
    eprintln!("옛 꼴 state.json {old_size} 바이트 → 표식 영역이 한 번 맞춘 뒤 {size} 바이트");
    assert!(size < 2048, "{size}");
    // 줄어든 기준으로도 합치기가 맞다 — x 가 먼저 고치고 o 도 고쳤으면 충돌, o 만 고쳤으면 올림
    w.sync("x", true);
    assert_eq!(w.get("x", "p1.bin"), noise(60, MIB));
    w.put("x", "p1.bin", &noise(62, 3000));
    w.put("o", "p1.bin", &noise(63, 3000));
    w.sync("x", true);
    let r = w.sync("o", true);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(w.get("o", "p1.bin"), noise(62, 3000));
    w.put("o", "q.trashed.bin", &noise(64, 100));
    assert_eq!(w.sync("o", true).pushed, 1);
}

/// 표식 판정이 결과를 바꾸는 유일한 길 — 다른 기기가 A→B→A 로 되돌린 사이 이쪽이 C 로 고쳤다. 서버 판은 바뀌었지만(409) 내용이 기준(A)과 같으므로
/// 표식이 같은 내용을 알아봐야 충돌 없이 이쪽(C)이 이긴다. 판정이 깨지면(표식을 못 알아보면) 충돌 사본이 생긴다
#[test]
fn a_remote_that_went_a_b_a_is_recognised_as_the_base_by_its_mark() {
    let Some(w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d, true);
    }
    let (a, b, c) = (noise(70, 3000), noise(71, 3000), noise(72, 3000));
    w.put("x", "p.bin", &a);
    w.sync("x", true);
    w.sync("y", true);
    w.put("y", "p.bin", &b);
    w.sync("y", true);
    w.put("y", "p.bin", &a);
    w.sync("y", true);
    w.put("x", "p.bin", &c);
    let r = w.sync("x", true);
    assert_eq!((r.merged, r.conflicts.len(), r.pushed), (1, 0, 1), "{r:?}");
    assert_eq!(w.get("x", "p.bin"), c);
    w.sync("y", true);
    assert_eq!(w.get("y", "p.bin"), c, "이쪽(C)이 서버에도 올라 다른 기기가 받는다");
}

/// 상태 파일의 기준이 값도 표식도 아닌 꼴(손상)이어도 맞출 때마다 패닉하지 않는다 — 그 기록은 건드리지 않고 나머지는 그대로 맞춘다
#[test]
fn a_broken_base_in_state_json_does_not_panic_the_engine() {
    let Some(w) = World::start() else { return };
    w.connect("x", true);
    w.put("x", "p.bin", &noise(80, 100));
    w.put("x", "q.bin", &noise(81, 100));
    w.sync("x", true);
    let mut st = w.state("x");
    st["files"]["blob/p.bin"]["base"] = json!({});
    fs::write(w.state_json("x"), serde_json::to_vec(&st).unwrap()).unwrap();
    w.put("x", "q.bin", &noise(82, 100));
    assert_eq!(w.sync("x", true).pushed, 1, "고친 q 만 올라간다");
    assert_eq!(w.sync("x", true).pushed, 0);
    assert_eq!(w.state("x")["files"]["blob/p.bin"]["base"], json!({}), "읽을 수 없는 기록은 건드리지 않는다");
    assert!(is_base_mark(&w.state("x")["files"]["blob/q.bin"]["base"]));
}

#[test]
fn helpers_mark_the_bytes_and_are_stable() {
    let m = base_mark_of(b"abc");
    assert_eq!(m, json!({"$mark": {"sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", "size": 3}}));
    assert!(is_base_mark(&m) && base_mark_matches(&m, b"abc") && !base_mark_matches(&m, b"abd"));
    let with_extra = json!({"$mark": m["$mark"], "trash": true});
    assert!(is_base_mark(&with_extra) && base_mark_matches(&with_extra, b"abc"));
    for not in [json!({}), json!({"bin": "00"}), json!({"$mark": 1}), json!({"$mark": {"sha256": "x"}}), json!(null)] {
        assert!(!is_base_mark(&not) && !base_mark_matches(&not, b"abc"), "{not}");
    }
}
