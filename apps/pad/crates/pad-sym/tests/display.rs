//! 기호 결과·문장 조판(W6-9 P4-S7) 시험. 보조(SymPy)·파이썬 없이 s-식과 패드 글만으로 돈다 — 입력 s-식은 정의서(docs/symbolic-keywords.md)의
//! 예제 결과와 `py/sym_ast.py` `to_sexpr` 가 내는 모양을 손으로 옮긴 것이다. 정답 LaTeX 는 손으로 쓴 것(구현 출력 복사 아님).
use pad_parse::{Kind as PKind, Source, parse, print};
use pad_sym::{Dim, result_latex, statement_view};
use pad_units::{Axis, UnitTable};
use serde_json::{Value, json};

fn dim(axes: &[(Axis, i32)]) -> Dim {
    axes.iter().fold(Dim::default(), |acc, (a, n)| {
        let mut d = Dim::base(*a);
        let one = d.clone();
        for _ in 1..n.unsigned_abs() {
            d = d.checked_mul(&one).unwrap_or_default();
        }
        let d = if *n < 0 { Dim::default().checked_div(&d).unwrap_or_default() } else { d };
        acc.checked_mul(&d).unwrap_or_default()
    })
}

fn show(v: &Value) -> String {
    result_latex(v, &Dim::default()).unwrap_or_else(|e| panic!("{v}: {e}"))
}

fn sym(n: &str) -> Value {
    json!(["Sym", n])
}

fn num(n: &str) -> Value {
    json!(["Num", n])
}

fn neg(v: Value) -> Value {
    json!(["Mul", num("-1"), v])
}

// ---- 골든: 정의서 예제 결과 -------------------------------------------------------------------------------------------

#[test]
fn golden_p4_ode_example_generated_constant_and_equation() {
    // docs/symbolic-keywords.md 4.2: `y'(x)+y(x)=x -> solve, y` → `y(x)=x−1+_z1·e^(−x)`. 같은 식, 수는 뒤로(조판 규칙)라 `x+_z1·e^(−x)−1`.
    let y = json!(["Fn", "y", sym("x")]);
    let rhs = json!(["Add", sym("x"), num("-1"), ["Mul", sym("_z1"), ["exp", neg(sym("x"))]]]);
    assert_eq!(show(&json!(["Equal", y, rhs])), r"y\left(x\right)=x+{\_z}_{1} e^{-x}-1");
}

#[test]
fn golden_p4_ode_example_with_initial_condition() {
    // 같은 절: `y'(x)+y(x)=x, y(0)=2 -> solve, y` → `y(x)=x−1+3e^(−x)`.
    let y = json!(["Fn", "y", sym("x")]);
    let rhs = json!(["Add", sym("x"), num("-1"), ["Mul", num("3"), ["exp", neg(sym("x"))]]]);
    assert_eq!(show(&json!(["Equal", y, rhs])), r"y\left(x\right)=x+3 e^{-x}-1");
}

#[test]
fn golden_p4_laplace_examples() {
    // 5.2: `e^t -> laplace` → `1/(s−1)`, `t -> laplace` → `1/s^2`.
    let s_minus_1 = json!(["Add", sym("s"), num("-1")]);
    assert_eq!(show(&json!(["Pow", s_minus_1, num("-1")])), r"\frac{1}{s-1}");
    assert_eq!(show(&json!(["Pow", sym("s"), num("-2")])), r"\frac{1}{s^{2}}");
    // 5.2: `1/(s−1) -> invlaplace` → `e^t`.
    assert_eq!(show(&json!(["exp", sym("t")])), "e^{t}");
}

#[test]
fn golden_p4_heaviside_and_dirac_use_phi_and_delta() {
    // 7절: 디랙 델타 δ, 헤비사이드 Φ(SymPy 기본 표기 θ 가 아니다). 시간 이동은 `t−2` 가 그대로 인수에 든다.
    let shifted = json!(["Add", sym("t"), num("-2")]);
    assert_eq!(show(&json!(["Heaviside", shifted.clone()])), r"\Phi\left(t-2\right)");
    assert_eq!(show(&json!(["DiracDelta", shifted.clone()])), r"\delta\left(t-2\right)");
    // 라플라스 역변환 꼴: Φ(t−2)·e^(−3(t−2)) — 곱에서 함수가 낱개로 이어진다.
    let tail = json!(["exp", ["Mul", num("-3"), shifted.clone()]]);
    assert_eq!(show(&json!(["Mul", ["Heaviside", shifted], tail])), r"\Phi\left(t-2\right) e^{-3 \left(t-2\right)}");
}

#[test]
fn golden_p4_piecewise_cases() {
    // sym_ast: Piecewise 의 인수는 ["Case", 식, 조건]. 마지막 조건이 true 이면 '그 밖'.
    let f = json!([
        "Piecewise",
        ["Case", sym("x"), ["Ge", sym("x"), num("0")]],
        ["Case", neg(sym("x")), json!(["Const", "true"])]
    ]);
    assert_eq!(show(&f), r"\begin{cases}x&\text{if }x\ge 0\\-x&\text{otherwise}\end{cases}");
}

#[test]
fn golden_p4_solutions_list_and_decomp() {
    // 4.2: `x^2=4 -> solve, x` → `[−2; 2]`(열 벡터). generated: `x^5−x+1=0` 의 해 `_z1` 과 정의 `_z1 = RootOf(x^5−x+1, 1)`.
    assert_eq!(show(&json!(["List", num("-2"), num("2")])), r"\begin{bmatrix}-2\\2\end{bmatrix}");
    let poly = json!(["Add", ["Pow", sym("x"), num("5")], neg(sym("x")), num("1")]);
    let d = json!(["Decomp", sym("_z1"), [["Def", "_z1", ["RootOf", poly, num("0")]]]]);
    assert_eq!(show(&d), r"{\_z}_{1},\quad {\_z}_{1}=\operatorname{RootOf}\left(x^{5}-x+1,\,0\right)");
}

// ---- 단위: 곧은체 ------------------------------------------------------------------------------------------------------

#[test]
fn golden_p8_unit_example_from_symbolic_keywords_section_8() {
    // 8절: `(3 m)(4 m) -> simplify` → 계수 12, 차원 L² ⇒ `12 m²`. 단위는 곧은체 `\mathrm`, 이탤릭 변수와 갈린다.
    let l2 = dim(&[(Axis::Length, 2)]);
    assert_eq!(result_latex(&num("12"), &l2).as_deref(), Ok(r"12\,\mathrm{m^{2}}"));
    // 8절 예제 2: `d/dt(a t²/2)` → `a·t`, 단위 m/s. 변수 a·t 는 이탤릭 그대로, 단위만 곧은체.
    let speed = dim(&[(Axis::Length, 1), (Axis::Time, -1)]);
    assert_eq!(result_latex(&json!(["Mul", sym("a"), sym("t")]), &speed).as_deref(), Ok(r"a t\,\mathrm{m\cdot s^{-1}}"));
}

#[test]
fn regression_unit_goes_on_each_solution_and_the_right_side() {
    let len = dim(&[(Axis::Length, 1)]);
    assert_eq!(
        result_latex(&json!(["List", num("-2"), num("2")]), &len).as_deref(),
        Ok(r"\begin{bmatrix}-2\,\mathrm{m}\\2\,\mathrm{m}\end{bmatrix}")
    );
    assert_eq!(result_latex(&json!(["Equal", sym("x"), num("2")]), &len).as_deref(), Ok(r"x=2\,\mathrm{m}"));
    // 합은 괄호로 묶어 단위가 항 하나에만 붙은 것처럼 읽히지 않게 한다.
    assert_eq!(result_latex(&json!(["Add", sym("x"), num("1")]), &len).as_deref(), Ok(r"\left(x+1\right)\,\mathrm{m}"));
    // 조건부는 식마다.
    let pw = json!(["Piecewise", ["Case", num("1"), ["Lt", sym("t"), num("0")]], ["Case", num("2"), ["Const", "true"]]]);
    assert_eq!(
        result_latex(&pw, &len).as_deref(),
        Ok(r"\begin{cases}1\,\mathrm{m}&\text{if }t<0\\2\,\mathrm{m}&\text{otherwise}\end{cases}")
    );
}

#[test]
fn regression_unit_axes_and_fractional_exponent() {
    // 힘: kg·m·s⁻². 분수 지수(√ 결과)는 `^{1/2}`. 모든 축이 0 이면 단위를 붙이지 않는다.
    let force = dim(&[(Axis::Mass, 1), (Axis::Length, 1), (Axis::Time, -2)]);
    assert_eq!(result_latex(&num("5"), &force).as_deref(), Ok(r"5\,\mathrm{m\cdot kg\cdot s^{-2}}"));
    assert_eq!(result_latex(&num("5"), &Dim::default()).as_deref(), Ok("5"));
    let half = Dim::base(Axis::Length).checked_pow(pad_units::exponent(1, 2).unwrap_or_default()).unwrap_or_default();
    assert_eq!(result_latex(&num("5"), &half).as_deref(), Ok(r"5\,\mathrm{m^{1/2}}"));
}

// ---- 경계: SymPy 가 주는 모양 -----------------------------------------------------------------------------------------

#[test]
fn edge_signs_fractions_and_powers() {
    // 계수 −1 은 부호만, 유리수 계수는 분수, 음수 항은 `-`. 제곱근·분수 지수.
    assert_eq!(show(&json!(["Add", ["Mul", num("-1"), sym("x")], num("3")])), "-x+3");
    assert_eq!(show(&json!(["Mul", ["Rat", "1", "2"], sym("a"), ["Pow", sym("t"), num("2")]])), r"\frac{a t^{2}}{2}");
    assert_eq!(show(&json!(["Mul", ["Rat", "-3", "4"], sym("x")])), r"-\frac{3 x}{4}");
    assert_eq!(show(&json!(["Pow", sym("x"), ["Rat", "1", "2"]])), r"\sqrt{x}");
    assert_eq!(show(&json!(["Pow", ["Add", sym("a"), sym("b")], num("2")])), r"\left(a+b\right)^{2}");
    assert_eq!(show(&json!(["Mul", sym("a"), ["Pow", sym("b"), num("-1")]])), r"\frac{a}{b}");
    assert_eq!(show(&json!(["Mul", num("2"), num("3")])), r"2\cdot 3");
    // 수 철자: 큰 정수는 그대로, 지수 표기는 곱 꼴.
    assert_eq!(show(&json!(["Num", "123456789012345678901"])), "123456789012345678901");
    assert_eq!(show(&json!(["Dec", "1.5e-3", "20"])), r"1.5\times 10^{-3}");
}

#[test]
fn edge_arbitrary_constants_and_integer_parameters() {
    // 임의 상수 C1(SymPy 기본)과 생성 변수 _z2·정수 매개 _n1 은 첨자로. 사용자 이름은 패드 문법 이름대로(그리스 문자·아래 첨자 유지).
    assert_eq!(show(&sym("C1")), "C_{1}");
    assert_eq!(show(&sym("_z2")), r"{\_z}_{2}");
    assert_eq!(show(&json!(["Family", ["Mul", num("2"), ["Const", "pi"], ["Const", "I"], sym("_n1")], "_n1", "Z"])), r"2 \pi i {\_n}_{1},\ {\_n}_{1}\in\mathbb{Z}");
    assert_eq!(show(&sym("x_1")), "x_{1}");
}

#[test]
fn edge_derivative_subs_integral_limit() {
    let y = json!(["Fn", "y", sym("x")]);
    assert_eq!(show(&json!(["Derivative", y.clone(), sym("x")])), r"\frac{d}{dx}y\left(x\right)");
    assert_eq!(show(&json!(["Derivative", y.clone(), sym("x"), num("2")])), r"\frac{d^{2}}{dx^{2}}y\left(x\right)");
    // 초기 조건 y'(0): Subs(Derivative(y(x), x), x, 0).
    let d = json!(["Derivative", y, sym("x")]);
    assert_eq!(show(&json!(["Subs", d, ["List", sym("x")], ["List", num("0")]])), r"\left.\frac{d}{dx}y\left(x\right)\right|_{x=0}");
    assert_eq!(
        show(&json!(["Integral", ["exp", neg(sym("x"))], ["List", sym("x"), num("0"), ["Const", "oo"]]])),
        r"\int_{0}^{\infty}e^{-x}\,dx"
    );
    assert_eq!(show(&json!(["Limit", ["Mul", sym("x"), ["Pow", sym("x"), num("-1")]], sym("x"), num("0"), ["Dir", "+"]])), r"\lim_{x\to 0^{+}}\frac{x}{x}");
}

#[test]
fn edge_sets_and_logic_and_special_functions() {
    assert_eq!(show(&json!(["Interval", num("0"), ["Const", "oo"], ["Const", "false"], ["Const", "true"]])), r"\left[0,\,\infty\right)");
    assert_eq!(show(&json!(["Union", ["FiniteSet", num("1")], ["FiniteSet", num("2"), num("3")]])), r"\left\{1\right\}\cup \left\{2,\,3\right\}");
    assert_eq!(show(&json!(["log", sym("x")])), r"\ln\left(x\right)");
    assert_eq!(show(&json!(["log", sym("x"), num("2")])), r"\log_{2}\left(x\right)");
    assert_eq!(show(&json!(["asin", sym("x")])), r"\arcsin\left(x\right)");
    assert_eq!(show(&json!(["gamma", sym("n")])), r"\Gamma\left(n\right)");
    assert_eq!(show(&json!(["Const", "zoo"])), r"\tilde{\infty}");
    assert_eq!(show(&json!(["Equal", sym("x"), ["Const", "pi"]])), r"x=\pi");
}

#[test]
fn edge_bad_nodes_are_errors_not_panics() {
    let none = Dim::default();
    for bad in [json!("x"), json!([]), json!(["Num"]), json!(["Add", 1]), json!(["NoSuchHead", 1]), json!(["Case", 1]), json!(["Piecewise", ["Num", "1"]]), json!(["Const", "bogus"])] {
        assert!(result_latex(&bad, &none).is_err(), "{bad}");
    }
    // 깊이 상한(64) 넘는 겹은 스택 대신 오류.
    let mut deep = sym("x");
    for _ in 0..300 {
        deep = json!(["Abs", deep]);
    }
    assert!(result_latex(&deep, &none).is_err());
}

#[test]
fn regression_display_never_touches_the_value() {
    // 표시 함수는 읽기만 한다 — 같은 값을 두 번 조판해도 s-식도 결과도 같다(저장·계산 불변).
    let v = json!(["Equal", ["Fn", "y", sym("x")], ["Add", sym("x"), num("-1")]]);
    let before = v.clone();
    let a = result_latex(&v, &dim(&[(Axis::Length, 1)]));
    assert_eq!(v, before);
    assert_eq!(a, result_latex(&v, &dim(&[(Axis::Length, 1)])));
    // 수치로 다시 읽는 길(decode_expr)도 조판 전후 같다.
    let plain = json!(["Add", sym("x"), num("-1")]);
    let r1 = pad_sym::decode_expr(&plain).map(|e| print(&Source::Fragment(e)));
    let _ = show(&plain);
    assert_eq!(r1, pad_sym::decode_expr(&plain).map(|e| print(&Source::Fragment(e))));
}

// ---- 키워드 숨김 --------------------------------------------------------------------------------------------------------

fn view(src: &str, hide: bool) -> pad_sym::StatementView {
    let units = UnitTable::builtin();
    statement_view(src, hide, &|n| units.is_unit(n)).unwrap_or_else(|e| panic!("{src}: {e}"))
}

#[test]
fn golden_p10_hidden_keyword_is_not_drawn_but_stays_in_the_reading_name() {
    // 10절 시험: `keywords:false` 영역의 낭독 이름에 `solve` 가 있고, 그려진 글자에는 없다. 화살표는 작게.
    let on = view("x^2 - 4 -> solve, x", false);
    assert!(on.latex.contains("solve"), "{}", on.latex);
    let off = view("x^2 - 4 -> solve, x", true);
    assert!(!off.latex.contains("solve"), "{}", off.latex);
    assert!(off.latex.contains(r"\scriptstyle\to"), "{}", off.latex);
    assert!(off.latex.starts_with("x^{2}"), "{}", off.latex);
    assert!(off.label.contains("solve"), "{}", off.label);
    // 낭독 이름은 숨김과 무관하게 같은 정본 글이다.
    assert_eq!(on.label, off.label);
}

#[test]
fn regression_hide_keeps_source_text_and_target() {
    // 원문은 읽기만 한다: 정본 글 == 파서→print. 대입 대상은 접지 않는다.
    let src = "f := x^2 - 4 -> solve, x, real";
    let Ok(Source::Statement(s)) = parse(src, PKind::Statement) else { panic!("parse") };
    let canon = print(&Source::Statement(s));
    let v = view(src, true);
    assert_eq!(v.label, canon);
    assert!(v.label.contains("solve") && v.label.contains("real"));
    assert!(!v.latex.contains("solve") && !v.latex.contains("real"), "{}", v.latex);
    assert!(v.latex.starts_with('f'), "{}", v.latex);
}

#[test]
fn edge_hide_only_affects_symbolic_statements_with_a_keyword() {
    // 키워드 없는 `->`(simplify)·일반 평가·정의는 그대로. 안 읽히는 글은 오류(호출자가 원래 LaTeX 로 돌아감).
    for src in ["x + 1 ->", "a := 3", "1 + 2 ="] {
        assert_eq!(view(src, true), view(src, false), "{src}");
    }
    let units = UnitTable::builtin();
    assert!(statement_view("x + * 2 -> solve", true, &|n| units.is_unit(n)).is_err());
}

#[test]
fn regression_ode_result_as_sympy_gives_it() {
    // 실측(SymPy 1.14, py/sym_ast.solve_ode): `y'(x)+y(x)=Φ(x−1), y(0)=0` → List[Equal(y(x), −Heaviside(x−1, 1/2)·exp(1−x) + Heaviside(x−1, 1/2))].
    // 해 목록이 등식 하나면 행렬 괄호 없이 등식만, Heaviside 의 둘째 인수 1/2(기본 H(0))는 안 보이고, 수 1 은 뒤로.
    let h = json!(["Heaviside", ["Add", num("-1"), sym("x")], ["Rat", "1", "2"]]);
    let rhs = json!(["Add", ["Mul", num("-1"), h.clone(), ["exp", ["Add", num("1"), neg(sym("x"))]]], h]);
    let sol = json!(["List", ["Equal", ["Fn", "y", sym("x")], rhs]]);
    assert_eq!(show(&sol), r"y\left(x\right)=-\Phi\left(x-1\right) e^{-x+1}+\Phi\left(x-1\right)");
    // 다른 H(0) 값은 둘째 인수로 보인다.
    assert_eq!(show(&json!(["Heaviside", sym("t"), num("1")])), r"\Phi\left(t,\,1\right)");
    // 등식이 여럿(계)이면 줄 쌓기.
    let two = json!(["List", ["Equal", sym("x"), num("2")], ["Equal", sym("y"), num("1")]]);
    assert_eq!(show(&two), r"\begin{matrix}x=2\\y=1\end{matrix}");
}

#[test]
fn regression_sympy_term_order_numbers_go_last() {
    // 실측: `sin(2t)e^(−t) -> laplace` 의 s-식 = 2·(4+(1+s)²)⁻¹ — SymPy 는 수를 앞에 둔다. 수는 뒤로, 나머지 순서는 그대로.
    let den = json!(["Add", num("4"), ["Pow", ["Add", num("1"), sym("s")], num("2")]]);
    assert_eq!(show(&json!(["Mul", num("2"), ["Pow", den, num("-1")]])), r"\frac{2}{\left(s+1\right)^{2}+4}");
    // 급수(수 없음)는 SymPy 순서(오름차순) 그대로.
    let series = json!(["Add", sym("x"), ["Mul", ["Rat", "-1", "6"], ["Pow", sym("x"), num("3")]], ["Mul", ["Rat", "1", "120"], ["Pow", sym("x"), num("5")]]]);
    assert_eq!(show(&series), r"x-\frac{x^{3}}{6}+\frac{x^{5}}{120}");
}
