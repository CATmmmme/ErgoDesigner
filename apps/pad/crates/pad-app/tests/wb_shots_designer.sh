#!/usr/bin/env bash
# R0716 ②-D 장면 16: ErgoDesigner 패드 탭에서 작업대(LM가이드)가 열린 모습을 어둡게·밝게 찍는다(Xvfb, 창 관리자 없음).
#   WB_SHOTS=<폴더> [WB_HOME=<새 자료 폴더>] [WB_PACKS=<.odpack 폴더>] [DESIGNER_EXE=<ergo-designer>] crates/pad-app/tests/wb_shots_designer.sh
# 빌드: CARGO_TARGET_DIR=$ERGO_TMP/ErgoDesigner/target-wb16 test/build.sh release
# 자료 격리: HOME·XDG_* 와 패드·허브 자료 폴더를 $ERGO_TMP/ErgoPad/wb-shots-home/designer-<테마>/ 아래로 돌린다 — 진짜 패드·디자이너 자료는 열지 않는다. 팩은 시험 키 서명 팩이고 문서는 비어 있다.
# 눌러 몰기·찍기는 같은 폴더 wb_shots_designer.py(XTEST·GDK). 리눅스 Xvfb 에는 창 관리자가 없어 최대화·복원은 일어나지 않는다 — 그 장면은 윈도(test/run-win-max.ps1)에서 본다.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${WB_SHOTS:?WB_SHOTS=<폴더>}"
EXE="${DESIGNER_EXE:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-wb16/release/ergo-designer}"
PACKS="${WB_PACKS:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoPad/packs-r0716-fix/new}"
BRIDGE="${WB_BRIDGE:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoPad/target-wbexp/release/examples/wb_bridge}"
XVFB="${XVFB:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/xvfb-dl/x/usr/bin/Xvfb}"
DISP="${XDISPLAY:-:81}"
ROOT="${WB_HOME:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoPad/wb-shots-home}" # 이전 실행이 저장 안 한 문서를 남기면 복구 창이 떠 클릭이 어긋난다 — 새 폴더를 WB_HOME 으로 준다
mkdir -p "$OUT/logs"
"$XVFB" "$DISP" -screen 0 1280x800x24 -nolisten tcp -xkbdir /usr/share/X11/xkb >"$OUT/logs/designer-xvfb.log" 2>&1 &
XPID=$!
trap 'kill $XPID ${APID:-} 2>/dev/null || true' EXIT
sleep 2
for theme in dark light; do
  H="$ROOT/designer-$theme"; mkdir -p "$H"/{home,data,config/ergo,cache,pad,hub,profile}
  : > "$H/pad-install.log"
  for f in BOOK PARTS; do # 팩은 다리가 패드 자료 폴더에 설치한다(앱이 읽는 자리와 같다)
    printf '{"id":1,"cmd":"pack_probe","args":{"path":"%s"}}\n' "$(ls "$PACKS/$f"-*.odpack)" | timeout 120 "$BRIDGE" --data "$H/pad" >>"$H/pad-install.log" 2>&1
  done
  printf 'pad.theme=%s\nlauncher.theme=%s\n' "$theme" "$theme" > "$H/config/ergo/app-colors.txt"
  export DISPLAY="$DISP" WEBKIT_DISABLE_DMABUF_RENDERER=1 NO_AT_BRIDGE=1 HOME="$H/home" XDG_DATA_HOME="$H/data" XDG_CONFIG_HOME="$H/config" XDG_CACHE_HOME="$H/cache"
  dbus-run-session -- "$EXE" --first pad --pad-data "$H/pad" --hub-data "$H/hub" --profile "$H/profile" --theme "$theme" >"$OUT/logs/designer-$theme.log" 2>&1 &
  APID=$!
  sleep 12
  D="python3 $HERE/wb_shots_designer.py"
  $D click 30 113; sleep 2          # 새 문서
  $D click 30 368; sleep 2          # + 메뉴
  $D click 125 69; sleep 3          # 부품 넣기…
  $D shot "$OUT/16-designer-parts-kinds-$theme.png"
  $D click 129 162; sleep 2         # 부품 종류 '직선 안내'
  $D click 300 197; sleep 6         # LM가이드 선정기 → 작업대
  $D shot "$OUT/16-designer-workbench-$theme-1200.png"
  $D click 1131 19; sleep 3         # 최대화 단추(창 관리자 없음 — 변화 없음이 정상)
  $D shot "$OUT/16-designer-workbench-$theme-after-max-click.png"
  kill $APID 2>/dev/null || true; wait $APID 2>/dev/null || true; APID=""
  sleep 2
done
echo "끝 — $OUT/16-designer-*.png"
