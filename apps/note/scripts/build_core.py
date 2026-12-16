"""core/(Rust 순수 논리) → web/core/(웹 판이 쓰는 wasm 과 붙임 JS) 만들기·검사(표준 라이브러리만). R0625 3단계.

웹 판은 빌드 없는 정적 파일이라 만든 산출물(web/core/*)을 저장소에 올려 두고 그대로 서빙한다 — 사용자 PC 에 Rust 가 없어도 돈다.
어느 소스에서 나온 산출물인지는 web/core/build.json 에 소스 해시·wasm 해시로 남기고, 이 스크립트의 --check 가 맞는지 본다.

사용: python3 scripts/build_core.py                # 빌드해서 web/core/ 를 다시 쓴다(Rust·wasm32 타깃·wasm-bindgen-cli 필요)
      python3 scripts/build_core.py --check        # 올려 둔 web/core 가 지금 core/ 소스와 맞는지만 본다(Rust 필요 없음, 다르면 종료 코드 1)
      python3 scripts/build_core.py --verify-build # 임시 폴더에 다시 빌드해 올려 둔 wasm 과 바이트가 같은지 본다(같은 도구 판에서만 같음)

도구: rustup target add wasm32-unknown-unknown · cargo install --locked wasm-bindgen-cli --version =<core/wasm/Cargo.toml 의 wasm-bindgen 판>
빌드 폴더는 CARGO_TARGET_DIR 로 저장소 밖(예: $ERGO_TMP/ErgoNote/target-core)을 권한다. 안 주면 core/target.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORE = ROOT / "core"
OUT = ROOT / "web" / "core"
MANIFEST = OUT / "build.json"
PKG = "ergo-note-wasm"
ARTIFACT = "ergo_note_wasm"
TARGET = "wasm32-unknown-unknown"
BINDGEN_FLAGS = ["--target", "web", "--no-typescript", "--remove-name-section", "--remove-producers-section"]


def source_files() -> list[Path]:
    """산출물에 영향을 주는 소스: 두 크레이트의 Cargo.toml·Cargo.lock·src 아래 .rs"""
    files = [CORE / "Cargo.toml", CORE / "Cargo.lock", CORE / "wasm" / "Cargo.toml"]
    files += sorted((CORE / "src").rglob("*.rs")) + sorted((CORE / "wasm" / "src").rglob("*.rs"))
    return files


def source_sha256() -> str:
    h = hashlib.sha256()
    for f in source_files():
        h.update(f.relative_to(CORE).as_posix().encode() + b"\0")
        h.update(f.read_bytes().replace(b"\r\n", b"\n"))  # 윈도 줄바꿈으로 받아도 같은 해시
        h.update(b"\0")
    return h.hexdigest()


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def tool_version(cmd: list[str]) -> str:
    try:
        return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8").stdout.strip().splitlines()[0]
    except (OSError, IndexError):
        return "알 수 없음"


def locked_bindgen_version() -> str:
    m = re.search(r'^wasm-bindgen\s*=\s*"=?([\d.]+)"', (CORE / "wasm" / "Cargo.toml").read_text(encoding="utf-8"), re.M)
    if not m:
        sys.exit("core/wasm/Cargo.toml 에서 wasm-bindgen 판을 못 찾았어요")
    return m.group(1)


def build(out_dir: Path) -> None:
    """cargo 로 wasm 을 만들고 wasm-bindgen 으로 붙임 JS 와 정리된 wasm 을 out_dir 에 쓴다"""
    want = locked_bindgen_version()
    have = tool_version(["wasm-bindgen", "--version"])
    if not have.endswith(want):
        sys.exit(f"wasm-bindgen-cli 판이 맞지 않아요: 필요 {want}, 지금 '{have}' — cargo install --locked wasm-bindgen-cli --version ={want}")
    env = dict(os.environ)
    env.setdefault("CARGO_TARGET_DIR", str(CORE / "target"))
    # 산출물에 빌드한 PC 의 홈 폴더(계정 이름)가 남지 않게
    cargo_home = env.get("CARGO_HOME") or str(Path.home() / ".cargo")
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([f"--remap-path-prefix={cargo_home}=/cargo", f"--remap-path-prefix={ROOT}=/note"])
    subprocess.run(["cargo", "build", "--locked", "-p", PKG, "--release", "--target", TARGET], cwd=CORE, env=env, check=True)
    raw = Path(env["CARGO_TARGET_DIR"]) / TARGET / "release" / f"{ARTIFACT}.wasm"
    out_dir.mkdir(parents=True, exist_ok=True)
    subprocess.run(["wasm-bindgen", str(raw), "--out-dir", str(out_dir), *BINDGEN_FLAGS], check=True)


def manifest_for(out_dir: Path) -> dict:
    return {
        "source_sha256": source_sha256(),
        "wasm_sha256": sha256_file(out_dir / f"{ARTIFACT}_bg.wasm"),
        "js_sha256": sha256_file(out_dir / f"{ARTIFACT}.js"),
        "wasm_bytes": (out_dir / f"{ARTIFACT}_bg.wasm").stat().st_size,
        "wasm_bindgen": locked_bindgen_version(),
        "rustc": tool_version(["rustc", "--version"]),
        "target": TARGET,
        "만든 것": "scripts/build_core.py — 고치지 않는다. core/ 를 고친 뒤 이 스크립트를 다시 돌린다",
    }


def check() -> int:
    if not MANIFEST.exists():
        print(f"{MANIFEST.relative_to(ROOT)} 가 없어요 — python3 scripts/build_core.py 로 만드세요")
        return 1
    m = json.loads(MANIFEST.read_text(encoding="utf-8"))
    bad = []
    if m.get("source_sha256") != source_sha256():
        bad.append("core/ 소스가 올려 둔 wasm 을 만든 때와 달라요(core 를 고쳤으면 build_core.py 를 다시 돌려 web/core 를 올리세요)")
    for key, name in (("wasm_sha256", f"{ARTIFACT}_bg.wasm"), ("js_sha256", f"{ARTIFACT}.js")):
        f = OUT / name
        if not f.exists() or sha256_file(f) != m.get(key):
            bad.append(f"web/core/{name} 가 build.json 의 해시와 달라요(손으로 고쳤거나 반쯤 올렸어요)")
    for b in bad:
        print(b)
    if not bad:
        print(f"web/core 는 core/ 소스와 맞아요(wasm {m['wasm_bytes']:,} 바이트, {m['rustc']}, wasm-bindgen {m['wasm_bindgen']})")
    return 1 if bad else 0


def verify_build() -> int:
    with tempfile.TemporaryDirectory(prefix="odyssey-core-") as tmp:
        build(Path(tmp))
        m = json.loads(MANIFEST.read_text(encoding="utf-8"))
        got = sha256_file(Path(tmp) / f"{ARTIFACT}_bg.wasm")
    if got == m["wasm_sha256"]:
        print("다시 빌드한 wasm 이 올려 둔 것과 바이트까지 같아요")
        return 0
    print(f"다시 빌드한 wasm 해시 {got[:12]}… 가 올려 둔 {m['wasm_sha256'][:12]}… 와 달라요(도구 판이 다르면 달라질 수 있어요: 올려 둔 것은 {m['rustc']})")
    return 1


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    g = ap.add_mutually_exclusive_group()
    g.add_argument("--check", action="store_true", help="올려 둔 web/core 와 core 소스가 맞는지만 본다")
    g.add_argument("--verify-build", action="store_true", help="다시 빌드해 바이트가 같은지 본다")
    a = ap.parse_args()
    if a.check:
        return check()
    if a.verify_build:
        return verify_build()
    build(OUT)  # 산출물 이름이 고정이라 같은 이름으로 덮어쓴다
    MANIFEST.write_text(json.dumps(manifest_for(OUT), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"web/core 를 만들었어요(wasm {(OUT / f'{ARTIFACT}_bg.wasm').stat().st_size:,} 바이트)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
