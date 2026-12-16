#!/usr/bin/env bash
# 윈도 시험판 zip 만들기(R0714 2차): ergo-designer.exe + WebView2Loader.dll + LICENSE + THIRD_PARTY_NOTICES.txt(최상위, R0714) + sympy-runtime/(패드 기호 계산·사용자 함수가 쓰는 파이썬 런타임).
#   test/pack-win.sh [출력 zip: $ERGO_TMP/ErgoDesigner/pack/ergo-designer-win-test.zip]
# 먼저 `test/build.sh release windows` 로 exe 를 만든 뒤 돌린다. 런타임은 apps/pad 의 scripts/build_sympy_runtime.py(CPython 3.14 임베디드 + SymPy 1.14.0·mpmath 1.3.0, 해시 잠금)로 만들고
# 한 번 만든 폴더는 다시 쓴다. 패드 플러그인이 `PAD_SYMPY_RUNTIME` 이 없으면 **실행 파일 옆 `sympy-runtime/`** 을 찾으므로(apps/pad crates/pad-app/src/sym.rs runtime_dir) 껍데기 exe 옆에 같은 꼴로 둔다.
# 에이전트 도구 실행 파일(`ergo-pad-cli`)은 싣지 않는다(요청함 S3 결함 찾기 1회차 A — 에이전트에 Bash 를 주지 않는다). 리눅스에서는 윈도용 python.exe 를 못 돌려 런타임 자체 점검을 건너뛴다(runtime.json 에 적힘) — 윈도 가상 머신에서 기호 계산 한 번으로 확인한다.
# 뜻으로 찾기 모델(R0740): MODEL(기본 $ERGO_TMP/ErgoDesigner/models/blink-v1)이 있으면 zip 안 `models/blink-v1/` 에 같이 싣는다(exe 옆 후보 — 앱이 거기서 찾는다). 없으면 모델 없이 묶고(뜻으로 찾기만 꺼진다) 알린다.
#   모델은 git 에 없다 — 받는 자리·sha256 은 shell/embed-model.json·scripts/embed_model.py. 업데이트 zip(pack-update.sh)에는 싣지 않는다(설치본은 designer\\ 옆 models\\ 에 둔다).
# 환경변수: CARGO_TARGET_DIR, SYMPY_CACHE(받은 파일 폴더, 기본 $ERGO_TMP/ErgoPad/sympy-dl), MODEL.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
python3 -I scripts/gen_third_party.py --check   # 의존이 바뀌었는데 THIRD_PARTY_NOTICES.txt 를 안 다시 만들었으면 여기서 멈춘다
OUT="${1:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/pack/ergo-designer-win-test.zip}"
PAD="$ROOT/apps/pad"
TGT="${CARGO_TARGET_DIR:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-shell}/x86_64-pc-windows-gnu/release"
CACHE="${SYMPY_CACHE:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoPad/sympy-dl}"
EXE="$TGT/ergo-designer.exe"
[ -f "$EXE" ] || { echo "exe 가 없다: $EXE (먼저 test/build.sh release windows)" >&2; exit 1; }
DLL="$(python3 -I -c 'import sys,glob; print(next(iter(sorted(p for p in glob.glob(sys.argv[1] + "/build/**/WebView2Loader.dll", recursive=True) if "/x64/" in p)), ""))' "$TGT")"
[ -n "$DLL" ] || { echo "WebView2Loader.dll 을 못 찾았다($TGT/build)" >&2; exit 1; }
[ -f "$PAD/scripts/build_sympy_runtime.py" ] || { echo "apps/pad 폴더가 아니다: $PAD" >&2; exit 1; }
RT="${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/pack/sympy-runtime"
MODEL="${MODEL:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/models/blink-v1}"
if [ -d "$MODEL" ]; then python3 -I scripts/embed_model.py check "$MODEL"   # 크기·sha256 이 어긋난 모델은 싣지 않는다(멈춘다)
else echo "모델 폴더가 없다($MODEL) — 모델 없이 묶는다(뜻으로 찾기 꺼짐)" >&2; MODEL=""; fi
mkdir -p "$(dirname "$OUT")" "$(dirname "$RT")"
if [ ! -f "$RT/runtime.json" ]; then
  [ ! -e "$RT" ] || { echo "런타임 폴더가 반쯤 만들어져 있다 — 지우고 다시: $RT" >&2; exit 1; }
  python3 -I - "$PAD/scripts" "$RT" "$CACHE" <<'PY'
import sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import build_sympy_runtime as b
r = b.build(Path(sys.argv[2]), Path(sys.argv[3]), run_selfcheck=False)
print("런타임:", r["python"], r["sympy"], r["mpmath"], "파일", r["files"], "바이트", r["bytes"])
PY
fi
MODEL="$MODEL" python3 -I - "$EXE" "$DLL" "$RT" "$OUT" "$ROOT" <<'PY'
import os, sys, zipfile
from pathlib import Path
exe, dll, rt, out, root = map(Path, sys.argv[1:6])
tools = [Path(t) for t in sys.argv[6:]]
Path(out).unlink(missing_ok=True)
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    z.write(exe, "ergo-designer.exe")
    z.write(dll, "WebView2Loader.dll")
    for t in tools:
        z.write(t, t.name)
    for n in ("LICENSE", "THIRD_PARTY_NOTICES.txt"):   # 최상위에 — 고지 없이 건네지 않는다
        z.write(root / n, n)
    for p in sorted(rt.rglob("*")):
        if p.is_file():
            z.write(p, "sympy-runtime/" + p.relative_to(rt).as_posix())
    model = os.environ.get("MODEL")
    for name in ("config.json", "model.safetensors", "tokenizer.json") if model else ():   # 세 파일만 — 모델 폴더의 다른 것은 싣지 않는다
        z.write(Path(model) / name, "models/blink-v1/" + name)
    n = len(z.namelist())
print("zip", out, "파일", n, "바이트", out.stat().st_size)
PY
