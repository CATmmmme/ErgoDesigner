//! block 영역(design-plan 2.1, Q-B ① `[사용자 2026-11-13, note-0371 '전부 권장안']`): 문서 안 구역(섹션)을 '블록 정의'로 삼고,
//! 이 영역이 그 정의의 인스턴스가 된다. 저장 키는 C1 그대로 `def`(정의 구역 id 문자열)·`inputs`(`{이름: 식 글}`) 둘뿐이다.
//! 정의 구역 안 수식 영역(계산 켠 것, 위→아래)의 `이름 := 식` 을 이 영역이 다시 계산하되, `inputs` 에 이름이 있으면 그 줄 대신 입력 식 값을 쓴다.
//! 결과는 셀렉터 영역과 같은 모양 — 영역 id 를 이름으로 하는 `Record`(정의 줄 이름 → 값) 라서 다른 영역이 `인스턴스.x` 로 읽는다.
//! 정의 줄이 읽는 바깥 이름은 **인스턴스가 놓인 자리**의 범위에서 풀린다(정의 구역 자리가 아님) — 같은 정의를 어디서든 불러 쓰려는 선택.
//! 정의 줄을 고치면 그 구역이 정의인 모든 인스턴스가 다시 계산된다(의존 변은 resolve.rs, 정의 줄 비교는 지문이 맡는다).
use super::RawSpec;
use crate::{
    Environment, Evaluation, Function, UserFunction, Validity, Value, evaluate,
    value::{error, unit_error},
};
use indexmap::IndexMap;
use pad_parse::{Kind, Name, Source, Stmt, Target, parse};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::sync::Arc;

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["def", "inputs"];

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

// 화면 View 의 defines·reads 는 종류 분기(mod.rs)가 이 둘을 부르는 모양이라 영역 id·정의 줄이 없다 — 의존은 resolve.rs 가 `BlockJob` 으로 직접 낸다.
pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

/// 저장 키를 읽은 모양.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub def: String,
    /// 입력 이름 → 식 글(이름순 고정 — 저장은 JSON 객체라 순서에 뜻이 없다).
    pub inputs: Vec<(String, String)>,
}

/// `def`·`inputs` 읽기. 초안(`def` 없음)과 모양 틀림은 이유 글.
pub fn parse_spec(spec: &Spec) -> Result<Parsed, String> {
    spec.check(KEYS)?;
    let def = match spec.get("def").map(serde_json::from_str::<Json>) {
        Some(Ok(Json::String(s))) if !s.trim().is_empty() => s,
        Some(Ok(Json::String(_) | Json::Null)) | None => return Err("블록 정의 구역(def)이 필요합니다".into()),
        _ => return Err("블록 정의 구역(def)은 구역 id 문자열이어야 합니다".into()),
    };
    let mut inputs: Vec<(String, String)> = match spec.get("inputs").map(serde_json::from_str::<Json>) {
        None | Some(Ok(Json::Null)) => Vec::new(),
        Some(Ok(Json::Object(o))) => o
            .into_iter()
            .map(|(k, v)| match v {
                Json::String(s) => Ok((k, s)),
                _ => Err(format!("입력 '{k}' 의 식은 문자열이어야 합니다")),
            })
            .collect::<Result<_, _>>()?,
        _ => return Err("입력(inputs)은 {이름: 식} 객체여야 합니다".into()),
    };
    inputs.sort(); // serde_json 의 객체 순서는 빌드 기능(preserve_order)에 따라 달라져 이름순으로 고정한다
    Ok(Parsed { def, inputs })
}

fn parsed_line(line: &str) -> Result<Source, String> {
    parse(line, Kind::Statement).or_else(|e| parse(line, Kind::Fragment).map_err(|_| e)).map_err(|e| e.to_string())
}

/// 정의 줄들이 값으로 정의하는 이름(위→아래, 중복 없음). 못 읽는 줄은 건너뛴다 — 계산 때 오류가 된다.
pub fn value_names(lines: &[String]) -> Vec<Name> {
    let mut out: Vec<Name> = Vec::new();
    for line in lines {
        if let Ok(Source::Statement(Stmt::Def { target: Target::Name(n), .. })) = parsed_line(line)
            && !out.contains(&n)
        {
            out.push(n);
        }
    }
    out
}

/// resolve.rs 가 만드는 평가 작업. `problem` 은 해소 때 이미 정해진 오류(모양 틀림·없는 정의·순환·입력 이름 틀림).
#[derive(Clone, Debug, PartialEq)]
pub struct BlockJob {
    pub def: String,
    pub inputs: Vec<(String, String)>,
    /// 정의 구역의 수식 줄(`solve::section_lines`). 정의 구역이 없으면 빈 목록.
    pub lines: Vec<String>,
    pub problem: Option<(&'static str, String)>,
}

/// 바깥 환경 위에 정의 줄이 쌓는 지역 이름을 얹은 환경. 호출자의 지역은 새지 않는다.
struct Local<'a> {
    base: &'a dyn Environment,
    vars: Vec<(Name, Value)>,
    funcs: Vec<(Name, Arc<UserFunction>)>,
}

impl Environment for Local<'_> {
    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }

    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.base.selector()
    }

    fn symbolic(&self) -> Option<&dyn crate::SymbolicEngine> {
        self.base.symbolic()
    }

    fn code_allowed(&self) -> bool {
        self.base.code_allowed()
    }

    fn lookup(&self, name: &Name) -> Option<Value> {
        self.vars.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.clone()).or_else(|| self.base.lookup(name))
    }

    fn host_call(&self, name: &str, args: &[Value]) -> Option<Value> {
        self.base.host_call(name, args)
    }

    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        self.funcs.iter().rev().find(|(k, _)| k == name).map(|(_, f)| f.clone()).or_else(|| self.base.function(name))
    }
}

/// 인스턴스 평가. 값은 `Record{이름 → 값}`(정의 줄 순서). 한 줄의 오류는 그 이름의 필드 값(오류)으로 두고 읽는 쪽에서 오류가 된다.
/// 입력 식 오류·입력 단위가 정의 줄과 다름·못 읽는 줄·지원 안 하는 문장은 인스턴스 전체 오류 값.
pub fn evaluate_block(job: &BlockJob, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    run(job, env, units).unwrap_or_else(|e| e).into()
}

fn run(job: &BlockJob, env: &dyn Environment, units: &UnitTable) -> Result<Value, Value> {
    if let Some((code, msg)) = &job.problem {
        return Err(error(code, msg.clone()));
    }
    // 입력 식은 바깥(인스턴스 자리) 범위에서 한 번 계산한다.
    let mut given: Vec<(Name, Value)> = Vec::new();
    for (name, text) in &job.inputs {
        let key = one_name(name).ok_or_else(|| error("block_input_name", format!("입력 이름 '{name}' 을 읽을 수 없습니다")))?;
        let value = match parse(text, Kind::Fragment) {
            Ok(source @ Source::Fragment(_)) => evaluate(&source, env, units).value,
            Ok(_) => return Err(error("parse_error", format!("입력 '{name}': 식이 아닙니다"))),
            Err(e) => return Err(error("parse_error", format!("입력 '{name}': {e}"))),
        };
        value.ready()?;
        given.push((key, value));
    }
    let mut local = Local { base: env, vars: Vec::new(), funcs: Vec::new() };
    let mut fields: IndexMap<String, Value> = IndexMap::new();
    let mut used = vec![false; given.len()];
    for line in &job.lines {
        if env.cancelled() {
            return Err(error("cancelled", "계산이 취소되었습니다"));
        }
        let source = parsed_line(line).map_err(|e| error("parse_error", format!("정의 줄 '{line}': {e}")))?;
        match &source {
            Source::Statement(Stmt::Def { target: Target::Name(name), .. }) => {
                let own = evaluate(&source, &local, units).value;
                let value = match given.iter().position(|(k, _)| k == name) {
                    Some(i) => {
                        used[i] = true;
                        let over = given[i].1.clone();
                        same_unit(name, &own, &over)?;
                        over
                    }
                    None => own,
                };
                local.vars.push((name.clone(), value.clone()));
                fields.insert(name.to_string(), value);
            }
            Source::Statement(Stmt::Def { target: Target::Func(name, params), rhs, .. }) => {
                if given.iter().any(|(k, _)| k == name) {
                    return Err(error("block_input_name", format!("'{name}' 은 함수라 입력으로 덮을 수 없습니다")));
                }
                local.funcs.push((name.clone(), Arc::new(UserFunction { params: params.clone(), body: rhs.clone() })));
            }
            // 결과 표시 줄(`x =`)·식 조각·대상 없는 기호 평가는 값을 정의하지 않는다.
            Source::Fragment(_) | Source::Statement(Stmt::Eval { .. } | Stmt::Symbolic { target: None, .. }) => {}
            Source::Statement(_) => {
                return Err(error("block_line", format!("정의 줄 '{line}' 은 블록 안에서 지원하지 않습니다(전역·단위 정의·`clear`·첨자 대입)")));
            }
        }
    }
    if let Some(i) = used.iter().position(|u| !u) {
        return Err(error("block_input_name", format!("정의 구역에 '{}' 값 정의가 없습니다", given[i].0)));
    }
    Ok(Value::Record { fields, validity: Validity::Complete })
}

fn one_name(text: &str) -> Option<Name> {
    match parse(text, Kind::Fragment) {
        Ok(Source::Fragment(pad_parse::Expr::Ident(n))) if n.to_string() == text => Some(n),
        _ => None,
    }
}

/// 입력 값이 정의 줄 값과 같은 단위 차원인가. 둘 다 수일 때만 비교한다(정의 줄이 오류거나 수가 아니면 입력을 그대로 받는다).
fn same_unit(name: &Name, own: &Value, over: &Value) -> Result<(), Value> {
    if let (Value::Quantity { meta: a, .. }, Value::Quantity { meta: b, .. }) = (own, over)
        && let Err(e) = a.compare(b)
    {
        let Value::Error { msg, .. } = unit_error(e) else { return Ok(()) };
        return Err(error("block_unit", format!("입력 '{name}' 의 단위가 정의 줄과 맞지 않습니다: {msg}")));
    }
    Ok(())
}

/// 평가 값 → 화면용 보고 `{ok:true, fields:[{name, text}]}` | `{ok:false, code, message}` — 표 보기·결과 칸이 읽는다.
/// 수치는 SI 값 글이다(표시 단위 변환은 화면 쪽 몫).
pub fn report(value: &Value) -> Json {
    match value {
        Value::Record { fields, .. } => json!({
            "ok": true,
            "fields": fields.iter().map(|(name, v)| json!({ "name": name, "text": field_text(v) })).collect::<Vec<_>>(),
        }),
        Value::Error { code, msg, .. } => json!({ "ok": false, "code": code, "message": msg }),
        _ => json!({ "ok": false, "code": "bad_report", "message": "블록 영역 값이 아닙니다" }),
    }
}

fn field_text(v: &Value) -> String {
    match v {
        Value::Quantity { v, .. } => crate::number_text(*v),
        Value::Matrix { rows, cols, .. } => format!("{rows}×{cols} 행렬"),
        Value::Array { rows, cols, .. } => format!("{rows}×{cols} 배열"),
        Value::Str(s) => format!("\"{}\"", &**s),
        Value::Bool(b) => b.to_string(),
        Value::Function(Function::User(_) | Function::Builtin(_)) => "함수".into(),
        Value::Error { msg, .. } => msg.clone(),
        other => format!("{other:?}"),
    }
}
