//! JSON 3자 합치기 — 같은 파일을 두 기기가 서로 모르고 고쳤을 때. 기준(마지막으로 맞춘 내용)·내 것·서버 것을 키 단위로 견준다.
//!
//! 기준은 "어느 쪽도 조용히 지지 않는다": 한쪽만 바꾼 키는 그 값을 받고, 양쪽이 같은 키를 **다르게** 바꾼 것만 충돌이다.
//! 충돌 키는 더 나중에 고친 쪽(`updated` 큰 쪽, 같으면 서버 쪽)의 값을 두고, 진 쪽 파일 전체는 호출한 쪽이 충돌 사본으로 남긴다(engine.rs).
//! 충돌 없이 덮을 수 있는 키(기기마다 찍는 표식·시각)는 `SOFT_*` 규칙으로 합친다 — 알람 차지 표식이 기기마다 달라 충돌 사본이 쏟아지지 않게.
//! 회의 줄처럼 `id` 가 있는 객체 목록은 줄 id 별로 합친다(tools/todo/schedule.rs `merge_lines` 와 같은 생각).

use serde_json::{Map, Value};

use crate::tools::todo::fsio::jeq;

/// 더 큰 값을 두는 키(문자열은 사전순 — 시각 글이라 시간순과 같다). `alarm_snooze`(다시 알림 시각)는 기기마다 다르게 정할 수 있어 나중 시각이 서게 한다(R0688 검토 6)
const SOFT_MAX: [&str; 4] = ["updated", "alarm_done", "alarm_snooze", "alarm_snooze_done"];
/// 한쪽이라도 true 면 true — 지운(`deleted`) 항목이 되살아나지 않게
const SOFT_OR: [&str; 1] = ["deleted"];
const MAX_DEPTH: usize = 8;

pub struct Merged {
    pub value: Value,
    /// 양쪽이 다르게 바꿔 한쪽 값을 버린 키(점으로 이은 경로). 비어 있으면 충돌 없음
    pub conflicts: Vec<String>,
}

/// `prefer_local`: 충돌 키에서 내 값을 둘지(true) 서버 값을 둘지(false)
pub fn merge3(base: Option<&Value>, local: &Value, remote: &Value, prefer_local: bool) -> Merged {
    let mut cx = Cx { prefer_local, conflicts: vec![] };
    let value = cx.val("", 0, base, Some(local), Some(remote)).unwrap_or(Value::Null);
    Merged { value, conflicts: cx.conflicts }
}

struct Cx {
    prefer_local: bool,
    conflicts: Vec<String>,
}

fn eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => jeq(x, y),
        _ => false,
    }
}

impl Cx {
    fn pick(&self, l: Option<&Value>, r: Option<&Value>) -> Option<Value> {
        if self.prefer_local { l.cloned() } else { r.cloned() }
    }

    fn val(&mut self, key: &str, depth: usize, b: Option<&Value>, l: Option<&Value>, r: Option<&Value>) -> Option<Value> {
        if eq(l, r) {
            return l.cloned();
        }
        if eq(b, l) {
            return r.cloned();
        }
        if eq(b, r) {
            return l.cloned();
        }
        // 양쪽이 다르게 바꿨다
        match (l, r) {
            (Some(Value::Object(lo)), Some(Value::Object(ro))) if depth < MAX_DEPTH => {
                let empty = Map::new();
                let bo = b.and_then(Value::as_object).unwrap_or(&empty);
                Some(Value::Object(self.obj(key, depth, bo, lo, ro)))
            }
            (Some(Value::Array(la)), Some(Value::Array(ra))) if depth < MAX_DEPTH => {
                let ba: &[Value] = b.and_then(Value::as_array).map_or(&[], Vec::as_slice);
                match merge_by_id(self, key, depth, ba, la, ra) {
                    Some(v) => Some(Value::Array(v)),
                    None => {
                        self.conflicts.push(key.to_string());
                        self.pick(l, r)
                    }
                }
            }
            _ => {
                self.conflicts.push(key.to_string());
                self.pick(l, r)
            }
        }
    }

    fn obj(&mut self, path: &str, depth: usize, b: &Map<String, Value>, l: &Map<String, Value>, r: &Map<String, Value>) -> Map<String, Value> {
        let mut out = Map::new();
        // 서버 쪽 키 순서 먼저, 내 쪽에만 있는 키를 뒤에(저장은 어차피 키 정렬)
        let keys: Vec<&String> = r.keys().chain(l.keys().filter(|k| !r.contains_key(*k))).collect();
        for k in keys {
            let (bv, lv, rv) = (b.get(k), l.get(k), r.get(k));
            let kp = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
            let merged = if depth == 0 && !eq(lv, rv) && !eq(bv, lv) && !eq(bv, rv) {
                soft(k, lv, rv).or_else(|| self.val(&kp, depth + 1, bv, lv, rv))
            } else {
                self.val(&kp, depth + 1, bv, lv, rv)
            };
            if let Some(v) = merged {
                out.insert(k.clone(), v);
            }
        }
        out
    }
}

fn soft(key: &str, l: Option<&Value>, r: Option<&Value>) -> Option<Value> {
    let (l, r) = (l?, r?);
    if SOFT_MAX.contains(&key) {
        return match (l, r) {
            (Value::String(a), Value::String(b)) => Some(if a >= b { l } else { r }.clone()),
            (Value::Number(a), Value::Number(b)) => Some(if a.as_f64()? >= b.as_f64()? { l } else { r }.clone()),
            _ => None,
        };
    }
    if SOFT_OR.contains(&key) {
        if let (Value::Bool(a), Value::Bool(b)) = (l, r) {
            return Some(Value::Bool(*a || *b));
        }
    }
    None
}

fn id_of(v: &Value) -> Option<&str> {
    v.as_object()?.get("id")?.as_str()
}

/// 목록이 모두 `id` 가 있는 객체(중복 없음)일 때만 줄 id 별 합치기. 아니면 None(통째로 충돌)
fn merge_by_id(cx: &mut Cx, key: &str, depth: usize, b: &[Value], l: &[Value], r: &[Value]) -> Option<Vec<Value>> {
    let keyed = |a: &[Value]| -> Option<Vec<(String, Value)>> {
        let mut seen = std::collections::BTreeSet::new();
        a.iter().map(|v| id_of(v).filter(|i| seen.insert(i.to_string())).map(|i| (i.to_string(), v.clone()))).collect()
    };
    let (bk, lk, rk) = (keyed(b)?, keyed(l)?, keyed(r)?);
    let find = |a: &[(String, Value)], id: &str| a.iter().find(|(i, _)| i == id).map(|(_, v)| v.clone());
    let mut out = vec![];
    for (id, rv) in &rk {
        let (bv, lv) = (find(&bk, id), find(&lk, id));
        match (lv, &bv) {
            (Some(lv), _) => out.extend(cx.val(&format!("{key}[{id}]"), depth + 1, bv.as_ref(), Some(&lv), Some(rv))),
            (None, Some(bv)) if jeq(bv, rv) => {} // 내가 지웠고 서버는 그대로 — 지운다
            (None, Some(_)) => {
                // 내가 지웠는데 서버가 고쳤다 — 고친 쪽을 남긴다(잃지 않게)
                cx.conflicts.push(format!("{key}[{id}]"));
                out.push(rv.clone());
            }
            (None, None) => out.push(rv.clone()), // 서버에서 새로 생긴 줄
        }
    }
    for (id, lv) in &lk {
        if rk.iter().any(|(i, _)| i == id) {
            continue;
        }
        match find(&bk, id) {
            Some(bv) if jeq(&bv, lv) => {} // 서버가 지웠고 나는 그대로 — 지운다
            Some(_) => {
                cx.conflicts.push(format!("{key}[{id}]"));
                out.push(lv.clone());
            }
            None => out.push(lv.clone()), // 내가 새로 만든 줄
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn m(b: Value, l: Value, r: Value, pl: bool) -> Merged {
        merge3(Some(&b), &l, &r, pl)
    }

    #[test]
    fn disjoint_edits_merge_without_conflict() {
        let b = json!({"title": "a", "status": "todo", "memo": "x", "updated": "2026-11-24T10:00:00"});
        let l = json!({"title": "새 제목", "status": "todo", "memo": "x", "updated": "2026-11-24T10:05:00"});
        let r = json!({"title": "a", "status": "doing", "memo": "x", "updated": "2026-11-24T10:03:00"});
        let g = m(b, l, r, true);
        assert!(g.conflicts.is_empty(), "{:?}", g.conflicts);
        assert_eq!(g.value, json!({"title": "새 제목", "status": "doing", "memo": "x", "updated": "2026-11-24T10:05:00"}));
    }

    #[test]
    fn same_key_different_values_is_a_conflict_winner_by_preference() {
        let b = json!({"title": "a", "n": 1});
        let g = m(b.clone(), json!({"title": "L", "n": 1}), json!({"title": "R", "n": 1}), true);
        assert_eq!((g.conflicts.clone(), g.value), (vec!["title".to_string()], json!({"title": "L", "n": 1})));
        let g = m(b, json!({"title": "L", "n": 1}), json!({"title": "R", "n": 1}), false);
        assert_eq!(g.value["title"], "R");
    }

    #[test]
    fn identical_edits_and_number_forms_are_not_conflicts() {
        let g = m(json!({"n": 1000, "t": "a"}), json!({"n": 1000.0, "t": "z"}), json!({"n": 1000, "t": "z"}), true);
        assert!(g.conflicts.is_empty());
    }

    #[test]
    fn soft_marks_merge_without_conflict_and_deleted_stays_deleted() {
        let b = json!({"alarm_done": "2026-11-24T09:00", "updated": "1", "deleted": false});
        let l = json!({"alarm_done": "2026-11-24T09:30", "updated": "3", "deleted": true});
        let r = json!({"alarm_done": "2026-11-24T09:15", "updated": "2", "deleted": false, "memo": "m"});
        let g = m(b, l, r, false);
        assert!(g.conflicts.is_empty(), "{:?}", g.conflicts);
        assert_eq!(g.value["alarm_done"], "2026-11-24T09:30");
        assert_eq!(g.value["updated"], "3");
        assert_eq!(g.value["deleted"], true);
        assert_eq!(g.value["memo"], "m");
        // 한쪽만 지웠다 되살린 것은 그대로 받는다(기준이 true 이고 서버만 false 로 바꾼 경우)
        let g = m(json!({"deleted": true}), json!({"deleted": true}), json!({"deleted": false}), true);
        assert_eq!(g.value["deleted"], false);
    }

    /// 검토 6 — 다시 알림 시각(`alarm_snooze`)을 두 기기가 다르게 정해도 충돌이 아니다(나중 시각이 선다) — 같은 알람이 충돌 사본을 만들지 않게
    #[test]
    fn alarm_snooze_merges_by_the_later_time_without_conflict() {
        let b = json!({"alarm_snooze": "2026-11-24T09:00:00"});
        let g = m(b, json!({"alarm_snooze": "2026-11-24T09:10:00"}), json!({"alarm_snooze": "2026-11-24T09:20:00"}), true);
        assert!(g.conflicts.is_empty(), "{:?}", g.conflicts);
        assert_eq!(g.value["alarm_snooze"], "2026-11-24T09:20:00");
    }

    #[test]
    fn removal_vs_edit_of_a_key_is_a_conflict_and_keeps_the_edit_when_preferred() {
        let g = m(json!({"a": 1, "b": 2}), json!({"a": 1}), json!({"a": 1, "b": 3}), false);
        assert_eq!(g.conflicts, vec!["b".to_string()]);
        assert_eq!(g.value, json!({"a": 1, "b": 3}));
        // 한쪽만 지운 키는 지워진다
        let g = m(json!({"a": 1, "b": 2}), json!({"a": 1}), json!({"a": 1, "b": 2}), false);
        assert!(g.conflicts.is_empty());
        assert_eq!(g.value, json!({"a": 1}));
    }

    #[test]
    fn nested_objects_merge_per_key() {
        let b = json!({"desk": {"x": 1, "y": 1}});
        let g = m(b, json!({"desk": {"x": 5, "y": 1}}), json!({"desk": {"x": 1, "y": 9}}), true);
        assert!(g.conflicts.is_empty());
        assert_eq!(g.value, json!({"desk": {"x": 5, "y": 9}}));
    }

    #[test]
    fn lines_merge_by_id_keep_both_sides_additions() {
        let ln = |i: &str, t: &str| json!({"id": i, "text": t});
        let b = json!({"lines": [ln("l1", "a"), ln("l2", "b")]});
        let l = json!({"lines": [ln("l1", "a2"), ln("l2", "b"), ln("l3", "내가 더함")]});
        let r = json!({"lines": [ln("l1", "a"), ln("l2", "b2"), ln("l4", "서버가 더함")]});
        let g = m(b, l, r, true);
        assert!(g.conflicts.is_empty(), "{:?}", g.conflicts);
        assert_eq!(g.value["lines"], json!([ln("l1", "a2"), ln("l2", "b2"), ln("l4", "서버가 더함"), ln("l3", "내가 더함")]));
    }

    /// 할 일의 앱 사이 링크 붙임(`links`, R0726 연동 2단계) — 두 기기가 따로 붙여도 둘 다 남고, 한쪽이 뗀 줄은 떨어지고, 같은 줄을 둘 다 다르게 고쳐야 충돌이다
    #[test]
    fn task_links_merge_by_id_both_devices_attachments_survive() {
        let ln = |i: &str, t: &str| json!({"id": i, "uri": format!("ergo://note/{i}.md"), "title": t, "added": "2026-12-05T09:00:00"});
        let b = json!({"title": "a", "links": [ln("la", "A"), ln("lb", "B")]});
        let l = json!({"title": "a", "links": [ln("la", "A"), ln("lb", "B"), ln("lc", "내 기기")]});
        let r = json!({"title": "a", "links": [ln("la", "A"), ln("ld", "다른 기기")]}); // 다른 기기는 lb 를 떼고 ld 를 붙였다
        let g = m(b, l, r, true);
        assert!(g.conflicts.is_empty(), "{:?}", g.conflicts);
        let ids: Vec<&str> = g.value["links"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["la", "ld", "lc"]);
        // 기준에 붙임이 없던 할 일(옛 판이 쓴 파일)에 한쪽만 처음 붙여도 충돌 없이 산다
        let g = m(json!({"title": "a"}), json!({"title": "a", "links": [ln("le", "E")]}), json!({"title": "a"}), true);
        assert!(g.conflicts.is_empty() && g.value["links"] == json!([ln("le", "E")]), "{:?}", g.value);
    }

    /// 마지막 붙임을 뗀 쪽은 키를 지우지 않고 빈 목록 `[]` 로 둔다 — 그래야 줄 id 별로 합쳐져 다른 기기가 그사이 붙인 줄이 산다(키가 없으면 통째 충돌)
    #[test]
    fn removing_the_last_attachment_as_an_empty_list_keeps_the_other_devices_new_one() {
        let ln = |i: &str| json!({"id": i, "uri": format!("ergo://note/{i}.md"), "title": i, "added": "2026-12-05T09:00:00"});
        let b = json!({"title": "a", "links": [ln("la")]});
        let l = json!({"title": "a", "links": []}); // 내 기기: 마지막 la 를 뗐다
        let r = json!({"title": "a", "links": [ln("la"), ln("lb")]}); // 다른 기기: lb 를 더 붙였다
        let g = m(b, l, r, true);
        assert!(g.conflicts.is_empty(), "{:?}", g.conflicts);
        assert_eq!(g.value["links"], json!([ln("lb")]));
    }

    /// 판이 다른 두 기기(새 판 `[]`·옛 판 키 없음)는 충돌 사본을 남긴다 — '키 없음 = `[]`' 로 보면 기준 `[x]`·내 쪽 키 없음·서버 `[x,y]` 에서 y 가 조용히 사라지므로, 자료를 잃지 않는 충돌 쪽을 고른다(결함 찾기 3회차)
    #[test]
    fn missing_links_key_against_an_empty_list_is_a_conflict_not_a_silent_loss() {
        let ln = |i: &str| json!({"id": i, "uri": format!("ergo://note/{i}.md"), "title": i, "added": "2026-12-05T09:00:00"});
        let b = json!({"title": "a", "links": [ln("lx")]});
        let l = json!({"title": "a"}); // 옛 판: links 키를 모른 채 저장해 키가 없다
        let r = json!({"title": "a", "links": [ln("lx"), ln("ly")]}); // 서버: ly 를 더 붙였다
        let g = m(b.clone(), l, r.clone(), true);
        assert_eq!(g.conflicts, vec!["links".to_string()], "충돌로 남는다");
        // 키 없음 ↔ `[]`(새 판이 비움)도 마찬가지
        let g = m(b, json!({"title": "a"}), json!({"title": "a", "links": []}), false);
        assert_eq!(g.conflicts, vec!["links".to_string()]);
    }

    #[test]
    fn lines_deleted_on_one_side_edited_on_other_keeps_the_edit() {
        let ln = |i: &str, t: &str| json!({"id": i, "text": t});
        let b = json!({"lines": [ln("l1", "a"), ln("l2", "b")]});
        let l = json!({"lines": [ln("l2", "b")]}); // 내가 l1 을 지움
        let r = json!({"lines": [ln("l1", "a-고침"), ln("l2", "b")]}); // 서버가 l1 을 고침
        let g = m(b.clone(), l, r, true);
        assert_eq!(g.conflicts, vec!["lines[l1]".to_string()]);
        assert_eq!(g.value["lines"], json!([ln("l1", "a-고침"), ln("l2", "b")]));
        // 한쪽만 지우면 지워진다
        let g = m(b, json!({"lines": [ln("l2", "b")]}), json!({"lines": [ln("l1", "a"), ln("l2", "b"), ln("l9", "n")]}), true);
        assert!(g.conflicts.is_empty());
        assert_eq!(g.value["lines"], json!([ln("l2", "b"), ln("l9", "n")]));
    }

    #[test]
    fn arrays_without_ids_conflict_as_a_whole() {
        let g = m(json!({"links": ["a"]}), json!({"links": ["a", "b"]}), json!({"links": ["a", "c"]}), false);
        assert_eq!(g.conflicts, vec!["links".to_string()]);
        assert_eq!(g.value["links"], json!(["a", "c"]));
    }

    #[test]
    fn no_base_means_every_differing_key_conflicts_but_one_sided_keys_are_kept() {
        let g = merge3(None, &json!({"a": 1, "only_l": 1}), &json!({"a": 2, "only_r": 2}), true);
        assert_eq!(g.conflicts, vec!["a".to_string()]);
        assert_eq!(g.value, json!({"a": 1, "only_r": 2, "only_l": 1}));
    }
}
