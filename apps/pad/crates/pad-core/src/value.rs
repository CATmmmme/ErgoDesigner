use indexmap::IndexMap;
use num_complex::Complex64;
use pad_parse::{Name, Rhs};
use pad_units::{Meta, Notation, ResultFormat, UnitError, UnitTable, format_number};
use std::sync::Arc;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Deref,
    sync::Weak,
};

/// [리더 2026-11-04] 할당 전 적용하는 논리 원소·UTF-8 바이트 상한.
pub const MAX_ELEMENTS: usize = 1 << 24;
pub const MAX_STRING_BYTES: usize = 1 << 26;

pub(crate) fn buffer<T>(size: usize) -> Result<Vec<T>, Value> {
    if size > MAX_ELEMENTS {
        return Err(resource_limit());
    }
    let mut out = Vec::new();
    out.try_reserve_exact(size).map_err(|_| resource_limit())?;
    Ok(out)
}

pub(crate) fn resource_limit() -> Value {
    error(
        "resource_limit",
        "값의 원소 수·문자열 길이 또는 메모리 상한을 넘었습니다",
    )
}

pub(crate) struct Work<'a> {
    env: &'a dyn crate::Environment,
    /// 수치 콜백(F2)이 새 평가 기계를 만들 때 쓴다. 평가기가 아닌 곳의 `Work::new` 는 비어 있다.
    units: Option<&'a UnitTable>,
    /// 수치 콜백이 겹쳐 들어간 깊이(eval.rs `MAX_NEST`).
    nest: usize,
    count: Cell<usize>,
    matrices: RefCell<HashMap<usize, CheckedMatrix>>,
}
struct CheckedMatrix {
    data: Weak<Vec<Complex64>>,
    meta: Meta,
}
impl<'a> Work<'a> {
    pub(crate) fn new(env: &'a dyn crate::Environment) -> Self {
        Self {
            env,
            units: None,
            nest: 0,
            count: Cell::new(0),
            matrices: RefCell::new(HashMap::new()),
        }
    }
    pub(crate) fn with_units(mut self, units: &'a UnitTable, nest: usize) -> Self {
        self.units = Some(units);
        self.nest = nest;
        self
    }
    pub(crate) fn env(&self) -> &'a dyn crate::Environment {
        self.env
    }
    pub(crate) fn units(&self) -> Option<&'a UnitTable> {
        self.units
    }
    pub(crate) fn nest(&self) -> usize {
        self.nest
    }
    /// 수치 함수가 함수 값 하나를 인수들로 부른다(F2 콜백 계약). 평가기 밖(`units` 없음)이면 `unsupported`.
    pub(crate) fn apply(&self, f: &crate::Function, args: Vec<Value>) -> Value {
        crate::eval::apply(self, f, args)
    }
    pub(crate) fn tick(&self) -> Result<(), Value> {
        let count = self.count.get().wrapping_add(1);
        self.count.set(count);
        if count % 1024 == 1 {
            self.check()?;
        }
        Ok(())
    }
    pub(crate) fn check(&self) -> Result<(), Value> {
        if self.env.cancelled() {
            return Err(error("cancelled", "계산이 취소되었습니다"));
        }
        Ok(())
    }
    fn matrix(&self, data: &Arc<Vec<Complex64>>, meta: &Meta) -> Result<(), Value> {
        if data.len() > MAX_ELEMENTS {
            return Err(resource_limit());
        }
        let key = Arc::as_ptr(data) as usize;
        if self
            .matrices
            .borrow()
            .get(&key)
            .is_some_and(|m| &m.meta == meta && m.data.upgrade().is_some())
        {
            return Ok(());
        }
        for z in data.iter() {
            self.tick()?;
            if !finite(*z) {
                return Err(error("non_finite", "행렬 수치가 유한하지 않습니다"));
            }
            unit_result(meta.validate_value(z.re))?;
        }
        let mut matrices = self.matrices.borrow_mut();
        matrices.try_reserve(1).map_err(|_| resource_limit())?;
        matrices.insert(
            key,
            CheckedMatrix {
                data: Arc::downgrade(data),
                meta: meta.clone(),
            },
        );
        Ok(())
    }
}

/// 배열은 공유하고 논리 크기·validity를 한 번 계산한다. 깊은 배열도 반복으로 해제한다.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrayItems(Arc<ArrayData>, Validity);

/// 문자열 버퍼를 다시 큰 Arc 슬라이스로 복사하지 않고 공유한다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedString(Arc<String>);
impl Deref for SharedString {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}
impl From<String> for SharedString {
    fn from(s: String) -> Self {
        Self(Arc::new(s))
    }
}
impl From<&str> for SharedString {
    fn from(s: &str) -> Self {
        s.to_owned().into()
    }
}
impl SharedString {
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
#[derive(Clone, Debug, PartialEq)]
struct ArrayData {
    items: Vec<Value>,
    count: usize,
    validity: Validity,
    // 해제할 때만 기존 Arc를 부모 프레임으로 재사용한다. 추가 할당이 없다.
    next: Option<Arc<ArrayData>>,
}
impl Deref for ArrayItems {
    type Target = [Value];
    fn deref(&self) -> &[Value] {
        &self.0.items
    }
}
impl From<Vec<Value>> for ArrayItems {
    fn from(items: Vec<Value>) -> Self {
        let count = items
            .iter()
            .fold(0_usize, |n, v| n.saturating_add(v.logical_elements()));
        let validity = items.iter().map(Value::validity).max().unwrap_or_default();
        Self::from_summary(items, count, validity)
    }
}
impl ArrayItems {
    pub(crate) fn from_summary(items: Vec<Value>, count: usize, validity: Validity) -> Self {
        Self(
            Arc::new(ArrayData {
                items,
                count,
                validity,
                next: None,
            }),
            Validity::Complete,
        )
    }
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn inherit(&mut self, validity: Validity) {
        self.1 = self.1.max(validity);
    }
}
impl Drop for ArrayData {
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.items);
        let mut parents = None;
        loop {
            if let Some(value) = pending.pop() {
                if let Value::Array { mut items, .. } = value
                    && let Some(data) = Arc::get_mut(&mut items.0)
                {
                    std::mem::swap(&mut pending, &mut data.items);
                    data.next = parents.take();
                    parents = Some(items.0);
                }
            } else if let Some(mut frame) = parents.take() {
                // 프레임은 위에서 유일한 Arc로 골랐고 외부에 공개하지 않는다.
                if let Some(data) = Arc::get_mut(&mut frame) {
                    std::mem::swap(&mut pending, &mut data.items);
                    parents = data.next.take();
                }
            } else {
                break;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Validity {
    #[default]
    Complete,
    Partial,
    Unsupported,
    Stale,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UserFunction {
    pub params: Vec<Name>,
    pub body: Rhs,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Function {
    User(Arc<UserFunction>),
    Builtin(String),
}

/// 벡터가 아닌 범위. 원소는 start + k * step으로 계산하며 끝값을 넘기지 않는다.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub start: f64,
    pub step: f64,
    pub end: f64,
}

impl Range {
    pub(crate) fn at(&self, index: u64) -> Result<Option<f64>, Value> {
        if !self.start.is_finite()
            || !self.end.is_finite()
            || !self.step.is_finite()
            || self.step == 0.0
        {
            return Err(error(
                "invalid_range",
                "범위는 유한한 경계와 0이 아닌 간격이 필요합니다",
            ));
        }
        // f64에서 정수 순번을 더 이상 정확히 나타낼 수 없으면 반복을 멈춘다.
        if index > (1_u64 << f64::MANTISSA_DIGITS) {
            return Err(error(
                "invalid_range",
                "범위 순번을 정확히 나타낼 수 없습니다",
            ));
        }
        let v = self.start + index as f64 * self.step;
        let tolerance = self.step.abs() * 1e-9;
        if (self.step > 0.0 && v > self.end && v - self.end > tolerance)
            || (self.step < 0.0 && v < self.end && self.end - v > tolerance)
        {
            return Ok(None);
        }
        if !v.is_finite() || (index > 0 && v == self.start + (index - 1) as f64 * self.step) {
            return Err(error(
                "invalid_range",
                "범위 간격이 수치 정밀도보다 작습니다",
            ));
        }
        Ok(Some(v))
    }
}

/// Number를 따로 두지 않는다. 무차원 실수도 Quantity이며 모든 수치는 SI다.
/// Matrix의 data는 행 우선이고 복소 원소도 같은 메타 하나를 공유한다.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Quantity {
        v: f64,
        meta: Meta,
        validity: Validity,
    },
    Complex {
        v: Complex64,
        meta: Meta,
        validity: Validity,
    },
    Matrix {
        rows: usize,
        cols: usize,
        data: Arc<Vec<Complex64>>,
        meta: Meta,
        validity: Validity,
    },
    Array {
        rows: usize,
        cols: usize,
        items: ArrayItems,
    },
    Str(SharedString),
    Bool(bool),
    Range(Range),
    Function(Function),
    Record {
        fields: IndexMap<String, Value>,
        validity: Validity,
    },
    Error {
        code: String,
        msg: String,
        origin: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayValue {
    /// 표시 수치이며 SI 값으로 다시 계산에 넣지 않는다.
    pub numeric: Value,
    pub unit_text: String,
}

impl Value {
    pub(crate) fn logical_elements(&self) -> usize {
        match self {
            Self::Array { items, .. } => items.0.count.saturating_add(1),
            Self::Matrix { data, .. } => data.len(),
            _ => 1,
        }
    }
    pub fn number(v: f64) -> Self {
        numeric(Complex64::new(v, 0.0), Meta::default())
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error { .. })
    }

    pub fn validity(&self) -> Validity {
        match self {
            Self::Quantity { validity, .. }
            | Self::Complex { validity, .. }
            | Self::Matrix { validity, .. }
            | Self::Record { validity, .. } => *validity,
            Self::Array { items, .. } => items.0.validity.max(items.1),
            _ => Validity::Complete,
        }
    }

    /// 환경에서 읽은 수치도 유한성·메타·모양을 검사한다. validity는 표시를 위해 보존한다.
    pub(crate) fn checked(self, work: &Work<'_>) -> Self {
        match &self {
            Self::Quantity { v, meta, validity } => {
                crate::matrix::inherit(numeric(Complex64::new(*v, 0.0), meta.clone()), *validity)
            }
            Self::Complex { v, meta, validity } => {
                crate::matrix::inherit(numeric(*v, meta.clone()), *validity)
            }
            Self::Matrix {
                rows,
                cols,
                data,
                meta,
                ..
            } => {
                if *rows == 0 || *cols == 0 || rows.checked_mul(*cols) != Some(data.len()) {
                    return error("shape_error", "행렬 크기와 원소 수가 다릅니다");
                }
                if let Err(e) = meta.validate() {
                    return unit_error(e);
                }
                if let Err(e) = work.matrix(data, meta) {
                    return e;
                }
                self
            }
            Self::Range(range) => match range.at(0) {
                Ok(_) => self,
                Err(e) => e,
            },
            Self::Array { rows, cols, items } => {
                if *rows == 0 || *cols == 0 || rows.checked_mul(*cols) != Some(items.len()) {
                    return error("shape_error", "배열 크기와 원소 수가 다릅니다");
                }
                if items.0.count > MAX_ELEMENTS {
                    return resource_limit();
                }
                self
            }
            Self::Str(text) if text.len() > MAX_STRING_BYTES => resource_limit(),
            _ => self,
        }
    }

    pub(crate) fn ready(&self) -> Result<(), Value> {
        if self.is_error() {
            return Err(self.clone());
        }
        if self.validity() != Validity::Complete {
            return Err(error(
                "incomplete_input",
                "완전하지 않은 값은 계산에 쓸 수 없습니다",
            ));
        }
        Ok(())
    }

    pub(crate) fn scalar(&self) -> Result<(Complex64, Meta), Value> {
        self.ready()?;
        let (v, meta) = match self {
            Self::Quantity { v, meta, .. } => (Complex64::new(*v, 0.0), meta),
            Self::Complex { v, meta, .. } => (*v, meta),
            _ => return Err(error("type_error", "수치 스칼라가 필요합니다")),
        };
        unit_result(meta.validate())?;
        if !finite(v) {
            return Err(error("non_finite", "유한하지 않은 수치입니다"));
        }
        Ok((v, meta.clone()))
    }

    pub(crate) fn real(&self) -> Result<(f64, Meta), Value> {
        let (v, meta) = self.scalar()?;
        if v.im != 0.0 {
            return Err(error("type_error", "실수가 필요합니다"));
        }
        Ok((v.re, meta))
    }

    pub(crate) fn dimensionless(&self) -> Result<Complex64, Value> {
        let (v, meta) = self.scalar()?;
        if !meta.dim.is_dimensionless() {
            return Err(error("unit_mismatch", "무차원 수치가 필요합니다"));
        }
        Ok(v)
    }

    pub(crate) fn real_number(&self) -> Result<f64, Value> {
        let v = self.dimensionless()?;
        if v.im != 0.0 {
            return Err(error("type_error", "무차원 실수가 필요합니다"));
        }
        Ok(v.re)
    }

    pub(crate) fn truth(&self) -> Result<bool, Value> {
        self.ready()?;
        match self {
            Self::Bool(b) => Ok(*b),
            _ => Ok(self.real_number()? != 0.0),
        }
    }
}

pub(crate) fn error(code: &str, msg: impl Into<String>) -> Value {
    Value::Error {
        code: code.into(),
        msg: msg.into(),
        origin: None,
    }
}

pub(crate) fn finite(v: Complex64) -> bool {
    v.re.is_finite() && v.im.is_finite()
}

pub(crate) fn numeric(v: Complex64, meta: Meta) -> Value {
    if !finite(v) {
        return error("non_finite", "연산 결과가 유한하지 않습니다");
    }
    if let Err(e) = meta.validate_value(v.re) {
        return unit_error(e);
    }
    if v.im == 0.0 {
        Value::Quantity {
            v: if v.re == 0.0 { 0.0 } else { v.re },
            meta,
            validity: Validity::Complete,
        }
    } else {
        Value::Complex {
            v: Complex64::new(if v.re == 0.0 { 0.0 } else { v.re }, v.im),
            meta,
            validity: Validity::Complete,
        }
    }
}

pub(crate) fn unit_error(e: UnitError) -> Value {
    let code = match e {
        UnitError::DimensionMismatch => "unit_mismatch",
        UnitError::PeriodMismatch => "period_mismatch",
        UnitError::AbsoluteTemperature | UnitError::TemperatureKindMismatch => "temperature_error",
        UnitError::UnknownUnit(_) => "unknown_unit",
        UnitError::MissingRate(_) => "missing_rate",
        UnitError::InvalidExponent | UnitError::ExponentOverflow => "invalid_exponent",
        UnitError::NonFiniteValue | UnitError::Underflow => "non_finite",
        _ => "invalid_unit",
    };
    let msg = if e == UnitError::AbsoluteTemperature {
        format!("{e}. 단위의 곱·나눗셈에는 온도 차이 Δ°C를 쓰세요")
    } else {
        e.to_string()
    };
    error(code, msg)
}

pub(crate) fn unit_result<T>(r: Result<T, UnitError>) -> Result<T, Value> {
    r.map_err(unit_error)
}

pub(crate) fn take_result(r: Result<Value, Value>) -> Value {
    match r {
        Ok(v) | Err(v) => v,
    }
}

/// 결과 서식(W6-5 P2-X7a) — 표시 글만 만들고 값은 바꾸지 않는다. 서식이 못 다루는 수(`Auto`·분수·진법에 안 맞는 값)는 기존 `number_text` 로 보인다.
const MAX_FORMAT_ELEMENTS: usize = 1000; // [AI 제안] 행렬 원소 글 상한 — 넘으면 None 이라 호출자가 `r×c 행렬` 요약을 쓴다.

impl Value {
    /// 수치 값(스칼라·복소·행렬)의 서식 글. 표시 환산이 있으면 `DisplayValue::numeric` 에 호출한다(단위 글은 호출자가 붙인다).
    /// 수치가 아니거나 행렬이 `MAX_FORMAT_ELEMENTS` 를 넘으면 None.
    pub fn format_with(&self, f: &ResultFormat) -> Option<String> {
        let num = |x: f64| format_number(x, f).unwrap_or_else(|| crate::number_text(x));
        let complex = |c: Complex64| format!("{}{}{}i", num(c.re), if c.im < 0.0 { "-" } else { "+" }, num(c.im.abs()));
        match self {
            Self::Quantity { v, .. } => Some(num(*v)),
            Self::Complex { v, .. } => Some(complex(*v)),
            Self::Matrix { cols, data, .. } if data.len() <= MAX_FORMAT_ELEMENTS && *cols > 0 => {
                let element = |c: &Complex64| if c.im == 0.0 { num(c.re) } else { complex(*c) };
                let rows: Vec<String> = data.chunks(*cols).map(|r| r.iter().map(element).collect::<Vec<_>>().join(", ")).collect();
                Some(format!("[{}]", rows.join("; ")))
            }
            _ => None,
        }
    }

    /// 영역 `result_format` JSON 객체를 읽는다. 키(모두 `[AI 제안]`, 계약은 `result_format` 객체까지만 정함):
    /// `notation`("auto"·"fixed"·"sig"·"sci"·"eng"·"fraction"·"radix") · `digits`(0..=40 정수) · `base`(2·8·16) · `max_den`(1 이상 정수) · `zero_below`(0 이상 유한 수).
    /// 모르는 키는 건너뛴다(전방 호환). 값이 틀리면 Err — 호출자는 서식 없음으로 보인다.
    pub fn parse_result_format(json: &serde_json::Value) -> Result<ResultFormat, String> {
        let obj = json.as_object().ok_or("result_format 은 객체여야 합니다")?;
        let mut f = ResultFormat::default();
        let int = |key: &str, lo: u64, hi: u64| -> Result<Option<u64>, String> {
            match obj.get(key) {
                None => Ok(None),
                Some(v) => v.as_u64().filter(|n| (lo..=hi).contains(n)).map(Some).ok_or(format!("result_format.{key} 는 {lo}..={hi} 정수여야 합니다")),
            }
        };
        if let Some(v) = obj.get("notation") {
            f.notation = match v.as_str() {
                Some("auto") => Notation::Auto,
                Some("fixed") => Notation::Fixed,
                Some("sig") => Notation::Sig,
                Some("sci") => Notation::Sci,
                Some("eng") => Notation::Eng,
                Some("fraction") => Notation::Fraction,
                Some("radix") => Notation::Radix,
                _ => return Err("result_format.notation 은 auto·fixed·sig·sci·eng·fraction·radix 중 하나여야 합니다".into()),
            };
        }
        if let Some(n) = int("digits", 0, 40)? {
            f.digits = n as usize;
        }
        if let Some(n) = int("base", 2, 16)? {
            if !matches!(n, 2 | 8 | 16) {
                return Err("result_format.base 는 2·8·16 이어야 합니다".into());
            }
            f.base = n as u32;
        }
        if let Some(n) = int("max_den", 1, u64::MAX)? {
            f.max_den = n;
        }
        if let Some(v) = obj.get("zero_below") {
            f.zero_below = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0).ok_or("result_format.zero_below 는 0 이상 유한 수여야 합니다")?;
        }
        Ok(f)
    }
}
