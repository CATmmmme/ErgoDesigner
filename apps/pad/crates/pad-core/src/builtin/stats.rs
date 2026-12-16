//! 통계·분포·난수·DOE·몬테카를로 요약 함수(W4-5 F3): pad-num `stats`·`doe` 연결. 기존 median·variance 등은 builtin_p1.rs.
//!
//! 이름·인수 순서는 PTC Mathcad 를 따른다 — 분포 `d/p/q/r` + 이름(`dnorm(x,μ,σ)`·`qbinom(p,n,p)`·`rnorm(m,μ,σ)`),
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_probability_distribution_functions.html (조회 2026-11-09),
//! DOE `fullfact(n,[levels])` https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/factorial_designs.html (조회 2026-11-09).
//! 분위수는 `percentile`(Mathcad type 6, note-0374)과 `quantile`(R/NumPy type 7, 통계 보고용)을 따로 둔다.
//! 값 출처 `[사용자 2026-11-09]`(Mathcad 도움말에 없어 권장안으로 정함): 난수 함수는 마지막 인수로 시드를 반드시 받는다(같은 식 = 같은 값, 식 평가가 순수해야
//! 캐시·다시 계산이 어긋나지 않음), `fullfact` 의 다수준 부호화, `fractfact`·`ccd`·`lhs`·`doescale` 의 인수 모양, `mcsummary` 의 열 구성.
//! 분포 인수는 무차원만 받는다(단위 있는 분포는 아직 없음).
use super::convert::{mat_value, num, num_error, real_mat, real_vec, scalar_value, vec_value};
use crate::{
    Value,
    value::{Work, buffer, error, unit_error, unit_result},
};
use faer::Mat;
use pad_num::{
    doe::{self, CcdAlpha},
    stats::{self, Dist, Rng},
};
use pad_units::{Affine, Meta, UnitError};

/// (Mathcad 이름, pad-num 분포 이름, 매개변수 수). weibull 은 Mathcad 가 모양 s 하나(척도 1)라 1개도 받는다.
const DISTS: [(&str, &str, usize); 12] = [
    ("norm", "norm", 2),
    ("t", "t", 1),
    ("chisq", "chisq", 1),
    ("F", "f", 2),
    ("exp", "exp", 1),
    ("weibull", "weibull", 2),
    ("gamma", "gamma", 1),
    ("beta", "beta", 2),
    ("lnorm", "lnorm", 2),
    ("unif", "unif", 2),
    ("binom", "binom", 2),
    ("pois", "pois", 1),
];

pub(super) const NAMES: &[&str] = &[
    "dnorm", "pnorm", "qnorm", "rnorm", "dt", "pt", "qt", "rt", "dchisq", "pchisq", "qchisq", "rchisq", "dF", "pF", "qF", "rF", "dexp",
    "pexp", "qexp", "rexp", "dweibull", "pweibull", "qweibull", "rweibull", "dgamma", "pgamma", "qgamma", "rgamma", "dbeta", "pbeta",
    "qbeta", "rbeta", "dlnorm", "plnorm", "qlnorm", "rlnorm", "dunif", "punif", "qunif", "runif", "dbinom", "pbinom", "qbinom", "rbinom",
    "dpois", "ppois", "qpois", "rpois", "mean", "mode", "skew", "skewness", "kurt", "kurtosis", "quantile", "percentile", "covariance",
    "pcovariance", "corr", "spearman", "histogram", "histedges", "mcsummary", "fullfact", "fractfact", "ccd", "lhs", "maineffects",
    "doescale",
];

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    if let Some(r) = dist_call(work, name, args) {
        return r;
    }
    match (name, args) {
        ("mean" | "mode", [_, ..]) => {
            let (x, meta) = collect(work, args)?;
            let v = num(if name == "mean" { stats::mean(&x) } else { stats::mode(&x) })?;
            Ok(scalar_value(v, meta))
        }
        ("skew" | "skewness" | "kurt" | "kurtosis", [_, ..]) => {
            let (x, _) = collect(work, args)?;
            let v = num(if name.starts_with('s') { stats::skewness(&x) } else { stats::kurtosis(&x) })?;
            Ok(scalar_value(v, Meta::default()))
        }
        ("quantile" | "percentile", [v, q]) => {
            let (x, meta) = collect(work, std::slice::from_ref(v))?;
            let q = q.real_number()?;
            let r = if name == "quantile" { stats::quantile(&x, q) } else { stats::percentile(&x, q) };
            Ok(scalar_value(num(r)?, meta))
        }
        ("covariance" | "pcovariance", [a, b]) => {
            let ((x, xm), (y, ym)) = (real_vec(work, a)?, real_vec(work, b)?);
            no_abs_temp(&xm)?;
            no_abs_temp(&ym)?;
            let v = num(if name == "covariance" { stats::covariance(&x, &y) } else { stats::pcovariance(&x, &y) })?;
            Ok(scalar_value(v, unit_result(xm.mul(&ym))?))
        }
        ("corr" | "spearman", [a, b]) => {
            let ((x, _), (y, _)) = (real_vec(work, a)?, real_vec(work, b)?);
            Ok(scalar_value(num(if name == "corr" { stats::corr(&x, &y) } else { stats::spearman(&x, &y) })?, Meta::default()))
        }
        // histogram = 칸별 개수(무차원), histedges = 칸 경계(자료 단위). 마지막 칸은 최댓값 포함.
        ("histogram" | "histedges", [v, bins]) => {
            let (x, meta) = real_vec(work, v)?;
            let (edges, counts) = num(stats::histogram(&x, count(bins, "칸 수", 1.0)?))?;
            if name == "histogram" {
                let counts: Vec<f64> = counts.iter().map(|&c| c as f64).collect();
                Ok(vec_value(work, &counts, Meta::default()))
            } else {
                Ok(vec_value(work, &edges, meta))
            }
        }
        // 표본 요약: 평균·표준편차·표준오차·95% 신뢰구간(정규 근사) 아래·위·최소·최대·중앙값·5%·95% 분위(type 7), 모두 자료 단위.
        ("mcsummary", [v]) => {
            let (x, meta) = collect(work, std::slice::from_ref(v))?;
            no_abs_temp(&meta)?;
            let s = num(stats::mc_summarize(&x))?;
            let out = [s.mean, s.stdev, s.std_err, s.ci95.0, s.ci95.1, s.min, s.max, s.median, s.p05, s.p95];
            Ok(vec_value(work, &out, meta))
        }
        ("fullfact", [n]) | ("fullfact", [n, _]) => {
            let n = count(n, "인자 수", 1.0)?;
            if n > 64 {
                return Err(error("domain_error", "fullfact: 인자는 64개 이하"));
            }
            let levels = match args.get(1) {
                None => vec![2; n],
                Some(l @ Value::Matrix { .. }) => {
                    let (l, _) = real_vec(work, l)?;
                    if l.len() != n {
                        return Err(error("shape_error", "fullfact: 수준 벡터 길이가 인자 수와 다릅니다"));
                    }
                    l.iter().map(|&v| whole(v)).collect::<Result<Vec<_>, _>>()?
                }
                Some(l) => vec![count(l, "수준 수", 1.0)?; n],
            };
            let m = num(doe::full_factorial(&levels))?;
            // 수준 i(0..L-1) → -1 + 2i/(L-1): 2수준 -1/+1, 3수준 -1/0/+1. 1수준은 0.
            let coded = Mat::from_fn(m.nrows(), m.ncols(), |i, j| {
                if levels[j] == 1 { 0.0 } else { -1.0 + 2.0 * m[(i, j)] / (levels[j] - 1) as f64 }
            });
            Ok(mat_value(work, &coded, Meta::default()))
        }
        // fractfact(k, G): 기본 인자 k 개 + 행마다 생성자 하나(곱할 기본 인자 열 번호 1..k, 남는 칸은 0). 예) fractfact(2,[1,2]) = C=AB.
        ("fractfact", [k, g]) => {
            let k = count(k, "기본 인자 수", 1.0)?;
            let (g, _) = real_mat(work, g)?;
            let gens = (0..g.nrows())
                .map(|i| {
                    (0..g.ncols())
                        .filter(|&j| g[(i, j)] != 0.0)
                        .map(|j| whole(g[(i, j)]).map(|c| c - 1))
                        .collect::<Result<Vec<_>, _>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            let m = num(doe::fractional_factorial(k, &gens))?;
            Ok(mat_value(work, &m, Meta::default()))
        }
        // ccd(k, center[, alpha]): alpha 를 안 주면 회전 가능 (2^k)^(1/4).
        ("ccd", [k, center]) | ("ccd", [k, center, _]) => {
            let alpha = match args.get(2) {
                None => CcdAlpha::Rotatable,
                Some(a) => CcdAlpha::Custom(a.real_number()?),
            };
            let m = num(doe::central_composite(count(k, "인자 수", 1.0)?, alpha, count(center, "중심점 수", 0.0)?))?;
            Ok(mat_value(work, &m, Meta::default()))
        }
        ("lhs", [n, k, seed]) => {
            let mut rng = Rng::new(seed_of(seed)?);
            let m = num(doe::latin_hypercube(count(n, "행 수", 1.0)?, count(k, "열 수", 1.0)?, false, &mut rng))?;
            Ok(mat_value(work, &m, Meta::default()))
        }
        ("maineffects", [design, y]) => {
            let (d, _) = real_mat(work, design)?;
            let (y, meta) = real_vec(work, y)?;
            Ok(vec_value(work, &num(doe::main_effects(&d, &y))?, meta))
        }
        // doescale(M, lo, hi[, src_lo, src_hi]): 열마다 [src_lo,src_hi](기본 -1,+1) 를 [lo_j,hi_j] 로. lo·hi 는 같은 단위 벡터.
        ("doescale", [m, lo, hi]) | ("doescale", [m, lo, hi, _, _]) => {
            let (d, dm) = real_mat(work, m)?;
            if !dm.dim.is_dimensionless() {
                return Err(unit_error(UnitError::DimensionMismatch));
            }
            let ((lo, lm), (hi, hm)) = (real_vec(work, lo)?, real_vec(work, hi)?);
            unit_result(lm.compare(&hm))?;
            let src = match &args[3..] {
                [a, b] => (a.real_number()?, b.real_number()?),
                _ => (-1.0, 1.0),
            };
            Ok(mat_value(work, &num(doe::scale_columns(&d, src, &lo, &hi))?, lm))
        }
        _ => Err(super::arity(name)),
    }
}

/// 분포 함수 d/p/q/r + 이름. 이름이 분포가 아니면 `None`.
fn dist_call(work: &Work<'_>, name: &str, args: &[Value]) -> Option<Result<Value, Value>> {
    let (kind, rest) = name.split_at_checked(1)?;
    let &(_, dn, np) = DISTS.iter().find(|d| d.0 == rest)?;
    if !matches!(kind, "d" | "p" | "q" | "r") {
        return None;
    }
    let extra = usize::from(kind == "r"); // r 은 끝에 시드 하나가 더 붙는다
    let np_min = if dn == "weibull" { 1 } else { np };
    if args.len() < 1 + np_min + extra || args.len() > 1 + np + extra {
        return Some(Err(super::arity(name)));
    }
    Some((|| {
        let mut p = args[1..args.len() - extra].iter().map(Value::real_number).collect::<Result<Vec<_>, _>>()?;
        if dn == "weibull" && p.len() == 1 {
            p.push(1.0);
        }
        let dist = num(Dist::new(dn, &p))?;
        match kind {
            "d" => map_dimless(work, &args[0], &|x| Ok(dist.pdf(x))),
            "p" => map_dimless(work, &args[0], &|x| Ok(dist.cdf(x))),
            // 확률이 0~1 밖이거나 상한 없는 분포의 p=1(무한대)이면 domain_error.
            "q" => map_dimless(work, &args[0], &|x| {
                let v = dist.quantile(x).map_err(num_error)?;
                if v.is_finite() { Ok(v) } else { Err(error("domain_error", "q 함수의 결과가 유한하지 않습니다(상한 없는 분포의 p=1)")) }
            }),
            _ => {
                let m = count(&args[0], "표본 수", 1.0)?;
                let mut rng = Rng::new(seed_of(&args[args.len() - 1])?);
                let mut out = buffer(m)?;
                for _ in 0..m {
                    work.tick()?;
                    out.push(dist.sample(&mut rng));
                }
                Ok(vec_value(work, &out, Meta::default()))
            }
        }
    })())
}

/// 무차원 스칼라 또는 행렬(원소별)에 `f` 를 적용한다.
fn map_dimless(work: &Work<'_>, x: &Value, f: &dyn Fn(f64) -> Result<f64, Value>) -> Result<Value, Value> {
    if matches!(x, Value::Matrix { .. }) {
        let (m, meta) = real_mat(work, x)?;
        if !meta.dim.is_dimensionless() {
            return Err(unit_error(UnitError::DimensionMismatch));
        }
        let (rows, cols) = (m.nrows(), m.ncols());
        let mut vals = buffer(rows * cols)?;
        for i in 0..rows {
            for j in 0..cols {
                work.tick()?;
                vals.push(f(m[(i, j)])?);
            }
        }
        return Ok(mat_value(work, &Mat::from_fn(rows, cols, |i, j| vals[i * cols + j]), Meta::default()));
    }
    Ok(scalar_value(f(x.real_number()?)?, Meta::default()))
}

/// 스칼라·행렬 인수를 모두 펼친 실수 목록과 공통 단위(호환 검사, `builtin_p1` 의 median 과 같은 규칙).
pub(super) fn collect(work: &Work<'_>, args: &[Value]) -> Result<(Vec<f64>, Meta), Value> {
    let mut xs: Vec<f64> = Vec::new();
    let mut meta: Option<Meta> = None;
    for a in args {
        let (items, m): (Vec<f64>, Meta) = if matches!(a, Value::Matrix { .. }) {
            let (mat, m) = real_mat(work, a)?;
            ((0..mat.nrows()).flat_map(|i| (0..mat.ncols()).map(move |j| (i, j))).map(|(i, j)| mat[(i, j)]).collect(), m)
        } else {
            let (x, m) = a.real()?;
            (vec![x], m)
        };
        match &mut meta {
            None => meta = Some(m),
            Some(base) => {
                unit_result(base.compare(&m))?;
                base.period = base.period.merge(m.period);
            }
        }
        if xs.len().saturating_add(items.len()) > crate::MAX_ELEMENTS {
            return Err(crate::value::resource_limit());
        }
        work.tick()?;
        xs.extend(items);
    }
    let meta = meta.ok_or_else(|| error("domain_error", "통계 함수에 쓸 원소가 없습니다"))?;
    Ok((xs, meta))
}

/// 편차의 제곱·곱을 만드는 함수는 절대 온도(°C 같은 눈금값)를 거부한다(variance 와 같은 규칙).
pub(super) fn no_abs_temp(meta: &Meta) -> Result<(), Value> {
    if meta.affine == Affine::AbsTemp { Err(unit_error(UnitError::AbsoluteTemperature)) } else { Ok(()) }
}

/// 무차원 정수 `min` 이상(개수·차수·번호용). 행렬 원소 수 상한을 넘으면 거부.
pub(super) fn count(v: &Value, what: &str, min: f64) -> Result<usize, Value> {
    let c = whole(v.real_number()?)?;
    if (c as f64) < min || c > crate::MAX_ELEMENTS {
        return Err(error("domain_error", format!("{what}: {min} 이상 {} 이하의 정수여야 합니다", crate::MAX_ELEMENTS)));
    }
    Ok(c)
}

fn whole(x: f64) -> Result<usize, Value> {
    if x.fract() != 0.0 || !(0.0..9.0e15).contains(&x) {
        return Err(error("domain_error", format!("0 이상 정수가 필요합니다(받은 {x})")));
    }
    Ok(x as usize)
}

/// 시드: 0 이상 정수. 부동소수점이 정확히 담는 2^53 미만만 받는다.
pub(super) fn seed_of(v: &Value) -> Result<u64, Value> {
    let x = v.real_number()?;
    if x.fract() != 0.0 || !(0.0..9_007_199_254_740_992.0).contains(&x) {
        return Err(error("domain_error", "시드는 0 이상 2^53 미만의 정수여야 합니다"));
    }
    Ok(x as u64)
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::UnitTable;

    fn run(text: &str) -> Value {
        match pad_parse::parse(text, Kind::Fragment) {
            Ok(source) => evaluate(&source, &(), &UnitTable::builtin()).value,
            Err(e) => Value::Error { code: "parse".into(), msg: e.to_string(), origin: None },
        }
    }

    fn real(text: &str) -> f64 {
        match run(text) {
            Value::Quantity { v, .. } => v,
            _ => f64::NAN,
        }
    }

    fn entries(text: &str) -> Vec<f64> {
        match run(text) {
            Value::Matrix { data, .. } => data.iter().map(|z| z.re).collect(),
            _ => Vec::new(),
        }
    }

    fn code(text: &str) -> String {
        match run(text) {
            Value::Error { code, .. } => code,
            other => format!("오류 아님 {other:?}"),
        }
    }

    /// 스칼라·행렬 결과가 단위(무차원 아님)를 가졌는지.
    fn has_unit(text: &str) -> bool {
        match run(text) {
            Value::Quantity { meta, .. } | Value::Matrix { meta, .. } => !meta.dim.is_dimensionless(),
            _ => false,
        }
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    #[test]
    fn golden_normal_and_t_tables() {
        // 표준정규 Φ(1.96)=0.9750021048517795, φ(0)=1/√(2π) (NIST/Abramowitz-Stegun 표 26.1).
        // statrs 0.19 의 정규 누적은 절대 오차 약 1e-12 (실측 1.1e-12)라 1e-11 로 대조한다.
        close(real("pnorm(1.96,0,1)"), 0.9750021048517795, 1e-11);
        close(real("dnorm(0,0,1)"), 0.3989422804014327, 1e-14);
        close(real("qnorm(0.975,0,1)"), 1.959963984540054, 1e-9);
        // t 분포 자유도 10 의 양측 5% 임계값 2.228138851986274 (통계표 t_{0.975,10}).
        close(real("qt(0.975,10)"), 2.228138851986274, 1e-9);
        // 카이제곱 자유도 1 의 95% 점 3.841458820694124, 이항 B(10,0.5) P(X=5)=252/1024.
        close(real("qchisq(0.95,1)"), 3.841458820694124, 1e-9);
        close(real("dbinom(5,10,0.5)"), 252.0 / 1024.0, 1e-14);
        close(real("ppois(2,3)"), (-3.0f64).exp() * (1.0 + 3.0 + 4.5), 1e-14);
        // Mathcad 규약: dgamma(x,s) 는 척도 1, dweibull(x,s) 도 척도 1 (지수 분포 s=1 과 같다).
        close(real("dgamma(2,3)"), 2.0f64.powi(2) * (-2.0f64).exp() / 2.0, 1e-14);
        close(real("dweibull(0.5,1)"), (-0.5f64).exp(), 1e-14);
    }

    #[test]
    fn regression_vector_arguments_map_elementwise() {
        let v = entries("pnorm([0,1.96],0,1)");
        close(v[0], 0.5, 1e-15);
        close(v[1], 0.9750021048517795, 1e-11);
        assert_eq!(real("dunif(0.5,0,2)"), 0.5);
    }

    #[test]
    fn edge_distribution_errors() {
        assert_eq!(code("qnorm(1.5,0,1)"), "domain_error");
        assert_eq!(code("dnorm(0,0,-1)"), "domain_error");
        assert_eq!(code("pnorm(1 m,0,1)"), "unit_mismatch");
        assert_eq!(code("rnorm(5,0,1)"), "arity_error"); // 시드 필수
        assert_eq!(code("rnorm(0,0,1,1)"), "domain_error");
        assert_eq!(code("rnorm(3,0,1,1.5)"), "domain_error");
        assert_eq!(code("qpois(1,3)"), "domain_error"); // 상한 없는 분포의 p=1
    }

    #[test]
    fn regression_seeded_random_is_reproducible() {
        let a = entries("rnorm(1000,2,3,42)");
        assert_eq!(a, entries("rnorm(1000,2,3,42)"));
        assert_ne!(a, entries("rnorm(1000,2,3,43)"));
        let m = a.iter().sum::<f64>() / a.len() as f64;
        close(m, 2.0, 0.5); // 표준오차 3/√1000 ≈ 0.095 의 5배
        assert!(entries("runif(500,1,2,7)").iter().all(|&x| (1.0..2.0).contains(&x)));
        // weibull 은 모양 하나만 줘도 되고 척도를 주면 달라진다.
        assert_ne!(entries("rweibull(4,2,5)"), entries("rweibull(4,2,3,5)"));
    }

    #[test]
    fn golden_descriptive_statistics() {
        // 손 계산: {2,4,4,4,5,5,7,9} 평균 5, 최빈 4, 표본 공분산(x,x)=분산=32/7.
        let d = "[2,4,4,4,5,5,7,9]";
        close(real(&format!("mean({d})")), 5.0, 1e-15);
        close(real(&format!("mode({d})")), 4.0, 0.0);
        close(real(&format!("covariance({d},{d})")), 32.0 / 7.0, 1e-13);
        close(real(&format!("pcovariance({d},{d})")), 4.0, 1e-13);
        // Mathcad 도움말 Example: Location Estimators — percentile(X,0.9)=9.8 (type 6), 같은 자료 type 7 quantile 은 9.0.
        close(real("percentile([0,1,2,3,4,5,6,7,8,9,10],0.9)"), 9.8, 1e-12);
        close(real("quantile([0,1,2,3,4,5,6,7,8,9,10],0.9)"), 9.0, 1e-12);
        // 완전한 선형 관계는 상관 1, 순위 상관도 1.
        close(real("corr([1,2,3,4],[2,4,6,8])"), 1.0, 1e-15);
        close(real("spearman([1,2,3,4],[1,8,27,64])"), 1.0, 1e-15);
        // 대칭 자료의 왜도 0. 첨도는 Excel KURT({1,2,3,4,5}) = -1.2.
        close(real("skew([1,2,3,4,5])"), 0.0, 1e-14);
        close(real("kurt([1,2,3,4,5])"), -1.2, 1e-13);
    }

    #[test]
    fn regression_units_follow_statistics() {
        close(real("mean([1 m,3 m])/1 m"), 2.0, 1e-15);
        assert!(has_unit("mean([1 m,3 m])"));
        assert!(has_unit("covariance([1 m,2 m,4 m],[1 s,2 s,3 s])")); // m·s
        assert!(!has_unit("corr([1 m,2 m,4 m],[1 s,2 s,3 s])"));
        assert!(has_unit("mcsummary([1 m,2 m,4 m])"));
        assert_eq!(code("mean(1 m,2 s)"), "unit_mismatch");
    }

    #[test]
    fn edge_empty_and_nonfinite_inputs() {
        assert_eq!(code("quantile([1,2,3],1.5)"), "domain_error");
        assert_eq!(code("mode([1,2,3])"), "domain_error");
        assert_eq!(code("corr([1,2],[1,2,3])"), "domain_error");
        assert_eq!(code("histogram([1,2,3],0)"), "domain_error");
        assert_eq!(code("mcsummary([1])"), "domain_error");
    }

    #[test]
    fn golden_histogram_and_mc_summary() {
        assert_eq!(entries("histogram([1,2,3,4],2)"), [2.0, 2.0]);
        assert_eq!(entries("histedges([1,2,3,4],3)"), [1.0, 2.0, 3.0, 4.0]);
        // {1..5}: 평균 3, 표본 표준편차 √2.5, 표준오차 √0.5, 중앙값 3, type 7 5% 분위 1.2.
        let s = entries("mcsummary([1,2,3,4,5])");
        close(s[0], 3.0, 1e-15);
        close(s[1], 2.5f64.sqrt(), 1e-14);
        close(s[2], 0.5f64.sqrt(), 1e-14);
        close(s[3], 3.0 - 1.96 * 0.5f64.sqrt(), 1e-13);
        close(s[7], 3.0, 0.0);
        close(s[8], 1.2, 1e-14);
        close(s[9], 4.8, 1e-14);
        // 난수 표본 요약: 평균이 모평균 근처.
        close(entries("mcsummary(rnorm(2000,10,1,1))")[0], 10.0, 0.2);
    }

    #[test]
    fn golden_doe_designs() {
        // Montgomery 6.2: 2^2 표준 순서(행 = 실험, 첫 인자가 빨리 바뀜).
        assert_eq!(entries("fullfact(2)"), [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0]);
        assert_eq!(entries("fullfact(2,3)").len(), 18); // 3^2 = 9 행 x 2 열, 수준 -1/0/+1
        assert_eq!(entries("fullfact(2,[2,3])")[..4], [-1.0, -1.0, 1.0, -1.0]);
        // Montgomery 8.2: 2^(3-1), C=AB.
        assert_eq!(entries("fractfact(2,[1,2])"), [-1.0, -1.0, 1.0, 1.0, -1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, 1.0]);
        // Montgomery 11.4: k=2 회전 가능 α=(2^2)^(1/4), 행 4+4+중심 3 = 11.
        let c = entries("ccd(2,3)");
        assert_eq!(c.len(), 22);
        close(c[8], -(4.0f64.powf(0.25)), 1e-14);
        // 주효과: y=[1,3,2,6] (A: -,+,-,+  B: -,-,+,+) → A ((3+6)-(1+2))/2 = 3, B ((2+6)-(1+3))/2 = 2.
        assert_eq!(entries("maineffects(fullfact(2),[1;3;2;6])"), [3.0, 2.0]);
        // doescale: -1/+1 → 열마다 [10,20] 와 [0,4]
        assert_eq!(entries("doescale(fullfact(2),[10,0],[20,4])"), [10.0, 0.0, 20.0, 0.0, 10.0, 4.0, 20.0, 4.0]);
    }

    #[test]
    fn regression_lhs_is_seeded_and_stratified() {
        let a = entries("lhs(5,2,9)");
        assert_eq!(a, entries("lhs(5,2,9)"));
        for col in 0..2 {
            let mut cells: Vec<usize> = (0..5).map(|r| (a[r * 2 + col] * 5.0) as usize).collect();
            cells.sort_unstable();
            assert_eq!(cells, [0, 1, 2, 3, 4]); // 열마다 5칸에 정확히 한 점
        }
        assert_eq!(code("fullfact(0)"), "domain_error");
        assert_eq!(code("fullfact(65)"), "domain_error");
        assert_eq!(code("fractfact(2,[1,3])"), "domain_error");
        assert_eq!(code("ccd(1,3)"), "domain_error");
    }
}
