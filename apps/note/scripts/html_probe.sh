#!/bin/sh
# .html 그려 보기 격리를 실제 Tauri 창에서 확인한다(R0690): 리눅스(WebKitGTK)는 가짜 화면(Xvfb)에서, 윈도는 같은 예제를 cargo run --example html_probe --features html-probe 로.
# 사용(저장소 루트에서): PATH=$HOME/.cargo/bin:$HOME/.local/share/node24/bin:$PATH PAD_REPO=ErgoNote scripts/html_probe.sh <갈래 이름>
# 결과: 보고 파일(REQ=문서가 요청한 주소, PAGE=창이 받은 것, LEAK=없어야 할 닿음) 내용을 그대로 찍는다.
set -e
name=${1:-html}
here=$(cd "$(dirname "$0")/.." && pwd)
probe="$here/src-tauri/tools/probe"
tmp=$(mktemp -d)
netport=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
# 앱과 같은 CSP·같은 웹 사본으로 창을 만든다(생성물이라 커밋하지 않는다)
python3 - "$here" "$probe" <<'PY'
import json, sys, shutil, pathlib
here, probe = map(pathlib.Path, sys.argv[1:3])
c = json.loads((here / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
conf = {"$schema": "https://schema.tauri.app/config/2", "productName": "ErgoNoteHtmlProbe", "version": "0.0.0", "identifier": "app.odyssey.notes.htmlprobe",
        "build": {"frontendDist": "dist"},
        "app": {"withGlobalTauri": True, "windows": [{"label": "main", "url": "probe.html", "title": "probe", "width": 1000, "height": 700}],
                "security": c["app"]["security"]}, "bundle": {"active": False, "icon": ["../../icons/icon.png"]}}
(probe / "tauri.conf.json").write_text(json.dumps(conf, ensure_ascii=False, indent=2), encoding="utf-8")
dist = probe / "dist"
shutil.copytree(here / "web", dist, dirs_exist_ok=True)
for f in ("probe.html", "probe.js"):
    shutil.copy(probe / f, dist / f)
PY
node "$here/tests/js/htmlview_fixtures.mjs" "$tmp/vault" "$netport"
# CARGO_JOB=<빌드 도우미> 를 주면 `<도우미> <갈래 이름> build …` 로 부른다(빌드 폴더는 아래 target 과 같은 자리여야 한다)
target="${ERGO_TMP:-$HOME/ergo-tmp}/${PAD_REPO:-ErgoNote}/target-$name"
if [ -n "${CARGO_JOB:-}" ]; then set -- "$CARGO_JOB" "$name"; else set -- cargo; fi
(cd "$here/src-tauri" && CARGO_TARGET_DIR="$target" "$@" build --example html_probe --features tauri/custom-protocol,html-probe 2>&1 | tail -5) || true
exe="$target/debug/examples/html_probe"
xvfb="$HOME/.local/opt/win-run/root/usr/bin/Xvfb"
export PROBE_VAULT="$tmp/vault" PROBE_NETPORT="$netport" PROBE_REPORT="$tmp/report.txt"
# 가짜 화면 안에서 실행(없으면 기존 화면에서)
if [ -x "$xvfb" ] && [ -z "$DISPLAY" ]; then
  d=$(mktemp); "$xvfb" -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3>"$d" 2>/dev/null & xp=$!
  i=0; while [ ! -s "$d" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i+1)); done
  export DISPLAY=":$(cat "$d")"
fi
WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 timeout 90 "$exe" 2>"$tmp/stderr.txt" || echo "종료 코드 $?"
[ -n "$xp" ] && kill $xp 2>/dev/null || true
cat "$tmp/report.txt"
echo "--- stderr(마지막 20줄) ---"; tail -20 "$tmp/stderr.txt"
echo "임시 폴더: $tmp"
