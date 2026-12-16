//! 적분·미분 (W2-5).
//!
//! 적분: 적응 Gauss-Kronrod(G7K15), Romberg, tanh-sinh(끝점 특이), 무한 구간 변환(GK), 이중 적분.
//! 미분: 0차는 함수 평가, 1~[`MAX_DERIV_ORDER`] 계는 Ridders 외삽 중심 차분.
//! 피적분 함수는 `FnMut(f64) -> Result<f64>`(오류는 그대로 올라간다). 유한하지 않은 값(NaN·±inf)은 `Domain` 오류,
//! 허용 오차에 못 닿으면 값이 아니라 `NoConvergence`(설계 3.5), 취소는 평가 때마다 확인한다(~1 ms 보다 촘촘함).

use crate::{Cancel, NumError, Result};
use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, PI};

/// 수치 미분 최대 계수 5 [사용자 2026-11-09]. 0차는 함수값 그대로다.
/// 출처: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/derivative_and_prime_operators.html (조회 2026-11-09).
pub const MAX_DERIV_ORDER: usize = 5;

/// 추정 결과: 값, 오차 추정(절댓값), 피적분 함수 호출 수.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub value: f64,
    pub error: f64,
    pub evals: usize,
}

/// 적분법 선택.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// 적응 Gauss-Kronrod G7K15(기본). 무한 구간은 이것만 된다.
    #[default]
    Gk,
    /// Romberg(매끄러운 함수·유한 구간, 끝점 값을 쓰므로 끝점 특이는 불가).
    Romberg,
    /// tanh-sinh(끝점 특이 가능, 끝점은 부르지 않음).
    TanhSinh,
}

/// 적분 옵션. 수렴: 오차 추정 <= max(abs_tol, rel_tol*max(|값|, ∫|f| 추정)) `[사용자 2026-11-20]`(결함 찾기 2026-11-19).
/// 한계: 값이 반올림 잡음뿐인 피적분 함수는 기본 abs_tol 0 에서 수렴 안 됨(`NoConvergence`) — abs_tol(문서 TOL)을 주면 된다(세 방법 공통).
/// ∫|f| 는 같은 표본점에서 얻어 함수 평가가 늘지 않는다(QUADPACK dqk15 의 resabs: Piessens·de Doncker-Kapenga·Überhuber·Kahaner 1983) — 값이 상쇄로 0 에 가까워도 함수 크기에 견줘 판정한다.
#[derive(Clone, Copy)]
pub struct Opts<'a> {
    pub abs_tol: f64,
    pub rel_tol: f64,
    /// 방법별 상한: GK 구간 수(기본 1000), Romberg 반분 횟수(기본 20, 최대 30), tanh-sinh 수준(기본 10, 최대 20). `[사용자 2026-11-09]`(note-0374)
    pub max_iter: Option<usize>,
    pub cancel: Cancel<'a>,
}

impl Default for Opts<'_> {
    /// 기본 상대 허용 오차 1e-10 `[사용자 2026-11-09]`(note-0374: 엄격한 기본, 문서 옵션 TOL 로 바꿈 — 연결은 F1 이후), 절대 허용 오차는 0 `[사용자 2026-11-20]`(함수 크기와 무관한 1e-10 바닥을 없앰 — 사용자가 `abs_tol` 을 주면 그 값이 산다).
    fn default() -> Self {
        Opts { abs_tol: 0.0, rel_tol: 1e-10, max_iter: None, cancel: Cancel::NONE }
    }
}

impl Opts<'_> {
    fn validate(&self) -> Result<()> {
        tol_check(self.abs_tol, self.rel_tol)
    }
    fn ok(&self, err: f64, val: f64, resabs: f64) -> bool {
        err <= self.abs_tol.max(self.rel_tol * val.abs().max(resabs))
    }
}

fn tol_check(abs: f64, rel: f64) -> Result<()> {
    let good = |t: f64| t.is_finite() && t >= 0.0;
    if good(abs) && good(rel) && (abs > 0.0 || rel > 0.0) {
        Ok(())
    } else {
        Err(NumError::Domain("허용 오차는 0 이상의 유한수이고 둘 다 0 일 수 없음".into()))
    }
}

type Fx<'a> = &'a mut dyn FnMut(f64) -> Result<f64>;
/// 안에서 쓰는 피적분 평가: (값, 크기). 크기는 ∫|f| 를 쌓는 데 쓴다 — 보통 함수는 |값|, 이중 적분의 바깥은 안쪽 적분의 ∫|f|.
type Fm<'a> = &'a mut dyn FnMut(f64) -> Result<(f64, f64)>;
/// 추정과 ∫|f| 추정(resabs).
type Full = (Estimate, f64);

fn by_abs<'a>(f: Fx<'a>) -> impl FnMut(f64) -> Result<(f64, f64)> + 'a {
    move |x| f(x).map(|y| (y, y.abs()))
}

fn ev(f: Fm, x: f64, evals: &mut usize) -> Result<(f64, f64)> {
    *evals += 1;
    let (y, m) = f(x)?;
    if y.is_finite() && m.is_finite() {
        Ok((y, m))
    } else {
        Err(NumError::Domain(format!("함수값이 x={x:e} 에서 유한하지 않음")))
    }
}

// ---- Gauss-Kronrod G7K15 ----

// 노드·가중치: QUADPACK dqk15 (Piessens 외, Springer 1983, 공개 netlib https://www.netlib.org/quadpack/dqk15.f),
// 15점 Kronrod 확장은 Kronrod 1965. 시험에서 가중치 합 2·다항식 정확도로 옮겨 적기를 확인한다.
const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_47,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_225,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_18,
    0.140_653_259_715_525_92,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_83,
];
// 7점 Gauss 가중치(노드 XGK[1], XGK[3], XGK[5], 중심).
const WG: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

/// 한 구간의 K15 값과 오차 추정. 오차 보정식은 QUADPACK dqk15 (resasc·resabs 보정).
fn qk15(f: Fm, a: f64, b: f64, evals: &mut usize) -> Result<(f64, f64, f64)> {
    let (c, h) = (0.5 * (a + b), 0.5 * (b - a));
    let (fc, mc) = ev(f, c, evals)?;
    let (mut resg, mut resk) = (fc * WG[3], fc * WGK[7]);
    let mut resabs = WGK[7] * mc;
    let (mut fv1, mut fv2) = ([0.0; 7], [0.0; 7]);
    for j in 0..7 {
        let dx = h * XGK[j];
        let ((f1, m1), (f2, m2)) = (ev(f, c - dx, evals)?, ev(f, c + dx, evals)?);
        (fv1[j], fv2[j]) = (f1, f2);
        resk += WGK[j] * (f1 + f2);
        resabs += WGK[j] * (m1 + m2);
        if j % 2 == 1 {
            resg += WG[j / 2] * (f1 + f2);
        }
    }
    let reskh = 0.5 * resk;
    let mut resasc = WGK[7] * (fc - reskh).abs();
    for j in 0..7 {
        resasc += WGK[j] * ((fv1[j] - reskh).abs() + (fv2[j] - reskh).abs());
    }
    let (result, resabs, resasc) = (resk * h, resabs * h.abs(), resasc * h.abs());
    let mut err = ((resk - resg) * h).abs();
    if resasc != 0.0 && err != 0.0 {
        err = resasc * (200.0 * err / resasc).powf(1.5).min(1.0);
    }
    if resabs > f64::MIN_POSITIVE / (50.0 * f64::EPSILON) {
        err = err.max(50.0 * f64::EPSILON * resabs);
    }
    Ok((result, err, resabs))
}

struct Seg {
    a: f64,
    b: f64,
    val: f64,
    err: f64,
    resabs: f64,
}

/// 전역 적응 G7K15: 오차가 가장 큰 구간을 반으로 가른다(QUADPACK dqag 의 외삽 없는 형태).
pub fn adaptive_gk(f: Fx, a: f64, b: f64, o: &Opts) -> Result<Estimate> {
    gk(&mut by_abs(f), a, b, o).map(|r| r.0)
}

fn gk(f: Fm, a: f64, b: f64, o: &Opts) -> Result<Full> {
    o.validate()?;
    let max = o.max_iter.unwrap_or(1000);
    let mut evals = 0;
    let (val, err, resabs) = qk15(f, a, b, &mut evals)?;
    let mut segs = vec![Seg { a, b, val, err, resabs }];
    loop {
        let (total, err): (f64, f64) = (segs.iter().map(|s| s.val).sum(), segs.iter().map(|s| s.err).sum());
        let resabs: f64 = segs.iter().map(|s| s.resabs).sum();
        if o.ok(err, total, resabs) {
            return Ok((Estimate { value: total, error: err, evals }, resabs));
        }
        let stuck = NumError::NoConvergence { iterations: segs.len(), residual: err };
        if segs.len() >= max {
            return Err(stuck);
        }
        o.cancel.check()?;
        let i = (0..segs.len()).max_by(|&i, &j| segs[i].err.total_cmp(&segs[j].err)).unwrap_or(0);
        let s = segs.swap_remove(i);
        let m = 0.5 * (s.a + s.b);
        if m <= s.a.min(s.b) || m >= s.a.max(s.b) {
            return Err(stuck); // 구간이 부동소수점 간격까지 줄었는데도 못 닿음
        }
        for (lo, hi) in [(s.a, m), (m, s.b)] {
            let (val, err, resabs) = qk15(f, lo, hi, &mut evals)?;
            segs.push(Seg { a: lo, b: hi, val, err, resabs });
        }
    }
}

// ---- Romberg ----

/// Romberg: 사다리꼴 반분 + Richardson 외삽 R(n,j)=R(n,j-1)+(R(n,j-1)-R(n-1,j-1))/(4^j-1)
/// (Romberg 1955; Burden·Faires 『Numerical Analysis』 4.5절). 오차 추정 |R(n,n)-R(n-1,n-1)|.
/// 최소 5행을 채운 뒤에 판정한다(Numerical Recipes qromb 의 K=5 와 같은 취지 — 격자 위에서 우연히 0 이 되는 가짜 수렴 방지).
pub fn romberg(f: Fx, a: f64, b: f64, o: &Opts) -> Result<Estimate> {
    romberg_m(&mut by_abs(f), a, b, o).map(|r| r.0)
}

fn romberg_m(f: Fm, a: f64, b: f64, o: &Opts) -> Result<Full> {
    o.validate()?;
    let max = o.max_iter.unwrap_or(20).min(30); // shortcut: 2^30 점 이상은 의미 없음
    let mut evals = 0;
    let mut h = b - a;
    let ((fa, ma), (fb, mb)) = (ev(f, a, &mut evals)?, ev(f, b, &mut evals)?);
    let mut t = 0.5 * h * (fa + fb);
    let mut t_abs = 0.5 * h.abs() * (ma + mb); // 가장 촘촘한 사다리꼴의 |f| 판 = ∫|f| 추정
    let mut prev = vec![t];
    let mut err = f64::INFINITY;
    for n in 1..=max {
        h *= 0.5;
        let (mut s, mut s_abs) = (0.0, 0.0);
        for k in 0..(1usize << (n - 1)) {
            o.cancel.check()?;
            let (y, m) = ev(f, a + (2 * k + 1) as f64 * h, &mut evals)?;
            (s, s_abs) = (s + y, s_abs + m);
        }
        t = 0.5 * t + h * s;
        t_abs = 0.5 * t_abs + h.abs() * s_abs;
        let mut row = vec![t];
        let mut p4 = 1.0;
        for j in 1..=n {
            p4 *= 4.0;
            row.push(row[j - 1] + (row[j - 1] - prev[j - 1]) / (p4 - 1.0));
        }
        err = (row[n] - prev[n - 1]).abs();
        if n >= 4 && o.ok(err, row[n], t_abs) {
            return Ok((Estimate { value: row[n], error: err, evals }, t_abs));
        }
        prev = row;
    }
    Err(NumError::NoConvergence { iterations: max, residual: err })
}

// ---- tanh-sinh ----

/// tanh-sinh(이중 지수) 구적: x=tanh((π/2)sinh t), 간격 h 를 반씩 줄이며 이전 노드를 재사용
/// (Takahashi·Mori 1974, Publ. RIMS Kyoto Univ. 9:721; Bailey·Jeyabalan·Li 2005, Experimental Math. 14(3):317).
/// 끝점까지의 거리를 δ=1/(1+e^(π sinh t)) 로 따로 구해 a+(b-a)δ·b-(b-a)δ 로 놓고(1-tanh u=2δ, 1/cosh²u=4δ(1-δ)),
/// 끝점과 같아지는 노드는 건너뛴다. 오차 추정은 인접 수준의 차(보수적: 실제 오차는 대략 제곱으로 작다).
/// shortcut: 0 이 아닌 끝점의 거듭제곱 특이(1/√(1-x))는 b-δ 가 반올림되어 ~1e-8 상대 오차에서 막힌다 — 특이점을 0 쪽에 두거나 변수를 옮길 것.
pub fn tanh_sinh(f: Fx, a: f64, b: f64, o: &Opts) -> Result<Estimate> {
    tanh_sinh_m(&mut by_abs(f), a, b, o).map(|r| r.0)
}

fn tanh_sinh_m(f: Fm, a: f64, b: f64, o: &Opts) -> Result<Full> {
    o.validate()?;
    let max = o.max_iter.unwrap_or(10).min(20);
    let (c, half, len) = (0.5 * (a + b), 0.5 * (b - a), b - a);
    let (mut evals, mut sum, mut sum_abs, mut prev, mut err) = (0, 0.0, 0.0, f64::NAN, f64::INFINITY);
    for level in 0..=max {
        let h = 0.5f64.powi(level as i32);
        let (mut k, step) = if level == 0 { (0u64, 1) } else { (1, 2) };
        loop {
            o.cancel.check()?;
            let t = k as f64 * h;
            let delta = 1.0 / (1.0 + (PI * t.sinh()).exp());
            if k > 0 && delta == 0.0 {
                break;
            }
            let w = half * FRAC_PI_2 * t.cosh() * 4.0 * delta * (1.0 - delta);
            let mut add = |x: f64| -> Result<()> {
                let (y, m) = ev(f, x, &mut evals)?;
                (sum, sum_abs) = (sum + w * y, sum_abs + w * m);
                Ok(())
            };
            if k == 0 {
                add(c)?;
            } else {
                let (xr, xl) = (b - len * delta, a + len * delta);
                if xr < b {
                    add(xr)?;
                }
                if xl > a {
                    add(xl)?;
                }
            }
            k += step;
        }
        let cur = h * sum;
        err = (cur - prev).abs();
        let resabs = (h * sum_abs).abs();
        if level >= 3 && o.ok(err, cur, resabs) {
            return Ok((Estimate { value: cur, error: err, evals }, resabs));
        }
        prev = cur;
    }
    Err(NumError::NoConvergence { iterations: max, residual: err })
}

// ---- 공통 진입점 ----

/// ∫_a^b f. a>b 면 부호를 바꾸고, a==b 면 0. 끝이 ±무한이면 변환해서 GK 로 푼다:
/// [a,∞): x=a+(1-t)/t, (-∞,b]: x=b-(1-t)/t, dx=dt/t², t∈(0,1] (QUADPACK dqagi 와 같은 변환),
/// (-∞,∞): ∫_0^∞ (f(x)+f(-x)) dx. 무한 구간에 Romberg·tanh-sinh 를 고르면 `Domain` 오류.
pub fn integrate(f: Fx, a: f64, b: f64, method: Method, o: &Opts) -> Result<Estimate> {
    integrate_m(&mut by_abs(f), a, b, method, o).map(|r| r.0)
}

fn integrate_m(f: Fm, a: f64, b: f64, method: Method, o: &Opts) -> Result<Full> {
    o.validate()?;
    if a.is_nan() || b.is_nan() {
        return Err(NumError::Domain("적분 한계가 NaN".into()));
    }
    if a == b {
        return Ok((Estimate { value: 0.0, error: 0.0, evals: 0 }, 0.0));
    }
    if a > b {
        let (mut r, m) = integrate_m(f, b, a, method, o)?;
        r.value = -r.value;
        return Ok((r, m));
    }
    if a.is_infinite() || b.is_infinite() {
        if method != Method::Gk {
            return Err(NumError::Domain("무한 구간은 GK 법만 지원".into()));
        }
        let mut g = |t: f64| -> Result<(f64, f64)> {
            let x = (1.0 - t) / t;
            let (y, m) = match (a.is_finite(), b.is_finite()) {
                (true, _) => f(a + x)?,
                (_, true) => f(b - x)?,
                _ => {
                    let ((y1, m1), (y2, m2)) = (f(x)?, f(-x)?);
                    (y1 + y2, m1 + m2)
                }
            };
            Ok((y / (t * t), m / (t * t)))
        };
        return gk(&mut g, 0.0, 1.0, o);
    }
    match method {
        Method::Gk => gk(f, a, b, o),
        Method::Romberg => romberg_m(f, a, b, o),
        Method::TanhSinh => tanh_sinh_m(f, a, b, o),
    }
}

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/integral_operator.html (조회 2026-11-09).
/// ∬ f(x,y) dy dx, x∈[x.0,x.1], y∈[y(x).0,y(x).1] (안쪽 한계는 x 의 함수). 안쪽 허용 오차는 바깥의 1/10 `[사용자 2026-11-09]`. 이 비율은 Mathcad 도움말에 없음.
/// 바깥 판정의 함수 크기는 안쪽 값의 절댓값이 아니라 안쪽 적분의 ∫|f| 를 쌓은 ∬|f| 다(안쪽이 상쇄해도 바깥이 잡음에 매달리지 않는다).
/// 오차 추정은 바깥 적분의 것(안쪽 오차는 포함하지 않음), `evals` 는 f 호출 수.
pub fn integrate2(
    f: &mut dyn FnMut(f64, f64) -> Result<f64>,
    x: (f64, f64),
    y: &dyn Fn(f64) -> (f64, f64),
    method: Method,
    o: &Opts,
) -> Result<Estimate> {
    let inner = Opts { abs_tol: o.abs_tol / 10.0, rel_tol: o.rel_tol / 10.0, ..*o };
    let inner_evals = Cell::new(0);
    let mut g = |xv: f64| -> Result<(f64, f64)> {
        let (c, d) = y(xv);
        let (r, resabs) = integrate_m(&mut |yv| f(xv, yv).map(|v| (v, v.abs())), c, d, method, &inner)?;
        inner_evals.set(inner_evals.get() + r.evals);
        Ok((r.value, resabs))
    };
    let (mut r, _) = integrate_m(&mut g, x.0, x.1, method, o)?;
    r.evals = inner_evals.get();
    Ok(r)
}

// ---- 미분 ----

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/derivative_and_prime_operators.html (조회 2026-11-09).
/// 미분 옵션. `h`: 처음 간격(없으면 0.1·max(|x|,1)로 먼저 하고, 실패(취소 제외)하면 0.1·|x| 로 한 번 더 — 0 이나 준정규 수면 안 함) `[사용자 2026-11-20]`(x 크기에 맞춤, 결함 찾기 2026-11-19 1회 반영).
/// 작은 x 에서 0.1·|x| 만 쓰면 f(x±h) 가 반올림으로 같아져 차분 0 을 '수렴'으로 잘못 내므로 옛 간격을 먼저 쓴다. 함수가 이보다 빨리 변하면 직접 준다. 이 기본값은 Mathcad 도움말에 없음.
#[derive(Clone, Copy)]
pub struct DiffOpts<'a> {
    pub h: Option<f64>,
    pub abs_tol: f64,
    pub rel_tol: f64,
    pub cancel: Cancel<'a>,
}

impl Default for DiffOpts<'_> {
    /// 오차 추정이 max(abs, rel·|값|) 를 넘으면 `NoConvergence`. 기본 1e-9 / 1e-6 `[사용자 2026-11-09]`(note-0374: 엄격한 기본, 문서 옵션 TOL 로 바꿈 — 연결은 F1 이후).
    fn default() -> Self {
        DiffOpts { h: None, abs_tol: 1e-9, rel_tol: 1e-6, cancel: Cancel::NONE }
    }
}

fn ev1(f: Fx, x: f64, evals: &mut usize) -> Result<f64> {
    ev(&mut by_abs(f), x, evals).map(|r| r.0)
}

/// n 계 중심 차분 δⁿf/hⁿ, 점은 x+(j-n/2)h(j=0..n), 계수 (-1)^(n-j)·C(n,j).
/// 이 식의 오차는 h 의 짝수 거듭제곱만 있어 h² 외삽이 맞다(Wikipedia 'Finite difference' 중심 차분).
fn central_diff(f: Fx, x: f64, n: usize, h: f64, evals: &mut usize) -> Result<f64> {
    let (mut s, mut c) = (0.0, 1.0);
    for j in 0..=n {
        let sign = if (n - j).is_multiple_of(2) { 1.0 } else { -1.0 };
        s += sign * c * ev1(f, x + (j as f64 - n as f64 / 2.0) * h, evals)?;
        c *= (n - j) as f64 / (j + 1) as f64;
    }
    Ok(s / h.powi(n as i32))
}

/// x 에서의 n 계 도함수(0<=n<=[`MAX_DERIV_ORDER`]), 0차는 함수 평가, 나머지는 Ridders 외삽.
/// Ridders 1982, Adv. Eng. Software 4(2):75; Numerical Recipes 5.7절 dfridr — 간격을 1.4 배씩 줄이며 Neville 식 h² 외삽
/// (CON=1.4, NTAB=10, SAFE=2 는 그 절의 값), 오차 추정은 이웃 외삽값 차의 최솟값. 1 계가 아닌 경우는 위 중심 차분으로 일반화.
pub fn derivative(f: Fx, x: f64, n: usize, o: &DiffOpts) -> Result<Estimate> {
    tol_check(o.abs_tol, o.rel_tol)?;
    if n > MAX_DERIV_ORDER {
        return Err(NumError::Domain(format!("미분 계수는 0..={MAX_DERIV_ORDER}")));
    }
    let h_old = 0.1 * x.abs().max(1.0);
    let first = ridders(f, x, n, o, o.h.unwrap_or(h_old));
    let failed = match &first {
        Err(NumError::Cancelled) => false,
        Err(_) => true,
        Ok(e) => !e.value.is_finite(),
    };
    let small = 0.1 * x.abs();
    if o.h.is_none() && n > 0 && failed && small.is_normal() && small < h_old {
        let second = ridders(f, x, n, o, small);
        // 다시 하는 중의 취소는 처음 오류에 묻히지 않게 그대로 올린다
        if matches!(second, Ok(_) | Err(NumError::Cancelled)) {
            return second;
        }
    }
    first
}

fn ridders(f: Fx, x: f64, n: usize, o: &DiffOpts, h0: f64) -> Result<Estimate> {
    if !x.is_finite() || !h0.is_finite() || h0 <= 0.0 {
        return Err(NumError::Domain("x 는 유한수, 간격은 양수여야 함".into()));
    }
    const CON: f64 = 1.4;
    const NTAB: usize = 10;
    const SAFE: f64 = 2.0;
    let mut evals = 0;
    let mut a = [[0.0f64; NTAB]; NTAB];
    let (mut h, mut err, mut ans) = (h0, f64::INFINITY, f64::NAN);
    o.cancel.check()?;
    if n == 0 {
        return Ok(Estimate { value: ev1(f, x, &mut evals)?, error: 0.0, evals });
    }
    a[0][0] = central_diff(f, x, n, h, &mut evals)?;
    for i in 1..NTAB {
        o.cancel.check()?;
        h /= CON;
        a[0][i] = central_diff(f, x, n, h, &mut evals)?;
        let mut fac = CON * CON;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= CON * CON;
            let errt = (a[j][i] - a[j - 1][i]).abs().max((a[j][i] - a[j - 1][i - 1]).abs());
            if errt <= err {
                (err, ans) = (errt, a[j][i]);
            }
        }
        if (a[i][i] - a[i - 1][i - 1]).abs() >= SAFE * err {
            break; // 오차가 다시 커지기 시작 — 더 줄여도 반올림 잡음만 는다
        }
    }
    if err <= o.abs_tol.max(o.rel_tol * ans.abs()) {
        Ok(Estimate { value: ans, error: err, evals })
    } else {
        Err(NumError::NoConvergence { iterations: evals, residual: err })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    const E: f64 = std::f64::consts::E;
    const EVALS2: usize = 400; // 잰 값 225(바깥 K15 한 번 × 안쪽 K15)의 2배 안쪽

    fn int(m: Method, a: f64, b: f64, f: impl Fn(f64) -> f64) -> Result<Estimate> {
        integrate(&mut |x| Ok(f(x)), a, b, m, &Opts::default())
    }
    fn close(got: f64, want: f64, tol: f64) {
        assert!((got - want).abs() <= tol * want.abs().max(1.0), "{got} != {want}");
    }
    fn tol(t: f64) -> Opts<'static> {
        Opts { abs_tol: t, rel_tol: t, ..Opts::default() }
    }

    #[test]
    fn gk_coefficients_sum_and_exactness() {
        // 가중치 합 = 구간 길이 2, 단일 K15 는 차수 22 이하 다항식에 정확
        let kron: f64 = 2.0 * WGK[..7].iter().sum::<f64>() + WGK[7];
        let gauss: f64 = 2.0 * WG[..3].iter().sum::<f64>() + WG[3];
        close(kron, 2.0, 1e-15);
        close(gauss, 2.0, 1e-15);
        let mut n = 0;
        let (v, _, _) = qk15(&mut |x| Ok((x.powi(22), x.powi(22).abs())), -1.0, 1.0, &mut n).unwrap();
        close(v, 2.0 / 23.0, 1e-14);
        let r = int(Method::Gk, 0.0, 1.0, |x| x.powi(10)).unwrap();
        close(r.value, 1.0 / 11.0, 1e-15);
        assert_eq!(r.evals, 15);
    }

    #[test]
    fn gk_smooth_orientation_and_interior_singularity() {
        close(int(Method::Gk, 0.0, PI, f64::sin).unwrap().value, 2.0, 1e-10);
        close(int(Method::Gk, 0.0, 1.0, f64::exp).unwrap().value, E - 1.0, 1e-10);
        close(int(Method::Gk, 1.0, 0.0, |x| x).unwrap().value, -0.5, 1e-12);
        assert_eq!(int(Method::Gk, 2.0, 2.0, |x| x).unwrap().value, 0.0);
        // ∫_0^1 ln|x-1/3| dx = (1/3)ln(1/3) + (2/3)ln(2/3) - 1 (원시함수 u ln u - u 를 양쪽에 적용)
        let want = (1.0 / 3.0) * (1.0f64 / 3.0).ln() + (2.0 / 3.0) * (2.0f64 / 3.0).ln() - 1.0;
        let r = integrate(&mut |x| Ok((x - 1.0 / 3.0).abs().ln()), 0.0, 1.0, Method::Gk, &tol(1e-8)).unwrap();
        close(r.value, want, 1e-7);
    }

    #[test]
    fn infinite_intervals() {
        close(int(Method::Gk, 0.0, f64::INFINITY, |x| (-x).exp()).unwrap().value, 1.0, 1e-9);
        close(int(Method::Gk, f64::NEG_INFINITY, 0.0, f64::exp).unwrap().value, 1.0, 1e-9);
        close(int(Method::Gk, f64::NEG_INFINITY, f64::INFINITY, |x| 1.0 / (1.0 + x * x)).unwrap().value, PI, 1e-9);
        close(int(Method::Gk, 0.0, f64::INFINITY, |x| (-x * x).exp()).unwrap().value, PI.sqrt() / 2.0, 1e-9);
        close(int(Method::Gk, f64::INFINITY, 0.0, |x| (-x).exp()).unwrap().value, -1.0, 1e-9);
        assert!(matches!(int(Method::Romberg, 0.0, f64::INFINITY, |x| (-x).exp()), Err(NumError::Domain(_))));
        assert!(matches!(int(Method::TanhSinh, 0.0, f64::INFINITY, |x| (-x).exp()), Err(NumError::Domain(_))));
        // 1/x 는 무한 구간에서 발산 — 값으로 나오면 안 된다
        assert!(int(Method::Gk, 1.0, f64::INFINITY, |x| 1.0 / x).is_err());
    }

    #[test]
    fn romberg_cases() {
        close(int(Method::Romberg, 0.0, 1.0, f64::exp).unwrap().value, E - 1.0, 1e-10);
        close(int(Method::Romberg, 0.0, PI, f64::sin).unwrap().value, 2.0, 1e-10);
        // 초기 격자점에서 모두 0 인 함수 — 5행 이전 가짜 수렴 방지
        close(int(Method::Romberg, 0.0, PI, |x| (8.0 * x).sin().powi(2)).unwrap().value, PI / 2.0, 1e-10);
        let o = Opts { max_iter: Some(5), ..Opts::default() };
        let r = romberg(&mut |x| Ok((50.0 * x).sin()), 0.0, 3.0, &o);
        assert!(matches!(r, Err(NumError::NoConvergence { .. })));
        // 끝점 특이는 Romberg 에서 유한성 오류
        assert!(matches!(int(Method::Romberg, 0.0, 1.0, f64::ln), Err(NumError::Domain(_))));
    }

    #[test]
    fn tanh_sinh_endpoint_singularities() {
        close(int(Method::TanhSinh, 0.0, 1.0, f64::ln).unwrap().value, -1.0, 1e-12);
        close(int(Method::TanhSinh, 0.0, 1.0, |x| 1.0 / x.sqrt()).unwrap().value, 2.0, 1e-12);
        close(int(Method::TanhSinh, 0.0, 1.0, |x| x.powf(-0.9)).unwrap().value, 10.0, 1e-9);
        close(int(Method::TanhSinh, 0.0, 1.0, |x| (1.0 - x).ln()).unwrap().value, -1.0, 1e-12);
        close(int(Method::TanhSinh, 2.0, 5.0, |x| x * x).unwrap().value, 39.0, 1e-12);
        // 양끝 1/√ 특이는 0 쪽만 정확하고 1 쪽은 반올림 한계(shortcut 주석)
        let r = tanh_sinh(&mut |x| Ok(1.0 / (x * (1.0 - x)).sqrt()), 0.0, 1.0, &tol(1e-7)).unwrap();
        close(r.value, PI, 1e-7);
    }

    #[test]
    fn tanh_sinh_failures() {
        assert!(matches!(int(Method::TanhSinh, 0.0, 1.0, |_| f64::NAN), Err(NumError::Domain(_))));
        // 1/x 은 적분 불가 → 값으로 나오지 않는다
        assert!(int(Method::TanhSinh, 0.0, 1.0, |x| 1.0 / x).is_err());
        let o = Opts { max_iter: Some(3), ..Opts::default() };
        assert!(matches!(tanh_sinh(&mut |x| Ok((200.0 * x).sin()), 0.0, 1.0, &o), Err(NumError::NoConvergence { .. })));
    }

    #[test]
    fn bad_options_and_errors_propagate() {
        for (abs, rel) in [(0.0, 0.0), (-1.0, 1e-3), (f64::NAN, 1e-3)] {
            let o = Opts { abs_tol: abs, rel_tol: rel, ..Opts::default() };
            assert!(matches!(integrate(&mut |x| Ok(x), 0.0, 1.0, Method::Gk, &o), Err(NumError::Domain(_))));
        }
        assert!(matches!(int(Method::Gk, f64::NAN, 1.0, |x| x), Err(NumError::Domain(_))));
        let r = integrate(&mut |_| Err(NumError::Singular("x".into())), 0.0, 1.0, Method::Gk, &Opts::default());
        assert_eq!(r, Err(NumError::Singular("x".into())));
        // GK 구간 상한을 넘으면 미수렴 오류
        let o = Opts { max_iter: Some(3), ..Opts::default() };
        assert!(matches!(adaptive_gk(&mut |x| Ok((100.0 * x).sin()), 0.0, 10.0, &o), Err(NumError::NoConvergence { .. })));
    }

    #[test]
    fn double_integrals() {
        let o = Opts::default();
        let r = integrate2(&mut |x, y| Ok(x * y), (0.0, 1.0), &|_| (0.0, 1.0), Method::Gk, &o).unwrap();
        close(r.value, 0.25, 1e-10);
        // 안쪽 한계가 x 의 함수: ∫_0^1 ∫_0^x x y dy dx = 1/8
        let r = integrate2(&mut |x, y| Ok(x * y), (0.0, 1.0), &|x| (0.0, x), Method::Gk, &o).unwrap();
        close(r.value, 0.125, 1e-10);
        // 단위원 넓이 = π (바깥 √ 끝점 특이 → tanh-sinh)
        let circle = |x: f64| {
            let s = (1.0 - x * x).sqrt();
            (-s, s)
        };
        let r = integrate2(&mut |_, _| Ok(1.0), (-1.0, 1.0), &circle, Method::TanhSinh, &tol(1e-8)).unwrap();
        close(r.value, PI, 1e-7);
        assert!(r.evals > 0);
    }

    /// limit 번째 호출에서 취소 깃발을 세우는 피적분 함수.
    fn cancelling(limit: usize, flag: &AtomicBool) -> impl FnMut(f64) -> Result<f64> + '_ {
        let mut calls = 0;
        move |x| {
            calls += 1;
            if calls == limit {
                flag.store(true, Ordering::Relaxed);
            }
            Ok((x * 7.0).sin())
        }
    }

    #[test]
    fn cancellation() {
        let flag = AtomicBool::new(false);
        let o = Opts { cancel: Cancel::new(&flag), ..tol(1e-14) };
        for m in [Method::Gk, Method::Romberg, Method::TanhSinh] {
            flag.store(false, Ordering::Relaxed);
            let r = integrate(&mut cancelling(40, &flag), 0.0, 1.0, m, &o);
            assert_eq!(r, Err(NumError::Cancelled), "{m:?}");
        }
        flag.store(false, Ordering::Relaxed);
        let mut calls = 0;
        let r = integrate2(
            &mut |x, y| {
                calls += 1;
                if calls == 100 {
                    flag.store(true, Ordering::Relaxed);
                }
                Ok((x * y * 7.0).sin())
            },
            (0.0, 1.0),
            &|_| (0.0, 1.0),
            Method::Gk,
            &o,
        );
        assert_eq!(r, Err(NumError::Cancelled));
        let d = derivative(&mut |x| Ok(x.sin()), 1.0, 1, &DiffOpts { cancel: Cancel::new(&flag), ..DiffOpts::default() });
        assert_eq!(d, Err(NumError::Cancelled));
    }

    #[test]
    fn derivative_orders_against_analytic() {
        let d = |f: fn(f64) -> f64, x: f64, n: usize| derivative(&mut |t| Ok(f(t)), x, n, &DiffOpts::default());
        close(d(f64::sin, 1.0, 1).unwrap().value, 1.0f64.cos(), 1e-9);
        // sin 의 n 계 도함수 = sin(x + nπ/2)
        for n in 1..=5 {
            let want = (0.7 + n as f64 * FRAC_PI_2).sin();
            close(d(f64::sin, 0.7, n).unwrap().value, want, 1e-5);
        }
        close(d(f64::exp, 0.5, 4).unwrap().value, 0.5f64.exp(), 1e-6);
        // x^3 at 2: 12, 12, 6, 0
        let cube = |x: f64| x * x * x;
        close(d(cube, 2.0, 1).unwrap().value, 12.0, 1e-9);
        close(d(cube, 2.0, 2).unwrap().value, 12.0, 1e-8);
        close(d(cube, 2.0, 3).unwrap().value, 6.0, 1e-7);
        assert!(d(cube, 2.0, 4).unwrap().value.abs() < 1e-6);
        assert!(d(f64::sin, 0.0, 2).unwrap().value.abs() < 1e-9);
    }

    #[test]
    fn mathcad_help_derivative_orders() {
        let d = DiffOpts::default();
        // 손 계산: d^0(x^3)/dx^0 = x^3, x=2에서 8. 0차도 같은 평가·취소 검사를 거친다.
        let r = derivative(&mut |x| Ok(x.powi(3)), 2.0, 0, &d).unwrap();
        assert_eq!(r.value, 8.0);
        assert_eq!((r.error, r.evals), (0.0, 1));
        // 손 계산: d^5(x^5)/dx^5 = 5! = 120. 6차는 도움말 상한 밖이다.
        close(derivative(&mut |x| Ok(x.powi(5)), 0.0, 5, &d).unwrap().value, 120.0, 1e-9);
        assert!(matches!(derivative(&mut |_| panic!("6차는 평가하면 안 됨"), 0.0, 6, &d), Err(NumError::Domain(_))));
        assert!(matches!(derivative(&mut |_| Ok(f64::INFINITY), 0.0, 0, &d), Err(NumError::Domain(_))));
        let flag = AtomicBool::new(true);
        let d = DiffOpts { cancel: Cancel::new(&flag), ..d };
        assert_eq!(derivative(&mut |_| panic!("취소 후 평가하면 안 됨"), 0.0, 0, &d), Err(NumError::Cancelled));
    }

    #[test]
    fn derivative_boundaries() {
        let sin = |t: f64| Ok(t.sin());
        let d = DiffOpts::default();
        assert!(matches!(derivative(&mut |t| sin(t), 1.0, MAX_DERIV_ORDER + 1, &d), Err(NumError::Domain(_))));
        assert!(matches!(derivative(&mut |t| sin(t), f64::NAN, 1, &d), Err(NumError::Domain(_))));
        assert!(matches!(derivative(&mut |t| sin(t), 1.0, 1, &DiffOpts { h: Some(0.0), ..d }), Err(NumError::Domain(_))));
        // 계단 함수의 점프 위: 차분 몫이 간격에 반비례해 발산 → 미수렴이어야 한다
        let step = derivative(&mut |t| Ok(if t < 0.0 { 0.0 } else { 1.0 }), 0.0, 1, &d);
        assert!(matches!(step, Err(NumError::NoConvergence { .. })), "{step:?}");
        // n=2 의 중심 점이 특이점 x=0 → 유한하지 않아 Domain
        assert!(matches!(derivative(&mut |t| Ok(1.0 / t), 0.0, 2, &d), Err(NumError::Domain(_))));
    }

    #[test]
    fn derivative_default_step_scales_with_x() {
        let d = DiffOpts::default();
        // 처음 간격 0.1·|x| — x=1e-6 에서 √x 의 1 계는 1/(2√x)=500
        let r = derivative(&mut |t| Ok(t.sqrt()), 1e-6, 1, &d).unwrap();
        assert!((r.value - 500.0).abs() <= 500.0 * 1e-6, "{r:?}");
        // x=0 은 간격 0.1 로 되돌아간다
        close(derivative(&mut |t| Ok(t.sin()), 0.0, 1, &d).unwrap().value, 1.0, 1e-9);
        // 큰 x 는 0.1·|x| 그대로 — 첫 중심 차분 점이 x±0.05·|x|
        let mut first = Vec::new();
        let _ = derivative(
            &mut |t| {
                first.push(t);
                Ok(t)
            },
            1e3,
            1,
            &d,
        );
        assert_eq!((first[0], first[1]), (950.0, 1050.0));
    }

    #[test]
    fn tolerance_relative_to_function_size() {
        let scale = 1e-14;
        for m in [Method::Gk, Method::TanhSinh, Method::Romberg] {
            let sq = m == Method::Romberg; // Romberg 는 끝점 값을 쓰므로 매끄러운 x²
            let want = scale * if sq { 1.0 / 3.0 } else { 2.0 / 3.0 };
            let r = int(m, 0.0, 1.0, |x| scale * if sq { x * x } else { x.sqrt() }).unwrap();
            assert!((r.value - want).abs() <= want * 1e-8, "{m:?} {r:?}");
        }
        // 상쇄: ∫_0^2π sin = 0 — |값| 이 아니라 ∫|f| 에 견줘 수렴한다
        for m in [Method::Gk, Method::TanhSinh, Method::Romberg] {
            let r = int(m, 0.0, 2.0 * PI, f64::sin).unwrap();
            assert!(r.value.abs() <= 1e-9, "{m:?} {r:?}");
            let r = int(m, 0.0, 1.0, |_| 0.0).unwrap();
            assert_eq!(r.value, 0.0, "{m:?}");
        }
        // 사용자가 준 abs_tol 은 그대로 산다: 느슨한 쪽이 이긴다 → 첫 K15 에서 끝
        let o = Opts { abs_tol: 1e-6, ..Opts::default() };
        let r = integrate(&mut |x| Ok(1e-9 * x.sqrt()), 0.0, 1.0, Method::Gk, &o).unwrap();
        assert_eq!(r.evals, 15);
        assert_eq!(Opts::default().abs_tol, 0.0);
    }

    #[test]
    fn derivative_old_step_first_then_small_x_fallback() {
        let d = |f: fn(f64) -> f64, x: f64, n: usize| derivative(&mut |t| Ok(f(t)), x, n, &DiffOpts::default());
        // 작은 x 에서도 옛 간격(0.1·max(|x|,1))으로 풀리던 입력은 그대로 — 0.1·|x| 만 쓰면 차분이 반올림에 묻혀 0 이 된다
        close(d(f64::exp, 1e-300, 1).unwrap().value, 1.0, 1e-6);
        close(d(f64::cos, 1e-8, 1).unwrap().value, -1e-8, 1e-6);
        close(d(f64::exp, 1e-100, 2).unwrap().value, 1.0, 1e-6);
        // |x|<1 의 고차 미분도 옛 간격으로 수렴
        type Case = (fn(f64) -> f64, f64, usize, f64); // (함수, x, 계수, 기대값)
        let cases: [Case; 7] = [
            (f64::exp, 0.05, 5, 0.05f64.exp()),
            (f64::exp, 0.1, 5, 0.1f64.exp()),
            (f64::exp, 0.01, 4, 0.01f64.exp()),
            (f64::sin, 0.02, 4, 0.02f64.sin()),
            (f64::exp, 1e-3, 3, 1e-3f64.exp()),
            (|x| 1.0 + x * x, 1e-4, 2, 2.0),
            (f64::exp, 1e-4, 2, 1e-4f64.exp()),
        ];
        for (f, x, n, want) in cases {
            let r = d(f, x, n).unwrap_or_else(|e| panic!("x={x} n={n}: {e:?}"));
            assert!((r.value - want).abs() <= 1e-5 * want.abs(), "x={x} n={n}: {} != {want}", r.value);
        }
        // 옛 간격이 x-h<0 로 정의역을 넘으면 0.1·|x| 로 한 번 더: ln'(0.05) = 20
        close(d(f64::ln, 0.05, 1).unwrap().value, 20.0, 1e-6);
        // h 를 직접 주면 다시 하지 않는다
        let o = DiffOpts { h: Some(0.1), ..DiffOpts::default() };
        assert!(derivative(&mut |t| Ok(t.sqrt()), 1e-6, 1, &o).is_err());
        // 취소는 다시 하지 않고 그대로 올린다
        let flag = AtomicBool::new(true);
        let o = DiffOpts { cancel: Cancel::new(&flag), ..DiffOpts::default() };
        assert_eq!(derivative(&mut |_| panic!("취소 후 평가하면 안 됨"), 0.05, 1, &o), Err(NumError::Cancelled));
    }

    #[test]
    fn noise_only_integrand_needs_abs_tol_and_double_integral_uses_abs_size() {
        // 값이 반올림 잡음뿐인 함수: 기본 abs_tol 0 에서는 수렴하지 않고, abs_tol 을 주면 수렴한다
        let noise = |x: f64| x.sin().powi(2) + x.cos().powi(2) - 1.0;
        let loose = Opts { abs_tol: 1e-12, ..Opts::default() };
        for m in [Method::Gk, Method::TanhSinh, Method::Romberg] {
            assert!(matches!(int(m, 0.0, 3.0, noise), Err(NumError::NoConvergence { .. })), "{m:?}");
            let r = integrate(&mut |x| Ok(noise(x)), 0.0, 3.0, m, &loose).unwrap();
            assert!(r.value.abs() <= 1e-12, "{m:?} {r:?}");
        }
        // ∬ x·sin(y), y∈[0,2π] — 바깥 크기는 ∬|f| 라 첫 추정에서 끝난다(안쪽 값 |·| 만 쓰면 잡음에 매달려 NoConvergence)
        let r = integrate2(&mut |x, y| Ok(x * y.sin()), (0.0, 1.0), &|_| (0.0, 2.0 * PI), Method::Gk, &Opts::default()).unwrap();
        assert!(r.value.abs() <= 1e-9 && r.evals <= EVALS2, "{r:?}");
    }
}
