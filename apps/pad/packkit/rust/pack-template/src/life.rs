//! `acme_life` — 지어낸 ACME XG 시리즈의 정격 수명. 근거는 카탈로그 JSON(`catalog/ACME/XG.json`)뿐이고 값은 코드에 옮겨 적지 않는다.
//!
//! 입력 `{"model": "XG 10", "load_N": 100}` → `{"ok": true, "tool", "model", "life_km", "source": {file, page}}`.

use pack_core::util::{Fail, pow};
use pycompat::json::Value;

use crate::Pack;

pub const TOOL: &str = "acme_life";
pub const SERIES: &str = "XG";
const FORMULA: &str = "X-12-(1)";

/// 형번의 기본 동정격하중 C [N]. 카탈로그 단위는 인쇄 그대로라 여기서 환산한다.
fn rated_load_n(cat: &Value, model: &str) -> Result<f64, Fail> {
    let row = cat
        .get("models")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .find(|m| m.get("model").and_then(Value::as_str) == Some(model))
        .ok_or_else(|| Fail::input(format!("카탈로그에 없는 형번입니다: {model}")))?;
    let c = row.get("C").ok_or_else(|| Fail::input(format!("{model}: 카탈로그에 C 가 없습니다")))?;
    let value = c.get("value").and_then(Value::to_f64).transpose()?.ok_or_else(|| Fail::input(format!("{model}: C 값이 숫자가 아닙니다")))?;
    match c.get("unit").and_then(Value::as_str) {
        Some("kN") => Ok(value * 1000.0),
        Some("N") => Ok(value),
        other => Err(Fail::input(format!("{model}: C 의 단위를 모릅니다: {other:?}"))),
    }
}

pub fn calc(pack: &Pack, inp: &Value) -> Result<Value, Fail> {
    let cat = pack.catalog(SERIES).ok_or_else(|| Fail::input("카탈로그가 없습니다"))?;
    let model = inp.get("model").and_then(Value::as_str).ok_or_else(|| Fail::input("model(형번)을 넣으세요"))?;
    let p = inp
        .get("load_N")
        .and_then(Value::to_f64)
        .transpose()?
        .filter(|p| p.is_finite() && *p > 0.0)
        .ok_or_else(|| Fail::input("load_N(하중, N)은 0 보다 큰 수여야 합니다"))?;
    let c = rated_load_n(cat, model)?;
    // 카탈로그: acme/xg.pdf p.12 식 (X-12-(1)) — L = (C / P)^3 × 50, L [km]
    let life_km = pow(c / p, 3.0)? * 50.0;
    let page = cat
        .get("formulas")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .find(|f| f.get("id").and_then(Value::as_str) == Some(FORMULA))
        .and_then(|f| f.get("page"))
        .cloned()
        .unwrap_or(Value::Null);
    let file = cat.get("source").and_then(|s| s.get("file")).cloned().unwrap_or(Value::Null);
    Ok(Value::object(vec![
        ("ok", Value::Bool(true)),
        ("tool", Value::str(TOOL)),
        ("model", Value::str(model)),
        ("life_km", Value::Float(life_km)),
        ("source", Value::object(vec![("file", file), ("page", page)])),
    ]))
}
