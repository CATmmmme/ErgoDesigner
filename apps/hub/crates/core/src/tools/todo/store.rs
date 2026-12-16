//! 할 일 저장소 — 원본 core/todo.py 의 `Store`·`default_data_dir`·`local_state`. 데이터 자리 `data/todo`:
//! `board.json`(칸·주 시작 요일) · `tasks/<id>.json`(할 일 하나 = 파일 하나). 삭제는 소프트 삭제(`deleted: true`) — 파일을 지우지 않는다.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use chrono::NaiveDateTime;
use serde_json::Value;

use super::alarm;
use super::board::{column_ids, default_board, normalize_board, board_problems};
use super::dates::{date_of, iso_now};
use super::fsio::{self, obj_eq, update_json, without};
use super::task::{check_task_dict, new_task, NewOpts};
use super::uicalc::task_same;
use super::{jstr, s_of, Error, Obj, Res};
use crate::{paths, settings};

/// 시험·격리 실행용 덮어쓰기(비우면 기본 자리)
pub const ENV_DATA: &str = "ERGOHUB_TODO_DIR";
pub const DATA_REL: &str = "data/todo";
pub const BOARD_NAME: &str = "board.json";
pub const TASKS_DIR: &str = "tasks";

/// PC 개인 상태 — 앱 설정 `todo` 섹션
pub const LOCAL_PAGES: [&str; 7] = ["kanban", "calendar", "schedule", "meeting", "memo", "trash", "board"];

/// 할 일 데이터 자리. 환경변수 `ERGOHUB_TODO_DIR` 가 있으면 그 폴더, 아니면 `paths::user_path("data/todo")`. 폴더 자체는 만들지 않는다.
pub fn default_data_dir() -> PathBuf {
    if let Some(v) = paths::env_value(ENV_DATA) {
        return std::path::absolute(&v).unwrap_or_else(|_| PathBuf::from(&v));
    }
    paths::user_path(DATA_REL).unwrap_or_else(|_| PathBuf::from(DATA_REL))
}

/// 설정 `todo` 섹션 → `{"page","hide_done"}`(모르는 화면·형식이 다른 값은 기본값). 시계 값(clock*)은 W8 이라 다루지 않는다.
pub fn local_state(sec: &Value) -> (String, bool) {
    let page = sec.get("page").and_then(Value::as_str).filter(|p| LOCAL_PAGES.contains(p)).unwrap_or("kanban").to_string();
    let hide = sec.get("hide_done").and_then(Value::as_bool).unwrap_or(false);
    (page, hide)
}

#[derive(Debug, Clone)]
pub struct Store {
    pub data_dir: PathBuf,
    pub tasks_dir: PathBuf,
    pub board_path: PathBuf,
}

impl Store {
    pub fn new(data_dir: impl Into<PathBuf>) -> Store {
        let data_dir = data_dir.into();
        Store { tasks_dir: data_dir.join(TASKS_DIR), board_path: data_dir.join(BOARD_NAME), data_dir }
    }
    pub fn open() -> Store {
        Store::new(default_data_dir())
    }
    pub fn task_path(&self, tid: &str) -> PathBuf {
        self.tasks_dir.join(format!("{tid}.json"))
    }

    // ---- 보드 ----
    /// (보드, 경고들). 없으면 기본 보드(경고 없음), 깨졌으면 기본 + 경고. `strict`(화면이 저장할 보드를 읽을 때)면 파일이 있는데 못 읽을 때
    /// 오류 — 화면이 기본 보드로 덮어쓰지 않게. 깨진 파일은 보존하고 경고에 그 이름(못 하면 오류).
    pub fn load_board(&self, strict: bool) -> Res<(Obj, Vec<String>)> {
        let Some(raw) = fsio::read_bytes(&self.board_path, strict)? else { return Ok((default_board(), vec![])) };
        match fsio::parse_json(&raw) {
            None => {
                let mut w = "board.json 을 못 읽어 기본 보드로 봅니다 (JSONDecodeError)".to_string();
                if strict {
                    w += &format!(" — 원본은 {} 로 보존", self.keep_broken(&raw)?);
                }
                Ok((default_board(), vec![w]))
            }
            Some(d) => Ok(normalize_board(&d)),
        }
    }

    /// 깨진 board.json 원본을 `board.json.broken_날짜_시각` 으로 보존 → 보존본 파일 이름. 못 하면 오류.
    fn keep_broken(&self, raw: &[u8]) -> Res<String> {
        match settings::keep_broken(&self.board_path, raw) {
            Ok(p) => Ok(p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            Err(e) => Err(Error::Value(format!("깨진 board.json 을 보존하지 못했습니다 (Io: {e})"))),
        }
    }

    /// 저장 — 문제가 있으면 쓰지 않고 `Error::Value`. 썼으면 true. 디스크의 board.json 이 깨졌으면 덮어쓰기 전에 보존한다.
    pub fn save_board(&self, board: &Obj) -> Res<bool> {
        let board = Value::Object(board.clone());
        let probs = board_problems(&board);
        if !probs.is_empty() {
            return Err(Error::Value(probs.join("; ")));
        }
        let cb = |raw: &[u8]| self.keep_broken(raw).map(|_| ());
        update_json(&self.board_path, |_| board, Some(&cb))
    }

    // ---- 할 일 ----
    /// (할 일들, 경고들). 깨진 파일은 건너뛰고 파일명을 경고에 남긴다 — 고쳐 쓰거나 지우지 않는다.
    pub fn load_tasks(&self, board: Option<&Obj>) -> (Vec<Obj>, Vec<String>) {
        let (mut tasks, mut warns) = (vec![], vec![]);
        let Ok(rd) = fs::read_dir(&self.tasks_dir) else { return (tasks, warns) };
        let mut names: Vec<String> = rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        for nm in names {
            if !nm.ends_with(".json") {
                continue;
            }
            let p = self.tasks_dir.join(&nm);
            if !p.is_file() {
                continue;
            }
            let raw = fsio::read_bytes(&p, false).ok().flatten();
            let Some(d) = raw.as_deref().and_then(fsio::parse_json) else {
                warns.push(format!("{nm}: 읽을 수 없음 (JSONDecodeError) — 건너뜀"));
                continue;
            };
            let (t, w) = check_task_dict(&d, &nm[..nm.len() - 5]);
            let Some(t) = t else {
                warns.push(format!("{nm}: {w} — 건너뜀"));
                continue;
            };
            if !w.is_empty() {
                warns.push(format!("{nm}: {w}"));
            }
            if let Some(b) = board {
                if !column_ids(b).iter().any(|c| c == s_of(&t, "column")) {
                    warns.push(format!("{nm}: 모르는 칸 '{}' — 첫 칸으로 봅니다", s_of(&t, "column")));
                }
            }
            if let (Some(s), Some(d)) = (date_of(&t, "start"), date_of(&t, "due")) {
                if s > d {
                    // 두 PC 가 시작/마감을 각자 고쳐 병합되면 생긴다 — 읽되 알린다(파일은 고쳐 쓰지 않는다 — 편집창에서 저장할 때 바로잡는다).
                    warns.push(format!("{nm}: 시작일({})이 마감일({})보다 늦음 — 달력에는 뒤집어 표시", s_of(&t, "start"), s_of(&t, "due")));
                }
            }
            tasks.push(t);
        }
        (tasks, warns)
    }

    /// 저장. 내용(`updated` 제외)이 디스크와 같으면 `updated` 를 안 바꾸고, 그러면 읽은 내용이 같으므로 쓰지 않는다. 실제로 썼으면 true.
    /// `t["updated"]` 는 결과에 맞춰 제자리에서 고친다. 비교 대상은 잠금 안에서 다시 읽은 최신 파일.
    pub fn save_task(&self, t: &mut Obj, now: NaiveDateTime) -> Res<bool> {
        let path = self.task_path(s_of(t, "id"));
        let mut mine = t.clone();
        let r = update_json(
            &path,
            |old| {
                let old_obj = old.as_ref().and_then(Value::as_object);
                let mut cur = alarm::keep_marks(&mine, old_obj); // 1.6.0 — 오래된 화면 저장이 알람 차지 표식을 지우지 않게
                for k in [alarm::DONE_KEY, alarm::SNOOZE_DONE_KEY] {
                    if let Some(v) = cur.get(k) {
                        mine.insert(k.to_string(), v.clone());
                    }
                }
                let upd = match old_obj {
                    Some(o) if obj_eq(&without(o, "updated"), &without(&cur, "updated")) => o.get("updated").or(cur.get("updated")).cloned().unwrap_or(Value::Null),
                    _ => jstr(iso_now(now)),
                };
                cur.insert("updated".into(), upd.clone());
                mine.insert("updated".into(), upd);
                Value::Object(cur)
            },
            None,
        )?;
        *t = mine;
        Ok(r)
    }

    pub fn read_raw(&self, tid: &str) -> Option<Vec<u8>> {
        fsio::read_bytes(&self.task_path(tid), false).ok().flatten()
    }

    pub fn load_task(&self, tid: &str) -> Option<Obj> {
        let raw = self.read_raw(tid)?;
        let d = fsio::parse_json(&raw)?;
        check_task_dict(&d, tid).0
    }

    /// 파일 서명(수정 시각 ns, 크기) — 편집창을 연 뒤 다른 곳에서 바뀌었는지 보려고
    pub fn file_sig(&self, tid: &str) -> Option<(u128, u64)> {
        fsio::mtime_size(&self.task_path(tid))
    }

    /// `{파일명: (mtime_ns, size)}` — 폴링 비교용(board.json + tasks/*.json)
    pub fn snapshot(&self) -> BTreeMap<String, (u128, u64)> {
        let mut out = BTreeMap::new();
        if let Some(s) = fsio::mtime_size(&self.board_path) {
            out.insert(BOARD_NAME.to_string(), s);
        }
        if let Ok(rd) = fs::read_dir(&self.tasks_dir) {
            for e in rd.filter_map(Result::ok) {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".json") {
                    if let Some(s) = fsio::mtime_size(&e.path()) {
                        out.insert(format!("{TASKS_DIR}/{n}"), s);
                    }
                }
            }
        }
        out
    }

    /// 새 할 일(저장은 `save_task`)
    pub fn new_task(&self, title: &str, now: NaiveDateTime, o: &NewOpts, rng: &mut dyn super::rng::Rng) -> Obj {
        let board = self.load_board(false).map(|b| b.0).unwrap_or_else(|_| default_board());
        let tasks = self.load_tasks(None).0;
        new_task(title, now, &board, &tasks, o, rng)
    }

    /// `plan_move` 결과를 저장. 실제로 쓴 파일 수.
    #[cfg(test)]
    pub fn apply_orders(&self, tasks: &mut [Obj], orders: &[(String, f64)], now: NaiveDateTime) -> Res<usize> {
        let mut n = 0;
        for (tid, v) in orders {
            let Some(t) = tasks.iter_mut().find(|t| s_of(t, "id") == tid) else { continue };
            let mut t2 = t.clone();
            t2.insert("order".into(), super::jnum(*v));
            if self.save_task(&mut t2, now)? {
                n += 1;
            }
            *t = t2;
        }
        Ok(n)
    }
    /// 되돌리기·다시 하기(원본 `TodoTab._write_tasks`) — 각 할 일을 `want` 상태로(None = 없음 → 휴지통). 지금 파일이 `expect` 와 다르면(다른 곳에서 바뀜)
    /// 그 할 일은 건너뛴다. `(쓴 수, 건너뛴 수)`. 항목은 `(id, want, expect)`.
    pub fn put_tasks(&self, items: &[(String, Option<Obj>, Option<Obj>)], now: NaiveDateTime) -> Res<(usize, usize)> {
        let (mut out, mut skipped): (Vec<Obj>, usize) = (vec![], 0);
        for (tid, want, expect) in items {
            let cur = self.load_task(tid);
            if !task_same(cur.as_ref(), expect.as_ref()) {
                skipped += 1;
                continue;
            }
            match want {
                None => {
                    let Some(c) = cur.filter(|c| !super::is_true(c, "deleted")) else { continue };
                    let mut x = c;
                    x.insert("deleted".into(), Value::Bool(true));
                    out.push(x);
                }
                Some(w) => out.push(w.clone()),
            }
        }
        let n = out.len();
        for mut x in out {
            self.save_task(&mut x, now)?;
        }
        Ok((n, skipped))
    }
}
