//! DrawBOM 과 갈라서기 — 첫 실행에 한 번 DrawBOM 의 자료를 허브 전용 자리(`ErgoHub`)로 **복사**해 온다(R0688,
//! 사용자 2026-11-24: DrawBOM 은 따로 유지보수하고, 허브는 동기화 서버로 여러 PC 를 맞추는 앱으로 쓴다
//! · "허브 전용 폴더로 분리 — 허브는 새 폴더(ErgoHub)를 쓰고, 처음 켤 때 옛 자료가 있으면 복사해 옵니다. DrawBOM 자료는 건드리지 않아 두 프로그램이 서로 영향을 주지 않습니다").
//!
//! 규칙(설계도 2절·5.3절 표):
//! - **복사할 때만** 옛 자리를 읽는다(옮기기·지우기 아님, 쓰지도 않는다). 끝난 뒤 허브는 옛 자리를 읽지도 쓰지도 않는다.
//! - 새 자리에 파일이 없고(빈 폴더만 있으면 빈 자리로 본다) 옛 자리에 복사할 파일이 있을 때만 한다. 새 자리에 파일이 하나라도 있으면 건드리지 않는다.
//! - 반쪽 자료로 시작하지 않는다: 같은 폴더 옆 임시 자리(`<새 자리>.copying`)에 다 복사하고 검증한 뒤 표식을 남기고 **이름 바꾸기 한 번**으로 새 자리가 된다.
//!   중간에 끊기거나 실패하면 새 자리는 생기지 않고(임시 자리는 치운다) 호출한 쪽이 한국어 오류를 알린 뒤 멈춘다 — 빈 새 자리로 시작하지 않는다. 다음 실행에 처음부터 다시 한다.
//!   실패 화면의 [DrawBOM 자료 없이 시작] 을 고르면 그 선택을 이 PC 에 남기고([`choose_empty`]) 다음 실행부터 빈 새 자리로 시작한다. 나중에 [`super::import`] 로 합치면 선택을 지운다.
//! - DrawBOM 에서 온 사용자는 보던 색으로 시작한다: 이름을 바꾸기 전에 임시 자리의 설정에 `ui.look = "drawbom"` 을 적는다(`write_look`).
//! - 끝나면 새 자리에 표식 `split_from_drawbom.json`(언제·어디서·파일 수·안 가져온 것)을 남긴다.
//! - **`location.json`**(DrawBOM 이 기본 자리를 다른 폴더로 돌려 둔 경우): 그 폴더의 자료를 새 기본 자리로 **복사**하고(닿지 않으면
//!   기본 자리의 옛 사본을 대신 복사하지 않고 실패로 끝낸다 — `Plan::away`. 다른 사용자 표시면 DrawBOM 이 실제로 쓰는 기본 자리를 복사한다), `location.json` 자체는 가져오지 않는다. 가져오면 허브가 DrawBOM 의 그 폴더를 같이 쓰게 되어(같은 `settings.json` 에 두 프로그램이
//!   쓴다) "서로 영향을 주지 않는다"가 깨진다. 고른 폴더 옆에 허브 몫 폴더를 새로 만드는 길은 사내 공유 폴더에 허브가 쓰게 되어 택하지 않았다. 표식에 `location_json` 으로 적는다.
//!   설정 [저장 위치] 는 DrawBOM 의 자리를 허브 저장 위치로 고르지 못하게 막는다([`crate::migrate::location`]).
//! - 시연판(`portable.json`)은 `DrawBOM_data` → `ErgoHub_data`(같은 설치 폴더 안)만 복사하고 `%APPDATA%` 는 보지 않는다.
//! - 환경변수로 자리를 강제한 실행(`ERGOHUB_USER_DIR`, 시험)은 하지 않는다.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::location::{copy_default, norm};
use crate::{owner, paths, settings};

pub const MARKER_FILE: &str = "split_from_drawbom.json";
pub const KIND: &str = "ergohub-split";
/// 복사하는 동안의 임시 자리 — 새 자리 이름 뒤에 붙인다
pub const TMP_SUFFIX: &str = ".copying";

/// 복사하지 않는 것 — 키는 표식·설계도 5.3절 표와 같다(`위치` 는 자료 자리 맨 위 항목일 때만, 나머지는 어디서든)
pub const SKIP_TOP_DIRS: [(&str, &str); 3] = [
    ("backups", "설정 자동 백업(옛 DrawBOM 의 복구 지점 — 허브는 자기 것을 새로 만든다)"),
    ("feedback_outbox", "아직 못 보낸 개선 요청(옛 DrawBOM 이 다시 보낼 몫 — 두 번 보내지 않게)"),
    ("webview", "WebView 자료(시연판 — 캐시 성격, 허브가 새로 만든다)"),
];
pub const SKIP_TOP_FILES: [(&str, &str); 3] = [
    (paths::LOCATION_FILE, "저장 위치 지정 — 가져오면 허브가 DrawBOM 의 폴더를 같이 쓰게 된다"),
    ("float_bundle.json", "떠 있는 창 제어 상태(옛 DrawBOM 창의 켜짐·꺼짐 기록)"),
    (owner::OWNER_FILE, "저장 폴더 소유 표시(그 폴더에만 해당)"),
];

/// 어디서 어디로 복사하나
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub src: PathBuf,
    pub dst: PathBuf,
    /// 시연판(`DrawBOM_data` → `ErgoHub_data`)
    pub portable: bool,
    /// DrawBOM 의 `location.json` 에 적힌 폴더(없으면 None) — 못 써서 기본 자리로 물러났어도 적어 둔다
    pub location_json: Option<String>,
    /// 그 폴더를 실제로 복사 원본으로 삼았나(False 면 DrawBOM 기본 자리)
    pub location_used: bool,
    /// 그 폴더에 닿지 않아 기본 자리로 물러났나 — 거기 있는 것은 옛 사본이라 가져오지 않는다
    pub away: bool,
}

/// 이 실행에서 할 복사 계획. 강제 자리 환경변수가 있으면 None(시험). 만들지 않고 아무것도 쓰지 않는다.
pub fn plan() -> Option<Plan> {
    paths::env_user_dir().is_none().then(source_plan)
}

/// DrawBOM 이 지금 쓰는 자리 → 허브 기본 자리. 환경변수는 보지 않는다(가져오기 [`super::import`] 는 `dst` 만 바꿔 쓴다).
pub(super) fn source_plan() -> Plan {
    if let Some(dst) = paths::portable_root() {
        return Plan { src: paths::drawbom_portable_root(), dst, portable: true, location_json: None, location_used: false, away: false };
    }
    let (src, chosen, away) = paths::drawbom_effective_root();
    let location_used = norm(&src) != norm(&paths::drawbom_root());
    Plan { src, dst: paths::default_root(), portable: false, location_json: chosen, location_used, away }
}

/// 복사하지 않은 까닭
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Skip {
    /// 허브 자리에 이미 파일이 있다
    Already,
    /// DrawBOM 자료가 없다
    NoData,
    /// 환경변수가 자리를 정했다(볼트·시험)
    Elsewhere,
    /// 사용자가 DrawBOM 자료 없이 시작하기로 했다([`choose_empty`])
    Declined,
}

/// 복사 결과(표식 내용)
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub time: String,
    pub src: String,
    pub dst: String,
    pub files: usize,
    pub bytes: u64,
    /// 안 가져온 것 — 이유 키 → 파일 수
    pub skipped: BTreeMap<String, usize>,
    pub location_json: Option<String>,
    pub location_used: bool,
    pub portable: bool,
}

impl Report {
    fn to_json(&self) -> Value {
        json!({
            "kind": KIND, "format": 1, "time": self.time, "source": self.src, "target": self.dst,
            "source_is": if self.portable { "portable" } else if self.location_used { "location_json" } else { "default" },
            "files": self.files, "bytes": self.bytes, "skipped": self.skipped,
            "location_json": self.location_json, "location_used": self.location_used,
        })
    }

    /// 시작할 때 화면에 한 번 알릴 글(상태줄)
    pub fn notice_text(&self) -> String {
        let mut t = format!(
            "DrawBOM 에서 자료 {}개({})를 복사해 왔습니다 — 이제 ErgoHub 는 DrawBOM 과 따로 씁니다(DrawBOM 쪽은 건드리지 않았습니다).",
            self.files,
            size_text(self.bytes)
        );
        if let Some(loc) = self.location_json.as_ref().filter(|_| self.location_used) {
            t.push_str(&format!(" DrawBOM 이 저장 위치로 지정한 폴더({loc})의 자료를 새 기본 자리로 복사했고, 그 지정은 가져오지 않았습니다."));
        }
        t
    }
}

fn size_text(b: u64) -> String {
    if b < 1024 {
        format!("{b}바이트")
    } else if b < 1024 * 1024 {
        format!("{:.1}KB", b as f64 / 1024.0)
    } else {
        format!("{:.1}MB", b as f64 / 1048576.0)
    }
}

pub(super) struct Item {
    pub(super) rel: PathBuf,
}

/// `d` 아래 파일 수(이유 세기용 — 읽기 실패는 무시)
fn count_files(d: &Path) -> usize {
    let Ok(rd) = fs::read_dir(d) else { return 0 };
    rd.flatten().map(|e| match e.file_type() {
        Ok(t) if t.is_dir() => count_files(&e.path()),
        Ok(_) => 1,
        Err(_) => 0,
    }).sum()
}

/// 복사할 파일 목록과 안 가져올 것(이유 키 → 파일 수). 읽을 수 없는 폴더가 있으면 오류(반쪽으로 시작하지 않는다). 심볼릭 링크는 따라가지 않고 건너뛴다.
pub(super) fn scan(src: &Path) -> io::Result<(Vec<Item>, BTreeMap<String, usize>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<Item>, skipped: &mut BTreeMap<String, usize>) -> io::Result<()> {
        let top = dir == root;
        let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            let path = e.path();
            let ft = e.file_type()?;
            fn bump(m: &mut BTreeMap<String, usize>, key: &str, n: usize) {
                *m.entry(key.to_string()).or_insert(0) += n;
            }
            if ft.is_symlink() {
                bump(skipped, "symlink", 1);
            } else if ft.is_dir() {
                if top && SKIP_TOP_DIRS.iter().any(|(n, _)| *n == name) {
                    bump(skipped, &name, count_files(&path));
                } else {
                    walk(root, &path, out, skipped)?;
                }
            } else if top && SKIP_TOP_FILES.iter().any(|(n, _)| *n == name) {
                bump(skipped, &name, 1);
            } else if name.ends_with(".tmp") || name.ends_with(".lock") {
                bump(skipped, "tmp_lock", 1);
            } else if name.contains(".broken_") {
                bump(skipped, "broken", 1);
            } else {
                out.push(Item { rel: path.strip_prefix(root).unwrap_or(&path).to_path_buf() });
            }
        }
        Ok(())
    }
    let (mut out, mut skipped) = (vec![], BTreeMap::new());
    walk(src, src, &mut out, &mut skipped)?;
    Ok((out, skipped))
}

/// 자료 자리 옆 임시 자리 — 이름 뒤에 `suffix`
pub(super) fn tmp_of(dst: &Path, suffix: &str) -> PathBuf {
    let mut n = dst.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    n.push(suffix);
    dst.with_file_name(n)
}

/// 두 자리가 같거나 한쪽이 다른 쪽 안인가
pub(super) fn overlaps(a: &Path, b: &Path) -> bool {
    let (a, b) = (norm(a), norm(b));
    let sep = std::path::MAIN_SEPARATOR;
    a == b || a.starts_with(&format!("{b}{sep}")) || b.starts_with(&format!("{a}{sep}"))
}

/// 새 자리가 "없음"으로 볼 수 있나 — 없거나, 파일 없이 빈 폴더만 있다(링크는 파일로 본다)
fn dst_is_free(dst: &Path) -> bool {
    fn no_files(d: &Path) -> io::Result<bool> {
        for e in fs::read_dir(d)? {
            let e = e?;
            if !e.file_type()?.is_dir() || !no_files(&e.path())? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    // 파일이거나 못 읽으면 건드리지 않는다
    no_files(dst).unwrap_or_else(|e| e.kind() == io::ErrorKind::NotFound)
}

/// 빈 폴더만 아래부터 지운다 — 파일이 든 폴더는 `remove_dir` 가 지우지 못해 오류로 끝난다
fn remove_empty_dirs(d: &Path) -> io::Result<()> {
    for e in fs::read_dir(d)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            remove_empty_dirs(&e.path())?;
        }
    }
    fs::remove_dir(d)
}

/// [DrawBOM 자료 없이 시작] 을 고른 허브 자리를 적는 파일(`%LOCALAPPDATA%\ErgoHub` — 이 PC 에만)
fn empty_file() -> PathBuf {
    paths::local_root().join("start_without_drawbom.json")
}

/// 다음에 켤 때부터 첫 복사를 하지 않고 빈 자리로 시작한다
pub fn choose_empty() -> Result<(), String> {
    let text = settings::dumps(&json!({"root": source_plan().dst.to_string_lossy(), "time": now_text()})) + "\n";
    settings::atomic_write_text(&empty_file(), &text).map_err(|e| format!("고른 것을 적지 못했습니다({e})"))
}

fn is_empty_chosen(dst: &Path) -> bool {
    let v = fs::read_to_string(empty_file()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
    v["root"].as_str().is_some_and(|r| norm(Path::new(r)) == norm(dst))
}

/// `dst` 에 DrawBOM 자료를 합쳤다 — 이제 자료 없이 시작한 자리가 아니다
pub(super) fn forget_empty(dst: &Path) {
    if is_empty_chosen(dst) {
        let _ = fs::remove_file(empty_file());
    }
}

pub fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 이 실행에서 복사가 필요하면 하고 결과를 돌려준다. 필요 없으면 `Ok(Err(까닭))`. 실패는 한국어 글(`Err`) — 새 자리는 생기지 않는다.
pub fn run_if_needed() -> Result<Result<Report, Skip>, String> {
    let Some(p) = plan() else { return Ok(Err(Skip::Elsewhere)) };
    let r = if is_empty_chosen(&p.dst) { Ok(Err(Skip::Declined)) } else { run_plan(&p) };
    paths::reset_location_cache(); // 새 자리가 생겼으니 다음 `user_root` 가 다시 정한다
    r
}

pub fn run_plan(p: &Plan) -> Result<Result<Report, Skip>, String> {
    run_plan_with(p, &copy_default)
}

fn fail(p: &Plan, why: impl std::fmt::Display) -> String {
    format!(
        "ErgoHub 를 처음 켜는 중 DrawBOM 자료({})를 복사하지 못했습니다 — {why}\n\nDrawBOM 의 자료는 그대로 있습니다. DrawBOM 이 파일을 쓰는 중이면 잠시 뒤에, 폴더에 접근할 수 없으면 접근을 고친 뒤에 \
         ErgoHub 를 다시 켜세요(처음부터 다시 복사합니다). 빈 자리로 시작하지 않으려고 이번에는 시작하지 않습니다.\n\n\
         DrawBOM 자료가 없어도 되면 허브 탭의 [DrawBOM 자료 없이 시작] 을 누르세요(나중에 설정의 [DrawBOM 자료 가져오기] 로 합칠 수 있습니다).",
        p.src.display()
    )
}

/// `copier` 로 복사 한 개를 바꿔 끼운다(실패 시험용)
pub fn run_plan_with(p: &Plan, copier: &dyn Fn(&Path, &Path) -> io::Result<()>) -> Result<Result<Report, Skip>, String> {
    if !dst_is_free(&p.dst) {
        return Ok(Err(Skip::Already)); // 새 자리에 파일이 있으면 건드리지 않는다
    }
    if let Some(loc) = p.location_json.as_ref().filter(|_| p.away) {
        let chosen = Plan { src: loc.into(), ..p.clone() };
        return Err(fail(&chosen, "DrawBOM 이 저장 위치로 정한 이 폴더에 닿지 않습니다. 더 쓰지 않는 폴더면 DrawBOM 설정에서 저장 위치를 바꾸세요."));
    }
    if !p.src.is_dir() {
        return Ok(Err(Skip::NoData)); // 옛 자리가 없다 — 빈 새 자리로 시작하는 것이 맞다
    }
    if overlaps(&p.src, &p.dst) {
        return Err(fail(p, "옛 자리와 새 자리가 같거나 서로 안에 들어 있습니다"));
    }
    let (items, skipped) = scan(&p.src).map_err(|e| fail(p, format!("옛 자리를 읽을 수 없습니다({e})")))?;
    if items.is_empty() {
        return Ok(Err(Skip::NoData)); // 가져올 자료가 없다
    }
    let tmp = tmp_of(&p.dst, TMP_SUFFIX);
    if let Some(parent) = tmp.parent() {
        fs::create_dir_all(parent).map_err(|e| fail(p, format!("새 자리의 부모 폴더를 만들 수 없습니다({e})")))?;
    }
    // shortcut: 임시 자리는 고정 이름이라 두 번째 실행이 앞 실행의 복사를 지울 수 있다(앞 실행은 실패 글을 보고 다시 켠다). 한 PC 에서 허브를 동시에 두 번 처음 켜는 일은 드물다 — 자료 손상은 없다(원본은 읽기만).
    if tmp.exists() {
        fs::remove_dir_all(&tmp).map_err(|e| fail(p, format!("지난번 복사 흔적({})을 치울 수 없습니다({e})", tmp.display())))?;
    }
    let res = copy_into(p, &tmp, &items, copier).and_then(|(files, bytes)| {
        write_look(&tmp).map_err(|e| format!("설정에 DrawBOM 색을 적을 수 없습니다({e})"))?;
        let rep = Report {
            time: now_text(), src: p.src.display().to_string(), dst: p.dst.display().to_string(), files, bytes, skipped,
            location_json: p.location_json.clone(), location_used: p.location_used, portable: p.portable,
        };
        let text = settings::dumps(&rep.to_json()) + "\n";
        fs::write(tmp.join(MARKER_FILE), text).map_err(|e| format!("표식을 남길 수 없습니다({e})"))?;
        Ok(rep)
    });
    let rep = match res {
        Ok(r) => r,
        Err(why) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(fail(p, why));
        }
    };
    // 커밋 — 새 자리에 빈 폴더만 있으면 치우고 이름을 한 번에 바꾼다
    let commit = (|| -> io::Result<()> {
        if p.dst.is_dir() {
            remove_empty_dirs(&p.dst)?;
        }
        fs::rename(&tmp, &p.dst)
    })();
    if let Err(e) = commit {
        let _ = fs::remove_dir_all(&tmp);
        // 그 사이 다른 실행이 먼저 끝냈으면 그 자료를 쓴다
        if !dst_is_free(&p.dst) {
            return Ok(Err(Skip::Already));
        }
        return Err(fail(p, format!("새 자리를 확정하지 못했습니다({e})")));
    }
    Ok(Ok(rep))
}

/// 복사본 설정에 `ui.look` 하나만 더한다(없는 설정은 그 칸만 — 나머지는 읽을 때 기본값이 채운다). 깨졌거나 더 새 형식인 설정은 허브가 고쳐 쓰지 않는 파일이라 그대로 둔다.
/// `settings::modify` 를 안 쓰는 까닭: 기본값을 모두 채워 적고 `.prev`·`.lock` 을 남긴다.
fn write_look(root: &Path) -> io::Result<()> {
    let p = root.join(settings::SETTINGS_FILE);
    let data = match settings::read_settings(&p)? {
        (None, ..) => json!({}),
        (_, Some(d), _) if settings::newer_warning(&d).is_empty() => d,
        _ => return Ok(()),
    };
    settings::atomic_write_text(&p, &(settings::dumps(&settings::deep_merge(&data, &json!({"ui": {"look": "drawbom"}}))) + "\n"))
}

/// `items` 를 `tmp` 로 복사하고 검증한다(수·크기). 돌려주는 값 = (파일 수, 바이트 합)
pub(super) fn copy_into(p: &Plan, tmp: &Path, items: &[Item], copier: &dyn Fn(&Path, &Path) -> io::Result<()>) -> Result<(usize, u64), String> {
    fs::create_dir(tmp).map_err(|e| format!("임시 자리를 만들 수 없습니다({e})"))?;
    let mut sizes: Vec<(PathBuf, u64)> = vec![];
    for it in items {
        let (from, to) = (p.src.join(&it.rel), tmp.join(&it.rel));
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("폴더를 만들 수 없습니다({}: {e})", it.rel.display()))?;
        }
        copier(&from, &to).map_err(|e| format!("파일을 복사할 수 없습니다({}: {e})", it.rel.display()))?;
        let (got, now) = (
            fs::metadata(&to).map_err(|e| format!("복사본을 읽을 수 없습니다({}: {e})", it.rel.display()))?.len(),
            fs::metadata(&from).map_err(|e| format!("원본을 읽을 수 없습니다({}: {e})", it.rel.display()))?.len(),
        );
        if got != now {
            return Err(format!("복사 검증 실패 — 크기가 다릅니다({}: 원본 {now} / 복사본 {got}). 복사하는 동안 파일이 바뀌었을 수 있습니다", it.rel.display()));
        }
        sizes.push((to, got));
    }
    // 끝 검증 — 복사본이 다 있고 크기가 같고, 표식 말고 더 있는 것이 없다
    for (to, size) in &sizes {
        if !matches!(fs::metadata(to), Ok(m) if m.len() == *size) {
            return Err(format!("복사 검증 실패 — 복사본이 사라졌거나 바뀌었습니다({})", to.display()));
        }
    }
    let on_disk = count_files(tmp);
    if on_disk != items.len() {
        return Err(format!("복사 검증 실패 — 파일 수가 다릅니다(원본 {} / 복사본 {on_disk})", items.len()));
    }
    Ok((items.len(), sizes.iter().map(|s| s.1).sum()))
}

/// 허브가 쓰는 자리의 표식(없으면 None)
pub fn read_marker() -> Option<Value> {
    let root = paths::user_root().ok()?;
    let text = fs::read_to_string(root.join(MARKER_FILE)).ok()?;
    serde_json::from_str::<Value>(&text).ok().filter(|v| v.get("kind").and_then(Value::as_str) == Some(KIND))
}

/// 허브가 DrawBOM 자리로 알아야 하는 폴더들 — [저장 위치] 가 이 폴더를 고르지 못하게 막는 데 쓴다(DrawBOM 기본 자리 + 표식에 적힌 원본·지정 폴더).
pub fn drawbom_folders() -> Vec<PathBuf> {
    let mut v = vec![paths::drawbom_root(), paths::drawbom_portable_root()];
    if let Some(m) = read_marker() {
        for k in ["source", "location_json"] {
            if let Some(s) = m.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                v.push(PathBuf::from(s));
            }
        }
    }
    v
}

/// 이 폴더가 DrawBOM 이 쓰는(쓰던) 자리이거나 그 안인가
pub fn is_drawbom_folder(p: &Path) -> bool {
    let a = norm(p);
    let sep = std::path::MAIN_SEPARATOR;
    drawbom_folders().iter().any(|d| {
        let b = norm(d);
        a == b || a.starts_with(&format!("{b}{sep}"))
    })
}

#[cfg(test)]
pub(super) mod tests;
