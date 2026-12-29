//! 편집 op JSON(`{"op":"insert_region", …}`) → `EditOp` — 앱(pad-app)과 콘솔·명령줄(pad-cli)이 같은 해석을 쓴다.
//! 삽입은 새 영역 id 를 여기서 정하고 그 id 도 돌려준다. 모양은 docs/agent-cli.md 의 op 표와 같다.
use pad_core::{Area, DocSetting, Document, EditOp, Orientation, Region, RegionBody, Section, SectionKind, SelectorEngine, SelectorSpec};
use serde_json::Value as Json;
use std::collections::HashSet;

/// 해석 실패: 기계용 `code`(`bad_ops`·`unknown_op`·`region_not_found`·`no_section`·`section_not_found`·`engine_not_found`·`tool_not_found`)와 한국어 `msg`.
#[derive(Debug)]
pub struct OpError {
    pub code: &'static str,
    pub msg: String,
}

impl From<OpError> for String {
    fn from(e: OpError) -> String {
        e.msg
    }
}

fn bad(msg: impl Into<String>) -> OpError {
    OpError { code: "bad_ops", msg: msg.into() }
}

fn fail(code: &'static str, msg: impl Into<String>) -> OpError {
    OpError { code, msg: msg.into() }
}

pub fn each_region(sections: &[Section], f: &mut impl FnMut(&Section, &Region)) {
    for s in sections {
        for r in &s.regions {
            f(s, r);
        }
        each_region(&s.children, f);
    }
}

/// 새 영역 id: `r<번호>` 중 가장 큰 번호 + 1(손으로 지은 id 와 겹치면 비켜 간다).
pub fn fresh_id(doc: &Document) -> String {
    let mut ids = HashSet::new();
    let mut top = 0_u64;
    each_region(&doc.sections, &mut |_, r| {
        if let Some(n) = r.id.strip_prefix('r').and_then(|n| n.parse::<u64>().ok()) {
            top = top.max(n);
        }
        ids.insert(r.id.clone());
    });
    let mut n = top + 1;
    while ids.contains(&format!("r{n}")) {
        n += 1;
    }
    format!("r{n}")
}

/// 읽기 좋은 영역 id 의 앞 글(보드 설계서 3.4 '읽기 좋은 id'[AI 제안], 3단계): 도구 id 에서 영문 소문자·숫자만 남기고(밑줄·점·글머리 숫자는 뺀다) 12자까지.
/// 식에서 `lmguide1.C` 로 읽히므로 식별자로 바로 쓸 수 있는 글만 만든다. 남는 글이 없으면 None → 원래 `r<번호>`.
pub fn id_stem(tool_id: &str) -> Option<String> {
    let stem: String = tool_id.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).skip_while(char::is_ascii_digit).take(12).collect();
    (!stem.is_empty()).then_some(stem)
}

/// 새 영역 id(영역 본문을 아는 쪽). 보드 문서의 셀렉터 영역은 도구 약칭 + 번호(`lmguide1`, 같은 앞 글의 가장 큰 번호 + 1),
/// 그 밖은 `fresh_id` 의 `r<번호>`. 이미 있는 `r<번호>` id 는 바꾸지 않는다(자료 식별자·옛 파일 호환).
/// 셀렉터 영역의 id 는 식에서 이름(`lmguide1.C`)이 되므로 후보는 아래 글과 겹치면 다음 번호로 비켜 간다(보드 3단계 결함 찾기 1회차 3·6):
/// 영역 id · 단위 이름 · 내장 함수 이름 · 문서 어느 영역이 정의하는 이름(식의 `:=`·표 열 이름) · 문서 어느 영역이 읽는 이름.
/// 마지막이 '끊긴 참조' 막이다 — 가장 큰 번호의 카드를 지운 뒤 같은 번호를 다시 쓰면 그 이름을 읽던 식이 말없이 새 카드에 붙는다.
pub fn fresh_id_for(doc: &Document, body: &RegionBody) -> String {
    let (RegionBody::Selector(sel), false) = (body, doc.board.is_empty()) else { return fresh_id(doc) };
    let Some(stem) = id_stem(&sel.tool_id) else { return fresh_id(doc) };
    static UNITS: std::sync::OnceLock<pad_units::UnitTable> = std::sync::OnceLock::new();
    let units = UNITS.get_or_init(pad_units::UnitTable::builtin);
    let is_unit = |n: &str| units.is_unit(n);
    let mut taken = HashSet::new();
    let mut top = 0_u64;
    each_region(&doc.sections, &mut |_, r| {
        if let Some(n) = r.id.strip_prefix(stem.as_str()).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse::<u64>().ok()) {
            top = top.max(n);
        }
        taken.insert(r.id.clone());
        for name in pad_core::regions::defines(r, &is_unit).into_iter().chain(pad_core::regions::reads(r, &is_unit)) {
            // `lmguide1.C` 는 이름 `lmguide1` 을 읽는다
            taken.extend(name.split('.').next().map(str::to_string));
            taken.insert(name);
        }
        if let pad_core::RegionBody::Math { source } = &r.body {
            // 문법 오류로 이름을 못 읽는 줄도 글자로는 그 이름을 부르고 있다
            taken.extend(source.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|t| !t.is_empty()).map(str::to_string));
        }
    });
    let mut n = top + 1;
    loop {
        let id = format!("{stem}{n}");
        if !taken.contains(&id) && !is_unit(&id) && !pad_core::is_builtin_function(&id) {
            return id;
        }
        n += 1;
    }
}

/// 영역을 넣을 자리(R0716 사용자 결정 — 모든 넣기에 적용): 고른 영역 `below` 가 문서에 있으면 그 바로 아래(같은 구역),
/// 고른 것이 없거나(`None`) 문서에 없으면(지워진 뒤 늦게 온 요청) 문서 맨 뒤(문서 순서의 마지막 영역 뒤). 영역이 하나도 없으면 첫 구역 맨 앞.
/// 돌려주는 값은 `(구역 id, InsertRegion 의 after)`. 구역이 없는 문서는 `no_section` 오류.
pub fn insertion_point(doc: &Document, below: Option<&str>) -> Result<(String, Option<String>), OpError> {
    let mut chosen = None;
    let mut last = None;
    each_region(&doc.sections, &mut |s, r| {
        if below == Some(r.id.as_str()) {
            chosen = Some((s.id.clone(), r.id.clone()));
        }
        last = Some((s.id.clone(), r.id.clone()));
    });
    if let Some((section, id)) = chosen.or(last) {
        return Ok((section, Some(id)));
    }
    let first = doc.sections.first().ok_or_else(|| fail("no_section", "영역을 넣을 구역이 없는 문서입니다"))?;
    Ok((first.id.clone(), None))
}

pub fn section_of(doc: &Document, region: &str) -> Option<String> {
    let mut found = None;
    each_region(&doc.sections, &mut |s, r| {
        if r.id == region {
            found = Some(s.id.clone());
        }
    });
    found
}

fn opt_str(op: &Json, key: &str) -> Result<Option<String>, OpError> {
    match op.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(bad(format!("편집의 '{key}' 는 문자열이나 null 이어야 합니다"))),
    }
}

fn req_str(op: &Json, key: &str) -> Result<String, OpError> {
    opt_str(op, key)?.ok_or_else(|| bad(format!("편집에 '{key}' 가 없습니다")))
}

/// 화면이 보낸 셀렉터 영역 입력 핀: `[{pin, text}]` (순서가 곧 표 순서). 핀 이름 중복은 op 적용이 거른다.
fn selector_inputs(op: &Json) -> Result<Vec<(String, String)>, OpError> {
    let Some(Json::Array(list)) = op.get("inputs") else { return Err(bad("편집의 'inputs' 는 [{pin, text}] 배열이어야 합니다")) };
    list.iter()
        .map(|i| match (i.get("pin"), i.get("text")) {
            (Some(Json::String(pin)), Some(Json::String(text))) if !pin.is_empty() => Ok((pin.clone(), text.clone())),
            _ => Err(bad("'inputs' 의 항목은 {pin: 비지 않은 글, text: 글} 이어야 합니다")),
        })
        .collect()
}

/// 셀렉터 영역의 지금 저장 필드(영역이 없거나 셀렉터가 아니면 None).
fn selector_spec<'a>(sections: &'a [Section], id: &str) -> Option<&'a SelectorSpec> {
    sections.iter().find_map(|s| {
        s.regions.iter().find_map(|r| match &r.body {
            RegionBody::Selector(spec) if r.id == id => Some(spec),
            _ => None,
        })
        .or_else(|| selector_spec(&s.children, id))
    })
}

/// 카드 입력 핀 이름(`handbook` 류 카드 도구의 `card` 핀 — 어느 카드를 보는지).
const CARD_PIN: &str = "card";

fn card_text(inputs: &[(String, String)]) -> &str {
    inputs.iter().find(|(pin, _)| pin == CARD_PIN).map_or("", |(_, text)| text.trim())
}

/// 새 셀렉터 영역: 묶인 엔진에 있는 도구여야 하고, 그 순간의 엔진 판·카탈로그 지문을 핀으로 박는다(design-plan 5절 핀 고정).
/// 입력은 비워 둔다 — 핀이 없으면 엔진이 기본값으로 계산하고, 사용자가 핀을 적으면 그때부터 그 핀이 바뀐다.
fn new_selector(tool_id: &str, engine: Option<&dyn SelectorEngine>) -> Result<RegionBody, OpError> {
    let engine = engine.ok_or_else(|| fail("engine_not_found", "셀렉터 엔진이 묶여 있지 않아 셀렉터 영역을 넣을 수 없습니다"))?;
    let pins = pad_core::current_pins(engine, tool_id).ok_or_else(|| {
        let which = engine.pack_of(tool_id).unwrap_or_else(|| "그 도구의".to_owned());
        fail("tool_not_found", format!("도구 '{tool_id}' 가 없습니다 — {which} 팩을 가져오세요"))
    })?;
    Ok(RegionBody::Selector(pad_core::SelectorSpec { tool_id: tool_id.to_owned(), pins: Some(pins), ..Default::default() }))
}

pub fn find_section<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|s| if s.id == id { Some(s) } else { find_section(&s.children, id) })
}

/// 새 구역 id: `s<번호>` 중 가장 큰 번호 + 1(손으로 지은 id 와 겹치면 비켜 간다).
pub fn fresh_section_id(doc: &Document) -> String {
    fn walk(sections: &[Section], top: &mut u64, ids: &mut HashSet<String>) {
        for s in sections {
            if let Some(n) = s.id.strip_prefix('s').and_then(|n| n.parse::<u64>().ok()) {
                *top = (*top).max(n);
            }
            ids.insert(s.id.clone());
            walk(&s.children, top, ids);
        }
    }
    let (mut top, mut ids) = (0_u64, HashSet::new());
    walk(&doc.sections, &mut top, &mut ids);
    let mut n = top + 1;
    while ids.contains(&format!("s{n}")) {
        n += 1;
    }
    format!("s{n}")
}

fn need_section<'a>(doc: &'a Document, id: &str) -> Result<&'a Section, OpError> {
    find_section(&doc.sections, id).ok_or_else(|| fail("section_not_found", format!("구역 {id}이 없습니다")))
}

/// 구역 종류: `kind`(flow·canvas·sequential·solve·hidden_if) + hidden_if 일 때 조건식 `hidden_if`. 키가 없으면 None.
fn section_kind(op: &Json) -> Result<Option<SectionKind>, OpError> {
    let Some(kind) = opt_str(op, "kind")? else { return Ok(None) };
    Ok(Some(match kind.as_str() {
        "flow" => SectionKind::Flow,
        "canvas" => SectionKind::Canvas,
        "sequential" => SectionKind::Sequential,
        "solve" => SectionKind::Solve,
        "hidden_if" => match opt_str(op, "hidden_if")? {
            Some(cond) if !cond.trim().is_empty() => SectionKind::HiddenIf(cond),
            _ => return Err(bad("hidden_if 구역에는 조건식('hidden_if')이 있어야 합니다")),
        },
        other => return Err(bad(format!("모르는 구역 종류입니다: {other}"))),
    }))
}

fn flag(op: &Json, key: &str, old: bool) -> Result<bool, OpError> {
    match op.get(key) {
        None | Some(Json::Null) => Ok(old),
        Some(Json::Bool(on)) => Ok(*on),
        Some(_) => Err(bad(format!("편집의 '{key}' 는 true/false 여야 합니다"))),
    }
}

/// 새 빈 구역(감싸기·`add_section`): id 는 주어진 것이나 새로 정하고, 이름·종류는 op 에서 읽는다.
fn new_section(doc: &Document, op: &Json) -> Result<Section, OpError> {
    let id = opt_str(op, "id")?.unwrap_or_else(|| fresh_section_id(doc));
    Ok(Section { id, name: opt_str(op, "name")?.filter(|n| !n.is_empty()), kind: section_kind(op)?.unwrap_or_default(), ..Default::default() })
}

fn section_op(doc: &Document, name: &str, op: &Json) -> Result<Option<EditOp>, OpError> {
    Ok(Some(match name {
        // 고른 영역부터 구역 끝까지를 새 구역 하나로 감싼다(엔진 규칙: 구역 끝의 연속 영역).
        "wrap_section" => {
            let first = req_str(op, "first")?;
            let section = match opt_str(op, "section")? {
                Some(s) => s,
                None => section_of(doc, &first).ok_or_else(|| fail("region_not_found", format!("영역 {first}이 없습니다")))?,
            };
            let last = match opt_str(op, "last")? {
                Some(l) => l,
                None => need_section(doc, &section)?.regions.last().map(|r| r.id.clone()).ok_or_else(|| fail("region_not_found", format!("구역 {section}에 영역이 없습니다")))?,
            };
            EditOp::WrapSection { section, first, last, wrapper: new_section(doc, op)? }
        }
        "unwrap_section" => EditOp::UnwrapSection { section: req_str(op, "section")? },
        // 빈 자식 구역을 부모 맨 끝에 더한다(부모를 통째로 바꾸는 ReplaceSection 이라 되돌리기는 부모 복구 하나).
        "add_section" => {
            let parent = match opt_str(op, "parent")? {
                Some(p) => p,
                None => doc.sections.first().map(|s| s.id.clone()).ok_or_else(|| fail("no_section", "구역을 넣을 문서 구역이 없습니다"))?,
            };
            let mut replacement = need_section(doc, &parent)?.clone();
            replacement.children.push(new_section(doc, op)?);
            EditOp::ReplaceSection { section: parent, replacement }
        }
        "set_section_name" => {
            let section = req_str(op, "section")?;
            let mut replacement = need_section(doc, &section)?.clone();
            replacement.name = Some(req_str(op, "name")?).filter(|n| !n.is_empty());
            EditOp::ReplaceSection { section, replacement }
        }
        // 켜고 끄는 키만 보낸다 — 빠진 키는 지금 값을 지킨다.
        "set_area" => {
            let section = req_str(op, "section")?;
            let old = need_section(doc, &section)?.area;
            let area = Area { collapsed: flag(op, "collapsed", old.collapsed)?, protected: flag(op, "protected", old.protected)?, calc_off: flag(op, "calc_off", old.calc_off)? };
            EditOp::SetArea { section, area }
        }
        "set_section_kind" => {
            let section = req_str(op, "section")?;
            need_section(doc, &section)?;
            EditOp::SetSectionKind { section, kind: section_kind(op)?.ok_or_else(|| bad("편집에 'kind' 가 없습니다"))? }
        }
        _ => return Ok(None),
    }))
}

/// 문서의 `calc_options` 원문(JSON 객체, 빈 글 = 없음)을 `edit` 로 고친 새 원문. 모르는 키는 그대로 두고, 다 비면 빈 글이다.
fn merge_calc_options(doc: &Document, edit: impl FnOnce(&mut serde_json::Map<String, Json>)) -> Result<String, OpError> {
    let raw = &doc.meta.calc_options;
    let mut map = match raw.as_str() {
        "" => serde_json::Map::new(),
        text => match serde_json::from_str::<Json>(text) {
            Ok(Json::Object(m)) => m,
            _ => return Err(bad("문서의 계산 옵션 원문이 JSON 객체가 아니라 합칠 수 없습니다")),
        },
    };
    edit(&mut map);
    Ok(if map.is_empty() { String::new() } else { Json::Object(map).to_string() })
}

/// 편집에 키가 있으면(null 이면 지움) 옵션 객체에 반영한다. 키가 없으면 그대로 둔다.
fn set_key(map: &mut serde_json::Map<String, Json>, key: &str, value: Option<&Json>) {
    match value {
        None => {}
        Some(Json::Null) => drop(map.remove(key)),
        Some(v) => drop(map.insert(key.to_owned(), v.clone())),
    }
}

/// 새 영역 본문: `kind`(생략 = math)에 따라 빈 본문이나 셀렉터·기구·인용 본문. `insert_region`·`add_card` 가 같이 쓴다.
fn region_body(op: &Json, engine: Option<&dyn SelectorEngine>) -> Result<RegionBody, OpError> {
    Ok(match opt_str(op, "kind")?.as_deref() {
        None | Some("math") => RegionBody::Math { source: String::new() },
        Some("text") => RegionBody::Text(String::new()),
        Some("selector") => new_selector(&req_str(op, "tool_id")?, engine)?,
        // 메커니즘북 펼쳐보기: 새 기구 영역이 도식 id(`figure`, 예 "gallery")를 지닌 채 들어간다 — 그 뒤 편집(`kind` op)과 같은 검사.
        Some("mechanism") if op.get("figure").is_some() => {
            let figure = req_str(op, "figure")?;
            if !(1..=40).contains(&figure.len()) || !figure.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
                return Err(bad("기구 figure 는 영문 소문자·숫자·밑줄 1~40자 글이어야 합니다"));
            }
            RegionBody::Mechanism(pad_core::RawSpec { fields: vec![("figure".into(), Json::String(figure).to_string())] })
        }
        // 교재 인용: 본문이 있어야 만들 수 있다(빈 인용은 없다) — `spec` 을 함께 받아 영역 하나로 넣으므로 되돌리기도 한 번이다(교재 팩 설계서 4-3).
        Some("cite") => crate::regions::cite_body(op.get("spec").unwrap_or(&Json::Null)).map_err(bad)?,
        // LM 가이드 계산 요약(R0762): cite 처럼 `spec` 을 함께 받아 한 번에 넣는다.
        Some("lmcalc") => crate::regions::lmcalc_body(op.get("spec").unwrap_or(&Json::Null)).map_err(bad)?,
        Some(other) => pad_core::regions::empty_body(other).ok_or_else(|| bad(format!("모르는 영역 종류입니다: {other}")))?,
    })
}

/// 편집(JSON)을 op 로 바꾼다. 삽입은 새 id 를 여기서 정하고 그 id 도 돌려준다.
pub fn parse_op(doc: &Document, op: &Json, engine: Option<&dyn SelectorEngine>) -> Result<(EditOp, Option<String>), OpError> {
    match req_str(op, "op")?.as_str() {
        "set_source" => Ok((EditOp::SetSource { region: req_str(op, "region")?, source: req_str(op, "source")? }, None)),
        "set_selector" => {
            let selection = match op.get("selection") {
                None | Some(Json::Null) => String::new(),
                Some(v) => v.to_string(),
            };
            let (region, inputs) = (req_str(op, "region")?, selector_inputs(op)?);
            // 카드가 다른 카드로 바뀌면 쓴 줄을 비운다 — 다른 카드의 줄이 남아 거짓 증빙이 되지 않게(선정 이유는 둔다). 한 묶음이라 되돌리기 한 번에 둘 다 돌아온다.
            let reset = selector_spec(&doc.sections, &region).filter(|cur| !cur.used.is_empty() && card_text(&cur.inputs) != card_text(&inputs)).map(|cur| cur.reason.clone());
            // 작업대 상태(파일 판 1.8): 키가 없으면 지금 값을 지키고, null 이면 지우고, 객체면 그 원문으로 바꾼다.
            let workbench = match op.get("workbench") {
                None => None,
                Some(Json::Null) => Some(String::new()),
                Some(v @ Json::Object(_)) => Some(v.to_string()),
                Some(_) => return Err(bad("편집의 'workbench' 는 객체나 null 이어야 합니다")),
            };
            let set = EditOp::SetSelector { region: region.clone(), inputs, selection, workbench };
            Ok((match reset {
                Some(reason) => EditOp::Batch { ops: vec![set, EditOp::SetSelectorEvidence { region, used: Vec::new(), reason }] },
                None => set,
            }, None))
        }
        // 쓴 줄·선정 이유 통째 교체: {"op":"set_selector_evidence","region":"r1","used":[{"table":"치수","table_index":0,"row":3,"columns":["호칭","내경"],"cells":["P10","9.8"]}],"reason":"…"} (R0685).
        // 빠진 키는 지금 값을 지킨다(`used: []` 는 비움). 줄 번호·표 순번은 0부터.
        "set_selector_evidence" => {
            let region = req_str(op, "region")?;
            let cur = selector_spec(&doc.sections, &region);
            let used = match op.get("used") {
                None => cur.map(|c| c.used.clone()).unwrap_or_default(),
                Some(v) => crate::regions::used_from_json(v).map_err(|m| bad(format!("편집의 'used' {m}")))?,
            };
            let reason = match opt_str(op, "reason")? {
                Some(r) => r,
                None => cur.map(|c| c.reason.clone()).unwrap_or_default(),
            };
            Ok((EditOp::SetSelectorEvidence { region, used, reason }, None))
        }
        "set_body" => {
            let body = req_str(op, "body")?;
            crate::check_body(&body).map_err(bad)?;
            Ok((EditOp::SetBody { region: req_str(op, "region")?, body }, None))
        }
        "set_show_steps" => match op.get("on") {
            Some(Json::Bool(on)) => Ok((EditOp::SetShowSteps { region: req_str(op, "region")?, on: *on }, None)),
            _ => Err(bad("편집의 'on' 은 true/false 여야 합니다")),
        },
        "set_hide_keywords" => match op.get("on") {
            Some(Json::Bool(on)) => Ok((EditOp::SetHideKeywords { region: req_str(op, "region")?, on: *on }, None)),
            _ => Err(bad("편집의 'on' 은 true/false 여야 합니다")),
        },
        "set_page" => {
            let name = req_str(op, "orientation")?;
            let orientation = Orientation::from_name(&name).ok_or_else(|| bad(format!("모르는 용지 방향입니다: {name}")))?;
            Ok((EditOp::SetPage { orientation }, None))
        }
        // 문서 설정(문서 설정 대화상자): {"op":"set_units_system","system":"USCS"} · {"op":"set_calc_options","tol":1e-6,"ctol":null} (있는 키만 바꾸고 null 은 지움)
        // · {"op":"set_result_format","format":{…}|null[,"region":"r1"]} (region 없으면 문서 기본) · {"op":"set_header_footer","header_footer":{…}|null} (통째 교체, null = 기본).
        "set_units_system" => Ok((EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: req_str(op, "system")? }, None)),
        "set_calc_options" => {
            // 결과 서식은 `set_result_format` 하나로만 바꾼다 — 모르는 키를 조용히 무시하지 않는다.
            if let Some(key) = op.as_object().and_then(|o| o.keys().find(|k| !matches!(k.as_str(), "op" | "tol" | "ctol"))) {
                return Err(bad(format!("set_calc_options 는 '{key}' 키를 모릅니다(tol·ctol 만 — 결과 서식은 set_result_format)")));
            }
            let merged = merge_calc_options(doc, |o| {
                for key in ["tol", "ctol"] {
                    set_key(o, key, op.get(key));
                }
            })?;
            Ok((EditOp::SetDocSetting { setting: DocSetting::CalcOptions, value: merged }, None))
        }
        // 환율표·사용자 단위계(W4-7): {"op":"set_currency","currency":{"base":"KRW","rates":{"USD":1350}}|null} · {"op":"set_custom_units","custom_units":{"name":"구조","parent":"SI","picks":["mm","kN","MPa"]}|null}
        // — 둘 다 `calc_options` 의 키 하나를 통째 바꾸는 `SetDocSetting::CalcOptions` 하나다(모양 검사는 `check_calc_options`, null 이면 지움).
        key @ ("set_currency" | "set_custom_units") => {
            let key = key.trim_start_matches("set_");
            let value = match op.get(key) {
                None => return Err(bad(format!("편집에 '{key}' 가 없습니다(객체 또는 null)"))),
                Some(v @ (Json::Null | Json::Object(_))) => v,
                Some(_) => return Err(bad(format!("편집의 '{key}' 는 객체나 null 이어야 합니다"))),
            };
            let merged = merge_calc_options(doc, |o| set_key(o, key, Some(value)))?;
            Ok((EditOp::SetDocSetting { setting: DocSetting::CalcOptions, value: merged }, None))
        }
        "set_result_format" => {
            let format = match op.get("format") {
                None => return Err(bad("편집에 'format' 이 없습니다(서식 객체 또는 null)")),
                Some(f @ (Json::Null | Json::Object(_))) => f,
                Some(_) => return Err(bad("편집의 'format' 은 서식 객체나 null 이어야 합니다")),
            };
            match opt_str(op, "region")? {
                Some(region) => Ok((EditOp::SetResultFormat { region, format: if format.is_null() { String::new() } else { format.to_string() } }, None)),
                None => {
                    let merged = merge_calc_options(doc, |o| set_key(o, "result_format", Some(format)))?;
                    Ok((EditOp::SetDocSetting { setting: DocSetting::CalcOptions, value: merged }, None))
                }
            }
        }
        "set_header_footer" => {
            let value = match op.get("header_footer") {
                None => return Err(bad("편집에 'header_footer' 가 없습니다(객체 또는 null)")),
                Some(Json::Null) => String::new(),
                Some(h @ Json::Object(_)) => h.to_string(),
                Some(_) => return Err(bad("편집의 'header_footer' 는 객체나 null 이어야 합니다")),
            };
            Ok((EditOp::SetDocSetting { setting: DocSetting::HeaderFooter, value }, None))
        }
        // 문서 스타일 원문 통째 교체: {"op":"set_styles","styles":"{…}"} (W7-10 X4b, 빈 글 = 없음).
        "set_styles" => Ok((EditOp::SetStyles { styles: req_str(op, "styles")? }, None)),
        "set_layout" => {
            let canvas = match op.get("canvas") {
                None | Some(Json::Null) => None,
                Some(c) => {
                    let n = |k: &str| c.get(k).and_then(Json::as_f64).ok_or_else(|| bad(format!("편집의 'canvas.{k}' 는 수여야 합니다")));
                    Some(pad_core::Canvas { x: n("x")?, y: n("y")?, w: n("w")?, h: n("h")? })
                }
            };
            Ok((EditOp::SetLayout { region: req_str(op, "region")?, canvas }, None))
        }
        // 영역 메모·태그 통째 교체: {"op":"set_metadata","region":"r1","tags":["검토"],"memo":"…"} (W6-8 X5).
        "set_metadata" => {
            let Some(Json::Array(raw)) = op.get("tags") else {
                return Err(bad("편집의 'tags' 는 글의 배열이어야 합니다"));
            };
            let tags = raw.iter().map(|t| t.as_str().map(str::to_owned).ok_or_else(|| bad("편집의 'tags' 는 글의 배열이어야 합니다"))).collect::<Result<Vec<_>, _>>()?;
            Ok((EditOp::SetMetadata { region: req_str(op, "region")?, tags, memo: req_str(op, "memo")? }, None))
        }
        // 종류별 본문 통째 교체: {"op":"kind","kind":"table","region":"r1","spec":{…}} (spec 모양은 View 의 `spec` 과 같다).
        "kind" => Ok((crate::kind_op_from_json(op.clone()).map_err(bad)?, None)),
        "insert_region" => {
            // 넣는 자리: `after`(그 영역 뒤, null 이면 구역 맨 앞) 또는 `below`(고른 영역 아래, 없거나 null 이면 문서 맨 뒤 — R0716 사용자 결정). 둘을 함께 줄 수 없다.
            if op.get("after").is_some() && op.get("below").is_some() {
                return Err(bad("편집의 'after' 와 'below' 는 함께 쓸 수 없습니다"));
            }
            let (below_section, after) = match op.get("below") {
                Some(_) => {
                    let (section, after) = insertion_point(doc, opt_str(op, "below")?.as_deref())?;
                    (Some(section), after)
                }
                None => (None, opt_str(op, "after")?),
            };
            let body = region_body(op, engine)?;
            let section = match (opt_str(op, "section")?.or(below_section), &after) {
                (Some(s), _) => s,
                (None, Some(a)) => section_of(doc, a).ok_or_else(|| fail("region_not_found", format!("영역 {a}이 없습니다")))?,
                (None, None) => doc.sections.first().map(|s| s.id.clone()).ok_or_else(|| fail("no_section", "영역을 넣을 구역이 없는 문서입니다"))?,
            };
            let id = fresh_id_for(doc, &body);
            let region = Region { id: id.clone(), body, ..Default::default() };
            let insert = EditOp::InsertRegion { section, after: after.clone(), region };
            // 판(보드 1단계 결함 찾기 1회차 4): `card` 를 주면 새 영역을 그 카드의 영역 줄(`after` 뒤, 카드에 없으면 끝)에 붙인다 — 영역 넣기와 카드 고치기가 한 묶음(되돌리기 한 번).
            match opt_str(op, "card")? {
                None => Ok((insert, Some(id))),
                Some(card) => Ok((EditOp::Batch { ops: vec![insert, attach_to_card(doc, &card, after.as_deref(), &id)?] }, Some(id))),
            }
        }
        // 묶음: {"op":"batch","ops":[…]} — 한 번에 적용·한 번에 되돌린다. 새 id 를 정하는 op(삽입·감싸기·구역 더하기)와 묶음은 안에 못 둔다.
        // 안쪽 op 는 앞 op 가 적용된 사본 위에서 차례로 해석한다(뒤 op 가 앞 op 를 덮지 않게). 사본 적용이 실패하면 거기서 멈추고
        // 그 op 까지만 담는다 — 같은 상태에서 같은 op 가 엔진 적용에서 똑같이 실패해 묶음 전체가 거절된다(오류 code 는 엔진 것).
        "batch" => {
            let Some(Json::Array(list)) = op.get("ops") else { return Err(bad("편집의 'ops' 는 op 배열이어야 합니다")) };
            let mut candidate = doc.clone();
            let mut ops = Vec::with_capacity(list.len());
            for inner in list {
                if matches!(req_str(inner, "op")?.as_str(), "batch" | "insert_region" | "wrap_section" | "add_section" | "add_card") {
                    return Err(bad("묶음 안에는 새 id 를 정하는 편집이나 묶음을 둘 수 없습니다"));
                }
                let (edit, _) = parse_op(&candidate, inner, engine)?;
                let applied = pad_core::apply_op(&mut candidate, edit.clone());
                match edit {
                    EditOp::Batch { ops: inner_ops } => ops.extend(inner_ops), // `delete_region` 이 보드 카드 줄 정리를 함께 낸 묶음
                    edit => ops.push(edit),
                }
                if applied.is_err() {
                    break;
                }
            }
            Ok((EditOp::Batch { ops }, None))
        }
        // 프로젝트 보드(파일 판 1.10, 보드 설계서 2.6): {"op":"board_patch","nodes":{"c1":{…}|null},"edges":{…},"imported":[…]} 또는 {"op":"board_patch","whole":{…}|null}
        // · {"op":"add_card","kind":"calc","x":40,"y":40,"width":300,"height":150,"title":"","view":{…},"regions":[{"kind":"math","source":"x := 1 m"}]} → 카드 id(`c<번호>`)를 돌려준다
        // · {"op":"remove_card","card":"c1"} — 카드와 그 영역·그 카드에 닿은 선을 한 번에 지운다(되돌리기 한 번).
        "board_patch" => {
            require_board(doc, "board_patch")?;
            Ok((EditOp::SetBoard { patch: board_patch_text(op)? }, None))
        }
        "add_card" => add_card(doc, op, engine),
        "remove_card" => remove_card(doc, op).map(|edit| (edit, None)),
        "delete_region" => Ok((delete_region(doc, &req_str(op, "region")?), None)),
        "move_region" => {
            let region = req_str(op, "region")?;
            let to_section = match opt_str(op, "to_section")? {
                Some(s) => s,
                None => section_of(doc, &region).ok_or_else(|| fail("region_not_found", format!("영역 {region}이 없습니다")))?,
            };
            Ok((EditOp::MoveRegion { region, to_section, after: opt_str(op, "after")? }, None))
        }
        other => match section_op(doc, other, op)? {
            Some(edit) => Ok((edit, None)),
            None => Err(fail("unknown_op", format!("모르는 편집입니다: {other}"))),
        },
    }
}

/// `board_patch` op → 조각 글. 키는 `nodes`·`edges`(객체), `imported`(배열), `whole`(객체나 null)뿐이고 하나는 있어야 한다.
fn board_patch_text(op: &Json) -> Result<String, OpError> {
    let mut patch = serde_json::Map::new();
    for key in ["nodes", "edges", "imported", "whole"] {
        if let Some(v) = op.get(key) {
            patch.insert(key.into(), v.clone());
        }
    }
    if patch.is_empty() {
        return Err(bad("board_patch 에는 nodes·edges·imported·whole 중 하나가 있어야 합니다"));
    }
    // type 없이 regions 만 든 노드는 카드다 — 저장 파일에는 늘 type 이 있게 채운다.
    if let Some(Json::Object(nodes)) = patch.get_mut("nodes") {
        for node in nodes.values_mut().filter(|n| crate::board::is_card(n) && n.get("type").is_none()) {
            if let Some(m) = node.as_object_mut() {
                m.insert("type".into(), "card".into());
            }
        }
    }
    if matches!(patch.get("whole"), Some(Json::Null)) {
        return Err(bad("board_patch 로 보드를 통째로 지울 수 없습니다 — 보드 파일(.odboard)은 보드가 있어야 합니다(카드는 remove_card 로 지웁니다)"));
    }
    Ok(Json::Object(patch).to_string())
}

/// 카드·보드 편집은 보드가 있는 문서(`.odboard`)에서만 한다 — 보드는 `import` 나 `new x.odboard` 로만 생긴다. 이 앱이 모르는 새 판의 보드는 고치지 않는다.
fn require_board(doc: &Document, what: &str) -> Result<(), OpError> {
    if doc.board.is_empty() {
        return Err(fail("no_board", format!("{what}: 이 문서에는 보드가 없습니다 — 보드는 `import`(옛 .odpad 가져오기)나 `new x.odboard` 로만 만듭니다")));
    }
    if let Some(v) = crate::board::newer_board(doc) {
        return Err(fail("newer_board", format!("{what}: 이 앱이 아는 것(v={})보다 새 판(v={v})의 보드라 편집하지 않습니다", crate::board::BOARD_V)));
    }
    Ok(())
}

/// 영역 삭제. 보드가 있고 그 영역을 든 카드가 있으면 카드 줄에서도 빼는 보드 조각을 한 묶음에 담는다(되돌리기 한 번 — 안 그러면 다음 열 때 고침이 뺀다).
fn delete_region(doc: &Document, region: &str) -> EditOp {
    let delete = EditOp::DeleteRegion { region: region.to_owned() };
    if doc.board.is_empty() || crate::board::newer_board(doc).is_some() {
        return delete;
    }
    let Ok(board) = board_value(doc) else { return delete };
    let Some(card) = board_items(&board, "nodes").iter().find(|n| crate::board::is_card(n) && n.get("regions").and_then(Json::as_array).is_some_and(|l| l.iter().any(|v| v.as_str() == Some(region)))) else { return delete };
    let (Some(id), mut card) = (card.get("id").and_then(Json::as_str).map(str::to_owned), card.clone()) else { return delete };
    if let Some(Json::Array(list)) = card.get_mut("regions") {
        list.retain(|v| v.as_str() != Some(region));
    }
    let patch = serde_json::json!({"nodes": {id: card}}).to_string();
    EditOp::Batch { ops: vec![delete, EditOp::SetBoard { patch }] }
}

fn board_value(doc: &Document) -> Result<serde_json::Map<String, Json>, OpError> {
    if doc.board.is_empty() {
        return Ok(serde_json::Map::new());
    }
    match serde_json::from_str::<Json>(&doc.board) {
        Ok(Json::Object(m)) => Ok(m),
        _ => Err(bad("문서의 board 가 JSON 객체가 아닙니다")),
    }
}

fn board_items<'a>(board: &'a serde_json::Map<String, Json>, key: &str) -> &'a [Json] {
    board.get(key).and_then(Json::as_array).map_or(&[], Vec::as_slice)
}

/// 새 카드·선 id: `<머리><번호>` 중 가장 큰 번호 + 1.
fn fresh_board_id(items: &[Json], head: char) -> String {
    crate::board::IdGen::new(items, head).take()
}

/// 카드 종류(보드 설계서 2.4). `group`(가져온 묶음 틀)은 가져오기만 만든다.
/// 도면(`drawing`)은 새로 못 만든다(가져오기에서 빠진 것 — 옛 파일의 도면 카드는 읽기만 한다).
pub const CARD_KINDS: [&str; 10] = ["handbook", "parts", "selector", "calc", "table", "sheet", "memo", "image", "cite", "region"];

fn add_card(doc: &Document, op: &Json, engine: Option<&dyn SelectorEngine>) -> Result<(EditOp, Option<String>), OpError> {
    require_board(doc, "add_card")?;
    let kind = req_str(op, "kind")?;
    if !CARD_KINDS.contains(&kind.as_str()) {
        return Err(bad(format!("모르는 카드 종류입니다: {kind} ({})", CARD_KINDS.join("·"))));
    }
    let board = board_value(doc)?;
    let nodes = board_items(&board, "nodes");
    let id = fresh_board_id(nodes, 'c');
    // 영역 목록: 없으면 종류가 정한 기본 영역 하나(계산·메모·표·시트·그림), 그 밖은 직접 줘야 한다.
    let specs: Vec<Json> = match op.get("regions") {
        Some(Json::Array(list)) => list.clone(),
        None | Some(Json::Null) => match kind.as_str() {
            "calc" => vec![serde_json::json!({"kind": "math"})],
            "memo" => vec![serde_json::json!({"kind": "text"})],
            "table" | "sheet" | "image" => vec![serde_json::json!({"kind": kind})],
            _ => return Err(bad(format!("{kind} 카드에는 'regions'(영역 객체 배열)가 있어야 합니다"))),
        },
        Some(_) => return Err(bad("편집의 'regions' 는 영역 객체의 배열이어야 합니다")),
    };
    let section = match opt_str(op, "section")? {
        Some(s) => s,
        None => doc.sections.iter().find(|s| s.id == "board").or(doc.sections.first()).map(|s| s.id.clone()).ok_or_else(|| fail("no_section", "영역을 넣을 구역이 없는 문서입니다"))?,
    };
    let target = need_section(doc, &section)?;
    let mut after = target.regions.last().map(|r| r.id.clone());
    let mut candidate = doc.clone();
    let mut ops = Vec::with_capacity(specs.len() + 1);
    let mut ids = Vec::with_capacity(specs.len());
    for spec in &specs {
        let mut body = region_body(spec, engine)?;
        match (&mut body, spec.get("source")) {
            (RegionBody::Math { source }, Some(Json::String(s))) => source.clone_from(s),
            (RegionBody::Selector(sel), _) if spec.get("inputs").is_some() => sel.inputs = selector_inputs(spec)?,
            _ => {}
        }
        let rid = fresh_id_for(&candidate, &body);
        let edit = EditOp::InsertRegion { section: section.clone(), after: after.clone(), region: Region { id: rid.clone(), body, ..Default::default() } };
        pad_core::apply_op(&mut candidate, edit.clone()).map_err(|e| bad(e.to_string()))?;
        ops.push(edit);
        after = Some(rid.clone());
        ids.push(Json::String(rid));
    }
    // 자리: 안 주면 맨 아래 카드 밑(없으면 왼쪽 위).
    let bottom = nodes.iter().filter_map(|n| Some(n.get("y")?.as_i64()?.saturating_add(n.get("height")?.as_i64()?))).max();
    let num = |key: &str, default: i64| match op.get(key) {
        None | Some(Json::Null) => Ok(default),
        Some(v) => v.as_i64().ok_or_else(|| bad(format!("편집의 '{key}' 는 정수여야 합니다"))),
    };
    let mut card = serde_json::Map::new();
    card.insert("id".into(), Json::String(id.clone()));
    card.insert("type".into(), "card".into());
    card.insert("kind".into(), Json::String(kind));
    card.insert("x".into(), num("x", 40)?.into());
    card.insert("y".into(), num("y", bottom.map_or(40, |b| b.saturating_add(16)))?.into());
    card.insert("width".into(), num("width", 340)?.into());
    card.insert("height".into(), num("height", 200)?.into());
    card.insert("regions".into(), Json::Array(ids));
    for key in ["title", "color"] {
        if let Some(v) = opt_str(op, key)?.filter(|v| !v.is_empty()) {
            card.insert(key.into(), Json::String(v));
        }
    }
    match op.get("view") {
        None | Some(Json::Null) => {}
        Some(v @ Json::Object(_)) => {
            card.insert("view".into(), v.clone());
        }
        Some(_) => return Err(bad("편집의 'view' 는 객체여야 합니다")),
    }
    let patch = serde_json::json!({"nodes": {id.clone(): card}}).to_string();
    ops.push(EditOp::SetBoard { patch });
    // 영역이 없으면 보드 편집 하나라 묶음이 필요 없다.
    let edit = if ops.len() == 1 { ops.remove(0) } else { EditOp::Batch { ops } };
    Ok((edit, Some(id)))
}

/// 새 카드의 기본 자리: 맨 아래 카드 밑 16(없으면 왼쪽 위 40,40) — `add_card` 가 자리를 안 받았을 때와 같다.
pub fn free_card_spot(doc: &Document) -> (i64, i64) {
    let board = board_value(doc).unwrap_or_default();
    let bottom = board_items(&board, "nodes").iter().filter_map(|n| Some(n.get("y")?.as_i64()?.saturating_add(n.get("height")?.as_i64()?))).max();
    (40, bottom.map_or(40, |b| b.saturating_add(16)))
}

/// 판에 영역 하나가 든 새 카드를 한 묶음(되돌리기 한 번)으로 넣는 편집 — csv·xlsx 가져오기가 표 카드를 만들 때 쓴다(보드 설계서 15.3).
/// 영역은 `section` 의 `after` 뒤에 들어가고 카드는 `(x, y)` 에 `size`(너비, 높이)로 놓인다. 보드가 없는 문서는 거절한다.
pub fn card_with_region(doc: &Document, kind: &str, at: (i64, i64), size: (i64, i64), section: String, after: Option<String>, region: Region) -> Result<EditOp, OpError> {
    require_board(doc, "card_with_region")?;
    if !CARD_KINDS.contains(&kind) {
        return Err(bad(format!("모르는 카드 종류입니다: {kind} ({})", CARD_KINDS.join("·"))));
    }
    let board = board_value(doc)?;
    let id = fresh_board_id(board_items(&board, "nodes"), 'c');
    let card = serde_json::json!({"id": id, "type": "card", "kind": kind, "x": at.0, "y": at.1, "width": size.0, "height": size.1, "regions": [region.id]});
    let patch = serde_json::json!({"nodes": {id: card}}).to_string();
    Ok(EditOp::Batch { ops: vec![EditOp::InsertRegion { section, after, region }, EditOp::SetBoard { patch }] })
}

/// 카드 `card` 의 영역 줄에 `id` 를 `after` 뒤(카드에 없으면 끝)에 넣은 보드 편집(카드 노드 통째 교체 — `board_patch` 와 같은 꼴).
fn attach_to_card(doc: &Document, card: &str, after: Option<&str>, id: &str) -> Result<EditOp, OpError> {
    require_board(doc, "insert_region(card)")?;
    let board = board_value(doc)?;
    let node = board_items(&board, "nodes").iter().find(|n| n.get("id").and_then(Json::as_str) == Some(card)).ok_or_else(|| fail("card_not_found", format!("카드 {card}이 없습니다")))?;
    if !crate::board::is_card(node) {
        return Err(bad(format!("{card}은 카드가 아닙니다(묶음 틀에는 영역을 붙일 수 없습니다)")));
    }
    let mut node = node.clone();
    let mut list: Vec<Json> = node.get("regions").and_then(Json::as_array).cloned().unwrap_or_default();
    let at = after.and_then(|a| list.iter().position(|r| r.as_str() == Some(a))).map_or(list.len(), |i| i + 1);
    list.insert(at, Json::String(id.to_owned()));
    if let Some(m) = node.as_object_mut() {
        m.insert("regions".into(), Json::Array(list));
    }
    Ok(EditOp::SetBoard { patch: serde_json::json!({"nodes": {card: node}}).to_string() })
}

fn remove_card(doc: &Document, op: &Json) -> Result<EditOp, OpError> {
    require_board(doc, "remove_card")?;
    let id = req_str(op, "card")?;
    let board = board_value(doc)?;
    let card = board_items(&board, "nodes").iter().find(|n| n.get("id").and_then(Json::as_str) == Some(id.as_str())).ok_or_else(|| fail("card_not_found", format!("카드 {id}이 없습니다")))?;
    if !crate::board::is_card(card) {
        return Err(bad(format!("{id}은 카드가 아닙니다(묶음 틀은 지울 수 없습니다)")));
    }
    let mut ops = Vec::new();
    for region in card.get("regions").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str) {
        if section_of(doc, region).is_some() {
            ops.push(EditOp::DeleteRegion { region: region.to_owned() });
        }
    }
    let mut edges = serde_json::Map::new();
    for e in board_items(&board, "edges") {
        let touches = ["fromNode", "toNode"].iter().any(|k| e.get(k).and_then(Json::as_str) == Some(id.as_str()));
        if let (true, Some(eid)) = (touches, e.get("id").and_then(Json::as_str)) {
            edges.insert(eid.to_owned(), Json::Null);
        }
    }
    let patch = serde_json::json!({"nodes": {id: Json::Null}, "edges": edges}).to_string();
    ops.push(EditOp::SetBoard { patch });
    Ok(if ops.len() == 1 { ops.remove(0) } else { EditOp::Batch { ops } })
}
