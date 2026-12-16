//! 길이·토큰·깊이 상한 — 경계에서 오류, 어떤 입력에도 panic 없음.
use pad_parse::{Kind, MAX_DEPTH, MAX_LENGTH, MAX_TOKENS, latex_to_text, parse};

fn ok(s: &str) -> bool {
    parse(s, Kind::Fragment).is_ok()
}

#[test]
fn length() {
    let at = "x".repeat(MAX_LENGTH);
    assert!(ok(&at));
    assert!(!ok(&format!("{at}x")));
    assert!(latex_to_text(&"x".repeat(MAX_LENGTH + 1), Kind::Fragment).is_err());
}

#[test]
fn tokens() {
    // `f(x, x, …)` 토큰 수 = 2n+2 — 깊이 2 로 평평해서 토큰 상한만 본다(`x+x+…` 는 AST 깊이 상한에 먼저 걸린다).
    let call = |n: usize| format!("f({})", vec!["x"; n].join(", "));
    let n = (MAX_TOKENS - 2) / 2;
    assert!(ok(&call(n)), "토큰 {}", 2 * n + 2);
    assert!(!ok(&call(n + 1)));
}

#[test]
fn paren_depth() {
    let nest = |d: usize| format!("{}x{}", "(".repeat(d), ")".repeat(d));
    assert!(ok(&nest(MAX_DEPTH - 1)));
    assert!(!ok(&nest(MAX_DEPTH)));
}

#[test]
fn unary_depth() {
    assert!(!ok(&format!("{}x", "-".repeat(MAX_DEPTH + 1))));
    assert!(!ok(&format!("{}x", "not ".repeat(MAX_DEPTH + 1))));
}

#[test]
fn unit_chain_depth() {
    // 평평한 단위 사슬도 항마다 한 단계 — 받은 것은 내보낸 겹친 `\frac` 이 다시 읽힌다(왕복은 review_codex unit64).
    let chain = |n: usize, op: &str| format!("x = {}", vec!["m"; n].join(op));
    for op in ["/", "*"] {
        assert!(parse(&chain(MAX_DEPTH, op), Kind::Statement).is_ok(), "{op}");
        assert!(parse(&chain(MAX_DEPTH + 1, op), Kind::Statement).is_err(), "{op}");
    }
    let alt = format!("x = m{}", "/s*m".repeat(70));
    let ast = parse(&format!("x = m{}", "/s*m".repeat(31)), Kind::Statement).unwrap();
    let tex = pad_parse::to_latex(&ast, &|_| true).unwrap();
    assert!(latex_to_text(&tex, Kind::Statement).is_ok());
    assert!(parse(&alt, Kind::Statement).is_err());
}

#[test]
fn latex_depth() {
    let nest = |d: usize| format!("{}x{}", "{".repeat(d), "}".repeat(d));
    assert!(latex_to_text(&nest(4), Kind::Fragment).is_ok());
    assert!(latex_to_text(&nest(MAX_DEPTH + 1), Kind::Fragment).is_err());
    let frac = format!("{}x{}", "\\frac{".repeat(MAX_DEPTH + 1), "}{y}".repeat(MAX_DEPTH + 1));
    assert!(latex_to_text(&frac, Kind::Fragment).is_err());
}

/// 결정적 의사 난수 입력 — 결과는 상관없고 panic 만 없으면 된다.
#[test]
fn no_panic_fuzz() {
    const TEXT: &[&str] = &[
        "x", "2", ".5", "1e3", "0x", "i", "(", ")", "[", "]", "+", "-", "*", "/", "^", "=", ":=", "≡", "->", "==", ",",
        ";", "..", "!", "to", "not", "and", "sum", "_", "{", "}", "\"", "%", "°C", "m", " ", "unit", "clear", "×",
        "\u{E000}", "힘",
    ];
    const TEX: &[&str] = &[
        "\\frac", "{", "}", "x", "2", "^", "_", "\\left", "\\right", "(", ")", "|", "\\sum", "\\int", "\\,", "d",
        "\\text{", "\\pnum{", "\\begin{pmatrix}", "\\end{pmatrix}", "&", "\\\\", "\\sqrt", "[", "]", "\\cdot", "=",
        "\\lim", "\\to", "\\mathrm{", "\\alpha", "\\sin", ".", "+", "\\",
    ];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    for _ in 0..20_000 {
        let len = next() % 16;
        let s: String = (0..len).map(|_| TEXT[next() % TEXT.len()]).collect();
        let _ = parse(&s, Kind::Statement);
        let _ = parse(&s, Kind::Fragment);
        let t: String = (0..len).map(|_| TEX[next() % TEX.len()]).collect();
        let _ = latex_to_text(&t, Kind::Statement);
        let _ = latex_to_text(&t, Kind::Fragment);
    }
}
