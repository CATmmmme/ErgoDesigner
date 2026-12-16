//! X12 필드 접근과 화폐 특수 단위 — 허용·거부·왕복·의존·깊이 계약.
use pad_parse::{
    BinOp, Deps, Expr, Kind, MAX_DEPTH, Name, Source, deps, latex_to_text, parse, print, to_latex,
};

fn fr(s: &str) -> Source {
    parse(s, Kind::Fragment).unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

fn roundtrip(s: &str, kind: Kind) {
    let ast = parse(s, kind).unwrap_or_else(|e| panic!("{s:?}: {e}"));
    let canonical = print(&ast);
    assert_eq!(parse(&canonical, kind).unwrap(), ast, "텍스트 {s:?}");
    for unit in [false, true] {
        let tex = to_latex(&ast, &|_| unit).unwrap();
        let back = latex_to_text(&tex, kind).unwrap_or_else(|e| panic!("{s:?} → {tex:?}: {e}"));
        assert_eq!(back, canonical, "정본 {s:?}");
        assert_eq!(parse(&back, kind).unwrap(), ast, "LaTeX AST {s:?}");
    }
}

fn names(v: &[Name]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

#[test]
fn field_ast_is_left_associative() {
    let Source::Fragment(Expr::Field(base, key)) = fr("R.key.allowed") else {
        panic!("필드 AST")
    };
    assert_eq!(key.to_string(), "allowed");
    let Expr::Field(root, key) = *base else {
        panic!("왼 결합")
    };
    assert_eq!(key.to_string(), "key");
    assert_eq!(Source::Fragment(*root), fr("R"));
    assert_ne!(fr("R_key"), fr("R.key"));
}

#[test]
fn field_precedes_index_and_power() {
    let field = fr("R.key");
    let Source::Fragment(Expr::Index(base, idx)) = fr("R.key[0]") else {
        panic!("인덱스 AST")
    };
    assert_eq!(Source::Fragment(*base), field);
    assert_eq!(idx, vec![Expr::Num("0".into())]);
    let Source::Fragment(Expr::Binary(BinOp::Pow, base, exponent)) = fr("R.key^2") else {
        panic!("지수 AST")
    };
    assert_eq!(Source::Fragment(*base), field);
    assert_eq!(*exponent, Expr::Num("2".into()));
}

#[test]
fn field_rejects_non_name_bases_at_dot() {
    for s in [
        "f(x).a",
        "(a+b).c",
        "2.a",
        "(R).key",
        "R.key[0].a",
        "R.key!.a",
        "R.key(x).a",
        "2i.a",
        "$ .a",
        "결과[0].키",
    ] {
        let e = parse(s, Kind::Fragment).unwrap_err();
        let dot = s.find('.').unwrap();
        // 앞선 정상 필드 뒤의 잘못된 점을 가리킨다.
        let at = if s.starts_with("R.key") {
            s.rfind('.').unwrap()
        } else {
            dot
        };
        assert_eq!(e.span, (at, at + 1), "{s:?}: {e}");
    }
}

#[test]
fn field_rejects_missing_numeric_keys_and_accepts_reserved_keys() {
    for s in [
        "R.", "R..key", "R.2", "R.5key", "R.$", "R.%", "R. key.",
    ] {
        let e = parse(s, Kind::Fragment).unwrap_err();
        assert!(e.span.0 <= e.span.1 && e.span.1 <= s.len(), "{s:?}: {e}");
    }
    for key in ["to", "sum"] {
        let Source::Fragment(Expr::Field(base, actual)) = fr(&format!("R.{key}")) else {
            panic!("예약어 키도 필드 AST");
        };
        assert_eq!(Source::Fragment(*base), fr("R"));
        assert_eq!(actual.to_string(), key);
        roundtrip(&format!("R.{key}"), Kind::Fragment);
    }
    for s in [
        "R.key := 1",
        "R.key ≡ 1",
        "R.key[0] := 1",
        "unit $ := 1",
        "$ := 1",
        "clear($)",
    ] {
        assert!(parse(s, Kind::Statement).is_err(), "{s:?}");
    }
}

#[test]
fn field_text_and_latex_roundtrip() {
    for s in [
        "R.key",
        "R.verdict",
        "R.key.allowed",
        "R.key[0]",
        "R.key^2",
        "R.key^2[0]",
        "(R.key^2)[0]",
        "R.key[0]^2",
        "R.key.allowed[0, i]^2",
        "R.key(x)",
        "R.key!",
        "2 R.key^2",
        "a/(R.key + b)",
        "R_1.key_허용.allowed",
        "결과.응력_허용",
        "R.H_{2}SO_{4}",
        "R.key_a_b",
    ] {
        roundtrip(s, Kind::Fragment);
    }
    for s in [
        "R.verdict =",
        "x := R.key.allowed",
        "f(R) := R.key + a",
        "R.key -> simplify",
        "sum(R.key, R, 0, n) =",
    ] {
        roundtrip(s, Kind::Statement);
    }
    assert_eq!(print(&fr("R . key . allowed")), "R.key.allowed");
    assert_eq!(
        to_latex(&fr("R.key.allowed"), &|_| false).unwrap(),
        r"R.\mathrm{key}.\mathrm{allowed}"
    );
    assert_eq!(latex_to_text(r"R.key", Kind::Fragment).unwrap(), "R.key");
    assert_eq!(
        latex_to_text(
            r"R.\mathrm{key}^{2}\left\lbrack 0\right\rbrack",
            Kind::Fragment
        )
        .unwrap(),
        "(R.key^2)[0]"
    );
}

#[test]
fn field_latex_rejects_invalid_bases_and_keys() {
    for tex in [
        r"f\left(x\right).\mathrm{a}",
        r"\left(a+b\right).c",
        "2.a",
        "R.2",
        "R.",
    ] {
        assert!(latex_to_text(tex, Kind::Fragment).is_err(), "{tex:?}");
    }
}

#[test]
fn field_deps_use_only_root_and_respect_locals() {
    let ast = parse("x := R.key.allowed[i] + S.key + key", Kind::Statement).unwrap();
    let Deps {
        defines,
        uses,
        calls,
        locals,
        clears,
    } = deps(&ast, &|_| false);
    assert_eq!(names(&defines), ["x"]);
    assert_eq!(names(&uses), ["R", "i", "S", "key"]);
    assert!(calls.is_empty() && locals.is_empty() && clears.is_empty());
    for s in ["f(R) := R.key + a", "sum(R.key, R, 0, a) ="] {
        let d = deps(&parse(s, Kind::Statement).unwrap(), &|_| false);
        assert_eq!(names(&d.uses), ["a"]);
        assert_eq!(names(&d.locals), ["R"]);
    }
    assert_eq!(names(&deps(&fr("R.key(x)"), &|_| false).uses), ["R", "x"]);
}

#[test]
fn field_chain_depth_boundary_roundtrips() {
    let at = format!("R{}", ".key".repeat(MAX_DEPTH - 1));
    roundtrip(&at, Kind::Fragment);
    let e = parse(&format!("{at}.key"), Kind::Fragment).unwrap_err();
    assert!(e.msg.contains("깊이"), "{e}");
}

#[test]
fn decimal_and_range_regressions() {
    for s in ["2.5", ".5", "2.5e3", "R.key + .5", "2.5 R.key"] {
        roundtrip(s, Kind::Fragment);
    }
    assert_eq!(fr(".5"), fr("0.5"));
    assert!(parse("1.", Kind::Fragment).is_err());
    for s in ["i := 0..5", "i := .5..2.5", "i := R.start..R.end"] {
        roundtrip(s, Kind::Statement);
    }
}

#[test]
fn currency_text_and_latex_roundtrip() {
    for s in [
        "$",
        "100 $",
        "5 $/kg",
        "2 $^2",
        "5 $ to $/kg",
        "100$",
        ".5 $",
        "R.price + 5 $",
    ] {
        roundtrip(s, Kind::Fragment);
    }
    for s in [
        "unit KRW := 0.0007 $",
        "unit KRW := 0.0007*$",
        "price := 100 $",
        "5 $/kg = $/kg",
        "price = $",
        "unit U := 2 %",
    ] {
        roundtrip(s, Kind::Statement);
    }
    assert_eq!(fr("100 $"), fr("100*$"));
    assert_eq!(fr("$"), Source::Fragment(Expr::Special("$".into())));
    let ast = parse("unit KRW := 0.0007 $", Kind::Statement).unwrap();
    assert_eq!(print(&ast), "unit KRW := 0.0007*$");
    assert_eq!(to_latex(&fr("100 $"), &|_| false).unwrap(), r"100\,\$");
    assert_eq!(latex_to_text(r"\$", Kind::Fragment).unwrap(), "$");
    assert!(latex_to_text("$", Kind::Fragment).is_err());
    for s in ["unit U := $^2 %", "unit U := (2) $", "unit U := 2 $ %"] {
        assert!(parse(s, Kind::Statement).is_err(), "{s:?}");
    }
}

#[test]
fn currency_has_no_name_dependency() {
    let ast = parse("unit KRW := 0.0007 $", Kind::Statement).unwrap();
    let d = deps(&ast, &|_| false);
    assert_eq!(names(&d.defines), ["KRW"]);
    assert!(d.uses.is_empty() && d.calls.is_empty() && d.locals.is_empty() && d.clears.is_empty());
    let ast = parse("cost := 5 $/kg", Kind::Statement).unwrap();
    assert_eq!(names(&deps(&ast, &|_| false).uses), ["kg"]);
    assert!(deps(&ast, &|n| n.to_string() == "kg").uses.is_empty());
}
