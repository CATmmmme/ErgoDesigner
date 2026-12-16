//! W8-3 나머지: 차트 꾸미기(legend·axes·traces[].style)와 도면 위 그래프(axes.overlay)는 새 키 없이 이미 있는 자리에 실린다 —
//! 편집 경계 `check` 가 받고, 프레임 머리가 그대로 화면에 싣고, 점 본문 바이트는 꾸밈과 무관하다(파일 판은 안 올린다).
use pad_core::regions::plot;
use pad_core::{Environment, RawSpec};
use pad_parse::Name;
use pad_units::{UnitSystem, UnitTable};

struct Env;
impl Environment for Env {
    fn lookup(&self, n: &Name) -> Option<pad_core::Value> {
        (n.to_string() == "t").then(|| pad_core::Value::Range(pad_core::Range { start: 0.0, step: 1.0, end: 2.0 }))
    }
}

const STYLED: [(&str, &str); 4] = [
    ("traces", r##"[{"x":"t","y":"t","name":"a","style":{"color":"#0072b2","width":3}}]"##),
    ("axes", r#"{"x":{"label":"길이","minor":true,"fmt":"fixed","digits":2},"y":{"minor":true},"overlay":{"drawing":"d1"}}"#),
    ("legend", r#"{"title":"제목","show":false,"pos":"br"}"#),
    ("kind", r#""xy""#),
];

fn spec(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect() }
}

fn bytes(s: &RawSpec) -> Result<Vec<u8>, String> {
    plot::bin(s, &Env, &UnitTable::builtin(), &UnitSystem::si())
}

fn head(b: &[u8]) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let n = u32::from_le_bytes(b[4..8].try_into()?) as usize;
    Ok(serde_json::from_slice(&b[8..8 + n])?)
}

#[test]
fn styled_spec_passes_check_without_new_keys() {
    assert_eq!(plot::check(&spec(&STYLED)), Ok(()));
    assert_eq!(plot::KEYS, ["kind", "traces", "axes", "legend", "markers"], "새 최상위 키 없음");
}

#[test]
fn frame_head_carries_the_styling_and_body_bytes_do_not_change() -> Result<(), Box<dyn std::error::Error>> {
    let plain = bytes(&spec(&[("traces", r#"[{"x":"t","y":"t","name":"a"}]"#), ("kind", r#""xy""#)]))?;
    let styled = bytes(&spec(&STYLED))?;
    let h = head(&styled)?;
    assert_eq!(h["legend"], serde_json::json!({"title": "제목", "show": false, "pos": "br"}));
    assert_eq!(h["axes"]["overlay"]["drawing"], "d1");
    assert_eq!(h["axes"]["x"]["minor"], true);
    assert_eq!(h["series"][0]["style"], serde_json::json!({"color": "#0072b2", "width": 3}));
    let body = |b: &[u8]| -> Vec<u8> {
        let n = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
        b[(8 + n).next_multiple_of(8)..].to_vec()
    };
    assert_eq!(body(&plain), body(&styled), "꾸밈은 점 값에 손대지 않는다");
    Ok(())
}
