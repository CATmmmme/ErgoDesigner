//! Codex Sol 검토(parse-review-sol.md) 재현 8건 — 검토서의 재현 입력 그대로.
use pad_parse::{Expr, Kind, MAX_DEPTH, MAX_LENGTH, Name, Source, latex_to_text, parse, print, to_latex};

fn never(_: &Name) -> bool {
    false
}

/// 텍스트 → AST → 정본 → AST, AST → LaTeX → 정본 이 모두 같아야 한다(§9 왕복 계약).
fn roundtrip(s: &str, kind: Kind) {
    let ast = parse(s, kind).unwrap_or_else(|e| panic!("`{s}`: {e}"));
    let out = print(&ast);
    assert_eq!(parse(&out, kind).unwrap_or_else(|e| panic!("정본 `{out}`: {e}")), ast);
    let tex = to_latex(&ast, &never).unwrap_or_else(|e| panic!("`{s}` LaTeX: {e}"));
    let back = latex_to_text(&tex, kind).unwrap_or_else(|e| panic!("`{tex}`: {e}"));
    assert_eq!(back, out);
}

// 1. 깊이 우회 — 누적형(거듭제곱·계승·덧셈)도 AST 깊이로 막는다.
#[test]
fn sol1_depth_bypass_rejected() {
    for s in [
        vec!["x"; 256].join("^"),
        format!("x{}", "!".repeat(511)),
        vec!["x"; 256].join("+"),
        vec!["x"; 66].join("^"),
        format!("x{}", "!".repeat(65)),
    ] {
        let e = parse(&s, Kind::Fragment).expect_err(&s[..20]);
        assert!(e.msg.contains("깊이"), "{e}");
    }
}

#[test]
fn sol1_depth_boundary_accepted_and_exported() {
    // 잎 포함 노드 수 = 깊이. 64 는 받고 65 는 거부.
    for (s, deeper) in [
        (vec!["x"; MAX_DEPTH].join("^"), vec!["x"; MAX_DEPTH + 1].join("^")),
        (format!("x{}", "!".repeat(MAX_DEPTH - 1)), format!("x{}", "!".repeat(MAX_DEPTH))),
        (vec!["x"; MAX_DEPTH].join("+"), vec!["x"; MAX_DEPTH + 1].join("+")),
    ] {
        let ast = parse(&s, Kind::Fragment).unwrap_or_else(|e| panic!("{e}"));
        to_latex(&ast, &never).unwrap();
        assert!(parse(&deeper, Kind::Fragment).is_err());
    }
}

/// 깊이 상한에 꼭 맞는 식은 LaTeX 로도 왕복한다(숨은 묶음이 깊이를 부풀리지 않음).
#[test]
fn sol1_sol2_boundary_latex_roundtrip() {
    for s in [
        vec!["x"; MAX_DEPTH].join("^"),
        vec!["x"; MAX_DEPTH].join("+"),
        vec!["x"; MAX_DEPTH].join("/"),
        format!("x{}", "!".repeat(MAX_DEPTH - 1)),
        format!("{}x{}", "(".repeat(MAX_DEPTH - 1), ")".repeat(MAX_DEPTH - 1)),
    ] {
        roundtrip(&s, Kind::Fragment);
    }
}

#[test]
fn sol1_export_of_handmade_deep_ast_is_error() {
    let mut e = Expr::Num("1".into());
    for _ in 0..1000 {
        e = Expr::Fact(Box::new(e));
    }
    let err = to_latex(&Source::Fragment(e), &never).unwrap_err();
    assert!(err.msg.contains("깊이"), "{err}");
}

// 2. 깊이 34 나눗셈의 LaTeX 왕복 — 숨은 묶음이 깊이를 부풀리지 않는다.
#[test]
fn sol2_frac_34_roundtrip() {
    roundtrip(&format!("{} =", vec!["x"; 34].join("/")), Kind::Statement);
}

// 3. 정본이 길이 상한을 넘는 입력은 받지 않는다(받았다면 다시 읽혀야 한다).
#[test]
fn sol3_canonical_length() {
    let s = format!("{}=", "x".repeat(MAX_LENGTH - 1));
    if let Ok(ast) = parse(&s, Kind::Statement) {
        let out = print(&ast);
        assert!(parse(&out, Kind::Statement).is_ok(), "정본 {} 자가 다시 읽히지 않는다", out.chars().count());
    }
    assert!(parse(&s, Kind::Statement).is_err());
    // 정본이 정확히 상한이면 받는다.
    roundtrip(&format!("{}=", "x".repeat(MAX_LENGTH - 2)), Kind::Statement);
}

// 4. 분해 자모 이름은 NFC 로(§6·§12-11).
#[test]
fn sol4_hangul_nfc() {
    let a = parse("\u{1100}\u{1161} := 1", Kind::Statement).unwrap();
    assert_eq!(a, parse("가 := 1", Kind::Statement).unwrap());
    assert_eq!(print(&a), "가 := 1");
    assert_eq!(parse("x_\u{1100}\u{1161} =", Kind::Statement).unwrap(), parse("x_가 =", Kind::Statement).unwrap());
    // 호환 자모는 합치지 않는다.
    assert_ne!(parse("ㄱㅏ := 1", Kind::Statement).unwrap(), a);
}

// 5. 진법 숫자 뒤 생략 곱.
#[test]
fn sol5_radix_juxta() {
    assert_eq!(parse("0b10m =", Kind::Statement).unwrap(), parse("0b10*m =", Kind::Statement).unwrap());
    assert_eq!(parse("0x1Fg =", Kind::Statement).unwrap(), parse("0x1F*g =", Kind::Statement).unwrap());
    assert_eq!(print(&parse("0b10m =", Kind::Statement).unwrap()), "0b10 m =");
    assert_eq!(print(&parse("0x1Fg =", Kind::Statement).unwrap()), "0x1F g =");
    roundtrip("0x1F g =", Kind::Statement);
    assert!(parse("0b102", Kind::Fragment).is_err());
}

// 6. 첨자 붙은 이름은 예약어·바인더가 아니다.
#[test]
fn sol6_subscripted_keyword_names() {
    for s in ["sum_i := 1", "to_i := 1"] {
        roundtrip(s, Kind::Statement);
    }
    assert!(parse("sum := 1", Kind::Statement).is_err());
    assert!(parse("to := 1", Kind::Statement).is_err());
}

// 7. 적분 미분 변수가 그리스 명령.
#[test]
fn sol7_integral_greek_dvar() {
    assert_eq!(latex_to_text("\\int x\\,d\\alpha", Kind::Fragment).unwrap(), "integral(x, α)");
    assert_eq!(latex_to_text("\\int x\\,d\\pi", Kind::Fragment).unwrap(), "integral(x, π)");
}

// 8. 문자열 안 LaTeX 특수 문자 왕복.
#[test]
fn sol8_text_special_chars() {
    for s in ["s := \"50%\"", "s := \"a_b\"", "s := \"&#$^~\""] {
        roundtrip(s, Kind::Statement);
    }
    assert_eq!(latex_to_text("\\text{50\\%}", Kind::Fragment).unwrap(), "\"50%\"");
    assert_eq!(latex_to_text("\\text{a\\_b}", Kind::Fragment).unwrap(), "\"a_b\"");
}
