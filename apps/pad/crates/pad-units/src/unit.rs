use crate::{Affine, Dim, Meta, Period, Ratio, ScalarOp, UnitError, dim::normalized, scale_period};

/// `SI = x * factor + offset`. affine은 절대 온도와 온도 차이를 구분한다.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub name: String,
    pub factor: f64,
    pub offset: f64,
    pub dim: Dim,
    pub period: Period,
    pub affine: Affine,
    // 단위 식에서 rad/s를 인식하는 표식. 값의 Meta에는 들어가지 않는다.
    pub(crate) angular: bool,
}

impl Unit {
    pub fn linear(name: impl Into<String>, factor: f64, dim: Dim) -> Result<Self, UnitError> {
        let out = Self {
            name: name.into(),
            factor,
            offset: 0.0,
            dim,
            period: Period::None,
            affine: Affine::None,
            angular: false,
        };
        out.validate()?;
        Ok(out)
    }

    pub fn meta(&self) -> Meta {
        Meta {
            dim: self.dim.clone(),
            period: self.period,
            affine: self.affine,
        }
    }

    pub fn validate(&self) -> Result<(), UnitError> {
        if self.name.is_empty()
            || self.name.chars().any(|c| {
                c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '\u{00ad}' | '\u{200b}'..='\u{200f}'
                            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
            })
        {
            return Err(UnitError::InvalidName);
        }
        if !self.factor.is_finite()
            || self.factor <= 0.0
            || !self.offset.is_finite()
            || (self.affine != Affine::AbsTemp && self.offset != 0.0)
        {
            return Err(UnitError::InvalidFactor);
        }
        self.meta().validate()
    }

    /// 단위 식의 곱. 값의 곱은 Meta::mul을 쓴다.
    pub fn checked_mul(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.product(rhs, ScalarOp::Mul)
    }

    /// 단위 식의 나눗셈. rad/s의 Angle은 단위 식을 해소하는 이 경계에서 붙는다.
    pub fn checked_div(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.product(rhs, ScalarOp::Div)
    }

    fn product(&self, rhs: &Self, op: ScalarOp) -> Result<Self, UnitError> {
        self.validate()?;
        rhs.validate()?;
        let mut meta = match op {
            ScalarOp::Mul => self.meta().mul(&rhs.meta())?,
            ScalarOp::Div => self.meta().div(&rhs.meta())?,
        };
        if rhs.dim.is_dimensionless() {
            meta.period = scale_period(meta.period, rhs.factor, op);
        } else if op == ScalarOp::Mul && self.dim.is_dimensionless() {
            meta.period = scale_period(meta.period, self.factor, op);
        }
        if meta.dim.is_frequency()
            && meta.period == Period::None
            && (self.angular || (op == ScalarOp::Mul && rhs.angular))
        {
            meta.period = Period::Angle;
        }
        let factor = match op {
            ScalarOp::Mul => self.factor * rhs.factor,
            ScalarOp::Div => self.factor / rhs.factor,
        };
        let angular = meta.dim.is_dimensionless()
            && ((self.angular && rhs.dim.is_dimensionless() && !rhs.angular)
                || (op == ScalarOp::Mul
                    && rhs.angular
                    && self.dim.is_dimensionless()
                    && !self.angular));
        let symbol = if op == ScalarOp::Mul { '*' } else { '/' };
        let out = Self {
            name: format!("({}){symbol}({})", self.name, rhs.name),
            factor,
            offset: 0.0,
            dim: meta.dim,
            period: meta.period,
            affine: meta.affine,
            angular,
        };
        out.validate()?;
        Ok(out)
    }

    pub fn checked_pow(&self, power: Ratio<i32>) -> Result<Self, UnitError> {
        self.validate()?;
        let power = normalized(power)?;
        let meta = self.meta().pow(power)?;
        let factor = self
            .factor
            .powf(f64::from(*power.numer()) / f64::from(*power.denom()));
        let out = Self {
            name: format!("({})^({}/{})", self.name, power.numer(), power.denom()),
            factor,
            offset: 0.0,
            dim: meta.dim,
            period: meta.period,
            affine: meta.affine,
            angular: self.angular && power == Ratio::from_integer(1),
        };
        out.validate()?;
        Ok(out)
    }
}

/// 사용자 단위는 `(SI 배율, 차원)` 또는 checked 단위 식의 결과로 정의한다.
pub enum UnitDefinition {
    Linear(f64, Dim),
    Expression(Unit),
}

impl From<(f64, Dim)> for UnitDefinition {
    fn from((factor, dim): (f64, Dim)) -> Self {
        Self::Linear(factor, dim)
    }
}

impl From<Unit> for UnitDefinition {
    fn from(unit: Unit) -> Self {
        Self::Expression(unit)
    }
}

fn finite(value: f64) -> Result<f64, UnitError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(UnitError::NonFiniteValue)
    }
}

// 오프셋 상쇄로 생기는 정상적인 0과 배율 연산의 언더플로를 구분한다.
fn scaled_value(input: f64, output: f64) -> Result<f64, UnitError> {
    finite(output)?;
    if input != 0.0 && output == 0.0 {
        return Err(UnitError::Underflow);
    }
    Ok(output)
}

/// 숫자에 처음 단위를 붙이는 유일한 값 API. 반환값은 `(SI 수치, 메타)`다.
pub fn from_unit(value: f64, unit: &Unit) -> Result<(f64, Meta), UnitError> {
    unit.validate()?;
    finite(value)?;
    let scaled = scaled_value(value, value * unit.factor)?;
    let si = finite(scaled + unit.offset)?;
    let meta = unit.meta();
    meta.validate_value(si)?;
    Ok((si, meta))
}

/// SI 값의 표시 수치. 반환값을 다시 SI 값으로 취급하면 안 된다.
/// 원래 값의 affine은 유지한다. K는 offset 없는 온도 표시에도 사용한다.
pub fn to_unit(si_value: f64, meta: &Meta, unit: &Unit) -> Result<f64, UnitError> {
    unit.validate()?;
    meta.conversion(&unit.meta())?;
    meta.validate_value(si_value)?;
    let shifted = finite(si_value - unit.offset)?;
    scaled_value(shifted, shifted / unit.factor)
}

/// 단위가 붙은 외부 f64를 다른 단위의 표시 수치로 환산한다.
pub fn convert(value: f64, source: &Unit, target: &Unit) -> Result<f64, UnitError> {
    let (si, meta) = from_unit(value, source)?;
    to_unit(si, &meta, target)
}
