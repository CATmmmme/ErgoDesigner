"""make_test_packs.py 시험 — 키가 저장소 밖에 있고 팩과 공개 키가 늘 한 벌인지. 서명은 가짜 실행기가 흉내 낸다.
    py -3 -m pytest scripts/test_make_test_packs.py
"""
import base64
import io
import json
import subprocess
import sys
import tarfile
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_test_packs as mtp  # noqa: E402

OTHER_KEY = {"BOOKP-s1", "ROTHER-s1", "TESTA-s300", "TESTP-s1", "TESTU-s1"}
# 서명이 필요 없다: 서명 없는 팩은 둘째 항목이 없고 pack.json 에 공개 키도 밝히지 않는다.
UNSIGNED = {"NOSIGA-s50", "NOSIGA-s100", "NOSIGA-s200", "TESTA-s400", "UNSA-s1", "UNSB-s1", "UNEW-s1", "RNEWU-s1"}


def key_id(minisign_text: str) -> str:
    """minisign 글(서명·공개 키) 둘째 줄의 키 번호 8바이트."""
    return base64.b64decode(minisign_text.splitlines()[1])[2:10].hex()


def fake_tauri(cmd, **_):
    """`signer generate`·`signer sign` 흉내: 공개 키·서명 글에 키 파일 내용을 적는다."""
    target = Path(cmd[-1])
    if "generate" in cmd:
        target.write_text(f"비밀 {target}", encoding="utf-8")
        text, suffix = f"untrusted comment: {target.name}\n{target.stem}-{target.parent.name}\n", ".pub"
    else:
        key = Path(cmd[-2])
        text, suffix = f"untrusted comment: s\n{key.stem}-{key.parent.name}\n", ".sig"
    target.with_name(target.name + suffix).write_text(base64.b64encode(text.encode()).decode(), encoding="utf-8")
    return subprocess.CompletedProcess(cmd, 0)


@pytest.fixture
def run(tmp_path, monkeypatch):
    monkeypatch.setattr(mtp, "OUT", tmp_path / "packs")
    monkeypatch.setattr(mtp.subprocess, "run", fake_tauri)

    def go(keys: str, *args: str) -> dict[str, bytes]:
        monkeypatch.setattr(mtp, "KEYS", tmp_path / keys)
        monkeypatch.setattr(sys, "argv", ["make_test_packs.py", *args])
        mtp.main()
        return {p.name: p.read_bytes() for p in mtp.OUT.iterdir()}

    return go


def test_regression_a_new_key_rebuilds_every_pack_even_for_one_group(run):
    first = run("k1")
    assert not [n for n in first if n.endswith(".key")] and "BOOKT-s1.odpack" in first   # 비밀 키는 팩 폴더에 없고, 인자 없이 부르면 교재 팩도 만든다
    again = run("k2", "wasm")
    # 서명 없는 팩은 키와 상관없어 바이트가 그대로다(서명한 팩만 새 키로 다시 서명된다).
    assert set(again) == set(first) and not [n for n in first if again[n] == first[n] and n.removesuffix(".odpack") not in UNSIGNED]


def test_edge_a_key_folder_inside_the_repo_and_an_unknown_group_are_refused(run):
    with pytest.raises(SystemExit, match="저장소 안"):
        run(str(mtp.REPO / "keys"))
    with pytest.raises(SystemExit, match="모르는 묶음"):
        run("k1", "wsam")


def test_golden_every_committed_pack_names_the_key_the_tests_expect():
    pubs = {stem: key_id((mtp.OUT / f"{stem}.pub").read_text(encoding="utf-8")) for stem in mtp.STEMS}
    packs = sorted(mtp.OUT.glob("*.odpack"))
    assert len(packs) == 44
    for pack in packs:
        with tarfile.open(fileobj=io.BytesIO(pack.read_bytes()), mode="r:gz") as tar:
            names = tar.getnames()
            if pack.stem in UNSIGNED:
                assert names[0] == "pack.json" and "pack.json.minisig" not in names, pack.name
                assert "signer_key" not in json.loads(tar.extractfile("pack.json").read()), pack.name
                continue
            signed = key_id(tar.extractfile("pack.json.minisig").read().decode())
        assert signed == pubs["other" if pack.stem in OTHER_KEY else "third" if pack.stem == "TESTQ-s1" else "test"], pack.name
