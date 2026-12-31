#!/usr/bin/env bash
# 패드 합치기 전 시험을 묶음끼리 동시에 돌린다(리눅스). 하나라도 실패하면 1, 묶음마다 결과 한 줄과 로그 자리를 낸다.
#   test/pad-check.sh            node · cargo · 인쇄 · 화면 연기(넷으로 나눔) · 영역 · 카드 · LM 계산기 화면 셋(팩 원본과 LM_BRIDGE·LM_PACKS 가 있을 때). PARTS="node print" 처럼 골라 돌릴 수 있다.
# 컴파일이 많을 때(빌드 폴더가 비었을 때)는 화면 묶음을 먼저 따로 돌린다 — CPU 가 밀리면 시간 제한이 있는 시험이 떨어진다.
# CARGO_TARGET_DIR 은 worktree 마다 따로 준다 — 같은 폴더를 나눠 쓰면 다른 worktree 의 옛 산출물이 섞인다(2026-12-28).
# 환경변수: CARGO_TARGET_DIR · PAD_SYM_PYTHON(sympy 1.14.0 이 든 파이썬 — 없으면 symbolic.rs 5건이 실패) · CHROME_PATH ·
#   LM_BRIDGE(wb_bridge 실행 파일)·LM_PACKS(LMCALC·IKOLM .odpack 폴더) — 계산기 화면 시험 · PAD_PYTHON(기본 python3) · OUT(로그 폴더) ·
#   ERGO_PACKS(팩 원본 폴더의 전체 경로, 기본은 이 저장소 옆의 ErgoPacks/packs)
set -uo pipefail
cd "$(dirname "$0")/../apps/pad"
out="${OUT:-$(mktemp -d "${TMPDIR:-/tmp}/pad-check.XXXXXX")}"; mkdir -p "$out"
chrome="${CHROME_PATH:-$(ls -d "$HOME"/.cache/chrome-for-testing/chrome/linux-*/chrome-linux64/chrome 2>/dev/null | tail -1)}"
names=(); pids=()
parts=" ${PARTS:-node cargo print smoke1 smoke2 smoke3 smoke4 region_mount board_cards lm_thk lm_iko lm_shell} "
run() { local n=$1; shift; [[ $parts == *" $n "* ]] || return 0; names+=("$n"); { local t=$SECONDS rc=0; "$@" >"$out/$n.log" 2>&1 || rc=$?; echo "$rc $((SECONDS - t))" >"$out/$n.rc"; exit "$rc"; } & pids+=($!); }
screens="${ERGO_PACKS:-../../../ErgoPacks/packs}/screens"   # 팩 원본은 이 저장소에 없다. 없으면 계산기 화면 시험만 건너뛴다
mapfile -t js < <(find crates tests $([ -d "$screens" ] && echo "$screens") -name '*.test.js' -o -name '*.test.mjs' | sort)
run node node --test "${js[@]}"
run cargo nice cargo test --workspace --no-fail-fast
run print env EDGE_PATH="$chrome" SMOKE_NO_SANDBOX=1 node crates/pad-app/tests/print_smoke.mjs
for i in 1 2 3 4; do run "smoke$i" env EDGE_PATH="$chrome" SMOKE_NO_SANDBOX=1 "SMOKE_SHARD=$i/4" node crates/pad-app/tests/browser_smoke.mjs; done
run region_mount env EDGE_PATH="$chrome" SMOKE_NO_SANDBOX=1 node crates/pad-app/tests/region_mount_smoke.mjs
run board_cards env CHROME_PATH="$chrome" SMOKE_NO_SANDBOX=1 node crates/pad-app/tests/board_cards.mjs
if [ -d "$screens" ] && [ -n "${LM_BRIDGE:-}" ] && [ -n "${LM_PACKS:-}" ]; then
  for s in thk iko; do run "lm_$s" env CHROME_PATH="$chrome" node "$screens/lmguide/tests/screen.mjs" . "$s"; done
  run lm_shell env CHROME_PATH="$chrome" node "$screens/lmguide/tests/shell.mjs" .
fi
bad=0
for i in "${!pids[@]}"; do wait "${pids[$i]}" || bad=1; done
for n in "${names[@]}"; do
  read -r rc sec <"$out/$n.rc"
  case $n in
    node) sum=$(grep -E '^(ℹ|#) (pass|fail|skipped) ' "$out/$n.log" | tr '\n' ' ') ;;
    cargo) sum=$(awk '/^test result:/{p+=$4;f+=$6;g+=$8} END{printf "통과 %d 실패 %d 제외 %d",p,f,g}' "$out/$n.log") ;;
    *) sum=$(tail -n 1 "$out/$n.log") ;;
  esac
  echo "$([ "$rc" = 0 ] && echo 통과 || echo 실패) $n ${sec}초 · $sum"
done
echo "로그 $out"
exit "$bad"
