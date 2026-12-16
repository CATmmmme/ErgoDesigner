//! cadbridge `texts` 출력 어댑터 — 원본 `bomcheck/texts.py`. ezdxf 없이 공통 검사영역 판정을 쓴다.

use std::fs;
use std::path::Path;

use serde_json::Value;

use super::check::{inspection_texts, norm, DrawingTexts, Polyline, Txt};
use super::dwg::{convert, Bridge};
use super::BomError;

fn num(v: &Value) -> Result<f64, String> {
    match v {
        Value::Number(n) => n.as_f64().ok_or_else(|| format!("숫자가 아님: {n}")),
        Value::String(s) => s.trim().parse::<f64>().map_err(|e| e.to_string()),
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        other => Err(format!("숫자가 아님: {other}")),
    }
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.get(key).ok_or_else(|| format!("'{key}' 가 없음"))
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn parse_txt(t: &Value) -> Result<Txt, String> {
    let text = field(t, "text")?.as_str().ok_or("text 가 글자가 아님")?.to_string();
    let b = field(t, "box")?.as_array().ok_or("box 가 목록이 아님")?;
    if b.len() != 4 {
        return Err("box 는 숫자 넷이어야 함".to_string());
    }
    Ok(Txt { text, x: num(field(t, "x")?)?, y: num(field(t, "y")?)?, h: num(field(t, "h")?)?, boxed: [num(&b[0])?, num(&b[1])?, num(&b[2])?, num(&b[3])?] })
}

fn parse_poly(p: &Value, layer: &str) -> Result<Polyline, String> {
    let name = field(p, "layer")?.as_str().ok_or("layer 가 글자가 아님")?.to_string();
    let closed = truthy(field(p, "closed")?);
    // 원본은 꼭짓점을 쓸 때(검사영역 레이어의 닫힌 폴리선)만 읽는다 — 다른 폴리선의 이상한 꼭짓점은 오류가 아님
    let mut vertices = Vec::new();
    if norm(&name) == norm(layer) && closed {
        for v in field(p, "vertices")?.as_array().ok_or("vertices 가 목록이 아님")? {
            let a = v.as_array().ok_or("꼭짓점이 목록이 아님")?;
            if a.len() < 2 {
                return Err("꼭짓점 좌표가 모자람".to_string());
            }
            vertices.push((num(&a[0])?, num(&a[1])?));
        }
    }
    Ok(Polyline { layer: name, closed, vertices })
}

/// cadbridge `texts` JSON 을 읽어 검사영역 안 글자·검사영역 개수·경고를 돌려준다. 원본 `read_cadbridge_texts`.
pub fn read_cadbridge_texts(bridge: &dyn Bridge, drawing: &Path, layer: &str, work: &Path) -> Result<DrawingTexts, BomError> {
    let (out, mut notes) = convert(bridge, drawing, work, "texts")?;
    let name = drawing.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let fail = |e: String| BomError(format!("도면 글자 JSON을 읽지 못했습니다: {name}: {e}"));
    let parsed = (|| -> Result<(DrawingTexts, Vec<String>), String> {
        let text = fs::read_to_string(&out).map_err(|e| e.to_string())?;
        let data: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let items = field(&data, "texts")?.as_array().ok_or("texts 가 목록이 아님")?.iter().map(parse_txt).collect::<Result<Vec<_>, _>>()?;
        let polylines = field(&data, "polylines")?.as_array().ok_or("polylines 가 목록이 아님")?.iter().map(|p| parse_poly(p, layer)).collect::<Result<Vec<_>, _>>()?;
        let json_notes: Vec<String> = match data.get("notes").and_then(Value::as_array) {
            Some(a) => a.iter().filter_map(|n| n.as_str().map(str::to_string)).collect(),
            None => vec![],
        };
        Ok((inspection_texts(items, &polylines, layer), json_notes))
    })();
    let ((texts, n, warns), json_notes) = parsed.map_err(fail)?;
    // NOTE와 JSON 양쪽에 실린 같은 경고는 한 번만 전달한다.
    let extra: Vec<String> = json_notes.into_iter().filter(|m| m.starts_with("경고:") && !notes.contains(m)).collect();
    notes.extend(extra);
    notes.extend(warns);
    Ok((texts, n, notes))
}
