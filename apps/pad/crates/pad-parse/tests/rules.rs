//! grammar.md §9 끝 회귀 쌍·§1·§3 오류 규칙·§8 목록 밖 LaTeX.
use pad_parse::{Kind, latex_to_text, parse};

fn st(s: &str) -> pad_parse::Source {
    parse(s, Kind::Statement).unwrap_or_else(|e| panic!("`{s}`: {e}"))
}
fn fr(s: &str) -> pad_parse::Source {
    parse(s, Kind::Fragment).unwrap_or_else(|e| panic!("`{s}`: {e}"))
}

#[test]
fn regression_pairs_differ() {
    for (a, b) in [
        ("a/(b/c)", "(a/b)/c"),
        ("(-x)^2", "-x^2"),
        ("a^(b + c)", "a^b + c"),
        ("2 m^2", "(2 m)^2"),
        ("1/2 m", "1/(2 m)"),
        ("4i", "4*i"),
        ("H_2SO_4", "H_{2}SO_{4}"),
        ("M^T", "transpose(M)"),
    ] {
        assert_ne!(fr(a), fr(b), "`{a}` vs `{b}`");
    }
    assert_ne!(st("a == b ="), st("a = b"));
}

#[test]
fn same_ast() {
    assert_eq!(fr("2 x"), fr("2*x"));
    assert_eq!(fr("x_1"), fr("x_{1}"));
    assert_eq!(fr(".5"), fr("0.5"));
}

// §12-16: 첨자 안의 `_` 는 글자 — 첨자는 잇달아 둘 수 없다(MathLive P0 사례 #35).
#[test]
fn subscript_underscore_is_letter() {
    let never = |_: &pad_parse::Name| false;
    for s in ["unit N_per_mm2 := N/mm^2", "x_{a_b}y = 1"] {
        let ast = st(s);
        let out = pad_parse::print(&ast);
        assert_eq!(st(&out), ast);
        let tex = pad_parse::to_latex(&ast, &never).unwrap();
        assert!(tex.contains("\\_"), "`{tex}`");
        assert_eq!(latex_to_text(&tex, Kind::Statement).unwrap(), out);
    }
    assert_eq!(fr("N_per_mm2"), fr("N_{per_mm2}"));
    assert_ne!(fr("N_per_mm2"), fr("N_{per}mm2"));
    for s in ["x_a_", "x__a", "x_{_a}"] {
        assert!(parse(s, Kind::Fragment).is_err(), "`{s}` 는 오류여야 한다");
    }
}

#[test]
fn text_errors() {
    for s in ["1.", "a b", "x_{}", "x_", "\"\\q\"", "1..3 == 3", "(0..5) =", "a : b", "sum := 1", "", "if := 1", "\u{E000}x"] {
        assert!(parse(s, Kind::Statement).is_err(), "`{s}` 는 오류여야 한다");
    }
}

#[test]
fn latex_outside_list_errors_with_position() {
    for (tex, at) in [
        ("\\foo", 0),
        ("a*b", 1),
        ("\\left[a\\right]", 5),
        ("\\text{50%}", 8),
        ("x\\neq y", 1),
        ("a/b", 1),
        ("\\sin x", 5),
        ("\\begin{cases}a\\end{cases}", 0),
    ] {
        match latex_to_text(tex, Kind::Fragment) {
            Ok(t) => panic!("`{tex}` → `{t}` 는 오류여야 한다"),
            Err(e) => assert_eq!(e.span.0, at, "`{tex}`: {e}"),
        }
    }
}

#[test]
fn latex_imports() {
    for (tex, want) in [
        ("\\frac{a}{b+c}", "a/(b + c)"),
        ("\\frac{a}{b}+c", "a/b + c"),
        ("x^{2+1}", "x^(2 + 1)"),
        ("\\sqrt{2}\\cdot L", "sqrt(2)*L"),
        ("\\sqrt[3]{x}", "root(x, 3)"),
        ("\\left|x\\right|", "abs(x)"),
        ("\\sum_{i=1}^{n}i^2", "sum(i^2, i, 1, n)"),
        ("\\int_{0}^{1}x\\,dx", "integral(x, x, 0, 1)"),
        ("\\begin{pmatrix}1&2\\\\3&4\\end{pmatrix}", "[1, 2; 3, 4]"),
        ("\\alpha_{1}", "α_1"),
    ] {
        assert_eq!(latex_to_text(tex, Kind::Fragment).unwrap_or_else(|e| panic!("`{tex}`: {e}")), want);
    }
    // 바인더 본문 경계가 모호하면 오류(문법 빈틈 — 보수적으로).
    assert!(latex_to_text("\\sum_{i=1}^{n}i+1", Kind::Fragment).is_err());
}
