#!/usr/bin/env python3
"""허브 쪽 제3자 고지 자리 표시 — 루트 `scripts/gen_third_party.py` 가 이 파일에서 `ROOT`·`NOTICES` 둘만 불러 쓴다(`NOTICES` = `scripts/notices/`, 남의 라이선스 전문 사본 자리).

[R0748 2026-12-12: 허브 단독판 실행 파일(`ergo-hub`)을 걷으면서 이 파일의 `main`·`build`(단독판 exe 의 crate 를 `cargo tree -p ergo-hub` 로 뽑아 허브 전용 `THIRD_PARTY_NOTICES.txt` 를 쓰던 코드)을
걷었다. 되살릴 때는 `git show cc4a4294:apps/hub/scripts/gen_third_party.py` 에서 꺼낸다 — 원본은 ErgoLauncher `scripts/gen_third_party.py`(crate 고르기·--check·--target·전문 묶기)와
ErgoViewer `scripts/gen_third_party.py`(동봉 자료·런타임 절)를 허브용으로 옮긴 것이었다(같은 저작권자 Moon의 MIT 코드). 허브 화면(web/)에는 남의 코드·글꼴·아이콘이 없다(2026-11-24 `rg --files web` 확인).]
"""
from __future__ import annotations

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NOTICES = ROOT / "scripts" / "notices"
