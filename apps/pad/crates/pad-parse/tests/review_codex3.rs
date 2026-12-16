//! f016a93·84e83f2 검토. 실패 시험은 grammar.md 계약의 기대를 단언한다.
use pad_parse::{Deps, Kind, MAX_DEPTH, Name, deps, latex_to_text, parse, print, to_latex};

fn names(v: &[Name]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

fn builtin(n: &Name) -> bool {
    ["m", "s", "kg", "N"].contains(&n.to_string().as_str())
}

fn check_deps(src: &str, expected: [&[&str]; 5]) {
    let ast = parse(src, Kind::Statement).unwrap_or_else(|e| panic!("{src}: {e}"));
    let Deps { defines, uses, calls, locals, clears } = deps(&ast, &builtin);
    let actual = [names(&defines), names(&uses), names(&calls), names(&locals), names(&clears)];
    let expected: [Vec<String>; 5] = expected.map(|v| v.iter().map(|s| (*s).to_owned()).collect());
    assert_eq!(actual, expected, "{src}: [defines, uses, calls, locals, clears]");
}

fn roundtrip(src: &str) {
    let ast = parse(src, Kind::Statement).unwrap_or_else(|e| panic!("parse {src}: {e}"));
    for units in [false, true] {
        let tex = to_latex(&ast, &|_| units).unwrap_or_else(|e| panic!("export {src}: {e}"));
        let back = latex_to_text(&tex, Kind::Statement)
            .unwrap_or_else(|e| panic!("import {src}, units={units}: {e}"));
        assert_eq!(back, print(&ast), "text {src}, units={units}");
        assert_eq!(parse(&back, Kind::Statement).unwrap(), ast, "AST {src}, units={units}");
    }
}

// 결함 1: §7 calls:[fname]. §10 postfix 는 괄호로 묶은 호출 대상도 허용한다.
#[test]
fn repro_deps_parenthesized_function_missing_call() {
    check_deps("y := (f)(x)", [&["y"], &["x"], &["f"], &[], &[]]);
}

// 결함 2: §10 상한은 받은 문장의 LaTeX 왕복을 보장한다.
// 단위 지수의 분수는 AST 깊이에 들어가지 않지만 가져오기는 중괄호 깊이를 추가로 쓴다.
#[test]
fn repro_unit_ratio_exponent_at_depth_limit_cannot_import() {
    let src = format!("x = m^(1/2){}", "/m".repeat(MAX_DEPTH - 1));
    roundtrip(&src);
}

// 결함 3: §10 뿌리→잎 최장 경로. 마지막 항의 묶음은 얕은 오른쪽 가지다.
// 같은 연산의 일반 식은 깊이 64. 단위 식은 모든 항의 수를 묶음에 더해 거부한다.
#[test]
fn repro_unit_group_depth_counts_unrelated_left_terms() {
    let unit = format!("{}/(s/kg)", vec!["m"; MAX_DEPTH - 1].join("/"));
    let control = parse(&format!("{unit} ="), Kind::Statement);
    assert!(control.is_ok(), "동일 연산의 일반 식: {control:?}");
    let actual = parse(&format!("x = {unit}"), Kind::Statement);
    assert!(actual.is_ok(), "정상 깊이의 단위 식: {actual:?}");
}

#[test]
fn deps_scope_names_statement_kinds_and_order_controls() {
    check_deps(
        "f(x_1, x) := sum(product(x_1*j, j, 0, i), i, x, n) + x_1 + a = U/(kg*V)",
        [&["f"], &["n", "a", "U", "V"], &[], &["x_1", "x", "i", "j"], &[]],
    );
    check_deps(
        "v[i,j] := g(i)+g(j)+h(z)+w[i]",
        [&["v"], &["i", "j", "z", "w"], &["g", "h"], &[], &[]],
    );
    check_deps("g ≡ a to U = V", [&["g"], &["a", "U", "V"], &[], &[], &[]]);
    check_deps("unit U := V/(kg*W)", [&["U"], &["V", "W"], &[], &[], &[]]);
    check_deps("clear(H_{2}SO_{4})", [&[], &[], &[], &[], &["H_{2}SO_{4}"]]);
    check_deps(
        "y := H_2SO_4 + H_{2}SO_{4} + H_{2}SO_4",
        [&["y"], &["H_2SO_4", "H_{2}SO_{4}"], &[], &[], &[]],
    );
    check_deps(
        "f(n) := sum(n*i,i,n,k) -> collect,n,t",
        [&["f"], &["k", "t"], &[], &["n", "i"], &[]],
    );
    check_deps("t := a, b..c = U", [&["t"], &["a", "b", "c", "U"], &[], &[], &[]]);
    check_deps(
        "sum(i + product(j + i,j,i,i), i, i, n) + i =",
        [&[], &["i", "n"], &[], &["i", "j"], &[]],
    );
    check_deps(
        "g(f,x) := sum(f(x) + h(x), x, 0, x) + f(x)",
        [&["g"], &[], &["h"], &["f", "x"], &[]],
    );
    let ast = parse("limit(g(x)/x, x, x) + x to U", Kind::Fragment).unwrap();
    let d = deps(&ast, &builtin);
    assert_eq!(names(&d.uses), ["x", "U"]);
    assert_eq!(names(&d.calls), ["g"]);
    assert_eq!(names(&d.locals), ["x"]);
    assert!(d.defines.is_empty() && d.clears.is_empty());
}

#[test]
fn unit_depth_and_mixed_roundtrip_controls() {
    for op in ["/", "*"] {
        roundtrip(&format!("x = {}", vec!["m"; MAX_DEPTH].join(op)));
        let excess = format!("x = {}", vec!["m"; MAX_DEPTH + 1].join(op));
        assert!(parse(&excess, Kind::Statement).unwrap_err().msg.contains("깊이"));
    }
    roundtrip(&format!("x = m^(1/2){}", "/m".repeat(MAX_DEPTH - 2)));
    roundtrip(&format!("x = m^2{}", "/m".repeat(MAX_DEPTH - 1)));
    roundtrip(&format!("x = m^(-1/2){}", "/m".repeat(MAX_DEPTH - 2)));
    for src in [
        "x to m/(s*kg) to U^(-1/2) = V*(m/s)",
        "f(x) := (x to m/(s/kg)) to U^0.5 = V/kg",
        "unit U := m^(1/2)/(s*kg)/(N/m)",
        "x ≡ a to U/(s*kg) = V/m^2",
    ] {
        roundtrip(src);
    }
}
