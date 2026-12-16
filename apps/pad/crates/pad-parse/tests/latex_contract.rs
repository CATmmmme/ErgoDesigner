//! 수식 입력 계약 시험(design-plan §8.1, grammar §8·§9) — 구현자 시험(mathlive_p0.rs)과 따로, 규칙에서 출발한다.
//! 정본은 패드 선형 텍스트이고, 수식칸의 LaTeX 는 목록 안일 때만 같은 뜻의 텍스트로 돌아온다. 목록 밖은 오류다.
use pad_parse::{Kind, MAX_LENGTH, Name, latex_to_text, parse, print, to_latex};

const GRAMMAR: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/grammar.md"));
const UNITS: &[&str] = &["m", "s", "mm", "kN", "MPa", "GPa", "N", "kg"];

fn never(_: &Name) -> bool {
    false
}
fn as_unit(n: &Name) -> bool {
    UNITS.contains(&n.to_string().as_str())
}

/// text → AST → LaTeX → 텍스트. 단위 판정 두 가지(없음·표)로 모두 돌려 원 식의 AST 와 정본 텍스트가 같아야 한다.
fn roundtrip_ok(text: &str, kind: Kind) -> Result<(), String> {
    let ast = parse(text, kind).map_err(|e| format!("파싱: {e}"))?;
    let canon = print(&ast);
    for is_unit in [&never as &dyn Fn(&Name) -> bool, &as_unit] {
        let tex = to_latex(&ast, is_unit).map_err(|e| format!("내보내기: {e}"))?;
        let back = latex_to_text(&tex, kind).map_err(|e| format!("`{tex}` 가져오기: {e}"))?;
        if back != canon {
            return Err(format!("`{tex}` → `{back}` (정본 `{canon}`)"));
        }
        if parse(&back, kind).map_err(|e| e.to_string())? != ast {
            return Err(format!("`{tex}` → `{back}` AST 다름"));
        }
    }
    Ok(())
}

/// grammar.md §9 표의 '기대 패드 텍스트' 열 — 같은 문서가 정답이다.
fn section9_rows() -> Vec<(u32, Kind, String)> {
    let body = GRAMMAR.split("## 9.").nth(1).expect("§9 절");
    let mut rows = Vec::new();
    for l in body.lines() {
        let c: Vec<&str> = l.split('|').map(str::trim).collect();
        let Some(no) = c.get(1).and_then(|n| n.parse::<u32>().ok()) else { continue };
        assert_eq!(c.len(), 7, "#{no}: 열 수(키 입력 열에 `|` 가 있으면 표 읽기를 고친다)");
        let kind = if c[2] == "조각" { Kind::Fragment } else { Kind::Statement };
        rows.push((no, kind, c[4].trim_matches('`').to_string()));
    }
    rows
}

#[test]
fn golden_section9_rows_roundtrip_by_meaning() {
    let rows = section9_rows();
    assert_eq!(rows.len(), 50, "§9 사례표 행 수(표가 늘면 이 수와 함께 본다)");
    let fails: Vec<String> = rows.iter().filter_map(|(no, kind, want)| roundtrip_ok(want, *kind).err().map(|e| format!("#{no} `{want}`: {e}"))).collect();
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

#[test]
fn unit_m_and_variable_m_stay_apart() {
    // 이름 `m` 과 단위 m: 판정이 달라도 글은 같고, 단위일 때만 \mathrm 이다.
    let ast = parse("F := m*a", Kind::Statement).unwrap();
    let var = to_latex(&ast, &never).unwrap();
    assert!(!var.contains("mathrm"), "{var}");
    assert_eq!(latex_to_text(&var, Kind::Statement).unwrap(), "F := m*a");
    let ast = parse("x := 50 m", Kind::Statement).unwrap();
    let unit = to_latex(&ast, &as_unit).unwrap();
    assert!(unit.contains(r"\mathrm{m}"), "{unit}");
    assert_eq!(latex_to_text(&unit, Kind::Statement).unwrap(), "x := 50 m");
    // 글자 열은 한 이름: `mm` 은 m 곱 m 이 아니고 `kN` 은 k 곱 N 이 아니다.
    for t in ["a := 5 mm", "F = kN", "x := 2 m*m", "ms := 1"] {
        let ast = parse(t, Kind::Statement).unwrap();
        let back = latex_to_text(&to_latex(&ast, &as_unit).unwrap(), Kind::Statement).unwrap();
        assert_eq!(back, print(&ast), "{t}");
    }
}

// 결정적 난수(LCG) — 새 의존성 없이 같은 식을 되풀이해 만든다.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.next(xs.len())]
    }
}

fn expr(r: &mut Rng, d: u32) -> String {
    const NAMES: &[&str] = &["x", "y", "m", "F", "ω", "σ", "힘", "질량", "x_1", "x_max", "H_2SO_4", "a"];
    const UNITS_T: &[&str] = &["kN", "MPa", "m", "s", "mm", "GPa"];
    if d == 0 {
        return match r.next(4) {
            0 => format!("{}", r.next(1000)),
            1 => format!("{}.{}", r.next(100), r.next(100)),
            2 => format!("{} {}", r.next(100) + 1, r.pick(UNITS_T)),
            _ => r.pick(NAMES).to_string(),
        };
    }
    let (a, b) = (expr(r, d - 1), expr(r, d - 1));
    match r.next(12) {
        0 => format!("({a}) + ({b})"),
        1 => format!("{a} - ({b})"),
        2 => format!("({a})*({b})"),
        3 => format!("({a})/({b})"),
        4 => format!("({a})^2"),
        5 => format!("sqrt({a})"),
        6 => format!("root({a}, 3)"),
        7 => format!("abs({a})"),
        8 => format!("sin({a}) + {b}"),
        9 => format!("[({a}), ({b}); 1, 2]"),
        10 => format!("-({a})"),
        _ => format!("{} {}", r.next(50) + 1, r.pick(NAMES)),
    }
}

#[test]
fn random_pad_statements_roundtrip_without_changing_names_or_units() {
    let mut r = Rng(20261107);
    let (mut ok, mut skipped, mut fails) = (0, 0, Vec::new());
    for _ in 0..1500 {
        let e = expr(&mut r, 3);
        let s = match r.next(6) {
            0 => format!("{} := {e}", r.pick(&["x", "힘", "ω", "x_1", "a"])),
            1 => format!("{} := {e} =", r.pick(&["y", "σ"])),
            2 => format!("{e} ="),
            3 => format!("{e} = kN"),
            4 => format!("{e} to MPa ="),
            _ => format!("g ≡ {e}"),
        };
        if parse(&s, Kind::Statement).is_err() {
            skipped += 1; // 생성기가 문법 밖을 만든 경우는 왕복 대상이 아니다.
            continue;
        }
        ok += 1;
        if let Err(e) = roundtrip_ok(&s, Kind::Statement) {
            fails.push(format!("`{s}`: {e}"));
        }
    }
    assert!(ok > 1000, "생성된 유효 식이 너무 적음: ok={ok} skipped={skipped}");
    assert!(fails.is_empty(), "{} 건 실패\n{}", fails.len(), fails.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn latex_outside_the_list_is_an_error_not_text() {
    let bad = [
        r"\href{http://evil.example}{x}",
        r"\htmlData{a=b}{x}",
        r"\htmlClass{c}{x}",
        r"\htmlStyle{color:red}{x}",
        r"\htmlId{i}{x}",
        r"\class{c}{x}",
        r"\style{color:red}{x}",
        r"\textcolor{red}{x}",
        r"\color{red}x",
        r"\mathcolor{red}{x}",
        r"\def\a{1}\a",
        r"\newcommand{\a}{1}\a",
        r"\unknownmacro{x}",
        r"\includegraphics{a.png}",
        r"\input{a}",
        r"\csname a\endcsname",
        r"\verb|x|",
        r"<script>alert(1)</script>",
        r"<b>x</b>",
        r"x\html{y}",
    ];
    for kind in [Kind::Statement, Kind::Fragment] {
        for t in bad {
            if let Ok(out) = latex_to_text(t, kind) {
                panic!("{kind:?} `{t}` 가 오류가 아니라 텍스트 `{out}` 로 통과함");
            }
        }
    }
}

#[test]
fn length_over_the_limit_is_an_error() {
    // 정본 텍스트 상한(MAX_LENGTH)을 넘기는 식은 LaTeX 가 상한 안이어도 오류다.
    let long = "x+".repeat(MAX_LENGTH);
    assert!(latex_to_text(&format!("{long}x"), Kind::Fragment).is_err());
    // LaTeX 원문 예산(18 × MAX_LENGTH 자)을 넘으면 파싱 전에 오류.
    assert!(latex_to_text(&"x".repeat(18 * MAX_LENGTH + 1), Kind::Fragment).is_err());
    // 보통 식은 통과(상한 시험이 모든 것을 거부해서 통과하는 것을 막는다).
    assert_eq!(latex_to_text("x+1", Kind::Fragment).unwrap(), "x + 1");
}
