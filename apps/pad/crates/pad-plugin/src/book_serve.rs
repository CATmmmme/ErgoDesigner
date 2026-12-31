//! 교재(`app/books/`)를 그려 보는 전용 주소(`ergobook`)의 응답 만들기 — tauri·pad-sel 에 기대지 않는다(교재 팩 설계서 S2, docs/교재-팩.md 1-3·2-3·2-5).
//!
//! 출처: ErgoNote `crates/ergo-note-plugin/src/html_serve.rs`(541efa3, R0690)의 `csp`·`percent_decode`·`hexval`·`flag`·`notice`·`base_headers` 를 그대로 복사했다 — 노트 코드는 지금 다른 팀원이 고치는 중이라
//! 건드리지 않고, 2단계에서 `orca-ui/crates/ergo-common` 으로 뽑아 두 앱이 같이 쓴다(설계서 2-3). 시험 벡터도 같게 둔다. 노트와 다른 점: 볼트 토큰·경로 풀이가 없다 — 내줄 것은 설치된 팩의 서명된 색인(`books.json`)에 적힌 html 뿐이고,
//! 응답마다 그 파일의 sha256 을 서명된 `files` 행과 다시 대조한다(팩 폴더는 사용자가 쓸 수 있는 곳이라는 `PackStore::scan` 의 전제와 같다). 그림·css·글꼴 요청은 받지 않는다(교재는 바깥 자원 없는 한 장).
//!
//! 주소 꼴: `<체계>/<팩>/<책>/<장>.html?d=1[&s=1][&t=dark|light][&a=#rrggbb]` — `d=1` 이 없으면(교재 안 링크로 다른 문서에 가는 요청) 안내 쪽만, `s=1` 이면 인라인 스크립트를 허용한다.
//! `<!--ergo-theme-->` 표식 자리에는 테마 변수(`THEME_NAMES` 열두 개 + `color-scheme`)를 끼워 내준다 — 샌드박스 틀은 부모의 CSS 변수를 상속받지 못한다(2-5).
//! 이 파일은 `examples/book_serve_http.rs` 가 화면 시험용 작은 서버로도 쓴다.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 전용 주소 체계 이름 — 노트의 `ergohtml` 과 다르다(ErgoDesigner 는 노트·패드 두 플러그인을 한 프로세스에 싣는다).
pub const SCHEME: &str = "ergobook";
/// 교재 파일 하나 상한 — 묶음기(`scripts/bundle_selector.py` `MAX_BOOK_BYTES`)와 같은 값이어야 한다 `[AI 제안 — 가장 큰 후보 LLM 그로킹이 1.25 MB]`.
pub const MAX_BOOK_BYTES: u64 = 16 * 1024 * 1024;
/// 색인 `books.json` 상한(팩 `pack.json` 상한 1 MB 와 같은 값)
const MAX_INDEX_BYTES: u64 = 1024 * 1024;
/// 인용 자료(`.cite.json`) 하나 상한 — 가장 큰 실제 장이 24 KB 라 40배 여유 `[AI 제안]`
pub const MAX_CITE_BYTES: u64 = 1024 * 1024;
/// 책·장 제목 상한(글자 수) — scripts/bundle_selector.py `MAX_BOOK_TITLE` 과 같아야 한다
const MAX_TITLE_CHARS: usize = 200;
/// 테마 변수를 끼울 자리 표식(교재 html 머리에 둔다 — 없는 장은 그대로 내준다)
pub const THEME_MARK: &[u8] = b"<!--ergo-theme-->";
const INDEX_ROW: &str = "app/books/books.json";
/// 색 계약 변수 이름 열두 개(2-5) — 부모가 틀에 보내는 `theme` 메시지도 이 이름만 허용한다.
pub const THEME_NAMES: [&str; 12] = [
    "--background", "--foreground", "--card", "--muted-foreground", "--border", "--chart-1", "--chart-2", "--chart-3", "--chart-4", "--destructive", "--font-sans", "--font-mono",
];

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

// ---- 색인: 팩의 서명된 `books.json` ----

/// 장 하나 — `bg` 가 있으면 테마를 따르지 않는 읽을거리(`theme:"fixed"`, 판이 그 바탕색을 틀 바탕에 깐다).
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    /// 팩 안 경로(`app/books/…`)
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    pub bg: Option<String>,
    /// 인용 자료(`.cite.json`)의 팩 안 경로(S4 가 읽는다)
    pub cite: Option<String>,
    /// `cite` 파일의 서명된 (크기, sha256) — `book_status` 가 읽을 때 대조한다
    pub cite_sig: Option<(u64, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub chapters: Vec<Chapter>,
}

/// 정상 팩 하나의 교재들 — `root` 는 설치 폴더.
#[derive(Clone, Debug)]
pub struct PackBooks {
    pub pack: String,
    pub version: String,
    pub root: PathBuf,
    pub books: Vec<Book>,
}

/// 설치된 정상 팩 전부의 교재 색인(팩을 넣거나 뺄 때 다시 만든다).
#[derive(Clone, Debug, Default)]
pub struct BookIndex {
    pub packs: Vec<PackBooks>,
    /// 색인을 못 읽은 팩의 사유(안내용 — 그 팩의 교재만 빠진다)
    pub problems: Vec<String>,
    /// 정상 팩에 든 계산기 화면(`calc_serve`, R0768) — 팩 폴더 대조를 한 번만 하려고 교재와 같은 색인에 둔다
    pub screens: Vec<crate::calc_serve::ScreenEntry>,
}

fn valid_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

/// 팩 안 경로 조각: 영문·숫자로 시작하고 영문·숫자·`.`·`_`·`-` 만(묶음기 `BOOK_PART` 와 같은 규칙)
fn valid_part(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric) && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

fn valid_rel(rel: &str, suffix: &str) -> bool {
    rel.ends_with(suffix) && rel.split('/').count() <= 4 && rel.split('/').all(valid_part)
}

fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Debug, PartialEq)]
pub enum ReadErr {
    Missing,
    TooBig,
    /// 파일이 서명된 files 행과 다르다(크기·sha256)
    Changed,
}

/// 팩 폴더 안 파일을 읽고 서명된 `files` 행(크기·sha256)과 대조한다. 폴더 밖(링크 포함)·파일이 아닌 것·상한 넘는 것은 거절.
pub fn read_verified(root: &Path, rel: &str, bytes: u64, sha256: &str, max: u64) -> Result<Vec<u8>, ReadErr> {
    let base = std::fs::canonicalize(root).map_err(|_| ReadErr::Missing)?;
    let real = std::fs::canonicalize(root.join(rel)).map_err(|_| ReadErr::Missing)?;
    if !real.starts_with(&base) || !real.is_file() {
        return Err(ReadErr::Missing);
    }
    // 한 번 연 핸들로 크기도 재고 읽는다 — 경로를 세 번 따로 열면 그 사이에 파일이 바뀔 수 있다(L9). 읽기는 `max + 1` 바이트에서 끊어 상한 넘는 파일을 통째로 올리지 않는다.
    let file = std::fs::File::open(&real).map_err(|_| ReadErr::Missing)?;
    let len = file.metadata().map_err(|_| ReadErr::Missing)?.len();
    if len > max || bytes > max {
        return Err(ReadErr::TooBig);
    }
    if len != bytes {
        return Err(ReadErr::Changed);
    }
    let mut body = Vec::with_capacity(usize::try_from(bytes).unwrap_or(0));
    std::io::Read::read_to_end(&mut std::io::Read::take(file, max + 1), &mut body).map_err(|_| ReadErr::Missing)?;
    if body.len() as u64 != bytes || sha256_hex(&body) != sha256 {
        return Err(ReadErr::Changed);
    }
    Ok(body)
}

/// 정상 팩 하나의 `app/books/books.json` 을 읽는다. `rows` = 서명된 `files` 행(경로 → (크기, sha256)). 색인이 없으면 `Ok(None)`(교재 없는 팩), 있는데 어긋나면 `Err`(그 팩의 교재는 내주지 않는다).
/// 색인 자신도 `files` 행과 대조해 읽고(서명이 덮는 바이트만 믿는다), 장마다 `file` 이 `files` 행에 있고 색인의 sha256 이 그 행과 같아야 한다.
pub fn read_pack_books(pack: &str, version: &str, root: &Path, rows: &BTreeMap<String, (u64, String)>) -> Result<Option<PackBooks>, String> {
    let Some((bytes, sha)) = rows.get(INDEX_ROW) else { return Ok(None) };
    let text = read_verified(root, INDEX_ROW, *bytes, sha, MAX_INDEX_BYTES).map_err(|e| format!("{pack}: books.json {e:?}"))?;
    let v: Value = serde_json::from_slice(&text).map_err(|e| format!("{pack}: books.json: {e}"))?;
    let bad = |what: String| format!("{pack}: books.json {what}");
    if v["v"] != 1 {
        return Err(bad("v 가 1 이 아님".into()));
    }
    let list = v["books"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| bad("books 가 빈 배열이거나 없음".into()))?;
    let (mut books, mut seen) = (Vec::new(), Vec::<(String, String)>::new());
    for b in list {
        let id = b["id"].as_str().filter(|s| valid_id(s)).ok_or_else(|| bad(format!("책 id 가 올바르지 않음: {}", b["id"])))?;
        let title = b["title"].as_str().filter(|s| !s.is_empty() && s.chars().count() <= MAX_TITLE_CHARS).ok_or_else(|| bad(format!("{id}: title 없음")))?;
        let kind = b["kind"].as_str().unwrap_or("book");
        let chs = b["chapters"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| bad(format!("{id}: chapters 가 빈 배열이거나 없음")))?;
        let mut chapters = Vec::new();
        for c in chs {
            let cid = c["id"].as_str().filter(|s| valid_id(s)).ok_or_else(|| bad(format!("{id}: 장 id 가 올바르지 않음: {}", c["id"])))?;
            let ctitle = c["title"].as_str().filter(|s| !s.is_empty() && s.chars().count() <= MAX_TITLE_CHARS).ok_or_else(|| bad(format!("{id}/{cid}: title 없음")))?;
            if seen.iter().any(|(b, c)| b == id && c == cid) {
                return Err(bad(format!("{id}/{cid} 가 겹침")));
            }
            seen.push((id.into(), cid.into()));
            let file = c["file"].as_str().filter(|f| valid_rel(f, ".html")).ok_or_else(|| bad(format!("{id}/{cid}: file 이 안전한 .html 경로가 아님")))?;
            let path = format!("app/books/{file}");
            let (fbytes, fsha) = rows.get(&path).ok_or_else(|| bad(format!("{id}/{cid}: {path} 가 서명된 files 행에 없음")))?;
            if c["sha256"].as_str() != Some(fsha.as_str()) {
                return Err(bad(format!("{id}/{cid}: sha256 이 files 행과 다름")));
            }
            let bg = match (c["theme"].as_str().unwrap_or("follow"), c["bg"].as_str()) {
                ("follow", _) => None,
                ("fixed", Some(bg)) if valid_color(bg) => Some(bg.to_ascii_lowercase()),
                _ => return Err(bad(format!("{id}/{cid}: theme 은 follow, 또는 fixed + bg(#rrggbb)"))),
            };
            let cite = match c["cite"].as_str() {
                None => None,
                Some(f) if valid_rel(f, ".cite.json") && rows.contains_key(&format!("app/books/{f}")) => Some(format!("app/books/{f}")),
                Some(f) => return Err(bad(format!("{id}/{cid}: cite 가 files 행에 없거나 .cite.json 이 아님: {f}"))),
            };
            let cite_sig = cite.as_ref().and_then(|f| rows.get(f).cloned());
            chapters.push(Chapter { id: cid.into(), title: ctitle.into(), file: path, sha256: fsha.clone(), bytes: *fbytes, bg, cite, cite_sig });
        }
        books.push(Book { id: id.into(), title: title.into(), kind: kind.into(), chapters });
    }
    Ok(Some(PackBooks { pack: pack.into(), version: version.into(), root: root.into(), books }))
}

impl BookIndex {
    pub fn find(&self, pack: &str, book: &str, chapter: &str) -> Option<(&PackBooks, &Chapter)> {
        let p = self.packs.iter().find(|p| p.pack == pack)?;
        let c = p.books.iter().find(|b| b.id == book)?.chapters.iter().find(|c| c.id == chapter)?;
        Some((p, c))
    }

    /// 화면용 목차(`book_index` 명령의 응답): 팩·책·장과 테마 표. 파일 경로는 내보내지 않는다.
    pub fn to_json(&self) -> Value {
        let packs: Vec<Value> = self
            .packs
            .iter()
            .map(|p| {
                let books: Vec<Value> = p
                    .books
                    .iter()
                    .map(|b| {
                        let chapters: Vec<Value> = b
                            .chapters
                            .iter()
                            .map(|c| json!({"id": c.id, "title": c.title, "sha256": c.sha256, "bytes": c.bytes, "theme": if c.bg.is_some() { "fixed" } else { "follow" }, "bg": c.bg, "cite": c.cite.is_some()}))
                            .collect();
                        json!({"id": b.id, "title": b.title, "kind": b.kind, "chapters": chapters})
                    })
                    .collect();
                json!({"pack": p.pack, "version": p.version, "books": books})
            })
            .collect();
        let table = |t: &str| Value::Object(theme_vars(t, None).into_iter().map(|(k, v)| (k.to_string(), Value::String(v))).collect());
        json!({"packs": packs, "problems": self.problems, "scheme": SCHEME, "themes": {"dark": table("dark"), "light": table("light")}})
    }
}

// ---- 테마(색 계약, 2-5) ----

/// 테마(`dark`|`light`, 모르는 값은 dark)의 색 계약 변수 열두 개. `accent`(`#rrggbb`)가 올바르면 `--chart-2`(패드의 포인트 줄 자리)를 그 색으로 바꾼다.
/// 값 원본은 orca-ui `tokens.json` — 밝게는 `deep.light`(plate-mid·plate-b·text·text-faint·plate-edge)와 `color.light`(primary-ink·current·ok-ink·error-ink), 어둡게는 패드 `deep.css`(--bg·--plate-mid·--text-faint·--acc-mid)와
/// `color.dark`(text·primary·ok·error), 글꼴은 `font`. 값 출처 표시(R0530-4): `--chart-4`(보라)는 토큰에 없어 `[AI 제안]`이다.
/// 밝은 바탕은 순백(#fff)을 피하려 plate-mid(#f6f7f9)·카드 plate-b(#edeff3)를 쓴다 — 틀 안 순백 화소 검사(설계서 2-5)가 바닥 드러남을 잡도록.
pub fn theme_vars(theme: &str, accent: Option<&str>) -> Vec<(&'static str, String)> {
    let light = theme == "light";
    let pick = |dark: &str, lite: &str| (if light { lite } else { dark }).to_string();
    let mut v = vec![
        ("--background", pick("#0c0d11", "#f6f7f9")),
        ("--foreground", pick("#f4f5f6", "#1e2124")),
        ("--card", pick("#181a20", "#edeff3")),
        ("--muted-foreground", pick("#a8a8a8", "#596068")),
        ("--border", pick("rgba(128, 128, 128, 0.25)", "rgba(60, 66, 78, 0.22)")),
        ("--chart-1", pick("#7db0ff", "#245fca")),
        ("--chart-2", pick("#ff8f2e", "#b9771b")),
        ("--chart-3", pick("#5fb37a", "#2c6b46")),
        ("--chart-4", pick("#c08cff", "#7a4fc4")), // [AI 제안]
        ("--destructive", pick("#e0726c", "#a33c36")),
        ("--font-sans", "\"Segoe UI Variable Text\",\"Segoe UI\",\"Malgun Gothic\",sans-serif".to_string()),
        ("--font-mono", "\"Cascadia Mono\",\"SFMono-Regular\",Consolas,\"D2Coding\",\"Malgun Gothic\",monospace".to_string()),
    ];
    if let Some(a) = accent.filter(|a| valid_color(a)) {
        v[6].1 = a.to_ascii_lowercase();
    }
    v
}

/// 표식 자리에 들어갈 글: `<meta color-scheme>` + `:root` 변수. 테마를 따르지 않는 장(`fixed`)은 빈 글.
fn theme_block(theme: &str, accent: Option<&str>) -> String {
    let scheme = if theme == "light" { "light" } else { "dark" };
    let vars: String = theme_vars(scheme, accent).iter().map(|(k, v)| format!("{k}:{v};")).collect();
    format!("<meta name=\"color-scheme\" content=\"{scheme}\"><style>:root{{color-scheme:{scheme};{vars}}}</style>")
}

fn with_theme(body: Vec<u8>, block: &str) -> Vec<u8> {
    match body.windows(THEME_MARK.len()).position(|w| w == THEME_MARK) {
        Some(i) => [&body[..i], block.as_bytes(), &body[i + THEME_MARK.len()..]].concat(),
        None => body,
    }
}

// ---- 응답 ----

/// 이 문서에만 걸리는 CSP(노트 `html_serve::csp` 와 같은 글). `src` 는 문서 자신의 출처(`ergobook:` 또는 `http://ergobook.localhost`).
/// 바깥 주소로 나가지 않는다(default-src 'none' 바탕) — 그림·글꼴은 data:·blob:·같은 출처까지만, 연결·틀·플러그인·폼·base 없음, eval 없음.
/// `sandbox` 는 iframe 속성과 같은 뜻을 머리에서도 한 번 더 건다(같은 출처 아님·팝업·최상위 이동·폼 없음).
pub fn csp(scripts: bool, src: &str) -> String {
    format!(
        "default-src 'none'; img-src data: blob: {src}; style-src 'unsafe-inline' {src}; font-src data: {src}; media-src data: blob:; \
         script-src {}; form-action 'none'; base-uri 'none'; sandbox{}",
        if scripts { "'unsafe-inline'" } else { "'none'" },
        if scripts { " allow-scripts" } else { "" }
    )
}

fn hexval(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// `%XX` 풀기(UTF-8 이 아니거나 `%` 뒤가 16진수가 아니면 None)
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let v = hexval(*b.get(i + 1)?)? * 16 + hexval(*b.get(i + 2)?)?;
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// 질의 글에서 `key=값` 의 값(없으면 None)
fn param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|p| p.strip_prefix(key)?.strip_prefix('='))
}

fn flag(query: &str, key: &str) -> bool {
    param(query, key) == Some("1")
}

fn notice(status: u16, msg: &str, src: &str) -> Reply {
    let page = format!(
        "<!doctype html><html lang=\"ko\"><meta charset=\"utf-8\"><title>ErgoPad</title><style>body{{margin:0;padding:24px;font:14px/1.6 system-ui,sans-serif;color:#444;background:#fff}}</style><p>{msg}</p>"
    );
    Reply { status, headers: base_headers("text/html; charset=utf-8", &csp(false, src)), body: page.into_bytes() }
}

fn base_headers(content_type: &str, csp: &str) -> Vec<(&'static str, String)> {
    vec![
        ("Content-Type", content_type.into()),
        ("Content-Security-Policy", csp.into()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Referrer-Policy", "no-referrer".into()),
        ("Cache-Control", "no-store".into()),
    ]
}

/// '/팩/책/장.html' → (팩, 책, 장 id). 조각이 비었거나 `.`·`..`·`/`·`\`·`:`·NUL·점으로 시작하면 None
fn split_path(path: &str) -> Option<(String, String, String)> {
    let mut segs = Vec::new();
    for raw in path.strip_prefix('/')?.split('/') {
        let s = percent_decode(raw)?;
        if s.is_empty() || s.starts_with('.') || s.contains(['/', '\\', ':', '\0']) {
            return None;
        }
        segs.push(s);
    }
    let [pack, book, last] = <[String; 3]>::try_from(segs).ok()?;
    let id = last.strip_suffix(".html")?.to_string();
    Some((pack, book, id))
}

/// 요청 하나의 응답. 내주는 것은 색인에 적힌 장 html 뿐이고 응답마다 서명된 sha256 을 다시 대조한다 — 어긋나면 안내 쪽만 준다.
pub fn respond(index: &BookIndex, path: &str, query: &str, src: &str) -> Reply {
    let Some((pack, book, chapter)) = split_path(path) else { return notice(400, "이 보기에서 열 수 없는 주소예요.", src) };
    if !flag(query, "d") {
        return notice(403, "이 보기에서는 다른 문서나 바깥 주소로 이동하지 않아요.", src);
    }
    let Some((p, c)) = index.find(&pack, &book, &chapter) else { return notice(404, "교재를 찾지 못했어요. 팩을 다시 가져와 주세요.", src) };
    let body = match read_verified(&p.root, &c.file, c.bytes, &c.sha256, MAX_BOOK_BYTES) {
        Ok(b) => b,
        Err(ReadErr::Changed) => return notice(409, "팩 파일이 바뀌었어요 — 팩을 다시 가져오세요.", src),
        Err(ReadErr::TooBig) => return notice(413, "파일이 커서 이 보기에서 열지 않아요.", src),
        Err(ReadErr::Missing) => return notice(404, "교재 파일을 찾지 못했어요. 팩을 다시 가져와 주세요.", src),
    };
    let body = if c.bg.is_some() { with_theme(body, "") } else { with_theme(body, &theme_block(param(query, "t").unwrap_or("dark"), param(query, "a").map(|a| percent_decode(a).unwrap_or_default()).as_deref())) };
    let ct = if std::str::from_utf8(&body).is_ok() { "text/html; charset=utf-8" } else { "text/html" };
    Reply { status: 200, headers: base_headers(ct, &csp(flag(query, "s"), src)), body }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const S: &str = "ergobook:";
    const PAGE: &str = "<!doctype html><meta charset=\"utf-8\">\n<!--ergo-theme-->\n<p id=\"h\">안녕</p>";

    /// 팩 폴더 하나(app/books/books.json + physbook/hertz.html + reading/story.html) — 돌려주는 값 = (뿌리, files 행)
    fn pack(name: &str) -> (PathBuf, BTreeMap<String, (u64, String)>) {
        let d = std::env::temp_dir().join(format!("ergo-book-serve-{name}-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("app/books/physbook")).unwrap();
        fs::create_dir_all(d.join("app/books/reading")).unwrap();
        let mut rows = BTreeMap::new();
        let mut put = |rel: &str, bytes: &[u8]| {
            fs::write(d.join(rel), bytes).unwrap();
            rows.insert(rel.to_string(), (bytes.len() as u64, sha256_hex(bytes)));
        };
        put("app/books/physbook/hertz.html", PAGE.as_bytes());
        let story = "<!doctype html><!--ergo-theme--><p>읽을거리</p>";
        put("app/books/reading/story.html", story.as_bytes());
        put("app/books/physbook/hertz.cite.json", b"{}");
        let index = json!({"v": 1, "books": [
            {"id": "physbook", "title": "물리역학", "kind": "book", "chapters": [
                {"id": "hertz", "title": "① 헤르츠 접촉", "file": "physbook/hertz.html", "cite": "physbook/hertz.cite.json", "sha256": sha256_hex(PAGE.as_bytes()), "theme": "follow"}]},
            {"id": "reading", "title": "읽을거리", "kind": "reading", "chapters": [
                {"id": "story", "title": "이야기", "file": "reading/story.html", "sha256": sha256_hex(story.as_bytes()), "theme": "fixed", "bg": "#101820"}]}]});
        put("app/books/books.json", index.to_string().as_bytes());
        (d, rows)
    }

    fn index_of(root: &Path, rows: &BTreeMap<String, (u64, String)>) -> BookIndex {
        BookIndex { packs: vec![read_pack_books("BOOK", "v1", root, rows).unwrap().unwrap()], problems: vec![], screens: vec![] }
    }

    fn header<'a>(r: &'a Reply, k: &str) -> Option<&'a str> {
        r.headers.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str())
    }
    fn text(r: &Reply) -> String {
        String::from_utf8_lossy(&r.body).into_owned()
    }

    #[test]
    fn serves_a_listed_chapter_with_own_csp_and_the_theme_block() {
        let (root, rows) = pack("serve");
        let idx = index_of(&root, &rows);
        let r = respond(&idx, "/BOOK/physbook/hertz.html", "d=1&t=light&a=%23ff8f2e", S);
        assert_eq!(r.status, 200);
        let body = text(&r);
        assert!(body.contains("<p id=\"h\">안녕</p>") && !body.contains("<!--ergo-theme-->"), "{body}");
        assert!(body.contains("<meta name=\"color-scheme\" content=\"light\">") && body.contains("--background:#f6f7f9;") && body.contains("--chart-2:#ff8f2e;"), "{body}");
        assert_eq!(header(&r, "Content-Type"), Some("text/html; charset=utf-8"));
        let csp = header(&r, "Content-Security-Policy").unwrap();
        assert!(csp.contains("default-src 'none'") && csp.contains("style-src 'unsafe-inline' ergobook:") && csp.contains("script-src 'none'") && csp.ends_with("sandbox"), "{csp}");
        assert!(!csp.contains("connect-src") && !csp.contains("http:") && !csp.contains("https:") && !csp.contains('*') && !csp.contains("unsafe-eval"), "{csp}");
        // 테마 기본은 dark, 모르는 값도 dark
        assert!(text(&respond(&idx, "/BOOK/physbook/hertz.html", "d=1", S)).contains("content=\"dark\""));
        assert!(text(&respond(&idx, "/BOOK/physbook/hertz.html", "d=1&t=neon", S)).contains("--background:#0c0d11;"));
        // 틀린 대표색은 무시
        assert!(text(&respond(&idx, "/BOOK/physbook/hertz.html", "d=1&a=%3Cscript%3E", S)).contains("--chart-2:#ff8f2e;"));
    }

    #[test]
    fn scripts_only_with_the_flag_and_fixed_chapters_get_no_theme() {
        let (root, rows) = pack("flags");
        let idx = index_of(&root, &rows);
        let on = respond(&idx, "/BOOK/physbook/hertz.html", "d=1&s=1", S);
        let csp = header(&on, "Content-Security-Policy").unwrap();
        assert!(csp.contains("script-src 'unsafe-inline'") && csp.ends_with("sandbox allow-scripts") && !csp.contains("unsafe-eval"), "{csp}");
        let fixed = respond(&idx, "/BOOK/reading/story.html", "d=1&t=light", S);
        assert_eq!(fixed.status, 200);
        assert_eq!(text(&fixed), "<!doctype html><p>읽을거리</p>"); // 표식만 지워진다
    }

    #[test]
    fn documents_need_the_marker_and_only_listed_chapters_are_served() {
        let (root, rows) = pack("marker");
        let idx = index_of(&root, &rows);
        let r = respond(&idx, "/BOOK/physbook/hertz.html", "", S);
        assert_eq!(r.status, 403);
        assert!(!text(&r).contains("안녕"));
        // 색인에 없는 파일·장·책·팩, 목록에 없는 확장자
        for p in ["/BOOK/physbook/hertz.cite.json", "/BOOK/physbook/books.json", "/BOOK/physbook/없음.html", "/BOOK/nobook/hertz.html", "/OTHER/physbook/hertz.html", "/BOOK/physbook/hertz.htm", "/BOOK/physbook/hertz.html/x"] {
            assert_ne!(respond(&idx, p, "d=1", S).status, 200, "{p}");
        }
    }

    #[test]
    fn refuses_traversal_hidden_and_odd_paths() {
        let (root, rows) = pack("odd");
        let idx = index_of(&root, &rows);
        for p in ["/BOOK/physbook/../physbook/hertz.html", "/BOOK/physbook/%2e%2e/physbook/hertz.html", "/BOOK/physbook/..%2fphysbook%2fhertz.html", "/%2e%2e/physbook/hertz.html", "//physbook/hertz.html",
                  "/BOOK/physbook/%2Ehertz.html", "/BOOK/physbook/hertz.html%00", "/BOOK/physbook/her%5Ctz.html", "/BOOK/physbook/hertz.html:x", "/BOOK/physbook", "/BOOK", "/", "", "/BOOK/physbook/%zz.html"] {
            assert_ne!(respond(&idx, p, "d=1", S).status, 200, "{p}");
        }
    }

    #[test]
    fn a_changed_file_gets_only_the_notice_never_the_bytes() {
        let (root, rows) = pack("changed");
        let idx = index_of(&root, &rows);
        let mut tampered = PAGE.replace("안녕", "해킹").into_bytes();
        assert_eq!(tampered.len(), PAGE.len()); // 같은 글자 수의 바꿈(한글 둘 → 한글 둘)이라 크기가 같아도 sha256 이 잡는다
        fs::write(root.join("app/books/physbook/hertz.html"), &tampered).unwrap();
        let r = respond(&idx, "/BOOK/physbook/hertz.html", "d=1&s=1", S);
        assert_eq!(r.status, 409);
        assert!(text(&r).contains("팩 파일이 바뀌었어요") && !text(&r).contains("해킹"), "{}", text(&r));
        tampered.push(b'x'); // 크기가 달라져도 마찬가지
        fs::write(root.join("app/books/physbook/hertz.html"), &tampered).unwrap();
        assert_eq!(respond(&idx, "/BOOK/physbook/hertz.html", "d=1", S).status, 409);
        fs::remove_file(root.join("app/books/physbook/hertz.html")).unwrap();
        assert_eq!(respond(&idx, "/BOOK/physbook/hertz.html", "d=1", S).status, 404);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_pack_is_refused() {
        let (root, rows) = pack("link");
        let idx = index_of(&root, &rows);
        let out = std::env::temp_dir().join(format!("ergo-book-serve-outside-{}.html", std::process::id()));
        fs::write(&out, PAGE).unwrap();
        fs::remove_file(root.join("app/books/physbook/hertz.html")).unwrap();
        std::os::unix::fs::symlink(&out, root.join("app/books/physbook/hertz.html")).unwrap();
        assert_ne!(respond(&idx, "/BOOK/physbook/hertz.html", "d=1", S).status, 200);
    }

    #[test]
    fn non_utf8_is_left_to_meta_and_big_files_are_refused() {
        let (root, rows) = pack("big");
        let idx = index_of(&root, &rows);
        const { assert!(MAX_BOOK_BYTES >= 2 * 1024 * 1024) }; // 그로킹 1.25 MB 가 들어간다
        assert_eq!(read_verified(&root, "app/books/physbook/hertz.html", PAGE.len() as u64, &sha256_hex(PAGE.as_bytes()), 4), Err(ReadErr::TooBig));
        let mut bad = PAGE.as_bytes().to_vec();
        bad.extend_from_slice(&[0xb0, 0xa1]);
        let sha = sha256_hex(&bad);
        fs::write(root.join("app/books/physbook/hertz.html"), &bad).unwrap();
        let mut rows2 = rows.clone();
        rows2.insert("app/books/physbook/hertz.html".into(), (bad.len() as u64, sha));
        let mut idx2 = idx.clone();
        idx2.packs[0].books[0].chapters[0].sha256 = rows2["app/books/physbook/hertz.html"].1.clone();
        idx2.packs[0].books[0].chapters[0].bytes = bad.len() as u64;
        assert_eq!(header(&respond(&idx2, "/BOOK/physbook/hertz.html", "d=1", S), "Content-Type"), Some("text/html"));
    }

    #[test]
    fn index_reading_checks_every_signed_row() {
        let (root, rows) = pack("index");
        let ok = read_pack_books("BOOK", "v1", &root, &rows).unwrap().unwrap();
        assert_eq!(ok.books.len(), 2);
        let hertz = &ok.books[0].chapters[0];
        assert_eq!((hertz.file.as_str(), hertz.cite.as_deref(), hertz.bg.as_deref()), ("app/books/physbook/hertz.html", Some("app/books/physbook/hertz.cite.json"), None));
        assert_eq!(ok.books[1].chapters[0].bg.as_deref(), Some("#101820"));
        // 교재 없는 팩
        let mut none = rows.clone();
        none.remove(INDEX_ROW);
        assert!(read_pack_books("BOOK", "v1", &root, &none).unwrap().is_none());
        // 색인 자신이 files 행과 다르면 읽지 않는다
        let mut tampered = rows.clone();
        tampered.get_mut(INDEX_ROW).unwrap().1 = "0".repeat(64);
        assert!(read_pack_books("BOOK", "v1", &root, &tampered).unwrap_err().contains("Changed"));
        // 장 파일이 files 행에 없거나, 색인의 sha256 이 행과 다르면 그 팩의 교재는 내주지 않는다
        let mut missing = rows.clone();
        missing.remove("app/books/physbook/hertz.html");
        assert!(read_pack_books("BOOK", "v1", &root, &missing).unwrap_err().contains("files 행에 없음"));
        // 색인 내용을 바꿔 다시 서명한 것처럼 행도 맞춰 둔 경우(sha256·bytes)에도 모양 규칙은 지킨다
        let write_index = |v: Value| {
            let b = v.to_string().into_bytes();
            fs::write(root.join(INDEX_ROW), &b).unwrap();
            let mut r = rows.clone();
            r.insert(INDEX_ROW.into(), (b.len() as u64, sha256_hex(&b)));
            r
        };
        let chapter = |c: Value| json!({"v": 1, "books": [{"id": "physbook", "title": "물리", "chapters": [c]}]});
        let base = json!({"id": "hertz", "title": "t", "file": "physbook/hertz.html", "sha256": rows["app/books/physbook/hertz.html"].1});
        let with = |k: &str, v: Value| {
            let mut c = base.clone();
            c[k] = v;
            chapter(c)
        };
        for (what, doc) in [
            ("sha256 불일치", with("sha256", json!("0".repeat(64)))),
            ("대문자 id", with("id", json!("Hertz"))),
            ("..", with("file", json!("../x.html"))),
            ("절대", with("file", json!("/etc/passwd.html"))),
            ("html 아님", with("file", json!("physbook/hertz.cite.json"))),
            ("역슬래시", with("file", json!("physbook\\hertz.html"))),
            ("fixed 인데 bg 없음", with("theme", json!("fixed"))),
            ("모르는 theme", with("theme", json!("dark"))),
            ("cite 가 행에 없음", with("cite", json!("physbook/none.cite.json"))),
            ("빈 책 목록", json!({"v": 1, "books": []})),
            ("v 가 2", json!({"v": 2, "books": []})),
        ] {
            let r = write_index(doc);
            assert!(read_pack_books("BOOK", "v1", &root, &r).is_err(), "{what}");
        }
        let dup = json!({"v": 1, "books": [{"id": "physbook", "title": "물리", "chapters": [base.clone(), base.clone()]}]});
        assert!(read_pack_books("BOOK", "v1", &root, &write_index(dup)).unwrap_err().contains("겹침"));
    }

    #[test]
    fn index_json_hides_paths_and_carries_the_theme_table() {
        let (root, rows) = pack("json");
        let j = index_of(&root, &rows).to_json();
        assert_eq!(j["scheme"], SCHEME);
        let text = j.to_string();
        assert!(!text.contains("app/books") && !text.contains(root.to_str().unwrap()), "{text}");
        assert_eq!(j["packs"][0]["books"][1]["chapters"][0]["theme"], "fixed");
        assert_eq!(j["packs"][0]["books"][0]["chapters"][0]["cite"], true);
        for t in ["dark", "light"] {
            let table = j["themes"][t].as_object().unwrap();
            assert_eq!(table.keys().map(String::as_str).collect::<Vec<_>>().len(), 12);
            assert!(THEME_NAMES.iter().all(|n| table.contains_key(*n)), "{t}");
        }
    }

    #[test]
    fn theme_values_cannot_break_out_of_the_style_block() {
        for t in ["dark", "light"] {
            for (k, v) in theme_vars(t, Some("#ABCDEF")) {
                assert!(THEME_NAMES.contains(&k));
                assert!(!v.contains(['<', '>', '{', '}', ';', '\n', '\\']), "{k}={v}");
            }
        }
        assert_eq!(theme_vars("dark", Some("#ABCDEF"))[6].1, "#abcdef");
        assert_eq!(theme_vars("dark", Some("red"))[6].1, "#ff8f2e");
        // 밝은 바탕·카드가 순백이 아니다(틀 안 순백 화소 검사)
        let light = theme_vars("light", None);
        assert!(light[0].1 != "#ffffff" && light[2].1 != "#ffffff");
    }

    #[test]
    fn decode_rules() {
        assert_eq!(percent_decode("a%20b").as_deref(), Some("a b"));
        assert_eq!(percent_decode("%ED%95%9C").as_deref(), Some("한"));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%e"), None);
        assert_eq!(percent_decode("%ff"), None); // UTF-8 아님
    }

    /// 제목 상한은 글자 수 200(묶음기와 같다) — 바이트로 세면 한글 67자만 되어도 거절돼 묶음기를 통과한 팩이 패드에서 빠진다
    #[test]
    fn a_title_limit_counts_characters_like_the_bundler() {
        let (root, mut rows) = pack("title");
        let mut set = |title: String| {
            let mut v: Value = serde_json::from_slice(&fs::read(root.join("app/books/books.json")).unwrap()).unwrap();
            v["books"][0]["title"] = json!(title);
            let bytes = v.to_string().into_bytes();
            fs::write(root.join("app/books/books.json"), &bytes).unwrap();
            rows.insert("app/books/books.json".into(), (bytes.len() as u64, sha256_hex(&bytes)));
            read_pack_books("BOOK", "v1", &root, &rows)
        };
        assert!(set("가".repeat(200)).is_ok(), "한글 200자(600바이트)는 받는다");
        assert!(set("가".repeat(201)).is_err());
        assert!(set(String::new()).is_err());
    }
}
