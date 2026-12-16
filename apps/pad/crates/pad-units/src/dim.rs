use crate::{Ratio, UnitError};

/// 축 순서는 파일·IPC 계약 L M T Θ I N J $와 같다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Axis {
    Length,
    Mass,
    Time,
    Temperature,
    Current,
    Amount,
    LuminousIntensity,
    Currency,
}

/// 정규화된 유리수 지수. 내부 배열은 잘못된 raw Ratio의 유입을 막는다.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Dim([Ratio<i32>; 8]);

impl Default for Dim {
    fn default() -> Self {
        Self::from_integers([0; 8])
    }
}

impl Dim {
    pub fn new(exponents: [Ratio<i32>; 8]) -> Result<Self, UnitError> {
        let mut result = Self::default();
        for (dst, src) in result.0.iter_mut().zip(exponents) {
            *dst = normalized(src)?;
        }
        Ok(result)
    }

    pub fn from_integers(exponents: [i32; 8]) -> Self {
        Self(exponents.map(Ratio::from_integer))
    }

    pub fn base(axis: Axis) -> Self {
        let mut exponents = [0; 8];
        exponents[axis as usize] = 1;
        Self::from_integers(exponents)
    }

    pub fn exponents(&self) -> &[Ratio<i32>; 8] {
        &self.0
    }

    pub fn is_dimensionless(&self) -> bool {
        self.0.iter().all(|e| *e.numer() == 0)
    }

    pub fn is_frequency(&self) -> bool {
        self == &Self::from_integers([0, 0, -1, 0, 0, 0, 0, 0])
    }

    pub fn checked_mul(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.combine(rhs, 1)
    }

    pub fn checked_div(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.combine(rhs, -1)
    }

    fn combine(&self, rhs: &Self, sign: i128) -> Result<Self, UnitError> {
        let mut out = Self::default();
        for ((dst, a), b) in out.0.iter_mut().zip(&self.0).zip(&rhs.0) {
            let (an, ad) = (i128::from(*a.numer()), i128::from(*a.denom()));
            let (bn, bd) = (i128::from(*b.numer()), i128::from(*b.denom()));
            *dst = rational(an * bd + sign * bn * ad, ad * bd)?;
        }
        Ok(out)
    }

    pub fn checked_pow(&self, power: Ratio<i32>) -> Result<Self, UnitError> {
        let power = normalized(power)?;
        let mut out = Self::default();
        for (dst, e) in out.0.iter_mut().zip(&self.0) {
            *dst = rational(
                i128::from(*e.numer()) * i128::from(*power.numer()),
                i128::from(*e.denom()) * i128::from(*power.denom()),
            )?;
        }
        Ok(out)
    }
}

/// `Ratio::new`의 분모 0·i32 최솟값 패닉을 피하는 공개 진입점.
pub fn exponent(num: i32, den: i32) -> Result<Ratio<i32>, UnitError> {
    rational(i128::from(num), i128::from(den))
}

pub(crate) fn normalized(value: Ratio<i32>) -> Result<Ratio<i32>, UnitError> {
    exponent(*value.numer(), *value.denom())
}

pub(crate) fn rational(mut num: i128, mut den: i128) -> Result<Ratio<i32>, UnitError> {
    if den == 0 {
        return Err(UnitError::InvalidExponent);
    }
    if den < 0 {
        num = -num;
        den = -den;
    }
    let (mut a, mut b) = (num.abs(), den);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    // 입력은 i32끼리의 합·곱이므로 i128 중간 계산은 항상 범위 안이다.
    let num = i32::try_from(num / a).map_err(|_| UnitError::ExponentOverflow)?;
    let den = i32::try_from(den / a).map_err(|_| UnitError::ExponentOverflow)?;
    Ok(Ratio::new_raw(num, den))
}
