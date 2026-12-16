"""s-식 JSON AST <-> SymPy 객체 (docs/design-plan.md 4절).

문자열 ``sympify``·``eval`` 은 쓰지 않는다 — 노드마다 아래 표를 거쳐 SymPy 클래스를 직접 부른다.
정수·유리수·고정밀 소수는 JSON 수(f64) 대신 문자열 노드(Num·Rat·Dec)로 주고받는다(4절 '결과 값 계약').
허용 목록 밖 객체는 ``Unsupported``(응답 kind=unsupported).
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field

import sympy as sp
from mpmath.libmp import prec_to_dps
from sympy.core.function import AppliedUndef
from sympy.functions.elementary.piecewise import ExprCondPair
from sympy.functions.special.hyper import TupleArg

# shortcut: 깊이 상한은 호출 한 겹당 파이썬 프레임 2~3개를 쓰므로 기본 재귀 한도(1000) 안에 든다 — Rust 평가 상한(2,000)과 별개.
MAX_DEPTH = 200  # [사용자 2026-11-09]
MAX_DPS = 10_000  # Dec 자릿수 상한 [사용자 2026-11-09]

# 이름 -> SymPy 클래스. 노드 모양은 [이름, 인수...]. 같은 표로 결과(SymPy -> s-식)도 만든다.
# 함수 이름은 SymPy 공개 API(https://docs.sympy.org/latest/modules/functions/index.html)에서 그대로.
HEADS = {
    "Add": sp.Add, "Mul": sp.Mul, "Pow": sp.Pow,
    "Equal": sp.Equality, "NotEqual": sp.Unequality,
    "Lt": sp.StrictLessThan, "Le": sp.LessThan, "Gt": sp.StrictGreaterThan, "Ge": sp.GreaterThan,
    "And": sp.And, "Or": sp.Or, "Not": sp.Not,
    "Piecewise": sp.Piecewise, "Case": ExprCondPair,  # Case = [식, 조건] 쌍(Piecewise 의 인수)
    "FiniteSet": sp.FiniteSet, "Interval": sp.Interval, "Union": sp.Union,
    "List": sp.Tuple,
    "Integral": sp.Integral, "Sum": sp.Sum, "Limit": sp.Limit, "RootOf": sp.CRootOf,  # 미평가 노드
    "Order": sp.Order,  # series 의 standard(O 항) [사용자 2026-11-09]
    "Derivative": sp.Derivative, "Subs": sp.Subs,  # ODE 의 y'(x)·y'(0) (정의서 1.5)
    **{name: getattr(sp, name) for name in (
        "sin", "cos", "tan", "cot", "sec", "csc", "asin", "acos", "atan", "acot",
        "sinh", "cosh", "tanh", "coth", "asinh", "acosh", "atanh",
        "exp", "log", "Abs", "sign", "floor", "ceiling", "re", "im", "conjugate", "arg",
        "erf", "erfc", "gamma", "factorial", "Heaviside", "DiracDelta", "atan2", "Max", "Min",
        # 특수 함수(정의서 7절). 이름은 SymPy 1.14 공개 API 그대로
        "fresnels", "fresnelc", "LambertW", "Si", "Ci", "Ei", "li", "beta", "zeta", "hyper",
        "elliptic_k", "elliptic_e", "elliptic_pi")},
}
_NAME_OF = {cls: name for name, cls in HEADS.items()}
_NAME_OF[TupleArg] = "List"  # hyper 가 인수 목록을 담는 Tuple 하위 클래스

# 이름 있는 상수. 싱글턴이라 ``is`` 로 비교한다.
CONSTS = {"pi": sp.pi, "E": sp.E, "I": sp.I, "oo": sp.oo, "-oo": -sp.oo, "zoo": sp.zoo, "nan": sp.nan,
          "true": sp.true, "false": sp.false, "EmptySet": sp.S.EmptySet, "Reals": sp.S.Reals}

# 기호 가정 낱말(Symbol 키워드). https://docs.sympy.org/latest/guides/assumptions.html
ASSUMPTIONS = frozenset({"real", "positive", "negative", "nonnegative", "nonpositive",
                         "integer", "rational", "nonzero", "finite", "complex", "even", "odd"})
LIMIT_DIRS = frozenset({"+", "-", "+-"})  # Limit 의 네 번째 인수(방향)

_INT = re.compile(r"-?\d+")
_DEC = re.compile(r"-?\d+(\.\d+)?([eE][+-]?\d+)?")


class Unsupported(Exception):
    """허용 목록 밖 — 응답은 kind=unsupported."""


# 정의서 1.4 새 s-식 노드(결과 전용). SymPy 객체가 아니라 파이썬 값으로 들고 다니다 to_sexpr 에서 노드가 된다.
@dataclass
class Decomp:
    """["Decomp", 본문, [["Def", "_z1", 식], ...]]"""
    body: object
    defs: list  # [(이름, 식)]


@dataclass
class Family:
    """["Family", 식, "_n1", "Z"] — 정수 매개 해"""
    expr: object
    name: str


@dataclass
class CFrac:
    """["CFrac", ["List", a0, a1, ...], ["List", 순환...]?] — 항은 정수 또는 식"""
    terms: list
    period: list = field(default_factory=list)


def z_symbol(n: int):
    """생성 변수 ``_z<번호>``(정의서 1.3)."""
    return sp.Symbol(f"_z{n}")


def rename_generated(expr, olds):
    """``olds`` 기호(SymPy 의 C1·x0 등)를 expr 에 처음 나오는 순서대로 ``_z1``, ``_z2``… 로 바꾼다. (식, {옛: 새})."""
    olds = set(olds)
    order = []
    for node in sp.preorder_traversal(expr):
        if node in olds and node not in order:
            order.append(node)
    mapping = {old: z_symbol(i) for i, old in enumerate(order, 1)}
    return expr.xreplace(mapping), mapping


def solve_ode(items, hints=()):
    """상미분방정식(계) 풀이(정의서 4.1). ``items``: 방정식·초기조건, ``hints``: 미지 함수를 가리키는 기호·``y(x)``·추가 초기조건.

    초기조건은 좌변이 미지 함수(``y(0)``)나 ``Subs``(``y'(0)``)이고 자유 기호가 없는 등식이다 —
    shortcut: 기호 지점(``y(a)=1``)은 방정식으로 취급해 못 푼다. 임의 상수 ``C<n>`` 은 ``_z<n>`` 으로(rename_generated).
    SymPy 가 못 풀면(NotImplementedError·일부 판의 TypeError·ValueError) Unsupported. 풀이 목록(Eq)을 돌려준다.
    """
    eqs, ics = [], {}
    for it in [*items, *(h for h in hints if isinstance(h, sp.Equality))]:
        if isinstance(it, sp.Equality) and isinstance(it.lhs, (AppliedUndef, sp.Subs)) and not it.lhs.free_symbols:
            ics[it.lhs] = it.rhs
        elif isinstance(it, sp.logic.boolalg.BooleanAtom):
            raise Unsupported(f"방정식이 아닙니다: {it}")
        else:
            eqs.append(it if isinstance(it, sp.Equality) else sp.Eq(it, 0))
    found = {}
    for q in eqs:
        for f in q.atoms(AppliedUndef):
            if f.free_symbols:
                found.setdefault(type(f).__name__, f)
    if not found:
        raise Unsupported("미지 함수 y(x) 가 든 방정식이 아닙니다.")
    names = {h.name for h in hints if isinstance(h, sp.Symbol)} | {type(h).__name__ for h in hints if isinstance(h, AppliedUndef)}
    funcs = [f for n, f in sorted(found.items()) if n in names] or [f for _, f in sorted(found.items())]
    one = len(eqs) == len(funcs) == 1
    try:
        sol = sp.dsolve(eqs[0] if one else eqs, funcs[0] if one else funcs, ics=ics or None)
    except (NotImplementedError, TypeError, ValueError) as error:
        raise Unsupported(f"SymPy 가 이 상미분방정식을 풀지 못했습니다: {' '.join(str(error).split())[:160]}") from error
    sols = sp.Tuple(*(sol if isinstance(sol, list) else [sol]))
    mine = set().union(*(q.free_symbols for q in eqs))  # 사용자 기호 C1 은 건드리지 않는다
    olds = {s for s in sols.free_symbols if re.fullmatch(r"C\d+", s.name) and s not in mine}
    return list(rename_generated(sols, olds)[0].args)


@dataclass
class Ctx:
    """한 요청 안의 기호 가정과 차원 꼬리표(이름 -> {축: 지수})."""
    assume: dict = field(default_factory=dict)
    dims: dict = field(default_factory=dict)


def parse_assume(obj) -> dict:
    """``{"x": ["real", "positive"]}`` -> ``{"x": {"real": True, "positive": True}}``."""
    if obj is None:
        return {}
    if not isinstance(obj, dict):
        raise ValueError("assume 은 {이름: [낱말...]} 객체여야 합니다.")
    out = {}
    for name, words in obj.items():
        if not isinstance(words, list) or not all(isinstance(w, str) and w in ASSUMPTIONS for w in words):
            raise ValueError(f"assume[{name!r}] 는 {sorted(ASSUMPTIONS)} 중의 목록이어야 합니다.")
        out[name] = {w: True for w in words}
    return out


def _dim(tag) -> dict | None:
    """``{"dim": {"L": 1}}`` 꼬리표 검사. 없으면 None."""
    if tag is None:
        return None
    dim = tag.get("dim") if isinstance(tag, dict) else None
    if not isinstance(dim, dict) or not all(
            isinstance(k, str) and type(v) in (int, float) and abs(v) < 1e9 for k, v in dim.items()):
        raise ValueError(f"차원 꼬리표는 {{'dim': {{축: 지수}}}} 여야 합니다: {tag!r:.80}")
    return dim


def _args(node, n_min, n_max=None):
    """``[머리, 인수..., {꼬리표}?]`` 에서 (인수 목록, 꼬리표) 를 뽑고 개수를 검사한다."""
    rest = node[1:]
    tag = rest.pop() if rest and isinstance(rest[-1], dict) else None
    if not n_min <= len(rest) <= (n_max if n_max is not None else n_min):
        raise ValueError(f"{node[0]} 노드의 인수 개수가 맞지 않습니다: {len(rest)}")
    return rest, _dim(tag)


def from_sexpr(node, ctx: Ctx, depth: int = 0):
    """s-식 JSON -> SymPy 객체. 모르는 머리·모양은 ValueError (프로토콜 오류)."""
    if depth > MAX_DEPTH:
        raise ValueError(f"식이 너무 깊습니다(상한 {MAX_DEPTH}).")
    if type(node) is int:  # 4절 예시의 지수·0 처럼 맨몸 정수는 정확한 정수. 소수·bool 은 거부.
        return sp.Integer(node)
    if not (isinstance(node, list) and node and isinstance(node[0], str)):
        raise ValueError(f"s-식 노드가 아닙니다: {node!r:.80}")
    head = node[0]
    if head == "Num":
        (text,), _ = _args(node, 1)
        if not (isinstance(text, str) and _INT.fullmatch(text)):
            raise ValueError(f"Num 은 정수 문자열이어야 합니다: {text!r:.40}")
        return sp.Integer(text)
    if head == "Rat":
        (num, den), _ = _args(node, 2)
        if not all(isinstance(t, str) and _INT.fullmatch(t) for t in (num, den)) or int(den) == 0:
            raise ValueError("Rat 은 정수 문자열 둘(분모 0 아님)이어야 합니다.")
        return sp.Rational(int(num), int(den))
    if head == "Dec":
        (text, dps), _ = _args(node, 2)
        if not (isinstance(text, str) and _DEC.fullmatch(text) and isinstance(dps, str)
                and dps.isdigit() and 1 <= int(dps) <= MAX_DPS):
            raise ValueError("Dec 은 [소수 문자열, 자릿수 문자열(1~%d)] 이어야 합니다." % MAX_DPS)
        return sp.Float(text, dps=int(dps))
    if head == "Sym":
        (name,), dim = _args(node, 1)
        if not (isinstance(name, str) and name.isidentifier()):
            raise ValueError(f"Sym 이름이 식별자가 아닙니다: {name!r:.40}")
        if dim is not None and ctx.dims.setdefault(name, dim) != dim:
            raise ValueError(f"기호 {name!r} 의 차원 꼬리표가 요청 안에서 다릅니다.")
        try:
            return sp.Symbol(name, **ctx.assume.get(name, {}))
        except Exception as error:  # 모순된 가정 등
            raise ValueError(f"기호 {name!r} 가정 오류: {error}") from error
    if head == "Const":
        (name,), _ = _args(node, 1)
        if name not in CONSTS:
            raise ValueError(f"모르는 상수: {name!r:.40}")
        return CONSTS[name]
    if head == "Dir":
        (name,), _ = _args(node, 1)
        if name not in LIMIT_DIRS:
            raise ValueError(f"Limit 방향은 {sorted(LIMIT_DIRS)} 중 하나여야 합니다.")
        return sp.Symbol(name)
    if head == "Bool":
        (value,), _ = _args(node, 1)
        if type(value) is not bool:
            raise ValueError("Bool 은 JSON true/false 여야 합니다.")
        return sp.true if value else sp.false
    if head == "Fn":  # 미지 함수 적용 ["Fn", "y", x, ...] — 이름은 사용자 식별자일 때만(예약 머리·상수와 겹치면 거부)
        if len(node) < 3 or not (isinstance(node[1], str) and node[1].isidentifier()) or node[1] in HEADS or node[1] in CONSTS:
            raise ValueError(f"Fn 은 [Fn, 사용자 함수 이름, 인수...] 여야 합니다(예약 이름 불가): {node!r:.80}")
        return sp.Function(node[1])(*(from_sexpr(a, ctx, depth + 1) for a in node[2:]))
    if head not in HEADS:
        raise ValueError(f"모르는 s-식 머리: {head!r:.40}")
    args = [from_sexpr(a, ctx, depth + 1) for a in node[1:]]
    try:
        return HEADS[head](*args)
    except (TypeError, ValueError) as error:  # 인수 개수·종류가 SymPy 에 안 맞음
        raise ValueError(f"{head} 조립 실패: {error}") from error


def to_sexpr(expr, ctx: Ctx, depth: int = 0):
    """SymPy 객체 -> s-식 JSON. 허용 목록 밖이면 Unsupported."""
    if depth > MAX_DEPTH:
        raise Unsupported(f"결과가 너무 깊습니다(상한 {MAX_DEPTH}).")
    if isinstance(expr, Decomp):
        defs = [["Def", name, to_sexpr(value, ctx, depth + 1)] for name, value in expr.defs]
        return ["Decomp", to_sexpr(expr.body, ctx, depth + 1), defs]
    if isinstance(expr, Family):
        return ["Family", to_sexpr(expr.expr, ctx, depth + 1), expr.name, "Z"]
    if isinstance(expr, CFrac):
        out = ["CFrac", to_sexpr(list(expr.terms), ctx, depth + 1)]
        return out + [to_sexpr(list(expr.period), ctx, depth + 1)] if expr.period else out
    if depth == 0 and isinstance(expr, sp.logic.boolalg.BooleanAtom):  # 맨 위 불 값만 Bool(안쪽은 Const true/false)
        return ["Bool", bool(expr)]
    if isinstance(expr, int) and not isinstance(expr, bool):
        return ["Num", str(expr)]
    if isinstance(expr, (list, tuple)):  # solve 등이 주는 파이썬 목록
        return ["List", *(to_sexpr(a, ctx, depth + 1) for a in expr)]
    if isinstance(expr, sp.Integer):
        return ["Num", str(int(expr))]
    if isinstance(expr, sp.Rational):
        return ["Rat", str(expr.p), str(expr.q)]
    if isinstance(expr, sp.Float):
        return ["Dec", str(expr), str(prec_to_dps(expr._prec))]
    for name, const in CONSTS.items():
        if expr is const:
            return ["Const", name]
    if type(expr) is sp.Symbol:
        if expr.name in LIMIT_DIRS:
            return ["Dir", expr.name]
        if not expr.name.isidentifier():
            raise Unsupported(f"식별자가 아닌 기호 이름: {expr.name!r:.40}")
        return ["Sym", expr.name, {"dim": ctx.dims[expr.name]}] if expr.name in ctx.dims else ["Sym", expr.name]
    if isinstance(expr, AppliedUndef):
        name = type(expr).__name__
        if not name.isidentifier() or name in HEADS or name in CONSTS:
            raise Unsupported(f"함수 이름을 s-식으로 쓸 수 없습니다: {name!r:.40}")
        return ["Fn", name, *(to_sexpr(a, ctx, depth + 1) for a in expr.args)]
    if isinstance(expr, sp.Derivative):  # 변수·횟수 쌍 -> [Derivative, 식, x, (2,) y, ...]
        tail = [t for v, n in expr.variable_count for t in ((v,) if n == 1 else (v, sp.Integer(n)))]
        return ["Derivative", *(to_sexpr(a, ctx, depth + 1) for a in (expr.expr, *tail))]
    name = _NAME_OF.get(type(expr))
    if name is None:
        raise Unsupported(f"허용 목록에 없는 결과 객체: {type(expr).__name__}")
    return [name, *(to_sexpr(a, ctx, depth + 1) for a in expr.args)]
