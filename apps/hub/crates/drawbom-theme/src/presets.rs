//! 기본 프리셋의 색 — 원본 PRESETS·_OLD_PRESETS·_RETIRED_COLORS·PRESET_LABELS.

use crate::color::Rgb;

/// 사용자가 고르는 주요 색 — 아래 색 배열([`UserColors`])의 순서(원본 USER_COLOR_KEYS)
pub(crate) const USER_COLOR_KEYS: [&str; 5] = ["bg", "panel", "fg", "line", "accent"];
pub(crate) type UserColors = [Rgb; 5];
type Exact = &'static [(&'static str, Rgb)];

/// 한 세대의 프리셋 값. `exact` 는 그 색이 기대는 주요 색을 안 바꿨을 때 쓰는 정확한 값(앞 묶음이 먼저).
pub(crate) struct Look {
    pub colors: UserColors,
    exact: &'static [Exact],
}

impl Look {
    pub(crate) fn exact(&self, key: &str) -> Option<Rgb> {
        self.exact.iter().copied().flatten().find(|(k, _)| *k == key).map(|(_, c)| *c)
    }
}

pub(crate) struct Preset {
    pub key: &'static str,
    pub label: &'static str,
    /// 지금 세대(gen 2)
    pub now: Look,
    /// 세대 표시가 없는 옛 저장본의 기준(1.32 까지)
    pub old: Look,
}

pub(crate) fn find(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

/// 없앤 프리셋 — 저장본을 알아보는 데만 쓴다
pub(crate) const RETIRED: &str = "orca";
pub(crate) const RETIRED_COLORS: UserColors = [0xf2f4f6, 0xffffff, 0x191f28, 0xe5e8eb, 0x1b5fd1];

pub(crate) static PRESETS: [Preset; 3] = [
    Preset {
        key: "dark",
        label: "어둡게",
        now: Look { colors: [0x080809, 0x0f0f12, 0xe8e8ea, 0x232327, 0x3a85c2], exact: &[DARK] },
        old: Look { colors: [0x080809, 0x0f0f12, 0xe8e8ea, 0x232327, 0x8b5cf6], exact: &[DARK_OLD, DARK] },
    },
    Preset {
        key: "light",
        label: "밝게",
        now: Look { colors: [0xeceef2, 0xfbfbfc, 0x1f2328, 0xc9ced6, 0x2a6fa8], exact: &[LIGHT, LIGHT_BOTH] },
        old: Look { colors: [0xeceef2, 0xfbfbfc, 0x1f2328, 0xc9ced6, 0x7c3aed], exact: &[LIGHT_OLD, LIGHT_BOTH] },
    },
    Preset {
        key: "cad",
        label: "CAD 느낌",
        now: Look { colors: [0x222933, 0x3b4453, 0xf5f5f5, 0x2a303b, 0x3a85c2], exact: &[CAD, CAD_BOTH] },
        old: Look { colors: [0x222933, 0x3b4453, 0xf5f5f5, 0x2a303b, 0x3a85c2], exact: &[CAD_OLD, CAD_BOTH] },
    },
];

const DARK: Exact = &[
    ("BG", 0x080809),
    ("CARD", 0x17171b),
    ("FIELD", 0x1b1b22),
    ("FIELD_H", 0x282831),
    ("FIELD_A", 0x27384d),
    ("FIELD_LINE", 0x666672),
    ("PANEL", 0x0f0f12),
    ("LINE", 0x232327),
    ("LINE_HI", 0x3a3a42),
    ("FG", 0xe8e8ea),
    ("FG_DIM", 0xa8aab1),
    ("FG_MUTE", 0x8b8d93),
    ("ACCENT", 0x3a85c2),
    ("ACCENT_H", 0x5ea3db),
    ("ACCENT_P", 0x377fb9),
    ("ACCENT_T", 0x080809),
    ("ACCENT2", 0x22d3ee),
    ("BTN", 0x1f1f25),
    ("BTN_H", 0x2a2a32),
    ("BTN_P", 0x17171b),
    ("SEL", 0x1d3147),
    ("OK", 0x22c55e),
    ("WARN", 0xe0b160),
    ("BAD", 0xf43f5e),
    ("CARD_H", 0x1f1f25),
    ("CARD_P", 0x121216),
    ("BTN_OFF", 0x131317),
    ("FG_OFF", 0x5a5c63),
    ("TRACK", 0x1c1c22),
    ("TRACK_LINE", 0x3a3a42),
];
const DARK_OLD: Exact = &[
    ("FIELD_A", 0x302a44),
    ("FIELD_LINE", 0x4a4a55),
    ("ACCENT", 0x8b5cf6),
    ("ACCENT_H", 0xa78bfa),
    ("ACCENT_P", 0x7c3aed),
    ("SEL", 0x2c2342),
];

const LIGHT: Exact = &[
    ("ACCENT_P", 0x2f75ae),
    ("FIELD_LINE", 0x838994),
    ("OK", 0x147a3a),
    ("WARN", 0xab4f09),
    ("BAD", 0xd12424),
    ("FG_DIM", 0x53575c),
    ("FG_MUTE", 0x676b70),
];
const LIGHT_OLD: Exact = &[("FIELD_LINE", 0xaeb4bf)];
const LIGHT_BOTH: Exact = &[
    ("ACCENT_T", 0xffffff),
    ("FIELD", 0xffffff),
    ("CARD", 0xf1f3f6),
    ("CARD_H", 0xe6e9ee),
    ("BTN", 0xe4e7ec),
    ("BTN_H", 0xd8dce3),
    ("BTN_P", 0xeef0f3),
    ("BTN_OFF", 0xf0f1f3),
    ("FG_OFF", 0xa3a8b0),
    ("TRACK", 0xe4e7ec),
];

const CAD: Exact = &[
    ("FIELD_LINE", 0x9aa0aa),
    ("FG_MUTE", 0xd0d1d4),
    ("ACCENT2", 0x8ebfe6),
    ("ACCENT_T", 0x080809),
    ("ACCENT_P", 0x377fb9),
    ("OK", 0x4ade80),
    ("BAD", 0xffa3ad),
];
const CAD_OLD: Exact = &[("FIELD_LINE", 0x6b717c), ("FG_MUTE", 0xb6b8bb), ("ACCENT2", 0x5ea3db), ("ACCENT_T", 0xffffff)];
const CAD_BOTH: Exact = &[("FIELD", 0x4e5a6e), ("BTN", 0x454f61), ("BTN_H", 0x4e5a6e), ("FG_DIM", 0xd9d9d9)];
