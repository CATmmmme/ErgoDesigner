"""기호 대수 키워드(W2-11) 단위 시험: docs/symbolic-keywords.md 2~5.1절 예제(손 검산)가 정답이다.

입력 s-식은 SymPy 객체를 sym_ast.to_sexpr 로 만든다(입력 편의일 뿐 구현 출력이 아님). 기대값은 정의서 예제 그대로 SymPy 로 짠다.
"""
import sys
from pathlib import Path

import pytest
import sympy as sp

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import sym_ast  # noqa: E402
import sympy_sidecar as sc  # noqa: E402

x, y, a, b, n, u = sp.symbols("x y a b n u")
CTX = sym_ast.Ctx()


def sx(expr):
    return sym_ast.to_sexpr(expr, CTX)


def run(op, expr, mods=(), args=(), **extra):
    """sym 요청 한 건 -> 응답. args 는 SymPy 객체(s-식으로 바꿔 보냄)."""
    req = {"type": "sym", "id": 1, "op": op, "expr": sx(expr), "mods": list(mods), "args": [sx(t) for t in args], **extra}
    return sc.handle(req)


def val(res, assume=None):
    assert res["kind"] in ("expr", "solutions", "partial"), res
    return sym_ast.from_sexpr(res["expr"], sym_ast.Ctx(assume=sym_ast.parse_assume(assume)))


def canon(e):
    """곱·합 안의 항 순서만 정규화(구조는 유지)."""
    return e.func(*e.args) if e.args else e


# ---- simplify · assume · fully -----------------------------------------------------------

def test_p_simplify_rational():
    assert val(run("simplify", (x**2 - 1) / (x - 1))) == x + 1


def test_p_simplify_pythagoras():
    assert val(run("simplify", sp.sin(x)**2 + sp.cos(x)**2)) == 1


def test_simplify_max_is_unsupported():
    res = run("simplify", x, ["max"], [sp.Integer(3)])
    assert res["kind"] == "unsupported" and "max" in res["note"]


def test_assume_positive_makes_sqrt_square_x():
    res = run("simplify", sp.sqrt(x**2), ["assume"], [sp.Gt(x, 0, evaluate=False)])
    assert val(res, {"x": ["positive"]}) == sp.Symbol("x", positive=True)


def test_assume_negative_gives_minus_x_and_none_keeps_sqrt():
    res = run("simplify", sp.sqrt(x**2), ["assume"], [sp.Lt(x, 0, evaluate=False)])
    assert val(res, {"x": ["negative"]}) == -sp.Symbol("x", negative=True)
    assert val(run("simplify", sp.sqrt(x**2))) == sp.sqrt(x**2)


def test_standalone_assume_simplifies_and_nonzero_bound_is_unsupported():
    res = run("assume", sp.sqrt(x**2), ["assume", "real"], [])
    assert val(res, {"x": ["real"]}) == sp.Abs(sp.Symbol("x", real=True))
    res = run("simplify", x, ["assume"], [sp.Gt(x, 2, evaluate=False)])
    assert res["kind"] == "unsupported" and "solve" in res["note"]


def test_assume_contradiction_is_error_not_crash():
    res = run("simplify", x, ["assume"], [sp.Gt(x, 0, evaluate=False), sp.Lt(x, 0, evaluate=False)])
    assert res["kind"] == "error"


def test_fully_warns_outside_solve():
    res = run("fully", (x**2 - 1) / (x - 1))
    assert val(res) == x + 1 and "fully" in res["note"]
    res = run("expand", (x + 1)**2, ["fully"])
    assert res["kind"] == "expr" and "fully" in res["note"]


def test_using_outside_solve_is_error():
    assert run("expand", x, ["using"], [sp.Eq(sp.Symbol("_z1"), 2)])["kind"] == "error"


# ---- expand · factor · collect ---------------------------------------------------------

def test_p_expand_binomial():
    assert val(run("expand", (x + 1)**3)) == x**3 + 3 * x**2 + 3 * x + 1


def test_p_expand_difference_of_squares():
    assert val(run("expand", (x + y) * (x - y))) == x**2 - y**2


def test_p_factor_quadratic():
    assert canon(val(run("factor", x**2 - 5 * x + 6))) == (x - 3) * (x - 2)


def test_p_factor_complex_and_default_and_real():
    got = val(run("factor", x**4 - 1, ["complex"]))
    assert canon(got) == (x - 1) * (x + 1) * (x - sp.I) * (x + sp.I)
    assert canon(val(run("factor", x**4 - 1))) == (x - 1) * (x + 1) * (x**2 + 1)
    got = val(run("factor", x**4 - 4, ["real"]))
    assert canon(got) == (x - sp.sqrt(2)) * (x + sp.sqrt(2)) * (x**2 + 2)


def test_factor_real_multivariate_is_unsupported():
    assert run("factor", x**2 - y**2, ["real"])["kind"] == "unsupported"


def test_p_collect_linear():
    assert val(run("collect", a * x + b * x + sp.Symbol("c"), [], [x])) == x * (a + b) + sp.Symbol("c")


def test_p_collect_quadratic():
    got = val(run("collect", x**2 * y + x**2 + x * y + x, [], [x]))
    assert got == x**2 * (y + 1) + x * (y + 1)


def test_collect_without_variable_is_error():
    assert run("collect", x + y)["kind"] == "error"


# ---- combine ---------------------------------------------------------------------------

def test_p_combine_ln_and_exp():
    assert val(run("combine", sp.log(2) + sp.log(3), ["ln"])) == sp.log(6)
    assert val(run("combine", sp.exp(x) * sp.exp(y), ["exp"])) == sp.exp(x + y)


def test_p_combine_sincos_and_atan():
    assert val(run("combine", sp.sin(x) * sp.cos(x), ["sincos"])) == sp.sin(2 * x) / 2
    got = val(run("combine", sp.atan(sp.Rational(1, 2)) + sp.atan(sp.Rational(1, 3)), ["atan"]))
    assert got == sp.pi / 4


def test_combine_atan_symbolic_is_left_alone():
    e = sp.atan(a) + sp.atan(b)
    assert val(run("combine", e, ["atan"])) == e


# ---- parfrac · confrac · coeffs --------------------------------------------------------

def test_p_parfrac_two_poles():
    got = val(run("parfrac", 1 / (x**2 - 1), [], [x]))
    assert got == sp.Rational(1, 2) / (x - 1) - sp.Rational(1, 2) / (x + 1)


def test_p_parfrac_simple():
    assert val(run("parfrac", 1 / (x * (x + 1)), [], [x])) == 1 / x - 1 / (x + 1)


def test_p_confrac_rational_and_periodic():
    assert run("confrac", sp.Rational(415, 93))["expr"] == ["CFrac", ["List", *(["Num", str(k)] for k in (4, 2, 6, 7))]]
    assert run("confrac", sp.sqrt(2))["expr"] == ["CFrac", ["List", ["Num", "1"]], ["List", ["Num", "2"]]]


def test_p_confrac_variable_and_fraction_form():
    assert val(run("confrac", (x**2 + x + 1) / (x + 1), [], [x])) == x + 1 / (x + 1)
    nested = run("confrac", sp.Rational(415, 93), ["fraction"])["expr"]  # 4 + 1/(2 + 1/(6 + 1/7)), 줄이지 않음
    assert nested[0] == "Add" and nested[1] == ["Num", "4"] and nested[2][0] == "Pow" and nested[2][1][0] == "Add"


def test_confrac_irrational_and_matrix_are_unsupported():
    assert run("confrac", sp.pi)["kind"] == "unsupported"
    assert run("confrac", sp.Rational(1, 2), ["matrix"])["kind"] == "unsupported"


def test_p_coeffs_ascending():
    assert run("coeffs", 3 * x**2 + 2 * x + 1, [], [x])["expr"] == ["List", ["Num", "1"], ["Num", "2"], ["Num", "3"]]
    assert run("coeffs", (x + 1)**2, [], [x])["expr"] == ["List", ["Num", "1"], ["Num", "2"], ["Num", "1"]]


def test_coeffs_degree_pairs_and_non_polynomial_error():
    res = run("coeffs", 3 * x**2 + 1, ["degree"], [x])
    assert res["expr"] == ["List", ["List", ["Num", "1"], ["Num", "0"]], ["List", ["Num", "0"], ["Num", "1"]],
                           ["List", ["Num", "3"], ["Num", "2"]]]
    assert run("coeffs", sp.sin(x), [], [x])["kind"] == "error"


# ---- series · substitute · explicit · float · rectangular -------------------------------

def test_p_series_default_hides_order():
    assert val(run("series", sp.exp(x), [], [x, sp.Integer(4)])) == 1 + x + x**2 / 2 + x**3 / 6


def test_p_series_standard_keeps_order_term():
    got = val(run("series", sp.cos(x) / x, ["standard"], [x, sp.Integer(4)]))
    assert got.removeO() == 1 / x - x / 2 + x**3 / 24 and got.getO() == sp.O(x**4)
    assert val(run("series", 1 / (1 - x), ["standard"], [x, sp.Integer(4)])).removeO() == 1 + x + x**2 + x**3


def test_series_default_order_is_six_and_bad_order_is_error():
    assert val(run("series", sp.exp(x), [], [x])).has(x**5) and not val(run("series", sp.exp(x), [], [x])).has(x**6)
    assert run("series", sp.exp(x), [], [x, sp.Integer(0)])["kind"] == "error"
    assert val(run("series", sp.exp(x), [], [sp.Eq(x, 1), sp.Integer(2)])) == sp.E + sp.E * (x - 1)


def test_p_substitute_value_and_integral_change_of_variable():
    assert val(run("substitute", x**2 + x, [], [sp.Eq(x, 2)])) == 6
    integral = sp.Integral(2 * x * sp.cos(x**2), (x, 0, 1))
    assert val(run("substitute", integral, [], [sp.Eq(u, x**2)])) == sp.Integral(sp.cos(u), (u, 0, 1))


def test_substitute_simultaneous_and_no_pair_error():
    assert val(run("substitute", x + y, [], [sp.Eq(x, y), sp.Eq(y, x)])) == x + y
    assert run("substitute", x, [], [])["kind"] == "error"


def test_p_explicit_and_raw_do_not_reduce():
    assert run("explicit", sp.Add(sp.Mul(2, 3, evaluate=False), 2, evaluate=False))["expr"] == \
        ["Add", ["Mul", ["Num", "2"], ["Num", "3"]], ["Num", "2"]]
    assert run("simplify", sp.Add(sp.Mul(2, 3, evaluate=False), 2, evaluate=False))["expr"] == ["Num", "8"]
    res = run("substitute", x * y + x, ["raw"], [sp.Eq(x, 2), sp.Eq(y, 3)])
    assert res["expr"] == ["Add", ["Num", "2"], ["Mul", ["Num", "2"], ["Num", "3"]]]
    assert run("substitute", x * y + x, [], [sp.Eq(x, 2), sp.Eq(y, 3)])["expr"] == ["Num", "8"]


def test_p_float_digits():
    assert run("float", sp.pi, [], [sp.Integer(5)])["expr"][:2] == ["Dec", "3.1416"]
    assert run("float", sp.sqrt(2), [], [sp.Integer(10)])["expr"][:2] == ["Dec", "1.414213562"]


def test_float_default_digits_and_bad_precision():
    assert run("float", sp.pi)["expr"][1].startswith("3.1415926535897932385")
    assert run("float", sp.pi, precision=0)["kind"] == "error"


def test_p_rectangular():
    assert val(run("rectangular", sp.exp(sp.I * sp.pi / 4))) == sp.sqrt(2) / 2 + sp.sqrt(2) * sp.I / 2
    assert val(run("rectangular", (1 + 2 * sp.I) * (3 - sp.I))) == 5 + 5 * sp.I


# ---- rewrite ---------------------------------------------------------------------------

def test_p_rewrite_exp_and_sincos():
    assert val(run("rewrite", sp.cosh(x), ["exp"])) == (sp.exp(x) + sp.exp(-x)) / 2
    assert val(run("rewrite", sp.tan(x), ["sincos"])) == sp.sin(x) / sp.cos(x)


def test_p_rewrite_gamma_and_heaviside_with_assume_real():
    assert val(run("rewrite", sp.factorial(n), ["gamma"])) == sp.gamma(n + 1)
    res = run("rewrite", sp.sign(x), ["Φ", "assume", "real"])
    assert val(res, {"x": ["real"]}) == 2 * sp.Heaviside(sp.Symbol("x", real=True)) - 1


def test_rewrite_sign_on_complex_variable_notes_and_unknown_target_errors():
    res = run("rewrite", sp.sign(x), ["Φ"])
    assert val(res) == sp.sign(x) and "복소" in res["note"]
    assert run("rewrite", x)["kind"] == "error"
    assert run("rewrite", x, ["bogus"])["kind"] == "unsupported"


# ---- decomp ----------------------------------------------------------------------------

def decomp(expr, mods, args=()):
    res = run("decomp", expr, mods, args)
    assert res["kind"] == "expr" and res["expr"][0] == "Decomp", res
    _, body, defs = res["expr"]
    ctx = sym_ast.Ctx()
    return (sym_ast.from_sexpr(body, ctx),
            {name: sym_ast.from_sexpr(v, ctx) for _, name, v in defs})


z1, z2 = sp.Symbol("_z1"), sp.Symbol("_z2")


def test_p_decomp_expr_repeated_subexpression():
    assert decomp(sp.sin(a + b) + sp.cos(a + b), ["expr"]) == (sp.sin(z1) + sp.cos(z1), {"_z1": a + b})


def test_p_decomp_expr_product():
    assert decomp(sp.sin(a + b) * sp.cos(a + b), ["expr"]) == (sp.sin(z1) * sp.cos(z1), {"_z1": a + b})


def test_p_decomp_coeff_polynomial_and_function():
    assert decomp(3 * x**2 + 5 * x, ["coeff"]) == (z1 * x**2 + z2 * x, {"_z1": 3, "_z2": 5})
    assert decomp(2 * sp.sin(x) + 7, ["coeff"]) == (z1 * sp.sin(x) + z2, {"_z1": 2, "_z2": 7})


def test_decomp_power_func_parts_and_max():
    assert decomp((x + 1)**3 + y, ["power"]) == (z1 + y, {"_z1": (x + 1)**3})
    assert decomp(sp.sin(x) * y + sp.cos(x), ["func"]) == (z1 * y + z2, {"_z1": sp.sin(x), "_z2": sp.cos(x)})
    assert decomp(x**2 + 3 * y, ["parts"]) == (z1 + z2, {"_z1": x**2, "_z2": 3 * y})
    body, defs = decomp(3 * x**2 + 5 * x, ["coeff", "max"], [sp.Integer(1)])
    assert defs == {"_z1": 3} and body == z1 * x**2 + 5 * x


# ---- solve -----------------------------------------------------------------------------

def nums(*k):
    return ["List", *(["Num", str(i)] for i in k)]


def test_p_solve_sorted_ascending():
    res = run("solve", sp.Eq(x**2, 4), [], [x])
    assert (res["kind"], res["expr"]) == ("solutions", nums(-2, 2))


def test_p_solve_system_and_no_solution():
    res = run("solve", sp.Tuple(sp.Eq(x + y, 3), sp.Eq(x - y, 1)), [], [x, y])
    assert (res["kind"], res["expr"]) == ("solutions", ["List", nums(2, 1)])
    res = run("solve", sp.Eq(x + 1, x), [], [x])
    assert (res["kind"], res["expr"]) == ("no_solution", ["List"])


def test_solve_parameter_stays_symbolic():
    res = run("solve", sp.Eq(x + y, 1), [], [x])
    assert res["expr"][0] == "List" and sym_ast.from_sexpr(res["expr"][1], sym_ast.Ctx()) == 1 - y


def test_p_solve_complex_by_default_real_gives_none():
    res = run("solve", sp.Eq(x**2, -1), [], [x])
    assert res["expr"] == ["List", ["Mul", ["Num", "-1"], ["Const", "I"]], ["Const", "I"]]
    assert run("solve", sp.Eq(x**2, -1), ["real"], [x])["kind"] == "no_solution"


def test_p_solve_assume_positive_root_only():
    res = run("solve", sp.Eq(x**2, 4), ["assume"], [x, sp.Gt(x, 0, evaluate=False)])
    assert (res["kind"], res["expr"]) == ("solutions", nums(2))


def test_solve_range_bound_uses_solveset_domain():
    res = run("solve", sp.Eq(x**2, 4), ["assume"], [x, sp.Gt(x, -1, evaluate=False)])
    assert (res["kind"], res["expr"]) == ("solutions", nums(2))
    res = run("solve", sp.Eq(x**2, 4), [], [x, sp.Interval(-5, 0)])
    assert res["expr"] == nums(-2)


def test_p_solve_fully_integer_family_and_finite():
    res = run("solve", sp.Eq(sp.exp(x), 1), ["fully"], [x])
    assert res["kind"] == "expr" and res["expr"][0] == "Family" and res["expr"][2:] == ["_n1", "Z"]
    assert sym_ast.from_sexpr(res["expr"][1], sym_ast.Ctx()) == 2 * sp.pi * sp.I * sp.Symbol("_n1")
    res = run("solve", sp.Eq(x**2, 4), ["fully"], [x])
    assert (res["kind"], res["expr"]) == ("solutions", nums(-2, 2))


def test_p_solve_generated_names_roots():
    res = run("solve", sp.Eq(x**5 - x + 1, 0), ["generated"], [x])
    _, body, defs = res["expr"]
    assert res["expr"][0] == "Decomp" and body == ["List", *(["Sym", f"_z{k}"] for k in range(1, 6))]
    ctx = sym_ast.Ctx()
    for k, (_, name, root) in enumerate(defs):
        r = sym_ast.from_sexpr(root, ctx)
        assert name == f"_z{k + 1}" and isinstance(r, sp.CRootOf) and abs((x**5 - x + 1).subs(x, r.evalf(30)).evalf(20)) < 1e-15


def test_p_solve_generated_keeps_closed_forms():
    res = run("solve", sp.Eq(x**2 - 2, 0), ["generated"], [x])
    assert res["kind"] == "solutions" and res["expr"] == ["List", ["Mul", ["Num", "-1"], ["Pow", ["Num", "2"], ["Rat", "1", "2"]]],
                                                          ["Pow", ["Num", "2"], ["Rat", "1", "2"]]]


def test_solve_eval_gives_decimals_and_using_substitutes_generated():
    res = run("solve", sp.Eq(x**2, 2), ["eval"], [x, sp.Integer(5)])
    assert [t[0] for t in res["expr"][1:]] == ["Dec", "Dec"] and res["expr"][2][1] == "1.4142"
    res = run("solve", sp.Eq(x**5 - x + 1, 0), ["generated", "using"], [x, sp.Eq(z1, 2)])
    assert res["expr"][0] == "Decomp" and res["expr"][1][1] == ["Num", "2"]
    assert [d[1] for d in res["expr"][2]] == ["_z2", "_z3", "_z4", "_z5"]
    assert run("solve", sp.Eq(x**2, 4), ["using"], [x, sp.Eq(z1, 2)])["kind"] == "error"


def test_solve_fully_max_caps_and_partial_for_unsolved():
    res = run("solve", sp.Eq(x**3, 1), ["fully", "max"], [x, sp.Integer(2)])
    assert "max" in res["note"] and len(res["expr"]) == 3
    res = run("solve", sp.Eq(sp.cos(x), x), ["fully"], [x])
    assert res["kind"] == "unsupported"


def test_solve_inequality_and_missing_variable():
    assert run("solve", sp.Gt(x, 0, evaluate=False), [], [x])["kind"] == "unsupported"
    assert run("solve", sp.Eq(x * y, 1))["kind"] == "error"
    assert sc.OPS["find"] is sc.OPS["solve"]
    res = run("find", sp.Tuple(sp.Eq(x + y, 3), sp.Eq(x - y, 1)), [], [x, y])
    assert res["expr"] == ["List", nums(2, 1)]


# ---- sym_ast 새 노드 ---------------------------------------------------------------------

def test_bool_node_only_at_top_level_and_rejects_non_bool():
    assert sx(sp.true) == ["Bool", True] and sym_ast.from_sexpr(["Bool", False], CTX) is sp.false
    assert sx(sp.Interval(0, 1, True, False)) == ["Interval", ["Num", "0"], ["Num", "1"], ["Const", "true"], ["Const", "false"]]
    with pytest.raises(ValueError):
        sym_ast.from_sexpr(["Bool", 1], CTX)


def test_rename_generated_numbers_in_order_of_appearance():
    c1, c2 = sp.symbols("C1 C2")
    expr, mapping = sym_ast.rename_generated(sp.Tuple(c2 * x, c1 + c2), [c1, c2])
    assert expr == sp.Tuple(z1 * x, z2 + z1) and mapping == {c2: z1, c1: z2}


def test_responses_are_json_and_stable():
    import json
    req = {"type": "sym", "id": 1, "op": "decomp", "expr": sx(sp.sin(a + b) + sp.cos(a + b)), "mods": ["expr"]}
    first, second = sc.handle(dict(req)), sc.handle(dict(req))
    assert json.dumps(first["expr"]) == json.dumps(second["expr"]) and first["latex"]


# ---- solve y (ODE, W3-S5) ----------------------------------------------------------------

yf = sp.Function("y")
_z1 = sp.Symbol("_z1")


def test_p4_solve_ode_with_initial_condition_in_the_same_region():
    """정의서 4.2: y'(x)+y(x)=x, y(0)=2 -> solve, y  =>  y(x)=x-1+3e^(-x)."""
    eq = sp.Eq(yf(x).diff(x) + yf(x), x)
    res = run("solve", sp.Tuple(eq, sp.Eq(yf(0), 2)), args=[sp.Symbol("y")])
    assert res["kind"] == "expr" and val(res) == sp.Eq(yf(x), x - 1 + 3 * sp.exp(-x))


def test_p4_solve_ode_general_solution_uses_z_names():
    res = run("solve", sp.Eq(yf(x).diff(x) + yf(x), x), args=[yf(x)])
    assert val(res) == sp.Eq(yf(x), x - 1 + _z1 * sp.exp(-x))


def test_edge_solve_ode_system_gives_one_solution_per_function():
    z = sp.Function("z")
    res = run("solve", sp.Tuple(sp.Eq(yf(x).diff(x), z(x)), sp.Eq(z(x).diff(x), -yf(x))))
    assert res["kind"] == "solutions" and len(res["expr"]) == 3
    assert {sym_ast.from_sexpr(e, sym_ast.Ctx()).lhs for e in res["expr"][1:]} == {yf(x), z(x)}


def test_edge_solve_ode_unsolvable_is_unsupported_with_original():
    res = run("solve", sp.Eq(yf(x).diff(x, 2), x + yf(x) * yf(x).diff(x)))
    assert res["kind"] == "unsupported" and res["expr"][0] == "Equal"


def test_edge_solve_without_derivative_stays_algebraic():
    res = run("solve", sp.Eq(yf(x), 3), args=[x])  # 미분이 없으면 ODE 가 아니다
    assert res["kind"] in ("solutions", "unsupported", "no_solution")
