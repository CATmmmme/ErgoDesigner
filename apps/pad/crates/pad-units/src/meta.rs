use crate::{Axis, Dim, Ratio, UnitError, dim::normalized};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    None,
    Cycle,
    Angle,
    /// 오염 규칙 `[리더 2026-11-08]`: 입력 중 하나라도 Cycle·Angle·Lost 면 결과는 보존 연산(표지 없는 무차원 수와의 곱·나눗셈, 같은 표지끼리의
    /// 합·뺄셈·비교·min/max, 단위 변환, 부호, abs)에서만 정해진 표지이고 그 밖은 모두 Lost 다 — 결과 차원이 무엇이든(무차원이어도).
    /// 회전수인지 각속도인지 모른다는 뜻이며, 계산·표시에서는 표지 없는 값처럼 자유지만 분당 횟수 핀은 이 값을 거절한다.
    Lost,
}

impl Period {
    /// 합·뺄셈·비교·단위 환산의 검사: Cycle 과 Angle 은 섞이면 오류, 같은 표지는 그대로, 그 밖의 섞임(표지 없음과 표지, Lost)은 Lost.
    pub fn compatible(self, rhs: Self) -> Result<Self, UnitError> {
        match (self, rhs) {
            (Self::Cycle, Self::Angle) | (Self::Angle, Self::Cycle) => Err(UnitError::PeriodMismatch),
            _ => Ok(self.merge(rhs)),
        }
    }

    /// 병합(배열 원소·min/max 인자): 같으면 그 표지, 하나라도 다르면 선택된 쪽을 짐작하지 않고 Lost.
    pub fn merge(self, rhs: Self) -> Self {
        if self == rhs { self } else { Self::Lost }
    }

    /// 표지 없는 무차원 수(순수 배율)인가.
    fn is_plain_scalar(dim: &Dim, period: Self) -> bool {
        period == Self::None && dim.is_dimensionless()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Affine {
    #[default]
    None,
    AbsTemp,
    Interval,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarOp {
    Mul,
    Div,
}

/// [사용자 2026-11-04] 곱하거나 나누는 단일 스칼라가 f64 TAU와 정확히 같을 때만 전환.
/// `2*f*π`처럼 나눈 연산을 합성해서 추측하지 않는다.
pub fn scale_period(period: Period, scalar: f64, op: ScalarOp) -> Period {
    match (period, op, scalar == std::f64::consts::TAU) {
        (Period::Cycle, ScalarOp::Mul, true) => Period::Angle,
        (Period::Angle, ScalarOp::Div, true) => Period::Cycle,
        _ => period,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub dim: Dim,
    pub period: Period,
    pub affine: Affine,
}

impl Meta {
    pub fn linear(dim: Dim) -> Self {
        Self {
            dim,
            ..Self::default()
        }
    }

    pub fn validate(&self) -> Result<(), UnitError> {
        if (!matches!(self.period, Period::None | Period::Lost) && !self.dim.is_frequency())
            || (self.affine != Affine::None && self.dim != Dim::base(Axis::Temperature))
        {
            return Err(UnitError::InvalidMeta);
        }
        Ok(())
    }

    fn compatible(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.validate()?;
        rhs.validate()?;
        if self.dim != rhs.dim {
            return Err(UnitError::DimensionMismatch);
        }
        Ok(Self {
            period: self.period.compatible(rhs.period)?,
            ..self.clone()
        })
    }

    /// `to`는 원래 affine을 보존한다. K(None)는 양쪽과 호환된다.
    pub fn conversion(&self, rhs: &Self) -> Result<Self, UnitError> {
        let out = Self { period: self.period, ..self.compatible(rhs)? }; // 환산은 값의 표지를 바꾸지 않는다
        if matches!(
            (self.affine, rhs.affine),
            (Affine::Interval, Affine::AbsTemp) | (Affine::AbsTemp, Affine::Interval)
        ) {
            return Err(UnitError::TemperatureKindMismatch);
        }
        Ok(out)
    }

    pub fn compare(&self, rhs: &Self) -> Result<(), UnitError> {
        self.compatible(rhs)?;
        if self.affine != rhs.affine
            && !matches!(
                (self.affine, rhs.affine),
                (Affine::None, Affine::AbsTemp) | (Affine::AbsTemp, Affine::None)
            )
        {
            return Err(UnitError::AbsoluteTemperature);
        }
        Ok(())
    }

    pub fn add(&self, rhs: &Self) -> Result<Self, UnitError> {
        let mut out = self.compatible(rhs)?;
        out.affine = match (self.affine, rhs.affine) {
            (Affine::AbsTemp, Affine::AbsTemp) => return Err(UnitError::AbsoluteTemperature),
            (Affine::AbsTemp, _) | (_, Affine::AbsTemp) => Affine::AbsTemp,
            (Affine::Interval, _) | (_, Affine::Interval) => Affine::Interval,
            _ => Affine::None,
        };
        Ok(out)
    }

    pub fn sub(&self, rhs: &Self) -> Result<Self, UnitError> {
        let mut out = self.compatible(rhs)?;
        out.affine = match (self.affine, rhs.affine) {
            (Affine::AbsTemp, Affine::AbsTemp) => Affine::Interval,
            (Affine::AbsTemp, _) => Affine::AbsTemp,
            (Affine::None, Affine::AbsTemp) => Affine::Interval,
            (_, Affine::AbsTemp) => return Err(UnitError::AbsoluteTemperature),
            (Affine::Interval, _) | (_, Affine::Interval) => Affine::Interval,
            (a, _) => a,
        };
        Ok(out)
    }

    fn linear_pair(&self, rhs: &Self) -> Result<(), UnitError> {
        self.validate()?;
        rhs.validate()?;
        if self.affine == Affine::AbsTemp || rhs.affine == Affine::AbsTemp {
            return Err(UnitError::AbsoluteTemperature);
        }
        Ok(())
    }

    /// [사용자 2026-11-04] SI 절대 온도는 0 K 이상. None인 K도 절대로 검사한다.
    pub fn validate_value(&self, value: f64) -> Result<(), UnitError> {
        self.validate()?;
        if !value.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        if self.dim == Dim::base(Axis::Temperature)
            && self.affine != Affine::Interval
            && value < 0.0
        {
            return Err(UnitError::AbsoluteTemperature);
        }
        Ok(())
    }

    /// 값 연산. 무차원 배율의 수치를 아는 호출자는 별도로 scale을 써야 한다.
    pub fn mul(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.linear_pair(rhs)?;
        let dim = self.dim.checked_mul(&rhs.dim)?;
        let period = if Period::is_plain_scalar(&rhs.dim, rhs.period) {
            self.period
        } else if Period::is_plain_scalar(&self.dim, self.period) {
            rhs.period
        } else if self.period == Period::None && rhs.period == Period::None {
            Period::None
        } else {
            Period::Lost
        };
        Ok(Self {
            dim,
            period,
            affine: if (self.affine == Affine::Interval && rhs.dim.is_dimensionless())
                || (rhs.affine == Affine::Interval && self.dim.is_dimensionless())
            {
                Affine::Interval
            } else {
                Affine::None
            },
        })
    }

    pub fn div(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.linear_pair(rhs)?;
        self.period.compatible(rhs.period)?; // Cycle÷Angle 은 오류
        let dim = self.dim.checked_div(&rhs.dim)?;
        Ok(Self {
            period: if Period::is_plain_scalar(&rhs.dim, rhs.period) {
                self.period
            } else if self.period == rhs.period && self.period != Period::Lost {
                Period::None // 같은 종류끼리의 비율(Cycle/Cycle·Angle/Angle)은 그냥 수, 둘 다 표지 없음도 None
            } else {
                Period::Lost
            },
            dim,
            affine: if self.affine == Affine::Interval && rhs.dim.is_dimensionless() {
                Affine::Interval
            } else {
                Affine::None
            },
        })
    }

    pub fn pow(&self, power: Ratio<i32>) -> Result<Self, UnitError> {
        self.linear_pair(&Self::default())?;
        let power = normalized(power)?;
        Ok(Self {
            dim: self.dim.checked_pow(power)?,
            period: if power == Ratio::from_integer(1) || self.period == Period::None {
                self.period
            } else {
                Period::Lost
            },
            affine: if power == Ratio::from_integer(1) {
                self.affine
            } else {
                Affine::None
            },
        })
    }

    pub fn scale(&self, scalar: f64, op: ScalarOp) -> Result<Self, UnitError> {
        self.linear_pair(&Self::default())?;
        if !scalar.is_finite() || (op == ScalarOp::Div && scalar == 0.0) {
            return Err(UnitError::NonFiniteValue);
        }
        Ok(Self {
            period: scale_period(self.period, scalar, op),
            ..self.clone()
        })
    }
}
