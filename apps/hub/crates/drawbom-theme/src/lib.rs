//! DrawBOM 테마 색 계산 — 파이썬 원본 `drawbom/ui/theme.py` 의 색 계산 부분을 그대로 옮긴 것.
//! 설정 값(`ui`·`clock` 섹션)을 받아 계산만 한다. 파일 읽기·쓰기와 화면에 입히는 일은 부르는 쪽이 한다.

mod clock;
mod color;
mod css;
mod palette;
mod presets;
mod theme;

use serde_json::{json, Value};

pub use clock::{clock_from_preset, norm_clock_theme, CLOCK_COLOR_KEYS};
pub use color::norm_hex;
pub use css::css_vars;
pub use theme::preset_theme;

/// 설정 `ui`·`clock` 섹션 → 화면에 쓸 값(원본 init_theme + clock_colors). 망가진 값은 기본값으로 채운다.
/// `{"theme": 정리된 테마, "palette": {이름: "#rrggbb"}, "light": 밝은 바탕인지, "label_mix": 탭 라벨 섞는 비율 셋,
/// "saturday": 카드 위 토요일 글자색, "clock": {이름: "#rrggbb"}}`
pub fn resolve(ui: &Value, clock: &Value) -> Value {
    let theme = theme::theme_from_ui(ui);
    let p = palette::build_palette(&theme);
    json!({
        "palette": color::hex_map(&p.colors),
        "light": p.light,
        "label_mix": p.label_mix,
        "saturday": color::hex(color::saturday_color(p.colors["CARD"])),
        "clock": color::hex_map(&clock::clock_colors(clock.get("theme"), &p.colors)),
        "theme": theme,
    })
}
