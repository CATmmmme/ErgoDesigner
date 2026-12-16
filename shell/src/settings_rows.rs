//! 앱별 설정 줄의 걸러내기·값 검사(순수) — 데스크톱 껍데기(`app_settings.rs`)와 폰 껍데기(`phone.rs`, R0748 2단계)가 같은 규칙을 쓴다(R0746 나2 2단계 규칙 그대로).
//! 앱이 알린 줄(`window.__ergoSettings()`)을 [`clean_state`] 가 거르고, 설정 화면이 보낸 값은 [`route`] 가 (1) 그 앱이 준비됐다고 알린 적 있고 (2) 알린 줄이고 (3) 안 꺼진 줄이고 (4) 값 모양이 줄 종류에 맞을 때만 통과시킨다.
//! 어느 쪽도 값을 쓰지 않는다 — 쓰는 일은 앱이 자기 코드로 한다. 설계 `docs/연동.md` §20.
use serde_json::{json, Map, Value};

/// 앱 하나의 줄 수·글자 수 상한 — 앱이 이상한 값을 보내도 설정 탭이 느려지지 않게
const MAX_ROWS: usize = 120;
const MAX_TEXT: usize = 600;
const MAX_OPTIONS: usize = 40;
const MAX_VALUE_TEXT: usize = 500;
/// 줄 종류 — 설정 탭이 칸 모양을 정하는 유일한 열쇠(action 은 값이 없는 단추 — 그 앱 안의 창을 여는 줄: 아직 한 틀로 옮기지 못한 묶음의 문)
const KINDS: [&str; 6] = ["switch", "number", "choice", "text", "color", "action"];

fn clip(v: &Value, max: usize) -> Option<String> {
    v.as_str().map(|s| s.chars().take(max).collect::<String>()).filter(|s| !s.trim().is_empty())
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v[key].as_f64().filter(|n| n.is_finite())
}

/// 줄 하나를 거른다(순수) — id·이름·종류가 맞는 줄만. 종류마다 필요한 칸이 없으면 버린다.
fn clean_row(r: &Value) -> Option<Value> {
    let id = clip(&r["id"], 60).filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-'))?;
    let name = clip(&r["name"], 120)?;
    let kind = r["type"].as_str().filter(|k| KINDS.contains(k))?;
    let mut o = Map::new();
    o.insert("id".into(), json!(id));
    o.insert("name".into(), json!(name));
    o.insert("type".into(), json!(kind));
    o.insert("group".into(), json!(clip(&r["group"], 60).unwrap_or_else(|| "설정".into())));
    for k in ["desc", "scope", "why", "unit"] {
        if let Some(s) = clip(&r[k], MAX_TEXT) {
            o.insert(k.into(), json!(s));
        }
    }
    o.insert("disabled".into(), json!(r["disabled"].as_bool().unwrap_or(false)));
    // reset: [기본값] 단추가 있는 줄(값 null 을 보낼 수 있다) · isDefault: 지금 이미 기본이라 그 단추를 끈다
    o.insert("reset".into(), json!(r["reset"].as_bool().unwrap_or(false)));
    o.insert("isDefault".into(), json!(r["isDefault"].as_bool().unwrap_or(false)));
    match kind {
        "switch" => {
            o.insert("value".into(), r["value"].as_bool().map_or(Value::Null, Value::Bool));
        }
        "number" => {
            let (min, max) = (num(r, "min")?, num(r, "max")?);
            if min > max {
                return None;
            }
            o.insert("min".into(), json!(min));
            o.insert("max".into(), json!(max));
            o.insert("step".into(), json!(num(r, "step").filter(|s| *s > 0.0).unwrap_or(1.0)));
            // mul: 화면에 보이는 값 = 값 × mul(허브 시계 크기: 1.0 → "100%"). 보내는 값은 늘 원래 단위
            o.insert("mul".into(), json!(num(r, "mul").filter(|m| *m > 0.0 && *m <= 1000.0).unwrap_or(1.0)));
            o.insert("value".into(), num(r, "value").map_or(Value::Null, |n| json!(n)));
        }
        "choice" => {
            let options: Vec<Value> = r["options"]
                .as_array()?
                .iter()
                .filter_map(|op| Some(json!({ "value": clip(&op["value"], 80)?, "label": clip(&op["label"], 80)? })))
                .take(MAX_OPTIONS)
                .collect();
            if options.is_empty() {
                return None;
            }
            o.insert("options".into(), json!(options));
            o.insert("value".into(), r["value"].as_str().map_or(Value::Null, |s| json!(s)));
        }
        "text" => {
            o.insert("placeholder".into(), json!(clip(&r["placeholder"], 120)));
            o.insert("value".into(), r["value"].as_str().map_or(Value::Null, |s| json!(s.chars().take(MAX_VALUE_TEXT).collect::<String>())));
        }
        "action" => {
            o.insert("label".into(), json!(clip(&r["label"], 40).unwrap_or_else(|| "열기".into())));
            // stay: 누른 뒤 그 앱 탭으로 옮기지 않는다(앱 탭 안의 창을 여는 줄은 옮겨 가서 보이게 하고, 창 전체를 바꾸는 줄은 그대로 둔다)
            o.insert("stay".into(), json!(r["stay"].as_bool().unwrap_or(false)));
        }
        _ => {
            // color: 견본 목록은 있으면 쓴다(없어도 직접 고르기는 된다)
            let sw: Vec<Value> = r["swatches"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().filter(|s| is_hex(s)).map(|s| json!(s))).take(24).collect()).unwrap_or_default();
            o.insert("swatches".into(), json!(sw));
            o.insert("value".into(), r["value"].as_str().filter(|s| is_hex(s)).map_or(Value::Null, |s| json!(s)));
        }
    }
    Some(Value::Object(o))
}

fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// 앱이 알린 상태를 거른다(순수) — 모양이 틀린 줄·같은 id 의 뒤 줄은 버리고, `ready` 가 아니면 줄을 비운다.
pub fn clean_state(data: &Value) -> Value {
    let ready = data["ready"].as_bool().unwrap_or(false);
    let mut seen = std::collections::HashSet::new();
    let rows: Vec<Value> = if ready {
        data["rows"].as_array().map(|a| a.iter().filter_map(clean_row).filter(|r| seen.insert(r["id"].as_str().unwrap_or_default().to_owned())).take(MAX_ROWS).collect()).unwrap_or_default()
    } else {
        vec![]
    };
    let notice = data["notice"].as_object().and_then(|n| {
        let text = clip(n.get("text").unwrap_or(&Value::Null), MAX_TEXT)?;
        Some(json!({ "text": text, "level": if n.get("level").and_then(Value::as_str) == Some("error") { "error" } else { "ok" }, "seq": n.get("seq").and_then(Value::as_u64).unwrap_or(0) }))
    });
    json!({ "ready": ready && !rows.is_empty(), "why": clip(&data["why"], MAX_TEXT), "notice": notice, "rows": rows })
}

/// 설정 탭이 보낸 값이 그 줄 종류에 맞나 — 맞으면 앱에 넘길 값(순수). 틀리면 까닭.
fn check_value(row: &Value, value: &Value) -> Result<Value, String> {
    let bad = || "값 모양이 맞지 않아요".to_owned();
    match row["type"].as_str().unwrap_or_default() {
        "switch" => value.as_bool().map(Value::Bool).ok_or_else(bad),
        "number" => {
            // null = [기본값](줄이 `reset` 을 허용할 때만)
            if value.is_null() {
                return if row["reset"].as_bool() == Some(true) { Ok(Value::Null) } else { Err(bad()) };
            }
            let n = value.as_f64().filter(|n| n.is_finite()).ok_or_else(bad)?;
            let (min, max) = (row["min"].as_f64().unwrap_or(f64::MIN), row["max"].as_f64().unwrap_or(f64::MAX));
            if n < min || n > max {
                return Err(format!("{min}~{max} 안의 값이어야 해요"));
            }
            Ok(json!(n))
        }
        "choice" => {
            let s = value.as_str().ok_or_else(bad)?;
            if row["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"].as_str() == Some(s))) { Ok(json!(s)) } else { Err("고를 수 없는 값이에요".into()) }
        }
        "text" => {
            let s = value.as_str().ok_or_else(bad)?;
            if s.chars().count() > MAX_VALUE_TEXT || s.chars().any(|c| c.is_control()) {
                return Err("글이 너무 길거나 쓸 수 없는 글자가 있어요".into());
            }
            Ok(json!(s))
        }
        "color" => {
            if value.is_null() {
                return if row["reset"].as_bool() == Some(true) { Ok(Value::Null) } else { Err(bad()) };
            }
            value.as_str().filter(|s| is_hex(s)).map(|s| json!(s.to_ascii_lowercase())).ok_or_else(|| "#rrggbb 색이어야 해요".into())
        }
        // 단추: 눌렀다는 뜻의 true 하나만
        "action" => if value == &Value::Bool(true) { Ok(Value::Bool(true)) } else { Err(bad()) },
        _ => Err(bad()),
    }
}

/// 설정 탭의 값 쓰기 요청을 받을지 — 순수(시험용). `state` 는 그 앱이 마지막으로 알린 상태(없으면 None). 돌려주는 값을 앱 탭에 넘긴다.
pub fn route(state: Option<&Value>, id: &str, value: &Value) -> Result<Value, String> {
    let st = state.ok_or("이 앱이 아직 설정을 알리지 않았어요 — 탭이 열려 준비된 뒤에 바꿀 수 있어요")?;
    if st["ready"].as_bool() != Some(true) {
        return Err(st["why"].as_str().unwrap_or("이 앱이 아직 준비되지 않았어요 — 준비된 뒤에 바꿀 수 있어요").to_owned());
    }
    let row = st["rows"].as_array().and_then(|r| r.iter().find(|r| r["id"].as_str() == Some(id))).ok_or("앱이 알린 적 없는 설정이에요")?;
    if row["disabled"].as_bool() == Some(true) {
        return Err(row["why"].as_str().unwrap_or("지금은 바꿀 수 없어요").to_owned());
    }
    check_value(row, value)
}

/// 앱 id → 마지막으로 알린 상태(`clean_state` 가 건 것) — 데스크톱(탭 웹뷰)과 폰(iframe)이 같이 쓰는 기억 칸. 알린 적 없으면 없음.
pub struct Reported(std::sync::Mutex<Option<std::collections::HashMap<String, Value>>>);

impl Reported {
    pub const fn new() -> Self {
        Reported(std::sync::Mutex::new(None))
    }
    fn map(&self) -> std::sync::MutexGuard<'_, Option<std::collections::HashMap<String, Value>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn put(&self, app: &str, state: Value) {
        self.map().get_or_insert_with(Default::default).insert(app.to_owned(), state);
    }
    /// 앱 화면이 다시 불려 왔다 — 옛 화면이 알린 상태를 비운다(다시 알릴 때까지 값을 안 보낸다)
    pub fn forget(&self, app: &str) {
        self.map().get_or_insert_with(Default::default).remove(app);
    }
    pub fn get(&self, app: &str) -> Option<Value> {
        self.map().as_ref().and_then(|m| m.get(app)).cloned()
    }
    /// 값 하나를 앱에 넘겨도 되나 — [`route`] 를 통과한 값(앱에 보낼 값)을 돌려준다
    pub fn check(&self, app: &str, id: &str, value: &Value) -> Result<Value, String> {
        route(self.map().as_ref().and_then(|m| m.get(app)), id, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_row_keeps_a_display_multiplier_and_a_bad_one_falls_back_to_one() {
        let st = ready(json!([
            { "id": "a", "name": "A", "type": "number", "min": 0.5, "max": 3, "step": 0.1, "value": 1, "mul": 100 },
            { "id": "b", "name": "B", "type": "number", "min": 0, "max": 3, "value": 1, "mul": -5 },
        ]));
        assert_eq!(st["rows"][0]["mul"], json!(100.0));
        assert_eq!(st["rows"][1]["mul"], json!(1.0));
        assert_eq!(route(Some(&st), "a", &json!(1.5)).unwrap(), json!(1.5), "보내는 값은 원래 단위");
    }

    fn ready(rows: Value) -> Value {
        clean_state(&json!({ "ready": true, "rows": rows }))
    }

    /// 모양이 맞는 줄만 남고, 앱 탭이 아닌 웹뷰·같은 id·알 수 없는 종류·범위가 뒤집힌 숫자는 걸러진다. 준비 안 됐으면 줄이 비고 까닭만 남는다
    #[test]
    fn rows_are_cleaned_and_a_not_ready_app_has_no_rows() {
        let st = ready(json!([
            { "id": "live", "name": "실시간 미리보기", "type": "switch", "value": true, "group": "편집기" },
            { "id": "live", "name": "겹침", "type": "switch", "value": false },
            { "id": "card", "name": "카드 바탕", "type": "number", "min": 0, "max": 60, "value": 15, "reset": true },
            { "id": "flip", "name": "뒤집힘", "type": "number", "min": 9, "max": 1, "value": 1 },
            { "id": "weird", "name": "모름", "type": "slider", "value": 1 },
            { "id": "bad id!", "name": "공백·기호", "type": "switch" },
            { "id": "pick", "name": "고르기", "type": "choice", "options": [], "value": "a" },
            { "id": "pick2", "name": "고르기", "type": "choice", "options": [{ "value": "a", "label": "에이" }], "value": "a" },
        ]));
        let ids: Vec<&str> = st["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["live", "card", "pick2"]);
        assert_eq!(st["ready"], json!(true));
        let off = clean_state(&json!({ "ready": false, "why": "볼트를 먼저 여세요", "rows": [{ "id": "a", "name": "a", "type": "switch", "value": true }] }));
        assert_eq!((off["ready"].clone(), off["rows"].clone(), off["why"].clone()), (json!(false), json!([]), json!("볼트를 먼저 여세요")), "준비 전에 온 줄은 쓰지 않는다");
        assert_eq!(clean_state(&json!({ "ready": true, "rows": [] }))["ready"], json!(false), "줄이 하나도 없으면 준비된 것으로 치지 않는다");
    }

    /// 결함 찾기 2회차의 위험을 막는 문 넷: 알린 적 없음·준비 전·알린 적 없는 줄·꺼진 줄은 값이 닿지 않는다. 값 모양·범위도 본다.
    #[test]
    fn a_value_only_reaches_a_ready_app_for_a_row_it_announced() {
        let st = ready(json!([
            { "id": "live", "name": "실시간", "type": "switch", "value": true },
            { "id": "card", "name": "카드", "type": "number", "min": 0, "max": 60, "step": 1, "value": 15, "reset": true },
            { "id": "tpl", "name": "틀 폴더", "type": "text", "value": "틀" },
            { "id": "font", "name": "글꼴", "type": "choice", "options": [{ "value": "a", "label": "A" }, { "value": "b", "label": "B" }], "value": "a" },
            { "id": "acc", "name": "대표색", "type": "color", "value": "#5aa0ff", "reset": true },
            { "id": "held", "name": "보류", "type": "switch", "value": false, "disabled": true, "why": "볼트 설정을 아직 못 읽었어요" },
        ]));
        // 알린 적 없는 앱(탭이 안 열림)
        assert!(route(None, "live", &json!(true)).unwrap_err().contains("알리지 않았어요"));
        // 준비 전(볼트 없음·화면 읽는 중) — 앱이 준 까닭을 그대로
        let wait = clean_state(&json!({ "ready": false, "why": "볼트를 먼저 여세요" }));
        assert_eq!(route(Some(&wait), "live", &json!(true)).unwrap_err(), "볼트를 먼저 여세요");
        // 알린 적 없는 줄·꺼진 줄(보류 등)
        assert!(route(Some(&st), "nope", &json!(true)).is_err());
        assert_eq!(route(Some(&st), "held", &json!(true)).unwrap_err(), "볼트 설정을 아직 못 읽었어요");
        // 모양·범위
        assert_eq!(route(Some(&st), "live", &json!(false)), Ok(json!(false)));
        assert!(route(Some(&st), "live", &json!("true")).is_err());
        assert_eq!(route(Some(&st), "card", &json!(30)), Ok(json!(30.0)));
        assert!(route(Some(&st), "card", &json!(61)).is_err());
        assert!(route(Some(&st), "card", &json!(-1)).is_err());
        assert_eq!(route(Some(&st), "card", &Value::Null), Ok(Value::Null), "[기본값] 은 reset 을 허용한 줄만");
        assert!(route(Some(&st), "live", &Value::Null).is_err(), "스위치에 null 을 보내 기본값으로 덮는 길은 없다");
        assert!(route(Some(&st), "tpl", &Value::Null).is_err());
        assert_eq!(route(Some(&st), "tpl", &json!("메모/틀")), Ok(json!("메모/틀")));
        assert!(route(Some(&st), "tpl", &json!("줄\n바꿈")).is_err());
        assert_eq!(route(Some(&st), "font", &json!("b")), Ok(json!("b")));
        assert!(route(Some(&st), "font", &json!("z")).is_err());
        assert_eq!(route(Some(&st), "acc", &json!("#AABBCC")), Ok(json!("#aabbcc")));
        assert!(route(Some(&st), "acc", &json!("red")).is_err());
        let act = ready(json!([{ "id": "graph", "name": "그래프 기본값", "type": "action", "label": "열기…" }]));
        assert_eq!(act["rows"][0]["label"], json!("열기…"));
        assert_eq!(route(Some(&act), "graph", &json!(true)), Ok(json!(true)));
        assert!(route(Some(&act), "graph", &json!(false)).is_err(), "단추는 true 만");
        assert_eq!(route(Some(&st), "acc", &Value::Null), Ok(Value::Null));
    }
    /// 기억 칸: 알린 줄만 통과하고, 앱을 다시 불러오면(forget) 값이 막힌다
    #[test]
    fn reported_state_gates_values_until_the_app_reports_again() {
        let r = Reported::new();
        assert!(r.check("note", "live", &json!(true)).is_err(), "알린 적 없는 앱");
        r.put("note", ready(json!([{ "id": "live", "name": "실시간", "type": "switch", "value": true }])));
        assert_eq!(r.check("note", "live", &json!(false)), Ok(json!(false)));
        assert!(r.check("pad", "live", &json!(false)).is_err(), "다른 앱이 알린 적 없다");
        assert_eq!(r.get("note").unwrap()["rows"][0]["id"], json!("live"));
        r.forget("note");
        assert!(r.get("note").is_none());
        assert!(r.check("note", "live", &json!(true)).is_err(), "다시 알릴 때까지 값이 안 닿는다");
    }
}
