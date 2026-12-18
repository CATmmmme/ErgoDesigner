"""화면 시험용 정적 서버 — `web/` 을 빈 포트로 내준다(동기화 서버를 걷으며 옛 `server_backend.py` 의 앱 서빙 몫만 남김).

응답 머리는 옛 서버와 같게 둔다(CSP·nosniff·no-store) — 화면 시험이 같은 보안 정책 아래서 돈다.
시험은 `make_backend(tmp)` 로 받아 `.port` 를 쓰고 `.close()` 로 끝낸다.
"""
from __future__ import annotations

import mimetypes
import threading
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

WEB_DIR = Path(__file__).resolve().parent.parent / "web"

CSP = ("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob: data:; "
       "font-src 'self'; connect-src 'self'; media-src 'self' blob:; object-src 'none'; frame-src 'none'; base-uri 'none'; "
       "form-action 'none'; frame-ancestors 'none'")


def _handler(root: Path):
    class H(BaseHTTPRequestHandler):
        def log_message(self, *a):  # 시험 출력에 요청 줄을 찍지 않는다
            pass

        def do_GET(self):  # noqa: N802
            rel = urllib.parse.unquote(urllib.parse.urlsplit(self.path).path).lstrip("/") or "index.html"
            full = (root / rel).resolve()
            if root not in full.parents and full != root:
                return self._send(404, b"", "text/plain")
            if full.is_dir():
                full = full / "index.html"
            if not full.is_file():
                return self._send(404, b"", "text/plain")
            ctype = mimetypes.guess_type(full.name)[0] or "application/octet-stream"
            if full.suffix in (".js", ".mjs"):
                ctype = "text/javascript"
            if full.suffix == ".wasm":
                ctype = "application/wasm"
            if ctype.startswith("text/") or ctype == "application/json":
                ctype += "; charset=utf-8"
            self._send(200, full.read_bytes(), ctype)

        do_HEAD = do_GET  # noqa: N815

        def _send(self, code: int, body: bytes, ctype: str):
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            if ctype.startswith("text/html"):
                self.send_header("Content-Security-Policy", CSP)
            self.end_headers()
            if self.command != "HEAD":
                self.wfile.write(body)

    return H


class StaticBackend:
    def __init__(self, tmp: Path | None = None, web_dir: Path = WEB_DIR):
        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), _handler(Path(web_dir).resolve()))
        self.httpd.daemon_threads = True
        self.httpd.handle_error = lambda *a: None
        self.port = self.httpd.server_address[1]
        self.url = f"http://127.0.0.1:{self.port}"
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def close(self) -> None:
        if self.httpd is not None:
            self.httpd.shutdown()
            self.httpd.server_close()
            self.httpd = None


def make_backend(tmp: Path | None = None, **kw):
    return StaticBackend(tmp)
