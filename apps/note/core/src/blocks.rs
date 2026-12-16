//! 블록 나무 — `web/js/blocks/model.js` 의 `parseBlocks` 계산 부분의 Rust 판(R0625 3단계 다섯째 묶음).
//! 글은 UTF-16 코드 단위(`&[u16]`)로 받아 옛 JS 정규식이 코드 단위로 읽던 것과 같게 읽는다(짝 없는 서로게이트·`\s`·`.` 가 줄끝 글자에서 멈추는 것까지).
//! 돌려주는 것은 블록마다 정수 13 개(`REC`)를 앞에서부터(부모가 자식보다 앞) 이어 붙인 배열이다. 글(언어·알림 종류)은 줄 안 위치만 주고 JS 가 잘라 `toLowerCase()` 한다.
//! 재귀 없이(명시적 스택) 돌아서 아주 깊은 목록도 스택을 넘지 않는다(옛 JS 는 깊이 수천에서 `RangeError`).

/// 블록 하나의 칸 수
pub const REC: usize = 13;

pub const K_FRONTMATTER: i32 = 0;
pub const K_HEADING: i32 = 1;
pub const K_PARAGRAPH: i32 = 2;
pub const K_LIST: i32 = 3;
pub const K_QUOTE: i32 = 4;
pub const K_CALLOUT: i32 = 5;
pub const K_CODE: i32 = 6;
pub const K_COLUMNS: i32 = 7;
pub const K_DB: i32 = 8;
pub const K_MATH: i32 = 9;
pub const K_HR: i32 = 10;
pub const K_TABLE: i32 = 11;

type S<'a> = &'a [u16];

const SP: u16 = b' ' as u16;
const TAB: u16 = b'\t' as u16;
const GT: u16 = b'>' as u16;
const HASH: u16 = b'#' as u16;
const BT: u16 = b'`' as u16;
const TILDE: u16 = b'~' as u16;
const DOLLAR: u16 = b'$' as u16;
const PIPE: u16 = b'|' as u16;
const DASH: u16 = b'-' as u16;

/// JS 의 빈칸 글자(`\s`·`String.prototype.trim`): 탭·줄바꿈 따위, 빈칸, U+00A0, U+1680, U+2000~200A, U+2028·2029, U+202F, U+205F, U+3000, U+FEFF
fn ws(u: u16) -> bool {
    matches!(u, 9..=13 | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}

/// 정규식 `.` 가 못 넘는 글자(줄끝 글자). 줄은 `\n` 으로 나눠 놓아 `\n` 은 없다
fn term(u: u16) -> bool {
    matches!(u, 0x0A | 0x0D | 0x2028 | 0x2029)
}

fn is_empty_line(s: S) -> bool {
    s.iter().all(|&u| ws(u))
}

fn indent_of(s: S) -> usize {
    s.iter().take_while(|&&u| u == SP).count()
}

/// `^ {0,3}` 뒤 위치(빈칸이 4 개 이상이면 None)
fn lead3(s: S) -> Option<usize> {
    let n = indent_of(s);
    (n <= 3).then_some(n)
}

/// `/^ {0,3}#{1,6}(?:[ \t]|$)/`
fn is_heading(s: S) -> bool {
    let Some(i) = lead3(s) else { return false };
    let run = s[i..].iter().take_while(|&&u| u == HASH).count();
    (1..=6).contains(&run) && s.get(i + run).is_none_or(|&u| u == SP || u == TAB)
}

/// `/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/`
fn is_hr(s: S) -> bool {
    let Some(i) = lead3(s) else { return false };
    let Some(&c) = s.get(i) else { return false };
    if !matches!(c, 0x2D | 0x2A | 0x5F) {
        return false;
    }
    let mut cnt = 0;
    for &u in &s[i..] {
        if u == c {
            cnt += 1;
        } else if u != SP && u != TAB {
            return false;
        }
    }
    cnt >= 3
}

/// `/^ {0,3}>/`
fn is_quote(s: S) -> bool {
    lead3(s).is_some_and(|i| s.get(i) == Some(&GT))
}

/// `/^ {0,3}\$\$/`
fn is_dollar2(s: S) -> bool {
    lead3(s).is_some_and(|i| s.get(i) == Some(&DOLLAR) && s.get(i + 1) == Some(&DOLLAR))
}

/// `/^ {0,3}(?:=+|-+)[ \t]*$/`
fn is_setext(s: S) -> bool {
    let Some(i) = lead3(s) else { return false };
    let Some(&c) = s.get(i) else { return false };
    if c != b'=' as u16 && c != DASH {
        return false;
    }
    let run = s[i..].iter().take_while(|&&u| u == c).count();
    s[i + run..].iter().all(|&u| u == SP || u == TAB)
}

/// `/^ *\|? *:?-+:? *(\| *:?-+:? *)*\|? *$/`
fn is_table_delim(s: S) -> bool {
    let n = s.len();
    let mut i = 0;
    let skip_sp = |i: &mut usize| {
        while *i < n && s[*i] == SP {
            *i += 1;
        }
    };
    skip_sp(&mut i);
    if i < n && s[i] == PIPE {
        i += 1;
    }
    skip_sp(&mut i);
    loop {
        // 칸 하나: :?-+:? 뒤 빈칸
        if i < n && s[i] == b':' as u16 {
            i += 1;
        }
        let d = s[i.min(n)..].iter().take_while(|&&u| u == DASH).count();
        if d == 0 {
            return false;
        }
        i += d;
        if i < n && s[i] == b':' as u16 {
            i += 1;
        }
        skip_sp(&mut i);
        if i >= n {
            return true;
        }
        if s[i] != PIPE {
            return false;
        }
        i += 1;
        skip_sp(&mut i);
        if i >= n {
            return true; // 끝 파이프
        }
    }
}

struct List {
    n: usize,      // 앞 빈칸 수 = m[1].length
    marker: usize, // m[2].length
    spaces: usize, // m[3].length
    rest: usize,   // m[4] 시작
    digit: bool,   // m[2] 가 숫자 표지
}

/// `/^( *)([-*+]|\d{1,9}[.)])( +|$)(.*)$/`
fn list_match(s: S) -> Option<List> {
    let n = indent_of(s);
    let mut i = n;
    let c = *s.get(i)?;
    let (marker, digit) = if matches!(c, 0x2D | 0x2A | 0x2B) {
        (1, false)
    } else {
        let d = s[i..]
            .iter()
            .take_while(|&&u| (0x30..=0x39).contains(&u))
            .count();
        if !(1..=9).contains(&d) || !matches!(s.get(i + d), Some(&0x2E) | Some(&0x29)) {
            return None;
        }
        (d + 1, true)
    };
    i += marker;
    let spaces = s[i..].iter().take_while(|&&u| u == SP).count();
    i += spaces;
    // ( +|$): 빈칸이 없으면 글 끝이어야 한다
    if spaces == 0 && i < s.len() {
        return None;
    }
    // (.*)$: 남은 글에 줄끝 글자가 있으면 `.` 가 못 넘어 맞지 않는다
    if s[i..].iter().any(|&u| term(u)) {
        return None;
    }
    Some(List {
        n,
        marker,
        spaces,
        rest: i,
        digit,
    })
}

fn is_list(s: S) -> bool {
    list_match(s).is_some()
}

/// `/^\[[ xX]\]([ \t]|$)/`
fn is_todo(rest: S) -> bool {
    rest.len() >= 3
        && rest[0] == b'[' as u16
        && matches!(rest[1], 0x20 | 0x78 | 0x58)
        && rest[2] == b']' as u16
        && rest.get(3).is_none_or(|&u| u == SP || u == TAB)
}

struct Fence {
    ch: u16,
    len: usize,
    lang_a: usize,
    lang_b: usize,
}

/// `/^( {0,3})(`{3,}(?!.*`)|~{3,})[ \t]*(\S*).*$/` — 뒤에 줄끝 글자가 있으면 `.*$` 가 못 끝내 맞지 않고, 백틱 펜스는 뒤에 백틱이 있으면 안 된다
fn fence_match(s: S) -> Option<Fence> {
    let i = lead3(s)?;
    let ch = *s.get(i)?;
    if ch != BT && ch != TILDE {
        return None;
    }
    let len = s[i..].iter().take_while(|&&u| u == ch).count();
    if len < 3 {
        return None;
    }
    let rest = &s[i + len..];
    if rest.iter().any(|&u| term(u)) || (ch == BT && rest.contains(&BT)) {
        return None;
    }
    let mut p = i + len;
    while p < s.len() && (s[p] == SP || s[p] == TAB) {
        p += 1;
    }
    let a = p;
    while p < s.len() && !ws(s[p]) {
        p += 1;
    }
    Some(Fence {
        ch,
        len,
        lang_a: a,
        lang_b: p,
    })
}

/// `new RegExp("^ {0,3}" + ch + "{" + len + ",}[ \t]*$")`
fn fence_close(ch: u16, len: usize, s: S) -> bool {
    let Some(i) = lead3(s) else { return false };
    let run = s[i..].iter().take_while(|&&u| u == ch).count();
    run >= len && s[i + run..].iter().all(|&u| u == SP || u == TAB)
}

/// `/^( {0,3}> ?\[!([\w-]+)(?:\|[^\]\n]*)?\])([+-]?)[ \t]*(.*)$/` → (이름 시작, 이름 끝, 접기 0 없음·1 '+'·2 '-')
fn callout_match(s: S) -> Option<(usize, usize, i32)> {
    let mut i = lead3(s)?;
    if s.get(i) != Some(&GT) {
        return None;
    }
    i += 1;
    if s.get(i) == Some(&SP) {
        i += 1;
    }
    if s.get(i) != Some(&(b'[' as u16)) || s.get(i + 1) != Some(&(b'!' as u16)) {
        return None;
    }
    i += 2;
    let a = i;
    while i < s.len() && (is_word(s[i]) || s[i] == DASH) {
        i += 1;
    }
    if i == a {
        return None;
    }
    let b = i;
    if s.get(i) == Some(&PIPE) {
        i += 1;
        while i < s.len() && s[i] != b']' as u16 {
            i += 1;
        }
    }
    if s.get(i) != Some(&(b']' as u16)) {
        return None;
    }
    i += 1;
    let fold = match s.get(i) {
        Some(&0x2B) => {
            i += 1;
            1
        }
        Some(&0x2D) => {
            i += 1;
            2
        }
        _ => 0,
    };
    // [ \t]*(.*)$ — 남은 글에 줄끝 글자가 있으면 맞지 않는다(부호를 빼고 되짚어도 같다)
    if s[i..].iter().any(|&u| term(u)) {
        return None;
    }
    Some((a, b, fold))
}

/// `\w`(ASCII)
fn is_word(u: u16) -> bool {
    matches!(u, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x5F)
}

fn is_block_start(l: S) -> bool {
    is_heading(l)
        || fence_match(l).is_some()
        || is_quote(l)
        || is_hr(l)
        || is_list(l)
        || is_dollar2(l)
}

/// 게으른 이어 쓰기 상태(옛 JS 의 `st = {lazy, fence}`)
struct Para {
    lazy: bool,
    fence: Option<(u16, usize)>,
}

/// `c.replace(INNER_MARK_RE, "")` — `/^(?: {0,3}(?:> ?|(?:[-*+]|\d{1,9}[.)])(?: +|$)))*/`
fn strip_inner(c: S) -> S {
    let mut p = 0;
    loop {
        let rest = &c[p..];
        let Some(i) = lead3(rest) else { break };
        let r = &rest[i..];
        if r.first() == Some(&GT) {
            p += i + 1 + usize::from(r.get(1) == Some(&SP));
            continue;
        }
        let m = if matches!(r.first(), Some(&0x2D) | Some(&0x2A) | Some(&0x2B)) {
            1
        } else {
            let d = r
                .iter()
                .take_while(|&&u| (0x30..=0x39).contains(&u))
                .count();
            if (1..=9).contains(&d) && matches!(r.get(d), Some(&0x2E) | Some(&0x29)) {
                d + 1
            } else {
                break;
            }
        };
        let sp = r[m..].iter().take_while(|&&u| u == SP).count();
        if sp == 0 && m < r.len() {
            break;
        }
        p += i + m + sp;
    }
    &c[p..]
}

fn para_next(st: &mut Para, c: S) {
    let c = strip_inner(c);
    if let Some((ch, len)) = st.fence {
        if fence_close(ch, len, c) {
            st.fence = None;
        }
        st.lazy = false;
        return;
    }
    if let Some(f) = fence_match(c) {
        st.fence = Some((f.ch, f.len));
        st.lazy = false;
        return;
    }
    st.lazy = !is_empty_line(c)
        && !is_heading(c)
        && !is_hr(c)
        && !is_dollar2(c)
        && !(st.lazy && is_setext(c))
        && (st.lazy || !(c.len() >= 4 && c[..4].iter().all(|&u| u == SP)));
}

/// `/\$\$\s*$/.test(s)`: 뒤쪽 빈칸을 떼고 `$$` 로 끝나나
fn ends_dollar2(s: S) -> bool {
    let mut e = s.len();
    while e > 0 && ws(s[e - 1]) {
        e -= 1;
    }
    e >= 2 && s[e - 1] == DOLLAR && s[e - 2] == DOLLAR
}

fn trim_range(s: S) -> (usize, usize) {
    let mut a = 0;
    let mut b = s.len();
    while a < b && ws(s[a]) {
        a += 1;
    }
    while b > a && ws(s[b - 1]) {
        b -= 1;
    }
    (a, b)
}

struct Frame {
    i: usize,
    to: usize,
    parent: i32,
    base: usize,
}

/// 글 → 블록 기록. `text` 는 노트 원문 전체(줄은 `\n` 으로 나누고 줄 끝 `\r` 하나는 뗀다)
pub fn parse_blocks(text: S) -> Vec<i32> {
    // 줄 나누기
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut a = 0;
    for (k, &u) in text.iter().enumerate() {
        if u == 0x0A {
            lines.push((a, k));
            a = k + 1;
        }
    }
    lines.push((a, text.len()));
    for l in lines.iter_mut() {
        if l.1 > l.0 && text[l.1 - 1] == 0x0D {
            l.1 -= 1;
        }
    }
    let ln = |i: usize| -> S { &text[lines[i].0..lines[i].1] };
    let n = lines.len();
    let mut out: Vec<i32> = Vec::new();
    let mut stack = vec![Frame {
        i: 0,
        to: n - 1,
        parent: -1,
        base: 0,
    }];
    while let Some(fr) = stack.last_mut() {
        let (to, parent, base) = (fr.to, fr.parent, fr.base);
        if fr.i > to {
            stack.pop();
            continue;
        }
        let i = fr.i;
        let l = ln(i);
        let unindent = |s: S| -> usize { base.min(indent_of(s)) };
        // 새 기록(블록 하나)을 넣는다. 돌려주는 것은 그 번호
        let add = |out: &mut Vec<i32>, kind: i32, start: usize, end: usize| -> usize {
            let idx = out.len() / REC;
            out.extend_from_slice(&[
                kind,
                start as i32,
                end as i32,
                indent_of(ln(start)) as i32,
                parent,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ]);
            idx
        };
        if is_empty_line(l) {
            fr.i = i + 1;
            continue;
        }
        // 머리말
        if parent < 0 && i == 0 && l == [DASH, DASH, DASH] {
            let mut j = 1;
            while j <= to && ln(j) != [DASH, DASH, DASH] && ln(j) != [0x2E, 0x2E, 0x2E] {
                j += 1;
            }
            if j <= to {
                add(&mut out, K_FRONTMATTER, 0, j);
                fr.i = j + 1;
                continue;
            }
        }
        // 펜스
        let uo = unindent(l);
        if let Some(f) = fence_match(&l[uo..]) {
            let mut j = i + 1;
            while j <= to {
                let s = ln(j);
                if fence_close(f.ch, f.len, &s[unindent(s)..]) {
                    break;
                }
                j += 1;
            }
            let lang = &l[uo + f.lang_a..uo + f.lang_b];
            // toLowerCase() 가 이 세 낱말이 되는 글은 ASCII 대소문자 변형뿐이다(U+212A 켈빈 기호는 k, U+0130 은 두 글자가 되어 이 낱말에 없다)
            let ascii = |w: &str| {
                lang.len() == w.len()
                    && lang
                        .iter()
                        .zip(w.bytes())
                        .all(|(&u, b)| u < 128 && (u as u8).to_ascii_lowercase() == b)
            };
            let kind = if ascii("columns") {
                K_COLUMNS
            } else if ascii("odb") || ascii("odyssey-db") {
                K_DB
            } else {
                K_CODE
            };
            let end = j.min(to);
            let idx = add(&mut out, kind, i, end) * REC;
            out[idx + 6] = i32::from(j <= to);
            out[idx + 8] = (uo + f.lang_a) as i32;
            out[idx + 9] = (uo + f.lang_b) as i32;
            fr.i = end + 1;
            continue;
        }
        if is_dollar2(l) {
            let (ta, tb) = trim_range(l);
            let t = &l[ta..tb];
            let mut j = i;
            if t == [DOLLAR, DOLLAR] || !(t.len() >= 4 && ends_dollar2(&t[2..])) {
                j = i + 1;
                while j <= to && !ends_dollar2(ln(j)) {
                    j += 1;
                }
            }
            let end = j.min(to);
            add(&mut out, K_MATH, i, end);
            fr.i = end + 1;
            continue;
        }
        if is_heading(l) {
            let idx = add(&mut out, K_HEADING, i, i) * REC;
            out[idx + 5] = l
                .iter()
                .skip_while(|&&u| u != HASH)
                .take_while(|&&u| u == HASH)
                .count() as i32;
            fr.i = i + 1;
            continue;
        }
        if is_hr(l) {
            add(&mut out, K_HR, i, i);
            fr.i = i + 1;
            continue;
        }
        if is_quote(l) {
            let mut st = Para {
                lazy: false,
                fence: None,
            };
            let mut j = i;
            while j <= to && !is_empty_line(ln(j)) {
                if is_quote(ln(j)) {
                    para_next(&mut st, ln(j));
                } else if !st.lazy || is_block_start(ln(j)) {
                    break;
                }
                j += 1;
            }
            if let Some((a, b, fold)) = callout_match(l) {
                let idx = add(&mut out, K_CALLOUT, i, j - 1) * REC;
                out[idx + 10] = a as i32;
                out[idx + 11] = b as i32;
                out[idx + 12] = fold;
            } else {
                add(&mut out, K_QUOTE, i, j - 1);
            }
            fr.i = j;
            continue;
        }
        if let Some(m) = list_match(l) {
            let mut end = i;
            let mut j = i + 1;
            let mut st = Para {
                lazy: false,
                fence: None,
            };
            para_next(&mut st, &l[m.rest..]);
            while j <= to {
                let lj = ln(j);
                if is_empty_line(lj) {
                    let mut k = j + 1;
                    while k <= to && is_empty_line(ln(k)) {
                        k += 1;
                    }
                    if k <= to && indent_of(ln(k)) > m.n {
                        st.lazy = false;
                        j = k;
                        continue;
                    }
                    break;
                }
                if indent_of(lj) > m.n {
                    let t = lj.iter().position(|&u| !ws(u)).unwrap_or(lj.len());
                    para_next(&mut st, &lj[t..]);
                    end = j;
                    j += 1;
                    continue;
                }
                if st.lazy && !is_block_start(lj) && !is_list(lj) {
                    end = j;
                    j += 1;
                    continue;
                }
                break;
            }
            let idx = add(&mut out, K_LIST, i, end);
            let sub = if is_todo(&l[m.rest..]) {
                1
            } else if m.digit {
                2
            } else {
                3
            };
            out[idx * REC + 7] = sub;
            fr.i = end + 1;
            if end > i {
                let cb = m.n
                    + m.marker
                    + if m.spaces > 4 || m.spaces == 0 {
                        1 // JS: (m[3].length > 4 ? 1 : m[3].length || 1)
                    } else {
                        m.spaces
                    };
                stack.push(Frame {
                    i: i + 1,
                    to: end,
                    parent: idx as i32,
                    base: cb,
                });
            }
            continue;
        }
        // 표
        if l.contains(&PIPE) && i < to && is_table_delim(ln(i + 1)) && ln(i + 1).contains(&DASH) {
            let mut j = i + 2;
            while j <= to
                && !is_empty_line(ln(j))
                && ln(j).contains(&PIPE)
                && !is_block_start(ln(j))
            {
                j += 1;
            }
            add(&mut out, K_TABLE, i, j - 1);
            fr.i = j;
            continue;
        }
        // 문단
        let mut j = i + 1;
        while j <= to && !is_empty_line(ln(j)) {
            if is_setext(ln(j)) {
                j += 1;
                break;
            }
            if is_block_start(ln(j)) {
                break;
            }
            if ln(j).contains(&PIPE) && j < to && is_table_delim(ln(j + 1)) {
                break;
            }
            j += 1;
        }
        add(&mut out, K_PARAGRAPH, i, j - 1);
        fr.i = j;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    fn kinds(s: &str) -> Vec<i32> {
        parse_blocks(&u(s)).chunks(REC).map(|r| r[0]).collect()
    }

    #[test]
    fn basic_kinds_in_order() {
        let t = "---\na: 1\n---\n# 제목\n\n문단\n\n- 하나\n  - 둘\n\n> [!note] 메모\n\n```js\nx\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n\n$$\nx\n$$";
        assert_eq!(
            kinds(t),
            vec![
                K_FRONTMATTER,
                K_HEADING,
                K_PARAGRAPH,
                K_LIST,
                K_LIST,
                K_CALLOUT,
                K_CODE,
                K_TABLE,
                K_HR,
                K_MATH
            ]
        );
    }

    #[test]
    fn empty_text_has_no_blocks() {
        assert!(parse_blocks(&[]).is_empty());
        assert!(parse_blocks(&u("\n \n\t\n")).is_empty());
    }

    #[test]
    fn child_points_to_parent_and_is_after_it() {
        let r = parse_blocks(&u("- a\n  - b\n    - c\n- d"));
        let parents: Vec<i32> = r.chunks(REC).map(|x| x[4]).collect();
        assert_eq!(parents, vec![-1, 0, 1, -1]);
    }

    #[test]
    fn terminators_inside_a_line_break_dot_star_regexes() {
        // 옛 정규식의 `.*$` 는 줄 가운데 \r·U+2028 을 못 넘어 펜스·목록·알림이 아니게 된다
        assert_eq!(kinds("```js\u{2028}x"), vec![K_PARAGRAPH]);
        assert_eq!(kinds("- a\u{2028}b"), vec![K_PARAGRAPH]);
        assert_eq!(kinds("> [!note] a\u{2028}b"), vec![K_QUOTE]);
        assert_eq!(kinds("```js\nx\n```"), vec![K_CODE]);
    }

    #[test]
    fn table_delim_shapes() {
        for ok in ["|---|---|", "---|---", " :--: | --: ", "-", "|-|", "|:-:|"] {
            assert!(is_table_delim(&u(ok)), "{ok}");
        }
        for no in ["", "|", "| |", "--- x", "-:-", "|--||--|", "a---"] {
            assert!(!is_table_delim(&u(no)), "{no}");
        }
    }

    #[test]
    fn very_deep_lists_do_not_overflow_the_stack() {
        let mut t = String::new();
        for d in 0..1500 {
            t.push_str(&" ".repeat(d));
            t.push_str("- x\n");
        }
        let r = parse_blocks(&u(&t));
        assert_eq!(r.len() / REC, 1500);
    }
}
