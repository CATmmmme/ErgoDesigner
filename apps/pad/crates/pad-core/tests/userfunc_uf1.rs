//! W9-2 UF1 — `py_call` 의 엔진 쪽 계약(가짜 호스트): 호스트가 읽어 넣은 `.py` 소스·지문으로만 부르고, 신뢰하지 않은 문서·보조 없음·잘못된 인자는 보조를 부르지 않는다.
//! 실제 Python 보조는 pad-app 통합 시험(`tests/userfunc.rs`)이 돈다.
use pad_core::files::{FileKey, FileKind, FileValue, LoadedFile, fingerprint};
use pad_core::{Document, Engine, Environment, Region, RegionBody, Section, SectionKind, UserCall, UserCallFailure, UserFuncEngine, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: src.into() }, ..Default::default() }
}

fn engine(regions: Vec<Region>) -> Engine {
    Engine::new(Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Default::default() }], ..Default::default() })
}

fn units() -> UnitTable {
    UnitTable::builtin()
}

fn value(e: &Engine, id: &str) -> Value {
    e.results().regions.get(id).map(|x| x.value.clone()).unwrap_or_else(|| Value::number(f64::NAN))
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Quantity { v, .. } => Some(*v),
        _ => None,
    }
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        _ => "",
    }
}

fn py(path: &str, source: &str) -> BTreeMap<FileKey, LoadedFile> {
    BTreeMap::from([(
        FileKey { kind: FileKind::Py, path: path.into() },
        LoadedFile { value: Ok(FileValue::Text(source.into())), fingerprint: fingerprint(source.as_bytes()) },
    )])
}

/// 받은 호출 하나: (경로, 지문, 소스, 함수 이름, 인자).
type Seen = (String, u64, String, String, Vec<f64>);

/// 받은 호출을 적어 두고 `reply` 를 돌려주는 가짜 엔진.
struct Fake {
    seen: Mutex<Vec<Seen>>,
    calls: AtomicUsize,
    reply: Mutex<Result<f64, UserCallFailure>>,
}

impl Fake {
    fn new(reply: Result<f64, UserCallFailure>) -> Self {
        Self { seen: Mutex::new(Vec::new()), calls: AtomicUsize::new(0), reply: Mutex::new(reply) }
    }
}

impl UserFuncEngine for Fake {
    fn call(&self, c: &UserCall<'_>, _: &dyn Fn() -> bool) -> Result<f64, UserCallFailure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut s) = self.seen.lock() {
            s.push((c.path.into(), c.fingerprint, c.source.into(), c.function.into(), c.args.to_vec()));
        }
        self.reply.lock().map_or_else(|_| Err(UserCallFailure::new("poisoned", "잠금")), |r| r.clone())
    }
}

struct Host<'a> {
    allowed: bool,
    engine: Option<&'a Fake>,
    cancelled: AtomicBool,
}

impl Environment for Host<'_> {
    fn code_allowed(&self) -> bool {
        self.allowed
    }
    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
    fn userfunc(&self) -> Option<&dyn UserFuncEngine> {
        self.engine.map(|e| e as &dyn UserFuncEngine)
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

fn host(fake: &Fake) -> Host<'_> {
    Host { allowed: true, engine: Some(fake), cancelled: AtomicBool::new(false) }
}

const SRC: &str = "def f(x, y):\n    return x + y\n";

#[test]
fn golden_call_passes_host_loaded_source_and_args_and_returns_a_dimensionless_number() {
    let fake = Fake::new(Ok(7.5));
    let mut e = engine(vec![m("n", "n := py_call(\"lib/f.py\", \"f\", 3, 4.5)")]);
    e.set_files(py("lib/f.py", SRC));
    e.recompute_all(&host(&fake), &units());
    assert_eq!(number(&value(&e, "n")), Some(7.5));
    let seen = fake.seen.lock().map(|s| s.clone()).unwrap_or_default();
    assert_eq!(seen, vec![("lib/f.py".to_owned(), fingerprint(SRC.as_bytes()), SRC.to_owned(), "f".to_owned(), vec![3.0, 4.5])]);
}

#[test]
fn regression_unread_file_or_computed_path_never_reaches_the_helper() {
    let fake = Fake::new(Ok(1.0));
    let mut e = engine(vec![m("a", "a := py_call(\"f.py\", \"f\", 1)"), m("p", "p := \"f.py\""), m("b", "b := py_call(p, \"f\", 1)")]);
    e.recompute_all(&host(&fake), &units());
    assert_eq!(code(&value(&e, "a")), "file_unread", "호스트가 읽어 주기 전에는 읽지 못함 오류");
    e.set_files(py("f.py", SRC));
    e.calculate_now(&host(&fake), &units());
    assert_eq!(number(&value(&e, "a")), Some(1.0));
    assert_eq!(code(&value(&e, "b")), "file_unread", "경로를 식으로 만든 호출은 읽어 주지 않으므로 오류 값");
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "오류 값이 된 호출은 보조에 가지 않는다");
}

#[test]
fn regression_untrusted_document_never_calls_the_helper() {
    let fake = Fake::new(Ok(1.0));
    let mut e = engine(vec![m("n", "n := py_call(\"f.py\", \"f\", 1)")]);
    e.set_files(py("f.py", SRC));
    e.recompute_all(&Host { allowed: false, engine: Some(&fake), cancelled: AtomicBool::new(false) }, &units());
    assert_eq!(code(&value(&e, "n")), "unsupported");
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0, "신뢰하지 않은 문서에서는 보조를 부르지 않는다(띄우지도 않는다)");
}

#[test]
fn edge_no_engine_is_unsupported_not_a_crash() {
    let mut e = engine(vec![m("n", "n := py_call(\"f.py\", \"f\", 1)")]);
    e.set_files(py("f.py", SRC));
    e.recompute_all(&Host { allowed: true, engine: None, cancelled: AtomicBool::new(false) }, &units());
    assert_eq!(code(&value(&e, "n")), "unsupported");
}

#[test]
fn edge_bad_arguments_are_rejected_before_the_helper() {
    let fake = Fake::new(Ok(1.0));
    let many = (0..17).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
    let regions = vec![
        m("withunit", "withunit := py_call(\"f.py\", \"f\", 3 m)"),
        m("text", "text := py_call(\"f.py\", \"f\", \"a\")"),
        m("mat", "mat := py_call(\"f.py\", \"f\", [1, 2])"),
        m("cplx", "cplx := py_call(\"f.py\", \"f\", 1 + 2i)"),
        m("under", "under := py_call(\"f.py\", \"_hidden\", 1)"),
        m("dunder", "dunder := py_call(\"f.py\", \"__import__\", 1)"),
        m("empty", "empty := py_call(\"f.py\", \"\", 1)"),
        m("few", "few := py_call(\"f.py\")"),
        m("first", "first := py_call(1, \"f\", 1)"),
        m("many", &format!("many := py_call(\"f.py\", \"f\", {many})")),
    ];
    let mut e = engine(regions);
    e.set_files(py("f.py", SRC));
    e.recompute_all(&host(&fake), &units());
    let got: Vec<_> = ["withunit", "text", "mat", "cplx", "under", "dunder", "empty", "few", "first", "many"].iter().map(|id| code(&value(&e, id)).to_owned()).collect();
    assert_eq!(got, ["unit_mismatch", "type_error", "type_error", "type_error", "domain_error", "domain_error", "domain_error", "arity_error", "type_error", "arity_error"], "{got:?}");
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn regression_helper_failures_and_bad_results_become_error_values() {
    for (reply, want) in [
        (Err(UserCallFailure::new("py_error", "ZeroDivisionError: division by zero")), "py_error"),
        (Err(UserCallFailure::new("timeout", "시간 초과")), "timeout"),
        (Ok(f64::NAN), "py_bad_result"),
        (Ok(f64::INFINITY), "py_bad_result"),
    ] {
        let fake = Fake::new(reply);
        let mut e = engine(vec![m("n", "n := py_call(\"f.py\", \"f\", 1)"), m("after", "after := 2 + 2")]);
        e.set_files(py("f.py", SRC));
        e.recompute_all(&host(&fake), &units());
        assert_eq!(code(&value(&e, "n")), want);
        assert_eq!(number(&value(&e, "after")), Some(4.0), "한 영역의 오류가 다른 영역을 막지 않는다");
    }
}

#[test]
fn regression_changed_source_fingerprint_recalculates_only_the_regions_that_call_it() {
    let fake = Fake::new(Ok(1.0));
    let mut e = engine(vec![m("n", "n := py_call(\"f.py\", \"f\", 1)"), m("o", "o := 5")]);
    e.set_files(py("f.py", SRC));
    e.recompute_all(&host(&fake), &units());
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
    assert!(!e.set_files(py("f.py", SRC)), "같은 내용이면 바뀐 것이 없다");
    e.calculate_now(&host(&fake), &units());
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1, "같은 파일이면 다시 부르지 않는다");
    if let Ok(mut r) = fake.reply.lock() {
        *r = Ok(2.0);
    }
    assert!(e.set_files(py("f.py", "def f(x):\n    return 2\n")), "파일이 바뀌었다");
    e.calculate_now(&host(&fake), &units());
    assert_eq!((number(&value(&e, "n")), fake.calls.load(Ordering::SeqCst)), (Some(2.0), 2), "파일을 고친 뒤 새 값");
}

#[test]
fn edge_cancel_stops_before_the_helper() {
    let fake = Fake::new(Ok(1.0));
    let mut e = engine(vec![m("n", "n := py_call(\"f.py\", \"f\", 1)")]);
    e.set_files(py("f.py", SRC));
    e.recompute_all(&Host { allowed: true, engine: Some(&fake), cancelled: AtomicBool::new(true) }, &units());
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
}
