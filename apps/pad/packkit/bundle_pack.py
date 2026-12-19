"""팩 키트 묶기: 팩 크레이트로 지은 wasm 과 자료·도구 정의를 서명 전 '팩 폴더'(<out>/packs/<NAME>/)로 묶는다. 표준 라이브러리만.

    python bundle_pack.py --name ACME --title "ACME 계산" --version 2026.12.18 --wasm <pack_x.wasm> --data <자료 뿌리> --tools <도구 폴더> --src <작업> --out <새 폴더>

- 도구·자료 글로브는 손으로 적지 않는다: wasm 의 `pack_info()` 를 패드 호스트로 읽는다(`--info-cmd`, 기본은 환경 변수 PAD_WASM_INFO
  또는 패드의 `cargo run … -p pad-sel --features wasmtime --example wasm_info --`).
- `--data` 아래에서 소개의 `data_globs` 를 펼친 파일을 `app/<같은 경로>` 로, `--tools/<도구 id>/`(tool.json 이 든 폴더)를 `data/tools/<도구 id>/` 로 복사한다.
  tool.json 의 `web_id`(없으면 `id`)는 폴더 이름과 같아야 하고(패드는 그 이름으로 도구를 찾는다), 그 이름들이 소개의 도구와 같아야 한다.
- pack.json: `pack_format` 1, `requires.pack_api`(= ../scripts/pack_api.json), `wasm` 절(abi·sha256·calls·data_globs·한도), `files`(pack.json 을 뺀 모든 파일의 path·bytes·sha256).
- 지문: `--src`(그 아래 rust/pack-core 로 wasm 을 지은 폴더, 꼭 준다)의 abi.rs·ABI_VERSION 지문이 pack_api.json 과 같아야 한다 — 다르면 이 패드가 받지 않는 팩이라 묶지 않는다.
- 서명은 하지 않는다. 다음 단계: `PAD_PACK_KEY=<키> PAD_TAURI_CLI="…" bash ../scripts/sign_packs.sh <out> <새 출력>`(안에서 make_packs.py 가 규약·파일 목록을 다시 대조하고 서명한다).
- 지문·파일 목록·소개 읽기·글로브 펼치기는 ../scripts/bundle_selector.py 의 함수를 그대로 쓴다.
"""
from __future__ import annotations

import argparse
import json
import re
import shlex
import shutil
import sys
from datetime import datetime
from pathlib import Path

KIT = Path(__file__).resolve().parent
sys.path.insert(0, str(KIT.parent / "scripts"))
import bundle_selector as bs  # noqa: E402
import make_packs  # noqa: E402

#: 팩 이름 — 대문자 영문 시작, 40자 이하 [사용자 2026-12-18] (PACK_RULES.md '이름'). 장치 이름은 패드 pack.rs `is_device` 처럼 거절한다
#: (이 글자 범위에는 `.`·`$`·¹²³ 이 없어 CON·PRN·AUX·NUL·COM0~9·LPT0~9 만 남는다).
PACK_NAME = re.compile(r"(?!(?:CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9])\Z)[A-Z][A-Z0-9_]{0,39}\Z")


def tool_id(path: Path) -> str:
    """tool.json 의 `web_id`(없으면 `id`). 폴더 이름과 다르면 실패 — 패드는 이 이름으로 도구를 찾고, 묶기는 폴더째 data/tools/<이름>/ 로 옮긴다."""
    try:
        spec = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        bs.fail(f"{path}: 읽지 못했다({type(e).__name__})")
    tid = (spec.get("web_id") or spec.get("id")) if isinstance(spec, dict) else None
    if tid != path.parent.name:
        bs.fail(f"{path}: web_id(없으면 id) {tid!r} 가 폴더 이름 {path.parent.name!r} 와 다르다")
    return tid


def bundle_pack(name: str, title: str, version: str, wasm: Path, data: Path, tools: Path, out: Path, info_cmd: list[str],
                src: Path, serial: int | None = None) -> dict:
    """out/packs/<name>/ 을 만들고 pack.json 내용을 돌려준다. 어긋나면 출력 폴더를 만들기 전에 SystemExit."""
    if not PACK_NAME.match(name):
        bs.fail(f"팩 이름은 대문자 영문으로 시작하는 [A-Z0-9_] 40자 이하이고 장치 이름(CON·COM1 등)이 아니다: {name!r}")
    if not title.strip():
        bs.fail("--title 이 비었다")
    if not make_packs.VERSION.match(version):
        bs.fail(f"판은 [A-Za-z0-9][A-Za-z0-9._-]* 꼴이다: {version!r}")
    if out.exists():
        bs.fail(f"출력 폴더가 이미 있다: {out}")
    if make_packs.inside_repo(out):
        bs.fail("출력 폴더가 저장소 안이다 — 제조사 자료가 든 묶음은 저장소 밖에 둔다")
    abi, api_sha = bs.tree_abi(src)
    pack_api = bs.check_pack_api(api_sha)
    info = bs.read_pack_info({name: wasm}, info_cmd)[name]
    if info.get("abi") != abi:
        bs.fail(f"wasm 의 abi({info.get('abi')}) 가 pack-core ABI_VERSION({abi}) 와 다르다 — 이 키트로 지은 wasm 이 아니다")
    specs = {t: {"name": t, "pack": name} for t in map(tool_id, sorted(tools.glob("*/tool.json")))}
    tool_ids = bs.check_tools_match(specs, {name: info})[name]
    data_paths = bs.pack_data_files(data, info, None)[0]
    folder = out / "packs" / name
    for rel in data_paths:
        (folder / "app" / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(data / rel, folder / "app" / rel)
    (folder / "app").mkdir(parents=True, exist_ok=True)
    shutil.copyfile(wasm, folder / "app/pack.wasm")
    for t in tool_ids:
        shutil.copytree(tools / t, folder / "data/tools" / t)
    meta = {
        "pack_format": bs.PACK_FORMAT, "name": name, "title": title, "version": version,
        "serial": serial or int(datetime.now(bs.KST).strftime("%Y%m%d%H%M")),
        "requires": {"pack_api": pack_api, "abi": abi}, "abi_api_sha256": api_sha, "tools": tool_ids, "catalogs": {},
        "wasm": {"abi": abi, "sha256": bs.sha256_file(wasm), "calls": info["tools"], "catalog_dir": None, "catalogs": [],
                 "data_globs": info.get("data_globs", []), "limits": bs.WASM_LIMITS},
        "files": bs.file_rows(folder, [p for p in folder.rglob("*") if p.is_file()]),
    }
    bs.write_json(folder / "pack.json", meta)
    return meta


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--name", required=True, help="팩 이름(pack.json name, 대문자)")
    ap.add_argument("--title", required=True, help="패드 화면에 보일 팩 제목")
    ap.add_argument("--version", required=True, help="판(예 2026.12.18)")
    ap.add_argument("--wasm", required=True, type=Path, help="cargo build --release --target wasm32-unknown-unknown 이 낸 pack_<이름>.wasm")
    ap.add_argument("--data", required=True, type=Path, help="자료 뿌리 — 소개의 data_globs 가 이 아래에서 펼쳐진다")
    ap.add_argument("--tools", required=True, type=Path, help="<도구 id>/tool.json 폴더들이 든 곳")
    ap.add_argument("--out", required=True, type=Path, help="새 출력 폴더(없어야 함, 저장소 밖)")
    ap.add_argument("--src", required=True, type=Path, help="wasm 을 지은 rust/pack-core 가 든 폴더(SKILL 5단계의 <작업>)")
    ap.add_argument("--info-cmd", default="", help="팩 소개를 읽는 명령(뒤에 wasm 경로가 붙는다)")
    ap.add_argument("--serial", type=int, help="pack.json serial(기본: 지금 시각 YYYYMMDDHHMM)")
    a = ap.parse_args(argv)
    info_cmd = shlex.split(a.info_cmd) if a.info_cmd else bs.default_info_cmd()
    meta = bundle_pack(a.name, a.title, a.version, a.wasm.resolve(strict=True), a.data.resolve(strict=True), a.tools.resolve(), a.out.resolve(),
                       info_cmd, a.src.resolve(), a.serial)
    print(json.dumps({"out": str(a.out.resolve()), "name": meta["name"], "version": meta["version"], "pack_api": meta["requires"]["pack_api"],
                      "tools": meta["tools"], "files": len(meta["files"]), "bytes": sum(r["bytes"] for r in meta["files"])}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
