//! LaTeX 부분집합 → 패드 텍스트 — grammar.md §8 표(목록 고정, 목록 밖은 위치와 함께 오류).
//!
//! LaTeX 를 패드 텍스트로 옮기고 같은 파서로 읽는다. `\frac{…}{…}`·`^{…}` 같은 구조 묶음은
//! 보이지 않는 묶음 문자(GOPEN·GCLOSE)로 옮겨 괄호 노드를 만들지 않고, 정본 출력이 필요한 괄호만 넣는다.
use crate::latex_out::{GREEK, OPS, TEXT_WORDS};
use crate::lexer::{GCLOSE, GOPEN, Tok, ident_cont, lex};
use crate::parser::parse_src;
use crate::print::prec;
use crate::{Error, Kind, MAX_DEPTH, MAX_LATEX_LENGTH, Source, print};

type R<T> = Result<T, Error>;

#[derive(Debug, PartialEq)]
enum L {
    Cmd(String),
    Ch(char),
    Text(String),
    PNum(String),
    Begin(String),
    End(String),
}

struct LT {
    t: L,
    span: (usize, usize),
}

/// `\text` 안에서 읽기만 받는 단어 명령(§8 — MathLive 가 내는 문자열 중괄호).
const TEXT_READ: &[(char, &str)] = &[('{', "textbraceleft"), ('}', "textbraceright")];

fn greek(c: &str) -> Option<char> {
    GREEK.iter().find(|g| g.0 == c).map(|g| g.1)
}

/// 글자 원자(그리스·한글 포함, §8 가져오기 글자 규칙).
fn letter(c: char) -> bool {
    c.is_ascii_alphabetic() || (!c.is_ascii() && c != '′' && ident_cont(c))
}

fn tokenize(src: &str) -> R<Vec<LT>> {
    let cs: Vec<(usize, char)> = src.char_indices().collect();
    let off = |k: usize| cs.get(k).map_or(src.len(), |c| c.0);
    let err = |a: usize, b: usize, m: &str| Err(Error::new(m, (off(a), off(b))));
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(&(_, c)) = cs.get(i) {
        let s = i;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let t = if c == '\\' {
            i += 1;
            let Some(&(_, d)) = cs.get(i) else { return err(s, i, "`\\` 뒤에 명령이 없다") };
            if !d.is_ascii_alphabetic() {
                i += 1;
                L::Cmd(d.to_string())
            } else {
                let a = i;
                while cs.get(i).is_some_and(|x| x.1.is_ascii_alphabetic()) {
                    i += 1;
                }
                let name: String = cs[a..i].iter().map(|x| x.1).collect();
                if !matches!(name.as_str(), "text" | "pnum" | "begin" | "end") {
                    L::Cmd(name)
                } else {
                    while cs.get(i).is_some_and(|x| x.1.is_whitespace()) {
                        i += 1;
                    }
                    if cs.get(i).map(|x| x.1) != Some('{') {
                        return err(s, i, "명령 뒤에 `{` 가 와야 한다");
                    }
                    i += 1;
                    let mut v = String::new();
                    loop {
                        let Some(&(_, c)) = cs.get(i) else { return err(s, i, "`}` 로 닫히지 않았다") };
                        i += 1;
                        match c {
                            '}' => break,
                            '\\' if name == "text" => {
                                let a = i;
                                while cs.get(i).is_some_and(|x| x.1.is_ascii_alphabetic()) {
                                    i += 1;
                                }
                                let cmd: String = cs[a..i].iter().map(|x| x.1).collect();
                                match (cmd.as_str(), cs.get(i).map(|x| x.1)) {
                                    ("", Some(e @ ('{' | '}' | '%' | '&' | '#' | '$' | '_'))) => {
                                        i += 1;
                                        v.push(e);
                                    }
                                    (w, next)
                                        if let Some(&(ch, _)) = TEXT_WORDS.iter().chain(TEXT_READ).find(|t| t.1 == w) =>
                                    {
                                        // 제어 낱말 끝은 `{}` 또는 공백(LaTeX 규칙, MathLive 는 공백을 낸다).
                                        if next == Some('{') && cs.get(i + 1).map(|x| x.1) == Some('}') {
                                            i += 2;
                                        } else {
                                            while cs.get(i).is_some_and(|x| x.1 == ' ') {
                                                i += 1;
                                            }
                                        }
                                        v.push(ch);
                                    }
                                    _ => {
                                        return err(
                                            a - 1,
                                            i + 1,
                                            "\\text 안 escape 는 `\\{` `\\}` `\\%` `\\&` `\\#` `\\$` `\\_` `\\textbackslash{}` `\\textasciicircum{}` `\\textasciitilde{}` 만",
                                        );
                                    }
                                }
                            }
                            '{' | '%' | '&' | '#' | '$' | '_' | '^' | '~' | '\\' => {
                                return err(i - 1, i, "이 자리에 쓸 수 없는 LaTeX 특수 문자");
                            }
                            c if (c as u32) < 0x20 => return err(i - 1, i, "제어 문자·줄바꿈은 쓸 수 없다"),
                            c => v.push(c),
                        }
                    }
                    match name.as_str() {
                        "text" => L::Text(v),
                        "pnum" => L::PNum(v),
                        "begin" => L::Begin(v),
                        _ => L::End(v),
                    }
                }
            }
        } else if c == '%' || c == '$' {
            return err(s, s + 1, "`%`·`$` 는 `\\%`·`\\$` 로");
        } else {
            i += 1;
            L::Ch(c)
        };
        out.push(LT { t, span: (off(s), off(i)) });
    }
    Ok(out)
}

/// 토큰 하나이거나 이미 전체가 묶음이면 그대로, 아니면 보이지 않는 묶음으로 감싼다
/// (겹 묶음은 원래 식보다 깊은 재귀를 만들어 깊이 상한을 먼저 소진한다 — Sol 검토 2번).
fn wrap(s: &str) -> String {
    let whole_group = || {
        let mut d = 0usize;
        for (k, c) in s.char_indices() {
            match c {
                GOPEN => d += 1,
                GCLOSE if d > 0 => {
                    d -= 1;
                    if d == 0 {
                        return k + c.len_utf8() == s.len();
                    }
                }
                _ if d == 0 => return false,
                _ => {}
            }
        }
        false
    };
    match lex(s, true) {
        Ok(t) if t.len() == 1 => s.to_string(),
        _ if whole_group() => s.to_string(),
        _ => format!("{GOPEN}{s}{GCLOSE}"),
    }
}

fn quote(v: &str) -> String {
    print(&Source::Fragment(crate::ast::Expr::Str(v.to_string())))
}

struct Imp<'a> {
    t: &'a [LT],
    pos: usize,
    depth: usize,
    end: usize,
}

type Stop<'s> = &'s dyn Fn(&Imp) -> bool;

impl<'a> Imp<'a> {
    fn peek(&self) -> Option<&'a L> {
        self.t.get(self.pos).map(|t| &t.t)
    }
    fn at(&self, k: usize) -> Option<&'a L> {
        self.t.get(self.pos + k).map(|t| &t.t)
    }
    fn is_ch(&self, c: char) -> bool {
        self.peek() == Some(&L::Ch(c))
    }
    fn is_cmd(&self, n: &str) -> bool {
        matches!(self.peek(), Some(L::Cmd(c)) if c == n)
    }
    fn err<T>(&self, msg: impl Into<String>) -> R<T> {
        let span = self.t.get(self.pos).map_or((self.end, self.end), |t| t.span);
        Err(Error::new(msg, span))
    }
    fn expect_ch(&mut self, c: char) -> R<()> {
        if !self.is_ch(c) {
            return self.err(format!("`{c}` 가 와야 한다"));
        }
        self.pos += 1;
        Ok(())
    }
    fn expect_cmd(&mut self, n: &str) -> R<()> {
        if !self.is_cmd(n) {
            return self.err(format!("`\\{n}` 가 와야 한다"));
        }
        self.pos += 1;
        Ok(())
    }
    fn enter(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { self.err(format!("깊이 상한 {MAX_DEPTH} 을 넘음")) } else { Ok(()) }
    }

    /// `{ … }` 하나.
    fn group(&mut self) -> R<String> {
        self.expect_ch('{')?;
        // 숫자만 든 묶음(단위 지수 `^{\frac{1}{2}}` 의 분자·분모)은 AST 노드도 재귀도 아니라 깊이를 쓰지 않는다.
        let digits = (0..).take_while(|&k| matches!(self.at(k), Some(L::Ch('0'..='9')))).count();
        let deep = digits == 0 || self.at(digits) != Some(&L::Ch('}'));
        if deep {
            self.enter()?;
        }
        let s = self.seq(&|m| m.is_ch('}'))?;
        self.expect_ch('}')?;
        self.depth -= usize::from(deep);
        Ok(s)
    }

    /// `^`·`_` 뒤: `{…}` 또는 글자·숫자·그리스 하나.
    fn script(&mut self) -> R<String> {
        match self.peek() {
            Some(L::Ch('{')) => self.group(),
            Some(L::Ch(c)) if c.is_ascii_digit() || letter(*c) => {
                self.pos += 1;
                Ok(c.to_string())
            }
            Some(L::Cmd(c)) if greek(c).is_some() => {
                self.pos += 1;
                Ok(greek(c).map(String::from).unwrap_or_default())
            }
            _ => self.err("첨자·지수 자리에는 `{…}` 또는 글자 하나"),
        }
    }

    /// 리터럴 첨자 내용(이름 글자만, §3).
    fn sub_text(&mut self) -> R<String> {
        let braced = self.is_ch('{');
        self.pos += usize::from(braced);
        let mut s = String::new();
        loop {
            match self.peek() {
                Some(L::Ch(c)) if ident_cont(*c) => s.push(*c),
                Some(L::Cmd(c)) if greek(c).is_some() => s.extend(greek(c)),
                Some(L::Cmd(c)) if braced && c == "_" => s.push('_'),
                _ => break,
            }
            self.pos += 1;
            if !braced {
                break;
            }
        }
        if braced {
            self.expect_ch('}')?;
        }
        if s.is_empty() {
            return self.err("빈 첨자이거나 첨자에 이름 글자가 아닌 것이 있다");
        }
        Ok(s)
    }

    fn name_start(&self) -> bool {
        match self.peek() {
            Some(L::Ch(c)) => letter(*c),
            Some(L::Cmd(c)) => greek(c).is_some() || c == "mathrm",
            _ => false,
        }
    }

    /// 연속한 글자 원자와 그 뒤 `_{…}` 를 이름 하나로(§8).
    fn name_run(&mut self) -> R<String> {
        let (mut s, mut open) = (String::new(), 0usize);
        loop {
            match self.peek() {
                Some(L::Ch(c))
                    if letter(*c) || (!s.is_empty() && (c.is_ascii_digit() || *c == '′')) || (open > 0 && *c == '°') =>
                {
                    s.push(*c);
                    self.pos += 1;
                }
                Some(L::Cmd(c)) if greek(c).is_some() => {
                    s.extend(greek(c));
                    self.pos += 1;
                }
                Some(L::Ch('_')) if !s.is_empty() => {
                    self.pos += 1;
                    s += &format!("_{{{}}}", self.sub_text()?);
                }
                // 서체는 낱말 경계가 아니다(§8 계약 ④) — `\mathrm{a}b`·`\mathrm{N}_{…}` 도 이름 하나.
                Some(L::Cmd(c)) if c == "mathrm" && self.at(1) == Some(&L::Ch('{')) => {
                    self.pos += 2;
                    if self.is_ch('}') {
                        return self.err("빈 `\\mathrm{}`");
                    }
                    open += 1;
                }
                Some(L::Ch('}')) if open > 0 => {
                    self.pos += 1;
                    open -= 1;
                }
                _ => break,
            }
        }
        if open > 0 {
            return self.err("`\\mathrm{` 가 `}` 로 닫히지 않았다");
        }
        if s.is_empty() {
            return self.err("이름이 와야 한다");
        }
        Ok(s)
    }

    fn seq(&mut self, stop: Stop) -> R<String> {
        let mut out = String::new();
        let mut after_num = false;
        // `\degree`·`^\circ` 는 텍스트에서 이름 deg 가 되므로 이름 원자와 출처를 구별한다.
        let mut name_base = false;
        // 뒤붙이(`^`·인덱스·호출)가 걸릴 앞 피연산자의 시작, 열린 `(` 마다 그 앞 피연산자의 시작.
        let (mut operand, mut opens, mut pow, mut wraps) = (None, Vec::new(), false, 0);
        while let Some(tok) = self.peek() {
            if stop(self) {
                break;
            }
            let mut num = false;
            let mut name = false;
            let chunk = match tok {
                // 글자 앞 `.` 은 필드 접근. 숫자·범위의 점은 기존 숫자 열 처리로 보낸다.
                L::Ch('.') if self.at(1) != Some(&L::Ch('.'))
                    && !matches!(self.at(1), Some(L::Ch('0'..='9'))) => {
                    // 거듭제곱 뒤 점은 아래의 공통 뒤붙이 묶음을 거쳐 파서가 거부한다.
                    if !name_base && !pow {
                        return self.err("필드 접근 `.` 왼쪽은 이름 또는 필드 접근이어야 한다");
                    }
                    self.pos += 1;
                    if !self.name_start() {
                        return self.err("필드 키는 맨 글자 또는 `\\mathrm{이름 조각}` 이어야 한다");
                    }
                    name = true;
                    format!(".{}", self.name_run()?)
                }
                L::Ch(c) if c.is_ascii_digit() || *c == '.' => {
                    (operand, pow) = (Some(out.len()), false);
                    while let Some(L::Ch(c @ ('0'..='9' | '.'))) = self.peek() {
                        out.push(*c);
                        self.pos += 1;
                    }
                    after_num = true;
                    name_base = false;
                    out.push(' ');
                    continue;
                }
                _ if self.name_start() => {
                    let n = self.name_run()?;
                    name = matches!(lex(&n, false).as_deref(), Ok([t]) if matches!(t.tok, Tok::Ident(_) | Tok::Kw(_)));
                    // 숫자 바로 뒤 단독 i·j 는 허수 접미(§8).
                    if after_num && (n == "i" || n == "j") {
                        out.pop();
                        out += &n;
                        out.push(' ');
                        after_num = false;
                        name_base = false;
                        continue;
                    }
                    // 낱말 연산자는 글자·숫자에 붙지 않을 때만(§8 계약 ④, 리더 2026-11-03). 숫자에 붙은 `2to` 는
                    // 생략 곱 이름이어야 하나 맨 `to` 는 예약어라 이름이 될 수 없다 → 거부.
                    if after_num && matches!(n.as_str(), "to" | "and" | "or" | "xor" | "not") {
                        self.pos -= 1;
                        return self.err(format!("숫자에 붙은 `{n}` 은 연산자가 아니고 예약어라 이름도 아니다 — Space 로 끊는다"));
                    }
                    n
                }
                // `\:` 는 Space 낱말 경계(§8 계약 ④) — 글자 열은 이미 끊겼으니 간격처럼 버린다.
                L::Cmd(c) if c == "," || c == ";" || c == ":" => {
                    self.pos += 1;
                    after_num = false;
                    continue;
                }
                L::Ch('{') => wrap(&self.group()?),
                L::Ch('^') => {
                    self.pos += 1;
                    let circ = |m: &Imp, k| matches!(m.at(k), Some(L::Cmd(c)) if c == "circ");
                    if circ(self, 0) {
                        self.pos += 1;
                        "deg".into()
                    } else if self.is_ch('{') && circ(self, 1) && self.at(2) == Some(&L::Ch('}')) {
                        self.pos += 3;
                        "deg".into()
                    } else {
                        format!("^{}", wrap(&self.script()?))
                    }
                }
                L::Ch(':') => {
                    self.pos += 1;
                    self.expect_ch('=')?;
                    ":=".into()
                }
                L::Ch(c @ ('+' | '-' | '=' | '<' | '>' | '!' | ',' | ';' | '(' | ')')) => {
                    self.pos += 1;
                    c.to_string()
                }
                L::Text(v) => {
                    self.pos += 1;
                    quote(v)
                }
                L::PNum(v) => {
                    if !matches!(lex(v, false).as_deref(), Ok([t]) if matches!(t.tok, Tok::Num(_))) {
                        return self.err("\\pnum 안은 숫자 하나");
                    }
                    self.pos += 1;
                    num = true;
                    v.clone()
                }
                L::Begin(env) => self.matrix(env)?,
                L::Cmd(c) => self.command(c)?,
                _ => return self.err("§8 LaTeX 부분집합 밖"),
            };
            let index = chunk.starts_with('[') && operand.is_some();
            let field = chunk.starts_with('.') && !chunk.starts_with("..");
            let postfix = index || field || chunk == "!" || chunk.starts_with('(');
            // 닫힌 지수 뒤의 뒤붙이는 모두 거듭제곱 전체에 건다(§8 계약 ①).
            if let (true, true, Some(b)) = (postfix, pow, operand) {
                self.enter()?;
                wraps += 1;
                out.insert(b, GOPEN);
                out.truncate(out.trim_end().len());
                out.push(GCLOSE);
                out.push(' ');
            }
            pow = chunk.starts_with('^');
            // 숫자 뒤 `(` 는 호출이 아니라 생략 곱(§2.1 4행).
            let call = operand.filter(|_| !after_num);
            let start = out.len();
            operand = match chunk.as_str() {
                "(" => {
                    opens.push(call.unwrap_or(start));
                    None
                }
                ")" => Some(opens.pop().unwrap_or(start)),
                "!" => operand,
                _ if pow || index || field => operand,
                _ if chunk.starts_with('(') => call.or(Some(start)),
                "to" | "and" | "or" | "xor" | "not" | ".." => None,
                _ if chunk.starts_with(['+', '-', '=', '<', '>', ',', ';', ':', '*', '×', '≡', '!']) => None,
                _ => Some(start),
            };
            out += &chunk;
            out.push(' ');
            after_num = num;
            name_base = name;
        }
        self.depth -= wraps;
        out.truncate(out.trim_end().len());
        Ok(out)
    }

    fn command(&mut self, c: &str) -> R<String> {
        let simple = match c {
            "cdot" => "*",
            "times" => "×",
            "coloneq" => ":=",
            "equiv" => "≡",
            "to" | "rightarrow" => "->",
            "pto" => "to",
            "pbeq" => "==",
            "ne" => "!=",
            "le" => "<=",
            "ge" => ">=",
            "lnot" | "neg" => "not",
            "land" => "and",
            "lor" => "or",
            "veebar" => "xor",
            "infty" => "∞",
            "ldots" => "..",
            "%" => "%",
            "$" => "$",
            "degree" => "deg",
            _ => "",
        };
        if !simple.is_empty() {
            self.pos += 1;
            return Ok(simple.into());
        }
        let at = self.pos;
        self.pos += 1;
        Ok(match c {
            "frac" => {
                // MathLive 는 한 글자 인자를 묶지 않는다(`\frac12m`).
                let a = self.script()?;
                let b = self.script()?;
                format!("{GOPEN}{} / {}{GCLOSE}", wrap(&a), wrap(&b))
            }
            "sqrt" => {
                let n = if self.is_ch('[') {
                    self.pos += 1;
                    self.enter()?;
                    let n = self.seq(&|m| m.is_ch(']'))?;
                    self.expect_ch(']')?;
                    self.depth -= 1;
                    Some(n)
                } else {
                    None
                };
                let x = self.script()?;
                match n {
                    None => format!("sqrt({x})"),
                    Some(n) => format!("root({x}, {n})"),
                }
            }
            "left" => self.left()?,
            "pidx" => {
                let b = self.group()?;
                let i = self.group()?;
                format!("{}[{i}]", wrap(&b))
            }
            "ptr" => format!("transpose({})", self.group()?),
            // MathLive 의 `unit` 단축이 내는 `\operatorname{\mathrm{unit}}` 의 안쪽은 name_run 이 읽는다.
            "operatorname" => {
                self.expect_ch('{')?;
                let n = self.name_run()?;
                self.expect_ch('}')?;
                n
            }
            "mathrel" => {
                self.expect_ch('{')?;
                self.expect_cmd("coloneq")?;
                self.expect_ch('}')?;
                ":=".into()
            }
            "sum" | "prod" | "int" | "lim" => self.binder(c)?,
            op if OPS.contains(&op) => {
                if !(self.is_ch('(') || self.is_cmd("left")) {
                    return self.err("함수 명령 뒤에는 괄호가 와야 한다");
                }
                op.to_string()
            }
            _ => {
                self.pos = at;
                return self.err(format!("§8 LaTeX 부분집합 밖의 명령 `\\{c}`"));
            }
        })
    }

    fn left(&mut self) -> R<String> {
        self.enter()?;
        let (close, kind) = match self.peek() {
            Some(L::Ch('(')) => (L::Ch(')'), '('),
            Some(L::Ch('|')) => (L::Ch('|'), '|'),
            Some(L::Cmd(c)) if c == "lvert" => (L::Cmd("rvert".into()), '|'),
            Some(L::Cmd(c)) if c == "lbrack" => (L::Cmd("rbrack".into()), '['),
            _ => return self.err("`\\left` 뒤에는 `(`·`|`·`\\lvert`·`\\lbrack` 만"),
        };
        self.pos += 1;
        let inner = self.seq(&|m| m.is_cmd("right"))?;
        self.expect_cmd("right")?;
        if self.peek() != Some(&close) {
            return self.err("`\\right` 의 닫는 구분자가 맞지 않다");
        }
        self.pos += 1;
        self.depth -= 1;
        Ok(match kind {
            '(' => format!("({inner})"),
            '|' => format!("abs({inner})"),
            // 피연산자 뒤면 인덱스(§8 계약 ①) — 패드 파서가 자리로 가른다(§4.1).
            _ => format!("[{inner}]"),
        })
    }

    fn matrix(&mut self, env: &str) -> R<String> {
        if env != "pmatrix" && env != "bmatrix" {
            return self.err(format!("§8 부분집합 밖의 환경 `{env}`"));
        }
        self.pos += 1;
        self.enter()?;
        let (mut rows, mut row) = (Vec::new(), Vec::new());
        loop {
            let cell = self.seq(&|m| m.is_ch('&') || m.is_cmd("\\") || matches!(m.peek(), Some(L::End(_))))?;
            if cell.is_empty() {
                return self.err("빈 행렬 칸");
            }
            row.push(wrap(&cell));
            match self.peek() {
                Some(L::Ch('&')) => {}
                Some(L::Cmd(c)) if c == "\\" => rows.push(std::mem::take(&mut row).join(", ")),
                Some(L::End(e)) if e == env => {
                    rows.push(row.join(", "));
                    self.pos += 1;
                    break;
                }
                _ => return self.err(format!("`\\end{{{env}}}` 가 와야 한다")),
            }
            self.pos += 1;
        }
        self.depth -= 1;
        Ok(format!("{GOPEN}[{}]{GCLOSE}", rows.join("; ")))
    }

    /// 바인더 본문 끝(§8 표에 정의 없음 → 문장 수준 기호에서 멈추고, 본문이 곱보다 느슨하면 오류).
    fn binder_stop(&self) -> bool {
        match self.peek() {
            Some(L::Ch(c)) => matches!(c, '}' | ')' | ']' | ',' | '=' | ':' | '&'),
            Some(L::Cmd(c)) => matches!(c.as_str(), "right" | "\\" | "coloneq" | "mathrel" | "equiv" | "to" | "rightarrow" | "pto"),
            Some(L::End(_)) => true,
            _ => false,
        }
    }

    fn body(&mut self, stop: Stop) -> R<String> {
        if self.is_ch('{') {
            return self.group();
        }
        // 묶지 않은 본문만 여기서 한 겹 센다(묶은 본문은 group 이 센다 — 바인더 한 겹 = 한 번).
        self.enter()?;
        let s = self.seq(stop)?;
        self.depth -= 1;
        if s.is_empty() {
            return self.err("바인더 본문이 없다");
        }
        match parse_src(&s, Kind::Fragment, true) {
            Ok(Source::Fragment(e)) if prec(&e) >= 7 => Ok(s),
            _ => self.err("바인더 본문 범위가 모호하다 — `{…}` 로 묶어야 한다"),
        }
    }

    fn var(&self, v: &str) -> R<String> {
        match lex(v, false).as_deref() {
            Ok([t]) if matches!(t.tok, Tok::Ident(_)) => Ok(v.to_string()),
            _ => self.err(format!("바인더 변수 `{v}` 는 이름 하나여야 한다")),
        }
    }

    fn binder(&mut self, c: &str) -> R<String> {
        let (name, args) = match c {
            "sum" | "prod" => {
                self.expect_ch('_')?;
                let sub = self.script()?;
                let (v, lo) = match sub.split_once(" = ") {
                    Some((v, lo)) => (v.to_string(), Some(lo.to_string())),
                    None => (sub, None),
                };
                let hi = if self.is_ch('^') {
                    self.pos += 1;
                    Some(self.script()?)
                } else {
                    None
                };
                if lo.is_some() != hi.is_some() {
                    return self.err("합·곱의 아래 끝(`i=a`)과 위 끝(`^{b}`)은 함께 쓴다");
                }
                let v = self.var(&v)?;
                let body = self.body(&|m| m.binder_stop())?;
                let mut a = vec![body, v];
                a.extend(lo);
                a.extend(hi);
                (if c == "sum" { "sum" } else { "product" }, a)
            }
            "lim" => {
                self.expect_ch('_')?;
                let sub = self.script()?;
                let Some((v, at)) = sub.split_once(" -> ") else { return self.err("`\\lim_{x\\to a}` 꼴이어야 한다") };
                let (v, at) = (self.var(v)?, at.to_string());
                ("limit", vec![self.body(&|m| m.binder_stop())?, v, at])
            }
            _ => {
                let lo = if self.is_ch('_') {
                    self.pos += 1;
                    Some(self.script()?)
                } else {
                    None
                };
                let hi = if self.is_ch('^') {
                    self.pos += 1;
                    Some(self.script()?)
                } else {
                    None
                };
                if lo.is_some() != hi.is_some() {
                    return self.err("적분의 아래·위 끝은 함께 쓴다");
                }
                let dvar = |m: &Imp| {
                    matches!(m.at(0), Some(L::Cmd(c)) if c == ",")
                        && m.at(1) == Some(&L::Ch('d'))
                        && match m.at(2) {
                            Some(L::Ch(c)) => letter(*c),
                            Some(L::Cmd(c)) => greek(c).is_some(),
                            _ => false,
                        }
                };
                let body = self.body(&|m| dvar(m) || m.binder_stop())?;
                self.expect_cmd(",")?;
                self.expect_ch('d')?;
                let v = self.name_run()?;
                let mut a = vec![body, self.var(&v)?];
                a.extend(lo);
                a.extend(hi);
                ("integral", a)
            }
        };
        let args: Vec<String> = args.iter().map(|a| wrap(a)).collect();
        Ok(format!("{GOPEN}{name}({}){GCLOSE}", args.join(", ")))
    }
}

pub(crate) fn latex_to_text(latex: &str, kind: Kind) -> R<String> {
    // 옮긴 텍스트는 parse_src 가 정본 길이를 MAX_LENGTH 로 막는다. 여기서는 원문 LaTeX 예산만.
    let n = latex.chars().count();
    if n > MAX_LATEX_LENGTH {
        return Err(Error::new(format!("LaTeX 길이 상한 {MAX_LATEX_LENGTH} 자를 넘음({n} 자)"), (0, latex.len())));
    }
    let t = tokenize(latex)?;
    let mut im = Imp { t: &t, pos: 0, depth: 0, end: latex.len() };
    let text = im.seq(&|_| false)?;
    let whole = (0, latex.len());
    let src = parse_src(&text, kind, true).map_err(|e| {
        let shown: String = text.chars().map(|c| if c == GOPEN { '{' } else if c == GCLOSE { '}' } else { c }).collect();
        Error::new(format!("LaTeX 를 옮긴 텍스트 `{shown}` 에서: {}", e.msg), whole)
    })?;
    let out = print(&src);
    // 정본 출력이 다시 같은 텍스트로 읽혀야 한다(옮긴 구조가 패드 문법으로 못 쓰이는 경우를 막는다).
    match parse_src(&out, kind, false) {
        Ok(again) if print(&again) == out => Ok(out),
        _ => Err(Error::new(format!("옮긴 결과 `{out}` 가 패드 문법으로 다시 읽히지 않는다"), whole)),
    }
}
