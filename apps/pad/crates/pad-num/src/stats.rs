//! 기술 통계·확률 분포·시드 난수·몬테카를로 요약(W2-7).
//!
//! 분산·공분산·표준편차는 이름으로 표본(n-1)/모집단(n)을 가른다: `variance`/`stdev`/`covariance` = 표본,
//! `pvariance`/`pstdev`/`pcovariance` = 모집단(Python statistics 이름 규칙,
//! https://docs.python.org/3/library/statistics.html). 빈 입력·NaN·길이 모자람은 `NumError::Domain`.

use crate::{Cancel, NumError, Result};
use statrs::distribution::{
    Beta, Binomial, ChiSquared, Continuous, ContinuousCDF, Discrete, DiscreteCDF, Exp,
    FisherSnedecor, Gamma, LogNormal, Normal, Poisson, StudentsT, Uniform, Weibull,
};
use statrs::statistics::Distribution;

fn domain<T>(msg: impl Into<String>) -> Result<T> {
    Err(NumError::Domain(msg.into()))
}

/// 길이 `min_len` 이상·NaN 없음을 확인한다.
fn check(x: &[f64], min_len: usize, name: &str) -> Result<()> {
    if x.len() < min_len {
        return domain(format!("{name}: 값이 {min_len}개 이상 필요(받은 {}개)", x.len()));
    }
    if x.iter().any(|v| v.is_nan()) {
        return domain(format!("{name}: NaN 이 들어 있음"));
    }
    Ok(())
}

// ---------------------------------------------------------------- 기술 통계

pub fn mean(x: &[f64]) -> Result<f64> {
    check(x, 1, "mean")?;
    // Welford 1962 식 갱신: 큰 값 합의 자리 잃음을 줄인다.
    Ok(x.iter().enumerate().fold(0.0, |m, (i, v)| m + (v - m) / (i + 1) as f64))
}

/// 제곱 편차 합 Σ(x-평균)² (두 번 훑기, Welford 1962 와 같은 안정성).
fn sum_sq_dev(x: &[f64]) -> Result<f64> {
    let m = mean(x)?;
    Ok(x.iter().map(|v| (v - m) * (v - m)).sum())
}

/// 표본 분산(n-1). 값이 2개 미만이면 오류.
pub fn variance(x: &[f64]) -> Result<f64> {
    check(x, 2, "variance")?;
    Ok(sum_sq_dev(x)? / (x.len() - 1) as f64)
}

/// 모집단 분산(n).
pub fn pvariance(x: &[f64]) -> Result<f64> {
    check(x, 1, "pvariance")?;
    Ok(sum_sq_dev(x)? / x.len() as f64)
}

pub fn stdev(x: &[f64]) -> Result<f64> {
    variance(x).map(f64::sqrt)
}

pub fn pstdev(x: &[f64]) -> Result<f64> {
    pvariance(x).map(f64::sqrt)
}

fn sorted(x: &[f64], name: &str) -> Result<Vec<f64>> {
    check(x, 1, name)?;
    let mut s = x.to_vec();
    s.sort_by(f64::total_cmp);
    Ok(s)
}

/// 짝수 개면 가운데 둘의 평균(PTC Mathcad Prime 위치 추정 median).
pub fn median(x: &[f64]) -> Result<f64> {
    quantile_sorted(&sorted(x, "median")?, 0.5)
}

/// 최빈값. 최다 빈도가 동률이거나 반복 값이 없으면 `Domain` [사용자 2026-11-09].
/// 출처: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_location_estimators.html (조회 2026-11-09).
pub fn mode(x: &[f64]) -> Result<f64> {
    let s = sorted(x, "mode")?;
    let (mut best, mut best_n, mut i) = (s[0], 0, 0);
    let mut tied = false;
    while i < s.len() {
        let j = s[i..].iter().take_while(|&&v| v == s[i]).count();
        if j > best_n {
            (best, best_n) = (s[i], j);
            tied = false;
        } else if j == best_n {
            tied = true;
        }
        i += j;
    }
    if best_n < 2 {
        return domain("mode: 반복되는 값이 없음");
    }
    if tied {
        return domain("mode: 최다 빈도가 같은 값이 여럿임");
    }
    Ok(best)
}

/// 표본 왜도 n/((n-1)(n-2)) Σ((x-평균)/s)³ — Excel SKEW 식(표본 s, n-1),
/// https://support.microsoft.com/en-us/office/skew-function-bdf49d86-b1ef-4804-a046-28eaea69c9fa . 값 3개 이상.
pub fn skewness(x: &[f64]) -> Result<f64> {
    check(x, 3, "skewness")?;
    let (n, m, s) = (x.len() as f64, mean(x)?, stdev(x)?);
    if s == 0.0 {
        return domain("skewness: 표준편차가 0");
    }
    let sum: f64 = x.iter().map(|v| ((v - m) / s).powi(3)).sum();
    Ok(n / ((n - 1.0) * (n - 2.0)) * sum)
}

/// 표본 초과 첨도 n(n+1)/((n-1)(n-2)(n-3)) Σ((x-평균)/s)⁴ − 3(n-1)²/((n-2)(n-3)) — Excel KURT 식,
/// https://support.microsoft.com/en-us/office/kurt-function-bc3a265c-5da4-4dcb-b7fd-c237789095ab . 값 4개 이상.
pub fn kurtosis(x: &[f64]) -> Result<f64> {
    check(x, 4, "kurtosis")?;
    let (n, m, s) = (x.len() as f64, mean(x)?, stdev(x)?);
    if s == 0.0 {
        return domain("kurtosis: 표준편차가 0");
    }
    let sum: f64 = x.iter().map(|v| ((v - m) / s).powi(4)).sum();
    Ok(n * (n + 1.0) / ((n - 1.0) * (n - 2.0) * (n - 3.0)) * sum
        - 3.0 * (n - 1.0).powi(2) / ((n - 2.0) * (n - 3.0)))
}

/// 정렬된 자료의 분위수, 선형 보간 h=(n-1)q — R type 7 = Excel PERCENTILE.INC = numpy 기본
/// (Hyndman & Fan 1996, Am. Stat. 50(4), type 7). Mathcad 도움말에 `quantile` 이 없어 현재 안 유지 — Mathcad 규약은 [`percentile`].
fn quantile_sorted(s: &[f64], q: f64) -> Result<f64> {
    if !(0.0..=1.0).contains(&q) {
        return domain(format!("분위수 q={q} 는 0~1"));
    }
    let h = (s.len() - 1) as f64 * q;
    let lo = h.floor() as usize;
    let hi = (lo + 1).min(s.len() - 1);
    Ok(s[lo] + (h - lo as f64) * (s[hi] - s[lo]))
}

/// 분위수 q ∈ [0,1], 방식 type 7(NumPy·Excel). Mathcad 도움말에 `quantile` 함수는 없다 — Mathcad 규약은 [`percentile`].
pub fn quantile(x: &[f64], q: f64) -> Result<f64> {
    quantile_sorted(&sorted(x, "quantile")?, q)
}

/// Mathcad `percentile(v, p)`, p ∈ [0,1] `[사용자 2026-11-09]`(note-0374). 방식은 Hyndman & Fan type 6, 위치 h=(n+1)p(1부터) 선형 보간.
/// 도움말 글에는 방식이 없고 예제 숫자가 type 6 임을 보인다: X=0..10 → percentile(X,0.90)=9.8, data={79,85,55.2,86,81}
/// → 사분위 67.1·81·85.5 (https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_location_estimators.html, 조회 2026-11-09).
/// p 가 1/(n+1) 보다 작거나 n/(n+1) 보다 크면 도움말에 규칙이 없어 최솟값·최댓값으로 맞춘다.
pub fn percentile(x: &[f64], p: f64) -> Result<f64> {
    let s = sorted(x, "percentile")?;
    if !(0.0..=1.0).contains(&p) {
        return domain(format!("percentile: p={p} 는 0~1"));
    }
    let h = ((s.len() + 1) as f64 * p).clamp(1.0, s.len() as f64) - 1.0;
    let lo = h.floor() as usize;
    let hi = (lo + 1).min(s.len() - 1);
    Ok(s[lo] + (h - lo as f64) * (s[hi] - s[lo]))
}

fn pair_check(x: &[f64], y: &[f64], name: &str) -> Result<()> {
    if x.len() != y.len() {
        return domain(format!("{name}: 길이가 다름({} 대 {})", x.len(), y.len()));
    }
    check(x, 1, name)?;
    check(y, 1, name)
}

fn co_sum(x: &[f64], y: &[f64]) -> Result<f64> {
    let (mx, my) = (mean(x)?, mean(y)?);
    Ok(x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum())
}

/// 표본 공분산(n-1). 2쌍 이상.
pub fn covariance(x: &[f64], y: &[f64]) -> Result<f64> {
    pair_check(x, y, "covariance")?;
    if x.len() < 2 {
        return domain("covariance: 2쌍 이상 필요");
    }
    Ok(co_sum(x, y)? / (x.len() - 1) as f64)
}

/// 모집단 공분산(n).
pub fn pcovariance(x: &[f64], y: &[f64]) -> Result<f64> {
    pair_check(x, y, "pcovariance")?;
    Ok(co_sum(x, y)? / x.len() as f64)
}

/// 피어슨 상관계수. 한쪽 분산이 0 이면 오류.
pub fn corr(x: &[f64], y: &[f64]) -> Result<f64> {
    pair_check(x, y, "corr")?;
    let (sxx, syy) = (sum_sq_dev(x)?, sum_sq_dev(y)?);
    if sxx == 0.0 || syy == 0.0 {
        return domain("corr: 분산이 0인 열");
    }
    Ok(co_sum(x, y)? / (sxx * syy).sqrt())
}

/// 같은 값은 평균 순위(1부터).
fn ranks(x: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..x.len()).collect();
    idx.sort_by(|&a, &b| x[a].total_cmp(&x[b]));
    let mut r = vec![0.0; x.len()];
    let mut i = 0;
    while i < idx.len() {
        let j = idx[i..].iter().take_while(|&&k| x[k] == x[idx[i]]).count();
        let avg = (2 * i + j + 1) as f64 / 2.0;
        idx[i..i + j].iter().for_each(|&k| r[k] = avg);
        i += j;
    }
    r
}

/// 스피어먼 순위 상관 = 평균 순위의 피어슨 상관.
pub fn spearman(x: &[f64], y: &[f64]) -> Result<f64> {
    pair_check(x, y, "spearman")?;
    corr(&ranks(x), &ranks(y))
}

/// 같은 폭 `bins` 칸 히스토그램 → (경계 bins+1개, 개수). 마지막 칸은 최댓값 포함.
/// 모두 같은 값이면 범위를 ±0.5 로 넓힌다.
pub fn histogram(x: &[f64], bins: usize) -> Result<(Vec<f64>, Vec<usize>)> {
    check(x, 1, "histogram")?;
    if bins == 0 {
        return domain("histogram: 칸 수 0");
    }
    let (mut lo, mut hi) = x.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
    if lo == hi {
        (lo, hi) = (lo - 0.5, hi + 0.5);
    }
    let w = (hi - lo) / bins as f64;
    let edges = (0..=bins).map(|i| lo + w * i as f64).collect();
    let mut counts = vec![0; bins];
    for &v in x {
        counts[(((v - lo) / w) as usize).min(bins - 1)] += 1;
    }
    Ok((edges, counts))
}

// ---------------------------------------------------------------- 시드 난수

/// 시드 있는 난수 발생기: xoshiro256++ (Blackman & Vigna 2019, https://prng.di.unimi.it/xoshiro256plusplus.c),
/// 시드는 SplitMix64 로 상태 4칸에 펼친다(같은 출처 권장). 같은 시드 = 같은 수열.
#[derive(Clone, Debug)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut z = seed;
        let mut next = || {
            z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut v = z;
            v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            v ^ (v >> 31)
        };
        Rng { s: [next(), next(), next(), next()] }
    }

    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let result = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// [0,1) 균등.
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// (0,1) 열린 구간 균등(역누적분포 표집용, 0·1 을 내지 않음).
    pub fn uniform_open(&mut self) -> f64 {
        ((self.next_u64() >> 12) as f64 + 0.5) * (1.0 / (1u64 << 52) as f64)
    }

    /// [lo, hi) 균등.
    pub fn range(&mut self, lo: f64, hi: f64) -> Result<f64> {
        if !(lo.is_finite() && hi.is_finite() && lo < hi) {
            return domain(format!("range: lo={lo}, hi={hi}"));
        }
        Ok(lo + (hi - lo) * self.uniform())
    }

    /// lo..=hi 정수 균등(거절 추출, 편향 없음). Mathcad/Blockpad RandBetween 용.
    pub fn int_between(&mut self, lo: i64, hi: i64) -> Result<i64> {
        if lo > hi {
            return domain(format!("int_between: lo={lo} > hi={hi}"));
        }
        let span = (hi as i128 - lo as i128 + 1) as u128;
        if span > u64::MAX as u128 {
            return Ok(self.next_u64() as i64);
        }
        let span = span as u64;
        let zone = u64::MAX - u64::MAX % span;
        loop {
            let v = self.next_u64();
            if v < zone {
                return Ok((lo as i128 + (v % span) as i128) as i64);
            }
        }
    }

    /// Fisher-Yates 섞기(Knuth TAOCP 2권 3.4.2 알고리즘 P).
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.int_between(0, i as i64).expect("0<=i") as usize;
            v.swap(i, j);
        }
    }
}

// ---------------------------------------------------------------- 확률 분포

enum Kind {
    Normal(Normal),
    T(StudentsT),
    ChiSq(ChiSquared),
    F(FisherSnedecor),
    Exp(Exp),
    Weibull(Weibull),
    Gamma(Gamma),
    Beta(Beta),
    LogNormal(LogNormal),
    Uniform(Uniform),
    Binomial(Binomial),
    Poisson(Poisson),
}

/// 한 분포. `Dist::new(이름, 매개변수)`:
///
/// | 이름 | 매개변수 |
/// |---|---|
/// | `norm` | 평균, 표준편차 |
/// | `t` | 자유도 |
/// | `chisq` | 자유도 |
/// | `f` | 분자 자유도, 분모 자유도 |
/// | `exp` | 비율(rate = 1/평균) |
/// | `weibull` | 모양 k, 척도 λ |
/// | `gamma` | 모양 s 하나(척도 1) `[사용자 2026-11-09]`: Mathcad `dgamma(x,s)` 밀도 x^(s-1)·e^(-x)/Γ(s), https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/gamma_distribution.html 조회 2026-11-09 |
/// | `gamma_rate` | 모양, 비율(rate) — 옛 `gamma` 규약(statrs). Mathcad 도움말에 없음 |
/// | `beta` | a, b |
/// | `lnorm` | ln 의 평균 μ, ln 의 표준편차 σ |
/// | `unif` | 최소, 최대 |
/// | `binom` | 시행 수 n, 확률 p |
/// | `pois` | 평균 λ |
///
/// 정의는 statrs 0.19.1(MIT) 구현, 값은 d/p/q/r = [`Dist::pdf`]/[`cdf`](Dist::cdf)/[`quantile`](Dist::quantile)/[`sample`](Dist::sample).
pub struct Dist(Kind);

macro_rules! cont {
    ($self:expr, $d:ident => $e:expr) => {
        match &$self.0 {
            Kind::Normal($d) => $e,
            Kind::T($d) => $e,
            Kind::ChiSq($d) => $e,
            Kind::F($d) => $e,
            Kind::Exp($d) => $e,
            Kind::Weibull($d) => $e,
            Kind::Gamma($d) => $e,
            Kind::Beta($d) => $e,
            Kind::LogNormal($d) => $e,
            Kind::Uniform($d) => $e,
            _ => unreachable!(),
        }
    };
}

macro_rules! any_dist {
    ($self:expr, $d:ident => $e:expr) => {
        match &$self.0 {
            Kind::Binomial($d) => $e,
            Kind::Poisson($d) => $e,
            _ => cont!($self, $d => $e),
        }
    };
}

impl Dist {
    pub fn new(name: &str, p: &[f64]) -> Result<Dist> {
        let need = |n: usize| -> Result<()> {
            if p.len() == n && p.iter().all(|v| v.is_finite()) {
                Ok(())
            } else {
                domain(format!("{name}: 매개변수 {n}개(유한값) 필요, 받은 {p:?}"))
            }
        };
        let bad = |e: &dyn std::fmt::Display| NumError::Domain(format!("{name}: {e}"));
        let count = |v: f64| -> Result<u64> {
            if v >= 0.0 && v.fract() == 0.0 && v < 9.0e15 {
                Ok(v as u64)
            } else {
                domain(format!("{name}: 시행 수는 0 이상 정수(받은 {v})"))
            }
        };
        Ok(Dist(match name {
            "norm" => { need(2)?; Kind::Normal(Normal::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "t" => { need(1)?; Kind::T(StudentsT::new(0.0, 1.0, p[0]).map_err(|e| bad(&e))?) }
            "chisq" => { need(1)?; Kind::ChiSq(ChiSquared::new(p[0]).map_err(|e| bad(&e))?) }
            "f" => { need(2)?; Kind::F(FisherSnedecor::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "exp" => { need(1)?; Kind::Exp(Exp::new(p[0]).map_err(|e| bad(&e))?) }
            "weibull" => { need(2)?; Kind::Weibull(Weibull::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "gamma" => { need(1)?; Kind::Gamma(Gamma::new(p[0], 1.0).map_err(|e| bad(&e))?) }
            "gamma_rate" => { need(2)?; Kind::Gamma(Gamma::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "beta" => { need(2)?; Kind::Beta(Beta::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "lnorm" => { need(2)?; Kind::LogNormal(LogNormal::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "unif" => { need(2)?; Kind::Uniform(Uniform::new(p[0], p[1]).map_err(|e| bad(&e))?) }
            "binom" => { need(2)?; Kind::Binomial(Binomial::new(p[1], count(p[0])?).map_err(|e| bad(&e))?) }
            "pois" => { need(1)?; Kind::Poisson(Poisson::new(p[0]).map_err(|e| bad(&e))?) }
            _ => return domain(format!("모르는 분포 이름 '{name}'")),
        }))
    }

    fn discrete(&self) -> bool {
        matches!(self.0, Kind::Binomial(_) | Kind::Poisson(_))
    }

    /// 밀도(연속) 또는 질량(이산; 정수가 아닌 x 는 0).
    pub fn pdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if self.discrete() {
            if x < 0.0 || x.fract() != 0.0 {
                return 0.0;
            }
            return match &self.0 {
                Kind::Binomial(d) => d.pmf(x as u64),
                Kind::Poisson(d) => d.pmf(x as u64),
                _ => unreachable!(),
            };
        }
        cont!(self, d => d.pdf(x))
    }

    /// 누적확률 P(X ≤ x).
    pub fn cdf(&self, x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if self.discrete() {
            if x < 0.0 {
                return 0.0;
            }
            return match &self.0 {
                Kind::Binomial(d) => d.cdf(x.floor() as u64),
                Kind::Poisson(d) => d.cdf(x.floor() as u64),
                _ => unreachable!(),
            };
        }
        cont!(self, d => d.cdf(x))
    }

    /// 분위수(누적확률의 역). p ∈ [0,1], 밖이면 오류. 이산은 cdf ≥ p 인 가장 작은 정수.
    pub fn quantile(&self, p: f64) -> Result<f64> {
        if !(0.0..=1.0).contains(&p) {
            return domain(format!("quantile: p={p} 는 0~1"));
        }
        Ok(match &self.0 {
            Kind::Binomial(d) => d.inverse_cdf(p) as f64,
            // 포아송은 상한이 없어 p=1 이면 무한대.
            Kind::Poisson(d) => if p == 1.0 { f64::INFINITY } else { d.inverse_cdf(p) as f64 },
            _ => cont!(self, d => d.inverse_cdf(p)),
        })
    }

    pub fn mean(&self) -> Option<f64> {
        any_dist!(self, d => d.mean())
    }

    pub fn variance(&self) -> Option<f64> {
        any_dist!(self, d => d.variance())
    }

    /// 난수 하나: (0,1) 균등 난수에 분위수를 적용(역변환 표집).
    pub fn sample(&self, rng: &mut Rng) -> f64 {
        self.quantile(rng.uniform_open()).expect("u in (0,1)")
    }

    /// 난수 n 개.
    pub fn sample_n(&self, rng: &mut Rng, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.sample(rng)).collect()
    }
}

// ---------------------------------------------------------------- 몬테카를로

/// 몬테카를로 요약. `std_err` = 표본 표준편차/√n, `ci95` = 평균 ± 1.96·std_err(정규 근사).
#[derive(Debug, Clone, PartialEq)]
pub struct McSummary {
    pub n: usize,
    pub mean: f64,
    pub stdev: f64,
    pub std_err: f64,
    pub ci95: (f64, f64),
    pub min: f64,
    pub max: f64,
    pub median: f64,
    pub p05: f64,
    pub p95: f64,
}

/// 표본 모음을 요약한다. 2개 이상.
pub fn mc_summarize(x: &[f64]) -> Result<McSummary> {
    let s = sorted(x, "mc_summarize")?;
    let (n, m, sd) = (s.len(), mean(&s)?, stdev(&s)?);
    let std_err = sd / (n as f64).sqrt();
    Ok(McSummary {
        n,
        mean: m,
        stdev: sd,
        std_err,
        ci95: (m - 1.96 * std_err, m + 1.96 * std_err),
        min: s[0],
        max: s[n - 1],
        median: quantile_sorted(&s, 0.5)?,
        p05: quantile_sorted(&s, 0.05)?,
        p95: quantile_sorted(&s, 0.95)?,
    })
}

/// `n` 번 `f(rng)` 를 불러 모은 값을 요약한다. 한 번마다 취소를 확인하고, `f` 의 오류는 그대로 올린다.
pub fn monte_carlo(
    n: usize,
    rng: &mut Rng,
    cancel: Cancel,
    mut f: impl FnMut(&mut Rng) -> Result<f64>,
) -> Result<McSummary> {
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        cancel.check()?;
        v.push(f(rng)?);
    }
    mc_summarize(&v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    #[test]
    fn python_statistics_docs_example() {
        // 손 계산: 평균 5, 편차제곱합 32 → 모분산 4, 표본분산 32/7.
        let x = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        close(mean(&x).unwrap(), 5.0, 1e-15);
        close(pvariance(&x).unwrap(), 4.0, 1e-15);
        close(pstdev(&x).unwrap(), 2.0, 1e-15);
        close(variance(&x).unwrap(), 32.0 / 7.0, 1e-14);
        close(stdev(&x).unwrap(), (32.0f64 / 7.0).sqrt(), 1e-14);
    }

    #[test]
    fn median_mode_quantile() {
        close(median(&[1.0, 3.0, 2.0]).unwrap(), 2.0, 0.0);
        close(median(&[1.0, 2.0, 3.0, 4.0]).unwrap(), 2.5, 0.0);
        assert_eq!(mode(&[1.0, 2.0, 2.0, 3.0]).unwrap(), 2.0);
        // h=(4-1)*0.25=0.75 → 1+0.75*(2-1)
        close(quantile(&[4.0, 1.0, 3.0, 2.0], 0.25).unwrap(), 1.75, 1e-15);
        close(percentile(&[7.0], 0.3).unwrap(), 7.0, 0.0);
    }

    #[test]
    fn mathcad_help_mode() {
        // 공식 예제: data의 모든 값이 다르면 오류, 같은 자료를 두 번 붙여도 동률이라 오류.
        // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_location_estimators.html
        // 앞선 mean 단계에서 세 번째 값에 1.2를 곱한 뒤의 data다.
        let data = [79.0, 85.0, 46.0 * 1.2, 86.0, 81.0];
        for values in [data.to_vec(), data.repeat(2), vec![7.0], vec![1.0, 1.0, 2.0, 2.0]] {
            assert!(matches!(mode(&values), Err(NumError::Domain(_))), "{values:?}");
        }
        // 손 계산: 1·2가 두 번씩이어도 3이 세 번이면 유일한 최빈값은 3.
        assert_eq!(mode(&[1.0, 2.0, 3.0, 1.0, 3.0, 2.0, 3.0]).unwrap(), 3.0);
        assert_eq!(mode(&[7.0, 7.0]).unwrap(), 7.0);
        assert_eq!(mode(&[-0.0, 0.0, 1.0]).unwrap(), 0.0);
    }

    #[test]
    fn mathcad_help_percentile_examples() {
        // Mathcad 도움말 Example: Location Estimators — X=0..10: percentile(X,0.5)=5(중앙값), percentile(X,0.90)=9.8.
        let xs: Vec<f64> = (0..=10).map(f64::from).collect();
        close(percentile(&xs, 0.5).unwrap(), 5.0, 1e-12);
        close(percentile(&xs, 0.90).unwrap(), 9.8, 1e-12);
        // data={79,85,46,86,81} 의 data[2]=1.2·data[2]=55.2 로 바꾼 뒤 사분위 67.1 · 81 · 85.5
        let d = [79.0, 85.0, 55.2, 86.0, 81.0];
        close(percentile(&d, 0.25).unwrap(), 67.1, 1e-12);
        close(percentile(&d, 0.50).unwrap(), 81.0, 1e-12);
        close(percentile(&d, 0.75).unwrap(), 85.5, 1e-12);
        // 양끝은 최솟값·최댓값으로 맞춘다(도움말에 규칙 없음), 0~1 밖은 오류.
        close(percentile(&d, 0.0).unwrap(), 55.2, 0.0);
        close(percentile(&d, 1.0).unwrap(), 86.0, 0.0);
        assert!(percentile(&d, 1.5).is_err() && percentile(&d, f64::NAN).is_err());
    }

    #[test]
    fn excel_doc_skew_kurt() {
        // Excel 도움말 예제 3,4,5,2,3,4,5,6,4,7: SKEW=0.359543, KURT=-0.151800.
        let x = [3.0, 4.0, 5.0, 2.0, 3.0, 4.0, 5.0, 6.0, 4.0, 7.0];
        close(skewness(&x).unwrap(), 0.359543, 5e-7);
        close(kurtosis(&x).unwrap(), -0.151800, 5e-7);
    }

    #[test]
    fn correlation() {
        let (x, y) = ([1.0, 2.0, 3.0, 4.0, 5.0], [2.0, 4.0, 5.0, 4.0, 5.0]);
        // 손 계산: Sxy=6, Sxx=10, Syy=6.
        close(corr(&x, &y).unwrap(), 6.0 / 60f64.sqrt(), 1e-14);
        close(covariance(&x, &y).unwrap(), 1.5, 1e-14);
        close(pcovariance(&x, &y).unwrap(), 1.2, 1e-14);
        close(spearman(&[1.0, 2.0, 3.0, 4.0, 5.0], &[1.0, 4.0, 9.0, 16.0, 25.0]).unwrap(), 1.0, 1e-14);
        // 동순위: y 순위 [1.5,1.5,3], r = 1.5/√3.
        close(spearman(&[1.0, 2.0, 3.0], &[1.0, 1.0, 2.0]).unwrap(), 1.5 / 3f64.sqrt(), 1e-14);
    }

    #[test]
    fn histogram_counts() {
        let (e, c) = histogram(&[0.0, 1.0, 2.0, 3.0, 4.0], 2).unwrap();
        assert_eq!(e, vec![0.0, 2.0, 4.0]);
        assert_eq!(c, vec![2, 3]); // 4.0 은 마지막 칸
        let (_, c) = histogram(&[3.0, 3.0], 4).unwrap();
        assert_eq!(c.iter().sum::<usize>(), 2);
    }

    #[test]
    fn descriptive_edges() {
        for r in [mean(&[]), variance(&[1.0]), pvariance(&[]), median(&[]), mode(&[]),
                  skewness(&[1.0, 2.0]), kurtosis(&[1.0, 2.0, 3.0]), skewness(&[2.0, 2.0, 2.0]),
                  quantile(&[1.0], 1.5), mean(&[1.0, f64::NAN]), histogram(&[1.0], 0).map(|_| 0.0),
                  corr(&[1.0, 1.0], &[1.0, 2.0]), corr(&[1.0, 2.0], &[1.0]), covariance(&[1.0], &[1.0])] {
            assert!(matches!(r, Err(NumError::Domain(_))), "{r:?}");
        }
        close(pvariance(&[3.0]).unwrap(), 0.0, 0.0);
    }

    #[test]
    fn rng_matches_xoshiro_reference_and_seed() {
        // 참조 구현 http://xoshiro.di.unimi.it/xoshiro256plusplus.c 의 상태 [1,2,3,4] 출력(rand_xoshiro 시험과 같은 값).
        let mut r = Rng { s: [1, 2, 3, 4] };
        let got: Vec<u64> = (0..5).map(|_| r.next_u64()).collect();
        assert_eq!(got, [41943041, 58720359, 3588806011781223, 3591011842654386, 9228616714210784205]);
        let (mut a, mut b, mut c) = (Rng::new(42), Rng::new(42), Rng::new(43));
        let (va, vb, vc): (Vec<_>, Vec<_>, Vec<_>) = (
            (0..8).map(|_| a.next_u64()).collect(),
            (0..8).map(|_| b.next_u64()).collect(),
            (0..8).map(|_| c.next_u64()).collect(),
        );
        assert_eq!(va, vb);
        assert_ne!(va, vc);
    }

    #[test]
    fn rng_ranges_and_shuffle() {
        let mut r = Rng::new(7);
        for _ in 0..1000 {
            let u = r.uniform();
            assert!((0.0..1.0).contains(&u));
            let o = r.uniform_open();
            assert!(o > 0.0 && o < 1.0);
            assert!((3..=5).contains(&r.int_between(3, 5).unwrap()));
            assert!((-2.0..4.0).contains(&r.range(-2.0, 4.0).unwrap()));
        }
        assert_eq!(r.int_between(9, 9).unwrap(), 9);
        assert!(r.int_between(2, 1).is_err() && r.range(1.0, 1.0).is_err());
        let mut v: Vec<u32> = (0..20).collect();
        r.shuffle(&mut v);
        let mut s = v.clone();
        s.sort();
        assert_eq!(s, (0..20).collect::<Vec<_>>());
        assert_ne!(v, s);
    }

    #[test]
    fn continuous_distributions_known_values() {
        // 표준 정규표·t/χ²/F 임계값표(NIST/SEMATECH e-Handbook 1.3.6.7) 값.
        let n = Dist::new("norm", &[0.0, 1.0]).unwrap();
        close(n.cdf(1.96), 0.9750021048517795, 1e-10); // statrs erf 는 이 점에서 1.1e-12 차이(실측)
        close(n.quantile(0.975).unwrap(), 1.959963984540054, 1e-9);
        close(n.pdf(0.0), 1.0 / (2.0 * std::f64::consts::PI).sqrt(), 1e-15);
        close(Dist::new("t", &[10.0]).unwrap().quantile(0.975).unwrap(), 2.228138851986274, 1e-8);
        close(Dist::new("chisq", &[1.0]).unwrap().quantile(0.95).unwrap(), 3.841458820694124, 1e-8);
        close(Dist::new("f", &[5.0, 10.0]).unwrap().quantile(0.95).unwrap(), 3.3258345304, 1e-7);
        // 닫힌 형태: 지수 1-e^-2, 와이블(k=2,λ=1) 1-e^-1, 감마(2,1) 1-2/e, 베타(2,2) 중앙 0.5, 균등.
        close(Dist::new("exp", &[2.0]).unwrap().cdf(1.0), 1.0 - (-2.0f64).exp(), 1e-14);
        close(Dist::new("weibull", &[2.0, 1.0]).unwrap().cdf(1.0), 1.0 - (-1.0f64).exp(), 1e-14);
        close(Dist::new("gamma", &[2.0]).unwrap().cdf(1.0), 1.0 - 2.0 / 1f64.exp(), 1e-12);
        // Mathcad dgamma(x,s) = x^(s-1)e^-x/Γ(s): s=2, x=1 → e^-1. 옛 규약 gamma_rate(모양 2, 비율 2) 는 척도 1/2: pdf(1)=4·e^-2.
        close(Dist::new("gamma", &[2.0]).unwrap().pdf(1.0), (-1.0f64).exp(), 1e-14);
        close(Dist::new("gamma_rate", &[2.0, 2.0]).unwrap().pdf(1.0), 4.0 * (-2.0f64).exp(), 1e-14);
        assert!(Dist::new("gamma", &[2.0, 1.0]).is_err()); // 매개변수 하나만
        close(Dist::new("beta", &[2.0, 2.0]).unwrap().cdf(0.5), 0.5, 1e-12);
        close(Dist::new("lnorm", &[0.0, 1.0]).unwrap().cdf(1.0), 0.5, 1e-14);
        let u = Dist::new("unif", &[2.0, 6.0]).unwrap();
        close(u.cdf(3.0), 0.25, 1e-15);
        close(u.pdf(3.0), 0.25, 1e-15);
        close(u.mean().unwrap(), 4.0, 1e-15);
        close(u.variance().unwrap(), 16.0 / 12.0, 1e-14);
    }

    #[test]
    fn discrete_distributions() {
        let b = Dist::new("binom", &[10.0, 0.5]).unwrap();
        close(b.pdf(5.0), 252.0 / 1024.0, 1e-14);
        close(b.cdf(5.5), 638.0 / 1024.0, 1e-13); // Σ_{k<=5} C(10,k)=638
        assert_eq!(b.pdf(2.5), 0.0);
        assert_eq!(b.cdf(-1.0), 0.0);
        assert_eq!(b.quantile(0.5).unwrap(), 5.0);
        assert_eq!(b.quantile(1.0).unwrap(), 10.0);
        let p = Dist::new("pois", &[3.0]).unwrap();
        close(p.pdf(2.0), 4.5 * (-3.0f64).exp(), 1e-14);
        assert_eq!(p.quantile(1.0).unwrap(), f64::INFINITY);
        close(p.mean().unwrap(), 3.0, 1e-15);
    }

    #[test]
    fn dist_errors() {
        assert!(Dist::new("nope", &[1.0]).is_err());
        assert!(Dist::new("norm", &[0.0]).is_err());
        assert!(Dist::new("norm", &[0.0, -1.0]).is_err());
        assert!(Dist::new("norm", &[0.0, f64::NAN]).is_err());
        assert!(Dist::new("binom", &[2.5, 0.5]).is_err());
        assert!(Dist::new("binom", &[10.0, 1.5]).is_err());
        assert!(Dist::new("chisq", &[0.0]).is_err());
        let n = Dist::new("norm", &[0.0, 1.0]).unwrap();
        assert!(n.quantile(-0.1).is_err() && n.quantile(1.1).is_err());
        assert_eq!(n.quantile(0.0).unwrap(), f64::NEG_INFINITY);
        assert!(n.cdf(f64::NAN).is_nan());
    }

    #[test]
    fn sampling_is_seeded_and_close_to_moments() {
        let n = Dist::new("norm", &[10.0, 2.0]).unwrap();
        let a = n.sample_n(&mut Rng::new(1), 20000);
        assert_eq!(a, n.sample_n(&mut Rng::new(1), 20000));
        // 표준오차 2/√20000≈0.014 → 5σ 폭.
        close(mean(&a).unwrap(), 10.0, 0.07);
        close(stdev(&a).unwrap(), 2.0, 0.07);
        let p = Dist::new("pois", &[4.0]).unwrap().sample_n(&mut Rng::new(2), 20000);
        close(mean(&p).unwrap(), 4.0, 0.1);
    }

    #[test]
    fn monte_carlo_summary() {
        let s = mc_summarize(&[1.0, 2.0, 3.0, 4.0, 5.0]).unwrap();
        assert_eq!((s.n, s.mean, s.median, s.min, s.max), (5, 3.0, 3.0, 1.0, 5.0));
        close(s.stdev, 2.5f64.sqrt(), 1e-14);
        close(s.std_err, 0.5f64.sqrt(), 1e-14);
        close(s.p05, 1.2, 1e-14); // h=4*0.05=0.2
        close(s.ci95.1 - s.ci95.0, 2.0 * 1.96 * s.std_err, 1e-13);
        assert!(mc_summarize(&[1.0]).is_err());
        // U(0,1) 평균 0.5, 표준편차 1/√12.
        let mut rng = Rng::new(5);
        let s = monte_carlo(20000, &mut rng, Cancel::NONE, |r| Ok(r.uniform())).unwrap();
        close(s.mean, 0.5, 0.01);
        close(s.stdev, (1.0f64 / 12.0).sqrt(), 0.01);
        let err = monte_carlo(10, &mut rng, Cancel::NONE, |_| domain("실패")).unwrap_err();
        assert!(matches!(err, NumError::Domain(_)));
    }

    #[test]
    fn monte_carlo_cancel() {
        let flag = AtomicBool::new(false);
        let mut calls = 0;
        let r = monte_carlo(1_000_000, &mut Rng::new(1), Cancel::new(&flag), |_| {
            calls += 1;
            if calls == 10 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(1.0)
        });
        assert_eq!(r, Err(NumError::Cancelled));
        assert_eq!(calls, 10);
    }
}
