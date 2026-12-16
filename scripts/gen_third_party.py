#!/usr/bin/env python3
"""제3자 고지 파일 만들기: ErgoDesigner 윈도 묶음(ergo-designer.exe + WebView2Loader.dll + sympy-runtime/ + models/blink-v1/)에 실제 들어가는 남의 코드의 라이선스 전문을
THIRD_PARTY_NOTICES.txt 한 파일로 모은다(R0714). 껍데기·노트·패드·허브 플러그인 crate 가 끌어오는 Rust crate 전부(`vendor/` 에 고쳐 둔 wry 사본 포함), 노트 탭 웹 판 wasm 의 crate,
노트·패드 화면이 싣는 웹 벤더, 파이썬 보조 런타임(CPython·SymPy·mpmath), 선정기 팩 wasm, 로더·링크된 C 런타임이다.

    python3 scripts/gen_third_party.py            # 루트 THIRD_PARTY_NOTICES.txt 를 새로 쓴다
    python3 scripts/gen_third_party.py --check    # 커밋된 파일과 같은지만 본다(다르면 종료 1)
    python3 scripts/gen_third_party.py --target x86_64-pc-windows-msvc   # 다른 대상 삼중으로 만든다(기본 x86_64-pc-windows-gnu)

출처: 같은 저작권자(Moon)의 MIT 코드 — ErgoHub·ErgoNote·ErgoPad 의 `scripts/gen_third_party.py`(crate 고르기·--check·--target·전문 묶기)를 합친 것이다.
세 앱 화면은 그 저장소의 web/ 하나를 그대로 싣고(shell/build.rs), 플러그인 crate 도 경로 의존이라 고지의 정본이 그 앱 폴더 쪽에 있다 — 그래서 벤더 표·런타임 고지문·대체 전문 폴더를
**복사하지 않고** 앱 폴더의 스크립트를 불러 쓴다(importlib). 그 앱이 벤더를 바꾸면 이 파일의 `--check` 가 낡았다고 알린다. 앱 폴더 위치는 이 저장소 안 `apps/note`·`apps/pad`·`apps/hub`(R0738 — 옛 형제 저장소를 합침),
다른 폴더를 보려면 `ERGO_NOTE_DIR`·`ERGO_PAD_DIR`·`ERGO_HUB_DIR` 환경변수.

- crate: `cargo tree --locked --offline -p ergo-designer --target <대상> -e normal,no-proc-macro` 로 뽑은 일반 의존 간선의 레지스트리 crate(빌드 전용·시험 전용·proc-macro 와 그 아래는 뺀다).
  이 저장소와 apps/ 앱의 자체 crate(경로 의존)도 뺀다. 노트 탭이 싣는 웹 판 wasm(apps/note `web/core/*.wasm`)의 crate 는 노트 스크립트가 따로 뽑아 합친다. 내려받지 않는다(~/.cargo/registry 원본을 읽는다).
- crate 마다 원본 폴더 맨 위의 LICENSE*/COPYING*/NOTICE*/UNLICENSE* 를 그대로 모은다. 없으면 대체 전문(이 저장소 scripts/notices/crates → 패드 → 허브 → 노트 순)을 쓰고, 그것도 없으면 목록을 찍고 실패한다.
- 같은 전문은 한 번만 싣고 적용 대상을 그 앞에 적는다. 시각·절대경로를 넣지 않아 같은 입력이면 같은 파일이 나온다.
- 새 의존성 없음: 표준 라이브러리만, cargo 만 부른다.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
import re
import subprocess
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "THIRD_PARTY_NOTICES.txt"
TARGET = "x86_64-pc-windows-gnu"   # 건네는 실행 파일의 대상(test/build.sh … windows)
APP_CRATE = "ergo-designer"
COPYRIGHT = "© 2026 Moon. 무상 사용 허락, 보증 없음."   # LICENSE 저작권자 줄과 같이 고친다
RULE = "-" * 75
OWN_NOTICES = ROOT / "scripts" / "notices"
FALLBACK_DIR = OWN_NOTICES / "crates"   # 이 저장소 몫의 대체 전문(지금은 없어도 된다 — 형제 저장소 것으로 다 채워진다)
LICENSE_NAME = re.compile(r"^(licen[sc]e|copying|notice|unlicense)([-_. ].*)?$", re.I)
SIBLINGS = {"note": "ErgoNote", "pad": "ErgoPad", "hub": "ErgoHub"}   # 앱 이름(오류 문구용) — 폴더는 apps/<키>


def sibling_dir(key: str) -> Path:
    return Path(os.environ.get(f"ERGO_{key.upper()}_DIR") or ROOT / "apps" / key).resolve()


def load_sibling(key: str):
    """형제 저장소의 scripts/gen_third_party.py 를 따로 이름을 붙여 불러온다(셋 다 이름이 같아 그냥 import 하면 부딪친다)."""
    path = sibling_dir(key) / "scripts" / "gen_third_party.py"
    if not path.is_file():
        raise SystemExit(f"{SIBLINGS[key]} 앱 폴더의 scripts/gen_third_party.py 가 없다: {path} (ERGO_{key.upper()}_DIR 로 폴더를 알려 준다)")
    spec = importlib.util.spec_from_file_location(f"_sibling_gen_{key}", path)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = mod
    spec.loader.exec_module(mod)
    return mod


def need(mod, *names: str) -> None:
    if missing := [n for n in names if not hasattr(mod, n)]:
        raise SystemExit(f"{mod.__file__} 에 {missing} 가 없다 — 형제 저장소 스크립트가 바뀌었다. 이 파일의 load 부분을 맞춘다")


def run(args: list[str], what: str) -> str:
    r = subprocess.run(args, cwd=ROOT, capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        raise SystemExit(f"{what} 실패:\n{r.stderr[-2000:]}")
    return r.stdout


def shipped_crates(target: str) -> list[dict]:
    """실행 파일에 코드가 들어가는 레지스트리 crate. `cargo tree` 가 기능(feature)·대상별로 풀어 주므로(cargo metadata 의 resolve 는 안 켜진 선택 의존성도 간선으로 낸다) 이름·판은 tree 에서, 원본 위치는 metadata 에서 얻는다."""
    tree = run(["cargo", "tree", "--locked", "--offline", "-p", APP_CRATE, "--target", target, "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}"], "cargo tree")
    meta = json.loads(run(["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", target], "cargo metadata"))
    # source 없음 = 이 저장소·형제 저장소 자체 crate. 다만 `vendor/` 아래 사본(`[patch.crates-io]` 로 바꿔 끼운 남의 crate wry)은 남의 코드라 고지에 넣는다.
    by_key = {(p["name"], p["version"]): p for p in meta["packages"] if p["source"] is not None or "/vendor/" in p["manifest_path"].replace("\\", "/")}
    keep, own = set(), 0
    for line in tree.splitlines():
        m = re.match(r"^(\S+) v(\S+)(.*)$", line)
        if not m:
            continue
        key = (m[1], m[2])
        if key in by_key:
            keep.add(key)
        elif re.search(r"\((/|[A-Za-z]:)", m[3]):   # 경로 의존(자체 crate) — `name vX (/절대경로)`, 윈도는 `(C:\…)`
            own += 1
        else:
            raise SystemExit(f"cargo tree 의 {m[1]} {m[2]} 를 cargo metadata 에서 못 찾았다")
    if not keep or not own:
        raise SystemExit("cargo tree 에서 crate 를 못 찾았다(레지스트리·자체 crate 가 둘 다 있어야 한다)")
    return sorted((by_key[k] for k in keep), key=lambda p: (p["name"], p["version"]))


def norm(text: str) -> str:
    return text.replace("\r\n", "\n").replace("\r", "\n").strip("\n") + "\n"


def license_files(folder: Path) -> list[Path]:
    return sorted((p for p in folder.iterdir() if p.is_file() and LICENSE_NAME.match(p.name)), key=lambda p: p.name.lower())


# `*-sys` crate 는 C 원본을 하위 폴더째 품고 정적으로 이어 붙인다(onig_sys 의 oniguruma/). 그 C 코드의 저작권 고지는 crate 자기 LICENSE 와 별개라 따로 싣는다(R0740 결함 찾기 1회차).
# 시험·문서·예제 폴더의 사본은 실리지 않는 파일이라 건너뛴다.
SKIP_DIRS = {"test", "tests", "doc", "docs", "example", "examples", "sample", "samples", "bench", "benches", "target", "windows", "harnesses"}
BUNDLED_DEPTH = 3


def is_sys(name: str) -> bool:
    return name.replace("_", "-").endswith("-sys")


def bundled_license_files(folder: Path, depth: int = BUNDLED_DEPTH) -> list[Path]:
    """crate 폴더 아래 하위 폴더(깊이 `depth` 까지)에 든 C 원본의 라이선스 파일."""
    out: list[Path] = []
    def walk(d: Path, level: int) -> None:
        for sub in sorted(d.iterdir(), key=lambda x: x.name):
            if sub.is_dir() and not sub.is_symlink() and sub.name.lower() not in SKIP_DIRS and not sub.name.startswith("."):
                out.extend(license_files(sub))
                if level < depth:
                    walk(sub, level + 1)
    walk(folder, 1)
    return out


def crate_license_files(p: dict) -> list[Path]:
    folder = Path(p["manifest_path"]).parent
    found = license_files(folder)
    if is_sys(p["name"]):
        found = [*found, *bundled_license_files(folder)]
    return found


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
        for n, (text, owners) in enumerate(sorted(self.by_hash.values(), key=lambda t: (-len(t[1]), sorted(t[1])[0], t[0])), 1):
            who = textwrap.fill(", ".join(sorted(set(owners))), 100, break_on_hyphens=False)
            parts.append(f"{'=' * 75}\n전문 {n} — 적용 대상 {len(set(owners))}개\n{who}\n{RULE}\n{text}")
        return "\n".join(parts)


def merge_crates(a: list[dict], b: list[dict]) -> list[dict]:
    seen = {(p["name"], p["version"]) for p in a}
    return sorted(a + [p for p in b if (p["name"], p["version"]) not in seen], key=lambda p: (p["name"], p["version"]))


def build(target: str = TARGET) -> tuple[str, int]:
    note, pad, hub = (load_sibling(k) for k in ("note", "pad", "hub"))
    need(note, "VENDOR", "ROOT", "wasm_crates", "read_text")
    need(pad, "vendor_components", "FALLBACK_DIR", "EXTRA_NOTICES", "RUNTIME_NOTICE", "PACKS_NOTICE", "SYMPY_NOTICE", "ANATOMY_NOTICE", "ROOT")
    need(hub, "NOTICES", "ROOT")

    own_crates = shipped_crates(target)
    wasm = note.wasm_crates()   # 노트 탭이 싣는 웹 판 wasm(web/core)의 crate — ErgoNote 스크립트가 뽑는다
    own_keys = {(p["name"], p["version"]) for p in own_crates}
    wasm_only = {(p["name"], p["version"]) for p in wasm} - own_keys
    crates = merge_crates(own_crates, wasm)
    fallbacks = [FALLBACK_DIR, pad.FALLBACK_DIR, hub.NOTICES / "crates", note.ROOT / "scripts" / "third_party_extra"]

    texts, lost, lines, mpl = Texts(), [], [], []
    for p in crates:
        owner = f"{p['name']} {p['version']}"
        found = crate_license_files(p)
        if not found:
            found = [fb for d in fallbacks if (fb := d / f"{p['name']}.txt").is_file()][:1]
        if not found:
            lost.append(f"{owner} (SPDX {p['license']})")
        if p["name"] in pad.EXTRA_NOTICES:   # 옮겨 온 코드(NLopt)의 고지를 자기 LICENSE 말고 더 싣는 crate
            found = [*found, pad.FALLBACK_DIR / pad.EXTRA_NOTICES[p["name"]]]
        for f in found:
            texts.add(owner, f.read_text(encoding="utf-8", errors="replace"))
        tag = "  [노트 웹 wasm]" if (p["name"], p["version"]) in wasm_only else ""
        lines.append(f"{owner:<40} {p['license'] or '(license-file)'} https://crates.io/crates/{p['name']}/{p['version']}{tag}")
        if p["license"] and re.search(r"\bMPL-2\.0\b", p["license"]):
            mpl.append(f"{owner}  https://crates.io/crates/{p['name']}/{p['version']}")
    if lost:
        raise SystemExit("라이선스 전문 파일을 못 찾은 crate:\n  " + "\n  ".join(lost))

    web, lost_web = [], []
    # 노트 탭 화면(ErgoNote web/vendor) — 표에는 WebView2 로더도 있으나(노트 단독판 한 파일 몫) 그것은 아래 [6] 에서 한 번만 다룬다
    for name, ver, spdx, url, files in note.VENDOR:
        if not all(f.startswith("web/vendor/") for f in files):
            continue
        owner = f"{name} {ver}"
        for rel in files:
            p = note.ROOT / rel
            if p.is_file():
                texts.add(owner, p.read_text(encoding="utf-8", errors="replace"))
            else:
                lost_web.append(rel)
        web.append(f"{owner:<64} {spdx} {url}  [노트 탭]")
    # 패드 탭 화면(ErgoPad crates/pad-app/web/vendor)
    for name, version, spdx, url, files in pad.vendor_components():
        if not files:
            raise SystemExit(f"{name}: 라이선스 파일이 없다")
        owner = f"{name} {version}"
        for _fname, path in files:
            texts.add(owner, path.read_text(encoding="utf-8"))
        web.append(f"{owner:<64} {spdx} {url}  [패드 탭]")
    if lost_web:
        raise SystemExit("노트 벤더 라이선스 파일이 없다:\n  " + "\n  ".join(lost_web))
    texts.add("anatomy 스킬 (kit 일부를 옮겨 적음)", pad.ANATOMY_NOTICE.read_text(encoding="utf-8"))
    copied = ("옮겨 적은 코드 (패키지 의존 없음)\n"
              "  anatomy 스킬 kit/iso-kit.mjs·iso.css 의 일부 — MIT, Copyright (c) 2026 Ryan — 패드 탭 화면(crates/pad-app/web/regions 의 기구 도식)\n")

    # 링크·동봉되는 C 런타임·로더(ErgoHub 와 같은 교차 도구·같은 대상). 전문 파일은 ErgoHub scripts/notices/ 에 있다
    n = hub.NOTICES
    bundled = [
        ("Microsoft Edge WebView2 로더 (WebView2Loader.dll)", "1.0.3800.47", "BSD-3-Clause", "https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47",
         "exe 옆 파일로 같이 실린다(GNU 대상은 이 로더를 정적으로 못 묶는다 — test/pack-win.sh·test/pack_update.py). 전문은 Microsoft.Web.WebView2 NuGet 꾸러미의 LICENSE.txt·NOTICE.txt",
         [n / "WebView2Loader.LICENSE.txt", n / "WebView2Loader.NOTICE.txt"]),
        ("Rust 표준 라이브러리 (std·core·alloc)", "rustc 도구 묶음 판", "MIT OR Apache-2.0", "https://github.com/rust-lang/rust",
         "실행 파일에 정적으로 이어짐. 저작권 © The Rust Project Contributors. 전문은 아래 Apache-2.0·MIT 전문과 같다(저작권 줄만 다름)", []),
        ("mingw-w64 C 런타임", "교차 빌드 도구 13.0.0(Ubuntu mingw-w64 13.0.0-2ubuntu1)", "ZPL-2.1 외(파일마다 다름)", "https://www.mingw-w64.org/",
         "윈도(gnu) 실행 파일에 정적으로 이어짐(ErgoHub 와 같은 도구·대상)", [n / "mingw-w64.txt"]),
        ("임베딩 모델 blink-multilingual-64M-int8 (뜻으로 찾기, 폴더 models/blink-v1/)", "어휘 가지치기판(shell/embed-model.json)", "MIT", "https://huggingface.co/minishlab/blink-multilingual-64M-int8",
         "exe 에 들어가지 않고 설치 폴더 옆 models/blink-v1/ 에 파일로 같이 실린다(R0740). 모델 카드는 license: mit 만 적고 저작권 줄은 없다 — 아래 전문은 같은 제작사(Minish Lab)의 읽기 라이브러리 "
         "model2vec-rs LICENSE 의 저작권 줄을 쓴 것이다. 모델 카드가 밝힌 증류 원본 BAAI bge-m3 도 MIT 로 적혀 있다(우리가 확인한 것은 카드 글뿐이고, 학습 데이터 각각의 사용 조건은 확인하지 못했다)",
         [ROOT / "scripts" / "notices" / "blink-v1.LICENSE.txt"]),
        ("GCC 런타임 라이브러리 (libgcc 등)", "GCC 13", "GPL-3.0-or-later WITH GCC-exception-3.1", "https://gcc.gnu.org/",
         "윈도(gnu) 실행 파일에 정적으로 이어짐(같은 도구·대상인 ErgoHub 의 링커 지도로 확인한 것 — 이 exe 의 지도는 뜨지 않았다). "
         "GCC 런타임 라이브러리 예외 3.1 이 비 GPL 프로그램과 합쳐 건네는 것을 허락한다(해석, 법률 검토 아님). 예외 전문은 아래", [n / "GCC-exception-3.1.txt"]),
    ]
    comps = []
    for name, version, spdx, url, use, files in bundled:
        for f in files:
            if not f.is_file():
                raise SystemExit(f"{name}: 고지 파일이 없다 — {f}")
            texts.add(name, f.read_text(encoding="utf-8"))
        comps.append(f"{name} {version}\n    라이선스 {spdx} — {url}\n    {use}")

    head = (
        "ErgoDesigner 제3자 고지 (THIRD_PARTY_NOTICES)\n\n"
        f"{COPYRIGHT}\n\n"
        "ErgoDesigner 자체 코드는 MIT 라이선스다 — 전문은 같이 건네는 LICENSE. 노트·패드·허브 탭의 코드도 같은 저작권자의 MIT 코드이고, 아래는 이 프로그램에 든 남의 코드의 고지다:\n"
        "실행 파일에 들어간 Rust crate와 웹 파일, exe 옆에 같이 건네는 WebView2 로더, 폴더 sympy-runtime/ 의 파이썬 런타임과 SymPy·mpmath, 폴더 models/blink-v1/ 의 임베딩 모델.\n"
        "설치 때 쓰는 Microsoft Edge WebView2 런타임은 이 꾸러미에 들어 있지 않으며 Microsoft 약관을 따른다(로더만 들어 있다).\n"
        f"이 파일은 scripts/gen_third_party.py 가 만든다(대상 {target}, 직접 고치지 않는다 — 고치려면 원문(형제 저장소의 scripts/notices·web/vendor)을 고치고 다시 만든다).\n"
    )
    out = [
        head,
        f"[1] Rust crate {len(crates)}개 (이름 판 SPDX 출처 — 판은 Cargo.lock 에 고정)\n{RULE}\n" + "\n".join(lines) + "\n",
    ]
    if mpl:
        out.append("MPL-2.0 crate 는 고치지 않고 그대로 쓴다. 소스는 아래 주소의 crates.io 해당 판에서 받는다:\n" + "\n".join(f"  {m}" for m in mpl) + "\n")
    out += [
        f"[2] 화면에 동봉한 웹 파일 {len(web)}개 (노트 탭 = ErgoNote web/vendor, 패드 탭 = ErgoPad crates/pad-app/web/vendor — 고치지 않고 복사, 허브 탭 화면에는 남의 코드가 없다)\n{RULE}\n" + "\n".join(web) + "\n",
        copied,
        f"[3] 파이썬 런타임 공용 고지 (DLL·Visual C++·WebView2 로더) — 패드 탭이 쓰는 폴더 sympy-runtime/\n{RULE}\n" + norm(pad.RUNTIME_NOTICE.read_text(encoding="utf-8")),
        f"[4] 선정기 팩 wasm (사용자가 설치하는 팩 app/pack.wasm)\n{RULE}\n" + norm(pad.PACKS_NOTICE.read_text(encoding="utf-8")),
        f"[5] py-sympy 보조 런타임 (폴더 sympy-runtime/)\n{RULE}\n" + norm(pad.SYMPY_NOTICE.read_text(encoding="utf-8")),
        f"[6] 동봉 로더와 링크된 런타임 ({len(comps)}개)\n{RULE}\n" + "\n".join(comps) + "\n",
        f"[7] 라이선스 전문\n{RULE}\n(위 [1][2][6] 과 옮겨 적은 코드의 전문. [3]~[5] 의 전문은 각 절 안에 있다. 같은 글은 한 번만 싣고 적용 대상을 앞에 적었다.)\n",
        texts.render(),
    ]
    return "\n".join(out), len(crates)


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    ap.add_argument("--check", action="store_true", help="파일을 쓰지 않고 커밋된 THIRD_PARTY_NOTICES.txt 와 같은지만 본다")
    ap.add_argument("--target", default=TARGET, help="cargo 대상 삼중")
    args = ap.parse_args(argv)
    text, n = build(args.target)
    text = norm(text)
    if args.check:
        cur = norm(OUT.read_text(encoding="utf-8")) if OUT.is_file() else ""
        if cur != text:
            print(f"{OUT.name} 이 낡았다 — python3 scripts/gen_third_party.py --target {args.target} 로 다시 만든다", file=sys.stderr)
            return 1
        print(f"{OUT.name} 최신 (crate {n}개)")
        return 0
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT.name}: crate {n}개, {len(text):,} 글자, {len(text.encode('utf-8')):,} 바이트")
    return 0


if __name__ == "__main__":
    sys.exit(main())
