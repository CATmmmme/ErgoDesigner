//! W9-3 P5-UF2 — `wasm_call("파일.wasm", "함수", 인자…)` 의 엔진 쪽 계약. 엔진은 파일을 열지 않는다: 호스트가 읽어 넣은 바이트(`FileValue::Bytes`)로 부른다.
//! .wasm 시험 파일은 손으로 쓴 바이트(아래 `Wasm` 짜기 — wat 파서 없음)다. 경로 검사(폴더 밖·절대 경로 등)는 호스트 쪽이라 pad-app/tests/wasm_uf2.rs 에서 본다.
use pad_core::files::{FileKey, FileKind, FileRequest, FileValue, LoadedFile, MAX_WASM_BYTES, fingerprint};
use pad_core::{DocEnv, Document, Engine, Environment, Region, RegionBody, Section, SectionKind, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const F64: u8 = 0x7C;
const I32: u8 = 0x7F;

fn uleb(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn vec_of(items: Vec<Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    uleb(items.len(), &mut out);
    items.into_iter().for_each(|i| out.extend(i));
    out
}

fn name(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    uleb(s.len(), &mut out);
    out.extend(s.as_bytes());
    out
}

fn section(id: u8, body: Vec<u8>) -> Vec<u8> {
    let mut out = vec![id];
    uleb(body.len(), &mut out);
    out.extend(body);
    out
}

/// 손으로 짜는 .wasm: 타입·가져오기·함수·메모리·내보내기·start·코드 구역만 쓴다.
#[derive(Default)]
struct Wasm {
    types: Vec<(Vec<u8>, Vec<u8>)>,
    imports: Vec<(&'static str, &'static str, u8)>,
    funcs: Vec<(u8, Vec<u8>)>,
    memory_min: Option<usize>,
    exports: Vec<(&'static str, u8, u8)>,
    start: Option<u8>,
}

impl Wasm {
    fn bytes(&self) -> Vec<u8> {
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        let types = self.types.iter().map(|(p, r)| [vec![0x60], vec_of(p.iter().map(|t| vec![*t]).collect()), vec_of(r.iter().map(|t| vec![*t]).collect())].concat()).collect();
        out.extend(section(1, vec_of(types)));
        if !self.imports.is_empty() {
            out.extend(section(2, vec_of(self.imports.iter().map(|(m, n, t)| [name(m), name(n), vec![0x00, *t]].concat()).collect())));
        }
        out.extend(section(3, vec_of(self.funcs.iter().map(|(t, _)| vec![*t]).collect())));
        if let Some(min) = self.memory_min {
            let mut limits = vec![0x00];
            uleb(min, &mut limits);
            out.extend(section(5, vec_of(vec![limits])));
        }
        out.extend(section(7, vec_of(self.exports.iter().map(|(n, kind, idx)| [name(n), vec![*kind, *idx]].concat()).collect())));
        if let Some(s) = self.start {
            out.extend(section(8, vec![s]));
        }
        let bodies = self
            .funcs
            .iter()
            .map(|(_, code)| {
                let mut body = vec![0x00]; // 지역 변수 묶음 0개
                body.extend(code);
                let mut sized = Vec::new();
                uleb(body.len(), &mut sized);
                sized.extend(body);
                sized
            })
            .collect();
        out.extend(section(10, vec_of(bodies)));
        out
    }

    fn func(mut self, params: &[u8], results: &[u8], export: &'static str, code: &[u8]) -> Self {
        let ty = self.types.iter().position(|t| t.0 == params && t.1 == results).unwrap_or_else(|| {
            self.types.push((params.to_vec(), results.to_vec()));
            self.types.len() - 1
        });
        self.exports.push((export, 0x00, (self.imports.len() + self.funcs.len()) as u8));
        self.funcs.push((ty as u8, code.to_vec()));
        self
    }
}

/// (f64, f64) → f64: a + b.
fn add_wasm() -> Vec<u8> {
    Wasm::default().func(&[F64, F64], &[F64], "add", &[0x20, 0, 0x20, 1, 0xA0, 0x0B]).bytes()
}

fn engine_with(file: Vec<u8>, sources: &[(&str, &str)]) -> Engine {
    let regions = sources.iter().map(|(id, s)| Region { id: (*id).into(), body: RegionBody::Math { source: (*s).into() }, ..Default::default() }).collect();
    let mut e = Engine::new(Document { id: "d".into(), sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions, ..Default::default() }], ..Default::default() });
    let key = FileKey { kind: FileKind::Wasm, path: "p.wasm".into() };
    let fp = fingerprint(&file);
    e.set_files(BTreeMap::from([(key, LoadedFile { value: Ok(FileValue::Bytes(file)), fingerprint: fp })]));
    e
}

fn run(file: Vec<u8>, source: &str) -> Value {
    run_in(file, source, &())
}

fn run_in(file: Vec<u8>, source: &str, env: &dyn DocEnv) -> Value {
    let mut e = engine_with(file, &[("r", source)]);
    e.recompute_all(env, &UnitTable::builtin());
    e.results().regions.get("r").map(|x| x.value.clone()).unwrap_or_else(|| Value::number(f64::NAN))
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        _ => "",
    }
}

fn message(v: &Value) -> String {
    match v {
        Value::Error { msg, .. } => msg.clone(),
        other => format!("{other:?}"),
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Quantity { v, .. } => Some(*v),
        _ => None,
    }
}

#[test]
fn golden_wasm_call_adds_two_numbers_and_requests_the_file() {
    let mut e = engine_with(add_wasm(), &[("r", "r := wasm_call(\"p.wasm\", \"add\", 2, 3.5)"), ("s", "s := r * 2")]);
    e.recompute_all(&(), &UnitTable::builtin());
    assert_eq!(number(&e.results().regions["r"].value), Some(5.5));
    assert_eq!(number(&e.results().regions["s"].value), Some(11.0));
    assert_eq!(e.file_requests(), vec![FileRequest::Read(FileKey { kind: FileKind::Wasm, path: "p.wasm".into() })]);
}

#[test]
fn golden_zero_arg_function_and_same_bytes_reuse_the_cache() {
    let pi = Wasm::default().func(&[], &[F64], "pi", &[0x44, 0x18, 0x2D, 0x44, 0x54, 0xFB, 0x21, 0x09, 0x40, 0x0B]).bytes();
    for _ in 0..3 {
        assert_eq!(number(&run(pi.clone(), "r := wasm_call(\"p.wasm\", \"pi\")")), Some(std::f64::consts::PI));
    }
}

#[test]
fn regression_not_loaded_file_is_an_error_value() {
    let mut e = Engine::new(Document {
        id: "d".into(),
        sections: vec![Section { id: "s".into(), kind: SectionKind::Flow, regions: vec![Region { id: "r".into(), body: RegionBody::Math { source: "r := wasm_call(\"p.wasm\", \"add\", 1, 2)".into() }, ..Default::default() }], ..Default::default() }],
        ..Default::default()
    });
    e.recompute_all(&(), &UnitTable::builtin());
    assert_eq!(code(&e.results().regions["r"].value), "file_unread");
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
fn regression_untrusted_document_does_not_run_the_plugin() {
    let v = run_in(add_wasm(), "r := wasm_call(\"p.wasm\", \"add\", 1, 2)", &Untrusted);
    assert_eq!(code(&v), "unsupported", "{v:?}");
}

#[test]
fn edge_arguments_must_be_unitless_reals_and_names_text() {
    assert_eq!(code(&run(add_wasm(), "r := wasm_call(\"p.wasm\", \"add\", 2 m, 3)")), "unit_mismatch");
    assert_eq!(code(&run(add_wasm(), "r := wasm_call(\"p.wasm\", \"add\", 1 + 2i, 3)")), "type_error");
    assert_eq!(code(&run(add_wasm(), "r := wasm_call(\"p.wasm\", 5, 1, 3)")), "type_error");
    assert_eq!(code(&run(add_wasm(), "r := wasm_call(\"p.wasm\")")), "arity_error");
}

#[test]
fn edge_missing_function_wrong_arity_and_wrong_types() {
    let m = Wasm::default()
        .func(&[F64], &[I32], "to_int", &[0x41, 0x01, 0x0B])
        .func(&[I32], &[F64], "from_int", &[0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0x0B])
        .func(&[F64], &[], "no_result", &[0x0B])
        .bytes();
    assert!(message(&run(m.clone(), "r := wasm_call(\"p.wasm\", \"nope\", 1)")).contains("없습니다"));
    assert!(message(&run(m.clone(), "r := wasm_call(\"p.wasm\", \"to_int\", 1)")).contains("f64"), "결과가 i32 인 함수는 받지 않는다");
    assert!(message(&run(m.clone(), "r := wasm_call(\"p.wasm\", \"from_int\", 1)")).contains("f64"), "인자가 i32 인 함수는 받지 않는다");
    assert!(message(&run(m.clone(), "r := wasm_call(\"p.wasm\", \"no_result\", 1)")).contains("f64"));
    assert_eq!(code(&run(add_wasm(), "r := wasm_call(\"p.wasm\", \"add\", 1)")), "arity_error", "인자 수가 다르면 호출하지 않는다");
    let mem = Wasm { memory_min: Some(1), exports: vec![("mem", 0x02, 0)], ..Wasm::default() };
    let with_mem = mem.func(&[F64], &[F64], "id", &[0x20, 0, 0x0B]).bytes();
    assert!(message(&run(with_mem, "r := wasm_call(\"p.wasm\", \"mem\")")).contains("함수가 아닙니다"));
}

#[test]
fn edge_invalid_binaries_are_error_values() {
    for bad in [Vec::new(), b"not wasm".to_vec(), b"\0asm\x01\0\0\0\x01\xFF".to_vec(), b"(module)".to_vec()] {
        let v = run(bad, "r := wasm_call(\"p.wasm\", \"add\", 1, 2)");
        assert_eq!(code(&v), "wasm_error", "{v:?}");
    }
    let mut cut = add_wasm();
    cut.truncate(cut.len() - 3);
    assert_eq!(code(&run(cut, "r := wasm_call(\"p.wasm\", \"add\", 1, 2)")), "wasm_error");
    // 타입이 안 맞는 본문(f64.add 에 인자 하나)은 검증에서 거절된다.
    let bad_body = Wasm::default().func(&[F64], &[F64], "f", &[0x20, 0, 0xA0, 0x0B]).bytes();
    assert_eq!(code(&run(bad_body, "r := wasm_call(\"p.wasm\", \"f\", 1)")), "wasm_error");
}

#[test]
fn regression_host_read_error_is_the_regions_error() {
    let mut e = engine_with(Vec::new(), &[("r", "r := wasm_call(\"p.wasm\", \"add\", 1, 2)")]);
    let key = FileKey { kind: FileKind::Wasm, path: "p.wasm".into() };
    e.set_files(BTreeMap::from([(key, LoadedFile { value: Err(format!("플러그인 파일이 너무 큽니다({MAX_WASM_BYTES}바이트까지)")), fingerprint: 9 })]));
    e.recompute_all(&(), &UnitTable::builtin());
    assert_eq!(code(&e.results().regions["r"].value), "file_error");
}

#[test]
fn edge_oversize_file_is_rejected_even_if_the_host_let_it_through() {
    let mut big = add_wasm();
    big.resize(MAX_WASM_BYTES + 1, 0);
    assert_eq!(code(&run(big, "r := wasm_call(\"p.wasm\", \"add\", 1, 2)")), "wasm_limit");
}

#[test]
fn edge_modules_with_imports_or_start_function_are_rejected() {
    // 가져오기: (import "env" "f" (func)) 가 하나라도 있으면 거절한다.
    let mut imp = Wasm { types: vec![(vec![], vec![])], imports: vec![("env", "f", 0)], ..Wasm::default() };
    imp = imp.func(&[F64], &[F64], "id", &[0x20, 0, 0x0B]);
    let v = run(imp.bytes(), "r := wasm_call(\"p.wasm\", \"id\", 1)");
    assert_eq!(code(&v), "wasm_error");
    assert!(message(&v).contains("env.f"), "{}", message(&v));
    // start 함수: 만들 때 코드가 돌지 않게 거절한다(start 는 무한 반복 함수 하나).
    let mut start = Wasm { types: vec![(vec![], vec![])], ..Wasm::default() };
    start.funcs.push((0, vec![0x03, 0x40, 0x0C, 0x00, 0x0B, 0x0B]));
    start.start = Some(0);
    let start = start.func(&[F64], &[F64], "id", &[0x20, 0, 0x0B]);
    assert_eq!(code(&run(start.bytes(), "r := wasm_call(\"p.wasm\", \"id\", 1)")), "wasm_error");
}

/// (f64) → f64: 끝나지 않는 loop.
fn loop_wasm() -> Vec<u8> {
    Wasm::default().func(&[F64], &[F64], "spin", &[0x03, 0x40, 0x0C, 0x00, 0x0B, 0x20, 0, 0x0B]).bytes()
}

#[test]
fn edge_infinite_loop_ends_in_fuel_limit() {
    let started = Instant::now();
    let v = run(loop_wasm(), "r := wasm_call(\"p.wasm\", \"spin\", 1)");
    let took = started.elapsed();
    assert_eq!(code(&v), "wasm_limit", "{v:?}");
    assert!(message(&v).contains("연료"), "{}", message(&v));
    eprintln!("무한 반복이 연료 상한으로 끝나기까지 {took:?}");
    assert!(took < Duration::from_secs(30), "{took:?}");
}

/// 지정한 시간이 지나면 취소를 알리는 환경.
struct CancelAfter(Instant);

impl Environment for CancelAfter {
    fn cancelled(&self) -> bool {
        Instant::now() >= self.0
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

#[test]
fn edge_cancel_stops_a_running_plugin_between_fuel_slices() {
    let v = run_in(loop_wasm(), "r := wasm_call(\"p.wasm\", \"spin\", 1)", &CancelAfter(Instant::now() + Duration::from_millis(15)));
    assert_eq!(code(&v), "cancelled", "연료가 다 닳기 전에 취소로 끝나야 한다: {v:?}");
}

/// (f64 쪽 수) → f64: 메모리를 쪽 수만큼 키우고 이전 크기를 돌려준다. 메모리는 1쪽에서 시작.
fn grow_wasm(initial_pages: usize) -> Vec<u8> {
    let mut m = Wasm { memory_min: Some(initial_pages), ..Wasm::default() };
    m = m.func(&[F64], &[F64], "grow", &[0x20, 0, 0xAA, 0x40, 0x00, 0xB7, 0x0B]);
    m.bytes()
}

#[test]
fn edge_memory_growth_over_the_cap_is_an_error_value() {
    assert_eq!(number(&run(grow_wasm(1), "r := wasm_call(\"p.wasm\", \"grow\", 3)")), Some(1.0), "상한 안쪽은 키워 준다");
    let over = run(grow_wasm(1), "r := wasm_call(\"p.wasm\", \"grow\", 1000)");
    assert_eq!(code(&over), "wasm_limit", "{over:?}");
    assert!(message(&over).contains("메모리"), "{}", message(&over));
}

#[test]
fn edge_initial_memory_over_the_cap_is_an_error_value() {
    // 시작 100쪽(6.25 MiB)은 상한(16 MiB = 256쪽) 안쪽이라 만들어지고, 300쪽(18.75 MiB)은 상한을 넘어 만들지 않는다.
    assert_eq!(number(&run(grow_wasm(100), "r := wasm_call(\"p.wasm\", \"grow\", 0)")), Some(100.0));
    let v = run(grow_wasm(300), "r := wasm_call(\"p.wasm\", \"grow\", 0)");
    assert_eq!(code(&v), "wasm_error", "초기 크기가 상한을 넘으면 만들지 않는다: {v:?}");
}

#[test]
fn edge_deep_recursion_and_traps_are_error_values() {
    let rec = Wasm::default().func(&[F64], &[F64], "down", &[0x20, 0, 0x10, 0x00, 0x0B]).bytes();
    let v = run(rec, "r := wasm_call(\"p.wasm\", \"down\", 1)");
    assert_eq!(code(&v), "wasm_limit", "{v:?}");
    assert!(message(&v).contains("깊"), "{}", message(&v));
    let boom = Wasm::default().func(&[F64], &[F64], "boom", &[0x00, 0x0B]).bytes();
    let v = run(boom, "r := wasm_call(\"p.wasm\", \"boom\", 1)");
    assert_eq!(code(&v), "wasm_error", "unreachable 은 오류 값: {v:?}");
}

#[test]
fn edge_non_finite_result_is_an_error_value_not_a_number() {
    // 0 / 0 = NaN
    let nan = Wasm::default().func(&[], &[F64], "nan", &[0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0xA3, 0x0B]).bytes();
    let v = run(nan, "r := wasm_call(\"p.wasm\", \"nan\")");
    assert!(matches!(v, Value::Error { .. }), "{v:?}");
}

#[test]
fn regression_changed_plugin_bytes_recompute_only_regions_that_call_it() {
    let mut e = engine_with(add_wasm(), &[("r", "r := wasm_call(\"p.wasm\", \"add\", 1, 2)"), ("c", "c := 5")]);
    e.recompute_all(&(), &UnitTable::builtin());
    assert_eq!(number(&e.results().regions["r"].value), Some(3.0));
    let sub = Wasm::default().func(&[F64, F64], &[F64], "add", &[0x20, 0, 0x20, 1, 0xA1, 0x0B]).bytes();
    let key = FileKey { kind: FileKind::Wasm, path: "p.wasm".into() };
    let fp = fingerprint(&sub);
    assert!(e.set_files(BTreeMap::from([(key, LoadedFile { value: Ok(FileValue::Bytes(sub)), fingerprint: fp })])));
    e.calculate_now(&(), &UnitTable::builtin());
    assert_eq!(number(&e.results().regions["r"].value), Some(-1.0), "파일이 바뀌면 그 호출만 다시 계산된다");
    assert_eq!(e.last_dirty(), 1);
}

/// 번역 비용이 연료 조각(1,000,000)보다 큰 정상 함수: nop 150,000개 뒤 `f64.const 1`(첫 번역에 약 1,050,000 연료 — 검토 pad-uf2-1 재현 입력).
#[test]
fn regression_function_costing_more_than_one_slice_to_translate_still_runs() {
    let mut body = vec![0x01; 150_000];
    body.extend([0x44, 0, 0, 0, 0, 0, 0, 0xF0, 0x3F, 0x0B]);
    let big = Wasm::default().func(&[F64], &[F64], "big", &body).bytes();
    let v = run(big, "r := wasm_call(\"p.wasm\", \"big\", 0)");
    assert_eq!(number(&v), Some(1.0), "{v:?}");
}

/// 큰 함수 뒤에 끝나지 않는 loop 가 있어도 총량 상한과 취소는 그대로다.
#[test]
fn edge_big_function_then_infinite_loop_still_ends_in_limit_or_cancel() {
    let mut body = vec![0x01; 150_000];
    body.extend([0x03, 0x40, 0x0C, 0x00, 0x0B, 0x44, 0, 0, 0, 0, 0, 0, 0xF0, 0x3F, 0x0B]);
    let spin = Wasm::default().func(&[F64], &[F64], "big", &body).bytes();
    let call = "r := wasm_call(\"p.wasm\", \"big\", 0)";
    assert_eq!(code(&run(spin.clone(), call)), "wasm_limit");
    let v = run_in(spin, call, &CancelAfter(Instant::now() + Duration::from_millis(15)));
    assert_eq!(code(&v), "cancelled", "{v:?}");
}
