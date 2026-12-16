//! 동기화 영역(R0726 4a) 종단 시험 — 영역이 둘 이상 켜진 엔진을 **진짜 `ergo-note-server`** 로 시험한다. 서버 찾기·띄우기는 `todosync_e2e.rs` 와 같다
//! (못 찾으면 실패, 건너뛰려면 `TODOSYNC_E2E=skip`). 값은 지어낸 것이고 폴더는 임시 폴더다. 영역 `a/`·`b/` 는 둘 다 허브 할 일 자료 폴더(`HubTodoArea::with_prefix`)다.
//! 재현의 바탕: 4a 결함 찾기 1회차(`rev-4a` 의 `xarea`·`xorder`).

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use drawbom_core::todosync::crypto::{CHECK_TEXT, NOTE_CHECK_TEXT};
use drawbom_core::todosync::layout::HubTodoArea;
use drawbom_core::todosync::{connect, connect_with, status_with, sync_once, sync_once_with, Area, Env, ErrKind, Merge, Report, Spec, SyncError, Unreadable};
use serde_json::{json, Value};

mod todosync_common;
use todosync_common::server_bin;

const PW: &str = "시험용 볼트 암호 영역 1234";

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


/// 기기 = `<root>/<이름>/{data-<영역>, state}`. 영역마다 자료 폴더가 따로다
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

    fn dir(&self, dev: &str, area: &str) -> PathBuf {
        self.base(dev).join(format!("data-{area}"))
    }

    fn env(&self, dev: &str) -> Env {
        Env::new(self.base(dev).join("data"), self.base(dev).join("state"))
    }

    fn spec(&self, dev: &str, prefixes: &[&str]) -> Spec {
        self.spec_with(dev, prefixes, CHECK_TEXT)
    }

    fn spec_with(&self, dev: &str, prefixes: &[&str], check: &str) -> Spec {
        Spec::new(prefixes.iter().map(|p| Box::new(HubTodoArea::with_prefix(self.dir(dev, p.trim_end_matches('/')), p)) as Box<dyn Area>).collect(), check).unwrap()
    }

    fn connect(&self, dev: &str, prefixes: &[&str]) {
        connect_with(&self.env(dev), &self.spec(dev, prefixes), &self.srv.base, &self.srv.code(), PW, dev).unwrap();
    }

    fn sync(&self, dev: &str, prefixes: &[&str]) -> Report {
        sync_once_with(&self.env(dev), &self.spec(dev, prefixes)).unwrap_or_else(|e| panic!("{dev} {prefixes:?}: {:?} {}", e.kind, e.msg))
    }

    fn put(&self, dev: &str, area: &str, rel: &str, v: Value) {
        let p = self.dir(dev, area).join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    }

    fn rm(&self, dev: &str, area: &str, rel: &str) {
        fs::remove_file(self.dir(dev, area).join(rel)).unwrap();
    }

    fn get(&self, dev: &str, area: &str, rel: &str) -> Option<Value> {
        serde_json::from_slice(&fs::read(self.dir(dev, area).join(rel)).ok()?).ok()
    }

    fn state_bytes(&self, dev: &str) -> Vec<u8> {
        fs::read(self.base(dev).join("state/state.json")).unwrap()
    }

    /// 영역 폴더의 `tasks/` 안 파일 내용을 모두 이은 글(충돌 사본 포함)
    fn all_text(&self, dev: &str, area: &str) -> String {
        let mut out = String::new();
        for e in fs::read_dir(self.dir(dev, area).join("tasks")).into_iter().flatten().flatten() {
            out.push_str(&fs::read_to_string(e.path()).unwrap_or_default());
        }
        out
    }
}

fn task(id: &str, title: &str, updated: &str) -> Value {
    json!({"id": id, "title": title, "updated": updated})
}

/// 결함 1 — 영역을 껐다 켜는 사이 다른 기기가 지운 파일이 되살아나지 않는다(켤 때 서버 묘비가 이긴다)
#[test]
fn a_file_deleted_elsewhere_while_the_area_was_off_stays_deleted() {
    let Some(w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d, &["a/", "b/"]);
    }
    w.put("x", "a", "tasks/t1.json", task("t1", "A1", "2026-12-01T10:00:00"));
    w.put("x", "b", "tasks/z1.json", task("z1", "B1", "2026-12-01T10:00:00"));
    w.sync("x", &["a/", "b/"]);
    w.sync("y", &["a/", "b/"]);
    assert!(w.get("y", "b", "tasks/z1.json").is_some());
    w.sync("x", &["a/"]); // x 가 b 를 끈다
    w.rm("y", "b", "tasks/z1.json");
    w.sync("y", &["a/", "b/"]); // y 가 지운다 — 서버에 묘비
    w.sync("x", &["a/", "b/"]); // x 가 b 를 다시 켠다
    w.sync("y", &["a/", "b/"]);
    assert!(w.get("x", "b", "tasks/z1.json").is_none(), "다른 기기가 지운 파일이 되살아났다");
    assert!(w.get("y", "b", "tasks/z1.json").is_none());
    assert!(w.get("x", "a", "tasks/t1.json").is_some() && w.get("y", "a", "tasks/t1.json").is_some(), "켜 둔 영역은 그대로");
}

/// 같은 뿌리 — 영역을 끈 동안 이 기기에서 지운 파일은 다시 켤 때 다시 내려오지 않고 서버에서도 지워진다
#[test]
fn a_file_deleted_here_while_the_area_was_off_is_not_downloaded_again() {
    let Some(w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d, &["a/", "b/"]);
    }
    w.put("x", "b", "tasks/z1.json", task("z1", "B1", "2026-12-01T10:00:00"));
    w.put("x", "b", "tasks/z2.json", task("z2", "B2", "2026-12-01T10:00:00"));
    w.sync("x", &["a/", "b/"]);
    w.sync("y", &["a/", "b/"]);
    w.sync("x", &["a/"]);
    w.rm("x", "b", "tasks/z1.json"); // 끈 동안 지움
    let r = w.sync("x", &["a/"]);
    assert!(!r.changed(), "끈 영역의 파일은 이 번에 서버에서 지워지지 않는다: {r:?}");
    assert!(w.get("y", "b", "tasks/z1.json").is_some(), "끈 동안에는 서버·다른 기기가 그대로");
    w.sync("x", &["a/", "b/"]); // 다시 켠다
    w.sync("y", &["a/", "b/"]);
    assert!(w.get("x", "b", "tasks/z1.json").is_none(), "지운 것이 다시 내려왔다");
    assert!(w.get("y", "b", "tasks/z1.json").is_none(), "지운 것이 서버에 전해진다");
    assert!(w.get("x", "b", "tasks/z2.json").is_some() && w.get("y", "b", "tasks/z2.json").is_some());
}

/// 처음 켜는 영역(기록이 없음)도 처음 연결과 같다 — 서버에 묘비가 있는 경로는 되살리지 않고 이 기기의 사본은 `conflicts/` 로 옮긴다
#[test]
fn a_newly_enabled_area_honors_server_tombstones_like_a_first_connect() {
    let Some(w) = World::start() else { return };
    w.connect("y", &["a/", "b/"]);
    w.connect("x", &["a/"]);
    w.put("y", "b", "tasks/z1.json", task("z1", "B1", "2026-12-01T10:00:00"));
    w.sync("y", &["a/", "b/"]);
    w.rm("y", "b", "tasks/z1.json");
    w.sync("y", &["a/", "b/"]); // 묘비
    w.put("x", "b", "tasks/z1.json", task("z1", "B1", "2026-12-01T10:00:00")); // x 는 b 를 켠 적이 없다
    let r = w.sync("x", &["a/", "b/"]);
    assert!(w.get("x", "b", "tasks/z1.json").is_none(), "묘비가 있는 경로를 되살렸다");
    assert!(r.conflicts.iter().any(|c| c.path == "b/tasks/z1.json" && c.keys == ["deleted_on_server"]), "{r:?}");
    assert!(w.get("y", "b", "tasks/z1.json").is_none());
}

/// 결함 2 — 볼트 확인에서 거절된 호출은 상태(커서·켠 영역)를 바꾸지 않는다. 안내는 만난 확인문의 앱 이름을 쓴다(결함 4)
#[test]
fn a_rejected_vault_check_leaves_the_state_untouched_and_names_the_other_app() {
    let Some(w) = World::start() else { return };
    w.connect("p", &["a/", "b/"]);
    w.put("p", "a", "tasks/t1.json", task("t1", "A1", "2026-12-01T10:00:00"));
    w.sync("p", &["a/", "b/"]);
    let before = w.state_bytes("p");
    // 켠 영역도 확인문도 다른 호출 — 이 서버의 볼트는 허브 확인문이다
    let wrong = w.spec_with("p", &["a/"], NOTE_CHECK_TEXT);
    let e = sync_once_with(&w.env("p"), &wrong).expect_err("거절돼야 한다");
    assert_eq!(e.kind, ErrKind::Config, "{e}");
    assert!(e.msg.contains("다른 앱(ErgoHub)"), "{e}");
    let after = w.state_bytes("p");
    // 마지막 결과(last.json)만 따로 적히고 state.json 은 바이트까지 그대로다
    assert_eq!(before, after, "거절된 호출이 켠 영역·커서를 바꿨다");
    assert!(w.sync("p", &["a/", "b/"]).pushed == 0);
}

/// 결함 3 — 영역을 바꾸는 번에도 서버 되돌림 검사는 바꾸기 전 커서로 한다(되돌린 서버의 낮은 판 번호를 놓치지 않는다)
#[test]
fn server_rollback_is_detected_even_when_the_areas_change_in_the_same_run() {
    let Some(mut w) = World::start() else { return };
    for d in ["x", "y"] {
        w.connect(d, &["a/"]);
    }
    w.put("x", "a", "tasks/t1.json", task("t1", "처음", "2026-12-01T10:00:00"));
    w.sync("x", &["a/"]);
    w.sync("y", &["a/"]);
    w.srv.stop();
    let snap = w.srv.root.path().join("snap");
    copy_dir(&w.srv.data(), &snap);
    w.srv.spawn(true);
    for i in 1..=4 {
        w.put("x", "a", "tasks/t1.json", task("t1", &format!("X-{i}"), &format!("2026-12-01T10:0{i}:00")));
        w.sync("x", &["a/"]);
    }
    w.sync("y", &["a/"]);
    w.srv.stop();
    fs::remove_dir_all(w.srv.data()).unwrap();
    copy_dir(&snap, &w.srv.data());
    w.srv.spawn(true);
    // 되돌린 서버에서 y 가 고친다(판 번호가 x 의 커서보다 작다)
    w.put("y", "a", "tasks/t1.json", task("t1", "Y-되돌린 뒤", "2026-12-01T11:00:00"));
    w.sync("y", &["a/"]);
    // x 는 영역을 바꾸는 번에 맞춘다
    w.sync("x", &["a/", "b/"]);
    w.sync("y", &["a/", "b/"]);
    w.sync("x", &["a/", "b/"]);
    let (tx, ty) = (w.all_text("x", "a"), w.all_text("y", "a"));
    assert_eq!(w.get("x", "a", "tasks/t1.json"), w.get("y", "a", "tasks/t1.json"), "두 기기가 수렴해야 한다");
    for t in [&tx, &ty] {
        assert!(t.contains("X-4") && t.contains("Y-되돌린 뒤"), "되돌리기 전후의 고침을 모두 지켜야 한다: {t}");
    }
}

/// 영역이 내는 경로를 받는 경로와 같게 검사한다 — 나쁜 앞머리는 `Spec::new` 에서 거절
#[test]
fn spec_rejects_unsafe_prefixes() {
    let td = tempfile::tempdir().unwrap();
    for bad in ["../", "a/../", "a\\b/", "a b/", "한글/", "a/./"] {
        let r = Spec::new(vec![Box::new(HubTodoArea::with_prefix(td.path().to_path_buf(), bad))], CHECK_TEXT);
        assert!(r.is_err(), "{bad}");
    }
}

/// 영역마다 자료 폴더 표식을 대조한다 — 한 영역의 폴더가 바뀌면(표식 없음) 아무것도 맞추지 않고 `Folder` 로 멈춘다
#[test]
fn each_areas_folder_is_checked_for_the_mark() {
    let Some(w) = World::start() else { return };
    w.connect("x", &["a/", "b/"]);
    assert!(w.dir("x", "a").join(drawbom_core::todosync::state::FOLDER_MARK).is_file() && w.dir("x", "b").join(drawbom_core::todosync::state::FOLDER_MARK).is_file(), "영역마다 표식을 쓴다");
    w.put("x", "b", "tasks/z1.json", task("z1", "B1", "2026-12-01T10:00:00"));
    w.sync("x", &["a/", "b/"]);
    fs::remove_file(w.dir("x", "b").join(drawbom_core::todosync::state::FOLDER_MARK)).unwrap();
    let e = sync_once_with(&w.env("x"), &w.spec("x", &["a/", "b/"])).expect_err("멈춰야 한다");
    assert_eq!(e.kind, ErrKind::Folder, "{e}");
    assert!(e.msg.contains("data-b"), "멈춘 영역의 폴더를 알려 준다: {e}");
}


fn try_sync(w: &World, dev: &str, prefixes: &[&str]) -> Result<Report, SyncError> {
    sync_once_with(&w.env(dev), &w.spec(dev, prefixes))
}

/// 2회차 1 — 끈 영역의 폴더가 그사이 없어지거나 비어(드라이브 빠짐) 다시 켜면 표식 대조에서 멈춘다. 빈 폴더를 '이 기기에서 지움'으로 읽어 서버·다른 기기 파일을 지우지 않는다
#[test]
fn re_enabling_an_area_whose_folder_vanished_stops_and_deletes_nothing() {
    for mode in ["missing", "empty_new"] {
        let Some(w) = World::start() else { return };
        for d in ["x", "y"] {
            w.connect(d, &["a/", "b/"]);
        }
        w.put("x", "a", "tasks/t1.json", task("t1", "A1", "2026-12-01T10:00:00"));
        w.put("x", "b", "tasks/k1.json", task("k1", "B1", "2026-12-01T10:00:00"));
        w.put("x", "b", "tasks/k2.json", task("k2", "B2", "2026-12-01T10:00:00"));
        w.sync("x", &["a/", "b/"]);
        w.sync("y", &["a/", "b/"]);
        w.sync("x", &["a/"]); // b 끔
        let b = w.dir("x", "b");
        fs::rename(&b, w.base("x").join("data-b.moved")).unwrap();
        if mode == "empty_new" {
            fs::create_dir_all(&b).unwrap();
        }
        let e = try_sync(&w, "x", &["a/", "b/"]).expect_err(mode);
        assert_eq!(e.kind, ErrKind::Folder, "{mode}: {e}");
        assert!(!b.join(drawbom_core::todosync::state::FOLDER_MARK).exists(), "{mode}: 없는 폴더에 표식을 새로 쓰면 안 된다");
        w.sync("y", &["a/", "b/"]);
        assert!(w.get("y", "b", "tasks/k1.json").is_some() && w.get("y", "b", "tasks/k2.json").is_some(), "{mode}: 다른 기기의 파일이 서버에서 지워졌다");
    }
}

/// 2회차 1 대조 — 폴더가 멀쩡하면(표식 있음) 다시 켠 영역이 평소처럼 이어진다
#[test]
fn re_enabling_an_area_with_its_folder_intact_resumes() {
    let Some(w) = World::start() else { return };
    w.connect("x", &["a/", "b/"]);
    w.put("x", "b", "tasks/k1.json", task("k1", "B1", "2026-12-01T10:00:00"));
    w.sync("x", &["a/", "b/"]);
    w.sync("x", &["a/"]);
    assert!(try_sync(&w, "x", &["a/", "b/"]).is_ok());
    assert!(w.get("x", "b", "tasks/k1.json").is_some());
}

/// 2회차 2 — 기록이 0개인(처음 켠 것이 아닌) 영역은 다른 영역을 켜거나 끄는 번에도 '처음'으로 잡히지 않는다 — 옛 규칙대로 '고친 쪽이 이긴다'
#[test]
fn a_zero_record_area_is_not_fresh_just_because_another_area_toggled() {
    for toggle in [false, true] {
        let Some(w) = World::start() else { return };
        for d in ["x", "y"] {
            w.connect(d, &["a/", "b/"]);
        }
        w.put("x", "b", "tasks/k1.json", task("k1", "B1", "2026-12-01T10:00:00"));
        w.sync("x", &["a/", "b/"]);
        w.put("y", "a", "tasks/z.json", task("z", "Z", "2026-12-01T10:00:00"));
        w.sync("y", &["a/", "b/"]);
        w.rm("y", "a", "tasks/z.json");
        w.sync("y", &["a/", "b/"]); // a/tasks/z 묘비
        w.sync("x", &["a/", "b/"]); // x 는 z 를 산 채로 본 적이 없다 → a 기록 0, 커서 앞섬
        w.put("x", "a", "tasks/z.json", task("z", "X 가 되살림", "2026-12-02T10:00:00"));
        let want: &[&str] = if toggle { &["a/", "b/", "c/"] } else { &["a/", "b/"] };
        let r = try_sync(&w, "x", want).unwrap();
        assert!(r.conflicts.is_empty(), "toggle={toggle}: 처음 맞춤이 아닌데 묘비 우선으로 conflicts 로 갔다: {r:?}");
        assert!(w.get("x", "a", "tasks/z.json").is_some(), "toggle={toggle}");
        w.sync("y", &["a/", "b/"]);
        assert!(w.get("y", "a", "tasks/z.json").is_some(), "toggle={toggle}: 고친 쪽이 이긴다(옛 규칙)");
    }
}

/// 폴더 없는 영역(`Area::folder` 기본값 None) — `HubTodoArea` 를 감싸 folder 만 없앤다
struct NoFolder(HubTodoArea, String);
impl Area for NoFolder {
    fn prefix(&self) -> &str {
        &self.1
    }
    fn path_ok(&self, rel: &str) -> bool {
        self.0.path_ok(rel)
    }
    fn list(&self) -> Vec<String> {
        self.0.list()
    }
    fn canonical(&self, rel: &str, v: &Value) -> Value {
        self.0.canonical(rel, v)
    }
    fn max_file(&self) -> usize {
        self.0.max_file()
    }
    fn trash(&self, base: &Value) -> bool {
        self.0.trash(base)
    }
    fn mass_group(&self, rel: &str) -> &'static str {
        self.0.mass_group(rel)
    }
    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        self.0.merge(base, local, remote)
    }
    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        self.0.read(rel)
    }
    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        self.0.write(rel, expect, value, mac_of)
    }
    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        self.0.delete(rel, expect, mac_of)
    }
    fn conflict_copy(&self, rel: &str, loser: &Value, device: &str, stamp: &str) -> Option<(String, Value)> {
        self.0.conflict_copy(rel, loser, device, stamp)
    }
}

/// 2회차 3 — 폴더 없는 영역만으로 연결한 뒤 폴더 있는 영역을 켜면 표식이 그 영역 폴더에 쓰이고 계속 맞는다(둘째 번부터 멈추지 않는다)
#[test]
fn a_folder_area_enabled_after_a_folderless_connect_gets_its_mark_and_keeps_syncing() {
    let Some(w) = World::start() else { return };
    let nf = |w: &World| Box::new(NoFolder(HubTodoArea::with_prefix(w.dir("x", "n"), "n/"), "n/".into())) as Box<dyn Area>;
    let only = Spec::new(vec![nf(&w)], CHECK_TEXT).unwrap();
    connect_with(&w.env("x"), &only, &w.srv.base, &w.srv.code(), PW, "x").unwrap();
    w.put("x", "n", "tasks/t1.json", task("t1", "N", "2026-12-01T10:00:00"));
    sync_once_with(&w.env("x"), &only).unwrap();
    for i in 1..=3 {
        let both = Spec::new(vec![nf(&w), Box::new(HubTodoArea::with_prefix(w.dir("x", "b"), "b/"))], CHECK_TEXT).unwrap();
        sync_once_with(&w.env("x"), &both).unwrap_or_else(|e| panic!("{i}번째: {:?} {}", e.kind, e.msg));
    }
    assert!(w.dir("x", "b").join(drawbom_core::todosync::state::FOLDER_MARK).is_file());
}

/// 2회차 4 — 영역이 여럿이어도 `status_with` 가 맞추기와 같은 표식 대조를 한다(`folder_changed`)
#[test]
fn status_with_areas_reports_a_changed_folder() {
    let Some(w) = World::start() else { return };
    w.connect("x", &["a/", "b/"]);
    w.sync("x", &["a/", "b/"]);
    let spec = w.spec("x", &["a/", "b/"]);
    assert!(!status_with(&w.env("x"), &spec).unwrap().folder_changed);
    fs::remove_file(w.dir("x", "a").join(drawbom_core::todosync::state::FOLDER_MARK)).unwrap();
    assert!(status_with(&w.env("x"), &spec).unwrap().folder_changed);
    assert_eq!(try_sync(&w, "x", &["a/", "b/"]).expect_err("멈춰야 한다").kind, ErrKind::Folder);
}

/// 2회차 5(옛 길) — 서버가 되돌려진 번에 기록이 0개여도 되돌림이 커서를 0 으로 돌렸다고 '처음 맞춤'이 되지 않는다.
/// 옛 판(c7774d1)은 이때 묘비 우선 없이 '고친 쪽이 이긴다'로 올렸다(`pushed=1`, 충돌 없음) — `Spec::hub_todo` 길은 그대로여야 한다
#[test]
fn legacy_path_after_a_server_rollback_with_no_records_revives_like_before() {
    let Some(mut w) = World::start() else { return };
    let env = Env::new(w.base("p").join("data"), w.base("p").join("state"));
    let put = |rel: &str, v: Value| {
        let f = env.data_dir.join(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    };
    connect(&env, &w.srv.base, &w.srv.code(), PW, "p").unwrap();
    put("tasks/x.json", task("x", "엑스", "2026-12-01T10:00:00"));
    sync_once(&env).unwrap();
    fs::remove_file(env.data_dir.join("tasks/x.json")).unwrap();
    sync_once(&env).unwrap(); // 묘비, 기록 0개
    w.srv.stop();
    let snap = w.srv.root.path().join("snap");
    copy_dir(&w.srv.data(), &snap);
    w.srv.spawn(true);
    put("tasks/y.json", task("y", "와이", "2026-12-01T10:00:00"));
    sync_once(&env).unwrap();
    fs::remove_file(env.data_dir.join("tasks/y.json")).unwrap();
    sync_once(&env).unwrap(); // 커서가 앞선다
    w.srv.stop();
    fs::remove_dir_all(w.srv.data()).unwrap();
    copy_dir(&snap, &w.srv.data());
    w.srv.spawn(true);
    put("tasks/x.json", task("x", "엑스 되살림", "2026-12-03T10:00:00"));
    let r = sync_once(&env).unwrap();
    assert!(r.conflicts.is_empty(), "되돌림 번에 묘비 우선을 받았다: {r:?}");
    assert_eq!(r.pushed, 1, "{r:?}");
    assert!(env.data_dir.join("tasks/x.json").is_file());
}

/// 켠 영역이 모르는 기록·경로가 상태에 있어도 멈추거나 패닉하지 않는다(끈 영역의 기록, 옛 판이 남긴 모르는 경로)
#[test]
fn unknown_state_records_do_not_panic() {
    let Some(w) = World::start() else { return };
    w.connect("x", &["a/", "b/"]);
    w.connect("y", &["a/", "b/"]);
    w.put("x", "a", "tasks/t1.json", task("t1", "A", "2026-12-01T10:00:00"));
    w.put("y", "b", "tasks/k1.json", task("k1", "B", "2026-12-01T10:00:00"));
    w.sync("x", &["a/", "b/"]);
    w.sync("y", &["a/", "b/"]);
    let sp = w.base("x").join("state/state.json");
    let mut st: Value = serde_json::from_slice(&fs::read(&sp).unwrap()).unwrap();
    let any = st["files"].as_object().unwrap().values().next().unwrap().clone();
    for p in ["../evil.json", "zz/tasks/q.json", "a/tasks/bad id.json"] {
        st["files"][p] = any.clone();
    }
    fs::write(&sp, serde_json::to_vec(&st).unwrap()).unwrap();
    w.put("y", "b", "tasks/k1.json", task("k1", "B2", "2026-12-02T10:00:00"));
    w.sync("y", &["a/", "b/"]);
    for want in [&["a/"][..], &["a/", "b/"][..]] {
        assert!(std::panic::catch_unwind(|| try_sync(&w, "x", want).is_ok()).unwrap_or(false), "{want:?}");
    }
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap().flatten() {
        let (s, d) = (e.path(), dst.join(e.file_name()));
        if s.is_dir() {
            copy_dir(&s, &d)
        } else {
            fs::copy(&s, &d).unwrap();
        }
    }
}
