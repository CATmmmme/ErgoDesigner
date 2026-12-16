//! 설정 창 쪽 값 규칙 — 창·알림(트레이 두 키)·색상 라벨 띠 굵기·시계 색·시계 모양. 원본: `ui/settings_dialog.py`(WindowPage·ClockPage)·`ui/labelmark.py`·
//! `ui/theme.py`(시계 색)·`core/clockstyle.py`. 화면은 값을 그리고 이 함수들이 다듬어 저장한다.
//!
//! 시계 모양·크기의 규칙(상수·다듬기·저장)은 W8(플로팅)의 `float/clockstyle.rs`·`float/desk.rs` 한 곳이다 — 여기서 따로 갖지 않고 부른다.

use serde_json::{json, Value};

use crate::float::{clockstyle as CS, desk};
use crate::settings;

pub(crate) fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  창·알림(원본 WindowPage) — `ui.tray_icon`(기본 켬)·`ui.tray_close`(기본 켬, R0654)
// ════════════════════════════════════════════════════════════════════════
pub const WINDOW_KEYS: [&str; 2] = ["tray_icon", "tray_close"];

pub fn window_state(ui: &Value) -> Value {
    json!({"tray_icon": truthy(ui.get("tray_icon"), true), "tray_close": truthy(ui.get("tray_close"), true)})
}

/// 저장할 키·값(알 수 없는 키·불리언이 아닌 값이면 오류)
pub fn window_value(key: &str, value: &Value) -> Result<(&'static str, Value), String> {
    let k = WINDOW_KEYS.iter().copied().find(|k| *k == key).ok_or_else(|| format!("저장할 수 없는 값입니다: {key}"))?;
    match value {
        Value::Bool(b) => Ok((k, json!(*b))),
        _ => Err(format!("{key} 는 켬·끔 값이어야 합니다")),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  색상 라벨 띠 굵기(원본 labelmark.size_name·custom_px·save_size)
// ════════════════════════════════════════════════════════════════════════
pub const LABEL_SIZES: [(&str, &str); 3] = [("small", "작게"), ("normal", "보통"), ("large", "크게")];
/// 직접 준 px 의 상한(띠가 제목을 덮지 않게)
pub const LABEL_BAR_MAX: i64 = 16;
pub const LABEL_SIZE_KEY: &str = "label_size";
pub const LABEL_PX_KEY: &str = "label_px";

pub fn label_size_name(ui: &Value) -> &'static str {
    let v = ui.get(LABEL_SIZE_KEY).and_then(Value::as_str);
    LABEL_SIZES.iter().map(|(k, _)| *k).find(|k| Some(*k) == v).unwrap_or("normal")
}

/// 직접 준 px — 1~32 이면 그 값, 아니면 0(단계 크기). 원본은 읽을 때 32 까지 받고 저장·사용 때 16 으로 자른다.
pub fn label_custom_px(ui: &Value) -> i64 {
    match ui.get(LABEL_PX_KEY) {
        Some(Value::Number(n)) => n.as_f64().filter(|f| (1.0..=32.0).contains(f)).map_or(0, |f| f as i64),
        _ => 0,
    }
}

pub fn label_state(ui: &Value) -> Value {
    json!({"size": label_size_name(ui), "px": label_custom_px(ui), "max": LABEL_BAR_MAX,
           "sizes": LABEL_SIZES.iter().map(|(k, t)| json!({"key": k, "label": t})).collect::<Vec<_>>()})
}

/// 저장할 `ui` 값들 — 크기는 알 수 없는 이름이면 "normal", px 는 1~16 이 아니면 0
pub fn label_values(size: &str, px: Option<i64>) -> Vec<(&'static str, Value)> {
    let name = LABEL_SIZES.iter().map(|(k, _)| *k).find(|k| *k == size).unwrap_or("normal");
    let mut out = vec![(LABEL_SIZE_KEY, json!(name))];
    if let Some(p) = px {
        out.push((LABEL_PX_KEY, json!(if (1..=LABEL_BAR_MAX).contains(&p) { p } else { 0 })));
    }
    out
}

// ════════════════════════════════════════════════════════════════════════
//  시계 색(원본 theme.norm_hex·norm_clock_theme·load/save_clock_theme) — `clock.theme`
// ════════════════════════════════════════════════════════════════════════
pub const CLOCK_SECTION: &str = CS::SECTION;
pub const CLOCK_THEME_KEY: &str = "theme";
pub use drawbom_theme::CLOCK_COLOR_KEYS;

/// `"#rrggbb"`·`"rrggbb"` → 소문자 `"#rrggbb"`, 아니면 None. 원본이 받는 `[r, g, b]` 는 여기서는 받지 않는다.
pub fn norm_hex(v: &Value) -> Option<String> {
    v.as_str().and_then(|_| drawbom_theme::norm_hex(v))
}

/// 시계 색 다듬기 — `follow`(기본 참) + 색 여섯(없거나 틀리면 빈 글자). `[r, g, b]` 모양 색은 빈 글자.
pub fn norm_clock_theme(v: Option<&Value>) -> Value {
    let mut v = v.cloned().unwrap_or_default();
    if let Some(m) = v.as_object_mut() {
        m.retain(|_, x| !x.is_array());
    }
    drawbom_theme::norm_clock_theme(Some(&v))
}

pub fn clock_theme_load() -> Value {
    norm_clock_theme(settings::get_section(CLOCK_SECTION, None).get(CLOCK_THEME_KEY))
}

/// 바꾼 것만 얹어 저장한다(최신 저장값 위에 — 다른 곳이 바꾼 색을 덮지 않게, 원본 1.6.1). `follow` 없이 색만 오면 따르기를 끈다(원본 `set_color`).
pub fn clock_theme_set(values: &Value) -> Result<Value, String> {
    let mut cur = clock_theme_load();
    let o = cur.as_object_mut().ok_or("시계 색 모양 오류")?;
    let given_follow = values.get("follow").and_then(Value::as_bool);
    let mut color_given = false;
    for (k, _) in CLOCK_COLOR_KEYS {
        if let Some(v) = values.get(k) {
            color_given = true;
            o.insert(k.into(), json!(norm_hex(v).unwrap_or_default()));
        }
    }
    match given_follow {
        Some(f) => o.insert("follow".into(), json!(f)),
        None if color_given => o.insert("follow".into(), json!(false)),
        None => None,
    };
    let v = norm_clock_theme(Some(&cur));
    settings::update_section(CLOCK_SECTION, &json!({ CLOCK_THEME_KEY: v.clone() }), None).map_err(|e| e.to_string())?;
    Ok(v)
}

// ════════════════════════════════════════════════════════════════════════
//  시계 모양(원본 clockstyle.norm_style·save_style) — `clock.style`. 상수·다듬기·저장은 W8 의 `float::clockstyle` 한 곳이 갖고, 여기는 그것을 부른다(R0636 link)
// ════════════════════════════════════════════════════════════════════════
/// 모양 읽기 — `clockstyle::load_style`
pub fn clock_style_load() -> Value {
    CS::load_style(None).to_value()
}

/// 모양 값을 얹어 저장한다 — 목록에 없는 키는 버린다(`clockstyle::save_style`). 저장한 모양.
pub fn clock_style_set(values: &Value) -> Result<Value, String> {
    CS::save_style(values, None).map(|s| s.to_value()).map_err(|e| e.to_string())
}

// ════════════════════════════════════════════════════════════════════════
//  바탕화면 시계 위젯 크기(원본 ClockPage.set_desk_scale) — `clock.desktop.scale`, 규칙은 `float::desk`·`clockstyle`
// ════════════════════════════════════════════════════════════════════════
/// 지금 저장된 배율(1.0 = 100%)
pub fn clock_desk_scale() -> f64 {
    desk::load_state(None).scale
}

/// 배율 저장 — 범위·단위로 다듬는다(`clockstyle::norm_scale`). 숫자가 아니면 오류. 저장한 배율.
pub fn clock_desk_scale_set(v: &Value) -> Result<f64, String> {
    if !v.is_number() {
        return Err("배율은 숫자여야 합니다".into());
    }
    let scale = CS::norm_scale(Some(v), 1.0);
    desk::save_state(&json!({"scale": scale}), None).map(|s| s.scale).map_err(|e| format!("시계 크기를 저장하지 못했습니다 — {e}"))
}

fn labels(items: &[(&str, &str)]) -> Vec<Value> {
    items.iter().map(|(k, t)| json!({"key": k, "label": t})).collect()
}

/// 시계 쪽 화면이 그릴 값 — 색·모양·보기 목록·바탕화면 시계 크기
pub fn clock_state() -> Value {
    json!({
        "theme": clock_theme_load(), "colors": labels(&CLOCK_COLOR_KEYS), "style": clock_style_load(),
        "spec": {"show": labels(&CS::SHOW_KEYS), "fonts": labels(&CS::FONT_LABEL), "ticks": labels(&CS::TICK_LABEL), "hands": labels(&CS::HAND_LABEL), "round_max": CS::ROUND_MAX, "alpha_min": CS::ALPHA_MIN},
        "desk": {"scale": clock_desk_scale(), "min": CS::SCALE_MIN, "max": CS::SCALE_MAX, "step": CS::SCALE_STEP},
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::EnvGuard;

    fn env() -> (tempfile::TempDir, EnvGuard) {
        let d = tempfile::tempdir().unwrap();
        let g = EnvGuard::new(&[("ERGOHUB_USER_DIR", Some(d.path().to_str().unwrap()))]);
        (d, g)
    }

    #[test]
    fn window_defaults_and_validation() {
        assert_eq!(window_state(&json!({})), json!({"tray_icon": true, "tray_close": true}));
        assert_eq!(window_state(&json!({"tray_close": false})), json!({"tray_icon": true, "tray_close": false})); // 적어 둔 값은 기본값보다 앞선다
        assert_eq!(window_state(&json!({"tray_close": null})), json!({"tray_icon": true, "tray_close": true}));
        assert_eq!(window_state(&json!({"tray_icon": false, "tray_close": 1})), json!({"tray_icon": false, "tray_close": true}));
        assert_eq!(window_value("tray_close", &json!(true)).unwrap(), ("tray_close", json!(true)));
        assert!(window_value("font_scale", &json!(true)).is_err());
        assert!(window_value("tray_icon", &json!("예")).is_err());
    }

    #[test]
    fn label_size_rules_follow_original() {
        assert_eq!(label_size_name(&json!({"label_size": "large"})), "large");
        assert_eq!(label_size_name(&json!({"label_size": "huge"})), "normal");
        assert_eq!(label_custom_px(&json!({"label_px": 12})), 12);
        assert_eq!(label_custom_px(&json!({"label_px": 33})), 0);
        assert_eq!(label_custom_px(&json!({"label_px": true})), 0);
        assert_eq!(label_values("zzz", Some(20)), vec![("label_size", json!("normal")), ("label_px", json!(0))]);
        assert_eq!(label_values("small", Some(16)), vec![("label_size", json!("small")), ("label_px", json!(16))]);
        assert_eq!(label_values("large", None), vec![("label_size", json!("large"))]);
    }

    #[test]
    fn hex_and_clock_theme_follow_original() {
        assert_eq!(norm_hex(&json!("#ABCDEF")).as_deref(), Some("#abcdef"));
        assert_eq!(norm_hex(&json!(" 12ab34 ")).as_deref(), Some("#12ab34"));
        assert_eq!(norm_hex(&json!("#12ab3")), None);
        assert_eq!(norm_hex(&json!("#12ab3g")), None);
        let t = norm_clock_theme(Some(&json!({"follow": "x", "bg": "#FFFFFF", "fg": "not"})));
        assert_eq!(t, json!({"follow": true, "bg": "#ffffff", "fg": "", "date": "", "accent": "", "border": "", "hand": ""}));
        assert_eq!(t.as_object().unwrap().keys().collect::<Vec<_>>(), ["follow", "bg", "fg", "date", "accent", "border", "hand"]);
    }

    #[test]
    fn clock_theme_set_merges_over_latest_file() {
        let (_d, _g) = env();
        assert_eq!(clock_theme_load()["follow"], json!(true));
        // 색 하나만 오면 따르기를 끈다 — 다른 색은 그대로(1.6.1)
        clock_theme_set(&json!({"bg": "#111111"})).unwrap();
        // 다른 곳이 먼저 바꾼 색이 있어도 덮지 않는다
        settings::update_section("clock", &json!({"theme": {"fg": "#222222"}}), None).unwrap();
        let v = clock_theme_set(&json!({"accent": "#333333"})).unwrap();
        assert_eq!(v["follow"], json!(false));
        assert_eq!((v["bg"].as_str(), v["fg"].as_str(), v["accent"].as_str()), (Some("#111111"), Some("#222222"), Some("#333333")));
        // follow 를 같이 주면 그 값(되돌리기: 따르기 켬 + 색 비움)
        let r = clock_theme_set(&json!({"follow": true, "bg": "", "fg": "", "date": "", "accent": "", "border": "", "hand": ""})).unwrap();
        assert_eq!(r, norm_clock_theme(None));
        assert_eq!(settings::get_section("clock", None)["theme"], r);
    }

    #[test]
    fn clock_style_normalizes_like_original() {
        let norm = |v: Value| CS::norm_style(Some(&v)).to_value();
        let s = norm(json!({"seconds": false, "font": "mono", "ticks": "x", "rounding": 99, "bg_alpha": 0.05, "bold": "yes"}));
        assert_eq!(s["seconds"], json!(false));
        assert_eq!(s["font"], json!("mono"));
        assert_eq!(s["ticks"], json!("12"));
        assert_eq!(s["rounding"], json!(30));
        assert_eq!(s["bg_alpha"], json!(0.2));
        assert_eq!(s["bold"], json!(false));
        assert_eq!(CS::norm_style(None).to_value(), json!({"seconds": true, "date": true, "weekday": true, "hour24": false, "ampm": true, "font": "title", "bold": false, "ticks": "12", "hands": "normal", "rounding": 8, "bg_alpha": 1.0, "show_next": false}));
        assert_eq!(norm(json!({"bg_alpha": 0.555}))["bg_alpha"], json!(0.56));
    }

    #[test]
    fn clock_style_set_keeps_other_keys_and_drops_unknown() {
        let (_d, _g) = env();
        settings::update_section("clock", &json!({"color": "#112233", "desktop": {"on": true}}), None).unwrap();
        let v = clock_style_set(&json!({"hands": "thick", "nonsense": 1, "rounding": 12})).unwrap();
        assert_eq!((v["hands"].as_str(), v["rounding"].as_i64()), (Some("thick"), Some(12)));
        assert!(v.get("nonsense").is_none());
        let sec = settings::get_section("clock", None);
        assert_eq!(sec["color"], json!("#112233"));
        assert_eq!(sec["desktop"], json!({"on": true}));
        assert_eq!(sec["style"], v);
        assert_eq!(clock_style_set(&json!({"hands": "bogus"})).unwrap()["hands"], json!("normal"), "틀린 값은 기본값으로(원본: 얹은 뒤 norm_style 이 기본값 위에서 다시 다듬음)");
    }

    #[test]
    fn clock_page_spec_is_the_single_clockstyle_source() {
        // 설정 쪽이 따로 상수를 갖지 않는다 — 화면에 가는 목록·범위가 W8 `clockstyle` 값 그대로
        let (_d, _g) = env();
        let st = clock_state();
        let keys = |v: &Value| v.as_array().unwrap().iter().map(|x| x["key"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(keys(&st["spec"]["show"]), CS::SHOW_KEYS.iter().map(|x| x.0.to_string()).collect::<Vec<_>>());
        assert_eq!(keys(&st["spec"]["fonts"]), CS::FONTS);
        assert_eq!(keys(&st["spec"]["ticks"]), CS::TICKS);
        assert_eq!(keys(&st["spec"]["hands"]), CS::HANDS);
        assert_eq!((st["spec"]["round_max"].as_i64(), st["spec"]["alpha_min"].as_f64()), (Some(CS::ROUND_MAX), Some(CS::ALPHA_MIN)));
        assert_eq!(st["spec"]["fonts"][0]["label"], json!("제목 글꼴"));
        assert_eq!(st["style"], CS::norm_style(None).to_value());
        assert_eq!((st["desk"]["min"].as_f64(), st["desk"]["max"].as_f64(), st["desk"]["step"].as_f64()), (Some(CS::SCALE_MIN), Some(CS::SCALE_MAX), Some(CS::SCALE_STEP)));
    }

    #[test]
    fn desk_clock_scale_follows_float_rules() {
        let (_d, _g) = env();
        assert_eq!(clock_desk_scale(), 1.0);
        assert_eq!(clock_desk_scale_set(&json!(1.5)).unwrap(), 1.5);
        assert_eq!(clock_desk_scale(), 1.5);
        assert_eq!(settings::get_section("clock", None)["desktop"]["scale"], json!(1.5));
        // 범위·단위는 W8 규칙(0.5~3.0, 0.1 단위)으로 다듬는다
        assert_eq!(clock_desk_scale_set(&json!(9)).unwrap(), 3.0);
        assert_eq!(clock_desk_scale_set(&json!(0.01)).unwrap(), 0.5);
        assert_eq!(clock_desk_scale_set(&json!(1.23)).unwrap(), 1.2);
        assert!(clock_desk_scale_set(&json!("크게")).is_err());
        // 다른 시계 설정(자리·켬)은 건드리지 않는다
        settings::update_section("clock", &json!({"desktop": {"on": true, "x": 70}}), None).unwrap();
        clock_desk_scale_set(&json!(2)).unwrap();
        let d = desk::load_state(None);
        assert_eq!((d.on, d.x, d.scale), (true, 70, 2.0));
    }
}
