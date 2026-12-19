//! 달력 네 칸(달력·날짜 없음·메모판·그날 목록)의 분할 나무·접기·끌어 놓기 계산 — 원본 ui/tabs/calendar_layout.py 의 순수 함수
//! (`ratio`·`split`·`default_tree`·`leaves`·`normalize`·`remove`·`dock`·`drop_edge`·`drop_rect`·`rectangles`)와
//! ui/widgets.py 의 `norm_ratio`·`split_px`·`drag_ratio`. 화면(web/js/tools/todo/layout.js)은 이 결과로 칸을 놓기만 한다.
//! 나무: 잎 = 칸 이름 문자열, 가지 = `{axis: "h"|"v", a, b, ratio}`(`v` = 좌우로 나눔, `h` = 위아래로 나눔).

use serde_json::{json, Map, Value};

use super::Obj;

/// 칸 이름과 제목 — 원본 `TITLES`
pub const TITLES: [(&str, &str); 4] = [("calendar", "달력"), ("undated", "날짜 없음"), ("notes", "메모판"), ("day", "그날 목록")];
/// 설정 섹션 키 — 원본 `KEY`
pub const KEY: &str = "calendar_layout";
/// 숨길 수 있는 칸(사용자 2026-12-18 "메모판 숨기기"). 나머지 셋은 늘 보여 칸이 하나도 안 남는 일이 없다
pub const HIDEABLE: [&str; 1] = ["notes"];

fn is_title(s: &str) -> bool {
    TITLES.iter().any(|(k, _)| *k == s)
}

/// 원본 `calendar_layout.ratio` — 숫자(참·무한대 아님)면 0.1~0.9 로, 아니면 0.5
pub fn ratio(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()).map(|f| f.clamp(0.1, 0.9)).unwrap_or(0.5),
        _ => 0.5,
    }
}

/// 원본 `widgets.norm_ratio` — lo~hi 로 묶고 소수 넷째 자리. 숫자가 아니면 None
pub fn norm_ratio(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let f = v?.as_f64().filter(|f| !f.is_nan())?;
    let x = f.clamp(lo, hi);
    Some((x * 10000.0).round() / 10000.0)
}

/// 원본 `widgets.split_px` — 나눌 길이에서 첫 칸 길이. 두 칸 최소를 지키고 둘 다 못 지키면 비율대로
pub fn split_px(avail: f64, ratio: f64, min_a: i64, min_b: i64) -> i64 {
    let avail = avail.max(0.0) as i64;
    let a = py_round(avail as f64 * ratio);
    if min_a + min_b <= avail {
        min_a.max((avail - min_b).min(a))
    } else {
        0.max(avail.min(a))
    }
}

/// 파이썬 `round`(은행가 반올림)
fn py_round(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i64) % 2 != 0 {
        (r - x.signum()) as i64
    } else {
        r as i64
    }
}

/// 원본 `widgets.drag_ratio` — 경계를 `delta` px 끈 뒤의 비율. 나눌 길이를 모르면 None
pub fn drag_ratio(start_a: f64, delta: f64, avail: f64, min_a: i64, min_b: i64, lo: f64, hi: f64) -> Option<f64> {
    if avail <= 0.0 {
        return None;
    }
    let mut a = start_a + delta;
    if (min_a + min_b) as f64 <= avail {
        a = (min_a as f64).max((avail - min_b as f64).min(a));
    }
    norm_ratio(Some(&json!(a / avail)), lo, hi)
}

/// 원본 `split`
pub fn split(axis: &str, a: Value, b: Value, value: Option<&Value>) -> Value {
    json!({"axis": axis, "a": a, "b": b, "ratio": ratio(value)})
}

fn f(v: f64) -> Value {
    json!(v)
}

/// 원본 `default_tree` — 달력/(날짜 없음|메모판) 가 위, 그날 목록이 아래(좌우: `v`)
pub fn default_tree(legacy: Option<f64>, day_ratio: f64) -> Value {
    let un = split("h", json!("undated"), json!("notes"), legacy.map(f).as_ref());
    let left = split("v", json!("calendar"), un, Some(&f(0.7)));
    split("v", left, json!("day"), Some(&f(day_ratio)))
}

/// 원본 `leaves` — 왼쪽 먼저 잎 이름들
pub fn leaves(tree: &Value) -> Vec<String> {
    match tree {
        Value::String(s) => vec![s.clone()],
        Value::Object(_) => {
            let mut v = leaves(&tree["a"]);
            v.extend(leaves(&tree["b"]));
            v
        }
        _ => vec![], // null·숫자 같은 깨진 값은 잎이 없다(되풀이로 끝없이 내려가지 않게)
    }
}

fn default_state(legacy: Option<f64>, day_ratio: f64, hidden: Vec<String>) -> Value {
    json!({"tree": default_tree(legacy, day_ratio), "collapsed": [], "hidden": hidden})
}

/// 저장된 `hidden` — 숨길 수 있는 칸 이름만, 정렬·중복 없이. 배열이 아니면 빈 목록
fn saved_hidden(value: Option<&Value>) -> Vec<String> {
    let mut hidden: Vec<String> = match value.and_then(|v| v.get("hidden")) {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).filter(|s| HIDEABLE.contains(s)).map(str::to_string).collect(),
        _ => vec![],
    };
    hidden.sort();
    hidden.dedup();
    hidden
}

/// 원본 `normalize` — 저장된 값 → `{tree, collapsed, hidden}`. 틀리면(없음·깊이 3 초과·칸 중복/누락) 기본 배치(숨긴 칸은 그대로 둔다)
pub fn normalize(value: Option<&Value>, legacy: Option<f64>, day_ratio: f64) -> Value {
    fn node(v: Option<&Value>, depth: u32) -> Option<Value> {
        let v = v?;
        if let Some(s) = v.as_str() {
            return is_title(s).then(|| json!(s));
        }
        let o = v.as_object()?;
        let axis = o.get("axis")?.as_str().filter(|a| *a == "h" || *a == "v")?;
        if depth > 3 {
            return None;
        }
        let (a, b) = (node(o.get("a"), depth + 1)?, node(o.get("b"), depth + 1)?);
        Some(split(axis, a, b, o.get("ratio")))
    }
    let Some(tree) = value.and_then(|v| v.get("tree")).and_then(|t| node(Some(t), 0)) else { return default_state(legacy, day_ratio, saved_hidden(value)) };
    let mut ls = leaves(&tree);
    ls.sort();
    let mut want: Vec<String> = TITLES.iter().map(|(k, _)| k.to_string()).collect();
    want.sort();
    if ls != want {
        return default_state(legacy, day_ratio, saved_hidden(value));
    }
    let mut closed: Vec<String> = match value.and_then(|v| v.get("collapsed")) {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).filter(|s| is_title(s)).map(str::to_string).collect(),
        _ => vec![],
    };
    closed.sort();
    closed.dedup();
    json!({"tree": tree, "collapsed": closed, "hidden": saved_hidden(value)})
}

/// 원본 `remove` — 잎 `key` 를 뺀 나무(비면 None)
pub fn remove(tree: &Value, key: &str) -> Option<Value> {
    if let Some(s) = tree.as_str() {
        return (s != key).then(|| tree.clone());
    }
    if !tree.is_object() {
        return None; // null·깨진 값은 잎이 없다 — 없으면 `tree["a"]` 가 다시 null 이라 끝없이 되풀이한다
    }
    let (a, b) = (remove(&tree["a"], key), remove(&tree["b"], key));
    match (a, b) {
        (None, b) => b,
        (a, None) => a,
        (Some(a), Some(b)) => {
            let mut o = tree.as_object().cloned().unwrap_or_default();
            o.insert("a".into(), a);
            o.insert("b".into(), b);
            Some(Value::Object(o))
        }
    }
}

/// 원본 `dock` — `source` 칸을 `target` 칸의 `edge`(left|right|top|bottom) 쪽에 붙인 새 나무. 안 맞으면 그대로
pub fn dock(tree: &Value, source: &str, target: &str, edge: &str) -> Value {
    let ls = leaves(tree);
    if source == target || !ls.iter().any(|l| l == source) || !ls.iter().any(|l| l == target) || !["left", "right", "top", "bottom"].contains(&edge) {
        return tree.clone();
    }
    let Some(root) = remove(tree, source) else { return tree.clone() };
    let axis = if edge == "left" || edge == "right" { "v" } else { "h" };
    let (s, t) = (json!(source), json!(target));
    let replacement = if edge == "left" || edge == "top" { split(axis, s, t, None) } else { split(axis, t, s, None) };
    fn insert(n: &Value, target: &str, rep: &Value) -> Value {
        if let Some(s) = n.as_str() {
            return if s == target { rep.clone() } else { n.clone() };
        }
        let mut o: Obj = n.as_object().cloned().unwrap_or_default();
        let (a, b) = (insert(&n["a"], target, rep), insert(&n["b"], target, rep));
        o.insert("a".into(), a);
        o.insert("b".into(), b);
        Value::Object(o)
    }
    insert(&root, target, &replacement)
}

pub type Rect = (f64, f64, f64, f64);

/// 원본 `drop_edge` — 칸 안 `pos` 가 어느 가장자리 4분의 1 띠에 있나(밖이거나 가운데면 None)
pub fn drop_edge(rect: Rect, pos: (f64, f64)) -> Option<&'static str> {
    let (x, y, w, h) = rect;
    if !(x <= pos.0 && pos.0 <= x + w) || !(y <= pos.1 && pos.1 <= y + h) {
        return None;
    }
    let d = [((pos.0 - x) / w.max(1.0), "left"), ((x + w - pos.0) / w.max(1.0), "right"), ((pos.1 - y) / h.max(1.0), "top"), ((y + h - pos.1) / h.max(1.0), "bottom")];
    let (dist, edge) = d.iter().copied().fold(d[0], |m, c| if c.0 < m.0 { c } else { m });
    (dist <= 0.25).then_some(edge)
}

/// 원본 `drop_rect` — 놓을 때 새로 차지할 절반
pub fn drop_rect(rect: Rect, edge: &str) -> Rect {
    let (x, y, w, h) = rect;
    match edge {
        "left" => (x, y, w / 2.0, h),
        "right" => (x + w / 2.0, y, w / 2.0, h),
        "top" => (x, y, w, h / 2.0),
        _ => (x, y + h / 2.0, w, h / 2.0),
    }
}

/// 경계 막대 하나 — 원본 `bars[path] = (bar, axis, avail, node, shown)`
pub struct Bar {
    pub path: String,
    pub rect: Rect,
    pub axis: String,
    pub avail: i64,
    pub ratio: f64,
    pub shown: bool,
}

/// 원본 `rectangles` — 칸마다 (x, y, w, h) 와 경계 막대. 모두 접힌 가지는 머리 높이만 차지(원래 방향·비율은 펼칠 때 복원).
/// 숨긴 칸(`hidden`)은 나무에서 빼고 놓는다 — 그 칸은 사각형이 없고 남은 칸이 자리를 채운다(나무 자체는 그대로라 보이면 옛 자리로 돌아온다)
pub fn rectangles(tree: &Value, closed: &[String], hidden: &[String], rect: Rect, header: f64, gap: f64) -> (Vec<(String, Rect)>, Vec<Bar>) {
    let shown;
    let tree = if hidden.is_empty() {
        tree
    } else {
        let Some(t) = hidden.iter().try_fold(tree.clone(), |t, k| remove(&t, k)) else { return (vec![], vec![]) };
        shown = t;
        &shown
    };
    let mut out: Vec<(String, Rect)> = vec![];
    let mut bars: Vec<Bar> = vec![];
    fn all_closed(n: &Value, closed: &[String]) -> bool {
        leaves(n).iter().all(|k| closed.contains(k))
    }
    #[allow(clippy::too_many_arguments)]
    fn walk(n: &Value, r: Rect, path: &str, closed: &[String], header: f64, gap: f64, out: &mut Vec<(String, Rect)>, bars: &mut Vec<Bar>) {
        if let Some(s) = n.as_str() {
            out.push((s.to_string(), r));
            return;
        }
        if !n.is_object() {
            return; // 화면이 아직 나무를 못 읽은 채(null)·깨진 값으로 부르면 끝낸다 — 없으면 `n["a"]` 가 다시 null 이라 끝없이 되풀이한다
        }
        let (x, y, w, h) = r;
        let (ca, cb) = (all_closed(&n["a"], closed), all_closed(&n["b"], closed));
        let axis = if ca || cb { "h" } else { n["axis"].as_str().unwrap_or("v") };
        let avail = ((if axis == "v" { w } else { h }) - gap).max(0.0);
        let folded = |branch: &Value| -> f64 {
            let c = leaves(branch).len() as f64;
            c * header + (c - 1.0) * gap
        };
        let ratio_v = n["ratio"].as_f64().unwrap_or(0.5);
        let a = if ca {
            avail.min(folded(&n["a"]))
        } else if cb {
            (avail - folded(&n["b"])).max(0.0)
        } else {
            split_px(avail, ratio_v, 80, 80) as f64
        };
        let mut b = (avail - a).max(0.0);
        if ca && cb {
            b = b.min(folded(&n["b"]));
        }
        let (ra, rb, bar) = if axis == "v" { ((x, y, a, h), (x + a + gap, y, b, h), (x + a, y, gap, h)) } else { ((x, y, w, a), (x, y + a + gap, w, b), (x, y + a, w, gap)) };
        bars.push(Bar { path: path.to_string(), rect: bar, axis: axis.to_string(), avail: avail as i64, ratio: ratio_v, shown: !(ca || cb) });
        walk(&n["a"], ra, &format!("{path}a"), closed, header, gap, out, bars);
        walk(&n["b"], rb, &format!("{path}b"), closed, header, gap, out, bars);
    }
    walk(tree, rect, "", closed, header, gap, &mut out, &mut bars);
    (out, bars)
}

fn rect_json(r: Rect) -> Value {
    json!([r.0, r.1, r.2, r.3])
}

fn rect_of(v: &Value) -> Option<Rect> {
    let a = v.as_array()?;
    let g = |i: usize| a.get(i).and_then(Value::as_f64);
    Some((g(0)?, g(1)?, g(2)?, g(3)?))
}

/// 화면용 한 묶음 — 칸 사각형·경계 막대(`api::layout_rects`). 숨긴 칸은 `rects` 에 없다
pub fn rects_value(tree: &Value, closed: &[String], hidden: &[String], w: f64, h: f64, header: f64, gap: f64) -> Value {
    let (rs, bars) = rectangles(tree, closed, hidden, (0.0, 0.0, w, h), header, gap);
    let mut rects = Map::new();
    for (k, r) in rs {
        rects.insert(k, rect_json(r));
    }
    let bars: Vec<Value> = bars.iter().map(|b| json!({"path": b.path, "rect": rect_json(b.rect), "axis": b.axis, "avail": b.avail, "ratio": b.ratio, "shown": b.shown})).collect();
    json!({"rects": rects, "bars": bars})
}

/// 칸 머리를 끌어 가는 동안 마우스 아래 놓을 자리 — `{key, edge, rect}` 또는 null. 끄는 칸 자신은 건너뜀(원본 `CalendarLayout.tick`)
pub fn drop_target(rects: &Value, source: &str, pos: (f64, f64)) -> Value {
    for (key, r) in rects.as_object().into_iter().flatten() {
        let Some(r) = rect_of(r) else { continue };
        if let Some(edge) = drop_edge(r, pos) {
            if key != source {
                return json!({"key": key, "edge": edge, "rect": rect_json(drop_rect(r, edge))});
            }
        }
    }
    Value::Null
}

#[cfg(test)]
mod tests {
    //! 원본 tests/test_drawbom_v1210_layout.py 와 같은 입력·기대값
    use super::*;
    const RATIO_LO: f64 = 0.05; // widgets.RATIO_LO
    const RATIO_HI: f64 = 0.95; // widgets.RATIO_HI

    fn titles() -> Vec<String> {
        let mut v: Vec<String> = TITLES.iter().map(|(k, _)| k.to_string()).collect();
        v.sort();
        v
    }

    #[test]
    fn rectangles_of_a_missing_tree_is_empty_not_endless() {
        let (rects, bars) = rectangles(&Value::Null, &[], &[], (0.0, 0.0, 100.0, 100.0), 36.0, 6.0);
        assert!(rects.is_empty() && bars.is_empty());
        let (rects, _) = rectangles(&json!({"axis": "v", "a": "calendar"}), &[], &[], (0.0, 0.0, 100.0, 100.0), 36.0, 6.0);
        assert_eq!(rects.len(), 1); // 한쪽만 있는 가지도 멈춘다
    }

    #[test]
    fn golden_no_legacy_means_default_layout() {
        let state = normalize(None, None, 0.75);
        assert_eq!(state, json!({"tree": default_tree(None, 0.75), "collapsed": [], "hidden": []}));
        assert_eq!(leaves(&state["tree"]), ["calendar", "undated", "notes", "day"]);
        assert_eq!(state["tree"]["a"]["b"]["ratio"], json!(0.5));
    }

    #[test]
    fn regression_old_ratio_migrates_only_without_saved_tree() {
        assert_eq!(normalize(None, Some(0.65), 0.75)["tree"]["a"]["b"]["ratio"], json!(0.65));
        let migrated = normalize(None, Some(0.65), 0.62);
        assert_eq!(migrated["tree"]["ratio"], json!(0.62));
        assert_eq!(migrated["tree"]["a"]["b"]["ratio"], json!(0.65));
        let saved = normalize(None, Some(0.7), 0.75);
        assert_eq!(normalize(Some(&saved), Some(0.3), 0.62), saved);
    }

    #[test]
    fn golden_dock_all_four_edges_and_roundtrip() {
        let tree = default_tree(Some(0.6), 0.75);
        let original = tree.clone();
        for (source, _) in TITLES {
            for (target, _) in TITLES {
                for edge in ["left", "right", "top", "bottom"] {
                    let result = dock(&tree, source, target, edge);
                    let state = json!({"tree": result, "collapsed": ["notes"], "hidden": ["notes"]});
                    let text = serde_json::to_string(&state).unwrap();
                    let back: Value = serde_json::from_str(&text).unwrap();
                    assert_eq!(normalize(Some(&back), None, 0.75), state);
                    let mut ls = leaves(&result);
                    ls.sort();
                    assert_eq!(ls, titles());
                }
            }
        }
        assert_eq!(tree, original);
        let result = dock(&tree, "notes", "calendar", "left");
        assert_eq!(leaves(&result)[..2], ["notes", "calendar"]);
    }

    #[test]
    fn edge_invalid_tree_missing_duplicate_deep_and_ratios() {
        let base = normalize(None, None, 0.75);
        let deep = {
            let mut t = json!("notes");
            for _ in 0..6 {
                t = split("h", t, json!("notes"), None);
            }
            t
        };
        for tree in [Value::Null, json!({}), json!("notes"), split("v", json!("notes"), json!("notes"), None), deep] {
            assert_eq!(normalize(Some(&json!({"tree": tree})), None, 0.75), base);
        }
        for v in [None, Some(json!(true)), Some(json!([])), Some(json!(null)), Some(json!("x"))] {
            assert_eq!(ratio(v.as_ref()), 0.5);
        }
        assert_eq!((ratio(Some(&json!(-10))), ratio(Some(&json!(20)))), (0.1, 0.9));
    }

    fn rect_of_key(rs: &[(String, Rect)], k: &str) -> Rect {
        rs.iter().find(|(n, _)| n == k).unwrap().1
    }

    #[test]
    fn regression_fold_reclaims_space_and_restore_remembers_ratio() {
        let tree = default_tree(Some(0.7), 0.75);
        let (full, _) = rectangles(&tree, &[], &[], (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        let (folded, bars) = rectangles(&tree, &["notes".to_string()], &[], (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        assert_eq!(rect_of_key(&folded, "notes").3, 36.0);
        assert!(rect_of_key(&folded, "undated").3 > rect_of_key(&full, "undated").3);
        assert!(!bars.iter().find(|b| b.path == "ab").unwrap().shown);
        let (restored, _) = rectangles(&tree, &[], &[], (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        assert_eq!(restored, full);
        assert_eq!(tree["a"]["b"]["ratio"], json!(0.7));
    }

    #[test]
    fn edge_fold_side_pane_is_header_strip_and_all_closed() {
        let tree = default_tree(None, 0.75);
        let (rects, _) = rectangles(&tree, &["calendar".to_string()], &[], (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        assert_eq!(rect_of_key(&rects, "calendar").3, 36.0);
        assert!(rect_of_key(&rects, "notes").2 > 200.0);
        let all: Vec<String> = TITLES.iter().map(|(k, _)| k.to_string()).collect();
        let (rects, _) = rectangles(&tree, &all, &[], (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        assert!(rects.iter().all(|(_, r)| r.3 == 36.0));
        let (tiny, _) = rectangles(&tree, &[], &[], (0.0, 0.0, 1.0, 1.0), 36.0, 6.0);
        assert!(tiny.iter().all(|(_, r)| r.2 >= 0.0 && r.3 >= 0.0));
    }

    #[test]
    fn golden_drop_edge_quarter_band_and_half_highlight() {
        let rect = (100.0, 200.0, 400.0, 300.0);
        assert_eq!(drop_edge(rect, (110.0, 350.0)), Some("left"));
        assert_eq!(drop_edge(rect, (490.0, 350.0)), Some("right"));
        assert_eq!(drop_edge(rect, (300.0, 210.0)), Some("top"));
        assert_eq!(drop_edge(rect, (300.0, 490.0)), Some("bottom"));
        assert_eq!(drop_edge(rect, (300.0, 350.0)), None);
        assert_eq!(drop_edge(rect, (-1.0, -1.0)), None);
        assert_eq!(drop_rect(rect, "bottom"), (100.0, 350.0, 400.0, 150.0));
    }

    #[test]
    fn split_px_and_drag_ratio_follow_widgets() {
        assert_eq!(split_px(1000.0, 0.7, 80, 80), 700);
        assert_eq!(split_px(100.0, 0.9, 80, 80), 90); // 최소를 못 지키면 비율대로
        assert_eq!(split_px(300.0, 0.05, 80, 80), 80);
        assert_eq!(drag_ratio(500.0, 100.0, 1000.0, 80, 80, 0.1, 0.9), Some(0.6));
        assert_eq!(drag_ratio(500.0, 900.0, 1000.0, 80, 80, 0.1, 0.9), Some(0.9));
        assert_eq!(drag_ratio(500.0, 100.0, 0.0, 80, 80, 0.1, 0.9), None);
        assert_eq!(norm_ratio(Some(&json!(0.123456)), RATIO_LO, RATIO_HI), Some(0.1235));
        assert_eq!(norm_ratio(Some(&json!("x")), RATIO_LO, RATIO_HI), None);
    }

    fn shown(rs: &[(String, Rect)]) -> Vec<&str> {
        let mut v: Vec<&str> = rs.iter().map(|(k, _)| k.as_str()).collect();
        v.sort();
        v
    }
    fn hide_notes() -> Vec<String> {
        vec!["notes".to_string()]
    }

    #[test]
    fn golden_hidden_notes_leaves_three_panes_that_fill_the_space() {
        let tree = default_tree(Some(0.7), 0.75);
        let area = (0.0, 0.0, 1200.0, 800.0);
        let (full, _) = rectangles(&tree, &[], &[], area, 36.0, 6.0);
        let (hid, bars) = rectangles(&tree, &[], &hide_notes(), area, 36.0, 6.0);
        assert_eq!(shown(&hid), ["calendar", "day", "undated"]);
        assert_eq!(bars.len(), 2); // 나무 가지 둘(좌우·달력/날짜 없음) — 메모판 가지는 사라졌다
        // 날짜 없음이 메모판 몫까지 차지한다: 높이가 전체 칸 높이(= 달력과 같음)가 된다
        assert_eq!(rect_of_key(&hid, "undated").3, rect_of_key(&hid, "calendar").3);
        assert!(rect_of_key(&hid, "undated").3 > rect_of_key(&full, "undated").3);
        // 칸이 놓인 면적(칸 사이 틈 빼고)은 숨기기 전과 같은 크기를 덮는다 — 왼쪽 묶음 폭은 그대로
        assert_eq!(rect_of_key(&hid, "day"), rect_of_key(&full, "day"));
        assert_eq!(rect_of_key(&hid, "calendar").2, rect_of_key(&full, "calendar").2);
    }

    #[test]
    fn regression_unhide_restores_the_original_layout_and_keeps_the_tree() {
        let tree = default_tree(Some(0.7), 0.75);
        let before = tree.clone();
        let area = (0.0, 0.0, 1200.0, 800.0);
        let (full, _) = rectangles(&tree, &[], &[], area, 36.0, 6.0);
        let (_, _) = rectangles(&tree, &[], &hide_notes(), area, 36.0, 6.0);
        let (back, _) = rectangles(&tree, &[], &[], area, 36.0, 6.0);
        assert_eq!(back, full);
        assert_eq!(tree, before, "숨겨도 나무는 바뀌지 않는다");
        assert_eq!(tree["a"]["b"]["ratio"], json!(0.7));
    }

    #[test]
    fn regression_hidden_survives_save_and_reload_and_default_layout_shows_it() {
        let mut state = normalize(None, None, 0.75);
        state["hidden"] = json!(["notes"]);
        state["collapsed"] = json!(["day"]);
        let saved: Value = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        assert_eq!(normalize(Some(&saved), None, 0.75), state, "다시 켜도(저장→읽기) 숨김이 그대로");
        // `기본 배치로` = 저장값 없이 normalize — 메모판이 다시 보인다
        assert_eq!(normalize(None, None, 0.75)["hidden"], json!([]));
        // 옛 설정(hidden 칸 없음)은 모두 보임
        assert_eq!(normalize(Some(&json!({"tree": default_tree(None, 0.75)})), None, 0.75)["hidden"], json!([]));
    }

    #[test]
    fn edge_hidden_values_are_filtered_and_never_hide_everything() {
        let t = default_tree(None, 0.75);
        for (raw, want) in [
            (json!(["notes", "notes"]), json!(["notes"])),
            (json!(["calendar", "undated", "day", "x", 3, null]), json!([])), // 메모판 밖 칸은 못 숨긴다
            (json!("notes"), json!([])),
            (json!(null), json!([])),
        ] {
            let got = normalize(Some(&json!({"tree": t, "hidden": raw})), None, 0.75);
            assert_eq!(got["hidden"], want);
        }
        // 나무가 깨져 기본 배치로 돌아가도 숨김은 지킨다
        let broken = normalize(Some(&json!({"tree": "notes", "hidden": ["notes"]})), None, 0.75);
        assert_eq!(broken["tree"], default_tree(None, 0.75));
        assert_eq!(broken["hidden"], json!(["notes"]));
        // 깨진 나무·숨김 조합도 멈춘다(끝없이 되풀이하지 않음)
        for bad in [Value::Null, json!({"axis": "v", "a": "calendar"}), json!({"axis": "v"})] {
            let (rs, bars) = rectangles(&bad, &[], &hide_notes(), (0.0, 0.0, 100.0, 100.0), 36.0, 6.0);
            assert!(rs.len() <= 1 && bars.len() <= 1);
        }
        // 숨긴 칸과 접은 칸이 함께 있어도 접은 칸은 머리 높이
        let (rs, _) = rectangles(&t, &hide_notes(), &hide_notes(), (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        assert_eq!(shown(&rs), ["calendar", "day", "undated"]);
        // 숨긴 칸은 끌어 놓을 자리에서도 빠진다(사각형이 없으니)
        let (rs, _) = rectangles(&t, &[], &hide_notes(), (0.0, 0.0, 1200.0, 800.0), 36.0, 6.0);
        let rects = rects_value(&t, &[], &hide_notes(), 1200.0, 800.0, 36.0, 6.0);
        assert!(rects["rects"].get("notes").is_none() && rects["rects"].get("calendar").is_some());
        assert_eq!(rs.len(), 3);
    }
}
