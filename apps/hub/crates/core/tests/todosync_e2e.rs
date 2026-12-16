//! 할 일 동기화 종단 시험 — **진짜 동기화 서버 실행 파일**(`ergo-note-server`, 같은 저장소 apps/note 의 `server/`)을 임시 폴더·빈 포트로 띄우고
//! 기기 폴더 둘 이상(자료 폴더 + 상태 폴더)이 이 PC 안에서 서로 맞추는 것을 본다. 서버 코드는 한 줄도 바꾸지 않았다.
//!
//! 서버 실행 파일 찾기: 환경변수 `ERGO_NOTE_SERVER_BIN` → `<이 저장소>/apps/note/server/target/release/ergo-note-server`(`todosync_common`).
//! **못 찾으면 시험이 실패한다**(조용히 통과하면 종단 시험이 돌지 않은 채 초록불이 된다). 서버 없는 PC 에서 일부러 건너뛰려면 `TODOSYNC_E2E=skip`. 만드는 법:
//!   cd apps/note/server && cargo build --release --locked
//! 쓰는 서버가 무엇인지는 시험마다 `--version` 과 경로를 찍는다(`-- --nocapture`).
//! 값은 모두 지어낸 것이고 폴더는 임시 폴더다. 운영 서버·운영 자료 폴더·tailnet 은 건드리지 않는다(127.0.0.1 만).

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use drawbom_core::todosync::crypto::{content_mac, encrypt_file, encrypt_meta, path_id, random_bytes};
use drawbom_core::todosync::http::Api;
use drawbom_core::todosync::{confirm_deletes, connect, disconnect, status, sync_once, Env, ErrKind, Report};
use drawbom_core::tools::todo::rng::Sys;
use drawbom_core::tools::todo::store::Store;
use drawbom_core::tools::todo::task::NewOpts;
use serde_json::{json, Value};

mod todosync_common;
use todosync_common::{server_bin, Deny};

const PW: &str = "시험용 볼트 암호 가나다 1234";

fn dt(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
}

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

    fn restart(&mut self) {
        self.stop();
        self.spawn(true);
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

/// 기기 하나 = 자료 폴더 + 상태 폴더
struct Dev {
    name: String,
    env: Env,
    store: Store,
}

impl Dev {
    fn new(srv: &Srv, name: &str) -> Dev {
        let data = srv.root.path().join(name).join("data");
        fs::create_dir_all(&data).unwrap();
        Dev { name: name.to_string(), env: Env::new(&data, srv.root.path().join(name).join("state")), store: Store::new(&data) }
    }

    fn connect(&self, srv: &Srv, pw: &str) -> Result<(), drawbom_core::todosync::SyncError> {
        connect(&self.env, &srv.base, &srv.code(), pw, &self.name)
    }

    fn sync(&self) -> Report {
        sync_once(&self.env).unwrap_or_else(|e| panic!("{} 동기화 실패: {e}", self.name))
    }

    fn new_task(&self, title: &str, now: &str) -> String {
        let mut t = self.store.new_task(title, dt(now), &NewOpts::default(), &mut Sys::new());
        self.store.save_task(&mut t, dt(now)).unwrap();
        t["id"].as_str().unwrap().to_string()
    }

    fn edit(&self, id: &str, now: &str, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
        let mut t = self.store.load_task(id).unwrap_or_else(|| panic!("{}: 할 일 {id} 없음", self.name));
        f(&mut t);
        self.store.save_task(&mut t, dt(now)).unwrap();
    }

    fn title(&self, id: &str) -> String {
        self.store.load_task(id).map(|t| t["title"].as_str().unwrap().to_string()).unwrap_or_default()
    }

    fn raw(&self, rel: &str) -> Option<Value> {
        serde_json::from_slice(&fs::read(self.env.data_dir.join(rel)).ok()?).ok()
    }

    fn put_raw(&self, rel: &str, v: &Value) {
        let p = self.env.data_dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    fn titles(&self) -> Vec<String> {
        let mut v: Vec<String> = self.store.load_tasks(None).0.iter().map(|t| t["title"].as_str().unwrap().to_string()).collect();
        v.sort();
        v
    }
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// 서버 자료 폴더 전체(블롭·상태·기기표·볼트 머리)에 평문이 없다
fn assert_no_plaintext(srv: &Srv, needles: &[&str]) {
    let mut files = vec![];
    all_files(&srv.data(), &mut files);
    assert!(files.len() >= 4, "서버 자료가 있어야 검사가 뜻이 있다: {files:?}");
    let blobs = files.iter().filter(|p| p.extension().is_some_and(|e| e == "bin")).count();
    assert!(blobs >= 1, "암호문 블롭이 있어야 한다");
    for f in &files {
        // 서버가 도는 동안 쥔 잠금 파일은 윈도에서 읽을 수 없다(os error 33) — 늘 빈 파일이라 크기로 본다
        if f.file_name().is_some_and(|n| n == "server.lock") {
            assert_eq!(fs::metadata(f).unwrap().len(), 0, "잠금 파일은 비어 있어야 한다");
            continue;
        }
        let b = fs::read(f).unwrap();
        for n in needles {
            assert!(!contains(&b, n.as_bytes()), "서버 파일 {} 에 평문 {n:?} 이 있다", f.display());
        }
    }
}

// ---------- 시험 ----------

#[test]
fn lifecycle_create_edit_delete_purge_between_two_devices() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();

    let id = a.new_task("가나다 비밀제목 SECRETTITLE", "2026-11-24T10:00:00");
    let r = a.sync();
    assert_eq!((r.pushed, r.pulled), (1, 0), "{r:?}");
    let r = b.sync();
    assert_eq!((r.pulled, r.pushed), (1, 0), "{r:?}");
    assert_eq!(b.title(&id), "가나다 비밀제목 SECRETTITLE");
    assert!(!a.sync().changed() && !b.sync().changed(), "맞춘 뒤 다시 돌리면 아무것도 안 바뀐다");

    // 만들기 → 수정(다른 PC 에서)
    b.edit(&id, "2026-11-24T10:05:00", |t| {
        t.insert("title".into(), "고친제목 SECRETTITLE2".into());
    });
    assert_eq!(b.sync().pushed, 1);
    assert_eq!(a.sync().pulled, 1);
    assert_eq!(a.title(&id), "고친제목 SECRETTITLE2");

    // 소프트 삭제(휴지통)는 내용 변경으로 전해진다
    a.edit(&id, "2026-11-24T10:10:00", |t| {
        t.insert("deleted".into(), true.into());
    });
    a.sync();
    b.sync();
    assert_eq!(b.raw(&format!("tasks/{id}.json")).unwrap()["deleted"], true);

    // 영구 삭제(파일 삭제)는 묘비로 전해져 다른 PC 의 파일도 지워진다
    fs::remove_file(a.env.data_dir.join(format!("tasks/{id}.json"))).unwrap();
    assert_eq!(a.sync().deleted_remote, 1);
    let r = b.sync();
    assert_eq!(r.deleted_local, 1, "{r:?}");
    assert!(!b.env.data_dir.join(format!("tasks/{id}.json")).exists());
    assert!(!a.sync().changed() && !b.sync().changed());

    assert_no_plaintext(&srv, &["SECRETTITLE", "가나다", "고친제목", "tasks/", "board.json", PW]);
}

#[test]
fn concurrent_edits_merge_and_same_field_conflict_keeps_both_versions() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let id = a.new_task("원래 제목", "2026-11-24T10:00:00");
    a.sync();
    b.sync();

    // ① 서로 다른 키를 고친다 — 충돌 없이 둘 다 산다
    a.edit(&id, "2026-11-24T10:01:00", |t| {
        t.insert("title".into(), "A 가 고친 제목".into());
    });
    b.edit(&id, "2026-11-24T10:02:00", |t| {
        t.insert("memo".into(), "B 가 쓴 메모".into());
    });
    a.sync();
    let r = b.sync();
    assert_eq!((r.merged, r.conflicts.len()), (1, 0), "{r:?}");
    a.sync();
    for d in [&a, &b] {
        let t = d.store.load_task(&id).unwrap();
        assert_eq!((t["title"].as_str(), t["memo"].as_str()), (Some("A 가 고친 제목"), Some("B 가 쓴 메모")), "{}", d.name);
    }

    // ② 같은 키(제목)를 다르게 고친다 — 나중에 고친 B 의 값이 서고, A 의 판은 충돌 사본(새 할 일)으로 남는다
    a.edit(&id, "2026-11-24T10:10:00", |t| {
        t.insert("title".into(), "A 의 제목 SECRETA".into());
    });
    b.edit(&id, "2026-11-24T10:20:00", |t| {
        t.insert("title".into(), "B 의 제목 SECRETB".into());
    });
    a.sync();
    let r = b.sync();
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert!(r.conflicts[0].copy.starts_with("tasks/") && r.conflicts[0].keys == ["title"], "{r:?}");
    a.sync();
    for d in [&a, &b] {
        assert_eq!(d.title(&id), "B 의 제목 SECRETB", "{}", d.name);
        let titles = d.titles();
        assert_eq!(titles.len(), 2, "{}: {titles:?}", d.name);
        assert!(titles.iter().any(|t| t.starts_with("A 의 제목 SECRETA (충돌 pc-b ")), "{}: {titles:?}", d.name);
    }
    assert!(!a.sync().changed() && !b.sync().changed(), "한 번 풀린 충돌이 계속 사본을 만들지 않는다");
    assert_no_plaintext(&srv, &["SECRETA", "SECRETB", "메모", "충돌"]);
}

/// 앱 사이 링크 붙임(`links`, R0726 연동 2단계): 두 기기가 같은 할 일에 따로 붙이면 충돌 사본 없이 둘 다 남고, 한쪽이 뗀 줄은 양쪽에서 떨어진다. 서버에는 평문이 없다
#[test]
fn links_added_on_two_devices_both_survive_without_a_conflict_copy() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let ln = |i: &str, t: &str| json!({"id": i, "uri": format!("ergo://note/{i}.md"), "title": t, "added": "2026-12-05T09:00:00"});
    let id = a.new_task("붙임 시험", "2026-12-05T10:00:00");
    a.edit(&id, "2026-12-05T10:00:30", |t| {
        t.insert("links".into(), json!([ln("lbase0001", "처음 붙임"), ln("lgone0001", "뗄 줄")]));
    });
    a.sync();
    b.sync();
    // 둘이 따로: A 는 새 줄을 붙이고, B 는 다른 새 줄을 붙이면서 뗄 줄을 뗀다
    a.edit(&id, "2026-12-05T10:05:00", |t| t["links"].as_array_mut().unwrap().push(ln("lfromA001", "SECRETLINKA")));
    b.edit(&id, "2026-12-05T10:06:00", |t| {
        let l = t["links"].as_array_mut().unwrap();
        l.retain(|x| x["id"] != "lgone0001");
        l.push(ln("lfromB001", "SECRETLINKB"));
    });
    a.sync();
    let r = b.sync();
    assert_eq!(r.conflicts.len(), 0, "{r:?}");
    a.sync();
    for d in [&a, &b] {
        let ids: Vec<String> = d.store.load_task(&id).unwrap()["links"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(ids.len(), 3, "{}: {ids:?}", d.name);
        for want in ["lbase0001", "lfromA001", "lfromB001"] {
            assert!(ids.iter().any(|i| i == want), "{}: {want} 없음 {ids:?}", d.name);
        }
        assert_eq!(d.titles().len(), 1, "{}: 충돌 사본이 생기면 안 된다", d.name);
    }
    assert!(!a.sync().changed() && !b.sync().changed());
    assert_no_plaintext(&srv, &["SECRETLINKA", "SECRETLINKB", "ergo://note"]);
}

#[test]
fn edit_beats_purge_and_soft_delete_never_comes_back_to_life() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let (x, y) = (a.new_task("지워질 뻔한 것", "2026-11-24T10:00:00"), a.new_task("휴지통에 갈 것", "2026-11-24T10:00:01"));
    a.sync();
    b.sync();

    // 한쪽은 파일을 지우고(영구 삭제) 다른 쪽은 고쳤다 — 고친 쪽이 산다
    fs::remove_file(a.env.data_dir.join(format!("tasks/{x}.json"))).unwrap();
    b.edit(&x, "2026-11-24T10:30:00", |t| {
        t.insert("title".into(), "B 가 고쳐서 산 것".into());
    });
    assert_eq!(a.sync().deleted_remote, 1);
    assert_eq!(b.sync().pushed, 1, "묘비 위에 올리면 되살리기로 받는다");
    assert_eq!(a.sync().pulled, 1);
    assert_eq!(a.title(&x), "B 가 고쳐서 산 것");

    // 한쪽은 휴지통에 넣고(deleted:true) 다른 쪽은 다른 키를 고쳤다 — 합쳐도 삭제 표시가 남는다
    a.edit(&y, "2026-11-24T10:40:00", |t| {
        t.insert("deleted".into(), true.into());
    });
    b.edit(&y, "2026-11-24T10:41:00", |t| {
        t.insert("memo".into(), "휴지통 가기 전에 B 가 쓴 메모".into());
    });
    a.sync();
    let r = b.sync();
    assert!(r.conflicts.is_empty(), "{r:?}");
    a.sync();
    for d in [&a, &b] {
        let t = d.raw(&format!("tasks/{y}.json")).unwrap();
        assert_eq!((t["deleted"].as_bool(), t["memo"].as_str()), (Some(true), Some("휴지통 가기 전에 B 가 쓴 메모")), "{}", d.name);
    }
}

#[test]
fn server_outage_keeps_local_edits_and_recovers() {
    let Some(mut srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let id = a.new_task("끊기기 전", "2026-11-24T10:00:00");
    a.sync();
    b.sync();

    srv.stop();
    a.edit(&id, "2026-11-24T10:05:00", |t| {
        t.insert("title".into(), "끊긴 동안 고침".into());
    });
    let e = sync_once(&a.env).expect_err("서버가 꺼져 있다");
    assert_eq!(e.kind, ErrKind::Offline, "{e}");
    assert_eq!(a.title(&id), "끊긴 동안 고침", "로컬 편집은 그대로");
    let st = status(&a.env).unwrap();
    assert!(st.configured && st.last.as_ref().is_some_and(|l| !l.ok && !l.error.is_empty()), "{st:?}");

    srv.restart();
    assert_eq!(a.sync().pushed, 1);
    assert_eq!(b.sync().pulled, 1);
    assert_eq!(b.title(&id), "끊긴 동안 고침");
    assert!(status(&a.env).unwrap().last.is_some_and(|l| l.ok));
}

#[test]
fn wrong_password_is_refused_and_leaves_no_device_behind() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    let e = b.connect(&srv, "틀린 암호").expect_err("틀린 암호");
    assert_eq!(e.kind, ErrKind::Password, "{e}");
    assert!(!b.env.state_dir.join("secret.json").exists() && !b.env.state_dir.join("config.json").exists(), "아무것도 저장하지 않는다");
    assert_eq!(sync_once(&b.env).unwrap_err().kind, ErrKind::Config);
    // 방금 등록된 기기는 도로 지워졌다 — 서버에는 a 하나뿐
    let sec = a.env.load_secret().unwrap().unwrap();
    let devs = Api::new(&srv.base, Some(&sec.device_key)).call("GET", "/api/devices", &[], &[], None, &[200]).unwrap().json().unwrap();
    assert_eq!(devs["devices"].as_array().unwrap().len(), 1, "{devs}");
    // 빈 암호·http 다른 PC 주소·틀린 등록 코드
    assert_eq!(connect(&b.env, &srv.base, &srv.code(), "", "b").unwrap_err().kind, ErrKind::Config);
    assert_eq!(connect(&b.env, "http://192.168.0.9:8765", "000000", PW, "b").unwrap_err().kind, ErrKind::Config);
    assert_eq!(connect(&b.env, &srv.base, "000000", PW, "b").unwrap_err().kind, ErrKind::Auth);
    // 맞는 암호는 그 뒤에도 된다
    b.connect(&srv, PW).unwrap();
}

#[test]
fn revoked_device_gets_an_auth_error_and_disconnect_forgets_the_key() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let (sa, sb) = (a.env.load_secret().unwrap().unwrap(), b.env.load_secret().unwrap().unwrap());
    Api::new(&srv.base, Some(&sb.device_key)).call("DELETE", "/api/devices", &[("id", &sa.device_id)], &[], None, &[200]).unwrap();
    let e = sync_once(&a.env).unwrap_err();
    assert_eq!(e.kind, ErrKind::Auth, "{e}");
    disconnect(&a.env).unwrap();
    assert!(!status(&a.env).unwrap().configured);
    assert!(!a.env.state_dir.join("secret.json").exists());
}

#[test]
fn hostile_remote_paths_and_contents_never_touch_the_disk_outside_the_whitelist() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let ok_id = a.new_task("정상 할 일", "2026-11-24T10:00:00");
    // 열쇠를 가진 기기(침해된 기기)가 서버에 올린 나쁜 항목들 — 경로 이탈·잠금 파일·허용 밖 이름·id 와 경로 불일치·객체 아닌 내용
    let sec = a.env.load_secret().unwrap().unwrap();
    let api = Api::new(&srv.base, Some(&sec.device_key));
    let put = |meta_path: &str, id_path: &str, plain: &[u8]| {
        let id = path_id(&sec.keys, id_path);
        let blob = encrypt_file(&sec.keys, &random_bytes::<12>(), &id, plain);
        let meta = encrypt_meta(&sec.keys, &random_bytes::<12>(), &id, &json!({"path": meta_path, "mtime": 1, "device": "x"}).to_string());
        let mac = content_mac(&sec.keys, plain);
        api.call("PUT", "/api/file", &[("id", &id), ("base", "0")], &[("X-Meta", &meta), ("X-Hmac", &mac)], Some(&blob), &[200]).unwrap();
    };
    let evil = ["../escape.json", "tasks/../../escape.json", "tasks/ok.json.lock", "board.json/../x.json", "/abs.json", "tasks/한글.json", "other/x.json", "tasks/a b.json"];
    for p in evil {
        put(p, p, b"{\"id\":\"x\"}");
    }
    put("tasks/mismatch.json", "tasks/other.json", b"{\"id\":\"x\"}"); // id 가 그 경로에서 나온 것이 아니다
    put("tasks/notobject.json", "tasks/notobject.json", b"[1,2,3]"); // 허용된 경로인데 객체가 아니다
    put("tasks/garbage.json", "tasks/garbage.json", b"\xff\xfe not json");
    a.sync();
    let r = b.sync();
    assert!(r.skipped >= evil.len() as u32 + 3, "{r:?}");
    assert_eq!(b.title(&ok_id), "정상 할 일", "정상 항목은 받는다");
    let mut files = vec![];
    all_files(srv.root.path().join("pc-b").as_path(), &mut files);
    for f in &files {
        let n = f.to_string_lossy();
        assert!(!n.contains("escape") && !n.contains("abs.json") && !n.contains("mismatch") && !n.contains("notobject") && !n.contains("garbage") && !n.contains("ok.json"), "{n}");
    }
    assert!(!srv.root.path().join("escape.json").exists() && !srv.root.path().join("pc-b/escape.json").exists() && !srv.root.path().join("abs.json").exists());
    assert!(!b.env.data_dir.join("tasks/한글.json").exists());
}

#[test]
fn first_connect_unions_both_sides_and_keeps_the_losing_board() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    // 연결하기 전에 이미 각자 자료가 있다 — 합집합이 되고, 같은 설정 파일이 다르면 진 쪽이 보관함에 남는다
    let ta = a.new_task("A 에만 있던 할 일", "2026-11-24T09:00:00");
    let tb = b.new_task("B 에만 있던 할 일", "2026-11-24T09:00:01");
    a.put_raw("board.json", &json!({"columns": ["a"], "week_start": 0, "updated": "2026-11-24T09:30:00"}));
    b.put_raw("board.json", &json!({"columns": ["b"], "week_start": 0}));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    a.sync();
    let r = b.sync();
    assert_eq!(r.pulled, 1, "{r:?}");
    a.sync();
    for d in [&a, &b] {
        assert_eq!(d.titles(), ["A 에만 있던 할 일", "B 에만 있던 할 일"], "{}", d.name);
        assert!(d.store.load_task(&ta).is_some() && d.store.load_task(&tb).is_some());
    }
    assert_eq!(a.raw("board.json"), b.raw("board.json"), "보드 설정은 하나로 수렴한다");
    let kept: Vec<_> = [&a, &b].iter().flat_map(|d| fs::read_dir(d.env.conflicts_dir()).into_iter().flatten().flatten()).collect();
    assert_eq!(kept.len(), 1, "진 쪽 보드는 한 곳에 보관된다: {kept:?}");
}

#[test]
fn meeting_desk_is_per_device_and_never_synced() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let ln = |i: &str, t: &str| json!({"id": i, "text": t, "kind": "todo"});
    a.put_raw("meetings/m1.json", &json!({"id": "m1", "title": "주간 회의", "desk": {"x": 10, "y": 20, "w": 320, "h": 260}, "lines": [ln("l1", "첫 줄")]}));
    a.sync();
    b.sync();
    assert!(b.raw("meetings/m1.json").unwrap().get("desk").is_none(), "떠 있는 창 자리는 올리지 않는다");
    // B 가 자기 창 자리를 정해도 올릴 것이 없다
    let mut m = b.raw("meetings/m1.json").unwrap();
    m["desk"] = json!({"x": 500, "y": 400, "w": 320, "h": 260});
    b.put_raw("meetings/m1.json", &m);
    assert!(!b.sync().changed());
    // A 가 줄을 고쳐 보내면 B 는 줄을 받되 자기 창 자리는 그대로
    let mut m = a.raw("meetings/m1.json").unwrap();
    m["lines"] = json!([ln("l1", "첫 줄"), ln("l2", "A 가 더한 줄")]);
    a.put_raw("meetings/m1.json", &m);
    a.sync();
    b.sync();
    let m = b.raw("meetings/m1.json").unwrap();
    assert_eq!(m["lines"].as_array().unwrap().len(), 2);
    assert_eq!(m["desk"]["x"], 500, "{m}");
}

/// 폴더 복사 — 표식이 없는 옛 사본(예: 옮기기 전부터 남은 폴더·수동 복사)을 흉내 낸다(표식은 복사하지 않는다)
fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap().flatten() {
        let (s, d) = (e.path(), dst.join(e.file_name()));
        if s.is_dir() {
            copy_dir(&s, &d)
        } else if e.file_name() != drawbom_core::todosync::state::FOLDER_MARK {
            fs::copy(&s, &d).unwrap();
        }
    }
}

fn halt_of(env: &Env) -> String {
    status(env).unwrap().last.map(|l| l.halt).unwrap_or_default()
}

// ---------- 검토 회차 hub-todosync 1 → 고침 (R0688) ----------

/// 검토 1(높음) — 자료 폴더가 바뀌었는데(저장 위치가 안 닿아 기본 자리로 돌아감·시연판) 상태 폴더는 그대로: 올리지도 지우지도 받지도 않고 멈춘다
#[test]
fn switched_data_dir_stops_and_touches_nothing_then_resumes_when_the_folder_returns() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    for i in 0..8 {
        a.new_task(&format!("할 일 {i}"), &format!("2026-11-24T10:00:{i:02}"));
    }
    a.sync();
    b.sync();
    assert_eq!(b.titles().len(), 8);
    let fallback = srv.root.path().join("pc-a").join("fallback-empty");
    fs::create_dir_all(&fallback).unwrap();
    let a2 = Env::new(&fallback, a.env.state_dir.clone());
    let e = sync_once(&a2).expect_err("멈춰야 한다");
    assert_eq!(e.kind, ErrKind::Folder, "{e}");
    assert!(e.msg.contains("할 일 자료 폴더가 바뀌었어요"), "{e}");
    assert_eq!(halt_of(&a2), "folder");
    assert!(fs::read_dir(&fallback).unwrap().next().is_none(), "빈 폴더에 아무것도 받지 않는다");
    assert!(!b.sync().changed(), "서버·B 는 그대로");
    assert_eq!(b.titles().len(), 8);
    // 원래 폴더가 다시 닿으면 저절로 이어진다
    assert!(!a.sync().changed());
    assert_eq!(halt_of(&a.env), "");
    // 이 폴더로 계속 쓰려면 연결을 끊고 다시 연결 — 새 폴더에 표식이 생기고 서버 것을 받는다
    disconnect(&a2).unwrap();
    connect(&a2, &srv.base, &srv.code(), PW, "pc-a").unwrap();
    let r = sync_once(&a2).unwrap();
    assert_eq!(r.pulled, 8, "{r:?}");
}

/// 검토 1 — 같은 상황, '옮기기' 전 옛 사본이 남은 자리(표식 없음): 다른 기기의 새 수정이 옛 내용으로 덮이지 않는다
#[test]
fn switched_data_dir_with_stale_copy_does_not_roll_back_everyone() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let mut ids = vec![];
    for i in 0..12 {
        ids.push(a.new_task(&format!("할 일 {i}"), &format!("2026-11-24T10:00:{i:02}")));
    }
    a.sync();
    b.sync();
    let stale = srv.root.path().join("pc-a").join("stale-default");
    copy_dir(&a.env.data_dir, &stale);
    b.edit(&ids[0], "2026-11-24T11:00:00", |t| {
        t.insert("title".into(), "B 가 고친 새 제목".into());
    });
    b.sync();
    a.sync();
    let n1 = a.new_task("새로 만든 것 1", "2026-11-24T11:10:00");
    let n2 = a.new_task("새로 만든 것 2", "2026-11-24T11:10:01");
    a.sync();
    b.sync();
    assert_eq!(b.title(&ids[0]), "B 가 고친 새 제목");
    let e = sync_once(&Env::new(&stale, a.env.state_dir.clone())).expect_err("멈춰야 한다");
    assert_eq!(e.kind, ErrKind::Folder, "{e}");
    assert!(!b.sync().changed());
    assert_eq!(b.title(&ids[0]), "B 가 고친 새 제목");
    assert_eq!((b.title(&n1), b.title(&n2)), ("새로 만든 것 1".to_string(), "새로 만든 것 2".to_string()));
}

/// 폴더 표식이 없는 옛 상태·표식이 지워진 폴더도 같은 길로 멈춘다(표식은 연결할 때만 쓴다)
#[test]
fn missing_folder_mark_stops_too() {
    let Some(srv) = Srv::start() else { return };
    let a = Dev::new(&srv, "pc-a");
    a.connect(&srv, PW).unwrap();
    a.new_task("하나", "2026-11-24T10:00:00");
    a.sync();
    assert!(a.env.data_dir.join(drawbom_core::todosync::state::FOLDER_MARK).is_file(), "연결할 때 표식을 쓴다");
    fs::remove_file(a.env.data_dir.join(drawbom_core::todosync::state::FOLDER_MARK)).unwrap();
    assert_eq!(sync_once(&a.env).unwrap_err().kind, ErrKind::Folder);
}

/// 검토 2(높음) 재현 4 — 한 갈래(tasks)만 통째로 사라졌는데 다른 갈래 파일이 더 많아도 멈춘다. 확인하면 한 번만 풀린다
#[test]
fn one_vanished_subfolder_stops_and_the_user_confirms_once() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    for i in 0..12 {
        a.new_task(&format!("할 일 {i}"), &format!("2026-11-24T10:00:{i:02}"));
    }
    for i in 0..14 {
        a.put_raw(&format!("schedule/s{i}.json"), &json!({"id": format!("s{i}"), "title": format!("일정 {i}")}));
    }
    a.sync();
    b.sync();
    assert_eq!(b.titles().len(), 12);
    fs::remove_dir_all(a.env.data_dir.join("tasks")).unwrap();
    let e = sync_once(&a.env).expect_err("멈춰야 한다");
    assert_eq!(e.kind, ErrKind::MassDelete, "{e}");
    assert!(!e.msg.contains("다시 연결"), "5번 때문에 틀린 안내: {e}");
    assert_eq!(halt_of(&a.env), "mass_delete");
    assert!(!b.sync().changed(), "서버의 자료는 그대로");
    assert_eq!(b.titles().len(), 12);
    assert_eq!(sync_once(&a.env).unwrap_err().kind, ErrKind::MassDelete, "확인 전에는 계속 멈춰 있다");
    // 사용자가 한 번 확인하면 그 한 번의 동기화만 장치를 건너뛴다
    let r = confirm_deletes(&a.env).unwrap();
    assert_eq!(r.deleted_remote, 12, "{r:?}");
    assert_eq!(halt_of(&a.env), "");
    assert_eq!(b.sync().deleted_local, 12);
    assert_eq!(b.titles().len(), 0);
    // 다음에 또 한꺼번에 사라지면 다시 멈춘다(확인은 그 한 번뿐)
    for i in 0..4 {
        a.new_task(&format!("새 {i}"), &format!("2026-11-24T12:00:{i:02}"));
    }
    a.sync();
    fs::remove_dir_all(a.env.data_dir.join("tasks")).unwrap();
    assert_eq!(sync_once(&a.env).unwrap_err().kind, ErrKind::MassDelete);
}

/// 폴더가 통째로 사라진 것(옮김·드라이브 끊김)도 멈춘다(원래 시험, 멈춤 갈래만 바뀜)
#[test]
fn a_vanished_data_folder_is_not_treated_as_deleting_everything() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    for i in 0..12 {
        a.new_task(&format!("할 일 {i}"), &format!("2026-11-24T10:00:{i:02}"));
    }
    a.sync();
    b.sync();
    fs::remove_dir_all(a.env.data_dir.join("tasks")).unwrap();
    let e = sync_once(&a.env).expect_err("멈춰야 한다");
    assert_eq!(e.kind, ErrKind::MassDelete, "{e}");
    assert!(!b.sync().changed(), "서버의 자료는 그대로");
    assert_eq!(b.titles().len(), 12);
}

/// 작은 자료도 지킨다: 알던 파일 3개 중 2개가 사라지면 멈춘다
#[test]
fn a_small_folder_is_guarded_two_of_three_vanished() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let ids: Vec<String> = (0..3).map(|i| a.new_task(&format!("셋 {i}"), &format!("2026-11-24T10:30:{i:02}"))).collect();
    a.sync();
    b.sync();
    for id in &ids[..2] {
        fs::remove_file(a.env.data_dir.join(format!("tasks/{id}.json"))).unwrap();
    }
    let err = sync_once(&a.env).expect_err("3개 중 2개가 사라지면 멈춘다");
    assert_eq!(err.kind, ErrKind::MassDelete, "{err}");
    assert!(!b.sync().changed());
}

/// 보통의 영구 삭제(3개 중 1개)는 멈추지 않는다
#[test]
fn deleting_one_of_three_is_an_ordinary_purge() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let ids: Vec<String> = (0..3).map(|i| a.new_task(&format!("셋 {i}"), &format!("2026-11-24T10:30:{i:02}"))).collect();
    a.sync();
    b.sync();
    fs::remove_file(a.env.data_dir.join(format!("tasks/{}.json", ids[0]))).unwrap();
    assert_eq!(a.sync().deleted_remote, 1);
    assert_eq!(b.sync().deleted_local, 1);
}

/// 휴지통(`deleted:true`)에 있던 것을 비우는 일은 흔한 한꺼번에 지우기라 세지 않는다
#[test]
fn emptying_the_trash_is_not_a_mass_delete() {
    let Some(srv) = Srv::start() else { return };
    let (c, d) = (Dev::new(&srv, "pc-c"), Dev::new(&srv, "pc-d"));
    c.connect(&srv, PW).unwrap();
    d.connect(&srv, PW).unwrap();
    let trash: Vec<String> = (0..15).map(|i| c.new_task(&format!("휴지통 {i}"), &format!("2026-11-24T11:00:{i:02}"))).collect();
    c.new_task("살아 있는 것 1", "2026-11-24T11:01:00");
    for id in &trash {
        c.edit(id, "2026-11-24T11:02:00", |t| {
            t.insert("deleted".into(), true.into());
        });
    }
    c.sync();
    d.sync();
    for id in &trash {
        fs::remove_file(c.env.data_dir.join(format!("tasks/{id}.json"))).unwrap();
    }
    let r = c.sync();
    assert_eq!(r.deleted_remote, 15, "{r:?}");
    assert_eq!(d.sync().deleted_local, 15);
}

/// 검토 5(중간) — 상태 없이 다시 연결해도 서버에서 영구 삭제된 파일은 되살아나지 않고, 이 기기의 그 파일은 conflicts/ 로 옮겨진다
#[test]
fn reconnecting_without_state_does_not_resurrect_purged_files() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let x = a.new_task("영구 삭제될 것 PURGEDX", "2026-11-24T10:00:00");
    let keep = a.new_task("남을 것", "2026-11-24T10:00:01");
    a.sync();
    b.sync();
    disconnect(&b.env).unwrap(); // B 의 상태가 사라진다
    fs::remove_file(a.env.data_dir.join(format!("tasks/{x}.json"))).unwrap();
    assert_eq!(a.sync().deleted_remote, 1);
    b.connect(&srv, PW).unwrap(); // 다시 연결(상태 없음) — B 에는 아직 x 가 있다
    let r = b.sync();
    assert_eq!(r.pushed, 0, "되살리지 않는다: {r:?}");
    assert!(b.store.load_task(&x).is_none(), "이 기기의 그 파일은 자료 폴더에서 옮겨졌다");
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert!(r.conflicts[0].copy.starts_with("conflicts/"), "{r:?}");
    let kept: Vec<_> = fs::read_dir(b.env.conflicts_dir()).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    assert!(fs::read_to_string(kept[0].path()).unwrap().contains("PURGEDX"), "내용은 보관함에 남는다");
    assert!(b.store.load_task(&keep).is_some());
    assert!(!a.sync().changed(), "A 는 되살아난 것이 없다");
    assert!(a.store.load_task(&x).is_none());
    assert!(!b.sync().changed());
}

/// 검토 5 — 기준 없이 내용이 다른 파일은 합치되, 같은 할 일에서 사본이 여러 개 생기지 않는다(다시 연결을 되풀이해도)
#[test]
fn reconnecting_without_state_makes_at_most_one_copy_per_task() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let id = a.new_task("원래 제목", "2026-11-24T10:00:00");
    a.sync();
    b.sync();
    disconnect(&a.env).unwrap();
    // 연결이 끊긴 사이 양쪽이 같은 칸을 다르게 고쳤다
    a.edit(&id, "2026-11-24T10:10:00", |t| {
        t.insert("title".into(), "A 가 오프라인에서 고침".into());
    });
    b.edit(&id, "2026-11-24T10:20:00", |t| {
        t.insert("title".into(), "B 가 고침".into());
    });
    b.sync();
    for round in 0..3 {
        if round > 0 {
            disconnect(&a.env).unwrap();
        }
        a.connect(&srv, PW).unwrap();
        a.sync();
        b.sync();
        a.sync();
        let (ta, tb) = (a.titles(), b.titles());
        assert_eq!(ta, tb, "라운드 {round}: 두 기기가 수렴");
        assert!(ta.len() <= 2, "라운드 {round}: 같은 할 일에서 사본이 하나를 넘으면 안 된다: {ta:?}");
        assert_eq!(a.title(&id), "B 가 고침");
    }
}

// ---------- 검토 3·4 (R0688) ----------

/// 검토 3(중간) — 서버 자료를 옛 백업으로 되돌린 뒤(판 번호가 내려감)에도 그 뒤 새로 생긴 판을 받는다. 되돌리기 전에 맞춘 쪽의 새 내용은 잃지 않는다
#[test]
fn server_restored_from_backup_still_delivers_new_versions_and_loses_nothing() {
    let Some(mut srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let id = a.new_task("처음", "2026-11-24T10:00:00");
    a.sync();
    b.sync();
    srv.stop();
    let snap = srv.root.path().join("snap");
    copy_dir(&srv.data(), &snap);
    srv.spawn(true);
    for i in 0..5 {
        a.edit(&id, &format!("2026-11-24T10:1{i}:00"), |t| {
            t.insert("memo".into(), format!("메모 {i}").into());
        });
        a.sync();
    }
    b.sync();
    srv.stop();
    fs::remove_dir_all(srv.data()).unwrap();
    copy_dir(&snap, &srv.data());
    srv.spawn(true);
    // 되돌린 서버에서 B 가 새 할 일을 만든다(판 번호가 A 의 커서보다 작다)
    let nb = b.new_task("B 의 새 할 일", "2026-11-24T12:00:00");
    b.sync();
    a.sync();
    assert_eq!(a.title(&nb), "B 의 새 할 일", "A 는 B 의 새 할 일을 받아야 한다");
    // 되돌리기 전에 맞춘 마지막 내용(메모 4)은 어느 기기에서도 사라지지 않는다 — 서버에 다시 올라가거나 충돌 사본으로 남는다
    b.sync();
    a.sync();
    for d in [&a, &b] {
        let memos: Vec<String> = d.store.load_tasks(None).0.iter().filter_map(|t| t.get("memo").and_then(Value::as_str).map(str::to_string)).collect();
        assert!(memos.iter().any(|m| m == "메모 4"), "{}: {memos:?}", d.name);
    }
    assert_eq!(a.titles(), b.titles(), "두 기기가 수렴");
    eprintln!("복원 뒤 A 의 할 일: {:?}", a.titles());
    assert!(!a.sync().changed() && !b.sync().changed());
}

/// 검토 4(중간) — 노트 서버 주소를 넣으면(노트 볼트가 있는 서버) 거절하고 아무것도 올리지 않는다
#[test]
fn connecting_to_a_note_vault_is_refused_and_uploads_nothing() {
    use drawbom_core::todosync::crypto::{b64_encode, create_vault_header_with, Kdf, NOTE_CHECK_TEXT};
    let Some(srv) = Srv::start() else { return };
    // 노트 앱이 만든 볼트를 흉내 낸다 — 노트의 검증 글(`odyssey-notes-vault-check-v1`)로 같은 암호의 머리를 서버에 올린다
    let paired: Value = serde_json::from_str(&ureq::post(format!("{}/api/pair", srv.base)).header("Content-Type", "application/json").send(json!({"code": srv.code(), "name": "노트"}).to_string()).unwrap().into_body().read_to_string().unwrap()).unwrap();
    let note_key = paired["device_key"].as_str().unwrap().to_string();
    let (h, _) = create_vault_header_with(PW, &random_bytes::<16>(), &random_bytes::<12>(), &Kdf::default(), NOTE_CHECK_TEXT).unwrap();
    let body = json!({"salt": b64_encode(&h.salt), "check": b64_encode(&h.check), "kdf": {"name": h.kdf.name, "N": h.kdf.n, "r": h.kdf.r, "p": h.kdf.p}}).to_string();
    let note_api = Api::new(&srv.base, Some(&note_key));
    note_api.call("POST", "/api/vault", &[], &[("Content-Type", "application/json")], Some(body.as_bytes()), &[200]).unwrap();

    let a = Dev::new(&srv, "pc-a");
    a.new_task("허브 할 일", "2026-11-24T10:00:00");
    let e = a.connect(&srv, PW).expect_err("노트 볼트에는 붙지 않는다");
    assert!(e.msg.contains("다른 앱(ErgoNote)"), "{e}");
    assert_eq!(e.kind, ErrKind::Config);
    assert!(!a.env.state_dir.join("secret.json").exists() && !a.env.state_dir.join("config.json").exists(), "아무것도 저장하지 않는다");
    assert!(!a.env.data_dir.join(drawbom_core::todosync::state::FOLDER_MARK).exists(), "표식도 쓰지 않는다");
    let ch = note_api.call("GET", "/api/changes", &[("since", "0")], &[], None, &[200]).unwrap().json().unwrap();
    assert!(ch["entries"].as_array().unwrap().is_empty(), "서버에 아무것도 올라가지 않았다: {ch}");
    let devs = note_api.call("GET", "/api/devices", &[], &[], None, &[200]).unwrap().json().unwrap();
    assert_eq!(devs["devices"].as_array().unwrap().len(), 1, "방금 등록한 허브 기기는 도로 지워졌다: {devs}");
}

/// 허브가 만든 볼트(허브 전용 검증 글)는 허브끼리 열린다
#[test]
fn hub_vault_is_hub_only_and_opens_on_the_second_device() {
    use drawbom_core::todosync::crypto::{b64_decode, open_vault_header, Header, Kdf};
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let sec = a.env.load_secret().unwrap().unwrap();
    let v = Api::new(&srv.base, Some(&sec.device_key)).call("GET", "/api/vault", &[], &[], None, &[200]).unwrap().json().unwrap();
    let h = Header {
        salt: b64_decode(v["salt"].as_str().unwrap()).unwrap(),
        check: b64_decode(v["check"].as_str().unwrap()).unwrap(),
        kdf: Kdf { name: "scrypt".into(), n: v["kdf"]["N"].as_u64().unwrap(), r: v["kdf"]["r"].as_u64().unwrap(), p: v["kdf"]["p"].as_u64().unwrap() },
    };
    assert!(open_vault_header(PW, &h).is_ok());
}

// ---------- 검토 6·7 (R0688) ----------

/// 검토 6 — 충돌 사본은 알람·반복 값을 비워서 만든다(같은 알람이 두 번 울리거나 반복이 두 갈래로 이어지지 않게). 살아남은 쪽의 값은 그대로다
#[test]
fn conflict_copy_drops_alarm_and_repeat_values() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let id = a.new_task("원래 제목", "2026-11-24T10:00:00");
    a.sync();
    b.sync();
    let rel = format!("tasks/{id}.json");
    let edited = |d: &Dev, title: &str, upd: &str| {
        let mut t = d.raw(&rel).unwrap();
        t["title"] = title.into();
        t["updated"] = upd.into();
        t["alarm"] = json!({"on": true, "at": "2026-12-01T09:00:00"});
        t["alarm_done"] = "2026-12-01T09:00:00".into();
        t["alarm_snooze"] = "2026-12-01T09:10:00".into();
        t["alarm_snooze_done"] = "2026-12-01T09:10:00".into();
        t["repeat"] = json!({"freq": "daily", "every": 1});
        t["repeat_next"] = "다음회차".into();
        t
    };
    a.put_raw(&rel, &edited(&a, "A 제목", "2026-11-24T10:10:00"));
    b.put_raw(&rel, &edited(&b, "B 제목", "2026-11-24T10:20:00"));
    a.sync();
    let r = b.sync();
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    let copy = b.raw(&r.conflicts[0].copy).unwrap();
    assert!(copy["title"].as_str().unwrap().contains("충돌"), "{copy}");
    for k in ["alarm", "alarm_done", "alarm_snooze", "alarm_snooze_done", "repeat", "repeat_next"] {
        assert!(copy.get(k).is_none(), "충돌 사본에 {k} 가 남았다: {copy}");
    }
    let kept = b.raw(&rel).unwrap();
    assert!(kept.get("alarm").is_some() && kept.get("repeat").is_some(), "살아남은 쪽은 그대로: {kept}");
}

/// 검토 7 — 보드 설정 같은 단일 파일의 충돌 사본 이름이 분 단위라 같은 분에 두 번 지면 덮였다. 겹치지 않는 이름(초 + 일련)이어야 한다
#[test]
fn single_file_conflict_copies_never_overwrite_each_other() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    a.put_raw("board.json", &json!({"columns": ["처음"], "updated": "2026-11-24T09:00:00"}));
    a.sync();
    b.sync();
    for round in 0..3 {
        a.put_raw("board.json", &json!({"columns": [format!("A{round}")], "updated": format!("2026-11-24T10:0{round}:00")}));
        b.put_raw("board.json", &json!({"columns": [format!("B{round}")], "updated": format!("2026-11-24T11:0{round}:00")}));
        a.sync();
        let r = b.sync();
        assert_eq!(r.conflicts.len(), 1, "라운드 {round}: {r:?}");
        a.sync();
    }
    let kept: Vec<_> = fs::read_dir(b.env.conflicts_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(kept.len(), 3, "충돌 셋이 파일 셋으로 남는다: {kept:?}");
}

// ---------- 2회차 회귀 (R0688, review-sync2 탐침 p1·p2·p3 를 기대를 뒤집어 옮김) ----------

fn memo(d: &Dev, id: &str, title: &str, deleted: bool) {
    d.put_raw(&format!("todo_notes/{id}.json"), &json!({"id": id, "title": title, "body": title, "deleted": deleted, "updated": "2026-11-24T10:00:00"}));
}

/// 앱이 메모를 영구 삭제하는 길(`Store::purge`)과 같다 — 파일을 지우고 '앱이 지웠다' 표시를 남긴다
fn purge_memo(d: &Dev, id: &str) {
    let rel = format!("todo_notes/{id}.json");
    fs::remove_file(d.env.data_dir.join(&rel)).unwrap();
    d.env.note_purged(&rel);
}

/// 고침 1(p1) — 같은 사용자의 두 PC 가 같은 자료 폴더를 쓴다(앱이 허용). 나중에 연결한 쪽이 표식을 덮어써 먼저 쪽이 멈추면 안 된다
#[test]
fn shared_data_folder_two_pcs_both_keep_syncing() {
    let Some(srv) = Srv::start() else { return };
    let a = Dev::new(&srv, "pc-a");
    let b_env = Env::new(a.env.data_dir.clone(), srv.root.path().join("pc-b").join("state"));
    a.connect(&srv, PW).unwrap();
    let mark = a.env.read_folder_mark().unwrap();
    a.new_task("공유 폴더 할 일", "2026-11-24T10:00:00");
    a.sync();
    connect(&b_env, &srv.base, &srv.code(), PW, "pc-b").unwrap();
    assert_eq!(b_env.read_folder_mark().unwrap(), mark, "있는 표식은 덮어쓰지 않고 그 id 를 따른다");
    sync_once(&b_env).unwrap();
    let ra = sync_once(&a.env).unwrap_or_else(|e| panic!("먼저 연결한 PC 가 멈췄다: {:?} {}", e.kind, e.msg));
    assert!(!ra.changed(), "{ra:?}");
    assert!(!status(&a.env).unwrap().folder_changed);
    // 한쪽이 연결을 끊어도 표식은 남는다(다른 PC 가 쓰고 있다)
    disconnect(&b_env).unwrap();
    assert_eq!(a.env.read_folder_mark().unwrap(), mark);
    a.new_task("끊은 뒤에도", "2026-11-24T10:05:00");
    assert_eq!(a.sync().pushed, 1);
    // 표식이 없는 폴더에는 새로 만든다
    let lone = Dev::new(&srv, "pc-c");
    assert!(lone.env.read_folder_mark().is_none());
    lone.connect(&srv, PW).unwrap();
    assert!(lone.env.read_folder_mark().is_some_and(|m| m != mark));
}

/// 고침 3(p2) — 메모를 휴지통에 넣고 한 주기 안에 비우면(기준에는 아직 deleted:false) 한꺼번에 사라짐으로 멈추면 안 된다. 앱이 지웠다는 표시가 있는 것은 세지 않는다
#[test]
fn purging_memos_in_the_app_within_one_interval_is_not_a_mass_delete() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Dev::new(&srv, "pc-a"), Dev::new(&srv, "pc-b"));
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    for i in 0..4 {
        memo(&a, &format!("m{i}"), &format!("메모 {i}"), false);
    }
    a.sync();
    b.sync();
    for i in 0..3 {
        purge_memo(&a, &format!("m{i}")); // 휴지통을 거쳤지만 그사이 동기화가 없었다
    }
    let r = sync_once(&a.env).unwrap_or_else(|e| panic!("멈췄다: {:?} {}", e.kind, e.msg));
    assert_eq!(r.deleted_remote, 3, "{r:?}");
    assert!(!a.env.state_dir.join("purged.json").exists(), "처리한 표시는 올린 뒤 지운다");
    assert_eq!(b.sync().deleted_local, 3);
    assert!(b.raw("todo_notes/m3.json").is_some());
    // 앱이 지운 표시 없이 같은 모양으로 사라지면(드라이브가 끊김 등) 여전히 멈춘다
    for i in 3..4 {
        memo(&a, &format!("n{i}"), &format!("새 메모 {i}"), false);
    }
    for i in 0..3 {
        memo(&a, &format!("k{i}"), &format!("남길 메모 {i}"), false);
    }
    a.sync();
    for i in 0..3 {
        fs::remove_file(a.env.data_dir.join(format!("todo_notes/k{i}.json"))).unwrap();
    }
    assert_eq!(sync_once(&a.env).unwrap_err().kind, ErrKind::MassDelete);
}

/// 고침 3 — 연결하지 않은 기기에서는 영구 삭제가 아무것도 쌓지 않는다(상태 폴더도 만들지 않는다)
#[test]
fn an_unconnected_device_collects_no_purge_marks() {
    let td = tempfile::tempdir().unwrap();
    let env = Env::new(td.path().join("d"), td.path().join("state"));
    env.note_purged("todo_notes/x.json");
    assert!(!td.path().join("state").exists());
}

/// 고침 4(p3) — '옮기기'(`copy_data`) 뒤에는 다시 연결하지 않아도 이어진다 — 그사이 다른 기기가 고친 할 일이 충돌 사본이 되지 않는다. 옛 폴더에는 표식이 남지 않는다
#[test]
fn moving_the_storage_location_carries_the_folder_mark() {
    let Some(srv) = Srv::start() else { return };
    let b = Dev::new(&srv, "pc-b");
    let root = srv.root.path().join("pc-a").join("root");
    let old = root.join("data").join("todo");
    fs::create_dir_all(&old).unwrap();
    let a = Dev { name: "pc-a".into(), env: Env::new(&old, srv.root.path().join("pc-a").join("state")), store: Store::new(&old) };
    a.connect(&srv, PW).unwrap();
    b.connect(&srv, PW).unwrap();
    let ids: Vec<String> = (0..10).map(|i| a.new_task(&format!("할 일 {i}"), &format!("2026-11-24T10:00:{i:02}"))).collect();
    a.sync();
    b.sync();
    let mark = a.env.read_folder_mark().unwrap();
    let moved_root = srv.root.path().join("pc-a").join("moved");
    let res = drawbom_core::migrate::location::copy_data(&root, &moved_root, None).unwrap();
    assert!(res.note.is_empty(), "표식을 옮겼으니 알릴 것이 없다: {}", res.note);
    let moved = moved_root.join("data").join("todo");
    let a2 = Env::new(&moved, a.env.state_dir.clone());
    assert_eq!(a2.read_folder_mark().as_deref(), Some(mark.as_str()), "새 폴더로 옮겨졌다");
    assert!(a.env.read_folder_mark().is_none(), "옛 폴더에서는 지워진다 — 옛 사본으로 돌아가면 멈춘다");
    for id in &ids[..4] {
        b.edit(id, "2026-11-24T12:00:00", |t| {
            t.insert("title".into(), "B 새 제목".into());
        });
    }
    b.sync();
    let r = sync_once(&a2).unwrap_or_else(|e| panic!("옮긴 폴더에서 멈췄다: {:?} {}", e.kind, e.msg));
    assert_eq!((r.pulled, r.conflicts.len()), (4, 0), "{r:?}");
    let titles: Vec<String> = Store::new(&moved).load_tasks(None).0.iter().map(|t| t["title"].as_str().unwrap().to_string()).collect();
    assert!(titles.iter().all(|t| !t.contains("충돌")), "{titles:?}");
    assert_eq!(sync_once(&a.env).unwrap_err().kind, ErrKind::Folder, "옛 폴더로 돌아가면 멈춘다");
}

/// 고침 4 — 멈춤 안내 글은 실제 동작에 맞는다: '저절로 이어져요'는 원래 폴더가 다시 닿을 때만, 다시 연결하는 길에는 충돌 사본 경고
#[test]
fn folder_halt_text_matches_what_actually_happens() {
    let Some(srv) = Srv::start() else { return };
    let a = Dev::new(&srv, "pc-a");
    a.connect(&srv, PW).unwrap();
    let other = srv.root.path().join("pc-a").join("elsewhere");
    fs::create_dir_all(&other).unwrap();
    let e = sync_once(&Env::new(&other, a.env.state_dir.clone())).unwrap_err();
    assert_eq!(e.kind, ErrKind::Folder);
    assert!(e.msg.contains("원래 폴더가 다시 닿으면 저절로 이어져요"), "{}", e.msg);
    assert!(e.msg.contains("(충돌 …)") && e.msg.contains("다시 연결"), "{}", e.msg);
}

// ---------- 디자이너 동기화 4b (R0739) — `hub/` 영역(할 일 + 설정 섹션) ----------

use drawbom_core::todosync::crypto::DESIGNER_CHECK_TEXT;
use drawbom_core::todosync::hubarea::HubArea;
use drawbom_core::todosync::{connect_with, sync_once_with, Spec};

/// 디자이너 기기 하나 — 자료 폴더(할 일) 옆에 허브 `settings.json` 이 있다. 스위치는 동기화할 때마다 새로 정한다(껍데기가 설정 파일에서 읽는 것처럼)
struct Des {
    dev: Dev,
    settings: PathBuf,
}

impl Des {
    fn new(srv: &Srv, name: &str) -> Des {
        let dev = Dev::new(srv, name);
        let settings = srv.root.path().join(name).join("settings.json");
        Des { dev, settings }
    }

    fn spec(&self, todo: bool, settings: bool) -> Spec {
        Spec::new(vec![Box::new(HubArea::new(self.dev.env.data_dir.clone(), self.settings.clone(), todo, settings))], DESIGNER_CHECK_TEXT).unwrap()
    }

    fn connect(&self, srv: &Srv, todo: bool, settings: bool) -> Result<(), drawbom_core::todosync::SyncError> {
        connect_with(&self.dev.env, &self.spec(todo, settings), &srv.base, &srv.code(), PW, &self.dev.name)
    }

    fn sync(&self, todo: bool, settings: bool) -> Report {
        sync_once_with(&self.dev.env, &self.spec(todo, settings)).unwrap_or_else(|e| panic!("{} 동기화 실패: {:?} {}", self.dev.name, e.kind, e.msg))
    }

    fn put_settings(&self, v: &Value) {
        fs::write(&self.settings, serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    fn settings(&self) -> Value {
        serde_json::from_slice(&fs::read(&self.settings).unwrap_or_else(|_| b"{}".to_vec())).unwrap()
    }
}

fn schema() -> Value {
    json!(drawbom_core::settings::SCHEMA)
}

/// 디자이너 볼트는 자기 검증 글을 쓴다 — 옛 허브·노트 볼트와는 서로 거절한다(자료가 섞이지 않게)
#[test]
fn designer_vault_has_its_own_check_text_and_refuses_other_apps_vaults() {
    use drawbom_core::todosync::crypto::{b64_encode, create_vault_header_with, Kdf, NOTE_CHECK_TEXT};
    // 1) 디자이너 볼트에 옛 허브가 붙으면 '다른 앱(ErgoDesigner)'
    let Some(srv) = Srv::start() else { return };
    let d = Des::new(&srv, "pc-d");
    d.connect(&srv, true, true).unwrap();
    let old = Dev::new(&srv, "pc-old");
    let e = old.connect(&srv, PW).expect_err("옛 허브는 디자이너 볼트에 붙지 않는다");
    assert!(e.msg.contains("다른 앱(ErgoDesigner)"), "{e}");
    assert!(!old.env.state_dir.join("secret.json").exists(), "아무것도 저장하지 않는다");

    // 2) 옛 허브 볼트에 디자이너가 붙으면 '다른 앱(ErgoHub)' — 저장·표식·서버 올림 없음
    let Some(srv2) = Srv::start() else { return };
    let hub = Dev::new(&srv2, "pc-hub");
    hub.new_task("옛 허브 할 일", "2026-12-10T10:00:00");
    hub.connect(&srv2, PW).unwrap();
    hub.sync();
    let d2 = Des::new(&srv2, "pc-d2");
    d2.dev.new_task("디자이너 할 일", "2026-12-10T10:00:00");
    let e = d2.connect(&srv2, true, true).expect_err("옛 허브 볼트에는 붙지 않는다");
    assert!(e.msg.contains("다른 앱(ErgoHub)"), "{e}");
    assert_eq!(e.kind, ErrKind::Config);
    assert!(!d2.dev.env.state_dir.join("secret.json").exists() && !d2.dev.env.state_dir.join("config.json").exists());
    assert!(!d2.dev.env.data_dir.join(drawbom_core::todosync::state::FOLDER_MARK).exists(), "표식도 쓰지 않는다");

    // 3) 노트 볼트에 디자이너가 붙으면 '다른 앱(ErgoNote)'
    let Some(srv3) = Srv::start() else { return };
    let paired: Value = serde_json::from_str(&ureq::post(format!("{}/api/pair", srv3.base)).header("Content-Type", "application/json").send(json!({"code": srv3.code(), "name": "노트"}).to_string()).unwrap().into_body().read_to_string().unwrap()).unwrap();
    let key = paired["device_key"].as_str().unwrap().to_string();
    let (h, _) = create_vault_header_with(PW, &random_bytes::<16>(), &random_bytes::<12>(), &Kdf::default(), NOTE_CHECK_TEXT).unwrap();
    let body = json!({"salt": b64_encode(&h.salt), "check": b64_encode(&h.check), "kdf": {"name": h.kdf.name, "N": h.kdf.n, "r": h.kdf.r, "p": h.kdf.p}}).to_string();
    Api::new(&srv3.base, Some(&key)).call("POST", "/api/vault", &[], &[("Content-Type", "application/json")], Some(body.as_bytes()), &[200]).unwrap();
    let d3 = Des::new(&srv3, "pc-d3");
    let e = d3.connect(&srv3, true, true).expect_err("노트 볼트에는 붙지 않는다");
    assert!(e.msg.contains("다른 앱(ErgoNote)"), "{e}");
}

/// 기기 둘이 할 일과 설정 섹션을 서로 맞추고, 이 PC 에만 두는 키·흰 목록 밖 섹션은 오가지 않는다. 서버에는 평문이 없다
#[test]
fn two_designer_devices_sync_todo_and_settings_and_keep_device_only_keys() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Des::new(&srv, "pc-a"), Des::new(&srv, "pc-b"));
    let id = a.dev.new_task("A 가 만든 할 일", "2026-12-10T10:00:00");
    a.put_settings(&json!({
        "schema": schema(),
        "todo": {"page": "calendar", "hide_done": true},
        "clock": {"mode": "digital", "desktop": {"x": 11, "y": 22}},
        "ui": {"font_scale": 1.25, "header_hidden": true, "splits": {"a": 0.7}, "columns": {"c": 200}, "workspace": "A-배치", "width": 1000, "update_skip": "9.9.9"},
        "drawing_path": {"root": "C:/회사/비밀경로"}
    }));
    b.put_settings(&json!({"schema": schema(), "ui": {"font_scale": 1.0, "splits": {"a": 0.3}, "columns": {"c": 90}, "workspace": "B-배치", "width": 800}, "clock": {"desktop": {"x": 99, "y": 98}}}));
    a.connect(&srv, true, true).unwrap();
    b.connect(&srv, true, true).unwrap();
    let ra = a.sync(true, true);
    assert!(ra.pushed >= 2, "{ra:?}");
    b.sync(true, true);

    assert_eq!(b.dev.title(&id), "A 가 만든 할 일");
    let s = b.settings();
    assert_eq!(s["todo"]["page"], "calendar");
    assert_eq!(s["clock"]["mode"], "digital");
    assert_eq!(s["ui"]["workspace"], "B-배치", "탭 배치는 이 PC 것");
    assert_eq!(s["ui"]["width"], 800, "창 크기는 이 PC 것");
    assert_eq!(s["ui"]["header_hidden"], true, "그 밖의 화면 설정은 받는다");
    assert_eq!((&s["ui"]["font_scale"], &s["ui"]["splits"], &s["ui"]["columns"]), (&json!(1.0), &json!({"a": 0.3}), &json!({"c": 90})), "글자 크기·칸 분할·열 폭은 화면 크기에 매이니 이 PC 것(R0739 리더 결정)");
    assert!(s["ui"].get("update_skip").is_none(), "업데이트 표식은 오지 않는다");
    assert_eq!(s["clock"]["desktop"], json!({"x": 99, "y": 98}), "바탕화면 시계 자리는 이 PC 것");
    assert!(s.get("drawing_path").is_none(), "흰 목록 밖 섹션은 오지 않는다");
    assert_no_plaintext(&srv, &["A 가 만든 할 일", "calendar", "A-배치", "비밀경로", "update_skip"]);

    // 한쪽만 바꾸면 그 값이 간다 — 다른 섹션은 그대로
    let mut s = b.settings();
    s["todo"]["page"] = json!("board");
    b.put_settings(&s);
    b.sync(true, true);
    a.sync(true, true);
    let sa = a.settings();
    assert_eq!(sa["todo"]["page"], "board");
    assert_eq!(sa["ui"]["workspace"], "A-배치");
    assert_eq!(sa["drawing_path"]["root"], "C:/회사/비밀경로", "받는 쪽이 원래 가진 다른 섹션은 건드리지 않는다");
}

/// 갈래 스위치: 꺼 둔 갈래는 올리지도 받지도 않고, 새로 켜면 커서를 0 으로 돌려 서버의 것을 처음부터 견준다
#[test]
fn area_switches_skip_the_off_scope_and_turning_one_on_recompares_from_cursor_zero() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Des::new(&srv, "pc-a"), Des::new(&srv, "pc-b"));
    a.dev.new_task("A 할 일", "2026-12-10T10:00:00");
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "calendar"}}));
    b.put_settings(&json!({"schema": schema(), "ui": {"header_hidden": false}}));
    a.connect(&srv, true, true).unwrap();
    b.connect(&srv, true, false).unwrap(); // 설정은 끈 채 연결
    a.sync(true, true);
    b.sync(true, false);
    assert_eq!(b.dev.titles(), ["A 할 일"]);
    assert!(b.settings().get("todo").is_none(), "꺼 둔 설정 갈래는 받지 않는다");

    // 꺼 둔 동안 B 가 설정을 바꿔도 올라가지 않는다
    b.put_settings(&json!({"schema": schema(), "ui": {"header_hidden": true}}));
    b.sync(true, false);
    a.sync(true, true);
    assert_eq!(a.settings().get("ui").and_then(|u| u.get("header_hidden")), None, "꺼 둔 갈래의 변경은 올라가지 않는다");

    // 켜면 서버에 이미 있던 설정을 처음부터 견주어 받는다(그동안 커서는 앞서 있었다)
    let r = b.sync(true, true);
    assert!(r.pulled >= 1, "{r:?}");
    assert_eq!(b.settings()["todo"]["page"], "calendar");
    // 이어서 B 의 ui 도 올라간다(새로 켠 갈래의 첫 맞춤: 서버에 없던 섹션은 올림)
    a.sync(true, true);
    assert_eq!(a.settings()["ui"]["header_hidden"], true);

    // 할 일 갈래를 끄면 할 일이 오가지 않는다
    a.dev.new_task("A 두 번째", "2026-12-10T11:00:00");
    a.sync(true, true);
    b.sync(false, true);
    assert_eq!(b.dev.titles(), ["A 할 일"], "할 일 갈래를 끄면 받지 않는다");
    b.sync(true, true);
    assert_eq!(b.dev.titles(), ["A 두 번째", "A 할 일"], "다시 켜면 받는다");
}

/// 같은 설정 키를 두 기기가 다르게 바꾸면 서버 쪽이 이기고, 진 쪽 섹션은 이 기기의 `conflicts/` 에 파일로 남는다(항목이 아니라 사본으로 만들 수 없다)
#[test]
fn settings_conflict_keeps_the_server_side_and_leaves_a_file_in_conflicts() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (Des::new(&srv, "pc-a"), Des::new(&srv, "pc-b"));
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "list", "hide_done": false}}));
    a.connect(&srv, true, true).unwrap();
    b.connect(&srv, true, true).unwrap();
    a.sync(true, true);
    b.sync(true, true); // 둘 다 같은 기준
    let mut sa = a.settings();
    sa["todo"]["page"] = json!("calendar");
    a.put_settings(&sa);
    let mut sb = b.settings();
    sb["todo"]["page"] = json!("board");
    sb["todo"]["hide_done"] = json!(true);
    b.put_settings(&sb);
    a.sync(true, true);
    let r = b.sync(true, true);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    let s = b.settings();
    assert_eq!(s["todo"]["page"], "calendar", "같은 키는 서버 쪽이 이긴다");
    assert_eq!(s["todo"]["hide_done"], true, "서로 다른 키는 둘 다 산다");
    let n = fs::read_dir(b.dev.env.conflicts_dir()).map(|d| d.count()).unwrap_or(0);
    assert_eq!(n, 1, "진 쪽 섹션이 conflicts/ 에 남는다");
    let copy = fs::read_dir(b.dev.env.conflicts_dir()).unwrap().next().unwrap().unwrap().path();
    assert!(fs::read_to_string(copy).unwrap().contains("board"), "진 값이 파일에 있다");
}

/// 연결을 끊으면 이 기기의 동기화 상태·열쇠는 사라지고 자료는 그대로 — 디자이너가 쓰던 상태 폴더는 옛 허브 연결과 겹치지 않는다
#[test]
fn designer_disconnect_forgets_state_and_keeps_data() {
    let Some(srv) = Srv::start() else { return };
    let a = Des::new(&srv, "pc-a");
    a.dev.new_task("지우지 말 것", "2026-12-10T10:00:00");
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "list"}}));
    a.connect(&srv, true, true).unwrap();
    a.sync(true, true);
    disconnect(&a.dev.env).unwrap();
    assert!(!status(&a.dev.env).unwrap().configured);
    assert!(!a.dev.env.state_dir.join("secret.json").exists());
    assert_eq!(a.dev.titles(), ["지우지 말 것"]);
    assert_eq!(a.settings()["todo"]["page"], "list");
    // 새 열쇠로 같은 볼트에 다시 붙는다(서버 자료는 남아 있다)
    a.connect(&srv, true, true).unwrap();
    let r = a.sync(true, true);
    assert_eq!(r.deleted_local, 0, "{r:?}");
    assert_eq!(a.dev.titles(), ["지우지 말 것"]);
}

/// [새 볼트 만들기]는 이미 있는 볼트에 붙지 않고, [연결]은 없는 볼트를 만들지 않는다 — 어느 쪽이든 방금 등록한 기기는 도로 지워지고 아무것도 저장하지 않는다
#[test]
fn create_and_join_modes_never_cross_over_silently() {
    use drawbom_core::todosync::{connect_mode, VaultMode};
    let Some(srv) = Srv::start() else { return };
    let (a, b, c) = (Des::new(&srv, "pc-a"), Des::new(&srv, "pc-b"), Des::new(&srv, "pc-c"));
    let go = |d: &Des, mode| connect_mode(&d.dev.env, &d.spec(true, true), mode, &srv.base, &srv.code(), PW, &d.dev.name);
    // 볼트가 없는 서버에 [연결] → 거절
    let e = go(&a, VaultMode::Join).expect_err("볼트가 없으면 [연결]은 만들지 않는다");
    assert!(e.msg.contains("아직 동기화가 없어요") && e.kind == ErrKind::Config, "{e}");
    assert!(!a.dev.env.state_dir.join("secret.json").exists());
    // [새 볼트 만들기] → 성공, 둘째 기기의 [새 볼트 만들기] → 거절, [연결] → 성공
    go(&a, VaultMode::Create).unwrap();
    let e = go(&b, VaultMode::Create).expect_err("이미 있는 볼트에는 만들기가 붙지 않는다");
    assert!(e.msg.contains("이미 동기화가 있어요"), "{e}");
    assert!(!b.dev.env.state_dir.join("secret.json").exists());
    go(&b, VaultMode::Join).unwrap();
    // 서버에 남은 기기는 둘뿐(거절된 등록은 도로 지워졌다)
    let sec = a.dev.env.load_secret().unwrap().unwrap();
    let devs = Api::new(&srv.base, Some(&sec.device_key)).call("GET", "/api/devices", &[], &[], None, &[200]).unwrap().json().unwrap();
    assert_eq!(devs["devices"].as_array().unwrap().len(), 2, "{devs}");
    // 옛 `connect_with`(Any)는 지금까지처럼 있으면 열고 없으면 만든다
    c.connect(&srv, true, true).unwrap();
}

// ---------- 디자이너 껍데기가 쓰는 한 벌(`todosync::designer`) ----------

fn des_paths(srv: &Srv, name: &str, old: &Dev) -> drawbom_core::todosync::designer::Paths {
    drawbom_core::todosync::designer::Paths {
        sync_dir: srv.root.path().join(name).join("designer-sync"),
        todo_dir: old.env.data_dir.clone(),
        settings_file: srv.root.path().join(name).join("settings.json"),
        old_sync: old.env.clone(),
        pad_docs: None,
        pad_base: None,
        pad_open: None,
        pad_hold: None,
        settings: Default::default(),
    }
}

/// 연결에 성공하면 이 PC 의 옛 허브 동기화를 끄고(설정·열쇠 삭제, 옛 서버의 이 기기 등록 해제, 옛 서버 자료는 그대로), 디자이너 연결을 끊으면 옛 동기화를 다시 연결할 수 있다
#[test]
fn connecting_the_designer_turns_off_the_old_hub_sync_and_disconnect_lets_it_come_back() {
    use drawbom_core::todosync::designer::{self as D, OldSync};
    use drawbom_core::todosync::VaultMode;
    let Some(old_srv) = Srv::start() else { return };
    let Some(new_srv) = Srv::start() else { return };
    // 옛 허브: 이 PC(pc-a)와 다른 PC(pc-b)가 옛 서버에 붙어 있다
    let (a, b) = (Dev::new(&old_srv, "pc-a"), Dev::new(&old_srv, "pc-b"));
    a.new_task("옛 서버에 올린 할 일", "2026-12-10T10:00:00");
    a.connect(&old_srv, PW).unwrap();
    b.connect(&old_srv, PW).unwrap();
    a.sync();
    let p = des_paths(&new_srv, "pc-a", &a);
    assert!(D::old_sync_present(&p));
    let st = D::state(&p).unwrap();
    assert_eq!((st["configured"].clone(), st["old_sync"].clone(), st.get("later").cloned()), (json!(false), json!(true), None), "4d 로 '다음 단계' 표시(later)는 없다");

    let off = D::connect(&p, VaultMode::Create, &new_srv.base, &new_srv.code(), PW, "pc-a").unwrap();
    assert_eq!(off, OldSync::Off);
    assert!(!D::old_sync_present(&p), "옛 연결이 지워졌다");
    assert!(!a.env.state_dir.join("secret.json").exists() && !a.env.state_dir.join("config.json").exists());
    // 옛 서버: 이 PC 의 등록은 풀리고 자료는 남는다(다른 PC 는 그대로 받는다)
    b.sync();
    assert_eq!(b.titles(), ["옛 서버에 올린 할 일"], "옛 서버 자료는 그대로");
    let bsec = b.env.load_secret().unwrap().unwrap();
    let devs = Api::new(&old_srv.base, Some(&bsec.device_key)).call("GET", "/api/devices", &[], &[], None, &[200]).unwrap().json().unwrap();
    assert_eq!(devs["devices"].as_array().unwrap().len(), 1, "옛 서버에서 이 PC 의 등록이 풀렸다: {devs}");
    // 이미 연결돼 있으면 다시 연결하지 않는다
    let e = D::connect(&p, VaultMode::Join, &new_srv.base, &new_srv.code(), PW, "pc-a").expect_err("이미 연결됨");
    assert!(e.msg.contains("이미 연결"), "{e}");
    // 스위치는 연결 때 기본(둘 다 켬)으로 적히고, 자동 켬/끔이 설정을 다시 써도 남는다
    assert_eq!(D::areas(&p), D::Areas { hub_todo: true, hub_settings: true, note: true, pad_docs: true, pad_lib: true, settings: true });
    D::set_areas(&p, D::Areas { hub_todo: true, hub_settings: false, note: true, pad_docs: true, pad_lib: true, settings: false }).unwrap();
    drawbom_core::todosync::set_auto(&p.env(), false).unwrap();
    assert_eq!(D::areas(&p), D::Areas { hub_todo: true, hub_settings: false, note: true, pad_docs: true, pad_lib: true, settings: false }, "set_auto 가 칸을 지우지 않는다");
    let st = D::state(&p).unwrap();
    assert_eq!((st["configured"].clone(), st["auto"].clone(), st["areas"]["hub_settings"].clone(), st["old_sync"].clone()), (json!(true), json!(false), json!(false), json!(false)));
    // 맞춘다 — 첫 맞춤은 이 PC 의 할 일을 새 서버에 올린다
    let r = D::sync(&p, None).unwrap();
    assert!(r.pushed >= 1, "{r:?}");

    // 디자이너 연결을 끊으면 설정이 지워져(단독 허브가 쉬던 것이 풀린다) 옛 허브 동기화를 다시 연결할 수 있다 — 자료는 그대로
    D::disconnect_all(&p).unwrap();
    assert!(!p.sync_dir.join("config.json").exists() && !p.sync_dir.join("secret.json").exists());
    assert_eq!(a.titles(), ["옛 서버에 올린 할 일"]);
    a.connect(&old_srv, PW).unwrap();
    let r = a.sync();
    assert_eq!(r.deleted_local, 0, "{r:?}");
    assert_eq!(a.titles(), ["옛 서버에 올린 할 일"]);
}

/// 옛 연결이 없는 PC 는 `OldSync::None`, 설정만 남은(열쇠 없는) 옛 연결도 지우며, 어느 쪽이든 디자이너 연결은 성공이다(끊지 못하면 `Failed(까닭)`)
#[test]
fn old_sync_absent_or_half_configured_never_fails_the_designer_connect() {
    use drawbom_core::todosync::designer::{self as D, OldSync};
    use drawbom_core::todosync::VaultMode;
    let Some(srv) = Srv::start() else { return };
    let a = Dev::new(&srv, "pc-a");
    let p = des_paths(&srv, "pc-a", &a);
    assert_eq!(D::connect(&p, VaultMode::Create, &srv.base, &srv.code(), PW, "pc-a").unwrap(), OldSync::None);
    assert!(D::state(&p).unwrap()["configured"].as_bool().unwrap());
    // 옛 연결 설정만 남은 PC(열쇠 없음 — 서버에 닿지 않고 지운다)
    let Some(srv2) = Srv::start() else { return };
    let o = Dev::new(&srv2, "pc-o");
    let o_env = o.env.clone();
    fs::create_dir_all(&o_env.state_dir).unwrap();
    fs::write(o_env.state_dir.join("config.json"), r#"{"url":"http://127.0.0.1:9","auto":true,"name":"옛"}"#).unwrap();
    let p2 = drawbom_core::todosync::designer::Paths { old_sync: o_env.clone(), ..des_paths(&srv2, "pc-n", &o) };
    let r = D::connect(&p2, VaultMode::Create, &srv2.base, &srv2.code(), PW, "pc-n").unwrap();
    assert!(matches!(r, OldSync::Off | OldSync::Failed(_)), "{r:?}");
    assert!(D::state(&p2).unwrap()["configured"].as_bool().unwrap(), "옛 동기화를 끄는 결과와 상관없이 디자이너 연결은 성공");
}

// ---------- 4b 결함 찾기 1회차(R0739) — 설정 파일을 읽지 못하면 '지움'이 아니다 ----------

/// 두 PC 가 `todo`·`ui` 를 맞춘 상태 — A 의 설정 파일을 망가뜨리는 시험들이 같이 쓴다
fn synced_pair(srv: &Srv) -> (Des, Des) {
    let (a, b) = (Des::new(srv, "pc-a"), Des::new(srv, "pc-b"));
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "calendar", "hide_done": false}, "ui": {"header_hidden": true}}));
    b.put_settings(&json!({"schema": schema(), "ui": {"header_hidden": false, "width": 800}}));
    a.connect(srv, false, true).unwrap();
    b.connect(srv, false, true).unwrap();
    for _ in 0..2 {
        a.sync(false, true);
        b.sync(false, true);
    }
    assert_eq!(b.settings()["ui"]["header_hidden"], true);
    (a, b)
}

fn try_sync(d: &Des) -> Result<Report, drawbom_core::todosync::SyncError> {
    sync_once_with(&d.dev.env, &d.spec(false, true))
}

/// 깨진 JSON — A 는 지우지 않고(deleted_remote 0) B 의 설정도 그대로
#[test]
fn unreadable_settings_json_deletes_nothing_on_the_server() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = synced_pair(&srv);
    fs::write(&a.settings, "{ 깨짐").unwrap();
    let ra = try_sync(&a).map(|r| r.deleted_remote).unwrap_or(0);
    assert_eq!(ra, 0, "읽지 못한 설정 섹션을 서버에서 지웠다");
    b.sync(false, true);
    assert_eq!(b.settings()["ui"]["header_hidden"], true, "B 의 설정이 사라졌다");
}

/// 접근 거부(유닉스 권한 000, 윈도 공유 위반 — `Deny`). 잠깐 걸리는 거부는 다시 읽어 넘기므로 시험은 거부가 풀리지 않는 경우
#[test]
fn permission_denied_settings_file_deletes_nothing_on_the_server() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = synced_pair(&srv);
    let deny = Deny::read(&a.settings);
    let ra = try_sync(&a).map(|r| r.deleted_remote).unwrap_or(0);
    drop(deny);
    assert_eq!(ra, 0, "읽기 거부 한 번에 서버의 설정 섹션을 지웠다");
    b.sync(false, true);
    assert_eq!(b.settings()["ui"]["header_hidden"], true);
}

/// 섹션 값이 객체가 아니게 되면(`"ui": null`) 그 섹션은 읽을 수 없는 것 — 지움이 아니다
#[test]
fn a_non_object_section_is_unreadable_not_deleted() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = synced_pair(&srv);
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "calendar", "hide_done": false}, "ui": null}));
    let ra = a.sync(false, true);
    assert_eq!(ra.deleted_remote, 0, "읽을 수 없는 섹션을 서버에서 지웠다: {ra:?}");
    b.sync(false, true);
    assert_eq!(b.settings()["ui"]["header_hidden"], true);
}

/// 사용자가 섹션을 정말 지운 경우는 그대로 지움으로 센다(섹션이 없는 것 ≠ 읽지 못한 것)
#[test]
fn a_section_really_removed_from_the_file_is_still_a_deletion() {
    let Some(srv) = Srv::start() else { return };
    let (a, _b) = synced_pair(&srv);
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "calendar", "hide_done": false}}));
    let ra = a.sync(false, true);
    assert_eq!(ra.deleted_remote, 1, "{ra:?}");
}

/// 앱의 메모 영구 삭제 표시는 디자이너 엔진이 읽는 자리(`hub/` 앞머리가 붙은 경로, 디자이너 상태 폴더의 purged.json)에도 남는다 —
/// 안 그러면 휴지통을 한 주기 안에 비울 때 '한꺼번에 사라짐'으로 멈춘다(옛 허브 엔진 고침 3 이 디자이너에서 되살아난 것)
#[test]
fn app_purge_marks_reach_the_designer_engine_with_the_hub_prefix() {
    use drawbom_core::todosync::designer as D;
    use drawbom_core::todosync::{note_memo_purged_at, VaultMode};
    let Some(srv) = Srv::start() else { return };
    let a = Dev::new(&srv, "pc-a"); // 옛 허브 동기화는 연결하지 않은 PC(자료 폴더만 쓴다)
    for i in 0..4 {
        memo(&a, &format!("m{i}"), &format!("메모 {i}"), false);
    }
    let p = des_paths(&srv, "pc-a", &a);
    D::connect(&p, VaultMode::Create, &srv.base, &srv.code(), PW, "pc-a").unwrap();
    D::sync(&p, None).unwrap();
    for i in 0..3 {
        fs::remove_file(a.env.data_dir.join(format!("todo_notes/m{i}.json"))).unwrap();
        note_memo_purged_at(&format!("m{i}"), &p.old_sync, &p.sync_dir);
    }
    let r = D::sync(&p, None).unwrap_or_else(|e| panic!("멈췄다: {:?} {}", e.kind, e.msg));
    assert_eq!(r.deleted_remote, 3, "{r:?}");
    assert!(!p.sync_dir.join("purged.json").exists(), "처리한 표시는 올린 뒤 지운다");
    // 표시 없이 같은 모양으로 사라지면 여전히 멈춘다
    for i in 0..3 {
        memo(&a, &format!("k{i}"), &format!("남길 {i}"), false);
    }
    D::sync(&p, None).unwrap();
    for i in 0..3 {
        fs::remove_file(a.env.data_dir.join(format!("todo_notes/k{i}.json"))).unwrap();
    }
    assert_eq!(D::sync(&p, None).unwrap_err().kind, ErrKind::MassDelete);
}

/// 설정 섹션이 한꺼번에 사라져 멈추면 안내는 할 일 자료 폴더가 아니라 **설정 파일**을 가리킨다(두 갈래를 가려 말한다)
#[test]
fn settings_halt_text_points_at_the_settings_file_and_todo_halt_at_the_data_folder() {
    let Some(srv) = Srv::start() else { return };
    let a = Des::new(&srv, "pc-a");
    a.put_settings(&json!({"schema": schema(), "todo": {"page": "calendar"}, "ui": {"font_scale": 1.25}, "clock": {"mode": "digital"}}));
    a.connect(&srv, true, true).unwrap();
    a.sync(true, true);
    a.put_settings(&json!({"schema": schema()})); // 섹션 셋이 한꺼번에 사라졌다
    let e = try_sync_both(&a).expect_err("멈춰야 한다");
    assert_eq!(e.kind, ErrKind::MassDelete);
    let (file, dir) = (a.settings.display().to_string(), a.dev.env.data_dir.display().to_string());
    assert!(e.msg.contains("허브 설정 3개 중 3개"), "{}", e.msg);
    assert!(e.msg.contains(&file), "설정 파일 자리를 알려야 한다: {}", e.msg);
    assert!(!e.msg.contains(&dir), "할 일 자료 폴더를 가리키면 안 된다: {}", e.msg);
    assert!(e.msg.contains("설정 파일"), "{}", e.msg);

    // 할 일 쪽은 그대로 자료 폴더를 가리킨다
    let srv2 = Srv::start().unwrap();
    let b2 = Des::new(&srv2, "pc-b");
    for i in 0..4 {
        memo(&b2.dev, &format!("m{i}"), &format!("메모 {i}"), false);
    }
    b2.connect(&srv2, true, false).unwrap();
    b2.sync(true, false);
    for i in 0..3 {
        fs::remove_file(b2.dev.env.data_dir.join(format!("todo_notes/m{i}.json"))).unwrap();
    }
    let e = sync_once_with(&b2.dev.env, &b2.spec(true, false)).expect_err("멈춰야 한다");
    assert!(e.msg.contains(&b2.dev.env.data_dir.display().to_string()) && !e.msg.contains("설정 파일"), "{}", e.msg);
}

fn try_sync_both(d: &Des) -> Result<Report, drawbom_core::todosync::SyncError> {
    sync_once_with(&d.dev.env, &d.spec(true, true))
}

/// 연결 때 끄지 못한 옛 허브 동기화는 디자이너 안에서 다시 끌 수 있다(`turn_off_old` — 설정 탭 [옛 허브 동기화 끊기]) — 남은 게 없으면 `None`
#[test]
fn a_left_over_old_sync_can_be_turned_off_again_from_the_designer() {
    use drawbom_core::todosync::designer::{self as D, OldSync};
    use drawbom_core::todosync::VaultMode;
    let Some(old_srv) = Srv::start() else { return };
    let Some(new_srv) = Srv::start() else { return };
    let a = Dev::new(&old_srv, "pc-a");
    let p = des_paths(&new_srv, "pc-a", &a);
    assert_eq!(D::connect(&p, VaultMode::Create, &new_srv.base, &new_srv.code(), PW, "pc-a").unwrap(), OldSync::None);
    assert_eq!(D::turn_off_old(&p), OldSync::None, "남은 옛 연결이 없으면 할 일이 없다");
    // 끄지 못해 남았다고 치고 옛 연결을 되살린다
    a.connect(&old_srv, PW).unwrap();
    assert!(D::old_sync_present(&p));
    assert_eq!(D::state(&p).unwrap()["old_sync"], json!(true), "화면이 [끊기] 단추를 보이는 근거");
    assert_eq!(D::turn_off_old(&p), OldSync::Off);
    assert!(!D::old_sync_present(&p));
    assert_eq!(D::state(&p).unwrap()["old_sync"], json!(false));
    assert!(D::state(&p).unwrap()["configured"].as_bool().unwrap(), "디자이너 연결은 그대로");
}

// ---------- 4c: 디자이너 안 노트 영역(R0739) — Rust 엔진(허브 영역)·노트 SyncClient·agent_sync 가 한 볼트를 맞춘다 ----------

/// 노트 쪽 시험 도우미(`apps/note/tests/js/designer_e2e.mjs`) 위치 — 이 저장소 안
fn note_driver() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../note/tests/js/designer_e2e.mjs")
}

/// node 로 도우미의 한 단계를 돌린다. 인자·결과는 JSON. node 가 없으면 `TODOSYNC_E2E=skip` 일 때만 건너뛴다(None)
fn node_phase(tmp: &Path, phase: &str, args: Value) -> Option<Value> {
    if Command::new("node").arg("--version").output().is_err() {
        if std::env::var("TODOSYNC_E2E").is_ok_and(|v| v == "skip") {
            eprintln!("건너뜀(TODOSYNC_E2E=skip): node 가 없어요");
            return None;
        }
        panic!("node 를 못 찾았어요 — 노트 쪽 종단 시험에 필요해요(없는 PC 에서 건너뛰려면 TODOSYNC_E2E=skip).");
    }
    fs::create_dir_all(tmp).unwrap();
    let n = fs::read_dir(tmp).map(|d| d.count()).unwrap_or(0);
    let f = tmp.join(format!("args-{n}-{phase}.json"));
    fs::write(&f, serde_json::to_vec(&args).unwrap()).unwrap();
    let out = Command::new("node").arg(note_driver()).arg(phase).arg(&f).output().expect("node 실행");
    assert!(out.status.success(), "노트 쪽 {phase} 단계 실패:\n{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let line = String::from_utf8_lossy(&out.stdout).lines().last().unwrap_or("").to_string();
    Some(serde_json::from_str(&line).unwrap_or_else(|e| panic!("노트 쪽 {phase} 결과를 읽지 못했어요({e}): {line}")))
}

fn sorted(v: &[&str]) -> Vec<String> {
    let mut o: Vec<String> = v.iter().map(|s| s.to_string()).collect();
    o.sort();
    o
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

/// 서버에 있는 항목의 풀어 본 경로 목록(정렬) — 노트 쪽 도우미가 열쇠로 푼 것
fn wire_paths(inv: &Value) -> Vec<String> {
    let mut v: Vec<String> = inv["entries"].as_array().unwrap().iter().filter(|e| e["deleted"].is_null() || e["deleted"] == json!(false)).map(|e| e["path"].as_str().unwrap_or("?").to_string()).collect();
    v.sort();
    v
}

/// 한 서버·한 볼트·한 기기 키 위에서: Rust 엔진(hub/)·노트 SyncClient(note/)·agent_sync(note/)가 서로의 영역 파일을 쓰지 않고 맞춘다
#[test]
fn designer_note_area_shares_one_vault_with_the_hub_engine_and_agent_sync() {
    use drawbom_core::todosync::designer as D;
    use drawbom_core::todosync::VaultMode;
    let Some(srv) = Srv::start() else { return };
    let tmp = srv.root.path().join("node-args");
    let old = Dev::new(&srv, "pc-d");
    let p = des_paths(&srv, "pc-d", &old);
    fs::write(&p.settings_file, serde_json::to_string_pretty(&json!({"schema": schema(), "todo": {"page": "calendar"}})).unwrap()).unwrap();
    let task = old.new_task("허브 할 일 하나", "2026-12-10T10:00:00");
    D::connect(&p, VaultMode::Create, &srv.base, &srv.code(), PW, "pc-d").unwrap();
    assert!(D::areas(&p).note, "노트 스위치는 연결 때 켬");
    let r = D::sync(&p, None).unwrap();
    assert!(r.pushed >= 2, "허브 할 일·설정이 올라간다: {r:?}");

    // ① 노트 탭(PC 의 노트 A): sync_link 값으로 area:"note" 클라이언트. 4c 는 패드 문서도 옛 노트 동기화처럼 그대로 올린다(제외는 4d)
    let link = D::link(&p, "note", None).unwrap();
    assert_eq!(link["linked"], json!(true));
    let vault_a = srv.root.path().join("vault-a");
    let writes = json!([["노트/첫 노트.md", "첫 노트 본문"], ["메모.md", "메모 본문"], ["패드/계산서.odpad", "패드 문서"], ["패드/계산서.odpad.assets/그림.png", "그림"]]);
    let Some(ra) = node_phase(&tmp, "client", json!({"link": link, "vault": vault_a, "stateDir": srv.root.path().join("state-a"), "writes": writes})) else { return };
    assert_eq!(strs(&ra["pushedPaths"]), sorted(&["노트/첫 노트.md", "메모.md", "패드/계산서.odpad", "패드/계산서.odpad.assets/그림.png"]), "패드 문서도 올린다(4d 전에는 패드 영역이 없다)");
    assert_eq!((ra["pulled"].clone(), ra["skipped"].clone(), ra["undecryptable"].clone(), ra["conflicts"].clone()), (json!(0), json!(0), json!(0), json!(0)), "허브 항목은 조용히 건너뛴다(건너뜀 칸에도 안 센다): {ra}");
    let inv = wire_paths(&ra["inventory"]);
    let hub_n = inv.iter().filter(|x| x.starts_with("hub/")).count();
    let note_n = inv.iter().filter(|x| x.starts_with("note/")).count();
    assert!(hub_n >= 2 && note_n == 4 && hub_n + note_n == inv.len(), "서버에는 hub/·note/ 앞머리 경로만 있다: {inv:?}");
    assert!(ra["inventory"]["entries"].as_array().unwrap().iter().all(|e| e["idOk"] == json!(true)), "파일 id 는 선 위 경로의 pathId");
    assert_eq!(strs(&ra["files"]), sorted(&["노트/첫 노트.md", "메모.md", "패드/계산서.odpad", "패드/계산서.odpad.assets/그림.png"]), "노트 볼트에는 허브 파일이 안 온다");

    // ② Rust 엔진이 다시 맞춘다: 노트 항목은 받지도 지우지도 않고 '건너뜀' 에도 안 센다. 허브 자료 폴더에 노트 글이 없다
    let before_hub = {
        let mut v = vec![];
        all_files(&old.env.data_dir, &mut v);
        v.sort();
        v
    };
    let r = D::sync(&p, None).unwrap();
    assert_eq!((r.pulled, r.deleted_local, r.skipped, r.conflicts.len()), (0, 0, 0, 0), "허브 엔진이 노트 항목을 받거나 지우거나 건너뜀으로 세지 않는다: {r:?}");
    let after_hub = {
        let mut v = vec![];
        all_files(&old.env.data_dir, &mut v);
        v.sort();
        v
    };
    assert_eq!(before_hub, after_hub, "허브 자료 폴더에 노트 파일이 생기지 않는다");
    assert!(after_hub.iter().all(|f| !f.to_string_lossy().contains("첫 노트") && !f.to_string_lossy().contains("메모")));
    assert_eq!(old.title(&task), "허브 할 일 하나");
    assert!(!p.settings_file.parent().unwrap().join("노트").exists());

    // ③ agent_sync --area note 로 둘째 노트 볼트 B 를 맞춘다(이 PC 가 아닌 동기화 서버 에이전트 역할): enroll → sync, 허브 파일은 안 온다
    let home = srv.root.path().join("agent-home");
    let vault_b = srv.root.path().join("vault-b");
    let e = node_phase(&tmp, "agent", json!({"action": "enroll", "server": srv.base, "name": "에이전트", "home": home, "vault": vault_b, "password": PW})).unwrap();
    assert_eq!(e["area"], json!("note"));
    let rb = node_phase(&tmp, "agent", json!({"action": "sync", "home": home, "vault": vault_b})).unwrap();
    assert_eq!((rb["pulled"].clone(), rb["pushed"].clone(), rb["skipped"].clone(), rb["undecryptable"].clone()), (json!(4), json!(0), json!(0), json!(0)), "{rb}");
    assert_eq!(strs(&rb["files"]), sorted(&["노트/첫 노트.md", "메모.md", "패드/계산서.odpad", "패드/계산서.odpad.assets/그림.png"]), "B 에는 노트 영역 파일뿐 — hub/ 파일 없음");
    // B 가 고치고 새로 만든다 → 올라간다
    let rb2 = node_phase(&tmp, "agent", json!({"action": "sync", "home": home, "vault": vault_b, "writes": [["메모.md", "메모 본문 — B 가 고침"], ["B 가 만든.md", "새 글"]]})).unwrap();
    assert_eq!(rb2["pushed"], json!(2), "{rb2}");

    // ④ A 가 받는다. A 가 노트 하나를 지우고 B 가 받아 지운다. 판 기록·지운 파일 목록·되살리기도 note/ 앞머리를 떼고 보인다
    let ra2 = node_phase(&tmp, "client", json!({"link": D::link(&p, "note", None).unwrap(), "vault": vault_a, "stateDir": srv.root.path().join("state-a"), "removes": ["노트/첫 노트.md"], "history": "메모.md"})).unwrap();
    assert_eq!(ra2["pulled"], json!(2), "{ra2}");
    assert_eq!(ra2["deletedRemote"], json!(1), "{ra2}");
    assert_eq!(ra2["oldestText"], json!("메모 본문"), "판 기록에서 첫 판을 note/ 앞머리로 찾아 받는다");
    let rb3 = node_phase(&tmp, "agent", json!({"action": "sync", "home": home, "vault": vault_b})).unwrap();
    assert!(!strs(&rb3["files"]).contains(&"노트/첫 노트.md".to_string()), "지움이 B 에도 간다: {rb3}");
    let ra3 = node_phase(&tmp, "client", json!({"link": D::link(&p, "note", None).unwrap(), "vault": vault_a, "stateDir": srv.root.path().join("state-a"), "deleted": true, "restore": "노트/첫 노트.md"})).unwrap();
    assert_eq!(strs(&ra3["deleted"]), ["노트/첫 노트.md"], "지운 파일 목록은 노트 영역만");
    assert_eq!(ra3["restoredText"], json!("첫 노트 본문"));

    // ⑤ Rust 엔진이 한 번 더: 허브 영역은 그대로, 노트 쪽 지움·고침을 건드리지 않는다. 설정·할 일은 서버와 같다
    let r = D::sync(&p, None).unwrap();
    assert_eq!((r.pulled, r.deleted_local, r.deleted_remote, r.skipped), (0, 0, 0, 0), "{r:?}");
    assert_eq!(old.title(&task), "허브 할 일 하나");
    let rfin = node_phase(&tmp, "client", json!({"link": D::link(&p, "note", None).unwrap(), "vault": vault_a, "stateDir": srv.root.path().join("state-a")})).unwrap();
    let fin = wire_paths(&rfin["inventory"]);
    assert!(fin.iter().any(|x| x.starts_with("hub/")) && fin.iter().all(|x| x.starts_with("hub/") || x.starts_with("note/")), "{fin:?}");
    // 서버 파일에 평문이 없다(할 일 제목·노트 본문·노트 경로)
    assert_no_plaintext(&srv, &["허브 할 일 하나", "첫 노트 본문", "메모 본문", "B 가 만든", "새 글"]);
}

/// 노트 스위치를 끄면 sync_link 가 접속 정보를 주지 않고(연결·스위치 상태에 따라 사유가 갈린다), 열쇠 모양은 폰 4e 도 쓴다(4d 가 pad_skip 하나를 더함)
#[test]
fn designer_link_follows_connection_and_note_switch() {
    use drawbom_core::todosync::designer as D;
    use drawbom_core::todosync::VaultMode;
    let Some(srv) = Srv::start() else { return };
    let old = Dev::new(&srv, "pc-d");
    let p = des_paths(&srv, "pc-d", &old);
    assert_eq!(D::link(&p, "note", None).unwrap(), json!({"linked": false, "reason": "not_connected"}));
    assert_eq!(D::link(&p, "pad", None).unwrap(), json!({"linked": false, "reason": "unknown_area"}));
    D::connect(&p, VaultMode::Create, &srv.base, &srv.code(), PW, "pc-d").unwrap();
    let l = D::link(&p, "note", None).unwrap();
    let mut keys: Vec<&str> = l.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["area", "auto", "check", "device_id", "device_key", "device_name", "keys", "linked", "pad_skip", "server"], "pad_skip 은 4d 에서 더한 열쇠(없으면 null) — 폰 4e 는 모르는 열쇠를 무시한다");
    assert_eq!((l["server"].clone(), l["area"].clone(), l["check"].clone()), (json!(srv.base), json!("note"), json!("ergo-designer-vault-check-v1")));
    assert_eq!(drawbom_core::todosync::crypto::b64_decode(l["keys"].as_str().unwrap()).unwrap().len(), 64, "열쇠는 64바이트(앞 32 내용 · 뒤 32 이름)");
    // 스위치 끔 → area_off, 다른 영역 스위치는 그대로, 다시 켬 → 접속 정보
    D::set_areas(&p, D::Areas { note: false, ..D::areas(&p) }).unwrap();
    assert_eq!(D::link(&p, "note", None).unwrap(), json!({"linked": false, "reason": "area_off"}));
    assert_eq!(D::areas(&p), D::Areas { hub_todo: true, hub_settings: true, note: false, pad_docs: true, pad_lib: true, settings: true });
    D::set_areas(&p, D::Areas { note: true, ..D::areas(&p) }).unwrap();
    assert_eq!(D::link(&p, "note", None).unwrap()["linked"], json!(true));
    // 4b 로 연결한 PC(설정에 note 칸이 없음)가 4c 로 올라오면 노트는 꺼짐 — 설정 탭에서 사용자가 켜야 접속 정보가 나간다
    let cfg_file = p.sync_dir.join("config.json");
    let mut cfg: Value = serde_json::from_slice(&fs::read(&cfg_file).unwrap()).unwrap();
    cfg["areas"].as_object_mut().unwrap().remove("note");
    fs::write(&cfg_file, serde_json::to_vec(&cfg).unwrap()).unwrap();
    assert_eq!(D::link(&p, "note", None).unwrap(), json!({"linked": false, "reason": "area_off"}), "note 칸 없는 옛 설정은 꺼짐");
    assert_eq!(D::state(&p).unwrap()["areas"]["note"], json!(false));
    D::set_areas(&p, D::Areas { note: true, ..D::areas(&p) }).unwrap();
    assert_eq!(D::link(&p, "note", None).unwrap()["linked"], json!(true), "사용자가 켜면 접속 정보");
    // 연결을 끊으면 다시 not_connected
    D::disconnect_all(&p).unwrap();
    assert_eq!(D::link(&p, "note", None).unwrap()["reason"], json!("not_connected"));
}

/// 옛 노트 볼트: 디자이너 Rust 엔진·노트 영역 클라이언트·agent_sync --area note 모두 거절하고 서버에 아무것도 올리지 않는다.
/// 옮기기 전 옛 단독판은 옛 서버로 올리고, 옮긴 뒤에는 올리지 않으며(볼트 바이트 같음), 되돌리면 다시 올린다
#[test]
fn old_note_vault_is_refused_and_moving_the_old_sync_is_reversible() {
    use drawbom_core::todosync::designer as D;
    use drawbom_core::todosync::VaultMode;
    let Some(srv) = Srv::start() else { return };
    let tmp = srv.root.path().join("node-args");
    let Some(set) = node_phase(&tmp, "old-setup", json!({"server": srv.base})) else { return };
    // Rust 엔진: 옛 노트 볼트에는 안 붙는다 — 저장·표식 없음
    let old = Dev::new(&srv, "pc-d");
    let p = des_paths(&srv, "pc-d", &old);
    let e = D::connect(&p, VaultMode::Join, &srv.base, &srv.code(), PW, "pc-d").expect_err("옛 노트 볼트에는 붙지 않는다");
    assert!(e.msg.contains("다른 앱(ErgoNote)"), "{e}");
    assert!(!p.sync_dir.join("secret.json").exists() && !p.sync_dir.join("config.json").exists());
    // 노트 영역 클라이언트·agent 거절, 옮기기·되돌리기
    let out = node_phase(&tmp, "old", json!({"server": srv.base, "deviceKey": set["deviceKey"], "deviceId": set["deviceId"], "dir": srv.root.path().join("old-note")})).unwrap();
    assert_eq!(out["ok"], json!(true));
    assert_eq!((out["afterMove"].clone(), out["afterRestore"].clone()), (out["n1"].clone(), json!(out["n1"].as_i64().unwrap() + 1)), "{out}");
}

/// agent_sync --area note: 큰 볼트가 비어 보이면 멈추고 `--confirm-deletes` 로 한 번만 풀며(명령줄 안내 글), 등록이 늦게 실패해도 conf.json·열쇠·서버 기기를 남기지 않는다
#[test]
fn agent_sync_confirm_deletes_and_a_late_enroll_failure_leave_nothing_behind() {
    use drawbom_core::todosync::designer as D;
    use drawbom_core::todosync::VaultMode;
    let Some(srv) = Srv::start() else { return };
    let tmp = srv.root.path().join("node-args");
    let old = Dev::new(&srv, "pc-d");
    let p = des_paths(&srv, "pc-d", &old);
    D::connect(&p, VaultMode::Create, &srv.base, &srv.code(), PW, "pc-d").unwrap();
    let link = D::link(&p, "note", None).unwrap();
    let key = link["device_key"].as_str().unwrap().to_string();
    let home = srv.root.path().join("agent-home");
    let vault = srv.root.path().join("agent-vault");
    // 늦게 실패하는 등록(볼트 폴더를 만들 수 없음) — 아무것도 남기지 않는다
    let Some(_) = node_phase(&tmp, "agent", json!({"action": "enroll-fails-late", "server": srv.base, "name": "에이전트", "home": srv.root.path().join("agent-late"), "vault": srv.root.path().join("late/v"), "deviceKey": key, "password": PW})) else { return };
    // 등록 → 24개 올림 → 20개 지움은 멈춤 → --confirm-deletes 로 한 번 통과
    node_phase(&tmp, "agent", json!({"action": "enroll", "server": srv.base, "name": "에이전트", "home": home, "vault": vault, "password": PW})).unwrap();
    let r = node_phase(&tmp, "agent", json!({"action": "mass", "server": srv.base, "deviceKey": key, "home": home, "vault": vault})).unwrap();
    assert_eq!(r["ok"], json!(true));
    // 허브 엔진은 그동안의 노트 지움·올림에 영향받지 않는다
    let rep = D::sync(&p, None).unwrap();
    assert_eq!((rep.pulled, rep.deleted_local, rep.skipped), (0, 0, 0), "{rep:?}");
}

// ---------- 패드 영역(R0739 4d): 계산서 폴더(`pad/docs/`)·앱 자료(`pad/lib/`) ----------

use std::sync::{Arc, Mutex};

use drawbom_core::todosync::designer::{self as D, Areas, Paths};
use drawbom_core::todosync::padarea::OpenCheck;
use drawbom_core::todosync::{confirm_deletes_with, SyncError};

/// 패드를 쓰는 기기 — 계산서 폴더·앱 자료 폴더·'열려 있는 파일' 목록을 이 시험이 쥔다. 엔진은 껍데기와 같은 `designer::spec` 으로 만든다(허브 갈래는 끈다)
struct PadDev {
    dev: Dev,
    docs: PathBuf,
    base: PathBuf,
    open: Arc<Mutex<Vec<PathBuf>>>,
}

impl PadDev {
    fn new(srv: &Srv, name: &str) -> PadDev {
        let dev = Dev::new(srv, name);
        let (docs, base) = (srv.root.path().join(name).join("패드"), srv.root.path().join(name).join("앱자료"));
        fs::create_dir_all(&docs).unwrap();
        PadDev { dev, docs, base, open: Arc::default() }
    }

    fn paths(&self) -> Paths {
        let open = self.open.clone();
        Paths {
            sync_dir: self.dev.env.state_dir.clone(),
            todo_dir: self.dev.env.data_dir.clone(),
            settings_file: self.dev.env.data_dir.join("settings.json"),
            old_sync: self.dev.env.clone(),
            pad_docs: Some(self.docs.clone()),
            pad_base: Some(self.base.clone()),
            pad_open: Some(OpenCheck::new(move |p: &Path| open.lock().unwrap().iter().any(|o| o == p))),
            pad_hold: None,
            settings: Default::default(),
        }
    }

    fn spec(&self, docs: bool, lib: bool) -> Spec {
        D::spec(&self.paths(), Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: docs, pad_lib: lib, settings: false }, None)
    }

    fn connect(&self, srv: &Srv, docs: bool, lib: bool) {
        connect_with(&self.dev.env, &self.spec(docs, lib), &srv.base, &srv.code(), PW, &self.dev.name).unwrap();
    }

    fn try_sync(&self, docs: bool, lib: bool) -> Result<Report, SyncError> {
        sync_once_with(&self.dev.env, &self.spec(docs, lib))
    }

    fn sync(&self, docs: bool, lib: bool) -> Report {
        self.try_sync(docs, lib).unwrap_or_else(|e| panic!("{} 동기화 실패: {:?} {}", self.dev.name, e.kind, e.msg))
    }

    fn put_docs(&self, rel: &str, bytes: &[u8]) {
        put_at(&self.docs, rel, bytes);
    }

    fn put_lib(&self, rel: &str, bytes: &[u8]) {
        put_at(&self.base, rel, bytes);
    }

    fn doc(&self, rel: &str) -> Option<Vec<u8>> {
        fs::read(self.docs.join(rel)).ok()
    }

    fn lib(&self, rel: &str) -> Option<Vec<u8>> {
        fs::read(self.base.join(rel)).ok()
    }

    /// 계산서 폴더 안 파일 이름들(정렬, 숨김 폴더 포함 — 휴지통 확인용)
    fn doc_names(&self) -> Vec<String> {
        let mut v = Vec::new();
        names_in(&self.docs, "", &mut v);
        v.sort();
        v
    }

    fn set_open(&self, rels: &[&str]) {
        *self.open.lock().unwrap() = rels.iter().map(|r| self.docs.join(r)).collect();
    }
}

fn put_at(root: &Path, rel: &str, bytes: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn names_in(dir: &Path, rel: &str, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let name = format!("{rel}{}", e.file_name().to_string_lossy());
        if e.file_type().unwrap().is_dir() {
            names_in(&e.path(), &format!("{name}/"), out);
        } else {
            out.push(name);
        }
    }
}

/// 계산서 파일처럼 보이는 바이트 — JSON 이 아니고 BOM·NUL·CRLF·한글이 섞여도 한 바이트도 다르면 안 된다
fn sheet_bytes(tag: &str) -> Vec<u8> {
    let mut v = b"\xEF\xBB\xBF{\"odpad\":1,\"tag\":\"".to_vec();
    v.extend(tag.as_bytes());
    v.extend(b"\"}\r\n\0\xFF\xFE");
    v
}

fn asset_name(stem: &str, c: char) -> String {
    format!("{stem}.assets/{}", c.to_string().repeat(64))
}

/// 두 기기가 계산서(하위 폴더·그림 자산 포함)·표·서식·내 선정기를 바이트 그대로 주고받고, 팩·믿는 키·저널·화면 상태·휴지통·밖 파일은 어느 쪽에도 가지 않는다
#[test]
fn two_devices_exchange_sheets_tables_templates_and_my_selectors_and_nothing_else() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    let img = asset_name("보 해석", 'a');
    let sent: Vec<(&str, Vec<u8>)> = vec![("보 해석.odpad", sheet_bytes("보")), ("하위/폴더/기둥 (1).mdproj", sheet_bytes("기둥")), ("프로젝트/보드.odboard", sheet_bytes("보드")), (&img, vec![0, 1, 2, 255, 254])];
    for (r, c) in &sent {
        a.put_docs(r, c);
    }
    // 가지 않는 것들(판 파일 `.odboard` 의 저널 포함) — 저널·결과 파일·휴지통·점 폴더·임시 파일·밖 확장자·해시 아닌 자산 이름
    for (r, c) in [("보 해석.odpad.journal", "저널"), ("프로젝트/보드.odboard.journal", "보드 저널"), ("보 해석.results.json", "{}"), (".trash/옛.odpad", "t"), (".ergo/x.odpad", "e"), ("메모.md", "m"), ("보 해석.assets/not-a-hash.png", "p"), (".보.odpad.11111111-2222-3333-4444-555555555555.odtmp", "tmp")] {
        a.put_docs(r, c.as_bytes());
    }
    let lib: Vec<(&str, Vec<u8>)> = vec![
        ("library/재료.csv", "이름,값\n강,210\n".as_bytes().to_vec()),
        ("library/강재/H형강.csv", "a,b\n".as_bytes().to_vec()),
        ("templates/보 서식.odpad", sheet_bytes("서식")),
        ("mysel/my-sel.mdsel", b"{\"mdsel\":1}".to_vec()),
        ("mysel/my-sel/pdf/카탈로그.pdf", b"%PDF-1.7\0\xFF".to_vec()),
    ];
    for (r, c) in &lib {
        a.put_lib(r, c);
    }
    for (r, c) in [("packs/x.pack", "팩"), ("trusted_keys.json", "[]"), ("journals/a.journal", "저널"), ("mysel/replaced/my-sel_1.mdsel", "밀려난"), ("books_state.json", "{}"), ("window_state.json", "{}")] {
        a.put_lib(r, c.as_bytes());
    }
    a.connect(&srv, true, true);
    b.connect(&srv, true, true);
    let ra = a.sync(true, true);
    assert_eq!(ra.pushed, (sent.len() + lib.len()) as u32, "{ra:?}");
    let rb = b.sync(true, true);
    assert_eq!(rb.pulled, (sent.len() + lib.len()) as u32, "{rb:?}");
    for (r, c) in &sent {
        assert_eq!(b.doc(r).as_ref(), Some(c), "계산서 {r} 가 바이트 그대로가 아니에요");
    }
    for (r, c) in &lib {
        assert_eq!(b.lib(r).as_ref(), Some(c), "앱 자료 {r} 가 바이트 그대로가 아니에요");
    }
    assert_eq!(b.doc_names(), {
        let mut v: Vec<String> = sent.iter().map(|(r, _)| r.to_string()).collect();
        v.sort();
        v
    }, "받은 쪽에는 올린 계산서 파일만 있다(저널·휴지통·밖 파일은 없다)");
    for no in ["packs/x.pack", "trusted_keys.json", "journals/a.journal", "mysel/replaced/my-sel_1.mdsel", "books_state.json", "window_state.json"] {
        assert!(b.lib(no).is_none(), "{no} 는 기기 것이라 가면 안 돼요");
    }
    assert!(b.lib("mysel/replaced").is_none() || fs::read_dir(b.base.join("mysel/replaced")).unwrap().count() == 0);
    // 서버에는 암호문뿐 — 내용도 파일 이름도 평문으로 안 남는다
    assert_no_plaintext(&srv, &["보 해석", "이름,값", "카탈로그", "my-sel", "H형강", "%PDF-1.7", "저널"]);
    // 한쪽이 고치면 다른 쪽이 받는다, 새 파일·반대 방향도
    a.put_docs("보 해석.odpad", &sheet_bytes("보 둘째 판"));
    b.put_lib("library/재료.csv", "이름,값\n강,205\n".as_bytes());
    assert_eq!(a.sync(true, true).pushed, 1);
    assert_eq!(b.sync(true, true).pulled, 1);
    assert_eq!(b.doc("보 해석.odpad"), Some(sheet_bytes("보 둘째 판")));
    assert_eq!(a.sync(true, true).pulled, 1);
    assert_eq!(a.lib("library/재료.csv").as_deref(), Some("이름,값\n강,205\n".as_bytes()));
    assert!(!a.sync(true, true).changed() && !b.sync(true, true).changed(), "달라진 게 없으면 조용하다");
    assert!(fs::read_dir(&b.docs).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".odtmp")), "임시 파일이 남지 않는다");
}

/// 갈래 스위치(계산서 / 표·서식·내 선정기): 꺼 둔 갈래는 올리지도 받지도 않고, 새로 켜면 커서를 0 으로 돌려 서버의 것을 처음부터 견준다
#[test]
fn pad_switches_skip_the_off_scope_and_turning_one_on_recompares_from_cursor_zero() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("가.odpad", &sheet_bytes("가"));
    a.put_lib("templates/서식.odpad", &sheet_bytes("서식"));
    a.connect(&srv, true, true);
    b.connect(&srv, true, false); // 표·서식·내 선정기는 끈 채 연결
    a.sync(true, true);
    b.sync(true, false);
    assert!(b.doc("가.odpad").is_some() && b.lib("templates/서식.odpad").is_none(), "꺼 둔 갈래는 받지 않는다");
    // 꺼 둔 동안 B 가 자기 서식을 만들어도 올라가지 않는다
    b.put_lib("templates/비의.odpad", &sheet_bytes("비의"));
    b.sync(true, false);
    assert!(a.sync(true, true).pulled == 0 && a.lib("templates/비의.odpad").is_none(), "꺼 둔 갈래의 파일은 올라가지 않는다");
    // 켜면 서버에 이미 있던 서식을 처음부터 견주어 받고, 내 서식은 올린다
    let r = b.sync(true, true);
    assert_eq!(b.lib("templates/서식.odpad"), Some(sheet_bytes("서식")), "{r:?}");
    assert_eq!(r.pushed, 1, "{r:?}");
    a.sync(true, true);
    assert_eq!(a.lib("templates/비의.odpad"), Some(sheet_bytes("비의")));
    // 계산서 갈래를 끄면 계산서가 오가지 않는다 — 켜면 받는다
    a.put_docs("나.odpad", &sheet_bytes("나"));
    a.sync(true, true);
    b.sync(false, true);
    assert!(b.doc("나.odpad").is_none(), "계산서 갈래를 끄면 받지 않는다");
    b.sync(true, true);
    assert_eq!(b.doc("나.odpad"), Some(sheet_bytes("나")));
}

/// 두 기기가 같은 계산서를 고쳤다 — 원격 판을 받고 내 판은 `이름 (충돌 <기기> YYYY-MM-DD HH-MM).odpad` 로 옆에 남는다(그 사본도 다음 맞춤에 간다)
#[test]
fn both_edited_the_same_sheet_keeps_the_remote_and_my_version_as_a_conflict_copy_beside_it() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("하위/보.odpad", &sheet_bytes("처음"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    a.put_docs("하위/보.odpad", &sheet_bytes("A 판"));
    b.put_docs("하위/보.odpad", &sheet_bytes("B 판"));
    a.sync(true, false);
    let r = b.sync(true, false);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(b.doc("하위/보.odpad"), Some(sheet_bytes("A 판")), "원격 판을 받는다");
    let names = b.doc_names();
    let copy = names.iter().find(|n| n.starts_with("하위/보 (충돌 pc-b ") && n.ends_with(").odpad")).unwrap_or_else(|| panic!("충돌 사본이 없어요: {names:?}"));
    assert_eq!(b.doc(copy), Some(sheet_bytes("B 판")), "내 판은 사본에 그대로");
    let stamp = &copy["하위/보 (충돌 pc-b ".len()..copy.len() - ").odpad".len()];
    assert!(chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H-%M").is_ok(), "시각 꼴이 아니에요: {stamp}");
    // 사본도 계산서라 다음 맞춤에 A 에게 간다
    b.sync(true, false);
    a.sync(true, false);
    assert_eq!(a.doc(copy), Some(sheet_bytes("B 판")));
    // 같은 분에 또 충돌하면 사본 이름 끝에 번호를 붙여 앞의 사본을 덮지 않는다
    a.put_docs("하위/보.odpad", &sheet_bytes("A 둘째"));
    b.put_docs("하위/보.odpad", &sheet_bytes("B 둘째"));
    a.sync(true, false);
    b.sync(true, false);
    let all = b.doc_names();
    assert_eq!(all.iter().filter(|n| n.starts_with("하위/보 (충돌 pc-b ")).count(), 2, "{all:?}");
    assert_eq!(b.doc(copy), Some(sheet_bytes("B 판")), "첫 사본은 그대로");
}

/// 원격에서 지운 계산서는 지우지 않고 `<패드 폴더>/.trash/` 로 옮긴다 — 같은 이름을 또 지워도 앞의 것을 덮지 않는다
#[test]
fn a_remote_deletion_moves_the_sheet_to_the_trash_folder() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("하위/보.odpad", &sheet_bytes("1"));
    a.put_docs("남김.odpad", &sheet_bytes("남"));
    a.put_docs("둘.odpad", &sheet_bytes("둘"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    fs::remove_file(a.docs.join("하위/보.odpad")).unwrap();
    assert_eq!(a.sync(true, false).deleted_remote, 1);
    let r = b.sync(true, false);
    assert_eq!(r.deleted_local, 1, "{r:?}");
    assert!(b.doc("하위/보.odpad").is_none());
    assert_eq!(b.doc(".trash/하위/보.odpad"), Some(sheet_bytes("1")), "휴지통에 그대로");
    assert!(b.doc("남김.odpad").is_some());
    assert!(!fs::read_dir(b.docs.join(".trash/하위")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".conflict.json")));
    // 같은 이름을 다시 만들었다 지우면 휴지통에 두 개가 남는다
    a.put_docs("하위/보.odpad", &sheet_bytes("2"));
    a.sync(true, false);
    b.sync(true, false);
    fs::remove_file(a.docs.join("하위/보.odpad")).unwrap();
    a.sync(true, false);
    b.sync(true, false);
    let trash: Vec<String> = b.doc_names().into_iter().filter(|n| n.starts_with(".trash/하위/")).collect();
    assert_eq!(trash.len(), 2, "{trash:?}");
    assert_eq!(b.doc(".trash/하위/보.odpad"), Some(sheet_bytes("1")), "앞의 휴지통 파일은 그대로");
}

/// 열려 있는 계산서는 받지도 지우지도 않고 미룬다(서버 커서도 붙든다) — 닫은 뒤 다음 맞춤에서 받는다. 저널만 남은 계산서는 열림이 아니라 받는다(4d 결함 찾기 R4)
#[test]
fn an_open_sheet_is_deferred_and_received_once_it_is_closed() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("열림.odpad", &sheet_bytes("1"));
    a.put_docs("저널.odpad", &sheet_bytes("1"));
    a.put_docs("그냥.odpad", &sheet_bytes("1"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    // A 가 셋을 모두 고치고 B 는 하나를 열어 두고 하나는 복구 안 한 저널이 있다
    for r in ["열림.odpad", "저널.odpad", "그냥.odpad"] {
        a.put_docs(r, &sheet_bytes("2"));
    }
    a.sync(true, false);
    b.set_open(&["열림.odpad"]);
    b.put_docs("저널.odpad.journal", b"left");
    let r = b.sync(true, false);
    assert_eq!(b.doc("그냥.odpad"), Some(sheet_bytes("2")), "닫힌 것은 받는다");
    assert_eq!(b.doc("열림.odpad"), Some(sheet_bytes("1")), "열린 계산서는 덮지 않는다");
    assert_eq!(b.doc("저널.odpad"), Some(sheet_bytes("2")), "저널만 남은 계산서는 열림이 아니라 받는다(R4)");
    assert_eq!(b.doc("저널.odpad.journal"), Some(b"left".to_vec()), "남은 저널은 건드리지 않는다");
    assert_eq!(r.busy, ["pad/docs/열림.odpad"], "{r:?}");
    assert!(r.deferred.contains(&"pad/docs/열림.odpad".to_string()), "{r:?}");
    // 여러 번 맞춰도 미뤄 둔 채로 있다(받은 것은 판 번호로 건너뛴다)
    assert_eq!(b.sync(true, false).busy.len(), 1);
    // 닫으면 다음 맞춤에서 받는다 — 그 사이 커서가 앞서 가지 않았으니 서버 변경 목록에 그대로 있다
    b.set_open(&[]);
    let r = b.sync(true, false);
    assert!(r.busy.is_empty(), "{r:?}");
    assert_eq!((b.doc("열림.odpad"), b.doc("저널.odpad")), (Some(sheet_bytes("2")), Some(sheet_bytes("2"))));
    // 열린 계산서를 원격이 지웠을 때도 지우지 않고 미루고, 닫으면 휴지통으로 옮긴다
    fs::remove_file(a.docs.join("열림.odpad")).unwrap();
    a.sync(true, false);
    b.set_open(&["열림.odpad"]);
    assert_eq!(b.sync(true, false).deleted_local, 0);
    assert!(b.doc("열림.odpad").is_some());
    b.set_open(&[]);
    assert_eq!(b.sync(true, false).deleted_local, 1);
    assert!(b.doc(".trash/열림.odpad").is_some());
}

/// 열려 있는 계산서를 이 PC 가 고쳤고 원격도 고쳤으면(둘 다 바뀜) 열린 채로는 합치지 않고 미룬다 — 닫은 뒤 충돌 사본으로 남는다
#[test]
fn a_sheet_changed_on_both_sides_while_open_is_not_merged_until_closed() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("보.odpad", &sheet_bytes("0"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    a.put_docs("보.odpad", &sheet_bytes("A"));
    a.sync(true, false);
    b.put_docs("보.odpad", &sheet_bytes("B"));
    b.set_open(&["보.odpad"]);
    let r = b.sync(true, false);
    assert!(r.busy.contains(&"pad/docs/보.odpad".to_string()) && r.pushed == 0, "열린 채로 올리지도 합치지도 않는다: {r:?}");
    assert_eq!(b.doc("보.odpad"), Some(sheet_bytes("B")));
    b.set_open(&[]);
    let r = b.sync(true, false);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(b.doc("보.odpad"), Some(sheet_bytes("A")));
    assert!(b.doc_names().iter().any(|n| n.starts_with("보 (충돌 pc-b ")), "{:?}", b.doc_names());
}

/// 한 파일 20 MiB — 딱 20 MiB 는 가고 1바이트라도 크면 올리지도 받지도 않고 '큰 파일'로 알린다
#[test]
fn a_file_over_20_mib_is_not_uploaded_and_is_reported() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    const MIB20: usize = 20 * 1024 * 1024;
    let mut exact = vec![7u8; MIB20];
    exact[MIB20 - 1] = 9;
    a.put_docs("딱.odpad", &exact);
    a.put_docs("큼.odpad", &vec![1u8; MIB20 + 1]);
    a.put_docs("작음.odpad", b"small");
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    let r = a.sync(true, false);
    assert_eq!((r.pushed, r.oversize.clone(), r.broken.is_empty()), (2, vec!["pad/docs/큼.odpad".to_string()], true), "{r:?}");
    let r = b.sync(true, false);
    assert_eq!(r.pulled, 2, "{r:?}");
    assert!(b.doc("딱.odpad").as_deref() == Some(&exact[..]), "20 MiB 파일이 그대로 오지 않았어요");
    assert!(b.doc("큼.odpad").is_none());
    // 큰 파일은 계속 알리고, 줄이면 그때 올린다. 서버에서도 지워지지 않는다
    assert_eq!(a.sync(true, false).oversize.len(), 1);
    a.put_docs("큼.odpad", &vec![2u8; 1024]);
    assert_eq!(a.sync(true, false).pushed, 1);
    b.sync(true, false);
    assert_eq!(b.doc("큼.odpad"), Some(vec![2u8; 1024]));
}

/// 한꺼번에 사라짐: 계산서는 노트 규칙(옮김은 사라짐에서 뺌, 20개 미만은 전부 사라질 때만, 20개 이상은 절반 넘게), 표·서식·내 선정기는 허브 규칙(3개 이상에서 절반 넘게)
#[test]
fn mass_delete_uses_the_note_rule_for_sheets_and_the_hub_rule_for_tables() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 0..12 {
        a.put_docs(&format!("묶음/s{i:02}.odpad"), &sheet_bytes(&format!("s{i}")));
    }
    for i in 0..4 {
        a.put_lib(&format!("library/t{i}.csv"), format!("a,b\n{i},1\n").as_bytes());
    }
    a.connect(&srv, true, true);
    b.connect(&srv, true, true);
    a.sync(true, true);
    b.sync(true, true);
    // 폴더를 옮겨 이름만 바꾸면(내용 같음) 12개 전부 '사라진 듯' 보이지만 옮김이라 멈추지 않는다
    fs::rename(a.docs.join("묶음"), a.docs.join("새 이름")).unwrap();
    let r = a.sync(true, true);
    assert_eq!((r.pushed, r.deleted_remote), (12, 12), "옮김은 새 경로 올림 + 옛 경로 지움: {r:?}");
    b.sync(true, true);
    assert!(b.doc("새 이름/s00.odpad").is_some() && b.doc("묶음/s00.odpad").is_none());
    assert_eq!(b.doc_names().iter().filter(|n| n.starts_with(".trash/묶음/")).count(), 12, "옛 경로 쪽은 휴지통으로");
    // 계산서가 20개 미만이면 전부 사라질 때만 멈춘다 — 11/12 사라짐은 지나가고
    for i in 0..11 {
        fs::remove_file(a.docs.join(format!("새 이름/s{i:02}.odpad"))).unwrap();
    }
    let r = a.sync(true, true);
    assert_eq!(r.deleted_remote, 11, "노트 규칙: 20개 미만은 전부 사라질 때만 멈춘다: {r:?}");
    // 남은 하나까지 전부 사라지면 멈춘다(1개만 알던 때는 검사 없음 — 그래서 먼저 여럿으로 채운다)
    for i in 0..5 {
        a.put_docs(&format!("다시/d{i}.odpad"), &sheet_bytes(&format!("d{i}")));
    }
    a.sync(true, true);
    fs::remove_dir_all(a.docs.join("다시")).unwrap();
    fs::remove_dir_all(a.docs.join("새 이름")).unwrap(); // 알던 6개가 전부 사라진다
    let e = a.try_sync(true, true).expect_err("전부 사라지면 멈춘다");
    assert_eq!(e.kind, ErrKind::MassDelete, "{e:?}");
    assert!(e.msg.contains("패드 계산서"), "{}", e.msg);
    // 표는 허브 규칙 — 4개 중 3개가 사라지면(절반 넘게) 멈춘다
    for i in 0..3 {
        fs::remove_file(a.base.join(format!("library/t{i}.csv"))).unwrap();
    }
    fs::create_dir_all(a.docs.join("다시")).unwrap();
    for i in 0..5 {
        a.put_docs(&format!("다시/d{i}.odpad"), &sheet_bytes(&format!("d{i}")));
    }
    let e = a.try_sync(true, true).expect_err("표 3/4 사라짐은 멈춘다");
    assert_eq!(e.kind, ErrKind::MassDelete);
    assert!(e.msg.contains("표 라이브러리"), "{}", e.msg);
    // 서버의 것은 그대로, 사용자가 확인하면 한 번 올라간다
    assert!(b.try_sync(true, true).is_ok());
    assert!(b.lib("library/t0.csv").is_some());
    let r = confirm_deletes_with(&a.dev.env, &a.spec(true, true)).unwrap();
    assert_eq!(r.deleted_remote, 3 + 1, "표 셋 + 안 다시 만든 계산서 하나: {r:?}");
}

/// 폴더를 바꾸거나(다른 폴더로) 켜고 끄면 옛 기록을 버리고 처음부터 견준다 — 옛 폴더의 파일을 '지워짐'으로 서버에서 지우지 않는다. 폴더에 닿지 못하면 쉬고 커서를 붙든다
#[test]
fn changing_the_folder_forgets_records_instead_of_deleting_and_an_unreachable_folder_rests() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 0..4 {
        a.put_docs(&format!("f{i}.odpad"), &sheet_bytes(&format!("{i}")));
    }
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    // A 가 다른(빈) 폴더로 바꾼다 — 서버에서 아무것도 지워지지 않는다
    let other = srv.root.path().join("pc-a").join("다른 패드");
    fs::create_dir_all(&other).unwrap();
    let mut p = a.paths();
    p.pad_docs = Some(other.clone());
    let spec = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: true, pad_lib: false, settings: false }, None);
    let r = sync_once_with(&a.dev.env, &spec).unwrap();
    // 새 폴더가 비어 있어 서버의 4개를 새 폴더로 받아 온다(옛 폴더의 것은 '지워짐'이 아니다)
    assert_eq!((r.deleted_remote, r.deleted_local), (0, 0), "{r:?}");
    assert_eq!(r.pulled, 4, "{r:?}");
    assert!(b.sync(true, false).deleted_local == 0 && b.doc("f0.odpad").is_some());
    // 같은 이름·다른 내용이 새 폴더에 있었다면 기준 없는 첫 맞춤이라 원격 판 + 충돌 사본(내 것을 잃지 않는다)
    let third = srv.root.path().join("pc-a").join("세 번째");
    put_at(&third, "f1.odpad", &sheet_bytes("내 다른 f1"));
    p.pad_docs = Some(third.clone());
    let spec = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: true, pad_lib: false, settings: false }, None);
    let r = sync_once_with(&a.dev.env, &spec).unwrap();
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(fs::read(third.join("f1.odpad")).unwrap(), sheet_bytes("1"));
    assert!(names_of(&third).iter().any(|n| n.starts_with("f1 (충돌 pc-a ")), "{:?}", names_of(&third));
    // 닿지 못하는 폴더(드라이브 끊김)는 쉰다 — 아무것도 지우지 않고, 커서를 붙들어 닿은 뒤 못 받은 변경을 이어 받는다
    b.put_docs("새로.odpad", &sheet_bytes("b 가 만든 새 것"));
    b.sync(true, false);
    let gone = srv.root.path().join("pc-a").join("끊긴 드라이브").join("패드");
    p.pad_docs = Some(gone.clone());
    let spec = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: true, pad_lib: false, settings: false }, None);
    let r = sync_once_with(&a.dev.env, &spec).unwrap();
    assert!(!r.changed(), "쉰다: {r:?}");
    assert!(b.try_sync(true, false).is_ok() && b.doc("f2.odpad").is_some(), "서버 자료는 그대로");
    fs::create_dir_all(&gone).unwrap();
    p.pad_docs = Some(gone.clone());
    let r = sync_once_with(&a.dev.env, &D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: true, pad_lib: false, settings: false }, None)).unwrap();
    assert_eq!(fs::read(gone.join("새로.odpad")).unwrap(), sheet_bytes("b 가 만든 새 것"), "닿은 뒤 이어 받는다: {r:?}");
    // 스위치를 끄면 이 PC 파일에도 서버에도 손대지 않는다
    let off = D::spec(&p, Areas { hub_todo: true, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: false }, None);
    let r = sync_once_with(&a.dev.env, &off).unwrap();
    assert_eq!((r.pushed, r.pulled, r.deleted_local, r.deleted_remote), (0, 0, 0, 0), "{r:?}");
    assert!(b.doc("새로.odpad").is_some() && b.doc("f3.odpad").is_some());
}

fn names_of(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    names_in(dir, "", &mut v);
    v.sort();
    v
}

/// 내 선정기는 합치지 않는다 — 양쪽이 고치면 원격 판을 받고 내 판은 엔진의 `conflicts/` 에 남는다(옆에 사본을 두면 id 규칙을 어긴다)
#[test]
fn my_selector_conflicts_go_to_the_conflicts_folder_not_beside_the_file() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_lib("mysel/sel-1.mdsel", b"{\"v\":0}");
    a.connect(&srv, false, true);
    b.connect(&srv, false, true);
    a.sync(false, true);
    b.sync(false, true);
    a.put_lib("mysel/sel-1.mdsel", b"{\"v\":\"A\"}");
    b.put_lib("mysel/sel-1.mdsel", b"{\"v\":\"B\"}");
    a.sync(false, true);
    let r = b.sync(false, true);
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert_eq!(b.lib("mysel/sel-1.mdsel").as_deref(), Some(&b"{\"v\":\"A\"}"[..]));
    let names = names_of(&b.base.join("mysel"));
    assert_eq!(names, ["sel-1.mdsel"], "옆에 사본을 두지 않는다: {names:?}");
    let saved = names_of(&b.dev.env.state_dir.join("conflicts"));
    assert_eq!(saved.len(), 1, "conflicts/ 에 한 파일: {saved:?}");
    assert!(!b.sync(false, true).changed(), "더 올릴 것이 없다");
}

/// 패드 폴더가 볼트 안(`<볼트>/패드`)일 때 노트 영역(`note/`)과 패드 영역(`pad/docs/`)이 같은 파일을 두 번 올리지 않는다 — 계산서·그림 자산은 패드 영역만, 메모·csv 는 노트만, 저널은 아무도 안 올린다.
/// 패드 스위치를 끄면(또는 패드 폴더가 볼트 밖이면) 4c 처럼 노트가 계산서도 올린다. 진짜 노트 클라이언트(node, `designer_e2e.mjs`)와 진짜 서버로 본다
#[test]
fn note_and_pad_areas_never_upload_the_same_file_twice_when_the_pad_folder_is_inside_the_vault() {
    use drawbom_core::todosync::VaultMode;
    let Some(srv) = Srv::start() else { return };
    let tmp = srv.root.path().join("node-args");
    let old = Dev::new(&srv, "pc-d");
    let vault = srv.root.path().join("vault-a");
    let mut p = des_paths(&srv, "pc-d", &old);
    p.pad_docs = Some(vault.join("패드"));
    fs::create_dir_all(vault.join("패드")).unwrap();
    D::connect(&p, VaultMode::Create, &srv.base, &srv.code(), PW, "pc-d").unwrap();
    D::set_areas(&p, Areas { hub_todo: false, hub_settings: false, ..D::areas(&p) }).unwrap();
    let img = asset_name("패드/계산서", 'c');
    put_at(&vault, "패드/계산서.odpad", &sheet_bytes("계산서"));
    put_at(&vault, "패드/하위/기둥.mdproj", &sheet_bytes("기둥"));
    put_at(&vault, &img, b"img");
    put_at(&vault, "패드/계산서.odpad.journal", b"journal");
    put_at(&vault, "패드/계산서.results.json", b"{}");
    let r = D::sync(&p, None).unwrap();
    assert_eq!(r.pushed, 3, "패드 영역은 계산서 둘 + 그림 자산: {r:?}");
    // 노트 탭: pad_skip = "패드" — 계산서·자산·저널·결과 파일은 건너뛰고 메모·csv·다른 폴더 것만 올린다
    let link = D::link(&p, "note", Some(&vault)).unwrap();
    assert_eq!(link["pad_skip"], json!("패드"), "{link}");
    let writes = json!([["노트/첫 노트.md", "첫 노트"], ["패드/메모.md", "패드 폴더 안 노트 글"], ["패드/표.csv", "a,b"], ["다른/보.odpad", "볼트의 다른 폴더 계산서"]]);
    let Some(ra) = node_phase(&tmp, "client", json!({"link": link, "vault": vault, "stateDir": srv.root.path().join("state-a"), "writes": writes})) else { return };
    assert_eq!(strs(&ra["pushedPaths"]), sorted(&["노트/첫 노트.md", "패드/메모.md", "패드/표.csv", "다른/보.odpad"]), "{ra}");
    let inv = wire_paths(&ra["inventory"]);
    let docs: Vec<&String> = inv.iter().filter(|x| x.starts_with("pad/docs/")).collect();
    assert_eq!(docs.len(), 3, "{inv:?}");
    assert!(inv.iter().all(|x| !x.starts_with("note/패드/계산서") && !x.starts_with("note/패드/하위") && !x.contains("journal") && !x.contains("results")), "같은 파일이 둘로 올라갔거나 저널이 올라갔다: {inv:?}");
    assert_eq!(inv.iter().filter(|x| x.starts_with("note/")).count(), 4, "{inv:?}");
    // 패드 영역이 한 번 더 맞춰도 노트 항목에 손대지 않는다, 노트가 한 번 더 맞춰도 패드 항목을 받지 않는다
    let r = D::sync(&p, None).unwrap();
    assert_eq!((r.pushed, r.pulled, r.deleted_local, r.deleted_remote), (0, 0, 0, 0), "{r:?}");
    let ra2 = node_phase(&tmp, "client", json!({"link": D::link(&p, "note", Some(&vault)).unwrap(), "vault": vault, "stateDir": srv.root.path().join("state-a")})).unwrap();
    assert_eq!((ra2["pushed"].clone(), ra2["pulled"].clone(), ra2["deletedRemote"].clone(), ra2["skipped"].clone()), (json!(0), json!(0), json!(0), json!(0)), "{ra2}");
    // 둘째 기기: 노트 쪽에는 계산서가 오지 않고(이미 패드 영역으로 받는다) 패드 쪽에는 계산서만 온다
    let vault_b = srv.root.path().join("vault-b");
    let old_b = Dev::new(&srv, "pc-e");
    let mut pb = des_paths(&srv, "pc-e", &old_b);
    pb.pad_docs = Some(vault_b.join("패드"));
    fs::create_dir_all(vault_b.join("패드")).unwrap();
    D::connect(&pb, VaultMode::Join, &srv.base, &srv.code(), PW, "pc-e").unwrap();
    D::set_areas(&pb, Areas { hub_todo: false, hub_settings: false, ..D::areas(&pb) }).unwrap();
    let rb = D::sync(&pb, None).unwrap();
    assert_eq!(rb.pulled, 3, "{rb:?}");
    assert_eq!(fs::read(vault_b.join("패드/계산서.odpad")).unwrap(), sheet_bytes("계산서"));
    assert_eq!(fs::read(vault_b.join(&img)).unwrap(), b"img");
    let rn = node_phase(&tmp, "client", json!({"link": D::link(&pb, "note", Some(&vault_b)).unwrap(), "vault": vault_b, "stateDir": srv.root.path().join("state-b")})).unwrap();
    assert_eq!(rn["pulled"], json!(4), "{rn}");
    assert!(strs(&rn["files"]).iter().all(|f| !f.ends_with(".journal")), "{rn}");
    assert_eq!(fs::read(vault_b.join("패드/계산서.odpad")).unwrap(), sheet_bytes("계산서"), "노트가 받은 판으로 덮지 않는다");
    // 패드 스위치를 끄면 pad_skip 이 없어져(null) 노트가 4c 처럼 계산서도 올린다 — 서버의 pad/docs/ 는 그대로
    D::set_areas(&p, Areas { pad_docs: false, ..D::areas(&p) }).unwrap();
    let link = D::link(&p, "note", Some(&vault)).unwrap();
    assert_eq!(link["pad_skip"], Value::Null, "{link}");
    let ra3 = node_phase(&tmp, "client", json!({"link": link, "vault": vault, "stateDir": srv.root.path().join("state-a")})).unwrap();
    assert_eq!(
        strs(&ra3["pushedPaths"]),
        sorted(&["패드/계산서.odpad", "패드/하위/기둥.mdproj", "패드/계산서.assets/cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc", "패드/계산서.odpad.journal", "패드/계산서.results.json"]),
        "{ra3}"
    );
}

// ===================== 4d 결함 찾기 1회차 고침(R0739) — 검토자 재현을 시험으로 옮김 =====================

fn cursor_of(d: &PadDev) -> i64 {
    let v: Value = serde_json::from_slice(&fs::read(d.dev.env.state_dir.join("state.json")).unwrap()).unwrap();
    v["cursor"].as_i64().unwrap_or(-1)
}

/// R1: 계산서 스위치를 나중에 켜는 기기도 처음 맞춤에서 묘비를 따른다 — 다른 기기가 지운 계산서를 되살리지 않는다
#[test]
fn r1_turning_pad_docs_on_later_follows_the_tombstones_instead_of_resurrecting() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("x.odpad", &sheet_bytes("x"));
    a.connect(&srv, true, false);
    b.connect(&srv, false, false); // 4c 로 연결한 PC 처럼 패드 꺼짐
    a.sync(true, false);
    b.sync(false, false);
    fs::remove_file(a.docs.join("x.odpad")).unwrap();
    assert_eq!(a.sync(true, false).deleted_remote, 1);
    b.sync(false, false);
    // b 에는 4c 때 노트 동기화로 받은 같은 계산서가 남아 있다
    b.put_docs("x.odpad", &sheet_bytes("x"));
    let rb = b.sync(true, false);
    // 기록 없이 서버에서 지워진 파일이 있으면 되살리지 않고 휴지통으로 옮기며 '서버에서 지워짐' 으로 알린다
    assert_eq!(rb.pushed, 0, "{rb:?}");
    assert!(rb.conflicts.iter().any(|c| c.path == "pad/docs/x.odpad" && c.keys == ["deleted_on_server"]), "{rb:?}");
    assert!(b.doc("x.odpad").is_none() && b.doc(".trash/x.odpad").is_some(), "휴지통으로: {:?}", b.doc_names());
    let ra = a.sync(true, false);
    assert!(a.doc("x.odpad").is_none(), "a 에 되살아나지 않는다: {ra:?} {:?}", a.doc_names());
    assert_eq!(ra.pulled, 0, "{ra:?}");
}

/// R2: 하위 폴더를 읽지 못하면 그 안 계산서를 지운 것으로 세지 않는다 — 서버에서 안 지우고 읽지 못한 폴더로 알린다
#[test]
fn r2_an_unreadable_subfolder_is_reported_and_its_sheets_are_not_deleted() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 0..3 {
        a.put_docs(&format!("r{i}.odpad"), &sheet_bytes(&format!("r{i}")));
    }
    for i in 0..7 {
        a.put_docs(&format!("하위/s{i}.odpad"), &sheet_bytes(&format!("s{i}")));
    }
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    let deny = Deny::read(&a.docs.join("하위"));
    let ra = a.try_sync(true, false);
    drop(deny);
    let ra = ra.expect("읽지 못한 폴더 때문에 멈추지는 않는다");
    assert_eq!(ra.deleted_remote, 0, "{ra:?}");
    assert!(ra.broken.iter().any(|p| p.contains("하위")), "읽지 못한 폴더를 알린다: {:?}", ra.broken);
    let rb = b.sync(true, false);
    assert_eq!(rb.deleted_local, 0, "{rb:?}");
    assert_eq!(b.doc_names().len(), 10, "{:?}", b.doc_names());
    let ra2 = a.sync(true, false);
    assert!(!ra2.changed() && ra2.broken.is_empty(), "다시 읽히면 아무 일도 없다: {ra2:?}");
}

/// R3·B4: 훑기 상한(2만 개)은 계산서 갈래 파일만 센다 — 다른 파일이 아무리 많아도 계산서는 그대로 맞춰진다
#[test]
fn r3_foreign_files_do_not_count_toward_the_cap_and_sheets_are_not_dropped() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 0..3 {
        a.put_docs(&format!("앞/p{i}.odpad"), &sheet_bytes(&format!("p{i}")));
    }
    let junk = a.docs.join("그림모음");
    fs::create_dir_all(&junk).unwrap();
    for i in 0..19_980 {
        fs::write(junk.join(format!("{i}.png")), b"x").unwrap();
    }
    for i in 0..3 {
        a.put_docs(&format!("뒤/q{i}.odpad"), &sheet_bytes(&format!("q{i}")));
    }
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    let r0 = a.sync(true, false);
    assert_eq!((r0.pushed, r0.rested.len()), (6, 0), "{r0:?}");
    b.sync(true, false);
    for i in 19_980..20_010 {
        fs::write(junk.join(format!("{i}.png")), b"x").unwrap();
    }
    let ra = a.sync(true, false);
    assert_eq!((ra.deleted_remote, ra.rested.len()), (0, 0), "{ra:?}");
    let rb = b.sync(true, false);
    assert_eq!(rb.deleted_local, 0, "{rb:?}");
    assert_eq!(b.doc_names().len(), 6, "{:?}", b.doc_names());
}

/// R3·B4: 계산서 갈래 파일이 상한을 넘으면 영역이 쉬고 알린다 — 잘린 목록으로 서버에서 지우지 않고 올리지도 않는다
#[test]
fn r3_over_the_cap_the_area_rests_and_nothing_is_deleted_from_a_truncated_list() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 0..3 {
        a.put_docs(&format!("앞/p{i}.odpad"), &sheet_bytes(&format!("p{i}")));
    }
    a.put_docs("뒤/q.odpad", &sheet_bytes("q"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    let many = a.docs.join("많음");
    fs::create_dir_all(&many).unwrap();
    for i in 0..20_001 {
        fs::write(many.join(format!("{i}.odpad")), b"x").unwrap();
    }
    let ra = a.sync(true, false);
    assert_eq!((ra.pushed, ra.deleted_remote), (0, 0), "{ra:?}");
    assert!(ra.rested.iter().any(|r| r.contains("pad/docs")), "쉬는 영역과 까닭을 알린다: {:?}", ra.rested);
    let rb = b.sync(true, false);
    assert_eq!((rb.deleted_local, rb.pulled), (0, 0), "{rb:?}");
    assert_eq!(b.doc_names().len(), 4, "{:?}", b.doc_names());
    // 많은 파일을 치우면 쉬던 영역이 다시 일한다 — 기록이 그대로라 아무것도 지워지지 않는다
    let away = srv.root.path().join("pc-a").join("치움");
    fs::create_dir_all(&away).unwrap();
    for e in fs::read_dir(&many).unwrap().flatten() {
        fs::rename(e.path(), away.join(e.file_name())).unwrap();
    }
    let ra2 = a.sync(true, false);
    assert_eq!((ra2.deleted_remote, ra2.rested.len()), (0, 0), "{ra2:?}");
}

/// R4: 저널만 남은 계산서(복구 안 한 편집)는 열려 있지 않다 — 원격 변경을 받고 커서도 앞으로 간다
#[test]
fn r4_a_left_journal_alone_does_not_hold_the_cursor() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("x.odpad", &sheet_bytes("x"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    b.put_docs("x.odpad.journal", b"left");
    a.put_docs("x.odpad", &sheet_bytes("x2"));
    a.sync(true, false);
    let mut last = cursor_of(&b);
    for n in 0..3 {
        a.put_docs(&format!("n{n}.odpad"), &sheet_bytes("n"));
        a.sync(true, false);
        let r = b.sync(true, false);
        assert!(r.busy.is_empty() && r.pulled >= 1, "#{n}: {r:?}");
        let c = cursor_of(&b);
        assert!(c > last, "#{n}: 커서가 앞으로 간다 {last} → {c}");
        last = c;
    }
    assert_eq!(b.doc("x.odpad").as_deref(), Some(&sheet_bytes("x2")[..]));
    assert_eq!(b.doc("x.odpad.journal").as_deref(), Some(&b"left"[..]), "저널은 건드리지 않는다");
}

/// R5: 충돌 사본은 그림 자산 폴더도 함께 둔다 — 내 판 사본의 그림이 끊기지 않는다
#[test]
fn r5_a_conflict_copy_brings_its_asset_folder_along() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    let i0 = "0".repeat(64);
    let ib = "b".repeat(64);
    a.put_docs("a.odpad", &sheet_bytes(&format!("img {i0}")));
    a.put_docs(&format!("a.assets/{i0}"), b"PNG0");
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    b.put_docs("a.odpad", &sheet_bytes(&format!("img {i0} {ib}")));
    b.put_docs(&format!("a.assets/{ib}"), b"PNGB");
    a.put_docs("a.odpad", &sheet_bytes("no image"));
    fs::remove_file(a.docs.join(format!("a.assets/{i0}"))).unwrap();
    a.sync(true, false);
    let rb = b.sync(true, false);
    assert_eq!(rb.conflicts.len(), 1, "{rb:?}");
    let names = b.doc_names();
    let copy = names.iter().find(|n| n.ends_with(".odpad") && n.as_str() != "a.odpad").unwrap_or_else(|| panic!("사본이 없다: {names:?}"));
    let stem = copy.trim_end_matches(".odpad");
    let want = [format!("{stem}.assets/{i0}"), format!("{stem}.assets/{ib}")];
    for w in &want {
        assert!(names.contains(w), "사본 곁에 {w} 가 있어야 한다: {names:?}");
    }
    assert_eq!(b.doc(&want[1]).as_deref(), Some(&b"PNGB"[..]));
    // 사본의 그림 폴더도 다음 맞춤에서 올라간다 — 더 올릴 것이 없어질 때까지 한 번에 안정된다
    b.sync(true, false);
    assert!(!b.sync(true, false).changed());
}

/// R6: 열린 계산서가 가리키는 그림 자산은 원격 지움을 문서와 함께 미룬다 — 닫은 뒤 받는다
#[test]
fn r6_assets_of_an_open_sheet_wait_with_the_sheet() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    let i0 = "1".repeat(64);
    a.put_docs("a.odpad", &sheet_bytes(&format!("img {i0}")));
    a.put_docs(&format!("a.assets/{i0}"), b"PNG1");
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    b.set_open(&["a.odpad"]);
    a.put_docs("a.odpad", &sheet_bytes("image removed"));
    fs::remove_file(a.docs.join(format!("a.assets/{i0}"))).unwrap();
    a.sync(true, false);
    let rb = b.sync(true, false);
    assert_eq!(rb.deleted_local, 0, "열린 문서의 그림은 지우지 않는다: {rb:?}");
    assert!(rb.busy.iter().any(|p| p.contains("a.assets")), "{:?}", rb.busy);
    assert_eq!(b.doc(&format!("a.assets/{i0}")).as_deref(), Some(&b"PNG1"[..]));
    b.set_open(&[]);
    let rb2 = b.sync(true, false);
    assert!(rb2.busy.is_empty() && rb2.deleted_local >= 1, "{rb2:?}");
    assert!(b.doc(&format!("a.assets/{i0}")).is_none());
    assert_eq!(b.doc("a.odpad").as_deref(), Some(&sheet_bytes("image removed")[..]));
}

/// R7: 볼트에 닿지 못해 껍데기가 영역을 쉬게 하면(pad_hold) 옛 폴더가 서버·다른 기기로 퍼지지 않고, 볼트가 돌아오면 기록 그대로 이어진다
#[test]
fn r7_a_hold_from_the_shell_keeps_old_folders_out_and_resumes_cleanly() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("보.odpad", &sheet_bytes("보 새 판"));
    a.put_lib("templates/서식.odpad", &sheet_bytes("서식 새 판"));
    a.put_lib("library/재료.csv", b"new");
    a.connect(&srv, true, true);
    b.connect(&srv, true, true);
    a.sync(true, true);
    b.sync(true, true);
    let old_docs = srv.root.path().join("pc-a").join("옛 패드 폴더");
    let old_base = srv.root.path().join("pc-a").join("옛 로컬 자료");
    put_at(&old_docs, "보.odpad", &sheet_bytes("보 옛 판"));
    put_at(&old_docs, "지운 계산서.odpad", &sheet_bytes("볼트에서 지운 것"));
    put_at(&old_base, "templates/서식.odpad", &sheet_bytes("서식 옛 판"));
    put_at(&old_base, "library/옛표.csv", b"old");
    // 껍데기가 볼트를 못 찾아 옛 자리를 주면서 쉬라고 한다
    let mut p = a.paths();
    p.pad_docs = None;
    p.pad_base = None;
    p.pad_hold = Some("볼트 폴더에 닿지 못해 쉬어요".to_string());
    let spec = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: true, pad_lib: true, settings: false }, None);
    let r = sync_once_with(&a.dev.env, &spec).unwrap();
    assert_eq!((r.pushed, r.pulled, r.deleted_local, r.deleted_remote, r.conflicts.len()), (0, 0, 0, 0, 0), "{r:?}");
    let st = D::state(&p).unwrap();
    assert_eq!(st["pad"]["hold"], json!("볼트 폴더에 닿지 못해 쉬어요"), "설정 탭에 까닭이 보인다: {st}");
    // 옛 자리에 똑같은 것을 두고(옛 폴더가 있어도) 폴더 자리만 옛 폴더로 바꿔도 쉰다
    p.pad_docs = Some(old_docs.clone());
    p.pad_base = Some(old_base.clone());
    let spec2 = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: true, pad_lib: true, settings: false }, None);
    let r2 = sync_once_with(&a.dev.env, &spec2).unwrap();
    assert_eq!((r2.pushed, r2.pulled, r2.deleted_remote, r2.conflicts.len()), (0, 0, 0, 0), "{r2:?}");
    let rb = b.sync(true, true);
    assert_eq!((rb.pulled, rb.deleted_local), (0, 0), "다른 기기에는 아무것도 가지 않는다: {rb:?}");
    assert_eq!(b.doc("보.odpad").as_deref(), Some(&sheet_bytes("보 새 판")[..]));
    assert!(b.doc("지운 계산서.odpad").is_none() && b.lib("library/옛표.csv").is_none());
    // 볼트가 돌아와 다시 켬: 기록이 그대로라 충돌·되살림이 없다
    let r3 = a.sync(true, true);
    assert_eq!((r3.pulled, r3.conflicts.len(), r3.pushed, r3.deleted_remote), (0, 0, 0, 0), "{r3:?}");
    assert_eq!(a.doc("보.odpad").as_deref(), Some(&sheet_bytes("보 새 판")[..]));
}

/// R8·B7: 한글 긴 경로(합 300바이트 넘음)도 맞춰진다
#[test]
fn r8_long_korean_paths_sync_within_the_widened_limits() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    let long = "가".repeat(55);
    for i in 0..3 {
        a.put_docs(&format!("남는/k{i}.odpad"), &sheet_bytes(&format!("k{i}")));
    }
    a.put_docs("프로젝트/축 계산.odpad", &sheet_bytes("축"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    let to = a.docs.join(&long).join(&long);
    fs::create_dir_all(&to).unwrap();
    fs::rename(a.docs.join("프로젝트"), to.join("프로젝트")).unwrap();
    let ra = a.sync(true, false);
    assert!(ra.unsynced.is_empty() && ra.broken.is_empty(), "{ra:?}");
    assert_eq!((ra.pushed, ra.deleted_remote), (1, 1), "옮김 = 새 경로 올림 + 옛 경로 지움: {ra:?}");
    let rb = b.sync(true, false);
    assert_eq!(rb.pulled, 1, "{rb:?}");
    assert_eq!(b.doc(&format!("{long}/{long}/프로젝트/축 계산.odpad")).as_deref(), Some(&sheet_bytes("축")[..]));
    assert!(!a.sync(true, false).changed());
}

/// R8·B7: 경로 규칙에 정말 안 맞는 계산서는 '못 올린 파일' 로 알린다 — 지운 것으로 세지 않아 다른 기기에서 안 지워진다
#[test]
fn r8_a_sheet_moved_beyond_the_limits_is_reported_as_unsynced_and_never_counted_as_deleted() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 0..3 {
        a.put_docs(&format!("남는/k{i}.odpad"), &sheet_bytes(&format!("k{i}")));
    }
    a.put_docs("프로젝트/축 계산.odpad", &sheet_bytes("축"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    // 70바이트 폴더 15겹 = 1050바이트 > 1000
    let mut to = a.docs.clone();
    for _ in 0..15 {
        to = to.join("나".repeat(23));
    }
    fs::create_dir_all(&to).unwrap();
    fs::rename(a.docs.join("프로젝트"), to.join("프로젝트")).unwrap();
    let ra = a.sync(true, false);
    assert_eq!(ra.deleted_remote, 0, "{ra:?}");
    assert_eq!(ra.unsynced.len(), 1, "못 올린 파일로 알린다: {ra:?}");
    let rb = b.sync(true, false);
    assert_eq!(rb.deleted_local, 0, "{rb:?}");
    assert_eq!(b.doc("프로젝트/축 계산.odpad").as_deref(), Some(&sheet_bytes("축")[..]));
}

/// R9·B2: 훑기가 파일을 한꺼번에 메모리에 쥐지 않는다 — 정점 메모리가 파일 수에 따라 늘지 않고, 바뀌지 않은 파일은 다시 읽지 않는다
mod mem {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    pub struct Track;

    thread_local! {
        static CUR: Cell<isize> = const { Cell::new(0) };
        static PEAK: Cell<isize> = const { Cell::new(0) };
    }

    fn bump(d: isize) {
        let _ = CUR.try_with(|c| {
            c.set(c.get() + d);
            let _ = PEAK.try_with(|p| {
                if c.get() > p.get() {
                    p.set(c.get());
                }
            });
        });
    }

    unsafe impl GlobalAlloc for Track {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                bump(l.size() as isize);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) };
            bump(-(l.size() as isize));
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, n) };
            if !q.is_null() {
                bump(n as isize - l.size() as isize);
            }
            q
        }
    }

    /// 이 시험 스레드에서 지금부터 쓴 정점(바이트)을 재기 시작한다
    pub fn reset() {
        let c = CUR.with(Cell::get);
        PEAK.with(|p| p.set(c));
    }

    pub fn peak_since_reset() -> isize {
        let c = CUR.with(Cell::get);
        PEAK.with(Cell::get) - c
    }

    pub fn peak_abs() -> isize {
        PEAK.with(Cell::get)
    }
}

#[global_allocator]
static TRACK: mem::Track = mem::Track;

#[test]
fn r9_scan_does_not_hold_every_file_in_memory_and_does_not_reread_unchanged_files() {
    let Some(srv) = Srv::start() else { return };
    let n: usize = std::env::var("R9_N").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    let mb: usize = std::env::var("R9_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(18);
    let a = PadDev::new(&srv, "pc-a");
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    let mut buf = vec![0u8; mb << 20];
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut paths = Vec::new();
    for i in 0..n {
        for c in buf.chunks_mut(8) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let b = x.to_le_bytes();
            c.copy_from_slice(&b[..c.len()]);
        }
        a.put_lib(&format!("mysel/sel-{i}/pdf/catalog.pdf"), &buf);
        let p = a.base.join(format!("mysel/sel-{i}/pdf/catalog.pdf"));
        fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        paths.push(p);
    }
    drop(buf);
    a.connect(&srv, false, true);
    mem::reset();
    let r1 = a.sync(false, true);
    let peak1 = mem::peak_since_reset();
    assert_eq!(r1.pushed as usize, n, "{r1:?}");
    // 둘째: 기록의 지문을 붙이려고 한 번 읽는다
    mem::reset();
    let r2 = a.sync(false, true);
    let peak2 = mem::peak_since_reset();
    assert!(!r2.changed(), "{r2:?}");
    // 셋째: 크기·수정 시각이 같으면 읽지 않는다 — 읽을 수 없게 해 두어도 깨지지 않는다
    let deny: Vec<Deny> = paths.iter().map(|p| Deny::read(p)).collect();
    mem::reset();
    let r3 = a.try_sync(false, true);
    let peak3 = mem::peak_since_reset();
    drop(deny);
    let r3 = r3.unwrap();
    eprintln!("R9 파일 {n}개 x {mb} MiB: 정점 첫 {} / 둘째 {} / 셋째 {} MiB (스레드 절대 정점 {} MiB)", peak1 >> 20, peak2 >> 20, peak3 >> 20, mem::peak_abs() >> 20);
    let hwm = fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmHWM")).unwrap_or_default().to_string();
    eprintln!("R9 시험 프로세스 {hwm}");
    assert!(r3.broken.is_empty() && !r3.changed(), "바뀌지 않은 파일은 다시 읽지 않는다: {r3:?}");
    let cap = (mb as isize) * 6 << 20; // 한 파일 기준 여섯 배 안(읽기·base64·암호문·요청 본문…) — 파일 수와 무관해야 한다
    assert!(peak1 < cap && peak2 < cap, "정점이 파일 수에 따라 늘면 안 된다: {} / {} MiB, 상한 {} MiB", peak1 >> 20, peak2 >> 20, cap >> 20);
    assert!(peak3 < 8 << 20, "읽지 않으면 메모리도 안 쓴다: {} MiB", peak3 >> 20);
}

/// B1: 원격 지움을 휴지통에 못 옮겨도(이름 충돌) 새 이름으로 옮기고, 그래도 안 되면 그 항목만 건너뛴다 — 맞춤 전체가 멈추지 않는다
#[test]
fn b1_a_trash_name_clash_gets_another_name_and_pulls_go_on() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.put_docs("d.odpad", &sheet_bytes("d1"));
    a.sync(true, false);
    b.sync(true, false);
    fs::remove_file(a.docs.join("d.odpad")).unwrap();
    a.sync(true, false);
    assert_eq!(b.sync(true, false).deleted_local, 1);
    a.put_docs("d.odpad/e.odpad", &sheet_bytes("e1"));
    a.sync(true, false);
    b.sync(true, false);
    fs::remove_file(a.docs.join("d.odpad/e.odpad")).unwrap();
    a.sync(true, false);
    let r = b.try_sync(true, false).expect("휴지통 이름이 겹쳐도 멈추지 않는다");
    assert_eq!((r.deleted_local, r.failed.len()), (1, 0), "{r:?}");
    assert!(!b.docs.join("d.odpad/e.odpad").exists(), "{:?}", b.doc_names());
    a.put_docs("later.odpad", &sheet_bytes("later"));
    a.sync(true, false);
    let r = b.sync(true, false);
    assert_eq!(r.pulled, 1, "{r:?}");
    assert!(b.doc("later.odpad").is_some());
}

/// B1: 휴지통 폴더 자리를 파일이 막고 있어 끝내 못 옮기면 그 항목만 건너뛰고(알림) 나머지 받기는 이어 가며 커서는 붙든다
#[test]
fn b1_an_item_that_cannot_reach_the_trash_is_skipped_and_reported_without_stopping_the_pull() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.put_docs("x.odpad", &sheet_bytes("x"));
    a.sync(true, false);
    b.sync(true, false);
    fs::write(b.docs.join(".trash"), b"in the way").unwrap();
    fs::remove_file(a.docs.join("x.odpad")).unwrap();
    a.put_docs("later.odpad", &sheet_bytes("later"));
    a.sync(true, false);
    let c0 = cursor_of(&b);
    let r = b.try_sync(true, false).expect("한 항목 때문에 맞춤이 멈추지 않는다");
    assert_eq!(r.failed.len(), 1, "{r:?}");
    assert!(b.doc("x.odpad").is_some(), "옮기지 못한 파일은 그대로 둔다");
    assert_eq!(r.pulled, 1, "다른 파일은 받는다: {r:?}");
    assert!(b.doc("later.odpad").is_some());
    // 건너뛴 항목이 있으면 그 판 바로 앞까지만 커서를 보내 다음에 다시 시도한다(R0746 결함 찾기 1회차 — 앞선 판은 이미 처리해 처음부터 다시 받지 않는다)
    let c1 = cursor_of(&b);
    assert!(c1 >= c0 && c1 < cursor_of(&a), "붙든 판 앞까지만: {c0} {c1}");
    let r2 = b.try_sync(true, false).expect("다시 맞춰도 멈추지 않는다");
    assert_eq!((r2.failed.len(), r2.pulled), (1, 0), "붙든 항목만 다시 시도하고 받은 것은 다시 받지 않는다: {r2:?}");
    assert_eq!(cursor_of(&b), c1);
}

// ===================== 4d 결함 찾기 2회차 고침(R0739) — 검토자 재현(rv2a_)을 시험으로 옮김 =====================

/// rv2a-1 (B1 × R1): 처음 맞춤에서 묘비를 따르려다 휴지통으로 못 옮기면(B1 이 '건너뛰고 알림'으로 바꿈) 다음 맞춤은 더 이상 '처음'이 아니라 그 파일을 올려 되살린다
#[test]
fn rv2a_1_a_failed_trash_move_on_the_first_sync_does_not_let_the_next_sync_resurrect_the_deleted_sheet() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("x.odpad", &sheet_bytes("x"));
    a.put_docs("keep.odpad", &sheet_bytes("k"));
    a.connect(&srv, true, false);
    b.connect(&srv, false, false); // 4c 로 연결한 PC 처럼 패드 꺼짐
    a.sync(true, false);
    b.sync(false, false);
    fs::remove_file(a.docs.join("x.odpad")).unwrap();
    assert_eq!(a.sync(true, false).deleted_remote, 1);
    b.put_docs("x.odpad", &sheet_bytes("x"));
    // 휴지통 자리가 막혀 옮기기가 실패한다(윈도에서 다른 프로그램이 파일을 잡고 있는 경우와 같은 길 — delete_local 이 Err)
    fs::write(b.docs.join(".trash"), b"blocker").unwrap();
    let rb1 = b.sync(true, false); // N1: 업그레이드로 패드가 켜진 첫 맞춤
    eprintln!("rb1 = {rb1:?}");
    assert!(!rb1.failed.is_empty(), "옮기기 실패가 알려져야: {rb1:?}");
    fs::remove_file(b.docs.join(".trash")).unwrap(); // 잠깐의 막힘이 풀렸다
    let rb2 = b.sync(true, false);
    eprintln!("rb2 = {rb2:?}");
    let ra = a.sync(true, false);
    eprintln!("ra = {ra:?} a 파일 = {:?}", a.doc_names());
    assert_eq!(rb2.pushed, 0, "다른 기기가 지운 계산서를 되살려 올렸다: {rb2:?}");
    assert!(a.doc("x.odpad").is_none(), "a 에 되살아났다: {:?}", a.doc_names());
    assert!(b.doc("x.odpad").is_none() && b.doc(".trash/x.odpad").is_some(), "막힘이 풀리자 휴지통으로 옮겼다: {:?}", b.doc_names());
    // 마친 뒤에는 미룬 표시가 남지 않는다 — 같은 이름의 새 문서는 이제 올라간다
    b.put_docs("x.odpad", &sheet_bytes("새 판"));
    assert_eq!(b.sync(true, false).pushed, 1);
}

/// rv2a-2 (R9 지문): 같은 크기·수정 시각을 지닌 채 내용이 바뀐 파일은 올라가지 않고, 다른 기기의 다음 수정도 받지 않아(미룸만, 커서는 나아감) 두 기기가 말없이 갈라진다
#[test]
fn rv2a_2_same_size_overwrite_keeping_mtime_does_not_leave_the_two_devices_silently_apart() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("x.odpad", &sheet_bytes("A"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    std::thread::sleep(Duration::from_millis(2300));
    a.sync(true, false); // 지문이 붙는다
    let p = a.docs.join("x.odpad");
    let m = fs::metadata(&p).unwrap().modified().unwrap();
    fs::write(&p, sheet_bytes("B")).unwrap(); // 제자리 쓰기(같은 inode)·같은 크기
    fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(m).unwrap(); // 수정 시각 보존(cp -p·touch -r·복사 도구)
    let ra1 = a.sync(true, false);
    eprintln!("ra1 = {ra1:?}");
    b.put_docs("x.odpad", &sheet_bytes("C 판"));
    let rb = b.sync(true, false);
    eprintln!("rb = {rb:?}");
    let ra2 = a.sync(true, false);
    let ra3 = a.sync(true, false);
    eprintln!("ra2 = {ra2:?}\nra3 = {ra3:?}");
    let (da, db) = (a.doc("x.odpad"), b.doc("x.odpad"));
    eprintln!("a = {:?}\nb = {:?}\na 파일 = {:?}", da.as_deref().map(String::from_utf8_lossy), db.as_deref().map(String::from_utf8_lossy), a.doc_names());
    // 한계(§24.1): 크기와 수정 시각이 모두 같은 덮어쓰기는 올릴 변경으로 안 잡힌다(ra1.pushed == 0) — 다른 기기의 다음 수정을 받을 때 드러나 충돌로 남는다
    assert!(da == db || a.doc_names().iter().any(|n| n.contains("충돌")), "두 기기가 말없이 갈라졌다");
}

/// rv2a-3 (N1 × R1): 업그레이드로 패드가 켜진 첫 맞춤은, 다른 기기에서 같은 이름의 **다른** 계산서를 지운 적이 있으면 이 기기의 계산서를 휴지통으로 옮긴다(관찰)
#[test]
fn rv2a_3_a_different_sheet_that_only_shares_a_deleted_name_is_kept_and_uploaded_not_trashed() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("새 계산서.odpad", &sheet_bytes("a 의 것"));
    a.connect(&srv, true, false);
    b.connect(&srv, false, false);
    a.sync(true, false);
    b.sync(false, false);
    fs::remove_file(a.docs.join("새 계산서.odpad")).unwrap();
    assert_eq!(a.sync(true, false).deleted_remote, 1);
    b.put_docs("새 계산서.odpad", &sheet_bytes("b 가 따로 만든 다른 내용")); // b 만의 문서(한 번도 동기화된 적 없음)
    let rb = b.sync(true, false);
    eprintln!("rb = {rb:?}\nb 파일 = {:?}", b.doc_names());
    assert_eq!(b.doc("새 계산서.odpad"), Some(sheet_bytes("b 가 따로 만든 다른 내용")), "다른 문서는 지우지 않는다");
    assert!(b.doc(".trash/새 계산서.odpad").is_none() && rb.pushed == 1, "{rb:?}");
    a.sync(true, false);
    assert_eq!(a.doc("새 계산서.odpad"), Some(sheet_bytes("b 가 따로 만든 다른 내용")), "다른 기기에도 간다");
}

/// rv2a-4 (R3): 상한을 넘어 쉰 뒤 파일을 줄이면 다시 돌고, 쉬는 동안 다른 기기의 지움·수정과 이 기기의 수정을 잃지 않는다
#[test]
fn rv2a_4_a_rested_area_resumes_after_the_folder_shrinks_without_losing_anything() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    for i in 1..=3 {
        a.put_docs(&format!("d{i}.odpad"), &sheet_bytes(&format!("d{i}")));
    }
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.sync(true, false);
    b.sync(true, false);
    fs::remove_file(b.docs.join("d1.odpad")).unwrap();
    b.put_docs("d2.odpad", &sheet_bytes("d2 b 가 고침"));
    b.sync(true, false);
    let many = a.docs.join("많음");
    fs::create_dir_all(&many).unwrap();
    for i in 0..20_001 {
        fs::write(many.join(format!("n{i}.odpad")), b"x").unwrap();
    }
    a.put_docs("d3.odpad", &sheet_bytes("d3 a 가 쉬는 동안 고침"));
    let ra1 = a.sync(true, false);
    eprintln!("ra1(쉼) = rested {:?} pulled {} pushed {} deleted_local {} deleted_remote {} skipped {}", ra1.rested, ra1.pulled, ra1.pushed, ra1.deleted_local, ra1.deleted_remote, ra1.skipped);
    assert!(!ra1.rested.is_empty());
    assert_eq!((ra1.pushed, ra1.deleted_remote, ra1.deleted_local), (0, 0, 0));
    fs::remove_dir_all(&many).unwrap();
    let ra2 = a.sync(true, false);
    eprintln!("ra2 = {ra2:?}\na 파일 = {:?}", a.doc_names());
    assert!(a.doc("d1.odpad").is_none(), "쉬는 동안 받은 지움이 늦게라도 와야");
    assert_eq!(a.doc("d2.odpad"), Some(sheet_bytes("d2 b 가 고침")));
    b.sync(true, false);
    assert_eq!(b.doc("d3.odpad"), Some(sheet_bytes("d3 a 가 쉬는 동안 고침")));
}

/// rv2a-5 (R8 이름 붙들기): 못 올리는 계산서와 이름(마지막 조각)만 같으면, 다른 자리의 정상 계산서를 지워도 서버에서 지워지지 않는다
#[test]
fn rv2a_5_an_unsynced_namesake_with_other_content_does_not_block_the_deletion_of_an_unrelated_sheet() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("계산.odpad", &sheet_bytes("root"));
    a.put_docs("폴\u{200b}더/계산.odpad", &sheet_bytes("unsynced"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    let ra0 = a.sync(true, false);
    eprintln!("ra0 unsynced = {:?}", ra0.unsynced);
    b.sync(true, false);
    assert!(b.doc("계산.odpad").is_some());
    fs::remove_file(a.docs.join("계산.odpad")).unwrap();
    let ra = a.sync(true, false);
    let rb = b.sync(true, false);
    eprintln!("ra = {ra:?}\nrb = {rb:?}");
    assert_eq!(ra.deleted_remote, 1, "지운 것이 서버로 가지 않았다: {ra:?}");
}

/// rv2a-1b: 새 연결(처음부터 패드 켬)에서도 같은 길 — 휴지통으로 못 옮긴 뒤 다음 맞춤이 되살리는가
#[test]
fn rv2a_1b_new_connection_failed_trash_move_does_not_resurrect_either() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("x.odpad", &sheet_bytes("x"));
    a.put_docs("keep.odpad", &sheet_bytes("k"));
    a.connect(&srv, true, false);
    a.sync(true, false);
    fs::remove_file(a.docs.join("x.odpad")).unwrap();
    assert_eq!(a.sync(true, false).deleted_remote, 1);
    b.put_docs("x.odpad", &sheet_bytes("x"));
    fs::write(b.docs.join(".trash"), b"blocker").unwrap();
    b.connect(&srv, true, false);
    let r1 = b.try_sync(true, false);
    eprintln!("b1 = {:?}", r1.as_ref().map_err(|e| e.msg.clone()));
    fs::remove_file(b.docs.join(".trash")).unwrap();
    let r2 = b.sync(true, false);
    eprintln!("b2 = {r2:?}");
    a.sync(true, false);
    assert!(a.doc("x.odpad").is_none(), "되살아남: {:?}", a.doc_names());
    assert_eq!(r2.pushed, 0, "{r2:?}");
}

// ---------- R0746 나5: 볼트 설정 영역(`settings/`) — 칸 단위 3자 합치기 ----------

use drawbom_core::todosync::designer::SettingsPlace;
use drawbom_core::todosync::settingsarea as SA;

/// 볼트 설정을 쓰는 기기 — 볼트(`vault/.ergo/settings/`)를 이 시험이 쥔다. 엔진은 껍데기와 같은 `designer::spec` 으로 만든다(다른 갈래는 끈다).
/// `NA5_BEFORE=1` 이면 영역 스위치를 꺼서 '고치기 전'(볼트 설정을 아무도 맞추지 않던 때)의 동작으로 같은 시험을 돌린다
struct SetDev {
    dev: Dev,
    vault: PathBuf,
    colors: bool,
}

impl SetDev {
    fn new(srv: &Srv, name: &str, colors: bool) -> SetDev {
        let dev = Dev::new(srv, name);
        let vault = srv.root.path().join(name).join("vault");
        fs::create_dir_all(vault.join(".ergo").join("settings")).unwrap();
        SetDev { dev, vault, colors }
    }

    fn paths(&self) -> Paths {
        Paths {
            sync_dir: self.dev.env.state_dir.clone(),
            todo_dir: self.dev.env.data_dir.clone(),
            settings_file: self.dev.env.data_dir.join("settings.json"),
            old_sync: self.dev.env.clone(),
            pad_docs: None,
            pad_base: None,
            pad_open: None,
            pad_hold: None,
            settings: SettingsPlace { dir: Some(self.vault.join(".ergo").join("settings")), colors: self.colors, hold: None, wrote: None },
        }
    }

    fn spec(&self) -> Spec {
        let on = std::env::var_os("NA5_BEFORE").is_none();
        D::spec(&self.paths(), Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: on }, None)
    }

    fn connect(&self, srv: &Srv) {
        connect_with(&self.dev.env, &self.spec(), &srv.base, &srv.code(), PW, &self.dev.name).unwrap();
    }

    fn try_sync(&self) -> Result<Report, SyncError> {
        sync_once_with(&self.dev.env, &self.spec())
    }

    fn sync(&self) -> Report {
        self.try_sync().unwrap_or_else(|e| panic!("{} 동기화 실패: {:?} {}", self.dev.name, e.kind, e.msg))
    }

    fn file(&self, name: &str) -> PathBuf {
        self.vault.join(".ergo").join("settings").join(name)
    }

    fn put(&self, name: &str, v: &Value) {
        fs::write(self.file(name), serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    fn get(&self, name: &str) -> Option<Value> {
        serde_json::from_slice(&fs::read(self.file(name)).ok()?).ok()
    }

    fn put_text(&self, name: &str, t: &str) {
        fs::write(self.file(name), t).unwrap();
    }

    fn text(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.file(name)).ok()
    }

    /// 앱의 칸 쓰기(`vault_settings::set_web`)와 같은 길 — 잠금 안에서 읽고 한 칸을 고치고 임시 파일로 바꾼다. 값이 None 이면 칸을 지운다(기본값)
    fn set_cell(&self, name: &str, key: &str, val: Option<&str>) {
        let _g = SA::lock();
        let path = self.file(name);
        let mut m = match SA::read_state(&path) {
            SA::FileState::Ok(m) => m,
            _ => serde_json::Map::new(),
        };
        match val {
            Some(v) => {
                m.insert(key.to_string(), json!(v));
            }
            None => {
                m.shift_remove(key);
            }
        }
        SA::write_object(&path, &m).unwrap();
    }

    fn conflict_files(&self) -> usize {
        fs::read_dir(self.dev.env.conflicts_dir()).map(|d| d.flatten().count()).unwrap_or(0)
    }
}

#[test]
fn na5_1_different_cells_both_kept_three_way() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "30", "odyssey.rawEdit": "1"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    assert_eq!(b.get("note.json").unwrap(), json!({"odyssey.card": "30", "odyssey.rawEdit": "1"}), "첫 받기");
    // 같은 바탕에서 서로 다른 칸을 고친다
    a.set_cell("note.json", "odyssey.card", Some("50"));
    b.set_cell("note.json", "odyssey.exportPaper", Some("A3"));
    a.sync();
    let rb = b.sync();
    assert!(rb.conflicts.is_empty(), "다른 칸은 충돌이 아니다: {rb:?}");
    a.sync();
    let want = json!({"odyssey.card": "50", "odyssey.rawEdit": "1", "odyssey.exportPaper": "A3"});
    assert_eq!(a.get("note.json").unwrap(), want, "A");
    assert_eq!(b.get("note.json").unwrap(), want, "B");
    assert_eq!(a.conflict_files() + b.conflict_files(), 0);
}

#[test]
fn na5_2_same_cell_server_value_wins_loser_goes_to_conflicts() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("pad.json", &json!({"odyssey.pad.card": "30"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.set_cell("pad.json", "odyssey.pad.card", Some("60"));
    b.set_cell("pad.json", "odyssey.pad.card", Some("90"));
    b.set_cell("pad.json", "padWbDock", Some("1"));
    a.sync(); // A 가 먼저 올렸다 = 서버 값
    let rb = b.sync();
    assert_eq!(rb.conflicts.len(), 1, "{rb:?}");
    a.sync();
    let want = json!({"odyssey.pad.card": "60", "padWbDock": "1"});
    assert_eq!(a.get("pad.json").unwrap(), want, "같은 칸은 서버 값, 다른 칸 padWbDock 은 남는다");
    assert_eq!(b.get("pad.json").unwrap(), want);
    assert_eq!(b.conflict_files(), 1, "진 쪽 값은 B 의 conflicts/ 에 남는다");
}

#[test]
fn na5_3_cell_deletion_propagates_and_unknown_cells_stay_local() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "ergo.ink.tool": "pen", "odyssey.lastVault": "이 PC 것"}));
    b.put("note.json", &json!({"odyssey.lastVault": "저 PC 것"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.sync();
    assert_eq!(b.get("note.json").unwrap()["ergo.ink.tool"], json!("pen"));
    // A 가 [기본값] 으로 되돌려 칸을 지운다 — 파일은 남고 칸만 없어진다
    a.set_cell("note.json", "ergo.ink.tool", None);
    a.sync();
    b.sync();
    let nb = b.get("note.json").unwrap();
    assert!(nb.get("ergo.ink.tool").is_none(), "지움이 퍼졌다: {nb}");
    assert_eq!(nb["odyssey.card"], json!("40"));
    // 흰 목록 밖 칸(마지막 볼트 id 같은 이 PC 것)은 서로 건드리지 않는다
    assert_eq!(nb["odyssey.lastVault"], json!("저 PC 것"));
    assert_eq!(a.get("note.json").unwrap()["odyssey.lastVault"], json!("이 PC 것"));
}

#[test]
fn na5_4_broken_or_unreadable_file_holds_and_other_files_continue() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.put("pad.json", &json!({"padWbDock": "1"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    // B 의 note.json 이 깨졌다(전송 중 잘림 같은) — 읽지도 쓰지도 않고 서버에서 지우지도 않는다
    fs::write(b.file("note.json"), b"{\"odyssey.card\": \"4").unwrap();
    a.set_cell("note.json", "odyssey.card", Some("70"));
    a.set_cell("pad.json", "padWbDock", Some("0"));
    a.sync();
    let rb = b.sync();
    assert_eq!(rb.broken, ["settings/note.json"], "{rb:?}");
    assert_eq!(rb.deleted_remote, 0, "{rb:?}");
    assert_eq!(fs::read(b.file("note.json")).unwrap(), b"{\"odyssey.card\": \"4", "깨진 파일은 덮지 않는다");
    assert_eq!(b.get("pad.json").unwrap()["padWbDock"], json!("0"), "멀쩡한 파일은 이어 맞춘다");
    // 서버(A)는 깨진 파일이 올라오지 않아 그대로
    a.sync();
    assert_eq!(a.get("note.json").unwrap()["odyssey.card"], json!("70"));
    // 사람이 고치면 이어 맞춘다
    b.put("note.json", &json!({"odyssey.card": "40"}));
    b.sync();
    assert_eq!(b.get("note.json").unwrap()["odyssey.card"], json!("70"), "고친 뒤 못 받은 판을 이어 받는다(커서를 붙들었다)");
}

#[test]
fn na5_5_missing_file_with_copy_record_is_a_hold_not_a_delete_nor_a_recreate() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    // 연동.md 16절: 복사 기록이 있는데 파일이 없다 = 동기화 폴더가 아직 안 내려받았을 수 있다
    fs::write(b.vault.join(".ergo").join("migrated.json"), serde_json::to_vec(&json!({"settings-note": {"status": "done"}})).unwrap()).unwrap();
    fs::remove_file(b.file("note.json")).unwrap();
    a.set_cell("note.json", "odyssey.card", Some("70"));
    a.sync();
    let rb = b.sync();
    assert_eq!(rb.deleted_remote, 0, "이 PC 에서 없어졌다고 서버에서 지우지 않는다: {rb:?}");
    assert!(!b.file("note.json").exists(), "복사 기록이 있으면 새로 만들지 않는다(볼트가 원본)");
    assert_eq!(rb.deferred, ["settings/note.json"], "미루고 알린다: {rb:?}");
    assert!(rb.failed.len() == 1 && rb.failed[0].contains("껐다 켜"), "까닭과 푸는 길을 알린다: {rb:?}");
    a.sync();
    assert_eq!(a.get("note.json").unwrap()["odyssey.card"], json!("70"), "서버의 것도 그대로");
    // 파일이 돌아오면 이어 맞춘다
    b.put("note.json", &json!({"odyssey.card": "40"}));
    let r = b.sync();
    eprintln!("복귀 뒤 = {r:?}");
    assert_eq!(b.get("note.json").unwrap()["odyssey.card"], json!("70"));
}

#[test]
fn na5_6_no_vault_folder_means_nothing_is_created_and_nothing_is_uploaded() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    fs::remove_dir_all(b.vault.join(".ergo")).unwrap(); // 이동식 드라이브가 빠진 것처럼
    let rb = b.sync();
    assert!(!b.vault.join(".ergo").exists(), "빈 볼트를 되살리지 않는다");
    assert_eq!((rb.pulled, rb.pushed, rb.deleted_remote), (0, 0, 0), "{rb:?}");
}

#[test]
fn na5_7_colors_file_merges_per_line_and_keeps_hand_written_lines() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put_text("app-colors.txt", "# ergo app colors v1\nnote=#112233\npad=#445566\n");
    b.put_text("app-colors.txt", "# ergo app colors v1\n# 이 PC 메모\nhub=#abcdef\n");
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.sync();
    let (ta, tb) = (a.text("app-colors.txt").unwrap(), b.text("app-colors.txt").unwrap());
    for t in [&ta, &tb] {
        assert!(t.contains("note=#112233") && t.contains("pad=#445566") && t.contains("hub=#abcdef"), "세 줄 모두: {t}");
    }
    assert!(tb.contains("# 이 PC 메모"), "손으로 쓴 줄은 그대로: {tb}");
    // 서로 다른 줄을 고친다 + 한쪽이 줄을 지운다([기본값] = 줄 없음)
    a.put_text("app-colors.txt", &ta.replace("note=#112233", "note=#999999"));
    b.put_text("app-colors.txt", &tb.replace("pad=#445566\n", ""));
    a.sync();
    b.sync();
    a.sync();
    for (n, d) in [("A", &a), ("B", &b)] {
        let t = d.text("app-colors.txt").unwrap();
        assert!(t.contains("note=#999999"), "{n}: {t}");
        assert!(!t.contains("pad=#445566"), "{n} 줄 지움이 퍼졌다: {t}");
        assert!(t.contains("hub=#abcdef"), "{n}: {t}");
    }
}

#[test]
fn na5_8_phone_without_colors_neither_reads_nor_writes_the_color_file() {
    let Some(srv) = Srv::start() else { return };
    let (a, ph) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "phone", false));
    a.put_text("app-colors.txt", "# ergo app colors v1\nnote=#112233\n");
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    ph.connect(&srv);
    a.sync();
    ph.sync();
    assert_eq!(ph.get("note.json").unwrap()["odyssey.card"], json!("40"));
    assert!(!ph.file("app-colors.txt").exists(), "폰 볼트에는 색 파일을 만들지 않는다");
    ph.set_cell("note.json", "odyssey.card", Some("55"));
    ph.sync();
    a.sync();
    assert_eq!(a.get("note.json").unwrap()["odyssey.card"], json!("55"));
    assert!(a.text("app-colors.txt").unwrap().contains("note=#112233"), "데스크톱 색은 그대로");
}

#[test]
fn na5_9_app_writes_during_sync_never_lose_a_cell() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "1"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    b.set_cell("note.json", "odyssey.rawEdit", Some("B-cell"));
    b.sync();
    // A 의 앱이 칸을 계속 고치는 동안(잠금 안 읽고-고치고-쓰기) 맞춤이 돈다
    let writer = {
        let file = a.file("note.json");
        std::thread::spawn(move || {
            for i in 1..=60 {
                let _g = SA::lock();
                let mut m = match SA::read_state(&file) {
                    SA::FileState::Ok(m) => m,
                    other => panic!("읽지 못함: {other:?}"),
                };
                m.insert("odyssey.exportPaper".into(), json!(format!("v{i}")));
                m.insert("ergo.ink.tool".into(), json!(format!("t{i}")));
                SA::write_object(&file, &m).unwrap();
                drop(_g);
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    };
    while !writer.is_finished() {
        let _ = a.try_sync();
        let _ = b.try_sync();
    }
    writer.join().unwrap();
    for _ in 0..3 {
        a.sync();
        b.sync();
    }
    for (n, d) in [("A", &a), ("B", &b)] {
        let f = d.get("note.json").unwrap();
        assert_eq!(f["odyssey.exportPaper"], json!("v60"), "{n}: {f}");
        assert_eq!(f["ergo.ink.tool"], json!("t60"), "{n}: {f}");
        assert_eq!(f["odyssey.rawEdit"], json!("B-cell"), "{n}: 다른 기기의 칸을 잃지 않았다: {f}");
        assert_eq!(f["odyssey.card"], json!("1"), "{n}: {f}");
    }
}

#[test]
fn na5_10_upgrade_first_sync_with_server_values_merges_cells_not_whole_file() {
    let Some(srv) = Srv::start() else { return };
    let (a, b, c) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true), SetDev::new(&srv, "pc-c", true));
    // 먼저 올라온 기기(A)의 값이 서버에 있다
    a.put("note.json", &json!({"odyssey.card": "30", "odyssey.rawEdit": "1"}));
    a.put_text("app-colors.txt", "# ergo app colors v1\nnote=#111111\n");
    a.connect(&srv);
    a.sync();
    // 업그레이드한 B: 이 PC 에 이미 있는 값(바탕 기록 없음) — 같은 칸 하나, 다른 칸 둘
    b.put("note.json", &json!({"odyssey.card": "80", "odyssey.exportPaper": "A4", "ergo.ink.tool": "pen"}));
    b.put_text("app-colors.txt", "# ergo app colors v1\npad=#222222\nnote=#333333\n");
    b.connect(&srv);
    let rb = b.sync();
    assert!(rb.pushed >= 1, "{rb:?}");
    let nb = b.get("note.json").unwrap();
    assert_eq!(nb, json!({"odyssey.card": "30", "odyssey.rawEdit": "1", "odyssey.exportPaper": "A4", "ergo.ink.tool": "pen"}), "같은 칸은 서버 값, 나머지는 양쪽 것 모두: {nb}");
    let tb = b.text("app-colors.txt").unwrap();
    assert!(tb.contains("note=#111111") && tb.contains("pad=#222222"), "{tb}");
    assert_eq!(b.conflict_files(), 1 + 1, "note.json 의 card, colors 의 note 한 칸씩 남는다");
    // 처음 연결하는 C 는 빈 볼트 — 서버의 합친 값을 받는다
    c.connect(&srv);
    a.sync();
    c.sync();
    assert_eq!(c.get("note.json").unwrap(), nb);
    assert_eq!(a.get("note.json").unwrap(), nb, "A 도 B 의 칸을 받았다");
}

#[test]
fn na5_11_off_switch_leaves_the_vault_alone() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    let off = |d: &SetDev| D::spec(&d.paths(), Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: false }, None);
    let r = sync_once_with(&b.dev.env, &off(&b)).unwrap();
    assert_eq!((r.pulled, r.pushed), (0, 0), "{r:?}");
    assert!(b.get("note.json").is_none(), "끈 영역은 볼트에 아무것도 쓰지 않는다");
}

#[test]
fn na5_12_first_pull_with_copy_record_but_no_file_refuses_to_create_and_catches_up_later() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    a.sync();
    // B 의 동기화 폴더가 기록(migrated.json)만 내려받고 설정 파일은 아직이다
    fs::write(b.vault.join(".ergo").join("migrated.json"), serde_json::to_vec(&json!({"settings-note": {"status": "done"}})).unwrap()).unwrap();
    b.connect(&srv);
    let rb = b.sync();
    assert!(!b.file("note.json").exists(), "기록이 있으면 새로 만들지 않는다");
    assert_eq!(rb.failed.len(), 1, "알린다: {rb:?}");
    // 파일이 내려오면(여기서는 손으로 둠) 서버 값과 합쳐 이어 간다 — 같은 칸은 서버 값
    b.put("note.json", &json!({"odyssey.card": "1", "ergo.ink.tool": "pen"}));
    b.sync();
    a.sync();
    let want = json!({"odyssey.card": "40", "ergo.ink.tool": "pen"});
    assert_eq!(b.get("note.json").unwrap(), want);
    assert_eq!(a.get("note.json").unwrap(), want);
}

// ---------- R0746 나5 결함 찾기 1회차 — 검토 a(`rva_*`) 재현 시험을 고친 기대로 옮김 ----------

fn rva_spec(d: &SetDev, on: bool, colors: bool) -> Spec {
    let mut p = d.paths();
    p.settings.colors = colors;
    D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: on }, None)
}

fn rva_cursor(d: &SetDev) -> i64 {
    d.dev.env.load_state().unwrap().cursor
}

fn rva_state_files(d: &SetDev) -> usize {
    d.dev.env.load_state().unwrap().files.keys().filter(|k| k.starts_with("settings/")).count()
}

fn rva_record(d: &SetDev) -> serde_json::Map<String, Value> {
    SA::try_read_record(&d.vault).unwrap()
}

/// 앱의 칸 쓰기(`vault_settings::set_web`)가 지키는 16절 — 기록이 있는데 파일이 없거나 깨졌으면 쓰지 않는다(Err). 없을 때만 새로 만든다
fn rva_app_set_cell(d: &SetDev, name: &str, key: &str, val: &str) -> Result<(), String> {
    let _g = SA::lock();
    let rec_name = format!("settings-{}", name.trim_end_matches(".json"));
    let recorded = SA::try_read_record(&d.vault)?.contains_key(&rec_name);
    let (mut m, state_ok) = match SA::read_state(&d.file(name)) {
        SA::FileState::Ok(m) => (m, true),
        SA::FileState::Missing | SA::FileState::Broken(_) if recorded => return Err("기록이 있어 새로 만들지 않아요".into()),
        _ => (serde_json::Map::new(), false),
    };
    let _ = state_ok;
    m.insert(key.to_string(), json!(val));
    SA::write_object(&d.file(name), &m).map_err(|e| e.to_string())?;
    SA::record_put(&d.vault, &rec_name, json!({"status": "copied", "from": "localStorage", "files": m.len()}));
    Ok(())
}

/// rva_1 — 기록이 있는데 파일이 없으면 붙든다(커서는 0 으로 돌아가지 않는다). 스위치를 껐다 켜면 기록을 지워 서버 값으로 파일을 다시 만든다
#[test]
fn rva_1_missing_file_with_record_holds_and_the_switch_toggle_releases_it() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    assert!(rva_record(&b).contains_key("settings-note"), "엔진이 만든 파일에도 복사 기록이 남는다");
    fs::remove_file(b.file("note.json")).unwrap();
    a.set_cell("note.json", "odyssey.card", Some("70"));
    a.sync();
    let r1 = b.sync();
    let c1 = rva_cursor(&b);
    let r2 = b.sync();
    assert_eq!((r1.failed.len(), r2.failed.len()), (1, 1), "붙든 까닭을 알린다: {r1:?} {r2:?}");
    assert!(r1.failed[0].contains("껐다 켜"), "푸는 길을 알린다: {:?}", r1.failed);
    assert!(c1 > 0 && rva_cursor(&b) == c1, "붙든 동안 커서는 0 으로 돌아가지 않고 제자리다: {c1} {}", rva_cursor(&b));
    assert!(!b.file("note.json").exists(), "붙든 동안은 새로 만들지 않는다");
    // 스위치를 끔 → 켬
    let p = b.paths();
    D::set_areas(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: false }).unwrap();
    sync_once_with(&b.dev.env, &rva_spec(&b, false, true)).unwrap();
    D::set_areas(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: true }).unwrap();
    let r3 = b.sync();
    assert!(r3.failed.is_empty(), "{r3:?}");
    assert_eq!(b.get("note.json").unwrap(), json!({"odyssey.card": "70"}), "서버 값으로 다시 만들어졌다");
    let c3 = rva_cursor(&b);
    assert!(c3 > 0 && c3 >= c1, "커서가 앞으로 갔다: {c3}");
    assert!(rva_record(&b).contains_key("settings-note"), "다시 만든 파일은 기록이 다시 생긴다");
}

/// rva_1 의 짝 — 깨진 파일은 스위치를 껐다 켜도 풀리지 않는다(고치는 것이 먼저)
#[test]
fn rva_1b_release_leaves_a_broken_file_and_a_present_file_alone() {
    let Some(srv) = Srv::start() else { return };
    let b = SetDev::new(&srv, "pc-b", true);
    SA::write_object(&b.file("note.json"), &serde_json::Map::new()).unwrap();
    fs::write(b.file("pad.json"), b"{broken").unwrap();
    fs::write(b.vault.join(".ergo").join("migrated.json"), serde_json::to_vec(&json!({"settings-note": {}, "settings-pad": {}, "settings-colors": {}, "settings-other": {}})).unwrap()).unwrap();
    let gone = SA::release_missing(&b.vault.join(".ergo").join("settings"));
    assert_eq!(gone, ["settings/colors.json"], "없는 파일(색)의 서버 경로를 돌려주고 그 기록만 지운다");
    let rec = rva_record(&b);
    assert!(rec.contains_key("settings-note") && rec.contains_key("settings-pad") && rec.contains_key("settings-other"), "{rec:?}");
}

/// rva_2 — 색 맞춤이 한 실행만 꺼졌다 켜져도(갈래 신원이 바뀜) 그사이 다른 기기의 색 판을 받는다
#[test]
fn rva_2_colors_flag_off_for_one_run_still_receives_the_remote_color_change() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put_text("app-colors.txt", "# ergo app colors v1\nnote=#111111\n");
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    assert!(b.text("app-colors.txt").unwrap().contains("note=#111111"));
    a.put_text("app-colors.txt", "# ergo app colors v1\nnote=#222222\n");
    a.sync();
    sync_once_with(&b.dev.env, &rva_spec(&b, true, false)).unwrap(); // B 의 한 실행은 색을 맞추지 않는다
    b.sync();
    let t = b.text("app-colors.txt").unwrap();
    assert!(t.contains("note=#222222"), "A 의 새 색을 받아야 한다: {t}");
}

/// rva_3 — 엔진이 만든 파일이 없어진 뒤 앱이 칸 하나로 되살리지 못한다(복사 기록) → 다른 칸의 지움이 퍼지지 않는다. 파일이 없어진 사이 다른 기기가 고쳐도 서버 값이 이어진다
#[test]
fn rva_3_app_cannot_recreate_an_engine_made_file_with_one_cell() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "ergo.ink.tool": "pen"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    assert_eq!(b.get("note.json").unwrap()["ergo.ink.tool"], json!("pen"));
    fs::remove_file(b.file("note.json")).unwrap();
    assert!(rva_app_set_cell(&b, "note.json", "odyssey.rawEdit", "1").is_err(), "기록이 있어 앱이 새 파일을 만들지 못한다");
    assert!(!b.file("note.json").exists());
    let rb = b.sync();
    a.sync();
    assert!(rb.failed.is_empty() && rb.pushed == 0, "{rb:?}");
    assert_eq!(a.get("note.json").unwrap(), json!({"odyssey.card": "40", "ergo.ink.tool": "pen"}), "A 의 칸이 그대로다");
    // 깨진 파일도 같다 — 앱이 옆으로 치우고 칸 하나로 새로 쓰지 못한다
    fs::write(b.file("note.json"), b"{broken").unwrap();
    assert!(rva_app_set_cell(&b, "note.json", "odyssey.rawEdit", "1").is_err());
}

/// rva_4 — 같은 칸 충돌인데 이 기기 폴더에 쓸 수 없어도 맞출 때마다 같은 conflicts/ 파일이 쌓이지 않는다
#[test]
fn rva_4_unwritable_settings_folder_does_not_pile_up_identical_conflict_files() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("pad.json", &json!({"odyssey.pad.card": "30"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.set_cell("pad.json", "odyssey.pad.card", Some("60"));
    b.set_cell("pad.json", "odyssey.pad.card", Some("90"));
    a.sync();
    let deny = Deny::replace(&b.file("pad.json"));
    let mut counts = Vec::new();
    for _ in 0..3 {
        let r = b.sync();
        counts.push((b.conflict_files(), r.failed.len()));
    }
    drop(deny);
    assert!(counts.iter().all(|c| c.1 == 1), "쓰지 못한 것은 한 줄로 알린다: {counts:?}");
    assert_eq!(counts.last().unwrap().0, 1, "같은 충돌이 맞출 때마다 새 파일: {counts:?}");
    // 풀리면 서버 값을 받고, 진 값(90)은 그 한 파일에 남아 있다
    b.sync();
    assert_eq!(b.get("pad.json").unwrap(), json!({"odyssey.pad.card": "60"}));
    assert_eq!(b.conflict_files(), 1);
}

/// rva_5 — 스위치를 끈 동안 다른 기기가 지운 칸은 켜도 되살아나지 않고 가짜 충돌 파일도 없다(끌 때 기준을 둔다 → 켜면 3자 합치기)
#[test]
fn rva_5_cell_deleted_elsewhere_while_off_stays_deleted_on_turning_on() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "ergo.ink.tool": "pen"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    sync_once_with(&b.dev.env, &rva_spec(&b, false, true)).unwrap(); // B 끔
    assert_eq!(rva_state_files(&b), 1, "끈 동안에도 기준(기록)은 남는다");
    a.set_cell("note.json", "ergo.ink.tool", None); // A 가 [기본값]
    a.sync();
    b.sync(); // B 다시 켬
    a.sync();
    let (na, nb) = (a.get("note.json").unwrap(), b.get("note.json").unwrap());
    assert!(na.get("ergo.ink.tool").is_none() && nb.get("ergo.ink.tool").is_none(), "되살아났다: A={na} B={nb}");
    assert_eq!((a.conflict_files(), b.conflict_files()), (0, 0), "가짜 충돌 파일");
    // 다른 볼트로 바뀌면(신원이 바뀜) 기준을 버리고 바탕 없이 합친다 — 한쪽에만 있는 칸은 남는다
    let other = SetDev::new(&srv, "pc-b2", true);
    other.put("note.json", &json!({"ergo.ink.tool": "marker"}));
    let mut p = b.paths();
    p.settings.dir = Some(other.vault.join(".ergo").join("settings"));
    let moved = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: true }, None);
    sync_once_with(&b.dev.env, &moved).unwrap();
    assert_eq!(other.get("note.json").unwrap(), json!({"odyssey.card": "40", "ergo.ink.tool": "marker"}), "새 볼트는 서버 값과 합쳐진다");
}

fn rva_spec_hub(d: &SetDev) -> Spec {
    D::spec(&d.paths(), Areas { hub_todo: true, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: true }, None)
}

/// rva_6 — settings 영역이 깨진 파일로 커서를 붙든 동안에도 허브 할 일은 오가고 같은 판을 다시 받지 않는다
#[test]
fn rva_6_held_settings_cursor_does_not_stop_hub_tasks() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    connect_with(&a.dev.env, &rva_spec_hub(&a), &srv.base, &srv.code(), PW, &a.dev.name).unwrap();
    connect_with(&b.dev.env, &rva_spec_hub(&b), &srv.base, &srv.code(), PW, &b.dev.name).unwrap();
    sync_once_with(&a.dev.env, &rva_spec_hub(&a)).unwrap();
    sync_once_with(&b.dev.env, &rva_spec_hub(&b)).unwrap();
    fs::write(b.file("note.json"), b"{broken").unwrap();
    a.set_cell("note.json", "odyssey.card", Some("70"));
    sync_once_with(&a.dev.env, &rva_spec_hub(&a)).unwrap();
    sync_once_with(&b.dev.env, &rva_spec_hub(&b)).unwrap();
    let held = rva_cursor(&b);
    a.dev.new_task("held task", "2026-12-12T10:00:00");
    sync_once_with(&a.dev.env, &rva_spec_hub(&a)).unwrap();
    let r1 = sync_once_with(&b.dev.env, &rva_spec_hub(&b)).unwrap();
    let r2 = sync_once_with(&b.dev.env, &rva_spec_hub(&b)).unwrap();
    assert_eq!(b.dev.titles(), ["held task"]);
    assert_eq!((r1.pulled, r2.pulled), (1, 0), "같은 판을 다시 받지 않는다");
    assert_eq!(rva_cursor(&b), held, "커서는 붙들린 채");
}

/// rva_7 — 색 파일 왕복: 대문자·옛 공용 테마·모르는 값·겹친 줄·깨진 색이 섞여도 앱의 읽기와 같은 뜻으로 모인다
#[test]
fn rva_7_color_round_trip_keeps_meaning() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put_text("app-colors.txt", "# ergo app colors v1\r\nnote=#2F86FF\r\npad.theme=Light\r\ntheme=dark\r\nviewer=#abc\r\nhub=#00ff00\r\nhub=#zzzzzz\r\nlauncher.theme=sepia\r\n");
    b.put_text("app-colors.txt", "# hand header\nlauncher=#123456\nnote.theme=dark\n");
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.sync();
    let want = json!({"note": "#2f86ff", "pad.theme": "light", "theme": "dark", "hub": "#00ff00", "launcher.theme": "dark", "launcher": "#123456", "note.theme": "dark"});
    for d in [&a, &b] {
        let got = Value::Object(SA::color_map(&d.text("app-colors.txt").unwrap()));
        assert_eq!(got, want, "{} 의 색 파일: {:?}", d.dev.name, d.text("app-colors.txt"));
    }
    assert!(a.text("app-colors.txt").unwrap().contains("viewer=#abc"), "깨진 줄은 지우지 않는다(올리지도 않는다)");
    assert!(!b.text("app-colors.txt").unwrap().contains("viewer"), "깨진 줄은 올라가지 않았다");
}

/// rva_8 — 정해 둔 볼트에 닿지 못한 실행(자리를 모름 + hold)은 이 영역의 기록·커서를 그대로 두고, 돌아온 실행이 3자 합치기를 이어 간다
#[test]
fn rva_8_unreachable_vault_run_rests_and_keeps_the_base() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "ergo.ink.tool": "pen"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    let (rec0, cur0) = (rva_state_files(&b), rva_cursor(&b));
    let mut p = b.paths();
    p.settings = SettingsPlace { dir: None, colors: false, hold: Some("정해 둔 볼트에 닿지 못해요".into()), wrote: None };
    let missing = D::spec(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: true }, None);
    a.set_cell("note.json", "ergo.ink.tool", None);
    a.sync();
    sync_once_with(&b.dev.env, &missing).unwrap();
    assert_eq!((rva_state_files(&b), rva_cursor(&b)), (rec0, cur0), "쉬는 동안 기록과 커서는 그대로");
    b.sync();
    a.sync();
    let (na, nb) = (a.get("note.json").unwrap(), b.get("note.json").unwrap());
    assert!(na.get("ergo.ink.tool").is_none() && nb.get("ergo.ink.tool").is_none(), "지운 칸이 되살아났다: A={na} B={nb}");
}

/// 칸 상한(4 KiB) — 넘는 값은 올리지도 받지도 않고, 이 기기의 값은 서버 값이 와도 지워지지 않는다
#[test]
fn na5_13_oversize_cell_is_neither_sent_nor_erased() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    let big = "x".repeat(SA::MAX_VALUE + 1);
    let fit = "y".repeat(SA::MAX_VALUE);
    a.put("note.json", &json!({"odyssey.card": "40", "ergo.ink.tool": big}));
    b.put("note.json", &json!({"odyssey.exportPaper": fit}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.sync();
    let (na, nb) = (a.get("note.json").unwrap(), b.get("note.json").unwrap());
    assert_eq!(na["ergo.ink.tool"], json!(big), "A 의 큰 값은 지워지지 않는다");
    assert!(nb.get("ergo.ink.tool").is_none(), "큰 값은 올라가지 않았다");
    assert_eq!(na["odyssey.exportPaper"], json!(fit), "상한과 같은 값은 오간다");
    assert_eq!(nb["odyssey.card"], json!("40"));
}

// ---------- R0746 나5 결함 찾기 2회차 — 검토 a(`r2a_*`)·보안 b(`x*`) 재현 시험을 고친 기대로 옮김 ----------

/// r2a_1 — 엔진이 만든 파일의 기록은 '새로 만들지 않는' 보호만 한다(`from: "sync"`): 탭의 첫 가져오기를 건너뛰게 하지 않는다(껍데기 시험 `a_file_the_engine_made_still_gets_the_tabs_first_import`)
#[test]
fn r2a_1_engine_made_file_record_is_marked_so_the_tabs_first_import_still_runs() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    let rec = SA::try_read_record(&b.vault).unwrap();
    assert_eq!(rec["settings-note"]["from"], json!(SA::FROM_SYNC), "{rec:?}");
    // 앱(탭)이 가져오기를 마치면 같은 이름의 기록을 덮는다 — 엔진이 만든 기록만 덮고 탭의 기록은 그대로
    SA::record_import(&b.vault, "settings-note", json!({"status": "skipped-exists", "from": "localStorage"}));
    assert_eq!(SA::try_read_record(&b.vault).unwrap()["settings-note"]["from"], json!("localStorage"));
    SA::record_import(&b.vault, "settings-note", json!({"status": "copied", "from": "x"}));
    assert_eq!(SA::try_read_record(&b.vault).unwrap()["settings-note"]["from"], json!("localStorage"), "탭의 기록은 다시 덮지 않는다");
}

/// r2a_2 — 한 번 맞춘 파일이 맞춤 한 번 동안만 없다가 같은 내용으로 돌아와도 그사이 다른 기기가 기본값으로 돌린 칸이 되살아나지 않는다(바탕을 지닌다)
#[test]
fn r2a_2_transient_missing_then_return_keeps_the_base_and_does_not_resurrect_a_reset_cell() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "odyssey.rawEdit": "1"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    let saved = fs::read(b.file("note.json")).unwrap();
    fs::remove_file(b.file("note.json")).unwrap();
    b.sync();
    a.set_cell("note.json", "odyssey.rawEdit", None);
    a.sync();
    fs::write(b.file("note.json"), &saved).unwrap();
    b.sync();
    a.sync();
    assert_eq!(a.get("note.json").unwrap(), json!({"odyssey.card": "40"}), "A 가 기본값으로 돌린 칸이 되살아났다");
    assert_eq!(b.get("note.json").unwrap(), json!({"odyssey.card": "40"}));
}

/// r2a_2b — 순서만 다르다: A 가 먼저 칸을 지우고 B 는 파일이 없는 동안 맞춘다(붙듦). 안내문대로 파일을 되살리면 맞게 된다
#[test]
fn r2a_2b_reset_before_the_missing_run_and_restoring_the_file_as_the_hint_says() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "odyssey.rawEdit": "1"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    let saved = fs::read(b.file("note.json")).unwrap();
    a.set_cell("note.json", "odyssey.rawEdit", None);
    a.sync();
    fs::remove_file(b.file("note.json")).unwrap();
    let r = b.sync();
    assert!(r.failed.len() == 1 && r.failed[0].contains("되살리거나"), "붙들고 까닭을 알린다: {r:?}");
    fs::write(b.file("note.json"), &saved).unwrap();
    b.sync();
    a.sync();
    assert_eq!(a.get("note.json").unwrap(), json!({"odyssey.card": "40"}), "A 가 기본값으로 돌린 칸이 되살아났다");
    assert_eq!(b.get("note.json").unwrap(), json!({"odyssey.card": "40"}));
    assert_eq!((a.conflict_files(), b.conflict_files()), (0, 0));
}

/// r2a_3 — 이 기기가 고친 칸이 올라가기 전에 파일이 맞춤 한 번 동안 없었다가 돌아와도 고친 값을 잃지 않는다(충돌 사본으로 가지 않는다)
#[test]
fn r2a_3_transient_missing_keeps_this_devices_unsent_edit() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    b.set_cell("note.json", "odyssey.card", Some("55"));
    let saved = fs::read(b.file("note.json")).unwrap();
    fs::remove_file(b.file("note.json")).unwrap();
    b.sync();
    fs::write(b.file("note.json"), &saved).unwrap();
    b.sync();
    a.sync();
    assert_eq!(a.get("note.json").unwrap()["odyssey.card"], json!("55"), "B 가 고친 값을 잃었다");
    assert_eq!((a.conflict_files(), b.conflict_files()), (0, 0), "충돌 사본이 생겼다");
}

/// r2a_4 — 패드 B1: 휴지통 실패로 붙든 동안 붙든 판 앞뒤의 다른 변경을 놓치지 않고, 막힘이 풀리면 붙든 묘비를 마저 따른다(회귀 막이)
#[test]
fn r2a_4_b1_hold_then_unblock_follows_the_tomb_and_misses_no_later_change() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.connect(&srv, true, false);
    b.connect(&srv, true, false);
    a.put_docs("x.odpad", &sheet_bytes("x"));
    a.put_docs("y.odpad", &sheet_bytes("y1"));
    a.sync(true, false);
    b.sync(true, false);
    fs::write(b.docs.join(".trash"), b"in the way").unwrap();
    a.put_docs("early.odpad", &sheet_bytes("e"));
    a.sync(true, false);
    fs::remove_file(a.docs.join("x.odpad")).unwrap();
    a.put_docs("later.odpad", &sheet_bytes("later"));
    a.sync(true, false);
    let r = b.try_sync(true, false).unwrap();
    assert_eq!(r.failed.len(), 1, "{r:?}");
    a.put_docs("y.odpad", &sheet_bytes("y2"));
    a.sync(true, false);
    a.put_docs("y.odpad", &sheet_bytes("y3"));
    fs::remove_file(a.docs.join("later.odpad")).unwrap();
    a.sync(true, false);
    let r = b.try_sync(true, false).unwrap();
    assert_eq!(b.doc("y.odpad"), Some(sheet_bytes("y3")), "{r:?}");
    // 'later' 의 묘비도 같은 막힌 휴지통을 타므로 x 와 함께 붙든다(되살아나지도, 놓치지도 않는다)
    assert!(b.doc("later.odpad").is_some() && b.doc("early.odpad").is_some(), "{r:?} {:?}", b.doc_names());
    assert_eq!(r.failed.len(), 2, "{r:?}");
    assert!(b.doc("x.odpad").is_some(), "아직 못 옮김");
    a.sync(true, false);
    assert!(a.doc("x.odpad").is_none(), "휴지통 실패 뒤 되살아났다");
    fs::remove_file(b.docs.join(".trash")).unwrap();
    b.try_sync(true, false).unwrap();
    assert!(b.doc("x.odpad").is_none() && b.doc("later.odpad").is_none(), "붙든 묘비를 마저 따른다");
    a.sync(true, false);
    assert!(a.doc("x.odpad").is_none() && a.doc("later.odpad").is_none());
    assert_eq!(cursor_of(&b), cursor_of(&a));
}

/// r2a_5 — 열린 계산서(busy)를 붙든 동안에도 다른 영역(pad/lib) 변경을 받고, 닫으면 붙든 것을 받는다(회귀 막이)
#[test]
fn r2a_5_busy_hold_across_docs_and_lib_areas() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (PadDev::new(&srv, "pc-a"), PadDev::new(&srv, "pc-b"));
    a.put_docs("o.odpad", &sheet_bytes("1"));
    a.put_lib("mysel/sel-1.mdsel", br#"{"v":1}"#);
    a.connect(&srv, true, true);
    b.connect(&srv, true, true);
    a.sync(true, true);
    b.sync(true, true);
    a.put_docs("o.odpad", &sheet_bytes("2"));
    a.sync(true, true);
    a.put_lib("mysel/sel-1.mdsel", br#"{"v":2}"#);
    a.sync(true, true);
    b.set_open(&["o.odpad"]);
    let r = b.sync(true, true);
    assert_eq!(b.lib("mysel/sel-1.mdsel"), Some(br#"{"v":2}"#.to_vec()), "{r:?}");
    a.put_lib("mysel/sel-1.mdsel", br#"{"v":3}"#);
    a.sync(true, true);
    let r = b.sync(true, true);
    assert_eq!(b.lib("mysel/sel-1.mdsel"), Some(br#"{"v":3}"#.to_vec()), "{r:?}");
    b.set_open(&[]);
    b.sync(true, true);
    assert_eq!(b.doc("o.odpad"), Some(sheet_bytes("2")));
    assert_eq!(cursor_of(&b), cursor_of(&a));
}

/// x2 — 이 기기 칸이 상한(4 KiB)을 넘는 값이 되어도 '모르는 칸'이다: 다른 기기의 그 칸이 지워지지 않고 이 기기 파일의 값도 그대로 남는다
#[test]
fn x2_oversize_local_cell_with_a_base_is_unknown_not_deleted_elsewhere() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "odyssey.exportPaper": "A4"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.sync();
    let big = "x".repeat(SA::MAX_VALUE + 1);
    b.put("note.json", &json!({"odyssey.card": "41", "odyssey.exportPaper": big}));
    let rb = b.sync();
    a.sync();
    b.sync();
    let (na, nb) = (a.get("note.json").unwrap(), b.get("note.json").unwrap());
    assert_eq!(na, json!({"odyssey.card": "41", "odyssey.exportPaper": "A4"}), "A 의 칸이 지워졌거나 다른 칸이 안 갔다: {na} {rb:?}");
    assert_eq!(nb["odyssey.exportPaper"], json!(big), "이 기기의 값은 그대로 두었다(서버 값을 덮어쓰지 않았다)");
    // 서버에서 그 칸이 바뀌어도 받을 때만 값이 정리된다 — 지움으로 퍼지지 않는다
    a.set_cell("note.json", "odyssey.exportPaper", Some("A3"));
    a.sync();
    b.sync();
    a.sync();
    assert_eq!(a.get("note.json").unwrap()["odyssey.exportPaper"], json!("A3"));
    assert_eq!(b.get("note.json").unwrap()["odyssey.exportPaper"], json!("A3"), "서버의 새 값을 받는다");
}

/// x1 — 파일이 없고 맞춤이 한 번도 안 돈 채 스위치를 껐다 켜고 앱이 칸 하나로 파일을 만들어도 다른 칸의 지움이 퍼지지 않는다(끔→켬이 동기화 기준도 지운다)
#[test]
fn x1_release_also_forgets_the_sync_base_so_a_one_cell_file_does_not_delete_the_rest() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40", "ergo.ink.tool": "pen", "odyssey.rawEdit": "1"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    fs::remove_file(b.file("note.json")).unwrap();
    let p = b.paths();
    D::set_areas(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: false }).unwrap();
    D::set_areas(&p, Areas { hub_todo: false, hub_settings: false, note: false, pad_docs: false, pad_lib: false, settings: true }).unwrap();
    assert_eq!(rva_state_files(&b), 0, "없는 파일의 동기화 기준도 지웠다");
    rva_app_set_cell(&b, "note.json", "odyssey.exportPaper", "A3").expect("기록이 풀려 새 파일이 만들어진다");
    b.sync();
    a.sync();
    let want = json!({"odyssey.card": "40", "ergo.ink.tool": "pen", "odyssey.rawEdit": "1", "odyssey.exportPaper": "A3"});
    assert_eq!(a.get("note.json").unwrap(), want, "다른 칸이 지워졌다");
    assert_eq!(b.get("note.json").unwrap(), want);
}

/// x3 — 같은 충돌은 사본 하나만(내용이 같으면 새로 만들지 않는다), 사본에는 진 쪽(이 기기)의 값이 든다
#[test]
fn x3_conflict_copy_holds_the_losing_value_and_is_not_duplicated() {
    let Some(srv) = Srv::start() else { return };
    let (a, b) = (SetDev::new(&srv, "pc-a", true), SetDev::new(&srv, "pc-b", true));
    a.put("note.json", &json!({"odyssey.card": "40"}));
    a.connect(&srv);
    b.connect(&srv);
    a.sync();
    b.sync();
    a.set_cell("note.json", "odyssey.card", Some("SERVERVAL"));
    b.set_cell("note.json", "odyssey.card", Some("LOCALVAL"));
    a.sync();
    b.sync();
    assert_eq!(b.conflict_files(), 1);
    let copy = fs::read_dir(b.dev.env.conflicts_dir()).unwrap().flatten().next().map(|e| fs::read_to_string(e.path()).unwrap()).unwrap();
    assert!(copy.contains("LOCALVAL") && !copy.contains("SERVERVAL"), "{copy}");
    b.sync();
    assert_eq!(b.conflict_files(), 1);
}
