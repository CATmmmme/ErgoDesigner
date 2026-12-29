//! LM 가이드 계산 요약 영역(`lmcalc`, R0762) → 중립 항목. 화면은 카드 한 장이지만 내보내기는 계산서 자료를 전부 싣는다 —
//! 머리(이름·형번·판정)·요약 표·주문 형번과 남은 일·조건·블록×구간 등가하중 표·전제·계산 과정. 값은 문서에 넣을 때의 팩 답 그대로이고 다시 셈하지 않는다.
//! 확정하지 않은 예압·정도는 '추천값(확정 전)', 완성이 아닌 주문 형번은 '미완성' 으로 적는다(PDF 계산서 `web/regions/lmcalc.js` 와 같은 표시).
use super::items::{Block, Inline, Item, plain};
use pad_core::regions::{lmcalc, table};
use serde_json::Value;

fn para(s: &str) -> Block {
    Block::Para(plain(s))
}

fn bold(s: &str) -> Block {
    Block::Para(vec![Inline::Text { text: s.into(), bold: true, italic: false }])
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 화면 카드·계산서(`web/regions/lmcalc.js` 의 fmt·fmtS·entered)와 같은 숫자 글: 가장 짧은 십진 표기에서 소수 `digits` 자리까지(0.5 올림, 끝 0 없음), 천 단위 쉼표. 숫자가 아니면 글 그대로.
fn num(v: &Value, digits: usize) -> String {
    let Some(n) = v.as_f64() else { return text(v) };
    let shortest = format!("{}", n.abs());
    let (int, frac) = shortest.split_once('.').unwrap_or((&shortest, ""));
    let keep = digits.min(frac.len());
    let mut all: Vec<u8> = int.bytes().chain(frac.bytes().take(keep)).collect();
    if frac.as_bytes().get(keep).is_some_and(|&c| c >= b'5') {
        let nines = all.iter().rev().take_while(|&&c| c == b'9').count();
        let at = all.len() - nines;
        all[at..].fill(b'0');
        match at.checked_sub(1) {
            Some(i) => all[i] += 1,
            None => all.insert(0, b'1'),
        }
    }
    let (int, frac) = all.split_at(all.len() - keep);
    let mut out = if n < 0.0 && all.iter().any(|&c| c != b'0') { "-".to_owned() } else { String::new() };
    for (i, &c) in int.iter().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(char::from(c));
    }
    let frac: String = frac.iter().map(|&c| char::from(c)).collect();
    let frac = frac.trim_end_matches('0');
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// 계산서의 '적은 그대로' 값(자릿수를 자르지 않는다).
const AS_ENTERED: usize = 20;

fn rows(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// 표: 열 이름과 줄. 줄이 없으면 싣지 않는다.
fn grid(items: &mut Vec<Item>, title: &str, columns: &[&str], cells: Vec<Vec<String>>) {
    if cells.is_empty() {
        return;
    }
    let columns = columns.iter().map(|name| table::Column { name: (*name).into(), unit: None, extra: String::new() }).collect();
    items.push(Item::Blocks(vec![bold(title)]));
    items.push(Item::Table(table::Spec { columns, cells }));
}

fn passed(v: &Value) -> &'static str {
    match v.as_bool() {
        Some(true) => "합격",
        Some(false) => "불합격",
        None => "판정 안 함",
    }
}

/// 판정 줄(계산서 첫 장의 판정 표와 같은 내용): 정적안전계수와 하한 말 · 수명 · 레일 길이.
fn verdict_lines(fs: &Value, life: &Value, rail: &Value) -> Vec<Block> {
    let mut out = Vec::new();
    if !fs["value"].is_null() {
        let (min, auto_min) = (num(&fs["min"], 2), num(&fs["auto_min"], 2));
        let value = num(&fs["value"], if fs["value"].as_f64().is_some_and(|v| v < 20.0) { 2 } else { 1 });
        let rule = if fs["auto"] == true {
            format!("{min} 이상 · 자동으로 {min} 선택")
        } else if fs["source"] == "user_lowered" {
            format!("{min} 이상 · {auto_min}에서 낮춤, 사유: {}", text(&fs["reason"]))
        } else {
            format!("{min} 이상")
        };
        out.push(para(&format!("정적안전계수: {value} — {rule} — {}", passed(&fs["ok"]))));
        if !text(&fs["text"]).is_empty() {
            out.push(para(&text(&fs["text"])));
        }
    }
    if !life["h"].is_null() {
        let hours = if life["over_100k"] == true { "10만 시간 넘음".to_owned() } else { format!("{}시간", num(&life["h"], 0)) };
        let rule = if life["required_h"].is_null() { "기준 없음".to_owned() } else { format!("{}시간 이상 — {}", num(&life["required_h"], 0), passed(&life["ok"])) };
        out.push(para(&format!("수명: {hours} — {rule}")));
    }
    if !rail["length_mm"].is_null() {
        let note = if rail["short"] == true { "필요한 길이보다 짧음".to_owned() } else { text(&rail["kind_text"]) };
        out.push(para(&format!("레일 길이: {} mm ({note}), 필요 {} mm 이상, 최대 {} mm", num(&rail["length_mm"], AS_ENTERED), num(&rail["required_mm"], 1), num(&rail["max_length_mm"], 0))));
    }
    out
}

/// 읽지 못하는 요약(손으로 고친 파일 등)도 문서에서 사라지지 않게 `Err` 로 이유를 돌려준다.
pub(super) fn region(spec: &lmcalc::Spec, depth: u8, items: &mut Vec<Item>) -> Result<(), String> {
    let c = lmcalc::parse(spec)?;
    let s = |key: &str| c.summary.get(key).cloned().unwrap_or(Value::Null);
    let title = if c.title.is_empty() { "LM 가이드 선정".to_owned() } else { c.title.clone() };
    let mut head = vec![
        Block::Heading(depth.saturating_add(1).min(6), plain(&format!("LM 가이드 선정 계산서 — {title}"))),
        bold(&format!("THK {} · {}", text(&s("model")), text(&s("verdict")))),
    ];
    head.extend(rows(&s("reasons")).iter().map(|r| para(&text(r))));
    head.extend(verdict_lines(&s("fs"), &s("life"), &s("rail")));
    let order = s("order");
    let done = order["complete"] == true;
    let number = if order["text"].is_string() { text(&order["text"]) } else { "만들 수 없음".to_owned() };
    head.push(para(&format!("주문 형번: {number}{}", if done { "" } else { " (미완성)" })));
    for p in rows(&order["pending"]) {
        head.push(para(&format!("남은 일: {}", text(p))));
    }
    for p in rows(&order["confirm"]) {
        head.push(para(&format!("확인: {}", text(p))));
    }
    for (key, label) in [("preload", "예압"), ("accuracy", "정도 등급")] {
        let g = s(key);
        if !g["grade"].is_string() {
            continue;
        }
        let state = if g["confirmed"] == true { "확정" } else { "추천값(확정 전)" };
        let page = text(&g["page"]);
        head.push(para(&format!("{label}: {} — {state}{}", text(&g["grade"]), if page.is_empty() { String::new() } else { format!(" ({page})") })));
        let (recommended, reason) = (text(&g["recommended"]), text(&g["reason"]));
        if g["confirmed"] == true && !recommended.is_empty() && g["recommended"] != g["grade"] {
            head.push(para(&format!("{label}: 추천({recommended})과 다름{}", if reason.is_empty() { String::new() } else { format!(", 사유: {reason}") })));
        }
        head.extend(rows(&g["reasons"]).iter().map(|r| para(&format!("{label} 추천 까닭: {}", text(r)))));
        if !rows(&g["confirm"]).is_empty() {
            head.push(para(&format!("{label} {}: 삼익THK에 확인", rows(&g["confirm"]).iter().map(text).collect::<Vec<_>>().join("·"))));
        }
    }
    head.extend(rows(&s("warnings")).iter().map(|w| para(&format!("주의: {}", text(w)))));
    items.push(Item::Blocks(head));
    let report = |key: &str| c.report.get(key).cloned().unwrap_or(Value::Null);
    grid(items, "조건", &["항목", "값"], rows(&report("summary")["conditions"]).iter().map(|r| vec![text(&r["label"]), text(&r["value"])]).collect());
    grid(
        items,
        "블록·구간별 등가하중 (N)",
        &["블록", "구간", "레이디얼", "역레이디얼"],
        rows(&report("load_table")).iter().map(|r| vec![text(&r["block"]), text(&r["phase_label"]), rounded(&r["PE_radial_N"]), rounded(&r["PE_reverse_radial_N"])]).collect(),
    );
    let means = report("block_means");
    if !rows(&means).is_empty() {
        let direction = |v: &Value| match v.as_str() {
            Some("radial") => "레이디얼".to_owned(),
            Some("reverse_radial") => "역레이디얼".to_owned(),
            Some("transverse") => "횡".to_owned(),
            _ => text(v),
        };
        grid(
            items,
            "블록별 평균하중 (N)",
            &["블록", "방향", "평균", "최대"],
            rows(&means).iter().map(|r| vec![text(&r["block"]), direction(&r["direction"]), rounded(&r["mean_N"]), rounded(&r["max_N"])]).collect(),
        );
    }
    let premises = report("premises");
    if !rows(&premises).is_empty() {
        items.push(Item::Blocks(vec![bold("이 계산이 전제하는 것"), Block::List { ordered: false, start: 1, items: rows(&premises).iter().map(|p| vec![para(&text(p))]).collect() }]));
    }
    grid(
        items,
        "계산 과정",
        &["항목", "식", "값 대입", "결과", "근거"],
        rows(&report("steps"))
            .iter()
            .map(|r| {
                let page = if r["matches"] == false { format!("{} · 검산값과 다름", text(&r["page"])) } else { text(&r["page"]) };
                vec![text(&r["name"]), format!("{} = {}", text(&r["symbol"]), text(&r["formula"])), text(&r["substituted"]), text(&r["result"]), page]
            })
            .collect(),
    );
    let stamp: Vec<String> = [("팩", &c.pack_version), ("문서에 넣은 때", &c.saved_at)].iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k} {v}")).collect();
    items.push(Item::Blocks(vec![para(&format!("쪽 번호는 THK 종합 카탈로그 515-1K LM 가이드 편. {}", stamp.join(" · ")))]));
    Ok(())
}

/// 하중 값: 소수 한 자리까지(화면·계산서와 같다).
fn rounded(v: &Value) -> String {
    num(v, 1)
}

#[cfg(test)]
mod tests {
    use super::num;
    use serde_json::json;

    /// JS `toLocaleString('ko-KR', {maximumFractionDigits})` 로 확인한 값.
    #[test]
    fn numbers_read_like_the_screen() {
        for (v, digits, want) in [(9.456, 2, "9.46"), (9.0, 2, "9"), (1.005, 2, "1.01"), (138.94, 1, "138.9"), (19.999, 2, "20"), (999.96, 1, "1,000"), (48123.6, 0, "48,124"), (20000.0, 0, "20,000"), (940.25, 20, "940.25"), (3000.0, 20, "3,000"), (-1234.56, 1, "-1,234.6"), (0.0, 1, "0"), (1234567.0, 0, "1,234,567")] {
            assert_eq!(num(&json!(v), digits), want, "{v} {digits}");
        }
        assert_eq!(num(&json!("글"), 1), "글");
    }
}
