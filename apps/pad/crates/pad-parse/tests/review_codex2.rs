//! b043ec8/f05b242 검토: 공개 API만 사용. 결함 시험은 계약상 기대를 assert하므로 현재 실패한다.
//! 제품 코드ㆍ기존 시험ㆍ의존성은 수정하지 않는다.
use pad_parse::{Kind, Name, latex_to_text, parse, print, to_latex};

fn roundtrip(s: &str) {
    let ast = parse(s, Kind::Statement).unwrap();
    for units in [false, true] {
        let tex = to_latex(&ast, &|_: &Name| units).unwrap();
        let back = latex_to_text(&tex, Kind::Statement)
            .unwrap_or_else(|e| panic!("{s:?} -> {tex:?}: {e}"));
        assert_eq!(parse(&back, Kind::Statement).unwrap(), ast,
            "{s:?} -> {tex:?} -> {back:?}");
        assert_eq!(back, print(&ast));
    }
}

// 결함 1: §12-16은 연속 첨자를 금지한다. 현재 받아들인 뒤 [x,a,b]를 [x,a_b]로 바꾼다.
#[test]
fn adjacent_subscripts_must_be_rejected() {
    let mut failures = Vec::new();
    for s in ["x_{a}_{b} =", "x_{a}_{b}c ="] {
        if let Ok(ast) = parse(s, Kind::Statement) {
            failures.push(format!("허용하면 안 되는 텍스트 {s:?}: {ast:?}"));
        }
    }
    let tex = r"x_{a}_{b}=";
    if let Ok(back) = latex_to_text(tex, Kind::Statement) {
        failures.push(format!("허용하면 안 되는 LaTeX {tex:?} -> {back:?}"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn adjacent_subscript_pieces_roundtrip_through_base() {
    // 리더 수정: 연속 첨자는 거부로 정해져 원래의 왕복 시험은 성립하지 않는다 — 본문을 사이에 둔 꼴만 왕복.
    roundtrip("x_{a}b_{c} =");
}

// 결함 2(문서 모순으로 해소, 리더): §3·§10 EBNF 를 거부 쪽으로 고쳤다(8fa3fba) — 처음·끝 `_` 는 텍스트·LaTeX 모두 오류.
#[test]
fn literal_underscore_at_subscript_edges_is_rejected() {
    for (text, tex) in [
        ("x_{a_} =", r"x_{a\_}="),
        ("x_{_a} =", r"x_{\_a}="),
        ("x_{_} =", r"x_{\_}="),
    ] {
        assert!(parse(text, Kind::Statement).is_err(), "{text:?}");
        assert!(latex_to_text(tex, Kind::Statement).is_err(), "{tex:?}");
    }
}

// 결함 3: §8 계약④의 경계는 \:ㆍ연산자ㆍ괄호ㆍ문장 끝/처음이다. 서체는 경계가 아니다.
#[test]
fn font_commands_must_not_create_word_operator_boundaries() {
    let mut failures = Vec::new();
    for (tex, want) in [
        (r"\mathrm{not}a=", "nota ="),
        (r"not\mathrm{a}=", "nota ="),
    ] {
        let got = latex_to_text(tex, Kind::Statement);
        if got.as_deref() != Ok(want) {
            failures.push(format!("{tex:?}: 기대 {want:?}, 실제 {got:?}"));
        }
    }
    for tex in [
        r"2\mathrm{to}\:kN=", r"a\:and\mathrm{b}=",
        r"2\mathrm{and}\:b=", r"2\mathrm{or}\:b=", r"2\mathrm{xor}\:b=",
    ] {
        if let Ok(got) = latex_to_text(tex, Kind::Statement) {
            failures.push(format!("경계 없는 연산자를 허용 {tex:?} -> {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// 같은 결함의 글자/첨자 합치기 경로: §8 첫 문단의 '연속한 글자 원자와 그 뒤 _{…}'.
#[test]
fn styled_letters_and_following_subscript_form_one_identifier() {
    let mut failures = Vec::new();
    for (tex, want) in [
        (r"\mathrm{a}b=", "ab ="),
        (r"a\mathrm{b}=", "ab ="),
        (r"\mathrm{N}_{per\_mm2}=", "N_per_mm2 ="),
    ] {
        let got = latex_to_text(tex, Kind::Statement);
        if got.as_deref() != Ok(want) {
            failures.push(format!("{tex:?}: 기대 {want:?}, 실제 {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// 결함 4: §8 지수는 ^{…} 안만, 계약①ㆍ§12-17의 뒤따르는 인덱스는 전체 밑 식에 적용한다.
#[test]
fn baseline_index_after_superscript_must_not_enter_exponent() {
    let mut failures = Vec::new();
    for (tex, want) in [
        (r"x^2\left\lbrack i\right\rbrack=", "(x^2)[i] ="),
        (r"x^{2}\left\lbrack i\right\rbrack=", "(x^2)[i] ="),
        (r"x^{2+1}\left\lbrack i\right\rbrack=", "(x^(2 + 1))[i] ="),
    ] {
        let got = latex_to_text(tex, Kind::Statement);
        if got.as_deref() != Ok(want) {
            failures.push(format!("{tex:?}: 기대 {want:?}, 실제 {got:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// 결함 5: §8 인덱스 표의 비고ㆍ§4.1ㆍ§12-10: 피연산자 자리의 괄호는 행렬이다.
#[test]
fn operand_lbrack_matrix_must_accept_row_separator() {
    let tex = r"\left\lbrack1;2\right\rbrack=";
    assert_eq!(latex_to_text(tex, Kind::Statement).as_deref(), Ok("[1; 2] ="));
}

// 기준 자료 52건을 별도로 확인한다. 18r/20r은 IME 실패 기록이라 제외한다.
#[test]
fn measured_mathlive_oracle_is_unchanged() {
    let tsv = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../pad-app/tests/fixtures/mathlive_expected.tsv"));
    let mut count = 0;
    for line in tsv.lines().skip(1) {
        let c: Vec<_> = line.split('\t').collect();
        if c[0].ends_with('r') { continue; }
        count += 1;
        let kind = if c[1] == "조각" { Kind::Fragment } else { Kind::Statement };
        assert_eq!(latex_to_text(c[3], kind).as_deref(), Ok(c[4]), "#{}", c[0]);
        if kind == Kind::Statement { roundtrip(c[4]); }
    }
    assert_eq!(count, 52);
}

#[test]
fn text_escapes_preserve_values_and_reject_unknown_or_multiline_forms() {
    for (tex, text) in [
        (r"\text{a\textbraceleft b\textbraceright}", r#""a{b}""#),
        (r"\text{a\textbraceleft{} b\textbraceright{}}", r#""a{ b}""#),
        (r"\text{\textbackslash{} \textasciicircum{}\textasciitilde{}\_\%\&\#\$}", r#""\\ ^~_%&#$""#),
    ] {
        assert_eq!(latex_to_text(tex, Kind::Fragment).as_deref(), Ok(text));
        roundtrip(&format!("s := {text}"));
    }
    for tex in [r"\text{\q}", r"\text{a\\b}", "\\text{a\nb}", r"\text{a_b}"] {
        assert!(latex_to_text(tex, Kind::Fragment).is_err(), "{tex:?}");
    }
}

#[test]
fn legitimate_subscripts_word_boundaries_and_index_positions() {
    for (tex, want) in [
        (r"N_{per\_mm2}=", "N_per_mm2 ="),
        (r"H_2SO_4=", "H_{2}SO_{4} ="),
        (r"not(a<b)\:and\:c=", "not (a < b) and c ="),
        (r"a\:or(b)=", "a or (b) ="),
        (r"a\:xor\:b=", "a xor b ="),
        (r"2\:to\:kN=", "2 to kN ="),
        (r"torque=", "torque ="),
        (r"\left\lbrack1,2\right\rbrack=", "[1, 2] ="),
        (r"M\left\lbrack1,2\right\rbrack=", "M[1, 2] ="),
        (r"\left\lbrack1\right\rbrack\left\lbrack0\right\rbrack=", "[1][0] ="),
    ] {
        assert_eq!(latex_to_text(tex, Kind::Statement).as_deref(), Ok(want), "{tex}");
        roundtrip(want);
    }
    for tex in [r"2to\:kN=", r"2and\:b=", r"2or\:b=", r"2xor\:b=", r"2not\:b="] {
        assert!(latex_to_text(tex, Kind::Statement).is_err(), "{tex}");
    }
}

#[test]
fn bounded_hostile_inputs_do_not_panic() {
    // 고정 seed, 외부 의존성 없음. 작은 비정상 입력과 상한 전후의 새 괄호를 확인한다.
    let pieces = [r"\left\lbrack", r"\right\rbrack", r"\mathrel{\coloneq}", r"\neg", r"\:",
        r"\text{", r"\textbraceleft", r"\textbraceright", r"\textbackslash{}", r"\_",
        r"\frac", "not", "to", "and", "xor", "or", "2", "한", "_", "{", "}", ";", "=", "^", "(", ")"];
    let mut seed = 0x00b0_43ec_8f05_b242_u64;
    let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed as usize };
    for _ in 0..10_000 {
        let n = 1 + next() % 24;
        let tex: String = (0..n).map(|_| pieces[next() % pieces.len()]).collect();
        for kind in [Kind::Statement, Kind::Fragment] {
            let _ = latex_to_text(&tex, kind);
            let _ = parse(&tex, kind);
        }
    }
    for d in [1, 32, 63, 64, 65, 128] {
        let tex = format!("{}1{}=", r"\left\lbrack".repeat(d), r"\right\rbrack".repeat(d));
        let result = latex_to_text(&tex, Kind::Statement);
        assert_eq!(result.is_ok(), d < pad_parse::MAX_DEPTH, "d={d}: {result:?}");
    }
}
