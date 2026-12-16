//! MathLive P0 실측 50건(+6b·6c) — pad-app/tests/fixtures/mathlive_expected.tsv 의 MathLive LaTeX 가 grammar §8 계약대로
//! 기대 선형 문법으로 읽히는가. 문장은 AST 왕복(latex_out → latex_in)도 본다. 20r·18r(IME 실패 재현 행)은 뺀다.
use pad_parse::{Kind, Name, latex_to_text, parse, print, to_latex};

const TSV: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../pad-app/tests/fixtures/mathlive_expected.tsv"));
const UNITS: &[&str] = &["m", "s", "mm", "kN", "MPa", "GPa", "N"];

#[test]
fn old_forms_still_read() {
    // 옛 `\pidx`·맨 `\coloneq` 는 읽기만(§8 계약 ①·⑤).
    assert_eq!(latex_to_text(r"\pidx{M}{1,2}\coloneq 3", Kind::Statement).unwrap(), "M[1, 2] := 3");
}

#[test]
fn word_operators_only_when_unglued() {
    // 경계(`\:`·연산자·괄호·처음/끝)로 끊긴 낱말만 연산자, 숫자에 붙은 낱말은 아니다(리더 2026-11-03).
    assert_eq!(latex_to_text(r"x\mathrel{\coloneq}not\:a", Kind::Statement).unwrap(), "x := not a");
    assert!(latex_to_text(r"2to\:kN=", Kind::Statement).is_err());
    assert_eq!(latex_to_text(r"2\:to\:kN=", Kind::Statement).unwrap(), "2 to kN =");
}

#[test]
fn mathlive_p0_rows() {
    let as_unit = |n: &Name| UNITS.contains(&n.to_string().as_str());
    let never = |_: &Name| false;
    let (mut n, mut fails) = (0, Vec::new());
    for l in TSV.lines().skip(1) {
        let c: Vec<&str> = l.split('\t').collect();
        let (no, kind, tex, want) = (c[0], c[1], c[3], c[4]);
        if no.ends_with('r') {
            continue;
        }
        n += 1;
        let kind = if kind == "조각" { Kind::Fragment } else { Kind::Statement };
        let r = (|| -> Result<(), String> {
            // 기대는 정본 서식(§9 머리)으로 비교 — tsv 기대 열은 이미 정본이어야 한다.
            let ast = parse(want, kind).map_err(|e| format!("기대 파싱: {e}"))?;
            if print(&ast) != want {
                return Err(format!("기대가 정본 아님: `{}`", print(&ast)));
            }
            let got = latex_to_text(tex, kind).map_err(|e| format!("가져오기: {e}"))?;
            if got != want {
                return Err(format!("가져오기 `{got}`"));
            }
            if kind == Kind::Statement {
                for is_unit in [&never as &dyn Fn(&Name) -> bool, &as_unit] {
                    let out = to_latex(&ast, is_unit).map_err(|e| format!("내보내기: {e}"))?;
                    let back = latex_to_text(&out, kind).map_err(|e| format!("`{out}` 재가져오기: {e}"))?;
                    if parse(&back, kind).map_err(|e| e.to_string())? != ast {
                        return Err(format!("`{out}` → `{back}` 왕복 AST 다름"));
                    }
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            fails.push(format!("#{no} `{tex}`: {e}"));
        }
    }
    assert_eq!(n, 52, "행 수(1~50 + 6b·6c)");
    assert!(fails.is_empty(), "{} 건 실패:\n{}", fails.len(), fails.join("\n"));
}
