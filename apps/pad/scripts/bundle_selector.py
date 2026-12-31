"""셀렉터 wasm 팩 묶기(M8-S6, R0647 · R0716 ①-C): 셀렉터 폴더(비공개 저장소 ErgoPacks 의 `packs/`)의 지정 판에서 팩 wasm 과 그 자료를 모아 '팩 폴더'로 묶는다. 팩 구성(어느 maker 가 어느 팩인지)은 셀렉터 `webapp/tools/packs.json` 이 정하고, 내 선정기(MYSEL)는 여기서 더한다.
`--pack <이름>`(여러 번)으로 팩을 골라 묶는다(R0768) — 고르지 않은 팩의 wasm·도구·입력 계약은 요구하지 않는다. 안 주면 packs.json 의 모든 줄이고, 내 선정기는 `--pack MYSEL` 로 고를 때만 넣는다.

    python3 scripts/bundle_selector.py --out <새 폴더> --wasm-dir <wasm 폴더>
    python3 scripts/bundle_selector.py --out <새 폴더> --build
  `--selector <폴더>` 로 다른 체크아웃(저장소 맨 위나 그 하위 폴더)을, `--rev <태그 또는 커밋>` 으로 기대하는 판을 준다(기본은 이 저장소 옆에 받아 둔 `ErgoPacks/packs` 와 HEAD, 다른 자리면 환경변수 ERGO_PACKS).

- 파이썬 엔진은 더 없다. 팩은 `pack_api` 4 — 안에 `app/pack.wasm`(셀렉터 `rust/pack-*` 를 wasm32 로 번역한 것, ABI v1 — 부품·설계북은 옛 제조사 크레이트 여럿을 한 인스턴스에 담은 묶음 크레이트)과 그 팩이 읽는 자료가 든다(docs/설계도.md 'M8-S3·S6').
  내 선정기 `pack_mysel.wasm` 은 제조사 도구가 아니라 packs.json 에 없다 — `MYSEL_PACK`(이름·한도)으로 묶는다. 화면이 패드에 있어 tool.json·입력 계약은 싣지 않는다.
- wasm 은 셀렉터 체크아웃에서 만든 것을 받는다: `--build` 는 그 저장소의 `scripts/build_packs_wasm.sh` 로 만들고(약 4분), `--wasm-dir` 은 이미 만든 폴더(`pack_<이름>.wasm` 들)를 받는다.
  어느 쪽이든 sha256 목록(`--sums`, 없으면 `<wasm 폴더>/../SHA256SUMS`·`<wasm 폴더>/SHA256SUMS`)이 있으면 모든 팩 wasm 이 그 목록과 같아야 한다.
  wasm 파일 이름은 packs.json 의 `crate` 에서 나온다(`pack-parts` → `pack_parts.wasm`). `--build` 에 목록을 주면 '다시 빌드했을 때 같은 바이트인가' 점검이 된다.
- 셀렉터 체크아웃의 HEAD 가 --rev 와 같고 셀렉터 폴더의 추적 파일이 깨끗해야 한다. 자료·tool.json·그림은 작업 폴더가 아니라 `git archive <커밋>:<폴더>` 로 푼 사본(<out>.src, 끝나면 지움)에서만 모은다.
- 팩 판 번호는 셀렉터가 저장소 맨 위면 태그(없으면 커밋 12자), 하위 폴더면 늘 커밋 12자다 — 앱 릴리스 태그가 팩 판이 되지 않게.
- 팩 소개: 팩 wasm 이 스스로 밝히는 `pack_info()`(도구·자료 글로브·카탈로그 파일 이름)를 패드 호스트로 읽는다(`--info-cmd`, 기본 `cargo run -q --release -p pad-sel --features wasmtime --example wasm_info --`,
  환경변수 PAD_WASM_INFO 로 바꿀 수 있다). 도구 이름·글로브를 손으로 옮겨 적지 않는다. 이 소개와 `webapp/tools/*/tool.json` 의 도구 목록이 팩마다 같아야 한다.
- 팩 구성: `webapp/tools/packs.json` 한 곳이 원본이다(tool.json 의 `maker` → 팩 이름). 한 maker 가 두 팩에 있거나 어느 팩에도 없으면 실패한다(고르지 않은 팩의 것도 — 구성 자체는 늘 전부 본다). 팩마다 `replaces`(이 팩이 대신하는 옛 팩 이름, 패드가 한 번 묻고 옛 팩을 지운다)·`limits`(wasm 한도 덮어쓰기)·`tool_limits`(요청 이름별 연료 상한, 그 요청만 팩 한도 대신 쓴다)를 pack.json 에 옮긴다. 모르는 키(오타)는 여기서 막는다 — 앱은 모르는 키를 무시한다(R0768).
- 계산기 화면(R0768): 셀렉터 사본의 `screens/<폴더>/screens.json` 이 적은 화면을 그 도구가 든 팩의 `app/screens/<id>.html` 한 파일로 묶고(`screen_html.py`) pack.json `screens` 에 적는다. 화면이 없는 팩에는 그 키가 없다.
- 입력 계약(`input_keys`)은 셀렉터 도구 모듈의 WEB_KEYS 라 그 저장소 파이썬 모듈(`bridge`)에서 읽는다 — `native_only` 가 아닌 도구가 든 팩을 묶을 때만이고, 그때는 셀렉터 `requirements.txt` 를 깐 파이썬으로 돌린다.
- 지문 `abi_api_sha256`(scripts/pack_api.json): 셀렉터 `rust/pack-core/src/abi.rs` 의 sha256 과 `ABI_VERSION` 값. 호스트·팩 사이 약속이 바뀌었는데 번호가 그대로면 묶기가 실패한다.
- 결과 배치: <out>/packs/<이름>/{pack.json, app/pack.wasm, app/<자료>…, data/tools/<도구 이름>/{tool.json,figure.json}, data/scene/…}, <out>/bundle.json(어디서 무엇을 만들었는지)
  + <out>/tool_packs.json(도구 id → 팩 이름 표 — 부품 → PARTS, 설계북 → BOOK. packs.json 에 `"private": true` 인 팩은 뺀다). 패드는 지금 내놓는 팩의 표를 `crates/pad-sel/data/tool_packs.json` 에 두고 exe 에 넣는다 — 묶음이 그 표와 어긋나면 출력 폴더를 만들기 전에 멈춘다(`check_guide`). 표에 아직 없는 새 도구는 경고만 한다 — 새 계산기 팩은 앱을 고치지 않고 낸다(R0768).
  걷은 옛 도구(`crates/pad-core/data/retired_tools.json`)를 그때 팩 이름으로 다시 묶는 것과 내 선정기는 안내하지 않으므로 어긋남이 아니다.
  (scripts/make_packs.py 가 이 폴더로 서명 없는 .odpack 을 만든다)
- 교재(교재 팩 설계서 S2, docs/교재-팩.md 1-2): 지정 커밋 사본에 `webapp/books/` 가 있으면 BOOK 팩의 `app/books/` 로 그대로 복사한다 — 팩 규약(`pack_api` 4·ABI)은 그대로이고 팩 안 경로 규칙(`app/…`)만으로 들어간다.
  `webapp/books/books.json` 이 색인이고(패드는 거기 적힌 html 만 내준다), 장마다 적힌 `sha256`(있으면 `bytes` 도)을 파일에서 다시 계산해 대조한다 — 어긋나면 묶기가 멈춘다. 폴더가 없으면 아무것도 바뀌지 않는다.
- 산출물은 저장소에 커밋하지 않는다: --out 이 이 저장소 안이면 거절한다.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib
import io
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

import screen_html

PAD_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = PAD_ROOT.parents[1]
#: 셀렉터 폴더 — 팩 원본은 비공개 저장소 ErgoPacks 에 있다. 이 저장소 옆에 받아 두거나 ERGO_PACKS 로 준다.
SELECTOR = Path(os.environ.get("ERGO_PACKS") or REPO_ROOT.parent / "ErgoPacks" / "packs")
PACK_FORMAT = 1
#: 팩 규약 번호와 ABI 지문 `[사용자 2026-11-22 R0647]` — 공용 약속(abi.rs·ABI_VERSION)이 바뀌었는데 번호가 그대로면 묶기가 실패한다.
PACK_API_FILE = Path(__file__).with_name("pack_api.json")
#: 팩 구성 원본(셀렉터 사본 안 경로) — 팩 이름·제목·크레이트(= wasm 파일 이름)·maker 목록·대신할 옛 팩·한도 덮어쓰기 `[사용자 2026-12-01 R0716 ①]`.
PACKS_FILE = "webapp/tools/packs.json"
PACK_KEYS = {"name", "title", "crate", "makers", "replaces", "limits", "tool_limits", "private"}
#: 계산기 화면 폴더(셀렉터 사본 안) — `<폴더>/screens.json` 마다 한 묶음
SCREENS_SRC = "screens"
#: pack.json `replaces` 에 적을 수 있는 이름 수 상한 — 호스트(pack.rs `MAX_REPLACES`)와 같은 값이어야 한다.
MAX_REPLACES = 8
#: packs.json 의 crate → wasm 파일: `pack-<이름>`(소문자·숫자·`-`) → `pack_<이름>.wasm`.
CRATE_NAME = re.compile(r"pack-[a-z0-9]+(?:-[a-z0-9]+)*\Z")
#: 내 선정기 팩(packs.json 밖) — 사용자가 만든 정의의 식을 풀어 재귀가 깊으므로 한도와 호출 스레드 스택이 다른 팩보다 크다.
MYSEL_TOOL = "mysel"
MYSEL_PACK = {"name": "MYSEL", "title": "내 선정기 계산", "crate": "pack-mysel", "wasm": "pack_mysel.wasm", "makers": [], "replaces": [], "private": False,
              "limits": {"max_fuel": 60_000_000_000, "max_call_depth": 8000, "max_stack_kib": 1024}, "call_stack_kib": 16384}
#: 화면이 패드에 있는 도구: tool.json 에 maker 가 없는 도구는 이 목록 안이어야 한다(nodeflow 는 앱이, mysel 은 MYSEL 팩이 계산한다).
BUILTIN_TOOLS = ("nodeflow", MYSEL_TOOL)
#: 설계북 팩 이름 — 이 팩의 도구는 카드 그림이 따로 가므로 도구 구조 그림(figure.json)을 싣지 않는다.
BOOK = "BOOK"
#: 교재 폴더(셀렉터 사본 안)와 그것이 놓일 팩 안 경로 — 팩 안 경로 규칙 `app/…` 안이라 `pack_api` 를 올리지 않는다(교재 팩 설계서 1-1).
BOOKS_SRC = "webapp/books"
BOOKS_DST = "app/books"
BOOKS_INDEX = "books.json"
#: 교재 파일 하나의 상한 — 패드가 내주는 쪽(crates/pad-plugin/src/book_serve.rs `MAX_BOOK_BYTES`)과 같은 값이어야 한다 [AI 제안 — 가장 큰 후보인 LLM 그로킹이 1.25 MB].
MAX_BOOK_BYTES = 16 * 1024 * 1024
BOOK_ID = re.compile(r"[a-z][a-z0-9_-]{0,47}\Z")
#: 책·장 제목 글자 수 상한과 경로 조각 수·색인 크기 — 패드(book_serve.rs `MAX_TITLE_CHARS`·`valid_rel`·`MAX_INDEX_BYTES`)와 같아야 한다.
MAX_BOOK_TITLE = 200
MAX_BOOK_PARTS = 4
MAX_BOOK_INDEX_BYTES = 1024 * 1024
BOOK_PART = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*\Z")
HEX_COLOR = re.compile(r"#[0-9a-fA-F]{6}\Z")
PACK_NAME = re.compile(r"[A-Za-z][A-Za-z0-9_]*\Z")
TOOL_PACKS_REPO = "crates/pad-sel/data/tool_packs.json"   # 패드 저장소에 두고 exe 에 넣는 안내 표(지금 내놓는 팩)
RETIRED_TOOLS_REPO = "crates/pad-core/data/retired_tools.json"   # 걷은 옛 도구 → 그때 팩
ABI_RS = "rust/pack-core/src/abi.rs"
ABI_LIB = "rust/pack-core/src/lib.rs"
BUILD_SCRIPT = "scripts/build_packs_wasm.sh"
KST = timezone(timedelta(hours=9))
#: pack.json `wasm.limits` 기본 — 모든 팩이 같은 값(wasmtime 기본)이고 packs.json 의 `limits` 가 팩마다 덮는다(부품 팩은 `max_memory_mib` 128). 근거: M8-S2 에서 이 값으로 다섯 팩의 셀렉터 말뭉치 620건(도구마다 16건 안팎)이 한도 오류 없이 파이썬과 같게 돌았다
#: (연료는 wasmtime 실측 최대 4.46×10^8 의 약 22배). `call_stack_kib` 는 넣지 않는다 — S2 도 호출 스레드를 따로 키우지 않고 통과했다(내 선정기만 값 스택이 커서 `MYSEL_PACK` 에 따로 둔다). 값이 바뀌면 설계도 근거도 바꾼다.
#: pack.json `wasm.tool_limits` 한 요청의 연료 상한 — 패드 `wasm_decl::MAX_TOOL_FUEL` 과 같은 값
MAX_TOOL_FUEL = 500_000_000_000
WASM_LIMITS = {"max_fuel": 10_000_000_000, "max_memory_mib": 64, "max_call_depth": 200, "max_stack_kib": 256}


def fail(msg: str):
    raise SystemExit(msg)


def git(selector: Path, *args: str) -> str:
    out = subprocess.run(["git", "-C", str(selector), *args], capture_output=True, text=True, encoding="utf-8")
    if out.returncode:
        raise SystemExit(f"git {' '.join(args)} 실패: {out.stderr.strip()}")
    return out.stdout.strip()


def checkout_info(selector: Path, rev: str) -> dict:
    """HEAD 가 rev 이고 셀렉터 폴더의 추적 파일이 깨끗한지 확인하고 {commit, tag, describe}. 하위 폴더면 tag 는 None(저장소의 태그는 앱 릴리스 것)."""
    commit = git(selector, "rev-parse", "--verify", f"{rev}^{{commit}}")
    if git(selector, "rev-parse", "HEAD") != commit:
        raise SystemExit(f"셀렉터 체크아웃의 HEAD 가 {rev}({commit[:12]}) 가 아니다 — 그 판을 체크아웃한 뒤 다시 돌린다")
    if git(selector, "status", "--porcelain", "--untracked-files=no", "--", "."):
        raise SystemExit("셀렉터 체크아웃에 커밋하지 않은 변경이 있다")
    if git(selector, "rev-parse", "--show-prefix"):
        return {"commit": commit, "tag": None, "describe": commit[:12]}
    tags = git(selector, "tag", "--points-at", commit).split()
    return {"commit": commit, "tag": tags[0] if tags else None, "describe": git(selector, "describe", "--tags", "--always")}


def untracked_files(selector: Path) -> list[str]:
    """작업 폴더에 있는 추적 안 하는 파일(무시 규칙 밖) — 묶음에서 빠진다는 경고용."""
    out = git(selector, "status", "--porcelain", "--untracked-files=all", "--", ".")
    return [line[3:] for line in out.splitlines() if line.startswith("?? ")]


def export_commit(selector: Path, commit: str, dest: Path) -> None:
    """지정 커밋에서 셀렉터 폴더의 추적 파일만 dest 에 푼다(git archive). dest 는 없어야 한다.
    `<커밋>:<하위 폴더>` 로 그 폴더의 트리만 준다 — 커밋째 주면 맨 위 .gitattributes 의 `export-ignore` 가 걸려 빌 수 있다. 줄끝은 packs/.gitattributes 가 정한다."""
    top, prefix = git(selector, "rev-parse", "--show-toplevel"), git(selector, "rev-parse", "--show-prefix")
    data = subprocess.run(["git", "-C", top, "archive", "--format=tar", f"{commit}:{prefix}"], capture_output=True)
    if data.returncode:
        raise SystemExit(f"git archive 실패: {data.stderr.decode('utf-8', 'replace').strip()}")
    dest.mkdir(parents=True)
    with tarfile.open(fileobj=io.BytesIO(data.stdout)) as tar:
        tar.extractall(dest, filter="data")


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def file_rows(out: Path, paths) -> list[dict]:
    rows = [{"path": p.relative_to(out).as_posix(), "bytes": p.stat().st_size, "sha256": sha256_file(p)} for p in paths]
    return sorted(rows, key=lambda r: r["path"])   # 글자 순(Path 정렬은 Windows 에서 대소문자를 가리지 않는다)


def write_json(path: Path, data, indent: int | None = 1, **kw) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, ensure_ascii=False, indent=indent, **kw) + "\n", encoding="utf-8", newline="\n")


# ---- 팩 규약 번호·ABI 지문 ----

def abi_version(lib_rs: str) -> int:
    """pack-core/src/lib.rs 의 `pub const ABI_VERSION: u32 = N;`."""
    m = re.search(r"^pub const ABI_VERSION: u32 = (\d+);", lib_rs, re.M)
    if not m:
        fail(f"{ABI_LIB} 에서 ABI_VERSION 을 찾지 못했다")
    return int(m.group(1))


def abi_api_sha256(abi_rs: bytes, version: int) -> str:
    """ABI 지문(설계도 M8-S6): 두 줄 "pack-core/src/abi.rs <줄끝 LF 로 맞춘 파일의 sha256>"·"ABI_VERSION <번호>" 를 \\n 으로 이은 글자의 sha256.
    호스트가 읽는 내보내기 이름·인자·반환 꼴은 abi.rs 가, 번호는 lib.rs 의 상수가 정한다."""
    body = hashlib.sha256(abi_rs.replace(b"\r\n", b"\n")).hexdigest()
    return hashlib.sha256(f"pack-core/src/abi.rs {body}\nABI_VERSION {version}".encode("utf-8")).hexdigest()


def tree_abi(tree: Path) -> tuple[int, str]:
    """(ABI 번호, ABI 지문) — 셀렉터 사본에서."""
    for rel in (ABI_RS, ABI_LIB):
        if not (tree / rel).is_file():
            fail(f"셀렉터 사본에 {rel} 가 없다 — wasm 팩 ABI 를 가진 판이 아니다")
    version = abi_version((tree / ABI_LIB).read_text(encoding="utf-8"))
    return version, abi_api_sha256((tree / ABI_RS).read_bytes(), version)


def check_pack_api(computed: str, path: Path = PACK_API_FILE) -> int:
    """pack_api.json 의 지문이 이번 묶기가 계산한 값과 같아야 한다(번호만 같고 지문이 다르면 통과하지 않는다). 팩 규약 번호를 돌려준다."""
    spec = json.loads(path.read_text(encoding="utf-8"))
    if spec.get("abi_api_sha256") != computed:
        fail(f"ABI 가 바뀜 — pack_api 를 올리고 지문을 새로 적으세요: {path} (pack_api {spec.get('pack_api')}) 의 abi_api_sha256 은 {spec.get('abi_api_sha256')}, 이번 묶기가 계산한 값은 {computed}")
    return spec["pack_api"]


# ---- 팩 구성(packs.json) ----

def read_packs(tree: Path) -> list[dict]:
    """셀렉터 사본의 `webapp/tools/packs.json` → 팩 목록 [{name, title, crate, wasm, makers, replaces, limits, private}](파일 순서, 끝에 `MYSEL_PACK`). 모양·겹침이 틀리면 모두 실패.
    한 maker 가 두 팩에 있으면 실패(어느 팩에도 없는 maker 는 `tool_pack` 이 도구를 읽을 때 실패). `replaces` 는 지금 팩 이름과 겹치지 않는 옛 팩 이름이다."""
    path = tree / PACKS_FILE
    if not path.is_file():
        fail(f"셀렉터 사본에 {PACKS_FILE} 가 없다 — 팩 구성이 든 판이 아니다(R0716 ① 이전 판은 옛 묶음기로 묶는다)")
    try:
        top = json.loads(path.read_text(encoding="utf-8"))
    except ValueError as e:
        fail(f"{PACKS_FILE} 를 읽지 못했다(JSON 이 아니다): {e}")
    rows = top.get("packs") if isinstance(top, dict) else None
    if not isinstance(rows, list) or not rows:
        fail(f"{PACKS_FILE} 맨 위가 {{\"packs\": [...]}} 가 아니거나 팩이 하나도 없다")
    packs, seen_names, seen_makers, seen_wasm = [], {MYSEL_PACK["name"].lower()}, {}, {MYSEL_PACK["wasm"]}
    for i, row in enumerate(rows):
        where = f"{PACKS_FILE} 의 {i + 1}번째 팩"
        if not isinstance(row, dict):
            fail(f"{where}: 객체가 아니다")
        if unknown := sorted(set(row) - PACK_KEYS):
            fail(f"{where}: 모르는 키 {', '.join(unknown)}")
        name, title, crate, makers = row.get("name"), row.get("title"), row.get("crate"), row.get("makers")
        if not isinstance(name, str) or not PACK_NAME.match(name):
            fail(f"{where}: name 이 팩 이름으로 쓸 수 없다: {name!r}")
        where = f"{PACKS_FILE} 의 팩 {name}"
        if name.lower() in seen_names:
            fail(f"{where}: 이름이 겹친다(대소문자 무시)")
        seen_names.add(name.lower())
        if not isinstance(title, str) or not title.strip():
            fail(f"{where}: title 이 없다")
        if not isinstance(crate, str) or not CRATE_NAME.match(crate):
            fail(f"{where}: crate 가 `pack-<이름>` 꼴이 아니다: {crate!r}")
        wasm = f"pack_{crate.removeprefix('pack-').replace('-', '_')}.wasm"
        if wasm in seen_wasm:
            fail(f"{where}: crate {crate} 가 다른 팩과 같은 wasm({wasm})을 가리킨다")
        seen_wasm.add(wasm)
        if not isinstance(makers, list) or not makers or not all(isinstance(m, str) and m for m in makers) or len(set(makers)) != len(makers):
            fail(f"{where}: makers 가 비었거나 문자열 배열이 아니거나 겹친다")
        for m in makers:
            if m in seen_makers:
                fail(f"maker {m!r} 가 두 팩({seen_makers[m]}·{name})에 있다 — {PACKS_FILE}")
            seen_makers[m] = name
        replaces = row.get("replaces", [])
        if (not isinstance(replaces, list) or not all(isinstance(r, str) and PACK_NAME.match(r) for r in replaces)
                or len({r.lower() for r in replaces}) != len(replaces) or len(replaces) > MAX_REPLACES):
            fail(f"{where}: replaces 가 올바르지 않다(겹치지 않는 팩 이름 {MAX_REPLACES}개 이하)")
        limits = row.get("limits", {})
        if not isinstance(limits, dict) or any(k not in WASM_LIMITS for k in limits) or not all(isinstance(v, int) and not isinstance(v, bool) and v > 0 for v in limits.values()):
            fail(f"{where}: limits 가 올바르지 않다(키는 {', '.join(WASM_LIMITS)} 중 하나, 값은 양의 정수)")
        tool_limits = row.get("tool_limits", {})
        if (not isinstance(tool_limits, dict) or not all(isinstance(v, dict) and set(v) == {"max_fuel"} and isinstance(v["max_fuel"], int)
                                                          and not isinstance(v["max_fuel"], bool) and 0 < v["max_fuel"] <= MAX_TOOL_FUEL for v in tool_limits.values())):
            fail(f"{where}: tool_limits 가 올바르지 않다(요청 이름 → {{\"max_fuel\": 1..{MAX_TOOL_FUEL}}})")
        private = row.get("private", False)
        if not isinstance(private, bool):
            fail(f"{where}: private 는 true·false 여야 한다")
        packs.append({"name": name, "title": title, "crate": crate, "wasm": wasm, "makers": makers, "replaces": replaces, "limits": limits, "tool_limits": tool_limits, "private": private})
    packs.append(MYSEL_PACK)
    names = {p["name"].lower() for p in packs}
    for p in packs:
        if clash := sorted(r for r in p["replaces"] if r.lower() in names):
            fail(f"{PACKS_FILE} 의 팩 {p['name']}: replaces {clash} 는 지금 있는 팩 이름이다 — 대신할 옛 팩 이름이어야 한다")
    return packs


def select_packs(packs: list[dict], names: list[str] | None) -> list[dict]:
    """`--pack` 이 고른 팩(`read_packs` 순서). 안 주면 packs.json 의 모든 줄 — 내 선정기는 이름을 골라야 들어간다."""
    if not names:
        return [p for p in packs if p is not MYSEL_PACK]
    if unknown := sorted(set(names) - {p["name"] for p in packs}):
        fail(f"--pack 에 없는 팩 이름: {', '.join(unknown)} (있는 것: {', '.join(p['name'] for p in packs)})")
    return [p for p in packs if p["name"] in names]


# ---- wasm 받기·대조 ----

def read_sums(path: Path) -> dict[str, str]:
    """`sha256sum` 꼴 목록(`<sha256>  <경로>`) → {파일 이름: sha256}. 경로는 이름만 본다(wasm/pack_x.wasm → pack_x.wasm). wasm 이 아닌 줄은 건너뛴다."""
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        parts = line.split(None, 1)
        if len(parts) == 2 and re.fullmatch(r"[0-9a-f]{64}", parts[0]) and parts[1].strip().lstrip("*").endswith(".wasm"):
            out[Path(parts[1].strip().lstrip("*")).name] = parts[0]
    if not out:
        fail(f"sha256 목록에 wasm 줄이 없다: {path}")
    return out


def find_sums(wasm_dir: Path, given: Path | None) -> Path | None:
    if given is not None:
        return given
    return next((p for p in (wasm_dir.parent / "SHA256SUMS", wasm_dir / "SHA256SUMS") if p.is_file()), None)


def collect_wasm(wasm_dir: Path, sums: dict[str, str] | None, packs: list[dict]) -> dict[str, Path]:
    """팩 이름 → wasm 파일. 모든 팩의 wasm 이 있어야 하고, 목록이 있으면 sha256 이 같아야 한다(어긋난 파일을 모두 적는다)."""
    wanted = [p["wasm"] for p in packs]
    if missing := [n for n in wanted if not (wasm_dir / n).is_file()]:
        fail(f"wasm 폴더에 없다: {', '.join(missing)} ({wasm_dir})")
    if sums is not None:
        bad = []
        for n in wanted:
            if n not in sums:
                bad.append(f"{n}: sha256 목록에 없음")
            elif sha256_file(wasm_dir / n) != sums[n]:
                bad.append(f"{n}: 목록 {sums[n][:12]}… ≠ 실제 {sha256_file(wasm_dir / n)[:12]}…")
        if bad:
            fail("wasm 이 sha256 목록과 다르다 — " + "; ".join(bad))
    return {p["name"]: wasm_dir / p["wasm"] for p in packs}


def build_wasm(selector: Path, out: Path, crates: list[str] | None = None) -> Path:
    """셀렉터 체크아웃의 scripts/build_packs_wasm.sh 로 wasm 을 만든다(`crates` 가 있으면 그 팩만 하나씩, 없으면 전부). 돌려주는 값 = <out>/wasm. 빌드 산출 target 은 CARGO_TARGET_DIR(없으면 <out>/target)."""
    script = selector / BUILD_SCRIPT
    if not script.is_file():
        fail(f"셀렉터에 {BUILD_SCRIPT} 가 없다 — 이 판은 --build 를 못 쓴다(--wasm-dir 로 만든 폴더를 준다)")
    for only in [[c.removeprefix("pack-")] for c in crates] if crates else [[]]:
        r = subprocess.run(["bash", str(script), str(out), *only], text=True, encoding="utf-8", stdout=sys.stderr)
        if r.returncode:
            fail(f"wasm 빌드 실패(종료 {r.returncode})")
    return out / "wasm"


# ---- 팩 소개(pack_info) ----

def default_info_cmd() -> list[str]:
    env = os.environ.get("PAD_WASM_INFO")
    return shlex.split(env) if env else ["cargo", "run", "-q", "--release", "-p", "pad-sel", "--features", "wasmtime", "--example", "wasm_info", "--"]


def read_pack_info(wasm: dict[str, Path], info_cmd: list[str]) -> dict[str, dict]:
    """팩 이름 → `pack_info()` 객체. 패드 호스트의 wasm_info 예제를 부른다(출력은 [{file, info|error}] JSON, 인자 순서대로)."""
    names = list(wasm)
    r = subprocess.run([*info_cmd, *[str(wasm[n]) for n in names]], capture_output=True, text=True, encoding="utf-8", cwd=PAD_ROOT)
    if r.returncode:
        fail(f"팩 소개를 읽지 못했다(종료 {r.returncode}): {r.stderr.strip()[-600:]}")
    try:
        rows = json.loads(r.stdout)
    except ValueError:
        fail(f"팩 소개 출력이 JSON 이 아니다: {r.stdout[:200]!r}")
    if not isinstance(rows, list) or len(rows) != len(names):
        fail(f"팩 소개 출력이 팩 수({len(names)})와 다르다")
    out = {}
    for name, row in zip(names, rows):
        if not isinstance(row, dict) or not isinstance(row.get("info"), dict):
            fail(f"{name}: 팩 소개를 읽지 못했다 — {row.get('error') if isinstance(row, dict) else row}")
        out[name] = row["info"]
    return out


def info_tools(info: dict) -> list[str]:
    """소개의 요청 이름(`<도구>`·`<도구>:candidates`) → 도구 이름(중복 없이 소개 순서)."""
    seen: list[str] = []
    for t in info.get("tools", []):
        base = t.removesuffix(":candidates")
        if base not in seen:
            seen.append(base)
    return seen


# ---- 도구 → 팩 ----

def tool_pack(maker: str | None, packs: list[dict]) -> str | None:
    """tool.json 의 maker → 도구의 팩 이름(packs.json 의 makers 에서 찾는다. maker 가 없으면 None = 화면이 패드에 있는 도구). 어느 팩에도 없는 maker 는 실패."""
    if maker is None:
        return None
    for p in packs:
        if maker in p["makers"]:
            return p["name"]
    fail(f"tool.json 의 maker {maker!r} 가 {PACKS_FILE} 의 어느 팩에도 없다")


def read_tool_specs(tree: Path, packs: list[dict]) -> dict[str, dict]:
    """`webapp/tools/<폴더>/tool.json` 전부 → {폴더: {name(엔진이 부르는 이름 = web_id 없으면 id), pack, spec, src}}. maker 가 없는 도구는 BUILTIN_TOOLS 안이어야 한다."""
    out = {}
    for src in sorted((tree / "webapp/tools").glob("*/tool.json")):
        stem = src.parent.name
        try:
            spec = json.loads(src.read_text(encoding="utf-8"))
        except ValueError as e:
            fail(f"{src.relative_to(tree).as_posix()}: JSON 이 아니다: {e}")
        name = spec.get("web_id") or spec.get("id") or stem
        pack = tool_pack(spec.get("maker"), packs)
        if pack is None and name not in BUILTIN_TOOLS:
            fail(f"도구 {name}: tool.json 에 maker 가 없는데 패드에 화면이 있는 도구({', '.join(BUILTIN_TOOLS)})도 아니다")
        out[stem] = {"name": name, "pack": pack, "spec": spec, "src": src}
    return out


def check_tools_match(specs: dict[str, dict], infos: dict[str, dict]) -> dict[str, list[str]]:
    """팩마다 wasm 소개의 도구 = tool.json 이 그 팩이라고 한 도구(MYSEL 은 늘 `mysel` 하나). 어긋나면 모두 적어 실패. 돌려주는 값 = {팩: 정렬한 도구 이름}."""
    by_pack: dict[str, set[str]] = {n: {MYSEL_TOOL} if n == MYSEL_PACK["name"] else set() for n in infos}
    for s in specs.values():
        if s["pack"] is not None:
            if s["pack"] not in by_pack:
                fail(f"도구 {s['name']} 의 팩 {s['pack']} 에 wasm 이 없다")
            by_pack[s["pack"]].add(s["name"])
    errors = []
    for name, info in infos.items():
        declared = set(info_tools(info))
        if declared != by_pack[name]:
            errors.append(f"{name}: wasm 에만 {sorted(declared - by_pack[name])} · tool.json 에만 {sorted(by_pack[name] - declared)}")
    if errors:
        fail("팩 wasm 소개의 도구와 tool.json 이 다르다 — " + "; ".join(errors))
    return {n: sorted(v) for n, v in by_pack.items()}


TOOL_PACKS_FILE = "tool_packs.json"


def tool_pack_table(tools: dict[str, list[str]]) -> dict[str, str]:
    """도구 id → 팩 이름 표(팩을 안 가져온 도구가 어느 팩에 든 도구인지 알리는 안내용 — 도구 id 와 팩 이름만, 카탈로그 값 없음). 한 도구가 두 팩에 있으면 실패."""
    table: dict[str, str] = {}
    for pack in sorted(tools):
        for tool in tools[pack]:
            if tool in table:
                fail(f"도구 {tool} 가 두 팩({table[tool]}·{pack})에 있다")
            table[tool] = pack
    return dict(sorted(table.items()))


def load_guide(root: Path = PAD_ROOT) -> tuple[dict[str, str], dict[str, str]]:
    """(안내 표, 걷은 옛 도구 → 그때 팩) — 패드 저장소의 두 파일."""
    return tuple(json.loads((root / rel).read_text(encoding="utf-8")) for rel in (TOOL_PACKS_REPO, RETIRED_TOOLS_REPO))


def check_guide(table: dict[str, str], packs: set[str], guide: dict[str, str], retired: dict[str, str]) -> None:
    """이번 묶음의 도구 → 팩 표가 패드의 안내 표와 어긋나면 모두 적어 멈춘다. `packs` = 이번에 묶는 공개 팩 이름.
    표에도 걷은 도구에도 없는 새 도구는 경고만 한다(팩을 안 가져온 문서에 안내가 안 나올 뿐이다). 걷은 옛 도구는 그때 팩 이름으로 다시 묶을 때만 넘어간다."""
    if new := sorted(t for t, p in table.items() if p != MYSEL_PACK["name"] and t not in guide and t not in retired):
        print(f"경고: 패드의 안내 표({TOOL_PACKS_REPO})에 없는 도구 {', '.join(new)} — 이 팩이 없는 PC 에서 어느 팩인지 안내하지 못한다", file=sys.stderr)
        table = {t: p for t, p in table.items() if t not in new}
    wrong = {f"{t}: 묶음 {p} · 안내 표 {guide.get(t, '없음')}" for t, p in table.items()
             if p != MYSEL_PACK["name"] and guide.get(t) != p and not (t not in guide and retired.get(t) == p)}
    wrong |= {f"{t}: 묶음 {table.get(t, '없음')} · 안내 표 {p}" for t, p in guide.items() if p in packs and table.get(t) != p}
    if wrong:
        fail(f"패드의 안내 표({TOOL_PACKS_REPO})가 묶음과 어긋난다 — 표를 묶음에 맞게 고친 뒤 다시 묶는다(걷은 도구를 새로 내놓는 것이면 {RETIRED_TOOLS_REPO} 에서도 뺀다): " + "; ".join(sorted(wrong)))


def collect_screens(tree: Path, tools: dict[str, list[str]], known: set[str]) -> dict[str, tuple[list[dict], dict[str, bytes]]]:
    """팩마다 (pack.json `screens`, {팩 안 경로: html}). `known` = packs.json 의 모든 팩의 도구 — 거기에 없는 도구의 화면은 오타로 보고 멈춘다."""
    out: dict[str, tuple[list[dict], dict[str, bytes]]] = {name: ([], {}) for name in tools}
    owner: dict[str, str] = {}
    for path in sorted((tree / SCREENS_SRC).glob("*/screens.json")):
        folder = path.parent
        for s in screen_html.read_screens(folder)["screens"]:
            if s["tool"] not in known:
                fail(f"{SCREENS_SRC}/{folder.name}: 화면 {s['id']} 의 도구 {s['tool']} 는 어느 팩에도 없다")
            if s["tool"] in owner:
                fail(f"{SCREENS_SRC}/{folder.name}: 도구 {s['tool']} 의 화면이 둘이다({owner[s['tool']]})")
            owner[s["tool"]] = folder.name
        for name, (rows, files) in out.items():
            more, html = screen_html.pack_screens(folder, set(tools[name]))
            if clash := sorted(set(html) & set(files)):
                fail(f"{name}: 화면 파일 이름이 겹친다: {', '.join(clash)}")
            rows += more
            files |= html
    return out


# ---- 자료 모으기 ----

# ---- 교재(교재 팩 설계서 S2) ----

def title_ok(t: object) -> bool:
    """제목은 비어 있지 않은 문자열, 글자 수(바이트 아님) 200 이하 — 패드와 같다."""
    return isinstance(t, str) and 0 < len(t) <= MAX_BOOK_TITLE


def book_files(tree: Path) -> dict[str, Path] | None:
    """사본의 `webapp/books/` → {팩 `app/books/` 아래 상대 경로: 원본 파일}. 폴더가 없으면 None(교재 없는 판 — 아무것도 바뀌지 않는다).
    색인 `books.json` 을 읽어 모양과 장마다의 sha256·bytes 를 파일에서 다시 계산해 대조한다. 링크·상한 넘는 파일·안전하지 않은 경로·색인이 가리키는 파일이 없는 경우는 실패한다."""
    root = tree / BOOKS_SRC
    if not root.is_dir():
        return None
    found: dict[str, Path] = {}
    lower: dict[str, str] = {}
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root).as_posix()
        if p.is_symlink():
            fail(f"{BOOKS_SRC}/{rel}: 링크는 싣지 않는다")
        if not p.is_file():
            continue
        if not all(BOOK_PART.match(c) for c in rel.split("/")):
            fail(f"{BOOKS_SRC}/{rel}: 안전하지 않은 경로(영문·숫자·`.`·`_`·`-` 조각만)")
        if len(rel.split("/")) > MAX_BOOK_PARTS:
            fail(f"{BOOKS_SRC}/{rel}: 경로 조각이 {MAX_BOOK_PARTS}개를 넘는다 — 패드가 받지 않는 깊이")
        if rel.lower() in lower:
            fail(f"{BOOKS_SRC}/{rel}: {lower[rel.lower()]} 와 대소문자만 다른 경로 — 윈도·맥에서 서로를 덮는다")
        lower[rel.lower()] = rel
        if p.stat().st_size > MAX_BOOK_BYTES:
            fail(f"{BOOKS_SRC}/{rel}: {p.stat().st_size} 바이트 > 상한 {MAX_BOOK_BYTES}")
        found[rel] = p
    if BOOKS_INDEX not in found:
        fail(f"{BOOKS_SRC}/{BOOKS_INDEX} 가 없다 — 교재 색인이 있어야 한다")
    if found[BOOKS_INDEX].stat().st_size > MAX_BOOK_INDEX_BYTES:
        fail(f"{BOOKS_SRC}/{BOOKS_INDEX}: {found[BOOKS_INDEX].stat().st_size} 바이트 > 패드가 읽는 상한 1 MiB")
    try:
        index = json.loads(found[BOOKS_INDEX].read_text(encoding="utf-8"))
    except (ValueError, UnicodeDecodeError) as e:
        fail(f"{BOOKS_SRC}/{BOOKS_INDEX} 를 읽을 수 없다: {e}")
    if not isinstance(index, dict) or index.get("v") != 1 or not isinstance(index.get("books"), list) or not index["books"]:
        fail(f"{BOOKS_INDEX}: {{\"v\":1,\"books\":[…]}} 모양이 아니다")
    seen: set[tuple[str, str]] = set()
    for book in index["books"]:
        bid = book.get("id") if isinstance(book, dict) else None
        if not isinstance(bid, str) or not BOOK_ID.match(bid) or not title_ok(book.get("title")) or not isinstance(book.get("chapters"), list) or not book["chapters"]:
            fail(f"{BOOKS_INDEX}: 책 항목(id·title 은 1~200자·chapters)이 올바르지 않다: {str(book)[:80]}")
        for ch in book["chapters"]:
            cid = ch.get("id") if isinstance(ch, dict) else None
            where = f"{bid}/{cid}"
            if not isinstance(cid, str) or not BOOK_ID.match(cid) or not title_ok(ch.get("title")):
                fail(f"{BOOKS_INDEX}: 장 항목(id·title 은 1~200자)이 올바르지 않다: {bid}/{str(ch)[:80]}")
            if (bid, cid) in seen:
                fail(f"{BOOKS_INDEX}: 장이 겹친다: {where}")
            seen.add((bid, cid))
            file = ch.get("file")
            if not isinstance(file, str) or not file.endswith(".html") or file not in found:
                fail(f"{BOOKS_INDEX}: {where} 의 file 이 .html 파일이 아니거나 {BOOKS_SRC}/ 에 없다: {file}")
            data = found[file].read_bytes()
            if ch.get("sha256") != hashlib.sha256(data).hexdigest():
                fail(f"{BOOKS_INDEX}: {where} 의 sha256 이 {file} 의 실제 내용과 다르다 — 색인을 다시 만든다")
            if "bytes" in ch and ch["bytes"] != len(data):
                fail(f"{BOOKS_INDEX}: {where} 의 bytes({ch['bytes']}) 가 {file} 의 실제 크기({len(data)})와 다르다")
            if ch.get("theme", "follow") not in ("follow", "fixed") or (ch.get("theme") == "fixed" and not HEX_COLOR.match(str(ch.get("bg", "")))):
                fail(f"{BOOKS_INDEX}: {where} 의 theme 은 follow, 또는 fixed + bg(#rrggbb) 이어야 한다")
            cite = ch.get("cite")
            if cite is not None and (not isinstance(cite, str) or not cite.endswith(".cite.json") or cite not in found):
                fail(f"{BOOKS_INDEX}: {where} 의 cite 가 .cite.json 파일이 아니거나 {BOOKS_SRC}/ 에 없다: {cite}")
    return found


def expand_glob(tree: Path, glob: str) -> list[str]:
    """호스트(pad-sel wasm/dev.rs expand_globs)와 같은 규칙: `*` 가 없으면 파일 하나, 있으면 마지막 조각 `*.확장자` 를 그 폴더에서 이름 순으로. 저장소 상대 경로를 돌려준다. 하나도 없으면 실패."""
    if "*" not in glob:
        if not (tree / glob).is_file():
            fail(f"자료 파일이 없다: {glob}")
        return [glob]
    folder, _, pattern = glob.rpartition("/")
    ext = pattern.removeprefix("*.")
    if not folder or not pattern.startswith("*.") or "*" in ext or "." in ext:
        fail(f"자료 글로브 모양이 이상하다: {glob}")
    names = sorted(p.name for p in (tree / folder).iterdir() if p.is_file() and p.name.rsplit(".", 1)[-1] == ext and "." in p.name) if (tree / folder).is_dir() else []
    if not names:
        fail(f"자료 글로브가 아무 파일도 못 찾았다: {glob}")
    return [f"{folder}/{n}" for n in names]


def pack_data_files(tree: Path, info: dict, maker: str | None) -> tuple[list[str], str | None, list[str]]:
    """소개가 밝힌 자료 → (app/ 아래에 둘 저장소 상대 경로들, catalog_dir, 카탈로그 이름들).
    글로브가 펼친 파일은 같은 상대 경로로 둔다(호스트가 `app/` 를 자료 뿌리로 같은 글로브를 펼친다). `catalog_files`(옛 NSK 꼴)는 `mdesign/catalog/<maker>/<이름>.json` — maker 가 하나인 팩만 쓸 수 있다
    (maker 여럿을 합친 팩은 글로브로 자료를 밝힌다, R0716)."""
    paths = [p for g in info.get("data_globs", []) for p in expand_glob(tree, g)]
    names = list(info.get("catalog_files", []))
    if names and maker is None:
        fail("소개의 catalog_files 는 maker 가 하나인 팩만 쓸 수 있다 — 합친 팩은 data_globs 로 자료를 밝힌다")
    catalog_dir = f"mdesign/catalog/{maker}" if names else None
    for n in names:
        rel = f"{catalog_dir}/{n}.json"
        if not (tree / rel).is_file():
            fail(f"카탈로그 파일이 없다: {rel}")
        paths.append(rel)
    if len(set(paths)) != len(paths):
        fail(f"자료 경로가 겹친다: {sorted({p for p in paths if paths.count(p) > 1})[:3]}")
    return paths, catalog_dir, names


#: 도구 tool.json 이 가리키는 3D 도식 장면 파일: 값이 이 꼴인 글이면 어디에 있든 장면 경로다(셀렉터 tests/test_webapp_scene_refs.py 와 같은 규칙, 경로는 webapp/ 기준).
SCENE_REF = re.compile(r"scene/.*\.json\Z")
#: 장면 파일 크기 상한 — 앱의 읽기(crates/pad-app/src/scenes.rs MAX_SCENE_BYTES)와 같은 값 [AI 제안 — 지금 가장 큰 장면 0.2 MB 대].
MAX_SCENE_BYTES = 8 * 1024 * 1024


def scene_refs(spec) -> list[str]:
    """tool.json(파싱한 값) 안의 장면 경로 전부(정렬·중복 없음)."""
    found: set[str] = set()

    def walk(v):
        if isinstance(v, str):
            if SCENE_REF.match(v):
                found.add(v)
        elif isinstance(v, list):
            for x in v:
                walk(x)
        elif isinstance(v, dict):
            for x in v.values():
                walk(x)

    walk(spec)
    return sorted(found)


def scene_sources(webapp: Path, spec, tool: str) -> dict[str, Path]:
    """도구가 가리킨 장면 경로 → 셀렉터 webapp/ 안 원본 파일. 가리켰는데 파일이 없거나 경로가 안전하지 않으면 실패."""
    out = {}
    for ref in scene_refs(spec):
        parts = ref.split("/")
        if "\\" in ref or ":" in ref or any(p in ("", ".", "..") for p in parts):
            fail(f"도구 {tool} 의 장면 경로가 안전하지 않다: {ref!r}")
        src = webapp / ref
        if not src.is_file():
            fail(f"도구 {tool} 의 tool.json 이 가리킨 장면 파일이 없다: {ref}")
        if not src.resolve().is_relative_to((webapp / "scene").resolve()):   # 링크·정션으로 scene/ 밖을 가리키면 안 된다
            fail(f"도구 {tool} 의 장면 파일이 webapp/scene/ 밖을 가리킨다(링크?): {ref}")
        if src.stat().st_size > MAX_SCENE_BYTES:
            fail(f"도구 {tool} 의 장면 파일이 너무 크다(상한 {MAX_SCENE_BYTES} 바이트): {ref}")
        out[ref] = src
    return out


#: 계산 도구 구조 그림 svg 크기 상한 `[AI 제안 — 지금 가장 큰 그림 39,110 B(misumi_ballscrew_structure.svg, 선정기 6daa9c2a), 선정기 시험과 같은 40 KB]` — 앱의 읽기(scenes.rs MAX_FIGURE_BYTES)는 이 글이 JSON 으로 감싸진 크기를 받는다.
MAX_FIGURE_SVG_BYTES = 40 * 1024
#: 만든 `figure.json` 크기 상한 — 앱의 `crates/pad-app/src/scenes.rs` `MAX_FIGURE_BYTES`(96 KiB)와 같은 값이어야 한다(넘으면 앱이 읽기를 거절하므로 묶기에서 먼저 막는다). 한쪽을 바꾸면 다른 쪽도 바꾼다.
MAX_FIGURE_JSON_BYTES = 96 * 1024
FIGURE_ID = re.compile(r"[A-Za-z0-9_]+\Z")


def figure_sources(tree: Path, stem_pack: dict[str, str]) -> dict[str, bytes]:
    """도구 폴더(stem)의 `mdesign/tools/<stem>/figures/figures.json` 첫 그림 → 그 도구의 `figure.json` 글({id,title,caption,svg}). 그림이 없는 도구·편람(BOOK 팩, 카드 그림은 따로 간다)은 빠진다.
    svg 가 없거나 상한을 넘거나 항목이 틀렸으면 실패."""
    out = {}
    for stem, pack in stem_pack.items():
        folder = tree / "mdesign/tools" / stem / "figures"
        if pack == BOOK or not (folder / "figures.json").is_file():
            continue
        where = f"도구 {stem} 의 구조 그림"
        try:
            top = json.loads((folder / "figures.json").read_text(encoding="utf-8"))
        except ValueError as e:   # UnicodeDecodeError 도 ValueError
            fail(f"{where}: figures.json 을 읽지 못했다(JSON 이 아니다): {e}")
        if not isinstance(top, dict):
            fail(f"{where}: figures.json 맨 위가 객체({{\"figures\": [...]}})가 아니다")
        figures = top.get("figures")
        if not isinstance(figures, list) or not figures or not isinstance(figures[0], dict):
            fail(f"{where}: figures.json 에 그림이 하나도 없다")
        first = figures[0]
        if not isinstance(first.get("id"), str) or not FIGURE_ID.match(first["id"]):
            fail(f"{where}: id 가 없거나 안전하지 않다: {first.get('id')!r}")
        for key in ("title", "caption"):
            if not isinstance(first.get(key), str) or not first[key].strip():
                fail(f"{where}: {key} 가 없다")
        svg = folder / f"{first['id']}.svg"
        if not svg.is_file() or not svg.resolve().is_relative_to(folder.resolve()):
            fail(f"{where}: svg 파일이 없다(또는 폴더 밖을 가리킨다): {first['id']}.svg")
        if svg.stat().st_size > MAX_FIGURE_SVG_BYTES:
            fail(f"{where}: svg 가 너무 크다({svg.stat().st_size} > {MAX_FIGURE_SVG_BYTES} 바이트): {first['id']}.svg")
        body = {"id": first["id"], "title": first["title"], "caption": first["caption"], "svg": svg.read_text(encoding="utf-8")}
        text = (json.dumps(body, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8")
        if len(text) > MAX_FIGURE_JSON_BYTES:
            fail(f"{where}: figure.json 이 앱 상한을 넘는다({len(text)} > {MAX_FIGURE_JSON_BYTES} 바이트 — 따옴표·제어문자가 JSON 으로 늘었다): {first['id']}.svg")
        out[stem] = text
    return out


def selector_input_keys(tree: Path) -> dict[str, list[str]]:
    """도구 이름(web_id) → 계산 입력 계약의 키(도구 모듈 WEB_KEYS, 없으면 등록표 defaults()의 키) — 셀렉터 사본의 파이썬 모듈 `bridge` 에서."""
    sys.dont_write_bytecode = True
    sys.path[:0] = [str(tree), str(tree / "webapp" / "py")]
    try:
        bridge = importlib.import_module("bridge")
    except ImportError as e:
        fail(f"셀렉터의 bridge 를 못 불러왔다({e}) — 셀렉터 requirements.txt 를 깐 파이썬으로 돌린다")
    return {e.web_id: sorted(getattr(e.module, "WEB_KEYS", None) or e.defaults()) for e in sorted(bridge.REGISTRY.values(), key=lambda e: e.web_id)}


def needs_python_contract(specs: dict[str, dict], packs: set[str]) -> bool:
    """고른 팩에 입력 계약을 파이썬 모듈에서 읽어야 하는 도구(`native_only` 아님)가 있는가 — 없으면 셀렉터 파이썬 모듈을 부르지 않는다."""
    return any(s["pack"] in packs and s["spec"].get("native_only") is not True for s in specs.values())


# ---- 묶기 ----

def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--selector", default=SELECTOR, type=Path, help="셀렉터 폴더(기본: ERGO_PACKS 또는 옆 폴더 ErgoPacks/packs)")
    ap.add_argument("--rev", default="HEAD", help="묶을 태그 또는 커밋 (체크아웃의 HEAD 와 같아야 함, 기본 HEAD)")
    ap.add_argument("--out", required=True, type=Path, help="새 출력 폴더(없어야 함, 이 저장소 밖)")
    src = ap.add_mutually_exclusive_group(required=True)
    src.add_argument("--wasm-dir", type=Path, help="이미 만든 pack_<이름>.wasm 들이 든 폴더")
    src.add_argument("--build", action="store_true", help="셀렉터의 scripts/build_packs_wasm.sh 로 wasm 을 만든다")
    ap.add_argument("--sums", type=Path, help="기대 sha256 목록(sha256sum 꼴). 없으면 <wasm 폴더>/../SHA256SUMS·<wasm 폴더>/SHA256SUMS 가 있을 때만 쓴다")
    ap.add_argument("--info-cmd", default="", help="팩 소개를 읽는 명령(뒤에 wasm 경로가 붙는다). 기본: 환경변수 PAD_WASM_INFO 또는 cargo run … --features wasmtime --example wasm_info --")
    ap.add_argument("--serial", type=int, help="pack.json serial(기본: 지금 시각 YYYYMMDDHHMM)")
    ap.add_argument("--pack", action="append", metavar="이름", help="묶을 팩(여러 번 가능). 안 주면 packs.json 의 모든 팩. 내 선정기는 --pack MYSEL")
    args = ap.parse_args(argv)
    if not args.selector.is_dir():
        fail(f"셀렉터 폴더가 없다: {args.selector} — 팩 원본은 이 저장소에 없다")
    selector, out = args.selector.resolve(), args.out.resolve()
    if out.exists():
        raise SystemExit(f"출력 폴더가 이미 있다: {out}")
    if out.is_relative_to(REPO_ROOT):
        raise SystemExit("출력 폴더가 이 저장소 안이다 — 산출물은 저장소에 두지 않는다")
    sel = checkout_info(selector, args.rev)
    if extra := untracked_files(selector):
        print(f"경고: 추적하지 않는 파일 {len(extra)}개는 묶음에서 제외한다(지정 커밋의 파일만 쓴다): {', '.join(extra[:10])}{' …' if len(extra) > 10 else ''}", file=sys.stderr)
    tree, work = (out.with_name(out.name + s) for s in (".src", ".work"))
    for folder in (tree, work):
        if folder.exists():
            raise SystemExit(f"작업 폴더가 이미 있다: {folder}")
    export_commit(selector, sel["commit"], tree)
    try:
        packs = read_packs(tree)
        chosen = select_packs(packs, args.pack)
        if args.build:
            wasm_dir = build_wasm(selector, work, [p["crate"] for p in chosen] if args.pack else None)
        else:
            wasm_dir = args.wasm_dir.resolve(strict=True)
        sums_file = find_sums(wasm_dir, args.sums)
        sums = read_sums(sums_file) if sums_file else None
        if sums is None:
            print("경고: sha256 목록이 없어 wasm 을 대조하지 못했다(--sums)", file=sys.stderr)
        wasm = collect_wasm(wasm_dir, sums, chosen)
        info_cmd = shlex.split(args.info_cmd) if args.info_cmd else default_info_cmd()
        input_keys = selector_input_keys(tree) if needs_python_contract(read_tool_specs(tree, packs), set(wasm)) else {}
        return bundle(tree, out, sel, wasm, read_pack_info(wasm, info_cmd), input_keys,
                      sums_file, args.serial or int(datetime.now(KST).strftime("%Y%m%d%H%M")), only=args.pack, guide=load_guide())
    finally:
        shutil.rmtree(tree, ignore_errors=True)   # 이 스크립트가 만든 작업 사본
        shutil.rmtree(work, ignore_errors=True)


def bundle(tree: Path, out: Path, sel: dict, wasm: dict[str, Path], infos: dict[str, dict], input_keys: dict[str, list[str]],
           sums_file: Path | None, serial: int, only: list[str] | None = None, guide: tuple[dict, dict] | None = None) -> int:
    """tree(= 지정 커밋을 푼 사본)의 자료와 wasm 으로 out/packs/<이름>/ 을 `select_packs` 의 팩마다 만든다. `guide`(= `load_guide`)가 있으면 안내 표와 견준다."""
    abi, api_sha = tree_abi(tree)
    pack_api = check_pack_api(api_sha)
    for name, info in infos.items():
        if info.get("abi") != abi:
            fail(f"{name}: wasm 의 abi({info.get('abi')}) 가 셀렉터 ABI_VERSION({abi}) 와 다르다 — wasm 이 이 판에서 만든 것이 아니다")
    all_packs = read_packs(tree)
    packs = select_packs(all_packs, only)
    names = {p["name"] for p in packs}
    if set(infos) != names:
        fail(f"팩 소개의 팩({sorted(infos)})이 {PACKS_FILE} 의 팩({sorted(names)})과 다르다")
    specs = {stem: s for stem, s in read_tool_specs(tree, all_packs).items() if s["pack"] is None or s["pack"] in names}
    tools = check_tools_match(specs, infos)
    public = {p["name"] for p in packs if not p["private"]}
    table = tool_pack_table({name: tools[name] for name in public})
    if guide is not None:
        check_guide(table, public, *guide)
    screens = collect_screens(tree, tools, {s["name"] for s in read_tool_specs(tree, all_packs).values() if s["pack"]})
    shown = {r["tool"] for rows, _ in screens.values() for r in rows}
    if bare := sorted(s["name"] for s in specs.values() if s["pack"] and "inputs" in s["spec"] and not s["spec"]["inputs"] and s["name"] not in shown):
        print(f"경고: 입력 칸도 화면도 없는 도구 {', '.join(bare)} — 앱에서 열 수 없다(R0768)", file=sys.stderr)
    stem_pack = {stem: s["pack"] for stem, s in specs.items() if s["pack"]}
    fig_src = figure_sources(tree, stem_pack)
    books = book_files(tree) if BOOK in names else None   # 교재 색인을 먼저 검증한다(어긋나면 출력 폴더를 만들기 전에 멈춘다)
    if (tree / BOOKS_SRC).is_dir() and BOOK not in {p["name"] for p in all_packs}:
        print(f"경고: {PACKS_FILE} 에 {BOOK} 팩이 없어 {BOOKS_SRC} 의 교재는 싣지 않는다", file=sys.stderr)
    version = sel["tag"] or sel["commit"][:12]
    packs_dir = out / "packs"
    summary = {}
    out.mkdir(parents=True)
    for pack in packs:
        name = pack["name"]
        folder = packs_dir / name
        maker = pack["makers"][0] if len(pack["makers"]) == 1 else None   # 카탈로그 폴더(`catalog_files`) 이름은 maker 가 하나인 팩만
        data_paths, catalog_dir, catalogs = pack_data_files(tree, infos[name], maker)
        for rel in data_paths:
            dst = folder / "app" / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(tree / rel, dst)
        (folder / "app").mkdir(parents=True, exist_ok=True)
        shutil.copyfile(wasm[name], folder / "app/pack.wasm")
        for rel, html in screens[name][1].items():
            (folder / rel).parent.mkdir(parents=True, exist_ok=True)
            (folder / rel).write_bytes(html)
        if books is not None and name == BOOK:
            for rel, src in books.items():
                (folder / BOOKS_DST / rel).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(src, folder / BOOKS_DST / rel)
        for stem, s in specs.items():
            if s["pack"] != name:
                continue
            home = folder / "data/tools" / s["name"]
            home.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(s["src"], home / "tool.json")
            if stem in fig_src:
                (home / "figure.json").write_bytes(fig_src[stem])
            for ref, scene in scene_sources(tree / "webapp", s["spec"], s["name"]).items():   # 3D 도식 장면은 도구의 주인 data/ 아래 같은 상대경로로
                (folder / "data" / ref).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(scene, folder / "data" / ref)
        rows = file_rows(folder, [p for p in folder.rglob("*") if p.is_file()])
        contracts = [t for t in tools[name] if t != MYSEL_TOOL]   # 내 선정기의 입력은 정의마다 다르다
        # 파이썬 모듈이 없는 러스트 전용 도구(tool.json `"native_only": true`)는 tool.json 의 입력 키가 계약이다 — 그 밖의 도구는 파이썬 계약이 있어야 한다.
        native = {s["name"]: sorted(i["key"] for i in s["spec"].get("inputs", []) if isinstance(i, dict) and i.get("key"))
                  for s in specs.values() if s["pack"] == name and s["spec"].get("native_only") is True}
        input_keys = {**input_keys, **{t: k for t, k in native.items() if t not in input_keys}}
        if missing := [t for t in contracts if t not in input_keys]:
            fail(f"{name}: 입력 계약(WEB_KEYS)을 못 찾은 도구 {missing}")
        wasm_sha = sha256_file(wasm[name])
        if (unknown := sorted(set(pack.get("tool_limits", {})) - set(infos[name]["tools"]))):
            fail(f"{PACKS_FILE}: {name} 의 tool_limits 에 이 팩이 부르지 않는 요청이 있다: {', '.join(unknown)}")
        write_json(folder / "pack.json", {
            "pack_format": PACK_FORMAT, "name": name, "title": pack["title"], "makers": pack["makers"], **({"replaces": pack["replaces"]} if pack["replaces"] else {}),
            "version": version, "serial": serial, "selector": {"commit": sel["commit"], "tag": sel["tag"]},
            "requires": {"pack_api": pack_api, "abi": abi}, "abi_api_sha256": api_sha,
            "tools": tools[name], "catalogs": {}, "input_keys": {t: input_keys[t] for t in contracts},
            "wasm": {"abi": abi, "sha256": wasm_sha, "calls": infos[name]["tools"], "catalog_dir": catalog_dir, "catalogs": catalogs,
                     "data_globs": infos[name].get("data_globs", []), "limits": {**WASM_LIMITS, **pack["limits"]},
                     **({"tool_limits": pack["tool_limits"]} if pack.get("tool_limits") else {}),
                     **({"call_stack_kib": pack["call_stack_kib"]} if "call_stack_kib" in pack else {})},
            **({"screens": screens[name][0]} if screens[name][0] else {}), "files": rows})
        summary[name] = {"tools": len(tools[name]), "files": len(rows), "bytes": sum(r["bytes"] for r in rows), "wasm_bytes": wasm[name].stat().st_size, "wasm_sha256": wasm_sha,
                         **({"books": {"files": len(books), "bytes": sum(p.stat().st_size for p in books.values())}} if books is not None and name == BOOK else {})}
    write_json(out / TOOL_PACKS_FILE, table)
    write_json(out / "bundle.json", {"selector": sel, "pack_api": pack_api, "abi": abi, "abi_api_sha256": api_sha, "serial": serial, "version": version,
                                     "sums_checked": sums_file is not None, "packs": summary})
    print(json.dumps({"out": str(out), "selector": sel, "version": version, "pack_api": pack_api, "abi_api_sha256": api_sha, "packs": summary}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
