//! 한 볼트(R0739, 사용자 2026-12-10) — 디자이너가 만드는 자료를 노트 볼트 하나(사용자가 고른 PC 폴더)에 모은다.
//! 껍데기가 '현재 볼트'를 쥐고(설정 파일 `settings.json` 의 `vault_dir`) 시작할 때 각 탭에 내려 준다. 폴더 모양:
//!   `<볼트>/패드/`            패드 문서(`.odpad`·`.odboard`·`.mdproj`·`*.assets/`) — 노트 나무에 보이는 보통 폴더. `ergo://pad/` 링크의 기준 폴더도 이것이다(`links::PadFolder` 의 볼트 기본값)
//!   `<볼트>/.ergo/hub/`       허브 자료 폴더(`ERGOHUB_USER_DIR`) — 노트가 색인·검색·동기화·나무에서 `.ergo` 를 모두 뺀다
//!   `<볼트>/.ergo/pad/`       패드 앱 자료(표 라이브러리 `library/`·서식 `templates/`·내 선정기 `mysel/`·교재 진도 `books_state.json`, `ergo_pad_plugin::Options::vault_pad`)
//!   `<볼트>/.ergo/migrated.json`  옛 자리에서 복사한 기록(영역마다 한 번만)
//! 기기에만 있는 것은 볼트에 넣지 않는다: 패드 팩·믿는 키·저널·디자이너 설정·업데이트 상태·테마.
//! - **복사는 첫 실행의 시작에서만**: 두 번째 실행(단일 실행 처리기가 넘기고 끝나는 프로세스)이 옛 자리를 복사하지 않게 `prepare` 는 정하기만 하고 복사·환경변수는 [`plugin`] 의 setup 이 한다.
//! - **적용은 다음에 켤 때**: 허브는 처음 정한 자리를 끝까지 쓰고(편집 중 자리가 바뀌면 저장이 갈라진다) 패드도 시작 때 자료 폴더를 정한다. 그래서 볼트를 고르면 '대기'가 되고
//!   다음에 켤 때 `prepare` 가 플러그인이 뜨기 전에 복사와 자리 지정을 한다(고른 뒤 고친 것이 사라지지 않는다).
//! - **옛 자리는 지우지 않고 복사만**: 영역(허브·패드 자료·패드 문서)마다 한 번, 이미 볼트에 있는 파일은 덮지 않는다. 허브는 임시 폴더(`hub.copying`)에 다 복사한 뒤 이름을 바꿔 들이므로 도중에 끊겨도 반쪽이 안 남는다.
//!   볼트가 없으면(처음) 옛 자리를 그대로 쓴다. 자료가 사라져 보이는 일이 없게.
//! - 시험 인자 `--hub-data` 는 허브를, `--pad-data` 는 패드 자료를 볼트로 옮기지 않는다(진짜 자료·시험 자료 분리). `--vault-dir <폴더>` 는 저장값보다 앞선 시험용 볼트(저장·바꾸기 거절).
//! - 노트가 연 PC 폴더 볼트를 `vault_report` 로 알리면 볼트가 아직 없을 때 그 폴더가 볼트가 된다(노트의 마지막 볼트를 그대로 올린다 — 동기화 등록이 따라온다). 다르면 설정 탭이 바꾸자고 권한다.
//!   허브 자료를 준비하지 못한 실행(DrawBOM 첫 복사 실패 등)에서는 정하지 않고 미룬다([`takes_note_folder`]).
//! - OneDrive·네트워크 폴더는 막지 않고 경고만 한다.
use crate::vault_record::{record_path, unix_now, write_record, RECORD_LOCK};
pub use crate::vault_record::{read_record, record_import, record_put, same_path, try_read_record, ERGO_DIR, FROM_SYNC};
#[cfg(test)]
use crate::vault_record::RECORD;
use crate::{links, pad_folder, update, vault_auto, vault_settings};
use serde_json::{json, Map, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::FsExt;

/// 설정 파일의 칸 이름
pub const KEY: &str = "vault_dir";
/// 볼트 안 패드 문서 폴더
pub const PAD_DOCS: &str = "패드";
/// 설정 파일의 칸: 새 판 첫 실행에서 한 볼트를 정하는 일을 이미 보았다 — assigned(노트가 쓰던 폴더 하나를 묻지 않고 정함)·had-vault(이미 볼트가 있었음)·no-candidate(후보 없음). 있으면 다시 자동으로 정하지 않는다(사용자가 지운 볼트가 되살아나지 않게)
pub const AUTO_KEY: &str = "vault_auto";
const PAD_IDENTIFIER: &str = "app.odyssey.pad";

// ---- 순수 부분(파일 복사·기록) — tauri 없이 시험한다 --------------------------------------------------------------------

/// 옛 자리 — 허브(`location.json` 이 가리키는 닿는 폴더 또는 기본), 패드 앱 자료(roaming 은 교재 진도, local 은 표·서식·선정기), 패드 문서 폴더(옛 설정값)
#[derive(Clone, Debug, Default)]
pub struct Roots {
    pub hub: PathBuf,
    pub pad_roaming: PathBuf,
    pub pad_local: PathBuf,
    pub pad_docs: Option<PathBuf>,
    /// 껍데기 자기 자료 폴더(`update::state_dir()`) — 디자이너 설정 중 볼트로 가는 열어 둔 탭(`shell-state.json` 의 `tabs`)의 옛 자리(R0743). `settings.json`(`update_on_start` 등)은 이 PC 에 남는다
    pub state_dir: PathBuf,
    /// 색 파일(테마·대표색)의 옛 자리 — `ergo_common::app_colors::default_path()`(볼트로 걸기 전 값)
    pub colors: Option<PathBuf>,
}

/// 어느 영역을 옮길지(시험 인자로 막힌 것은 뺀다)
#[derive(Clone, Copy, Debug)]
pub struct Which {
    pub hub: bool,
    pub pad: bool,
    /// 디자이너 설정(R0743) — 시험이 진짜 설정 파일을 건드리면 안 되는 때는 false
    pub designer: bool,
    /// 색 파일(테마·대표색) — `ERGO_COLORS_DIR` 를 사용자가 이미 정했거나 시험이 막으면 false
    pub colors: bool,
}

/// 이번 실행에서 한 영역의 결과 — `status`: copied(새로 복사) · skipped-exists(볼트에 이미 있어 건너뜀) · failed(못 했음, 기록 안 하고 다음에 다시)
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub name: &'static str,
    pub status: &'static str,
    pub from: String,
    pub files: u64,
    pub error: Option<String>,
}

/// 허브 자료 폴더에서 옮기지 않는 것 — 자리 지정 파일·소유 표시·잠금·임시·웹뷰 캐시·보낼 의견함(기기 것)·떠 있는 도구 묶음
fn hub_skip(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let top = rel.components().next().and_then(|c| c.as_os_str().to_str()).unwrap_or("");
    matches!(top, "webview" | "feedback_outbox")
        || matches!(name, "location.json" | ".drawbom_owner.json" | "float_bundle.json")
        || name.ends_with(".lock")
        || name.ends_with(".tmp")
}

fn is_empty_dir(p: &Path) -> bool {
    fs::read_dir(p).map(|mut d| d.next().is_none()).unwrap_or(false)
}

/// 파일 하나를 덮지 않고 복사한다(이미 있으면 건너뜀). 복사했으면 true
fn copy_file_new(src: &Path, dst: &Path) -> io::Result<bool> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = match fs::OpenOptions::new().write(true).create_new(true).open(dst) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    let mut input = fs::File::open(src)?;
    if let Err(e) = io::copy(&mut input, &mut out) {
        drop(out);
        let _ = fs::remove_file(dst); // 반쯤 쓴 파일을 남기지 않는다(우리가 방금 만든 것)
        return Err(e);
    }
    Ok(true)
}

/// 폴더 안을 덮지 않고 통째로 복사한다 — 바로가기(심볼릭 링크)는 따라가지 않고 건너뛴다. `skip` 은 뿌리 기준 상대 경로를 받는다. 복사한 파일 수.
fn copy_tree(src: &Path, dst: &Path, skip: &dyn Fn(&Path) -> bool) -> io::Result<u64> {
    fn walk(root: &Path, dir: &Path, dst: &Path, skip: &dyn Fn(&Path) -> bool, n: &mut u64) -> io::Result<()> {
        for ent in fs::read_dir(dir)? {
            let ent = ent?;
            let ft = ent.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            let path = ent.path();
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if skip(&rel) {
                continue;
            }
            if ft.is_dir() {
                fs::create_dir_all(dst.join(&rel))?;
                walk(root, &path, dst, skip, n)?;
            } else if ft.is_file() && copy_file_new(&path, &dst.join(&rel))? {
                *n += 1;
            }
        }
        Ok(())
    }
    let mut n = 0;
    fs::create_dir_all(dst)?;
    walk(src, src, dst, skip, &mut n)?;
    Ok(n)
}

/// `dst` 가 없거나 빈 폴더일 때만, 임시 폴더(`<이름>.copying`)에 다 복사한 뒤 이름을 바꿔 들인다. Ok(None) = dst 에 이미 있어 건너뜀
fn copy_dir_staged(src: &Path, dst: &Path, skip: &dyn Fn(&Path) -> bool) -> io::Result<Option<u64>> {
    if dst.exists() && !is_empty_dir(dst) {
        return Ok(None);
    }
    let name = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stage = dst.with_file_name(format!("{name}.copying"));
    if stage.exists() {
        fs::remove_dir_all(&stage)?; // 앞 실행이 끊겨 남긴 우리 임시 폴더
    }
    let n = match copy_tree(src, &stage, skip) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(e);
        }
    };
    if dst.exists() {
        fs::remove_dir(dst)?; // 빈 폴더
    }
    fs::rename(&stage, dst)?;
    Ok(Some(n))
}

/// 패드 문서만 가려 복사한다 — `.odpad`·`.odboard`·`.mdproj` 와 `*.assets` 폴더 안 파일. 숨김 폴더·볼트 자기 자신은 건너뛴다. (찾은 파일 수, 복사한 파일 수)
fn copy_pad_docs(src: &Path, dst: &Path, vault: &Path) -> io::Result<(u64, u64)> {
    fn walk(dir: &Path, rel: &Path, in_assets: bool, dst: &Path, vault: &Path, depth: u32, c: &mut (u64, u64)) -> io::Result<()> {
        if depth > 12 {
            return Ok(());
        }
        for ent in fs::read_dir(dir)? {
            let ent = ent?;
            let ft = ent.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            let name = ent.file_name().to_string_lossy().into_owned();
            let path = ent.path();
            let rel_here = rel.join(&name);
            if ft.is_dir() {
                if name.starts_with('.') || path == vault {
                    continue;
                }
                walk(&path, &rel_here, in_assets || name.ends_with(".assets"), dst, vault, depth + 1, c)?;
            } else if ft.is_file() {
                let ext = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                if in_assets || matches!(ext.as_str(), "odpad" | "odboard" | "mdproj") {
                    c.0 += 1;
                    if copy_file_new(&path, &dst.join(&rel_here))? {
                        c.1 += 1;
                    }
                }
            }
        }
        Ok(())
    }
    let mut c = (0, 0);
    walk(src, Path::new(""), false, dst, vault, 0, &mut c)?;
    Ok(c)
}

fn area(name: &'static str, from: &Path, status: &'static str, files: u64) -> Area {
    Area { name, status, from: from.to_string_lossy().into_owned(), files, error: None }
}

fn failed(name: &'static str, from: &Path, e: impl std::fmt::Display) -> Area {
    Area { error: Some(e.to_string()), ..area(name, from, "failed", 0) }
}

/// 옛 자리 자료를 볼트로 한 번 복사한다. 기록에 있는 영역은 다시 하지 않고, 옛 자리에 자료가 없으면 아무 기록도 남기지 않는다(다음에 다시 본다). 이번 실행에서 한 일만 돌려준다.
pub fn migrate(vault: &Path, roots: &Roots, which: Which) -> Vec<Area> {
    // 볼트 폴더 자체가 없으면 아무것도 만들지 않는다(루트가 있을 때만 `.ergo` 를 만든다 — 기록·설정 파일이 기대는 폴더)
    if !vault.is_dir() || (!vault.join(ERGO_DIR).is_dir() && fs::create_dir(vault.join(ERGO_DIR)).is_err()) {
        return Vec::new();
    }
    // 기록을 못 읽거나 깨졌으면 이번 실행은 아무것도 옮기지도 적지도 않는다 — 기록을 한 줄로 덮어 잃지 않게(3회차 2번)
    let mut rec = match try_read_record(vault) {
        Ok(r) => r,
        Err(e) => return vec![failed("migrated.json", &record_path(vault), e)],
    };
    let mut done = Vec::new();
    let mut run = |name: &'static str, f: &mut dyn FnMut() -> Option<Area>| {
        if rec.contains_key(name) {
            return;
        }
        if let Some(a) = f() {
            if a.status != "failed" {
                rec.insert(name.into(), json!({ "status": a.status, "at": unix_now(), "from": a.from, "files": a.files }));
            }
            done.push(a);
        }
    };
    let ergo = vault.join(ERGO_DIR);
    if which.hub {
        run("hub", &mut || {
            let src = &roots.hub;
            if !src.is_dir() || is_empty_dir(src) || same_path(src, &ergo.join("hub")) {
                return None;
            }
            Some(match copy_dir_staged(src, &ergo.join("hub"), &hub_skip) {
                Ok(Some(n)) => area("hub", src, "copied", n),
                Ok(None) => area("hub", src, "skipped-exists", 0),
                Err(e) => failed("hub", src, e),
            })
        });
    }
    if which.designer {
        run("settings-designer", &mut || {
            Some(match vault_settings::migrate_designer(&roots.state_dir, vault) {
                Ok(None) => return None,
                Ok(Some((_, false))) => area("settings-designer", &roots.state_dir, "skipped-exists", 0),
                Ok(Some((n, true))) => area("settings-designer", &roots.state_dir, "copied", n),
                Err(e) => failed("settings-designer", &roots.state_dir, e),
            })
        });
    }
    if which.colors {
        run("settings-colors", &mut || {
            let src = roots.colors.as_ref().filter(|p| p.is_file())?;
            let dst = vault_settings::dir_of(vault).join(ergo_common::app_colors::FILE_NAME);
            if same_path(src, &dst) {
                return None;
            }
            Some(match copy_file_new(src, &dst) {
                Ok(true) => area("settings-colors", src, "copied", 1),
                Ok(false) => area("settings-colors", src, "skipped-exists", 0),
                Err(e) => failed("settings-colors", src, e),
            })
        });
    }
    if which.pad {
        run("pad-data", &mut || {
            let dst = ergo.join("pad");
            let mut seen = false;
            let mut copied = 0;
            for name in ["library", "templates", "mysel"] {
                let src = roots.pad_local.join(name);
                if !src.is_dir() || is_empty_dir(&src) {
                    continue;
                }
                seen = true;
                match copy_dir_staged(&src, &dst.join(name), &|_| false) {
                    Ok(Some(n)) => copied += n,
                    Ok(None) => {}
                    Err(e) => return Some(failed("pad-data", &src, e)),
                }
            }
            let state = roots.pad_roaming.join("books_state.json");
            if state.is_file() {
                seen = true;
                match copy_file_new(&state, &dst.join("books_state.json")) {
                    Ok(true) => copied += 1,
                    Ok(false) => {}
                    Err(e) => return Some(failed("pad-data", &state, e)),
                }
            }
            seen.then(|| area("pad-data", &roots.pad_local, if copied > 0 { "copied" } else { "skipped-exists" }, copied))
        });
        run("pad-docs", &mut || {
            let src = roots.pad_docs.as_ref().filter(|p| p.is_dir() && !same_path(p, &vault.join(PAD_DOCS)))?;
            Some(match copy_pad_docs(src, &vault.join(PAD_DOCS), vault) {
                Ok((0, _)) => return None,
                Ok((_, 0)) => area("pad-docs", src, "skipped-exists", 0),
                Ok((_, n)) => area("pad-docs", src, "copied", n),
                Err(e) => failed("pad-docs", src, e),
            })
        });
    }
    if !done.iter().all(|a| a.status == "failed") {
        // 다시 읽어 합친다 — 그 사이 다른 길(`record_put`)이 더한 줄을 지우지 않게. 못 써도 자료는 복사돼 있다 — 다음에 다시 보며 덮지 않고 건너뛴다
        let _one = RECORD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(mut now) = try_read_record(vault) {
            for (k, v) in rec {
                now.entry(k).or_insert(v);
            }
            let _ = write_record(vault, &now);
        }
    }
    done
}

/// OneDrive 안이거나 네트워크 폴더면 경고 글(막지는 않는다)
pub fn location_warning(p: &Path) -> Option<String> {
    let s = p.to_string_lossy();
    if s.starts_with("\\\\") || s.starts_with("//") {
        return Some("네트워크 폴더예요 — 연결이 끊기면 패드·허브가 느려지거나 멈출 수 있어요. 막지는 않아요.".into());
    }
    s.to_lowercase().contains("onedrive").then(|| "OneDrive 폴더예요 — 동기화가 파일을 잠그거나 충돌 사본을 만들 수 있어요. 막지는 않아요.".into())
}

/// 옛 자리를 실제로 읽어 온다 — 허브는 허브 자신의 규칙(`location.json`·닿는지)으로, 패드는 패드 플러그인과 같은 규칙으로(`<사용자 자료 폴더>/app.odyssey.pad`)
pub fn old_roots(pad_docs: Option<PathBuf>) -> Roots {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = || env("HOME").unwrap_or_default();
    let (roaming, local) = if cfg!(windows) {
        (env("APPDATA").unwrap_or_default(), env("LOCALAPPDATA").unwrap_or_default())
    } else {
        let d = env("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local").join("share"));
        (d.clone(), d)
    };
    Roots { hub: drawbom_core::paths::previous_user_root(), pad_roaming: roaming.join(PAD_IDENTIFIER), pad_local: local.join(PAD_IDENTIFIER), pad_docs, state_dir: update::state_dir(), colors: ergo_common::app_colors::default_path() }
}

fn migration_notice(areas: &[Area], vault_name: &str) -> Option<String> {
    let label = |n: &str| match n {
        "hub" => "허브",
        "pad-data" => "패드 자료",
        "settings-designer" => "디자이너 설정",
        "settings-colors" => "테마·색",
        "settings-note" => "노트 설정",
        "settings-pad" => "패드 설정",
        _ => "패드 문서",
    };
    let parts: Vec<String> = areas.iter().filter(|a| a.status == "copied" && a.files > 0).map(|a| format!("{} {}개", label(a.name), a.files)).collect();
    (!parts.is_empty()).then(|| format!("디자이너 설정을 볼트({vault_name})로 모았어요({}) — 옛 자리는 지우지 않고 복사만 했어요.", parts.join("·")))
}

// ---- 껍데기 상태·명령 -------------------------------------------------------------------------------------------------

/// 시작 때 정해지는 것(`prepare`) — 패드 플러그인 옵션과 `PadFolder` 기본값에 쓴다
pub struct Prepared {
    pub vault: Vault,
    pub pad_vault: Option<PathBuf>,
    pub pad_docs: Option<PathBuf>,
}

pub struct Args {
    /// 시험 인자 `--vault-dir`
    pub forced: Option<PathBuf>,
    /// `--hub-data` 가 있다(허브 자료는 시험 폴더)
    pub hub_isolated: bool,
    /// `--pad-data` 가 있다(패드 자료는 시험 폴더)
    pub pad_isolated: bool,
}

/// 쓰는 중인 볼트(시작 때 정해져 실행 중 안 바뀜)와 설정에 적힌 볼트(바꾸면 다음에 켤 때 적용)
pub struct Vault {
    active: Option<PathBuf>,
    forced: bool,
    missing: bool,
    /// 허브·패드 자료를 볼트로 옮기고 쓸지(시험 인자·환경변수가 막으면 false)
    hub_on: bool,
    pad_on: bool,
    /// 설정 파일의 옛 패드 폴더 칸 — 패드 문서를 볼트 `패드/` 로 복사하는 원본
    old_pad_docs: Option<PathBuf>,
    /// 새 판 첫 실행에서 묻지 않고 정한 볼트(노트가 쓰던 PC 폴더가 하나뿐일 때, R0743) — 이 실행이 `apply` 에서 설정에 적는다
    auto: Option<PathBuf>,
    /// 설정 파일에 `vault_auto` 칸이 아직 없다 — `apply` 가 한 번 적는다(시험 인자가 볼트를 못박았거나 설정 파일을 못 쓰는 실행은 false)
    auto_flag_needed: bool,
    saved: Mutex<Option<PathBuf>>,
    note: Mutex<Option<(PathBuf, String)>>,
    /// 알림(토스트)으로 보일 글 — 이 실행에서 복사한 영역에서 노트가 이 볼트를 알릴 때(`vault_report`) 한 번 만든다
    notice_due: AtomicBool,
    /// 노트·패드 설정을 볼트에 못 썼을 때의 첫 오류(설정 탭에 한 번 알린다)
    settings_error: Mutex<Option<String>>,
    /// 색 파일을 볼트로 거는가(R0743) — 볼트가 있고 사용자가 `ERGO_COLORS_DIR` 를 이미 정하지 않았을 때
    colors_on: bool,
    areas: Mutex<Vec<Area>>,
    probing: AtomicBool,
}

/// 설정 저장과 메모리 반영을 한 덩어리로
static COMMIT: Mutex<()> = Mutex::new(());

fn saved_of(settings: &Map<String, Value>) -> Option<PathBuf> {
    settings.get(KEY).and_then(Value::as_str).filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// 새 판 첫 실행인가 — `vault_auto` 칸도 `vault_dir` 칸도 없을 때만 묻지 않고 정할 수 있다. `vault_dir` 칸이 있으면(값이 비었거나 null 이어도) 1단계 판에서 볼트를 고르거나
/// 해제해 본 사용자이므로 다시 정하지 않는다(R0743 결함 찾기 1회차 7번)
pub fn auto_allowed(settings: &Map<String, Value>) -> bool {
    !settings.contains_key(AUTO_KEY) && !settings.contains_key(KEY)
}

/// 시작 인자와 설정 파일로 볼트를 **정하기만** 한다 — 파일·환경변수를 건드리지 않는다. 두 번째 실행(단일 실행 처리기가 첫 창으로 넘기고 끝나는 프로세스)도 `main` 에서 이 길을 지나므로
/// 복사·폴더 만들기·환경변수는 여기가 아니라 [`plugin`] 의 setup(단일 실행 플러그인 다음 = 첫 실행만 닿는 자리)이 한다. 안 그러면 떠 있는 첫 실행이 옛 자리를 쓰는 동안 두 번째 실행이 옛 자리를 복사해 버린다.
pub fn prepare(args: Args) -> Prepared {
    let settings = if pad_folder::file_ok() { update::read_settings() } else { Map::new() };
    let saved = saved_of(&settings);
    // 새 판 첫 실행(`vault_auto` 칸 없음): 볼트가 없고 노트가 쓰던 PC 폴더가 하나뿐이면 묻지 않고 그 폴더로 정한다(R0743). 후보를 못 정하면 지금처럼 노트가 연 폴더가 '대기 중 볼트'가 된다
    let first_look = pad_folder::file_ok() && args.forced.is_none() && auto_allowed(&settings);
    let auto = if first_look && saved.is_none() { vault_auto::candidate() } else { None };
    let wanted = args.forced.clone().or_else(|| saved.clone()).or_else(|| auto.clone());
    let active = wanted.clone().filter(|p| p.is_absolute() && p.is_dir());
    let missing = wanted.is_some() && active.is_none();
    let active_some = active.is_some();
    let hub_on = active.is_some() && !args.hub_isolated && std::env::var_os(drawbom_core::paths::ENV_USER_DIR).is_none_or(|x| x.is_empty());
    let pad_on = active.is_some() && !args.pad_isolated;
    let pad_vault = active.as_ref().filter(|_| pad_on).map(|v| v.join(ERGO_DIR).join("pad"));
    let pad_docs = active.as_ref().map(|v| v.join(PAD_DOCS));
    let vault = Vault {
        active,
        forced: args.forced.is_some(),
        missing,
        hub_on,
        pad_on,
        old_pad_docs: pad_folder::saved_of(&settings),
        auto_flag_needed: first_look,
        auto: auto.clone(),
        saved: Mutex::new(saved.or(auto)),
        note: Mutex::new(None),
        notice_due: AtomicBool::new(false),
        settings_error: Mutex::new(None),
        colors_on: active_some && std::env::var_os(ergo_common::app_colors::DIR_ENV).is_none_or(|x| x.is_empty()),
        areas: Mutex::new(Vec::new()),
        probing: AtomicBool::new(false),
    };
    Prepared { vault, pad_vault, pad_docs }
}

/// 첫 실행의 시작에 한 번 — 볼트 안 폴더를 만들고, 옛 자리 자료를 복사하고, 허브가 처음 자리를 정하기 전에 `ERGOHUB_USER_DIR` 을 건다.
/// 단일 실행 플러그인 바로 다음, 허브·패드 플러그인 앞에 등록한다(플러그인 setup 은 등록 순서로 돈다).
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("ergo-vault").setup(|app, _| { apply(app); Ok(()) }).build()
}

/// 이 PC 의 옛 색 파일 자리(볼트로 환경 값을 걸기 전 `default_path()`) — 볼트를 해제하거나 바꿀 때 볼트 색 파일을 한 번 써 두는 곳(R0743 2회차 4번)
static PC_COLORS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// 색 파일 환경 값을 걸어도 되나 — 이번 실행의 색 복사가 실패했으면(`settings-colors` failed) 걸지 않는다: 볼트에 색 파일이 없는 채 걸면 다음 실행에 옛 자리를 다시 복사해도 그 사이 바꾼 색이 갈라진다(2회차 6번)
fn colors_env_allowed(areas: &[Area]) -> bool {
    !areas.iter().any(|a| (a.name == "settings-colors" || a.name == "migrated.json") && a.status == "failed")
}

/// 볼트 폴더가 실행 중 사라지는지 1초마다 본다 — 사라지면 환경 값을 풀어 색 쓰기(orca-ui `write_to` 는 `create_dir_all`)가 `<볼트>/.ergo/settings/` 를 되살리지 못하게 이 PC 옛 자리로 돌린다(2회차 5번).
/// shortcut: 최대 1초의 틈이 있다 — 그 사이 색을 바꾸면 폴더가 되살아날 수 있다. 완전히 막으려면 orca-ui 가 쓰기 전에 상위 폴더 존재를 확인해야 한다
fn watch_colors(vault: PathBuf) {
    let spawned = std::thread::Builder::new().name("ergo-colors-guard".into()).spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if !vault.join(ERGO_DIR).is_dir() {
            if vault_settings::release_colors_env_if_gone(&vault) {
                eprintln!("[ErgoDesigner] 볼트 폴더({})가 없어져 색 파일을 이 PC 옛 자리로 돌렸어요", vault.display());
            }
            break;
        }
    });
    if let Err(e) = spawned {
        eprintln!("[ErgoDesigner] 볼트 폴더 감시를 시작하지 못했어요: {e}");
    }
}

fn apply(app: &AppHandle) {
    let v = app.state::<Vault>();
    // 새 판 첫 실행의 결정을 설정 파일에 한 번 적는다 — 묻지 않고 정한 볼트(`vault_dir`)와, 다시 자동으로 정하지 않게 하는 `vault_auto`(사용자가 나중에 볼트를 지워도 되살아나지 않는다)
    if v.auto_flag_needed {
        let how = if v.auto.is_some() { "assigned" } else if v.active.is_some() { "had-vault" } else { "no-candidate" };
        let mut ups = vec![(AUTO_KEY, json!(how))];
        if let Some(a) = &v.auto {
            ups.push((KEY, json!(a.to_string_lossy())));
        }
        if let Err(e) = update::save_settings(&ups) {
            eprintln!("[ErgoDesigner] 볼트 자동 지정을 설정에 적지 못했습니다(다음에 다시 봅니다): {e}");
        }
    }
    let Some(dir) = v.active.clone() else { return };
    // 볼트 폴더가 그새 사라졌으면 아무것도 만들지 않는다 — 폴더를 되살려 빈 볼트를 만들지 않는다(결함 찾기 1회차 3번)
    if !dir.is_dir() {
        return;
    }
    let _ = fs::create_dir_all(dir.join(ERGO_DIR));
    let _ = fs::create_dir_all(dir.join(PAD_DOCS));
    let designer_on = pad_folder::file_ok();
    let old = old_roots(v.old_pad_docs.clone()); // 색 파일 옛 자리는 아래에서 환경 값을 걸기 전에 읽어 둔다
    if let Some(pc) = old.colors.clone() {
        let _ = PC_COLORS.set(pc); // 볼트를 해제·바꿀 때 볼트 색 파일을 써 둘 이 PC 옛 자리(환경 값을 걸기 전 값)
    }
    let areas = migrate(&dir, &old, Which { hub: v.hub_on, pad: v.pad_on, designer: designer_on, colors: v.colors_on && designer_on });
    if v.colors_on && designer_on && colors_env_allowed(&areas) {
        // 테마·대표색 파일도 볼트로 — orca-ui 의 색 파일 자리가 이 환경 값을 먼저 본다(허브 `ERGOHUB_USER_DIR` 와 같은 방식, 시작 때 한 번).
        // 첫 색 복사가 실패했으면 걸지 않는다(옛 자리 그대로 — 다음 실행에 다시 복사). 실행 중 볼트가 사라지면 환경 값을 풀어 쓰기가 폴더를 되살리지 못하게 한다
        std::env::set_var(ergo_common::app_colors::DIR_ENV, vault_settings::dir_of(&dir));
        watch_colors(dir.clone());
    }
    if designer_on {
        // 이 실행의 껍데기 설정 중 열어 둔 탭(`tabs`)은 볼트에서 읽고 쓴다(PC 파일에도 같이) — `state::Persist` 가 이 자리를 본다. `update_on_start` 등은 이 PC 의 `settings.json` 에 남는다
        vault_settings::set_designer_file(Some(vault_settings::dir_of(&dir).join("designer.json")));
    }
    if v.hub_on {
        let hub = dir.join(ERGO_DIR).join("hub");
        let _ = fs::create_dir_all(&hub);
        std::env::set_var(drawbom_core::paths::ENV_USER_DIR, hub); // 허브가 처음 정할 때 읽는다(`user_root` — 한 프로세스에서 고정)
    }
    if v.pad_on {
        let _ = fs::create_dir_all(dir.join(ERGO_DIR).join("pad"));
    }
    v.notice_due.store(areas.iter().any(|a| a.status == "copied" && a.files > 0), Ordering::SeqCst);
    *v.areas.lock().unwrap_or_else(|e| e.into_inner()) = areas;
}

/// 쓰는·대기 볼트를 노트 탭이 읽을 수 있게 파일 접근 범위에 더한다(노트 플러그인의 `persisted-scope` 가 저장한다)
pub fn startup(app: &AppHandle) {
    let v = app.state::<Vault>();
    for p in [v.active.clone(), v.saved()].into_iter().flatten() {
        if p.is_dir() {
            let _ = app.fs_scope().allow_directory(&p, true);
        }
    }
}

impl Vault {
    /// 쓰는 볼트(시작 때 정해져 실행 중 안 바뀜) — 설정 파일(`vault_settings`)이 닿는 곳
    pub fn active_dir(&self) -> Option<PathBuf> {
        self.active.clone()
    }
    /// 정해 둔 볼트 폴더가 시작 때 없었다(드라이브 끊김 등) — 이번 실행은 허브·패드가 옛 자리를 쓰고 있다. 디자이너 동기화(패드 영역)는 옛 자리를 서버와 견주지 않고 쉰다(R0739 4d 결함 찾기 R7)
    pub fn is_missing(&self) -> bool {
        self.missing
    }
    /// 이번 실행이 색 파일을 볼트의 `settings/app-colors.txt` 로 쓰나(R0743 색 환경 값이 볼트를 가리킴) — 동기화의 `settings/` 영역이 색 파일도 맞출지 정한다(R0746 나5)
    pub fn colors_in_vault(&self) -> bool {
        let Some(dir) = self.active.as_deref() else { return false };
        self.colors_on && std::env::var_os(ergo_common::app_colors::DIR_ENV).is_some_and(|e| same_path(Path::new(&e), &vault_settings::dir_of(dir)))
    }
    /// 노트·패드 탭이 설정을 이번 실행에서 처음 볼트로 복사했다 — 알림에 같이 적는다
    pub fn note_area(&self, name: &'static str, files: u64) {
        self.areas.lock().unwrap_or_else(|e| e.into_inner()).push(area(name, Path::new("localStorage"), "copied", files));
        self.notice_due.store(true, Ordering::SeqCst);
    }
    /// 노트·패드 설정을 볼트에 쓰지 못했다 — 첫 오류만 설정 탭에 한 번 알리고(`vault_state` 의 `settings_error`) 그 글을 돌려준다
    pub fn settings_failed(&self, why: String) -> String {
        let mut e = self.settings_error.lock().unwrap_or_else(|e| e.into_inner());
        if e.is_none() {
            *e = Some(format!("볼트에 설정을 쓰지 못했어요 — 이 PC 값은 그대로 두고 다음에 켤 때 다시 보내요. {why}"));
        }
        why
    }
    /// 알림 글(한 번만) — 이 실행에서 복사한 것이 있을 때
    fn take_notice(&self) -> Option<String> {
        if !self.notice_due.swap(false, Ordering::SeqCst) {
            return None;
        }
        let name = self.active.as_deref().and_then(|a| a.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = migration_notice(&self.areas.lock().unwrap_or_else(|e| e.into_inner()), &name)?;
        Some(match &self.auto {
            Some(_) => format!("노트가 쓰던 폴더가 하나뿐이라 묻지 않고 이 폴더를 디자이너의 한 볼트로 정했어요. {text}"),
            None => text,
        })
    }
    pub fn saved(&self) -> Option<PathBuf> {
        self.saved.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set_probing(&self, on: bool) {
        self.probing.store(on, Ordering::SeqCst);
    }
    /// 뜻으로 찾기가 읽을 노트 볼트(R0740): 노트가 지금 연 PC 폴더 볼트(`vault_report` — 노트 링크의 볼트 이름과 같다)가 먼저, 없으면 시작 때 정해진 볼트(`current`)와 그 폴더 이름.
    pub fn search_root(&self) -> Option<(PathBuf, String)> {
        let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let noted = self.note.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|(p, _)| p.is_dir());
        noted.or_else(|| self.current().map(|p| (p.clone(), name_of(&p))))
    }
    /// 노트가 알린 현재 볼트 또는 쓰는·대기 볼트 중 있는 폴더(대기 볼트가 먼저 — 방금 고른 것)
    fn current(&self) -> Option<PathBuf> {
        self.saved().or_else(|| self.active.clone()).filter(|p| p.is_dir())
    }

    /// 이 폴더가 디자이너의 한 볼트인가 — 노트 동기화(`sync_link`)가 한 볼트 하나만 `note/` 영역에 올리게 거른다(R0739 4c)
    pub fn is_current(&self, p: &Path) -> bool {
        self.current().is_some_and(|c| same_path(&c, p))
    }
}

/// 볼트를 해제하거나 바꿀 때 지금 쓰는 볼트의 색 파일을 이 PC 옛 자리로도 한 번 써 둔다 — 다음 실행이 옛 PC 파일의 낡은 색으로 뜨지 않게(탭 목록의 이중 쓰기와 같은 생각, 2회차 4번). 못 써도 설정 바꾸기는 그대로 간다
fn mirror_colors(v: &Vault) {
    if !v.colors_on || std::env::var_os(ergo_common::app_colors::DIR_ENV).is_none_or(|x| x.is_empty()) {
        return; // 이번 실행이 볼트 색 파일을 안 쓴다(환경 값을 사용자가 정했거나·복사 실패·볼트가 사라져 풀림)
    }
    if let (Some(dir), Some(pc)) = (v.active.as_deref(), PC_COLORS.get()) {
        if let Err(e) = vault_settings::mirror_colors_to_pc(dir, pc) {
            eprintln!("[ErgoDesigner] 볼트 색 파일을 이 PC 옛 자리로 써 두지 못했어요({}): {e}", pc.display());
        }
    }
}

/// 설정에 적고(시험이 진짜 파일을 건드리면 안 되는 때는 건너뜀) 메모리에 반영한다
fn commit(app: &AppHandle, folder: Option<PathBuf>) -> Result<(), String> {
    let v = app.state::<Vault>();
    if v.forced {
        return Err("시험 인자(--vault-dir)가 볼트를 정해 두어서 바꿀 수 없어요".into());
    }
    let _one = COMMIT.lock().unwrap_or_else(|e| e.into_inner());
    if pad_folder::file_ok() {
        update::save_settings(&[(KEY, json!(folder.as_ref().map(|f| f.to_string_lossy().into_owned())))])?;
    }
    if let Some(f) = &folder {
        let _ = app.fs_scope().allow_directory(f, true);
    }
    mirror_colors(&v);
    *v.saved.lock().unwrap_or_else(|e| e.into_inner()) = folder;
    crate::status::changed(app); // 막대의 상태 점(R0746 가10)
    Ok(())
}

/// 고른 글을 폴더로 확인한다 — 전체 경로이고 실제로 있는 폴더(경로는 깎지 않는다)
fn check_dir(path: &Path) -> Result<PathBuf, String> {
    let text = path.to_str().ok_or("폴더 이름을 글자로 읽을 수 없어 쓸 수 없어요")?;
    if text.is_empty() {
        return Err("볼트로 쓸 폴더를 고르세요".into());
    }
    if !path.is_absolute() {
        return Err(format!("전체 경로가 필요해요: {text}"));
    }
    fs::canonicalize(path).map_err(|e| format!("폴더를 찾을 수 없어요({text}): {e}"))?;
    if !path.is_dir() {
        return Err(format!("폴더가 아니에요: {text}"));
    }
    Ok(path.to_path_buf())
}

fn text(p: &Option<PathBuf>) -> Value {
    json!(p.as_ref().map(|p| p.to_string_lossy().into_owned()))
}

/// 화면이 그리는 상태 — `active`(쓰는 볼트)·`saved`(설정에 적힌 볼트)·`pending`(둘이 달라 다음에 켤 때 적용)·`forced`(시험 인자)·`missing`(적힌 폴더가 없음)·
/// `warning`·`note`(노트가 연 볼트)·`note_differs`·`pad_docs`(패드 문서 폴더)·`areas`(복사 기록)
pub fn state_json(app: &AppHandle) -> Value {
    let v = app.state::<Vault>();
    let saved = v.saved();
    let shown = saved.clone().or_else(|| v.active.clone());
    let note = v.note.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let note_differs = match (&note, &shown) {
        (Some((n, _)), Some(s)) => !same_path(n, s),
        _ => false,
    };
    let areas: Vec<Value> = v
        .active
        .as_ref()
        .map(|a| read_record(a).into_iter().map(|(k, x)| json!({ "name": k, "status": x["status"], "files": x["files"], "from": x["from"] })).collect())
        .unwrap_or_default();
    let pending = match (&v.active, &saved) {
        (a, s) if a.is_none() && s.is_none() => false,
        (Some(a), Some(s)) => !same_path(a, s),
        _ => true,
    };
    json!({
        "active": text(&v.active), "saved": text(&saved), "pending": pending && !v.forced, "forced": v.forced, "missing": v.missing,
        "warning": shown.as_deref().and_then(location_warning), "auto": v.auto.is_some(),
        "note": note.as_ref().map(|(p, n)| json!({ "path": p.to_string_lossy(), "name": n })), "note_differs": note_differs,
        "pad_docs": text(&v.active.as_ref().map(|a| a.join(PAD_DOCS))), "areas": areas,
        "settings_error": v.settings_error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        "failed": v.areas.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|a| a.status == "failed").map(|a| json!({ "name": a.name, "error": a.error })).collect::<Vec<_>>(),
    })
}

/// 이미 떠 있는 노트 탭에 이 볼트를 열어 달라고 한다(없으면 노트가 만들어질 때 `vault_current` 로 스스로 안다)
fn push_to_note(app: &AppHandle, path: &Path) {
    if let Some(wv) = app.get_webview(&crate::tabs::tab_label("note")) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let _ = wv.eval(format!("window.__ergoOpenVault && window.__ergoOpenVault({}, {})", json!(path.to_string_lossy()), json!(name)));
    }
}

#[tauri::command]
pub fn vault_state(app: AppHandle) -> Value {
    state_json(&app)
}

/// [고르기] — 폴더 대화 상자(취소하면 `picked: false`)에서 고른 폴더를 볼트로 적는다(다음에 켤 때 적용). 노트 탭에도 그 볼트를 열어 달라고 알린다.
#[tauri::command]
pub async fn vault_pick(app: AppHandle) -> Result<Value, String> {
    let v = app.state::<Vault>();
    let answer = if v.probing.load(Ordering::SeqCst) {
        None // 권한 표 시험(`--bench`)이 부르는 중 — 대화 상자도 변경도 없다
    } else {
        let start = v.current();
        let h = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut d = h.dialog().file().set_title("한 볼트로 쓸 폴더 고르기");
            if let Some(s) = start {
                d = d.set_directory(s);
            }
            if let Some(w) = h.get_window(crate::tabs::MAIN) {
                d = d.set_parent(&w);
            }
            d.blocking_pick_folder().and_then(|f| f.into_path().ok())
        })
        .await
        .map_err(|e| format!("폴더 대화 상자를 열지 못했어요: {e}"))?
    };
    let picked = answer.is_some();
    if let Some(p) = answer {
        let dir = links::within_async(move || check_dir(&p)).await?;
        commit(&app, Some(dir.clone()))?;
        push_to_note(&app, &dir);
    }
    let mut s = state_json(&app);
    s["picked"] = json!(picked);
    Ok(s)
}

/// [지우기] — 설정에서 볼트를 뺀다(다음에 켤 때부터 옛 자리를 다시 쓴다). 볼트 폴더와 안의 자료는 그대로 둔다.
#[tauri::command]
pub fn vault_clear(app: AppHandle) -> Result<Value, String> {
    if !app.state::<Vault>().probing.load(Ordering::SeqCst) {
        commit(&app, None)?;
    }
    Ok(state_json(&app))
}

/// [노트에서 연 볼트로 바꾸기] — 노트가 알려 준 볼트를 한 볼트로 적는다(다음에 켤 때 적용). 노트가 연 볼트가 없으면 거절.
#[tauri::command]
pub fn vault_use_note(app: AppHandle) -> Result<Value, String> {
    let v = app.state::<Vault>();
    if !v.probing.load(Ordering::SeqCst) {
        let note = v.note.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("노트가 연 볼트가 아직 없어요")?;
        let p = check_dir(&note.0)?;
        commit(&app, Some(p))?;
    }
    Ok(state_json(&app))
}

/// 노트가 연 폴더를 묻지 않고 볼트로 정하나 — 볼트가 아직 없을 때만. 허브 자료를 준비하지 못한 실행(`hub_failed`)이면 미룬다: 볼트가 정해지면 다음 실행이 DrawBOM 첫 복사를 건너뛴다 [사용자 2026-12-17]
fn takes_note_folder(saved: Option<&Path>, active: Option<&Path>, forced: bool, hub_failed: bool, p: &Path) -> bool {
    saved.is_none() && active.is_none() && !forced && !hub_failed && p.is_absolute() && p.is_dir()
}

/// 노트가 PC 폴더 볼트를 열었음을 알린다. 볼트가 아직 없으면 그 폴더가 볼트가 된다(다음에 켤 때 적용). 알림으로 보일 한 줄(없으면 빈 글)을 돌려준다.
#[tauri::command]
pub fn vault_report(app: AppHandle, path: String, name: String) -> Result<String, String> {
    let v = app.state::<Vault>();
    if path.is_empty() || v.probing.load(Ordering::SeqCst) {
        return Ok(String::new());
    }
    let p = PathBuf::from(&path);
    *v.note.lock().unwrap_or_else(|e| e.into_inner()) = Some((p.clone(), name));
    let mut say = Vec::new();
    if takes_note_folder(v.saved().as_deref(), v.active.as_deref(), v.forced, ergo_hub_plugin::startup_error().is_some(), &p) {
        commit(&app, Some(p.clone()))?;
        say.push(format!("이 폴더를 디자이너의 한 볼트로 삼았어요 — 다음에 켤 때 패드·허브 자료를 여기로 모아요(옛 자리는 지우지 않고 복사만 해요).{}", location_warning(&p).map(|w| format!(" {w}")).unwrap_or_default()));
    } else if v.saved().or_else(|| v.active.clone()).is_some_and(|s| same_path(&s, &p)) {
        if let Some(n) = v.take_notice() {
            say.push(n);
        }
    }
    Ok(say.join(" "))
}

/// 노트가 시작 때 열 볼트(대기 볼트가 먼저) — 없으면 null
#[tauri::command]
pub fn vault_current(app: AppHandle) -> Value {
    match app.state::<Vault>().current() {
        Some(p) => json!({ "path": p.to_string_lossy(), "name": p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn r(p: &Path) -> String {
        fs::read_to_string(p).unwrap()
    }

    struct Fx {
        _t: tempfile::TempDir,
        vault: PathBuf,
        roots: Roots,
    }

    /// 지어낸 옛 자리: 허브(자료·소유 표시·location·캐시), 패드 자료(library·templates·mysel·books_state), 옛 패드 폴더(문서·assets·그 밖 파일)
    fn fixture() -> Fx {
        let t = tempfile::tempdir().unwrap();
        let b = t.path().to_path_buf();
        let (vault, hub, roaming, local, docs) = (b.join("볼트"), b.join("ErgoHub"), b.join("roam"), b.join("local"), b.join("패드옛"));
        fs::create_dir_all(vault.join(ERGO_DIR)).unwrap();
        w(&hub.join("data/todo/a.json"), "할일A");
        w(&hub.join("data/todo/.sync-mark"), "표지");
        w(&hub.join("settings/s.json"), "설정");
        w(&hub.join("location.json"), "자리");
        w(&hub.join(".drawbom_owner.json"), "소유");
        w(&hub.join("webview/cache.bin"), "캐시");
        w(&hub.join("feedback_outbox/x.json"), "의견");
        w(&hub.join("data/x.lock"), "잠금");
        w(&hub.join("data/x.tmp"), "임시");
        w(&local.join("library/표.json"), "표");
        w(&local.join("templates/서식.json"), "서식");
        w(&local.join("mysel/내.json"), "선정기");
        w(&roaming.join("books_state.json"), "진도");
        w(&docs.join("축/a.odpad"), "문서A");
        w(&docs.join("축/a.assets/img.png"), "그림");
        w(&docs.join("b.mdproj"), "프로젝트B");
        w(&docs.join("축/보드.odboard"), "보드C");
        w(&docs.join("메모.txt"), "상관없음");
        w(&docs.join(".git/x.odpad"), "숨김");
        let state = b.join("state");
        w(&b.join("colors/app-colors.txt"), "# ergo app colors v1\nlauncher.theme=light\nhub=#ff5c8a\n");
        w(&state.join("settings.json"), r#"{"update_on_start": false, "update_dir": "/업데이트"}"#);
        w(&state.join("shell-state.json"), r#"{"window": {"x":1,"y":2,"w":3,"h":4,"maximized":false}, "tabs": {"open": ["note","pad"], "active": "pad"}}"#);
        Fx { _t: t, vault, roots: Roots { hub, pad_roaming: roaming, pad_local: local, pad_docs: Some(docs), state_dir: state, colors: Some(b.join("colors/app-colors.txt")) } }
    }

    const ALL: Which = Which { hub: true, pad: true, designer: true, colors: true };

    /// 옛 자리 자료가 볼트 모양대로 복사되고, 옛 자리는 한 파일도 안 바뀌며, 기기 것(자리 지정·소유 표시·캐시·의견함·잠금·임시)은 안 간다
    #[test]
    fn first_run_copies_into_the_vault_layout_and_leaves_the_old_places_alone() {
        let f = fixture();
        let done = migrate(&f.vault, &f.roots, ALL);
        let by = |n: &str| done.iter().find(|a| a.name == n).unwrap_or_else(|| panic!("{n} 영역 없음")).clone();
        assert_eq!((by("hub").status, by("hub").files), ("copied", 3), "{done:?}");
        assert_eq!((by("pad-data").status, by("pad-data").files), ("copied", 4));
        assert_eq!((by("pad-docs").status, by("pad-docs").files), ("copied", 4));
        assert_eq!((by("settings-designer").status, by("settings-designer").files), ("copied", 1), "{done:?}");
        assert_eq!((by("settings-colors").status, by("settings-colors").files), ("copied", 1), "{done:?}");
        let e = f.vault.join(ERGO_DIR);
        let d: Value = serde_json::from_str(&r(&e.join("settings/designer.json"))).unwrap();
        assert_eq!(d["tabs"]["active"], json!("pad"));
        assert!(d.get("update_on_start").is_none() && d.get("update_dir").is_none() && d.get("window").is_none(), "PC 에 남는 칸은 안 간다: {d}");
        assert_eq!(r(&e.join("settings/app-colors.txt")), "# ergo app colors v1\nlauncher.theme=light\nhub=#ff5c8a\n", "색 파일은 그대로 복사");
        assert!(f.roots.colors.as_ref().unwrap().is_file(), "옛 색 파일은 그대로");
        assert_eq!(r(&e.join("hub/data/todo/a.json")), "할일A");
        assert_eq!(r(&e.join("hub/data/todo/.sync-mark")), "표지", "할 일 동기화 표지는 따라가야 한다");
        assert_eq!(r(&e.join("hub/settings/s.json")), "설정");
        for gone in ["hub/location.json", "hub/.drawbom_owner.json", "hub/webview", "hub/feedback_outbox", "hub/data/x.lock", "hub/data/x.tmp"] {
            assert!(!e.join(gone).exists(), "{gone} 은 옮기지 않는다");
        }
        assert!(!e.join("hub.copying").exists() && !e.join("pad/library.copying").exists(), "임시 폴더가 남았다");
        assert_eq!(r(&e.join("pad/library/표.json")), "표");
        assert_eq!(r(&e.join("pad/templates/서식.json")), "서식");
        assert_eq!(r(&e.join("pad/mysel/내.json")), "선정기");
        assert_eq!(r(&e.join("pad/books_state.json")), "진도");
        assert_eq!(r(&f.vault.join("패드/축/a.odpad")), "문서A");
        assert_eq!(r(&f.vault.join("패드/축/a.assets/img.png")), "그림");
        assert_eq!(r(&f.vault.join("패드/b.mdproj")), "프로젝트B");
        assert_eq!(r(&f.vault.join("패드/축/보드.odboard")), "보드C");
        assert!(!f.vault.join("패드/메모.txt").exists() && !f.vault.join("패드/.git").exists(), "패드 문서만 옮긴다");
        // 옛 자리는 그대로
        assert_eq!(r(&f.roots.hub.join("data/todo/a.json")), "할일A");
        assert_eq!(r(&f.roots.hub.join("location.json")), "자리");
        assert_eq!(r(&f.roots.pad_local.join("library/표.json")), "표");
        assert_eq!(r(&f.roots.pad_roaming.join("books_state.json")), "진도");
        assert_eq!(r(&f.roots.pad_docs.clone().unwrap().join("축/a.odpad")), "문서A");
        assert!(r(&f.roots.state_dir.join("settings.json")).contains("update_dir") && r(&f.roots.state_dir.join("shell-state.json")).contains("window"));
        // 기록
        let rec = read_record(&f.vault);
        assert_eq!(rec.len(), 5);
        assert_eq!(rec["hub"]["status"], "copied");
        assert_eq!(rec["hub"]["files"], 3);
    }

    /// 6번: 색 파일은 볼트에 이미 있으면 덮지 않는다(건너뜀)·옛 자리에 없으면 기록도 없다
    /// 3회차 2번: 못 읽거나 깨진 기록(`migrated.json`)은 '비었다'로 보지 않는다 — 한 줄로 덮어 쓰지 않고(`record_put`·`migrate`), 없음(NotFound)만 빈 기록이다
    #[test]
    fn an_unreadable_or_broken_record_is_never_overwritten_and_only_a_missing_one_is_empty() {
        let f = fixture();
        fs::create_dir_all(f.vault.join(ERGO_DIR)).unwrap();
        assert_eq!(try_read_record(&f.vault).unwrap().len(), 0, "없음 = 빈 기록");
        let rp = record_path(&f.vault);
        for bad in ["{\"settings-note\": {\"status\": \"cop", "[1,2]"] {
            fs::write(&rp, bad).unwrap();
            assert!(try_read_record(&f.vault).is_err(), "{bad}");
            record_put(&f.vault, "settings-note", json!({"status": "copied"}));
            assert_eq!(fs::read_to_string(&rp).unwrap(), bad, "record_put 이 깨진 기록을 덮었다");
            let done = migrate(&f.vault, &f.roots, ALL);
            assert!(done.len() == 1 && done[0].status == "failed" && !colors_env_allowed(&done), "{done:?}");
            assert_eq!(fs::read_to_string(&rp).unwrap(), bad, "migrate 가 깨진 기록을 덮었다");
            assert!(!f.vault.join(ERGO_DIR).join("hub").exists(), "기록을 모르는 채 복사하지 않는다");
        }
        // 기록 자리가 폴더(읽기 오류)여도 같다
        fs::remove_file(&rp).unwrap();
        fs::create_dir_all(&rp).unwrap();
        assert!(try_read_record(&f.vault).is_err());
    }

    /// 2회차 6번: 첫 색 복사가 실패하면 환경 값을 걸지 않는다(다음 실행에 다시 복사) — 복사가 됐거나 원본이 없으면 건다
    #[test]
    fn the_colors_env_waits_for_a_successful_first_copy() {
        let f = fixture();
        fs::create_dir_all(f.vault.join(ERGO_DIR)).unwrap();
        w(&f.vault.join(ERGO_DIR).join("settings"), "폴더 자리에 파일 — 복사가 실패한다");
        let done = migrate(&f.vault, &f.roots, Which { hub: false, pad: false, designer: false, colors: true });
        assert_eq!(done.iter().find(|a| a.name == "settings-colors").unwrap().status, "failed", "{done:?}");
        assert!(!colors_env_allowed(&done));
        assert!(!read_record(&f.vault).contains_key("settings-colors"), "실패는 기록하지 않는다 — 다음에 다시");
        let g = fixture();
        let ok = migrate(&g.vault, &g.roots, ALL);
        assert!(colors_env_allowed(&ok) && colors_env_allowed(&[]));
    }

    #[test]
    fn colors_are_copied_once_and_never_overwritten() {
        let f = fixture();
        w(&f.vault.join(ERGO_DIR).join("settings/app-colors.txt"), "볼트에 이미 있는 색");
        let done = migrate(&f.vault, &f.roots, ALL);
        assert_eq!(done.iter().find(|a| a.name == "settings-colors").unwrap().status, "skipped-exists");
        assert_eq!(r(&f.vault.join(ERGO_DIR).join("settings/app-colors.txt")), "볼트에 이미 있는 색");
        let g = fixture();
        let none = Roots { colors: Some(g.vault.join("없는/색.txt")), ..g.roots.clone() };
        assert!(migrate(&g.vault, &none, ALL).iter().all(|a| a.name != "settings-colors"));
        assert!(!read_record(&g.vault).contains_key("settings-colors"));
    }

    /// 3번: 볼트 폴더가 없으면 복사도 기록도 아무것도 만들지 않는다(빈 볼트를 되살리지 않는다) · `.ergo` 만 없으면 루트가 있을 때 만든다
    #[test]
    fn a_missing_vault_folder_is_never_recreated() {
        let f = fixture();
        let gone = f.vault.with_file_name("사라진볼트");
        assert!(migrate(&gone, &f.roots, ALL).is_empty());
        assert!(!gone.exists());
        let io = write_record(&gone, &Map::new()).unwrap_err();
        assert_eq!(io.kind(), io::ErrorKind::NotFound);
        assert!(!gone.exists());
        let bare = f.vault.with_file_name("루트만");
        fs::create_dir_all(&bare).unwrap();
        assert!(!migrate(&bare, &f.roots, ALL).is_empty());
        assert!(bare.join(ERGO_DIR).join(RECORD).is_file());
    }

    /// 7번: `vault_auto` 도 `vault_dir` 도 없을 때만 자동 지정 — 1단계 판에서 볼트를 해제한 사용자(`vault_dir: null`)나 이미 정한 사용자는 다시 정하지 않는다
    #[test]
    fn auto_assign_needs_neither_a_vault_dir_key_nor_an_auto_key() {
        let m = |v: Value| v.as_object().cloned().unwrap();
        assert!(auto_allowed(&m(json!({}))));
        assert!(auto_allowed(&m(json!({"update_dir": "/x", "update_on_start": false}))));
        assert!(!auto_allowed(&m(json!({"vault_dir": null})), ), "해제해 본 사용자");
        assert!(!auto_allowed(&m(json!({"vault_dir": ""}))));
        assert!(!auto_allowed(&m(json!({"vault_dir": "/v"}))));
        assert!(!auto_allowed(&m(json!({"vault_auto": "no-candidate"}))));
    }

    /// 두 번째 실행은 아무것도 다시 하지 않는다 — 볼트에서 고친 것을 옛 자리 것으로 덮지 않는다
    #[test]
    fn a_second_run_does_nothing_and_never_overwrites_edits_made_in_the_vault() {
        let f = fixture();
        migrate(&f.vault, &f.roots, ALL);
        fs::write(f.vault.join(ERGO_DIR).join("hub/data/todo/a.json"), "고침").unwrap();
        fs::write(f.vault.join("패드/축/a.odpad"), "고친문서").unwrap();
        fs::write(&f.roots.pad_docs.clone().unwrap().join("축/a.odpad"), "옛자리에서또고침").unwrap(); // 옛 자리가 나중에 바뀌어도
        assert!(migrate(&f.vault, &f.roots, ALL).is_empty());
        assert_eq!(r(&f.vault.join(ERGO_DIR).join("hub/data/todo/a.json")), "고침");
        assert_eq!(r(&f.vault.join("패드/축/a.odpad")), "고친문서");
    }

    /// 기록이 없어도(기록 파일을 잃었어도) 볼트에 이미 있는 파일·폴더는 덮지 않고 '이미 있음'으로 건너뛴다
    #[test]
    fn existing_vault_data_is_never_overwritten_even_without_a_record() {
        let f = fixture();
        let e = f.vault.join(ERGO_DIR);
        w(&e.join("hub/data/todo/b.json"), "볼트의 허브");
        w(&e.join("pad/library/표.json"), "볼트의 표");
        w(&f.vault.join("패드/축/a.odpad"), "볼트의 문서");
        let done = migrate(&f.vault, &f.roots, ALL);
        let st = |n: &str| done.iter().find(|a| a.name == n).unwrap().status;
        assert_eq!(st("hub"), "skipped-exists");
        assert!(!e.join("hub/data/todo/a.json").exists(), "허브는 볼트에 이미 있으면 한 파일도 섞지 않는다");
        assert_eq!(r(&e.join("pad/library/표.json")), "볼트의 표");
        assert_eq!(r(&e.join("pad/templates/서식.json")), "서식", "없던 영역은 채운다");
        assert_eq!(r(&f.vault.join("패드/축/a.odpad")), "볼트의 문서");
        assert_eq!(r(&f.vault.join("패드/b.mdproj")), "프로젝트B", "없던 파일만 채운다");
    }

    /// 옛 자리에 자료가 없으면 기록하지 않는다(나중에 생기면 그때 옮긴다) · 막은 영역은 건드리지 않는다 · 앞 실행이 남긴 임시 폴더는 치우고 다시 한다
    #[test]
    fn no_source_leaves_no_record_isolated_areas_are_skipped_and_stale_staging_is_redone() {
        let f = fixture();
        let empty = Roots { hub: f.vault.join("없음"), pad_roaming: f.vault.join("없음2"), pad_local: f.vault.join("없음3"), pad_docs: None, state_dir: f.vault.join("없음4"), colors: None };
        assert!(migrate(&f.vault, &empty, ALL).is_empty());
        assert!(!record_path(&f.vault).exists());
        let only_hub = migrate(&f.vault, &f.roots, Which { hub: true, pad: false, designer: false, colors: false });
        assert_eq!(only_hub.len(), 1);
        assert!(!f.vault.join(ERGO_DIR).join("pad").exists() && !f.vault.join("패드/b.mdproj").exists());
        let g = fixture();
        w(&g.vault.join(ERGO_DIR).join("hub.copying/찌꺼기"), "반쪽");
        let done = migrate(&g.vault, &g.roots, Which { hub: true, pad: false, designer: false, colors: false });
        assert_eq!(done[0].status, "copied");
        assert!(!g.vault.join(ERGO_DIR).join("hub/찌꺼기").exists() && !g.vault.join(ERGO_DIR).join("hub.copying").exists());
    }

    #[test]
    fn warnings_cover_onedrive_and_network_folders_but_plain_folders_are_quiet() {
        assert!(location_warning(Path::new(r"C:\Users\나\OneDrive\노트")).unwrap().contains("OneDrive"));
        assert!(location_warning(Path::new(r"C:\Users\나\onedrive - 회사\노트")).is_some());
        assert!(location_warning(Path::new(r"\\서버\공유\볼트")).unwrap().contains("네트워크"));
        assert!(location_warning(Path::new("/home/나/노트")).is_none());
        assert!(location_warning(Path::new(r"D:\볼트")).is_none());
    }

    #[test]
    fn golden_the_folder_opened_in_the_note_becomes_the_vault() {
        let t = tempfile::tempdir().unwrap();
        assert!(takes_note_folder(None, None, false, false, t.path()));
    }

    #[test]
    fn regression_a_failed_first_copy_puts_off_the_vault() {
        let t = tempfile::tempdir().unwrap();
        assert!(!takes_note_folder(None, None, false, true, t.path()), "다음 실행이 첫 복사를 다시 해야 한다");
    }

    #[test]
    fn edge_a_chosen_vault_or_a_missing_folder_is_left_alone() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        assert!(!takes_note_folder(Some(d), None, false, false, d) && !takes_note_folder(None, Some(d), false, false, d));
        assert!(!takes_note_folder(None, None, true, false, d) && !takes_note_folder(None, None, false, false, &d.join("없음")));
    }

    #[test]
    fn same_path_ignores_a_trailing_separator() {
        assert!(same_path(Path::new("/a/b/"), Path::new("/a/b")));
        assert!(!same_path(Path::new("/a/b"), Path::new("/a/c")));
    }

    #[test]
    fn the_notice_names_what_was_copied_only() {
        assert_eq!(migration_notice(&[], "볼"), None);
        let a = vec![
            Area { name: "hub", status: "copied", from: "x".into(), files: 3, error: None },
            Area { name: "pad-docs", status: "skipped-exists", from: "y".into(), files: 0, error: None },
            Area { name: "settings-designer", status: "copied", from: "z".into(), files: 2, error: None },
            Area { name: "pad-data", status: "copied", from: "w".into(), files: 0, error: None }, // 옛 자리가 비어 있었다 — 글에 '0개'를 싣지 않는다
        ];
        let n = migration_notice(&a, "내볼트").unwrap();
        assert!(n.contains("허브 3개") && n.contains("디자이너 설정 2개") && n.contains("볼트(내볼트)") && !n.contains("패드 문서") && !n.contains("패드 자료"), "{n}");
    }
}
