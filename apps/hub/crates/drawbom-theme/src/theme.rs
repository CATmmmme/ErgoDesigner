//! 저장된 테마·사용자 프리셋 다듬기 — 원본 normalize_theme·_from_retired·norm_shape·norm_radii·norm_text_shape(+ core/fontcache 의
//! norm_char_width·norm_letter_spacing)·normalize_presets·resolve_preset·migrate_theme_name·custom_theme·preset_theme.

use std::collections::HashSet;

use serde_json::{json, Map, Value};

use crate::color::{hex, parse, strip};
use crate::presets::{self, Preset, UserColors, PRESETS, RETIRED, RETIRED_COLORS, USER_COLOR_KEYS};

const THEME_GEN: u32 = 2;
const DEFAULT_PRESET: &str = "dark";
const CUSTOM_PREFIX: &str = "custom:";
const CUSTOM_MAX: usize = 20;
const CUSTOM_NAME_MAX: usize = 30;

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn name_ok(name: &str) -> bool {
    (1..=CUSTOM_NAME_MAX).contains(&name.chars().count())
}

/// `"custom:<이름>"` 의 이름(빈 이름·30자 넘는 이름은 None)
fn custom_name(s: &str) -> Option<&str> {
    s.strip_prefix(CUSTOM_PREFIX).filter(|n| name_ok(n))
}

pub(crate) fn is_current(theme: &Value) -> bool {
    theme.get("gen").and_then(Value::as_f64) == Some(f64::from(THEME_GEN))
}

/// 저장값의 주요 색 다섯 — 없거나 틀리면 `default`
pub(crate) fn user_colors(v: &Value, default: &UserColors) -> UserColors {
    let cols = v.get("colors");
    std::array::from_fn(|i| cols.and_then(|c| c.get(USER_COLOR_KEYS[i])).and_then(parse).unwrap_or(default[i]))
}

fn colors_json(c: &UserColors) -> Value {
    USER_COLOR_KEYS.iter().zip(c).map(|(k, c)| (k.to_string(), json!(hex(*c)))).collect::<Map<_, _>>().into()
}

/// 파생 색의 기준이 되는 기본 프리셋(정리된 테마에서)
pub(crate) fn base_preset(theme: &Value) -> &'static Preset {
    presets::find(text(theme, "base")).or_else(|| presets::find(text(theme, "preset"))).unwrap_or(&PRESETS[0])
}

/// 원본 _from_retired — 없앤 프리셋은 밝게 기준으로. 주요 색이 그 프리셋 그대로면 밝게 색, 바꿨으면 그 색.
fn from_retired(v: &Value) -> Value {
    let (preset, base) = (text(v, "preset") == RETIRED, text(v, "base") == RETIRED);
    let mut out = v.clone();
    if preset || base {
        out["gen"] = json!(THEME_GEN);
    }
    if base {
        out["base"] = json!("light");
    }
    if preset {
        let kept = user_colors(v, &RETIRED_COLORS);
        out["preset"] = json!("light");
        out["colors"] = if kept == RETIRED_COLORS { json!({}) } else { colors_json(&kept) };
    }
    out
}

/// 저장값 → 온전한 테마(모르는 프리셋·깨진 색·범위 밖 값은 기본값). 세대 없는 기본 프리셋은 색을 안 바꿨으면 지금 색으로 올린다.
pub(crate) fn normalize_theme(v: &Value) -> Value {
    let v = &from_retired(v);
    let raw = text(v, "preset");
    let custom = custom_name(raw).is_some();
    let preset = if custom || presets::find(raw).is_some() { raw } else { DEFAULT_PRESET };
    let base = presets::find(text(v, if custom { "base" } else { "preset" })).unwrap_or(&PRESETS[0]);
    let mut colors = user_colors(v, &base.now.colors);
    let mut current = is_current(v);
    if !current && !custom {
        let unset = v.get("colors").and_then(Value::as_object).is_none_or(Map::is_empty);
        current = unset || colors == base.old.colors || colors == base.now.colors;
        if current {
            colors = base.now.colors;
        }
    }
    let spacing = text(v, "line_spacing");
    let mut out = json!({
        "preset": preset,
        "colors": colors_json(&colors),
        "font": font_file(text(v, "font")),
        "line_spacing": if ["compact", "normal", "wide"].contains(&spacing) { spacing } else { "normal" },
    });
    if current {
        out["gen"] = json!(THEME_GEN);
    }
    if custom {
        out["base"] = json!(base.key);
    }
    let shape = text(v, "shape");
    out["shape"] = json!(if ["sharp", "mid", "round"].contains(&shape) || custom_name(shape).is_some() { shape } else { "mid" });
    if custom_name(shape).is_some() {
        out["radii"] = radii(v.get("radii"));
    }
    let number = |key: &str| v.get(key).and_then(Value::as_f64);
    out["char_width"] = json!(number("char_width").map_or(100, |x| ((x / 5.0).round_ties_even() * 5.0).clamp(80.0, 120.0) as i64));
    let spacing = number("letter_spacing").map_or(0.0, |x| ((x * 2.0).round_ties_even() / 2.0).clamp(-2.0, 4.0));
    out["letter_spacing"] = if spacing.fract() == 0.0 { json!(spacing as i64) } else { json!(spacing) };
    out
}

/// 글꼴 파일 이름만(원본 os.path.basename·splitext, 윈도 규칙) — 글꼴 확장자가 아니면 빈 글자
fn font_file(s: &str) -> &str {
    let path = strip(s);
    let path = path.split_once(':').filter(|(drive, _)| drive.chars().count() == 1).map_or(path, |(_, rest)| rest);
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let ext = name.trim_start_matches('.').rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase());
    if ["ttf", "otf", "ttc"].contains(&ext.as_str()) { name } else { "" }
}

/// 둥글기 다섯 — 0~20 정수, 없거나 틀리면 '중간' 값
fn radii(v: Option<&Value>) -> Value {
    [("ctrl", 6), ("card", 10), ("tab", 6), ("check", 6), ("scroll", 6)]
        .into_iter()
        .map(|(k, mid)| {
            let x = v.and_then(|v| v.get(k)).and_then(Value::as_f64);
            (k.to_string(), json!(x.map_or(mid, |x| x.round_ties_even().clamp(0.0, 20.0) as i64)))
        })
        .collect::<Map<_, _>>()
        .into()
}

fn is_reserved(name: &str) -> bool {
    PRESETS.iter().any(|p| p.key == name || p.label == name)
}

/// 기본 프리셋 이름과 겹친 옛 이름 → "밝게 (내 것)"·"밝게 (내 것 2)" …
fn migrated_name(name: &str, taken: &HashSet<String>) -> String {
    let label = presets::find(name).map_or(name, |p| p.label);
    let mut new = format!("{label} (내 것)");
    let mut n = 2;
    while taken.contains(&new) {
        new = format!("{label} (내 것 {n})");
        n += 1;
    }
    new
}

/// 파이썬 str(name or "").strip()
fn preset_name(item: &Value) -> String {
    match item.get("name") {
        Some(Value::String(s)) => strip(s).to_string(),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => n.to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        _ => String::new(),
    }
}

/// 저장값 → 사용자 프리셋 목록(빈·긴·겹친 이름은 빼고 최대 20개, 기본 프리셋 이름은 새 이름으로 바꿔 보존)
fn normalize_presets(v: Option<&Value>) -> Vec<Value> {
    let items = v.and_then(Value::as_array).into_iter().flatten().filter(|it| it.is_object());
    let items: Vec<_> = items.map(|it| (it, preset_name(it))).filter(|(_, n)| name_ok(n)).collect();
    let mut taken: HashSet<String> = items.iter().map(|(_, n)| n.clone()).filter(|n| !is_reserved(n)).collect();
    let mut out: Vec<Value> = Vec::new();
    for (item, mut name) in items {
        let mut old = text(item, "old_name").to_string();
        if is_reserved(&name) {
            old = name;
            name = migrated_name(&old, &taken);
            taken.insert(name.clone());
        } else if out.iter().any(|p| p["name"] == name) {
            continue;
        }
        let mut p = custom_theme(item, &name);
        p["name"] = json!(name);
        if !old.is_empty() {
            p["old_name"] = json!(old);
        }
        out.push(p);
        if out.len() == CUSTOM_MAX {
            break;
        }
    }
    out
}

/// 사용자 프리셋 → 그 프리셋을 쓰는 테마
fn custom_theme(p: &Value, name: &str) -> Value {
    let mut theme = p.clone();
    theme["preset"] = json!(format!("{CUSTOM_PREFIX}{name}"));
    normalize_theme(&theme)
}

/// 이름으로 찾고, 없으면 바뀌기 전 이름으로
fn resolve_preset<'a>(presets: &'a [Value], name: &str) -> Option<&'a Value> {
    presets.iter().find(|p| p["name"] == name).or_else(|| presets.iter().find(|p| p.get("old_name").is_some_and(|o| o == strip(name))))
}

/// 설정 `ui` 섹션 → 지금 테마(원본 init_theme 앞부분 = migrate_theme_name)
pub(crate) fn theme_from_ui(ui: &Value) -> Value {
    let theme = normalize_theme(ui.get("theme").unwrap_or(&Value::Null));
    let presets = normalize_presets(ui.get("theme_presets"));
    match custom_name(text(&theme, "preset")).and_then(|n| resolve_preset(&presets, n)) {
        Some(p) => custom_theme(&theme, text(p, "name")),
        None => theme,
    }
}

/// 프리셋을 골랐을 때의 테마(원본 preset_theme, keep = `ui.theme`). 기본 프리셋은 색만 바꾸고 글꼴·줄 간격·모양은 유지,
/// 사용자 프리셋은 저장한 값 그대로. 없는 사용자 프리셋이면 지금 테마의 기준 프리셋, 모르는 이름이면 어둡게.
pub fn preset_theme(ui: &Value, preset: &str) -> Value {
    let mut theme = normalize_theme(ui.get("theme").unwrap_or(&Value::Null));
    let found = match preset.strip_prefix(CUSTOM_PREFIX) {
        Some(name) => match resolve_preset(&normalize_presets(ui.get("theme_presets")), name) {
            Some(p) => return custom_theme(p, text(p, "name")),
            None => base_preset(&theme),
        },
        None => presets::find(preset).unwrap_or(&PRESETS[0]),
    };
    theme["preset"] = json!(found.key);
    theme["gen"] = json!(THEME_GEN);
    theme["colors"] = colors_json(&found.now.colors);
    normalize_theme(&theme)
}
