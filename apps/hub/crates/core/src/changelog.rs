//! 판별 업데이트 내역 — `data/changelog.json`(저장소, 실행 파일에 포함)을 읽어 앱 머리 버전 글자의 툴팁·[더 보기] 창에
//! 쓸 글을 만든다. 원본: drawbom/core/changelog.py (사용자 요청 2026-09-29)
//!
//! - 항목의 `apps` 태그로 프로그램별로 거른다(DrawBOM_filer 는 "filer" 항목만 — 태그가 없으면 DrawBOM 것).
//!   항목이 하나도 안 남은 판은 뺀다.
//! - 실행 중인 판([`VERSION`])보다 새 판은 보이지 않는다(아직 안 낸 판의 자리 항목 등).
//! - `placeholder` 항목(다음 단계에서 확정할 자리)은 보이지 않는다.
//!
//! 파이썬 판은 `drawbom/changelog.json` 을 실행 때 읽지만 Rust 판은 컴파일 때 `data/changelog.json` 을 넣는다
//! ([`embedded`]). 파일은 파이썬 판(1.43.2)의 것 위에 이 판의 2.0.0 항목을 더한 것이다.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::py::truthy;

/// 이 판의 번호(워크스페이스 판 번호).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const TOOLTIP_LIMIT: usize = 5;
/// `(프로그램 내부 이름, 항목 태그)` — 원본 `APP_TAGS`.
const APP_TAGS: [(&str, &str); 2] = [("DrawBOM", "drawbom"), ("DrawBOM_filer", "filer")];

const EMBEDDED: &str = include_str!("data/changelog.json");

/// 판 번호 비교 키 — "1.25.0" → [1, 25, 0, 0](숫자가 아닌 조각은 0, 네 조각까지 0 으로 채움).
pub fn vkey(v: &str) -> Vec<u128> {
    let mut out: Vec<u128> = v
        .split('.')
        .map(|part| if !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()) { part.parse().unwrap_or(u128::MAX) } else { 0 })
        .collect();
    while out.len() < 4 {
        out.push(0);
    }
    out
}

/// 한 판의 내역(거른 뒤).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub version: String,
    pub date: String,
    pub items: Vec<String>,
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

fn parse_versions(text: &str) -> Vec<Value> {
    let Ok(raw) = serde_json::from_str::<Value>(text) else { return vec![] };
    match raw.get("versions") {
        Some(Value::Array(vs)) => vs.iter().filter(|v| v.is_object() && v.get("version").is_some_and(truthy)).cloned().collect(),
        _ => vec![],
    }
}

/// 파일의 판 목록(원본 모양). 없거나 깨졌으면 [].
pub fn load(path: &Path) -> Vec<Value> {
    fs::read_to_string(path).map(|t| parse_versions(&t)).unwrap_or_default()
}

/// 실행 파일에 들어 있는 판 목록.
pub fn embedded() -> Vec<Value> {
    parse_versions(EMBEDDED)
}

/// `app`("drawbom"·"filer" 또는 프로그램 내부 이름)의 내역 — `current` 판까지, 최신 판부터.
pub fn for_app(app: &str, current: &str, data: &[Value]) -> Vec<Entry> {
    let tag = APP_TAGS.iter().find(|(n, _)| *n == app).map(|(_, t)| *t).unwrap_or(app);
    let cur = vkey(current);
    let mut out: Vec<Entry> = Vec::new();
    for v in data {
        let version = py_str(&v["version"]);
        if vkey(&version) > cur {
            continue;
        }
        let mut items: Vec<String> = Vec::new();
        if let Some(Value::Array(list)) = v.get("items") {
            for it in list {
                match it {
                    Value::String(s) => {
                        if tag == "drawbom" {
                            items.push(s.clone()); // 태그 없는 문자열 항목은 DrawBOM 것
                        }
                    }
                    Value::Object(o) => {
                        let text = o.get("text");
                        let placeholder = o.get("placeholder").is_some_and(truthy);
                        if text.is_some_and(truthy) && !placeholder && apps_match(o.get("apps"), tag) {
                            items.push(py_str(text.unwrap()));
                        }
                    }
                    _ => {}
                }
            }
        }
        if !items.is_empty() {
            let date = v.get("date").filter(|d| truthy(d)).map(py_str).unwrap_or_default();
            out.push(Entry { version, date, items });
        }
    }
    out.sort_by_key(|e| std::cmp::Reverse(vkey(&e.version)));
    out
}

/// `tag in (it.get("apps") or ["drawbom"])` — 비었거나 없으면 DrawBOM 것.
fn apps_match(apps: Option<&Value>, tag: &str) -> bool {
    match apps {
        None => tag == "drawbom",
        Some(a) if !truthy(a) => tag == "drawbom",
        Some(Value::Array(list)) => list.iter().any(|x| x.as_str() == Some(tag)),
        Some(Value::String(s)) => s.contains(tag), // 파이썬 `in` 은 글자면 부분 글 검사
        Some(_) => false,
    }
}

pub fn entry_text(e: &Entry) -> String {
    let head = if e.date.is_empty() { format!("v{}", e.version) } else { format!("v{}  ({})", e.version, e.date) };
    let mut lines = vec![head];
    lines.extend(e.items.iter().map(|t| format!("  · {t}")));
    lines.join("\n")
}

/// `(툴팁 글, 더 있는가)`. 최신 `limit` 판 + 더 있으면 마지막 줄에 안내.
pub fn tooltip_text(entries: &[Entry], limit: usize) -> (String, bool) {
    if entries.is_empty() {
        return ("업데이트 내역이 없습니다".to_string(), false);
    }
    let shown = &entries[..entries.len().min(limit)];
    let more = entries.len() > limit;
    let mut text = format!("업데이트 내역 (최신 판부터)\n\n{}", shown.iter().map(entry_text).collect::<Vec<_>>().join("\n\n"));
    text.push_str("\n\n");
    if more {
        text.push_str(&format!("… 이전 판 {}개 더 보기 — 버전 글자를 누르세요", entries.len() - limit));
    } else {
        text.push_str("버전 글자를 누르면 창으로 봅니다");
    }
    (text, more)
}

pub fn full_text(entries: &[Entry]) -> String {
    if entries.is_empty() {
        "업데이트 내역이 없습니다".to_string()
    } else {
        entries.iter().map(entry_text).collect::<Vec<_>>().join("\n\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // 파이썬 원본이 같은 파일을 거른 결과(testdata/changelog_expected.json — make_fixtures.py)
    const EXPECTED: &str = include_str!("../testdata/changelog_expected.json");

    fn to_entries(v: &Value) -> Vec<Entry> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|e| Entry {
                version: e["version"].as_str().unwrap().into(),
                date: e["date"].as_str().unwrap().into(),
                items: e["items"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().into()).collect(),
            })
            .collect()
    }

    #[test]
    fn matches_python_output_for_every_case() {
        let exp: Value = serde_json::from_str(EXPECTED).unwrap();
        let data = embedded();
        assert_eq!(data.len(), 83); // 파이썬 판 82개 + 이 판 2.0.0
        for (key, case) in exp.as_object().unwrap() {
            let (app, cur) = key.split_once('@').unwrap();
            let got = for_app(app, cur, &data);
            assert_eq!(got, to_entries(&case["entries"]), "{key}");
            if let Some(t) = case.get("tooltip") {
                let (text, more) = tooltip_text(&got, TOOLTIP_LIMIT);
                assert_eq!((text.as_str(), more), (t[0].as_str().unwrap(), t[1].as_bool().unwrap()), "{key}");
            }
            if let Some(f) = case.get("full") {
                assert_eq!(full_text(&got), f.as_str().unwrap(), "{key}");
            }
        }
    }

    #[test]
    fn this_version_entry_is_shown_for_drawbom_only() {
        let data = embedded();
        let d = for_app("drawbom", "2.0.0", &data);
        assert_eq!(d[0].version, "2.0.0");
        assert_eq!(d[0].items.len(), 14); // R0763 둘(할 일 필터·도면 검색 최신순), 뜨는 메뉴, 그날 목록 완료, 할 일 한 줄 머리, 지난 것 하나씩 더함
        assert!(d[0].items.iter().any(|t| t.contains("[메모판 숨기기]·[메모판 보이기]"))); // ErgoDesigner 0.1.6 — 할 일 메모판 칸 숨기기
        assert!(d[0].items.iter().any(|t| t.contains("창을 닫으면 알림 영역으로 숨습니다")));
        assert!(d[0].items.iter().any(|t| t.contains("맨 앞 탐색기 창에 새 탭으로"))); // 파이썬 판 1.44.0 대응(R0722)
        assert_eq!(d[1].version, "1.43.2");
        assert!(for_app("DrawBOM_filer", "2.0.0", &data).iter().all(|e| e.version != "2.0.0")); // filer 는 이 판의 내역을 받지 않는다
        assert_eq!(VERSION, "2.0.0");
    }

    // 원본: tests/test_drawbom_v060.py test_version_changelog(filer 는 업무 정리 항목이 없고 AutoCAD 항목은 있다) · test_drawbom_version.py(첫 판)
    #[test]
    fn filer_filter_and_first_version() {
        let data = embedded();
        let f = for_app("DrawBOM_filer", "1.43.2", &data);
        let v060 = f.iter().find(|x| x.version == "0.6.0").unwrap();
        assert!(!v060.items.iter().any(|t| t.contains("업무 정리")));
        assert!(v060.items.iter().any(|t| t.contains("AutoCAD")));
        assert_eq!(for_app("drawbom", "1.43.2", &data)[0].version, "1.43.2");
        // 실행 중인 판보다 새 판은 안 보인다
        assert_eq!(for_app("drawbom", "1.0.0", &data)[0].version, "1.0.0");
        assert!(for_app("drawbom", "0.0.1", &data).is_empty());
    }

    // 원본: tests/test_drawbom_v100.py VersionTest — 1.0.0 항목 글
    #[test]
    fn raw_entries_are_kept() {
        let top = embedded().into_iter().find(|v| v["version"] == "1.0.0").unwrap();
        let items = top["items"].as_array().unwrap();
        assert!(items.iter().any(|i| i["text"].as_str().unwrap().contains("자동화 서랍 — 좁은 폭에서 제목·개수 잘림 수정, 서랍 폭 조절")));
    }

    #[test]
    fn filter_rules_on_made_up_data() {
        let data = vec![
            json!({"version": "2.0.0", "date": "", "items": [{"text": "너무 새 판"}]}),
            json!({"version": "1.10.0", "date": "2026-01-02", "items": [
                "태그 없는 글", {"text": "filer 만", "apps": ["filer"]}, {"text": "자리", "placeholder": true},
                {"text": ""}, {"text": "둘 다", "apps": ["drawbom", "filer"]}, 5]}),
            json!({"version": "1.9.0", "items": [{"text": "filer 만", "apps": ["filer"]}]}),
            json!({"version": "1.9", "items": ["짧은 번호"]}),
        ];
        let d = for_app("drawbom", "1.10.0", &data);
        assert_eq!(d.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["1.10.0", "1.9"]);
        assert_eq!(d[0].items, ["태그 없는 글", "둘 다"]);
        assert_eq!(d[0].date, "2026-01-02");
        let f = for_app("filer", "1.10.0", &data);
        assert_eq!(f.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["1.10.0", "1.9.0"]);
        assert_eq!(f[0].items, ["filer 만", "둘 다"]);
        // 판 번호 비교는 숫자로(1.10 > 1.9)
        assert!(vkey("1.10.0") > vkey("1.9.0") && vkey("1.9") == vkey("1.9.0.0") && vkey("x.1") == vec![0, 1, 0, 0]);
    }

    #[test]
    fn text_shapes_and_empty() {
        assert_eq!(tooltip_text(&[], 5), ("업데이트 내역이 없습니다".to_string(), false));
        assert_eq!(full_text(&[]), "업데이트 내역이 없습니다");
        let es: Vec<Entry> = (1..=7).map(|i| Entry { version: format!("1.{i}.0"), date: if i == 3 { "2026-09-29".into() } else { String::new() }, items: vec![format!("항목{i}")] }).collect();
        let (t, more) = tooltip_text(&es, 5);
        assert!(more && t.ends_with("… 이전 판 2개 더 보기 — 버전 글자를 누르세요"));
        let (t, more) = tooltip_text(&es[..3], 5);
        assert!(!more && t.ends_with("버전 글자를 누르면 창으로 봅니다"));
        assert_eq!(entry_text(&es[2]), "v1.3.0  (2026-09-29)\n  · 항목3");
        assert_eq!(entry_text(&es[0]), "v1.1.0\n  · 항목1");
    }

    #[test]
    fn load_missing_or_broken_is_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(&d.path().join("없음.json")).is_empty());
        let p = d.path().join("c.json");
        fs::write(&p, "{broken").unwrap();
        assert!(load(&p).is_empty());
        fs::write(&p, r#"{"versions": [{"version": "1.0.0", "items": []}, {"version": ""}, 5, {"x": 1}]}"#).unwrap();
        assert_eq!(load(&p).len(), 1);
        assert!(load(Path::new("/")).is_empty());
    }
}
