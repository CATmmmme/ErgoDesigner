"""bundle_selector.py 시험(M8-S6, R0716 ①-C 팩 구성 packs.json): git 가장자리, 팩 구성 읽기, wasm 받기·대조, 팩 소개↔tool.json 대조, 자료 글로브, ABI 지문, 장면·그림 모으기, 가짜 셀렉터 사본으로 묶기 전체.
    py -3 -m pytest scripts/test_bundle_selector.py
진짜 셀렉터(ErgoPacks 의 packs/)·wasm 으로 묶기(wasm 은 미리 만든 폴더)는 환경변수가 있을 때만 돈다 — packs/ 에 커밋하지 않은 변경이 없어야 한다:
    PAD_PACK_WASM_DIR=<만든 wasm 폴더> python3 -m pytest scripts/test_bundle_selector.py -k real_bundle
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bundle_selector as bs  # noqa: E402


def make_repo(root: Path) -> str:
    def run(*args):
        return subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@t", *args], check=True, capture_output=True, text=True).stdout.strip()

    root.mkdir()
    run("init", "-q")
    (root / "tools").mkdir()
    (root / "tools" / "tracked.py").write_text("x = 1\n", encoding="utf-8")
    run("add", ".")
    run("commit", "-q", "-m", "c")
    return run("rev-parse", "HEAD")


def test_untracked_tool_module_is_warned_and_not_exported(tmp_path):
    repo = tmp_path / "repo"
    commit = make_repo(repo)
    (repo / "tools" / "dev_only.py").write_text("raise SystemExit('실행되면 안 됨')\n", encoding="utf-8")
    (repo / "tools" / "tracked.py").write_text("x = 2  # 커밋 뒤 수정\n", encoding="utf-8")
    assert bs.untracked_files(repo) == ["tools/dev_only.py"]
    dest = tmp_path / "tree"
    bs.export_commit(repo, commit, dest)
    assert sorted(p.name for p in (dest / "tools").iterdir()) == ["tracked.py"]
    assert (dest / "tools" / "tracked.py").read_text(encoding="utf-8") == "x = 1\n"   # 작업 폴더가 아니라 커밋의 내용


def test_a_selector_in_a_subfolder_is_exported_alone_and_app_tags_do_not_name_the_pack(tmp_path):
    repo = tmp_path / "repo"
    make_repo(repo)

    def run(*args):
        subprocess.run(["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=t@t", *args], check=True, capture_output=True)

    (repo / "packs/rust").mkdir(parents=True)
    (repo / "packs/rust/a.rs").write_text("a", encoding="utf-8")
    (repo / ".gitattributes").write_text("/packs export-ignore\n", encoding="utf-8")   # 공개 사본에서 빼는 표시가 묶기를 비우지 않는다
    run("add", ".")
    run("commit", "-q", "-m", "packs")
    run("tag", "designer-v9")
    (repo / "tools/tracked.py").write_text("x = 3\n", encoding="utf-8")   # packs/ 밖의 변경은 묶기와 상관없다
    (repo / "tools/new.py").write_text("", encoding="utf-8")
    info = bs.checkout_info(repo / "packs", "HEAD")
    assert info["tag"] is None and info["describe"] == info["commit"][:12] and bs.untracked_files(repo / "packs") == []
    dest = tmp_path / "tree"
    bs.export_commit(repo / "packs", info["commit"], dest)
    assert [p.relative_to(dest).as_posix() for p in dest.rglob("*") if p.is_file()] == ["rust/a.rs"]
    (repo / "packs/rust/a.rs").write_text("b", encoding="utf-8")
    with pytest.raises(SystemExit, match="커밋하지 않은 변경"):
        bs.checkout_info(repo / "packs", "HEAD")


# ---- 팩 구성(packs.json) ----

#: 셀렉터 `webapp/tools/packs.json` 과 같은 모양의 시험용 구성(부품 = 제조사 셋, 설계북 = 공용 + 편람, 안내 표에 싣지 않는 MAKERX).
FAKE_PACKS = {"packs": [
    {"name": "PARTS", "title": "부품", "crate": "pack-parts", "makers": ["THK", "NSK", "MISUMI"], "replaces": ["THK", "NSK", "MISUMI"], "limits": {"max_memory_mib": 128}},
    {"name": "BOOK", "title": "설계북", "crate": "pack-designbook", "makers": ["공용", "HANDBOOK"], "replaces": ["HANDBOOK"]},
    {"name": "MAKERX", "title": "MAKERX", "crate": "pack-makerx", "makers": ["MAKERX"], "private": True},
    {"name": "CYL", "title": "실린더 설계", "crate": "pack-cyl", "makers": ["CYL"], "tool_limits": {"t_cyl": {"max_fuel": 300_000_000_000}}},
]}
#: 팩 → 도구(도구 이름 = t_<소문자 maker>, 공용은 t_book) · 도구 → maker.
PACK_TOOLS = {"PARTS": ["t_thk", "t_nsk", "t_misumi"], "BOOK": ["t_book", "t_handbook"], "MAKERX": ["t_makerx"], "CYL": ["t_cyl"]}
MAKER_OF = {"t_thk": "THK", "t_nsk": "NSK", "t_misumi": "MISUMI", "t_book": "공용", "t_handbook": "HANDBOOK", "t_makerx": "MAKERX", "t_cyl": "CYL"}
PACK_NAMES = [*(p["name"] for p in FAKE_PACKS["packs"]), "MYSEL"]   # 내 선정기는 묶음기가 끝에 더한다


def write_packs(tree: Path, data=FAKE_PACKS) -> None:
    (tree / "webapp/tools").mkdir(parents=True, exist_ok=True)
    (tree / bs.PACKS_FILE).write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")


@pytest.fixture
def packs(tmp_path):
    write_packs(tmp_path / "packs_tree")
    return bs.read_packs(tmp_path / "packs_tree")


def test_read_packs_reads_names_wasm_files_makers_replaces_and_limits_in_file_order(packs):
    assert [p["name"] for p in packs] == PACK_NAMES
    parts, book, makerx, cyl, mysel = packs
    assert mysel == bs.MYSEL_PACK
    assert (parts["title"], parts["wasm"], parts["makers"], parts["replaces"], parts["limits"]) == ("부품", "pack_parts.wasm", ["THK", "NSK", "MISUMI"], ["THK", "NSK", "MISUMI"], {"max_memory_mib": 128})
    assert (book["wasm"], book["replaces"], book["limits"]) == ("pack_designbook.wasm", ["HANDBOOK"], {}) and (makerx["wasm"], makerx["replaces"]) == ("pack_makerx.wasm", []) and (cyl["title"], cyl["wasm"], cyl["makers"], cyl["replaces"]) == ("실린더 설계", "pack_cyl.wasm", ["CYL"], [])   # 없는 키는 빈 값


def with_row(**change) -> dict:
    rows = [dict(r) for r in FAKE_PACKS["packs"]]
    rows[1] = {**rows[1], **change}
    return {"packs": rows}


@pytest.mark.parametrize("data, why", [
    ({"packs": []}, "팩이 하나도 없다"),
    ([1], "맨 위가"),
    ({"packs": [3]}, "객체가 아니다"),
    (with_row(name="한글"), "name 이 팩 이름으로 쓸 수 없다"),
    (with_row(name="parts"), "이름이 겹친다"),
    (with_row(title=" "), "title 이 없다"),
    (with_row(crate="parts"), "crate 가 `pack-<이름>` 꼴이 아니다"),
    (with_row(crate="pack-parts"), "같은 wasm"),
    (with_row(makers=[]), "makers 가 비었거나"),
    (with_row(makers=["공용", "공용"]), "makers 가 비었거나"),
    (with_row(makers=["공용", "THK"]), "maker 'THK' 가 두 팩"),
    (with_row(replaces="HANDBOOK"), "replaces 가 올바르지 않다"),
    (with_row(replaces=["a/b"]), "replaces 가 올바르지 않다"),
    (with_row(replaces=["X", "x"]), "replaces 가 올바르지 않다"),
    (with_row(replaces=[f"X{i}" for i in range(bs.MAX_REPLACES + 1)]), "replaces 가 올바르지 않다"),
    (with_row(replaces=["MAKERX"]), "지금 있는 팩 이름이다"),
    (with_row(private="true"), "private 는"),
    (with_row(limits={"max_memory": 1}), "limits 가 올바르지 않다"),
    (with_row(limits={"max_memory_mib": 0}), "limits 가 올바르지 않다"),
    (with_row(limits={"max_memory_mib": True}), "limits 가 올바르지 않다"),
    (with_row(tool_limits=[]), "tool_limits 가 올바르지 않다"),
    (with_row(tool_limits={"t_x": 5}), "tool_limits 가 올바르지 않다"),
    (with_row(tool_limits={"t_x": {"max_fuel": 0}}), "tool_limits 가 올바르지 않다"),
    (with_row(tool_limits={"t_x": {"max_fuel": True}}), "tool_limits 가 올바르지 않다"),
    (with_row(tool_limits={"t_x": {"max_fuel": bs.MAX_TOOL_FUEL + 1}}), "tool_limits 가 올바르지 않다"),
    (with_row(tool_limits={"t_x": {"max_fuel": 5, "max_memory_mib": 9}}), "tool_limits 가 올바르지 않다"),
])
def test_read_packs_refuses_a_broken_or_overlapping_layout(tmp_path, data, why):
    write_packs(tmp_path, data)
    with pytest.raises(SystemExit, match=why):
        bs.read_packs(tmp_path)


def test_read_packs_fails_on_a_missing_or_non_json_file(tmp_path):
    with pytest.raises(SystemExit, match="packs.json 가 없다"):
        bs.read_packs(tmp_path)
    (tmp_path / "webapp/tools").mkdir(parents=True)
    (tmp_path / bs.PACKS_FILE).write_text("{ nope", encoding="utf-8")
    with pytest.raises(SystemExit, match="JSON 이 아니다"):
        bs.read_packs(tmp_path)


# ---- 도구의 팩 ----

def test_tool_pack_maps_each_maker_to_its_pack_and_no_maker_to_builtin_and_refuses_an_unlisted_maker(packs):
    assert [bs.tool_pack(m, packs) for m in ("THK", "NSK", "MISUMI", "공용", "HANDBOOK", "MAKERX")] == ["PARTS", "PARTS", "PARTS", "BOOK", "BOOK", "MAKERX"]
    assert bs.tool_pack(None, packs) is None
    for bad in ("MINI", "", "thk"):
        with pytest.raises(SystemExit, match="어느 팩에도 없다"):
            bs.tool_pack(bad, packs)


def write_tool(tree: Path, stem: str, spec: dict) -> None:
    (tree / "webapp/tools" / stem).mkdir(parents=True, exist_ok=True)
    (tree / "webapp/tools" / stem / "tool.json").write_text(json.dumps(spec, ensure_ascii=False), encoding="utf-8")


def test_read_tool_specs_uses_web_id_then_id_and_requires_builtin_for_makerless_tools(tmp_path, packs):
    write_tool(tmp_path, "ballscrew", {"id": "ball", "maker": "THK"})
    write_tool(tmp_path, "makerx_guide", {"id": "makerx_guide", "web_id": "mx08", "maker": "MAKERX"})
    write_tool(tmp_path, "mathbook", {"id": "mathbook", "maker": "공용"})
    write_tool(tmp_path, "nodeflow", {"id": "nodeflow"})
    write_tool(tmp_path, "designbook", {"id": "designbook", "maker": "HANDBOOK"})
    specs = bs.read_tool_specs(tmp_path, packs)
    assert {k: (v["name"], v["pack"]) for k, v in specs.items()} == {"ballscrew": ("ball", "PARTS"), "makerx_guide": ("mx08", "MAKERX"), "designbook": ("designbook", "BOOK"),
                                                                       "mathbook": ("mathbook", "BOOK"), "nodeflow": ("nodeflow", None)}
    write_tool(tmp_path, "stray", {"id": "stray"})
    with pytest.raises(SystemExit, match="stray.*maker 가 없는데"):
        bs.read_tool_specs(tmp_path, packs)
    (tmp_path / "webapp/tools/stray/tool.json").write_text(json.dumps({"id": "stray", "maker": "NOPE"}), encoding="utf-8")
    with pytest.raises(SystemExit, match="'NOPE' 가 .*어느 팩에도 없다"):
        bs.read_tool_specs(tmp_path, packs)


def spec_of(name, pack):
    return {"name": name, "pack": pack}


def test_check_tools_match_passes_and_lists_every_difference():
    specs = {"a": spec_of("a", "PARTS"), "b": spec_of("b", "PARTS"), "c": spec_of("c", "BOOK"), "nodeflow": spec_of("nodeflow", None)}
    infos = {"PARTS": {"tools": ["a", "a:candidates", "b"]}, "BOOK": {"tools": ["c"]}}
    assert bs.check_tools_match(specs, infos) == {"PARTS": ["a", "b"], "BOOK": ["c"]}   # ':candidates' 는 같은 도구
    with pytest.raises(SystemExit, match=r"PARTS: wasm 에만 \['z'\] · tool.json 에만 \['b'\].*BOOK: wasm 에만 \[\] · tool.json 에만 \['c'\]"):
        bs.check_tools_match(specs, {"PARTS": {"tools": ["a", "z"]}, "BOOK": {"tools": []}})
    with pytest.raises(SystemExit, match="팩 MAKERX 에 wasm 이 없다"):
        bs.check_tools_match({**specs, "p": spec_of("p", "MAKERX")}, infos)


# ---- 팩 소개 읽기 ----

def test_read_pack_info_parses_the_host_example_output_and_reports_a_pack_that_could_not_be_read(tmp_path):
    fake = tmp_path / "info.py"
    fake.write_text('import json, sys\nprint(json.dumps([{"file": f, "info": {"abi": 1, "tools": [f[-6:]]}} if "bad" not in f else {"file": f, "error": "깨진 wasm"} for f in sys.argv[1:]]))\n', encoding="utf-8")
    cmd = [sys.executable, str(fake)]
    got = bs.read_pack_info({"THK": Path("x_thk.wasm"), "NSK": Path("y_nsk.wasm")}, cmd)
    assert got == {"THK": {"abi": 1, "tools": ["k.wasm"]}, "NSK": {"abi": 1, "tools": ["k.wasm"]}}
    with pytest.raises(SystemExit, match="NSK: 팩 소개를 읽지 못했다 — 깨진 wasm"):
        bs.read_pack_info({"THK": Path("x_thk.wasm"), "NSK": Path("bad_nsk.wasm")}, cmd)
    with pytest.raises(SystemExit, match="JSON 이 아니다"):
        bs.read_pack_info({"THK": Path("x")}, [sys.executable, "-c", "print('nope')"])


def test_default_info_cmd_uses_the_environment_override_and_enables_wasmtime(monkeypatch):
    monkeypatch.delenv("PAD_WASM_INFO", raising=False)
    cmd = bs.default_info_cmd()
    assert "--features" in cmd and cmd[cmd.index("--features") + 1] == "wasmtime" and "wasm_info" in cmd
    monkeypatch.setenv("PAD_WASM_INFO", "my-info --flag")
    assert bs.default_info_cmd() == ["my-info", "--flag"]


# ---- wasm 받기·sha256 목록 ----

ALL_WASM = ["pack_parts.wasm", "pack_designbook.wasm", "pack_makerx.wasm", "pack_cyl.wasm", "pack_mysel.wasm"]
SUMS = "\n".join(f"{hashlib.sha256(n.encode()).hexdigest()}  wasm/{n}" for n in ALL_WASM) + "\n" + "9f" + "0" * 62 + "  pack-host/x.rlib\n"


def make_wasm_dir(root: Path) -> Path:
    root.mkdir()
    for n in ALL_WASM:
        (root / n).write_bytes(n.encode())   # sha256 목록은 같은 글자의 해시
    return root


def test_read_sums_keeps_only_wasm_lines_by_file_name(tmp_path):
    f = tmp_path / "SHA256SUMS"
    f.write_text(SUMS, encoding="utf-8")
    got = bs.read_sums(f)
    assert set(got) == set(ALL_WASM) and got["pack_parts.wasm"] == hashlib.sha256(b"pack_parts.wasm").hexdigest()
    f.write_text("not a sums file\n", encoding="utf-8")
    with pytest.raises(SystemExit, match="wasm 줄이 없다"):
        bs.read_sums(f)


def test_collect_wasm_checks_every_file_against_the_list_and_names_all_mismatches(tmp_path, packs):
    d = make_wasm_dir(tmp_path / "wasm")
    sums = tmp_path / "SHA256SUMS"
    sums.write_text(SUMS, encoding="utf-8")
    got = bs.collect_wasm(d, bs.read_sums(sums), packs)
    assert list(got) == PACK_NAMES and got["BOOK"] == d / "pack_designbook.wasm"
    assert bs.collect_wasm(d, None, packs)   # 목록이 없으면 대조만 건너뛴다(main 이 경고한다)
    short = {k: v for k, v in bs.read_sums(sums).items() if k != "pack_makerx.wasm"}
    with pytest.raises(SystemExit, match="pack_makerx.wasm: sha256 목록에 없음"):
        bs.collect_wasm(d, short, packs)
    (d / "pack_parts.wasm").write_bytes(b"changed")
    (d / "pack_mysel.wasm").write_bytes(b"changed too")
    with pytest.raises(SystemExit, match="pack_parts.wasm: 목록.*pack_mysel.wasm: 목록"):
        bs.collect_wasm(d, bs.read_sums(sums), packs)
    (d / "pack_designbook.wasm").rename(d / "moved.bin")
    with pytest.raises(SystemExit, match="wasm 폴더에 없다: pack_designbook.wasm"):
        bs.collect_wasm(d, None, packs)


def test_find_sums_prefers_the_given_file_then_the_parent_then_the_wasm_folder(tmp_path):
    wasm = tmp_path / "out" / "wasm"
    wasm.mkdir(parents=True)
    assert bs.find_sums(wasm, None) is None
    (wasm / "SHA256SUMS").write_text("x", encoding="utf-8")
    assert bs.find_sums(wasm, None) == wasm / "SHA256SUMS"
    (tmp_path / "out" / "SHA256SUMS").write_text("x", encoding="utf-8")
    assert bs.find_sums(wasm, None) == tmp_path / "out" / "SHA256SUMS"
    assert bs.find_sums(wasm, Path("given")) == Path("given")


# ---- 자료 글로브 ----

def test_expand_glob_follows_the_host_rules(tmp_path):
    for rel in ("cat/B.json", "cat/A.json", "cat/readme.txt", "cat/sub/C.json", "one/X.json"):
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text("{}", encoding="utf-8")
    assert bs.expand_glob(tmp_path, "cat/*.json") == ["cat/A.json", "cat/B.json"]   # 이름 순·같은 확장자만·하위 폴더 제외
    assert bs.expand_glob(tmp_path, "one/X.json") == ["one/X.json"]   # `*` 없으면 파일 하나
    for bad, why in (("nope/*.json", "아무 파일도"), ("cat/*.csv", "아무 파일도"), ("cat/A*.json", "모양이 이상"), ("*.json", "모양이 이상"), ("cat/*", "모양이 이상"), ("one/Y.json", "자료 파일이 없다")):
        with pytest.raises(SystemExit, match=why):
            bs.expand_glob(tmp_path, bad)


def test_pack_data_files_adds_catalog_files_under_the_maker_folder_and_refuses_overlaps_and_missing_files(tmp_path):
    for rel in ("mdesign/catalog/NSK/DGBB_models.json", "mdesign/catalog/NSK/SRB_models.json", "mdesign/lib/a.json", "mdesign/lib/b.json"):
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text("{}", encoding="utf-8")
    paths, cat_dir, names = bs.pack_data_files(tmp_path, {"data_globs": ["mdesign/lib/*.json"], "catalog_files": ["DGBB_models", "SRB_models"]}, "NSK")
    assert paths == ["mdesign/lib/a.json", "mdesign/lib/b.json", "mdesign/catalog/NSK/DGBB_models.json", "mdesign/catalog/NSK/SRB_models.json"]
    assert cat_dir == "mdesign/catalog/NSK" and names == ["DGBB_models", "SRB_models"]
    assert bs.pack_data_files(tmp_path, {"data_globs": ["mdesign/lib/*.json"]}, "THK") == (["mdesign/lib/a.json", "mdesign/lib/b.json"], None, [])
    assert bs.pack_data_files(tmp_path, {"data_globs": ["mdesign/lib/*.json"]}, None)[1] is None   # maker 여럿(합친 팩)이어도 글로브만이면 된다
    with pytest.raises(SystemExit, match="maker 가 하나인 팩만"):
        bs.pack_data_files(tmp_path, {"catalog_files": ["DGBB_models"]}, None)
    with pytest.raises(SystemExit, match="카탈로그 파일이 없다"):
        bs.pack_data_files(tmp_path, {"catalog_files": ["TRB_models"]}, "NSK")
    with pytest.raises(SystemExit, match="겹친다"):
        bs.pack_data_files(tmp_path, {"data_globs": ["mdesign/catalog/NSK/*.json"], "catalog_files": ["DGBB_models"]}, "NSK")


# ---- ABI 지문 ----

#: 같은 입력(abi.rs 글자 "ABI\n" 와 ABI_VERSION 1)에서 손으로 계산한 값 — 지문 식이 바뀌면 이 시험이 먼저 깨진다.
ABI_BODY = hashlib.sha256(b"ABI\n").hexdigest()
ABI_VECTOR = hashlib.sha256(f"pack-core/src/abi.rs {ABI_BODY}\nABI_VERSION 1".encode()).hexdigest()


def test_abi_api_sha256_test_vector_ignores_line_endings_and_follows_the_version():
    assert bs.abi_api_sha256(b"ABI\n", 1) == ABI_VECTOR
    assert bs.abi_api_sha256(b"ABI\r\n", 1) == ABI_VECTOR   # 줄끝 CRLF 는 LF 로 맞춰 센다(윈도 체크아웃도 같은 값)
    assert bs.abi_api_sha256(b"ABI2\n", 1) != ABI_VECTOR and bs.abi_api_sha256(b"ABI\n", 2) != ABI_VECTOR


def test_abi_version_reads_the_constant_and_fails_without_it():
    assert bs.abi_version("//! 문서\npub const ABI_VERSION: u32 = 7;\n") == 7
    with pytest.raises(SystemExit, match="ABI_VERSION"):
        bs.abi_version("pub const OTHER: u32 = 7;\n")


def write_api(tmp_path, number, sha):
    f = tmp_path / "pack_api.json"
    f.write_text(json.dumps({"pack_api": number, "abi_api_sha256": sha}), encoding="utf-8")
    return f


def test_pack_api_check_passes_on_same_fingerprint_and_fails_when_fingerprint_changed_with_same_number(tmp_path):
    assert bs.check_pack_api("abc", write_api(tmp_path, 4, "abc")) == 4
    with pytest.raises(SystemExit, match="ABI 가 바뀜 — pack_api 를 올리고 지문을 새로 적으세요"):
        bs.check_pack_api("changed", write_api(tmp_path, 4, "abc"))   # 번호는 그대로인데 ABI 파일이 바뀜


def test_repo_pack_api_file_is_pack_api_4_with_a_sha256():
    spec = json.loads(bs.PACK_API_FILE.read_text(encoding="utf-8"))
    assert spec["pack_api"] == 4   # wasm 팩 규약(M8-S6) — 올릴 때는 지문과 패드 호스트(pad-sel pack.rs PACK_API)를 같이 올린다
    assert len(spec["abi_api_sha256"]) == 64 and set(spec["abi_api_sha256"]) <= set("0123456789abcdef") and "engine_api_sha256" not in spec


def test_tree_abi_requires_the_pack_core_files(tmp_path):
    with pytest.raises(SystemExit, match="abi.rs 가 없다"):
        bs.tree_abi(tmp_path)
    for rel, text in ((bs.ABI_RS, "ABI\n"), (bs.ABI_LIB, "pub const ABI_VERSION: u32 = 1;\n")):
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(text, encoding="utf-8")
    assert bs.tree_abi(tmp_path) == (1, ABI_VECTOR)


# ---- 3D 도식 장면 파일 ----

SPEC = {"scene": {"path": "scene/tools/t/a.json", "by_input": [{"model": {"X": "scene/tools/t/b.json"}}], "note": "scene/readme.md"},
        "options": [{"scene": "scene/tools/t/c.json"}], "other": "my/scene/d.json", "n": 1}


def test_scene_refs_finds_every_scene_json_string_anywhere_in_tool_json():
    assert bs.scene_refs(SPEC) == ["scene/tools/t/a.json", "scene/tools/t/b.json", "scene/tools/t/c.json"]
    assert bs.scene_refs({"scene": None}) == []


def test_scene_sources_includes_every_referenced_file_and_fails_on_a_missing_one(tmp_path):
    for name in "abc":
        (tmp_path / f"scene/tools/t/{name}.json").parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / f"scene/tools/t/{name}.json").write_text("{}", encoding="utf-8")
    got = bs.scene_sources(tmp_path, SPEC, "t")
    assert sorted(got) == ["scene/tools/t/a.json", "scene/tools/t/b.json", "scene/tools/t/c.json"] and all(p.is_file() for p in got.values())
    (tmp_path / "scene/tools/t/b.json").unlink()
    with pytest.raises(SystemExit, match="장면 파일이 없다.*b.json"):
        bs.scene_sources(tmp_path, SPEC, "t")


def make_link(link: Path, target: Path) -> None:
    """디렉터리 링크: 심볼릭 링크가 안 되면 Windows 정션. 둘 다 안 되면 시험을 건너뛴다."""
    try:
        os.symlink(target, link, target_is_directory=True)
    except (OSError, NotImplementedError):
        done = subprocess.run(["cmd", "/c", "mklink", "/J", str(link), str(target)], capture_output=True) if os.name == "nt" else None
        if done is None or done.returncode:
            pytest.skip("이 환경은 디렉터리 링크를 만들 수 없다")


def drop_link(link: Path) -> None:
    """연결만 뗀다(대상은 건드리지 않는다)."""
    if os.name == "nt":
        subprocess.run(["cmd", "/c", "rmdir", str(link)], capture_output=True)
    else:
        link.unlink()


def test_scene_sources_rejects_a_link_that_leaves_webapp_scene(tmp_path):
    web, outside = tmp_path / "webapp", tmp_path / "outside"
    (web / "scene").mkdir(parents=True)
    outside.mkdir()
    (outside / "x.json").write_text('"external"', encoding="utf-8")
    link = web / "scene" / "escape"
    make_link(link, outside)
    try:
        with pytest.raises(SystemExit, match="scene/ 밖"):
            bs.scene_sources(web, {"scene": {"path": "scene/escape/x.json"}}, "t")
    finally:
        drop_link(link)
    assert (outside / "x.json").is_file()


def test_scene_sources_rejects_a_scene_over_the_size_cap(tmp_path):
    f = tmp_path / "scene" / "big.json"
    f.parent.mkdir()
    f.write_bytes(b" " * (bs.MAX_SCENE_BYTES + 1))
    with pytest.raises(SystemExit, match="너무 크다"):
        bs.scene_sources(tmp_path, {"scene": {"path": "scene/big.json"}}, "t")
    f.write_bytes(b" " * bs.MAX_SCENE_BYTES)
    assert bs.scene_sources(tmp_path, {"scene": {"path": "scene/big.json"}}, "t")


def test_scene_sources_rejects_unsafe_paths(tmp_path):
    for bad in ("scene/../x.json", "scene//x.json", "scene/a\\b.json", "scene/c:/x.json"):
        with pytest.raises(SystemExit, match="안전하지 않다"):
            bs.scene_sources(tmp_path, {"scene": {"path": bad}}, "t")


# ---- 계산 도구 구조 그림(R-toolfigs): 도구의 정적 자료 data/tools/<도구>/figure.json ----

#: 선정기 볼나사 구조 그림(우리가 그린 그림) — 제목·캡션·svg 는 선정기 mdesign/tools/ballscrew/figures 그대로, 묶은 꼴(figure.json)로 둔 것.
FIG_FIXTURE = Path(__file__).resolve().parents[1] / "crates/pad-app/tests/fixtures/toolfig/ballscrew_figure.json"


def put_figures(tree: Path, stem: str, figures: list[dict], svgs: dict[str, str]) -> None:
    folder = tree / "mdesign/tools" / stem / "figures"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "figures.json").write_text(json.dumps({"figures": figures}, ensure_ascii=False), encoding="utf-8")
    for name, text in svgs.items():
        (folder / name).write_text(text, encoding="utf-8")


def ballscrew_tree(tmp_path: Path) -> tuple[Path, dict]:
    fig = json.loads(FIG_FIXTURE.read_text(encoding="utf-8"))
    put_figures(tmp_path, "ballscrew", [{"id": fig["id"], "kind": "structure", "title": fig["title"], "caption": fig["caption"], "labels": ["x"]}], {f"{fig['id']}.svg": fig["svg"]})
    return tmp_path, fig


def test_figure_sources_makes_one_file_from_the_first_figure_and_skips_book_and_tools_without_figures(tmp_path):
    tree, fig = ballscrew_tree(tmp_path)
    put_figures(tree, "matbook", [{"id": "m", "title": "t", "caption": "c"}], {"m.svg": "<svg/>"})   # 편람(BOOK)은 카드 그림 길 그대로 — 쓰지 않는다
    got = bs.figure_sources(tree, {"ballscrew": "THK", "matbook": "BOOK", "lmguide": "THK", "nodeflow": None})
    assert list(got) == ["ballscrew"]
    assert got["ballscrew"] == FIG_FIXTURE.read_bytes()   # 열쇠 순서·글 모양까지 고정(지문이 같은 입력에 같다)
    assert json.loads(got["ballscrew"]) == fig and list(fig) == ["id", "title", "caption", "svg"]


def test_figure_sources_takes_only_the_first_of_several_figures(tmp_path):
    put_figures(tmp_path, "t", [{"id": "a", "title": "A", "caption": "ca"}, {"id": "b", "title": "B", "caption": "cb"}], {"a.svg": "<svg>a</svg>", "b.svg": "<svg>b</svg>"})
    assert json.loads(bs.figure_sources(tmp_path, {"t": "THK"})["t"]) == {"id": "a", "title": "A", "caption": "ca", "svg": "<svg>a</svg>"}


@pytest.mark.parametrize("figures, svgs, why", [
    ([{"id": "a", "title": "A", "caption": "c"}], {}, "svg 파일이 없다"),
    ([{"id": "a", "title": "A", "caption": "c"}], {"a.svg": "x" * (bs.MAX_FIGURE_SVG_BYTES + 1)}, "너무 크다"),
    ([{"id": "../a", "title": "A", "caption": "c"}], {"a.svg": "<svg/>"}, "id"),
    ([{"id": "a", "title": "", "caption": "c"}], {"a.svg": "<svg/>"}, "title"),
    ([{"id": "a", "title": "A"}], {"a.svg": "<svg/>"}, "caption"),
    ([], {}, "그림이 하나도"),
])
def test_figure_sources_fails_on_a_missing_or_oversized_svg_or_a_broken_entry(tmp_path, figures, svgs, why):
    put_figures(tmp_path, "t", figures, svgs)
    with pytest.raises(SystemExit, match=why):
        bs.figure_sources(tmp_path, {"t": "THK"})


@pytest.mark.parametrize("text, why", [("{", "JSON 이 아니다"), ("[]", "맨 위가 객체"), ("null", "맨 위가 객체")])
def test_figure_sources_fails_with_a_korean_message_when_figures_json_is_not_a_json_object(tmp_path, text, why):
    folder = tmp_path / "mdesign/tools/t/figures"
    folder.mkdir(parents=True)
    (folder / "figures.json").write_text(text, encoding="utf-8")
    with pytest.raises(SystemExit, match=f"도구 t 의 구조 그림.*{why}"):
        bs.figure_sources(tmp_path, {"t": "THK"})


def test_figure_sources_fails_when_the_wrapped_json_exceeds_the_app_cap(tmp_path):
    # svg 는 40 KB 안인데 제어문자가 JSON 에서 6 배(\u0001)로 늘어 앱 상한(scenes.rs MAX_FIGURE_BYTES = 96 KiB)을 넘는다
    put_figures(tmp_path, "t", [{"id": "a", "title": "A", "caption": "c"}], {"a.svg": "\x01" * bs.MAX_FIGURE_SVG_BYTES})
    with pytest.raises(SystemExit, match="앱 상한"):
        bs.figure_sources(tmp_path, {"t": "THK"})
    assert bs.MAX_FIGURE_JSON_BYTES == 96 * 1024   # scenes.rs MAX_FIGURE_BYTES 와 같은 값


def test_figure_sources_accepts_an_svg_of_exactly_the_cap(tmp_path):
    put_figures(tmp_path, "t", [{"id": "a", "title": "A", "caption": "c"}], {"a.svg": "x" * bs.MAX_FIGURE_SVG_BYTES})
    assert len(json.loads(bs.figure_sources(tmp_path, {"t": "THK"})["t"])["svg"]) == bs.MAX_FIGURE_SVG_BYTES



def test_figure_file_is_part_of_the_pack_files(tmp_path):
    pack = tmp_path / "pack"
    (pack / "data/tools/t").mkdir(parents=True)
    (pack / "data/tools/t/figure.json").write_text("{}", encoding="utf-8")
    assert [r["path"] for r in bs.file_rows(pack, [p for p in pack.rglob("*") if p.is_file()])] == ["data/tools/t/figure.json"]   # pack.json files 지문에 든다


# ---- 가짜 셀렉터 사본으로 묶기 전체 ----

SEL = {"commit": "c0ffee" * 6 + "c0ff", "tag": "v9", "describe": "v9"}


def fake_tree(tmp_path: Path) -> Path:
    """네 팩(부품·설계북·MAKERX·실린더 설계)과 도구 일곱(부품 셋·설계북 둘·MAKERX 하나·CYL 하나), 장면·그림·카탈로그가 든 작은 셀렉터 사본(packs.json·ABI 파일 포함)."""
    tree = tmp_path / "tree"
    for rel, text in ((bs.ABI_RS, "ABI\n"), (bs.ABI_LIB, "pub const ABI_VERSION: u32 = 1;\n")):
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        (tree / rel).write_text(text, encoding="utf-8")
    write_packs(tree)
    for tool, maker in MAKER_OF.items():
        spec = {"id": tool, "maker": maker}
        if tool == "t_thk":
            spec["scene"] = {"path": "scene/tools/t_thk/a.json"}
            (tree / "webapp/scene/tools/t_thk").mkdir(parents=True)
            (tree / "webapp/scene/tools/t_thk/a.json").write_text("{}", encoding="utf-8")
            put_figures(tree, tool, [{"id": "f", "title": "T", "caption": "c"}], {"f.svg": "<svg/>"})
        write_tool(tree, tool, spec)
        if maker == "CYL":
            continue   # 계산 팩 — 카탈로그 폴더가 없다
        lib = tree / f"mdesign/catalog/{'BOOK' if maker == '공용' else maker}"
        lib.mkdir(parents=True)
        (lib / "C.json").write_text("{}", encoding="utf-8")
    write_tool(tree, "nodeflow", {"id": "nodeflow"})
    return tree


def fake_infos() -> dict:
    def folders(tools):
        return [f"mdesign/catalog/{'BOOK' if MAKER_OF[t] == '공용' else MAKER_OF[t]}/*.json" for t in tools]

    return {"MYSEL": {"abi": 1, "pack": "mysel", "tools": ["mysel"], "catalog_files": []}} | {p: {"abi": 1, "pack": p, "tools": [x for t in tools for x in ((t,) if p == "CYL" else (t, f"{t}:candidates"))], "data_globs": [] if p == "CYL" else folders(tools)} for p, tools in PACK_TOOLS.items()}


def test_bundle_builds_one_folder_per_pack_in_packs_json_with_wasm_data_replaces_and_a_consistent_pack_json(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm_dir = make_wasm_dir(tmp_path / "wasm")
    wasm = bs.collect_wasm(wasm_dir, None, bs.read_packs(tree))
    keys = {t: ["x", "y"] for t in MAKER_OF}
    out = tmp_path / "out"
    assert bs.bundle(tree, out, SEL, wasm, fake_infos(), keys, None, 202611221000, only=PACK_NAMES) == 0
    assert sorted(p.name for p in (out / "packs").iterdir()) == ["BOOK", "CYL", "MAKERX", "MYSEL", "PARTS"]
    parts = out / "packs/PARTS"
    meta = json.loads((parts / "pack.json").read_text(encoding="utf-8"))
    assert (meta["name"], meta["title"], meta["version"], meta["serial"], meta["requires"]) == ("PARTS", "부품", "v9", 202611221000, {"pack_api": 4, "abi": 1})
    assert meta["makers"] == ["THK", "NSK", "MISUMI"] and "maker" not in meta and meta["replaces"] == ["THK", "NSK", "MISUMI"]
    assert meta["selector"] == {"commit": SEL["commit"], "tag": "v9"} and meta["abi_api_sha256"] == ABI_VECTOR
    assert meta["tools"] == ["t_misumi", "t_nsk", "t_thk"] and meta["input_keys"] == {t: ["x", "y"] for t in meta["tools"]} and meta["catalogs"] == {}
    w = meta["wasm"]
    assert w["sha256"] == hashlib.sha256(b"pack_parts.wasm").hexdigest() and w["calls"] == [x for t in PACK_TOOLS["PARTS"] for x in (t, f"{t}:candidates")]
    assert w["data_globs"] == [f"mdesign/catalog/{m}/*.json" for m in ("THK", "NSK", "MISUMI")]
    assert w["limits"] == {**bs.WASM_LIMITS, "max_memory_mib": 128} and w["catalog_dir"] is None and w["catalogs"] == [] and w["abi"] == 1   # 부품 팩만 메모리 한도를 덮는다
    paths = [r["path"] for r in meta["files"]]
    assert paths == sorted(paths) and set(paths) == {"app/pack.wasm", *(f"app/mdesign/catalog/{m}/C.json" for m in ("THK", "NSK", "MISUMI")),
                                                     *(f"data/tools/{t}/tool.json" for t in PACK_TOOLS["PARTS"]), "data/tools/t_thk/figure.json", "data/scene/tools/t_thk/a.json"}
    assert (parts / "app/pack.wasm").read_bytes() == b"pack_parts.wasm"
    assert {r["path"] for r in meta["files"]} == {p.relative_to(parts).as_posix() for p in parts.rglob("*") if p.is_file() and p.name != "pack.json"}   # 폴더 = files 행
    book = json.loads((out / "packs/BOOK/pack.json").read_text(encoding="utf-8"))
    assert (book["title"], book["makers"], book["replaces"], book["tools"]) == ("설계북", ["공용", "HANDBOOK"], ["HANDBOOK"], ["t_book", "t_handbook"])
    cyl = json.loads((out / "packs/CYL/pack.json").read_text(encoding="utf-8"))
    assert cyl["wasm"]["tool_limits"] == {"t_cyl": {"max_fuel": 300_000_000_000}} and cyl["wasm"]["limits"] == bs.WASM_LIMITS   # 요청별 연료 상한은 pack.json 으로 가고 팩 한도는 그대로
    assert "tool_limits" not in book["wasm"] and "tool_limits" not in meta["wasm"]
    assert book["wasm"]["limits"] == bs.WASM_LIMITS and (out / "packs/BOOK/app/mdesign/catalog/BOOK/C.json").is_file()
    makerx = json.loads((out / "packs/MAKERX/pack.json").read_text(encoding="utf-8"))
    assert "replaces" not in makerx and makerx["title"] == "MAKERX" and makerx["tools"] == ["t_makerx"] and makerx["wasm"]["limits"] == bs.WASM_LIMITS   # 대신할 팩이 없으면 키를 쓰지 않는다
    assert not (out / "packs/BOOK/data/tools/t_book/figure.json").exists()   # 설계북 팩은 그림을 안 싣는다
    cyl = json.loads((out / "packs/CYL/pack.json").read_text(encoding="utf-8"))
    assert "replaces" not in cyl and (cyl["title"], cyl["makers"], cyl["tools"], cyl["catalogs"]) == ("실린더 설계", ["CYL"], ["t_cyl"], {})   # 대신할 팩이 없다
    assert cyl["wasm"]["data_globs"] == [] and cyl["wasm"]["catalog_dir"] is None and [r["path"] for r in cyl["files"]] == ["app/pack.wasm", "data/tools/t_cyl/tool.json"]   # 자료 폴더 없는 계산 팩
    assert json.loads((out / bs.TOOL_PACKS_FILE).read_text(encoding="utf-8")) == {**{t: "PARTS" for t in PACK_TOOLS["PARTS"]}, **{t: "BOOK" for t in PACK_TOOLS["BOOK"]}, "t_cyl": "CYL", "mysel": "MYSEL"}   # private 인 MAKERX 는 없다 — 도구 id → 팩 이름 표(M8-S9b)
    summary = json.loads((out / "bundle.json").read_text(encoding="utf-8"))
    assert summary["packs"]["PARTS"]["wasm_sha256"] == hashlib.sha256(b"pack_parts.wasm").hexdigest() and summary["packs"]["PARTS"]["tools"] == 3
    assert summary["pack_api"] == 4 and set(summary["packs"]) == set(PACK_NAMES)


def test_bundle_stops_when_the_pack_info_names_are_not_the_packs_json_packs(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm_dir = make_wasm_dir(tmp_path / "wasm")
    wasm = bs.collect_wasm(wasm_dir, None, bs.read_packs(tree))
    infos = {k: v for k, v in fake_infos().items() if k != "MAKERX"}
    with pytest.raises(SystemExit, match="팩 소개의 팩.*packs.json 의 팩"):
        bs.bundle(tree, tmp_path / "o", SEL, wasm, infos, {t: ["x"] for t in MAKER_OF}, None, 1, only=PACK_NAMES)
    assert not (tmp_path / "o").exists()


def test_tool_pack_table_is_sorted_plain_names_and_refuses_a_tool_in_two_packs():
    assert bs.tool_pack_table({"THK": ["b", "a"], "NSK": ["c"]}) == {"a": "THK", "b": "THK", "c": "NSK"}
    assert list(bs.tool_pack_table({"THK": ["b", "a"], "NSK": ["c"]})) == ["a", "b", "c"]
    with pytest.raises(SystemExit, match="두 팩"):
        bs.tool_pack_table({"THK": ["a"], "NSK": ["a"]})


def test_bundle_stops_when_the_wasm_abi_or_the_tool_list_or_the_fingerprint_does_not_match(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    wasm_dir = make_wasm_dir(tmp_path / "wasm")
    wasm = bs.collect_wasm(wasm_dir, None, bs.read_packs(tree))
    keys = {t: ["x"] for t in MAKER_OF}
    args = (tree, tmp_path / "o", SEL, wasm)
    with pytest.raises(SystemExit, match="ABI 가 바뀜"):   # pack_api.json 의 지문은 이 가짜 ABI 와 다르다
        bs.bundle(*args, fake_infos(), keys, None, 1, only=PACK_NAMES)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    old_abi = {**fake_infos(), "PARTS": {**fake_infos()["PARTS"], "abi": 2}}
    with pytest.raises(SystemExit, match="PARTS: wasm 의 abi\\(2\\)"):
        bs.bundle(*args, old_abi, keys, None, 1, only=PACK_NAMES)
    extra_tool = {**fake_infos(), "PARTS": {**fake_infos()["PARTS"], "tools": ["t_thk", "t_nsk", "t_misumi", "ghost"]}}
    with pytest.raises(SystemExit, match="도구와 tool.json 이 다르다"):
        bs.bundle(*args, extra_tool, keys, None, 1, only=PACK_NAMES)
    with pytest.raises(SystemExit, match="입력 계약\\(WEB_KEYS\\)을 못 찾은 도구 \\['t_book'\\]"):
        bs.bundle(*args, fake_infos(), {k: v for k, v in keys.items() if k != "t_book"}, None, 1, only=PACK_NAMES)


def test_native_only_tool_takes_its_input_contract_from_tool_json_and_others_still_need_the_python_one(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm = bs.collect_wasm(make_wasm_dir(tmp_path / "wasm"), None, bs.read_packs(tree))
    spec_file = next(f for f in (tree / "webapp/tools").glob("*/tool.json") if json.loads(f.read_text(encoding="utf-8")).get("web_id", json.loads(f.read_text(encoding="utf-8")).get("id")) == "t_book")
    spec = json.loads(spec_file.read_text(encoding="utf-8"))
    keys = {t: ["x"] for t in MAKER_OF if t != "t_book"}
    # 러스트 전용 표지가 없으면 파이썬 계약이 없는 도구는 막힌다.
    with pytest.raises(SystemExit, match="입력 계약\\(WEB_KEYS\\)을 못 찾은 도구 \\['t_book'\\]"):
        bs.bundle(tree, tmp_path / "o1", SEL, wasm, fake_infos(), keys, None, 1, only=PACK_NAMES)
    spec_file.write_text(json.dumps({**spec, "native_only": True, "inputs": [{"key": "b"}, {"key": "a"}]}), encoding="utf-8")
    assert bs.bundle(tree, tmp_path / "o2", SEL, wasm, fake_infos(), keys, None, 1, only=PACK_NAMES) == 0
    meta = json.loads((tmp_path / "o2/packs/BOOK/pack.json").read_text(encoding="utf-8"))
    assert meta["input_keys"]["t_book"] == ["a", "b"]


def test_main_refuses_a_missing_selector_an_existing_output_and_an_output_inside_the_repo(tmp_path):
    existing = tmp_path / "there"
    existing.mkdir()
    base = ["--selector", str(tmp_path), "--rev", "HEAD", "--wasm-dir", str(tmp_path)]
    with pytest.raises(SystemExit, match="이미 있다"):
        bs.main([*base, "--out", str(existing)])
    with pytest.raises(SystemExit, match="저장소 안"):
        bs.main([*base, "--out", str(bs.REPO_ROOT / "bundle-out")])
    with pytest.raises(SystemExit, match="셀렉터 폴더가 없다"):
        bs.main(["--selector", str(tmp_path / "none"), "--wasm-dir", str(tmp_path), "--out", str(tmp_path / "o")])


# ---- 교재(교재 팩 설계서 S2): 선정기 사본의 webapp/books/ → BOOK 팩 app/books/ ----

BOOK_FIXTURES = Path(__file__).resolve().parents[1] / "crates/pad-app/tests/fixtures/books"


def put_books(tree: Path, **edit) -> Path:
    """사본에 교재 폴더를 둔다: 지어낸 쪽 한 장(+ 인용 자료 .cite.json). `edit` 으로 장 항목을 덮어쓴다(깨진 색인 시험)."""
    root = tree / bs.BOOKS_SRC
    (root / "physbook").mkdir(parents=True)
    page = (BOOK_FIXTURES / "hertz.html").read_bytes()
    (root / "physbook/hertz.html").write_bytes(page)
    (root / "physbook/hertz.cite.json").write_text("{}", encoding="utf-8")
    chapter = {"id": "hertz", "title": "① 시험 쪽", "file": "physbook/hertz.html", "cite": "physbook/hertz.cite.json", "sha256": hashlib.sha256(page).hexdigest(), "theme": "follow", **edit}
    (root / bs.BOOKS_INDEX).write_text(json.dumps({"v": 1, "books": [{"id": "physbook", "title": "시험 책", "kind": "book", "chapters": [chapter]}]}, ensure_ascii=False), encoding="utf-8")
    return root


def run_bundle(tmp_path, monkeypatch, tree: Path) -> Path:
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm_dir = make_wasm_dir(tmp_path / "wasm")
    wasm = bs.collect_wasm(wasm_dir, None, bs.read_packs(tree))
    out = tmp_path / "out"
    assert bs.bundle(tree, out, SEL, wasm, fake_infos(), {t: ["x"] for t in MAKER_OF}, None, 202612071000, only=PACK_NAMES) == 0
    return out


def test_bundle_copies_webapp_books_into_the_book_pack_only_with_rows_that_match_the_bytes(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    put_books(tree)
    out = run_bundle(tmp_path, monkeypatch, tree)
    book = json.loads((out / "packs/BOOK/pack.json").read_text(encoding="utf-8"))
    rows = {r["path"]: r for r in book["files"] if r["path"].startswith("app/books/")}
    assert sorted(rows) == ["app/books/books.json", "app/books/physbook/hertz.cite.json", "app/books/physbook/hertz.html"]
    page = (BOOK_FIXTURES / "hertz.html").read_bytes()
    assert (out / "packs/BOOK/app/books/physbook/hertz.html").read_bytes() == page
    assert rows["app/books/physbook/hertz.html"]["sha256"] == hashlib.sha256(page).hexdigest() and rows["app/books/physbook/hertz.html"]["bytes"] == len(page)
    assert book["requires"] == {"pack_api": 4, "abi": 1} and "books" not in book   # 규약 번호·pack.json 모양은 그대로 — 교재는 files 행으로만 서명이 덮는다
    for name in ("PARTS", "MAKERX", "CYL"):
        assert not any(r["path"].startswith("app/books/") for r in json.loads((out / f"packs/{name}/pack.json").read_text(encoding="utf-8"))["files"])
    summary = json.loads((out / "bundle.json").read_text(encoding="utf-8"))["packs"]
    index_size = (out / "packs/BOOK/app/books/books.json").stat().st_size
    assert summary["BOOK"]["books"] == {"files": 3, "bytes": len(page) + len(b"{}") + index_size}
    assert all("books" not in summary[n] for n in ("PARTS", "MAKERX", "CYL"))


def test_bundle_without_webapp_books_changes_nothing(tmp_path, monkeypatch):
    out = run_bundle(tmp_path, monkeypatch, fake_tree(tmp_path))
    book = json.loads((out / "packs/BOOK/pack.json").read_text(encoding="utf-8"))
    assert not any(r["path"].startswith("app/books") for r in book["files"]) and not (out / "packs/BOOK/app/books").exists()
    assert all("books" not in v for v in json.loads((out / "bundle.json").read_text(encoding="utf-8"))["packs"].values())


@pytest.mark.parametrize("edit,why", [
    ({"sha256": "0" * 64}, "sha256 이 .* 실제 내용과 다르다"),
    ({"bytes": 1}, "bytes"),
    ({"file": "physbook/없음.html"}, "file 이"),
    ({"file": "physbook/hertz.cite.json"}, "file 이"),
    ({"cite": "physbook/없음.cite.json"}, "cite 가"),
    ({"theme": "fixed"}, "theme"),
    ({"theme": "dark"}, "theme"),
    ({"id": "Hertz"}, "장 항목"),
])
def test_bundle_stops_before_writing_when_the_books_index_does_not_match_the_files(tmp_path, monkeypatch, edit, why):
    tree = fake_tree(tmp_path)
    put_books(tree, **edit)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm_dir = make_wasm_dir(tmp_path / "wasm")
    wasm = bs.collect_wasm(wasm_dir, None, bs.read_packs(tree))
    with pytest.raises(SystemExit, match=why):
        bs.bundle(tree, tmp_path / "out", SEL, wasm, fake_infos(), {t: ["x"] for t in MAKER_OF}, None, 1, only=PACK_NAMES)
    assert not (tmp_path / "out").exists()   # 출력 폴더를 만들기 전에 멈춘다


def test_books_folder_refusals_missing_index_size_name_link_and_shape(tmp_path, monkeypatch):
    (tmp_path / "t1" / bs.BOOKS_SRC).mkdir(parents=True)
    with pytest.raises(SystemExit, match="books.json 가 없다"):
        bs.book_files(tmp_path / "t1")
    assert bs.book_files(tmp_path / "none") is None   # 폴더가 없으면 교재 없는 판
    put_books(tmp_path / "t2")
    with monkeypatch.context() as m:
        m.setattr(bs, "MAX_BOOK_BYTES", 100)
        with pytest.raises(SystemExit, match="상한"):
            bs.book_files(tmp_path / "t2")
    (put_books(tmp_path / "t3") / "physbook/a b.html").write_text("x", encoding="utf-8")
    with pytest.raises(SystemExit, match="안전하지 않은 경로"):
        bs.book_files(tmp_path / "t3")
    root4 = put_books(tmp_path / "t4")
    make_link(root4 / "physbook/ln.html", root4 / "physbook/hertz.html")
    with pytest.raises(SystemExit, match="링크"):
        bs.book_files(tmp_path / "t4")
    (put_books(tmp_path / "t5") / bs.BOOKS_INDEX).write_text("{}", encoding="utf-8")
    with pytest.raises(SystemExit, match="모양이 아니다"):
        bs.book_files(tmp_path / "t5")


def test_books_folder_follows_the_pad_rules_titles_depth_index_size_and_case_collisions(tmp_path, monkeypatch):
    """패드(`book_serve::read_pack_books`·`valid_rel`)가 거절하는 팩을 묶음기가 먼저 거절한다(L10)."""
    def index_of(root: Path) -> dict:
        return json.loads((root / bs.BOOKS_INDEX).read_text(encoding="utf-8"))

    def write_index(root: Path, index: dict) -> None:
        (root / bs.BOOKS_INDEX).write_text(json.dumps(index, ensure_ascii=False), encoding="utf-8")

    # 책·장 제목: 비어 있으면 안 되고 글자 수 200 이하(한글 200자는 통과)
    root = put_books(tmp_path / "t1")
    idx = index_of(root)
    idx["books"][0]["title"] = ""
    write_index(root, idx)
    with pytest.raises(SystemExit, match="title"):
        bs.book_files(tmp_path / "t1")
    idx["books"][0]["title"] = "가" * 201
    write_index(root, idx)
    with pytest.raises(SystemExit, match="title"):
        bs.book_files(tmp_path / "t1")
    idx["books"][0]["title"] = "가" * 200
    idx["books"][0]["chapters"][0]["title"] = " "[:0]
    write_index(root, idx)
    with pytest.raises(SystemExit, match="title"):
        bs.book_files(tmp_path / "t1")
    idx["books"][0]["chapters"][0]["title"] = "나" * 200
    write_index(root, idx)
    assert bs.BOOKS_INDEX in bs.book_files(tmp_path / "t1")

    # 경로 조각은 4개까지(app/books 아래 기준)
    root = put_books(tmp_path / "t2")
    deep = root / "a/b/c/d"
    deep.mkdir(parents=True)
    (deep / "e.html").write_text("x", encoding="utf-8")
    with pytest.raises(SystemExit, match="조각"):
        bs.book_files(tmp_path / "t2")

    # books.json 은 1 MiB 이하
    root = put_books(tmp_path / "t3")
    idx = index_of(root)
    idx["pad"] = "x" * (1024 * 1024)
    write_index(root, idx)
    with pytest.raises(SystemExit, match="books.json.*1 MiB|1 MiB.*books.json"):
        bs.book_files(tmp_path / "t3")

    # 대소문자만 다른 경로(윈도·맥에서 서로를 덮는다)
    root = put_books(tmp_path / "t4")
    (root / "physbook/Hertz.html").write_text("y", encoding="utf-8")
    with pytest.raises(SystemExit, match="대소문자"):
        bs.book_files(tmp_path / "t4")


# ---- 진짜 셀렉터·wasm(환경변수가 있을 때만) ----

@pytest.mark.skipif(not os.environ.get("PAD_PACK_WASM_DIR"), reason="PAD_PACK_WASM_DIR 가 있을 때만")
def test_real_bundle_of_the_shipped_packs_matches_the_guide_table(tmp_path):
    out = tmp_path / "bundle"
    r = subprocess.run([sys.executable, str(Path(bs.__file__)), "--out", str(out), "--wasm-dir", os.environ["PAD_PACK_WASM_DIR"]], capture_output=True, text=True, encoding="utf-8", env={**os.environ, "PYTHONIOENCODING": "utf-8"})
    assert r.returncode == 0, r.stderr[-2000:]
    metas = {p.name: json.loads((p / "pack.json").read_text(encoding="utf-8")) for p in (out / "packs").iterdir()}
    assert set(metas) == {"LMCALC", "IKOLM"}
    assert json.loads((out / bs.TOOL_PACKS_FILE).read_text(encoding="utf-8")) == bs.load_guide()[0] == {t: n for n, m in metas.items() for t in m["tools"]}
    spec = json.loads(bs.PACK_API_FILE.read_text(encoding="utf-8"))
    for meta in metas.values():
        assert meta["requires"]["pack_api"] == spec["pack_api"] and meta["abi_api_sha256"] == spec["abi_api_sha256"]
        rows = {r["path"]: r for r in meta["files"]}
        assert rows["app/pack.wasm"]["sha256"] == meta["wasm"]["sha256"]


def test_file_rows_are_sorted_by_text_not_by_windows_path_order(tmp_path):
    for name in ("b.txt", "B2.txt", "a.txt"):
        (tmp_path / name).write_text(name, encoding="utf-8")
    assert [r["path"] for r in bs.file_rows(tmp_path, tmp_path.glob("*.txt"))] == ["B2.txt", "a.txt", "b.txt"]



# ---- 내 선정기 팩(MYSEL) ----

def test_golden_mysel_pack_declares_its_limits_and_carries_only_the_wasm(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    write_tool(tree, "mysel", {"id": "mysel"})   # 셀렉터에 tool.json 이 있어도 싣지 않는다
    out = run_bundle(tmp_path, monkeypatch, tree)
    meta = json.loads((out / "packs/MYSEL/pack.json").read_text(encoding="utf-8"))
    assert (meta["name"], meta["tools"], meta["makers"], meta["input_keys"]) == ("MYSEL", ["mysel"], [], {}) and "replaces" not in meta
    w = meta["wasm"]
    assert w["limits"] == {"max_fuel": 60_000_000_000, "max_memory_mib": 64, "max_call_depth": 8000, "max_stack_kib": 1024} and w["call_stack_kib"] == 16384
    assert (w["calls"], w["sha256"]) == (["mysel"], hashlib.sha256(b"pack_mysel.wasm").hexdigest())
    assert [r["path"] for r in meta["files"]] == ["app/pack.wasm"]


def test_regression_only_mysel_declares_a_call_stack(tmp_path, monkeypatch):
    out = run_bundle(tmp_path, monkeypatch, fake_tree(tmp_path))
    declared = {p.parent.name for p in (out / "packs").glob("*/pack.json") if "call_stack_kib" in json.loads(p.read_text(encoding="utf-8"))["wasm"]}
    assert declared == {"MYSEL"}


def test_edge_mysel_pack_stops_on_a_wrong_tool_an_old_abi_or_a_name_taken_by_packs_json(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm = bs.collect_wasm(make_wasm_dir(tmp_path / "wasm"), None, bs.read_packs(tree))
    for change, why in (({"tools": ["other"]}, "도구와 tool.json 이 다르다"), ({"abi": 2}, "MYSEL: wasm 의 abi\\(2\\)")):
        infos = {**fake_infos(), "MYSEL": {**fake_infos()["MYSEL"], **change}}
        with pytest.raises(SystemExit, match=why):
            bs.bundle(tree, tmp_path / "o", SEL, wasm, infos, {t: ["x"] for t in MAKER_OF}, None, 1, only=PACK_NAMES)
    assert not (tmp_path / "o").exists()
    for change, why in (({"name": "mysel"}, "이름이 겹친다"), ({"crate": "pack-mysel"}, "같은 wasm")):
        write_packs(tree, with_row(**change))
        with pytest.raises(SystemExit, match=why):
            bs.read_packs(tree)


def test_main_reads_the_info_of_every_pack_and_passes_it_on(tmp_path, monkeypatch):
    seen = {}
    monkeypatch.setattr(bs, "checkout_info", lambda *a: SEL)
    monkeypatch.setattr(bs, "untracked_files", lambda *a: [])
    monkeypatch.setattr(bs, "export_commit", lambda selector, commit, tree: (tree.mkdir(parents=True), write_packs(tree)))
    wasm_dir = make_wasm_dir(tmp_path / "wasm")
    monkeypatch.setattr(bs, "find_sums", lambda *a: None)
    monkeypatch.setattr(bs, "selector_input_keys", lambda tree: {})
    monkeypatch.setattr(bs, "read_pack_info", lambda wasm, cmd: seen.update(names=list(wasm)) or fake_infos())
    monkeypatch.setattr(bs, "bundle", lambda *args, **kw: seen.update(args=args, kw=kw) or 0)
    sel = tmp_path / "sel"
    sel.mkdir()
    base = ["--selector", str(sel), "--rev", "v9", "--wasm-dir", str(wasm_dir)]
    assert bs.main([*base, "--out", str(tmp_path / "o")]) == 0
    assert seen["names"] == PACK_NAMES[:-1] and seen["args"][4] == fake_infos() and seen["kw"]["only"] is None and seen["kw"]["guide"] == bs.load_guide()
    assert bs.main([*base, "--out", str(tmp_path / "o2"), "--pack", "MYSEL", "--pack", "CYL"]) == 0
    assert seen["names"] == ["CYL", "MYSEL"] and seen["kw"]["only"] == ["MYSEL", "CYL"]


def test_bundle_refuses_a_tool_budget_for_a_request_the_pack_does_not_call(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    rows = [dict(r) for r in FAKE_PACKS["packs"]]
    rows[3] = {**rows[3], "tool_limits": {"t_nope": {"max_fuel": 5}}}
    write_packs(tree, {"packs": rows})
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm = bs.collect_wasm(make_wasm_dir(tmp_path / "wasm"), None, bs.read_packs(tree))
    with pytest.raises(SystemExit, match="t_nope"):
        bs.bundle(tree, tmp_path / "out", SEL, wasm, fake_infos(), {t: ["x", "y"] for t in MAKER_OF}, None, 202611221000, only=PACK_NAMES)


# ---- 팩 골라 묶기(--pack, R0768) ----

def test_a_broken_tool_json_of_an_unchosen_pack_is_reported_with_its_path(tmp_path, packs):
    tree = fake_tree(tmp_path)
    (tree / "webapp/tools/t_thk/tool.json").write_text("{ 깨짐", encoding="utf-8")
    with pytest.raises(SystemExit, match="webapp/tools/t_thk/tool.json.*JSON"):
        bs.read_tool_specs(tree, packs)


@pytest.mark.parametrize("args, crates", [(["--pack", "CYL", "--pack", "MYSEL"], ["pack-cyl", "pack-mysel"]), ([], None)], ids=["고른 팩만", "전부"])
def test_main_build_builds_only_the_chosen_packs(tmp_path, monkeypatch, args, crates):
    monkeypatch.setattr(bs, "checkout_info", lambda *a: SEL)
    monkeypatch.setattr(bs, "untracked_files", lambda *a: [])
    monkeypatch.setattr(bs, "export_commit", lambda selector, commit, tree: (tree.mkdir(parents=True), write_packs(tree)))
    built = []
    monkeypatch.setattr(bs, "build_wasm", lambda selector, work, only=None: built.append(only) or make_wasm_dir(tmp_path / "wasm"))
    monkeypatch.setattr(bs, "read_pack_info", lambda wasm, cmd: {})
    monkeypatch.setattr(bs, "bundle", lambda *a, **kw: 0)
    assert bs.main(["--selector", str(tmp_path), "--rev", "v9", "--build", "--out", str(tmp_path / "o"), *args]) == 0
    assert built == [crates]


def test_a_broken_books_index_does_not_stop_a_bundle_without_the_book_pack(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    put_books(tree, sha256="0" * 64)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm_dir = tmp_path / "wasm"
    wasm_dir.mkdir()
    (wasm_dir / "pack_cyl.wasm").write_bytes(b"cyl")
    wasm = bs.collect_wasm(wasm_dir, None, bs.select_packs(bs.read_packs(tree), ["CYL"]))
    assert bs.bundle(tree, tmp_path / "o", SEL, wasm, {"CYL": fake_infos()["CYL"]}, {"t_cyl": ["x"]}, None, 1, only=["CYL"]) == 0
    assert not (tmp_path / "o/packs/CYL/app/books").exists()

def test_select_packs_takes_every_packs_json_row_by_default_and_mysel_only_when_named(packs):
    names = lambda chosen: [p["name"] for p in chosen]
    assert names(bs.select_packs(packs, None)) == PACK_NAMES[:-1]
    assert names(bs.select_packs(packs, ["CYL", "PARTS", "CYL"])) == ["PARTS", "CYL"]   # 파일 순서, 겹쳐 적어도 한 번
    assert names(bs.select_packs(packs, ["MYSEL"])) == ["MYSEL"]
    with pytest.raises(SystemExit, match="--pack 에 없는 팩 이름: LMCALC, cyl"):
        bs.select_packs(packs, ["cyl", "LMCALC"])


LM_ROW = {"name": "LMCALC", "title": "LM 가이드 계산기", "crate": "pack-lmguide", "makers": ["LMCALC"]}
LM_SPEC = {"id": "lm_calc", "web_id": "lm_calc", "maker": "LMCALC", "native_only": True, "inputs": []}
LM_INFO = {"abi": 1, "pack": "lmguide", "tools": ["lm_calc"], "data_globs": ["mdesign/catalog/LMX/*.json"]}


def lm_tree(tmp_path: Path, old: bool) -> Path:
    """LM 계산기 팩이 든 셀렉터 사본. `old` = 옛 팩 줄·도구 폴더가 아직 있는 상태, 아니면 packs.json 에 LMCALC 한 줄만(교재 폴더는 남음)."""
    if old:
        tree = fake_tree(tmp_path)
        write_packs(tree, {"packs": [*FAKE_PACKS["packs"], LM_ROW]})
    else:
        tree = tmp_path / "tree"
        for rel, text in ((bs.ABI_RS, "ABI\n"), (bs.ABI_LIB, "pub const ABI_VERSION: u32 = 1;\n")):
            (tree / rel).parent.mkdir(parents=True, exist_ok=True)
            (tree / rel).write_text(text, encoding="utf-8")
        write_packs(tree, {"packs": [LM_ROW]})
        write_tool(tree, "nodeflow", {"id": "nodeflow"})
        put_books(tree)
    write_tool(tree, "lm_calc", LM_SPEC)
    (tree / "mdesign/catalog/LMX").mkdir(parents=True, exist_ok=True)
    (tree / "mdesign/catalog/LMX/LM.json").write_text("{}", encoding="utf-8")
    return tree


@pytest.mark.parametrize("old, args", [(True, ["--pack", "LMCALC"]), (False, ["--pack", "LMCALC"]), (False, [])], ids=["옛 줄 있음", "LMCALC 한 줄", "한 줄·--pack 없이"])
def test_the_lm_pack_alone_bundles_and_packs_needing_nothing_of_the_others(tmp_path, monkeypatch, capsys, old, args):
    import make_packs as mp
    tree = lm_tree(tmp_path / "src", old)
    monkeypatch.setattr(bs, "checkout_info", lambda *a: SEL)
    monkeypatch.setattr(bs, "untracked_files", lambda *a: [])
    monkeypatch.setattr(bs, "export_commit", lambda selector, commit, dest: shutil.copytree(tree, dest))
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    monkeypatch.setattr(bs, "selector_input_keys", lambda t: pytest.fail("LMCALC 는 파이썬 입력 계약이 필요 없다"))
    monkeypatch.setattr(bs, "read_pack_info", lambda wasm, cmd: {n: LM_INFO for n in wasm})
    wasm_dir = tmp_path / "wasm"
    wasm_dir.mkdir()
    (wasm_dir / "pack_lmguide.wasm").write_bytes(b"lm")   # 다른 팩의 wasm 은 없다
    out = tmp_path / "bundle"
    assert bs.main(["--selector", str(tmp_path), "--rev", "v9", "--wasm-dir", str(wasm_dir), "--out", str(out), *args]) == 0
    assert [p.name for p in (out / "packs").iterdir()] == ["LMCALC"]
    # 교재 폴더는 있는데 packs.json 에 BOOK 팩이 없으면 싣지 않는다고 알린다
    assert ("BOOK 팩이 없어" in capsys.readouterr().err) is (not old)
    assert json.loads((out / bs.TOOL_PACKS_FILE).read_text(encoding="utf-8")) == {"lm_calc": "LMCALC"}
    made = mp.make_packs(out, tmp_path / "packs")
    assert [(r["name"], Path(r["file"]).name) for r in made] == [("LMCALC", "LMCALC-v9.odpack")]
    with tarfile.open(made[0]["file"]) as tar:
        assert tar.getnames() == ["pack.json", "app/mdesign/catalog/LMX/LM.json", "app/pack.wasm", "data/tools/lm_calc/tool.json"]


def test_selected_packs_keep_their_checks_and_skip_the_others(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm_dir = tmp_path / "wasm"
    wasm_dir.mkdir()
    (wasm_dir / "pack_cyl.wasm").write_bytes(b"cyl")
    packs = bs.read_packs(tree)
    wasm = bs.collect_wasm(wasm_dir, None, bs.select_packs(packs, ["CYL"]))
    infos = {"CYL": fake_infos()["CYL"]}
    assert bs.bundle(tree, tmp_path / "o", SEL, wasm, infos, {"t_cyl": ["x"]}, None, 1, only=["CYL"]) == 0
    assert [p.name for p in (tmp_path / "o/packs").iterdir()] == ["CYL"]
    assert json.loads((tmp_path / "o" / bs.TOOL_PACKS_FILE).read_text(encoding="utf-8")) == {"t_cyl": "CYL"}
    with pytest.raises(SystemExit, match="입력 계약"):   # 고른 팩의 검사는 그대로
        bs.bundle(tree, tmp_path / "o2", SEL, wasm, infos, {}, None, 1, only=["CYL"])
    with pytest.raises(SystemExit, match="어느 팩에도 없다"):   # 팩 구성(maker → 팩)은 고르지 않은 것도 본다
        write_tool(tree, "t_new", {"id": "t_new", "maker": "NOWHERE"})
        bs.bundle(tree, tmp_path / "o3", SEL, wasm, infos, {"t_cyl": ["x"]}, None, 1, only=["CYL"])


@pytest.mark.parametrize("table, guide, retired, why", [
    ({"lm_calc": "LMCALC"}, {"lm_calc": "LMCALC"}, {}, None),
    ({"t": "THK", "lm_calc": "LMCALC"}, {"lm_calc": "LMCALC"}, {"t": "THK"}, None),   # 걷은 도구를 그때 팩으로 다시 묶음
    ({"mysel": "MYSEL"}, {}, {}, None),
    ({"ik": "IKOLM"}, {}, {}, None),   # 새 도구를 표에 안 적음 — 경고만(R0768)
    ({"ik": "IKOLM"}, {}, {"ik": "IKO"}, "ik: 묶음 IKOLM"),   # 걷은 id 를 새 팩이 씀
    ({"lm_calc": "LMCALC"}, {"lm_calc": "THK"}, {}, "lm_calc: 묶음 LMCALC · 안내 표 THK"),
    ({"other": "LMCALC"}, {"lm_calc": "LMCALC", "other": "LMCALC"}, {}, "lm_calc: 묶음 없음 · 안내 표 LMCALC"),
])
def test_check_guide_stops_when_the_bundle_and_the_pad_table_disagree(table, guide, retired, why):
    packs = set(table.values())
    if why is None:
        return bs.check_guide(table, packs, guide, retired)
    with pytest.raises(SystemExit, match=why):
        bs.check_guide(table, packs, guide, retired)


def test_bundle_stops_before_writing_when_the_guide_table_disagrees(tmp_path, monkeypatch):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm = bs.collect_wasm(make_wasm_dir(tmp_path / "wasm"), None, bs.read_packs(tree))
    with pytest.raises(SystemExit, match="안내 표"):
        bs.bundle(tree, tmp_path / "o", SEL, wasm, fake_infos(), {t: ["x"] for t in MAKER_OF}, None, 1, only=PACK_NAMES, guide=({"t_cyl": "PARTS"}, {}))
    assert not (tmp_path / "o").exists()


def put_screens(tree: Path, folder: str, screens: list[dict], script: str = "ergoScreenInfo.id;") -> None:
    home = tree / bs.SCREENS_SRC / folder
    home.mkdir(parents=True)
    (home / "a.js").write_text(script, encoding="utf-8")
    (home / "screens.json").write_text(json.dumps({"scripts": ["a.js"], "screens": screens}), encoding="utf-8")


def test_bundle_puts_each_screen_into_the_pack_of_its_tool_and_warns_for_a_tool_the_app_does_not_know(tmp_path, monkeypatch, capsys):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm = bs.collect_wasm(make_wasm_dir(tmp_path / "wasm"), None, bs.read_packs(tree))
    put_screens(tree, "two", [{"id": "cyl", "title": "실린더", "tool": "t_cyl", "needs": ["state@1"]}, {"id": "thk", "title": "T", "tool": "t_thk", "wants": ["doc@1"]}])
    assert bs.bundle(tree, tmp_path / "o", SEL, wasm, fake_infos(), {t: ["x"] for t in MAKER_OF}, None, 1, only=PACK_NAMES, guide=({}, {})) == 0
    assert "안내 표" in capsys.readouterr().err
    metas = {n: json.loads((tmp_path / "o/packs" / n / "pack.json").read_text(encoding="utf-8")) for n in ("CYL", "PARTS", "BOOK")}
    assert metas["CYL"]["screens"] == [{"id": "cyl", "title": "실린더", "tool": "t_cyl", "entry": "app/screens/cyl.html", "needs": ["state@1"], "wants": []}]
    assert [s["id"] for s in metas["PARTS"]["screens"]] == ["thk"] and "screens" not in metas["BOOK"]
    html = (tmp_path / "o/packs/CYL/app/screens/cyl.html").read_bytes()
    assert next(r for r in metas["CYL"]["files"] if r["path"] == "app/screens/cyl.html")["sha256"] == hashlib.sha256(html).hexdigest()
    assert '"tool": "t_cyl"' in html.decode("utf-8") and not (tmp_path / "o/packs/BOOK/app/screens").exists()


@pytest.mark.parametrize("screens, why", [
    ([{"id": "a", "title": "A", "tool": "t_clyde"}], "어느 팩에도 없다"),
    ([{"id": "a", "title": "A", "tool": "t_cyl"}, {"id": "b", "title": "B", "tool": "t_cyl"}], "화면이 둘"),
    ([{"id": "a", "title": "A", "tool": "t_cyl", "need": ["state@1"]}], "모르는 키 need"),
    ([{"id": "a", "title": "A", "tool": "t_cyl", "needs": ["state"]}], "needs"),
])
def test_bundle_stops_before_writing_on_a_mistyped_screen(tmp_path, monkeypatch, screens, why):
    tree = fake_tree(tmp_path)
    monkeypatch.setattr(bs, "check_pack_api", lambda computed: 4)
    wasm = bs.collect_wasm(make_wasm_dir(tmp_path / "wasm"), None, bs.read_packs(tree))
    put_screens(tree, "s", screens)
    with pytest.raises(SystemExit, match=why):
        bs.bundle(tree, tmp_path / "o", SEL, wasm, fake_infos(), {t: ["x"] for t in MAKER_OF}, None, 1, only=PACK_NAMES)
    assert not (tmp_path / "o").exists()


def test_a_port_the_app_does_not_have_is_warned(tmp_path, capsys):
    assert bs.screen_html.app_ports() >= {"state@1", "calc@1/calc.run", "look@1/look.key", "doc@1"}
    put_screens(tmp_path, "s", [{"id": "a", "title": "A", "tool": "t", "needs": ["state@1", "dco@1"], "wants": ["calc@1/calc.run"]}])
    bs.screen_html.read_screens(tmp_path / bs.SCREENS_SRC / "s")
    err = capsys.readouterr().err
    assert "dco@1" in err and "calc.run" not in err


def test_screen_css_keeps_the_hidden_rule_and_refuses_a_color_the_app_does_not_send(tmp_path):
    assert "[hidden] {" in bs.screen_html.app_css()
    with pytest.raises(SystemExit, match="앱이 보내지 않는 색 이름 nope"):
        bs.screen_html.check_vars("a { color: var(--nope); background: var(--bg); }", "x")


def test_repo_guide_names_only_the_shipped_pack_and_never_a_retired_tool():
    guide, retired = bs.load_guide()
    assert guide == {"iko_lm_calc": "IKOLM", "lm_calc": "LMCALC"} and not set(guide) & set(retired) and len(retired) >= 60


def test_build_wasm_builds_only_the_named_crates_one_by_one(tmp_path, monkeypatch):
    (tmp_path / "scripts").mkdir()
    (tmp_path / bs.BUILD_SCRIPT).write_text("", encoding="utf-8")
    calls = []
    monkeypatch.setattr(bs.subprocess, "run", lambda cmd, **kw: calls.append(cmd[2:]) or subprocess.CompletedProcess(cmd, 0))
    bs.build_wasm(tmp_path, tmp_path / "w", ["pack-lmguide", "pack-thk"])
    bs.build_wasm(tmp_path, tmp_path / "w")
    assert calls == [[str(tmp_path / "w"), "lmguide"], [str(tmp_path / "w"), "thk"], [str(tmp_path / "w")]]
