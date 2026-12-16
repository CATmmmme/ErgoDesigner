//! 도면 복사 화면이 쓰는 글·요약 규칙 — 화면 없이 시험할 수 있는 부분. 원본: ui/tabs/drawing_path.py 53~196줄
//! (`exclusion_label`·`log_level`·`process_summary`·`open_message`·`field_label`·`class_excl_hint`·`distribute_summary`·`last_dist_text`).
//! 화면(web/js/tools/drawing_path.js)은 이 글을 Rust 명령으로 받아 그대로 보인다(글이 두 곳에서 어긋나지 않게).

use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::Value;

use super::process::{DistributeResult, ProcessResult};
use super::{split_kws, subst_tag, Exclusion, Subst, CLASS_EXCL_MATCH, TAG_SUBST};
use crate::explorer::OpenMode;
use crate::tools::drawing_index::win_path;

/// 화면에 보일 경로 — 원본 `widgets.display_path`(`os.path.normpath`). 빈 값은 빈 글자.
pub fn display_path(p: &str) -> String {
    let s = p.trim();
    if s.is_empty() {
        String::new()
    } else {
        win_path(s)
    }
}

pub fn exclusion_label(e: &Exclusion) -> String {
    format!("제외 폴더 — 일치 {} · 포함 {}", e.exact.len(), e.contains.len())
}

/// 로그 한 줄 -> 레벨(원본 `log_level` — 옛 `App._tag` 규칙 그대로)
pub fn log_level(msg: &str) -> &'static str {
    if msg.contains("실패") || msg.contains("[경고]") || msg.contains("오류") {
        "error"
    } else if msg.contains("[제외]") || msg.contains("제외(분류명칭") || msg.contains("없음") || msg.contains("미지정") {
        "warn"
    } else if msg.contains("복사완료") || msg.contains("완료") {
        "ok"
    } else if msg.starts_with('[') || msg.starts_with('-') || msg.starts_with('=') {
        "check"
    } else {
        "info"
    }
}

/// 요약 — (로그 줄들, 완료 알림 문구, 확인이 필요한가). `warn` 이면 `msg` 첫 줄이 까닭이고 화면은 '완료' 대신 확인 필요로 알린다
/// (찾은 도면·복사한 파일이 0개인데 '완료' 로만 끝나 보이던 결함 — 다른 PC 2026-11-30)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Summary {
    pub lines: Vec<String>,
    pub msg: String,
    pub warn: bool,
}

/// 1단계에서 아무것도 못 찾았거나 복사하지 못했을 때의 까닭 한 줄(없으면 None)
fn process_warn(r: &ProcessResult) -> Option<String> {
    let found = r.ok + r.multi;
    if found == 0 && r.miss == 0 {
        return Some("처리한 도면번호가 없습니다 — 도면번호를 읽은 행이 0개입니다. 도면번호 열·머리글·시트(첫 시트만 읽음)를 확인하세요(경로가 이미 적힌 행 건너뛰기를 켰다면 그 행은 처리하지 않습니다).".to_string());
    }
    if found == 0 {
        return Some(format!("찾은 도면이 0개입니다 — 도면번호 {}건 모두 검색 폴더에서 못 찾았습니다. 파일 이름·확장자 설정·검색 폴더를 확인하세요.", r.miss));
    }
    if !r.copy_dir.is_empty() && r.cp_ok + r.cp_skip == 0 {
        return Some(format!("도면 {found}건을 찾았지만 복사된 파일이 0개입니다(제외 {} / 실패 {}) — 로그를 확인하세요.", r.cp_excl, r.cp_fail));
    }
    None
}

/// 2단계에서 한 파일도 복사하지 못했을 때의 까닭 한 줄(없으면 None)
fn distribute_warn(r: &DistributeResult) -> Option<String> {
    if r.ok + r.skip > 0 {
        return None;
    }
    let ex = if r.excl > 0 { format!("분류명칭 제외 {} / ", r.excl) } else { String::new() };
    Some(format!("복사된 파일이 0개입니다 — {ex}폴더 미지정 {} / 작업파일 없음 {} / 분류 없음 {} / 실패 {}건. 분류명칭·작업 폴더·폴더 지정을 확인하세요.", r.nomap, r.nofile, r.noclass, r.fail))
}

/// 까닭 줄을 알림 문구 맨 앞에 붙인다
fn with_warn(msg: String, warn: Option<String>) -> (String, bool) {
    match warn {
        Some(w) => (format!("※ {w}\n\n{msg}"), true),
        None => (msg, false),
    }
}

pub fn process_summary(r: &ProcessResult) -> Summary {
    let mut lines = vec!["=".repeat(62), format!("검색  |  단일 {}건 / 중복 {}건 / 미발견 {}건", r.ok, r.multi, r.miss)];
    let copy = !r.copy_dir.is_empty();
    if copy {
        lines.push(format!("복사  |  성공 {}건 / 기존유지 {}건 / 제외 {}건 / 실패 {}건", r.cp_ok, r.cp_skip, r.cp_excl, r.cp_fail));
    }
    let out = display_path(&r.out);
    lines.push(format!("저장  |  {out}"));
    lines.push("=".repeat(62));
    let mut msg = format!("검색: 단일 {} / 중복 {} / 미발견 {}\n", r.ok, r.multi, r.miss);
    if copy {
        msg += &format!("복사: 성공 {} / 기존유지 {} / 제외 {} / 실패 {}\n", r.cp_ok, r.cp_skip, r.cp_excl, r.cp_fail);
    }
    msg += &format!("\n저장 위치:\n{out}");
    if r.out.rsplit_once('.').is_some_and(|(b, _)| b.ends_with("_경로추가")) {
        msg += "\n(원본 엑셀은 그대로 두고 사본에 적었습니다)";
    }
    let (msg, warn) = with_warn(msg, process_warn(r));
    Summary { lines, msg, warn }
}

/// 배포 후 폴더 열기 결과 문구(원본 `open_message`)
pub fn open_message(mode: Option<OpenMode>, dirs: &[String]) -> String {
    let n = dirs.len();
    match mode {
        Some(OpenMode::Tabs) => format!("탐색기 탭 {n}개로 열었습니다"),
        Some(OpenMode::Windows) => format!("창 {n}개로 열었습니다(자동화 미지원/일부 실패)"),
        Some(OpenMode::List) if n > 0 => format!("{n}곳 — 목록 창에서 더블클릭하면 엽니다"),
        _ => String::new(),
    }
}

/// 입력칸 위 라벨 — `라벨(힌트)`
pub fn field_label(label: &str, hint: &str) -> String {
    if hint.is_empty() {
        label.to_string()
    } else {
        format!("{label}({hint})")
    }
}

/// 분류 제외 단어 칸의 힌트 — 일치 방식([`CLASS_EXCL_MATCH`])을 따른다
pub fn class_excl_hint() -> String {
    format!("| 로 구분, {}", if CLASS_EXCL_MATCH == "exact" { "같으면 제외" } else { "들어 있으면 제외" })
}

pub fn distribute_summary(r: &DistributeResult, mode: Option<OpenMode>, open_dirs: &[String]) -> Summary {
    let om = open_message(mode, open_dirs);
    let ex_part = if r.excl > 0 { format!("분류명칭 제외 {}건 / ", r.excl) } else { String::new() };
    let mut lines = vec![
        "=".repeat(60),
        format!("복사  |  성공 {}건 / 기존유지 {}건 / 실패 {}건", r.ok, r.skip, r.fail),
        format!("제외  |  {ex_part}폴더 미지정 {}건 / 작업파일 없음 {}건 / 분류 없음 {}건", r.nomap, r.nofile, r.noclass),
        format!("폴더  |  {}곳에 배포", r.folders),
    ];
    if !om.is_empty() {
        lines.push(format!("열기  |  {om}"));
    }
    let out = display_path(&r.out);
    lines.push(format!("저장  |  {out}"));
    lines.push("=".repeat(60));
    let mut msg = format!("복사: 성공 {} / 기존유지 {} / 실패 {}\n", r.ok, r.skip, r.fail);
    msg += &if r.excl > 0 { format!("제외: 분류명칭 제외 {} / ", r.excl) } else { "제외: ".to_string() };
    msg += &format!("폴더 미지정 {} / 작업파일 없음 {}\n배포 폴더: {}곳", r.nomap, r.nofile, r.folders);
    if !om.is_empty() {
        msg += &format!("\n열기: {om}");
    }
    msg += &format!("\n\n저장 위치:\n{out}");
    let (msg, warn) = with_warn(msg, distribute_warn(r));
    Summary { lines, msg, warn }
}

/// 버튼 옆 작은 글자 — "9/29 14:05 · 폴더 6개"(없으면 빈 글자). `rec` = 설정의 `last_distribute` `{t, dirs, out}`.
pub fn last_dist_text(rec: &Value) -> String {
    let Some(dirs) = rec.get("dirs").and_then(|d| d.as_array()).filter(|d| !d.is_empty()) else { return String::new() };
    let t = rec.get("t").and_then(|t| t.as_str()).unwrap_or("");
    let when = match NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S") {
        Ok(d) => {
            use chrono::{Datelike, Timelike};
            format!("{}/{} {:02}:{:02}", d.month(), d.day(), d.hour(), d.minute())
        }
        Err(_) => t.chars().take(16).collect(),
    };
    format!("{when} · 폴더 {}개", dirs.len())
}

/// 대체 문구 줄 안내(원본 `refresh_subst_label`) — 켠 줄 앞 네 개와 "외 n"
pub fn subst_label(rules: &[Subst]) -> String {
    let on: Vec<&Subst> = rules.iter().filter(|r| r.on).collect();
    if on.is_empty() {
        return "대체 문구 없음(끔)".to_string();
    }
    let head: Vec<String> = on.iter().take(4).map(|r| subst_tag(&r.a, &r.b, &r.mode)[TAG_SUBST.len()..].to_string()).collect();
    format!("못 찾으면 바꿔 다시 찾기: {}{}", head.join(", "), if on.len() > 4 { format!(" 외 {}", on.len() - 4) } else { String::new() })
}

/// 분류명칭 제외 단어 칸 글자 -> 그 분류가 걸리면 `제외(분류명칭: 단어)`
pub fn class_excl_of(name: &str, kws_text: &str) -> Option<String> {
    super::class_excluded(name, &split_kws(kws_text), None).map(|w| super::class_excl_text(&w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::os;
    use crate::tools::drawing_path::{exclusion_cfg, norm_subst};
    use serde_json::json;

    fn pr() -> ProcessResult {
        ProcessResult { ok: 6, multi: 4, miss: 2, cp_ok: 8, cp_skip: 2, cp_excl: 1, cp_fail: 0, out: "/w/list.xlsx".into(), copy_dir: "/w/도면파일".into(), ..Default::default() }
    }

    #[test]
    fn log_level_follows_old_tag_rules() {
        // 원본 test_tab_drawing_path: 실패·경고·오류 → error, 제외·없음·미지정 → warn, 완료 → ok, 머리표 → check
        assert_eq!(log_level("복사 실패: a"), "error");
        assert_eq!(log_level("[경고] x"), "error");
        assert_eq!(log_level("[제외] x"), "warn");
        assert_eq!(log_level("제외(분류명칭: 폐기)"), "warn");
        assert_eq!(log_level("미지정"), "warn");
        assert_eq!(log_level("복사완료 3건"), "ok");
        assert_eq!(log_level("[검색] 시작"), "check");
        assert_eq!(log_level("---"), "check");
        assert_eq!(log_level("그냥 글"), "info");
        // 실패가 완료보다 먼저
        assert_eq!(log_level("완료했지만 실패 1건"), "error");
    }

    #[test]
    fn process_summary_text_is_original() {
        let s = process_summary(&pr());
        assert_eq!(s.lines[0], "=".repeat(62));
        assert_eq!(s.lines[1], "검색  |  단일 6건 / 중복 4건 / 미발견 2건");
        assert_eq!(s.lines[2], "복사  |  성공 8건 / 기존유지 2건 / 제외 1건 / 실패 0건");
        assert_eq!(s.lines[3], format!("저장  |  {}", os("/w/list.xlsx")));
        assert_eq!(s.msg, format!("검색: 단일 6 / 중복 4 / 미발견 2\n복사: 성공 8 / 기존유지 2 / 제외 1 / 실패 0\n\n저장 위치:\n{}", os("/w/list.xlsx")));
        assert!(!s.warn);
        // 사본(_경로추가)에 적으면 원본이 그대로라는 안내가 붙는다
        let mut r = pr();
        r.out = "/w/list_경로추가.xlsx".into();
        assert!(process_summary(&r).msg.ends_with("\n(원본 엑셀은 그대로 두고 사본에 적었습니다)"));
        // 찾은 게 없거나 복사된 게 없으면 까닭 줄이 맨 앞에 붙고 warn
        let none = ProcessResult { miss: 2, copy_dir: "/w/도면파일".into(), ..Default::default() };
        let s = process_summary(&none);
        assert!(s.warn && s.msg.starts_with("※ 찾은 도면이 0개입니다 — 도면번호 2건"), "{}", s.msg);
        let s = process_summary(&ProcessResult::default());
        assert!(s.warn && s.msg.starts_with("※ 처리한 도면번호가 없습니다"), "{}", s.msg);
        let nocopy = ProcessResult { ok: 3, cp_fail: 3, copy_dir: "/w/도면파일".into(), ..Default::default() };
        let s = process_summary(&nocopy);
        assert!(s.warn && s.msg.starts_with("※ 도면 3건을 찾았지만 복사된 파일이 0개입니다(제외 0 / 실패 3)"), "{}", s.msg);
        // 복사를 끄고 찾기만 했으면 복사 0개는 까닭이 아니다
        assert!(!process_summary(&ProcessResult { ok: 3, ..Default::default() }).warn);
        // 복사를 끄면(복사 폴더 없음) 복사 줄이 없다
        let mut r = pr();
        r.copy_dir.clear();
        let s = process_summary(&r);
        assert_eq!(s.lines.len(), 4);
        assert!(!s.msg.contains("복사:"));
    }

    #[test]
    fn distribute_summary_and_open_message() {
        let r = DistributeResult { ok: 5, skip: 1, fail: 0, nomap: 2, nofile: 3, noclass: 0, excl: 2, out: "/w/x_분류완료.xlsx".into(), folders: 3, made_dirs: vec![] };
        let dirs: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let s = distribute_summary(&r, Some(OpenMode::Tabs), &dirs);
        assert_eq!(s.lines[2], "제외  |  분류명칭 제외 2건 / 폴더 미지정 2건 / 작업파일 없음 3건 / 분류 없음 0건");
        assert_eq!(s.lines[3], "폴더  |  3곳에 배포");
        assert_eq!(s.lines[4], "열기  |  탐색기 탭 3개로 열었습니다");
        assert!(s.msg.contains("제외: 분류명칭 제외 2 / 폴더 미지정 2 / 작업파일 없음 3"));
        assert!(s.msg.contains("열기: 탐색기 탭 3개로 열었습니다"));
        // 분류명칭 제외가 0건이면 옛 문구 그대로
        let mut r0 = r.clone();
        r0.excl = 0;
        let s0 = distribute_summary(&r0, None, &[]);
        assert_eq!(s0.lines[2], "제외  |  폴더 미지정 2건 / 작업파일 없음 3건 / 분류 없음 0건");
        assert_eq!(s0.lines.len(), 6);
        assert_eq!(open_message(Some(OpenMode::Windows), &dirs), "창 3개로 열었습니다(자동화 미지원/일부 실패)");
        assert_eq!(open_message(Some(OpenMode::List), &dirs), "3곳 — 목록 창에서 더블클릭하면 엽니다");
        assert_eq!(open_message(Some(OpenMode::List), &[]), "");
    }

    #[test]
    fn labels_and_hints() {
        assert_eq!(field_label("확장자", "비우면 전체"), "확장자(비우면 전체)");
        assert_eq!(field_label("머리글", ""), "머리글");
        assert_eq!(class_excl_hint(), "| 로 구분, 들어 있으면 제외");
        let e = exclusion_cfg(&json!({"excl_exact": ["OLD"], "excl_contains": "폐기|임시"}));
        assert_eq!(exclusion_label(&e), "제외 폴더 — 일치 1 · 포함 2");
    }

    #[test]
    fn last_dist_text_formats_time() {
        assert_eq!(last_dist_text(&json!({"t": "2026-09-29T14:05:12", "dirs": ["a", "b"]})), "9/29 14:05 · 폴더 2개");
        assert_eq!(last_dist_text(&json!({"t": "엉뚱한 글자 열여섯자 넘는 값입니다", "dirs": ["a"]})), "엉뚱한 글자 열여섯자 넘는 값 · 폴더 1개".chars().take(16).collect::<String>() + " · 폴더 1개");
        assert_eq!(last_dist_text(&json!({})), "");
        assert_eq!(last_dist_text(&json!({"dirs": []})), "");
    }

    #[test]
    fn subst_label_lists_on_rules() {
        assert_eq!(subst_label(&norm_subst(None)), "못 찾으면 바꿔 다시 찾기: O000=O00");
        let off = norm_subst(Some(&json!([{"a": "X", "b": "Y", "on": false}])));
        assert_eq!(subst_label(&off), "대체 문구 없음(끔)");
        let many = norm_subst(Some(&json!([{"a":"A1","b":"B1"},{"a":"A2","b":"B2","mode":"a2b"},{"a":"A3","b":"B3"},{"a":"A4","b":"B4"},{"a":"A5","b":"B5"},{"a":"A6","b":"B6"}])));
        assert_eq!(subst_label(&many), "못 찾으면 바꿔 다시 찾기: A1=B1, A2→B2, A3=B3, A4=B4 외 2");
    }

    #[test]
    fn class_exclusion_text() {
        assert_eq!(class_excl_of("폐기분", "폐기|임시"), Some("제외(분류명칭: 폐기)".to_string()));
        assert_eq!(class_excl_of("가공", "폐기"), None);
        assert_eq!(class_excl_of("가공", ""), None);
    }
}
