//! 안드로이드 시스템 파일 창(SAF)이 주는 `content://` 와 앱 폴더 사이를 **복사**로 잇는다(R0748 폰 2단계, 사용자 2026-12-10).
//! 볼트는 앱 전용 폴더 그대로다 — 바깥 파일은 가져올 때 `<볼트>/패드/` 로 복사해 들이고, 내보낼 때는 만든 파일을 사용자가 고른 자리에 한 번 써 준다.
//! `content://` 주소는 시스템 창이 이번에 돌려준 것만 이 모듈 안(`Saf` 구현 포함)에서 한 번 쓰고 웹에는 나가지 않는다 — 웹이 주소를 넘겨 읽게 하는 명령은 없다.
//! 실제 읽기·쓰기·지우기는 호스트가 `Options::saf` 로 건넨 `Saf`(ErgoDesigner 폰 껍데기: tauri-plugin-fs 의 `content://` 열기 + JNI) 가 하고, 여기는 이름·크기·중복·검증 규칙만 둔다(데스크톱 시험이 그 규칙을 본다).
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager};

/// 가져올 파일의 크기 상한(바이트) — 패드가 파일을 읽는 상한(`pad_app::registry::MAX_BYTES`, 32 MiB)과 같다. 넘으면 읽지 않고 거절한다.
pub const MAX_IMPORT_BYTES: u64 = 32 * 1024 * 1024;

/// 폰에서 시스템 저장 창으로 내보낼 수 있는 형식(`doc_export` 의 `format`). PDF 는 만드는 길이 안드로이드에 없어 빠졌다(`print.rs` 는 WebView2 전용).
/// 판(`.odboard`)의 묶음 `odboardz` 도 폰에서 내보낸다(결함 찾기 1회차 10 — 판 묶음 확장자가 `.odpadz` 에서 `.odboardz` 로 바뀌었다). 확장자 하나 더일 뿐 새 권한·다른 검사는 그대로다.
pub const EXPORT_EXTS: [&str; 6] = ["docx", "tex", "md", "html", "odpadz", "odboardz"];

/// 동시에 살아 있는 내보내기 임시 자리의 상한 — 저장 창을 열어 둔 채 또 내보내기를 눌러도 이 수를 넘으면 거절한다(뚫린 화면이 임시 파일을 무한히 쌓지 못하게).
pub const MAX_EXPORT_STAGES: usize = 4;
/// 내보내기 임시 자리가 남아도 되는 시간 — 저장 창이 떠 있는 동안은 남아야 하니 넉넉히.
const EXPORT_TTL: Duration = Duration::from_secs(3600);
/// 가져오기 임시 파일(그림·표·팩)이 남아도 되는 시간 — 고른 직후 이어지는 명령이 읽고 나면 쓸모없다.
const IMPORT_TTL: Duration = Duration::from_secs(600);
/// 창이 방금 만든 빈 파일로 보는 시간 폭(밀리초) — 파일 앱이 알려 준 수정 시각이 지금과 이만큼 안에 있을 때만(앞뒤 시계 어긋남은 1분까지 봐 준다).
const FRESH_MS: (i64, i64) = (-60_000, 120_000);

/// 파일 앱이 아는 `content://` 파일의 정보 — 모르는 칸은 `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// `OpenableColumns.DISPLAY_NAME`
    pub name: Option<String>,
    /// `OpenableColumns.SIZE`(바이트)
    pub size: Option<u64>,
    /// `Document.COLUMN_LAST_MODIFIED`(1970 년부터 밀리초)
    pub modified_ms: Option<i64>,
}

/// 쓰기 실패 — `touched` 는 대상 파일을 이미 열어 비웠는지(그 뒤 실패면 있던 내용이 일부 지워졌을 수 있다).
#[derive(Debug)]
pub struct WriteFail {
    pub why: String,
    pub touched: bool,
}

/// `content://` 를 읽고 쓰는 손잡이 — 안드로이드 껍데기가 구현한다(`shell/src/saf.rs`). 주소는 글(uri)로만 오가고 어떤 메서드도 웹에서 직접 부를 수 없다.
pub trait Saf: Send + Sync {
    /// 파일 앱이 아는 이름·크기·수정 시각.
    fn info(&self, uri: &str) -> Info;
    /// 처음부터 끝까지 읽는다 — `max` 바이트를 넘으면 오류(앞부분만 읽고 멈춘다).
    fn read(&self, uri: &str, max: u64) -> Result<Vec<u8>, String>;
    /// `src` 를 그 주소에 덮어쓴다(길이를 0 으로 줄이고 씀). 쓴 바이트 수를 돌려준다. 읽을 쪽은 부른 쪽이 **먼저** 열어 둔다 — 그 파일을 못 열어 생긴 실패가 대상에 닿지 않게.
    fn write_from(&self, uri: &str, src: &mut dyn Read) -> Result<u64, WriteFail>;
    /// 시스템 저장 창이 먼저 만든 빈 파일을 지운다(쓰기에 실패했을 때).
    fn delete(&self, uri: &str) -> Result<(), String>;
}

/// 가져온 파일을 둘 곳.
pub enum Dest<'a> {
    /// 앱 안 문서 폴더(`<볼트>/패드/` 또는 그 문서의 폴더) — 겹치지 않는 이름으로 복사하고, 같은 내용이 이미 있으면 새로 만들지 않는다.
    Vault(&'a Path),
    /// 앱 캐시의 임시 폴더 — 그림·표·팩처럼 읽고 나면 쓸모없는 파일(10분 지나면 지운다).
    Stage,
}

/// 임시 자리의 종류 — 내보내기는 저장 창이 떠 있는 동안 남아야 하고, 가져오기는 곧 쓸모없어진다.
#[derive(Clone, Copy, PartialEq)]
pub enum Stage {
    Import,
    Export,
}

impl Stage {
    fn prefix(self) -> &'static str {
        match self {
            Stage::Import => "i-",
            Stage::Export => "e-",
        }
    }
}

/// `import` 의 결과.
#[derive(Debug)]
pub struct Imported {
    pub path: PathBuf,
    /// 같은 내용이 이미 있어 새로 만들지 않고 그 파일을 가리킨다.
    pub reused: bool,
    /// 알림에 쓸 파일 이름(몸통 + 확장자).
    pub name: String,
}

// ---- 순수 규칙(데스크톱 시험이 본다) -------------------------------------------------------------

/// 이름의 확장자(소문자). 없으면 `None`.
fn name_ext(name: &str) -> Option<String> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let (stem, ext) = base.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// 이름에서 만들 파일 몸통: 경로·확장자를 떼고 파일 이름에 못 쓰는 글자는 `_`, 앞뒤 공백·점은 뗀다. 60자까지. 비면 `가져온 계산서`.
fn clean_stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = match base.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s,
        _ => base,
    };
    let cleaned: String = stem.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let cleaned: String = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.').chars().take(60).collect();
    if cleaned.is_empty() { "가져온 계산서".to_string() } else { cleaned }
}

/// 고른 파일의 종류: 이름에 확장자가 있으면 `exts` 안이어야 하고(아니면 거절), 이름·확장자를 모르면 후보가 하나일 때만 그것으로 본다.
fn pick_ext(name: Option<&str>, exts: &[&str]) -> Result<String, String> {
    let list = || exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join("·");
    match name.and_then(name_ext) {
        Some(ext) if exts.iter().any(|e| e.eq_ignore_ascii_case(&ext)) => Ok(ext),
        Some(_) => Err(format!("{} 파일만 가져올 수 있어요 — 고른 파일: {}", list(), name.unwrap_or(""))),
        None if exts.len() == 1 => Ok(exts[0].to_ascii_lowercase()),
        None => Err(format!("파일 종류를 알 수 없어요 — {} 이름의 파일을 골라 주세요", list())),
    }
}

/// `dir` 안에서 겹치지 않는 이름을 만들며 `bytes` 를 쓴다: `이름.확장자`, 있으면 `이름 2.확장자`, `이름 3.확장자`… (`free_doc_path` 와 같은 규칙, `create_new` 라 겹쳐 쓰지 않는다).
fn write_new(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    for n in 1u32.. {
        let name = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
                    drop(f);
                    let _ = std::fs::remove_file(&path); // 반쯤 쓴 파일을 남기지 않는다
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("u32 를 다 써도 이름이 겹칠 수 없다")
}

/// 같은 확장자의 파일 중 내용이 `bytes` 와 바이트까지 같은 것(길이가 같은 것만 sha-256 으로 견준다). 이름·수정 시각은 안 본다 — 그래서 이미 가져와 고친 문서는 원본과 다르니 새 사본으로 들어온다.
/// `busy`(저장 안 한 편집이 있는 열린 문서)인 파일은 뺀다: 그 문서를 열어 보여 주면 방금 고른 파일이 아니라 편집 중인 화면이 뜬다.
fn find_same(dir: &Path, ext: &str, bytes: &[u8], busy: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let want = Sha256::digest(bytes);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case(ext)))
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64))
        .map(|e| e.path())
        .filter(|p| !busy(p))
        .find(|p| std::fs::read(p).is_ok_and(|b| Sha256::digest(&b) == want))
}

/// 가져오기·내보내기 임시 폴더의 뿌리 — 앱 캐시 아래 `pad-stage`.
fn stage_root(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_cache_dir().map(|d| d.join("pad-stage")).map_err(|e| format!("앱 임시 폴더를 찾지 못했어요: {e}"))
}

/// 임시 폴더 한 칸이 남아도 되는 시간 — 이름 머리(`e-`/`i-`)로 가른다. 머리가 없는 옛 칸은 가져오기와 같다.
fn ttl_of(name: &str) -> Duration {
    if name.starts_with(Stage::Export.prefix()) { EXPORT_TTL } else { IMPORT_TTL }
}

/// 시간이 지난 임시 폴더를 지운다(가져오다 끊긴 것·내보내다 끊긴 것). 실패는 무시한다.
fn purge_stale(root: &Path, now: SystemTime) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age > ttl_of(&e.file_name().to_string_lossy()));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// 살아 있는 내보내기 임시 자리 수.
fn live_exports(root: &Path) -> usize {
    std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(Stage::Export.prefix())).count()
}

/// 앱이 시작할 때 임시 폴더를 통째로 비운다 — 그때는 열려 있는 저장 창·가져오기가 없다(지난 실행이 남긴 것·끊긴 것).
pub fn purge_all(app: &AppHandle) {
    if let Ok(root) = stage_root(app) {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// 새 임시 파일 자리 `<캐시>/pad-stage/<종류-유일한 폴더>/<이름>` (폴더만 만든다). 시간이 지난 것은 먼저 치운다.
pub fn new_stage(app: &AppHandle, kind: Stage, name: &str) -> Result<PathBuf, String> {
    make_stage(&stage_root(app)?, kind, name)
}

/// 이 칸에서 내보내기가 이미 시작됐다는 표시 파일 이름(`claim_stage`).
const BUSY: &str = ".busy";

/// 내보내기는 동시에 `MAX_EXPORT_STAGES` 개까지 — 가득 차면 **가장 오래된 아직 안 쓰는 칸**을 버리고 새로 받는다. 거절하지 않는 까닭: 뚫린 화면이 저장 자리만 4번 받아 두고 안 쓰면
/// (칸은 `doc_export` 가 와야 지워진다) 사용자의 정상 내보내기가 시간 한도(1시간)까지 막히기 때문이다. 이미 내보내기가 시작된 칸(`BUSY`)은 버리지 않는다 — 시스템 저장 창이 열려 있는 동안의 파일이다.
/// 모든 칸이 시작된 것이면(진짜 내보내기 4개가 한창) 그때만 거절한다. 대가: 흘러 넘치는 동안 저장 자리를 받고 아직 `doc_export` 를 안 부른 정상 내보내기는 한 번 거절될 수 있다(다시 누르면 된다).
fn make_stage(root: &Path, kind: Stage, name: &str) -> Result<PathBuf, String> {
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    std::fs::create_dir_all(root).map_err(|e| format!("임시 폴더를 만들지 못했어요: {e}"))?;
    purge_stale(root, SystemTime::now());
    if kind == Stage::Export && live_exports(root) >= MAX_EXPORT_STAGES && !evict_oldest_idle_export(root) {
        return Err("내보내기가 이미 여러 개 진행 중이에요 — 하나가 끝난 뒤 다시 눌러 주세요".to_string());
    }
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = root.join(format!("{}{nanos}-{}", kind.prefix(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("임시 폴더를 만들지 못했어요: {e}"))?;
    Ok(dir.join(name))
}

/// 내보내기 칸 중 `BUSY` 가 없는 가장 오래된 것을 지운다. 지웠으면 참.
fn evict_oldest_idle_export(root: &Path) -> bool {
    let oldest = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(Stage::Export.prefix()) && !e.path().join(BUSY).exists())
        .filter_map(|e| Some((e.metadata().and_then(|m| m.modified()).ok()?, e.path())))
        .min_by_key(|(t, _)| *t);
    oldest.is_some_and(|(_, dir)| std::fs::remove_dir_all(dir).is_ok())
}

/// `doc_export` 가 이 칸으로 내보내기를 시작했다고 표시한다 — 이제 자리가 모자라도 이 칸은 버려지지 않는다.
pub fn claim_stage(app: &AppHandle, path: &Path) {
    if let Some(dir) = stage_dir_in(&stage_root(app).unwrap_or_default(), path) {
        let _ = std::fs::write(dir.join(BUSY), b"");
    }
}

/// `path` 가 임시 뿌리 `root` 바로 아래 칸 안의 파일이면 그 칸(실제 경로). 글자 비교가 아니라 실제 경로로 본다(`..`·링크로 빠져나가지 못하게, 사용자 폴더 이름이 우연히 같아도 속지 않게).
fn stage_dir_in(root: &Path, path: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let dir = path.parent()?.canonicalize().ok()?;
    path.file_name()?;
    (dir.parent() == Some(root.as_path())).then_some(dir)
}

/// `path` 가 `new_stage(.., Export, ..)` 가 낸 자리(임시 폴더의 내보내기 칸 아래 파일)인가.
pub fn is_export_stage(app: &AppHandle, path: &Path) -> bool {
    stage_root(app).ok().and_then(|r| stage_dir_in(&r, path)).is_some_and(|d| d.file_name().is_some_and(|n| n.to_string_lossy().starts_with(Stage::Export.prefix())))
}

/// 임시 파일이 든 칸(실제 임시 뿌리 `pad-stage` 바로 아래 폴더)을 통째로 지운다(내보낸 그림 폴더 포함, 실패는 무시). 임시 뿌리 밖이면 아무것도 안 지운다.
pub fn drop_stage(app: &AppHandle, path: &Path) {
    if let Some(dir) = stage_root(app).ok().and_then(|r| stage_dir_in(&r, path)) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// 오류 글에서 `content://…` 주소를 가린다 — 파일 앱·플러그인 오류는 주소를 글에 담는데(예: "no file descriptor available for content://…") 그 글이 웹으로 나가면 주소가 샌다.
/// 주소는 공백·따옴표·괄호·꺾쇠 앞에서 끝난 것으로 본다(R0748 결함 찾기 2회차 6).
pub fn redact_uris(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("content://") {
        out.push_str(&rest[..i]);
        out.push_str("<파일 앱 주소>");
        let tail = &rest[i..];
        let end = tail.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | ')' | '<' | '>' | ',')).unwrap_or(tail.len());
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// 임시 칸 안의 그림 폴더(`<이름>.assets`)에 든 파일 수 — md·html 내보내기가 상대 참조하는 그림을 옆에 복사해 두므로(`pad_file::assets::copy_assets`), 한 파일만 나가는 폰에서는 이 그림이 빠진다.
pub fn assets_left_behind(staged: &Path) -> usize {
    let Some(dir) = staged.parent() else { return 0 };
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && e.file_name().to_string_lossy().ends_with(".assets"))
        .map(|e| std::fs::read_dir(e.path()).map_or(0, |d| d.flatten().filter(|f| f.path().is_file()).count()))
        .sum()
}

// ---- 시스템 창과 오가기 ---------------------------------------------------------------------------

/// 시스템 열기 창이 고른 `uri` 를 읽어 `into`(`Dest`)에 놓는다. `exts` 밖 종류는 거절, `MAX_IMPORT_BYTES` 를 넘으면 거절.
/// `Vault` 는 같은 내용이 이미 있으면(`busy` 인 파일은 빼고) 새로 만들지 않고 그 파일을 가리키며(`reused`), `.odpad` 는 열어 볼 수 있는 파일인지 확인해 못 열면 복사본을 지운다.
pub fn import(app: &AppHandle, saf: &dyn Saf, uri: &str, exts: &[&str], into: Dest, busy: &dyn Fn(&Path) -> bool) -> Result<Imported, String> {
    let name = saf.info(uri).name;
    let ext = pick_ext(name.as_deref(), exts)?;
    let bytes = saf.read(uri, MAX_IMPORT_BYTES).map_err(|e| if e == too_big() { e } else { format!("파일 앱의 파일을 읽지 못했어요: {e}") })?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(too_big());
    }
    if bytes.is_empty() {
        return Err("빈 파일이에요(0바이트)".to_string());
    }
    let stem = clean_stem(name.as_deref().unwrap_or(""));
    let shown = format!("{stem}.{ext}");
    match into {
        Dest::Vault(dir) => {
            std::fs::create_dir_all(dir).map_err(|e| format!("문서 폴더를 만들지 못했어요: {e}"))?;
            if let Some(same) = find_same(dir, &ext, &bytes, busy) {
                let name = same.file_name().map_or(shown, |n| n.to_string_lossy().into_owned());
                return Ok(Imported { path: same, reused: true, name });
            }
            let path = write_new(dir, &stem, &ext, &bytes).map_err(|e| format!("문서 폴더에 복사하지 못했어요: {e}"))?;
            if ext == "odpad" || ext == "odboard" {
                if let Err(e) = pad_file::read(&path) {
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("열 수 없는 .{ext} 파일이에요: {e}"));
                }
            }
            let name = path.file_name().map_or(shown, |n| n.to_string_lossy().into_owned());
            Ok(Imported { path, reused: false, name })
        }
        Dest::Stage => {
            let path = new_stage(app, Stage::Import, &shown)?;
            std::fs::write(&path, &bytes).map_err(|e| format!("임시 폴더에 복사하지 못했어요: {e}"))?;
            Ok(Imported { path, reused: false, name: shown })
        }
    }
}

/// 크기 상한을 넘긴 파일을 거절하는 글 — 읽기는 상한 한 바이트 뒤에서 멈추니 실제 크기는 모른다.
pub fn too_big() -> String {
    format!("파일이 너무 커요 — {} MiB 까지 가져올 수 있어요", MAX_IMPORT_BYTES / (1024 * 1024))
}

/// 창이 돌려준 직후(쓰기 전) 파일 앱의 정보가 '이번 창이 방금 만든 빈 파일'로 볼 만한가 — 크기가 0 이고 수정 시각이 지금 언저리일 때만.
/// 모르면(크기·시각을 안 알려 주는 제공자) 아니라고 본다: 기존 파일을 잘못 지우느니 빈 파일이 남는 쪽을 고른다.
fn fresh_empty(info: &Info, now_ms: i64) -> bool {
    info.size == Some(0) && info.modified_ms.is_some_and(|m| (FRESH_MS.0..=FRESH_MS.1).contains(&(now_ms - m)))
}

/// 만들어 둔 임시 파일 `staged` 를 시스템 저장 창이 고른 `uri` 에 쓴다. 창은 만들 파일이 다 된 뒤에 띄운다 — 만들기가 실패하거나 사용자가 취소하면 파일 앱에 아무것도 남지 않는다.
/// 임시 파일은 **대상을 열기 전에** 연다. 쓰기가 실패했을 때: 창이 방금 만든 빈 파일(`fresh_empty`)이면 지우고, 그렇지 않으면(저장 창에서 기존 파일 덮어쓰기를 골랐으면 창이 기존 파일의 주소를 돌려준다)
/// **절대 지우지 않고** 사실대로 알린다 — 대상을 열기 전 실패면 그대로이고, 연 뒤 실패면 일부 지워졌을 수 있다. `now_ms` 는 지금(1970 년부터 밀리초).
pub fn deliver(saf: &dyn Saf, uri: &str, name: &str, staged: &Path, now_ms: i64) -> Result<String, String> {
    let mut src = std::fs::File::open(staged).map_err(|e| format!("내보낼 파일을 읽지 못했어요: {e}"))?;
    let want = src.metadata().map_err(|e| format!("내보낼 파일을 읽지 못했어요: {e}"))?.len();
    let before = saf.info(uri);
    let fresh = fresh_empty(&before, now_ms);
    let failed = |why: String, touched: bool| -> String {
        let after = if fresh {
            match saf.delete(uri) {
                Ok(()) => "창이 만든 빈 파일은 지웠어요".to_string(),
                Err(e) => format!("창이 만든 빈 파일을 지우지 못했어요({e}) — 파일 앱에서 지워 주세요"),
            }
        } else if touched {
            "고른 파일이 이미 있던 파일이라면 내용이 일부 지워졌을 수 있어요 — 원본을 확인해 주세요".to_string()
        } else if before.size.is_none() {
            "대상 파일은 건드리지 않았어요(파일 앱이 크기를 알려 주지 않아, 빈 파일이 새로 생겼다면 파일 앱에서 지워 주세요)".to_string()
        } else {
            "대상 파일은 건드리지 않았어요".to_string()
        };
        format!("파일 앱에 쓰지 못했어요: {why} — {after}")
    };
    match saf.write_from(uri, &mut src) {
        Ok(n) if n == want => Ok(saf.info(uri).name.unwrap_or_else(|| name.to_string())),
        Ok(n) => Err(failed(format!("{want} 바이트 중 {n} 바이트만 써졌어요"), true)),
        Err(f) => Err(failed(f.why, f.touched)),
    }
}

/// 지금 시각(1970 년부터 밀리초) — `deliver` 에 넘긴다.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Clean(PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(tag: &str) -> (PathBuf, Clean) {
        let dir = std::env::temp_dir().join(format!("ergo-pad-saf-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        (dir.clone(), Clean(dir))
    }

    #[test]
    fn phone_export_kinds_include_the_board_bundle_and_still_leave_out_pdf() {
        assert!(EXPORT_EXTS.contains(&"odboardz"), "판 묶음을 폰에서 내보낼 수 있다");
        assert!(EXPORT_EXTS.contains(&"odpadz"));
        assert!(!EXPORT_EXTS.contains(&"pdf") && !EXPORT_EXTS.contains(&"odboard"), "다른 검사는 그대로 — PDF·판 파일 자체는 이 길이 아니다");
        assert_eq!(pick_ext(Some("판.odboardz"), &EXPORT_EXTS).as_deref(), Ok("odboardz"));
        assert!(pick_ext(Some("판.odboard"), &EXPORT_EXTS).is_err());
    }

    #[test]
    fn names_get_their_extension_and_odd_names_are_cleaned() {
        assert_eq!(name_ext("계산서.ODPAD").as_deref(), Some("odpad"));
        assert_eq!(name_ext("primary:Download/a.b.mdproj").as_deref(), Some("mdproj"));
        assert_eq!(name_ext("noext"), None);
        assert_eq!(name_ext(".hidden"), None);
        assert_eq!(clean_stem("교량 계산서.odpad"), "교량 계산서");
        assert_eq!(clean_stem("a/b\\c:d*e?.odpad"), "c_d_e_");
        assert_eq!(clean_stem("..odpad"), "가져온 계산서"); // 몸통이 비었다
        assert_eq!(clean_stem(""), "가져온 계산서");
        assert_eq!(clean_stem(&"가".repeat(100)).chars().count(), 60);
    }

    #[test]
    fn only_listed_kinds_come_in() {
        let docs = ["odpad", "mdproj"];
        assert_eq!(pick_ext(Some("a.odpad"), &docs).unwrap(), "odpad");
        assert_eq!(pick_ext(Some("A.MDPROJ"), &docs).unwrap(), "mdproj");
        assert!(pick_ext(Some("a.pdf"), &docs).unwrap_err().contains(".odpad·.mdproj"));
        assert!(pick_ext(None, &docs).is_err()); // 후보가 둘이면 이름 없이는 모른다
        assert_eq!(pick_ext(Some("보드.ODBOARD"), &["odpad", "odboard", "mdproj"]).unwrap(), "odboard");
        assert_eq!(pick_ext(None, &["xlsx"]).unwrap(), "xlsx");
        assert_eq!(pick_ext(Some("noext"), &["odpack"]).unwrap(), "odpack");
    }

    fn never(_: &Path) -> bool {
        false
    }

    #[test]
    fn imports_never_overwrite_and_the_same_content_is_not_copied_twice() {
        let (dir, _clean) = tmp("dedupe");
        let a = write_new(&dir, "계산서", "odpad", b"AAAA").unwrap();
        assert_eq!(a, dir.join("계산서.odpad"));
        let b = write_new(&dir, "계산서", "odpad", b"BBBB").unwrap();
        assert_eq!(b, dir.join("계산서 2.odpad"));
        assert_eq!(std::fs::read(&a).unwrap(), b"AAAA"); // 있던 파일은 그대로
        // 같은 내용: 이름이 달라도 있던 파일을 가리킨다
        assert_eq!(find_same(&dir, "odpad", b"BBBB", &never), Some(b.clone()));
        // 길이가 같아도 내용이 다르면 새 것, 확장자가 다르면 다른 종류
        assert_eq!(find_same(&dir, "odpad", b"CCCC", &never), None);
        assert_eq!(find_same(&dir, "mdproj", b"AAAA", &never), None);
        // 저장 안 한 편집이 있는 열린 문서(busy)는 같은 내용 맞춤에서 빠진다 — 새 사본이 만들어진다(R0748 결함 찾기 8)
        assert_eq!(find_same(&dir, "odpad", b"BBBB", &|p: &Path| p == b.as_path()), None);
    }

    #[test]
    fn stale_stage_folders_are_purged_by_kind_and_dropped_with_everything_in_them() {
        let (dir, _clean) = tmp("purge");
        let root = dir.join("pad-stage");
        let mk = |name: &str, age: Duration| {
            let d = root.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::File::open(&d).unwrap().set_modified(SystemTime::now() - age).unwrap();
            d
        };
        let fresh_export = mk("e-1-1", Duration::from_secs(1800)); // 30분: 내보내기 한도(1시간) 안
        let old_export = mk("e-2-2", Duration::from_secs(7200)); // 2시간: 넘음
        let fresh_import = mk("i-3-3", Duration::from_secs(60)); // 1분: 가져오기 한도(10분) 안
        let old_import = mk("i-4-4", Duration::from_secs(1200)); // 20분: 넘음
        let legacy = mk("5-5", Duration::from_secs(1200)); // 머리 없는 옛 칸은 가져오기와 같다
        purge_stale(&root, SystemTime::now());
        assert!(fresh_export.exists() && fresh_import.exists());
        assert!(!old_export.exists() && !old_import.exists() && !legacy.exists());
        assert_eq!(live_exports(&root), 1);
        // 칸을 통째로(그림 폴더까지) 지운다 — `pad-stage` 바로 아래 칸만
        let file = fresh_export.join("계산서.md");
        std::fs::write(&file, b"x").unwrap();
        std::fs::create_dir_all(fresh_export.join("계산서.assets")).unwrap();
        std::fs::write(fresh_export.join("계산서.assets").join("g1"), b"png").unwrap();
        assert_eq!(assets_left_behind(&file), 1);
        let dropped = stage_dir_in(&root, &file).unwrap();
        std::fs::remove_dir_all(dropped).unwrap();
        assert!(!fresh_export.exists());
        let outside = dir.join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        let keep = outside.join("a.md");
        std::fs::write(&keep, b"x").unwrap();
        assert!(stage_dir_in(&root, &keep).is_none(), "pad-stage 밖은 칸이 아니다");
    }

    #[test]
    fn a_user_folder_named_like_the_stage_root_is_not_deleted() {
        // 데스크톱에서 사용자가 `pad-stage` 라는 폴더를 가지고 있어도 그 안은 지우지 않는다 — 임시 뿌리는 글자가 아니라 실제 경로(`stage_root`)로 비교한다(R0748 결함 찾기 2회차 2)
        let (dir, _clean) = tmp("lookalike");
        let root = dir.join("cache").join("pad-stage");
        let mine = root.join("i-1-1");
        std::fs::create_dir_all(&mine).unwrap();
        let theirs = dir.join("문서").join("pad-stage").join("내 자료");
        std::fs::create_dir_all(&theirs).unwrap();
        let keep = theirs.join("a.odpack");
        std::fs::write(&keep, b"x").unwrap();
        assert!(stage_dir_in(&root, &keep).is_none(), "사용자 폴더는 임시 칸이 아니다");
        assert!(stage_dir_in(&root, &mine.join("..").join("..").join("문서").join("pad-stage").join("내 자료").join("a.odpack")).is_none(), "`..` 로 돌아가도 같다");
        let got = stage_dir_in(&root, &mine.join("f.odpack")).unwrap();
        assert_eq!(got, mine.canonicalize().unwrap());
    }

    #[test]
    fn a_full_export_stage_set_drops_the_oldest_idle_one_but_never_a_started_one() {
        // 뚫린 화면이 저장 자리만 받아 채워도 사용자의 정상 내보내기가 막히지 않는다(R0748 결함 찾기 2회차 3)
        let (dir, _clean) = tmp("evict");
        let root = dir.join("pad-stage");
        let mut made = Vec::new();
        for i in 0..MAX_EXPORT_STAGES {
            let p = make_stage(&root, Stage::Export, "계산서.md").unwrap();
            let d = p.parent().unwrap().to_path_buf();
            std::fs::File::open(&d).unwrap().set_modified(SystemTime::now() - Duration::from_secs(100 - i as u64)).unwrap(); // 앞에 만든 것이 더 오래됨
            made.push(d);
        }
        std::fs::write(made[0].join(BUSY), b"").unwrap(); // 가장 오래된 것은 내보내기가 시작됐다
        let fifth = make_stage(&root, Stage::Export, "계산서.md").unwrap();
        assert!(made[0].exists(), "시작된 칸은 버려지지 않는다");
        assert!(!made[1].exists(), "그다음 오래된 놀고 있는 칸이 버려진다");
        assert!(made[2].exists() && made[3].exists() && fifth.parent().unwrap().exists());
        assert_eq!(live_exports(&root), MAX_EXPORT_STAGES);
        // 가져오기 칸은 상한과 무관하다
        assert!(make_stage(&root, Stage::Import, "a.odpad").is_ok());
        // 전부 시작된 것이면 그때만 거절한다
        for e in std::fs::read_dir(&root).unwrap().flatten() {
            std::fs::write(e.path().join(BUSY), b"").unwrap();
        }
        assert!(make_stage(&root, Stage::Export, "계산서.md").unwrap_err().contains("진행 중"));
    }

    #[test]
    fn content_addresses_are_blanked_out_of_error_text() {
        let u = "content://com.android.providers.media.documents/document/image%3A34";
        assert_eq!(redact_uris(&format!("no file descriptor available for {u}")), "no file descriptor available for <파일 앱 주소>");
        assert_eq!(redact_uris(&format!("open failed: '{u}' (EACCES) and {u}.")), "open failed: '<파일 앱 주소>' (EACCES) and <파일 앱 주소>");
        assert_eq!(redact_uris("주소 없는 글"), "주소 없는 글");
    }

    #[test]
    fn unknown_size_or_time_never_counts_as_a_fresh_empty_file() {
        // 파일 앱이 크기나 수정 시각을 못 알려 주면(미디어 저장소 등) 지우지 않는다 — 기존 파일을 잘못 지우는 것보다 빈 파일이 남는 쪽(R0748 결함 찾기 2회차 1)
        assert!(!fresh_empty(&Info { name: Some("a.md".into()), size: None, modified_ms: None }, 1_000_000));
        assert!(!fresh_empty(&Info { name: Some("a.md".into()), size: Some(0), modified_ms: None }, 1_000_000));
        assert!(!fresh_empty(&Info { name: Some("a.md".into()), size: None, modified_ms: Some(1_000_000) }, 1_000_000));
    }

    #[test]
    fn size_cap_message_names_the_limit() {
        assert!(too_big().contains("32 MiB"));
    }

    /// 가짜 파일 앱: `info` 는 창이 돌려준 직후의 상태, `fail` 이 있으면 쓰기가 그렇게 실패한다.
    struct Fake {
        info: Info,
        fail: Option<(&'static str, bool)>,
        deleted: std::sync::Mutex<bool>,
        wrote: std::sync::Mutex<Option<Vec<u8>>>,
        touched: std::sync::Mutex<bool>,
    }
    impl Fake {
        fn new(info: Info, fail: Option<(&'static str, bool)>) -> Self {
            Fake { info, fail, deleted: Default::default(), wrote: Default::default(), touched: Default::default() }
        }
    }
    impl Saf for Fake {
        fn info(&self, _: &str) -> Info {
            self.info.clone()
        }
        fn read(&self, _: &str, _: u64) -> Result<Vec<u8>, String> {
            unreachable!()
        }
        fn write_from(&self, _: &str, src: &mut dyn Read) -> Result<u64, WriteFail> {
            *self.touched.lock().unwrap() = true;
            if let Some((why, touched)) = self.fail {
                return Err(WriteFail { why: why.to_string(), touched });
            }
            let mut v = Vec::new();
            src.read_to_end(&mut v).unwrap();
            let n = v.len() as u64;
            *self.wrote.lock().unwrap() = Some(v);
            Ok(n)
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            *self.deleted.lock().unwrap() = true;
            Ok(())
        }
    }
    const NOW: i64 = 1_800_000_000_000;
    fn info(size: Option<u64>, modified_ms: Option<i64>) -> Info {
        Info { name: Some("계산서.md".into()), size, modified_ms }
    }

    #[test]
    fn a_failed_write_deletes_only_the_empty_file_the_window_just_made() {
        let (dir, _clean) = tmp("deliver");
        let staged = dir.join("a.md");
        std::fs::write(&staged, b"hello").unwrap();
        // 창이 방금 만든 빈 파일: 지운다
        let fake = Fake::new(info(Some(0), Some(NOW - 2000)), Some(("끊김", true)));
        let e = deliver(&fake, "content://x/1", "a.md", &staged, NOW).unwrap_err();
        assert!(*fake.deleted.lock().unwrap() && e.contains("빈 파일은 지웠어요"), "{e}");
        // 기존 파일(내용 있음) 덮어쓰기: 열었다가 실패 — 지우지 않고 '일부 지워졌을 수 있어요'
        let fake = Fake::new(info(Some(500), Some(NOW - 86_400_000)), Some(("끊김", true)));
        let e = deliver(&fake, "content://x/1", "a.md", &staged, NOW).unwrap_err();
        assert!(!*fake.deleted.lock().unwrap(), "기존 파일을 지우면 안 된다");
        assert!(e.contains("일부 지워졌을 수") && !e.contains("지웠어요"), "{e}");
        // 기존 파일: 대상을 열기 전 실패 — 그대로라고 알린다
        let fake = Fake::new(info(Some(500), Some(NOW - 86_400_000)), Some(("열기 거절", false)));
        let e = deliver(&fake, "content://x/1", "a.md", &staged, NOW).unwrap_err();
        assert!(!*fake.deleted.lock().unwrap() && e.contains("건드리지 않았어요") && !e.contains("일부 지워"), "{e}");
        // 크기를 안 알려 주는 제공자·옛 빈 파일(수정 시각이 오래됨)은 지우지 않는다
        for i in [info(None, None), info(Some(0), Some(NOW - 3_600_000)), info(Some(0), None)] {
            let fake = Fake::new(i, Some(("끊김", false)));
            let e = deliver(&fake, "content://x/1", "a.md", &staged, NOW).unwrap_err();
            assert!(!*fake.deleted.lock().unwrap(), "{e}");
        }
    }

    #[test]
    fn a_missing_staged_file_never_touches_the_target() {
        let (dir, _clean) = tmp("deliver-missing");
        let fake = Fake::new(info(Some(0), Some(NOW - 1000)), None);
        let e = deliver(&fake, "content://x/1", "a.md", &dir.join("없음.md"), NOW).unwrap_err();
        assert!(e.contains("내보낼 파일을 읽지 못했어요"), "{e}");
        assert!(!*fake.touched.lock().unwrap() && !*fake.deleted.lock().unwrap(), "임시 파일을 못 열면 대상은 열지도 지우지도 않는다");
    }

    #[test]
    fn a_good_delivery_writes_the_bytes_and_reports_the_name() {
        let (dir, _clean) = tmp("deliver-ok");
        let staged = dir.join("a.md");
        std::fs::write(&staged, b"hello").unwrap();
        let fake = Fake::new(info(Some(0), Some(NOW)), None);
        assert_eq!(deliver(&fake, "content://x/1", "a.md", &staged, NOW).unwrap(), "계산서.md");
        assert_eq!(fake.wrote.lock().unwrap().as_deref(), Some(&b"hello"[..]));
        assert!(!*fake.deleted.lock().unwrap());
    }

    #[test]
    fn only_a_fresh_empty_file_counts_as_made_by_the_window() {
        assert!(fresh_empty(&info(Some(0), Some(NOW - 5000)), NOW));
        assert!(fresh_empty(&info(Some(0), Some(NOW + 30_000)), NOW)); // 시계가 조금 앞섬
        assert!(!fresh_empty(&info(Some(0), Some(NOW - 600_000)), NOW));
        assert!(!fresh_empty(&info(Some(1), Some(NOW)), NOW));
        assert!(!fresh_empty(&info(None, Some(NOW)), NOW));
    }
}
