//! 한 곳에서 찾기(R0726 연동 3단계, 설계 `docs/연동.md` §4) — 껍데기 명령 `ergo_search` 와 '찾기' 탭(`web/tabs/search.*`)의 뒤쪽.
//! 공급자 셋(노트·패드·허브)을 한꺼번에 부르고 각자 [`PROVIDER_LIMIT`](1.5초)까지만 기다린다. 늦은 공급자는 '응답 없음'으로 두고 나머지 결과를 먼저 보인다(도착한 순서대로 `__searchPart` 로 밀어 준다).
//! 링크 글자(`ergo://…`)는 여기서만 만든다(`links::Link::to_uri`) — 공급자는 경로·id 만 돌려준다. 누르면 탭이 `ergo_open` 으로 건너간다.
//! 노트는 탭 웹이 가진 색인(`VaultIndex`)이라 탭에 `window.__ergoSearch(q, token, limit)` 를 eval 하고 `page_report("search_hits")` 로 답을 받는다 — 답은 [`SearchWaits`] 의 (토큰, 보낸 웹뷰) 칸 하나로만 간다(`report::Store` 에는 쌓지 않는다).
//! R0739: 요청함·자료실 공급자는 걷었다(사용자 2026-12-10 "요청함 자료실도 삭제").
//! R0740: 뜻으로 찾기(`embed.rs`)를 글자 찾기와 같은 때 돌리고(`run_sense`) 끝에 섞는다(`merge_sense`) — 결과 줄에 `via`(`text`·`sense`·`both`)가 붙는다. 모델이 없거나 늦으면 글자 찾기만 보이고 `sense` 칸이 까닭을 적는다.
use crate::embed::{self, Via};
use crate::embed_src::{HubSource, NoteSource, PadSource};
use crate::links::{self, Link, PadFolder};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    panic::AssertUnwindSafe,
    sync::{mpsc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, Webview};

/// 탭 id(tabs.json) — 막대에는 탭 단추 대신 [찾기] 단추가 있다
pub const TAB: &str = "search";
/// 공급자마다 기다리는 상한(설계 §4)
/// 뜻만 맞은(글자는 안 맞은) 줄을 앱마다 더하는 몫 — 글자 줄의 limit 과 따로다(R0740 결함 찾기 1)
pub const SENSE_ONLY_MAX: usize = 10;
pub const PROVIDER_LIMIT: Duration = Duration::from_millis(1500);
/// 공급자마다 낼 줄 수(탭이 안 정하면)와 상한
pub const DEFAULT_LIMIT: usize = 30;
pub const MAX_LIMIT: usize = 100;
/// 패드가 처음 '찾을 글'을 만드는 데 쓸 시간 — 공급자 상한보다 짧게 잡아 늦어도 '일부만'으로 답이 오게
const PAD_BUDGET: Duration = Duration::from_millis(1100);
pub const NO_ANSWER: &str = "응답 없음";
/// 껍데기가 한 번 더 거르는 상한(공급자를 믿지 않는다 — 노트 답은 웹이 보내고 나머지도 파일 안 글이다, 결함 찾기 1회차 4). [AI 제안] 제목 200자(공급자와 같은 값)·발췌 400자·공급자마다 200건
const TITLE_MAX: usize = MAX_TITLE_CHARS;
/// 질문 글자 수 상한(그 너머는 자른다) — 탭 `search.js` 의 `MAX_QUERY_CHARS` 와 같다. 걷어낸 `ergo-inbox` crate 의 `find` 값을 옮겼다(R0739)
const MAX_QUERY_CHARS: usize = 200;
/// 결과 제목 글자 수 상한 — [AI 제안] 200자(질문 상한과 같은 값), 결함 찾기 1회차 4: 거대한 제목이 결과로 오면 화면이 멈췄다
const MAX_TITLE_CHARS: usize = 200;
const SNIPPET_MAX: usize = 400;
const ITEMS_MAX: usize = 200;

/// 탭에 보일 공급자 이름(순서 = 화면 순서)
pub const APPS: [(&str, &str); 3] = [("note", "노트"), ("pad", "패드"), ("hub", "허브")];

fn label_of(app: &str) -> &'static str {
    APPS.iter().find(|(a, _)| *a == app).map_or("", |(_, l)| l)
}

// ---- 결과 꼴 ------------------------------------------------------------------------------------

/// 공급자 하나의 답. `status`: `ok` · `partial`(일부만) · `unset`(그 앱 자료 자리가 아직 없음) · `error` · `timeout`(응답 없음)
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub status: &'static str,
    pub message: Option<String>,
    pub items: Vec<Value>,
}

impl Outcome {
    fn ok(items: Vec<Value>) -> Outcome {
        Outcome { status: "ok", message: None, items }
    }
    fn fail(msg: impl Into<String>) -> Outcome {
        let msg = msg.into();
        let unset = msg.contains("정하지 않았") || msg.contains("설정 뒤에");
        Outcome { status: if unset { "unset" } else { "error" }, message: Some(msg), items: vec![] }
    }
    fn timeout(msg: Option<&str>) -> Outcome {
        Outcome { status: "timeout", message: Some(msg.unwrap_or(NO_ANSWER).to_string()), items: vec![] }
    }
    fn json(&self, app: &str) -> Value {
        json!({"app": app, "label": label_of(app), "status": self.status, "message": self.message, "items": self.items})
    }
}

/// 링크 글자를 만들고 `parse` 로 되읽어 본다 — 못 읽는 이름(제어 문자 등)은 결과에서 뺀다
fn uri_of(link: Link) -> Option<String> {
    links::parse(&link.to_uri()).ok().map(|l| l.to_uri())
}

/// `max` 글자를 넘으면 앞 `max` 글자 + `…` 로 자른다(글자 단위, 코드 포인트 중간에서 자르지 않는다)
fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_string(),
        Some((i, _)) => format!("{}…", &s[..i]),
    }
}

fn line(link: Link, app: &str, title: &str, snippet: &str, when: &str) -> Option<Value> {
    let uri = uri_of(link)?;
    let (title, snippet, when) = (clip(title, TITLE_MAX), clip(snippet, SNIPPET_MAX), clip(when, 32));
    Some(json!({"uri": uri, "app": app, "title": title, "snippet": snippet, "when": when, "via": "text"}))
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

// ---- 공급자 → 결과 ------------------------------------------------------------------------------

/// 노트 탭 웹이 `search_hits` 로 보낸 답 `{items:[{path,title,snippet,when}], vault, note?, error?}` 를 줄로
pub fn note_outcome(reply: &Value) -> Outcome {
    if let Some(e) = reply.get("error").and_then(Value::as_str) {
        return Outcome::fail(format!("노트 찾기 오류 — {e}"));
    }
    let vault = reply.get("vault").and_then(Value::as_str).filter(|v| !v.is_empty()).map(str::to_owned);
    let items: Vec<Value> = reply
        .get("items")
        .and_then(Value::as_array)
        .map(|a| a.iter().take(ITEMS_MAX).filter_map(|i| line(Link::Note { path: text(i, "path").to_string(), heading: None, vault: vault.clone() }, "note", text(i, "title"), text(i, "snippet"), text(i, "when"))).collect())
        .unwrap_or_default();
    match reply.get("note").and_then(Value::as_str) {
        Some(n) if items.is_empty() => Outcome { status: "unset", message: Some(n.to_string()), items },
        _ => Outcome::ok(items),
    }
}

/// 패드 폴더에서 찾기(`ergo_pad_plugin::search::search`) — 폴더를 못 정했으면 `unset`, 처음 만드는 시간이 모자라 일부만 봤으면 `partial`
pub fn pad_outcome(folder: Option<std::path::PathBuf>, q: &str, limit: usize, budget: Duration) -> Outcome {
    let Some(folder) = folder else { return Outcome::fail(links::PAD_FOLDER_UNSET) };
    if !folder.is_dir() {
        return Outcome::fail(links::PAD_FOLDER_MISSING);
    }
    let found = ergo_pad_plugin::search::search(&folder, q, limit, budget);
    let items: Vec<Value> = found.hits.iter().filter_map(|h| line(Link::Pad { path: h.path.clone(), region: h.region.clone() }, "pad", &h.title, &h.snippet, &day(h.when))).collect();
    if found.complete() {
        Outcome::ok(items)
    } else {
        Outcome { status: "partial", message: Some(format!("처음이라 {}개 중 {}개만 읽었어요 — 다시 찾으면 이어서 읽어요", found.files, found.indexed)), items }
    }
}

pub(crate) use crate::embed_src::day; // 구현은 폰 찾기와 같이 쓰려고 embed_src 에 둔다

/// 허브 자료에서 찾은 줄 `{kind,id,title,snippet,when,done?}`
pub fn hub_outcome(raw: Result<Vec<Value>, String>) -> Outcome {
    match raw {
        Err(e) => Outcome::fail(e),
        Ok(v) => Outcome::ok(
            v.iter()
                .filter_map(|i| {
                    let kind = links::HUB_KINDS.iter().find(|k| **k == text(i, "kind"))?;
                    line(Link::Hub { kind, id: text(i, "id").to_string() }, "hub", text(i, "title"), text(i, "snippet"), text(i, "when"))
                })
                .collect(),
        ),
    }
}

// ---- 한꺼번에 부르기 ----------------------------------------------------------------------------

pub struct Provider {
    pub app: &'static str,
    pub run: Box<dyn FnOnce() -> Outcome + Send>,
}

/// 공급자들을 각자 스레드에서 한꺼번에 돌리고 `limit` 안에 온 답을 모은다. 오는 대로 `on_part(app, 답 JSON)` 을 부르고, 끝내 안 온 공급자는 '응답 없음'(`timeout`)으로 둔다 — 늦은 답은 버린다.
/// 공급자가 죽어도(panic) 그 공급자만 오류로 둔다. 돌려주는 목록은 넘겨 준 순서.
pub fn gather(providers: Vec<Provider>, limit: Duration, mut on_part: impl FnMut(&str, &Value)) -> Vec<Value> {
    let (tx, rx) = mpsc::channel::<(usize, Outcome)>();
    let apps: Vec<&'static str> = providers.iter().map(|p| p.app).collect();
    for (i, p) in providers.into_iter().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let out = std::panic::catch_unwind(AssertUnwindSafe(p.run)).unwrap_or_else(|_| Outcome::fail("찾는 중 오류가 났어요"));
            let _ = tx.send((i, out)); // 이미 끊긴 뒤면 받을 사람이 없다 — 버린다
        });
    }
    drop(tx);
    let end = Instant::now() + limit;
    let mut got: Vec<Option<Value>> = vec![None; apps.len()];
    while got.iter().any(Option::is_none) {
        let left = end.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok((i, out)) => {
                let v = out.json(apps[i]);
                on_part(apps[i], &v);
                got[i] = Some(v);
            }
            Err(_) => break,
        }
    }
    got.into_iter()
        .enumerate()
        .map(|(i, v)| {
            v.unwrap_or_else(|| {
                let v = Outcome::timeout(None).json(apps[i]);
                on_part(apps[i], &v);
                v
            })
        })
        .collect()
}

// ---- 노트 탭에 묻기 ------------------------------------------------------------------------------

/// 웹뷰가 `page_report("search_hits")` 로 보낸 답을 기다리는 곳 — 열쇠는 (질문 토큰, 보낸 웹뷰 이름). 다른 탭이 남의 칸에 답을 못 넣고, 모르는 토큰의 답은 버려진다.
#[derive(Default)]
pub struct SearchWaits(Mutex<HashMap<(String, String), mpsc::Sender<Value>>>);

impl SearchWaits {
    fn register(&self, token: &str, label: &str) -> mpsc::Receiver<Value> {
        let (tx, rx) = mpsc::channel();
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert((token.to_owned(), label.to_owned()), tx);
        rx
    }
    fn forget(&self, token: &str, label: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&(token.to_owned(), label.to_owned()));
    }
    /// 답을 기다리는 칸이 있으면 건네고 true(한 번만 — 칸은 비운다)
    pub fn deliver(&self, label: &str, data: &Value) -> bool {
        let Some(token) = data.get("token").and_then(Value::as_str) else { return false };
        match self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&(token.to_owned(), label.to_owned())) {
            Some(tx) => tx.send(data.clone()).is_ok(),
            None => false,
        }
    }
}

/// `tabs::page_report` 의 `search_hits` 가지 — 기다리는 칸에 건네고, 아무도 안 기다리면 버린다(`Store` 에 안 쌓는다)
pub fn on_hits(app: &AppHandle, label: &str, data: &Value) {
    app.state::<SearchWaits>().deliver(label, data);
}

fn ask_note(app: &AppHandle, token: &str, q: &str, limit: usize, end: Instant) -> Outcome {
    const NOT_YET: &str = "노트를 여는 중이에요 — 잠시 뒤에 다시 찾아 보세요";
    let pending = app.state::<links::PendingLinks>();
    if !pending.is_ready("note") {
        if let Err(e) = crate::tabs::preload(app, "note") {
            return Outcome::fail(format!("노트 탭을 열지 못했어요 — {e}"));
        }
        while !pending.is_ready("note") {
            if Instant::now() >= end {
                return Outcome::timeout(Some(NOT_YET));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    let label = crate::tabs::tab_label("note");
    let Some(wv) = app.get_webview(&label) else { return Outcome::fail("노트 탭이 없어요") };
    let rx = app.state::<SearchWaits>().register(token, &label);
    let js = format!("window.__ergoSearch && window.__ergoSearch({}, {}, {limit})", json!(q), json!(token));
    if let Err(e) = wv.eval(js) {
        app.state::<SearchWaits>().forget(token, &label);
        return Outcome::fail(format!("노트 탭에 묻지 못했어요 — {e}"));
    }
    let got = rx.recv_timeout(end.saturating_duration_since(Instant::now()));
    app.state::<SearchWaits>().forget(token, &label);
    match got {
        Ok(reply) => note_outcome(&reply),
        Err(_) => Outcome::timeout(None),
    }
}

// ---- 뜻으로 찾기(R0740) -------------------------------------------------------------------------

static EMBEDDER: OnceLock<embed::Embedder> = OnceLock::new();

fn embedder() -> &'static embed::Embedder {
    EMBEDDER.get_or_init(embed::Embedder::new)
}

/// 뜻으로 찾기의 답. `status`: `ok` · `partial`(색인을 만드는 중이라 일부만) · `off`(모델이 없거나 못 올림) · `timeout`
#[derive(Debug, Clone, Default)]
pub struct Sense {
    pub status: &'static str,
    pub message: Option<String>,
    pub hits: Vec<embed::Hit>,
    /// 노트 링크에 붙일 볼트 이름(글자 찾기의 노트 답과 같은 이름)
    pub vault: Option<String>,
    pub files: usize,
    pub indexed: usize,
}

impl Sense {
    fn off(status: &'static str, msg: impl Into<String>) -> Sense {
        Sense { status, message: Some(msg.into()), ..Sense::default() }
    }
    pub fn json(&self) -> Value {
        json!({"status": self.status, "message": self.message, "files": self.files, "indexed": self.indexed, "hits": self.hits.len()})
    }
}

fn model_dirs() -> Vec<std::path::PathBuf> {
    embed::model_candidates(std::env::current_exe().ok().as_deref(), &crate::update::state_dir())
}

fn sense_sources(app: &AppHandle, pad_budget: Duration) -> (Vec<Box<dyn embed::Source>>, Option<String>) {
    let root = app.try_state::<crate::vault::Vault>().and_then(|v| v.search_root());
    let name = root.as_ref().map(|r| r.1.clone());
    let pad = app.state::<PadFolder>().get();
    (vec![Box::new(NoteSource::new(root.map(|r| r.0))), Box::new(PadSource::new(pad, pad_budget)), Box::new(HubSource::new())], name)
}

/// `end` 까지 안에서: 모델 올리기(처음 한 번) → 색인 맞추기 → 질문과 가까운 문서 상위 [`embed::POOL`]
pub fn run_sense(app: &AppHandle, q: &str, end: Instant) -> Sense {
    run_sense_for(app, q, end, None)
}

/// [`run_sense`] 를 한 앱의 문서로만 좁힌다(`only`) — 노트 찾기(Ctrl+Shift+F·Ctrl+P)가 패드·허브 문서에 자리를 뺏기지 않게
pub fn run_sense_for(app: &AppHandle, q: &str, end: Instant, only: Option<&str>) -> Sense {
    let enc = match embed::engine(&model_dirs()) {
        Ok(e) => e,
        Err(m) => return Sense::off("off", m),
    };
    let left = end.saturating_duration_since(Instant::now());
    let (mut sources, vault) = sense_sources(app, (left / 3).min(PAD_BUDGET));
    let prog = embedder().refresh_if_stale(&*enc, &mut sources, left.mul_f32(0.6));
    let mut hits = embedder().query_app(&*enc, q, embed::POOL, only);
    hits.retain(|h| sources.iter().find(|s| s.app() == h.app).is_none_or(|s| s.exists(&h.id))); // 색인이 묵는 30초 사이 지워진 파일을 거른다
    let (status, message) = sense_status(&prog);
    Sense { status, message, hits, vault, files: prog.files, indexed: prog.indexed }
}

/// 색인 상태를 화면 문구로: 아직 읽는 중 → `partial`, 다 읽었지만 일부만 봤거나 못 읽은 것이 있으면 안내만 단다.
/// 목록을 한 번도 못 본(미리 만들기가 처음 도는 중) 상태는 '다 됐다' 가 아니다(R0740 결함 찾기 5).
fn sense_status(prog: &embed::Progress) -> (&'static str, Option<String>) {
    if !prog.complete() {
        let m = if prog.listed && prog.files > 0 {
            format!("뜻으로 찾을 글을 읽는 중이에요({}/{}개) — 조금 뒤 다시 찾으면 더 보여요", prog.indexed + prog.unreadable, prog.files)
        } else {
            "뜻으로 찾을 글을 준비하는 중이에요 — 조금 뒤 다시 찾으면 더 보여요".to_string()
        };
        return ("partial", Some(m));
    }
    let mut notes = vec![];
    for (app, cap) in &prog.limited {
        let name = match *app {
            "note" => "노트",
            "pad" => "패드",
            _ => "허브",
        };
        notes.push(format!("일부만({name} {cap}개까지)"));
    }
    if prog.unreadable > 0 {
        notes.push(format!("{}개 못 읽었어요", prog.unreadable));
    }
    let status = if prog.limited.is_empty() { "ok" } else { "partial" };
    (status, (!notes.is_empty()).then(|| notes.join(" · ")))
}

static WARMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// 한 번에 색인에 쓰는 시간 · 미리 만들기가 끝까지 도는 최대 횟수(= 5초 × 60 = 5분)
const WARM_SLICE: Duration = Duration::from_secs(5);
const WARM_ROUNDS: usize = 60;

/// 찾기 탭을 열 때 뒤에서 모델을 올리고 색인을 미리 만든다(첫 질문이 기다리지 않게). 이미 도는 중이면 아무것도 안 한다. 모델이 없으면 조용히 끝난다.
pub fn warm(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    if WARMING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let Ok(enc) = embed::engine(&model_dirs()) else { return };
            let mut done = 0usize;
            for _ in 0..WARM_ROUNDS {
                let (mut sources, _) = sense_sources(&app, WARM_SLICE);
                let p = embedder().refresh(&*enc, &mut sources, WARM_SLICE);
                if p.busy {
                    std::thread::sleep(Duration::from_millis(300));
                } else if p.complete() || p.capped {
                    return;
                } else if p.indexed + p.unreadable <= done {
                    return; // 한 바퀴를 돌았는데 늘지 않았다 — 계속 돌지 않는다(다음 질문이 이어서 만든다)
                } else {
                    done = p.indexed + p.unreadable;
                }
            }
        }));
        WARMING.store(false, Ordering::SeqCst);
    });
}

/// 결과 줄을 같은 문서끼리 가르는 열쇠: 링크 글자에서 `#조각`(패드 영역)을 뗀 것
fn doc_key(uri: &str) -> String {
    uri.split('#').next().unwrap_or(uri).to_string()
}

/// 뜻 쪽 문서 하나를 결과 줄로(글자 찾기와 같은 링크 규칙)
fn sense_line(h: &embed::Hit, vault: &Option<String>) -> Option<Value> {
    let link = match h.app {
        "note" => Link::Note { path: h.id.clone(), heading: None, vault: vault.clone() },
        "pad" => Link::Pad { path: h.id.clone(), region: h.anchor.clone() },
        "hub" => {
            let (kind, id) = h.id.split_once('/')?;
            Link::Hub { kind: links::HUB_KINDS.iter().find(|k| **k == kind)?, id: id.to_string() }
        }
        _ => return None,
    };
    let mut v = line(link, h.app, &h.title, &h.snippet, &h.when)?;
    v["via"] = json!(Via::Sense.as_str());
    Some(v)
}

/// 글자 찾기 답(`providers` — 공급자 JSON 들)에 뜻 찾기를 섞는다: 앱마다 점수(`embed::mix`) 순으로 다시 줄을 세우고 `via` 를 단다.
/// 글자 줄은 하나도 빠지지 않는다(공급자가 이미 `limit` 으로 줄인 그대로). 뜻만 맞은 줄은 앱마다 따로 [`SENSE_ONLY_MAX`] 까지 더하고 넘친 수는 `more` 로 알린다(R0740 결함 찾기 1).
/// 글자 찾기가 늦거나 오류였는데 뜻으로 찾은 것이 있으면 그 앱은 `partial` 로 바꿔 알린다. `unset`(자리 미설정)인 앱에는 뜻 줄을 안 넣는다.
pub fn merge_sense(providers: &mut [Value], sense: &Sense) {
    let eligible = |p: &Value| matches!(p["status"].as_str(), Some("ok" | "partial" | "timeout" | "error"));
    // 글자 쪽: 공급자마다 순위 점수 — (공급자 자리, 줄)
    let mut lex_rows: Vec<(usize, Value)> = vec![];
    let mut text: Vec<(String, f32)> = vec![];
    for (pi, p) in providers.iter().enumerate().filter(|(_, p)| eligible(p)) {
        let items = p["items"].as_array().cloned().unwrap_or_default();
        for (i, it) in items.iter().enumerate() {
            text.push((doc_key(it["uri"].as_str().unwrap_or("")), embed::rank_score(i, items.len())));
            lex_rows.push((pi, it.clone()));
        }
    }
    // 뜻 쪽: 글자 줄이 놓인 앱만
    let apps: Vec<(usize, &str)> = providers.iter().enumerate().filter(|(_, p)| eligible(p)).filter_map(|(i, p)| Some((i, p["app"].as_str()?))).collect();
    let mut sense_rows: Vec<(usize, Value)> = vec![];
    let mut pairs: Vec<(String, f32)> = vec![];
    for h in &sense.hits {
        let Some(&(pi, _)) = apps.iter().find(|(_, a)| *a == h.app) else { continue };
        let Some(item) = sense_line(h, &sense.vault) else { continue };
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
        if !eligible(&providers[pi]) {
            continue;
        }
        // 늦은(timeout) 글자 찾기는 '일부만'으로 바꿔 알린다. 오류(error)는 까닭을 덮지 않는다 — 상태·문구 그대로 두고 뜻 줄만 더한다.
        if providers[pi]["status"] == "timeout" && !items.is_empty() {
            providers[pi]["status"] = json!("partial");
            providers[pi]["message"] = json!("글자 찾기가 늦어서 뜻으로 찾은 것만 보여요");
        }
        providers[pi]["items"] = json!(items);
        if more[pi] > 0 {
            providers[pi]["more"] = json!(more[pi]);
        }
    }
}

// ---- 명령 ---------------------------------------------------------------------------------------

/// 찾기 탭이 부른다. `token` 은 탭이 질문마다 새로 만든 글자 — 늦게 온 옛 질문의 부분 결과를 가르는 데 쓴다.
/// 오는 대로 탭의 `window.__searchPart(token, 공급자 JSON)` 을 부르고, 끝나면 `{token, q, providers:[…], ms}` 를 돌려준다(부분 결과를 못 받았어도 이것으로 화면이 완성된다).
/// async — 노트 탭을 처음 만들 때(`preload`)의 `add_child` 는 동기 명령 안에서 부르면 윈도에서 교착한다.
#[tauri::command]
pub async fn ergo_search(webview: Webview, app: AppHandle, token: String, q: String, limit: Option<usize>) -> Result<Value, String> {
    if token.is_empty() || token.len() > 64 || !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err("질문 번호가 올바르지 않아요".into());
    }
    let started = Instant::now();
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let q: String = q.chars().take(MAX_QUERY_CHARS).collect();
    let (progress, tok, query) = (webview.clone(), token.clone(), q.clone());
    let (providers, sense) = tauri::async_runtime::spawn_blocking(move || {
        let end = Instant::now() + PROVIDER_LIMIT;
        // 뜻으로 찾기는 글자 찾기와 같은 때 따로 돌린다(모델 올리기·색인 맞추기가 글자 찾기를 기다리게 하지 않는다)
        let (sense_tx, sense_rx) = mpsc::channel();
        {
            let (sense_app, sense_q) = (app.clone(), query.clone());
            std::thread::spawn(move || {
                let out = std::panic::catch_unwind(AssertUnwindSafe(|| run_sense(&sense_app, &sense_q, end))).unwrap_or_else(|_| Sense::off("off", "뜻으로 찾는 중 오류가 났어요"));
                let _ = sense_tx.send(out);
            });
        }
        let (note_app, pad_app, hub_q) = (app.clone(), app.clone(), query.clone());
        let (note_q, pad_q, note_tok) = (query.clone(), query, tok.clone());
        let providers = vec![
            Provider { app: "note", run: Box::new(move || ask_note(&note_app, &note_tok, &note_q, limit, end)) },
            Provider { app: "pad", run: Box::new(move || pad_outcome(pad_app.state::<PadFolder>().get(), &pad_q, limit, PAD_BUDGET)) },
            Provider { app: "hub", run: Box::new(move || hub_outcome(ergo_hub_plugin::link::search(&hub_q, limit))) },
        ];
        let mut providers = gather(providers, PROVIDER_LIMIT, |_, part| {
            let _ = progress.eval(format!("window.__searchPart && window.__searchPart({}, {})", json!(tok), part));
        });
        let sense = sense_rx.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_else(|_| Sense::off("timeout", "뜻으로 찾기가 늦어서 글자 찾기만 보여요"));
        if matches!(sense.status, "ok" | "partial") {
            merge_sense(&mut providers, &sense);
        }
        (providers, sense)
    })
    .await
    .map_err(|e| format!("찾기를 끝내지 못했어요: {e}"))?;
    Ok(json!({"token": token, "q": q, "providers": providers, "sense": sense.json(), "ms": started.elapsed().as_millis() as u64}))
}

// ---- 앱 안 찾기의 뜻 찾기(R0747) ----------------------------------------------------------------
// 찾기 탭과 같은 모델·문턱(`MIN_COS`)을 노트·패드·허브 탭 안의 찾기에 붙인다. 앱은 자기 글을 보내고(`ergo_sense_doc`) 노트는 볼트 전체를 색인에서 묻는다(`ergo_sense_notes`).
// 허브 도면 색인(사내 자료)은 색인에 없다(`HubSource`). 모델이 없으면 `status: "off"` 로 까닭만 돌려주고 앱은 글자 결과만 보인다 — 오류가 아니다.

/// 앱 안 찾기가 한 번에 보는 글: 문서 하나 분량(색인보다 넉넉히)
const DOC_MAX_CHARS: usize = 200_000;
const DOC_MAX_CHUNKS: usize = 500;
const DOC_DEFAULT_LIMIT: usize = 20;
const DOC_MAX_LIMIT: usize = 50;
/// 노트 찾기(Ctrl+Shift+F·Ctrl+P)가 뜻 쪽을 기다리는 상한 — 글자 찾기는 이 기다림과 무관하게 먼저 보인다
const NOTES_LIMIT: Duration = Duration::from_millis(1200);

#[derive(serde::Deserialize)]
pub struct DocUnit {
    pub anchor: Option<String>,
    pub text: String,
}

/// 문서 하나(글 또는 앵커 붙은 토막들)에서 질문과 뜻이 가까운 덩이 — (덩이, 코사인), 코사인 큰 순. 순수 함수(시험용)
pub fn sense_in_doc(enc: &dyn embed::Encoder, q: &str, units: &[embed::Unit], limit: usize) -> Vec<(embed::Piece, f32)> {
    // 문단(토막)끼리는 합치지 않는다 — 색인과 달리 '이 문단' 으로 가야 하므로 짧은 이웃과 한 덩이가 되면 자리가 어긋난다
    let (mut pieces, mut used) = (vec![], 0usize);
    for u in units {
        used += u.text.chars().count();
        if used > DOC_MAX_CHARS || pieces.len() >= DOC_MAX_CHUNKS {
            break;
        }
        pieces.extend(embed::chunk_with(std::slice::from_ref(u), DOC_MAX_CHARS, DOC_MAX_CHUNKS));
    }
    // 400자 넘는 토막은 같은 자리 덩이가 여럿 되므로 자리(토막)마다 점수 높은 하나만 남긴다 — 앱이 같은 곳을 둘로 세지 않게(R0747 결함 2·7)
    let mut seen = std::collections::HashSet::new();
    embed::rank_pieces(enc, q, &pieces, pieces.len())
        .into_iter()
        .filter(|(i, _)| pieces[*i].anchor.is_none() || seen.insert(pieces[*i].anchor.clone()))
        .take(limit)
        .map(|(i, cos)| (pieces[i].clone(), cos))
        .collect()
}

/// 앱 안 찾기(노트 Ctrl+F·패드 찾기·허브 메모판)가 부른다: `text`(노트 — 문단별로 나누고 자리는 줄 번호) 또는 `units`(패드 영역·허브 메모 — 자리는 앱이 정한 열쇠)와 질문.
/// 돌려주는 것 `{status, message, hits:[{anchor, line, cos, snippet}]}` — `status` 는 `ok` 또는 `off`(모델 없음). 앱 쪽에서 글자 일치와 따로 '뜻' 일치로 이어 다닌다.
#[tauri::command]
pub async fn ergo_sense_doc(q: String, text: Option<String>, units: Option<Vec<DocUnit>>, limit: Option<usize>) -> Result<Value, String> {
    let q: String = q.chars().take(MAX_QUERY_CHARS).collect();
    let limit = limit.unwrap_or(DOC_DEFAULT_LIMIT).clamp(1, DOC_MAX_LIMIT);
    tauri::async_runtime::spawn_blocking(move || {
        if q.trim().is_empty() {
            return json!({"status": "ok", "message": null, "hits": []});
        }
        let units: Vec<embed::Unit> = match (text, units) {
            (Some(t), _) => embed::paragraph_units(&t.chars().take(DOC_MAX_CHARS * 2).collect::<String>(), 0),
            (None, Some(u)) => u.into_iter().map(|u| embed::Unit { anchor: u.anchor, text: u.text }).take(DOC_MAX_CHUNKS * 4).collect(),
            (None, None) => vec![],
        };
        let enc = match embed::engine(&model_dirs()) {
            Ok(e) => e,
            Err(m) => return json!({"status": "off", "message": m, "hits": []}),
        };
        let hits: Vec<Value> = sense_in_doc(&*enc, &q, &units, limit)
            .into_iter()
            .map(|(p, cos)| json!({"anchor": p.anchor, "line": p.anchor.as_deref().and_then(|a| a.parse::<usize>().ok()), "cos": cos, "snippet": embed::snippet_of(&p.text)}))
            .collect();
        json!({"status": "ok", "message": null, "hits": hits})
    })
    .await
    .map_err(|e| format!("뜻으로 찾기를 끝내지 못했어요: {e}"))
}

/// 노트 색인은 짧은 문단 몇 개를 한 묶음으로 담아 자리가 묶음 첫 문단이다 — 묶음 안에서 질문과 가장 가까운 문단의 (줄, 발췌)로 바꾼다.
/// 글을 다시 못 읽거나 묶음을 못 찾으면(글이 바뀜) 색인 값을 그대로 쓴다.
fn refine_note_hit(enc: Option<&dyn embed::Encoder>, root: Option<&std::path::Path>, q: &str, h: &embed::Hit) -> (Option<usize>, String) {
    let line = h.anchor.as_deref().and_then(|a| a.parse::<usize>().ok());
    let refined = (|| {
        let (text, skipped) = crate::embed_src::read_note_at(&root?.join(&h.id))?;
        embed::best_paragraph_in_pack(enc?, q, &text, skipped, h.anchor.as_deref()?)
    })();
    match refined {
        Some(u) => (u.anchor.as_deref().and_then(|a| a.parse::<usize>().ok()).or(line), embed::snippet_of(&u.text)),
        None => (line, h.snippet.clone()),
    }
}

/// 노트 볼트 전체의 뜻 찾기(Ctrl+Shift+F·Ctrl+P의 '뜻' 줄) — 찾기 탭과 같은 색인에서 노트 문서만 묻는다. `hits:[{path, title, snippet, line, cos, when}]`(코사인 [`embed::MIN_COS`] 이상, 큰 순)과
/// `sense`(`status` ok·partial·off·timeout, `message`) 를 돌려준다. 볼트는 노트 탭이 알린 것(`Vault::search_root`)이고 노트 줄만 낸다.
#[tauri::command]
pub async fn ergo_sense_notes(app: AppHandle, q: String, limit: Option<usize>) -> Result<Value, String> {
    let q: String = q.chars().take(MAX_QUERY_CHARS).collect();
    let limit = limit.unwrap_or(10).clamp(1, 30);
    tauri::async_runtime::spawn_blocking(move || {
        if q.trim().is_empty() {
            return json!({"sense": {"status": "ok"}, "hits": []});
        }
        let sense = std::panic::catch_unwind(AssertUnwindSafe(|| run_sense_for(&app, &q, Instant::now() + NOTES_LIMIT, Some("note")))).unwrap_or_else(|_| Sense::off("off", "뜻으로 찾는 중 오류가 났어요"));
        let hits: Vec<Value> = if matches!(sense.status, "ok" | "partial") {
            let root = app.try_state::<crate::vault::Vault>().and_then(|v| v.search_root()).map(|r| r.0);
            let enc = embed::engine(&model_dirs()).ok();
            sense
                .hits
                .iter()
                .filter(|h| h.cos >= embed::MIN_COS)
                .take(limit)
                .map(|h| {
                    let (line, snippet) = refine_note_hit(enc.as_deref(), root.as_deref(), &q, h);
                    json!({"path": h.id, "title": h.title, "snippet": snippet, "line": line, "cos": h.cos, "when": h.when})
                })
                .collect()
        } else {
            vec![]
        };
        json!({"sense": sense.json(), "hits": hits})
    })
    .await
    .map_err(|e| format!("뜻으로 찾기를 끝내지 못했어요: {e}"))
}

// ---- 열고 닫기·단축키 ---------------------------------------------------------------------------

/// 찾기 탭을 열기 직전에 보던 탭 — Esc 가 그리로 돌려보낸다(돌아갈 곳이 없으면 `Shell::home_tab`)
static BEFORE: Mutex<Option<String>> = Mutex::new(None);

/// `tabs::open_or_show` 가 찾기 탭으로 바꾸기 직전에 부른다 — 그때까지 보이던 탭을 적어 둔다(이미 찾기 탭이면 그대로)
pub fn remember_before(prev: Option<&str>) {
    if let Some(p) = prev.filter(|p| *p != TAB) {
        *BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.to_owned());
    }
}

/// 찾기 탭을 닫고 이전 탭으로(기억이 없거나 탭이 없어졌으면 첫 탭)
pub fn back(app: &AppHandle) -> Result<(), String> {
    let shell = app.state::<crate::tabs::Shell>();
    if shell.active().as_deref() != Some(TAB) {
        return Ok(());
    }
    let to = BEFORE.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|t| t != TAB && shell.tabs.iter().any(|x| x.id == *t)).or_else(|| shell.home_tab(&app.state::<crate::state::Persist>().tabs_off())).ok_or("돌아갈 탭이 없어요")?;
    crate::tabs::open_or_show(app, &to)
}

/// Esc — 찾기 탭 전용(탭 권한 파일 `tab-search.json` 에만 있다)
#[tauri::command]
pub async fn ergo_search_back(app: AppHandle) -> Result<(), String> {
    back(&app)
}

/// 어느 웹뷰에서든 단축키가 눌렸다(`page_report("hotkey")`). 찾기 탭을 열고, 이미 열려 있으면 입력칸으로 초점을 보낸다.
/// `page_report` 는 동기 명령이라 탭 만들기·바꾸기는 비동기로 넘긴다(add_child 교착, 윈도).
pub fn on_hotkey(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.state::<crate::tabs::Shell>().active().as_deref() == Some(TAB) {
            if let Some(wv) = app.get_webview(&crate::tabs::tab_label(TAB)) {
                let _ = wv.set_focus(); // 다른 웹뷰가 키보드 초점을 쥐고 있을 수 있다
                let _ = wv.eval("window.__searchFocus && window.__searchFocus()");
            }
        } else {
            let _ = crate::tabs::open_or_show(&app, TAB);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 글자 이웃쌍을 해시한 64차원 가짜 모델(embed 시험과 같은 꼴) — 글이 겹칠수록 코사인이 크다
    struct Bigram;
    impl embed::Encoder for Bigram {
        fn encode(&self, texts: &[String]) -> Vec<Vec<f32>> {
            texts
                .iter()
                .map(|t| {
                    let mut v = vec![0.0f32; 64];
                    let cs: Vec<char> = t.chars().filter(|c| !c.is_whitespace()).collect();
                    for w in cs.windows(2) {
                        v[embed::fnv64(&[w.iter().collect::<String>().as_bytes()]) as usize % 64] += 1.0;
                    }
                    v
                })
                .collect()
        }
    }

    /// R0747: 앱 안 찾기의 뜻 일치 — 문단 줄 번호(노트)·앵커(패드·허브)를 그대로 돌려주고 문턱 아래는 안 낸다
    #[test]
    fn sense_in_doc_returns_close_paragraphs_with_their_anchors() {
        let text = "# 제목\n\n무관한 이야기 qwerty zxcvb\n\n베어링 수명 계산 식과 하중\n\n마지막 문단 abcdef ghijkl";
        let u = embed::paragraph_units(text, 0);
        let hits = sense_in_doc(&Bigram, "베어링 수명 하중", &u, 5);
        assert_eq!(hits.first().and_then(|h| h.0.anchor.as_deref()), Some("4"), "가장 가까운 문단은 4번째 줄");
        assert!(hits.iter().all(|h| h.1 >= embed::MIN_COS));
        let pad = vec![embed::Unit { anchor: Some("r1".into()), text: "전혀 다른 글 qwertyuiop".into() }, embed::Unit { anchor: Some("r2".into()), text: "베어링 수명 하중 계산".into() }];
        let by = sense_in_doc(&Bigram, "베어링 수명 하중", &pad, 5);
        assert_eq!(by.first().and_then(|h| h.0.anchor.as_deref()), Some("r2"), "패드 토막은 앵커를 그대로 돌려준다");
        assert!(sense_in_doc(&Bigram, "베어링", &[], 5).is_empty());
    }

    /// R0747 결함 2·7: 400자를 넘는 토막은 덩이가 여럿 되지만 자리(앵커)마다 하나만 돌려준다 — 점수 높은 것
    /// R0747 2회차 1: 노트 색인의 자리는 짧은 문단 묶음의 첫 문단이다 — 묶음 안에서 질문에 가까운 문단의 줄·발췌로 바꿔 준다
    #[test]
    fn note_hit_opens_at_the_matching_paragraph_inside_its_pack() {
        let t = tempfile::tempdir().unwrap();
        let paras: Vec<String> = (0..30).map(|i| format!("{i:02}번 메모 항목")).collect();
        let body = format!("---\n제목: x\n---\n{}", paras.join("\n\n"));
        std::fs::write(t.path().join("n.md"), &body).unwrap();
        // 앞머리 3줄 뒤 본문: 문단 i 는 파일의 3 + 2i 번째 줄(0부터)
        let hit = |anchor: &str| embed::Hit { app: "note", id: "n.md".into(), anchor: Some(anchor.into()), title: "n".into(), snippet: "00번 메모 항목".into(), when: "".into(), cos: 0.5 };
        let (line, snip) = refine_note_hit(Some(&Bigram), Some(t.path()), "17번 메모 항목", &hit("3"));
        assert_eq!(line, Some(3 + 2 * 17), "{snip}");
        assert_eq!(snip, "17번 메모 항목");
        // 묶음 자리가 없거나(글이 바뀜) 글을 못 읽으면 색인 값 그대로
        assert_eq!(refine_note_hit(Some(&Bigram), Some(t.path()), "17번", &hit("999")), (Some(999), "00번 메모 항목".to_string()));
        assert_eq!(refine_note_hit(Some(&Bigram), None, "17번", &hit("3")), (Some(3), "00번 메모 항목".to_string()));
        assert_eq!(refine_note_hit(None, Some(t.path()), "17번", &hit("3")), (Some(3), "00번 메모 항목".to_string()));
    }

    #[test]
    fn sense_in_doc_folds_chunks_of_one_long_unit_into_one_hit() {
        let long: String = (0..60).map(|i| format!("베어링 수명 하중 계산 {i} 문장입니다. ")).collect();
        assert!(long.chars().count() > 2 * embed::CHUNK_CHARS);
        let units = vec![embed::Unit { anchor: Some("c1".into()), text: long }, embed::Unit { anchor: Some("c2".into()), text: "베어링 수명 하중".into() }];
        let hits = sense_in_doc(&Bigram, "베어링 수명 하중", &units, 10);
        let mut anchors: Vec<_> = hits.iter().map(|h| h.0.anchor.clone().unwrap()).collect();
        anchors.sort();
        assert_eq!(anchors, ["c1", "c2"], "자리마다 하나씩");
    }

    fn fake(app: &'static str, wait_ms: u64, out: Outcome) -> Provider {
        Provider {
            app,
            run: Box::new(move || {
                std::thread::sleep(Duration::from_millis(wait_ms));
                out
            }),
        }
    }

    fn one_hit(app: &str) -> Vec<Value> {
        vec![json!({"uri": format!("ergo://{app}/x"), "app": app, "title": "t", "snippet": "", "when": ""})]
    }

    /// 시험(3단계 ③ 가짜 공급자): 느린 공급자는 '응답 없음', 나머지는 먼저 오고, 전체는 상한 근처에서 끝난다
    #[test]
    fn a_slow_provider_times_out_and_the_others_still_answer_first() {
        let parts = AtomicUsize::new(0);
        let started = Instant::now();
        let mut order: Vec<String> = vec![];
        let out = gather(
            vec![
                fake("note", 1500, Outcome::ok(one_hit("note"))), // 상한을 넘김
                fake("pad", 10, Outcome { status: "partial", message: Some("일부만".into()), items: one_hit("pad") }),
                fake("hub", 0, Outcome::ok(one_hit("hub"))),
                fake("hub2", 0, Outcome::fail("허브 자료 폴더를 정하지 않았어요")),
                fake("pad2", 20, Outcome::ok(vec![])),
            ],
            Duration::from_millis(250),
            |app, _| {
                parts.fetch_add(1, Ordering::SeqCst);
                order.push(app.to_string());
            },
        );
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(240) && took < Duration::from_millis(900), "상한 근처에서 끝나야 한다: {took:?}");
        let by = |a: &str| out.iter().find(|v| v["app"] == a).unwrap().clone();
        assert_eq!(by("note")["status"], "timeout");
        assert_eq!(by("note")["message"], NO_ANSWER);
        assert_eq!(by("note")["items"].as_array().unwrap().len(), 0, "늦은 답은 버린다");
        assert_eq!((by("pad")["status"].clone(), by("pad")["items"].as_array().unwrap().len()), (json!("partial"), 1));
        assert_eq!(by("hub")["status"], "ok");
        assert_eq!(by("hub2")["status"], "unset");
        assert_eq!(by("pad2")["status"], "ok");
        assert_eq!(parts.load(Ordering::SeqCst), 5, "공급자마다 한 번씩 부분 결과를 밀어 준다(늦은 쪽은 상한에서)");
        assert_eq!(order.last().map(String::as_str), Some("note"), "늦은 공급자는 맨 끝");
        assert_eq!(out.iter().map(|v| v["app"].as_str().unwrap()).collect::<Vec<_>>(), ["note", "pad", "hub", "hub2", "pad2"], "목록은 넘긴 순서");
    }

    /// 공급자가 죽어도 그 공급자만 오류로 둔다
    #[test]
    fn a_panicking_provider_is_an_error_not_a_crash() {
        let boom = Provider { app: "hub", run: Box::new(|| panic!("시험용 패닉")) };
        let out = gather(vec![boom, fake("pad", 0, Outcome::ok(one_hit("pad")))], Duration::from_millis(500), |_, _| {});
        assert_eq!((out[0]["status"].clone(), out[1]["status"].clone()), (json!("error"), json!("ok")));
    }

    /// 전부 제때 오면 상한까지 기다리지 않는다
    #[test]
    fn it_returns_as_soon_as_everyone_answered() {
        let t = Instant::now();
        let out = gather(vec![fake("note", 5, Outcome::ok(vec![])), fake("pad", 5, Outcome::ok(vec![]))], Duration::from_secs(5), |_, _| {});
        assert!(t.elapsed() < Duration::from_millis(800));
        assert!(out.iter().all(|v| v["status"] == "ok"));
    }

    #[test]
    fn replies_reach_only_the_waiting_token_and_webview_once() {
        let w = SearchWaits::default();
        let rx = w.register("tok1", "tab-note");
        assert!(!w.deliver("tab-pad", &json!({"token": "tok1"})), "다른 웹뷰는 남의 칸에 못 답한다");
        assert!(!w.deliver("tab-note", &json!({"token": "other"})), "모르는 토큰은 버린다");
        assert!(!w.deliver("tab-note", &json!({"no": 1})));
        assert!(w.deliver("tab-note", &json!({"token": "tok1", "items": []})));
        assert_eq!(rx.recv_timeout(Duration::from_millis(100)).unwrap()["token"], "tok1");
        assert!(!w.deliver("tab-note", &json!({"token": "tok1"})), "한 번만");
    }

    #[test]
    fn note_reply_becomes_links_with_the_vault_and_bad_names_drop_out() {
        let reply = json!({"token": "t", "vault": "내 볼트", "items": [
            {"path": "설계/베어링 메모.md", "title": "베어링 메모", "snippet": "…하중…", "when": "2026-12-01"},
            {"path": "../밖.md", "title": "나쁜 경로", "snippet": "", "when": ""},
        ]});
        let o = note_outcome(&reply);
        assert_eq!(o.status, "ok");
        assert_eq!(o.items.len(), 1, "{:?}", o.items);
        let uri = o.items[0]["uri"].as_str().unwrap();
        assert!(uri.starts_with("ergo://note/") && uri.contains("vault="), "{uri}");
        assert!(matches!(links::parse(uri), Ok(Link::Note { vault: Some(v), .. }) if v == "내 볼트"));
        assert_eq!(note_outcome(&json!({"items": [], "note": "볼트가 열려 있지 않아요"})).status, "unset");
        assert_eq!(note_outcome(&json!({"items": [], "error": "깨짐"})).status, "error");
    }

    #[test]
    fn hub_lines_become_links_by_kind_and_unknown_kinds_drop_out() {
        let o = hub_outcome(Ok(vec![
            json!({"kind": "task", "id": "t20261205-143012-abcdef", "title": "발주", "snippet": "…", "when": "2026-12-05"}),
            json!({"kind": "weird", "id": "x", "title": "?", "snippet": "", "when": ""}),
        ]));
        assert_eq!(o.items.len(), 1, "{:?}", o.items);
        assert!(o.items[0]["uri"].as_str().unwrap().starts_with("ergo://hub/task/"));
        assert_eq!(hub_outcome(Err("허브 자료를 준비하지 못했습니다: x".into())).status, "error");
    }

    fn lex_item(app: &str, uri: &str) -> Value {
        json!({"uri": uri, "app": app, "title": "t", "snippet": "", "when": "", "via": "text"})
    }
    fn part(app: &str, status: &str, items: Vec<Value>) -> Value {
        json!({"app": app, "label": "", "status": status, "message": null, "items": items})
    }
    fn hit(app: &'static str, id: &str, anchor: Option<&str>, cos: f32) -> embed::Hit {
        embed::Hit { app, id: id.into(), anchor: anchor.map(Into::into), title: "제목".into(), snippet: "발췌".into(), when: "2026-12-01".into(), cos }
    }

    /// 뜻 줄을 글자 줄에 섞는다: 같은 문서는 한 줄(표지 both), 뜻만인 것은 sense, 글자만은 text. 패드는 영역이 달라도 같은 문서로 본다
    #[test]
    fn merge_marks_where_each_line_came_from_and_dedupes_by_document() {
        let mut ps = vec![
            part("note", "ok", vec![lex_item("note", "ergo://note/a.md?vault=V"), lex_item("note", "ergo://note/b.md?vault=V")]),
            part("pad", "ok", vec![lex_item("pad", "ergo://pad/x.odpad#r1")]),
            part("hub", "ok", vec![]),
        ];
        let sense = Sense {
            status: "ok",
            vault: Some("V".into()),
            hits: vec![hit("note", "c.md", None, 0.60), hit("note", "a.md", None, 0.50), hit("pad", "x.odpad", Some("r3"), 0.45), hit("hub", "task/t20261205-143012-abcdef", None, 0.40), hit("note", "z.md", None, 0.10)],
            ..Sense::default()
        };
        merge_sense(&mut ps, &sense);
        let via = |p: usize| ps[p]["items"].as_array().unwrap().iter().map(|i| (i["uri"].as_str().unwrap().to_string(), i["via"].as_str().unwrap().to_string())).collect::<Vec<_>>();
        let note = via(0);
        assert_eq!(note.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["both", "sense", "text"], "a: 0.7·0.8+0.3·1.0 = 0.86 > c: 0.7·1.0 > b: 0 — {note:?}");
        assert!(note[0].0.contains("a.md") && note[1].0.contains("c.md") && note[2].0.contains("b.md"), "{note:?}");
        assert_eq!(via(1), vec![("ergo://pad/x.odpad#r1".to_string(), "both".to_string())], "같은 문서의 다른 영역은 글자 줄 하나로(링크는 글자 쪽 영역)");
        let hub = via(2);
        assert_eq!(hub.len(), 1);
        assert!(hub[0].0.starts_with("ergo://hub/task/") && hub[0].1 == "sense");
        assert!(note.iter().all(|(u, _)| !u.contains("z.md")), "문턱 아래 뜻-only 는 없다");
        // 뜻으로 가져온 줄은 글자 찾기와 같은 링크 규칙을 거친다(볼트 이름이 붙는다)
        assert!(note[1].0.contains("vault=V"));
    }

    #[test]
    fn merge_skips_unset_and_flags_a_late_lexical_provider_but_keeps_an_error_reason() {
        let mut ps = vec![part("note", "timeout", vec![]), part("pad", "unset", vec![]), part("hub", "ok", vec![])];
        let hits: Vec<embed::Hit> = (0..5).map(|i| hit("hub", &format!("memo/n-{i}x"), None, 0.9 - i as f32 * 0.01)).chain([hit("pad", "p.odpad", None, 0.8), hit("note", "a.md", None, 0.7)]).collect();
        merge_sense(&mut ps, &Sense { status: "ok", hits, ..Sense::default() });
        assert_eq!(ps[2]["items"].as_array().unwrap().len(), 5);
        assert_eq!(ps[1]["items"].as_array().unwrap().len(), 0, "자리 미설정 앱에는 뜻 줄을 안 넣는다");
        assert_eq!(ps[1]["status"], "unset");
        assert_eq!((ps[0]["status"].clone(), ps[0]["items"].as_array().unwrap().len()), (json!("partial"), 1), "글자 찾기가 늦으면 뜻으로 찾은 것만이라고 알린다");
        assert!(ps[0]["message"].as_str().unwrap().contains("뜻으로"));
        assert_eq!(ps[2]["status"], "ok");
        // 글자 찾기가 오류였으면 그 까닭을 덮지 않는다(R0740 결함 찾기 8)
        let mut ps = vec![part("note", "error", vec![])];
        ps[0]["message"] = json!("볼트 색인이 깨졌어요");
        merge_sense(&mut ps, &Sense { status: "ok", hits: vec![hit("note", "a.md", None, 0.7)], ..Sense::default() });
        assert_eq!((ps[0]["status"].clone(), ps[0]["message"].clone(), ps[0]["items"].as_array().unwrap().len()), (json!("error"), json!("볼트 색인이 깨졌어요"), 1));
    }

    /// 결함 찾기 1(R0740): 글자 줄은 하나도 빠지지 않고(기준과 같은 줄·같은 limit), 뜻만 맞은 줄은 앱마다 따로 몫으로 더하며 넘으면 개수를 알린다
    #[test]
    fn merge_never_drops_a_lexical_row_and_gives_sense_only_rows_their_own_quota() {
        let limit = 30;
        let lex: Vec<Value> = (0..limit).map(|i| lex_item("note", &format!("ergo://note/t{i}.md?vault=V"))).collect();
        let mut ps = vec![part("note", "ok", lex), part("pad", "ok", vec![]), part("hub", "ok", vec![])];
        // 뜻 쪽 점수가 모두 글자 줄보다 높다 — 옛 코드는 limit 에서 자르며 글자 줄을 밀어냈다
        let hits: Vec<embed::Hit> = (0..25).map(|i| hit("note", &format!("s{i}.md"), None, 0.9 - i as f32 * 0.01)).collect();
        merge_sense(&mut ps, &Sense { status: "ok", vault: Some("V".into()), hits, ..Sense::default() });
        let items = ps[0]["items"].as_array().unwrap();
        let by = |v: &str| items.iter().filter(|i| i["via"] == v).count();
        assert_eq!((by("text") + by("both"), by("sense")), (limit, SENSE_ONLY_MAX), "글자 줄 {limit}개 모두 + 뜻만 {SENSE_ONLY_MAX}개");
        assert_eq!(ps[0]["more"], json!(15), "넘친 뜻 줄 수");
        assert!(ps[1].get("more").is_none() && ps[2].get("more").is_none());
        // 뜻 줄이 몫 안이면 more 가 없다
        let mut ps = vec![part("note", "ok", vec![])];
        merge_sense(&mut ps, &Sense { status: "ok", hits: vec![hit("note", "a.md", None, 0.7)], ..Sense::default() });
        assert!(ps[0].get("more").is_none());
    }

    #[test]
    fn sense_only_hub_ids_that_are_not_links_drop_out_and_json_carries_the_status() {
        let mut ps = vec![part("hub", "ok", vec![])];
        let sense = Sense { status: "partial", message: Some("읽는 중".into()), hits: vec![hit("hub", "weird/x", None, 0.9), hit("hub", "no-slash", None, 0.8)], files: 10, indexed: 4, ..Sense::default() };
        merge_sense(&mut ps, &sense);
        assert!(ps[0]["items"].as_array().unwrap().is_empty());
        let j = sense.json();
        assert_eq!((j["status"].clone(), j["files"].clone(), j["indexed"].clone(), j["hits"].clone()), (json!("partial"), json!(10), json!(4), json!(2)));
    }

    /// 결함 찾기 5·6·10: 상태 문구
    #[test]
    fn sense_status_words_the_index_state() {
        let p = embed::Progress::default();
        assert_eq!(sense_status(&p).0, "partial", "목록을 아직 못 본 처음 상태는 읽는 중");
        let p = embed::Progress { listed: true, files: 10, indexed: 4, ..Default::default() };
        let (st, m) = sense_status(&p);
        assert_eq!(st, "partial");
        assert!(m.unwrap().contains("4/10"));
        let p = embed::Progress { listed: true, files: 10, indexed: 8, unreadable: 2, ..Default::default() };
        assert_eq!(sense_status(&p), ("ok", Some("2개 못 읽었어요".to_string())), "못 읽은 것은 안내만 하고 읽는 중에 머물지 않는다");
        let p = embed::Progress { listed: true, files: 20_000, indexed: 20_000, limited: vec![("note", 20_000)], ..Default::default() };
        let (st, m) = sense_status(&p);
        assert_eq!(st, "partial");
        assert_eq!(m.as_deref(), Some("일부만(노트 20000개까지)"));
        let p = embed::Progress { listed: true, files: 3, indexed: 3, ..Default::default() };
        assert_eq!(sense_status(&p), ("ok", None));
    }

    #[test]
    fn day_formats_unix_seconds() {
        assert_eq!(day(0), "");
        assert_eq!(day(1_800_000_000), "2027-01-15");
        assert_eq!(day(951_782_400), "2000-02-29");
    }

    /// 공급자가 거대한 제목·발췌·건수를 보내도 껍데기가 한 번 더 자른다(결함 찾기 1회차 4)
    #[test]
    fn the_shell_clips_giant_titles_snippets_and_counts_again() {
        let big = "가".repeat(50_000);
        let items: Vec<Value> = (0..250).map(|i| json!({"path": format!("n{i}.md"), "title": big, "snippet": big, "when": big})).collect();
        let o = note_outcome(&json!({"items": items, "vault": "v"}));
        assert_eq!(o.items.len(), ITEMS_MAX);
        let one = &o.items[0];
        assert!(one["title"].as_str().unwrap().chars().count() <= TITLE_MAX + 1);
        assert!(one["snippet"].as_str().unwrap().chars().count() <= SNIPPET_MAX + 1);
        assert!(one["when"].as_str().unwrap().chars().count() <= 33);
        let hub = hub_outcome(Ok(vec![json!({"kind": "task", "id": "t1", "title": big, "snippet": big, "when": ""})]));
        assert!(hub.items[0]["title"].as_str().unwrap().chars().count() <= TITLE_MAX + 1);
    }
}
