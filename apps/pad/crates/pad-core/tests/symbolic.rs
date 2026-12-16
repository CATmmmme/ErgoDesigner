//! 기호 평가 연결 시험(W5-6 S6, design-plan 4절): `->` 영역 → 묶인 기호 엔진 → 결과 재파싱 → 수치 계산에 이어 쓰기.
//! 엔진은 가짜다(실제 SymPy 는 pad-app 시험이 돌린다). 정답은 손 계산: x²=a+1, a=3 이면 x=±2, 두 근의 곱 −4.
use pad_core::{
    Document, Environment, NO_ENGINE, Region, RegionBody, Section, SymbolicEngine, SymbolicReply, Validity, Value, evaluate_document,
};
use pad_parse::{Kind as PKind, Name, Source};
use pad_sym::{Answer, Dim, Kind, Query, Scope, TIMEOUT_NOTE, encode_expr};
use pad_units::UnitTable;
use std::sync::Mutex;

type Reply = Box<dyn Fn(&Query) -> Result<SymbolicReply, String> + Send + Sync>;

/// 가짜 엔진: 받은 요청을 적어 두고 `reply` 가 만든 답을 준다.
struct Fake {
    reply: Reply,
    seen: Mutex<Vec<Query>>,
    missing: Option<String>,
}

impl SymbolicEngine for Fake {
    fn available(&self) -> Result<(), String> {
        self.missing.clone().map_or(Ok(()), Err)
    }
    fn run(&self, q: &Query, scope: &Scope, _: &dyn Fn() -> bool) -> Result<SymbolicReply, String> {
        // 단위 있는 값이 실제 인코더를 통과하는지(차원 검사까지) 본다.
        encode_expr(&q.expr, scope).map_err(|e| format!("인코딩 실패: {e}"))?;
        self.seen.lock().map_err(|e| e.to_string())?.push(q.clone());
        (self.reply)(q)
    }
}

struct Env(Option<Fake>);
impl Environment for Env {
    fn symbolic(&self) -> Option<&dyn SymbolicEngine> {
        self.0.as_ref().map(|f| f as &dyn SymbolicEngine)
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

fn expr(src: &str) -> pad_parse::Expr {
    match pad_parse::parse(src, PKind::Fragment) {
        Ok(Source::Fragment(e)) => e,
        other => panic!("{src}: {other:?}"),
    }
}

fn answer(kind: Kind, e: Option<&str>) -> Answer {
    Answer { kind, value: None, expr: e.map(expr), dim: Dim::default(), note: None, latex: None, cached: false }
}

fn ok(a: Answer) -> Result<SymbolicReply, String> {
    Ok(SymbolicReply { answer: a, stale: false })
}

fn fake(reply: Reply) -> Env {
    Env(Some(Fake { reply, seen: Mutex::new(Vec::new()), missing: None }))
}

fn document(sources: &[(&str, &str)]) -> Document {
    let regions = sources
        .iter()
        .map(|(id, src)| Region { id: (*id).into(), body: RegionBody::Math { source: (*src).into() }, ..Region::default() })
        .collect();
    Document { sections: vec![Section { id: "s".into(), regions, ..Section::default() }], ..Document::default() }
}

fn value_of(env: &Env, sources: &[(&str, &str)], id: &str) -> Value {
    let results = evaluate_document(&document(sources), env, &UnitTable::builtin()).regions;
    results.get(id).map(|e| e.value.clone()).unwrap_or_else(|| panic!("{id} 결과 없음: {results:?}"))
}

fn text(q: &Query) -> String {
    pad_parse::print(&Source::Fragment(q.expr.clone()))
}

#[test]
fn golden_solutions_continue_into_numeric_calc() {
    // x² = a+1, a := 3 → x = ±2 (손 계산). 해 목록은 열 벡터로 돌아와 수치 계산에 이어진다: 곱 = −4.
    let env = fake(Box::new(|q| {
        assert_eq!(q.op, "solve");
        ok(answer(Kind::Solutions, Some("[-2; 2]")))
    }));
    let doc = [("r1", "a := 3"), ("r2", "s := x^2 == a + 1 -> solve, x"), ("r3", "p := s[0] * s[1]")];
    let p = value_of(&env, &doc, "r3");
    assert!(matches!(p, Value::Quantity { v, .. } if (v + 4.0).abs() < 1e-12), "{p:?}");
    let seen = env.0.as_ref().map(|f| f.seen.lock().map(|g| g.clone()).unwrap_or_default()).unwrap_or_default();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].vars, ["x"], "키워드 뒤 낱말 x 는 변수");
    assert!(!text(&seen[0]).contains('a'), "정의된 a 는 값으로 바뀌어 간다: {}", text(&seen[0]));
}

#[test]
fn regression_defined_unit_value_reaches_encoder_with_dimension() {
    // L := 2 m → 보낸 식이 길이 차원으로 인코딩된다(가짜 엔진이 encode_expr 로 검사). 결과 차원 L 이 값에 붙는다.
    let env = fake(Box::new(|_| {
        let mut a = answer(Kind::Expr, Some("3"));
        a.dim = Dim::base(pad_units::Axis::Length);
        ok(a)
    }));
    let v = value_of(&env, &[("r1", "L := 2 m"), ("r2", "k := L + 1 m -> simplify")], "r2");
    match v {
        Value::Quantity { v, meta, validity: Validity::Complete } => {
            assert_eq!(v, 3.0);
            assert_eq!(meta.dim, Dim::base(pad_units::Axis::Length));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn regression_keyword_chain_feeds_previous_result() {
    let env = fake(Box::new(|q| match q.op.as_str() {
        "expand" => ok(answer(Kind::Expr, Some("x^2 + 2*x + 1"))),
        _ => ok(answer(Kind::Expr, Some("x^2 + 2*x + 1"))),
    }));
    let v = value_of(&env, &[("r1", "(x + 1)^2 -> expand, collect, x")], "r1");
    assert!(matches!(&v, Value::Record { fields, .. } if fields.contains_key("symbolic")), "{v:?}");
    let seen = env.0.as_ref().map(|f| f.seen.lock().map(|g| g.clone()).unwrap_or_default()).unwrap_or_default();
    assert_eq!(seen.iter().map(|q| q.op.as_str()).collect::<Vec<_>>(), ["expand", "collect"]);
    assert_eq!(text(&seen[1]), "x^2 + 2*x + 1", "둘째 단계는 앞 결과를 입력으로");
    assert_eq!(seen[1].vars, ["x"]);
}

#[test]
fn edge_free_symbols_stay_symbolic_record() {
    let env = fake(Box::new(|_| ok(answer(Kind::Expr, Some("x^3 + 3*x^2 + 3*x + 1")))));
    match value_of(&env, &[("r1", "(x + 1)^3 -> expand")], "r1") {
        Value::Record { fields, validity } => {
            assert_eq!(validity, Validity::Complete);
            assert_eq!(fields.get("text"), Some(&Value::Str("x^3 + 3*x^2 + 3*x + 1".into())));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn regression_timeout_shows_guidance_text() {
    let env = fake(Box::new(|_| ok(answer(Kind::Timeout, None))));
    match value_of(&env, &[("r1", "x -> simplify")], "r1") {
        Value::Error { code, msg, .. } => {
            assert_eq!(code, "timeout");
            assert_eq!(msg, TIMEOUT_NOTE);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn regression_stale_reply_dims_and_blocks_downstream() {
    let env = fake(Box::new(|_| Ok(SymbolicReply { answer: answer(Kind::Solutions, Some("[-2; 2]")), stale: true })));
    let doc = [("r1", "s := x^2 == 4 -> solve, x"), ("r2", "u := s[0] + 1")];
    assert!(matches!(value_of(&env, &doc, "r1"), Value::Matrix { validity: Validity::Stale, .. }));
    // 검증 전 값은 다음 계산에 쓰이지 않는다(incomplete_input).
    assert!(matches!(value_of(&env, &doc, "r2"), Value::Error { ref code, .. } if code == "incomplete_input"));
}

#[test]
fn edge_missing_engine_is_unsupported_with_guidance() {
    for env in [
        Env(None),
        Env(Some(Fake { reply: Box::new(|_| ok(answer(Kind::Expr, None))), seen: Mutex::new(Vec::new()), missing: Some(NO_ENGINE.into()) })),
    ] {
        match value_of(&env, &[("r1", "x -> simplify")], "r1") {
            Value::Error { code, msg, .. } => {
                assert_eq!(code, "unsupported");
                assert_eq!(msg, NO_ENGINE);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn edge_dimension_error_and_unusable_defined_value() {
    let env = fake(Box::new(|_| ok(answer(Kind::Expr, Some("1")))));
    // 차원이 안 맞는 합은 엔진에 가기 전에(가짜 엔진의 인코더 단계에서) 막힌다.
    assert!(matches!(value_of(&env, &[("r1", "1 m + 1 s -> simplify")], "r1"), Value::Error { .. }));
    // 행렬 같은 값은 기호 식에 넣을 수 없다.
    let v = value_of(&env, &[("r1", "M := [1, 2; 3, 4]"), ("r2", "M + 1 -> simplify")], "r2");
    assert!(matches!(v, Value::Error { ref code, .. } if code == "type_error"), "{v:?}");
}

#[test]
fn regression_stale_non_numeric_value_keeps_stale_mark() {
    // 검증 전(stale) 불리언 결과가 확정값 Bool 로 새던 결함(Codex pad-s6 1 ③): 유효성을 못 싣는 값은 레코드로 감싸 stale 을 남긴다.
    let env = fake(Box::new(|_| Ok(SymbolicReply { answer: answer(Kind::Expr, Some("1 < 2")), stale: true })));
    let doc = [("r1", "b := x -> simplify"), ("r2", "u := b + 1")];
    let v = value_of(&env, &doc, "r1");
    assert_eq!(v.validity(), Validity::Stale, "{v:?}");
    assert!(!matches!(v, Value::Bool(_)), "{v:?}");
    assert!(matches!(value_of(&env, &doc, "r2"), Value::Error { ref code, .. } if code == "incomplete_input"));
}
