//! 영역 종류별 저장 모양(P2-C1). 종류마다 자기 파일이 `decode`(영역 객체에서 자기 키를 뗌)·`encode`(자기 키를 객체에 씀)를 맡고,
//! 이 파일은 종류 이름으로 부르는 분기와 저널의 종류 op(`kind`) 변환만 둔다. 채우기 갈래는 자기 종류 파일만 고친다.
use crate::decode::{Ctx, invalid};
use crate::Result;
use pad_core::regions::{P2_KINDS, P3_KINDS, P5_KINDS, P6_KINDS, P7_KINDS, RawSpec};
use pad_core::{KindOp, RegionBody, SetSpec};
use serde_json::{Map, Value, json};

mod block;
mod calcdoc;
mod cite;
mod control;
mod drawing;
mod frozen;
mod image;
mod include;
mod math;
mod mechanism;
mod selector;
pub(crate) use selector::{used_from_json, used_to_json};
mod sheet;
mod table;
mod text;
mod verify;
mod program;
mod solve;
mod plot;
mod analysis;

/// 이 앱이 본문을 아는 `type` 값인가(아니면 영역 객체 전체를 원문으로 보관한다).
pub(crate) fn is_known(kind: &str) -> bool {
    matches!(kind, "math" | "text" | "selector") || P2_KINDS.contains(&kind) || P3_KINDS.contains(&kind) || P5_KINDS.contains(&kind) || P6_KINDS.contains(&kind) || P7_KINDS.contains(&kind)
}

/// 영역 객체(`map`)에서 이 종류의 키를 떼어 본문을 만든다. `is_known` 이 아닌 종류는 오류.
pub(crate) fn decode(kind: &str, map: &mut Map<String, Value>, at: &str, cx: &mut Ctx) -> Result<RegionBody> {
    Ok(match kind {
        "math" => math::decode(map, at)?,
        "text" => text::decode(map),
        "selector" => selector::decode(map, at, cx)?,
        "table" => RegionBody::Table(table::decode(map, at, cx)?),
        "image" => RegionBody::Image(image::decode(map)),
        "control" => RegionBody::Control(control::decode(map)),
        "include" => RegionBody::Include(include::decode(map)),
        "drawing" => RegionBody::Drawing(drawing::decode(map)),
        "mechanism" => {
            // 파일 열기는 관대하다 — 이상한 figure 도 그대로 보존(검사는 새로 쓰는 op 길만).
            RegionBody::Mechanism(mechanism::decode(map))
        }
        "verify" => RegionBody::Verify(verify::decode(map)),
        "block" => RegionBody::Block(block::decode(map)),
        "program" => RegionBody::Program(program::decode(map)),
        "solve" => RegionBody::Solve(solve::decode(map)),
        "plot" => RegionBody::Plot(plot::decode(map)),
        "analysis" => RegionBody::Analysis(analysis::decode(map)),
        "frozen" => RegionBody::Frozen(frozen::decode(map)),
        "sheet" => RegionBody::Sheet(sheet::decode(map)),
        "cite" => RegionBody::Cite(cite::decode(map)),
        "calcdoc" => RegionBody::CalcDoc(calcdoc::decode(map)),
        other => return Err(invalid(at, &format!("본문을 모르는 영역 종류 '{other}'"))),
    })
}

/// 본문의 키를 영역 객체에 쓴다. `Unknown` 은 호출자가 먼저 처리한다.
pub(crate) fn encode(body: &RegionBody, map: &mut Map<String, Value>, at: &str) -> Result<()> {
    match body {
        RegionBody::Math { source } => math::encode(source, map),
        RegionBody::Text(body) => text::encode(body, map, at)?,
        RegionBody::Selector(spec) => selector::encode(spec, map, at)?,
        RegionBody::Table(s) => table::encode(s, map, at)?,
        RegionBody::Image(s) => image::encode(s, map, at)?,
        RegionBody::Control(s) => control::encode(s, map, at)?,
        RegionBody::Include(s) => include::encode(s, map, at)?,
        RegionBody::Drawing(s) => drawing::encode(s, map, at)?,
        RegionBody::Mechanism(s) => mechanism::encode(s, map, at)?,
        RegionBody::Verify(s) => verify::encode(s, map, at)?,
        RegionBody::Block(s) => block::encode(s, map, at)?,
        RegionBody::Program(s) => program::encode(s, map, at)?,
        RegionBody::Solve(s) => solve::encode(s, map, at)?,
        RegionBody::Plot(s) => plot::encode(s, map, at)?,
        RegionBody::Analysis(s) => analysis::encode(s, map, at)?,
        RegionBody::Frozen(s) => frozen::encode(s, map, at)?,
        RegionBody::Sheet(s) => sheet::encode(s, map, at)?,
        RegionBody::Cite(s) => cite::encode(s, map, at)?,
        RegionBody::CalcDoc(s) => calcdoc::encode(s, map, at)?,
        RegionBody::Unknown(_) => return Err(invalid(at, "모르는 영역은 본문 키를 따로 쓰지 않습니다")),
    }
    Ok(())
}

/// 알려진 키(`keys`)만 JSON 원문 그대로 뗀다. 파일에 적힌 순서를 지킨다(JSON 객체는 preserve_order).
pub(super) fn raw_decode(map: &mut Map<String, Value>, keys: &[&str]) -> RawSpec {
    let present: Vec<String> = map.keys().filter(|k| keys.contains(&k.as_str())).cloned().collect();
    RawSpec { fields: present.into_iter().filter_map(|k| map.shift_remove(&k).map(|v| (k, v.to_string()))).collect() }
}

pub(super) fn raw_encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> Result<()> {
    for (key, raw) in &spec.fields {
        map.insert(key.clone(), crate::encode::parse_raw(raw, &format!("{at}.{key}"))?);
    }
    Ok(())
}

/// 새 인용 영역의 본문(`insert_region` 의 `spec`): 키가 `cite::KEYS` 안이고 모양 검사를 통과해야 한다. 이유 글만 돌려준다.
pub(crate) fn cite_body(spec: &Value) -> std::result::Result<RegionBody, String> {
    let Value::Object(map) = spec else { return Err("spec 객체가 없습니다".into()) };
    let mut map = map.clone();
    let s = cite::decode(&mut map);
    if let Some(k) = map.keys().next() {
        return Err(format!("cite 의 spec 에 모르는 키 '{k}'"));
    }
    pad_core::regions::cite::check(&s)?;
    Ok(RegionBody::Cite(s))
}

/// 새 계산기 카드·계산서 영역의 본문(`insert_region` 의 `spec`): `cite_body` 와 같은 규칙.
pub(crate) fn calcdoc_body(spec: &Value) -> std::result::Result<RegionBody, String> {
    let Value::Object(map) = spec else { return Err("spec 객체가 없습니다".into()) };
    let mut map = map.clone();
    let s = calcdoc::decode(&mut map);
    if let Some(k) = map.keys().next() {
        return Err(format!("calcdoc 의 spec 에 모르는 키 '{k}'"));
    }
    pad_core::regions::calcdoc::check(&s)?;
    Ok(RegionBody::CalcDoc(s))
}

/// 저널 한 줄: `{"op":"kind","kind":"table","name":"set","region":"r","spec":{…}}`. `name` 은 종류 op 이름(지금은 `set` 하나).
pub(crate) fn op_to_value(region: &str, op: &KindOp) -> Result<Value> {
    let at = "journal.op.spec";
    let mut spec = Map::new();
    match op {
        KindOp::Table(SetSpec(s)) => table::encode(s, &mut spec, at)?,
        KindOp::Image(SetSpec(s)) => image::encode(s, &mut spec, at)?,
        KindOp::Control(SetSpec(s)) => control::encode(s, &mut spec, at)?,
        KindOp::Include(SetSpec(s)) => include::encode(s, &mut spec, at)?,
        KindOp::Drawing(SetSpec(s)) => drawing::encode(s, &mut spec, at)?,
        KindOp::Mechanism(SetSpec(s)) => mechanism::encode(s, &mut spec, at)?,
        KindOp::Verify(SetSpec(s)) => verify::encode(s, &mut spec, at)?,
        KindOp::Block(SetSpec(s)) => block::encode(s, &mut spec, at)?,
        KindOp::Program(SetSpec(s)) => program::encode(s, &mut spec, at)?,
        KindOp::Solve(SetSpec(s)) => solve::encode(s, &mut spec, at)?,
        KindOp::Plot(SetSpec(s)) => plot::encode(s, &mut spec, at)?,
        KindOp::Analysis(SetSpec(s)) => analysis::encode(s, &mut spec, at)?,
        KindOp::Sheet(SetSpec(s)) => sheet::encode(s, &mut spec, at)?,
        KindOp::Cite(SetSpec(s)) => cite::encode(s, &mut spec, at)?,
        KindOp::CalcDoc(SetSpec(s)) => calcdoc::encode(s, &mut spec, at)?,
    }
    Ok(json!({"op": "kind", "kind": op.kind(), "name": "set", "region": region, "spec": Value::Object(spec)}))
}

/// 저널 줄(`op` 키는 뗀 뒤) → `(영역 id, 종류 op)`. 모르는 종류·이름·키는 이유 글.
pub(crate) fn op_from_value(m: &mut Map<String, Value>, cx: &mut Ctx) -> std::result::Result<(String, KindOp), String> {
    let text = |m: &mut Map<String, Value>, key: &str| match m.shift_remove(key) {
        Some(Value::String(s)) => Ok(s),
        _ => Err(format!("'{key}' 문자열이 없습니다")),
    };
    let (kind, name, region) = (text(m, "kind")?, text(m, "name")?, text(m, "region")?);
    if name != "set" {
        return Err(format!("{kind} 의 모르는 편집 이름 '{name}'"));
    }
    let Some(Value::Object(mut spec)) = m.shift_remove("spec") else { return Err("'spec' 객체가 없습니다".into()) };
    let at = "journal.op.spec";
    let op = match kind.as_str() {
        "table" => KindOp::Table(SetSpec(table::decode(&mut spec, at, cx).map_err(|e| e.to_string())?)),
        "image" => KindOp::Image(SetSpec(image::decode(&mut spec))),
        "control" => KindOp::Control(SetSpec(control::decode(&mut spec))),
        "include" => KindOp::Include(SetSpec(include::decode(&mut spec))),
        "drawing" => KindOp::Drawing(SetSpec(drawing::decode(&mut spec))),
        "mechanism" => {
            let s = mechanism::decode(&mut spec);
            mechanism::check(&s)?;
            KindOp::Mechanism(SetSpec(s))
        }
        "verify" => KindOp::Verify(SetSpec(verify::decode(&mut spec))),
        "block" => KindOp::Block(SetSpec(block::decode(&mut spec))),
        "program" => KindOp::Program(SetSpec(program::decode(&mut spec))),
        "solve" => KindOp::Solve(SetSpec(solve::decode(&mut spec))),
        "plot" => KindOp::Plot(SetSpec(plot::decode(&mut spec))),
        "analysis" => KindOp::Analysis(SetSpec(analysis::decode(&mut spec))),
        "sheet" => KindOp::Sheet(SetSpec(sheet::decode(&mut spec))),
        "cite" => {
            let s = cite::decode(&mut spec);
            pad_core::regions::cite::check(&s)?;
            KindOp::Cite(SetSpec(s))
        }
        "calcdoc" => {
            let s = calcdoc::decode(&mut spec);
            pad_core::regions::calcdoc::check(&s)?;
            KindOp::CalcDoc(SetSpec(s))
        }
        other => return Err(format!("모르는 영역 종류 '{other}'")),
    };
    match spec.keys().next() {
        Some(k) => Err(format!("{kind} 의 spec 에 모르는 키 '{k}'")),
        None => Ok((region, op)),
    }
}
