//! 신호 (W2-8): FFT·역 FFT(rustfft)·필터(이동 평균·FIR·IIR)·웨이블릿(Haar·Daubechies-4 직접).
//! 함수 이름은 features.md 7절 변환·필터 행(FFT/DFT·웨이블릿)을 따른다.
//!
//! FFT 규약 `[사용자 2026-11-09]`(note-0374, Mathcad 도움말에 맞춤): Mathcad 현행 `dft`/`idft` 와 같다 —
//! 정방향 `X[k] = Σ_j x[j]·e^{−2πi jk/N}` 은 비례 없음(지수 음수), 역방향 `x[j] = (1/N) Σ_k X[k]·e^{+2πi jk/N}`(지수 양수)
//! (Mathcad 도움말 "Discrete Fourier Transform of Data", 정방향 비례 1·지수 음수, 역방향 1/m·지수 양수;
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/dft_and_dftr_of_data.html, 조회 2026-11-09).
//! 이것이 [`FftNorm::Backward`](기본)이며 NumPy·FFTW 와도 같고 `ifft(fft(x)) == x`.
//! 실수열용 `dftr`/`idftr` 의 크기 규약(길이 r 짝수 → L=⌊r/2⌋+1, 역은 r=2(L−1))은 [`dftr`]·[`idftr`] 가 따른다.
//! 폐기된 Mathcad `fft`/`cfft` 는 정방향 1/√m·지수 부호가 달라 쓰지 않고, 1/√N 대칭 크기만 [`FftNorm::Ortho`] 로 남긴다.
//! 길이 제한: 폐기 `fft` 는 2 의 거듭제곱만, 현행 `dft` 는 제한 없음 — 여기도 제한 없음.

use crate::{Cancel, NumError, Result};
use faer::c64;
use rustfft::FftPlanner;

/// FFT 정규화. [`FftNorm::Backward`] 가 기본(정방향 비례 없음·역방향 1/N), [`FftNorm::Ortho`] 는 양쪽 1/√N.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FftNorm {
    #[default]
    Backward,
    Ortho,
}

fn transform(x: &[c64], inverse: bool, norm: FftNorm) -> Result<Vec<c64>> {
    if x.is_empty() {
        return Err(NumError::Domain("FFT 입력이 비어 있다".into()));
    }
    if x.iter().any(|v| !v.re.is_finite() || !v.im.is_finite()) {
        return Err(NumError::Domain(
            "FFT 입력에 유한하지 않은 값이 있다".into(),
        ));
    }
    let n = x.len();
    let mut buf = x.to_vec();
    let mut planner = FftPlanner::<f64>::new();
    let plan = if inverse {
        planner.plan_fft_inverse(n)
    } else {
        planner.plan_fft_forward(n)
    };
    plan.process(&mut buf); // rustfft 는 어느 방향이든 비례하지 않는다.
    let scale = match (norm, inverse) {
        (FftNorm::Backward, false) => 1.0,
        (FftNorm::Backward, true) => 1.0 / n as f64,
        (FftNorm::Ortho, _) => 1.0 / (n as f64).sqrt(),
    };
    if scale != 1.0 {
        buf.iter_mut().for_each(|v| *v *= scale);
    }
    Ok(buf)
}

/// 정방향 FFT (길이 임의, 2의 거듭제곱이 아니어도 된다).
pub fn fft(x: &[c64], norm: FftNorm) -> Result<Vec<c64>> {
    transform(x, false, norm)
}

/// 역방향 FFT. 같은 `norm` 을 주면 `ifft(fft(x)) == x`.
pub fn ifft(x: &[c64], norm: FftNorm) -> Result<Vec<c64>> {
    transform(x, true, norm)
}

/// Mathcad `dftr`: 길이 r(짝수) 실수열 → 앞쪽 L=⌊r/2⌋+1 개 스펙트럼(나머지는 켤레 대칭이라 버린다).
/// r 이 홀수이면 `Domain`("number of rows must be a multiple of 2", 같은 도움말 쪽).
pub fn dftr(x: &[f64]) -> Result<Vec<c64>> {
    if !x.len().is_multiple_of(2) {
        return Err(NumError::Domain(format!("dftr: 길이는 짝수여야 한다(받은 {})", x.len())));
    }
    let mut f = fft_real(x, FftNorm::Backward)?;
    f.truncate(x.len() / 2 + 1);
    Ok(f)
}

/// Mathcad `idftr`: `dftr` 출력(길이 L ≥ 2) → 길이 r=2(L−1) 실수열. 뒤쪽은 켤레 대칭으로 채운다.
pub fn idftr(z: &[c64]) -> Result<Vec<f64>> {
    if z.len() < 2 {
        return Err(NumError::Domain("idftr: 입력은 2 개 이상".into()));
    }
    let mut full = z.to_vec();
    full.extend(z[1..z.len() - 1].iter().rev().map(|v| c64::new(v.re, -v.im)));
    Ok(ifft(&full, FftNorm::Backward)?.iter().map(|v| v.re).collect())
}

/// 실수열의 FFT. 전체 N 개 스펙트럼을 돌려준다(켤레 대칭 `X[N−k] = conj X[k]` 를 그대로 둔다). Mathcad `dftr` 와 달리 N 이 홀수여도 된다.
pub fn fft_real(x: &[f64], norm: FftNorm) -> Result<Vec<c64>> {
    fft(
        &x.iter().map(|&v| c64::new(v, 0.0)).collect::<Vec<_>>(),
        norm,
    )
}

/// 이동 평균. 창 길이 w 의 "valid" 방식: 출력 길이 `n − w + 1`, `out[i] = mean(x[i..i+w])`.
pub fn moving_average(x: &[f64], window: usize) -> Result<Vec<f64>> {
    if window == 0 || window > x.len() {
        return Err(NumError::Domain(format!(
            "창 길이 {window} 는 1 이상 입력 길이 {} 이하여야 한다",
            x.len()
        )));
    }
    // 합을 밀어 옮기면 O(n) 이지만 오차가 쌓이므로 창마다 합한다(O(n·w), 시험용 규모에서 충분).
    // shortcut: 매우 큰 n·w 에서는 느리다, 그때 Kahan 합 + 밀어 옮기기로 바꾼다.
    Ok(x.windows(window)
        .map(|w| w.iter().sum::<f64>() / window as f64)
        .collect())
}

/// FIR 필터(직접형): `y[n] = Σ_k h[k]·x[n−k]`, 처음 상태 0, 출력 길이 = 입력 길이.
pub fn fir_filter(x: &[f64], h: &[f64], cancel: Cancel<'_>) -> Result<Vec<f64>> {
    if h.is_empty() {
        return Err(NumError::Domain("FIR 계수가 비어 있다".into()));
    }
    let mut y = Vec::with_capacity(x.len());
    for n in 0..x.len() {
        cancel.check()?;
        y.push((0..h.len().min(n + 1)).map(|k| h[k] * x[n - k]).sum());
    }
    Ok(y)
}

/// IIR 필터(직접형 I, MATLAB `filter`·SciPy `lfilter` 와 같은 차분 방정식, 처음 상태 0):
/// `a[0]·y[n] = Σ_k b[k]·x[n−k] − Σ_{k≥1} a[k]·y[n−k]`. `a[0]` 이 0 이면 오류.
/// 1차 저역 통과(지수 평활) α: `b=[α]`, `a=[1, −(1−α)]`.
pub fn iir_filter(x: &[f64], b: &[f64], a: &[f64], cancel: Cancel<'_>) -> Result<Vec<f64>> {
    if b.is_empty() || a.is_empty() || a[0] == 0.0 || !a[0].is_finite() {
        return Err(NumError::Domain(
            "b 는 비어 있지 않아야 하고 a[0] 은 0 이 아닌 유한수여야 한다".into(),
        ));
    }
    let mut y: Vec<f64> = Vec::with_capacity(x.len());
    for n in 0..x.len() {
        cancel.check()?;
        let ff: f64 = (0..b.len().min(n + 1)).map(|k| b[k] * x[n - k]).sum();
        let fb: f64 = (1..a.len().min(n + 1)).map(|k| a[k] * y[n - k]).sum();
        y.push((ff - fb) / a[0]);
    }
    if y.iter().any(|v| !v.is_finite()) {
        return Err(NumError::NoConvergence {
            iterations: x.len(),
            residual: f64::INFINITY,
        }); // 불안정 필터가 발산
    }
    Ok(y)
}

/// 웨이블릿 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wavelet {
    Haar,
    /// Daubechies 4 점(차수 2, 소멸 모멘트 2).
    Db4,
}

impl Wavelet {
    /// 저역 필터 h. Haar: [1,1]/√2. Db4: [(1+√3), (3+√3), (3−√3), (1−√3)]/(4√2)
    /// (Daubechies, "Orthonormal bases of compactly supported wavelets", CPAM 41 (1988) 909–996; 표 1 의 값과 같다).
    fn lowpass(self) -> Vec<f64> {
        let r2 = std::f64::consts::SQRT_2;
        match self {
            Wavelet::Haar => vec![1.0 / r2, 1.0 / r2],
            Wavelet::Db4 => {
                let s3 = 3.0_f64.sqrt();
                [1.0 + s3, 3.0 + s3, 3.0 - s3, 1.0 - s3]
                    .iter()
                    .map(|c| c / (4.0 * r2))
                    .collect()
            }
        }
    }

    /// 고역 필터 g[k] = (−1)^k h[L−1−k] (직교 거울 필터).
    fn highpass(self) -> Vec<f64> {
        let h = self.lowpass();
        let l = h.len();
        (0..l)
            .map(|k| {
                if k % 2 == 0 {
                    h[l - 1 - k]
                } else {
                    -h[l - 1 - k]
                }
            })
            .collect()
    }

    /// 한 단계에 필요한 최소 길이(필터 길이; 주기 연장이 겹치지 않으려면 그 이상).
    fn min_len(self) -> usize {
        self.lowpass().len()
    }
}

fn check_wavelet_len(n: usize, w: Wavelet) -> Result<()> {
    if n < w.min_len() || !n.is_multiple_of(2) {
        return Err(NumError::Domain(format!(
            "웨이블릿 단계 길이는 짝수이고 {} 이상이어야 한다: {n}",
            w.min_len()
        )));
    }
    Ok(())
}

/// 한 단계 이산 웨이블릿 변환(주기 경계): `(근사 s, 세부 d)`, 각 길이 N/2.
/// `s[i] = Σ_k h[k] x[(2i+k) mod N]`, `d[i] = Σ_k g[k] x[(2i+k) mod N]`.
pub fn dwt(x: &[f64], w: Wavelet) -> Result<(Vec<f64>, Vec<f64>)> {
    check_wavelet_len(x.len(), w)?;
    let (h, g, n) = (w.lowpass(), w.highpass(), x.len());
    let step = |f: &[f64]| {
        (0..n / 2)
            .map(|i| {
                f.iter()
                    .enumerate()
                    .map(|(k, c)| c * x[(2 * i + k) % n])
                    .sum()
            })
            .collect()
    };
    Ok((step(&h), step(&g)))
}

/// [`dwt`] 의 역변환(전치 = 역, 직교). 길이 N/2 둘을 받아 길이 N 을 돌려준다.
pub fn idwt(s: &[f64], d: &[f64], w: Wavelet) -> Result<Vec<f64>> {
    if s.len() != d.len() {
        return Err(NumError::Domain("근사와 세부의 길이가 다르다".into()));
    }
    let n = 2 * s.len();
    check_wavelet_len(n, w)?;
    let (h, g) = (w.lowpass(), w.highpass());
    let mut x = vec![0.0; n];
    for i in 0..s.len() {
        for k in 0..h.len() {
            x[(2 * i + k) % n] += h[k] * s[i] + g[k] * d[i];
        }
    }
    Ok(x)
}

/// 피라미드 각 단계의 길이(큰 쪽부터). 길이는 2의 거듭제곱이고 필터 길이 이상이어야 한다.
fn levels(n: usize, w: Wavelet) -> Result<Vec<usize>> {
    if n == 0 || !n.is_power_of_two() {
        return Err(NumError::Domain(format!(
            "길이는 2의 거듭제곱이어야 한다: {n}"
        )));
    }
    check_wavelet_len(n, w)?;
    Ok(std::iter::successors(Some(n), |l| Some(l / 2))
        .take_while(|&l| l >= w.min_len())
        .collect())
}

/// 전체 피라미드 변환 `wave`: 길이는 2의 거듭제곱. 결과는 `[가장 거친 근사…, 거친 세부…, …, 가장 고운 세부]`
/// (Numerical Recipes 13.10 `wt1` 와 같은 배치). 근사 길이가 필터 길이 미만이 되기 전까지 반복(Haar 는 1개, Db4 는 2개까지).
pub fn wave(x: &[f64], w: Wavelet) -> Result<Vec<f64>> {
    let mut out = x.to_vec();
    for len in levels(x.len(), w)? {
        let (s, d) = dwt(&out[..len], w)?;
        out[..len / 2].copy_from_slice(&s);
        out[len / 2..len].copy_from_slice(&d);
    }
    Ok(out)
}

/// [`wave`] 의 역변환 `iwave`.
pub fn iwave(c: &[f64], w: Wavelet) -> Result<Vec<f64>> {
    let mut out = c.to_vec();
    for len in levels(c.len(), w)?.into_iter().rev() {
        let x = idwt(&out[..len / 2], &out[len / 2..len], w)?;
        out[..len].copy_from_slice(&x);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} ≠ {b}");
    }

    fn cclose(a: c64, re: f64, im: f64) {
        assert!(
            (a.re - re).abs() < 1e-12 && (a.im - im).abs() < 1e-12,
            "{a} ≠ {re}+{im}i"
        );
    }

    #[test]
    fn fft_hand_values() {
        // DFT([1,2,3,4]) = [10, −2+2i, −2, −2−2i] (정의 e^{−2πi jk/N} 로 손 계산).
        let f = fft_real(&[1.0, 2.0, 3.0, 4.0], FftNorm::Backward).unwrap();
        cclose(f[0], 10.0, 0.0);
        cclose(f[1], -2.0, 2.0);
        cclose(f[2], -2.0, 0.0);
        cclose(f[3], -2.0, -2.0);
        // 임펄스 → 모두 1
        for v in fft_real(&[1.0, 0.0, 0.0, 0.0, 0.0], FftNorm::Backward).unwrap() {
            cclose(v, 1.0, 0.0);
        }
    }

    #[test]
    fn dftr_idftr_mathcad_sizes() {
        // 손 계산: DFT([1,2,3,4]) = [10, −2+2i, −2, −2−2i] → dftr 은 L=⌊4/2⌋+1=3 개(Mathcad dftr 크기 규약).
        let z = dftr(&[1.0, 2.0, 3.0, 4.0]).unwrap();
        assert_eq!(z.len(), 3);
        cclose(z[0], 10.0, 0.0);
        cclose(z[1], -2.0, 2.0);
        cclose(z[2], -2.0, 0.0);
        let x = idftr(&z).unwrap(); // r=2(L−1)=4, 원래 열로 돌아온다.
        assert_eq!(x.len(), 4);
        for (a, b) in x.iter().zip([1.0, 2.0, 3.0, 4.0]) {
            close(*a, b, 1e-12);
        }
        assert!(matches!(dftr(&[1.0, 2.0, 3.0]), Err(NumError::Domain(_))));
        assert!(matches!(idftr(&z[..1]), Err(NumError::Domain(_))));
    }

    #[test]
    fn fft_roundtrip_and_ortho_parseval() {
        let x: Vec<c64> = [0.5, -1.0, 2.0, 0.25, 3.0, -0.75]
            .iter()
            .map(|&v| c64::new(v, 0.5 * v))
            .collect(); // 길이 6(비 2의 거듭제곱)
        for norm in [FftNorm::Backward, FftNorm::Ortho] {
            let back = ifft(&fft(&x, norm).unwrap(), norm).unwrap();
            for (a, b) in x.iter().zip(&back) {
                cclose(*b, a.re, a.im);
            }
        }
        let e = |v: &[c64]| v.iter().map(|c| c.norm_sqr()).sum::<f64>();
        close(e(&fft(&x, FftNorm::Ortho).unwrap()), e(&x), 1e-12); // 유니터리 → 에너지 보존
    }

    #[test]
    fn fft_bad_input() {
        assert!(matches!(
            fft(&[], FftNorm::Backward),
            Err(NumError::Domain(_))
        ));
        assert!(matches!(
            ifft(&[c64::new(f64::NAN, 0.0)], FftNorm::Backward),
            Err(NumError::Domain(_))
        ));
    }

    #[test]
    fn moving_average_hand_values() {
        assert_eq!(
            moving_average(&[1.0, 2.0, 3.0, 4.0], 2).unwrap(),
            vec![1.5, 2.5, 3.5]
        );
        assert_eq!(moving_average(&[5.0], 1).unwrap(), vec![5.0]);
        assert!(moving_average(&[1.0], 0).is_err());
        assert!(moving_average(&[1.0, 2.0], 3).is_err());
    }

    #[test]
    fn fir_impulse_response_is_coefficients() {
        let y = fir_filter(&[1.0, 0.0, 0.0, 0.0], &[0.5, 0.3, 0.2], Cancel::NONE).unwrap();
        assert_eq!(y, vec![0.5, 0.3, 0.2, 0.0]);
        // 계단 입력: 누적합 0.5, 0.8, 1.0, 1.0
        let s = fir_filter(&[1.0; 4], &[0.5, 0.3, 0.2], Cancel::NONE).unwrap();
        for (a, b) in s.iter().zip([0.5, 0.8, 1.0, 1.0]) {
            close(*a, b, 1e-15);
        }
        assert!(fir_filter(&[1.0], &[], Cancel::NONE).is_err());
        assert_eq!(
            fir_filter(&[], &[1.0], Cancel::NONE).unwrap(),
            Vec::<f64>::new()
        );
    }

    #[test]
    fn iir_first_order_impulse_response() {
        // b=[0.5], a=[1,−0.5] → h[n] = 0.5·0.5^n.
        let y = iir_filter(&[1.0, 0.0, 0.0, 0.0], &[0.5], &[1.0, -0.5], Cancel::NONE).unwrap();
        for (a, b) in y.iter().zip([0.5, 0.25, 0.125, 0.0625]) {
            close(*a, b, 1e-15);
        }
        assert!(iir_filter(&[1.0], &[1.0], &[0.0], Cancel::NONE).is_err());
        // 불안정(극 2) 필터가 발산하면 오류
        let big = vec![1.0; 2000];
        assert!(iir_filter(&big, &[1.0], &[1.0, -2.0], Cancel::NONE).is_err());
    }

    #[test]
    fn filters_cancelled() {
        let flag = AtomicBool::new(true);
        let c = Cancel::new(&flag);
        assert_eq!(fir_filter(&[1.0, 2.0], &[1.0], c), Err(NumError::Cancelled));
        assert_eq!(
            iir_filter(&[1.0, 2.0], &[1.0], &[1.0], c),
            Err(NumError::Cancelled)
        );
    }

    #[test]
    fn haar_hand_values() {
        let r2 = std::f64::consts::SQRT_2;
        let (s, d) = dwt(&[1.0, 3.0], Wavelet::Haar).unwrap();
        close(s[0], 4.0 / r2, 1e-15); // (1+3)/√2
        close(d[0], -2.0 / r2, 1e-15); // (1−3)/√2
        // 전체 피라미드 [1,3,5,7]: 1단계 s=[4,12]/√2, d=[−2,−2]/√2; 2단계 s=(4+12)/2=8, d=(4−12)/2=−4.
        let c = wave(&[1.0, 3.0, 5.0, 7.0], Wavelet::Haar).unwrap();
        for (a, b) in c.iter().zip([8.0, -4.0, -2.0 / r2, -2.0 / r2]) {
            close(*a, b, 1e-14);
        }
    }

    #[test]
    fn db4_properties() {
        // 상수열: 세부 0, 근사 = √2·c (Σh = √2). 선형 증가열: 소멸 모멘트 2 라서 감김이 없는 세부 d[0..2] 가 0.
        let (s, d) = dwt(&[3.0; 8], Wavelet::Db4).unwrap();
        s.iter()
            .for_each(|v| close(*v, 3.0 * std::f64::consts::SQRT_2, 1e-14));
        d.iter().for_each(|v| close(*v, 0.0, 1e-14));
        let ramp: Vec<f64> = (0..8).map(f64::from).collect();
        let (_, d) = dwt(&ramp, Wavelet::Db4).unwrap();
        (0..3).for_each(|i| close(d[i], 0.0, 1e-13));
        assert!(d[3].abs() > 1.0); // 끝에서 주기 연장으로 감긴 부분은 0 이 아니다
        // 임펄스 x=[1,0,…]: s[0]=h0, d[0]=g0=h3.
        let mut e = vec![0.0; 8];
        e[0] = 1.0;
        let (s, d) = dwt(&e, Wavelet::Db4).unwrap();
        let (r3, c) = (3.0_f64.sqrt(), 4.0 * std::f64::consts::SQRT_2);
        close(s[0], (1.0 + r3) / c, 1e-15);
        close(d[0], (1.0 - r3) / c, 1e-15);
    }

    #[test]
    fn wavelet_roundtrip_and_energy() {
        let x = [
            0.3, -1.2, 4.0, 2.5, -0.7, 0.0, 1.9, 3.3, -2.2, 0.8, 1.1, -0.4, 5.0, 2.0, -3.0, 0.6,
        ];
        for w in [Wavelet::Haar, Wavelet::Db4] {
            let c = wave(&x, w).unwrap();
            let e = |v: &[f64]| v.iter().map(|a| a * a).sum::<f64>();
            close(e(&c), e(&x), 1e-11); // 직교 변환은 에너지 보존
            for (a, b) in iwave(&c, w).unwrap().iter().zip(&x) {
                close(*a, *b, 1e-12);
            }
            let (s, d) = dwt(&x, w).unwrap();
            for (a, b) in idwt(&s, &d, w).unwrap().iter().zip(&x) {
                close(*a, *b, 1e-12);
            }
        }
    }

    #[test]
    fn wavelet_bad_input() {
        assert!(dwt(&[1.0, 2.0, 3.0], Wavelet::Haar).is_err()); // 홀수
        assert!(dwt(&[1.0, 2.0], Wavelet::Db4).is_err()); // Db4 는 4 이상
        assert!(wave(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], Wavelet::Haar).is_err()); // 2의 거듭제곱 아님
        assert!(wave(&[], Wavelet::Haar).is_err());
        assert!(idwt(&[1.0], &[1.0, 2.0], Wavelet::Haar).is_err());
    }
}
