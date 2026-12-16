//! MultiStart — 가정값 격자에서 국소 풀이기를 여러 번 돌려 가장 좋은 결과를 고른다(설계 3.4 `minimize` 행:
//! "MultiStart 는 argmin 위에 직접(가정값 격자)"). 풀이기는 닫힘식으로 받으므로 find·minerr·minimize·제약 모두에 쓴다.

use crate::{Cancel, NumError, Result};

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/advanced_solving_algorithms.html (조회 2026-11-09).
/// 격자 점 수 상한 `[사용자 2026-11-09]` — 변수가 많을 때 `per_axis^n` 폭발을 막는다. 점 수 상한은 Mathcad 도움말에 없음.
pub const MAX_STARTS: usize = 10_000;

/// 경계 상자 안의 균등 격자(끝점 포함, `per_axis == 1` 이면 중점). 점 수 `per_axis^n`.
pub fn grid(bounds: &[(f64, f64)], per_axis: usize) -> Result<Vec<Vec<f64>>> {
    if bounds.is_empty() || per_axis == 0 {
        return Err(NumError::Domain("격자: 변수와 축당 점이 1개 이상 필요".into()));
    }
    if bounds.iter().any(|(l, u)| !(l.is_finite() && u.is_finite() && l <= u)) {
        return Err(NumError::Domain("격자: 경계는 유한하고 하한 ≤ 상한이어야 한다".into()));
    }
    let total = (per_axis as u128).checked_pow(bounds.len() as u32).filter(|t| *t <= MAX_STARTS as u128);
    let total = total.ok_or_else(|| NumError::Domain(format!("격자 점이 {MAX_STARTS} 개를 넘는다")))? as usize;
    let at = |k: usize, (l, u): (f64, f64)| if per_axis == 1 { 0.5 * (l + u) } else { l + (u - l) * k as f64 / (per_axis - 1) as f64 };
    Ok((0..total)
        .map(|mut i| {
            bounds
                .iter()
                .map(|b| {
                    let k = i % per_axis;
                    i /= per_axis;
                    at(k, *b)
                })
                .collect()
        })
        .collect())
}

/// 모든 시작점에서 `solve` 를 돌려 `score` 가 가장 작은 결과를 돌려준다.
/// 한 점의 `Singular`·`NoConvergence`·`Domain` 실패는 건너뛰고, 전부 실패하면 마지막 오류를 돌려준다.
/// 취소는 즉시 전파한다. 시작점이 없으면 `Domain`.
pub fn multistart<T>(
    starts: &[Vec<f64>],
    mut solve: impl FnMut(&[f64]) -> Result<T>,
    score: impl Fn(&T) -> f64,
    cancel: Cancel,
) -> Result<T> {
    let mut best: Option<(f64, T)> = None;
    let mut last_err = NumError::Domain("시작점이 없다".into());
    for s in starts {
        cancel.check()?;
        match solve(s) {
            Ok(t) => {
                let v = score(&t);
                if v.is_finite() && best.as_ref().is_none_or(|(b, _)| v < *b) {
                    best = Some((v, t));
                }
            }
            Err(NumError::Cancelled) => return Err(NumError::Cancelled),
            Err(e) => last_err = e,
        }
    }
    best.map(|(_, t)| t).ok_or(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optim::{find, minimize, Method, Options};
    use std::sync::atomic::AtomicBool;

    #[test]
    fn grid_points() {
        let g = grid(&[(0.0, 1.0), (10.0, 20.0)], 3).unwrap();
        assert_eq!(g.len(), 9);
        assert_eq!(g[0], vec![0.0, 10.0]);
        assert_eq!(g[8], vec![1.0, 20.0]);
        assert_eq!(grid(&[(2.0, 4.0)], 1).unwrap(), vec![vec![3.0]]);
    }

    #[test]
    fn grid_boundaries() {
        assert!(grid(&[], 3).is_err());
        assert!(grid(&[(0.0, 1.0)], 0).is_err());
        assert!(grid(&[(1.0, 0.0)], 3).is_err());
        assert!(grid(&[(0.0, f64::INFINITY)], 3).is_err());
        assert!(grid(&[(0.0, 1.0); 10], 10).is_err());
    }

    #[test]
    fn multistart_minimize_double_well() {
        // f = (x²−1)² + 0.3x : 전역 최소는 x≈−1.04 쪽 우물(x=+1 쪽은 국소). +쪽 가정값 하나만으론 국소해에 걸린다.
        let f = |v: &[f64]| (v[0] * v[0] - 1.0).powi(2) + 0.3 * v[0];
        let o = Options::default();
        let local = minimize(&f, &[0.8], Method::Lbfgs, &o, Cancel::NONE).unwrap();
        assert!(local.x[0] > 0.0);
        let starts = grid(&[(-2.0, 2.0)], 5).unwrap();
        let best = multistart(&starts, |s| minimize(&f, s, Method::Lbfgs, &o, Cancel::NONE), |m| m.fx, Cancel::NONE).unwrap();
        assert!(best.x[0] < -1.0 && best.x[0] > -1.1, "{best:?}");
        assert!(best.fx < local.fx);
    }

    #[test]
    fn multistart_find_skips_failed_starts() {
        // x²=4: 시작점 0 은 Newton 특이(미수렴/특이)여도 다른 점에서 풀린다
        let f = |v: &[f64]| vec![v[0] * v[0] - 4.0];
        let starts = vec![vec![0.0], vec![1.0]];
        let s = multistart(&starts, |s| find(&f, s, None, &Options::default(), Cancel::NONE), |s| s.residual, Cancel::NONE).unwrap();
        assert!((s.x[0] - 2.0).abs() < 1e-6);
    }

    #[test]
    fn multistart_boundaries() {
        let no: Result<f64> = multistart(&[], |_| Ok(1.0), |v| *v, Cancel::NONE);
        assert!(matches!(no, Err(NumError::Domain(_))));
        let all_fail: Result<f64> = multistart(&[vec![0.0]], |_| Err(NumError::Singular("x".into())), |v| *v, Cancel::NONE);
        assert!(matches!(all_fail, Err(NumError::Singular(_))));
        let flag = AtomicBool::new(true);
        let r: Result<f64> = multistart(&[vec![0.0]], |_| Ok(1.0), |v| *v, Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
    }
}
