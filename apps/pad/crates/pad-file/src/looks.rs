//! 결과 글을 정하는 문서 설정(결과 서식·표시 단위계) — 앱(pad-app)과 내보내기(pad-cli)가 같은 글을 만들도록 한 곳에 둔다.
use crate::opjson::each_region;
use pad_core::{DisplayValue, Document, Evaluation, Section, Value};
use pad_units::{Axis, ResultFormat, UnitSystem, UnitTable};
use serde_json::Value as Json;
use std::collections::HashMap;

/// 영역의 알려진 키 `result_format`(Region.extra 안, W6-5 P2-X7a)을 읽는다(원문 JSON 객체). 영역 id → 서식 원문. 서식 검사는 쓰는 쪽(`Looks`)이 한다.
pub fn region_format_json(sections: &[Section]) -> HashMap<String, Json> {
    let mut out = HashMap::new();
    each_region(sections, &mut |_, r| {
        if r.extra.is_empty() {
            return;
        }
        let Ok(Json::Object(mut extra)) = serde_json::from_str::<Json>(&r.extra) else { return };
        if let Some(f) = extra.remove("result_format") {
            out.insert(r.id.clone(), f);
        }
    });
    out
}

/// 결과 글을 정하는 문서 설정: 결과 서식(영역별 `result_format` 이 문서 기본 `calc_options.result_format` 보다 앞선다)과 표시 단위계.
/// 값이 틀린 서식은 서식 없음으로 보인다(문서는 그대로). 단위계가 SI(기본·모르는 이름 포함)면 기존 `(SI 단위)` 글을 그대로 두되,
/// 문서 환율표가 있으면 화폐 단위 결과만 기준 화폐로 보인다(내부 값이 기준 화폐 수량이라 `$` 로 보이면 틀리다).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    doc_format: Option<ResultFormat>,
    by_region: HashMap<String, ResultFormat>,
    system: Option<UnitSystem>,
    /// SI 인데 환율표 때문에만 켜진 표시: 화폐 차원 결과에만 입힌다.
    currency_only: bool,
}

impl Looks {
    pub fn of(doc: &Document) -> Self {
        let parse = |j: &Json| Value::parse_result_format(j).ok();
        let system = pad_core::settings::display_system(doc);
        let plain_si = system.name() == "SI";
        let has_rates = pad_core::CalcOptions::parse(&doc.meta.calc_options).rates.is_some();
        Looks {
            doc_format: pad_core::settings::default_result_format(&doc.meta.calc_options).as_ref().and_then(parse),
            by_region: region_format_json(&doc.sections).iter().filter_map(|(id, j)| Some((id.clone(), parse(j)?))).collect(),
            system: (!plain_si || has_rates).then_some(system),
            currency_only: plain_si,
        }
    }

    pub fn format(&self, region: &str) -> Option<&ResultFormat> {
        self.by_region.get(region).or(self.doc_format.as_ref())
    }

    /// 표시 환산이 없는 단위 있는 스칼라 결과에 표시 단위계의 수치·단위 글을 입힌 평가. 입힐 것이 없으면 None.
    pub fn displayed(&self, e: &Evaluation, units: &UnitTable) -> Option<Evaluation> {
        let system = self.system.as_ref()?;
        let Value::Quantity { v, meta, .. } = &e.value else { return None };
        if e.display.is_some() || meta.dim.is_dimensionless() {
            return None;
        }
        if self.currency_only && meta.dim.exponents()[Axis::Currency as usize].numer() == &0 {
            return None;
        }
        // `units` 는 이 문서의 단위 표(환율표를 얹은 것) — 기준 화폐 이름을 풀려면 환율표가 있어야 한다.
        let shown = system.display(*v, meta, units).ok()?;
        Some(Evaluation { display: Some(DisplayValue { numeric: Value::number(shown.value), unit_text: shown.unit_text }), ..e.clone() })
    }
}
