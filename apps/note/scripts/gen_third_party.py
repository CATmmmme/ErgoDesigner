"""THIRD_PARTY_NOTICES.txt 를 만든다(표준 라이브러리만). 설치본에 들어가는 제3자의 이름·판·SPDX 와 라이선스 전문을 한곳에 모은다.

- Rust: `cargo tree --locked --offline` 로 설치본(Windows GNU 타깃, normal 의존만 — 빌드 전용·proc-macro 제외)과 웹 판 wasm(core/, wasm32 타깃 — 웹 판·설치형 화면이 함께 싣는다, R0625)에 들어가는 crate 를 뽑고 `cargo metadata` 에서 원본 위치를 찾아,
  각 crate 원본(~/.cargo/registry)의 LICENSE*/LICENCE*/COPYING*/NOTICE*/UNLICENSE* 전문을 같은 글끼리 묶어 한 번만 싣는다.
- 웹 벤더: web/vendor 폴더마다 동봉된 라이선스 파일을 싣는다(VENDOR 표 — 판은 각 VERSIONS.md·README 와 같다).
- 전문을 못 찾으면 쓰지 않고 실패한다(목록 출력).

사용: py -3 scripts/gen_third_party.py          # THIRD_PARTY_NOTICES.txt 쓰기
      py -3 scripts/gen_third_party.py --check  # 파일이 지금 원본과 같은지만 검사(다르면 종료 코드 1)
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY_NOTICES.txt"
MANIFEST = ROOT / "src-tauri" / "Cargo.toml"
TARGET = "x86_64-pc-windows-gnu"  # README: 설치기는 GNU 도구로 빌드한다
# 웹 판이 싣는 wasm(web/core/*.wasm)에 들어가는 crate — core/ 작업 영역의 wasm 껍데기를 wasm32 타깃으로 푼다(R0625 3단계)
WASM_MANIFEST = ROOT / "core" / "Cargo.toml"
WASM_PKG = "ergo-note-wasm"
WASM_TARGET = "wasm32-unknown-unknown"
OWN_CRATES = {"ergo-note-core", "ergo-note-wasm", "ergo-note-plugin", "ergo-common"}  # 이 저장소 자체(MIT)·orca-ui 공용 crate(우리 것) — 제3자 아님
LICENSE_PREFIXES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")

# (이름, 판, SPDX, 출처, [라이선스 파일(저장소 기준)]) — 판·출처는 각 폴더 VERSIONS.md·README·SOURCE.md 에서 옮김
V = "web/vendor/"
VENDOR = [
    ("CodeMirror 6 묶음(@codemirror/*, @lezer/* 등 23개)", "web/vendor/codemirror/VERSIONS.md 참조", "MIT", "https://codemirror.net", [V + "codemirror/LICENSES.txt"]),
    ("mathjs 와 의존 10개(complex.js, decimal.js 등)", "15.2.0", "Apache-2.0 AND MIT", "https://github.com/josdejong/mathjs", [V + "mathjs/LICENSES.txt"]),
    ("KaTeX 코드", "0.19.1", "MIT", "https://github.com/KaTeX/KaTeX", [V + "katex/LICENSE"]),
    ("KaTeX 글꼴(KaTeX_*.woff2 20개)", "0.19.1", "OFL-1.1", "https://github.com/KaTeX/KaTeX/tree/main/fonts", [V + "katex/fonts/OFL.txt"]),
    ("Lucide 아이콘(lucide-static)", "1.61.0", "ISC", "https://github.com/lucide-icons/lucide", [V + "lucide/LICENSE"]),
    ("Geist 글꼴", "1.8.2", "OFL-1.1", "https://github.com/vercel/geist-font", [V + "fonts/geist/OFL.txt"]),
    ("PDF.js(pdfjs-dist)", "6.5.438", "Apache-2.0", "https://github.com/mozilla/pdf.js", [V + "pdfjs-6.5.438/LICENSE"]),
    ("PDF.js cmaps(Adobe CMap 자원)", "6.5.438", "BSD-3-Clause", "https://github.com/mozilla/pdf.js", [V + "pdfjs-6.5.438/cmaps/LICENSE"]),
    ("PDF.js 표준 글꼴 Foxit*.pfb", "6.5.438", "BSD-3-Clause", "https://github.com/mozilla/pdf.js", [V + "pdfjs-6.5.438/standard_fonts/LICENSE_FOXIT"]),
    ("PDF.js 표준 글꼴 LiberationSans-*.ttf", "Liberation Sans 2.1.5", "OFL-1.1", "https://github.com/liberationfonts/liberation-fonts/releases/tag/2.1.5", [V + "pdfjs-6.5.438/standard_fonts/LICENSE_LIBERATION"]),
    # 한 파일 판(R0635)이 exe 안에 싣는 로더 — Microsoft.Web.WebView2 NuGet 꾸러미 1.0.3800.47 의 build/native/x64/WebView2Loader.dll 과 sha256 이 같다(src-tauri/vendor/WebView2Loader.dll.sha256), 전문은 그 꾸러미의 LICENSE.txt·NOTICE.txt
    ("Microsoft Edge WebView2 로더(WebView2Loader.dll)", "1.0.3800.47", "BSD-3-Clause", "https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47", ["src-tauri/vendor/WebView2Loader.LICENSE.txt", "src-tauri/vendor/WebView2Loader.NOTICE.txt"]),
    ("diagram-design(도식 규칙만 옮김)", "2.6.98", "MIT", "https://github.com/cathrynlavery/diagram-design", [V + "diagram-design-LICENSE"]),
]

# crate 꾸러미에 전문 파일이 없는 것 — scripts/third_party_extra/<crate>.txt 에 상류 저장소(또는 라이선스 공식 배포처) 전문을 둔다
EXTRA = {
    "alloc-stdlib": "https://github.com/dropbox/rust-alloc-no-stdlib/blob/master/LICENSE",
    "webview2-com": "https://github.com/wravery/webview2-rs/blob/main/LICENSE",
    "webview2-com-sys": "https://github.com/wravery/webview2-rs/blob/main/LICENSE",
}

HEADER = """ErgoNote 제3자 고지 (THIRD PARTY NOTICES)

ErgoNote 자체는 MIT License 입니다(LICENSE).
이 설치본에 들어가는 아래 제3자 소프트웨어는 각자의 라이선스를 따르며, 전문은 이 파일에 있습니다.
이 파일은 scripts/gen_third_party.py 가 만듭니다 — 고치지 말고 스크립트를 다시 돌리세요.

설치 때 내려받는 Microsoft Edge WebView2 런타임은 이 설치본에 들어 있지 않으며 Microsoft 약관을 따릅니다. 런타임을 찾아 부르는 로더(WebView2Loader.dll)만 들어 있습니다(아래 1절).
"""


def norm(text: str) -> str:
    return text.replace("\r\n", "\n").replace("\r", "\n").strip("\n") + "\n"


def read_text(path: Path) -> str:
    return norm(path.read_bytes().decode("utf-8", errors="replace"))


def cargo(*args: str, manifest: Path = MANIFEST) -> str:
    r = subprocess.run(["cargo", *args, "--locked", "--offline", "--manifest-path", str(manifest)], capture_output=True, text=True, encoding="utf-8")
    if r.returncode != 0:
        sys.exit(f"cargo {args[0]} 실패:\n" + r.stderr[-2000:])
    return r.stdout


def installed_crates() -> list[dict]:
    # cargo tree 가 기능(feature)을 호스트·타깃으로 나눠 풀어 준다(cargo metadata 는 합쳐 풀어 안 쓰는 crate 까지 더 나옴).
    # normal = 빌드·개발 의존 제외, no-proc-macro = proc-macro 와 그 아래(컴파일러 안에서만 돌아 실행 파일에 안 들어감) 제외
    tree = cargo("tree", "--target", TARGET, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
    want = {m.groups() for m in re.finditer(r"^(\S+) v(\S+)", tree, re.M)}
    meta = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", TARGET))
    root = next(p for p in meta["packages"] if p["id"] == meta["resolve"]["root"])
    # 이 저장소 자체 crate(앱 root·노트 플러그인)는 제3자가 아니다
    found = [p for p in meta["packages"] if (p["name"], p["version"]) in want and p is not root and p["name"] not in OWN_CRATES]
    own = 1 + len(OWN_CRATES & {n for n, _ in want})
    if len(found) != len(want) - own:
        sys.exit(f"cargo tree 의 crate {len(want) - own}개 중 metadata 에서 {len(found)}개만 찾음")
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def wasm_crates() -> list[dict]:
    # 작업 영역이라 cargo metadata 에 root 가 없다 — wasm 껍데기를 -p 로 골라 tree 를 풀고, 이 저장소 자체 crate 는 뺀다
    tree = cargo("tree", "-p", WASM_PKG, "--target", WASM_TARGET, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}", manifest=WASM_MANIFEST)
    want = {m.groups() for m in re.finditer(r"^(\S+) v(\S+)", tree, re.M)}
    meta = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", WASM_TARGET, manifest=WASM_MANIFEST))
    found = [p for p in meta["packages"] if (p["name"], p["version"]) in want and p["name"] not in OWN_CRATES]
    if len(found) != len(want) - len(OWN_CRATES & {n for n, _ in want}):
        sys.exit(f"wasm cargo tree 의 crate 중 metadata 에서 못 찾은 것이 있어요({len(found)}개만 찾음)")
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def license_files(pkg: dict) -> list[Path]:
    base = Path(pkg["manifest_path"]).parent
    found = {p for p in base.iterdir() if p.is_file() and p.name.upper().startswith(LICENSE_PREFIXES)}
    if pkg.get("license_file"):
        extra = base / pkg["license_file"]
        if extra.is_file():
            found.add(extra)
    return sorted(found)


def build() -> tuple[str, list[str]]:
    missing: list[str] = []
    out = [HEADER]

    out.append("=" * 78 + "\n1. 동봉 벤더(web/vendor·src-tauri/vendor)\n" + "=" * 78 + "\n")
    for name, ver, spdx, url, files in VENDOR:
        out.append(f"--- {name} · {ver} · {spdx}\n출처: {url}\n")
        for rel in files:
            p = ROOT / rel
            if p.is_file():
                out.append(f"[{rel}]\n{read_text(p)}")
            else:
                missing.append(rel)

    # 설치형 crate 와 웹 판 wasm crate 를 합친다 — 같은 이름·판은 한 번만(wasm 쪽 이름은 뒤에 따로 표시)
    tauri_crates = installed_crates()
    wasm_only = wasm_crates()
    seen = {(p["name"], p["version"]) for p in tauri_crates}
    crates = sorted(tauri_crates + [p for p in wasm_only if (p["name"], p["version"]) not in seen], key=lambda p: (p["name"], p["version"]))
    wasm_names = {(p["name"], p["version"]) for p in wasm_only}
    groups: dict[str, list[str]] = {}
    mpl: list[dict] = []
    notes: list[str] = []
    for pkg in crates:
        files = license_files(pkg)
        extra = ROOT / "scripts" / "third_party_extra" / (pkg["name"] + ".txt")
        if not files and pkg["name"] in EXTRA and extra.is_file():
            files = [extra]
            notes.append(f"  - {pkg['name']} {pkg['version']}: {EXTRA[pkg['name']]}")
        if not files:
            missing.append(f"crate {pkg['name']} {pkg['version']} ({pkg.get('license')})")
        for f in files:
            where = " [웹 판 wasm]" if (pkg["name"], pkg["version"]) in wasm_names else ""
            groups.setdefault(read_text(f), []).append(f"{pkg['name']} {pkg['version']} ({pkg.get('license') or '?'}){where}")
        if "MPL-2.0" in (pkg.get("license") or ""):
            mpl.append(pkg)
    out.append("=" * 78 + f"\n2. Rust crate {len(crates)}개 (설치본에 들어가는 것만, 타깃 {TARGET} 과 웹 판 wasm {WASM_TARGET})\n" + "=" * 78 + "\n")
    if mpl:
        out.append("MPL-2.0 crate 는 고치지 않고 그대로 씁니다. 소스는 crates.io 의 같은 판입니다:\n"
                   + "".join(f"  - {p['name']} {p['version']}: https://crates.io/crates/{p['name']}/{p['version']}\n" for p in mpl))
    if notes:
        out.append("crate 꾸러미에 전문 파일이 없어 아래 출처의 전문을 대신 실었습니다:\n" + "\n".join(notes) + "\n")
    out.append("같은 글의 라이선스 전문은 한 번만 싣고, 그 글을 쓰는 crate 를 위에 나열합니다.\n")
    for text, users in sorted(groups.items(), key=lambda kv: (sorted(set(kv[1]))[0], kv[0])):
        out.append("-" * 78 + "\n" + "".join(f"{u}\n" for u in sorted(set(users))) + "-" * 78 + "\n" + text)
    return "\n".join(out), missing


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").split("\n")[0])
    ap.add_argument("--check", action="store_true", help="파일을 쓰지 않고 지금 원본과 같은지만 검사")
    args = ap.parse_args()
    text, missing = build()
    if missing:
        print("라이선스 전문을 못 찾았어요(파일을 쓰지 않음):", *missing, sep="\n  ")
        return 1
    if args.check:
        same = OUT.is_file() and norm(OUT.read_bytes().decode("utf-8")) == norm(text)
        print("THIRD_PARTY_NOTICES.txt 가 원본과 " + ("같아요" if same else "달라요 — scripts/gen_third_party.py 를 다시 돌리세요"))
        return 0 if same else 1
    OUT.write_bytes(norm(text).encode("utf-8"))
    print(f"썼어요: {OUT} ({OUT.stat().st_size:,} B)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
