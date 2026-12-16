"""py-sympy 보조 뼈대 단위 시험: AST 조립·결과 허용 목록·봉투. 실제 SymPy 를 쓴다(창·앱 없음)."""
import io
import json
import subprocess
import sys
from pathlib import Path

import pytest
import sympy as sp

PY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(PY))

import sym_ast  # noqa: E402
import sympy_sidecar as sc  # noqa: E402

X = ["Sym", "x"]


def build(node, **kw):
    return sym_ast.from_sexpr(node, sym_ast.Ctx(**kw))


def back(expr, **kw):
    return sym_ast.to_sexpr(expr, sym_ast.Ctx(**kw))


def roundtrip(node):
    return back(build(node))


def ask(*requests):
    """봉투째 돌려 응답 목록을 받는다(serve 에 문자열 줄을 넣는다)."""
    out = io.StringIO()
    sc.serve(io.StringIO("".join(r if isinstance(r, str) else json.dumps(r) + "\n" for r in requests)), out)
    return [json.loads(line) for line in out.getvalue().splitlines()]


# ---- 조립: 설계 4절 예시 -----------------------------------------------------------------

def test_design_example_builds_without_sympify():
    node = ["Equal", ["Add", ["Pow", ["Sym", "x", {"dim": {"L": 1}}], 2], ["Num", "-4", {"dim": {"L": 2}}]], 0]
    x = sp.Symbol("x")
    assert build(node) == sp.Eq(x**2 - 4, 0)


def test_numbers_are_exact_strings():
    big = "123456789012345678901234567890"
    assert roundtrip(["Num", big]) == ["Num", big]
    assert roundtrip(["Rat", "2", "6"]) == ["Rat", "1", "3"]
    assert roundtrip(["Dec", "3.14159265358979323846264338327950288", "40"])[2] == "40"
    assert build(["Dec", "0.1", "30"]) != sp.Float("0.1")  # 30 자리 정밀도가 실제로 잡힘


def test_constants_and_functions_roundtrip():
    for node in (["Const", "pi"], ["Const", "-oo"], ["Const", "zoo"], ["Const", "EmptySet"],
                 ["sin", ["Mul", ["Num", "2"], X]], ["Abs", X], ["log", X]):
        assert roundtrip(node) == node


def test_result_only_nodes_roundtrip():
    f = ["Mul", ["Num", "2"], X]
    for node in (["Integral", f, ["List", X, ["Num", "0"], ["Num", "1"]]],
                 ["Limit", ["Pow", X, ["Num", "2"]], X, ["Num", "0"], ["Dir", "+"]],
                 ["Interval", ["Num", "0"], ["Num", "1"], ["Const", "true"], ["Const", "false"]],
                 ["Piecewise", ["Case", X, ["Gt", X, ["Num", "0"]]], ["Case", ["Num", "0"], ["Const", "true"]]],
                 ["FiniteSet", ["Num", "1"], ["Num", "2"]]):
        assert roundtrip(node) == node


def test_rootof_and_sum_allowed():
    x = sp.Symbol("x")
    assert back(sp.CRootOf(x**3 - x + 1, 0))[0] == "RootOf"
    i = sp.Symbol("i")
    assert back(sp.Sum(i, (i, 1, sp.Symbol("n"))))[0] == "Sum"


# ---- 거부 --------------------------------------------------------------------------------

@pytest.mark.parametrize("node", [
    1.5,                                    # JSON 소수: 정밀도 손실이라 Dec 로 받는다
    True,                                   # bool 은 정수가 아니다
    "x",                                    # 맨 문자열(sympify 경로)
    [], ["Nope", 1],                        # 모르는 머리
    ["Num", "1.5"], ["Num", 3],             # Num 은 정수 문자열만
    ["Rat", "1", "0"],                      # 분모 0
    ["Dec", "1.5", "0"], ["Dec", "1.5", "99999"], ["Dec", "abc", "10"],
    ["Sym", "__import__('os').system('x')"], ["Sym", "1x"],
    ["Const", "pi; 1"], ["Dir", "sideways"],
    ["Pow", X],                             # SymPy 가 인수 개수로 거부
    ["Sym", "x", {"dim": "L"}],             # 꼬리표 모양 오류
])
def test_bad_nodes_rejected(node):
    with pytest.raises(ValueError):
        build(node)


def test_depth_limit():
    node = X
    for _ in range(sym_ast.MAX_DEPTH + 5):
        node = ["Abs", node]
    with pytest.raises(ValueError):
        build(node)


def test_unlisted_result_is_unsupported():
    for obj in (sp.Matrix([[1]]), sp.Dummy("d"), sp.Symbol("x")**sp.Symbol("y") + sp.besselj(1, sp.Symbol("x"))):
        with pytest.raises(sym_ast.Unsupported):
            back(obj)


# ---- 가정·차원 꼬리표 ---------------------------------------------------------------------

def test_assume_applies_and_is_validated():
    ctx = sym_ast.Ctx(assume=sym_ast.parse_assume({"x": ["real", "positive"]}))
    assert sym_ast.from_sexpr(X, ctx).is_positive
    for bad in ({"x": ["bogus"]}, {"x": "real"}, ["x"]):
        with pytest.raises(ValueError):
            sym_ast.parse_assume(bad)
    with pytest.raises(ValueError):  # 모순된 가정
        sym_ast.from_sexpr(X, sym_ast.Ctx(assume={"x": {"positive": True, "negative": True}}))


def test_dim_tag_is_echoed_and_must_be_consistent():
    ctx = sym_ast.Ctx()
    expr = sym_ast.from_sexpr(["Mul", ["Sym", "x", {"dim": {"L": 1}}], ["Sym", "y"]], ctx)
    assert sym_ast.to_sexpr(expr, ctx) == ["Mul", ["Sym", "x", {"dim": {"L": 1}}], ["Sym", "y"]]
    with pytest.raises(ValueError):
        sym_ast.from_sexpr(["Add", ["Sym", "x", {"dim": {"L": 1}}], ["Sym", "x", {"dim": {"L": 2}}]], sym_ast.Ctx())


# ---- 봉투 --------------------------------------------------------------------------------

def test_init_lists_commands_and_ops(monkeypatch):
    monkeypatch.setitem(sc.OPS, "solve", None)  # solve 는 S2 가 채웠으니 '아직 자리만 있음' 을 흉내낸다
    (ready,) = ask({"type": "init", "request_id": 0})
    assert ready["type"] == "ready" and ready["request_id"] == 0
    assert ready["sidecar"] == "py-sympy" and ready["commands"] == ["init", "sym"]
    assert {"simplify", "expand", "factor"} <= set(ready["ops"]) and "solve" in ready["pending_ops"]
    assert ready["diagnostics"]["sympy"] == sp.__version__


def test_sym_expand_envelope():
    expr = ["Pow", ["Add", X, ["Num", "1"]], 2]
    (res,) = ask({"type": "sym", "id": 8, "request_id": 1002, "op": "expand", "expr": expr, "timeout_ms": 10000})
    assert (res["type"], res["id"], res["request_id"], res["kind"]) == ("sym_result", 8, 1002, "expr")
    assert sp.expand(build(expr)) == build(res["expr"]) and "x" in res["latex"]


def test_pending_op_is_unsupported_not_error(monkeypatch):
    monkeypatch.setitem(sc.OPS, "solve", None)
    (res,) = ask({"type": "sym", "id": 1, "request_id": 3, "op": "solve", "expr": X})
    assert (res["type"], res["kind"], res["request_id"]) == ("sym_result", "unsupported", 3) and res["note"]


def test_every_design_op_has_a_slot():
    design = ("simplify expand factor collect combine parfrac confrac coeffs series substitute solve assume rewrite "
              "fully decomp float rectangular laplace fourier ztrans cauchy diff integrate limit dsolve isContinuous "
              "discontPoints extrema getVariables").split()
    assert set(design) <= set(sc.OPS)


@pytest.mark.parametrize("request_", [
    {"type": "calc", "id": 5, "request_id": 9, "tool": "ballscrew", "input": {}},   # 셀렉터 명령은 안 받는다
    {"type": "sym", "id": 5, "request_id": 9, "op": "bogus", "expr": X},
    {"type": "sym", "id": 5, "request_id": 9, "op": "expand"},                       # expr 없음
    {"type": "sym", "id": 5, "request_id": 9, "op": "expand", "expr": X, "timeout_ms": -1},
    {"type": "sym", "id": 5, "request_id": 9, "op": "expand", "expr": X, "vars": [1]},
    {"type": "sym", "id": 5, "request_id": 9, "op": "expand", "expr": ["Sym", "x; 1"]},
])
def test_protocol_error_keeps_ids(request_):
    (res,) = ask(request_)
    assert res["type"] == "protocol_error" and res["id"] == 5 and res["request_id"] == 9


def test_bad_lines_do_not_stop_the_loop():
    got = ask("not json\n", '{"type":"init","request_id":-1}\n', '{"type":"init","request_id":NaN}\n',
              {"type": "init", "request_id": 2})
    assert [r["type"] for r in got] == ["protocol_error"] * 3 + ["ready"] and got[-1]["request_id"] == 2


def test_subprocess_speaks_utf8_lines():
    line = json.dumps({"type": "sym", "id": 1, "request_id": 1, "op": "factor",
                       "expr": ["Add", ["Pow", ["Sym", "ω"], 2], ["Num", "-1"]]}) + "\n"
    run = subprocess.run([sys.executable, "-I", str(PY / "sympy_sidecar.py")], input=line.encode("utf-8"),
                         capture_output=True, timeout=60, check=True)
    (res,) = [json.loads(l) for l in run.stdout.decode("utf-8").splitlines()]
    assert res["kind"] == "expr" and res["expr"][0] == "Mul" and "ω" in json.dumps(res, ensure_ascii=False)


# ---- ODE 노드·특수 함수·even/odd 가정(W3-S5, 정의서 1.5·7절) -------------------------------

Y_X = ["Fn", "y", X]
Y_PRIME = ["Derivative", Y_X, X]


def test_ode_nodes_roundtrip():
    y = sp.Function("y")
    x = sp.Symbol("x")
    assert build(Y_X) == y(x) and build(Y_PRIME) == y(x).diff(x)
    second = ["Derivative", Y_X, X, ["Num", "2"]]
    assert build(second) == y(x).diff(x, 2)
    at_zero = ["Subs", Y_PRIME, ["List", X], ["List", ["Num", "0"]]]
    assert build(at_zero) == y(x).diff(x).subs(x, 0)
    for node in (Y_X, Y_PRIME, second, at_zero, ["Fn", "w", X, ["Sym", "t"]]):
        assert roundtrip(node) == node


@pytest.mark.parametrize("node", [
    ["y", X],                      # 머리 자리에 이름만 쓴 호출: 허용 목록 밖
    ["Fn", "sin", X],              # 예약 머리 이름은 미지 함수가 될 수 없다
    ["Fn", "pi", X],               # 상수 이름도 마찬가지
    ["Fn", "y"],                   # 인수 없음
    ["Fn", "not ident", X],
    ["Fn", 1, X],
])
def test_non_user_function_calls_are_rejected(node):
    with pytest.raises(ValueError):
        build(node)


SPECIAL = ("fresnels fresnelc LambertW Si Ci Ei li beta zeta hyper elliptic_k elliptic_e elliptic_pi").split()


@pytest.mark.parametrize("name", SPECIAL)
def test_special_function_roundtrip(name):
    z, m = ["Sym", "z"], ["Sym", "m"]
    args = {"beta": [z, m], "zeta": [z, m], "elliptic_k": [m], "elliptic_e": [z, m], "elliptic_pi": [z, ["Sym", "n"], m],
            "hyper": [["List", ["Num", "1"], ["Num", "1"]], ["List", ["Num", "2"]], z]}.get(name, [z])
    node = [name, *args]
    assert roundtrip(node) == node


def test_even_odd_assumptions():
    n = ["Sym", "n"]
    cos_pi_n = ["cos", ["Mul", ["Const", "pi"], n]]
    for word, want in (("even", ["Num", "1"]), ("odd", ["Num", "-1"])):
        (res,) = ask({"type": "sym", "id": 1, "op": "simplify", "expr": cos_pi_n, "vars": ["n"], "assume": {"n": [word]}})
        assert res["expr"] == want
    (res,) = ask({"type": "sym", "id": 1, "op": "simplify", "expr": cos_pi_n, "vars": ["n"], "mods": ["assume", "even"]})
    assert res["expr"] == ["Num", "1"]
    with pytest.raises(ValueError):  # 짝수이면서 홀수
        sym_ast.from_sexpr(n, sym_ast.Ctx(assume=sym_ast.parse_assume({"n": ["even", "odd"]})))
