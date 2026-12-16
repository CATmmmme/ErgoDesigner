//! 파이썬 원본이 낸 정답(fixtures/theme_golden.json, 만든 대본 make_theme_golden.py)과 견준다.

use drawbom_theme::{clock_from_preset, css_vars, norm_clock_theme, norm_hex, preset_theme, resolve};
use serde_json::{json, Value};

fn golden(part: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(include_str!("fixtures/theme_golden.json")).unwrap();
    all[part].as_array().unwrap().clone()
}

/// 다른 값의 자리를 모은다. 돌려주는 값 = 견준 값의 개수
fn diff(at: &str, got: &Value, want: &Value, out: &mut Vec<String>) -> usize {
    match (got.as_object(), want.as_object()) {
        (Some(g), Some(w)) => {
            let extra = g.keys().filter(|k| !w.contains_key(*k)).map(|k| format!("{at}.{k}: 원본에 없는 값"));
            out.extend(extra);
            w.iter().map(|(k, w)| diff(&format!("{at}.{k}"), &got[k], w, out)).sum()
        }
        _ => {
            if got != want {
                out.push(format!("{at}: {got} (원본 {want})"));
            }
            1
        }
    }
}

#[test]
fn golden_resolve_matches_original() {
    let (mut bad, mut values, mut colors) = (Vec::new(), 0, 0);
    let cases = golden("cases");
    for c in &cases {
        let (got, want) = (resolve(&c["ui"], &c["clock"]), &c["expect"]);
        assert_eq!(want["palette"].as_object().unwrap().len(), 31, "PALETTE_KEYS 30 + ACCENT_TEXT");
        values += diff(c["name"].as_str().unwrap(), &got, want, &mut bad);
        colors += want["palette"].as_object().unwrap().len() + want["clock"].as_object().unwrap().len() + 1;
    }
    println!("사례 {} · 견준 값 {values}(색 {colors}) · 다른 값 {}", cases.len(), bad.len());
    assert!(bad.is_empty(), "{} 개 다름:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
}

#[test]
fn golden_picking_preset_matches_original() {
    let mut bad = Vec::new();
    for c in golden("picks") {
        let preset = c["preset"].as_str().unwrap();
        let got = json!({"theme": preset_theme(&c["ui"], preset), "clock": clock_from_preset(&c["ui"], preset)});
        diff(preset, &got, &c["expect"], &mut bad);
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn regression_changing_one_color_keeps_the_rest() {
    let mut ui = json!({"theme": {"preset": "cad", "gen": 2, "font": "a.ttf", "line_spacing": "wide", "shape": "round", "char_width": 90, "letter_spacing": 1.5}});
    let before = resolve(&ui, &Value::Null);
    ui["theme"]["colors"] = json!({"line": "#405060"});
    let after = resolve(&ui, &Value::Null);
    let changed = |part: &str| -> Vec<String> {
        let (b, a) = (before[part].as_object().unwrap(), &after[part]);
        b.iter().filter(|(k, v)| a[k.as_str()] != **v).map(|(k, _)| k.clone()).collect()
    };
    assert_eq!(changed("theme"), ["colors"]);
    assert_eq!(changed("palette"), ["FIELD_LINE", "LINE", "LINE_HI", "TRACK_LINE"]);
    assert!(changed("clock").is_empty());
}

#[test]
fn regression_resolved_theme_resolves_to_itself() {
    for c in golden("cases") {
        let first = resolve(&c["ui"], &Value::Null);
        let again = resolve(&json!({"theme": first["theme"], "theme_presets": c["ui"].get("theme_presets")}), &Value::Null);
        assert_eq!(first, again, "{}", c["name"]);
    }
}

#[test]
fn edge_inputs_that_stop_the_original_fall_back_to_default() {
    let raises = golden("original_raises");
    assert!(!raises.is_empty());
    for ui in raises {
        assert_eq!(resolve(&ui, &Value::Null), resolve(&Value::Null, &Value::Null), "{ui}");
    }
}

#[test]
fn edge_norm_hex_and_clock_theme_shapes() {
    assert_eq!(norm_hex(&json!(" #ABCDEF ")).as_deref(), Some("#abcdef"));
    assert_eq!(norm_hex(&json!([10.5, 11.5, 12.5])).as_deref(), Some("#0a0c0c")); // 짝수 반올림
    assert_eq!(norm_hex(&json!("#12ab3g")), None);
    let t = norm_clock_theme(Some(&json!({"follow": "x", "bg": "#FFFFFF", "fg": "not"})));
    assert_eq!(t.to_string(), r##"{"follow":true,"bg":"#ffffff","fg":"","date":"","accent":"","border":"","hand":""}"##);
    assert_eq!(norm_clock_theme(Some(&json!([1]))), norm_clock_theme(None));
}

/// 허브 변수 ← DrawBOM 색(정해진 대응표)
const TABLE: &str = "bg=BG plate-a=PANEL plate-b=PANEL card=CARD rail=CARD menu=CARD inner=CARD plate-edge=LINE_HI float-edge=LINE_HI border-strong=LINE_HI \
line=LINE hair=LINE text=FG text-muted=FG_DIM text-faint=FG_DIM chip-ink=FG field=FIELD input=FIELD field-line=FIELD_LINE btn=BTN hover=CARD_H checked=BTN_H \
primary=ACCENT_TEXT primary-bg=SEL sel-ink=FG sel-edge=ACCENT_TEXT acc-mid=ACCENT acc-hi=ACCENT_H acc-lo=ACCENT_P primary-ink=ACCENT_TEXT acc-ink=ACCENT_TEXT on-primary=ACCENT_T \
ok=OK ok-ink=OK warn=WARN warn-ink=WARN error=BAD error-ink=BAD";

#[test]
fn golden_css_vars_are_the_original_palette() {
    for name in ["dark 지금", "light 지금", "cad 지금"] {
        let case = golden("cases").into_iter().find(|c| c["name"] == name).unwrap();
        let want = &case["expect"];
        let mut vars = css_vars(&resolve(&case["ui"], &case["clock"]));
        assert_eq!(vars.remove("--sat-ink").as_ref(), Some(&want["saturday"]), "{name}");
        assert_eq!(vars.len(), TABLE.split_whitespace().count());
        for (var, color) in TABLE.split_whitespace().map(|t| t.split_once('=').unwrap()) {
            assert_eq!(vars[&format!("--{var}")], want["palette"][color], "{name} --{var}");
        }
    }
}

/// 화면 시험(tests/web/theme_check.mjs)이 쓰는 값이 실제 계산과 같은지
#[test]
fn golden_screen_fixture_is_the_real_output() {
    let file: Value = serde_json::from_str(include_str!("../../../tests/fixtures/drawbom_look.json")).unwrap();
    for (name, look) in file.as_object().unwrap() {
        let r = resolve(&look["ui"], &Value::Null);
        let got = json!({"ui": look["ui"], "theme": if r["light"] == true { "light" } else { "dark" }, "vars": css_vars(&r)});
        assert_eq!(&got, look, "{name} — 실제 값:\n{got}");
    }
}

#[test]
fn edge_css_vars_for_broken_theme_and_low_contrast_accent() {
    let dark = css_vars(&resolve(&Value::Null, &Value::Null));
    for ui in [json!({"theme": 3}), json!({"theme": {"preset": [], "colors": "x"}}), json!("글")] {
        assert_eq!(css_vars(&resolve(&ui, &Value::Null)), dark, "{ui}");
    }
    assert_ne!(dark["--acc-hi"], dark["--acc-mid"]);
    // 채움 시작 색 위 글자가 안 읽히는 대표색 — 한 색으로 내린다
    let r = resolve(&json!({"theme": {"preset": "light", "gen": 2, "colors": {"accent": "#d9480f"}}}), &Value::Null);
    let low = css_vars(&r);
    assert_eq!((&low["--acc-hi"], &low["--acc-mid"]), (&r["palette"]["ACCENT"], &r["palette"]["ACCENT"]));
    assert_ne!(r["palette"]["ACCENT_H"], r["palette"]["ACCENT"]);
}
