//! 작업대(`workbench`, R0716 ②-B2)를 쓴 셀렉터 영역의 증빙 — 인쇄(`crates/pad-app/web/print.js`·`workbench/evidence.js` `drawPrint`)와 같은 순서·낱말로 낸다:
//! 조건 표(항목·값·구분) → 검토 표(안 본 검토는 '안 봄'과 까닭) → "후보 N개 가운데 조건에 맞는 M개, 충족 K개"(닫을 때 찍은 `snapshot`) → 고른 형번(조건 밖이면 어긴 조건).
//! 내보내기 때 엔진을 다시 부르지 않는다 — 영역에 저장된 상태(`SelectorSpec::workbench`), 도구 목록의 `workbench` 절, 마지막 계산 보고(`report.workbench`·`items`)만 읽는다.
//! 모델은 화면 `workbench/state.js` `evidenceOf` 를 그대로 옮긴 것이다(조건 칩·입력 칩·검토 판정·안 봄·조건 밖).
use super::{Block, Item, items::plain, selector::{arr, bold, grid_of, objs, para, push, txt}};
use pad_core::SelectorSpec;
use serde_json::Value as Json;

/// 화면 `evidence.js` 의 STATUS_WORD.
fn status_word(s: &str) -> &str {
    match s {
        "pass" => "충족",
        "fail" => "미달",
        "pending" => "대기",
        "error" => "오류",
        "info" => "참고",
        other => other,
    }
}

/// 화면 `state.js` OP_TEXT.
fn op_text(op: &str) -> &str {
    match op {
        "le" => "≤",
        "lt" => "<",
        "ge" => "≥",
        "gt" => ">",
        "eq" => "=",
        "between" => "~",
        other => other,
    }
}

/// 수는 정수면 소수점 없이(화면 `String(500)` 과 같다).
fn number(n: &serde_json::Number) -> String {
    match n.as_f64() {
        Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
        _ => n.to_string(),
    }
}

fn shown(v: Option<&Json>) -> String {
    match v {
        Some(Json::Number(n)) => number(n),
        other => txt(other),
    }
}

/// 영역이 저장한 작업대 상태: JSON 객체가 아니면 None(= 작업대를 안 쓴 영역).
fn state_of(spec: &SelectorSpec) -> Option<serde_json::Map<String, Json>> {
    match serde_json::from_str::<Json>(&spec.workbench) {
        Ok(Json::Object(m)) => Some(m),
        _ => None,
    }
}

/// 도구 목록에서 이 도구의 항목(`workbench` 절이 든 것)과 그 절.
fn tool_of<'a>(tools: &'a [Json], id: &str) -> (Option<&'a Json>, Option<&'a Json>) {
    let tool = tools.iter().find(|t| t.get("id").and_then(Json::as_str) == Some(id));
    (tool, tool.and_then(|t| t.get("workbench")).filter(|w| w.is_object()))
}

fn label_in(list: Option<&Json>, key_field: &str, key: &str) -> String {
    let found = objs(list).find(|x| txt(x.get(key_field)) == key);
    found.map(|x| txt(x.get("label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| key.to_owned())
}

/// 조건 칩 한 줄들: (항목 이름, 값 글). 글자 속성은 `A·B`, 수 속성은 `≤ 34 mm`.
fn conditions(state: &serde_json::Map<String, Json>, wb: Option<&Json>) -> Vec<(String, String)> {
    objs(state.get("facets"))
        .map(|f| {
            let key = txt(f.get("key"));
            let label = label_in(wb.and_then(|w| w.get("facets")), "key", &key);
            let op = txt(f.get("op"));
            let text = if op == "in" || f.get("values").is_some_and(Json::is_array) {
                arr(f.get("values")).iter().map(|v| txt(Some(v))).collect::<Vec<_>>().join("·")
            } else {
                let body = if f.get("text").is_some() { shown(f.get("text")) } else { shown(f.get("value")) };
                format!("{} {body}", op_text(&op)).trim().to_owned()
            };
            (label, text)
        })
        .collect()
}

/// 켠 묶음의 입력 칩: (항목 이름, 값 글, 구분). 문서 핀에 글이 있으면 '직접 넣음', 없으면 도구 기본값을 '기본값' 으로(엔진 기본값이 조건처럼 보이지 않게).
fn inputs(state: &serde_json::Map<String, Json>, wb: Option<&Json>, tool: Option<&Json>, spec: &SelectorSpec) -> Vec<(String, String, &'static str)> {
    let on: Vec<String> = arr(state.get("groups")).iter().filter_map(Json::as_str).map(str::to_owned).collect();
    let mut out = Vec::new();
    for g in objs(wb.and_then(|w| w.get("groups"))).filter(|g| on.contains(&txt(g.get("id")))) {
        for key in arr(g.get("keys")).iter().map(|k| txt(Some(k))) {
            let Some(input) = objs(tool.and_then(|t| t.get("inputs"))).find(|i| txt(i.get("key")) == key) else { continue };
            let label = Some(txt(input.get("label"))).filter(|l| !l.is_empty()).unwrap_or_else(|| key.clone());
            let direct = spec.inputs.iter().find(|(pin, text)| *pin == key && !text.trim().is_empty());
            if let Some((_, text)) = direct {
                out.push((label, text.trim().to_owned(), "직접 넣음"));
                continue;
            }
            let value = input.get("value").filter(|v| !v.is_null());
            let Some(value) = value else { continue };
            let option = objs(input.get("options")).find(|o| o.get("value") == Some(value)).map(|o| txt(o.get("label"))).filter(|l| !l.is_empty());
            let unit = txt(input.get("unit"));
            let text = match (option, value) {
                (Some(l), _) => l,
                (None, Json::Bool(b)) => (if *b { "예" } else { "아니오" }).to_owned(),
                (None, v) => format!("{}{}", shown(Some(v)), if unit.is_empty() { String::new() } else { format!(" {unit}") }),
            };
            out.push((label, text, "기본값"));
        }
    }
    out
}

/// 켠 검토마다 (이름, 결과 글, 값·기준 글). 엔진 `report.workbench.checks` 를 읽고, 없으면 결과 항목 키가 `<검토 id>_` 로 시작하는 것으로 가른다(화면 `evidenceOf` 와 같다).
fn judged(state: &serde_json::Map<String, Json>, wb: Option<&Json>, report: Option<&Json>) -> Vec<(String, String, String)> {
    let calc = report.and_then(|r| r.get("workbench")).filter(|w| w.is_object());
    let items: Vec<&Json> = objs(report.and_then(|r| r.get("items"))).collect();
    arr(state.get("checks"))
        .iter()
        .filter_map(Json::as_str)
        .map(|id| {
            let label = label_in(wb.and_then(|w| w.get("checks")), "id", id);
            let cell = calc.and_then(|c| c.get("checks")).and_then(|c| c.get(id)).filter(|c| c.is_object() && c.get("status").and_then(Json::as_str) != Some("skipped"));
            if let Some(c) = cell {
                return (label, status_word(&txt(c.get("status"))).to_owned(), txt(c.get("text")));
            }
            let mine: Vec<&&Json> = items.iter().filter(|i| txt(i.get("key")).starts_with(&format!("{id}_"))).collect();
            let any = mine.iter().find(|i| txt(i.get("status")) == "fail").or_else(|| mine.first());
            match any {
                Some(i) => (label, status_word(&txt(i.get("status"))).to_owned(), [txt(i.get("value_text")), txt(i.get("allowed_text"))].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")),
                None => (label, status_word("pending").to_owned(), String::new()),
            }
        })
        .collect()
}

/// 조건 밖: 마지막 계산이 알린 어긴 조건의 이름들(`report.workbench.outside`, `facet:<키>`).
fn outside(wb: Option<&Json>, report: Option<&Json>) -> Vec<String> {
    let calc = report.and_then(|r| r.get("workbench")).filter(|w| w.is_object());
    arr(calc.and_then(|c| c.get("outside"))).iter().map(|o| {
        let key = txt(Some(o));
        let key = key.strip_prefix("facet:").unwrap_or(&key).to_owned();
        label_in(wb.and_then(|w| w.get("facets")), "key", &key)
    }).collect()
}

/// 닫을 때 찍은 숫자 줄(화면 `snapshotText` + 시각). 총수·남은 수가 수가 아니면 줄을 건너뛴다(없는 숫자를 지어내지 않는다).
fn snapshot_line(state: &serde_json::Map<String, Json>) -> Option<String> {
    let snap = state.get("snapshot").filter(|s| s.is_object())?;
    let (total, left) = (snap.get("total")?.as_u64()?, snap.get("left")?.as_u64()?);
    let pass = snap.get("pass").and_then(Json::as_u64).unwrap_or(0);
    let at = txt(snap.get("at"));
    Some(format!("후보 {total}개 가운데 조건에 맞는 {left}개, 충족 {pass}개{}", if at.is_empty() { String::new() } else { format!(" ({at})") }))
}

/// 작업대 증빙 항목들. 작업대 상태가 없는 영역은 빈 목록(= 지금 출력 그대로). `report` 는 마지막 계산 보고(결과가 없으면 None).
/// `full`(판 문서)이면 작업대가 있는 도구인데 상태가 저장 안 된 영역도 빈 상태로 낸다 — 화면 작업대가 '조건 없음'·검토 '안 봄' 을 보이는 것과 같다(결함 찾기 2회차 3).
pub(super) fn evidence(spec: &SelectorSpec, tools: &[Json], report: Option<&Json>, full: bool) -> Vec<Item> {
    let (tool, wb) = tool_of(tools, &spec.tool_id);
    let state = match state_of(spec) {
        Some(state) => state,
        None if full && wb.is_some() => serde_json::Map::new(),
        None => return Vec::new(),
    };
    let mut items = Vec::new();

    push(&mut items, vec![bold("조건")]);
    let mut rows: Vec<Vec<String>> = conditions(&state, wb).into_iter().map(|(k, v)| vec![k, v, "조건".into()]).collect();
    rows.extend(inputs(&state, wb, tool, spec).into_iter().map(|(k, v, o)| vec![k, v, o.into()]));
    match grid_of(["항목", "값", "구분"].map(String::from).into(), rows) {
        Some(t) if !t.cells.is_empty() => items.push(Item::Table(t)),
        _ => push(&mut items, vec![para("조건 없음")]),
    }

    // 검토: 켠 검토의 결과 → 켜지 않은 검토는 '안 봄' 과 까닭(조건을 넣지 않아 보지 않았다).
    let mut review: Vec<Vec<String>> = judged(&state, wb, report).into_iter().map(|(a, b, c)| vec![a, b, c]).collect();
    let on: Vec<&str> = arr(state.get("checks")).iter().filter_map(Json::as_str).collect();
    review.extend(objs(wb.and_then(|w| w.get("checks"))).filter(|c| !on.contains(&txt(c.get("id")).as_str())).map(|c| {
        let id = txt(c.get("id"));
        vec![Some(txt(c.get("label"))).filter(|l| !l.is_empty()).unwrap_or(id), "안 봄".into(), "조건 없음".into()]
    }));
    push(&mut items, vec![bold("검토")]);
    match grid_of(["검토", "결과", "값·기준"].map(String::from).into(), review) {
        Some(t) if !t.cells.is_empty() => items.push(Item::Table(t)),
        _ => push(&mut items, vec![para("검토 없음")]),
    }

    if let Some(line) = snapshot_line(&state) {
        push(&mut items, vec![para(&line)]);
    }
    let model = state_selection(spec);
    if let Some(model) = model {
        let out = outside(wb, report);
        let tail = if out.is_empty() { String::new() } else { format!(" — 지금 조건 밖({})", out.join("·")) };
        push(&mut items, vec![Block::Para(plain(&format!("고른 형번: {model}{tail}")))]);
    }
    items
}

/// 영역이 고른 형번(`selection.model`).
fn state_selection(spec: &SelectorSpec) -> Option<String> {
    let sel: Json = serde_json::from_str(&spec.selection).ok()?;
    sel.get("model").and_then(Json::as_str).filter(|m| !m.is_empty()).map(str::to_owned)
}
