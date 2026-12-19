"""bundle_pack.py 시험 — 값은 모두 지어낸 것이다(제조사 ACME). wasm 소개는 가짜 명령으로 낸다. 실행: python -m unittest test_bundle_pack -v"""
import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

KIT = Path(__file__).resolve().parent
sys.path.insert(0, str(KIT))
import bundle_pack as bp  # noqa: E402
from bundle_pack import bs, make_packs  # noqa: E402

INFO = {"abi": 1, "pack": "acme", "tools": ["acme_life", "acme_life:candidates"], "catalog_files": [], "data_globs": ["catalog/ACME/*.json"]}
EXAMPLE = KIT / "rust/pack-template/example"


class Case(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.wasm = self.tmp / "pack_acme.wasm"
        self.wasm.write_bytes(b"\0asm made-up")
        self.data = self.tmp / "work"
        shutil.copytree(EXAMPLE / "catalog", self.data / "catalog")
        (self.data / "catalog/OTHER").mkdir()
        (self.data / "catalog/OTHER/Y.json").write_text("{}", encoding="utf-8")   # 글로브 밖 — 실리면 안 된다
        self.tools = self.tmp / "tools"
        shutil.copytree(EXAMPLE / "tools", self.tools)
        (self.tools / "acme_life/figure.svg").write_text("<svg/>", encoding="utf-8")
        self.out = self.tmp / "bundle"

    def info_cmd(self, info=INFO) -> list[str]:
        fake = self.tmp / f"fake_info_{len(list(self.tmp.glob('fake_info_*')))}.py"
        fake.write_text(f"import json, sys\nprint(json.dumps([{{'file': f, 'info': {info!r}}} for f in sys.argv[1:]]))\n", encoding="utf-8")
        return [sys.executable, str(fake)]

    def run_bundle(self, **kw):
        args = dict(name="ACME", title="ACME 계산(지어낸 예)", version="2026.12.18", wasm=self.wasm, data=self.data, tools=self.tools,
                    out=self.out, info_cmd=self.info_cmd(), src=KIT, serial=202612181200)
        args.update(kw)
        return bp.bundle_pack(**args)

    def fails(self, text: str, **kw):
        with self.assertRaises(SystemExit) as cm:
            self.run_bundle(**kw)
        self.assertIn(text, str(cm.exception))
        self.assertFalse(self.out.exists(), "실패했는데 출력 폴더가 생겼다")


class Golden(Case):
    def test_golden_public_pack_core_fingerprint_matches_pad(self):
        """공개 사본 pack-core 의 ABI 지문 = 패드 scripts/pack_api.json (원본은 선정기, 사본이 낡으면 여기서 잡힌다) [사용자 2026-12-18 D17]."""
        abi, sha = bs.tree_abi(KIT)
        want = json.loads(bs.PACK_API_FILE.read_text(encoding="utf-8"))
        self.assertEqual((abi, sha), (1, want["abi_api_sha256"]))
        self.assertEqual(bs.check_pack_api(sha), want["pack_api"])

    def test_golden_bundle_makes_a_pack_the_signer_accepts(self):
        meta = self.run_bundle()
        folder = self.out / "packs/ACME"
        self.assertEqual(json.loads((folder / "pack.json").read_text(encoding="utf-8")), meta)
        self.assertEqual([r["path"] for r in meta["files"]],
                         ["app/catalog/ACME/XG.json", "app/pack.wasm", "data/tools/acme_life/figure.svg", "data/tools/acme_life/tool.json"])
        self.assertEqual({k: meta[k] for k in ("pack_format", "name", "version", "serial", "requires", "tools", "catalogs")},
                         {"pack_format": 1, "name": "ACME", "version": "2026.12.18", "serial": 202612181200,
                          "requires": {"pack_api": 4, "abi": 1}, "tools": ["acme_life"], "catalogs": {}})
        self.assertEqual(meta["wasm"]["calls"], INFO["tools"])
        self.assertEqual(meta["wasm"]["data_globs"], INFO["data_globs"])
        self.assertEqual(meta["wasm"]["sha256"], bs.sha256_file(self.wasm))
        make_packs.check_contract(meta, "ACME")      # make_packs 가 만들기 전에 보는 것 그대로
        make_packs.check_rows(folder, meta["files"])

    def test_golden_cli_prints_summary(self):
        cmd = " ".join(Path(p).as_posix() for p in self.info_cmd())
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            code = bp.main(["--name", "ACME", "--title", "ACME", "--version", "1", "--wasm", str(self.wasm), "--data", str(self.data),
                            "--tools", str(self.tools), "--src", str(KIT), "--out", str(self.out), "--info-cmd", cmd])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(buf.getvalue())["files"], 4)

    def test_golden_example_tool_is_listed_by_pad(self):
        """패드 bound.rs `listing()` 은 `inputs` 배열이 있는 도구만 목록에 낸다 — 본보기 도구의 입력 키는 life.rs 가 읽는 키다."""
        spec = json.loads((EXAMPLE / "tools/acme_life/tool.json").read_text(encoding="utf-8"))
        self.assertEqual([i["key"] for i in spec["inputs"]], ["model", "load_N"])


class Edge(Case):
    def test_edge_bad_name_version_title(self):
        self.fails("팩 이름", name="acme")
        self.fails("팩 이름", name="A" * 41)
        self.fails("판은", version="1 0")
        self.fails("--title", title=" ")

    def test_edge_device_names_are_refused_like_pad(self):
        """패드 pack.rs `valid_name`·`is_device` 가 거절하는 장치 이름(COM0 도 장치)."""
        for name in ("CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM9", "LPT1", "LPT9"):
            self.fails("장치 이름", name=name)
        for name in ("COM10", "CONSOLE", "NUL_X", "LPT"):   # 패드도 받는 이름
            self.assertTrue(bp.PACK_NAME.match(name), name)

    def test_edge_forty_char_name_passes(self):
        self.assertEqual(self.run_bundle(name="A" * 40)["name"], "A" * 40)

    def test_edge_src_is_required(self):
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            bp.main(["--name", "ACME", "--title", "ACME", "--version", "1", "--wasm", str(self.wasm), "--data", str(self.data),
                     "--tools", str(self.tools), "--out", str(self.out)])
        self.assertFalse(self.out.exists())

    def test_edge_changed_abi_source_is_refused(self):
        """--src 의 abi.rs 가 패드 pack_api.json 지문과 다르면(ABI 를 고친 사본) 묶지 않는다."""
        src = self.tmp / "changed"
        for rel in (bs.ABI_RS, bs.ABI_LIB):
            (src / rel).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(KIT / rel, src / rel)
        with (src / bs.ABI_RS).open("a", encoding="utf-8") as f:
            f.write("\n// 고침\n")
        self.fails("ABI 가 바뀜", src=src)

    def test_edge_tool_id_must_be_folder_name(self):
        """패드는 tool.json 의 web_id(없으면 id)로 도구를 찾는다 — 폴더 이름과 다르면 목록에 안 나오므로 묶지 않는다."""
        path = self.tools / "acme_life/tool.json"
        spec = json.loads(path.read_text(encoding="utf-8"))
        for bad in ({**spec, "id": "acme_lifex"}, {**spec, "web_id": "acme_x"}, [spec]):
            path.write_text(json.dumps(bad), encoding="utf-8")
            self.fails("폴더 이름")

    def test_edge_existing_out_is_refused(self):
        self.out.mkdir()
        with self.assertRaises(SystemExit) as cm:
            self.run_bundle()
        self.assertIn("이미 있다", str(cm.exception))

    def test_edge_out_inside_repo_is_refused(self):
        self.fails("저장소 안", out=KIT / "never-made")
        self.assertFalse((KIT / "never-made").exists())

    def test_edge_tools_must_match_wasm(self):
        shutil.rmtree(self.tools / "acme_life")
        (self.tools / "acme_other").mkdir()
        (self.tools / "acme_other/tool.json").write_text('{"id": "acme_other"}', encoding="utf-8")
        self.fails("tool.json 이 다르다")

    def test_edge_glob_finds_nothing(self):
        shutil.rmtree(self.data / "catalog/ACME")
        self.fails("자료 글로브")

    def test_edge_abi_and_catalog_files_mismatch(self):
        self.fails("abi(2)", info_cmd=self.info_cmd({**INFO, "abi": 2}))
        self.fails("catalog_files", info_cmd=self.info_cmd({**INFO, "catalog_files": ["XG"]}))


class Regression(Case):
    def test_regression_crlf_checkout_keeps_the_fingerprint(self):
        """윈도에서 abi.rs 를 CRLF 로 받아도 지문이 같다(줄끝을 LF 로 맞춰 잰다)."""
        src = self.tmp / "crlf"
        for rel in (bs.ABI_RS, bs.ABI_LIB):
            (src / rel).parent.mkdir(parents=True, exist_ok=True)
            (src / rel).write_bytes((KIT / rel).read_bytes().replace(b"\r\n", b"\n").replace(b"\n", b"\r\n"))
        self.assertEqual(bs.tree_abi(src), bs.tree_abi(KIT))
        self.run_bundle(src=src)

    def test_regression_pack_json_is_not_in_files(self):
        meta = self.run_bundle()
        self.assertNotIn("pack.json", [r["path"] for r in meta["files"]])


if __name__ == "__main__":
    unittest.main()
