//! BOM 비교 화면이 보여 줄 글·거르기 — 원본 `ui/tabs/bom_compare.py` 의 "화면 없이 시험할 수 있는 부분"
//! (`filter_rows`·`row_values`·`summary_text`·`warn_text`·`info_text`).

use super::*;

/// 상태 필터 항목 — 원본 `STATUS_FILTER`.
pub const STATUS_FILTER: [&str; 5] = ["전체", "차이만", STATUS_ADD, STATUS_DEL, STATUS_CHG];

/// 결과 표 머리 — 원본 `TABLE_COLS` 의 이름(폭은 화면이 정한다). `row_values` 와 같은 순서. 규격은 1.46.0 에서 Part Name 바로 뒤에 들어왔다.
pub const TABLE_HEAD: [&str; 9] = ["상태", "A순서", "B순서", "P/N", "Rev", "Part Name", "규격", "소요량", "바뀐 항목"];

/// 표 행 글자색 이름 — 원본 `ROW_STATUS`(`theme.STATUS_COLORS` 의 이름). 동일은 흐린 글자.
pub fn row_status_color(status: &str) -> &'static str {
    match status {
        STATUS_ADD => "추가",
        STATUS_DEL => "삭제",
        STATUS_CHG => "변경",
        _ => "흐림",
    }
}

/// 상태 필터를 통과하는 행 번호(result.rows 기준). 원본 `filter_rows`.
pub fn filter_rows(rows: &[Record], filt: &str) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(|(_, rec)| {
            let st = rec.status.as_str();
            if filt == "차이만" && st == STATUS_SAME {
                return false;
            }
            if matches!(filt, STATUS_ADD | STATUS_DEL | STATUS_CHG) && st != filt {
                return false;
            }
            true
        })
        .map(|(i, _)| i)
        .collect()
}

fn or_dash<'a>(a: &'a str, b: &'a str) -> &'a str {
    // 원본 `rev_b or rev_a or "-"`
    if !a.is_empty() {
        a
    } else if !b.is_empty() {
        b
    } else {
        "-"
    }
}

/// 표 한 행의 값(원본 `row_values` — 옛 `_refresh_tree` 와 같은 표시 규칙) 9칸 — 상태·A순서·B순서·P/N·Rev·Part Name·규격·소요량·바뀐 항목.
/// 규격 칸(DrawBOM 1.46.0 `9cdcfb2`)은 규격(`desc`) — 바뀐 줄은 '앞 → 뒤', 한쪽에만 있으면 있는 쪽, 둘 다 없으면 빈칸(소요량·Rev 와 달리 '-' 를 안 둔다).
pub fn row_values(rec: &Record) -> Vec<String> {
    let pair = |k: &str| -> (String, String) {
        match rec.field(k) {
            Some((a, b)) => (a.clone().unwrap_or_default(), b.clone().unwrap_or_default()),
            None => (String::new(), String::new()),
        }
    };
    let changed_has = |k: &str| rec.changed.iter().any(|c| c == k);
    let (rev_a, rev_b) = pair("rev");
    let rev_disp = if changed_has("rev") {
        format!("{} → {}", if rev_a.is_empty() { "-" } else { &rev_a }, if rev_b.is_empty() { "-" } else { &rev_b })
    } else {
        or_dash(&rev_b, &rev_a).to_string()
    };
    let (name_a, name_b) = pair("name");
    let (desc_a, desc_b) = pair("desc");
    let desc_disp = if changed_has("desc") {
        format!("{} → {}", if desc_a.is_empty() { "-" } else { &desc_a }, if desc_b.is_empty() { "-" } else { &desc_b })
    } else if !desc_b.is_empty() {
        desc_b
    } else {
        desc_a
    };
    let (qty_a, qty_b) = pair("qty");
    let qty_disp = if changed_has("qty") {
        format!("{} → {}", if qty_a.is_empty() { "-" } else { &qty_a }, if qty_b.is_empty() { "-" } else { &qty_b })
    } else {
        or_dash(&qty_b, &qty_a).to_string()
    };
    let changed: Vec<&str> = COMPARE_FIELDS.iter().filter(|(k, _)| changed_has(k)).map(|(_, l)| *l).collect();
    vec![
        rec.status.clone(),
        rec.a_seq.clone().unwrap_or_default(),
        rec.b_seq.clone().unwrap_or_default(),
        rec.base.clone(),
        rev_disp,
        if name_b.is_empty() { name_a } else { name_b },
        desc_disp,
        qty_disp,
        changed.join(", "),
    ]
}

/// 비교 요약 한 줄. 원본 `summary_text`.
pub fn summary_text(summary: &Summary) -> String {
    let mut txt = format!("추가 {} · 삭제 {} · 변경 {} · 동일 {}", summary.added, summary.removed, summary.changed, summary.same);
    if !summary.header_diff.is_empty() {
        let keys: Vec<&str> = summary.header_diff.iter().map(|d| d.key.as_str()).collect();
        txt += &format!("  |  머리정보 차이: {}", keys.join(", "));
    }
    if summary.notes_diff.is_some() {
        txt += "  |  꼬리 비고 다름";
    }
    txt
}

/// 읽기 경고 글. 원본 `warn_text`.
pub fn warn_text(summary: &Summary) -> String {
    if summary.warnings.is_empty() {
        String::new()
    } else {
        format!("경고 {}건 — {}", summary.warnings.len(), summary.warnings.join(" / "))
    }
}

/// 붙여넣은 BOM 한 쪽의 한 줄 안내. 원본 `info_text`.
pub fn info_text(parsed: &Parsed) -> String {
    let mut info = format!("{}품목 읽음", parsed.items.len());
    if !parsed.warnings.is_empty() {
        info += &format!("  [경고 {}건]", parsed.warnings.len());
    }
    info
}
