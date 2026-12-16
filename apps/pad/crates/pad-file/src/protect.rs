//! 배포용 저장(design-plan 7.1 '보호가 보안이 아님', W6-3 P2-X6 `[사용자 2026-11-13]` '결과만 보이는 영역으로').
//!
//! 보호 구역(`area.protected`, 하위 구역 포함)의 영역을 모두 정적 영역(`frozen`, `pad_core::regions::frozen`)으로 바꾼 사본을
//! '다른 이름으로'만 쓴다 — 식·입력은 사본에 남지 않고 원본은 덮어쓰지 않는다. 보호 구역 밖은 그대로(받는 쪽이 다시 계산한다).
//! 사본의 `meta.protected` 는 참이다(파일 판 1.5 이상 — 지금은 1.6, 원래 부 판이 더 높으면 그 판을 유지 — 하향 저장 없음).
//!
//! 결과는 호출자(pad-app)가 화면에 보낸 모양(`result_json`)으로 받는다 — 새 그리기 코드를 만들지 않고 기존 결과 줄을 다시 쓰려는 것이다.
//! 결과가 없는(계산 안 됨·오류·낡은·불완전) 보호 영역이 하나라도 있으면 어느 영역인지 알리고 쓰지 않는다 — 낡은 값을 굳히지 않는다.
//!
//! 원칙: 사본에는 보호 영역의 식·입력 원문이 어느 경로로도 남지 않는다. 확신할 수 없으면 쓰기 전에 거절한다(원본은 그대로).
//! - 결과는 '남길 키 허용 목록'(`text` 하나 — 정적 영역 화면 frozen.js 가 그리는 것)만 굳힌다. 기호 결과(`symbolic`, 식이 그대로 실림)는 거절한다
//!   `[AI 제안: 거절 — 기호 결과를 그대로 보일지는 사용자에게 물을 값]`.
//! - 보호 구역 안 모든 영역(글·이미 정적인 영역 포함)과 보호 구역 자체의 모르는 키(`extra`)는 버린다. 보호 구역이 있는 문서의 문서 수준 모르는 키
//!   (최상위·meta·page·format_version)는 무엇이 든지 알 수 없어 거절한다. 메모·태그·글 영역 본문은 화면에 보이는 글이라 남긴다
//!   `[AI 제안: 메모·태그·글 본문은 남김]`.
//! - 자산은 사본이 실제로 가리키는 것만 복사하고(`assets::save_exact`), 어느 자산을 가리킬지 모르는 영역이 있으면 거절한다. 대상 옆 `.journal`·`.results.json`
//!   (이름 규칙은 pad-app `sym::results_path`·`journal_path_of`)이 이미 있거나 두 자산 폴더가 겹치면 거절한다(지우지 않는다 — 복구 기록일 수 있다).
use crate::{BOARD_FORMAT_VERSION, Error, FORMAT_VERSION, Result, assets};
use pad_core::{Document, Engine, Evaluation, Region, RegionBody, Section, SectionKind, Validity, Value, regions};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

fn invalid(why: impl Into<String>) -> Error {
    Error::Invalid { at: "배포용 저장".into(), why: why.into() }
}

/// 엔진의 현재 문서·결과로 배포용 사본 문서를 만든다. 엔진에 계산하지 않은 편집이 있으면 거부한다.
pub fn seal(engine: &Engine, shown: &dyn Fn(&str, &Evaluation) -> Json, units: &UnitTable) -> Result<Document> {
    if engine.stale() {
        return Err(invalid("계산하지 않은 편집이 있습니다. 먼저 계산한 뒤 배포용으로 저장하세요"));
    }
    let mut included = Vec::new();
    included_defs(&engine.document().sections, false, engine, &mut included);
    if !included.is_empty() {
        return Err(invalid(format!("보호 영역의 결과를 굳힐 수 없습니다 — {}", included.join("; "))));
    }
    seal_with(engine.document(), &engine.results().regions, shown, units)
}

/// 보호 구역 안 include 가 가져온 정의는 사본에 담을 수 없다 — 정적 영역은 영역 하나에 값 하나(이름이 둘 이상이면 읽을 때 오류)라
/// 가져온 이름 여럿을 한 영역에 못 싣고, 그냥 두면 아래 영역이 그 이름을 잃는다(`[AI 제안: 담지 않고 거절 — 영역을 나눠 굳히는 길은 사용자에게 물을 값]`).
/// 아직 읽히지 않은 defs include 도 거절한다(아래). 읽었는데 정의가 0줄(빈 문서)·계산 끔·읽기 오류는 이름을 주지 않으므로 지나간다.
fn included_defs(sections: &[Section], inherited: bool, engine: &Engine, out: &mut Vec<String>) {
    for s in sections {
        let protected = inherited || s.area.protected;
        for r in s.regions.iter().filter(|r| protected && r.calc_on) {
            let RegionBody::Include(spec) = &r.body else { continue };
            let loaded = engine.include_loaded(&r.id);
            // defs 가 아직 안 읽혔으면(읽은 기록이 없거나 경로가 다름) 가져올 이름이 몇 개일지 모른다 — 읽은 뒤 원본에만 생길 이름이 사본에 없지 않게 거절한다.
            // 경로가 깨진·빈 include 는 parse 가 오류라 여기 걸리지 않는다(영역 결과 오류가 따로 거절한다).
            if let Ok(p) = regions::include::parse(spec)
                && p.mode == regions::include::Mode::Defs
                && loaded.is_none_or(|l| l.path != p.path)
            {
                out.push(format!("영역 {}: 보호 구역 안의 include 가 아직 읽히지 않았습니다 — 잠시 뒤 다시 저장하세요", r.id));
                continue;
            }
            let loads: regions::include::Loads = loaded.map(|l| (r.id.clone(), l.clone())).into_iter().collect();
            if let Ok(lines) = regions::include::lines(&r.id, spec, &loads)
                && !lines.is_empty()
            {
                out.push(format!("영역 {}: 보호 구역 안의 include 가 가져온 정의 {}줄은 사본에 담을 수 없습니다 — include 를 보호 구역 밖으로 옮기거나 보호를 풀고 저장하세요", r.id, lines.len()));
            }
        }
        included_defs(&s.children, protected, engine, out);
    }
}

pub(crate) fn seal_with(doc: &Document, results: &BTreeMap<String, Evaluation>, shown: &dyn Fn(&str, &Evaluation) -> Json, units: &UnitTable) -> Result<Document> {
    let mut sealed = doc.clone();
    let mut refused = Vec::new();
    if any_protected(&doc.sections) {
        let level = [("최상위", &doc.meta.root_extra), ("meta", &doc.meta.extra), ("meta.page", &doc.meta.page_extra), ("meta.format_version", &doc.meta.version_extra)];
        for (at, raw) in level {
            if !raw.is_empty() {
                refused.push(format!("문서 수준 모르는 키({at})가 있어 식이 숨어 있는지 알 수 없습니다"));
            }
        }
    }
    for s in &mut sealed.sections {
        seal_section(s, false, results, shown, units, &mut refused);
    }
    if !refused.is_empty() {
        return Err(invalid(format!("보호 영역의 결과를 굳힐 수 없습니다 — {}", refused.join("; "))));
    }
    sealed.meta.protected = true;
    // 배포용 사본은 보드(카드 배치·제목·보기 설정)를 싣지 않는다 — 보드 원문에는 보호 구역의 식·입력이 섞인 글이 들 수 있어 굳힌 값만 남기는 이 사본에 못 담는다. 판 번호도 보드가 없는 판으로 맞춘다.
    sealed.board.clear();
    let was = doc.meta.format_version.max(FORMAT_VERSION);
    sealed.meta.format_version = if was == BOARD_FORMAT_VERSION && !doc.board.is_empty() { FORMAT_VERSION } else { was }; // 그 밖에는 부 판을 낮추지 않는다
    Ok(sealed)
}

fn any_protected(sections: &[Section]) -> bool {
    sections.iter().any(|s| s.area.protected || any_protected(&s.children))
}

fn seal_section(s: &mut Section, inherited: bool, results: &BTreeMap<String, Evaluation>, shown: &dyn Fn(&str, &Evaluation) -> Json, units: &UnitTable, refused: &mut Vec<String>) {
    let protected = inherited || s.area.protected;
    if protected {
        // 숨김 조건식은 식이라 사본에 남길 수 없다 — 숨김 여부만 굳히는 길은 아직 없다.
        if let SectionKind::HiddenIf(_) = &s.kind {
            refused.push(format!("구역 {}: 숨김 조건 구역은 보호 구역으로 배포용 저장을 지원하지 않습니다", s.id));
        }
        s.extra.clear(); // 보호 구역 자체의 모르는 키는 무엇이 들었는지 알 수 없다
        for r in &mut s.regions {
            match seal_region(r, results, shown, units) {
                Ok(sealed) => *r = sealed,
                Err(why) => refused.push(format!("영역 {}: {why}", r.id)),
            }
        }
    }
    for c in &mut s.children {
        seal_section(c, protected, results, shown, units, refused);
    }
}

/// 결과 표시 모양에서 남기는 것: 허용 목록 `text`(문자열) 하나. 대입값 줄(`steps`)·보고(`selector`·`mechanism`)·비고·원인 같은 나머지는 식·입력이 섞일 수 있어 버린다.
/// 식이 그대로 실린 기호 결과(`symbolic`)는 걸러 낼 수 없으니 거절한다.
fn display_only(result: Json) -> std::result::Result<Json, String> {
    let Json::Object(map) = result else { return Err("결과 표시 모양이 객체가 아닙니다".into()) };
    if map.contains_key("symbolic") {
        return Err("기호 결과(식이 그대로 실림)는 배포용으로 굳힐 수 없습니다".into());
    }
    Ok(Json::Object(map.into_iter().filter(|(k, v)| k.as_str() == "text" && v.is_string()).collect()))
}

/// 영역 하나를 사본용으로. 계산 영역은 정적 영역으로, 글·이미 정적인 영역은 모르는 키를 버리고(정적 영역은 결과도 허용 목록으로 다시 거른다) 그대로.
fn seal_region(r: &Region, results: &BTreeMap<String, Evaluation>, shown: &dyn Fn(&str, &Evaluation) -> Json, units: &UnitTable) -> std::result::Result<Region, String> {
    match &r.body {
        // 글은 식이 아니라 읽는 내용이다(인라인 수식은 조판만, 계산에 안 낀다). 본문은 화면에 보이는 글이라 남긴다.
        RegionBody::Text(_) => return Ok(Region { extra: String::new(), ..r.clone() }),
        RegionBody::Frozen(spec) => {
            let mut spec = spec.clone();
            if let Some(raw) = spec.get("result") {
                let kept = display_only(serde_json::from_str(raw).map_err(|e| format!("정적 영역의 결과가 깨졌습니다: {e}"))?)?;
                spec.fields.iter_mut().filter(|(k, _)| k == "result").for_each(|(_, v)| *v = kept.to_string());
            }
            return Ok(Region { extra: String::new(), body: RegionBody::Frozen(spec), ..r.clone() });
        }
        RegionBody::Unknown(_) => return Err("모르는 종류라 식이 있는지 알 수 없어 굳힐 수 없습니다".into()),
        _ => {}
    }
    let e = results.get(&r.id).ok_or("결과가 없습니다(계산하지 않았거나 지원 전 종류)")?;
    if let Value::Error { msg, .. } = &e.value {
        return Err(format!("결과가 오류입니다: {msg}"));
    }
    if e.value.validity() != Validity::Complete {
        return Err("결과가 낡았거나 불완전합니다".into());
    }
    if let Value::Record { fields, .. } = &e.value
        && fields.contains_key("symbolic")
    {
        return Err("기호 결과(식이 그대로 실림)는 배포용으로 굳힐 수 없습니다".into());
    }
    let result = display_only(shown(&r.id, e))?;
    // 이름이 하나일 때만 값을 리터럴로 굳힌다(한 영역 값 하나가 이름 하나의 값이다). 리터럴이 안 되면 null.
    let names = regions::defines(r, &|n| units.is_unit(n));
    let literal = match names.as_slice() {
        [_] => regions::frozen::literal(&e.value, units),
        _ => None,
    };
    let values: serde_json::Map<String, Json> = names.iter().map(|n| (n.clone(), literal.clone().map_or(Json::Null, Json::from))).collect();
    let spec = pad_core::RawSpec {
        fields: vec![
            ("kind".into(), json!(regions::name(&r.body)).to_string()),
            ("sha256".into(), json!(input_hash(r)?).to_string()),
            ("result".into(), result.to_string()),
            ("values".into(), Json::Object(values).to_string()),
        ],
    };
    Ok(Region { id: r.id.clone(), calc_on: true, body: RegionBody::Frozen(spec), tags: r.tags.clone(), memo: r.memo.clone(), canvas: r.canvas, ..Region::default() })
}

/// JSON 객체 키를 재귀적으로 정렬한다(배열 순서는 뜻이 있어 그대로).
fn sorted(v: Json) -> Json {
    match v {
        Json::Object(map) => {
            let mut pairs: Vec<_> = map.into_iter().collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            Json::Object(pairs.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Json::Array(items) => Json::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

/// 식·입력의 sha256: 화면 배치(tags·memo·canvas)를 뺀 영역 정규 직렬화(`.odpad` 영역 JSON, 객체 키는 재귀 정렬)의 해시 —
/// 같은 내용이면 파일 속 키 순서가 달라도 같은 해시다.
fn input_hash(r: &Region) -> std::result::Result<String, String> {
    let bare = Region { tags: Vec::new(), memo: String::new(), canvas: None, ..r.clone() };
    let text = sorted(crate::encode::encode_region(&bare, "region").map_err(|e| e.to_string())?).to_string();
    Ok(assets::id_of(text.as_bytes()))
}

/// 두 경로가 같은 파일을 가리키는가: 대소문자·`.`/`..`·8.3 짧은 이름·연결(symlink·junction)을 `canonicalize` 로 풀어 비교한다.
/// 아직 없는 대상은 그 폴더를 풀고 파일 이름을 붙여 비교한다(Windows 는 대소문자 무시). 풀 수 없으면 오류 — 같다고 보고 거부하는 쪽이 안전하다.
fn same_file(a: &Path, b: &Path) -> io::Result<bool> {
    fn resolved(p: &Path) -> io::Result<PathBuf> {
        match fs::canonicalize(p) {
            Ok(c) => Ok(c),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let name = p.file_name().ok_or(e)?;
                let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
                Ok(fs::canonicalize(dir)?.join(name))
            }
            Err(e) => Err(e),
        }
    }
    let (a, b) = (resolved(a)?, resolved(b)?);
    Ok(if cfg!(windows) { a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() } else { a == b })
}

/// 배포용 저장: 사본을 `dest` 에 쓴다('다른 이름으로'만). `source` 는 지금 열린 원본 경로(저장한 적 없으면 None) — 같은 파일이면 거부한다.
/// 대상이 이미 있을 때의 바깥 변경 확인은 `before_rename`(`write_guarded` 와 같은 길)이 맡는다. 자산은 사본이 가리키는 것만 원본에서 복사한다(`assets::save_exact`).
pub fn export_protected(
    engine: &Engine,
    shown: &dyn Fn(&str, &Evaluation) -> Json,
    units: &UnitTable,
    source: Option<&Path>,
    dest: &Path,
    before_rename: &dyn Fn() -> io::Result<()>,
) -> Result<assets::SaveReport> {
    // 사본은 보드를 싣지 않는 계산서라 `.odboard`(보드가 있어야 하는 파일) 이름으로는 저장하지 않는다.
    if dest.extension().is_some_and(|e| e.eq_ignore_ascii_case("odboard")) {
        return Err(invalid("배포용 사본은 보드를 싣지 않는 계산서라 .odboard 로 저장할 수 없습니다. .odpad 이름을 고르세요"));
    }
    if let Some(src) = source
        && (same_file(src, dest)? || same_file(&assets::dir_of(src), &assets::dir_of(dest))?)
    {
        return Err(invalid("원본과 같은 파일(또는 같은 자산 폴더)에는 배포용으로 저장할 수 없습니다. 다른 이름을 고르세요(원본은 덮어쓰지 않습니다)"));
    }
    // 대상 옆의 저널(바탕 문서 전체)·기호 결과 파일은 이전 원문을 품었을 수 있다 — 지우지 않고 거절한다.
    for suffix in [".journal", ".results.json"] {
        let mut name = dest.as_os_str().to_owned();
        name.push(suffix);
        let side = PathBuf::from(name);
        match fs::symlink_metadata(&side) {
            Ok(_) => return Err(invalid(format!("대상 옆에 {} 파일이 이미 있습니다. 복구 기록일 수 있어 지우지 않으니, 확인하고 치우거나 다른 이름을 고르세요", side.file_name().unwrap_or_default().to_string_lossy()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let sealed = seal(engine, shown, units)?;
    if let Some(src) = source
        && assets::has_assets(src)
    {
        let unsure = assets::undecidable(&sealed);
        if !unsure.is_empty() {
            return Err(invalid(format!("원본 자산 중 어느 것을 가리키는지 알 수 없는 영역이 있어 자산을 복사할 수 없습니다 — 영역 {}", unsure.join(", "))));
        }
    }
    assets::save_exact(dest, &sealed, source, before_rename)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 식 원문이 들어 있는 종류들(엔진이 아직 평가하지 않는 종류는 결과를 손으로 만든다 — 사본 쓰기만 본다).
    const SOURCES: [&str; 6] = ["=xs*987.5", "prog_leak ← 321", "find(solve_leak_x, 77)", "0.6 m + selector_leak", "ctl_leak > 5", "dim_leak + 9 mm"];

    fn doc() -> Document {
        let text = json!({
            "id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
            "sections": [{"id": "s", "kind": "flow", "area": {"protected": true}, "children": [], "regions": [
                {"id": "t1", "type": "table", "calc_on": true, "columns": [{"name": "xs"}, {"name": "ys"}], "cells": [["1", SOURCES[0]]]},
                {"id": "p1", "type": "program", "calc_on": true, "source": SOURCES[1], "name": "f(n)"},
                {"id": "v1", "type": "solve", "calc_on": true, "source": SOURCES[2], "section": "s"},
                {"id": "r1", "type": "selector", "calc_on": true, "tool_id": "ballscrew", "inputs": {"stroke_mm": SOURCES[3]}},
                {"id": "c1", "type": "control", "calc_on": true, "kind": "slider", "bind": "L", "source": SOURCES[4]},
                {"id": "d1", "type": "drawing", "calc_on": true, "shapes": [{"id": "l1", "kind": "line", "len": SOURCES[5]}]}
            ]}]
        });
        crate::from_str(&text.to_string()).unwrap().0
    }

    fn shown(_: &str, e: &Evaluation) -> Json {
        json!({"text": format!("{:?}", e.value), "steps": SOURCES[0]})
    }

    #[test]
    fn golden_x6_every_kind_leaves_no_input_text() {
        let doc = doc();
        let results: BTreeMap<_, _> = ["t1", "p1", "v1", "r1", "c1", "d1"].iter().map(|id| ((*id).to_owned(), Evaluation::from(Value::number(1.0)))).collect();
        let sealed = seal_with(&doc, &results, &shown, &UnitTable::builtin()).unwrap();
        let text = crate::to_string(&sealed).unwrap();
        for secret in SOURCES {
            assert!(!text.contains(secret), "식이 남음: {secret}\n{text}");
        }
        assert_eq!(text.matches("\"type\": \"frozen\"").count(), 6);
        for kind in ["table", "program", "solve", "selector", "control", "drawing"] {
            assert!(text.contains(&format!("\"kind\": \"{kind}\"")), "원래 종류가 없음: {kind}");
        }
    }

    /// 8.3 짧은 이름 철자: 시험 폴더 볼륨은 짧은 이름을 안 만들 수 있어, 읽기만 하는 시스템 폴더(`C:\PROGRA~1` = `C:\Program Files`)로 본다.
    #[cfg(windows)]
    #[test]
    fn edge_short_8_3_spelling_is_the_same_file() {
        let (short, long) = (Path::new(r"C:\PROGRA~1"), Path::new(r"C:\Program Files"));
        if !short.exists() || !long.exists() {
            eprintln!("PROGRA~1 이 없는 PC — 건너뜀");
            return;
        }
        assert!(same_file(short, long).unwrap());
        assert!(same_file(Path::new(r"c:\program files\.\"), long).unwrap());
        assert!(!same_file(Path::new(r"C:\Windows"), long).unwrap());
    }

    #[test]
    fn edge_kinds_without_a_result_are_refused_together() {
        let err = seal_with(&doc(), &BTreeMap::new(), &shown, &UnitTable::builtin()).unwrap_err().to_string();
        for id in ["t1", "p1", "v1", "r1", "c1", "d1"] {
            assert!(err.contains(&format!("영역 {id}")), "{err}");
        }
    }

    /// 결함 1(rv1-w6-x6): 식이 남은 기호 결과(`symbolic` 필드가 있는 레코드)는 화면 모양 `shown` 이 무엇이든 거절한다.
    #[test]
    fn regression_x6_symbolic_record_value_is_refused_for_every_region() {
        let mut record = Value::Record { fields: Default::default(), validity: Validity::Complete };
        if let Value::Record { fields, .. } = &mut record {
            fields.insert("symbolic".into(), Value::Bool(true));
            fields.insert("text".into(), Value::Str("secret_x + 1".to_owned().into()));
        }
        let results: BTreeMap<_, _> = ["t1", "p1", "v1", "r1", "c1", "d1"].iter().map(|id| ((*id).to_owned(), Evaluation::from(record.clone()))).collect();
        let err = seal_with(&doc(), &results, &|_, _| json!({"text": "5"}), &UnitTable::builtin()).unwrap_err().to_string();
        for id in ["t1", "p1", "v1", "r1", "c1", "d1"] {
            assert!(err.contains(&format!("영역 {id}")) && err.contains("기호"), "{id}: {err}");
        }
    }

    /// 결함 8(rv1-w6-x6): 같은 내용에 JSON 키 순서만 다른 영역은 같은 해시를 낸다(원문 키·selector inputs 키 순서).
    #[test]
    fn regression_x6_hash_ignores_json_key_order() {
        let build = |program: serde_json::Value, selector: serde_json::Value| {
            let text = json!({
                "id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
                "sections": [{"id": "s", "kind": "flow", "area": {"protected": true}, "children": [], "regions": [program, selector]}]
            });
            crate::from_str(&text.to_string()).unwrap().0
        };
        let a = build(
            json!({"id": "p1", "type": "program", "calc_on": true, "source": SOURCES[1], "name": "f(n)"}),
            json!({"id": "r1", "type": "selector", "calc_on": true, "tool_id": "ballscrew", "inputs": {"a": "1", "b": "2"}}),
        );
        let b = build(
            json!({"id": "p1", "type": "program", "calc_on": true, "name": "f(n)", "source": SOURCES[1]}),
            json!({"id": "r1", "type": "selector", "tool_id": "ballscrew", "calc_on": true, "inputs": {"b": "2", "a": "1"}}),
        );
        let results: BTreeMap<_, _> = ["p1", "r1"].iter().map(|id| ((*id).to_owned(), Evaluation::from(Value::number(1.0)))).collect();
        let hashes = |doc: &Document| -> Vec<String> {
            let sealed = seal_with(doc, &results, &shown, &UnitTable::builtin()).unwrap();
            let hash = |r: &Region| match &r.body {
                RegionBody::Frozen(spec) => spec.get("sha256").unwrap_or_default().to_owned(),
                _ => String::new(), // 정적 영역이 아니면 빈 글 — 아래 단언이 64자를 요구해 걸린다
            };
            sealed.sections[0].regions.iter().map(hash).collect()
        };
        assert_eq!(hashes(&a), hashes(&b));
        assert!(hashes(&a).iter().all(|h| h.trim_matches('"').len() == 64)); // 원문은 JSON 글(따옴표 포함)
    }

    #[test]
    fn regression_partial_or_stale_results_are_not_frozen() {
        let units = UnitTable::builtin();
        let mut stale = Evaluation::from(Value::number(1.0));
        if let Value::Quantity { validity, .. } = &mut stale.value {
            *validity = Validity::Stale;
        }
        let results: BTreeMap<_, _> = [("m1".to_owned(), stale)].into();
        let (doc, _) = crate::from_str(r#"{"id":"d","meta":{"format_version":{"major":1,"minor":7}},"sections":[{"id":"s","kind":"flow","area":{"protected":true},"regions":[{"id":"m1","type":"math","calc_on":true,"source":"a := 1"}],"children":[]}]}"#).unwrap();
        let err = seal_with(&doc, &results, &shown, &units).unwrap_err().to_string();
        assert!(err.contains("영역 m1") && err.contains("낡았"), "{err}");
    }
}
