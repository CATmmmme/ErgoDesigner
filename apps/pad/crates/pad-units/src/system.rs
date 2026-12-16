use crate::{Affine, Axis, Compound, Dim, Meta, Period, Ratio, UnitError, UnitTable, to_unit};

/// 표시 수치와 단위 글. SI 내부 값은 바뀌지 않는다(`to_unit` 과 같은 약속: 반환 수치를 다시 SI 로 쓰지 않는다).
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub value: f64,
    pub unit_text: String,
}

/// 결과를 어떤 단위로 보일지 정하는 기본 표시 단위계(SI·USCS·CGS·사용자).
/// 축마다 기본 단위, 이름이 붙은 유도 단위(힘·압력·에너지…), 온도(절대·차이)를 가진다. 표시 단위계는 값을 바꾸지 않고 표시만 고른다.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitSystem {
    name: String,
    base: [String; 8],
    named: Vec<String>,
    abs_temp: String,
    delta_temp: String,
}

fn strings<const N: usize>(items: [&str; N]) -> [String; N] {
    items.map(String::from)
}

impl UnitSystem {
    /// SI: BIPM SI Brochure 9판 표 2(기본)·표 4(이름 붙은 유도 단위).
    pub fn si() -> Self {
        Self {
            name: "SI".into(),
            base: strings(["m", "kg", "s", "K", "A", "mol", "cd", "$"]),
            named: ["N", "Pa", "J", "W", "C", "V", "Ω", "F", "T", "H", "Wb", "S"].map(String::from).into(),
            abs_temp: "K".into(),
            delta_temp: "K".into(),
        }
    }

    /// USCS(ft·lb·s): 질량은 lb, 힘 lbf, 압력 psi, 에너지 ft·lbf, 일률 hp, 온도 °F. 계수는 NIST SP 811 B.8 `[사용자 2026-11-09]`(Mathcad 도움말 about_units 는 목록을 싣지 않음).
    pub fn uscs() -> Self {
        Self {
            name: "USCS".into(),
            base: strings(["ft", "lb", "s", "Δ°F", "A", "mol", "cd", "$"]),
            named: ["lbf", "psi", "ft·lbf", "hp"].map(String::from).into(),
            abs_temp: "°F".into(),
            delta_temp: "Δ°F".into(),
        }
    }

    /// CGS(cm·g·s): 힘 dyn, 에너지 erg, 점도 P, 동점도 St, 자속밀도 G (NIST SP 811 B.8 CGS 행).
    pub fn cgs() -> Self {
        Self {
            name: "CGS".into(),
            base: strings(["cm", "g", "s", "K", "A", "mol", "cd", "$"]),
            named: ["dyn", "erg", "P", "St", "G"].map(String::from).into(),
            abs_temp: "K".into(),
            delta_temp: "K".into(),
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        match name {
            "SI" => Some(Self::si()),
            "USCS" => Some(Self::uscs()),
            "CGS" => Some(Self::cgs()),
            _ => None,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 화폐 축을 문서 환율표의 기준 화폐 이름으로 보인다(기본은 `$`).
    pub fn with_currency(mut self, code: &str) -> Self {
        self.base[Axis::Currency as usize] = code.into();
        self
    }

    /// 사용자 단위계: `parent` 를 바탕으로 `picks`(단위 식 글, 예 `mm`·`kN`·`MPa`)를 차원별 표시 단위로 덮는다.
    /// 한 축짜리 단위는 그 축의 기본 단위가 되고, 그 밖은 같은 차원의 이름 붙은 유도 단위를 대신한다. 같은 차원을 둘 고르면 오류.
    pub fn custom(name: &str, parent: &Self, picks: &[&str], table: &UnitTable) -> Result<Self, UnitError> {
        let mut sys = parent.clone();
        sys.name = name.into();
        let mut seen: Vec<Dim> = vec![];
        for pick in picks {
            let c = Compound::parse(pick)?;
            if c.coef != 1.0 {
                return Err(UnitError::Syntax("계수가 붙은 단위는 단위계에 넣을 수 없습니다".into()));
            }
            let unit = c.resolve(table)?;
            if unit.dim.is_dimensionless() {
                return Err(UnitError::Syntax("무차원 단위는 단위계에 넣을 수 없습니다".into()));
            }
            if seen.contains(&unit.dim) {
                return Err(UnitError::DuplicateUnit((*pick).into()));
            }
            seen.push(unit.dim.clone());
            if unit.dim == Dim::base(Axis::Temperature) {
                let delta = match unit.affine {
                    Affine::AbsTemp => {
                        let delta = format!("Δ{}", unit.name);
                        table.lookup(&delta)?;
                        sys.abs_temp = unit.name.clone();
                        delta
                    }
                    Affine::Interval => unit.name.clone(),
                    Affine::None => {
                        sys.abs_temp = unit.name.clone();
                        unit.name.clone()
                    }
                };
                sys.delta_temp = delta.clone();
                sys.base[Axis::Temperature as usize] = delta;
                continue;
            }
            let single = c.coef == 1.0
                && c.factors.len() == 1
                && c.factors.first().is_some_and(|(_, e)| *e == Ratio::from_integer(1));
            let axis = unit.dim.exponents().iter().position(|e| *e.numer() != 0);
            match axis {
                Some(i) if single && unit.dim == Dim::base(AXES[i]) => sys.base[i] = c.to_string(),
                _ => {
                    sys.named.retain(|n| {
                        Compound::parse(n).and_then(|c| c.resolve(table)).map_or(true, |u| u.dim != unit.dim)
                    });
                    sys.named.push(c.to_string());
                }
            }
        }
        Ok(sys)
    }

    fn unit_for(&self, meta: &Meta, table: &UnitTable) -> Result<Compound, UnitError> {
        let dim = &meta.dim;
        if dim.is_frequency() && matches!(meta.period, Period::Cycle | Period::Angle) {
            return Compound::parse(if meta.period == Period::Cycle { "Hz" } else { "rad/s" });
        }
        if *dim == Dim::base(Axis::Temperature) {
            return Compound::parse(if meta.affine == Affine::Interval { &self.delta_temp } else { &self.abs_temp });
        }
        for text in &self.named {
            let c = Compound::parse(text)?;
            if c.resolve(table)?.dim == *dim {
                return Ok(c);
            }
        }
        let mut factors = vec![];
        for (name, e) in self.base.iter().zip(dim.exponents()) {
            if *e.numer() != 0 {
                factors.push((name.clone(), *e));
            }
        }
        Ok(Compound { coef: 1.0, factors })
    }

    /// SI 값 `si` 를 이 단위계의 단위로 바꿔 보인다. `si`·`meta` 는 그대로(표시 전용).
    pub fn display(&self, si: f64, meta: &Meta, table: &UnitTable) -> Result<Shown, UnitError> {
        meta.validate()?;
        if meta.dim.is_dimensionless() {
            return Ok(Shown { value: si, unit_text: String::new() });
        }
        let compound = self.unit_for(meta, table)?;
        let value = to_unit(si, meta, &compound.resolve(table)?)?;
        Ok(Shown { value, unit_text: compound.to_string() })
    }
}

const AXES: [Axis; 8] = [
    Axis::Length,
    Axis::Mass,
    Axis::Time,
    Axis::Temperature,
    Axis::Current,
    Axis::Amount,
    Axis::LuminousIntensity,
    Axis::Currency,
];
