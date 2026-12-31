//! 영역 종류 계약(P2-C1). 종류마다 자기 파일(`regions/<종류>.rs`)이 저장 모양·지문·이름 정의를 맡고,
//! 이 파일은 `종류::{Spec, KEYS, signature, defines, reads}` 를 부르는 분기만 둔다 — 채우기 갈래는 자기 종류 파일만 고친다.
//! math·text·selector 의 행동은 옛 분기 그대로다(지문 글, 이름 추출).
use crate::{Region, RegionBody};
use std::borrow::Cow;

pub mod analysis;
pub mod block;
pub mod calcdoc;
pub mod cite;
pub mod control;
pub mod drawing;
pub mod frozen;
pub mod image;
pub mod include;
pub mod math;
pub mod mechanism;
pub mod plot;
pub mod program;
pub mod selector;
pub mod sheet;
pub mod solve;
pub mod table;
pub mod text;
pub mod verify;

/// 파일 판 1.3 에서 새로 생긴 종류 이름(`type` 값).
pub const P2_KINDS: [&str; 8] = ["table", "image", "control", "include", "drawing", "mechanism", "verify", "block"];

/// 파일 판 1.4 에서 새로 생긴 종류 이름(`type` 값). 평가는 5단계 갈래가 채우기 전까지 unsupported.
pub const P3_KINDS: [&str; 4] = ["program", "solve", "plot", "analysis"];

/// 파일 판 1.5 에서 새로 생긴 종류 이름(`type` 값): 배포용 저장의 정적 영역(`frozen.rs`, 만들 수 있는 길은 배포용 저장뿐이라 `empty_body`·`KindOp` 에는 없다)과
/// 시트(`sheet.rs`, 칸 계산 엔진 W8-1).
pub const P5_KINDS: [&str; 2] = ["frozen", "sheet"];

/// 파일 판 1.9 에서 새로 생긴 종류 이름(`type` 값): 교재 인용(`cite.rs`, 교재 팩 설계서 S4). 계산에 들지 않는 정적 영역이라 평가 대상이 아니다.
pub const P6_KINDS: [&str; 1] = ["cite"];

/// 파일 판 1.13 에서 새로 생긴 종류 이름(`type` 값): 계산기 팩의 카드·계산서(`calcdoc.rs`, R0768). 계산에 들지 않는 정적 영역이다.
pub const P7_KINDS: [&str; 1] = ["calcdoc"];

/// 알려진 키만 JSON 값 원문으로 쥐는 본문(table 을 뺀 새 종류). 키 순서는 파일에 적힌 순서 그대로다.
/// 알려진 키 밖은 `Region.extra` 로 가므로 여기에는 `KEYS` 의 키만 들어온다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawSpec {
    pub fields: Vec<(String, String)>,
}

impl RawSpec {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// 키가 `keys` 안이고 겹치지 않으며 값이 JSON 인가.
    pub fn check(&self, keys: &[&str]) -> Result<(), String> {
        for (i, (k, v)) in self.fields.iter().enumerate() {
            if !keys.contains(&k.as_str()) {
                return Err(format!("모르는 키 '{k}'"));
            }
            if self.fields[..i].iter().any(|(p, _)| p == k) {
                return Err(format!("키 '{k}' 가 두 번 나옵니다"));
            }
            if serde_json::from_str::<serde_json::Value>(v).is_err() {
                return Err(format!("'{k}' 값이 JSON 이 아닙니다"));
            }
        }
        Ok(())
    }
}

/// 본문 통째 교체 op(역 = 이전 본문). 종류별 세부 op(표 셀 편집 등)는 그 종류 갈래가 `KindOp` 변종을 넓힌다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetSpec<S>(pub S);

/// 종류별 편집 op 묶음 — `EditOp::Kind` 가 싣는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KindOp {
    Table(SetSpec<table::Spec>),
    Image(SetSpec<image::Spec>),
    Control(SetSpec<control::Spec>),
    Include(SetSpec<include::Spec>),
    Drawing(SetSpec<drawing::Spec>),
    Mechanism(SetSpec<mechanism::Spec>),
    Verify(SetSpec<verify::Spec>),
    Block(SetSpec<block::Spec>),
    Program(SetSpec<program::Spec>),
    Solve(SetSpec<solve::Spec>),
    Plot(SetSpec<plot::Spec>),
    Analysis(SetSpec<analysis::Spec>),
    Sheet(SetSpec<sheet::Spec>),
    Cite(SetSpec<cite::Spec>),
    CalcDoc(SetSpec<calcdoc::Spec>),
}

impl KindOp {
    /// 파일·저널에 쓰는 종류 이름.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Table(_) => "table",
            Self::Image(_) => "image",
            Self::Control(_) => "control",
            Self::Include(_) => "include",
            Self::Drawing(_) => "drawing",
            Self::Mechanism(_) => "mechanism",
            Self::Verify(_) => "verify",
            Self::Block(_) => "block",
            Self::Program(_) => "program",
            Self::Solve(_) => "solve",
            Self::Plot(_) => "plot",
            Self::Analysis(_) => "analysis",
            Self::Sheet(_) => "sheet",
            Self::Cite(_) => "cite",
            Self::CalcDoc(_) => "calcdoc",
        }
    }
}

/// `type` 값. 모르는 종류는 "unknown".
pub fn name(body: &RegionBody) -> &'static str {
    match body {
        RegionBody::Math { .. } => "math",
        RegionBody::Text(_) => "text",
        RegionBody::Selector(_) => "selector",
        RegionBody::Table(_) => "table",
        RegionBody::Image(_) => "image",
        RegionBody::Control(_) => "control",
        RegionBody::Include(_) => "include",
        RegionBody::Drawing(_) => "drawing",
        RegionBody::Mechanism(_) => "mechanism",
        RegionBody::Verify(_) => "verify",
        RegionBody::Block(_) => "block",
        RegionBody::Program(_) => "program",
        RegionBody::Solve(_) => "solve",
        RegionBody::Plot(_) => "plot",
        RegionBody::Analysis(_) => "analysis",
        RegionBody::Frozen(_) => "frozen",
        RegionBody::Sheet(_) => "sheet",
        RegionBody::Cite(_) => "cite",
        RegionBody::CalcDoc(_) => "calcdoc",
        RegionBody::Unknown(_) => "unknown",
    }
}

/// P2·P3 새 종류인가(평가는 unsupported). 인용(`cite`)은 글 영역처럼 평가에서 빠진다.
pub fn is_p2(body: &RegionBody) -> bool {
    !matches!(body, RegionBody::Math { .. } | RegionBody::Text(_) | RegionBody::Selector(_) | RegionBody::Cite(_) | RegionBody::CalcDoc(_) | RegionBody::Unknown(_))
}

/// 엔진이 다시 평가할지 가르는 지문 글. 글 영역·모르는 영역은 없음(평가 대상이 아니다).
pub fn signature(body: &RegionBody) -> Option<Cow<'_, str>> {
    Some(match body {
        RegionBody::Math { source } => math::signature(source),
        RegionBody::Selector(spec) => Cow::Owned(selector::signature(spec)),
        RegionBody::Table(s) => Cow::Owned(table::signature(s)),
        RegionBody::Image(s) => Cow::Owned(image::signature(s)),
        RegionBody::Control(s) => Cow::Owned(control::signature(s)),
        RegionBody::Include(s) => Cow::Owned(include::signature(s)),
        RegionBody::Drawing(s) => Cow::Owned(drawing::signature(s)),
        RegionBody::Mechanism(s) => Cow::Owned(mechanism::signature(s)),
        RegionBody::Verify(s) => Cow::Owned(verify::signature(s)),
        RegionBody::Block(s) => Cow::Owned(block::signature(s)),
        RegionBody::Program(s) => Cow::Owned(program::signature(s)),
        RegionBody::Solve(s) => Cow::Owned(solve::signature(s)),
        RegionBody::Plot(s) => Cow::Owned(plot::signature(s)),
        RegionBody::Analysis(s) => Cow::Owned(analysis::signature(s)),
        RegionBody::Frozen(s) => Cow::Owned(frozen::signature(s)),
        RegionBody::Sheet(s) => Cow::Owned(sheet::signature(s)),
        RegionBody::Cite(s) => Cow::Owned(cite::signature(s)),
        RegionBody::CalcDoc(s) => Cow::Owned(calcdoc::signature(s)),
        RegionBody::Text(_) | RegionBody::Unknown(_) => return None,
    })
}

/// 영역이 정의하는 이름(화면 View 의 `defines`). `is_unit` 은 단위 이름인가 — 식의 사용처에서 뺀다.
pub fn defines(region: &Region, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    match &region.body {
        RegionBody::Math { source } => math::names(source, is_unit).0,
        RegionBody::Selector(_) => selector::defines(&region.id),
        RegionBody::Table(s) => table::defines(s),
        RegionBody::Image(s) => image::defines(s),
        RegionBody::Control(s) => control::defines(s),
        RegionBody::Include(s) => include::defines(s),
        RegionBody::Drawing(s) => drawing::defines(s),
        RegionBody::Mechanism(s) => mechanism::defines(s),
        RegionBody::Verify(s) => verify::defines(s),
        RegionBody::Block(s) => block::defines(s),
        RegionBody::Program(s) => program::defines(s),
        RegionBody::Solve(s) => solve::defines(s, is_unit),
        RegionBody::Plot(s) => plot::defines(s),
        RegionBody::Analysis(s) => analysis::defines(s),
        RegionBody::Frozen(s) => frozen::defines(s),
        RegionBody::Sheet(s) => sheet::defines(s),
        RegionBody::Cite(s) => cite::defines(s),
        RegionBody::CalcDoc(s) => calcdoc::defines(s),
        RegionBody::Text(_) | RegionBody::Unknown(_) => Vec::new(),
    }
}

/// 영역이 읽는 이름(화면 View 의 `reads`, 함수 호출 포함, 처음 나온 순서·중복 없음).
pub fn reads(region: &Region, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    match &region.body {
        RegionBody::Math { source } => math::names(source, is_unit).1,
        RegionBody::Selector(spec) => selector::reads(spec, is_unit),
        RegionBody::Table(s) => table::reads(s, is_unit),
        RegionBody::Image(s) => image::reads(s),
        RegionBody::Control(s) => control::reads(s),
        RegionBody::Include(s) => include::reads(s),
        RegionBody::Drawing(s) => drawing::reads(s, is_unit),
        RegionBody::Mechanism(s) => mechanism::reads(s),
        RegionBody::Verify(s) => verify::reads(s, is_unit),
        RegionBody::Block(s) => block::reads(s),
        RegionBody::Program(s) => program::reads(s),
        RegionBody::Solve(s) => solve::reads(s, is_unit),
        RegionBody::Plot(s) => plot::reads(s, is_unit),
        RegionBody::Analysis(s) => analysis::reads(s),
        RegionBody::Frozen(s) => frozen::reads(s),
        RegionBody::Sheet(s) => sheet::reads(s, is_unit),
        RegionBody::Cite(s) => cite::reads(s),
        RegionBody::CalcDoc(s) => calcdoc::reads(s),
        RegionBody::Text(_) | RegionBody::Unknown(_) => Vec::new(),
    }
}

/// 새 영역의 빈 본문(`insert_region` 이 쓴다). P2·P3 종류 이름이 아니면 None. 인용(`cite`)은 빈 본문이 없다 — `insert_region` 이 `spec` 을 함께 받아 만든다(`pad-file` opjson).
pub fn empty_body(kind: &str) -> Option<RegionBody> {
    Some(match kind {
        "table" => RegionBody::Table(table::Spec::default()),
        "image" => RegionBody::Image(RawSpec::default()),
        "control" => RegionBody::Control(RawSpec::default()),
        "include" => RegionBody::Include(RawSpec::default()),
        "drawing" => RegionBody::Drawing(RawSpec::default()),
        "mechanism" => RegionBody::Mechanism(RawSpec::default()),
        "verify" => RegionBody::Verify(RawSpec::default()),
        "block" => RegionBody::Block(RawSpec::default()),
        "program" => RegionBody::Program(RawSpec::default()),
        "solve" => RegionBody::Solve(RawSpec::default()),
        "plot" => RegionBody::Plot(RawSpec::default()),
        "sheet" => RegionBody::Sheet(RawSpec::default()),
        _ => return None,
    })
}

/// 종류 op 를 적용하고 역 op 를 돌려준다(plot 의 종류 이름 검사·해석 영역 거절은 새 편집 길 `edit::check_new_edit` 에서). 본문 종류와 op 종류가 다르거나 새 본문이 모양에 어긋나면 이유 글.
pub fn apply(body: &mut RegionBody, op: KindOp) -> Result<KindOp, String> {
    fn swap<S>(slot: &mut S, new: S, check: impl Fn(&S) -> Result<(), String>) -> Result<SetSpec<S>, String> {
        check(&new)?;
        Ok(SetSpec(std::mem::replace(slot, new)))
    }
    fn raw(keys: &'static [&'static str]) -> impl Fn(&RawSpec) -> Result<(), String> {
        move |s| s.check(keys)
    }
    Ok(match (body, op) {
        (RegionBody::Table(s), KindOp::Table(SetSpec(new))) => KindOp::Table(swap(s, new, table::Spec::check)?),
        (RegionBody::Image(s), KindOp::Image(SetSpec(new))) => KindOp::Image(swap(s, new, raw(image::KEYS))?),
        (RegionBody::Control(s), KindOp::Control(SetSpec(new))) => KindOp::Control(swap(s, new, raw(control::KEYS))?),
        (RegionBody::Include(s), KindOp::Include(SetSpec(new))) => KindOp::Include(swap(s, new, include::check_stored)?),
        (RegionBody::Drawing(s), KindOp::Drawing(SetSpec(new))) => KindOp::Drawing(swap(s, new, raw(drawing::KEYS))?),
        (RegionBody::Mechanism(s), KindOp::Mechanism(SetSpec(new))) => KindOp::Mechanism(swap(s, new, raw(mechanism::KEYS))?),
        (RegionBody::Verify(s), KindOp::Verify(SetSpec(new))) => KindOp::Verify(swap(s, new, raw(verify::KEYS))?),
        (RegionBody::Block(s), KindOp::Block(SetSpec(new))) => KindOp::Block(swap(s, new, raw(block::KEYS))?),
        (RegionBody::Program(s), KindOp::Program(SetSpec(new))) => KindOp::Program(swap(s, new, raw(program::KEYS))?),
        (RegionBody::Solve(s), KindOp::Solve(SetSpec(new))) => KindOp::Solve(swap(s, new, raw(solve::KEYS))?),
        (RegionBody::Plot(s), KindOp::Plot(SetSpec(new))) => KindOp::Plot(swap(s, new, raw(plot::KEYS))?),
        (RegionBody::Analysis(s), KindOp::Analysis(SetSpec(new))) => KindOp::Analysis(swap(s, new, raw(analysis::KEYS))?),
        (RegionBody::Sheet(s), KindOp::Sheet(SetSpec(new))) => KindOp::Sheet(swap(s, new, raw(sheet::KEYS))?),
        (RegionBody::Cite(s), KindOp::Cite(SetSpec(new))) => KindOp::Cite(swap(s, new, cite::check)?),
        (RegionBody::CalcDoc(s), KindOp::CalcDoc(SetSpec(new))) => KindOp::CalcDoc(swap(s, new, calcdoc::check)?),
        (body, op) => return Err(format!("{} 영역에 {} 편집을 적용할 수 없습니다", name(body), op.kind())),
    })
}
