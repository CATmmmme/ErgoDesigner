"""pad-sel 시험용 키·작은 가짜 팩(.odpack)을 `crates/pad-sel/tests/fixtures/packs/` 에 만든다. 대부분은 시험 키로 서명한 팩이고(서명이 있는 옛 팩·깨진 서명 시험),
서명 없는 팩(`unsigned` 묶음)도 만든다 — 서명은 필요 없고 기본 꼴은 서명 없음이다.

시험 키는 앱 키(`crates/pad-sel/src/pack.pub`)와 다르다. 서명은 tauri-cli 의 `signer sign` 이 하고(`.sig` = minisign 글을 base64 로 감싼 것),
여기서 껍질을 벗겨 `pack.json.minisig` 로 넣는다(설계서 pack_design 2.3). 실행: `py -3 scripts/make_test_packs.py [base|wasm|replace|book|mini|unsigned]`(없으면 모두)

비밀 키는 저장소에 두지 않는다: 환경 변수 PAD_TEST_KEYS 폴더(없으면 임시 폴더의 `ergo-pad-test-keys`)에 만들고, 있으면 그대로 쓴다. 그 키가 저장소의 `.pub` 과 다르면
한 묶음만 시켰어도 모든 팩을 다시 만들고 `.pub` 도 바꾼다 — 키가 섞인 팩이 남지 않는다. 서명한 팩은 매번 바이트가 달라진다(서명에 시각이 들어간다).

진짜 팩(M8-S6)은 서명 없이 만든다: `py -3 scripts/make_packs.py --bundle <묶음 출력> --out <새 폴더>`(scripts/bundle_selector.py 가 만든 묶음).
"""
import base64
import gzip
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "crates/pad-sel/tests/fixtures/packs"
KEYS = Path(os.environ.get("PAD_TEST_KEYS") or Path(tempfile.gettempdir()) / "ergo-pad-test-keys")
STEMS = ("test", "other", "third")
# 다른 기기에서는 환경 변수 TAURI_CLI 로 tauri.js 경로를 준다. 기본은 같은 저장소 apps/note 의 node_modules(R0738 — 옛 ErgoNote 체크아웃).
_NOTE_TAURI = "node_modules/@tauri-apps/cli/tauri.js"
_NOTE_DIR = REPO.parent / "note"
TAURI_CLI = os.environ.get("TAURI_CLI") or str(_NOTE_DIR / _NOTE_TAURI)
GENERATE_CMD = ["node", TAURI_CLI, "signer", "generate", "--ci", "-p", "", "-f", "-w"]
SIGN_CMD = ["node", TAURI_CLI, "signer", "sign", "-p", "", "-f"]


def ensure_key(stem: str) -> tuple[Path, str]:
    """시험 키 한 쌍(KEYS 에 없으면 만든다). 돌려주는 값 = (비밀 키 파일, 공개 키 minisign 글 두 줄)."""
    if KEYS.resolve().is_relative_to(REPO.parents[1]):
        raise SystemExit(f"시험 키 폴더가 저장소 안이다: {KEYS} — PAD_TEST_KEYS 로 저장소 밖 폴더를 준다")
    key = KEYS / f"{stem}.key"
    if not key.exists():
        KEYS.mkdir(parents=True, exist_ok=True)
        subprocess.run([*GENERATE_CMD, str(key)], check=True, capture_output=True)
    return key, base64.b64decode(key.with_name(key.name + ".pub").read_text()).decode().replace("\r\n", "\n")


def sign(key: Path, data: bytes) -> bytes:
    """data 에 대한 minisign 서명 글(base64 껍질 벗김)."""
    with tempfile.TemporaryDirectory() as tmp:
        f = Path(tmp) / "pack.json"
        f.write_bytes(data)
        subprocess.run([*SIGN_CMD, str(key), str(f)], check=True, capture_output=True)
        return base64.b64decode((Path(tmp) / "pack.json.sig").read_text())


def build(name: str, serial: int, tools: list[str], key: Path | None, *, claim: str | None = None,
          pack_api: int = 1, files: dict[str, bytes] | None = None, wasm: dict | None = None, more: dict | None = None) -> Path:
    """`key` 가 None 이면 서명 없는 팩(둘째 항목 없음, `claim` 도 못 쓴다)."""
    if files is None:
        files = {f"app/tools/{tools[0]}.py": f"# {name} {serial}\n".encode(),
                 f"data/tools/{tools[0]}/tool.json": json.dumps({"id": tools[0]}).encode()}
    meta = {
        "pack_format": 1, "name": name, "title": f"{name} 시험 팩", "version": f"v{serial}", "serial": serial,
        "requires": {"pack_api": pack_api, "protocol": 1}, "tools": tools,
        "catalogs": {t: f"c-{t}" for t in tools},
        "files": [{"path": p, "bytes": len(b), "sha256": hashlib.sha256(b).hexdigest()} for p, b in sorted(files.items())],
    }
    if claim:
        assert key is not None, "서명 없는 팩은 공개 키를 밝히지 않는다"
        meta["signer_key"] = claim
    if wasm is not None:
        meta["wasm"] = wasm
    meta.update(more or {})
    meta_bytes = json.dumps(meta, ensure_ascii=False, sort_keys=True).encode()
    members = [("pack.json", meta_bytes), *([("pack.json.minisig", sign(key, meta_bytes))] if key is not None else []), *sorted(files.items())]
    dest = OUT / f"{name}-s{serial}.odpack"
    with dest.open("wb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", mtime=0, filename="") as gz:
        with tarfile.open(fileobj=gz, mode="w", format=tarfile.GNU_FORMAT) as tar:
            for path, data in members:
                info = tarfile.TarInfo(path)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
    return dest


def build_base_packs(ours: Path, other: Path, other_line: str, third: Path, third_line: str) -> None:
    """옛 형식(파이썬) 팩: 이름·판·서명·경로 규칙 시험."""
    for serial in (50, 100, 200):
        build("TESTA", serial, ["alpha"], ours)
    build("TESTB", 1, ["beta"], ours)
    build("TESTP", 1, ["gamma"], other, claim=other_line)  # 개인 키 팩: 자기 공개 키를 밝힘
    build("TESTU", 1, ["delta"], other)  # 서명은 다른 키, 밝힌 키 없음
    build("TESTX", 1, ["epsilon"], ours, pack_api=2)  # 엔진 pack_api 와 다름
    build("TESTE", 1, ["alpha"], ours)  # TESTA 와 도구 이름이 겹침
    build("TESTQ", 1, ["zeta"], third, claim=third_line)  # 다른 개인 키 팩(믿음이 본 지문에 묶이는지)
    build("TESTA", 300, ["alpha"], other, claim=other_line)  # 오디세이 TESTA 를 개인 키가 같은 이름으로 바꾸려 함
    build("testa", 1, ["kappa"], ours)  # TESTA 와 이름이 대소문자만 다름
    nl = chr(10).encode()
    build("TESTN", 1, ["eta"], ours, files={"app/NUL": b"dev" + nl, "app/tools/eta.py": b"#" + nl})  # 윈도 장치 이름
    build("TESTM", 1, ["iota"], ours, files={"app/nul.py": b"dev" + nl, "app/tools/iota.py": b"#" + nl})  # 확장자가 붙은 장치 이름
    build("TESTR", 1, ["rho"], ours, files={"app/tools/alpha/__init__.py": b"#" + nl, "data/tools/rho/tool.json": b"{}"})  # TESTA 의 app/tools/alpha.py 와 모듈 이름이 같음
    build("TESTS", 1, ["sigma"], ours, files={"app/tools/sigma.py": b"#" + nl, "app/skew.txt": b"x"})  # 가짜 보조가 init 지문을 어긋나게 냄
    build("TESTK", 1, ["tau"], ours, files={"app/tools/tau.py": b"#" + nl, "app/crash.txt": b"x"})  # 가짜 보조가 init 전에 죽음


def build_wasm_packs(ours: Path) -> None:
    """wasm 팩(pack_api 4, M8-S3) 시험 팩. 안의 wasm 은 tests/fixtures/wasm/minipack.wasm(제조사 값 없는 가짜 팩)이다."""
    mini = (REPO / "crates/pad-sel/tests/fixtures/wasm/minipack.wasm").read_bytes()
    sha = hashlib.sha256(mini).hexdigest()

    def files(tool: str) -> dict[str, bytes]:
        return {"app/pack.wasm": mini, "app/cat/CAT_A.json": b"{}", "app/cat/CAT_B.json": b"{}",
                f"data/tools/{tool}/tool.json": json.dumps({"id": tool}).encode()}

    def section(calls: list[str], **more) -> dict:
        return {"abi": 1, "sha256": sha, "calls": calls, "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"], **more}

    build("WASMA", 1, ["echo", "cats"], ours, pack_api=4, files=files("echo"), wasm=section(["echo", "echo:candidates", "cats"]))
    build("WASMB", 1, ["trap"], ours, pack_api=4, files=files("trap"), wasm=section(["trap"]))  # 같은 wasm·같은 app/ 경로 — 겹침이 아니어야 한다
    build("WASMC", 1, ["echo"], ours, pack_api=4, files=files("echo"), wasm=section(["echo"]))  # WASMA 와 도구 이름이 겹침
    bad = section(["echo"])
    bad["sha256"] = "0" * 64
    build("WASMX", 1, ["echo"], ours, pack_api=4, files=files("echo"), wasm=bad)  # wasm.sha256 이 files 와 다름
    build("WASMY", 1, ["echo"], ours, pack_api=4, files=files("echo"))  # pack_api 4 인데 wasm 절이 없음
    build("WASMZ", 1, ["echo"], ours, pack_api=3, files=files("echo"), wasm=section(["echo"]))  # pack_api 3 인데 wasm 절이 있음
    build("WASMQ", 1, ["echo"], ours, pack_api=4, files={k: v for k, v in files("echo").items() if k != "app/cat/CAT_B.json"}, wasm=section(["echo"]))  # 선언한 카탈로그 파일이 빠짐
    build("WASMG", 1, ["echo", "cats", "loop"], ours, pack_api=4, files=files("echo"), wasm=section(["echo", "cats", "loop"], limits={"max_fuel": 1_000_000, "max_call_depth": 50}, call_stack_kib=2048, data_globs=["cat/*.json"]))  # 한도·큰 스택·글로브
    build("OLD3", 1, ["alpha"], ours, pack_api=3)  # 옛 형식(파이썬) 팩 — wasm 호스트가 '맞지 않음' 으로 안내


def build_book_pack(ours: Path, our_line: str, other: Path, other_line: str) -> None:
    """교재 팩 BOOKT(교재 팩 설계서 S0·S2, docs/교재-팩.md): 위 WASMC 와 같은 가짜 wasm 팩에 `app/books/books.json` 과 교재 html 둘을 싣는다 — pack_api 4·ABI 그대로, 팩 안 경로 규칙(`app/…`)만으로 들어간다.
    교재 html 은 pad-app tests/fixtures/books/ 의 지어낸 쪽이다. 서명자가 자기 키를 밝혀(`signer_key`) 우리 키 목록을 비운 시험에서 '처음 보는 개인 키' 로도 보인다."""
    mini = (REPO / "crates/pad-sel/tests/fixtures/wasm/minipack.wasm").read_bytes()
    books = REPO / "crates/pad-app/tests/fixtures/books"
    pages = {"hertz": books / "hertz.html", "beam": books / "beam.html"}
    chapters = [
        {"id": "hertz", "title": "① 시험 쪽 하나", "file": "physbook/hertz.html", "theme": "follow"},
        {"id": "beam", "title": "② 시험 쪽 둘", "file": "physbook/beam.html", "theme": "follow"},
    ]
    files = {"app/pack.wasm": mini, "app/cat/CAT_A.json": b"{}", "app/cat/CAT_B.json": b"{}", "data/tools/echo/tool.json": json.dumps({"id": "echo"}).encode()}
    for ch in chapters:
        data = pages[ch["id"]].read_bytes()
        files[f"app/books/{ch['file']}"] = data
        ch["sha256"] = hashlib.sha256(data).hexdigest()
    index = {"v": 1, "books": [{"id": "physbook", "title": "시험 책", "kind": "book", "chapters": chapters}]}
    files["app/books/books.json"] = json.dumps(index, ensure_ascii=False, indent=1).encode()
    section = {"abi": 1, "sha256": hashlib.sha256(mini).hexdigest(), "calls": ["echo"], "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"]}
    build("BOOKT", 1, ["echo"], ours, pack_api=4, files=files, wasm=section, claim=our_line)
    # 규칙 밖 경로(`data/book/…`)로 교재를 실은 팩 — 팩 안 경로 규칙(`app/…`·`data/tools/<도구>/…`·`data/scene/…`)이 거절해야 한다(교재는 `app/books/` 에만 싣는다).
    bad = {k: v for k, v in files.items() if not k.startswith("app/books/")}
    bad["data/book/physbook/hertz.html"] = pages["hertz"].read_bytes()
    build("BOOKX", 1, ["echo"], ours, pack_api=4, files=bad, wasm=section, claim=our_line)
    # 개인 키로 서명한 교재 팩 — 가져오기 확인 창에 '스크립트가 든 교재를 싣습니다' 한 줄이 더해지는지 본다(설계서 1-4).
    build("BOOKP", 1, ["echo"], other, pack_api=4, files=files, wasm=section, claim=other_line)


def build_replace_packs(ours: Path, other: Path, other_line: str) -> None:
    """팩이 옛 팩을 대신하는 시험 팩(R0716 ①-B). 옛 팩은 WASMA(echo·cats)·WASMB(trap), 같은 wasm·카탈로그를 쓴다."""
    mini = (REPO / "crates/pad-sel/tests/fixtures/wasm/minipack.wasm").read_bytes()
    sha = hashlib.sha256(mini).hexdigest()
    files = {"app/pack.wasm": mini, "app/cat/CAT_A.json": b"{}", "app/cat/CAT_B.json": b"{}",
             "data/tools/echo/tool.json": json.dumps({"id": "echo"}).encode()}

    def section(calls: list[str]) -> dict:
        return {"abi": 1, "sha256": sha, "calls": calls, "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"]}

    full = ["echo", "cats", "trap"]
    both = {"replaces": ["WASMA", "WASMB"]}
    build("RNEW", 1, full, ours, pack_api=4, files=files, wasm=section(full), more=both)  # 옛 둘을 대신함(도구 셋 다 가짐)
    build("RLESS", 1, ["echo", "trap"], ours, pack_api=4, files=files, wasm=section(["echo", "trap"]), more=both)  # cats 를 빠뜨림
    build("ROTHER", 1, full, other, pack_api=4, files=files, wasm=section(full), claim=other_line, more=both)  # 다른 키가 서명 — 우리 팩을 밀어내지 못함
    build("RSELF", 1, full, ours, pack_api=4, files=files, wasm=section(full), more={"replaces": ["rself"]})  # 자기 이름을 대신함 — 모양 오류


def build_mini_pack(ours: Path, our_line: str) -> None:
    """계산하는 wasm 팩 MINI(M8-S9) — 앱·CLI 통합 시험용. 도구 mini 는 길이 x=3 mm 의 두 배(6 mm)를 늘 돌려준다(소스 tests/fixtures/wasm/calcpack.wat).
    서명자가 자기 공개 키를 밝혀(`signer_key`) 우리 키 목록을 비운 시험에서 '처음 보는 개인 키' 로 보인다. 장면 하나(data/scene/tools/mini/x.json)도 싣는다."""
    calc = (REPO / "crates/pad-sel/tests/fixtures/wasm/calcpack.wasm").read_bytes()
    tool = {"id": "mini", "title": "시험 팩 도구", "maker": "MINI", "status": "verified", "scene": {"path": "scene/tools/mini/x.json"},
            "inputs": [{"key": "x", "kind": "number", "label": "길이", "unit": "mm", "value": 1.0}]}
    files = {"app/pack.wasm": calc, "data/tools/mini/tool.json": json.dumps(tool, ensure_ascii=False).encode(), "data/scene/tools/mini/x.json": b'{"n":1}'}
    section = {"abi": 1, "sha256": hashlib.sha256(calc).hexdigest(), "calls": ["mini"], "catalog_dir": None, "catalogs": []}
    build("MINI", 1, ["mini"], ours, pack_api=4, files=files, wasm=section, claim=our_line, more={"maker": "MINI", "version": "v-mini-1", "input_keys": {"mini": ["x"]}})


def build_mini_replacer(ours: Path, our_line: str) -> None:
    """MINI 를 대신하는 계산 팩 MINIR(R0716 ①-B) — 앱 시험이 열린 문서를 둔 채 팩 바꾸기를 본다. MINI 와 같은 도구·wasm, 이름과 `replaces` 만 다르다."""
    calc = (REPO / "crates/pad-sel/tests/fixtures/wasm/calcpack.wasm").read_bytes()
    tool = {"id": "mini", "title": "시험 팩 도구", "maker": "MINI", "status": "verified", "scene": {"path": "scene/tools/mini/x.json"},
            "inputs": [{"key": "x", "kind": "number", "label": "길이", "unit": "mm", "value": 1.0}]}
    files = {"app/pack.wasm": calc, "data/tools/mini/tool.json": json.dumps(tool, ensure_ascii=False).encode(), "data/scene/tools/mini/x.json": b'{"n":1}'}
    section = {"abi": 1, "sha256": hashlib.sha256(calc).hexdigest(), "calls": ["mini"], "catalog_dir": None, "catalogs": []}
    build("MINIR", 1, ["mini"], ours, pack_api=4, files=files, wasm=section, claim=our_line,
          more={"maker": "MINI", "version": "v-minir-1", "input_keys": {"mini": ["x"]}, "replaces": ["MINI"]})


def build_unsigned_packs(ours: Path) -> None:
    """서명 없는 팩과 서명 있는 팩이 섞이는 시험 팩. 서명은 필요 없으니 서명 없는 쪽이 기본이고, 서명이 있는 쪽은 `ours`(오디세이 키 역)로 한 것."""
    nl = chr(10).encode()
    for serial in (50, 100, 200):
        build("NOSIGA", serial, ["nu"], None, files={"app/tools/nu.py": f"# NOSIGA {serial}".encode() + nl, "data/tools/nu/tool.json": b'{"id": "nu"}'})  # 서명 없는 옛 형식 팩 — 판 비교·덮어쓰기
    build("NOSIGA", 300, ["nu"], ours, files={"app/tools/nu.py": b"# NOSIGA 300" + nl, "data/tools/nu/tool.json": b'{"id": "nu"}'})  # 같은 이름을 서명 있는 팩으로 덮음
    build("TESTA", 400, ["alpha"], None)  # 서명 있는 TESTA 를 서명 없는 팩으로 덮음
    mini = (REPO / "crates/pad-sel/tests/fixtures/wasm/minipack.wasm").read_bytes()
    sha = hashlib.sha256(mini).hexdigest()
    def files(tool: str) -> dict[str, bytes]:
        return {"app/pack.wasm": mini, "app/cat/CAT_A.json": b"{}", "app/cat/CAT_B.json": b"{}", f"data/tools/{tool}/tool.json": json.dumps({"id": tool}).encode()}

    def section(calls: list[str]) -> dict:
        return {"abi": 1, "sha256": sha, "calls": calls, "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"]}

    full = ["echo", "cats", "trap"]
    build("UNSA", 1, ["echo", "cats"], None, pack_api=4, files=files("echo"), wasm=section(["echo", "cats"]))
    build("UNSB", 1, ["trap"], None, pack_api=4, files=files("trap"), wasm=section(["trap"]))
    build("UNEW", 1, full, None, pack_api=4, files=files("echo"), wasm=section(full), more={"replaces": ["UNSA", "UNSB"]})  # 서명 없는 팩이 서명 없는 옛 둘을 대신함
    build("RNEWU", 1, full, None, pack_api=4, files=files("echo"), wasm=section(full), more={"replaces": ["WASMA", "WASMB"]})  # 서명 없는 팩이 서명 있는 옛 둘을 대신함
    build("RNEWV", 1, full, ours, pack_api=4, files=files("echo"), wasm=section(full), more={"replaces": ["UNSA", "UNSB"]})  # 서명 있는 팩이 서명 없는 옛 둘을 대신함


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    keys = {stem: ensure_key(stem) for stem in STEMS}
    (ours, our_line), (other, other_line), (third, third_line) = ((key, pub.splitlines()[1]) for key, pub in keys.values())
    steps = {
        "base": lambda: build_base_packs(ours, other, other_line, third, third_line),
        "wasm": lambda: build_wasm_packs(ours),
        "replace": lambda: (build_replace_packs(ours, other, other_line), build_mini_replacer(ours, our_line)),
        "book": lambda: build_book_pack(ours, our_line, other, other_line),
        "mini": lambda: build_mini_pack(ours, our_line),
        "unsigned": lambda: build_unsigned_packs(ours),
    }
    want = sys.argv[1:] or list(steps)
    if unknown := set(want) - set(steps):
        raise SystemExit(f"모르는 묶음: {sorted(unknown)} — {', '.join(steps)} 중 하나")
    pubs = {OUT / f"{stem}.pub": pub.encode() for stem, (_, pub) in keys.items()}
    if any(not path.exists() or path.read_bytes() != pub for path, pub in pubs.items()):
        want = list(steps)
    for name in want:
        steps[name]()
    for path, pub in pubs.items():   # 팩을 다 만든 뒤에 바꾼다 — 중간에 멈추면 다음 실행이 다시 모두 만든다
        path.write_bytes(pub)
    print(sorted(p.name for p in OUT.iterdir()))


if __name__ == "__main__":
    main()
