//! 팩이 밝히는 계산기 화면 — pack.json 최상위의 `screens` 배열(R0768). 설계 원본: Odyssey `work/engineer/ergodesigner/팩-화면-설계.md` 2단계 규칙 5.
//!
//! ```json
//! "screens": [{"id": "lm", "title": "LM 가이드", "tool": "lm_calc", "entry": "app/screens/lm.html",
//!              "needs": ["state@1", "calc@1", "doc@1"], "wants": []}]
//! ```
//! - `tool` 이 화면이 쓰는 계산이자 저장한 계산과 문서 카드의 주인이다. 화면은 다른 도구를 부를 수 없다.
//! - `needs` 가운데 이 앱에 없는 것이 있으면 팩을 들이지 않는다(앱을 새 판으로 바꾸라고 알린다). `wants` 는 없어도 들인다.
//! - 모르는 칸은 무시한다 — 나중 앱을 위해 더한 칸 때문에 옛 앱이 팩을 거절하지 않게. 오타 검사는 묶음기(`scripts/bundle_selector.py`)가 한다.
use serde_json::Value;

/// 이 앱이 여는 창구와 그 요청 — 화면 쪽 `pad-app/web/calc/link.js` 의 `APP_PORTS` 와 같아야 한다(시험 `calc_link.test.js` 가 대조).
pub const APP_PORTS: &[(&str, &[&str])] = &[
    ("state@1", &["state.changed", "state.step_end", "state.list"]),
    ("calc@1", &["calc.run"]),
    ("doc@1", &[]),
    ("look@1", &["look.key"]),
];
/// 화면 html 하나의 상한. 바깥 자원 없는 한 파일이다. `[AI 제안 — 지금 LM 화면 코드 153 KB]`
pub const MAX_SCREEN_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SCREENS: usize = 16;
const MAX_TITLE_CHARS: usize = 80;
const MAX_WANTS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    pub id: String,
    pub title: String,
    pub tool: String,
    /// 팩 안 경로(`app/screens/….html`)
    pub entry: String,
    pub needs: Vec<String>,
    pub wants: Vec<String>,
}

impl Screen {
    /// `needs` 가운데 이 앱에 없는 것.
    pub fn lacking(&self) -> Vec<&str> {
        self.needs.iter().map(String::as_str).filter(|w| !offered(w)).collect()
    }
}

/// 창구(`doc@1`)나 창구 안의 요청 하나(`calc@1/calc.run`)가 이 앱에 있는가.
pub fn offered(want: &str) -> bool {
    let (port, request) = match want.split_once('/') {
        Some((p, r)) => (p, Some(r)),
        None => (want, None),
    };
    APP_PORTS.iter().any(|(name, requests)| *name == port && request.is_none_or(|r| requests.contains(&r)))
}

fn valid_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_lowercase() && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

fn wants(v: &Value, what: &str) -> Result<Vec<String>, String> {
    let list = crate::wasm_decl::string_list(v, what, MAX_WANTS)?;
    match list.iter().find(|w| w.is_empty() || w.len() > 80 || !w.contains('@')) {
        Some(w) => Err(format!("{what} '{w}' 는 '창구@번호' 또는 '창구@번호/요청' 꼴이어야 합니다")),
        None => Ok(list),
    }
}

/// `screens` 읽기(없으면 빈 목록). `file_bytes` 는 서명된 `files` 행에서 그 경로의 크기.
pub fn parse(v: &Value, tools: &[String], file_bytes: impl Fn(&str) -> Option<u64>) -> Result<Vec<Screen>, String> {
    let rows = match v {
        Value::Null => return Ok(Vec::new()),
        Value::Array(a) if (1..=MAX_SCREENS).contains(&a.len()) => a,
        _ => return Err(format!("screens 는 항목 1~{MAX_SCREENS}개의 배열이어야 합니다")),
    };
    let mut out: Vec<Screen> = Vec::with_capacity(rows.len());
    for r in rows {
        let text = |k: &str| r[k].as_str().unwrap_or("");
        let id = text("id");
        if !valid_id(id) || out.iter().any(|s| s.id == id) {
            return Err(format!("screens 의 id '{id}' 가 올바르지 않거나 겹침"));
        }
        let title = text("title").trim();
        if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS || title.chars().any(char::is_control) {
            return Err(format!("screens.{id} 의 title 은 1~{MAX_TITLE_CHARS}자 글이어야 합니다"));
        }
        let tool = text("tool");
        if !tools.iter().any(|t| t == tool) {
            return Err(format!("screens.{id} 의 tool '{tool}' 은 이 팩의 도구가 아님"));
        }
        // 도구 하나에 화면 하나: 저장한 계산과 문서 카드를 도구 id 로 다시 연다.
        if out.iter().any(|s| s.tool == tool) {
            return Err(format!("screens.{id}: 도구 '{tool}' 의 화면이 둘"));
        }
        let entry = text("entry");
        if !entry.starts_with("app/screens/") || !entry.ends_with(".html") {
            return Err(format!("screens.{id} 의 entry 는 app/screens/ 아래 .html 이어야 합니다"));
        }
        match file_bytes(entry) {
            None => return Err(format!("screens.{id} 의 entry {entry} 가 files 에 없음")),
            Some(n) if n > MAX_SCREEN_BYTES => return Err(format!("screens.{id} 의 화면이 너무 큼({n} B, 상한 {MAX_SCREEN_BYTES} B)")),
            Some(_) => {}
        }
        out.push(Screen { id: id.into(), title: title.into(), tool: tool.into(), entry: entry.into(), needs: wants(&r["needs"], "needs")?, wants: wants(&r["wants"], "wants")? });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(change: impl FnOnce(&mut Value)) -> Result<Vec<Screen>, String> {
        let mut v = json!([{"id": "s", "title": "표본 계산기", "tool": "sample", "entry": "app/screens/s.html", "needs": ["state@1", "calc@1/calc.run"], "wants": ["doc@9"]}]);
        change(&mut v);
        parse(&v, &["sample".into(), "other".into()], |p| (p == "app/screens/s.html").then_some(10))
    }

    #[test]
    fn a_screen_is_read_and_unknown_fields_are_ignored() {
        let got = read(|v| v[0]["later"] = json!(1)).unwrap_or_default();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].tool.as_str(), got[0].lacking()), ("sample", vec![]));
        assert_eq!(parse(&Value::Null, &[], |_| None), Ok(vec![]));
    }

    #[test]
    fn needs_this_app_does_not_offer_are_named() {
        let got = read(|v| v[0]["needs"] = json!(["doc@2", "calc@1/calc.later", "look@1"])).unwrap_or_default();
        assert_eq!(got.first().map(Screen::lacking), Some(vec!["doc@2", "calc@1/calc.later"]));
    }

    #[test]
    fn wrong_shapes_are_refused_with_a_reason() {
        let cases: [(&str, fn(&mut Value)); 9] = [
            ("빈 배열", |v| *v = json!([])),
            ("id", |v| v[0]["id"] = json!("A/b")),
            ("title", |v| v[0]["title"] = json!(" ")),
            ("남의 도구", |v| v[0]["tool"] = json!("lm_calc")),
            ("자리", |v| v[0]["entry"] = json!("app/other/s.html")),
            ("files 에 없음", |v| v[0]["entry"] = json!("app/screens/t.html")),
            ("needs 꼴", |v| v[0]["needs"] = json!(["doc"])),
            ("같은 id", |v| { let a = v[0].clone(); v.as_array_mut().into_iter().for_each(|l| l.push(a.clone())); }),
            ("같은 도구", |v| { let mut a = v[0].clone(); a["id"] = json!("s2"); v.as_array_mut().into_iter().for_each(|l| l.push(a.clone())); }),
        ];
        for (name, change) in cases {
            assert!(read(change).is_err(), "{name}");
        }
    }
}
