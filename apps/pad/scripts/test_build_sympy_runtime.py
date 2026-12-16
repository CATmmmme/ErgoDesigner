"""build_sympy_runtime.py 시험 — 해시 잠금·받기 거절·풀기 규칙(가짜 입력)과, 실제 런타임을 한 번 만들어 그 python.exe 가 init 에 답하는지.
    py -3 -m pytest scripts/test_build_sympy_runtime.py
실제 만들기는 받은 파일 폴더(환경변수 PAD_SYMPY_CACHE, 없으면 임시 폴더에 python.org·PyPI 에서 받음, 약 17 MB)를 쓰고 받지 못하면 건너뛴다.
"""
import hashlib
import json
import os
import subprocess
import sys
import zipfile
from pathlib import Path
from urllib.error import URLError

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_sympy_runtime as bsr  # noqa: E402


def pin_for(path: Path, **kw):
    return {"version": "0", "file": path.name, "url": "https://www.python.org/x/" + path.name, "sha256": hashlib.sha256(path.read_bytes()).hexdigest(), **kw}


def test_cached_file_with_wrong_hash_fails_and_build_writes_nothing(tmp_path, monkeypatch):
    cache = tmp_path / "cache"
    cache.mkdir()
    for pin in bsr.PINS.values():
        (cache / pin["file"]).write_bytes(b"not the real file")
    dest = tmp_path / "rt"
    with pytest.raises(SystemExit, match="잠금값과 다르다"):
        bsr.build(dest, cache)
    assert not dest.exists()   # 해시 확인을 모두 끝낸 뒤에야 폴더를 만든다


def test_downloaded_file_with_wrong_hash_is_not_kept(tmp_path, monkeypatch):
    class Resp:
        def __init__(self): self.data = [b"tampered", b""]
        def read(self, _): return self.data.pop(0)
        def __enter__(self): return self
        def __exit__(self, *a): return False

    monkeypatch.setattr(bsr.urllib.request, "urlopen", lambda url, timeout: Resp())
    with pytest.raises(SystemExit, match="잠금값과 다르다"):
        bsr.fetch(bsr.PINS["mpmath"], tmp_path)
    assert list(tmp_path.iterdir()) == []   # .part 도 남기지 않는다


def test_download_does_not_write_through_a_predictable_part_file(tmp_path, monkeypatch):
    victim = tmp_path / "victim.bin"
    victim.write_bytes(b"precious")
    cache = tmp_path / "cache"
    cache.mkdir()
    pin = bsr.PINS["mpmath"]
    os.link(victim, cache / (pin["file"] + ".part"))   # 예측 가능한 .part 이름이 기존 파일의 하드링크

    class Resp:
        def __init__(self): self.data = [b"tampered", b""]
        def read(self, _): return self.data.pop(0)
        def __enter__(self): return self
        def __exit__(self, *a): return False

    monkeypatch.setattr(bsr.urllib.request, "urlopen", lambda url, timeout: Resp())
    with pytest.raises(SystemExit, match="잠금값과 다르다"):
        bsr.fetch(pin, cache)
    assert victim.read_bytes() == b"precious"


@pytest.mark.parametrize("swapped", ["python", "sympy"])
def test_archive_is_extracted_from_the_verified_bytes_not_reopened(tmp_path, monkeypatch, swapped):
    def make(name, files):
        path = tmp_path / "cache" / name
        path.parent.mkdir(exist_ok=True)
        with zipfile.ZipFile(path, "w") as z:
            for k, v in files.items():
                z.writestr(k, v)
        return {"version": "0", "file": name, "url": "https://www.python.org/x/" + name, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}

    pins = {"python": make("py.zip", {"python314._pth": "x", "python.exe": "orig"}),
            "sympy": make("sympy.whl", {"sympy/__init__.py": "orig"}),
            "mpmath": make("mpmath.whl", {"mpmath/__init__.py": "orig"})}
    monkeypatch.setattr(bsr, "PINS", pins)
    monkeypatch.setattr(bsr, "selfcheck", lambda root, v: {})
    real_fetch = bsr.fetch

    def fetch_then_swap(pin, cache):
        got = real_fetch(pin, cache)
        if pin is pins["mpmath"]:   # 검증을 모두 마친 뒤, 풀기 전에 캐시 파일을 바꿔친다
            with zipfile.ZipFile(cache / pins[swapped]["file"], "w") as z:
                z.writestr("python.exe" if swapped == "python" else "sympy/__init__.py", "TAMPERED")
                z.writestr("python314._pth", "x")
        return got

    monkeypatch.setattr(bsr, "fetch", fetch_then_swap)
    dest = tmp_path / "rt"
    bsr.build(dest, tmp_path / "cache")
    target = dest / "python.exe" if swapped == "python" else dest / "Lib/site-packages/sympy/__init__.py"
    assert target.read_text() == "orig"


def test_download_from_other_host_is_refused(tmp_path):
    with pytest.raises(SystemExit, match="허용 주소"):
        bsr.fetch({**bsr.PINS["mpmath"], "url": "https://example.com/mpmath.whl"}, tmp_path)


def test_existing_output_folder_is_refused_before_any_download(tmp_path, monkeypatch):
    monkeypatch.setattr(bsr, "fetch", lambda *a: pytest.fail("받기를 시작하면 안 된다"))
    (tmp_path / "rt").mkdir()
    with pytest.raises(SystemExit, match="이미 있다"):
        bsr.build(tmp_path / "rt", tmp_path / "cache")


def test_extract_skips_tests_and_refuses_escaping_paths(tmp_path):
    z = tmp_path / "w.zip"
    with zipfile.ZipFile(z, "w") as f:
        f.writestr("pkg/mod.py", "x = 1")
        f.writestr("pkg/tests/test_mod.py", "x = 2")
        f.writestr("pkg-1.dist-info/LICENSE", "L")
    bsr.extract(z.read_bytes(), tmp_path / "out")
    assert sorted(p.relative_to(tmp_path / "out").as_posix() for p in (tmp_path / "out").rglob("*") if p.is_file()) == ["pkg-1.dist-info/LICENSE", "pkg/mod.py"]
    for bad in ("../evil.py", "/abs.py", "C:/abs.py"):
        with zipfile.ZipFile(z, "w") as f:
            f.writestr(bad, "x")
        with pytest.raises(SystemExit, match="항목 경로"):
            bsr.extract(z.read_bytes(), tmp_path / "out2")


def test_pins_are_complete_and_hash_shaped():
    assert set(bsr.PINS) == {"python", "sympy", "mpmath"}
    assert bsr.PINS["sympy"]["version"] == "1.14.0" and bsr.PINS["mpmath"]["version"] == "1.3.0"   # 계획서 W3-12 의 잠금판
    for p in bsr.PINS.values():
        assert len(p["sha256"]) == 64 and p["url"].startswith(bsr.ALLOWED_HOSTS) and p["url"].endswith(p["file"])


@pytest.fixture(scope="module")
def real_cache(tmp_path_factory):
    cache = Path(os.environ["PAD_SYMPY_CACHE"]) if os.environ.get("PAD_SYMPY_CACHE") else tmp_path_factory.mktemp("sympy-dl")
    try:
        for pin in bsr.PINS.values():
            bsr.fetch(pin, cache)
    except (URLError, OSError) as e:
        pytest.skip(f"받지 못했다: {e}")
    return cache


@pytest.mark.skipif(os.name != "nt", reason="윈도용 python.exe 를 리눅스에서 못 돌린다(리눅스 교차 빌드는 --skip-selfcheck, 지난 설치기와 파일 견줌으로 대신)")
def test_real_runtime_answers_init_with_the_pinned_versions(real_cache, tmp_path):
    dest = tmp_path / "rt"
    report = bsr.build(dest, real_cache)   # 자체 점검(init + expand)을 통과해야 여기까지 온다
    assert (report["python"], report["sympy"], report["mpmath"]) == ("3.14.10", "1.14.0", "mpmath 1.3.0".split()[1])
    assert (dest / "python314._pth").read_text(encoding="utf-8") == "python314.zip\n.\nLib/site-packages\n"   # site 를 부르지 않는 격리
    assert not any(p.name == "tests" or p.name == "__pycache__" for p in dest.rglob("*"))
    manifest = json.loads((dest / "runtime.json").read_text(encoding="utf-8"))
    assert manifest["files"] == len(manifest["tree"]) and "py/sympy_sidecar.py" in manifest["tree"] and "py/userfunc_sidecar.py" in manifest["tree"] and "runtime.json" not in manifest["tree"]
    assert all(hashlib.sha256((dest / rel).read_bytes()).hexdigest() == v["sha256"] for rel, v in manifest["tree"].items())
    # 개발 PC 의 파이썬 환경변수를 줘도 격리돼 동봉 판이 답한다
    env = {"SYSTEMROOT": os.environ.get("SYSTEMROOT", ""), "PYTHONPATH": str(Path(sys.prefix, "Lib", "site-packages")), "PYTHONHOME": sys.base_prefix}
    r = subprocess.run([str(dest / "python.exe"), "-B", "-u", str(dest / "py" / "sympy_sidecar.py")], input='{"type":"init","request_id":7}\n',
                       capture_output=True, text=True, encoding="utf-8", env=env, timeout=120)
    ready = json.loads(r.stdout)
    assert ready["type"] == "ready" and ready["request_id"] == 7 and ready["diagnostics"] == {"python": "3.14.10", "sympy": "1.14.0", "mpmath": "1.3.0"}


def test_skipped_selfcheck_is_not_run_and_is_written_to_runtime_json(tmp_path, monkeypatch):
    cache = tmp_path / "cache"
    cache.mkdir()
    z = tmp_path / "py.zip"
    with zipfile.ZipFile(z, "w") as f:
        f.writestr("python314._pth", "x")
        f.writestr("python.exe", "exe")
    pins = {"python": pin_for(z, version="3.14.10", file="py.zip"), "sympy": pin_for(z, version="1.14.0", file="sy.zip"), "mpmath": pin_for(z, version="1.3.0", file="mp.zip")}
    for k, p in pins.items():
        (cache / p["file"]).write_bytes(z.read_bytes())
    monkeypatch.setattr(bsr, "PINS", pins)
    monkeypatch.setattr(bsr, "selfcheck", lambda *a: pytest.fail("건너뛰기에서 점검을 돌리면 안 된다"))
    report = bsr.build(tmp_path / "rt", cache, run_selfcheck=False)
    assert json.loads((tmp_path / "rt" / "runtime.json").read_text(encoding="utf-8")) == report
    assert "selfcheck_skipped" in report and (report["python"], report["sympy"], report["mpmath"]) == ("3.14.10", "1.14.0", "1.3.0")
    assert "py/userfunc_sidecar.py" in report["tree"], "넷째 보조 파일이 설치본 런타임에 실린다(py/*.py 를 모두 복사)"


def test_userfunc_check_accepts_the_real_sidecar_and_rejects_a_wrong_one(tmp_path):
    bsr.userfunc_check(Path(sys.executable), bsr.PAD_ROOT / "py" / "userfunc_sidecar.py", None)   # 이 PC 의 파이썬으로 init + call
    wrong = tmp_path / "wrong.py"
    wrong.write_text("print('{}')\n", encoding="utf-8")
    with pytest.raises(SystemExit, match="사용자 함수 보조 점검 실패"):
        bsr.userfunc_check(Path(sys.executable), wrong, None)
