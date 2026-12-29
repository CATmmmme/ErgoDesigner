"""LM 계산기 화면 시험의 가짜 팩(R0762): 선정기 저장소의 파이썬 계산 창구(calculate·choices)를 http 로 감싼다. 시험 전용.
사용: <선정기 .venv 파이썬> lm_engine.py <선정기 루트>  → 첫 줄에 포트를 적는다. POST /calc {input} → result."""
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, sys.argv[1])
from mdesign.calc.lmguide.scenario import Posture, gravity_vector_N  # noqa: E402
from mdesign.calc.lmguide.selection import calculate, choices  # noqa: E402


class H(BaseHTTPRequestHandler):
    def do_POST(self):
        case = json.loads(self.rfile.read(int(self.headers.get("content-length", "0"))))["input"]
        if "gravity" in case:  # 화면의 중력 화살표를 엔진 부호와 맞대는 시험 전용
            out = gravity_vector_N(Posture(**case["gravity"]), 1.0)
        else:
            out = choices() if case == {"choices": True} else calculate(case)
        data = json.dumps(out, ensure_ascii=False, allow_nan=False).encode("utf-8")
        self.send_response(200)
        self.send_header("content-type", "application/json; charset=utf-8")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *a):
        pass


server = ThreadingHTTPServer(("127.0.0.1", 0), H)
print(server.server_address[1], flush=True)
server.serve_forever()
