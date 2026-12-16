//! 렉서 — grammar.md §1·§6·§10(lexer 절).
use crate::ast::{Name, Piece};
use crate::{Error, MAX_TOKENS};
// 이름 조각 NFC(§6·§12-11) — 호환 자모(ㄱ~ㅣ)는 NFC 가 합치지 않는다.
use unicode_normalization::UnicodeNormalization;

/// LaTeX 가져오기 전용 보이지 않는 묶음(구조 그룹 `\frac{…}` 등). 사용자 텍스트에서는 오류 문자다.
pub(crate) const GOPEN: char = '\u{E000}';
pub(crate) const GCLOSE: char = '\u{E001}';

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tok {
    Num(String),
    Imag(String, char),
    Str(String),
    Ident(Name),
    Special(String),
    Inf,
    Kw(Kw),
    Def,
    Global,
    Eq,
    Arrow,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    DotDot,
    Dot,
    Caret,
    Star,
    Slash,
    Cross,
    Plus,
    Minus,
    Bang,
    LParen,
    RParen,
    LBrack,
    RBrack,
    Comma,
    Semi,
    GOpen,
    GClose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kw {
    To,
    And,
    Or,
    Not,
    Xor,
    Unit,
    Clear,
    /// 호출 자리에서만 허용하는 `if`(§1).
    If,
    /// `otherwise` — P3 예약만(§1).
    Reserved,
    Sum,
    Product,
    Integral,
    Limit,
}

pub(crate) struct Token {
    pub tok: Tok,
    pub span: (usize, usize),
}

pub(crate) fn ident_start(c: char) -> bool {
    unicode_ident::is_xid_start(c)
}

/// `ident_cont = (XID_Continue - "_" - "·" - U+0387) | "′"`(§6).
pub(crate) fn ident_cont(c: char) -> bool {
    (unicode_ident::is_xid_continue(c) && !matches!(c, '_' | '·' | '\u{0387}')) || c == '′'
}

fn keyword(s: &str) -> Option<Kw> {
    Some(match s {
        "to" => Kw::To,
        "and" => Kw::And,
        "or" => Kw::Or,
        "not" => Kw::Not,
        "xor" => Kw::Xor,
        "unit" => Kw::Unit,
        "clear" => Kw::Clear,
        "if" => Kw::If,
        "otherwise" => Kw::Reserved,
        "sum" => Kw::Sum,
        "product" => Kw::Product,
        "integral" => Kw::Integral,
        "limit" => Kw::Limit,
        _ => return None,
    })
}

struct Lx<'a> {
    src: &'a str,
    cs: Vec<(usize, char)>,
    i: usize,
}

impl Lx<'_> {
    fn at(&self, k: usize) -> Option<char> {
        self.cs.get(k).map(|c| c.1)
    }
    fn off(&self, k: usize) -> usize {
        self.cs.get(k).map_or(self.src.len(), |c| c.0)
    }
    fn err<T>(&self, a: usize, b: usize, msg: impl Into<String>) -> Result<T, Error> {
        Err(Error::new(msg, (self.off(a), self.off(b))))
    }
    fn text(&self, a: usize, b: usize) -> String {
        self.src[self.off(a)..self.off(b)].to_string()
    }
    fn digits(&mut self) {
        while self.at(self.i).is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
    }

    fn number(&mut self) -> Result<Tok, Error> {
        let s = self.i;
        if self.at(s) == Some('0')
            && let Some(r @ ('x' | 'b' | 'o')) = self.at(s + 1)
        {
            let ok = |c: char| match r {
                'x' => c.is_ascii_hexdigit(),
                'b' => matches!(c, '0' | '1'),
                _ => matches!(c, '0'..='7'),
            };
            self.i = s + 2;
            while self.at(self.i).is_some_and(ok) {
                self.i += 1;
            }
            if self.i == s + 2 {
                return self.err(s, s + 2, "진법 접두 뒤에 숫자가 없다");
            }
            return self.suffix(self.text(s, self.i), true);
        }
        self.digits();
        if self.at(self.i) == Some('.') && self.at(self.i + 1).is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
            self.digits();
        }
        if matches!(self.at(self.i), Some('e' | 'E')) {
            let k = self.i + 1 + usize::from(matches!(self.at(self.i + 1), Some('+' | '-')));
            if self.at(k).is_some_and(|c| c.is_ascii_digit()) {
                self.i = k;
                self.digits();
            }
        }
        let mut text = self.text(s, self.i);
        if text.starts_with('.') {
            text.insert(0, '0');
        }
        self.suffix(text, false)
    }

    fn suffix(&mut self, text: String, radix: bool) -> Result<Tok, Error> {
        if let Some(c @ ('i' | 'j')) = self.at(self.i)
            && !self.at(self.i + 1).is_some_and(ident_cont)
        {
            self.i += 1;
            return Ok(Tok::Imag(text, c));
        }
        // 식별자 시작(`0x1Fg`)은 생략 곱 경계(§2.1·§12-13), 그 밖 이름 글자(`0b102`)는 잘못된 진법 숫자.
        if radix && self.at(self.i).is_some_and(|c| ident_cont(c) && !ident_start(c)) {
            return self.err(self.i, self.i + 1, "진법 숫자에 쓸 수 없는 글자");
        }
        Ok(Tok::Num(text))
    }

    fn string(&mut self) -> Result<Tok, Error> {
        let s = self.i;
        self.i += 1;
        let mut v = String::new();
        loop {
            let Some(c) = self.at(self.i) else {
                return self.err(s, self.i, "문자열이 닫히지 않았다");
            };
            self.i += 1;
            match c {
                '"' => return Ok(Tok::Str(v)),
                '\\' => {
                    let e = self.at(self.i);
                    self.i += 1;
                    match e {
                        Some('"') => v.push('"'),
                        Some('\\') => v.push('\\'),
                        Some('n') => v.push('\n'),
                        Some('t') => v.push('\t'),
                        Some('u') if self.at(self.i) == Some('{') => {
                            let a = self.i + 1;
                            let mut k = a;
                            while self.at(k).is_some_and(|c| c.is_ascii_hexdigit()) {
                                k += 1;
                            }
                            let ch = (k > a && self.at(k) == Some('}'))
                                .then(|| u32::from_str_radix(&self.text(a, k), 16).ok())
                                .flatten()
                                .and_then(char::from_u32);
                            let Some(ch) = ch else {
                                return self.err(self.i - 2, k + 1, "잘못된 `\\u{…}` escape");
                            };
                            v.push(ch);
                            self.i = k + 1;
                        }
                        _ => return self.err(self.i - 2, self.i, "허용되지 않는 escape(`\\\" \\\\ \\n \\t \\u{…}` 만)"),
                    }
                }
                c if (c as u32) < 0x20 => return self.err(self.i - 1, self.i, "문자열 안 제어 문자·줄바꿈은 escape 로"),
                c => v.push(c),
            }
        }
    }

    fn base(&mut self) -> String {
        let a = self.i;
        self.i += 1;
        while self.at(self.i).is_some_and(ident_cont) {
            self.i += 1;
        }
        self.text(a, self.i).nfc().collect()
    }

    fn ident(&mut self, field_key: bool) -> Result<Tok, Error> {
        let s = self.i;
        let mut pieces = vec![Piece { sub: false, text: self.base() }];
        while self.at(self.i) == Some('_') {
            let u = self.i;
            self.i += 1;
            let braced = self.at(self.i) == Some('{');
            self.i += usize::from(braced);
            let a = self.i;
            // 첨자 안의 `_` 는 첨자 글자(§12-16) — 첨자는 잇달아 둘 수 없다.
            while self.at(self.i).is_some_and(|c| ident_cont(c) || c == '_') {
                self.i += 1;
            }
            if self.i == a {
                return self.err(u, self.i + 1, "빈 첨자");
            }
            if self.at(a) == Some('_') || self.at(self.i - 1) == Some('_') {
                return self.err(u, self.i, "첨자가 `_` 로 시작하거나 끝난다");
            }
            pieces.push(Piece { sub: true, text: self.text(a, self.i).nfc().collect() });
            if braced {
                if self.at(self.i) != Some('}') {
                    return self.err(u, self.i + 1, "첨자 `_{…}` 가 `}` 로 닫히지 않았다");
                }
                self.i += 1;
                if self.at(self.i).is_some_and(ident_start) {
                    pieces.push(Piece { sub: false, text: self.base() });
                } else if self.at(self.i) == Some('_') {
                    return self.err(u, self.i + 1, "첨자는 잇달아 둘 수 없다(§12-16) — 사이에 본문 글자가 와야 한다");
                }
            }
        }
        // 이름은 조각 배열 전체(§3·§7) — `sum_i`·`to_i` 는 예약어가 아닌 다른 이름.
        match (pieces.len(), keyword(&pieces[0].text)) {
            _ if field_key => Ok(Tok::Ident(Name(pieces))),
            (1, Some(Kw::Reserved)) => self.err(s, self.i, "`otherwise` 는 P3 예약어입니다. `if`는 호출 꼴로만 쓸 수 있습니다"),
            (1, Some(k)) => Ok(Tok::Kw(k)),
            _ => Ok(Tok::Ident(Name(pieces))),
        }
    }
}

pub(crate) fn lex(src: &str, groups: bool) -> Result<Vec<Token>, Error> {
    let mut lx = Lx { src, cs: src.char_indices().collect(), i: 0 };
    let (mut out, mut seen) = (Vec::new(), 0usize);
    while let Some(c) = lx.at(lx.i) {
        let s = lx.i;
        let next = lx.at(s + 1);
        let tok = if matches!(c, ' ' | '\t' | '\n' | '\r') {
            lx.i += 1;
            continue;
        } else if c.is_ascii_digit() || (c == '.' && next.is_some_and(|d| d.is_ascii_digit())) {
            lx.number()?
        } else if c == '"' {
            lx.string()?
        } else if c == '°' || (c == 'Δ' && next == Some('°')) {
            lx.i += if c == 'Δ' { 2 } else { 1 };
            while lx.at(lx.i).is_some_and(ident_cont) {
                lx.i += 1;
            }
            Tok::Special(lx.text(s, lx.i))
        } else if ident_start(c) {
            lx.ident(out.last().is_some_and(|t: &Token| t.tok == Tok::Dot))?
        } else {
            let two = |a: char, b: Tok, one: Tok| if next == Some(a) { (2, b) } else { (1, one) };
            let (n, t) = match c {
                ':' if next == Some(':') && lx.at(s + 2) == Some('=') => (3, Tok::Global),
                ':' if next == Some('=') => (2, Tok::Def),
                '=' => two('=', Tok::EqEq, Tok::Eq),
                '!' => two('=', Tok::Ne, Tok::Bang),
                '<' => two('=', Tok::Le, Tok::Lt),
                '>' => two('=', Tok::Ge, Tok::Gt),
                '-' => two('>', Tok::Arrow, Tok::Minus),
                '.' if next == Some('.') => (2, Tok::DotDot),
                '.' => (1, Tok::Dot),
                '≔' => (1, Tok::Def),
                '≡' => (1, Tok::Global),
                '→' => (1, Tok::Arrow),
                '≠' => (1, Tok::Ne),
                '≤' => (1, Tok::Le),
                '≥' => (1, Tok::Ge),
                '…' => (1, Tok::DotDot),
                '·' | '*' => (1, Tok::Star),
                '×' => (1, Tok::Cross),
                '∞' => (1, Tok::Inf),
                '%' | '$' => (1, Tok::Special(c.to_string())),
                '^' => (1, Tok::Caret),
                '/' => (1, Tok::Slash),
                '+' => (1, Tok::Plus),
                '(' => (1, Tok::LParen),
                ')' => (1, Tok::RParen),
                '[' => (1, Tok::LBrack),
                ']' => (1, Tok::RBrack),
                ',' => (1, Tok::Comma),
                ';' => (1, Tok::Semi),
                GOPEN if groups => (1, Tok::GOpen),
                GCLOSE if groups => (1, Tok::GClose),
                ':' => return lx.err(s, s + 1, "`:` 하나는 연산자가 아니다(`:=`)"),
                _ => return lx.err(s, s + 1, format!("쓸 수 없는 문자 `{c}`")),
            };
            lx.i += n;
            t
        };
        // 보이지 않는 묶음(LaTeX 가져오기 내부 표시)은 원문 토큰이 아니므로 세지 않는다.
        seen += usize::from(!matches!(tok, Tok::GOpen | Tok::GClose));
        out.push(Token { tok, span: (lx.off(s), lx.off(lx.i)) });
        if seen > MAX_TOKENS {
            return lx.err(s, lx.i, format!("토큰 상한 {MAX_TOKENS} 개를 넘음"));
        }
    }
    Ok(out)
}
