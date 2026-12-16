//! 파이썬 `os.path` 글자 규칙(ntpath·posixpath) — 바로가기가 경로를 "글자로" 다루는 곳(이름 뽑기·정규화·절대 경로 판정)이 쓴다.
//! 원본 `core/shortcuts.py` 는 `os.path.normpath`·`basename`·`splitext`·`isabs`·`join`·`abspath` 를 그 PC 의 규칙으로 부른다 —
//! 여기서는 규칙을 [`Flavor`] 로 골라 리눅스에서도 윈도 규칙을 시험한다. 부르는 쪽은 [`CUR`] 를 넘기면 그 PC 규칙이다.
//! 파일이 있는지는 `std::fs` 가 본다(글자 규칙과 무관).

/// 경로 규칙 — `Win` = ntpath(`\` 와 `/` 가 모두 구분자·드라이브 글자·UNC), `Posix` = posixpath.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Win,
    Posix,
}

/// 이 빌드가 도는 PC 의 규칙.
pub const CUR: Flavor = if cfg!(windows) { Flavor::Win } else { Flavor::Posix };

impl Flavor {
    pub fn sep(self) -> char {
        match self {
            Flavor::Win => '\\',
            Flavor::Posix => '/',
        }
    }

    pub fn is_sep(self, c: char) -> bool {
        match self {
            Flavor::Win => c == '\\' || c == '/',
            Flavor::Posix => c == '/',
        }
    }
}

/// `ntpath.splitdrive`(3.13 의 `splitroot` 규칙) — `(드라이브 또는 UNC 머리, 나머지)`. 포직스는 늘 `("", p)`.
/// UNC 는 `\\서버\공유` 까지가 머리이고, 공유 뒤에 구분자가 없으면 글 전체가 머리다.
pub fn splitdrive(p: &str, f: Flavor) -> (String, String) {
    if f == Flavor::Posix {
        return (String::new(), p.to_string());
    }
    let c: Vec<char> = p.chars().collect();
    let sep = |i: usize| c.get(i).is_some_and(|ch| *ch == '\\' || *ch == '/');
    if sep(0) && sep(1) {
        let find = |from: usize| (from..c.len()).find(|&i| sep(i));
        let Some(index) = find(2) else { return (p.to_string(), String::new()) };
        let Some(index2) = find(index + 1) else { return (p.to_string(), String::new()) };
        return (c[..index2].iter().collect(), c[index2..].iter().collect());
    }
    if c.len() >= 2 && c[1] == ':' {
        return (c[..2].iter().collect(), c[2..].iter().collect());
    }
    (String::new(), p.to_string())
}

/// `os.path.split` 의 꼬리(마지막 구분자 뒤).
pub fn basename(p: &str, f: Flavor) -> String {
    let (_d, rest) = splitdrive(p, f);
    match rest.char_indices().rev().find(|(_, c)| f.is_sep(*c)) {
        Some((i, c)) => rest[i + c.len_utf8()..].to_string(),
        None => rest,
    }
}

/// `os.path.dirname`.
pub fn dirname(p: &str, f: Flavor) -> String {
    let (d, rest) = splitdrive(p, f);
    let head_end = match rest.char_indices().rev().find(|(_, c)| f.is_sep(*c)) {
        Some((i, c)) => i + c.len_utf8(),
        None => 0,
    };
    let head = &rest[..head_end];
    // 머리 끝의 구분자를 떼되, 전부 구분자(루트)면 둔다
    let trimmed = head.trim_end_matches(|c| f.is_sep(c));
    let head = if trimmed.is_empty() { head } else { trimmed };
    format!("{d}{head}")
}

/// `os.path.splitext` — `(뿌리, 확장자)`; 확장자는 `.` 포함, 이름 맨 앞의 점들은 확장자가 아니다.
pub fn splitext(p: &str, f: Flavor) -> (String, String) {
    let sep_at = p.char_indices().rev().find(|(_, c)| f.is_sep(*c)).map(|(i, _)| i as isize).unwrap_or(-1);
    let dot_at = p.rfind('.').map(|i| i as isize).unwrap_or(-1);
    if dot_at > sep_at {
        let start = (sep_at + 1) as usize;
        let mut filename_index = start;
        let bytes = p.as_bytes();
        while (filename_index as isize) < dot_at {
            if bytes[filename_index] != b'.' {
                let d = dot_at as usize;
                return (p[..d].to_string(), p[d..].to_string());
            }
            filename_index += 1;
        }
    }
    (p.to_string(), String::new())
}

/// `os.path.isabs` — 윈도는 3.13 부터 드라이브+루트(`C:\x`)나 UNC 만 절대(`\x` 는 아님). 포직스는 `/` 로 시작.
pub fn isabs(p: &str, f: Flavor) -> bool {
    match f {
        Flavor::Posix => p.starts_with('/'),
        Flavor::Win => {
            let (d, rest) = splitdrive(p, f);
            if d.is_empty() {
                return false;
            }
            d.starts_with("\\\\") || d.starts_with("//") || rest.chars().next().is_some_and(|c| f.is_sep(c))
        }
    }
}

/// `os.path.normpath` — 구분자 통일·`.`·`..`·겹친 구분자 정리. 빈 결과는 `"."`.
pub fn normpath(p: &str, f: Flavor) -> String {
    if p.is_empty() {
        return ".".into();
    }
    let sep = f.sep();
    let (drive, rest) = splitdrive(p, f);
    let mut rest_chars = rest.chars().peekable();
    // 루트(앞의 구분자들)
    let mut root = String::new();
    match f {
        Flavor::Win => {
            if rest_chars.peek().is_some_and(|c| f.is_sep(*c)) {
                root.push(sep);
                while rest_chars.peek().is_some_and(|c| f.is_sep(*c)) {
                    rest_chars.next();
                }
            }
        }
        Flavor::Posix => {
            let mut n = 0;
            while rest_chars.peek() == Some(&'/') {
                n += 1;
                rest_chars.next();
            }
            if n == 1 || n >= 3 {
                root.push('/');
            } else if n == 2 {
                root.push_str("//");
            }
        }
    }
    let tail: String = rest_chars.collect();
    let mut out: Vec<&str> = Vec::new();
    for comp in tail.split(|c| f.is_sep(c)) {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            if out.last().is_some_and(|l| *l != "..") {
                out.pop();
            } else if root.is_empty() {
                out.push("..");
            }
            continue;
        }
        out.push(comp);
    }
    let joined = out.join(&sep.to_string());
    let drive = if f == Flavor::Win { drive.replace('/', "\\") } else { drive };
    let res = format!("{drive}{root}{joined}");
    if res.is_empty() {
        ".".into()
    } else {
        res
    }
}

/// `os.path.join(a, b)` — `b` 가 절대(드라이브가 있거나 루트로 시작)면 `b` 가 이긴다.
pub fn join(a: &str, b: &str, f: Flavor) -> String {
    if a.is_empty() {
        return b.to_string();
    }
    let (bd, brest) = splitdrive(b, f);
    let b_rooted = brest.chars().next().is_some_and(|c| f.is_sep(c));
    if !bd.is_empty() || (f == Flavor::Posix && b_rooted) {
        if !bd.is_empty() && !b_rooted {
            // 드라이브만 있는 경로 — 같은 드라이브면 이어 붙이고 아니면 b
            let (ad, arest) = splitdrive(a, f);
            if ad.eq_ignore_ascii_case(&bd) {
                return join_plain(&arest_with(&ad, &arest), &brest, f);
            }
        }
        return b.to_string();
    }
    if b_rooted {
        // 윈도: 드라이브 없이 루트로 시작 — a 의 드라이브 + b
        let (ad, _ar) = splitdrive(a, f);
        return format!("{ad}{b}");
    }
    join_plain(a, b, f)
}

fn arest_with(d: &str, rest: &str) -> String {
    format!("{d}{rest}")
}

fn join_plain(a: &str, b: &str, f: Flavor) -> String {
    if b.is_empty() {
        return if a.ends_with(|c| f.is_sep(c)) { a.to_string() } else { format!("{a}{}", f.sep()) };
    }
    if a.ends_with(|c| f.is_sep(c)) || (f == Flavor::Win && a.ends_with(':')) {
        format!("{a}{b}")
    } else {
        format!("{a}{}{b}", f.sep())
    }
}

/// `os.path.abspath` — 절대가 아니면 현재 폴더 `cwd` 에 붙이고 정규화.
pub fn abspath(p: &str, cwd: &str, f: Flavor) -> String {
    let full = if isabs(p, f) { p.to_string() } else { join(cwd, p, f) };
    normpath(&full, f)
}

/// 현재 작업 폴더 글.
pub fn getcwd() -> String {
    std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}
