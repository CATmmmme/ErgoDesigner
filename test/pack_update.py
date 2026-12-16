#!/usr/bin/env python3
"""ErgoDesigner 업데이트 zip 만들기(R0714 3차) — 옛 허브 배포 zip(R0748 로 pack_zip.py 걷음)과 같은 꼴, 이름만 통합 앱.

    python3 test/pack_update.py --exe <ergo-designer.exe> --out <폴더> [--dll <WebView2Loader.dll>] [--tool <ergo-pad-cli.exe>]... (--runtime <sympy-runtime 폴더> | --no-runtime) [--version <판>]

`<폴더>/ErgoDesigner-<판>.zip` : `ErgoDesigner/ergo-designer.exe` · `ErgoDesigner/WebView2Loader.dll` · `ErgoDesigner/LICENSE` · `ErgoDesigner/THIRD_PARTY_NOTICES.txt` · `ErgoDesigner/sympy-runtime/…` · `ErgoDesigner/update.json`.
LICENSE·THIRD_PARTY_NOTICES.txt 는 저장소 루트 것이다(고지는 scripts/gen_third_party.py 가 만든다, `--check` 는 test/pack-update.sh 가 먼저 돌린다) — 업데이트로 고지도 새 판 것으로 바뀌고, 묶음 설치본의 files.lst 에 있는 같은 이름 파일과 겹친다(R0714).
update.json: kind drawbom-update · format 1 · app ErgoDesigner · version · built · commit · files[{path,size,sha256}] (자기 자신은 뺌, 목록 밖 파일 0) — ErgoHub core `update::inspect_zip` 이 읽는 계약.
판 번호는 기본 `shell/Cargo.toml` 의 version. `--version` 은 시험용(지금 판보다 높은 zip 을 지어낼 때). exe 는 아무 파일이어도 만들어지지만(리눅스 시험은 가짜 exe) 업데이트로 쓰려면 윈도 exe 여야 한다.
이 이름·최상위 폴더·exe 이름은 core `AppProfile`(shell/src/update.rs `profile()`)과 같아야 한다.
"""
import argparse
import datetime
import hashlib
import json
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = PACK = "ErgoDesigner"   # update.json 의 app · zip 이름 · 최상위 폴더
EXE_NAME = "ergo-designer.exe"
LOADER_NAME = "WebView2Loader.dll"
LEGAL_NAMES = ("LICENSE", "THIRD_PARTY_NOTICES.txt")   # 저장소 루트 파일 — zip 최상위에 같이 실린다
KIND, FORMAT, MANIFEST = "drawbom-update", 1, "update.json"


def cargo_version() -> str:
    return tomllib.loads((ROOT / "shell" / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]


def git_commit() -> str | None:
    try:
        h = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, capture_output=True, text=True, timeout=10, check=True)
        d = subprocess.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=ROOT, capture_output=True, text=True, timeout=10, check=True)
        return h.stdout.strip() + ("-dirty" if d.stdout.strip() else "")
    except (OSError, subprocess.SubprocessError):
        return None


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for buf in iter(lambda: f.read(1 << 20), b""):
            h.update(buf)
    return h.hexdigest()


def pack(exe: Path, out_dir: Path, version: str, dll: Path | None, runtime: Path | None, tools: list[Path] | None = None) -> Path:
    files: dict[str, Path] = {EXE_NAME: exe}
    for t in tools or []:   # 에이전트 도구(ergo-pad-cli.exe) — 업데이트가 폴더를 통째로 바꾸므로 zip 에 없으면 설치본에서 사라진다
        files[t.name] = t
    if dll is not None:
        files[LOADER_NAME] = dll
    for n in LEGAL_NAMES:
        if not (ROOT / n).is_file():
            raise SystemExit(f"{n} 이 저장소 루트에 없다 — python3 scripts/gen_third_party.py 로 만든다")
        files[n] = ROOT / n
    if runtime is not None:
        for p in sorted(runtime.rglob("*")):
            if p.is_file():
                files["sympy-runtime/" + p.relative_to(runtime).as_posix()] = p
    manifest = {"kind": KIND, "format": FORMAT, "app": APP, "version": version,
                "built": datetime.datetime.now().astimezone().strftime("%Y-%m-%dT%H:%M:%S%z"), "commit": git_commit(),
                "files": [{"path": n, "size": p.stat().st_size, "sha256": sha256(p)} for n, p in files.items()]}
    out_dir.mkdir(parents=True, exist_ok=True)
    out = out_dir / f"{PACK}-{version}.zip"
    tmp = out.with_name(out.name + ".tmp")
    with zipfile.ZipFile(tmp, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as z:
        for name, p in files.items():
            z.write(p, f"{PACK}/{name}")
        z.writestr(f"{PACK}/{MANIFEST}", json.dumps(manifest, ensure_ascii=False, indent=1))
    tmp.replace(out)
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--exe", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--dll", type=Path)
    ap.add_argument("--tool", type=Path, action="append", default=[], help="최상위에 같이 넣을 실행 파일(ergo-pad-cli.exe 따위) — 되풀이 가능")
    ap.add_argument("--runtime", type=Path)
    ap.add_argument("--no-runtime", action="store_true", help="런타임 없는 시험용 zip(리눅스 시험·빠른 시험). 이 zip 으로 업데이트하면 설치본의 sympy-runtime/ 이 사라진다")
    ap.add_argument("--version", default=None)
    a = ap.parse_args()
    for p in (a.exe, a.dll, *a.tool):
        if p is not None and not p.is_file():
            print(f"파일이 없습니다: {p}", file=sys.stderr)
            return 1
    if a.runtime is None and not a.no_runtime:   # 업데이트는 폴더를 통째로 바꾼다 — 런타임이 빠진 zip 은 패드 기호 계산을 끊는다(R0714 설치 맞물림 시험, 윈도 가상 머신)
        print("--runtime <sympy-runtime 폴더>(또는 시험용 --no-runtime)이 필요합니다", file=sys.stderr)
        return 1
    if a.runtime is not None and not a.runtime.is_dir():
        print(f"런타임 폴더가 아닙니다: {a.runtime}", file=sys.stderr)
        return 1
    z = pack(a.exe, a.out, a.version or cargo_version(), a.dll, a.runtime, a.tool)
    with zipfile.ZipFile(z) as zf:
        print(f"{z} {z.stat().st_size}바이트 — 파일 {len(zf.namelist())}개")
    return 0


if __name__ == "__main__":
    sys.exit(main())
