use crate::{Affine, CURRENCIES, Compound, Dim, Period, RateTable, Unit, UnitDefinition, UnitError};
use std::{collections::BTreeMap, fmt::Display};

/// 이름은 대소문자·첨자 경계를 보존한다. 사용자 변수의 가림은 pad-core에서 처리한다.
#[derive(Clone, Debug, Default)]
pub struct UnitTable {
    units: BTreeMap<String, Unit>,
    /// 문서 환율표의 기준 화폐 이름(없으면 `$` 가 화폐 축 기본 단위). 내부 값의 화폐 축은 이 화폐의 수량이다.
    currency: Option<String>,
}

impl UnitTable {
    pub fn lookup<N: Display + ?Sized>(&self, name: &N) -> Result<&Unit, UnitError> {
        let name = name.to_string();
        self.units.get(&name).ok_or_else(|| {
            // 환율표가 있는 문서에서 `$` 는 USD 의 별칭이다([AI 제안] 2026-11-20): USD 환율이 없으면 조용히 1 로 치지 않고 오류.
            if name == "$" {
                UnitError::MissingRate("USD($)".into())
            } else if CURRENCIES.contains(&name.as_str()) {
                UnitError::MissingRate(name)
            } else {
                UnitError::UnknownUnit(name)
            }
        })
    }

    /// 문서 환율표를 반영한다. 이전에 넣은 화폐 단위는 모두 지우고 새로 넣으므로 다시 불러도 된다(바뀐 뒤에는 호출자가 전체 재계산).
    /// 환율표가 있으면 `$` 는 USD 의 별칭이다(USD 환율이 없으면 `$` 도 환율 없음). 화폐 축의 기본 단위 글은 기준 화폐 이름이 된다.
    pub fn set_rates(&mut self, rates: &RateTable) -> Result<(), UnitError> {
        let units = rates.units()?;
        for code in CURRENCIES {
            self.units.remove(code);
        }
        self.units.remove("$");
        for unit in units {
            if unit.name == "USD" {
                self.units.insert("$".into(), Unit { name: "$".into(), ..unit.clone() });
            }
            self.units.insert(unit.name.clone(), unit);
        }
        self.currency = Some(rates.base().into());
        Ok(())
    }

    /// 화폐 축의 기본 단위 글: 환율표가 있으면 기준 화폐 이름, 없으면 `$`.
    pub fn currency_symbol(&self) -> &str {
        self.currency.as_deref().unwrap_or("$")
    }

    /// 차원을 이 표의 기본 단위로 쓴 글([`si_unit_text`], 화폐 축은 [`Self::currency_symbol`]). 무차원은 `1`.
    pub fn si_text(&self, dim: &Dim) -> String {
        si_unit_text(dim, self.currency_symbol())
    }

    /// 사용자 단위 여러 개를 한 번에 정의한다(`이름 := 단위 식 글`). 서로 참조해도 되고 순서는 상관없다.
    /// 순환(자기 자신 포함)은 [`UnitError::CyclicDefinition`]. 하나라도 실패하면 표는 그대로다.
    pub fn define_all(&mut self, defs: &[(&str, &str)]) -> Result<(), UnitError> {
        let mut parsed = BTreeMap::new();
        for (name, text) in defs {
            if self.units.contains_key(*name) || parsed.insert((*name).to_string(), Compound::parse(text)?).is_some() {
                return Err(UnitError::DuplicateUnit((*name).into()));
            }
        }
        let mut work = self.clone();
        for name in parsed.keys() {
            work.define_one(name, &parsed, &mut vec![])?;
        }
        *self = work;
        Ok(())
    }

    fn define_one(
        &mut self,
        name: &str,
        parsed: &BTreeMap<String, Compound>,
        visiting: &mut Vec<String>,
    ) -> Result<(), UnitError> {
        if self.units.contains_key(name) {
            return Ok(());
        }
        if visiting.iter().any(|v| v == name) {
            return Err(UnitError::CyclicDefinition(name.into()));
        }
        let Some(compound) = parsed.get(name) else {
            return Err(UnitError::UnknownUnit(name.into()));
        };
        visiting.push(name.into());
        for (dep, _) in &compound.factors {
            if parsed.contains_key(dep) {
                self.define_one(dep, parsed, visiting)?;
            }
        }
        let unit = compound.resolve(self)?;
        visiting.pop();
        self.define(name, UnitDefinition::Expression(unit))
    }

    /// `|name: &pad_parse::Name| table.is_unit(name)`를 to_latex·deps에 전달한다.
    pub fn is_unit<N: Display + ?Sized>(&self, name: &N) -> bool {
        self.units.contains_key(&name.to_string())
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Unit)> {
        self.units.iter().map(|(name, unit)| (name.as_str(), unit))
    }

    /// 실패하면 표를 바꾸지 않는다. 기존 이름(내장 포함)의 재정의는 오류다.
    pub fn define<N: Display, D: Into<UnitDefinition>>(
        &mut self,
        name: N,
        definition: D,
    ) -> Result<(), UnitError> {
        let name = name.to_string();
        let unit = match definition.into() {
            UnitDefinition::Linear(factor, dim) => Unit::linear(&name, factor, dim)?,
            UnitDefinition::Expression(mut unit) => {
                unit.name = name.clone();
                unit.validate()?;
                unit
            }
        };
        if self.units.contains_key(&name) {
            return Err(UnitError::DuplicateUnit(name));
        }
        self.units.insert(name, unit);
        Ok(())
    }

    /// 계수 출처를 대조한 표. 환율·rev·복합 표시 서식은 포함하지 않는다.
    pub fn builtin() -> Self {
        let mut table = Self::default();
        // BIPM SI Brochure 9판 v4.01, 표 2(기본), 표 4(22 유도 단위).
        // https://www.bipm.org/documents/20126/41483022/SI-Brochure-9-EN.pdf
        // 각 행의 1은 SI 정의에 따른 coherent 배율이다. 축 순서 L M T Θ I N J $.
        let si = [
            ("m", [1, 0, 0, 0, 0, 0, 0, 0]),
            ("kg", [0, 1, 0, 0, 0, 0, 0, 0]),
            ("s", [0, 0, 1, 0, 0, 0, 0, 0]),
            ("K", [0, 0, 0, 1, 0, 0, 0, 0]),
            ("A", [0, 0, 0, 0, 1, 0, 0, 0]),
            ("mol", [0, 0, 0, 0, 0, 1, 0, 0]),
            ("cd", [0, 0, 0, 0, 0, 0, 1, 0]),
            ("rad", [0; 8]),
            ("sr", [0; 8]),
            ("Hz", [0, 0, -1, 0, 0, 0, 0, 0]),
            ("N", [1, 1, -2, 0, 0, 0, 0, 0]),
            ("Pa", [-1, 1, -2, 0, 0, 0, 0, 0]),
            ("J", [2, 1, -2, 0, 0, 0, 0, 0]),
            ("W", [2, 1, -3, 0, 0, 0, 0, 0]),
            ("C", [0, 0, 1, 0, 1, 0, 0, 0]),
            ("V", [2, 1, -3, 0, -1, 0, 0, 0]),
            ("F", [-2, -1, 4, 0, 2, 0, 0, 0]),
            ("Ω", [2, 1, -3, 0, -2, 0, 0, 0]),
            ("S", [-2, -1, 3, 0, 2, 0, 0, 0]),
            ("Wb", [2, 1, -2, 0, -1, 0, 0, 0]),
            ("T", [0, 1, -2, 0, -1, 0, 0, 0]),
            ("H", [2, 1, -2, 0, -2, 0, 0, 0]),
            ("lm", [0, 0, 0, 0, 0, 0, 1, 0]),
            ("lx", [-2, 0, 0, 0, 0, 0, 1, 0]),
            ("Bq", [0, 0, -1, 0, 0, 0, 0, 0]),
            ("Gy", [2, 0, -2, 0, 0, 0, 0, 0]),
            ("Sv", [2, 0, -2, 0, 0, 0, 0, 0]),
            ("kat", [0, 0, -1, 0, 0, 1, 0, 0]),
        ];
        for (name, dim) in si {
            table.add(name, 1.0, dim);
        }
        // SI Brochure 9판 표 7·§3. 질량 접두는 kg 대신 g에 붙인다.
        table.add("g", 0.001, [0, 1, 0, 0, 0, 0, 0, 0]);
        // SI Brochure 9판 표 8. L = dm³, 시간 단위는 정확한 정의값.
        table.add("L", 0.001, [3, 0, 0, 0, 0, 0, 0, 0]);
        table.add("min", 60.0, [0, 0, 1, 0, 0, 0, 0, 0]);
        table.add("h", 3600.0, [0, 0, 1, 0, 0, 0, 0, 0]);
        table.add("day", 86400.0, [0, 0, 1, 0, 0, 0, 0, 0]);
        table.mark("Hz", Period::Cycle, false);
        table.mark("rad", Period::None, true);
        // SI Brochure 9판 §2.3.1, t/°C = T/K − 273.15(정확).
        table.temperature("°C", 1.0, 273.15, Affine::AbsTemp);
        table.temperature("Δ°C", 1.0, 0.0, Affine::Interval);
        // NIST SP 811 Appendix B.8, degree Fahrenheit(temperature/interval).
        // T/K = (t/°F + 459.67) * 5/9. offset은 SI = x*factor+offset 형식.
        table.temperature("°F", 5.0 / 9.0, 459.67 * (5.0 / 9.0), Affine::AbsTemp);
        table.temperature("Δ°F", 5.0 / 9.0, 0.0, Affine::Interval);
        // SI Brochure 9판 표 7. µ 정본에 μ(그리스)·u(ASCII) 철자 별칭을 더한다.
        let prefixes = [
            ("Q", 1e30),
            ("R", 1e27),
            ("Y", 1e24),
            ("Z", 1e21),
            ("E", 1e18),
            ("P", 1e15),
            ("T", 1e12),
            ("G", 1e9),
            ("M", 1e6),
            ("k", 1e3),
            ("h", 1e2),
            ("da", 1e1),
            ("d", 1e-1),
            ("c", 1e-2),
            ("m", 1e-3),
            ("µ", 1e-6),
            ("μ", 1e-6),
            ("u", 1e-6),
            ("n", 1e-9),
            ("p", 1e-12),
            ("f", 1e-15),
            ("a", 1e-18),
            ("z", 1e-21),
            ("y", 1e-24),
            ("r", 1e-27),
            ("q", 1e-30),
        ];
        let bases: Vec<Unit> = table
            .units
            .values()
            .filter(|u| {
                u.name != "kg"
                    && u.name != "min"
                    && u.name != "h"
                    && u.name != "day"
                    && !u.name.starts_with('Δ')
                    && u.affine == Affine::None
            })
            .cloned()
            .collect();
        for base in bases {
            for (prefix, scale) in prefixes {
                let name = format!("{prefix}{}", base.name);
                table.units.entry(name.clone()).or_insert_with(|| Unit {
                    name,
                    factor: base.factor * scale,
                    ..base.clone()
                });
            }
        }
        // NIST SP 811 Appendix B.8. 각 USCS 계수는 명시된 정의에서 유도한다.
        // https://www.nist.gov/pml/special-publication-811/nist-guide-si-appendix-b-conversion-factors/nist-guide-si-appendix-b8
        let length = [1, 0, 0, 0, 0, 0, 0, 0];
        let mass = [0, 1, 0, 0, 0, 0, 0, 0];
        let force = [1, 1, -2, 0, 0, 0, 0, 0];
        let pressure = [-1, 1, -2, 0, 0, 0, 0, 0];
        let energy = [2, 1, -2, 0, 0, 0, 0, 0];
        let power = [2, 1, -3, 0, 0, 0, 0, 0];
        // SI Brochure 9판 v4.01 표 8 (p.140): ha·au·eV·Da·tonne.
        // Da는 CODATA 2022 측정값(불확도 0.00000000052 × 10⁻²⁷ kg), 나머지는 정확한 정의값.
        // https://www.bipm.org/documents/20126/41483022/SI-Brochure-9-EN.pdf
        // [리더 2026-11-04] 접두 생성 뒤에 낱개로 추가하고 tonne만 제공(t 제외).
        table.add("ha", 1e4, [2, 0, 0, 0, 0, 0, 0, 0]);
        table.add("au", 149_597_870_700.0, length);
        table.add("eV", 1.602_176_634e-19, energy);
        table.add("Da", 1.660_539_068_92e-27, mass);
        table.add("tonne", 1000.0, mass);
        // NIST SP 811 B.8 각 행(정확): bar·millibar·standard atmosphere·kilogram-force,
        // watt hour·kilowatt hour·calorie_th·centipoise·centistokes.
        // cal은 thermochemical(4.184 J), IT·평균 칼로리와 구별한다.
        table.add("bar", 1e5, pressure);
        table.add("mbar", 100.0, pressure);
        table.add("atm", 101_325.0, pressure);
        table.add("kgf", 9.80665, force);
        table.add("Wh", 3600.0, energy);
        table.add("kWh", 3.6e6, energy);
        table.add("cal", 4.184, energy);
        table.add("cP", 1e-3, [-1, 1, -1, 0, 0, 0, 0, 0]);
        table.add("cSt", 1e-6, [2, 0, -1, 0, 0, 0, 0, 0]);
        // [리더 2026-11-04] U+2126 OHM SIGN·U+2206 INCREMENT의 철자 별칭.
        // Ω에 이미 생성된 접두 철자에도 같은 별칭을 준다. 새 접두 조합은 만들지 않는다.
        let ohms: Vec<Unit> = table
            .units
            .values()
            .filter(|u| u.name.ends_with('Ω'))
            .cloned()
            .collect();
        for mut unit in ohms {
            unit.name = unit.name.replace('Ω', "Ω");
            table.units.insert(unit.name.clone(), unit);
        }
        for (alias, canonical) in [("∆°C", "Δ°C"), ("∆°F", "Δ°F")] {
            if let Some(unit) = table.units.get(canonical).cloned() {
                table.units.insert(
                    alias.into(),
                    Unit {
                        name: alias.into(),
                        ..unit
                    },
                );
            }
        }
        let inch = 0.0254; // B.8 inch: 정확한 국제 인치.
        let foot = 0.3048; // B.8 foot: 정확한 국제 피트(측량 피트 아님).
        let pound = 0.45359237; // B.8 pound(avoirdupois): 정확한 질량.
        let lbf = pound * 9.80665; // B.8 standard g_n × lb: 정확한 표준 중력.
        table.add("in", inch, length);
        table.add("ft", foot, length);
        table.add("yd", 0.9144, length); // B.8 yard, 정확.
        table.add("mi", 1609.344, length); // B.8 mile, 정확.
        // NIST HB 44 (2026) App. C "Tables of U.S. Customary Units of Measurement — Units of Length": 16 1/2 ft = 1 rod, 40 rods = 1 furlong = 660 ft.
        // https://www.nist.gov/document/2026-nist-handbook-44-appendix-c-word (조회 2026-11-09). 피트는 국제 피트로 정의 [사용자 2026-11-09]
        // (SP 811 B.8 은 rod 를 측량 피트 기준 5.029 210 m 로 싣고 furlong 행이 없어 쓰지 않는다).
        table.add("rod", 16.5 * foot, length);
        table.add("furlong", 660.0 * foot, length);
        // NIST SP 811 B.8 "acceleration of free fall, standard (g_n)" 9.806 65 E+00 m/s²(정확, 조회 2026-11-09). 이름은 NIST 기호 g_n 을 따른다(g 는 그램).
        table.add("g_n", 9.80665, [1, 0, -2, 0, 0, 0, 0, 0]);
        table.add("lb", pound, mass);
        table.add("oz", pound / 16.0, mass); // B.8 ounce(avoirdupois), 1/16 lb.
        table.add("lbf", lbf, force);
        table.add("psi", lbf / (inch * inch), pressure); // B.8 lbf/in².
        table.add("ksi", 1000.0 * lbf / (inch * inch), pressure); // B.8 kip/in².
        table.add("kip", 1000.0 * lbf, force); // B.8 kip = 1000 lbf.
        table.add("slug", lbf / foot, mass); // B.8 slug = lbf·s²/ft.
        table.add("mph", 0.44704, [1, 0, -1, 0, 0, 0, 0, 0]); // B.8 mi/h, 정확.
        table.add("BTU", 1055.05585262, energy); // B.8 각주9: Btu_IT의 정확한 값.
        table.add("hp", 550.0 * foot * lbf, power); // B.8 기계 마력 550 ft·lbf/s.
        // B.8 gallon(U.S.), NIST HB44 Appendix C p.C-26: 231 in³(정확).
        // https://tsapps.nist.gov/publication/get_pdf.cfm?pub_id=958917
        table.add("gal", 0.003785411784, [3, 0, 0, 0, 0, 0, 0, 0]);
        // NIST SP 811 B.8 CGS 행: dyne·erg·poise·stokes·gauss, 모두 정확.
        table.add("dyn", 1e-5, force);
        table.add("erg", 1e-7, energy);
        table.add("P", 0.1, [-1, 1, -1, 0, 0, 0, 0, 0]);
        table.add("St", 1e-4, [2, 0, -1, 0, 0, 0, 0, 0]);
        table.add("G", 1e-4, [0, 1, -2, 0, -1, 0, 0, 0]);
        // SI Brochure 9판 표 8 degree, rad = 1은 표 4.
        table.add("deg", std::f64::consts::PI / 180.0, [0; 8]);
        table.add("°", std::f64::consts::PI / 180.0, [0; 8]);
        table.mark("deg", Period::None, true);
        table.mark("°", Period::None, true);
        // SI Brochure 9판 표 8: ′ = (1/60)°, ″ = (1/60)′ (각도 분·초, deg-min-sec 복합 표기용). arcmin·arcsec·hr 은 철자 별칭 [사용자 2026-11-09].
        for (name, factor) in [("arcmin", 60.0), ("′", 60.0), ("arcsec", 3600.0), ("″", 3600.0)] {
            table.add(name, std::f64::consts::PI / 180.0 / factor, [0; 8]);
            table.mark(name, Period::None, true);
        }
        table.add("hr", 3600.0, [0, 0, 1, 0, 0, 0, 0, 0]);
        // [사용자 2026-11-04] 정의식. Hz는 Cycle, 아래 셋은 Angle.
        let frequency = [0, 0, -1, 0, 0, 0, 0, 0];
        table.add("rpm", std::f64::consts::TAU / 60.0, frequency);
        table.add("rad/s", 1.0, frequency);
        table.add("Hza", std::f64::consts::TAU, frequency);
        for name in ["rpm", "rad/s", "Hza"] {
            table.mark(name, Period::Angle, false);
        }
        // SI Brochure 9판 §5.4.7: % = 0.01, ppm = 10⁻⁶.
        table.add("%", 0.01, [0; 8]);
        table.add("ppm", 1e-6, [0; 8]);
        // [사용자 2026-11-04] 화폐 기본축. 내장 환율은 없다.
        table.add("$", 1.0, [0, 0, 0, 0, 0, 0, 0, 1]);
        table
    }

    fn add(&mut self, name: &str, factor: f64, dim: [i32; 8]) {
        self.units.insert(
            name.into(),
            Unit {
                name: name.into(),
                factor,
                offset: 0.0,
                dim: Dim::from_integers(dim),
                period: Period::None,
                affine: Affine::None,
                angular: false,
            },
        );
    }

    fn mark(&mut self, name: &str, period: Period, angular: bool) {
        if let Some(unit) = self.units.get_mut(name) {
            unit.period = period;
            unit.angular = angular;
        }
    }

    fn temperature(&mut self, name: &str, factor: f64, offset: f64, affine: Affine) {
        self.units.insert(
            name.into(),
            Unit {
                name: name.into(),
                factor,
                offset,
                dim: Dim::from_integers([0, 0, 0, 1, 0, 0, 0, 0]),
                period: Period::None,
                affine,
                angular: false,
            },
        );
    }
}

/// 차원을 SI 기본 단위로 쓴 글(`m*kg/s^2`, 축 순서 길이·질량·시간·온도·전류·물질량·광도·화폐). 화폐 축 글은 `currency`(기본 `$`, 환율표가 있으면 기준 화폐 이름).
/// 값을 SI 로 보관하는 곳(대입 단계·값 고정·저장값·CLI 결과)이 단위 글을 내는 한 곳이다. 무차원은 `1`.
pub fn si_unit_text(dim: &Dim, currency: &str) -> String {
    let symbols = ["m", "kg", "s", "K", "A", "mol", "cd", currency];
    let part = |symbol: &str, n: i32, d: i32| match (n.unsigned_abs(), d) { // i32::MIN 도 넘치지 않게
        (1, 1) => symbol.to_owned(),
        (n, 1) => format!("{symbol}^{n}"),
        (n, d) => format!("{symbol}^({n}/{d})"),
    };
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for (symbol, e) in symbols.iter().zip(dim.exponents()) {
        let (n, d) = (*e.numer(), *e.denom());
        match n.signum() {
            1 => top.push(part(symbol, n, d)),
            -1 => bottom.push(part(symbol, n, d)),
            _ => {}
        }
    }
    let top = if top.is_empty() { "1".to_owned() } else { top.join("*") };
    match bottom.len() {
        0 => top,
        1 => format!("{top}/{}", bottom[0]),
        _ => format!("{top}/({})", bottom.join("*")),
    }
}
