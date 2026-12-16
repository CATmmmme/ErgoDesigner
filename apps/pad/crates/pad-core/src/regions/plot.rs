//! plot 영역(design-plan 2.1) 저장 모양: 알려진 키 `kind`·`traces[{x, y, style}]`·`axes`·`legend`·`markers` 를 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! 종류는 xy·scatter·polar·contour·surface·scatter3d(파일 판 1.6, W7-1 C5 — 뒤 넷의 그리기는 web/plot·plot3d, 점열 프레임은 xy 계열만). 키 이름 `axes`·`legend`·`markers` 는 `[사용자 2026-11-09]`(design-plan 은 '축·범례·마커' 라고만 적음).
//! 평가(P3-PL1): `traces` 의 `x`·`y` 식을 평가해 점열로 만들고 `encode`/`bin` 이 이진 프레임(`doc_kind_bin` 응답)으로 낸다. 그리기는 web/plot(G1)·web/regions/plot.js 몫.
//! `traces` 의 `x`·`y` 는 패드 식이다(같은 추출 계약). 값은 문서 표시 단위계로 바꿔 내보내고 축 단위 글을 프레임 머리에 적는다.
//! 종류별 계열 본문(머리 `series[i]` 의 키로 구분, W8-3 PX3a `[AI 제안]`): `n` xy 쌍 · `nx`·`ny` 격자(x nx개, y ny개, z ny×nx 행 우선) · `n3` (x,y,z) 묶음. 3D·등고선은 머리 `units.z` 가 더 있다.
//! 통계 종류(W8-3 PX3b `[AI 제안]`): `bar` 는 xy 쌍(x 범주 값·y 높이) · `histogram` 은 `y` 값 벡터(계열 하나)와 선택 `x` 구간 수 식(없으면 Sturges) → 머리 `bins`, 본문 경계 bins+1개 + 개수 bins개 ·
//! `box` 는 계열마다 `y` 값 벡터 하나(`x` 안 씀) → 머리 `out`, 본문 [아래 수염, Q1, 중앙값, Q3, 위 수염, 이상점 out개]. 구간·사분위 계산은 여기서 하고 화면은 그리기만 한다.
//! 프레임: `PLT1`(4) + 머리 길이 u32 LE(4) + 머리 JSON(UTF-8, 0 으로 8 바이트 배수까지 채움) + 계열마다 (x0,y0,x1,y1,…) f64 LE. 머리 `series[i].n` 이 점 수.
use super::RawSpec;
use crate::{Environment, Value as Val, evaluate_expr};
use num_complex::Complex64;
use pad_parse::{Expr, Kind, Name, Source, parse};
use pad_units::{Meta, UnitSystem, UnitTable};
use serde_json::{Value, json};

pub type Spec = RawSpec;

pub const KEYS: &[&str] = &["kind", "traces", "axes", "legend", "markers"];

/// 이 판이 아는 그래프 종류. polar 는 계열의 x = 각도(rad)·y = 반지름, contour·surface 는 계열의 x·y 가 격자 축이고 z 가 격자 값, scatter3d 는 x·y·z 같은 길이 `[AI 제안]`.
pub const PLOT_KINDS: [&str; 9] = ["xy", "scatter", "polar", "contour", "surface", "scatter3d", "bar", "histogram", "box"];

/// 값 벡터 하나가 계열인 통계 종류: `x` 식이 없어도 된다(히스토그램은 구간 수 식).
fn is_stat(kind: &str) -> bool {
    matches!(kind, "histogram" | "box")
}

/// 히스토그램 구간 수 상한 `[AI 제안]`.
pub const MAX_BINS: usize = 10_000;

/// 계열의 식 칸: `x`·`y` 는 늘 필수, `z`(3D·등고선 값)는 있으면 읽히는 식이어야 한다 `[AI 제안]`.
const AXES: [&str; 3] = ["x", "y", "z"];

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

fn traces(spec: &Spec) -> Vec<Value> {
    match spec.get("traces").and_then(|t| serde_json::from_str(t).ok()) {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    }
}

/// 편집 경계의 검사: 키, `kind` 가 아는 종류, `traces` 가 `x`·`y` 식(읽히는 비지 않은 글)을 가진 객체 배열.
/// 파일을 열 때는 부르지 않는다 — 모르는 종류·모양도 그대로 보존해야 한다.
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    let mut stat = false;
    if let Some(kind) = spec.get("kind") {
        match serde_json::from_str::<Value>(kind) {
            Ok(Value::String(k)) if PLOT_KINDS.contains(&k.as_str()) => stat = is_stat(&k),
            _ => return Err(format!("지원하지 않는 그래프 종류 {kind}")),
        }
    }
    if let Some(raw) = spec.get("traces") {
        let Ok(Value::Array(items)) = serde_json::from_str(raw) else { return Err("traces 는 배열이어야 합니다".into()) };
        for (i, t) in items.iter().enumerate() {
            for axis in AXES {
                if (axis == "z" || (axis == "x" && stat)) && t[axis].is_null() {
                    continue;
                }
                let source = t[axis].as_str().filter(|s| !s.trim().is_empty()).ok_or_else(|| format!("traces[{i}].{axis} 는 비지 않은 식이어야 합니다"))?;
                parse(source, Kind::Fragment).map_err(|e| format!("traces[{i}].{axis}: {e}"))?;
            }
        }
    }
    Ok(())
}

pub fn reads(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for t in traces(spec) {
        for axis in AXES {
            for name in t[axis].as_str().map_or_else(Vec::new, |s| super::math::names(s, is_unit).1) {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// 한 계열의 점 수 상한(범위·벡터 모두). `[AI 제안 2026-11-10, "권장대로"]` — 프레임이 계열당 약 3 MB(200k 점 × 16 B) 안쪽.
pub const MAX_POINTS: usize = 200_000;

/// 계열 본문의 배치. `Xy`: (x,y) 쌍 n 개 · `Grid`: x nx 개, y ny 개, z ny×nx(행 우선, `z[j][i]` 는 `y[j]`·`x[i]`) · `Points3`: (x,y,z) 묶음 n 개.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Xy,
    Grid { nx: usize, ny: usize },
    Points3,
    /// 히스토그램: 경계 bins+1개, 개수 bins개.
    Hist { bins: usize },
    /// 상자: 수염·사분위 5개 + 이상점 out개.
    Box { out: usize },
}

pub struct Series {
    pub name: Option<String>,
    /// "y" 또는 "y2"(이중 Y).
    pub axis: String,
    /// 저장 원문(문자열 또는 객체). 해석은 web 몫.
    pub style: Value,
    /// 본문 f64 열(배치는 `shape`). 이름은 xy 시절 그대로.
    pub xy: Vec<f64>,
    pub shape: Shape,
}

pub struct Frame {
    pub kind: String,
    pub x_unit: String,
    pub y_unit: String,
    pub y2_unit: String,
    /// 3D·등고선 종류에서만 있다(없으면 머리 `units` 에 `z` 키가 안 실려 xy 프레임 바이트가 그대로다).
    pub z_unit: Option<String>,
    pub series: Vec<Series>,
    pub axes: Value,
    pub legend: Value,
    pub markers: Value,
}

fn raw(spec: &Spec, key: &str) -> Value {
    spec.get(key).and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null)
}

fn failed(v: &Val) -> String {
    match v {
        Val::Error { code, msg, .. } => format!("{msg} ({code})"),
        _ => "수치 벡터가 필요합니다".into(),
    }
}

/// SI 값 열과 그 메타(점마다 같다).
type Col = (Vec<f64>, Meta);

/// 스칼라 하나나 행·열 벡터를 SI 값 열로.
fn vector(v: &Val) -> Result<Col, String> {
    v.ready().map_err(|e| failed(&e))?;
    match v {
        Val::Quantity { v, meta, .. } => Ok((vec![*v], meta.clone())),
        Val::Matrix { rows, cols, data, meta, .. } => {
            if *rows != 1 && *cols != 1 {
                return Err(format!("행렬 {rows}x{cols} 는 그릴 수 없습니다 — 행 또는 열 벡터여야 합니다"));
            }
            if data.len() > MAX_POINTS {
                return Err(format!("점이 {MAX_POINTS}개를 넘습니다"));
            }
            if data.iter().any(|z: &Complex64| z.im != 0.0) {
                return Err("복소수 값은 그릴 수 없습니다".into());
            }
            Ok((data.iter().map(|z| z.re).collect(), meta.clone()))
        }
        _ => Err("수치 스칼라나 벡터가 필요합니다".into()),
    }
}

/// 범위 변수 이름 하나를 스칼라로 묶은 환경(y 식을 범위의 점마다 돌리는 데 쓴다).
struct Bound<'a> {
    base: &'a dyn Environment,
    name: &'a Name,
    value: Val,
}

impl Environment for Bound<'_> {
    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }
    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.base.selector()
    }
    fn lookup(&self, n: &Name) -> Option<Val> {
        if n == self.name { Some(self.value.clone()) } else { self.base.lookup(n) }
    }
    fn host_call(&self, name: &str, args: &[Val]) -> Option<Val> {
        self.base.host_call(name, args)
    }
    fn function(&self, n: &Name) -> Option<std::sync::Arc<crate::UserFunction>> {
        self.base.function(n)
    }
}

fn cancelled() -> String {
    "취소되었습니다".into()
}

fn parsed(source: &str) -> Result<Expr, String> {
    match parse(source, Kind::Fragment).map_err(|e| e.to_string())? {
        Source::Fragment(e) => Ok(e),
        _ => Err("식이 아닙니다".into()),
    }
}

/// 범위·벡터·스칼라를 값 열로(격자 축용 — 범위도 받는다).
fn axis_values(v: &Val) -> Result<Col, String> {
    let Val::Range(range) = v else { return vector(v) };
    let mut out = Vec::new();
    while let Some(t) = range.at(out.len() as u64).map_err(|e| failed(&e))? {
        if out.len() >= MAX_POINTS {
            return Err(format!("점이 {MAX_POINTS}개를 넘습니다"));
        }
        out.push(t);
    }
    Ok((out, Meta::default()))
}

fn eval_src(label: &str, src: &str, env: &dyn Environment, units: &UnitTable) -> Result<Val, String> {
    Ok(evaluate_expr(&parsed(src).map_err(|e| format!("{label}: {e}"))?, env, units))
}

/// 격자 계열: x(m)·y(n) 벡터와 z(n×m 행렬). 모양이 안 맞으면 어느 칸이 왜인지 적는다.
fn grid_columns(x: &str, y: &str, z: &str, env: &dyn Environment, units: &UnitTable) -> Result<(Col, Col, Col), String> {
    let xc = axis_values(&eval_src("x", x, env, units)?).map_err(|e| format!("x: {e}"))?;
    let yc = axis_values(&eval_src("y", y, env, units)?).map_err(|e| format!("y: {e}"))?;
    let (m, n) = (xc.0.len(), yc.0.len());
    if m.saturating_mul(n) > MAX_POINTS {
        return Err(format!("격자 칸이 {MAX_POINTS}개를 넘습니다 (x {m}개 × y {n}개)"));
    }
    let zv = eval_src("z", z, env, units)?;
    zv.ready().map_err(|e| format!("z: {}", failed(&e)))?;
    let Val::Matrix { rows, cols, data, meta, .. } = &zv else { return Err("z: 행렬이 필요합니다 (행 수 = y 개수, 열 수 = x 개수)".into()) };
    if (*rows, *cols) != (n, m) {
        return Err(format!("z: {rows}x{cols} 행렬인데 y {n}개·x {m}개라 {n}x{m} 이어야 합니다"));
    }
    if data.iter().any(|v: &Complex64| v.im != 0.0) {
        return Err("z: 복소수 값은 그릴 수 없습니다".into());
    }
    Ok((xc, yc, (data.iter().map(|v| v.re).collect(), meta.clone())))
}

/// 계열 하나의 x 열과 `ys`(이름, 식)마다의 열. x 가 범위 변수 이름 하나(`t`)면 Mathcad 처럼 각 식을 범위의 점마다 `t` 를 스칼라로 묶어 돌린다(범위는 벡터가 아니다, grammar.md §3). 그 밖에는 모두 스칼라·벡터 값이어야 한다.
fn trace_columns(x: &str, ys: &[(&str, &str)], env: &dyn Environment, units: &UnitTable) -> Result<(Col, Vec<Col>), String> {
    let xe = parsed(x).map_err(|e| format!("x: {e}"))?;
    let yes = ys.iter().map(|(l, s)| parsed(s).map_err(|e| format!("{l}: {e}"))).collect::<Result<Vec<_>, _>>()?;
    let xv = evaluate_expr(&xe, env, units);
    let (Val::Range(range), Expr::Ident(name)) = (&xv, &xe) else {
        let xc = vector(&xv).map_err(|e| format!("x: {e}"))?;
        let cols = ys.iter().zip(&yes).map(|((l, _), ye)| vector(&evaluate_expr(ye, env, units)).map_err(|e| format!("{l}: {e}"))).collect::<Result<Vec<_>, _>>()?;
        return Ok((xc, cols));
    };
    let (mut xs, mut vals, mut metas) = (Vec::new(), vec![Vec::new(); ys.len()], vec![None::<Meta>; ys.len()]);
    while let Some(t) = range.at(xs.len() as u64).map_err(|e| format!("x: {}", failed(&e)))? {
        if xs.len() >= MAX_POINTS {
            return Err(format!("x: 점이 {MAX_POINTS}개를 넘습니다"));
        }
        if xs.len() % 256 == 0 && env.cancelled() {
            return Err(cancelled());
        }
        let bound = Bound { base: env, name, value: Val::number(t) };
        for (k, ((l, _), ye)) in ys.iter().zip(&yes).enumerate() {
            let (v, m) = vector(&evaluate_expr(ye, &bound, units)).map_err(|e| format!("{l} ({name}={t}): {e}"))?;
            if v.len() != 1 {
                return Err(format!("{l} ({name}={t}): 범위 변수를 쓴 식은 스칼라여야 합니다"));
            }
            if metas[k].as_ref().is_some_and(|p| *p != m) {
                return Err(format!("{l} ({name}={t}): 점마다 단위가 다릅니다"));
            }
            metas[k] = Some(m);
            vals[k].push(v[0]);
        }
        xs.push(t);
    }
    Ok(((xs, Meta::default()), vals.into_iter().zip(metas).map(|(v, m)| (v, m.unwrap_or_default())).collect()))
}

/// SI 열을 표시 단위계의 값과 단위 글로.
fn shown(col: &Col, env: &dyn Environment, system: &UnitSystem, table: &UnitTable) -> Result<(Vec<f64>, String), String> {
    let (mut unit, mut out) = (String::new(), Vec::with_capacity(col.0.len()));
    for (i, x) in col.0.iter().enumerate() {
        if i % 1024 == 0 && env.cancelled() {
            return Err(cancelled());
        }
        let s = system.display(*x, &col.1, table).map_err(|e| e.to_string())?;
        unit = s.unit_text;
        out.push(s.value);
    }
    Ok((out, unit))
}

/// 같은 축의 단위가 계열마다 다르면 오류.
fn merge_unit(slot: &mut Option<String>, unit: &str, name: &str, i: usize) -> Result<(), String> {
    match slot {
        Some(prev) if prev != unit => Err(format!("traces[{i}]: {name} 축 단위 '{unit}' 가 앞선 계열의 '{prev}' 와 다릅니다")),
        _ => {
            *slot = Some(unit.into());
            Ok(())
        }
    }
}

/// 구간 수 식 → 1 이상 `MAX_BINS` 이하 정수(무차원 스칼라).
fn bin_count(src: &str, env: &dyn Environment, units: &UnitTable) -> Result<usize, String> {
    let (v, meta) = vector(&eval_src("x", src, env, units)?).map_err(|e| format!("x: {e}"))?;
    match v.as_slice() {
        [b] if meta.dim.is_dimensionless() && b.fract() == 0.0 && (1.0..=MAX_BINS as f64).contains(b) => Ok(*b as usize),
        _ => Err(format!("x: 구간 수는 1~{MAX_BINS} 의 정수 하나(무차원)여야 합니다")),
    }
}

/// 구간 경계(bins+1)와 개수(bins). 구간은 [경계i, 경계i+1) 이고 마지막만 오른쪽을 닫는다. 값이 모두 같으면 ±0.5 폭 구간 하나(큰 값에서 ±0.5 가 반올림으로 사라지면 다음 표현 가능한 수까지) `[AI 제안]`.
/// 경계는 폭 hi-lo 가 유한하면 lo+폭/구간수·i(처음 구현 식 그대로), 폭이 넘칠 때만 lo·(1-t)+hi·t 로 만들고, 센 구간은 그 경계 배열과 대조해 바로잡는다(그리는 경계 = 세는 경계). 경계가 유한·단조 증가가 아니면 오류.
fn histogram(vals: &[f64], bins: usize) -> Result<Vec<f64>, String> {
    let (lo, hi) = vals.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let (lo, hi, bins) = if lo == hi { (if lo - 0.5 < lo { lo - 0.5 } else { lo.next_down() }, if hi + 0.5 > hi { hi + 0.5 } else { hi.next_up() }, 1) } else { (lo, hi, bins) };
    let span = hi - lo;
    let w = span / bins as f64;
    let edges: Vec<f64> = (0..=bins).map(|i| if i == 0 { lo } else if i == bins { hi } else if span.is_finite() { lo + w * i as f64 } else { let t = i as f64 / bins as f64; lo * (1.0 - t) + hi * t }).collect();
    if edges.iter().any(|e| !e.is_finite()) || edges.windows(2).any(|w| w[0] >= w[1]) {
        return Err("y: 값 범위가 너무 넓거나 좁아 구간 경계를 만들 수 없습니다".into());
    }
    let mut counts = vec![0.0; bins];
    for v in vals {
        let mut k = (((v / 2.0 - lo / 2.0) / (hi / 2.0 - lo / 2.0) * bins as f64) as usize).min(bins - 1);
        while k > 0 && *v < edges[k] {
            k -= 1;
        }
        while k + 1 < bins && *v >= edges[k + 1] {
            k += 1;
        }
        counts[k] += 1.0;
    }
    Ok(edges.into_iter().chain(counts).collect())
}

/// 분위수: 선형 보간 방식 R-7 (Hyndman & Fan 1996 정의 7, Excel QUARTILE.INC·numpy 기본과 같다) `[AI 제안]`. `sorted` 는 비지 않고 오름차순.
/// b-a 가 유한하면 a+(b-a)·f(처음 구현 식 그대로), 넘칠 때만 a·(1-f)+b·f.
fn quantile(sorted: &[f64], p: f64) -> f64 {
    let h = (sorted.len() - 1) as f64 * p;
    let i = h.floor() as usize;
    let (f, a, b) = (h - i as f64, sorted[i], *sorted.get(i + 1).unwrap_or(&sorted[i]));
    if (b - a).is_finite() { a + f * (b - a) } else { a * (1.0 - f) + b * f }
}

/// [아래 수염, Q1, 중앙값, Q3, 위 수염, 이상점…]과 이상점 수. 수염은 Tukey(1977) 울타리 Q1-1.5·IQR ~ Q3+1.5·IQR 안의 가장 바깥 값, 울타리 밖 값은 이상점.
fn box_stats(vals: &[f64]) -> (Vec<f64>, usize) {
    let mut s = vals.to_vec();
    s.sort_by(f64::total_cmp);
    let (q1, med, q3) = (quantile(&s, 0.25), quantile(&s, 0.5), quantile(&s, 0.75));
    let fence = (q1 - 1.5 * (q3 - q1))..=(q3 + 1.5 * (q3 - q1));
    let (wl, wh) = s.iter().filter(|v| fence.contains(v)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let out: Vec<f64> = s.iter().copied().filter(|v| !fence.contains(v)).collect();
    ([wl, q1, med, q3, wh].into_iter().chain(out.iter().copied()).collect(), out.len())
}

/// 통계 종류의 계열 하나: (x 단위, y 단위, 배치, 본문). 값은 표시 단위로 바꿔 센다. 빈 벡터·NaN·무한은 오류.
fn stat_series(kind: &str, t: &Value, y: &str, env: &dyn Environment, units: &UnitTable, system: &UnitSystem) -> Result<(String, String, Shape, Vec<f64>), String> {
    let col = axis_values(&eval_src("y", y, env, units)?).map_err(|e| format!("y: {e}"))?;
    let (vals, unit) = shown(&col, env, system, units)?;
    if vals.is_empty() {
        return Err("y: 값이 하나도 없습니다".into());
    }
    if let Some(k) = vals.iter().position(|v| !v.is_finite()) {
        return Err(format!("y: {}번째 값이 NaN 이거나 무한입니다", k + 1));
    }
    if kind == "box" {
        let (body, out) = box_stats(&vals);
        return Ok((String::new(), unit, Shape::Box { out }, body));
    }
    let bins = match t["x"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(x) => bin_count(x, env, units)?,
        None => ((usize::BITS - (vals.len() - 1).leading_zeros()) as usize + 1).min(MAX_BINS), // Sturges(1926): ceil(log2 n) + 1
    };
    let body = histogram(&vals, bins)?;
    let bins = (body.len() - 1) / 2;
    Ok((unit, String::new(), Shape::Hist { bins }, body))
}

/// `traces` 를 모두 평가한다. 빈 `traces` 는 빈 프레임. 한 계열이라도 오류면 전체 오류(어느 계열인지 적음). 같은 축의 단위가 계열마다 다르면 오류.
/// 종류별 읽기 `[AI 제안]`: polar 는 xy 와 같은 점열이되 x 는 각도(rad 로 내보냄, 무차원이거나 deg 같은 각도 단위) / contour·surface 는 계열 하나(x·y 벡터, z 행렬) / scatter3d 는 x·y·z 같은 길이.
pub fn evaluate(spec: &Spec, env: &dyn Environment, units: &UnitTable, system: &UnitSystem) -> Result<Frame, String> {
    let kind = match raw(spec, "kind") {
        Value::String(k) => k,
        _ => "xy".into(),
    };
    let grid = matches!(kind.as_str(), "contour" | "surface");
    let three = grid || kind == "scatter3d";
    let stat = is_stat(&kind);
    let (mut x_unit, mut y_unit, mut y2_unit, mut z_unit): (Option<String>, Option<String>, Option<String>, Option<String>) = (None, None, None, None);
    let mut series = Vec::new();
    for (i, t) in traces(spec).iter().enumerate() {
        let get = |a: &str| t[a].as_str().ok_or_else(|| format!("traces[{i}].{a} 는 식이어야 합니다"));
        let y = get("y")?;
        let x = if stat { "" } else { get("x")? };
        if kind == "histogram" && i > 0 {
            return Err(format!("traces[{i}]: histogram 은 계열 하나만 그릴 수 있습니다"));
        }
        let z = if three { Some(t["z"].as_str().ok_or_else(|| format!("traces[{i}].z 는 {kind} 에 필요한 식이어야 합니다"))?) } else { None };
        if grid && i > 0 {
            return Err(format!("traces[{i}]: {kind} 는 계열 하나만 그릴 수 있습니다"));
        }
        let at = |e: String| format!("traces[{i}].{e}");
        let shown_of = |c: &Col| shown(c, env, system, units).map_err(|e| format!("traces[{i}]: {e}"));
        let (xs, xu, ys, yu, zs, shape);
        if stat {
            // 통계 종류: 본문(구간·사분위 계산 결과)을 xs 에 담아 아래 data 로 넘긴다.
            let (sxu, syu, sshape, body) = stat_series(&kind, t, y, env, units, system).map_err(at)?;
            (xs, xu, ys, yu, zs, shape) = (body, sxu, Vec::new(), syu, None, sshape);
        } else if let (true, Some(z)) = (grid, z) {
            let (xc, yc, zc) = grid_columns(x, y, z, env, units).map_err(at)?;
            ((xs, xu), (ys, yu), zs) = (shown_of(&xc)?, shown_of(&yc)?, Some(shown_of(&zc)?));
            shape = Shape::Grid { nx: xs.len(), ny: ys.len() };
        } else {
            let names: Vec<(&str, &str)> = [Some(("y", y)), z.map(|z| ("z", z))].into_iter().flatten().collect();
            let (xc, mut cols) = trace_columns(x, &names, env, units).map_err(at)?;
            (xs, xu) = if kind == "polar" {
                if !xc.1.dim.is_dimensionless() {
                    return Err(format!("traces[{i}].x: 극좌표의 x 는 각도(rad)여야 합니다"));
                }
                (xc.0.clone(), "rad".to_owned())
            } else {
                shown_of(&xc)?
            };
            let zc = if three { cols.pop() } else { None };
            (ys, yu) = shown_of(&cols[0])?;
            zs = zc.as_ref().map(shown_of).transpose()?;
            shape = if three { Shape::Points3 } else { Shape::Xy };
            let counts = [Some(xs.len()), Some(ys.len()), zs.as_ref().map(|z| z.0.len())].into_iter().flatten().collect::<Vec<_>>();
            if counts.iter().any(|c| *c != xs.len()) {
                let text = ["x", "y", "z"].iter().zip(&counts).map(|(n, c)| format!("{n} 는 {c}개")).collect::<Vec<_>>().join(", ");
                return Err(format!("traces[{i}]: {text}로 길이가 다릅니다"));
            }
        }
        let axis = match t["axis"].as_str() {
            None | Some("y") => "y",
            Some("y2") => "y2",
            Some(other) => return Err(format!("traces[{i}].axis '{other}' 는 y 또는 y2 여야 합니다")),
        };
        let y_slot = if axis == "y" { &mut y_unit } else { &mut y2_unit };
        merge_unit(&mut x_unit, &xu, "x", i)?;
        merge_unit(y_slot, &yu, axis, i)?;
        if let Some((_, zu)) = &zs {
            merge_unit(&mut z_unit, zu, "z", i)?;
        }
        let data = match shape {
            Shape::Xy => xs.iter().zip(&ys).flat_map(|(a, b)| [*a, *b]).collect(),
            Shape::Points3 => xs.iter().zip(&ys).zip(zs.iter().flat_map(|z| &z.0)).flat_map(|((a, b), c)| [*a, *b, *c]).collect(),
            Shape::Grid { .. } => [xs, ys, zs.map(|z| z.0).unwrap_or_default()].concat(),
            Shape::Hist { .. } | Shape::Box { .. } => xs,
        };
        series.push(Series { name: t["name"].as_str().map(str::to_owned), axis: axis.into(), style: t["style"].clone(), xy: data, shape });
    }
    Ok(Frame {
        kind,
        x_unit: x_unit.unwrap_or_default(),
        y_unit: y_unit.unwrap_or_default(),
        y2_unit: y2_unit.unwrap_or_default(),
        z_unit: three.then(|| z_unit.unwrap_or_default()),
        series,
        axes: raw(spec, "axes"),
        legend: raw(spec, "legend"),
        markers: raw(spec, "markers"),
    })
}

/// 프레임 바이트(모양은 모듈 머리 설명).
pub fn encode(frame: &Frame) -> Vec<u8> {
    let mut units = json!({ "x": frame.x_unit, "y": frame.y_unit, "y2": frame.y2_unit });
    if let Some(z) = &frame.z_unit {
        units["z"] = json!(z);
    }
    let head = json!({
        "kind": frame.kind,
        "units": units,
        "axes": frame.axes, "legend": frame.legend, "markers": frame.markers,
        "series": frame.series.iter().map(|s| {
            let mut h = json!({ "name": s.name, "axis": s.axis, "style": s.style });
            match s.shape {
                Shape::Xy => h["n"] = json!(s.xy.len() / 2),
                Shape::Grid { nx, ny } => (h["nx"], h["ny"]) = (json!(nx), json!(ny)),
                Shape::Points3 => h["n3"] = json!(s.xy.len() / 3),
                Shape::Hist { bins } => h["bins"] = json!(bins),
                Shape::Box { out } => h["out"] = json!(out),
            }
            h
        }).collect::<Vec<_>>(),
    })
    .to_string()
    .into_bytes();
    let mut out = b"PLT1".to_vec();
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(&head);
    out.resize(out.len().next_multiple_of(8), 0);
    for s in &frame.series {
        out.extend(s.xy.iter().flat_map(|v| v.to_le_bytes()));
    }
    out
}

/// `doc_kind_bin` 의 `plot`/`frame` 명령 본체.
pub fn bin(spec: &Spec, env: &dyn Environment, units: &UnitTable, system: &UnitSystem) -> Result<Vec<u8>, String> {
    evaluate(spec, env, units, system).map(|f| encode(&f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_parse::Name;

    /// 이름 `t` = 범위 0, 1, 2 (무차원), `v` = 행벡터 3개, `w` = 행벡터 2개 (무차원).
    struct Env;
    fn row(n: usize) -> Val {
        let data = (0..n).map(|i| Complex64::new(i as f64, 0.0)).collect();
        Val::Matrix { rows: 1, cols: n, data: std::sync::Arc::new(data), meta: Meta::default(), validity: crate::value::Validity::Complete }
    }
    impl Environment for Env {
        fn lookup(&self, n: &Name) -> Option<Val> {
            match n.to_string().as_str() {
                "t" => Some(Val::Range(crate::Range { start: 0.0, step: 1.0, end: 2.0 })),
                "v" => Some(row(3)),
                "w" => Some(row(2)),
                _ => None,
            }
        }
    }

    fn spec(traces: &str) -> Spec {
        RawSpec { fields: vec![("traces".into(), traces.into())] }
    }

    fn run(traces: &str) -> Result<Frame, String> {
        evaluate(&spec(traces), &Env, &UnitTable::builtin(), &UnitSystem::si())
    }

    fn err(traces: &str) -> String {
        run(traces).err().unwrap_or_default()
    }

    #[test]
    fn range_trace_is_evaluated_with_units() -> Result<(), String> {
        let f = run(r#"[{"x":"t","y":"t*3 m"}]"#)?;
        assert_eq!(f.series[0].xy, vec![0.0, 0.0, 1.0, 3.0, 2.0, 6.0]);
        assert_eq!((f.x_unit.as_str(), f.y_unit.as_str()), ("", "m"));
        Ok(())
    }

    #[test]
    fn display_follows_unit_system() -> Result<(), String> {
        let f = evaluate(&spec(r#"[{"x":"t","y":"t*3 m"}]"#), &Env, &UnitTable::builtin(), &UnitSystem::cgs())?;
        assert_eq!((f.y_unit.as_str(), f.series[0].xy[3]), ("cm", 300.0));
        Ok(())
    }

    #[test]
    fn empty_traces_give_empty_frame() -> Result<(), String> {
        let f = evaluate(&RawSpec::default(), &Env, &UnitTable::builtin(), &UnitSystem::si())?;
        assert!(f.series.is_empty());
        let b = encode(&f);
        assert_eq!(&b[..4], b"PLT1");
        assert_eq!(b.len() % 8, 0);
        Ok(())
    }

    #[test]
    fn mixed_units_on_one_axis_is_error() {
        assert!(err(r#"[{"x":"t","y":"t*3 m"},{"x":"t","y":"t*2 s"}]"#).contains("단위"));
        assert!(run(r#"[{"x":"t","y":"t*3 m"},{"x":"t","y":"t*2 s","axis":"y2"}]"#).is_ok());
    }

    #[test]
    fn bad_shapes_are_errors() -> Result<(), String> {
        assert!(err(r#"[{"x":"v","y":"w"}]"#).contains("길이"));
        assert_eq!(run(r#"[{"x":"v","y":"v"}]"#)?.series[0].xy.len(), 6);
        assert!(err(r#"[{"x":"t","y":"t","axis":"z"}]"#).contains("axis"));
        assert!(err(r#"[{"x":"t","y":"nope"}]"#).contains("traces[0]"));
        Ok(())
    }

    #[test]
    fn frame_layout() -> Result<(), Box<dyn std::error::Error>> {
        let b = encode(&run(r#"[{"x":"t","y":"t","name":"a"}]"#)?);
        let n = u32::from_le_bytes(b[4..8].try_into()?) as usize;
        let head: Value = serde_json::from_slice(&b[8..8 + n])?;
        assert_eq!(head["series"][0]["n"], 3);
        let data = &b[(8 + n).next_multiple_of(8)..];
        assert_eq!(data.len(), 3 * 16);
        assert_eq!(f64::from_le_bytes(data[16..24].try_into()?), 1.0);
        Ok(())
    }
}
