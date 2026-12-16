"""py-userfunc 보조 단위 시험(W9-2 UF1): 봉투·함수 부르기·오류 코드·모듈 다시 읽기, 그리고 실제 프로세스에서 표준 출력·표준 입력을 건드리는 사용자 코드. 창·앱 없음."""
import io
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import pytest

PY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(PY))

import userfunc_sidecar as sc  # noqa: E402

SOURCE = """
import math

def add(a, b):
    return a + b

def boom(x):
    return 1 / x

def text(x):
    return "abc"

def nan(x):
    return float("nan")

def big(x):
    return 10 ** 400

def flag(x):
    return True

def bye(x):
    raise SystemExit(3)

def _private(x):
    return 1

value = 3
"""


@pytest.fixture(autouse=True)
def fresh():
    sc._modules.clear()
    yield
    sc._modules.clear()


def ask(*requests):
    out = io.StringIO()
    sc.serve(io.StringIO("".join(r if isinstance(r, str) else json.dumps(r) + "\n" for r in requests)), out)
    return [json.loads(line) for line in out.getvalue().splitlines()]


def call(func, args=(), source=SOURCE, path="f.py", fingerprint=1, no=1):
    return ask({"type": "call", "id": no, "request_id": no, "path": path, "fingerprint": fingerprint, "source": source,
                "func": func, "args": list(args)})[0]


def test_init_names_the_fourth_helper_and_its_commands():
    [ready] = ask({"type": "init", "request_id": 4})
    assert (ready["type"], ready["sidecar"], ready["commands"], ready["request_id"]) == ("ready", "py-userfunc", ["init", "call", "forget"], 4)


def test_golden_call_returns_the_number_and_echoes_ids():
    r = call("add", [3, 4.5], no=9)
    assert (r["type"], r["ok"], r["value"], r["id"], r["request_id"]) == ("call_result", True, 7.5, 9, 9)


def test_user_exception_is_a_failure_with_the_line_not_a_crash():
    r = call("boom", [0])
    assert (r["ok"], r["code"]) == (False, "py_error")
    assert "ZeroDivisionError" in r["message"] and "f.py 8행" in r["message"], r["message"]
    assert call("add", [1, 2])["ok"], "한 호출의 오류가 다음 호출을 막지 않는다"


def test_system_exit_in_user_code_is_a_failure():
    r = call("bye", [1])
    assert (r["ok"], r["code"]) == (False, "py_error")


@pytest.mark.parametrize("func", ["text", "nan", "big", "flag"])
def test_non_number_results_are_bad_results(func):
    r = call(func, [1])
    assert (r["ok"], r["code"]) == (False, "py_bad_result"), r


def test_missing_function_and_non_callable_and_load_errors():
    assert call("nothing", [1])["code"] == "py_no_function"
    assert call("value", [1])["code"] == "py_no_function", "함수가 아닌 이름"
    assert call("f", [1], source="def f(:\n", fingerprint=2)["code"] == "py_load_error"
    assert call("f", [1], source="raise RuntimeError('x')\n", path="g.py", fingerprint=3)["code"] == "py_load_error"


def test_private_names_and_bad_requests_are_rejected_at_the_protocol():
    assert ask({"type": "call", "id": 1, "request_id": 1, "path": "f.py", "fingerprint": 1, "source": SOURCE, "func": "_private", "args": []})[0]["type"] == "protocol_error"
    for bad in ({"func": "add", "args": [float("nan")]}, {"func": "add", "args": ["1"]}, {"func": "add", "args": [True]}, {"func": "add", "args": [0] * 17},
                {"func": "add", "args": [], "fingerprint": -1}, {"func": "add", "args": [], "path": 3}):
        req = {"type": "call", "id": 1, "request_id": 1, "path": "f.py", "fingerprint": 1, "source": SOURCE, **bad}
        line = json.dumps(req)
        assert ask(line + "\n")[0]["type"] == "protocol_error", bad
    assert ask('{"type":"call","request_id":1,"args":[NaN]}\n')[0]["type"] == "protocol_error", "NaN 은 JSON 에 없는 값"
    assert ask({"type": "sym", "request_id": 2})[0]["type"] == "protocol_error", "다른 보조의 명령은 받지 않는다"


def test_module_runs_once_per_fingerprint_and_reloads_when_it_changes():
    counter = "import builtins\nbuiltins._uf_runs = getattr(builtins, '_uf_runs', 0) + 1\ndef f(x):\n    return builtins._uf_runs\n"
    import builtins
    builtins._uf_runs = 0
    try:
        assert call("f", [0], source=counter, fingerprint=5)["value"] == 1
        assert call("f", [0], source=counter, fingerprint=5)["value"] == 1, "같은 지문이면 다시 실행하지 않는다"
        assert call("f", [0], source=counter + "\n", fingerprint=6)["value"] == 2, "파일을 고쳐 지문이 바뀌면 다시 읽는다"
        assert call("f", [0], source=counter, fingerprint=6, path="other.py")["value"] == 3, "경로가 다르면 다른 모듈"
    finally:
        del builtins._uf_runs


def test_scopes_do_not_share_module_globals_but_one_scope_runs_once():
    counter = "n = 0\ndef bump(x):\n    global n\n    n += 1\n    return n\n"

    def bump(scope, no):
        request = {"type": "call", "id": no, "request_id": no, "path": "f.py", "fingerprint": 5, "source": counter, "func": "bump", "args": [0]}
        if scope is not None:
            request["scope"] = scope
        return ask(request)[0]["value"]

    assert [bump(1, 1), bump(2, 2), bump(1, 3), bump(2, 4)] == [1, 1, 2, 2], "문서(scope)마다 전역이 따로고 같은 문서 안에서는 한 번만 읽는다"
    assert [bump(None, 5), bump(None, 6)] == [1, 2], "scope 가 없으면 0 번 하나"
    bad = ask({"type": "call", "id": 7, "request_id": 7, "path": "f.py", "fingerprint": 5, "source": counter, "func": "bump", "args": [0], "scope": -1})[0]
    assert bad["type"] == "protocol_error"


def test_forget_drops_only_that_scopes_modules():
    counter = "n = 0\ndef bump(x):\n    global n\n    n += 1\n    return n\n"

    def bump(scope, no):
        return ask({"type": "call", "id": no, "request_id": no, "scope": scope, "path": "f.py", "fingerprint": 5, "source": counter, "func": "bump", "args": [0]})[0]["value"]

    assert [bump(1, 1), bump(2, 2), bump(2, 3)] == [1, 1, 2]
    [gone] = ask({"type": "forget", "id": 4, "request_id": 4, "scope": 1})
    assert (gone["type"], gone["id"], gone["request_id"]) == ("forgotten", 4, 4)
    assert [k for k in sc._modules] == [(2, "f.py")], "닫힌 문서(scope 1)의 모듈만 버린다"
    assert [bump(1, 5), bump(2, 6)] == [1, 3], "버려진 문서는 처음부터, 열려 있는 문서의 전역은 그대로"
    assert ask({"type": "forget", "id": 7, "request_id": 7, "scope": -1})[0]["type"] == "protocol_error"
    assert ask({"type": "forget", "id": 8, "request_id": 8, "scope": 99})[0]["type"] == "forgotten", "없는 scope 도 오류가 아니다"


def test_closed_documents_cannot_push_open_ones_out_of_the_cache():
    counter = "n = 0\ndef bump(x):\n    global n\n    n += 1\n    return n\n"

    def bump(scope, no):
        return ask({"type": "call", "id": no, "request_id": no, "scope": scope, "path": "f.py", "fingerprint": 5, "source": counter, "func": "bump", "args": [0]})[0]["value"]

    assert bump(1000, 1) == 1
    for scope in range(1, sc.MAX_MODULES + 1):   # 문서를 열고 닫기를 캐시 칸 수만큼 되풀이한다(닫을 때 호스트가 forget 을 보낸다)
        bump(scope, 2)
        ask({"type": "forget", "id": 3, "request_id": 3, "scope": scope})
    assert bump(1000, 4) == 2, "열려 있는 문서의 모듈은 밀려나지 않았다"


def test_module_cache_is_capped():
    for n in range(sc.MAX_MODULES + 5):
        assert call("add", [1, 1], path=f"m{n}.py", no=n)["ok"]
    assert len(sc._modules) == sc.MAX_MODULES and (0, "m0.py") not in sc._modules


# ---- 실제 프로세스: 사용자 코드가 프로토콜 통로를 건드려도 다음 줄이 멀쩡하다 ---------------------------------

NOISY = """
import os, sys, subprocess

def noisy(x):
    print("stdout 에 쓴다")
    sys.stdout.write("또 한 줄\\n")
    os.write(1, "fd 1 에 직접 쓴다\\n".encode())
    return x + 1

def reads_stdin(x):
    return len(sys.stdin.readline())

def child(x):
    subprocess.run([sys.executable, "-c", "print('자식 프로세스의 출력')"], check=True)
    return x
"""


def run_process(requests):
    p = subprocess.run([sys.executable, "-B", "-u", str(PY / "userfunc_sidecar.py")], input="".join(json.dumps(r) + "\n" for r in requests),
                       capture_output=True, text=True, encoding="utf-8", timeout=60, check=False)
    assert p.returncode == 0, p.stderr
    return [json.loads(line) for line in p.stdout.splitlines()], p.stderr


def test_process_user_prints_and_stdin_reads_cannot_break_the_channel():
    def req(no, func, x):
        return {"type": "call", "id": no, "request_id": no, "path": "n.py", "fingerprint": 1, "source": NOISY, "func": func, "args": [x]}
    replies, err = run_process([{"type": "init", "request_id": 1}, req(2, "noisy", 1), req(3, "reads_stdin", 0), req(4, "child", 5), req(5, "noisy", 2)])
    assert [r["request_id"] for r in replies] == [1, 2, 3, 4, 5], replies
    assert [r.get("value") for r in replies[1:]] == [2.0, 0.0, 5.0, 3.0], replies
    assert "stdout 에 쓴다" in err and "fd 1 에 직접 쓴다" in err, "출력은 표준 오류로 간다"


# ---- 부모(앱)가 죽으면 계산 중인 보조와 그 자식이 스스로 사라진다(유닉스, 고침2 항목 1) ------------------------

FORKS = """
import os, time

def fork_sleep(x):
    pid = os.fork()
    if pid == 0:
        time.sleep(120)
        os._exit(0)
    with open(PIDFILE, "w") as f:
        f.write(str(pid))
    time.sleep(120)
    return 1
"""

# 시험용 작은 부모: 보조를 자기 그룹(= Rust 의 process_group(0))으로 띄워 요청 하나를 보내고 잔다.
PARENT = """
import subprocess, sys, time
p = subprocess.Popen([sys.executable, "-B", "-u", sys.argv[1]], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, start_new_session=True)
p.stdin.write(sys.argv[2] + "\\n")
p.stdin.flush()
print(p.pid, flush=True)
time.sleep(120)
"""


def alive(pid):
    state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True, check=False).stdout.strip()
    return bool(state) and not state.startswith("Z")


def wait_until(condition, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.05)
    return condition()


@pytest.mark.skipif(sys.platform == "win32", reason="프로세스 그룹은 유닉스만")
def test_helper_and_its_children_die_when_the_parent_dies():
    with tempfile.TemporaryDirectory(dir=Path(__file__).parent) as scratch:   # 작업 트리 안에 만들고 끝나면 지운다
        run_parent_death(Path(scratch) / "child.pid")


def run_parent_death(pidfile):
    request = {"type": "call", "id": 1, "request_id": 1, "path": "k.py", "fingerprint": 1, "source": FORKS.replace("PIDFILE", repr(str(pidfile))), "func": "fork_sleep", "args": [0]}
    parent = subprocess.Popen([sys.executable, "-c", PARENT, str(PY / "userfunc_sidecar.py"), json.dumps(request)], stdout=subprocess.PIPE, text=True)
    pids = []
    try:
        helper = int(parent.stdout.readline())
        pids.append(helper)
        assert wait_until(pidfile.exists, 15), "함수가 자식을 갈라내지 못했다"
        child = int(pidfile.read_text())
        pids.append(child)
        assert alive(helper) and alive(child)
        parent.kill()   # 터미널 Ctrl+C 로 앱이 끝나는 것과 같다: 보조는 다른 그룹이라 신호를 못 받는다
        parent.wait()
        assert wait_until(lambda: not alive(helper) and not alive(child), 6), f"부모가 죽었는데 남음: {[p for p in pids if alive(p)]}"
    finally:
        for pid in pids:
            if alive(pid):
                os.kill(pid, signal.SIGKILL)
        parent.kill()
        parent.wait()
        parent.stdout.close()
