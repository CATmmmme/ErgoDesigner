//! 8.4 성능 목표 판정 시험(P1 G7). 목표 숫자는 docs/design-plan.md 8.4 표, 경계는 "이하 통과".
#[path = "../benches/perf_target/judge.rs"]
mod judge;
use judge::*;

fn sorted(v: &[f64]) -> Vec<f64> {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v
}

#[test]
fn nearest_rank_percentile() {
    // 1..=20 에서 p50 은 10 번째, p95 는 19 번째(올림 순위) — 최댓값이 아니다.
    let v: Vec<f64> = (1..=20).map(f64::from).collect();
    assert_eq!(percentile(&v, 0.50), 10.0);
    assert_eq!(percentile(&v, 0.95), 19.0);
    // 5개면 p95 는 최댓값(그래서 표본 하한이 있다).
    assert_eq!(percentile(&sorted(&[5.0, 1.0, 3.0, 2.0, 4.0]), 0.95), 5.0);
    assert_eq!(percentile(&[7.0], 0.5), 7.0);
}

#[test]
fn targets_match_design_plan_8_4() {
    let p95 = |t: Target| t.p95_max;
    assert_eq!(p95(COLD), 5000.0); // 콜드 ≤ 5 s
    assert_eq!(p95(INCR), 100.0); // 증분 ≤ 100 ms
    assert_eq!(p95(OPEN_DECODE), 1500.0); // 열기 ≤ 1.5 s
    assert_eq!(p95(OPEN_CALC), 5000.0); // 전체 계산 완료 ≤ 5 s
    assert_eq!(p95(CHAIN10), 50.0); // 하류 10영역 ≤ 50 ms
    assert_eq!(p95(CHAIN10_MIXED), 50.0); // 같은 행, 스칼라·단위 혼합 사례(349줄)
    assert_eq!(p95(MEMORY), 150.0); // Rust 엔진 ≤ 150 MB
    assert!(TARGETS.iter().all(|t| t.p50_max.is_none()), "p50 목표가 적힌 행은 화면 항목뿐이다");
}

#[test]
fn boundary_is_inclusive_and_exceed_is_flagged() {
    assert_eq!(judge(&INCR, 10.0, 100.0, 200), Verdict::Pass);
    assert_eq!(judge(&INCR, 10.0, 100.0001, 200), Verdict::Exceed);
    assert_eq!(judge(&COLD, 1.0, 5000.0, 20), Verdict::Pass);
    assert_eq!(judge(&COLD, 6000.0, 6000.0, 20), Verdict::Exceed);
}

#[test]
fn p50_target_is_checked_when_present() {
    let t = Target { p50_max: Some(8.0), p95_max: 16.0, ..INCR };
    assert_eq!(judge(&t, 8.0, 16.0, 100), Verdict::Pass);
    assert_eq!(judge(&t, 8.5, 12.0, 100), Verdict::Exceed);
    assert_eq!(judge(&t, 5.0, 17.0, 100), Verdict::Exceed);
}

#[test]
fn too_few_samples_never_passes() {
    assert_eq!(judge(&INCR, 1.0, 1.0, MIN_SAMPLES - 1), Verdict::TooFewSamples);
    assert_eq!(judge(&INCR, 1.0, 1.0, 0), Verdict::TooFewSamples);
    assert_eq!(judge(&INCR, 1.0, 1.0, MIN_SAMPLES), Verdict::Pass);
}

#[test]
fn every_target_has_unique_id_and_user_items_are_listed() {
    let mut ids: Vec<_> = TARGETS.iter().map(|t| t.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), TARGETS.len());
    assert!(USER_MEASURED.iter().any(|(n, _)| n.contains("PDF")));
    assert!(USER_MEASURED.iter().any(|(n, _)| n.contains("키 입력 → 글자")));
}
