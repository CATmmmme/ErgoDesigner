//! 1D 과도 PDE: 선 방법(MOL) `numol`·`pdesolve`. 공간은 등간격 2차 중앙 차분으로 잘라 상미분 방정식 계로 만들고,
//! 시간은 강성 풀이기 Radau5([`crate::ode::radau`], N2)로 적분한다(열·확산류가 강성이라).
//!
//! 근거: Mathcad `numol(x_endpts, xpts, t_endpts, tpts, num_pde, num_pcd, pde_func, init, bc_func)` 와
//! `pdesolve(u, x, xrng, t, trng, [xpts], [tpts])` — `u_t = F(x, t, u, u_x, u_xx)` 꼴, 경계는 디리클레(값)·노이만(기울기).
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/pde_solver.html
//! 알고리즘: Schiesser, *The Numerical Method of Lines* (1991) 1장(2차 중앙 차분, 노이만은 가상 격자점 u_{-1} = u_1 - 2h·g).
//!
//! 규약 `[사용자 2026-11-09]`(note-0374 따름): xpts 는 양끝을 포함한 x 격자점 수(≥3), tpts 는 t0·t1 을 포함한 출력 시각 수(≥2),
//! 기본 101·101. 노이만 값은 바깥 방향이 아니라 +x 방향 기울기 u_x. 결과 0 행은 경계 조건(시각 t0)을 덮어쓴 초기값이다.

use faer::Mat;

use crate::{Cancel, NumError, Result, ode::{OdeTol, radau}};

/// 경계 조건 값 함수(시각 → 값).
pub type Bcf<'a> = &'a (dyn Fn(f64) -> f64 + Sync);

/// 한 끝의 경계 조건: 디리클레 `u = g(t)`, 노이만 `u_x = g(t)`.
#[derive(Clone, Copy)]
pub enum Bc<'a> {
    Dirichlet(Bcf<'a>),
    Neumann(Bcf<'a>),
}

/// 격자와 출력 시각.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub x0: f64,
    pub x1: f64,
    pub xpts: usize,
    pub t0: f64,
    pub t1: f64,
    pub tpts: usize,
}

impl Grid {
    /// 기본 점 수(101×101)로 만든다.
    pub fn new(x0: f64, x1: f64, t0: f64, t1: f64) -> Self {
        Grid { x0, x1, xpts: 101, t0, t1, tpts: 101 }
    }

    fn validate(&self) -> Result<()> {
        let finite = [self.x0, self.x1, self.t0, self.t1].iter().all(|v| v.is_finite());
        if !finite || self.x0 >= self.x1 || self.t0 >= self.t1 {
            return Err(NumError::Domain("x0<x1, t0<t1 인 유한한 구간이어야 함".into()));
        }
        if self.xpts < 3 || self.tpts < 2 {
            return Err(NumError::Domain(format!("xpts≥3, tpts≥2 여야 함 (xpts={}, tpts={})", self.xpts, self.tpts)));
        }
        Ok(())
    }

    pub fn xs(&self) -> Vec<f64> {
        (0..self.xpts).map(|i| self.x0 + (self.x1 - self.x0) * i as f64 / (self.xpts - 1) as f64).collect()
    }

    pub fn ts(&self) -> Vec<f64> {
        (0..self.tpts).map(|i| self.t0 + (self.t1 - self.t0) * i as f64 / (self.tpts - 1) as f64).collect()
    }
}

/// `numol` 결과: 방정식마다 tpts × xpts 행렬(행 = 시각, 열 = 위치).
#[derive(Clone, Debug)]
pub struct MolSolution {
    pub x: Vec<f64>,
    pub t: Vec<f64>,
    pub u: Vec<Mat<f64>>,
}

/// 연립 `u_t[e] = rhs(x, t, u, u_x, u_xx)[e]` (e = 0..neq) 를 푼다. `init(x)` 는 길이 neq 의 초기값,
/// `bcs[e] = (왼쪽, 오른쪽)`. 우변·초기값 오류와 길이 불일치·NaN 은 오류로 돌려준다.
pub fn numol<R, I>(grid: &Grid, neq: usize, rhs: &R, init: &I, bcs: &[(Bc<'_>, Bc<'_>)], tol: OdeTol, cancel: Cancel<'_>) -> Result<MolSolution>
where
    R: Fn(f64, f64, &[f64], &[f64], &[f64]) -> Result<Vec<f64>> + Sync,
    I: Fn(f64) -> Result<Vec<f64>>,
{
    grid.validate()?;
    if neq == 0 || bcs.len() != neq {
        return Err(NumError::Domain(format!("방정식 수 {neq} 와 경계 조건 쌍 {}개가 맞아야 함 (1 이상)", bcs.len())));
    }
    let (xs, n) = (grid.xs(), grid.xpts);
    let h = (grid.x1 - grid.x0) / (n - 1) as f64;
    // 디리클레 끝점은 상태에서 뺀다. slot[e][i] = 상태 번호.
    let dirichlet = |e: usize, i: usize| (i == 0 && matches!(bcs[e].0, Bc::Dirichlet(_))) || (i == n - 1 && matches!(bcs[e].1, Bc::Dirichlet(_)));
    let mut slot = vec![vec![None; n]; neq];
    let mut nfree = 0;
    for i in 0..n {
        for (e, s) in slot.iter_mut().enumerate() {
            if !dirichlet(e, i) {
                s[i] = Some(nfree);
                nfree += 1;
            }
        }
    }
    let boundary = |e: usize, i: usize, t: f64| match (i == 0, bcs[e]) {
        (true, (Bc::Dirichlet(g), _)) | (false, (_, Bc::Dirichlet(g))) => g(t),
        _ => f64::NAN, // 노이만 끝은 상태에 있으므로 안 부름
    };
    let full = |t: f64, y: &[f64]| -> Vec<Vec<f64>> {
        (0..neq).map(|e| (0..n).map(|i| slot[e][i].map_or_else(|| boundary(e, i, t), |k| y[k])).collect()).collect()
    };

    let mut y0 = vec![0.0; nfree];
    for (i, &x) in xs.iter().enumerate() {
        let v = init(x)?;
        if v.len() != neq || v.iter().any(|a| !a.is_finite()) {
            return Err(NumError::Domain(format!("init({x}) 는 유한한 {neq}개 값이어야 함")));
        }
        for e in 0..neq {
            if let Some(k) = slot[e][i] {
                y0[k] = v[e];
            }
        }
    }

    let deriv = |t: f64, y: &[f64]| -> Result<Vec<f64>> {
        let u = full(t, y);
        let mut out = vec![0.0; nfree];
        let (mut ui, mut ux, mut uxx) = (vec![0.0; neq], vec![0.0; neq], vec![0.0; neq]);
        for i in 0..n {
            if (0..neq).all(|e| slot[e][i].is_none()) {
                continue;
            }
            for e in 0..neq {
                let ue = &u[e];
                ui[e] = ue[i];
                (ux[e], uxx[e]) = if i > 0 && i < n - 1 {
                    ((ue[i + 1] - ue[i - 1]) / (2.0 * h), (ue[i + 1] - 2.0 * ue[i] + ue[i - 1]) / (h * h))
                } else if i == 0 {
                    match bcs[e].0 {
                        // 가상점 u_{-1} = u_1 - 2h g  ->  u_x = g
                        Bc::Neumann(g) => {
                            let gv = g(t);
                            (gv, (2.0 * ue[1] - 2.0 * ue[0] - 2.0 * h * gv) / (h * h))
                        }
                        // shortcut: 디리클레 끝점의 도함수는 우변이 이 끝점을 안 쓰는 한 참고용(1차 uxx, 2차 ux). 끝점 방정식은 상태에 없다.
                        Bc::Dirichlet(_) => ((-3.0 * ue[0] + 4.0 * ue[1] - ue[2]) / (2.0 * h), (ue[0] - 2.0 * ue[1] + ue[2]) / (h * h)),
                    }
                } else {
                    match bcs[e].1 {
                        Bc::Neumann(g) => {
                            let gv = g(t);
                            (gv, (2.0 * ue[n - 2] - 2.0 * ue[n - 1] + 2.0 * h * gv) / (h * h))
                        }
                        Bc::Dirichlet(_) => ((3.0 * ue[n - 1] - 4.0 * ue[n - 2] + ue[n - 3]) / (2.0 * h), (ue[n - 1] - 2.0 * ue[n - 2] + ue[n - 3]) / (h * h)),
                    }
                };
            }
            let r = rhs(xs[i], t, &ui, &ux, &uxx)?;
            if r.len() != neq {
                return Err(NumError::Domain(format!("우변이 {}개를 돌려줌, 기대 {neq}개", r.len())));
            }
            for e in 0..neq {
                if let Some(k) = slot[e][i] {
                    out[k] = r[e];
                }
            }
        }
        Ok(out)
    };

    let tab = radau(&y0, grid.t0, grid.t1, grid.tpts - 1, &deriv, tol, cancel)?;
    let ts = grid.ts();
    let mut u: Vec<Mat<f64>> = (0..neq).map(|_| Mat::zeros(grid.tpts, n)).collect();
    for (r, &t) in ts.iter().enumerate() {
        let y: Vec<f64> = (0..nfree).map(|k| tab[(r, k + 1)]).collect();
        for (e, row) in full(t, &y).iter().enumerate() {
            for (i, &v) in row.iter().enumerate() {
                u[e][(r, i)] = v;
            }
        }
    }
    Ok(MolSolution { x: xs, t: ts, u })
}

/// `pdesolve` 결과: u(x, t) 면. tpts × xpts 행렬과 쌍선형 보간.
#[derive(Clone, Debug)]
pub struct Surface {
    pub x: Vec<f64>,
    pub t: Vec<f64>,
    pub u: Mat<f64>,
}

impl Surface {
    /// (x, t) 에서 쌍선형 보간. 격자 밖이면 `Domain`.
    pub fn at(&self, x: f64, t: f64) -> Result<f64> {
        let cell = |g: &[f64], v: f64| -> Result<(usize, f64)> {
            if !(v >= g[0] && v <= g[g.len() - 1]) {
                return Err(NumError::Domain(format!("{v} 이(가) 풀이 구간 [{}, {}] 밖", g[0], g[g.len() - 1])));
            }
            let i = g.partition_point(|&p| p <= v).clamp(1, g.len() - 1) - 1;
            Ok((i, (v - g[i]) / (g[i + 1] - g[i])))
        };
        let ((i, fx), (j, ft)) = (cell(&self.x, x)?, cell(&self.t, t)?);
        let u = &self.u;
        Ok((1.0 - ft) * ((1.0 - fx) * u[(j, i)] + fx * u[(j, i + 1)]) + ft * ((1.0 - fx) * u[(j + 1, i)] + fx * u[(j + 1, i + 1)]))
    }
}

/// 방정식 하나 `u_t = rhs(x, t, u, u_x, u_xx)`. `numol` 의 한 방정식 꼴이고 결과를 [`Surface`] 로 감싼다.
pub fn pdesolve<R, I>(grid: &Grid, rhs: &R, init: &I, left: Bc<'_>, right: Bc<'_>, tol: OdeTol, cancel: Cancel<'_>) -> Result<Surface>
where
    R: Fn(f64, f64, f64, f64, f64) -> Result<f64> + Sync,
    I: Fn(f64) -> Result<f64>,
{
    let sol = numol(
        grid,
        1,
        &|x, t, u: &[f64], ux: &[f64], uxx: &[f64]| rhs(x, t, u[0], ux[0], uxx[0]).map(|v| vec![v]),
        &|x| init(x).map(|v| vec![v]),
        &[(left, right)],
        tol,
        cancel,
    )?;
    let MolSolution { x, t, mut u } = sol;
    Ok(Surface { x, t, u: u.remove(0) })
}
