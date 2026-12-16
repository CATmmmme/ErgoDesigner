//! 수정 검토: 공개 API만 사용한다. 실패 시험 5개는 수정 후 기대를 assert한다.
//! 제품 코드는 수정하지 않으며, 스택 종료 재현은 이 시험 바이너리의 자식 프로세스로 격리한다.
use pad_parse::{Kind, MAX_DEPTH, MAX_LENGTH, Source, Expr, parse, print, to_latex, latex_to_text};

fn roundtrip(s: &str, kind: Kind) {
    let ast = parse(s, kind).unwrap_or_else(|e| panic!("parse {s:?}: {e}"));
    let canonical = print(&ast);
    assert_eq!(parse(&canonical, kind).unwrap(), ast, "text {s:?}");
    for units in [false, true] {
        let tex = to_latex(&ast, &|_| units).unwrap();
        let back = latex_to_text(&tex, kind).unwrap_or_else(|e| panic!("LaTeX {s:?}: {e}"));
        assert_eq!(back, canonical, "canonical {s:?}, units={units}");
        assert_eq!(parse(&back, kind).unwrap(), ast, "AST {s:?}, units={units}");
    }
}

#[test]
fn original_depth_bypasses_are_rejected() {
    for s in [
        vec!["x"; 256].join("^"),
        vec!["x"; 256].join("+"),
        format!("x{}", "!".repeat(511)),
        vec!["x"; 66].join("^"),
        format!("x{}", "!".repeat(65)),
    ] {
        let err = parse(&s, Kind::Fragment).unwrap_err();
        assert!(err.msg.contains("깊이"), "{err}");
    }
    let mut expr = Expr::Num("1".into());
    for _ in 0..1000 { expr = Expr::Fact(Box::new(expr)); }
    assert!(to_latex(&Source::Fragment(expr), &|_| false).unwrap_err().msg.contains("깊이"));
}

#[test]
fn original_fraction_and_depth_boundaries_roundtrip() {
    roundtrip(&format!("{} =", vec!["x"; 34].join("/")), Kind::Statement);
    for op in ["^", "+", "/"] {
        roundtrip(&vec!["x"; MAX_DEPTH].join(op), Kind::Fragment);
        assert!(parse(&vec!["x"; MAX_DEPTH+1].join(op), Kind::Fragment).is_err());
    }
    roundtrip(&format!("x{}", "!".repeat(63)), Kind::Fragment);
    roundtrip(&format!("{}x{}", "(".repeat(63), ")".repeat(63)), Kind::Fragment);
}

#[test]
fn original_canonical_length_boundary_is_fixed() {
    assert!(parse(&format!("{}=", "x".repeat(MAX_LENGTH-1)), Kind::Statement).is_err());
    let s = format!("{}=", "x".repeat(MAX_LENGTH-2));
    let ast = parse(&s, Kind::Statement).unwrap();
    let canonical = print(&ast);
    assert_eq!(canonical.chars().count(), MAX_LENGTH);
    assert_eq!(parse(&canonical, Kind::Statement).unwrap(), ast);
    let tex = to_latex(&ast, &|_| false).unwrap();
    assert_eq!(latex_to_text(&tex, Kind::Statement).unwrap(), canonical);
}

#[test]
fn original_radix_implicit_multiplication_is_fixed() {
    for (s, expected) in [
        ("0b10m", "0b10*m"), ("0x1Fg", "0x1F*g"), ("0o7한", "0o7*한"),
        ("0b10i", "0b10i"), ("0o7j", "0o7j"), ("0x1Fi", "0x1Fi"),
    ] {
        assert_eq!(parse(s, Kind::Fragment).unwrap(), parse(expected, Kind::Fragment).unwrap());
        roundtrip(s, Kind::Fragment);
    }
    for s in ["0b102", "0o78", "0x", "0b", "0o"] {
        assert!(parse(s, Kind::Fragment).is_err(), "{s}");
    }
}

#[test]
fn original_subscripted_keywords_are_fixed() {
    for kw in ["to", "and", "or", "not", "xor", "unit", "clear", "if", "otherwise", "sum", "product", "integral", "limit"] {
        roundtrip(&format!("{kw}_i := 1"), Kind::Statement);
        roundtrip(&format!("clear({kw}_i)"), Kind::Statement);
        assert!(parse(&format!("{kw} := 1"), Kind::Statement).is_err());
    }
}

#[test]
fn original_greek_integral_differentials_are_fixed() {
    for (command, unicode) in [("alpha", "α"), ("pi", "π"), ("omega", "ω"), ("Gamma", "Γ")] {
        for suffix in ["", "_{1}", "_{가}"] {
            let tex = format!("\\int x\\,d\\{command}{suffix}");
            let want = parse(&format!("integral(x, {unicode}{suffix})"), Kind::Fragment).unwrap();
            let back = latex_to_text(&tex, Kind::Fragment).unwrap();
            assert_eq!(parse(&back, Kind::Fragment).unwrap(), want);
        }
    }
}

#[test]
fn original_text_escapes_are_fixed() {
    let symbols = ["%", "_", "&", "#", "$", "^", "~", "{", "}", "\\", "\"", "가"];
    for a in symbols {
        for b in symbols {
            let ast = Source::Fragment(Expr::Str(format!("{a}{b}")));
            let s = print(&ast);
            roundtrip(&s, Kind::Fragment);
        }
    }
    assert_eq!(latex_to_text(r"\text{50\%}", Kind::Fragment).unwrap(), "\"50%\"");
    assert_eq!(latex_to_text(r"\text{a\_b}", Kind::Fragment).unwrap(), "\"a_b\"");
}

// 결함 1: 원래 보고서에도 있던 e+acute를 포함, NFC 전체 계약은 아직 불충족.
#[test]
fn repro_full_nfc_including_hangul_combining_marks() {
    let mut failures = Vec::new();
    for (input, nfc) in [
        ("e\u{301}", "é"),
        ("\u{212b}", "Å"),
        ("가\u{341}", "가\u{301}"),
        ("가\u{301}\u{302e}", "가\u{302e}\u{301}"),
    ] {
        for (a, b) in [(input.to_string(), nfc.to_string()), (format!("x_{input}"), format!("x_{nfc}"))] {
            let actual = parse(&a, Kind::Fragment).unwrap();
            if actual != parse(&b, Kind::Fragment).unwrap() {
                failures.push(format!("{a:?} -> {:?}; expected {b:?}", print(&actual)));
            }
        }
    }
    assert!(failures.is_empty(), "NFC 누락:\n{}", failures.join("\n"));
}

// 결함 2: 분수의 중복 wrap만 줄여서는 행렬/바인더/평평한 단위 식의 숨은 깊이가 남는다.
#[test]
fn repro_internal_group_depth_overhead() {
    let cases = [
        ("matrix32", format!("{}x{}", "[".repeat(32), "]".repeat(32)), Kind::Fragment),
        ("binder22", format!("{}x{}", "sum(".repeat(22), ", i)".repeat(22)), Kind::Fragment),
        // 단위 사슬도 항마다 한 단계(grammar §10 상한) — 64항이 끝, 65항은 limits.rs 가 파싱 거부를 본다.
        ("unit64", format!("x = {}", vec!["m"; 64].join("/")), Kind::Statement),
    ];
    let mut failures = Vec::new();
    for (label, s, kind) in cases {
        let ast = parse(&s, kind).unwrap();
        let tex = to_latex(&ast, &|_| false).unwrap();
        assert!(tex.chars().count() <= MAX_LENGTH);
        match latex_to_text(&tex, kind) {
            Ok(back) if back == print(&ast) && parse(&back, kind).unwrap() == ast => (),
            result => failures.push(format!("{label}: {result:?}")),
        }
    }
    assert!(failures.is_empty(), "내부 묶음 깊이:\n{}", failures.join("\n"));
}

// 결함 3: 원문 346토큰(상한512), AST깊이3인데 숨은 토큰172개가 더해져 실패.
#[test]
fn repro_internal_group_token_overhead() {
    roundtrip(&format!("f({})", vec!["x/x"; 85].join(",")), Kind::Fragment);
    let s = format!("f({})", vec!["x/x"; 86].join(","));
    roundtrip(&s, Kind::Fragment);
}

// 결함 4: 새로 지원한 escape가 짧은 유효 문자열을 가져올 수 없는 출력으로 늘린다.
#[test]
fn repro_escaped_latex_output_length() {
    roundtrip(&format!("\"{}\"", "^".repeat(227)), Kind::Fragment);
    let s = format!("\"{}\"", "^".repeat(228)); // 원문230자, 정본230자.
    let ast = parse(&s, Kind::Fragment).unwrap();
    let tex = to_latex(&ast, &|_| false).unwrap();
    assert_eq!(tex.chars().count(), 4111);
    let back = latex_to_text(&tex, Kind::Fragment);
    assert_eq!(back.as_ref().ok(), Some(&s), "self-export cannot be imported: {back:?}");
}

// 결함 5: panic으로 복구할 수 없는 종료를 주 시험 프로세스 밖에서 재현한다.
// Windows 1MiB 스레드, debug profile. 일반 libtest 기본 스택에서는 이 입력이 통과한다.
#[test]
fn repro_latex_import_stack_overflow_at_allowed_depth() {
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "isolated_worker", "--ignored", "--nocapture"])
        .env("PAD_PARSE_REVIEW_CHILD", "small-stack")
        .output().unwrap();
    assert!(result.status.success(),
        "child status={}; stderr={}", result.status, String::from_utf8_lossy(&result.stderr));
}

#[test]
#[ignore = "부모 시험에서 별도 프로세스로 호출"]
fn isolated_worker() {
    let mode = std::env::var("PAD_PARSE_REVIEW_CHILD").expect("run via parent test");
    if mode == "small-stack" {
        std::thread::Builder::new().stack_size(1024*1024).spawn(|| {
            let s = vec!["x"; 64].join("^");
            eprintln!("before parse");
            let ast = parse(&s, Kind::Fragment).unwrap();
            eprintln!("before print");
            let canonical = print(&ast);
            eprintln!("before export");
            let tex = to_latex(&ast, &|_| false).unwrap();
            assert_eq!(tex.chars().count(), 253);
            eprintln!("before import");
            assert_eq!(latex_to_text(&tex, Kind::Fragment).unwrap(), canonical);
            eprintln!("import completed");
        }).unwrap().join().unwrap();
    } else {
        let p: usize = mode.parse().unwrap();
        // 정확히511토큰. enter()가 세는 괄호와 세지 않는 거듭제곱 재귀를 혼합한다.
        let s = format!("{}{}{}", "(".repeat(p), vec!["x"; 256-p].join("^"), ")".repeat(p));
        assert!(parse(&s, Kind::Fragment).is_err());
        assert!(parse(&format!("a:={s}"), Kind::Statement).is_err());
    }
}

#[test]
fn hostile_mixed_recursion_is_rejected_without_process_abort() {
    for p in [0, 8, 16, 24, 32, 40, 48, 56, 63] {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "isolated_worker", "--ignored", "--nocapture"])
            .env("PAD_PARSE_REVIEW_CHILD", p.to_string()).output().unwrap();
        assert!(result.status.success(), "p={p}: {}, {}", result.status, String::from_utf8_lossy(&result.stderr));
    }
}

#[test]
fn all_modern_hangul_syllables_and_piece_boundaries() {
    for offset in 0..11172 {
        let l = char::from_u32(0x1100 + offset/588).unwrap();
        let v = char::from_u32(0x1161 + (offset%588)/28).unwrap();
        let t = offset%28;
        let composed = char::from_u32(0xac00 + offset).unwrap().to_string();
        let mut decomposed = format!("{l}{v}");
        if t != 0 { decomposed.push(char::from_u32(0x11a7+t).unwrap()); }
        for (a, b) in [
            (decomposed.clone(), composed.clone()),
            (format!("x_{decomposed}"), format!("x_{composed}")),
            (format!("x_{{1}}{decomposed}"), format!("x_{{1}}{composed}")),
        ] {
            assert_eq!(print(&parse(&a, Kind::Fragment).unwrap()), b, "{a:?}");
        }
        if t != 0 {
            let lv_t = format!("{}{}", char::from_u32(0xac00+offset-t).unwrap(), char::from_u32(0x11a7+t).unwrap());
            assert_eq!(print(&parse(&lv_t, Kind::Fragment).unwrap()), composed);
        }
    }
    for s in [
        "ㄱㅏ", "ㄱㅏㄱ", "\u{1100}\u{301}\u{1161}", "가\u{301}\u{11a8}",
        "\u{1100}_\u{1161}", "x_{\u{1100}}\u{1161}",
        "\u{1113}\u{1161}", "\u{1100}\u{1176}", "가\u{11c3}",
    ] {
        let ast = parse(s, Kind::Fragment).unwrap();
        assert_eq!(print(&ast), s, "must not overcompose {s:?}");
        roundtrip(s, Kind::Fragment);
    }
}

#[test]
fn short_structured_roundtrips_preserve_ast() {
    let atoms = ["x", "2", "0b10", "4i", "sum_i", "to_i", "x_α", "가", "H_{2}SO_{4}", "\"^~%_{}\\\\\"", "∞", "°C"];
    let mut count = 0;
    for a in atoms {
        for b in atoms {
            for s in [
                format!("{a}+{b}"), format!("{a}/{b}"), format!("{a}^({b})"),
                format!("[{a}, {b}]"), format!("f({a},{b})"),
                format!("sum({a}, i, 0, {b})"), format!("integral({a}, α)"),
                format!("{a} to m/(s*kg)"),
            ] {
                if parse(&s, Kind::Fragment).is_ok() {
                    roundtrip(&s, Kind::Fragment);
                    count += 2;
                }
            }
        }
    }
    assert_eq!(count, 2304);
}

#[test]
fn limits_and_utf8_error_spans() {
    let exprs = [
        vec!["x"; 65].join("^"), vec!["x"; 65].join("+"),
        format!("x{}", "!".repeat(64)), format!("{}x{}", "[".repeat(64), "]".repeat(64)),
        format!("{}x{}", "f(".repeat(64), ")".repeat(64)),
        format!("{}x{}", "sum(".repeat(64), ", i)".repeat(64)),
        format!("{}x{}", "v[".repeat(64), "]".repeat(64)),
        format!("{}x", "not ".repeat(64)), format!("{}x", "-".repeat(64)),
    ];
    for s in exprs { assert!(parse(&s, Kind::Fragment).is_err(), "{s}"); }
    let call = |n| format!("f({})", vec!["x"; n].join(","));
    assert!(parse(&call(255), Kind::Fragment).is_ok()); // 512 tokens
    assert!(parse(&call(256), Kind::Fragment).is_err()); // 514 tokens
    assert!(parse(&"x".repeat(4096), Kind::Fragment).is_ok());
    assert!(parse(&"x".repeat(4097), Kind::Fragment).is_err());

    let text = ["한", "\u{1100}\u{1161}", "\u{301}", "ㄱ", "α", "x_", "{", "}", "2", "^", "(", ")", "[", "]", "\"", "\\", "!", ":=", "\u{E000}", " "];
    let latex = ["한", "\\alpha", "\\int", "\\,", "d", "_", "{", "}", "\\text{", "\\textasciicircum{}", "\\pnum{", "2", "^", "\\frac", "\\begin{pmatrix}", "&", "\\\\", "\\end{pmatrix}", "\u{E000}", "\\foo"];
    let mut seed = 0xd0e5_5e55_1234_abcd_u64;
    let mut next = || {
        seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed as usize
    };
    for _ in 0..10_000 {
        let n = 1 + next()%20;
        let s: String = (0..n).map(|_| text[next()%text.len()]).collect();
        let tex: String = (0..n).map(|_| latex[next()%latex.len()]).collect();
        for kind in [Kind::Statement, Kind::Fragment] {
            for (input, result) in [(&s, parse(&s, kind).map(|_| ())), (&tex, latex_to_text(&tex, kind).map(|_| ()))] {
                if let Err(e) = result {
                    assert!(e.span.0 <= e.span.1 && e.span.1 <= input.len(), "{input:?}: {e}");
                    assert!(input.is_char_boundary(e.span.0) && input.is_char_boundary(e.span.1), "{input:?}: {e}");
                }
            }
        }
    }
}

