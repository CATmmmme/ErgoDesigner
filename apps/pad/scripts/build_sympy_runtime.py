"""py-sympy 보조 런타임 만들기(design-plan 1.3·4절, W3-12): CPython 3.14 임베디드 + SymPy·mpmath 휠을 ._pth 로 격리한 새 폴더.

    py -3 scripts/build_sympy_runtime.py --out <새 폴더> [--cache <받은 파일 폴더>]

설치본에는 이 폴더가 `sympy-runtime/` 로 들어간다(디자이너 설치 파일 installer/build_suite.py — R0748 로 단독 build_installer.py 걷음). 셀렉터 엔진 런타임(engine/runtime/)과 따로다 — 설계 1.1·Q-R ①(사용자 2026-11-09 '전부 권장안', note-0371).
셀렉터 webapp/desktop/build_runtime.py 와 같은 방식(`._pth` 로 레지스트리·PYTHONPATH·사용자 site 를 막아 설치 PC 의 Python 과 독립)이되,
설치된 파이썬을 복사하지 않고 python.org 임베디드 배포를 쓴다 — 개발 PC 의 파이썬 판에 기대지 않아 같은 입력이면 같은 폴더가 나온다.

- 받는 것은 아래 PINS 셋뿐이고 sha256 이 다르면 아무것도 쓰지 않고 실패한다. 해시의 출처: 임베디드 zip 은 python.org 의 index-windows.json(`pythonembed-3.14-64`, 3.14.10),
  휠은 PyPI JSON API(https://pypi.org/pypi/sympy/1.14.0/json, …/mpmath/1.3.0/json) 의 digests.sha256 (2026-11-09 대조). 둘 다 순수 파이썬이라 휠은 py3-none-any 하나다.
- 휠은 풀어서 `Lib/site-packages/` 에 둔다. 시험 폴더(`tests`)와 `__pycache__` 는 뺀다(크기). dist-info(라이선스 전문 포함)는 그대로 둔다.
- `py/` 에 저장소의 py/*.py(sympy_sidecar·sym_ast·sym_alg·sym_calc·userfunc_sidecar)를 복사하고, 만든 python.exe 로 init + expand 한 줄씩 보내 응답을 확인하고(자체 점검, 넷째 보조 py-userfunc 의 init + call 도 같이) 파일별 크기·sha256 을 `runtime.json` 에 쓴다.
- 해시를 확인한 바이트를 메모리에서 바로 푼다(확인 뒤 캐시 파일이 바뀌어도 영향 없음). 받은 파일은 `--cache` 에 남긴다. 이미 있는 `--out` 은 거절한다(덮어쓰기·재사용 없음).
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

PAD_ROOT = Path(__file__).resolve().parents[1]
#: 저장소 밖 작업 폴더 — test/*.sh 와 같은 `ERGO_TMP`(기본 ~/ergo-tmp).
DEFAULT_CACHE = Path(os.environ.get("ERGO_TMP") or Path.home() / "ergo-tmp") / "ErgoPad" / "sympy-dl"
#: 판 선택은 `[사용자 2026-11-09]`(CPython 은 3.14 계열 최신 안정판, SymPy·mpmath 는 사용자 지정 1.14.0·1.3.0). 계산 결과에는 영향 없음.
PINS = {
    "python": {"version": "3.14.10", "file": "python-3.14.10-embeddable-amd64.zip",
               "url": "https://www.python.org/ftp/python/3.14.10/python-3.14.10-embeddable-amd64.zip",
               "sha256": "b553e7dac884469b40e0740bb527271c3378f700b427e0485835f1bb6424361c"},
    "sympy": {"version": "1.14.0", "file": "sympy-1.14.0-py3-none-any.whl",
              "url": "https://files.pythonhosted.org/packages/a2/09/77d55d46fd61b4a135c444fc97158ef34a095e5681d0a6c10b75bf356191/sympy-1.14.0-py3-none-any.whl",
              "sha256": "e091cc3e99d2141a0ba2847328f5479b05d94a6635cb96148ccb3f34671bd8f5"},
    "mpmath": {"version": "1.3.0", "file": "mpmath-1.3.0-py3-none-any.whl",
               "url": "https://files.pythonhosted.org/packages/43/e3/7d92a15f894aa0c9c4b49b8ee9ac9850d6e63b03c9c32c0367a13ae62209/mpmath-1.3.0-py3-none-any.whl",
               "sha256": "a0b2b9fe80bbcd81a6647ff13108738cfb482d481d826cc0e02f5b35e5c88d2c"},
}
SKIP_PARTS = {"tests", "__pycache__"}
ALLOWED_HOSTS = ("https://www.python.org/", "https://files.pythonhosted.org/")


def fail(msg: str):
    raise SystemExit(msg)


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def fetch(pin: dict, cache: Path) -> bytes:
    """pin 파일의 바이트를 돌려준다(해시를 확인한 바로 그 바이트 — 풀 때 파일을 다시 열지 않는다). 해시가 다르면 실패하고 틀린 파일은 cache 에 남기지 않는다."""
    dest = cache / pin["file"]
    if dest.is_file():
        data = dest.read_bytes()
        if (got := hashlib.sha256(data).hexdigest()) != pin["sha256"]:
            fail(f"{dest} 의 sha256 이 잠금값과 다르다: {got} != {pin['sha256']}")
        return data
    if not pin["url"].startswith(ALLOWED_HOSTS):
        fail(f"허용 주소(python.org·PyPI)가 아니다: {pin['url']}")
    cache.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(pin["url"], timeout=120) as r:
        data = b"".join(iter(lambda: r.read(1 << 20), b""))   # 17 MB 이하라 메모리에 받는다
    if (got := hashlib.sha256(data).hexdigest()) != pin["sha256"]:
        fail(f"{pin['url']} 의 sha256 이 잠금값과 다르다: {got} != {pin['sha256']}")
    fd, tmp = tempfile.mkstemp(dir=cache, prefix=pin["file"] + ".", suffix=".part")   # 배타 생성 — 기존 파일·하드링크를 덮어쓰지 않는다
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(data)
        os.replace(tmp, dest)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise
    return data


def extract(data: bytes, dest: Path, name: str = "zip") -> None:
    """zip 바이트를 dest 로 푼다. 절대경로·`..` 가 든 항목은 거절하고 SKIP_PARTS 폴더는 건너뛴다."""
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for info in z.infolist():
            parts = Path(info.filename).parts
            if info.filename.startswith(("/", "\\")) or ".." in parts or (parts and ":" in parts[0]):
                fail(f"{name} 항목 경로가 잘못됐다: {info.filename}")
            if SKIP_PARTS & set(parts) or info.is_dir():
                continue
            target = dest / info.filename
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(z.read(info))


def selfcheck(root: Path, python_version: str) -> dict:
    """만든 python.exe 로 sidecar 에 init + expand 를 보내 응답을 확인한다(설치 PC 에 파이썬이 없다고 보고 PYTHONPATH 등 환경은 비운다)."""
    requests = [{"type": "init", "request_id": 0},
                {"type": "sym", "id": 1, "request_id": 1, "op": "expand", "expr": ["Pow", ["Add", ["Sym", "x"], ["Num", "1"]], 2]}]
    r = subprocess.run([str(root / "python.exe"), "-B", "-u", str(root / "py" / "sympy_sidecar.py")], env={"SYSTEMROOT": os.environ.get("SYSTEMROOT", "")},
                       input="".join(json.dumps(q) + "\n" for q in requests), capture_output=True, text=True, encoding="utf-8", timeout=300)
    try:
        ready, res = (json.loads(line) for line in r.stdout.splitlines())
    except ValueError:
        fail(f"동봉 런타임 자체 점검 실패(종료 {r.returncode}):\n{r.stdout}\n{r.stderr}")
    want = {"python": python_version, "sympy": PINS["sympy"]["version"], "mpmath": PINS["mpmath"]["version"]}
    if r.returncode or ready.get("type") != "ready" or ready.get("diagnostics") != want or res.get("kind") != "expr":
        fail(f"동봉 런타임 자체 점검 실패(종료 {r.returncode}): 기대 {want}\n{r.stdout}\n{r.stderr}")
    userfunc_check(root / "python.exe", root / "py" / "userfunc_sidecar.py", {"SYSTEMROOT": os.environ.get("SYSTEMROOT", "")})
    return ready["diagnostics"]


def userfunc_check(python: Path, script: Path, env: dict | None) -> None:
    """넷째 보조(py-userfunc, W9-2 UF1)가 같은 파이썬에서 init + call 한 번에 답하는지 본다 — 설치본에 보조 파일이 실렸다는 증거이기도 하다."""
    source = "def f(x):\n    return x + 1\n"
    requests = [{"type": "init", "request_id": 0},
                {"type": "call", "id": 1, "request_id": 1, "path": "f.py", "fingerprint": 1, "source": source, "func": "f", "args": [41.0]}]
    r = subprocess.run([str(python), "-B", "-u", str(script)], env=env, input="".join(json.dumps(q) + "\n" for q in requests),
                       capture_output=True, text=True, encoding="utf-8", timeout=120)
    try:
        ready, res = (json.loads(line) for line in r.stdout.splitlines())
    except ValueError:
        fail(f"동봉 런타임 사용자 함수 보조 점검 실패(종료 {r.returncode}):\n{r.stdout}\n{r.stderr}")
    if r.returncode or ready.get("sidecar") != "py-userfunc" or res.get("ok") is not True or res.get("value") != 42.0:
        fail(f"동봉 런타임 사용자 함수 보조 점검 실패(종료 {r.returncode}):\n{r.stdout}\n{r.stderr}")


def skipped_selfcheck(report: dict) -> dict:
    """자체 점검을 건너뛴 런타임의 runtime.json 에 남기는 표시 — 버전 필드는 점검값이 아니라 잠금값이라는 뜻."""
    return {**report, "selfcheck_skipped": "python.exe(윈도용)를 이 PC 에서 못 돌려 건너뜀 — 버전 필드는 점검값이 아니라 잠금값"}


def build(dest: Path, cache: Path, run_selfcheck: bool = True) -> dict:
    """새 폴더 dest 에 런타임을 만들고 runtime.json 내용을 돌려준다. 받기·해시 확인을 모두 끝낸 뒤에야 dest 를 만든다.
    run_selfcheck=False 면 점검을 건너뛰고 runtime.json 에 `selfcheck_skipped` 를 적는다."""
    if dest.exists():
        fail(f"런타임 폴더가 이미 있다(덮어쓰기·재사용 없음): {dest}")
    files = {k: fetch(p, cache) for k, p in PINS.items()}
    dest.mkdir(parents=True)
    extract(files["python"], dest, PINS["python"]["file"])
    pth = list(dest.glob("python3*._pth"))
    if len(pth) != 1:
        fail(f"임베디드 배포에 ._pth 가 {len(pth)}개다(1개여야 함)")
    # site 를 부르지 않는다(주석 처리된 `import site` 도 쓰지 않음) -> 레지스트리·PYTHONPATH·사용자 site 차단. 경로는 이 파일 기준.
    pth[0].write_text(f"{pth[0].stem}.zip\n.\nLib/site-packages\n", encoding="utf-8", newline="\n")
    for name in ("sympy", "mpmath"):
        extract(files[name], dest / "Lib" / "site-packages", PINS[name]["file"])
    (dest / "py").mkdir()
    for src in sorted((PAD_ROOT / "py").glob("*.py")):
        (dest / "py" / src.name).write_bytes(src.read_bytes())
    diag = selfcheck(dest, PINS["python"]["version"]) if run_selfcheck else {k: PINS[k]["version"] for k in ("python", "sympy", "mpmath")}
    listing = {p.relative_to(dest).as_posix(): {"bytes": p.stat().st_size, "sha256": sha256_of(p)} for p in sorted(dest.rglob("*")) if p.is_file()}
    report = {"method": "isolated-cpython-embeddable", **diag, "sources": {k: {"file": p["file"], "url": p["url"], "sha256": p["sha256"]} for k, p in PINS.items()},
              "files": len(listing), "bytes": sum(v["bytes"] for v in listing.values()), "tree": listing}
    if not run_selfcheck:
        report = skipped_selfcheck(report)
    (dest / "runtime.json").write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    return report


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", type=Path, required=True, help="런타임을 만들 새 폴더(있으면 거절)")
    ap.add_argument("--cache", type=Path, default=DEFAULT_CACHE, help="받은 파일을 두는 폴더(해시가 맞는 파일은 다시 받지 않는다)")
    args = ap.parse_args(argv)
    r = build(args.out.resolve(), args.cache.resolve())
    print(json.dumps({k: v for k, v in r.items() if k != "tree"}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
