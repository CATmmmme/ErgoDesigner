"""개발용 엔진 폴더 만들기(R0625·R0626, WASM 팩 실행기 값·속도 견주기용): 셀렉터 폴더(비공개 저장소 ErgoPacks 의 `packs/`)를 소스째 보조(sidecar.py)로 돌리는 `PAD_ENGINE_DIR` 모양의 폴더.

    python3 scripts/sel_dev_engine.py --selector ../../../ErgoPacks/packs --out <새 폴더>

설치본의 엔진 묶음(scripts/bundle_selector.py)과 다르다 — 윈도 런타임을 복사하지 않고, 셀렉터 폴더의 파일을 **링크**로 가리킨다(복사·수정 없음, 읽기만).
- `runtime/sidecar.py` → 셀렉터 `webapp/py/sidecar.py` 링크(소스 실행: 이 파일의 진짜 위치 위의 `mdesign/` 를 쓴다)
- `data/tools` → 셀렉터 `webapp/tools` 링크(도구 명세 tool.json)
- `manifest.json` 은 보조의 init 응답(도구 목록)으로 만든다. `files` 는 비워 둔다(묶음 파일 대조 없음).
파이썬은 `PAD_ENGINE_PYTHON=<셀렉터>/.venv/bin/python` 으로 준다(묶음의 `runtime/python.exe` 대신). 설치본 경로(서명·팩 폴더)는 거치지 않으므로 출시 검증이 아니라 값·속도 견주기용이다.
출력 폴더가 이미 있으면 거절한다(덮어쓰기 없음). 표준 라이브러리만 쓴다.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--selector", required=True, type=Path, help="셀렉터 폴더(읽기만)")
    ap.add_argument("--out", required=True, type=Path, help="새 폴더(있으면 거절)")
    ap.add_argument("--python", type=Path, help="보조를 돌릴 파이썬(기본: <셀렉터>/.venv/bin/python)")
    args = ap.parse_args()
    root = args.selector.expanduser().resolve()
    out = args.out.expanduser().resolve()
    py = (args.python or root / ".venv" / "bin" / "python").expanduser()
    sidecar = root / "webapp" / "py" / "sidecar.py"
    tools = root / "webapp" / "tools"
    for need in (sidecar, tools, py):
        if not need.exists():
            print(f"없음: {need}", file=sys.stderr)
            return 2
    if out.exists():
        print(f"이미 있음(덮어쓰지 않는다): {out}", file=sys.stderr)
        return 2
    commit = subprocess.run(["git", "-C", str(root), "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    reply = subprocess.run([str(py), str(sidecar)], input=json.dumps({"type": "init", "request_id": 1}) + "\n", capture_output=True, text=True, encoding="utf-8", check=True)
    ready = json.loads(reply.stdout.splitlines()[0])
    if ready.get("type") != "ready":
        print(f"init 응답이 이상함: {ready}", file=sys.stderr)
        return 1
    (out / "runtime").mkdir(parents=True)
    (out / "data").mkdir()
    (out / "runtime" / "sidecar.py").symlink_to(sidecar)
    (out / "data" / "tools").symlink_to(tools)
    pdf = b"{}\n"
    (out / "data" / "pdf_manifest.json").write_bytes(pdf)
    manifest = {
        "manifest_version": 1,
        "selector": {"commit": commit, "tag": None, "describe": "dev-source"},
        "tools": ready["tools"],
        "catalogs": ready["catalogs"],
        "files": [],
        "pdf_manifest": {"path": "data/pdf_manifest.json", "sha256": hashlib.sha256(pdf).hexdigest()},
    }
    (out / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"만듦: {out} (도구 {len(ready['tools'])}개, 셀렉터 {commit[:8]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
