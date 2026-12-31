//! 교재 판의 Rust 쪽 연결(교재 팩 설계서 S2): 설치된 정상 BOOK 팩의 색인을 쥐고(`Books`), `ergobook` 주소를 응답하고(`handle`), 명령 넷(`book_index`·`book_state_get`·`book_state_set`·`book_status`)의 몸을 둔다.
//! 순수 부분은 `book_serve`(색인·응답·테마)·`book_state`(진도 파일)에 있고 여기는 tauri·팩 폴더에 붙이는 겉이다. 노트 `html_view.rs`(541efa3)의 `handle`·`source_of` 를 같은 꼴로 옮겼다 — 볼트 토큰 대신 설치된 팩의 색인을 쓴다.
//! 색인은 정상(서명·files 대조 통과) 팩의 서명된 `books.json` 만 읽고(`book_serve::read_pack_books`), 팩을 넣거나 뺀 뒤에는 화면이 `book_index` 로 다시 만든다. 응답이 실패하면 색인을 한 번 다시 만들어 본다(팩이 바뀐 직후).

use crate::book_serve::{self, BookIndex};
use crate::book_state;
use crate::calc_serve::{self, ScreenEntry};
use pad_sel::{Manifest, pack::PackStore};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

/// 교재 판 상태 — 팩 폴더(읽기만)·진도 파일 폴더·색인 캐시.
pub struct Books {
    store: PackStore,
    state_dir: PathBuf,
    cache: Mutex<Option<(Arc<BookIndex>, Stamp)>>,
    /// 진도 읽고 쓰기를 한 줄로(두 창이 같이 써도 서로 덮지 않게)
    write: Mutex<()>,
    /// 색인을 만든 횟수(시험·점검용)와 마지막으로 만든 때 — 404·409 응답이 색인을 다시 만드는 걸 `gap` 에 한 번으로 묶는다
    builds: AtomicU64,
    built_at: Mutex<Option<Instant>>,
    gap: Mutex<Duration>,
}

/// 팩 폴더의 겉모습(루트 폴더·팩마다 `pack.json`·서명 파일의 수정 시각과 크기) — 파일 내용을 읽지 않아 값이 싸다. 팩을 넣거나 빼거나 바꾸면(폴더 이름 바꾸기로 교체) 달라진다.
type Stamp = Vec<(String, Option<(Option<SystemTime>, u64)>)>;

/// 팩 하나 안 파일을 훑는 상한(파일 수) — 괴상한 팩이 판정마다 폴더 트리를 오래 훑게 하지 않는다. `[AI 제안]`: 교재 팩은 수십 개 파일이라 넉넉하다. 넘으면 나머지는 훑지 않는다(그 파일 변경은 `read_verified` 가 쓸 때 막는다).
const STAMP_MAX_FILES: usize = 4096;

fn stamp_files(dir: &Path, rel: &str, out: &mut Stamp, budget: &mut usize) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = e.file_type() else { continue };
        let name = format!("{rel}/{}", e.file_name().to_string_lossy());
        if kind.is_dir() {
            stamp_files(&e.path(), &name, out, budget);
        } else if kind.is_file() && *budget > 0 {
            *budget -= 1;
            out.push((name, file_stamp(&e.path())));
        }
    }
}

fn file_stamp(p: &Path) -> Option<(Option<SystemTime>, u64)> {
    std::fs::metadata(p).ok().map(|m| (m.modified().ok(), m.len()))
}

/// 404·409 응답이 색인을 다시 만들 수 있는 최소 간격 — 없는 장·바뀐 파일을 계속 두드리는 틀 안 스크립트가 모든 팩의 sha256 을 되풀이해 계산하게 하지 못한다.
pub const REFRESH_GAP: Duration = Duration::from_secs(2);

impl Books {
    pub fn new(store: PackStore, state_dir: PathBuf) -> Self {
        Self { store, state_dir, cache: Mutex::new(None), write: Mutex::new(()), builds: AtomicU64::new(0), built_at: Mutex::new(None), gap: Mutex::new(REFRESH_GAP) }
    }

    fn stamp(&self) -> Stamp {
        let root = self.store.root();
        let mut v: Stamp = vec![(String::new(), file_stamp(root))];
        let mut budget = STAMP_MAX_FILES;
        for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            for f in ["pack.json", "pack.json.minisig"] {
                v.push((format!("{name}/{f}"), file_stamp(&e.path().join(f))));
            }
            // 장 파일 같은 팩 안 파일도(수정 시각·크기) — 팩 폴더 안에서 파일만 바뀌어도(`pack.json` 은 그대로) 다음 판정이 알아챈다(2회차 4번)
            stamp_files(&e.path(), &name, &mut v, &mut budget);
        }
        v.sort();
        v
    }

    /// 정상 팩들의 교재 색인을 새로 만든다(팩 폴더 대조 — 서명·files).
    fn build(&self) -> BookIndex {
        self.builds.fetch_add(1, Ordering::Relaxed);
        *self.built_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        let mut index = BookIndex::default();
        for pack in self.store.scan(&Manifest::wasm_host()).into_iter().filter(|p| p.is_ok()) {
            let Some(meta) = pack.meta.as_ref() else { continue };
            let rows: BTreeMap<String, (u64, String)> = meta.files.iter().map(|r| (r.path.clone(), (r.bytes, r.sha256.clone()))).collect();
            for s in &meta.screens {
                let Some((bytes, sha256)) = rows.get(&s.entry).cloned() else { continue };
                index.screens.push(ScreenEntry { pack: pack.name.clone(), version: meta.version.clone(), root: pack.dir.clone(), screen: s.clone(), bytes, sha256 });
            }
            match book_serve::read_pack_books(&pack.name, &meta.version, &pack.dir, &rows) {
                Ok(Some(p)) => index.packs.push(p),
                Ok(None) => {}
                Err(why) => index.problems.push(why),
            }
        }
        index
    }

    /// 계산기 화면 주소의 응답 — 404·409 는 교재와 같은 규칙으로 색인을 한 번 다시 만들어 본다.
    pub fn respond_calc(&self, path: &str, query: &str) -> book_serve::Reply {
        let first = calc_serve::respond(&self.index(false).screens, path, query);
        if !matches!(first.status, 404 | 409) || !self.refresh_due() {
            return first;
        }
        calc_serve::respond(&self.index(true).screens, path, query)
    }

    /// 메뉴를 만드는 계산기 화면 목록. 팩 폴더 겉모습이 그대로면 색인을 다시 만들지 않는다.
    pub fn calc_screens(&self) -> Value {
        calc_serve::list(&self.index_for_status().screens, &scheme_base(calc_serve::SCHEME))
    }

    /// `refresh` 면 새로 만들어 캐시를 바꾼다. 아니면 캐시(없으면 만든다).
    pub fn index(&self, refresh: bool) -> Arc<BookIndex> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if refresh || cache.is_none() {
            let stamp = self.stamp(); // 만들기 전에 잰다 — 만드는 사이 폴더가 바뀌면 다음 판정이 알아챈다
            *cache = Some((Arc::new(self.build()), stamp));
        }
        cache.as_ref().map(|(i, _)| Arc::clone(i)).expect("방금 채움")
    }

    /// 판정(`status`)용 색인: 팩 폴더 겉모습이 그대로면 캐시를 쓰고, 달라졌을 때만 다시 만든다 — 문서의 인용 영역마다 부르는 길이 팩 전체 서명·files 대조를 되풀이하지 않게(F9).
    /// 파일 내용은 쓸 때마다(`read_verified`) 서명된 sha256 과 대조하니 여기서 다시 해시하지 않아도 변조는 막힌다.
    fn index_for_status(&self) -> Arc<BookIndex> {
        let now = self.stamp();
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((i, was)) = cache.as_ref()
            && *was == now
        {
            return Arc::clone(i);
        }
        let index = Arc::new(self.build());
        *cache = Some((Arc::clone(&index), now));
        index
    }

    /// 색인을 만든 횟수(시험·점검용)
    pub fn builds(&self) -> u64 {
        self.builds.load(Ordering::Relaxed)
    }

    /// (시험) 404·409 가 색인을 다시 만드는 최소 간격을 바꾼다
    pub fn set_refresh_gap(&self, gap: Duration) {
        *self.gap.lock().unwrap_or_else(PoisonError::into_inner) = gap;
    }

    /// 주소 응답: 캐시로 먼저 답한다. 404·409(팩을 막 바꿨을 수 있는 경우)만, 마지막으로 색인을 만든 지 `gap` 이 지났을 때 한 번 다시 만들어 본다.
    /// 400·403·413 은 색인이 달라진다고 달라질 답이 아니라 다시 만들지 않는다 — 틀 안 스크립트가 잘못된 주소를 두드려 모든 팩의 sha256 계산을 시키지 못하게(M3).
    pub fn respond(&self, path: &str, query: &str, src: &str) -> book_serve::Reply {
        let first = book_serve::respond(&self.index(false), path, query, src);
        if !matches!(first.status, 404 | 409) || !self.refresh_due() {
            return first;
        }
        book_serve::respond(&self.index(true), path, query, src)
    }

    fn refresh_due(&self) -> bool {
        let gap = *self.gap.lock().unwrap_or_else(PoisonError::into_inner);
        self.built_at.lock().unwrap_or_else(PoisonError::into_inner).is_none_or(|t| t.elapsed() >= gap)
    }

    pub fn state_get(&self) -> Value {
        let _one = self.write.lock().unwrap_or_else(PoisonError::into_inner);
        book_state::load(&self.state_dir)
    }

    /// 화면 명령(`book_state_set`)의 몸: `step` 은 None=그대로, Some("")=지움, Some(글)=기록 — JSON null 은 생략과 같아 지우는 표시로 못 쓴다(serde 가 `Option` 의 null 을 None 으로 읽는다).
    pub fn state_set(&self, key: &str, opened: Option<u64>, step: Option<&str>, seen: Option<bool>, opening: Option<bool>) -> Result<Value, String> {
        let _one = self.write.lock().unwrap_or_else(PoisonError::into_inner);
        book_state::update(&self.state_dir, key, opened, step.map(|s| if s.is_empty() { None } else { Some(s) }), seen, opening)
    }

    /// 장 하나의 판정(인용이 쓴다, 설계서 4-5): `{state: "same"|"changed"|"missing"}` + 요청에 따라 앵커 판정·인용 자료. 팩 목록을 읽지 못하면 호출한 명령이 오류로 답한다.
    /// `same` = 설치됨·sha256 같음, `changed` = 설치됨·sha256 다름(`sha256` 은 지금 판의 값), `missing` = 팩이 없거나 그 책·장이 없음.
    /// `anchors` 를 주면 지금 판 `cite.json` 에 그 앵커가 있는지 `{present, missing, alias}` 로 더한다(`alias` = 사라진 옛 id → 지금 id, `cite.json` 의 선택 키 `aliases` 로). `with_cite` 면 `cite.json` 본문을 `cite` 로 싣는다(인용 대화상자용).
    pub fn status(&self, pack: &str, book: &str, chapter: &str, sha256: Option<&str>, anchors: &[String], with_cite: bool) -> Value {
        Self::status_in(&self.index_for_status(), pack, book, chapter, sha256, anchors, with_cite)
    }

    /// `status` 의 판정 몸 — 색인을 받아 판정한다(화면 시험 서버가 합친 색인으로도 쓴다).
    pub fn status_in(index: &BookIndex, pack: &str, book: &str, chapter: &str, sha256: Option<&str>, anchors: &[String], with_cite: bool) -> Value {
        let Some((p, c)) = index.find(pack, book, chapter) else { return json!({"state": "missing"}) };
        let mut out = json!({"state": if sha256.is_none_or(|s| s == c.sha256) { "same" } else { "changed" }, "sha256": c.sha256, "version": p.version});
        if anchors.is_empty() && !with_cite {
            return out;
        }
        match Self::read_cite(p, c) {
            Ok(cite) => {
                if !anchors.is_empty() {
                    out["anchors"] = anchor_check(&cite, anchors);
                }
                if with_cite {
                    out["cite"] = cite;
                }
            }
            Err(why) => out["cite_error"] = json!(why),
        }
        out
    }

    /// 장의 `cite.json` 을 서명된 `files` 행과 대조해 읽는다(없으면 이유 글).
    fn read_cite(p: &book_serve::PackBooks, c: &book_serve::Chapter) -> Result<Value, String> {
        let (Some(rel), Some((bytes, sha))) = (&c.cite, &c.cite_sig) else { return Err("이 장에는 인용 자료가 없어요".into()) };
        let raw = book_serve::read_verified(&p.root, rel, *bytes, sha, book_serve::MAX_CITE_BYTES).map_err(|e| format!("인용 자료를 읽지 못했어요({e:?})"))?;
        serde_json::from_slice(&raw).map_err(|e| format!("인용 자료가 올바르지 않아요: {e}"))
    }
}

/// 요청한 앵커가 지금 `cite.json` 에 있는지: `{present: [...], missing: [...], alias: {옛: 지금}}`. `aliases`(옛 id → 지금 id)가 가리키는 지금 id 가 실제로 있을 때만 alias 로 인정한다.
fn anchor_check(cite: &Value, wanted: &[String]) -> Value {
    let ids: std::collections::BTreeSet<&str> = cite["anchors"].as_array().map(|a| a.iter().filter_map(|x| x["id"].as_str()).collect()).unwrap_or_default();
    let (mut present, mut missing, mut alias) = (Vec::new(), Vec::new(), serde_json::Map::new());
    for w in wanted {
        if ids.contains(w.as_str()) {
            present.push(json!(w));
        } else if let Some(now) = cite["aliases"][w.as_str()].as_str().filter(|n| ids.contains(n)) {
            alias.insert(w.clone(), json!(now));
        } else {
            missing.push(json!(w));
        }
    }
    json!({"present": present, "missing": missing, "alias": alias})
}

/// 윈도(WebView2)는 사용자 정의 체계를 `http://<체계>.localhost/…` 로 부르고 그 밖은 `<체계>://localhost/…` — 화면이 틀 주소를 만들 때 쓴다(노트 `ergohtml` 과 같은 규칙).
pub fn frame_base() -> String {
    scheme_base(book_serve::SCHEME)
}

fn scheme_base(scheme: &str) -> String {
    if cfg!(windows) { format!("http://{scheme}.localhost/") } else { format!("{scheme}://localhost/") }
}

/// 문서 자신의 출처를 CSP 출처 표현으로: 맞춤 체계(`ergobook://localhost`)는 체계만, 윈도의 `http://ergobook.localhost` 는 그대로(노트 `html_view::source_of` 와 같다)
fn source_of(uri: &tauri::http::Uri) -> String {
    match uri.scheme_str() {
        Some(s) if s == book_serve::SCHEME => format!("{}:", book_serve::SCHEME),
        Some(s) => format!("{s}://{}", uri.authority().map_or("", |a| a.as_str())),
        None => format!("{}:", book_serve::SCHEME),
    }
}

/// `ergobook` 주소 처리기(노트 `html_view::handle` 과 같은 꼴) — 파일을 읽고 sha256 을 대조하니 화면 스레드를 막지 않게 blocking 풀에서 돈다.
pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    let src = source_of(req.uri());
    serve(ctx, req, responder, move |books, path, query| books.respond(path, query, &src));
}

/// `ergocalc` 주소 처리기(R0768)
pub fn handle_calc<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    serve(ctx, req, responder, |books, path, query| books.respond_calc(path, query));
}

fn serve<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder, answer: impl FnOnce(&Books, &str, &str) -> book_serve::Reply + Send + 'static) {
    let app = ctx.app_handle().clone();
    let (path, query) = (req.uri().path().to_string(), req.uri().query().unwrap_or("").to_string());
    tauri::async_runtime::spawn_blocking(move || { // 요청마다 새 스레드를 만들지 않고 blocking 풀을 쓴다
        let r = answer(&app.state::<Books>(), &path, &query);
        let mut b = tauri::http::Response::builder().status(r.status);
        for (k, v) in r.headers {
            b = b.header(k, v);
        }
        responder.respond(b.body(r.body).unwrap_or_else(|_| tauri::http::Response::new(Vec::new())));
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::book_serve::{Book, Chapter, PackBooks};

    /// 지어낸 작은 인용 자료 하나를 임시 폴더에 두고, 그것을 가리키는 색인을 손으로 만든다(서명 팩 없이 `status_in` 의 몸만 본다).
    fn index_with(cite: &str, sig_sha: Option<String>) -> (BookIndex, tempfile::TempDir) {
        // 시험마다 자기 폴더(끝나면 지워짐) — 한 폴더를 나눠 쓰면 함께 도는 시험이 서로의 파일을 지운다.
        let dir = tempfile::tempdir().expect("임시 폴더");
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join("app/books/b")).expect("폴더");
        std::fs::write(root.join("app/books/b/c1.cite.json"), cite).expect("쓰기");
        let sha = sig_sha.unwrap_or_else(|| book_serve::sha256_hex(cite.as_bytes()));
        let ch = Chapter { id: "c1".into(), title: "표본".into(), file: "app/books/b/c1.html".into(), sha256: "ab".repeat(32), bytes: 1, bg: None, cite: Some("app/books/b/c1.cite.json".into()), cite_sig: Some((cite.len() as u64, sha)) };
        let pack = PackBooks { pack: "P".into(), version: "v1".into(), root, books: vec![Book { id: "b".into(), title: "책".into(), kind: "book".into(), chapters: vec![ch] }] };
        (BookIndex { packs: vec![pack], problems: vec![], screens: vec![] }, dir)
    }

    const CITE: &str = r#"{"v":1,"anchors":[{"id":"step1"},{"id":"step9"},{"id":"eq-a"}],"aliases":{"step4":"step9","gone":"nowhere"}}"#;

    fn want(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn anchors_are_present_aliased_or_missing_and_a_bogus_alias_does_not_count() {
        let (idx, _dir) = index_with(CITE, None);
        let r = Books::status_in(&idx, "P", "b", "c1", Some(&"ab".repeat(32)), &want(&["step1", "step4", "gone", "zzz"]), false);
        assert_eq!(r["state"], "same");
        assert_eq!(r["anchors"], json!({"present": ["step1"], "missing": ["gone", "zzz"], "alias": {"step4": "step9"}}));
        assert!(r.get("cite").is_none(), "요청하지 않으면 본문을 싣지 않는다");
        let r = Books::status_in(&idx, "P", "b", "c1", Some(&"cd".repeat(32)), &[], true);
        assert_eq!((r["state"].as_str(), r["cite"]["v"].as_u64()), (Some("changed"), Some(1)));
        assert!(r.get("anchors").is_none());
        assert_eq!(Books::status_in(&idx, "P", "b", "zz", None, &[], true)["state"], "missing");
        assert!(Books::status_in(&idx, "P", "b", "c1", None, &[], false).get("cite_error").is_none(), "요청 없으면 파일을 읽지도 않는다");
    }

    #[test]
    fn a_cite_file_that_does_not_match_its_signed_row_is_not_read() {
        let (idx, _dir) = index_with(CITE, Some("00".repeat(32)));
        let r = Books::status_in(&idx, "P", "b", "c1", None, &want(&["step1"]), true);
        assert_eq!(r["state"], "same", "장 자체 판정은 그대로");
        assert!(r["cite_error"].as_str().is_some_and(|e| e.contains("읽지 못했어요")), "{r}");
        assert!(r.get("cite").is_none() && r.get("anchors").is_none());
        // 깨진 JSON 도 이유 글로 답한다
        let (idx, _dir) = index_with("{깨짐", None);
        assert!(Books::status_in(&idx, "P", "b", "c1", None, &[], true)["cite_error"].as_str().is_some_and(|e| e.contains("올바르지")));
        // 인용 자료가 없는 장
        let mut idx = idx;
        idx.packs[0].books[0].chapters[0].cite = None;
        assert!(Books::status_in(&idx, "P", "b", "c1", None, &[], true)["cite_error"].is_string());
    }
}
