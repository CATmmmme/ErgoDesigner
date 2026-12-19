"""팩 한꺼번에 넣기·빼기 시험 팩(crates/pad-sel/tests/pack_batch.rs)을 tests/fixtures/packs-batch/ 에 만든다.
make_test_packs.py 의 build·키 도우미를 그대로 쓰되 자기 키 둘(`batch` = 오디세이 역, `batchother` = 개인 키 역)을 쓴다 — 기존 시험 팩(`test`·`other`·`third` 키)과 키가 달라 그쪽은 건드리지 않는다.
옛 PARTS 가 THK·NSK·IKO·선정기로 갈라진 꼴의 대역: OLDALL(echo·cats·trap) → NEWA(echo·cats) + NEWB(trap). 안의 wasm 은 tests/fixtures/wasm/minipack.wasm(제조사 값 없는 가짜 팩).
실행: PAD_TEST_KEYS=<저장소 밖 키 폴더> TAURI_CLI=<tauri.js> python3 scripts/make_batch_fixtures.py   (키 폴더에 batch·batchother 가 없으면 새로 만든다 — 그러면 팩과 .pub 이 모두 바뀐다)
"""
import hashlib
import json
from pathlib import Path

import make_test_packs as m

OUT = m.REPO / "crates/pad-sel/tests/fixtures/packs-batch"


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    m.OUT = OUT
    ours, our_pub = m.ensure_key("batch")
    other, other_pub = m.ensure_key("batchother")
    other_line = other_pub.splitlines()[1]
    mini = (m.REPO / "crates/pad-sel/tests/fixtures/wasm/minipack.wasm").read_bytes()
    sha = hashlib.sha256(mini).hexdigest()

    def files(tool: str) -> dict[str, bytes]:
        return {"app/pack.wasm": mini, "app/cat/CAT_A.json": b"{}", "app/cat/CAT_B.json": b"{}", f"data/tools/{tool}/tool.json": json.dumps({"id": tool}).encode()}

    def wasm(calls: list[str]) -> dict:
        return {"abi": 1, "sha256": sha, "calls": calls, "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"]}

    def pack(name: str, serial: int, tools: list[str], key: Path, **kw) -> None:
        m.build(name, serial, tools, key, pack_api=4, files=files(tools[0]), wasm=wasm(tools), **kw)

    pack("OLDALL", 1, ["echo", "cats", "trap"], ours)  # 옛 팩(옛 PARTS 의 대역)
    pack("OLDG", 1, ["echo", "cats", "loop"], ours)  # NEWA 가 loop 을 못 채우는 옛 팩
    pack("NEWA", 1, ["echo", "cats"], ours)
    pack("NEWB", 1, ["trap"], ours)
    pack("KEEP", 1, ["keep"], ours)
    pack("KEEP", 2, ["keep"], ours)  # 같은 이름의 높은 판 — 갈아 끼우기
    pack("OTHERALL", 1, ["echo", "cats", "trap"], other, claim=other_line)  # 서명한 쪽이 다른 새 팩
    pack("OTHERZ", 1, ["zed"], other, claim=other_line)
    pack("OTHERY", 1, ["why"], other, claim=other_line)
    (OUT / "batch.pub").write_bytes(our_pub.encode())
    (OUT / "batchother.pub").write_bytes(other_pub.encode())
    print(sorted(p.name for p in OUT.iterdir()))


if __name__ == "__main__":
    main()
