//! 노트 속성(머리말 YAML) 왕복 보존 고치기 — 옛 `web/js/props/propyaml.js` 의 Rust 판(R0625 3단계 둘째 묶음).
//! 읽기는 `frontmatter::read`(키마다 원문 줄 범위)를 쓰고, 여기서는 바꾼 키의 줄만 다시 쓴다.
//! 지키는 것: 다른 키·주석·빈 줄·순서·줄바꿈(CRLF)·BOM·모르는 형식(앵커·여러 줄 값 등)은 글자 하나 안 바뀜.
//! 바꾼 키도 원래 모양을 따른다: 따옴표 종류, 목록의 블록(- 가)/흐름([가, 나]) 모양, 들여쓰기, 줄 끝 주석, 안 바뀐 항목 줄.

use crate::frontmatter::{equal_value, guard_write, read, Entry, ErrKind, Fm, FmErr};
use crate::jsstr::{has_control, number_to_string, trim, trim_start};
use crate::merge3::{is_js_space, quote};
use crate::yaml::{assert_key, core_string, key_text, parse_scalar, strip_comment, to_js_string, Y};

/// 속성 한 줄 요약(`listProps` 의 항목)
pub struct Item {
    pub key: String,
    /// 값(못 읽은 속성은 없음 = JS 의 undefined)
    pub value: Option<Y>,
    pub unsupported: Option<String>,
}

pub struct Listing {
    pub present: bool,
    pub error: Option<String>,
    pub items: Vec<Item>,
}

/// 머리말 속성 목록(파일 순서). 읽지 못하면 error
pub fn list_props(text: &str) -> Listing {
    match read(text, false) {
        Err(e) => Listing { present: opens_frontmatter(text), error: Some(e.message()), items: Vec::new() },
        Ok(fm) => {
            let items = fm.entries.iter().map(|(k, _)| Item { key: k.clone(), value: fm.data_get(k).cloned(), unsupported: fm.unsupported.iter().find(|(u, _)| u == k).map(|(_, m)| m.clone()) }).collect();
            Listing { present: fm.present, error: None, items }
        }
    }
}

/// `/^﻿?---[ \t]*\r?\n/u.test(text)`
pub fn opens_frontmatter(text: &str) -> bool {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(r) = t.strip_prefix("---") else { return false };
    let r = r.trim_start_matches([' ', '\t']);
    r.strip_prefix('\r').unwrap_or(r).starts_with('\n')
}

/// 따옴표 없이 써도 같은 글로 읽히나(다른 YAML 읽개에서도 헷갈리지 않게 앞 글자도 본다)
fn plain_ok(s: &str, flow: bool) -> bool {
    if s.is_empty() || s != trim(s) || has_control(s) {
        return false;
    }
    if s.starts_with(['-', '?', ':', ',', '%', '@', '`', '!', '&', '*', '|', '>', '\'', '"', '#', '[', ']', '{', '}']) {
        return false;
    }
    if flow && s.contains([',', '[', ']', '{', '}']) {
        return false;
    }
    if !core_string(s) {
        return false; // 다른 YAML 읽개(코어 스키마)에서 숫자·참거짓으로 바뀌는 글
    }
    matches!(parse_scalar(s, None, 0), Ok(Y::Str(t)) if t == s)
}

/// 값 하나 → YAML 글(prev = 원래 값 글: 따옴표 종류를 따른다)
pub fn encode_scalar(v: &Y, prev: &str, flow: bool) -> Result<String, FmErr> {
    match v {
        Y::Null | Y::Undef => return Ok(if flow { "null".into() } else { String::new() }),
        Y::Bool(b) => return Ok(b.to_string()),
        Y::Num(n) => {
            if !n.is_finite() || n.fract() == 0.0 && n.abs() > 9_007_199_254_740_991.0 {
                return Err(FmErr::plain("정확히 저장할 수 없는 숫자예요."));
            }
            return Ok(number_to_string(*n));
        }
        _ => {}
    }
    let s = to_js_string(v);
    let p = trim(prev);
    if p.starts_with('\'') && !has_control(&s) {
        return Ok(format!("'{}'", s.replace('\'', "''")));
    }
    if p.starts_with('"') {
        let mut out = String::new();
        quote(&s, &mut out);
        return Ok(out);
    }
    if plain_ok(&s, flow) {
        return Ok(s);
    }
    let mut out = String::new();
    quote(&s, &mut out);
    Ok(out)
}

/// `/^\s*-(?:\s|$)/u`
fn is_item_line(c: &str) -> bool {
    trim_start(c).strip_prefix('-').is_some_and(|r| r.chars().next().is_none_or(is_js_space))
}

fn is_comment_line(c: &str) -> bool {
    trim(strip_comment(c)).is_empty() && !trim(c).is_empty()
}

fn check_value(v: &Y) -> Result<(), FmErr> {
    let ok = |x: &Y| match x {
        Y::Null | Y::Str(_) | Y::Bool(_) => true,
        Y::Num(n) => n.is_finite(),
        _ => false,
    };
    // 구멍(Hole)은 옛 `every` 가 건너뛴 자리
    let ok_item = |x: &Y| matches!(x, Y::Hole) || ok(x);
    let good = ok(v) || matches!(v, Y::List(a) if a.iter().all(ok_item));
    if !good {
        return Err(FmErr::plain("속성 값은 글·숫자·참/거짓·빈 값 또는 그 목록이어야 해요."));
    }
    Ok(())
}

/// `[` 뒤(빈칸 사이를 두고) `quote` 가 오는 곳이 글 어디에든 있나
fn has_open_quote(s: &str, quote: char) -> bool {
    let mut from = 0;
    while let Some(p) = s[from..].find('[') {
        let rest = trim_start(&s[from + p + 1..]);
        if rest.starts_with(quote) {
            return true;
        }
        from += p + 1;
    }
    false
}

/// 한 키의 새 줄들(맨 끝 줄바꿈 없음). entry = 원래 자리(없으면 새 키), old = 원래 값
fn entry_text(fm: &Fm, key: &str, value: &Y, entry: Option<&Entry>, old: Option<&Y>, eol: &str) -> Result<String, FmErr> {
    let header = entry.map_or("", |e| fm.header(e));
    let colon = entry.map_or(0, |e| e.colon);
    let prefix = if entry.is_some() { header[..colon + 1].to_string() } else { format!("{}:", key_text(key)) };
    let after_colon = if entry.is_some() { &header[colon + 1..] } else { "" };
    let gap_len = after_colon.len() - after_colon.trim_start_matches([' ', '\t']).len();
    let gap = if gap_len > 0 { &after_colon[..gap_len] } else { " " };
    let bare = if entry.is_some() { strip_comment(header) } else { "" };
    let head_comment = if entry.is_some() { trim(&header[bare.len()..]) } else { "" };
    let old_raw_val = entry.map_or("", |e| trim(strip_comment(&e.val)));
    let sub: Vec<&str> = entry.map_or_else(Vec::new, |e| fm.entry_lines(e)[1..].iter().map(|l| fm.content(l)).collect());
    let keep_comments: Vec<&str> = sub.iter().copied().filter(|c| is_comment_line(c)).collect();
    let with_comment = |line: String| if head_comment.is_empty() { line } else { format!("{line} {head_comment}") };
    let join = |first: String, rest: &[String]| {
        let mut parts: Vec<&str> = vec![first.as_str()];
        parts.extend(rest.iter().map(String::as_str));
        parts.extend(keep_comments.iter().copied());
        parts.join(eol)
    };
    if let Y::List(items) = value {
        // 빈 [] 에 항목을 넣으면 블록 목록(- 가)
        let empty_flow = old_raw_val.strip_prefix('[').is_some_and(|r| trim_start(r) == "]");
        let was_flow = old_raw_val.starts_with('[') && !empty_flow;
        let was_block = entry.is_some() && old_raw_val.is_empty() && sub.iter().any(|c| is_item_line(c));
        if items.is_empty() {
            return Ok(join(with_comment(format!("{prefix}{gap}[]")), &[]));
        }
        if was_flow {
            let q = if has_open_quote(old_raw_val, '\'') {
                "'"
            } else if has_open_quote(old_raw_val, '"') {
                "\""
            } else {
                ""
            };
            // 구멍은 옛 `map` 이 건너뛰어 `join` 에서 빈 글이 된다
            let encoded = items.iter().map(|x| if matches!(x, Y::Hole) { Ok(String::new()) } else { encode_scalar(x, q, true) }).collect::<Result<Vec<_>, _>>()?;
            return Ok(join(with_comment(format!("{prefix}{gap}[{}]", encoded.join(", "))), &[]));
        }
        // 블록 목록: 들여쓰기·대시 뒤 칸은 원래 첫 항목을 따르고, 같은 자리 같은 값 항목은 원래 줄 그대로
        let item_lines: Vec<&str> = if was_block { sub.iter().copied().filter(|c| is_item_line(c)).collect() } else { Vec::new() };
        let (indent, sp) = item_lines.first().and_then(|l| dash_parts(l)).unwrap_or(("  ", " "));
        let old_items: Option<&[Y]> = match old {
            Some(Y::List(a)) if was_block && a.len() == item_lines.len() => Some(a),
            _ => None,
        };
        let strip_dash = |s: &str| -> String { trim_start(s).strip_prefix('-').map_or(s, trim_start).to_string() };
        let first_raw = item_lines.first().map_or_else(String::new, |l| strip_dash(l));
        let mut used = vec![false; item_lines.len()];
        let mut lines: Vec<String> = Vec::new();
        for (i, x) in items.iter().enumerate() {
            if matches!(x, Y::Hole) {
                lines.push(String::new()); // 옛 `map` 이 건너뛴 자리 — 펼친 뒤 `join` 에서 빈 줄
                continue;
            }
            // 같은 값 항목은 원래 줄(따옴표·주석) 그대로 — 자리가 바뀌어도
            let j = old_items.and_then(|o| o.iter().enumerate().position(|(k, ov)| !used[k] && equal_value(ov, x)));
            if let Some(j) = j {
                used[j] = true;
                lines.push(item_lines[j].to_string());
                continue;
            }
            let prev_raw = if old_items.is_some() && i < item_lines.len() { strip_dash(item_lines[i]) } else { first_raw.clone() };
            let prev = if prev_raw.starts_with(['\'', '"']) { prev_raw.as_str() } else { "" };
            lines.push(format!("{indent}-{sp}{}", encode_scalar(x, prev, false)?));
        }
        return Ok(join(with_comment(prefix), &lines));
    }
    let enc = encode_scalar(value, if matches!(old, Some(Y::List(_))) { "" } else { old_raw_val }, false)?;
    let line = if enc.is_empty() { prefix } else { format!("{prefix}{gap}{enc}") };
    Ok(join(with_comment(line), &[]))
}

/// `/^(\s*)-(\s+)/u` 의 두 묶음
fn dash_parts(l: &str) -> Option<(&str, &str)> {
    let rest = trim_start(l);
    let indent = &l[..l.len() - rest.len()];
    let after = rest.strip_prefix('-')?;
    let sp_len = after.len() - trim_start(after).len();
    (sp_len > 0).then(|| (indent, &after[..sp_len]))
}

/// 키 하나 넣기·바꾸기. 값이 같으면 원문 그대로 돌려준다(BOM·줄바꿈 포함)
pub fn set_prop(text: &str, key: &str, value: &Y) -> Result<String, FmErr> {
    assert_key(key, None)?;
    if key.starts_with('@') {
        return Err(FmErr::plain("@ 로 시작하는 이름은 쓸 수 없어요."));
    }
    check_value(value)?;
    let fm = read(text, false)?;
    let entry = fm.entry(key);
    let old = fm.data_get(key);
    if entry.is_some() && !fm.is_unsupported(key) && equal_value(old.unwrap_or(&Y::Undef), value) {
        return Ok(text.to_string());
    }
    let eol = fm.eol();
    let body = entry_text(&fm, key, value, entry, old, eol)?;
    guard_write(&fm)?;
    let bom = &text[..if fm.bom { 3 } else { 0 }];
    if !fm.present {
        return Ok(format!("{bom}---{eol}{body}{eol}---{eol}{}", &text[bom.len()..]));
    }
    let Some(entry) = entry else {
        return Ok(format!("{}{body}{eol}{}", &text[..fm.close_start], &text[fm.close_start..]));
    };
    let last = fm.entry_lines(entry).last().copied().map_or("", |l| fm.raw(&l));
    let tail = if last.ends_with('\n') { eol } else { "" };
    Ok(format!("{}{body}{tail}{}", &text[..entry.start], &text[entry.end..]))
}

/// 키 하나 빼기. 마지막 키를 빼서 머리말이 비면(주석도 없으면) 머리말째 뺀다
pub fn remove_prop(text: &str, key: &str) -> Result<String, FmErr> {
    let fm = read(text, false)?;
    let Some(entry) = fm.entry(key) else { return Ok(text.to_string()) };
    guard_write(&fm)?;
    let out = format!("{}{}", &text[..entry.start], &text[entry.end..]);
    if fm.entries.len() == 1 {
        let after = read(&out, false)?;
        if after.present && trim(&out[after.open_end..after.close_start]).is_empty() {
            let bom = if after.bom { 3 } else { 0 };
            return Ok(format!("{}{}", &out[..bom], &out[after.end..]));
        }
    }
    Ok(out)
}

/// 키 하나를 target 키 앞(after=false)·뒤(after=true)로 옮긴다. 줄은 글자 그대로
pub fn move_prop(text: &str, key: &str, target: &str, after: bool) -> Result<String, FmErr> {
    if key == target {
        return Ok(text.to_string());
    }
    let fm = read(text, false)?;
    let Some(e) = fm.entry(key) else { return Ok(text.to_string()) };
    if fm.entry(target).is_none() {
        return Ok(text.to_string());
    }
    guard_write(&fm)?;
    let mut seg = text[e.start..e.end].to_string();
    if !seg.ends_with('\n') {
        seg.push_str(fm.eol()); // 머리말 안 키는 늘 닫는 줄 앞이라 줄바꿈이 있지만 혹시 몰라
    }
    let cut = format!("{}{}", &text[..e.start], &text[e.end..]);
    let moved = read(&cut, false)?;
    let Some(t) = moved.entry(target) else {
        return Err(FmErr { kind: ErrKind::Type, msg: format!("Cannot read properties of undefined (reading '{}')", if after { "end" } else { "start" }), line: None, pos: None });
    };
    let at = if after { t.end } else { t.start };
    Ok(format!("{}{seg}{}", &cut[..at], &cut[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontmatter::{rename_key, update_frontmatter};

    fn s(v: &str) -> Y {
        Y::Str(v.into())
    }

    #[test]
    fn set_adds_creates_and_keeps_shape() {
        assert_eq!(set_prop("", "제목", &s("v")).unwrap(), "---\n제목: v\n---\n");
        assert_eq!(set_prop("본문", "a", &Y::Num(1.0)).unwrap(), "---\na: 1\n---\n본문");
        let t = "---\na: 'x' # 주석\nb: 2\n---\n본문";
        assert_eq!(set_prop(t, "a", &s("y z")).unwrap(), "---\na: 'y z' # 주석\nb: 2\n---\n본문");
        assert_eq!(set_prop(t, "a", &s("x")).unwrap(), t, "같은 값은 그대로");
        assert_eq!(set_prop(t, "c", &Y::Bool(true)).unwrap(), "---\na: 'x' # 주석\nb: 2\nc: true\n---\n본문");
    }

    #[test]
    fn list_shapes_follow_the_old_value() {
        let flow = "---\ntags: [a, 'b']\n---\n";
        assert_eq!(set_prop(flow, "tags", &Y::List(vec![s("a"), s("c d")])).unwrap(), "---\ntags: [a, c d]\n---\n");
        let block = "---\ntags:\n  - a\n  - \"b\"\n---\n";
        assert_eq!(set_prop(block, "tags", &Y::List(vec![s("a"), s("b"), s("c")])).unwrap(), "---\ntags:\n  - a\n  - \"b\"\n  - c\n---\n");
        assert_eq!(set_prop("---\ntags: []\n---\n", "tags", &Y::List(vec![s("x")])).unwrap(), "---\ntags:\n  - x\n---\n");
        assert_eq!(set_prop(block, "tags", &Y::List(vec![])).unwrap(), "---\ntags: []\n---\n");
    }

    #[test]
    fn remove_move_rename() {
        let t = "---\na: 1\nb: 2\nc: 3\n---\n본문";
        assert_eq!(remove_prop(t, "b").unwrap(), "---\na: 1\nc: 3\n---\n본문");
        assert_eq!(remove_prop("---\na: 1\n---\n본문", "a").unwrap(), "본문");
        assert_eq!(move_prop(t, "c", "a", false).unwrap(), "---\nc: 3\na: 1\nb: 2\n---\n본문");
        assert_eq!(move_prop(t, "a", "b", true).unwrap(), "---\nb: 2\na: 1\nc: 3\n---\n본문");
        assert_eq!(rename_key(t, "b", "true").unwrap(), "---\na: 1\n\"true\": 2\nc: 3\n---\n본문");
        assert!(rename_key(t, "b", "a").unwrap_err().message().contains("이미"));
    }

    #[test]
    fn update_frontmatter_keeps_comments_and_eol() {
        let t = "---\r\n제목: '가을 # 1' # 메모\r\n점수: 2\r\n---\r\n# 본문";
        assert_eq!(update_frontmatter(t, "제목", &s("새 ' 제목")).unwrap(), "---\r\n제목: '새 '' 제목' # 메모\r\n점수: 2\r\n---\r\n# 본문");
        assert_eq!(update_frontmatter(t, "제목", &s("가을 # 1")).unwrap(), t);
    }

    #[test]
    fn lone_cr_in_head_is_refused_not_corrupted() {
        let t = "---\na: 1\rx\nb: 2\n---\n본문";
        assert!(set_prop(t, "b", &Y::Num(3.0)).is_err());
    }

    #[test]
    fn opens_matches_the_old_regex() {
        assert!(opens_frontmatter("---\n"));
        assert!(opens_frontmatter("\u{feff}---  \r\nx"));
        assert!(!opens_frontmatter("--\n"));
        assert!(!opens_frontmatter("---"));
        assert!(!opens_frontmatter("---\rx"));
    }
}
