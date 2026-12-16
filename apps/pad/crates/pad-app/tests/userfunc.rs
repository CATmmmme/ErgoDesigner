//! W9-2 UF1 — Python 사용자 함수(`py_call`) 앱 쪽 통합 시험: 실제 넷째 보조 프로세스로 신뢰한 문서의 호출이 값이 되고, 파일을 고쳐 새로고침하면 새 값이 되며,
//! **신뢰하지 않은 문서의 보조는 띄우지도 사용자 파일을 실행하지도 않는다**, 경로 거절, 오류·시간 초과·취소 뒤 다음 호출이 다시 되고, 응답 통로를 깨는 사용자 코드는 오류로 끝난다.
//! 파이썬 위치: 환경변수 `PAD_UF_PYTHON`, 없으면 `PAD_SYM_PYTHON`. 둘 다 없으면 건너뛴다(통과로 센다 — 건너뜀 줄을 남긴다). 창 없음.
use pad_app::{Docs, UserFuncHost};
use pad_core::{UserCall, UserFuncEngine};
use pad_sym::UserFuncConfig;
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

type TestResult = Result<(), Box<dyn StdError>>;

fn python() -> Option<PathBuf> {
    std::env::var_os("PAD_UF_PYTHON").or_else(|| std::env::var_os("PAD_SYM_PYTHON")).map(PathBuf::from)
}

macro_rules! need_python {
    ($py:ident) => {
        let Some($py) = python() else {
            eprintln!("건너뜀: PAD_UF_PYTHON·PAD_SYM_PYTHON 이 없다");
            return Ok(());
        };
    };
}

fn host(py: &Path, timeout_ms: u64) -> Arc<UserFuncHost> {
    Arc::new(UserFuncHost::new(Some(UserFuncConfig {
        python: py.to_path_buf(),
        script: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../py/userfunc_sidecar.py"),
        timeout: Duration::from_millis(timeout_ms),
    })))
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-userfunc", name)
}

fn doc_text(sources: &[(&str, &str)]) -> String {
    let regions: Vec<Value> = sources.iter().map(|(id, s)| json!({"id": id, "type": "math", "source": s})).collect();
    json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]}).to_string()
}

/// 문서를 쓰고 Rust 쪽으로 연다(신뢰한 문서).
fn open(root: &Path, host: &Arc<UserFuncHost>, sources: &[(&str, &str)]) -> Result<(Docs, String), Box<dyn StdError>> {
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(sources))?;
    let mut docs = Docs::default();
    docs.set_userfunc(Arc::clone(host))?;
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn shown(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region].to_string())
}

fn text(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region]["text"].as_str().unwrap_or("?").to_owned())
}

const FUNCS: &str = "import math\n\ndef poly(a, b):\n    return a * a + math.sqrt(b)\n";

#[test]
fn golden_py_call_follows_the_file_and_close_stops_the_helper() -> TestResult {
    need_python!(py);
    let root = dir("golden")?;
    fs::write(root.join("f.py"), FUNCS)?;
    let helper = host(&py, 30_000);
    let (mut docs, id) = open(&root, &helper, &[("a", "a := py_call(\"f.py\", \"poly\", 2, 9)"), ("b", "b := a + 1")])?;
    assert_eq!(helper.pid(), None, "읽기 전에는 보조를 띄우지 않는다");
    assert!(shown(&docs, &id, "a")?.contains("file_unread"), "{}", shown(&docs, &id, "a")?);
    let sync = docs.files_sync(&id)?;
    assert_eq!((sync["status"].as_str(), sync["reads"].as_u64()), (Some("ok"), Some(1)), "{sync}");
    assert_eq!((text(&docs, &id, "a")?, text(&docs, &id, "b")?), ("7".into(), "8".into()), "2^2 + sqrt(9) = 7 (손 계산)");
    assert!(helper.pid().is_some(), "처음 필요할 때 보조를 띄웠다");
    fs::write(root.join("f.py"), "def poly(a, b):\n    return a * 100 + b\n")?;
    assert_eq!(text(&docs, &id, "a")?, "7", "새로고침 전에는 그대로");
    docs.files_sync(&id)?;
    assert_eq!((text(&docs, &id, "a")?, text(&docs, &id, "b")?), ("209".into(), "210".into()), "파일을 고친 뒤 새 값 (2*100+9)");
    assert_eq!(helper.spawns(), 1, "같은 보조가 새 소스를 읽어 들였다");
    docs.close(&id)?;
    assert_eq!(helper.pid(), None, "마지막 문서를 닫으면 보조도 꺼진다");
    Ok(())
}

#[test]
fn regression_untrusted_document_never_starts_the_helper_or_runs_the_file() -> TestResult {
    need_python!(py);
    let root = dir("untrusted")?;
    let marker = root.join("ran.txt");
    fs::write(root.join("f.py"), format!("open({:?}, 'w').write('x')\n\ndef f(x):\n    return x + 1\n", marker.to_string_lossy()))?;
    let helper = host(&py, 30_000);
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(&[("a", "a := py_call(\"f.py\", \"f\", 1)")]))?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.set_userfunc(Arc::clone(&helper))?;
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(docs.is_trusted(&id), Ok(false));
    assert_eq!(docs.files_sync(&id)?["status"], "untrusted", "신뢰하지 않은 문서는 소스를 읽지도 않는다");
    docs.calc_now(&id, true)?;
    let seen = shown(&docs, &id, "a")?;
    assert!(seen.contains("unsupported"), "{seen}");
    assert_eq!((helper.pid(), helper.spawns()), (None, 0), "보조를 띄우지 않았다");
    assert!(!marker.exists(), "사용자 파일이 실행되지 않았다");
    // 같은 문서를 신뢰하면 그제서야 돈다(위가 신뢰 규칙 때문이었음을 보인다).
    docs.trust_document(&id, &path, false)?;
    docs.files_sync(&id)?;
    assert_eq!(text(&docs, &id, "a")?, "2", "{}", shown(&docs, &id, "a")?);
    assert!(marker.exists() && helper.pid().is_some());
    Ok(())
}

#[test]
fn edge_bad_paths_extensions_and_missing_names() -> TestResult {
    need_python!(py);
    let root = dir("paths")?;
    let outside = dir("paths-outside")?;
    let marker = outside.join("ran.txt");
    let evil = format!("open({:?}, 'w').write('x')\n\ndef f(x):\n    return 99\n", marker.to_string_lossy());
    fs::write(outside.join("evil.py"), &evil)?;
    fs::write(root.parent().ok_or("부모")?.join("up.py"), &evil)?;
    fs::write(root.join("ok.py"), "def f(x):\n    return x + 1\n\ndef boom(x):\n    return 1 / x\n\nvalue = 3\n")?;
    fs::write(root.join("notes.txt"), "def f(x):\n    return 99\n")?;
    link_dir(&root.join("link"), &outside)?;
    let bad = ["../up.py", "/up.py", "C:/up.py", "ok.py:stream", "sub/../ok.py", "link/evil.py", "notes.txt", "a.odpad", "nothing.py"];
    let mut sources: Vec<(String, String)> = bad.iter().enumerate().map(|(i, p)| (format!("r{i}"), format!("r{i} := py_call(\"{p}\", \"f\", 1)"))).collect();
    sources.push(("nf".into(), "nf := py_call(\"ok.py\", \"nothing\", 1)".into()));
    sources.push(("nc".into(), "nc := py_call(\"ok.py\", \"value\", 1)".into()));
    sources.push(("ex".into(), "ex := py_call(\"ok.py\", \"boom\", 0)".into()));
    sources.push(("ok".into(), "ok := py_call(\"ok.py\", \"f\", 1)".into()));
    let borrowed: Vec<(&str, &str)> = sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let helper = host(&py, 30_000);
    let (mut docs, id) = open(&root, &helper, &borrowed)?;
    docs.files_sync(&id)?;
    assert!(!marker.exists(), "문서 폴더 밖 파일이 실행되었다");
    for (i, path) in bad.iter().enumerate() {
        let r = shown(&docs, &id, &format!("r{i}"))?;
        assert!(r.contains("file_error") && !r.contains("99"), "{path}: {r}");
    }
    assert!(shown(&docs, &id, "nf")?.contains("py_no_function"), "{}", shown(&docs, &id, "nf")?);
    assert!(shown(&docs, &id, "nc")?.contains("py_no_function"), "함수가 아닌 이름: {}", shown(&docs, &id, "nc")?);
    let ex = shown(&docs, &id, "ex")?;
    assert!(ex.contains("py_error") && ex.contains("ZeroDivisionError") && ex.contains("ok.py 5행"), "{ex}");
    assert_eq!(text(&docs, &id, "ok")?, "2", "오류가 난 호출이 다음 호출을 막지 않는다");
    let _ = fs::remove_dir(root.join("link"));
    Ok(())
}

#[test]
fn regression_non_number_results_stdout_writes_and_exit_are_contained() -> TestResult {
    need_python!(py);
    let root = dir("results")?;
    fs::write(
        root.join("r.py"),
        "import sys, os\n\ndef text(x):\n    return 'abc'\n\ndef nan(x):\n    return float('nan')\n\ndef noisy(x):\n    print('stdout')\n    os.write(1, b'fd1\\n')\n    sys.stdout.write('more\\n')\n    return x * 2\n\ndef bye(x):\n    sys.exit(4)\n\ndef die(x):\n    os._exit(5)\n",
    )?;
    let helper = host(&py, 30_000);
    let regions = [
        ("t", "t := py_call(\"r.py\", \"text\", 1)"),
        ("n", "n := py_call(\"r.py\", \"nan\", 1)"),
        ("y", "y := py_call(\"r.py\", \"noisy\", 21)"),
        ("z", "z := py_call(\"r.py\", \"noisy\", 4)"),
        ("b", "b := py_call(\"r.py\", \"bye\", 1)"),
    ];
    let (mut docs, id) = open(&root, &helper, &regions)?;
    docs.files_sync(&id)?;
    assert!(shown(&docs, &id, "t")?.contains("py_bad_result"), "{}", shown(&docs, &id, "t")?);
    assert!(shown(&docs, &id, "n")?.contains("py_bad_result"), "{}", shown(&docs, &id, "n")?);
    assert_eq!((text(&docs, &id, "y")?, text(&docs, &id, "z")?), ("42".into(), "8".into()), "표준 출력에 쓴 함수도 통로를 깨지 않는다");
    assert!(shown(&docs, &id, "b")?.contains("py_error"), "{}", shown(&docs, &id, "b")?);
    // 프로세스가 죽는 함수(os._exit)는 오류 값이 되고, 다음 호출은 새 보조가 받는다.
    let call = |function: &str, x: f64| {
        let source = fs::read_to_string(root.join("r.py")).unwrap_or_default();
        helper.call(&UserCall { path: "r.py", fingerprint: 1, source: &source, function, args: &[x] }, &|| false)
    };
    let died = call("die", 1.0).err().ok_or("os._exit 가 오류로 끝나지 않았다")?;
    assert_eq!(died.code, "py_helper_closed", "{died:?}");
    assert_eq!(helper.pid(), None);
    assert_eq!(call("noisy", 3.0), Ok(6.0), "죽은 뒤 다음 호출이 보조를 다시 띄운다");
    Ok(())
}

#[test]
fn regression_timeout_kills_the_helper_and_the_next_call_works() -> TestResult {
    need_python!(py);
    let root = dir("timeout")?;
    let source = "def slow(x):\n    while True:\n        pass\n\ndef fast(x):\n    return x + 0.5\n";
    fs::write(root.join("t.py"), source)?;
    let helper = host(&py, 700);
    let call = |function: &str, cancelled: &dyn Fn() -> bool| helper.call(&UserCall { path: "t.py", fingerprint: 9, source, function, args: &[1.0] }, cancelled);
    assert_eq!(call("fast", &|| false), Ok(1.5));
    let first = helper.pid();
    let started = Instant::now();
    let slow = call("slow", &|| false).err().ok_or("무한 반복이 끝났다")?;
    assert_eq!(slow.code, "timeout", "{slow:?}");
    assert!(started.elapsed() < Duration::from_secs(10), "시간 상한 근처에서 끊는다: {:?}", started.elapsed());
    assert_eq!(helper.pid(), None, "시간 초과면 프로세스를 끈다");
    assert_eq!(call("fast", &|| false), Ok(1.5), "시간 초과 뒤 다음 호출이 다시 된다");
    assert_ne!(helper.pid(), first, "새 프로세스");
    assert_eq!(helper.spawns(), 2);
    // 같은 일을 문서 영역으로: 시간 초과는 그 영역의 오류 값이고 다른 영역은 멀쩡하다.
    fs::write(root.join("a.py"), source)?;
    let (mut docs, id) = open(&root, &helper, &[("s", "s := py_call(\"a.py\", \"slow\", 1)"), ("f", "f := py_call(\"a.py\", \"fast\", 1)")])?;
    docs.files_sync(&id)?;
    assert!(shown(&docs, &id, "s")?.contains("timeout"), "{}", shown(&docs, &id, "s")?);
    assert_eq!(text(&docs, &id, "f")?, "1.5");
    Ok(())
}

#[test]
fn regression_cancel_stops_a_running_call_and_the_next_call_works() -> TestResult {
    need_python!(py);
    let source = "import time\n\ndef sleepy(x):\n    time.sleep(60)\n    return 1\n\ndef fast(x):\n    return 2\n";
    let helper = host(&py, 60_000);
    let call = |function: &str, cancelled: &dyn Fn() -> bool| helper.call(&UserCall { path: "c.py", fingerprint: 3, source, function, args: &[0.0] }, cancelled);
    assert_eq!(call("fast", &|| false), Ok(2.0));
    let started = Instant::now();
    let stop_at = started + Duration::from_millis(400);
    let failure = call("sleepy", &|| Instant::now() >= stop_at).err().ok_or("취소가 듣지 않았다")?;
    assert_eq!(failure.code, "cancelled", "{failure:?}");
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    assert_eq!(helper.pid(), None);
    assert_eq!(call("fast", &|| false), Ok(2.0), "취소 뒤 다음 호출이 다시 된다(중지 신호가 남지 않았다)");
    // 다른 호출이 보조를 쥐고 있는 동안 기다리는 호출도 취소를 본다.
    let busy = std::thread::scope(|s| {
        let holder = s.spawn(|| call("sleepy", &|| started.elapsed() > Duration::from_secs(3)));
        std::thread::sleep(Duration::from_millis(300));
        let waited = Instant::now();
        let r = call("fast", &|| true);
        let quick = waited.elapsed() < Duration::from_secs(2);
        (r, quick, holder.join())
    });
    assert!(busy.0.as_ref().is_err_and(|e| e.code == "cancelled") && busy.1, "{:?}", busy.0);
    Ok(())
}

/// 고침1 항목 1(고치지 않고 지금 동작을 고정): defs include 로 들어온 `py_call` 줄은 **포함한 문서의 신뢰·문서 폴더**로 돈다 — 파일 함수(`files_sync` 의 `read_file`)와 같은 길이다.
/// 포함 문서(원본)는 열어 보지도 신뢰를 보지도 않고, 줄은 부모 폴더 기준 경로로만 풀리므로 부모가 이미 신뢰한 폴더 밖은 닿지 않는다. 신뢰하지 않은 부모는 include 자체를 못 읽는다.
#[test]
fn regression_included_py_call_runs_under_the_including_documents_trust_and_folder() -> TestResult {
    need_python!(py);
    let root = dir("include")?;
    fs::write(root.join("f.py"), "def f(x):\n    return x + 1\n")?;
    fs::create_dir_all(root.join("sub"))?;
    fs::write(root.join("sub/f.py"), "def f(x):\n    return 100\n")?;
    let included = doc_text(&[("r1", "x := py_call(\"f.py\", \"f\", 1)")]);
    fs::write(root.join("sub/b.odpad"), included)?;
    let host_doc = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "children": [], "regions": [
            {"id": "n1", "type": "include", "path": "sub/b.odpad", "mode": "defs"}, {"id": "m", "type": "math", "source": "m := x + 10"}]}]});
    fs::write(root.join("a.odpad"), host_doc.to_string())?;
    let helper = host(&py, 30_000);
    let mut docs = Docs::default();
    docs.set_userfunc(Arc::clone(&helper))?;
    let id = docs.open(&root.join("a.odpad"))?["id"].as_str().ok_or("id 없음")?.to_owned();
    match docs.include_begin(&id, "load", &json!({"region": "n1"}))? {
        pad_app::IncludeStep::Run(job) => {
            let reply = job.run();
            docs.include_apply(&job, reply)?;
        }
        pad_app::IncludeStep::Done(reply) => return Err(format!("일감이 아님: {reply}").into()),
    }
    docs.files_sync(&id)?;
    assert_eq!(text(&docs, &id, "m")?, "12", "부모 폴더의 f.py(x+1=2)로 풀린다 — sub/f.py(100)가 아니다: {}", shown(&docs, &id, "m")?);
    Ok(())
}

/// 고침1 항목 3: 두 문서가 같은 내용의 `f.py` 를 써도 모듈 전역 상태(카운터)는 문서마다 따로다.
#[test]
fn regression_documents_do_not_share_module_globals() -> TestResult {
    need_python!(py);
    let counter = "n = 0\n\ndef bump(x):\n    global n\n    n += 1\n    return n\n";
    let (one, two) = (dir("scope-one")?, dir("scope-two")?);
    fs::write(one.join("f.py"), counter)?;
    fs::write(two.join("f.py"), counter)?;
    let helper = host(&py, 30_000);
    let mut docs = Docs::default();
    docs.set_userfunc(Arc::clone(&helper))?;
    let mut ids = Vec::new();
    for root in [&one, &two] {
        fs::write(root.join("a.odpad"), doc_text(&[("a", "a := py_call(\"f.py\", \"bump\", 0)")]))?;
        ids.push(docs.open(&root.join("a.odpad"))?["id"].as_str().ok_or("id 없음")?.to_owned());
    }
    for id in &ids {
        docs.files_sync(id)?;
    }
    assert_eq!((text(&docs, &ids[0], "a")?, text(&docs, &ids[1], "a")?), ("1".into(), "1".into()), "{}", shown(&docs, &ids[1], "a")?);
    assert_eq!(helper.spawns(), 1, "보조 프로세스는 하나를 같이 쓴다");
    Ok(())
}

/// 고침2 항목 2: 문서를 열고 닫기를 보조의 모듈 캐시 칸 수(64)보다 많이 되풀이해도, 열려 있는 문서의 모듈(전역 상태)은 밀려나지 않는다.
#[test]
fn regression_closed_documents_do_not_evict_an_open_documents_module() -> TestResult {
    need_python!(py);
    let counter = "n = 0\n\ndef bump(x):\n    global n\n    n += 1\n    return n\n";
    let (keep, churn) = (dir("evict-open")?, dir("evict-churn")?);
    fs::write(keep.join("f.py"), counter)?;
    fs::write(churn.join("f.py"), counter)?;
    fs::write(keep.join("a.odpad"), doc_text(&[("a", "a := py_call(\"f.py\", \"bump\", 0)")]))?;
    fs::write(churn.join("a.odpad"), doc_text(&[("a", "a := py_call(\"f.py\", \"bump\", 0)")]))?;
    let helper = host(&py, 30_000);
    let mut docs = Docs::default();
    docs.set_userfunc(Arc::clone(&helper))?;
    let first = docs.open(&keep.join("a.odpad"))?["id"].as_str().ok_or("id 없음")?.to_owned();
    docs.files_sync(&first)?;
    assert_eq!(text(&docs, &first, "a")?, "1");
    for _ in 0..70 {
        let id = docs.open(&churn.join("a.odpad"))?["id"].as_str().ok_or("id 없음")?.to_owned();
        docs.files_sync(&id)?;
        assert_eq!(text(&docs, &id, "a")?, "1", "새로 연 문서는 늘 처음부터");
        docs.close(&id)?;
    }
    docs.calc_now(&first, true)?;
    assert_eq!(text(&docs, &first, "a")?, "2", "닫힌 문서가 캐시를 채워 열려 있는 문서의 모듈이 밀려났다: {}", shown(&docs, &first, "a")?);
    assert_eq!(helper.spawns(), 1);
    Ok(())
}

/// 고침1 항목 2(유닉스): 함수가 프로세스를 갈라 자식이 응답 파이프를 쥔 채 자도, 시간 초과·취소는 상한 안에 오류 값으로 돌아오고 다음 호출이 된다.
#[cfg(unix)]
#[test]
fn regression_forked_child_holding_the_pipe_cannot_hang_timeout_or_cancel() -> TestResult {
    need_python!(py);
    // 갈라낸 자식의 pid 를 파일에 적어 두고, 시간 초과·취소 뒤 그 프로세스가 **실제로 사라졌는지** 본다(읽기 스레드 상한 2 s 가 가려 주지 않게).
    let root = dir("fork-pids")?;
    let pids = root.join("pids.txt");
    let source = format!("import os, time\n\ndef fork_sleep(x):\n    pid = os.fork()\n    if pid == 0:\n        time.sleep(30)\n        os._exit(0)\n    open({:?}, 'a').write(str(pid) + '\\n')\n    time.sleep(60)\n    return 1\n\n\
def escape_sleep(x):\n    if os.fork() == 0:\n        os.setsid()\n        time.sleep(8)\n        os._exit(0)\n    time.sleep(60)\n    return 1\n\ndef fast(x):\n    return 2\n", pids.to_string_lossy());
    let source = source.as_str();
    let forked = || -> Vec<u32> { fs::read_to_string(&pids).unwrap_or_default().lines().filter_map(|l| l.parse().ok()).collect() };
    // ps 의 상태가 비었거나 Z(회수 안 된 좀비)면 사라진 것으로 본다.
    let alive = |pid: u32| {
        Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().is_ok_and(|o| {
            let state = String::from_utf8_lossy(&o.stdout);
            !state.trim().is_empty() && !state.trim().starts_with('Z')
        })
    };
    let gone = |pid: u32| (0..40).any(|_| !alive(pid) || { std::thread::sleep(Duration::from_millis(50)); false });
    let helper = host(&py, 600);
    let call = |function: &str, cancelled: &dyn Fn() -> bool| helper.call(&UserCall { path: "k.py", fingerprint: 7, source, function, args: &[0.0] }, cancelled);
    assert_eq!(call("fast", &|| false), Ok(2.0));
    let started = Instant::now();
    let slow = call("fork_sleep", &|| false).err().ok_or("끝나지 않는 함수가 끝났다")?;
    assert_eq!(slow.code, "timeout", "{slow:?}");
    assert!(started.elapsed() < Duration::from_secs(5), "자식이 파이프를 쥐어도 그룹째 꺼서 곧 돌아온다: {:?}", started.elapsed());
    assert_eq!(forked().len(), 1, "함수가 자식을 하나 갈라냈다");
    assert!(forked().into_iter().all(&gone), "시간 초과 때 그룹째 꺼서 갈라진 자식이 사라졌다: {:?}", forked());
    assert_eq!(call("fast", &|| false), Ok(2.0), "다음 호출이 다시 된다");
    let started = Instant::now();
    let stop_at = started + Duration::from_millis(300);
    let cancelled = call("fork_sleep", &|| Instant::now() >= stop_at).err().ok_or("취소가 듣지 않았다")?;
    assert_eq!(cancelled.code, "cancelled", "{cancelled:?}");
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert_eq!(forked().len(), 2, "취소한 호출도 자식을 하나 갈라냈다");
    assert!(forked().into_iter().all(&gone), "취소 때도 갈라진 자식이 사라졌다: {:?}", forked());
    // 자기 세션을 만들어 그룹 밖으로 빠진 자식이 파이프를 쥐면: 읽기 스레드를 기다리는 데도 끝이 있어 상한 안에 오류 값이 된다.
    let started = Instant::now();
    let escaped = call("escape_sleep", &|| false).err().ok_or("끝나지 않는 함수가 끝났다")?;
    assert_eq!(escaped.code, "timeout", "{escaped:?}");
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert_eq!(call("fast", &|| false), Ok(2.0));
    Ok(())
}

#[test]
fn regression_user_code_cannot_flood_the_reply_channel() -> TestResult {
    need_python!(py);
    // 사용자 코드가 응답 통로(복제된 핸들)에 줄바꿈 없는 거대한 글을 쓰면 상한(64 KiB)에서 끊고 오류로 끝낸다(메모리가 부풀지 않는다).
    let source = "import os\n\ndef flood(x):\n    blob = b'x' * 200000\n    for fd in range(3, 9):\n        try:\n            os.write(fd, blob)\n        except OSError:\n            pass\n    return 1\n\ndef fast(x):\n    return 2\n";
    let helper = host(&py, 30_000);
    let call = |function: &str| helper.call(&UserCall { path: "x.py", fingerprint: 4, source, function, args: &[0.0] }, &|| false);
    let failure = call("flood").err().ok_or("거대한 응답이 통과했다")?;
    assert_eq!(failure.code, "py_protocol", "{failure:?}");
    assert!(failure.message.contains("상한"), "{failure:?}");
    assert_eq!(helper.pid(), None);
    assert_eq!(call("fast"), Ok(2.0), "다음 호출은 새 보조가 받는다");
    Ok(())
}

#[test]
fn edge_missing_python_or_helper_is_unsupported_not_a_crash() -> TestResult {
    let root = dir("missing")?;
    fs::write(root.join("f.py"), "def f(x):\n    return x\n")?;
    for helper in [
        Arc::new(UserFuncHost::new(None)),
        Arc::new(UserFuncHost::new(Some(UserFuncConfig { python: root.join("no-such-python"), script: root.join("no.py"), timeout: Duration::from_secs(5) }))),
    ] {
        let (mut docs, id) = open(&root, &helper, &[("a", "a := py_call(\"f.py\", \"f\", 1)"), ("b", "b := 1 + 1")])?;
        docs.files_sync(&id)?;
        let a = shown(&docs, &id, "a")?;
        assert!(a.contains("unsupported"), "{a}");
        assert_eq!(text(&docs, &id, "b")?, "2", "다른 영역은 그대로");
        assert_eq!(helper.pid(), None);
    }
    Ok(())
}

#[test]
fn golden_second_helper_survives_a_user_function_timeout() -> TestResult {
    need_python!(py);
    // 넷째 보조를 따로 둔 이유: 사용자 함수가 시간 초과로 죽어도 기호 보조(py-sympy)는 살아 있다. SymPy 가 없는 파이썬이면 건너뛴다.
    if !Command::new(&py).args(["-c", "import sympy"]).output().is_ok_and(|o| o.status.success()) {
        eprintln!("건너뜀: 이 파이썬에 sympy 가 없다");
        return Ok(());
    }
    let root = dir("sibling")?;
    fs::write(root.join("a.py"), "def slow(x):\n    while True:\n        pass\n")?;
    let helper = host(&py, 600);
    let sym = Arc::new(pad_app::SymHost::new(Some(pad_sym::Config {
        python: py.clone(),
        script: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../py/sympy_sidecar.py"),
        timeout: Duration::from_secs(60),
        cache_capacity: 100,
    })));
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(&[("e", "e := (x + 1)^3 -> expand"), ("s", "s := py_call(\"a.py\", \"slow\", 1)")]))?;
    let mut docs = Docs::default();
    docs.set_symbolic(Arc::clone(&sym))?;
    docs.set_userfunc(Arc::clone(&helper))?;
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let before = sym.pid().ok_or("기호 보조가 뜨지 않았다")?;
    docs.files_sync(&id)?;
    assert!(shown(&docs, &id, "s")?.contains("timeout"), "{}", shown(&docs, &id, "s")?);
    assert_eq!(sym.pid(), Some(before), "사용자 함수 시간 초과가 기호 보조를 건드리지 않았다");
    assert!(text(&docs, &id, "e")?.contains("x^3"), "{}", shown(&docs, &id, "e")?);
    Ok(())
}

/// 폴더 링크: Windows 는 정션(권한 불필요), 그 밖은 심볼릭 링크.
fn link_dir(link: &Path, target: &Path) -> TestResult {
    #[cfg(windows)]
    {
        let out = Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output()?;
        if !out.status.success() {
            return Err(format!("정션을 만들지 못함: {}", String::from_utf8_lossy(&out.stdout)).into());
        }
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link)?;
    }
    Ok(())
}
