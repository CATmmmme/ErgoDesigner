//! 줄 단위 비교 — `web/js/diff.js` 의 Rust 판.
//! 알고리즘(Myers O((N+M)·D), 같은 길이일 때 고르는 쪽까지)을 옛 판 그대로 옮긴다: 출력이 한 글자라도 다르면 안 된다.
//! 비슷한 크레이트(similar 등)는 동률일 때 고르는 길이 달라 쓰지 않는다.

use std::collections::HashMap;

/// 넘으면 통째 바꿈으로 본다(기억 O(D²) 상한)
const MAX_EDITS: usize = 2000;

/// 글을 줄로 나눈다(`\n` 기준, 줄 끝 개행은 뗀다). 빈 글은 줄 없음
pub fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n').collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Eq,
    Del,
    Add,
}

/// 줄 하나의 차이. `a`·`b` 는 각 쪽 줄 번호(없으면 -1). 줄 글은 eq·del 이면 a 쪽 `a`번, add 면 b 쪽 `b`번 줄이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub kind: Kind,
    pub a: i32,
    pub b: i32,
}

/// 줄 글을 정수 번호로 바꿔 두 쪽을 같은 번호표로 센다
fn ids_of<'x>(a: &[&'x str], b: &[&'x str]) -> (Vec<i32>, Vec<i32>) {
    let mut ids: HashMap<&'x str, i32> = HashMap::new();
    let mut id = |s: &'x str| -> i32 {
        let next = ids.len() as i32;
        *ids.entry(s).or_insert(next)
    };
    let a2 = a.iter().map(|s| id(s)).collect();
    let b2 = b.iter().map(|s| id(s)).collect();
    (a2, b2)
}

/// Myers 차이. 결과는 `[종류(0 같음·1 지움·2 더함), a 줄, b 줄]` 목록, D 가 max_d 를 넘으면 None.
fn myers(a: &[i32], b: &[i32], max_d: usize) -> Option<Vec<(u8, i32, i32)>> {
    let n = a.len() as i64;
    let m = b.len() as i64;
    let max = n + m;
    if max == 0 {
        return Some(Vec::new());
    }
    let off = max + 1;
    let mut v = vec![0i32; (2 * max + 3) as usize];
    let mut trace: Vec<Vec<i32>> = Vec::new();
    let mut found: Option<i64> = None;
    let limit = max.min(max_d as i64);
    let idx = |k: i64| (off + k) as usize;
    let mut d = 0i64;
    while d <= limit {
        // 이번 회 전의 v[-d-1 .. d+1]
        trace.push(v[idx(-d - 1)..idx(d + 2)].to_vec());
        let mut k = -d;
        while k <= d {
            let mut x: i64 = if k == -d || (k != d && v[idx(k - 1)] < v[idx(k + 1)]) {
                v[idx(k + 1)] as i64
            } else {
                v[idx(k - 1)] as i64 + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx(k)] = x as i32;
            if x >= n && y >= m {
                found = Some(d);
                break;
            }
            k += 2;
        }
        if found.is_some() {
            break;
        }
        d += 1;
    }
    let big_d = found?;
    let mut out = Vec::new();
    let (mut x, mut y) = (n, m);
    let mut d = big_d;
    while d >= 0 {
        let t = &trace[d as usize];
        let at = |k: i64| t[(k + d + 1) as usize] as i64;
        let k = x - y;
        let prev_k = if k == -d || (k != d && at(k - 1) < at(k + 1)) { k + 1 } else { k - 1 };
        let prev_x = if d == 0 { 0 } else { at(prev_k) };
        let prev_y = if d == 0 { 0 } else { prev_x - prev_k };
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            out.push((0, x as i32, y as i32));
        }
        if d > 0 {
            if x == prev_x {
                out.push((2, -1, prev_y as i32)); // 더함 B[prev_y]
            } else {
                out.push((1, prev_x as i32, -1)); // 지움 A[prev_x]
            }
            x = prev_x;
            y = prev_y;
        }
        d -= 1;
    }
    out.reverse();
    Some(out)
}

/// 두 줄 목록의 차이
pub fn diff_lines(a_lines: &[&str], b_lines: &[&str]) -> Vec<Op> {
    let mut pre = 0;
    while pre < a_lines.len() && pre < b_lines.len() && a_lines[pre] == b_lines[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a_lines.len() - pre && suf < b_lines.len() - pre && a_lines[a_lines.len() - 1 - suf] == b_lines[b_lines.len() - 1 - suf] {
        suf += 1;
    }
    let a = &a_lines[pre..a_lines.len() - suf];
    let b = &b_lines[pre..b_lines.len() - suf];
    let mut ops = Vec::with_capacity(a_lines.len() + b_lines.len());
    for i in 0..pre {
        ops.push(Op { kind: Kind::Eq, a: i as i32, b: i as i32 });
    }
    let (ai, bi) = ids_of(a, b);
    let pre32 = pre as i32;
    match myers(&ai, &bi, MAX_EDITS) {
        None => {
            // 바뀐 줄이 아주 많으면 가운데를 통째로 바꾼 것으로 본다
            for i in 0..a.len() as i32 {
                ops.push(Op { kind: Kind::Del, a: pre32 + i, b: -1 });
            }
            for j in 0..b.len() as i32 {
                ops.push(Op { kind: Kind::Add, a: -1, b: pre32 + j });
            }
        }
        Some(mid) => {
            for (t, i, j) in mid {
                ops.push(match t {
                    0 => Op { kind: Kind::Eq, a: pre32 + i, b: pre32 + j },
                    1 => Op { kind: Kind::Del, a: pre32 + i, b: -1 },
                    _ => Op { kind: Kind::Add, a: -1, b: pre32 + j },
                });
            }
        }
    }
    for k in 0..suf {
        let ai = (a_lines.len() - suf + k) as i32;
        let bi = (b_lines.len() - suf + k) as i32;
        ops.push(Op { kind: Kind::Eq, a: ai, b: bi });
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(ops: &[Op]) -> String {
        ops.iter().map(|o| match o.kind { Kind::Eq => '=', Kind::Del => '-', Kind::Add => '+' }).collect()
    }

    #[test]
    fn split_lines_matches_js_split() {
        assert!(split_lines("").is_empty());
        assert_eq!(split_lines("a\nb"), ["a", "b"]);
        assert_eq!(split_lines("a\n"), ["a", ""]);
        assert_eq!(split_lines("\n"), ["", ""]);
    }

    #[test]
    fn diff_basic() {
        let ops = diff_lines(&["a", "b", "c"], &["a", "x", "c"]);
        assert_eq!(kinds(&ops), "=-+=");
        assert!(diff_lines(&[], &[]).is_empty());
        assert_eq!(kinds(&diff_lines(&[], &["x"])), "+");
        assert_eq!(kinds(&diff_lines(&["x"], &[])), "-");
    }

    #[test]
    fn huge_edit_count_falls_back_to_replace() {
        let a: Vec<String> = (0..2500).map(|i| format!("a{i}")).collect();
        let b: Vec<String> = (0..2500).map(|i| format!("b{i}")).collect();
        let ar: Vec<&str> = a.iter().map(String::as_str).collect();
        let br: Vec<&str> = b.iter().map(String::as_str).collect();
        let ops = diff_lines(&ar, &br);
        assert_eq!(ops.iter().filter(|o| o.kind == Kind::Del).count(), 2500);
        assert_eq!(ops[0].kind, Kind::Del);
        assert_eq!(ops[2500].kind, Kind::Add);
    }
}
