use pad_parse::{Kind, deps, latex_to_text, parse, print, to_latex};

#[test]
fn if_call_roundtrips_and_keeps_all_branch_dependencies() {
    for text in [
        "if(a>b, 1, 2)",
        "if (a>b, 1, 2)",
        "if(a>b, x, y)",
        "2 if(a>b, 1, 2)",
    ] {
        let ast = parse(text, Kind::Fragment).unwrap();
        let canonical = print(&ast);
        assert_eq!(parse(&canonical, Kind::Fragment).unwrap(), ast);
        for unit in [false, true] {
            let tex = to_latex(&ast, &|_| unit).unwrap();
            let back = latex_to_text(&tex, Kind::Fragment).unwrap();
            assert_eq!(back, canonical);
            assert_eq!(parse(&back, Kind::Fragment).unwrap(), ast);
        }
        let dependencies = deps(&ast, &|_| false);
        assert_eq!(
            dependencies
                .calls
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["if"]
        );
        let uses = dependencies
            .uses
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert_eq!(
            uses,
            if text.contains('x') {
                vec!["a", "b", "x", "y"]
            } else {
                vec!["a", "b"]
            }
        );
    }
}

#[test]
fn bare_if_and_otherwise_remain_reserved() {
    for text in ["if", "if + 1", "otherwise", "otherwise(1,2)"] {
        assert!(parse(text, Kind::Fragment).is_err(), "{text}");
    }
    assert!(parse("if = 3", Kind::Statement).is_err());
    assert!(parse("if(x) := x", Kind::Statement).is_err());
}
