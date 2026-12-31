//! 메모판의 노트 카드(사용자 2026-12-30 "노트를 메모에 카드로 불러오거나") — 허브 탭에 노트 목록과 카드에 보일 앞부분을 **읽어 주기만** 한다. 노트에는 아무것도 쓰지 않는다.
//! - 카드는 볼트 기준 경로를 기억한다(허브 `todo_notes` 의 칸 `note`). 노트 탭이 옮기거나 이름을 바꾸면 [`ergo_note_moved`] 로 알려 그 자리에서 따라간다.
//! - 디자이너 밖(탐색기·다른 PC)에서 옮긴 노트는 카드가 기억한 글 지문(`print`)과 같은 글이 볼트에 하나뿐일 때만 스스로 잇는다. 이름만 같은 노트는 다른 글일 수 있어 잇지 않는다 — 사용자가 카드 메뉴에서 고른다.
use crate::{
    embed::fnv64,
    embed_src::{day, read_note_at, walk_notes},
    links::{self, Link},
    vault::Vault,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// 카드에 보이는 앞부분 — 줄 수·글자 수(카드를 크게 늘려도 넉넉한 만큼)
const PREVIEW_LINES: usize = 60;
const PREVIEW_CHARS: usize = 2000;
/// 한 번에 묻는 카드 수·옮김 수 상한
const CARDS_MAX: usize = 300;
const MOVES_MAX: usize = 20_000;
/// 이보다 짧은 글은 지문이 같아도 같은 노트라고 보지 않는다(빈 노트·한 낱말 노트끼리 겹친다)
const PRINT_MIN_CHARS: usize = 20;

#[derive(serde::Deserialize, Debug, Clone, Default)]
pub struct CardRef {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub vault: String,
    #[serde(default)]
    pub print: String,
    /// 앞서 받은 답의 `stamp` — 파일이 그대로면 글을 다시 읽지 않고 `same` 으로 답한다
    #[serde(default)]
    pub stamp: String,
}

/// 볼트 기준 경로가 안전한 노트 경로인가(`..`·드라이브·`.md` 아님을 거른다 — 링크 글자 규칙을 그대로 쓴다)
fn safe_path(path: &str) -> Option<String> {
    let uri = Link::Note { path: path.into(), heading: None, vault: None }.to_uri();
    match links::parse(&uri) {
        Ok(Link::Note { path: p, .. }) if p.to_lowercase().ends_with(".md") && !p.split('/').any(|s| s.starts_with('.')) => Some(path.to_string()),
        _ => None,
    }
}

fn stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.get(..name.len().saturating_sub(3)).unwrap_or(name)
}
fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// 카드 본문에 두는 링크 한 줄 `[제목](ergo://note/…?vault=…)` — 노트 카드를 모르는 옛 판도 눌러 갈 수 있다
pub fn link_line(path: &str, vault: &str) -> String {
    let name: String = stem(path).chars().flat_map(|c| if matches!(c, '[' | ']' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
    let vault = (!vault.is_empty()).then(|| vault.to_string());
    format!("[{name}]({})", Link::Note { path: path.into(), heading: None, vault }.to_uri())
}

pub fn print_of(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() < PRINT_MIN_CHARS {
        return String::new();
    }
    format!("{:016x}", fnv64(&[t.replace("\r\n", "\n").as_bytes()]))
}

/// 노트 글의 앞부분을 카드에서 읽을 꼴로: 제목과 같은 첫 머리글·그림을 빼고 `[[경로|이름]]` 은 이름만 남긴다
pub fn preview(text: &str, title: &str) -> String {
    let mut out = String::new();
    let mut seen = false;
    for line in text.lines() {
        let t = line.trim();
        if !seen && (t.is_empty() || t.trim_start_matches('#').trim() == title && t.starts_with('#')) {
            continue;
        }
        let shown = wiki_names(line);
        if shown.trim().is_empty() && !t.is_empty() {
            continue; // 그림만 있던 줄
        }
        seen = true;
        out.push_str(shown.trim_end());
        out.push('\n');
        if out.lines().count() >= PREVIEW_LINES || out.chars().count() >= PREVIEW_CHARS {
            break;
        }
    }
    out.trim_end().chars().take(PREVIEW_CHARS).collect()
}

fn wiki_names(line: &str) -> String {
    let (mut out, mut rest) = (String::new(), line);
    while let Some(i) = rest.find("[[") {
        let Some(len) = rest[i + 2..].find("]]") else { break };
        let image = rest[..i].ends_with('!');
        out.push_str(&rest[..i - usize::from(image)]);
        if !image {
            let inner = &rest[i + 2..i + 2 + len];
            let (target, alias) = inner.split_once('|').map_or((inner, None), |(t, a)| (t, Some(a)));
            out.push_str(alias.unwrap_or_else(|| target.rsplit('/').next().unwrap_or(target)));
        }
        rest = &rest[i + 4 + len..];
    }
    out + rest
}

fn stamp_of(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok().filter(std::fs::Metadata::is_file)?;
    let ns = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(format!("{ns:x}-{:x}", m.len()))
}

/// 지문이 같은 노트가 볼트에 하나뿐이면 그 경로
fn find_print(root: &Path, print: &str) -> Option<String> {
    let mut hit = None;
    for (id, ..) in walk_notes(root).0 {
        if read_note_at(&root.join(&id)).is_some_and(|(t, _)| print_of(&t) == print) && hit.replace(id).is_some() {
            return None;
        }
    }
    hit
}

/// 카드 하나의 지금 모습. `state`: ok · same(파일 그대로) · moved(옮겨진 자리를 찾음 — `path`·`body` 가 새 값) · missing · other(다른 볼트의 노트)
pub fn card(root: &Path, vault: &str, c: &CardRef, seek: bool) -> Value {
    let read = |path: &str, state: &str| -> Option<Value> {
        let file = root.join(safe_path(path)?);
        let stamp = stamp_of(&file)?;
        if state == "ok" && stamp == c.stamp {
            return Some(json!({"id": c.id, "state": "same"}));
        }
        let (text, _) = read_note_at(&file)?;
        Some(json!({"id": c.id, "state": state, "path": path, "vault": vault, "title": stem(path), "folder": folder(path), "text": preview(&text, stem(path)), "print": print_of(&text), "stamp": stamp, "body": link_line(path, vault)}))
    };
    let here = c.vault.is_empty() || c.vault == vault;
    // 다른 이름의 볼트라도 그 경로에 같은 글이 있으면 볼트 폴더 이름만 바뀐 것이다
    let same_text = || !c.print.is_empty() && read_note_at(&root.join(&c.path)).is_some_and(|(t, _)| print_of(&t) == c.print);
    let found = (here || safe_path(&c.path).is_some() && same_text()).then(|| read(&c.path, "ok")).flatten();
    found
        .or_else(|| (seek && !c.print.is_empty()).then(|| find_print(root, &c.print)).flatten().and_then(|p| read(&p, "moved")))
        .unwrap_or_else(|| json!({"id": c.id, "state": if here { "missing" } else { "other" }, "title": stem(&c.path), "folder": folder(&c.path)}))
}

/// 고르기 목록 — 이름·경로에 `q` 의 낱말이 모두 든 노트. 이름이 그 낱말로 시작하는 것 먼저, 그다음 최근에 고친 것 먼저
pub fn list(root: &Path, vault: &str, q: &str, limit: usize) -> Vec<Value> {
    let q = q.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut hits: Vec<(bool, i64, String)> = walk_notes(root)
        .0
        .into_iter()
        .filter(|(id, ..)| words.iter().all(|w| id.to_lowercase().contains(w)))
        .map(|(id, _, when)| (!(words.first().is_some_and(|w| stem(&id).to_lowercase().starts_with(w))), when, id))
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    hits.into_iter().take(limit).map(|(_, when, id)| json!({"path": id, "title": stem(&id), "folder": folder(&id), "vault": vault, "when": day(when), "body": link_line(&id, vault)})).collect()
}

fn vault_of(app: &AppHandle) -> Result<(PathBuf, String), String> {
    app.try_state::<Vault>().and_then(|v| v.search_root()).ok_or_else(|| "노트 볼트를 먼저 정해 주세요(노트 탭 또는 설정 탭)".to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("노트를 읽지 못했어요: {e}"))
}

/// [노트 불러오기] 목록(허브 탭만)
#[tauri::command]
pub async fn ergo_note_list(app: AppHandle, q: String, limit: Option<usize>) -> Result<Value, String> {
    let (root, vault) = vault_of(&app)?;
    blocking(move || json!({"vault": vault, "items": list(&root, &vault, &q, limit.unwrap_or(30).clamp(1, 100))})).await
}

/// 메모판에 놓인 노트 카드들의 지금 모습(허브 탭만). `seek` 이면 없어진 노트를 글 지문으로 찾아 본다(볼트를 한 번 훑는다)
#[tauri::command]
pub async fn ergo_note_cards(app: AppHandle, cards: Vec<CardRef>, seek: Option<bool>) -> Result<Value, String> {
    let (root, vault) = vault_of(&app)?;
    blocking(move || json!({"cards": cards.iter().take(CARDS_MAX).map(|c| card(&root, &vault, c, seek.unwrap_or(false))).collect::<Vec<_>>()})).await
}

/// 노트 탭이 노트를 옮기거나 이름을 바꿨다고 알린다(노트 탭만) — 그 노트를 가리키는 메모판 카드의 경로를 고친다. 고친 카드 수
#[tauri::command]
pub async fn ergo_note_moved(app: AppHandle, moves: Vec<(String, String)>) -> Result<usize, String> {
    let (_, vault) = vault_of(&app)?;
    let moves: Vec<(String, String, String)> = moves.into_iter().take(MOVES_MAX).filter(|(a, b)| safe_path(a).is_some() && safe_path(b).is_some()).map(|(a, b)| { let line = link_line(&b, &vault); (a, b, line) }).collect();
    if moves.is_empty() {
        return Ok(0);
    }
    blocking(move || ergo_hub_plugin::link::notes_moved(&vault, &moves)).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "시편 세 개를 준비하고 게이지 영점을 확인한 뒤 기록표를 뽑는다";
    fn vault() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (p, s) in [("업무/시험.md", format!("---\ntags: [시험]\n---\n# 시험\n\n{LONG}\n![[그림.png]]\n[[업무/목록|공구 목록]]·[[가/나]]\n")), ("업무/시험 기록.md", "짧음".into()), (".trash/버림.md", LONG.into())] {
            let f = t.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        t
    }
    fn at(path: &str) -> CardRef {
        CardRef { id: "n".into(), path: path.into(), vault: "V".into(), ..CardRef::default() }
    }

    #[test]
    fn card_shows_the_top_of_the_note_and_follows_edits() {
        let t = vault();
        let a = card(t.path(), "V", &at("업무/시험.md"), false);
        assert_eq!((a["state"].as_str(), a["title"].as_str(), a["folder"].as_str()), (Some("ok"), Some("시험"), Some("업무")));
        assert_eq!(a["text"], format!("{LONG}\n공구 목록·나")); // 앞머리·제목과 같은 머리글·그림은 빠진다
        let seen = CardRef { stamp: a["stamp"].as_str().unwrap().into(), ..at("업무/시험.md") };
        assert_eq!(card(t.path(), "V", &seen, false)["state"], "same");
        std::fs::write(t.path().join("업무/시험.md"), "고친 글").unwrap();
        assert_eq!(card(t.path(), "V", &seen, false)["text"], "고친 글");
    }

    #[test]
    fn a_note_moved_outside_is_found_by_its_text_only_when_it_is_the_only_one() {
        let t = vault();
        let print = card(t.path(), "V", &at("업무/시험.md"), false)["print"].as_str().unwrap().to_string();
        let c = CardRef { print, ..at("업무/시험.md") };
        std::fs::create_dir_all(t.path().join("새")).unwrap();
        std::fs::rename(t.path().join("업무/시험.md"), t.path().join("새/딴 이름.md")).unwrap();
        assert_eq!(card(t.path(), "V", &c, false)["state"], "missing"); // 훑으라고 할 때만 훑는다
        let m = card(t.path(), "V", &c, true);
        assert_eq!((m["state"].as_str(), m["path"].as_str()), (Some("moved"), Some("새/딴 이름.md")));
        assert!(m["body"].as_str().unwrap().starts_with("[딴 이름](ergo://note/"));
        std::fs::copy(t.path().join("새/딴 이름.md"), t.path().join("사본.md")).unwrap();
        assert_eq!(card(t.path(), "V", &c, true)["state"], "missing"); // 둘이면 어느 쪽인지 모른다
        assert_eq!(card(t.path(), "V", &CardRef { print: String::new(), ..c }, true)["state"], "missing");
    }

    #[test]
    fn paths_outside_the_vault_hidden_folders_and_other_vaults_are_refused() {
        let t = vault();
        for p in ["../밖.md", "C:/x.md", ".trash/버림.md", "업무/그림.png", "", "/a.md"] {
            assert_eq!(card(t.path(), "V", &at(p), false)["state"], "missing", "{p}");
        }
        let other = CardRef { vault: "딴 볼트".into(), ..at("업무/시험.md") };
        assert_eq!(card(t.path(), "V", &other, false)["state"], "other");
        let renamed = CardRef { print: print_of(&read_note_at(&t.path().join("업무/시험.md")).unwrap().0), ..other };
        assert_eq!(card(t.path(), "V", &renamed, false)["state"], "ok"); // 볼트 폴더 이름만 바뀐 경우
    }

    #[test]
    fn list_puts_names_that_start_with_the_query_first_and_skips_the_trash() {
        let t = vault();
        let names = |q: &str| list(t.path(), "V", q, 10).iter().map(|v| v["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names("업무 기록"), ["시험 기록"]);
        assert_eq!(names("버림"), Vec::<String>::new());
        assert_eq!(names("").len(), 2);
        assert_eq!(links::parse(link_line("가/[나].md", "V").rsplit_once("](").unwrap().1.trim_end_matches(')')), Ok(Link::Note { path: "가/[나].md".into(), heading: None, vault: Some("V".into()) }));
    }
}
