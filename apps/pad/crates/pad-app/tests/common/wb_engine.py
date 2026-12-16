"""작업대·책 창 화면 시험용 엔진 서버(R0716 ②-C): 선정기 저장소의 실제 파이썬 엔진(webapp/py bridge)을 http 로 감싼다.
사용: <선정기 .venv 파이썬> wb_engine.py <선정기 루트> <포트>   (루트에서 PYTHONPATH=<루트> 로 돌린다)
  GET  /tools                 → 도구 목록(tool.json 의 id·title·maker·status·inputs·workbench — 패드 selector_tools 와 같은 이름)
  POST /calc  {tool,input}    → 엔진 calc 응답 그대로(책 창의 selector_preview, 작업대 계산)
  POST /candidates {tool,input} → 엔진 '<도구>:candidates' 응답 그대로(작업대 후보 진입점)
읽기만 한다 — 문서·사용자 자료·사내 자료는 열지 않는다."""
import json, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

root = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(root / "webapp" / "py"))
import bridge  # noqa: E402

KEEP = ("id", "title", "maker", "status", "inputs", "workbench", "group")


def listing():
    out = []
    for p in sorted((root / "webapp" / "tools").glob("*/tool.json")):
        d = json.loads(p.read_text(encoding="utf-8"))
        if d.get("web_id", d.get("id")) not in bridge.TOOLS:
            continue
        out.append({k: d[k] for k in KEEP if k in d})
    return out


class H(BaseHTTPRequestHandler):
    def _send(self, body):
        data = body.encode("utf-8")
        self.send_response(200)
        self.send_header("content-type", "application/json; charset=utf-8")
        self.send_header("access-control-allow-origin", "*")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self._send(json.dumps(listing(), ensure_ascii=False))

    def do_POST(self):
        n = int(self.headers.get("content-length", "0"))
        req = json.loads(self.rfile.read(n))
        tool = req["tool"] + (":candidates" if self.path == "/candidates" else "")
        self._send(bridge.run_json(tool, json.dumps(req.get("input") or {})))

    def log_message(self, *a):
        pass


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[2])), H).serve_forever()
