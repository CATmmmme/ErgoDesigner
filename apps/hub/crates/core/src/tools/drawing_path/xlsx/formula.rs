//! 공유 수식(`<f t="shared" si=…>`)을 칸마다 풀어 쓰는 번역기 — openpyxl 의 `Translator` 와 같은 일(상대 참조를 옮긴 칸만큼 민다).
//! 원본: openpyxl.formula.translate.Translator. 문자열 `"…"`·따옴표 시트 이름 `'…'!`·함수 이름은 건드리지 않는다.

fn col_to_num(s: &str) -> Option<i64> {
    if s.is_empty() || s.len() > 3 {
        return None;
    }
    let mut n = 0i64;
    for c in s.chars() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        n = n * 26 + (c.to_ascii_uppercase() as i64 - 'A' as i64 + 1);
    }
    if n > 16384 {
        None
    } else {
        Some(n)
    }
}

pub fn num_to_col(mut n: u32) -> String {
    let mut s = Vec::new();
    while n > 0 {
        let r = ((n - 1) % 26) as u8;
        s.push(b'A' + r);
        n = (n - 1) / 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// `$?열글자 $?숫자` 한 칸 참조의 조각
struct Part {
    col: Option<(bool, String)>, // (절대?, 글자)
    row: Option<(bool, u64)>,    // (절대?, 숫자)
}

fn parse_part(p: &str) -> Option<Part> {
    let b = p.as_bytes();
    let mut i = 0;
    let col_abs = b.first() == Some(&b'$');
    if col_abs {
        i += 1;
    }
    let cs = i;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    let letters = &p[cs..i];
    let mut row_abs = false;
    if i < b.len() && b[i] == b'$' {
        row_abs = true;
        i += 1;
    }
    let rs = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let digits = &p[rs..i];
    if i != b.len() {
        return None;
    }
    let col = if letters.is_empty() {
        None
    } else {
        col_to_num(letters)?;
        Some((col_abs, letters.to_string()))
    };
    let row = if digits.is_empty() {
        None
    } else {
        Some((row_abs, digits.parse::<u64>().ok()?))
    };
    if col.is_none() && row.is_none() {
        return None;
    }
    // 열 글자 뒤 `$` 만 있고 숫자가 없으면 틀린 꼴
    if col.is_some() && row.is_none() && row_abs {
        return None;
    }
    // 숫자 앞 `$` 는 열이 있을 때만(`$5` 는 행 전체 참조의 절대 표시 — 열 글자 없을 때 `$` 는 행 쪽)
    if col.is_none() && col_abs {
        return Some(Part { col: None, row: row.map(|(_, n)| (true, n)) });
    }
    Some(Part { col, row })
}

fn shift_part(p: &Part, drow: i64, dcol: i64) -> Option<String> {
    let mut o = String::new();
    if let Some((abs, letters)) = &p.col {
        if *abs {
            o.push('$');
            o.push_str(letters);
        } else {
            let n = col_to_num(letters)? + dcol;
            if !(1..=16384).contains(&n) {
                return None;
            }
            o.push_str(&num_to_col(n as u32));
        }
    }
    if let Some((abs, n)) = p.row {
        if abs {
            o.push('$');
            o.push_str(&n.to_string());
        } else {
            let r = n as i64 + drow;
            if !(1..=1_048_576).contains(&r) {
                return None;
            }
            o.push_str(&r.to_string());
        }
    }
    Some(o)
}

fn translate_ref(rest: &str, drow: i64, dcol: i64) -> Option<String> {
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() > 2 {
        return None;
    }
    let ps: Option<Vec<Part>> = parts.iter().map(|p| parse_part(p)).collect();
    let ps = ps?;
    if ps.len() == 1 {
        // 한 칸은 열·행이 다 있어야 참조다(`A` 나 `5` 만이면 이름·숫자)
        if ps[0].col.is_none() || ps[0].row.is_none() {
            return None;
        }
    } else {
        let both = ps.iter().all(|p| p.col.is_some() && p.row.is_some());
        let cols = ps.iter().all(|p| p.col.is_some() && p.row.is_none());
        let rows = ps.iter().all(|p| p.col.is_none() && p.row.is_some());
        if !(both || cols || rows) {
            return None;
        }
    }
    let out: Option<Vec<String>> = ps.iter().map(|p| shift_part(p, drow, dcol)).collect();
    Some(out?.join(":"))
}

/// 수식 글자(앞 `=` 없이)의 상대 참조를 (drow, dcol) 만큼 민다.
pub fn translate(f: &str, drow: i64, dcol: i64) -> String {
    let chars: Vec<char> = f.chars().collect();
    let mut out = String::with_capacity(f.len() + 8);
    let mut i = 0;
    let n = chars.len();
    while i < n {
        let c = chars[i];
        if c == '"' {
            out.push(c);
            i += 1;
            while i < n {
                out.push(chars[i]);
                if chars[i] == '"' {
                    if i + 1 < n && chars[i + 1] == '"' {
                        out.push('"');
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        let mut prefix = String::new();
        if c == '\'' {
            // 따옴표 시트 이름 — 뒤에 `!` 가 붙으면 참조의 앞부분
            let mut j = i + 1;
            while j < n {
                if chars[j] == '\'' {
                    if j + 1 < n && chars[j + 1] == '\'' {
                        j += 2;
                        continue;
                    }
                    break;
                }
                j += 1;
            }
            let end = (j + 1).min(n);
            prefix = chars[i..end].iter().collect();
            i = end;
            if i < n && chars[i] == '!' {
                prefix.push('!');
                i += 1;
            } else {
                out.push_str(&prefix);
                continue;
            }
        }
        let is_word = |ch: char| ch.is_alphanumeric() || matches!(ch, '_' | '.' | '$' | ':' | '!' | '\\');
        if is_word(chars[i.min(n - 1)]) && i < n {
            let s = i;
            while i < n && is_word(chars[i]) {
                i += 1;
            }
            let word: String = chars[s..i].iter().collect();
            let followed_by_paren = i < n && chars[i] == '(';
            let (pre, rest) = match word.rfind('!') {
                Some(p) => (format!("{}{}", prefix, &word[..=p]), word[p + 1..].to_string()),
                None => (prefix.clone(), word.clone()),
            };
            if followed_by_paren && !pre.contains('!') {
                out.push_str(&pre);
                out.push_str(&rest);
            } else if let Some(t) = translate_ref(&rest, drow, dcol) {
                out.push_str(&pre);
                out.push_str(&t);
            } else {
                out.push_str(&pre);
                out.push_str(&rest);
            }
            continue;
        }
        out.push_str(&prefix);
        if i < n {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_relative_only() {
        assert_eq!(translate("A1+$B$2+C$3", 2, 1), "B3+$B$2+D$3");
        assert_eq!(translate("SUM(A1:B2)", 1, 0), "SUM(A2:B3)");
        assert_eq!(translate("Sheet1!A1+'a b'!C3", 1, 1), "Sheet1!B2+'a b'!D4");
    }

    #[test]
    fn leaves_strings_functions_and_names() {
        assert_eq!(translate("\"A1\"&A1", 1, 0), "\"A1\"&A2");
        assert_eq!(translate("LOG10(A1)", 0, 1), "LOG10(B1)");
        assert_eq!(translate("IF(A1>1,\"x\",foo)", 1, 0), "IF(A2>1,\"x\",foo)");
        assert_eq!(translate("1.5E3+A1", 1, 0), "1.5E3+A2");
    }

    #[test]
    fn whole_column_and_row_ranges() {
        assert_eq!(translate("SUM(A:A)", 0, 2), "SUM(C:C)");
        assert_eq!(translate("SUM(1:3)", 2, 0), "SUM(3:5)");
        assert_eq!(translate("SUM($A:$A)", 0, 2), "SUM($A:$A)");
    }
}
