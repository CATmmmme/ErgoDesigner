//! PDE 함수: 2D 타원 `relax`·`multigrid`(pad-num `pde::elliptic`)와 1D 과도 `pdesolve`·`numol`(pad-num `pde::mol`, 선 방법). 이름은 PTC Mathcad 를 따른다.
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/pde_solver.html
//!
//! - `relax(a, b, c, d, e, f, u, rjac)`: 점마다 a·u[j+1][k] + b·u[j-1][k] + c·u[j][k+1] + d·u[j][k-1] + e·u[j][k] = f[j][k].
//! - `multigrid(M, ncycle)`: u_xx + u_yy = ρ, 단위 정사각, M 테두리 = 경계값·안쪽 = ρ.
//!
//! 단위: 행렬은 무차원만 받는다(`unit_mismatch`) — 계수·원천·경계값 단위를 일관되게 풀 규약이 Mathcad 에도 없다.
//!
//! 1D 과도(`u_t = F(x, t, u, u_x, u_xx)`, 공간 등간격 2차 중앙 차분 + 시간 Radau5):
//! - `pdesolve(F, init, ltype, left, rtype, right, x_endpts, t_endpts[, xpts[, tpts]])`: `F`·`init(x)`·경계 함수 `left(t)`·`right(t)` 는 스칼라를 주고받는다.
//! - `numol(F, init, ltype, left, rtype, right, x_endpts, t_endpts[, xpts[, tpts]])`: 연립. `u`·`u_x`·`u_xx` 는 방정식 수 길이의 열벡터를 받고 `F`·`init`·경계 함수는 그 길이의 벡터를 돌려준다.
//! - `ltype`·`rtype` 은 문자열 "Dirichlet"(값 u = g(t)) 또는 "Neumann"(기울기 u_x = g(t), +x 방향). 모든 방정식에 같은 종류.
//! - `x_endpts`·`t_endpts` 는 `[시작, 끝]` 두 값, `xpts`(≥3)·`tpts`(≥2) 는 끝점을 포함한 점 수(기본 101·101, pad-num `Grid` 규약).
//!
//! 결과: tpts × xpts 행렬(행 = 시각, 열 = 위치, 0 행 = 시각 t0 의 초기값). `numol` 은 방정식마다의 행렬을 옆으로 이어 붙인다(tpts × (neq·xpts)).
//! Mathcad 와 달리 풀이는 `u(x, t)` 함수가 아니라 값(행렬)이다 — 클로저를 담는 값 종류가 없다. 모든 인수·함수 값은 무차원(`unit_mismatch`).
//! `pdesolve` 는 pad-num 의 `pdesolve`(= 방정식 하나짜리 `numol`)와 같은 계산이라 같은 `numol` 길로 부른다.
use super::{
    convert::{CancelBridge, func_value, mat_value, num, real_mat, scalar_value, vec_value},
    ode::{Host, Remote, count, dimensionless_vec, offload, stiff_state_limit},
};
use crate::{
    Value,
    value::{MAX_ELEMENTS, Work, error, resource_limit},
};
use faer::Mat;
use pad_num::{
    ode::OdeTol,
    pde::{Bc, Grid},
};
use pad_units::Meta;

pub(super) const NAMES: &[&str] = &["relax", "multigrid", "pdesolve", "numol"];

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], origin: &Value) -> Result<Value, Value> {
    match (name, args) {
        ("relax", [a, b, c, d, e, f, u, rjac]) => {
            let [a, b, c, d, e, f, u] = [a, b, c, d, e, f, u].map(|m| dimensionless_mat(work, m));
            let (a, b, c, d, e, f, u) = (a?, b?, c?, d?, e?, f?, u?);
            let rjac = rjac.real_number()?;
            let cancel = CancelBridge::new();
            cancel.poll(work);
            let r = num(pad_num::pde::relax(&a, &b, &c, &d, &e, &f, &u, rjac, cancel.token()))?;
            Ok(mat_value(work, &r, Meta::default()))
        }
        ("multigrid", [m, ncycle]) => {
            let m = dimensionless_mat(work, m)?;
            let n = ncycle.real_number()?;
            if n.fract() != 0.0 || !(1.0..=1000.0).contains(&n) {
                return Err(error("domain_error", "ncycle 은 1 이상 1000 이하의 정수여야 합니다"));
            }
            let cancel = CancelBridge::new();
            cancel.poll(work);
            let r = num(pad_num::pde::multigrid(&m, n as usize, cancel.token()))?;
            Ok(mat_value(work, &r, Meta::default()))
        }
        ("pdesolve" | "numol", [f, init, lt, left, rt, right, xe, te, rest @ ..]) if rest.len() <= 2 => {
            transient(work, name == "pdesolve", [f, init, lt, left, rt, right], [xe, te], rest, origin)
        }
        _ => Err(super::arity(name)),
    }
}

/// `Remote` 로 풀이기에 보내는 요청. 풀이기 스레드는 값을 모르고 숫자만 주고받는다.
enum Ask {
    Rhs(f64, f64, Vec<f64>, Vec<f64>, Vec<f64>),
    Init(f64),
    /// (오른쪽 끝인가, 시각)
    Bc(bool, f64),
}

fn bc_kind(v: &Value) -> Result<bool, Value> {
    let Value::Str(s) = v else {
        return Err(error("type_error", "경계 종류는 \"Dirichlet\" 또는 \"Neumann\" 문자열이어야 합니다"));
    };
    match s.to_ascii_lowercase().as_str() {
        "dirichlet" => Ok(false),
        "neumann" => Ok(true),
        _ => Err(error("domain_error", "경계 종류는 \"Dirichlet\" 또는 \"Neumann\" 이어야 합니다")),
    }
}

fn endpoints(work: &Work<'_>, v: &Value) -> Result<[f64; 2], Value> {
    match dimensionless_vec(work, v)?[..] {
        [a, b] => Ok([a, b]),
        _ => Err(error("domain_error", "끝점은 [시작, 끝] 두 값이어야 합니다")),
    }
}

fn transient(work: &Work<'_>, single: bool, [f, init, lt, left, rt, right]: [&Value; 6], [xe, te]: [&Value; 2], rest: &[Value], origin: &Value) -> Result<Value, Value> {
    let (xe, te) = (endpoints(work, xe)?, endpoints(work, te)?);
    let mut grid = Grid::new(xe[0], xe[1], te[0], te[1]);
    if let Some(n) = rest.first() {
        grid.xpts = count(n, "xpts")?;
    }
    if let Some(n) = rest.get(1) {
        grid.tpts = count(n, "tpts")?;
    }
    let kinds = (bc_kind(lt)?, bc_kind(rt)?);
    let (f, init, left, right) = (func_value(work, f, origin)?, func_value(work, init, origin)?, func_value(work, left, origin)?, func_value(work, right, origin)?);
    let host = Host::new(work);
    let neq = if single { 1 } else { host.finish(host.vector(&init, &[scalar_value(grid.x0, Meta::default())]))?.len() };
    if grid.xpts.saturating_mul(grid.tpts).saturating_mul(neq) > MAX_ELEMENTS {
        return Err(resource_limit());
    }
    stiff_state_limit(grid.xpts.saturating_mul(neq))?; // 상태 수 상한: 디리클레 끝점이 빠지기 전의 neq×xpts
    let arg = |v: &[f64]| if single { scalar_value(v[0], Meta::default()) } else { vec_value(work, v, Meta::default()) };
    let serve = |q: Ask| match q {
        Ask::Rhs(x, t, u, ux, uxx) => {
            let (x, t) = (scalar_value(x, Meta::default()), scalar_value(t, Meta::default()));
            host.vector(&f, &[x, t, arg(&u), arg(&ux), arg(&uxx)])
        }
        Ask::Init(x) => host.vector(&init, &[scalar_value(x, Meta::default())]),
        Ask::Bc(at_right, t) => {
            let g = if at_right { &right } else { &left };
            host.run(g, &[scalar_value(t, Meta::default())], |v| match dimensionless_vec(work, &v)? {
                x if x.len() == neq => Ok(x),
                _ => Err(error("shape_error", "경계 함수는 방정식 수만큼의 값을 돌려줘야 합니다")),
            })
        }
    };
    let token = host.token();
    let solved = offload(
        move |remote: &Remote<Ask>| {
            // 경계 함수는 방정식마다 하나씩(pad-num `Bcf`) — 함수 하나의 벡터에서 e 번째를 고른다. 실패는 NaN 으로 두고 호출한 쪽이 담아 둔 오류가 먼저 보고된다.
            let side = |at_right: bool, e: usize| move |t: f64| remote.ask(Ask::Bc(at_right, t)).ok().and_then(|v| v.get(e).copied()).unwrap_or(f64::NAN);
            let (l, r): (Vec<_>, Vec<_>) = (0..neq).map(|e| (side(false, e), side(true, e))).unzip();
            fn pick(g: &(dyn Fn(f64) -> f64 + Sync), neumann: bool) -> Bc<'_> {
                if neumann { Bc::Neumann(g) } else { Bc::Dirichlet(g) }
            }
            let bcs: Vec<_> = l.iter().zip(&r).map(|(l, r)| (pick(l, kinds.0), pick(r, kinds.1))).collect();
            pad_num::pde::numol(
                &grid,
                neq,
                &|x, t, u: &[f64], ux: &[f64], uxx: &[f64]| remote.ask(Ask::Rhs(x, t, u.to_vec(), ux.to_vec(), uxx.to_vec())),
                &|x| remote.ask(Ask::Init(x)),
                &bcs,
                OdeTol::default(),
                token,
            )
        },
        serve,
    )?;
    let sol = host.finish(solved)?;
    let (rows, xpts) = (grid.tpts, grid.xpts);
    Ok(mat_value(work, &Mat::from_fn(rows, neq * xpts, |r, c| sol.u[c / xpts][(r, c % xpts)]), Meta::default()))
}

fn dimensionless_mat(work: &Work<'_>, v: &Value) -> Result<Mat<f64>, Value> {
    let (m, meta) = real_mat(work, v)?;
    if !meta.dim.is_dimensionless() {
        return Err(error("unit_mismatch", "PDE 격자 행렬은 무차원이어야 합니다"));
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::UnitTable;

    fn run(text: &str) -> Value {
        match pad_parse::parse(text, Kind::Fragment) {
            Ok(source) => evaluate(&source, &(), &UnitTable::builtin()).value,
            Err(e) => crate::value::error("parse_error", format!("{e:?}")),
        }
    }

    fn entries(v: &Value) -> Vec<f64> {
        match v {
            Value::Matrix { data, .. } => data.iter().map(|z| z.re).collect(),
            _ => Vec::new(), // 행렬이 아니면 빈 목록 — 값 단언이 실패한다
        }
    }

    fn code(v: &Value) -> &str {
        match v {
            Value::Error { code, .. } => code,
            _ => "",
        }
    }

    const O3: &str = "[1,1,1;1,1,1;1,1,1]";
    const E3: &str = "[-4,-4,-4;-4,-4,-4;-4,-4,-4]";
    const Z3: &str = "[0,0,0;0,0,0;0,0,0]";

    /// 3×3 라플라스: 안쪽 한 점이 네 이웃 평균. 이웃 1·2·3·6 → 3.
    #[test]
    fn golden_relax_and_multigrid_single_interior_point() {
        let u = "[0,1,0;3,0,6;0,2,0]";
        let r = entries(&run(&format!("relax({O3},{O3},{O3},{O3},{E3},{Z3},{u},0.5)")));
        assert!((r[4] - 3.0).abs() < 1e-10, "{r:?}");
        let m = entries(&run(&format!("multigrid({u},2)")));
        assert!((m[4] - 3.0).abs() < 1e-12, "{m:?}");
        assert_eq!((m[1], m[3], m[5], m[7]), (1.0, 3.0, 6.0, 2.0)); // 테두리 유지
    }

    #[test]
    fn regression_pde_unit_arity_and_shape_errors() {
        assert_eq!(code(&run("multigrid([1 m,1 m,1 m;1 m,1 m,1 m;1 m,1 m,1 m],2)")), "unit_mismatch");
        assert_eq!(code(&run(&format!("multigrid({Z3})"))), "arity_error");
        assert_eq!(code(&run(&format!("relax({O3},{O3},{O3},{O3},{E3},{Z3},{Z3},1)"))), "domain_error"); // rjac 범위
    }

    #[test]
    fn edge_pde_grid_and_cycle_errors() {
        assert_eq!(code(&run("multigrid([1,2;3,4],2)")), "domain_error"); // 2×2: 안쪽 점 없음
        assert_eq!(code(&run("multigrid([5],2)")), "domain_error"); // 1×1
        assert_eq!(code(&run(&format!("multigrid({Z3},0)"))), "domain_error");
        assert_eq!(code(&run(&format!("multigrid({Z3},1.5)"))), "domain_error");
        assert_eq!(code(&run(&format!("relax({O3},{O3},{O3},{O3},{Z3},{Z3},{Z3},0.5)"))), "singular"); // e = 0
    }
}
