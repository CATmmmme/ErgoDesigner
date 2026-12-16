#!/usr/bin/env bash
# 리눅스에서 안드로이드 APK(ErgoDesigner 폰 시험판, R0748) 빌드 — 허브 scripts/build_android.sh(걷음 R0748, cc4a4294 에서 읽는다)를 본뜬 것.
# 사용: scripts/build_phone.sh [x86_64|aarch64] [debug|release]  (기본 x86_64 = 에뮬레이터용, aarch64 = 폰·탭용)  → 마지막 줄에 APK 경로
# 뜻 찾기 모델은 APK 자산(assets/blink-v1/)으로 싣는다 — 모델 zip(릴리스 자산 ergo-model-blink-v1.zip)에서 풀어 gen/android/app/src/main/assets 에 둔다(git 에 안 올림). 경로는 ERGO_MODEL_ZIP.
# 큰 빌드(cargo·gradle)라 세션 묶음 밖 단위에서 돈다(메모리 상한 12G, 환경변수 BUILD_PHONE_MEM 으로 바꿈). Tauri CLI(js)는 TAURI_CLI_JS(기본: apps/note 의 node_modules, 2.12.4).
set -euo pipefail
cd "$(dirname "$0")/../shell"
ARCH="${1:-x86_64}"; MODE="${2:-debug}"
case "$ARCH" in x86_64|aarch64) ;; *) echo "인자는 x86_64 또는 aarch64" >&2; exit 2 ;; esac
case "$MODE" in debug|release) ;; *) echo "둘째 인자는 debug 또는 release" >&2; exit 2 ;; esac
[ "$MODE" = debug ] && echo "경고: debug 빌드 — 에뮬레이터 시험용이다. 실기기에 나눠 주는 판은 release 로(큰 파일·느림·디버그 서명)." >&2
source "$HOME/.local/opt/android/env.sh"
NODE_REAL="${NODE_REAL:-$HOME/.local/share/node24/bin/node}"
CLI="${TAURI_CLI_JS:-$PWD/../apps/note/node_modules/@tauri-apps/cli/tauri.js}"
OUT="${ED_TMP:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$OUT/target-phone1}"
MODEL_ZIP="${ERGO_MODEL_ZIP:-$OUT/r0740-asset/ergo-model-blink-v1.zip}"
ASSETS="$PWD/gen/android/app/src/main/assets/blink-v1"
mkdir -p "$ASSETS" web-phone  # web-phone 은 build.rs 가 web/ 에서 채운다 — Tauri CLI 가 빌드 전에 폴더 있는지만 본다
python3 -I - "$MODEL_ZIP" "$ASSETS" <<'PY'
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
for n in ("config.json", "model.safetensors", "tokenizer.json"):
    open(f"{sys.argv[2]}/{n}", "wb").write(z.read(n))
PY
SHIM="$OUT/android-bin-r0748p"
mkdir -p "$SHIM"
cat > "$SHIM/node" <<EOS
#!/bin/sh
if [ "\$1" = tauri ]; then shift; exec "$NODE_REAL" "$CLI" "\$@"; fi
exec "$NODE_REAL" "\$@"
EOS
chmod +x "$SHIM/node"
# 앞 APK 는 옆으로 옮겨 둔다(덮어쓰기 — 빌드 산출물) — gradle 이 있던 APK 를 고쳐 쓰면 다른 갈래의 옛 .so 자리가 죽은 채 남아 파일이 두 배가 된다(걷은 허브 build_android.sh(cc4a4294)와 같은 까닭, 실측 1.27 GB → 2.50 GB)
APKDIR="$PWD/gen/android/app/build/outputs/apk/universal/$MODE"
mkdir -p "$OUT/r0748p-apk-prev"
[ -f "$APKDIR/app-universal-$MODE.apk" ] && mv -f "$APKDIR/app-universal-$MODE.apk" "$OUT/r0748p-apk-prev/prev-$MODE.apk"
FLAG=--debug; [ "$MODE" = release ] && FLAG=
systemd-run --user --quiet --wait --pipe --collect --unit="orca-job-r0748p-$ARCH-$MODE-$$" \
  -p OOMScoreAdjust=500 -p MemoryMax="${BUILD_PHONE_MEM:-12G}" --working-directory="$PWD" \
  -E PATH="$SHIM:$PATH" -E HOME="$HOME" -E LANG=C.UTF-8 -E CARGO_BUILD_JOBS=4 -E CARGO_TARGET_DIR="$CARGO_TARGET_DIR" \
  -E JAVA_HOME="$JAVA_HOME" -E ANDROID_HOME="$ANDROID_HOME" -E ANDROID_SDK_ROOT="$ANDROID_SDK_ROOT" -E NDK_HOME="$NDK_HOME" -E ANDROID_NDK_HOME="$ANDROID_NDK_HOME" \
  node "$CLI" android build $FLAG --target "$ARCH" --apk --ci
ls -l gen/android/app/build/outputs/apk/universal/"$MODE"/*.apk
