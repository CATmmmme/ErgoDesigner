#!/usr/bin/env bash
# 리눅스 헤드리스 시험(Xvfb): 껍데기 --bench 를 노트 탭 자료 공유 모양별로 N 번. 노트 단독판 쪽 짝은 apps/note 의 share_probe 예제(같은 식별자·자료 폴더).
#   (다른 창이 같은 PC 에서 껍데기를 띄울 수 있으니 단일 실행·트레이가 서로 안 얽히게 `dbus-run-session -- test/run-linux.sh …` 로 돈다)
#   [VARIANTS="bench share-w2s"] test/run-linux.sh <N> <결과 폴더> [빌드 폴더 이름: release]
#   bench      : 껍데기 혼자(지어낸 볼트 읽기·권한·크기·전환·메모리) — 실측 기준
#   note-first : 노트 탭을 처음 탭으로(--first note) — 처음 화면이 노트인 실측(준비 = 노트 화면이 그려진 때)
#   pad        : 껍데기 혼자 + 패드 탭의 숨은 인쇄 창으로 빈 문서 PDF 쓰기(--pad-pdf — 비윈도는 인쇄 창이 준비 신호를 낸 뒤 'Windows 에서만' 오류까지 와야 통과)
#   pad-first  : 패드 탭 하나만(--first pad --bench-tabs pad) — 기준 실측의 패드 단독판과 견주는 값(막대 + 패드 탭)
#   note-pad   : 노트·패드 두 탭만(--first note --bench-tabs note,pad) — 기준 실측의 '노트+패드 두 탭' 메모리 값
#   hub-first  : 허브 탭 하나만(--first hub --bench-tabs hub) — 기준 실측의 허브 단독판과 견주는 값(막대 + 허브 탭)
#   note-pad-hub : 노트·패드·허브 세 탭만(--first note --bench-tabs note,pad,hub) — 기준 실측의 '앱 셋을 따로 띄운 합'과 견주는 값
#   search     : 한 곳에서 찾기(R0726 3단계) — 막대 [찾기] 단추·세 곳에서 한 번에 찾기(지어낸 자료)·결과 누르면 그 앱 탭·단축키(Ctrl+Shift+.)·Esc·없는 낱말·응답 없음(노트 답을 막음)·찾기 탭이 못 부르는 명령 + 권한 표(--bench-search). ERGO_BENCH_SEARCH_SHOTS=<폴더> 면 끝에 화면 캡처 모드
#   (search 를 돌리면 먼저 test/hotkey_check.mjs 가 찾기 단축키가 노트·패드·허브 키 표와 겹치는지 정적으로 본다)
#   links2     : 앱 사이 링크 2단계(R0726) — 노트·패드·허브 세 탭 + 패드 폴더(예제 문서) + 허브 자료 폴더(--bench-links2): 노트·패드 탭의 ergo_task_new 가 허브 자료 폴더에 파일을 쓰고, 노트 탭의 ergo_peek 가 허브(있음·없음)·패드(안 연 문서·연 문서)·노트 링크(거절)를 읽는지
#   vault      : 한 볼트(R0739) 첫 사용 흐름 — 옛 자리(HOME·XDG 를 시험 폴더로 돌린 곳)에 지어낸 허브·패드 자료를 두고 세 번 켠다(test/vault_check.py): ① 볼트 없이 — 노트가 연 폴더가 볼트로 올라가고(다음에 켤 때 적용) 아직 아무것도 복사 안 함·옛 자리 그대로 ② 다시 켜면 볼트로 복사(허브·패드 자료·패드 문서)·패드 폴더 기본값·허브 자료 폴더·노트 목록에 .ergo 없음·설정 화면 ③ 볼트에서 고친 것·옛 자리 변화를 덮지 않음. ERGO_BENCH_VAULT_SHOTS=<폴더> 면 ②의 끝에 화면 캡처 모드(밝게·어둡게는 THEME=light)
#   vault-settings : 설정을 볼트로(R0743) — 시나리오 폴더(S1~S8)에 지어낸 설정을 두고 껍데기를 여러 번 켠다(test/vault_check.py vs-*): S1 새 PC(볼트 없음·노트가 쓰던 폴더 하나) 첫 실행 → 묻지 않고 볼트로 정하고 설정을 복사 · 볼트 값을 손으로 고쳐 다시 켜면 그 값을 읽고 덮지 않음 · 화면에서 바꾼 값이 볼트 파일에 쓰임 → 다시 켜면 읽음 / S2 1단계 때 이미 볼트를 쓰던 PC → 설정 영역만 한 번 / S3 후보 없음 → 옛 자리 그대로 / S4 후보 둘 → 정하지 않음 / S5 기록 있고 볼트 설정 파일이 깨짐 → 건드리지 않음 · S7 기록 없이 깨짐 → 이 PC 값을 안 지우고 옆에 둔 뒤 새로 · S8 기록 있고 파일 없음 → 만들지 않음 / S6 1단계 판에서 볼트를 해제한 PC → 다시 안 정함
#   vault-forced : 위 ②와 같되 `--vault-dir` 로 볼트를 못박은 실행(저장 없이) — 설정 화면이 바꿀 수 없다고 말하는지
#   (요청함·자료실 시험 inbox·library·library-nogit 는 R0739 로 걷었다 — 사용자 2026-12-10 "요청함 자료실도 삭제")
#   colors     : 색 파일 `launcher` 줄 연결(R0714 3차) — 시험 색 파일에 launcher.theme=light 를 미리 써 두고 --bench-colors(껍데기 화면이 밝게로 시작 → 줄을 고치면 초점 처리기로 따라가는지) — 이어서 막대 탭 아이콘 색(R0737 tab_icons: 노트·패드·허브는 색 파일 자기 줄을 따르고 껍데기 줄은 아이콘 색을 안 바꾸는지, 밝게 테마면 판은 밝은 판·색은 짙게 누른 값인지(C안)). 화면 캡처는 test/tabicon_shots.sh
#   theme-share : 밝게·어둡게 공유(2026-12-04) — 어긋난 네 테마 줄로 시작해(다른 줄이 이김, 허브 줄이 고쳐지는 경우 — 초점 전에 허브 탭도 맞는지) 모두 맞는지, 노트·패드·허브 탭이 각자 테마를 바꾸면 나머지 탭·막대·색 파일이 초점 처리기 없이 곧바로 따라가는지, 밖이 한 줄만 바꾸면 초점 때 모두 맞춰지는지(--bench-theme-share)
#   theme-share-ro : 위와 같은 어긋난 색 파일에 폴더를 읽기 전용으로 막고(--bench-theme-share-ro) — 못 써도 모든 화면이 같은 테마인지(메모리로 입힘)
#   update     : 자기 업데이트 확인(R0714 3차) — 지어낸 폴더(높은 판 zip·깨진 더 높은 판·낮은 판)로 --bench-update(새 판 고르기·깨진 판 무시·건너뛰기·설정 탭 화면·빈 폴더는 안 돎)
#   tab-arg    : 첫 실행의 `--tab pad`(--bench-tabs pad,note) — 처음 보일 탭이 pad 인지(R0714 2차). 켜진 뒤의 `--tab`(두 번째 실행)은 모든 모양의 단일 실행 시험이 늘 본다
#   pad-sym    : 패드 탭 기호 계산 한 번(--pad-sym) — `PAD_SYMPY_RUNTIME=<런타임 폴더>` 필요. 리눅스는 윈도용 python.exe 를 못 돌려 python.exe 자리에 시스템 python3 를 부르는 래퍼를 둔 시험용 폴더를 쓴다(윈도 값은 가상 머신에서)
#   pad-folder-set / pad-folder-keep / pad-folder-arg : 설정 탭 `패드 폴더`(사용자 2026-12-05) — 세 번을 한 설정 자리(ERGODESIGNER_STATE_DIR)로 잇달아 켠다(VARIANTS="pad-folder-set pad-folder-keep pad-folder-arg" — 이 순서로).
#               set = 정한 폴더 없이 시작 → 없는 폴더 거절 → [고르기]로 시험 폴더 정함(곧바로 반영·패드 [링크 복사]·노트의 ergo://pad/ 열기) · keep = 다시 켠 뒤에도 남음 → [지우기] · arg = `--pad-folder`(다른 폴더)가 저장값보다 앞섬(--bench-pad-folder)
#   control    : `--shared-origin` — 모든 탭을 앱 출처로 연 대조. 출처로 저장소를 가르는 시험이 정말 가르는지 보인다: 다른 탭에 노트 저장소 값이 **보여야** 한다(전체 통과는 일부러 거짓)
#   scope-import : 단독판이 기억한 볼트 폴더를 껍데기가 처음 한 번 가져오는지 — 먼저 껍데기로 지어낸 볼트를 고르고(a), 그 범위 파일을 단독판 폴더에 두고 새 껍데기 자료 폴더(b)에서 `--vault-remembered` 로 읽는다
#   share-w2s  : 껍데기 노트 탭이 값을 쓰고 → 단독판(share_probe)이 읽는다
#   share-s2w  : 단독판이 값을 쓰고 → 껍데기 노트 탭이 읽는다
#   concurrent : 단독판이 값을 쓴 채 떠 있는 동안(--hold) 껍데기가 읽는다(옛 단독판을 안 끄고 껍데기를 켠 경우)
# 허브 자료 폴더는 실행마다 `--hub-data <실행 폴더>/hub` 로 돌려 진짜 ~/.local/share/ErgoHub 를 안 건드린다(허브 탭의 윈도 전용 기능 시험도 그 안의 지어낸 파일만 쓴다).
# 필요: SHARE_PROBE=<share_probe 실행 파일>(apps/note 쪽 빌드). xvfb-run 도 sudo 도 없으면 `apt-get download xvfb` 를 dpkg -x 로 풀어 쓴다($ERGO_TMP/ErgoDesigner/xvfb-dl).
# 자료·설정·캐시 폴더는 실행마다 XDG_* 를 $ERGO_TMP/ErgoDesigner/xdg-test/<결과 폴더 이름>-<시각> 아래로 돌려 진짜 사용자 폴더를 안 건드린다(지우지 않고 쌓이니 끝난 뒤 리더가 정리).
set -euo pipefail
N="${1:-3}"
OUT="${2:?결과 폴더}"
T="${CARGO_TARGET_DIR:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/target-shell}/${3:-release}"
PROBE="${SHARE_PROBE:?SHARE_PROBE=<share_probe 실행 파일>}"
XVFB="${XVFB:-${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/xvfb-dl/x/usr/bin/Xvfb}"
XDG_ROOT="${ERGO_TMP:-$HOME/ergo-tmp}/ErgoDesigner/xdg-test/$(basename "$OUT")-$(date +%H%M%S)"
mkdir -p "$OUT" "$XDG_ROOT"
# 찾기 단축키가 세 앱 키 표와 안 겹치는지(정적 검사, 앱 폴더는 이 저장소 apps/{note,pad,hub}) — search 를 돌릴 때 먼저 본다
if [[ " ${VARIANTS:-} " == *" search "* ]] && command -v node >/dev/null; then
  node "$(dirname "$0")/hotkey_check.mjs" > "$OUT/hotkey_check.json" || { echo "단축키 겹침 검사 실패: $OUT/hotkey_check.json" >&2; exit 1; }
  node "$(dirname "$0")/search_group_check.mjs" > "$OUT/search_group_check.json" || { echo "찾기 칸 문구 검사 실패: $OUT/search_group_check.json" >&2; exit 1; }
  node "$(dirname "$0")/search_open_check.mjs" > "$OUT/search_open_check.json" || { echo "찾기 결과 열기(find 인자) 검사 실패: $OUT/search_open_check.json" >&2; exit 1; }
fi
DISP="${XDISPLAY:-:78}" # 다른 시험이 :78 을 쓰는 중이면 XDISPLAY=:79 처럼 바꾼다
XVFB_FB=(); [ -n "${XVFB_FBDIR:-}" ] && { mkdir -p "$XVFB_FBDIR"; XVFB_FB=(-fbdir "$XVFB_FBDIR"); } # 화면 캡처가 필요하면 XVFB_FBDIR=<폴더>(test/vault_shots.sh)
"$XVFB" "$DISP" -screen 0 1280x800x24 -nolisten tcp -xkbdir /usr/share/X11/xkb "${XVFB_FB[@]}" >"$OUT/xvfb.log" 2>&1 &
XPID=$!
trap 'kill $XPID 2>/dev/null || true' EXIT
sleep 2
export DISPLAY="$DISP" WEBKIT_DISABLE_DMABUF_RENDERER=1 NO_AT_BRIDGE=1  # NO_AT_BRIDGE: 11-30 libatk-bridge 안에서 세그폴트 11회(접근성 버스 상태 탓 추정) — 시험엔 접근성 다리가 필요 없다
REAL_HOME="$HOME"

# 설정을 볼트로(R0743) 시험 도우미 — 시나리오 폴더 하나의 환경(HOME·XDG_*·껍데기 자료 폴더)을 시험 폴더로 돌려 껍데기를 한 번 켠다
vs_env() { # $1=시나리오 폴더
  mkdir -p "$1/data" "$1/config" "$1/cache" "$1/home" "$1/state/ErgoDesigner"
  export HOME="$1/home" XDG_DATA_HOME="$1/data" XDG_CONFIG_HOME="$1/config" XDG_CACHE_HOME="$1/cache" XDG_STATE_HOME="$1/state" ERGODESIGNER_STATE_DIR="$1/state/ErgoDesigner"
}
vs_run() { # $1=시나리오 폴더 $2=결과 이름 $3=단계(seed|probe|change) [나머지=덧붙일 인자]
  local sb="$1" name="$2" phase="$3"; shift 3
  vs_env "$sb"
  timeout 150 "$T/ergo-designer" --bench "$OUT/$name.json" --bench-vault-settings "$phase" --first settings --bench-tabs note,pad,settings --theme dark "$@" >"$OUT/$name.log" 2>&1 || echo "실패 $name (종료 코드 $?)" >&2
}
vs_check() { # $1=시나리오 폴더 $2=단계 $3=결과 이름 [$4=snap.json]
  python3 -I "$(dirname "$0")/vault_check.py" vs-verify "$1" "$2" "$OUT/$3.json" ${4:+"$4"} >"$OUT/$3-verify.json" || echo "설정을 볼트로 검사 실패 $3 ($2)" >&2
}
for i in $(seq 1 "$N"); do
  for v in ${VARIANTS:-bench note-first control scope-import share-w2s share-s2w concurrent}; do
    base="$XDG_ROOT/$v-$i"
    mkdir -p "$base/data" "$base/config" "$base/cache" "$base/vault/하위"
    unset ERGODESIGNER_STATE_DIR ERGO_GIT
    export HOME="$REAL_HOME"
    export XDG_STATE_HOME="$base/state" # 껍데기 설정 파일(settings.json)도 시험 폴더로 — 진짜 ~/.local/state/ErgoDesigner 를 읽거나 쓰지 않는다
    export XDG_DATA_HOME="$base/data" XDG_CONFIG_HOME="$base/config" XDG_CACHE_HOME="$base/cache"
    # 지어낸 볼트(사용자 자료 아님)
    printf '# 시험 노트 1\n본문 가나다\n' >"$base/vault/가.md"
    printf '# 시험 노트 2\n[[가]] 링크\n' >"$base/vault/하위/나.md"
    printf 'x' >"$base/vault/그림.bin"
    tok="share-$i-$RANDOM"
    shell_args=(--bench "$OUT/$v-$i.json" --vault "$base/vault" --hub-data "$base/hub")
    probe_pid=""
    case $v in
      bench) # 패드 폴더(--pad-folder)와 그 안의 시험 문서 — 링크로 패드 탭에 문서가 열리는지(R0726). 문서는 test/pad_board.odboard 복사(자료 아님)
        mkdir -p "$base/padfolder/축"
        EX="${PAD_EXAMPLE:-$(cd "$(dirname "$0")" && pwd)/pad_board.odboard}"
        if [ -f "$EX" ]; then cp "$EX" "$base/padfolder/축/a.odboard"; shell_args+=(--pad-folder "$base/padfolder"); fi ;;
      pad-folder-set|pad-folder-keep|pad-folder-arg)
        # 세 단계가 한 설정 자리·한 시험 패드 폴더를 잇는다(패드 폴더 안 문서는 test/pad_board.odboard 복사 — 자료 아님). 화면 시험이라 설정·노트·패드 탭만
        export ERGODESIGNER_STATE_DIR="$XDG_ROOT/pad-folder-state-$i"
        pfa="$XDG_ROOT/padfolder-a-$i"; pfb="$XDG_ROOT/padfolder-b-$i"
        EX="${PAD_EXAMPLE:-$(cd "$(dirname "$0")" && pwd)/pad_board.odboard}"
        mkdir -p "$pfa/축" "$pfb/축"; cp "$EX" "$pfa/축/a.odboard"; cp "$EX" "$pfb/축/a.odboard"
        shell_args+=(--first settings --bench-tabs settings,note,pad --bench-pad-folder "${v#pad-folder-}" "$pfa")
        [ "$v" = pad-folder-arg ] && shell_args+=(--pad-folder "$pfb") ;;
      links2)
        mkdir -p "$base/padfolder/축"
        EX="${PAD_EXAMPLE:-$(cd "$(dirname "$0")" && pwd)/pad_board.odboard}"
        cp "$EX" "$base/padfolder/축/a.odboard"
        shell_args+=(--first note --bench-tabs note,pad,hub --pad-folder "$base/padfolder" --bench-links2) ;;
      search)
        # 한 곳에서 찾기(R0726 3단계): 세 곳에 같은 낱말('변수')을 지어 둔다 — 노트(볼트 글)·패드(test/pad_board.odboard)·허브(--bench-search 가 Rust 쪽에서 만든다). 사용자 자료는 안 읽는다
        mkdir -p "$base/padfolder/축"
        EX="${PAD_EXAMPLE:-$(cd "$(dirname "$0")" && pwd)/pad_board.odboard}" # 다른 문서를 쓰려면 PAD_EXAMPLE=<.odboard 경로>
        cp "$EX" "$base/padfolder/축/a.odboard"
        printf '가상 변수 메모 — 시험용\n' >>"$base/vault/가.md"
        shell_args+=(--first note --bench-tabs note,pad,hub,search --pad-folder "$base/padfolder" --bench-search) ;;
      vault|vault-forced)
        # 한 볼트(R0739): HOME·XDG_* 를 이 실행 폴더로 돌려 옛 허브·패드 자리를 지어낸 것으로 — 진짜 자료는 안 읽고 안 쓴다. --hub-data·--pad-data 를 안 주어야 옛 자리를 실제 규칙으로 찾는다
        export HOME="$base/home" ERGODESIGNER_STATE_DIR="$base/state/ErgoDesigner"
        python3 -I "$(dirname "$0")/vault_check.py" fixture "$base" >"$OUT/$v-fixture-$i.json"
        python3 -I "$(dirname "$0")/vault_check.py" snap "$base" "$base/snap.json" >/dev/null
        vtabs=(--first settings --bench-tabs note,pad,hub,settings --theme "${THEME:-dark}")
        if [ "$v" = vault ]; then
          # ① 볼트 없이 켠다 — 설정 파일에는 옛 패드 폴더만 있다. 노트가 연 폴더가 볼트로 올라가 '다음에 켤 때' 를 기다린다
          env ERGO_BENCH_VAULT_SHOTS="${ERGO_BENCH_VAULT_SHOTS:+$ERGO_BENCH_VAULT_SHOTS/promote}" timeout 150 "$T/ergo-designer" --bench "$OUT/vault-promote-$i.json" --bench-vault "$base/한볼트" --bench-vault-promote "${vtabs[@]}" >"$OUT/vault-promote-$i.log" 2>&1 || echo "실패 vault-promote-$i (종료 코드 $?)" >&2
          python3 -I "$(dirname "$0")/vault_check.py" verify0 "$base" "$base/snap.json" >"$OUT/vault-verify0-$i.json" || echo "한 볼트 ① 파일 검사 실패 $i" >&2
          shell_args=(--bench "$OUT/$v-$i.json" --bench-vault "$base/한볼트" "${vtabs[@]}")
        else
          shell_args=(--bench "$OUT/$v-$i.json" --vault-dir "$base/한볼트" --bench-vault "$base/한볼트" "${vtabs[@]}")
        fi ;;
      vault-settings)
        # 설정을 볼트로(R0743) — 시나리오마다 시험 폴더 하나(HOME·XDG_*·껍데기 자료 폴더). 마지막 S1 '다시 읽기' 실행은 아래 공통 실행이 맡는다.
        vc="$(dirname "$0")/vault_check.py"
        # S1 새 PC: 씨(노트·패드 localStorage 에 값 심기 — 노트가 폴더를 열어 범위 파일이 실제 플러그인으로 남는다) → 옛 자리 파일을 새로 씀 → 첫 실행
        s1="$base/S1"; mkdir -p "$s1/한볼트"; printf '# 시험 노트\n본문\n' >"$s1/한볼트/가.md"
        vs_run "$s1" "$v-S1-seed-$i" seed --vault "$s1/한볼트"
        python3 -I "$vc" vs-state "$s1" S1 >/dev/null; python3 -I "$vc" vs-snap "$s1" "$s1/snap.json" >/dev/null
        vs_run "$s1" "$v-S1-first-$i" probe;  vs_check "$s1" first "$v-S1-first-$i" "$s1/snap.json"
        python3 -I "$vc" vs-edit "$s1" >/dev/null
        vs_run "$s1" "$v-S1-second-$i" probe; vs_check "$s1" second "$v-S1-second-$i" "$s1/snap.json"
        python3 -I "$vc" vs-snap "$s1" "$s1/snap2.json" >/dev/null
        vs_run "$s1" "$v-S1-change-$i" change; vs_check "$s1" change "$v-S1-change-$i" "$s1/snap2.json"
        # S2 1단계 때 이미 볼트를 쓰던 PC: 볼트 기록에 옛 세 영역이 있다 — 설정 영역만 한 번 더
        s2="$base/S2"; mkdir -p "$s2/한볼트"
        vs_run "$s2" "$v-S2-seed-$i" seed
        python3 -I "$vc" vs-state "$s2" S2 >/dev/null; python3 -I "$vc" vs-snap "$s2" "$s2/snap.json" >/dev/null
        vs_run "$s2" "$v-S2-first-$i" probe;  vs_check "$s2" first "$v-S2-first-$i" "$s2/snap.json"
        # S3 후보 없음(범위 파일 없음) · S4 후보 둘(직접 만든 범위 파일) — 볼트 없이 옛 자리 그대로
        for sn in S3 S4; do
          sx="$base/$sn"; mkdir -p "$sx/한볼트"
          vs_run "$sx" "$v-$sn-seed-$i" seed
          python3 -I "$vc" vs-state "$sx" "$sn" >/dev/null; python3 -I "$vc" vs-snap "$sx" "$sx/snap.json" >/dev/null
          vs_run "$sx" "$v-$sn-first-$i" probe; vs_check "$sx" none "$v-$sn-first-$i" "$sx/snap.json"
        done
        # S5 기록이 있는데 볼트 설정 파일이 깨진 PC(다른 PC 가 이미 옮김): 이번 실행은 건드리지 않는다 — 이 PC 값 그대로·깨진 파일 그대로 / S7 기록 없이 깨진 파일(첫 옮기기): 이 PC 값을 지우지 않고 깨진 파일은 옆에 남기고 새로 채운다 / S8 기록은 있는데 파일이 없다: 새로 만들지 않는다
        for sn in S5 S7 S8; do
          sx="$base/$sn"; mkdir -p "$sx/한볼트"
          vs_run "$sx" "$v-$sn-seed-$i" seed
          python3 -I "$vc" vs-state "$sx" "$sn" >/dev/null; python3 -I "$vc" vs-snap "$sx" "$sx/snap.json" >/dev/null
          case "$sn" in S5) st=hold-broken ;; S7) st=broken ;; *) st=hold-missing ;; esac
          vs_run "$sx" "$v-$sn-first-$i" probe; vs_check "$sx" "$st" "$v-$sn-first-$i" "$sx/snap.json"
        done
        # S6 1단계 판에서 볼트를 해제한 PC(vault_dir 칸이 null): 노트가 쓰던 폴더가 하나뿐이어도 다시 정하지 않는다
        s6="$base/S6"; mkdir -p "$s6/한볼트"; printf '# 시험 노트\n본문\n' >"$s6/한볼트/가.md"
        vs_run "$s6" "$v-S6-seed-$i" seed
        python3 -I "$vc" vs-state "$s6" S6 >/dev/null; python3 -I "$vc" vs-snap "$s6" "$s6/snap.json" >/dev/null
        vs_run "$s6" "$v-S6-first-$i" probe; vs_check "$s6" none "$v-S6-first-$i" "$s6/snap.json"
        # 마지막(공통 실행): S1 에서 화면이 바꾼 값을 다시 켠 실행이 볼트에서 읽는다
        vs_env "$s1"
        shell_args=(--bench "$OUT/$v-$i.json" --bench-vault-settings probe --first settings --bench-tabs note,pad,settings --theme dark) ;;
      note-first) shell_args+=(--first note) ;;
      pad) shell_args+=(--pad-pdf "$base/pad.pdf") ;;
      pad-first) shell_args+=(--first pad --bench-tabs pad) ;;
      note-pad) shell_args+=(--first note --bench-tabs note,pad) ;;
      hub-first) shell_args+=(--first hub --bench-tabs hub) ;;
      note-pad-hub) shell_args+=(--first note --bench-tabs note,pad,hub) ;;
      tab-arg) shell_args+=(--tab pad --bench-tabs pad,note) ;;
      pad-sym) : "${PAD_SYMPY_RUNTIME:?PAD_SYMPY_RUNTIME=<sympy-runtime 폴더>}"; export PAD_SYMPY_RUNTIME; shell_args+=(--first pad --bench-tabs pad --pad-sym) ;;
      colors)
        # 색 파일 자리(경로에 colors-test)를 시험 폴더로 — 껍데기는 밝게로 시작해야 한다
        export XDG_CONFIG_HOME="$base/colors-test/config"; mkdir -p "$XDG_CONFIG_HOME/ergo"
        printf '# ergo app colors v1\nlauncher.theme=light\n' >"$XDG_CONFIG_HOME/ergo/app-colors.txt"
        shell_args+=(--bench-colors) ;;
      theme-share)
        # 색 파일 자리(경로에 colors-test)를 시험 폴더로 — 네 테마 줄을 일부러 어긋나게(패드 줄만 밝게 — 시작 판정이 허브 줄을 고친다) 쓰고 허브 대표색 줄을 둔다(시작 때 맞는지·대표색이 그대로인지)
        export XDG_CONFIG_HOME="$base/colors-test/config"; mkdir -p "$XDG_CONFIG_HOME/ergo"
        printf '# ergo app colors v1\nlauncher.theme=dark\nnote.theme=dark\npad.theme=light\nhub.theme=dark\nhub=#ff5c8a\n' >"$XDG_CONFIG_HOME/ergo/app-colors.txt"
        shell_args+=(--bench-theme-share) ;;
      theme-share-ro)
        # 위와 같은 어긋난 색 파일을 두고 그 폴더를 읽기 전용으로 막는다 — 파일에 못 써도 모든 화면이 같은 테마인지(끝나면 지울 수 있게 다시 푼다)
        export XDG_CONFIG_HOME="$base/colors-test/config"; mkdir -p "$XDG_CONFIG_HOME/ergo"
        printf '# ergo app colors v1\nlauncher.theme=light\nnote.theme=dark\npad.theme=dark\nhub.theme=dark\nhub=#ff5c8a\n' >"$XDG_CONFIG_HOME/ergo/app-colors.txt"
        chmod a-w "$XDG_CONFIG_HOME/ergo"
        shell_args+=(--bench-theme-share-ro) ;;
      update)
        # 지어낸 업데이트 폴더: 지금 판보다 높은 유효 zip 하나, 그보다 높지만 깨진 zip, 낮은 판 — 설정 자리는 시험 폴더
        up="$base/update-src"; mkdir -p "$up"; printf 'fake-exe' >"$base/fake.exe"
        python3 -I "$(dirname "$0")/pack_update.py" --exe "$base/fake.exe" --out "$up" --no-runtime --version 0.1.4 >"$OUT/update-pack-$i.log" 2>&1
        python3 -I "$(dirname "$0")/pack_update.py" --exe "$base/fake.exe" --out "$up" --no-runtime --version 0.1.0 >>"$OUT/update-pack-$i.log" 2>&1
        printf 'not a zip' >"$up/ErgoDesigner-0.1.5.zip"
        export ERGODESIGNER_STATE_DIR="$base/state"
        shell_args+=(--bench-update "$up") ;;
      control) shell_args+=(--shared-origin --share-write "$tok") ;;
      scope-import)
        # (a) 껍데기로 볼트를 고른 모습을 만들고 → 그 범위 파일을 b 의 단독판 폴더(app.odyssey.notes)에 둔다. b 는 --vault 대신 --vault-remembered.
        timeout 150 "$T/ergo-designer" --bench "$OUT/scope-import-src-$i.json" --vault "$base/vault" --hub-data "$base/hub" >"$OUT/scope-import-src-$i.log" 2>&1 || echo "실패 scope-import-src-$i" >&2
        b="$XDG_ROOT/scope-import-b-$i"
        mkdir -p "$b/data/app.odyssey.notes" "$b/config" "$b/cache"
        cp "$base"/data/app.ergo.designer/.persisted-scope* "$b/data/app.odyssey.notes/"
        export XDG_DATA_HOME="$b/data" XDG_CONFIG_HOME="$b/config" XDG_CACHE_HOME="$b/cache"
        shell_args=(--bench "$OUT/$v-$i.json" --vault-remembered "$base/vault" --hub-data "$b/hub") ;;
      share-w2s) shell_args+=(--share-write "$tok") ;;
      share-s2w|concurrent)
        hold=(); [ "$v" = concurrent ] && hold=(--hold)
        timeout 90 "$PROBE" --write "$tok" --out "$OUT/probe-$v-$i.json" "${hold[@]}" >"$OUT/probe-$v-$i.log" 2>&1 &
        probe_pid=$!
        for _ in $(seq 100); do [ -s "$OUT/probe-$v-$i.json" ] && break; sleep 0.3; done
        shell_args+=(--share-read "$tok") ;;
    esac
    keys_pid=""
    if [ "$v" = search ] && python3 -I "$(dirname "$0")/xtest_keys.py" "$DISP" --probe 2>/dev/null; then
      # 진짜 키(XTEST) 도우미 — 찾기 탭이 열릴 때 키보드 초점이 입력칸에 가는지·단축키가 진짜 키로 듣는지 본다(없으면 합성 이벤트로만 본다)
      mkdir -p "$base/keys"; export ERGO_BENCH_KEYS="$base/keys"
      python3 -I "$(dirname "$0")/xtest_keys.py" "$DISP" "$base/keys" >"$OUT/xtest-$i.log" 2>&1 &
      keys_pid=$!
    else
      unset ERGO_BENCH_KEYS
    fi
    timeout 150 "$T/ergo-designer" "${shell_args[@]}" >"$OUT/$v-$i.log" 2>&1 || echo "실패 $v-$i (종료 코드 $?)" >&2
    if [ "$v" = vault ] || [ "$v" = vault-forced ]; then
      python3 -I "$(dirname "$0")/vault_check.py" verify1 "$base" "$base/snap.json" >"$OUT/$v-verify1-$i.json" || echo "한 볼트 ② 파일 검사 실패 $v-$i" >&2
      python3 -I "$(dirname "$0")/vault_check.py" edit "$base" >/dev/null
      second=(--bench "$OUT/$v-second-$i.json" --bench-vault "$base/한볼트" "${vtabs[@]}")
      [ "$v" = vault-forced ] && second+=(--vault-dir "$base/한볼트")
      env -u ERGO_BENCH_VAULT_SHOTS timeout 150 "$T/ergo-designer" "${second[@]}" >"$OUT/$v-second-$i.log" 2>&1 || echo "실패 $v-second-$i (종료 코드 $?)" >&2
      python3 -I "$(dirname "$0")/vault_check.py" verify2 "$base" >"$OUT/$v-verify2-$i.json" || echo "한 볼트 ③ 파일 검사 실패 $v-$i" >&2
    fi
    if [ "$v" = vault-settings ]; then vs_check "$base/S1" final "$v-$i" "$base/S1/snap2.json"; fi
    if [ -n "$keys_pid" ]; then touch "$base/keys/stop"; wait "$keys_pid" 2>/dev/null || true; fi
    if [ "$v" = theme-share-ro ]; then chmod u+w "$base/colors-test/config/ergo"; fi
    if [ -n "$probe_pid" ]; then kill "$probe_pid" 2>/dev/null || true; wait "$probe_pid" 2>/dev/null || true; fi
    if [ "$v" = share-w2s ]; then
      timeout 60 "$PROBE" --read "$tok" --out "$OUT/probe-$v-$i.json" >"$OUT/probe-$v-$i.log" 2>&1 || echo "단독판 읽기 실패 $v-$i" >&2
    fi
  done
done
