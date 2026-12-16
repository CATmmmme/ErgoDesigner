"""기호 대수 키워드(W2-11 S2): docs/symbolic-keywords.md 2~5.1절. 처리기 모양은 sympy_sidecar.OPS 주석.

요청의 ``mods``(수식어 낱말 목록)·``args``(인수 s-식 목록)·``precision`` 을 읽는다(정의서 1.1). 처리기는 ``_Call`` 하나를 받아
SymPy 값 또는 {"kind":…} dict 를 돌려주고, 감싸는 ``op`` 가 s-식 포장·오류 종류를 맡는다.
"""
from __future__ import annotations

import sympy as sp
from sympy.core.function import AppliedUndef

import sym_ast
from sym_ast import CFrac, Decomp, Family

OPS: dict = {}

ASSUME_WORDS = frozenset({"real", "integer", "even", "odd", "complex", "ALL"})  # `assume` 뒤의 낱말(정의서 3.1)
_CMP = {sp.StrictGreaterThan: "positive", sp.GreaterThan: "nonnegative",
        sp.StrictLessThan: "negative", sp.LessThan: "nonpositive"}  # 0 과 비교하는 가정 -> Symbol 가정
DEFAULT_DPS = 20  # float·eval 기본 정밀도 [사용자 2026-11-09]
DEFAULT_SERIES_N = 6  # series 기본 차수 [사용자 2026-11-09]
MAX_SERIES_N = 200  # [사용자 2026-11-09]


class Fail(Exception):
    """처리기 안에서 응답 kind 를 정해 중단한다(error·unsupported)."""

    def __init__(self, kind: str, note: str):
        super().__init__(note)
        self.kind, self.note = kind, note


def _pack(value, ctx, kind="expr", note=None) -> dict:
    """결과 값 -> {"kind", "expr"(s-식), "latex"}. 허용 목록 밖이면 unsupported."""
    try:
        out = sym_ast.to_sexpr(value, ctx)
    except sym_ast.Unsupported as error:
        return {"kind": "unsupported", "note": str(error)}
    res = {"kind": kind, "expr": out, "latex": _latex(value)}
    if note:
        res["note"] = note
    return res


def _latex(value) -> str:
    if isinstance(value, Decomp):
        value = value.body
    elif isinstance(value, Family):
        value = value.expr
    elif isinstance(value, CFrac):
        value = value.terms
    if isinstance(value, (list, tuple)):
        return "[" + ", ".join(_latex(v) for v in value) + "]"
    return sp.latex(value)


class _Call:
    """한 요청: 식·변수·수식어·인수. 수식어의 가정 낱말과 `x>0` 꼴 인수는 여기서 기호 가정으로 바꿔 식에 반영한다."""

    def __init__(self, name, e, syms, req, ctx, allowed, bounds_ok):
        self.name, self.req, self.ctx, self.notes, self.bounds = name, req, ctx, [], []
        mods, raw = req.get("mods", []), req.get("args", [])
        if not (isinstance(mods, list) and all(isinstance(m, str) for m in mods) and isinstance(raw, list)):
            raise Fail("error", "mods 는 낱말 목록, args 는 s-식 목록이어야 합니다.")
        args = [sym_ast.from_sexpr(a, ctx) for a in raw]
        words, self.mods, after = [], [], False
        for m in mods:
            if m == "assume":
                after = True
            elif after and m in ASSUME_WORDS:
                words.append(m)
            else:
                self.mods.append(m)
        for m in self.mods:
            if m == "fully" and name != "solve":
                self.notes.append("fully 는 solve 에서만 뜻이 있어 영향이 없습니다.")
            elif m == "using" and name != "solve":
                raise Fail("error", "using 은 solve 뒤에서만 쓸 수 있습니다.")
            elif m not in allowed and m not in ("fully", "using"):
                raise Fail("unsupported", f"수식어 {m!r} 는 {name} 에서 지원하지 않습니다.")
        new, rest = {}, []
        free = set(e.free_symbols).union(*(a.free_symbols for a in args))
        for w in words:
            if w in ("real", "integer", "even", "odd"):
                for s in free:
                    new.setdefault(s.name, {})[w] = True
        for a in args:
            if type(a) not in _CMP:
                rest.append(a)
                continue
            if isinstance(a.rhs, sp.Symbol) and not isinstance(a.lhs, sp.Symbol):
                a = a.reversed
            if not (isinstance(a.lhs, sp.Symbol) and a.rhs.is_number and a.rhs.is_real):
                raise Fail("error", "assume 부등식은 `변수 <비교> 실수` 꼴이어야 합니다.")
            if a.rhs == 0:
                new.setdefault(a.lhs.name, {})[_CMP[type(a)]] = True
            else:
                self.bounds.append((a.lhs.name, type(a), a.rhs))
        if self.bounds and not bounds_ok:
            raise Fail("unsupported", "0 이 아닌 경계 가정은 solve 에서만 쓸 수 있습니다.")
        mapping = {}
        for s in free:
            if s.name in new:
                merged = {**ctx.assume.get(s.name, {}), **new[s.name]}
                try:
                    mapping[s] = sp.Symbol(s.name, **merged)
                except Exception as error:  # 모순된 가정
                    raise Fail("error", f"기호 {s.name!r} 가정 오류: {error}") from error
                ctx.assume[s.name] = merged
        self.e = e.xreplace(mapping)
        self.args = [a.xreplace(mapping) for a in rest]
        self.syms = [mapping.get(s, s) for s in syms]

    def vars(self) -> list:
        """변수: 인수의 기호 -> 요청 vars -> 식의 자유 기호가 하나일 때 그것."""
        found = [a for a in self.args if isinstance(a, sp.Symbol)] or self.syms
        if found:
            return found
        free = sorted(self.e.free_symbols, key=str)
        if len(free) == 1:
            return free
        raise Fail("error", "변수를 정할 수 없습니다(인수로 변수를 적어 주세요).")

    def dps(self) -> int:
        """정수 인수 -> 요청 precision -> 기본 20."""
        for a in self.args:
            if isinstance(a, sp.Integer):
                n = int(a)
                break
        else:
            n = self.req.get("precision", DEFAULT_DPS)
        if not (type(n) is int and 1 <= n <= sym_ast.MAX_DPS):
            raise Fail("error", f"정밀도는 1~{sym_ast.MAX_DPS} 의 정수여야 합니다.")
        return n

    def raw(self):
        """정의서 1.2-4: evaluate(False) 로 다시 조립한 식."""
        with sp.evaluate(False):
            return sym_ast.from_sexpr(self.req["expr"], self.ctx)


def op(name, allowed=(), bounds_ok=False):
    """처리기를 OPS[name] 에 등록한다. 결과는 항상 dict 로 포장해 돌려준다."""
    def deco(fn):
        def run(e, syms, req, ctx):
            try:
                call = _Call(name, e, syms, req, ctx, frozenset(allowed), bounds_ok)
                res = fn(call)
            except Fail as fail:
                return {"kind": fail.kind, "note": fail.note}
            except (sp.PolynomialError, NotImplementedError) as error:
                return {"kind": "unsupported", "note": f"SymPy 가 풀지 못했습니다: {error}"}
            if not isinstance(res, dict):
                res = _pack(res, ctx)
            if call.notes:
                res["note"] = "; ".join(filter(None, [res.get("note"), *call.notes]))
            return res
        OPS[name] = run
        return fn
    return deco


# ---- 2절 대수 변형 -----------------------------------------------------------------------

@op("simplify")
def _simplify(c):
    return sp.simplify(c.e)


@op("assume")
def _assume(c):  # 단독 assume 은 simplify 를 잇는다 [사용자 2026-11-09]
    return sp.simplify(c.e)


@op("fully")
def _fully(c):  # 단독 fully 는 영향 없음 -> 키워드 없는 `expr ->` 와 같다
    c.notes.append("fully 는 solve 에서만 뜻이 있어 simplify 로 처리했습니다.")
    return sp.simplify(c.e)


@op("expand")
def _expand(c):
    return sp.expand(c.e)


@op("factor", ("complex", "real"))
def _factor(c):
    if "complex" in c.mods:
        return sp.factor(c.e, extension=sp.I)
    if "real" not in c.mods:
        return sp.factor(c.e)
    free = c.e.free_symbols
    if len(free) != 1 or not c.e.is_polynomial(*free):
        raise Fail("unsupported", "factor, real 은 단변수 다항식만 지원합니다.")
    (x,) = free
    coeff, facs = sp.factor_list(c.e)
    out = [coeff]
    for f, m in facs:  # 유리수 위 기약 인수마다 근호 꼴 실근을 일차식으로
        rts = [r for r, k in sp.roots(sp.Poly(f, x)).items() if r.is_real for _ in range(k)] if sp.degree(f, x) > 1 else []
        out += [(x - r) ** m for r in rts]
        left = sp.cancel(f / sp.Mul(*[x - r for r in rts])) if rts else f
        if left != 1:
            out.append(left ** m)
    return sp.Mul(*[t for t in out if t != 1], evaluate=False)


@op("collect")
def _collect(c):
    vs = [a for a in c.args if isinstance(a, sp.Symbol)] or c.syms
    if not vs:
        raise Fail("error", "collect 는 묶을 변수가 필요합니다.")
    return sp.collect(c.e, vs if len(vs) > 1 else vs[0])


def _combine_atan(e):
    """atan(p)+atan(q) -> atan((p+q)/(1-pq)), pq<1 이 실수로 확인될 때만(정의서 2절)."""
    if not isinstance(e, sp.Add):
        return e
    terms, merged = list(e.args), True
    while merged:
        merged = False
        ats = [t for t in terms if isinstance(t, sp.atan)]
        for i, s in enumerate(ats):
            for t in ats[i + 1:]:
                p, q = s.args[0], t.args[0]
                if p.is_real and q.is_real and (p * q < 1) == sp.true:
                    terms.remove(s)
                    terms.remove(t)
                    terms.append(sp.atan((p + q) / (1 - p * q)))
                    merged = True
                    break
            if merged:
                break
    return sp.Add(*terms)


@op("combine", ("exp", "log", "ln", "sincos", "sinhcosh", "atan"))
def _combine(c):
    rules = {"exp": sp.powsimp, "log": sp.logcombine, "ln": sp.logcombine, "sincos": sp.trigsimp,
             "sinhcosh": sp.trigsimp, "atan": _combine_atan}
    e = c.e
    for m in [m for m in c.mods if m in rules] or ["exp", "log", "sincos"]:
        e = rules[m](e)
    return e


@op("parfrac", ("complex",))
def _parfrac(c):
    v = c.vars()[0]
    return sp.apart(c.e, v, extension=sp.I) if "complex" in c.mods else sp.apart(c.e, v)


def _nest(terms):
    """[a0, a1, ...] -> a0 + 1/(a1 + 1/(...)) 을 줄이지 않고 짠다."""
    with sp.evaluate(False):
        out = terms[-1]
        for t in reversed(terms[:-1]):
            out = sp.Add(t, sp.Pow(out, -1))
        return out


@op("confrac", ("fraction", "matrix"))
def _confrac(c):
    if "matrix" in c.mods:
        raise Fail("unsupported", "confrac, matrix: 행렬 결과 노드가 허용 목록에 없습니다.")
    e = c.e
    if not e.free_symbols:
        try:
            terms = sp.continued_fraction(e)
        except (ValueError, TypeError) as error:
            raise Fail("unsupported", f"confrac 은 유리수·이차 무리수만 전개합니다: {error}") from error
        period = terms.pop() if terms and isinstance(terms[-1], list) else []
        if "fraction" not in c.mods:
            return CFrac(terms, period)
        if period:
            raise Fail("unsupported", "순환 연분수는 fraction 으로 쓸 수 없습니다.")
        return _nest(terms)
    v = c.vars()[0]  # 변수 유리식: 다항식 유클리드 호제법. 예제대로 중첩식으로 돌려준다
    num, den = sp.fraction(sp.together(e))
    try:
        p, q = sp.Poly(num, v), sp.Poly(den, v)
    except sp.PolynomialError as error:
        raise Fail("error", f"{v} 의 유리식이 아닙니다: {error}") from error
    terms = []
    while True:
        quo, rem = p.div(q)
        terms.append(quo.as_expr())
        if rem.is_zero:
            return _nest(terms)
        p, q = q, rem


@op("coeffs", ("degree",))
def _coeffs(c):
    v = c.vars()[0]
    try:
        cs = sp.Poly(c.e, v).all_coeffs()[::-1]  # 상수항부터 [사용자 2026-11-09]
    except sp.PolynomialError as error:
        raise Fail("error", f"{v} 의 다항식이 아닙니다: {error}") from error
    return [[k, i] for i, k in enumerate(cs)] if "degree" in c.mods else cs


# ---- 3절 급수·치환·정밀도·가정·다시 쓰기 ---------------------------------------------------------

@op("series", ("standard",))
def _series(c):
    args, point, n = list(c.args), 0, DEFAULT_SERIES_N
    if args and isinstance(args[0], sp.Equality):
        v, point = args.pop(0).args
    elif args and isinstance(args[0], sp.Symbol):
        v = args.pop(0)
    else:
        v = c.vars()[0]
    if not isinstance(v, sp.Symbol):
        raise Fail("error", "series 의 변수는 기호여야 합니다.")
    if args:
        if not (isinstance(args[0], sp.Integer) and 1 <= args[0] <= MAX_SERIES_N):
            raise Fail("error", f"series 차수는 1~{MAX_SERIES_N} 의 정수여야 합니다.")
        n = int(args[0])
    s = sp.series(c.e, v, point, n)
    return s if "standard" in c.mods else s.removeO()


@op("substitute", ("raw",))
def _substitute(c):
    pairs = [(a.lhs, a.rhs) for a in c.args if isinstance(a, sp.Equality)]
    if not pairs:
        raise Fail("error", "substitute 는 `a=b` 꼴 인수가 필요합니다.")
    e = c.raw() if "raw" in c.mods else c.e
    if "raw" in c.mods:
        with sp.evaluate(False):
            return e.xreplace(dict(pairs))
    lhs, rhs = pairs[0]
    if (isinstance(e, sp.Integral) and len(pairs) == 1 and isinstance(lhs, sp.Symbol)
            and lhs not in e.free_symbols | set(e.variables)):
        return e.transform(rhs, lhs)  # u 치환: u=g(x) -> Integral.transform(g(x), u)
    return e.subs(pairs, simultaneous=True) if len(pairs) > 1 else e.subs(lhs, rhs)


@op("explicit", ("ALL",))
def _explicit(c):  # 정의된 이름은 Rust 가 이미 풀어 보냈다 -> 줄이지 않고 되돌린다
    return c.raw()


@op("float")
def _float(c):
    return c.e.evalf(c.dps())


@op("rectangular")
def _rectangular(c):
    return sp.expand_complex(c.e)


_REWRITE = {"Φ": sp.Heaviside, "fact": sp.factorial, "ln": sp.log, "log": sp.log, "signum": sp.sign,
            **{n: getattr(sp, n) for n in "acos acot asin atan atan2 arg cos cosh cot coth exp gamma sign sin sinh "
                                          "tan tanh".split()}}
_REPLACE = {"sincos": ((sp.tan, lambda a: sp.sin(a) / sp.cos(a)), (sp.cot, lambda a: sp.cos(a) / sp.sin(a)),
                       (sp.sec, lambda a: 1 / sp.cos(a)), (sp.csc, lambda a: 1 / sp.sin(a))),
            "sinhcosh": ((sp.tanh, lambda a: sp.sinh(a) / sp.cosh(a)), (sp.coth, lambda a: sp.cosh(a) / sp.sinh(a)),
                         (sp.sech, lambda a: 1 / sp.cosh(a)), (sp.csch, lambda a: 1 / sp.sinh(a)))}


@op("rewrite", (*_REWRITE, *_REPLACE, "raw"))
def _rewrite(c):
    targets = [m for m in c.mods if m in _REWRITE or m in _REPLACE]
    if not targets:
        raise Fail("error", "rewrite 는 바꿀 함수 이름이 필요합니다.")
    target = targets[0]

    def go(e):
        if target in _REPLACE:
            for kind, to in _REPLACE[target]:
                e = e.replace(kind, to)
            return e
        return e.rewrite(_REWRITE[target])

    if "raw" in c.mods:
        with sp.evaluate(False):
            return go(c.raw())
    out = go(c.e)
    if out == c.e and target in ("Φ", "signum", "sign") and any(s.is_real is not True for s in c.e.free_symbols):
        c.notes.append("변수가 기본(복소)이라 바뀌지 않았습니다. assume, real 로 제한해 보세요.")
    return out


# ---- 5.1절 decomp ------------------------------------------------------------------------

def _extract(e, pred, limit):
    """위에서 아래로 pred 를 만족하는 가장 바깥 부분식을 _z1, _z2, … 로 바꾼다(같은 식은 같은 변수). (본문, 정의)"""
    defs, seen = [], {}

    def walk(node):
        if pred(node):
            if node not in seen:
                if len(defs) >= limit:
                    return node
                seen[node] = sym_ast.z_symbol(len(defs) + 1)
                defs.append((seen[node], node))
            return seen[node]
        if not node.args:
            return node
        new = [walk(a) for a in node.args]
        return node.func(*new) if new != list(node.args) else node
    return walk(e), defs


@op("decomp", ("coeff", "power", "func", "parts", "expr", "max"))
def _decomp(c):
    kinds = [m for m in c.mods if m in ("coeff", "power", "func", "parts", "expr")]
    kind = kinds[0] if kinds else "expr"  # [사용자 2026-11-09] 수식어 없으면 expr
    limit = int(c.args[0]) if "max" in c.mods and c.args and isinstance(c.args[0], sp.Integer) else 10 ** 9
    e = c.e
    if kind == "expr":
        reps, (body,) = sp.cse(e, symbols=(sym_ast.z_symbol(i) for i in range(1, 10 ** 4)))
        for sym, sub in reversed(reps[limit:]):  # max 를 넘는 정의는 본문에 도로 넣는다
            body = body.xreplace({sym: sub})
        defs = [(s, v) for s, v in reps[:limit]]
    elif kind == "coeff":
        terms, defs, parts = e.as_ordered_terms(), [], []
        for t in terms:
            k, rest = t.as_coeff_Mul()
            if k in (1, -1) or len(defs) >= limit:
                parts.append(t)
            else:
                defs.append((sym_ast.z_symbol(len(defs) + 1), k))
                parts.append(defs[-1][0] if rest == 1 else sp.Mul(defs[-1][0], rest, evaluate=False))
        body = sp.Add(*parts, evaluate=False)
    elif kind == "parts":
        terms = e.as_ordered_terms()
        defs = [(sym_ast.z_symbol(i), t) for i, t in enumerate(terms[:limit], 1)]
        body = sp.Add(*([s for s, _ in defs] + terms[limit:]), evaluate=False)
    else:
        pred = ((lambda n: isinstance(n, sp.Pow) and n.exp.is_real and n.exp >= 2) if kind == "power"
                else (lambda n: isinstance(n, sp.Function)))
        body, defs = _extract(e, pred, limit)
    return Decomp(body, [(s.name, v) for s, v in defs])


# ---- 4절 solve ---------------------------------------------------------------------------

def _skey(v):
    """해 정렬: 실수 오름차순 -> 복소(실수부, 허수부). 수로 못 읽는 해(기호 포함)는 뒤에 입력 순서대로."""
    try:
        z = complex(sp.N(v))
    except (TypeError, ValueError):
        return (2, 0.0, 0.0)
    return (0, z.real, 0.0) if abs(z.imag) < 1e-12 else (1, z.real, z.imag)


def _interval(kind, value):
    return {sp.StrictGreaterThan: sp.Interval.open(value, sp.oo), sp.GreaterThan: sp.Interval(value, sp.oo),
            sp.StrictLessThan: sp.Interval.open(-sp.oo, value), sp.LessThan: sp.Interval(-sp.oo, value)}[kind]


def _set_result(c, res, limit):
    """solveset 결과 집합 -> 응답. 유한 해는 정렬 목록, 정수 매개 해는 Family, 못 푼 부분은 partial."""
    pieces = list(res.args) if isinstance(res, sp.Union) else [res]
    known, rest, finite, k = [], [], [], 0
    for p in pieces:
        if isinstance(p, sp.FiniteSet):
            finite += list(p)
        elif isinstance(p, sp.ImageSet) and p.base_set == sp.S.Integers and len(p.lamda.variables) == 1:
            k += 1
            (n,) = p.lamda.variables
            known.append(Family(p.lamda.expr.xreplace({n: sp.Symbol(f"_n{k}")}), f"_n{k}"))
        elif isinstance(p, sp.ConditionSet):
            rest.append(p)
        elif p == sp.S.EmptySet:
            continue
        else:
            known.append(p)  # Interval 등 허용 목록 안의 집합
    if rest and not (finite or known):
        raise Fail("unsupported", f"닫힌 꼴 해를 얻지 못했습니다: {rest[0]}")
    note = None
    if len(finite) > limit or len(known) > limit:
        note = f"max {limit} 로 해를 잘랐습니다."
        finite, known = sorted(finite, key=_skey)[:limit], known[:limit]
    if rest:
        note = "; ".join(filter(None, [note, "나머지 해: " + ", ".join(str(r) for r in rest)]))
    kind = "partial" if rest else "expr"
    if not finite and not known:
        return {"kind": "no_solution", "expr": ["List"]}
    if not known:
        out = _pack(sorted(finite, key=_skey), c.ctx, "partial" if rest else "solutions")
    elif len(known) == 1 and not finite:
        out = _pack(known[0], c.ctx, kind)
    else:
        parts = [_pack(p, c.ctx)["expr"] for p in known] + ([_pack(sp.FiniteSet(*finite), c.ctx)["expr"]] if finite else [])
        out = {"kind": kind, "expr": ["Union", *parts], "latex": ""}
    if note:
        out["note"] = note
    return out


@op("solve", ("real", "eval", "generated", "using", "fully", "max"), bounds_ok=True)
def _solve(c):
    e = c.e
    items = list(e.args) if isinstance(e, sp.Tuple) else [e]
    eqs = []
    for it in items:
        if type(it) in _CMP or isinstance(it, sp.Unequality):
            raise Fail("unsupported", "solve·find 는 등식만 풉니다(부등 제약은 지원하지 않음).")
        eqs.append(it.lhs - it.rhs if isinstance(it, sp.Equality) else it)
    if any(isinstance(d.expr, AppliedUndef) for it in items for d in it.atoms(sp.Derivative)):  # ODE: y'(x)+y(x)=x
        try:
            sols = sym_ast.solve_ode(items, [*c.args, *c.syms])
        except sym_ast.Unsupported as error:
            return _pack(c.e, c.ctx, "unsupported", str(error))
        return _pack(sols[0], c.ctx) if len(sols) == 1 else _pack(sols, c.ctx, "solutions")
    vs =[a for a in c.args if isinstance(a, sp.Symbol)] or c.syms
    if not vs:
        free = sorted(set().union(*(f.free_symbols for f in eqs)), key=str)
        if len(free) != 1:
            raise Fail("error", "solve 는 풀 변수를 인수로 적어야 합니다.")
        vs = free
    if "real" in c.mods:
        real = {v: sp.Symbol(v.name, **{**c.ctx.assume.get(v.name, {}), "real": True}) for v in vs}
        eqs, vs = [f.xreplace(real) for f in eqs], [real[v] for v in vs]
    ranges = [a for a in c.args if isinstance(a, sp.Set)] + [_interval(k, v) for _, k, v in c.bounds]
    limit = int(next((a for a in c.args if isinstance(a, sp.Integer)), 10 ** 9)) if "max" in c.mods else 10 ** 9
    if "fully" in c.mods or ranges:
        if len(vs) != 1 or len(eqs) != 1:
            raise Fail("unsupported", "fully·정의역 범위는 식 하나·변수 하나만 지원합니다.")
        dom = sp.Intersection(*ranges) if ranges else sp.S.Complexes
        return _set_result(c, sp.solveset(eqs[0], vs[0], domain=dom), limit)
    # 식 하나·변수 하나는 목록 꼴로 주면 다항 연립 풀이로 가 5차 이상을 못 풀므로 풀어서 준다
    sols = sp.solve(eqs[0], vs[0], dict=True) if len(eqs) == len(vs) == 1 else sp.solve(eqs, vs, dict=True)
    rows = sorted(([s.get(v, v) for v in vs] for s in sols), key=lambda r: [_skey(x) for x in r])
    if not rows:
        return {"kind": "no_solution", "expr": ["List"]}
    vals = [r[0] for r in rows] if len(vs) == 1 else rows
    if "eval" in c.mods:
        n = c.dps()
        vals = [v.evalf(n) for v in vals] if len(vs) == 1 else [[x.evalf(n) for x in r] for r in rows]
    defs, body = [], sp.Tuple(*(sp.Tuple(*v) if isinstance(v, list) else v for v in vals))
    if "generated" in c.mods:  # 닫힌 식이 없는 근 -> _zk
        roots = [n for n in sp.preorder_traversal(body) if isinstance(n, sp.CRootOf)]
        roots = sorted(set(roots), key=roots.index)
        names = {r: sym_ast.z_symbol(i) for i, r in enumerate(roots, 1)}
        defs, body = [(names[r].name, r) for r in roots], body.xreplace(names)
    if "using" in c.mods:
        subs = {a.lhs: a.rhs for a in c.args if isinstance(a, sp.Equality)}
        missing = [s for s in subs if s not in body.free_symbols]
        if not subs or missing:
            raise Fail("error", f"using 으로 바꿀 생성 변수가 결과에 없습니다: {missing or '인수 없음'}")
        body = body.xreplace(subs)
        defs = [d for d in defs if sp.Symbol(d[0]) not in subs]
    out = list(body.args)
    out = [list(x.args) if isinstance(x, sp.Tuple) else x for x in out]
    return _pack(Decomp(out, defs), c.ctx) if defs else _pack(out, c.ctx, "solutions")


OPS["find"] = OPS["solve"]  # 솔브 블록 find 의 기호 풀이는 solve 와 같은 호출(정의서 4.1)
