"""py-sympy 보조: stdin/stdout UTF-8 JSON 줄 (docs/design-plan.md 1.3·4절).

봉투는 셀렉터 sidecar.py 와 같다 — ``request_id`` 는 Rust 전송 번호로 그대로 되돌리고, 잘못된 한 줄은
``protocol_error`` 로 답한 뒤 다음 줄을 계속 받는다. stdout 에는 프로토콜만 쓴다.
명령은 ``init``·``sym`` 뿐이고(``calc``·``run`` 등은 protocol_error), 시간 초과는 Rust 가 프로세스를 죽여 처리하므로
``timeout_ms`` 는 검사만 하고 여기서 재지 않는다.

실행: ``python py/sympy_sidecar.py``
"""
from __future__ import annotations

import contextlib
import json
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))  # 같은 폴더의 sym_ast

import mpmath  # noqa: E402
import sympy as sp  # noqa: E402

import sym_alg  # noqa: E402
import sym_ast  # noqa: E402
import sym_calc  # noqa: E402

PROTOCOL = 1
COMMANDS = ("init", "sym")

# design-plan 4절 '지원 op'. 값이 None 이면 아직 자리만 있음 -> kind=unsupported.
# 처리기는 (SymPy 식, 변수 기호 목록, 요청 dict, Ctx) -> SymPy 결과, 또는 "kind" 가 든 dict(응답에 그대로 합침).
# 'inv*' 는 역변환 셋으로 풀어 적었다. 키워드 의미는 docs/symbolic-keywords.md.
OPS = {name: None for name in (
    "simplify expand factor collect combine parfrac confrac coeffs series substitute solve assume rewrite fully "
    "decomp float rectangular laplace fourier ztrans invlaplace invfourier invztrans cauchy diff integrate limit "
    "dsolve isContinuous discontPoints extrema getVariables").split()}
# 채우기 갈래: 대수(S2) sym_alg.OPS, 미적분·변환(S3) sym_calc.OPS — 자기 파일만 고친다.
OPS.update(sym_alg.OPS)
OPS.update(sym_calc.OPS)


def _request_no(value) -> bool:
    return type(value) is int and value >= 0   # Rust 쪽 u64 전송 번호


def _sym(request: dict) -> dict:
    op = request.get("op")
    if op not in OPS:
        raise ValueError(f"알 수 없는 op: {op!r:.40}")
    timeout = request.get("timeout_ms")
    if timeout is not None and not (type(timeout) is int and timeout > 0):
        raise ValueError("timeout_ms 는 양의 정수여야 합니다.")
    base = {"type": "sym_result", "id": request.get("id")}
    if OPS[op] is None:
        return {**base, "kind": "unsupported", "note": f"op {op!r} 는 아직 구현되지 않았습니다."}
    ctx = sym_ast.Ctx(assume=sym_ast.parse_assume(request.get("assume")))
    names = request.get("vars", [])
    if not (isinstance(names, list) and all(isinstance(n, str) and n.isidentifier() for n in names)):
        raise ValueError("vars 는 식별자 문자열 목록이어야 합니다.")
    syms = [sp.Symbol(n, **ctx.assume.get(n, {})) for n in names]
    if "expr" not in request:
        raise ValueError("expr 가 필요합니다.")
    expr = sym_ast.from_sexpr(request["expr"], ctx)
    result = OPS[op](expr, syms, request, ctx)
    if isinstance(result, dict):
        return {**base, **result}
    try:
        out = sym_ast.to_sexpr(result, ctx)
    except sym_ast.Unsupported as error:
        return {**base, "kind": "unsupported", "note": str(error)}
    return {**base, "kind": "expr", "expr": out, "latex": sp.latex(result)}


def handle(request: dict) -> dict:
    """한 메시지를 처리한다."""
    if not isinstance(request, dict):
        raise ValueError("요청은 JSON 객체여야 합니다.")
    start = time.perf_counter()
    kind = request.get("type")
    if kind == "init":
        response = {"type": "ready", "sidecar": "py-sympy", "protocol": PROTOCOL, "commands": list(COMMANDS),
                    "ops": sorted(k for k, v in OPS.items() if v), "pending_ops": sorted(k for k, v in OPS.items() if not v),
                    "diagnostics": {"python": sys.version.split()[0], "sympy": sp.__version__, "mpmath": mpmath.__version__}}
    elif kind == "sym":
        response = _sym(request)
    else:
        raise ValueError("알 수 없는 요청 종류입니다.")
    response["ms"] = (time.perf_counter() - start) * 1000
    if "request_id" in request:
        if not _request_no(request["request_id"]):
            raise ValueError("request_id 는 0 이상의 정수여야 합니다.")
        response["request_id"] = request["request_id"]
    return response


def _reject_constant(name):
    raise ValueError(f"JSON 에 없는 값입니다: {name}")


def serve(source, sink) -> None:
    """잘못된 한 줄은 오류로 끝내고 다음 줄을 계속 받는다. EOF면 정상 종료한다."""
    for line in source:
        request = None
        try:
            request = json.loads(line, parse_constant=_reject_constant)
            with contextlib.redirect_stdout(sys.stderr):
                response = handle(request)
            text = json.dumps(response, ensure_ascii=False, allow_nan=False)
        except Exception as error:  # noqa: BLE001 - 프로토콜 경계에서 오류를 응답한다
            response = {"type": "protocol_error", "message": f"기호 요청 처리 실패: {error}"}
            if isinstance(request, dict):
                if "id" in request:
                    response["id"] = request["id"]
                if _request_no(request.get("request_id")):
                    response["request_id"] = request["request_id"]
            text = json.dumps(response, ensure_ascii=False, allow_nan=False)
        sink.write(text + "\n")
        sink.flush()


def main() -> None:
    for stream in (sys.stdin, sys.stdout, sys.stderr):
        if stream is not None:
            stream.reconfigure(encoding="utf-8", errors="strict")
    serve(sys.stdin, sys.stdout)


if __name__ == "__main__":
    main()
