//! 실험계획(DOE): 완전 요인·2수준 일부 요인·중심 합성·라틴 하이퍼큐브(W2-7).
//!
//! 설계 행렬은 행 = 실험, 열 = 인자 (`faer::Mat<f64>`). 2수준 설계는 부호화 수준 -1/+1, 행 순서는 표준(Yates) 순서
//! (첫 인자가 가장 빨리 바뀜). 식은 Montgomery, Design and Analysis of Experiments(8판) 장·절 번호를 단다.

use crate::stats::Rng;
use crate::{Cancel, NumError, Result};
use faer::Mat;

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/factorial_designs.html (조회 2026-11-09).
/// 설계 행 수 상한 `[사용자 2026-11-09]` — 실수로 2^40 같은 요청이 메모리를 먹지 않게. 행 수 상한은 Mathcad 도움말에 없음.
const MAX_ROWS: usize = 10_000_000;

fn domain<T>(msg: impl Into<String>) -> Result<T> {
    Err(NumError::Domain(msg.into()))
}

/// 완전 요인: 인자 j 의 수준 수 `levels[j]`, 값은 0 기반 수준 번호, 모든 조합(첫 인자가 가장 빨리 바뀜).
pub fn full_factorial(levels: &[usize]) -> Result<Mat<f64>> {
    if levels.is_empty() || levels.contains(&0) {
        return domain("full_factorial: 인자 1개 이상, 수준 수 1 이상");
    }
    let rows = levels
        .iter()
        .try_fold(1usize, |a, &l| a.checked_mul(l))
        .filter(|&r| r <= MAX_ROWS)
        .ok_or_else(|| NumError::Domain(format!("full_factorial: 행 수가 {MAX_ROWS} 초과")))?;
    // 인자 j 의 칸 크기 = 앞 인자 수준 수의 곱.
    let stride: Vec<usize> = levels
        .iter()
        .scan(1usize, |s, &l| {
            let cur = *s;
            *s *= l;
            Some(cur)
        })
        .collect();
    Ok(Mat::from_fn(rows, levels.len(), |i, j| ((i / stride[j]) % levels[j]) as f64))
}

/// 2수준 완전 요인 2^k, 값 -1/+1.
pub fn two_level_full(k: usize) -> Result<Mat<f64>> {
    let m = full_factorial(&vec![2; k])?;
    Ok(Mat::from_fn(m.nrows(), k, |i, j| 2.0 * m[(i, j)] - 1.0))
}

/// 2수준 일부 요인 2^(k-p): 기본 인자 `base_k` 개는 완전 요인, 생성자 `generators[s]` 가 나열한 기본 인자 열(0 기반, 2개 이상)을
/// 곱해 새 열을 만든다(Montgomery 8.2~8.3절, 예: 2^(3-1) 는 base_k=2, generators=[[0,1]] 로 C=AB, I=ABC → 해상도 III).
/// 결과 열 수 = base_k + generators.len().
pub fn fractional_factorial(base_k: usize, generators: &[Vec<usize>]) -> Result<Mat<f64>> {
    if base_k == 0 {
        return domain("fractional_factorial: 기본 인자 수 0");
    }
    for g in generators {
        if g.len() < 2 || g.iter().any(|&c| c >= base_k) {
            return domain(format!("fractional_factorial: 생성자 {g:?} 는 기본 인자 0..{base_k} 중 2개 이상이어야 함"));
        }
    }
    let base = two_level_full(base_k)?;
    Ok(Mat::from_fn(base.nrows(), base_k + generators.len(), |i, j| {
        if j < base_k {
            base[(i, j)]
        } else {
            generators[j - base_k].iter().map(|&c| base[(i, c)]).product()
        }
    }))
}

/// 중심 합성 설계의 축점 거리 α.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CcdAlpha {
    /// α = (2^k)^(1/4) (회전 가능, Montgomery 11.4절).
    Rotatable,
    /// α = √k (구형).
    Spherical,
    /// α = 1 (면 중심, CCF).
    FaceCentered,
    Custom(f64),
}

/// 중심 합성 설계(CCD, Box & Wilson 1951; Montgomery 11.4절): 2^k 요인점 + 2k 축점(±α) + `center` 중심점.
/// 행 수 2^k + 2k + center. 요인부는 완전 요인만 지원한다(일부 요인 CCD 는 미지원).
pub fn central_composite(k: usize, alpha: CcdAlpha, center: usize) -> Result<Mat<f64>> {
    if k < 2 {
        return domain("central_composite: 인자 2개 이상");
    }
    let a = match alpha {
        CcdAlpha::Rotatable => ((1u64 << k.min(63)) as f64).powf(0.25),
        CcdAlpha::Spherical => (k as f64).sqrt(),
        CcdAlpha::FaceCentered => 1.0,
        CcdAlpha::Custom(a) if a.is_finite() && a > 0.0 => a,
        CcdAlpha::Custom(a) => return domain(format!("central_composite: α={a} 는 양수여야 함")),
    };
    let fac = two_level_full(k)?;
    let nf = fac.nrows();
    Ok(Mat::from_fn(nf + 2 * k + center, k, |i, j| {
        if i < nf {
            fac[(i, j)]
        } else if i < nf + 2 * k {
            let r = i - nf; // 축점 r: 인자 r/2, 부호 짝수 -α·홀수 +α
            if r / 2 == j { if r % 2 == 0 { -a } else { a } } else { 0.0 }
        } else {
            0.0
        }
    }))
}

/// 라틴 하이퍼큐브 표본 n×k, 값 (0,1). 열마다 [0,1) 을 n 등분해 칸 하나에 정확히 한 점, 칸 순서는 열마다 무작위
/// (McKay, Beckman & Conover 1979, Technometrics 21(2)). `centered` 면 칸 가운데, 아니면 칸 안 무작위.
pub fn latin_hypercube(n: usize, k: usize, centered: bool, rng: &mut Rng) -> Result<Mat<f64>> {
    if n == 0 || k == 0 {
        return domain("latin_hypercube: n·k 는 1 이상");
    }
    let mut m = Mat::zeros(n, k);
    let mut perm: Vec<usize> = (0..n).collect();
    for j in 0..k {
        rng.shuffle(&mut perm);
        for (i, &p) in perm.iter().enumerate() {
            let u = if centered { 0.5 } else { rng.uniform_open() };
            m[(i, j)] = (p as f64 + u) / n as f64;
        }
    }
    Ok(m)
}

/// 최소 쌍 거리가 가장 큰 라틴 하이퍼큐브를 `tries` 번 뽑아 고른다(maximin, Johnson·Moore·Ylvisaker 1990 기준, 무작위 재시도).
/// 행(n) 한 줄마다 취소를 확인한다.
pub fn latin_hypercube_maximin(n: usize, k: usize, tries: usize, rng: &mut Rng, cancel: Cancel) -> Result<Mat<f64>> {
    if tries == 0 {
        return domain("latin_hypercube_maximin: tries 는 1 이상");
    }
    let mut best: Option<(f64, Mat<f64>)> = None;
    for _ in 0..tries {
        let m = latin_hypercube(n, k, false, rng)?;
        let mut d2min = f64::INFINITY;
        for a in 0..n {
            cancel.check()?;
            for b in a + 1..n {
                let d2: f64 = (0..k).map(|j| (m[(a, j)] - m[(b, j)]).powi(2)).sum();
                d2min = d2min.min(d2);
            }
        }
        if best.as_ref().is_none_or(|(d, _)| d2min > *d) {
            best = Some((d2min, m));
        }
    }
    Ok(best.expect("tries>=1").1)
}

/// 열마다 구간 `src`=(최소,최대) 를 `[lo[j], hi[j]]` 로 선형 변환(부호화 -1/+1 → 실제 값, 라틴 하이퍼큐브 (0,1) → 실제 값).
pub fn scale_columns(m: &Mat<f64>, src: (f64, f64), lo: &[f64], hi: &[f64]) -> Result<Mat<f64>> {
    if lo.len() != m.ncols() || hi.len() != m.ncols() || src.0 >= src.1 || src.0.is_nan() || src.1.is_nan() {
        return domain("scale_columns: lo·hi 길이가 열 수와 다르거나 src 구간이 잘못됨");
    }
    Ok(Mat::from_fn(m.nrows(), m.ncols(), |i, j| {
        lo[j] + (m[(i, j)] - src.0) / (src.1 - src.0) * (hi[j] - lo[j])
    }))
}

/// 2수준 설계의 주효과 = 인자가 +1 일 때 반응 평균 − -1 일 때 반응 평균(Montgomery 6.2절).
pub fn main_effects(design: &Mat<f64>, y: &[f64]) -> Result<Vec<f64>> {
    if design.nrows() != y.len() || y.is_empty() {
        return domain(format!("main_effects: 행 수 {} 와 반응 수 {} 가 다름", design.nrows(), y.len()));
    }
    (0..design.ncols())
        .map(|j| {
            let (mut sp, mut np, mut sm, mut nm) = (0.0, 0usize, 0.0, 0usize);
            for (i, &v) in y.iter().enumerate() {
                match design[(i, j)] {
                    1.0 => (sp, np) = (sp + v, np + 1),
                    -1.0 => (sm, nm) = (sm + v, nm + 1),
                    s => return domain(format!("main_effects: {j}열에 ±1 이 아닌 값 {s}")),
                }
            }
            if np == 0 || nm == 0 {
                return domain(format!("main_effects: {j}열에 한쪽 수준이 없음"));
            }
            Ok(sp / np as f64 - sm / nm as f64)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn col(m: &Mat<f64>, j: usize) -> Vec<f64> {
        (0..m.nrows()).map(|i| m[(i, j)]).collect()
    }

    #[test]
    fn full_factorial_order_and_size() {
        let m = full_factorial(&[2, 3]).unwrap();
        assert_eq!((m.nrows(), m.ncols()), (6, 2));
        assert_eq!(col(&m, 0), [0.0, 1.0, 0.0, 1.0, 0.0, 1.0]);
        assert_eq!(col(&m, 1), [0.0, 0.0, 1.0, 1.0, 2.0, 2.0]);
        let t = two_level_full(2).unwrap();
        assert_eq!(col(&t, 0), [-1.0, 1.0, -1.0, 1.0]);
        assert_eq!(col(&t, 1), [-1.0, -1.0, 1.0, 1.0]);
        assert_eq!(full_factorial(&[1, 1]).unwrap().nrows(), 1);
    }

    #[test]
    fn full_factorial_errors() {
        assert!(full_factorial(&[]).is_err());
        assert!(full_factorial(&[2, 0]).is_err());
        assert!(full_factorial(&[2; 40]).is_err());
        assert!(full_factorial(&[usize::MAX, 2]).is_err());
    }

    #[test]
    fn fractional_2_3_1_is_resolution_iii() {
        // C=AB (I=ABC): 표준 4행 (-,-,+),(+,-,-),(-,+,-),(+,+,+).
        let m = fractional_factorial(2, &[vec![0, 1]]).unwrap();
        assert_eq!(col(&m, 2), [1.0, -1.0, -1.0, 1.0]);
        for i in 0..4 {
            assert_eq!(m[(i, 0)] * m[(i, 1)] * m[(i, 2)], 1.0);
        }
        // 2^(4-1), D=ABC: 8행, 열이 서로 직교.
        let m = fractional_factorial(3, &[vec![0, 1, 2]]).unwrap();
        assert_eq!((m.nrows(), m.ncols()), (8, 4));
        for a in 0..4 {
            for b in a + 1..4 {
                assert_eq!(col(&m, a).iter().zip(col(&m, b)).map(|(x, y)| x * y).sum::<f64>(), 0.0);
            }
        }
    }

    #[test]
    fn fractional_errors() {
        assert!(fractional_factorial(0, &[]).is_err());
        assert!(fractional_factorial(2, &[vec![0]]).is_err());
        assert!(fractional_factorial(2, &[vec![0, 2]]).is_err());
    }

    #[test]
    fn central_composite_layout() {
        let m = central_composite(2, CcdAlpha::Rotatable, 3).unwrap();
        assert_eq!((m.nrows(), m.ncols()), (4 + 4 + 3, 2));
        let a = 2f64.sqrt(); // (2^2)^(1/4)
        assert!((m[(4, 0)] + a).abs() < 1e-14 && m[(4, 1)] == 0.0);
        assert!((m[(5, 0)] - a).abs() < 1e-14);
        assert!((m[(7, 1)] - a).abs() < 1e-14);
        assert!((0..2).all(|j| (8..11).all(|i| m[(i, j)] == 0.0)));
        let s = central_composite(3, CcdAlpha::Spherical, 0).unwrap();
        assert!((s[(8, 0)] + 3f64.sqrt()).abs() < 1e-14);
        assert_eq!(central_composite(2, CcdAlpha::FaceCentered, 1).unwrap()[(4, 0)], -1.0);
        assert_eq!(central_composite(2, CcdAlpha::Custom(1.5), 0).unwrap()[(5, 0)], 1.5);
        assert!(central_composite(1, CcdAlpha::Rotatable, 1).is_err());
        assert!(central_composite(2, CcdAlpha::Custom(0.0), 1).is_err());
    }

    #[test]
    fn latin_hypercube_one_per_stratum() {
        let (n, k) = (10, 3);
        for centered in [false, true] {
            let m = latin_hypercube(n, k, centered, &mut Rng::new(3)).unwrap();
            for j in 0..k {
                let mut strata: Vec<usize> = col(&m, j).iter().map(|x| (x * n as f64).floor() as usize).collect();
                strata.sort();
                assert_eq!(strata, (0..n).collect::<Vec<_>>());
                assert!(col(&m, j).iter().all(|&x| x > 0.0 && x < 1.0));
            }
        }
        let c = latin_hypercube(4, 1, true, &mut Rng::new(1)).unwrap();
        let mut v = col(&c, 0);
        v.sort_by(f64::total_cmp);
        assert_eq!(v, [0.125, 0.375, 0.625, 0.875]);
        // 같은 시드 = 같은 설계.
        assert_eq!(col(&latin_hypercube(5, 2, false, &mut Rng::new(9)).unwrap(), 1),
                   col(&latin_hypercube(5, 2, false, &mut Rng::new(9)).unwrap(), 1));
        assert!(latin_hypercube(0, 2, false, &mut Rng::new(1)).is_err());
        assert!(latin_hypercube(2, 0, false, &mut Rng::new(1)).is_err());
    }

    #[test]
    fn maximin_not_worse_than_single_and_cancels() {
        let min_d2 = |m: &Mat<f64>| {
            let mut d = f64::INFINITY;
            for a in 0..m.nrows() {
                for b in a + 1..m.nrows() {
                    d = d.min((0..m.ncols()).map(|j| (m[(a, j)] - m[(b, j)]).powi(2)).sum());
                }
            }
            d
        };
        let best = latin_hypercube_maximin(8, 2, 50, &mut Rng::new(4), Cancel::NONE).unwrap();
        // 첫 시도와 같은 시드로 뽑은 한 개보다 같거나 크다.
        let first = latin_hypercube(8, 2, false, &mut Rng::new(4)).unwrap();
        assert!(min_d2(&best) >= min_d2(&first));
        assert!(latin_hypercube_maximin(8, 2, 0, &mut Rng::new(4), Cancel::NONE).is_err());
        let flag = AtomicBool::new(true);
        assert_eq!(
            latin_hypercube_maximin(100, 3, 1_000_000, &mut Rng::new(4), Cancel::new(&flag)).unwrap_err(),
            NumError::Cancelled
        );
        flag.store(false, Ordering::Relaxed);
        assert!(latin_hypercube_maximin(5, 2, 2, &mut Rng::new(4), Cancel::new(&flag)).is_ok());
    }

    #[test]
    fn scaling_and_effects() {
        let t = two_level_full(2).unwrap();
        let s = scale_columns(&t, (-1.0, 1.0), &[10.0, 0.0], &[20.0, 4.0]).unwrap();
        assert_eq!(col(&s, 0), [10.0, 20.0, 10.0, 20.0]);
        assert_eq!(col(&s, 1), [0.0, 0.0, 4.0, 4.0]);
        assert!(scale_columns(&t, (-1.0, 1.0), &[0.0], &[1.0]).is_err());
        assert!(scale_columns(&t, (1.0, 1.0), &[0.0, 0.0], &[1.0, 1.0]).is_err());
        // 손 계산: A = (20+60)/2-(10+30)/2 = 20, B = (30+60)/2-(10+20)/2 = 30.
        assert_eq!(main_effects(&t, &[10.0, 20.0, 30.0, 60.0]).unwrap(), [20.0, 30.0]);
        assert!(main_effects(&t, &[1.0, 2.0]).is_err());
        let lvl = full_factorial(&[3]).unwrap();
        assert!(main_effects(&lvl, &[1.0, 2.0, 3.0]).is_err());
        let one_sided = Mat::from_fn(2, 1, |_, _| 1.0);
        assert!(main_effects(&one_sided, &[1.0, 2.0]).is_err());
    }
}
