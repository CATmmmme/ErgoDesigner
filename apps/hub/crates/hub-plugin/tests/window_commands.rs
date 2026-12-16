//! 동기 `#[tauri::command]` 가 창 함수를 부르지 않는지 소스를 읽어 검사한다(R0748 멈춤 결함 · 결함 찾기 1회차).
//!
//! 까닭: 동기 명령은 윈도에서 메인 스레드가 플러그인 저장소 잠금을 쥔 채 돌린다. 그 안에서 창 함수(`set_size`·`show`·`destroy`·창 만들기 …)가 창 사건(크기·자리·초점·닫힘)을
//! 일으키면 처리기가 같은 잠금을 다시 잡으려다 스스로 멈춘다. 창을 만지는 명령은 `#[tauri::command(async)]`(일꾼 스레드)여야 한다.
//!
//! 범위: 허브·패드·노트 플러그인 crate 의 `src/` 전체(셋 다 한 앱 안의 플러그인이라 한 잠금을 나눠 쥔다).
//! 명령 찾는 규칙은 build.rs `command_fns` 와 같다 — `#[tauri::command` 로 시작하는 줄(`(async)`·`(rename_all …)`·줄 끝 주석 꼴 포함, `#[cfg(test)]` 뒤는 제외).
//! 읽는 이름은 `pub`·`pub(crate)`·`async`·`unsafe` 앞머리를 모두 건너뛴다. 명령 몸통과 그 몸통이 부르는 같은 crate 안 함수(이름이 같은 것 전부, 건너 건너까지)를 본다.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// 창을 만지는 메서드 이름(`.이름(` 또는 `::이름(` 꼴만 센다)
const WINDOW_CALLS: &[&str] = &[
    "set_size", "set_position", "show", "hide", "destroy", "close", "set_focus", "minimize", "unminimize", "maximize", "unmaximize", "toggle_maximize", "set_always_on_top", "set_always_on_bottom", "build",
    "set_fullscreen", "set_decorations", "start_dragging", "start_resize_dragging", "set_title", "set_icon", "set_theme", "set_background_color", "set_min_size", "set_max_size", "print", "popup_menu",
    "set_skip_taskbar", "center", "request_user_attention", "set_enabled", "set_resizable", "set_shadow", "set_bounds", "reparent", "set_zoom", "run_on_main_thread", "set_effects", "set_ignore_cursor_events",
    "set_visible_on_all_workspaces", "set_content_protected", "navigate", "reload", "eval", "open_devtools", "add_child", "set_auto_resize", "set_overlay_icon", "set_progress_bar",
];
/// `set_cursor_*`·`set_badge_*` 꼴
const WINDOW_PREFIXES: &[&str] = &["set_cursor_", "set_badge_"];
/// 이 이름이 나오면 창 만들기다
const WINDOW_TYPES: &[&str] = &["WebviewWindowBuilder", "WindowBuilder", "WebviewBuilder"];

/// 동기로 남아도 되는데 창 함수 이름이 걸리는 명령 — 이름 → 까닭. 새로 적을 때는 정말 창이 아닌지 확인한다(여기 있는 것이 소스에서 사라지면 시험이 알려 준다).
const SYNC_WINDOW_NAME_OK: &[(&str, &str)] = &[("doc_close", "문서 저널을 닫는 `d.close(&id)` — 창이 아니다(pad-core 문서 모델)")];

struct Cmd {
    file: String,
    name: String,
    is_async: bool,
    /// 명령 몸통에서 바로 보이는 창 호출 + 부르는 함수 이름들
    hits: Vec<String>,
    /// (이름, 점 호출인가) — 점 호출(`x.foo()`)은 같은 파일의 함수만, 그 밖(`foo()`·`a::foo()`)은 같은 crate 어디든 따라간다(`Command::spawn()` 같은 남의 메서드와 이름이 겹쳐도 엉뚱한 길을 타지 않게)
    calls: BTreeSet<(String, bool)>,
}

/// 한 함수 몸통에서 읽은 것 — (부르는 함수, 창 호출)
type Scan = (BTreeSet<(String, bool)>, Vec<String>);

/// 주석·문자열·글자 리터럴 속을 공백으로 바꾼 소스(길이·줄 유지) — 그 안의 `#[tauri::command`·괄호·중괄호가 읽기를 흐리지 않게
fn clean(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    while i < b.len() {
        let c = b[i];
        let nx = b.get(i + 1).copied().unwrap_or('\0');
        if c == '/' && nx == '/' {
            while i < b.len() && b[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && nx == '*' {
            let mut depth = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(b[i]));
                    i += 1;
                }
            }
        } else if c == 'r' && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_')) && (nx == '"' || nx == '#') && {
            let mut j = i + 1;
            while b.get(j) == Some(&'#') {
                j += 1;
            }
            b.get(j) == Some(&'"')
        } {
            let mut j = i + 1;
            let mut hashes = 0;
            while b[j] == '#' {
                hashes += 1;
                j += 1;
            }
            out.push_str(&" ".repeat(j + 1 - i));
            i = j + 1;
            while i < b.len() {
                if b[i] == '"' && (0..hashes).all(|k| b.get(i + 1 + k) == Some(&'#')) {
                    out.push_str(&" ".repeat(1 + hashes));
                    i += 1 + hashes;
                    break;
                }
                out.push(blank(b[i]));
                i += 1;
            }
        } else if c == '"' {
            out.push('"');
            i += 1;
            while i < b.len() && b[i] != '"' {
                if b[i] == '\\' && i + 1 < b.len() {
                    out.push(' ');
                    i += 1;
                }
                out.push(blank(b[i]));
                i += 1;
            }
            out.push('"');
            i += 1;
        } else if c == '\'' && (nx == '\\' || b.get(i + 2) == Some(&'\'')) {
            // 글자 리터럴('x'·'\n'·'\u{..}') — 생명 표시('a)와 구별한다
            out.push('\'');
            i += 1;
            while i < b.len() && b[i] != '\'' {
                if b[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                out.push(' ');
                i += 1;
            }
            out.push('\'');
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `open` 위치의 여는 괄호에 짝지어진 닫는 괄호 위치(`(`·`[`·`{` 어느 것이든)
fn matching(s: &[char], open: usize) -> usize {
    let (o, c) = match s[open] {
        '(' => ('(', ')'),
        '[' => ('[', ']'),
        _ => ('{', '}'),
    };
    let mut d = 0;
    for (k, ch) in s.iter().enumerate().skip(open) {
        if *ch == o {
            d += 1;
        } else if *ch == c {
            d -= 1;
            if d == 0 {
                return k;
            }
        }
    }
    panic!("짝 없는 괄호: {}", s[open..].iter().take(60).collect::<String>());
}

/// `fn 이름` 의 이름과 몸통(`{…}` 안, 없으면 None — 트레이트 선언)
fn fn_at(s: &[char], fn_pos: usize) -> Option<(String, Option<(usize, usize)>)> {
    let mut i = fn_pos + 2;
    while s.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    let st = i;
    while s.get(i).is_some_and(|c| is_ident(*c)) {
        i += 1;
    }
    if i == st {
        return None;
    }
    let name: String = s[st..i].iter().collect();
    // 서명 끝 — 괄호 밖 첫 `{`(몸통) 또는 `;`(선언)
    let mut d = 0;
    while i < s.len() {
        match s[i] {
            '(' | '[' => d += 1,
            ')' | ']' => d -= 1,
            '{' if d == 0 => return Some((name, Some((i + 1, matching(s, i))))),
            ';' if d == 0 => return Some((name, None)),
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_all(s: &[char], word: &str) -> Vec<usize> {
    let w: Vec<char> = word.chars().collect();
    (0..s.len().saturating_sub(w.len() - 1)).filter(|&i| s[i..i + w.len()] == w[..] && (i == 0 || !is_ident(s[i - 1])) && !s.get(i + w.len()).is_some_and(|c| is_ident(*c))).collect()
}

/// 몸통에서 부르는 이름들(마지막 마디, `이름(` 꼴)과 창 호출
fn scan_body(body: &[char]) -> Scan {
    let mut calls = BTreeSet::new();
    let mut hits = vec![];
    let mut i = 0;
    while i < body.len() {
        if is_ident(body[i]) && (i == 0 || !is_ident(body[i - 1])) {
            let st = i;
            while i < body.len() && is_ident(body[i]) {
                i += 1;
            }
            let word: String = body[st..i].iter().collect();
            let mut j = i;
            while body.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
            // 제네릭 `::<…>` 는 건너뛴다
            if body.get(j) == Some(&':') && body.get(j + 1) == Some(&':') && body.get(j + 2) == Some(&'<') {
                let mut d = 0;
                let mut k = j + 2;
                while k < body.len() {
                    if body[k] == '<' {
                        d += 1;
                    } else if body[k] == '>' {
                        d -= 1;
                        if d == 0 {
                            break;
                        }
                    }
                    k += 1;
                }
                j = k + 1;
                while body.get(j).is_some_and(|c| c.is_whitespace()) {
                    j += 1;
                }
            }
            if WINDOW_TYPES.contains(&word.as_str()) {
                hits.push(word.clone());
            }
            if body.get(j) == Some(&'(') {
                let mut p = st;
                while p > 0 && body[p - 1].is_whitespace() {
                    p -= 1;
                }
                let dotted = p > 0 && body[p - 1] == '.';
                let pathed = p > 1 && body[p - 1] == ':' && body[p - 2] == ':';
                if (dotted || pathed) && (WINDOW_CALLS.contains(&word.as_str()) || WINDOW_PREFIXES.iter().any(|x| word.starts_with(x))) {
                    hits.push(word.clone());
                }
                calls.insert((word, dotted));
            }
        } else {
            i += 1;
        }
    }
    (calls, hits)
}

/// 한 파일의 명령들과, 그 파일에 정의된 모든 함수의 (호출, 창 호출)
fn parse(file: &str, src: &str) -> (Vec<Cmd>, BTreeMap<String, Vec<(String, Scan)>>, usize) {
    let body_src = src.split("#[cfg(test)]").next().unwrap_or(src);
    let marker_lines = body_src.lines().filter(|l| l.trim_start().starts_with("#[tauri::command")).count();
    let cleaned: Vec<char> = clean(body_src).chars().collect();
    let s = &cleaned[..];
    let mut fns: BTreeMap<String, Vec<(String, Scan)>> = BTreeMap::new();
    for p in find_all(s, "fn") {
        if let Some((name, Some((a, b)))) = fn_at(s, p) {
            fns.entry(name).or_default().push((file.to_string(), scan_body(&s[a..b])));
        }
    }
    let mut cmds = vec![];
    for p in find_all_str(s, "#[tauri::command") {
        let open = p + 1; // `[`
        let close = matching(s, open);
        let attr: String = s[open..=close].iter().collect();
        let is_async_attr = attr.contains("async");
        // 속성 뒤: 다른 속성을 건너뛰고 `pub`·`pub(…)`·`async`·`unsafe`·`const` 앞머리 다음 `fn`
        let mut i = close + 1;
        let mut rust_async = false;
        loop {
            while s.get(i).is_some_and(|c| c.is_whitespace()) {
                i += 1;
            }
            if s.get(i) == Some(&'#') && s.get(i + 1) == Some(&'[') {
                i = matching(s, i + 1) + 1;
                continue;
            }
            let st = i;
            while s.get(i).is_some_and(|c| is_ident(*c)) {
                i += 1;
            }
            let w: String = s[st..i].iter().collect();
            match w.as_str() {
                "pub" => {
                    while s.get(i).is_some_and(|c| c.is_whitespace()) {
                        i += 1;
                    }
                    if s.get(i) == Some(&'(') {
                        i = matching(s, i) + 1;
                    }
                }
                "async" => rust_async = true,
                "unsafe" | "const" => {}
                "fn" => break,
                other => panic!("{file}: 명령 속성 뒤에서 함수를 못 읽었다 — `{other}` 근처"),
            }
        }
        let (name, body) = fn_at(s, i - 2).expect("fn 이름");
        let (a, b) = body.unwrap_or_else(|| panic!("{file}: 명령 {name} 에 몸통이 없다"));
        let (calls, hits) = scan_body(&s[a..b]);
        cmds.push(Cmd { file: file.to_string(), name, is_async: is_async_attr || rust_async, hits, calls });
    }
    (cmds, fns, marker_lines)
}

fn find_all_str(s: &[char], word: &str) -> Vec<usize> {
    let w: Vec<char> = word.chars().collect();
    (0..s.len().saturating_sub(w.len() - 1)).filter(|&i| s[i..i + w.len()] == w[..]).collect()
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut es: Vec<_> = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{} 을 못 읽는다: {e}", dir.display())).map(|e| e.unwrap().path()).collect();
    es.sort();
    for p in es {
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// 한 crate 의 동기 명령 가운데 창 함수에 닿는 것 — (crate, 명령, 닿는 길) 목록과 읽은 명령 수
fn violations(crate_src: &Path) -> (Vec<(String, String, String)>, usize, usize) {
    let mut files = vec![];
    rs_files(crate_src, &mut files);
    let (mut cmds, mut fns, mut marker_lines) = (vec![], BTreeMap::<String, Vec<(String, Scan)>>::new(), 0);
    for f in &files {
        let (c, g, m) = parse(&f.display().to_string(), &std::fs::read_to_string(f).unwrap());
        cmds.extend(c);
        for (k, v) in g {
            fns.entry(k).or_default().extend(v);
        }
        marker_lines += m;
    }
    let mut bad = vec![];
    for c in cmds.iter().filter(|c| !c.is_async) {
        // 몸통 → 부르는 함수 → … 를 따라가며 닿는 창 호출 하나를 적는다
        let mut seen = BTreeSet::new();
        let mut queue: Vec<(String, String, Vec<String>, BTreeSet<(String, bool)>)> = vec![(c.name.clone(), c.file.clone(), c.hits.clone(), c.calls.clone())];
        let mut found = None;
        'walk: while let Some((via, file, hits, calls)) = queue.pop() {
            if let Some(h) = hits.first() {
                found = Some(format!("{via} → {h}"));
                break 'walk;
            }
            for (callee, dotted) in calls {
                if seen.insert((callee.clone(), dotted, file.clone())) {
                    for (f, (cc, hh)) in fns.get(&callee).into_iter().flatten() {
                        if !dotted || *f == file {
                            queue.push((format!("{via} → {callee}"), f.clone(), hh.clone(), cc.clone()));
                        }
                    }
                }
            }
        }
        if let Some(path) = found {
            bad.push((c.file.clone(), c.name.clone(), path));
        }
    }
    (bad, cmds.len(), marker_lines)
}

fn plugin_srcs() -> Vec<PathBuf> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    vec![here.join("src"), here.join("../../../pad/crates/pad-plugin/src"), here.join("../../../note/crates/ergo-note-plugin/src")]
}

/// 창을 만질 수 있는 동기 명령이 없다 — 있으면 `#[tauri::command(async)]` 로 바꾼다(창이 아닌 이름 겹침이면 `SYNC_WINDOW_NAME_OK` 에 까닭과 함께 적는다)
#[test]
fn sync_commands_never_touch_windows() {
    let mut total = 0;
    let mut bad_all = vec![];
    for dir in plugin_srcs() {
        let (bad, n, marks) = violations(&dir);
        assert_eq!(n, marks, "{}: 읽은 명령 {n} 개가 `#[tauri::command` 줄 {marks} 개와 다르다 — 읽는 규칙이 어긋났다", dir.display());
        total += n;
        bad_all.extend(bad);
    }
    assert!(total > 280, "명령을 {total}개만 읽었다 — 찾는 범위·규칙이 어긋났다(2026-12-11 기준 297)");
    let stale: Vec<&str> = SYNC_WINDOW_NAME_OK.iter().map(|(n, _)| *n).filter(|n| !bad_all.iter().any(|(_, b, _)| b == n)).collect();
    assert!(stale.is_empty(), "허용 목록에 있는데 이제 걸리지 않는 명령(지운다): {stale:?}");
    let bad: Vec<_> = bad_all.iter().filter(|(_, n, _)| !SYNC_WINDOW_NAME_OK.iter().any(|(ok, _)| ok == n)).collect();
    assert!(bad.is_empty(), "창을 만질 수 있는 동기 명령(윈도에서 메인 스레드 잠금 멈춤 — `(async)` 로): {bad:#?}");
}

/// 읽기 규칙 자체 시험 — 이름 꼴·속성 꼴·불러 들어가는 길을 가짜 소스로 본다
#[test]
fn scanner_reads_forms_and_callees() {
    let src = r##"
use tauri::*;
/// 문서 `#[tauri::command]` 는 글이라 센 셈이 아니다
#[tauri::command] // 줄 끝 주석
pub fn plain_ok(a: String) -> u8 { let s = "win.show()"; 1 }

#[tauri::command(async)]
pub async fn async_form(win: WebviewWindow) { win.show().ok(); }

#[tauri::command(
    rename_all = "snake_case"
)]
pub(crate) fn crate_form(win: WebviewWindow) { helper(&win); }

#[tauri::command(async, rename_all = "snake_case")] // 주석 (async)
pub(crate) fn async_rename(win: WebviewWindow) { win.hide().ok(); }

#[tauri::command]
#[allow(clippy::x)]
pub fn two_hop(win: WebviewWindow) { mid(&win) }

#[tauri::command]
pub fn builder_form(app: AppHandle) { let _ = WebviewWindowBuilder::new(&app, "a", u()); }

fn helper(w: &WebviewWindow) { let _ = w.set_size(s()); }
fn mid(w: &WebviewWindow) { deep(w) }
fn deep(w: &WebviewWindow) { let _ = w.destroy(); }
#[cfg(test)]
mod t { #[tauri::command] pub fn in_tests(w: W) { w.show(); } }
"##;
    let (cmds, _, marks) = parse("fake.rs", src);
    let names: Vec<(&str, bool)> = cmds.iter().map(|c| (c.name.as_str(), c.is_async)).collect();
    assert_eq!(names, [("plain_ok", false), ("async_form", true), ("crate_form", false), ("async_rename", true), ("two_hop", false), ("builder_form", false)]);
    assert_eq!(marks, 6, "줄 세기는 build.rs 규칙(줄 앞머리) 그대로 — 문서 줄 속 글은 세지 않는다");
    let dir = std::env::temp_dir().join(format!("winscan-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fake.rs"), src).unwrap();
    let (bad, n, m) = violations(&dir);
    let _ = std::fs::remove_dir_all(&dir); // 시험이 만든 임시 폴더만 지운다
    assert_eq!((n, m), (6, 6));
    let got: Vec<(&str, &str)> = bad.iter().map(|(_, n, p)| (n.as_str(), p.as_str())).collect();
    assert_eq!(got, [("crate_form", "crate_form → helper → set_size"), ("two_hop", "two_hop → mid → deep → destroy"), ("builder_form", "builder_form → WebviewWindowBuilder")]);
}
