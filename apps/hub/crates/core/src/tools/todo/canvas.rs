//! 메모판 선택·크기·지도·보기 위치 규칙 — 원본 ui/tabs/notes_select.py(84줄)·notes_links.py(15줄)·notes_canvas.py 의 `zoom`·`view_state`·`home`·`wheel`·`new_geometry`.
//! 화면과 저장소에 의존하지 않는다. 좌표는 모두 "세계" 좌표(카드 자리), 화면 좌표는 화면 코드가 `보기(view) = {x, y, zoom}` 로 바꾼다.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use super::canvas_links;
use super::notes::{geometry, snap, GRID, MIN_SIZE, SIZE};
use super::{s_of, Obj};

pub const FOLDED_HEIGHT: f64 = 40.0; // notes_select.FOLDED_HEIGHT
pub const MINIMAP_SIZE: (f64, f64) = (160.0, 104.0); // notes_select.MINIMAP_SIZE

pub type Box4 = (f64, f64, f64, f64); // x, y, w, h

/// 원본 `box` — 격자 맞춘 크기 + 자리 그대로. 접힌 카드는 높이 40
pub fn box_of(item: &Obj) -> Box4 {
    let g = geometry(item, false).unwrap_or([0.0, 0.0, SIZE.0, SIZE.1]);
    let h = if item.get("collapsed").is_some_and(super::truthy) { FOLDED_HEIGHT } else { g[3] };
    (g[0], g[1], g[2], h)
}

/// 원본 `select` — 고르기(Shift 면 넣고 빼기). `iid` 없음 = 비움
pub fn select(selected: &BTreeSet<String>, iid: Option<&str>, shift: bool) -> BTreeSet<String> {
    let Some(i) = iid else { return BTreeSet::new() };
    if shift {
        let mut s = selected.clone();
        if !s.remove(i) {
            s.insert(i.to_string());
        }
        s
    } else {
        BTreeSet::from([i.to_string()])
    }
}

/// 원본 `resize_at` — 카드 안쪽 6px(배율 적용)가 크기 조절 자리. "n"·"se"·"w" … 또는 없음
pub fn resize_at(pos: (f64, f64), rect: Box4, scale: f64) -> Option<String> {
    let (x, y, w, h) = rect;
    let margin = 6.0 * scale;
    let hor = if pos.0 - x <= margin { "w" } else if x + w - pos.0 <= margin { "e" } else { "" };
    let ver = if pos.1 - y <= margin { "n" } else if y + h - pos.1 <= margin { "s" } else { "" };
    let r = format!("{ver}{hor}");
    (!r.is_empty()).then_some(r)
}

/// 원본 `resized` — 끌어 크기 바꾸기(최소 크기·격자). `edge` 에 w/n = 왼/위 가장자리(자리도 같이 움직임)
pub fn resized(g: Box4, edge: &str, dx: f64, dy: f64) -> Box4 {
    let mut out = g;
    let (ow, oh) = (g.2, g.3);
    if edge.contains('w') || edge.contains('e') {
        let w = snap(ow + if edge.contains('w') { -dx } else { dx }, Some(MIN_SIZE.0), GRID).unwrap_or(ow);
        out.2 = w;
        if edge.contains('w') {
            out.0 = g.0 + ow - w;
        }
    }
    if edge.contains('n') || edge.contains('s') {
        let h = snap(oh + if edge.contains('n') { -dy } else { dy }, Some(MIN_SIZE.1), GRID).unwrap_or(oh);
        out.3 = h;
        if edge.contains('n') {
            out.1 = g.1 + oh - h;
        }
    }
    out
}

/// 원본 `marquee` — 두 점 사이 상자와 겹치는 카드 id
pub fn marquee(items: &[Obj], start: (f64, f64), end: (f64, f64)) -> BTreeSet<String> {
    let (left, right) = (start.0.min(end.0), start.0.max(end.0));
    let (top, bottom) = (start.1.min(end.1), start.1.max(end.1));
    items
        .iter()
        .filter(|n| {
            let g = box_of(n);
            g.0 <= right && g.0 + g.2 >= left && g.1 <= bottom && g.1 + g.3 >= top
        })
        .map(|n| s_of(n, "id").to_string())
        .collect()
}

/// 원본 `moved` — 옮긴 자리, 카드마다 따로 격자에 붙인다(안내선 없음 [사용자 2026-11-06]). 크기는 그대로
pub fn moved(g: Box4, dx: f64, dy: f64) -> Box4 {
    (snap(g.0 + dx, None, GRID).unwrap_or(g.0), snap(g.1 + dy, None, GRID).unwrap_or(g.1), g.2, g.3)
}

/// 원본 `minimap` — (세계 원점, 세계→지도 배율, 지도 안 원점). 보이는 영역도 전체 범위에 넣는다
pub fn minimap(items: &[Box4], view: &View, size: (f64, f64), rect: Box4) -> ((f64, f64), f64, (f64, f64)) {
    let mut boxes: Vec<Box4> = items.to_vec();
    boxes.push((view.x, view.y, size.0 / view.zoom, size.1 / view.zoom));
    let x = boxes.iter().map(|g| g.0).fold(f64::INFINITY, f64::min) - 16.0;
    let y = boxes.iter().map(|g| g.1).fold(f64::INFINITY, f64::min) - 16.0;
    let w = boxes.iter().map(|g| g.0 + g.2).fold(f64::NEG_INFINITY, f64::max) - x + 16.0;
    let h = boxes.iter().map(|g| g.1 + g.3).fold(f64::NEG_INFINITY, f64::max) - y + 16.0;
    let factor = (rect.2 / w.max(1.0)).min(rect.3 / h.max(1.0));
    ((x, y), factor, (rect.0 + (rect.2 - w * factor) / 2.0, rect.1 + (rect.3 - h * factor) / 2.0))
}

/// 원본 `map_point` — 세계↔지도 좌표(`inverse` 가 지도→세계)
pub fn map_point(pos: (f64, f64), t: ((f64, f64), f64, (f64, f64)), inverse: bool) -> (f64, f64) {
    let (world, scale, origin) = t;
    if inverse {
        (world.0 + (pos.0 - origin.0) / scale, world.1 + (pos.1 - origin.1) / scale)
    } else {
        (origin.0 + (pos.0 - world.0) * scale, origin.1 + (pos.1 - world.1) * scale)
    }
}

pub fn inside(pos: (f64, f64), rect: Box4) -> bool {
    rect.0 <= pos.0 && pos.0 <= rect.0 + rect.2 && rect.1 <= pos.1 && pos.1 <= rect.1 + rect.3
}

/// 원본 `cursor` — 상태별 마우스 모양 이름(화면이 CSS 커서로 옮긴다)
pub fn cursor(mode: Option<&str>, hovered: bool, resize: Option<&str>, link: bool) -> Option<&'static str> {
    if mode == Some("resize") || (mode.is_none() && resize.is_some()) {
        return match resize? {
            "w" | "e" => Some("we"),
            "n" | "s" => Some("ns"),
            "nw" | "se" => Some("nwse"),
            "ne" | "sw" => Some("nesw"),
            _ => None,
        };
    }
    if let Some(m) = mode {
        return match m {
            "pan" | "minimap" => Some("hand"),
            "move" => Some("move"),
            _ => None,
        };
    }
    if link {
        Some("hand")
    } else if hovered {
        Some("move")
    } else {
        None
    }
}

/// `(출발, 도착, 끝점 a, 끝점 b, 서로 잇기)`
pub type VisibleLink = (String, String, (f64, f64), (f64, f64), bool);

/// 보이는 연결 — 원본 notes_links.visible. 살아 있는 카드끼리, 서로 잇기는 선 하나(작은 id 쪽). `(출발, 도착, 끝점 a, 끝점 b, 서로 잇기)`
pub fn visible_links(items: &[(Obj, Box4)]) -> Vec<VisibleLink> {
    let live: Vec<&(Obj, Box4)> = items.iter().filter(|(n, _)| !n.get("deleted").is_some_and(super::truthy)).collect();
    let by_id = |id: &str| live.iter().find(|(n, _)| s_of(n, "id") == id);
    let links_of = |n: &Obj| -> Vec<String> { n.get("links").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default() };
    let mut out = vec![];
    for (n, g) in &live {
        let iid = s_of(n, "id");
        for target in links_of(n) {
            let Some((t, tg)) = by_id(&target).map(|x| (&x.0, x.1)) else { continue };
            let back = links_of(t).iter().any(|l| l == iid);
            if !back || iid < target.as_str() {
                let (a, b) = canvas_links::endpoints(*g, tg);
                out.push((iid.to_string(), target, a, b, back));
            }
        }
    }
    out
}

// ---- 보기 위치(원본 notes_canvas.zoom·view_state·home·wheel) ----

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
    pub fit: bool,
    pub folded: bool,
}

/// 원본 `zoom` — 0.5~2, 숫자가 아니면 1
pub fn zoom(v: Option<&Value>) -> f64 {
    match v.and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))) {
        Some(z) if z.is_finite() => z.clamp(0.5, 2.0),
        _ => 1.0,
    }
}

/// 원본 `view_state` — 설정 칸 값을 안전한 보기로. `fit` 이 참이고 배율이 0.5 미만이면 그대로 둔다(전체 맞춤)
pub fn view_state(v: Option<&Value>) -> View {
    let n = |k: &str| v.and_then(|v| v.get(k)).and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))).filter(|f| f.is_finite()).unwrap_or(0.0);
    let get = |k: &str| v.and_then(|v| v.get(k));
    let mut out = View { zoom: zoom(get("zoom")), x: n("x"), y: n("y"), fit: false, folded: get("minimap_collapsed") == Some(&Value::Bool(true)) };
    if get("fit") == Some(&Value::Bool(true)) {
        if let Some(z) = get("zoom").and_then(Value::as_f64).filter(|z| *z > 0.0 && *z < 0.5) {
            out.zoom = z;
            out.fit = true;
        }
    }
    out
}

/// 설정에 쓰는 모양 — 원본 `dict(self.view)` 의 키 순서(zoom, [minimap_collapsed], [fit], x, y)
pub fn view_value(v: &View) -> Value {
    let mut o = Obj::new();
    o.insert("zoom".into(), super::jnum(v.zoom));
    if v.folded {
        o.insert("minimap_collapsed".into(), Value::Bool(true));
    }
    if v.fit {
        o.insert("fit".into(), Value::Bool(true));
    }
    o.insert("x".into(), super::jnum(v.x));
    o.insert("y".into(), super::jnum(v.y));
    Value::Object(o)
}

/// 원본 `wheel`(Ctrl·Shift 없이) — 마우스 자리를 고정한 채 배율. `delta` 한 칸 = 1.1배. 맞춤 배율(<0.5)에서 더 줄이는 휠은 무시(None)
pub fn wheel_zoom(view: &View, pos: (f64, f64), delta: f64) -> Option<View> {
    if view.zoom < 0.5 && delta <= 0.0 {
        return None;
    }
    let old = view.zoom;
    let value = view.zoom * 1.1f64.powf(delta);
    let mut v = view.clone();
    v.zoom = if view.zoom < 0.5 { value.min(2.0) } else { zoom(Some(&json!(value))) };
    if v.zoom >= 0.5 {
        v.fit = false;
    }
    v.x += pos.0 / old - pos.0 / v.zoom;
    v.y += pos.1 / old - pos.1 / v.zoom;
    Some(v)
}

/// 원본 `wheel`(Ctrl=위아래·Shift=좌우) — 한 칸 48px
pub fn wheel_pan(view: &View, shift: bool, delta: f64) -> View {
    let mut v = view.clone();
    let d = delta * 48.0 / view.zoom;
    if shift {
        v.x -= d;
    } else {
        v.y -= d;
    }
    v
}

/// 원본 `center` — 세계 좌표 (x, y) 를 화면 가운데로
pub fn center(view: &View, x: f64, y: f64, size: (f64, f64)) -> View {
    View { x: x - size.0 / view.zoom / 2.0, y: y - size.1 / view.zoom / 2.0, ..view.clone() }
}

/// 원본 `home`([제자리]) — 모든 카드가 보이게 맞춤(배율은 0.5 아래까지). 카드가 없으면 기본 보기(지도 접힘은 유지)
pub fn home(view: &View, boxes: &[Box4], size: (f64, f64)) -> View {
    if boxes.is_empty() {
        return View { zoom: 1.0, x: 0.0, y: 0.0, fit: false, folded: view.folded };
    }
    let x = boxes.iter().map(|g| g.0).fold(f64::INFINITY, f64::min);
    let y = boxes.iter().map(|g| g.1).fold(f64::INFINITY, f64::min);
    let w = boxes.iter().map(|g| g.0 + g.2).fold(f64::NEG_INFINITY, f64::max) - x;
    let h = boxes.iter().map(|g| g.1 + g.3).fold(f64::NEG_INFINITY, f64::max) - y;
    let z = (size.0 / (w + 32.0)).min(size.1 / (h + 32.0)).min(2.0);
    center(&View { zoom: z, fit: true, ..view.clone() }, x + w / 2.0, y + h / 2.0, size)
}

/// 원본 `new_geometry` — 보이는 가운데에 새 카드(격자에 맞춤) `(x, y)`
pub fn new_center(view: &View, size: (f64, f64)) -> (f64, f64) {
    (
        snap(view.x + size.0 / view.zoom / 2.0 - SIZE.0 / 2.0, None, GRID).unwrap_or(0.0),
        snap(view.y + size.1 / view.zoom / 2.0 - SIZE.1 / 2.0, None, GRID).unwrap_or(0.0),
    )
}

#[cfg(test)]
mod tests {
    //! 원본 tests/test_drawbom_v1210_interaction.py·v1360.py·v1200_canvas.py 의 규칙 시험(창·뷰포트 없는 것만)과 같은 입력·기대값
    use super::*;

    fn note(id: &str, x: f64) -> Obj {
        json!({"id": id, "x": x, "y": 0, "w": 224, "h": 160, "links": []}).as_object().cloned().unwrap()
    }

    #[test]
    fn golden_shift_selection_add_remove_and_empty_clear() {
        let s = select(&BTreeSet::new(), Some("a"), false);
        let s = select(&s, Some("b"), true);
        assert_eq!(s, BTreeSet::from(["a".to_string(), "b".to_string()]));
        let s = select(&s, Some("a"), true);
        assert_eq!(s, BTreeSet::from(["b".to_string()]));
        assert!(select(&s, None, false).is_empty());
    }

    #[test]
    fn golden_marquee_intersection_negative_and_reverse() {
        let items = vec![note("a", -240.0), note("b", 40.0), note("c", 900.0)];
        let want: BTreeSet<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
        assert_eq!(marquee(&items, (-250.0, -10.0), (80.0, 30.0)), want);
        assert_eq!(marquee(&items, (80.0, 30.0), (-250.0, -10.0)), want);
    }

    #[test]
    fn edge_each_selected_card_snaps_by_itself() {
        let a = moved((8.0, 0.0, 96.0, 64.0), 0.0, 0.0);
        let b = moved((0.0, -9.0, 96.0, 64.0), 0.0, 0.0);
        assert_eq!((a.0, a.1, a.2, a.3), (16.0, 0.0, 96.0, 64.0));
        assert_eq!((b.0, b.1), (0.0, -16.0));
    }

    #[test]
    fn golden_drag_lands_on_16_grid() {
        // v1360: 끌어 (101, 7) → x=96, y=160 (원래 y 160)
        let g = moved((0.0, 160.0, 224.0, 160.0), 101.0, 7.0);
        assert_eq!((g.0, g.1), (96.0, 160.0));
        // v1210: 한 번 끌기 (19, 13) → (16, 16)
        let g = moved((0.0, 0.0, 224.0, 160.0), 19.0, 13.0);
        assert_eq!((g.0, g.1), (16.0, 16.0));
        // 화살표 키 한 칸: 옛 8 자리도 격자로 맞춰 한 칸 → 32
        let g = moved((8.0, 0.0, 224.0, 160.0), GRID, 0.0);
        assert_eq!(g.0, 32.0);
    }

    #[test]
    fn edge_top_border_resizes_and_outside_has_no_port() {
        let rect = (0.0, 0.0, 224.0, 160.0);
        assert_eq!(resize_at((112.0, 3.0), rect, 1.0).as_deref(), Some("n"));
        assert_eq!(resize_at((112.0, -3.0), rect, 1.0).as_deref(), Some("n")); // 안쪽 판정은 호출부(hit)가 먼저 — 여기서는 거리만
        assert_eq!(resize_at((112.0, 80.0), rect, 1.0), None);
        assert_eq!(resize_at((221.0, 157.0), rect, 1.0).as_deref(), Some("se"));
        assert_eq!(resize_at((3.0, 80.0), rect, 2.0).as_deref(), Some("w"));
    }

    #[test]
    fn resize_keeps_far_edge_and_min_size() {
        let g = (100.0, 100.0, 224.0, 160.0);
        let r = resized(g, "se", 30.0, -200.0);
        assert_eq!((r.0, r.1, r.2, r.3), (100.0, 100.0, 256.0, 64.0)); // 높이는 최소 64
        let r = resized(g, "nw", 48.0, 32.0);
        assert_eq!((r.0, r.1, r.2, r.3), (148.0, 132.0, 176.0, 128.0)); // 왼·위 가장자리를 끌면 자리가 따라온다(먼 가장자리 고정)
        assert_eq!(r.0 + r.2, 324.0);
    }

    #[test]
    fn collapsed_box_is_40_and_expanding_restores() {
        let mut n = json!({"id": "a", "x": 0, "y": 0, "w": 224, "h": 240, "collapsed": true}).as_object().cloned().unwrap();
        assert_eq!(box_of(&n).3, 40.0);
        n.insert("collapsed".into(), json!(false));
        assert_eq!(box_of(&n).3, 240.0);
    }

    #[test]
    fn regression_minimap_roundtrip_and_reciprocal_links_one_line() {
        let view = View { zoom: 1.0, x: 0.0, y: 0.0, fit: false, folded: false };
        let t = minimap(&[(0.0, 0.0, 224.0, 160.0), (400.0, 80.0, 224.0, 160.0)], &view, (640.0, 480.0), (10.0, 10.0, 160.0, 104.0));
        for p in [(10.0, 10.0), (100.0, 60.0), (-50.0, 300.0)] {
            let back = map_point(map_point(p, t, false), t, true);
            assert!((back.0 - p.0).abs() < 1e-9 && (back.1 - p.1).abs() < 1e-9);
        }
        let mut a = note("a", 0.0);
        let mut b = note("b", 400.0);
        a.insert("links".into(), json!(["b"]));
        let one = |a: &Obj, b: &Obj| visible_links(&[(a.clone(), box_of(a)), (b.clone(), box_of(b))]);
        assert_eq!(one(&a, &b).len(), 1);
        b.insert("links".into(), json!(["a"]));
        let both = one(&a, &b);
        assert_eq!((both.len(), both[0].0.as_str(), both[0].4), (1, "a", true)); // 서로 잇기는 작은 id 쪽 한 줄
        b.insert("deleted".into(), json!(true));
        assert!(one(&a, &b).is_empty()); // 지운 카드로 가는 선은 안 보임
    }

    #[test]
    fn cursor_names() {
        assert_eq!(cursor(None, false, Some("se"), false), Some("nwse"));
        assert_eq!(cursor(Some("resize"), false, Some("se"), false), Some("nwse"));
        assert_eq!(cursor(None, true, None, false), Some("move"));
        assert_eq!(cursor(Some("pan"), false, None, false), Some("hand"));
        assert_eq!(cursor(None, false, None, true), Some("hand"));
        assert_eq!(cursor(None, false, None, false), None);
    }

    #[test]
    fn edge_home_empty_and_invalid_settings() {
        let v = view_state(Some(&json!({"x": 300, "y": -100, "zoom": 2})));
        let h = home(&v, &[], (640.0, 480.0));
        assert_eq!(view_value(&h), json!({"zoom": 1.0, "x": 0.0, "y": 0.0}));
        let bad = view_state(Some(&json!({"x": "bad", "y": [], "zoom": "bad"})));
        assert_eq!((bad.zoom, bad.x, bad.y), (1.0, 0.0, 0.0));
        // 지도 접힘은 [제자리]와 별개
        let f = View { folded: true, ..v };
        assert!(home(&f, &[], (640.0, 480.0)).folded);
    }

    #[test]
    fn edge_home_fits_distant_cards_then_preserves_fit_view() {
        let boxes = [(-8000.0, 0.0, 224.0, 160.0), (8000.0, 0.0, 224.0, 160.0)];
        let h = home(&View { zoom: 1.0, x: 0.0, y: 0.0, fit: false, folded: false }, &boxes, (640.0, 480.0));
        assert!(h.zoom < 0.5 && h.fit);
        for g in boxes {
            let (x, y) = ((g.0 - h.x) * h.zoom, (g.1 - h.y) * h.zoom);
            assert!(x >= 0.0 && x + g.2 * h.zoom <= 640.0 && y >= 0.0 && y + g.3 * h.zoom <= 480.0, "{x} {y}");
        }
        // 설정에 쓰고 다시 읽어도 같은 보기(전체 맞춤 배율 < 0.5 보존)
        assert_eq!(view_state(Some(&view_value(&h))), h);
        // 맞춤 배율에서 더 줄이는 휠은 무시, 키우는 휠은 최대 2배
        assert!(wheel_zoom(&h, (10.0, 10.0), -1.0).is_none());
        assert!(wheel_zoom(&h, (10.0, 10.0), 1.0).is_some());
    }

    #[test]
    fn wheel_keeps_pointer_world_position() {
        let v = View { zoom: 1.0, x: 100.0, y: 50.0, fit: false, folded: false };
        let w = wheel_zoom(&v, (200.0, 100.0), 3.0).unwrap();
        let before = (v.x + 200.0 / v.zoom, v.y + 100.0 / v.zoom);
        let after = (w.x + 200.0 / w.zoom, w.y + 100.0 / w.zoom);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
        assert!(w.zoom > 1.3 && w.zoom < 1.4);
        assert_eq!(wheel_zoom(&View { zoom: 2.0, ..v.clone() }, (0.0, 0.0), 5.0).unwrap().zoom, 2.0);
        assert_eq!(wheel_pan(&v, false, 1.0).y, 50.0 - 48.0);
        assert_eq!(wheel_pan(&v, true, -1.0).x, 148.0);
    }
}
