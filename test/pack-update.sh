#!/usr/bin/env bash
# 윈도 업데이트 zip 만들기(R0714 3차): `ErgoDesigner-<판>.zip`(ergo-designer.exe + WebView2Loader.dll + LICENSE + THIRD_PARTY_NOTICES.txt + sympy-runtime/ + update.json) — 자기 업데이트가 읽는 꼴(test/pack_update.py).
#   test/pack-update.sh <출력 폴더> [판: shell/Cargo.toml 의 version]
# 먼저 `test/build.sh release windows`(또는 같은 명령)로 exe 를 만들고 `test/pack-win.sh` 로 런타임($ERGO_TMP/ErgoDesigner/pack/sympy-runtime)을 한 번 만들어 둔다.
# 에이전트 도구(ergo-pad-cli)는 싣지 않는다(옛 요청함 S3 결함 찾기 1회차 A — R0739 로 요청함은 걷음).
# 모델 자산: MODEL(기본 $ERGO_TMP/ErgoDesigner/models/blink-v1)이 있으면 같은 출력 폴더에 ergo-model-blink-v1.zip 도 만든다(업데이트 zip 에는 안 싣는다).
# 환경변수: CARGO_TARGET_DIR(기본 $ERGO_TMP/ErgoDesigner/target-shell), RUNTIME(기본 위 런타임 폴더 — 없으면 멈춘다: 업데이트는 폴더를 통째로 바꿔 런타임 없는 zip 이 설치본의 sympy-runtime/ 을 지운다),
# NO_RUNTIME=1(런타임 없이 만든다 — 업데이트 흐름만 보는 빠른 시험용).
set -euo pipefail
cd "$(dirname "$0")/.."
python3 -I scripts/gen_third_party.py --check   # 의존이 바뀌었는데 THIRD_PARTY_NOTICES.txt 를 안 다시 만들었으면 여기서 멈춘다
OUT="${1:?출력 폴더}"
TGT="${CARGO_TARGET_DIR:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-shell}/x86_64-pc-windows-gnu/release"
EXE="$TGT/ergo-designer.exe"
[ -f "$EXE" ] || { echo "exe 가 없다: $EXE" >&2; exit 1; }
DLL="$(python3 -I -c 'import sys,glob; print(next(iter(sorted(p for p in glob.glob(sys.argv[1] + "/build/**/WebView2Loader.dll", recursive=True) if "/x64/" in p)), ""))' "$TGT")"
[ -n "$DLL" ] || { echo "WebView2Loader.dll 을 못 찾았다($TGT/build)" >&2; exit 1; }
RT="${RUNTIME:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/pack/sympy-runtime}"
args=(--exe "$EXE" --dll "$DLL" --out "$OUT")
if [ "${NO_RUNTIME:-}" = 1 ]; then args+=(--no-runtime)
elif [ -f "$RT/runtime.json" ]; then args+=(--runtime "$RT")
else echo "런타임이 없다: $RT (test/pack-win.sh 로 먼저 만들거나, 런타임 없는 시험용이면 NO_RUNTIME=1)" >&2; exit 1; fi
[ -n "${2:-}" ] && args+=(--version "$2")
python3 -I test/pack_update.py "${args[@]}"
# 뜻으로 찾기 모델(R0740): 업데이트 zip 에는 싣지 않고, 릴리스에 따로 올릴 자산 zip(ergo-model-blink-v1.zip)을 같은 출력 폴더에 만든다 — 업데이트만 받은 설치가
# 자기 업데이트 때 **업데이트 zip 과 같은 폴더**에서 이 파일을 읽어 models\blink-v1 을 채운다(embed::ensure_model_from). 릴리스 때 리더가 업데이트 zip 옆에 이 파일을 둔다.
# 앱은 zip 바이트가 아니라 풀어 낸 세 파일의 크기·sha256(shell/embed-model.json 의 files)만 맞춰 본다.
MODEL="${MODEL:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/models/blink-v1}"
if [ -d "$MODEL" ]; then python3 -I scripts/embed_model.py asset "$MODEL" "$OUT"
else echo "모델 폴더가 없다($MODEL) — 모델 자산 zip 은 만들지 않았다" >&2; fi
