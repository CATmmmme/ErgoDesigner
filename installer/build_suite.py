#!/usr/bin/env python3
"""ErgoDesigner 설치 파일 만들기(R0651, 이름 R0656, ErgoDesigner 로 이름 바꿈 R0714, ErgoDesigner 하나만 깔게 바꿈 R0714 사용자 2026-12-01) — ErgoDesigner(통합 앱) 폴더를 설치 파일 하나(NSIS)로 묶는다. 표준 라이브러리만 쓴다.

    source ~/.local/opt/win-cross/env.sh   # makensis·7zz (리눅스)
    python3 installer/build_suite.py --designer <ErgoDesigner 폴더> [--model <blink-v1 모델 폴더>] --out <새 폴더>

사용자 결정(2026-12-01 "이제 디자이너로 통합해줘. 개별앱은 사용 안 할게."): 설치 파일에는 ErgoDesigner 하나만 든다. 런처·노트·패드·뷰어·허브 인자(`--launcher --note --viewer --viewer-licenses --pad-setup --hub-zip`)는 없앴고 쓰면 거절한다.
덮어 설치하면 지난 설치의 `files.lst` 로 예전 단독판·런처 파일을 지우고 바로가기·옛 연결을 치운다(설치 스크립트 `installer/ergo.nsi`) — 사용자 자료·설정은 건드리지 않는다.

인자로 받은 산출물만 묶는다(저장소의 다른 파일은 읽지 않는다 — 설치 스크립트 `installer/ergo.nsi` 와 `installer/ergo-designer.ico` 만 예외).
- 인자가 없거나, 파일이 없거나, `--out` 이 이미 있거나 `--designer` 와 겹치면 아무것도 만들지 않고 멈춘다.
- ErgoDesigner 는 `--designer` 폴더(`ergo-designer.exe`·`WebView2Loader.dll`·`sympy-runtime/`(`python.exe`·`py/sympy_sidecar.py`))를 그대로 `designer\\` 에 넣는다. 폴더 안의 LICENSE·NOTICE·THIRD_PARTY 파일이 고지이고 이 도구는 내용을 만들지 않는다 — 제3자 고지(THIRD_PARTY·NOTICE)가 없으면 경고만 하고(build.json 의 `designer_notices`) 멈추지는 않는다. 파이썬 런타임은 `designer\\sympy-runtime` 한 벌뿐이다(패드를 안 싣는다).
- `--model <폴더>`(R0740, 선택): 뜻으로 찾기 모델(`config.json`·`model.safetensors`·`tokenizer.json` 세 파일만)을 설치 폴더의 `models\\blink-v1\\` 에 깐다. `designer\\` 는 자기 업데이트가 통째로 바꾸므로 그 밖(옆)에 둔다. 모델은 git 에 없고 자리·sha256 은 `shell/embed-model.json`·`scripts/embed_model.py`.
- 설치 폴더에 `manifest.json`(앱·파일 수·바이트·sha256·만든 시각)과 `files.lst`(깔리는 파일의 상대 경로 목록, UTF-16LE)를 같이 깐다 — 다시 설치·제거는 `files.lst` 의 파일만 지운다. 대소문자만 다른 경로가 둘이면 멈춘다.
- 도중에 실패하면 `--out` 은 만들지 않는다(작업 폴더에서 만들고 검증한 뒤 옮긴다). 결과(`--out`): `ErgoDesigner-setup-<YYYYMMDD-HHMM>.exe`(`--model` 이 있으면 `ergo-model-blink-v1.zip` 도 — 릴리스의 따로 자산) · `SHA256SUMS`(설치 파일) · `files.txt`(깔리는 파일 전부: sha256 크기 경로) · `manifest.json`(깔리는 것과 같은 사본) · `build.json`(입력의 이름·크기·sha256, 도구 판).
- 끝에 `7zz l` 로 설치 파일 안 목록을 읽어 files.txt 와 같은지(경로)와, 풀어 낸 파일(manifest.json 포함)의 크기·sha256 이 files.txt 와 같은지 본다(7zz 가 NSIS 마지막 파일의 크기를 목록에 못 적는다). 다르면 실패(종료 코드 1). 7-Zip 은 만든 설치 파일을 실제로 여는 것을 고른다.
설치 파일을 실행하지는 않는다. 작업 폴더는 `--out` 옆 임시 폴더이고 끝나면 이 도구가 스스로 정리한다.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
NSI = HERE / "ergo.nsi"
ICON = HERE / "ergo-designer.ico"

DESIGNER_EXE = "ergo-designer.exe"
#: 설치 파일 이름 앞부분(R0714, 사용자 2026-11-30 — 설치 화면에 ErgoDesigner 풀 네임). 설치 폴더·제거 등록 키는 그대로 `Ergo` 다(덮어 설치·업데이트가 깨지지 않게).
SETUP_PREFIX = "ErgoDesigner-setup-"
SYMPY_DIR = "sympy-runtime"
#: 파일 이름에 있으면 안 되는 글자(윈도 금지 글자 + 역슬래시). 설치 스크립트의 IsSafeRel 도 같은 글자를 거른다.
BAD_NAME_CHARS = '*?<>"|:\\'
LST_NAME = "files.lst"
LST_HEADER = "odyssey-suite-files 1"  # 옛 이름 — 파일 형식 표지(R0656): 옛 묶음의 files.lst 를 새 설치 파일이 알아보도록 그대로 둔다
NOTICE_NAME = "NOTICE.txt"
MODEL_FILES = ("config.json", "model.safetensors", "tokenizer.json")   # 모델 폴더(blink-v1)가 지닐 파일 — shell/embed-model.json 과 같다
MODEL_STAGE = "models/blink-v1"
MODEL_ASSET = "ergo-model-blink-v1.zip"   # 릴리스에 따로 올리는 모델 zip — 업데이트만 받은 설치가 자기 업데이트 때 채운다(ErgoDesigner shell/embed-model.json 의 asset)
#: 저작권자(R0670, 사용자 2026-11-24 — 사용 조건은 "무상 사용 허락, 보증 없음."). installer/ergo.nsi 의 PUBLISHER 와 같은 글자여야 한다(시험이 맞춘다).
HOLDER = "Moon"
COPYRIGHT_LINE = f"© 2026 {HOLDER}. 무상 사용 허락, 보증 없음."
MANIFEST_NAME = "manifest.json"


def fail(msg: str):
    raise SystemExit(f"오류: {msg}")


def check_no_home_path(exe: Path) -> None:
    """exe 에 빌드한 PC 의 홈 폴더(계정 이름)가 남았으면 멈춘다. 찾은 글자는 내지 않는다."""
    n = len(re.findall(rb"(?:/home/|[A-Za-z]:[/\\]Users[/\\])[^/\\\x00-\x1f]{1,64}[/\\]", exe.read_bytes()))
    if n:
        fail(f"{exe.name} 에 빌드한 PC 의 홈 폴더 경로가 {n}곳 남았습니다 — RUSTFLAGS 에 --remap-path-prefix=<홈 폴더>=/build 를 주고 다시 빌드하세요")


def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for buf in iter(lambda: f.read(1 << 20), b""):
            h.update(buf)
    return h.hexdigest()


def is_pe(p: Path) -> bool:
    with open(p, "rb") as f:
        return f.read(2) == b"MZ"


#: 없앤 인자(R0714, 2026-12-01) — 쓰면 이유를 알려 주며 거절한다.
REMOVED_FLAGS = ("--launcher", "--note", "--viewer", "--viewer-licenses", "--pad-setup", "--hub-zip")


def parse_args(argv):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--designer", type=Path, required=True, help="ErgoDesigner 폴더(ergo-designer.exe·WebView2Loader.dll·sympy-runtime/)")
    ap.add_argument("--model", type=Path, default=None, help="뜻으로 찾기 모델 폴더(blink-v1: config.json·model.safetensors·tokenizer.json) — 설치 폴더의 models/blink-v1/ 에 깐다(R0740, 없으면 모델 없이 묶음)")
    ap.add_argument("--out", type=Path, required=True, help="결과를 둘 새 폴더(이미 있으면 멈춤)")
    ap.add_argument("--makensis", default=None, help="makensis 경로(기본: PATH)")
    ap.add_argument("--sevenzip", default=None, help="7zz 경로(기본: PATH 의 7zz·7z)")
    a, extra = ap.parse_known_args(argv)
    if extra:
        gone = [x for x in extra if x.split("=", 1)[0] in REMOVED_FLAGS]
        if gone:
            fail(f"{', '.join(gone)} 는 없앴습니다 — 설치 파일에는 ErgoDesigner 하나만 듭니다(사용자 2026-12-01 \"개별앱은 사용 안 할게\")")
        ap.error(f"알 수 없는 인자: {' '.join(extra)}")
    return a


def validate_inputs(a) -> None:
    """겹침·없음을 만들기 전에 거른다."""
    check_designer(a.designer)
    if a.model is not None:
        check_model(a.model)
    if a.out.exists():
        fail(f"--out 이 이미 있습니다(새 폴더만 받습니다): {a.out}")
    d, out = a.designer.resolve(), a.out.resolve()
    if out == d or d in out.parents or out in d.parents:
        fail(f"--out 이 --designer 와 겹칩니다: {out} / {d}")


def check_designer(d: Path) -> None:
    """ErgoDesigner 폴더가 설치할 꼴인지 — 실행 파일·WebView2 로더·파이썬 런타임(패드 탭 기호 계산이 exe 옆에서 찾는다)이 있고 심볼릭 링크가 없다."""
    if not d.is_dir():
        fail(f"--designer 폴더가 없습니다: {d}")
    for rel in (DESIGNER_EXE, "WebView2Loader.dll", f"{SYMPY_DIR}/python.exe", f"{SYMPY_DIR}/py/sympy_sidecar.py"):
        if not (d / rel).is_file():
            fail(f"--designer 폴더에 {rel} 가 없습니다: {d}")
    if not is_pe(d / DESIGNER_EXE):
        fail(f"--designer 의 {DESIGNER_EXE} 가 윈도 실행 파일(MZ)이 아닙니다: {d / DESIGNER_EXE}")
    for p in d.rglob("*"):
        if p.is_symlink():
            fail(f"--designer 안에 심볼릭 링크가 있습니다: {p}")


def check_model(d: Path) -> None:
    """모델 폴더가 깔 꼴인지 — 세 파일이 있고 비어 있지 않고 심볼릭 링크가 아니다. 해시는 앱이 열 때마다 `shell/embed-model.json` 으로 다시 확인한다(맞지 않으면 뜻으로 찾기만 꺼진다)."""
    if not d.is_dir():
        fail(f"--model 폴더가 없습니다: {d}")
    for name in MODEL_FILES:
        p = d / name
        if p.is_symlink() or not p.is_file() or p.stat().st_size == 0:
            fail(f"--model 폴더에 {name} 가 없거나 비었거나 링크입니다: {d}")


def make_model_asset(model: Path, out_zip: Path) -> None:
    """모델 세 파일을 같은 바이트가 나오게(고정 시각·고정 압축 단계·이름순) zip 한다. ErgoDesigner `scripts/embed_model.py` 의 `make_asset` 과 같은 방식이다 — 같은 바이트인지는 시험이 본다."""
    import zipfile
    with zipfile.ZipFile(out_zip, "w") as z:
        for name in MODEL_FILES:
            zi = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.external_attr = 0o644 << 16
            z.writestr(zi, (model / name).read_bytes(), compresslevel=9)


def model_files(items: list[dict]) -> dict:
    """설치 폴더 models/ 아래 파일 수·바이트(R0740) — 껍데기 exe 가 `designer\\..\\models\\blink-v1` 에서 찾는다. designer\\ 는 자기 업데이트가 통째로 바꾸므로 그 밖에 둔다."""
    mine = [i for i in items if i["path"].startswith("models/")]
    return {"files": len(mine), "bytes": sum(i["bytes"] for i in mine), "dir": MODEL_STAGE}


def copy_tree(src: Path, dst: Path) -> None:
    for p in sorted(src.rglob("*")):
        if p.is_file():
            copy_file(p, dst / p.relative_to(src))


def runtime_files(items: list[dict]) -> dict:
    """ErgoDesigner 가 싣는 sympy-runtime(파이썬 런타임) 파일 수·바이트 — 한 벌뿐이다(패드가 같은 것을 또 싣던 두 벌은 없앴다)."""
    mine = [i for i in items if i["path"].startswith(f"designer/{SYMPY_DIR}/")]
    return {"files": len(mine), "bytes": sum(i["bytes"] for i in mine)}


def tool(explicit: str | None, names: tuple[str, ...], hint: str) -> str:
    for n in ([explicit] if explicit else names):
        found = shutil.which(n)
        if found:
            return found
    fail(f"{'/'.join(names)} 를 찾지 못했습니다 — {hint}")


def find_sevenzip(explicit: str | None, nsis_file: Path) -> str:
    """NSIS 를 읽는 7-Zip 을 찾는다. PATH 의 7zz·7z·7za 를 모두 후보로 놓고 만든 설치 파일을 실제로 여는 첫 것을 쓴다
    (7-Zip 26.00 은 NSIS 를 열지 못하고 23.01 은 연다 — win-cross 의 7zz 를 PATH 앞에 둔다)."""
    cands = [explicit] if explicit else [str(Path(d) / n) for d in os.environ.get("PATH", "").split(os.pathsep) if d for n in ("7zz", "7z", "7za")]
    tried = []
    for c in cands:
        if not c or not Path(c).is_file():
            continue
        r = subprocess.run([c, "l", str(nsis_file)], capture_output=True, text=True)
        if r.returncode == 0:
            return c
        tried.append(c)
    fail(f"만든 설치 파일(NSIS)을 여는 7-Zip 이 없습니다(시도: {tried or '없음'}) — 7-Zip 23.x 의 7zz 를 PATH 에 두거나 --sevenzip 으로 알려 주세요")


def copy_file(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)


def inventory(stage: Path, skip_top: str | None = None) -> list[dict]:
    items = []
    seen: dict[str, str] = {}
    for p in sorted(stage.rglob("*")):
        if skip_top and p.relative_to(stage).parts[0] == skip_top:
            continue
        if p.is_symlink():
            fail(f"묶음 안에 심볼릭 링크가 있습니다: {p.relative_to(stage)}")
        if p.is_dir():
            continue
        rel = p.relative_to(stage).as_posix()
        bad = sorted({c for c in rel if c in BAD_NAME_CHARS or ord(c) < 32})
        if bad:
            fail(f"설치 폴더에서 쓸 수 없는 글자가 든 파일 이름입니다({bad}): {rel!r} — 설치·제거가 이름을 패턴·경로로 읽게 됩니다")
        if rel.casefold() in seen:
            fail(f"대소문자만 다른 경로가 둘입니다(윈도에서는 하나로 합쳐집니다): {seen[rel.casefold()]} / {rel}")
        seen[rel.casefold()] = rel
        items.append({"path": rel, "bytes": p.stat().st_size, "sha256": sha256_file(p)})
    return items


def make_manifest(items: list[dict], built: str, version: str) -> dict:
    mine = sorted((i for i in items if i["path"].startswith("designer/")), key=lambda i: i["path"])
    exe_item = next((i for i in mine if i["path"] == f"designer/{DESIGNER_EXE}"), None)
    if exe_item is None:
        fail(f"designer/{DESIGNER_EXE} 가 묶음에 없습니다")
    stray = sorted(i["path"] for i in items if not i["path"].startswith(("designer/", f"{MODEL_STAGE}/")) and i["path"] != NOTICE_NAME)
    if stray:
        fail(f"묶음 최상위에 뜻밖의 파일이 있습니다: {stray[:5]}")
    tree = "\n".join(f"{i['path']}\t{i['bytes']}\t{i['sha256']}" for i in mine) + "\n"
    apps = [{"id": "designer", "dir": "designer", "exe": DESIGNER_EXE, "exe_sha256": exe_item["sha256"], "files": len(mine),
             "bytes": sum(i["bytes"] for i in mine), "tree_sha256": hashlib.sha256(tree.encode("utf-8")).hexdigest()}]
    # "odyssey-suite" 는 옛 이름 — 파일 형식 표지(R0656): 만들어진 manifest 를 읽는 쪽이 같은 글자를 기대한다.
    out = {"kind": "odyssey-suite", "format": 1, "version": version, "built": built, "apps": apps,
           "note": "manifest.json 자신과 제거 프로그램(uninstall.exe)은 목록에 넣지 않는다"}
    models = sorted((i for i in items if i["path"].startswith(f"{MODEL_STAGE}/")), key=lambda i: i["path"])
    if models:   # 앱이 아니라 앱 옆 자료라 apps 에 넣지 않는다(apps 를 읽는 쪽이 exe 를 기대한다)
        mtree = "\n".join(f"{i['path']}\t{i['bytes']}\t{i['sha256']}" for i in models) + "\n"
        out["models"] = [{"id": "blink-v1", "dir": MODEL_STAGE, "files": len(models), "bytes": sum(i["bytes"] for i in models),
                          "tree_sha256": hashlib.sha256(mtree.encode("utf-8")).hexdigest()}]
    return out


def notice_text(version: str, stage: Path) -> str:
    has_model = (stage / MODEL_STAGE).is_dir()
    d = stage / "designer"
    names = sorted(p.name for p in d.iterdir() if p.is_file() and any(k in p.name.upper() for k in ("LICENSE", "NOTICE", "THIRD_PARTY"))) if d.is_dir() else []
    listed = ", ".join("designer\\" + n for n in names)
    return "\n".join([
        COPYRIGHT_LINE, "위 표시는 ErgoDesigner(노트·패드·허브 탭 포함)에 적용됩니다.", "",
        f"ErgoDesigner 설치 파일 ({version})", "",
        "이 설치 파일은 ErgoDesigner 하나를 설치합니다. 설치 위치는 %LOCALAPPDATA%\\Programs\\Ergo\\ 이고 관리자 권한은 필요 없습니다.", "",
        "- ErgoDesigner (designer\\) - 노트·패드·허브를 탭으로 싣는 통합 앱. 기호 계산용 파이썬 런타임(designer\\sympy-runtime\\)의 라이선스는 그 폴더의 LICENSE.txt 에 있습니다."
        + (f" 고지 파일: {listed}" if names else ""), "",
        *(["- 뜻으로 찾기 모델 (models\\blink-v1\\) - 찾기 탭이 뜻이 가까운 글을 찾는 데 쓰는 작은 임베딩 모델(MIT, Minish Lab). 라이선스는 designer\\THIRD_PARTY_NOTICES.txt 에 있습니다. 이 모델은 기기 안에서만 돌고 글을 밖으로 보내지 않습니다.", ""] if has_model else []),
        "예전에 같은 자리에 깔린 단독판(ErgoNote·ErgoPad·ErgoViewer·ErgoHub)과 ErgoLauncher 는 더 설치하지 않고, 덮어 설치하면 지난 설치의 files.lst 에 적힌 그 프로그램 파일과 바로 가기를 지웁니다.",
        "노트·패드·허브가 만든 자료와 설정(앱 데이터 폴더·노트 폴더·문서 파일)은 지우지 않습니다.",
        "이 설치 파일은 인터넷에 접속하지 않습니다(WebView2 런타임도 내려받지 않습니다).",
        "프로그램 추가/제거의 'ErgoDesigner' 한 항목을 지우면 설치 폴더의 files.lst 에 적힌 프로그램 파일만 지웁니다. 설치 폴더에 직접 둔 파일은 지우지 않습니다.", ""])


def q(s: str) -> str:
    """NSIS 따옴표 문자열."""
    return '"' + s.replace("$", "$$").replace('"', '$\\"') + '"'


def win(rel: str) -> str:
    return rel.replace("/", "\\")


def inst(rel: str = "") -> str:
    """설치 폴더 아래 경로(상대 경로는 / 로 준다) — `$INSTDIR` 은 NSIS 변수라 그대로 두고 상대 경로만 이스케이프한다."""
    return '"$INSTDIR' + (chr(92) + q(win(rel))[1:-1] if rel else "") + '"'


def lst_bytes(items: list[dict]) -> bytes:
    """설치 폴더에 깔 files.lst — UTF-16LE(BOM 없음, NSIS FileReadUTF16LE 로 바로 읽는다). 첫 줄 머리말, 그다음 한 줄에 상대 경로 하나(역슬래시). 자기 자신은 넣지 않는다."""
    lines = [LST_HEADER] + [win(i["path"]) for i in items if i["path"] != LST_NAME]
    return ("\r\n".join(lines) + "\r\n").encode("utf-16-le")


def write_suite_nsh(path: Path, stage: Path, items: list[dict]) -> None:
    """설치 스크립트가 끼워 넣는 생성물 — 설치할 파일(File)과 새 판의 exe 가 켜져 있는지 보는 함수. 지우는 명령은 만들지 않는다(지우기는 설치된 files.lst 로만)."""
    lines: list[str] = []
    exes = [i["path"] for i in items if i["path"].lower().endswith(".exe")]
    lines.append("!macro DEFINE_FINDLOCKED")
    lines.append("Function FindLockedNew")
    for rel in exes:
        lines += [f'  StrCpy $R9 {inst(rel)}', "  Push $R9", "  Call ProbeLocked", "  Pop $R8", "  StrCmp $R8 1 findlocked_found"]
    lines += ['  StrCpy $Out ""', "  Return", "  findlocked_found:", "  StrCpy $Out $R9", "FunctionEnd"]
    # 새 판이 깔 경로 가운데 이미 있는 것(남의 파일 덮어쓰기 검사) — $Out 에 줄 목록, 없으면 빈 값
    lines += ["Function FindConflicts", '  StrCpy $Out ""', "  StrCpy $Cnt 0"]
    for i in items:
        lines += [f'  Push {inst(i["path"])}', "  Call AddConflict"]
    lines += ["  Call FinishConflicts", "FunctionEnd", "!macroend", ""]
    lines.append("!macro SUITE_INSTALL_FILES")
    cur = None
    for i in sorted(items, key=lambda i: (str(Path(i["path"]).parent), i["path"])):
        d = str(Path(i["path"]).parent)
        d = "" if d == "." else d
        if d != cur:
            lines.append(f'  SetOutPath {inst(d)}')
            cur = d
        lines.append(f"  File {q(str(stage / i['path']))}")
    lines += ["!macroend", ""]
    path.write_text("\n".join(lines), encoding="utf-8-sig")


def sevenzip_paths(sevenzip: str, setup: Path) -> set[str]:
    """`7zz l -slt` 의 파일 경로들(폴더 제외). NSIS 는 마지막 파일의 크기를 목록에 못 적어(빈 값) 경로만 믿는다 — 크기·내용은 풀어서 본다."""
    r = subprocess.run([sevenzip, "l", "-slt", str(setup)], capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0:
        fail(f"설치 파일 목록을 읽지 못했습니다: {r.stderr.strip()}")
    body = r.stdout.split("\n----------\n", 1)
    if len(body) < 2:
        fail("7zz 목록 모양을 읽지 못했습니다")
    out: set[str] = set()
    for chunk in body[1].split("\n\n"):
        block = dict(line.split(" = ", 1) for line in chunk.splitlines() if " = " in line)
        if "Path" in block and block.get("Folder") != "+":
            out.add(block["Path"].replace("\\", "/"))
    return out


def verify(sevenzip: str, setup: Path, items: list[dict], scratch: Path) -> None:
    """설치 파일 안 목록(`7zz l`)이 files.txt 와 같고, 풀어 낸 파일의 크기·sha256 이 files.txt 와 같은지 본다(manifest.json 포함)."""
    # uninstall.exe 는 NSIS 가 스스로 만들어 넣는 것이라 우리 목록에 없다(7-Zip 23 은 안 보여 주고 26 은 보여 준다)
    listed = {p for p in sevenzip_paths(sevenzip, setup) if not p.startswith("$PLUGINSDIR") and p != "uninstall.exe"}
    want = {i["path"] for i in items}
    if listed != want:
        fail(f"설치 파일 안 목록이 files.txt 와 다릅니다 — 빠짐 {sorted(want - listed)[:5]} · 더 있음 {sorted(listed - want)[:5]}")
    dst = scratch / "verify"
    r = subprocess.run([sevenzip, "x", "-y", "-bso0", "-bsp0", f"-o{dst}", str(setup)], capture_output=True, text=True)
    if r.returncode != 0:
        fail(f"설치 파일을 풀지 못했습니다: {r.stderr.strip()}")
    got = {i["path"]: (i["bytes"], i["sha256"]) for i in inventory(dst, "$PLUGINSDIR")}
    exp = {i["path"]: (i["bytes"], i["sha256"]) for i in items}
    bad = sorted(p for p in exp if got.get(p) != exp[p])
    if bad:
        fail(f"풀어 본 파일이 files.txt 와 다릅니다(크기·sha256): {bad[:5]} 외 {max(len(bad) - 5, 0)}개")


def main(argv=None) -> int:
    a = parse_args(argv)
    validate_inputs(a)
    check_no_home_path(a.designer / DESIGNER_EXE)
    makensis = tool(a.makensis, ("makensis",), "source ~/.local/opt/win-cross/env.sh")
    if not NSI.is_file() or not ICON.is_file():
        fail(f"설치 스크립트나 아이콘이 없습니다: {NSI} · {ICON}")
    now = datetime.datetime.now().astimezone()
    stamp = now.strftime("%Y%m%d-%H%M")
    version = stamp
    vi_version = f"{now.year}.{now.month * 100 + now.day}.{now.hour * 100 + now.minute}.0"
    built = now.strftime("%Y-%m-%dT%H:%M:%S%z")

    anchor = a.out.parent
    while not anchor.exists():  # 실패해도 --out 의 윗 폴더를 만들어 두지 않는다 — 이미 있는 가장 가까운 조상에 작업 폴더를 둔다
        anchor = anchor.parent
    with tempfile.TemporaryDirectory(prefix=".suite-work-", dir=anchor) as w:
        work = Path(w)
        stage = work / "stage"
        copy_tree(a.designer, stage / "designer")
        if a.model is not None:
            for name in MODEL_FILES:   # 세 파일만 — 폴더에 다른 것이 있어도 싣지 않는다
                copy_file(a.model / name, stage / MODEL_STAGE / name)
        designer_notices = sorted(p.name for p in a.designer.iterdir() if p.is_file() and any(k in p.name.upper() for k in ("LICENSE", "NOTICE", "THIRD_PARTY")))
        if not any(("THIRD_PARTY" in n.upper() or "NOTICE" in n.upper()) for n in designer_notices):
            print("경고: --designer 폴더에 제3자 고지 파일(THIRD_PARTY·NOTICE)이 없습니다 — 제3자 고지 없이 묶입니다", file=sys.stderr)
        (stage / NOTICE_NAME).write_text(notice_text(version, stage), encoding="utf-8-sig")

        items = inventory(stage)
        manifest = make_manifest(items, built, version)
        manifest_bytes = (json.dumps(manifest, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
        (stage / MANIFEST_NAME).write_bytes(manifest_bytes)
        (stage / LST_NAME).write_bytes(lst_bytes(inventory(stage)))  # manifest.json 까지 든 목록(자기 자신은 뺀다)
        items = inventory(stage)  # manifest.json·files.lst 포함 — 설치 파일 안 목록과 맞출 것
        est_kb = math.ceil(sum(i["bytes"] for i in items) / 1024)

        nsh = work / "suite.nsh"
        write_suite_nsh(nsh, stage, items)
        res = work / "result"  # 다 만들고 검증한 뒤에 --out 으로 옮긴다 — 도중에 실패하면 --out 은 생기지 않는다
        res.mkdir()
        setup = res / f"{SETUP_PREFIX}{stamp}.exe"
        cmd = [makensis, "-V2", f"-DOUTFILE={setup}", f"-DSUITE_NSH={nsh}", f"-DNOTICE_FILE={stage / NOTICE_NAME}", f"-DICON_FILE={ICON}",
               f"-DVERSION={version}", f"-DVI_VERSION={vi_version}", f"-DEST_KB={est_kb}", str(NSI)]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode != 0 or not setup.is_file():
            fail(f"makensis 가 실패했습니다(rc={r.returncode})\n{(r.stdout + r.stderr)[-1500:]}")
        sevenzip = find_sevenzip(a.sevenzip, setup)
        verify(sevenzip, setup, items, work)

        digest = sha256_file(setup)
        (res / "SHA256SUMS").write_text(f"{digest}  {setup.name}\n", encoding="utf-8")
        (res / "files.txt").write_text("".join(f"{i['sha256']}  {i['bytes']}  {i['path']}\n" for i in items), encoding="utf-8")
        (res / MANIFEST_NAME).write_bytes(manifest_bytes)
        asset = None
        if a.model is not None:   # 설치 파일과 같이 나오는 모델 자산 zip — 릴리스에 올리는 것은 리더가 한다
            make_model_asset(a.model, res / MODEL_ASSET)
            asset = {"name": MODEL_ASSET, "bytes": (res / MODEL_ASSET).stat().st_size, "sha256": sha256_file(res / MODEL_ASSET)}
        ver = subprocess.run([makensis, "-VERSION"], capture_output=True, text=True).stdout.strip()
        record = {
            "version": version, "built": built, "makensis": ver,
            "installer": {"name": setup.name, "bytes": setup.stat().st_size, "sha256": digest},
            "inputs": {"designer_exe": {"name": DESIGNER_EXE, "bytes": (a.designer / DESIGNER_EXE).stat().st_size, "sha256": sha256_file(a.designer / DESIGNER_EXE)}},
            "designer_notices": designer_notices, "sympy_runtime": runtime_files(items), "model": model_files(items) if a.model is not None else None, "model_asset": asset,
            "installed": {"files": len(items), "bytes": sum(i["bytes"] for i in items), "apps": {x["id"]: {"files": x["files"], "bytes": x["bytes"]} for x in manifest["apps"]}},
        }
        (res / "build.json").write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        a.out.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(res), str(a.out))
        setup = a.out / setup.name
    print(f"만들었습니다: {setup} ({setup.stat().st_size:,} 바이트, sha256 {digest})")
    for x in manifest["apps"]:
        print(f"  {x['id']:<9} 파일 {x['files']:>5}개  {x['bytes']:>12,} 바이트")
    return 0


if __name__ == "__main__":
    sys.exit(main())
