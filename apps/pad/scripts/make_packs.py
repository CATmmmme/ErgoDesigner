"""묶음(scripts/bundle_selector.py 의 출력)의 팩 폴더마다 `<이름>-<판>.odpack` 을 만든다(설계서 docs/reviews/2026-11-09_pack_design.md 2.1·2.3·5절, M8-S6).

    py -3 scripts/make_packs.py --bundle <묶음 출력> --out <새 폴더>
    (`--engine-out` 은 옛 이름 — 같은 뜻으로 받는다)

- **서명은 필요 없다** — 팩은 개인이 만들어 개인이 쓴다. 기본은 서명 없이 만든다(pack.json 하나와 files 의 파일들). 서명 키·tauri-cli 는 받지 않아도 된다.
- 만들기 전에 팩이 지금 패드 규약과 맞는지 본다: `requires.pack_api` 가 scripts/pack_api.json 과 같고, `wasm.sha256` 이 `app/pack.wasm` 행과 같고, 폴더의 파일이 pack.json files 와 똑같다(여분·빠짐·크기·sha256).
- 묶음: tar.gz(순서·mtime·uid 고정, gzip mtime 0). 첫 항목 pack.json, 그 뒤 pack.json 의 files 순서대로 일반 파일만(폴더·링크 항목 없음). 같은 입력이면 바이트도 같다.
- 선택으로 서명하려면(시험 팩·개인 키 시험용) `--key <비밀 키 파일> [--tauri-cli "<명령>"]` 을 더한다: tauri-cli 의 `signer sign`(암호는 환경변수 TAURI_SIGNING_PRIVATE_KEY_PASSWORD)이 `.sig`
  (minisign 글을 base64 로 감싼 것)를 만들고, 껍질을 벗겨 둘째 항목 pack.json.minisig 로 넣고, pack.json 에 서명한 공개 키(비밀 키 옆 `<키>.pub` 둘째 줄)를 `signer_key` 로 넣는다(pad-sel 계약).
  서명 글의 trusted comment 에 시각이 들어가므로 같은 입력도 서명을 새로 하면 바이트가 달라진다.
- 출력(과 키)이 이 저장소 안이면 거절한다.
"""
from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import io
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
from pathlib import Path

PAD_ROOT = Path(__file__).resolve().parents[1]
#: tauri-cli `signer sign -f <비밀 키 파일> <서명할 파일>` — 결과는 `<서명할 파일>.sig`. 암호는 환경변수로 받는다.
SIGN_ARGS = ("signer", "sign", "-f")
PACK_API_FILE = Path(__file__).with_name("pack_api.json")
PASSWORD_ENV = "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
VERSION = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*\Z")


def fail(msg: str):
    raise SystemExit(msg)


def inside_repo(p: Path) -> bool:
    return p.resolve().is_relative_to(PAD_ROOT.parents[1])


def public_key_line(key: Path) -> str:
    """비밀 키 옆 `<키>.pub`(tauri signer generate 가 만든 minisign 공개 키 글의 base64) → 둘째 줄 공개 키 base64 한 줄."""
    pub = key.with_name(key.name + ".pub")
    if not pub.is_file():
        fail(f"공개 키 파일이 없다: {pub} (signer_key 에 넣을 공개 키를 비밀 키 옆에 둔다)")
    lines = base64.b64decode(pub.read_text(encoding="utf-8").strip()).decode("utf-8").splitlines()
    if len(lines) < 2 or not lines[1].strip():
        fail(f"공개 키 파일 모양이 minisign 이 아니다: {pub}")
    return lines[1].strip()


def sign(tauri_cli: list[str], key: Path, data: bytes, work: Path) -> bytes:
    """data 에 대한 minisign 서명 글(tauri 의 base64 껍질을 벗긴 것). work 는 서명 중간 파일을 둘 새 폴더."""
    work.mkdir(parents=True)
    target = work / "pack.json"
    target.write_bytes(data)
    r = subprocess.run([*tauri_cli, *SIGN_ARGS, str(key), str(target)], capture_output=True, text=True, encoding="utf-8",
                       stdin=subprocess.DEVNULL, env=os.environ.copy())
    sig = target.with_name("pack.json.sig")
    if r.returncode or not sig.is_file():
        fail(f"서명 실패(종료 {r.returncode}): {r.stderr.strip()[-600:] or r.stdout.strip()[-600:]}")
    return base64.b64decode(sig.read_text(encoding="utf-8").strip(), validate=True)


def check_rows(pack_dir: Path, rows: list[dict]) -> None:
    """팩 폴더의 실제 파일이 pack.json files 와 똑같은지(여분·빠짐·크기·sha256) 본다."""
    disk = {p.relative_to(pack_dir).as_posix(): p for p in pack_dir.rglob("*") if p.is_file() and p.name != "pack.json"}
    want = {r["path"] for r in rows}
    if set(disk) != want:
        fail(f"{pack_dir.name}: 폴더와 pack.json files 가 다르다 — 빠짐 {sorted(want - set(disk))[:3]} 여분 {sorted(set(disk) - want)[:3]}")
    for r in rows:
        data = disk[r["path"]].read_bytes()
        if len(data) != r["bytes"] or hashlib.sha256(data).hexdigest() != r["sha256"]:
            fail(f"{pack_dir.name}: 파일이 pack.json 과 다르다 {r['path']}")


def write_odpack(dest: Path, pack_dir: Path, pack_json: bytes, minisig: bytes | None, rows: list[dict]) -> None:
    """pack.json, (서명하면 pack.json.minisig), 그 뒤 files 순서대로 일반 파일 항목만(mtime·uid·이름 고정). 긴 이름은 GNU 확장."""
    members = [("pack.json", pack_json), *([("pack.json.minisig", minisig)] if minisig is not None else []),
               *((r["path"], (pack_dir / r["path"]).read_bytes()) for r in rows)]
    with dest.open("xb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", filename="", mtime=0, compresslevel=9) as gz, \
            tarfile.open(fileobj=gz, mode="w", format=tarfile.GNU_FORMAT) as tar:
        for path, data in members:
            info = tarfile.TarInfo(path)
            info.size, info.mtime, info.mode, info.uid, info.gid, info.uname, info.gname = len(data), 0, 0o644, 0, 0, "", ""
            tar.addfile(info, io.BytesIO(data))


def check_contract(meta: dict, name: str) -> None:
    """서명하기 전, 팩이 현재 패드 규약(pack_api 번호)과 맞고 wasm 행이 선언과 같은지 본다 — 어긋난 묶음은 서명하지 않는다."""
    want = json.loads(PACK_API_FILE.read_text(encoding="utf-8"))["pack_api"]
    got = (meta.get("requires") or {}).get("pack_api")
    if got != want:
        fail(f"{name}: requires.pack_api 가 {got} 다 — 이 패드는 {want} 만 받는다(scripts/pack_api.json). 묶음을 다시 만든다")
    row = next((r for r in meta["files"] if r["path"] == "app/pack.wasm"), None)
    wasm = meta.get("wasm") or {}
    if row is None or row["sha256"] != wasm.get("sha256"):
        fail(f"{name}: pack.json 의 wasm.sha256 이 app/pack.wasm 행과 다르거나 행이 없다")


def make_packs(bundle: Path, out: Path, key: Path | None = None, tauri_cli: list[str] | None = None) -> list[dict]:
    """bundle/packs/<이름>/ 마다 out/<이름>-<판>.odpack 을 만든다. `key` 가 없으면 서명 없이(기본), 있으면 서명해서. 돌려주는 값 = [{name, version, sha256, bytes, file}]."""
    if inside_repo(out) or (key is not None and inside_repo(key)):
        fail("출력 폴더·비밀 키가 패드 저장소 안이다 — 산출물과 비밀 키는 저장소에 두지 않는다")
    if key is not None and not key.is_file():
        fail(f"비밀 키 파일이 없다: {key}")
    if key is not None and not tauri_cli:
        fail("서명하려면 tauri-cli 가 필요하다(PATH 의 cargo-tauri 나 --tauri-cli)")
    folders = sorted(p for p in (bundle / "packs").glob("*") if (p / "pack.json").is_file())
    if not folders:
        fail(f"{bundle / 'packs'} 에 팩이 없다 — scripts/bundle_selector.py 의 출력 폴더를 준다")
    signer_key = public_key_line(key) if key is not None else None
    planned = []
    for folder in folders:
        meta = json.loads((folder / "pack.json").read_text(encoding="utf-8"))
        if signer_key is not None:
            meta["signer_key"] = signer_key
        if meta["name"] != folder.name or not VERSION.match(meta["version"]):
            fail(f"{folder.name}: pack.json 의 name·version 이 올바르지 않다")
        dest = out / f"{meta['name']}-{meta['version']}.odpack"
        if dest.exists():
            fail(f"이미 있다(덮어쓰기 없음): {dest}")
        check_contract(meta, folder.name)
        check_rows(folder, meta["files"])
        planned.append((folder, meta, dest))
    out.mkdir(parents=True, exist_ok=True)
    result = []
    for folder, meta, dest in planned:
        pack_json = (json.dumps(meta, ensure_ascii=False, indent=1) + "\n").encode("utf-8")
        minisig = None
        if key is not None:
            work = out / f".sign-{meta['name']}"
            minisig = sign(tauri_cli, key, pack_json, work)
            for leftover in work.iterdir():   # 서명 중간 파일은 이 스크립트가 만든 것
                leftover.unlink()
            work.rmdir()
        write_odpack(dest, folder, pack_json, minisig, meta["files"])
        blob = dest.read_bytes()
        result.append({"name": meta["name"], "version": meta["version"], "sha256": hashlib.sha256(blob).hexdigest(), "bytes": len(blob), "file": str(dest)})
    return result


def parse_tauri_cli(text: str) -> list[str]:
    """--tauri-cli 한 줄 → 인자 목록. Windows 식 분리(posix=False)는 따옴표를 남기므로 양끝 따옴표를 벗기고, 실행 파일과 .js 가 실제 있는지 본다(R0748: 단독 설치기 스크립트 build_installer.py 에서 옮김)."""
    if not text:
        return [c] if (c := shutil.which("cargo-tauri")) else []
    parts = [s[1:-1] if len(s) > 1 and s[0] == s[-1] and s[0] in "\"'" else s for s in shlex.split(text, posix=False)]
    if not parts or not shutil.which(parts[0]):
        fail(f"--tauri-cli 의 실행 파일을 찾지 못했다: {parts[0] if parts else text!r}")
    for s in parts[1:]:
        if s.endswith(".js") and not Path(s).is_file():
            fail(f"--tauri-cli 의 스크립트가 없다: {s}")
    return parts


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--bundle", "--engine-out", dest="bundle", required=True, type=Path, help="scripts/bundle_selector.py 의 출력 폴더(packs/ 가 든 곳)")
    ap.add_argument("--out", required=True, type=Path, help=".odpack 을 둘 폴더(이 저장소 밖)")
    ap.add_argument("--key", type=Path, help="(선택) 서명할 때만: tauri signer 비밀 키 파일(옆에 <키>.pub 가 있어야 함). 없으면 서명 없이 만든다")
    ap.add_argument("--tauri-cli", default=os.environ.get("PAD_TAURI_CLI", ""), help='(--key 와 함께) tauri-cli 명령 한 줄(기본은 환경변수 PAD_TAURI_CLI, 없으면 PATH 의 cargo-tauri)')
    args = ap.parse_args(argv)
    tauri_cli = parse_tauri_cli(args.tauri_cli) if args.key else None
    if args.key and not tauri_cli:
        fail("tauri-cli 가 없다(PATH 의 cargo-tauri 도 --tauri-cli 도 없음)")
    result = make_packs(args.bundle.resolve(strict=True), args.out.resolve(), args.key.resolve() if args.key else None, tauri_cli)
    print(json.dumps(result, ensure_ascii=False, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
