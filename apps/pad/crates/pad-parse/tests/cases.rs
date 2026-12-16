//! grammar.md §9 사례표 41건 — 표에서 기계적으로 뽑은 cases.tsv(scripts/extract_cases.py) 기준.
use pad_parse::{Kind, Name, latex_to_text, parse, print, to_latex};

const UNITS: &[&str] = &["m", "s", "mm", "kN", "MPa", "N"];

fn cases() -> Vec<(String, Kind, String)> {
    include_str!("cases.tsv")
        .lines()
        .map(|l| {
            let mut c = l.splitn(3, '\t');
            let no = c.next().unwrap().to_string();
            let kind = match c.next().unwrap() {
                "statement" => Kind::Statement,
                "fragment" => Kind::Fragment,
                k => panic!("종류 {k}"),
            };
            (no, kind, c.next().unwrap().to_string())
        })
        .collect()
}

#[test]
fn table_has_41_cases() {
    assert_eq!(cases().len(), 41);
}

#[test]
fn all_cases_canonical_and_latex_roundtrip() {
    let as_unit = |n: &Name| UNITS.contains(&n.to_string().as_str());
    let never = |_: &Name| false;
    let mut fails = Vec::new();
    for (no, kind, want) in cases() {
        let r = (|| -> Result<(), String> {
            let ast = parse(&want, kind).map_err(|e| format!("파싱: {e}"))?;
            let got = print(&ast);
            if got != want {
                return Err(format!("정본 `{got}`"));
            }
            for is_unit in [&never as &dyn Fn(&Name) -> bool, &as_unit] {
                let tex = to_latex(&ast, is_unit).map_err(|e| format!("LaTeX 내보내기: {e}"))?;
                let back = latex_to_text(&tex, kind).map_err(|e| format!("`{tex}` 가져오기: {e}"))?;
                if back != want {
                    return Err(format!("`{tex}` → `{back}`"));
                }
                if parse(&back, kind).map_err(|e| e.to_string())? != ast {
                    return Err(format!("`{tex}` 왕복 AST 다름"));
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            fails.push(format!("#{no} `{want}`: {e}"));
        }
    }
    assert!(fails.is_empty(), "{} 건 실패:\n{}", fails.len(), fails.join("\n"));
}
