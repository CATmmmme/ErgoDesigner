//! 교재 인용 영역 `cite`(파일 판 1.9, 교재 팩 설계서 S4, docs/교재-팩.md 4-4): 패드에서 교재를 읽다가 남긴 '이 설계에 이런 이론을 썼다'는 증빙.
//! 계산에 들지 않는 정적 영역이다 — 이름을 정의하지도 읽지도 않고, 평가 대상도 아니다(코드를 돌리지 않으니 신뢰 규칙과 무관하다).
//! 글·식·그림·출처를 **문서 안에 복사**해 두므로 팩·교재가 없어도 문서만으로 읽히고 인쇄된다. `pack_version`·`chapter_sha256` 은 '어느 판에서 인용했나'의 핀일 뿐 읽는 데 필요하지 않다.
//!
//! 영역 객체의 키(파일 모양 — 설계서 예시의 `spec` 상자는 쓰지 않고 다른 종류처럼 영역 객체에 바로 둔다, docs 'S4 구현에서 달라진 점'):
//! `v`(1) · `use`(활용 한 줄) · `book{pack,pack_version,book,book_title,chapter,chapter_title,chapter_sha256}` ·
//! `items[{anchor,kind(step|eq|fig),title,text,eqs[{id,text,tex,note}],figure_svg}]` · `values[{id,label,unit,value,shown,role(in|out)}]` ·
//! `refs[{book,where,url,checked,note}]` · `cited_at`. 값(`value`)은 인용 당시 교재 화면 값이다 — 교재가 개정돼도 바뀌지 않는다.
//! 출처(`book`·`refs`)는 지울 수 없다: `parse` 가 둘 다 요구하고, 인쇄·내보내기는 `checked` 가 아닌 출처에 '원문 미확인'을 항상 붙인다.
//!
//! 한도(`[AI 제안]` — 계산 값이 아니라 문서 크기·화면 보호용): 항목 64 · 식 64(항목당)·식 글 영역 전체 64 KiB · 값 64 · 출처 64 · 글 항목당 32 KiB · 그림 48 KiB(설계서 4-2 검사 5).
use super::RawSpec;
use serde_json::Value as Json;

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["v", "use", "book", "items", "values", "refs", "cited_at"];

/// 인용 단위 종류(설계서 4-1).
pub const KINDS: [&str; 3] = ["step", "eq", "fig"];

pub const MAX_LIST: usize = 64;
pub const MAX_TEXT: usize = 32 * 1024;
pub const MAX_SVG: usize = 48 * 1024;
/// 영역 하나의 식 글(text·tex·note) 총 바이트 `[AI 제안]` — 글 한 항목 한도(`MAX_TEXT`)의 두 배. 근거: 칸마다 한도(항목 64 × 식 64 × 3칸 × 3200 바이트)만 있으면 한 영역이 39 MB 까지 열려, 문서를 열고 인쇄할 때 수식 그리기가 멈춘다.
/// 실제 교재(헤르츠 34개 식 전부 7736 바이트, 나사 14개 4015 바이트 — 2026-12-09 실측)의 8배 이상이라 정상 인용은 걸리지 않는다.
pub const MAX_EQ_TOTAL: usize = 2 * MAX_TEXT;
const MAX_SHORT: usize = 400;
const MAX_VALUE: f64 = 1e15;

/// 그림(SVG)에 허용하는 요소(설계서 4-2 검사 5 — 웹 `books/state.js` `SVG_TAGS` 와 같은 목록).
pub const SVG_TAGS: [&str; 20] = [
    "svg", "g", "path", "line", "polyline", "polygon", "rect", "circle", "ellipse", "text", "tspan", "defs", "clippath", "lineargradient", "stop", "marker", "title", "desc", "radialgradient", "symbol",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookRef {
    pub pack: String,
    pub pack_version: String,
    pub book: String,
    pub book_title: String,
    pub chapter: String,
    pub chapter_title: String,
    /// 인용 당시 장 파일의 sha256(소문자 16진 64자) — 비면 모름.
    pub chapter_sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CiteEq {
    pub id: String,
    pub text: String,
    pub tex: String,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub anchor: String,
    pub kind: String,
    pub title: String,
    pub text: String,
    pub eqs: Vec<CiteEq>,
    pub figure_svg: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Val {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub value: f64,
    pub shown: String,
    /// `in`(입력) | `out`(결과)
    pub role: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ref {
    pub book: String,
    pub r#where: String,
    pub url: String,
    pub checked: bool,
    pub note: String,
}

/// 읽은 인용 한 건.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cite {
    pub usage: String,
    pub book: BookRef,
    pub items: Vec<Item>,
    pub values: Vec<Val>,
    pub refs: Vec<Ref>,
    pub cited_at: String,
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

/// 앵커 id: 소문자로 시작, 소문자·숫자·`-`, 48자 이하(설계서 4-1).
pub fn anchor_ok(id: &str) -> bool {
    let b = id.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// 값 id: 영문·숫자로 시작, 영문·숫자·`_-`, 48자 이하(교재 하네스가 소문자로 바꿔 앵커 규칙을 보므로 대문자가 든 `F4` 도 온다).
pub fn value_id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn text<'a>(o: &'a serde_json::Map<String, Json>, key: &str, at: &str, max: usize) -> Result<&'a str, String> {
    match o.get(key) {
        Some(Json::String(s)) if s.len() <= max => Ok(s),
        Some(Json::String(_)) => Err(format!("{at}.{key} 가 너무 깁니다(최대 {max} 바이트)")),
        _ => Err(format!("{at}.{key} 는 글이어야 합니다")),
    }
}

/// 없어도 되는 글 칸(없으면 "").
fn opt_text<'a>(o: &'a serde_json::Map<String, Json>, key: &str, at: &str, max: usize) -> Result<&'a str, String> {
    if o.get(key).is_none_or(Json::is_null) { Ok("") } else { text(o, key, at, max) }
}

fn array<'a>(v: Option<&'a Json>, at: &str) -> Result<&'a [Json], String> {
    match v {
        Some(Json::Array(a)) if a.len() <= MAX_LIST => Ok(a),
        Some(Json::Array(_)) => Err(format!("{at} 는 {MAX_LIST}개까지입니다")),
        _ => Err(format!("{at} 는 배열이어야 합니다")),
    }
}

fn object<'a>(v: &'a Json, at: &str) -> Result<&'a serde_json::Map<String, Json>, String> {
    v.as_object().ok_or_else(|| format!("{at} 는 객체여야 합니다"))
}

/// 인용 영역을 읽는다. 모양이 어긋나면 이유 글(오류 글에 본문 값은 싣지 않는다). 새로 쓰는 편집(`check`)과 내보내기가 같은 읽기를 쓴다.
pub fn parse(spec: &Spec) -> Result<Cite, String> {
    let get = |key: &str| -> Result<Json, String> {
        let raw = spec.get(key).ok_or_else(|| format!("인용 영역에 '{key}' 가 필요합니다"))?;
        serde_json::from_str(raw).map_err(|e| format!("{key}: {e}"))
    };
    if get("v")?.as_u64() != Some(1) {
        return Err("v 는 1 이어야 합니다".into());
    }
    let usage = match spec.get("use") {
        None => String::new(),
        Some(raw) => match serde_json::from_str::<Json>(raw) {
            Ok(Json::String(s)) if s.chars().count() <= 200 => s,
            Ok(Json::Null) => String::new(),
            _ => return Err("use 는 200자 이하 글이어야 합니다".into()),
        },
    };
    let book = {
        let b = get("book")?;
        let o = object(&b, "book")?;
        let part = |k: &str| text(o, k, "book", MAX_SHORT).map(str::to_owned);
        let sha = opt_text(o, "chapter_sha256", "book", 64)?.to_owned();
        if !sha.is_empty() && !hex64(&sha) {
            return Err("book.chapter_sha256 은 소문자 16진 64자여야 합니다".into());
        }
        let r = BookRef { pack: part("pack")?, pack_version: part("pack_version")?, book: part("book")?, book_title: part("book_title")?, chapter: part("chapter")?, chapter_title: part("chapter_title")?, chapter_sha256: sha };
        if r.pack.is_empty() || r.book.is_empty() || r.chapter.is_empty() {
            return Err("book.pack·book·chapter 는 비어 있을 수 없습니다".into());
        }
        r
    };
    let mut items = Vec::new();
    let mut eq_total = 0usize;
    let items_json = get("items")?;
    let items_list = array(Some(&items_json), "items")?;
    if items_list.is_empty() {
        return Err("items 는 하나 이상이어야 합니다".into());
    }
    for (i, it) in items_list.iter().enumerate() {
        let at = format!("items[{i}]");
        let o = object(it, &at)?;
        let anchor = text(o, "anchor", &at, 48)?;
        if !anchor_ok(anchor) {
            return Err(format!("{at}.anchor 는 소문자로 시작하는 소문자·숫자·- 48자 이하여야 합니다"));
        }
        let kind = text(o, "kind", &at, 8)?;
        if !KINDS.contains(&kind) {
            return Err(format!("{at}.kind 는 step·eq·fig 중 하나여야 합니다"));
        }
        let mut eqs = Vec::new();
        if o.get("eqs").is_some_and(|e| !e.is_null()) {
            for (j, e) in array(o.get("eqs"), &format!("{at}.eqs"))?.iter().enumerate() {
                let at = format!("{at}.eqs[{j}]");
                let eo = object(e, &at)?;
                let id = text(eo, "id", &at, 48)?;
                if !anchor_ok(id) {
                    return Err(format!("{at}.id 가 앵커 id 모양이 아닙니다"));
                }
                let eq = CiteEq { id: id.into(), text: text(eo, "text", &at, MAX_SHORT * 8)?.into(), tex: opt_text(eo, "tex", &at, MAX_SHORT * 8)?.into(), note: opt_text(eo, "note", &at, MAX_SHORT * 8)?.into() };
                eq_total += eq.text.len() + eq.tex.len() + eq.note.len();
                if eq_total > MAX_EQ_TOTAL {
                    return Err(format!("식 글의 합이 {} KiB 를 넘습니다", MAX_EQ_TOTAL / 1024));
                }
                eqs.push(eq);
            }
        }
        let figure_svg = match o.get("figure_svg") {
            None | Some(Json::Null) => None,
            Some(Json::String(s)) if s.is_empty() => None,
            Some(Json::String(s)) => {
                if s.len() > MAX_SVG {
                    return Err(format!("{at}.figure_svg 가 {MAX_SVG} 바이트를 넘습니다"));
                }
                svg_check(s).map_err(|why| format!("{at}.figure_svg: {why}"))?;
                Some(s.clone())
            }
            Some(_) => return Err(format!("{at}.figure_svg 는 글이어야 합니다")),
        };
        items.push(Item { anchor: anchor.into(), kind: kind.into(), title: text(o, "title", &at, MAX_SHORT)?.into(), text: opt_text(o, "text", &at, MAX_TEXT)?.into(), eqs, figure_svg });
    }
    let mut values = Vec::new();
    if spec.get("values").is_some() {
        let v = get("values")?;
        for (i, e) in array(Some(&v), "values")?.iter().enumerate() {
            let at = format!("values[{i}]");
            let o = object(e, &at)?;
            let id = text(o, "id", &at, 48)?;
            if !value_id_ok(id) {
                return Err(format!("{at}.id 가 값 id 모양이 아닙니다"));
            }
            let value = o.get("value").and_then(Json::as_f64).filter(|v| v.is_finite() && v.abs() <= MAX_VALUE).ok_or_else(|| format!("{at}.value 는 |값| ≤ 1e15 인 수여야 합니다"))?;
            let shown = text(o, "shown", &at, 160)?;
            if shown.chars().count() > 40 {
                return Err(format!("{at}.shown 은 40자 이하여야 합니다"));
            }
            let role = text(o, "role", &at, 3)?;
            if !matches!(role, "in" | "out") {
                return Err(format!("{at}.role 은 in 이나 out 이어야 합니다"));
            }
            values.push(Val { id: id.into(), label: text(o, "label", &at, MAX_SHORT)?.into(), unit: opt_text(o, "unit", &at, MAX_SHORT)?.into(), value, shown: shown.into(), role: role.into() });
        }
    }
    let refs = {
        let r = get("refs")?;
        let mut out = Vec::new();
        for (i, e) in array(Some(&r), "refs")?.iter().enumerate() {
            let at = format!("refs[{i}]");
            let o = object(e, &at)?;
            let checked = match o.get("checked") {
                None | Some(Json::Null) => false,
                Some(Json::Bool(b)) => *b,
                Some(_) => return Err(format!("{at}.checked 는 true/false 여야 합니다")),
            };
            out.push(Ref { book: text(o, "book", &at, MAX_SHORT)?.into(), r#where: opt_text(o, "where", &at, MAX_SHORT * 4)?.into(), url: opt_text(o, "url", &at, 2048)?.into(), checked, note: opt_text(o, "note", &at, MAX_SHORT * 4)?.into() });
        }
        out
    };
    let cited_at = match spec.get("cited_at") {
        None => String::new(),
        Some(raw) => match serde_json::from_str::<Json>(raw) {
            Ok(Json::String(s)) if s.len() <= 40 => s,
            _ => return Err("cited_at 은 글이어야 합니다".into()),
        },
    };
    Ok(Cite { usage, book, items, values, refs, cited_at })
}

/// 모양 검사(새로 쓰는 편집이 건다 — 파일 열기는 관대해서 이상한 인용도 보존만 한다): 키가 `KEYS` 안이고 `parse` 가 통과해야 한다.
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    parse(spec).map(|_| ())
}

/// 그림 SVG 에서 허용하는 요소 수·겹침 깊이(웹 `sanitizeSvg` 와 같은 값 — 느린 그리기·재귀 방지, `[AI 제안]`: 교재 그림은 수십 개 요소·몇 겹이면 충분하다).
pub const SVG_MAX_ELEMENTS: usize = 2000;
pub const SVG_MAX_DEPTH: usize = 64;

/// 그림 SVG 가 허용 목록 안인가. 고치지 않고 거절한다 — 웹이 정화한 뒤 보내므로 정상 길은 늘 통과한다. 웹 `books/state.js` `sanitizeSvg` 와 같은 표본 묶음(`tests/svg_samples.json`)으로 같은 판정을 시험한다.
/// - 모양: XML 로 읽히는 글 하나(뿌리 `<svg>` 하나·태그 짝·속성 값은 따옴표·같은 속성 두 번 없음·`&` 는 `&lt; &gt; &amp; &quot; &apos; &#숫자;` 만), 주석·처리 지시·CDATA 없음, 요소 `SVG_TAGS` 만, 요소 수·깊이 상한.
/// - 속성(`attr_check`): 이름이 낱말 모양 · `on*`·`href`·`src`(접두어가 있어도 뒷이름 기준) 없음 · 값에 제어문자·`\`·`javascript:` 없음 · `url(` 은 `url(#id)` 만(`style` 은 주소 함수 `url(`·`src(`·`image-set(`·`image(`·`cross-fade(`·`element(` 가 없어야 하고 `expression`·`@import` 도 없음).
pub fn svg_check(svg: &str) -> Result<(), String> {
    let b = svg.as_bytes();
    let mut i = 0;
    let (mut roots, mut elements) = (0usize, 0usize);
    let mut stack: Vec<&str> = Vec::new();
    while i < b.len() {
        if b[i] != b'<' {
            let end = svg[i..].find('<').map_or(b.len(), |p| i + p);
            text_check(&svg[i..end], stack.is_empty())?;
            i = end;
            continue;
        }
        // 주석·처리 지시·CDATA·doctype 은 쓰지 않는다
        if b.get(i + 1).is_some_and(|c| matches!(c, b'!' | b'?')) {
            return Err("주석·처리 지시·CDATA 는 쓸 수 없습니다".into());
        }
        let close = b.get(i + 1) == Some(&b'/');
        let start = i + 1 + usize::from(close);
        let mut j = start;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || matches!(b[j], b':' | b'-' | b'_')) {
            j += 1;
        }
        let raw_name = &svg[start..j];
        let name = raw_name.to_ascii_lowercase();
        if !SVG_TAGS.contains(&name.as_str()) {
            return Err(format!("허용하지 않는 요소 <{name}>"));
        }
        // 태그 끝(따옴표 안 `>` 는 건너뛴다)까지 속성을 읽는다
        let mut k = j;
        let mut quote = 0u8;
        while k < b.len() {
            match (quote, b[k]) {
                (0, b'>') => break,
                (0, q @ (b'"' | b'\'')) => quote = q,
                (q, c) if q != 0 && c == q => quote = 0,
                _ => {}
            }
            k += 1;
        }
        if k >= b.len() {
            return Err("태그가 닫히지 않았습니다".into());
        }
        let attrs = &svg[j..k];
        if close {
            if !attrs.trim().is_empty() {
                return Err("닫는 태그에 속성을 쓸 수 없습니다".into());
            }
            if stack.pop() != Some(raw_name) {
                return Err(format!("태그 짝이 맞지 않습니다 </{raw_name}>"));
            }
        } else {
            if stack.is_empty() {
                if roots > 0 {
                    return Err("<svg> 뿌리가 둘 이상입니다".into());
                }
                if name != "svg" {
                    return Err("뿌리는 <svg> 여야 합니다".into());
                }
                roots += 1;
            } else if name == "svg" {
                return Err("<svg> 안에 <svg> 를 둘 수 없습니다".into());
            }
            elements += 1;
            if elements > SVG_MAX_ELEMENTS {
                return Err(format!("요소가 {SVG_MAX_ELEMENTS}개를 넘습니다"));
            }
            let self_closing = attrs.trim_end().ends_with('/');
            attr_check(if self_closing { attrs.trim_end().trim_end_matches('/') } else { attrs })?;
            if !self_closing {
                stack.push(raw_name);
                if stack.len() > SVG_MAX_DEPTH {
                    return Err(format!("요소가 {SVG_MAX_DEPTH}겹을 넘습니다"));
                }
            }
        }
        i = k + 1;
    }
    if roots == 0 {
        return Err("<svg> 요소가 없습니다".into());
    }
    if !stack.is_empty() {
        return Err("닫히지 않은 요소가 있습니다".into());
    }
    Ok(())
}

/// 요소 사이 글: `&` 는 허용한 글자 참조뿐이고, 뿌리 밖에는 공백만 둘 수 있다.
fn text_check(t: &str, outside_root: bool) -> Result<(), String> {
    if outside_root && !t.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
        return Err("뿌리 <svg> 요소 밖에 글을 둘 수 없습니다".into());
    }
    decode_entities(t).map(|_| ())
}

/// XML 글자 참조를 푼다(`&lt; &gt; &amp; &quot; &apos; &#10진; &#x16진;`). 다른 `&` 는 오류 — 웹 DOMParser 도 같은 글을 거절한다.
fn decode_entities(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        let tail = &rest[p + 1..];
        let end = tail.find(';').filter(|e| *e <= 10).ok_or("& 글자 참조가 올바르지 않습니다")?;
        let ent = &tail[..end];
        let ch = match ent {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let num = ent.strip_prefix('#').ok_or("& 글자 참조가 올바르지 않습니다")?;
                let code = match num.strip_prefix('x') {
                    Some(h) => u32::from_str_radix(h, 16),
                    None => num.parse::<u32>(),
                };
                code.ok().and_then(char::from_u32).filter(|c| *c != '\0').ok_or("& 글자 참조가 올바르지 않습니다")?
            }
        };
        out.push(ch);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn attr_name_ok(name: &str) -> bool {
    let mut c = name.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic()) && c.all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-'))
}

fn attr_check(attrs: &str) -> Result<(), String> {
    let b = attrs.as_bytes();
    let mut i = 0;
    let mut seen: Vec<&str> = Vec::new();
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            return Ok(());
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' {
            i += 1;
        }
        let name = &attrs[start..i];
        if !attr_name_ok(name) {
            return Err(format!("속성 이름이 올바르지 않습니다 {name:?}"));
        }
        if seen.contains(&name) {
            return Err(format!("같은 속성이 두 번 있습니다 {name}"));
        }
        seen.push(name);
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            return Err(format!("속성 {name} 에 값이 없습니다"));
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let q = match b.get(i) {
            Some(q @ (b'"' | b'\'')) => *q,
            _ => return Err(format!("속성 {name} 의 값은 따옴표로 묶어야 합니다")),
        };
        let vstart = i + 1;
        let vend = attrs[vstart..].find(q as char).map(|p| vstart + p).ok_or("속성 값의 따옴표가 닫히지 않았습니다")?;
        attr_value_check(name, &attrs[vstart..vend])?;
        i = vend + 1;
    }
}

/// 속성 하나의 판정. 웹 `sanitizeSvg` 의 속성 걸러내기와 같은 규칙이다(`xmlns*` 는 웹이 늘 자기 것을 붙이므로 값을 안 본다).
fn attr_value_check(name: &str, raw: &str) -> Result<(), String> {
    let lname = name.to_ascii_lowercase();
    if lname == "xmlns" || lname.starts_with("xmlns:") {
        return Ok(());
    }
    let local = lname.rsplit(':').next().unwrap_or(&lname);
    if local.starts_with("on") || matches!(local, "href" | "src") {
        return Err(format!("허용하지 않는 속성 {lname}"));
    }
    // 접두어 속성은 `xml:` 만 — 다른 접두어는 `xmlns:접두어` 선언 없이 쓰인 것이라 읽을 때 XML 오류가 난다(웹 `attrReason` 과 같은 규칙).
    if name.split_once(':').is_some_and(|(prefix, _)| prefix != "xml") {
        return Err(format!("선언 없는 접두어 속성 {lname}"));
    }
    if raw.contains('<') {
        return Err(format!("속성 {lname} 값에 '<' 를 쓸 수 없습니다"));
    }
    // XML 은 속성 값 안 줄바꿈·탭을 공백으로 바꾼다 — 글자 참조로 만든 제어문자만 남는다
    let normalized: String = raw.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
    let value = decode_entities(&normalized)?;
    if value.chars().any(char::is_control) {
        return Err(format!("속성 {lname} 값에 제어문자가 있습니다"));
    }
    if value.contains('\\') {
        return Err(format!("속성 {lname} 값에 '\\' 를 쓸 수 없습니다"));
    }
    let lv = value.to_ascii_lowercase();
    if lv.contains("javascript:") {
        return Err("javascript: 주소는 쓸 수 없습니다".into());
    }
    if local == "style" {
        if let Some(f) = STYLE_ADDRESS_FNS.iter().find(|f| lv.contains(**f)) {
            return Err(format!("style 안 {f}) 은 쓸 수 없습니다"));
        }
        if lv.contains("expression") || lv.contains("@import") {
            return Err("style 안 expression·@import 는 쓸 수 없습니다".into());
        }
    } else if !url_refs_internal(&lv) {
        return Err(format!("속성 {lname} 의 url() 은 같은 그림 안 #id 만 가리킬 수 있습니다"));
    }
    Ok(())
}

/// style 값에서 거절하는 CSS 주소 함수(바깥 그림·글을 가져온다) — 웹 `books/state.js` `STYLE_BAD` 와 같은 목록. 다른 속성은 `url(` 만 보고(`url_refs_internal`), 나머지는 `<img data:>` 로만 그리는 이미지 격리에 기댄다.
const STYLE_ADDRESS_FNS: [&str; 6] = ["url(", "src(", "image-set(", "image(", "cross-fade(", "element("];

/// CSS 공백(스페이스·탭·줄바꿈·FF) — 웹 `books/state.js` `URL_INTERNAL` 이 같은 글자 집합을 쓴다. 유니코드 공백(NBSP·U+FEFF·U+2028 …)은 공백이 아니라 `url(` 모양을 깨뜨린다.
fn css_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

/// 값 안 `url(` 이 모두 `url(#id)`(공백·따옴표 허용)인가 — 바깥 주소를 가리키는 `url(` 이 없어야 한다(다른 주소 함수는 style 만 검사 — 위 `STYLE_ADDRESS_FNS`).
fn url_refs_internal(lv: &str) -> bool {
    let mut rest = lv;
    while let Some(p) = rest.find("url(") {
        let mut t = rest[p + 4..].trim_start_matches(css_ws);
        let quote = t.chars().next().filter(|c| matches!(c, '"' | '\''));
        if let Some(q) = quote {
            t = &t[q.len_utf8()..];
        }
        let Some(t2) = t.strip_prefix('#') else { return false };
        let id_len = t2.bytes().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-')).count();
        if id_len == 0 {
            return false;
        }
        t = &t2[id_len..];
        if let Some(q) = quote {
            let Some(t3) = t.strip_prefix(q) else { return false };
            t = t3;
        }
        let Some(t4) = t.trim_start_matches(css_ws).strip_prefix(')') else { return false };
        rest = t4;
    }
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    pub(crate) fn sample() -> Spec {
        let f: Vec<(String, String)> = [
            ("v", "1"),
            ("use", r#""접촉 응력 확인에 헤르츠 점접촉식 사용""#),
            ("book", r#"{"pack":"BOOK","pack_version":"v0.1.0","book":"physbook","book_title":"물리역학","chapter":"hertz","chapter_title":"① 헤르츠 접촉","chapter_sha256":""}"#),
            ("items", r#"[{"anchor":"step4","kind":"step","title":"④ 점접촉 공식","text":"본문","eqs":[{"id":"eq-hertz-a","text":"a = (3FR/4E*)^(1/3)","tex":"","note":""}],"figure_svg":"<svg viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>"}]"#),
            ("values", r#"[{"id":"F","label":"하중 F","unit":"N","value":100,"shown":"100 N","role":"in"},{"id":"a","label":"접촉 반폭 a","unit":"mm","value":0.149,"shown":"0.149 mm","role":"out"}]"#),
            ("refs", r#"[{"book":"K. L. Johnson, Contact Mechanics (1985)","where":"3·4장","url":"","checked":false,"note":"원문 열람 못 함"}]"#),
            ("cited_at", r#""2026-12-07 02:10""#),
        ]
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect();
        RawSpec { fields: f }
    }

    fn with(key: &str, raw: &str) -> Spec {
        let mut s = sample();
        for (k, v) in &mut s.fields {
            if k == key {
                *v = raw.into();
            }
        }
        s
    }

    #[test]
    fn sample_parses() {
        let c = parse(&sample()).unwrap();
        assert_eq!(c.items[0].eqs[0].id, "eq-hertz-a");
        assert_eq!(c.values[1].value, 0.149);
        assert!(!c.refs[0].checked);
        assert_eq!(c.book.pack_version, "v0.1.0");
        assert!(check(&sample()).is_ok());
    }

    #[test]
    fn regression_bad_shapes_are_refused() {
        for (key, raw, why) in [
            ("v", "2", "v"),
            ("items", "[]", "하나 이상"),
            ("items", r#"[{"anchor":"Step4","kind":"step","title":"t","text":""}]"#, "anchor"),
            ("items", r#"[{"anchor":"a","kind":"page","title":"t","text":""}]"#, "kind"),
            ("values", r#"[{"id":"F","label":"x","unit":"","value":1e16,"shown":"1","role":"in"}]"#, "1e15"),
            ("values", r#"[{"id":"F","label":"x","unit":"","value":1,"shown":"1","role":"io"}]"#, "role"),
            ("values", &format!(r#"[{{"id":"F","label":"x","unit":"","value":1,"shown":"{}","role":"in"}}]"#, "가".repeat(41)), "40자"),
            ("refs", r#"{"a":1}"#, "배열"),
            ("book", r#"{"pack":"","pack_version":"","book":"b","book_title":"","chapter":"c","chapter_title":""}"#, "비어"),
            ("book", r#"{"pack":"p","pack_version":"","book":"b","book_title":"","chapter":"c","chapter_title":"","chapter_sha256":"XYZ"}"#, "sha256"),
        ] {
            let e = check(&with(key, raw)).expect_err(why);
            assert!(e.contains(why), "{key}: {e}");
        }
        let mut s = sample();
        s.fields.push(("memo2".into(), "1".into()));
        assert!(check(&s).unwrap_err().contains("모르는 키"));
        let mut s = sample();
        s.fields.retain(|(k, _)| k != "refs");
        assert!(check(&s).unwrap_err().contains("refs"), "출처 칸은 지울 수 없다");
        let mut s = sample();
        s.fields.retain(|(k, _)| k != "book");
        assert!(check(&s).unwrap_err().contains("book"), "출처 줄(책·장·판)도 지울 수 없다");
    }

    #[test]
    fn edge_svg_allow_list() {
        for ok in [r#"<svg viewBox="0 0 1 1"><g><path d="M0 0L1 1"/><text x="1">a</text></g></svg>"#, "<svg><rect/></svg>"] {
            assert!(svg_check(ok).is_ok(), "{ok}");
        }
        for (bad, why) in [
            ("<svg><script>alert(1)</script></svg>", "script"),
            ("<svg onload=\"x()\"></svg>", "onload"),
            ("<svg><foreignObject/></svg>", "foreignobject"),
            ("<svg><image href=\"x\"/></svg>", "image"),
            ("<svg><a xlink:href=\"x\"/></svg>", "a"),
            ("<svg><use href=\"#a\"/></svg>", "use"),
            ("<svg><rect href=\"#a\"/></svg>", "href"),
            ("<svg><rect style=\"fill:url(#a)\"/></svg>", "url("),
            ("<svg><rect fill=\"javascript:1\"/></svg>", "javascript"),
            ("<svg><!-- x --></svg>", "주석"),
            ("<div/>", "div"),
            ("그림 아님", "<svg>"),
            ("<svg><rect title='a>b' onclick=\"1\"/></svg>", "onclick"),
        ] {
            let e = svg_check(bad).expect_err(bad);
            assert!(e.to_ascii_lowercase().contains(&why.to_ascii_lowercase()), "{bad}: {e}");
        }
        // 따옴표 안 `>`·`on` 글자는 속성이 아니다
        assert!(svg_check(r#"<svg><text data-x="a>b on=1">t</text></svg>"#).is_ok());
        assert!(svg_check(r#"<svg><rect data-onion="1" stroke-width="2"/></svg>"#).is_ok());
    }

    #[test]
    fn regression_svg_in_spec_is_checked() {
        let bad = with("items", r#"[{"anchor":"fig-a","kind":"fig","title":"t","text":"","figure_svg":"<svg onload=\"x\"></svg>"}]"#);
        assert!(check(&bad).unwrap_err().contains("figure_svg"));
    }

    /// 보안3: 영역당 식 글(text·tex·note) 총 바이트 상한. 항목 64 × 식 64 × 칸 3 × 3200 = 39 MB 까지 열려 있던 것을 닫는다.
    #[test]
    fn regression_equation_total_is_capped() {
        let eq = |n: usize| format!(r#"{{"id":"eq-a","text":"{}","tex":"","note":""}}"#, "x".repeat(n));
        let items = |per: usize, count: usize| format!(r#"[{{"anchor":"a","kind":"step","title":"t","text":"","eqs":[{}]}}]"#, vec![eq(per); count].join(","));
        // 한도 안: 3000 바이트 × 21 = 63000 ≤ MAX_EQ_TOTAL
        assert!(check(&with("items", &items(3000, 21))).is_ok());
        // 한도 밖: 3000 × 22 = 66000 > 65536 — 칸마다는 한도 안이어도 합이 넘는다
        let e = check(&with("items", &items(3000, 22))).unwrap_err();
        assert!(e.contains("식") && e.contains("64 KiB"), "{e}");
        // 항목을 나눠도 영역 전체 합으로 센다
        let two = format!(r#"[{{"anchor":"a","kind":"step","title":"t","text":"","eqs":[{}]}},{{"anchor":"b","kind":"step","title":"t","text":"","eqs":[{}]}}]"#, vec![eq(3000); 11].join(","), vec![eq(3000); 11].join(","));
        assert!(check(&with("items", &two)).unwrap_err().contains("64 KiB"));
    }

    #[test]
    fn id_rules() {
        assert!(anchor_ok("step4") && anchor_ok("eq-hertz-a") && !anchor_ok("Step4") && !anchor_ok("4step") && !anchor_ok(&"a".repeat(49)));
        assert!(value_id_ok("F4") && value_id_ok("p0-4") && !value_id_ok("a b") && !value_id_ok(""));
    }
}
