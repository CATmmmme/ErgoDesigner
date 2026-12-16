"""py-userfunc 보조: 사용자가 문서 폴더에 쓴 Python 함수를 패드 식(`py_call`)에서 부른다(W9-2 UF1, docs/design-plan.md 45행·X21).

넷째 보조다 — 기호(py-sympy)·셀렉터·솔버 보조와 **다른 프로세스**라서 사용자 코드가 멈추거나 죽어도 다른 보조가 함께 죽지 않는다.
봉투는 sympy_sidecar.py 와 같다: UTF-8 한 줄 JSON, ``request_id`` 는 Rust 전송 번호(0 이상 정수)로 그대로 되돌리고, NaN·Infinity 는 거절하며,
잘못된 한 줄은 ``protocol_error`` 로 답한 뒤 다음 줄을 계속 받는다. 명령은 ``init``·``call``·``forget``(닫힌 문서의 모듈 버리기) 뿐이다.

**이 보조는 사용자 코드를 가두지 않는다.** 사용자 파일은 보조와 같은 권한으로 그대로 실행된다(파일·네트워크·다른 프로그램 모두 닿는다).
막는 장치는 Rust 쪽 신뢰 규칙 하나뿐이다 — 신뢰하지 않은 문서에서는 이 보조를 띄우지도 않는다. 시간 초과·취소는 Rust 가 프로세스를 끄고, 다음 호출이 새로 띄운다.
여기서 하는 것은 프로토콜 보호뿐이다: 사용자 코드의 표준 출력·표준 입력이 통로를 깨지 못하게 하고(``_isolate``), 결과는 유한한 실수만 받는다.

소스 글은 호스트가 문서 폴더 아래 ``.py`` 만 검사해 읽은 것을 요청에 실어 보낸다 — 보조는 경로를 열지 않는다. ``fingerprint`` 가 바뀌면 다시 실행해 읽어 들인다.

실행: ``python py/userfunc_sidecar.py``
"""
from __future__ import annotations

import contextlib
import json
import math
import numbers
import os
import signal
import sys
import threading
import time

sys.dont_write_bytecode = True

PROTOCOL = 1
COMMANDS = ("init", "call", "forget")
#: 부모가 살아 있는지 보는 간격(초) `[AI 제안]` — 앱이 죽은 뒤 보조가 남는 시간의 상한. 1 s 면 확인 비용(getppid 한 번)이 무시할 만하다.
PARENT_POLL = 1.0
#: 한 문서가 읽는 파일 상한(pad-core `MAX_FILES` 64)과 같다 — 넘으면 가장 오래된 모듈부터 버린다.
MAX_MODULES = 64
#: 오류 문장 상한(글자) — 사용자 예외가 거대한 글을 내도 응답 한 줄이 작게 남는다.
MAX_MESSAGE = 400
#: 한 호출의 인자 수 상한 — pad-core `MAX_ARGS` 와 같다.
MAX_ARGS = 16

#: 열쇠 = (문서 scope, 경로). scope 는 호스트가 문서마다 주는 번호(없으면 0) — 다른 문서가 같은 상대 경로·같은 내용의 파일을 써도 전역 상태를 나눠 쓰지 않는다.
_modules: dict[tuple[int, str], tuple[int, dict]] = {}


class Failure(Exception):
    """사용자 코드 쪽 실패 — 응답의 ``code``·``message`` 가 된다(``ok: false``)."""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code
        self.message = message[:MAX_MESSAGE]


def _request_no(value) -> bool:
    return type(value) is int and value >= 0   # Rust 쪽 u64 전송 번호


def _line_in(error: BaseException, path: str) -> str:
    """오류가 난 사용자 파일의 줄 번호(없으면 빈 글)."""
    line = None
    tb = error.__traceback__
    while tb is not None:
        if tb.tb_frame.f_code.co_filename == path:
            line = tb.tb_lineno
        tb = tb.tb_next
    return f" ({path} {line}행)" if line else ""


def _describe(error: BaseException, path: str) -> str:
    try:
        text = f"{type(error).__name__}: {error}"
    except Exception:  # noqa: BLE001 - 사용자 예외의 __str__ 이 다시 터져도 응답은 낸다
        text = type(error).__name__
    return text[:MAX_MESSAGE] + _line_in(error, path)


def _load(scope: int, path: str, fingerprint: int, source: str) -> dict:
    """소스를 한 번 실행해 이름 공간을 얻는다. 같은 문서(scope)·같은 경로·같은 지문이면 다시 실행하지 않는다(실패는 남기지 않는다)."""
    key = (scope, path)
    cached = _modules.get(key)
    if cached is not None and cached[0] == fingerprint:
        return cached[1]
    _modules.pop(key, None)
    namespace = {"__name__": "pad_user_function", "__file__": path}
    try:
        exec(compile(source, path, "exec"), namespace)
    except (Exception, SystemExit) as error:  # noqa: BLE001 - 사용자 코드의 어떤 실패도 그 호출의 오류다
        raise Failure("py_load_error", f"{path} 를 읽어 들이지 못했습니다: {_describe(error, path)}") from None
    while len(_modules) >= MAX_MODULES:
        _modules.pop(next(iter(_modules)))
    _modules[key] = (fingerprint, namespace)
    return namespace


def _number(value) -> float:
    if isinstance(value, bool) or not isinstance(value, numbers.Real):
        raise Failure("py_bad_result", f"함수의 결과가 실수가 아닙니다({type(value).__name__})")
    try:
        x = float(value)
    except (OverflowError, ValueError, TypeError):
        raise Failure("py_bad_result", "함수의 결과를 실수로 바꿀 수 없습니다") from None
    if not math.isfinite(x):
        raise Failure("py_bad_result", "함수의 결과가 유한한 수가 아닙니다")
    return x


def _call(request: dict) -> dict:
    path, source, name, args = request.get("path"), request.get("source"), request.get("func"), request.get("args")
    fingerprint = request.get("fingerprint")
    if not (isinstance(path, str) and isinstance(source, str) and _request_no(fingerprint)):
        raise ValueError("path·source 는 글, fingerprint 는 0 이상의 정수여야 합니다.")
    if not (isinstance(name, str) and name.isidentifier() and not name.startswith("_")):
        raise ValueError("func 는 밑줄로 시작하지 않는 식별자여야 합니다.")
    if not (isinstance(args, list) and len(args) <= MAX_ARGS
            and all(type(a) in (int, float) and math.isfinite(a) for a in args)):
        raise ValueError(f"args 는 유한한 수 {MAX_ARGS}개 이하의 목록이어야 합니다.")
    scope = request.get("scope", 0)
    if not _request_no(scope):
        raise ValueError("scope 는 0 이상의 정수여야 합니다.")
    timeout = request.get("timeout_ms")
    if timeout is not None and not (type(timeout) is int and timeout > 0):
        raise ValueError("timeout_ms 는 양의 정수여야 합니다.")   # 검사만 한다 — 시간 초과는 Rust 가 프로세스를 끈다
    base = {"type": "call_result", "id": request.get("id")}
    try:
        function = _load(scope, path, fingerprint, source).get(name)
        if not callable(function):
            raise Failure("py_no_function", f"{path} 에 함수 '{name}' 이(가) 없습니다")
        try:
            result = function(*[float(a) for a in args])
        except (Exception, SystemExit) as error:  # noqa: BLE001 - 사용자 함수의 어떤 실패도 그 호출의 오류다
            raise Failure("py_error", _describe(error, path)) from None
        return {**base, "ok": True, "value": _number(result)}
    except Failure as failure:
        return {**base, "ok": False, "code": failure.code, "message": failure.message}


def _forget(request: dict) -> dict:
    """닫힌 문서(scope)의 모듈을 버린다 — 닫힌 문서가 캐시 칸을 차지해 열려 있는 문서의 모듈을 밀어내지 않게 한다. 없는 scope 도 오류가 아니다."""
    scope = request.get("scope")
    if not _request_no(scope):
        raise ValueError("scope 는 0 이상의 정수여야 합니다.")
    for key in [k for k in _modules if k[0] == scope]:
        del _modules[key]
    return {"type": "forgotten", "id": request.get("id")}


def handle(request: dict) -> dict:
    """한 메시지를 처리한다."""
    if not isinstance(request, dict):
        raise ValueError("요청은 JSON 객체여야 합니다.")
    start = time.perf_counter()
    kind = request.get("type")
    if kind == "init":
        response = {"type": "ready", "sidecar": "py-userfunc", "protocol": PROTOCOL, "commands": list(COMMANDS),
                    "diagnostics": {"python": sys.version.split()[0]}}
    elif kind == "call":
        response = _call(request)
    elif kind == "forget":
        response = _forget(request)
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
            response = {"type": "protocol_error", "message": f"사용자 함수 요청 처리 실패: {error}"[:MAX_MESSAGE]}
            if isinstance(request, dict):
                if "id" in request:
                    response["id"] = request["id"]
                if _request_no(request.get("request_id")):
                    response["request_id"] = request["request_id"]
            text = json.dumps(response, ensure_ascii=False, allow_nan=False)
        sink.write(text + "\n")
        sink.flush()


def _isolate():
    """프로토콜 통로를 사용자 코드에서 떼어 낸다: 통로(0·1 번)는 복제한 핸들로 옮기고, 0 번은 빈 입력으로, 1 번은 표준 오류로 돌린다.
    그러면 ``print``·C 확장의 출력·``input()`` 이 응답 줄을 깨거나 다음 요청을 가로채지 못한다(코드를 가두는 것은 아니다)."""
    source = os.fdopen(os.dup(0), "r", encoding="utf-8", errors="strict", newline="\n")
    sink = os.fdopen(os.dup(1), "w", encoding="utf-8", errors="strict", newline="\n")
    sys.stdout.flush()
    null = os.open(os.devnull, os.O_RDONLY)
    os.dup2(null, 0)
    os.close(null)
    try:
        os.dup2(2, 1)
    except OSError:  # 표준 오류가 닫혀 있으면 버리는 곳으로
        out = os.open(os.devnull, os.O_WRONLY)
        os.dup2(out, 1)
        os.close(out)
    return source, sink


def _die_with_parent() -> None:
    """부모(앱)가 죽으면 스스로 끝난다(유닉스). 호스트는 이 보조를 자기 프로세스 그룹으로 띄우므로(사용자 함수가 갈라낸 자식까지 한 번에 끄려고)
    터미널 Ctrl+C 가 이 그룹에 닿지 않고, 계산 중에는 표준 입력 EOF 도 읽지 않는다 — 그래서 부모 pid 가 바뀌는 것(고아가 됨)을 지켜본다.
    그룹 우두머리일 때만 그룹째 끈다(시험에서 이 파일을 다른 그룹에서 돌려도 남의 그룹을 끄지 않는다). 윈도는 이 스레드를 띄우지 않는다(호스트가 `taskkill /T`)."""
    if os.name != "posix":
        return
    parent = os.getppid()

    def watch() -> None:
        while True:
            time.sleep(PARENT_POLL)
            if os.getppid() != parent:
                try:
                    if os.getpgrp() == os.getpid():
                        os.killpg(os.getpgrp(), signal.SIGKILL)
                except OSError:
                    pass
                os._exit(1)

    threading.Thread(target=watch, daemon=True).start()


def main() -> None:
    if sys.stderr is not None:
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    source, sink = _isolate()
    _die_with_parent()
    serve(source, sink)


if __name__ == "__main__":
    main()
