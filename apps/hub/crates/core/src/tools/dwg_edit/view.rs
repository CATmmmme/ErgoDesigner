//! 도면 수정 화면이 보여 줄 글·거르기·규칙 표 줄 — 원본 `ui/tabs/dwg_edit.py`·`dwg_edit_rules.py` 의 "화면 없이 시험할 수 있는 부분".
//! 화면(web/js/tools/dwg_edit.js)은 여기서 만든 글을 그리기만 한다. 표 줄은 원본 dict 모양(열쇠 = 한글)의 `serde_json::Map`.

use std::path::Path;

use serde_json::{Map, Value};

use super::pipeline::{ERROR, HUMAN, RESULTS};
use super::rulekinds::NEW_FORMAT;
use super::rules::{LayerRule, Rules, TextRule, LAYER, MODES, TEXT};
use crate::tools::bom_compare::csv_tab_rows;

/// 미리 보기 '바꿀 것' 값(원본 `PREVIEW`)
pub const PREVIEW: [&str; 4] = ["바꿈", "그대로", NEW_FORMAT, ERROR];
/// 경고색 줄(원본 `BAD`)
pub const BAD: [&str; 2] = [ERROR, HUMAN];
pub const NO_ACAD: &str = "AutoCAD 를 찾지 못했습니다 — 도면을 고치려면 AutoCAD 가 필요합니다";
pub const NO_EXCEL: &str = "결과 엑셀을 만들지 못했습니다 — 실행 기록을 보세요";

pub const HELP_TITLE: &str = "도면 수정 사용법";
pub const HELP: &str = "1. ① 도면 폴더와 ② 결과 폴더를 [찾아보기]로 고르거나 줄에 끌어놓습니다. 도면 폴더는 읽기만 하고 원본은 고치지 않습니다.\n\
2. 작업 칸에서 할 일을 고릅니다.\n\
 · 저장 형식 바꾸기 — 새 형식 도면을 R2000 으로 다시 저장합니다. R2000 으로 바꾼 도면은 BOM 검사에서 읽을 수 있습니다.\n\
 · 레이어 정리 — 레이어 이름을 바꾸거나 다른 레이어로 합치고, 레이어 색·선 종류를 맞춥니다.\n\
 · 글자 찾아 바꾸기 — 모형 공간의 한 줄·여러 줄 글자를 바꿉니다. 글자 전체가 같을 때만(완전 일치) 또는 글자 안의 그 부분만(부분 일치) 바꾸고, 영문 대소문자는 구분하지 않습니다.\n\
3. 레이어 정리·글자 찾아 바꾸기는 [규칙 편집…]에서 바꿀 내용을 표로 적고 [저장]합니다. 엑셀에서 칸들을 복사해 [붙여넣기]하면 표 끝에 줄로 더해집니다. 레이어 정리·글자 찾아 바꾸기로 고친 도면은 R2000 으로 저장됩니다.\n\
4. [미리 보기]는 도면을 고치지 않고 도면마다 바꿀 것·원래 형식·이유를 표에 보입니다. AutoCAD 가 없어도 됩니다. 레이어 정리·글자 찾아 바꾸기에서 새 형식 도면은 미리 보기에 '새 형식'으로만 나오고 실행하면 고쳐집니다.\n\
5. [실행]은 AutoCAD 가 설치된 PC 에서만 됩니다. 고친 도면은 결과 폴더에 같은 폴더 구조로 둡니다.\n\
6. 실행이 끝나면 결과 엑셀과 실행 기록이 결과 폴더에 생깁니다. [결과 폴더 열기]·[결과 엑셀 열기]로 엽니다.\n\
7. [중지]하면 하던 도면까지 끝내고 멈춥니다. 다시 [실행]하면 남은 도면부터 이어서 합니다. 같은 결과 폴더에 다른 규칙으로는 실행할 수 없습니다 — 새 결과 폴더를 고르세요.\n\
8. 결과 폴더 안 '_작업' 폴더는 이어 하기에 쓰니 지우지 마세요. 오류 줄은 경고색이고, 거르기 칸에서 결과별로 봅니다.\n\
9. 결과 폴더에 같은 이름의 다른 파일이 있어 '오류'가 난 도면은, 그 파일을 다른 곳으로 옮기거나 새 결과 폴더를 [찾아보기]로 고른 뒤 다시 [실행]하면 됩니다.";

fn rstr<'a>(r: &'a Map<String, Value>, k: &str) -> &'a str {
    r.get(k).and_then(Value::as_str).unwrap_or("")
}

/// 파이썬 `str(row.get(k) or "")` — 빈 글·0·거짓·없음은 "".
fn or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(o)) if o.is_empty() => String::new(),
        Some(other) => other.to_string(),
    }
}

/// 실행 결과 → 표 줄(결과 순서대로). 원본 `run_rows`.
pub fn run_rows(result: &Value) -> Vec<Map<String, Value>> {
    let recs = result.get("기록").and_then(Value::as_object);
    result
        .get("순서")
        .and_then(Value::as_array)
        .map(|o| o.iter().filter_map(|k| recs?.get(k.as_str()?)?.as_object().cloned()).collect())
        .unwrap_or_default()
}

/// 미리 보기 줄 → 표 줄('바꿀 것' 을 '결과' 칸에). 원본 `preview_rows`.
pub fn preview_rows(rows: &[Map<String, Value>]) -> Vec<Map<String, Value>> {
    rows.iter()
        .map(|r| {
            let mut r = r.clone();
            let v = r.get("바꿀 것").cloned().unwrap_or(Value::Null);
            r.insert("결과".into(), v);
            r
        })
        .collect()
}

/// 거르기 칸 항목. 원본 `filter_items`.
pub fn filter_items(preview: bool) -> Vec<&'static str> {
    let mut v = vec!["전체"];
    v.extend(if preview { PREVIEW.iter() } else { RESULTS.iter() });
    v
}

/// 거르기를 통과하는 줄 번호. 원본 `filter_rows`.
pub fn filter_rows(rows: &[Map<String, Value>], filt: &str) -> Vec<usize> {
    rows.iter().enumerate().filter(|(_, r)| filt == "전체" || rstr(r, "결과") == filt).map(|(i, _)| i).collect()
}

/// 표 한 줄의 값(결과·도면·원래 형식·이유). 원본 `row_values`.
pub fn row_values(row: &Map<String, Value>) -> Vec<String> {
    ["결과", "도면", "원래 형식", "이유"].iter().map(|k| or_empty(row.get(*k))).collect()
}

/// 결과별 장수 — 0인 것은 뺀다. 원본 `counts_text`.
pub fn counts_text(rows: &[Map<String, Value>], names: &[&str]) -> String {
    names
        .iter()
        .filter_map(|n| {
            let c = rows.iter().filter(|r| rstr(r, "결과") == *n).count();
            (c > 0).then(|| format!("{n} {c}"))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn fails_of(result: &Value) -> Vec<&str> {
    result.get("실패").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

/// 실행 자체의 실패 글(상태 파일 저장 실패 등) — 없으면 빈 글. `실패` 칸이 없는 옛 결과도 받는다. 원본 `failure_text`.
pub fn failure_text(result: &Value) -> String {
    let fails = fails_of(result);
    let Some(first) = fails.first() else { return String::new() };
    let mut t = format!("실행 중 문제가 있었습니다 — {first}");
    if fails.len() > 1 {
        t += &format!(" 외 {}건", fails.len() - 1);
    }
    t
}

/// 실행 요약 한 줄. 원본 `summary_text`.
pub fn summary_text(result: &Value) -> String {
    let parts: Vec<String> = result
        .get("요약")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter(|(_, n)| n.as_i64().unwrap_or(0) != 0).map(|(r, n)| format!("{r} {n}")).collect())
        .unwrap_or_default();
    let mut text = parts.join(" · ");
    let sep = |t: &str| if t.is_empty() { "" } else { " · " };
    let n = fails_of(result).len();
    if n > 0 {
        text = format!("{text}{}실행 문제 {n}", sep(&text));
    }
    let left = result.get("남음").and_then(Value::as_i64).unwrap_or(0);
    if left != 0 {
        text = format!("{text}{}남은 도면 {left} — 다시 [실행]하면 이어서", sep(&text));
    }
    text
}

/// 요약 줄 끝 — 표가 어느 폴더의 결과인지(폴더 이름만). 원본 `where_text`.
pub fn where_text(label: &str, folder: &str) -> String {
    let name = Path::new(folder).file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty());
    format!("{label}: {}", name.unwrap_or_else(|| folder.to_string()))
}

/// 표 줄 요약 줄(앞부분) — 미리 보기는 "미리 보기 · …", 실행은 [`summary_text`]. 뒤에 `where_` 를 ` · ` 로 잇는다.
pub fn summary_line(rows: &[Map<String, Value>], preview: bool, result: Option<&Value>, where_: &str) -> String {
    let text = if preview {
        format!("미리 보기 · {}", if rows.is_empty() { "DWG 0".to_string() } else { counts_text(rows, &PREVIEW) })
    } else {
        result.map(summary_text).unwrap_or_default()
    };
    [text.as_str(), where_].iter().filter(|t| !t.is_empty()).copied().collect::<Vec<_>>().join(" · ")
}

/// 실행이 끝났을 때 상태 줄에 낼 글·수준. 원본 `run` 의 `done`.
pub fn run_status(result: &Value) -> (String, &'static str) {
    let fail = failure_text(result);
    if !fail.is_empty() {
        return (fail, "error");
    }
    if result.get("엑셀").is_none_or(Value::is_null) {
        return (NO_EXCEL.to_string(), "warn");
    }
    let summary = result.get("요약").and_then(Value::as_object);
    let bad = result.get("남음").and_then(Value::as_i64).unwrap_or(0) != 0 || BAD.iter().any(|r| summary.and_then(|s| s.get(*r)).and_then(Value::as_i64).unwrap_or(0) != 0);
    (summary_text(result), if bad { "warn" } else { "ok" })
}

// ---------- 규칙 편집 창 ----------

/// 일치 칸 열쇠(글자 표)
pub const MATCH: &str = "일치";

/// 규칙 구역별 (머리글, 열쇠). 원본 `COLUMNS`.
pub fn columns(section: &str) -> &'static [(&'static str, &'static str)] {
    if section == LAYER {
        &[("레이어 이름", "이름"), ("새 이름", "새_이름"), ("색 번호", "색"), ("선 종류", "선_종류")]
    } else if section == TEXT {
        &[("찾을 글자", "찾기"), ("바꿀 글자", "바꾸기"), ("일치", MATCH)]
    } else {
        &[]
    }
}

/// 구역별 안내문. 원본 `INFO`.
pub fn info(section: &str) -> &'static str {
    if section == LAYER {
        "레이어 이름마다 새 이름·색 번호(1~255)·선 종류를 적습니다. 비운 칸은 바꾸지 않습니다. 새 이름의 레이어가 이미 있으면 그 레이어로 합칩니다."
    } else {
        "완전 일치는 글자 전체가 찾을 글자와 같을 때, 부분 일치는 글자 안의 찾을 글자만 바꿉니다. 영문 대소문자는 구분하지 않습니다. 모형 공간의 한 줄·여러 줄 글자만 바꿉니다. 서식이 든 여러 줄 글자는 바꾸지 않고 '사람 확인 필요'로 남깁니다."
    }
}

pub const PASTE_INFO: &str = "엑셀에서 칸들을 복사해 [붙여넣기]하면 표 끝에 줄로 더합니다(열 순서는 표와 같게).";

/// 파이썬 `str.strip()` — 앞뒤 공백(유니코드 공백·0x1c~0x1f 포함).
fn strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

/// 일치 칸 말고 다 빈(공백만 있는) 줄인가. 원본 `blank_row`.
pub fn blank_row(section: &str, row: &[String]) -> bool {
    columns(section).iter().zip(row).filter(|((_, k), _)| *k != MATCH).all(|(_, c)| strip(c).is_empty())
}

/// 칸 글 정리 — 글자 표의 찾을·바꿀 글자는 앞뒤 공백까지 그대로, 그 밖의 칸은 앞뒤 공백을 지운다. 원본 `cell`.
pub fn cell(section: &str, key: &str, text: &str) -> String {
    if section == TEXT && key != MATCH { text.to_string() } else { strip(text).to_string() }
}

/// 클립보드 글(엑셀이 넘기는 탭 구분 — 따옴표로 감싼 칸 안의 탭·줄바꿈·"" 도 풂) → 표 줄. 모자란 칸은 빈 값,
/// 넘는 칸·빈 줄·표 머리글 줄은 버린다. 원본 `paste_rows`.
pub fn paste_rows(text: &str, section: &str) -> Result<Vec<Vec<String>>, String> {
    let cols = columns(section);
    let mut rows = Vec::new();
    for line in csv_tab_rows(text)? {
        let mut cells: Vec<String> = cols.iter().zip(&line).map(|((_, k), c)| cell(section, k, c)).collect();
        cells.resize(cols.len(), String::new());
        let heads: Vec<&str> = cols.iter().map(|(h, _)| *h).collect();
        let stripped: Vec<&str> = cells.iter().map(|c| strip(c)).collect();
        if !blank_row(section, &cells) && stripped != heads {
            rows.push(cells);
        }
    }
    Ok(rows)
}

/// 규칙 → 표 줄(빈 칸은 ""). 원본 `rules_to_rows`.
pub fn rules_to_rows(section: &str, rules: &Rules) -> Vec<Vec<String>> {
    if section == LAYER {
        rules
            .layers
            .iter()
            .map(|r: &LayerRule| vec![r.name.clone(), r.new_name.clone().unwrap_or_default(), r.color.map(|c| c.to_string()).unwrap_or_default(), r.ltype.clone().unwrap_or_default()])
            .collect()
    } else {
        rules.texts.iter().map(|r: &TextRule| vec![r.find.clone(), r.rep.clone(), r.mode.clone()]).collect()
    }
}

/// 표 줄 → 규칙 줄(공백만 있는 칸 None, 색은 정수로 읽히면 정수 — 아니면 글 그대로 두어 저장 때 검사 글, 일치 빈 칸은 완전). 원본 `rows_to_rules`.
pub fn rows_to_rules(section: &str, rows: &[Vec<String>]) -> Vec<Value> {
    rows.iter()
        .map(|row| {
            let mut r = Map::new();
            for ((_, k), c) in columns(section).iter().zip(row) {
                let v = if strip(c).is_empty() { Value::Null } else { Value::String(cell(section, k, c)) };
                r.insert((*k).to_string(), v);
            }
            if let Some(Value::String(c)) = r.get("색").cloned() {
                // 파이썬 int(): 앞뒤 공백·부호·밑줄 낀 숫자 허용(여기서는 이미 strip 됨)
                if let Ok(n) = c.replace('_', "").parse::<i64>() {
                    if !c.starts_with('_') && !c.ends_with('_') && !c.contains("__") {
                        r.insert("색".into(), Value::from(n));
                    }
                }
            }
            if let Some(m) = r.get_mut(MATCH) {
                if m.is_null() {
                    *m = Value::String(MODES[0].to_string());
                }
            }
            Value::Object(r)
        })
        .collect()
}

/// 규칙 편집 창 [저장] — 빈 줄을 뺀 표 줄을 규칙으로 바꾸고, 저장 직전 파일을 다시 읽어 **그 구역만** 바꿔 쓴다
/// (다른 창이 그 사이 저장한 다른 작업 구역을 덮지 않게). 돌려주는 값: 저장한 줄 수. 원본 `RuleDialog.save`.
pub fn save_section(section: &str, rows: &[Vec<String>], path: Option<&Path>) -> Result<usize, String> {
    let kept: Vec<Vec<String>> = rows.iter().filter(|r| !blank_row(section, r)).cloned().collect();
    let rules = rows_to_rules(section, &kept);
    let now = super::rules::load_rules(path).map_err(|e| format!("규칙 파일을 다시 읽지 못해 저장하지 않았습니다 — {e}"))?;
    let mut data = serde_json::to_value(&now).map_err(|e| e.to_string())?;
    data[section] = Value::Array(rules.clone());
    super::rules::save_rules(&data, path).map_err(|e| e.0)?;
    Ok(rules.len())
}
