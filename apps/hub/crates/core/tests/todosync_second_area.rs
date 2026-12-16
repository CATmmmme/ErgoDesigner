//! 둘째 영역 시험(R0726 4a) — 허브 할 일과 **모양이 다른** 가짜 영역(`InboxLike` = 폰앱.md §4 `InboxArea` 꼴: `<카드>/card.json`·`reply.json` + 사진 `p1.jpg`(바이트 그대로),
//! 합치지 않고 서버 판이 이김, 원격에서 지운 카드는 `.trash/` 로, 받는 본문 상한 20 MB)가 허브 할 일 영역과 **같은 엔진·같은 서버·같은 커서**로 돌고 서로의 파일을 건드리지 않는 것을 본다.
//! 서버 찾기·띄우기는 `todosync_e2e.rs` 와 같다(못 찾으면 실패, 건너뛰려면 `TODOSYNC_E2E=skip`). 값은 지어낸 것이고 폴더는 임시 폴더다(127.0.0.1 만).

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use drawbom_core::todosync::crypto::CHECK_TEXT;
use drawbom_core::todosync::layout::HubTodoArea;
use drawbom_core::todosync::merge::Merged;
use drawbom_core::todosync::{connect_with, sync_once_with, Area, Env, Merge, Report, Spec, SyncError, Unreadable};
use serde_json::{json, Value};

mod todosync_common;
use todosync_common::server_bin;

const PW: &str = "시험용 볼트 암호 둘째 영역 1234";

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


// ---------- 가짜 영역: 폰앱.md §4 의 InboxArea 꼴 ----------

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// `<카드>/card.json`·`reply.json`·`p1.jpg` 만 아는 영역. 사진은 `{"bin": "<16진>"}` 로 엔진을 지나고 디스크·서버에는 원래 바이트로 간다
struct InboxLike {
    dir: PathBuf,
    prefix: String,
}

impl InboxLike {
    fn new(dir: PathBuf) -> InboxLike {
        InboxLike { dir, prefix: "inbox/".into() }
    }
}

fn is_bin(rel: &str) -> bool {
    rel.ends_with(".jpg")
}

impl Area for InboxLike {
    fn prefix(&self) -> &str {
        &self.prefix
    }
    fn path_ok(&self, rel: &str) -> bool {
        let Some((id, file)) = rel.split_once('/') else { return false };
        !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && ["card.json", "reply.json", "p1.jpg"].contains(&file)
    }
    fn list(&self) -> Vec<String> {
        let mut out = vec![];
        for d in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            for f in fs::read_dir(d.path()).into_iter().flatten().flatten() {
                let rel = format!("{}/{}", d.file_name().to_string_lossy(), f.file_name().to_string_lossy());
                if self.path_ok(&rel) {
                    out.push(rel);
                }
            }
        }
        out.sort();
        out
    }
    fn canonical(&self, _rel: &str, v: &Value) -> Value {
        v.clone()
    }
    fn canonical_bytes(&self, rel: &str, v: &Value) -> Vec<u8> {
        if is_bin(rel) {
            unhex(v["bin"].as_str().unwrap())
        } else {
            serde_json::to_vec_pretty(v).unwrap()
        }
    }
    fn max_file(&self) -> usize {
        8 * 1024 * 1024
    }
    fn max_body(&self) -> u64 {
        20 * 1024 * 1024
    }
    fn decode(&self, rel: &str, plain: &[u8]) -> Option<Value> {
        if is_bin(rel) {
            Some(json!({ "bin": hex(plain) }))
        } else {
            serde_json::from_slice(plain).ok().filter(Value::is_object)
        }
    }
    fn trash(&self, _base: &Value) -> bool {
        false
    }
    fn mass_group(&self, _rel: &str) -> &'static str {
        "카드"
    }
    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        // 합치지 않는다 — 한쪽만 바뀌었으면 그쪽, 양쪽이 바뀌었으면 서버 판이 이기고 내 판은 conflicts/ 로 간다
        if Some(local) == base || local == remote {
            return Merge { merged: Merged { value: remote.clone(), conflicts: vec![] }, prefer_local: false };
        }
        if Some(remote) == base {
            return Merge { merged: Merged { value: local.clone(), conflicts: vec![] }, prefer_local: true };
        }
        Merge { merged: Merged { value: remote.clone(), conflicts: vec!["(파일 전체)".into()] }, prefer_local: false }
    }
    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        match fs::read(self.dir.join(rel)) {
            Ok(raw) => self.decode(rel, &raw).map(Some).ok_or(Unreadable),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(Unreadable),
        }
    }
    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let cur = self.read(rel).unwrap_or(None);
        if cur.as_ref().map(mac_of).as_deref() != expect {
            return Ok(false);
        }
        let p = self.dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, self.canonical_bytes(rel, value)).unwrap();
        Ok(true)
    }
    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        match self.read(rel) {
            Ok(Some(c)) if mac_of(&c) == expect => {}
            _ => return Ok(false),
        }
        // 지우지 않고 .trash 로 옮긴다
        let to = self.dir.join(".trash").join(rel);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(self.dir.join(rel), to).unwrap();
        Ok(true)
    }
    fn conflict_copy(&self, _rel: &str, _loser: &Value, _device: &str, _stamp: &str) -> Option<(String, Value)> {
        None
    }
}

// ---------- 세계: 서버 하나, 기기 둘 ----------

struct World {
    srv: Srv,
}

impl World {
    fn start() -> Option<World> {
        Some(World { srv: Srv::start()? })
    }
    fn base(&self, dev: &str) -> PathBuf {
        self.srv.root.path().join(dev)
    }
    fn hub(&self, dev: &str) -> PathBuf {
        self.base(dev).join("hub")
    }
    fn inbox(&self, dev: &str) -> PathBuf {
        self.base(dev).join("inbox")
    }
    fn env(&self, dev: &str) -> Env {
        Env::new(self.hub(dev), self.base(dev).join("state"))
    }
    fn spec(&self, dev: &str) -> Spec {
        let areas: Vec<Box<dyn Area>> = vec![Box::new(HubTodoArea::with_prefix(self.hub(dev), "hub/")), Box::new(InboxLike::new(self.inbox(dev)))];
        Spec::new(areas, CHECK_TEXT).unwrap()
    }
    fn connect(&self, dev: &str) {
        connect_with(&self.env(dev), &self.spec(dev), &self.srv.base, &self.srv.code(), PW, dev).unwrap();
    }
    fn sync(&self, dev: &str) -> Report {
        sync_once_with(&self.env(dev), &self.spec(dev)).unwrap_or_else(|e| panic!("{dev}: {:?} {}", e.kind, e.msg))
    }
    fn put(&self, root: PathBuf, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// 사진처럼 UTF-8 이 아닌 바이트 — JSON 이 아닌 파일이 같은 엔진으로 가고 같은 바이트로 온다
const PHOTO: [u8; 12] = [0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x80];

fn card(text: &str) -> Vec<u8> {
    serde_json::to_vec_pretty(&json!({"v": 1, "id": "20261208-101500-ab12", "kind": "memo", "text": text})).unwrap()
}

#[test]
fn two_different_areas_share_one_engine_and_never_touch_each_others_files() {
    let Some(w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d);
    }
    let (c1, hubtask) = ("20261208-101500-ab12", json!({"id": "t1", "title": "할 일", "updated": "2026-12-08T10:00:00"}));
    w.put(w.inbox("x"), &format!("{c1}/card.json"), &card("폰에서"));
    w.put(w.inbox("x"), &format!("{c1}/p1.jpg"), &PHOTO);
    w.put(w.hub("x"), "tasks/t1.json", serde_json::to_string_pretty(&hubtask).unwrap().as_bytes());
    // 서로의 흰 목록 밖 — 상대 영역 모양의 파일을 이쪽 폴더에 둔다(올라가지 않아야 한다)
    w.put(w.inbox("x"), "tasks/t9.json", b"{}");
    w.put(w.hub("x"), &format!("{c1}/card.json"), b"{}");
    w.put(w.inbox("x"), &format!("{c1}/extra.txt"), b"x");
    let r = w.sync("x");
    assert_eq!(r.pushed, 3, "카드·사진·할 일만: {r:?}");
    w.sync("y");
    // y: 영역마다 자기 폴더에만, 사진은 같은 바이트
    assert_eq!(fs::read(w.inbox("y").join(format!("{c1}/p1.jpg"))).unwrap(), PHOTO);
    assert_eq!(fs::read(w.inbox("y").join(format!("{c1}/card.json"))).unwrap(), card("폰에서"));
    assert!(w.hub("y").join("tasks/t1.json").is_file());
    assert_eq!(names(&w.inbox("y")), [c1], "허브 파일이 받은함 폴더에 쓰이지 않았다");
    assert_eq!(names(&w.hub("y")).iter().filter(|n| !n.starts_with('.')).collect::<Vec<_>>(), ["tasks"], "받은함 파일이 허브 폴더에 쓰이지 않았다");
    assert_eq!(names(&w.inbox("y").join(c1)), ["card.json", "p1.jpg"]);
    // x 가 사진을 지우면 y 에서는 .trash 로 간다 — 허브 파일은 그대로
    fs::remove_file(w.inbox("x").join(format!("{c1}/p1.jpg"))).unwrap();
    w.sync("x");
    w.sync("y");
    assert!(!w.inbox("y").join(format!("{c1}/p1.jpg")).exists());
    assert_eq!(fs::read(w.inbox("y").join(format!(".trash/{c1}/p1.jpg"))).unwrap(), PHOTO, "지운 파일은 .trash 에 같은 바이트로");
    assert!(w.hub("y").join("tasks/t1.json").is_file() && w.inbox("y").join(format!("{c1}/card.json")).is_file());
}

#[test]
fn the_other_areas_merge_rule_is_used_per_area() {
    let Some(w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d);
    }
    let c1 = "20261208-101500-ab12";
    let task = |t: &str, u: &str| serde_json::to_vec_pretty(&json!({"id": "t1", "title": t, "updated": u})).unwrap();
    w.put(w.inbox("x"), &format!("{c1}/card.json"), &card("처음"));
    w.put(w.hub("x"), "tasks/t1.json", &task("처음", "2026-12-08T10:00:00"));
    w.sync("x");
    w.sync("y");
    // 두 기기가 같은 파일을 서로 모르고 고친다 — 허브는 키 합치기, 받은함은 서버 판이 이기고 진 쪽은 conflicts/ 로
    w.put(w.inbox("x"), &format!("{c1}/card.json"), &card("x 판"));
    w.put(w.inbox("y"), &format!("{c1}/card.json"), &card("y 판"));
    w.put(w.hub("x"), "tasks/t1.json", &task("처음", "2026-12-08T11:00:00"));
    w.put(w.hub("y"), "tasks/t1.json", &task("y 제목", "2026-12-08T10:30:00"));
    w.sync("x");
    let r = w.sync("y");
    w.sync("x");
    assert_eq!(fs::read(w.inbox("y").join(format!("{c1}/card.json"))).unwrap(), card("x 판"), "받은함은 서버 판");
    assert_eq!(fs::read(w.inbox("x").join(format!("{c1}/card.json"))).unwrap(), card("x 판"));
    assert!(r.conflicts.iter().any(|c| c.path == format!("inbox/{c1}/card.json") && c.copy.starts_with("conflicts/")), "진 쪽은 conflicts/ 로: {r:?}");
    let hub_x: Value = serde_json::from_slice(&fs::read(w.hub("x").join("tasks/t1.json")).unwrap()).unwrap();
    let hub_y: Value = serde_json::from_slice(&fs::read(w.hub("y").join("tasks/t1.json")).unwrap()).unwrap();
    assert_eq!(hub_x, hub_y, "허브 영역은 자기 규칙으로 수렴");
    assert_eq!(hub_x["title"], "y 제목", "한쪽만 바꾼 키는 합쳐진다");
}

#[test]
fn spec_takes_the_largest_body_limit_of_the_enabled_areas() {
    let d = tempfile::tempdir().unwrap();
    let hub: Vec<Box<dyn Area>> = vec![Box::new(HubTodoArea::new(d.path().to_path_buf()))];
    assert_eq!(Spec::new(hub, CHECK_TEXT).unwrap().max_body(), 8 * 1024 * 1024, "허브 할 일만이면 지금 값 그대로");
    let both: Vec<Box<dyn Area>> = vec![Box::new(HubTodoArea::with_prefix(d.path().to_path_buf(), "hub/")), Box::new(InboxLike::new(d.path().to_path_buf()))];
    assert_eq!(Spec::new(both, CHECK_TEXT).unwrap().max_body(), 20 * 1024 * 1024);
}
