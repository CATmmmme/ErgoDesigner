//! pad-parse 필드 접근·화폐 결함 재현(커밋 3965c9e). 표기: 입력 안 `@` 는 역슬래시.
//! 각 시험은 계약대로의 기대를 단언하므로, 결함이 있으면 실패한다.
use pad_parse::{Kind, MAX_LENGTH, deps, latex_to_text, parse, print, to_latex};

fn tex(s: &str) -> String {
    s.replace('@', &char::from(92).to_string())
}
fn fr(s: &str) -> pad_parse::Source {
    parse(s, Kind::Fragment).unwrap()
}
fn uses(s: &str, k: Kind) -> Vec<String> {
    deps(&parse(s, k).unwrap(), &|_| false).uses.iter().map(ToString::to_string).collect()
}

// D1. 지수 뒤 점: LaTeX 지수는 묶음이 닫혔으니 왼쪽은 거듭제곱(이름 아님) → 거부가 기대(§2.1, §8 계약 ① 과 같은 원리).
#[test]
fn d1_latex_field_after_power_must_not_rebind_into_exponent() {
    for s in ["R^{x}.@mathrm{a}", "R^x.a", "2^{x}.@mathrm{a}", "R.@mathrm{a}^{x}.@mathrm{b}", "R^{x}.@mathrm{a}@left@lbrack 0@right@rbrack"] {
        let r = latex_to_text(&tex(s), Kind::Fragment);
        assert!(r.is_err(), "{s} -> {r:?}");
    }
}

// D2. 최대 길이 정본의 LaTeX 왕복: 받은 문장은 내보낸 LaTeX 를 다시 읽을 수 있어야 한다.
#[test]
fn d2_longest_field_latex_roundtrip() {
    let s = format!("R.{}", "k".repeat(MAX_LENGTH - 2));
    let t = to_latex(&fr(&s), &|_| false).unwrap();
    let back = latex_to_text(&t, Kind::Fragment).map_err(|e| e.msg.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect::<String>());
    assert_eq!(back.map(|b| b.len()), Ok(s.len()));
}

// D2 비교: 이번 커밋과 무관한 꼴에도 같은 문제가 있는가.
#[test]
fn d2_control_longest_product_latex_roundtrip() {
    let s = format!("{}*b", "k".repeat(MAX_LENGTH - 2));
    let t = to_latex(&fr(&s), &|_| false).unwrap();
    let back = latex_to_text(&t, Kind::Fragment).map_err(|e| e.msg.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect::<String>());
    assert_eq!(back.map(|b| b.len()), Ok(s.len()));
}

// D3. 키는 §8 대로 이름 조각뿐 — 도 기호·함수 명령·묶음은 키가 아니다. 특수 단위 뒤 점은 거부(§2.1).
#[test]
fn d3_latex_nonname_key_or_base_rejected() {
    for s in ["R.^@circ", "R.@degree", "2^@circ.@mathrm{a}", "2@degree.@mathrm{a}", "R.@sin@left(x@right)", "R.@operatorname{foo}", "R.{x}"] {
        let r = latex_to_text(&tex(s), Kind::Fragment);
        assert!(r.is_err(), "{s} -> {r:?}");
    }
}

// D4. `1.` 의 오류 문구: §1 은 숫자 규칙으로 설명, 필드 접근 문구는 입력자를 오도한다(이전 문구: 소수점 뒤에 숫자가 없다).
#[test]
fn d4_trailing_dot_message_is_about_number() {
    for s in ["1.", "2.5."] {
        let e = parse(s, Kind::Fragment).unwrap_err();
        assert!(e.msg.contains("소수점"), "{s}: {e}");
    }
}

// E1(기존, 이 커밋 diff 밖). `·` 는 §2.1 4행·§5 에서 곱. 글자 사이에 오면 식별자 글자가 된다.
#[test]
fn e1_middle_dot_between_letters_is_multiplication() {
    assert_eq!(fr("a·b"), fr("a*b"));
    assert_eq!(fr("R.a·b"), fr("R.a*b"));
    assert_eq!(uses("x = N·m", Kind::Statement), ["x", "N", "m"]);
    assert_eq!(uses("x = MPa·m^0.5", Kind::Statement), ["x", "MPa", "m"]);
}

// E2(기존, 이 커밋 diff 밖). 분수 뒤 생략 곱 괄호가 LaTeX 왕복에서 호출로 바뀐다.
#[test]
fn e2_fraction_juxta_paren_latex_roundtrip() {
    for s in ["1/2(x)", "1/2 (a + b)", "2/3(a)"] {
        let a = fr(s);
        let t = to_latex(&a, &|_| false).unwrap();
        let b = latex_to_text(&t, Kind::Fragment).unwrap();
        assert_eq!(fr(&b), a, "{s} -> {} -> {t} -> {b}", print(&a));
    }
}

// E3(기존, 이 커밋 diff 밖). 지수 뒤 `!`·호출도 지수 안으로 들어간다 — D1 과 같은 뿌리, §8 은 인덱스만 고침.
#[test]
fn e3_latex_postfix_after_power() {
    for s in ["R^{x}!", "R^{x}@left(y@right)"] {
        let b = latex_to_text(&tex(s), Kind::Fragment);
        println!("{s} -> {b:?}");
        if let Ok(b) = b {
            assert!(b.starts_with('('), "{s} -> {b}");
        }
    }
}

// field-e1.rs 의 나머지 재현도 출력 관찰 대신 곱 AST·의존성으로 고정한다.
#[test]
fn e1_remaining_spacing_and_unit_cases() {
    for (s, canonical, expected) in [
        ("x := 5 N·m", "x := 5 N*m", vec!["N", "m"]),
        ("x := a ·b", "x := a*b", vec!["a", "b"]),
        ("x := a· b", "x := a*b", vec!["a", "b"]),
        ("x := 2·b", "x := 2*b", vec!["b"]),
        ("x := R.a ·b", "x := R.a*b", vec!["R", "b"]),
        ("x := R.a·b", "x := R.a*b", vec!["R", "b"]),
    ] {
        let a = parse(s, Kind::Statement).unwrap();
        assert_eq!(a, parse(canonical, Kind::Statement).unwrap(), "{s}");
        assert_eq!(uses(s, Kind::Statement), expected, "{s}");
        assert_eq!(latex_to_text(&to_latex(&a, &|_| false).unwrap(), Kind::Statement).unwrap(), canonical);
    }
    for s in ["a\u{0387}b", "R.a\u{0387}b", "a_{b·c}", "a_{b\u{0387}c}"] {
        assert!(parse(s, Kind::Fragment).is_err(), "{s}");
    }
}

#[test]
fn closed_power_postfix_scope_and_open_exponent_field() {
    for (latex, expected) in [
        ("R^{x}!", "(R^x)!"),
        ("R^{x}@left(y@right)", "(R^x)(y)"),
        ("R^{2}@left(y@right)", "(R^2)(y)"),
        ("R^x!", "(R^x)!"),
        ("R^{x}!@left(y@right)", "(R^x)!(y)"),
        ("R^{x.@mathrm{a}}", "R^x.a"),
        ("R^{x.@mathrm{a}}!", "(R^x.a)!"),
        ("R^{x^y}!", "(R^x^y)!"),
    ] {
        let back = latex_to_text(&tex(latex), Kind::Fragment).unwrap();
        assert_eq!(back, expected, "{latex}");
        assert_eq!(fr(&back), fr(expected));
    }
}

#[test]
fn numeric_fraction_paren_and_written_call_stay_distinct() {
    assert_eq!(latex_to_text(&tex("@frac{1}{2}@,@left(x@right)"), Kind::Fragment).unwrap(), "1/2 (x)");
    for s in ["(f)(x)", "(1/2)(x)", "a/2(x)", "1/2(x)(y)"] {
        let a = fr(s);
        let back = latex_to_text(&to_latex(&a, &|_| false).unwrap(), Kind::Fragment).unwrap();
        assert_eq!(fr(&back), a, "{s} -> {back}");
    }
    assert_ne!(fr("1/2(x)"), fr("(1/2)(x)"));
}

#[test]
fn reserved_field_keys_roundtrip_and_keep_only_root_dependencies() {
    for key in ["limit", "product", "sum", "integral", "unit", "to", "and", "or", "not", "xor", "clear", "if", "otherwise"] {
        for s in [format!("R.{key}"), format!("R.{key}.to"), format!("R.{key}[0]"), format!("R.{key}^2")] {
            let a = fr(&s);
            assert_eq!(uses(&s, Kind::Fragment), ["R"]);
            assert_eq!(fr(&print(&a)), a);
            for unit in [false, true] {
                let back = latex_to_text(&to_latex(&a, &|_| unit).unwrap(), Kind::Fragment).unwrap();
                assert_eq!(fr(&back), a, "{s}");
            }
        }
        assert_eq!(latex_to_text(&format!("R.{key}"), Kind::Fragment).unwrap(), format!("R.{key}"));
    }
    let s = "R.to to m";
    let a = fr(s);
    assert_eq!(uses(s, Kind::Fragment), ["R", "m"]);
    assert_eq!(latex_to_text(&to_latex(&a, &|_| false).unwrap(), Kind::Fragment).unwrap(), s);
    assert_eq!(latex_to_text(&tex("R.to@:to@:m"), Kind::Fragment).unwrap(), s);
    for s in ["to", "unit", "if", "otherwise", "sum := 2", "to := 2"] {
        assert!(parse(s, Kind::Statement).is_err(), "{s}");
    }
}

#[test]
fn trailing_decimal_in_definition_keeps_number_diagnostic() {
    for (s, kind) in [("1.", Kind::Fragment), ("2.5.", Kind::Fragment), ("x := 2.", Kind::Statement)] {
        let e = parse(s, kind).unwrap_err();
        assert_eq!(e.msg, "소수점 뒤에 숫자가 없다");
        assert_eq!(e.span, (s.len() - 1, s.len()));
    }
}

#[test]
fn canonical_length_limits_still_reject_overflow() {
    for s in [format!("R.{}", "가".repeat(MAX_LENGTH - 2)), format!("{}*b", "k".repeat(MAX_LENGTH - 2))] {
        let a = fr(&s);
        let t = to_latex(&a, &|_| false).unwrap();
        assert_eq!(latex_to_text(&t, Kind::Fragment).unwrap(), s);
        assert!(latex_to_text(&format!("{t}k"), Kind::Fragment).is_err());
    }
    let t = format!("@text{{{}}}", " ".repeat(MAX_LENGTH));
    assert!(latex_to_text(&tex(&t), Kind::Fragment).is_err());
    assert!(latex_to_text(&" ".repeat(18 * MAX_LENGTH + 1), Kind::Fragment).is_err());
}
