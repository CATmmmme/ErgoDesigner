//! 시계 색(설정 `clock.theme`) — 원본 norm_clock_theme·clock_colors·clock_from_preset.

use serde_json::{json, Map, Value};

use crate::color::{hex, mix, norm_hex, parse, Colors};
use crate::palette::build_palette;
use crate::theme::preset_theme;

pub const CLOCK_COLOR_KEYS: [(&str, &str); 6] =
    [("bg", "바탕"), ("fg", "글자(시각)"), ("date", "날짜 글자"), ("accent", "초침·눈금 강조"), ("border", "테두리"), ("hand", "바늘(시·분)")];

/// 시계 색 다듬기 — `follow`(기본 참) + 색 여섯(없거나 틀리면 빈 글자). 키 순서는 원본 `CLOCK_DEFAULT`.
pub fn norm_clock_theme(v: Option<&Value>) -> Value {
    let get = |k: &str| v.and_then(|v| v.get(k));
    let mut out = Map::new();
    out.insert("follow".into(), json!(get("follow").and_then(Value::as_bool).unwrap_or(true)));
    for (k, _) in CLOCK_COLOR_KEYS {
        out.insert(k.into(), json!(get(k).and_then(norm_hex).unwrap_or_default()));
    }
    out.into()
}

/// 시계에 칠할 색 — 따르기면 앱 색, 아니면 고른 색(빈 값은 앱 색)
pub(crate) fn clock_colors(v: Option<&Value>, app: &Colors) -> Colors {
    let v = norm_clock_theme(v);
    let own = |k: &str| if v["follow"] == true { None } else { parse(&v[k]) };
    let [bg, fg, date, accent] =
        [("bg", "PANEL"), ("fg", "FG"), ("date", "FG_MUTE"), ("accent", "ACCENT")].map(|(k, name)| own(k).unwrap_or(app[name]));
    let line = mix(fg, bg, 0.55);
    Colors::from([
        ("bg", bg),
        ("fg", fg),
        ("date", date),
        ("accent", accent),
        ("face", mix(bg, fg, 0.06)),
        ("tick", mix(date, bg, 0.25)),
        ("tick_hi", mix(fg, bg, 0.15)),
        ("line", line),
        ("border", own("border").unwrap_or(line)),
        ("hand", own("hand").unwrap_or(fg)),
    ])
}

/// 테마 프리셋에서 시계 색 가져오기(따르기 끔) — `clock.theme` 에 저장할 값. 없는 프리셋이면 어둡게.
pub fn clock_from_preset(ui: &Value, preset: &str) -> Value {
    let app = build_palette(&preset_theme(&json!({"theme_presets": ui.get("theme_presets")}), preset)).colors;
    json!({"follow": false, "bg": hex(app["PANEL"]), "fg": hex(app["FG"]), "date": hex(app["FG_MUTE"]), "accent": hex(app["ACCENT"]), "border": "", "hand": ""})
}
