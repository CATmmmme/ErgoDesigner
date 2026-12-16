//! P2 도면: D1 도형에 label_expr(라벨 식)·driving(구동 치수 식)을 붙인다.
//! 안정 id·좌표는 D1 그대로다. 문서 재계산이 [`evaluate_drawing`] 으로 영역 하나를 계산한다:
//! 식을 영역 이름 범위에서 평가하고, 구속·구동 치수가 있으면 `Sketch` 로 풀어(마지막 해 = 저장된 좌표에서 출발) 진단·풀린 도형·내보내기 값을 영역 값에 싣는다.
//! `exports` 의 이름은 이 영역이 정의하는 패드 변수다(길이·넓이·각을 SI 수치로, 아래 식이 읽는다).
//! `evaluate`·`evaluate_in_document` 는 식만 평가하는 낱개 진입점이다(종류 명령·시험용).
use super::RawSpec;
use super::sheet::Fields;
use crate::{Document, Environment, Evaluation, RegionBody, Section, Validity, Value, value::error};
use indexmap::IndexMap;
use pad_num::Cancel;
use pad_parse::{Expr, Kind, Name, Source, parse};
use pad_units::{Unit, UnitTable, from_unit, to_unit};
use serde_json::{Value as Json, json};
use std::collections::HashMap;

mod solve;
pub use solve::{Export, Report, Sketch};

pub type Spec = RawSpec;

pub const KEYS: &[&str] = &["shapes", "constraints", "exports", "scale", "snap"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expression {
    pub id: String,
    pub field: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExpressionResult {
    pub expression: Expression,
    pub evaluation: Evaluation,
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

/// 도면 좌표·내보내기 길이의 단위 `[AI 제안]`: 설계 문서에 도면 단위가 없어 기계 분야 기본 mm 로 둔다(기구·셀렉터 엔진 입력도 mm).
/// 구동 치수 식이 길이면 이 단위 수로 풀이기에 넘기고, 단위 없는 수는 이 단위의 수로 읽으며, 내보내는 값은 이 단위로 센 뒤 SI 로 보관한다.
pub const UNIT: &str = "mm";

/// 이 영역이 정의하는 이름 = `exports` 의 키(구속 풀이 뒤 잰 길이·넓이·각).
pub fn defines(spec: &Spec) -> Vec<String> {
    spec.get("exports")
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, Json>>(s).ok())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// 미래 도형은 파일에 보존한다. 편집·평가 경계에서 이 검사를 쓴다.
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    let Some(raw) = spec.get("shapes") else {
        return Ok(());
    };
    let json: Json = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let shapes = json.as_array().ok_or("shapes 는 배열이어야 합니다")?;
    let mut ids = std::collections::HashSet::new();
    let point = |s: &Json, k: &str| {
        s[k].as_array().is_some_and(|a| {
            a.len() == 2 && a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite))
        })
    };
    for shape in shapes {
        let id = shape["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("도형 id 가 없습니다")?;
        if !ids.insert(id) {
            return Err(format!("도형 id '{id}' 가 겹칩니다"));
        }
        let radius = || {
            shape["r"]
                .as_f64()
                .is_some_and(|r| r.is_finite() && r > 0.0)
        };
        let valid = match shape["type"].as_str() {
            Some("line") => point(shape, "p1") && point(shape, "p2"),
            Some("circle") => point(shape, "c") && radius(),
            Some("arc") => {
                point(shape, "c")
                    && radius()
                    && ["start", "sweep"]
                        .iter()
                        .all(|k| shape[*k].as_f64().is_some_and(f64::is_finite))
            }
            Some("dim") => point(shape, "p1") && point(shape, "p2") && point(shape, "at"),
            _ => false,
        };
        if !valid {
            return Err(format!("도형 '{id}' 의 모양을 지원하지 않습니다"));
        }
        for field in ["label_expr", "driving"] {
            if let Some(value) = shape.get(field) {
                let source = value
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| format!("{id}.{field} 는 비지 않은 식이어야 합니다"))?;
                if field == "driving" && shape["type"] != "dim" {
                    return Err(format!("{id}: 구동 식은 치수에만 붙입니다"));
                }
                parse(source, Kind::Fragment).map_err(|e| format!("{id}.{field}: {e}"))?;
            }
        }
    }
    Ok(())
}

pub fn expressions(spec: &Spec) -> Result<Vec<Expression>, String> {
    check(spec)?;
    let shapes: Vec<Json> =
        serde_json::from_str(spec.get("shapes").unwrap_or("[]")).map_err(|e| e.to_string())?;
    Ok(shapes
        .iter()
        .flat_map(|s| {
            ["label_expr", "driving"]
                .into_iter()
                .filter_map(move |field| {
                    s[field].as_str().map(|source| Expression {
                        id: s["id"].as_str().unwrap_or_default().into(),
                        field: field.into(),
                        source: source.into(),
                    })
                })
        })
        .collect())
}

/// `is_unit` 은 범위를 반영한 단위 판별 — 사용자 변수가 단위 이름(`L`·`m` 등)을 가리면 읽는 이름으로 센다(다른 영역과 같다).
pub fn reads(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for expr in expressions(spec).unwrap_or_default() {
        for name in super::math::names(&expr.source, is_unit).1 {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

fn unit(text: &str, units: &UnitTable) -> Result<Unit, Value> {
    let bad = |why: String| error("unknown_unit", format!("단위 '{text}' 를 패드 단위 표에서 찾지 못했습니다: {why}"));
    let Ok(Source::Fragment(Expr::Conv(_, u))) = parse(&format!("0 to {text}"), Kind::Fragment) else { return Err(bad("단위 식이 아닙니다".into())) };
    crate::unit_expr::resolve_with(&u, units, &|_: &Name| None).map_err(|e| match e {
        Value::Error { msg, .. } => bad(msg),
        other => other,
    })
}

/// 구동 치수 값(SI 수치·단위) → 도면 단위 수. 단위 없는 수는 그대로, 길이는 mm 로 환산, 다른 차원은 오류 값.
fn drawing_length(value: &Value, mm: &Unit) -> Result<f64, Value> {
    let (v, meta) = value.real()?;
    if meta.dim.is_dimensionless() {
        return Ok(v);
    }
    crate::value::unit_result(to_unit(v, &meta, mm))
}

/// 내보낸 측정값 → 패드 값(SI). 부족 구속이면 Partial, 이번 풀이가 실패해 마지막 해에서 쟀으면 Stale.
fn export_value(e: &Export, units: &UnitTable) -> Value {
    let text = match e.measure {
        "area" => format!("{UNIT}^2"),
        "angle" => "deg".to_owned(),
        _ => UNIT.to_owned(),
    };
    let validity = if e.stale { Validity::Stale } else if e.partial { Validity::Partial } else { Validity::Complete };
    match unit(&text, units).and_then(|u| crate::value::unit_result(from_unit(e.value, &u))) {
        Ok((v, meta)) => Value::Quantity { v, meta, validity },
        Err(err) => err,
    }
}

fn record(fields: Fields) -> Value {
    Value::Record { fields, validity: Validity::Complete }
}

/// 풀이 보고 + 풀린 도형 + 구동 값(끌기·다시 풀기가 같은 모양을 돌려받게). 구속이 없고 구동 치수도 없는 도면은 진단·부족(partial)이 의미가 없다 — 잰 값 그대로.
fn packaged(sketch: &Sketch, mut report: Report, driving: &HashMap<String, f64>) -> (Json, Report) {
    let constrained = sketch.constrained() || !driving.is_empty();
    if !constrained {
        report.exports.iter_mut().for_each(|e| e.partial = false);
    }
    let mut shown = report.to_json();
    shown["constrained"] = json!(constrained);
    shown["shapes"] = Json::Array(sketch.shapes());
    shown["from"] = Json::Array(sketch.given());
    shown["driving"] = json!(driving);
    (shown, report)
}

fn solved(spec: &Spec, driving: &HashMap<String, f64>, units: &UnitTable) -> Result<(Json, Fields), Value> {
    let mut sketch = Sketch::new(spec, driving).map_err(|e| error("bad_drawing", e))?;
    let report = sketch.solve(Cancel::NONE).map_err(|e| error("solve_failed", e))?;
    let (shown, report) = packaged(&sketch, report, driving);
    let names = report.exports.iter().map(|e| (e.name.clone(), export_value(e, units))).collect();
    Ok((shown, names))
}

/// 화면 명령: 구속·구동 값이 걸린 도면을 지금 좌표에서 다시 푼다(`point_ref` 가 있으면 그 점을 `target` 으로 끈다 — 끌기마다 직전 해에서 출발하는 warm start).
/// 문서를 바꾸지 않는다. 돌려주는 `shapes` 가 풀린 좌표고, 놓을 때 화면이 이것을 op 하나로 확정한다.
pub fn solve_now(spec: &Spec, driving: &HashMap<String, f64>, drag: Option<(&str, [f64; 2])>) -> Result<Json, String> {
    let mut sketch = Sketch::new(spec, driving)?;
    let report = match drag {
        Some((point_ref, target)) => sketch.drag(point_ref, target, Cancel::NONE)?,
        None => sketch.solve(Cancel::NONE)?,
    };
    Ok(packaged(&sketch, report, driving).0)
}

/// 도면 영역 하나의 평가(문서 재계산이 부른다). 영역 값은 [`results`] 가 꺼내는 Record:
/// `values`(`<도형 id>.<label_expr|driving>` → 식 값), `names`(내보낸 이름 → 값), `report_json`(풀이 보고 — 구속이 없고 내보내기도 없으면 빠짐).
/// `Evaluation.cells` 는 `values` 와 같은 순서의 식별 평가(표시 단위 환산 `to mm` 같은 표시 정보 — 식에서는 읽히지 않는 화면 전용).
pub fn evaluate_drawing(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    match run(spec, env, units) {
        Ok((value, cells)) => Evaluation { cells: Some(cells.into()), ..Evaluation::from(value) },
        Err(e) => e.into(),
    }
}

fn run(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Result<(Value, Vec<Evaluation>), Value> {
    check(spec).map_err(|e| error("bad_drawing", e))?;
    let mm = unit(UNIT, units)?;
    let mut values = Fields::new();
    let mut cells = Vec::new();
    let mut driving = HashMap::new();
    for mut r in evaluate(spec, env, units).map_err(|e| error("bad_drawing", e))? {
        if r.expression.field == "driving" && !r.evaluation.value.is_error() {
            match drawing_length(&r.evaluation.value, &mm) {
                Ok(x) => {
                    driving.insert(r.expression.id.clone(), x);
                }
                Err(e) => r.evaluation = e.into(),
            }
        }
        values.insert(format!("{}.{}", r.expression.id, r.expression.field), r.evaluation.value.clone());
        cells.push(r.evaluation);
    }
    let mut fields: IndexMap<String, Value> = IndexMap::from([("drawing".to_owned(), Value::Str(UNIT.into())), ("values".to_owned(), record(values))]);
    let has_exports = spec.get("exports").is_some_and(|s| s.trim() != "{}" && s.trim() != "null");
    let has_constraints = spec.get("constraints").is_some_and(|s| s.trim() != "[]" && s.trim() != "null");
    let mut names = Fields::new();
    if has_constraints || has_exports || !driving.is_empty() {
        let (report, measured) = solved(spec, &driving, units)?;
        fields.insert("report_json".into(), Value::Str(report.to_string().as_str().into()));
        names = measured;
    }
    fields.insert("names".into(), record(names));
    Ok((record(fields), cells))
}

/// 영역 값에서 (식 값, 내보낸 이름 값). 영역이 오류거나 도면 값이 아니면 None.
pub fn results(value: &Value) -> Option<(&Fields, &Fields)> {
    let Value::Record { fields, .. } = value else { return None };
    match (fields.get("drawing"), fields.get("values"), fields.get("names")) {
        (Some(_), Some(Value::Record { fields: values, .. }), Some(Value::Record { fields: names, .. })) => Some((values, names)),
        _ => None,
    }
}

/// 풀이 보고(`Report::to_json` + 풀린 도형·구동 값). 구속이 없고 내보내기도 없으면 None.
pub fn solve_report(value: &Value) -> Option<Json> {
    let Value::Record { fields, .. } = value else { return None };
    match fields.get("report_json") {
        Some(Value::Str(s)) => serde_json::from_str(s).ok(),
        _ => None,
    }
}

/// 풀이 좌표를 가진 도형 칸. 풀이 밖 칸(호 start·sweep, 치수 at)과 식·속성은 저장 본문 그대로 둔다.
const SOLVED_FIELDS: [&str; 4] = ["p1", "p2", "c", "r"];

fn same_number(a: &Json, b: &Json) -> bool {
    match (a.as_array(), b.as_array()) {
        (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_number(a, b)),
        (None, None) => a.as_f64() == b.as_f64(),
        _ => false,
    }
}

/// 화면·측정값·내보내기(DXF)가 같이 쓰는 도형 목록: 저장 본문의 도형(식·속성 그대로)에 **성공한 풀이**(solved·under·redundant)의 좌표만 얹는다.
/// 실패한 풀이(충돌·미수렴)의 좌표는 쓰지 않고, 풀이가 지금 저장 좌표에서 출발한 것이 아니면(`from` 이 저장 본문과 다름 — 수동 계산 모드의 낡은 결과) 얹지 않는다.
pub fn shapes_with_solution(spec: &Spec, report: Option<&Json>) -> Result<Vec<Json>, String> {
    let mut shapes: Vec<Json> = serde_json::from_str(spec.get("shapes").unwrap_or("[]")).map_err(|e| e.to_string())?;
    let Some(report) = report.filter(|r| matches!(r["status"].as_str(), Some("solved" | "under" | "redundant"))) else { return Ok(shapes) };
    let (Some(solved), from) = (report["shapes"].as_array(), report["from"].as_array()) else { return Ok(shapes) };
    let current = |list: &[Json]| list.len() == shapes.len() && list.iter().zip(&shapes).all(|(a, b)| a["id"] == b["id"]);
    let started_here = from.is_none_or(|from| current(from) && from.iter().zip(&shapes).all(|(a, b)| SOLVED_FIELDS.iter().all(|f| same_number(&a[*f], &b[*f]))));
    if !current(solved) || !started_here {
        return Ok(shapes);
    }
    for (shape, solution) in shapes.iter_mut().zip(solved) {
        for field in SOLVED_FIELDS {
            if shape.get(field).is_some() {
                shape[field] = solution[field].clone();
            }
        }
    }
    Ok(shapes)
}

/// 문서의 다른 영역이 도면이 내보낸 이름 `name` 을 읽을 때 받는 값. 영역 값이 오류면 그 오류.
pub fn name_value(value: &Value, name: &str) -> Value {
    match results(value) {
        Some((_, names)) => names.get(name).cloned().unwrap_or_else(|| error("undefined_name", format!("도면이 내보내지 않은 이름: {name}"))),
        None => value.clone(),
    }
}

fn result(expression: Expression, mut evaluation: Evaluation) -> ExpressionResult {
    if expression.field == "driving"
        && !evaluation.value.is_error()
        && !matches!(evaluation.value, Value::Quantity { v, .. } if v.is_finite() && v > 0.0)
    {
        evaluation =
            crate::value::error("invalid_dimension", "구동 치수는 양의 실수여야 합니다").into();
    }
    ExpressionResult {
        expression,
        evaluation,
    }
}

/// 계산은 패드 평가기만 호출한다. 식 하나의 오류는 다른 라벨의 결과를 버리지 않는다.
pub fn evaluate(
    spec: &Spec,
    env: &dyn Environment,
    units: &UnitTable,
) -> Result<Vec<ExpressionResult>, String> {
    expressions(spec)?
        .into_iter()
        .map(|expression| {
            let source = parse(&expression.source, Kind::Fragment)
                .map_err(|_| "식을 읽지 못했습니다".to_string())?;
            let evaluation = crate::evaluate(&source, env, units);
            Ok(result(expression, evaluation))
        })
        .collect()
}

/// 문서를 변경하지 않는 종류 명령용 진입점. 도면을 같은 위치의 임시 수식으로
/// 바꿔 평가하므로 지역·단계·함수·중복 이름·순환 규칙을 문서 평가기에 맡긴다.
/// 공용 recompute 연결 전 어댑터이며 식마다 문서 평가가 필요하다.
pub fn evaluate_in_document(
    doc: &Document,
    region: &str,
    env: &dyn crate::DocEnv,
    units: &UnitTable,
) -> Result<Vec<ExpressionResult>, String> {
    fn find<'a>(sections: &'a mut [Section], id: &str) -> Option<&'a mut crate::Region> {
        for s in sections {
            if let Some(r) = s.regions.iter_mut().find(|r| r.id == id) {
                return Some(r);
            }
            if let Some(r) = find(&mut s.children, id) {
                return Some(r);
            }
        }
        None
    }
    let mut scratch = doc.clone();
    let target = find(&mut scratch.sections, region).ok_or("도면 영역을 찾지 못했습니다")?;
    let RegionBody::Drawing(spec) = &target.body else {
        return Err("도면 영역이 아닙니다".into());
    };
    let items = expressions(spec)?;
    let mut out = Vec::new();
    for expression in items {
        let target = find(&mut scratch.sections, region).ok_or("도면 영역을 찾지 못했습니다")?;
        target.body = RegionBody::Math {
            source: expression.source.clone(),
        };
        let mut results = crate::evaluate_document(&scratch, env, units);
        let evaluation = results
            .regions
            .remove(region)
            .ok_or("계산이 꺼진 도면입니다")?;
        out.push(result(expression, evaluation));
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use serde_json::json;
    fn spec(shapes: Json) -> Spec {
        Spec {
            fields: vec![("shapes".into(), shapes.to_string())],
        }
    }
    fn dim(label: &str, driving: &str) -> Spec {
        spec(
            json!([{"id":"S9","type":"dim","p1":[0,0],"p2":[2,0],"at":[0,3],"label_expr":label,"driving":driving}]),
        )
    }
    #[test]
    fn names_and_signature() {
        let s = dim("widthValue + 2 mm", "heightValue");
        let units = UnitTable::builtin();
        assert_eq!(reads(&s, &|n| units.is_unit(n)), vec!["widthValue", "heightValue"]);
        assert!(defines(&s).is_empty());
        let mut changed = s.clone();
        changed
            .fields
            .push(("snap".into(), "{\"future\":true}".into()));
        assert_ne!(signature(&s), signature(&changed));
    }
    #[test]
    fn document_variables_and_no_mutation() {
        let doc = Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![
                    crate::Region {
                        id: "r".into(),
                        body: RegionBody::Drawing(dim("L / mm", "2*L")),
                        ..Default::default()
                    },
                    crate::Region {
                        id: "a".into(),
                        body: RegionBody::Math {
                            source: "L := 7 mm".into(),
                        },
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let before = doc.clone();
        let values = evaluate_in_document(&doc, "r", &(), &UnitTable::builtin()).unwrap();
        assert!(matches!(values[0].evaluation.value, Value::Quantity { v, .. } if v == 7.0));
        assert!(
            matches!(values[1].evaluation.value, Value::Quantity { v, .. } if (v-0.014).abs() < 1e-12)
        );
        assert_eq!(doc, before);
    }
    #[test]
    fn errors_are_per_expression() {
        let values = evaluate(&dim("missing", "-1"), &(), &UnitTable::builtin()).unwrap();
        assert!(values[0].evaluation.value.is_error());
        assert!(
            matches!(&values[1].evaluation.value, Value::Error { code, .. } if code == "invalid_dimension")
        );
    }
    #[test]
    fn bad_geometry_and_definitions() {
        for shapes in [
            json!({}),
            json!([{"id":"S1","type":"circle","c":[0,0],"r":0}]),
            json!([{"id":"S1","type":"line","p1":[0,0],"p2":[1,null]}]),
        ] {
            assert!(check(&spec(shapes)).is_err());
        }
        assert!(check(&dim("a := 1", "1")).is_err());
        assert!(check(&dim("", "1")).is_err());
    }
    #[test]
    fn duplicate_ids_and_disabled_region() {
        let mut shapes: Vec<Json> =
            serde_json::from_str(dim("1", "2").get("shapes").unwrap()).unwrap();
        shapes.push(shapes[0].clone());
        assert!(check(&spec(json!(shapes))).is_err());
        let doc = Document {
            sections: vec![Section {
                regions: vec![crate::Region {
                    id: "r".into(),
                    calc_on: false,
                    body: RegionBody::Drawing(dim("1", "2")),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(evaluate_in_document(&doc, "r", &(), &UnitTable::builtin()).is_err());
        assert!(evaluate_in_document(&doc, "absent", &(), &UnitTable::builtin()).is_err());
    }

    /// 손 계산 도면(단위 mm): 밑변 S1 (0,0)-(30,0) 에 치수 S2 를 두 끝점에 붙이고 구동 식 `a` 로 길이를 정한다. 끝점 하나는 고정, S1 은 수평.
    fn driven(driving: &str) -> Spec {
        let shapes = json!([
            {"id":"S1","type":"line","p1":[0,0],"p2":[30,0]},
            {"id":"S2","type":"dim","p1":[0,0],"p2":[30,0],"at":[0,5],"label_expr":"a / mm","driving":driving},
            {"id":"S3","type":"circle","c":[50,0],"r":5}
        ]);
        let constraints = json!([
            {"id":"F","kind":"fix","of":["S1.p1"],"at":[0,0]},
            {"id":"H","kind":"horizontal","of":["S1"]},
            {"id":"D1","kind":"coincident","of":["S2.p1","S1.p1"]},
            {"id":"D2","kind":"coincident","of":["S2.p2","S1.p2"]}
        ]);
        let exports = json!({"w":"S2","area":{"measure":"area","of":["S3"]},"round":{"measure":"length","of":["S3"]}});
        Spec {
            fields: vec![("shapes".into(), shapes.to_string()), ("constraints".into(), constraints.to_string()), ("exports".into(), exports.to_string())],
        }
    }

    fn drawing_doc(var: &str, driving: &str) -> Document {
        let math = |id: &str, source: &str| crate::Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Default::default() };
        Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![
                    math("m1", var),
                    crate::Region { id: "d".into(), body: RegionBody::Drawing(driven(driving)), ..Default::default() },
                    math("m2", "b := w + 10 mm"),
                    math("m3", "c := area"),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn quantity(r: &crate::DocResults, id: &str) -> f64 {
        match &r.regions[id].value {
            Value::Quantity { v, .. } => *v,
            other => panic!("{id}: {other:?}"),
        }
    }

    /// 문서 재계산이 도면을 계산한다: 구동 식은 패드 변수를 읽어 풀이에 들어가고, 내보낸 이름은 아래 식에서 쓰이며, 변수를 바꾸면 도면이 따라 바뀐다.
    #[test]
    fn document_recompute_drives_sketch_and_exports_names() {
        let units = UnitTable::builtin();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let r = crate::evaluate_document(&drawing_doc("a := 40 mm", "a"), &(), &units);
        assert!(!r.regions["d"].value.is_error(), "{:?}", r.regions["d"].value);
        assert!(near(quantity(&r, "m2"), 0.05), "w=40mm 이므로 b=50mm: {}", quantity(&r, "m2"));
        // 원 반지름 5 mm: 넓이 25π mm² = 25π·1e-6 m².
        assert!(near(quantity(&r, "m3"), 25.0 * std::f64::consts::PI * 1e-6), "{}", quantity(&r, "m3"));
        let report = solve_report(&r.regions["d"].value).unwrap();
        assert_eq!(report["status"], "under", "원은 구속이 없어 자유도가 남는다");
        let p2 = &report["shapes"][0]["p2"];
        assert!((p2[0].as_f64().unwrap() - 40.0).abs() < 1e-6 && p2[1].as_f64().unwrap().abs() < 1e-6, "{p2}");
        assert_eq!(report["driving"]["S2"], 40.0);
        let (values, names) = results(&r.regions["d"].value).unwrap();
        assert!(matches!(values["S2.label_expr"], Value::Quantity { v, .. } if near(v, 0.04 / 0.001)));
        assert_eq!(names.len(), 3);
        // 변수를 바꾸면 도면이 따라 바뀐다.
        let r = crate::evaluate_document(&drawing_doc("a := 60 mm", "a"), &(), &units);
        assert!(near(quantity(&r, "m2"), 0.07));
        assert!((solve_report(&r.regions["d"].value).unwrap()["shapes"][0]["p2"][0].as_f64().unwrap() - 60.0).abs() < 1e-6);
    }

    /// 사용자 변수가 단위 이름(`L` 리터, `m` 미터)과 같아도 도면 식이 읽는 이름으로 센다 — 문서 재계산이 변수를 먼저 계산해 도면이 따라 바뀐다.
    #[test]
    fn variable_named_like_a_unit_is_a_dependency() {
        let units = UnitTable::builtin();
        let s = dim("L + m", "2*L");
        assert_eq!(reads(&s, &|_| false), vec!["L", "m"]);
        assert!(reads(&s, &|n| units.is_unit(n)).is_empty(), "범위에 없으면 단위로 본다");
        let math = |id: &str, source: &str| crate::Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Default::default() };
        // 도면이 변수 정의보다 위에 있다: 의존이 잡혀야 변수가 먼저 계산된다.
        let doc = Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![crate::Region { id: "d".into(), body: RegionBody::Drawing(dim("L / mm", "L")), ..Default::default() }, math("m1", "L := 7 mm")],
                ..Default::default()
            }],
            ..Default::default()
        };
        let r = crate::evaluate_document(&doc, &(), &units);
        let (values, _) = results(&r.regions["d"].value).unwrap_or_else(|| panic!("{:?}", r.regions["d"].value));
        assert!(matches!(values["S9.label_expr"], Value::Quantity { v, .. } if (v - 7.0).abs() < 1e-9), "{:?}", values["S9.label_expr"]);
    }

    /// 화면·내보내기가 같이 쓰는 도형: 저장 본문의 식·속성 그대로 + 성공한 풀이의 좌표만. 실패·낡은 풀이는 얹지 않는다.
    #[test]
    fn shapes_with_solution_overlays_only_coordinates_of_a_fresh_successful_solve() {
        let saved = spec(json!([
            {"id":"S1","type":"line","p1":[0,0],"p2":[30,0],"label_expr":"keep"},
            {"id":"S2","type":"arc","c":[0,0],"r":2,"start":10,"sweep":20}
        ]));
        let report = |status: &str, from: Json, x: f64| json!({"status": status, "from": from, "shapes": [
            {"id":"S1","type":"line","p1":[0,0],"p2":[x,0]}, {"id":"S2","type":"arc","c":[0,0],"r":2,"start":99,"sweep":99}]});
        let given = serde_json::from_str::<Json>(saved.get("shapes").unwrap()).unwrap();
        let shown = shapes_with_solution(&saved, Some(&report("under", given.clone(), 40.0))).unwrap();
        assert_eq!(shown[0]["p2"][0].as_f64(), Some(40.0));
        assert_eq!(shown[0]["label_expr"], "keep", "식은 저장 본문 그대로");
        assert_eq!(shown[1]["start"], 10, "풀이 밖 칸은 저장 본문 그대로");
        for status in ["conflict", "no_convergence"] {
            assert_eq!(shapes_with_solution(&saved, Some(&report(status, given.clone(), 40.0))).unwrap(), given.as_array().unwrap().clone(), "{status}");
        }
        let mut moved = given.clone();
        moved[0]["p2"] = json!([31, 0]);
        assert_eq!(shapes_with_solution(&saved, Some(&report("solved", moved, 40.0))).unwrap()[0]["p2"], json!([30, 0]), "다른 좌표에서 출발한 낡은 풀이");
        assert_eq!(shapes_with_solution(&saved, None).unwrap()[0]["p2"], json!([30, 0]));
    }

    /// 식 오류는 그 식만(영역 전체가 아니라), 아래 영역은 이름을 못 찾는 오류를 받는다.
    #[test]
    fn bad_driving_expression_reports_per_expression_and_leaves_others() {
        let units = UnitTable::builtin();
        let r = crate::evaluate_document(&drawing_doc("a := 40 mm", "-a"), &(), &units);
        let (values, _) = results(&r.regions["d"].value).unwrap();
        assert!(values["S2.driving"].is_error());
        assert!(matches!(values["S2.label_expr"], Value::Quantity { .. }));
        let report = solve_report(&r.regions["d"].value).unwrap();
        assert!(report["issues"].to_string().contains("구동 치수 값이 없거나"), "{report}");
        // 길이가 아닌 단위(질량)는 단위 불일치로 거절한다.
        let r = crate::evaluate_document(&drawing_doc("a := 40 mm", "3 kg"), &(), &units);
        assert!(results(&r.regions["d"].value).unwrap().0["S2.driving"].is_error());
    }

    /// 구속 충돌이면 마지막 해(저장된 좌표)를 유지하고, 내보낸 값은 stale 로 표시된다.
    #[test]
    fn conflict_keeps_last_solution_and_marks_exports_stale() {
        let units = UnitTable::builtin();
        let mut doc = drawing_doc("a := 40 mm", "a");
        let RegionBody::Drawing(spec) = &mut doc.sections[0].regions[1].body else { unreachable!() };
        let mut cons: Vec<Json> = serde_json::from_str(spec.get("constraints").unwrap()).unwrap();
        cons.push(json!({"id":"X","kind":"distance","of":["S1.p1","S1.p2"],"value":9}));
        spec.fields.iter_mut().find(|(k, _)| k == "constraints").unwrap().1 = Json::Array(cons).to_string();
        let r = crate::evaluate_document(&doc, &(), &units);
        let report = solve_report(&r.regions["d"].value).unwrap();
        assert_eq!(report["status"], "conflict");
        assert_eq!(report["shapes"][0]["p2"][0], 30.0, "저장된 좌표 그대로");
        let (_, names) = results(&r.regions["d"].value).unwrap();
        assert_eq!(names["w"].validity(), Validity::Stale);
    }

    /// 구속이 없는 도면은 풀이 보고 없이 잰 값만 내보낸다(원 하나의 넓이·둘레, 두 선의 각).
    #[test]
    fn measure_only_drawing_exports_without_report() {
        let units = UnitTable::builtin();
        let shapes = json!([
            {"id":"S1","type":"line","p1":[0,0],"p2":[10,0]},
            {"id":"S2","type":"line","p1":[0,0],"p2":[0,10]},
            {"id":"S3","type":"arc","c":[0,0],"r":10,"start":0,"sweep":90}
        ]);
        let exports = json!({"ang":{"measure":"angle","of":["S1","S2"]},"arc":{"measure":"length","of":["S3"]},"sweep":{"measure":"angle","of":["S3"]}});
        let spec = Spec { fields: vec![("shapes".into(), shapes.to_string()), ("exports".into(), exports.to_string())] };
        let value = evaluate_drawing(&spec, &(), &units).value;
        let (_, names) = results(&value).unwrap();
        let (a, b) = (name_value(&value, "ang"), name_value(&value, "arc"));
        assert!(matches!(a, Value::Quantity { v, validity: Validity::Complete, .. } if (v - std::f64::consts::FRAC_PI_2).abs() < 1e-9), "{a:?}");
        assert!(matches!(b, Value::Quantity { v, .. } if (v - 10.0 * std::f64::consts::FRAC_PI_2 * 1e-3).abs() < 1e-12), "{b:?}");
        assert!(matches!(name_value(&value, "sweep"), Value::Quantity { v, .. } if (v - std::f64::consts::FRAC_PI_2).abs() < 1e-9));
        assert_eq!(names.len(), 3);
        assert!(solve_report(&value).is_some_and(|r| r["constrained"] == false), "재기만 하는 도면은 partial 이 아니다");
        assert!(name_value(&value, "nope").is_error());
        assert_eq!(defines(&spec), vec!["ang", "arc", "sweep"]);
    }

    /// 식도 구속도 내보내기도 없는 도면(기존 문서)은 풀이 없이 그대로 계산된다 — 파일 호환.
    #[test]
    fn plain_drawing_has_no_solve_and_still_evaluates() {
        let value = evaluate_drawing(&spec(json!([{"id":"S1","type":"circle","c":[0,0],"r":1}])), &(), &UnitTable::builtin()).value;
        assert!(results(&value).is_some() && solve_report(&value).is_none());
        assert!(evaluate_drawing(&spec(json!({})), &(), &UnitTable::builtin()).value.is_error());
    }

    /// 화면 명령 `solve_now`: 끌기는 점을 목표로 끌어 구속을 지키고, 모순이면 마지막 해를 돌려준다(warm start 는 호출마다 직전 좌표를 넘겨 이어진다).
    #[test]
    fn solve_now_drag_keeps_constraints() {
        let spec = driven("a");
        let driving = HashMap::from([("S2".to_owned(), 30.0)]);
        let report = solve_now(&spec, &driving, Some(("S1.p2", [20.0, 15.0]))).unwrap();
        // S2 가 거리 30 구동이라 S1.p2 는 원점에서 30 떨어진 곳(수평 구속이라 (30,0))에 머문다 — 모순이라 마지막 해 유지.
        assert!(matches!(report["status"].as_str(), Some("conflict" | "no_convergence")), "{report}");
        assert_eq!(report["shapes"][0]["p2"][0], 30.0);
        let free = solve_now(&spec, &HashMap::new(), None).unwrap();
        assert_ne!(free["status"], "conflict", "{free}");
    }
}
