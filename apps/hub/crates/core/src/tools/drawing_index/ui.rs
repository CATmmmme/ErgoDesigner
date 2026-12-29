//! 도면 검색 화면이 쓰는 글·요약 규칙 — 화면 없이 시험할 수 있는 부분. 원본: ui/tabs/drawing_index.py 100~240줄
//! (`progress_text`·`skipped_text`·`scan_summary`·`cancel_text`·`root_rows`·`index_status`·`drawer_title`·`count_text`·`result_rows`).

use serde::Serialize;
use serde_json::{Map, Value};

use super::search::{age_text, Index, ManyRow, SearchResult, Stale, CAPPED as CAPPED_RANK, RANK_EXACT, RANK_PATH};
use super::{basename, Stats};
use crate::tools::drawing_path::ui::display_path;

pub const IDLE_EMPTY: &str = "대상 폴더를 고르세요. [대상 폴더…]에서 추가하거나 폴더를 창에 끌어놓으면 됩니다.";
pub const IDLE_NO_INDEX: &str = "색인이 없습니다. [경로색인]을 누르면 대상 폴더를 훑어 검색 목록을 만듭니다.";
pub const IDLE_READY: &str = "검색어를 입력하세요.";
pub const DWG_NO_LIST: &str = "DWG 목록이 없습니다. [경로색인]을 하면 DWG 파일도 모읍니다.";

/// 진행 줄(원본 문구 + 코어가 주는 "[i/n] 루트 — 분류")
pub fn progress_text(scanned: u64, products: u64, where_: &str) -> String {
    format!("훑은 폴더 {scanned}, 찾은 제품 {products}, 지금 보는 곳: {}", if where_.is_empty() { "-" } else { where_ })
}

/// 건너뛴 루트 줄(없으면 빈 글자)
pub fn skipped_text(skipped: &[(String, String)]) -> String {
    if skipped.is_empty() {
        return String::new();
    }
    let mut lines = vec![String::new(), format!("건너뛴 대상 폴더 {}개:", skipped.len())];
    lines.extend(skipped.iter().map(|(r, why)| format!("  - {} : {why}", display_path(r))));
    lines.join("\n")
}

/// 천 단위 쉼표(`format(n, ",")`)
pub fn comma(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn stat(m: &Map<String, Value>, k: &str) -> u64 {
    m.get(k).and_then(|v| v.as_u64()).unwrap_or(0)
}

/// 경로색인 완료 한 줄 요약. `roots_ok`·`roots_skipped` 는 훑은 결과의 통계(`stats`).
pub fn scan_summary(rows: usize, roots_ok: u64, roots_skipped: u64, elapsed: f64, dwg: Option<usize>, carried: usize) -> String {
    let mut text = format!("경로색인 완료. 제품 폴더 {}건, 훑음 {roots_ok}, 건너뜀 {roots_skipped}, {elapsed:.1}초", comma(rows as u64));
    if let Some(d) = dwg {
        text += &format!(", DWG {}개", comma(d as u64));
    }
    if carried > 0 {
        text += &format!(". 건너뛴 폴더는 이전 색인 {}건 유지", comma(carried as u64));
    }
    text
}

pub fn cancel_text(stats: Option<&Stats>) -> String {
    match stats {
        None => "취소됨. 이전 색인을 그대로 씁니다.".to_string(),
        Some(s) => format!("취소됨. 지금까지 훑은 폴더 {}, 찾은 제품 {}. 저장하지 않고 이전 색인을 씁니다.", s.scanned, s.products),
    }
}

/// 대상 폴더별 결과 표 한 줄 — 상태 "경고"(접근 거부 있음)·"오류"(건너뜀)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RootRow {
    pub cells: Vec<Value>,
    pub status: Option<&'static str>,
}

/// `root_results`(색인) 또는 `roots`(훑기 meta)에서 표 행을 만든다
pub fn root_rows(meta: &Map<String, Value>) -> Vec<RootRow> {
    let items = meta.get("root_results").or_else(|| meta.get("roots")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for m in items {
        let Some(m) = m.as_object() else { continue };
        let root = display_path(m.get("root").and_then(|v| v.as_str()).unwrap_or(""));
        let ok = m.get("ok").map(|v| v.as_bool().unwrap_or(!v.is_null())).unwrap_or(false);
        if ok {
            let denied = stat(m, "denied");
            out.push(RootRow {
                cells: vec![root.into(), "훑음".into(), "".into(), stat(m, "rows").into(), stat(m, "scanned").into(), denied.into()],
                status: if denied > 0 { Some("경고") } else { None },
            });
        } else {
            let mut why = m.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let carried = stat(m, "carried");
            if carried > 0 {
                why += &format!(" — 이전 색인 {carried}건 유지");
            }
            out.push(RootRow {
                cells: vec![root.into(), "건너뜀".into(), why.into(), if carried > 0 { carried.into() } else { "".into() }, "".into(), "".into()],
                status: Some("오류"),
            });
        }
    }
    out
}

/// 색인 상태 줄 — (문구, 수준). 수준: "흐림"·"warn"
pub fn index_status(index: Option<&Index>, stale: &Stale) -> (String, &'static str) {
    let Some(index) = index else { return (IDLE_NO_INDEX.to_string(), "warn") };
    let n = comma(index.len() as u64);
    let created = index.created_at();
    let when = if created.is_empty() { "시각 모름".to_string() } else { created };
    let age = age_text(stale.age_days);
    let text = if index.source() == "legacy" {
        let d: String = when.chars().take(10).collect();
        format!("옛 목록({d}{}) {n}건. 옛 도구가 만든 목록입니다.", if age.is_empty() { String::new() } else { format!(", {age}") })
    } else {
        let rr = index.meta.get("root_results").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let ok = rr.iter().filter(|m| m.get("ok").map(|v| v.as_bool().unwrap_or(!v.is_null())).unwrap_or(false)).count();
        let mut t = format!("색인 {n}건, 만든 때 {when}{}\n대상 폴더 {}개 중 {ok}개 훑음", if age.is_empty() { String::new() } else { format!(" ({age})") }, rr.len());
        if let Some(d) = &index.dwg_rows {
            t += &format!(", DWG {}개", comma(d.len() as u64));
        }
        if let Some(e) = index.meta.get("elapsed").and_then(|v| v.as_f64()).filter(|e| *e != 0.0) {
            t += &format!(", {e:.1}초 걸림");
        }
        t
    };
    if stale.stale {
        (format!("{text}\n경로색인 권장: {}", stale.reasons.join(", ")), "warn")
    } else {
        (text, "흐림")
    }
}

/// 상세 칸 제목 — 한 줄이면 파일(폴더) 이름, 여러 줄이면 개수. 행 = (이름, 업체, 경로, …)
pub fn drawer_title(rows: &[[String; 4]]) -> String {
    if rows.len() != 1 {
        return format!("{}개", rows.len());
    }
    let b = basename(rows[0][2].trim_end_matches(['\\', '/']));
    if b.is_empty() {
        rows[0][0].clone()
    } else {
        b
    }
}

/// 결과 건수 줄. `dwg` = [.DWG 검색] 켬 — `index` 는 폴더 색인 그대로 받고 DWG 줄로 센다.
pub fn count_text(result: &SearchResult, index: Option<&Index>, dwg: bool) -> String {
    let Some(index) = index else { return "색인 없음".to_string() };
    let view = if dwg {
        if !index.has_dwg() {
            return DWG_NO_LIST.to_string();
        }
        index.dwg()
    } else {
        index
    };
    let total_idx = comma(view.len() as u64);
    if result.empty {
        return format!("검색어를 입력하세요. 색인 {total_idx}건");
    }
    if result.total == 0 {
        return format!("일치하는 결과가 없습니다 (색인 {total_idx}건)");
    }
    let mut text = format!("{}건 중 {}건 표시", comma(result.total as u64), comma(result.hits.len() as u64));
    if result.truncated() {
        text += ". 검색어를 좁히세요";
    }
    text
}

/// 결과 표 상태 — 제품명 완전 일치는 "완료"(초록), 경로에만 걸린 행은 "흐림"
pub fn rank_status(rank: u8) -> Option<&'static str> {
    match rank {
        RANK_EXACT => Some("완료"),
        RANK_PATH => Some("흐림"),
        _ => None,
    }
}

/// 줄 상태 — 이름이 같은 더 최근 수정본이 있는 과거본은 완전 일치여도 "흐림" [사용자 2026-12-29]
pub fn hit_status(rank: u8, old: bool) -> Option<&'static str> {
    if old {
        Some("흐림")
    } else {
        rank_status(rank)
    }
}

/// 표의 수정일 칸 — 이 PC 시각 `2026-12-29 09:30`, 모르면 빈 글자
pub fn time_text(secs: i64) -> String {
    use chrono::TimeZone;
    if secs <= 0 {
        return String::new();
    }
    chrono::Local.timestamp_opt(secs, 0).single().map(|t| t.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

/// 수정 시각이 없는 옛 색인일 때 상태 줄에 덧붙이는 글
pub const NO_TIMES: &str = "수정일이 없는 색인이라 이름 순으로 보입니다. [경로색인]을 한 번 하면 최신순으로 바뀝니다.";

// ---------------------------------------------------------------------------
// 여러 품번 붙여넣기(DrawBOM 1.45.0 `9b0f8c2`) — 원본 ui/tabs/drawing_index.py `MANY_*`·`many_rows`·`count_text(many=…)`
// ---------------------------------------------------------------------------
/// 검색어 칸 글자 — 칸 글자를 고치거나 지우면 보통 검색이 된다
pub fn many_query(n: usize) -> String {
    format!("[여러 품번 {n}개]")
}
pub const MISSING: &str = "못 찾음";
pub const MISSING_STATUS: &str = "오류";
/// 띠·줄 바탕은 대상 폴더 색(파랑·주황…)과 겹치지 않는 회색, 글자색(상태)으로 구분 [사용자 2026-12-04]
pub const MISSING_KEY: &str = "#9ca3af";
/// 표 상한으로 줄이 빠진 찾은 품번
pub const CAPPED: &str = "찾음 — 상한으로 생략";
pub const CAPPED_STATUS: &str = "경고";
pub const CAPPED_KEY: &str = "#6b7280";
pub const MANY_NONE: &str = "붙여 넣은 글에 품번이 없습니다(줄마다 첫 열을 품번으로 봅니다).";
pub const MANY_EXPORT_WAIT: &str = "여러 품번을 찾는 중입니다. 다 찾은 뒤 엑셀로 내보내세요.";
pub fn many_over(total: usize, shown: usize) -> String {
    format!("붙여 넣은 품번 {}개 중 앞 {}개만 찾습니다.", comma(total as u64), comma(shown as u64))
}
pub fn many_progress(n: usize, total: usize) -> String {
    format!("품번 검색 중 {}/{}", comma(n as u64), comma(total as u64))
}

/// 여러 품번 결과 표의 한 줄 — `idx` 가 None 이면 못 찾음(`kind` = "missing") 또는 상한으로 생략(`kind` = "capped")
#[derive(Debug, Clone, PartialEq)]
pub struct ManyLine {
    pub cells: [String; 4],
    pub status: Option<&'static str>,
    pub idx: Option<usize>,
    pub group: usize,
    pub kind: Option<&'static str>,
}

/// 여러 품번 결과 표 — `rows` = `search_many` 줄. 못 찾은 품번은 첫 칸 품번·경로 칸 '못 찾음'(오류 색), 상한으로 줄이 빠진 찾은 품번은
/// 경로 칸 `CAPPED`(경고 색). `results` = 품번별 결과(과거본 표시). 원본 `many_rows`.
pub fn many_lines(index: &Index, terms: &[String], rows: &[ManyRow], results: &[SearchResult]) -> Vec<ManyLine> {
    let mut nth = vec![0usize; terms.len()]; // 품번마다 몇 번째 찾은 줄인가 — 줄은 품번별 결과 차례 그대로다
    rows.iter().map(|&(g, i, rank)| match i {
        None => {
            let cut = rank == Some(CAPPED_RANK);
            ManyLine {
                cells: [terms[g].clone(), String::new(), (if cut { CAPPED } else { MISSING }).to_string(), String::new()],
                status: Some(if cut { CAPPED_STATUS } else { MISSING_STATUS }),
                idx: None,
                group: g,
                kind: Some(if cut { "capped" } else { "missing" }),
            }
        }
        Some(i) => {
            let [n, v, p, r] = &index.rows[i];
            let old = results.get(g).and_then(|x| x.old.get(nth[g])).copied().unwrap_or(false);
            nth[g] += 1;
            ManyLine {
                cells: [n.clone(), v.clone(), p.clone(), r.clone()], // 단일 검색 줄과 같이 날것 — 보이는 글·대상 폴더 색 띠는 화면이 정한다
                status: rank.and_then(|k| u8::try_from(k).ok()).and_then(|k| hit_status(k, old)),
                idx: Some(i),
                group: g,
                kind: None,
            }
        }
    }).collect()
}

/// 여러 품번 건수 줄. `shown` = 보인 찾은 줄 수, `rows` = 찾은 줄 수(상한 앞). 원본 `count_text(many=…)`.
pub fn count_text_many(index: Option<&Index>, results: &[SearchResult], shown: usize, rows: usize, dwg: bool) -> String {
    let Some(index) = index else { return "색인 없음".to_string() };
    if dwg && !index.has_dwg() {
        return DWG_NO_LIST.to_string(); // 원본 `count_text`: [.DWG 검색] 인데 DWG 목록이 없으면 여러 품번이어도 이 글이 먼저
    }
    let found = results.iter().filter(|r| r.total > 0).count();
    let mut text = format!(
        "품번 {}개 — 찾음 {found} · 못 찾음 {} · 여러 개 {}",
        results.len(), results.len() - found, results.iter().filter(|r| r.total > 1).count()
    );
    let cut = results.iter().filter(|r| r.truncated()).count();
    if cut > 0 {
        text += &format!(" · 잘림 {cut}(품번당 {}건까지)", comma(results[0].limit as u64));
    }
    if shown < rows {
        text += &format!(". 찾은 줄은 앞 {}줄만 표시", comma(shown as u64));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::os;
    use crate::tools::drawing_index::search::{search, Index};
    use serde_json::json;

    fn row(n: &str, v: &str, p: &str, r: &str) -> [String; 4] {
        [n.into(), v.into(), p.into(), r.into()]
    }

    #[test]
    fn progress_and_skipped_text() {
        assert_eq!(progress_text(12, 3, "[1/2] /r — 제품"), "훑은 폴더 12, 찾은 제품 3, 지금 보는 곳: [1/2] /r — 제품");
        assert_eq!(progress_text(0, 0, ""), "훑은 폴더 0, 찾은 제품 0, 지금 보는 곳: -");
        assert_eq!(skipped_text(&[]), "");
        assert_eq!(skipped_text(&[("/a".into(), "접근 불가".into())]), format!("\n건너뛴 대상 폴더 1개:\n  - {} : 접근 불가", os("/a")));
    }

    #[test]
    fn summaries() {
        assert_eq!(scan_summary(1234, 2, 1, 3.456, Some(10), 7), "경로색인 완료. 제품 폴더 1,234건, 훑음 2, 건너뜀 1, 3.5초, DWG 10개. 건너뛴 폴더는 이전 색인 7건 유지");
        assert_eq!(scan_summary(5, 1, 0, 0.04, None, 0), "경로색인 완료. 제품 폴더 5건, 훑음 1, 건너뜀 0, 0.0초");
        assert_eq!(cancel_text(None), "취소됨. 이전 색인을 그대로 씁니다.");
        let st = Stats { scanned: 9, products: 4, ..Default::default() };
        assert_eq!(cancel_text(Some(&st)), "취소됨. 지금까지 훑은 폴더 9, 찾은 제품 4. 저장하지 않고 이전 색인을 씁니다.");
        assert_eq!(comma(0), "0");
        assert_eq!(comma(999), "999");
        assert_eq!(comma(1000), "1,000");
        assert_eq!(comma(1234567), "1,234,567");
    }

    #[test]
    fn root_rows_status() {
        let meta = json!({"root_results": [
            {"root": "/a", "ok": true, "rows": 5, "scanned": 9, "denied": 0},
            {"root": "/b", "ok": true, "rows": 1, "scanned": 2, "denied": 3},
            {"root": "/c", "ok": false, "reason": "접근 불가", "carried": 4},
            {"root": "/d", "ok": false, "reason": "없음"}]});
        let rows = root_rows(meta.as_object().unwrap());
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].status, None);
        assert_eq!(rows[0].cells, vec![json!(os("/a")), json!("훑음"), json!(""), json!(5), json!(9), json!(0)]);
        assert_eq!(rows[1].status, Some("경고"));
        assert_eq!(rows[2].status, Some("오류"));
        assert_eq!(rows[2].cells[2], json!("접근 불가 — 이전 색인 4건 유지"));
        assert_eq!(rows[2].cells[3], json!(4));
        assert_eq!(rows[3].cells[3], json!(""));
        // 색인이 없으면 roots(훑기 meta)를 본다
        let m2 = json!({"roots": [{"root": "/x", "ok": true, "rows": 1, "scanned": 1, "denied": 0}]});
        assert_eq!(root_rows(m2.as_object().unwrap()).len(), 1);
    }

    #[test]
    fn index_status_lines() {
        let (t, lv) = index_status(None, &Stale::default());
        assert_eq!((t.as_str(), lv), (IDLE_NO_INDEX, "warn"));
        let meta = json!({"created_at": "2026-11-20 09:00:00", "elapsed": 2.5, "root_results": [{"root": "/a", "ok": true}, {"root": "/b", "ok": false}]});
        let ix = Index::new(vec![row("A", "", "/a/A", "/a")], meta.as_object().unwrap().clone(), Some(vec![]));
        let stale = Stale { stale: false, reasons: vec![], age_days: Some(2.0) };
        let (t, lv) = index_status(Some(&ix), &stale);
        assert_eq!(t, "색인 1건, 만든 때 2026-11-20 09:00:00 (2일 전)\n대상 폴더 2개 중 1개 훑음, DWG 0개, 2.5초 걸림");
        assert_eq!(lv, "흐림");
        let stale = Stale { stale: true, reasons: vec!["7일 지남".into(), "규칙이 바뀜".into()], age_days: Some(9.0) };
        let (t, lv) = index_status(Some(&ix), &stale);
        assert!(t.ends_with("\n경로색인 권장: 7일 지남, 규칙이 바뀜"));
        assert_eq!(lv, "warn");
    }

    #[test]
    fn titles_and_counts() {
        assert_eq!(drawer_title(&[row("제품", "", "R:\\a\\제품(업체)", "R:\\a")]), "제품(업체)");
        assert_eq!(drawer_title(&[row("a", "", "x", ""), row("b", "", "y", "")]), "2개");
        let rows = vec![row("볼트", "가", "/r/볼트(가)", "/r"), row("너트", "나", "/r/너트(나)", "/r")];
        let ix = Index::new(rows, Map::new(), None);
        assert_eq!(count_text(&search(Some(&ix), "", "", 500), Some(&ix), false), "검색어를 입력하세요. 색인 2건");
        assert_eq!(count_text(&search(Some(&ix), "없는말", "", 500), Some(&ix), false), "일치하는 결과가 없습니다 (색인 2건)");
        assert_eq!(count_text(&search(Some(&ix), "볼트", "", 500), Some(&ix), false), "1건 중 1건 표시");
        assert_eq!(count_text(&search(Some(&ix), "트", "", 1), Some(&ix), false), "2건 중 1건 표시. 검색어를 좁히세요");
        assert_eq!(count_text(&SearchResult::default(), None, false), "색인 없음");
        // DWG 목록이 없는 색인에서 [.DWG 검색]
        assert_eq!(count_text(&SearchResult::default(), Some(&ix), true), DWG_NO_LIST);
        assert_eq!(rank_status(0), Some("완료"));
        assert_eq!(rank_status(3), Some("흐림"));
        assert_eq!(rank_status(1), None);
    }
}
