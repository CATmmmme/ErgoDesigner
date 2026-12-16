#!/usr/bin/env bash
# 선정기 팩 서명(리눅스) — 사용자가 자기 터미널에서 돌린다. 비밀번호는 이 창에서만 받고 저장소·채팅·로그에 남기지 않는다.
# 키가 없으면 먼저 만든다(docs/manual-test.md 17-0: 비밀번호를 두 번 묻는다, 있는 키는 덮지 않는다).
# 쓰는 법: PAD_TAURI_CLI="node <경로>/@tauri-apps/cli/tauri.js" scripts/sign_packs.sh <묶음 출력 폴더(packs/ 가 든 곳)> <새 출력 폴더>
#   키 자리는 PAD_PACK_KEY(기본 ~/.odyssey-keys/pad-pack.key, 저장소 밖).
set -euo pipefail
BUNDLE="${1:?묶음 출력 폴더(packs/ 가 든 곳)}"
OUT="${2:?새 출력 폴더(저장소 밖)}"
KEY="${PAD_PACK_KEY:-$HOME/.odyssey-keys/pad-pack.key}"
: "${PAD_TAURI_CLI:?PAD_TAURI_CLI 를 정한다(tauri-cli 명령 한 줄)}"
if [ ! -f "$KEY" ]; then
  mkdir -p "$(dirname "$KEY")"
  chmod 700 "$(dirname "$KEY")"
  echo "새 팩 서명 키를 만든다 — 비밀번호를 두 번 묻는다. 키 파일과 비밀번호는 컴퓨터 밖에 한 벌 더 둔다."
  $PAD_TAURI_CLI signer generate -w "$KEY"
  chmod 600 "$KEY"
fi
read -r -s -p "팩 키 비밀번호: " TAURI_SIGNING_PRIVATE_KEY_PASSWORD
echo
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
exec python3 "$(dirname "$0")/make_packs.py" --bundle "$BUNDLE" --out "$OUT" --key "$KEY" --tauri-cli "$PAD_TAURI_CLI"
