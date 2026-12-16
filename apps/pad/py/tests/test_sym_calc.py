"""기호 미적분·변환 키워드 단위 시험(W2-12). 정답은 docs/symbolic-keywords.md 5.2~7절 예제의 손 검산값이다.

입력은 s-식 JSON 으로 sympy_sidecar.handle 에 넣고, 응답의 s-식을 SymPy 로 되조립해 기대값과 같은지 본다.
"""
import sys
from pathlib import Path

import pytest
import sympy as sp

PY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(PY))

import sym_ast  # noqa: E402
import sym_calc  # noqa: E402
import sympy_sidecar as sc  # noqa: E402

x, y, t, s, n, z, a, b = sp.symbols("x y t s n z a b")
w = sp.Symbol("ω")
X, Y, T, S, N, Z, W = (["Sym", k] for k in ("x", "y", "t", "s", "n", "z", "ω"))
A, B = ["Sym", "a"], ["Sym", "b"]


def num(k):
    return ["Num", str(k)]


def run(op, expr, vars=(), args=(), mods=()):
    return sc.handle({"type": "sym", "id": 1, "op": op, "expr": expr, "vars": list(vars), "args": list(args),
                      "mods": list(mods)})


def val(res):
    assert res["kind"] in ("expr", "partial"), res
    return sym_ast.from_sexpr(res["expr"], sym_ast.Ctx())


def expect(res, want):
    got = val(res)
    assert got == want or sp.simplify(got - want) == 0, f"{got} != {want}"


def interval(lo, hi):
    return ["Interval", lo, hi, ["Const", "false"], ["Const", "false"]]


PI = ["Const", "pi"]
OO = ["Const", "oo"]
HALF_PI = ["Mul", ["Rat", "1", "2"], PI]
D = lambda c: ["Dir", c]  # noqa: E731


# ---- 6.1 미분 ----------------------------------------------------------------------------

def test_diff_p1_cube():
    expect(run("diff", ["Pow", X, 3], ["x"]), 3 * x**2)


def test_diff_p1_chain_rule():
    expect(run("diff", ["sin", ["Pow", X, 2]], ["x"]), 2 * x * sp.cos(x**2))


def test_diff_order_partial_and_ambiguous():
    expect(run("diff", ["Pow", X, 3], ["x"], [num(2)]), 6 * x)
    expect(run("diff", ["Mul", ["Pow", X, 2], Y], ["x", "y"]), 2 * x)  # ∂²/∂x∂y (x²y) = 2x
    res = run("diff", ["Mul", X, Y])  # 변수 모호
    assert res["kind"] == "error" and res["note"]
    assert run("diff", ["Pow", X, 3], ["x"], [num(0)])["kind"] == "error"


# ---- 6.1 적분 ----------------------------------------------------------------------------

def test_integrate_p1_x_exp():
    expect(run("integrate", ["Mul", X, ["exp", X]], ["x"]), (x - 1) * sp.exp(x))


def test_integrate_p1_reciprocal_and_standard_constant():
    expect(run("integrate", ["Pow", X, -1], ["x"]), sp.log(x))
    res = run("integrate", ["Mul", X, ["exp", X]], ["x"], mods=["standard"])
    expect(res, (x - 1) * sp.exp(x) + sp.Symbol("_z1"))


def test_integrate_definite_sin_and_exp():
    expect(run("integrate", ["sin", X], ["x"], [num(0), PI]), 2)
    expect(run("integrate", ["exp", ["Mul", num(-1), X]], ["x"], [num(0), OO]), 1)


def test_integrate_unsupported_returns_unevaluated():
    res = run("integrate", ["Pow", X, X], ["x"])
    assert res["kind"] == "unsupported" and res["expr"][0] == "Integral"


def test_integrate_definite_divergent_is_unsupported():
    res = run("integrate", ["Pow", X, -1], ["x"], [num(-1), num(1)])
    assert res["kind"] == "unsupported" and "cauchy" in res["note"]


def test_king_rule_sin_over_sin_plus_cos():
    g = ["Mul", ["sin", X], ["Pow", ["Add", ["sin", X], ["cos", X]], -1]]
    res = run("integrate", g, ["x"], [num(0), HALF_PI])
    expect(res, sp.pi / 4)
    assert res["note"] == "King 규칙"


def test_king_rule_linear():
    g = ["Mul", X, ["Pow", ["Add", X, ["Add", num(4), ["Mul", num(-1), X]]], -1]]  # x/(x+(4-x))
    res = run("integrate", g, ["x"], [num(1), num(3)])
    expect(res, 1)
    assert res["note"] == "King 규칙"


def test_king_rule_zero_denominator_is_partial():
    g = ["Mul", ["Add", X, num(1)], ["Pow", ["Add", ["Mul", num(2), X], num(-2)], -1]]  # (x+1)/(2(x-1)), x=1 에서 분모 0
    res = run("integrate", g, ["x"], [num(0), num(2)])
    assert res["kind"] == "partial" and res["expr"][0] == "Integral"


# ---- 6.1 극한 ----------------------------------------------------------------------------

def test_limit_sinc():
    expect(run("limit", ["Mul", ["sin", X], ["Pow", X, -1]], ["x"], [num(0)]), 1)


def test_limit_one_sided():
    expect(run("limit", ["Pow", X, -1], ["x"], [num(0), D("+")]), sp.oo)
    expect(run("limit", ["Pow", X, -1], ["x"], [num(0), D("-")]), -sp.oo)


def test_limit_two_sided_mismatch_is_zoo():
    expect(run("limit", ["Pow", X, -1], ["x"], [num(0)]), sp.zoo)  # 좌 -oo, 우 oo -> SymPy 1.14 는 zoo


# ---- 6.1 cauchy --------------------------------------------------------------------------

def test_cauchy_p1_minus1_to_2():
    expect(run("cauchy", ["Pow", X, -1], ["x"], [num(-1), num(2)]), sp.log(2))


def test_cauchy_p1_shifted_pole():
    expect(run("cauchy", ["Pow", ["Add", X, num(-1)], -1], ["x"], [num(0), num(3)]), sp.log(2))


def test_cauchy_two_poles_unsupported_and_no_pole_is_plain_integral():
    res = run("cauchy", ["Pow", ["Add", ["Pow", X, 2], num(-1)], -1], ["x"], [num(-2), num(2)])
    assert res["kind"] == "unsupported"
    expect(run("cauchy", ["Pow", X, 2], ["x"], [num(0), num(3)]), 9)


# ---- 5.2 변환 ----------------------------------------------------------------------------

def test_laplace_p5_exp_t():
    res = run("laplace", ["exp", T], ["t"])
    expect(res, 1 / (s - 1))
    assert "수렴 조건" in res["note"]


def test_laplace_p5_t():
    expect(run("laplace", T, ["t"]), 1 / s**2)


def test_invlaplace_p5_exp():
    expect(run("invlaplace", ["Pow", ["Add", S, num(-1)], -1], ["s"]), sp.exp(t))


def test_invlaplace_p5_ramp():
    expect(run("invlaplace", ["Pow", S, -2], ["s"]), t)


def test_fourier_p5_exp_abs():
    expect(run("fourier", ["exp", ["Mul", num(-1), ["Abs", T]]], ["t"]), 2 / (1 + w**2))


def test_fourier_p5_delta():
    expect(run("fourier", ["DiracDelta", T], ["t"]), 1)


def test_invfourier_p5_exp_abs_pair():
    expect(run("invfourier", ["Mul", num(2), ["Pow", ["Add", num(1), ["Pow", W, 2]], -1]], ["ω"]), sp.exp(-sp.Abs(t)))


def test_invfourier_p5_one():
    expect(run("invfourier", num(1), ["ω"]), sp.DiracDelta(t))


def test_ztrans_p5_geometric():
    res = run("ztrans", ["Pow", A, N], ["n"])
    expect(res, z / (z - a))
    assert "수렴 조건" in res["note"]


def test_ztrans_p5_n():
    expect(run("ztrans", N, ["n"]), z / (z - 1) ** 2)


def test_invztrans_p5_geometric():
    expect(run("invztrans", ["Mul", Z, ["Pow", ["Add", Z, ["Mul", num(-1), A]], -1]], ["z"]), a**n)


def test_invztrans_p5_ramp():
    expect(run("invztrans", ["Mul", Z, ["Pow", ["Add", Z, num(-1)], -2]], ["z"]), n)


def test_invztrans_outside_table_is_unsupported():
    for e in (["Mul", Z, ["Pow", ["Add", Z, num(-1)], -3]], ["Add", Z, num(1)]):  # 3중근, 다항식
        assert run("invztrans", e, ["z"])["kind"] == "unsupported"


def test_transform_without_closed_form_is_unsupported_not_error():
    assert run("laplace", ["tan", T], ["t"])["kind"] == "unsupported"


def test_transform_default_variable_names():
    expect(run("laplace", T), 1 / s**2)  # vars 생략: 식에 t 가 있으면 t


# ---- 4.1 dsolve (미지 함수 Fn·Derivative·Subs 노드, W3-S5) ----------------------------------

yf = sp.Function("y")
YX = ["Fn", "y", X]
D1 = ["Derivative", YX, X]
D2 = ["Derivative", YX, X, num(2)]
_z1, _z2 = sp.symbols("_z1 _z2")


def sol_of(res):
    assert res["kind"] == "expr", res
    return sym_ast.from_sexpr(res["expr"], sym_ast.Ctx())


def test_dsolve_p4_general_solution_constant_renamed():
    res = run("dsolve", ["Equal", ["Add", D1, YX], X])
    assert sol_of(res) == sp.Eq(yf(x), x - 1 + _z1 * sp.exp(-x))


def test_dsolve_p4_second_order_has_two_constants_in_order():
    res = run("dsolve", ["Equal", ["Add", D2, YX], num(0)])
    assert sol_of(res) == sp.Eq(yf(x), _z1 * sp.sin(x) + _z2 * sp.cos(x))


def test_dsolve_p4_initial_conditions():
    res = run("dsolve", ["Equal", D1, YX], args=[["Equal", ["Fn", "y", num(0)], num(1)]])
    assert sol_of(res) == sp.Eq(yf(x), sp.exp(x))
    ics = [["Equal", ["Fn", "y", num(0)], num(0)], ["Equal", ["Subs", D1, ["List", X], ["List", num(0)]], num(1)]]
    assert sol_of(run("dsolve", ["Equal", ["Add", D2, YX], num(0)], args=ics)) == sp.Eq(yf(x), sp.sin(x))


def test_dsolve_unsolvable_is_unsupported_and_echoes_the_equation():
    eq = ["Equal", D2, ["Add", X, ["Mul", YX, D1]]]  # y'' = x + y y' (SymPy 1.14 가 못 푼다)
    res = run("dsolve", eq)
    assert res["kind"] == "unsupported" and res["note"]
    assert sym_ast.from_sexpr(res["expr"], sym_ast.Ctx()) == sym_ast.from_sexpr(eq, sym_ast.Ctx())  # 항 순서는 정규화


def test_dsolve_without_unknown_function_is_unsupported():
    assert run("dsolve", ["Equal", ["Add", X, Y], num(0)], ["x"])["kind"] == "unsupported"


def test_dsolve_keeps_a_user_symbol_named_c1():
    res = run("dsolve", ["Equal", D1, ["Sym", "C1"]])
    assert sol_of(res) == sp.Eq(yf(x), sp.Symbol("C1") * x + _z1)


# ---- 6.2 함수 분석 -----------------------------------------------------------------------

def test_is_continuous_p6():
    expect(run("isContinuous", ["Pow", X, 2], ["x"]), sp.true)
    expect(run("isContinuous", ["Pow", X, -1], ["x"]), sp.false)


def test_discont_points_p6():
    expect(run("discontPoints", ["Pow", X, -1], ["x"]), sp.FiniteSet(0))
    assert val(run("discontPoints", ["Pow", X, 2], ["x"])) is sp.S.EmptySet


def test_discont_points_unanalysable_is_unsupported():
    step = ["Piecewise", ["Case", num(1), ["Gt", X, num(0)]], ["Case", num(0), ["Const", "true"]]]
    assert run("discontPoints", step, ["x"])["kind"] == "unsupported"  # SymPy continuous_domain 이 Piecewise 를 못 다룸


CUBIC = ["Add", ["Pow", X, 3], ["Mul", num(-3), X]]  # x^3-3x


def test_local_extrema_p6_cubic():
    expect(run("extrema", CUBIC, ["x"], mods=["localMinima"]), sp.Tuple(sp.Tuple(1, -2)))
    expect(run("extrema", CUBIC, ["x"], mods=["localMaxima"]), sp.Tuple(sp.Tuple(-1, 2)))
    expect(run("extrema", CUBIC, ["x"], mods=["localExtrema"]), sp.Tuple(sp.Tuple(-1, 2), sp.Tuple(1, -2)))


def test_local_extrema_p6_parabola_and_unclassified():
    expect(run("extrema", ["Pow", X, 2], ["x"], mods=["localMinima"]), sp.Tuple(sp.Tuple(0, 0)))
    assert val(run("extrema", ["Pow", X, 2], ["x"], mods=["localMaxima"])) == sp.Tuple()
    res = run("extrema", ["Pow", X, 3], ["x"], mods=["localMinima"])  # x^3: 정류점 0 에서 f''=0
    assert res["kind"] == "partial" and "분류" in res["note"]


def test_global_extrema_p6_closed_interval():
    iv = interval(num(-1), num(2))
    expect(run("extrema", ["Pow", X, 2], ["x"], [iv], ["globalMinima"]), sp.Tuple(sp.Tuple(0, 0)))
    expect(run("extrema", ["Pow", X, 2], ["x"], [iv], ["globalMaxima"]), sp.Tuple(sp.Tuple(2, 4)))


def test_global_extrema_p6_unbounded_cubic():
    expect(run("extrema", CUBIC, ["x"], mods=["globalMinima"]), sp.Tuple(sp.Tuple(-sp.oo)))
    expect(run("extrema", CUBIC, ["x"], mods=["globalMaxima"]), sp.Tuple(sp.Tuple(sp.oo)))


def test_extrema_needs_a_modifier():
    assert run("extrema", CUBIC, ["x"])["kind"] == "error"


def test_get_variables_p6():
    e = ["Add", ["Mul", A, ["Pow", X, 2]], B]
    expect(run("getVariables", e), sp.Tuple(a, b, x))
    assert val(run("getVariables", num(5))) == sp.Tuple()


def test_has_variables_p6():
    expect(run("hasVariables", ["Add", ["Mul", X, Y], num(2)]), sp.true)
    expect(run("hasVariables", ["Add", num(3), num(4)]), sp.false)


# ---- 7절 특수 함수: s-식 허용 목록(HEADS)에 없는 이름은 SymPy 쪽 동작만 본다 --------------------

SPECIAL = {"fresnels": sp.fresnels, "fresnelc": sp.fresnelc, "LambertW": sp.LambertW, "Si": sp.Si, "Ci": sp.Ci,
           "Ei": sp.Ei, "li": sp.li, "beta": sp.beta, "zeta": sp.zeta, "hyper": sp.hyper,
           "elliptic_k": sp.elliptic_k, "elliptic_e": sp.elliptic_e, "elliptic_pi": sp.elliptic_pi}


@pytest.mark.parametrize("f, d", [(sp.Si, sp.sin(x) / x), (sp.Ci, sp.cos(x) / x), (sp.Ei, sp.exp(x) / x),
                                  (sp.li, 1 / sp.log(x))])
def test_p7_derivative_of_special_function(f, d):
    got = sym_calc.OPS["diff"](f(x), [x], {}, sym_ast.Ctx())  # 미분 결과는 허용 목록 함수뿐이라 s-식으로 돌아온다
    assert got["kind"] == "expr" and val(got) == d  # 손 검산: Si'=sin x/x, Ci'=cos x/x, Ei'=e^x/x, li'=1/ln x


def test_p7_values_and_names():
    assert sp.gamma(5) == 24 and sp.gamma(sp.Rational(1, 2)) == sp.sqrt(sp.pi)
    assert sp.beta(2, 3) == sp.Rational(1, 12) and sp.zeta(2) == sp.pi**2 / 6
    assert sp.LambertW(0) == 0 and sp.LambertW(sp.E) == 1 and sp.elliptic_k(0) == sp.pi / 2
    assert sp.fresnels(0) == 0
    assert sp.simplify(sp.hyperexpand(sp.hyper([1, 1], [2], x)) + sp.log(1 - x) / x) == 0
    assert all(callable(f) for f in SPECIAL.values())


def test_p7_delta_integral_through_sidecar():
    expect(run("integrate", ["DiracDelta", X], ["x"], [num(-1), num(1)]), 1)
