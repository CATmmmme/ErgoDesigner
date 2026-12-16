//! 폰 한 곳 찾기(R0748 1단계) — 데스크톱 `search.rs` 의 `ergo_search` 와 **같은 답 꼴**을 낸다(찾기 탭 화면 `web/tabs/search.*` 를 그대로 쓰려고).
//! `{providers:[{app,status,message,items:[{uri,app,title,snippet,when,via}],more?}], sense:{status,message,files,indexed,hits}, ms}`.
//! - **글자**: 노트는 볼트 폴더의 `.md` 를 Rust 가 직접 훑고(데스크톱은 노트 화면의 색인에 묻지만 폰은 노트 iframe 이 안 떠 있을 수 있다), 패드는 `ergo_pad_plugin::search::search`,
//!   허브는 `ergo_hub_plugin::link::search` — 데스크톱과 같은 것을 부른다.
//! - **뜻**: 데스크톱과 같은 `embed::Embedder`·글감(`embed_src`)·섞기(`embed::mix`). 모델은 APK 자산에서 올린다(`phone::engine`).
//! shortcut: 노트 글자 찾기는 '모든 낱말이 제목·본문에 든 파일'뿐이다(데스크톱 노트 색인의 "구절"·-빼기·tag:·path: 문법은 안 받는다) — 폰 2단계에서 노트 색인과 맞춘다.
use crate::{
    embed::{self, Via},
    embed_src::{self, HubSource, NoteSource, PadSource},
};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

/// 폰의 한 볼트 이름 — 노트가 앱 전용 폴더 볼트에 붙이는 이름과 같다(`ergo://note/…?vault=` 가 그 볼트를 가리키게)
pub const VAULT_NAME: &str = "이 기기 앱 폴더";

/// 뜻 찾기 모델을 내주는 함수 — 폰은 APK 자산에서 올린 것(`phone::engine`), 시험은 가짜
pub type EngineFn<'a> = &'a (dyn Fn() -> Result<Arc<dyn embed::Encoder>, String> + Sync);

use crate::pad_docs::enc;
fn enc_path(p: &str) -> String {
    p.split('/').map(enc).collect::<Vec<_>>().join("/")
}

/// 찾기 전체 상한 — 데스크톱 공급자 상한(1.5초)보다 넉넉히(폰은 느리고 뜻 쪽이 처음에 모델·색인을 만든다)
const TOTAL: Duration = Duration::from_millis(4000);
/// 미리 만들기(찾기 탭을 열 때) 상한
const WARM: Duration = Duration::from_secs(8);
/// 노트 폴더 훑기 상한
const NOTE_SCAN: Duration = Duration::from_millis(1500);
/// 패드가 처음 '찾을 글'을 만드는 데 쓸 시간
const PAD_BUDGET: Duration = Duration::from_millis(1100);
const MAX_QUERY_CHARS: usize = 200;
const MAX_TERMS: usize = 8;
const TITLE_MAX: usize = 200;
const SNIPPET_MAX: usize = 400;
/// 뜻만 맞은(글자는 안 맞은) 줄을 앱마다 더하는 몫 — 데스크톱과 같은 값
const SENSE_ONLY_MAX: usize = 10;
pub const DEFAULT_LIMIT: usize = 30;
pub const MAX_LIMIT: usize = 100;

fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some((i, _)) => format!("{}…", &s[..i]),
    }
}

fn line(uri: String, app: &str, title: &str, snippet: &str, when: &str, via: Via) -> Value {
    json!({"uri": uri, "app": app, "title": clip(title, TITLE_MAX), "snippet": clip(snippet, SNIPPET_MAX), "when": clip(when, 32), "via": via.as_str()})
}

fn note_uri(id: &str) -> String {
    format!("ergo://note/{}?vault={}", enc_path(id), enc(VAULT_NAME))
}
fn pad_uri(rel: &str, region: Option<&str>) -> String {
    format!("ergo://pad/{}{}", enc_path(rel), region.map_or_else(String::new, |r| format!("#{}", enc(r))))
}
fn hub_uri(kind: &str, id: &str) -> String {
    format!("ergo://hub/{kind}/{}", enc(id))
}

/// 공급자 한 칸의 결과
struct Outcome {
    status: &'static str,
    message: Option<String>,
    items: Vec<Value>,
}
impl Outcome {
    fn ok(items: Vec<Value>) -> Outcome {
        Outcome { status: "ok", message: None, items }
    }
    fn fail(msg: impl Into<String>) -> Outcome {
        Outcome { status: "error", message: Some(msg.into()), items: vec![] }
    }
    fn json(&self, app: &str) -> Value {
        json!({"app": app, "status": self.status, "message": self.message, "items": self.items})
    }
}

/// 질문 → 낱말(소문자, 상한 [`MAX_TERMS`])
fn terms_of(q: &str) -> Vec<String> {
    q.split_whitespace().take(MAX_TERMS).map(str::to_lowercase).collect()
}

// ---- 글자 찾기 ----------------------------------------------------------------------------------

/// 낱말이 처음 나온 자리 둘레의 발췌(글자 단위)
fn excerpt(body: &str, lower: &str, term: &str) -> String {
    let Some(at) = lower.find(term) else { return body.chars().take(100).collect::<String>().replace('\n', " ") };
    let ci = lower[..at].chars().count();
    body.chars().skip(ci.saturating_sub(30)).take(130).collect::<String>().replace('\n', " ")
}

fn note_text(vault: &Path, terms: &[String], limit: usize) -> Outcome {
    if terms.is_empty() {
        return Outcome::ok(vec![]);
    }
    if !vault.is_dir() {
        return Outcome::fail("노트 볼트 폴더를 정하지 않았어요");
    }
    let end = Instant::now() + NOTE_SCAN;
    let (files, limited) = embed_src::walk_notes(vault);
    let mut found: Vec<(usize, i64, Value)> = vec![];
    let mut cut = limited;
    for (id, _, when) in files {
        if Instant::now() > end {
            cut = true;
            break;
        }
        let Some((body, _)) = embed_src::read_note_at(&vault.join(&id)) else { continue };
        let title = Path::new(&id).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (lt, lb) = (title.to_lowercase(), body.to_lowercase());
        if !terms.iter().all(|t| lt.contains(t.as_str()) || lb.contains(t.as_str())) {
            continue;
        }
        let in_title = terms.iter().filter(|t| lt.contains(t.as_str())).count();
        let snippet = excerpt(&body, &lb, terms.iter().find(|t| lb.contains(t.as_str())).map_or("", |t| t.as_str()));
        found.push((in_title, when, line(note_uri(&id), "note", &title, &snippet, &embed_src::day(when), Via::Text)));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let items: Vec<Value> = found.into_iter().take(limit).map(|f| f.2).collect();
    if cut {
        Outcome { status: "partial", message: Some("노트가 많아 일부만 훑었어요".into()), items }
    } else {
        Outcome::ok(items)
    }
}

fn pad_text(pad: &Path, q: &str, limit: usize) -> Outcome {
    if !pad.is_dir() {
        return Outcome::ok(vec![]); // 패드 폴더는 첫 저장 때 생긴다 — 아직 없으면 맞는 것이 없다
    }
    let found = ergo_pad_plugin::search::search(pad, q, limit, PAD_BUDGET);
    let items: Vec<Value> = found.hits.iter().map(|h| line(pad_uri(&h.path, h.region.as_deref()), "pad", &h.title, &h.snippet, &embed_src::day(h.when), Via::Text)).collect();
    if found.complete() {
        Outcome::ok(items)
    } else {
        Outcome { status: "partial", message: Some(format!("처음이라 {}개 중 {}개만 읽었어요 — 다시 찾으면 이어서 읽어요", found.files, found.indexed)), items }
    }
}

fn hub_text(q: &str, limit: usize) -> Outcome {
    match ergo_hub_plugin::link::search(q, limit) {
        Err(e) => Outcome::fail(e),
        Ok(v) => {
            let text = |i: &Value, k: &str| i.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            Outcome::ok(
                v.iter()
                    .filter(|i| matches!(text(i, "kind").as_str(), "task" | "memo" | "meeting" | "schedule"))
                    .map(|i| line(hub_uri(&text(i, "kind"), &text(i, "id")), "hub", &text(i, "title"), &text(i, "snippet"), &text(i, "when"), Via::Text))
                    .collect(),
            )
        }
    }
}

// ---- 뜻 찾기 ------------------------------------------------------------------------------------

static EMBEDDER: OnceLock<embed::Embedder> = OnceLock::new();
fn embedder() -> &'static embed::Embedder {
    EMBEDDER.get_or_init(embed::Embedder::new)
}

#[derive(Default)]
struct Sense {
    status: &'static str,
    message: Option<String>,
    hits: Vec<embed::Hit>,
    files: usize,
    indexed: usize,
}
impl Sense {
    fn off(status: &'static str, msg: impl Into<String>) -> Sense {
        Sense { status, message: Some(msg.into()), ..Sense::default() }
    }
    fn json(&self) -> Value {
        json!({"status": self.status, "message": self.message, "files": self.files, "indexed": self.indexed, "hits": self.hits.len()})
    }
}

fn sources_of(vault: &Path, pad: &Path, left: Duration) -> Vec<Box<dyn embed::Source>> {
    vec![
        Box::new(NoteSource::new(Some(vault.to_path_buf()))),
        Box::new(PadSource::new(pad.is_dir().then(|| pad.to_path_buf()), (left / 3).min(PAD_BUDGET))),
        Box::new(HubSource::new()),
    ]
}

/// 찾기 탭을 열 때 미리 모델을 올리고 뜻 색인을 맞춰 둔다(데스크톱 `search::warm` 의 폰 몫) — 첫 질문이 색인 만드는 시간을 안 기다리게. 못 올려도 조용히 넘어간다(질문 때 까닭을 보인다).
pub fn warm(vault: &Path, pad: &Path, engine: EngineFn) {
    let Ok(enc) = engine() else { return };
    let mut sources = sources_of(vault, pad, WARM);
    embedder().refresh_if_stale(&*enc, &mut sources, WARM);
}

/// `end` 안에서: 모델 올리기(처음 한 번) → 색인 맞추기 → 질문과 가까운 문서 상위 [`embed::POOL`]
fn run_sense(vault: &Path, pad: &Path, q: &str, end: Instant, engine: EngineFn) -> Sense {
    let enc = match engine() {
        Ok(e) => e,
        Err(m) => return Sense::off("off", m),
    };
    let left = end.saturating_duration_since(Instant::now());
    let mut sources = sources_of(vault, pad, left);
    let prog = embedder().refresh_if_stale(&*enc, &mut sources, left.mul_f32(0.6));
    let mut hits = embedder().query(&*enc, q, embed::POOL);
    hits.retain(|h| sources.iter().find(|s| s.app() == h.app).is_none_or(|s| s.exists(&h.id))); // 색인이 묵는 30초 사이 지워진 파일을 거른다
    let (status, message) = if prog.complete() { ("ok", None) } else { ("partial", Some(format!("뜻 색인을 만드는 중이에요 — {}/{}개", prog.indexed, prog.files))) };
    Sense { status, message, hits, files: prog.files, indexed: prog.indexed }
}

/// 뜻 쪽 문서 하나를 결과 줄로
fn sense_line(h: &embed::Hit) -> Option<Value> {
    let uri = match h.app {
        "note" => note_uri(&h.id),
        "pad" => pad_uri(&h.id, h.anchor.as_deref()),
        "hub" => {
            let (kind, id) = h.id.split_once('/')?;
            hub_uri(kind, id)
        }
        _ => return None,
    };
    Some(line(uri, h.app, &h.title, &h.snippet, &h.when, Via::Sense))
}

/// 결과 줄을 같은 문서끼리 가르는 열쇠: 링크 글자에서 `#조각`(패드 영역)을 뗀 것
fn doc_key(uri: &str) -> String {
    uri.split('#').next().unwrap_or(uri).to_string()
}

/// 글자 찾기 답에 뜻 찾기를 섞는다(데스크톱 `search::merge_sense` 와 같은 규칙): 앱마다 점수(`embed::mix`) 순으로 다시 줄을 세우고 `via` 를 단다.
/// 글자 줄은 하나도 빠지지 않고, 뜻만 맞은 줄은 앱마다 [`SENSE_ONLY_MAX`] 까지 더하며 넘친 수는 `more` 로 알린다.
fn merge_sense(providers: &mut [Value], sense: &Sense) {
    let mut text: Vec<(String, f32)> = vec![];
    let mut lex_rows: Vec<(usize, Value)> = vec![];
    for (pi, p) in providers.iter().enumerate() {
        let items = p["items"].as_array().cloned().unwrap_or_default();
        for (i, it) in items.iter().enumerate() {
            text.push((doc_key(it["uri"].as_str().unwrap_or("")), embed::rank_score(i, items.len())));
            lex_rows.push((pi, it.clone()));
        }
    }
    let mut sense_rows: Vec<(usize, Value)> = vec![];
    let mut pairs: Vec<(String, f32)> = vec![];
    for h in &sense.hits {
        let Some(pi) = providers.iter().position(|p| p["app"] == h.app) else { continue };
        let Some(item) = sense_line(h) else { continue };
        pairs.push((doc_key(item["uri"].as_str().unwrap_or("")), h.cos));
        sense_rows.push((pi, item));
    }
    let mut per: Vec<Vec<Value>> = vec![vec![]; providers.len()];
    let (mut only, mut more) = (vec![0usize; providers.len()], vec![0usize; providers.len()]);
    for m in embed::mix(&text, &pairs) {
        let (pi, mut item) = match (m.text, m.sense) {
            (Some(t), _) => lex_rows[t].clone(),
            (None, Some(s)) => sense_rows[s].clone(),
            _ => continue,
        };
        if m.text.is_none() {
            if only[pi] >= SENSE_ONLY_MAX {
                more[pi] += 1;
                continue;
            }
            only[pi] += 1;
        }
        item["via"] = json!(m.via.as_str());
        per[pi].push(item);
    }
    for (pi, items) in per.into_iter().enumerate() {
        providers[pi]["items"] = json!(items);
        if more[pi] > 0 {
            providers[pi]["more"] = json!(more[pi]);
        }
    }
}

/// 찾기 요청을 한 번에 하나씩만 돌린다 — 글자를 칠 때마다 요청이 오면 옛 질문이 스레드·디스크를 붙잡고 새 질문을 늦춘다.
/// 번호표(`ticket`)는 명령이 들어온 자리(async 쪽, 스레드를 빌리기 전)에서 뽑는다 — 스레드가 뜨는 순서는 질문 순서와 다를 수 있어, 거기서 번호를 매기면 최신 질문이 옛 질문으로 오판돼 빈 답을 받는다(결함 찾기 2회차).
/// 순서를 기다리는 사이 더 새 번호표가 나왔으면 그 옛 요청은 돌리지 않고 `None`(화면은 새 질문의 답만 쓴다, `web/tabs/search.js` 의 token).
#[derive(Default)]
pub struct Serial {
    newest: std::sync::atomic::AtomicU64,
    gate: std::sync::Mutex<()>,
}
impl Serial {
    /// 번호표 하나 — 숫자가 클수록 새 질문
    pub fn ticket(&self) -> u64 {
        self.newest.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }

    /// 번호표 `mine` 의 차례가 오면(문이 비면) 더 새 번호표가 없을 때만 `f` 를 돈다
    pub fn run_ticket<T>(&self, mine: u64, f: impl FnOnce() -> T) -> Option<T> {
        let _g = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        (self.newest.load(std::sync::atomic::Ordering::SeqCst) == mine).then(f)
    }

    /// 뽑고 바로 돈다(번호표를 따로 뽑을 필요 없는 호출)
    pub fn run<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        self.run_ticket(self.ticket(), f)
    }
}

/// 건너뛴(더 새 질문이 앞선) 요청에 주는 빈 답 — 같은 꼴이라 화면이 깨지지 않고, 어차피 token 이 달라 버려진다
pub fn superseded(q: &str) -> Value {
    json!({"q": q, "providers": [], "sense": {"status": "off", "message": "새 질문이 와서 건너뛰었어요", "files": 0, "indexed": 0, "hits": 0}, "ms": 0, "superseded": true})
}

/// 찾기 한 번 — 글자 셋은 차례로, 뜻은 옆 스레드에서 같이 돈다
pub fn run(vault: &Path, pad: &Path, q: &str, limit: Option<usize>, engine: EngineFn) -> Value {
    let started = Instant::now();
    let end = started + TOTAL;
    let q: String = q.chars().take(MAX_QUERY_CHARS).collect();
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let terms = terms_of(&q);
    let (mut providers, sense) = std::thread::scope(|s| {
        let sense = s.spawn(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_sense(vault, pad, &q, end, engine))).unwrap_or_else(|_| Sense::off("off", "뜻으로 찾는 중 오류가 났어요")));
        let providers = vec![note_text(vault, &terms, limit).json("note"), pad_text(pad, &q, limit).json("pad"), hub_text(&q, limit).json("hub")];
        (providers, sense.join().unwrap_or_else(|_| Sense::off("off", "뜻으로 찾는 중 오류가 났어요")))
    });
    if matches!(sense.status, "ok" | "partial") {
        merge_sense(&mut providers, &sense);
    }
    json!({"q": q, "providers": providers, "sense": sense.json(), "ms": started.elapsed().as_millis() as u64})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_are_lowercased_and_capped() {
        assert_eq!(terms_of("  Foo  BAR "), vec!["foo", "bar"]);
        assert_eq!(terms_of(&"a ".repeat(20)).len(), MAX_TERMS);
    }

    #[test]
    fn links_are_percent_encoded_like_desktop() {
        assert_eq!(note_uri("폴더/a b.md"), format!("ergo://note/{}/a%20b.md?vault={}", enc("폴더"), enc(VAULT_NAME)));
        assert_eq!(pad_uri("x.odpad", Some("r1")), "ergo://pad/x.odpad#r1");
        assert_eq!(hub_uri("task", "t-1"), "ergo://hub/task/t-1");
    }

    #[test]
    fn note_text_needs_every_term_and_ranks_title_hits_first() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("감속기 계산.md"), "토크는 부하에서 정한다").unwrap();
        std::fs::write(d.path().join("메모.md"), "감속기 선정 때 토크를 본다").unwrap();
        std::fs::write(d.path().join("기타.md"), "토크만 있다").unwrap();
        let o = note_text(d.path(), &terms_of("감속기 토크"), 10);
        let titles: Vec<&str> = o.items.iter().map(|i| i["title"].as_str().unwrap()).collect();
        assert_eq!(titles, vec!["감속기 계산", "메모"]); // 제목에 낱말이 든 쪽이 먼저, '기타' 는 감속기가 없어 빠진다
        assert!(o.items[1]["snippet"].as_str().unwrap().contains("토크"));
        assert_eq!(note_text(d.path(), &[], 10).items.len(), 0);
    }

    #[test]
    fn serial_runs_one_at_a_time_and_skips_superseded_requests() {
        use std::sync::{atomic::{AtomicUsize, Ordering::SeqCst}, Arc, Barrier};
        let serial = Arc::new(Serial::default());
        let (running, peak, ran) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        // 첫 요청이 문을 잡고 있는 동안 둘째·셋째가 줄을 선다 — 첫째는 돌고, 둘째는 더 새 요청(셋째)이 있어 건너뛰고, 셋째는 돈다
        let hold = Arc::new(Barrier::new(2));
        let first = {
            let (s, h, r, p, n) = (serial.clone(), hold.clone(), running.clone(), peak.clone(), ran.clone());
            std::thread::spawn(move || s.run(|| { r.fetch_add(1, SeqCst); p.fetch_max(r.load(SeqCst), SeqCst); h.wait(); std::thread::sleep(Duration::from_millis(150)); n.fetch_add(1, SeqCst); r.fetch_sub(1, SeqCst); }))
        };
        std::thread::sleep(Duration::from_millis(50)); // 첫째가 문 안에
        let queued: Vec<_> = (0..2)
            .map(|_| {
                let (s, r, p, n) = (serial.clone(), running.clone(), peak.clone(), ran.clone());
                let t = std::thread::spawn(move || s.run(|| { r.fetch_add(1, SeqCst); p.fetch_max(r.load(SeqCst), SeqCst); n.fetch_add(1, SeqCst); r.fetch_sub(1, SeqCst); }));
                std::thread::sleep(Duration::from_millis(30));
                t
            })
            .collect();
        hold.wait();
        let results: Vec<bool> = std::iter::once(first).chain(queued).map(|t| t.join().unwrap().is_some()).collect();
        assert_eq!(results, vec![true, false, true], "첫째·셋째만 돈다");
        assert_eq!((peak.load(SeqCst), ran.load(SeqCst)), (1, 2), "동시에 둘 이상 안 돈다");
    }

    /// 번호표를 명령 진입(질문 순서)에서 뽑으면, 스레드가 거꾸로 떠도 최신 질문은 늘 돈다 — 옛 질문만 건너뛴다
    #[test]
    fn newest_question_runs_even_if_its_thread_gets_the_gate_first() {
        let serial = Serial::default();
        let (older, newer) = (serial.ticket(), serial.ticket()); // 질문 순서
        assert!(older < newer);
        // 스레드는 거꾸로: 최신 질문이 문을 먼저 잡는다
        assert_eq!(serial.run_ticket(newer, || "최신"), Some("최신"), "최신 질문이 빈 답을 받으면 안 된다");
        assert_eq!(serial.run_ticket(older, || "옛"), None, "옛 질문은 건너뛴다");
        // 정상 순서도 같다 — 옛 질문이 먼저 문을 잡아도 그 사이 더 새 번호표가 나왔으면 건너뛴다
        let (a, b) = (serial.ticket(), serial.ticket());
        assert_eq!((serial.run_ticket(a, || 1), serial.run_ticket(b, || 2)), (None, Some(2)));
    }

    #[test]
    fn merge_adds_sense_only_lines_and_marks_both() {
        let mut providers = vec![
            json!({"app": "note", "status": "ok", "message": null, "items": [line(note_uri("a.md"), "note", "a", "", "", Via::Text)]}),
            json!({"app": "pad", "status": "ok", "message": null, "items": []}),
        ];
        let hit = |id: &str, cos: f32| embed::Hit { app: "note", id: id.into(), anchor: None, title: id.into(), snippet: String::new(), when: String::new(), cos };
        let sense = Sense { status: "ok", hits: vec![hit("a.md", 0.9), hit("b.md", 0.8)], ..Sense::default() };
        merge_sense(&mut providers, &sense);
        let items = providers[0]["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!((items[0]["via"].as_str(), items[1]["via"].as_str()), (Some("both"), Some("sense")));
    }
}
