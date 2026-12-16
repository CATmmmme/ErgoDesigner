//! W7-6 P5-IO2 — 파일 읽기·쓰기 함수의 엔진 쪽 계약. 엔진은 파일을 열지 않는다: 호스트가 읽어 넣은 내용(`set_files`)으로 값이 되고,
//! 쓰기는 `pending_writes` 에 '쓸 것'만 남으며 호스트가 `mark_written` 으로 알린 뒤에야 끝난 쓰기가 된다.
use pad_core::files::{FileKey, FileKind, FileRequest, FileValue, LoadedFile, fingerprint};
use pad_core::{Document, EditOp, Engine, Environment, Region, RegionBody, Section, SectionKind, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use std::collections::BTreeMap;

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: src.into() }, ..Default::default() }
}

fn engine(regions: Vec<Region>) -> Engine {
    Engine::new(Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Default::default() }], ..Default::default() })
}

fn key(kind: FileKind, path: &str) -> FileKey {
    FileKey { kind, path: path.into() }
}

fn csv(path: &str, rows: usize, cols: usize, data: &[f64]) -> BTreeMap<FileKey, LoadedFile> {
    let value = FileValue::Matrix { rows, cols, data: data.to_vec() };
    BTreeMap::from([(key(FileKind::Csv, path), LoadedFile { value: Ok(value), fingerprint: fingerprint(format!("{data:?}").as_bytes()) })])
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

fn units() -> UnitTable {
    UnitTable::builtin()
}

#[test]
fn golden_readcsv_becomes_a_matrix_after_host_loads_it() {
    let mut e = engine(vec![m("n", "n := rows(readcsv(\"a.csv\"))"), m("x", "x := readcsv(\"a.csv\")[1, 0]")]);
    e.recompute_all(&(), &units());
    assert_eq!(code(&value(&e, "x")), "file_unread", "읽어 주기 전에는 읽지 못함 오류(패닉도 빈 값도 아니다)");
    assert_eq!(e.file_requests(), vec![FileRequest::Read(key(FileKind::Csv, "a.csv"))], "같은 파일은 한 번만 요청한다");
    assert!(e.set_files(csv("a.csv", 2, 2, &[1.0, 2.0, 3.0, 4.0])));
    e.calculate_now(&(), &units());
    assert_eq!((number(&value(&e, "n")), number(&value(&e, "x"))), (Some(2.0), Some(3.0)));
}

#[test]
fn regression_changed_file_content_recomputes_only_regions_that_read_it() {
    let mut e = engine(vec![m("a", "a := readcsv(\"a.csv\")[0, 0]"), m("b", "b := a + 1"), m("c", "c := 5")]);
    e.set_files(csv("a.csv", 1, 1, &[10.0]));
    e.recompute_all(&(), &units());
    assert_eq!(number(&value(&e, "b")), Some(11.0));
    assert!(!e.set_files(csv("a.csv", 1, 1, &[10.0])), "같은 내용은 바뀐 것이 아니다");
    e.calculate_now(&(), &units());
    assert_eq!(e.last_dirty(), 0);
    assert!(e.set_files(csv("a.csv", 1, 1, &[20.0])));
    e.calculate_now(&(), &units());
    assert_eq!(number(&value(&e, "b")), Some(21.0), "내용 지문이 영역 서명에 들어 하류까지 다시 계산된다");
    assert_eq!(e.last_dirty(), 2, "읽는 영역 a 와 하류 b 만 — c 는 그대로");
}

#[test]
fn edge_path_must_be_a_text_constant_and_errors_are_values() {
    let mut e = engine(vec![m("p", "p := \"a.csv\""), m("x", "x := readcsv(p)"), m("y", "y := readcsv(1)"), m("z", "z := readcsv()"), m("i", "i := readimage(\"a.png\")")]);
    e.recompute_all(&(), &units());
    assert!(!e.set_files(csv("a.csv", 1, 1, &[1.0])), "요청에 없는 파일은 받지 않는다(식으로 만든 경로는 미리 읽을 목록에 없다)");
    e.calculate_now(&(), &units());
    assert_eq!(code(&value(&e, "x")), "file_unread");
    assert_eq!(code(&value(&e, "y")), "type_error");
    assert_eq!(code(&value(&e, "z")), "arity_error");
    assert_eq!(code(&value(&e, "i")), "unsupported", "그림 디코더가 없다");
    assert!(e.file_requests().is_empty());
    let bad = BTreeMap::from([(key(FileKind::Csv, "b.csv"), LoadedFile { value: Err("1행 2열 'x' 은 수가 아닙니다".into()), fingerprint: 7 })]);
    let mut e = engine(vec![m("b", "b := readcsv(\"b.csv\")")]);
    e.set_files(bad);
    e.recompute_all(&(), &units());
    assert_eq!(code(&value(&e, "b")), "file_error", "호스트의 해독 오류는 그 영역의 오류 값");
}

struct Untrusted;

impl Environment for Untrusted {
    fn code_allowed(&self) -> bool {
        false
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

#[test]
fn regression_untrusted_document_gets_unsupported_for_read_and_write() {
    let mut e = engine(vec![m("r", "r := readcsv(\"a.csv\")"), m("w", "w := writecsv(\"o.csv\", [1, 2])"), m("t", "t := readtext(\"a.txt\")")]);
    e.set_files(csv("a.csv", 1, 1, &[1.0]));
    e.recompute_all(&Untrusted, &units());
    assert_eq!((code(&value(&e, "r")), code(&value(&e, "w")), code(&value(&e, "t"))), ("unsupported", "unsupported", "unsupported"));
    assert!(e.pending_writes().is_empty(), "신뢰 안 된 문서는 쓸 것도 남기지 않는다");
}

#[test]
fn golden_write_is_pending_until_host_marks_it_written_once() {
    let mut e = engine(vec![m("w", "w := writecsv(\"o.csv\", [1, 2; 3, 4])")]);
    e.recompute_all(&(), &units());
    assert_eq!(code(&value(&e, "w")), "write_approval", "승인 전에는 쓰지 않고 '쓰기 승인 필요'");
    let pending = e.pending_writes();
    assert_eq!(pending.len(), 1);
    assert_eq!((pending[0].region.as_str(), pending[0].key.path.as_str()), ("w", "o.csv"));
    assert_eq!(pending[0].data, FileValue::Matrix { rows: 2, cols: 2, data: vec![1.0, 2.0, 3.0, 4.0] });
    assert!(!e.was_written("o.csv"));
    assert!(e.mark_written("o.csv", pending[0].digest, 11));
    assert_eq!(e.written_fingerprint("o.csv"), Some(11));
    e.calculate_now(&(), &units());
    assert_eq!(number(&value(&e, "w")), Some(2.0), "끝난 쓰기는 쓴 행 수");
    assert!(e.pending_writes().is_empty(), "같은 내용은 다시 쓰이지 않는다(승인 한 번 = 쓰기 한 번)");
    e.recompute_all(&(), &units());
    assert!(e.pending_writes().is_empty(), "전체 다시 계산도 같은 파일을 되풀이해 쓰게 하지 않는다");
    assert_eq!(number(&value(&e, "w")), Some(2.0));
}

#[test]
fn regression_changed_data_needs_a_new_approval_and_dropped_call_is_not_written() {
    let mut e = engine(vec![m("w", "w := writecsv(\"o.csv\", [1, 2])")]);
    let tbl = units();
    e.recompute_all(&(), &tbl);
    let first = e.pending_writes();
    e.mark_written("o.csv", first[0].digest, 11);
    e.calculate_now(&(), &tbl);
    assert!(e.apply(EditOp::SetSource { region: "w".into(), source: "w := writecsv(\"o.csv\", [1, 3])".into() }, &(), &tbl).is_ok());
    assert_eq!(code(&value(&e, "w")), "write_approval", "내용이 바뀌면 새 승인이 필요하다");
    assert_eq!(e.pending_writes().len(), 1);
    assert!(e.was_written("o.csv"));
    assert!(e.apply(EditOp::SetSource { region: "w".into(), source: "w := 1".into() }, &(), &tbl).is_ok());
    assert!(e.pending_writes().is_empty(), "식에서 빠진 쓰기는 호스트가 쓰지 않는다");
}

#[test]
fn edge_write_argument_checks() {
    let mut e = engine(vec![
        m("u", "u := writecsv(\"o.csv\", [1 m, 2 m])"),
        m("s", "s := writecsv(\"o.csv\", 3)"),
        m("t", "t := writetext(\"o.txt\", 5)"),
        m("k", "k := writetext(\"o.txt\", \"안녕\")"),
    ]);
    e.recompute_all(&(), &units());
    assert_eq!(code(&value(&e, "u")), "unit_mismatch", "단위가 있으면 어떤 단위로 쓸지 몰라 거절");
    assert_eq!(code(&value(&e, "s")), "type_error", "스칼라는 행렬이 아니다");
    assert_eq!(code(&value(&e, "t")), "type_error");
    assert_eq!(code(&value(&e, "k")), "write_approval");
    let requests = e.file_requests();
    assert!(requests.contains(&FileRequest::Write(key(FileKind::Text, "o.txt"))) && requests.contains(&FileRequest::Write(key(FileKind::Csv, "o.csv"))));
}

fn message(v: &Value) -> &str {
    match v {
        Value::Error { msg, .. } => msg,
        _ => "",
    }
}

fn pending_paths(e: &Engine) -> Vec<String> {
    e.pending_writes().into_iter().map(|p| p.key.path).collect()
}

fn set_source(e: &mut Engine, region: &str, source: &str, tbl: &UnitTable) {
    assert!(e.apply(EditOp::SetSource { region: region.into(), source: source.into() }, &(), tbl).is_ok());
}

#[test]
fn regression_w7_pending_is_only_what_the_last_evaluation_wrote() {
    let tbl = units();
    let mut e = engine(vec![m("w", "w := writetext(\"o.txt\", \"old\")")]);
    e.recompute_all(&(), &tbl);
    assert_eq!(pending_paths(&e), ["o.txt"]);
    set_source(&mut e, "w", "w := writetext(\"o.txt\", missing)", &tbl);
    assert_eq!(code(&value(&e, "w")), "undefined_name");
    assert!(e.pending_writes().is_empty(), "쓰기 호출 전에 실패한 평가는 이전 내용을 남기지 않는다");
    set_source(&mut e, "w", "w := writetext(\"o.txt\", \"new\")", &tbl);
    assert_eq!(e.pending_writes().first().map(|p| p.data.clone()), Some(FileValue::Text("new".into())));
}

#[test]
fn edge_w7_one_regions_reevaluation_keeps_other_regions_pending() {
    let tbl = units();
    let mut e = engine(vec![m("a", "a := writetext(\"o.txt\", \"x\")"), m("b", "b := writetext(\"p.txt\", \"y\")"), m("c", "c := writetext(\"q.txt\", \"1\")"), m("d", "d := writetext(\"q.txt\", \"2\")")]);
    e.recompute_all(&(), &tbl);
    set_source(&mut e, "a", "a := writetext(\"o.txt\", missing)", &tbl);
    let mut paths = pending_paths(&e);
    paths.sort();
    assert_eq!(paths, ["p.txt", "q.txt"], "a 의 재평가가 b·c·d 의 쓸 것을 지우지 않는다");
    set_source(&mut e, "d", "d := writetext(\"q.txt\", missing)", &tbl);
    assert_eq!(e.pending_writes().iter().find(|p| p.key.path == "q.txt").map(|p| p.region.as_str()), Some("c"), "같은 경로를 쓰던 다른 영역의 쓸 것이 남는다");
}

#[test]
fn regression_w7_dynamic_paths_are_neither_read_nor_written() {
    let tbl = units();
    let text = BTreeMap::from([(key(FileKind::Text, "in.txt"), LoadedFile { value: Ok(FileValue::Text("old".into())), fingerprint: 5 })]);
    let mut e = engine(vec![
        m("p", "p := \"in.txt\""),
        m("x", "x := readtext(p)"),
        m("y", "y := readtext(\"in.txt\")"),
        m("q", "q := p"),
        m("c", "c := readtext(q)"),
        m("w", "w := writetext(p, \"s\")"),
        m("z", "z := writetext(\"o.txt\", \"z\")"),
    ]);
    e.set_files(text);
    e.recompute_all(&(), &tbl);
    assert!(matches!(value(&e, "y"), Value::Str(s) if &*s == "old"));
    assert_eq!((code(&value(&e, "x")), code(&value(&e, "c"))), ("file_unread", "file_unread"), "다른 영역이 같은 파일을 읽어도 경로가 글 상수가 아니면 못 읽는다");
    assert!(code(&value(&e, "w")) == "write_approval" && message(&value(&e, "w")).contains("글 상수"), "{:?}", value(&e, "w"));
    assert_eq!(pending_paths(&e), ["o.txt"], "동적 경로 쓰기는 쓸 것을 남기지 않는다");
}

/// 사용자 함수 안의 파일 함수는 읽지도 쓰지도 않는다 `[AI 제안]`(w7-io2 2회차 1) — 부른 영역의 서명에 그 파일 지문이 없어 낡은 값이 남을 수 있기 때문이다.
#[test]
fn edge_file_functions_inside_user_functions_are_refused_with_a_clear_message() {
    let tbl = units();
    let text = BTreeMap::from([(key(FileKind::Text, "in.txt"), LoadedFile { value: Ok(FileValue::Text("old".into())), fingerprint: 5 })]);
    let mut e = engine(vec![
        m("f", "f(x) := readtext(\"in.txt\")"),
        m("y", "y := f(1)"),
        m("g", "g(x) := writetext(\"o.txt\", x)"),
        m("w", "w := g(\"A\")"),
    ]);
    e.set_files(text);
    e.recompute_all(&(), &tbl);
    assert!(code(&value(&e, "y")) == "file_unread" && message(&value(&e, "y")).contains("사용자 함수"), "{:?}", value(&e, "y"));
    assert!(code(&value(&e, "w")) == "write_approval" && message(&value(&e, "w")).contains("사용자 함수"), "{:?}", value(&e, "w"));
    assert!(pending_paths(&e).is_empty(), "함수 안 쓰기는 쓸 것을 남기지 않는다");
}

#[test]
fn golden_json_text_and_wav_values() {
    let mut files = BTreeMap::new();
    let ok = |value| LoadedFile { value: Ok(value), fingerprint: 1 };
    files.insert(key(FileKind::Json, "j.json"), ok(FileValue::Json(serde_json::json!({"a": 2.5, "name": "x", "list": [1, 2, 3], "mix": [1, "z"], "nested": {"k": true}}))));
    files.insert(key(FileKind::Text, "t.txt"), ok(FileValue::Text("가나\n".into())));
    files.insert(key(FileKind::Wav, "s.wav"), ok(FileValue::Wav { rate: 8000, channels: 2, bits: 16, rows: 2, data: vec![0.0, 0.5, -0.5, 1.0] }));
    files.insert(key(FileKind::Json, "n.json"), ok(FileValue::Json(serde_json::json!({"a": null}))));
    let mut e = engine(vec![
        m("j", "j := readjson(\"j.json\")"),
        m("a", "a := j.a"),
        m("name", "name := j.name"),
        m("l", "l := rows(j.list)"),
        m("k", "k := j.nested.k"),
        m("t", "t := readtext(\"t.txt\")"),
        m("w", "w := readwav(\"s.wav\")"),
        m("r", "r := w.rate"),
        m("c", "c := cols(w.samples)"),
        m("n", "n := readjson(\"n.json\")"),
    ]);
    e.set_files(files);
    e.recompute_all(&(), &units());
    assert_eq!(number(&value(&e, "a")), Some(2.5));
    assert!(matches!(value(&e, "name"), Value::Str(s) if &*s == "x"));
    assert_eq!(number(&value(&e, "l")), Some(3.0), "수 배열은 열벡터");
    assert_eq!(value(&e, "k"), Value::Bool(true));
    assert!(matches!(value(&e, "t"), Value::Str(s) if &*s == "가나\n"));
    assert_eq!((number(&value(&e, "r")), number(&value(&e, "c"))), (Some(8000.0), Some(2.0)));
    assert_eq!(code(&value(&e, "n")), "file_error", "null 은 값으로 읽지 않는다");
}
