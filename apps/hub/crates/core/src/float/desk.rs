//! 바탕화면 시계 위젯의 설정·우클릭 메뉴(원본 ui/desk_clock.py 의 "설정·인자(화면 없음)"·`menu_items`·`apply_menu`)와
//! 할 일 탭 시계 자리(ui/tabs/todo.py `clock_pos_state`). 설정 `clock.desktop` = `{on,x,y,mode,size,opacity,keep,menu_hidden,scale,ontop,locked}`.

use serde_json::{json, Map, Value};

use super::clockstyle as CS;
use crate::settings;

pub const SECTION: &str = "clock";
pub const KEY: &str = "desktop";
pub const TITLE: &str = "런처 시계"; // 원본 TITLE(화면 이름 — 이 판에서는 창 제목이 "ErgoHub 시계")
pub const OPACITIES: [f64; 4] = [1.0, 0.85, 0.7, 0.5];
/// 위젯이 알람을 보는 주기(초) — 원본 ALARM_SEC(런처의 `alarm::POLL_SEC` 와 같다)
pub const ALARM_SEC: f64 = 20.0;

/// 원본 DEFAULTS(키 순서까지 같다). `keep` 은 1.6.0 부터 늘 남음(옛 값 보존만), `locked` 는 1.14.0 위치 고정(기본 꺼짐)
#[derive(Debug, Clone, PartialEq)]
pub struct DeskState {
    pub on: bool,
    pub x: i64,
    pub y: i64,
    pub mode: String,
    pub size: String,
    pub opacity: f64,
    pub keep: bool,
    pub menu_hidden: bool,
    pub scale: f64,
    pub ontop: bool,
    pub locked: bool,
}

impl Default for DeskState {
    fn default() -> DeskState {
        DeskState { on: false, x: 40, y: 40, mode: "digital".into(), size: "normal".into(), opacity: 1.0, keep: false, menu_hidden: false, scale: 1.0, ontop: true, locked: false }
    }
}

impl DeskState {
    pub fn to_value(&self) -> Value {
        json!({"on": self.on, "x": self.x, "y": self.y, "mode": self.mode, "size": self.size, "opacity": self.opacity, "keep": self.keep,
            "menu_hidden": self.menu_hidden, "scale": self.scale, "ontop": self.ontop, "locked": self.locked})
    }
}

/// 설정 값 → 상태(틀린 값은 기본값) — 원본 `norm_state`
pub fn norm_state(v: Option<&Value>) -> DeskState {
    let mut out = DeskState::default();
    let empty = Map::new();
    let v = v.and_then(Value::as_object).unwrap_or(&empty);
    let b = |k: &str| match v.get(k) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    if let Some(x) = b("on") {
        out.on = x;
    }
    if let Some(x) = b("keep") {
        out.keep = x;
    }
    if let Some(x) = b("menu_hidden") {
        out.menu_hidden = x;
    }
    if let Some(x) = b("locked") {
        out.locked = x; // 1.14.0 — 옛 설정(키 없음)·잘못된 값 = 꺼짐
    }
    for (k, slot) in [("x", &mut out.x), ("y", &mut out.y)] {
        if let Some(Value::Number(n)) = v.get(k) {
            if let Some(f) = n.as_f64().filter(|f| *f > -20000.0 && *f < 40000.0) {
                *slot = f as i64;
            }
        }
    }
    if let Some(m) = v.get("mode").and_then(Value::as_str).filter(|m| ["digital", "analog"].contains(m)) {
        out.mode = m.to_string();
    }
    if let Some(s) = v.get("size").and_then(Value::as_str).filter(|s| CS::SCALE_OF.iter().any(|x| x.0 == *s)) {
        out.size = s.to_string();
    }
    let size_scale = CS::SCALE_OF.iter().find(|x| x.0 == out.size).map_or(1.0, |x| x.1);
    out.scale = CS::norm_scale(v.get("scale"), size_scale); // 1.6.0 — 연속 크기(없으면 옛 단계 값)
    if let Some(x) = b("ontop") {
        out.ontop = x;
    }
    if let Some(Value::Number(n)) = v.get("opacity") {
        if let Some(f) = n.as_f64().filter(|f| f.is_finite()) {
            out.opacity = f.clamp(0.3, 1.0);
        }
    }
    out
}

pub fn load_state(path: Option<&std::path::Path>) -> DeskState {
    norm_state(settings::get_section(SECTION, path).get(KEY))
}

/// `clock.desktop` 에 값을 얹어 저장(잠금 안에서 최신 파일을 다시 읽어 바꾼다) → 저장한 상태 — 원본 `save_state`. 모르는 키는 무시한다
pub fn save_state(values: &Value, path: Option<&std::path::Path>) -> Result<DeskState, settings::Error> {
    let mut out = DeskState::default();
    settings::modify(
        |data| {
            let Some(root) = data.as_object_mut() else { return };
            let sec = root.entry(SECTION).or_insert_with(|| json!({}));
            if !sec.is_object() {
                *sec = json!({});
            }
            let Some(sec) = sec.as_object_mut() else { return };
            let mut cur = norm_state(sec.get(KEY)).to_value();
            if let (Some(c), Some(v)) = (cur.as_object_mut(), values.as_object()) {
                for (k, x) in v {
                    if c.contains_key(k) {
                        c.insert(k.clone(), x.clone());
                    }
                }
            }
            out = norm_state(Some(&cur));
            sec.insert(KEY.into(), out.to_value());
        },
        path,
    )?;
    Ok(out)
}

/// 위젯이 바꾼 값만(마지막으로 읽거나 저장한 `seen` 과 다른 것) — 원본 `state_delta`
pub fn state_delta(state: &DeskState, seen: &DeskState) -> Value {
    let (s, o) = (state.to_value(), seen.to_value());
    let mut out = Map::new();
    if let (Some(s), Some(o)) = (s.as_object(), o.as_object()) {
        for (k, v) in s {
            if o.get(k) != Some(v) {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(out)
}

// ---- 우클릭 메뉴(번호는 원본 그대로 — 메뉴 번호가 설정·시험에 쓰였다)

pub const MENU_MODE: [(i64, &str); 2] = [(1, "digital"), (2, "analog")];
pub const MENU_SIZE: [(i64, &str); 3] = [(11, "small"), (12, "normal"), (13, "large")];
pub const MENU_OPACITY: [(i64, f64); 4] = [(21, 1.0), (22, 0.85), (23, 0.7), (24, 0.5)];
pub const MENU_KEEP: i64 = 31;
pub const MENU_CLOSE: i64 = 41;
pub const MENU_HIDE: i64 = 61;
pub const MENU_LOCK: i64 = 62; // 1.14.0 위치 고정 [사용자 2026-10-15]
pub const LOCK_LABEL: &str = "위치 고정";
pub const MENU_BIGGER: i64 = 71;
pub const MENU_SMALLER: i64 = 72;
pub const MENU_SCALE100: i64 = 73;
pub const MENU_TOP: i64 = 81;
pub const MENU_SETTINGS: i64 = 82;
pub const MENU_LAUNCHER: i64 = 83;
pub const MENU_SHOW0: i64 = 90; // 표시 항목(`clockstyle::SHOW_KEYS` 순)
pub const MENU_POS0: i64 = 110; // 위치(`pos_items` 순)

/// 할 일 탭 시계의 자리 — 원본 CLOCK_POSITIONS·CLOCK_POS_LABEL
pub const CLOCK_POSITIONS: [&str; 7] = ["tr", "tl", "br", "bl", "free", "float", "desktop"];
pub const CLOCK_POS_LABEL: [(&str, &str); 7] = [
    ("tr", "탭 안 오른쪽 위"),
    ("tl", "탭 안 왼쪽 위"),
    ("br", "탭 안 오른쪽 아래"),
    ("bl", "탭 안 왼쪽 아래"),
    ("free", "탭 안 끌어 놓은 자리"),
    ("float", "앱 안 떠 있는 창"),
    ("desktop", "바탕화면 시계(창 밖)"),
];

fn pos_label(k: &str) -> &'static str {
    CLOCK_POS_LABEL.iter().find(|x| x.0 == k).map_or("", |x| x.1)
}

/// 위치 하위 메뉴 `[(자리 키, 글자)]` — 끌어 놓은 자리(`free`)는 탭에서만 — 원본 `pos_items`
pub fn pos_items() -> Vec<(&'static str, &'static str)> {
    CLOCK_POSITIONS.iter().filter(|k| **k != "free").map(|k| (*k, pos_label(k))).collect()
}

/// 우클릭 메뉴 한 칸 — 화면이 그대로 그린다
#[derive(Debug, Clone, PartialEq)]
pub enum MenuItem {
    Sep,
    Item { id: i64, text: String, checked: bool },
    Sub { text: String, items: Vec<MenuItem> },
}

impl MenuItem {
    pub fn to_value(&self) -> Value {
        match self {
            MenuItem::Sep => json!("-"),
            MenuItem::Item { id, text, checked } => json!({"id": id, "text": text, "checked": checked}),
            MenuItem::Sub { text, items } => json!({"sub": text, "items": items.iter().map(MenuItem::to_value).collect::<Vec<_>>()}),
        }
    }
}

fn it(id: i64, text: impl Into<String>, checked: bool) -> MenuItem {
    MenuItem::Item { id, text: text.into(), checked }
}

fn size_label(k: &str) -> &'static str {
    match k {
        "small" => "작게",
        "normal" => "보통",
        _ => "크게",
    }
}

/// 위젯 우클릭 메뉴 — 원본 `menu_items`. 원본의 "색: 앱 테마 따르기·어둡게·밝게·CAD 느낌"(51~54)은 딥 테마가 어두운 판 하나라 옮기지 않았다(docs/stage3/float.md)
pub fn menu_items(state: &DeskState, style: &CS::Style) -> Vec<MenuItem> {
    let step = (CS::SCALE_STEP * 100.0).round() as i64;
    let mut v = vec![
        it(1, "디지털", state.mode == "digital"),
        it(2, "아날로그", state.mode == "analog"),
        MenuItem::Sep,
        it(MENU_BIGGER, format!("크게 (+{step}%)"), false),
        it(MENU_SMALLER, format!("작게 (−{step}%)"), false),
        it(MENU_SCALE100, format!("크기 100%  (지금 {})", CS::scale_label(state.scale)), false),
    ];
    for (id, k) in MENU_SIZE {
        let sc = CS::SCALE_OF.iter().find(|x| x.0 == k).map_or(1.0, |x| x.1);
        v.push(it(id, format!("크기: {}", size_label(k)), (state.scale - sc).abs() < 1e-6));
    }
    v.push(MenuItem::Sep);
    let sv = style.to_value();
    for (i, (key, label)) in CS::SHOW_KEYS.iter().enumerate() {
        v.push(it(MENU_SHOW0 + i as i64, *label, sv.get(*key) == Some(&Value::Bool(true))));
    }
    v.push(MenuItem::Sep);
    for (id, o) in MENU_OPACITY {
        let text = if o < 1.0 { format!("투명도 {}%", ((1.0 - o) * 100.0).round() as i64) } else { "불투명".to_string() };
        v.push(it(id, text, (state.opacity - o).abs() < 0.01));
    }
    v.push(MenuItem::Sep);
    v.push(MenuItem::Sub {
        text: "위치 (지금: 바탕화면 시계)".into(),
        items: pos_items().iter().enumerate().map(|(i, (k, label))| it(MENU_POS0 + i as i64, *label, *k == "desktop")).collect(),
    });
    v.push(MenuItem::Sep);
    v.push(it(MENU_TOP, "맨 위에 고정", state.ontop));
    v.push(it(MENU_LOCK, LOCK_LABEL, state.locked)); // 1.14.0 — 자리: 맨 위에 고정 바로 아래 [사용자 2026-10-15]
    v.push(it(MENU_HIDE, if state.menu_hidden { "시계 메뉴 보이기" } else { "시계 메뉴 숨기기" }, false));
    v.push(MenuItem::Sep);
    v.push(it(MENU_SETTINGS, "시계 설정…(설정 [시계])", false));
    v.push(it(MENU_LAUNCHER, "ErgoHub 열기 (더블클릭)", false));
    v.push(MenuItem::Sep);
    v.push(it(MENU_CLOSE, "위젯 닫기", false));
    v
}

/// 메뉴 선택의 결과 — 바뀐 상태와 저장하지 않는 신호(원본 `apply_menu` 가 상태 사본에 넣던 `show`·`action`·`move_to`)
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub state: DeskState,
    /// 표시 항목 키 — 모양 설정(`clock.style`)을 바꾼다
    pub show: Option<&'static str>,
    /// "settings"(설정 [시계] 열기)·"launcher"(ErgoHub 열기)
    pub action: Option<&'static str>,
    /// 할 일 탭 시계 자리로 옮기기 — 위젯은 닫힌다
    pub move_to: Option<&'static str>,
}

/// 메뉴 선택 → 바뀐 상태(순수 함수) — 원본 `apply_menu`. 닫기는 `on=false`
pub fn apply_menu(state: &DeskState, choice: i64) -> Applied {
    let mut st = state.clone();
    let mut out = Applied { state: DeskState::default(), show: None, action: None, move_to: None };
    if let Some((_, m)) = MENU_MODE.iter().find(|x| x.0 == choice) {
        st.mode = m.to_string();
    } else if let Some((_, s)) = MENU_SIZE.iter().find(|x| x.0 == choice) {
        st.size = s.to_string();
        st.scale = CS::SCALE_OF.iter().find(|x| x.0 == *s).map_or(1.0, |x| x.1);
    } else if [MENU_BIGGER, MENU_SMALLER, MENU_SCALE100].contains(&choice) {
        st.scale = if choice == MENU_SCALE100 { 1.0 } else { CS::scale_step(st.scale, if choice == MENU_BIGGER { 1 } else { -1 }) };
        st.size = CS::size_name(st.scale).to_string();
    } else if let Some((_, o)) = MENU_OPACITY.iter().find(|x| x.0 == choice) {
        st.opacity = *o;
    } else if choice == MENU_KEEP {
        st.keep = !st.keep;
    } else if choice == MENU_CLOSE {
        st.on = false;
    } else if choice == MENU_HIDE {
        st.menu_hidden = !st.menu_hidden;
    } else if choice == MENU_TOP {
        st.ontop = !st.ontop;
    } else if choice == MENU_LOCK {
        st.locked = !st.locked;
    } else if choice == MENU_SETTINGS {
        out.action = Some("settings");
    } else if choice == MENU_LAUNCHER {
        out.action = Some("launcher");
    } else if (MENU_SHOW0..MENU_SHOW0 + CS::SHOW_KEYS.len() as i64).contains(&choice) {
        out.show = Some(CS::SHOW_KEYS[(choice - MENU_SHOW0) as usize].0);
    } else if (MENU_POS0..MENU_POS0 + pos_items().len() as i64).contains(&choice) {
        let key = pos_items()[(choice - MENU_POS0) as usize].0;
        if key != "desktop" {
            // 위치 고정 중에도 옮기고 고정은 그대로 둔다 [사용자 2026-10-15]
            out.move_to = Some(key);
            st.on = false;
        }
    }
    out.state = st;
    out
}

/// [✥] 손잡이로 끌어 옮겨도 되나(위치 고정이 꺼져 있을 때만) — 원본 `can_drag`
pub fn can_drag(state: &DeskState) -> bool {
    !state.locked
}

/// 위치 고정을 켤 때 지금 창 자리를 같이 남긴다(순수 함수) — 원본 `lock_position`
pub fn lock_position(state: &DeskState, pos: Option<(i64, i64)>) -> DeskState {
    let mut st = state.clone();
    if let (true, Some((x, y))) = (st.locked, pos) {
        st.x = x;
        st.y = y;
    }
    st
}

/// 할 일 탭 시계 자리(설정 `todo` 섹션) — 원본 `clock_pos_state`: `{"pos","xy":[0~1,0~1],"float":{"x","y","bg"}}`
pub fn clock_pos_state(sec: Option<&Value>) -> Value {
    let empty = Map::new();
    let sec = sec.and_then(Value::as_object).unwrap_or(&empty);
    let pos = sec.get("clock_pos").and_then(Value::as_str).filter(|p| CLOCK_POSITIONS.contains(p)).unwrap_or("tr");
    let xy = match sec.get("clock_xy").and_then(Value::as_array).filter(|a| a.len() >= 2) {
        Some(a) => match (a[0].as_f64(), a[1].as_f64()) {
            (Some(x), Some(y)) => [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)],
            _ => [1.0, 0.0],
        },
        None => [1.0, 0.0],
    };
    let fl = sec.get("clock_float").and_then(Value::as_object).cloned().unwrap_or_default();
    let (mut fx, mut fy, mut bg) = (60, 90, "solid");
    for (k, slot) in [("x", &mut fx), ("y", &mut fy)] {
        if let Some(Value::Number(n)) = fl.get(k) {
            if let Some(f) = n.as_f64() {
                *slot = f as i64;
            }
        }
    }
    if let Some(b) = fl.get("bg").and_then(Value::as_str).filter(|b| ["solid", "clear"].contains(b)) {
        bg = if b == "clear" { "clear" } else { "solid" };
    }
    json!({"pos": pos, "xy": xy, "float": {"x": fx, "y": fy, "bg": bg}})
}

// ---- 할 일 탭 안 시계(R0707 — 원본 ui/tabs/todo.py `TodoTab` 의 시계 자리·ui/clock.py `Clock`). 화면(web/js/tools/todo/clock.js)은 이 값을 보기만 한다

/// 모서리 자리의 상대 좌표 `(가로, 세로)` 0~1 — 원본 CORNER_FRAC
pub const CORNER_FRAC: [(&str, [f64; 2]); 4] = [("tl", [0.0, 0.0]), ("tr", [1.0, 0.0]), ("bl", [0.0, 1.0]), ("br", [1.0, 1.0])];
/// 탭 안 시계가 본문 가장자리에서 떨어진 간격(px) — 원본 `overlay_xy`·`frac_of` 의 `pad`
pub const OVERLAY_PAD: f64 = 4.0;

fn pyround4(x: f64) -> f64 {
    (x * 1e4).round_ties_even() / 1e4
}

/// 탭 안 시계 자리(상대 좌표 0~1) → 탭 본문 안 px(시계가 밖으로 나가지 않게) — 원본 `overlay_xy`
pub fn overlay_xy(frac: [f64; 2], box_wh: [f64; 2], clock_wh: [f64; 2], pad: f64) -> [i64; 2] {
    let ax = (box_wh[0] - clock_wh[0] - 2.0 * pad).max(0.0);
    let ay = (box_wh[1] - clock_wh[1] - 2.0 * pad).max(0.0);
    [(pad + ax * frac[0]) as i64, (pad + ay * frac[1]) as i64]
}

/// `overlay_xy` 거꾸로 — 끌어 놓은 px 자리 → 상대 좌표(창 크기가 바뀌어도 비율 유지) — 원본 `frac_of`
pub fn frac_of(px_xy: [f64; 2], box_wh: [f64; 2], clock_wh: [f64; 2], pad: f64) -> [f64; 2] {
    let rx = (box_wh[0] - clock_wh[0] - 2.0 * pad).max(1.0);
    let ry = (box_wh[1] - clock_wh[1] - 2.0 * pad).max(1.0);
    [pyround4(((px_xy[0] - pad) / rx).clamp(0.0, 1.0)), pyround4(((px_xy[1] - pad) / ry).clamp(0.0, 1.0))]
}

/// 칸이 좁아 시계가 안 들어가면(`too_wide`) 한 단계(옛 3단계) 작게, 넉넉해지면(`roomy`) 저장한 크기 쪽으로 한 단계. 저장 값은 바꾸지 않는다 —
/// 원본 `Clock.fit`. 바꿀 것이 없으면 `None`, 바꾸면 보일 배율
pub fn fit_scale(shown: f64, saved: f64, too_wide: bool, roomy: bool) -> Option<f64> {
    let rank = |s: f64| CS::SCALE_OF.iter().position(|x| x.0 == CS::size_name(s)).unwrap_or(1);
    let (cur, want) = (rank(shown), rank(saved));
    if too_wide && (cur > 0 || shown > CS::SCALE_OF[0].1 + 1e-6) {
        CS::SCALE_OF.iter().map(|x| x.1).filter(|v| *v < shown - 1e-6).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
    } else if roomy && !too_wide && shown < saved - 1e-6 {
        let nxt = CS::SCALE_OF.iter().map(|x| x.1).filter(|v| *v > shown + 1e-6).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v))));
        Some(match nxt {
            Some(n) if cur < want => n.min(saved),
            _ => saved,
        })
    } else {
        None
    }
}

/// 설정 `todo` 섹션 → 탭 안 시계의 저장된 모습 `{mode,size,scale,scale_label,pos,xy,float,locked,controls_hidden}`(틀린 값은 기본값) —
/// 원본 `core.local_state`(clock·clock_size)·`TodoTab.__init__`(clock_scale·clock_controls_hidden·clock_locked)·`clock_pos_state`.
/// 시계 단추 줄은 기본 숨김 [사용자 2026-11-05] — 옛 판이 자동 저장한 '보임'은 `clock_controls_moved` 가 없으면 숨김으로 본다
pub fn tab_clock_state(sec: Option<&Value>) -> Value {
    let empty = Map::new();
    let o = sec.and_then(Value::as_object).unwrap_or(&empty);
    let mode = o.get("clock").and_then(Value::as_str).filter(|m| ["digital", "analog"].contains(m)).unwrap_or("digital");
    let size = o.get("clock_size").and_then(Value::as_str).filter(|s| CS::SCALE_OF.iter().any(|x| x.0 == *s)).unwrap_or("normal");
    let scale = CS::norm_scale(Some(o.get("clock_scale").unwrap_or(&json!(size))), 1.0);
    let truthy = |k: &str| o.get(k).is_some_and(crate::py::truthy);
    let hidden = if truthy("clock_controls_moved") { o.get("clock_controls_hidden").is_none_or(crate::py::truthy) } else { true };
    let mut out = clock_pos_state(sec);
    if let Some(m) = out.as_object_mut() {
        m.insert("mode".into(), json!(mode));
        m.insert("size".into(), json!(size));
        m.insert("scale".into(), json!(scale));
        m.insert("scale_label".into(), json!(CS::scale_label(scale)));
        m.insert("locked".into(), json!(o.get("clock_locked") == Some(&Value::Bool(true)))); // 앱 안 시계 위치 고정(기본 꺼짐) [사용자 2026-11-06]
        m.insert("controls_hidden".into(), json!(hidden));
    }
    out
}

/// 자리 바꾸기 — 모서리면 그 모서리 좌표, `xy` 를 주면 그 좌표(0~1 로 맞춤). 모르는 자리는 `None` — 원본 `TodoTab.set_clock_pos`
pub fn tab_set_pos(pos: &str, cur_xy: [f64; 2], xy: Option<[f64; 2]>) -> Option<(&'static str, [f64; 2])> {
    let key = CLOCK_POSITIONS.iter().find(|p| **p == pos)?;
    let mut out = cur_xy;
    if let Some((_, f)) = CORNER_FRAC.iter().find(|c| c.0 == pos) {
        out = *f;
    }
    if let Some(p) = xy {
        out = [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)];
    }
    Some((key, out))
}

/// 시계 자리 이름(메뉴 글자) — 모르는 자리는 빈 글자
pub fn pos_text(pos: &str) -> &'static str {
    pos_label(pos)
}

/// 탭 안 시계가 그릴 값 — 바탕화면 시계와 같은 값(`tick_value`)을 이 탭의 모양·배율로
pub fn tab_view(mode: &str, scale: f64, style: &CS::Style, now: chrono::NaiveDateTime) -> Value {
    let scale = CS::norm_scale(Some(&json!(scale)), 1.0);
    let st = DeskState { mode: if mode == "analog" { "analog".into() } else { "digital".into() }, scale, size: CS::size_name(scale).into(), ..DeskState::default() };
    tick_value(&st, style, now)
}

/// 탭 안 시계의 우클릭 메뉴(원본 `clock_right_menu`)와 [위치] 단추 메뉴(원본 `clock_menu`) — 글자는 원본 그대로, 항목 번호 자리에 문자열 id.
/// 시계 색(`시계 색…`)은 딥 테마가 색을 고르지 않아(R0645) 옮기지 않았다 — 바탕화면 시계 메뉴와 같다. `float_bg` = 떠 있는 창 바탕("solid"·"clear")
pub fn tab_menu(mode: &str, scale: f64, pos: &str, locked: bool, controls_hidden: bool, float_bg: &str, style: &CS::Style) -> Value {
    let item = |id: String, text: String, checked: bool| json!({"id": id, "text": text, "checked": checked});
    let step = (CS::SCALE_STEP * 100.0).round() as i64;
    let sv = style.to_value();
    let on = |k: &str| sv.get(k) == Some(&Value::Bool(true));
    let mut v = vec![item("mode_digital".into(), "디지털".into(), mode == "digital"), item("mode_analog".into(), "아날로그".into(), mode == "analog")];
    let mut ps = vec![];
    for (k, label) in CLOCK_POS_LABEL {
        if k == "free" && pos != "free" {
            continue; // 끌어 놓은 자리는 [✥] 로 끌 때만 생긴다
        }
        ps.push(item(format!("pos_{k}"), label.into(), k == pos));
    }
    v.push(json!({"sub": format!("위치 (지금: {})", pos_label(pos)), "items": ps}));
    if pos != "desktop" {
        v.push(item("lock".into(), LOCK_LABEL.into(), locked)); // 바탕화면 시계는 자기 우클릭 메뉴의 [위치 고정]을 쓴다
    }
    v.push(json!("-"));
    v.push(item("bigger".into(), format!("크게 (+{step}%)"), false));
    v.push(item("smaller".into(), format!("작게 (−{step}%)"), false));
    v.push(item("scale_100".into(), format!("크기 100%  (지금 {})", CS::scale_label(scale)), false));
    let sizes: Vec<Value> = CS::SCALE_OF.iter().map(|(k, sc)| item(format!("size_{k}"), format!("크기: {}", size_label(k)), (scale - sc).abs() < 1e-6)).collect();
    v.push(json!({"sub": "크기 단계", "items": sizes}));
    v.push(json!("-"));
    let shows: Vec<Value> = CS::SHOW_KEYS.iter().map(|(k, label)| item(format!("show_{k}"), (*label).into(), on(k))).collect();
    v.push(json!({"sub": "표시 항목", "items": shows}));
    let mut shape: Vec<Value> = CS::FONTS.iter().map(|k| item(format!("font_{k}"), format!("디지털: {}", CS::FONT_LABEL.iter().find(|x| x.0 == *k).map_or("", |x| x.1)), style.font == *k)).collect();
    shape.push(item("bold".into(), "디지털: 굵게".into(), style.bold));
    shape.push(json!("-"));
    shape.extend(CS::TICKS.iter().map(|k| item(format!("ticks_{k}"), format!("아날로그: {}", CS::TICK_LABEL.iter().find(|x| x.0 == *k).map_or("", |x| x.1)), style.ticks == *k)));
    shape.extend(CS::HANDS.iter().map(|k| item(format!("hands_{k}"), format!("아날로그: {}", CS::HAND_LABEL.iter().find(|x| x.0 == *k).map_or("", |x| x.1)), style.hands == *k)));
    v.push(json!({"sub": "모양", "items": shape}));
    v.push(json!("-"));
    v.push(item("settings".into(), "시계 설정…(설정 [시계])".into(), false));
    v.push(item("controls".into(), if controls_hidden { "시계 메뉴 보이기" } else { "시계 메뉴 숨기기" }.into(), false));
    // [위치] 단추 — 자리 전부(끌어 놓은 자리 포함), 떠 있는 창이면 반투명 바탕
    let mut pm = vec![json!({"head": "시계 자리"})];
    for (k, label) in CLOCK_POS_LABEL {
        if k == "float" {
            pm.push(json!("-"));
        }
        pm.push(item(format!("pos_{k}"), label.into(), k == pos));
    }
    if pos == "float" {
        pm.push(item("float_bg".into(), "반투명 바탕".into(), float_bg == "clear"));
    }
    json!({"menu": v, "pos_menu": pm})
}

// ---- 창이 그릴 값(화면은 이것을 보기만 한다)

/// 지금 시각(현지) — 창 쪽 크레이트가 chrono 를 따로 들이지 않게
pub fn now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// 글자 높이 한 칸의 px(원본 `tab.em()` 자리 — 딥 테마의 본문 글자 14px × 줄 높이 1.4 ≈ 20)
pub const EM_PX: f64 = 20.0;
/// 디지털 시각의 제목·본문 기준 px(원본 `PX_TITLE`·`PX_NORMAL` 자리)
pub const TITLE_PX: f64 = 34.0;
pub const NORMAL_PX: f64 = 22.0;

/// 시계 창이 한 번(1초에 한 번) 그릴 값 — 상태·모양과 글자·바늘·크기. 단위는 100% 글자 배율 기준 px
pub fn tick_value(state: &DeskState, style: &CS::Style, now: chrono::NaiveDateTime) -> Value {
    let (a_date, a_day) = CS::analog_lines(now, style);
    let diam = CS::analog_px(state.scale, EM_PX);
    let (c, r) = (diam as f64 / 2.0, diam as f64 / 2.0 - 2.0);
    let h = CS::clock_hands(now, c, c, r);
    let hk = CS::HAND_K.iter().find(|x| x.0 == style.hands).map_or(1.0, |x| x.1);
    let d = diam as f64;
    json!({
        "state": state.to_value(), "style": style.to_value(),
        "time": CS::time_text(now, style), "date": CS::date_text(now, style), "a_date": a_date, "a_day": a_day,
        "time_px": CS::digital_px(Some(&json!(state.scale)), TITLE_PX, NORMAL_PX).max(8.0),
        "diam": diam, "r": r,
        "hands": {"hour": [h.hour.0, h.hour.1], "minute": [h.minute.0, h.minute.1], "second": [h.second.0, h.second.1]},
        "hand_w": {"hour": (d / 22.0 * hk).max(1.5), "minute": (d / 34.0 * hk).max(1.2), "second": 1.0, "hub": (d / 28.0).max(2.0)},
        "ticks": CS::tick_marks(&style.ticks).iter().map(|(i, n, major)| json!([i, n, major])).collect::<Vec<_>>(),
        "scale_label": CS::scale_label(state.scale),
    })
}
