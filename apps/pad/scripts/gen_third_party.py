"""제3자 고지 파일 만들기: 설치본에 들어가는 Rust crate(wasmtime·wasmi 포함) + 동봉 웹 벤더 + 파이썬 런타임 공용 DLL·WebView2 고지 + 선정기 팩 wasm 에 든 남의 코드 + py-sympy 런타임의 라이선스 전문을 THIRD_PARTY_NOTICES.txt 한 파일로 모은다(M8-S7: 셀렉터 파이썬 엔진 고지는 엔진이 빠져 없다).

    py -3 scripts/gen_third_party.py            # 루트 THIRD_PARTY_NOTICES.txt 를 새로 쓴다
    py -3 scripts/gen_third_party.py --check    # 커밋된 파일과 같은지만 본다(다르면 종료 1)
    py -3 scripts/gen_third_party.py --target x86_64-pc-windows-msvc   # 디자이너 윈도 빌드와 같은 삼중으로 만든다

- crate 는 `cargo metadata --locked --offline --filter-platform <대상>`(기본 x86_64-pc-windows-gnu) 에서 pad-desktop(단독판 실행 파일)으로부터 *일반* 의존 간선만 따라 닿는 외부 crate 다.
  build 전용·dev 전용·proc-macro(컴파일러 안에서만 돎, 실행 파일에 코드가 안 들어감)와 그 아래로만 닿는 crate 는 뺀다. 내려받기 없음(~/.cargo/registry 원본을 읽는다).
- crate 마다 원본 폴더 맨 위의 LICENSE*/COPYING*/NOTICE*/UNLICENSE* 파일을 그대로 모은다. 하나라도 못 찾으면 목록을 찍고 실패한다.
- 같은 전문은 한 번만 싣고 적용 대상을 그 앞에 적는다. 시각·절대경로를 넣지 않아 같은 입력이면 같은 파일이 나온다.
- 새 의존성 없음: 표준 라이브러리만, cargo 만 부른다.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "THIRD_PARTY_NOTICES.txt"
TARGET = "x86_64-pc-windows-gnu"   # 디자이너 윈도 빌드 대상과 같다
APP_CRATES = ("pad-desktop", "pad-num")   # pad-num 은 pad-core 에 이어지기(F1) 전에도 고지를 미리 담는다
VENDOR = ROOT / "crates" / "pad-app" / "web" / "vendor"
RUNTIME_NOTICE = ROOT / "scripts" / "notices" / "runtime.txt"   # 파이썬 런타임이 싣고 다니는 DLL·Visual C++·WebView2 로더의 공용 고지(옛 engine.txt 에서 엔진 전용 CPython·numpy 를 빼고 옮김, R0647 M8-S7)
PACKS_NOTICE = ROOT / "scripts" / "notices" / "packs.txt"   # 선정기 팩 wasm 에 든 남의 코드(ARM optimized-routines·유니코드 표·Rust 표준 라이브러리)
SYMPY_NOTICE = ROOT / "scripts" / "notices" / "sympy.txt"   # py-sympy 런타임(scripts/build_sympy_runtime.py, W3-12): CPython 임베디드·SymPy·mpmath
#: 배포 패키지에 전문 파일이 없는 crate 의 전문(원문 그대로, 2026-11-08 조회). 출처:
#:   alloc-stdlib  https://github.com/dropbox/rust-alloc-no-stdlib/blob/master/LICENSE (BSD-3-Clause)
#:   webview2-com·webview2-com-sys  https://github.com/wravery/webview2-rs/blob/main/LICENSE (MIT)
#:   argmin·argmin-math(argmin-rs/argmin LICENSE-MIT+APACHE), equator·faer-traits·nano-gemm*·pulp-wasm-simd-flag(sarah-ek 저장소 LICENSE), winapi-x86_64-pc-windows-gnu(retep998/winapi-rs), npyz(README 저작권 문구+표준 MIT), 2026-11-09 조회
#:   wasmi·wasmi_collections·wasmi_core·wasmi_ir(wasmi-labs/wasmi v2.0.0 LICENSE-MIT+LICENSE-APACHE — 2.0.2 로 올린 뒤(R0625, 2026-11-21)에도 패키지에 전문 파일이 없고 Cargo.toml 의 license 가 같은 MIT/Apache-2.0 이라 이 전문을 그대로 쓴다)·wasmparser(bytecodealliance/wasm-tools v1.228.0 LICENSE-MIT+LICENSE-APACHE), 2026-11-13 조회
#:   cranelift-assembler-x64·cranelift-bitset·pulley-interpreter·wasmtime-internal-{component-util,core,jit-debug,jit-icache-coherence}(R0647 M8-S8, wasmtime 이 기본 기능이 되며 들어옴 — 패키지에 전문 파일이 없어 같은 저장소 bytecodealliance/wasmtime 의 wasmtime 51.0.0 LICENSE(Apache-2.0 WITH LLVM-exception)를 그대로 쓴다. Cargo.toml 의 license 가 같다)
#:   nlopt.txt 는 EXTRA_NOTICES 로 slsqp·cobyla 에 더 싣는다(NLopt COPYRIGHT 와 cobyla.c·slsqp.c 머리글)
#:   selectors  https://github.com/servo/stylo 에 전문 파일이 없어 같은 MPL-2.0 의 cssparser 0.37.0 LICENSE 를 쓴다(MPL-2.0 전문은 저작권자 이름이 없다)
FALLBACK_DIR = ROOT / "scripts" / "notices" / "crates"
ANATOMY_NOTICE = ROOT / "scripts" / "notices" / "anatomy.txt"   # anatomy 스킬(MIT) LICENSE 사본 — 기구 도식이 kit 일부를 옮겨 적었다(docs/licenses.md 'anatomy 스킬 일부 복사')
#: 자기 LICENSE 말고 옮겨 온 코드의 고지를 더 싣는 crate (slsqp·cobyla 는 NLopt C 코드를 옮긴 것, crates.io license 칸은 non-standard)
EXTRA_NOTICES = {"slsqp": "nlopt.txt", "cobyla": "nlopt.txt"}
LICENSE_NAME = re.compile(r"^(licen[sc]e|copying|notice|unlicense)([-_. ].*)?$", re.I)
#: docs/licenses.md 표의 한 줄 `| 패키지 | 판 | SPDX | …`
VENDOR_ROW = re.compile(r"^\| ([\w.-]+) \| (\d[\w.]*) \| ([\w.+-]+) \|")


def cargo_metadata(target: str = TARGET) -> dict:
    r = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", target],
                       cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        raise SystemExit(f"cargo metadata 실패:\n{r.stderr}")
    return json.loads(r.stdout)


def shipped_crates(meta: dict) -> list[dict]:
    """APP_CRATES 에서 일반 의존 간선(dep_kinds.kind == null)으로 닿는 레지스트리 crate. proc-macro 는 담지도, 그 아래로 내려가지도 않는다."""
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    roots = [i for i, p in pkgs.items() if p["name"] in APP_CRATES]
    seen, todo = set(roots), list(roots)
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            pid = dep["pkg"]
            if pid in seen or not any(k["kind"] is None for k in dep["dep_kinds"]):
                continue
            if any("proc-macro" in t["kind"] for t in pkgs[pid]["targets"]):
                continue
            seen.add(pid)
            todo.append(pid)
    out = [pkgs[i] for i in seen if pkgs[i]["source"] is not None]   # source 없음 = 워크스페이스 자체 crate
    return sorted(out, key=lambda p: (p["name"], p["version"]))


def norm(text: str) -> str:
    return text.replace("\r\n", "\n").replace("\r", "\n").strip("\n") + "\n"


def license_files(folder: Path) -> list[Path]:
    return sorted((p for p in folder.iterdir() if p.is_file() and LICENSE_NAME.match(p.name)), key=lambda p: p.name.lower())


class Texts:
    """전문 → 적용 대상 목록(같은 글은 하나로)."""

    def __init__(self):
        self.by_hash: dict[str, tuple[str, list[str]]] = {}

    def add(self, owner: str, text: str) -> None:
        text = norm(text)
        h = hashlib.sha256(text.encode("utf-8")).hexdigest()
        self.by_hash.setdefault(h, (text, []))[1].append(owner)

    def render(self) -> str:
        parts = []
        for n, (text, owners) in enumerate(sorted(self.by_hash.values(), key=lambda t: (-len(t[1]), t[1][0], t[0])), 1):
            who = textwrap.fill(", ".join(sorted(set(owners))), 100, break_on_hyphens=False)
            parts.append(f"{'=' * 75}\n전문 {n} — 적용 대상 {len(set(owners))}개\n{who}\n{'-' * 75}\n{text}")
        return "\n".join(parts)


def vendor_components() -> list[tuple[str, str, str, str, list[tuple[str, Path]]]]:
    """(이름, 판, SPDX, 출처, [(전문 이름, 파일)]) — docs/licenses.md 표가 판의 정본이다. vendor 폴더에 표에 없는 패키지가 있으면 실패."""
    rows = {m[1]: (m[2], m[3]) for line in (ROOT / "docs" / "licenses.md").read_text(encoding="utf-8").splitlines() if (m := VENDOR_ROW.match(line))}
    out = []
    mathlive = VENDOR / "mathlive"
    out.append(("mathlive", *rows.pop("mathlive"), "https://github.com/arnog/mathlive", [("LICENSE.txt", mathlive / "LICENSE.txt")]))
    out.append(("KaTeX 글꼴(mathlive 동봉 KaTeX_*.woff2 20개)", "mathlive 0.111.4 동봉", "OFL-1.1", "https://github.com/KaTeX/KaTeX/tree/main/fonts",
                [("OFL.txt", mathlive / "fonts" / "OFL.txt")]))
    for name, url in (("three", "https://www.npmjs.com/package/three"), ("lit", "https://github.com/lit/lit")):   # 3D 도식 장면(P2-L2): 셀렉터 md-scene 의 three·Lit
        out.append((name, *rows.pop(name), url, [("LICENSE.txt", VENDOR / name / "LICENSE.txt")]))
    folders = sorted(p.name for p in (VENDOR / "prosemirror").iterdir() if p.is_dir())
    if missing := sorted(set(folders) ^ set(rows)):
        raise SystemExit(f"vendor/prosemirror 폴더와 docs/licenses.md 표가 다르다: {missing}")
    for name in folders:
        version, spdx = rows[name]
        files = [(p.name, p) for p in license_files(VENDOR / "prosemirror" / name)]
        out.append((name, version, spdx, f"https://www.npmjs.com/package/{name}", files))
    return out


def build(target: str = TARGET) -> tuple[str, int]:
    meta = cargo_metadata(target)
    crates = shipped_crates(meta)
    texts, lost, lines, mpl = Texts(), [], [], []
    for p in crates:
        owner = f"{p['name']} {p['version']}"
        found = license_files(Path(p["manifest_path"]).parent)
        if not found and (fb := FALLBACK_DIR / f"{p['name']}.txt").is_file():
            found = [fb]
        if not found:
            lost.append(f"{owner} (SPDX {p['license']})")
        if p["name"] in EXTRA_NOTICES:
            found = [*found, FALLBACK_DIR / EXTRA_NOTICES[p["name"]]]
        for f in found:
            texts.add(owner, f.read_text(encoding="utf-8", errors="replace"))
        lines.append(f"{owner:<40} {p['license'] or '(license-file)'} https://crates.io/crates/{p['name']}/{p['version']}")
        if p["license"] and re.search(r"\bMPL-2\.0\b", p["license"]):
            mpl.append(f"{owner}  https://crates.io/crates/{p['name']}/{p['version']}")
    if lost:
        raise SystemExit("라이선스 전문 파일을 못 찾은 crate:\n  " + "\n  ".join(lost))

    web = []
    for name, version, spdx, url, files in vendor_components():
        if not files:
            raise SystemExit(f"{name}: 라이선스 파일이 없다")
        owner = f"{name} {version}"
        for fname, path in files:
            texts.add(owner, path.read_text(encoding="utf-8"))
        web.append(f"{owner:<48} {spdx} {url}")
    texts.add("anatomy 스킬 (kit 일부를 옮겨 적음)", ANATOMY_NOTICE.read_text(encoding="utf-8"))
    copied = ("옮겨 적은 코드 (패키지 의존 없음)\n"
              "  anatomy 스킬 kit/iso-kit.mjs·iso.css 의 일부 — MIT, Copyright (c) 2026 Ryan — crates/pad-app/web/regions 의 기구 도식(mechanism_figure.js 등)\n")

    head = (
        "ErgoPad 제3자 고지 (THIRD_PARTY_NOTICES)\n\n"
        "ErgoPad는 아래 오픈소스를 함께 싣는다. 우리 코드의 라이선스는 LICENSE(MIT)에 있고, 이 파일은 설치본에 들어가는 남의 것의 고지다.\n"
        "© 2026 Moon. 무상 사용 허락, 보증 없음.\n"
        f"이 파일은 scripts/gen_third_party.py 가 만든다(대상 {target}, 직접 고치지 않는다).\n"
    )
    out = [
        head,
        f"[1] Rust crate {len(crates)}개 (이름 판 SPDX 출처)\n{'-' * 75}\n" + "\n".join(lines) + "\n",
        "MPL-2.0 crate 는 고치지 않고 그대로 쓴다. 소스는 아래 주소의 crates.io 해당 판에서 받는다:\n" + "\n".join(f"  {m}" for m in mpl) + "\n",
        f"[2] 화면에 동봉한 웹 파일 {len(web)}개 (crates/pad-app/web/vendor, 고치지 않고 복사 — ProseMirror·three 의 OrbitControls 는 맨 이름 import 만 상대 경로로 바꿈)\n{'-' * 75}\n" + "\n".join(web) + "\n",
        copied,
        f"[3] 파이썬 런타임 공용 고지 (DLL·Visual C++·WebView2 로더)\n{'-' * 75}\n" + norm(RUNTIME_NOTICE.read_text(encoding="utf-8")),
        f"[4] 선정기 팩 wasm (설치한 팩 app/pack.wasm)\n{'-' * 75}\n" + norm(PACKS_NOTICE.read_text(encoding="utf-8")),
        f"[5] py-sympy 보조 런타임 (설치 폴더 sympy-runtime/)\n{'-' * 75}\n" + norm(SYMPY_NOTICE.read_text(encoding="utf-8")),
        f"[6] 라이선스 전문\n{'-' * 75}\n(위 [1][2] 와 옮겨 적은 코드의 전문. [3]~[5] 의 전문은 각 절 안에 있다.)\n",
        texts.render(),
    ]
    return "\n".join(out), len(crates)


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--check", action="store_true", help="파일을 쓰지 않고 커밋된 THIRD_PARTY_NOTICES.txt 와 같은지만 본다")
    ap.add_argument("--target", default=TARGET, help="cargo 대상 삼중(디자이너 윈도 빌드와 같게)")
    args = ap.parse_args(argv)
    text, n = build(args.target)
    text = norm(text)
    if args.check:
        cur = norm(OUT.read_text(encoding="utf-8")) if OUT.is_file() else ""
        if cur != text:
            print(f"{OUT.name} 이 낡았다 — py -3 scripts/gen_third_party.py --target {args.target} 로 다시 만든다", file=sys.stderr)
            return 1
        print(f"{OUT.name} 최신 (crate {n}개)")
        return 0
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT.name}: crate {n}개, {len(text):,} 글자")
    return 0


if __name__ == "__main__":
    sys.exit(main())
