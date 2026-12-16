"""gen_third_party.py 시험 — 설치본에 들어가는 crate 고르기·전문 모으기 규칙(가짜 metadata)과 커밋된 THIRD_PARTY_NOTICES.txt 의 최신 여부.
    py -3 -m pytest scripts/test_gen_third_party.py
"""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gen_third_party as g  # noqa: E402


def pkg(pid, kind="lib", source="registry+x", folder=None, license="MIT"):
    return {"id": pid, "name": pid, "version": "1.0.0", "source": source, "license": license, "targets": [{"kind": [kind]}],
            "manifest_path": str((folder or Path(".")) / "Cargo.toml")}


def edge(pkg_id, kind=None):
    return {"pkg": pkg_id, "dep_kinds": [{"kind": kind, "target": None}]}


def fake_meta(folder=None):
    pkgs = [pkg("pad-desktop", "bin", None), pkg("pad-core", source=None), pkg("normal", folder=folder), pkg("buildonly"), pkg("devonly"),
            pkg("macro", "proc-macro"), pkg("macro-dep"), pkg("shared"), pkg("via-core")]
    nodes = {
        "pad-desktop": [edge("pad-core"), edge("normal"), edge("buildonly", "build"), edge("devonly", "dev"), edge("macro")],
        "pad-core": [edge("via-core")],
        "normal": [edge("shared")],
        "macro": [edge("macro-dep"), edge("shared")],   # 매크로 아래로만 닿는 crate 는 빠지고, 다른 길로도 닿는 crate 는 남는다
    }
    return {"packages": pkgs, "resolve": {"nodes": [{"id": p["id"], "deps": nodes.get(p["id"], [])} for p in pkgs]}}


def test_shipped_crates_follow_normal_edges_only_and_skip_proc_macros_and_own_crates():
    names = [p["name"] for p in g.shipped_crates(fake_meta())]
    assert names == ["normal", "shared", "via-core"]   # 자체 crate(source 없음)·build·dev·proc-macro·macro-dep 제외


def test_identical_license_texts_are_printed_once_with_all_owners():
    t = g.Texts()
    t.add("a 1.0.0", "MIT text\r\n")
    t.add("b 2.0.0", "MIT text\n")
    t.add("c 3.0.0", "other\n")
    out = t.render()
    assert out.count("MIT text") == 1 and "a 1.0.0, b 2.0.0" in out and "other" in out


def test_crate_without_a_license_file_fails_and_lists_it(tmp_path, monkeypatch):
    monkeypatch.setattr(g, "cargo_metadata", lambda target: fake_meta(tmp_path))   # tmp_path 에는 LICENSE 가 없다
    monkeypatch.setattr(g, "FALLBACK_DIR", tmp_path / "없음")
    with pytest.raises(SystemExit, match="normal 1.0.0"):
        g.build()


def test_license_name_matching():
    ok = ["LICENSE", "LICENSE-MIT", "LICENSE-APACHE", "license-mit", "COPYING", "NOTICE", "UNLICENSE", "LICENSE.md", "LICENCE"]
    bad = ["licensed.rs", "README.md", "Cargo.toml", "notices.rs"]
    assert all(g.LICENSE_NAME.match(n) for n in ok) and not any(g.LICENSE_NAME.match(n) for n in bad)


def test_committed_third_party_notices_are_up_to_date():
    # 의존성(Cargo.lock)·벤더 파일·엔진 고지가 바뀌었는데 고지 파일을 안 다시 만들었으면 여기서 걸린다
    assert g.main(["--check"]) == 0


def test_notices_cover_the_installed_crates_vendor_runtime_and_pack_wasm():
    text = g.OUT.read_text(encoding="utf-8")
    for needle in ("tauri 2.", "mathlive 0.111.4", "OFL-1.1", "prosemirror-model", "CPython", "OpenSSL", "Visual C++", "MPL-2.0 crate 는 고치지 않고", "SIL OPEN FONT LICENSE", "NLopt", "Powell", "Dieter Kraft", "Neither the name of the copyright holder",
                   "wasmi ", "ARM optimized-routines", "Copyright (c) 1999-2022, Arm Limited.", "UNICODE LICENSE V3", "WebView2Loader.dll"):
        assert needle in text, needle


def test_python_engine_notice_is_gone_and_the_numbering_matches_the_sections():
    """셀렉터 파이썬 엔진(CPython·numpy)은 설치본에서 빠졌으므로 그 고지도 없다(M8-S7). 공용 런타임 고지가 [3], 팩 wasm 이 [4]."""
    text = g.OUT.read_text(encoding="utf-8")
    assert not (g.ROOT / "scripts/notices/engine.txt").exists() and "OpenBLAS" not in text and "numpy-*.dist-info" not in text
    for head in ("[3] 파이썬 런타임 공용 고지", "[4] 선정기 팩 wasm", "[5] py-sympy", "[6] 라이선스 전문"):
        assert head in text, head
    assert "engine/runtime" not in text.replace("(engine/runtime/ 의 CPython·numpy)은 R0647 M8-S7 로 설치본에서 빠졌고", "")
