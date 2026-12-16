//! include 영역(design-plan 2.1, P2-X12b) 저장 모양: 알려진 키 `path`·`mode`·`cached_at` 만 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! 판 1.6 에서 `xref` 키(외부 참조 표시·캐시 자리)가 더해졌다. `cached_at` 은 C1 에서 "아무 JSON" 이었고, 여기서 두 꼴만 뜻을 준다: 글(옛 꼴, 읽은 때만) 또는 `{"at": 글, "values": {이름: 값 글}}`.
//! 이 파일은 파일을 읽지 않는다(경로 글자 검사·저장 모양 해석만). 실제 경로 풀기·읽기·순환 검사는 pad-app `registry.rs`.
use super::RawSpec;
use serde_json::Value as Json;

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["path", "mode", "cached_at", "xref"];

/// 경로 글자 수 상한 `[AI 제안]`(Windows MAX_PATH 와 같게).
pub const MAX_PATH_CHARS: usize = 260;
/// 저장값 개수·이름 길이·값 글 길이 상한 `[AI 제안]` — 손상·악의 파일이 문서를 부풀리지 않게.
pub const MAX_VALUES: usize = 10_000;
pub const MAX_NAME_BYTES: usize = 256;
pub const MAX_TEXT_BYTES: usize = 4096;

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

/// 호스트(앱)가 디스크에서 읽어 둔 defs 방식 정의: 읽은 경로(영역 경로가 바뀌면 버린다)와 정의 글 목록 또는 오류 글(읽기·순환·깊이).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub path: String,
    pub lines: Result<Vec<String>, String>,
}

/// 영역 id → 읽어 둔 정의. 엔진이 들고(`Engine::set_include`) 해소에 넘긴다 — pad-core 는 파일을 읽지 않는다.
pub type Loads = std::collections::BTreeMap<String, Loaded>;

/// 영역이 가져온 정의 글(수식 한 문장씩): values 는 저장값(`이름 := 값 글`), defs 는 호스트가 읽어 둔 것(아직 안 읽었으면 빈 목록).
/// 영역 본문이 못 읽는 모양이면 그 오류 글.
pub fn lines(id: &str, spec: &Spec, loads: &Loads) -> Result<Vec<String>, String> {
    let parsed = parse(spec)?;
    match parsed.mode {
        Mode::Values => Ok(parsed.cache.into_iter().flat_map(|c| c.values).map(|(n, v)| format!("{n} := {v}")).collect()),
        Mode::Defs => loads.get(id).filter(|l| l.path == parsed.path).map_or_else(|| Ok(Vec::new()), |l| l.lines.clone()),
    }
}

/// 가져오는 것: 정의(`defs`, 식 글을 이 문서 아래쪽에 적용) 또는 값(`values`, 저장해 둔 값만 쓰고 새로고침 때만 다시 읽음).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Defs,
    Values,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Defs => "defs",
            Self::Values => "values",
        }
    }
}

/// `cached_at`: 마지막으로 읽은 때(`at`)와, `values` 모드가 쓰는 저장값(이름 → 패드 식 글).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cache {
    pub at: String,
    pub values: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub path: String,
    pub mode: Mode,
    pub cache: Option<Cache>,
    pub xref: Option<Xref>,
}

/// 외부 참조 표시(`xref` 키, 파일 판 1.6, W7-1 C5): 이 include 를 외부 참조로 다루고(`watch` = 원본 변경 때 자동 갱신 요청), 마지막 읽은 원본의 `cache{at, hash}` 를 둔다 `[AI 제안]`.
/// 모든 칸은 없어도 된다. 감시·해시 계산은 pad-app(`watch.rs`·`registry.rs`) — 여기서는 저장 모양만 읽고 검사한다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Xref {
    pub watch: bool,
    pub cache: Option<XrefCache>,
}

/// 마지막으로 읽은 원본의 시각(`at`)과 내용 해시(`hash`, 글 — 원본 파일 글의 소문자 16진 sha256 `[AI 제안]`, W7-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XrefCache {
    pub at: String,
    pub hash: String,
}

/// 문서 폴더 아래 상대 경로인가 — 글자만 본다(링크·정션은 실제 경로로 푼 뒤 pad-app 이 접두 비교로 거른다).
/// 거절: 빈 글·제어 문자, 쌍점(드라이브 문자 `C:`·대체 데이터 스트림 `a.odpad:s`), 역슬래시(UNC `\\서버`·긴 경로 접두 `\\?\`·구분 혼용),
/// 맨 앞 `/`(절대·`//서버`), 빈 마디·`.`·`..`, 끝이 점·공백인 마디(Windows 가 떼어 다른 파일을 가리킴), 장치 이름(CON·NUL·COM1 …, 확장자가 붙어도),
/// `.odpad` 가 아닌 확장자. 구분은 `/` 하나.
pub fn check_path(path: &str) -> Result<(), String> {
    check_rel(path, &["odpad"], "include")
}

/// [`check_path`] 의 글자 규칙을 확장자 목록(`exts`, 소문자)만 바꿔 다시 쓴다 — 파일 읽기·쓰기 함수(W7-6)가 같은 검사를 거친다. `what` 은 오류 글 머리말.
pub fn check_rel(path: &str, exts: &[&str], what: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("{what} 경로 '{path}' 를 쓸 수 없습니다: {why}"));
    if path.trim().is_empty() {
        return bad("비었습니다");
    }
    if path.chars().count() > MAX_PATH_CHARS {
        return bad("너무 깁니다");
    }
    if path.chars().any(char::is_control) {
        return bad("제어 문자가 들어 있습니다");
    }
    if path.contains(':') {
        return bad("드라이브 문자·대체 데이터 스트림(쌍점)은 쓸 수 없습니다");
    }
    if path.contains('\\') {
        return bad("역슬래시는 쓸 수 없습니다(UNC·긴 경로 접두 포함). 구분은 / 하나입니다");
    }
    if path.starts_with('/') {
        return bad("절대 경로는 쓸 수 없습니다");
    }
    for part in path.split('/') {
        match part {
            "" => return bad("빈 마디가 있습니다"),
            "." => return bad("'.' 마디가 있습니다"),
            ".." => return bad("문서 폴더 밖(상위 폴더)으로 나갈 수 없습니다"),
            _ if part.ends_with('.') || part.ends_with(' ') => return bad("끝이 점·공백인 이름이 있습니다"),
            _ if device_name(part) => return bad("장치 이름이 있습니다"),
            _ => {}
        }
    }
    let ext = path.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map(|(_, e)| e);
    if !ext.is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x))) {
        return bad(&if exts == ["odpad"] { "지금은 .odpad 문서만 가져옵니다".to_owned() } else { format!("지금은 .{} 파일만 쓸 수 있습니다", exts.join("/.")) });
    }
    Ok(())
}

/// Windows 예약 장치 이름(확장자 앞 글자가 CON·PRN·AUX·NUL·COM1~9·LPT1~9·COM¹²³·LPT¹²³, 대소문자 무시) — Microsoft 'Naming Files, Paths, and Namespaces'.
/// 끝 글자 정리는 유니코드 공백(`trim_end`)이다 — 웹 include.js 가 같은 집합으로 거울을 둔다.
fn device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end().to_ascii_uppercase();
    let numbered = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")).is_some_and(|n| {
        let mut chars = n.chars();
        matches!((chars.next(), chars.next()), (Some('1'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None))
    });
    numbered || matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
}

fn raw(spec: &Spec, key: &str) -> Result<Option<Json>, String> {
    match spec.get(key).map(serde_json::from_str::<Json>).transpose() {
        Ok(None | Some(Json::Null)) => Ok(None),
        Ok(Some(v)) => Ok(Some(v)),
        Err(e) => Err(format!("include '{key}' 값을 읽지 못했습니다: {e}")),
    }
}

fn text(spec: &Spec, key: &str) -> Result<Option<String>, String> {
    match raw(spec, key)? {
        None => Ok(None),
        Some(Json::String(s)) => Ok(Some(s)),
        Some(_) => Err(format!("include '{key}' 값은 글이어야 합니다")),
    }
}

/// 저장값 한 칸이 패드 정의 한 문장(`이름 := 값 글`)이고 오른쪽이 값 리터럴인가. 글이 여러 문장·다른 문장으로 새는 것도,
/// 이름 참조·함수 호출·산술이 호출한 문서의 이름 공간으로 새는 것도 막는다.
pub fn check_entry(name: &str, value: &str) -> Result<(), String> {
    use pad_parse::{Kind, Rhs, Source, Stmt, Target};
    if name.is_empty() || name.len() > MAX_NAME_BYTES || value.len() > MAX_TEXT_BYTES {
        return Err("저장값의 이름·값 길이가 맞지 않습니다".into());
    }
    match pad_parse::parse(&format!("{name} := {value}"), Kind::Statement) {
        Ok(Source::Statement(Stmt::Def { target: Target::Name(n), rhs: Rhs::Expr(e), show: None })) if n.to_string() == name && literal(&e) => Ok(()),
        _ => Err(format!("저장값 '{name}' 이 값 리터럴 정의 한 문장이 아닙니다")),
    }
}

/// 값 리터럴: 글, 유한한 실수 수량(숫자 [× SI 기본 단위 곱·나눗셈·거듭제곱], `cache_text` 가 만드는 꼴), 그 수량의 행렬.
fn literal(e: &pad_parse::Expr) -> bool {
    use pad_parse::Expr;
    match e {
        Expr::Str(_) => true,
        Expr::Matrix(rows) => !rows.is_empty() && rows.iter().flatten().all(quantity),
        _ => quantity(e),
    }
}

fn quantity(e: &pad_parse::Expr) -> bool {
    use pad_parse::{BinOp, Expr, UnOp};
    match e {
        Expr::Num(s) => s.parse::<f64>().is_ok_and(f64::is_finite),
        Expr::Paren(x) | Expr::Unary(UnOp::Neg, x) => quantity(x),
        Expr::Binary(BinOp::Mul(_) | BinOp::Div, a, b) => quantity(a) && unit(b),
        _ => false,
    }
}

/// 단위 인자: SI 기본 단위 이름(`UnitTable::si_text` 의 글, 화폐 축은 `$` 또는 환율표의 기준 화폐 이름), 그 거듭제곱(정수·`(n/d)`), 괄호 묶은 곱·나눗셈.
fn unit(e: &pad_parse::Expr) -> bool {
    use pad_parse::{BinOp, Expr};
    let digits = |e: &Expr| matches!(e, Expr::Num(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    match e {
        Expr::Ident(n) => matches!(n.to_string().as_str(), "m" | "kg" | "s" | "K" | "A" | "mol" | "cd") || pad_units::CURRENCIES.contains(&n.to_string().as_str()),
        Expr::Special(s) => s == "$",
        Expr::Paren(x) => unit_product(x),
        Expr::Binary(BinOp::Pow, base, p) => unit(base) && (digits(p) || matches!(&**p, Expr::Paren(q) if matches!(&**q, Expr::Binary(BinOp::Div, n, d) if digits(n) && digits(d)))),
        _ => false,
    }
}

fn unit_product(e: &pad_parse::Expr) -> bool {
    use pad_parse::{BinOp, Expr};
    match e {
        Expr::Binary(BinOp::Mul(_) | BinOp::Div, a, b) => unit_product(a) && unit(b),
        _ => unit(e),
    }
}

fn cache(spec: &Spec) -> Result<Option<Cache>, String> {
    let bad = |why: &str| format!("include cached_at 이 맞지 않습니다: {why}");
    Ok(match raw(spec, "cached_at")? {
        None => None,
        Some(Json::String(at)) => Some(Cache { at, values: Vec::new() }),
        Some(Json::Object(map)) => {
            if map.keys().any(|k| k != "at" && k != "values") {
                return Err(bad("모르는 키"));
            }
            let Some(Json::String(at)) = map.get("at") else { return Err(bad("at 이 글이 아닙니다")) };
            let mut values = Vec::new();
            match map.get("values") {
                None | Some(Json::Null) => {}
                Some(Json::Object(m)) if m.len() <= MAX_VALUES => {
                    for (k, v) in m {
                        let Json::String(v) = v else { return Err(bad("값이 글이 아닙니다")) };
                        check_entry(k, v).map_err(|e| bad(&e))?;
                        values.push((k.clone(), v.clone()));
                    }
                }
                Some(_) => return Err(bad("values 가 객체가 아니거나 너무 큽니다")),
            }
            Some(Cache { at: at.clone(), values })
        }
        Some(_) => return Err(bad("글 또는 {at, values} 여야 합니다")),
    })
}

/// `xref` 형 검사(새 편집 경계 전용): 없거나 null 이면 None, 아니면 `{watch?: 참거짓, cache?: {at: 글, hash: 글}}`.
/// 아는 키(`watch`·`cache.at`·`cache.hash`)의 형만 본다 — 모르는 안쪽 키는 거절하지 않고 원문 그대로 보존한다(다음 판의 키와 왕복, W7-11).
/// 파일에서 읽을 때(`parse`)는 이 검사 결과를 오류로 올리지 않는다 — 아는 키의 형이 틀린 모양은 원문으로 보존만 하고 xref 없는 include 처럼 동작한다.
fn xref_strict(spec: &Spec) -> Result<Option<Xref>, String> {
    let bad = |why: &str| format!("include xref 가 맞지 않습니다: {why}");
    let Some(raw) = raw(spec, "xref")? else { return Ok(None) };
    let Json::Object(map) = raw else { return Err(bad("객체여야 합니다")) };
    let watch = match map.get("watch") {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(_) => return Err(bad("watch 가 참/거짓이 아닙니다")),
    };
    let cache = match map.get("cache") {
        None | Some(Json::Null) => None,
        Some(Json::Object(c)) => {
            let get = |k: &str| match c.get(k) {
                Some(Json::String(s)) if s.len() <= MAX_TEXT_BYTES => Ok(s.clone()),
                _ => Err(bad("cache 의 at·hash 는 글이어야 합니다")),
            };
            Some(XrefCache { at: get("at")?, hash: get("hash")? })
        }
        Some(_) => return Err(bad("cache 가 객체가 아닙니다")),
    };
    Ok(Some(Xref { watch, cache }))
}

/// 경로(글자 검사 포함)와 방식만 읽는다 — 저장값은 보지 않는다. 새로고침이 깨진 저장값을 새것으로 덮을 수 있게 한다.
pub fn source(spec: &Spec) -> Result<(String, Mode), String> {
    let path = text(spec, "path")?.ok_or("include 경로가 없습니다")?;
    check_path(&path)?;
    let mode = match text(spec, "mode")?.as_deref() {
        None | Some("defs") => Mode::Defs, // 기본 defs `[AI 제안]`
        Some("values") => Mode::Values,
        Some(other) => return Err(format!("include mode '{other}' 는 defs·values 만 쓸 수 있습니다")),
    };
    Ok((path, mode))
}

/// 저장 모양을 읽는다. 경로 글자 검사도 한다 — 문제 있으면 그 영역의 오류 글(문서 전체는 열린다).
/// `xref` 는 아는 모양일 때만 뜻을 쓰고 아니면 None(오류 아님, 기준 판에서 `Region.extra` 로 보존만 되던 것과 같은 결과).
pub fn parse(spec: &Spec) -> Result<Parsed, String> {
    let (path, mode) = source(spec)?;
    Ok(Parsed { path, mode, cache: cache(spec)?, xref: xref_strict(spec).ok().flatten() })
}

/// 문서에 이미 있던 본문을 되돌리는 길(undo·redo·저널 복구)의 검사: 키 목록·JSON + `parse`. `xref` 는 읽을 때 받아들인 원문이므로 보지 않는다.
pub fn check_stored(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    parse(spec).map(|_| ())
}

/// 사용자의 새 편집(`kind/set`)이 받는 모양 검사: `check_stored` + `xref` 엄격 검사. 경로 규칙은 읽을 때도 다시 건다(파일이 이 검사를 안 거쳤을 수 있다).
pub fn check(spec: &Spec) -> Result<(), String> {
    check_stored(spec)?;
    xref_strict(spec).map(|_| ())
}

/// 새로 읽은 결과를 넣은 본문: `path`·`mode` 는 원문 그대로, `cached_at` 만 `{at, values}` 로 바꾼다(키 순서 path·mode·cached_at).
/// 만든 본문이 읽는 쪽(`parse`)의 상한·모양을 못 지키면 오류 — 읽지 못하는 캐시를 만들어 저장하지 않는다.
pub fn refreshed(spec: &Spec, at: &str, values: &[(String, String)]) -> Result<Spec, String> {
    let map: serde_json::Map<String, Json> = values.iter().map(|(k, v)| (k.clone(), Json::String(v.clone()))).collect();
    let cached = serde_json::json!({ "at": at, "values": map }).to_string();
    let mut fields: Vec<(String, String)> = spec.fields.iter().filter(|(k, _)| k != "cached_at").cloned().collect();
    fields.push(("cached_at".into(), cached));
    fields.sort_by_key(|(k, _)| KEYS.iter().position(|x| x == k));
    let made = Spec { fields };
    parse(&made).map_err(|e| format!("새 저장값을 만들 수 없습니다: {e}"))?;
    Ok(made)
}

/// 아는 모양의 `xref`(없거나 모르는 모양이면 None) — 저장값이 깨져도 읽는다(새로고침·감시가 쓴다).
pub fn xref_of(spec: &Spec) -> Option<Xref> {
    xref_strict(spec).ok().flatten()
}

/// 본문의 `xref.cache` 를 `{at, hash}` 로 바꾼 본문. 아는 모양의 `xref` 가 없으면 그대로 돌려준다(없던 `xref` 를 만들지 않는다).
/// `xref` 의 다른 키와 `cache` 안의 모르는 키는 지킨다.
pub fn with_xref_cache(spec: &Spec, at: &str, hash: &str) -> Result<Spec, String> {
    if xref_of(spec).is_none() {
        return Ok(spec.clone());
    }
    let Some(Json::Object(mut map)) = raw(spec, "xref")? else { return Ok(spec.clone()) };
    let cache = map.entry("cache").or_insert(Json::Null);
    if !cache.is_object() {
        *cache = serde_json::json!({});
    }
    if let Some(c) = cache.as_object_mut() {
        c.insert("at".into(), Json::String(at.into()));
        c.insert("hash".into(), Json::String(hash.into()));
    }
    let mut made = spec.clone();
    if let Some(field) = made.fields.iter_mut().find(|(k, _)| k == "xref") {
        field.1 = Json::Object(map).to_string();
    }
    xref_strict(&made)?;
    Ok(made)
}

/// 값을 저장값 글로: 지금은 표지 없는 스칼라 수량만(SI 값 + SI 기본 단위 글, 최단 왕복 표기라 값이 변하지 않는다).
/// 행렬·복소수·글·함수·온도 눈금·순환 표지 값은 None — 호출자가 '못 담은 이름'으로 알린다.
/// `currency` 는 값을 낸 문서의 화폐 축 단위 글(`UnitTable::currency_symbol`): 환율표가 있는 문서의 화폐 값은 기준 화폐 이름(`KRW`)을 달고 넘어가
/// 받는 문서가 자기 환율표로 환산한다(표에 없으면 `missing_rate`) — 수치만 넘어가 받는 문서의 기준 화폐로 다시 읽히지 않는다.
pub fn cache_text(value: &crate::Value, currency: &str) -> Option<String> {
    let crate::Value::Quantity { v, meta, .. } = value else { return None };
    if !v.is_finite() || meta.period != pad_units::Period::None || meta.affine != pad_units::Affine::None {
        return None;
    }
    let num = format!("{v:e}");
    if meta.dim.is_dimensionless() {
        return Some(if num.starts_with('-') { format!("({num})") } else { num });
    }
    // `1/s` 꼴(분자 없음)은 `(1e0 1/s)` 가 읽히지 않아 `(1e0/s)` 로 쓴다. 음수는 `(-3e0 m)` — 괄호 안 `(-3e0) m` 도 읽히지 않는다.
    let dim = pad_units::si_unit_text(&meta.dim, currency);
    Some(match dim.strip_prefix('1') {
        Some(rest) => format!("({num}{rest})"),
        None => format!("({num} {dim})"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(path: &str, extra: &[(&str, &str)]) -> Spec {
        let mut fields = vec![("path".to_string(), serde_json::to_string(path).unwrap_or_default())];
        fields.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Spec { fields }
    }

    #[test]
    fn edge_path_outside_folder_is_rejected() {
        for p in [
            "../a.odpad", "a/../../b.odpad", "a/..", "/a.odpad", "C:/a.odpad", "C:a.odpad", "c:\\a.odpad", "\\\\srv\\s\\a.odpad", "//srv/s/a.odpad",
            "\\\\?\\C:\\a.odpad", "\\\\?\\UNC\\s\\a.odpad", "a\\b.odpad", "a.odpad:stream", "a.odpad::$DATA", "a/./b.odpad", "a//b.odpad", "a./b.odpad",
            "a.odpad.", "a.odpad ", "dir /a.odpad", "con.odpad", "a/NUL.odpad", "COM1", "lpt9.x.odpad", "", "  ", "a.txt", "a", ".odpad.exe", "a\u{0}.odpad", "a\n.odpad",
        ] {
            assert!(check_path(p).is_err(), "거절해야 함: {p:?}");
        }
    }

    #[test]
    fn regression_plain_relative_paths_pass() {
        for p in ["a.odpad", "sub/dir/b.ODPAD", "한글 폴더/계산.odpad", "a b/c.d.odpad", "com0.odpad", "com10.odpad", "console.odpad"] {
            assert!(check_path(p).is_ok(), "통과해야 함: {p:?} {:?}", check_path(p));
        }
        assert!(check_path(&format!("{}.odpad", "a".repeat(MAX_PATH_CHARS))).is_err());
    }

    #[test]
    fn regression_parse_modes_and_cache_shapes() {
        assert_eq!(parse(&spec("a.odpad", &[])).map(|p| (p.mode, p.cache)), Ok((Mode::Defs, None)));
        assert_eq!(parse(&spec("a.odpad", &[("mode", "\"values\""), ("cached_at", "\"2026-11-09\"")])).map(|p| p.cache), Ok(Some(Cache { at: "2026-11-09".into(), values: vec![] })));
        let cached = r#"{"at":"2026-11-13T00:00:00Z","values":{"L":"(2e-1 m)","k":"3e0"}}"#;
        let p = parse(&spec("a.odpad", &[("mode", "\"values\""), ("cached_at", cached)]));
        assert_eq!(p.map(|p| p.cache.map(|c| c.values.len())), Ok(Some(2)));
        assert!(parse(&Spec::default()).is_err(), "경로 없음");
        assert!(parse(&spec("a.odpad", &[("mode", "\"all\"")])).is_err());
        assert!(parse(&spec("a.odpad", &[("mode", "1")])).is_err());
        assert!(parse(&spec("../a.odpad", &[])).is_err());
        // 저장값은 정의 한 문장이어야 한다
        for bad in [r#"{"at":"t","values":{"L":"1; M := 2"}}"#, r#"{"at":"t","values":{"L":"2","M := 3 ;":"1"}}"#, r#"{"at":"t","values":{"f(x)":"2"}}"#, r#"{"at":"t","values":{"L":5}}"#, r#"{"at":"t","zz":1}"#, "5", r#"{"values":{}}"#] {
            assert!(parse(&spec("a.odpad", &[("cached_at", bad)])).is_err(), "거절해야 함: {bad}");
        }
    }

    #[test]
    fn regression_refreshed_keeps_path_mode_and_order() {
        let s = spec("a.odpad", &[("cached_at", "\"old\""), ("mode", "\"values\"")]);
        let r = refreshed(&s, "t", &[("L".into(), "(2e-1 m)".into())]).unwrap_or_default();
        assert_eq!(r.fields.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["path", "mode", "cached_at"]);
        assert_eq!(check(&r), Ok(()));
        assert_eq!(parse(&r).map(|p| p.cache), Ok(Some(Cache { at: "t".into(), values: vec![("L".into(), "(2e-1 m)".into())] })));
    }

    /// 검토 2: 저장값은 값 리터럴(수량·실수 행렬·글)만. 이름 참조·함수 호출·산술·무한은 영역 오류.
    #[test]
    fn edge_cache_values_are_value_literals_only() {
        let with = |v: &str| parse(&spec("a.odpad", &[("cached_at", &json!({"at": "t", "values": {"x": v}}).to_string())]));
        for bad in ["foreign + 1", "f(2)", "1 / 0", "1e999", "foreign", "2 * 3", "(2e0 foreign)", "[1, f(2)]", "-foreign", "1 + 1", "(1e0 m^foreign)", "[1e999]", "1e0 / 0", "(2e0 m) + 1"] {
            assert!(with(bad).is_err(), "거절해야 함: {bad}");
        }
        for good in ["(2e-1 m)", "3e0", "(-3e0)", "\"글\"", "[1, 2; 3, 4]", "(3e0 kg*m/s^2)", "(1e0 m^(1/2))", "(-3e0 m)", "(1e0/s)", "(1e0/(s*K))", "(1e0 $)"] {
            assert!(with(good).is_ok(), "통과해야 함: {good} {:?}", with(good));
        }
    }

    /// 검토 5: 새로고침이 만드는 본문이 읽는 쪽 상한(값 10,000개·이름 256 B)을 지킨다 — 넘으면 오류.
    #[test]
    fn edge_refreshed_respects_read_limits() {
        let s = spec("a.odpad", &[("mode", "\"values\"")]);
        let many = |n: usize| (0..n).map(|i| (format!("v{i}"), "1e0".to_string())).collect::<Vec<_>>();
        for (n, ok) in [(MAX_VALUES - 1, true), (MAX_VALUES, true), (MAX_VALUES + 1, false)] {
            assert_eq!(refreshed(&s, "t", &many(n)).is_ok(), ok, "{n}개");
        }
        assert!(refreshed(&s, "t", &[("a".repeat(MAX_NAME_BYTES), "1e0".into())]).is_ok());
        assert!(refreshed(&s, "t", &[("a".repeat(MAX_NAME_BYTES + 1), "1e0".into())]).is_err());
        assert!(refreshed(&s, "t", &[("L".into(), "f(2)".into())]).is_err(), "읽을 수 없는 값은 만들지 않는다");
    }

    /// 검토 12: COM·LPT 뒤 위첨자 ¹²³ 도 예약 장치 이름(Microsoft 'Naming Files, Paths, and Namespaces').
    /// 검토 11: 끝 글자 정리는 유니코드 공백(Rust trim_end)이라 U+FEFF 는 정리하지 않고 U+3000 은 정리한다(웹 include.js 와 같은 시험 값).
    #[test]
    fn edge_device_names_superscripts_and_trim_set() {
        for bad in ["COM\u{b9}.odpad", "com\u{b2}.odpad", "a/LPT\u{b3}.x.odpad", "lpt\u{b9} .odpad", "CON\u{3000}.odpad", "NUL\u{a0}.odpad"] {
            assert!(check_path(bad).is_err(), "거절해야 함: {bad:?}");
        }
        for good in ["CON\u{feff}.odpad", "COM\u{b9}\u{b9}.odpad", "COM\u{2074}.odpad", "COM.odpad"] {
            assert!(check_path(good).is_ok(), "통과해야 함: {good:?} {:?}", check_path(good));
        }
    }

    #[test]
    fn regression_cache_text_roundtrips_dimension_and_value() {
        use crate::Value;
        use pad_units::{Axis, Dim, Meta};
        let q = |v: f64, dim: Dim| Value::Quantity { v, meta: Meta::linear(dim), validity: crate::Validity::default() };
        let length = cache_text(&q(0.1, Dim::base(Axis::Length)), "$");
        assert_eq!(length.as_deref(), Some("(1e-1 m)"));
        assert_eq!(cache_text(&q(-3.0, Dim::default()), "$").as_deref(), Some("(-3e0)"));
        assert_eq!(cache_text(&Value::Bool(true), "$"), None);
        assert_eq!(cache_text(&q(f64::NAN, Dim::default()), "$"), None);
        assert_eq!(cache_text(&q(f64::INFINITY, Dim::default()), "$"), None);
        assert!(check_entry("L", &length.unwrap_or_default()).is_ok());
        // 만든 글은 모두 읽혀야 한다(검토 5): 음수 단위 수량, 분자 없는 단위, 합성 단위
        // 축 순서: 길이·질량·시간·온도·전류·물질량·광도·통화
        for (v, dim) in [(-3.0, [1, 0, 0, 0, 0, 0, 0, 0]), (2.5, [0, 0, -1, 0, 0, 0, 0, 0]), (-2.5, [0, 0, -1, 0, 0, 0, 0, 0]), (1e-7, [1, 1, -2, 0, 0, 0, 0, 0]), (4.0, [0, 0, -1, -1, 0, 0, 0, 0])] {
            let dim = Dim::from_integers(dim);
            let text = cache_text(&q(v, dim), "$").unwrap_or_default();
            assert!(check_entry("L", &text).is_ok(), "읽혀야 함: {text}");
        }
    }
}
