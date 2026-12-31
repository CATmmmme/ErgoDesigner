//! `Document` → 고정 키 순서 JSON 텍스트. 키 순서는 삽입 순서(serde_json `preserve_order`)다.
use crate::{BOARD_FORMAT_VERSION, CALCDOC_FORMAT_VERSION, CITE_FORMAT_VERSION, Error, FORMAT_VERSION, Result, WORKBENCH_FORMAT_VERSION, regions};
use pad_core::{Canvas, Document, Orientation, Region, RegionBody, Section, SectionKind};
use serde_json::{Map, Value, json};


fn invalid(at: &str, why: &str) -> Error {
    Error::Invalid { at: at.into(), why: why.into() }
}

pub(crate) fn parse_raw(raw: &str, at: &str) -> Result<Value> {
    serde_json::from_str(raw).map_err(|e| invalid(at, &format!("보관된 JSON 원문이 깨졌습니다: {e}")))
}

/// 보관된 모르는 키(객체 원문)를 알려진 키 뒤에 붙인다. 알려진 키와 겹치면 알려진 쪽이 이긴다.
pub(crate) fn append_extra(map: &mut Map<String, Value>, raw: &str, at: &str) -> Result<()> {
    if raw.is_empty() {
        return Ok(());
    }
    let Value::Object(extra) = parse_raw(raw, at)? else {
        return Err(invalid(at, "보관된 모르는 키 원문이 객체가 아닙니다"));
    };
    for (k, v) in extra {
        map.entry(k).or_insert(v);
    }
    Ok(())
}

// 한도 127단의 유래·섹션 단수 계산은 pad_core::MAX_JSON_DEPTH — 편집(pad-core edit.rs)도 같은 수로 막는다.
// 신뢰하지 않은 문서의 스택 넘침을 막으려고 읽기 한도를 풀지 않으므로 쓰기도 같은 한도로 미리 막는다.
use pad_core::MAX_JSON_DEPTH;

fn too_deep(at: &str) -> Error {
    invalid(at, &format!("섹션 중첩이 너무 깊음 (JSON 중첩 {MAX_JSON_DEPTH}단 초과라 다시 읽을 수 없음)"))
}

fn json_depth(v: &Value) -> usize {
    match v {
        Value::Array(a) => 1 + a.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(o) => 1 + o.values().map(json_depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// 작업대 상태(파일 판 1.8)를 지닌 셀렉터 영역이 있는가.
fn uses_workbench(sections: &[pad_core::Section]) -> bool {
    sections.iter().any(|s| {
        s.regions.iter().any(|r| matches!(&r.body, pad_core::RegionBody::Selector(spec) if !spec.workbench.is_empty())) || uses_workbench(&s.children)
    })
}

/// 교재 인용 영역(파일 판 1.9)이 있는가.
fn uses_cite(sections: &[pad_core::Section]) -> bool {
    sections.iter().any(|s| s.regions.iter().any(|r| matches!(r.body, pad_core::RegionBody::Cite(_))) || uses_cite(&s.children))
}

/// 계산기 카드·계산서 영역(파일 판 1.13)이 있는가.
fn uses_calcdoc(sections: &[pad_core::Section]) -> bool {
    sections.iter().any(|s| s.regions.iter().any(|r| matches!(r.body, pad_core::RegionBody::CalcDoc(_))) || uses_calcdoc(&s.children))
}

pub(crate) fn encode(doc: &Document) -> Result<String> {
    // 부 판이 더 큰 파일은 그 판을 유지한다(모르는 키를 보존해 쓰므로). 그 밖에는 현재 판으로 올린다.
    // 계산기 카드·계산서(1.13)·인용 영역(1.9)·작업대 상태(1.8)가 든 문서만 그 판으로 쓴다 — 없는 문서는 1.7 때와 저장 바이트가 같다.
    let base = if uses_calcdoc(&doc.sections) {
        CALCDOC_FORMAT_VERSION
    } else if !doc.board.is_empty() {
        BOARD_FORMAT_VERSION
    } else if uses_cite(&doc.sections) {
        CITE_FORMAT_VERSION
    } else if uses_workbench(&doc.sections) {
        WORKBENCH_FORMAT_VERSION
    } else {
        FORMAT_VERSION
    };
    let v = doc.meta.format_version;
    // 1.10 은 보드가 든 문서(`.odboard`)만 쓴다 — 보드가 없으면 1.10 표지도 내용에 맞는 판으로 내린다.
    let keep = v.0 == base.0 && v.1 > base.1 && !(v == BOARD_FORMAT_VERSION && doc.board.is_empty());
    let (major, minor) = if keep { v } else { base };

    let mut version = Map::new();
    version.insert("major".into(), json!(major));
    version.insert("minor".into(), json!(minor));
    append_extra(&mut version, &doc.meta.version_extra, "meta.format_version")?;
    let mut meta = Map::new();
    meta.insert("title".into(), json!(doc.meta.title));
    meta.insert("format_version".into(), Value::Object(version));
    meta.insert("units_system".into(), json!(doc.meta.units_system));
    let mut page = Map::new();
    // 모르는 크기·그때의 방향은 읽은 JSON 원문 그대로(원문 ""는 따옴표 두 개로 남아 빈 문자열 = A4 표지와 겹치지 않는다).
    page.insert("size".into(), if doc.meta.page_size.is_empty() { json!("A4") } else { parse_raw(&doc.meta.page_size, "meta.page.size")? });
    let keep_raw = doc.meta.orientation == Orientation::Portrait && !doc.meta.page_orientation_raw.is_empty();
    page.insert(
        "orientation".into(),
        if keep_raw { parse_raw(&doc.meta.page_orientation_raw, "meta.page.orientation")? } else { json!(doc.meta.orientation.name()) },
    );
    append_extra(&mut page, &doc.meta.page_extra, "meta.page")?;
    meta.insert("page".into(), Value::Object(page));
    // 판 1.3 meta 키(JSON 원문, 비면 쓰지 않음). 순서: units_system, page, calc_options, currency, styles, header_footer, 모르는 키.
    for (key, raw) in [
        ("calc_options", &doc.meta.calc_options),
        ("currency", &doc.meta.currency),
        ("styles", &doc.meta.styles),
        ("header_footer", &doc.meta.header_footer),
    ] {
        if !raw.is_empty() {
            meta.insert(key.into(), parse_raw(raw, &format!("meta.{key}"))?);
        }
    }
    // 배포용 저장 표지(1.5): 켰을 때만 쓴다.
    if doc.meta.protected {
        meta.insert("protected".into(), json!(true));
    }
    append_extra(&mut meta, &doc.meta.extra, "meta")?;

    let mut sections = Vec::with_capacity(doc.sections.len());
    for (i, s) in doc.sections.iter().enumerate() {
        sections.push(encode_section(s, &format!("sections[{i}]"), 0)?);
    }
    let mut root = Map::new();
    root.insert("id".into(), json!(doc.id));
    root.insert("meta".into(), Value::Object(meta));
    root.insert("sections".into(), Value::Array(sections));
    // 프로젝트 보드(1.10): 있을 때만 쓴다. 원문은 정규형이라 읽은 그대로 되쓰인다.
    if !doc.board.is_empty() {
        root.insert("board".into(), parse_raw(&doc.board, "board")?);
    }
    append_extra(&mut root, &doc.meta.root_extra, "$")?;

    let root = Value::Object(root);
    if json_depth(&root) > MAX_JSON_DEPTH {
        return Err(too_deep("$"));
    }
    let mut text = serde_json::to_string_pretty(&root).map_err(Error::Json)?;
    text.push('\n');
    Ok(text)
}

fn encode_section(s: &Section, at: &str, level: usize) -> Result<Value> {
    if 4 + 2 * level > MAX_JSON_DEPTH {
        return Err(too_deep(at));
    }
    let mut map = Map::new();
    map.insert("id".into(), json!(s.id));
    if let Some(name) = &s.name {
        map.insert("name".into(), json!(name));
    }
    let kind = match &s.kind {
        SectionKind::Flow => "flow",
        SectionKind::Canvas => "canvas",
        SectionKind::Sequential => "sequential",
        SectionKind::Solve => "solve",
        SectionKind::HiddenIf(_) => "hidden_if",
    };
    map.insert("kind".into(), json!(kind));
    if let SectionKind::HiddenIf(cond) = &s.kind {
        map.insert("hidden_if".into(), json!(cond));
    }
    let area: Map<String, Value> = [("collapsed", s.area.collapsed), ("protected", s.area.protected), ("calc_off", s.area.calc_off)]
        .into_iter()
        .filter(|(_, on)| *on)
        .map(|(key, _)| (key.to_owned(), json!(true)))
        .collect();
    if !area.is_empty() {
        map.insert("area".into(), Value::Object(area));
    }
    let mut regions = Vec::with_capacity(s.regions.len());
    for (i, r) in s.regions.iter().enumerate() {
        regions.push(encode_region(r, &format!("{at}.regions[{i}]"))?);
    }
    map.insert("regions".into(), Value::Array(regions));
    let mut children = Vec::with_capacity(s.children.len());
    for (i, c) in s.children.iter().enumerate() {
        children.push(encode_section(c, &format!("{at}.children[{i}]"), level + 1)?);
    }
    map.insert("children".into(), Value::Array(children));
    append_extra(&mut map, &s.extra, at)?;
    Ok(Value::Object(map))
}

pub(crate) fn encode_region(r: &Region, at: &str) -> Result<Value> {
    let mut map = Map::new();
    map.insert("id".into(), json!(r.id));
    if let RegionBody::Unknown(raw) = &r.body {
        let Value::Object(mut obj) = parse_raw(raw, at)? else {
            return Err(invalid(at, "모르는 영역 원문이 객체가 아닙니다"));
        };
        // 공통 필드는 모델의 현재 값이 이긴다(복제·id 변경·계산 끄기가 저장에 반영되도록).
        if obj.contains_key("id") || !r.id.is_empty() {
            obj.insert("id".into(), json!(r.id));
        }
        if obj.contains_key("calc_on") || !r.calc_on {
            obj.insert("calc_on".into(), json!(r.calc_on));
        }
        // 공통 키(tags·memo·canvas)도 원문에서 읽은 값과 달라진 것만 덮는다 — 비운 키는 지우고, 원문의 다른 키·순서는 그대로.
        let (tags, memo, canvas) = crate::decode::decode_common(&mut obj.clone());
        if r.tags != tags {
            if r.tags.is_empty() {
                obj.shift_remove("tags");
            } else {
                obj.insert("tags".into(), json!(r.tags));
            }
        }
        if r.memo != memo {
            if r.memo.is_empty() {
                obj.shift_remove("memo");
            } else {
                obj.insert("memo".into(), json!(r.memo));
            }
        }
        if r.canvas != canvas {
            match &r.canvas {
                None => {
                    obj.shift_remove("canvas");
                }
                Some(c) => {
                    obj.insert("canvas".into(), canvas_value(c, at)?);
                }
            }
        }
        return Ok(Value::Object(obj));
    }
    map.insert("type".into(), json!(pad_core::regions::name(&r.body)));
    map.insert("calc_on".into(), json!(r.calc_on));
    // 켰을 때만 쓴다 — 끈 문서는 1.1 과 같은 모양으로 남는다(design-plan 2.2: 새 키만 더함).
    if r.show_steps && matches!(r.body, RegionBody::Math { .. }) {
        map.insert("show_steps".into(), json!(true));
    }
    // 켰을 때만 쓴다(1.4). 읽을 때 `show` 가 이 모양 하나일 때만 가져오므로 `extra` 에 같은 키가 겹치지 않는다.
    if r.hide_keywords && matches!(r.body, RegionBody::Math { .. }) {
        map.insert("show".into(), json!({"keywords": false}));
    }
    regions::encode(&r.body, &mut map, at)?;
    // 공통 키(1.3): 비면 쓰지 않아 1.2 문서는 바이트 그대로다.
    if !r.tags.is_empty() {
        map.insert("tags".into(), json!(r.tags));
    }
    if !r.memo.is_empty() {
        map.insert("memo".into(), json!(r.memo));
    }
    if let Some(c) = &r.canvas {
        map.insert("canvas".into(), canvas_value(c, at)?);
    }
    append_extra(&mut map, &r.extra, at)?;
    Ok(Value::Object(map))
}

/// `{x,y,w,h}`. 정수로 떨어지는 값은 정수로 쓴다(`10` 이 `10.0` 으로 바뀌지 않게). 유한하지 않으면 오류.
fn canvas_value(c: &Canvas, at: &str) -> Result<Value> {
    if !c.is_valid() {
        return Err(invalid(&format!("{at}.canvas"), "배치 좌표가 유한한 수가 아니거나 폭·높이가 음수입니다"));
    }
    let num = |v: f64| if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) };
    Ok(json!({"x": num(c.x), "y": num(c.y), "w": num(c.w), "h": num(c.h)}))
}
