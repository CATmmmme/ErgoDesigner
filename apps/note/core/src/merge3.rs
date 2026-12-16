//! 3방향 병합(동기화 2단계, R0455) — `web/js/merge3.js` 의 Rust 판.
//! 기준본·내 판·서버 판에서 겹치지 않는 수정만 합친다. 겹치면 `None`/충돌 — 부르는 쪽이 충돌 사본을 남긴다. 병합 기호(<<<<)는 본문에 넣지 않는다.
//! 출력이 옛 JS 판과 한 글자도 다르면 안 된다(차이 시험). JSON 은 JS 의 `JSON.parse`·`JSON.stringify(값, null, 들여쓰기)` 동작을 따라
//! (정수 이름 키가 앞서는 키 순서, 숫자 글꼴, 들여쓰기 10글자 상한) 같은 글을 낸다.
//! JSON 읽기는 serde_json 이 아니라 이 파일의 읽기다 — serde_json 은 짝 없는 서로게이트 이스케이프(`"\ud83d"`)·넘치는 수(`1e400`)·128단 넘는 중첩을 못 읽어
//! JS 가 읽는 파일이 줄 병합으로 내려가 깨진 JSON 을 저장했다(R0625 결함 찾기 C). 짝 없는 서로게이트는 글 경계 부호화(lib.rs `ESC`)로 담는다.

use std::collections::HashMap;
use std::rc::Rc;

use crate::{ESC, MARK_BASE, MARK_END};

/// 앞뒤 같은 줄을 뺀 나머지 곱이 이보다 크면 표 LCS 를 하지 않고 겹침으로 본다
// shortcut: 큰 문서 병합이 잦아지면 Myers 로 바꾼다(옛 판과 같은 한계)
const MAX_CELLS: usize = 4_000_000;

/// 줄 끝 개행을 붙인 채 줄로 나눈다(JS `split(/(?<=\n)/)`)
fn split_lines(s: &str) -> Vec<&str> {
    s.split_inclusive('\n').collect()
}

/// base 와 side 의 같은 줄 짝 `(bi, si)` (최장 공통 부분열), 너무 크면 None
fn matches(a: &[&str], b: &[&str]) -> Option<Vec<(usize, usize)>> {
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && a[pre] == b[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
        suf += 1;
    }
    let n = a.len() - pre - suf;
    let m = b.len() - pre - suf;
    if n.saturating_mul(m) > MAX_CELLS {
        return None;
    }
    let mut out: Vec<(usize, usize)> = (0..pre).map(|i| (i, i)).collect();
    if n > 0 && m > 0 {
        let w = m + 1;
        let mut l = vec![0u32; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                l[i * w + j] = if a[pre + i] == b[pre + j] { l[(i + 1) * w + j + 1] + 1 } else { l[(i + 1) * w + j].max(l[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if a[pre + i] == b[pre + j] {
                out.push((pre + i, pre + j));
                i += 1;
                j += 1;
            } else if l[(i + 1) * w + j] >= l[i * w + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    for k in (1..=suf).rev() {
        out.push((a.len() - k, b.len() - k));
    }
    Some(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Mine,
    Theirs,
}

/// 바뀐 덩어리: 기준본 `[b0,b1)` 이 side `[s0,s1)` 로
#[derive(Clone, Copy)]
struct Hunk {
    b0: usize,
    b1: usize,
    s0: usize,
    s1: usize,
    side: Side,
}

fn hunks(base: &[&str], side_lines: &[&str], side: Side) -> Option<Vec<Hunk>> {
    let ms = matches(base, side_lines)?;
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    for (bi, si) in ms.into_iter().chain(std::iter::once((base.len(), side_lines.len()))) {
        if bi > i || si > j {
            out.push(Hunk { b0: i, b1: bi, s0: j, s1: si, side });
        }
        i = bi + 1;
        j = si + 1;
    }
    Some(out)
}

/// 끝줄 개행이 없더라도 두 판의 줄이 붙지 않게 한다. CRLF 는 내 판을 따른다.
fn join_both(mine: &str, theirs: &str) -> String {
    let sep = if !mine.is_empty() && !theirs.is_empty() && !mine.ends_with('\n') {
        if mine.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    } else {
        ""
    };
    format!("{mine}{sep}{theirs}")
}

/// 줄 단위 3방향 병합. 겹침(같은 자리를 서로 다르게 고침, 같은 자리에 서로 다른 끼워 넣기)이면 None.
/// resolve 가 참이면 겹쳐도 두 쪽을 이어 붙여 낸다.
pub fn merge3(base: &str, mine: &str, theirs: &str, resolve: bool) -> Option<String> {
    if mine == theirs || theirs == base {
        return Some(mine.to_string());
    }
    if mine == base {
        return Some(theirs.to_string());
    }
    let b = split_lines(base);
    let m = split_lines(mine);
    let t = split_lines(theirs);
    let (hm, ht) = match (hunks(&b, &m, Side::Mine), hunks(&b, &t, Side::Theirs)) {
        (Some(hm), Some(ht)) => (hm, ht),
        _ => return if resolve { Some(join_both(mine, theirs)) } else { None },
    };
    let mut all: Vec<Hunk> = hm.into_iter().chain(ht).collect();
    all.sort_by(|x, y| x.b0.cmp(&y.b0).then(x.b1.cmp(&y.b1)));
    let mut out = String::new();
    let put = |dst: &mut String, src: &[&str], from: usize, to: usize| {
        for line in src.iter().take(to).skip(from) {
            dst.push_str(line);
        }
    };
    let mut pos = 0usize;
    let mut k = 0usize;
    while k < all.len() {
        let start = k;
        let lo = all[k].b0;
        let mut hi = all[k].b1;
        k += 1;
        // 맞닿은 것도 한 묶음: 같은 자리에 양쪽이 끼워 넣으면 순서를 정할 수 없다
        while k < all.len() && all[k].b0 <= hi {
            hi = hi.max(all[k].b1);
            k += 1;
        }
        let group = &all[start..k];
        let text = |side: Side| -> Option<String> {
            let lines = if side == Side::Mine { &m } else { &t };
            let mut hs = group.iter().filter(|h| h.side == side).peekable();
            hs.peek()?;
            let mut r = String::new();
            let mut p = lo;
            for h in hs {
                put(&mut r, &b, p, h.b0);
                put(&mut r, lines, h.s0, h.s1);
                p = h.b1;
            }
            put(&mut r, &b, p, hi);
            Some(r)
        };
        let a = text(Side::Mine);
        let c = text(Side::Theirs);
        let differ = matches!((&a, &c), (Some(x), Some(y)) if x != y);
        if differ && !resolve {
            return None;
        }
        put(&mut out, &b, pos, lo);
        match (a, c) {
            (Some(x), Some(y)) if differ => out.push_str(&join_both(&x, &y)),
            (Some(x), _) => out.push_str(&x),
            (None, Some(y)) => out.push_str(&y),
            (None, None) => {}
        }
        pos = hi;
    }
    put(&mut out, &b, pos, b.len());
    Some(out)
}

// ---------- JSON 키 단위 병합 ----------

type R = Rc<J>;

/// JSON 값. 숫자는 JS 와 같은 f64, 객체는 JS 객체의 키 순서(정수 이름 키가 먼저)를 지닌다.
#[derive(Debug)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<R>),
    Obj(Obj),
}

#[derive(Debug)]
pub struct Obj {
    entries: Vec<(String, R)>,
    index: HashMap<String, usize>,
}

/// JS 배열 인덱스 꼴 키("0", "17" — 앞 0 없는 십진수, 2^32-2 이하)
pub(crate) fn array_index(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    if b.is_empty() || b.len() > 10 || !b.iter().all(u8::is_ascii_digit) || (b.len() > 1 && b[0] == b'0') {
        return None;
    }
    k.parse::<u64>().ok().filter(|v| *v <= 4_294_967_294).map(|v| v as u32)
}

impl Obj {
    /// 키가 겹치지 않는 목록으로 만든다. JS 객체처럼 정수 이름 키를 오름차순으로 앞세우고 나머지는 들어온 순서
    fn new(entries: Vec<(String, R)>) -> Obj {
        let mut ints: Vec<(u32, (String, R))> = Vec::new();
        let mut rest: Vec<(String, R)> = Vec::new();
        for e in entries {
            match array_index(&e.0) {
                Some(i) => ints.push((i, e)),
                None => rest.push(e),
            }
        }
        ints.sort_by_key(|(i, _)| *i);
        let entries: Vec<(String, R)> = ints.into_iter().map(|(_, e)| e).chain(rest).collect();
        let index = entries.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect();
        Obj { entries, index }
    }

    fn get(&self, k: &str) -> Option<&R> {
        self.index.get(k).map(|&i| &self.entries[i].1)
    }
}

// ---------- JSON 읽기(JS `JSON.parse` 와 같은 범위) ----------

/// 중첩 깊이 상한. JS 는 사실상 스택이 허락하는 만큼 읽지만 WASM 기본 스택(1 MiB)에서 재귀(병합·되쓰기·해제)가 안전한 값으로 한다 [AI 제안]. 실측(2회차): 512 단 문서(객체·배열·섞음, 층마다 양쪽이 다른 형제 키)는 스택 328 KiB 에서 돌고 262 KiB 에서 죽는다 → 1 MiB 에서 3.2배 이상 여유(core_review 2-㉠).
/// 넘는 JSON 은 읽히는 글이라도 값을 못 다뤄 충돌(`JsonMerge::TooDeep`)로 보낸다 — 줄 병합으로 내려가 JSON 아닌 글을 저장하지 않게.
pub const MAX_DEPTH: usize = 512;

enum Parsed {
    Ok(R),
    /// `JSON.parse` 도 못 읽는 글
    Invalid,
    /// 읽히지만 깊이 상한을 넘음
    TooDeep,
}

enum Frame {
    Arr(Vec<R>),
    Obj(Box<ObjFrame>),
    /// 깊이 상한을 넘은 곳: 문법만 보고 값은 버린다(true = 객체)
    Skip(bool),
}

struct ObjFrame {
    entries: Vec<(String, R)>,
    key: String,
}

fn ws(b: &[u8], i: &mut usize) {
    while matches!(b.get(*i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        *i += 1;
    }
}

fn hex4(b: &[u8], at: usize) -> Option<u32> {
    let d = b.get(at..at + 4)?;
    d.iter().try_fold(0u32, |acc, c| Some(acc * 16 + char::from(*c).to_digit(16)?))
}

/// 짝 없는 서로게이트 한 낱을 글 경계 부호로(ESC + U+E000~E7FF)
fn push_lone(out: &mut String, unit: u32) {
    out.push(ESC);
    out.push(char::from_u32(MARK_BASE + (unit - 0xD800)).unwrap_or(ESC));
}

/// 글 경계 부호로 담긴 짝 없는 서로게이트 높은 쪽 바로 뒤에 낮은 쪽이 오면(`"\\ud83d"` 날것 뒤에 `\\ude00` 이스케이프처럼 한쪽이 날것이고 한쪽이 이스케이프일 때)
/// JS 문자열에서는 둘이 이어진 온전한 글자이므로 그 글자 하나로 합친다 — 같은 글이 두 꼴로 읽혀 다르다고 판정되는 일이 없게
fn join_pairs(s: String) -> String {
    if !s.contains(ESC) {
        return s;
    }
    let chars: Vec<char> = s.chars().collect();
    let mark = |c: char| (MARK_BASE..=MARK_END).contains(&(c as u32));
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ESC && i + 1 < chars.len() && mark(chars[i + 1]) {
            let high = chars[i + 1] as u32 - MARK_BASE;
            if high < 0x400 && i + 3 < chars.len() && chars[i + 2] == ESC && mark(chars[i + 3]) {
                let low = chars[i + 3] as u32 - MARK_BASE;
                if (0x400..0x800).contains(&low) {
                    if let Some(c) = char::from_u32(0x10000 + (high << 10) + (low - 0x400)) {
                        out.push(c);
                        i += 4;
                        continue;
                    }
                }
            }
            out.push(chars[i]);
            out.push(chars[i + 1]);
            i += 2;
        } else if chars[i] == ESC && chars.get(i + 1) == Some(&ESC) {
            out.push(ESC);
            out.push(ESC);
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// `"` 로 시작하는 JSON 문자열을 읽는다(JS 처럼 제어 문자·잘못된 이스케이프는 거절, 날것 U+2028 등은 허용)
pub(crate) fn read_string(s: &str, i: &mut usize) -> Option<String> {
    let b = s.as_bytes();
    *i += 1;
    let mut out = String::new();
    let mut run = *i;
    loop {
        match *b.get(*i)? {
            b'"' => {
                out.push_str(&s[run..*i]);
                *i += 1;
                return Some(join_pairs(out));
            }
            b'\\' => {
                out.push_str(&s[run..*i]);
                *i += 1;
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let u = hex4(b, *i)?;
                        *i += 4;
                        match u {
                            0xD800..=0xDBFF => {
                                let low = (b.get(*i) == Some(&b'\\') && b.get(*i + 1) == Some(&b'u')).then(|| hex4(b, *i + 2)).flatten().filter(|l| (0xDC00..=0xDFFF).contains(l));
                                match low {
                                    Some(l) => {
                                        out.push(char::from_u32(0x10000 + ((u - 0xD800) << 10) + (l - 0xDC00))?);
                                        *i += 6;
                                    }
                                    None => push_lone(&mut out, u),
                                }
                            }
                            0xDC00..=0xDFFF => push_lone(&mut out, u),
                            // 글 경계 부호에서 U+FFFE 자체는 두 번 쓴다
                            0xFFFE => {
                                out.push(ESC);
                                out.push(ESC);
                            }
                            _ => out.push(char::from_u32(u)?),
                        }
                    }
                    _ => return None,
                }
                run = *i;
            }
            0..=0x1f => return None,
            _ => *i += 1,
        }
    }
}

/// JSON 수 문법(`-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`)을 읽어 f64 로. 넘치면 JS 처럼 ±Infinity, 아주 작으면 0
pub(crate) fn read_number(s: &str, i: &mut usize) -> Option<f64> {
    let b = s.as_bytes();
    let start = *i;
    let digits = |i: &mut usize| {
        let from = *i;
        while b.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i > from
    };
    if b.get(*i) == Some(&b'-') {
        *i += 1;
    }
    match b.get(*i)? {
        b'0' => *i += 1,
        b'1'..=b'9' => {
            digits(i);
        }
        _ => return None,
    }
    if b.get(*i) == Some(&b'.') {
        *i += 1;
        if !digits(i) {
            return None;
        }
    }
    if matches!(b.get(*i), Some(b'e' | b'E')) {
        *i += 1;
        if matches!(b.get(*i), Some(b'+' | b'-')) {
            *i += 1;
        }
        if !digits(i) {
            return None;
        }
    }
    s[start..*i].parse::<f64>().ok()
}

/// 같은 키가 또 나오면 JS 객체처럼 값만 덮고 자리는 처음 것을 지킨다
fn dedupe(entries: Vec<(String, R)>) -> Vec<(String, R)> {
    let mut pos: HashMap<String, usize> = HashMap::with_capacity(entries.len());
    let mut out: Vec<(String, R)> = Vec::with_capacity(entries.len());
    for (k, v) in entries {
        match pos.get(&k) {
            Some(&p) => out[p].1 = v,
            None => {
                pos.insert(k.clone(), out.len());
                out.push((k, v));
            }
        }
    }
    out
}

/// `JSON.parse` 와 같은 문법으로 읽는다. 중첩은 재귀하지 않고(스택을 안 쓴다) 힙의 틀 목록으로 읽는다
fn parse(s: &str) -> Parsed {
    let b = s.as_bytes();
    let mut i = 0;
    let mut stack: Vec<Frame> = Vec::new();
    let mut deep = false;
    'value: loop {
        ws(b, &mut i);
        let mut v: R = match b.get(i) {
            Some(b'[') => {
                i += 1;
                ws(b, &mut i);
                let skip = stack.len() >= MAX_DEPTH;
                deep |= skip;
                if b.get(i) == Some(&b']') {
                    i += 1;
                    Rc::new(J::Arr(Vec::new()))
                } else {
                    stack.push(if skip { Frame::Skip(false) } else { Frame::Arr(Vec::new()) });
                    continue 'value;
                }
            }
            Some(b'{') => {
                i += 1;
                ws(b, &mut i);
                let skip = stack.len() >= MAX_DEPTH;
                deep |= skip;
                if b.get(i) == Some(&b'}') {
                    i += 1;
                    Rc::new(J::Obj(Obj::new(Vec::new())))
                } else {
                    if b.get(i) != Some(&b'"') {
                        return Parsed::Invalid;
                    }
                    let Some(key) = read_string(s, &mut i) else { return Parsed::Invalid };
                    ws(b, &mut i);
                    if b.get(i) != Some(&b':') {
                        return Parsed::Invalid;
                    }
                    i += 1;
                    stack.push(if skip { Frame::Skip(true) } else { Frame::Obj(Box::new(ObjFrame { entries: Vec::new(), key })) });
                    continue 'value;
                }
            }
            Some(b'"') => match read_string(s, &mut i) {
                Some(t) => Rc::new(J::Str(t)),
                None => return Parsed::Invalid,
            },
            Some(b'-' | b'0'..=b'9') => match read_number(s, &mut i) {
                Some(x) => Rc::new(J::Num(x)),
                None => return Parsed::Invalid,
            },
            Some(b't') if b[i..].starts_with(b"true") => {
                i += 4;
                Rc::new(J::Bool(true))
            }
            Some(b'f') if b[i..].starts_with(b"false") => {
                i += 5;
                Rc::new(J::Bool(false))
            }
            Some(b'n') if b[i..].starts_with(b"null") => {
                i += 4;
                Rc::new(J::Null)
            }
            _ => return Parsed::Invalid,
        };
        // 값 하나가 끝났다 — 부모에 붙이고, 부모도 끝났으면 위로 올라간다
        loop {
            ws(b, &mut i);
            match stack.last_mut() {
                None => return if i != b.len() { Parsed::Invalid } else if deep { Parsed::TooDeep } else { Parsed::Ok(v) },
                Some(Frame::Arr(items)) => {
                    items.push(v);
                    match b.get(i) {
                        Some(b',') => {
                            i += 1;
                            continue 'value;
                        }
                        Some(b']') => {
                            i += 1;
                            let Some(Frame::Arr(items)) = stack.pop() else { return Parsed::Invalid };
                            v = Rc::new(J::Arr(items));
                        }
                        _ => return Parsed::Invalid,
                    }
                }
                Some(Frame::Obj(f)) => {
                    let key = std::mem::take(&mut f.key);
                    f.entries.push((key, v));
                    match b.get(i) {
                        Some(b',') => {
                            i += 1;
                            ws(b, &mut i);
                            if b.get(i) != Some(&b'"') {
                                return Parsed::Invalid;
                            }
                            let Some(k) = read_string(s, &mut i) else { return Parsed::Invalid };
                            ws(b, &mut i);
                            if b.get(i) != Some(&b':') {
                                return Parsed::Invalid;
                            }
                            i += 1;
                            f.key = k;
                            continue 'value;
                        }
                        Some(b'}') => {
                            i += 1;
                            let Some(Frame::Obj(f)) = stack.pop() else { return Parsed::Invalid };
                            v = Rc::new(J::Obj(Obj::new(dedupe(f.entries))));
                        }
                        _ => return Parsed::Invalid,
                    }
                }
                Some(Frame::Skip(is_obj)) => {
                    let is_obj = *is_obj;
                    match b.get(i) {
                        Some(b',') => {
                            i += 1;
                            if is_obj {
                                ws(b, &mut i);
                                if b.get(i) != Some(&b'"') || read_string(s, &mut i).is_none() {
                                    return Parsed::Invalid;
                                }
                                ws(b, &mut i);
                                if b.get(i) != Some(&b':') {
                                    return Parsed::Invalid;
                                }
                                i += 1;
                            }
                            continue 'value;
                        }
                        Some(c) if *c == if is_obj { b'}' } else { b']' } => {
                            i += 1;
                            stack.pop();
                            v = Rc::new(J::Null);
                        }
                        _ => return Parsed::Invalid,
                    }
                }
            }
        }
    }
}

fn same(a: Option<&R>, b: Option<&R>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same_j(a, b),
        _ => false,
    }
}

fn same_j(a: &J, b: &J) -> bool {
    match (a, b) {
        (J::Null, J::Null) => true,
        (J::Bool(x), J::Bool(y)) => x == y,
        (J::Num(x), J::Num(y)) => x == y,
        (J::Str(x), J::Str(y)) => x == y,
        (J::Arr(x), J::Arr(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_j(p, q)),
        (J::Obj(x), J::Obj(y)) => x.entries.len() == y.entries.len() && x.entries.iter().all(|(k, v)| y.get(k).is_some_and(|w| same_j(v, w))),
        _ => false,
    }
}

fn as_obj(v: Option<&R>) -> Option<&Obj> {
    match v.map(|r| &**r) {
        Some(J::Obj(o)) => Some(o),
        _ => None,
    }
}

/// canvas 의 nodes·edges 처럼 문자열 id 를 가진 원소 배열 → id 로 묶는다(원소 순서 유지). id 가 겹치거나 모양이 다르면 None
fn by_id(v: Option<&R>) -> Option<(Vec<&str>, HashMap<&str, &R>)> {
    let J::Arr(arr) = &**v? else { return None };
    let mut order = Vec::with_capacity(arr.len());
    let mut map = HashMap::with_capacity(arr.len());
    for x in arr {
        let J::Obj(o) = &**x else { return None };
        let J::Str(id) = &**o.get("id")? else { return None };
        order.push(id.as_str());
        map.insert(id.as_str(), x);
    }
    (map.len() == arr.len()).then_some((order, map))
}

enum Mv {
    Conflict,
    Val(Option<R>),
}

fn merge_val(b: Option<&R>, m: Option<&R>, t: Option<&R>, resolve: bool) -> Mv {
    if same(m, t) {
        return Mv::Val(m.cloned());
    }
    if same(b, m) {
        return Mv::Val(t.cloned());
    }
    if same(b, t) {
        return Mv::Val(m.cloned());
    }
    if let (Some(mo), Some(to)) = (as_obj(m), as_obj(t)) {
        if b.is_none() || as_obj(b).is_some() {
            // 자기 키만 읽는다(프로토타입 없음) — 키 __proto__·toString 도 데이터로 남는다
            let bo = as_obj(b);
            let mut out: Vec<(String, R)> = Vec::new();
            let keys = mo.entries.iter().map(|(k, _)| k).chain(to.entries.iter().map(|(k, _)| k).filter(|k| mo.get(k).is_none()));
            for k in keys {
                match merge_val(bo.and_then(|o| o.get(k)), mo.get(k), to.get(k), resolve) {
                    Mv::Conflict => return Mv::Conflict,
                    Mv::Val(Some(r)) => out.push((k.clone(), r)),
                    Mv::Val(None) => {}
                }
            }
            return Mv::Val(Some(Rc::new(J::Obj(Obj::new(out)))));
        }
    }
    let empty: (Vec<&str>, HashMap<&str, &R>) = (Vec::new(), HashMap::new());
    let (mm, tm) = (by_id(m), by_id(t));
    let bm = if b.is_none() { Some(empty) } else { by_id(b) };
    if let (Some((m_order, m_map)), Some((t_order, t_map)), Some((_, b_map))) = (mm, tm, bm) {
        let mut out: Vec<R> = Vec::new();
        // 내 순서, 그 뒤 서버에만 새로 생긴 것
        for id in m_order.iter().chain(t_order.iter().filter(|id| !m_map.contains_key(*id))) {
            match merge_val(b_map.get(id).copied(), m_map.get(id).copied(), t_map.get(id).copied(), resolve) {
                Mv::Conflict => return Mv::Conflict,
                Mv::Val(Some(r)) => out.push(r),
                Mv::Val(None) => {}
            }
        }
        return Mv::Val(Some(Rc::new(J::Arr(out))));
    }
    if resolve {
        Mv::Val(m.cloned())
    } else {
        Mv::Conflict
    }
}

/// 값을 되읽으면 같은 f64 가 되는 가장 짧은 십진 숫자열과 10 의 지수(`d.ddd × 10^지수`).
/// Rust 의 `{:e}` 는 같은 길이 후보 둘이 정확히 한가운데일 때 올림을 고르고 JS(ECMAScript Number::toString)는 마지막 자리가 짝수인 쪽을 고른다 — 그 경우만 JS 쪽으로 맞춘다.
fn shortest_digits(x: f64) -> (String, i32) {
    let split = |s: &str| -> (String, i32) {
        let (mant, exp) = s.split_once('e').unwrap_or((s, "0"));
        (mant.chars().filter(|c| *c != '.').collect(), exp.parse().unwrap_or(0))
    };
    let (digits, e) = split(&format!("{:e}", x));
    let k = digits.len();
    // 한가운데 여부: k+1 자리로 반올림한 값의 끝이 5 이고 정확한 값이 거기서 끝나면(뒤가 전부 0) 둘의 한가운데다
    let at_k1 = format!("{:.*e}", k, x);
    if split(&at_k1).0.ends_with('5') {
        let exact = format!("{:.*e}", k + 800, x);
        let (exact_digits, _) = split(&exact);
        if exact_digits[k + 1..].bytes().all(|b| b == b'0') && digits.as_bytes()[k - 1] % 2 == 1 && digits.as_bytes()[k - 1] > b'1' {
            let mut down = digits.clone().into_bytes();
            down[k - 1] -= 1;
            let down = String::from_utf8(down).unwrap_or_default();
            // 아래쪽 후보도 같은 수로 읽혀야 한다(2 의 거듭제곱 경계에서는 아래쪽 간격이 반이라 안 읽힐 수 있다)
            let text = format!("{}e{e}", if k > 1 { format!("{}.{}", &down[..1], &down[1..]) } else { down.clone() });
            if text.parse::<f64>() == Ok(x) {
                return (down, e);
            }
        }
    }
    (digits, e)
}

/// JS `Number.prototype.toString` 과 같은 글(JSON.stringify 가 쓰는 꼴). 유한하지 않은 수는 JSON 처럼 null
pub(crate) fn js_number(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    if !x.is_finite() {
        return "null".to_string();
    }
    let (digits, e) = shortest_digits(x.abs());
    let k = digits.len() as i32;
    let n = e + 1;
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e1 = n - 1;
        let sign = if e1 < 0 { '-' } else { '+' };
        if k == 1 {
            format!("{digits}e{sign}{}", e1.abs())
        } else {
            format!("{}.{}e{sign}{}", &digits[..1], &digits[1..], e1.abs())
        }
    };
    if x < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

/// JS `JSON.stringify` 의 문자열 따옴표. 글 경계 부호의 짝 없는 서로게이트(ESC + U+E000~E7FF)는 JS 처럼 `\udxxx` 로 쓰고,
/// 부호화된 U+FFFE(ESC ESC)는 그대로 둔다 — 글 경계 밖에서 풀린다
pub(crate) fn quote(s: &str, out: &mut String) {
    out.push('"');
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            ESC => match it.peek().copied() {
                Some(ESC) => {
                    it.next();
                    out.push(ESC);
                    out.push(ESC);
                }
                Some(m) if (MARK_BASE..=MARK_END).contains(&(m as u32)) => {
                    it.next();
                    out.push_str(&format!("\\u{:04x}", 0xD800 + (m as u32 - MARK_BASE)));
                }
                _ => out.push(ESC),
            },
            c => out.push(c),
        }
    }
    out.push('"');
}

/// JS `JSON.stringify(값, null, gap)`. gap 이 비면 한 줄
fn stringify(v: &J, gap: &str, depth: usize, out: &mut String) {
    let pad = |out: &mut String, d: usize| {
        out.push('\n');
        for _ in 0..d {
            out.push_str(gap);
        }
    };
    match v {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => out.push_str(&js_number(*n)),
        J::Str(s) => quote(s, out),
        J::Arr(a) if a.is_empty() => out.push_str("[]"),
        J::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if !gap.is_empty() {
                    pad(out, depth + 1);
                }
                stringify(x, gap, depth + 1, out);
            }
            if !gap.is_empty() {
                pad(out, depth);
            }
            out.push(']');
        }
        J::Obj(o) if o.entries.is_empty() => out.push_str("{}"),
        J::Obj(o) => {
            out.push('{');
            for (i, (k, x)) in o.entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if !gap.is_empty() {
                    pad(out, depth + 1);
                }
                quote(k, out);
                out.push(':');
                if !gap.is_empty() {
                    out.push(' ');
                }
                stringify(x, gap, depth + 1, out);
            }
            if !gap.is_empty() {
                pad(out, depth);
            }
            out.push('}');
        }
    }
}

/// JS 정규식 `\s` 에 드는 글자(`\S` 가 아닌 것)
pub(crate) fn is_js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// 옛 판의 `/\n([ \t]+)\S/.exec(mine)?.[1] ?? ""` — 첫 들여쓰기 줄의 공백·탭 묶음
fn indent_of(mine: &str) -> &str {
    let mut from = 0;
    while let Some(p) = mine[from..].find('\n') {
        let start = from + p + 1;
        let rest = &mine[start..];
        let run = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if run > 0 && rest[run..].chars().next().is_some_and(|c| !is_js_space(c)) {
            return &rest[..run];
        }
        from = start;
    }
    ""
}

/// json 병합의 결과
#[derive(Debug, PartialEq, Eq)]
pub enum JsonMerge {
    /// 합친 글
    Merged(String),
    /// 겹침
    Conflict,
    /// 셋 중 하나라도 JSON 이 아님(줄 병합으로 넘긴다)
    NotJson,
    /// 셋 다 JSON 이지만 하나가 깊이 상한(`MAX_DEPTH`)을 넘어 값을 못 다룸 — 줄 병합으로 내려가면 깨진 JSON 을 저장하므로 충돌로 본다
    TooDeep,
}

/// json 키 단위 3방향 병합(.canvas·설정)
pub fn merge_json(base: &str, mine: &str, theirs: &str, resolve: bool) -> JsonMerge {
    // 셋을 다 읽은 뒤에 가른다: 하나라도 JSON 이 아니면 NotJson(옛 판과 같게 줄 병합), 모두 JSON 인데 깊으면 TooDeep
    let (b, m, t) = (parse(base), parse(mine), parse(theirs));
    if matches!(b, Parsed::Invalid) || matches!(m, Parsed::Invalid) || matches!(t, Parsed::Invalid) {
        return JsonMerge::NotJson;
    }
    let (Parsed::Ok(b), Parsed::Ok(m), Parsed::Ok(t)) = (b, m, t) else { return JsonMerge::TooDeep };
    match merge_val(Some(&b), Some(&m), Some(&t), resolve) {
        Mv::Conflict | Mv::Val(None) => JsonMerge::Conflict,
        Mv::Val(Some(r)) => {
            let indent = indent_of(mine);
            // JSON.stringify 는 들여쓰기를 앞 10글자까지만 쓴다
            let gap = &indent[..indent.len().min(10)];
            let mut out = String::new();
            stringify(&r, gap, 0, &mut out);
            if mine.ends_with('\n') {
                out.push('\n');
            }
            JsonMerge::Merged(out)
        }
    }
}

fn is_json_path(path: &str) -> bool {
    let p = path.as_bytes();
    let ends = |suffix: &str| p.len() >= suffix.len() && p[p.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes());
    ends(".canvas") || ends(".json")
}

/// 경로 종류에 맞게 병합: .canvas·.json 은 키 단위(json 이 아니면 줄 단위), 그 밖은 줄 단위. 겹침이면 None
pub fn merge_text(path: &str, base: &str, mine: &str, theirs: &str, resolve: bool) -> Option<String> {
    if is_json_path(path) {
        match merge_json(base, mine, theirs, resolve) {
            JsonMerge::Merged(s) => return Some(s),
            JsonMerge::Conflict | JsonMerge::TooDeep => return None,
            JsonMerge::NotJson => {}
        }
    }
    merge3(base, mine, theirs, resolve)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_merge_basics() {
        assert_eq!(merge3("a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n", false).as_deref(), Some("A\nb\nC\n"));
        assert_eq!(merge3("a\nb\n", "A\nb\n", "X\nb\n", false), None); // 같은 자리 다른 수정
        assert_eq!(merge3("a\nb\n", "A\nb\n", "X\nb\n", true).as_deref(), Some("A\nX\nb\n"));
        assert_eq!(merge3("a\n", "a\n", "b\n", false).as_deref(), Some("b\n"));
        assert_eq!(merge3("", "x\n", "y\n", true).as_deref(), Some("x\ny\n"));
    }

    #[test]
    fn join_keeps_crlf_of_mine() {
        assert_eq!(join_both("a\r\nb", "c"), "a\r\nb\r\nc");
        assert_eq!(join_both("a", "c"), "a\nc");
        assert_eq!(join_both("", "c"), "c");
    }

    #[test]
    #[allow(clippy::excessive_precision)] // 한가운데 동률 사례는 일부러 17자리 정확한 값을 쓴다
    fn js_number_text() {
        for (x, want) in [(0.0, "0"), (-0.0, "0"), (1.0, "1"), (-120.0, "-120"), (0.1, "0.1"), (1e21, "1e+21"), (1e-7, "1e-7"), (123456789012345680000.0, "123456789012345680000"), (1.5e300, "1.5e+300"), (0.000001, "0.000001"), (12345.678, "12345.678"), (2163378079421818.25, "2163378079421818.2"), (2163378079421818.75, "2163378079421818.8")] {
            assert_eq!(js_number(x), want, "{x}");
        }
    }

    #[test]
    fn json_merge_canvas_like() {
        let base = "{\n  \"nodes\": [{\"id\": \"a\", \"x\": 0}, {\"id\": \"b\", \"x\": 5}],\n  \"edges\": []\n}\n";
        let mine = "{\n  \"nodes\": [{\"id\": \"a\", \"x\": 10}, {\"id\": \"b\", \"x\": 5}],\n  \"edges\": []\n}\n";
        let theirs = "{\n  \"nodes\": [{\"id\": \"a\", \"x\": 0}, {\"id\": \"b\", \"x\": 5}, {\"id\": \"c\", \"x\": 1}],\n  \"edges\": []\n}\n";
        let JsonMerge::Merged(out) = merge_json(base, mine, theirs, false) else { panic!("합쳐져야 한다") };
        assert_eq!(out, "{\n  \"nodes\": [\n    {\n      \"id\": \"a\",\n      \"x\": 10\n    },\n    {\n      \"id\": \"b\",\n      \"x\": 5\n    },\n    {\n      \"id\": \"c\",\n      \"x\": 1\n    }\n  ],\n  \"edges\": []\n}\n");
        assert_eq!(merge_json("{\"a\":1}", "{\"a\":2}", "{\"a\":3}", false), JsonMerge::Conflict);
        assert_eq!(merge_json("x", "{}", "{}", false), JsonMerge::NotJson);
    }

    #[test]
    fn integer_keys_come_first_like_js() {
        let JsonMerge::Merged(out) = merge_json("{}", "{\"b\":1,\"2\":2,\"1\":3}", "{\"b\":1,\"2\":2,\"1\":3,\"c\":4}", true) else { panic!() };
        assert_eq!(out, "{\"1\":3,\"2\":2,\"b\":1,\"c\":4}");
    }

    #[test]
    fn indent_detection() {
        assert_eq!(indent_of("{\n\t\"a\": 1\n}"), "\t");
        assert_eq!(indent_of("{\"a\":1}"), "");
        assert_eq!(indent_of("{\n   \n  \"a\": 1\n}"), "  ");
    }

    #[test]
    fn json_reader_follows_js_json_parse_grammar() {
        for bad in ["", " ", "01", "1.", ".5", "+1", "-", "[1,]", "{\"a\":1,}", "{'a':1}", "[1 2]", "\"\\x\"", "\"\\u12\"", "\"a\nb\"", "nul", "[", "{\"a\"}", "1 2", "\u{feff}1", "NaN", "[1]]", "{\"a\":}", "[,1]", "\"\\ud83d\\u12\"", "1e", "1e+", "--1", "tru", "{\"a\" 1}"] {
            assert!(matches!(parse(bad), Parsed::Invalid), "{bad:?} 는 JSON.parse 도 못 읽는다");
        }
        for good in ["0", "-0", "1e400", "-1e400", "1e-400", " [] ", "{}", "\"\\ud83d\"", "\"\\udc00x\"", "[1,2,[3,{\"a\":null}]]", "\"\u{2028}\"", "{\"a\":1,\"a\":2}", "\t\r\n 1E+2 \n"] {
            assert!(matches!(parse(good), Parsed::Ok(_)), "{good:?} 는 JSON.parse 가 읽는다");
        }
    }

    #[test]
    fn json_keeps_first_position_for_duplicate_keys_and_infinities_become_null() {
        let JsonMerge::Merged(out) = merge_json("{}", "{\"a\":1,\"b\":2,\"a\":3,\"n\":1e400}", "{}", true) else { panic!() };
        assert_eq!(out, "{\"a\":3,\"b\":2,\"n\":null}");
    }

    #[test]
    fn lone_surrogate_escapes_survive_a_json_merge() {
        // 짝 없는 서로게이트 이스케이프는 읽어 담았다가 JS 처럼 \udxxx 로 되쓴다
        let base = "{\"a\":\"\\ud83d\",\"k\":1}";
        let JsonMerge::Merged(out) = merge_json(base, "{\"a\":\"\\ud83d\",\"k\":1,\"m\":\"\\udc00x\"}", "{\"a\":\"\\ud83d\",\"k\":1,\"t\":2}", false) else { panic!() };
        assert_eq!(out, "{\"a\":\"\\ud83d\",\"k\":1,\"m\":\"\\udc00x\",\"t\":2}");
        // 짝이 맞는 이스케이프는 한 글자
        let JsonMerge::Merged(out) = merge_json("{}", "{\"a\":\"\\ud83d\\ude00\"}", "{}", true) else { panic!() };
        assert_eq!(out, "{\"a\":\"\u{1F600}\"}");
        // 날것 부호(껍데기가 넘긴 짝 없는 서로게이트)와 이스케이프는 같은 값이고, 날것 높은 쪽 + 이스케이프 낮은 쪽은 한 글자로 합쳐진다
        let raw_high = format!("{{\"a\":\"{ESC}\u{e000}\\ude00\"}}");
        let JsonMerge::Merged(out) = merge_json("{}", &raw_high, "{}", true) else { panic!() };
        assert_eq!(out, "{\"a\":\"\u{10200}\"}"); // U+D800 + U+DE00
        // 글자 U+FFFE 는 부호에서 두 번 쓰고, 이스케이프로 읽은 U+FFFE 도 같은 부호가 된다
        let JsonMerge::Merged(out) = merge_json("{}", "{\"a\":\"\\ufffe\"}", "{}", true) else { panic!() };
        assert_eq!(out, format!("{{\"a\":\"{ESC}{ESC}\"}}"));
    }

    #[test]
    fn deep_json_is_conflict_not_a_crash_or_a_line_merge() {
        let wrap = |n: usize, leaf: &str| format!("{}{leaf}{}", "[".repeat(n), "]".repeat(n));
        assert!(matches!(parse(&wrap(MAX_DEPTH, "1")), Parsed::Ok(_)));
        assert!(matches!(parse(&wrap(MAX_DEPTH + 1, "1")), Parsed::TooDeep));
        // 아주 깊어도 스택을 안 쓰고(힙 틀 목록), 닫히지 않은 글은 JSON 이 아니다
        assert!(matches!(parse(&wrap(200_000, "1")), Parsed::TooDeep));
        assert!(matches!(parse(&"[".repeat(200_000)), Parsed::Invalid));
        assert!(matches!(parse(&format!("{}1{}", "{\"a\":".repeat(100_000), "}".repeat(100_000))), Parsed::TooDeep));
        assert_eq!(merge_json(&wrap(600, "1"), &wrap(600, "2"), &wrap(600, "3"), true), JsonMerge::TooDeep);
        assert_eq!(merge_json("x", &wrap(600, "2"), &wrap(600, "3"), true), JsonMerge::NotJson);
        assert_eq!(merge_text("a.json", &wrap(600, "1"), &wrap(600, "2"), &wrap(600, "3"), true), None);
    }

    #[test]
    fn path_kind_is_case_insensitive() {
        assert!(is_json_path("A/b.CANVAS") && is_json_path("x.Json") && !is_json_path("x.md") && !is_json_path("x.json.bak"));
    }
}
