//! 2D 기하·치수 구속 풀이기 (W5-4 P3-W2).
//!
//! 미지수는 평평한 `x`(점 하나 = 연속한 두 칸), 구속마다 잔차 몇 개. 풀이는 자코비안 J 의 SVD 로
//! 최소 노름 가우스-뉴턴(필요하면 LM 감쇠)이라 부족 구속에서도 시작값에서 가장 덜 움직인다.
//! 자유도 = n − rank(J). 길이 구속은 제곱 꼴(|u|² − d²)이라 길이 0 에서도 미분이 NaN 이 되지 않는다.
//! 식은 선택한 구속 종류의 정의 그대로이며 카탈로그 수식은 없다(순수 기하).

use nalgebra::DMatrix;

use crate::{Cancel, NumError, Result};

/// 수렴 판정: 잔차 성분의 최댓값. [AI 제안 2026-11-10, "권장대로"]
pub const TOL: f64 = 1e-8;
/// 반복 상한. [AI 제안 2026-11-10, "권장대로"]
pub const MAX_ITER: usize = 100;
/// 특이값이 최대 특이값의 이 비율 이하이면 0 으로 보고 rank 에서 뺀다. [AI 제안 2026-11-10, "권장대로"]
pub const RANK_RTOL: f64 = 1e-9;

/// 점은 `x[i], x[i+1]`, 선은 (시작점, 끝점) 첨자 쌍.
pub type Line = (usize, usize);

#[derive(Clone, Debug, PartialEq)]
pub enum Con {
    /// 두 점이 겹침(잔차 2).
    Coincident(usize, usize),
    /// 점을 좌표에 고정(잔차 2).
    Fix(usize, [f64; 2]),
    /// 두 점의 y 가 같음.
    Horizontal(usize, usize),
    /// 두 점의 x 가 같음.
    Vertical(usize, usize),
    Parallel(Line, Line),
    Perpendicular(Line, Line),
    EqualLength(Line, Line),
    /// 두 점 사이 거리 = 값(구동 치수).
    Distance(usize, usize, f64),
    /// `x[i]`(반지름) = 값.
    Radius(usize, f64),
}

impl Con {
    fn rows(&self) -> usize {
        if matches!(self, Con::Coincident(..) | Con::Fix(..)) { 2 } else { 1 }
    }

    fn vars(&self) -> Vec<usize> {
        let p = |i: usize| [i, i + 1];
        let l = |l: &Line| [p(l.0), p(l.1)].concat();
        match self {
            Con::Coincident(a, b) | Con::Horizontal(a, b) | Con::Vertical(a, b) | Con::Distance(a, b, _) => {
                [p(*a), p(*b)].concat()
            }
            Con::Fix(a, _) => p(*a).to_vec(),
            Con::Parallel(a, b) | Con::Perpendicular(a, b) | Con::EqualLength(a, b) => [l(a), l(b)].concat(),
            Con::Radius(i, _) => vec![*i],
        }
    }

    /// 잔차를 `r` 에, 0 이 아닌 편미분 (행, 열, 값)을 `j` 에 더한다. `row` 는 이 구속의 첫 행.
    fn eval(&self, x: &[f64], row: usize, r: &mut Vec<f64>, j: &mut Vec<(usize, usize, f64)>) {
        let v = |a: Line| [x[a.1] - x[a.0], x[a.1 + 1] - x[a.0 + 1]];
        // 선 `a` 의 벡터 u = b − a 에 대한 기울기 g 를 점 b(+), a(−)에 나눠 넣는다.
        fn put(j: &mut Vec<(usize, usize, f64)>, row: usize, a: Line, g: [f64; 2]) {
            for (k, gk) in g.into_iter().enumerate() {
                j.push((row, a.1 + k, gk));
                j.push((row, a.0 + k, -gk));
            }
        }
        match self {
            Con::Coincident(a, b) => {
                put(j, row, (*a, *b), [1.0, 0.0]);
                put(j, row + 1, (*a, *b), [0.0, 1.0]);
                r.extend([x[*b] - x[*a], x[b + 1] - x[a + 1]]);
            }
            Con::Fix(a, t) => {
                j.extend([(row, *a, 1.0), (row + 1, a + 1, 1.0)]);
                r.extend([x[*a] - t[0], x[a + 1] - t[1]]);
            }
            Con::Horizontal(a, b) => {
                put(j, row, (*b, *a), [0.0, 1.0]);
                r.push(x[a + 1] - x[b + 1]);
            }
            Con::Vertical(a, b) => {
                put(j, row, (*b, *a), [1.0, 0.0]);
                r.push(x[*a] - x[*b]);
            }
            Con::Parallel(a, b) => {
                let (u, w) = (v(*a), v(*b));
                put(j, row, *a, [w[1], -w[0]]);
                put(j, row, *b, [-u[1], u[0]]);
                r.push(u[0] * w[1] - u[1] * w[0]);
            }
            Con::Perpendicular(a, b) => {
                let (u, w) = (v(*a), v(*b));
                put(j, row, *a, w);
                put(j, row, *b, u);
                r.push(u[0] * w[0] + u[1] * w[1]);
            }
            Con::EqualLength(a, b) => {
                let (u, w) = (v(*a), v(*b));
                put(j, row, *a, [2.0 * u[0], 2.0 * u[1]]);
                put(j, row, *b, [-2.0 * w[0], -2.0 * w[1]]);
                r.push(u[0] * u[0] + u[1] * u[1] - w[0] * w[0] - w[1] * w[1]);
            }
            Con::Distance(a, b, d) => {
                let u = v((*a, *b));
                put(j, row, (*a, *b), [2.0 * u[0], 2.0 * u[1]]);
                r.push(u[0] * u[0] + u[1] * u[1] - d * d);
            }
            Con::Radius(i, d) => {
                j.push((row, *i, 1.0));
                r.push(x[*i] - d);
            }
        }
    }
}

/// 구속 목록. `n` 은 미지수 수(구속에 안 걸린 칸도 자유도로 센다).
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub n: usize,
    pub cons: Vec<Con>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Diagnosis {
    /// 자유도 0, 모순 없음.
    Solved,
    /// 풀렸고 자유도가 남음(부족 구속).
    Under,
    /// 풀렸지만 겹치는 구속이 있음(과잉, 구속 첨자).
    Redundant(Vec<usize>),
    /// 서로 모순(구속 첨자). 해는 시작값 그대로.
    Conflict(Vec<usize>),
    /// 반복 상한 안에 못 풂. 해는 시작값 그대로.
    NoConvergence,
}

impl Diagnosis {
    pub fn is_solved(&self) -> bool {
        matches!(self, Diagnosis::Solved | Diagnosis::Under | Diagnosis::Redundant(_))
    }
}

#[derive(Clone, Debug)]
pub struct Solution {
    /// 풀렸으면 새 해, 아니면 시작값(마지막 해 유지).
    pub x: Vec<f64>,
    pub dof: usize,
    pub diagnosis: Diagnosis,
    pub iterations: usize,
    /// 시도한 끝 지점의 잔차 최댓값.
    pub residual: f64,
}

struct Linear {
    r: Vec<f64>,
    /// 구속에 걸린 열만 모은 m × k 자코비안.
    j: DMatrix<f64>,
}

impl Problem {
    fn active(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.cons.iter().flat_map(Con::vars).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    fn check(&self, x: &[f64]) -> Result<()> {
        if x.len() != self.n || x.iter().any(|v| !v.is_finite()) {
            return Err(NumError::Domain("시작값 길이가 미지수 수와 다르거나 유한하지 않음".into()));
        }
        if self.active().last().is_some_and(|&i| i >= self.n) {
            return Err(NumError::Domain("구속이 범위 밖 미지수를 가리킴".into()));
        }
        Ok(())
    }

    fn linearize(&self, x: &[f64], cols: &[usize]) -> Linear {
        let (mut r, mut entries) = (Vec::new(), Vec::new());
        for c in &self.cons {
            c.eval(x, r.len(), &mut r, &mut entries);
        }
        let mut j = DMatrix::zeros(r.len(), cols.len());
        for (row, col, val) in entries {
            // cols 는 vars() 로 만든 것이라 항상 찾아진다.
            if let Ok(k) = cols.binary_search(&col) {
                j[(row, k)] += val;
            }
        }
        Linear { r, j }
    }

    fn residual(&self, x: &[f64]) -> Vec<f64> {
        let mut r = Vec::new();
        for c in &self.cons {
            c.eval(x, r.len(), &mut r, &mut Vec::new());
        }
        r
    }

    /// 행 번호 → 그 행을 낸 구속 첨자.
    fn row_owner(&self) -> Vec<usize> {
        self.cons.iter().enumerate().flat_map(|(i, c)| std::iter::repeat_n(i, c.rows())).collect()
    }
}

fn inf_norm(r: &[f64]) -> f64 {
    r.iter().fold(0.0, |m, v| m.max(v.abs()))
}

fn rank_of(j: &DMatrix<f64>) -> usize {
    if j.nrows() == 0 || j.ncols() == 0 {
        return 0;
    }
    let s = j.singular_values();
    let cut = s.max() * RANK_RTOL;
    s.iter().filter(|&&v| v > cut && v > 0.0).count()
}

/// 지워도 rank 가 안 줄어드는 행 = 다른 행들로 만들어지는 행. 그 행을 낸 구속 첨자.
fn dependent_cons(p: &Problem, j: &DMatrix<f64>, rank: usize) -> Vec<usize> {
    let owner = p.row_owner();
    let mut out: Vec<usize> = (0..j.nrows())
        .filter(|&i| rank_of(&j.clone().remove_row(i)) == rank)
        .map(|i| owner[i])
        .collect();
    out.dedup();
    out
}

fn sing() -> NumError {
    NumError::Singular("자코비안 SVD 를 얻지 못함".into())
}

/// `x0` 에서 시작해 푼다. 오류는 취소·잘못된 입력뿐이고, 풀이 실패는 `Solution.diagnosis` 로 돌려준다.
pub fn solve(p: &Problem, x0: &[f64], cancel: Cancel<'_>) -> Result<Solution> {
    solve_with(p, x0, cancel, MAX_ITER)
}

fn solve_with(p: &Problem, x0: &[f64], cancel: Cancel<'_>, max_iter: usize) -> Result<Solution> {
    p.check(x0)?;
    let cols = p.active();
    let mut x = x0.to_vec();
    // 길이 0 인 거리 구속은 기울기가 0 이라 못 움직인다: 끝점을 목표 길이만큼 +x 로 밀어 시작한다.
    for c in &p.cons {
        if let Con::Distance(a, b, d) = c
            && (x[*b] - x[*a]).hypot(x[b + 1] - x[a + 1]) < 1e-12
        {
            x[*b] += d;
        }
    }
    let mut lin = p.linearize(&x, &cols);
    let mut iterations = 0;
    let mut lambda = 0.0_f64;
    while inf_norm(&lin.r) > TOL && iterations < max_iter {
        cancel.check()?;
        iterations += 1;
        let m = lin.r.len();
        let svd = lin.j.clone().svd(true, true);
        let (Some(u), Some(vt)) = (svd.u.as_ref(), svd.v_t.as_ref()) else { return Err(sing()) };
        let s = &svd.singular_values;
        let cut = s.max() * RANK_RTOL;
        let ub = u.transpose() * -DMatrix::from_column_slice(m, 1, &lin.r);
        let norm0 = lin.r.iter().map(|v| v * v).sum::<f64>();
        let mut accepted = false;
        for _ in 0..12 {
            let coef = DMatrix::from_fn(s.len(), 1, |i, _| {
                if s[i] > cut { s[i] / (s[i] * s[i] + lambda) * ub[(i, 0)] } else { 0.0 }
            });
            let dx = vt.transpose() * coef;
            let mut xn = x.clone();
            for (k, &c) in cols.iter().enumerate() {
                xn[c] += dx[(k, 0)];
            }
            let rn = p.residual(&xn);
            if rn.iter().all(|v| v.is_finite()) && rn.iter().map(|v| v * v).sum::<f64>() < norm0 {
                x = xn;
                lambda /= 10.0;
                accepted = true;
                break;
            }
            lambda = (lambda * 10.0).max(1e-6);
        }
        if !accepted {
            break;
        }
        lin = p.linearize(&x, &cols);
    }
    let residual = inf_norm(&lin.r);
    let rank = rank_of(&lin.j);
    let dof = p.n - rank;
    let rows = lin.r.len();
    let diagnosis = if residual <= TOL {
        if rank < rows {
            Diagnosis::Redundant(dependent_cons(p, &lin.j, rank))
        } else if dof > 0 {
            Diagnosis::Under
        } else {
            Diagnosis::Solved
        }
    } else {
        // 멈춘 곳이 최소점(기울기 J^T r ≈ 0)인데 rank 가 모자라면 구속끼리 모순, 아니면 못 푼 것.
        let g = lin.j.transpose() * DMatrix::from_column_slice(rows, 1, &lin.r);
        if rank < rows && g.amax() <= 1e-6 * (1.0 + residual) {
            Diagnosis::Conflict(dependent_cons(p, &lin.j, rank))
        } else {
            Diagnosis::NoConvergence
        }
    };
    let x = if diagnosis.is_solved() { x } else { x0.to_vec() };
    Ok(Solution { x, dof, diagnosis, iterations, residual })
}

/// 해 `x` 에서 구속을 지키며 움직일 수 있는 방향들(J 의 영공간, 길이 n 벡터들).
pub fn free_directions(p: &Problem, x: &[f64]) -> Result<Vec<Vec<f64>>> {
    p.check(x)?;
    let cols = p.active();
    let k = cols.len();
    let mut out: Vec<Vec<f64>> = (0..p.n)
        .filter(|i| cols.binary_search(i).is_err())
        .map(|i| (0..p.n).map(|c| f64::from(u8::from(c == i))).collect())
        .collect();
    if k > 0 {
        // 행이 열보다 적으면 0 행을 덧대 V 가 k × k 전체가 되게 한다.
        let mut j = p.linearize(x, &cols).j;
        if j.nrows() < k {
            j = j.resize_vertically(k, 0.0);
        }
        let svd = j.svd(false, true);
        let vt = svd.v_t.ok_or_else(sing)?;
        let cut = svd.singular_values.max() * RANK_RTOL;
        for i in 0..svd.singular_values.len() {
            if svd.singular_values[i] <= cut || svd.singular_values[i] == 0.0 {
                let mut v = vec![0.0; p.n];
                for (c, &col) in cols.iter().enumerate() {
                    v[col] = vt[(i, c)];
                }
                out.push(v);
            }
        }
    }
    Ok(out)
}

/// 값의 기울기 `grad`(길이 n)가 모든 자유 방향에 수직이면 값이 구속만으로 정해진다.
pub fn is_determined(grad: &[f64], free: &[Vec<f64>]) -> bool {
    let scale = 1.0 + grad.iter().map(|v| v * v).sum::<f64>().sqrt();
    free.iter().all(|d| grad.iter().zip(d).map(|(a, b)| a * b).sum::<f64>().abs() <= 1e-7 * scale)
}

/// 끌기용 세션: 마지막 해를 들고 있다가 끌 때마다 거기서 시작한다(warm start).
/// 실패하면 마지막 해를 바꾸지 않는다.
pub struct Session {
    pub problem: Problem,
    pub last: Vec<f64>,
}

impl Session {
    pub fn new(problem: Problem, x0: Vec<f64>) -> Self {
        Session { problem, last: x0 }
    }

    pub fn solve(&mut self, cancel: Cancel<'_>) -> Result<Solution> {
        let s = solve(&self.problem, &self.last, cancel)?;
        self.last.clone_from(&s.x);
        Ok(s)
    }

    /// 점 `point` 를 `target` 으로 끈다. 끄는 구속은 이 호출에만 쓰이고 문제에 남지 않는다.
    pub fn drag(&mut self, point: usize, target: [f64; 2], cancel: Cancel<'_>) -> Result<Solution> {
        let mut p = self.problem.clone();
        p.cons.push(Con::Fix(point, target));
        let s = solve(&p, &self.last, cancel)?;
        self.last.clone_from(&s.x);
        Ok(s)
    }
}

#[cfg(test)]
mod compare;
#[cfg(test)]
mod tests;
