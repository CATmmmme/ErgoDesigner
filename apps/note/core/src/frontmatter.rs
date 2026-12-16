//! 노트 머리말(YAML frontmatter) 읽기·한 값 고치기·키 이름 바꾸기 — 옛 `web/js/db/frontmatter.js` 의 Rust 판(R0625 3단계 둘째 묶음).
//! 키마다 원문 줄 범위를 지니고(읽기), 고칠 때는 그 키의 줄만 다시 쓴다(다른 키·주석·빈 줄·순서·줄바꿈·BOM 은 글자 그대로).
//! 위치는 안에서 전체 글 기준 바이트이고, 밖으로 나갈 때만 UTF-16 로 바꾼다.

use crate::jsstr::{trim, trim_start, utf16_len};
use crate::merge3::{is_js_space, js_number, quote};
use crate::yaml::{assert_key, key_text, parse_scalar, parse_yaml, split_mapping, strip_comment, YErr, Y};

/// 머리말 안 값 하나·머리 줄 길이 상한(옛 판과 같다)
const HEADER_MAX: usize = 262_144;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrKind {
    /// 보통 `Error`
    Plain,
    /// `YamlError`(메시지 앞에 `N행: `)
    Yaml,
    /// `TypeError`
    Type,
}

/// 머리말을 읽다·고치다 난 오류. 옛 판이 던지던 값(종류·메시지)과 같다
#[derive(Clone, Debug)]
pub struct FmErr {
    pub kind: ErrKind,
    /// `Yaml` 은 줄 머리말 없는 글, 나머지는 메시지 전부
    pub msg: String,
    pub line: Option<usize>,
    /// 닫는 줄을 찾은 뒤의 오류에 붙는 머리말 자리 `[end, closeStart, openEnd, 줄바꿈이 CRLF, BOM]`(옛 `error.frontmatter`, 위치는 `Fm::pos16` 과 같은 UTF-16)
    pub pos: Option<[usize; 5]>,
}

impl FmErr {
    pub(crate) fn plain(msg: impl Into<String>) -> FmErr {
        FmErr { kind: ErrKind::Plain, msg: msg.into(), line: None, pos: None }
    }

    /// 옛 `error.message`
    pub fn message(&self) -> String {
        match (self.kind, self.line) {
            (ErrKind::Yaml, Some(l)) if l != 0 => format!("{l}행: {}", self.msg),
            _ => self.msg.clone(),
        }
    }
}

impl From<YErr> for FmErr {
    fn from(e: YErr) -> FmErr {
        FmErr { kind: ErrKind::Yaml, msg: e.msg, line: e.line, pos: None }
    }
}

/// 줄 하나(전체 글 기준 바이트): 줄바꿈 포함 `start..end`, 줄바꿈 뺀 `start..content_end`
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub start: usize,
    pub content_end: usize,
    pub end: usize,
}

/// 속성 하나가 차지한 줄 범위
#[derive(Clone, Debug)]
pub struct Entry {
    pub start: usize,
    pub end: usize,
    /// `lines` 안 첫·끝 줄 번호
    pub first: usize,
    pub last: usize,
    /// 주석 뺀 머리 줄을 `이름: 값` 으로 쪼갠 것의 값·콜론 자리
    pub val: String,
    pub colon: usize,
}

pub struct Fm<'a> {
    head: &'a str,
    /// 머리 글이 전체 글에서 시작하는 바이트(BOM 이 있으면 3)
    base: usize,
    pub present: bool,
    pub data: Vec<(String, Y)>,
    pub unsupported: Vec<(String, String)>,
    pub entries: Vec<(String, Entry)>,
    pub lines: Vec<Line>,
    /// 글에 `\r\n` 이 있나(고쳐 쓸 때 줄바꿈 모양)
    pub crlf: bool,
    pub bom: bool,
    pub end: usize,
    pub close_start: usize,
    pub open_end: usize,
    /// `end`·`close_start`·`open_end` 를 옛 판이 알려 주던 UTF-16 자리로(BOM 이 있으면 그 한 단위 포함). 옛 판은 줄마다 '맞은 글 길이'를 더해 가므로 홀로 있는 `\r` 로 건너뛴 글만큼 실제보다 작다 — 그대로 따른다
    pub pos16: [usize; 3],
    /// 줄 나누기에서 홀로 있는 `\r` 때문에 버려진 글이 있었나(옛 판은 이때 줄 자리가 어긋나 고쳐 쓰면 글이 깨진다)
    pub skipped: bool,
}

impl<'a> Fm<'a> {
    pub fn eol(&self) -> &'static str {
        if self.crlf {
            "\r\n"
        } else {
            "\n"
        }
    }

    pub fn content(&self, l: &Line) -> &'a str {
        &self.head[l.start - self.base..l.content_end - self.base]
    }

    pub fn raw(&self, l: &Line) -> &'a str {
        &self.head[l.start - self.base..l.end - self.base]
    }

    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, e)| e)
    }

    pub fn data_get(&self, key: &str) -> Option<&Y> {
        self.data.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn is_unsupported(&self, key: &str) -> bool {
        self.unsupported.iter().any(|(k, _)| k == key)
    }

    /// 머리 줄(주석 안 뗀 첫 줄)
    pub fn header(&self, e: &Entry) -> &'a str {
        self.content(&self.lines[e.first])
    }

    /// 항목 줄들(첫 줄 포함)
    pub fn entry_lines(&self, e: &Entry) -> &[Line] {
        &self.lines[e.first..=e.last]
    }
}

fn is_open(c: &str) -> bool {
    // /^---[ \t]*$/u
    c.strip_prefix("---").is_some_and(|r| r.bytes().all(|b| b == b' ' || b == b'\t'))
}

fn is_close(c: &str) -> bool {
    // /^(?:---|\.\.\.)[ \t]*$/u
    c.strip_prefix("---").or_else(|| c.strip_prefix("...")).is_some_and(|r| r.bytes().all(|b| b == b' ' || b == b'\t'))
}

fn is_item(c: &str) -> bool {
    // /^-(?:\s|$)/u
    c.strip_prefix('-').is_some_and(|r| r.chars().next().is_none_or(is_js_space))
}

/// 글 중 머리말 후보 부분의 바이트 길이(BOM 뒤 글 기준). 첫 줄이 `---` 면 닫는 줄(`---`·`...`)까지, 아니면 첫 줄까지, 줄바꿈이 없으면 전부
pub fn head_len(body: &str) -> usize {
    let Some(nl) = body.find('\n') else { return body.len() };
    let first = &body[..nl];
    // /^---[ \t]*\r?$/
    let first = first.strip_suffix('\r').unwrap_or(first);
    if !is_open(first) {
        return nl + 1;
    }
    // /\n(?:---|\.\.\.)[ \t]*\r?(?:\n|$)/gu 를 첫 줄바꿈 자리부터
    let b = body.as_bytes();
    let mut p = nl;
    loop {
        let rest = &body[p + 1..];
        if rest.starts_with("---") || rest.starts_with("...") {
            let mut i = p + 4;
            while matches!(b.get(i), Some(b' ' | b'\t')) {
                i += 1;
            }
            if b.get(i) == Some(&b'\r') {
                i += 1;
            }
            match b.get(i) {
                Some(b'\n') => return i + 1,
                None => return i,
                _ => {}
            }
        }
        match body[p + 1..].find('\n') {
            Some(q) => p = p + 1 + q,
            None => return body.len(),
        }
    }
}

/// 옛 `linesOf`: `text.match(/[^\r\n]*(?:\r\n|\n|$)/gu)`. 홀로 있는 `\r`(뒤가 `\n` 이 아님)이 든 줄은 그 `\r` 까지 통째로 건너뛴다(정규식이 거기서 못 맞추고 넘어가므로)
fn lines_of(head: &str, base: usize) -> (Vec<Line>, bool) {
    let b = head.as_bytes();
    let mut out = Vec::new();
    let mut skipped = false;
    let mut pos = 0;
    while pos < b.len() {
        let q = pos + b[pos..].iter().position(|&c| c == b'\r' || c == b'\n').unwrap_or(b.len() - pos);
        if q == b.len() {
            out.push(Line { start: base + pos, content_end: base + q, end: base + q });
            break;
        }
        if b[q] == b'\n' {
            out.push(Line { start: base + pos, content_end: base + q, end: base + q + 1 });
            pos = q + 1;
        } else if b.get(q + 1) == Some(&b'\n') {
            out.push(Line { start: base + pos, content_end: base + q, end: base + q + 2 });
            pos = q + 2;
        } else {
            skipped = true;
            pos = q + 1;
        }
    }
    (out, skipped)
}

/// 전체 글을 읽는다(쓰는 길이 쓴다)
pub fn read(text: &str, lenient: bool) -> Result<Fm<'_>, FmErr> {
    let base = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let body = &text[base..];
    let head = &body[..head_len(body)];
    read_head(head, base, text.contains("\r\n"), lenient)
}

/// 머리 글(`head_len` 만큼)만 읽는다 — 큰 노트 본문을 wasm 으로 넘기지 않는 읽기 길이 쓴다. `crlf` 는 글 전체에 `\r\n` 이 있는지
pub fn read_head(head: &str, base: usize, crlf: bool, lenient: bool) -> Result<Fm<'_>, FmErr> {
    let (lines, skipped) = lines_of(head, base);
    let mut fm = Fm { head, base, present: false, data: Vec::new(), unsupported: Vec::new(), entries: Vec::new(), lines, crlf, bom: base > 0, end: 0, close_start: 0, open_end: 0, pos16: [0; 3], skipped };
    if fm.lines.is_empty() || !is_open(fm.content(&fm.lines[0])) {
        return Ok(fm);
    }
    let Some(closing) = (1..fm.lines.len()).find(|&i| is_close(fm.content(&fm.lines[i]))) else {
        return Err(FmErr::plain("frontmatter의 닫는 --- 줄이 없어요. 원문을 먼저 확인해 주세요."));
    };
    fm.present = true;
    fm.end = fm.lines[closing].end;
    fm.close_start = fm.lines[closing].start;
    fm.open_end = fm.lines[0].end;
    // 옛 `lines[i].end` = 앞 줄들의 맞은 글(raw) 길이 합(UTF-16)
    let lead = usize::from(base > 0);
    let open16: usize = utf16_len(fm.raw(&fm.lines[0]));
    let close16: usize = fm.lines[..closing].iter().map(|l| utf16_len(fm.raw(l))).sum();
    fm.pos16 = [lead + close16 + utf16_len(fm.raw(&fm.lines[closing])), lead + close16, lead + open16];
    let pos = [fm.pos16[0], fm.pos16[1], fm.pos16[2], usize::from(crlf), usize::from(base > 0)];
    // 닫는 줄을 찾은 뒤의 오류에는 머리말 자리를 붙인다 — links.parseFrontmatter 가 본문 시작(end)을 알도록
    read_entries(&mut fm, closing, lenient).map_err(|mut e| {
        e.pos = Some(pos);
        e
    })?;
    Ok(fm)
}

struct Start {
    i: usize,
    key: String,
    val: String,
    colon: usize,
}

/// `\s+#.*$` 를 지운 글 — `.` 은 줄바꿈 글자(\n \r U+2028 U+2029)에 안 맞는다
fn strip_loose_comment(s: &str) -> &str {
    let is_term = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let mut run_start: Option<usize> = None;
    for (i, c) in s.char_indices() {
        if is_js_space(c) {
            run_start.get_or_insert(i);
        } else {
            if c == '#' {
                if let Some(p) = run_start {
                    if !s[i + 1..].chars().any(is_term) {
                        return &s[..p];
                    }
                }
            }
            run_start = None;
        }
    }
    s
}

fn read_entries(fm: &mut Fm, closing: usize, lenient: bool) -> Result<(), FmErr> {
    let mut starts: Vec<Start> = Vec::new();
    for i in 1..closing {
        let line = fm.content(&fm.lines[i]);
        if trim(line).is_empty() || trim_start(line).starts_with('#') || line.chars().next().is_some_and(is_js_space) || is_item(line) {
            continue;
        }
        let stripped = strip_comment(line);
        let Some(pair) = split_mapping(stripped, false) else {
            return Err(FmErr::plain(format!("{}행: frontmatter의 속성 이름을 확인해 주세요.", i + 1)));
        };
        let key = match parse_scalar(pair.0, Some(i + 1), 0)? {
            Y::Str(s) => assert_key(&s, None).map(|()| s)?,
            _ => return Err(YErr { msg: "속성 이름은 비어 있지 않은 한 줄 문자열이어야 해요.".into(), line: None }.into()),
        };
        // 관대 읽기는 중복 키를 그대로 두고 아래에서 마지막 값이 덮는다
        if !lenient && starts.iter().any(|s| s.key == key) {
            return Err(FmErr::plain(format!("frontmatter에 중복 속성이 있어요: {key}")));
        }
        starts.push(Start { i, key, val: pair.1.to_string(), colon: pair.2 });
    }
    // Reject orphan content before the first key instead of silently changing it.
    let orphan_to = starts.first().map_or(closing, |s| s.i);
    if (1..orphan_to).any(|i| !trim(strip_comment(fm.content(&fm.lines[i]))).is_empty()) {
        return Err(FmErr::plain("frontmatter는 이름: 값 형식이어야 해요."));
    }
    for n in 0..starts.len() {
        let i = starts[n].i;
        let mut last = starts.get(n + 1).map_or(closing, |s| s.i) - 1;
        while last > i && trim(strip_comment(fm.content(&fm.lines[last]))).is_empty() {
            last -= 1;
        }
        let key = std::mem::take(&mut starts[n].key);
        let entry = Entry { start: fm.lines[i].start, end: fm.lines[last].end, first: i, last, val: std::mem::take(&mut starts[n].val), colon: starts[n].colon };
        let header = fm.content(&fm.lines[i]);
        // 관대 읽기: `title: 회의: 정리`·닫히지 않은 따옴표·`tags: #a` 는 옛 links 파서처럼 값 글 그대로(빈칸 뒤 # 만 주석)
        let loose = || -> Option<String> {
            let v = split_mapping(header, false).map_or("", |p| p.1);
            let t = trim(strip_loose_comment(v));
            (!t.is_empty()).then(|| t.to_string())
        };
        // 한 줄짜리 `키: 값` 은 parseYaml 이 줄을 다시 쪼개 같은 값을 내므로 값만 바로 읽는다(시작 때 노트마다 불리는 길, 2.5배 느려진 원인)
        let parsed: Result<Y, YErr> = if last == i && !entry.val.is_empty() && utf16_len(header) <= HEADER_MAX {
            parse_scalar(&entry.val, Some(1), 0)
        } else {
            parse_yaml(&yaml_of(fm, &entry)).map(|y| match y {
                Y::Map(m) => m.into_iter().find(|(k, _)| *k == key).map_or(Y::Undef, |(_, v)| v),
                _ => Y::Undef,
            })
        };
        match parsed {
            Ok(v) => {
                let v = match (&v, lenient) {
                    (Y::Null, true) => match loose() {
                        Some(l) if l.starts_with('#') => Y::Str(l),
                        _ => v,
                    },
                    _ => v,
                };
                set_data(&mut fm.data, &key, v, lenient);
            }
            Err(e) => {
                if lenient {
                    set_data(&mut fm.data, &key, loose().map_or(Y::Null, Y::Str), true);
                } else {
                    fm.unsupported.push((key.clone(), e.message()));
                }
            }
        }
        set_entry(&mut fm.entries, key, entry, lenient);
    }
    Ok(())
}

/// JS 객체에 `data[key] = v`: 같은 키가 이미 있으면 자리는 그대로 값만 덮는다(관대 읽기 한정 — 엄격 읽기는 중복이 없다)
fn set_data(data: &mut Vec<(String, Y)>, key: &str, v: Y, lenient: bool) {
    if lenient {
        if let Some(p) = data.iter().position(|(k, _)| k == key) {
            data[p].1 = v;
            return;
        }
    }
    data.push((key.to_string(), v));
}

fn set_entry(entries: &mut Vec<(String, Entry)>, key: String, e: Entry, lenient: bool) {
    if lenient {
        if let Some(p) = entries.iter().position(|(k, _)| *k == key) {
            entries[p].1 = e;
            return;
        }
    }
    entries.push((key, e));
}

fn yaml_of(fm: &Fm, e: &Entry) -> String {
    let lines = fm.entry_lines(e);
    // Obsidian permits indentless sequence values (tags:\n- one).
    if trim(strip_comment(&e.val)).is_empty() && lines.iter().skip(1).any(|l| is_item(fm.content(l))) {
        let mut out = fm.content(&lines[0]).to_string();
        for l in &lines[1..] {
            out.push_str("\n  ");
            out.push_str(fm.content(l));
        }
        return out;
    }
    lines.iter().map(|l| fm.content(l)).collect::<Vec<_>>().join("\n")
}

// ---------- 값 견주기·고칠 수 있는 값 ----------

fn same_num(a: f64, b: f64) -> bool {
    // Object.is: NaN 끼리 같고 +0 과 -0 은 다르다
    (a.is_nan() && b.is_nan()) || (a == b && a.is_sign_negative() == b.is_sign_negative())
}

/// 옛 `equalValue`
pub fn equal_value(a: &Y, b: &Y) -> bool {
    match (a, b) {
        (Y::Null, Y::Null) | (Y::Undef, Y::Undef) => true,
        (Y::Bool(x), Y::Bool(y)) => x == y,
        (Y::Num(x), Y::Num(y)) => same_num(*x, *y),
        (Y::Str(x), Y::Str(y)) => x == y,
        (Y::List(x), Y::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| equal_value(p, q)),
        (Y::Map(x), Y::Map(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.iter().find(|(kk, _)| kk == k).is_some_and(|(_, w)| equal_value(v, w))),
        _ => false,
    }
}

/// 옛 `isEditableValue`
pub fn is_editable_value(v: &Y) -> bool {
    match v {
        Y::Undef | Y::Null | Y::Str(_) | Y::Bool(_) => true,
        Y::Num(n) => n.is_finite() && (n.fract() != 0.0 || n.abs() <= 9_007_199_254_740_991.0),
        Y::List(a) => a.iter().all(|x| matches!(x, Y::Hole) || matches!(x, Y::Null | Y::Str(_) | Y::Bool(_) | Y::Num(_)) && is_editable_value(x)),
        _ => false,
    }
}

fn encode(value: &Y, previous: &str) -> Result<String, FmErr> {
    if !is_editable_value(value) || matches!(value, Y::Undef) {
        return Err(FmErr::plain("저장할 값은 문자열·안전한 숫자·참/거짓·null 또는 그 목록이어야 해요."));
    }
    if let Y::Str(s) = value {
        if trim(previous).starts_with('\'') && !s.bytes().any(|b| b < 0x20) {
            return Ok(format!("'{}'", s.replace('\'', "''")));
        }
    }
    let mut out = String::new();
    json_stringify(value, &mut out);
    Ok(out)
}

/// JS `JSON.stringify(값)`(고칠 수 있는 값만 온다)
fn json_stringify(v: &Y, out: &mut String) {
    match v {
        Y::Null => out.push_str("null"),
        Y::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Y::Num(n) => out.push_str(&js_number(*n)),
        Y::Str(s) => quote(s, out),
        Y::List(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_stringify(x, out);
            }
            out.push(']');
        }
        _ => out.push_str("null"),
    }
}

fn splice(text: &str, from: usize, to: usize, with: &str) -> String {
    format!("{}{}{}", &text[..from], with, &text[to..])
}

/// 줄 자리가 어긋나는 글(홀로 있는 `\r`)은 고치지 않고 거절한다 — 옛 판은 이때 자리가 어긋나 엉뚱한 곳을 덮어 글을 깨뜨렸다(알려진 차이)
fn refuse_skipped(fm: &Fm) -> Result<(), FmErr> {
    // 머리말이 없으면 앞에 새로 붙일 뿐 줄 자리를 쓰지 않으므로 옛 판과 같게 쓴다
    if fm.skipped && fm.present {
        return Err(FmErr::plain("머리말에 홀로 있는 줄바꿈 글자(CR)가 있어 안전하게 고칠 수 없어요. 원문에서 직접 고쳐 주세요."));
    }
    Ok(())
}

fn key_checks(key: &str) -> Result<(), FmErr> {
    assert_key(key, None)?;
    if key.starts_with('@') {
        return Err(FmErr::plain("@로 시작하는 속성은 읽기 전용이에요."));
    }
    Ok(())
}

/// 한 값만 바꾼다. 값이 같으면 BOM·줄바꿈까지 원문 그대로를 돌려준다(옛 `updateFrontmatter`)
pub fn update_frontmatter(text: &str, key: &str, value: &Y) -> Result<String, FmErr> {
    key_checks(key)?;
    let fm = read(text, false)?;
    if fm.is_unsupported(key) {
        return Err(FmErr::plain(format!("{key} 속성은 지원하지 않는 YAML이에요. 원문에서 수정해 주세요.")));
    }
    if fm.data_get(key).is_some_and(|d| equal_value(d, value)) {
        return Ok(text.to_string());
    }
    let entry = fm.entry(key);
    let serialized = encode(value, entry.map_or("", |e| e.val.as_str()))?;
    refuse_skipped(&fm)?;
    let eol = fm.eol();
    if !fm.present {
        return Ok(format!("{}---{eol}{}: {serialized}{eol}---{eol}{}", &text[..fm.base], key_text(key), &text[fm.base..]));
    }
    let Some(entry) = entry else {
        return Ok(format!("{}{}: {serialized}{eol}{}", &text[..fm.close_start], key_text(key), &text[fm.close_start..]));
    };
    let header = fm.header(entry);
    let bare = strip_comment(header);
    let comment = &header[bare.len()..];
    let colon = split_mapping(header, false).map_or(0, |p| p.2);
    // Preserve the original spelling of the key and its space after the colon.
    let after = &header[colon + 1..];
    let gap_len = after.len() - after.trim_start_matches([' ', '\t']).len();
    let prefix = format!("{}{}", &header[..colon + 1], if gap_len > 0 { &after[..gap_len] } else { " " });
    let lines = fm.entry_lines(entry);
    let mut comments: Vec<&str> = Vec::new();
    for l in &lines[1..] {
        let content = fm.content(l);
        let code = strip_comment(content);
        let c = &content[code.len()..];
        if !c.is_empty() {
            comments.push(c);
        }
    }
    let tail = if fm.raw(&lines[lines.len() - 1]).ends_with('\n') { eol } else { "" };
    let mut replacement = format!("{prefix}{serialized}");
    if !comment.is_empty() {
        replacement.push(' ');
        replacement.push_str(comment);
    }
    if !comments.is_empty() {
        replacement.push_str(eol);
        replacement.push_str(&comments.join(eol));
    }
    replacement.push_str(tail);
    Ok(splice(text, entry.start, entry.end, &replacement))
}

/// 속성 이름 바꾸기 — 머리말의 키 이름만 바꾸고 값·주석·줄 모양은 그대로. 키가 없으면 원문 그대로(옛 `renameFrontmatterKey`)
pub fn rename_key(text: &str, from: &str, to: &str) -> Result<String, FmErr> {
    assert_key(from, None)?;
    assert_key(to, None)?;
    if from.starts_with('@') || to.starts_with('@') {
        return Err(FmErr::plain("@로 시작하는 속성은 읽기 전용이에요."));
    }
    let fm = read(text, false)?;
    let Some(entry) = fm.entry(from) else { return Ok(text.to_string()) };
    if from == to {
        return Ok(text.to_string());
    }
    if fm.entry(to).is_some() {
        return Err(FmErr::plain(format!("이미 '{to}' 속성이 있어요.")));
    }
    refuse_skipped(&fm)?;
    Ok(format!("{}{}{}", &text[..entry.start], key_text(to), &text[entry.start + entry.colon..]))
}

pub(crate) fn guard_write(fm: &Fm) -> Result<(), FmErr> {
    refuse_skipped(fm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_follow_the_old_utf16_offsets() {
        let t = "\u{feff}---\r\n한글: 😀\r\n---\r\n본문";
        let fm = read(t, false).unwrap();
        assert!(fm.present && fm.bom && fm.crlf);
        // BOM 1 + "---\r\n" 5, 둘째 줄 "한글: 😀\r\n" = 4+2(이모지)+2 = 8(UTF-16), 닫는 줄 5
        assert_eq!(fm.pos16, [1 + 5 + 8 + 5, 1 + 5 + 8, 1 + 5]);
    }

    #[test]
    fn lone_cr_is_read_like_the_old_one_but_writes_are_refused() {
        // 옛 판은 홀로 있는 CR 줄을 건너뛰고 줄 자리를 맞은 글 길이만 더해 간다 — 읽기 자리는 그대로 따른다
        let t = "---\nx: 1\rb: 2\nc: 3\n---\n본문\n";
        let fm = read(t, false).unwrap();
        assert!(fm.skipped);
        assert_eq!(fm.data.len(), 2); // x: 1 줄은 CR 앞까지 통째로 건너뛰어 b·c 만 읽힌다
        assert_eq!(fm.pos16, ["---\n".len() + "b: 2\n".len() + "c: 3\n".len() + "---\n".len(), 4 + 5 + 5, 4]);
        assert!(update_frontmatter(t, "c", &Y::Num(4.0)).is_err());
        assert!(rename_key(t, "c", "d").is_err());
    }

    #[test]
    fn lone_cr_without_frontmatter_still_writes_like_the_old_one() {
        // 머리말이 없으면 줄 자리를 쓰지 않고 맨 앞에 붙일 뿐이다(결함 찾기 1회차)
        assert_eq!(update_frontmatter("제목\r부제\n본문", "a", &Y::Num(1.0)).unwrap(), "---\na: 1\n---\n제목\r부제\n본문");
        assert_eq!(crate::propyaml::set_prop("a\rb\r", "k", &Y::Str("v".into())).unwrap(), "---\nk: v\n---\na\rb\r");
    }

    #[test]
    fn holes_pass_the_check_and_are_written_as_null() {
        let v = Y::List(vec![Y::Hole, Y::Str("a".into())]);
        assert_eq!(update_frontmatter("---\nt: 1\n---\n", "t", &v).unwrap(), "---\nt: [null,\"a\"]\n---\n");
        // 명시한 undefined 는 옛 판도 거절
        assert!(update_frontmatter("---\nt: 1\n---\n", "t", &Y::List(vec![Y::Undef])).is_err());
    }

    #[test]
    fn errors_after_the_closing_line_carry_the_positions() {
        let e = read("---\na: 1\na: 2\n---\n", false).err().unwrap();
        assert_eq!(e.pos, Some([4 + 5 + 5 + 4, 4 + 5 + 5, 4, 0, 0]));
        let e = read("---\na: 1\n", false).err().unwrap();
        assert!(e.pos.is_none(), "닫는 줄이 없으면 자리 없음");
    }
}
