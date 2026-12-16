//! 패드 앱의 문서 상태와 명령 본체. Tauri 를 쓰지 않으므로 창 없이 시험한다(명령 연결은 pad-plugin).
//! 편집은 모두 Rust op → `Engine`(undo/redo 스택 하나) → op 저널을 거친다(design-plan 1.3·2.2·8.6).
//! 수식 영역의 정본은 패드 선형 문법 글이고, 화면(MathLive)에는 영역마다 `latex`(AST → LaTeX)를 보내며
//! 화면이 돌려준 LaTeX 는 `latex_to_source` 로 글이 된 뒤 `set_source` op 하나로만 들어온다(design-plan 8.1·8.6).
//! 글 영역의 정본은 body(ProseMirror JSON)이고, 화면(ProseMirror)이 확정(blur)할 때 `set_body` op 하나로만 들어온다(3단계).
//! PDF 내보내기: 이 파일은 인쇄용 요약(`print_snapshot`)·경로 검사·준비 신호(`PrintWaits`)까지, 숨은 창과 PrintToPdf 는 print.rs.
//! 범위 밖: `.assets/`, Python 보조, 쪽 머리글·번호·목차, 글 안 인라인 수식, 모르는 영역 편집 — 후속 단계.
// unsafe 는 held.rs(계산서 파일을 핸들로 쥐고 지우는 Windows API 호출)에서만 허용한다.
#![deny(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bound;
mod docexport;
mod extras;
mod dxf;
mod fileio;
mod image;
mod held;
mod mcdx;
pub mod mysel;
mod odsel;
mod project;
mod registry;
pub mod scenes;
mod sym;
mod userfunc;
mod workbench;
pub mod template;
pub mod trust;
pub mod watch;
#[cfg(test)]
mod ext_hook_tests;

pub use project::{dropped_docs, project_calc};
pub use registry::{IncludeJob, IncludeOpen, IncludeStep, XrefSource};
pub use sym::{DocSym, SymHost, results_path, write_results};
pub use userfunc::UserFuncHost;
pub use workbench::{PreviewJob, WorkbenchJob};
pub use extras::{Extras, ExtrasPlan};
pub use bound::{BOOKS_LINE, CODE_RUNS_LINE, PackHost, PackImport, SELF_USE_LINE};
#[cfg(feature = "py-oracle")]
pub use pad_sel::bound::BoundSelector;
use held::Held;
use pad_core::selector_extras::{compat_input, compat_reply, partial_input, partial_reply};
use pad_core::{
    Document, EditOp, Engine, Environment, Evaluation, RegionBody, Section, SectionKind, SelectorEngine, SymbolicEngine, Validity, Value,
};
use pad_file::Journal;
use pad_file::looks::{Looks, region_format_json};
use pad_file::opjson::{each_region, fresh_id, parse_op};
use pad_parse::{Kind, Name, latex_to_text, parse, to_latex};
use pad_units::{ResultFormat, UnitTable};
use rayon::{ThreadPool, ThreadPoolBuilder};
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, mpsc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 계산 스레드의 스택 크기 `[사용자 2026-11-04]` (design-plan 3.5: 평가 스레드 큰 스택 64 MB).
const COMPUTE_STACK: usize = 64 * 1024 * 1024;

/// 모든 엔진 계산이 도는 풀: 스레드마다 `COMPUTE_STACK`, 스레드 수는 코어 수 − 1(최소 1) (design-plan 3.5).
/// 호출 스레드(창·명령 스레드)의 작은 스택에서 계산하지 않도록 `install` 로만 부른다.
fn on_pool<R: Send>(f: impl FnOnce() -> R + Send) -> Result<R, String> {
    static POOL: OnceLock<Result<ThreadPool, String>> = OnceLock::new();
    let pool = POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        ThreadPoolBuilder::new()
            .num_threads(cores.saturating_sub(1).max(1))
            .stack_size(COMPUTE_STACK)
            .thread_name(|i| format!("pad-compute-{i}"))
            .build()
            .map_err(|e| format!("계산 스레드를 만들지 못했습니다: {e}"))
    });
    pool.as_ref().map(|p| p.install(f)).map_err(Clone::clone)
}

/// 열려 있는 문서: 엔진(문서·undo/redo·결과), 저장 경로(새 문서는 없음), 저널.
struct Open {
    /// 앱에서 만든 문서 또는 신뢰한 Rust 호출자가 연 문서. 외부 열기·복구에는 부여하지 않는다.
    local_trust: bool,
    /// 신뢰받지 못한 채 '다른 이름으로 저장'된 문서: 저장 위치가 신뢰 폴더여도 사용자가 '신뢰'를 누르기 전에는 신뢰하지 않는다.
    held: bool,
    /// 이 문서가 기호 엔진에 물은 요청 키(옆 파일에는 이 문서 몫만 쓴다).
    view: Arc<DocSym>,
    engine: Engine,
    /// 실제 경로(정규화한 것) - 읽기·쓰기·저널이 쓴다.
    path: Option<PathBuf>,
    /// 표시 경로: 사용자가 고른 글자 그대로(`\\?\` 만 뗌). 화면의 제목·탭 경로와 창 틀 상태의 탭이 쓴다. `path` 가 있을 때만 있다.
    shown: Option<String>,
    /// 처음 편집할 때 시작한다(바탕 = 그 시점 문서). 저장·닫기 때 지운다.
    journal: Option<Journal>,
    /// 경로 없는 문서의 저널 파일(앱 데이터 폴더). 처음 정해지면 그대로 쓴다.
    scratch: Option<PathBuf>,
    /// 마지막 저장(또는 열기) 뒤 편집 걸음: op·redo +1, undo −1.
    steps: i64,
    /// 저장된 상태의 걸음 수. 새 op 가 그 상태를 redo 에서 지우면 `None`(다시는 깨끗해질 수 없다).
    clean_at: Option<i64>,
    /// 저널 덧붙이기 실패 뒤 되돌리기까지 실패해 문서와 저널이 어긋난 문서의 안내 글. 있으면 편집·저장을 거절한다(닫기·다른 이름으로 저장은 가능).
    locked: Option<String>,
    /// 화면에 보낸 응답(update)마다 하나씩 올라가는 번호. 늦게 도착한 낡은 응답을 화면이 알아보게 한다(요약은 지금 번호를 싣는다).
    seq: AtomicU64,
    /// 경로 없는 문서(서식에서 연 것)의 그림 자산 원본 서식 경로. 첫 저장의 자산 복사 원본으로만 쓰고, 저장하면 비운다.
    asset_src: Option<PathBuf>,
    /// 열 때(또는 마지막으로 저장했을 때) `path` 파일의 지문. 저장 직전에 다시 재서 다르면 바깥 프로그램이 바꾼 것이다. 파일이 없었으면 `None`.
    disk: Option<DiskPrint>,
}

/// 파일 내용 지문(길이, 해시). mtime 은 같은 초 안 덮기·시각 보존 복사를 놓치므로 쓰지 않는다.
/// shortcut: 표준 라이브러리 해시(SipHash) — 악의적 충돌은 막지 못하지만 이 용도(우연한 바깥 변경)엔 충분. 문서가 수십 MiB 를 넘으면 읽기 비용이 문제다.
type DiskPrint = (usize, u64);

/// 바이트의 지문. 열 때는 실제로 읽은 글, 저장 때는 실제로 쓴 글에서 잡는다(파일을 따로 다시 읽지 않는다 — 그 사이 바깥 변경을 정상 기준으로 삼지 않게).
fn print_of(bytes: &[u8]) -> DiskPrint {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    h.write(bytes);
    (bytes.len(), h.finish())
}

/// 파일을 읽어 문서와 지문을 함께 돌려준다(`pad_file::read` 와 같은 글, 같은 오류).
fn read_doc(path: &Path) -> pad_file::Result<(Document, Vec<pad_file::Warning>, DiskPrint)> {
    doc_of_text(&fs::read_to_string(path)?)
}

/// 이미 읽은 글에서 문서와 지문을 만든다(include '열기'는 검증한 핸들에서 읽은 글로 연다 — 경로를 다시 열지 않는다).
fn doc_of_text(text: &str) -> pad_file::Result<(Document, Vec<pad_file::Warning>, DiskPrint)> {
    let (doc, warnings) = pad_file::from_str(text)?;
    Ok((doc, warnings, print_of(text.as_bytes())))
}

/// 저널 복구로 연 문서의 기준 지문. 파일이 저널 바탕과 같은 문서면 파일 그대로(복구 전에 안 바뀜),
/// 다르면(복구 전에 바깥이 바꿨거나 못 읽음) 바탕 글의 지문 — 파일과 달라서 첫 저장 때 한 번 묻는다. 파일이 없으면 `None`.
/// 한계: 복구 직후 저널이 복구본으로 다시 시작되므로, 복구한 문서를 저장 없이 또 복구하면 바탕이 복구본이라 파일이 안 바뀌었어도 한 번 묻는다(보수적).
fn recovered_print(path: &Path, base: &str) -> Option<DiskPrint> {
    match fs::read_to_string(path) {
        Ok(text) => {
            let same = matches!((pad_file::from_str(&text), pad_file::from_str(base)), (Ok((a, _)), Ok((b, _))) if a == b);
            Some(print_of(if same { text.as_bytes() } else { base.as_bytes() }))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(print_of(base.as_bytes())),
    }
}

// 시험용 틈: 열기(`opened`, 읽은 뒤)·저장(`saved`, 쓴 뒤)·`commit`(교체 직전)에서 시험이 바깥 변경을 끼워 넣는다.
#[cfg(test)]
type TestHook = (&'static str, Box<dyn Fn(&Path)>);
#[cfg(test)]
thread_local! {
    static HOOK: std::cell::RefCell<Option<TestHook>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
fn hook(at: &str, path: &Path) {
    HOOK.with(|h| {
        if let Some((name, f)) = &*h.borrow()
            && *name == at
        {
            f(path);
        }
    });
}
#[cfg(not(test))]
fn hook(_: &str, _: &Path) {}

impl Open {
    /// 저장 직전 확인: 파일이 지금 있는데 기억한 지문과 다르면 바깥 변경이다. 없으면(NotFound) 다시 만들 뿐 잃을 내용이 없어 통과.
    /// 그 밖의 읽기 오류는 변경 여부를 알 수 없으니 쓰지 않고 그 오류를 돌려준다.
    fn check_disk(&self, path: &Path, shown: &str) -> Result<(), String> {
        match fs::read(path) {
            Ok(bytes) if Some(print_of(&bytes)) != self.disk => Err(format!("{CHANGED_ON_DISK}: {shown} — 다른 프로그램이 이 파일을 바꿨습니다")),
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{shown}: 파일을 읽지 못해 바깥 변경 여부를 확인할 수 없습니다 — {e}")),
        }
    }

    fn check_unlocked(&self) -> Result<(), String> {
        self.locked.as_ref().map_or(Ok(()), |m| Err(m.clone()))
    }

    /// 편집 취소가 실패했다: 문서에 저널에 없는 편집이 남았다. 거짓으로 '취소했다'고 하지 않고 문서를 잠가 안내한다.
    fn lock_diverged(&mut self, what: &str, why: &str) -> String {
        let msg = format!("저널에 쓰지 못했고 {what}도 되돌리지 못해 화면과 저널이 어긋났습니다 ({why}). 이 문서는 더 편집·저장할 수 없습니다. '다른 이름으로 저장'으로 보관하고 닫은 뒤 다시 여세요");
        self.locked = Some(msg.clone());
        msg
    }

    fn dirty(&self) -> bool {
        self.clean_at != Some(self.steps)
    }

    /// 실행 신뢰: 앱이 만든 문서이거나, 보류되지 않은 문서의 실제 경로가 신뢰 목록에 있을 때.
    fn trusted(&self, trust: &trust::Trust) -> bool {
        self.local_trust || (!self.held && self.path.as_deref().is_some_and(|p| trust.contains(p)))
    }
}

/// 후보 그래프 한 번 일([`Docs::candidates_job`]). `run` 은 엔진을 한 번 부르므로 문서 잠금을 쥔 채 부르지 않는다.
pub struct CandidatesJob {
    engine: Arc<dyn pad_core::SelectorEngine>,
    tool: String,
    input: Arc<str>,
    /// 응답 `input` 으로 돌려줄 입력 — 영역이 엔진에 보낸 것 그대로(화면이 지금 영역 입력과 같은지 가리는 열쇠). 후보 목록은 `input` 에서 빈 칸을 빼고 `partial` 을 더해 보내므로 둘이 다르다.
    shown: Arc<str>,
    /// 엔진(팩) 세대 — 만든 때의 값(`at`)과 지금 값(`Docs::selector_gen`)이 다르면 입력의 단위 환산이 옛 팩 기준이라 버린다.
    epoch: Arc<AtomicU64>,
    at: u64,
    /// 무엇을 부르는 일인가(R0741): 후보 그래프 · 일부 조건만 넣은 후보 목록(입력은 값이 든 칸만, `partial: true` 포함) · 호환 형번 절(입력에 `compat: true`).
    kind: JobKind,
}

/// [`CandidatesJob`] 이 엔진에 묻는 것.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JobKind {
    Graph,
    Partial,
    Compat,
}

/// 후보를 구할 때 계산하지 않은 편집(수동 계산 모드)이 쌓여 있음을 알리는 오류 글 앞머리(화면이 이 글자로 알아보고 '입력이 바뀜' 글로 바꾼다).
pub const STALE_INPUT: &str = "stale_input";
const PACK_CHANGED: &str = "팩이 바뀌었습니다 — 다시 누르세요";

impl CandidatesJob {
    /// 엔진의 후보 진입점을 불러 `{input, points: [{label, graph}]}` 로 바꾼다. `input` 은 엔진에 보낸 입력 — 화면이 지금 입력과 같은지 가린다.
    /// `label` 은 후보 형번(엔진 행의 `model`), `graph` 는 엔진 graph_point `{state, y, reason, …}` 그대로(y 계산은 엔진 몫).
    /// 엔진(팩)이 바뀐 일이면 부르기 전에도, 부른 뒤에도 버린다 — 문서 잠금 밖이라 팩 교체에 추월당할 수 있다(교체 쪽은 시작 전에 세대를 올린다).
    pub fn run(&self) -> Result<Json, String> {
        let changed = || self.epoch.load(Ordering::SeqCst) != self.at;
        if changed() {
            return Err(PACK_CHANGED.into());
        }
        if self.kind == JobKind::Compat {
            let text = self.engine.calc(&self.tool, &self.input)?;
            if changed() {
                return Err(PACK_CHANGED.into());
            }
            return compat_reply(&self.shown, &text);
        }
        let text = self.engine.candidates(&self.tool, &self.input)?;
        if changed() {
            return Err(PACK_CHANGED.into());
        }
        let reply: Json = serde_json::from_str(&text).map_err(|_| "선정기 엔진 응답이 JSON 이 아닙니다".to_owned())?;
        if reply["ok"] != true {
            return Err(match reply["error"]["code"].as_str() {
                Some("unknown_tool") => format!("계산 항목 '{}' 에는 후보 그래프가 없습니다", self.tool),
                _ => reply["error"]["message"].as_str().unwrap_or("후보 계산이 실패했습니다").to_owned(),
            });
        }
        let rows = reply["candidates"].as_array().ok_or("선정기 엔진 응답에 후보 목록이 없습니다")?;
        if self.kind == JobKind::Partial {
            return Ok(partial_reply(&self.shown, &reply, rows));
        }
        let points: Vec<Json> = rows.iter().enumerate().map(|(i, c)| json!({ "label": c["model"].as_str().map_or_else(|| format!("후보 {}", i + 1), str::to_owned), "graph": c["graph"] })).collect();
        Ok(json!({ "input": serde_json::from_str::<Json>(&self.shown).unwrap_or(Json::Null), "points": points }))
    }
}

/// [`Docs::peek`] 의 답: 열린 문서는 바로 값, 안 열린 문서는 잠금 밖에서 돌릴 일.
pub enum Peek {
    Ready(Json),
    Job(PeekJob),
}

/// 안 열린 문서의 미리보기 한 번 일. 파일을 읽어 임시 엔진으로 계산하고 그 영역의 화면 값을 낸다 — 문서 목록·저널·기호 풀이 파일은 건드리지 않는다(기호·사용자 함수 환경 없음).
pub struct PeekJob {
    path: PathBuf,
    region: String,
    selector: Option<Arc<dyn pad_core::SelectorEngine>>,
    units: UnitTable,
    allowed: bool,
    cancel: Arc<AtomicBool>,
}

impl PeekJob {
    /// 시간 상한을 넘었을 때 부른다 — 계산이 다음 확인점에서 멈춘다(`cancelled` 오류 값).
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// 시간 상한 안에서 돌린다 — 넘으면 계산을 멈추게 하고 오류. 별도 스레드에서 돌리므로 부르는 쪽 스레드는 최대 `limit` 만 기다린다.
    pub fn run_within(self, limit: Duration) -> Result<Json, String> {
        let job = Arc::new(self);
        let worker = Arc::clone(&job);
        run_capped(limit, move || worker.run(), || job.cancel())
    }

    pub fn run(&self) -> Result<Json, String> {
        let (doc, _, _) = read_doc(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        let mut engine = Engine::new(doc);
        // 기호·파이썬 영역: 보조를 띄우지 않고 문서 옆 파일(`.results.json`)에 저장된 마지막 답만 쓴다. 없으면 까닭을 알리는 값(`needs_open`)이 된다.
        let host = Arc::new(SymHost::saved_only());
        host.load_results(&results_path(&self.path));
        let view = DocSym::new(host, Arc::new(UserFuncHost::new(None)));
        let env = AppEnv(self.selector.as_deref(), Some(&view), &self.cancel, self.allowed);
        on_pool(|| engine.recompute_all(&env, &self.units))?;
        if self.cancel.load(Ordering::Relaxed) {
            return Err("시간 초과".into());
        }
        let mut out = peek_of(&engine, &self.units, &self.region, false);
        // 보조가 없어 못 구한 영역은 '구하지 못했다'가 아니라 '패드에서 열어야 한다'로 알린다
        if out["error"].as_str().is_some_and(|e| [sym::PEEK_NEEDS_OPEN, pad_core::NO_ENGINE, userfunc::NO_ENGINE].iter().any(|m| e.contains(m))) {
            out.as_object_mut().map(|o| o.remove("error"));
            out["needs_open"] = json!(true);
        }
        Ok(out)
    }
}

/// `work` 를 새 스레드에서 돌리고 `limit` 까지만 기다린다. 넘으면 `on_timeout`(계산 멈춤 신호)을 부르고 오류 — 일꾼은 멈춤 신호를 보고 스스로 끝난다.
fn run_capped<R: Send + 'static>(limit: Duration, work: impl FnOnce() -> Result<R, String> + Send + 'static, on_timeout: impl FnOnce()) -> Result<R, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("pad-peek".into()).spawn(move || drop(tx.send(work()))).map_err(|e| format!("미리보기 스레드를 만들지 못했습니다: {e}"))?;
    match rx.recv_timeout(limit) {
        Ok(r) => r,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            on_timeout();
            Err("시간 초과 — 미리보기는 전체 5초 안에 끝나야 해요".into()) // 남은 시간(limit)이 아니라 전체 상한을 말한다(남은 몫이 4초·0초로 보이지 않게)
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err("미리보기가 답 없이 끝났습니다".into()),
    }
}

/// 시험용: 시간 상한 틀(`run_capped`)을 느린 일꾼으로 직접 본다.
#[doc(hidden)]
pub fn run_capped_for_test<R: Send + 'static>(limit: Duration, work: impl FnOnce() -> Result<R, String> + Send + 'static, on_timeout: impl FnOnce()) -> Result<R, String> {
    run_capped(limit, work, on_timeout)
}

/// 링크 이름표: 결과 글 첫 줄(앞뒤 공백 뗌)이 60자를 넘으면 59자 + "…", 글이 없으면 `None`. 웹 `ergolink.js labelOf` 와 같은 규칙이다(글자 수는 코드 포인트 기준 — 시험이 같은 입력으로 맞댄다).
pub fn peek_label(text: &str) -> Option<String> {
    let first = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if first.chars().count() <= 60 {
        return Some(first.to_owned());
    }
    Some(first.chars().take(59).chain(std::iter::once('…')).collect())
}

/// 영역 하나의 미리보기 JSON `{found, region_found, open, text?, error?, label?}`. `region` 이 빈 글이면 문서 링크라 영역은 보지 않는다.
fn peek_of(engine: &Engine, units: &UnitTable, region: &str, open: bool) -> Json {
    let mut region_found = region.is_empty();
    each_region(&engine.document().sections, &mut |_, r| region_found |= r.id == region);
    let mut out = json!({ "found": true, "region_found": region_found, "open": open });
    if region.is_empty() || !region_found {
        return out;
    }
    let shown = Shown::of(engine, units);
    let Some(e) = shown.results.get(region) else { return out };
    let r = shown.result(region, e);
    if let Some(msg) = r["error"].as_str() {
        out["error"] = json!(msg);
    } else if let Some(text) = r["text"].as_str() {
        out["text"] = json!(text);
        out["label"] = json!(peek_label(text));
    }
    out
}

/// 저장이 바깥 변경 때문에 거절됐음을 알리는 오류 글 앞머리(화면이 이 글자로 알아본다).
pub const CHANGED_ON_DISK: &str = "changed_on_disk";
/// 자동 저장(판)이 거절됐음: 열 때·마지막 저장 때 있던 파일이 없어졌다(다른 기기가 지움). 손 저장은 그대로 다시 만든다.
pub const MISSING_ON_DISK: &str = "missing_on_disk";

/// 창 틀 상태 파일 이름과 크기 상한(탭 200개 경로면 충분하다 — 손상된 입력이 디스크를 채우지 않게).
const UI_STATE_FILE: &str = "ui-state.json";
const UI_STATE_MAX: usize = 512 * 1024;

/// 앱 상태. `tauri::State<Shared>` 로 명령에 들어온다.
pub struct Docs {
    trust: trust::Trust,
    next: u64,
    open: HashMap<String, Open>,
    /// 열려 있는 노드 편집기 프로젝트 탭(.mdproj, project.rs). 문서와 같은 `next` 번호를 쓰되 id 는 `p<번호>`.
    projects: HashMap<String, project::Project>,
    startup_done: bool,
    /// 판 5단계(보드 설계서 15.2): 참이면 웹·껍데기·열기 대기열이 옛 `.odpad` 를 열지 않는다(`open_as`·`open_included`). 읽는 길(CLI·include 계산·엿보기·가져오기)은 `open`·`peek` 그대로다. 플러그인이 켠다 — 기본은 꺼짐이라 Rust 쪽 시험·도구는 그대로.
    refuse_odpad: bool,
    pending: Vec<Json>,
    units: UnitTable,
    /// 앱 데이터 폴더. 경로 없는 문서의 저널과 강제 종료 뒤 남은 그 저널을 여기서 찾는다.
    data_dir: Option<PathBuf>,
    /// 로컬 라이브러리 폴더(`lib` 함수의 표 csv, W7-9 LB1). 설정 안 됐으면 그 표는 오류 값이다. 폴더는 만들지 않는다.
    library_dir: Option<PathBuf>,
    /// 서식 폴더·예제 폴더(W8-9 X11): 여기 있는 .odpad 만 새 문서로 복사해 열기의 원본이 된다. 설정 안 됐으면 목록은 비고 열기는 거절한다. 폴더는 만들지 않는다.
    template_dirs: template::Dirs,
    /// 묶인 셀렉터 엔진. 없으면 selector 영역은 `unsupported` 값이 된다.
    selector: Option<Arc<dyn SelectorEngine>>,
    /// 셀렉터 엔진(팩) 세대: 교체(`set_selector`)마다, 그리고 팩을 바꿔 끼우기 전(`bump_selector_gen`)에 올라간다. 후보 작업이 만든 때와 비교한다.
    selector_gen: Arc<AtomicU64>,
    /// 묶인 기호 엔진(`py-sympy`). 설치본에 런타임이 없으면 `->` 영역은 `unsupported` + 안내가 된다.
    sym: Arc<SymHost>,
    /// Python 사용자 함수(`py_call`, 넷째 보조). 설치본에 보조 파일이 없으면 `py_call` 은 `unsupported` + 안내가 된다. 신뢰하지 않은 문서는 닿지 못한다(`AppEnv::userfunc`).
    userfunc: Arc<UserFuncHost>,
    /// 셀렉터 '계산서' 임시 폴더(design-plan 5절): 이 폴더 안에 있고 임시 표지가 있는 파일만 연 핸들로 쥐고 열자마자 지운다(이 폴더와 위 두 단계에 링크가 없을 때만).
    sheet_dir: PathBuf,
    /// 이미 연 계산서 임시 파일(실제 경로 글자 그대로) → (문서 id, 지우기가 실패해 파일이 남았는가). 같은 파일이 또 오면 새로 열지 않는다.
    sheets: HashMap<PathBuf, (String, bool)>,
    /// 열기 인정(경로 범위): 열기 대화상자가 고른 경로와 Rust 쪽 길(실행 인자·파일 연결·두 번째 실행)로 받은 경로의 `path_key`.
    open_ok: HashSet<String>,
    /// 저장 인정: 저장 대화상자(문서·PDF)가 고른 경로의 `path_key`. 열기 인정과 따로다 — 열기로 고른 파일을 덮어쓰기 확인 없이 쓰지 못하게.
    save_ok: HashSet<String>,
    /// 코드 영역 파일 쓰기 승인: 저장 대화상자가 고른 경로의 `path_key` → (승인을 받은 문서 id, 승인한 쓸 내용의 지문). 그 문서의 그 내용 쓰기 한 번에만 소비한다(문서 저장 인정과 섞이지 않는다).
    code_ok: HashMap<String, (String, u64)>,
    /// 시작 때 `ui-state.json` 에 있던 탭: 표시 경로 → 그때 저장해 둔 실제 경로(지난번 탭 복원). 웹이 나중에 저장하는 상태로는 넓어지지 않는다.
    /// 실제 경로가 `None` 이면 풀지 못했다고 기억한 항목(빠진 드라이브 등) - 나중에 닿으면 그대로 인정한다.
    restorable: HashMap<String, Option<String>>,
    /// 대화상자·Rust 쪽 길로 받은 경로의 표시 경로 → 실제 경로. 아직 열지 않은 채 탭 상태에 실릴 글자를 판단하는 데만 쓴다(열기 인정은 `open_ok`).
    picked: HashMap<String, String>,
    /// 계산 중지 신호: 화면의 '중지' 명령(`CancelFlag`)이 Docs 잠금 없이 켠다. 계산을 시작하는 명령이 끈다.
    cancel: Arc<AtomicBool>,
}

/// `calc_cancel` 명령이 쥐는 계산 중지 신호. 계산이 `Shared` 잠금 안에서 도는 동안에도 켤 수 있도록 Docs 밖에 둔다.
pub struct CancelFlag(pub Arc<AtomicBool>);

impl Default for Docs {
    fn default() -> Self {
        Docs {
            trust: trust::Trust::default(),
            next: 0,
            open: HashMap::new(),
            projects: HashMap::new(),
            startup_done: false,
            refuse_odpad: false,
            pending: Vec::new(),
            units: UnitTable::builtin(),
            data_dir: None,
            library_dir: None,
            template_dirs: template::Dirs::default(),
            selector: None,
            selector_gen: Arc::new(AtomicU64::new(0)),
            sym: Arc::new(SymHost::discover()),
            userfunc: Arc::new(UserFuncHost::discover()),
            sheet_dir: std::env::temp_dir().join("OdysseySelector").join("calc-sheets"),
            sheets: HashMap::new(),
            open_ok: HashSet::new(),
            save_ok: HashSet::new(),
            code_ok: HashMap::new(),
            restorable: HashMap::new(),
            picked: HashMap::new(),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// 문서 밖 환경: 입력 이름은 없고, 묶인 셀렉터 엔진과 계산 중지 신호, 코드 영역 실행 허용(문서 신뢰)만 준다. 엔진 호출이 영역 평가 병렬 계층에서 불리므로 Sync 로 공유한다.
struct AppEnv<'a>(Option<&'a dyn SelectorEngine>, Option<&'a DocSym>, &'a AtomicBool, bool);

impl Environment for AppEnv<'_> {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }

    fn selector(&self) -> Option<&dyn SelectorEngine> {
        self.0
    }

    fn symbolic(&self) -> Option<&dyn SymbolicEngine> {
        self.1.map(|d| d as &dyn SymbolicEngine)
    }

    /// 신뢰하지 않은 문서(`code_allowed` 가 false)에는 보조를 내놓지 않는다 — `py_call` 이 먼저 거르지만 여기서도 한 번 더 막는다.
    fn userfunc(&self) -> Option<&dyn pad_core::UserFuncEngine> {
        self.1.filter(|_| self.3).map(|d| d as &dyn pad_core::UserFuncEngine)
    }

    fn cancelled(&self) -> bool {
        self.2.load(Ordering::Relaxed)
    }

    fn code_allowed(&self) -> bool {
        self.3
    }

    fn lookup(&self, _name: &Name) -> Option<Value> {
        None
    }
}

pub type Shared = Mutex<Docs>;

/// 셀렉터 계산서 임시 표지: 파일 머리말 `meta.origin` 값 `[사용자 2026-11-08]` (design-plan 5절, 지우기 안전 규칙 `[리더 2026-11-07]`).
const CALC_SHEET_ORIGIN: &str = "selector-calc-sheet";

/// 문서에서 임시 표지를 떼고, 있었으면 true(저장본에 표지가 남지 않게). 표지는 `meta` 의 모르는 키로 보관돼 있다.
fn take_sheet_origin(doc: &mut Document) -> bool {
    let Ok(Json::Object(mut extra)) = serde_json::from_str::<Json>(&doc.meta.extra) else { return false };
    if extra.get("origin").and_then(Json::as_str) != Some(CALC_SHEET_ORIGIN) {
        return false;
    }
    extra.remove("origin");
    doc.meta.extra = if extra.is_empty() { String::new() } else { Json::Object(extra).to_string() };
    true
}

/// 뗀 표지 때문의 '모르는 키 origin' 경고를 걷어낸다(다른 모르는 키 경고는 그대로).
fn without_origin_warning(warnings: Vec<pad_file::Warning>) -> Vec<pad_file::Warning> {
    warnings
        .into_iter()
        .filter_map(|w| match w {
            pad_file::Warning::UnknownKeys { at, mut keys } if at == "meta" => {
                keys.retain(|k| k != "origin");
                (!keys.is_empty()).then_some(pad_file::Warning::UnknownKeys { at, keys })
            }
            other => Some(other),
        })
        .collect()
}

/// 핀이 없는 selector 영역에 지금 엔진의 핀을 박는다(방금 이 엔진으로 계산하는 계산서이므로, 나중에 엔진이 바뀌면 낡음 표시가 서게).
fn pin_unpinned(sections: &mut [Section], engine: &dyn SelectorEngine) {
    for section in sections {
        for region in &mut section.regions {
            if let RegionBody::Selector(spec) = &mut region.body
                && spec.pins.is_none()
            {
                spec.pins = pad_core::current_pins(engine, &spec.tool_id);
            }
        }
        pin_unpinned(&mut section.children, engine);
    }
}

/// 링크·정션(재분석 지점)인가. Windows std 의 `is_symlink` 는 심볼릭 링크와 정션을 둘 다 true 로 본다.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// 경로를 글자만으로 정리한 칸 목록: `/`·`\` 를 같게, `.`·빈 칸 제거, `..` 는 앞 칸을 지움, ASCII 대소문자 무시, `\\?\` 접두어 제거.
fn lexical(p: &Path) -> Vec<String> {
    pad_file::assets::lexical(p)
}

/// 복원 탭의 표시 경로를 지금 풀었더니 저장해 둔 실제 경로와 다를 때의 거절 글(정션·연결 드라이브가 다른 곳을 가리킴).
const PATH_CHANGED: &str = "경로가 바뀌었습니다 — 다시 열어 주세요";

/// `p` 가 글자 위치로 `roots`(`lexical` 꼴) 중 하나의 아래인가.
fn inside(roots: &[Vec<String>], p: &str) -> bool {
    let f = lexical(Path::new(p));
    roots.iter().any(|r| f.len() > r.len() && f.starts_with(r))
}

/// 상태의 탭 중 `keep(탭, 경로)` 가 거짓인 것을 뺀다(`keep` 은 탭을 고칠 수도 있다). 뺀 탭이 `active` 였으면 `active` 도 비운다.
/// 경로 없는 탭·`tabs` 가 없는 상태는 그대로. 뺀 것이 있으면 true.
fn drop_tabs(state: &mut Json, mut keep: impl FnMut(&mut Json, &str) -> bool) -> bool {
    let Some(tabs) = state.get_mut("tabs").and_then(Json::as_array_mut) else { return false };
    let mut dropped = Vec::new();
    tabs.retain_mut(|t| {
        let Some(p) = t.get("path").and_then(Json::as_str).map(str::to_owned) else { return true };
        let kept = keep(t, &p);
        if !kept {
            dropped.push(p);
        }
        kept
    });
    if dropped.is_empty() {
        return false;
    }
    if state.get("active").and_then(Json::as_str).is_some_and(|a| dropped.iter().any(|d| d == a)) {
        state["active"] = Json::Null;
    }
    true
}

/// Windows 의 `\\?\` 접두어를 걷어 평범한 꼴로 돌려준다(`\\?\C:\x` → `C:\x`, `\\?\UNC\s\x` → `\\s\x`). 그 밖은 그대로.
fn simplified(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p,
    }
}

/// 정규화한 경로: 실제 경로(링크·정션·8.3·대소문자를 푼 것. 파일이 없으면 상위 폴더의 실제 경로 + 파일 이름)를 `\\?\` 없이.
/// 인정 검사와 읽기·쓰기·저널이 모두 이 경로를 쓴다(검사한 경로 = 쓰는 경로) — 문서가 열린 뒤 정션이 다른 곳을 가리켜도 저장은 처음 본 곳에 간다.
/// 어느 쪽도 못 풀면 받은 경로 그대로.
fn real_path(p: &Path) -> PathBuf {
    try_real(p).unwrap_or_else(|| simplified(p.to_path_buf()))
}

/// `real_path` 인데 풀지 못하면(파일도 상위 폴더도 닿지 않음) None - 풀지 못했다는 사실을 기억해야 할 때 쓴다.
fn try_real(p: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(p).ok().or_else(|| Some(fs::canonicalize(p.parent()?).ok()?.join(p.file_name()?)))?;
    Some(simplified(real))
}

/// 경로 비교 열쇠(풀지 않음): `lexical` 로 정리한 글. 링크·`..`·`/`↔`\`·`\\?\`·ASCII 대소문자 차이를 같게 본다. 이미 정규화한 경로에 쓴다.
fn lex_key(p: &Path) -> String {
    lexical(p).join("/")
}

/// 표시 경로: 사용자가 고른 글자 그대로, `\\?\` 접두어만 뗀다.
fn shown_text(p: &Path) -> String {
    simplified(p.to_path_buf()).to_string_lossy().into_owned()
}

/// 웹이 넘긴 경로 글과 그것을 푼 실제 경로. 네트워크 경로를 푸는 동안 `Docs` 잠금을 쥐지 않도록 pad-plugin 이 잠금 밖에서 만들어 넘긴다
/// (`&str` 를 그대로 넘기면 부른 쪽 안에서 푼다). 절대 경로가 아니면 풀지 않는다(어차피 거절한다).
pub struct Resolved {
    text: String,
    real: PathBuf,
}

impl From<&str> for Resolved {
    fn from(text: &str) -> Self {
        let p = Path::new(text);
        Resolved { text: text.to_owned(), real: if p.is_absolute() { real_path(p) } else { p.to_path_buf() } }
    }
}

impl From<&String> for Resolved {
    fn from(text: &String) -> Self {
        Self::from(text.as_str())
    }
}

/// 절대 경로이고 확장자가 `ext` 이며 파일 이름에 `:`(Windows 대체 데이터 스트림)가 없는가.
fn doc_name_ok(p: &Path, ext: &str) -> bool {
    p.is_absolute() && has_ext(p, ext) && p.file_name().is_some_and(|n| !n.to_string_lossy().contains(':'))
}

fn has_ext(p: &Path, ext: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// 열기·저장 명령이 받는 문서 확장자 — 계산서 `.odpad` 와 프로젝트 보드 `.odboard`(둘 다 `pad_file` 이 읽는 같은 문서 형식 — 보드는 `board` 키가 더 있다). `.mdproj` 는 따로 한다(`project.rs`).
const DOC_EXTS: [&str; 2] = ["odpad", "odboard"];

/// 옛 계산서 열기 거절 안내(웹 알림·껍데기 알림이 그대로 보인다). 파일은 지우지 않았다. 옛 계산서는 판으로 가져오지 않는다(사용자 2026-12-13 14절) —
/// 설치본에 없는 도구(ergo-pad-cli)를 가리키지 않는다(결함 찾기 1회차 3).
pub const ODPAD_REFUSED: &str = "옛 계산서(.odpad)는 이제 열지 않습니다 — 파일은 그대로 있고 지우지 않습니다";
/// 노드 편집기 프로젝트(.mdproj) 열기 거절 안내 — 5단계에서 화면(노드 편집기)을 걷었다. 파일·노드 계산(`nodeflow`)은 그대로 있다.
pub const MDPROJ_REFUSED: &str = "노드 편집기 프로젝트(.mdproj)는 이제 열지 않습니다 — 파일은 그대로 있습니다. 노드 편집기 화면은 판 5단계에서 걷었습니다";

/// 거절할 `.odpad` 옆에 저장 안 한 편집 저널이 남았으면 그 편집을 파일에 쓰고 저널을 지운다 — 원본은 `<이름>.odpad.bak`(있으면 `.bak2`…)으로 먼저 복사해 둔다.
/// 돌려주는 값은 안내 글에 덧붙일 문장(저널이 없거나 저장본과 같으면 빈 글). 어느 단계가 실패해도 저널은 지우지 않는다.
fn salvage_odpad_journal(path: &Path) -> String {
    let jpath = journal_path_of(path);
    if !jpath.exists() {
        return String::new();
    }
    let rec = match Journal::recover(&jpath) {
        Ok(Some(rec)) => rec,
        Ok(None) => return String::new(),
        Err(e) => return format!(". 남은 편집 저널을 읽지 못해 그대로 둡니다({e})"),
    };
    if pad_file::read(path).is_ok_and(|(d, _)| d == rec.doc) {
        return String::new(); // 저장본과 같다 — 반영할 편집이 없다
    }
    let mut bak = path.as_os_str().to_owned();
    bak.push(".bak");
    let mut bak = PathBuf::from(bak);
    for n in 2.. {
        if !bak.exists() {
            break;
        }
        let mut next = path.as_os_str().to_owned();
        next.push(format!(".bak{n}"));
        bak = PathBuf::from(next);
    }
    let done = fs::copy(path, &bak).map_err(|e| format!("원본 보존: {e}")).and_then(|_| pad_file::write(path, &rec.doc).map_err(|e| format!("파일 쓰기: {e}")));
    match done {
        Ok(()) => match Journal::discard(&jpath) {
            Ok(()) => format!(". 저장 안 한 편집은 파일에 반영했고 원본은 {} 로 남겼습니다", bak.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())),
            Err(e) => format!(". 저장 안 한 편집을 파일에 반영했지만 옛 저널은 지우지 못했습니다({e})"),
        },
        Err(e) => format!(". 저장 안 한 편집을 파일에 반영하지 못해 저널을 그대로 둡니다({e})"),
    }
}

fn is_doc_file(p: &Path) -> bool {
    DOC_EXTS.iter().any(|e| has_ext(p, e))
}

/// 저널 파일 이름인가 — `<문서 이름>.journal`(문서 옆) 이거나 앱 데이터의 경로 없는 문서 것
fn is_journal_name(s: &str) -> bool {
    DOC_EXTS.iter().any(|e| s.ends_with(&format!(".{e}.journal")))
}

/// 명령줄 인자(첫 값은 실행 파일)에서 열 파일(`.odpad`·`.odboard`·`.mdproj`) 경로 하나를 고른다. 상대 경로는 `cwd` 기준.
pub fn open_arg(args: &[String], cwd: &Path) -> Option<PathBuf> {
    args.iter().skip(1).map(Path::new).find(|p| is_doc_file(p) || has_ext(p, "mdproj")).map(|p| cwd.join(p))
}

/// 화면에 그릴 영역 한 칸(식은 전체 source — 여러 줄도 그대로).
#[derive(Clone, Debug, PartialEq)]
struct View {
    section: String,
    id: String,
    kind: &'static str,
    source: String,
    /// 대입값 보이기(수식 영역).
    show_steps: bool,
    /// 기호 키워드 숨김(수식 영역, 파일 판 1.4).
    hide_keywords: bool,
    /// 글 영역의 body JSON 원문, 셀렉터·P2 새 종류는 그 모양의 JSON 원문(수식·모르는 영역은 빈 문자열).
    body: String,
    /// 영역이 정의하는 이름·읽는 이름(P2-C1). 수식은 None 이고 `json` 이 source 에서 뽑는다 — 바뀌면 source 도 바뀌어 비교에 걸린다.
    /// 수식이 아닌 영역은 엔진과 같은 판정(`Engine::is_unit_name`)이라 문서의 다른 영역이 바뀌면 달라질 수 있어 여기 담아 비교에 걸리게 한다.
    names: Option<(Vec<String>, Vec<String>)>,
    tags: Vec<String>,
    memo: String,
    /// `{x,y,w,h}`(mm) 또는 null.
    canvas: Json,
}

impl View {
    /// 글 영역에는 `body`(JSON 값, 빈 글은 null)를 싣는다. 수식 영역에는 `latex`(못 바꾸는 식은 null — 화면이 원문 입력칸으로 둔다)를 더한다. 바뀐 영역만 다시 만든다.
    fn json(&self, units: &UnitTable) -> Json {
        let latex = (self.kind == "math").then(|| source_latex(&self.source, units).ok());
        let (defines, reads) = self.names.clone().unwrap_or_else(|| pad_core::regions::math::names(&self.source, &|n| units.is_unit(n)));
        // s7: 키워드 숨김이 켜진 기호 문장은 화면 전용 그림 글(`latex_shown`)과 낭독 이름(`label`)을 더 싣는다. 저장·편집 값은 그대로.
        let shown = (self.kind == "math" && self.hide_keywords).then(|| pad_sym::statement_view(&self.source, true, &|n| units.is_unit(n)).ok()).flatten();
        let mut view = json!({
            "section": self.section, "id": self.id, "kind": self.kind, "source": self.source, "show_steps": self.show_steps, "hide_keywords": self.hide_keywords, "latex": latex.flatten(),
            "defines": defines, "reads": reads, "tags": self.tags, "memo": self.memo, "canvas": self.canvas,
        });
        let body = || serde_json::from_str(&self.body).unwrap_or(Json::Null);
        match self.kind {
            "text" => view["body"] = body(),
            "selector" => view["selector"] = body(),
            "math" | "unknown" => {}
            _ => view["spec"] = body(),
        }
        if let Some(s) = shown {
            view["latex_shown"] = json!(s.latex);
            view["label"] = json!(s.label);
        }
        view
    }
}

/// 문장 우선, 안 되면 식 조각(pad-core resolve 와 같은 순서). 둘 다 안 되면 문장 쪽 오류.
fn parse_either(text: &str) -> Result<pad_parse::Source, pad_parse::Error> {
    parse(text, Kind::Statement).or_else(|e| parse(text, Kind::Fragment).map_err(|_| e))
}

/// 영역 source → LaTeX(`to_latex`, 이름이 단위 표로 풀리면 `\mathrm`). 빈 식은 빈 LaTeX. 못 바꾸면 오류 글(패닉 없음).
fn source_latex(source: &str, units: &UnitTable) -> Result<String, String> {
    if source.trim().is_empty() {
        return Ok(String::new());
    }
    let ast = parse_either(source).map_err(|e| e.to_string())?;
    to_latex(&ast, &|name| units.is_unit(name)).map_err(|e| e.to_string())
}

/// 화면이 확정하려는 LaTeX(MathLive `getValue('latex')`) → 패드 글. 목록 밖 LaTeX 는 오류 글이고 문서는 건드리지 않는다.
pub fn latex_to_source(latex: &str) -> Result<String, String> {
    if latex.trim().is_empty() {
        return Ok(String::new());
    }
    let from = |kind| latex_to_text(latex, kind);
    from(Kind::Statement).or_else(|e| from(Kind::Fragment).map_err(|_| e)).map_err(|e| format!("수식을 패드 글로 바꾸지 못했습니다: {e}"))
}

/// 화면이 그릴 selector 영역 모양: 입력 핀은 문서에 적힌 순서의 `[{pin, text}]`, options·selection 은 JSON 값(없으면 null),
/// `used` 는 쓴 줄 스냅숏 `[{table, table_index, row, columns, cells}]`(없으면 `[]`), `reason` 은 선정 이유 글(없으면 `""`) — R0685. `workbench` 는 작업대 상태 객체(없으면 키 없음, 파일 판 1.8).
fn selector_view(spec: &pad_core::SelectorSpec) -> String {
    let raw = |text: &str| serde_json::from_str::<Json>(text).unwrap_or(Json::Null);
    let mut view = json!({
        "tool_id": spec.tool_id,
        "inputs": spec.inputs.iter().map(|(pin, text)| json!({ "pin": pin, "text": text })).collect::<Vec<_>>(),
        "options": raw(&spec.options),
        "selection": raw(&spec.selection),
        "pins": spec.pins.as_ref().map(|p| json!({ "selector_version": p.selector_version, "catalog_sha256": p.catalog_sha256 })),
        "used": spec.used.iter().map(|u| json!({ "table": u.table, "table_index": u.table_index, "row": u.row, "columns": u.columns, "cells": u.cells })).collect::<Vec<_>>(),
        "reason": spec.reason,
    });
    // 작업대 상태(파일 판 1.8)는 있을 때만 싣는다 — 없는 영역의 화면 모양은 그대로다.
    if !spec.workbench.is_empty() {
        view["workbench"] = raw(&spec.workbench);
    }
    view.to_string()
}

/// P2 새 종류의 화면용 모양(`View.json` 의 `spec`): 표는 `{columns:[{name,unit}], cells}`, 나머지는 알려진 키 → JSON 값(파일 순서).
fn spec_view(body: &RegionBody) -> String {
    let raw = |text: &str| serde_json::from_str::<Json>(text).unwrap_or(Json::Null);
    let fields = |s: &pad_core::RawSpec| Json::Object(s.fields.iter().map(|(k, v)| (k.clone(), raw(v))).collect());
    match body {
        RegionBody::Table(t) => json!({
            // 열의 모르는 키(extra)도 열 객체에 펼쳐 싣는다 — 화면이 spec 을 돌려보내는 kind op 가 디코더를 거쳐 열 extra 로 되돌아온다.
            "columns": t.columns.iter().map(|c| {
                let mut o = serde_json::from_str::<serde_json::Map<String, Json>>(&c.extra).unwrap_or_default();
                o.insert("name".into(), json!(c.name));
                o.insert("unit".into(), json!(c.unit));
                Json::Object(o)
            }).collect::<Vec<_>>(),
            "cells": t.cells,
        }),
        RegionBody::Image(s) | RegionBody::Control(s) | RegionBody::Include(s) | RegionBody::Drawing(s) | RegionBody::Mechanism(s) | RegionBody::Verify(s) | RegionBody::Block(s)
        | RegionBody::Program(s) | RegionBody::Solve(s) | RegionBody::Plot(s) | RegionBody::Analysis(s) | RegionBody::Frozen(s) | RegionBody::Sheet(s) | RegionBody::Cite(s) => fields(s),
        _ => Json::Null,
    }
    .to_string()
}

fn collect_views(engine: &Engine, sections: &[Section], units: &UnitTable, out: &mut Vec<View>) {
    for section in sections {
        for region in &section.regions {
            let (source, text) = match &region.body {
                RegionBody::Math { source } => (source.clone(), String::new()),
                RegionBody::Text(text) => (String::new(), text.clone()),
                RegionBody::Selector(spec) => (String::new(), selector_view(spec)),
                RegionBody::Unknown(_) => Default::default(),
                other => (String::new(), spec_view(other)),
            };
            let is_unit = |n: &str| engine.is_unit_name(units, n);
            let names = (!matches!(region.body, RegionBody::Math { .. })).then(|| (pad_core::regions::defines(region, &is_unit), pad_core::regions::reads(region, &is_unit)));
            let canvas = region.canvas.map_or(Json::Null, |c| json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h }));
            out.push(View {
                section: section.id.clone(),
                id: region.id.clone(),
                kind: pad_core::regions::name(&region.body),
                source,
                show_steps: region.show_steps,
                hide_keywords: region.hide_keywords,
                body: text,
                names,
                tags: region.tags.clone(),
                memo: region.memo.clone(),
                canvas,
            });
        }
        collect_views(engine, &section.children, units, out);
    }
}

/// 구역 목록(문서 순서, 부모 먼저): 화면의 섹션 패널·머리줄이 읽는다. `hidden` 은 hidden_if 조건 결과(참 = 가림, 조건 오류·조건 없음 = null).
/// 블록 정의 표지는 저장 키가 아니라 이 문서의 블록 영역이 `def` 로 가리키는 구역이다(`block_def`).
fn sections_json(engine: &Engine, env: &dyn pad_core::DocEnv, units: &UnitTable) -> Json {
    let doc = engine.document();
    let mut defs = HashSet::new();
    each_region(&doc.sections, &mut |_, r| {
        if let RegionBody::Block(spec) = &r.body
            && let Ok(parsed) = pad_core::regions::block::parse_spec(spec)
        {
            defs.insert(parsed.def);
        }
    });
    fn any_hidden_if(sections: &[Section]) -> bool {
        sections.iter().any(|s| matches!(s.kind, SectionKind::HiddenIf(_)) || any_hidden_if(&s.children))
    }
    let hidden = if any_hidden_if(&doc.sections) { engine.results().hidden_if_results(doc, env, units) } else { BTreeMap::new() };
    fn walk(list: &[Section], parent: Option<&str>, depth: usize, hidden: &BTreeMap<String, Evaluation>, defs: &HashSet<String>, out: &mut Vec<Json>) {
        for s in list {
            let (kind, hidden_if) = match &s.kind {
                SectionKind::Flow => ("flow", Json::Null),
                SectionKind::Canvas => ("canvas", Json::Null),
                SectionKind::Sequential => ("sequential", Json::Null),
                SectionKind::Solve => ("solve", Json::Null),
                SectionKind::HiddenIf(cond) => ("hidden_if", json!(cond)),
            };
            let hide = hidden.get(&s.id).and_then(|e| if let Value::Bool(b) = e.value { Some(b) } else { None });
            out.push(json!({
                "id": s.id, "name": s.name, "kind": kind, "hidden_if": hidden_if, "parent": parent, "depth": depth,
                "collapsed": s.area.collapsed, "protected": s.area.protected, "calc_off": s.area.calc_off,
                "hidden": hide, "block_def": defs.contains(&s.id),
            }));
            walk(&s.children, Some(&s.id), depth + 1, hidden, defs, out);
        }
    }
    let mut out = Vec::new();
    walk(&doc.sections, None, 0, &hidden, &defs, &mut out);
    Json::Array(out)
}

/// 화면이 가진 것: 영역 순서(흐름 순서)와 영역별 결과.
struct Shown {
    views: Vec<View>,
    results: BTreeMap<String, Evaluation>,
    /// 결과 글을 정하는 문서 설정(결과 서식·표시 단위계). 표시 글에만 쓰고 값은 바꾸지 않는다.
    looks: Looks,
    /// 블록 영역(P2-B1) id. 결과에 `block`(= `regions::block::report`)을 더 싣는다.
    blocks: HashSet<String>,
    /// 정적(배포용 저장) 영역 id → 저장된 결과(`spec.result`). 화면 결과 줄은 계산값이 아니라 이 저장 결과를 그대로 보인다.
    stored: HashMap<String, Json>,
    /// 보드 원문(`Document.board`, 빈 글 = 보드 없음) — 편집 응답이 보드가 바뀐 때만 `board` 를 싣는다(보드 설계서 7.1 1단계 판 화면).
    board: String,
}

impl Shown {
    fn of(engine: &Engine, units: &UnitTable) -> Shown {
        let units = &*engine.units(units); // 문서 환율표를 얹은 단위 표
        let mut views = Vec::new();
        collect_views(engine, &engine.document().sections, units, &mut views);
        let mut blocks = HashSet::new();
        let mut ids = HashSet::new();
        let mut stored = HashMap::new();
        each_region(&engine.document().sections, &mut |_, r| {
            ids.insert(r.id.clone());
            match &r.body {
                RegionBody::Block(_) => drop(blocks.insert(r.id.clone())),
                RegionBody::Frozen(s) => {
                    if let Some(saved) = s.get("result").and_then(|t| serde_json::from_str::<Json>(t).ok()) {
                        stored.insert(r.id.clone(), saved);
                    }
                }
                _ => {}
            }
        });
        // include 가 풀어 낸 정의 줄(`id#순번`)은 문서에 없는 영역이라 화면에 보내지 않는다.
        let looks = Looks::of(engine.document());
        // 표시 단위계가 SI 가 아니면 단위 있는 스칼라 결과에 그 단위계의 표시 환산을 입힌다 — 평가 값은 그대로이고 편집 전후 비교가 단위계 바뀜도 잡는다.
        let results = engine
            .results()
            .regions
            .iter()
            .filter(|(id, _)| ids.contains(*id))
            .map(|(id, e)| (id.clone(), looks.displayed(e, units).unwrap_or_else(|| e.clone())))
            .collect();
        Shown { views, results, looks, blocks, stored, board: engine.document().board.clone() }
    }

    /// 영역 결과 한 칸의 화면 JSON(서식 적용, 블록이면 `block` 보고 추가). 정적 영역은 저장된 결과를 그대로 낸다.
    fn result(&self, region: &str, e: &Evaluation) -> Json {
        if let Some(saved) = self.stored.get(region) {
            return saved.clone();
        }
        let mut shown = result_json(e, self.looks.format(region));
        // 3D 도식 입력(`selector.inputs`)은 화면 결과에만 싣는다 — result_json 은 배포용 저장이 쓰므로 거기에는 넣지 않는다.
        if let Some(text) = &e.scene_inputs
            && let Some(selector) = shown.get_mut("selector")
        {
            selector["inputs"] = serde_json::from_str(text).unwrap_or(Json::Null);
        }
        if self.blocks.contains(region) {
            shown["block"] = pad_core::regions::block::report(&e.value);
        }
        shown
    }
}

/// 화면·인쇄 요약에 싣는 문서 설정(문서 설정 대화상자가 읽는다). `region_formats` 는 영역별 서식 원문, `header_footer` 는 meta 원문 글.
fn settings_json(doc: &Document) -> Json {
    let opts = pad_core::CalcOptions::parse(&doc.meta.calc_options);
    // 환율표·사용자 단위계는 calc_options 안의 키 원문 그대로(대화상자가 칸으로 푼다). 어긋난 원문이면 없음.
    let raw = serde_json::from_str::<Json>(&doc.meta.calc_options).unwrap_or(Json::Null);
    json!({
        "units_system": doc.meta.units_system,
        "currency": raw.get("currency"),
        "custom_units": raw.get("custom_units"),
        "tol": opts.tol,
        "ctol": opts.ctol,
        "result_format": pad_core::settings::default_result_format(&doc.meta.calc_options),
        "region_formats": region_format_json(&doc.sections),
        "header_footer": doc.meta.header_footer,
    })
}

/// 표시 전용 유효숫자 12자리 — 계산에는 쓰지 않는다(값은 SI 그대로 평가기가 쥔다).
fn num(x: f64) -> String {
    pad_core::number_text(x)
}

fn scalar_text(v: &Value) -> String {
    match v {
        Value::Quantity { v, .. } => num(*v),
        Value::Complex { v, .. } => format!("{}{}{}i", num(v.re), if v.im < 0.0 { "-" } else { "+" }, num(v.im.abs())),
        Value::Matrix { rows, cols, .. } => format!("{rows}×{cols} 행렬"),
        Value::Array { rows, cols, .. } => format!("{rows}×{cols} 배열"),
        Value::Str(s) => format!("\"{}\"", &**s),
        Value::Bool(b) => b.to_string(),
        Value::Range(r) => format!("{}..{} (간격 {})", num(r.start), num(r.end), num(r.step)),
        Value::Function(_) => "함수".into(),
        Value::Record { fields, .. } => format!("레코드({}개 필드)", fields.len()),
        Value::Error { msg, .. } => msg.clone(),
    }
}

fn validity_name(v: Validity) -> &'static str {
    match v {
        Validity::Complete => "complete",
        Validity::Partial => "partial",
        Validity::Unsupported => "unsupported",
        Validity::Stale => "stale",
    }
}

/// selector 영역 결과(필드에 verdict·complete 가 있는 Record): 글은 한 줄 요약(headline), 나머지는 `selector` 에 싣는다.
/// `report` 는 엔진 응답 JSON 전체(없으면 null) — 화면이 항목 표·판정 색을 이것으로 그린다.
fn selector_result(value: &Value) -> Option<Json> {
    let Value::Record { fields, validity } = value else {
        return None;
    };
    let (Some(Value::Str(verdict)), Some(Value::Bool(complete))) = (fields.get("verdict"), fields.get("complete")) else {
        return None;
    };
    let text_of = |key: &str| match fields.get(key) {
        Some(Value::Str(s)) => Json::from(&**s),
        _ => Json::Null,
    };
    let report = match fields.get("report_json") {
        Some(Value::Str(s)) => serde_json::from_str(s).unwrap_or(Json::Null),
        _ => Json::Null,
    };
    let text = match fields.get("headline") {
        Some(Value::Str(s)) => (**s).to_owned(),
        _ => (**verdict).to_owned(),
    };
    Some(json!({
        "text": text,
        "selector": {
            "validity": validity_name(*validity),
            "verdict": &**verdict,
            "complete": complete,
            "verdict_label": text_of("verdict_label"),
            "verdict_color": text_of("verdict_color"),
            "report": report,
        },
    }))
}

/// 결과 한 칸: `{"text"}` 또는 `{"error","code","origin"}`. 표시 환산이 있으면 그 수치와 단위, 없으면 SI 수치.
/// selector 영역은 `{"text", "selector": {validity, verdict, complete, verdict_label, verdict_color, report}}`.
fn result_json(e: &Evaluation, fmt: Option<&ResultFormat>) -> Json {
    let mut shown = result_json_base(e, fmt);
    if stale_symbolic(&e.value) {
        shown["stale"] = json!(true); // 옆 파일에서 온 검증 전 기호 결과: 화면은 흐리게
    }
    shown
}

/// 기구 영역 결과(필드에 `mechanism`·`report_json` 이 있는 Record): 글은 한 줄 요약, 화면용 보고는 `mechanism`(= `regions::mechanism::report`).
fn mechanism_result(value: &Value) -> Option<Json> {
    let Value::Record { fields, .. } = value else { return None };
    let (Some(Value::Str(kind)), true) = (fields.get("mechanism"), fields.contains_key("report_json")) else { return None };
    Some(json!({ "text": format!("{} 기구 계산 완료", &**kind), "mechanism": pad_core::regions::mechanism::report(value) }))
}

/// 검증 블록 결과(`verify` 필드가 있는 Record): 글은 한 줄 요약(판정·실제값·기준값·차이·허용치, 수치는 SI), 판정과 수치는 `verify`(= `regions::verify::report`).
fn verify_result(value: &Value) -> Option<Json> {
    let report = pad_core::regions::verify::report(value)?;
    let part = |key: &str, name: &str| {
        let q = report.get(key)?;
        Some(format!("{name} {} {}", num(q["v"].as_f64()?), q["unit"].as_str()?).trim_end().to_owned())
    };
    let label = report["label"].as_str().unwrap_or_default();
    let mut text = vec![label.to_owned()];
    match report["reason"].as_str() {
        Some(reason) => text.push(reason.to_owned()),
        None => text.extend([part("actual", "실제"), part("reference", "기준"), part("diff", "차이"), part("tol", "허용치")].into_iter().flatten()),
    }
    Some(json!({ "text": text.join(" · "), "verify": report }))
}

/// 도면 영역 결과(`regions::drawing::results` 가 나오는 Record): 글은 한 줄 요약.
/// `drawing.values` 는 `Evaluation.cells`(식별 평가, `values` 와 같은 순서)를 `{id, field, text | error, code}` 로, `drawing.names` 는 내보낸 이름
/// `{name, text | error, partial?, stale?}`(부족 구속 partial·풀이 실패 stale)로, `drawing.solve` 는 풀이 보고(`status`·`dof`·`involved`·`exports`·`issues`·`shapes`·`driving`)를 싣는다.
fn drawing_result(e: &Evaluation) -> Option<Json> {
    let (values, names) = pad_core::regions::drawing::results(&e.value)?;
    let one = |e: &Evaluation| -> Json {
        if let Value::Str(s) = &e.value {
            return json!({ "text": &**s });
        }
        let mut shown = result_json_base(e, None);
        if let Some(o) = shown.as_object_mut() {
            o.remove("origin"); // 식 오류는 영역 id 가 아니라 도형·칸으로 가리킨다
        }
        shown
    };
    let cells = e.cells.as_deref().unwrap_or_default();
    let list: Vec<Json> = values
        .iter()
        .zip(cells.iter().map(Some).chain(std::iter::repeat(None)))
        .map(|((key, v), cell)| {
            let (id, field) = key.rsplit_once('.').unwrap_or((key, ""));
            let mut shown = cell.map_or_else(|| one(&Evaluation::from(v.clone())), one);
            shown["id"] = json!(id);
            shown["field"] = json!(field);
            shown
        })
        .collect();
    let exported: Vec<Json> = names
        .iter()
        .map(|(name, v)| {
            let mut shown = one(&Evaluation::from(v.clone()));
            shown["name"] = json!(name);
            shown["partial"] = json!(v.validity() == Validity::Partial);
            shown["stale"] = json!(v.validity() == Validity::Stale);
            shown
        })
        .collect();
    let solve = pad_core::regions::drawing::solve_report(&e.value);
    let text = match solve.as_ref().and_then(|s| s["status"].as_str()) {
        Some("solved") => "도면 · 완전 구속".to_owned(),
        Some("under") => format!("도면 · 구속 부족(자유도 {})", solve.as_ref().map_or(0, |s| s["dof"].as_u64().unwrap_or(0))),
        Some("redundant") => "도면 · 과잉 구속".to_owned(),
        Some("conflict") => "도면 · 구속 충돌 — 마지막 해 유지".to_owned(),
        Some("no_convergence") => "도면 · 수렴하지 않음 — 마지막 해 유지".to_owned(),
        _ => format!("도면 · 식 {}개", list.len()),
    };
    Some(json!({ "text": text, "drawing": { "values": list, "names": exported, "solve": solve } }))
}

/// 도면 영역 화면 명령 `solve`·`drag` 의 인수 → 풀이 보고. `spec` 은 화면이 가진 본문(View 의 `spec` 모양), `driving` 은 구동 치수 id → 도면 단위 값.
fn drawing_solve(args: &Json) -> Result<Json, String> {
    let object = args["spec"].as_object().ok_or("spec 이 없습니다")?;
    let spec = pad_core::RawSpec { fields: object.iter().map(|(k, v)| (k.clone(), v.to_string())).collect() };
    let driving: HashMap<String, f64> = args["driving"].as_object().map_or(HashMap::new(), |m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect());
    let drag = match args["ref"].as_str() {
        Some(point) => {
            let target = args["target"].as_array().and_then(|t| Some([t.first()?.as_f64()?, t.get(1)?.as_f64()?])).ok_or("target 은 [x, y] 여야 합니다")?;
            Some((point, target))
        }
        None => None,
    };
    pad_core::regions::drawing::solve_now(&spec, &driving, drag)
}

/// 시트 영역 결과(`regions::sheet::results` 가 나오는 Record): 글은 `칸 n개 · 오류 m개`, 칸·이름별 결과는 `sheet.cells`·`sheet.names` 에 `{"text"}` 또는 `{"error","code"}` 로 싣는다(칸별 표시 단위는 아직 없다).
fn sheet_result(value: &Value) -> Option<Json> {
    let (cells, names) = pad_core::regions::sheet::results(value)?;
    fn shown<'a>(map: impl Iterator<Item = (&'a String, &'a Value)>) -> Json {
        map.map(|(key, v)| {
            // 글 칸은 격자에 따옴표 없이 보인다(수식 영역의 `"글"` 표시와 다르다).
            if let Value::Str(s) = v {
                return (key.clone(), json!({ "text": &**s }));
            }
            let mut one = result_json_base(&Evaluation::from(v.clone()), None);
            if let Some(o) = one.as_object_mut() {
                o.remove("origin"); // 칸 오류는 영역 id 가 아니라 칸 주소로 가리킨다
            }
            (key.clone(), one)
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
    }
    let errors = cells.values().filter(|v| v.is_error()).count();
    Some(json!({ "text": format!("칸 {}개 · 오류 {errors}개", cells.len()), "sheet": { "cells": shown(cells.iter()), "names": shown(names.iter()) } }))
}

/// 표 영역 결과(`Evaluation.cells` 가 열별 결과인 것): 글은 `열 n개 · 오류 m개`, `table.cells` 는 행 우선 칸 결과 `{"text"}` 또는 `{"error","code"}`,
/// `table.columns` 는 열마다 `{}` 또는 열 값의 오류 `{"error","code"}`(이름·중복·단위·순환·빈 칸). 글 칸은 시트처럼 따옴표 없이 보인다.
fn table_result(e: &Evaluation) -> Option<Json> {
    let columns = e.cells.as_deref()?;
    let Value::Str(text) = &e.value else { return None };
    let one = |v: &Evaluation| {
        if let Value::Str(s) = &v.value {
            return json!({ "text": &**s });
        }
        let mut shown = result_json_base(v, None);
        if let Some(o) = shown.as_object_mut() {
            o.remove("origin"); // 칸·열 오류는 영역 id 가 아니라 자리로 가리킨다
        }
        shown
    };
    let rows = columns.iter().map(|c| c.cells.as_deref().map_or(0, <[_]>::len)).max().unwrap_or(0);
    let cells: Vec<Json> = (0..rows).map(|r| columns.iter().map(|c| c.cells.as_deref().and_then(|cs| cs.get(r)).map_or(Json::Null, one)).collect()).collect();
    let heads: Vec<Json> = columns.iter().map(|c| if c.value.is_error() { one(&Evaluation::from(c.value.clone())) } else { json!({}) }).collect();
    Some(json!({ "text": &**text, "table": { "cells": cells, "columns": heads } }))
}

/// 기호 평가의 검증 전(stale) 결과인가. 수치로 이어진 값은 수치 종류 그대로, 식이 남은 값은 `symbolic` 레코드다(셀렉터의 묵은 값은 해당 없음).
fn stale_symbolic(v: &Value) -> bool {
    match v {
        Value::Record { fields, validity } => *validity == Validity::Stale && fields.contains_key("symbolic"),
        other => other.validity() == Validity::Stale,
    }
}

/// 기호 평가가 식으로 남긴 결과(`symbolic` 필드가 있는 레코드): 글은 식, 단위는 SI 차원 글, 나머지는 `symbolic` 에 싣는다.
fn symbolic_result(value: &Value) -> Option<Json> {
    let Value::Record { fields, validity } = value else { return None };
    if !fields.contains_key("symbolic") {
        return None;
    }
    let get = |key: &str| match fields.get(key) {
        Some(Value::Str(s)) => Json::from(&**s),
        _ => Json::Null,
    };
    let text = match (get("text").as_str(), get("dim").as_str()) {
        (Some(t), Some(d)) => format!("{t} (SI 차원 {d})"),
        (Some(t), None) => t.to_owned(),
        _ => String::new(),
    };
    Some(json!({ "text": text, "symbolic": { "validity": validity_name(*validity), "latex": get("latex"), "note": get("note") } }))
}

fn result_json_base(e: &Evaluation, fmt: Option<&ResultFormat>) -> Json {
    // 서식이 못 다루는 값(수치 아님·큰 행렬)은 기존 글 그대로.
    let scalar_text = |v: &Value| fmt.and_then(|f| v.format_with(f)).unwrap_or_else(|| scalar_text(v));
    if let Value::Error { code, msg, origin } = &e.value {
        let msg = if code == "cancelled" { "중지됨" } else { msg };
        return json!({ "error": msg, "code": code, "origin": origin });
    }
    if let Some(shown) = table_result(e) {
        return shown;
    }
    if let Some(shown) = mechanism_result(&e.value).or_else(|| verify_result(&e.value)).or_else(|| selector_result(&e.value)).or_else(|| symbolic_result(&e.value)).or_else(|| sheet_result(&e.value)).or_else(|| drawing_result(e)) {
        return shown;
    }
    let text = match (&e.display, &e.value) {
        (Some(d), _) => format!("{} {}", scalar_text(&d.numeric), d.unit_text),
        (None, Value::Quantity { meta, .. } | Value::Complex { meta, .. } | Value::Matrix { meta, .. })
            if !meta.dim.is_dimensionless() =>
        {
            format!("{} (SI 단위)", scalar_text(&e.value))
        }
        (None, v) => scalar_text(v),
    };
    match &e.steps {
        Some(steps) => json!({ "text": text, "steps": steps }),
        None => json!({ "text": text }),
    }
}

/// 화면·인쇄에 보내는 용지: 크기와 방향, 쪽 크기(mm)는 인쇄 쪽(`snapshot_page_mm`)과 화면 시험이 같은 값을 읽도록 여기서만 정한다.
fn page_json(doc: &Document) -> Json {
    let orientation = doc.meta.orientation;
    let (width_mm, height_mm) = orientation.a4_mm();
    json!({ "size": "A4", "orientation": orientation.name(), "width_mm": width_mm, "height_mm": height_mm })
}

/// 인쇄 요약(`print_snapshot`)의 쪽 크기 `(폭, 높이)` mm. 요약이 Rust 가 만든 것이라 없거나 어긋나면 오류.
pub fn snapshot_page_mm(snapshot: &Json) -> Result<(f64, f64), String> {
    let page = &snapshot["page"];
    match (page["width_mm"].as_f64(), page["height_mm"].as_f64()) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Ok((w, h)),
        _ => Err("인쇄 요약에 쪽 크기가 없습니다".into()),
    }
}

/// 종류별 명령이 모이는 자리(P2-C1): `match (kind, name)` 이 종류별 명령을 나눈다. 문서는 읽기만 한다 — 바꾸는 일은 op 로만.
fn kind_json(doc: &Document, kind: &str, name: &str, args: &Json) -> Result<Json, String> {
    match (kind, name) {
        ("image", "inspect") => pad_file::assets::inspect(doc, args),
        ("sheet", "transform") => pad_core::regions::sheet::transform(args),
        ("drawing", "solve" | "drag") => drawing_solve(args),
        _ => Err(format!("영역 종류 '{kind}' 에 명령 '{name}' 이 없습니다")),
    }
}

fn not_open(id: &str) -> String {
    format!("열려 있지 않은 문서입니다: {id}")
}

/// 문서 옆 저널 경로: `<이름>.odpad` → `<이름>.odpad.journal`.
fn journal_path_of(odpad: &Path) -> PathBuf {
    let mut s = odpad.as_os_str().to_owned();
    s.push(".journal");
    PathBuf::from(s)
}

/// 새 문서의 바탕. 파일 판은 현재 판, 단위계는 SI `[사용자 2026-11-06]`, 구역 하나(편집이 영역을 넣을 곳).
fn blank_doc() -> Document {
    let mut doc = Document::default();
    doc.meta.format_version = pad_file::FORMAT_VERSION;
    doc.meta.units_system = "SI".into();
    doc.sections.push(Section { id: "s1".into(), kind: SectionKind::Flow, ..Section::default() });
    doc
}

/// 저널이 없으면 시작한다(바탕 = 지금 문서). 못 하면 오류 — 저널 없이는 편집하지 않는다.
fn ensure_journal(open: &mut Open, id: &str, data_dir: Option<&Path>) -> Result<(), String> {
    if open.journal.is_some() {
        return Ok(());
    }
    let path = match (&open.path, &open.scratch) {
        (Some(p), _) => journal_path_of(p),
        (None, Some(s)) => s.clone(),
        (None, None) => {
            let dir = data_dir.ok_or("저널을 둘 앱 데이터 폴더가 없습니다")?.join("journals");
            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
            let p = dir.join(format!("new-{stamp}-{id}.odpad.journal"));
            open.scratch = Some(p.clone());
            p
        }
    };
    let journal = Journal::start(&path, open.engine.document())
        .map_err(|e| format!("편집 저널을 시작하지 못해 편집하지 않았습니다 ({}): {e}", path.display()))?;
    open.journal = Some(journal);
    Ok(())
}

/// 문서에 실제 적용된 op 를 저널에 덧붙인다. 실패하면 저널을 놓는다(다음 편집이 현재 문서를 바탕으로 새로 시작).
fn append_journal(open: &mut Open, op: &EditOp) -> Result<(), String> {
    let journal = open.journal.as_mut().ok_or("편집 저널이 없습니다")?;
    let written = journal.append(std::slice::from_ref(op));
    if let Err(e) = written {
        open.journal = None;
        return Err(e.to_string());
    }
    Ok(())
}

/// 저널을 놓고 파일을 지운다. 덧붙이기 실패로 저널을 놓은 뒤 남은 낡은 파일도 함께 지운다
/// (남기면 다음에 열 때 이미 버린 편집을 복구하자고 묻는다).
/// 내보내기 읽는 순서의 카드 id들(보드 설계서 6절) — 화면 '읽는 순서 미리 보기' 번호의 원본. 보드가 없으면 null. 번호를 화면(JS)이 다시 셈하지 않는다(묶음 틀·영역 없는 카드 처리가 한 곳에 있게).
fn board_order_json(doc: &Document) -> Json {
    if doc.board.is_empty() { Json::Null } else { json!(pad_file::board::card_order(doc)) }
}

/// 보드 파일의 인쇄 요약을 읽는 순서로 고친다(보드 설계서 6절): 영역을 `reading_order` 순서로 다시 줄 세우고, 이름 붙은 구역(카드 제목·묶음 틀 이름)마다 제목 글 영역을 앞에 끼운다.
/// 인쇄 화면(`print.js`)은 영역 목록을 그대로 찍으므로 순서만 바꾸면 된다. 영역이 안 든 구역·숨긴 구역의 제목은 싣지 않는다. 선정기 영역·거른 표 카드의 모습(본 줄·★·부품 표)은 `board_print_items` 가 같은 항목으로 따로 싣는다.
fn board_print_order(snapshot: &mut Json, doc: &Document) {
    /// 이름 붙은 구역 하나 = (제목 단계, 구역 id, 이름).
    type Head = (u8, String, String);
    /// (이 영역 앞에 낼 제목들, 영역 id).
    type Step = (Vec<Head>, String);
    fn walk(sections: &[Section], depth: u8, out: &mut Vec<Step>, pending: &mut Vec<Head>) {
        for s in sections {
            if let Some(name) = s.name.as_deref().filter(|n| !n.is_empty()) {
                pending.push((depth.min(6), s.id.clone(), name.to_owned()));
            }
            for r in &s.regions {
                out.push((std::mem::take(pending), r.id.clone()));
            }
            walk(&s.children, depth.saturating_add(1), out, pending);
        }
    }
    let ordered = pad_file::board::reading_order(doc);
    let mut plan = Vec::new();
    walk(&ordered.sections, 1, &mut plan, &mut Vec::new());
    let Some(regions) = snapshot["regions"].as_array_mut() else { return };
    let mut by_id: HashMap<String, Json> = std::mem::take(regions).into_iter().filter_map(|r| Some((r["id"].as_str()?.to_owned(), r))).collect();
    let mut out = Vec::new();
    let mut titles = 0;
    for (heads, id) in plan {
        let Some(region) = by_id.remove(&id) else { continue };
        for (level, section, name) in heads {
            titles += 1;
            let body = json!({ "type": "doc", "content": [{ "type": "heading", "attrs": { "level": level }, "content": [{ "type": "text", "text": name }] }] });
            out.push(json!({
                "section": section, "id": format!("board-title-{titles}"), "kind": "text", "source": "", "show_steps": false, "hide_keywords": false, "latex": null,
                "defines": [], "reads": [], "tags": [], "memo": "", "canvas": null, "body": body,
            }));
        }
        out.push(region);
    }
    *regions = out;
}

/// 보드 원문 → 화면 JSON(보드 없음·못 읽는 글은 null — 디코더가 이미 모양을 검사했다).
fn board_json(board: &str) -> Json {
    if board.is_empty() { Json::Null } else { serde_json::from_str(board).unwrap_or(Json::Null) }
}

/// 판(보드 설계서 2.1·4.3): `.odboard` 이름이고 보드가 있는 열린 문서.
fn is_board(open: &Open) -> bool {
    !open.engine.document().board.is_empty() && open.path.as_deref().is_some_and(|p| has_ext(p, "odboard"))
}

fn clear_journal(open: &mut Open) -> Result<(), String> {
    let at = open.path.as_deref().map(journal_path_of).or_else(|| open.scratch.clone());
    if let Some(journal) = open.journal.take() {
        journal.clear().map_err(|e| e.to_string())?;
    }
    at.map_or(Ok(()), |at| Journal::discard(at).map_err(|e| e.to_string()))
}

/// 사용자 알림 글. 주 판이 같고 부 판만 낮은 파일('옛 판')은 읽기만 하고 저장 때 올라갈 뿐이라 알리지 않는다
/// (부 판을 올릴 때마다 모든 기존 문서에 뜨는 잡음, 리더 2026-11-08). 주 판이 낮은 파일은 그대로 알린다.
fn warn_texts(warnings: &[pad_file::Warning]) -> Vec<String> {
    warnings
        .iter()
        .filter(|w| !matches!(w, pad_file::Warning::OlderVersion { file } if file.0 == pad_file::FORMAT_VERSION.0))
        .map(ToString::to_string)
        .collect()
}

/// 라이브러리 폴더의 기본 위치 `[AI 제안]`: 앱 로컬 데이터 폴더 아래 `library`(윈도 %LOCALAPPDATA%/<식별자>/library). 앱이 시작 때 스스로 정하고, 만들지 않는다.
pub fn default_library_dir(app_local_data: &Path) -> PathBuf {
    app_local_data.join("library")
}

impl Docs {
    /// 열린 문서의 실행 신뢰. 외부 경로는 매번 실제 경로를 확인한다.
    pub fn is_trusted(&self, id: &str) -> Result<bool, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        Ok(open.trusted(&self.trust))
    }

    /// 후속 코드 실행 진입점도 실행 직전에 이 검사를 거친다.
    pub fn require_trusted(&self, id: &str) -> Result<(), String> {
        if self.is_trusted(id)? { Ok(()) } else { Err(format!("unsupported: {}", trust::BLOCKED)) }
    }

    /// 승인창에 표시할 열린 문서의 경로. 웹에서 임의 경로를 승인할 수 없다.
    pub fn trust_path(&self, id: &str) -> Result<PathBuf, String> {
        let path = match self.projects.get(id) {
            Some(p) => p.path.clone(),
            None => self.open.get(id).ok_or_else(|| not_open(id))?.path.clone().ok_or("먼저 문서를 저장해 주세요")?,
        };
        if try_real(&path).is_none_or(|real| real != simplified(path.clone())) {
            return Err(PATH_CHANGED.into());
        }
        Ok(path)
    }

    /// 네이티브 확인창에서 승인한 뒤에만 부른다. 저장 실패 때는 신뢰가 넓어지지 않는다.
    pub fn trust_document(&mut self, id: &str, approved: &Path, folder: bool) -> Result<Json, String> {
        let path = self.trust_path(id)?;
        if path != approved { return Err(PATH_CHANGED.into()); }
        self.trust.approve(&path, folder)?;
        if let Some(open) = self.open.get_mut(id) { open.held = false; }
        for open in self.open.values_mut() {
            let env = AppEnv(open.trusted(&self.trust).then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, open.trusted(&self.trust));
            on_pool(|| open.engine.recompute_all(&env, &self.units))?;
        }
        if self.projects.contains_key(id) {
            return self.project_summary(id);
        }
        let summary = self.summary_of(id)?;
        Ok(summary)
    }

    /// 코드 영역의 파일 쓰기용 저장 대화상자 승인(`approve_picked_any` 의 저장판): 신뢰한 문서 `id`·고른 경로·쓸 내용의 지문 `digest` 에 묶인다.
    /// 문서·PDF 저장 대화상자(`approve_picked`)의 인정은 여기로 넘어오지 않는다. 앱의 승인 진입점은 `approve_write`(대상·내용을 확인하고 이 함수를 부른다).
    pub fn approve_code_write(&mut self, id: &str, picked: Option<PathBuf>, exts: &[&str], digest: u64) -> Result<Option<String>, String> {
        self.require_trusted(id)?;
        self.approve_for(picked, exts, true, Some((id, digest)))
    }

    /// 파일 쓰기 함수용 승인 자리: 실행 신뢰와, 이 문서가 `approve_code_write` 로 받은 해당 경로·해당 내용(`digest`) 승인이 모두 필요하다.
    /// 승인은 한 번만 소비하며 호출자는 돌려준 실제 경로에만 쓴다. 승인한 뒤 내용이 바뀌었으면 그 승인을 버리고 오류다.
    /// 문서 저장 승인과 실행 신뢰는 서로 부여하지 않는다.
    pub fn take_write_approval(&mut self, id: &str, path: impl Into<Resolved>, digest: u64) -> Result<PathBuf, String> {
        self.require_trusted(id)?;
        let path = path.into();
        let real = try_real(Path::new(&path.text)).filter(|p| *p == path.real).ok_or(PATH_CHANGED)?;
        let key = lex_key(&real);
        let Some((_, approved)) = self.code_ok.get(&key).filter(|(doc, _)| doc == id).filter(|_| Path::new(&path.text).is_absolute()) else {
            return Err("파일 쓰기는 저장 대화상자의 명시 승인이 필요합니다".into());
        };
        let changed = *approved != digest;
        self.code_ok.remove(&key);
        if changed {
            return Err("승인한 뒤 내용이 바뀌었습니다 — 다시 승인하세요".into());
        }
        Ok(real)
    }

    fn trust_view(&self, id: &str, mut view: Json) -> Json {
        if self.is_trusted(id) == Ok(false) && view["kind"].as_str().is_some_and(trust::code_kind) {
            view["source_kind"] = view["kind"].clone();
            view["kind"] = json!("untrusted_code");
            view["document_id"] = json!(id);
        }
        view
    }

    fn trust_update(&self, id: &str, mut update: Json) -> Json {
        if let Some(views) = update["changed"].as_array_mut() {
            for view in views { *view = self.trust_view(id, view.take()); }
        }
        update
    }

    /// 로컬 라이브러리 폴더를 알려 준다(`lib` 함수가 읽는 표 csv 의 뿌리, 문서 폴더와 따로).
    pub fn set_library_dir(&mut self, dir: PathBuf) {
        self.library_dir = Some(dir);
    }

    /// 메뉴 '라이브러리 폴더 열기'(W7-9 LB4): 폴더가 없으면 사용자가 연 이 순간에 만들고 경로를 돌려준다(여는 일은 호스트 몫).
    /// 시작 때는 만들지 않는다 — 없으면 `lib()` 가 `lib_missing` 이고, 사용자는 이 메뉴로 폴더를 만들어 CSV 를 넣는다 `[AI 제안]`.
    pub fn library_dir_ensure(&self) -> Result<PathBuf, String> {
        let dir = self.library_dir.clone().ok_or("라이브러리 폴더가 설정되지 않았습니다")?;
        fs::create_dir_all(&dir).map_err(|e| format!("{}: 폴더를 만들지 못했습니다: {e}", dir.display()))?;
        Ok(dir)
    }

    /// 앱 데이터 폴더를 알려 준다(경로 없는 문서의 저널). 못 정하면 그런 문서는 편집을 거부한다.
    pub fn set_data_dir(&mut self, dir: PathBuf) {
        self.trust = trust::Trust::load(&dir);
        let saved = fs::read_to_string(dir.join(UI_STATE_FILE)).ok().and_then(|t| serde_json::from_str::<Json>(&t).ok());
        let tabs = saved.as_ref().and_then(|v| v.get("tabs")?.as_array());
        // 탭마다 `real`(앱이 쓴 실제 경로, 못 풀었으면 null). 없는 옛 형식 항목만 지금 한 번 풀어 결과(실패 포함)를 기억한다.
        self.restorable = tabs
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let shown = shown_text(Path::new(t.get("path")?.as_str()?));
                let real = match t.get("real") {
                    Some(Json::String(real)) => Some(real.clone()),
                    Some(_) => None,
                    None => try_real(Path::new(&shown)).map(|r| r.to_string_lossy().into_owned()),
                };
                Some((shown, real))
            })
            .collect();
        self.data_dir = Some(dir);
    }

    /// 대화상자가 고른 경로를 인정 경로로 넣고 웹에 돌려줄 글(고른 글자 그대로 - 표시 경로)을 낸다. 취소(None)는 None.
    /// 확장자는 `ext`: 열기는 다른 확장자를 거절하고 열기 인정에만 넣는다. 저장(`saving`)은 확장자가 `ext` 가 아니면 `.ext` 를 덧붙이고
    /// (그 이름의 파일이 이미 있으면 덮어쓰기 확인을 못 거쳤으므로 거절) 저장 인정에만 넣는다.
    pub fn approve_picked(&mut self, picked: Option<PathBuf>, ext: &str, saving: bool) -> Result<Option<String>, String> {
        self.approve_picked_any(picked, &[ext], saving)
    }

    /// 확장자 목록을 받는 대화상자용(P2-C1): 같은 규칙에 `exts` 중 하나면 통과한다. 저장은 목록의 첫 확장자를 덧붙인다.
    /// 인정 경로에 들어가도 열기·저장 명령(`web_doc_path`)은 `.odpad`·`.odboard` 만 받는다 — 다른 확장자는 이 경로를 쓰는 종류 명령이 읽는다.
    pub fn approve_picked_any(&mut self, picked: Option<PathBuf>, exts: &[&str], saving: bool) -> Result<Option<String>, String> {
        self.approve_for(picked, exts, saving, None)
    }

    /// `code_for`(문서 id, 쓸 내용 지문)가 있으면 저장 인정 대신 그 문서의 코드 쓰기 승인(`code_ok`)으로 넣는다.
    fn approve_for(&mut self, picked: Option<PathBuf>, exts: &[&str], saving: bool, code_for: Option<(&str, u64)>) -> Result<Option<String>, String> {
        let Some(mut path) = picked else { return Ok(None) };
        let &ext = exts.first().ok_or("확장자 목록이 비었습니다")?;
        if saving && !exts.iter().any(|e| has_ext(&path, e)) {
            let mut named = path.into_os_string();
            named.push(format!(".{ext}"));
            path = PathBuf::from(named);
            if path.exists() {
                return Err(format!("{}: 이미 있는 파일입니다. 확장자(.{ext})까지 써서 저장하세요", path.display()));
            }
        }
        if !exts.iter().any(|e| doc_name_ok(&path, e)) {
            return Err(format!("{}: 절대 경로의 .{ext} 파일이 아닙니다", path.display()));
        }
        let shown = shown_text(&path);
        let real = real_path(&path);
        let real_text = real.to_str().ok_or_else(|| format!("{}: 경로를 글로 바꿀 수 없습니다", real.display()))?.to_owned();
        let key = lex_key(&real);
        match (saving, code_for) {
            (true, Some((id, digest))) => drop(self.code_ok.insert(key, (id.to_owned(), digest))),
            (true, None) => drop(self.save_ok.insert(key)),
            (false, _) => drop(self.open_ok.insert(key)),
        }
        self.picked.insert(shown.clone(), real_text);
        Ok(Some(shown))
    }

    /// 열기로 인정된 경로인가(`shown` = 웹이 넘긴 글, `real` = 그것을 푼 실제 경로): 열기 대화상자·Rust 쪽 길로 받은 경로, 이미 열린 문서, 시작 때 탭 목록.
    /// 파일시스템을 부르지 않는다. 탭 목록의 항목은 표시 경로로 찾아, 그때 저장해 둔 실제 경로와 지금 푼 것이 같을 때만 인정한다(다르면 오류 글).
    fn open_known(&self, shown: &str, real: &Path) -> Result<bool, String> {
        let key = lex_key(real);
        if self.open_ok.contains(&key)
            || self.open.values().any(|o| o.path.as_deref().is_some_and(|p| lex_key(p) == key))
            || self.projects.values().any(|p| lex_key(&p.path) == key)
        {
            return Ok(true);
        }
        match self.restorable.get(shown) {
            None => Ok(false),
            Some(None) => Ok(true),
            Some(Some(was)) if lex_key(Path::new(was)) == key => Ok(true),
            Some(Some(_)) => Err(PATH_CHANGED.into()),
        }
    }

    /// 웹뷰가 넘긴 문서 경로 검사: 절대 경로의 `.odpad`·`.odboard` 이고 `known(표시 경로, 실제 경로)` 가 인정하는 경로여야 한다. 푼 실제 경로를 돌려준다(이후 읽기·쓰기는 이 경로로).
    fn web_doc_path(&self, path: &Resolved, known: impl Fn(&Self, &str, &Path) -> Result<bool, String>) -> Result<PathBuf, String> {
        let p = Path::new(&path.text);
        if !DOC_EXTS.iter().any(|e| doc_name_ok(p, e)) {
            return Err(format!("{}: 절대 경로의 .odpad·.odboard 파일이 아닙니다", path.text));
        }
        if known(self, &shown_text(p), &path.real)? {
            return Ok(path.real.clone());
        }
        Err(format!("{}: 열기·저장 대화상자나 지난번 탭 목록에서 온 경로가 아니라 거절했습니다", path.text))
    }

    /// 웹뷰 요청의 열기: 열기로 인정된 경로만. 돌려주는 요약·복구 질문의 경로는 웹이 넘긴 글(표시 경로) 그대로다.
    pub fn open_from_web(&mut self, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        let real = self.web_doc_path(&path, Self::open_known)?;
        self.open_as(&real, Some(&shown_text(Path::new(&path.text))))
    }

    /// (폰 가져오기, R0748) 같은 파일이 이미 열려 있고 저장 안 한 편집이 있는가 — 가져오기가 '같은 내용' 이라며 그 문서를 열면 편집 중인 화면이 뜨고 방금 고른 파일 내용이 아니므로, 이런 파일은 같은 내용 맞춤에서 뺀다.
    pub fn has_unsaved_edits_at(&self, path: &Path) -> bool {
        let want = lex_key(&real_path(path));
        self.open.values().any(|o| o.dirty() && o.path.as_deref().is_some_and(|p| lex_key(&real_path(p)) == want))
    }

    /// (폰 내보내기, R0748) 저장 대화상자(`approve_picked*`, saving)가 이 경로를 인정해 둔 채 아직 쓰이지 않았는가. 내보내기 명령이 남의 임시 파일을 지우지 않도록, 승인 안 된 경로는 손대기 전에 거른다.
    pub fn save_approved(&self, path: &Resolved) -> bool {
        self.save_ok.contains(&lex_key(&path.real))
    }

    /// 저장된 문서의 폴더(문서 폴더). 저장 안 한 문서는 `what` 으로 시작하는 오류 — csv·xlsx 가져오기가 복사해 들일 자리다(폰, R0748).
    pub fn doc_folder(&self, id: &str, what: &str) -> Result<PathBuf, String> {
        self.doc_dir(id, what)
    }

    /// 웹뷰 요청의 다른 이름으로 저장: 저장 대화상자가 고른 경로이거나 그 문서 자신의 경로만(열기 인정으로는 안 된다).
    pub fn save_as_from_web(&mut self, id: &str, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        let own = self.open.get(id).and_then(|o| o.path.as_deref()).map(lex_key);
        let real = self.web_doc_path(&path, |d, _, real| {
            let key = lex_key(real);
            Ok(d.save_ok.contains(&key) || own.as_deref() == Some(key.as_str()))
        })?;
        self.save_ok.remove(&lex_key(&real)); // 문서 저장 인정은 이 저장에서 소비한다
        self.save_as_shown(id, &real, shown_text(Path::new(&path.text)))
    }

    /// 웹뷰 요청의 배포용 저장(W6-3 P2-X6): 저장 대화상자가 고른 경로에 사본을 쓴다 — 보호 구역은 결과만 남고 식은 없다.
    /// 원본 파일과 이 문서의 상태(경로·저널·저장 안 함 표시)는 바뀌지 않고, 대상 옆에 저널·결과 파일을 미리 만들지 않는다(내보내기가 그 파일이 있으면 거절하므로).
    /// 거절(결과 없는 보호 영역 id 목록·같은 파일·옆 파일 이름 등)은 오류 글 그대로 돌려준다 — 사본은 한 바이트도 쓰지 않은 채다.
    pub fn save_protected_from_web(&mut self, id: &str, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        let real = self.web_doc_path(&path, |d, _, real| Ok(d.save_ok.contains(&lex_key(real))))?;
        self.save_ok.remove(&lex_key(&real)); // 문서 저장 인정은 이 저장에서 소비한다
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let looks = Looks::of(open.engine.document()); // 원본 화면과 같은 글: 결과 서식·표시 단위계를 따른다
        let units = open.engine.units(&self.units);
        let report = pad_file::export_protected(&open.engine, &|region, e| result_json(&looks.displayed(e, &units).unwrap_or_else(|| e.clone()), looks.format(region)), &units, open.path.as_deref(), &real, &|| Ok(()))
            .map_err(|e| format!("배포용으로 저장하지 못했습니다: {e}"))?;
        Ok(json!({ "path": shown_text(Path::new(&path.text)), "missing": report.missing }))
    }

    /// 웹뷰 요청의 PDF 경로: `pdf_path` 꼴이고 PDF 저장 대화상자가 고른 경로만. 푼 실제 경로를 돌려준다.
    pub fn print_target(&self, path: impl Into<Resolved>) -> Result<PathBuf, String> {
        let path = path.into();
        let p = pdf_path(&path.text)?;
        if p.file_name().is_some_and(|n| n.to_string_lossy().contains(':')) || !self.save_ok.contains(&lex_key(&path.real)) {
            return Err(format!("{}: PDF 저장 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        Ok(path.real)
    }

    /// PDF 저장 대화상자의 기본 위치·이름: 문서 경로의 `.pdf`.
    pub fn pdf_default(&self, id: &str) -> Option<PathBuf> {
        Some(self.open.get(id)?.path.as_ref()?.with_extension("pdf"))
    }

    /// 웹뷰가 넘긴 저널 경로 검사: 앱 데이터 폴더의 새 문서 저널이거나, 열기로 인정된 문서 옆 저널.
    /// 쓸 저널 경로(문서 쪽은 정규화한 것)와, 문서 옆 저널이면 그 문서의 표시 경로를 돌려준다.
    fn web_journal(&self, journal: &str) -> Result<(String, Option<String>), String> {
        let Some(odpad) = self.odpad_of(&Self::journal_arg(journal)?) else { return Ok((journal.to_owned(), None)) };
        let real = self.web_doc_path(&Resolved::from(odpad.to_string_lossy().as_ref()), Self::open_known)?;
        Ok((journal_path_of(&real).to_string_lossy().into_owned(), Some(shown_text(&odpad))))
    }

    /// 웹뷰 요청의 복구: 열기가 돌려준 질문의 저널만.
    pub fn recover_from_web(&mut self, journal: &str) -> Result<Json, String> {
        let (journal, shown) = self.web_journal(journal)?;
        self.recover_as(&journal, shown.as_deref())
    }

    /// 웹뷰 요청의 저널 버림.
    pub fn discard_from_web(&mut self, journal: &str) -> Result<Json, String> {
        let (journal, shown) = self.web_journal(journal)?;
        self.discard_as(&journal, shown.as_deref())
    }

    /// 계산서 임시 폴더를 바꾼다(기본 `<OS 임시>/OdysseySelector/calc-sheets`). 시험이 쓴다.
    pub fn set_sheet_dir(&mut self, dir: PathBuf) {
        self.sheet_dir = dir;
    }

    /// 묶인 셀렉터 엔진을 알려 준다. 이미 열린 문서는 바로 이 엔진으로 전부 다시 계산한다(셀렉터 결과와 그 하류가 옛 엔진 값으로 남지 않게).
    pub fn set_selector(&mut self, engine: Arc<dyn SelectorEngine>) -> Result<(), String> {
        self.bump_selector_gen();
        self.selector = Some(engine);
        for open in self.open.values_mut() {
            let env = AppEnv(open.trusted(&self.trust).then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, open.trusted(&self.trust));
            on_pool(|| open.engine.recompute_all(&env, &self.units))?;
        }
        Ok(())
    }

    /// 엔진(팩) 세대를 올려, 이미 만든 후보 작업이 옛 팩 기준 입력으로 새 팩 코드를 부르지 않게 한다. 팩을 바꿔 끼우기 전에 부른다(`PackHost`).
    pub fn bump_selector_gen(&self) {
        self.selector_gen.fetch_add(1, Ordering::SeqCst);
    }

    /// 기호 엔진을 바꾼다(시험·설치 경로 지정용). 열린 문서는 바로 이 엔진으로 전부 다시 계산한다.
    pub fn set_symbolic(&mut self, host: Arc<SymHost>) -> Result<(), String> {
        self.sym = host;
        for open in self.open.values_mut() {
            open.view = Arc::new(DocSym::new(Arc::clone(&self.sym), Arc::clone(&self.userfunc)));
            let env = AppEnv(open.trusted(&self.trust).then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, open.trusted(&self.trust));
            on_pool(|| open.engine.recompute_all(&env, &self.units))?;
        }
        Ok(())
    }

    /// Python 사용자 함수 보조를 바꾼다(시험·설치 경로 지정용). `set_symbolic` 과 같다: 열린 문서는 바로 전부 다시 계산한다.
    pub fn set_userfunc(&mut self, host: Arc<UserFuncHost>) -> Result<(), String> {
        self.userfunc = host;
        for open in self.open.values_mut() {
            open.view = Arc::new(DocSym::new(Arc::clone(&self.sym), Arc::clone(&self.userfunc)));
            let env = AppEnv(open.trusted(&self.trust).then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, open.trusted(&self.trust));
            on_pool(|| open.engine.recompute_all(&env, &self.units))?;
        }
        Ok(())
    }

    /// 묶인 엔진의 도구 목록(화면의 '셀렉터 영역 넣기'·핀 이름표). 엔진이 없으면 빈 배열.
    pub fn selector_tools(&self) -> Json {
        Json::Array(self.selector.as_ref().map(|e| e.tool_list()).unwrap_or_default())
    }

    /// 후보 사용률 그래프의 한 번 일(사용자가 '후보 그래프'를 누를 때만): 그 영역이 마지막 재계산에서 엔진에 보낸 입력(`scene_inputs` — 3D 도식과 같은 것)을 쥔다.
    /// 영역이 셀렉터가 아니거나 아직 엔진에 입력을 보낸 적이 없으면(오류·지원 안 함·미계산), 또는 계산하지 않은 편집이 쌓여 있으면 오류. 문서 잠금 안에서는 쥐기만 하고, 엔진 호출(`run`)은 잠금 밖에서 한다.
    pub fn candidates_job(&self, id: &str, region: &str) -> Result<CandidatesJob, String> {
        self.held_candidates(id, region, JobKind::Graph)
    }

    /// 일부 조건만 넣은 후보 목록의 한 번 일(R0741, 사용자가 '후보 목록'을 누를 때만). 입력은 [`Docs::candidates_job`] 과 같은 것에서 **빈 칸(null)을 뺀** 뒤 `partial: true` 를 더한다 —
    /// 엔진은 입력에 실제로 든 키만 '넣은 조건' 으로 보고(빠진 키를 기본값으로 판정하지 않는다) 나머지에 기대는 항목은 '판정 못 함' 으로 둔다.
    pub fn partial_job(&self, id: &str, region: &str) -> Result<CandidatesJob, String> {
        self.held_candidates(id, region, JobKind::Partial)
    }

    /// 호환 형번 절의 한 번 일(R0741 결함 찾기 7, 사용자가 절을 펼칠 때만). 재계산은 호환 절을 만들지 않으므로(응답 120~300 KB) 여기서 같은 입력에 `compat: true` 만 더해 따로 부른다.
    /// `compat` 선언이 없는 도구는 거절. 낡음 막이·잠금 규칙은 후보 그래프와 같다.
    pub fn compat_job(&self, id: &str, region: &str) -> Result<CandidatesJob, String> {
        self.held_candidates(id, region, JobKind::Compat)
    }

    fn held_candidates(&self, id: &str, region: &str, kind: JobKind) -> Result<CandidatesJob, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        if !open.trusted(&self.trust) {
            return Err("신뢰하지 않는 문서라 선정기 엔진을 부르지 않습니다".into());
        }
        let engine = Arc::clone(self.selector.as_ref().ok_or("선정기 엔진이 묶여 있지 않습니다")?);
        // 수동 계산 모드에서 계산하지 않은 편집이 쌓였으면 남은 `scene_inputs` 는 옛 입력이다 — 그래프를 구하지 않는다(화면의 열린 그래프도 같은 낡음 표시(`calc.stale`)로 바뀐다).
        if open.engine.stale() {
            return Err(format!("{STALE_INPUT}: 입력이 바뀜 — 계산하지 않은 편집이 있습니다. 먼저 계산하세요"));
        }
        let mut tool = None;
        each_region(&open.engine.document().sections, &mut |_, r| {
            if r.id == region && let RegionBody::Selector(spec) = &r.body {
                tool = Some(spec.tool_id.clone());
            }
        });
        let tool = tool.ok_or_else(|| format!("선정기 영역이 아닙니다: {region}"))?;
        if kind == JobKind::Compat && !engine.has_compat(&tool) {
            return Err(format!("계산 항목 '{tool}' 에는 호환 형번 절이 없습니다"));
        }
        let input = open
            .engine
            .results()
            .regions
            .get(region)
            .and_then(|e| e.scene_inputs.clone())
            .ok_or("이 영역은 계산된 입력이 없어 후보를 구할 수 없습니다 — 입력과 결과를 먼저 확인하세요")?;
        let shown = Arc::clone(&input);
        let input = match kind {
            JobKind::Graph => input,
            JobKind::Partial => partial_input(&input)?,
            JobKind::Compat => compat_input(&input)?,
        };
        let epoch = Arc::clone(&self.selector_gen);
        let at = epoch.load(Ordering::SeqCst);
        Ok(CandidatesJob { engine, tool, input, shown, epoch, at, kind })
    }

    /// 링크 카드 미리보기(R0726 연동 2단계, ErgoDesigner `docs/연동.md` §2): `path` 문서의 `region` 영역이 지금 보여 주는 값.
    /// 열려 있는 문서는 화면이 보이는 그 결과(저장 전 편집 포함)를 잠금 안에서 바로 돌려주고, 열려 있지 않으면 잠금 밖에서 돌릴 [`PeekJob`] 을 쥔다
    /// (파일을 읽고 계산하므로 오래 걸릴 수 있다 — 부르는 쪽이 시간 상한을 두고 넘으면 [`PeekJob::cancel`] 한다). 문서가 없으면 오류.
    pub fn peek(&self, path: &Path, region: &str) -> Result<Peek, String> {
        if let Some(id) = self.id_of_path(path) {
            let open = self.open.get(&id).ok_or_else(|| not_open(&id))?;
            return Ok(Peek::Ready(peek_of(&open.engine, &self.units, region, true)));
        }
        if !path.is_file() {
            return Err(format!("문서를 찾을 수 없습니다: {}", path.display()));
        }
        // 열 때와 같은 신뢰 규칙(`insert`): 신뢰 목록에 있는 문서만 셀렉터·코드를 돌린다. 아니면 그 영역은 `unsupported` 값이라 카드가 '확인 못 함'으로 낸다.
        let allowed = self.trust.contains(path);
        Ok(Peek::Job(PeekJob {
            path: path.to_path_buf(),
            region: region.to_owned(),
            selector: allowed.then(|| self.selector.clone()).flatten(),
            units: self.units.clone(),
            allowed,
            cancel: Arc::new(AtomicBool::new(false)),
        }))
    }

    /// 열린 문서(시험·진단용).
    pub fn document(&self, id: &str) -> Option<&Document> {
        self.open.get(id).map(|o| o.engine.document())
    }

    fn summary(&self, id: &str, warnings: Vec<String>) -> Result<Json, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let allowed = open.trusted(&self.trust);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, allowed);
        let units = open.engine.units(&self.units);
        let shown = Shown::of(&open.engine, &self.units);
        let results: BTreeMap<&String, Json> = shown.results.iter().map(|(k, v)| (k, shown.result(k, v))).collect();
        Ok(json!({
            "id": id,
            "path": open.shown,
            "title": open.engine.document().meta.title,
            "page": page_json(open.engine.document()),
            "meta_styles": open.engine.document().meta.styles,
            "header_footer": open.engine.document().meta.header_footer,
            "settings": settings_json(open.engine.document()),
            "regions": shown.views.iter().map(|v| self.trust_view(id, v.json(&units))).collect::<Vec<_>>(),
            "sections": sections_json(&open.engine, &env, &units),
            "board": board_json(&open.engine.document().board),
            "board_order": board_order_json(open.engine.document()),
            "trust": {"trusted": self.is_trusted(id)?, "can_approve": open.path.is_some(), "write_approval_required": true},
            "results": results,
            "can_undo": open.engine.can_undo(),
            "can_redo": open.engine.can_redo(),
            "dirty": open.dirty(),
            "seq": open.seq.load(Ordering::SeqCst),
            "warnings": warnings,
        }))
    }

    /// 이미 열린 문서의 요약(탭을 바꿀 때 화면이 그 문서를 다시 그린다). 편집·열기와 같은 모양이다.
    pub fn summary_of(&self, id: &str) -> Result<Json, String> {
        self.summary(id, Vec::new())
    }

    /// 창 틀 상태(탭 모음·테마)를 둔 파일: 앱 데이터 폴더의 json 하나. 문서 파일(.odpad)은 건드리지 않는다.
    fn ui_state_path(&self) -> Result<PathBuf, String> {
        self.data_dir.as_ref().map(|d| d.join(UI_STATE_FILE)).ok_or_else(|| "앱 데이터 폴더가 없습니다".to_string())
    }

    /// 저장된 창 틀 상태 글. 파일이 없으면(처음 켬) 빈 글 — 화면이 빈 상태로 시작한다. 읽기 실패는 오류.
    pub fn ui_state_load(&self) -> Result<String, String> {
        let path = self.ui_state_path()?;
        match fs::read_to_string(&path) {
            Ok(text) => Ok(self.without_sheet_tabs(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// 창 틀 상태를 쓴다. JSON 이 아니거나 `UI_STATE_MAX` 를 넘으면 거절하고, 임시 파일에 쓴 뒤 바꿔 넣어 반쯤 쓴 파일이 남지 않게 한다.
    /// 탭은 표시 경로 글자 비교만으로 거르고(파일시스템을 부르지 않는다) 탭마다 `real`(열 때의 실제 경로)을 백엔드가 직접 쓴다 -
    /// 웹이 보낸 `real` 은 버린다. 다음 시작이 표시 경로를 다시 풀어 이 값과 같을 때만 그 탭을 인정한다.
    pub fn ui_state_save(&self, text: &str) -> Result<(), String> {
        if text.len() > UI_STATE_MAX {
            return Err(format!("창 틀 상태가 너무 큽니다({} 바이트 > {UI_STATE_MAX})", text.len()));
        }
        let mut state = serde_json::from_str::<Json>(text).map_err(|e| format!("창 틀 상태가 JSON 이 아닙니다: {e}"))?;
        let roots = self.sheet_roots();
        // 인정 경로가 아닌 탭은 쓰지 않는다: 웹이 쓴 경로가 다음 시작의 `restorable` 로 인정 범위를 넓히지 못하게.
        drop_tabs(&mut state, |tab, p| {
            let Some(real) = self.tab_real(p) else { return false };
            if inside(&roots, p) || real.as_deref().is_some_and(|r| inside(&roots, r)) {
                return false;
            }
            tab["real"] = real.map_or(Json::Null, Json::String);
            true
        });
        let path = self.ui_state_path()?;
        let tmp = path.with_extension("json.tmp");
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        fs::write(&tmp, state.to_string()).and_then(|()| fs::rename(&tmp, &path)).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// 계산서 임시 폴더의 글자 위치(`lexical`)와 그 실제 위치. 실제 위치를 푸는 건 로컬 임시 폴더 하나뿐이다.
    fn sheet_roots(&self) -> Vec<Vec<String>> {
        let mut roots = vec![lexical(&self.sheet_dir)];
        if let Ok(real) = fs::canonicalize(&self.sheet_dir) {
            roots.push(lexical(&real));
        }
        roots
    }

    /// 읽을 때: 탭 목록에서 계산서 임시 폴더 아래 경로를 뺀다. 되살려 열면 열자마자 지워지는 파일이라 상태에 두지 않는다(쓸 때는 `ui_state_save` 가 같은 검사를 한다).
    /// 뺀 탭이 `active` 였으면 `active` 도 비운다. JSON 이 아니면 그대로 돌려준다(화면이 빈 상태로 읽는다).
    /// shortcut: 탭의 표시 경로·`real` 글자 위치만 비교(`.`·`..` 정리, ASCII 대소문자 무시) - `real` 이 없는 옛 형식 탭이 계산서 폴더를 가리키는 별칭이면 못 잡는다. 거기까지 풀려면 읽을 때마다 경로를 풀어야 한다.
    fn without_sheet_tabs(&self, text: &str) -> String {
        let Ok(mut state) = serde_json::from_str::<Json>(text) else { return text.to_string() };
        let roots = self.sheet_roots();
        let dropped = drop_tabs(&mut state, |tab, p| {
            !inside(&roots, p) && !tab.get("real").and_then(Json::as_str).is_some_and(|r| inside(&roots, r))
        });
        if dropped { state.to_string() } else { text.to_string() }
    }

    /// 상태에 실어도 되는 탭 경로 `p`(웹이 보낸 표시 경로 글자)의 실제 경로: 바깥 `None` = 모르는 탭, 안쪽 `None` = 풀지 못한 항목.
    /// 열린 문서 → 대화상자·Rust 쪽 길로 받은 경로 → 시작 때 탭 목록 순. 글자 비교만 한다.
    fn tab_real(&self, p: &str) -> Option<Option<String>> {
        let shown = shown_text(Path::new(p));
        if let Some(o) = self.open.values().find(|o| o.shown.as_deref() == Some(shown.as_str())) {
            return o.path.as_ref().map(|r| Some(r.to_string_lossy().into_owned()));
        }
        if let Some(p) = self.projects.values().find(|p| p.shown == shown) {
            return Some(Some(p.path.to_string_lossy().into_owned()));
        }
        if let Some(real) = self.picked.get(&shown) {
            return Some(Some(real.clone()));
        }
        self.restorable.get(&shown).cloned()
    }

    #[allow(clippy::too_many_arguments)] // shortcut: 인자 8개, 문서를 여는 길이 더 늘면 묶음 구조체로
    fn insert(
        &mut self,
        doc: Document,
        path: Option<PathBuf>,
        shown: Option<&str>,
        journal: Option<(Journal, PathBuf)>,
        dirty: bool,
        local_trust: bool,
        disk: Option<DiskPrint>,
    ) -> Result<String, String> {
        if let Some(p) = path.as_deref() {
            hook("opened", p);
        }
        self.cancel.store(false, Ordering::Relaxed);
        if let Some(p) = path.as_deref() {
            self.sym.load_results(&sym::results_path(p)); // 마지막으로 풀린 기호 답을 검증 전(stale)으로 먼저 보여 준다
        }
        let view = Arc::new(DocSym::new(Arc::clone(&self.sym), Arc::clone(&self.userfunc)));
        let mut engine = Engine::new(doc);
        let allowed = local_trust || path.as_deref().is_some_and(|p| self.trust.contains(p));
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*view), &self.cancel, allowed);
        on_pool(|| {
            engine.recompute_all(&env, &self.units);
        })?;
        self.next += 1;
        let id = format!("d{}", self.next);
        let (journal, scratch) = match journal {
            Some((j, p)) => (Some(j), path.is_none().then_some(p)),
            None => (None, None),
        };
        let clean_at = (!dirty).then_some(0);
        let shown = path.as_deref().map(|p| shown.map_or_else(|| shown_text(p), str::to_owned));
        self.open.insert(id.clone(), Open { local_trust, held: false, view, engine, path, shown, journal, scratch, steps: 0, clean_at, locked: None, seq: AtomicU64::new(0), asset_src: None, disk });
        Ok(id)
    }

    /// 이 파일이 지금 열려 있는 문서(`.odpad`)나 프로젝트 탭(`.mdproj`)인가 — 디자이너 동기화(R0739 4d)가 열린 계산서를 바깥 변경으로 덮지 않으려고 묻는다.
    /// 실제 경로(정규화)로 견주고, 파일이 아직 없으면 글자 그대로 견준다
    pub fn is_open_path(&self, path: &Path) -> bool {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let same = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()) == key;
        self.open.values().any(|o| o.path.as_deref().is_some_and(same)) || self.projects.values().any(|p| same(&p.path))
    }

    /// 디자이너 동기화(R0739 4d)가 받기·지우기를 미룰 파일인가 — '바쁨'(보드 설계서 4.3·7.2 둘째 줄). 계산서(`.odpad`)·프로젝트(`.mdproj`)는 열려 있으면 바쁨(닫을 때까지 미룸, 지금 그대로).
    /// 판(`.odboard`)은 늘 열려 있어(마지막 프로젝트 탭을 되살림) 그대로면 다른 기기의 고침이 영영 안 온다 — 저장 안 한 편집이 있거나 잠긴 판만 바쁨이다(안전한 쪽: 조금이라도 더러우면 미룸).
    /// 깨끗한 판은 받고, 화면이 `board_check` 로 바뀐 파일을 알아채 다시 읽는다. 계산 중(문서 잠금)이면 플러그인 쪽 `try_lock` 이 바쁨으로 답한다.
    pub fn is_busy_path(&self, path: &Path) -> bool {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let same = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()) == key;
        self.open.values().any(|o| o.path.as_deref().is_some_and(same) && !(is_board(o) && !o.dirty() && o.locked.is_none()))
            || self.projects.values().any(|p| same(&p.path))
    }

    /// 새 판(보드 설계서 7.1 1단계): 카드도 선도 없는 보드를 지닌 경로 없는 문서(CLI `new x.odboard` 와 같은 바탕). 화면이 바로 저장 자리를 묻고 `.odboard` 로 저장한다.
    pub fn new_board(&mut self) -> Result<Json, String> {
        let mut doc = blank_doc();
        doc.board = pad_core::board::EMPTY_BOARD.into();
        doc.meta.format_version = pad_file::BOARD_FORMAT_VERSION;
        let id = self.insert(doc, None, None, None, false, true, None)?;
        self.summary(&id, Vec::new())
    }

    /// 열린 판의 파일이 바깥에서 바뀌었나(보드 설계서 4.3 '깨끗한 열린 판 다시 읽기'). 화면이 판을 보는 동안 몇 초마다 부른다.
    /// 답: `{"state":"same"}` 그대로 · `{"state":"busy"}` 저장 안 한 편집이 있어 다시 읽지 않음(저장 때 바깥 변경을 묻는다) · `{"state":"missing"}` 파일이 없어짐(다른 기기가 지움 — 동기화는 휴지통으로 옮긴다)
    /// · `{"state":"other"}` 판이 아니거나 경로 없는 문서 · 다시 읽은 요약에 `"state":"reloaded"`.
    /// 다시 읽기 전 확인(설계서 7.2 둘째 줄): 저장 안 한 편집이 없고(걸음 = 저장 걸음) 잠기지 않았을 때만. 다시 읽으면 되돌리기 기록과 저널은 비운다(파일이 새 바탕이다).
    pub fn board_check(&mut self, id: &str) -> Result<Json, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let Some(path) = open.path.clone().filter(|_| is_board(open)) else { return Ok(json!({"state": "other"})) };
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!({"state": "missing"})),
            Err(e) => return Err(format!("{}: 판 파일을 읽지 못했습니다 — {e}", path.display())),
        };
        if Some(print_of(&bytes)) == open.disk {
            return Ok(json!({"state": "same"}));
        }
        if open.dirty() || open.locked.is_some() {
            return Ok(json!({"state": "busy"}));
        }
        let text = String::from_utf8(bytes).map_err(|e| format!("{}: 판 파일이 UTF-8 글이 아닙니다 — {e}", path.display()))?;
        let (doc, warnings, disk) = doc_of_text(&text).map_err(|e| format!("{}: 바뀐 판 파일을 읽지 못해 지금 판을 그대로 둡니다 — {e}", path.display()))?;
        if doc.board.is_empty() {
            return Err(format!("{}: 바뀐 파일에 판(board)이 없어 지금 판을 그대로 둡니다", path.display()));
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.sym.load_results(&sym::results_path(&path));
        let open = self.open.get_mut(id).ok_or_else(|| not_open(id))?;
        // 바깥에서 바뀐 내용은 앱이 만든 것이 아니다: 앱 신뢰(새 판·앱이 연 판)를 버리고 경로 판정(파일 신뢰는 내용 해시까지)으로 본다.
        // 자기가 저장한 내용 그대로면 위 `same` 에서 이미 돌아갔다(신뢰 유지).
        open.local_trust = false;
        let allowed = open.trusted(&self.trust);
        let mut engine = Engine::new(doc);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, allowed);
        on_pool(|| engine.recompute_all(&env, &self.units))?;
        let cleared = clear_journal(open);
        open.engine = engine;
        open.steps = 0;
        open.clean_at = Some(0);
        open.disk = Some(disk);
        open.seq.fetch_add(1, Ordering::SeqCst);
        let mut texts = warn_texts(&warnings);
        texts.insert(0, "다른 곳에서 바뀐 판을 다시 읽었습니다".into());
        texts.extend(cleared.err().map(|e| format!("판은 다시 읽었지만 옛 편집 저널을 지우지 못했습니다: {e}")));
        let mut summary = self.summary(id, texts)?;
        summary["state"] = json!("reloaded");
        Ok(summary)
    }

    fn id_of_path(&self, path: &Path) -> Option<String> {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.open
            .iter()
            .find(|(_, o)| {
                o.path.as_ref().is_some_and(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == key)
            })
            .map(|(id, _)| id.clone())
    }

    /// 복구 질문 항목. `applied` 는 저널에서 적용된 op 수, `broken` 은 저널을 못 읽은 이유.
    fn question(jpath: &Path, odpad: Option<&Path>, extra: Json) -> Json {
        let mut q = json!({ "journal": jpath.to_string_lossy(), "path": odpad.map(|p| p.to_string_lossy()) });
        if let (Some(q), Json::Object(extra)) = (q.as_object_mut(), extra) {
            q.extend(extra);
        }
        json!({ "recover": q })
    }

    /// 남은 저널이 있으면 복구 질문을 만든다. 저장본(또는 빈 새 문서)과 같은 내용뿐이면 묻지 않고 지운다.
    fn recovery_question(jpath: &Path, odpad: Option<&Path>) -> Result<Option<Json>, String> {
        let rec = match Journal::recover(jpath) {
            Ok(None) => return Ok(None),
            Ok(Some(rec)) => rec,
            Err(e) => return Ok(Some(Self::question(jpath, odpad, json!({ "broken": e.to_string() })))),
        };
        let same = rec.warnings.is_empty()
            && match odpad {
                Some(p) => pad_file::read(p).is_ok_and(|(d, _)| d == rec.doc),
                None => rec.doc == blank_doc(),
            };
        if same {
            Journal::discard(jpath).map_err(|e| format!("{}: {e}", jpath.display()))?;
            return Ok(None);
        }
        let warnings: Vec<String> = rec.warnings.iter().map(ToString::to_string).collect();
        // 복구한 문서로 저널이 다시 쓰인 뒤(복구만 하고 저장 없이 끝남)에는 op 가 0개 — 개수 없이 묻는다
        let extra = if rec.applied > 0 { json!({ "applied": rec.applied, "warnings": warnings }) } else { json!({ "warnings": warnings }) };
        Ok(Some(Self::question(jpath, odpad, extra)))
    }

    /// 신뢰한 Rust 호출자용 열기(시험·진단). 외부 입력은 open_from_web·queue_open 을 쓴다.
    /// 이미 열렸으면 그 문서, 저널이 남았으면 복구 질문을 돌려준다.
    pub fn open(&mut self, path: &Path) -> Result<Json, String> {
        self.open_with_trust(path, None, true, None)
    }

    /// `open` 인데 `shown`(표시 경로)을 주면 새로 여는 문서의 제목·탭 경로와 복구 질문의 경로·저널이 그 글자가 된다. `path` 는 실제 경로.
    fn open_as(&mut self, path: &Path, shown: Option<&str>) -> Result<Json, String> {
        self.odpad_gate(path)?;
        self.open_with_trust(path, shown, false, None)
    }

    /// 옛 계산서 열기 거절(판 5단계): 파일은 지우지 않고 저널·자산 폴더도 새로 만들지 않는다. 다만 저장 안 한 편집이 남은 옛 저널이 있으면
    /// 거절하기 전에 그 편집을 파일에 반영한다(원본은 `.odpad.bak` 으로 보존) — 복구 질문이 거절 뒤로 밀려 편집이 영영 묻히는 길을 막는다(결함 찾기 1회차 2).
    fn odpad_gate(&self, path: &Path) -> Result<(), String> {
        if self.refuse_odpad && has_ext(path, "odpad") {
            return Err(format!("{}: {ODPAD_REFUSED}{}", shown_text(path), salvage_odpad_journal(path)));
        }
        Ok(())
    }

    /// 옛 `.odpad`·`.mdproj` 열기 거절을 켠다(플러그인 시작). 켜면 `open_as`·`open_included` 가 `.odpad` 를, `project_open`·`project_item` 이 `.mdproj` 를 거절한다.
    pub fn refuse_odpad_open(&mut self, on: bool) {
        self.refuse_odpad = on;
    }

    /// include '열기': `path` 는 검증한 핸들의 실제 경로, `text` 는 그 핸들에서 읽은 글 — 파일을 다시 읽지 않는다.
    pub(crate) fn open_included(&mut self, path: &Path, text: &str) -> Result<Json, String> {
        self.odpad_gate(path)?;
        self.open_with_trust(path, None, false, Some(text))
    }

    fn open_with_trust(&mut self, path: &Path, shown: Option<&str>, local_trust: bool, text: Option<&str>) -> Result<Json, String> {
        let mut item = self.open_real(path, shown, local_trust, text)?;
        if let (Some(shown), Some(q)) = (shown, item.get_mut("recover")) {
            q["path"] = json!(shown);
            q["journal"] = json!(format!("{shown}.journal"));
        }
        let missing = item["id"].as_str().map(|id| self.missing_pack_warnings(id)).unwrap_or_default();
        if let Some(warnings) = item["warnings"].as_array_mut() {
            warnings.extend(missing.into_iter().map(Json::from));
        }
        Ok(item)
    }

    /// 엔진에 없는 도구를 쓰는 셀렉터 영역을 팩 이름별로 세어 알린다(팩 설계 4절). 문서는 멈추지 않고 열리고 그 영역은 `unsupported` 다.
    fn missing_pack_warnings(&self, id: &str) -> Vec<String> {
        let (Some(engine), Some(open)) = (self.selector.as_deref(), self.open.get(id)) else { return Vec::new() };
        let mut by_pack: BTreeMap<String, usize> = BTreeMap::new();
        each_region(&open.engine.document().sections, &mut |_, r| {
            if let RegionBody::Selector(spec) = &r.body
                && engine.tool(&spec.tool_id).is_none()
            {
                let label = engine.pack_of(&spec.tool_id).map_or_else(|| format!("계산 항목 '{}' 의 팩", spec.tool_id), |p| format!("{p} 팩"));
                *by_pack.entry(label).or_default() += 1;
            }
        });
        by_pack.into_iter().map(|(label, n)| format!("이 문서의 선정기 영역 {n}개는 {label}이 필요합니다 — 띠의 팩 가져오기 단추로 넣으세요")).collect()
    }

    fn open_real(&mut self, path: &Path, shown: Option<&str>, local_trust: bool, text: Option<&str>) -> Result<Json, String> {
        if let Some(id) = self.id_of_path(path) {
            return self.summary(&id, vec!["이미 열려 있는 문서입니다".into()]);
        }
        // 계산서 임시 파일은 열자마자 이름이 바뀌어 사라지므로, 같은 파일이 또 오면(실행 인자 + 두 번째 실행) 이미 연 문서를 가리킨다.
        // 파일이 다시 생겼다면(같은 이름의 새 계산서) 새로 읽는다.
        if !path.exists()
            && let Some(id) = Held::key_of(path).and_then(|k| self.sheet_doc(&k, false))
        {
            return self.summary(&id, vec!["이미 열려 있는 문서입니다".into()]);
        }
        if let Some(question) = Self::recovery_question(&journal_path_of(path), Some(path))? {
            return Ok(question);
        }
        // 지울 수 있는 후보면 연 핸들로 쥔다(읽기만 공유) - 쥐고 있는 동안 남이 그 파일을 바꾸거나 지우거나 이름을 바꿀 수 없고,
        // 읽기·표지 판정·삭제가 모두 그 핸들의 파일 하나만 본다. 쥘 수 없으면(남이 쓰는 중·조건 불일치) 보통 파일로 연다.
        let Some(mut held) = text.map_or_else(|| self.hold_sheet(path), |_| None) else {
            let (doc, warnings, disk) = text.map_or_else(|| read_doc(path), doc_of_text).map_err(|e| format!("{}: {e}", path.display()))?;
            let id = self.insert(doc, Some(path.to_path_buf()), shown, None, false, local_trust, Some(disk))?;
            return self.summary(&id, warn_texts(&warnings));
        };
        // 지우기가 실패해 파일이 남은 계산서를 또 받았으면(읽기 전용 등) 새 문서를 만들지 않고 열린 그 문서를 가리킨다.
        if let Some(id) = self.sheet_doc(&held.key(), true) {
            return self.summary(&id, vec!["이미 열려 있는 문서입니다".into()]);
        }
        let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let text = held.read_text().map_err(|e| failed(&e))?;
        let (mut doc, warnings) = pad_file::from_str(&text).map_err(|e| failed(&e))?;
        if !take_sheet_origin(&mut doc) {
            // 표지 없음: 아무것도 바꾸지 않고 보통 문서로 연다.
            drop(held);
            let id = self.insert(doc, Some(path.to_path_buf()), shown, None, false, local_trust, Some(print_of(text.as_bytes())))?;
            return self.summary(&id, warn_texts(&warnings));
        }
        // 계산서: 경로 없는 문서로 열고(저장 안 한 상태) 쥔 파일을 지운다. 못 지우면 남기고 경고만.
        if let Some(engine) = self.selector.as_deref() {
            pin_unpinned(&mut doc.sections, engine);
        }
        let mut texts = warn_texts(&without_origin_warning(warnings));
        let id = self.insert(doc, None, None, None, true, local_trust, None)?;
        // 지우기 성패와 상관없이 등록한다: 같은 계산서가 또 오면 이 문서를 가리킨다.
        let key = held.key();
        let left = match held.delete() {
            Ok(()) => false,
            Err(e) => {
                texts.push(format!("계산서 임시 파일을 지우지 못했습니다 ({}): {e}", path.display()));
                true
            }
        };
        self.sheets.insert(key, (id.clone(), left));
        self.summary(&id, texts)
    }

    /// 이미 연 계산서 문서 id. 키 비교는 ASCII 대소문자만 무시한다(받은 이름이 디스크 표기와 대소문자만 다를 수 있다 - `A.odpad`/`a.odpad`).
    /// 그 밖의 글자(`ſ`↔`S` 등)는 글자 그대로라 다른 파일이다. `file_exists` 면 지우기가 실패해 남은 계산서만 가리킨다(같은 이름의 새 파일은 새로 읽는다).
    fn sheet_doc(&self, key: &Path, file_exists: bool) -> Option<String> {
        self.sheets
            .iter()
            .find(|(k, (id, left))| k.as_os_str().eq_ignore_ascii_case(key.as_os_str()) && (*left || !file_exists) && self.open.contains_key(id))
            .map(|(_, (id, _))| id.clone())
    }

    /// 지워도 되는 계산서 임시 파일을 쥔다. (a) 확장자 `.odpad` (b) 연 핸들이 일반 파일이고 실제 경로의 부모가 임시 폴더의 실제 경로와 같으며
    /// (c) 임시 폴더와 그 위 두 단계(`<임시>/OdysseySelector/calc-sheets`)에 링크·정션이 없을 때만 Some — 표지는 호출자가 본다.
    /// 링크가 있으면 실제 경로가 바깥 폴더를 가리켜, 바깥 폴더의 파일을 임시 폴더 것으로 오인해 지울 수 있다.
    fn hold_sheet(&self, path: &Path) -> Option<Held> {
        if self.sheet_dir.ancestors().take(3).any(is_link) || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("odpad")) {
            return None;
        }
        Held::open(path, &self.sheet_dir)
    }

    /// 새 문서. 제목은 편집 단계에서 정하므로 비워 둔다.
    pub fn new_doc(&mut self) -> Result<Json, String> {
        let id = self.insert(blank_doc(), None, None, None, false, true, None)?;
        self.summary(&id, Vec::new())
    }

    fn journal_arg(journal: &str) -> Result<PathBuf, String> {
        if !is_journal_name(journal) {
            return Err(format!("저널 파일이 아닙니다: {journal}"));
        }
        Ok(PathBuf::from(journal))
    }

    /// 앱 데이터 폴더의 저널(경로 없는 문서의 것)이면 문서 경로가 없고, 문서 옆 저널이면 그 문서 경로.
    fn odpad_of(&self, jpath: &Path) -> Option<PathBuf> {
        let scratch = self.data_dir.as_ref().map(|d| d.join("journals"));
        if scratch.is_some_and(|d| jpath.parent() == Some(d.as_path())) {
            return None;
        }
        jpath.to_str().and_then(|s| s.strip_suffix(".journal")).map(PathBuf::from)
    }

    /// 복구: 저널의 바탕 문서에 op 를 적용한 문서로 연다. 저장 전까지 '저장 안 함' 상태.
    pub fn recover(&mut self, journal: &str) -> Result<Json, String> {
        self.recover_as(journal, None)
    }

    /// `recover` 인데 `shown`(문서의 표시 경로)을 주면 복구한 문서의 제목·탭 경로가 그 글자가 된다.
    fn recover_as(&mut self, journal: &str, shown: Option<&str>) -> Result<Json, String> {
        let jpath = Self::journal_arg(journal)?;
        let failed = |e: pad_file::Error| format!("{}: {e}", jpath.display());
        let rec = Journal::recover(&jpath).map_err(failed)?.ok_or("복구할 저널이 없습니다")?;
        let odpad = self.odpad_of(&jpath);
        if odpad.as_deref().is_some_and(|p| self.id_of_path(p).is_some()) {
            return Err("이미 열려 있는 문서입니다".into());
        }
        // 복구한 문서가 새 바탕이 되므로 복구 직후 또 끝낸 저널은 op 가 0개다 — 그때는 개수를 말하지 않는다
        let what = if rec.applied > 0 { format!("편집 {}개를", rec.applied) } else { "편집을".to_owned() };
        let mut warnings = vec![format!("저장 안 한 {what} 저널에서 복구했습니다. 저장하기 전에는 파일에 반영되지 않습니다")];
        warnings.extend(rec.warnings.iter().map(ToString::to_string));
        warnings.extend(warn_texts(&rec.doc_warnings));
        // 같은 파일을 새 바탕(복구한 문서)으로 다시 쓴다: 복구 직후 또 멈춰도 이 내용이 남는다.
        let journal = Journal::start(&jpath, &rec.doc).map_err(|e| format!("{}: {e}", jpath.display()))?;
        let disk = odpad.as_deref().and_then(|p| recovered_print(p, &rec.base));
        let id = self.insert(rec.doc, odpad, shown, Some((journal, jpath)), true, false, disk)?;
        self.summary(&id, warnings)
    }

    /// 복구하지 않고 저널을 지운다. 문서 옆 저널이면 이어서 그 문서를 연다.
    pub fn discard(&mut self, journal: &str) -> Result<Json, String> {
        self.discard_as(journal, None)
    }

    /// `discard` 인데 `shown`(문서의 표시 경로)을 주면 이어서 여는 문서의 경로가 그 글자가 된다.
    fn discard_as(&mut self, journal: &str, shown: Option<&str>) -> Result<Json, String> {
        let jpath = Self::journal_arg(journal)?;
        Journal::discard(&jpath).map_err(|e| format!("{}: {e}", jpath.display()))?;
        match self.odpad_of(&jpath) {
            Some(p) => self.open_as(&p, shown),
            None => Ok(Json::Null),
        }
    }

    /// 종류별 명령 한 번(JSON 응답, `doc_kind`). 어느 종류든 이 길로 들어와 `kind_json` 이 나눈다.
    pub fn kind_call(&self, id: &str, kind: &str, name: &str, args: &Json) -> Result<Json, String> {
        if kind == "include" {
            return self.include_call(id, name, args);
        }
        kind_json(self.kind_doc(id, kind)?, kind, name, args)
    }

    /// 종류별 명령 한 번(이진 응답, `doc_kind_bin`).
    pub fn kind_call_bin(&self, id: &str, kind: &str, name: &str, args: &Json) -> Result<Vec<u8>, String> {
        self.kind_doc(id, kind)?;
        match (kind, name) {
            ("plot", "frame") => self.plot_frame(id, args),
            _ => Err(format!("영역 종류 '{kind}' 에 이진 명령 '{name}' 이 없습니다")),
        }
    }

    /// 그래프 영역의 점열 프레임(`PLT1`): `args.region` 영역의 식을 그 영역의 이름 범위와 직전 결과로 평가해 문서 표시 단위계로 낸다.
    fn plot_frame(&self, id: &str, args: &Json) -> Result<Vec<u8>, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let region = args["region"].as_str().ok_or("args.region 이 없습니다")?;
        let doc = open.engine.document();
        let mut spec = None;
        each_region(&doc.sections, &mut |_, r| {
            if let (true, RegionBody::Plot(s)) = (r.id == region, &r.body) {
                spec = Some(s.clone());
            }
        });
        let spec = spec.ok_or_else(|| format!("그래프 영역이 아닙니다: {region}"))?;
        // 단위계 이름이 모르는 글이면 SI(새 문서의 바탕과 같다).
        let system = pad_core::settings::display_system(doc);
        let units = open.engine.units(&self.units);
        let allowed = open.trusted(&self.trust);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, allowed);
        on_pool(|| open.engine.with_region_env(region, &env, &self.units, |e| pad_core::regions::plot::bin(&spec, e, &units, &system)))?
            .ok_or("아직 계산되지 않은 문서입니다")?
    }

    fn kind_doc(&self, id: &str, kind: &str) -> Result<&Document, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        if trust::code_kind(kind) { self.require_trusted(id)?; }
        // P5 종류 중 sheet 만 받는다(frozen 은 배포용 저장만 만든다).
        if kind != "selector" && kind != "sheet" && !pad_core::regions::P2_KINDS.contains(&kind) && !pad_core::regions::P3_KINDS.contains(&kind) {
            return Err(format!("모르는 영역 종류입니다: {kind}"));
        }
        Ok(open.engine.document())
    }

    /// 편집 하나. 저널에 못 남기면 문서를 되돌리고 오류를 낸다.
    pub fn apply(&mut self, id: &str, op: &Json) -> Result<Json, String> {
        self.is_trusted(id)?;
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        open.check_unlocked()?;
        let (op, inserted) = parse_op(open.engine.document(), op, self.selector.as_deref())?;
        self.apply_edit(id, op, inserted)
    }

    /// 만들어 둔 편집 하나를 적용한다(`apply` 의 뒷부분 — csv 를 표로 열기처럼 JSON 이 아닌 op 도 같은 저널·갱신 길을 탄다).
    fn apply_edit(&mut self, id: &str, op: EditOp, inserted: Option<String>) -> Result<Json, String> {
        self.cancel.store(false, Ordering::Relaxed);
        let allowed = self.is_trusted(id)?;
        let open = self.open.get_mut(id).ok_or_else(|| not_open(id))?;
        open.check_unlocked()?;
        ensure_journal(open, id, self.data_dir.as_deref())?;
        let view = Arc::clone(&open.view);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*view), &self.cancel, allowed);
        let before = Shown::of(&open.engine, &self.units);
        on_pool(|| open.engine.apply(op.clone(), &env, &self.units).map(|_| ()))?.map_err(|e| e.to_string())?;
        if let Err(e) = append_journal(open, &op) {
            if !on_pool(|| open.engine.revert_apply(&env, &self.units))? {
                return Err(open.lock_diverged("편집", &e));
            }
            return Err(format!("저널에 쓰지 못해 편집을 취소했습니다: {e}"));
        }
        if open.clean_at.is_some_and(|c| c > open.steps) {
            open.clean_at = None;
        }
        open.steps += 1;
        let update = Self::update(id, open, &before, inserted, &self.units, &env);
        Ok(self.trust_update(id, update))
    }

    pub fn undo(&mut self, id: &str) -> Result<Json, String> {
        self.step(id, true)
    }

    /// 계산 중지 신호를 `calc_cancel` 명령에 넘긴다(앱 시작 때 한 번).
    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel)
    }

    /// 계산 제어 상태(X8): 자동 계산 여부·낡음·휘발 영역, 시스템 변수 화면(기본값과 문서 안 정의·그 결과).
    pub fn calc_state(&self, id: &str) -> Result<Json, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let looks = Looks::of(open.engine.document());
        let vars: Vec<Json> = open
            .engine
            .system_variables()
            .into_iter()
            .map(|v| {
                let shown = v.region.as_ref().and_then(|r| open.engine.results().regions.get(r).map(|e| result_json(e, looks.format(r.as_str()))));
                json!({ "name": v.name, "default": v.default, "region": v.region, "result": shown })
            })
            .collect();
        Ok(json!({
            "auto": !open.engine.manual(),
            "stale": open.engine.stale(),
            "volatile": open.engine.volatile_regions(),
            "vars": vars,
        }))
    }

    /// 계산 옵션 '자동 계산'. 끄면 편집이 쌓이기만 하고(`calc.stale`), 켜면 쌓인 편집을 계산한다. 문서에 저장되지 않는 창 상태다.
    pub fn calc_set_auto(&mut self, id: &str, auto: bool) -> Result<Json, String> {
        self.calc_run(id, |engine, env, units| engine.set_manual(!auto, env, units))
    }

    /// 지금 계산(`full` 거짓, F9: 쌓인 편집만) 또는 전체 다시 계산(`full` 참, F5: 휘발 함수도 다시).
    pub fn calc_now(&mut self, id: &str, full: bool) -> Result<Json, String> {
        // 전체 다시 계산은 옆 파일의 검증 전 기호 답을 믿지 않고 보조에 다시 물어 확정한다.
        self.sym.set_verify(full);
        let done = self.calc_run(id, |engine, env, units| {
            if full { engine.recompute_all(env, units); } else { engine.calculate_now(env, units); }
        });
        self.sym.set_verify(false);
        done
    }

    fn calc_run(&mut self, id: &str, run: impl FnOnce(&mut Engine, &AppEnv, &UnitTable) + Send) -> Result<Json, String> {
        self.cancel.store(false, Ordering::Relaxed);
        let allowed = self.is_trusted(id)?;
        let open = self.open.get_mut(id).ok_or_else(|| not_open(id))?;
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, allowed);
        let before = Shown::of(&open.engine, &self.units);
        on_pool(|| run(&mut open.engine, &env, &self.units))?;
        let update = Self::update(id, open, &before, None, &self.units, &env);
        Ok(self.trust_update(id, update))
    }

    /// 값 고정(Capture Values): 영역의 현재 결과를 숫자 리터럴로 바꾸는 편집 하나(되돌리기 기록에 들어간다 — undo 가 고정 풀기).
    pub fn calc_capture(&mut self, id: &str, region: &str) -> Result<Json, String> {
        let op = self.open.get(id).ok_or_else(|| not_open(id))?.engine.capture_op(region)?;
        let Some(source) = (match &op { EditOp::SetSource { source, .. } => Some(source), _ => None }) else { return Err("값 고정 편집이 아닙니다".into()) };
        self.apply(id, &json!({ "op": "set_source", "region": region, "source": source }))
    }

    pub fn redo(&mut self, id: &str) -> Result<Json, String> {
        self.step(id, false)
    }

    fn step(&mut self, id: &str, undo: bool) -> Result<Json, String> {
        self.cancel.store(false, Ordering::Relaxed);
        let allowed = self.is_trusted(id)?;
        let open = self.open.get_mut(id).ok_or_else(|| not_open(id))?;
        open.check_unlocked()?;
        let view = Arc::clone(&open.view);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*view), &self.cancel, allowed);
        let before = Shown::of(&open.engine, &self.units);
        let possible = if undo { open.engine.can_undo() } else { open.engine.can_redo() };
        if !possible {
            let update = Self::update(id, open, &before, None, &self.units, &env);
            return Ok(self.trust_update(id, update));
        }
        ensure_journal(open, id, self.data_dir.as_deref())?;
        let applied = on_pool(|| if undo { open.engine.undo(&env, &self.units) } else { open.engine.redo(&env, &self.units) })?;
        let Some(applied) = applied else {
            return Err("편집 기록이 맞지 않아 되돌릴 수 없습니다. 기록을 버렸으니 저장한 뒤 다시 여세요".into());
        };
        if let Err(e) = append_journal(open, &applied) {
            let what = if undo { "되돌리기" } else { "다시 하기" };
            if on_pool(|| if undo { open.engine.redo(&env, &self.units) } else { open.engine.undo(&env, &self.units) })?.is_none() {
                return Err(open.lock_diverged(what, &e));
            }
            return Err(format!("저널에 쓰지 못해 {what}를 취소했습니다: {e}"));
        }
        open.steps += if undo { -1 } else { 1 };
        let update = Self::update(id, open, &before, None, &self.units, &env);
        Ok(self.trust_update(id, update))
    }

    /// 편집 뒤 화면에 보낼 것: 순서, 바뀐(새) 영역, 바뀐 결과, undo/redo 가능, 저장 안 함 여부.
    fn update(id: &str, open: &Open, before: &Shown, inserted: Option<String>, units: &UnitTable, env: &dyn pad_core::DocEnv) -> Json {
        let after = Shown::of(&open.engine, units);
        let units = &*open.engine.units(units);
        let old: HashMap<&str, &View> = before.views.iter().map(|v| (v.id.as_str(), v)).collect();
        let changed: Vec<Json> = after
            .views
            .iter()
            .filter(|v| old.get(v.id.as_str()).is_none_or(|o| *o != *v))
            .map(|v| v.json(units))
            .collect();
        let mut results = serde_json::Map::new();
        let restyled = before.looks != after.looks; // 결과 서식이 바뀌면 값이 그대로여도 글이 달라진다
        for (region, evaluation) in &after.results {
            if restyled || before.results.get(region) != Some(evaluation) {
                results.insert(region.clone(), after.result(region, evaluation));
            }
        }
        for region in before.results.keys().filter(|r| !after.results.contains_key(*r)) {
            results.insert(region.clone(), Json::Null);
        }
        let mut update = json!({
            "id": id,
            "page": page_json(open.engine.document()),
            "meta_styles": open.engine.document().meta.styles,
            "header_footer": open.engine.document().meta.header_footer,
            "settings": settings_json(open.engine.document()),
            "order": after.views.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            "sections": sections_json(&open.engine, env, units),
            "changed": changed,
            "results": results,
            "can_undo": open.engine.can_undo(),
            "can_redo": open.engine.can_redo(),
            "dirty": open.dirty(),
            "focus": inserted,
            "seq": open.seq.fetch_add(1, Ordering::SeqCst) + 1,
            "calc": json!({ "auto": !open.engine.manual(), "stale": open.engine.stale() }),
        });
        // 보드가 바뀐 응답(카드 넣기·옮기기·지우기와 그 되돌리기)만 보드 전체를 싣는다 — 계산 응답마다 보드(상한 1 MiB)를 보내지 않는다
        if before.board != after.board {
            update["board"] = board_json(&after.board);
            update["board_order"] = board_order_json(open.engine.document());
        }
        update
    }

    /// 저장 성공 뒤: 저장된 상태로 표시하고 저널을 지운다(다음 편집이 새 바탕으로 저널을 시작한다).
    /// `guard` 면 문서 교체 직전에 바깥 변경을 확인한다(`check_disk`): 다르면 쓰지 않고 그 오류를 돌려준다.
    fn write_out(&mut self, id: &str, path: &Path, shown: String, guard: bool) -> Result<Json, String> {
        let open = self.open.get_mut(id).ok_or_else(|| not_open(id))?;
        // 승인된 문서(파일 신뢰)를 앱이 직접 저장하면 새 내용을 이어서 승인한 것으로 한다 — 신뢰는 내용에 묶여 있어(B3) 안 그러면 저장할 때마다 다시 물어본다. 저장 전에 보고, 보류된 문서(`held`)는 잇지 않는다
        let was_doc_trusted = !open.held && self.trust.doc_trusted(path);
        // 그림 자산은 원본 경로의 `.assets` 에서 복사하고(다른 이름 저장), 정리는 undo·redo 이력 속 그림을 지키며 한다.
        let protected = open.engine.history_asset_ids();
        // 쓸 글에서 지문을 잡는다(`pad_file::write` 가 쓰는 글과 같다) — 쓴 뒤 파일을 다시 읽지 않는다.
        let wrote = print_of(pad_file::to_string(open.engine.document()).map_err(|e| format!("{}: {e}", path.display()))?.as_bytes());
        let refused = std::cell::RefCell::new(None::<String>);
        let before_rename = || {
            hook("commit", path);
            if !guard {
                return Ok(());
            }
            open.check_disk(path, &shown).map_err(|m| {
                *refused.borrow_mut() = Some(m.clone());
                io::Error::other(m)
            })
        };
        let report = pad_file::assets::save_guarded(path, open.engine.document(), open.path.as_deref().or(open.asset_src.as_deref()), &protected, &before_rename)
            .map_err(|e| refused.take().unwrap_or_else(|| format!("{}: {e}", path.display())))?;
        hook("saved", path);
        let rehash_failed = if was_doc_trusted { self.trust.rehash(path).err() } else { None };
        let results = open.view.results_json();
        let results_note = results.as_ref().and_then(|j| sym::write_results(path, j).err());
        let trimmed = results.as_ref().and_then(|j| j["trimmed"].as_u64()).filter(|n| *n > 0);
        let cleared = clear_journal(open); // 옛 경로 기준으로 지운 뒤에 경로를 바꾼다
        open.path = Some(path.to_path_buf());
        open.asset_src = None;
        open.shown = Some(shown);
        open.clean_at = Some(open.steps);
        open.scratch = None;
        open.disk = Some(wrote);
        open.seq.fetch_add(1, Ordering::SeqCst); // 저장도 저장 안 함 표시를 바꾸는 응답이다 — 같은 번호의 늦은 update(dirty 옛 값)가 덮지 못하게
        let mut warnings: Vec<String> = rehash_failed.map(|e| format!("저장은 했지만 신뢰 기록을 새 내용으로 이어 쓰지 못해 다음에 이 문서를 열면 신뢰를 다시 물어봅니다: {e}")).into_iter().collect();
        warnings.extend(cleared.err().map(|e| format!("저장은 했지만 편집 저널을 지우지 못했습니다: {e}")).into_iter());
        if !report.missing.is_empty() {
            warnings.push(format!("저장은 했지만 그림 자산 {}개를 찾지 못했거나 손상돼 건너뛰었습니다(.assets 폴더를 문서 옆에 두세요): {}", report.missing.len(), report.missing.join(", ")));
        }
        warnings.extend(trimmed.map(|n| format!("기호 결과 옆 파일이 상한(16 MiB·2000개)을 넘어 오래된 {n}개를 뺐습니다")));
        warnings.extend(results_note.map(|e| format!("저장은 했지만 기호 결과 옆 파일(.results.json)을 쓰지 못했습니다: {e}")));
        warnings.extend(report.cleanup_warning.map(|w| format!("저장은 했지만 쓰지 않는 그림 자산을 정리하지 못했습니다: {w}")));
        self.summary(id, warnings)
    }

    /// 저장. 파일이 열 때·마지막 저장 때와 다르면 쓰지 않고 `CHANGED_ON_DISK` 로 시작하는 오류를 돌려준다.
    pub fn save(&mut self, id: &str) -> Result<Json, String> {
        self.save_checked(id, false)
    }

    /// 사용자가 '덮어쓰기'를 골랐다: 바깥 변경 확인을 건너뛰고 쓴다.
    pub fn save_force(&mut self, id: &str) -> Result<Json, String> {
        self.save_checked(id, true)
    }

    /// 판 자동 저장(보드 1단계 결함 찾기 1회차 9): `save` 와 같되, 열 때·마지막 저장 때 있던 파일이 지금 없으면 다시 만들지 않고
    /// `MISSING_ON_DISK` 로 거절한다 — 다른 기기가 지운 판을 자동 저장이 되살리지 않게. 손 저장(`save`)은 지금처럼 다시 만든다.
    pub fn save_auto(&mut self, id: &str) -> Result<Json, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        if let Some(path) = open.path.as_deref().filter(|_| open.disk.is_some())
            && matches!(fs::metadata(path), Err(e) if e.kind() == io::ErrorKind::NotFound)
        {
            return Err(format!("{MISSING_ON_DISK}: {} — 파일이 없어졌습니다", open.shown.as_deref().unwrap_or_default()));
        }
        self.save_checked(id, false)
    }

    fn save_checked(&mut self, id: &str, force: bool) -> Result<Json, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        open.check_unlocked()?;
        let (path, shown) = open.path.clone().zip(open.shown.clone()).ok_or("저장 경로가 없는 문서입니다. 다른 이름으로 저장하세요")?;
        self.write_out(id, &path, shown, !force)
    }

    pub fn save_as(&mut self, id: &str, path: &Path) -> Result<Json, String> {
        self.save_as_shown(id, path, shown_text(path))
    }

    /// `save_as` 인데 저장 뒤 제목·탭 경로로 쓸 표시 경로를 함께 받는다. `path` 는 실제 경로.
    fn save_as_shown(&mut self, id: &str, path: &Path, shown: String) -> Result<Json, String> {
        if self.id_of_path(path).is_some_and(|other| other != id) {
            return Err(format!("{}: 다른 문서가 이미 이 파일을 열고 있습니다", path.display()));
        }
        // 지금 경로에 그대로 다시 쓰는 길도 save 와 같은 규칙이다(다른 경로는 OS 저장 대화상자가 덮어쓰기를 이미 확인했다).
        let same_path = self.id_of_path(path).is_some_and(|same| same == id);
        let was = self.is_trusted(id)?;
        // 신뢰받지 못했던 문서는 저장 위치가 신뢰 폴더여도 신뢰를 새로 받지 않는다(저장이 실패하면 되돌린다).
        let held = self.open.get(id).is_some_and(|o| o.held);
        let old_dir = self.open.get(id).and_then(|o| o.path.as_deref()).and_then(Path::parent).map(real_path);
        if let Some(open) = self.open.get_mut(id) { open.held |= !was; }
        let mut summary = match self.write_out(id, path, shown, same_path) {
            Ok(summary) => summary,
            Err(e) => {
                if let Some(open) = self.open.get_mut(id) { open.held = held; }
                return Err(e);
            }
        };
        // 신뢰가 바뀌었으면(신뢰 폴더 밖으로 옮김) 결과·요약을 다시 맞춘다. 문서 폴더가 바뀌었으면 옛 폴더의 파일 상태(읽은 것·쓴 기록·쓸 것)도 비운다.
        let open = self.open.get_mut(id).ok_or_else(|| not_open(id))?;
        let moved = old_dir.is_some_and(|d| path.parent().map(real_path) != Some(d));
        if moved {
            open.engine.clear_files();
        }
        if open.trusted(&self.trust) != was || moved {
            let env = AppEnv(open.trusted(&self.trust).then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, open.trusted(&self.trust));
            on_pool(|| open.engine.recompute_all(&env, &self.units))?;
            let warnings = summary["warnings"].take();
            summary = self.summary(id, Vec::new())?;
            summary["warnings"] = warnings;
        }
        Ok(summary)
    }

    /// 문서를 닫는다. 저장 안 한 변경을 버릴지는 화면이 이미 물었다 — 여기서는 저널을 지운다.
    pub fn close(&mut self, id: &str) -> Result<(), String> {
        let mut open = self.open.remove(id).ok_or_else(|| not_open(id))?;
        self.code_ok.retain(|_, (doc, _)| doc != id);
        if self.open.is_empty() {
            self.sym.shutdown(); // 마지막 문서를 닫으면 기호 보조도 끈다(다음 기호 계산 때 다시 띄움)
            self.userfunc.shutdown(); // Python 사용자 함수 보조도 같다(다음 `py_call` 때 다시 띄움)
        }
        clear_journal(&mut open).map_err(|e| format!("편집 저널을 지우지 못했습니다: {e}"))
    }

    /// 열기 결과를 웹이 가져갈 항목으로 만든다: `{"opened": 요약}`·`{"recover": 질문}`·`{"error": 문자열}`.
    /// Rust 쪽 길(실행 인자·파일 연결·두 번째 실행)로 받은 경로는 웹뷰를 거치지 않는 믿을 수 있는 입력이다: 정규화해 열기 인정에 넣고(복구 질문의 저널 명령이 통과하게) 연다.
    /// 화면에 보이는 경로는 받은 글자 그대로(표시 경로)다.
    fn open_item(&mut self, path: &Path) -> Json {
        let shown = shown_text(path);
        let real = real_path(path);
        self.open_ok.insert(lex_key(&real));
        self.picked.insert(shown.clone(), real.to_string_lossy().into_owned());
        match self.open_as(&real, Some(&shown)) {
            Ok(item) if item.get("recover").is_some() => item,
            Ok(summary) => json!({ "opened": summary }),
            Err(e) => json!({ "error": e }),
        }
    }

    /// 앱 데이터 폴더에 남은, 경로 없는 문서의 저널을 복구 질문으로 만든다(이 프로세스가 연 것은 뺀다).
    fn leftover_questions(&self) -> Vec<Json> {
        let Some(dir) = self.data_dir.as_ref().map(|d| d.join("journals")) else { return Vec::new() };
        let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.to_str().is_some_and(is_journal_name))
            .filter(|p| !self.open.values().any(|o| o.scratch.as_ref() == Some(p)))
            .collect();
        paths.sort();
        paths
            .iter()
            .filter_map(|p| match Self::recovery_question(p, None) {
                Ok(question) => question,
                Err(e) => Some(json!({ "error": e })),
            })
            .collect()
    }

    /// 두 번째 실행이 요청한 열기를 대기열에 쌓는다. 웹이 아직 구독 전이어도 잃지 않는다.
    pub fn queue_open(&mut self, path: &Path) {
        self.queue_open_at(path, None, None);
    }

    /// `queue_open` 인데 `region` 을 주면 항목에 `region` 키로 실어 웹이 열고 나서 그 영역으로 굴린다(ErgoDesigner `ergo://pad/…#영역`, R0726). 복구 질문·오류 항목에도 실리지만 웹은 열린 문서 항목에서만 쓴다.
    /// `find`(찾기 탭의 검색어, R0745)는 `find` 키로 실려 웹이 찾은 글을 강조하고 가운데로 굴린다 — 링크 글자와 따로라 링크 복사에 섞이지 않는다.
    pub fn queue_open_at(&mut self, path: &Path, region: Option<&str>, find: Option<&str>) {
        let mut item = self.item_for(path);
        if let Some(r) = region {
            item["region"] = json!(r);
        }
        if let Some(f) = find {
            item["find"] = json!(f);
        }
        self.pending.push(item);
    }

    /// 두 번째 실행의 인자에서 열 파일을 골라 대기열에 쌓는다. 쌓았으면 true.
    pub fn queue_args(&mut self, args: &[String], cwd: &Path) -> bool {
        open_arg(args, cwd).map(|p| self.queue_open(&p)).is_some()
    }

    /// 열기 결과 항목: 확장자로 문서(`.odpad`·`.odboard`)와 프로젝트(`.mdproj`)를 가른다.
    fn item_for(&mut self, path: &Path) -> Json {
        if has_ext(path, "mdproj") { self.project_item(path) } else { self.open_item(path) }
    }

    /// 웹이 아직 못 받은 열기 결과를 모두 꺼낸다(오래된 순). 처음 부를 때 강제 종료로 남은 새 문서 저널의 복구 질문과
    /// 실행 인자의 문서가 맨 앞에 붙는다.
    pub fn take_pending(&mut self, args: &[String], cwd: &Path) -> Vec<Json> {
        let mut out = Vec::new();
        if !std::mem::replace(&mut self.startup_done, true) {
            out.extend(self.leftover_questions());
            out.extend(open_arg(args, cwd).map(|p| self.item_for(&p)));
        }
        out.append(&mut self.pending);
        out
    }
}

/// PDF 내보내기 경로: 절대 경로, 확장자 `.pdf`, 상위 폴더가 있어야 한다(저장 대화상자의 답이 이 꼴이다). 창을 만들기 전에 거른다.
pub fn pdf_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    if !p.is_absolute() || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        return Err(format!("PDF 경로가 아닙니다(절대 경로·.pdf): {path}"));
    }
    if !p.parent().is_some_and(Path::is_dir) {
        return Err(format!("{path}: 저장할 폴더가 없습니다"));
    }
    Ok(p)
}

impl Docs {
    /// 인쇄용 문서 요약(design-plan 8.5): 이 순간의 영역 순서·수식 latex·글 body·결과를 값으로 복사한다.
    /// 인쇄 중 편집은 이 복사에 닿지 않는다(다음 인쇄에 반영).
    /// 문서에 든 셀렉터 영역의 도구 명세(제목·검증 상태·핀 이름표)를 `tools` 로 더한다 — 인쇄 화면이 머리띠·입력 이름표를 그린다.
    /// 호환 절·후보 목록은 싣지 않는다(엔진을 부르지 않는다) — 싣는 인쇄는 `extras_plan`(잠금 안) → `ExtrasPlan::run`(**잠금 밖**) → [`Docs::print_snapshot_with`](잠금 안) 3단계로 한다(R0741 2회차 2).
    pub fn print_snapshot(&self, id: &str) -> Result<Json, String> {
        self.print_snapshot_with(id, &Extras::default())
    }

    /// [`Docs::print_snapshot`] 에 잠금 밖에서 미리 구한 호환 절·후보 목록(`extras`)을 끼운다. 엔진을 부르지 않는다.
    pub fn print_snapshot_with(&self, id: &str, extras: &Extras) -> Result<Json, String> {
        if self.open.get(id).is_some_and(|o| o.engine.results().regions.values().any(|e| stale_symbolic(&e.value))) {
            return Err("기호 계산 결과가 아직 검증되지 않았습니다(묵은 값) — 전체 다시 계산(F5)을 한 뒤 인쇄하세요".into());
        }
        let mut snapshot = self.summary(id, Vec::new())?;
        // 팩 결과 설명 숨김(R0749): 인쇄 화면(print.js)이 읽는 표지 — 기본(보임)에서는 키가 없어 요약이 예전과 같다.
        if extras.hide_explain() {
            snapshot["explain"] = Json::Bool(false);
        }
        // 조건부 숨김 구역(조건 참)은 화면처럼 인쇄에서도 뺀다 — 숨긴 구역의 자손 구역도 같이. 계산은 그대로라 결과 이름은 남는다.
        let sections = snapshot["sections"].as_array().map_or(&[][..], Vec::as_slice);
        let mut hidden: HashSet<String> = sections.iter().filter(|s| s["hidden"] == true).filter_map(|s| s["id"].as_str().map(str::to_owned)).collect();
        while let Some(child) = sections.iter().filter_map(|s| s["id"].as_str().zip(s["parent"].as_str())).find(|(id, parent)| !hidden.contains(*id) && hidden.contains(*parent)).map(|(id, _)| id.to_owned()) {
            hidden.insert(child);
        }
        if !hidden.is_empty()
            && let Some(regions) = snapshot["regions"].as_array_mut()
        {
            regions.retain(|r| r["section"].as_str().is_none_or(|s| !hidden.contains(s)));
        }
        if let Some(doc) = self.open.get(id).map(|o| o.engine.document()).filter(|d| !d.board.is_empty()) {
            board_print_order(&mut snapshot, doc);
            // 선정기 영역·거른 표 카드는 내보내기와 같은 항목을 실어 인쇄가 그대로 그린다(결함 찾기 1회차 2) — `print.js drawBoardItems`.
            let items: HashMap<String, Json> = self.board_print_items(id, extras).into_iter().collect();
            if let Some(regions) = snapshot["regions"].as_array_mut() {
                for r in regions {
                    if let Some(items) = r["id"].as_str().and_then(|rid| items.get(rid)) {
                        r["board_items"] = items.clone();
                    }
                }
            }
        }
        // 인쇄는 도식을 `scene_images` 그림으로만 쓴다 — 화면 전용 입력(`selector.inputs`)은 숨은 인쇄 창에 싣지 않는다.
        // 작업대 영역만 증빙 표가 쓰는 '엔진에 보낸 값'(`sent`: 입력 핀 → 도구 단위 값, 조건 칩 → 평가된 값)을 싣는다 — 식 글만이 아니라 평가한 값을 같이 찍으려는 것(R0716 ②-C 수정).
        let evaluated = self.open.get(id).map(|o| o.engine.results());
        // 호환 절·후보 목록은 재계산이 만들지 않으므로(R0741 결함 찾기 7·8) 인쇄 때 싣는다 — 잠금 밖에서 미리 구한 `extras` 를 끼울 뿐이다.
        let tool_of = |region: &str| {
            let mut tool = None;
            if let Some(open) = self.open.get(id) {
                each_region(&open.engine.document().sections, &mut |_, r| {
                    if r.id == region && let RegionBody::Selector(spec) = &r.body {
                        tool = Some(spec.tool_id.clone());
                    }
                });
            }
            tool
        };
        for (region, shown) in snapshot["results"].as_object_mut().into_iter().flatten() {
            if let Some(selector) = shown.get_mut("selector").and_then(Json::as_object_mut) {
                if let Some(tool) = tool_of(region)
                    && let Some(input) = evaluated.as_ref().and_then(|r| r.regions.get(region.as_str())).and_then(|e| e.scene_inputs.as_deref())
                {
                    extras.apply(selector.entry("report").or_insert(Json::Null), &tool, input);
                }
                selector.remove("inputs");
                if let Some(e) = evaluated.as_ref().and_then(|r| r.regions.get(region.as_str()))
                    && let Some(request) = e.workbench.as_deref().and_then(|t| serde_json::from_str::<Json>(t).ok())
                {
                    let inputs = e.scene_inputs.as_deref().and_then(|t| serde_json::from_str::<Json>(t).ok()).unwrap_or(Json::Null);
                    selector.insert("sent".into(), json!({ "inputs": inputs, "facets": request["facets"] }));
                }
            }
        }
        let used: std::collections::HashSet<String> = self
            .open
            .get(id)
            .map(|o| {
                let mut used = std::collections::HashSet::new();
                each_region(&o.engine.document().sections, &mut |_, r| {
                    if let RegionBody::Selector(spec) = &r.body {
                        used.insert(spec.tool_id.clone());
                    }
                });
                used
            })
            .unwrap_or_default();
        let tools: Vec<Json> = self.selector_tools().as_array().into_iter().flatten().filter(|t| t["id"].as_str().is_some_and(|i| used.contains(i))).cloned().collect();
        snapshot["tools"] = Json::Array(tools);
        // 그림 영역은 문서에 든 자산(asset_id, 문서 옆 .assets 의 sha256 파일)만 `image_assets`(자산 id → data URL) 표로 싣는다 — 문서가 가리키는 바깥 경로는 읽지 않는다.
        // 영역은 id 로 이 표를 가리킨다(같은 자산을 여러 영역이 써도 한 번만 읽고 싣는다). 동적 선택식(select)이 있는 영역은 엔진 계산 결과를 따라야 하므로 싣지 않는다.
        // 읽기·형식·상한(한 장·표 전체)을 못 지키면 싣지 않아 그 영역은 대체 글로 찍힌다.
        if let Some(odpad) = self.open.get(id).and_then(|o| o.path.as_deref()) {
            let mut assets = serde_json::Map::new();
            let mut tried = HashSet::new();
            let mut left = MAX_PRINT_IMAGES_TOTAL;
            for region in snapshot["regions"].as_array().into_iter().flatten().filter(|r| r["kind"] == "image") {
                let spec = &region["spec"];
                let selects = spec.get("select").is_some_and(|s| s.as_str().is_none_or(|t| !t.trim().is_empty()));
                let Some(asset) = spec["asset_id"].as_str().filter(|_| !selects) else { continue };
                if !tried.insert(asset.to_owned()) {
                    continue;
                }
                if let Some((url, len)) = asset_data_url(odpad, asset, left) {
                    left -= len;
                    assets.insert(asset.to_owned(), Json::from(url));
                }
            }
            if !assets.is_empty() {
                snapshot["image_assets"] = Json::Object(assets);
            }
        }
        Ok(snapshot)
    }
}

/// 그림 자산 한 장 크기 상한(바이트) `[AI 제안]` — 인쇄 창 초기화 글에 data URL 로 실린다.
const MAX_PRINT_IMAGE: usize = 8 * 1024 * 1024;

/// 한 인쇄 요약에 싣는 그림 자산 원본 바이트 합계 상한 `[AI 제안]` — 서로 다른 자산을 많이 넣어도 요약이 이 이상(base64 로 약 4/3 배)으로 커지지 않는다.
const MAX_PRINT_IMAGES_TOTAL: usize = 32 * 1024 * 1024;

/// `odpad` 의 그림 자산 `id` 를 (data URL, 원본 바이트 수)로. 자산 id·내용 해시·그림 형식(assets::read_max·mime)과 한 장 상한·남은 합계 `left` 를 모두 지킨 것만.
/// 상한을 넘는 파일은 읽기 전에 크기로 거른다.
fn asset_data_url(odpad: &Path, id: &str, left: usize) -> Option<(String, usize)> {
    let max = MAX_PRINT_IMAGE.min(left);
    let bytes = pad_file::assets::read_max(odpad, id, max as u64).ok()?;
    let mime = pad_file::assets::mime(&bytes)?;
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = format!("data:{mime};base64,");
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { char::from(ABC[(n >> (18 - 6 * i) & 63) as usize]) } else { '=' });
        }
    }
    Some((out, bytes.len()))
}

/// 한 장의 도식 정지 그림(PNG data URL) 크기 상한(글자 수) `[AI 제안]` — 화면이 펼친 도식에서 뜬 것, 인쇄 창 초기화 글에 실린다.
const MAX_SCENE_IMAGE: usize = 4 * 1024 * 1024;

/// 인쇄 요약에 펼쳐 둔 3D 도식의 정지 그림을 `scene_images`(영역 id → PNG data URL)로 더한다. 웹이 보낸 것이라 믿지 않는다:
/// 요약에 있는 셀렉터 영역 id 이고 `data:image/png;base64,` + base64 글자뿐이며 상한 이내인 것만 싣고 나머지는 버린다(그 영역은 도식 없이 인쇄).
pub fn with_scene_images(mut snapshot: Json, images: BTreeMap<String, String>) -> Json {
    const HEAD: &str = "data:image/png;base64,";
    let selectors: HashSet<&str> = snapshot["regions"].as_array().into_iter().flatten().filter(|r| r["kind"] == "selector").filter_map(|r| r["id"].as_str()).collect();
    let kept: serde_json::Map<String, Json> = images
        .iter()
        .filter(|(id, url)| {
            selectors.contains(id.as_str())
                && url.len() <= MAX_SCENE_IMAGE
                && url.strip_prefix(HEAD).is_some_and(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')))
        })
        .map(|(id, url)| (id.clone(), Json::from(url.as_str())))
        .collect();
    if !kept.is_empty() {
        snapshot["scene_images"] = Json::Object(kept);
    }
    snapshot
}

type PrintDone = Result<(), String>;

/// 숨은 인쇄 창이 "다 그렸다/못 그렸다"를 알릴 곳: 창 이름 → 기다리는 쪽. 창 없이 시험한다.
#[derive(Default)]
pub struct PrintWaits {
    next: AtomicU64,
    waits: Mutex<HashMap<String, mpsc::Sender<PrintDone>>>,
}

impl PrintWaits {
    /// 새 인쇄 창 이름(`print-<번호>`)과 그 창의 준비 신호를 받을 쪽.
    pub fn register(&self) -> Result<(String, mpsc::Receiver<PrintDone>), String> {
        let label = format!("print-{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let (tx, rx) = mpsc::channel();
        self.waits.lock().map_err(|_| "인쇄 상태 잠금 실패".to_string())?.insert(label.clone(), tx);
        Ok((label, rx))
    }

    /// 창의 준비 신호. `error` 가 있으면 그리기 실패. 기다리는 쪽이 없는 창(이미 신호를 냈거나 등록 안 됨)은 오류.
    pub fn ready(&self, label: &str, error: Option<String>) -> Result<(), String> {
        let tx = self.waits.lock().map_err(|_| "인쇄 상태 잠금 실패".to_string())?.remove(label);
        let tx = tx.ok_or_else(|| format!("{label}: 기다리는 인쇄 창이 아닙니다"))?;
        let _ = tx.send(error.map_or(Ok(()), Err)); // 받는 쪽이 이미 시간 초과로 떠났어도 창이 할 일은 없다
        Ok(())
    }

    /// 창을 닫을 때 등록을 지운다(신호 전에 닫혀도 남지 않는다).
    pub fn forget(&self, label: &str) {
        if let Ok(mut waits) = self.waits.lock() {
            waits.remove(label);
        }
    }
}

#[cfg(test)]
mod partial_tests {
    use super::{partial_input, partial_reply};
    use serde_json::{Value as Json, json};

    // R0741: 후보 목록은 입력에서 빈 칸(null)을 빼고 `partial: true` 를 더해 보낸다 — 엔진이 든 키를 '넣은 조건' 으로 읽는다.
    #[test]
    fn partial_input_drops_nulls_and_adds_the_flag() {
        let sent = partial_input(r#"{"P_direct_N":6000,"stroke_mm":null,"mount_type":"1_block"}"#).map(|s| serde_json::from_str::<Json>(&s).unwrap_or(Json::Null));
        assert_eq!(sent, Ok(json!({"P_direct_N": 6000, "mount_type": "1_block", "partial": true})));
        assert!(partial_input("[1]").is_err(), "객체가 아니면 거절");
    }

    // 응답은 화면이 그리는 칸만 남기고 줄 순서(엔진 정렬)는 그대로, `input` 은 영역이 보낸 입력 그대로.
    #[test]
    fn partial_reply_keeps_engine_order_and_only_drawn_fields() {
        let reply = json!({"partial": {"given": ["a"], "missing": {"load": [], "life": ["b"]}, "sort": "margin_asc"}});
        let rows = [json!({"model": "X1", "verdict": "ok", "margin": 1.5, "graph": {"state": "point"}, "size": 3}), json!({"model": "X2", "verdict": "ng", "margin": 0.5})];
        let out = partial_reply(r#"{"a":1,"b":null}"#, &reply, &rows);
        assert_eq!(out["input"], json!({"a": 1, "b": null}));
        assert_eq!(out["partial"]["sort"], "margin_asc");
        assert_eq!(out["rows"][0]["model"], "X1");
        assert_eq!(out["rows"][1]["model"], "X2");
        assert!(out["rows"][0].get("graph").is_none() && out["rows"][0].get("size").is_none(), "그리지 않는 칸은 뺀다");
        assert!(out["rows"][1]["error"].is_null() && out["rows"][1]["missing"].is_null(), "없는 칸은 null");
    }
}
