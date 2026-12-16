//! 정리된 테마 → 색 표 — 원본 build_palette·_FORMULAS·_FLOOR·_accent_text·_status.

use serde_json::Value;

use crate::color::{contrast, is_light, mix, readable, Colors, Rgb, WHITE};
use crate::presets::UserColors;
use crate::theme::{base_preset, is_current, user_colors};

// 주요 색 자리(USER_COLOR_KEYS 순서) — 어느 색에 기대는지·무엇이 바뀌었는지를 비트로 적는다
const BG: u8 = 1;
const PANEL: u8 = 1 << 1;
const FG: u8 = 1 << 2;
const LINE: u8 = 1 << 3;
const ACCENT: u8 = 1 << 4;

pub(crate) struct Palette {
    /// 원본 PALETTE_KEYS + ACCENT_TEXT
    pub colors: Colors,
    pub light: bool,
    pub label_mix: [f64; 3],
}

/// (이름, 기대는 주요 색, 계산한 색)
fn formulas(&[bg, panel, fg, line, accent]: &UserColors) -> [(&'static str, u8, Rgb); 30] {
    let raised = |t| mix(panel, fg, t);
    let faded = |t| mix(fg, panel, t);
    let status = |light, dark| if is_light(bg) { light } else { dark };
    let accent_text = if contrast(accent, 0x080809) >= contrast(accent, WHITE) { 0x080809 } else { WHITE };
    [
        ("BG", BG, bg),
        ("PANEL", PANEL, panel),
        ("CARD", PANEL | FG, raised(0.035)),
        ("CARD_H", PANEL | FG, raised(0.07)),
        ("CARD_P", PANEL | BG, mix(panel, bg, 0.5)),
        ("FIELD", PANEL | FG, raised(0.045)),
        ("FIELD_H", PANEL | FG, raised(0.10)),
        ("FIELD_A", PANEL | FG | ACCENT, mix(raised(0.06), accent, 0.22)),
        ("FIELD_LINE", LINE | FG, mix(line, fg, 0.22)),
        ("LINE", LINE, line),
        ("LINE_HI", LINE | FG, mix(line, fg, 0.10)),
        ("FG", FG, fg),
        ("FG_DIM", FG | PANEL, faded(0.30)),
        ("FG_MUTE", FG | PANEL, faded(0.42)),
        ("FG_OFF", FG | PANEL, faded(0.62)),
        ("ACCENT", ACCENT, accent),
        ("ACCENT_H", ACCENT | FG, mix(accent, fg, 0.25)),
        ("ACCENT_P", ACCENT | BG, mix(accent, bg, 0.15)),
        ("ACCENT_T", ACCENT, accent_text),
        ("BTN", PANEL | FG, raised(0.06)),
        ("BTN_H", PANEL | FG, raised(0.11)),
        ("BTN_P", PANEL | FG, raised(0.035)),
        ("BTN_OFF", PANEL | FG, raised(0.02)),
        ("SEL", PANEL | ACCENT, mix(panel, accent, 0.22)),
        ("TRACK", PANEL | FG, raised(0.05)),
        ("TRACK_LINE", LINE | FG, mix(line, fg, 0.10)),
        ("OK", BG, status(0x15803d, 0x22c55e)),
        ("WARN", BG, status(0xb45309, 0xe0b160)),
        ("BAD", BG, status(0xdc2626, 0xf43f5e)),
        ("ACCENT2", BG, status(0x0e7490, 0x22d3ee)),
    ]
}

/// (이름, 대비 기준, 값을 흔드는 주요 색) — 그 주요 색을 바꿨고 기준에 못 미칠 때만 보정한다
const FLOOR: [(&str, f64, u8); 7] = [
    ("FG_DIM", 4.5, FG | PANEL | BG),
    ("FG_MUTE", 4.5, FG | PANEL | BG),
    ("OK", 4.5, BG | PANEL),
    ("WARN", 4.5, BG | PANEL),
    ("BAD", 4.5, BG | PANEL),
    ("FIELD_LINE", 3.0, LINE | FG | PANEL),
    ("ACCENT_T", 4.5, ACCENT),
];

/// `theme` 은 정리된 테마(normalize_theme 결과)
pub(crate) fn build_palette(theme: &Value) -> Palette {
    let preset = base_preset(theme);
    let look = if is_current(theme) { &preset.now } else { &preset.old };
    let c = user_colors(theme, &look.colors);
    let changed = (0..c.len()).filter(|&i| c[i] != look.colors[i]).fold(0, |bits, i| bits | 1 << i);
    let mut colors: Colors =
        formulas(&c).into_iter().map(|(key, deps, v)| (key, look.exact(key).filter(|_| deps & changed == 0).unwrap_or(v))).collect();
    let sheets = [colors["PANEL"], colors["CARD"], colors["BG"]];
    for (key, ratio, deps) in FLOOR {
        if deps & changed != 0 {
            let backgrounds: &[Rgb] = if key == "ACCENT_T" { &[colors["ACCENT"]] } else { &sheets };
            colors.insert(key, readable(colors[key], backgrounds, ratio));
        }
    }
    let [panel, card, bg] = sheets;
    colors.insert("ACCENT_TEXT", readable(colors["ACCENT_H"], &[panel, card, bg, colors["CARD_H"]], 4.5));
    let light = is_light(c[0]);
    Palette { colors, light, label_mix: if light { [0.22, 0.34, 0.42] } else { [0.30, 0.50, 0.55] } }
}
