//! 8.4 성능 목표 판정(P1 G7). 측정값(p50·p95·표본 수)을 목표와 견줘 통과/초과를 낸다.
//! 벤치(`benches/perf_target.rs`)와 단위 시험(`tests/perf_judge.rs`)이 `#[path]` 로 같이 쓴다.
//! 판정 규칙(design-plan.md 8.4 머리말): p50 과 p95 를 모두 재고, 한 값만 적은 행은 그 값을 p95 로 본다.
//! 못 맞추면 숫자를 고치지 않고 실측과 함께 보고한다 — 이 코드는 목표를 바꾸는 길이 없다.
#![allow(dead_code)] // 벤치와 시험이 각자 쓰는 부분이 달라 한쪽에서는 안 쓰는 항목이 생긴다.

/// nearest-rank p95 는 n < 20 이면 최댓값과 같아져 p95 라 부를 수 없다.
pub const MIN_SAMPLES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Exceed,
    TooFewSamples,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Pass => "통과",
            Verdict::Exceed => "초과",
            Verdict::TooFewSamples => "표본 부족",
        }
    }
}

/// 목표 한 행. `p50_max` 가 없으면 p95 한 값만 적힌 행이다.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub id: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub p50_max: Option<f64>,
    pub p95_max: f64,
    /// 이 측정이 목표 행 전체인지(`전체`) 일부인지(`엔진 단`, 화면 몫은 사용자 측정).
    pub scope: &'static str,
}

// 목표 숫자 출처: docs/design-plan.md 8.4 표(`[사용자 2026-11-04]`), 메모리 150 MB 는 같은 표 메모리 행의 세부(Rust 엔진 ≤ 150 MB).
// 기준 기기: 이 PC(Ryzen 5 7600) `[사용자 2026-11-07]` (design-plan.md 8.5 아래 P1 정할 값).
pub const OPEN_DECODE: Target = Target {
    id: "open_decode",
    label: "200쪽 파일 열기(읽기·디코드·문서 만들기)",
    unit: "ms",
    p50_max: None,
    p95_max: 1500.0, // 8.4: 200쪽 문서 열기(첫 화면 표시) ≤ 1.5 s
    scope: "엔진 단(첫 화면 그리기는 사용자 측정)",
};
pub const OPEN_CALC: Target = Target {
    id: "open_calc_done",
    label: "200쪽 열기 + 첫 전체 계산 완료",
    unit: "ms",
    p50_max: None,
    p95_max: 5000.0, // 8.4: 전체 계산 완료 ≤ 5 s
    scope: "엔진 단",
};
pub const COLD: Target = Target {
    id: "cold_recompute",
    label: "콜드 전체 재계산(새 엔진, 4,000 영역)",
    unit: "ms",
    p50_max: None,
    p95_max: 5000.0, // 8.4: 콜드 ≤ 5 s
    scope: "전체",
};
pub const INCR: Target = Target {
    id: "incr_edit",
    label: "한 값 수정 뒤 증분(예열 뒤)",
    unit: "ms",
    p50_max: None,
    p95_max: 100.0, // 8.4: 한 값 수정 뒤 증분 ≤ 100 ms
    scope: "전체",
};
pub const INCR_FIRST: Target = Target {
    id: "incr_first_edit",
    label: "열기 직후 첫 편집 증분(새 엔진)",
    unit: "ms",
    p50_max: None,
    p95_max: 100.0, // 8.4 같은 행. 첫 편집에 그래프를 만들면 예열 뒤 값이 이 비용을 숨기므로 따로 잰다.
    scope: "전체",
};
pub const INCR_WORST: Target = Target {
    id: "incr_same_name_4000",
    label: "한 값 수정(순차 동명 4,000 사슬, 하류 최대)",
    unit: "ms",
    p50_max: None,
    p95_max: 100.0, // 8.4 같은 행. recompute_bench.rs same_name_chain 과 같은 문서.
    scope: "전체(최악 하류)",
};
pub const CHAIN10: Target = Target {
    id: "chain10",
    label: "한 값 수정 → 하류 10영역 사슬",
    unit: "ms",
    p50_max: None,
    p95_max: 50.0, // 8.4: 키 입력 → 하류 10영역 결과 표시 ≤ 50 ms (화면 포함이라 이 값은 필요조건)
    scope: "엔진 단(화면 포함 50 ms 는 사용자 측정)",
};
pub const CHAIN10_MIXED: Target = Target {
    id: "chain10_mixed",
    label: "한 값 수정 → 하류 10영역 스칼라·단위 혼합 사슬",
    unit: "ms",
    p50_max: None,
    p95_max: 50.0, // 8.4 같은 행: "측정 사례: 스칼라·단위 식 10영역 사슬" (design-plan.md 349)
    scope: "엔진 단(화면 포함 50 ms 는 사용자 측정)",
};
pub const MEMORY: Target = Target {
    id: "memory_engine",
    label: "열고 계산·편집 뒤 엔진 프로세스 최대 working set",
    unit: "MB",
    p50_max: None,
    p95_max: 150.0, // 8.4 메모리 행 세부: Rust 엔진 ≤ 150 MB
    scope: "엔진 단(프로세스 트리 합 520 MB 는 사용자 측정)",
};

pub const TARGETS: [Target; 9] = [OPEN_DECODE, OPEN_CALC, COLD, INCR, INCR_FIRST, INCR_WORST, CHAIN10, CHAIN10_MIXED, MEMORY];

/// 이 벤치가 재지 않는 항목(화면·WebView2·GPU 가 끼는 것). 사용자가 G8 절차서대로 잰다.
pub const USER_MEASURED: [(&str, &str); 6] = [
    ("키 입력 → 글자 표시", "p50 ≤ 8 ms, p95 ≤ 16 ms"),
    ("키 입력 → 하류 10영역 결과 표시(화면 포함)", "p95 ≤ 50 ms"),
    ("200쪽 문서 열기 첫 화면 표시(화면 포함)", "≤ 1.5 s"),
    ("200쪽 PDF 만들기(숨은 인쇄 화면)", "≤ 20 s"),
    ("메모리 프로세스 트리 합(WebView2·Python 보조 포함)", "≤ 520 MB"),
    ("그래프 프레임·스크롤 fps", "≤ 16 ms · 60 fps"),
];

/// 오름차순 정렬된 값의 nearest-rank 백분위(q 는 0..=1). 빈 입력은 호출자가 거른다.
pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    let idx = ((sorted.len() as f64 * q).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[idx]
}

pub fn judge(t: &Target, p50: f64, p95: f64, n: usize) -> Verdict {
    if n < MIN_SAMPLES {
        return Verdict::TooFewSamples;
    }
    if p95 > t.p95_max || t.p50_max.is_some_and(|max| p50 > max) {
        Verdict::Exceed
    } else {
        Verdict::Pass
    }
}
