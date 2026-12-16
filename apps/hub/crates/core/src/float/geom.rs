//! 창 위치·크기·맨 위 고정 기억(설정 `ui_window` 섹션) — 원본 core/float_window.py 의 "창 위치·크기" 와 "맨 위에 고정" 절.
//! `{ "<창 키>": {"x","y","width","height","ontop"} }`. 창 키: 탭 새 창 = 인스턴스 id(`todo#2`), 도구 모음 새 창 = `toolbox_window`.

use serde_json::{Map, Value};

use crate::settings;

pub const SECTION: &str = "ui_window"; // 원본 float_window.SECTION
pub const GEOM_MIN: (i64, i64) = (320, 240); // 이보다 작은 크기는 저장·복원하지 않는다(최소화 상태 등) — 원본 GEOM_MIN
pub const ONTOP_KEY: &str = "ontop";
/// 도구 모음 새 창의 `ui_window` 자리 — 원본 toolbox_window.KEY
pub const TOOLBOX_KEY: &str = "toolbox_window";

/// 원본 `_int`: bool·숫자 아님·NaN 은 None, 소수는 버림(`int(v)`)
fn int_of(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f as i64)),
        _ => None,
    }
}

/// 저장된 값 → `{x,y,width,height}` 중 쓸 수 있는 것만(크기는 `GEOM_MIN`~10000, 자리는 ±100000) — 원본 `norm_geom`
pub fn norm_geom(v: Option<&Value>) -> Map<String, Value> {
    let mut out = Map::new();
    let empty = Map::new();
    let v = v.and_then(Value::as_object).unwrap_or(&empty);
    for (k, lo) in [("width", GEOM_MIN.0), ("height", GEOM_MIN.1)] {
        if let Some(n) = int_of(v.get(k)).filter(|n| (lo..=10000).contains(n)) {
            out.insert(k.to_string(), n.into());
        }
    }
    if let (Some(x), Some(y)) = (int_of(v.get("x")), int_of(v.get("y"))) {
        if x.abs() <= 100000 && y.abs() <= 100000 {
            out.insert("x".into(), x.into());
            out.insert("y".into(), y.into());
        }
    }
    out
}

/// 설정 전체에서 창 `iid` 의 기억 — 원본 `geom_of`
pub fn geom_of(data: &Value, iid: &str) -> Map<String, Value> {
    norm_geom(data.get(SECTION).and_then(|s| s.get(iid)))
}

/// 닫을 때 저장할 값 — 최소화 상태·너무 작은 크기는 빼고, 크기는 배율 100% 기준으로 — 원본 `geom_to_save`
pub fn geom_to_save(x: i64, y: i64, w: i64, h: i64, scale: f64, minimized: bool) -> Map<String, Value> {
    let mut out = Map::new();
    if minimized {
        return out;
    }
    let k = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let (w, h) = ((w as f64 / k) as i64, (h as f64 / k) as i64);
    if w >= GEOM_MIN.0 && h >= GEOM_MIN.1 {
        out.insert("width".into(), w.into());
        out.insert("height".into(), h.into());
    }
    if x > -30000 && y > -30000 {
        // 최소화 창은 -32000
        out.insert("x".into(), x.into());
        out.insert("y".into(), y.into());
    }
    out
}

/// 창 `iid` 의 기억에 값을 얹어 저장(빈 값은 저장 안 함) — 원본 `save_geom`
pub fn save_geom(iid: &str, values: &Map<String, Value>, path: Option<&std::path::Path>) -> Result<(), settings::Error> {
    if values.is_empty() {
        return Ok(());
    }
    let mut sec = Map::new();
    sec.insert(iid.to_string(), Value::Object(values.clone()));
    settings::update_section(SECTION, &Value::Object(sec), path).map(|_| ())
}

/// 창의 제목 줄 부근(위 40px)이 `rect`(가상 화면 x, y, 너비, 높이) 안에 조금이라도 보이나 — 모니터를 뺐으면 거짓. `rect` 가 없으면 참 — 원본 `on_screen`
pub fn on_screen(x: i64, y: i64, w: i64, h: i64, rect: Option<(i64, i64, i64, i64)>) -> bool {
    let Some((rx, ry, rw, rh)) = rect else { return true };
    let top_h = h.min(40);
    x + w > rx + 40 && x < rx + rw - 40 && y + top_h > ry && y < ry + rh - 20
}

/// 새 창 제목 — `"할 일 관리 (2) — ErgoHub"`. 빈 이름이면 앱 이름만 — 원본 `window_title`
pub fn window_title(label: &str, app_name: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        app_name.to_string()
    } else {
        format!("{label} — {app_name}")
    }
}

/// 창 `key` 가 맨 위에 고정인가(없으면 거짓) — 원본 `ontop_of`
pub fn ontop_of(data: &Value, key: &str) -> bool {
    data.get(SECTION).and_then(|s| s.get(key)).and_then(|e| e.get(ONTOP_KEY)) == Some(&Value::Bool(true))
}

/// 창 `key` 의 맨 위 고정을 `ui_window` 에(같은 자리의 위치·크기는 그대로) — 원본 `save_ontop`
pub fn save_ontop(key: &str, on: bool, path: Option<&std::path::Path>) -> Result<(), settings::Error> {
    let mut ent = Map::new();
    ent.insert(ONTOP_KEY.into(), Value::Bool(on));
    save_geom(key, &ent, path)
}

/// Tauri 창 라벨 — `float-<종류>-<n>`(종류: tab·toolbox·clock·meeting·alarm). 인스턴스 id(`todo#2`)·회의 id 는 라벨에 못 쓰는 글자가 있어 `n` 은 순번이고, 대응은 앱이 들고 있다.
pub fn label_of(kind: &str, n: u32) -> String {
    format!("float-{kind}-{n}")
}

/// 라벨 → (종류, 순번). 틀리면 None
#[cfg(test)]
pub fn parse_label(label: &str) -> Option<(&str, u32)> {
    let rest = label.strip_prefix("float-")?;
    let (kind, n) = rest.rsplit_once('-')?;
    Some((kind, n.parse().ok()?))
}
