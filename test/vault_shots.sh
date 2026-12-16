#!/usr/bin/env bash
# 한 볼트 화면 캡처(R0739) — run-linux.sh 의 `vault` 변형을 Xvfb -fbdir 로 돌리며, 껍데기가 `ready-<이름>` 을 쓸 때마다 화면을 PNG 로 남기고 `ack-<이름>` 으로 답한다.
#   test/vault_shots.sh <결과 폴더> [dark|light]   (환경: CARGO_TARGET_DIR·XDISPLAY 는 run-linux.sh 와 같다)
# xwd·ImageMagick 없이 test/xwd_png.py(표준 라이브러리)로 바꾼다.
set -euo pipefail
OUT="$(mkdir -p "${1:?결과 폴더}" && cd "$1" && pwd)"
THEME="${2:-dark}"
HERE="$(cd "$(dirname "$0")" && pwd)"
SHOTS="$OUT/shots-$THEME"; FB="$OUT/fb-$THEME"
mkdir -p "$SHOTS/promote" "$FB"
(
  export THEME VARIANTS=vault ERGO_BENCH_VAULT_SHOTS="$SHOTS" XVFB_FBDIR="$FB" SHARE_PROBE="${SHARE_PROBE:-/bin/true}"
  dbus-run-session -- "$HERE/run-linux.sh" 1 "$OUT/run-$THEME" release >"$OUT/run-$THEME.log" 2>&1
) &
RUN=$!
end=$((SECONDS + 560))
while kill -0 "$RUN" 2>/dev/null && [ $SECONDS -lt $end ]; do
  for r in "$SHOTS"/ready-* "$SHOTS"/promote/ready-*; do
    [ -e "$r" ] || continue
    d="$(dirname "$r")"; n="$(basename "$r")"; n="${n#ready-}"
    [ -e "$d/ack-$n" ] && continue
    sleep 0.4
    cp "$FB/Xvfb_screen0" "$OUT/$THEME-$n.xwd"
    python3 -I "$HERE/xwd_png.py" "$OUT/$THEME-$n.xwd" "$OUT/$THEME-$n.png"
    : >"$d/ack-$n"
  done
  sleep 0.2
done
wait "$RUN" || true
echo "캡처: $OUT/$THEME-*.png"
