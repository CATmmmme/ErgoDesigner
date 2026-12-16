#!/usr/bin/env bash
# 마지막 상태 기억 시험(리눅스, Xvfb) — 껐다 켜서 창 자리·크기·열어 둔 탭·마지막 탭이 돌아오는지(src/state_probe.rs). 자리는 실행마다 임시 --profile 폴더라 진짜 폴더를 안 건드린다.
#   test/run-state.sh <결과 폴더> [빌드 폴더 이름: fast]
# 순서: set(탭 셋 열기·창 옮김·끝) → check(다시 켜서 되살아난 모습) → 파일 깨뜨리기 → check(기본값으로 시작) → 화면 밖 자리를 적어 두고 check(안쪽으로 되돌림).
# 리눅스 Xvfb 에는 창 관리자가 없어 최대화(set-max)는 윈도 가상 머신(test/run-win-state.ps1)에서만 본다.
set -euo pipefail
OUT="${1:?결과 폴더}"
T="${CARGO_TARGET_DIR:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-shell}/${2:-fast}"
XVFB="${XVFB:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/xvfb-dl/x/usr/bin/Xvfb}"
BASE="${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/xdg-test/$(basename "$OUT")-$(date +%H%M%S)"
mkdir -p "$OUT" "$BASE/data" "$BASE/config" "$BASE/cache" "$BASE/prof" "$BASE/hub"
DISP="${XDISPLAY:-:78}"
"$XVFB" "$DISP" -screen 0 1280x800x24 -nolisten tcp -xkbdir /usr/share/X11/xkb >"$OUT/xvfb.log" 2>&1 &
XPID=$!
trap 'kill $XPID 2>/dev/null || true' EXIT
sleep 2
export DISPLAY="$DISP" WEBKIT_DISABLE_DMABUF_RENDERER=1 NO_AT_BRIDGE=1 XDG_DATA_HOME="$BASE/data" XDG_CONFIG_HOME="$BASE/config" XDG_CACHE_HOME="$BASE/cache"
unset ERGODESIGNER_STATE_DIR
run() { # 단계 이름 · 결과 파일
  timeout 120 "$T/ergo-designer" --profile "$BASE/prof" --hub-data "$BASE/hub" --scope-from "" --state-probe "$1" "$OUT/$2.json" >"$OUT/$2.log" 2>&1 || echo "실패 $2 (종료 코드 $?)" >&2
}
run set 1-set
cp "$BASE/prof/shell-state.json" "$OUT/state-after-set.json"
run check 2-check
printf '{ broken' >"$BASE/prof/shell-state.json"
run check 3-check-broken
# 모니터 밖 자리(오른쪽 위 먼 곳)를 적어 두고 켠다
printf '{"window":{"x":9000,"y":-4000,"w":3000,"h":2000,"maximized":false},"tabs":{"open":["pad","nonexistent","search"],"active":"search"}}' >"$BASE/prof/shell-state.json"
run check 4-check-offscreen
# 종료·업데이트의 저장 밀어 넣기가 허브 종료 훅·패드 편집 확정까지 가는지(지적 11)
run quit 5-quit
# 창 닫기 길의 디스크 쓰기가 주 스레드를 안 막는지(결함 찾기 2회차 지적 4 — 임시 파일 자리의 FIFO 로 느린 디스크를 흉내, 리눅스만)
run closeflush 8-closeflush
# 탭 만드는 사이 창 크기가 바뀌면 옛 크기로 남는지(윈도 전용 추정 — 리눅스는 stale:false) · 패드 탭이 허브 탭의 사건(status)을 흉내 낼 수 있는지
run race 6-race
run emit 7-emit
echo "결과: $OUT (임시 자료 $BASE)"
