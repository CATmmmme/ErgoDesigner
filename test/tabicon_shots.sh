#!/usr/bin/env bash
# 막대 탭 아이콘 화면 캡처(R0737) — Xvfb `-fbdir` 로 껍데기를 띄워 어둡게·밝게(+ 앱 대표색을 바꾼 것) 막대를 PNG 로 남기고, 아이콘·바탕 대비를 잰다.
#   test/tabicon_shots.sh <결과 폴더> [실행 파일]
# 색 파일은 시험 폴더(XDG_CONFIG_HOME)에만 쓴다 — 진짜 ~/.config/ergo 를 안 건드린다. xwd·ImageMagick 없이 test/xwd_png.py(표준 라이브러리)로 바꾼다.
set -euo pipefail
OUT="${1:?결과 폴더}"
BIN="${2:-${CARGO_TARGET_DIR:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-shell}/release/ergo-designer}"
XVFB="${XVFB:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/xvfb-dl/x/usr/bin/Xvfb}"
DISP="${XDISPLAY:-:77}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$OUT"
ROOT="$(mktemp -d "${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/tabicon-run-XXXXXX")"
shoot() { # <이름> <색 파일 내용> [--first 탭]
  local name="$1" colors="$2"; shift 2
  local base="$ROOT/$name" fb="$ROOT/$name-fb"
  mkdir -p "$base/data" "$base/config/ergo" "$base/cache" "$base/state" "$base/hub" "$fb"
  printf '%b' "$colors" >"$base/config/ergo/app-colors.txt"
  "$XVFB" "$DISP" -screen 0 1280x800x24 -nolisten tcp -fbdir "$fb" -xkbdir /usr/share/X11/xkb >"$OUT/xvfb-$name.log" 2>&1 &
  local xp=$!
  sleep 2
  (
    export DISPLAY="$DISP" WEBKIT_DISABLE_DMABUF_RENDERER=1 NO_AT_BRIDGE=1
    export XDG_CONFIG_HOME="$base/config" XDG_DATA_HOME="$base/data" XDG_CACHE_HOME="$base/cache" XDG_STATE_HOME="$base/state"
    timeout 14 "$BIN" --hub-data "$base/hub" "$@" >"$OUT/app-$name.log" 2>&1 || true
  ) &
  local ap=$!
  sleep 9
  cp "$fb/Xvfb_screen0" "$OUT/$name.xwd"
  wait "$ap" 2>/dev/null || true
  kill "$xp" 2>/dev/null || true
  wait "$xp" 2>/dev/null || true
  python3 -I "$HERE/xwd_png.py" "$OUT/$name.xwd" "$OUT/$name-full.png"
  python3 -I "$HERE/xwd_png.py" "$OUT/$name.xwd" "$OUT/$name-bar.png" --crop 0 0 640 40 --scale 3
}
shoot dark  '# ergo app colors v1\nlauncher.theme=dark\nnote.theme=dark\npad.theme=dark\nhub.theme=dark\n' --first note
shoot light '# ergo app colors v1\nlauncher.theme=light\nnote.theme=light\npad.theme=light\nhub.theme=light\n' --first note
# 앱 대표색을 바꾼 모습 — 노트 초록·패드 청록·허브 분홍(색 파일의 앱 줄), 껍데기 줄은 금색(아이콘은 안 따라간다)
shoot dark-custom  '# ergo app colors v1\nlauncher.theme=dark\nnote.theme=dark\npad.theme=dark\nhub.theme=dark\nnote=#22c55e\npad=#1fbfa6\nhub=#ff5c8a\nlauncher=#e0b020\n' --first note
shoot light-custom '# ergo app colors v1\nlauncher.theme=light\nnote.theme=light\npad.theme=light\nhub.theme=light\nnote=#22c55e\npad=#1fbfa6\nhub=#ff5c8a\nlauncher=#e0b020\n' --first note
echo "캡처: $OUT"
