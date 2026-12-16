//! W5-1 P3-R1 시험: program 영역 평가(지역 정의·분기·반복·try·재귀·return·취소·깊이 상한). 문법은 pad-parse 의 grammar.md §13.
use pad_core::regions::program::{HOST_PREFIX, MAX_PROGRAM_DEPTH, call, evaluate_program};
use pad_core::{Environment, Function, RawSpec, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use std::time::{Duration, Instant};

/// 바깥 환경: 이름 `k`=3 만 있고, `deadline` 이 지나면 취소(기존 취소 토큰 자리).
struct Env {
    deadline: Option<Instant>,
}

impl Environment for Env {
    fn lookup(&self, name: &Name) -> Option<Value> {
        (name.to_string() == "k").then(|| Value::number(3.0))
    }

    fn cancelled(&self) -> bool {
        self.deadline.is_some_and(|d| Instant::now() >= d)
    }
}

const PLAIN: Env = Env { deadline: None };

fn spec(source: &str, name: Option<&str>) -> RawSpec {
    let mut fields = vec![("source".to_owned(), serde_json::to_string(source).unwrap())];
    fields.extend(name.map(|n| ("name".to_owned(), serde_json::to_string(n).unwrap())));
    RawSpec { fields }
}

fn run(source: &str) -> Value {
    evaluate_program(&spec(source, None), &PLAIN, &UnitTable::builtin()).value
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Quantity { v, .. } => *v,
        other => panic!("수가 아님: {other:?}"),
    }
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님: {other:?}"),
    }
}

fn call_f(source: &str, head: &str, args: &[f64]) -> Value {
    let args: Vec<_> = args.iter().map(|&a| Value::number(a)).collect();
    call(&spec(source, Some(head)), &args, &PLAIN, &UnitTable::builtin())
}

#[test]
fn regression_branches_pick_first_true_then_otherwise() {
    let src = |x: i32| format!("x ← {x}\nif x < 0\n  return 1\nelse if x < 10\n  return 2\notherwise\n  return 3\nend");
    assert_eq!([-5, 5, 50].map(|x| num(&run(&src(x)))), [1.0, 2.0, 3.0]);
    // 맞는 갈래가 없고 otherwise 도 없으면 아무것도 안 하고 지나간다 → 마지막 지역 정의 값
    assert_eq!(num(&run("x ← 4\nif x > 10\n  x ← 0\nend")), 4.0);
}

#[test]
fn regression_for_while_break_continue() {
    let looped = "s ← 0\nfor i in 1..10\n  if i == 3\n    continue\n  end\n  if i > 8\n    break\n  end\n  s ← s + i\nend\ns";
    assert_eq!(num(&run(looped)), 33.0); // 1+2+4+5+6+7+8
    assert_eq!(num(&run("n ← 0\nwhile n < 7\n  n ← n + 2\nend\nn")), 8.0);
    // 범위 간격·벡터 원소 반복, 반복 변수는 끝난 뒤에도 남는다
    assert_eq!(num(&run("s ← 0\nfor i in 0, 5..20\n  s ← s + i\nend\ns")), 50.0);
    assert_eq!(num(&run("s ← 0\nfor e in [4, 5, 6]\n  s ← s + e\nend\ns + e")), 21.0);
}

#[test]
fn regression_return_ends_nested_blocks_and_bare_return_gives_last_value() {
    let src = "for i in 0..9\n  while 1 == 1\n    if i == 4\n      return i * 10\n    end\n    break\n  end\nend\n99";
    assert_eq!(num(&run(src)), 40.0);
    assert_eq!(num(&run("a ← 6\nreturn\na ← 7")), 6.0);
    assert_eq!(code(&run("if 1 > 2\n  a ← 1\nend")), "empty_program");
}

#[test]
fn regression_try_catches_errors_and_runs_on_error() {
    assert_eq!(num(&run("r ← 0\ntry\n  r ← 1 / 0\n  r ← 5\non error\n  r ← -1\nend\nr")), -1.0);
    assert_eq!(num(&run("try\n  r ← 2\non error\n  r ← -1\nend\nr")), 2.0);
    // try 없이는 오류 값이 프로그램의 값
    assert!(run("r ← 1 / 0\nr ← 5").is_error());
    // 조건의 오류도 잡힌다
    assert_eq!(num(&run("try\n  if 1 / 0 > 1\n    return 1\n  end\non error\n  return 2\nend")), 2.0);
}

#[test]
fn regression_locals_shadow_outer_and_do_not_leak() {
    assert_eq!(num(&run("k + 1")), 4.0); // 바깥 k=3 읽기
    assert_eq!(num(&run("k ← 10\nk + 1")), 11.0); // 지역이 가림
    let f = call_f("k ← 100\nreturn x + k", "f(x)", &[1.0]);
    assert_eq!(num(&f), 101.0);
    assert_eq!(num(&call_f("return x + k", "f(x)", &[1.0])), 4.0); // 앞 호출의 지역이 새지 않음
    assert_eq!(code(&call_f("x", "f(x)", &[1.0, 2.0])), "arity_error");
    assert_eq!(code(&call_f("x", "f(x, x)", &[1.0, 2.0])), "invalid_function");
}

#[test]
fn regression_element_assignment_changes_existing_slot_only() {
    assert_eq!(num(&run("v ← [1, 2, 3]\nv[1] ← 9\nv[0] + v[1] + v[2]")), 13.0);
    assert_eq!(num(&run("M ← [1, 2; 3, 4]\nM[1, 0] ← 30\nM[1, 0] + M[0, 1]")), 32.0);
    assert_eq!(code(&run("v ← [1, 2, 3]\nv[3] ← 9")), "index_error");
    assert_eq!(code(&run("x ← 1\nx[0] ← 9")), "type_error");
    assert_eq!(code(&run("v ← [1, 2, 3]\nv[0] ← 1 m")), "unit_mismatch");
}

#[test]
fn regression_recursion_by_name() {
    let fact = "if n <= 1\n  return 1\nend\nreturn n * fact(n - 1)";
    assert_eq!(num(&call_f(fact, "fact(n)", &[10.0])), 3_628_800.0);
    let fib = "if n < 2\n  return n\nend\nreturn fib(n - 1) + fib(n - 2)";
    assert_eq!(num(&call_f(fib, "fib(n)", &[15.0])), 610.0);
    // 머리가 함수면 영역 값은 함수 값(부르는 길은 host_call)
    let e = evaluate_program(&spec(fact, Some("fact(n)")), &PLAIN, &UnitTable::builtin());
    assert_eq!(e.value, Value::Function(Function::Builtin(format!("{HOST_PREFIX}fact"))));
    // 식 안 지연 평가 if 와도 섞인다
    let mixed = "return if(n <= 1, 1, n * g(n - 1))";
    assert_eq!(num(&call_f(mixed, "g(n)", &[6.0])), 720.0);
}

#[test]
fn edge_recursion_depth_cap_is_an_error_value_and_recovers() {
    // 호출 하나가 Rust 스택을 쓰므로 앱처럼 64 MiB 스레드에서 돌린다.
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let endless = "return f(n + 1)";
            let deep = call_f(endless, "f(n)", &[0.0]);
            assert_eq!(code(&deep), "call_depth");
            // 한계 바로 아래까지는 된다
            let down = "if n <= 0\n  return 0\nend\nreturn 1 + d(n - 1)";
            assert_eq!(num(&call_f(down, "d(n)", &[(MAX_PROGRAM_DEPTH - 2) as f64])), (MAX_PROGRAM_DEPTH - 2) as f64);
            // 깊이 계수가 되돌아와 다음 호출은 정상
            assert_eq!(num(&call_f("return n", "h(n)", &[1.0])), 1.0);
            // try 가 깊이 오류를 잡아도 프로그램은 끝난다
            assert_eq!(num(&call_f("try\n  return f(n + 1)\non error\n  return -1\nend", "f(n)", &[0.0])), -1.0);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn regression_cancel_stops_endless_loop_and_try_cannot_catch_it() {
    let units = UnitTable::builtin();
    for src in ["while 1 == 1\nend", "for i in 0..1e15\nend", "try\n  while 1 == 1\n  end\non error\n  return 7\nend"] {
        let env = Env { deadline: Some(Instant::now() + Duration::from_millis(30)) };
        let start = Instant::now();
        let v = evaluate_program(&spec(src, None), &env, &units).value;
        assert_eq!(code(&v), "cancelled", "{src}");
        assert!(start.elapsed() < Duration::from_secs(5), "{src}: 취소가 늦음 {:?}", start.elapsed());
    }
    // 이미 취소된 채로 들어오면 한 줄도 돌리지 않는다
    let env = Env { deadline: Some(Instant::now()) };
    assert_eq!(code(&evaluate_program(&spec("1", None), &env, &units).value), "cancelled");
}

#[test]
fn edge_bad_spec_is_an_error_value_not_a_panic() {
    let units = UnitTable::builtin();
    let eval = |s: RawSpec| evaluate_program(&s, &PLAIN, &units).value;
    assert_eq!(code(&eval(RawSpec::default())), "unsupported");
    assert_eq!(code(&eval(spec("else\nend", None))), "parse_error");
    assert_eq!(code(&eval(spec("1", Some("f(")))), "parse_error");
    assert_eq!(code(&call(&spec("1", Some("y")), &[], &PLAIN, &units)), "type_error");
    // 오류 값 인수는 그대로 되돌려 준다(내장 함수와 같은 규칙)
    let e = Value::Error { code: "boom".into(), msg: String::new(), origin: None };
    assert_eq!(code(&call(&spec("return x", Some("f(x)")), &[e], &PLAIN, &units)), "boom");
}
