use crate::{
    Validity, Value, ops,
    value::{error, finite, numeric, take_result, unit_result},
};
use num_complex::Complex64;
use pad_parse::{BinOp, Implicit, UnOp};
use pad_units::Meta;

pub(crate) fn literal(
    work: &crate::value::Work<'_>,
    rows: usize,
    cols: usize,
    items: Vec<Value>,
) -> Value {
    take_result((|| {
        if rows == 0 || cols == 0 || rows.checked_mul(cols) != Some(items.len()) {
            return Err(error("shape_error", "행렬 크기와 원소 수가 다릅니다"));
        }
        let mut count = 0_usize;
        let mut all_numeric = true;
        let mut array_validity = Validity::Complete;
        for v in &items {
            work.tick()?;
            if v.is_error() {
                return Err(v.clone());
            }
            count = count
                .checked_add(v.logical_elements())
                .filter(|n| *n <= crate::value::MAX_ELEMENTS)
                .ok_or_else(crate::value::resource_limit)?;
            all_numeric &= matches!(v, Value::Quantity { .. } | Value::Complex { .. });
            array_validity = array_validity.max(v.validity());
        }
        if !all_numeric {
            return Ok(Value::Array {
                rows,
                cols,
                items: crate::ArrayItems::from_summary(items, count, array_validity),
            });
        }
        let mut meta: Option<Meta> = None;
        let mut validity = Validity::Complete;
        let mut data = crate::value::buffer(items.len())?;
        for item in &items {
            work.tick()?;
            let (v, m, valid) = match item {
                Value::Quantity { v, meta, validity } => (Complex64::new(*v, 0.0), meta, *validity),
                Value::Complex { v, meta, validity } => (*v, meta, *validity),
                _ => {
                    return Ok(Value::Array {
                        rows,
                        cols,
                        items: crate::ArrayItems::from_summary(items, count, array_validity),
                    });
                }
            };
            unit_result(m.validate())?;
            if !finite(v) {
                return Err(error("non_finite", "행렬에 유한하지 않은 수치가 있습니다"));
            }
            if let Some(common) = &mut meta {
                if common.dim != m.dim {
                    return Ok(Value::Array {
                        rows,
                        cols,
                        items: crate::ArrayItems::from_summary(items, count, array_validity),
                    });
                }
                if common.compare(m).is_err() {
                    return Ok(Value::Array {
                        rows,
                        cols,
                        items: crate::ArrayItems::from_summary(items, count, array_validity),
                    });
                }
                common.period = common.period.merge(m.period); // 섞이면 Lost: 원소별 표지는 두지 않는다
                if m.affine == pad_units::Affine::AbsTemp {
                    common.affine = m.affine;
                }
            } else {
                meta = Some(m.clone());
            }
            validity = validity.max(valid);
            data.push(v);
        }
        Ok(Value::Matrix {
            rows,
            cols,
            data: data.into(),
            meta: meta.unwrap_or_default(),
            validity,
        })
    })())
}

pub(crate) struct Matrix<'a> {
    pub rows: usize,
    pub cols: usize,
    pub data: &'a [Complex64],
    pub meta: &'a Meta,
}

pub(crate) fn view<'a>(work: &crate::value::Work<'_>, v: &'a Value) -> Result<Matrix<'a>, Value> {
    work.tick()?;
    v.ready()?;
    if let Value::Matrix {
        rows,
        cols,
        data,
        meta,
        ..
    } = v
    {
        unit_result(meta.validate())?;
        if *rows == 0 || *cols == 0 || rows.checked_mul(*cols) != Some(data.len()) {
            return Err(error("shape_error", "행렬 크기와 원소 수가 다릅니다"));
        }
        Ok(Matrix {
            rows: *rows,
            cols: *cols,
            data,
            meta,
        })
    } else {
        Err(error("type_error", "수치 행렬이 필요합니다"))
    }
}

pub(crate) fn scalar_map(work: &crate::value::Work<'_>, op: UnOp, value: Value) -> Value {
    take_result((|| {
        let m = view(work, &value)?;
        let mut items = crate::value::buffer(m.data.len())?;
        for v in m.data {
            let v = ops::unary(work, op, numeric(*v, m.meta.clone()));
            v.ready()?;
            items.push(v);
        }
        Ok(literal(work, m.rows, m.cols, items))
    })())
}

pub(crate) fn binary(work: &crate::value::Work<'_>, op: BinOp, a: Value, b: Value) -> Value {
    take_result((|| {
        if op == BinOp::Pow {
            return power(work, &a, &b);
        }
        match (&a, &b) {
            (Value::Matrix { .. }, Value::Matrix { .. }) => {
                let (x, y) = (view(work, &a)?, view(work, &b)?);
                match op {
                    BinOp::Add | BinOp::Sub => {
                        if x.rows != y.rows || x.cols != y.cols {
                            return Err(error("shape_error", "행렬 크기가 서로 다릅니다"));
                        }
                        let mut items = crate::value::buffer(x.data.len())?;
                        for (u, v) in x.data.iter().zip(y.data) {
                            let item = ops::binary(
                                work,
                                op,
                                numeric(*u, x.meta.clone()),
                                numeric(*v, y.meta.clone()),
                            );
                            item.ready()?;
                            items.push(item);
                        }
                        Ok(literal(work, x.rows, x.cols, items))
                    }
                    BinOp::Mul(_) => multiply(work, x, y),
                    _ => Err(error(
                        "unsupported",
                        "이 행렬 연산은 P1에서 지원하지 않습니다",
                    )),
                }
            }
            _ if matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul(_) | BinOp::Div) => {
                let (mv, scalar, left) = if matches!(a, Value::Matrix { .. }) {
                    (&a, &b, true)
                } else {
                    (&b, &a, false)
                };
                let (s, sm) = scalar.scalar()?;
                let m = view(work, mv)?;
                let mut items = crate::value::buffer(m.data.len())?;
                for v in m.data {
                    let v = numeric(*v, m.meta.clone());
                    let mut item = if left {
                        ops::binary(work, op, v, scalar.clone())
                    } else {
                        ops::binary(work, op, scalar.clone(), v)
                    };
                    // [리더 2026-11-04] 원소별 2π가 아닌 스칼라 피연산자만 표지를 바꾼다.
                    if matches!(op, BinOp::Mul(_) | BinOp::Div) {
                        let mut meta = if op == BinOp::Div {
                            if left {
                                unit_result(m.meta.div(&sm))?
                            } else {
                                unit_result(sm.div(m.meta))?
                            }
                        } else {
                            unit_result(m.meta.mul(&sm))?
                        };
                        if sm.dim.is_dimensionless() && sm.period == pad_units::Period::None && s.im == 0.0 && (op != BinOp::Div || left) {
                            meta.period = unit_result(m.meta.scale(
                                s.re,
                                if op == BinOp::Div {
                                    pad_units::ScalarOp::Div
                                } else {
                                    pad_units::ScalarOp::Mul
                                },
                            ))?
                            .period;
                        }
                        let (v, _) = item.scalar()?;
                        item = numeric(v, meta);
                    }
                    item.ready()?;
                    items.push(item);
                }
                Ok(literal(work, m.rows, m.cols, items))
            }
            _ => Err(error("type_error", "행렬에 적용할 수 없는 연산입니다")),
        }
    })())
}

fn multiply(work: &crate::value::Work<'_>, x: Matrix<'_>, y: Matrix<'_>) -> Result<Value, Value> {
    if x.cols != y.rows {
        return Err(error("shape_error", "행렬곱의 안쪽 크기가 다릅니다"));
    }
    let size = x
        .rows
        .checked_mul(y.cols)
        .ok_or_else(crate::value::resource_limit)?;
    let meta = unit_result(x.meta.mul(y.meta))?;
    let mut data = crate::value::buffer(size)?;
    for r in 0..x.rows {
        for c in 0..y.cols {
            let mut sum = Complex64::new(0.0, 0.0);
            for k in 0..x.cols {
                work.tick()?;
                sum += x.data[r * x.cols + k] * y.data[k * y.cols + c];
            }
            if !finite(sum) {
                return Err(error("non_finite", "행렬곱 결과가 유한하지 않습니다"));
            }
            unit_result(meta.validate_value(sum.re))?;
            if sum.re == 0.0 {
                sum.re = 0.0;
            }
            if sum.im == 0.0 {
                sum.im = 0.0;
            }
            data.push(sum);
        }
    }
    Ok(Value::Matrix {
        rows: x.rows,
        cols: y.cols,
        data: data.into(),
        meta,
        validity: Validity::Complete,
    })
}

fn power(work: &crate::value::Work<'_>, a: &Value, b: &Value) -> Result<Value, Value> {
    let x = view(work, a)?;
    unit_result(x.meta.pow(pad_units::Ratio::from_integer(1)))?;
    let n = b.real_number()?;
    if n == -1.0 {
        return Err(error("unsupported", "역행렬은 P3 pad-num에서 지원합니다"));
    }
    if n < 0.0 || n.fract() != 0.0 || n >= u64::MAX as f64 {
        return Err(error(
            "invalid_exponent",
            "행렬 지수는 0 이상의 정수여야 합니다",
        ));
    }
    if x.rows != x.cols {
        return Err(error(
            "shape_error",
            "행렬 거듭제곱은 정사각 행렬이 필요합니다",
        ));
    }
    let mut n = n as u64;
    let mut data = crate::value::buffer(x.data.len())?;
    for _ in 0..x.data.len() {
        work.tick()?;
        data.push(Complex64::new(0.0, 0.0));
    }
    for i in 0..x.rows {
        data[i * x.cols + i] = Complex64::new(1.0, 0.0);
    }
    let mut result = Value::Matrix {
        rows: x.rows,
        cols: x.cols,
        data: data.into(),
        meta: Meta { period: if x.meta.period == pad_units::Period::None { pad_units::Period::None } else { pad_units::Period::Lost }, ..Meta::default() },
        validity: Validity::Complete,
    };
    let mut base = a.clone();
    while n > 0 {
        work.tick()?;
        if n & 1 != 0 {
            result = binary(work, BinOp::Mul(Implicit(false)), result, base.clone());
            result.ready()?;
        }
        n >>= 1;
        if n > 0 {
            base = binary(work, BinOp::Mul(Implicit(false)), base.clone(), base);
            base.ready()?;
        }
    }
    Ok(result)
}

pub(crate) fn transpose(work: &crate::value::Work<'_>, a: &Value) -> Value {
    take_result((|| {
        let x = view(work, a)?;
        let mut data = crate::value::buffer(x.data.len())?;
        for c in 0..x.cols {
            for r in 0..x.rows {
                work.tick()?;
                data.push(x.data[r * x.cols + c]);
            }
        }
        Ok(Value::Matrix {
            rows: x.cols,
            cols: x.rows,
            data: data.into(),
            meta: x.meta.clone(),
            validity: Validity::Complete,
        })
    })())
}

fn vectors<'a>(
    work: &crate::value::Work<'_>,
    a: &'a Value,
    b: &'a Value,
) -> Result<(Matrix<'a>, Matrix<'a>), Value> {
    let (x, y) = (view(work, a)?, view(work, b)?);
    if (x.rows != 1 && x.cols != 1) || (y.rows != 1 && y.cols != 1) || x.data.len() != y.data.len()
    {
        return Err(error("shape_error", "길이가 같은 벡터 두 개가 필요합니다"));
    }
    Ok((x, y))
}

pub(crate) fn dot(work: &crate::value::Work<'_>, a: &Value, b: &Value) -> Value {
    take_result((|| {
        let (x, y) = vectors(work, a, b)?;
        // PTC Multiplication and Dot Product Operator: 둘째 벡터의 복소 켤레.
        // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/multiplication_and_dot_product_operator.html
        let mut acc: Option<Value> = None;
        for (u, v) in x.data.iter().zip(y.data) {
            let product = ops::binary(
                work,
                BinOp::Mul(Implicit(false)),
                numeric(*u, x.meta.clone()),
                numeric(v.conj(), y.meta.clone()),
            );
            product.ready()?;
            let sum = match acc {
                None => product,
                Some(s) => ops::binary(work, BinOp::Add, s, product),
            };
            sum.ready()?;
            acc = Some(sum);
        }
        acc.ok_or_else(|| error("shape_error", "빈 벡터입니다"))
    })())
}

pub(crate) fn cross(work: &crate::value::Work<'_>, a: &Value, b: &Value) -> Value {
    take_result((|| {
        let (x, y) = vectors(work, a, b)?;
        if x.data.len() != 3 {
            return Err(error("shape_error", "외적은 길이 3인 벡터가 필요합니다"));
        }
        let mut items = crate::value::buffer(3)?;
        for (i, j) in [(1, 2), (2, 0), (0, 1)] {
            let p = ops::binary(
                work,
                BinOp::Mul(Implicit(false)),
                numeric(x.data[i], x.meta.clone()),
                numeric(y.data[j], y.meta.clone()),
            );
            let q = ops::binary(
                work,
                BinOp::Mul(Implicit(false)),
                numeric(x.data[j], x.meta.clone()),
                numeric(y.data[i], y.meta.clone()),
            );
            let v = ops::binary(work, BinOp::Sub, p, q);
            v.ready()?;
            items.push(v);
        }
        Ok(literal(work, x.rows, x.cols, items))
    })())
}

pub(crate) fn integer_index(v: &Value, origin: f64, bound: usize) -> Result<usize, Value> {
    let index = v.real_number()?;
    if origin.fract() != 0.0 || index.fract() != 0.0 {
        return Err(error("index_error", "ORIGIN과 첨자는 정수여야 합니다"));
    }
    let offset = index - origin;
    if offset < 0.0 || offset >= bound as f64 {
        return Err(error("index_error", "첨자가 범위를 벗어났습니다"));
    }
    Ok(offset as usize)
}

pub(crate) fn index(
    work: &crate::value::Work<'_>,
    value: &Value,
    indices: &[Value],
    origin: f64,
) -> Value {
    take_result((|| {
        if value.is_error() {
            return Err(value.clone());
        }
        let (rows, cols, len) = match value {
            Value::Matrix {
                rows, cols, data, ..
            } => (*rows, *cols, data.len()),
            Value::Array { rows, cols, items } => (*rows, *cols, items.len()),
            _ => {
                return Err(error(
                    "type_error",
                    "행렬 또는 배열에만 첨자를 쓸 수 있습니다",
                ));
            }
        };
        if rows == 0 || cols == 0 || rows.checked_mul(cols) != Some(len) {
            return Err(error("shape_error", "배열 크기와 원소 수가 다릅니다"));
        }
        if indices.iter().any(|v| matches!(v, Value::Range(_))) {
            return select(work, value, indices, origin, rows, cols);
        }
        let offset = match indices {
            [i] if rows == 1 || cols == 1 => integer_index(i, origin, rows.max(cols))?,
            [r, c] => {
                let r = integer_index(r, origin, rows)?;
                let c = integer_index(c, origin, cols)?;
                r.checked_mul(cols)
                    .and_then(|v| v.checked_add(c))
                    .ok_or_else(|| error("index_error", "첨자가 너무 큽니다"))?
            }
            _ => {
                return Err(error(
                    "index_error",
                    "벡터 첨자는 하나, 행렬 첨자는 둘이어야 합니다",
                ));
            }
        };
        match value {
            Value::Array { items, .. } => items
                .get(offset)
                .cloned()
                .map(|v| inherit(v, value.validity()))
                .ok_or_else(|| error("shape_error", "배열 크기와 원소 수가 다릅니다")),
            Value::Matrix {
                data,
                meta,
                validity,
                ..
            } => {
                let v = data
                    .get(offset)
                    .ok_or_else(|| error("shape_error", "행렬 크기와 원소 수가 다릅니다"))?;
                Ok(inherit(numeric(*v, meta.clone()), *validity))
            }
            _ => Err(error("type_error", "첨자를 읽을 수 없습니다")),
        }
    })())
}

pub(crate) fn inherit(mut value: Value, parent: Validity) -> Value {
    if parent != Validity::Complete {
        match &mut value {
            Value::Quantity { validity, .. }
            | Value::Complex { validity, .. }
            | Value::Matrix { validity, .. }
            | Value::Record { validity, .. } => *validity = (*validity).max(parent),
            Value::Array { items, .. } => items.inherit(parent),
            _ => {}
        }
    }
    value
}

fn select(
    work: &crate::value::Work<'_>,
    value: &Value,
    indices: &[Value],
    origin: f64,
    rows: usize,
    cols: usize,
) -> Result<Value, Value> {
    fn offsets(
        work: &crate::value::Work<'_>,
        v: &Value,
        origin: f64,
        bound: usize,
    ) -> Result<Vec<usize>, Value> {
        if let Value::Range(range) = v {
            let mut out = Vec::new();
            let mut k = 0;
            while let Some(v) = range.at(k)? {
                work.tick()?;
                if out.len() >= crate::value::MAX_ELEMENTS {
                    return Err(crate::value::resource_limit());
                }
                out.try_reserve(1)
                    .map_err(|_| crate::value::resource_limit())?;
                out.push(integer_index(&Value::number(v), origin, bound)?);
                k += 1;
            }
            if out.is_empty() {
                return Err(error("index_error", "빈 첨자 범위입니다"));
            }
            Ok(out)
        } else {
            Ok(vec![integer_index(v, origin, bound)?])
        }
    }
    let (ri, ci) = match indices {
        [i] if rows == 1 => (vec![0], offsets(work, i, origin, cols)?),
        [i] if cols == 1 => (offsets(work, i, origin, rows)?, vec![0]),
        [r, c] => (
            offsets(work, r, origin, rows)?,
            offsets(work, c, origin, cols)?,
        ),
        _ => {
            return Err(error(
                "index_error",
                "벡터 첨자는 하나, 행렬 첨자는 둘이어야 합니다",
            ));
        }
    };
    let mut count = 0_usize;
    if let Value::Array { items, .. } = value {
        for r in &ri {
            for c in &ci {
                work.tick()?;
                count = count
                    .checked_add(items[r * cols + c].logical_elements())
                    .filter(|n| *n <= crate::MAX_ELEMENTS)
                    .ok_or_else(crate::value::resource_limit)?;
            }
        }
    }
    let mut items = crate::value::buffer(
        ri.len()
            .checked_mul(ci.len())
            .ok_or_else(crate::value::resource_limit)?,
    )?;
    for r in &ri {
        for c in &ci {
            work.tick()?;
            let offset = r * cols + c;
            let item = match value {
                Value::Matrix {
                    data,
                    meta,
                    validity,
                    ..
                } => inherit(numeric(data[offset], meta.clone()), *validity),
                Value::Array { items, .. } => inherit(items[offset].clone(), value.validity()),
                _ => return Err(error("type_error", "첨자를 읽을 수 없습니다")),
            };
            items.push(item);
        }
    }
    // Array는 선택 뒤에도 Array다. 읽기가 산술 가능한 종류로 몰래 바꾸지 않는다.
    Ok(if matches!(value, Value::Array { .. }) {
        Value::Array {
            rows: ri.len(),
            cols: ci.len(),
            items: crate::ArrayItems::from_summary(items, count, value.validity()),
        }
    } else {
        literal(work, ri.len(), ci.len(), items)
    })
}
