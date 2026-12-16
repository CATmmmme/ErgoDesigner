//! 영상 함수(P5-IM1): 색 변환·필터·에지만(계획 W4-12, 사용자 2026-11-03 범위).
//!
//! 영상 = `Mat<f64>` 한 장. 회색조는 화소 하나가 한 원소(0~255). 색 영상은 Mathcad 포장 행렬처럼 R·G·B 세 판을 가로로 이은
//! `rows × 3n` 행렬(`augment(R, G, B)`)이다.
//! 출처: Mathcad 도움말 'Image Color Functions'·'Converting Images or Colors: RGB and HLS/HSV'(입력은 0~255 실수, HSV 의 H 는 도,
//! S·V 는 0~255 — 예제 RGB(255,0,0)→HSV(0,255,255)), 'Convolution Edge Finders'(외곽 한 겹은 커널이 덮지 못해 처리하지 않음).
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_image_processing.html
//! 가장자리 규칙: 필터는 가장자리 복제, 에지 검출기는 외곽 0 `[사용자 2026-11-09]`.

use crate::{Cancel, NumError, Result};
use faer::Mat;

fn check(m: &Mat<f64>) -> Result<()> {
    if m.nrows() == 0 || m.ncols() == 0 {
        return Err(NumError::Domain("빈 영상".into()));
    }
    Ok(())
}

/// 색 영상 검사: 비지 않고 열이 3의 배수이며 모든 값이 0~255 실수. 판 하나의 열 수를 돌려준다.
fn check_color(m: &Mat<f64>) -> Result<usize> {
    check(m)?;
    if !m.ncols().is_multiple_of(3) {
        return Err(NumError::Domain(format!("색 영상의 열 수는 3의 배수여야 합니다(R·G·B 가로 이음): {}", m.ncols())));
    }
    for j in 0..m.ncols() {
        for i in 0..m.nrows() {
            if !(0.0..=255.0).contains(&m[(i, j)]) {
                return Err(NumError::Domain("화소 값은 0~255 여야 합니다".into()));
            }
        }
    }
    Ok(m.ncols() / 3)
}

/// 색 → 회색조: ITU-R BT.601 휘도 `Y = 0.299 R + 0.587 G + 0.114 B` `[사용자 2026-11-09]`(Mathcad 도움말에 식 없음, 가장 널리 쓰는 공개 식).
pub fn rgb_to_gray(m: &Mat<f64>) -> Result<Mat<f64>> {
    let n = check_color(m)?;
    Ok(Mat::from_fn(m.nrows(), n, |i, j| 0.299 * m[(i, j)] + 0.587 * m[(i, n + j)] + 0.114 * m[(i, 2 * n + j)]))
}

/// 회색조 → 색: R=G=B=회색값 `[사용자 2026-11-09]`(Mathcad 는 색 팔레트를 더 받는다 — 팔레트는 미구현).
pub fn gray_to_rgb(m: &Mat<f64>) -> Result<Mat<f64>> {
    check(m)?;
    let n = m.ncols();
    Ok(Mat::from_fn(m.nrows(), 3 * n, |i, j| m[(i, j % n)]))
}

/// RGB → HSV. H 는 도(0 이상 360 미만), S·V 는 0~255. 식: Smith(1978) 육각뿔 모형, Foley et al., Computer Graphics 13.3.
pub fn rgb_to_hsv(m: &Mat<f64>) -> Result<Mat<f64>> {
    let n = check_color(m)?;
    let mut out = Mat::<f64>::zeros(m.nrows(), m.ncols());
    for i in 0..m.nrows() {
        for j in 0..n {
            let (r, g, b) = (m[(i, j)] / 255.0, m[(i, n + j)] / 255.0, m[(i, 2 * n + j)] / 255.0);
            let (max, min) = (r.max(g).max(b), r.min(g).min(b));
            let d = max - min;
            let h = if d == 0.0 {
                0.0
            } else if max == r {
                60.0 * ((g - b) / d).rem_euclid(6.0)
            } else if max == g {
                60.0 * ((b - r) / d + 2.0)
            } else {
                60.0 * ((r - g) / d + 4.0)
            };
            out[(i, j)] = h;
            out[(i, n + j)] = if max == 0.0 { 0.0 } else { d / max * 255.0 };
            out[(i, 2 * n + j)] = max * 255.0;
        }
    }
    Ok(out)
}

/// HSV → RGB(위 [`rgb_to_hsv`] 의 역). H 는 도 — 360 이상·음수는 한 바퀴로 접는다. S·V 는 0~255.
pub fn hsv_to_rgb(m: &Mat<f64>) -> Result<Mat<f64>> {
    check(m)?;
    if !m.ncols().is_multiple_of(3) {
        return Err(NumError::Domain(format!("색 영상의 열 수는 3의 배수여야 합니다: {}", m.ncols())));
    }
    let n = m.ncols() / 3;
    let mut out = Mat::<f64>::zeros(m.nrows(), m.ncols());
    for i in 0..m.nrows() {
        for j in 0..n {
            let (h, s, v) = (m[(i, j)], m[(i, n + j)], m[(i, 2 * n + j)]);
            if !h.is_finite() || !(0.0..=255.0).contains(&s) || !(0.0..=255.0).contains(&v) {
                return Err(NumError::Domain("S·V 는 0~255, H 는 유한한 도여야 합니다".into()));
            }
            let (s, v) = (s / 255.0, v / 255.0);
            let hp = h.rem_euclid(360.0) / 60.0;
            let c = v * s;
            let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
            let (r, g, b) = match hp as u32 {
                0 => (c, x, 0.0),
                1 => (x, c, 0.0),
                2 => (0.0, c, x),
                3 => (0.0, x, c),
                4 => (x, 0.0, c),
                _ => (c, 0.0, x),
            };
            let mm = v - c;
            out[(i, j)] = (r + mm) * 255.0;
            out[(i, n + j)] = (g + mm) * 255.0;
            out[(i, 2 * n + j)] = (b + mm) * 255.0;
        }
    }
    Ok(out)
}

/// 가장자리 복제 색인.
fn clamp(i: isize, n: usize) -> usize {
    i.clamp(0, n as isize - 1) as usize
}

/// 가우스 필터: σ(화소) → 반경 `ceil(3σ)` 의 정규화한 1차원 가우스 커널을 가로·세로로 분리 적용. σ=0 이면 그대로.
pub fn gaussian_filter(m: &Mat<f64>, sigma: f64, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    check(m)?;
    if !sigma.is_finite() || !(0.0..=1000.0).contains(&sigma) {
        return Err(NumError::Domain("σ 는 0 이상 1000 이하여야 합니다".into()));
    }
    if sigma == 0.0 {
        return Ok(m.clone());
    }
    let r = (3.0 * sigma).ceil() as isize;
    let mut k: Vec<f64> = (-r..=r).map(|t| (-((t * t) as f64) / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f64 = k.iter().sum();
    k.iter_mut().for_each(|w| *w /= sum);
    let (rows, cols) = (m.nrows(), m.ncols());
    let mut tmp = Mat::<f64>::zeros(rows, cols);
    for i in 0..rows {
        cancel.check()?;
        for j in 0..cols {
            tmp[(i, j)] = (-r..=r).zip(&k).map(|(t, w)| w * m[(i, clamp(j as isize + t, cols))]).sum();
        }
    }
    let mut out = Mat::<f64>::zeros(rows, cols);
    for i in 0..rows {
        cancel.check()?;
        for j in 0..cols {
            out[(i, j)] = (-r..=r).zip(&k).map(|(t, w)| w * tmp[(clamp(i as isize + t, rows), j)]).sum();
        }
    }
    Ok(out)
}

/// 중앙값 필터: `k × k`(홀수) 창의 중앙값, 가장자리 복제.
pub fn median_filter(m: &Mat<f64>, k: usize, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    check(m)?;
    if k.is_multiple_of(2) || k > 501 {
        return Err(NumError::Domain("창 크기는 501 이하의 홀수여야 합니다".into()));
    }
    let (rows, cols, r) = (m.nrows(), m.ncols(), (k / 2) as isize);
    let mut win = Vec::with_capacity(k * k);
    let mut out = Mat::<f64>::zeros(rows, cols);
    for i in 0..rows {
        cancel.check()?;
        for j in 0..cols {
            win.clear();
            for di in -r..=r {
                for dj in -r..=r {
                    win.push(m[(clamp(i as isize + di, rows), clamp(j as isize + dj, cols))]);
                }
            }
            win.sort_by(f64::total_cmp);
            out[(i, j)] = win[win.len() / 2];
        }
    }
    Ok(out)
}

type Kernel = [[f64; 3]; 3];

/// 3×3 커널 한 쌍으로 가로·세로 기울기. 외곽 한 겹은 0.
fn gradient(m: &Mat<f64>, kx: &Kernel, ky: &Kernel, cancel: Cancel<'_>) -> Result<(Mat<f64>, Mat<f64>)> {
    check(m)?;
    let (rows, cols) = (m.nrows(), m.ncols());
    let (mut gx, mut gy) = (Mat::<f64>::zeros(rows, cols), Mat::<f64>::zeros(rows, cols));
    for i in 1..rows.saturating_sub(1) {
        cancel.check()?;
        for j in 1..cols.saturating_sub(1) {
            let (mut sx, mut sy) = (0.0, 0.0);
            for a in 0..3 {
                for b in 0..3 {
                    let p = m[(i + a - 1, j + b - 1)];
                    sx += kx[a][b] * p;
                    sy += ky[a][b] * p;
                }
            }
            gx[(i, j)] = sx;
            gy[(i, j)] = sy;
        }
    }
    Ok((gx, gy))
}

fn magnitude(gx: &Mat<f64>, gy: &Mat<f64>) -> Mat<f64> {
    Mat::from_fn(gx.nrows(), gx.ncols(), |i, j| gx[(i, j)].hypot(gy[(i, j)]))
}

const SOBEL_X: Kernel = [[-1.0, 0.0, 1.0], [-2.0, 0.0, 2.0], [-1.0, 0.0, 1.0]];
const SOBEL_Y: Kernel = [[-1.0, -2.0, -1.0], [0.0, 0.0, 0.0], [1.0, 2.0, 1.0]];
const PREWITT_X: Kernel = [[-1.0, 0.0, 1.0], [-1.0, 0.0, 1.0], [-1.0, 0.0, 1.0]];
const PREWITT_Y: Kernel = [[-1.0, -1.0, -1.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];

/// Sobel 에지: 기울기 크기 `√(gx²+gy²)`, 외곽 0. 커널은 Gonzalez & Woods, Digital Image Processing, 10.2.
pub fn sobel(m: &Mat<f64>, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    let (gx, gy) = gradient(m, &SOBEL_X, &SOBEL_Y, cancel)?;
    Ok(magnitude(&gx, &gy))
}

/// Prewitt 에지: 기울기 크기, 외곽 0. 커널은 Gonzalez & Woods 10.2.
pub fn prewitt(m: &Mat<f64>, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    let (gx, gy) = gradient(m, &PREWITT_X, &PREWITT_Y, cancel)?;
    Ok(magnitude(&gx, &gy))
}

/// Roberts 교차 에지: 2×2 대각 차분 `√((p(i,j)−p(i+1,j+1))² + (p(i,j+1)−p(i+1,j))²)`, 마지막 행·열은 0.
pub fn roberts(m: &Mat<f64>, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    check(m)?;
    let (rows, cols) = (m.nrows(), m.ncols());
    let mut out = Mat::<f64>::zeros(rows, cols);
    for i in 0..rows - 1 {
        cancel.check()?;
        for j in 0..cols - 1 {
            out[(i, j)] = (m[(i, j)] - m[(i + 1, j + 1)]).hypot(m[(i, j + 1)] - m[(i + 1, j)]);
        }
    }
    Ok(out)
}

/// Canny 에지(Canny 1986): ① σ 가우스(σ=0 이면 생략) ② Sobel 기울기 ③ 기울기 방향(0·45·90·135°) 비최대 억제
/// ④ 이중 문턱 `low ≤ high` 와 8-이웃 이력 잇기. 결과 255(에지)·0. 문턱은 Sobel 기울기 크기 기준 `[사용자 2026-11-09]`.
pub fn canny(m: &Mat<f64>, sigma: f64, low: f64, high: f64, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    if !(low.is_finite() && high.is_finite()) || low < 0.0 || low > high {
        return Err(NumError::Domain("문턱은 0 ≤ low ≤ high 여야 합니다".into()));
    }
    let g = gaussian_filter(m, sigma, cancel)?;
    let (gx, gy) = gradient(&g, &SOBEL_X, &SOBEL_Y, cancel)?;
    let mag = magnitude(&gx, &gy);
    let (rows, cols) = (mag.nrows(), mag.ncols());
    // 비최대 억제: 기울기 방향 앞쪽(>)·뒤쪽(>=) 이웃보다 작으면 지운다(같은 값 둘은 한 줄로 남김).
    let tan22 = (std::f64::consts::PI / 8.0).tan();
    let mut thin = Mat::<f64>::zeros(rows, cols);
    for i in 1..rows.saturating_sub(1) {
        cancel.check()?;
        for j in 1..cols.saturating_sub(1) {
            let (x, y) = (gx[(i, j)], gy[(i, j)]);
            let (ax, ay) = (x.abs(), y.abs());
            let (di, dj): (isize, isize) = if ay <= tan22 * ax {
                (0, 1)
            } else if ax <= tan22 * ay {
                (1, 0)
            } else {
                (if y > 0.0 { 1 } else { -1 }, if x > 0.0 { 1 } else { -1 })
            };
            let at = |s: isize| mag[((i as isize + s * di) as usize, (j as isize + s * dj) as usize)];
            if mag[(i, j)] >= at(-1) && mag[(i, j)] > at(1) {
                thin[(i, j)] = mag[(i, j)];
            }
        }
    }
    // 이력 잇기: high 이상에서 시작해 low 이상인 8-이웃을 따라간다.
    let mut out = Mat::<f64>::zeros(rows, cols);
    let mut stack = Vec::new();
    for i in 0..rows {
        for j in 0..cols {
            if thin[(i, j)] > 0.0 && thin[(i, j)] >= high && out[(i, j)] == 0.0 {
                out[(i, j)] = 255.0;
                stack.push((i, j));
                while let Some((pi, pj)) = stack.pop() {
                    cancel.check()?;
                    for qi in pi.saturating_sub(1)..=(pi + 1).min(rows - 1) {
                        for qj in pj.saturating_sub(1)..=(pj + 1).min(cols - 1) {
                            if out[(qi, qj)] == 0.0 && thin[(qi, qj)] > 0.0 && thin[(qi, qj)] >= low {
                                out[(qi, qj)] = 255.0;
                                stack.push((qi, qj));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mat(rows: usize, cols: usize, v: &[f64]) -> Mat<f64> {
        Mat::from_fn(rows, cols, |i, j| v[i * cols + j])
    }
    fn row(m: &Mat<f64>, i: usize) -> Vec<f64> {
        (0..m.ncols()).map(|j| m[(i, j)]).collect()
    }
    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} != {b}");
    }
    const NO: Cancel<'static> = Cancel::NONE;

    #[test]
    fn golden_hsv_primaries() {
        // Mathcad 도움말 'Example: HLS and HSV Color Systems': 빨강 (255,0,0)→(0,255,255), 초록→(120,255,255), 파랑→(240,255,255).
        // 가로 이음 R|G|B 한 줄에 화소 세 개(빨·초·파).
        let rgb = mat(1, 9, &[255.0, 0.0, 0.0, 0.0, 255.0, 0.0, 0.0, 0.0, 255.0]);
        let hsv = rgb_to_hsv(&rgb).unwrap();
        assert_eq!(row(&hsv, 0), vec![0.0, 120.0, 240.0, 255.0, 255.0, 255.0, 255.0, 255.0, 255.0]);
        assert_eq!(row(&hsv_to_rgb(&hsv).unwrap(), 0), row(&rgb, 0));
    }

    #[test]
    fn golden_hsv_wikipedia_values() {
        // Wikipedia 'HSL and HSV' 색 표: #BFBF00 → H=60°, S=100%, V=75%; 회색 #808080 → H=0, S=0, V=50%; 남색 #000080 → H=240°, S=100%, V=50%.
        // 화소 셋: (191,191,0), (128,128,128), (0,0,128). 가로 이음 R=[191,128,0] G=[191,128,0] B=[0,128,128].
        let rgb = mat(1, 9, &[191.0, 128.0, 0.0, 191.0, 128.0, 0.0, 0.0, 128.0, 128.0]);
        let hsv = rgb_to_hsv(&rgb).unwrap();
        assert_eq!(row(&hsv, 0), vec![60.0, 0.0, 240.0, 255.0, 0.0, 255.0, 191.0, 128.0, 128.0]);
    }

    #[test]
    fn golden_gray_bt601() {
        // ITU-R BT.601: Y = 0.299R + 0.587G + 0.114B. 흰 255, 빨강 76.245, 초록 149.685, 파랑 29.07.
        let rgb = mat(1, 12, &[255.0, 255.0, 0.0, 0.0, 255.0, 0.0, 255.0, 0.0, 255.0, 0.0, 0.0, 255.0]);
        let g = rgb_to_gray(&rgb).unwrap();
        assert_eq!(g.ncols(), 4);
        for (j, y) in [255.0, 76.245, 149.685, 29.07].into_iter().enumerate() {
            close(g[(0, j)], y, 1e-9);
        }
        let back = gray_to_rgb(&g).unwrap();
        assert_eq!(back.ncols(), 12);
        assert_eq!((back[(0, 1)], back[(0, 5)], back[(0, 9)]), (g[(0, 1)], g[(0, 1)], g[(0, 1)]));
    }

    #[test]
    fn regression_hsv_round_trip_grid() {
        let vals = [0.0, 1.0, 37.0, 128.0, 200.0, 254.0, 255.0];
        let mut v = vec![];
        for &r in &vals {
            for &g in &vals {
                for &b in &vals {
                    v.push((r, g, b));
                }
            }
        }
        let n = v.len();
        let rgb = Mat::from_fn(1, 3 * n, |_, j| {
            let (r, g, b) = v[j % n];
            [r, g, b][j / n]
        });
        let back = hsv_to_rgb(&rgb_to_hsv(&rgb).unwrap()).unwrap();
        for j in 0..3 * n {
            close(back[(0, j)], rgb[(0, j)], 1e-9);
        }
    }

    #[test]
    fn edge_color_errors() {
        let empty = Mat::<f64>::zeros(0, 0);
        assert!(matches!(rgb_to_gray(&empty), Err(NumError::Domain(_))));
        assert!(matches!(sobel(&empty, NO), Err(NumError::Domain(_))));
        assert!(matches!(gaussian_filter(&empty, 1.0, NO), Err(NumError::Domain(_))));
        let two = mat(1, 2, &[1.0, 2.0]); // 채널 수 불일치: 열이 3의 배수가 아님
        assert!(matches!(rgb_to_hsv(&two), Err(NumError::Domain(_))));
        assert!(matches!(hsv_to_rgb(&two), Err(NumError::Domain(_))));
        assert!(matches!(rgb_to_gray(&mat(1, 3, &[0.0, 256.0, 0.0])), Err(NumError::Domain(_))));
        assert!(matches!(median_filter(&two, 2, NO), Err(NumError::Domain(_))));
        assert!(matches!(gaussian_filter(&two, -1.0, NO), Err(NumError::Domain(_))));
        assert!(matches!(canny(&two, 0.0, 5.0, 1.0, NO), Err(NumError::Domain(_))));
    }

    #[test]
    fn golden_gaussian_impulse_and_constant() {
        // 상수 영상은 그대로(커널 합 1). 점 하나는 커널 외적: σ=1, 반경 3 → 가운데 값 = (1/Σw)², 오른쪽 이웃 = w1·w0/Σw².
        let c = Mat::from_fn(5, 5, |_, _| 7.0);
        let f = gaussian_filter(&c, 1.0, NO).unwrap();
        for i in 0..5 {
            for j in 0..5 {
                close(f[(i, j)], 7.0, 1e-12);
            }
        }
        let mut imp = Mat::<f64>::zeros(9, 9);
        imp[(4, 4)] = 1.0;
        let f = gaussian_filter(&imp, 1.0, NO).unwrap();
        let w: Vec<f64> = (-3..=3).map(|t: i32| (-f64::from(t * t) / 2.0).exp()).collect();
        let s: f64 = w.iter().sum();
        close(f[(4, 4)], (1.0 / s) * (1.0 / s), 1e-15);
        close(f[(4, 5)], (w[4] / s) * (1.0 / s), 1e-15);
        let total: f64 = (0..9).flat_map(|i| (0..9).map(move |j| (i, j))).map(|(i, j)| f[(i, j)]).sum();
        close(total, 1.0, 1e-12);
    }

    #[test]
    fn golden_median_removes_salt_and_pepper() {
        // 3×3 창 손계산: 가운데 255 하나는 이웃 여덟 값(10) 때문에 10, 가장자리 복제로 모서리도 10.
        let mut m = Mat::from_fn(3, 3, |_, _| 10.0);
        m[(1, 1)] = 255.0;
        let f = median_filter(&m, 3, NO).unwrap();
        for i in 0..3 {
            for j in 0..3 {
                assert_eq!(f[(i, j)], 10.0);
            }
        }
        // 5×5, 값 1..25 행 우선. 가운데 (2,2)=13 의 창 {7,8,9,12,13,14,17,18,19} 중앙값 13.
        let m = Mat::from_fn(5, 5, |i, j| (i * 5 + j + 1) as f64);
        let f = median_filter(&m, 3, NO).unwrap();
        assert_eq!(f[(2, 2)], 13.0);
        // 모서리 (0,0): 복제 창 {1,1,2, 1,1,2, 6,6,7} 정렬 {1,1,1,1,2,2,6,6,7} 의 다섯째 = 2.
        assert_eq!(f[(0, 0)], 2.0);
        // 창 1 은 그대로.
        assert_eq!(median_filter(&m, 1, NO).unwrap(), m);
    }

    #[test]
    fn golden_sobel_step_edge() {
        // 5×5, 열 0~2 는 0, 열 3~4 는 100. 안쪽 행: gx = 100·(1+2+1) = 400 이 열 2·3 에서, 외곽은 0.
        let m = Mat::from_fn(5, 5, |_, j| if j >= 3 { 100.0 } else { 0.0 });
        let e = sobel(&m, NO).unwrap();
        for i in 0..5 {
            assert_eq!(row(&e, i), if (1..4).contains(&i) { vec![0.0, 0.0, 400.0, 400.0, 0.0] } else { vec![0.0; 5] });
        }
        // Prewitt 는 가중이 1·1·1 이라 300.
        assert_eq!(row(&prewitt(&m, NO).unwrap(), 2), vec![0.0, 0.0, 300.0, 300.0, 0.0]);
        // 가로 경계는 gy 로 같은 크기.
        let mt = Mat::from_fn(5, 5, |i, _| if i >= 3 { 100.0 } else { 0.0 });
        let et = sobel(&mt, NO).unwrap();
        assert_eq!((et[(2, 2)], et[(3, 2)], et[(1, 2)]), (400.0, 400.0, 0.0));
        // 대각 경계 (i+j)≥4 → 100, 중심 (2,2): 오른쪽 열 {100,100,100}·{1,2,1}=400, 왼쪽 열 {0,0,100}·{1,2,1}=100 → gx=300;
        // 위 행 {0,0,100}·{1,2,1}=100, 아래 행 {100,100,100}·{1,2,1}=400 → gy=300.
        let d = Mat::from_fn(5, 5, |i, j| if i + j >= 4 { 100.0 } else { 0.0 });
        close(sobel(&d, NO).unwrap()[(2, 2)], 300.0_f64.hypot(300.0), 1e-9);
    }

    #[test]
    fn golden_roberts() {
        let m = mat(2, 3, &[1.0, 2.0, 4.0, 8.0, 16.0, 32.0]);
        let e = roberts(&m, NO).unwrap();
        // (0,0): (1−16, 2−8) → √(225+36); (0,1): (2−32, 4−16) → √(900+144); 마지막 행·열 0.
        close(e[(0, 0)], 261.0_f64.sqrt(), 1e-12);
        close(e[(0, 1)], 1044.0_f64.sqrt(), 1e-12);
        assert_eq!((e[(0, 2)], e[(1, 0)], e[(1, 1)]), (0.0, 0.0, 0.0));
    }

    #[test]
    fn golden_canny_step_edge() {
        // 위 Sobel 단계 영상, σ=0: 크기 400 이 열 2·3 에 같은 값 → 비최대 억제가 한 줄(열 3)만 남김.
        let m = Mat::from_fn(5, 5, |_, j| if j >= 3 { 100.0 } else { 0.0 });
        let e = canny(&m, 0.0, 100.0, 200.0, NO).unwrap();
        for i in 0..5 {
            assert_eq!(row(&e, i), if (1..4).contains(&i) { vec![0.0, 0.0, 0.0, 255.0, 0.0] } else { vec![0.0; 5] });
        }
        let none = canny(&m, 0.0, 500.0, 600.0, NO).unwrap();
        assert!((0..5).all(|i| row(&none, i) == vec![0.0; 5]));
    }

    #[test]
    fn canny_hysteresis_links_weak_to_strong() {
        // 열 3 단차가 위쪽은 100(기울기 400), 아래쪽은 40(기울기 160): 문턱 high=300 만으로는 위쪽만, low=100 이면 이어서 아래쪽도 산다.
        let m = Mat::from_fn(8, 5, |i, j| if j >= 3 { if i >= 4 { 40.0 } else { 100.0 } } else { 0.0 });
        let count = |e: &Mat<f64>| (0..8).map(|i| row(e, i).iter().filter(|&&v| v == 255.0).count()).sum::<usize>();
        let strong_only = canny(&m, 0.0, 300.0, 300.0, NO).unwrap();
        let linked = canny(&m, 0.0, 100.0, 300.0, NO).unwrap();
        assert!(count(&linked) > count(&strong_only), "{} {}", count(&linked), count(&strong_only));
        assert_eq!(linked[(1, 3)], 255.0);
        assert_eq!(linked[(6, 3)], 255.0);
        assert_eq!(strong_only[(6, 3)], 0.0);
    }

    #[test]
    fn cancel_stops_filters() {
        use std::sync::atomic::AtomicBool;
        let flag = AtomicBool::new(true);
        let c = Cancel::new(&flag);
        let m = Mat::from_fn(4, 4, |i, j| (i + j) as f64);
        assert_eq!(gaussian_filter(&m, 1.0, c), Err(NumError::Cancelled));
        assert_eq!(median_filter(&m, 3, c), Err(NumError::Cancelled));
        assert_eq!(sobel(&m, c), Err(NumError::Cancelled));
        assert_eq!(roberts(&m, c), Err(NumError::Cancelled));
    }
}
