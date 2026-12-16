//! 문서 설정(문서 설정 대화상자) — 단위계·계산 옵션·머리글/바닥글·결과 서식의 모양 검사와 읽기.
//! 저장 자리는 파일 판 1.3 에 이미 있는 meta 키다: `units_system`(글), `calc_options`·`header_footer`(JSON 원문), 영역의 `result_format`(영역 extra 안).
//! 문서 기본 결과 서식은 `calc_options.result_format` 에 둔다(meta 에 따로 키를 만들지 않는다). 검사는 새 편집에만 걸고, 파일에서 읽은 옛 값은 되돌릴 수 있게 그대로 둔다.
use crate::{Document, Value};
use pad_units::{CURRENCIES, RateTable, UnitSystem, UnitTable};
use serde_json::Value as Json;
use std::borrow::Cow;

/// 문서 설정 글(JSON 원문)의 바이트 상한 `[AI 제안]` — 머리글·바닥글 여섯 칸과 옵션 몇 개에 넉넉하고 문서·저널을 부풀리지 않는 값.
pub const MAX_SETTING_BYTES: usize = 16 * 1024;
/// 머리글·바닥글 한 칸의 글자 수 상한 `[AI 제안]`.
const MAX_SLOT_CHARS: usize = 200;
/// TOL·CTOL 의 허용 범위 `(0, 1]` `[AI 제안]` — Mathcad 기본 1e-3, 패드 수치 함수의 엄격한 기본 1e-12 보다 느슨한 쪽까지.
pub const TOL_MAX: f64 = 1.0;

/// `EditOp::SetDocSetting` 이 바꾸는 문서 meta 칸.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocSetting {
    /// `meta.units_system`: `SI`·`USCS`·`CGS` 중 하나(결과 표시 단위계).
    UnitsSystem,
    /// `meta.calc_options`: JSON 객체 원문 `{"tol":수,"ctol":수,"result_format":{…},"currency":{…},"custom_units":{…}}`(빈 글 = 없음). 모르는 키는 그대로 둔다.
    CalcOptions,
    /// `meta.header_footer`: JSON 객체 원문(빈 글 = 기본 머리글·바닥글). 모양은 `web/toc.js` `resolveHF`.
    HeaderFooter,
}

impl DocSetting {
    /// 파일 meta 키 이름이자 저널·편집 JSON 의 `set_<이름>` 꼴.
    pub fn name(self) -> &'static str {
        match self {
            Self::UnitsSystem => "units_system",
            Self::CalcOptions => "calc_options",
            Self::HeaderFooter => "header_footer",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::UnitsSystem, Self::CalcOptions, Self::HeaderFooter].into_iter().find(|s| s.name() == name)
    }

    /// 새 편집의 값 검사(`doc` 는 편집 직전 문서 — 사용자 단위계 이름·바뀐 키 대조용). 어긋나면 사용자에게 보일 이유.
    pub fn check(self, value: &str, doc: &Document) -> Result<(), String> {
        if value.len() > MAX_SETTING_BYTES {
            return Err(format!("{} 글이 너무 깁니다(상한 {MAX_SETTING_BYTES} 바이트)", self.name()));
        }
        match self {
            Self::UnitsSystem => check_units_system(value, &doc.meta.calc_options),
            Self::CalcOptions => check_calc_options_edit(&doc.meta.calc_options, value, &doc.meta.units_system),
            Self::HeaderFooter => check_header_footer(value),
        }
    }
}

/// 표시 단위계 이름 검사: 기본 셋(`SI`·`USCS`·`CGS`) 또는 문서 `calc_options.custom_units` 가 정한 사용자 단위계 이름.
/// 빈 글 = 파일에 단위계가 없던 문서(SI 와 같게 다룬다) — 되돌리기·저널이 그 상태로 돌아올 수 있어야 한다.
pub fn check_units_system(value: &str, calc_options: &str) -> Result<(), String> {
    if value.is_empty() || UnitSystem::by_name(value).is_some() {
        return Ok(());
    }
    let custom = object(calc_options, "").ok().flatten().and_then(|o| custom_in(&o).ok().flatten());
    if custom.is_some_and(|c| c.name == value) {
        return Ok(());
    }
    Err(format!("모르는 단위계입니다: {value} (SI·USCS·CGS 또는 문서에 정한 사용자 단위계)"))
}

fn object(raw: &str, what: &str) -> Result<Option<serde_json::Map<String, Json>>, String> {
    if raw.is_empty() {
        return Ok(None);
    }
    match serde_json::from_str::<Json>(raw) {
        Ok(Json::Object(o)) => Ok(Some(o)),
        _ => Err(format!("{what} 은 JSON 객체여야 합니다")),
    }
}

fn tol_in(o: &serde_json::Map<String, Json>, key: &str) -> Result<Option<f64>, String> {
    match o.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0 && *x <= TOL_MAX)
            .map(Some)
            .ok_or_else(|| format!("calc_options.{key} 는 0 초과 {TOL_MAX} 이하의 수여야 합니다")),
    }
}

/// 문서 환율표 `calc_options.currency`(Q-C ①, `[사용자 2026-11-08]` 환율은 문서 표에 손으로 — 인터넷 조회 없음):
/// `{"base":"KRW","rates":{"USD":1350,"JPY":9}}` — `rates` 값은 `1 화폐 = 값 × 기준 화폐`. 기준 화폐는 적지 않아도 1 이다. 없으면 None.
/// 저장 자리는 `[AI 제안]` meta `calc_options` 안의 키 — 파일 판·저널 판을 올리지 않으려고(meta `currency` 자리는 C1 의 예약으로 남겨 둔다).
fn rates_in(o: &serde_json::Map<String, Json>) -> Result<Option<RateTable>, String> {
    let Some(v) = o.get("currency").filter(|v| !v.is_null()) else { return Ok(None) };
    let bad = |why: String| format!("calc_options.currency {why}");
    let list = CURRENCIES.join("·");
    let Json::Object(c) = v else { return Err(bad("는 {base, rates} 객체여야 합니다".into())) };
    let base = c.get("base").and_then(Json::as_str).ok_or_else(|| bad(format!("의 base 는 기준 화폐 글이어야 합니다({list})")))?;
    let mut table = RateTable::new(base).map_err(|_| bad(format!("의 base {base} 는 지원하지 않는 화폐입니다({list})")))?;
    match c.get("rates") {
        None | Some(Json::Null) => {}
        Some(Json::Object(rates)) => {
            for (code, rate) in rates {
                if !CURRENCIES.contains(&code.as_str()) {
                    return Err(bad(format!("의 {code} 는 지원하지 않는 화폐입니다({list})")));
                }
                let rate = rate.as_f64().ok_or_else(|| bad(format!("의 {code} 환율은 수여야 합니다")))?;
                if code == base {
                    if rate != 1.0 {
                        return Err(bad(format!("의 기준 화폐 {base} 환율은 1 입니다(적지 않아도 됩니다)")));
                    }
                } else if !(RATE_MIN..=RATE_MAX).contains(&rate) {
                    return Err(bad(format!("의 {code} 환율은 {RATE_MIN:e} 이상 {RATE_MAX:e} 이하의 수여야 합니다(1 {code} = 값 × {base})")));
                }
                table.set(code, rate).map_err(|e| bad(format!("의 {code}: {e}")))?;
            }
        }
        Some(_) => return Err(bad("의 rates 는 {화폐: 환율} 객체여야 합니다".into())),
    }
    Ok(Some(table))
}

/// 환율 범위 `[AI 제안]` — 손으로 적는 환율의 오타(0 에 가까운 수·비정규 수)를 막고 역환산이 넘치지 않게 하는 넉넉한 값.
const RATE_MIN: f64 = 1e-9;
const RATE_MAX: f64 = 1e9;

/// 문서 사용자 단위계 `calc_options.custom_units`: `{"name":"구조","parent":"SI","picks":["mm","kN","MPa"]}` — `parent`(기본 SI)를 바탕으로
/// 차원마다 보일 단위를 고른 목록. 문서에 하나(`[AI 제안]` — 화면 칸이 하나이고 이름 하나를 `units_system` 이 고른다).
struct CustomUnits {
    name: String,
    parent: UnitSystem,
    picks: Vec<String>,
}

impl CustomUnits {
    // shortcut: 고르는 단위는 기본 단위 표에서만 찾는다(문서가 정한 사용자 단위·화폐는 못 고름), 문서 단위를 고르게 하려면 문서 단위 표를 여기 넘긴다.
    fn build(&self) -> Result<UnitSystem, String> {
        let picks: Vec<&str> = self.picks.iter().map(String::as_str).collect();
        UnitSystem::custom(&self.name, &self.parent, &picks, &UnitTable::builtin()).map_err(|e| format!("calc_options.custom_units: {e}"))
    }
}

/// 사용자 단위계 이름 글자 수·고른 단위 개수의 상한 `[AI 제안]` — 기본 단위 8축에 이름 붙은 유도 단위 몇 개면 넉넉하다.
const MAX_CUSTOM_NAME_CHARS: usize = 40;
const MAX_CUSTOM_PICKS: usize = 32;

fn custom_in(o: &serde_json::Map<String, Json>) -> Result<Option<CustomUnits>, String> {
    let Some(v) = o.get("custom_units").filter(|v| !v.is_null()) else { return Ok(None) };
    let bad = |why: &str| format!("calc_options.custom_units {why}");
    let Json::Object(c) = v else { return Err(bad("는 {name, parent, picks} 객체여야 합니다")) };
    let name = c.get("name").and_then(Json::as_str).filter(|n| !n.trim().is_empty() && n.chars().count() <= MAX_CUSTOM_NAME_CHARS);
    let name = name.ok_or_else(|| bad(&format!("의 name 은 {MAX_CUSTOM_NAME_CHARS}자 이하의 글이어야 합니다")))?;
    if matches!(name, "SI" | "USCS" | "CGS") {
        return Err(bad("의 name 은 기본 단위계 이름(SI·USCS·CGS)과 달라야 합니다"));
    }
    let parent = match c.get("parent") {
        None | Some(Json::Null) => UnitSystem::si(),
        Some(p) => p.as_str().and_then(UnitSystem::by_name).ok_or_else(|| bad("의 parent 는 SI·USCS·CGS 중 하나여야 합니다"))?,
    };
    let picks = match c.get("picks") {
        Some(Json::Array(a)) if a.len() <= MAX_CUSTOM_PICKS => a.iter().map(|p| p.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>(),
        _ => None,
    };
    let picks = picks.ok_or_else(|| bad(&format!("의 picks 는 단위 글 {MAX_CUSTOM_PICKS}개 이하의 목록이어야 합니다")))?;
    let custom = CustomUnits { name: name.into(), parent, picks };
    custom.build()?;
    Ok(Some(custom))
}

/// `calc_options` 원문 검사: 객체, `tol`·`ctol` 은 `(0, 1]` 수, `result_format` 은 결과 서식 객체, `currency` 는 환율표, `custom_units` 는 사용자 단위계.
pub fn check_calc_options(raw: &str) -> Result<(), String> {
    check_calc_options_edit("", raw, "")
}

/// 계산 옵션 편집 검사(`old` = 편집 직전 원문, `units_system` = 지금 고른 표시 단위계). [`check_calc_options`] 와 같되:
/// - `currency`·`custom_units` 는 이 편집이 그 키를 바꿀 때만 검사한다 — 예전에 모르는 키로 들어 있던 모양 다른 값이 `tol` 같은 다른 옵션 편집을 막지 않는다(지우는 편집도 통과).
/// - 지금 고른 사용자 단위계의 정의를 지우거나 이름을 바꾸는 편집은 거절한다 — `units_system` 이 없는 이름을 가리키게 되므로 먼저 단위계를 바꿔야 한다.
pub fn check_calc_options_edit(old: &str, raw: &str, units_system: &str) -> Result<(), String> {
    let o = object(raw, "계산 옵션")?.unwrap_or_default();
    let before = object(old, "").ok().flatten().unwrap_or_default();
    let changed = |key: &str| o.get(key) != before.get(key);
    tol_in(&o, "tol")?;
    tol_in(&o, "ctol")?;
    if changed("currency") {
        rates_in(&o)?;
    }
    if changed("custom_units") {
        custom_in(&o)?;
        let name_of = |m: &serde_json::Map<String, Json>| custom_in(m).ok().flatten().map(|c| c.name);
        if !units_system.is_empty() && name_of(&before).as_deref() == Some(units_system) && name_of(&o).as_deref() != Some(units_system) {
            return Err(format!("지금 쓰는 사용자 단위계 '{units_system}' 의 정의를 지우거나 이름을 바꿀 수 없습니다 — 먼저 단위계(set_units_system)를 바꾸세요"));
        }
    }
    match o.get("result_format") {
        None | Some(Json::Null) => Ok(()),
        Some(f) => Value::parse_result_format(f).map(|_| ()),
    }
}

fn check_slot(v: &Json, what: &str) -> Result<(), String> {
    let text_ok = |t: &Json| t.as_str().is_some_and(|s| s.chars().count() <= MAX_SLOT_CHARS);
    let ok = match v {
        Json::String(_) => text_ok(v),
        Json::Object(o) => ["left", "center", "right"].iter().all(|k| o.get(*k).is_none_or(text_ok)),
        _ => false,
    };
    if ok { Ok(()) } else { Err(format!("{what} 은 {MAX_SLOT_CHARS}자 이하의 글이거나 {{left, center, right}} 글 객체여야 합니다")) }
}

/// `header_footer` 원문 검사: 객체, `enabled`·`first_page_different`·`continuous` 는 참거짓, `header`·`footer`·`first.header`·`first.footer` 는 칸 모양.
pub fn check_header_footer(raw: &str) -> Result<(), String> {
    let Some(o) = object(raw, "머리글·바닥글")? else { return Ok(()) };
    for key in ["enabled", "first_page_different", "continuous"] {
        if o.get(key).is_some_and(|v| !v.is_boolean()) {
            return Err(format!("header_footer.{key} 는 참거짓이어야 합니다"));
        }
    }
    for key in ["header", "footer"] {
        o.get(key).map_or(Ok(()), |v| check_slot(v, &format!("header_footer.{key}")))?;
    }
    match o.get("first") {
        None => Ok(()),
        Some(Json::Object(f)) => {
            for key in ["header", "footer"] {
                f.get(key).map_or(Ok(()), |v| check_slot(v, &format!("header_footer.first.{key}")))?;
            }
            Ok(())
        }
        Some(_) => Err("header_footer.first 는 객체여야 합니다".into()),
    }
}

/// 영역 `result_format` 원문 검사(빈 글 = 서식 없음).
pub fn check_result_format(raw: &str) -> Result<(), String> {
    if raw.is_empty() {
        return Ok(());
    }
    if raw.len() > MAX_SETTING_BYTES {
        return Err(format!("결과 서식 글이 너무 깁니다(상한 {MAX_SETTING_BYTES} 바이트)"));
    }
    let json = serde_json::from_str::<Json>(raw).map_err(|e| format!("결과 서식이 JSON 이 아닙니다: {e}"))?;
    Value::parse_result_format(&json).map(|_| ())
}

/// 문서 계산 옵션: 엔진에 닿는 값만. 어긋난 값은 없는 것으로 읽는다(검사는 새 편집 경계 몫).
/// `rates` 는 문서 환율표 — 표에 없는 환율의 화폐 단위를 쓰면 단위 표가 오류(`MissingRate`)를 낸다(조용히 1 로 치지 않는다).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CalcOptions {
    pub tol: Option<f64>,
    pub ctol: Option<f64>,
    pub rates: Option<RateTable>,
}

impl CalcOptions {
    pub fn parse(raw: &str) -> Self {
        let Ok(Some(o)) = object(raw, "") else { return Self::default() };
        Self { tol: tol_in(&o, "tol").ok().flatten(), ctol: tol_in(&o, "ctol").ok().flatten(), rates: rates_in(&o).ok().flatten() }
    }

    /// 시스템 변수 이름(`TOL`·`CTOL`)에 문서 옵션이 주는 값. 옵션이 없으면 None — 평가기 기본값이 쓰인다.
    pub fn system_value(&self, name: &str) -> Option<f64> {
        match name {
            "TOL" => self.tol,
            "CTOL" => self.ctol,
            _ => None,
        }
    }
}

/// 문서 환율표를 얹은 단위 표(환율표가 없으면 기본 표를 그대로 빌린다). 환율표가 있는 문서의 계산·표시는 모두 이 표를 쓴다.
pub fn units_with_rates<'a>(base: &'a UnitTable, rates: Option<&RateTable>) -> Cow<'a, UnitTable> {
    let Some(rates) = rates else { return Cow::Borrowed(base) };
    let mut table = base.clone();
    // 환율표는 읽을 때 `RateTable` 로 이미 검사돼 `set_rates` 가 실패하지 않는다. 실패하면 환율 없는 표 그대로다(환율 없음 오류가 난다).
    let _ = table.set_rates(rates);
    Cow::Owned(table)
}

/// 문서의 표시 단위계: `units_system` 이름(기본 셋 또는 `custom_units`)을 풀고, 환율표가 있으면 화폐 축을 기준 화폐로 보인다.
/// 모르는 이름·어긋난 정의는 SI(문서는 어긋난 채로도 열린다).
pub fn display_system(doc: &Document) -> UnitSystem {
    let o = object(&doc.meta.calc_options, "").ok().flatten().unwrap_or_default();
    let name = doc.meta.units_system.as_str();
    let system = UnitSystem::by_name(name)
        .or_else(|| custom_in(&o).ok().flatten().filter(|c| c.name == name).and_then(|c| c.build().ok()))
        .unwrap_or_else(UnitSystem::si);
    match rates_in(&o).ok().flatten() {
        Some(r) => system.with_currency(r.base()),
        None => system,
    }
}

/// `calc_options` 원문 안의 문서 기본 결과 서식(`result_format` 객체). 없거나 모양이 어긋나면 None.
pub fn default_result_format(calc_options: &str) -> Option<Json> {
    let o = object(calc_options, "").ok().flatten()?;
    o.get("result_format").filter(|f| Value::parse_result_format(f).is_ok()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_calc_options_check_and_parse() {
        assert!(check_calc_options("").is_ok());
        assert!(check_calc_options(r#"{"tol":1e-6,"ctol":0.01,"future":[1]}"#).is_ok());
        for bad in ["[]", r#"{"tol":0}"#, r#"{"tol":-1}"#, r#"{"ctol":2}"#, r#"{"tol":"x"}"#, r#"{"result_format":{"notation":"zzz"}}"#] {
            assert!(check_calc_options(bad).is_err(), "{bad}");
        }
        let o = CalcOptions::parse(r#"{"tol":1e-6,"ctol":"x"}"#);
        assert_eq!((o.tol, o.ctol), (Some(1e-6), None));
        assert_eq!(o.system_value("TOL"), Some(1e-6));
        assert_eq!(o.system_value("ORIGIN"), None);
        assert_eq!(CalcOptions::parse("깨짐"), CalcOptions::default());
    }

    #[test]
    fn regression_header_footer_and_units_system_check() {
        assert!(check_header_footer(r#"{"header":{"left":"{title}","right":"쪽 {page}"},"footer":"{saved}","first_page_different":true,"first":{"header":""}}"#).is_ok());
        for bad in [r#"{"header":3}"#, r#"{"enabled":"x"}"#, r#"{"first":1}"#, r#"{"footer":{"left":1}}"#, "[]"] {
            assert!(check_header_footer(bad).is_err(), "{bad}");
        }
        assert!(DocSetting::UnitsSystem.check("USCS", &Document::default()).is_ok());
        assert!(DocSetting::UnitsSystem.check("MKS", &Document::default()).is_err());
        assert_eq!(DocSetting::from_name("calc_options"), Some(DocSetting::CalcOptions));
    }

    #[test]
    fn regression_default_result_format_reads_nested_key() {
        let f = default_result_format(r#"{"tol":0.01,"result_format":{"notation":"sci","digits":3}}"#);
        assert_eq!(f.and_then(|f| f["digits"].as_u64()), Some(3));
        assert!(default_result_format(r#"{"result_format":{"digits":99}}"#).is_none());
        assert!(default_result_format("").is_none());
    }
}
