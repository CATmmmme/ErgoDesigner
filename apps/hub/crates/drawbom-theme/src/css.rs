//! DrawBOM 색 → 허브 화면(CSS) 변수 — 대응표 한 곳. 화면은 받은 값을 그대로 얹기만 한다.

use serde_json::{Map, Value};

use crate::color::{contrast, parse};

/// (허브 CSS 변수, DrawBOM 색 이름)
const CSS_VARS: [(&str, &str); 38] = [
    ("--bg", "BG"),
    ("--plate-a", "PANEL"), // DrawBOM 은 판이 한 색
    ("--plate-b", "PANEL"),
    ("--card", "CARD"),
    ("--rail", "CARD"),
    ("--menu", "CARD"),
    ("--inner", "CARD"),
    ("--plate-edge", "LINE_HI"),
    ("--float-edge", "LINE_HI"),
    ("--border-strong", "LINE_HI"),
    ("--line", "LINE"),
    ("--hair", "LINE"),
    ("--text", "FG"),
    ("--text-muted", "FG_DIM"),
    ("--text-faint", "FG_DIM"), // FG_MUTE 는 고른 탭(BTN_H) 위에서 4.5:1 아래(어둡게 4.29·밝게 3.90)
    ("--primary-bg", "SEL"),       // 고른 줄·켠 단추 — 원본과 같은 바탕·글자·테두리
    ("--sel-ink", "FG"),
    ("--sel-edge", "ACCENT_TEXT"),
    ("--chip-ink", "FG"),       // 색 이름 단추 글자 — 라벨 색 그대로면 CAD 판 위에서 2.4:1
    ("--field", "FIELD"),
    ("--input", "FIELD"),
    ("--field-line", "FIELD_LINE"),
    ("--btn", "BTN"),
    ("--hover", "CARD_H"),
    ("--checked", "BTN_H"),
    ("--primary", "ACCENT_TEXT"), // 허브는 이 색을 글자·선으로 쓴다 — ACCENT 는 CAD 판 위에서 2.3:1
    ("--acc-mid", "ACCENT"),
    ("--acc-hi", "ACCENT_H"),
    ("--acc-lo", "ACCENT_P"),
    ("--primary-ink", "ACCENT_TEXT"),
    ("--acc-ink", "ACCENT_TEXT"),
    ("--on-primary", "ACCENT_T"),
    ("--ok", "OK"),
    ("--ok-ink", "OK"),
    ("--warn", "WARN"),
    ("--warn-ink", "WARN"),
    ("--error", "BAD"),
    ("--error-ink", "BAD"),
];

/// [`resolve`](crate::resolve) 결과 → 허브 화면 변수 `{"--bg": "#rrggbb", …}`. 값을 바꾸는 자리는 채움 시작 색 하나뿐이다.
pub fn css_vars(resolved: &Value) -> Map<String, Value> {
    let p = &resolved["palette"];
    let color = |name: &str| parse(&p[name]).unwrap_or_default();
    let mut vars: Map<String, Value> = CSS_VARS.iter().map(|(var, name)| (var.to_string(), p[name].clone())).collect();
    vars.insert("--sat-ink".into(), resolved["saturday"].clone());
    // 채움은 --acc-hi 에서 시작한다 — 그 위 글자가 안 읽히면 ACCENT 한 색으로
    if contrast(color("ACCENT_T"), color("ACCENT_H")) < 4.5 {
        vars.insert("--acc-hi".into(), p["ACCENT"].clone());
    }
    vars
}
