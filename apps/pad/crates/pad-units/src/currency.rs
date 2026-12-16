use crate::{Axis, Dim, Unit, UnitError};
use std::collections::BTreeMap;

/// 지원 화폐 `[사용자 2026-11-08, note-0371 Q-C ①]` 계획서 4절 권장안(KRW·USD·EUR·JPY). 환율은 문서 표에 손으로 적고 인터넷 조회는 없다.
pub const CURRENCIES: [&str; 4] = ["KRW", "USD", "EUR", "JPY"];

/// 문서 환율표: `기준 화폐 1 단위당` 각 화폐 1 단위의 값. 기준 화폐는 환율 1 로 항상 들어 있고, 내부 SI 값(화폐 축)은 기준 화폐 수량이다.
/// 환율이 없는 지원 화폐는 표에 들어가지 않으며, 그 이름을 쓰면 [`UnitError::MissingRate`].
#[derive(Clone, Debug, PartialEq)]
pub struct RateTable {
    base: String,
    /// 1 화폐 = 값 × 기준 화폐.
    rates: BTreeMap<String, f64>,
}

fn supported(code: &str) -> Result<(), UnitError> {
    if CURRENCIES.contains(&code) { Ok(()) } else { Err(UnitError::UnknownUnit(code.into())) }
}

impl RateTable {
    pub fn new(base: &str) -> Result<Self, UnitError> {
        supported(base)?;
        Ok(Self { base: base.into(), rates: BTreeMap::from([(base.into(), 1.0)]) })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// `1 code = per_base × 기준 화폐`. 양의 유한수만 받는다. 기준 화폐의 환율은 바꿀 수 없다.
    pub fn set(&mut self, code: &str, per_base: f64) -> Result<(), UnitError> {
        supported(code)?;
        if !per_base.is_finite() || per_base <= 0.0 || (code == self.base && per_base != 1.0) {
            return Err(UnitError::InvalidFactor);
        }
        self.rates.insert(code.into(), per_base);
        Ok(())
    }

    pub fn rate(&self, code: &str) -> Option<f64> {
        self.rates.get(code).copied()
    }

    /// 표에 있는 화폐를 단위로 만든다(화폐 축 배율).
    pub(crate) fn units(&self) -> Result<Vec<Unit>, UnitError> {
        let dim = Dim::base(Axis::Currency);
        self.rates.iter().map(|(code, rate)| Unit::linear(code, *rate, dim.clone())).collect()
    }
}
