"""제3자 고지 시험(R0714): 고르기 규칙(가짜 cargo 출력)·커밋된 THIRD_PARTY_NOTICES.txt 의 최신 여부와 낡음 감지·업데이트 zip 에 LICENSE·고지가 실리는지.
    python3 test/test_third_party.py     (저장소 루트에서; cargo 와 apps/{note,pad,hub} 가 있어야 최신 여부를 본다 — 없으면 그 시험만 건너뜀)
"""
import importlib.util
import json
import shutil
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent


def load(name: str, rel: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / rel)
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


g = load("gen_third_party", "scripts/gen_third_party.py")
pu = load("pack_update", "test/pack_update.py")
HAVE_ALL = bool(shutil.which("cargo")) and all((g.sibling_dir(k) / "scripts" / "gen_third_party.py").is_file() for k in g.SIBLINGS)


def fake_cargo(tree_lines, packages):
    """cargo tree / cargo metadata 출력을 흉내 내는 g.run 대역"""
    def run(args, what):
        return "\n".join(tree_lines) if args[1] == "tree" else json.dumps({"packages": packages})
    return run


def pkg(name, version="1.0.0", source="registry+x"):
    return {"name": name, "version": version, "source": source, "license": "MIT", "manifest_path": f"/x/{name}/Cargo.toml"}


class Selection(unittest.TestCase):
    def test_registry_crates_only_and_dedupe_markers_are_fine(self):
        tree = ["ergo-designer v0.1.0 (/w/ErgoDesigner/shell)", "ergo-note-plugin v0.1.0 (/w/ErgoNote/crates/x)", "serde v1.0.0", "serde v1.0.0 (*)", "tauri v2.0.0"]
        pk = [pkg("ergo-designer", source=None), pkg("ergo-note-plugin", source=None), pkg("serde"), pkg("tauri", "2.0.0"), pkg("buildonly")]
        with mock.patch.object(g, "run", fake_cargo(tree, pk)):
            self.assertEqual([p["name"] for p in g.shipped_crates(g.TARGET)], ["serde", "tauri"])   # 자체 crate·tree 에 없는 crate(빌드 전용) 제외

    def test_vendored_copy_of_a_foreign_crate_is_shipped_but_own_path_crates_are_not(self):
        # vendor/ 에 고쳐 둔 wry 사본은 경로 의존이어도 남의 코드라 고지에 든다 — 자체 crate(경로 의존)는 여전히 뺀다
        tree = ["ergo-designer v0.1.0 (/w/ErgoDesigner/shell)", "ergo-extra v0.1.0 (/w/ErgoDesigner/crates/ergo-extra)", "wry v0.57.1 (/w/ErgoDesigner/vendor/wry)", "serde v1.0.0"]
        vend = {**pkg("wry", "0.57.1", None), "manifest_path": "/w/ErgoDesigner/vendor/wry/Cargo.toml"}
        pk = [pkg("ergo-designer", source=None), pkg("ergo-extra", "0.1.0", None), vend, pkg("serde")]
        with mock.patch.object(g, "run", fake_cargo(tree, pk)):
            self.assertEqual([p["name"] for p in g.shipped_crates(g.TARGET)], ["serde", "wry"])

    def test_unknown_registry_crate_in_tree_fails_instead_of_being_dropped(self):
        tree = ["ergo-designer v0.1.0 (/w/shell)", "ghost v1.0.0"]
        with mock.patch.object(g, "run", fake_cargo(tree, [pkg("ergo-designer", source=None)])), self.assertRaisesRegex(SystemExit, "ghost 1.0.0"):
            g.shipped_crates(g.TARGET)

    def test_identical_texts_are_printed_once_with_all_owners(self):
        t = g.Texts()
        t.add("a 1", "MIT text\r\n")
        t.add("b 2", "MIT text\n")
        t.add("c 3", "other\n")
        out = t.render()
        self.assertEqual(out.count("MIT text"), 1)
        self.assertIn("a 1, b 2", out)

    def test_license_name_matching(self):
        ok = ["LICENSE", "LICENSE-MIT", "license-apache", "COPYING", "NOTICE", "UNLICENSE", "LICENSE.md", "LICENCE"]
        bad = ["licensed.rs", "README.md", "Cargo.toml", "notices.rs"]
        self.assertTrue(all(g.LICENSE_NAME.match(n) for n in ok))
        self.assertFalse(any(g.LICENSE_NAME.match(n) for n in bad))


class SysCrates(unittest.TestCase):
    """`*-sys` crate 가 품은 C 원본의 라이선스 파일이 빠지지 않는다(R0740 결함 찾기 1회차: onig_sys 의 oniguruma/COPYING 이 빠졌었다)."""

    def make(self, root: Path, name: str, files: list[str]) -> dict:
        for rel in files:
            f = root / name / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text("text " + rel, encoding="utf-8")
        return {"name": name, "version": "1.0.0", "manifest_path": str(root / name / "Cargo.toml")}

    def test_a_sys_crate_also_ships_the_license_of_its_bundled_c_source(self):
        with tempfile.TemporaryDirectory() as d:
            p = self.make(Path(d), "onig_sys", ["LICENSE.md", "oniguruma/COPYING", "oniguruma/test/COPYING", "oniguruma/doc/LICENSE", "src/lib.rs"])
            got = sorted(f.relative_to(Path(d) / "onig_sys").as_posix() for f in g.crate_license_files(p))
            self.assertEqual(got, ["LICENSE.md", "oniguruma/COPYING"])   # 시험·문서 폴더 사본은 실리지 않는다

    def test_a_plain_crate_keeps_only_its_own_license(self):
        with tempfile.TemporaryDirectory() as d:
            p = self.make(Path(d), "plain", ["LICENSE", "vendored/COPYING"])
            self.assertEqual([f.name for f in g.crate_license_files(p)], ["LICENSE"])

    def test_sys_name_rule(self):
        self.assertTrue(all(g.is_sys(n) for n in ("onig_sys", "windows-sys", "libz-sys")))
        self.assertFalse(any(g.is_sys(n) for n in ("onig", "sysinfo", "system-deps")))


@unittest.skipUnless(HAVE_ALL, "cargo 또는 apps/ 앱 폴더(note·pad·hub)가 없어 고지 최신 여부 시험을 건너뜀")
class SysCratesReal(unittest.TestCase):
    def test_every_shipped_sys_crate_has_all_its_license_files_in_the_notices(self):
        # 실제 실리는 -sys crate 마다 폴더 어디에 있든(시험·문서 폴더 제외) 라이선스 이름 파일이 모두 고지에 든 글과 같은 글이어야 한다
        notices = g.norm(g.OUT.read_text(encoding="utf-8"))
        crates = [p for p in g.merge_crates(g.shipped_crates(g.TARGET), []) if g.is_sys(p["name"])]
        self.assertTrue(any(p["name"] == "onig_sys" for p in crates))
        missing = []
        for p in crates:
            folder = Path(p["manifest_path"]).parent
            for f in folder.rglob("*"):
                rel = f.relative_to(folder).parts
                if f.is_file() and g.LICENSE_NAME.match(f.name) and not any(x.lower() in g.SKIP_DIRS or x.startswith(".") for x in rel[:-1]):
                    if g.norm(f.read_text(encoding="utf-8", errors="replace")) not in notices:
                        missing.append(f"{p['name']} {p['version']}: {'/'.join(rel)}")
        self.assertEqual(missing, [])


@unittest.skipUnless(HAVE_ALL, "cargo 또는 apps/ 앱 폴더(note·pad·hub)가 없어 고지 최신 여부 시험을 건너뜀")
class Committed(unittest.TestCase):
    def test_committed_notices_are_up_to_date(self):
        # 의존(Cargo.lock·형제 저장소의 crate·웹 벤더·런타임 고지)이 바뀌었는데 고지를 안 다시 만들었으면 여기서 걸린다
        self.assertEqual(g.main(["--check"]), 0)

    def test_check_notices_a_stale_file(self):
        with tempfile.TemporaryDirectory() as d:
            stale = Path(d) / "THIRD_PARTY_NOTICES.txt"
            stale.write_text(g.OUT.read_text(encoding="utf-8").replace("tauri 2.", "tauri 1.", 1), encoding="utf-8")   # 낡은 판 하나
            with mock.patch.object(g, "OUT", stale):
                self.assertEqual(g.main(["--check"]), 1)

    def test_notices_cover_every_shipped_part(self):
        text = g.OUT.read_text(encoding="utf-8")
        for needle in ("tauri 2.", "wasm-bindgen ", "[노트 웹 wasm]", "PDF.js(pdfjs-dist)", "mathlive 0.111.4", "prosemirror-model", "three 0.187.0", "CPython 3.14", "SymPy 1.14.0", "mpmath",
                       "OpenSSL", "ARM optimized-routines", "Oniguruma LICENSE", "K.Kosako", "WebView2Loader.dll", "mingw-w64 C 런타임", "GCC-exception", "MPL-2.0 crate 는 고치지 않고", "SIL OPEN FONT LICENSE", "ErgoDesigner 자체 코드는 MIT"):
            self.assertIn(needle, text, needle)
        for head in ("[1] Rust crate", "[2] 화면에 동봉한 웹 파일", "[3] 파이썬 런타임 공용 고지", "[4] 선정기 팩 wasm", "[5] py-sympy", "[6] 동봉 로더", "[7] 라이선스 전문"):
            self.assertIn(head, text, head)
        self.assertTrue(text.startswith("ErgoDesigner 제3자 고지"))
        self.assertNotIn("/home/", text)   # 절대경로를 넣지 않는다


class UpdateZip(unittest.TestCase):
    def test_zip_carries_license_and_notices_and_lists_them_in_the_manifest(self):
        with tempfile.TemporaryDirectory() as d:
            exe = Path(d) / "ergo-designer.exe"
            exe.write_bytes(b"MZ")
            z = pu.pack(exe, Path(d) / "out", "9.9.9", None, None)
            with zipfile.ZipFile(z) as zf:
                names = set(zf.namelist())
                manifest = json.loads(zf.read("ErgoDesigner/update.json"))
            for n in ("LICENSE", "THIRD_PARTY_NOTICES.txt"):
                self.assertIn(f"ErgoDesigner/{n}", names)
            self.assertEqual({f["path"] for f in manifest["files"]}, {"ergo-designer.exe", "LICENSE", "THIRD_PARTY_NOTICES.txt"})   # 목록 밖 파일 0
            self.assertEqual(names - {f"ErgoDesigner/{f['path']}" for f in manifest["files"]}, {"ErgoDesigner/update.json"})


if __name__ == "__main__":
    unittest.main()
