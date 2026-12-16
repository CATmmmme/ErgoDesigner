//! 프로그램 문법 parse_program(W1-5) — grammar.md §13.
use pad_parse::program::{PStmt, Program, parse_program, print_program, program_to_latex};

fn ok(s: &str) -> Program {
    parse_program(s).unwrap_or_else(|e| panic!("`{s}`: {e}"))
}

fn err(s: &str) -> pad_parse::Error {
    parse_program(s).expect_err(s)
}

const FULL: &str = "\
s ← 0
v[1] ← 2 m
for i in 0..9
  if i == 3
    continue
  else if i > 7
    break
  otherwise
    s ← s + i
  end
end
k ← [1; 3; 9]
for j in k
  s ← s + j
end
while s > 100
  s ← s / 2
end
try
  r ← 1 / s
on error
  r ← 0
end
return r";

#[test]
fn roundtrip_full() {
    let a = ok(FULL);
    let text = print_program(&a);
    assert_eq!(ok(&text), a);
    assert_eq!(print_program(&ok(&text)), text);
}

#[test]
fn canonical_form() {
    let p = ok("x<-1\r\n\r\nif  x>0\nx ← x+1\n  otherwise\n return\nend\n");
    assert_eq!(print_program(&p), "x ← 1\nif x > 0\n  x ← x + 1\notherwise\n  return\nend");
}

#[test]
fn shapes() {
    let p = ok("if a\n  b ← 1\nelse if c\n  d ← 2\nend");
    let PStmt::If { branches, otherwise } = &p.0[0] else { panic!() };
    assert_eq!((branches.len(), otherwise.is_none()), (2, true));
    let p = ok("try\nx\non error\ny\nend");
    assert!(matches!(&p.0[0], PStmt::Try { body, on_error } if body.len() == 1 && on_error.len() == 1));
}

#[test]
fn arrow_spelling() {
    assert_eq!(ok("a ← 1"), ok("a <- 1"));
    // 띄운 `<` `-` 는 비교, 붙인 `<-` 는 정의.
    assert!(matches!(ok("a < -1").0[0], PStmt::Eval(_)));
    assert!(matches!(ok("a<-1").0[0], PStmt::Local { .. }));
    // 괄호·문자열 안의 `<-` 는 정의가 아니다.
    assert!(matches!(ok("f(a<-1)").0[0], PStmt::Eval(_)));
    assert!(matches!(ok("s ← \"a←b\"").0[0], PStmt::Local { .. }));
}

#[test]
fn keyword_words_stay_names_when_alone_in_other_forms() {
    assert!(matches!(ok("end + 1").0[0], PStmt::Eval(_)));
    assert!(matches!(ok("try ← 3").0[0], PStmt::Local { .. }));
    assert!(matches!(ok("iffy ← 3").0[0], PStmt::Local { .. }));
    for s in ["end + 1", "try ← 3", "x[i, j] ← y"] {
        assert_eq!(ok(&print_program(&ok(s))), ok(s));
    }
}

#[test]
fn errors_with_spans() {
    let e = err("x ← 1\nbreak");
    assert_eq!(e.span, (8, 13)); // `←` 는 3바이트
    assert!(e.msg.contains("for"));
    assert!(err("if x\n  y").msg.contains("end"));
    assert!(err("end").msg.contains("end"));
    assert!(err("try\nx\nend").msg.contains("on error"));
    assert!(err("otherwise").msg.contains("otherwise"));
    assert!(err("if x\notherwise\notherwise\nend").msg.contains("otherwise"));
    assert!(err("if x\nelse\nend").msg.contains("otherwise"));
    assert!(err("if\nend").msg.contains("조건"));
    assert!(err("for i 0..9\nend").msg.contains("for"));
    assert!(err("f(x) ← x").msg.contains("함수"));
    assert!(err("x := 1").msg.contains("←"));
    assert!(err("x ← 1 =").msg.contains("꼴"));
    assert!(err("").msg.contains("빈"));
    assert!(err("\n  \n").msg.contains("빈"));
    // 식 오류의 위치는 프로그램 전체 기준 — 둘째 줄 `1 +` 의 끝.
    let e = err("a ← 1\nb ← 1 + ");
    assert!(e.span.0 >= 8, "{e}");
    let e = err("a ← 1\nwhile 1 +\nend");
    assert!(e.span.0 >= 8, "{e}");
}

#[test]
fn limits() {
    let deep = |n: usize| "while 1\n".repeat(n) + &"end\n".repeat(n);
    assert!(parse_program(&deep(64)).is_ok());
    assert!(parse_program(&deep(65)).unwrap_err().msg.contains("깊이"));
    let big = "a ← 1\n".repeat(pad_parse::program::MAX_PROGRAM_LENGTH / 6 + 1);
    assert!(parse_program(&big).unwrap_err().msg.contains("길이"));
    // 줄마다 식 상한(MAX_LENGTH)은 그대로 적용된다.
    assert!(parse_program(&format!("a ← {}", "1+".repeat(3000) + "1")).is_err());
}

#[test]
fn latex_static() {
    let never = |_: &pad_parse::Name| false;
    let tex = program_to_latex(&ok("s ← 0\nfor i in 0..2\n  if i > 1\n    s ← s + i\n  otherwise\n    continue\n  end\nend\nreturn s"), &never).unwrap();
    assert_eq!(
        tex,
        "\\begin{array}{l}\ns\\leftarrow 0 \\\\\n\\mathbf{for}\\ i\\ \\mathbf{in}\\ 0..2 \\\\\n\\quad \\mathbf{if}\\ i>1 \\\\\n\\quad \\quad s\\leftarrow s+i \\\\\n\\quad \\mathbf{otherwise} \\\\\n\\quad \\quad \\mathbf{continue} \\\\\n\\mathbf{return}\\ s\n\\end{array}"
    );
    // 모든 문장 종류가 LaTeX 로 나간다.
    assert!(program_to_latex(&ok(FULL), &never).is_ok());
}

#[test]
fn existing_stmt_unchanged() {
    // 기존 문장 진입은 프로그램 키워드를 모른다 — `←` 는 여전히 쓸 수 없는 문자.
    assert!(pad_parse::parse("a ← 1", pad_parse::Kind::Statement).is_err());
}
