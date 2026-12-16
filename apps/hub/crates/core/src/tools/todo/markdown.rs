//! 메모용 작은 마크다운 해석기 — 원본 ui/tabs/notes_markdown.py 의 `INLINE`·`inline`·`parse`·`toggle_check`(265줄 중 해석 부분).
//! 외부 패키지(정규식 포함) 없이 같은 문법만 손으로 푼다. 글자 그리기(`ItalicGlyphs`·`layout`·`draw`)는 화면(브라우저)이 한다.

/// 꾸밈 조각 `(종류, 글)` — 종류 "text"·"code"·"bold"·"italic"·"link"(원본에 없는 더함, R0726: `이름` + `\u{1f}` + `ergo://…` 링크 — `link_span`)
pub type Span = (&'static str, String);
/// 블록 `(종류, 조각들, 줄 번호)` — 종류 "text"·"h1"~"h3"·"rule"·"check"·"list"·"quote"·"code"
pub type Block = (String, Vec<Span>, usize);

fn is_ws(c: char) -> bool {
    c.is_whitespace()
}

fn run_of(c: &[char], i: usize, ch: char) -> usize {
    c[i..].iter().take_while(|x| **x == ch).count()
}

/// `(`+)(.+?)\1` — 되돌아가기(긴 따옴표부터 줄여 가며) 포함. 맞으면 (끝, 코드 글)
fn code_span(c: &[char], i: usize) -> Option<(usize, String)> {
    let max = run_of(c, i, '`');
    for n in (1..=max).rev() {
        let mut j = i + n + 1;
        while j + n <= c.len() {
            if c[j..j + n].iter().all(|x| *x == '`') {
                return Some((j + n, c[i + n..j].iter().collect()));
            }
            j += 1;
        }
    }
    None
}

/// 앱 사이 링크 주소인가 — `ergo://(note|pad|hub)/…`(앱 이름·뒤 경로 한 글자 이상). 스킴은 대소문자를 가리지 않는다. 경로 글자 규칙은 껍데기(ErgoDesigner `links.rs`)가 누를 때 따진다.
fn is_ergo_url(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    ["ergo://note/", "ergo://pad/", "ergo://hub/"].iter().any(|p| l.starts_with(p) && u.chars().count() > p.len())
}

/// `[이름](ergo://…)`·`[이름](ergo://… "이름표")`(R0726 연동 1단계 — 노트 [링크 복사] 와 패드·허브 [링크 복사] 가 만드는 꼴) → (끝, `이름\u{1f}링크`).
/// 이름의 `\[`·`\]`·`\\` 이스케이프는 풀고, 이름 안의 `[`·이름이 빈 것·ergo 가 아닌 주소(`https://…` 포함)·닫는 `)` 없음은 None — 글자 그대로 둔다. 이름표는 화면이 쓰지 않아 버린다.
fn link_span(c: &[char], i: usize) -> Option<(usize, String)> {
    let mut label = String::new();
    let mut j = i + 1;
    loop {
        match *c.get(j)? {
            '\\' => {
                label.push(*c.get(j + 1)?);
                j += 2;
            }
            ']' => break,
            '[' => return None,
            ch => {
                label.push(ch);
                j += 1;
            }
        }
    }
    if label.trim().is_empty() || c.get(j + 1) != Some(&'(') {
        return None;
    }
    let start = j + 2;
    let n = c[start..].iter().take_while(|x| !is_ws(**x) && **x != ')').count();
    let url: String = c[start..start + n].iter().collect();
    if !is_ergo_url(&url) {
        return None;
    }
    let mut k = start + n;
    let ws = c[k..].iter().take_while(|x| is_ws(**x)).count();
    if ws > 0 && c.get(k + ws) == Some(&'"') {
        let mut e = k + ws + 1;
        while *c.get(e)? != '"' {
            e += if c[e] == '\\' { 2 } else { 1 };
        }
        k = e + 1;
    }
    (c.get(k) == Some(&')')).then(|| (k + 1, format!("{label}\u{1f}{url}")))
}

/// 원본 `inline` — 한 줄을 꾸밈 조각으로 가른다
pub fn inline(text: &str) -> Vec<Span> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut start, mut i): (Vec<Span>, usize, usize) = (vec![], 0, 0);
    while i < c.len() {
        let hit: Option<(usize, Span)> = match c[i] {
            '`' => code_span(&c, i).map(|(e, s)| (e, ("code", s))),
            '*' => {
                let bold = (c.get(i + 1) == Some(&'*'))
                    .then(|| (i + 3..c.len().saturating_sub(1)).find(|j| c[*j] == '*' && c[*j + 1] == '*'))
                    .flatten()
                    .map(|j| (j + 2, ("bold", c[i + 2..j].iter().collect::<String>())));
                bold.or_else(|| {
                    let n = c[i + 1..].iter().take_while(|x| **x != '*').count();
                    (n > 0 && i + 1 + n < c.len()).then(|| (i + n + 2, ("italic", c[i + 1..i + 1 + n].iter().collect::<String>())))
                })
            }
            '\\' => (i + 1 < c.len()).then(|| (i + 2, ("text", c[i + 1].to_string()))),
            '[' => link_span(&c, i).map(|(e, s)| (e, ("link", s))),
            _ => None,
        };
        match hit {
            Some((end, span)) => {
                if i > start {
                    out.push(("text", c[start..i].iter().collect()));
                }
                out.push(span);
                i = end;
                start = end;
            }
            None => i += 1,
        }
    }
    if start < c.len() {
        out.push(("text", c[start..].iter().collect()));
    }
    out
}

/// 울타리 줄 `^\s*(`{3,}|~{3,})(.*)$` → (울타리 글자, 길이, 뒷글)
fn fence_of(line: &str) -> Option<(char, usize, String)> {
    let c: Vec<char> = line.chars().collect();
    let s = c.iter().take_while(|x| is_ws(**x)).count();
    let ch = *c.get(s)?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let n = run_of(&c, s, ch);
    (n >= 3).then(|| (ch, n, c[s + n..].iter().collect()))
}

fn rest_after_ws(c: &[char], from: usize) -> String {
    let n = c[from..].iter().take_while(|x| is_ws(**x)).count();
    c[from + n..].iter().collect()
}

/// `^\s*-\s+\[([ xX])\]\s*(.*)$` → (괄호 안 글자 자리, 글자, 뒷글)
fn check_of(c: &[char]) -> Option<(usize, char, String)> {
    let mut i = c.iter().take_while(|x| is_ws(**x)).count();
    if c.get(i) != Some(&'-') {
        return None;
    }
    i += 1;
    let w = c[i..].iter().take_while(|x| is_ws(**x)).count();
    if w == 0 {
        return None;
    }
    i += w;
    if c.get(i) != Some(&'[') || c.get(i + 2) != Some(&']') || !matches!(c.get(i + 1), Some(' ' | 'x' | 'X')) {
        return None;
    }
    // R0726: `[x](ergo:…)` 는 앱 사이 링크 문법이지 체크 칸이 아니다(원본은 체크로 읽었으나 링크 조각이 생기면서 어긋남 — docs/tools/todo.md). 그 밖의 `(` 는 원본대로 체크 줄
    if c[i + 3..].iter().take(6).collect::<String>().eq_ignore_ascii_case("(ergo:") {
        return None;
    }
    Some((i + 1, c[i + 1], rest_after_ws(c, i + 3)))
}

/// `^\s*(-|\d+\.)\s+(.*)$` → (표지, 뒷글). `\d` 는 아스키 숫자만(원본은 유니코드 숫자도 — 차이는 docs/tools/todo.md)
fn list_of(c: &[char]) -> Option<(String, String)> {
    let i = c.iter().take_while(|x| is_ws(**x)).count();
    let (mark, after): (String, usize) = if c.get(i) == Some(&'-') {
        ("-".into(), i + 1)
    } else {
        let d = c[i..].iter().take_while(|x| x.is_ascii_digit()).count();
        if d == 0 || c.get(i + d) != Some(&'.') {
            return None;
        }
        (c[i..i + d + 1].iter().collect(), i + d + 1)
    };
    let w = c[after..].iter().take_while(|x| is_ws(**x)).count();
    (w > 0).then(|| (mark, c[after + w..].iter().collect()))
}

/// `^(#{1,3})\s+(.*)$`
fn heading_of(c: &[char]) -> Option<(usize, String)> {
    let n = run_of(c, 0, '#');
    if !(1..=3).contains(&n) {
        return None;
    }
    let w = c[n..].iter().take_while(|x| is_ws(**x)).count();
    (w > 0).then(|| (n, c[n + w..].iter().collect()))
}

fn is_rule(line: &str) -> bool {
    let t = line.trim_matches(is_ws);
    let mut it = t.chars();
    match it.next() {
        Some(f @ ('-' | '*' | '_')) => t.chars().count() >= 3 && t.chars().all(|x| x == f),
        _ => false,
    }
}

/// 원본 `parse` — 블록 목록. 닫히지 않은 코드 블록도 글을 잃지 않는다. `None`/빈 글 = `[("text", [])]`
pub fn parse(text: &str) -> Vec<Block> {
    let mut result: Vec<Block> = vec![];
    let mut fence: Option<(char, usize)> = None;
    for (number, line) in text.replace("\r\n", "\n").split('\n').enumerate() {
        let f = fence_of(line);
        if let Some((fc, fl)) = fence {
            match &f {
                Some((ch, n, rest)) if *ch == fc && *n >= fl && rest.trim_matches(is_ws).is_empty() => fence = None,
                _ => result.push(("code".into(), vec![("code", line.to_string())], number)),
            }
            continue;
        }
        if let Some((ch, n, _)) = f {
            fence = Some((ch, n));
            continue;
        }
        let c: Vec<char> = line.chars().collect();
        let (kind, content): (String, String) = if let Some((n, rest)) = heading_of(&c) {
            (format!("h{n}"), rest)
        } else if is_rule(line) {
            ("rule".into(), String::new())
        } else if let Some((_, ch, rest)) = check_of(&c) {
            ("check".into(), format!("{}{rest}", if ch.eq_ignore_ascii_case(&'x') { "☑ " } else { "☐ " }))
        } else if let Some((mark, rest)) = list_of(&c) {
            ("list".into(), format!("{} {rest}", if mark == "-" { "•".to_string() } else { mark }))
        } else if let Some(q) = line.strip_prefix('>') {
            ("quote".into(), q.trim_start_matches(is_ws).to_string())
        } else {
            ("text".into(), line.to_string())
        };
        result.push((kind, inline(&content), number));
    }
    result
}

/// 원본 `toggle_check` — 원문 줄의 괄호 안 한 글자만 바꾼다. 줄 끝·공백·나머지 본문 보존. 체크 줄이 아니면 그대로
pub fn toggle_check(text: &str, line: usize) -> String {
    if !parse(text).iter().any(|(k, _, n)| k == "check" && *n == line) {
        return text.to_string();
    }
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let Some(l) = lines.get_mut(line) else { return text.to_string() };
    let mut c: Vec<char> = l.chars().collect();
    if let Some((at, ch, _)) = check_of(&c) {
        c[at] = if ch == ' ' { 'x' } else { ' ' };
        *l = c.into_iter().collect();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    //! 원본 tests/test_drawbom_v1200_canvas.py(markdown 두 시험)·v1210_interaction.py(`toggle_check` 줄 구분) 와 같은 입력·기대값
    use super::*;

    fn kinds(p: &[Block]) -> Vec<&str> {
        p.iter().map(|b| b.0.as_str()).collect()
    }
    fn t(k: &'static str, s: &str) -> Span {
        (k, s.to_string())
    }

    #[test]
    fn golden_markdown_each_element() {
        let source = "# 제목\n## 중제목\n### 소제목\n**굵게** *기울임* `코드`\n- 항목\n1. 번호\n- [ ] 할 일\n- [x] 완료\n```py\nx = 1\n```\n> 인용\n---";
        let p = parse(source);
        assert_eq!(kinds(&p), ["h1", "h2", "h3", "text", "list", "list", "check", "check", "code", "quote", "rule"]);
        assert_eq!(p[3].1, vec![t("bold", "굵게"), t("text", " "), t("italic", "기울임"), t("text", " "), t("code", "코드")]);
        assert_eq!(p[7].1, vec![t("text", "☑ 완료")]);
        assert_eq!(p[4].1, vec![t("text", "• 항목")]);
        assert_eq!(p[5].1, vec![t("text", "1. 번호")]);
    }

    #[test]
    fn edge_markdown_unclosed_escape_unicode_and_hostile_input() {
        assert_eq!(parse("```\n**그대로**").iter().map(|b| (b.0.clone(), b.1.clone())).collect::<Vec<_>>(), vec![("code".to_string(), vec![t("code", "**그대로**")])]);
        assert_eq!(inline(r"\*별표\* **열림 <script>"), vec![t("text", "*"), t("text", "별표"), t("text", "*"), t("text", " **열림 <script>")]);
        let p = parse("");
        assert_eq!((p.len(), p[0].0.as_str(), p[0].1.len()), (1, "text", 0));
        let q = parse("안녕📝\r\n~~~~\n```\n~~~~");
        assert_eq!((q.last().unwrap().0.as_str(), q.last().unwrap().1.clone()), ("code", vec![t("code", "```")]));
        assert!(!parse(&"*".repeat(20000)).is_empty());
    }

    #[test]
    fn edge_inline_backtick_backtrack_and_bold_vs_italic() {
        // 파이썬 정규식과 같은 되돌아가기: 긴 따옴표가 안 닫히면 짧은 따옴표로
        assert_eq!(inline("``a`"), vec![t("code", "`a")]);
        assert_eq!(inline("`` x ``"), vec![t("code", " x ")]);
        assert_eq!(inline("**a** *b*"), vec![t("bold", "a"), t("text", " "), t("italic", "b")]);
        assert_eq!(inline("***a***"), vec![t("bold", "*a"), t("text", "*")]);
        assert_eq!(inline("a * b"), vec![t("text", "a * b")]);
        assert_eq!(inline("\\"), vec![t("text", "\\")]);
    }

    #[test]
    fn edge_checkbox_unicode_line_separator() {
        for sep in ["\u{2028}", "\r"] {
            let body = format!("intro{sep}more\r\n- [ ] A\n- [ ] B\r\n");
            let want = body.replace("[ ] B", "[x] B");
            assert_eq!(toggle_check(&body, 2), want, "{sep:?}");
        }
        assert_eq!(toggle_check("- [x] a", 0), "- [ ] a");
        assert_eq!(toggle_check("글", 0), "글");
        assert_eq!(toggle_check("- [ ] a", 5), "- [ ] a");
    }

    /// R0726 결함 찾기 1회차·2회차 3: `- [x](ergo://…)` 만 링크가 든 목록 줄 — 체크 판정이 앱 사이 링크 문법만 피하고, 나머지(`- [ ](메모)`·`- [X](https://…)`)는 원본 정규식대로 체크 줄
    #[test]
    fn only_an_ergo_link_named_x_is_not_a_check_line() {
        let p = parse("- [x](ergo://hub/task/t-1)\n- [ ](ERGO://hub/task/t-2)\n- [X](https://example.com)\n- [ ](메모)\n- [x] [할 일](ergo://hub/task/t-3)\n- [x] 끝\n- [ ] (괄호 글)");
        assert_eq!(kinds(&p), ["list", "list", "check", "check", "check", "check", "check"]);
        assert!(p[0].1.iter().any(|(k, _)| *k == "link"), "{:?}", p[0].1);
        let body = "- [x](ergo://hub/task/t-1)\n- [ ] 진짜\n- [ ](메모)";
        assert_eq!(toggle_check(body, 0), body, "링크 줄은 눌러도 안 바뀐다");
        assert_eq!(toggle_check(body, 1), "- [x](ergo://hub/task/t-1)\n- [x] 진짜\n- [ ](메모)");
        assert_eq!(toggle_check(body, 2), "- [x](ergo://hub/task/t-1)\n- [ ] 진짜\n- [x](메모)", "원본처럼 체크 줄");
    }

    #[test]
    fn heading_rule_quote_forms() {
        let p = parse("#### 넷\n#   셋 아님아님\n---\n***\n_ _ _\n>인용\n  - 안쪽 항목\n10. 열");
        assert_eq!(kinds(&p), ["text", "h1", "rule", "rule", "text", "quote", "list", "list"]);
        assert_eq!(p[1].1, vec![t("text", "셋 아님아님")]);
        assert_eq!(p[7].1, vec![t("text", "10. 열")]);
    }

    /// R0726: `[이름](ergo://…)` 만 링크 조각이 된다 — 원본 문법의 다른 입력은 그대로(위 시험들), 모양이 어긋나면 글자 그대로
    #[test]
    fn ergo_links_become_link_spans_and_everything_else_stays_text() {
        let l = |label: &str, url: &str| t("link", &format!("{label}\u{1f}{url}"));
        assert_eq!(inline("[축 › 하중](ergo://note/%EC%B6%95.md#h) 끝"), vec![l("축 › 하중", "ergo://note/%EC%B6%95.md#h"), t("text", " 끝")]);
        assert_eq!(inline("앞 [d = 42.3 mm](ergo://pad/a.odpad#r12 \"패드 2026-12-04\") 뒤"), vec![t("text", "앞 "), l("d = 42.3 mm", "ergo://pad/a.odpad#r12"), t("text", " 뒤")], "이름표는 버린다");
        assert_eq!(inline("[할 일: 발주](ERGO://hub/task/t-1)"), vec![l("할 일: 발주", "ERGO://hub/task/t-1")]);
        assert_eq!(inline("**[굵은](ergo://hub/memo/m1)**"), vec![t("bold", "[굵은](ergo://hub/memo/m1)")], "꾸밈 안은 풀지 않는다(원본 문법 그대로)");
        assert_eq!(inline("[a \\[b\\] \\\\c](ergo://note/x.md)"), vec![l("a [b] \\c", "ergo://note/x.md")], "이름의 이스케이프를 푼다");
        for bad in [
            "[글](https://example.com)",
            "[글](ergo://viewer/a.dwg)",
            "[글](ergo://note)",
            "[글](ergo://note/)",
            "[글](ergo:foo)",
            "[](ergo://note/a.md)",
            "[ ](ergo://note/a.md)",
            "[a [b]](ergo://note/a.md)",
            "[글](ergo://note/a.md",
            "[글](ergo://note/a.md \"이름표)",
            "[글] (ergo://note/a.md)",
            "[글]",
            "[글](ergo://note/a b.md)",
            "[글",
        ] {
            assert!(inline(bad).iter().all(|(k, _)| *k != "link"), "{bad}: {:?}", inline(bad));
            assert_eq!(inline(bad).iter().map(|(_, s)| s.as_str()).collect::<String>().replace('\u{1f}', ""), bad, "글을 잃지 않는다");
        }
        // 줄 종류 안에서도(목록·인용·제목) 링크가 된다. 체크 줄의 [ ] 는 링크가 아니다
        let p = parse("- [이름](ergo://hub/task/a)\n> [인용](ergo://note/b.md)\n- [ ] 할 일 [x](ergo://pad/c.odpad)");
        assert_eq!(p[0].1, vec![t("text", "• "), l("이름", "ergo://hub/task/a")]);
        assert_eq!(p[1].1, vec![l("인용", "ergo://note/b.md")]);
        assert_eq!(p[2].0, "check");
        assert_eq!(p[2].1, vec![t("text", "☐ 할 일 "), l("x", "ergo://pad/c.odpad")]);
    }
}
