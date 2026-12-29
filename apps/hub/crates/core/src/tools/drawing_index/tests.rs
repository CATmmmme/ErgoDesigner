//! 도면 검색 core 시험 — 원본 tests/test_drawbom_drawing_search.py 를 옮긴 것(검색·정규화·초성·필드·순위·상한, 색인 저장/불러오기,
//! 옛 도구 캐시 가져오기, 오래됨 판단, 다시 훑기, 열기 대상, 검색 설정). 폴더 이름·경로는 모두 가짜.
//! 설정·색인 파일은 임시 폴더의 파일 경로를 직접 넘긴다(원본의 `ERGOHUB_USER_DIR` 환경변수 대신 — 시험끼리 섞이지 않는다).
//! 옮기지 않은 원본 시험: `test_settings_io_option`(설정 내보내기 `settings_io` 는 이 일감 밖 프레임 몫).

use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Map, Value};

use super::search::*;
use super::*;

const R1: &str = "X:\\가짜도면\\기계";
const R2: &str = "Y:\\가짜공유";

fn row(n: &str, v: &str, p: &str, r: &str) -> Row4 {
    [n.to_string(), v.to_string(), p.to_string(), r.to_string()]
}

fn rows7() -> Vec<Row4> {
    vec![
        row("브라켓", "가나상사", &format!("{R1}\\부품\\브라켓(가나상사)"), R1),
        row("브라켓 받침", "다라공업", &format!("{R1}\\부품\\브라켓 받침(다라공업)"), R1),
        row("받침 브라켓", "가나상사", &format!("{R1}\\조립\\받침 브라켓(가나상사)"), R1),
        row("MK-100 커버", "ABC", &format!("{R2}\\커버\\MK-100 커버(ABC)"), R2),
        row("ＭＫ２００_커버", "ＡＢＣ", &format!("{R2}\\커버\\ＭＫ２００_커버(ＡＢＣ)"), R2),
        row("축", "마바", &format!("{R2}\\브라켓모음\\축(마바)"), R2),
        row("플레이트", "사아", &format!("{R1}\\판재\\플레이트(사아)"), R1),
    ]
}

fn make_idx() -> Index {
    let mut rows = rows7();
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    let mut m = Map::new();
    m.insert("created_at".into(), json!("2026-09-27 09:00:00"));
    m.insert("roots".into(), json!([R1, R2]));
    Index::new(rows, m, None)
}

fn names(idx: &Index, r: &SearchResult) -> Vec<String> {
    r.hits.iter().map(|&i| idx.rows[i][0].clone()).collect()
}

fn names_set(idx: &Index, r: &SearchResult) -> std::collections::BTreeSet<String> {
    names(idx, r).into_iter().collect()
}

fn s(idx: &Index, q: &str) -> SearchResult {
    search(Some(idx), q, "", 500)
}

fn sp(idx: &Index, q: &str, p: &str) -> SearchResult {
    search(Some(idx), q, p, 500)
}

fn set(v: &[&str]) -> std::collections::BTreeSet<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, 0).unwrap()
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

// ── 정규화 ────────────────────────────────────────────────────────────────

#[test]
fn norm_basics() {
    assert_eq!(norm(" MK-100_A "), "mk100a");
    assert_eq!(norm("ＭＫ２００"), "mk200"); // 전각
    assert_eq!(norm("a/b\\c"), "a\\b\\c");
    assert_eq!(norm("ㅂㄹㅋ"), "ㅂㄹㅋ"); // NFKC 가 자모를 바꿔도 되돌린다
}

#[test]
fn choseong_terms() {
    assert_eq!(choseong(&norm("브라켓A")), "ㅂㄹㅋa");
    assert!(is_choseong_term("ㅂㄹㅋ"));
    assert!(is_choseong_term("mkㅋ"));
    assert!(!is_choseong_term("브ㄹ"));
    assert!(!is_choseong_term("abc"));
}

#[test]
fn rel_path_cases() {
    assert_eq!(rel_path(&format!("{R1}\\a\\b"), R1), "a\\b");
    assert_eq!(rel_path(&format!("{R1}x\\a"), R1), format!("{R1}x\\a"));
    assert_eq!(rel_path("C:\\a", ""), "C:\\a");
}

// ── 검색 ──────────────────────────────────────────────────────────────────

#[test]
fn search_empty() {
    let idx = make_idx();
    let r = s(&idx, "");
    assert!(r.empty);
    assert!(r.hits.is_empty() && r.total == 0);
    assert!(sp(&idx, "   ", " ").empty);
    assert!(search(None, "", "", 500).empty);
    assert_eq!(search(None, "브라켓", "", 500).total, 0);
}

#[test]
fn search_and_and_rank() {
    let idx = make_idx();
    let r = s(&idx, "브라켓");
    // 완전 일치 > 앞부분 > 포함 > 경로에만("브라켓모음" 폴더 아래 축)
    assert_eq!(names(&idx, &r), strs(&["브라켓", "브라켓 받침", "받침 브라켓", "축"]));
    assert_eq!(r.ranks, vec![RANK_EXACT, RANK_PREFIX, RANK_NAME, RANK_PATH]);
    let r = s(&idx, "받침 브라켓");
    assert_eq!(names(&idx, &r)[..1], strs(&["받침 브라켓"])[..]); // 공백 무시 완전 일치
    assert_eq!(names_set(&idx, &r), set(&["브라켓 받침", "받침 브라켓"]));
    assert_eq!(s(&idx, "브라켓 없는말").total, 0);
}

#[test]
fn search_normalize_case_width_hyphen() {
    let idx = make_idx();
    for q in ["mk100", "MK 100", "mk_100", "ＭＫ１００"] {
        assert_eq!(names(&idx, &s(&idx, q)), strs(&["MK-100 커버"]), "{q}");
    }
    assert_eq!(names(&idx, &s(&idx, "mk-200")), strs(&["ＭＫ２００_커버"]));
    assert_eq!(s(&idx, "abc").total, 2); // 업체(전각 포함)
}

#[test]
fn search_choseong() {
    let idx = make_idx();
    let r = s(&idx, "ㅂㄹㅋ");
    assert_eq!(names(&idx, &r), strs(&["브라켓", "브라켓 받침", "받침 브라켓"]));
    assert_eq!(r.ranks[0], RANK_EXACT);
    assert_eq!(names(&idx, &s(&idx, "ㅍㄹㅇㅌ")), strs(&["플레이트"]));
    assert_eq!(names_set(&idx, &s(&idx, "업체:ㄱㄴ")), set(&["브라켓", "받침 브라켓"]));
}

#[test]
fn search_fields() {
    let idx = make_idx();
    assert_eq!(names_set(&idx, &s(&idx, "업체:가나")), set(&["브라켓", "받침 브라켓"]));
    assert_eq!(names(&idx, &s(&idx, "제품:축")), strs(&["축"]));
    assert_eq!(s(&idx, "제품:가나").total, 0);
    assert_eq!(names_set(&idx, &s(&idx, "경로:조립")), set(&["받침 브라켓"]));
    assert_eq!(names_set(&idx, &s(&idx, "vendor:abc mk")), set(&["MK-100 커버", "ＭＫ２００_커버"]));
    // 모르는 접두어는 글자 그대로
    assert_eq!(s(&idx, "모름:브라켓").total, 0);
}

#[test]
fn search_path_box() {
    let idx = make_idx();
    // 경로 포함어(옛 B4) — 전체 경로에서, 여러 단어는 모두
    assert_eq!(sp(&idx, "", "가짜공유").total, 3);
    assert_eq!(sp(&idx, "브라켓", "조립").total, 1);
    assert_eq!(sp(&idx, "", "부품 받침").total, 1);
    assert_eq!(sp(&idx, "", "y:/가짜공유/커버").total, 2);
    // 일반 단어는 루트 아래 부분만 — 루트 이름으로는 경로에만 일치가 안 생긴다
    assert_eq!(s(&idx, "가짜공유").total, 0);
}

#[test]
fn golden_wildcard_any_length() {
    // % = 아무 글자 0개 이상 [사용자 2026-10-20]
    let rows: Vec<Row4> = ["ABCD", "AACD", "ASCD", "ACD", "ABBCD", "ABCE", "XABCD"].iter().map(|n| row(n, "업", &format!("Z:\\r\\{n}"), "Z:\\r")).collect();
    let idx = Index::new(rows, Map::new(), None);
    let r = s(&idx, "A%CD");
    assert_eq!(names_set(&idx, &r), set(&["ABCD", "AACD", "ASCD", "ACD", "ABBCD", "XABCD"]));
    let n = names(&idx, &r);
    assert_eq!(r.ranks[n.iter().position(|x| x == "ABCD").unwrap()], RANK_EXACT);
    assert_eq!(r.ranks[n.iter().position(|x| x == "XABCD").unwrap()], RANK_NAME);
    assert_eq!(sp(&idx, "", "r\\a%e").total, 1); // 경로 포함어에도
}

#[test]
fn regression_no_wildcard_unchanged() {
    let idx = make_idx();
    assert!(wild_pattern("abc").is_none());
    assert_eq!(names(&idx, &s(&idx, "브라켓")), strs(&["브라켓", "브라켓 받침", "받침 브라켓", "축"]));
    assert_eq!(s(&idx, "브라켓 없는말").total, 0);
}

#[test]
fn edge_wildcard() {
    // 정규식 특수 글자는 글자 그대로, % 만 단독이면 모두, 초성·필드와 함께
    let rows = vec![row("A.B(1)", "업", "Z:\\r\\a", "Z:\\r"), row("AXB(1)", "업", "Z:\\r\\b", "Z:\\r")];
    let idx = Index::new(rows, Map::new(), None);
    assert_eq!(names(&idx, &s(&idx, "a.b%")), strs(&["A.B(1)"]));
    assert_eq!(s(&idx, "%").total, 2);
    assert_eq!(s(&idx, "%%").total, 2);
    let m = make_idx();
    assert_eq!(names_set(&m, &s(&m, "ㅂ%ㅋ")), set(&["브라켓", "브라켓 받침", "받침 브라켓"]));
    assert_eq!(names(&m, &s(&m, "제품:mk%커버")), strs(&["MK-100 커버", "ＭＫ２００_커버"]));
    assert_eq!(s(&m, "업체:가%상사").total, 2);
}

/// 조각 차례 찾기 = 정규식(.*) 과 같은 답 — 포함·앞부분·전체. 정규식 엔진 대신 정의 그대로의 되짚기 풀이로 견준다(원본은 `re`).
fn brute(parts: &[&str], s: &str, start: bool, end: bool) -> bool {
    // 정규식 `p0.*p1.*…` 의 search / match / fullmatch 와 같다
    fn go(parts: &[&str], s: &str, pos: usize) -> Vec<usize> {
        // parts[0] 이 pos 이후 어디서든 시작하는 끝 자리 목록
        let mut ends = Vec::new();
        let Some((p, rest)) = parts.split_first() else { return vec![pos] };
        for k in pos..=s.len() {
            if s.get(k..).map(|t| t.starts_with(p)).unwrap_or(false) {
                ends.extend(go(rest, s, k + p.len()));
            }
        }
        ends
    }
    let (first, tail) = parts.split_first().unwrap();
    let starts: Vec<usize> = if start { if s.starts_with(first) { vec![0] } else { vec![] } } else { (0..=s.len()).filter(|&k| s.get(k..).map(|t| t.starts_with(first)).unwrap_or(false)).collect() };
    starts.into_iter().any(|k| go(tail, s, k + first.len()).into_iter().any(|e| !end || e == s.len()))
}

#[test]
fn golden_wildcard_same_as_regex() {
    let mut words: Vec<String> = vec![String::new()];
    let mut cur: Vec<String> = vec![String::new()];
    for _ in 0..4 {
        cur = cur.iter().flat_map(|w| ["a", "b"].map(|c| format!("{w}{c}"))).collect();
        words.extend(cur.clone());
    }
    for t in ["a%b", "%a", "a%", "ab%ba", "a%a%a", "%%", "b%%a", "%ab%"] {
        let w = wild_pattern(t).unwrap();
        let parts: Vec<&str> = t.split('%').collect();
        for sw in &words {
            assert_eq!(w.search(sw), brute(&parts, sw, false, false), "search t={t} s={sw}");
            assert_eq!(w.matches(sw), brute(&parts, sw, true, false), "match t={t} s={sw}");
            assert_eq!(w.fullmatch(sw), brute(&parts, sw, true, true), "fullmatch t={t} s={sw}");
        }
    }
}

#[test]
fn edge_wildcard_many_percent_fast() {
    // 학술팀 P1(2026-10-20) — % 를 많이 쓴 안 맞는 검색어도 되짚기 없이 빨리
    let rows: Vec<Row4> = (0..3000).map(|i| row(&format!("{}{i}", "A".repeat(50)), "업", &format!("Z:\\r\\{}", "A".repeat(50)), "Z:\\r")).collect();
    let idx = Index::new(rows, Map::new(), None);
    let t0 = std::time::Instant::now();
    assert_eq!(s(&idx, "제품:A%A%A%A%A%A%A%A%Z").total, 0);
    assert_eq!(s(&idx, "%%%%%%Z").total, 0);
    assert!(t0.elapsed().as_secs_f64() < 2.0);
}

#[test]
fn search_limit() {
    let rows: Vec<Row4> = (0..50).map(|i| row(&format!("품{i:04}"), "업", &format!("Z:\\r\\품{i:04}(업)"), "Z:\\r")).collect();
    let idx = Index::new(rows, Map::new(), None);
    let r = search(Some(&idx), "품", "", 10);
    assert_eq!((r.hits.len(), r.total, r.truncated()), (10, 50, true));
    assert_eq!(search(Some(&idx), "품", "", 0).limit, 1);
    // 원본 `limit="x"` → 기본 상한: 숫자가 아닌 값은 `clamp_view` 가 기본값으로 돌린다
    assert_eq!(clamp_view(Some(&json!("x"))), DEFAULT_MAX_VIEW);
    assert_eq!(clamp_view(Some(&json!("99999"))), MAX_VIEW_LIMIT);
}

#[test]
fn search_speed_6000() {
    let rows: Vec<Row4> = (0..6000)
        .map(|i| {
            let name = if i % 7 == 0 { format!("제품{i:05} 브라켓") } else { format!("부품{i:05}") };
            row(&name, &format!("업체{}", i % 90), &format!("X:\\r\\분류{}\\부품{i:05}(업체)", i % 30), "X:\\r")
        })
        .collect();
    let idx = Index::new(rows, Map::new(), None);
    let best = (0..5).map(|_| s(&idx, "ㅂㄹㅋ 제품").elapsed_ms).fold(f64::MAX, f64::min);
    assert!(best < 50.0, "{best} ms"); // 목표는 수 ms — 느린 PC 여유를 두고 확인
}

// ── 색인 파일 ─────────────────────────────────────────────────────────────

fn rules_default() -> Rules {
    rules_from_value(&json!({}))
}

fn mk_index(rows: Vec<Row4>, roots: &[&str], created: &str) -> Index {
    let roots: Vec<String> = strs(roots);
    make_index(rows, &roots, &rules_default(), None, vec![], 1.234, json!({}), "scan", Some(created.to_string()), None)
}

#[test]
fn save_load_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("data/drawing_search/index.json");
    let mut rows = rows7();
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    let idx = make_index(rows.clone(), &strs(&[R1, R2]), &rules_default(), None, vec![json!({"root": R1, "ok": true})], 1.234, json!({}), "scan", Some("2026-09-27 10:00:00".into()), None);
    let out = save_index(&idx, Some(&p)).unwrap();
    assert_eq!(out, p);
    let raw: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(raw["schema"], 2);
    assert_eq!(raw["row_count"], 7);
    assert_eq!(raw["rows"][0].as_array().unwrap().len(), 4);
    assert_eq!(raw["rules_stamp"].as_str().unwrap().chars().count(), 12);
    let (back, note) = load_current(Some(&p), Some(&tmp.path().join("없음.json")));
    let back = back.unwrap();
    assert_eq!(note, "");
    assert_eq!(back.rows, idx.rows);
    assert_eq!(back.source(), "scan");
    assert_eq!(back.meta["elapsed"].as_f64(), Some(1.23));
    assert_eq!(s(&back, "ㅂㄹㅋ").total, 3);
    let left: Vec<String> = std::fs::read_dir(p.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left, vec!["index.json".to_string()]); // 임시파일 안 남음
}

fn legacy_json(created: &str) -> Value {
    // 옛 도구 캐시 모양(가짜): 행 = [제품명, 드라이브 경로, 서버 경로]
    let srv = |d: &str| match d {
        "X:" => Some("\\\\가짜서버\\도면".to_string()),
        "Y:" => Some("\\\\가짜서버\\공유".to_string()),
        _ => None,
    };
    let mut rows: Vec<Value> = rows7().iter().map(|r| json!([r[0], r[2], to_server_path(&r[2], Some(&srv))])).collect();
    rows.sort_by(|a, b| a[0].as_str().cmp(&b[0].as_str()));
    json!({"schema": 1, "created_at": created, "root": format!("{R1} | {R2}"), "roots": [R1, R2], "rules_stamp": "0123456789ab", "row_count": rows.len(), "rows": rows})
}

#[test]
fn legacy_import() {
    let tmp = tempfile::tempdir().unwrap();
    let lp = tmp.path().join("legacy/drawing_search_list.json");
    let ip = tmp.path().join("data/drawing_search/index.json");
    std::fs::create_dir_all(lp.parent().unwrap()).unwrap();
    std::fs::write(&lp, serde_json::to_string(&legacy_json("2026-09-01 08:00:00")).unwrap()).unwrap();
    let (idx, note) = load_current(Some(&ip), Some(&lp));
    let idx = idx.unwrap();
    assert_eq!(note, "");
    assert_eq!(idx.source(), "legacy");
    assert_eq!(idx.created_at(), "2026-09-01 08:00:00");
    assert_eq!(idx.meta["legacy_check"], json!({"rows": 7, "name_match": 7, "root_match": 7, "server_col": 7, "bad": 0}));
    let mut want = rows7();
    want.sort_by(|a, b| a[0].cmp(&b[0]));
    assert_eq!(idx.rows, want); // 업체·루트까지 되살림
    assert_eq!(s(&idx, "업체:다라").total, 1);
    let st = staleness(&idx, Some(&rules_default()), Some(&strs(&[R1, R2])), dt(2026, 9, 3, 0, 0), 7.0, false);
    assert!(st.stale);
    assert!(st.reasons.contains(&"옛 도구 목록".to_string()));
    assert!(!st.reasons.contains(&"규칙이 바뀜".to_string())); // 옛 해시는 비교하지 않는다
    // 새 색인이 생기면 그것을 먼저 쓴다
    let mut two = rows7();
    two.truncate(2);
    save_index(&mk_index(two, &[R1], "2026-09-27 10:00:00"), Some(&ip)).unwrap();
    let (idx2, _) = load_current(Some(&ip), Some(&lp));
    let idx2 = idx2.unwrap();
    assert_eq!((idx2.source(), idx2.len()), ("scan".to_string(), 2));
}

#[test]
fn legacy_odd_rows() {
    let mut raw = legacy_json("2026-09-01 08:00:00");
    raw["roots"] = json!([]);
    let rows = raw["rows"].as_array_mut().unwrap();
    rows.push(json!([]));
    rows.push(json!(["이름만"]));
    rows.push(json!(["다름", format!("{R1}\\x\\이름(업체)"), ""]));
    rows.push(json!("문자열"));
    let idx = index_from_json(&raw).unwrap();
    let chk = &idx.meta["legacy_check"];
    assert_eq!(chk["bad"], 3);
    assert_eq!(chk["rows"], 8);
    assert_eq!(chk["root_match"], 8); // roots 가 없으면 root 글자에서
    let odd = idx.rows.iter().find(|r| r[0] == "다름").unwrap();
    assert_eq!(odd[1], ""); // 제품명이 달라 업체를 비움
}

#[test]
fn broken_files() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("data/drawing_search/index.json");
    let none = tmp.path().join("없음.json");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "{깨짐").unwrap();
    let (idx, note) = load_current(Some(&p), Some(&none));
    assert!(idx.is_none());
    assert!(note.contains("색인 파일을 읽지 못했습니다"), "{note}");
    std::fs::write(&p, r#"{"schema": 9, "rows": []}"#).unwrap();
    assert!(load_index(&p).is_err());
    std::fs::remove_file(&p).unwrap();
    let (idx, note) = load_current(Some(&p), Some(&none));
    assert!(idx.is_none() && note.is_empty());
}

// ── 오래됨 ────────────────────────────────────────────────────────────────

#[test]
fn stale_reasons() {
    let rules = rules_default();
    let ok = |r: &str| json!({"root": r, "ok": true});
    let idx = make_index(rows7(), &strs(&[R1, R2]), &rules, None, vec![ok(R1), ok(R2)], 0.0, json!({}), "scan", Some("2026-09-20 10:00:00".into()), None);
    let now = dt(2026, 9, 22, 10, 0);
    let both = strs(&[R1, R2]);
    let st = staleness(&idx, Some(&rules), Some(&strs(&[&R2.to_lowercase(), R1])), now, 7.0, false);
    assert!(!st.stale && st.reasons.is_empty()); // 순서·대소문자 무시
    assert!((st.age_days.unwrap() - 2.0).abs() < 1e-9);
    let st = staleness(&idx, Some(&rules), Some(&both), dt(2026, 9, 28, 11, 0), 7.0, false);
    assert_eq!(st.reasons, strs(&["8일 지남"]));
    assert!(!staleness(&idx, Some(&rules), Some(&both), dt(2027, 1, 1, 0, 0), 0.0, false).stale); // 0 = 나이는 안 봄
    let st = staleness(&idx, Some(&rules), Some(&strs(&[R1])), now, 7.0, false);
    assert!(st.reasons.contains(&"대상 폴더가 바뀜".to_string()));
    let mut r2 = rules.clone();
    r2.exclude_keywords.push("임시".into());
    assert!(staleness(&idx, Some(&r2), Some(&both), now, 7.0, false).reasons.contains(&"규칙이 바뀜".to_string()));
    let mut r3 = rules.clone();
    r3.exclude_keywords.reverse();
    r3.max_results = 7;
    assert_eq!(rules_stamp(&r3), rules_stamp(&rules)); // 순서·엑셀 선택은 무관
    let mut idx = idx;
    idx.meta["root_results"][1]["ok"] = json!(false);
    assert!(staleness(&idx, Some(&rules), Some(&both), now, 7.0, false).reasons.contains(&"건너뛴 대상 폴더 1개".to_string()));
    idx.meta["created_at"] = json!("");
    assert!(staleness(&idx, Some(&rules), Some(&both), now, 7.0, false).reasons.contains(&"만든 시각 모름".to_string()));
}

#[test]
fn age_text_cases() {
    assert_eq!(age_text(None), "");
    assert_eq!(age_text(Some(0.01)), "방금");
    assert_eq!(age_text(Some(0.5)), "12시간 전");
    assert_eq!(age_text(Some(3.2)), "3일 전");
}

// ── 훑기 ──────────────────────────────────────────────────────────────────

fn make_tree(base: &Path) -> PathBuf {
    let root = base.join("가짜도면");
    for rel in ["제품가(업체1)/3D", "제품나(업체2)", "묶음(2024)/제품다(업체3)", "폐기/제품라(업체4)"] {
        std::fs::create_dir_all(root.join(rel)).unwrap();
    }
    root
}

// 대상 폴더 안은 괄호 없는 폴더도 행(업체 빈 칸, 2026-09-30) — 폐기 아래는 그대로 빠진다.
const TREE_NAMES: [&str; 5] = ["3D", "묶음(2024)", "제품가", "제품나", "제품다"];

fn ok_check(_r: &str) -> (bool, String) {
    (true, String::new())
}

fn p(x: &Path) -> String {
    x.to_string_lossy().into_owned()
}

#[test]
fn scan_saves_and_carries_skipped_root() {
    let tmp = tempfile::tempdir().unwrap();
    let ip = tmp.path().join("user/index.json");
    let good = make_tree(tmp.path());
    let rules = rules_default();
    let res = scan(&[p(&good)], &rules, None, None, None, &ok_check, true, Some(&ip)).unwrap();
    let idx = res.index.unwrap();
    let mut got: Vec<String> = idx.rows.iter().map(|r| r[0].clone()).collect();
    got.sort();
    assert_eq!(got, strs(&TREE_NAMES));
    let blanks: std::collections::BTreeSet<String> = idx.rows.iter().filter(|r| r[0] == "3D" || r[0] == "묶음(2024)").map(|r| r[1].clone()).collect();
    assert_eq!(blanks, set(&[""]));
    let roots: std::collections::BTreeSet<String> = idx.rows.iter().map(|r| r[3].clone()).collect();
    assert_eq!(roots, set(&[&p(&good)]));
    assert!(ip.is_file());
    assert_eq!(load_current(Some(&ip), None).0.unwrap().rows, idx.rows);
    // 둘째 루트를 더해 훑은 뒤, 그 루트가 끊기면 이전 행을 옮겨 둔다
    let other = make_tree(&tmp.path().join("둘째"));
    let res2 = scan(&[p(&good), p(&other)], &rules, Some(&idx), None, None, &ok_check, true, Some(&ip)).unwrap();
    let idx2 = res2.index.unwrap();
    assert_eq!(idx2.len(), 10);
    let gone = p(&tmp.path().join("둘째"));
    let check = |r: &str| if r.contains(&gone) { (false, "응답 없음(3초)".to_string()) } else { (true, String::new()) };
    let res3 = scan(&[p(&good), p(&other)], &rules, Some(&idx2), None, None, &check, true, Some(&ip)).unwrap();
    assert_eq!(res3.carried, 5);
    let idx3 = res3.index.unwrap();
    assert_eq!(idx3.len(), 10);
    let carried: Vec<i64> = idx3.meta["root_results"].as_array().unwrap().iter().map(|m| m["carried"].as_i64().unwrap()).collect();
    assert_eq!(carried, vec![0, 5]);
    let mut sorted = idx3.rows.clone();
    sorted.sort_by(|a, b| a[0].cmp(&b[0]));
    assert_eq!(idx3.rows, sorted);
}

#[test]
fn scan_cancel_and_no_roots() {
    let tmp = tempfile::tempdir().unwrap();
    let ip = tmp.path().join("user/index.json");
    let good = make_tree(tmp.path());
    let stop = std::sync::atomic::AtomicBool::new(true);
    let res = scan(&[p(&good)], &rules_default(), None, Some(&stop), None, &ok_check, true, Some(&ip)).unwrap();
    assert!(res.cancelled);
    assert!(res.index.is_none());
    assert!(!ip.exists());
    let missing = p(&tmp.path().join("없음"));
    let check = |r: &str| if r == missing { (false, "연결 안 됨".to_string()) } else { (true, String::new()) };
    assert!(scan(std::slice::from_ref(&missing), &rules_default(), None, None, None, &check, true, Some(&ip)).is_err());
    assert!(scan(&[], &rules_default(), None, None, None, &ok_check, true, Some(&ip)).is_err());
}

#[test]
fn open_target_cases() {
    let dirs = ["X:\\a\\b", "\\\\srv\\s\\a\\c"];
    let isdir = |p: &str| dirs.contains(&p);
    let resolve = |d: &str| if d == "X:" { Some("\\\\srv\\s".to_string()) } else { None };
    assert_eq!(open_target("X:/a/b", &isdir, Some(&resolve)), Some("X:\\a\\b".to_string()));
    assert_eq!(open_target("X:\\a\\c", &isdir, Some(&resolve)), Some("\\\\srv\\s\\a\\c".to_string()));
    assert_eq!(open_target("X:\\a\\d", &isdir, Some(&resolve)), None);
    assert_eq!(open_target("", &isdir, Some(&resolve)), None);
    assert_eq!(parent_dir("X:\\a\\b"), "X:\\a");
    assert_eq!(parent_dir("X:\\"), "X:\\");
}

// ── 검색 설정 ─────────────────────────────────────────────────────────────

#[test]
fn settings_defaults_and_save() {
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("settings.json");
    let st = load_search_settings(Some(&sp_));
    assert_eq!(st, SearchSettings { max_results_view: 500, stale_days: 7.0, recent_queries: vec![] });
    save_search_settings(&json!({"max_results_view": "99999", "recent_queries": ["a", "", 3]}), Some(&sp_)).unwrap();
    let st = load_search_settings(Some(&sp_));
    assert_eq!(st.max_results_view, MAX_VIEW_LIMIT);
    assert_eq!(st.recent_queries, strs(&["a"]));
    // 규칙 저장이 검색 키를 지우지 않는다
    save_rules(&load_rules(Some(&sp_)), Some(&sp_)).unwrap();
    assert_eq!(load_search_settings(Some(&sp_)).recent_queries, strs(&["a"]));
}

#[test]
fn add_recent_cases() {
    assert_eq!(add_recent(&[], " 브라켓  받침 ", RECENT_MAX), strs(&["브라켓 받침"]));
    assert_eq!(add_recent(&strs(&["a", "B", "c"]), "b", RECENT_MAX), strs(&["b", "a", "c"]));
    let many: Vec<String> = (0..20).map(|i| format!("x{i}")).collect();
    assert_eq!(add_recent(&many, "y", RECENT_MAX).len(), RECENT_MAX);
    assert_eq!(add_recent(&strs(&["a"]), "  ", RECENT_MAX), strs(&["a"]));
}

// ════════════════════════════════════════════════════════════════════════
//  원본 tests/test_drawbom_drawing_index.py — 규칙·훑기·여러 루트·엑셀·링크·규칙 설정·사본
// ════════════════════════════════════════════════════════════════════════
use std::sync::atomic::AtomicBool;

const FAKE_UNC: &str = "\\\\FAKESRV\\도면 공유"; // 가짜 서버 주소 — 검사 전용
const FAKE_CLASS: &str = "102. 임시분류"; // 가짜 제외 분류 이름

fn fake_resolve(drive: &str) -> Option<String> {
    if drive.to_uppercase() == "X:" {
        Some(FAKE_UNC.to_string())
    } else {
        None
    }
}

fn rules_x() -> Rules {
    Rules { exclude_classes: vec![FAKE_CLASS.into()], exclude_keywords: vec!["폐기".into()], link_to_server: true, max_results: 1000, target_root: String::new(), target_roots: vec![] }
}

fn mk(base: &Path, parts: &[&str]) {
    let mut p = base.to_path_buf();
    for x in parts {
        p.push(x);
    }
    std::fs::create_dir_all(p).unwrap();
}

/// 규칙 점검용 가짜 트리(원본 selftest 와 같은 모양)
fn make_fixture_tree(base: &Path) -> PathBuf {
    mk(base, &["ProductA(VendorA)"]); // 정상 제품
    mk(base, &["ProductB(Vendor B Co)"]); // 업체명에 공백
    mk(base, &["ProductC(2014.8.21)"]); // 날짜 괄호 — 제품 아님
    mk(base, &["ProductC2(230817)"]); // 숫자 괄호 — 제품 아님
    mk(base, &["ProductD(VendorD)", "3D(2020)"]); // 제품 안 3D(2020) — 안 보임
    mk(base, &["ProductL(VendorL)", "Accessory(VendorAcc)", "DeepPart(VendorDeep)"]);
    mk(base, &["폐기", "ProductE(VendorE)"]); // 폐기 폴더 안 제품
    mk(base, &["ProductF (폐기됨)(VendorF)"]); // …(폐기됨)(업체) 자체 제외
    mk(base, &[FAKE_CLASS, "ProductG(VendorG)"]); // 제외 분류 안 제품
    mk(base, &["100. FakeGroup-Vendors", "ProductH(VendorH)"]); // 포함 분류 안 제품
    mk(base, &["ProductI(VendorI1)"]); // 같은 제품명 둘 (1/2)
    mk(base, &["OtherClass", "ProductI(VendorI2)"]); // 같은 제품명 둘 (2/2)
    mk(base, &["PlainFolderNoParen", "ProductJ(VendorJ)"]); // 괄호 없는 폴더를 지나
    mk(base, &["200.가짜분류(Option)모음", "ProductK(VendorK)"]); // 분류명에 괄호, 뒤에 글자
    base.to_path_buf()
}

fn pairs(rows: &[Row3]) -> std::collections::BTreeSet<(String, String)> {
    rows.iter().map(|r| (r.0.clone(), r.1.clone())).collect()
}

fn pairs4(rows: &[Row4]) -> std::collections::BTreeSet<(String, String)> {
    rows.iter().map(|r| (r[0].clone(), r[1].clone())).collect()
}

fn pset(v: &[(&str, &str)]) -> std::collections::BTreeSet<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn fixture_expect() -> std::collections::BTreeSet<(String, String)> {
    pset(&[
        ("ProductA", "VendorA"),
        ("ProductB", "Vendor B Co"),
        ("ProductD", "VendorD"),
        ("ProductL", "VendorL"),
        ("Accessory", "VendorAcc"),
        ("ProductH", "VendorH"),
        ("ProductI", "VendorI1"),
        ("ProductI", "VendorI2"),
        ("ProductJ", "VendorJ"),
        ("ProductK", "VendorK"),
    ])
}

fn fixture_expect_all() -> std::collections::BTreeSet<(String, String)> {
    let mut s = fixture_expect();
    s.extend(pset(&[
        ("DeepPart", "VendorDeep"), // 괄호 꼴 — 나눈다, 깊이 무관
        ("ProductC(2014.8.21)", ""),
        ("ProductC2(230817)", ""), // 날짜·숫자 괄호 — 이름 그대로
        ("3D(2020)", ""),
        ("OtherClass", ""),
        ("100. FakeGroup-Vendors", ""),
        ("PlainFolderNoParen", ""),
        ("200.가짜분류(Option)모음", ""),
    ]));
    s
}

/// 범위 괄호·한 단계 묶음 규칙 점검용 가짜 트리
fn make_bundle_fixture_tree(base: &Path) -> PathBuf {
    mk(base, &["000.GROUP(~2019)", "XX001(업체)"]); // 범위 괄호 — XX001 이 있어야
    mk(base, &["TST01_X(업체)", "TST01B001(다른업체)"]); // 한 단계 묶음 — 부모·자식 둘 다
    mk(base, &["TST01_X(업체)", "A(업체)", "B(업체)"]); // 한 단계만 — B 는 없어야
    mk(base, &["PROD(업체)", "3D", "부품(업체)"]); // 두 단계 아래 제품
    mk(base, &["PROD(업체)", "3D(2020)"]); // 날짜 괄호 자식
    mk(base, &["PROD(업체)", "참고", "OTHER(업체)"]); // 두 단계 아래 제품
    base.to_path_buf()
}

/// 괄호 없는 표준품 폴더 모양(가짜)
fn make_all_tree(base: &Path) -> PathBuf {
    mk(base, &["ProductA(VendorA)", "Inner(VendorIn)"]); // 보통 규칙 — 그대로
    mk(base, &["표준품", "TSTA", "TSTA01", "TSTA0100"]); // 괄호 없음, 세 단계
    mk(base, &["표준품", "TSTA", "TSTA02"]);
    mk(base, &["표준품", "TSTB"]);
    mk(base, &["표준품", "TSTB", "Bracket(VendorX)", "Sub"]); // 괄호 꼴 — 나눈다, 안도 계속
    mk(base, &["표준품", "TSTB", "폐기", "OldPart"]); // 제외 단어 — 안 들어감
    mk(base, &["표준품", FAKE_CLASS, "Hidden"]); // 제외 분류 — 안 들어감
    mk(base, &["표준품", "3D"]); // 묶음 접두어는 여기선 무관
    base.to_path_buf()
}

fn multi(roots: &[String], rules: &Rules) -> MultiResult {
    build_index_multi(roots, rules, None, None, &ok_check, false, false)
}

#[test]
fn classify_folder_cases() {
    let c = classify_folder;
    assert_eq!(c("ProductA(VendorA)"), Some(("ProductA".into(), "VendorA".into())));
    assert_eq!(c("ProductB(Vendor B Co)").unwrap().1, "Vendor B Co");
    assert!(c("ProductC(2014.8.21)").is_none()); // 날짜 괄호
    assert!(c("ProductC2(230817)").is_none()); // 숫자 괄호
    assert!(c("3D(2020)").is_none());
    assert!(c("Accessory(부속)").is_some());
    assert!(c("200.가짜분류(Option)모음").is_none()); // 괄호 뒤 글자
    assert!(c("PlainFolderNoParen").is_none());
    let f = c("ProductF (폐기됨)(VendorF)").unwrap();
    assert_eq!((f.0.as_str(), f.1.as_str()), ("ProductF (폐기됨)", "VendorF"));
    assert!(c("000.MODULE(~2019)").is_none()); // 범위 표시
    assert!(c("01.가짜 묶음(-AB001~)").is_none());
    assert!(c("X(+A)").is_none());
    assert!(c("TST01_X(가짜업체)").is_some());
}

#[test]
fn is_rangey_cases() {
    assert!(is_rangey("~2019"));
    assert!(is_rangey(" -AB001"));
    assert!(is_rangey("+A"));
    assert!(!is_rangey("Vendor-A"));
}

#[test]
fn scan_root_fixture() {
    let tmp = tempfile::tempdir().unwrap();
    let root = make_fixture_tree(&tmp.path().join("fixture"));
    let r = rules_x();
    let (rows, stats) = scan_root(&p(&root), &r.exclude_classes, &r.exclude_keywords, None, None, 40, None, None, false);
    let names: std::collections::BTreeSet<String> = rows.iter().map(|x| x.0.clone()).collect();
    assert_eq!(pairs(&rows), fixture_expect());
    assert_eq!(rows.len(), 10);
    assert!(names.contains("Accessory")); // 한 단계 묶음 자식
    for gone in ["DeepPart", "3D", "ProductE", "ProductG"] {
        assert!(!names.contains(gone), "{gone}"); // 두 단계는 안 봄 · 제외
    }
    assert_eq!(stats.excl_keyword, 2);
    assert_eq!(stats.excl_class, 1);
    assert_eq!(stats.products, 10);
}

#[test]
fn scan_root_bundle() {
    let tmp = tempfile::tempdir().unwrap();
    let root = make_bundle_fixture_tree(&tmp.path().join("bundle"));
    let r = rules_x();
    let (rows, _) = scan_root(&p(&root), &r.exclude_classes, &r.exclude_keywords, None, None, 40, None, None, false);
    let names: std::collections::BTreeSet<String> = rows.iter().map(|x| x.0.clone()).collect();
    assert!(names.contains("XX001"));
    assert!(!names.contains("000.GROUP"));
    for want in ["TST01_X", "TST01B001", "A", "PROD"] {
        assert!(names.contains(want), "{want}");
    }
    for gone in ["B", "부품", "OTHER"] {
        assert!(!names.contains(gone), "{gone}");
    }
}

#[test]
fn bundle_children_takes_child() {
    // '참고' 같은 이름도 괄호가 업체 꼴이면 자식 행이 된다.
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("b2");
    mk(&root, &["PROD(업체)", "참고(수정본)"]);
    let (rows, _) = scan_root(&p(&root), &[], &strs(&["폐기"]), None, None, 40, None, None, false);
    assert!(rows.iter().any(|x| x.0 == "참고"));
}

#[test]
fn stop_and_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let root = make_fixture_tree(&tmp.path().join("fixture"));
    let stop = AtomicBool::new(true);
    let (rows, _) = scan_root(&p(&root), &[], &[], Some(&stop), None, 40, None, None, false);
    assert!(rows.is_empty());
    let mut calls: Vec<(u64, u64, String)> = Vec::new();
    let mut cb = |a: u64, b: u64, t: &str| calls.push((a, b, t.to_string()));
    scan_root(&p(&root), &[], &[], None, Some(&mut cb), 1, None, None, false);
    assert!(!calls.is_empty());
    assert_eq!(calls.last().unwrap().2, "");
}

#[test]
fn two_roots_and_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let r1 = make_fixture_tree(&tmp.path().join("root1"));
    let r2 = tmp.path().join("root2");
    mk(&r2, &["ProductZ(VendorZ)"]);
    mk(&r2, &["ProductA(VendorA2)"]); // 같은 제품명 — 다른 루트
    let missing = tmp.path().join("없는루트");
    let check = |r: &str| probe_for_test(r);
    let m = build_index_multi(&[p(&r1), p(&missing), p(&r2).replace('\\', "/")], &rules_x(), None, None, &check, false, false);
    assert_eq!(m.rows.len(), 20); // root1 18 + root2 2
    let mut by_root: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> = Default::default();
    for r in &m.rows {
        by_root.entry(r[3].clone()).or_default().insert(r[0].clone());
    }
    let keys: Vec<String> = by_root.keys().cloned().collect();
    let mut want = vec![win_path(&p(&r1)), win_path(&p(&r2))];
    want.sort();
    assert_eq!(keys, want);
    assert_eq!(by_root[&win_path(&p(&r2))], set(&["ProductZ", "ProductA"]));
    let sorted: Vec<String> = { let mut v: Vec<String> = m.rows.iter().map(|x| x[0].clone()).collect(); v.sort(); v };
    assert_eq!(m.rows.iter().map(|x| x[0].clone()).collect::<Vec<_>>(), sorted);
    // 같은 제품명은 루트 순서를 유지한다(안정 정렬).
    let a_roots: Vec<String> = m.rows.iter().filter(|x| x[0] == "ProductA").map(|x| x[3].clone()).collect();
    assert_eq!(a_roots, vec![win_path(&p(&r1)), win_path(&p(&r2))]);
    assert_eq!((m.roots_ok, m.roots_skipped), (2, 1));
    assert_eq!(m.skipped, vec![(win_path(&p(&missing)), "없음".to_string())]);
    let oks: Vec<bool> = m.root_meta.iter().map(|x| x["ok"].as_bool().unwrap()).collect();
    assert_eq!(oks, vec![true, false, true]);
    assert_eq!(m.root_meta[0]["rows"], 18);
    assert_eq!(m.root_text(), format!("{} | {}", win_path(&p(&r1)), win_path(&p(&r2))));
    assert!(!m.cancelled);
}

/// 원본 `check_root` 대신 시험이 쓰는 — 실제 확인(`probe_root`)과 같은 규칙, 기다림 없이
fn probe_for_test(root: &str) -> (bool, String) {
    check_root(root, 3.0)
}

#[test]
fn single_string_and_dedup() {
    let tmp = tempfile::tempdir().unwrap();
    let r1 = make_fixture_tree(&tmp.path().join("root1"));
    let m = multi(&[p(&r1)], &rules_x());
    assert_eq!(m.rows.len(), 18);
    // 같은 루트를 모양만 달리 두 번 → 한 번만 훑는다.
    let m2 = multi(&[p(&r1), format!("{}/", p(&r1).replace('\\', "/"))], &rules_x());
    assert_eq!(m2.root_meta.len(), 1);
    assert_eq!(m2.rows.len(), 18);
}

#[test]
fn nested_roots_dup_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let r1 = make_fixture_tree(&tmp.path().join("root1"));
    let sub = r1.join("OtherClass");
    let m = multi(&[p(&r1), p(&sub)], &rules_x());
    assert_eq!(m.rows.len(), 18);
    assert_eq!(m.dup_paths, 1);
    assert_eq!(m.root_meta[1]["rows"], 0);
}

#[test]
fn file_as_root_and_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("파일.txt");
    std::fs::write(&f, "x").unwrap();
    let m = build_index_multi(&[p(&f), String::new()], &rules_x(), None, None, &|r: &str| check_root(r, 3.0), false, false);
    assert!(m.rows.is_empty());
    assert_eq!(m.roots_skipped, 1); // 빈 값은 목록에서 빠진다
    assert_eq!(m.skipped[0].1, "폴더 아님");
}

#[test]
fn check_root_missing_and_ok() {
    // 원본은 `_probe_root` 를 바꿔칠 수 있어 느린 응답으로 시간 제한을 시험했다. 이 판의 `probe_root` 는 감춰져 있어
    // 시간 제한 값(`응답 없음(N초)` 글자)과 보통 확인만 본다.
    assert_eq!(fmt_g(3.0), "3");
    assert_eq!(fmt_g(0.2), "0.2");
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(check_root(&p(tmp.path()), 3.0), (true, String::new()));
    assert_eq!(check_root(&p(&tmp.path().join("없음")), 3.0), (false, "없음".to_string()));
    assert_eq!(check_root("", 3.0), (false, "빈 경로".to_string()));
}

#[test]
fn unreachable_root_skipped_via_check() {
    let tmp = tempfile::tempdir().unwrap();
    let r1 = make_fixture_tree(&tmp.path().join("root1"));
    let check = |root: &str| if root.starts_with("Y:") { (false, "응답 없음(3초)".to_string()) } else { check_root(root, 3.0) };
    let m = build_index_multi(&["Y:\\가짜\\네트워크".to_string(), p(&r1)], &rules_x(), None, None, &check, false, false);
    assert_eq!(m.rows.len(), 18);
    assert_eq!(m.skipped, vec![("Y:\\가짜\\네트워크".to_string(), "응답 없음(3초)".to_string())]);
}

#[test]
fn progress_cumulative_and_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let r1 = make_fixture_tree(&tmp.path().join("root1"));
    let r2 = make_fixture_tree(&tmp.path().join("root2"));
    let mut calls: Vec<(u64, u64, String)> = Vec::new();
    let mut cb = |a: u64, b: u64, t: &str| calls.push((a, b, t.to_string()));
    let m = build_index_multi(&[p(&r1), p(&r2)], &rules_x(), None, Some(&mut cb), &ok_check, false, false);
    let last = calls.last().unwrap();
    assert_eq!((last.0, last.1), (m.stats.scanned, m.stats.products));
    let seq: Vec<u64> = calls.iter().map(|c| c.0).collect();
    let mut s2 = seq.clone();
    s2.sort();
    assert_eq!(seq, s2); // 누적은 줄지 않는다
    assert!(calls.iter().any(|c| c.2.contains("[2/2]")));
    let stop = AtomicBool::new(true);
    let m = build_index_multi(&[p(&r1)], &rules_x(), Some(&stop), None, &ok_check, false, false);
    assert!(m.cancelled);
    assert!(m.rows.is_empty());
}

#[test]
fn default_target_folders_all() {
    // 대상 폴더 안은 괄호 없는 폴더까지 전부(업체 빈 칸, 2026-09-30) — 1.32.0 에도 그대로.
    let tmp = tempfile::tempdir().unwrap();
    let root = make_fixture_tree(&tmp.path().join("fixture"));
    let m = multi(&[p(&root)], &rules_x());
    assert_eq!(pairs4(&m.rows), fixture_expect_all());
    assert_eq!(m.root_meta.len(), 1);
    for gone in ["폐기", "ProductE", "ProductF (폐기됨)", FAKE_CLASS, "ProductG"] {
        assert!(!m.rows.iter().any(|x| x[0] == gone), "{gone}");
    }
    // 옛 키(all_folder_roots)는 무시한다 — 규칙을 JSON 에서 읽어도 같은 결과
    let mut rj = rules_from_value(&json!({"exclude_classes": [FAKE_CLASS], "exclude_keywords": ["폐기"], "all_folder_roots": ["X:\\가짜"]}));
    rj.link_to_server = true;
    let m2 = multi(&[p(&root)], &rj);
    assert_eq!(pairs4(&m2.rows), fixture_expect_all());
}

#[test]
fn build_index_single() {
    let tmp = tempfile::tempdir().unwrap();
    let base = make_all_tree(&tmp.path().join("t"));
    let std_dir = base.join("표준품");
    let m = multi(&[p(&std_dir)], &rules_x());
    let want = pset(&[("TSTA", ""), ("TSTA01", ""), ("TSTA0100", ""), ("TSTA02", ""), ("TSTB", ""), ("Bracket", "VendorX"), ("Sub", ""), ("3D", "")]);
    assert_eq!(pairs4(&m.rows), want);
}

// ── 엑셀 읽기 도우미(검색 통합문서를 열어 보는 시험용) ──────────────────────────────────────

fn xl_part(path: &Path, name: &str) -> String {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn open_xl(path: &Path) -> calamine::Xlsx<std::io::BufReader<std::fs::File>> {
    calamine::open_workbook(path).unwrap()
}

fn export_meta(root: &str) -> export::ExportMeta {
    export::ExportMeta { created_at: "테스트".into(), root: root.into(), ..Default::default() }
}

fn cell_text(r: &calamine::Range<calamine::Data>, row: u32, col: u32) -> String {
    r.get_value((row, col)).map(|v| v.to_string()).unwrap_or_default().trim_matches('\0').to_string()
}

fn cell_f(r: &calamine::Range<String>, row: u32, col: u32) -> String {
    r.get_value((row, col)).cloned().unwrap_or_default()
}

#[test]
fn run_writes_workbook_info_and_list() {
    use calamine::Reader;
    let tmp = tempfile::tempdir().unwrap();
    let r1 = make_fixture_tree(&tmp.path().join("root1"));
    let missing = tmp.path().join("없는루트");
    let out = tmp.path().join("desktop").join(FIXED_XLSX_NAME);
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let ip = tmp.path().join("user/index.json");
    let res = scan(&[p(&r1), p(&missing)], &rules_x(), None, None, None, &|r: &str| check_root(r, 3.0), true, Some(&ip)).unwrap();
    assert_eq!(res.skipped.len(), 1);
    let idx = res.index.unwrap();
    let meta = export::ExportMeta { roots: idx.meta["root_results"].as_array().unwrap().clone(), ..export_meta(&win_path(&p(&r1))) };
    let (backup, _) = export::export_rows(&idx.rows, &meta, Some(1000), true, &out, Some(&fake_resolve), None).unwrap();
    assert!(backup.is_none());
    assert!(out.is_file());
    let mut wb = open_xl(&out);
    let info = wb.worksheet_range("정보").unwrap();
    let mut by: std::collections::BTreeMap<String, String> = Default::default();
    for r in 1..info.height() as u32 {
        by.insert(cell_text(&info, r, 0), cell_text(&info, r, 1));
    }
    assert!(by["루트 1"].contains("훑음 — 18행"), "{:?}", by.get("루트 1"));
    assert!(by["루트 2"].contains("건너뜀 — 없음"), "{:?}", by.get("루트 2"));
    let ls = wb.worksheet_range("목록").unwrap();
    assert_eq!(cell_text(&ls, 0, 5), "루트");
    assert_eq!(cell_text(&ls, 1, 5), win_path(&p(&r1)));
}

// ── 통합문서 ──────────────────────────────────────────────────────────────

#[test]
fn workbook_layout_formulas_links() {
    use calamine::Reader;
    let tmp = tempfile::tempdir().unwrap();
    let root = make_fixture_tree(&tmp.path().join("fixture"));
    let m = multi(&[p(&root)], &rules_x());
    let mut rows: Vec<Row4> = m.rows.clone();
    rows.push(row("#1 - 가짜묶음 건", "DEMO", "X:/03. 가짜(Sample)/100. FakeGroup/#1 - 가짜묶음 건 (DEMO)", ""));
    rows.push(row("P50", "업체", "X:\\03. 가짜(Sample)\\50% 진행\\P50(업체)", ""));
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    let meta = export_meta(&win_path(&p(&root)));
    let (mut wb, stats) = export::build_workbook(&rows, &meta, 40, true, Some(&fake_resolve), None).unwrap();
    let out = tmp.path().join("test_out.xlsx");
    export::save_workbook(&mut wb, &out, None).unwrap();

    // 시트 이름·보임 상태·활성 시트·도구 표식
    let wbx = xl_part(&out, "xl/workbook.xml");
    let names: Vec<&str> = wbx.split("<sheet ").skip(1).map(|s| s.split("name=\"").nth(1).unwrap().split('"').next().unwrap()).collect();
    assert_eq!(names, vec!["검색", "목록", "정보"]);
    let sheets: Vec<&str> = wbx.split("<sheet ").skip(1).collect();
    assert!(!sheets[0].contains("state=\"hidden\""));
    assert!(sheets[1].contains("state=\"hidden\"") && sheets[2].contains("state=\"hidden\""));
    assert!(!wbx.contains("activeTab=\"1\"") && !wbx.contains("activeTab=\"2\""));
    assert!(xl_part(&out, "docProps/core.xml").contains(WB_MARKER));

    // 검색 시트 모양
    let s1 = xl_part(&out, "xl/worksheets/sheet1.xml");
    let sty = xl_part(&out, "xl/styles.xml");
    assert!(s1.contains("<mergeCell ref=\"A1:C1\"/>"));
    for color in ["FF1F3864", "FFFFF2CC", "FF2E5496", "FF0000FF"] {
        assert!(sty.contains(color), "{color}"); // 제목 바탕 · 입력칸 바탕 · 머리글 바탕 · 입력 글자
    }
    assert!(sty.contains("<sz val=\"18\"/>"));
    assert!(s1.contains("topLeftCell=\"A9\"") && s1.contains("state=\"frozen\""), "고정 칸 A9");
    let widths: Vec<(String, f64)> = s1
        .split("<col ")
        .skip(1)
        .map(|c| (c.split("min=\"").nth(1).unwrap().split('"').next().unwrap().to_string(), c.split("width=\"").nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap()))
        .collect();
    for (col, w) in [("1", 36.625), ("2", 11.625), ("3", 116.625)] {
        let got = widths.iter().find(|(c, _)| c == col).unwrap().1;
        assert!((got - w).abs() < 0.3, "열 {col}: {got} ≠ {w}"); // 원본 XML 값 ±0.3(픽셀 반올림)
    }

    let mut x = open_xl(&out);
    let fr = x.worksheet_formula("검색").unwrap();
    let vr = x.worksheet_range("검색").unwrap();
    assert_eq!(cell_text(&vr, 0, 0), "제품명 검색기");
    assert_eq!((0..3).map(|c| cell_text(&vr, 7, c)).collect::<Vec<_>>(), vec!["제품명", "이동", "경로"]);
    assert!(cell_f(&fr, 4, 1).len() > 3); // B5 수식
    let f9: Vec<String> = (0..3).map(|c| cell_f(&fr, 8, c)).collect();
    assert!(f9[0].contains("INDEX("));
    assert!(f9[1].contains("HYPERLINK(") && f9[1].contains("▶ 열기"));
    assert!(f9[2].contains("INDEX("));
    assert!(!cell_f(&fr, 47, 1).is_empty()); // 48행(결과 40번째)까지 수식
    assert!(cell_f(&fr, 48, 1).is_empty()); // 49행에는 없음
    assert!(!cell_text(&vr, 6, 0).contains("갱신"));

    let n = rows.len();
    let last = n + 1;
    // 검색 수식은 원본 방식(보조 열 · MATCH/INDEX) 그대로.
    assert_eq!(cell_f(&fr, 4, 1), format!("IF(AND($B$3=\"\",$B$4=\"\"),0,목록!$E${last})"));
    assert_eq!(cell_f(&fr, 8, 3), format!("IF($B$5>=1,MATCH(1,목록!$E$1:$E${last},0),\"\")"));
    assert_eq!(cell_f(&fr, 9, 1), format!("IF($D10=\"\",\"\",HYPERLINK(INDEX(목록!$C$1:$C${last},$D10),\"▶ 열기\"))"));

    let lv = x.worksheet_range("목록").unwrap();
    let lf = x.worksheet_formula("목록").unwrap();
    assert_eq!((cell_text(&lv, 0, 0), cell_text(&lv, 0, 1)), ("제품명".to_string(), "경로".to_string()));
    assert_eq!(lv.height() - 1, n);
    let s2 = xl_part(&out, "xl/worksheets/sheet2.xml");
    assert!(s2.contains("topLeftCell=\"A2\""));
    assert!(s2.contains("<autoFilter ref=\"A1:B"));
    for (i, r) in rows.iter().enumerate() {
        let i = i as u32 + 1;
        let (a, b, c) = (cell_text(&lv, i, 0), cell_text(&lv, i, 1), cell_text(&lv, i, 2));
        assert_eq!(a, r[0]);
        assert_eq!(b, win_path(&r[2]));
        assert!(!b.contains('/') || b.starts_with('/'), "{b}"); // 윈도 경로는 `/` 가 없다(리눅스 시험 폴더는 `/` 로 시작)
        assert!(c.starts_with("file:///"), "{c}");
        assert_eq!(cell_text(&lv, i, 5), meta.root); // 단일 루트면 meta root
    }
    assert_eq!(cell_f(&lf, 1, 3), "IF(AND(검색!$B$3=\"\",검색!$B$4=\"\"),0,IF(AND(OR(검색!$B$3=\"\",ISNUMBER(SEARCH(검색!$B$3,A2))),OR(검색!$B$4=\"\",ISNUMBER(SEARCH(검색!$B$4,B2)))),1,0))");
    assert_eq!(cell_f(&lf, 1, 4), "E1+D2");
    assert_eq!(lv.get_value((0, 4)).map(|v| v.to_string()), Some("0".to_string()));
    let links: Vec<String> = (1..=n as u32).map(|i| cell_text(&lv, i, 2)).collect();
    assert!(links.iter().any(|l| l.starts_with("file:///\\\\FAKESRV\\도면%20공유\\") && l.contains("%231%20-%20가짜묶음")), "{links:?}");
    assert!(links.iter().any(|l| l.contains("50%25%20진행")));
    // 숨김 열 C·D·E(3~5) — 같은 설정이 이어진 열은 한 `<col min max>` 로 묶여 나온다
    let hidden_cols: Vec<(u32, u32)> = s2
        .split("<col ")
        .skip(1)
        .filter(|c| c.split('>').next().unwrap().contains("hidden=\"1\""))
        .map(|c| (c.split("min=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap(), c.split("max=\"").nth(1).unwrap().split('"').next().unwrap().parse().unwrap()))
        .collect();
    for k in [3u32, 4, 5] {
        assert!(hidden_cols.iter().any(|&(a, b)| a <= k && k <= b), "숨김 열 {k}: {hidden_cols:?}");
    }
    let iv = x.worksheet_range("정보").unwrap();
    let mut info: std::collections::BTreeMap<String, String> = Default::default();
    for r in 1..iv.height() as u32 {
        info.insert(cell_text(&iv, r, 0), cell_text(&iv, r, 1));
    }
    assert_eq!(info["대상 루트"], meta.root);
    assert_eq!(info["행 수"], n.to_string());
    assert_eq!(info["도구 표식"], WB_MARKER);
    assert_eq!(info["링크 — 서버 주소"], "2");
    assert_eq!(stats["server"], 2);
}

#[test]
fn link_to_server_off() {
    let rows = vec![row("P1", "업체", "X:\\가짜\\P1(업체)", "")];
    let (_, stats) = export::build_workbook(&rows, &export_meta("X:\\가짜"), DEFAULT_MAX_RESULTS, false, Some(&fake_resolve), None).unwrap();
    assert_eq!(stats, std::collections::BTreeMap::from([("drive".to_string(), 1u64)]));
}

// ── 링크 ──────────────────────────────────────────────────────────────────

#[test]
fn links() {
    assert_eq!(win_path("X:/03. 가짜(Sample)\\a/b/"), "X:\\03. 가짜(Sample)\\a\\b");
    assert_eq!(win_path(""), "");
    assert_eq!(to_server_path("X:/03. 가짜\\#1 x", Some(&fake_resolve)), format!("{FAKE_UNC}\\03. 가짜\\#1 x"));
    assert_eq!(to_server_path("Y:/a/b", Some(&fake_resolve)), "Y:\\a\\b");
    assert_eq!(to_server_path("X:\\", Some(&fake_resolve)), FAKE_UNC);
    assert_eq!(file_url(&format!("{FAKE_UNC}\\#1 50% 진행"), false), "file:///\\\\FAKESRV\\도면%20공유\\%231%2050%25%20진행");
    let pth = format!("{FAKE_UNC}\\#1 50% 진행 (DEMO)");
    assert_eq!(url_to_path(&file_url(&pth, false)), pth);
    assert_eq!(link_for("X:/a/#b c", Some(&fake_resolve)), ("file:///\\\\FAKESRV\\도면%20공유\\a\\%23b%20c".to_string(), "server".to_string()));
    assert_eq!(link_for("X:/a/b", None), ("file:///X:\\a\\b".to_string(), "drive".to_string()));
}

#[test]
fn long_links() {
    let long_path = format!("X:\\{}", (0..14).map(|i| format!("폴더 이름 {i:02} 긴 설명")).collect::<Vec<_>>().join("\\"));
    let (url, kind) = link_for(&long_path, Some(&fake_resolve));
    assert!(url.chars().count() <= HYPERLINK_MAX);
    assert_ne!(kind, "server");
    assert_eq!(url_to_path(&url).replace(FAKE_UNC, "X:"), long_path);
    let huge = format!("X:\\{}", (0..16).map(|i| format!("아주긴폴더이름_{i:02}_설명설명설명")).collect::<Vec<_>>().join("\\"));
    let (url, kind) = link_for(&huge, Some(&fake_resolve));
    let back = url_to_path(&url).replace(FAKE_UNC, "X:");
    assert_eq!(kind, "parent");
    assert!(url.chars().count() <= HYPERLINK_MAX);
    assert!(huge.starts_with(&format!("{back}\\")));
}

#[test]
fn drive_unc_unmapped() {
    // 존재할 수 없는 드라이브 이름 — 연결 아님(None). 실제 서버 주소는 보지 않는다.
    assert!(drive_unc("?:").is_none());
}

// ── 규칙 설정 ─────────────────────────────────────────────────────────────

#[test]
fn rules_save_load_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("settings_test.json");
    let custom = Rules {
        exclude_classes: strs(&["999. 테스트분류"]),
        exclude_keywords: strs(&["보류", "폐기"]),
        link_to_server: false,
        max_results: 300,
        target_root: "X:\\가짜\\대상".into(),
        target_roots: strs(&["X:\\가짜\\대상", "Y:\\가짜\\둘째"]),
    };
    // 다른 섹션이 먼저 있어도 그대로 남는다
    crate::settings::atomic_write_text(&sp_, "{\"bom_compare\": {\"x\": 1}}\n").unwrap();
    save_rules(&custom, Some(&sp_)).unwrap();
    assert_eq!(load_rules(Some(&sp_)), custom);
    let raw: Value = serde_json::from_slice(&std::fs::read(&sp_).unwrap()).unwrap();
    assert!(raw.get("bom_compare").is_some());
}

#[test]
fn rules_defaults_when_missing() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(load_rules(Some(&tmp.path().join("없음.json"))), Rules::default());
    assert_eq!(Rules::default().exclude_keywords, strs(&["폐기"]));
}

#[test]
fn rules_slash_and_clamp_and_bad_types() {
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("s.json");
    let sec = json!({"drawing_index": {"target_root": "X:/가짜/대상/", "target_roots": ["X:/가짜/a/", 3, "", "x:\\가짜\\A"], "max_results": 999999, "link_to_server": "yes", "exclude_keywords": "폐기"}});
    crate::settings::atomic_write_text(&sp_, &serde_json::to_string(&sec).unwrap()).unwrap();
    let r = load_rules(Some(&sp_));
    assert_eq!(r.target_root, "X:\\가짜\\대상");
    assert_eq!(r.target_roots, strs(&["X:\\가짜\\a"])); // 중복(대소문자)·빈 값·숫자 제거
    assert_eq!(r.max_results, MAX_RESULTS_LIMIT);
    assert!(r.link_to_server); // 참·거짓이 아닌 값은 기본값
    assert_eq!(r.exclude_keywords, strs(&["폐기"])); // 목록이 아니면 기본값
    assert_eq!(clamp_max_results(Some(&json!("x"))), DEFAULT_MAX_RESULTS);
    assert_eq!(clamp_max_results(Some(&json!(0))), 1);
}

#[test]
fn rules_migrated_legacy_keys() {
    // 1단계 migrate 가 옛 JSON 키를 그대로 섹션에 얹은 모양(target_roots 포함).
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("m.json");
    let sec = json!({"drawing_index": {"exclude_classes": ["분류X"], "target_root": "", "target_roots": ["X:\\가짜\\1", "X:\\가짜\\2"], "unknown_future_key": 1}});
    crate::settings::atomic_write_text(&sp_, &serde_json::to_string(&sec).unwrap()).unwrap();
    let r = load_rules(Some(&sp_));
    assert_eq!(r.exclude_classes, strs(&["분류X"]));
    assert_eq!(default_targets(&r), strs(&["X:\\가짜\\1", "X:\\가짜\\2"]));
    save_rules(&r, Some(&sp_)).unwrap();
    let raw: Value = serde_json::from_slice(&std::fs::read(&sp_).unwrap()).unwrap();
    assert_eq!(raw["drawing_index"]["unknown_future_key"], 1);
}

#[test]
fn rules_default_targets() {
    let d = Rules::default();
    assert!(default_targets(&d).is_empty());
    let one = Rules { target_root: "X:/가짜/대상".into(), ..Rules::default() };
    // target_root 는 규칙을 읽을 때 정리된다 — 직접 만든 값은 그대로 보여 준다
    assert_eq!(default_targets(&rules_from_value(&json!({"target_root": "X:/가짜/대상"}))), strs(&["X:\\가짜\\대상"]));
    assert_eq!(default_targets(&rules_from_value(&json!({"target_root": "X:/a", "target_roots": ["X:/b"]}))), strs(&["X:\\b"]));
    assert_eq!(default_targets(&rules_from_value(&json!({"target_root": "X:/a", "target_roots": []}))), strs(&["X:\\a"]));
    let _ = one;
}

#[test]
fn output_path_cases() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(output_path(Some(tmp.path())), tmp.path().join("도면위치검색.xlsx"));
}

// ── 손작업 사본 ───────────────────────────────────────────────────────────

fn hand_made_xlsx(path: &Path) {
    let mut wb = rust_xlsxwriter::Workbook::new();
    wb.add_worksheet().write_string(0, 0, "손작업").unwrap();
    wb.save(path).unwrap();
}

#[test]
fn hand_made_file_backed_up_once() {
    use calamine::Reader;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join(FIXED_XLSX_NAME);
    hand_made_xlsx(&out);
    assert!(!export::is_tool_workbook(&out));
    let rows = vec![row("P1", "업체", "X:\\가짜\\P1(업체)", "")];
    let mk_wb = || export::build_workbook(&rows, &export_meta("X:\\가짜"), DEFAULT_MAX_RESULTS, true, Some(&fake_resolve), None).unwrap().0;
    let now = dt(2026, 9, 22, 10, 15);
    let bk = export::save_workbook(&mut mk_wb(), &out, Some(now)).unwrap().unwrap();
    assert_eq!(bk.file_name().unwrap().to_string_lossy(), "도면위치검색_손작업_20260922_101500.xlsx");
    assert!(bk.is_file());
    let mut w = open_xl(&bk);
    let first = w.sheet_names()[0].clone();
    assert_eq!(cell_text(&w.worksheet_range(&first).unwrap(), 0, 0), "손작업");
    assert!(export::is_tool_workbook(&out));
    let bk2 = export::save_workbook(&mut mk_wb(), &out, Some(now + chrono::Duration::minutes(1))).unwrap();
    assert!(bk2.is_none());
    let n_bk = std::fs::read_dir(tmp.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("도면위치검색_손작업_")).count();
    assert_eq!(n_bk, 1);
    assert!(!std::fs::read_dir(tmp.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
}

#[test]
fn is_tool_workbook_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let pth = tmp.path().join("깨짐.xlsx");
    std::fs::write(&pth, b"not a zip").unwrap();
    assert!(!export::is_tool_workbook(&pth));
    assert!(!export::is_tool_workbook(&tmp.path().join("없음.xlsx")));
}

// ════════════════════════════════════════════════════════════════════════
//  원본 tests/test_drawbom_auto_index.py — 자동 경로색인(매일 09:00·17:00)
//  옮기지 않은 것: `TabAutoTest`(dearpygui 탭에서 가짜 시계로 check_auto 를 부르는 4건) — 화면은 이 판에서 웹이라 tests/web/drawing_index_check.mjs 가
//  자동 색인 응답(mock `auto_check`)·건너뜀·오류 표시를 본다. 칸을 잡는 규칙 자체는 아래에서 같은 값으로 본다.
// ════════════════════════════════════════════════════════════════════════
use super::auto_index as ai;

fn t(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, s).unwrap()
}

#[test]
fn ai_last_slot() {
    assert_eq!(ai::last_slot(t(2026, 9, 30, 8, 59, 59)), t(2026, 9, 29, 17, 0, 0)); // 9시 전 = 어제 17시
    assert_eq!(ai::last_slot(t(2026, 9, 30, 9, 0, 0)), t(2026, 9, 30, 9, 0, 0));
    assert_eq!(ai::last_slot(t(2026, 9, 30, 16, 59, 0)), t(2026, 9, 30, 9, 0, 0));
    assert_eq!(ai::last_slot(t(2026, 9, 30, 17, 0, 0)), t(2026, 9, 30, 17, 0, 0));
    assert_eq!(ai::last_slot(t(2026, 9, 30, 23, 59, 0)), t(2026, 9, 30, 17, 0, 0));
    assert_eq!(ai::last_slot(t(2026, 10, 1, 0, 0, 0)), t(2026, 9, 30, 17, 0, 0)); // 날 넘김
    assert_eq!(ai::last_slot(t(2027, 1, 1, 3, 0, 0)), t(2026, 12, 31, 17, 0, 0)); // 해 넘김
}

#[test]
fn ai_due_missed_slot() {
    let now = t(2026, 9, 30, 10, 0, 0);
    assert_eq!(ai::due(now, "2026-09-30 08:00:00", true, None), Some(t(2026, 9, 30, 9, 0, 0))); // 놓친 칸
    assert_eq!(ai::due(now, "2026-09-30 09:00:00", true, None), None); // 칸 뒤에 만듦
    assert_eq!(ai::due(now, "2026-09-30 09:30:12", true, None), None);
    assert_eq!(ai::due(now, "", true, None), Some(t(2026, 9, 30, 9, 0, 0))); // 시각 모름 = 옛것
    assert_eq!(ai::due(t(2026, 9, 30, 7, 0, 0), "2026-09-29 12:00:00", true, None), Some(t(2026, 9, 29, 17, 0, 0)));
    assert_eq!(ai::due(t(2026, 9, 30, 7, 0, 0), "2026-09-29 18:00:00", true, None), None);
    assert_eq!(ai::due(now, "2026-09-30 08:00:00", false, None), None); // 끔
    assert_eq!(ai::due(now, "2026-09-30 08:00:00", true, Some(t(2026, 9, 30, 9, 0, 0))), None);
}

#[test]
fn ai_claim_once_and_prune() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("drawing_search");
    let (s9, s17) = (t(2026, 9, 30, 9, 0, 0), t(2026, 9, 30, 17, 0, 0));
    assert!(ai::claim(&dir, s9, None));
    assert!(!ai::claim(&dir, s9, None)); // 같은 칸 두 번 안 됨
    assert!(ai::claim_path(&dir, s9).is_file());
    std::fs::write(dir.join("auto_남의파일.claim"), "x").unwrap();
    assert!(ai::claim(&dir, s17, None));
    assert!(!ai::claim_path(&dir, s9).exists()); // 지난 칸 claim 은 치움
    assert!(dir.join("auto_남의파일.claim").exists()); // 모르는 이름은 그대로
}

#[test]
fn ai_scheduler_once_per_slot_with_clock_jumps() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("drawing_search");
    let (mut sch, mut other) = (ai::Scheduler::default(), ai::Scheduler::default());
    let old = "2026-09-30 08:00:00";
    assert_eq!(sch.poll(t(2026, 9, 30, 8, 59, 50), "2026-09-29 17:30:00", true, false, &dir), None);
    assert_eq!(sch.poll(t(2026, 9, 30, 9, 0, 20), old, true, true, &dir), None); // 훑는 중 — 건너뜀
    assert_eq!(sch.poll(t(2026, 9, 30, 9, 0, 50), old, true, false, &dir), Some(t(2026, 9, 30, 9, 0, 0)));
    assert_eq!(sch.poll(t(2026, 9, 30, 9, 1, 20), old, true, false, &dir), None); // 같은 칸 두 번 X
    assert_eq!(other.poll(t(2026, 9, 30, 9, 1, 0), old, true, false, &dir), None); // 다른 쪽 X
    assert_eq!(other.done_slot, Some(t(2026, 9, 30, 9, 0, 0)));
    // 시계를 뒤로(08:30) 돌렸다 다시 9시가 와도 같은 칸 — claim 이 있어 안 함
    let mut fresh = ai::Scheduler::default();
    assert_eq!(fresh.poll(t(2026, 9, 30, 9, 0, 30), old, true, false, &dir), None);
    // 절전에서 깨어 18시 — 17시 칸 한 번
    assert_eq!(sch.poll(t(2026, 9, 30, 18, 5, 0), old, true, false, &dir), Some(t(2026, 9, 30, 17, 0, 0)));
    assert_eq!(sch.poll(t(2026, 9, 30, 18, 5, 30), old, true, false, &dir), None);
}

#[test]
fn ai_scheduler_disabled_does_not_claim() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("drawing_search");
    let mut sch = ai::Scheduler::default();
    assert_eq!(sch.poll(t(2026, 9, 30, 10, 0, 0), "", false, false, &dir), None);
    assert!(!ai::claim_path(&dir, t(2026, 9, 30, 9, 0, 0)).exists());
    assert_eq!(sch.poll(t(2026, 9, 30, 10, 0, 0), "", true, false, &dir), Some(t(2026, 9, 30, 9, 0, 0)));
}

#[test]
fn ai_two_racers_one_winner() {
    // 원본은 프로세스 넷을 띄웠다. 같은 배타 생성(`create_new`)은 스레드로도 한 명만 이긴다(프로세스 사이는 운영체제가 같은 규칙으로 보장).
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::sync::Arc::new(tmp.path().join("drawing_search"));
    let go = std::sync::Arc::new(std::sync::Barrier::new(8));
    let hs: Vec<_> = (0..8)
        .map(|_| {
            let (dir, go) = (dir.clone(), go.clone());
            std::thread::spawn(move || {
                go.wait();
                ai::Scheduler::default().poll(t(2026, 9, 30, 9, 0, 5), "2026-09-30 08:00:00", true, false, &dir).is_some()
            })
        })
        .collect();
    let wins = hs.into_iter().map(|h| h.join().unwrap()).filter(|w| *w).count();
    assert_eq!(wins, 1);
}

#[test]
fn ai_setting_default_on_and_toggle() {
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("settings.json");
    assert!(ai::load_enabled(Some(&sp_))); // 기본 켬
    assert!(ai::enabled_from(&json!({"auto_index": "아무거나"}))); // 잘못된 값 = 기본
    ai::save_enabled(false, Some(&sp_)).unwrap();
    assert!(!ai::load_enabled(Some(&sp_)));
    assert_eq!(load_rules(Some(&sp_)).exclude_keywords, strs(&["폐기"])); // 같은 섹션 다른 값 그대로
    ai::save_enabled(true, Some(&sp_)).unwrap();
    assert!(ai::load_enabled(Some(&sp_)));
}

// ════════════════════════════════════════════════════════════════════════
//  원본 tests/test_drawbom_v1380_preview.py · v1310_search_panel.py 의 PreviewTest — 상세 창 켬/끔 설정, DWG 저장 썸네일 읽기
//  옮기지 않은 것: PanelToggleTest 의 화면 줄(체크 위치·서랍 열림·`_start_preview` 호출 — dearpygui 위젯 시험 → tests/web/drawing_index_check.mjs 의
//  '상세 패널 체크' 검사가 봄), BackgroundOpenTest 넷(`os.startfile` 을 작업 스레드로 — 이 판은 Tauri `shell_open` 이 맡아 같은 동작이 없다.
//  COM 초기화 값 시험도 해당 없음).
//  PNG 썸네일은 원본이 PIL 로 풀어 RGBA 를 견줬지만 이 판은 풀지 않고 원본 PNG 바이트를 그대로 돌려준다(dwg_preview.rs 머리말) — 크기·바이트 동일을 본다.
// ════════════════════════════════════════════════════════════════════════
use super::dwg_preview as dp;

#[test]
fn panel_flag_default_and_remembered() {
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("settings.json");
    assert_eq!(PANEL_KEY, "detail_panel");
    assert!(load_flag(PANEL_KEY, true, Some(&sp_))); // 기본 켬
    save_flag(PANEL_KEY, false, Some(&sp_)).unwrap();
    assert!(!load_flag(PANEL_KEY, true, Some(&sp_))); // 다시 열어도 끈 채
    save_flag(PANEL_KEY, true, Some(&sp_)).unwrap();
    assert!(load_flag(PANEL_KEY, true, Some(&sp_)));
}

#[test]
fn panel_flag_non_bool_uses_default() {
    let tmp = tempfile::tempdir().unwrap();
    let sp_ = tmp.path().join("settings.json");
    crate::settings::atomic_write_text(&sp_, "{\"drawing_index\": {\"detail_panel\": \"끔\"}}\n").unwrap();
    assert!(load_flag(PANEL_KEY, true, Some(&sp_)));
    assert!(!load_dwg_search(Some(&sp_)));
    save_dwg_search(true, Some(&sp_)).unwrap();
    assert!(load_dwg_search(Some(&sp_)));
    assert!(load_flag(PANEL_KEY, true, Some(&sp_)), "다른 키 저장이 상세 창 값을 바꾸지 않는다");
}

const PIXELS: [u8; 16] = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];

fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

fn bmp_bytes(bits: u16, top_down: bool) -> Vec<u8> {
    let mut h = Vec::new();
    h.extend_from_slice(&le32(40));
    h.extend_from_slice(&le32(2));
    h.extend_from_slice(&(if top_down { -2i32 } else { 2i32 }).to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&bits.to_le_bytes());
    h.extend_from_slice(&le32(0));
    h.extend_from_slice(&le32(if bits == 8 { 8 } else { 16 }));
    h.extend_from_slice(&le32(0));
    h.extend_from_slice(&le32(0));
    h.extend_from_slice(&le32(if bits == 8 { 4 } else { 0 }));
    h.extend_from_slice(&le32(0));
    let palette: [u8; 16] = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
    let rows: [Vec<u8>; 2] = if bits == 8 { [vec![0, 1, 0, 0], vec![2, 3, 0, 0]] } else { [vec![0, 0, 255, 0, 255, 0, 0, 0], vec![255, 0, 0, 255, 255, 255, 0, 0]] };
    let mut out = h;
    if bits == 8 {
        out.extend_from_slice(&palette);
    }
    if top_down {
        out.extend_from_slice(&rows[0]);
        out.extend_from_slice(&rows[1]);
    } else {
        out.extend_from_slice(&rows[1]);
        out.extend_from_slice(&rows[0]);
    }
    out
}

fn crc32_t(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut o = (data.len() as u32).to_be_bytes().to_vec();
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    o.extend_from_slice(&body);
    o.extend_from_slice(&crc32_t(&body).to_be_bytes());
    o
}

/// 2x2 PNG — 압축 없는(stored) zlib. 필터 종류만 바꿔 쓴다(원본 `png(filter_type)` 과 같은 필터 계산).
fn png_bytes(filter: u8) -> Vec<u8> {
    fn paeth(a: i32, b: i32, c: i32) -> i32 {
        let p = a + b - c;
        let d = [(p - a).abs(), (p - b).abs(), (p - c).abs()];
        let m = *d.iter().min().unwrap();
        [a, b, c][d.iter().position(|&x| x == m).unwrap()]
    }
    let mut raw = Vec::new();
    let mut prev = [0u8; 8];
    for row in [&PIXELS[..8], &PIXELS[8..]] {
        raw.push(filter);
        for i in 0..8 {
            let a = if i >= 4 { row[i - 4] as i32 } else { 0 };
            let b = prev[i] as i32;
            let c = if i >= 4 { prev[i - 4] as i32 } else { 0 };
            let pred = [0, a, b, (a + b) / 2, paeth(a, b, c)][filter as usize];
            raw.push(((row[i] as i32 - pred) & 255) as u8);
        }
        prev.copy_from_slice(row);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    let mut z = vec![0x78, 0x01, 1];
    z.extend_from_slice(&(raw.len() as u16).to_le_bytes());
    z.extend_from_slice(&(!(raw.len() as u16)).to_le_bytes());
    z.extend_from_slice(&raw);
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&2u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(png_chunk(b"IHDR", &ihdr));
    out.extend(png_chunk(b"IDAT", &z));
    out.extend(png_chunk(b"IEND", &[]));
    out
}

fn dwg_bytes(entries: &[(u8, Vec<u8>)], version: &[u8; 6], address: usize) -> Vec<u8> {
    let mut head = vec![0u8; address];
    head[..6].copy_from_slice(version);
    head[13..17].copy_from_slice(&le32(address as u32));
    let start = address + 21 + 9 * entries.len();
    let (mut desc, mut payload) = (Vec::new(), Vec::new());
    for (kind, data) in entries {
        desc.push(*kind);
        desc.extend_from_slice(&le32((start + payload.len()) as u32));
        desc.extend_from_slice(&le32(data.len() as u32));
        payload.extend_from_slice(data);
    }
    let total = 1 + desc.len() + payload.len();
    let mut out = head;
    out.extend_from_slice(&dp::SENTINEL);
    out.extend_from_slice(&le32(total as u32));
    out.push(entries.len() as u8);
    out.extend(desc);
    out.extend(payload);
    out.extend_from_slice(&dp::end_sentinel());
    out
}

fn read_dwg(path: &Path, data: &[u8]) -> Option<dp::Preview> {
    std::fs::write(path, data).unwrap();
    dp::read_preview(path)
}

fn rgba_of(p: &dp::Preview) -> &[u8] {
    match &p.pixels {
        dp::Pixels::Rgba(v) => v,
        dp::Pixels::Png(_) => panic!("PNG 그대로"),
    }
}

#[test]
fn preview_bmp_8_and_24_both_orientations_and_versions() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    for bits in [8u16, 24] {
        for top_down in [false, true] {
            for v in dp::VERSIONS {
                let img = read_dwg(&path, &dwg_bytes(&[(1, vec![0; 80]), (2, bmp_bytes(bits, top_down))], v, 128)).unwrap_or_else(|| panic!("bits={bits} td={top_down} v={v:?}"));
                assert_eq!((img.width, img.height), (2, 2));
                assert_eq!(rgba_of(&img), &PIXELS[..]);
            }
        }
    }
}

#[test]
fn preview_png_all_filters_returned_as_is() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    for f in 0..5u8 {
        let png = png_bytes(f);
        let img = read_dwg(&path, &dwg_bytes(&[(6, png.clone())], b"AC1032", 128)).unwrap();
        assert_eq!((img.width, img.height), (2, 2));
        assert_eq!(img.pixels, dp::Pixels::Png(png.clone()), "필터 {f}");
        assert_eq!(img.to_png(), png); // 화면으로 넘길 때도 그대로
    }
}

#[test]
fn preview_missing_old_versions_sentinel_and_no_supported_image() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    assert!(dp::read_preview(&path).is_none());
    assert!(dp::read_preview(tmp.path()).is_none());
    let mut bad_sentinel = dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1032", 128);
    bad_sentinel[128..144].copy_from_slice(&[b'X'; 16]);
    let cases: Vec<Vec<u8>> = vec![
        dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1014", 128),
        dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1012", 128),
        dwg_bytes(&[], b"AC1032", 128),
        dwg_bytes(&[(1, b"header".to_vec())], b"AC1032", 128),
        dwg_bytes(&[(3, b"WMF".to_vec())], b"AC1032", 128),
        dwg_bytes(&[(2, b"bad BMP".to_vec())], b"AC1032", 128),
        dwg_bytes(&[(6, b"bad PNG".to_vec())], b"AC1032", 128),
        dwg_bytes(&[(6, png_bytes(0)[..40].to_vec())], b"AC1032", 128),
        bad_sentinel,
    ];
    for (i, c) in cases.iter().enumerate() {
        assert!(read_dwg(&path, c).is_none(), "사례 {i}");
    }
}

#[test]
fn preview_every_truncated_prefix() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    for (kind, img) in [(2u8, bmp_bytes(24, false)), (6, png_bytes(0))] {
        let data = dwg_bytes(&[(kind, img)], b"AC1032", 128);
        for end in 0..data.len() {
            assert!(read_dwg(&path, &data[..end]).is_none(), "종류 {kind} 길이 {end}");
        }
    }
}

#[test]
fn preview_invalid_bounds_dimensions_palette_and_compression() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    let data = dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1032", 128);
    for (off, val) in [(13usize, 0xFFFF_FFFFu32), (144, dp::MAX_BYTES as u32 + 1), (150, 1), (154, 0xFFFF_FFFF)] {
        let mut b = data.clone();
        b[off..off + 4].copy_from_slice(&le32(val));
        assert!(read_dwg(&path, &b).is_none(), "오프셋 {off}");
    }
    for (off, val) in [(4usize, 0x7FFF_FFFFu32), (8, 0), (16, 1)] {
        let mut bm = bmp_bytes(24, false);
        bm[off..off + 4].copy_from_slice(&le32(val));
        assert!(read_dwg(&path, &dwg_bytes(&[(2, bm)], b"AC1032", 128)).is_none(), "BMP 오프셋 {off}");
    }
    let mut bm = bmp_bytes(8, false);
    let n = bm.len();
    bm[n - 4] = 255; // 팔레트 밖 색 번호
    assert!(read_dwg(&path, &dwg_bytes(&[(2, bm)], b"AC1032", 128)).is_none());
}

#[test]
fn preview_cache_reflects_changes_and_keeps_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    std::fs::write(&path, dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1032", 128)).unwrap();
    let cache = dp::PreviewCache::new(2);
    let first = cache.get(&path).unwrap();
    assert_eq!(cache.get(&path), Some(first.clone())); // 두 번째는 캐시에서
    // 파일이 바뀌면(내용·크기) 다시 읽는다 — 이번엔 PNG 썸네일
    let png = png_bytes(0);
    std::fs::write(&path, dwg_bytes(&[(6, png.clone())], b"AC1032", 128)).unwrap();
    assert_eq!(cache.get(&path).unwrap().pixels, dp::Pixels::Png(png));
    // 썸네일이 없는 파일도 '없음'을 기억한다(Some 으로 바뀌지 않음)
    let none_path = tmp.path().join("없음.dwg");
    std::fs::write(&none_path, dwg_bytes(&[], b"AC1032", 128)).unwrap();
    assert!(cache.get(&none_path).is_none());
    assert!(cache.get(&none_path).is_none());
    assert!(cache.get(&tmp.path().join("파일없음.dwg")).is_none());
}

#[test]
fn preview_big_tail_still_reads() {
    // 원본은 읽은 바이트 수(1024 미만)를 셌다. 이 판은 읽기를 가로챌 수 없어, 뒤에 도면 본문 1MB 가 붙어도 머리·썸네일만으로 읽히는지만 본다.
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("합성.dwg");
    let mut data = dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1032", 128);
    data.extend(vec![b'X'; 1_000_000]);
    assert!(read_dwg(&path, &data).is_some());
}

#[test]
fn preview_rgba_to_png_is_valid_png() {
    // BMP → RGBA → `to_png`: 서명·청크 CRC·stored zlib·Adler·필터 0 줄을 우리가 따로 풀어 원래 화소와 같은지 본다.
    let tmp = tempfile::tempdir().unwrap();
    let img = read_dwg(&tmp.path().join("a.dwg"), &dwg_bytes(&[(2, bmp_bytes(24, false))], b"AC1032", 128)).unwrap();
    let png = img.to_png();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut at = 8;
    let (mut idat, mut kinds) = (Vec::new(), Vec::new());
    while at < png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let body = &png[at + 4..at + 8 + len];
        let crc = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().unwrap());
        assert_eq!(crc, crc32_t(body), "청크 CRC");
        kinds.push(String::from_utf8_lossy(&body[..4]).into_owned());
        if &body[..4] == b"IDAT" {
            idat.extend_from_slice(&body[4..]);
        }
        at += 12 + len;
    }
    assert_eq!(kinds, vec!["IHDR", "IDAT", "IEND"]);
    // stored 블록 풀기
    assert_eq!(&idat[..2], &[0x78, 0x01]);
    let (mut raw, mut p) = (Vec::new(), 2);
    loop {
        let last = idat[p] & 1 == 1;
        let n = u16::from_le_bytes([idat[p + 1], idat[p + 2]]) as usize;
        assert_eq!(u16::from_le_bytes([idat[p + 3], idat[p + 4]]), !(n as u16));
        raw.extend_from_slice(&idat[p + 5..p + 5 + n]);
        p += 5 + n;
        if last {
            break;
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    assert_eq!(u32::from_be_bytes(idat[p..p + 4].try_into().unwrap()), (b << 16) | a, "Adler-32");
    let px: Vec<u8> = raw.chunks(9).flat_map(|r| {
        assert_eq!(r[0], 0); // 필터 없음
        r[1..].to_vec()
    }).collect();
    assert_eq!(px, PIXELS.to_vec());
}

#[test]
fn base64_rfc4648_vectors() {
    for (raw, want) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
        assert_eq!(dp::base64(raw.as_bytes()), want);
    }
    assert_eq!(dp::base64(&[0xFB, 0xFF, 0xBE]), "+/++"); // 표준 글자표(+ /)
}

// ---------------------------------------------------------------------------
// 폴더 열기 — 어떤 (폴더, 고를 이름)으로 여는가(1.44.0, R0722). 원본 tests/test_drawbom_v1440_explorer_tab.py TabOpenTest 의 열 곳 정하는 쪽
// ---------------------------------------------------------------------------
fn rv(folder: &str, select: Option<&str>) -> Reveal {
    Reveal { folder: folder.to_string(), select: select.map(String::from) }
}

// 원본: PlanTest.test_edge_reveal_is_plain_path_with_select · TabOpenTest.test_golden_folder_row_open_and_parent
#[test]
fn reveal_folder_row_open_and_parent() {
    // 폴더 줄 열기 = 그 폴더, 고르기 없음
    assert_eq!(reveal_of(r"Q:\가짜\P\A", false), rv(r"Q:\가짜\P\A", None));
    // [상위 폴더 열기] = 상위 + 그 폴더 고르기
    assert_eq!(reveal_of(r"Q:\가짜\P\A", true), rv(r"Q:\가짜\P", Some("A")));
    // 앞뒤 공백·슬래시·끝 역슬래시는 정리해서 이름을 얻는다
    assert_eq!(reveal_of("  Q:/가짜/P/A\\ ", true), rv(r"Q:\가짜\P", Some("A")));
    // 드라이브 루트는 고를 이름이 없다(빈 이름은 None)
    assert_eq!(reveal_of(r"Q:\", true).select, None);
}

// 원본: TabOpenTest.test_golden_dwg_parent_folder_selects_file
#[test]
fn reveal_dwg_parent_folder_selects_file() {
    let dwg = r"Q:\가짜\분류A\브라켓(업체1)\2D\브라켓_조립도.dwg";
    assert_eq!(reveal_of(dwg, true), rv(r"Q:\가짜\분류A\브라켓(업체1)\2D", Some("브라켓_조립도.dwg")));
}

// 원본: TabOpenTest.test_regression_open_selected_parent_one_per_folder_keeps_select
#[test]
fn open_plan_parent_one_per_folder_keeps_first_select() {
    let rows = [r"Q:\가짜\X\a.dwg", r"q:\가짜\x\b.dwg"];
    assert_eq!(open_plan(&rows, true), vec![rv(r"Q:\가짜\X", Some("a.dwg"))]);
}

// 원본 open_selected 의 `list({key: x for x in reversed(paths)}.values())[::-1]` — 값은 처음 나온 것, 순서는 마지막으로 나온 자리
#[test]
fn open_plan_order_follows_last_occurrence_value_first() {
    let rows = [r"Q:\가짜\A", r"Q:\가짜\B", r"q:/가짜/a"];
    assert_eq!(open_plan(&rows, false), vec![rv(r"Q:\가짜\B", None), rv(r"Q:\가짜\A", None)]);
    assert!(open_plan::<&str>(&[], true).is_empty());
}

// ════════════════════════════════════════════════════════════════════════
//  DrawBOM 1.45.0 `9b0f8c2` 도면 검색 — 여러 품번 붙여넣기·결과 표 머리 정렬(원본 tests/test_drawbom_v1450_search_more.py 의 PureTest·WorkbookFormulaTest)
//  화면 쪽(연속 검색·머리 누름·붙여넣기 대기)은 `tests/web/drawing_index_check.mjs`. 색인·품번은 모두 지어낸 것.
// ════════════════════════════════════════════════════════════════════════
const MROOT: &str = "Q:\\가짜루트";

fn many_index() -> Index {
    let names = [("AB-10", "업체2"), ("AB-2", "업체1"), ("ab-1", "업체3"), ("CD-5", "업체1"), ("CD-50", "업체2"), ("EF-7", "업체3")];
    let rows: Vec<Row4> = names.iter().map(|(n, v)| row(n, v, &format!("{MROOT}\\분류\\{n}({v})"), MROOT)).collect();
    let mut m = Map::new();
    m.insert("created_at".into(), json!("2026-12-01 09:00:00"));
    m.insert("roots".into(), json!([MROOT]));
    Index::new(rows, m, None)
}

// 원본: test_golden_natural_key_numbers_by_size_ignore_case
#[test]
fn natural_key_numbers_by_size_ignore_case() {
    let mut got = vec!["A10", "a2", "A1", "b", "", "A02x"];
    got.sort_by_key(|t| natural_key(t));
    assert_eq!(got, ["", "A1", "a2", "A02x", "A10", "b"]);
    // 아주 긴 숫자도 크기로 견준다(자릿수 먼저) — 정수 범위를 넘어도 깨지지 않는다
    assert!(natural_key("A99999999999999999999999") < natural_key("A100000000000000000000000"));
}

// 원본: test_golden_sort_order_asc_desc_and_groups
#[test]
fn sort_order_asc_desc_and_groups() {
    let vals = ["B2", "a10", "A1", "c"];
    assert_eq!(sort_order(&vals, false, None), [2, 1, 0, 3]);
    assert_eq!(sort_order(&vals, true, None), [3, 0, 1, 2]);
    // 묶음 안에서만 — 묶음 순서(0, 1)는 그대로
    assert_eq!(sort_order(&vals, true, Some(&[1, 0, 1, 0])), [3, 1, 0, 2]);
    assert_eq!(sort_order(&vals, false, Some(&[1, 0, 1, 0])), [1, 3, 2, 0]);
}

// 원본: test_edge_sort_order_keeps_original_order_for_ties
#[test]
fn sort_order_keeps_original_order_for_ties() {
    let vals = ["x", "X", "", "x"]; // 원본의 None 칸은 빈 글자와 같다
    assert_eq!(sort_order(&vals, false, None), [2, 0, 1, 3]);
    assert_eq!(sort_order(&vals, true, None), [0, 1, 3, 2]);
    assert!(sort_order::<&str>(&[], false, None).is_empty());
}

// 원본: test_golden_paste_terms_strip_blank_duplicate
#[test]
fn paste_terms_strip_blank_duplicate() {
    assert_eq!(paste_terms("  AB-1 \r\n\r\nCD-5\r\nAB-1\r\n  ZZ-9 \r\n", BATCH_MAX), (strs(&["AB-1", "CD-5", "ZZ-9"]), 0));
}

// 원본: test_regression_paste_terms_first_column_only — 엑셀 여러 열 복사: 줄마다 첫 칸만 품번, 첫 칸이 빈 줄은 뺌 [사용자 2026-12-04]
#[test]
fn paste_terms_first_column_only() {
    let text = "AB-1\t업체1\t가짜 설명\r\n CD-5 \t업체2\r\n\t업체3\r\nab-1\t다른 열\r\nEF-7\r\n";
    assert_eq!(paste_terms(text, BATCH_MAX), (strs(&["AB-1", "CD-5", "EF-7"]), 0));
}

// 원본: test_edge_paste_terms_limit_counts_unique
#[test]
fn paste_terms_limit_counts_unique() {
    let mut lines: Vec<String> = (0..600).map(|i| format!("가짜{i:03}")).collect();
    lines.extend(std::iter::repeat_n("가짜000".to_string(), 5));
    let (terms, over) = paste_terms(&lines.join("\n"), BATCH_MAX);
    assert_eq!((terms.len(), over), (BATCH_MAX, 100));
    assert_eq!(terms[0], "가짜000");
    assert_eq!(paste_terms("", 3), (vec![], 0));
}

// 원본: test_regression_paste_terms_case_insensitive_duplicates_keep_first
#[test]
fn paste_terms_case_insensitive_duplicates_keep_first() {
    assert_eq!(paste_terms("ab-1\nAB-1\n Ab-1 \nCD-5\ncd-5", BATCH_MAX), (strs(&["ab-1", "CD-5"]), 0));
    let text = (0..3).map(|i| format!("가짜{i:03}")).chain(["X1".into(), "x1".into()]).collect::<Vec<String>>().join("\n");
    assert_eq!(paste_terms(&text, 3), (strs(&["가짜000", "가짜001", "가짜002"]), 1)); // 상한은 겹침을 뺀 수
}

// 원본: test_golden_search_many_rows_per_term_and_missing
#[test]
fn search_many_rows_per_term_and_missing() {
    let idx = many_index();
    let (rows, results) = search_many(Some(&idx), &strs(&["AB-1", "ZZ-9", "CD-5"]), "", 500, None, None).unwrap();
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 0, 1, 2, 2]);
    assert_eq!(rows[2], (1, None, None));
    assert_eq!(results.iter().map(|r| r.total).collect::<Vec<_>>(), [2, 0, 2]);
}

// 원본: test_regression_search_many_uses_same_rule_as_search
#[test]
fn search_many_uses_same_rule_as_search() {
    let idx = many_index();
    for term in ["AB-1", "ab1", "업체1", "cd%0"] {
        let r = search(Some(&idx), term, "분류", 500);
        let (rows, _) = search_many(Some(&idx), &strs(&[term]), "분류", 500, None, None).unwrap();
        assert_eq!(rows.iter().filter_map(|x| x.1).collect::<Vec<_>>(), r.hits, "{term}");
    }
    let (rows, _) = search_many(Some(&idx), &strs(&["AB-1"]), "없는경로", 500, None, None).unwrap(); // 경로 포함어도 같은 규칙
    assert_eq!(rows, [(0, None, None)]);
}

// 원본: test_edge_search_many_cap_and_no_index
#[test]
fn search_many_cap_and_no_index() {
    let (rows, results) = search_many(Some(&many_index()), &strs(&["AB", "CD"]), "", 500, Some(2), None).unwrap();
    assert_eq!(&rows[2..], [(1, None, Some(CAPPED))]); // 찾은 품번은 상한을 넘어도 한 줄
    assert_eq!(rows.len(), 3);
    assert_eq!(results.iter().map(|r| r.hits.len()).sum::<usize>(), 5);
    let (rows, _) = search_many(None, &strs(&["AB"]), "", 500, None, None).unwrap();
    assert_eq!(rows, [(0, None, None)]);
}

// 원본: test_edge_search_many_cap_counts_found_rows_only_missing_kept — 진행 알림도 같이(품번마다 찾기 전에)
#[test]
fn search_many_cap_counts_found_rows_only_missing_kept() {
    let mut seen = vec![];
    let mut step = |n: usize, total: usize| {
        seen.push((n, total));
        true
    };
    let (rows, _) = search_many(Some(&many_index()), &strs(&["AB", "ZZ-9", "CD", "YY-1"]), "", 500, Some(2), Some(&mut step)).unwrap();
    let shape: Vec<(usize, bool, Option<i8>)> = rows.iter().map(|&(g, i, k)| (g, i.is_none(), if i.is_none() { k } else { None })).collect();
    assert_eq!(shape, [(0, false, None), (0, false, None), (1, true, None), (2, true, Some(CAPPED)), (3, true, None)]);
    assert_eq!(seen, [(0, 4), (1, 4), (2, 4), (3, 4)]);
    // 기본 상한 = MAX_VIEW_LIMIT(5000) — 줄 수가 모자라면 품번마다 있는 만큼
    let (rows, _) = search_many(Some(&many_index()), &strs(&["ZZ-9", "AB", "YY-1"]), "", 5, None, None).unwrap();
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 1, 1, 2]);
}

// 새로 더한 것(원본 예외 취소를 값으로) — 진행 콜백이 false 를 주면 멈추고 결과 없음
#[test]
fn search_many_stops_when_step_says_no() {
    let mut calls = 0;
    let mut step = |_n: usize, _t: usize| {
        calls += 1;
        calls < 2
    };
    assert!(search_many(Some(&many_index()), &strs(&["AB", "CD", "EF"]), "", 500, None, Some(&mut step)).is_none());
    assert_eq!(calls, 2);
}

// 원본: test_edge_count_text_marks_terms_cut_by_per_term_limit · test_golden_count_text_many
#[test]
fn count_text_many_lines() {
    let idx = many_index();
    let (rows, results) = search_many(Some(&idx), &strs(&["AB", "EF-7"]), "", 2, None, None).unwrap();
    assert_eq!(ui::count_text_many(Some(&idx), &results, rows.len(), rows.len(), false), "품번 2개 — 찾음 2 · 못 찾음 0 · 여러 개 1 · 잘림 1(품번당 2건까지)");
    let (rows, results) = search_many(Some(&idx), &strs(&["AB-1", "ZZ-9", "EF-7"]), "", 500, None, None).unwrap();
    assert_eq!(ui::count_text_many(Some(&idx), &results, rows.len(), rows.len(), false), "품번 3개 — 찾음 2 · 못 찾음 1 · 여러 개 1");
    assert!(ui::count_text_many(Some(&idx), &results, 2, 4, false).ends_with(". 찾은 줄은 앞 2줄만 표시"));
    assert_eq!(ui::count_text_many(None, &results, 1, 1, false), "색인 없음");
}

// 원본 count_text 는 [.DWG 검색] 이 켜져 있고 색인에 DWG 목록이 없으면 여러 품번이어도 맨 앞에서 안내 글을 돌려준다(검토 6)
#[test]
fn count_text_many_dwg_without_list_says_so() {
    let idx = many_index();                       // DWG 목록이 없는 색인
    let (rows, results) = search_many(Some(&idx), &strs(&["AB-1"]), "", 500, None, None).unwrap();
    assert_eq!(ui::count_text_many(Some(&idx), &results, rows.len(), rows.len(), true), ui::DWG_NO_LIST);
    assert_eq!(ui::count_text_many(None, &results, 1, 1, true), "색인 없음", "색인이 없으면 그 글이 먼저");
}

// 원본: TabTest.test_golden_paste_many_shows_rows_per_term / test_edge_cap_keeps_every_term_row_in_table_and_excel 의 표 줄 만들기
#[test]
fn many_lines_missing_capped_and_found() {
    let idx = many_index();
    let terms = strs(&["AB", "ZZ-9", "CD", "YY-1"]);
    let (rows, results) = search_many(Some(&idx), &terms, "", 500, Some(2), None).unwrap();
    let lines = ui::many_lines(&idx, &terms, &rows, &results);
    assert_eq!(lines.iter().map(|l| l.group).collect::<Vec<_>>(), [0, 0, 1, 2, 3]);
    assert!(lines[0].idx.is_some() && lines[0].kind.is_none());
    assert_eq!((lines[2].status, lines[2].kind, lines[2].idx), (Some(ui::MISSING_STATUS), Some("missing"), None));
    assert_eq!(lines[2].cells, ["ZZ-9", "", ui::MISSING, ""].map(String::from));
    assert_eq!((lines[3].status, lines[3].kind), (Some(ui::CAPPED_STATUS), Some("capped")));
    assert_eq!(lines[3].cells, ["CD", "", ui::CAPPED, ""].map(String::from));
    assert_eq!((lines[4].status, lines[4].kind), (Some(ui::MISSING_STATUS), Some("missing")));
    assert_ne!(ui::MISSING_KEY, ui::CAPPED_KEY); // 못 찾음과 다른 색
    assert_eq!(ui::many_query(3), "[여러 품번 3개]");
    assert_eq!(ui::many_over(507, 500), "붙여 넣은 품번 507개 중 앞 500개만 찾습니다.");
    assert_eq!(ui::many_progress(1, 1000), "품번 검색 중 1/1,000");
}

fn sheet_names(out: &Path) -> Vec<String> {
    let wbx = xl_part(out, "xl/workbook.xml");
    wbx.split("<sheet ").skip(1).map(|s| s.split("name=\"").nth(1).unwrap().split('"').next().unwrap().to_string()).collect()
}

// 원본: test_golden_workbook_found_sheet · test_regression_workbook_without_found_unchanged
#[test]
fn workbook_found_sheet_is_second_and_visible() {
    use calamine::Reader;
    let tmp = tempfile::tempdir().unwrap();
    let idx = many_index();
    let head = strs(&["검색 품번", "제품명", "업체", "경로", "루트"]);
    let found: Vec<Vec<String>> = vec![strs(&["AB-1", "AB-10", "업체2", "Q:\\가짜", "Q:\\가짜"]), strs(&["ZZ-9", "", ui::MISSING, "", ""])];
    let (mut wb, _) = export::build_workbook(&idx.rows, &export_meta(MROOT), 1000, false, None, Some((&head, &found))).unwrap();
    let out = tmp.path().join("found.xlsx");
    export::save_workbook(&mut wb, &out, None).unwrap();
    assert_eq!(sheet_names(&out), ["검색", "품번 검색", "목록", "정보"]);
    let wbx = xl_part(&out, "xl/workbook.xml");
    assert_eq!(wbx.matches("state=\"hidden\"").count(), 2); // 목록·정보만 숨김 — 품번 검색 시트는 보임
    let mut x = open_xl(&out);
    let ws = x.worksheet_range("품번 검색").unwrap();
    assert_eq!((0..5).map(|c| cell_text(&ws, 0, c)).collect::<Vec<_>>(), head);
    assert_eq!((0..3).map(|c| cell_text(&ws, 2, c)).collect::<Vec<_>>(), ["ZZ-9", "", ui::MISSING]);

    let (mut wb, _) = export::build_workbook(&idx.rows, &export_meta(MROOT), 1000, false, None, None).unwrap();
    let out2 = tmp.path().join("plain.xlsx");
    export::save_workbook(&mut wb, &out2, None).unwrap();
    assert_eq!(sheet_names(&out2), ["검색", "목록", "정보"]);
}

// 원본: WorkbookFormulaTest.test_edge_found_sheet_keeps_equals_terms_as_text — '=' 로 시작하는 붙여 넣은 품번은 수식이 아니라 글자
#[test]
fn workbook_found_sheet_keeps_equals_terms_as_text() {
    use calamine::Reader;
    let tmp = tempfile::tempdir().unwrap();
    let head = strs(&["검색 품번", "제품명", "업체", "경로", "루트"]);
    let found: Vec<Vec<String>> = vec![strs(&["=1+1", "", ui::MISSING, "", ""]), strs(&["=HYPERLINK(\"x\")", "", ui::MISSING, "", ""])];
    let (mut wb, _) = export::build_workbook(&many_index().rows, &export_meta(MROOT), 1000, false, None, Some((&head, &found))).unwrap();
    let out = tmp.path().join("eq.xlsx");
    export::save_workbook(&mut wb, &out, None).unwrap();
    let mut x = open_xl(&out);
    let ws = x.worksheet_range("품번 검색").unwrap();
    assert_eq!(cell_text(&ws, 1, 0), "=1+1");
    assert_eq!(cell_text(&ws, 2, 0), "=HYPERLINK(\"x\")");
    let formulas = x.worksheet_formula("품번 검색").unwrap();
    assert!((0..3).all(|r| cell_f(&formulas, r, 0).is_empty()), "수식이 들어갔다");
}

// ════════════════════════════════════════════════════════════════════════
//  최신순·과거본 [사용자 2026-12-29] — 이름이 같으면 최근 수정본이 위, 과거본은 흐리게
// ════════════════════════════════════════════════════════════════════════
fn write_at(p: &Path, secs: u64) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b"x").unwrap();
    crate::testutil::set_mtime(p, std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs));
}

fn dwg_list(idx: &Index, q: &str) -> Vec<(String, i64, Option<&'static str>)> {
    let v = idx.dwg();
    let r = s(v, q);
    r.hits.iter().zip(&r.ranks).zip(&r.old).map(|((&i, &k), &old)| (v.rows[i][0].clone(), v.time(i), ui::hit_status(k, old))).collect()
}

const T: u64 = 1_700_000_000;

#[test]
fn newest_first_same_name_dims_old() {
    let tmp = tempfile::tempdir().unwrap();
    let ip = tmp.path().join("user/index.json");
    let root = tmp.path().join("가짜");
    write_at(&root.join("가(업체1)/판-1.dwg"), T);
    write_at(&root.join("나(업체1)/판-1.DWG"), T + 9000); // 대소문자만 다른 같은 이름
    write_at(&root.join("다(업체1)/판-1.dwg"), T + 5000);
    write_at(&root.join("라(업체1)/판-1.dwg"), T + 8999); // 최신과 2초 안 — 같은 판의 사본
    write_at(&root.join("가(업체1)/판-10.dwg"), T + 7000);
    write_at(&root.join("가(업체1)/새판-1.dwg"), T + 99_000);
    let idx = scan(&[p(&root)], &rules_default(), None, None, None, &ok_check, true, Some(&ip)).unwrap().index.unwrap();
    let t = T as i64;
    let want = vec![
        ("판-1.DWG".to_string(), t + 9000, None),
        ("판-1.dwg".to_string(), t + 8999, None),
        ("판-1.dwg".to_string(), t + 5000, Some("흐림")),
        ("판-1.dwg".to_string(), t, Some("흐림")),
        ("판-10.dwg".to_string(), t + 7000, None),
        ("새판-1.dwg".to_string(), t + 99_000, None), // 앞부분이 맞는 것이 먼저 — 순위는 그대로
    ];
    assert_eq!(dwg_list(&idx, "판-1"), want);
    // 완전 일치여도 과거본이면 흐림
    assert_eq!(dwg_list(&idx, "판-1.dwg")[0].2, Some("완료"));
    assert_eq!(dwg_list(&idx, "판-1.dwg")[3].2, Some("흐림"));
    // 저장했다 읽어도 같다
    let back = load_current(Some(&ip), None).0.unwrap();
    assert!(back.has_times());
    assert_eq!(dwg_list(&back, "판-1"), want);
}

#[test]
fn folder_time_is_newest_dwg_below() {
    let tmp = tempfile::tempdir().unwrap();
    let ip = tmp.path().join("user/index.json");
    let root = tmp.path().join("가짜");
    write_at(&root.join("옛/제품(업체)/도면/a.dwg"), T);
    write_at(&root.join("새/제품(업체)/도면/깊이/a.dwg"), T + 5000);
    write_at(&root.join("옛/제품(다른곳)/a.dwg"), T + 100);
    let idx = scan(&[p(&root)], &rules_default(), None, None, None, &ok_check, true, Some(&ip)).unwrap().index.unwrap();
    let r = s(&idx, "제품:제품");
    let got: Vec<(String, i64, bool)> = r.hits.iter().zip(&r.old).map(|(&i, &o)| (idx.rows[i][1].clone(), idx.time(i) - T as i64, o)).collect();
    assert_eq!(got, vec![("업체".to_string(), 5000, false), ("업체".to_string(), 0, true), ("다른곳".to_string(), 100, false)]);
    // 업체가 없는 하위 폴더는 이름이 같아도 판이 아니다
    let rows = vec![row("도면", "", "X:\\a\\도면", "X:\\"), row("도면", "", "X:\\b\\도면", "X:\\")];
    let idx = Index::new(rows, Map::new(), None).with_times(vec![100, 900], vec![]);
    let r = s(&idx, "도면");
    assert_eq!((r.hits, r.old), (vec![1, 0], vec![false, false]));
}

#[test]
fn old_index_without_times_keeps_name_order() {
    let idx = make_idx();
    assert!(!idx.has_times());
    let r = s(&idx, "브라켓");
    assert!(r.old.iter().all(|o| !o));
    let mut want: Vec<(u8, usize)> = r.ranks.iter().copied().zip(r.hits.iter().copied()).collect();
    want.sort();
    assert_eq!(want.iter().map(|x| x.1).collect::<Vec<_>>(), r.hits);
    // 길이가 맞지 않는 시각은 버린다
    let mut raw = idx.to_json();
    raw["schema"] = json!(2);
    raw["row_times"] = json!([1, 2]);
    assert!(!index_from_json(&raw).unwrap().has_times());
}

#[test]
fn carried_root_keeps_times_and_many_dims_old() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("가"), tmp.path().join("나"));
    write_at(&a.join("x/판-1.dwg"), T);
    write_at(&b.join("y/판-1.dwg"), T + 5000);
    let roots = [p(&a), p(&b)];
    let one = scan(&roots, &rules_default(), None, None, None, &ok_check, false, None).unwrap().index.unwrap();
    let gone = p(&b);
    let check = |r: &str| if r == gone { (false, "없음".to_string()) } else { (true, String::new()) };
    let two = scan(&roots, &rules_default(), Some(&one), None, None, &check, false, None).unwrap().index.unwrap();
    assert_eq!(dwg_list(&two, "판"), dwg_list(&one, "판"));
    assert_eq!(dwg_list(&two, "판").iter().map(|x| x.1 - T as i64).collect::<Vec<_>>(), [5000, 0]);
    let v = two.dwg();
    let terms = strs(&["없는품번", "판-1.dwg", "판"]);
    let (rows, results) = search_many(Some(v), &terms, "", 500, None, None).unwrap();
    let lines = ui::many_lines(v, &terms, &rows, &results);
    assert_eq!(lines.iter().map(|l| l.status).collect::<Vec<_>>(), [Some("오류"), Some("완료"), Some("흐림"), None, Some("흐림")]);
}
