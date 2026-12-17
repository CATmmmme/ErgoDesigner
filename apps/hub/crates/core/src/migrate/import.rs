//! DrawBOM 자료 가져오기 — 첫 실행 복사([`super::split`])를 건너뛴 PC(볼트를 정한 PC·허브 자료가 이미 있는 PC)가 나중에 DrawBOM 자료를 허브 자료에 **합친다**(설정 탭 [자료], 사용자 2026-12-17).
//!
//! - 단추는 예약만 한다([`request`]). 합치기는 다음에 켤 때 허브가 자료를 읽기 전([`run_if_requested`])에 돈다 — 떠 있는 `AppState`·동기화가 옛 값을 되쓰지 않게.
//! - 원본은 읽기만 하고 안 가져오는 것은 `split` 과 같다. 다시 만들 수 있는 도면 색인([`INDEX_DIR`])도 뺀다.
//! - 허브에 있던 것은 그대로다: 파일은 허브에 없는 것만 더하고(할 일·메모·일정·회의는 파일 이름이 id), 목록 파일 [`LISTS`] 는 허브에 없는 줄만 더한다. 서로 다른 값은 허브 값.
//! - 설정은 허브에서 정하지 않은 칸(없거나 비었거나 기본값 그대로)만 채운다. 창·시계·글자 크기([`SCREEN`])와 이 PC 전용 키는 들이지 않는다. 새로 들어오는 할 일은 완료 상태가 그대로이게 칸을 맞춘다([`keep_done`]).
//! - 반쪽이 남지 않는다: 옆 임시 자리(`<자리>.importing`)에 결과(`new`)와 바꿀 파일의 지금 내용(`old`)을 다 만들고 백업한 뒤 표식([`READY`])을 남기고, 하나씩 `done` 으로 옮겨 가며 쓴다. 실패하거나 끊기면 [`recover`] 가 되돌린다
//!   (`done` 에 있고 우리가 쓴 내용 그대로인 파일만 — 그 뒤에 고친 파일은 건드리지 않는다).
//! - 예약할 때와 허브 자리가 다르거나(볼트가 안 붙음) DrawBOM 이 정한 저장 위치에 닿지 않으면 예약을 남기고 다음에 켤 때 다시 본다.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::location::norm;
use super::split::{self, Plan};
use super::Notice;
use crate::float::{breaks, geom};
use crate::labeltags::{ENTRIES_KEY, GLOBAL_SECTION};
use crate::py::truthy;
use crate::tools::shortcuts;
use crate::tools::todo::{board, fsio, is_true, s_of, schedule, store};
use crate::{paths, settings, settings_io, workspace};

/// 예약·지난 결과(`%LOCALAPPDATA%\ErgoHub`) — 볼트를 같이 쓰는 다른 PC 로 번지지 않게 이 PC 에만
const STATE_FILE: &str = "drawbom_import.json";
const STAGE_SUFFIX: &str = ".importing";
const READY: &str = "ready";
const INDEX_DIR: &str = "data/drawing_search";
/// 되돌린 뒤든 다 합친 뒤(결과를 적기 전)든 맞는 글
const CUT_OFF: &str = "가져오는 중에 앱이 꺼졌습니다. 다시 누르면 빠진 것만 가져옵니다.";
const NO_DATA: &str = "이 PC 에 DrawBOM 자료가 없습니다";
const AWAY: &str = "DrawBOM 이 정한 저장 위치에 지금 닿지 않습니다";

const BOARD: &str = "data/todo/board.json";
const KINDS: &str = "data/todo/schedule_kinds.json";
const PROJECTS: &str = "data/todo/notes_projects.json";
/// 줄 단위로 합치는 파일
const LISTS: [&str; 5] = [settings::SETTINGS_FILE, shortcuts::DATA_REL, BOARD, KINDS, PROJECTS];
/// 들이지 않는 화면 설정 구역(창·시계·글자 크기. 할 일 탭 시계는 `todo` 의 `clock*`) → 그 안에서 사용자가 직접 만든 목록이라 들이는 키(화면 배치·테마·쉬는 시간)
const SCREEN: [(&str, &[&str]); 3] = [(geom::SECTION, &[]), ("ui", &[workspace::PRESETS_KEY, "theme_presets"]), (breaks::SECTION, &[breaks::KEY])];

// ════════════════════════════════════════════════════════════════════════
//  예약·결과
// ════════════════════════════════════════════════════════════════════════

fn read_state() -> Value {
    fs::read(paths::local_root().join(STATE_FILE)).ok().and_then(|b| fsio::parse_json(&b)).unwrap_or(Value::Null)
}

fn write_state(v: &Value) -> Result<(), String> {
    settings::atomic_write_text(&paths::local_root().join(STATE_FILE), &(settings::dumps(v) + "\n")).map_err(|e| format!("가져오기 상태를 적지 못했습니다({e})"))
}

fn write_result(text: &str) -> Result<(), String> {
    write_state(&json!({"requested": false, "text": text, "time": split::now_text()}))
}

/// 지금 가져올 DrawBOM 자료가 있나 — 없으면 까닭
fn available() -> Result<(), &'static str> {
    let p = split::source_plan();
    if p.away {
        return Err(AWAY);
    }
    split::scan(&p.src).is_ok_and(|(items, _)| !items.is_empty()).then_some(()).ok_or(NO_DATA)
}

/// 예약한 허브 자리가 지금 자리와 다른가
fn is_moved(st: &Value, root: &Path) -> bool {
    norm(Path::new(st["root"].as_str().unwrap_or_default())) != norm(root)
}

/// 화면이 그릴 값 — `available`(가져올 DrawBOM 자료가 있나)·`away`(저장 위치에 닿지 않음)·`requested`(다음에 켤 때 한다)·`moved`(예약한 자리가 지금 자리와 다름 — 다시 누르면 지금 자리로)·지난 결과 `text`·`time`
pub fn state() -> Value {
    let (st, av) = (read_state(), available());
    let requested = st["requested"] == true;
    let moved = requested && paths::user_root().is_ok_and(|r| is_moved(&st, &r));
    json!({"available": av.is_ok(), "away": av == Err(AWAY), "requested": requested, "moved": moved, "text": st["text"], "time": st["time"]})
}

/// 다음에 켤 때 가져오도록 예약한다
pub fn request() -> Result<(), String> {
    available()?;
    write_state(&json!({"requested": true, "root": paths::user_root().map_err(|e| e.to_string())?.to_string_lossy()}))
}

/// 시작 초기에 한 번(허브가 자료를 읽기 전) — 지난번에 끊긴 흔적을 되돌리고, 예약이 있으면 합친다. 돌려주는 값은 화면에 알릴 글.
/// `Err` 는 반쪽 자료를 되돌리지 못한 때뿐이다(허브를 시작하지 않는다 — 다음 실행에 다시 되돌린다).
pub fn run_if_requested() -> Result<Option<Notice>, String> {
    let root = paths::user_root().map_err(|e| e.to_string())?;
    recover(&root)?;
    let st = read_state();
    if st["requested"] != true {
        return Ok(None);
    }
    let warn = |text: String| Some(Notice { kind: "status".into(), level: "warn".into(), text });
    let plan = Plan { dst: root.clone(), ..split::source_plan() };
    let later = if is_moved(&st, &root) {
        "허브 자리가 예약할 때와 다릅니다. 지금 자리에 가져오려면 설정에서 다시 누르세요"
    } else if plan.away {
        AWAY
    } else {
        ""
    };
    if !later.is_empty() {
        let text = format!("DrawBOM 자료 가져오기를 미뤘습니다 — {later}.");
        write_state(&json!({"requested": true, "root": st["root"], "text": text, "time": split::now_text()})).unwrap_or_else(|e| eprintln!("[ErgoHub] {e}"));
        return Ok(warn(text));
    }
    // 예약을 먼저 지운다 — 합치다 앱이 죽어도 켤 때마다 되풀이하지 않게
    let res = write_result(CUT_OFF).and_then(|()| merge_into(&plan, &|| settings_io::backup_now("DrawBOM 가져오기 전", None), &write_file));
    if res.is_err() {
        recover(&root)?;
    }
    let n = match res {
        Ok(text) => {
            split::forget_empty(&root);
            Some(Notice { kind: "status".into(), level: "ok".into(), text })
        }
        Err(why) => warn(format!("DrawBOM 자료를 가져오지 못했습니다(바뀐 것 없음) — {why}")),
    };
    write_result(n.as_ref().map_or("", |n| &n.text)).unwrap_or_else(|e| eprintln!("[ErgoHub] {e}"));
    Ok(n)
}

// ════════════════════════════════════════════════════════════════════════
//  쓰기·되돌리기
// ════════════════════════════════════════════════════════════════════════

fn write_file(path: &Path, data: &[u8]) -> io::Result<()> {
    settings::atomic_write_bytes(path, data, false)
}

/// `root/rel` 이 정말 없나 — 접근 거부는 오류다. 네트워크가 끊겨도 "없음"으로 나올 수 있어 `root` 가 보일 때만 믿는다.
fn absent(root: &Path, rel: &Path) -> io::Result<bool> {
    if root.join(rel).try_exists()? {
        return Ok(false);
    }
    root.try_exists()?.then_some(true).ok_or_else(|| io::Error::other(format!("{} 에 닿지 않습니다", root.display())))
}

fn read_in(root: &Path, rel: &Path) -> io::Result<Option<Vec<u8>>> {
    if absent(root, rel)? { Ok(None) } else { fs::read(root.join(rel)).map(Some) }
}

/// 끝내지 못한 합치기를 되돌리고 임시 자리를 치운다. 흔적이 없으면 아무것도 안 한다.
fn recover(root: &Path) -> Result<(), String> {
    let stage = split::tmp_of(root, STAGE_SUFFIX);
    let ready = stage.join(READY);
    let undone = ready.try_exists().and_then(|on| if on { undo(&stage, root).and_then(|()| fs::remove_file(&ready)) } else { Ok(()) });
    undone.map_err(|e| {
        format!("DrawBOM 자료를 가져오다 멈춘 것을 되돌리지 못했습니다({e}). 다른 프로그램이 {} 를 쓰고 있으면 닫고 다시 켜세요. 자료가 섞이지 않게 이번에는 허브를 시작하지 않습니다.", root.display())
    })?;
    let _ = fs::remove_dir_all(&stage); // 표식이 없으면 자료와 상관없다 — 못 치워도 다음에 다시
    Ok(())
}

fn undo(stage: &Path, root: &Path) -> io::Result<()> {
    let done = stage.join("done");
    for it in split::scan(&done)?.0 {
        let at = root.join(&it.rel);
        if read_in(root, &it.rel)? != Some(fs::read(done.join(&it.rel))?) {
            continue; // 아직 안 썼거나 그 뒤에 고친 파일
        }
        match read_in(stage, &Path::new("old").join(&it.rel))? {
            Some(old) => write_file(&at, &old)?,
            None => fs::remove_file(&at)?,
        }
    }
    Ok(())
}

// ════════════════════════════════════════════════════════════════════════
//  합치기
// ════════════════════════════════════════════════════════════════════════

/// `p.src` 를 `p.dst` 에 합치고 알릴 글을 돌려준다. 실패하면 까닭 — 쓰다 만 것은 부르는 쪽이 [`recover`] 로 되돌린다. `backup`·`write` 는 시험이 바꿔 끼운다.
fn merge_into(p: &Plan, backup: &dyn Fn() -> Result<PathBuf, String>, write: &dyn Fn(&Path, &[u8]) -> io::Result<()>) -> Result<String, String> {
    if !p.src.is_dir() {
        return Err(NO_DATA.into());
    }
    if split::overlaps(&p.src, &p.dst) {
        return Err("DrawBOM 과 허브가 같은 폴더를 씁니다".into());
    }
    let _lock = settings::locked(Some(&p.dst.join(settings::SETTINGS_FILE)), None).map_err(|e| e.to_string())?;
    let name = |rel: &Path| rel.to_string_lossy().replace('\\', "/");
    let is_list = |rel: &Path| LISTS.contains(&name(rel).as_str());
    let hub_err = |rel: &Path, e: io::Error| format!("허브의 {} 을 읽을 수 없습니다({e})", name(rel));
    let mut items = vec![];
    for it in split::scan(&p.src).map_err(|e| format!("DrawBOM 자료를 읽을 수 없습니다({e})"))?.0 {
        if !it.rel.starts_with(INDEX_DIR) && (is_list(&it.rel) || absent(&p.dst, &it.rel).map_err(|e| hub_err(&it.rel, e))?) {
            items.push(it);
        }
    }

    let stage = split::tmp_of(&p.dst, STAGE_SUFFIX);
    let (new, old, done) = (stage.join("new"), stage.join("old"), stage.join("done"));
    let io_err = |e: io::Error| e.to_string();
    fs::create_dir(&stage).map_err(|e| format!("임시 자리를 만들 수 없습니다({e})"))?;
    split::copy_into(p, &new, &items, &|a, b| write_file(b, &fs::read(a)?))?;
    keep_done(&new, &p.dst, &items).map_err(io_err)?;
    let (mut files, mut added, mut lists, mut unread) = (vec![], 0, 0, vec![]);
    for it in items {
        let rel = name(&it.rel);
        if !is_list(&it.rel) {
            added += 1;
            files.push(it.rel);
            continue;
        }
        let staged = new.join(&it.rel);
        let raw = read_in(&p.dst, &it.rel).map_err(|e| hub_err(&it.rel, e))?;
        let mine = match &raw {
            Some(b) => Some(fsio::parse_json(b).filter(|v| readable(&rel, v)).ok_or_else(|| format!("허브의 {rel} 을 읽을 수 없습니다(깨졌거나 더 새 판이 쓴 파일)"))?),
            None => None,
        };
        let theirs = fsio::parse_json(&fs::read(&staged).map_err(io_err)?).filter(|v| readable(&rel, v));
        let merged = theirs.as_ref().and_then(|t| merge_list(&rel, mine.as_ref(), t, &p.dst));
        match merged.filter(|m| !mine.as_ref().is_some_and(|v| fsio::jeq(v, m))) {
            Some(m) => {
                let text = if rel.starts_with(store::DATA_REL) { fsio::dumps(&m) } else { settings::dumps(&m) + "\n" };
                write_file(&staged, text.as_bytes()).map_err(io_err)?;
                if let Some(b) = raw {
                    write_file(&old.join(&it.rel), &b).map_err(io_err)?;
                }
                lists += 1;
                files.push(it.rel);
            }
            None => {
                fs::remove_file(&staged).map_err(io_err)?; // 더할 것이 없다(임시 자리의 사본)
                if theirs.is_none() {
                    unread.push(rel);
                }
            }
        }
    }
    let mut text = if files.is_empty() {
        "DrawBOM 에서 새로 가져올 것이 없습니다.".to_string()
    } else {
        let saved = backup().map_err(|e| format!("허브 자료를 백업하지 못했습니다({e})"))?;
        fs::create_dir(&done).map_err(io_err)?;
        write_file(&stage.join(READY), b"").map_err(io_err)?;
        for rel in &files {
            // 그사이 허브에 생기거나 바뀐 파일은 덮지 않는다 — `done` 에 없으니 되돌릴 때도 건드리지 않는다
            if read_in(&p.dst, rel).map_err(|e| hub_err(rel, e))? != read_in(&stage, &Path::new("old").join(rel)).map_err(io_err)? {
                if is_list(rel) {
                    return Err(format!("허브의 {} 이 그사이 바뀌었습니다", name(rel)));
                }
                added -= 1;
                continue;
            }
            let ours = done.join(rel);
            fs::create_dir_all(ours.parent().unwrap_or(&done)).and_then(|()| fs::rename(new.join(rel), &ours)).map_err(io_err)?;
            write(&p.dst.join(rel), &fs::read(&ours).map_err(io_err)?).map_err(|e| format!("{} 을 쓸 수 없습니다({e})", name(rel)))?;
        }
        fs::remove_file(stage.join(READY)).map_err(io_err)?;
        format!("DrawBOM 자료를 합쳤습니다 — 새 파일 {added}개, 목록·설정 {lists}개. 백업: {}", saved.display())
    };
    let _ = fs::remove_dir_all(&stage);
    if !unread.is_empty() {
        text.push_str(&format!(" 읽지 못해 뺀 DrawBOM 파일: {}", unread.join(", ")));
    }
    Ok(text)
}

/// 새로 들어갈 할 일(`new`)의 완료 상태를 지킨다 — 완료 여부는 칸으로 정해진다(`board::is_done`).
/// DrawBOM 에서 끝난 일은 합친 보드의 완료칸으로, 끝나지 않았는데 완료칸에 들게 되는 일은 허브의 첫 보통 칸으로 칸만 바꿔 적는다.
fn keep_done(new: &Path, root: &Path, items: &[split::Item]) -> io::Result<()> {
    let read = |at: &Path| read_in(at, Path::new(BOARD)).map(|b| b.and_then(|b| fsio::parse_json(&b)).filter(|v| readable(BOARD, v)));
    let (mine, theirs) = (read(root)?, read(new)?);
    let merged = theirs.as_ref().and_then(|t| merge_list(BOARD, mine.as_ref(), t, root)).or_else(|| mine.clone());
    let full = |v: &Option<Value>| board::normalize_board(v.as_ref().unwrap_or(&Value::Null)).0; // 없으면 기본 보드
    let (from, hub, to) = (full(&theirs), full(&mine), full(&merged));
    let done = board::done_column_id(&to);
    let open = board::columns(&hub).into_iter().chain(board::columns(&to)).find(|c| !is_true(c, "done")).map(|c| s_of(c, "id").to_string());
    let tasks = Path::new(store::DATA_REL).join(store::TASKS_DIR);
    for it in items.iter().filter(|it| it.rel.parent() == Some(&tasks)) {
        let at = new.join(&it.rel);
        let Some(Value::Object(mut t)) = fsio::parse_json(&fs::read(&at)?) else { continue };
        let want = match (board::is_done(&t, &from), board::is_done(&t, &to)) {
            (true, _) => &done,
            (false, true) => &open,
            _ => continue,
        };
        // 칸이 글자가 아닌 파일은 할 일로 읽히지 않는다 — 그대로 둔다
        if let (Some(cur), Some(id)) = (t.get("column").and_then(Value::as_str), want) {
            if cur != id {
                t.insert("column".into(), json!(id));
                write_file(&at, fsio::dumps(&Value::Object(t)).as_bytes())?;
            }
        }
    }
    Ok(())
}

/// 합칠 수 있는 모양인가
fn readable(rel: &str, v: &Value) -> bool {
    match rel {
        settings::SETTINGS_FILE => v.is_object() && settings::newer_warning(v).is_empty(),
        shortcuts::DATA_REL => v["categories"].is_array(),
        BOARD => v["columns"].is_array(),
        KINDS => v["kinds"].is_array(),
        _ => v["projects"].is_array(),
    }
}

/// 목록 파일 하나 — 허브 것(`mine`, 없으면 None)에 DrawBOM 에만 있는 것을 더한 값. DrawBOM 쪽 모양이 틀리면 None.
fn merge_list(rel: &str, mine: Option<&Value>, theirs: &Value, root: &Path) -> Option<Value> {
    // 파일이 없으면 허브는 기본 칸·종류를 쓰는 중이다 — 그 항목이 이미 있으면 기본값을 허브 것으로 본다
    let used = |dir: &str| !matches!(root.join(store::DATA_REL).join(dir).try_exists(), Ok(false));
    let empty = json!({});
    Some(match (rel, mine) {
        (settings::SETTINGS_FILE, _) => merge_settings(mine.unwrap_or(&empty), theirs),
        (shortcuts::DATA_REL, _) => merge_shortcuts(mine.unwrap_or(&json!({"categories": []})), theirs)?,
        (BOARD, Some(m)) => merge_board(m, theirs),
        (BOARD, None) if used(store::TASKS_DIR) => merge_board(&Value::Object(board::default_board()), theirs),
        (KINDS, Some(m)) => merge_kinds(m, theirs),
        (KINDS, None) if used(schedule::SCHED_DIR) => merge_kinds(&empty, theirs), // 빈 값 = 기본 종류(`norm_kinds`)
        (PROJECTS, _) => {
            let m = mine.cloned().unwrap_or_else(|| json!({"schema": 1, "projects": []}));
            // 틀린 줄이 하나라도 있으면 허브가 목록 전체를 못 읽는다
            let ok = |x: &&Value| x["id"].as_str().is_some_and(schedule::valid_id) && x["name"].as_str().is_some_and(|n| !n.trim().is_empty());
            let good: Vec<Value> = theirs["projects"].as_array()?.iter().filter(ok).cloned().collect();
            let mut out = settings::deep_merge(theirs, &m);
            out["projects"] = json!(union(&m["projects"], &json!(good), "id"));
            out
        }
        _ => theirs.clone(),
    })
}

/// `mine` 뒤에 `theirs` 에만 있는 줄을 더한다 — `key` 가 같은 줄은 `mine` 것 그대로
fn union(mine: &Value, theirs: &Value, key: &str) -> Vec<Value> {
    let mut out = mine.as_array().cloned().unwrap_or_default();
    for x in theirs.as_array().into_iter().flatten() {
        if !out.iter().any(|o| o[key] == x[key]) {
            out.push(x.clone());
        }
    }
    out
}

/// 빈 글·빈 목록·빈 객체·null — false·0 은 값이다
fn is_blank(v: &Value) -> bool {
    !truthy(v) && !v.is_boolean() && !v.is_number()
}

/// `mine` 에서 정하지 않은 칸만 `theirs` 값으로 채운다 — 없거나, 비었거나, 기본값(`default`) 그대로인 칸
fn fill(mine: &mut Value, theirs: &Value, default: &Value) {
    if let (Some(m), Some(t)) = (mine.as_object_mut(), theirs.as_object()) {
        for (k, v) in t {
            match m.get_mut(k) {
                Some(cur) => fill(cur, v, &default[settings_io::section_base(k)]), // 둘째 탭(`도구#2`)의 기본값은 그 도구 것
                None => drop(m.insert(k.clone(), v.clone())),
            }
        }
    } else if (is_blank(mine) && !is_blank(theirs)) || (fsio::jeq(mine, default) && !theirs.is_null()) {
        *mine = theirs.clone();
    }
}

/// 도면 검색의 대상 폴더 두 칸 — 읽을 때 목록이 먼저라, 따로 채우면 허브가 정한 폴더가 밀린다
const TARGET_ROOTS: [&str; 2] = ["target_root", "target_roots"];

/// 허브에서 정하지 않은 칸만 DrawBOM 값으로 채운다([`SCREEN`] 의 화면 값과 이 PC 전용 키는 뺀다). 사용자가 적는 목록인 색상 라벨 태그는 색마다 합친다.
fn merge_settings(mine: &Value, theirs: &Value) -> Value {
    let (mut out, mut theirs) = (settings::migrate(mine.clone()), settings::migrate(theirs.clone()));
    if let Some(secs) = theirs.as_object_mut() {
        secs.retain(|name, v| {
            let base = settings_io::section_base(name);
            let lists = SCREEN.iter().find(|(s, _)| *s == base).map(|x| x.1);
            let Some(sec) = v.as_object_mut() else { return lists.is_none() };
            if base == "drawing_index" && TARGET_ROOTS.iter().any(|k| !is_blank(&out[name][k])) {
                sec.retain(|k, _| !TARGET_ROOTS.contains(&k.as_str()));
            }
            sec.retain(|k, _| match lists {
                Some(keep) => keep.contains(&k.as_str()),
                None => !(base == "todo" && k.starts_with("clock")) && !settings_io::local_only_keys(base).contains(&k.as_str()),
            });
            !sec.is_empty()
        });
    }
    fill(&mut out, &theirs, &settings::defaults());
    for (sec, v) in theirs.as_object().into_iter().flatten() {
        if sec.starts_with(GLOBAL_SECTION) && v[ENTRIES_KEY].is_array() && out[sec].is_object() {
            out[sec][ENTRIES_KEY] = json!(union(&out[sec][ENTRIES_KEY], &v[ENTRIES_KEY], "key"));
        }
    }
    out
}

/// 칸 — 허브에 없는 보통 칸만 완료칸 앞에 넣는다. 완료칸이 맨 앞이면 그 뒤에 — 모르는 칸의 할 일은 첫 칸에 보이므로 첫 칸은 바꾸지 않는다(DrawBOM 완료칸에 있던 할 일은 허브 완료칸으로 간다 — [`keep_done`])
fn merge_board(mine: &Value, theirs: &Value) -> Value {
    let (a, b) = (Value::Object(board::normalize_board(mine).0), Value::Object(board::normalize_board(theirs).0));
    let normal: Vec<&Value> = b["columns"].as_array().into_iter().flatten().filter(|c| c["done"] != true).collect();
    let mut cols = union(&a["columns"], &json!(normal), "id");
    let more = cols.split_off(a["columns"].as_array().map_or(0, Vec::len));
    let at = cols.iter().position(|c| c["done"] == true).map_or(cols.len(), |i| i.max(1));
    cols.splice(at..at, more);
    let mut out = settings::deep_merge(&b, &a);
    out["columns"] = json!(cols);
    out
}

/// 일정 종류 — 이름이 겹치면 허브가 뒤 것을 버리므로 더하는 쪽 이름에 번호를 붙인다
fn merge_kinds(mine: &Value, theirs: &Value) -> Value {
    let (a, b) = (json!(schedule::norm_kinds(Some(mine))), json!(schedule::norm_kinds(Some(theirs))));
    let mut kinds = union(&a, &b, "id");
    for i in a.as_array().map_or(0, Vec::len)..kinds.len() {
        let name = kinds[i]["name"].as_str().unwrap_or_default().to_string();
        let taken = |n: &str| kinds[..i].iter().any(|k| k["name"] == n);
        if taken(&name) {
            let base: String = name.chars().take(schedule::KIND_NAME_MAX - 5).collect();
            let free = (2..).map(|n| format!("{base} ({n})")).find(|n| !taken(n)).unwrap_or(name);
            kinds[i]["name"] = json!(free);
        }
    }
    let mut out = settings::deep_merge(theirs, mine);
    out["kinds"] = json!(schedule::norm_kinds(Some(&json!(kinds)))); // '회의' 를 다시 맨 끝으로
    out
}

/// 바로가기 — 허브에 없는 id 의 단추만 같은 이름의 분류에(없으면 새 분류로 뒤에) 더한다
fn merge_shortcuts(mine: &Value, theirs: &Value) -> Option<Value> {
    let mut theirs = shortcuts::normalize(theirs, true).ok()?;
    // id 없는 옛 단추는 내용으로 id 를 정한다 — 두 번 가져와도 같은 단추로 알아보게
    shortcuts::ensure_ids_with(&mut theirs, &mut |it, taken| {
        let mut n = 0u32;
        shortcuts::new_item_id_with(taken, &mut || {
            n += 1;
            let h = Sha256::digest(format!("{n}{it}"));
            u32::from_be_bytes([h[0], h[1], h[2], h[3]])
        })
    });
    let mut have = shortcuts::all_ids(mine);
    let mut out = settings::deep_merge(&theirs, mine);
    let cats = out["categories"].as_array_mut()?;
    for cat in theirs["categories"].as_array()? {
        let more: Vec<Value> = cat["items"].as_array()?.iter().filter(|it| it["id"].as_str().is_some_and(|id| have.insert(id.to_string()))).cloned().collect();
        if more.is_empty() {
            continue;
        }
        match cats.iter_mut().find(|c| c["name"] == cat["name"] && c["items"].is_array() && !truthy(&c["managed"])) {
            Some(c) => c["items"].as_array_mut()?.extend(more),
            None => cats.push(json!({"name": cat["name"], "items": more})),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests;
