//! 동기화할 파일 — 할 일 자료 폴더(`data/todo`) 안에서 아는 이름만. 서버·다른 기기가 준 경로는 이 검사를 통과해야 디스크에 닿는다(경로 이탈 방지).
//!
//! 올리는 것: `board.json` · `schedule_kinds.json` · `notes_projects.json` · `tasks|schedule|meetings|todo_notes/<id>.json` (`<id>` = `^[A-Za-z0-9_-]{1,64}$`).
//! 올리지 않는 것: `*.lock`·`*.tmp`·그 밖의 모든 파일, 기기마다 다른 값(회의 `desk` = 떠 있는 창 자리 — [`canonical`] 이 뺀다).
//!
//! R0726 4a: 이 흰 목록은 [`HubTodoArea`] 가 [`Area`] 로 내놓는다(엔진은 영역만 안다). 아래 자유 함수는 그 구현의 부품이다.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::area::{Area, Merge, Unreadable};
use super::crypto::{random_bytes, to_hex};
use super::merge::merge3;
use super::{ErrKind, SyncError};
use crate::tools::todo::fsio::{self, dumps};
use crate::tools::todo::notes::{DATA_REL as NOTES_DIR, PROJECTS_FILE};
use crate::tools::todo::schedule::{valid_id, KINDS_NAME, MEET_DIR, SCHED_DIR};
use crate::tools::todo::store::{BOARD_NAME, TASKS_DIR};
use crate::tools::todo::alarm;

pub const SINGLETONS: [&str; 3] = [BOARD_NAME, KINDS_NAME, PROJECTS_FILE];
pub const ITEM_DIRS: [&str; 4] = [TASKS_DIR, SCHED_DIR, MEET_DIR, NOTES_DIR];
/// 한 파일 상한 — 이보다 큰 것은 올리지도 받지도 않는다(회의 줄 200개·메모 2만 자 기준으로 넉넉히)
pub const MAX_FILE: usize = 2 * 1024 * 1024;

/// 서버 경로 표기(`/` 구분)가 동기화 대상인가
pub fn path_ok(p: &str) -> bool {
    if SINGLETONS.contains(&p) {
        return true;
    }
    match p.split_once('/') {
        Some((dir, file)) => ITEM_DIRS.contains(&dir) && file.strip_suffix(".json").is_some_and(valid_id),
        None => false,
    }
}

/// 항목 파일이면 (폴더, id)
pub fn item_of(p: &str) -> Option<(&str, &str)> {
    let (dir, file) = p.split_once('/')?;
    ITEM_DIRS.contains(&dir).then_some(())?;
    Some((dir, file.strip_suffix(".json")?))
}

pub fn local_path(data_dir: &Path, p: &str) -> PathBuf {
    let mut out = data_dir.to_path_buf();
    for part in p.split('/') {
        out.push(part);
    }
    out
}

/// 동기화 대상 경로를 모두 센다(폴더에 있는 것만)
pub fn list(data_dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = SINGLETONS.iter().filter(|n| data_dir.join(n).is_file()).map(|n| n.to_string()).collect();
    for dir in ITEM_DIRS {
        let Ok(rd) = std::fs::read_dir(data_dir.join(dir)) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = format!("{dir}/{name}");
            if path_ok(&p) && e.file_type().is_ok_and(|t| t.is_file()) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// 서버로 보내고 표식을 계산할 모양 — 기기마다 다른 값을 뺀 JSON. 같은 내용은 어느 PC 에서나 같은 바이트(`dumps` = 키 정렬·들여쓰기 2)
pub fn canonical(path: &str, v: &Value) -> Value {
    let mut v = v.clone();
    if path.starts_with("meetings/") {
        if let Value::Object(m) = &mut v {
            m.remove("desk");
        }
    }
    v
}

pub fn canonical_bytes(path: &str, v: &Value) -> Vec<u8> {
    dumps(&canonical(path, v)).into_bytes()
}

/// 충돌 사본에서 비우는 키 — 알람(`alarm`·`alarm_done`·`alarm_snooze`·`alarm_snooze_done`)과 반복(`repeat`·`repeat_next`)
const COPY_DROPS: [&str; 6] = [alarm::KEY, alarm::DONE_KEY, alarm::SNOOZE_KEY, alarm::SNOOZE_DONE_KEY, "repeat", "repeat_next"];

/// 마지막 고친 시각 글(없으면 빈 글)
fn upd(v: &Value) -> &str {
    v.get("updated").and_then(Value::as_str).unwrap_or("")
}

fn local_err(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Local, msg)
}

/// 허브 할 일 영역 — 할 일 자료 폴더(`data/todo`) 하나. 앞머리는 기본 없음(옛 볼트의 경로 그대로)
pub struct HubTodoArea {
    data_dir: PathBuf,
    prefix: String,
}

impl HubTodoArea {
    pub fn new(data_dir: PathBuf) -> HubTodoArea {
        HubTodoArea { data_dir, prefix: String::new() }
    }

    /// 선 위 경로에 앞머리(예 `hub/`)를 붙인다 — **새 볼트에만**. 옛 볼트에 붙이면 파일 id 가 달라져 옛 서버 자료와 갈라진다
    pub fn with_prefix(data_dir: PathBuf, prefix: &str) -> HubTodoArea {
        HubTodoArea { data_dir, prefix: prefix.to_string() }
    }

    /// 오류 글에 쓰는 선 위 경로
    fn wire(&self, rel: &str) -> String {
        format!("{}{rel}", self.prefix)
    }
}

impl Area for HubTodoArea {
    fn prefix(&self) -> &str {
        &self.prefix
    }

    fn path_ok(&self, rel: &str) -> bool {
        path_ok(rel)
    }

    fn folder(&self) -> Option<&Path> {
        Some(&self.data_dir)
    }

    fn list(&self) -> Vec<String> {
        list(&self.data_dir)
    }

    fn canonical(&self, rel: &str, v: &Value) -> Value {
        canonical(rel, v)
    }

    fn max_file(&self) -> usize {
        MAX_FILE
    }

    fn trash(&self, base: &Value) -> bool {
        base.get("deleted").and_then(Value::as_bool) == Some(true)
    }

    fn mass_group(&self, rel: &str) -> &'static str {
        match item_of(rel).map(|(d, _)| d) {
            Some("tasks") => "할 일",
            Some("schedule") => "일정",
            Some("meetings") => "회의",
            Some("todo_notes") => "메모",
            _ => "설정 파일",
        }
    }

    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        let prefer_local = upd(local) > upd(remote);
        Merge { merged: merge3(base, local, remote, prefer_local), prefer_local }
    }

    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        let p = local_path(&self.data_dir, rel);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_symlink() || !m.is_file() || m.len() > MAX_FILE as u64 => return Err(Unreadable),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Unreadable),
        }
        let raw = std::fs::read(&p).map_err(|_| Unreadable)?;
        fsio::parse_json(&raw).filter(Value::is_object).map(Some).ok_or(Unreadable)
    }

    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let p = local_path(&self.data_dir, rel);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir).map_err(|e| local_err(format!("{} 의 폴더를 만들지 못했어요: {e}", self.wire(rel))))?;
        }
        let _l = fsio::lock(&p).map_err(|e| local_err(format!("{} 파일 잠금: {e}", self.wire(rel))))?;
        let cur = self.read(rel).map_err(|_| local_err(format!("{} 를 읽지 못해 덮어쓰지 않았어요.", self.wire(rel))))?;
        if cur.as_ref().map(mac_of).as_deref() != expect {
            return Ok(false);
        }
        let mut v = value.clone();
        if rel.starts_with("meetings/") {
            // 떠 있는 창 자리는 기기마다 다르다 — 이 기기 것을 지킨다
            if let Some(desk) = std::fs::read(&p).ok().and_then(|r| fsio::parse_json(&r)).and_then(|d| d.get("desk").cloned()) {
                if let Value::Object(m) = &mut v {
                    m.insert("desk".into(), desk);
                }
            }
        }
        fsio::write_if_changed(&p, fsio::dumps(&v).as_bytes()).map_err(|e| local_err(format!("{} 를 쓰지 못했어요: {e}", self.wire(rel))))?;
        Ok(true)
    }

    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let p = local_path(&self.data_dir, rel);
        let _l = fsio::lock(&p).map_err(|e| local_err(format!("{} 파일 잠금: {e}", self.wire(rel))))?;
        match self.read(rel) {
            Ok(Some(c)) if mac_of(&c) == expect => {}
            _ => return Ok(false),
        }
        std::fs::remove_file(&p).map_err(|e| local_err(format!("{} 를 지우지 못했어요: {e}", self.wire(rel))))?;
        Ok(true)
    }

    fn conflict_copy(&self, rel: &str, loser: &Value, device: &str, stamp: &str) -> Option<(String, Value)> {
        let (dir, id) = item_of(rel)?;
        let new_id: String = format!("{}-c{}", id.chars().take(52).collect::<String>(), to_hex(&random_bytes::<3>()));
        let mut v = loser.clone();
        if let Value::Object(m) = &mut v {
            if m.get("id").is_some_and(Value::is_string) {
                m.insert("id".into(), new_id.clone().into());
            }
            // 알람·반복은 원본 쪽에만 남긴다 — 사본까지 울리거나 다음 회차를 또 만들면 같은 알람이 두 번 울리고 반복이 두 갈래로 이어진다
            for k in COPY_DROPS {
                m.remove(k);
            }
            if let Some(Value::String(t)) = m.get("title").cloned() {
                let tag = format!(" (충돌 {device} {stamp})");
                let room = 200usize.saturating_sub(tag.chars().count());
                m.insert("title".into(), format!("{}{tag}", t.chars().take(room).collect::<String>()).into());
            }
        }
        Some((format!("{dir}/{new_id}.json"), v))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_known_names_pass() {
        for ok in ["board.json", "schedule_kinds.json", "notes_projects.json", "tasks/ab12-CD_3.json", "meetings/m1.json", "schedule/s1.json", "todo_notes/n1.json"] {
            assert!(path_ok(ok), "{ok}");
        }
        for bad in [
            "", "x.json", "tasks", "tasks/", "tasks/.json", "tasks/a.txt", "tasks/a.json.lock", "tasks/a.json.tmp", "../board.json", "tasks/../board.json", "tasks/a/b.json", "tasks\\a.json", "/tasks/a.json",
            "tasks/한글.json", "tasks/a b.json", "TASKS/a.json", "other/a.json", &format!("tasks/{}.json", "a".repeat(65)), "tasks/C:evil.json", "tasks/a%2e.json",
        ] {
            assert!(!path_ok(bad), "{bad}");
        }
        assert!(path_ok(&format!("tasks/{}.json", "a".repeat(64))));
    }

    #[test]
    fn canonical_drops_desk_only_for_meetings() {
        let v = json!({"id": "m1", "desk": {"x": 1}, "title": "t"});
        assert_eq!(canonical("meetings/m1.json", &v), json!({"id": "m1", "title": "t"}));
        assert_eq!(canonical("tasks/t1.json", &v), v);
        assert_eq!(canonical_bytes("board.json", &json!({"b": 1, "a": 2})), b"{\n  \"a\": 2,\n  \"b\": 1\n}\n");
    }

    #[test]
    fn list_finds_known_files_and_ignores_the_rest() {
        let td = tempfile::tempdir().unwrap();
        for (p, c) in [("board.json", "{}"), ("tasks/t1.json", "{}"), ("tasks/t1.json.lock", ""), ("tasks/t2.json.tmp", ""), ("tasks/한글.json", "{}"), ("meetings/m1.json", "{}"), ("junk.txt", ""), ("todo_notes/n1.json", "{}")] {
            let f = td.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, c).unwrap();
        }
        assert_eq!(list(td.path()), ["board.json", "meetings/m1.json", "tasks/t1.json", "todo_notes/n1.json"]);
    }
}
