use crate::{
    Value, matrix,
    value::{error, numeric, unit_result},
};
use num_complex::Complex64;
use pad_units::Meta;

pub(crate) fn known(name: &str) -> bool {
    matches!(
        name,
        "asin"
            | "acos"
            | "atan"
            | "atan2"
            | "sinh"
            | "cosh"
            | "tanh"
            | "asinh"
            | "acosh"
            | "atanh"
            | "cot"
            | "sec"
            | "csc"
            | "sign"
            | "floor"
            | "ceil"
            | "round"
            | "trunc"
            | "Floor"
            | "Ceil"
            | "Round"
            | "Trunc"
            | "mod"
            | "min"
            | "max"
            | "Re"
            | "Im"
            | "arg"
            | "concat"
            | "strlen"
            | "substr"
            | "rows"
            | "cols"
            | "length"
            | "last"
            | "identity"
            | "erf"
            | "erfc"
            | "median"
            | "variance"
            | "pvariance"
            | "stdev"
            | "pstdev"
    )
}

pub(crate) fn call(
    work: &crate::value::Work<'_>,
    name: &str,
    args: &[Value],
    origin: &Value,
) -> Result<Value, Value> {
    match (name, args) {
        (
            "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "asinh" | "acosh" | "atanh"
            | "cot" | "sec" | "csc",
            [a],
        ) => {
            // 무차원 입력, 역함수는 복소 주가지. 반환 각도는 rad(무차원).
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverse_trigonometric_functions.html
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/trigonometric_functions.html
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/hyperbolic_functions.html
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverse_hyperbolic_functions.html
            map_numeric(work, a, false, &|a| {
                let z = a.dimensionless()?;
                let real_domain = match name {
                    "asin" | "acos" => z.re.abs() <= 1.0,
                    "acosh" => z.re >= 1.0,
                    "atanh" => z.re.abs() < 1.0,
                    _ => true,
                };
                let v = if z.im == 0.0 && real_domain {
                    Complex64::new(
                        match name {
                            "asin" => z.re.asin(),
                            "acos" => z.re.acos(),
                            "atan" => z.re.atan(),
                            "sinh" => z.re.sinh(),
                            "cosh" => z.re.cosh(),
                            "tanh" => z.re.tanh(),
                            "asinh" => z.re.asinh(),
                            "acosh" => z.re.acosh(),
                            "atanh" => z.re.atanh(),
                            "cot" => 1.0 / z.re.tan(),
                            "sec" => 1.0 / z.re.cos(),
                            _ => 1.0 / z.re.sin(),
                        },
                        0.0,
                    )
                } else {
                    match name {
                        "asin" => z.asin(),
                        "acos" => z.acos(),
                        "atan" => z.atan(),
                        "sinh" => z.sinh(),
                        "cosh" => z.cosh(),
                        "tanh" => z.tanh(),
                        "asinh" => z.asinh(),
                        "acosh" => z.acosh(),
                        "atanh" => z.atanh(),
                        _ => {
                            if z.norm() > 1e12 {
                                return Err(error(
                                    "domain_error",
                                    "삼각함수 인자의 크기가 10^12를 넘습니다",
                                ));
                            }
                            let denominator = match name {
                                "cot" => z.tan(),
                                "sec" => z.cos(),
                                _ => z.sin(),
                            };
                            if denominator == Complex64::new(0.0, 0.0) {
                                return Err(error("domain_error", "삼각함수의 극점입니다"));
                            }
                            Complex64::new(1.0, 0.0) / denominator
                        }
                    }
                };
                if matches!(name, "cot" | "sec" | "csc") {
                    crate::builtin::pole(z, v)?;
                }
                Ok(numeric(v, Meta::default()))
            })
        }
        ("atan2", [a, b]) => {
            // Rust의 (y,x)와 달리 PTC는 (x,y), 호환 단위, 범위 (-π,π].
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/polar_angles.html
            let (x, xm) = a.real()?;
            let (y, ym) = b.real()?;
            unit_result(xm.compare(&ym))?;
            if x == 0.0 && y == 0.0 {
                return Err(error("domain_error", "atan2(0, 0)은 정의되지 않습니다"));
            }
            Ok(Value::number(principal_angle(Complex64::new(x, y))))
        }
        ("sign", [a]) => {
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/sign_functions.html
            map_numeric(work, a, false, &|a| {
                let (x, _) = a.real()?;
                Ok(Value::number(if x == 0.0 {
                    0.0
                } else if x > 0.0 {
                    1.0
                } else {
                    -1.0
                }))
            })
        }
        ("floor" | "ceil" | "trunc", [a]) => rounding(work, name, a, None),
        ("round", [a]) => rounding(work, name, a, None),
        ("round", [a, n]) => rounding(work, name, a, Some(n)),
        ("Floor" | "Ceil" | "Round" | "Trunc", [a, y]) => {
            // 소문자는 무차원, 대문자는 호환 단위의 배수. 복소수는 성분별 처리.
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/truncation_and_rounding_functions.html
            zip_vectors(work, a, y, &|a, y| {
                let (z, meta) = a.scalar()?;
                let (step, ym) = y.real()?;
                unit_result(meta.compare(&ym))?;
                if step == 0.0 {
                    return Err(error("domain_error", "반올림 배수는 0일 수 없습니다"));
                }
                let component = |v: f64| match name {
                    "Floor" => (v / step.abs()).floor() * step.abs(),
                    "Ceil" => (v / step.abs()).ceil() * step.abs(),
                    "Round" => round_multiple(v, step.abs()),
                    _ => (v / step).trunc() * step,
                };
                Ok(numeric(
                    Complex64::new(component(z.re), component(z.im)),
                    meta,
                ))
            })
        }
        ("mod", [a, b]) => {
            // 결과 부호는 제수 아닌 피제수 x의 부호다.
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/gcd_lcm_and_mod.html
            let (x, xm) = a.real()?;
            let (y, ym) = b.real()?;
            unit_result(xm.compare(&ym))?;
            if y == 0.0 {
                return Err(error("division_by_zero", "mod의 제수는 0일 수 없습니다"));
            }
            Ok(numeric(Complex64::new(x % y, 0.0), xm))
        }
        ("min" | "max", [_, ..]) => extrema(work, name, args),
        ("median" | "variance" | "pvariance" | "stdev" | "pstdev", [_, ..]) => {
            statistics(work, name, args)
        }
        ("erf" | "erfc", [a]) => {
            // 실수 무차원 스칼라·벡터, 복소 인자는 지원하지 않는다. 알고리즘과 오차는 `erf_series`·`erfc_fraction` 주석.
            // 인자 무차원: PTC https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/error_function_and_complementary_error_function.html (검색 요약으로만 확인)
            map_numeric(work, a, false, &|a| {
                let x = a.real_number()?;
                Ok(Value::number(if name == "erf" { erf(x) } else { erfc(x) }))
            })
        }
        ("Re" | "Im" | "arg", [a]) => {
            // Re·Im은 행렬도 허용, arg는 스칼라·벡터, 범위 (-π,π].
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/complex_number_functions.html
            map_numeric(work, a, name != "arg", &|a| {
                let (z, meta) = a.scalar()?;
                Ok(match name {
                    "Re" => numeric(Complex64::new(z.re, 0.0), meta),
                    "Im" => numeric(Complex64::new(z.im, 0.0), meta),
                    _ => Value::number(principal_angle(z)),
                })
            })
        }
        // 기본 문자열 인덱스는 ORIGIN과 독립인 0. 문서 옵션이 없는 P1은 이 기본값을 쓴다.
        // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/string_functions.html
        ("concat", [_, _, ..]) => {
            let mut out = String::new();
            let size = args.iter().try_fold(0_usize, |n, a| {
                n.checked_add(string(a)?.len())
                    .filter(|n| *n <= crate::value::MAX_STRING_BYTES)
                    .ok_or_else(crate::value::resource_limit)
            })?;
            out.try_reserve_exact(size)
                .map_err(|_| crate::value::resource_limit())?;
            for a in args {
                push_text(work, &mut out, string(a)?)?;
            }
            Ok(Value::Str(out.into()))
        }
        ("strlen", [a]) => {
            let mut count = 0_usize;
            for _ in string(a)?.chars() {
                work.tick()?;
                count += 1;
            }
            Ok(Value::number(count as f64))
        }
        ("substr", [a, m, n]) => {
            let text = string(a)?;
            let start = nonnegative_integer(m)?;
            let count = nonnegative_integer(n)?;
            let end = start
                .checked_add(count)
                .ok_or_else(|| error("index_error", "부분 문자열이 원문 범위를 넘습니다"))?;
            let mut len = 0;
            let (mut begin_byte, mut end_byte) = (None, None);
            for (i, (byte, _)) in text
                .char_indices()
                .chain(std::iter::once((text.len(), '\0')))
                .enumerate()
            {
                work.tick()?;
                if i == start {
                    begin_byte = Some(byte);
                }
                if i == end {
                    end_byte = Some(byte);
                }
                len = i;
            }
            if end > len {
                return Err(error("index_error", "부분 문자열이 원문 범위를 넘습니다"));
            }
            let slice = &text[begin_byte
                .ok_or_else(|| error("index_error", "시작 위치가 범위를 넘습니다"))?
                ..end_byte.ok_or_else(|| error("index_error", "끝 위치가 범위를 넘습니다"))?];
            let mut out = String::new();
            out.try_reserve_exact(slice.len())
                .map_err(|_| crate::value::resource_limit())?;
            push_text(work, &mut out, slice)?;
            Ok(Value::Str(out.into()))
        }
        ("rows" | "cols", [a]) => {
            // 배열이 아닌 값은 0. 원소 단위와 무관하다.
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/dimensions_of_a_matrix.html
            let size = match shape(work, a)? {
                Some((r, c)) => {
                    if name == "rows" {
                        r
                    } else {
                        c
                    }
                }
                None => 0,
            };
            Ok(Value::number(size as f64))
        }
        ("length" | "last", [a]) => {
            // 열벡터만. last는 ORIGIN을 더한다.
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/number_of_elements_in_a_vector.html
            let Some((rows, 1)) = shape(work, a)? else {
                return Err(error("type_error", "열벡터가 필요합니다"));
            };
            Ok(Value::number(if name == "length" {
                rows as f64
            } else {
                origin.real_number()? + rows as f64 - 1.0
            }))
        }
        ("identity", [n]) => {
            // 양의 정수 n, 무차원 n×n 행렬.
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/functions_for_creating_arrays.html
            let n = nonnegative_integer(n)?;
            if n == 0 {
                return Err(error(
                    "domain_error",
                    "단위행렬 크기는 양의 정수여야 합니다",
                ));
            }
            let size = n.checked_mul(n).ok_or_else(crate::value::resource_limit)?;
            let mut data = crate::value::buffer(size)?;
            for _ in 0..size {
                work.tick()?;
                data.push(Complex64::new(0.0, 0.0));
            }
            for i in 0..n {
                data[i * n + i] = Complex64::new(1.0, 0.0);
            }
            Ok(Value::Matrix {
                rows: n,
                cols: n,
                data: data.into(),
                meta: Meta::default(),
                validity: Default::default(),
            })
        }
        _ => Err(error("arity_error", format!("{name}의 인자 수가 다릅니다"))),
    }
}

fn principal_angle(z: Complex64) -> f64 {
    let angle = z.arg();
    if angle == -std::f64::consts::PI {
        std::f64::consts::PI
    } else {
        angle
    }
}

fn push_text(work: &crate::value::Work<'_>, out: &mut String, text: &str) -> Result<(), Value> {
    let mut start = 0;
    for (i, _) in text.char_indices().step_by(1024) {
        work.check()?;
        out.push_str(&text[start..i]);
        start = i;
    }
    out.push_str(&text[start..]);
    Ok(())
}

fn string(a: &Value) -> Result<&str, Value> {
    match a {
        Value::Str(s) => Ok(s),
        _ => Err(error("type_error", "문자열이 필요합니다")),
    }
}

fn nonnegative_integer(a: &Value) -> Result<usize, Value> {
    let n = a.real_number()?;
    if n < 0.0 || n.fract() != 0.0 || n >= usize::MAX as f64 {
        return Err(error(
            "domain_error",
            "표현 가능한 음이 아닌 정수가 필요합니다",
        ));
    }
    Ok(n as usize)
}

fn shape(work: &crate::value::Work<'_>, a: &Value) -> Result<Option<(usize, usize)>, Value> {
    a.ready()?;
    match a {
        Value::Matrix { rows, cols, .. } => {
            matrix::view(work, a)?;
            Ok(Some((*rows, *cols)))
        }
        Value::Array { rows, cols, items } => {
            if *rows == 0 || *cols == 0 || rows.checked_mul(*cols) != Some(items.len()) {
                return Err(error("shape_error", "배열 크기와 원소 수가 다릅니다"));
            }
            Ok(Some((*rows, *cols)))
        }
        _ => Ok(None),
    }
}

fn map_numeric(
    work: &crate::value::Work<'_>,
    a: &Value,
    matrices: bool,
    f: &dyn Fn(&Value) -> Result<Value, Value>,
) -> Result<Value, Value> {
    if let Value::Matrix { .. } = a {
        let m = matrix::view(work, a)?;
        if !matrices && m.cols != 1 {
            return Err(error("type_error", "스칼라 또는 열벡터가 필요합니다"));
        }
        let mut items = crate::value::buffer(m.data.len())?;
        for z in m.data {
            work.tick()?;
            items.push(f(&numeric(*z, m.meta.clone()))?);
        }
        for v in &items {
            v.ready()?;
        }
        Ok(matrix::literal(work, m.rows, m.cols, items))
    } else {
        f(a)
    }
}

fn zip_vectors(
    work: &crate::value::Work<'_>,
    a: &Value,
    b: &Value,
    f: &dyn Fn(&Value, &Value) -> Result<Value, Value>,
) -> Result<Value, Value> {
    let sa = shape(work, a)?;
    let sb = shape(work, b)?;
    if sa.is_none() && sb.is_none() {
        return f(a, b);
    }
    if sa.is_some_and(|(_, c)| c != 1)
        || sb.is_some_and(|(_, c)| c != 1)
        || (sa.is_some() && sb.is_some() && sa != sb)
    {
        return Err(error("shape_error", "반올림 벡터 모양이 다릅니다"));
    }
    let rows = sa.or(sb).map_or(0, |(r, _)| r);
    let ma = if matches!(a, Value::Matrix { .. }) {
        Some(matrix::view(work, a)?)
    } else {
        None
    };
    let mb = if matches!(b, Value::Matrix { .. }) {
        Some(matrix::view(work, b)?)
    } else {
        None
    };
    let item = |v: &Value, m: Option<&matrix::Matrix<'_>>, i: usize| -> Result<Value, Value> {
        if let Some(m) = m {
            Ok(numeric(m.data[i], m.meta.clone()))
        } else {
            v.scalar()?;
            Ok(v.clone())
        }
    };
    let mut out = crate::value::buffer(rows)?;
    for i in 0..rows {
        let v = f(&item(a, ma.as_ref(), i)?, &item(b, mb.as_ref(), i)?)?;
        v.ready()?;
        out.push(v);
    }
    Ok(matrix::literal(work, rows, 1, out))
}

fn rounding(
    work: &crate::value::Work<'_>,
    name: &str,
    a: &Value,
    digits: Option<&Value>,
) -> Result<Value, Value> {
    // 소수점 아래 n자리(음수 n은 왼쪽). 5 이상은 올림, 짝수 쪽 반올림이 아니다.
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/truncation_and_rounding_functions.html
    let n = match digits {
        Some(n) => n.real_number()?,
        None => 0.0,
    };
    if n.fract() != 0.0 {
        return Err(error("domain_error", "반올림 자릿수는 정수여야 합니다"));
    }
    map_numeric(work, a, false, &|a| {
        let z = a.dimensionless()?;
        let component = |v: f64| match name {
            "floor" => v.floor(),
            "ceil" => v.ceil(),
            "trunc" => v.trunc(),
            _ => {
                let step = 10.0_f64.powf(-n);
                if step == 0.0 {
                    return v;
                }
                if step.is_infinite() {
                    return 0.0;
                }
                round_multiple(v, step)
            }
        };
        Ok(numeric(
            Complex64::new(component(z.re), component(z.im)),
            Meta::default(),
        ))
    })
}

// [리더 2026-11-04] 중간값 상대 여유 1e-12, 크기 쪽 올림.
fn round_multiple(v: f64, step: f64) -> f64 {
    let q = v / step;
    if !q.is_finite() || q.abs() >= (1_u64 << 52) as f64 {
        return v;
    }
    let a = q.abs();
    let lo = a.floor();
    let rounded = if a.fract() != 0.0 && (a - lo - 0.5).abs() <= a.max(1.0) * 1e-12 {
        lo + 1.0
    } else {
        a.round()
    };
    rounded.copysign(v) * step
}

/// 스칼라·배열·행렬 인자를 펴서 말단 값마다 `f` 를 부른다(min·max·통계 함수 공용). 행렬 원소는 행렬의 단위 정보를 입혀 넘긴다.
fn flatten(
    work: &crate::value::Work<'_>,
    args: &[Value],
    f: &mut dyn FnMut(&Value) -> Result<(), Value>,
) -> Result<(), Value> {
    let mut pending = crate::value::buffer(args.len())?;
    pending.extend(args.iter().rev());
    while let Some(a) = pending.pop() {
        work.tick()?;
        a.ready()?;
        match a {
            Value::Array { items, .. } => {
                shape(work, a)?;
                if pending
                    .len()
                    .checked_add(items.len())
                    .is_none_or(|n| n > crate::MAX_ELEMENTS)
                {
                    return Err(crate::value::resource_limit());
                }
                pending
                    .try_reserve(items.len())
                    .map_err(|_| crate::value::resource_limit())?;
                for item in items.iter().rev() {
                    work.tick()?;
                    pending.push(item);
                }
            }
            Value::Matrix { .. } => {
                let m = matrix::view(work, a)?;
                for z in m.data {
                    work.tick()?;
                    f(&numeric(*z, m.meta.clone()))?;
                }
            }
            _ => f(a)?,
        }
    }
    Ok(())
}

fn extrema(work: &crate::value::Work<'_>, name: &str, args: &[Value]) -> Result<Value, Value> {
    // 수치 배열·스칼라. 복소수는 성분별 극값이라 실제 원소와 다를 수 있다.
    // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/maxima_and_minima_of_an_array.html
    let mut out: Option<Value> = None;
    flatten(work, args, &mut |a| {
        if matches!(a, Value::Str(_)) {
            return Err(error(
                "unsupported",
                "문자열 극값의 PTC 정렬 규칙을 확인하지 못했습니다",
            ));
        }
        a.scalar()?;
        merge_extreme(name, &mut out, a.clone())
    })?;
    out.ok_or_else(|| error("domain_error", "극값을 구할 원소가 없습니다"))
}

/// 실수 원소 전체의 median·분산·표준편차. 스칼라·벡터·행렬을 섞어 줄 수 있고 단위는 호환이어야 한다(min·max 와 같은 규칙).
/// median: 홀수 개면 가운데 값, 짝수 개면 가운데 둘의 평균 — PTC `median`(실수만) 도움말 Location Estimators:
/// https://support.ptc.com/help/mathcad/r10.0/en/PTC_Mathcad_Help/location_estimators.html (검색 요약으로만 확인, 대조표 10번).
/// 분산 = Σ(x−평균)² 를 N 으로(`pvariance`, 모집단) 또는 N−1 로(`variance`, 표본) 나눈 값, 표준편차는 그 제곱근, 분산 단위는 제곱.
/// 제곱합은 Welford 1962 "Note on a method for calculating corrected sums of squares and products", Technometrics 4(3) 419-420 의 갱신식.
/// 이름은 Python `statistics` 의 구분(variance/pvariance/stdev/pstdev, https://docs.python.org/3/library/statistics.html)을 따른다.
/// PTC 의 `var`/`Var` 는 대소문자로 모집단·표본을 가르는데 패드의 대소문자 규칙(소문자 무차원, 대문자 단위 값)과 달라 쓰지 않는다.
fn statistics(work: &crate::value::Work<'_>, name: &str, args: &[Value]) -> Result<Value, Value> {
    let mut xs: Vec<f64> = Vec::new();
    let mut meta: Option<Meta> = None;
    flatten(work, args, &mut |a| {
        let (x, m) = a.real()?;
        match &mut meta {
            None => meta = Some(m),
            Some(base) => {
                unit_result(base.compare(&m))?;
                base.period = base.period.merge(m.period);
            }
        }
        if xs.len() >= crate::MAX_ELEMENTS {
            return Err(crate::value::resource_limit());
        }
        xs.try_reserve(1)
            .map_err(|_| crate::value::resource_limit())?;
        xs.push(x);
        Ok(())
    })?;
    let Some(meta) = meta else {
        return Err(error("domain_error", "통계 함수에 쓸 원소가 없습니다"));
    };
    let n = xs.len();
    if name == "median" {
        xs.sort_by(f64::total_cmp);
        let mid = xs[n / 2];
        let m = if n % 2 == 1 { mid } else { xs[n / 2 - 1] * 0.5 + mid * 0.5 };
        return Ok(numeric(Complex64::new(m, 0.0), meta));
    }
    let sample = matches!(name, "variance" | "stdev");
    if sample && n < 2 {
        return Err(error(
            "domain_error",
            "표본 분산·표준편차는 원소가 2개 이상이어야 합니다 (원소가 1개면 pvariance·pstdev)",
        ));
    }
    let (mut mean, mut m2) = (0.0_f64, 0.0_f64);
    for (i, x) in xs.iter().enumerate() {
        work.tick()?;
        let d = x - mean;
        mean += d / (i + 1) as f64;
        m2 += d * (x - mean);
    }
    let var = m2 / if sample { (n - 1) as f64 } else { n as f64 };
    if matches!(name, "stdev" | "pstdev") {
        Ok(numeric(Complex64::new(var.sqrt(), 0.0), meta))
    } else {
        let meta = unit_result(meta.pow(crate::ops::rational(2.0)?))?;
        Ok(numeric(Complex64::new(var, 0.0), meta))
    }
}

/// erf 의 |x| < 1 구간: NIST DLMF 7.6.2(https://dlmf.nist.gov/7.6, 조회 2026-11-09, A&S 7.1.6 과 같은 식)
/// `erf z = 2/√π · e^(−z²) · Σ 2ⁿ z^(2n+1) / (1·3···(2n+1))`. 항이 모두 양수라 상쇄가 없다.
/// 표 계수 없이 정의 식만 쓴다(A&S 7.1.26 은 오차 1.5e-7 이라 표시 12자리에 모자라 쓰지 않는다).
fn erf_series(x: f64) -> f64 {
    let x2 = x * x;
    let (mut term, mut sum) = (x, x);
    for n in 0..200 {
        term *= 2.0 * x2 / f64::from(2 * n + 3);
        sum += term;
        if term.abs() <= sum.abs() * 1e-17 {
            break;
        }
    }
    std::f64::consts::FRAC_2_SQRT_PI * (-x2).exp() * sum
}

/// erfc 의 x ≥ 0.5 구간: NIST DLMF 7.9.1(https://dlmf.nist.gov/7.9, 조회 2026-11-09) 연분수와 같은 값의
/// `erfc z = e^(−z²)/√π · 1/(z + (1/2)/(z + 1/(z + (3/2)/(z + 2/(z + ⋯)))))` (부분 분자 k/2) 를 뒤에서부터 접는다.
/// 항 수 N 은 x<1 에서 800, x<2 에서 200, 그 이상 100 — 상대 오차 1e-15 이하(mpmath 1.3.0 40자리 값 대조 시험 `golden_erf_erfc_against_mpmath_and_published_table` 이 단언, 실측 최대 3.1e-16).
fn erfc_fraction(x: f64) -> f64 {
    let n = if x < 1.0 {
        800
    } else if x < 2.0 {
        200
    } else {
        100
    };
    let mut t = x;
    for k in (1..=n).rev() {
        t = x + (f64::from(k) / 2.0) / t;
    }
    (-x * x).exp() / (std::f64::consts::PI.sqrt() * t)
}

/// 상대 오차 1e-15 이하(|x| ≥ 6 부터는 1 로 반올림). 홀함수.
fn erf(x: f64) -> f64 {
    let a = x.abs();
    let v = if a < 1.0 { erf_series(a) } else { 1.0 - erfc_fraction(a) };
    v.copysign(x)
}

/// 상대 오차 1e-15 이하. x < 0 은 erfc(−x) = 2 − erfc(x), x ≥ 약 27.3 은 e^(−x²) 가 0 으로 내려가 0(참값 < 1e-323).
fn erfc(x: f64) -> f64 {
    if x < 0.0 {
        2.0 - erfc(-x)
    } else if x < 0.5 {
        1.0 - erf_series(x)
    } else {
        erfc_fraction(x)
    }
}

fn merge_extreme(name: &str, out: &mut Option<Value>, b: Value) -> Result<(), Value> {
    let Some(a) = out.as_ref() else {
        *out = Some(b);
        return Ok(());
    };
    let choose_b = |less: bool| if name == "min" { less } else { !less };
    *out = Some({
        let (x, mut xm) = a.scalar()?;
        let (y, ym) = b.scalar()?;
        unit_result(xm.compare(&ym))?;
        xm.period = xm.period.merge(ym.period); // 비교는 위에서 검사, 표지가 다르면 선택된 쪽을 짐작하지 않고 Lost
        numeric(
            Complex64::new(
                if choose_b(y.re < x.re) { y.re } else { x.re },
                if choose_b(y.im < x.im) { y.im } else { x.im },
            ),
            xm,
        )
    });
    Ok(())
}
