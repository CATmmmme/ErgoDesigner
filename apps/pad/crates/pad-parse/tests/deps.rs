//! 의존 추출 계약 — grammar.md §7(계획서 §3.1 "같은 추출 계약"). 구현과 다른 세션이 계약 문장에서 썼다.

use pad_parse::{Deps, Kind, Name, deps, parse};

/// 시험용 내장 단위 표: 사용자 정의가 없는 단위 이름(§7 넷째 줄).
fn builtin(n: &Name) -> bool {
    ["kN", "GPa", "m", "s", "kg", "N", "mm"].contains(&n.to_string().as_str())
}

fn names(v: &[Name]) -> Vec<String> {
    v.iter().map(|n| n.to_string()).collect()
}

fn d(src: &str) -> [Vec<String>; 5] {
    let ast = parse(src, Kind::Statement).unwrap_or_else(|e| panic!("{src}: {e}"));
    let Deps { defines, uses, calls, locals, clears } = deps(&ast, &builtin);
    [names(&defines), names(&uses), names(&calls), names(&locals), names(&clears)]
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn definition_and_uses() {
    let [def, uses, calls, loc, clr] = d("F := m_1*a");
    assert_eq!(def, s(&["F"]));
    assert_eq!(uses, s(&["m_1", "a"]));
    assert!(calls.is_empty() && loc.is_empty() && clr.is_empty());
}

#[test]
fn subscript_name_is_whole() {
    // `x_1` ≠ `x`(§7 첫 줄)
    let [_, uses, ..] = d("y := x_1 + x");
    assert_eq!(uses, s(&["x_1", "x"]));
}

#[test]
fn uses_deduplicated_in_first_order() {
    let [_, uses, ..] = d("y := b + a*b + a");
    assert_eq!(uses, s(&["b", "a"]));
}

#[test]
fn index_uses_both() {
    // `v[i]` 는 `v`·`i` 사용(§7 첫 줄)
    let [_, uses, ..] = d("y := v[i] + 1");
    assert_eq!(uses, s(&["v", "i"]));
}

#[test]
fn index_target_defines_array() {
    let [def, uses, ..] = d("x[i] := i^2");
    assert_eq!(def, s(&["x"]));
    assert_eq!(uses, s(&["i"]));
}

#[test]
fn range_definition_is_plain() {
    // 범위 정의 `i := 0..5` 도 보통 정의(§7 둘째 줄)
    let [def, uses, ..] = d("t := t0, t0 + dt..t1");
    assert_eq!(def, s(&["t"]));
    assert_eq!(uses, s(&["t0", "dt", "t1"]));
}

#[test]
fn global_definition() {
    let [def, uses, ..] = d("g ≡ 9.81*a");
    assert_eq!(def, s(&["g"]));
    assert_eq!(uses, s(&["a"]));
}

#[test]
fn eval_only_uses() {
    let [def, uses, ..] = d("a + b =");
    assert!(def.is_empty());
    assert_eq!(uses, s(&["a", "b"]));
}

#[test]
fn function_params_are_local() {
    // 함수 정의 `f(x) := …` 의 매개변수는 지역(§7 셋째 줄)
    let [def, uses, calls, loc, _] = d("f(x, y) := x*k + y");
    assert_eq!(def, s(&["f"]));
    assert_eq!(uses, s(&["k"]));
    assert!(calls.is_empty());
    assert_eq!(loc, s(&["x", "y"]));
}

#[test]
fn user_call_args_are_uses() {
    // 사용자 함수 호출은 인자 전부가 uses(§7 셋째 줄)
    let [_, uses, calls, ..] = d("y := g(a, b) + sin(c)");
    assert_eq!(calls, s(&["g", "sin"]));
    assert_eq!(uses, s(&["a", "b", "c"]));
}

#[test]
fn recursive_call() {
    let [def, _, calls, ..] = d("f(n) := n*f(n - 1)");
    assert_eq!(def, s(&["f"]));
    assert_eq!(calls, s(&["f"]));
}

#[test]
fn function_param_called_is_not_a_call() {
    let [_, uses, calls, loc, _] = d("g(f, x) := f(x) + h(x)");
    assert_eq!(calls, s(&["h"]));
    assert!(uses.is_empty(), "{uses:?}");
    assert_eq!(loc, s(&["f", "x"]));
}

#[test]
fn binder_variable_local_to_body() {
    // 둘째 인자는 본문 안에서만 지역, 경계는 바깥(§7 셋째 줄)
    let [_, uses, calls, loc, _] = d("y := sum(a[i]*i, i, 0, n)");
    assert_eq!(uses, s(&["a", "n"]));
    assert!(calls.is_empty());
    assert_eq!(loc, s(&["i"]));
}

#[test]
fn binder_bound_resolves_outside() {
    // `sum(i, i, 0, i)` 의 마지막 `i` 는 바깥(§7 셋째 줄)
    let [_, uses, _, loc, _] = d("y := sum(i, i, 0, i)");
    assert_eq!(uses, s(&["i"]));
    assert_eq!(loc, s(&["i"]));
}

#[test]
fn binder_without_bounds_and_nested() {
    let [_, uses, _, loc, _] = d("y := integral(sum(x*j, j), x) + x");
    assert_eq!(uses, s(&["x"]));
    assert_eq!(loc, s(&["x", "j"]));
}

#[test]
fn limit_point_resolves_outside() {
    let [_, uses, _, loc, _] = d("y := limit(sin(h)/h, h, h0)");
    assert_eq!(uses, s(&["h0"]));
    assert_eq!(loc, s(&["h"]));
}

#[test]
fn builtin_units_not_used() {
    // 단위 이름은 범위에 사용자 정의가 없으면 uses 에 넣지 않는다(§7 넷째 줄)
    let [_, uses, ..] = d("E := 200 GPa*k");
    assert_eq!(uses, s(&["k"]));
    let [_, uses, ..] = d("F to kN =");
    assert_eq!(uses, s(&["F"]));
    let [_, uses, ..] = d("x := 3 m/s = mm/s");
    assert!(uses.is_empty(), "{uses:?}");
}

#[test]
fn user_units_are_used() {
    // 사용자 정의 단위(내장 표에 없음)는 uses — 변환 꼬리·표시 단위 안이어도
    let [_, uses, ..] = d("F to N_per_mm2 =");
    assert_eq!(uses, s(&["F", "N_per_mm2"]));
    let [_, uses, ..] = d("p := q = N_per_mm2*kg");
    assert_eq!(uses, s(&["q", "N_per_mm2"]));
}

#[test]
fn unit_definition() {
    let [def, uses, ..] = d("unit N_per_mm2 := N/mm^2");
    assert_eq!(def, s(&["N_per_mm2"]));
    assert!(uses.is_empty(), "{uses:?}");
}

#[test]
fn clear_statement() {
    let [def, uses, _, _, clr] = d("clear(x)");
    assert!(def.is_empty() && uses.is_empty());
    assert_eq!(clr, s(&["x"]));
}

#[test]
fn matrix_and_strings() {
    let [_, uses, ..] = d("M := [a, \"b\"; c, 1]");
    assert_eq!(uses, s(&["a", "c"]));
}

#[test]
fn fragment_uses() {
    let ast = parse("a*b + f(c)", Kind::Fragment).unwrap();
    let r = deps(&ast, &builtin);
    assert_eq!(names(&r.uses), s(&["a", "b", "c"]));
    assert_eq!(names(&r.calls), s(&["f"]));
    assert!(r.defines.is_empty());
}
