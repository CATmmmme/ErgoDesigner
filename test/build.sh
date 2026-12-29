#!/usr/bin/env bash
# 빌드(무거우니 세션 묶음 밖 단위로). 빌드 폴더는 /tmp 가 아닌 $ERGO_TMP(없으면 ~/ergo-tmp) 아래.
#   test/build.sh [프로파일: release|fast]            리눅스
#   test/build.sh [프로파일] windows                  x86_64-pc-windows-gnu 교차 빌드(~/.local/opt/win-cross)
# 노트·패드·허브 플러그인 crate 는 이 저장소 apps/ 안에 있다(R0738 — 옛 ErgoNote·ErgoPad·ErgoHub 저장소를 합침, 경로는 shell/Cargo.toml). 공용 crate 는 저장소 루트의 orca-ui 다.
# JOB_SUFFIX=<이름> 을 주면 단위 이름이 orca-job-ed-shell-<이름> 이 된다(다른 창이 같은 단위 이름으로 빌드 중일 때).
# 요청함 에이전트는 명령 실행(Bash)을 못 쓰므로(결함 찾기 1회차 A, 리더 실측) `ergo-pad-cli` 실행 파일을 설치 폴더에 싣지 않는다 — 여기서도 만들지 않는다.
set -euo pipefail
cd "$(dirname "$0")/.."
prof="${1:-release}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-shell}"
# 빌드 폴더 하나는 작업 폴더(worktree) 하나만 쓴다 — 같이 쓰면 카고가 다른 작업 폴더의 산출물(화면 파일 자리까지)을 최신으로 알고 섞는다(2026-12-28·29 두 번).
own="$CARGO_TARGET_DIR/.ergo-worktree"
if [ -f "$own" ] && [ "$(cat "$own")" != "$PWD" ]; then echo "빌드 폴더 $CARGO_TARGET_DIR 는 $(cat "$own") 의 것이다 — CARGO_TARGET_DIR 를 따로 주거나 그 폴더를 지운다" >&2; exit 1; fi
if [ ! -f "$own" ] && [ -d "$CARGO_TARGET_DIR/release" ]; then echo "빌드 폴더 $CARGO_TARGET_DIR 를 누가 썼는지 모른다 — 지우고 다시 한다" >&2; exit 1; fi
mkdir -p "$CARGO_TARGET_DIR"; printf '%s' "$PWD" > "$own"
flags="--profile $prof -p ergo-designer"
if [ "$prof" = release ]; then flags="--release -p ergo-designer"; fi
if [ "${2:-}" = windows ]; then
  # 배포본에 빌드한 PC 의 홈 경로(계정 이름)가 남지 않게 한다 — installer/build_suite.py 가 남은 경로를 보면 멈춘다.
  cmd="source \"\$HOME/.local/opt/win-cross/env.sh\" && export RUSTFLAGS=\"\${RUSTFLAGS:-} --remap-path-prefix=\$HOME=/build\" && cargo build $flags --target x86_64-pc-windows-gnu"
else
  cmd="cargo build $flags"
fi
systemd-run --user --unit=orca-job-ed-shell${JOB_SUFFIX:+-$JOB_SUFFIX} --collect -p OOMScoreAdjust=500 -p MemoryMax=12G --wait --pipe \
  --setenv=PATH="$PATH" --setenv=CARGO_TARGET_DIR="$CARGO_TARGET_DIR" --setenv=HOME="$HOME" \
  --working-directory="$PWD" bash -c "$cmd"
