//! 노드 편집기 내장 노드(number·add·multiply·display·util:unit_convert)의 Rust 평가(W7-2 P5-NF3).
//!
//! 원본(읽기 전용, 이 모듈은 그 코드를 줄 단위로 옮긴 것이다 — 식·계수를 새로 만들지 않는다):
//! OdysseySelector `webapp/py/tools/nodeflow.py`(응답 모양·웹 미지원 처리) · `mdesign/nodeflow/project.py` `from_dict`(프로젝트 검사) ·
//! `mdesign/nodeflow/graph.py`(`add_link`·`topo_order`·`evaluate`) · `mdesign/nodeflow/kinds.py`(내장 5종·변환 표) · `mdesign/core/units.py`(계수).
//! 같은 프로젝트 글을 엔진 보조의 `nodeflow` 도구와 이 함수에 넣으면 응답(JSON 값, 숫자는 비트)이 같다 — 동치 시험이 보장한다.
//!
//! 내장 종류가 아닌 노드(`tool:`·`sel:`·빠진 종류·종류 없음)가 하나라도 있거나 JSON 으로 읽을 수 없는 글은 `None` — 엔진이 맡는다.
//!
//! 웹 평가([`evaluate_project_web`], M8-S4 R0647): 파이썬 엔진 없이 `nodeflow.py` 의 `calc` 전체를 옮긴 것 — 내장 밖 노드(`tool:`·`sel:` 등)는 도구를 부르지 않고 '웹 미지원' 으로 빼고 평가하며,
//! 그 노드에서 (직접이든 건너서든) 값을 받는 노드는 값을 비우고 이유를 적는다. 항상 응답을 내고 `None` 이 없다. 파이썬 쪽 집합(`off`·`tainted`)이 닿는 순서·같음(`True == 1 == 1.0`)·못 해시하는 id 의 `TypeError` 까지 따른다.
//!
//! 문서 노드 `pad:doc`(W8-4 P5-NF4, `.mdproj` v2): 패드 문서(`.odpad`) 하나를 노드로 쓴다. 문서를 읽고 계산하는 것은 호스트(`DocHost`, pad-app)가 하고 —
//! 이 모듈은 파일을 읽지 않는다 — 핀 이름은 호스트가 문서에서 찾아 준다: 출력 핀 = 문서 최상위에서 정의한 스칼라 수량 이름(include `values` 방식과 같은 통로),
//! 입력 핀 = 그 중 `이름 := 식` 한 문장으로 덮어쓸 수 있는 정의. 값은 SI 기본 단위의 수치다. 입력 핀에 연결이 없으면 문서 자신의 값을 쓴다(0.0 으로 덮지 않는다).
//! 원본(셀렉터 `project.py`)에는 없는 종류라 엔진 동치 대상이 아니다 — 호스트 없이 부르는 `evaluate_project` 는 이 종류를 엔진 몫(`None`)으로 넘기고 판은 1 만 읽는다.
use serde_json::{Map, Number, Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

/// 응답의 `app_version` — OdysseySelector `mdesign/__init__.py:3` `__version__`(엔진 판이 바뀌면 동치 시험이 어긋남을 알린다).
const APP_VERSION: &str = "0.1.0";
/// OdysseySelector `mdesign/nodeflow/project.py:27-29` FORMAT·LEGACY_FORMATS, `:30` SUPPORTED_VERSION.
const FORMAT: &str = "odyssey-selector-project";
const LEGACY_FORMAT: &str = "mdesign-project";
const SUPPORTED_VERSION: u64 = 1;
/// 호스트가 있는 읽기(`evaluate_project_docs`)가 받는 판: v2 = `pad:doc` 노드를 더한 판(NF4). 저장은 pad:doc 이 하나라도 있으면 2, 아니면 1 `[AI 제안]`.
const DOC_VERSION: u64 = 2;
/// 문서 노드 종류 이름(`.mdproj` v2).
pub const DOC_KIND: &str = "pad:doc";
/// `nodeflow.py:23` UNSUPPORTED — 웹 미지원 노드에서 값을 받는 노드의 이유.
const UNSUPPORTED: &str = "웹 미지원 노드의 값을 받습니다 — 데스크톱 노드 편집기에서 계산하세요.";
/// 오류 문구의 출처 꼬리: `nodeflow.py:83` `from_dict(kept, source="웹 화면")`.
const SOURCE: &str = "웹 화면";
/// `nodeflow.py:24` NONFINITE.
const NONFINITE: &str = "결과가 유한한 숫자가 아닙니다.";
/// 표준 중력가속도 — OdysseySelector `mdesign/core/units.py:8-9`(CGPM 3차 1901, 9.80665 m/s²).
const G_STD: f64 = 9.80665;
const UNDETERMINED: &str = "undetermined";

/// 변환 하나: 이름·입력 단위·출력 단위·함수·kgf 가 든 변환의 g 지수(+1 곱함, −1 나눔, 0 은 g 와 무관).
struct Conv {
    key: &'static str,
    from: &'static str,
    to: &'static str,
    f: fn(f64) -> f64,
    g_exp: i8,
}

/// OdysseySelector `mdesign/nodeflow/kinds.py:261-298` `_CONVERSIONS`(이름·단위, 같은 순서). 함수는 `mdesign/core/units.py` 의 줄을 그대로 옮겼다.
/// 곱셈·나눗셈 순서(`x * 1000.0 / 60.0` 은 왼쪽부터)도 같게 해 결과가 비트 단위로 같다. 계수의 근거는 units.py 주석(SI 접두어 정의·CGPM 표준 g).
static CONVS: &[Conv] = &[
    Conv { key: "kgf_to_N", from: "kgf", to: "N", f: |x| x * G_STD, g_exp: 1 }, // units.py:12-13
    Conv { key: "N_to_kgf", from: "N", to: "kgf", f: |x| x / G_STD, g_exp: -1 }, // units.py:16-17
    Conv { key: "kN_to_N", from: "kN", to: "N", f: |x| x * 1000.0, g_exp: 0 }, // units.py:54-55 SI 접두어
    Conv { key: "N_to_kN", from: "N", to: "kN", f: |x| x / 1000.0, g_exp: 0 }, // units.py:58-59
    Conv { key: "mm_to_m", from: "mm", to: "m", f: |x| x / 1000.0, g_exp: 0 }, // units.py:28-29
    Conv { key: "m_to_mm", from: "m", to: "mm", f: |x| x * 1000.0, g_exp: 0 }, // units.py:32-33
    Conv { key: "m_to_km", from: "m", to: "km", f: |x| x / 1000.0, g_exp: 0 }, // units.py:20-21
    Conv { key: "km_to_m", from: "km", to: "m", f: |x| x * 1000.0, g_exp: 0 }, // units.py:24-25
    Conv { key: "m_min_to_mm_s", from: "m/min", to: "mm/s", f: |x| x * 1000.0 / 60.0, g_exp: 0 }, // units.py:36-37
    Conv { key: "mm_s_to_m_min", from: "mm/s", to: "m/min", f: |x| x * 60.0 / 1000.0, g_exp: 0 }, // units.py:40-41
    Conv { key: "Nm_to_Nmm", from: "N·m", to: "N·mm", f: |x| x * 1000.0, g_exp: 0 }, // units.py:44-45
    Conv { key: "Nmm_to_Nm", from: "N·mm", to: "N·m", f: |x| x / 1000.0, g_exp: 0 }, // units.py:48-49
    Conv { key: "Nm_to_kNm", from: "N·m", to: "kN·m", f: |x| x / 1000.0, g_exp: 0 }, // units.py:64-65
    Conv { key: "kNm_to_Nm", from: "kN·m", to: "N·m", f: |x| x * 1000.0, g_exp: 0 }, // units.py:68-69
    Conv { key: "g_cm2_to_kg_m2", from: "g·cm²", to: "kg·m²", f: |x| x * 1.0e-7, g_exp: 0 }, // units.py:75-76 (1 g·cm² = 1e-7 kg·m²)
    Conv { key: "kg_m2_to_g_cm2", from: "kg·m²", to: "g·cm²", f: |x| x / 1.0e-7, g_exp: 0 }, // units.py:79-80
    Conv { key: "daN_to_N", from: "daN", to: "N", f: |x| x * 10.0, g_exp: 0 }, // units.py:85-86
    Conv { key: "N_to_daN", from: "N", to: "daN", f: |x| x / 10.0, g_exp: 0 }, // units.py:89-90
    Conv { key: "daN_cm_to_N_m", from: "daN·cm", to: "N·m", f: |x| x * 0.1, g_exp: 0 }, // units.py:94-95
    Conv { key: "N_m_to_daN_cm", from: "N·m", to: "daN·cm", f: |x| x / 0.1, g_exp: 0 }, // units.py:98-99
    Conv { key: "kgf_cm_to_N_m", from: "kgf·cm", to: "N·m", f: |x| x * G_STD * 1.0e-2, g_exp: 1 }, // units.py:136-137
    Conv { key: "N_m_to_kgf_cm", from: "N·m", to: "kgf·cm", f: |x| x / (G_STD * 1.0e-2), g_exp: -1 }, // units.py:140-141
    Conv { key: "kgf_mm2_to_N_mm2", from: "kgf/mm²", to: "N/mm²", f: |x| x * G_STD, g_exp: 1 }, // units.py:146-147
    Conv { key: "N_mm2_to_kgf_mm2", from: "N/mm²", to: "kgf/mm²", f: |x| x / G_STD, g_exp: -1 }, // units.py:150-151
    Conv { key: "W_to_kW", from: "W", to: "kW", f: |x| x / 1.0e3, g_exp: 0 }, // units.py:126-127
    Conv { key: "kW_to_W", from: "kW", to: "W", f: |x| x * 1.0e3, g_exp: 0 }, // units.py:130-131
    Conv { key: "kg_cm2_to_kg_m2", from: "kg·cm²", to: "kg·m²", f: |x| x * 1.0e-4, g_exp: 0 }, // units.py:103-104
    Conv { key: "kg_m2_to_kg_cm2", from: "kg·m²", to: "kg·cm²", f: |x| x / 1.0e-4, g_exp: 0 }, // units.py:107-108
    Conv { key: "mm3_to_cm3", from: "mm³", to: "cm³", f: |x| x / 1.0e3, g_exp: 0 }, // units.py:155-156
    Conv { key: "cm3_to_mm3", from: "cm³", to: "mm³", f: |x| x * 1.0e3, g_exp: 0 }, // units.py:159-160
    Conv { key: "mm_to_cm", from: "mm", to: "cm", f: |x| x / 10.0, g_exp: 0 }, // units.py:117-118
    Conv { key: "cm_to_mm", from: "cm", to: "mm", f: |x| x * 10.0, g_exp: 0 }, // units.py:121-122
    Conv { key: "g_to_kg", from: "g", to: "kg", f: |x| x / 1.0e3, g_exp: 0 }, // units.py:165-166
    Conv { key: "kg_to_g", from: "kg", to: "g", f: |x| x * 1.0e3, g_exp: 0 }, // units.py:169-170
];

fn conv_of(key: &str) -> Option<&'static Conv> {
    CONVS.iter().find(|c| c.key == key)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Add,
    Multiply,
    Display,
    UnitConvert,
    /// 패드 문서(`pad:doc`) — 핀이 문서마다 달라 `Node::ins`·`outs` 가 정한다.
    Doc,
}

impl Kind {
    /// kinds.py:369-400 `_BUILTIN` 의 키.
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "number" => Self::Number,
            "add" => Self::Add,
            "multiply" => Self::Multiply,
            "display" => Self::Display,
            "util:unit_convert" => Self::UnitConvert,
            DOC_KIND => Self::Doc,
            _ => return None,
        })
    }

    /// 입력 핀 이름(화면 순서). kinds.py:372-399.
    fn ins(self) -> &'static [&'static str] {
        match self {
            Self::Number | Self::Doc => &[],
            Self::Add | Self::Multiply => &["a", "b"],
            Self::Display | Self::UnitConvert => &["value"],
        }
    }

    fn outs(self) -> &'static [&'static str] {
        match self {
            Self::Number => &["value"],
            Self::Add | Self::Multiply | Self::UnitConvert => &["result"],
            Self::Display | Self::Doc => &[],
        }
    }

    /// kinds.py:373·388·395 `default_params`.
    fn default_params(self) -> Map<String, Value> {
        let mut m = Map::new();
        match self {
            Self::Number => {
                m.insert("value".into(), json!(0.0));
            }
            Self::UnitConvert => {
                m.insert("conversion".into(), json!("kgf_to_N"));
                m.insert("g".into(), json!("std"));
            }
            Self::Doc => {
                m.insert("path".into(), json!(""));
            }
            _ => {}
        }
        m
    }
}

struct Node {
    id: String,
    kind: Kind,
    params: Map<String, Value>,
    /// `pad:doc` 노드만: 문서 경로·핀·읽기 오류.
    doc: Option<DocNode>,
}

struct DocNode {
    path: String,
    pins: DocPins,
    error: Option<String>,
    /// `pins.ins`·`pins.outs` 의 집합(연결마다 핀이 있는지 볼 때 목록을 훑지 않게) — 핀이 정해진 뒤(`load`) 채운다.
    in_set: HashSet<String>,
    out_set: HashSet<String>,
}

impl Node {
    fn ins(&self) -> Vec<&str> {
        self.doc.as_ref().map_or_else(|| self.kind.ins().to_vec(), |d| d.pins.ins.iter().map(String::as_str).collect())
    }

    fn has_in(&self, pin: &str) -> bool {
        self.doc.as_ref().map_or_else(|| self.kind.ins().contains(&pin), |d| d.in_set.contains(pin))
    }

    fn has_out(&self, pin: &str) -> bool {
        self.doc.as_ref().map_or_else(|| self.kind.outs().contains(&pin), |d| d.out_set.contains(pin))
    }
}

/// 문서 노드의 핀 이름(출력 = 문서가 내놓는 이름, 입력 = 그 중 덮어쓸 수 있는 이름).
/// `base`·`money` 는 화폐 값이 문서를 넘을 때의 검사용이다: 문서 값은 그 문서 기준 화폐의 수량 f64 로 오가므로, 기준 화폐가 다른 두 문서의 화폐 핀을 이으면 값이 다른 화폐로 읽힌다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocPins {
    pub ins: Vec<String>,
    pub outs: Vec<String>,
    /// 문서 환율표의 기준 화폐 이름(환율표가 없으면 None).
    pub base: Option<String>,
    /// 화폐 차원인 핀 이름.
    pub money: Vec<String>,
}

/// 문서를 읽고 계산하는 쪽(pad-app). 경로는 `.mdproj` 파일 폴더 기준 상대 경로 그대로 넘어온다 — 범위 검사·신뢰·순환 검사는 호스트의 일이고, 못 읽으면 한국어 이유를 돌려준다.
pub trait DocHost {
    /// 문서가 내놓는 핀.
    fn pins(&mut self, path: &str) -> Result<DocPins, String>;
    /// 연결된 입력 핀 값(`given`, SI 수치)으로 해당 정의를 덮어쓰고 계산한 출력 핀 값. 값을 못 담는 이름은 빠진다.
    fn run(&mut self, path: &str, given: &[(String, f64)]) -> Result<Vec<(String, f64)>, String>;
}

struct Link {
    from_node: String,
    from_pin: String,
    to_node: String,
}

#[derive(Default)]
struct Graph {
    nodes: Vec<Node>,
    index: HashMap<String, usize>,
    links: Vec<(String, Link)>,
    /// (받는 노드, 입력 핀) → `links` 의 자리. 입력 핀마다 연결은 하나뿐이다(`load` 가 겹침을 거른다).
    by_target: HashMap<(String, String), usize>,
}

/// 평가 결과 한 줄(graph.py:320 `result[node_id]`).
struct Row {
    ins: Vec<(String, Option<f64>)>,
    outs: Vec<(String, f64)>,
    flags: BTreeSet<&'static str>,
    error: Option<String>,
    /// 문서 노드의 핀 목록(화면이 카드를 그린다). 다른 노드는 없다.
    pins: Option<Value>,
}

// ---------------------------------------------------------------- 파이썬 글자 흉내(오류 문구가 엔진과 같아야 한다)

/// 파이썬 `repr(float)`/`str(float)` — 가장 짧은 자릿수, decpt ≤ -4 또는 > 16 이면 지수 꼴(CPython `PyOS_double_to_string` 'r').
fn py_float_str(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf" } else { "inf" }.into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let sci = format!("{:e}", v.abs());
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let n = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let decpt = exp + 1;
    let sign = if v < 0.0 { "-" } else { "" };
    let body = if decpt > 16 || decpt <= -4 {
        let (head, tail) = digits.split_at(1);
        let dot = if tail.is_empty() { String::new() } else { format!(".{tail}") };
        format!("{head}{dot}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else if decpt <= 0 {
        format!("0.{}{digits}", "0".repeat(usize::try_from(-decpt).unwrap_or(0)))
    } else if n <= decpt {
        format!("{digits}{}.0", "0".repeat(usize::try_from(decpt - n).unwrap_or(0)))
    } else {
        let (a, b) = digits.split_at(usize::try_from(decpt).unwrap_or(0));
        format!("{a}.{b}")
    };
    format!("{sign}{body}")
}

/// 파이썬 `repr(str)`(근사: 인쇄 가능 글자는 그대로, 제어 글자는 \x·\u 이스케이프).
fn py_str_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => {
                let n = u32::from(c);
                out.push_str(&if n < 0x100 { format!("\\x{n:02x}") } else { format!("\\u{n:04x}") });
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// JSON 숫자가 파이썬에서 정수로 읽히는가(글자에 `.`·`e`·`E` 가 없다).
fn is_py_int(n: &Number) -> bool {
    !n.to_string().contains(['.', 'e', 'E'])
}

/// 소수 꼴 JSON 숫자의 값 — 글자를 올림 정확하게 읽는다(범위를 넘으면 파이썬 `float("1e400")` 처럼 inf).
fn float_of(n: &Number) -> f64 {
    n.to_string().parse().unwrap_or(f64::NAN)
}

fn py_number_str(n: &Number) -> String {
    if is_py_int(n) { n.to_string() } else { py_float_str(float_of(n)) }
}

/// 파이썬 `repr(값)`(JSON 으로 읽은 값).
fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => py_number_str(n),
        Value::String(s) => py_str_repr(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => {
            format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py_str_repr(k), py_repr(v))).collect::<Vec<_>>().join(", "))
        }
    }
}

/// 파이썬 `str(값)` — 글자는 그대로, 나머지는 repr.
fn py_str(v: &Value) -> String {
    v.as_str().map_or_else(|| py_repr(v), str::to_owned)
}

/// 파이썬 `bool(값)` 의 반대 — `not node_id` 검사(project.py:360).
fn py_falsy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::Number(n)) => number_float(n) == Ok(0.0),
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
        Some(Value::Bool(true)) => false,
    }
}

// ---------------------------------------------------------------- 숫자 읽기(kinds.py:229-236 `_finite`)

/// JSON 숫자 → 파이썬 `float(값)`. 정수는 정확히 둥글리고(`as f64`), 소수 글자는 올림 정확한 읽기(`float_roundtrip`)다.
fn number_float(n: &Number) -> Result<f64, String> {
    if let Some(i) = n.as_i64() {
        return Ok(i as f64);
    }
    if let Some(u) = n.as_u64() {
        return Ok(u as f64);
    }
    let f = float_of(n);
    if is_py_int(n) && !f.is_finite() {
        return Err("OverflowError: int too large to convert to float".into());
    }
    Ok(f)
}

/// 파이썬 `float(str)`: 앞뒤 공백 제거, 숫자 사이 `_` 허용, inf·nan 이름 허용.
fn str_float(s: &str) -> Result<f64, String> {
    let t = s.trim();
    let bytes = t.as_bytes();
    let underscores_ok = bytes.iter().enumerate().all(|(i, b)| {
        *b != b'_' || (i > 0 && bytes.get(i - 1).is_some_and(u8::is_ascii_digit) && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
    });
    let cleaned = t.replace('_', "");
    match cleaned.parse::<f64>() {
        Ok(v) if underscores_ok => Ok(v),
        _ => Err(format!("ValueError: could not convert string to float: {}", py_str_repr(s))),
    }
}

fn finite(v: f64, what: &str) -> Result<f64, String> {
    if v.is_finite() { Ok(v) } else { Err(format!("ValueError: {what} 값이 유한한 숫자가 아닙니다: {}", py_float_str(v))) }
}

/// kinds.py:229-236 `_finite(raw, what)` — 불값·비유한 값을 거부한 float. 오류 글은 `<예외 이름>: <메시지>`(graph.py:315).
fn param_float(raw: &Value, what: &str) -> Result<f64, String> {
    let v = match raw {
        Value::Bool(b) => return Err(format!("ValueError: {what} 값이 숫자가 아닙니다: {}", if *b { "True" } else { "False" })),
        Value::Number(n) => number_float(n)?,
        Value::String(s) => str_float(s)?,
        Value::Null => return Err("TypeError: float() argument must be a string or a real number, not 'NoneType'".into()),
        Value::Array(_) => return Err("TypeError: float() argument must be a string or a real number, not 'list'".into()),
        Value::Object(_) => return Err("TypeError: float() argument must be a string or a real number, not 'dict'".into()),
    };
    finite(v, what)
}

// ---------------------------------------------------------------- 그래프(graph.py)

impl Graph {
    fn node(&self, id: &str) -> Option<&Node> {
        self.index.get(id).and_then(|i| self.nodes.get(*i))
    }

    /// kinds.py:341-346 `_unit_convert_units` — [단위 변환] 핀의 실제 단위(알 수 없는 변환이면 빈 글자).
    fn pin_unit(node: &Node, pin: &str) -> &'static str {
        if node.kind != Kind::UnitConvert {
            return "";
        }
        match node.params.get("conversion").and_then(Value::as_str).and_then(conv_of) {
            Some(c) => if pin == "value" { c.from } else { c.to },
            None => "",
        }
    }

    /// graph.py:206-213 `_link_error` + kinds.py:197-212 `check_link_types`. 내장 핀 타입은 number·quantity 둘뿐이라
    /// 거부는 "quantity → quantity 인데 단위가 다르다" 한 가지다([결과 표시]는 모든 타입을 받는다).
    fn link_error(&self, from: &Node, from_pin: &str, to: &Node, to_pin: &str) -> Option<String> {
        if to.kind == Kind::Display || from.kind != Kind::UnitConvert || to.kind != Kind::UnitConvert {
            return None;
        }
        let (a, b) = (Self::pin_unit(from, from_pin), Self::pin_unit(to, to_pin));
        (a != b).then(|| {
            let shown = |u: &'static str| if u.is_empty() { "?" } else { u };
            format!("단위가 다릅니다: {} -> {}. [단위 변환] 노드를 넣으세요.", shown(a), shown(b))
        })
    }

    /// graph.py:168-192 `add_link` 에서 순환 검사만 뺀 것(연결 id 겹침·같은 입력 핀 둘은 호출 쪽이 먼저 거른다 — project.py:468·480).
    /// 순환 검사(graph.py:215-227 `_reachable`)는 연결마다 하면 연결 수의 제곱 이상이라, `load` 가 연결을 다 넣은 뒤 [`Graph::first_cycle_link`] 로 한 번에 한다 — 같은 연결에서 같은 오류가 나온다.
    fn add_link(&mut self, link_id: &str, from_node: &str, from_pin: &str, to_node: &str, to_pin: &str) -> Result<(), String> {
        // graph.py:197-204 `_check_pin`: 출력 쪽(노드 → 핀)을 먼저, 입력 쪽을 나중에 본다.
        let src = self.node(from_node).ok_or_else(|| format!("없는 노드: {from_node}"))?;
        if !src.has_out(from_pin) {
            return Err(format!("{from_node} 에는 출력 핀 '{from_pin}' 이 없다"));
        }
        let dst = self.node(to_node).ok_or_else(|| format!("없는 노드: {to_node}"))?;
        if !dst.has_in(to_pin) {
            return Err(format!("{to_node} 에는 입력 핀 '{to_pin}' 이 없다"));
        }
        if let Some(why) = self.link_error(src, from_pin, dst, to_pin) {
            return Err(why);
        }
        if from_node == to_node {
            return Err(format!("자기 자신에 연결할 수 없다: {from_node}"));
        }
        self.by_target.insert((to_node.to_owned(), to_pin.to_owned()), self.links.len());
        self.links.push((
            link_id.to_owned(),
            Link { from_node: from_node.into(), from_pin: from_pin.into(), to_node: to_node.into() },
        ));
        Ok(())
    }

    /// 연결 끝점의 노드 자리 쌍(연결 순서 그대로). 넣을 때 노드가 있는지 봤으므로 늘 있다.
    fn edges(&self) -> Vec<(usize, usize)> {
        self.links.iter().filter_map(|(_, l)| Some((*self.index.get(&l.from_node)?, *self.index.get(&l.to_node)?))).collect()
    }

    /// 이 연결들로 순환이 생기는가(칸 알고리즘 — 모든 노드를 비울 수 있으면 순환 없음).
    fn has_cycle(&self, edges: &[(usize, usize)]) -> bool {
        let n = self.nodes.len();
        let mut indeg = vec![0usize; n];
        let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
        for &(from, to) in edges {
            if let (Some(d), Some(o)) = (indeg.get_mut(to), out.get_mut(from)) {
                *d += 1;
                o.push(to);
            }
        }
        let mut stack: Vec<usize> = (0..n).filter(|i| indeg.get(*i) == Some(&0)).collect();
        let mut cleared = 0usize;
        while let Some(cur) = stack.pop() {
            cleared += 1;
            for &t in out.get(cur).into_iter().flatten() {
                if let Some(d) = indeg.get_mut(t) {
                    *d -= 1;
                    if *d == 0 {
                        stack.push(t);
                    }
                }
            }
        }
        cleared < n
    }

    /// 연결을 순서대로 하나씩 넣었을 때 처음으로 순환을 만드는 연결의 자리(`links` 기준). 앞쪽 연결들만으로 순환이 생기는 가장 짧은 앞부분을 이분 탐색으로 찾는다 — 연결 수 L 에 O(L log L).
    fn first_cycle_link(&self) -> Option<usize> {
        let edges = self.edges();
        if !self.has_cycle(&edges) {
            return None;
        }
        // 불변: edges[..lo] 는 순환 없음, edges[..hi] 는 순환 있음 → 답은 hi - 1.
        let (mut lo, mut hi) = (0usize, edges.len());
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.has_cycle(edges.get(..mid).unwrap_or(&edges)) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Some(hi - 1)
    }

    fn incoming(&self, node: &str, pin: &str) -> Option<(&str, &str)> {
        let (_, l) = self.links.get(*self.by_target.get(&(node.to_owned(), pin.to_owned()))?)?;
        Some((l.from_node.as_str(), l.from_pin.as_str()))
    }

    /// 문서 노드끼리 이은 화폐 핀의 기준 화폐가 다르면 그 이유(값은 f64 로만 넘어가 받는 문서의 기준 화폐로 다시 읽히므로 잇지 못한다). 환산 대신 막는다 `[AI 제안 2026-11-20]`.
    fn currency_clash(&self, from: &str, from_pin: &str, to: &Node, to_pin: &str) -> Option<String> {
        let src = self.index.get(from).and_then(|i| self.nodes.get(*i)).and_then(|n| n.doc.as_ref())?;
        let dst = to.doc.as_ref()?;
        if !src.pins.money.iter().any(|p| p == from_pin) || !dst.pins.money.iter().any(|p| p == to_pin) || src.pins.base == dst.pins.base {
            return None;
        }
        let name = |b: &Option<String>| b.clone().unwrap_or_else(|| "환율표 없음".into());
        Some(format!("화폐 값 '{from_pin}'(기준 화폐 {})을 '{to_pin}'(기준 화폐 {})에 이을 수 없습니다 — 값이 기준 화폐가 다르면 다른 화폐로 읽힙니다. 두 문서의 기준 화폐를 맞추세요", name(&src.pins.base), name(&dst.pins.base)))
    }

    /// graph.py:237-259 `topo_order` — 칸 알고리즘, 같은 큐 순서(응답의 노드 순서가 같다). 연결 추가가 순환을 막으므로 늘 끝까지 간다.
    fn topo_order(&self) -> Vec<usize> {
        let mut indeg = vec![0usize; self.nodes.len()];
        for (_, l) in &self.links {
            if let Some(i) = self.index.get(&l.to_node).and_then(|i| indeg.get_mut(*i)) {
                *i += 1;
            }
        }
        // 노드마다 나가는 연결의 도착 노드(연결 순서 그대로 — 큐 순서가 같아야 응답의 노드 순서가 같다).
        let mut out: Vec<Vec<usize>> = vec![Vec::new(); self.nodes.len()];
        for (_, l) in &self.links {
            if let (Some(f), Some(t)) = (self.index.get(&l.from_node).and_then(|i| out.get_mut(*i)), self.index.get(&l.to_node)) {
                f.push(*t);
            }
        }
        let mut queue: std::collections::VecDeque<usize> = (0..self.nodes.len()).filter(|i| indeg.get(*i) == Some(&0)).collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(n) = queue.pop_front() {
            order.push(n);
            for &t in out.get(n).into_iter().flatten() {
                if let Some(d) = indeg.get_mut(t) {
                    *d -= 1;
                    if *d == 0 {
                        queue.push_back(t);
                    }
                }
            }
        }
        order
    }

    /// graph.py:261-321 `evaluate`(내장 노드: 선정기 상태·status 핀·참고값 없음 — 깃발은 `undetermined` 뿐).
    fn evaluate(&self, mut host: Option<&mut (dyn DocHost + '_)>) -> Vec<(usize, Row)> {
        let mut done: Vec<(usize, Row)> = Vec::new();
        let mut at: HashMap<usize, usize> = HashMap::new();
        for ni in self.topo_order() {
            let Some(node) = self.nodes.get(ni) else { continue };
            let mut flags: BTreeSet<&'static str> = BTreeSet::new();
            let mut ins: Vec<(String, Option<f64>)> = Vec::new();
            let mut missing: Vec<&str> = Vec::new();
            let mut clash: Option<String> = None;
            for pin in node.ins() {
                let Some((src, src_pin)) = self.incoming(&node.id, pin) else {
                    // 연결 없는 입력 핀의 기본값(default_inputs/PinSpec.default = 0.0). 문서 노드는 값을 안 준다 — 문서 자신의 정의를 그대로 쓴다.
                    ins.push((pin.to_owned(), (node.kind != Kind::Doc).then_some(0.0)));
                    continue;
                };
                let src_row = self.index.get(src).and_then(|i| at.get(i)).and_then(|k| done.get(*k)).map(|(_, r)| r);
                if let Some(r) = src_row {
                    flags.extend(r.flags.iter().copied());
                }
                clash = clash.or_else(|| self.currency_clash(src, src_pin, node, pin));
                let value = src_row.and_then(|r| r.outs.iter().find(|(p, _)| p == src_pin).map(|(_, v)| *v));
                if value.is_none() {
                    missing.push(pin);
                }
                ins.push((pin.to_owned(), value));
            }
            let (outs, error) = if missing.is_empty() {
                let computed = match node.kind {
                    Kind::Doc if clash.is_some() => Err(clash.unwrap_or_default()),
                    Kind::Doc => run_doc(node, &ins, host.as_deref_mut()),
                    _ => compute(node, &ins).map(|o| o.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()),
                };
                match computed {
                    Ok(o) => (o, None),
                    Err(e) => (Vec::new(), Some(e)),
                }
            } else {
                (Vec::new(), Some(format!("입력 값이 없습니다: {}", missing.join(", "))))
            };
            if error.is_some() {
                flags.insert(UNDETERMINED);
            }
            let pins = node.doc.as_ref().map(|d| json!({ "in": d.pins.ins, "out": d.pins.outs }));
            at.insert(ni, done.len());
            done.push((ni, Row { ins, outs, flags, error, pins }));
        }
        done
    }
}

/// 문서 노드 계산: 연결된 입력 핀 값만 호스트에 준다(없는 연결은 문서 자신의 값). 문서를 못 읽었으면 그 이유가 이 노드의 오류다.
fn run_doc(node: &Node, ins: &[(String, Option<f64>)], host: Option<&mut (dyn DocHost + '_)>) -> Result<Vec<(String, f64)>, String> {
    let doc = node.doc.as_ref().ok_or("문서 노드 정보가 없습니다")?;
    if let Some(why) = &doc.error {
        return Err(why.clone());
    }
    let host = host.ok_or("문서 노드를 계산할 수 없습니다")?;
    let mut given = Vec::new();
    for (pin, v) in ins {
        if let Some(v) = *v {
            if !v.is_finite() {
                return Err(format!("입력 '{pin}' 값이 유한한 숫자가 아닙니다: {}", py_float_str(v)));
            }
            given.push((pin.clone(), v));
        }
    }
    host.run(&doc.path, &given)
}

/// 입력 핀 값(검사를 지난 뒤라 늘 있다).
fn pin_value(ins: &[(String, Option<f64>)], name: &str) -> f64 {
    ins.iter().find(|(p, _)| p == name).and_then(|(_, v)| *v).unwrap_or(0.0)
}

/// kinds.py:239-256 `_number`·`_add`·`_multiply`·`_display` 와 :349-366 `_unit_convert`. 오류는 `<예외 이름>: <메시지>`.
fn compute(node: &Node, ins: &[(String, Option<f64>)]) -> Result<Vec<(&'static str, f64)>, String> {
    let get = |k: &str, d: &'static str| node.params.get(k).cloned().unwrap_or_else(|| json!(d));
    match node.kind {
        Kind::Number => Ok(vec![("value", param_float(node.params.get("value").unwrap_or(&Value::Null), "숫자 입력")?)]),
        Kind::Add => Ok(vec![("result", pin_value(ins, "a") + pin_value(ins, "b"))]),
        Kind::Multiply => Ok(vec![("result", pin_value(ins, "a") * pin_value(ins, "b"))]),
        Kind::Display => Ok(Vec::new()),
        Kind::Doc => Err("문서 노드는 문서 호스트가 계산합니다".into()),
        Kind::UnitConvert => {
            let key = get("conversion", "kgf_to_N");
            let Some(conv) = key.as_str().and_then(conv_of) else {
                return Err(format!("ValueError: 알 수 없는 변환 종류: {}", py_str(&key)));
            };
            let x = finite(pin_value(ins, "value"), "단위 변환 입력")?;
            if conv.g_exp != 0 {
                let g_key = get("g", "std");
                // kinds.py:304 `_G_CHOICES` — std = units.G_N_M_S2, round = 끝자리를 줄인 값 980 cm/s² = 9.8 m/s².
                let g = match g_key.as_str() {
                    Some("std") => G_STD,
                    Some("round") => 980.0 / 100.0,
                    _ => return Err(format!("ValueError: 알 수 없는 중력가속도 선택: {}", py_str(&g_key))),
                };
                if g != G_STD {
                    return Ok(vec![(
                        "result",
                        match conv.key {
                            "kgf_to_N" => x * g,
                            "N_to_kgf" => x / g,
                            _ => {
                                let ratio = g / G_STD;
                                if conv.g_exp > 0 { (conv.f)(x) * ratio } else { (conv.f)(x) / ratio }
                            }
                        },
                    )]);
                }
            }
            Ok(vec![("result", (conv.f)(x))])
        }
    }
}

// ---------------------------------------------------------------- 프로젝트 읽기(project.py `from_dict`)

/// project.py:157-165 `_has_nonfinite`: 값 안에 NaN·무한대 float 이 있나(JSON 글자 `1e400` 은 파이썬이 inf 로 읽는다).
fn has_nonfinite(v: &Value) -> bool {
    match v {
        Value::Number(n) => !is_py_int(n) && !float_of(n).is_finite(),
        Value::Array(a) => a.iter().any(has_nonfinite),
        Value::Object(o) => o.values().any(has_nonfinite),
        _ => false,
    }
}

fn sorted_join(mut keys: Vec<String>) -> String {
    keys.sort();
    keys.join(", ")
}

/// project.py:314-536 `from_dict`(내장 노드 부분) — 오류는 `ProjectError` 글, 성공하면 (그래프, 알림).
/// 문서 호스트가 있으면 판 2(`pad:doc`)까지 받고 문서 노드의 핀을 호스트에서 얻는다(문서를 못 읽으면 그 노드만 오류 — 연결에 적힌 핀을 그대로 둔다).
fn load(root: &Map<String, Value>, nodes: &[Value], links: &[Value], mut host: Option<&mut (dyn DocHost + '_)>) -> Result<(Graph, Vec<String>), String> {
    let supported = if host.is_some() { DOC_VERSION } else { SUPPORTED_VERSION };
    let mut warnings: Vec<String> = Vec::new();
    // 3단계(325-342): format · format_version.
    match root.get("format").and_then(Value::as_str) {
        Some(FORMAT | LEGACY_FORMAT) => {}
        _ => return Err(format!("Odyssey Selector 프로젝트 파일이 아닙니다: {SOURCE}")),
    }
    let bad_version = || format!("format_version 이 올바르지 않습니다: {SOURCE}");
    let Some(Value::Number(vn)) = root.get("format_version") else { return Err(bad_version()) };
    if let Some(v) = vn.as_u64() {
        if v > supported {
            return Err(format!("이 파일은 더 새 판({v})의 Odyssey Selector 로 저장되었습니다. 앱을 업데이트하세요: {SOURCE}"));
        }
        if v < SUPPORTED_VERSION {
            return Err(format!("이 파일(판 {v})을 지금 판({supported})으로 옮길 방법이 없습니다: {SOURCE}"));
        }
    } else if let Some(v) = vn.as_i64() {
        return Err(format!("이 파일(판 {v})을 지금 판({supported})으로 옮길 방법이 없습니다: {SOURCE}"));
    } else {
        return Err(bad_version());
    }
    // 346-353.
    if !nodes.iter().all(Value::is_object) {
        return Err(format!("graph.nodes 는 객체들의 목록이어야 합니다: {SOURCE}"));
    }
    if !links.iter().all(Value::is_object) {
        return Err(format!("graph.links 는 객체들의 목록이어야 합니다: {SOURCE}"));
    }
    let mut graph = Graph::default();
    // 4단계: 노드 만들기(358-431).
    for entry in nodes.iter().filter_map(Value::as_object) {
        let id_v = entry.get("id");
        if py_falsy(id_v) {
            return Err(format!("노드 id 가 비어 있습니다: {SOURCE}"));
        }
        let Some(Value::String(id)) = id_v else {
            return Err(format!("노드 id 는 문자열이어야 합니다: {}: {SOURCE}", id_v.map_or_else(|| "None".into(), py_repr)));
        };
        let Some(kind) = entry.get("kind").and_then(Value::as_str).and_then(Kind::parse) else {
            return Err(format!("알 수 없는 노드 종류 '{}' (노드 {id}) — 이 판에서는 열 수 없습니다: {SOURCE}", entry.get("kind").map_or_else(|| "None".into(), py_str)));
        };
        if graph.index.contains_key(id) {
            return Err(format!("노드 id 가 겹칩니다: {id}: {SOURCE}"));
        }
        let file_params = match entry.get("params") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(p)) => p.clone(),
            Some(_) => return Err(format!("노드 {id} 의 params 는 객체여야 합니다: {SOURCE}")),
        };
        if let Some((k, _)) = file_params.iter().find(|(_, v)| v.is_array() || v.is_object()) {
            return Err(format!("노드 {id} 의 파라미터 '{k}' 는 숫자·문자열·불·null 이어야 합니다(이 판은 중첩 값을 읽지 않습니다): {SOURCE}"));
        }
        let mut params = kind.default_params();
        let unknown_params: Vec<String> = file_params.keys().filter(|k| !params.contains_key(*k)).cloned().collect();
        if !unknown_params.is_empty() {
            warnings.push(format!("노드 {id} 의 모르는 파라미터 키: {}", sorted_join(unknown_params)));
        }
        let unknown_keys: Vec<String> = entry.keys().filter(|k| !["id", "kind", "params"].contains(&k.as_str())).cloned().collect();
        if !unknown_keys.is_empty() {
            warnings.push(format!("노드 {id} 의 모르는 항목: {}", sorted_join(unknown_keys)));
        }
        if has_nonfinite(&Value::Object(entry.clone())) {
            warnings.push(format!("노드 {id} 에 유한하지 않은 숫자(NaN·무한대)가 있습니다 — 고쳐야 저장할 수 있습니다"));
        }
        params.extend(file_params); // graph.params.update(params)
        let doc = (kind == Kind::Doc).then(|| {
            let path = params.get("path").and_then(Value::as_str).unwrap_or("").to_owned();
            let read = match (path.is_empty(), host.as_deref_mut()) {
                (true, _) => Err("문서 경로가 없습니다".to_owned()),
                (false, Some(h)) => h.pins(&path),
                (false, None) => Err("문서 노드를 읽을 수 없습니다".to_owned()),
            };
            let (pins, error) = match read {
                Ok(p) => (p, None),
                Err(e) => (DocPins::default(), Some(e)),
            };
            DocNode { path, pins, error, in_set: HashSet::new(), out_set: HashSet::new() }
        });
        graph.index.insert(id.clone(), graph.nodes.len());
        graph.nodes.push(Node { id: id.clone(), kind, params, doc });
    }
    // 못 읽은 문서 노드는 핀을 모르므로 연결에 적힌 핀을 그대로 받는다(연결 검사가 '없는 핀' 으로 프로젝트 전체를 거절하지 않게). 연결을 한 번만 훑는다.
    let failed: HashSet<usize> = graph.nodes.iter().enumerate().filter(|(_, n)| n.doc.as_ref().is_some_and(|d| d.error.is_some())).map(|(i, _)| i).collect();
    if !failed.is_empty() {
        let mut taken: HashSet<(usize, bool, &str)> = HashSet::new();
        for entry in links.iter().filter_map(Value::as_object) {
            let text = |k: &str| entry.get(k).and_then(Value::as_str);
            for (own, pin, is_out) in [("from_node", "from_pin", true), ("to_node", "to_pin", false)] {
                let (Some(n), Some(p)) = (text(own), text(pin)) else { continue };
                let Some(&i) = graph.index.get(n).filter(|i| failed.contains(i)) else { continue };
                if !taken.insert((i, is_out, p)) {
                    continue;
                }
                if let Some(doc) = graph.nodes.get_mut(i).and_then(|node| node.doc.as_mut()) {
                    // 못 읽은 문서의 핀 목록은 비어 있으므로 `taken` 이 겹침을 이미 거른다.
                    (if is_out { &mut doc.pins.outs } else { &mut doc.pins.ins }).push(p.to_owned());
                }
            }
        }
    }
    for doc in graph.nodes.iter_mut().filter_map(|n| n.doc.as_mut()) {
        doc.in_set = doc.pins.ins.iter().cloned().collect();
        doc.out_set = doc.pins.outs.iter().cloned().collect();
    }
    // 5단계: 연결 만들기(462-492). 오류는 연결 순서대로 처음 걸리는 것이 이긴다 — 순환 검사는 맨 뒤에 한 번에 하되(`Graph::add_link` 설명), 그 앞에 넣은 연결들에서 순환이 나오면 그쪽이 먼저다.
    let mut seen_targets: HashSet<(String, String)> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut failure: Option<String> = None;
    for entry in links.iter().filter_map(Value::as_object) {
        let id_v = entry.get("id");
        if py_falsy(id_v) {
            failure = Some(format!("연결 id 가 비어 있습니다: {SOURCE}"));
            break;
        }
        let Some(Value::String(link_id)) = id_v else {
            failure = Some(format!("연결 id 는 문자열이어야 합니다: {}: {SOURCE}", id_v.map_or_else(|| "None".into(), py_repr)));
            break;
        };
        if !seen_ids.insert(link_id.clone()) {
            failure = Some(format!("연결 id 가 겹칩니다: {link_id}: {SOURCE}"));
            break;
        }
        let text = |k: &str| entry.get(k).and_then(Value::as_str);
        let (Some(from_node), Some(from_pin), Some(to_node), Some(to_pin)) = (text("from_node"), text("from_pin"), text("to_node"), text("to_pin")) else {
            failure = Some(format!("연결 {link_id} 의 from_node·from_pin·to_node·to_pin 은 문자열이어야 합니다: {SOURCE}"));
            break;
        };
        if !seen_targets.insert((to_node.to_owned(), to_pin.to_owned())) {
            failure = Some(format!("같은 입력 핀에 연결이 둘입니다: {to_node}.{to_pin} — 연결 {link_id}: {SOURCE}"));
            break;
        }
        if let Err(e) = graph.add_link(link_id, from_node, from_pin, to_node, to_pin) {
            failure = Some(format!("{e} — 연결 {link_id}: {SOURCE}"));
            break;
        }
    }
    if let Some((id, l)) = graph.first_cycle_link().and_then(|j| graph.links.get(j)) {
        return Err(format!("{} -> {} 연결은 순환을 만든다 — 연결 {id}: {SOURCE}", l.from_node, l.to_node));
    }
    if let Some(e) = failure {
        return Err(e);
    }
    // 6단계: view 는 경고만(495-523).
    let mut view = Map::new();
    match root.get("view") {
        None | Some(Value::Null) => {}
        Some(Value::Object(v)) => view = v.clone(),
        Some(_) => warnings.push("view 형식이 올바르지 않아 무시".into()),
    }
    let empty = Map::new();
    let view_nodes = match view.get("nodes") {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(o)) => o,
        Some(_) => {
            warnings.push("view.nodes 형식이 올바르지 않아 위치를 무시".into());
            &empty
        }
    };
    for (node_id, info) in view_nodes {
        if graph.node(node_id).is_none() {
            warnings.push(format!("노드 {node_id} 의 위치는 노드가 없어 무시"));
            continue;
        }
        let pos_ok = info.get("pos").and_then(Value::as_array).is_some_and(|p| {
            p.len() == 2 && p.iter().all(|v| matches!(v, Value::Number(n) if number_float(n).is_ok_and(f64::is_finite)))
        });
        if !pos_ok {
            warnings.push(format!("노드 {node_id} 의 위치 값이 올바르지 않아 무시"));
        }
    }
    // 모르는 최상위·view 키(525-532): 선정기 노드가 없으니 catalog 도 모르는 키다.
    let mut unknown: Vec<String> = root.keys().filter(|k| !["format", "format_version", "app_version", "saved_at", "graph", "view"].contains(&k.as_str())).cloned().collect();
    unknown.sort();
    let mut unknown_view: Vec<String> = view.keys().filter(|k| *k != "nodes").map(|k| format!("view.{k}")).collect();
    unknown_view.sort();
    unknown.extend(unknown_view);
    if !unknown.is_empty() {
        warnings.push(format!("이 판이 모르는 항목 {}개는 저장하면 사라집니다: {}", unknown.len(), unknown.join(", ")));
    }
    Ok((graph, warnings))
}

// ---------------------------------------------------------------- 응답

/// tools/__init__.py:41-43 `error_result`.
fn error_reply(code: &str, message: &str) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message }, "tool": "nodeflow" })
}

fn floats<'a>(pairs: impl Iterator<Item = (&'a str, Option<f64>)>) -> Map<String, Value> {
    pairs.map(|(k, v)| (k.to_owned(), v.map_or(Value::Null, Value::from))).collect()
}

/// nodeflow.py:97-98 — 웹 미지원 노드에서 값을 받는 줄: 값을 비우고 깃발에 `undetermined` 를 더하고 이유를 적는다(문서 노드의 핀 목록은 카드를 그리려고 남긴다).
fn tainted_row(r: &Row) -> Value {
    let flags: BTreeSet<&str> = r.flags.iter().copied().chain([UNDETERMINED]).collect();
    let mut row = json!({ "in": {}, "out": {}, "flags": flags, "error": UNSUPPORTED });
    if let Some(pins) = &r.pins {
        row["pins"] = pins.clone();
    }
    row
}

/// nodeflow.py:96-103 — 줄마다 `{in, out, flags, error}`, 값에 비유한 수가 있으면 비우고 NONFINITE.
fn reply_row(r: &Row) -> Value {
    let bad = r.ins.iter().filter_map(|(_, v)| *v).chain(r.outs.iter().map(|(_, v)| *v)).any(|v| !v.is_finite());
    let mut row = if bad {
        let flags: BTreeSet<&str> = r.flags.iter().copied().chain([UNDETERMINED]).collect();
        json!({ "in": {}, "out": {}, "flags": flags, "error": NONFINITE })
    } else {
        json!({
            "in": floats(r.ins.iter().map(|(k, v)| (k.as_str(), *v))),
            "out": floats(r.outs.iter().map(|(k, v)| (k.as_str(), Some(*v)))),
            "flags": r.flags,
            "error": r.error,
        })
    };
    if let Some(pins) = &r.pins {
        row["pins"] = pins.clone();
    }
    row
}

/// `nodeflow.py:66-105 calc` 의 Rust 판. 프로젝트 글 → 엔진 응답과 같은 JSON 값. 내장 종류 밖 노드·JSON 으로 못 읽는 글은 `None`(엔진 몫).
#[must_use]
pub fn evaluate_project(text: &str) -> Option<Value> {
    evaluate_with(text, None, false)
}

/// [`evaluate_project`] + 문서 노드(`pad:doc`, 판 2): 문서는 `host` 가 읽고 계산한다. 응답은 같은 모양에 문서 노드 줄마다 `pins {in, out}` 이 더해진다.
/// 문서 노드와 엔진 몫 노드(선정기 등)가 한 프로젝트에 같이 있으면 둘 다 계산할 곳이 없어 `unsupported` 오류 응답이다.
#[must_use]
pub fn evaluate_project_docs(text: &str, host: &mut dyn DocHost) -> Option<Value> {
    evaluate_with(text, Some(host), false)
}

/// 웹 평가(M8-S4): `nodeflow.py calc` 의 전부 — 내장 밖 노드를 '웹 미지원' 으로 빼고 평가하고 하류를 비운다. 엔진 없이 항상 응답을 낸다(JSON 으로 못 읽는 글도 `invalid_project`).
/// 알려진 차이: 파이썬 `json.loads` 가 받는 `NaN`·`Infinity` 글자와 128 겹을 넘는 중첩은 여기서 `invalid_project` 다(serde_json).
#[must_use]
pub fn evaluate_project_web(text: &str) -> Value {
    evaluate_with(text, None, true).unwrap_or_else(|| error_reply("internal", "웹 평가가 응답을 내지 못했습니다"))
}

/// [`evaluate_project_web`] + 문서 노드(`pad:doc`, 판 2). 선정기 노드와 문서 노드가 한 프로젝트에 있으면 문서는 `host` 가 계산하고 선정기 노드는 '웹 미지원' 이다.
#[must_use]
pub fn evaluate_project_web_docs(text: &str, host: &mut dyn DocHost) -> Value {
    evaluate_with(text, Some(host), true).unwrap_or_else(|| error_reply("internal", "웹 평가가 응답을 내지 못했습니다"))
}

/// 파이썬 집합·딕셔너리 키로서의 JSON 값 — `True == 1 == 1.0`, `-0.0 == 0` 이 같은 키이고 목록·객체는 못 해시한다(`Err` 는 파이썬 타입 이름).
#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    None,
    Int(i128),
    Float(u64),
    Str(String),
}

impl Key {
    fn of(v: Option<&Value>) -> Result<Self, &'static str> {
        Ok(match v {
            None | Some(Value::Null) => Self::None,
            Some(Value::Bool(b)) => Self::Int(i128::from(*b)),
            Some(Value::Number(n)) => match (n.as_i64(), n.as_u64()) {
                (Some(i), _) => Self::Int(i128::from(i)),
                (_, Some(u)) => Self::Int(i128::from(u)),
                _ => {
                    let f = float_of(n);
                    // 정수 값인 실수는 같은 값의 정수와 같은 키(`1.0 == 1`). 범위 밖 큰 정수·소수는 비트로 가른다.
                    if f.fract() == 0.0 && f.abs() < 1e38 { Self::Int(f as i128) } else { Self::Float(f.to_bits()) }
                }
            },
            Some(Value::String(s)) => Self::Str(s.clone()),
            Some(Value::Array(_)) => return Err("list"),
            Some(Value::Object(_)) => return Err("dict"),
        })
    }
}

/// 못 해시하는 값이 집합 원소·검사 대상이 되었을 때 다리가 만드는 `internal` 오류(문구는 CPython 3.14).
fn unhashable_reply(t: &str) -> Value {
    error_reply("internal", &format!("계산 중 예기치 않은 오류: TypeError: cannot use '{t}' as a set element (unhashable type: '{t}')"))
}

/// `nodeflow.py:77-105 calc` — 웹 지원 종류(내장 5종, 호스트가 있으면 `pad:doc` 까지)가 아닌 노드를 빼고 평가한 뒤 그 하류를 비운다.
fn evaluate_web(root: &Map<String, Value>, nodes: &[Value], links: &[Value], mut host: Option<&mut (dyn DocHost + '_)>) -> Value {
    let has_host = host.is_some();
    let web_kind = |n: &Map<String, Value>| n.get("kind").and_then(Value::as_str).and_then(Kind::parse).is_some_and(|k| k != Kind::Doc || has_host);
    // off = {n.get("id") for n in nodes if isinstance(n, dict) and kind not in WEB_KINDS} — 집합을 만들 때 id 를 해시한다.
    let (mut off_keys, mut off_ids): (HashSet<Key>, Vec<Value>) = (HashSet::new(), Vec::new());
    for n in nodes.iter().filter_map(Value::as_object).filter(|n| !web_kind(n)) {
        match Key::of(n.get("id")) {
            Err(t) => return unhashable_reply(t),
            Ok(k) => {
                if off_keys.insert(k) {
                    off_ids.push(n.get("id").cloned().unwrap_or(Value::Null));
                }
            }
        }
    }
    // kept 의 nodes: 사전이 아닌 항목은 남기고(from_dict 가 거절한다), 사전이면 id 가 off 에 없을 때만 — 모든 사전 노드의 id 를 해시한다.
    let mut kept_nodes: Vec<Value> = Vec::new();
    for n in nodes {
        let keep = match n.as_object() {
            None => true,
            Some(o) => match Key::of(o.get("id")) {
                Err(t) => return unhashable_reply(t),
                Ok(k) => !off_keys.contains(&k),
            },
        };
        if keep {
            kept_nodes.push(n.clone());
        }
    }
    // 연결: `from_node not in off and to_node not in off`(앞이 거짓이면 뒤는 해시하지 않는다).
    let mut kept_links: Vec<Value> = Vec::new();
    for e in links {
        let keep = match e.as_object() {
            None => true,
            Some(o) => match Key::of(o.get("from_node")) {
                Err(t) => return unhashable_reply(t),
                Ok(from) if off_keys.contains(&from) => false,
                Ok(_) => match Key::of(o.get("to_node")) {
                    Err(t) => return unhashable_reply(t),
                    Ok(to) => !off_keys.contains(&to),
                },
            },
        };
        if keep {
            kept_links.push(e.clone());
        }
    }
    let (graph, warnings) = match load(root, &kept_nodes, &kept_links, host.as_deref_mut()) {
        Ok(ok) => ok,
        Err(e) => return error_reply("invalid_project", &e),
    };
    let rows = graph.evaluate(host);
    // 미지원 노드에서 (직접이든 건너서든) 값을 받는 노드 — 원래 연결 전체로 닫힐 때까지.
    // 옛 판은 연결 전체를 변화가 없을 때까지 되풀이해 훑었다(사슬 길이 × 연결 수). 지금은 도착 노드 목록을 한 번 만들고 너비 우선으로 닫는다 — 닫힌 집합은 같다.
    // 해시 못 하는 `to` 는 `from` 이 off 인 연결에서만 나올 수 있다(그 밖의 연결은 위 kept_links 단계에서 `to` 까지 이미 해시했다) — 첫 연결 순서의 것이 오류다.
    let mut next: HashMap<Key, Vec<Key>> = HashMap::new();
    for o in links.iter().filter_map(Value::as_object) {
        let Ok(from) = Key::of(o.get("from_node")) else { continue };
        match Key::of(o.get("to_node")) {
            Err(t) => {
                if off_keys.contains(&from) {
                    return unhashable_reply(t);
                }
            }
            Ok(to) => next.entry(from).or_default().push(to),
        }
    }
    let mut tainted: HashSet<Key> = HashSet::new();
    let mut queue: Vec<&Key> = off_keys.iter().collect();
    while let Some(from) = queue.pop() {
        for to in next.get(from).into_iter().flatten() {
            if !off_keys.contains(to) && tainted.insert(to.clone()) {
                queue.push(to);
            }
        }
    }
    let out: Map<String, Value> = rows
        .iter()
        .filter_map(|(ni, r)| graph.nodes.get(*ni).map(|n| (n.id.clone(), if tainted.contains(&Key::Str(n.id.clone())) { tainted_row(r) } else { reply_row(r) })))
        .collect();
    off_ids.sort_by_key(py_str); // sorted(off, key=str)
    json!({ "ok": true, "tool": "nodeflow", "nodes": out, "unsupported": off_ids, "warnings": warnings, "app_version": APP_VERSION })
}

fn evaluate_with(text: &str, mut host: Option<&mut (dyn DocHost + '_)>, web: bool) -> Option<Value> {
    let Ok(data) = serde_json::from_str::<Value>(text) else {
        return web.then(|| error_reply("invalid_project", "프로젝트 내용을 JSON 으로 읽을 수 없습니다."));
    };
    let not_lists = || error_reply("invalid_project", "graph.nodes·graph.links 가 목록이 아닙니다.");
    let Some(g) = data.get("graph").and_then(Value::as_object) else { return Some(not_lists()) };
    let list = |key: &str| match g.get(key) {
        None => Some(&[][..]),
        Some(Value::Array(a)) => Some(a.as_slice()),
        Some(_) => None,
    };
    let (Some(nodes), Some(links)) = (list("nodes"), list("links")) else { return Some(not_lists()) };
    if web {
        return Some(evaluate_web(data.as_object()?, nodes, links, host));
    }
    // 내장 종류가 아닌 노드가 있으면 엔진 몫(nodeflow.py:78 `off`). 문서 노드는 호스트가 있어야 이쪽 몫이다.
    let kinds: Vec<Option<Kind>> = nodes.iter().filter_map(Value::as_object).map(|n| n.get("kind").and_then(Value::as_str).and_then(Kind::parse)).collect();
    let has_doc = kinds.contains(&Some(Kind::Doc));
    if kinds.contains(&None) {
        return (has_doc && host.is_some()).then(|| error_reply("unsupported", "문서 노드(pad:doc)와 선정기 같은 엔진 노드는 한 프로젝트에서 같이 계산할 수 없습니다"));
    }
    if has_doc && host.is_none() {
        return None;
    }
    // nodeflow.py:79-81: `집합 in` 검사가 목록·객체 id 에서 TypeError — 다리가 internal 로 바꾼다(문구는 CPython 3.14 의 것, 엔진 런타임과 같다).
    let unhashable = |v: Option<&Value>| match v {
        Some(Value::Array(_)) => Some("list"),
        Some(Value::Object(_)) => Some("dict"),
        _ => None,
    };
    let hashing = nodes.iter().filter_map(Value::as_object).find_map(|n| unhashable(n.get("id"))).or_else(|| {
        links.iter().filter_map(Value::as_object).find_map(|e| unhashable(e.get("from_node")).or_else(|| unhashable(e.get("to_node"))))
    });
    if let Some(t) = hashing {
        return Some(error_reply("internal", &format!("계산 중 예기치 않은 오류: TypeError: cannot use '{t}' as a set element (unhashable type: '{t}')")));
    }
    let Some(root) = data.as_object() else { return Some(not_lists()) };
    let (graph, warnings) = match load(root, nodes, links, host.as_deref_mut()) {
        Ok(ok) => ok,
        Err(e) => return Some(error_reply("invalid_project", &e)),
    };
    let rows = graph.evaluate(host);
    let out: Map<String, Value> = rows.iter().filter_map(|(ni, r)| graph.nodes.get(*ni).map(|n| (n.id.clone(), reply_row(r)))).collect();
    Some(json!({ "ok": true, "tool": "nodeflow", "nodes": out, "unsupported": [], "warnings": warnings, "app_version": APP_VERSION }))
}
