"""기호 미적분·변환 키워드(W2-12 S3): docs/symbolic-keywords.md 5.2~7절. 처리기 모양은 sympy_sidecar.OPS 주석.

요청 모양(정의서 1.1): ``vars`` = 대상 변수(첫째가 주변수), ``args`` = 인수 AST 목록, ``mods`` = 수식어 낱말 목록.
 diff     vars=[x…] (여럿이면 편미분), args=[n]? (차수)
 integrate vars=[x], args=[]|[a, b], mods ∋ standard
 limit    vars=[x], args=[점, Dir?]   (Dir 없으면 양쪽)
 laplace·fourier·ztrans·inv*  vars=[원변수, 새변수?]  (생략하면 t→s, t→ω, n→z / 역은 그 반대)
 cauchy   vars=[x], args=[a, b]
 isContinuous·discontPoints  vars=[x], args=[Interval?]
 extrema  vars=[x], args=[Interval?], mods ∋ local/global × Extrema/Minima/Maxima
"""
from __future__ import annotations

import sympy as sp
from sympy.calculus.util import continuous_domain, maximum, minimum, stationary_points

import sym_ast


class _Err(Exception):
    """입력 오류 — 응답은 kind=error."""


def _op(fn):
    def run(e, syms, req, ctx):
        try:
            return fn(e, syms, req, ctx)
        except _Err as error:
            return {"kind": "error", "note": str(error)}
        except NotImplementedError as error:  # SymPy 가 이 식을 다룰 방법이 없음
            return {"kind": "unsupported", "note": " ".join(str(error).split()) or "SymPy 가 지원하지 않는 식입니다."}
    return run


def _sym(name, ctx):
    return sp.Symbol(name, **ctx.assume.get(name, {}))


def _var(e, syms):
    """주변수. 안 주면 자유 기호가 하나일 때만 그것(모호하면 error, 정의서 4.1)."""
    if syms:
        return syms[0]
    free = sorted(e.free_symbols, key=str)
    if len(free) == 1:
        return free[0]
    raise _Err("변수를 정할 수 없습니다(변수가 모호하거나 없음).")


def _args(req, ctx, n_min, n_max):
    raw = req.get("args", [])
    if not (isinstance(raw, list) and n_min <= len(raw) <= n_max):
        raise _Err(f"인수 개수는 {n_min}~{n_max} 개여야 합니다.")
    try:
        return [sym_ast.from_sexpr(a, ctx) for a in raw]
    except ValueError as error:
        raise _Err(f"인수 오류: {error}") from error


def _mods(req):
    mods = req.get("mods", [])
    if not (isinstance(mods, list) and all(isinstance(m, str) for m in mods)):
        raise _Err("mods 는 문자열 목록이어야 합니다.")
    return mods


def _expr(result, ctx, **extra):
    try:
        return {"kind": "expr", "expr": sym_ast.to_sexpr(result, ctx), "latex": sp.latex(result), **extra}
    except sym_ast.Unsupported as error:
        return {"kind": "unsupported", "note": str(error)}


def _back(kind, result, ctx, note):
    """미평가 식을 expr 에 되돌려 주는 unsupported/partial 응답."""
    out = {"kind": kind, "note": note}
    try:
        out["expr"] = sym_ast.to_sexpr(result, ctx)
    except sym_ast.Unsupported:
        pass
    return out


# ---- 6.1 미분·적분·극한·코시 --------------------------------------------------------------

@_op
def _diff(e, syms, req, ctx):
    order = _args(req, ctx, 0, 1)
    if not order:
        return _expr(sp.diff(e, *(syms or [_var(e, syms)])), ctx)
    if len(syms) > 1 or not (order[0].is_Integer and order[0] > 0):
        raise _Err("차수 인수는 변수 하나에 양의 정수여야 합니다.")
    return _expr(sp.diff(e, _var(e, syms), order[0]), ctx)


def _king(g, x, a, b):
    """King 규칙(정의서 6.1): g(x)+g(a+b-x)=1 이면 (b-a)/2. 분모가 구간에서 0 이 될 수 있으면 'partial'."""
    if not (a.is_finite and b.is_finite) or sp.simplify(g + g.subs(x, a + b - x, simultaneous=True)) != 1:
        return None
    zeros = sp.solveset(sp.fraction(sp.together(g))[1], x, sp.Interval(a, b))
    return "partial" if zeros != sp.S.EmptySet else (b - a) / 2


@_op
def _integrate(e, syms, req, ctx):
    x = _var(e, syms)
    bounds = _args(req, ctx, 0, 2)
    if len(bounds) == 1:
        raise _Err("정적분 한계는 a, b 두 개여야 합니다.")
    if not bounds:
        result = sp.integrate(e, x)
        if result.has(sp.Integral):
            return _back("unsupported", sp.Integral(e, x), ctx, "닫힌 꼴의 부정적분을 얻지 못했습니다.")  # NonElementaryIntegral 은 허용 목록 밖
        return _expr(result + sp.Symbol("_z1") if "standard" in _mods(req) else result, ctx)
    a, b = bounds
    king = _king(e, x, a, b)
    if king == "partial":
        return _back("partial", sp.Integral(e, (x, a, b)), ctx,
                     "King 규칙 형이지만 피적분 분모가 구간에서 0 이 될 수 있어 쓰지 않았습니다.")
    if king is not None:
        return _expr(king, ctx, note="King 규칙")
    result = sp.integrate(e, (x, a, b))
    if result.has(sp.Integral, sp.Piecewise, sp.nan):
        return _back("unsupported", sp.Integral(e, (x, a, b)), ctx, "정적분을 얻지 못했습니다(특이점이면 cauchy 를 시도).")
    return _expr(result, ctx)


@_op
def _limit(e, syms, req, ctx):
    x = _var(e, syms)
    point, *rest = _args(req, ctx, 1, 2)
    direction = rest[0].name if rest else "+-"  # Dir 노드는 이름이 '+' '-' '+-' 인 기호
    try:
        result = sp.limit(e, x, point, direction)
    except ValueError as error:  # 좌우 극한이 달라 SymPy 가 거부
        raise _Err(f"극한이 존재하지 않습니다: {error}") from error
    if result.has(sp.Limit):
        return _back("unsupported", result, ctx, "극한을 얻지 못했습니다.")
    return _expr(result, ctx)


@_op
def _cauchy(e, syms, req, ctx):
    """코시 주값(정의서 6.1): 구간 안 특이점 하나 c 에서 lim_{ε→0+} [F(c-ε)-F(a)+F(b)-F(c+ε)]."""
    x = _var(e, syms)
    a, b = _args(req, ctx, 2, 2)
    inner = [c for c in sp.singularities(e, x) if c.is_real and bool(a < c) and bool(c < b)]
    if len(inner) > 1:
        return {"kind": "unsupported", "note": "특이점이 둘 이상인 코시 주값은 아직 지원하지 않습니다."}
    if not inner:
        return _integrate(e, syms, req, ctx)
    c, eps = inner[0], sp.Symbol("ε", positive=True)
    F = sp.integrate(e, x)
    if F.has(sp.Integral):
        return _back("unsupported", sp.Integral(e, (x, a, b)), ctx, "부정적분을 얻지 못했습니다.")
    value = sp.limit(F.subs(x, c - eps) - F.subs(x, a) + F.subs(x, b) - F.subs(x, c + eps), eps, 0, "+")
    if value.has(eps, sp.Limit) or value is sp.nan:
        return {"kind": "unsupported", "note": "코시 주값이 수렴하지 않거나 얻지 못했습니다."}
    return _expr(sp.simplify(value), ctx)


# ---- 5.2 변환 ----------------------------------------------------------------------------

def _pair(e, syms, ctx, default_src, dst):
    """(원변수, 새변수). 원변수는 vars[0] > 기본 이름이 식에 있으면 그것 > 자유 기호가 하나면 그것."""
    src = syms[0] if syms else next((s for s in e.free_symbols if s.name == default_src), None) or _var(e, syms)
    return src, syms[1] if len(syms) > 1 else _sym(dst, ctx)


def _first_branch(r):
    return r.args[0].args[0] if isinstance(r, sp.Piecewise) else r  # 정의서 5.2: Piecewise 는 첫(수렴) 가지


def _done(r, ctx, unevaluated):
    return _back("unsupported", r, ctx, "닫힌 꼴의 변환을 얻지 못했습니다.") if r.has(unevaluated) else _expr(r, ctx)


@_op
def _laplace(e, syms, req, ctx):
    t, s = _pair(e, syms, ctx, "t", "s")
    r = sp.laplace_transform(e, t, s)
    if not isinstance(r, tuple):
        return _done(r, ctx, sp.LaplaceTransform)
    out = _done(r[0], ctx, sp.LaplaceTransform)  # (F, 수렴 abscissa, 조건)
    if out["kind"] == "expr":
        out["note"] = f"수렴 조건: Re({s}) > {r[1]}, {r[2]}"
    return out


@_op
def _invlaplace(e, syms, req, ctx):
    s, t = _pair(e, syms, ctx, "s", "t")
    r = sp.inverse_laplace_transform(e, s, t)
    return _done(r.replace(sp.Heaviside(t), 1), ctx, sp.InverseLaplaceTransform)  # t>0 로 보고 Heaviside(t) 인수를 뗀다


@_op
def _fourier(e, syms, req, ctx):
    t, w = _pair(e, syms, ctx, "t", "ω")
    nu = sp.Symbol("ν_")
    r = sp.fourier_transform(e, t, nu)  # SymPy 정의 e^(-2πiνt) -> ν=ω/(2π) 이면 e^(-iωt)
    return _done(_first_branch(r).subs(nu, w / (2 * sp.pi)), ctx, sp.FourierTransform)


@_op
def _invfourier(e, syms, req, ctx):
    """SymPy 의 역푸리에는 t>0 쪽 가지만 주고(exp(-|t|) 를 exp(-t) 로) 상수는 못 풀어서 둘을 보정한다."""
    w, t = _pair(e, syms, ctx, "ω", "t")
    if not e.has(w):
        return _expr(e * sp.DiracDelta(t), ctx)  # (1/2π)∫c e^(iωt)dω = c·δ(t)
    nu = sp.Symbol("ν_")
    h = e.subs(w, 2 * sp.pi * nu)  # ∫H(ν)e^(2πiνt)dν = (1/2π)∫G(ω)e^(iωt)dω
    r = _first_branch(sp.inverse_fourier_transform(h, nu, t))
    if r.has(sp.InverseFourierTransform):
        return _back("unsupported", r, ctx, "닫힌 꼴의 역푸리에 변환을 얻지 못했습니다.")
    even = sp.simplify(h - h.subs(nu, -nu)) == 0  # 짝함수의 역은 짝함수: t<0 쪽을 |t| 로 이어 붙인다
    for cand in ([r.subs(t, sp.Abs(t))] if even else []) + [r]:
        if sp.simplify(_first_branch(sp.fourier_transform(cand, t, nu)) - h) == 0:  # 앞변환으로 되돌려 맞는 것만 낸다
            return _expr(cand, ctx)
    return _back("unsupported", r, ctx, "역변환을 앞변환으로 검증하지 못했습니다(t<0 쪽 가지 불명).")


@_op
def _ztrans(e, syms, req, ctx):
    n, z = _pair(e, syms, ctx, "n", "z")
    r = sp.summation(e * z ** -n, (n, 0, sp.oo))
    if isinstance(r, sp.Piecewise):
        value, cond = r.args[0]
        return _expr(sp.simplify(value), ctx, note=f"수렴 조건: {cond}")
    return _done(sp.simplify(r), ctx, sp.Sum)


@_op
def _invztrans(e, syms, req, ctx):
    """F(z)/z 를 부분분수로 나눠 표 셋(z/(z-a)->a^n, z/(z-a)^2->n a^(n-1))만 되돌린다(정의서 5.2)."""
    z, n = _pair(e, syms, ctx, "z", "n")
    out = 0
    for term in sp.Add.make_args(sp.apart(e / z, z)):
        coeff, rest = term.as_independent(z)
        base, k = rest.as_base_exp()
        if not (base.has(z) and k in (-1, -2) and sp.Poly(base, z).degree() == 1):
            return {"kind": "unsupported", "note": f"표(z/(z-a), z/(z-a)^2)에 없는 항: {term}"}
        p, q = sp.Poly(base, z).all_coeffs()
        a, coeff = -q / p, coeff * p ** k
        if a == 0:
            return {"kind": "unsupported", "note": "a=0 항은 표에 없습니다."}
        out += coeff * (a ** n if k == -1 else n * a ** (n - 1))
    return _expr(out, ctx)


# ---- 4.1 ODE ------------------------------------------------------------------------------

@_op
def _dsolve(e, syms, req, ctx):
    """``y'' + y = 0 -> dsolve, y(0)=0, y'(0)=1``: 식(또는 식 목록)·초기조건 인수·미지 함수 기호를 sym_ast.solve_ode 로(정의서 4.1)."""
    try:
        sols = sym_ast.solve_ode(list(e.args) if isinstance(e, sp.Tuple) else [e], [*_args(req, ctx, 0, 16), *syms])
    except sym_ast.Unsupported as error:
        return _back("unsupported", e, ctx, str(error))
    return _expr(sols[0] if len(sols) == 1 else sp.Tuple(*sols), ctx)


# ---- 6.2 함수 분석 ------------------------------------------------------------------------

def _analysis(e, syms, req, ctx):
    """(실수 변수로 바꾼 f, 그 변수, 구간). 연속·극값은 실수 정의역에서 따진다."""
    x = _var(e, syms)
    xr = sp.Symbol(x.name, real=True)
    interval = (_args(req, ctx, 0, 1) or [sp.S.Reals])[0]
    if not isinstance(interval, sp.Interval):
        raise _Err("구간 인수는 Interval 이어야 합니다.")
    return e.subs(x, xr), xr, interval


@_op
def _is_continuous(e, syms, req, ctx):
    f, x, interval = _analysis(e, syms, req, ctx)
    return _expr(sp.true if continuous_domain(f, x, interval) == interval else sp.false, ctx)


@_op
def _discont_points(e, syms, req, ctx):
    f, x, interval = _analysis(e, syms, req, ctx)
    bad = interval - continuous_domain(f, x, interval)
    if bad is sp.S.EmptySet or isinstance(bad, sp.FiniteSet):
        return _expr(bad, ctx)
    return _back("unsupported", bad, ctx, "불연속점이 유한 개가 아닙니다(구간 포함).")


_EXTREMA = ("localExtrema", "localMinima", "localMaxima", "globalExtrema", "globalMinima", "globalMaxima")


def _rows(pairs):
    return sp.Tuple(*(sp.Tuple(*p) for p in pairs))


def _local(f, x, interval, want):
    """정류점을 이계도함수로 분류: (원하는 행, 분류 못 한 점). 정류점의 닫힌 꼴이 없으면 None."""
    pts = stationary_points(f, x, interval)
    if not isinstance(pts, sp.FiniteSet):
        return None
    f2, rows, unsure = sp.diff(f, x, 2), [], []
    for p in pts:  # FiniteSet 은 오름차순
        curv = f2.subs(x, p)
        kind = "minima" if curv.is_positive else "maxima" if curv.is_negative else None
        if kind is None:
            unsure.append(p)
        elif kind in want:
            rows.append((p, f.subs(x, p)))
    return rows, unsure


def _global(f, x, interval, want):
    """행 [위치, 값]. 값이 무한이거나 위치를 못 얻으면 값만 한 칸 행(정의서 6.2)."""
    rows = []
    for name, fn in (("minima", minimum), ("maxima", maximum)):
        if name in want:
            v = fn(f, x, interval)
            where = sp.solveset(sp.Eq(f, v), x, interval) if v.is_finite else None
            rows += [(p, v) for p in where] if isinstance(where, sp.FiniteSet) and where else [(v,)]
    return rows


@_op
def _extrema(e, syms, req, ctx):
    word = next((m for m in _mods(req) if m in _EXTREMA), None)
    if word is None:
        raise _Err(f"수식어로 {', '.join(_EXTREMA)} 중 하나가 필요합니다.")
    f, x, interval = _analysis(e, syms, req, ctx)
    want = ("minima", "maxima") if word.endswith("Extrema") else (word[-6:].lower(),)
    if word.startswith("global"):
        return _expr(_rows(_global(f, x, interval, want)), ctx)
    got = _local(f, x, interval, want)
    if got is None:
        return {"kind": "unsupported", "note": "정류점의 닫힌 꼴을 얻지 못했습니다."}
    rows, unsure = got
    out = _expr(_rows(rows), ctx)
    if unsure:  # f''=0 이라 분류 못 한 정류점(정의서 6.2)
        out.update(kind="partial", note=f"이계도함수가 0 이라 분류하지 못한 정류점: {unsure}")
    return out


OPS = {"diff": _diff, "integrate": _integrate, "limit": _limit, "cauchy": _cauchy,
       "laplace": _laplace, "invlaplace": _invlaplace, "fourier": _fourier, "invfourier": _invfourier,
       "ztrans": _ztrans, "invztrans": _invztrans, "dsolve": _dsolve,
       "isContinuous": _is_continuous, "discontPoints": _discont_points, "extrema": _extrema,
       "getVariables": lambda e, syms, req, ctx: sp.Tuple(*sorted(e.free_symbols, key=str)),
       "hasVariables": lambda e, syms, req, ctx: sp.true if e.free_symbols else sp.false}
