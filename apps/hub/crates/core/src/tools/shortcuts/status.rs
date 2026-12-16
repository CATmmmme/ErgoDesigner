//! 링크 상태 — 버튼을 흐리게·말풍선에 까닭을 보이는 데 쓴다. 원본: core/shortcuts.py `_cmd_status`·`link_status`(776~832줄).
//! 네트워크 경로에서 오래 걸릴 수 있으니 부르는 쪽(`shortcuts_scan`)은 작업 스레드에서 부른다.

use std::path::Path;

use serde_json::{json, Value};

use super::launch::split_args;
use super::pathfn::{self, Flavor};
use super::{py_str, CMD_BUILTINS};

/// `{"state": "ok"|"warn"|"bad"|"na", "text", "workdir": None|True|False}` — 옛 link_status 그대로.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: &'static str,
    pub text: String,
    pub workdir: Option<bool>,
}

impl Status {
    pub fn to_json(&self) -> Value {
        json!({"state": self.state, "text": self.text, "workdir": self.workdir})
    }
}

fn st(state: &'static str, text: &str) -> (&'static str, String) {
    (state, text.to_string())
}

fn is_file(p: &str) -> bool {
    Path::new(p).is_file()
}

fn is_dir(p: &str) -> bool {
    Path::new(p).is_dir()
}

/// 파이썬 `os.path.expandvars`(ntpath 규칙) — `%NAME%`·`$NAME`·`${NAME}`·`$$`·`%%`, 작은따옴표 안은 펼치지 않는다. 모르는 이름은 그대로.
/// 리눅스에서도 같은 결과로 시험하려고 규칙을 이 PC 와 상관없이 윈도 것으로 고정한다(앱은 윈도 전용).
pub fn expandvars(path: &str, get: &dyn Fn(&str) -> Option<String>) -> String {
    if !path.contains('$') && !path.contains('%') {
        return path.to_string();
    }
    let c: Vec<char> = path.chars().collect();
    let varchar = |ch: char| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-';
    let find = |from: usize, ch: char| c[from.min(c.len())..].iter().position(|&x| x == ch).map(|i| i + from);
    let mut res = String::new();
    let mut i = 0usize;
    while i < c.len() {
        let ch = c[i];
        if ch == '\'' {
            // 작은따옴표 안은 펼치지 않는다
            match find(i + 1, '\'') {
                Some(j) => {
                    res.extend(&c[i..=j]);
                    i = j;
                }
                None => {
                    res.extend(&c[i..]);
                    i = c.len();
                    continue;
                }
            }
        } else if ch == '%' {
            if c.get(i + 1) == Some(&'%') {
                res.push('%');
                i += 1;
            } else {
                match find(i + 1, '%') {
                    None => {
                        res.extend(&c[i..]);
                        i = c.len();
                        continue;
                    }
                    Some(j) => {
                        let var: String = c[i + 1..j].iter().collect();
                        match get(&var) {
                            Some(v) => res.push_str(&v),
                            None => {
                                res.push('%');
                                res.push_str(&var);
                                res.push('%');
                            }
                        }
                        i = j;
                    }
                }
            }
        } else if ch == '$' {
            if c.get(i + 1) == Some(&'$') {
                res.push('$');
                i += 1;
            } else if c.get(i + 1) == Some(&'{') {
                match find(i + 2, '}') {
                    None => {
                        res.extend(&c[i..]);
                        i = c.len();
                        continue;
                    }
                    Some(j) => {
                        let var: String = c[i + 2..j].iter().collect();
                        match get(&var) {
                            Some(v) => res.push_str(&v),
                            None => {
                                res.push_str("${");
                                res.push_str(&var);
                                res.push('}');
                            }
                        }
                        i = j;
                    }
                }
            } else {
                let mut j = i + 1;
                let mut var = String::new();
                while j < c.len() && varchar(c[j]) {
                    var.push(c[j]);
                    j += 1;
                }
                match get(&var) {
                    Some(v) => res.push_str(&v),
                    None => {
                        res.push('$');
                        res.push_str(&var);
                    }
                }
                // 이름 뒤 첫 글자는 다음 바퀴가 처리한다(원본 `index -= 1`)
                i = j;
                continue;
            }
        } else {
            res.push(ch);
        }
        i += 1;
    }
    res
}

/// `shutil.which(cmd, path=…)` — 윈도는 현재 폴더 먼저·PATHEXT 확장자, 포직스는 실행 권한. 못 찾으면 `None`.
pub fn which(cmd: &str, path: &str, f: Flavor) -> Option<String> {
    let win = f == Flavor::Win;
    let mut dirs: Vec<String> = Vec::new();
    if win {
        dirs.push(".".into());
    }
    let sep = if win { ';' } else { ':' };
    dirs.extend(path.split(sep).filter(|d| !d.is_empty()).map(str::to_string));
    let exts: Vec<String> = if win {
        let pe = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        pe.split(';').filter(|e| !e.is_empty()).map(str::to_string).collect()
    } else {
        Vec::new()
    };
    let files: Vec<String> = if win {
        if exts.iter().any(|e| cmd.to_lowercase().ends_with(&e.to_lowercase())) {
            vec![cmd.to_string()]
        } else {
            exts.iter().map(|e| format!("{cmd}{e}")).collect()
        }
    } else {
        vec![cmd.to_string()]
    };
    let ok = |p: &Path| -> bool {
        #[cfg(unix)]
        if !win {
            use std::os::unix::fs::PermissionsExt;
            return p.is_file() && p.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
        }
        p.is_file()
    };
    let mut seen = std::collections::HashSet::new();
    for d in dirs {
        if !seen.insert(d.to_lowercase()) {
            continue;
        }
        for name in &files {
            let p = Path::new(&d).join(name);
            if ok(&p) {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    None
}

fn cmd_status(target: &str, home: &str, f: Flavor, get_env: &dyn Fn(&str) -> Option<String>) -> (&'static str, String) {
    let parts = split_args(target);
    let Some(first0) = parts.first() else { return st("bad", "대상 비어 있음") };
    let first = expandvars(first0, get_env);
    let drive_like = {
        let b = first.as_bytes();
        b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
    };
    if first.contains(['\\', '/']) || drive_like {
        let mut p = first.clone();
        if !home.is_empty() && !pathfn::isabs(&p, f) {
            p = pathfn::join(home, &p, f);
        }
        return if is_file(&p) {
            st("ok", "실행 대상 있음")
        } else if is_dir(&p) {
            st("bad", "실행 대상이 폴더")
        } else {
            st("bad", "실행 대상 없음")
        };
    }
    if CMD_BUILTINS.contains(&first.to_lowercase().as_str()) {
        return st("ok", "cmd 내장 명령");
    }
    if !home.is_empty() && is_file(&pathfn::join(home, &first, f)) {
        return st("ok", "작업 폴더에 있음");
    }
    let sep = if f == Flavor::Win { ';' } else { ':' };
    let search = format!("{}{}", if home.is_empty() { String::new() } else { format!("{home}{sep}") }, get_env("PATH").unwrap_or_default());
    if which(&first, &search, f).is_some() {
        return st("ok", "PATH 에서 찾음");
    }
    st("warn", "찾지 못함 (PATH·작업폴더에 없음)")
}

/// 링크 상태 — 원본 `link_status`. `get_env` 는 환경 변수(시험에서 바꿔 넣는다).
pub fn link_status_with(item: &Value, f: Flavor, get_env: &dyn Fn(&str) -> Option<String>) -> Status {
    let get = |k: &str| item.get(k).filter(|v| super::truthy(v)).map(py_str).unwrap_or_default().trim().to_string();
    let kind = item.get("kind").and_then(Value::as_str).unwrap_or("folder").to_string();
    let target = get("target");
    let workdir = get("workdir");
    if kind == "url" {
        return Status { state: "na", text: "—".into(), workdir: None };
    }
    let wd = if workdir.is_empty() { None } else { Some(is_dir(&workdir)) };
    let (mut state, mut text) = if target.is_empty() {
        st("bad", "대상 비어 있음")
    } else if kind == "cmd" {
        cmd_status(&target, if wd == Some(true) { &workdir } else { "" }, f, get_env)
    } else if kind == "folder" {
        if is_dir(&target) {
            st("ok", "폴더 있음")
        } else if is_file(&target) {
            st("warn", "폴더가 아니라 파일 (그 상위 폴더가 열림)")
        } else {
            st("bad", "폴더 없음")
        }
    } else if is_file(&target) {
        st("ok", "파일 있음")
    } else if is_dir(&target) {
        st("warn", "파일이 아니라 폴더 (탐색기로 열림)")
    } else {
        st("bad", "파일 없음")
    };
    if state == "bad" && target.contains('%') && kind != "cmd" && expandvars(&target, get_env) != target {
        text.push_str(" (환경변수는 펼치지 않음)");
    }
    if wd == Some(false) {
        text.push_str(" · 작업폴더 없음");
        if state == "ok" {
            state = "warn";
        }
    }
    Status { state, text, workdir: wd }
}

/// 이 PC 규칙·환경 변수로 [`link_status_with`].
pub fn link_status(item: &Value) -> Status {
    link_status_with(item, pathfn::CUR, &|k| std::env::var(k).ok())
}
