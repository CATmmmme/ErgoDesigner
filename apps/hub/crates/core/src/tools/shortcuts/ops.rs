//! 화면이 부르는 편집 한 동작 — `shortcuts_apply` 가 데이터 한 벌에 [`Op`] 하나를 적용한다.
//!
//! 원본은 화면이 데이터를 쥐고 `core.add_item(data, …)` 같은 함수를 직접 불렀다. 여기서는 화면(JS)이 데이터를 쥐고 명령에 `(데이터, 동작)` 을
//! 넘기고, Rust 는 적용한 새 데이터와 돌려줄 값(`ret`)을 돌려준다 — 같은 규칙(mod.rs 의 함수들)을 그대로 부른다.

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use super::pathfn::{self, Flavor};
use super::{
    add_category, add_item, add_paths, delete_category, delete_item, duplicate_item, move_category, move_category_to, move_ids, move_item,
    move_item_to, normalize_columns, normalize_icon, rename_category, set_labels, size_of, update_item, Obj,
};

/// 편집 동작. 직렬화 꼴 `{"op": "add_item", …}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// `size`("작게/보통/크게")·`columns`("자동"/"1"~"8") — 원본 `set_option`.
    SetOption { key: String, value: Value },
    AddItem { ci: Option<usize>, item: Obj, index: Option<usize> },
    UpdateItem { ci: usize, ii: usize, item: Obj, to_ci: Option<usize> },
    DeleteItem { ci: usize, ii: usize },
    DuplicateItem { ci: usize, ii: usize },
    MoveItem { ci: usize, ii: usize, delta: i64 },
    MoveItemTo { ci: usize, ii: usize, cj: usize },
    MoveIds { ids: Vec<String>, cj: usize, before_id: Option<String> },
    MoveCategoryTo { ci: usize, cj: usize },
    AddCategory { name: String },
    RenameCategory { ci: usize, name: String },
    MoveCategory { ci: usize, delta: i64 },
    DeleteCategory { ci: usize },
    SetLabels { keys: Vec<(usize, usize)>, label: Option<String> },
    /// 끌어놓은 경로를 카테고리 끝에 더한다(OS 파일 끌어놓기).
    AddPaths { paths: Vec<String>, ci: Option<usize> },
    /// 항목 아이콘 바꾸기 — `icon` 이 없으면(null) 기본으로.
    SetIcon { ci: usize, ii: usize, icon: Option<Value> },
    /// 아무것도 안 바꾸고 지금 데이터를 저장만 — 되돌리기·다시하기가 스냅샷을 되살릴 때(원본 `_restore`).
    None,
}

fn pos(c: usize, i: usize) -> Value {
    json!({"ci": c, "ii": i})
}

/// 동작 하나를 적용하고 돌려줄 값. 번호가 틀리거나 아무 일도 안 했으면 `null`·0·`false`(원본이 `None`/0 을 돌려주던 자리).
pub fn apply_op(data: &mut Value, op: &Op, flavor: Flavor) -> Value {
    match op {
        Op::SetOption { key, value } => match (key.as_str(), value) {
            ("size", Value::String(s)) if size_of(s).is_some() => {
                data["size"] = value.clone();
                json!(true)
            }
            ("columns", v) => {
                data["columns"] = Value::String(normalize_columns(Some(v)));
                json!(true)
            }
            _ => json!(false),
        },
        Op::AddItem { ci, item, index } => {
            let (c, i) = add_item(data, *ci, item, *index);
            pos(c, i)
        }
        Op::UpdateItem { ci, ii, item, to_ci } => update_item(data, *ci, *ii, item, *to_ci).map_or(Value::Null, |(c, i)| pos(c, i)),
        Op::DeleteItem { ci, ii } => delete_item(data, *ci, *ii).unwrap_or(Value::Null),
        Op::DuplicateItem { ci, ii } => duplicate_item(data, *ci, *ii).map_or(Value::Null, |i| json!(i)),
        Op::MoveItem { ci, ii, delta } => move_item(data, *ci, *ii, *delta).map_or(Value::Null, |i| json!(i)),
        Op::MoveItemTo { ci, ii, cj } => move_item_to(data, *ci, *ii, *cj).map_or(Value::Null, |(c, i)| pos(c, i)),
        Op::MoveIds { ids, cj, before_id } => json!(move_ids(data, ids, *cj, before_id.as_deref())),
        Op::MoveCategoryTo { ci, cj } => json!(move_category_to(data, *ci, *cj)),
        Op::AddCategory { name } => json!(add_category(data, name)),
        Op::RenameCategory { ci, name } => json!(rename_category(data, *ci, name)),
        Op::MoveCategory { ci, delta } => json!(move_category(data, *ci, *delta)),
        Op::DeleteCategory { ci } => delete_category(data, *ci).unwrap_or(Value::Null),
        Op::SetLabels { keys, label } => json!(set_labels(data, keys, label.as_deref())),
        Op::AddPaths { paths, ci } => {
            let (c, n) = add_paths(data, paths, *ci, &|p| Path::new(p).is_dir(), flavor);
            json!({"ci": c, "n": n})
        }
        Op::SetIcon { ci, ii, icon } => {
            let norm = icon.as_ref().and_then(|i| normalize_icon(Some(i)));
            let Some(it) = data
                .get_mut("categories")
                .and_then(Value::as_array_mut)
                .and_then(|c| c.get_mut(*ci))
                .and_then(|c| c.get_mut("items"))
                .and_then(Value::as_array_mut)
                .and_then(|its| its.get_mut(*ii))
                .and_then(Value::as_object_mut)
            else {
                return json!(false);
            };
            match norm {
                Some(v) => {
                    it.insert("icon".into(), v);
                }
                None => {
                    it.shift_remove("icon");
                }
            }
            json!(true)
        }
        Op::None => Value::Null,
    }
}

/// 이 PC 규칙으로 [`apply_op`].
pub fn apply(data: &mut Value, op: &Op) -> Value {
    apply_op(data, op, pathfn::CUR)
}

