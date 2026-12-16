//! 한 곳에서 찾기의 허브 몫(R0726 연동 3단계, ErgoDesigner `docs/연동.md` §4): 할 일·메모·회의·일정(`deleted` 제외)의 제목과 본문에서 찾는다.
//! 파일이 수백 개 수준이라 색인 없이 매번 읽는다. 도면 검색 색인(`drawing_index`, 사내 자료)은 넣지 않는다.
//! 결과 한 줄 = `{kind, id, title, snippet, when, done?}` — 링크 글자(`ergo://hub/<kind>/<id>`)는 껍데기가 만든다(링크 글자 규칙이 한 곳이게).

use serde_json::{json, Value};

use super::board::{default_board, is_done};
use super::schedule::{meeting_title, py_str, ItemKind, ItemStore};
use super::store::Store;
use super::{is_true, s_of, Obj};

/// 결과 상한(호출자가 더 크게 줘도 이 값에서 자른다)
pub const MAX_HITS: usize = 200;
/// 질문 글자 수 상한 · 낱말 수 상한(긴 글을 붙여 넣어도 일이 커지지 않게)
const MAX_QUERY_CHARS: usize = 200;
const MAX_TERMS: usize = 8;
/// 줄 한 칸에 보일 글자 수 상한(앞뒤 합)
const SNIPPET_CHARS: usize = 90;
/// 결과 제목 글자 수 상한 — 공급자가 자른다(결함 찾기 1회차 4). [AI 제안] 200자(질문 상한과 같은 값)
const MAX_TITLE_CHARS: usize = 200;

/// 글자 하나씩 소문자로(첫 글자만) — 'İ' 처럼 소문자가 두 글자로 늘어나는 글자가 있어도 위치가 어긋나지 않게(요청함 `find.rs` 와 같은 방식, 결함 찾기 1회차 9)
fn lower(s: &str) -> String {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// `max` 글자를 넘으면 앞 `max` 글자 + `…`
fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some((i, _)) => format!("{}…", &s[..i]),
    }
}

/// 질문을 소문자 낱말들로 나눈다(공백 기준, 모두 들어 있어야 맞는다). 비면 빈 목록.
pub fn terms(query: &str) -> Vec<String> {
    lower(&query.chars().take(MAX_QUERY_CHARS).collect::<String>()).split_whitespace().take(MAX_TERMS).map(str::to_owned).collect()
}

/// 본문에서 첫 낱말이 나온 줄을 앞뒤로 잘라 한 줄로. 낱말이 본문에 없으면 본문 첫 글줄.
fn snippet(body: &str, terms: &[String]) -> String {
    let lines: Vec<&str> = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let hit = lines.iter().find_map(|l| {
        let low: Vec<char> = lower(l).chars().collect(); // 글자 수가 원문과 같아 위치가 어긋나지 않는다
        terms.iter().filter_map(|t| find_chars(&low, &t.chars().collect::<Vec<_>>())).min().map(|at| (*l, at))
    });
    let Some((line, at)) = hit.or_else(|| lines.first().map(|l| (*l, 0))) else { return String::new() };
    let chars: Vec<char> = line.chars().collect();
    let start = at.saturating_sub(SNIPPET_CHARS / 3).min(chars.len());
    let end = (start + SNIPPET_CHARS).min(chars.len());
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

fn find_chars(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// 찾을 수 있는 항목 하나(지운 것 제외) — 글자 찾기와 뜻으로 찾기(ErgoDesigner `embed.rs`, R0740)가 같은 목록을 쓴다
pub struct Cand {
    pub kind: &'static str,
    pub id: String,
    pub title: String,
    pub body: String,
    pub when: String,
    pub done: Option<bool>,
}

/// `terms` 가 모두 들어 있는 후보인가와 점수(제목에 든 낱말 수 × 2 + 본문에 든 낱말 수)
fn score(c: &Cand, terms: &[String]) -> Option<usize> {
    let (title, body) = (lower(&c.title), lower(&c.body));
    let mut s = 0;
    for t in terms {
        let (in_t, in_b) = (title.contains(t.as_str()), body.contains(t.as_str()));
        if !in_t && !in_b {
            return None;
        }
        s += if in_t { 2 } else { 0 } + usize::from(in_b);
    }
    Some(s)
}

fn day(s: &str) -> String {
    s.get(..10).unwrap_or(s).to_string()
}

/// 할 일·메모·회의·일정 가운데 지우지 않은 것 모두(id 가 올바른 것만 — 검사는 부르는 쪽 [`search`]·[`items`]가 한다)
fn candidates(store: &Store) -> Vec<Cand> {
    let mut out = vec![];
    let board = store.load_board(false).map(|b| b.0).unwrap_or_else(|_| default_board());
    for t in store.load_tasks(None).0.iter().filter(|t| !is_true(t, "deleted")) {
        let when = [s_of(t, "updated"), s_of(t, "due"), s_of(t, "created")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
        out.push(Cand { kind: "task", id: s_of(t, "id").into(), title: s_of(t, "title").into(), body: s_of(t, "note").into(), when: day(when), done: Some(is_done(t, &board)) });
    }
    for m in ItemStore::new(ItemKind::Note, &store.data_dir).load_all().0.iter().filter(|m| !is_true(m, "deleted")) {
        let when = [s_of(m, "updated"), s_of(m, "created")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
        out.push(Cand { kind: "memo", id: s_of(m, "id").into(), title: s_of(m, "title").into(), body: s_of(m, "body").into(), when: day(when), done: None });
    }
    for m in ItemStore::new(ItemKind::Meet, &store.data_dir).load_all().0.iter().filter(|m| !is_true(m, "deleted")) {
        let mut body = vec![py_str(m.get("attendees"))];
        if let Some(lines) = m.get("lines").and_then(Value::as_array) {
            body.extend(lines.iter().filter_map(Value::as_object).map(|ln: &Obj| format!("{} {}", py_str(ln.get("text")), py_str(ln.get("owner")))));
        }
        out.push(Cand { kind: "meeting", id: s_of(m, "id").into(), title: meeting_title(m), body: body.join("\n"), when: day(s_of(m, "date")), done: None });
    }
    for s in ItemStore::new(ItemKind::Sched, &store.data_dir).load_all().0.iter().filter(|s| !is_true(s, "deleted")) {
        let body = format!("{}\n{}", py_str(s.get("person")), s_of(s, "note"));
        out.push(Cand { kind: "schedule", id: s_of(s, "id").into(), title: s_of(s, "title").into(), body, when: day(s_of(s, "start")), done: None });
    }
    out
}

/// 지우지 않은 항목 모두(id 가 올바른 것만) — 뜻으로 찾기의 글감. 도면 색인(사내 자료)은 들어 있지 않다.
pub fn items(store: &Store) -> Vec<Cand> {
    candidates(store).into_iter().filter(|c| super::schedule::valid_id(&c.id)).collect()
}

/// 허브 자료에서 `query`(공백으로 나눈 낱말이 모두 든 것)를 찾는다. 점수 높은 순, 같으면 날짜 늦은 순. 질문이 비면 빈 목록.
pub fn search(store: &Store, query: &str, limit: usize) -> Vec<Value> {
    let terms = terms(query);
    if terms.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(usize, Cand)> = candidates(store).into_iter().filter(|c| super::schedule::valid_id(&c.id)).filter_map(|c| score(&c, &terms).map(|s| (s, c))).collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.when.cmp(&a.1.when)).then_with(|| a.1.id.cmp(&b.1.id)));
    hits.into_iter()
        .take(limit.min(MAX_HITS))
        .map(|(_, c)| {
            let mut v = json!({"kind": c.kind, "id": c.id, "title": if c.title.trim().is_empty() { "(제목 없음)".to_string() } else { clip(&c.title, MAX_TITLE_CHARS) }, "snippet": snippet(&c.body, &terms), "when": c.when});
            if let Some(d) = c.done {
                v["done"] = json!(d);
            }
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::link::task_new;
    use super::super::rng::Fixed;
    use super::*;
    use crate::tools::todo::tests::{now, tmp};
    use serde_json::json;

    fn put(store: &Store, kind: ItemKind, v: Value) {
        ItemStore::new(kind, &store.data_dir).create(&v).unwrap();
    }

    /// 고정 자료(지어낸 것): 할 일 둘·메모 하나·회의 하나·일정 하나, 지운 것 하나
    fn fixture() -> (tempfile::TempDir, Store) {
        let t = tmp();
        let store = Store::new(t.path());
        task_new(&store, "베어링 발주", "축 베어링 6205 두 개를 발주한다\n납기 확인", &[], now(), &mut Fixed(vec![0xa1], 0)).unwrap();
        task_new(&store, "도면 검토", "베어링 하우징 치수 확인", &[], now(), &mut Fixed(vec![0xa2], 0)).unwrap();
        put(&store, ItemKind::Note, json!({"id": "n-memo1", "title": "축 설계 메모", "body": "축 지름은 25 mm 로 시작\n베어링 수명은 따로 계산", "created": "2026-09-01T09:00:00.000000", "updated": "2026-09-02T09:00:00.000000", "project": ""}));
        put(&store, ItemKind::Meet, json!({"id": "m-meet1", "date": "2026-09-05", "title": "주간 회의", "attendees": "김, 이", "lines": [{"id": "l1", "text": "베어링 납기 지연 논의", "owner": "김"}]}));
        put(&store, ItemKind::Sched, json!({"id": "s-sch1", "person": "이", "title": "출장", "start": "2026-09-08", "end": "2026-09-09", "note": "공장 방문", "kind": "etc"}));
        put(&store, ItemKind::Note, json!({"id": "n-gone", "title": "지운 베어링 메모", "body": "베어링", "deleted": true, "created": "2026-09-01T09:00:00.000000", "updated": "2026-09-01T09:00:00.000000", "project": ""}));
        (t, store)
    }

    #[test]
    fn finds_in_all_four_kinds_ranked_by_title_then_date_and_skips_deleted() {
        let (_t, store) = fixture();
        let hits = search(&store, "베어링", 50);
        let ids: Vec<(&str, &str)> = hits.iter().map(|h| (h["kind"].as_str().unwrap(), h["title"].as_str().unwrap())).collect();
        assert_eq!(ids.len(), 4, "{ids:?}"); // 할 일 둘 + 메모 + 회의, 일정은 글이 없고 지운 메모는 뺀다
        assert_eq!(ids[0], ("task", "베어링 발주"), "제목에 든 것이 먼저");
        assert!(ids.iter().any(|(k, _)| *k == "memo") && ids.iter().any(|(k, _)| *k == "meeting"));
        assert!(!ids.iter().any(|(_, t)| t.contains("지운")), "지운 항목은 안 나온다");
        let memo = hits.iter().find(|h| h["kind"] == "memo").unwrap();
        assert!(memo["snippet"].as_str().unwrap().contains("베어링"), "{memo}");
        assert_eq!(memo["when"], "2026-09-02");
        assert_eq!(hits[0]["done"], false, "할 일에는 완료 여부가 붙는다");
    }

    /// 뜻으로 찾기(R0740)의 글감: 글자 찾기와 같은 범위(지운 것 제외·네 종류)
    #[test]
    fn items_cover_the_same_four_kinds_without_deleted_ones() {
        let (_t, store) = fixture();
        let items = items(&store);
        let kinds: Vec<&str> = items.iter().map(|c| c.kind).collect();
        assert_eq!(items.len(), 5, "할 일 둘·메모 하나·회의 하나·일정 하나(지운 메모 제외): {kinds:?}");
        for k in ["task", "memo", "meeting", "schedule"] {
            assert!(kinds.contains(&k), "{k}");
        }
        assert!(items.iter().all(|c| !c.title.contains("지운")));
        assert!(items.iter().find(|c| c.kind == "memo").unwrap().body.contains("지름"));
    }

    #[test]
    fn every_term_must_be_present_and_case_is_ignored() {
        let (_t, store) = fixture();
        assert_eq!(search(&store, "베어링 납기", 50).len(), 2, "할 일 1(납기 확인) + 회의");
        assert_eq!(search(&store, "베어링 없는낱말", 50).len(), 0);
        assert_eq!(search(&store, "  ", 50).len(), 0);
        assert_eq!(search(&store, "출장", 50)[0]["kind"], "schedule");
        assert_eq!(search(&store, "6205", 50).len(), 1, "본문 숫자");
    }

    #[test]
    fn the_limit_and_the_query_size_are_capped() {
        let (_t, store) = fixture();
        assert_eq!(search(&store, "베어링", 2).len(), 2);
        assert_eq!(search(&store, "베어링", 0).len(), 0);
        let long = "베어링 ".repeat(5000);
        assert!(terms(&long).len() <= MAX_TERMS);
        assert_eq!(search(&store, &long, 50).len(), 4, "긴 질문도 안전하게 같은 낱말로 줄어 찾는다");
    }

    #[test]
    fn snippet_cuts_around_the_hit_and_marks_the_cut() {
        let body = format!("{}표적낱말{}", "앞".repeat(100), "뒤".repeat(100));
        let s = snippet(&body, &["표적낱말".to_string()]);
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("표적낱말"), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2);
        assert_eq!(snippet("", &["x".to_string()]), "");
        assert_eq!(snippet("\n\n둘째 줄\n", &["없음".to_string()]), "둘째 줄", "낱말이 본문에 없으면 첫 글줄");
    }

    /// 소문자로 길이가 늘어나는 글자('İ')가 앞에 있어도 발췌가 안 빈다(결함 찾기 1회차 9)
    #[test]
    fn a_char_whose_lowercase_is_longer_keeps_the_snippet() {
        let body = format!("{} 앞쪽 글자들 뒤에 표적낱말 이 있다", "İ".repeat(80));
        let s = snippet(&body, &["표적낱말".to_string()]);
        assert!(s.contains("표적낱말"), "발췌가 비었다: {s:?}");
        assert_eq!(terms("İSTANBUL"), terms("istanbul"), "대문자 İ 도 같은 낱말로");
    }

    /// 거대한 제목은 공급자가 자른다(결함 찾기 1회차 4) — 쓰는 길은 200자를 넘기지 못하지만 밖에서 고쳐 쓴 할 일 파일은 읽는다
    #[test]
    fn a_giant_title_in_a_hand_edited_task_file_is_clipped() {
        let t = tmp();
        let store = Store::new(t.path());
        let id = task_new(&store, "작은제목", "본문", &[], now(), &mut Fixed(vec![0xb1], 0)).unwrap();
        let f = store.tasks_dir.join(format!("{id}.json"));
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        v["title"] = json!(format!("거대낱말 {}", "가".repeat(500_000)));
        std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap();
        let hits = search(&store, "거대낱말", 10);
        assert_eq!(hits.len(), 1);
        let title = hits[0]["title"].as_str().unwrap();
        assert!(title.chars().count() <= MAX_TITLE_CHARS + 1 && title.ends_with('…'), "{}", title.chars().count());
    }
}
