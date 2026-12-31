//! 셀렉터 영역(design-plan 2.1·5절): 입력 식 평가 → 도구 모듈 단위 숫자 → 묶인 엔진 → `R.<key>` 값.
//!
//! pad-core 는 pad-sel 에 의존하지 않는다. 엔진 호출은 [`SelectorEngine`] 경계 하나이고 pad-app 이 채운다.
//! 결과 값의 모양은 영역 id 를 이름으로 하는 `Record` 하나다(`R` = 영역 id).
use crate::{
    Environment, Evaluation, SelectorSpec, Validity, Value, evaluate,
    unit_expr::resolve_with,
    value::{error, unit_result},
};
use crate::document::SelectorPins;
use indexmap::IndexMap;
use pad_parse::{Expr, Kind, Name, Rhs, Source, Stmt, Target, UnOp, parse};
use pad_units::{Meta, Period, Unit, UnitTable, from_unit, to_unit};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// 걷은 옛 도구(R0768): 도구 id → 그 도구가 들었던 옛 팩. 지금은 어느 팩에도 담아 내놓지 않으므로 그 팩을 가져오라고 권하지 않는다.
/// 옛 팩을 깔아 둔 PC 에서는 팩이 도구를 알려 주므로 이 안내에 오지 않는다. scripts/bundle_selector.py 도 이 파일을 읽는다.
const RETIRED_TOOLS: &str = include_str!("../data/retired_tools.json");
/// 걷은 옛 도구를 쓰려 할 때의 말(도구 이름 뒤에 붙인다).
pub const RETIRED_NOTE: &str = "걷은 옛 도구라 새로 계산할 수 없습니다";

pub fn retired_tool(tool_id: &str) -> bool {
    retired_pack(tool_id).is_some()
}

/// 걷은 옛 도구가 들었던 옛 팩 이름.
fn retired_pack(tool_id: &str) -> Option<&'static str> {
    static TABLE: std::sync::OnceLock<BTreeMap<String, String>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(RETIRED_TOOLS).unwrap_or_default()).get(tool_id).map(String::as_str)
}

/// 도구가 엔진에 없는 까닭.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissingTool {
    /// 이 팩에 든 도구 — 가져오면 된다.
    Pack(String),
    /// 걷은 옛 도구이고 그 옛 팩이 깔려 있으나 쓸 수 없다. 새 판을 구할 수 없으니 권하지 않는다.
    OldPack(String),
    /// 걷지 않은 모르는 도구인데 팩 소개를 읽지 못한 설치 팩이 있다(폴더 이름) — 그 안의 도구일 수 있다.
    Unreadable(String),
    Retired,
    Unknown,
}

pub fn missing_tool(engine: &dyn SelectorEngine, tool_id: &str) -> MissingTool {
    match engine.pack_of(tool_id) {
        Some(pack) if retired_tool(tool_id) => MissingTool::OldPack(pack),
        Some(pack) => MissingTool::Pack(pack),
        None => {
            let unreadable = engine.unreadable_packs();
            match retired_pack(tool_id) {
                // 걷은 도구를 못 읽은 폴더 탓으로 돌리는 것은 그 도구의 옛 팩 폴더일 때뿐이다.
                Some(old) if unreadable.iter().any(|folder| folder == old) => MissingTool::OldPack(old.to_owned()),
                Some(_) => MissingTool::Retired,
                None if unreadable.is_empty() => MissingTool::Unknown,
                None => MissingTool::Unreadable(unreadable.join(", ")),
            }
        }
    }
}

/// 없는 도구를 쓰려 할 때의 글. `in_document` = 문서 영역(계산 결과는 문서에 저장하지 않으므로 '결과가 남는다' 고 적지 않는다), 아니면 창·가져오기('계산 항목').
pub fn missing_tool_text(engine: &dyn SelectorEngine, tool_id: &str, in_document: bool) -> String {
    let noun = if in_document { "도구" } else { "계산 항목" };
    match missing_tool(engine, tool_id) {
        MissingTool::Pack(pack) => format!("{noun} '{tool_id}' 가 없습니다 — {pack} 팩을 가져오세요"),
        MissingTool::OldPack(pack) => format!("{noun} '{tool_id}' 를 쓸 수 없습니다 — 깔린 {pack} 팩이 이 앱과 맞지 않거나 손상됐고, 그 팩은 지금 제공되지 않습니다"),
        MissingTool::Unreadable(folders) => format!("{noun} '{tool_id}' 가 없습니다 — 읽지 못한 팩(폴더 {folders})이 있습니다. 그 팩을 다시 가져오세요"),
        MissingTool::Retired if in_document => format!("{noun} '{tool_id}' 는 {RETIRED_NOTE} — 문서에 저장한 입력과 기록은 그대로입니다"),
        MissingTool::Retired => format!("{noun} '{tool_id}' 는 {RETIRED_NOTE}"),
        MissingTool::Unknown => format!("{noun} '{tool_id}' 가 없습니다 — 그 {noun}의 팩을 가져오세요"),
    }
}

/// 엔진이 도구 하나에 대해 아는 것: 입력 핀 → 단위 글(도구 명세 `tool.json` `inputs[].unit`, 빈 글 = 무차원)과 카탈로그 지문.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolInfo {
    pub pins: BTreeMap<String, String>,
    /// init `catalogs[tool]`. 카탈로그 JSON 이 없는 도구는 None.
    pub catalog_sha256: Option<String>,
    /// 도구 입력 계약이 받는 모든 키(manifest `input_keys`, 도구 모듈 WEB_KEYS). 모르면 None — `selection` 키를 보내지 않는다.
    pub input_keys: Option<BTreeSet<String>>,
}

/// 묶인 셀렉터 엔진(`py-selector`)의 패드 쪽 경계. 구현은 pad-app(`pad_sel::Selector`), 시험은 가짜 엔진.
pub trait SelectorEngine: Send + Sync {
    /// 묶인 엔진 태그(없으면 커밋). 영역의 `pins.selector_version` 과 비교한다.
    fn version(&self) -> String;
    /// 도구 하나의 판: 핀(`pins.selector_version`)·낡음 판정·캐시 키에 쓴다. 기본은 엔진 판, 팩의 도구는 그 팩의 판이다(팩 설계 4절).
    fn tool_version(&self, _tool_id: &str) -> String {
        self.version()
    }
    /// 이 도구가 든 팩 이름(엔진 manifest `pack_of`). 엔진에 없는 도구를 쓰는 문서가 어느 팩을 가져와야 하는지 알리는 데 쓴다. 모르면 None.
    fn pack_of(&self, _tool_id: &str) -> Option<String> {
        None
    }
    /// 설치됐지만 팩 소개(`pack.json`)를 읽지 못한 팩의 폴더 이름([`missing_tool`]).
    fn unreadable_packs(&self) -> Vec<String> {
        Vec::new()
    }
    /// init `tools` 에 있는 도구의 정보. 없으면 None → 영역은 `unsupported`.
    fn tool(&self, tool_id: &str) -> Option<ToolInfo>;
    /// `{"type":"calc"}` 한 번. `input` 은 JSON 객체 글, 반환은 엔진 응답의 `json` 글자 그대로. 실패는 사람이 읽을 문장.
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String>;
    /// 후보 진입점 `{"type":"calc","tool":"<tool_id>:candidates"}` 한 번(엔진 bridge.CANDIDATES — 같은 조건으로 후보 형번 전부, 사용률 그래프 점 `graph` 포함).
    /// `input` 은 `calc` 와 같은 JSON 객체 글, 반환은 엔진 응답의 `json` 글자 그대로. 후보 진입점이 없는 도구는 엔진이 `ok:false`·`unknown_tool` 로 답한다.
    /// 재계산 길에는 얹지 않는다 — 사용자가 후보 그래프를 누를 때만 부른다. 구현하지 않은 엔진은 오류.
    fn candidates(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Err("이 셀렉터 엔진은 후보 계산을 지원하지 않습니다".into())
    }
    /// 이 도구의 `tool.json` 에 `workbench` 절(넓은 작업대, R0716 ②-B)이 있는가. 있는 도구에만 영역의 작업대 상태(`SelectorSpec::workbench`)를 엔진에 보낸다 —
    /// 옛 팩·옛 도구는 모르는 키를 거절하므로 보내지 않는다. 모르면 false.
    fn has_workbench(&self, _tool_id: &str) -> bool {
        false
    }
    /// 화면의 '셀렉터 영역 넣기'·핀 이름표용 도구 목록: `[{id, title, maker, status, inputs:[{key, kind, label, unit, value}]}]`
    /// (엔진 `data/tools/*/tool.json` 에서 읽는다. `value` 는 그 핀의 엔진 기본값). 모르면 빈 목록 — 계산에는 쓰지 않는다.
    fn tool_list(&self) -> Vec<serde_json::Value> {
        Vec::new()
    }
}

/// 지금 엔진 기준 핀(영역에 '현재 엔진으로 다시 계산' 때 쓴다). 도구가 없으면 None.
pub fn current_pins(engine: &dyn SelectorEngine, tool_id: &str) -> Option<SelectorPins> {
    let info = engine.tool(tool_id)?;
    Some(SelectorPins {
        selector_version: engine.tool_version(tool_id),
        catalog_sha256: info.catalog_sha256.unwrap_or_default(),
        extra: String::new(),
    })
}

/// 같은 (도구, 입력 글)이면 엔진을 다시 부르지 않는 껍데기(design-plan 3.1: 입력이 같으면 재평가 생략, 실패·미완료는 캐시 안 함).
pub struct CachedSelector<E> {
    inner: E,
    /// 키 = (도구, 입력 글, 엔진 판, 카탈로그 지문) — 엔진이 바뀌면 같은 입력도 다시 부른다.
    cache: Mutex<HashMap<(String, String, String, String), String>>,
}

/// shortcut: 가득 차면 통째로 비운다(사용 빈도 순 제거 없음). 계산서 하나의 영역 수보다 충분히 크다 `[사용자 2026-11-08]`.
const CACHE_LIMIT: usize = 256;

impl<E: SelectorEngine> CachedSelector<E> {
    pub fn new(inner: E) -> Self {
        Self { inner, cache: Mutex::new(HashMap::new()) }
    }
}

impl<E: SelectorEngine> SelectorEngine for CachedSelector<E> {
    fn version(&self) -> String {
        self.inner.version()
    }
    fn tool_version(&self, tool_id: &str) -> String {
        self.inner.tool_version(tool_id)
    }
    fn pack_of(&self, tool_id: &str) -> Option<String> {
        self.inner.pack_of(tool_id)
    }
    fn unreadable_packs(&self) -> Vec<String> {
        self.inner.unreadable_packs()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.inner.tool(tool_id)
    }
    fn tool_list(&self) -> Vec<serde_json::Value> {
        self.inner.tool_list()
    }
    fn has_workbench(&self, tool_id: &str) -> bool {
        self.inner.has_workbench(tool_id)
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        let sha = self.inner.tool(tool_id).and_then(|t| t.catalog_sha256).unwrap_or_default();
        let key = (tool_id.to_owned(), input.to_owned(), self.inner.tool_version(tool_id), sha);
        if let Some(hit) = self.cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return Ok(hit);
        }
        let json = self.inner.calc(tool_id, input)?;
        let settled = serde_json::from_str::<serde_json::Value>(&json)
            .is_ok_and(|v| v["ok"] == true && v["complete"] == true);
        if settled && let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= CACHE_LIMIT {
                cache.clear();
            }
            cache.insert(key, json.clone());
        }
        Ok(json)
    }
    /// 후보 호출은 캐시하지 않는다(사용자가 누를 때만 부르고, 응답이 후보 전부의 표라 쌓지 않는다).
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.inner.candidates(tool_id, input)
    }
}

/// 풀이된 셀렉터 영역: 핀 식을 미리 파싱해 둔다. 결과 이름이 될 수 없는 id 는 `name_error`.
#[derive(Clone, Debug)]
pub struct SelectorJob {
    pub spec: SelectorSpec,
    /// 핀마다 파싱한 식(못 읽는 글은 None — 계산 때 `unreadable` 안내 오류가 된다, 파서 말은 화면에 내지 않는다).
    pub exprs: Vec<Option<Expr>>,
    /// 의존 추출용 합성 문장 `<id> := [식, …]` (정의 이름 + 모든 핀 식의 사용 이름이 일반 수식과 같은 계약으로 잡힌다).
    pub source: Source,
    pub name_error: Option<String>,
    /// 작업대 조건 칩 중 패드 식(`text`)이 든 것(작업대 상태 `facets[index].text`). 식은 영역 환경에서 평가해 도구 단위 숫자로 바꾸고, 쓰는 이름은 `source` 에 같이 든다.
    pub facets: Vec<FacetJob>,
}

/// 작업대 조건 칩 하나의 식: `facets` 배열 안 순번·칩 키·도구 단위 글(`unit`, 빈 글 = 무차원)·미리 파싱한 식.
#[derive(Clone, Debug)]
pub struct FacetJob {
    pub index: usize,
    pub key: String,
    pub unit: String,
    pub text: String,
    pub expr: Result<Expr, String>,
}

/// 작업대 상태 원문의 JSON 객체(없음·깨짐·객체 아님은 None).
fn workbench_map(text: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(m)) => Some(m),
        _ => None,
    }
}

/// 작업대 상태의 조건 칩 중 `text` 식이 비지 않은 것: (순번, 키, 식, 단위).
pub fn facet_texts(workbench: &str) -> Vec<(usize, String, String, String)> {
    let Some(map) = workbench_map(workbench) else { return Vec::new() };
    let text = |f: &serde_json::Value, key: &str| f[key].as_str().unwrap_or_default().to_owned();
    map.get("facets")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, f)| f["text"].as_str().is_some_and(|t| !t.trim().is_empty()))
        .map(|(i, f)| (i, text(f, "key"), text(f, "text"), text(f, "unit")))
        .collect()
}

impl SelectorJob {
    pub(crate) fn new(region_id: &str, spec: &SelectorSpec) -> Self {
        let exprs: Vec<Option<Expr>> = spec
            .inputs
            .iter()
            .map(|(_, text)| {
                if text.trim().is_empty() {
                    return Some(Expr::Str(String::new())); // 자리 표지 — 보낼 때 null 로 바뀐다
                }
                match parse(text, Kind::Fragment) {
                    Ok(Source::Fragment(e)) => Some(e),
                    _ => None, // 문장(`x := 1`)·파서 오류 — 안내는 계산 때 도구 단위를 알고 만든다(unreadable)
                }
            })
            .collect();
        let (name, name_error) = match parse(region_id, Kind::Fragment) {
            Ok(Source::Fragment(Expr::Ident(n))) if n.to_string() == region_id => (Some(n), None),
            _ => (None, Some(format!("영역 id '{region_id}' 는 결과 이름(식별자)이 될 수 없습니다"))),
        };
        let facets: Vec<FacetJob> = facet_texts(&spec.workbench)
            .into_iter()
            .map(|(index, key, text, unit)| {
                let expr = match parse(&text, Kind::Fragment) {
                    Ok(Source::Fragment(e)) => Ok(e),
                    Ok(_) => Err(format!("조건 {key}: 식이 아닙니다")),
                    Err(e) => Err(format!("조건 {key}: {e}")),
                };
                FacetJob { index, key, unit, text, expr }
            })
            .collect();
        let mut row: Vec<Expr> = exprs.iter().zip(&spec.inputs).filter(|(_, (_, t))| !t.trim().is_empty()).filter_map(|(e, _)| e.clone()).collect();
        row.extend(facets.iter().filter_map(|f| f.expr.as_ref().ok().cloned()));
        let list = Expr::Matrix(vec![row]);
        let source = match name {
            Some(n) => Source::Statement(Stmt::Def { target: Target::Name(n), rhs: Rhs::Expr(list), show: None }),
            None => Source::Fragment(list),
        };
        Self { spec: spec.clone(), exprs, source, name_error, facets }
    }
}

/// 셀렉터 도구 명세의 단위 글 → 패드 단위 글(빈 글 = 무차원). 별칭 표 하나로 핀과 결과 항목이 같이 쓴다.
/// 근거는 `data/tools/*/tool.json` 의 `inputs[]` 명세 라벨이다(`[리더 2026-11-07]` 코디네이터 지시 + 라벨 확인):
/// - 분당 횟수: `min⁻¹`(16핀)·`r/min`·`RPM`·`rpm`(9핀)·`회/min`(cycles_per_min '분당 왕복 수')은 모두 "1분에 몇 번"(회전이든 왕복이든)이라
///   `min^-1` 로 읽는다. 다만 패드 `rpm` 은 2π/60 rad/s(각도 주기, `Period::Angle`)라 SI 숫자가 1/min 과 2π 배 다르다 — 입력 쪽
///   `pin_json` 이 `Period::Angle` 값(rpm·rad/s)의 SI 값을 2π 로 나눠(1회전 = 1회) `60 rpm` 도 `60/min` 도 60 으로 보낸다.
/// - 개수 표기: `개`(전동체수 Z)·`회`(1일 기동 정지)·`링크`(체인 링크)·`T`(풀리·기어 잇수 — 테슬라 아님)는 무차원 개수.
/// - 뜻이 분명한 철자: `mNm`=mN·m, `sec`=s, `시간`=h.
/// - 결과 항목의 `-`(사용률·비율 같은 무차원 값, 예: `load_ratio`·`total_ratio`·misumi_timing_belt `mint`)는 무차원이다 `[AI 제안]` — 없으면 그 항목이 `unknown_unit` 오류 값이라 식에서 못 쓴다.
///   애매한 `HRC`·`cpm`·`rev.` 는 별칭을 두지 않아 `unknown_unit` 이다.
fn tool_unit(s: &str) -> String {
    match s.trim() {
        "개" | "회" | "링크" | "T" | "-" => String::new(),
        t if per_minute(t) => "min^-1".into(),
        "mNm" => "mN*m".into(),
        "sec" => "s".into(),
        "시간" => "h".into(),
        t => t.replace("⁻¹", "^-1").replace('²', "^2").replace('³', "^3").replace('·', "*").replace('℃', "°C"),
    }
}

/// 도구 단위 글이 "분당 횟수"(회전·왕복) 표기인가.
fn per_minute(s: &str) -> bool {
    matches!(s.trim(), "min⁻¹" | "r/min" | "RPM" | "rpm" | "회/min")
}

fn parse_unit(text: &str, units: &UnitTable) -> Result<Unit, Value> {
    let bad = |why: String| error("unknown_unit", format!("단위 '{text}' 를 패드 단위 표에서 찾지 못했습니다: {why}"));
    let Ok(Source::Fragment(Expr::Conv(_, u))) = parse(&format!("0 to {}", tool_unit(text)), Kind::Fragment) else {
        return Err(bad("단위 식이 아닙니다".into()));
    };
    resolve_with(&u, units, &|_: &Name| None).map_err(|e| match e {
        Value::Error { msg, .. } => bad(msg),
        other => other,
    })
}

/// 환산 잡음(0.6/0.001 = 599.9999999999999)을 15자리 유효숫자로 걷어낸다 `[사용자 2026-11-08]`.
fn clean(n: f64) -> f64 {
    format!("{n:.14e}").parse().unwrap_or(n)
}

/// 핀 글 고치는 법의 예: 숫자 핀은 친 글의 첫 수(없으면 1)에 도구 단위를 붙인 패드 글(`20 kg`·`5/min`), 무차원 핀은 수만. 숫자 핀이 아니면 None.
fn pin_example(pin: &str, text: &str, info: &ToolInfo) -> Option<String> {
    let unit = info.pins.get(pin)?;
    let start = text.find(|c: char| c.is_ascii_digit());
    let n = start.map_or("1", |i| {
        let rest = &text[i..];
        &rest[..rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len())]
    });
    Some(if per_minute(unit) {
        format!("{n}/min")
    } else if tool_unit(unit).is_empty() {
        n.to_owned()
    } else {
        format!("{n} {}", tool_unit(unit))
    })
}

/// 식으로 읽지 못한 핀 글의 안내(파서 말 '여기서 끝나야 한다 (위치 6..8)' 대신, 감사 2612 지적 5). 화면은 `입력 <핀>:` 머리로 그 칸을 찾아 표시한다.
fn unreadable(pin: &str, text: &str, info: &ToolInfo) -> String {
    match pin_example(pin, text, info) {
        Some(ex) if ex.contains(' ') || ex.contains('/') => format!("입력 {pin}: 숫자와 단위만 넣으세요 — 예: {ex}"),
        Some(ex) => format!("입력 {pin}: 숫자만 넣으세요 — 예: {ex}"),
        None => format!("입력 {pin}: 읽을 수 없는 글입니다 — 보기에서 고르세요"),
    }
}

/// 핀 식의 값이 오류일 때: 어느 칸인지 `입력 <핀>:` 머리를 붙인다(이미 붙었으면 그대로). 모르는 이름은 넣을 꼴을 덧붙인다.
fn pin_error(pin: &str, e: Value, info: &ToolInfo) -> Value {
    match e {
        Value::Error { code, msg, origin } if !msg.starts_with("입력 ") => {
            let hint = match pin_example(pin, "", info) {
                Some(ex) if code == "undefined_name" => format!(" — 숫자와 단위(예: {ex})나 문서 변수 이름을 넣으세요"),
                _ => String::new(),
            };
            Value::Error { code, msg: format!("입력 {pin}: {msg}{hint}"), origin }
        }
        other => other,
    }
}

/// 핀 글이 단위 없는 숫자 철자(`40`·`-5`·`(2.5)`)인가.
fn bare_number(e: &Expr) -> bool {
    match e {
        Expr::Num(_) => true,
        Expr::Paren(e) | Expr::Unary(UnOp::Neg | UnOp::Pos, e) => bare_number(e),
        _ => false,
    }
}

/// 핀 값 하나를 엔진 입력 JSON 값으로. 수치는 핀의 도구 단위로 환산한 숫자, 글·참거짓은 그대로.
/// `bare` = 핀 글이 단위 없는 숫자 철자 — °·% 처럼 무차원인 도구 단위 핀에서는 rad·비율로 읽혀(40 → 2291.83°, 5 → 500 %) 거절한다.
fn pin_json(pin: &str, value: &Value, bare: bool, info: &ToolInfo, units: &UnitTable) -> Result<serde_json::Value, Value> {
    let prefix = |e: Value| match e {
        Value::Error { code, msg, origin } => Value::Error { code, msg: format!("입력 {pin}: {msg}"), origin },
        other => other,
    };
    match value {
        Value::Str(s) => Ok(serde_json::Value::String(s.to_string())),
        Value::Bool(b) => Ok(serde_json::Value::Bool(*b)),
        Value::Quantity { .. } | Value::Complex { .. } => {
            let unit = info.pins.get(pin).ok_or_else(|| {
                error("unknown_pin", format!("입력 {pin}: 이 도구의 입력 핀이 아니라 단위를 알 수 없습니다"))
            })?;
            let (v, meta) = value.real().map_err(prefix)?;
            // 분당 횟수 핀: rpm·rad/s 같은 각도 주기 값은 1회전 = 2π rad 이므로 2π 로 나눠 회수로 센다.
            // 곱셈·나눗셈에서 표지를 잃은 회전수(Lost)는 2π 를 짐작하지 않고 거절한다 `[사용자 2026-11-08]`.
            let v = match meta.period {
                Period::Lost if per_minute(unit) => {
                    return Err(error(
                        "period_mismatch",
                        format!("입력 {pin}: 회전수가 곱셈·나눗셈을 거치며 rpm(각속도)인지 분당 횟수인지 표지를 잃어 2π 배를 알 수 없습니다. `값 rpm` 또는 `값/min` 으로 다시 적으세요"),
                    ));
                }
                Period::Angle if per_minute(unit) => v / std::f64::consts::TAU,
                _ => v,
            };
            let number = if tool_unit(unit).is_empty() {
                if !meta.dim.is_dimensionless() {
                    return Err(error("unit_mismatch", format!("입력 {pin}: 무차원 수치가 필요합니다")));
                }
                v
            } else {
                let target = parse_unit(unit, units).map_err(prefix)?;
                if bare && target.dim.is_dimensionless() {
                    return Err(error("unit_mismatch", format!("입력 {pin}: 단위 없는 숫자는 {unit} 인지 rad·비율인지 알 수 없습니다 — 단위를 붙여 적으세요(예: 40 {unit})")));
                }
                // 맨 숫자가 단위 있는 핀에 오면 "차원이 서로 다릅니다" 대신 고치는 법을 준다. 값을 조용히 해석하지는 않는다(CLI 규칙). 식·변수에서 온 무차원은 아래 차원 오류 그대로.
                if bare {
                    let example = if per_minute(unit) { format!("{v}/min") } else { format!("{v} {}", tool_unit(unit)) };
                    return Err(error("unit_mismatch", format!("입력 {pin}: 단위 없는 숫자입니다 — 단위를 붙여 적으세요(예: {example})")));
                }
                // 단위가 붙었는데 차원이 다르면(mm 칸에 3 kg) 어느 단위로 적어야 하는지 덧붙인다. 무차원 식(2*3)은 위 규칙대로 차원 오류 그대로.
                if !meta.dim.is_dimensionless() && meta.dim != target.dim {
                    let want = if per_minute(unit) { "/min".to_string() } else { tool_unit(unit) };
                    return Err(error("unit_mismatch", format!("입력 {pin}: 차원이 서로 다릅니다 — {want} 단위로 적으세요")));
                }
                clean(unit_result(to_unit(v, &meta, &target)).map_err(prefix)?)
            };
            // JS JSON.stringify 는 정수값 실수를 정수 꼴(6)로 쓴다 — 셀렉터 웹이 보내는 꼴과 같게 한다. -0.0 은 0.
            let exact_int = number.is_finite() && number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_992.0; // 2^53
            #[allow(clippy::cast_possible_truncation)] // exact_int 면 손실 없음
            if exact_int {
                return Ok(serde_json::Value::from(number as i64));
            }
            serde_json::Number::from_f64(number)
                .map(serde_json::Value::Number)
                .ok_or_else(|| error("non_finite", format!("입력 {pin}: 유한하지 않은 수치입니다")))
        }
        Value::Error { .. } => Err(value.clone()),
        _ => Err(error("type_error", format!("입력 {pin}: 수치·글·참거짓만 보낼 수 있습니다"))),
    }
}

fn unsupported(headline: String) -> Value {
    let fields = IndexMap::from([
        ("verdict".to_owned(), Value::Str("unsupported".into())),
        ("headline".to_owned(), Value::Str(headline.as_str().into())),
        ("complete".to_owned(), Value::Bool(false)),
    ]);
    Value::Record { fields, validity: Validity::Unsupported }
}

fn text_of(v: &serde_json::Value, key: &str) -> Option<Value> {
    v[key].as_str().map(|s| Value::Str(s.into()))
}

/// 항목 값(단위 붙은 수치). 값이 없거나 단위를 못 읽으면 읽을 수 있는 오류 값이다(쓰면 하류가 오류).
fn item_value(item: &serde_json::Value, settled: bool, units: &UnitTable) -> Value {
    let key = item["key"].as_str().unwrap_or_default();
    let Some(raw) = item["value"].as_f64() else {
        return error("incomplete_input", format!("{key}: 값이 아직 정해지지 않았습니다"));
    };
    let unit = item["unit"].as_str().unwrap_or_default();
    let (v, meta) = if tool_unit(unit).is_empty() {
        (raw, Meta::default())
    } else {
        match parse_unit(unit, units).and_then(|u| unit_result(from_unit(raw, &u))) {
            // 분당 횟수 결과: 숫자는 도구 단위 그대로 "1분에 N 번". 회전수 표기(rpm·RPM)는 패드 rpm 과 같은 각도 주기(N rpm),
            // 그 밖(`min⁻¹`·`r/min`·`회/min`)은 회전인지 왕복인지 몰라 주기 횟수(`Period::Cycle`, Hz 와 같은 쪽)로 둔다.
            Ok((si, mut meta)) if per_minute(unit) => {
                if matches!(unit.trim(), "rpm" | "RPM") {
                    meta.period = Period::Angle;
                    (si * std::f64::consts::TAU, meta)
                } else {
                    meta.period = Period::Cycle;
                    (si, meta)
                }
            }
            Ok(x) => x,
            Err(e) => return e,
        }
    };
    // 계획 5절(237줄): complete:true·status:pass|fail 일 때만 complete. info(참고)·pending 은 partial 이라 하류 산술에 못 들어간다.
    let validity = if settled
        && item["value_state"] == "finite"
        && matches!(item["status"].as_str(), Some("pass" | "fail"))
    {
        Validity::Complete
    } else {
        Validity::Partial
    };
    Value::Quantity { v, meta, validity }
}

/// 엔진 응답 글 → 영역 값. `ok:false` 는 영역 오류, 그 밖에는 `Record`(필드: verdict 들·items 의 key 별 수치·report_json).
fn report_value(text: &str, stale: bool, units: &UnitTable) -> Value {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return error("selector_failed", "셀렉터 엔진 응답이 JSON 이 아닙니다");
    };
    match v["ok"].as_bool() {
        Some(true) => {}
        Some(false) => {
            let code = v["error"]["code"].as_str().unwrap_or("selector_error");
            let message = v["error"]["message"].as_str().unwrap_or("셀렉터 계산이 거부되었습니다");
            return error(code, message);
        }
        None => return error("selector_failed", "셀렉터 엔진 응답에 ok 가 없습니다"),
    }
    let complete = v["complete"].as_bool().unwrap_or(false);
    let mut fields: IndexMap<String, Value> = IndexMap::new();
    for key in ["verdict", "verdict_label", "verdict_color", "headline"] {
        if let Some(s) = text_of(&v, key) {
            fields.insert(key.to_owned(), s);
        }
    }
    fields.insert("complete".into(), Value::Bool(complete));
    let validity = if stale {
        Validity::Stale
    } else if v["verdict"] == "unsupported" {
        Validity::Unsupported
    } else if complete {
        Validity::Complete
    } else {
        Validity::Partial
    };
    for item in v["items"].as_array().into_iter().flatten() {
        if let Some(key) = item["key"].as_str() {
            put_item(&mut fields, &key_path(key), item_value(item, complete, units), validity);
        }
    }
    fields.insert("report_json".into(), Value::Str(text.into()));
    Value::Record { fields, validity }
}

/// 결과 키 → 필드 경로. 점은 중첩 기록(`I.life` → `R.I.life`)이고, 숫자로 시작하는 조각은 식별자가 못 되므로(`.` 뒤 숫자는 필드 접근이
/// 아니다, grammar X12) 앞 조각의 리터럴 첨자로 붙인다(`lead.0` → `R.lead_0`).
fn key_path(key: &str) -> Vec<String> {
    let mut path: Vec<String> = Vec::new();
    for seg in key.split('.') {
        match path.last_mut() {
            Some(last) if seg.starts_with(|c: char| c.is_ascii_digit()) => {
                last.push('_');
                last.push_str(seg);
            }
            _ => path.push(seg.to_owned()),
        }
    }
    path
}

/// 경로에 값을 놓는다. 먼저 놓인 값이 이기며(같은 이름이 값이면서 기록일 수 없다) 충돌하는 쪽은 `report_json` 에만 남는다.
fn put_item(fields: &mut IndexMap<String, Value>, path: &[String], value: Value, validity: Validity) {
    let Some((head, rest)) = path.split_first() else { return };
    if rest.is_empty() {
        fields.entry(head.clone()).or_insert(value);
        return;
    }
    let slot = fields.entry(head.clone()).or_insert_with(|| Value::Record { fields: IndexMap::new(), validity });
    if let Value::Record { fields: inner, .. } = slot {
        put_item(inner, rest, value, validity);
    }
}

/// 영역의 JSON 원문 칸(없음·`null`·빈 글 = 없음).
fn raw_json(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(text).ok().filter(|v| !v.is_null())
}

/// `selection{series, model}` 을 calc 입력의 같은 이름 키로 넣되, 그 도구의 입력 계약(`ToolInfo.input_keys` — 엔진 묶을 때 도구 모듈의
/// WEB_KEYS 에서 기계적으로 뽑은 것)에 있는 키만 보낸다. 엔진은 모르는 키를 거절하고(`unknown_key`) 도구마다 키가 다르기 때문이다
/// (LM가이드는 `series` 가 아니라 `series_filter`). 계약에 없는 키는 보내지 않고 무시하고, 계약 자체를 모르면(옛 묶음) 선택이 비어 있지 않을 때 `engine_contract_unknown` 오류다.
/// `inputs` 에 같은 키가 이미 다른 값으로 있으면 어느 쪽이 맞는지 알 수 없어 `selection_conflict`.
/// `options` 는 도구 입력 계약에 대응 키가 없어(계획 5절에도 모양이 없다) 비어 있지 않으면 보내지 않고 `options_unsupported`.
fn merge_selection(input: &mut BTreeMap<String, serde_json::Value>, spec: &SelectorSpec, contract: Option<&BTreeSet<String>>) -> Result<(), Value> {
    if raw_json(&spec.options).is_some_and(|o| !o.as_object().is_some_and(serde_json::Map::is_empty)) {
        return Err(error("options_unsupported", "options 는 셀렉터 도구 입력 계약에 대응하는 키가 없어 보낼 수 없습니다"));
    }
    let Some(selection) = raw_json(&spec.selection) else { return Ok(()) };
    let Some(selection) = selection.as_object() else {
        return Err(error("bad_selection", "selection 은 {series, model} 객체여야 합니다"));
    };
    // 입력 계약을 모르는 옛 묶음에서 선택을 버리고 기본 모델로 계산하면 판정이 바뀐다(3차 높음) — 오류로 멈춘다.
    if contract.is_none() && selection.values().any(|v| !v.is_null()) {
        return Err(error("engine_contract_unknown", "엔진 묶음에 도구 입력 목록이 없습니다 — 다시 묶으세요"));
    }
    for key in ["series", "model"] {
        let Some(value) = selection.get(key).filter(|v| !v.is_null()).filter(|_| contract.is_some_and(|c| c.contains(key))) else { continue };
        if !value.is_string() {
            return Err(error("bad_selection", format!("selection.{key} 는 글이어야 합니다")));
        }
        match input.get(key).filter(|v| !v.is_null()) {
            Some(existing) if existing != value => {
                return Err(error("selection_conflict", format!("inputs.{key} 와 selection.{key} 가 다릅니다")));
            }
            _ => {
                input.insert(key.to_owned(), value.clone());
            }
        }
    }
    Ok(())
}

/// 영역 하나의 평가. 입력 식은 영역 환경에서 평가하고(오류 값은 그대로 흘림), 보내기 전에 단위를 검사한다.
pub(crate) fn evaluate_selector(job: &SelectorJob, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    let mut sent = Sent::default();
    let value = evaluate_inner(job, env, units, &mut sent);
    Evaluation { scene_inputs: sent.inputs, workbench: sent.workbench, ..value.into() }
}

/// 엔진 호출이 성공했을 때 남기는 것: 보낸 도구 단위 입력(`scene_inputs`)과, 작업대 상태를 보냈다면 그 요청(`{"v":1,"facets":[…],"checks":[…]}`).
#[derive(Default)]
struct Sent {
    inputs: Option<Arc<str>>,
    workbench: Option<Arc<str>>,
}

/// 작업대 상태 → 엔진에 보낼 요청(설계안 3.3): `{"v":1,"facets":[…],"checks":[…]}`. 조건 칩의 `text`(패드 식)는 영역 환경에서 평가해 칩의 `unit` 으로 환산한 숫자 `value` 가 되고
/// (`text`·`unit` 은 요청에서 빠진다), `text` 가 빈 칩은 조건이 아니라 뺀다. 나머지 칩 키는 그대로 간다. 식 오류·단위 어긋남은 핀과 같은 오류 값이다.
fn workbench_request(job: &SelectorJob, env: &dyn Environment, units: &UnitTable) -> Result<serde_json::Value, Value> {
    let bad = |why: &str| error("bad_workbench", format!("작업대 상태: {why}"));
    let Some(map) = workbench_map(&job.spec.workbench) else { return Err(bad("JSON 객체가 아닙니다")) };
    let mut facets = Vec::new();
    for (i, facet) in map.get("facets").map_or(&[][..], |f| f.as_array().map_or(&[][..], Vec::as_slice)).iter().enumerate() {
        let Some(chip) = facet.as_object() else { return Err(bad("facets 의 칸은 객체여야 합니다")) };
        let mut out = chip.clone();
        let text = out.remove("text");
        let unit = out.remove("unit").and_then(|u| u.as_str().map(str::to_owned)).unwrap_or_default();
        match job.facets.iter().find(|f| f.index == i) {
            Some(f) => {
                let expr = f.expr.as_ref().map_err(|why| error("parse_error", why.clone()))?;
                let value = evaluate(&Source::Fragment(expr.clone()), env, units).value;
                value.ready()?;
                let label = format!("조건 {}", f.key);
                let info = ToolInfo { pins: BTreeMap::from([(label.clone(), unit)]), ..ToolInfo::default() };
                out.insert("value".into(), pin_json(&label, &value, bare_number(expr), &info, units)?);
            }
            None if text.as_ref().is_some_and(|t| t.as_str().is_none_or(|t| t.trim().is_empty())) => continue,
            None => {}
        }
        facets.push(serde_json::Value::Object(out));
    }
    let checks: Vec<&serde_json::Value> = map.get("checks").and_then(serde_json::Value::as_array).into_iter().flatten().filter(|c| c.is_string()).collect();
    Ok(serde_json::json!({ "v": 1, "facets": facets, "checks": checks }))
}

fn evaluate_inner(job: &SelectorJob, env: &dyn Environment, units: &UnitTable, sent: &mut Sent) -> Value {
    if let Some(why) = &job.name_error {
        return error("invalid_name", why.clone());
    }
    let tool_id = job.spec.tool_id.as_str();
    let Some(engine) = env.selector() else {
        return unsupported("셀렉터 엔진이 묶여 있지 않습니다".into());
    };
    let Some(info) = engine.tool(tool_id) else {
        return unsupported(missing_tool_text(engine, tool_id, true));
    };
    let mut input: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    for ((pin, text), expr) in job.spec.inputs.iter().zip(&job.exprs) {
        if text.trim().is_empty() {
            input.insert(pin.clone(), serde_json::Value::Null);
            continue;
        }
        let Some(expr) = expr else {
            return error("parse_error", unreadable(pin, text, &info));
        };
        let value = evaluate(&Source::Fragment(expr.clone()), env, units).value;
        if let Err(e) = value.ready() {
            return pin_error(pin, e, &info);
        }
        match pin_json(pin, &value, bare_number(expr), &info, units) {
            Ok(j) => {
                input.insert(pin.clone(), j);
            }
            Err(e) => return e,
        }
    }
    if let Err(e) = merge_selection(&mut input, &job.spec, info.input_keys.as_ref()) {
        return e;
    }
    let Ok(body) = serde_json::to_string(&input) else {
        return error("selector_failed", "입력을 JSON 으로 만들지 못했습니다");
    };
    // 작업대 상태가 있고 도구에 작업대 절이 있을 때만 `workbench` 키를 더해 보낸다. `body`(3D 도식·후보 그래프가 읽는 입력)에는 넣지 않는다.
    let request = if job.spec.workbench.is_empty() || !engine.has_workbench(tool_id) {
        None
    } else {
        match workbench_request(job, env, units) {
            Ok(r) => Some(r),
            Err(e) => return e,
        }
    };
    let wire = match &request {
        None => body.clone(),
        Some(r) => {
            let mut with = input.clone();
            with.insert("workbench".into(), r.clone());
            match serde_json::to_string(&with) {
                Ok(text) => text,
                Err(_) => return error("selector_failed", "입력을 JSON 으로 만들지 못했습니다"),
            }
        }
    };
    let stale = job.spec.pins.as_ref().is_some_and(|p| {
        p.selector_version != engine.tool_version(tool_id) || p.catalog_sha256 != info.catalog_sha256.clone().unwrap_or_default()
    });
    match engine.calc(tool_id, &wire) {
        // 3D 도식(화면 전용)이 쓸 입력: 엔진에 보낸 도구 단위 입력 JSON 그대로(작업대 요청 제외). 오류·미지원 결과에는 싣지 않는다(도식은 기본 장면).
        Ok(text) => {
            let value = report_value(&text, stale, units);
            if matches!(&value, Value::Record { validity, .. } if *validity != Validity::Unsupported) {
                sent.inputs = Some(body.into());
                sent.workbench = request.map(|r| r.to_string().into());
            }
            value
        }
        Err(why) => error("selector_failed", why),
    }
}
