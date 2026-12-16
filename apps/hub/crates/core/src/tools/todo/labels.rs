//! 색상 라벨 사용처 — 할 일 몫. 원본: drawbom/core/labeltags.py `_walk`(257줄)의 todo 갈래(할 일 파일·메모판 메모).
//! 사용자 색을 지울 때 "이 색을 쓰는 곳이 N 곳" 을 보이고(`clear` 가 거짓) 한 번에 라벨 없음으로 비운다(`clear` 가 참, 저장).
//! 합계(`Usage`)는 `labeltags::usage`·`clear_usage` 가 바로가기·탭 몫과 합친다.
//!
//! 원본과 다른 점: 원본 `_walk` 는 할 일·메모만 걷는다. 일정·회의 항목도 `label` 을 가지므로(`SCHED_FIELDS`·`MEET_FIELDS`) 여기서는 이 둘도 걷는다 —
//! 걷지 않으면 사용자 색을 지운 뒤에도 일정·회의에 지워진 색 키가 남는다(todo 도구 일이 요청한 것 — `docs/stage3/frame.md`).

use std::path::Path;

use chrono::NaiveDateTime;

use super::schedule::{ItemKind, ItemStore};
use super::store::{default_data_dir, Store};
use super::{notes, s_of, Error, Obj};

/// 이 색 키(`label == key`)를 쓰는 할 일·일정·회의·메모 수. `clear` 면 라벨을 지워 저장한다. 실패하면 어느 몫인지 앞에 적은 오류 글.
pub fn label_usage(key: &str, clear: bool) -> Result<usize, String> {
    label_usage_at(&default_data_dir(), key, clear, chrono::Local::now().naive_local())
}

/// [`label_usage`] 의 자료 자리·시각을 받는 꼴(시험용).
pub fn label_usage_at(dir: &Path, key: &str, clear: bool, now: NaiveDateTime) -> Result<usize, String> {
    let fail = |what: &str, e: Error| format!("{what} 색상 정리에 실패했습니다: {e}");
    let mut n = 0usize;

    // 할 일 — 원본 `st.load_board()` → `load_tasks(board)` → `t.pop("label")` → `save_task(t)`
    let store = Store::new(dir);
    let (board, _warn) = store.load_board(false).map_err(|e| fail("할 일", e))?;
    let (tasks, _warns) = store.load_tasks(Some(&board));
    for mut t in tasks {
        if s_of(&t, "label") == key {
            n += 1;
            if clear {
                t.shift_remove("label");
                store.save_task(&mut t, now).map_err(|e| fail("할 일", e))?;
            }
        }
    }

    // 메모판 메모 — 원본 `notes.save_fields(KIND, dict(item, label=None), ("label",))`(라벨 키를 뺀 모양과 같은 결과)
    let memo = notes::Store::new(dir);
    n += walk_items(&memo.items, key, clear, now).map_err(|e| fail("메모", e))?;

    // 일정·회의(원본에 없는 걷기 — 위 머리말)
    n += walk_items(&ItemStore::new(ItemKind::Sched, dir), key, clear, now).map_err(|e| fail("일정", e))?;
    n += walk_items(&ItemStore::new(ItemKind::Meet, dir), key, clear, now).map_err(|e| fail("회의", e))?;
    Ok(n)
}

fn walk_items(st: &ItemStore, key: &str, clear: bool, now: NaiveDateTime) -> Result<usize, Error> {
    let (items, _warns) = st.load_all();
    let mut n = 0;
    for it in items {
        if s_of(&it, "label") != key {
            continue;
        }
        n += 1;
        if clear {
            let mut cleared: Obj = it;
            cleared.shift_remove("label");
            st.save_fields(&cleared, &["label"], None, now)?;
        }
    }
    Ok(n)
}
