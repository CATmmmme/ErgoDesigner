//! 도면 검색 자동 색인 — 매일 09:00·17:00(이 PC 로컬 시각)에 경로색인을 다시 만들지 판단한다(화면 없음). 원본: core/auto_index.py.
//!
//! * 칸(slot): 하루 두 시각 [`SLOTS`]. [`last_slot`] = 지금 이전(같음 포함)의 가장 최근 칸 — 오전 9시 전이면 어제 17:00.
//! * 판단([`due`]): 끄기 설정이면 없음. 색인 만든 시각이 그 칸 이후면 없음. 이 프로세스가 그 칸을 이미 처리했으면 없음. 아니면 그 칸.
//!   앱이 그 시각에 꺼져 있었으면 켤 때 같은 판단으로 한 번 훑는다(놓친 칸).
//! * 조정([`claim`]): 같은 색인을 DrawBOM·DrawBOM_filer 가 같이 쓴다. 칸마다 색인 폴더에 `auto_YYYYMMDD-HHMM.claim` 을
//!   **배타 생성**(`create_new` = `O_CREAT|O_EXCL`)한 쪽만 훑는다. 한 칸은 한 번만. 지난 칸의 claim 파일은 새 칸을 잡을 때 치운다.
//! * 시계: [`CHECK_SEC`] 마다 확인. 설정: `drawing_index` 섹션 `auto_index`(참/거짓, 기본 참) — FILER 와 같이 쓰는 모양이라 그대로 둔다.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde_json::Value;

use super::search::parse_time;
use crate::settings;

pub const SECTION: &str = "drawing_index";
pub const KEY: &str = "auto_index";
pub const DEFAULT_ON: bool = true;
/// 이 PC 로컬 시각(시, 분) — 고정
pub const SLOTS: [(u32, u32); 2] = [(9, 0), (17, 0)];
pub const CHECK_SEC: f64 = 30.0;
pub const FIRST_CHECK_SEC: f64 = 10.0;
pub const CLAIM_PREFIX: &str = "auto_";
pub const CLAIM_SUFFIX: &str = ".claim";
pub const SLOT_FMT: &str = "%Y%m%d-%H%M";
pub const TIME_FMT: &str = "%Y-%m-%d %H:%M:%S";
pub const LABEL: &str = "자동 경로색인 (매일 09:00·17:00 — 켜져 있는 동안, 꺼져 있었으면 켤 때 한 번)";

fn slot_at(d: NaiveDate, h: u32, m: u32) -> NaiveDateTime {
    d.and_hms_opt(h, m, 0).expect("고정 칸 시각")
}

/// `now` 이전(같음 포함)의 가장 최근 칸.
pub fn last_slot(now: NaiveDateTime) -> NaiveDateTime {
    let mut best: Option<NaiveDateTime> = None;
    for back in 0..2 {
        let d = (now - Duration::days(back)).date();
        for (h, m) in SLOTS {
            let t = slot_at(d, h, m);
            if t <= now && best.map(|b| t > b).unwrap_or(true) {
                best = Some(t);
            }
        }
        if let Some(b) = best {
            return b;
        }
    }
    best.unwrap_or(now)
}

pub fn slot_key(slot: NaiveDateTime) -> String {
    slot.format(SLOT_FMT).to_string()
}

/// 지금 훑어야 할 칸 또는 None. `created_at` = 색인 만든 시각(없거나 못 읽으면 옛것), `done_slot` = 이 프로세스가 이미 처리한 칸.
pub fn due(now: NaiveDateTime, created_at: &str, enabled: bool, done_slot: Option<NaiveDateTime>) -> Option<NaiveDateTime> {
    if !enabled {
        return None;
    }
    let slot = last_slot(now);
    if done_slot == Some(slot) {
        return None;
    }
    if let Some(c) = parse_time(created_at) {
        if c >= slot {
            return None;
        }
    }
    Some(slot)
}

pub fn claim_path(folder: &Path, slot: NaiveDateTime) -> PathBuf {
    folder.join(format!("{CLAIM_PREFIX}{}{CLAIM_SUFFIX}", slot_key(slot)))
}

/// 이 칸을 이 프로세스가 맡는다 — 배타 생성에 이기면 참. 폴더를 만들 수 없거나 쓸 수 없으면 거짓(누가 맡았는지 모를 때 겹치지 않게).
pub fn claim(folder: &Path, slot: NaiveDateTime, now: Option<NaiveDateTime>) -> bool {
    let p = claim_path(folder, slot);
    if fs::create_dir_all(folder).is_err() {
        return false;
    }
    let Ok(mut f) = fs::OpenOptions::new().write(true).create_new(true).open(&p) else { return false };
    let at = now.unwrap_or_else(|| chrono::Local::now().naive_local());
    let _ = f.write_all(format!("pid={} at={}\n", std::process::id(), at.format(TIME_FMT)).as_bytes());
    drop(f);
    prune(folder, slot);
    true
}

/// `keep` 보다 옛 칸의 claim 파일을 치운다(이 모듈이 만든 이름만). 치운 수.
pub fn prune(folder: &Path, keep: NaiveDateTime) -> usize {
    let k = slot_key(keep);
    let Ok(rd) = fs::read_dir(folder) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().into_owned();
        let Some(name) = fname.strip_prefix(CLAIM_PREFIX).and_then(|s| s.strip_suffix(CLAIM_SUFFIX)) else { continue };
        if NaiveDateTime::parse_from_str(name, SLOT_FMT).is_err() {
            continue;
        }
        if name < k.as_str() && fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

pub fn enabled_from(sec: &Value) -> bool {
    sec.get(KEY).and_then(|v| v.as_bool()).unwrap_or(DEFAULT_ON)
}

pub fn load_enabled(path: Option<&Path>) -> bool {
    enabled_from(&settings::get_section(SECTION, path))
}

pub fn save_enabled(on: bool, path: Option<&Path>) -> Result<(), settings::Error> {
    settings::update_section(SECTION, &serde_json::json!({ KEY: on }), path).map(|_| ())
}

/// 주기 확인 상태(화면 없음). 화면이 [`CHECK_SEC`] 마다 `poll` 을 부른다. 훑는 중이면 건너뛴다. 다른 쪽이 그 칸을 이미 잡았으면
/// 처리한 것으로 적어 두고 다시 보지 않는다.
#[derive(Default)]
pub struct Scheduler {
    pub done_slot: Option<NaiveDateTime>,
}

impl Scheduler {
    pub fn poll(&mut self, now: NaiveDateTime, created_at: &str, enabled: bool, busy: bool, folder: &Path) -> Option<NaiveDateTime> {
        let slot = due(now, created_at, enabled, self.done_slot)?;
        if busy {
            return None;
        }
        self.done_slot = Some(slot);
        if !claim(folder, slot, Some(now)) {
            return None;
        }
        Some(slot)
    }
}
