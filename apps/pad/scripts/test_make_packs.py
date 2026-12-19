"""make_packs.py 시험 — 서명은 가짜 실행기(subprocess.run 대체)가 흉내 낸다. 진짜 tauri signer 는 손으로 한 번 돌려 확인한다(보고서의 실측).
    py -3 -m pytest scripts/test_make_packs.py
"""
import base64
import gzip
import hashlib
import json
import subprocess
import sys
import tarfile
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import make_packs as mp  # noqa: E402

PUB_LINE = "RWTfakePublicKeyLine0123456789"
SIG_TEXT = "untrusted comment: signature from tauri secret key\nRUQfakesig\ntrusted comment: timestamp:1\nglobalsig\n"


class FakeSigner:
    """`tauri signer sign -f <키> <파일>` 흉내: <파일>.sig 에 minisign 글의 base64 를 쓴다. 호출을 기록한다."""

    def __init__(self, fail=False):
        self.calls, self.fail = [], fail

    def __call__(self, cmd, **kw):
        self.calls.append((cmd, kw))
        if self.fail:
            return subprocess.CompletedProcess(cmd, 1, stdout="", stderr="나쁜 키 암호")
        target = Path(cmd[-1])
        target.with_name(target.name + ".sig").write_text(base64.b64encode(SIG_TEXT.encode()).decode(), encoding="utf-8")
        return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")


def make_pack(root: Path, name: str, version="v1", extra_rows=None):
    """묶기 출력 모양의 팩 폴더(packs/<name>/{pack.json, app/…, data/tools/…}) 하나."""
    folder = root / "packs" / name
    files = {"app/pack.wasm": b"\0asm-fake", "app/mdesign/catalog/t/C.json": b"{}\n", "data/tools/t/tool.json": b'{"id": "t"}\n'}
    for rel, data in files.items():
        (folder / rel).parent.mkdir(parents=True, exist_ok=True)
        (folder / rel).write_bytes(data)
    rows = [{"path": p, "bytes": len(b), "sha256": hashlib.sha256(b).hexdigest()} for p, b in sorted(files.items())]
    meta = {"pack_format": 1, "name": name, "title": f"{name} 선정기", "maker": name, "version": version, "serial": 202611090100,
            "requires": {"pack_api": 4, "abi": 1}, "tools": ["t"], "catalogs": {},
            "wasm": {"abi": 1, "sha256": hashlib.sha256(files["app/pack.wasm"]).hexdigest(), "calls": ["t"]}, "files": [*rows, *(extra_rows or [])]}
    (folder / "pack.json").write_text(json.dumps(meta, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    return folder


@pytest.fixture
def env(tmp_path, monkeypatch):
    engine_out = tmp_path / "split"
    make_pack(engine_out, "THK")
    make_pack(engine_out, "NSK", "v2")
    key = tmp_path / "keys" / "test.key"
    key.parent.mkdir()
    key.write_text("secret", encoding="utf-8")
    pub_text = f"untrusted comment: minisign public key: ABCD\n{PUB_LINE}\n"
    key.with_name("test.key.pub").write_text(base64.b64encode(pub_text.encode()).decode(), encoding="utf-8")
    fake = FakeSigner()
    monkeypatch.setattr(mp.subprocess, "run", fake)
    return engine_out, key, fake, tmp_path


def read_odpack(path: Path):
    with tarfile.open(path) as tar:
        members = tar.getmembers()
        return members, {m.name: tar.extractfile(m).read() for m in members}


def test_pack_json_gets_signer_key_and_odpack_has_pack_json_minisig_then_regular_files_only(env):
    engine_out, key, fake, tmp = env
    result = mp.make_packs(engine_out, tmp / "out", key, ["tauri-fake"])
    assert [(r["name"], r["version"]) for r in result] == [("NSK", "v2"), ("THK", "v1")]
    members, data = read_odpack(tmp / "out" / "THK-v1.odpack")
    assert [m.name for m in members[:2]] == ["pack.json", "pack.json.minisig"]
    assert all(m.isreg() for m in members) and not any(m.isdir() or m.issym() or m.islnk() for m in members)   # 폴더·링크 항목 없음
    meta = json.loads(data["pack.json"])
    assert meta["signer_key"] == PUB_LINE and meta["name"] == "THK" and meta["requires"] == {"pack_api": 4, "abi": 1}
    assert [m.name for m in members[2:]] == [r["path"] for r in meta["files"]]
    assert data["pack.json.minisig"] == SIG_TEXT.encode()   # base64 껍질을 벗긴 minisign 글
    for r in meta["files"]:
        assert hashlib.sha256(data[r["path"]]).hexdigest() == r["sha256"]
    assert {(m.mtime, m.uid, m.gid, m.uname, m.gname) for m in members} == {(0, 0, 0, "", "")}
    assert (engine_out / "packs/THK/pack.json").read_text(encoding="utf-8").count("signer_key") == 0   # 입력 폴더는 안 바뀐다


def test_signing_command_is_tauri_signer_sign_on_the_exact_bytes_stored_in_the_pack(env):
    engine_out, key, fake, tmp = env
    mp.make_packs(engine_out, tmp / "out", key, ["node", "tauri.js"])
    cmd, kw = fake.calls[0]
    assert cmd[:5] == ["node", "tauri.js", "signer", "sign", "-f"] and cmd[5] == str(key) and Path(cmd[6]).name == "pack.json" and len(cmd) == 7
    assert kw["stdin"] is subprocess.DEVNULL   # 암호는 환경변수(TAURI_SIGNING_PRIVATE_KEY_PASSWORD)로만 받는다
    assert not list((tmp / "out").glob(".sign-*")) and sorted(p.name for p in (tmp / "out").iterdir()) == ["NSK-v2.odpack", "THK-v1.odpack"]


def test_same_input_and_same_signature_give_the_same_sha256(env):
    engine_out, key, fake, tmp = env
    a = mp.make_packs(engine_out, tmp / "o1", key, ["t"])
    b = mp.make_packs(engine_out, tmp / "o2", key, ["t"])
    assert [r["sha256"] for r in a] == [r["sha256"] for r in b]
    assert a[1]["sha256"] == hashlib.sha256((tmp / "o1" / "THK-v1.odpack").read_bytes()).hexdigest() and a[1]["bytes"] == (tmp / "o1" / "THK-v1.odpack").stat().st_size
    assert (tmp / "o1" / "THK-v1.odpack").read_bytes()[4:8] == b"\0\0\0\0"   # gzip 머리의 mtime 0


def test_output_or_key_inside_repo_is_refused_without_signing(env):
    engine_out, key, fake, tmp = env
    with pytest.raises(SystemExit, match="저장소 안"):
        mp.make_packs(engine_out, mp.PAD_ROOT.parents[1] / "out-x", key, ["t"])
    inner = mp.PAD_ROOT / "scripts" / "make_packs.py"
    with pytest.raises(SystemExit, match="저장소 안"):
        mp.make_packs(engine_out, tmp / "out", inner, ["t"])
    assert fake.calls == []


def test_existing_output_missing_key_or_pub_and_no_packs_are_refused(env):
    engine_out, key, fake, tmp = env
    (tmp / "out").mkdir()
    (tmp / "out" / "THK-v1.odpack").write_bytes(b"old")
    with pytest.raises(SystemExit, match="이미 있다"):
        mp.make_packs(engine_out, tmp / "out", key, ["t"])
    assert (tmp / "out" / "THK-v1.odpack").read_bytes() == b"old" and fake.calls == []
    with pytest.raises(SystemExit, match="비밀 키 파일이 없다"):
        mp.make_packs(engine_out, tmp / "o2", tmp / "없음.key", ["t"])
    key.with_name("test.key.pub").unlink()
    with pytest.raises(SystemExit, match="공개 키 파일이 없다"):
        mp.make_packs(engine_out, tmp / "o3", key, ["t"])
    with pytest.raises(SystemExit, match="팩이 없다"):
        mp.make_packs(tmp, tmp / "o4", key, ["t"])


def test_pack_folder_that_differs_from_pack_json_is_refused_before_signing(env):
    engine_out, key, fake, tmp = env
    (engine_out / "packs/THK/app/mdesign/catalog/t/C.json").write_bytes(b"{2}\n")   # 크기는 같고 내용만 다름
    with pytest.raises(SystemExit, match="pack.json 과 다르다"):
        mp.make_packs(engine_out, tmp / "out", key, ["t"])
    (engine_out / "packs/THK/app/mdesign/catalog/t/C.json").write_bytes(b"{}\n")
    (engine_out / "packs/THK/app/extra.json").write_bytes(b"")
    with pytest.raises(SystemExit, match="여분"):
        mp.make_packs(engine_out, tmp / "out", key, ["t"])
    assert fake.calls == [] and not (tmp / "out").exists()


def test_failed_signing_stops_with_the_reason(env, monkeypatch):
    engine_out, key, _, tmp = env
    monkeypatch.setattr(mp.subprocess, "run", FakeSigner(fail=True))
    with pytest.raises(SystemExit, match="서명 실패.*나쁜 키 암호"):
        mp.make_packs(engine_out, tmp / "out", key, ["t"])


def test_public_key_line_is_the_second_line_of_the_minisign_public_key(env):
    _, key, _, _ = env
    assert mp.public_key_line(key) == PUB_LINE


def test_gzip_stream_is_readable_and_unsafe_version_is_refused(env):
    engine_out, key, fake, tmp = env
    mp.make_packs(engine_out, tmp / "out", key, ["t"])
    with gzip.open(tmp / "out" / "NSK-v2.odpack") as f:
        assert f.read(9).startswith(b"pack.json")
    make_pack(engine_out, "BAD", "../v")
    with pytest.raises(SystemExit, match="name·version"):
        mp.make_packs(engine_out, tmp / "out2", key, ["t"])


def test_pack_with_other_pack_api_or_mismatched_wasm_is_refused_before_signing(env):
    """규약 번호가 이 패드(scripts/pack_api.json)와 다르거나 wasm.sha256 이 app/pack.wasm 행과 다른 묶음은 서명하지 않는다."""
    engine_out, key, fake, tmp = env
    meta_file = engine_out / "packs/THK/pack.json"
    good = meta_file.read_text(encoding="utf-8")
    meta = json.loads(good)
    meta["requires"]["pack_api"] = 3
    meta_file.write_text(json.dumps(meta), encoding="utf-8")
    with pytest.raises(SystemExit, match="pack_api 가 3"):
        mp.make_packs(engine_out, tmp / "out", key, ["t"])
    meta["requires"]["pack_api"] = 4
    meta["wasm"]["sha256"] = "0" * 64
    meta_file.write_text(json.dumps(meta), encoding="utf-8")
    with pytest.raises(SystemExit, match="wasm.sha256"):
        mp.make_packs(engine_out, tmp / "out", key, ["t"])
    assert fake.calls == [] and not (tmp / "out").exists()


def test_cli_accepts_bundle_and_the_old_engine_out_name(env, monkeypatch, capsys):
    engine_out, key, fake, tmp = env
    monkeypatch.setattr(mp, "parse_tauri_cli", lambda text: ["tauri-fake"])
    assert mp.main(["--bundle", str(engine_out), "--out", str(tmp / "o1"), "--key", str(key), "--tauri-cli", "x"]) == 0
    assert mp.main(["--engine-out", str(engine_out), "--out", str(tmp / "o2"), "--key", str(key), "--tauri-cli", "x"]) == 0
    assert json.loads(capsys.readouterr().out.split("]\n", 1)[1])[0]["name"] == "NSK"


def test_parse_tauri_cli_strips_quotes_from_paths_with_spaces(tmp_path):
    # 옛 build_installer 시험에서 옮김(R0748): 공백 있는 .js 경로를 따옴표로 감싸도 인자에 따옴표가 남지 않는다
    js = tmp_path / "a b" / "tauri.js"
    js.parent.mkdir()
    js.write_text("", encoding="utf-8")
    assert mp.parse_tauri_cli(f'{sys.executable} "{js}"')[1] == str(js)


def test_parse_tauri_cli_missing_executable_or_script_is_a_clear_error(tmp_path):
    with pytest.raises(SystemExit, match="실행 파일을 찾지 못했다"):
        mp.parse_tauri_cli('"C:/없는 곳/cargo-tauri.exe"')
    with pytest.raises(SystemExit, match="스크립트가 없다"):
        mp.parse_tauri_cli(f'{sys.executable} "{tmp_path / "없음.js"}"')


def test_regression_default_is_an_unsigned_pack_with_the_same_bytes_every_time(env):
    """서명은 필요 없다 — 키 없이 부르면 pack.json 이 첫 항목이고 서명 항목·signer_key 가 없다. 서명이 없으니 같은 입력은 바이트도 같다."""
    engine_out, _, fake, tmp = env
    a = mp.make_packs(engine_out, tmp / "o1")
    b = mp.make_packs(engine_out, tmp / "o2")
    assert [r["sha256"] for r in a] == [r["sha256"] for r in b] and fake.calls == []   # 서명 실행기는 부르지 않는다
    members, data = read_odpack(tmp / "o1" / "THK-v1.odpack")
    meta = json.loads(data["pack.json"])
    assert [m.name for m in members] == ["pack.json", *(r["path"] for r in meta["files"])]
    assert "signer_key" not in meta and "pack.json.minisig" not in data
    for r in meta["files"]:
        assert hashlib.sha256(data[r["path"]]).hexdigest() == r["sha256"]


def test_edge_unsigned_still_refuses_a_folder_that_differs_from_pack_json_and_a_repo_output(env):
    engine_out, _, fake, tmp = env
    (engine_out / "packs/THK/app/extra.json").write_bytes(b"")
    with pytest.raises(SystemExit, match="여분"):
        mp.make_packs(engine_out, tmp / "o1")
    with pytest.raises(SystemExit, match="저장소 안"):
        mp.make_packs(engine_out, mp.PAD_ROOT.parents[1] / "out-x")
    assert not (tmp / "o1").exists()


def test_edge_signing_without_a_tauri_cli_is_refused_and_the_cli_needs_no_key(env, capsys):
    engine_out, key, _, tmp = env
    with pytest.raises(SystemExit, match="tauri-cli"):
        mp.make_packs(engine_out, tmp / "o1", key)
    assert mp.main(["--bundle", str(engine_out), "--out", str(tmp / "o2")]) == 0   # 키·tauri-cli 인자 없이 서명 없는 팩
    assert sorted(p.name for p in (tmp / "o2").iterdir()) == ["NSK-v2.odpack", "THK-v1.odpack"]
