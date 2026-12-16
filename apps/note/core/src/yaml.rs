//! 머리말(frontmatter)·odb 가 함께 쓰는 작은 데이터 전용 YAML 부분집합 — 옛 `web/js/db/yaml.js` 의 Rust 판(R0625 3단계 둘째 묶음).
//! 범용 YAML 크레이트가 아니다: 받는 범위·따옴표·줄바꿈·오류 글을 옛 JS 와 똑같이 지킨다(사용자 노트 머리말이 조용히 바뀌지 않게).
//! 위치(`splitMapping` 의 colon 자리 따위)는 안에서는 바이트, 밖으로 나갈 때만 UTF-16(`jsstr::utf16_at`).

use std::collections::HashSet;

use crate::jsstr::{is_letter, is_number, number_to_string, trim, trim_end, utf16_len};
use crate::merge3::{is_js_space, quote, read_string};

/// 값. JS 쪽 값(null·참거짓·수·글·목록·객체)과 같은 모양. `Undef`·`Opaque`·`Hole` 은 읽기에서 나오지 않고
/// 쓰기 쪽이 JS 에서 받은 값(undefined, 함수·Date 같은 못 옮기는 값, 구멍 난 배열의 빈 자리)을 담을 때만 쓴다.
/// `Hole` 은 `[, "a"]` 의 빈 자리 — 옛 `every`·`map` 이 건너뛰던 자리라 검사는 통과하고 JSON 은 null, 속성 줄에서는 빈 칸이 된다.
#[derive(Clone, Debug)]
pub enum Y {
    Null,
    Undef,
    Hole,
    Opaque,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<Y>),
    Map(Vec<(String, Y)>),
}

/// 옛 `YamlError`: 메시지 앞에 `N행: ` 이 붙는다(행이 0·없으면 안 붙음)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YErr {
    pub msg: String,
    pub line: Option<usize>,
}

impl YErr {
    fn new(msg: &str, line: Option<usize>) -> YErr {
        YErr { msg: msg.to_string(), line }
    }

    /// 옛 `YamlError.message`
    pub fn message(&self) -> String {
        match self.line {
            Some(l) if l != 0 => format!("{l}행: {}", self.msg),
            _ => self.msg.clone(),
        }
    }
}

type R<T> = Result<T, YErr>;

pub const SOURCE_MAX: usize = 262_144;

/// 속성 이름 검사(옛 `assertKey`)
pub fn assert_key(key: &str, line: Option<usize>) -> R<()> {
    if key.is_empty() || key.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
        return Err(YErr::new("속성 이름은 비어 있지 않은 한 줄 문자열이어야 해요.", line));
    }
    if matches!(key, "__proto__" | "prototype" | "constructor" | "<<") {
        return Err(YErr { msg: format!("허용하지 않는 속성 이름이에요: {key}"), line });
    }
    Ok(())
}

/// 키 자리에 온 값 → 이름(글이 아니면 옛 `assertKey` 처럼 거절)
fn assert_key_y(v: Y, line: Option<usize>) -> R<String> {
    match v {
        Y::Str(s) => assert_key(&s, line).map(|()| s),
        _ => Err(YErr::new("속성 이름은 비어 있지 않은 한 줄 문자열이어야 해요.", line)),
    }
}

fn float_full(s: &str) -> bool {
    // [-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)(?:[eE][-+]?[0-9]+)?  (전체 일치)
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    let digits = |i: &mut usize| {
        let from = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > from
    };
    if b.get(i) == Some(&b'.') {
        i += 1;
        if !digits(&mut i) {
            return false;
        }
    } else {
        if !digits(&mut i) {
            return false;
        }
        if b.get(i) == Some(&b'.') {
            i += 1;
            digits(&mut i);
        }
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if !digits(&mut i) {
            return false;
        }
    }
    i == b.len()
}

/// YAML 1.2 코어 스키마에서 글이 아닌 것(null·참거짓·정수·부동소수)으로 읽히는 무인용 낱말 — https://yaml.org/spec/1.2.2/#1032-tag-resolution
fn core_non_string(s: &str) -> bool {
    if matches!(s, "null" | "Null" | "NULL" | "~" | "true" | "True" | "TRUE" | "false" | "False" | "FALSE") {
        return true;
    }
    if let Some(r) = s.strip_prefix("0o") {
        if !r.is_empty() && r.bytes().all(|c| (b'0'..=b'7').contains(&c)) {
            return true;
        }
    }
    if let Some(r) = s.strip_prefix("0x") {
        if !r.is_empty() && r.bytes().all(|c| c.is_ascii_hexdigit()) {
            return true;
        }
    }
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    if matches!(unsigned.strip_prefix('.'), Some("inf" | "Inf" | "INF")) {
        return true;
    }
    if matches!(s, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    float_full(s)
}

pub fn core_string(s: &str) -> bool {
    !core_non_string(s)
}

/// 머리말 키 글(무인용으로 다시 읽어도 같은 글일 때만 따옴표 없이)
pub fn key_text(k: &str) -> String {
    let mut chars = k.chars();
    let plain = chars.next().is_some_and(|c| is_letter(c) || c == '_')
        && chars.all(|c| is_letter(c) || is_number(c) || matches!(c, '_' | ' ' | '-'))
        && !k.ends_with(' ')
        && core_string(k);
    if plain {
        k.to_string()
    } else {
        let mut out = String::new();
        quote(k, &mut out);
        out
    }
}

/// 따옴표·이스케이프·중첩 흐름 모음을 #·:·, 보다 먼저 알아본다. visit 가 true 를 돌려주면 거기서 멈추고 그 자리(바이트)를 돌려준다
/// 노트마다 줄마다 불리는 길목이라 바이트로 훑고 ASCII 가 아닌 글자만 디코드한다
fn scan(text: &str, mut visit: impl FnMut(char, usize, i32) -> bool) -> Option<usize> {
    let b = text.as_bytes();
    let mut quote = 0u8;
    let mut depth = 0i32;
    let mut token_start = true;
    let mut first = true;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let (ch, len) = if c < 0x80 {
            (c as char, 1)
        } else {
            let ch = text[i..].chars().next().unwrap_or('\u{fffd}');
            (ch, ch.len_utf8())
        };
        let here = i;
        i += len;
        if quote != 0 {
            if quote == b'"' && c == b'\\' {
                // 다음 글자 하나를 건너뛴다(코드 단위가 아니라 글자 하나 — 옛 `i++` 는 UTF-16 한 단위지만 이스케이프 다음 글자가 서로게이트 쌍의 앞이면 뒤 단위가 따옴표일 수 없어 결과가 같다)
                if let Some(next) = text[i..].chars().next() {
                    i += next.len_utf8();
                }
                continue;
            }
            if c == quote {
                if quote == b'\'' && b.get(i) == Some(&b'\'') {
                    i += 1;
                    continue;
                }
                quote = 0;
            }
            continue;
        }
        if (c == b'"' || c == b'\'') && token_start {
            quote = c;
            token_start = false;
            first = false;
            continue;
        }
        if visit(ch, here, depth) {
            return Some(here);
        }
        if ch == '[' || ch == '{' {
            depth += 1;
        }
        if ch == ']' || ch == '}' {
            depth -= 1;
        }
        if !is_js_space(ch) {
            token_start = matches!(ch, ':' | '[' | '{' | ',') || ch == '-' && first;
            first = false;
        }
    }
    None
}

/// 빈칸 앞의 # 부터 줄 끝까지 지운 글
pub fn strip_comment(text: &str) -> &str {
    if !text.contains('#') {
        return text; // 주석 표지가 없으면 훑을 것 없음
    }
    match scan(text, |ch, i, _| ch == '#' && (i == 0 || text[..i].chars().next_back().is_some_and(is_js_space))) {
        Some(i) => &text[..i],
        None => text,
    }
}

/// `이름: 값` 쪼개기 → (이름, 값, 콜론 바이트 자리). 이름·값은 앞뒤 빈칸 없이
pub fn split_mapping(text: &str, flow: bool) -> Option<(&str, &str, usize)> {
    if !text.contains(':') {
        return None;
    }
    let i = scan(text, |ch, i, depth| ch == ':' && depth == 0 && (flow || i + 1 == text.len() || text[i + 1..].chars().next().is_some_and(is_js_space)))?;
    Some((trim(&text[..i]), trim(&text[i + 1..]), i))
}

fn parts(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    scan(text, |ch, i, depth| {
        if ch == ',' && depth == 0 {
            out.push(trim(&text[start..i]));
            start = i + 1;
        }
        false
    });
    out.push(trim(&text[start..]));
    out
}

fn depth_err(line: Option<usize>) -> YErr {
    YErr::new("값의 중첩이 너무 깊어요.", line)
}

/// 값 하나 읽기(옛 `parseScalar`)
pub fn parse_scalar(raw: &str, line: Option<usize>, depth: u32) -> R<Y> {
    if depth > 32 {
        return Err(depth_err(line));
    }
    let s = trim(strip_comment(raw));
    if s.is_empty() || s == "~" || s == "null" {
        return Ok(Y::Null);
    }
    let first = s.chars().next().unwrap_or(' ');
    if matches!(first, '&' | '*' | '!' | '|' | '>' | '@' | '`' | '%') || s == "---" || s == "..." {
        return Err(YErr::new("앵커·별칭·태그·여러 줄 값은 지원하지 않아요.", line));
    }
    if first == '"' {
        let mut i = 0;
        // JSON.parse(s) — 글 하나가 s 전체여야 한다(뒤에 빈칸은 이미 다듬어 없다)
        if let Some(v) = read_string(s, &mut i) {
            if i == s.len() {
                return Ok(Y::Str(v));
            }
        }
        return Err(YErr::new("큰따옴표 문자열을 확인해 주세요(JSON 이스케이프를 사용해요).", line));
    }
    if first == '\'' {
        return single_quoted(s).map(Y::Str).ok_or_else(|| YErr::new("작은따옴표 문자열을 확인해 주세요.", line));
    }
    if first == '[' || first == '{' {
        let array = first == '[';
        if !s.ends_with(if array { ']' } else { '}' }) {
            return Err(YErr::new("대괄호 또는 중괄호가 닫히지 않았어요.", line));
        }
        let body = trim(&s[1..s.len() - 1]);
        let mut values = if body.is_empty() { Vec::new() } else { parts(body) };
        if values.last() == Some(&"") {
            values.pop(); // YAML permits a trailing comma.
        }
        if values.iter().any(|v| v.is_empty()) {
            return Err(YErr::new("쉼표 사이에 값이 빠졌어요.", line));
        }
        if array {
            return values.iter().map(|v| parse_scalar(v, line, depth + 1)).collect::<R<Vec<Y>>>().map(Y::List);
        }
        let mut obj: Vec<(String, Y)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for part in values {
            let Some(pair) = split_mapping(part, true) else {
                return Err(YErr::new("객체는 이름: 값으로 써 주세요.", line));
            };
            let key = assert_key_y(parse_scalar(pair.0, line, depth + 1)?, line)?;
            if !seen.insert(key.clone()) {
                return Err(YErr { msg: format!("속성 이름이 중복돼요: {key}"), line });
            }
            obj.push((key, parse_scalar(pair.1, line, depth + 1)?));
        }
        return Ok(Y::Map(obj));
    }
    if s.contains(['[', ']', '{', '}']) || split_mapping(s, false).is_some() {
        return Err(YErr::new("특수 문자가 든 값은 따옴표로 감싸 주세요.", line));
    }
    if s == "true" || s == "false" {
        return Ok(Y::Bool(s == "true"));
    }
    if is_plain_number(s) {
        let n: f64 = s.parse().unwrap_or(f64::NAN);
        if !n.is_finite() || n.fract() == 0.0 && n.abs() > 9_007_199_254_740_991.0 {
            return Err(YErr::new("안전하게 표현할 수 없는 숫자예요. 따옴표로 감싸 주세요.", line));
        }
        return Ok(Y::Num(n));
    }
    Ok(Y::Str(s.to_string()))
}

/// `/^'(?:[^']|'')*'$/u` 에 맞으면 안쪽 글('' → ')
fn single_quoted(s: &str) -> Option<String> {
    let inner = s.strip_prefix('\'')?;
    let mut out = String::new();
    let mut it = inner.chars().peekable();
    loop {
        match it.next()? {
            '\'' => {
                if it.peek() == Some(&'\'') {
                    it.next();
                    out.push('\'');
                } else {
                    return it.next().is_none().then_some(out);
                }
            }
            c => out.push(c),
        }
    }
}

/// `/^[+-]?(?:0|[1-9]\d*)(?:\.\d+)?(?:e[+-]?\d+)?$/iu`
fn is_plain_number(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+' | b'-')) {
        i = 1;
    }
    match b.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => {
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
        _ => return false,
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        let from = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == from {
            return false;
        }
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let from = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == from {
            return false;
        }
    }
    i == b.len()
}

struct Tok<'a> {
    indent: usize,
    text: &'a str,
    line: usize,
}

struct Block<'a> {
    toks: Vec<Tok<'a>>,
    pos: usize,
}

fn is_list(t: &str) -> bool {
    // /^-(?:\s|$)/u
    match t.strip_prefix('-') {
        Some(r) => r.chars().next().is_none_or(is_js_space),
        None => false,
    }
}

/// 같은 깊이 속성 모음(`이름: 값` 줄들)과 목록(`- 값` 줄들)을 읽는 글 한 덩어리
impl<'a> Block<'a> {
    fn line_at(&self) -> Option<usize> {
        self.toks.get(self.pos).map(|t| t.line)
    }

    fn entry(&mut self, obj: &mut Vec<(String, Y)>, seen: &mut HashSet<String>, text: &str, line: usize, entry_indent: usize, depth: u32) -> R<()> {
        let Some(pair) = split_mapping(text, false) else {
            return Err(YErr::new("이름: 값 형식으로 써 주세요.", Some(line)));
        };
        let key = assert_key_y(parse_scalar(pair.0, Some(line), 0)?, Some(line))?;
        if !seen.insert(key.clone()) {
            return Err(YErr { msg: format!("속성 이름이 중복돼요: {key}"), line: Some(line) });
        }
        let v = if !pair.1.is_empty() {
            parse_scalar(pair.1, Some(line), 0)?
        } else if self.pos < self.toks.len() && self.toks[self.pos].indent > entry_indent {
            let ind = self.toks[self.pos].indent;
            self.block(ind, depth + 1)?
        } else {
            Y::Null
        };
        obj.push((key, v));
        Ok(())
    }

    fn block(&mut self, indent: usize, depth: u32) -> R<Y> {
        if depth > 32 {
            return Err(YErr::new("들여쓰기 중첩이 너무 깊어요.", self.line_at()));
        }
        let list = is_list(self.toks[self.pos].text);
        let mut items: Vec<Y> = Vec::new();
        let mut obj: Vec<(String, Y)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        while self.pos < self.toks.len() && self.toks[self.pos].indent == indent {
            let (text, line) = {
                let t = &self.toks[self.pos];
                (t.text, t.line)
            };
            self.pos += 1;
            if is_list(text) != list {
                return Err(YErr::new("같은 깊이에서 목록과 속성을 섞을 수 없어요.", Some(line)));
            }
            if !list {
                self.entry(&mut obj, &mut seen, text, line, indent, depth)?;
            } else {
                let rest = trim(&text[1..]);
                if rest.is_empty() {
                    if self.pos < self.toks.len() && self.toks[self.pos].indent > indent {
                        let ind = self.toks[self.pos].indent;
                        items.push(self.block(ind, depth + 1)?);
                    } else {
                        items.push(Y::Null);
                    }
                } else if split_mapping(rest, false).is_some() {
                    let mut o: Vec<(String, Y)> = Vec::new();
                    let mut oseen: HashSet<String> = HashSet::new();
                    self.entry(&mut o, &mut oseen, rest, line, indent + 2, depth)?;
                    if self.pos < self.toks.len() && self.toks[self.pos].indent == indent + 2 {
                        let more = self.block(indent + 2, depth + 1)?;
                        let Y::Map(more) = more else {
                            return Err(YErr::new("목록 항목의 속성을 확인해 주세요.", Some(line)));
                        };
                        // JS 의 Object.keys 순서(정수 이름 키가 먼저)로 합친다 — 겹침 오류가 어느 키에서 나는지가 거기에 달렸다
                        let mut order: Vec<usize> = (0..more.len()).collect();
                        order.sort_by_key(|&i| (crate::merge3::array_index(&more[i].0).is_none(), crate::merge3::array_index(&more[i].0).unwrap_or(0), i));
                        let mut more = more;
                        for i in order {
                            let (k, v) = std::mem::replace(&mut more[i], (String::new(), Y::Null));
                            if !oseen.insert(k.clone()) {
                                return Err(YErr { msg: format!("속성 이름이 중복돼요: {k}"), line: Some(line) });
                            }
                            o.push((k, v));
                        }
                    }
                    items.push(Y::Map(o));
                } else {
                    items.push(parse_scalar(rest, Some(line), 0)?);
                }
            }
            if self.pos < self.toks.len() && self.toks[self.pos].indent > indent {
                return Err(YErr::new("들여쓰기 깊이가 맞지 않아요.", Some(self.toks[self.pos].line)));
            }
        }
        Ok(if list { Y::List(items) } else { Y::Map(obj) })
    }
}

/// 여러 줄 YAML 읽기(옛 `parseYaml`) — 맨 위가 속성 모음이면 `Y::Map`, 목록이면 `Y::List`, 비었으면 빈 `Y::Map`
pub fn parse_yaml(source: &str) -> R<Y> {
    if utf16_len(source) > SOURCE_MAX {
        return Err(YErr::new("YAML이 너무 커요(최대 256 KiB 문자).", None));
    }
    let src = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut toks: Vec<Tok> = Vec::new();
    let n = src.split('\n').count();
    for (i, seg) in src.split('\n').enumerate() {
        // /\r?\n/ 로 쪼개는 것과 같다: 줄바꿈 앞의 \r 하나만 뗀다(마지막 조각은 줄바꿈이 없으니 그대로)
        let raw = if i + 1 < n { seg.strip_suffix('\r').unwrap_or(seg) } else { seg };
        // /^ *\t/
        if raw.trim_start_matches(' ').starts_with('\t') {
            return Err(YErr::new("들여쓰기는 탭 대신 공백을 써 주세요.", Some(i + 1)));
        }
        let text = trim_end(strip_comment(raw));
        if text.is_empty() {
            continue;
        }
        let indent = text.len() - text.trim_start_matches(' ').len();
        toks.push(Tok { indent, text: &text[indent..], line: i + 1 });
    }
    if toks.is_empty() {
        return Ok(Y::Map(Vec::new()));
    }
    if toks[0].indent != 0 {
        return Err(YErr::new("첫 속성은 들여쓰기 없이 써 주세요.", Some(toks[0].line)));
    }
    let mut b = Block { toks, pos: 0 };
    let result = b.block(0, 0)?;
    if b.pos != b.toks.len() {
        return Err(YErr::new("들여쓰기 깊이가 맞지 않아요.", Some(b.toks[b.pos].line)));
    }
    Ok(result)
}

// ---------- 값 → JSON 글(밖으로 내보내기) ----------

/// 값을 JSON 글로 쓴다. 객체 키 순서는 들어온 순서(받는 JS 가 정수 키를 앞세운다). `Undef`·`Opaque` 는 읽기에서 나오지 않아 null
pub fn write_json(v: &Y, out: &mut String) {
    match v {
        Y::Null | Y::Undef | Y::Hole | Y::Opaque => out.push_str("null"),
        Y::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Y::Num(n) => crate::jsstr::number_json(*n, out),
        Y::Str(s) => quote(s, out),
        Y::List(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(x, out);
            }
            out.push(']');
        }
        Y::Map(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                quote(k, out);
                out.push(':');
                write_json(x, out);
            }
            out.push('}');
        }
    }
}

/// 중첩 객체가 들었나(JS 쪽에서 `Object.create(null)` 로 바꿔야 하는지)
pub fn has_map(v: &Y) -> bool {
    match v {
        Y::Map(_) => true,
        Y::List(a) => a.iter().any(has_map),
        _ => false,
    }
}

/// JS `String(값)` 에 해당하는 글
pub fn to_js_string(v: &Y) -> String {
    match v {
        Y::Null => "null".into(),
        Y::Undef => "undefined".into(),
        Y::Hole => String::new(),
        Y::Opaque => "[object Object]".into(),
        Y::Bool(b) => b.to_string(),
        Y::Num(n) => number_to_string(*n),
        Y::Str(s) => s.clone(),
        Y::List(a) => a.iter().map(|x| if matches!(x, Y::Null | Y::Undef | Y::Hole) { String::new() } else { to_js_string(x) }).collect::<Vec<_>>().join(","),
        Y::Map(_) => "[object Object]".into(),
    }
}

// ---------- JSON 글 → 값(JS 에서 들어오는 값) ----------

/// JS 쪽 래퍼가 쓴 값 글을 읽는다. 표준 JSON 에 `undefined`·`NaN`·`Infinity`·`-Infinity`·`opaque` 낱말과 `-0` 을 더한 꼴이고, 입력은 우리 래퍼가 만든 것이라 문법이 틀리면 None.
pub fn read_value(s: &str) -> Option<Y> {
    let mut i = 0;
    let v = read_val(s, &mut i, 0)?;
    (i == s.len()).then_some(v)
}

fn read_val(s: &str, i: &mut usize, depth: usize) -> Option<Y> {
    if depth > 64 {
        return None;
    }
    let b = s.as_bytes();
    match *b.get(*i)? {
        b'"' => read_string(s, i).map(Y::Str),
        b'[' => {
            *i += 1;
            let mut out = Vec::new();
            if b.get(*i) == Some(&b']') {
                *i += 1;
                return Some(Y::List(out));
            }
            loop {
                out.push(read_val(s, i, depth + 1)?);
                match *b.get(*i)? {
                    b',' => *i += 1,
                    b']' => {
                        *i += 1;
                        return Some(Y::List(out));
                    }
                    _ => return None,
                }
            }
        }
        b'{' => {
            *i += 1;
            let mut out: Vec<(String, Y)> = Vec::new();
            if b.get(*i) == Some(&b'}') {
                *i += 1;
                return Some(Y::Map(out));
            }
            loop {
                if b.get(*i) != Some(&b'"') {
                    return None;
                }
                let k = read_string(s, i)?;
                if b.get(*i) != Some(&b':') {
                    return None;
                }
                *i += 1;
                let v = read_val(s, i, depth + 1)?;
                // 같은 키가 또 나오면 JS 객체처럼 값만 덮고 자리는 처음 것
                match out.iter().position(|(kk, _)| *kk == k) {
                    Some(p) => out[p].1 = v,
                    None => out.push((k, v)),
                }
                match *b.get(*i)? {
                    b',' => *i += 1,
                    b'}' => {
                        *i += 1;
                        return Some(Y::Map(out));
                    }
                    _ => return None,
                }
            }
        }
        b'-' | b'0'..=b'9' => {
            if s[*i..].starts_with("-Infinity") {
                *i += 9;
                return Some(Y::Num(f64::NEG_INFINITY));
            }
            crate::merge3::read_number(s, i).map(Y::Num)
        }
        _ => {
            for (word, v) in [("null", Y::Null), ("true", Y::Bool(true)), ("false", Y::Bool(false)), ("undefined", Y::Undef), ("hole", Y::Hole), ("NaN", Y::Num(f64::NAN)), ("Infinity", Y::Num(f64::INFINITY)), ("opaque", Y::Opaque)] {
                if s[*i..].starts_with(word) {
                    *i += word.len();
                    return Some(v);
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(v: &Y) -> String {
        let mut s = String::new();
        write_json(v, &mut s);
        s
    }

    fn yaml(s: &str) -> String {
        match parse_yaml(s) {
            Ok(v) => json(&v),
            Err(e) => format!("ERR {}", e.message()),
        }
    }

    #[test]
    fn scalars_follow_the_old_subset() {
        let sc = |s: &str| match parse_scalar(s, None, 0) {
            Ok(v) => json(&v),
            Err(e) => format!("ERR {}", e.message()),
        };
        assert_eq!(sc("hello"), "\"hello\"");
        assert_eq!(sc("'it''s'"), "\"it's\"");
        assert_eq!(sc("\"a\\nb\""), "\"a\\nb\"");
        assert_eq!(sc("12"), "12");
        assert_eq!(sc("-0"), "-0");
        assert_eq!(sc("0123"), "\"0123\"");
        assert_eq!(sc("1e3"), "1000");
        assert_eq!(sc("true"), "true");
        assert_eq!(sc("True"), "\"True\"");
        assert_eq!(sc("~"), "null");
        assert_eq!(sc("[a, 'b', 3]"), "[\"a\",\"b\",3]");
        assert_eq!(sc("{a: 1, b: [x]}"), "{\"a\":1,\"b\":[\"x\"]}");
        assert_eq!(sc("9007199254740993"), "ERR 안전하게 표현할 수 없는 숫자예요. 따옴표로 감싸 주세요.");
        assert_eq!(sc("a: b"), "ERR 특수 문자가 든 값은 따옴표로 감싸 주세요.");
        assert_eq!(sc("& x"), "ERR 앵커·별칭·태그·여러 줄 값은 지원하지 않아요.");
        assert_eq!(sc("'a' b"), "ERR 작은따옴표 문자열을 확인해 주세요.");
    }

    #[test]
    fn block_yaml() {
        assert_eq!(yaml("a: 1\nb:\n  - x\n  - y\nc:\n  d: 2\n"), "{\"a\":1,\"b\":[\"x\",\"y\"],\"c\":{\"d\":2}}");
        assert_eq!(yaml("- a: 1\n  b: 2\n- c\n"), "[{\"a\":1,\"b\":2},\"c\"]");
        assert_eq!(yaml("a: 1\na: 2"), "ERR 2행: 속성 이름이 중복돼요: a");
        assert_eq!(yaml("\ta: 1"), "ERR 1행: 들여쓰기는 탭 대신 공백을 써 주세요.");
        assert_eq!(yaml(""), "{}");
        assert_eq!(yaml("# 주석만\n"), "{}");
        assert_eq!(yaml(" a: 1"), "ERR 1행: 첫 속성은 들여쓰기 없이 써 주세요.");
        assert_eq!(yaml("a: 1\n  b: 2"), "ERR 2행: 들여쓰기 깊이가 맞지 않아요.");
    }

    #[test]
    fn key_text_quotes_when_needed() {
        assert_eq!(key_text("제목"), "제목");
        assert_eq!(key_text("my key-1"), "my key-1");
        assert_eq!(key_text("true"), "\"true\"");
        assert_eq!(key_text("a "), "\"a \"");
        assert_eq!(key_text("1a"), "\"1a\"");
        assert_eq!(key_text("a:b"), "\"a:b\"");
    }

    #[test]
    fn core_schema_words() {
        for w in ["null", "True", "0x1F", "0o7", "+1", "1.", ".5", "1e3", ".inf", "-.Inf", ".NaN", "~", "-12"] {
            assert!(core_non_string(w), "{w}");
        }
        for w in ["abc", "0x", "0o8", "+.", ".", "-", "1e", "nan", "Inf", "1_000"] {
            assert!(!core_non_string(w), "{w}");
        }
    }

    #[test]
    fn value_json_reader() {
        let v = read_value("[1,\"a\",null,true,-0,{\"k\":[undefined,NaN]},opaque]").unwrap();
        assert_eq!(json(&v), "[1,\"a\",null,true,-0,{\"k\":[null,null]},null]");
        assert!(read_value("[1,").is_none());
    }
}
