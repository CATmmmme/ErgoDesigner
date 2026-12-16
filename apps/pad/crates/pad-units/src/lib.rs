//! 패드 차원·단위 표·환산(design-plan §3.3, grammar §5).
//!
//! 값 저장소는 pad-core 소유다. 여기서는 [`Meta`]만으로 연산을 검사하고,
//! [`from_unit`]으로 처음 붙인 단위를 SI 값과 메타로 바꾼다.
//! [`to_unit`]은 SI 값의 표시 수치만 반환하며 원래 메타를 바꾸지 않는다.
//! 파서 AST 순회는 호출자가 맡고 [`Unit`]의 checked 연산으로 단위 식을 조립한다.
//! 이름 조회는 `Display`를 받아 pad-parse의 `Name`과 그 첨자 경계를 그대로 쓴다.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod compound;
mod composite;
mod currency;
mod dim;
mod meta;
mod numfmt;
mod system;
mod table;
mod unit;

pub use compound::Compound;
pub use composite::{format_composite, parse_composite, split_composite};
pub use currency::{CURRENCIES, RateTable};
pub use dim::{Axis, Dim, exponent};
pub use meta::{Affine, Meta, Period, ScalarOp, scale_period};
pub use numfmt::{Notation, ResultFormat, format_number};
pub use num_rational::Ratio;
pub use system::{Shown, UnitSystem};
pub use table::{UnitTable, si_unit_text};
pub use unit::{Unit, UnitDefinition, convert, from_unit, to_unit};

/// 입력 실패는 값으로 반환해 수치 엔진으로 패닉이 전파되지 않게 한다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitError {
    DimensionMismatch,
    PeriodMismatch,
    AbsoluteTemperature,
    TemperatureKindMismatch,
    UnknownUnit(String),
    DuplicateUnit(String),
    InvalidName,
    ExponentOverflow,
    InvalidExponent,
    InvalidFactor,
    InvalidMeta,
    NonFiniteValue,
    Underflow,
    /// 단위 식 글(복합 표기·정의)의 문법 오류.
    Syntax(String),
    /// 사용자 단위 정의가 서로(또는 자기 자신을) 거쳐 돌아온다.
    CyclicDefinition(String),
    /// 지원 화폐인데 문서 환율표에 환율이 없다(Q-C).
    MissingRate(String),
}

impl std::fmt::Display for UnitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DimensionMismatch => f.write_str("차원이 서로 다릅니다"),
            Self::PeriodMismatch => {
                f.write_str("주기 표지가 다릅니다. Cycle × 2π 또는 Angle ÷ 2π로 명시 환산하세요")
            }
            Self::AbsoluteTemperature => f.write_str("허용하지 않는 절대 온도 연산입니다"),
            Self::TemperatureKindMismatch => {
                f.write_str("온도 차이(Δ°C·Δ°F)와 절대 온도(°C·°F)는 서로 환산할 수 없습니다")
            }
            Self::UnknownUnit(n) => write!(f, "모르는 단위: {n}"),
            Self::DuplicateUnit(n) => write!(f, "이미 정의된 단위: {n}"),
            Self::InvalidName => {
                f.write_str("비어 있거나 공백·제어·보이지 않는 문자가 있는 단위 이름입니다")
            }
            Self::ExponentOverflow => f.write_str("차원 지수가 Ratio<i32> 범위를 넘습니다"),
            Self::InvalidExponent => f.write_str("단위 지수의 분모는 0일 수 없습니다"),
            Self::InvalidFactor => {
                f.write_str("단위 배율은 양의 유한수, 오프셋은 유한수여야 합니다")
            }
            Self::InvalidMeta => {
                f.write_str("주기 표지는 시간 역수, 절대 온도·온도 차이는 온도 차원이어야 합니다")
            }
            Self::NonFiniteValue => f.write_str("환산 수치가 유한하지 않습니다"),
            Self::Underflow => f.write_str("단위 환산 중 0이 아닌 수치가 언더플로로 0이 됩니다"),
            Self::Syntax(m) => write!(f, "단위 식 문법 오류: {m}"),
            Self::CyclicDefinition(n) => write!(f, "사용자 단위 정의가 순환합니다: {n}"),
            Self::MissingRate(c) => write!(f, "환율표에 {c} 환율이 없습니다"),
        }
    }
}

impl std::error::Error for UnitError {}
