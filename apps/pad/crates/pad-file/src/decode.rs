//! JSON `Value` → `Document`. 모르는 키·영역은 원문으로 보관하고 경고한다.
use crate::{CALCDOC_FORMAT_VERSION, Error, FORMAT_VERSION, Result, Warning, regions};
use pad_core::{Area, Canvas, DocMeta, Document, Orientation, Region, RegionBody, Section, SectionKind};
use serde_json::{Map, Value};
use std::cmp::Ordering;

pub(crate) fn invalid(at: &str, why: &str) -> Error {
    Error::Invalid { at: at.into(), why: why.into() }
}

/// 키를 떼어 문자열로 돌려준다. 없거나 null 이면 `None`, 다른 형이면 오류.
pub(crate) fn take_str(map: &mut Map<String, Value>, key: &str, at: &str) -> Result<Option<String>> {
    match map.shift_remove(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(invalid(&format!("{at}.{key}"), "문자열이어야 합니다")),
    }
}

fn take_array(map: &mut Map<String, Value>, key: &str, at: &str) -> Result<Vec<Value>> {
    match map.shift_remove(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(invalid(&format!("{at}.{key}"), "배열이어야 합니다")),
    }
}

fn take_object(map: &mut Map<String, Value>, key: &str, at: &str) -> Result<Map<String, Value>> {
    match map.shift_remove(key) {
        Some(Value::Object(o)) => Ok(o),
        _ => Err(invalid(&format!("{at}.{key}"), "객체가 있어야 합니다")),
    }
}

fn as_object(v: Value, at: &str) -> Result<Map<String, Value>> {
    match v {
        Value::Object(o) => Ok(o),
        _ => Err(invalid(at, "객체여야 합니다")),
    }
}

fn version_part(map: &Map<String, Value>, key: &str) -> Result<u32> {
    map.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| invalid(&format!("meta.format_version.{key}"), "0 이상의 정수여야 합니다"))
}

pub(crate) struct Ctx {
    pub(crate) warnings: Vec<Warning>,
}

impl Ctx {
    /// 남은(모르는) 키를 원문 객체 문자열로 바꾼다. 없으면 빈 문자열.
    pub(crate) fn leftover(&mut self, map: Map<String, Value>, at: &str) -> String {
        if map.is_empty() {
            return String::new();
        }
        self.warnings.push(Warning::UnknownKeys { at: at.into(), keys: map.keys().cloned().collect() });
        Value::Object(map).to_string()
    }

}

pub(crate) fn decode(value: Value) -> Result<(Document, Vec<Warning>)> {
    let mut root = as_object(value, "$")?;
    let mut meta = take_object(&mut root, "meta", "$")?;
    let mut fv = take_object(&mut meta, "format_version", "meta")?;
    let version = (version_part(&fv, "major")?, version_part(&fv, "minor")?);
    if version.0 > FORMAT_VERSION.0 {
        return Err(Error::UnsupportedMajor { file: version });
    }
    fv.shift_remove("major");
    fv.shift_remove("minor");

    let mut cx = Ctx { warnings: Vec::new() };
    // 알림은 기본 저장 판(1.7) 아래면 '옛 판', 알려진 가장 높은 판(1.13) 위면 '더 새 판'. 그 사이(1.7~1.13)는 알림 없이 읽는다.
    match (version.cmp(&FORMAT_VERSION), version.cmp(&CALCDOC_FORMAT_VERSION)) {
        (Ordering::Less, _) => cx.warnings.push(Warning::OlderVersion { file: version }),
        (_, Ordering::Greater) => cx.warnings.push(Warning::NewerMinor { file: version }),
        _ => {}
    }
    let version_extra = cx.leftover(fv, "meta.format_version");

    let id = take_str(&mut root, "id", "$")?.unwrap_or_default();
    let title = take_str(&mut meta, "title", "meta")?.unwrap_or_default();
    let units_system = take_str(&mut meta, "units_system", "meta")?.unwrap_or_default();
    let (orientation, page_size, page_orientation_raw, page_extra) = decode_page(&mut meta, &mut cx);
    let [calc_options, currency, styles, header_footer] = ["calc_options", "currency", "styles", "header_footer"].map(|k| take_raw(&mut meta, k));
    // 배포용 저장 표지(1.5): 참/거짓일 때만 읽고, 다른 모양은 오류가 아니라 모르는 키로 남긴다(구역 area 와 같은 규칙).
    let protected = matches!(meta.get("protected"), Some(Value::Bool(_))) && meta.shift_remove("protected") == Some(Value::Bool(true));
    let extra = cx.leftover(meta, "meta");
    let raw_sections = take_array(&mut root, "sections", "$")?;
    let mut sections = Vec::with_capacity(raw_sections.len());
    for (i, s) in raw_sections.into_iter().enumerate() {
        sections.push(decode_section(s, &format!("sections[{i}]"), &mut cx)?);
    }
    // 프로젝트 보드(1.10): 객체일 때만 읽는다(다른 모양은 오류가 아니라 모르는 키로 남긴다). 원문은 정규형(`Value::to_string`)으로 보관한다.
    let board = if matches!(root.get("board"), Some(Value::Object(_))) { take_raw(&mut root, "board") } else { String::new() };
    let root_extra = cx.leftover(root, "$");

    let doc = Document {
        id,
        meta: DocMeta {
            title,
            format_version: version,
            units_system,
            orientation,
            page_size,
            page_orientation_raw,
            page_extra,
            calc_options,
            currency,
            styles,
            header_footer,
            protected,
            root_extra,
            extra,
            version_extra,
        },
        sections,
        board,
    };
    let mut doc = doc;
    for what in crate::board::heal(&mut doc) {
        cx.warnings.push(Warning::BoardHealed { what });
    }
    Ok((doc, cx.warnings))
}

/// `meta.page`(파일 판 1.1~) → (방향, A4 가 아닌 용지 크기 JSON 원문, 그때의 방향 원문, 모르는 키 원문). 어긋난 값은 오류가 아니라 경고 + 기본(세로·A4)이다.
fn decode_page(meta: &mut Map<String, Value>, cx: &mut Ctx) -> (Orientation, String, String, String) {
    let mut warn = |key: &str, v: &Value| cx.warnings.push(Warning::UnknownPageValue { key: key.into(), value: v.to_string() });
    let mut page = match meta.shift_remove("page") {
        None | Some(Value::Null) => return Default::default(),
        Some(Value::Object(o)) => o,
        Some(other) => {
            warn("page", &other);
            return Default::default();
        }
    };
    let orientation = page.shift_remove("orientation").filter(|v| !v.is_null());
    let size = match page.shift_remove("size") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s == "A4" => None,
        Some(v) => {
            warn("size", &v);
            Some(v)
        }
    };
    if let Some(size) = size {
        // 모르는 크기: 쪽 크기는 A4 로 쓰이므로 방향은 세로로 다루고(design-plan §2.2), 원문 두 칸은 저장 때 되쓴다.
        let raw = orientation.map(|v| v.to_string()).unwrap_or_default();
        return (Orientation::Portrait, size.to_string(), raw, cx.leftover(page, "meta.page"));
    }
    let orientation = match orientation {
        None => Orientation::Portrait,
        Some(v) => v.as_str().and_then(Orientation::from_name).unwrap_or_else(|| {
            warn("orientation", &v);
            Orientation::Portrait
        }),
    };
    (orientation, String::new(), String::new(), cx.leftover(page, "meta.page"))
}

fn decode_section(value: Value, at: &str, cx: &mut Ctx) -> Result<Section> {
    let mut map = as_object(value, at)?;
    let id = take_str(&mut map, "id", at)?.unwrap_or_default();
    let name = take_str(&mut map, "name", at)?;
    let kind = match take_str(&mut map, "kind", at)?.as_deref() {
        None | Some("flow") => SectionKind::Flow,
        Some("canvas") => SectionKind::Canvas,
        Some("sequential") => SectionKind::Sequential,
        Some("solve") => SectionKind::Solve,
        Some("hidden_if") => SectionKind::HiddenIf(
            take_str(&mut map, "hidden_if", at)?
                .ok_or_else(|| invalid(&format!("{at}.hidden_if"), "hidden_if 구역에는 조건식이 있어야 합니다"))?,
        ),
        // shortcut: 모르는 구역 종류는 모델에 담을 곳이 없어 거부한다, 새 구역 종류가 생기면 SectionKind 와 함께 넓힌다.
        Some(other) => return Err(invalid(&format!("{at}.kind"), &format!("모르는 구역 종류 '{other}'"))),
    };
    let area = decode_area(&mut map);
    let raw_regions = take_array(&mut map, "regions", at)?;
    let mut regions = Vec::with_capacity(raw_regions.len());
    for (i, r) in raw_regions.into_iter().enumerate() {
        regions.push(decode_region(r, &format!("{at}.regions[{i}]"), cx)?);
    }
    let raw_children = take_array(&mut map, "children", at)?;
    let mut children = Vec::with_capacity(raw_children.len());
    for (i, c) in raw_children.into_iter().enumerate() {
        children.push(decode_section(c, &format!("{at}.children[{i}]"), cx)?);
    }
    let extra = cx.leftover(map, at);
    Ok(Section { id, name, kind, regions, children, area, extra })
}

/// 구역 `area{collapsed, protected, calc_off}`(1.3). 비어 있지 않은 객체이고 키가 이 셋뿐이며 값이 모두 true/false 일 때만 읽는다 — 그 밖의 모양은 오류가 아니라 모르는 키로 남긴다.
fn decode_area(map: &mut Map<String, Value>) -> Area {
    let Some(Value::Object(o)) = map.get("area") else { return Area::default() };
    let flags = ["collapsed", "protected", "calc_off"];
    if o.is_empty() || !o.iter().all(|(k, v)| flags.contains(&k.as_str()) && v.is_boolean()) {
        return Area::default();
    }
    let on = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    let area = Area { collapsed: on("collapsed"), protected: on("protected"), calc_off: on("calc_off") };
    map.shift_remove("area");
    area
}

/// 영역 공통 키 `tags`(비어 있지 않은 문자열 배열)·`memo`(비어 있지 않은 글)·`canvas{x,y,w,h}`(유한한 수 넷, 폭·높이 ≥ 0, 다른 키 없음).
/// 타입이 틀리거나 비어 있으면 오류가 아니라 모르는 키로 남긴다(저장 때 그대로 되쓴다).
pub(crate) fn decode_common(map: &mut Map<String, Value>) -> (Vec<String>, String, Option<Canvas>) {
    let tags = match map.get("tags") {
        Some(Value::Array(a)) if !a.is_empty() && a.iter().all(Value::is_string) => {
            let tags = a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            map.shift_remove("tags");
            tags
        }
        _ => Vec::new(),
    };
    let memo = match map.get("memo") {
        Some(Value::String(s)) if !s.is_empty() => map.shift_remove("memo").and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default(),
        _ => String::new(),
    };
    let canvas = match map.get("canvas") {
        Some(Value::Object(o)) if o.len() == 4 => {
            let n = |k: &str| o.get(k).filter(|v| v.is_number()).and_then(Value::as_f64);
            match (n("x"), n("y"), n("w"), n("h")) {
                (Some(x), Some(y), Some(w), Some(h)) => Some(Canvas { x, y, w, h }).filter(Canvas::is_valid),
                _ => None,
            }
        }
        _ => None,
    };
    if canvas.is_some() {
        map.shift_remove("canvas");
    }
    (tags, memo, canvas)
}

pub(crate) fn decode_region(value: Value, at: &str, cx: &mut Ctx) -> Result<Region> {
    let mut map = as_object(value, at)?;
    let kind = match map.get("type") {
        Some(Value::String(t)) => t.clone(),
        _ => return Err(invalid(&format!("{at}.type"), "영역 종류 문자열이 있어야 합니다")),
    };
    if !regions::is_known(&kind) {
        let id = map.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
        let calc_on = map.get("calc_on").and_then(Value::as_bool).unwrap_or(true);
        cx.warnings.push(Warning::UnknownRegion { id: id.clone(), kind });
        // 공통 키는 원문에 그대로 두고 값만 모델로 읽는다 — 저장 때 모델이 달라진 키만 원문 위에 덮는다(encode_region).
        let (tags, memo, canvas) = decode_common(&mut map.clone());
        let body = RegionBody::Unknown(Value::Object(map).to_string());
        return Ok(Region { id, calc_on, body, tags, memo, canvas, ..Default::default() });
    }
    map.shift_remove("type");
    let id = take_str(&mut map, "id", at)?.unwrap_or_default();
    let calc_on = match map.shift_remove("calc_on") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => b,
        Some(_) => return Err(invalid(&format!("{at}.calc_on"), "true/false 여야 합니다")),
    };
    // 대입값 보이기(1.2): math 영역에서만 읽고, 키가 없으면 꺼짐. 다른 종류의 같은 이름 키는 모르는 키로 보존한다.
    let show_steps = match kind.as_str() {
        "math" => match map.shift_remove("show_steps") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => b,
            Some(_) => return Err(invalid(&format!("{at}.show_steps"), "true/false 여야 합니다")),
        },
        _ => false,
    };
    // 키워드 숨김(1.4): math 영역의 `show` 가 `{keywords:false}` 하나일 때만 읽는다 — 그 밖의 모양은 오류가 아니라 모르는 키로 남긴다(구역 area 와 같은 규칙).
    let hide_keywords = kind == "math" && matches!(map.get("show"), Some(Value::Object(o)) if o.len() == 1 && o.get("keywords") == Some(&Value::Bool(false)));
    if hide_keywords {
        map.shift_remove("show");
    }
    let body = regions::decode(&kind, &mut map, at, cx)?;
    let (tags, memo, canvas) = decode_common(&mut map);
    // 수식 영역의 결과 서식(W6-5 `result_format`, 객체일 때)은 앱이 읽는 알려진 키다 — 모델은 extra 에 두되 '모르는 키' 경고에서는 뺀다.
    let format = if kind == "math" && matches!(map.get("result_format"), Some(Value::Object(_))) { map.shift_remove("result_format") } else { None };
    let mut extra = cx.leftover(map, at);
    if let Some(format) = format {
        let mut kept = match serde_json::from_str::<Value>(&extra) {
            Ok(Value::Object(o)) => o,
            _ => Map::new(),
        };
        kept.insert("result_format".into(), format);
        extra = Value::Object(kept).to_string();
    }
    Ok(Region { id, calc_on, show_steps, hide_keywords, body, tags, memo, canvas, extra })
}

/// JSON 값 원문(키가 없으면 빈 문자열, 명시한 `null` 은 글 `null` 로 남겨 저장 때 되살린다). 숫자 원문·키 순서는 그대로다.
pub(crate) fn take_raw(map: &mut Map<String, Value>, key: &str) -> String {
    map.shift_remove(key).map(|v| v.to_string()).unwrap_or_default()
}
