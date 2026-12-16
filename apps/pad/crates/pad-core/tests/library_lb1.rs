//! W7-9 P5-LB1 — 로컬 라이브러리 표 조회 함수 `lib(표, 행, 열)`·`lib(표, 행)` 의 엔진 쪽 계약. 엔진은 파일을 열지 않는다: 호스트가 해독한 표(`FileValue::Table`)를 넣으면 값이 된다.
//! 표 값은 모두 지어낸 '시험용' 값이다(실제 규격 값이 아니다).
use pad_core::files::{FileKey, FileKind, FileRequest, FileValue, LoadedFile, fingerprint};
use pad_core::regions::table::{Column, Spec};
use pad_core::{Document, Engine, Environment, Region, RegionBody, Section, SectionKind, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use std::collections::BTreeMap;

fn m(id: &str, src: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: src.into() }, ..Default::default() }
}

fn engine(regions: Vec<Region>) -> Engine {
    Engine::new(Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Default::default() }], ..Default::default() })
}

fn key(name: &str) -> FileKey {
    FileKey { kind: FileKind::Table, path: name.into() }
}

fn units() -> UnitTable {
    UnitTable::builtin()
}

fn col(name: &str, unit: Option<&str>) -> Column {
    Column { name: name.into(), unit: unit.map(str::to_owned), extra: String::new() }
}

fn spec(columns: Vec<Column>, rows: &[&[&str]]) -> Spec {
    Spec { columns, cells: rows.iter().map(|r| r.iter().map(|s| (*s).to_owned()).collect()).collect() }
}

/// 시험용 표: 이름·`Ix`(cm^4)·`w`(kg/m)·품명(글)·빈(칸이 빈 열). 행 `시험D` 는 두 번 나온다.
fn sample() -> Spec {
    spec(
        vec![col("이름", None), col("Ix", Some("cm^4")), col("w", Some("kg/m")), col("품명", None), col("빈", None)],
        &[&["시험A", "10", "2.5", "시험품", ""], &["시험B", "20", "4", "또 다른 시험품", ""], &["시험D", "1", "1", "x", ""], &["시험D", "2", "2", "y", ""]],
    )
}

fn load(name: &str, spec: Spec) -> BTreeMap<FileKey, LoadedFile> {
    let fp = fingerprint(format!("{spec:?}").as_bytes());
    BTreeMap::from([(key(name), LoadedFile { value: Ok(FileValue::Table(spec)), fingerprint: fp })])
}

fn value(e: &Engine, id: &str) -> Value {
    e.results().regions.get(id).map(|x| x.value.clone()).unwrap_or_else(|| Value::number(f64::NAN))
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        _ => "",
    }
}

fn message(v: &Value) -> &str {
    match v {
        Value::Error { msg, .. } => msg,
        _ => "",
    }
}

fn si(v: &Value) -> Option<f64> {
    match v {
        Value::Quantity { v, .. } => Some(*v),
        _ => None,
    }
}

fn near(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() <= 1e-9 * b.abs().max(1e-30))
}

/// 표 `t`(시험용 표)를 넣고 한 번 계산한 엔진.
fn run(sources: &[(&str, &str)]) -> Engine {
    let mut e = engine(sources.iter().map(|(id, s)| m(id, s)).collect());
    e.recompute_all(&(), &units());
    e.set_files(load("t", sample()));
    e.calculate_now(&(), &units());
    e
}

#[test]
fn golden_lib_cell_carries_the_unit_line_unit_and_converts_to_another_unit() {
    let e = run(&[("a", "a := lib(\"t\", \"시험A\", \"Ix\")"), ("d", "d := lib(\"t\", \"시험A\", \"Ix\") to mm^4"), ("w", "w := lib(\"t\", \"시험B\", \"w\")")]);
    // 10 cm^4 = 10 × 1e-8 m^4 = 1e-7 m^4(SI 보관) — 값은 시험용
    assert!(near(si(&value(&e, "a")), 1e-7), "{:?}", value(&e, "a"));
    let shown = e.results().regions.get("d").and_then(|x| x.display.clone()).expect("to 가 표시 값을 낸다");
    assert_eq!(shown.unit_text, "mm^4");
    assert!(near(si(&shown.numeric), 1e5), "10 cm^4 = 100000 mm^4: {:?}", shown.numeric);
    assert!(near(si(&value(&e, "w")), 4.0), "kg/m 는 SI 와 같다: {:?}", value(&e, "w"));
}

#[test]
fn golden_lib_table_without_unit_line_is_dimensionless_and_text_cells_are_text() {
    let plain = spec(vec![col("이름", None), col("수", None), col("글", None)], &[&["시험A", "7.5", "시험 글"]]);
    let mut e = engine(vec![m("n", "n := lib(\"p\", \"시험A\", \"수\")"), m("s", "s := lib(\"p\", \"시험A\", \"글\")"), m("k", "k := lib(\"p\", \"시험A\", \"수\") * 2")]);
    e.set_files(load("p", plain));
    e.recompute_all(&(), &units());
    assert!(matches!(value(&e, "n"), Value::Quantity { v, ref meta, .. } if v == 7.5 && *meta == Default::default()), "{:?}", value(&e, "n"));
    assert!(matches!(value(&e, "s"), Value::Str(s) if &*s == "시험 글"), "{:?}", value(&e, "s"));
    assert_eq!(si(&value(&e, "k")), Some(15.0));
}

#[test]
fn golden_lib_row_is_a_record_of_column_names_to_values() {
    let e = run(&[("r", "r := lib(\"t\", \"시험A\")"), ("x", "x := r.Ix"), ("n", "n := r.품명")]);
    let Value::Record { fields, .. } = value(&e, "r") else { panic!("레코드가 아님: {:?}", value(&e, "r")) };
    // 이름 없는 열은 없고, 빈 칸 열('빈')은 싣지 않는다
    assert_eq!(fields.keys().map(String::as_str).collect::<Vec<_>>(), ["이름", "Ix", "w", "품명"]);
    assert!(near(si(&fields["Ix"]), 1e-7) && near(si(&fields["w"]), 2.5), "{fields:?}");
    assert!(matches!(&fields["품명"], Value::Str(s) if &**s == "시험품"));
    assert!(near(si(&value(&e, "x")), 1e-7), "레코드 필드 접근: {:?}", value(&e, "x"));
    assert!(matches!(value(&e, "n"), Value::Str(s) if &*s == "시험품"), "{:?}", value(&e, "n"));
}

#[test]
fn regression_changed_table_recomputes_only_regions_that_use_it() {
    let mut e = engine(vec![m("a", "a := lib(\"t\", \"시험A\", \"w\")"), m("b", "b := a + 1 kg/m"), m("c", "c := 5")]);
    e.set_files(load("t", sample()));
    e.recompute_all(&(), &units());
    assert!(near(si(&value(&e, "b")), 3.5));
    assert!(!e.set_files(load("t", sample())), "같은 내용은 바뀐 것이 아니다");
    e.calculate_now(&(), &units());
    assert_eq!(e.last_dirty(), 0);
    let mut changed = sample();
    changed.cells[0][2] = "9".into();
    assert!(e.set_files(load("t", changed)));
    e.calculate_now(&(), &units());
    assert!(near(si(&value(&e, "b")), 10.0), "표 내용 지문이 영역 서명에 들어 하류까지 다시 계산된다: {:?}", value(&e, "b"));
    assert_eq!(e.last_dirty(), 2, "a·b 만 다시 계산(c 는 아님)");
}

#[test]
fn regression_two_regions_on_one_table_make_one_request() {
    let mut e = engine(vec![m("a", "a := lib(\"t\", \"시험A\", \"w\")"), m("b", "b := lib(\"t\", \"시험B\")"), m("c", "c := lib(\"u\", \"시험A\", \"w\")")]);
    e.recompute_all(&(), &units());
    assert_eq!(e.file_requests(), vec![FileRequest::Read(key("t")), FileRequest::Read(key("u"))], "같은 표는 한 번만 요청한다(표마다 하나)");
    assert_eq!(code(&value(&e, "a")), "file_unread", "읽어 주기 전에는 읽지 못함 오류");
}

#[test]
fn edge_missing_table_row_column_and_empty_cell_name_what_is_missing() {
    let mut e = engine(vec![
        m("t0", "t0 := lib(\"없는표\", \"시험A\", \"Ix\")"),
        m("r", "r := lib(\"t\", \"없는행\", \"Ix\")"),
        m("c", "c := lib(\"t\", \"시험A\", \"없는열\")"),
        m("b", "b := lib(\"t\", \"시험A\", \"빈\")"),
        m("rr", "rr := lib(\"t\", \"없는행\")"),
    ]);
    let mut files = load("t", sample());
    files.insert(key("없는표"), LoadedFile { value: Err("파일을 찾을 수 없습니다: 시험".into()), fingerprint: 1 });
    e.set_files(files);
    e.recompute_all(&(), &units());
    for id in ["t0", "r", "c", "b", "rr"] {
        assert_eq!(code(&value(&e, id)), "lib_missing", "{id}: {:?}", value(&e, id));
    }
    assert!(message(&value(&e, "t0")).contains("없는표") && message(&value(&e, "t0")).contains("찾을 수 없습니다"));
    assert!(message(&value(&e, "r")).contains("행 '없는행'"));
    assert!(message(&value(&e, "c")).contains("열 '없는열'"));
    assert!(message(&value(&e, "b")).contains("비어 있습니다"));
}

#[test]
fn edge_duplicate_row_name_and_duplicate_column_name_are_ambiguous() {
    let dup = spec(vec![col("이름", None), col("값", None), col("값", None)], &[&["시험A", "1", "2"]]);
    let mut e = engine(vec![m("d", "d := lib(\"t\", \"시험D\", \"Ix\")"), m("dr", "dr := lib(\"t\", \"시험D\")"), m("c", "c := lib(\"u\", \"시험A\", \"값\")"), m("cr", "cr := lib(\"u\", \"시험A\")")]);
    let mut files = load("t", sample());
    files.extend(load("u", dup));
    e.set_files(files);
    e.recompute_all(&(), &units());
    for id in ["d", "dr", "c", "cr"] {
        assert_eq!(code(&value(&e, id)), "lib_ambiguous", "{id}: {:?}", value(&e, id));
    }
}

#[test]
fn edge_names_are_trimmed_exact_and_arguments_are_checked() {
    let e = run(&[
        ("a", "a := lib(\"t\", \"  시험A \", \" w \")"),
        ("case", "case := lib(\"t\", \"시험a\", \"w\")"),
        ("n", "n := lib(\"t\", 1, \"w\")"),
        ("c2", "c2 := lib(\"t\", \"시험A\", 2)"),
        ("t1", "t1 := lib(\"t\")"),
        ("t4", "t4 := lib(\"t\", \"시험A\", \"w\", 1)"),
        ("nt", "nt := lib(1, \"시험A\")"),
    ]);
    assert!(near(si(&value(&e, "a")), 2.5), "앞뒤 공백은 뗀다: {:?}", value(&e, "a"));
    assert_eq!(code(&value(&e, "case")), "lib_missing", "대소문자는 구별한다");
    assert_eq!((code(&value(&e, "n")), code(&value(&e, "c2")), code(&value(&e, "nt"))), ("type_error", "type_error", "type_error"));
    assert_eq!((code(&value(&e, "t1")), code(&value(&e, "t4"))), ("arity_error", "arity_error"));
}

#[test]
fn edge_bad_unit_text_is_an_error_for_that_cell_only() {
    let bad = spec(vec![col("이름", None), col("가", Some("시험없는단위")), col("나", None)], &[&["시험A", "1", "2"]]);
    let mut e = engine(vec![m("a", "a := lib(\"t\", \"시험A\", \"가\")"), m("b", "b := lib(\"t\", \"시험A\", \"나\")"), m("r", "r := lib(\"t\", \"시험A\")")]);
    e.set_files(load("t", bad));
    e.recompute_all(&(), &units());
    assert!(matches!(value(&e, "a"), Value::Error { .. }), "단위를 못 읽으면 그 칸 조회만 오류: {:?}", value(&e, "a"));
    assert_eq!(si(&value(&e, "b")), Some(2.0));
    assert!(matches!(value(&e, "r"), Value::Error { .. }), "레코드는 칸 하나라도 못 읽으면 오류");
}

#[test]
fn edge_table_name_must_be_a_text_constant_and_user_functions_are_refused() {
    let mut e = engine(vec![m("p", "p := \"t\""), m("x", "x := lib(p, \"시험A\", \"w\")"), m("f", "f(k) := lib(\"t\", \"시험A\", k)"), m("y", "y := f(\"w\")"), m("ok", "ok := lib(\"t\", \"시험A\", \"w\")")]);
    e.recompute_all(&(), &units());
    assert_eq!(e.file_requests(), vec![FileRequest::Read(key("t"))], "식으로 만든 표 이름은 미리 읽을 목록에 없다");
    e.set_files(load("t", sample()));
    e.calculate_now(&(), &units());
    assert_eq!(code(&value(&e, "x")), "file_unread");
    assert!(code(&value(&e, "y")) == "file_unread" && message(&value(&e, "y")).contains("사용자 함수"), "{:?}", value(&e, "y"));
    assert!(near(si(&value(&e, "ok")), 2.5), "글 상수로 적은 영역은 읽힌다");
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
fn regression_untrusted_document_gets_unsupported_for_lib() {
    let mut e = engine(vec![m("a", "a := lib(\"t\", \"시험A\", \"w\")"), m("r", "r := lib(\"t\", \"시험A\")")]);
    e.set_files(load("t", sample()));
    e.recompute_all(&Untrusted, &units());
    assert_eq!((code(&value(&e, "a")), code(&value(&e, "r"))), ("unsupported", "unsupported"));
}
