"""installer/build_suite.py 와 installer/ergo.nsi 시험 — 가짜 ErgoDesigner 폴더로 묶어 보고, 설치 파일 안 목록(7zz l)·잘못된 인자·Wine 조용한 설치까지 본다.
ErgoDesigner 하나만 까는 설치 파일(R0714, 사용자 2026-12-01)이다 — 덮어 설치가 예전 단독판·런처를 지우는지도 Wine 으로 본다.

    source ~/.local/opt/win-cross/env.sh && python3 -m unittest installer/test_build_suite.py
    (makensis 나 NSIS 를 여는 7-Zip 이 없으면 묶기 시험은 이유를 적고 건너뛴다. Wine 이 없으면 Wine 시험만 건너뛴다.)
"""
import contextlib
import hashlib
import importlib.util
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
WINE_BIN = Path.home() / ".local/opt/win-run/bin"
WINE = WINE_BIN / "wine"
spec = importlib.util.spec_from_file_location("build_suite", HERE / "build_suite.py")
bs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bs)


class HomePath(unittest.TestCase):
    def test_regression_an_exe_that_carries_a_builder_home_folder_is_refused(self):
        with tempfile.TemporaryDirectory() as t:
            exe = Path(t) / "ergo-designer.exe"
            for home in ("/home/somebody/.cargo/x.rs", "C:/Users/somebody/.cargo/x.rs"):
                exe.write_bytes(pe("D") + home.encode())
                with self.assertRaises(SystemExit) as e:
                    bs.check_no_home_path(exe)
                self.assertIn("1곳", str(e.exception))
                self.assertNotIn("somebody", str(e.exception))
            exe.write_bytes(pe("D") + b"/build/.cargo/x.rs")
            bs.check_no_home_path(exe)


def wine_env(prefix, drop=()):
    """임시 `WINEPREFIX` 를 쓰는 환경 사전. `drop` 의 이름은 빼고 PATH 앞에 win-run 의 bin 을 둔다."""
    env = {**os.environ, "WINEPREFIX": str(prefix), "WINEDEBUG": "-all", "WINEARCH": "win64"}
    for name in drop:
        env.pop(name, None)
    env["PATH"] = f"{WINE_BIN}:{env['PATH']}"
    return env


def pe(tag: str) -> bytes:
    return b"MZ" + tag.encode() * 50


def sha(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def make_designer(d: Path, notices=True, runtime=True, loader=True, extra=()):
    """ErgoDesigner 폴더(ergo-designer.exe·WebView2Loader.dll·sympy-runtime/) — 지어낸 파일. python.exe 는 """
    d.mkdir(parents=True, exist_ok=True)
    (d / "ergo-designer.exe").write_bytes(pe("D"))
    if loader:
        (d / "WebView2Loader.dll").write_bytes(b"dll-designer")
    if runtime:
        (d / "sympy-runtime" / "py").mkdir(parents=True, exist_ok=True)
        (d / "sympy-runtime" / "python.exe").write_bytes(pe("E"))
        (d / "sympy-runtime" / "py" / "sympy_sidecar.py").write_text("print('sidecar')\n")
        (d / "sympy-runtime" / "LICENSE.txt").write_text("python license\n")
    for rel in extra:  # 지난 판에만 있던 파일 흉내 — 경로(/)와 이름
        (d / rel).parent.mkdir(parents=True, exist_ok=True)
        (d / rel).write_bytes(pe("X") if rel.endswith(".exe") else b"x")
    if notices:
        (d / "LICENSE").write_text("MIT License (designer)\n")
        (d / "THIRD_PARTY_NOTICES.txt").write_text("designer 제3자 고지\n", encoding="utf-8")
    return d


def make_model(d: Path, skip: str = "") -> Path:
    """가짜 모델 폴더(blink-v1 의 세 파일 이름, skip 은 만들지 않을 파일) — 내용은 시험용 바이트."""
    d.mkdir(parents=True)
    for name in bs.MODEL_FILES:
        if name != skip:
            (d / name).write_bytes(("모델 " + name).encode("utf-8") * 5)
    (d / "README.md").write_text("싣지 않는 파일")
    return d


class Base(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        t = Path(cls.tmp.name)
        cls.t = t
        cls.designer = make_designer(t / "designer")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def argv(self, out, **over):
        a = dict(designer=self.designer, out=out)
        a.update(over)
        flags = []
        for k, v in a.items():
            flags += ["--" + k.replace("_", "-"), str(v)]
        return flags

    def stops(self, out, text, **over):
        with self.assertRaises(SystemExit) as cm:
            bs.main(self.argv(out, **over))
        self.assertIn(text, str(cm.exception.code))
        self.assertFalse(out.exists(), "멈췄는데 --out 이 만들어졌다")


class Stops(Base):
    """인자 검사 — makensis·7-Zip 이 없어도 돈다."""

    def a(self, out, **over):
        return self.stops(out, over.pop("text"), **over)

    def test_missing_required_argument_exits_2(self):
        with self.assertRaises(SystemExit) as cm:
            bs.main(["--designer", str(self.designer)])
        self.assertEqual(cm.exception.code, 2)

    def test_removed_standalone_flags_are_refused_with_a_reason(self):
        # 사용자 2026-12-01 "개별앱은 사용 안 할게" — 런처·노트·패드·뷰어·허브 인자는 없앴고 쓰면 이유를 알려 주며 멈춘다.
        for flag in ("--launcher", "--note", "--viewer", "--viewer-licenses", "--pad-setup", "--hub-zip"):
            with self.assertRaises(SystemExit, msg=flag) as cm:
                bs.main(self.argv(self.t / "gone") + [flag, str(self.designer / "ergo-designer.exe")])
            self.assertIn("없앴습니다", str(cm.exception.code), flag)
            self.assertIn(flag, str(cm.exception.code))
        self.assertFalse((self.t / "gone").exists())

    def test_unknown_flag_exits_2(self):
        with self.assertRaises(SystemExit) as cm, contextlib.redirect_stderr(io.StringIO()):
            bs.main(self.argv(self.t / "gone2") + ["--nope", "x"])
        self.assertEqual(cm.exception.code, 2)

    def test_existing_out_is_refused(self):
        out = self.t / "exists"
        out.mkdir()
        with self.assertRaises(SystemExit) as cm:
            bs.main(self.argv(out))
        self.assertIn("이미 있습니다", str(cm.exception.code))

    def test_designer_folder_must_have_exe_loader_and_runtime(self):
        self.a(self.t / "d1", text="--designer 폴더가 없습니다", designer=self.t / "없는폴더")
        self.a(self.t / "d2", text="sympy-runtime/python.exe", designer=make_designer(self.t / "d-norun", runtime=False))
        self.a(self.t / "d3", text="WebView2Loader.dll", designer=make_designer(self.t / "d-nodll", loader=False))
        text = make_designer(self.t / "d-text")
        (text / "ergo-designer.exe").write_text("exe 아님")
        self.a(self.t / "d4", text="윈도 실행 파일", designer=text)

    def test_model_folder_must_hold_the_three_files(self):
        self.a(self.t / "m1", text="--model 폴더가 없습니다", model=self.t / "없는모델")
        half = make_model(self.t / "m-half")
        (half / "tokenizer.json").write_bytes(b"")
        self.a(self.t / "m2", text="tokenizer.json", model=half)
        self.a(self.t / "m3", text="model.safetensors", model=make_model(self.t / "m-gone", skip="model.safetensors"))

    def test_out_overlapping_the_designer_folder_is_refused(self):
        self.a(self.designer / "out", text="겹칩니다")


class Static(unittest.TestCase):
    """설치 스크립트 글 검사 — 도구 없이 돈다."""

    NSI = (HERE / "ergo.nsi").read_text(encoding="utf-8-sig")

    def test_nsis_string_escapes(self):
        self.assertEqual(bs.q('a$b"c'), '"a$$b$\\"c"')

    def test_no_recursive_removal_except_the_updater_leftovers(self):
        # 설치·제거는 files.lst 에 적힌 파일만 지우고 빈 폴더만 정리한다. 폴더째 지우기(RMDir /r)는 단 한 곳 — ErgoDesigner 자기 업데이트가 남긴
        # 이전 판 폴더(designer.bak_<시각> 꼴, 안에 ergo-designer.exe 가 있는 것)를 지우는 DeleteUpdated 안에서만 쓴다(R0714).
        code = "\n".join(ln for ln in self.NSI.splitlines() if not ln.lstrip().startswith(";"))   # 주석 줄은 뺀다
        hits = [m.start() for m in re.finditer(r"(?i)rmdir\s+/r", code)]
        self.assertEqual(len(hits), 1)
        body = code[code.index("Function ${UN}DeleteUpdated"):code.index("FunctionEnd", hits[0])]
        self.assertIn("RMDir /r", body)
        for guard in ('"designer.bak_"', '"designer.failed_"', '"designer.rollback_"', "StrLen $R4 $R3", 'ergo-designer.exe"', '$INSTDIR\\$R1'):
            self.assertIn(guard, body)
        self.assertIn("Call DeleteUpdated", code)
        self.assertIn("Call un.DeleteUpdated", code)

    def test_suite_code_carries_no_gpl_wording(self):
        # 묶음 쪽 코드·설치 스크립트에 GPL 글을 박아 두지 않는다(R0652 — 뷰어가 MIT 로 바뀜). 고지는 designer 폴더의 파일을 그대로 싣는다.
        for path in (HERE / "build_suite.py", HERE / "ergo.nsi"):
            text = path.read_text(encoding="utf-8-sig")
            self.assertNotRegex(text, r"(?i)GPL|General Public|소스 묶음|원본\(소스\)", path.name)
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "designer").mkdir()
            (Path(d) / "designer" / "LICENSE").write_text("x")
            text = bs.notice_text("v", Path(d))
        self.assertNotRegex(text, r"(?i)GPL|General Public|소스")
        self.assertIn("designer\\LICENSE", text)

    def test_notice_starts_with_the_copyright_line_and_names_ergodesigner_only(self):
        # R0670(사용자 2026-11-24): 고지 맨 위에 표시 글 한 줄, 다음 줄에 대상. 설치 파일 속성·제거 항목 게시자도 같은 이름. 2026-12-01 부터 대상은 ErgoDesigner 하나(노트·패드·허브는 그 탭, 뷰어 탭은 R0726 으로 뺌).
        with tempfile.TemporaryDirectory() as d:
            lines = bs.notice_text("v", Path(d)).split("\n")
        self.assertEqual(lines[0], "© 2026 Moon. 무상 사용 허락, 보증 없음.")
        self.assertIn("ErgoDesigner", lines[1])
        self.assertNotRegex(lines[1], "ErgoLauncher|ErgoNote 와")
        self.assertIn(f'!define PUBLISHER "{bs.HOLDER}"', self.NSI)
        self.assertIn('"LegalCopyright" "© 2026 ${PUBLISHER}"', self.NSI)
        self.assertIn('"Publisher" "${PUBLISHER}"', self.NSI)

    def test_installer_shows_the_ergodesigner_name_but_keeps_folder_and_keys(self):
        # R0714(사용자 2026-11-30): 설치 화면·제거 목록 표시 이름은 ErgoDesigner. 설치 폴더·제거 등록 키·연결 이름·옛 키는 그대로라 덮어 설치가 이어진다.
        self.assertIn('!define APP_NAME "ErgoDesigner"', self.NSI)
        self.assertIn('Name "${APP_NAME}"', self.NSI)
        self.assertIn('"DisplayName" "${APP_NAME}"', self.NSI)
        self.assertIn('"ProductName" "${APP_NAME}"', self.NSI)
        self.assertIn('InstallDir "$LOCALAPPDATA\\Programs\\Ergo"', self.NSI)
        self.assertIn('!define UNINST_KEY "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Ergo"', self.NSI)
        self.assertIn('!define PAD_CLASS "OdysseySuite.PadDocument"', self.NSI)
        self.assertIn('!define LST_HEADER "odyssey-suite-files 1"', self.NSI)
        self.assertEqual(bs.SETUP_PREFIX, "ErgoDesigner-setup-")
        self.assertIn("ErgoDesigner 설치 파일", self.NSI)
        for shown in ('MUI_FINISHPAGE_RUN_TEXT "ErgoDesigner 실행"', 'Section "ErgoDesigner" SecMain'):
            self.assertIn(shown, self.NSI)
        self.assertNotRegex(self.NSI, r'(?m)^(Name|BrandingText|!define MUI_FINISHPAGE_RUN_TEXT).*"Ergo[ "]')

    def test_shortcuts_are_ergodesigner_only_and_the_old_launcher_ones_are_cleared(self):
        n = self.NSI
        self.assertEqual(re.findall(r'CreateShortcut "([^"]+)" "([^"]+)"', n), [
            ("$SMPROGRAMS\\ErgoDesigner.lnk", "$INSTDIR\\designer\\ergo-designer.exe"), ("$DESKTOP\\ErgoDesigner.lnk", "$INSTDIR\\designer\\ergo-designer.exe")])
        self.assertIn("\"DisplayIcon\" '\"$INSTDIR\\designer\\ergo-designer.exe\"'", n)
        self.assertIn('!define MUI_FINISHPAGE_RUN "$INSTDIR\\designer\\ergo-designer.exe"', n)
        # 설치 때(바탕 화면 칸과 상관없이) 지난 판의 런처 바로 가기 셋과 빈 'Ergo 단독판' 폴더를 치운다 — 폴더는 비재귀 RMDir 라 비어 있을 때만.
        main = n[n.index('Section "ErgoDesigner" SecMain'):n.index('Section "바탕 화면 바로 가기"')]
        for lnk in ('$SMPROGRAMS\\ErgoLauncher.lnk', '$DESKTOP\\ErgoLauncher.lnk', '$SMPROGRAMS\\${SM_FOLDER}\\ErgoLauncher.lnk'):
            self.assertIn(f'Delete "{lnk}"', main)
        self.assertIn('RMDir "$SMPROGRAMS\\${SM_FOLDER}"', main)
        un = n.split("Section Uninstall", 1)[1]
        for lnk in ('$SMPROGRAMS\\ErgoDesigner.lnk', '$DESKTOP\\ErgoDesigner.lnk'):
            self.assertIn(f'Delete "{lnk}"', un)

    def test_odpad_association_opens_ergodesigner_with_open(self):
        # 연결 이름(OdysseySuite.PadDocument)은 옛 묶음 이어받기라 그대로, 명령·아이콘만 ErgoDesigner. 연결은 .odpad(옛 계산서 — 열면 앱이 안내한다)와 .odboard(판, 패드 5단계)뿐이다(뷰어 .dwg·.dxf 는 R0726 으로 뺌).
        n = self.NSI
        self.assertIn('shell\\open\\command" "" \'"$INSTDIR\\designer\\ergo-designer.exe" --open "%1"\'', n)
        self.assertIn('DefaultIcon" "" \'"$INSTDIR\\designer\\ergo-designer.exe",0\'', n)
        self.assertEqual(set(re.findall(r'(?m)^\s*Write\w+ HKCU "Software\\Classes\\(\.\w+)"', n)), {".odpad", ".odboard"})
        # .dwg·.dxf: 뷰어 탭이 빠졌다(R0726) — 직전 판이 연결 프로그램 목록에 올린 값만 치운다(설치 섹션과 제거 섹션 둘 다 — 앱 안 업데이트로만 올린 PC 방어). 다시 쓰는 줄은 없다
        pat = r'(?m)^\s*(\w+) HKCU "Software\\Classes\\\.(?:dwg|dxf)([^"]*)" ?(\S*)'
        main, uninst = n.split("Section Uninstall", 1)
        for name, part in (("설치", main), ("제거", uninst)):
            dwg = re.findall(pat, part)
            self.assertFalse([w for w in dwg if w[0].startswith("Write")], name)
            self.assertEqual(sum(1 for w in dwg if w[0] == "DeleteRegValue" and w[2] == '"${DWG_CLASS}"'), 2, name)
            self.assertEqual(part.count('DeleteRegKey HKCU "Software\\Classes\\${DWG_CLASS}"'), 1, name)
        self.assertNotRegex(n, r'(?m)^\s*Write\w+ HKCU "Software\\Classes\\\$\{DWG_CLASS\}')
        self.assertNotIn("ergo-pad.exe\" \"%1\"", n)

    def test_nothing_in_the_installer_installs_or_launches_the_standalone_apps(self):
        code = "\n".join(ln for ln in self.NSI.splitlines() if not ln.lstrip().startswith(";"))
        for gone in ("$INSTDIR\\pad", "$INSTDIR\\note", "$INSTDIR\\viewer", "$INSTDIR\\hub", "$INSTDIR\\ergo-launcher.exe"):
            self.assertNotIn(gone, code)

    def test_notice_names_ergodesigner_and_its_notice_files(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "designer").mkdir()
            (Path(d) / "designer" / "THIRD_PARTY_NOTICES.txt").write_text("x")
            (Path(d) / "designer" / "ergo-designer.exe").write_bytes(b"MZ")
            text = bs.notice_text("20261130-1200", Path(d))
        self.assertNotRegex(text, r"ErgoLauncher \(ergo-launcher|ErgoPad \(pad|ErgoHub \(hub")
        self.assertIn("ErgoDesigner 설치 파일 (20261130-1200)", text)
        self.assertIn("ErgoDesigner (designer\\)", text)
        self.assertIn("designer\\THIRD_PARTY_NOTICES.txt", text)
        self.assertIn("프로그램 추가/제거의 'ErgoDesigner' 한 항목", text)

    def test_runtime_files_counts_the_one_designer_runtime(self):
        items = [{"path": "designer/sympy-runtime/a.py", "bytes": 10, "sha256": "1"}, {"path": "designer/sympy-runtime/b.py", "bytes": 20, "sha256": "2"},
                 {"path": "designer/ergo-designer.exe", "bytes": 1, "sha256": "p"}]
        self.assertEqual(bs.runtime_files(items), {"files": 2, "bytes": 30})

    def test_inventory_refuses_wildcard_and_separator_names(self):
        for bad in ("a*b.txt", "a?b.txt", "a<b.txt", 'a"b.txt', "a|b.txt", "a\\b.txt"):
            with tempfile.TemporaryDirectory() as d:
                (Path(d) / bad).write_text("x")
                with self.assertRaises(SystemExit, msg=bad) as cm:
                    bs.inventory(Path(d))
            self.assertIn("쓸 수 없는 글자", str(cm.exception.code))

    def test_installer_never_names_the_user_data_folders(self):
        # 허브(설치판) 자료는 %APPDATA%\DrawBOM·%LOCALAPPDATA%\DrawBOM, 런처 설정은 %APPDATA%\ErgoLauncher — 설치·제거 스크립트가 사용자 자료 자리를 아예 입에 올리지 않는다.
        self.assertNotIn("DrawBOM", self.NSI)
        self.assertNotIn("$APPDATA", self.NSI)
        self.assertNotIn("$LOCALAPPDATA\\Ergo", self.NSI.replace("$LOCALAPPDATA\\Programs\\Ergo", ""))
        self.assertNotRegex(self.NSI.replace("\\Programs\\Ergo", ""), r"(?i)ErgoLauncher\\|OdysseyLauncher|app\.odyssey|ErgoHub\\")

    def test_generated_nsh_has_no_removal_and_uses_instdir_variable(self):
        items = [{"path": "NOTICE.txt", "bytes": 1, "sha256": "x"}, {"path": "designer/a.exe", "bytes": 1, "sha256": "x"},
                 {"path": "designer/ergo-designer.exe", "bytes": 1, "sha256": "x"}, {"path": "designer/sub/y.dll", "bytes": 1, "sha256": "x"}]
        with tempfile.TemporaryDirectory() as d:
            nsh = Path(d) / "x.nsh"
            bs.write_suite_nsh(nsh, Path(d) / "stage", items)
            text = nsh.read_text(encoding="utf-8-sig")
        self.assertNotRegex(text, r"(?i)rmdir|\bdelete\b")
        self.assertNotIn("$$INSTDIR", text)  # $INSTDIR 은 NSIS 변수 — 이스케이프하면 글자 그대로 "$INSTDIR" 폴더에 깔린다
        self.assertIn('SetOutPath "$INSTDIR\\designer\\sub"', text)
        self.assertIn('StrCpy $R9 "$INSTDIR\\designer\\ergo-designer.exe"', text)

    def test_lst_text_is_utf16_with_header_and_every_path_but_itself(self):
        items = [{"path": "NOTICE.txt"}, {"path": "designer/한글/a.py"}, {"path": "manifest.json"}, {"path": "files.lst"}]
        raw = bs.lst_bytes(items)
        text = raw.decode("utf-16-le")
        self.assertEqual(text.splitlines(), ["odyssey-suite-files 1", "NOTICE.txt", "designer\\한글\\a.py", "manifest.json"])
        self.assertFalse(raw.startswith(b"\xff\xfe"))  # BOM 없음 — NSIS FileReadUTF16LE 로 바로 읽는다

    def test_inventory_refuses_names_that_differ_only_by_case(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "LICENSE").write_text("a")
            (Path(d) / "license").write_text("b")
            with self.assertRaises(SystemExit) as cm:
                bs.inventory(Path(d))
        self.assertIn("대소문자", str(cm.exception.code))


def nsis_sevenzip():
    """NSIS 를 여는 7-Zip 경로(없으면 None) — 작은 NSIS 파일을 makensis 로 만들어 열어 본다."""
    if not shutil.which("makensis"):
        return None
    with tempfile.TemporaryDirectory() as d:
        nsi = Path(d) / "p.nsi"
        nsi.write_text('OutFile "p.exe"\nSection\n  SetOutPath $INSTDIR\nSectionEnd\n', encoding="utf-8")
        if subprocess.run(["makensis", "-V1", str(nsi)], capture_output=True, text=True, cwd=d).returncode != 0:
            return None
        try:
            return bs.find_sevenzip(None, Path(d) / "p.exe")
        except SystemExit:
            return None


class Builds(Base):
    def setUp(self):
        if not shutil.which("makensis"):
            self.skipTest("makensis 가 없다(source ~/.local/opt/win-cross/env.sh)")
        if not nsis_sevenzip():
            self.skipTest("NSIS 를 여는 7-Zip 이 없다")

    def test_builds_and_the_listing_matches(self):
        out = self.t / "built"
        self.assertEqual(bs.main(self.argv(out)), 0)
        setups = list(out.glob("ErgoDesigner-setup-*.exe"))
        self.assertEqual(len(setups), 1)
        self.assertRegex(setups[0].name, r"^ErgoDesigner-setup-\d{8}-\d{4}\.exe$")
        self.assertEqual(sorted(p.name for p in out.iterdir() if not p.name.startswith("ErgoDesigner-setup")), ["SHA256SUMS", "build.json", "files.txt", "manifest.json"])
        files = [line.split("  ", 2) for line in (out / "files.txt").read_text(encoding="utf-8").splitlines()]
        paths = sorted(f[2] for f in files)
        self.assertEqual(paths, sorted([
            "NOTICE.txt", "manifest.json", "files.lst",
            "designer/ergo-designer.exe", "designer/WebView2Loader.dll", "designer/LICENSE", "designer/THIRD_PARTY_NOTICES.txt",
            "designer/sympy-runtime/python.exe", "designer/sympy-runtime/py/sympy_sidecar.py", "designer/sympy-runtime/LICENSE.txt"]))
        sz = bs.find_sevenzip(None, setups[0])
        listed = bs.sevenzip_paths(sz, setups[0])
        self.assertEqual({p for p in listed if not p.startswith("$PLUGINSDIR")}, set(paths))
        manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual({a["id"]: a["files"] for a in manifest["apps"]}, {"designer": 7})
        record = json.loads((out / "build.json").read_text(encoding="utf-8"))
        self.assertEqual(sorted(record["inputs"]), ["designer_exe"])
        self.assertEqual(record["designer_notices"], ["LICENSE", "THIRD_PARTY_NOTICES.txt"])
        self.assertEqual(record["inputs"]["designer_exe"]["sha256"], sha(pe("D")))
        self.assertEqual(record["installer"]["name"], setups[0].name)
        self.assertEqual(record["sympy_runtime"]["files"], 3)  # 파이썬 런타임은 한 벌
        sums = (out / "SHA256SUMS").read_text(encoding="utf-8").split()
        self.assertEqual((sums[0], sums[1]), (bs.sha256_file(setups[0]), setups[0].name))
        # 설치 폴더에 깔리는 files.lst: UTF-16LE, 머리말 + 자기 자신을 뺀 모든 경로(uninstall.exe 도 뺀다)
        sevenzip_out = self.t / "x-lst"
        subprocess.run([sz, "x", "-y", "-bso0", "-bsp0", f"-o{sevenzip_out}", str(setups[0])], check=True)
        lst = (sevenzip_out / "files.lst").read_bytes().decode("utf-16-le").splitlines()
        self.assertEqual(lst[0], "odyssey-suite-files 1")
        self.assertEqual(sorted(l.replace("\\", "/") for l in lst[1:]), sorted(p for p in paths if p != "files.lst"))
        notice = (sevenzip_out / "NOTICE.txt").read_text(encoding="utf-8-sig")
        self.assertNotRegex(notice, r"pad\\|hub\\|viewer\\|note\\")

    def test_model_is_installed_beside_designer_not_inside_it(self):
        # R0740: 뜻으로 찾기 모델은 designer\\ 밖(옆) models\\blink-v1\\ — designer\\ 는 자기 업데이트가 통째로 바꾼다. 세 파일만 싣는다.
        out = self.t / "built-model"
        self.assertEqual(bs.main(self.argv(out, model=make_model(self.t / "model-ok"))), 0)
        files = [line.split("  ", 2) for line in (out / "files.txt").read_text(encoding="utf-8").splitlines()]
        paths = sorted(f[2] for f in files)
        self.assertEqual([p for p in paths if p.startswith("models/")], [f"models/blink-v1/{n}" for n in sorted(bs.MODEL_FILES)])
        self.assertFalse([p for p in paths if p.startswith("designer/models")])
        manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual({a["id"] for a in manifest["apps"]}, {"designer"})   # 앱이 아니라 자료 — apps 에 넣지 않는다
        self.assertEqual([(m["id"], m["dir"], m["files"]) for m in manifest["models"]], [("blink-v1", "models/blink-v1", 3)])
        record = json.loads((out / "build.json").read_text(encoding="utf-8"))
        self.assertEqual((record["model"]["files"], record["model"]["dir"]), (3, "models/blink-v1"))
        setup = next(out.glob("ErgoDesigner-setup-*.exe"))
        sz = bs.find_sevenzip(None, setup)
        listed = bs.sevenzip_paths(sz, setup)
        self.assertEqual({p for p in listed if not p.startswith("$PLUGINSDIR")}, set(paths))
        x = self.t / "x-model"
        subprocess.run([sz, "x", "-y", "-bso0", "-bsp0", f"-o{x}", str(setup)], check=True)
        lst = (x / "files.lst").read_bytes().decode("utf-16-le").splitlines()
        self.assertIn("models\\blink-v1\\model.safetensors", lst)
        self.assertIn("뜻으로 찾기 모델", (x / "NOTICE.txt").read_text(encoding="utf-8-sig"))

    def test_model_asset_zip_is_made_deterministically_and_matches_the_ergodesigner_script(self):
        # R0740 결함 찾기 3: 업데이트만 받은 설치가 채울 따로 자산 — 설치 파일과 같이 나오고, ErgoDesigner scripts/embed_model.py 와 같은 바이트다
        import importlib.util, zipfile
        out = self.t / "built-asset"
        model = make_model(self.t / "model-asset")
        bs.main(self.argv(out, model=model))
        asset = out / "ergo-model-blink-v1.zip"
        self.assertTrue(asset.is_file())
        with zipfile.ZipFile(asset) as z:
            self.assertEqual(z.namelist(), list(bs.MODEL_FILES), "세 파일만, 최상위에")
            self.assertEqual(z.read("tokenizer.json"), (model / "tokenizer.json").read_bytes())
        record = json.loads((out / "build.json").read_text(encoding="utf-8"))
        self.assertEqual((record["model_asset"]["name"], record["model_asset"]["bytes"], record["model_asset"]["sha256"]), ("ergo-model-blink-v1.zip", asset.stat().st_size, bs.sha256_file(asset)))
        script = HERE.parent / "scripts" / "embed_model.py"
        if script.is_file():
            spec = importlib.util.spec_from_file_location("embed_model_for_test", script)
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
            other = self.t / "asset-other.zip"
            mod.make_asset(model, other)
            self.assertEqual(other.read_bytes(), asset.read_bytes(), "두 만드는 곳이 같은 바이트여야 manifest 의 해시와 맞는다")
        self.assertFalse(any(i.endswith(".zip") for i in (out / "files.txt").read_text(encoding="utf-8").split()), "설치 파일 안에는 자산 zip 이 없다")

    def test_without_model_nothing_changes(self):
        out = self.t / "built-nomodel"
        bs.main(self.argv(out))
        manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        self.assertNotIn("models", manifest)
        self.assertIsNone(json.loads((out / "build.json").read_text(encoding="utf-8"))["model"])
        self.assertNotIn("models/", (out / "files.txt").read_text(encoding="utf-8"))
        self.assertFalse((out / "ergo-model-blink-v1.zip").exists())

    def test_designer_without_notice_files_builds_with_a_warning(self):
        out = self.t / "built-nonotice"
        d = make_designer(self.t / "d-nonotice", notices=False)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            self.assertEqual(bs.main(self.argv(out, designer=d)), 0)
        self.assertIn("고지 파일", err.getvalue())
        record = json.loads((out / "build.json").read_text(encoding="utf-8"))
        self.assertEqual(record["designer_notices"], [])

    def test_failure_after_makensis_leaves_no_out_and_no_work_folder(self):
        out = self.t / "failed"
        real = bs.verify

        def boom(*a, **k):
            raise SystemExit("오류: 일부러 실패")

        bs.verify = boom
        try:
            with self.assertRaises(SystemExit):
                bs.main(self.argv(out))
        finally:
            bs.verify = real
        self.assertFalse(out.exists())
        self.assertEqual([p.name for p in self.t.iterdir() if p.name.startswith(".suite-work-")], [])

    def test_failed_build_does_not_create_missing_parent_folders(self):
        out = self.t / "새" / "깊은" / "out"
        real = bs.verify

        def boom(*a, **k):
            raise SystemExit("오류: 일부러 실패")

        bs.verify = boom
        try:
            with self.assertRaises(SystemExit):
                bs.main(self.argv(out))
        finally:
            bs.verify = real
        self.assertFalse((self.t / "새").exists(), "실패한 빌드가 윗 폴더를 만들어 두었다")


def wine_command():
    w = shutil.which("wine") or str(WINE)
    return w if Path(w).is_file() else None


@unittest.skipUnless(wine_command(), "Wine 이 없다")
class WineInstall(Base):
    """가짜 묶음(가짜 exe)으로 설치 파일을 만들어 Wine 에서 조용히(/S) 설치·다시 설치·제거한다. 새 Wine prefix 를 임시 폴더에 쓴다."""

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        cls.prefix = cls.t / "wineprefix"
        cls.env = wine_env(cls.prefix, drop=("DISPLAY", "WAYLAND_DISPLAY"))
        cls.builds: dict[str, Path] = {}

    def build(self, name, extra=(), model=False):
        """가짜 ErgoDesigner 폴더(+ extra: 그 안에만 있는 파일 경로들)로 설치 파일을 만든다."""
        if not shutil.which("makensis"):
            self.skipTest("makensis 가 없다")
        if not nsis_sevenzip():
            self.skipTest("NSIS 를 여는 7-Zip 이 없다")
        out = self.t / f"wb-{name}"
        over = dict(model=make_model(self.t / f"model-{name}")) if model else {}
        bs.main(self.argv(out, designer=make_designer(self.t / f"des-{name}", extra=extra), **over))
        return next(out.glob("ErgoDesigner-setup-*.exe"))

    def run_wine(self, *args, timeout=240):
        r = subprocess.run(["wine", *map(str, args)], env=self.env, capture_output=True, text=True, timeout=timeout)
        subprocess.run(["wineserver", "-w"], env=self.env, timeout=120)
        return r.returncode

    def folder(self, name):
        """Wine 안 `C:\\odytest\\<name>` 와 그 리눅스 경로."""
        return f"C:\\odytest\\{name}", self.prefix / "drive_c" / "odytest" / name

    def test_uninstall_removes_the_run_value_only_when_it_points_at_this_install(self):
        v = self.build("run")
        win, lin = self.folder("run")
        key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
        self.addCleanup(self.reg, "delete", key, "/v", "ErgoDesigner", "/f")
        for value, kept in (('"C:\\other\\ergo-designer.exe" --tray', True), (f'"{win}\\designer\\ergo-designer.exe" --tray', False)):
            self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
            self.reg("add", key, "/v", "ErgoDesigner", "/d", value, "/f")
            self.assertEqual(self.reg_value(key, "ErgoDesigner"), value)
            self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
            self.assertEqual(self.reg_value(key, "ErgoDesigner"), value if kept else None)

    def test_install_reinstall_foreign_folder_and_uninstall(self):
        v1 = self.build("v1", extra=("helper.exe",))
        v2 = self.build("v2")
        win, lin = self.folder("ok")
        # 1) 깨끗한 설치 — 설치 폴더에는 designer\ 와 표식뿐(단독판·런처는 없다)
        self.assertEqual(self.run_wine(v1, "/S", f"/D={win}"), 0)
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())
        self.assertTrue((lin / "designer" / "helper.exe").is_file())
        self.assertTrue((lin / "files.lst").is_file() and (lin / "uninstall.exe").is_file())
        self.assertEqual(sorted(p.name for p in lin.iterdir()), ["NOTICE.txt", "designer", "files.lst", "manifest.json", "uninstall.exe"])
        # 2) 사용자가 둔 파일(목록 밖)·자료 폴더 만들기
        (lin / "designer" / "내파일.txt").write_text("keep")
        (lin / "mine").mkdir()
        (lin / "mine" / "x.txt").write_text("keep")
        data = self.prefix / "drive_c" / "users"
        appdata = next(data.glob("*/AppData/Roaming"))
        local = next(data.glob("*/AppData/Local"))
        for d in (appdata / "DrawBOM", local / "DrawBOM"):
            d.mkdir(parents=True, exist_ok=True)
            (d / "자료.json").write_text("keep")
        # 3) 새 판(helper.exe 없음)으로 다시 설치 — 지난 목록의 파일만 정리되고 사용자 파일은 남는다
        self.assertEqual(self.run_wine(v2, "/S", f"/D={win}"), 0)
        self.assertFalse((lin / "designer" / "helper.exe").exists(), "지난 판에만 있던 파일이 남았다")
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())
        self.assertEqual((lin / "designer" / "내파일.txt").read_text(), "keep")
        # 4) 제거 — 같은 규칙
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertFalse((lin / "designer" / "ergo-designer.exe").exists())
        self.assertFalse((lin / "files.lst").exists() or (lin / "manifest.json").exists())
        self.assertEqual((lin / "designer" / "내파일.txt").read_text(), "keep")
        self.assertEqual((lin / "mine" / "x.txt").read_text(), "keep")
        for d in (appdata / "DrawBOM", local / "DrawBOM"):
            self.assertEqual((d / "자료.json").read_text(), "keep", f"{d} 가 건드려졌다")
        self.assertFalse((lin / "designer" / "sympy-runtime").exists(), "빈 폴더가 정리되지 않았다")

    # ---- 지난 판(ErgoDesigner + 단독판·런처 함께 설치) 위에 덮어 설치 — 2026-12-01 "개별앱은 사용 안 할게" ----
    PREVIOUS_FILES = ["ergo-launcher.exe", "note\\ergo-note.exe", "pad\\ergo-pad.exe", "pad\\sympy-runtime\\python.exe", "pad\\engine\\sub\\a.py", "pad\\THIRD_PARTY_NOTICES.txt",
                      "viewer\\ergo-viewer.exe", "viewer\\LICENSE", "hub\\ergo-hub.exe", "hub\\update.json",
                      "designer\\ergo-designer.exe", "designer\\only-in-previous.txt", "NOTICE.txt", "manifest.json"]
    #: (폴더, 이름) — 사용자 자료·설정. 시험 전후 같아야 한다(실제 앱 자료가 아니라 흉내 파일).
    USER_DATA = [("Roaming", "DrawBOM/자료.json"), ("Local", "DrawBOM/자료.json"), ("Roaming", "ErgoLauncher/apps.json"), ("Local", "ErgoLauncher/bot/x.txt"),
                 ("Roaming", "OdysseyLauncher/apps.json"), ("Roaming", "app.odyssey.pad/pad.json"), ("Roaming", "app.odyssey.notes/n.json"), ("Roaming", "Ergo/app-colors.txt"),
                 ("Roaming", "ErgoHub/hub.json")]

    def snapshot(self, root: Path) -> dict:
        return {str(p.relative_to(root)): sha(p.read_bytes()) for p in sorted(root.rglob("*")) if p.is_file()}

    def previous_install(self, win, lin):
        """지난 판이 깐 것 — 파일 + files.lst + uninstall.exe + 제거 등록 + .odpad 연결(패드 exe) + 바로 가기 다섯 + 사용자 파일(목록 밖)·자료. 돌려주는 값: (사라질 바로 가기들, 남을 바로 가기들, 사용자 자료 파일들)."""
        for rel in self.PREVIOUS_FILES:
            f = lin / rel.replace("\\", "/")
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(b"MZ previous " + rel.encode())
        (lin / "uninstall.exe").write_bytes(b"MZ previous uninstaller")
        (lin / "files.lst").write_bytes(("\r\n".join(["odyssey-suite-files 1"] + self.PREVIOUS_FILES) + "\r\n").encode("utf-16-le"))
        (lin / "pad" / "mine.txt").write_text("keep")
        (lin / "hub" / "내파일.txt").write_text("keep")
        programs, desktop = self.shell_dir("Programs"), self.shell_dir("Desktop")
        gone = [programs / "ErgoLauncher.lnk", programs / "Ergo 단독판" / "ErgoLauncher.lnk", desktop / "ErgoLauncher.lnk"]
        for lnk in gone + [programs / "ErgoDesigner.lnk"]:
            lnk.parent.mkdir(parents=True, exist_ok=True)
            lnk.write_bytes(b"previous shortcut")
        data = []
        for base, rel in self.USER_DATA:
            f = self.shell_dir("AppData" if base == "Roaming" else "Local AppData") / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_text(f"자료 {rel}")
            data.append(f)
        key = self.NEW_SUITE_KEY
        self.reg("add", key, "/v", "DisplayName", "/d", "ErgoDesigner", "/f")
        self.reg("add", key, "/v", "UninstallString", "/d", f'"{win}\\uninstall.exe"', "/f")
        self.reg("add", self.PAD_KEY, "/ve", "/d", "OdysseySuite.PadDocument", "/f")
        self.reg("add", self.ODPAD_CMD_KEY, "/ve", "/d", f'"{win}\\pad\\ergo-pad.exe" "%1"', "/f")
        for k in (key, self.PAD_KEY, "HKCU\\Software\\Classes\\OdysseySuite.PadDocument"):
            self.addCleanup(self.reg, "delete", k, "/f")
        return gone, [programs / "ErgoDesigner.lnk"], data

    def test_overwrite_install_removes_the_standalone_apps_launcher_and_old_shortcuts_but_keeps_user_data(self):
        v = self.build("v-over")
        win, lin = self.folder("over")
        programs, desktop = self.shell_dir("Programs"), self.shell_dir("Desktop")
        gone, kept, data = self.previous_install(win, lin)
        user_before = {f: f.read_bytes() for f in data}
        before = self.snapshot(lin)
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        # 예전 단독판·런처 파일은 지난 files.lst 로 지워졌다 — 설치 폴더에는 designer\ 와 표식, 그리고 목록 밖 사용자 파일만 남는다.
        after = self.snapshot(lin)
        self.assertEqual(sorted(after), sorted(["NOTICE.txt", "manifest.json", "files.lst", "uninstall.exe", "pad/mine.txt", "hub/내파일.txt",
                                                "designer/ergo-designer.exe", "designer/WebView2Loader.dll", "designer/LICENSE", "designer/THIRD_PARTY_NOTICES.txt",
                                                "designer/sympy-runtime/python.exe", "designer/sympy-runtime/py/sympy_sidecar.py", "designer/sympy-runtime/LICENSE.txt"]))
        for rel in self.PREVIOUS_FILES:
            if not rel.startswith("designer") and rel not in ("NOTICE.txt", "manifest.json"):
                self.assertFalse((lin / rel.replace("\\", "/")).exists(), f"예전 단독판·런처의 {rel} 이 남았다")
        self.assertFalse((lin / "designer" / "only-in-previous.txt").exists())
        for d in ("note", "viewer", "pad/engine", "pad/sympy-runtime"):
            self.assertFalse((lin / d).exists(), f"빈 폴더 {d} 가 남았다")
        self.assertEqual((lin / "pad" / "mine.txt").read_text(), "keep")
        self.assertEqual((lin / "hub" / "내파일.txt").read_text(), "keep")
        self.assertNotEqual(before["designer/ergo-designer.exe"], after["designer/ergo-designer.exe"])
        # 바로 가기: 런처 것 셋과 빈 'Ergo 단독판' 폴더는 없어지고 ErgoDesigner 바로 가기만 남는다(바탕 화면은 칸 기본값으로 새로 생김).
        for lnk in gone:
            self.assertFalse(lnk.exists(), f"옛 바로 가기가 남았다: {lnk}")
        self.assertFalse((programs / "Ergo 단독판").exists())
        self.assertNotEqual((programs / "ErgoDesigner.lnk").read_bytes(), b"previous shortcut")
        self.assertTrue((desktop / "ErgoDesigner.lnk").is_file())
        # 제거 등록은 같은 키가 이어지고, .odpad 연결은 같은 이름에 명령만 ErgoDesigner --open 으로 바뀐다.
        self.assertEqual(self.reg_value(self.NEW_SUITE_KEY, "DisplayName"), "ErgoDesigner")
        self.assertEqual(self.reg_value(self.NEW_SUITE_KEY, "InstallLocation"), win)
        self.assertEqual(self.reg_value(self.PAD_KEY), "OdysseySuite.PadDocument")
        self.assertEqual(self.reg_value(self.ODPAD_CMD_KEY), f'"{win}\\designer\\ergo-designer.exe" --open "%1"')
        self.assertEqual(self.reg_value("HKCU\\Software\\Classes\\OdysseySuite.PadDocument\\DefaultIcon"), f'"{win}\\designer\\ergo-designer.exe",0')
        # 사용자 자료·설정은 그대로(바이트까지)
        for f, b in user_before.items():
            self.assertEqual(f.read_bytes(), b, f"사용자 자료가 건드려졌다: {f}")
        # 한 번 더 덮어 설치해도 같다. 제거하면 프로그램 파일·바로 가기·연결이 모두 사라지고 사용자 파일·자료는 남는다.
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual(sorted(self.snapshot(lin)), ["hub/내파일.txt", "pad/mine.txt", "uninstall.exe"], "제거 뒤 남은 프로그램 파일이 있다")  # _?= 로 돌린 제거 프로그램은 자기 자신을 못 지운다
        self.assertEqual(sorted(p.name for p in lin.iterdir()), ["hub", "pad", "uninstall.exe"])
        for gone_path in (programs / "ErgoDesigner.lnk", desktop / "ErgoDesigner.lnk"):
            self.assertFalse(gone_path.exists(), f"제거 뒤에 남았다: {gone_path}")
        self.assertIsNone(self.reg_value(self.NEW_SUITE_KEY, "DisplayName"))
        self.assertIsNone(self.reg_value(self.PAD_KEY), "제거했는데 .odpad 연결이 남았다")
        self.assertIsNone(self.reg_value(self.ODPAD_CMD_KEY))
        for f, b in user_before.items():
            self.assertEqual(f.read_bytes(), b, f"제거가 사용자 자료를 건드렸다: {f}")

    def test_overwrite_install_keeps_a_standalone_shortcut_folder_that_holds_a_user_shortcut(self):
        v = self.build("v-over2")
        win, lin = self.folder("over2")
        programs = self.shell_dir("Programs")
        gone, _, _ = self.previous_install(win, lin)
        mine = programs / "Ergo 단독판" / "내 바로 가기.lnk"
        mine.write_bytes(b"user shortcut")
        self.addCleanup(lambda: (mine.unlink(missing_ok=True), mine.parent.rmdir()))  # 같은 Wine prefix 를 쓰는 다른 시험에 남기지 않는다
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertFalse(any(lnk.exists() for lnk in gone))
        self.assertEqual(mine.read_bytes(), b"user shortcut", "사용자가 넣은 바로 가기가 든 폴더를 지웠다")

    def test_a_running_previous_launcher_stops_the_overwrite_install_before_anything_changes(self):
        # 켜져 있는 옛 런처·단독 앱은 강제로 닫지 않는다 — 지우기 전에 목록의 모든 파일을 미리 보고, 잡혀 있으면 닫으라고 알린다(조용한 실행은 종료 코드 5).
        v = self.build("v-over3")
        win, lin = self.folder("over3")
        gone, kept, data = self.previous_install(win, lin)
        before, shortcuts = self.snapshot(lin), [p for p in gone + kept if p.exists()]
        self.hold("launcher", lin / "ergo-launcher.exe", f"{win}\\ergo-launcher.exe")
        self.assertEqual(self.run_wine_now(v, "/S", f"/D={win}"), 5)
        self.assertEqual(self.snapshot(lin), before, "멈추기 전에 설치 폴더에서 무언가 바뀌었다")
        self.assertTrue(all(p.exists() for p in shortcuts))
        self.assertEqual(self.reg_value(self.ODPAD_CMD_KEY), f'"{win}\\pad\\ergo-pad.exe" "%1"', "멈췄는데 연결이 바뀌었다")

    def test_model_folder_installs_beside_designer_survives_a_designer_swap_and_is_removed_on_uninstall(self):
        # R0740: 자기 업데이트가 designer\\ 를 통째로 바꿔도 models\\blink-v1\\ 는 남고, 제거는 목록의 모델 파일과 빈 폴더를 지운다. 사용자가 models\\ 에 둔 파일은 남는다.
        v = self.build("v-model", model=True)
        win, lin = self.folder("mdl")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        mdir = lin / "models" / "blink-v1"
        self.assertEqual(sorted(p.name for p in mdir.iterdir()), sorted(bs.MODEL_FILES))
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())
        (lin / "designer").rename(lin / "designer.bak_20261130-100302")   # 자기 업데이트가 하는 일(옛 폴더를 옆으로 치우고 새 폴더를 둠)
        (lin / "designer").mkdir()
        (lin / "designer" / "ergo-designer.exe").write_bytes(b"MZ new")
        self.assertTrue((mdir / "model.safetensors").is_file())
        (lin / "models" / "mine.txt").write_text("keep")
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertFalse(mdir.exists(), "모델 폴더가 남았다")
        self.assertEqual((lin / "models" / "mine.txt").read_text(), "keep")

    def test_a_model_folder_the_app_placed_after_an_update_is_removed_on_uninstall_but_users_files_stay(self):
        # R0740 결함 2회차 7: 업데이트만 받은 설치는 files.lst 에 모델이 없다 — 자기 업데이트가 놓은 models\\blink-v1 도 제거 때 지운다(사용자 자료가 아니다). 사용자가 둔 파일은 남는다.
        v = self.build("v-model-app")
        win, lin = self.folder("mdl-app")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertFalse((lin / "models").exists())
        mdir = lin / "models" / "blink-v1"
        mdir.mkdir(parents=True)
        for n in bs.MODEL_FILES:
            (mdir / n).write_bytes(b"x")
        (lin / "models" / ".blink-v1.part").mkdir()
        (lin / "models" / ".blink-v1.part" / "config.json").write_bytes(b"x")   # 놓다 끊긴 임시 폴더
        (lin / "models" / "mine.txt").write_text("keep")
        (mdir / "notes.txt").write_text("keep too")   # 사용자가 모델 폴더에 둔 파일 — 폴더째 지우지 않으니 남는다
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual(sorted(p.name for p in mdir.iterdir()), ["notes.txt"])
        self.assertFalse((lin / "models" / ".blink-v1.part").exists())
        self.assertEqual((lin / "models" / "mine.txt").read_text(), "keep")

    def test_updater_leftovers_are_removed_on_reinstall_and_uninstall_but_look_alikes_stay(self):
        # R0714: ErgoDesigner 자기 업데이트가 designer\\ 를 통째로 바꾸면 새 폴더에 update.json(목록에 없음)이 생기고 이전 판이 designer.bak_<시각> 으로 설치 폴더 옆에 남는다.
        v = self.build("v-upd")
        win, lin = self.folder("upd")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)

        def leave_updater_traces():
            (lin / "designer" / "update.json").write_text("{}")
            for name in ("designer.bak_20261130-100302", "designer.failed_20261130-100303", "designer.rollback_20261130-100304"):
                (lin / name / "sub").mkdir(parents=True, exist_ok=True)
                (lin / name / "ergo-designer.exe").write_bytes(b"MZ old")
                (lin / name / "sub" / "x.dll").write_bytes(b"x")

        look_alikes = [lin / "designer.bak_notastamp" / "ergo-designer.exe",      # 시각 꼴이 아님
                       lin / "designer.bak_20261130-100305" / "memo.txt",           # 안에 ergo-designer.exe 가 없음
                       lin / "designer.bak_20261130-1003059" / "ergo-designer.exe",  # 시각이 16글자
                       lin / "designer.old" / "ergo-designer.exe", lin / "mine" / "designer.bak_20261130-100306" / "ergo-designer.exe"]
        for p in look_alikes:
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(b"keep")
        (lin / "designer.txt").write_text("keep")
        # 다시 설치 — 흔적만 사라지고 새로 깔린 designer\ 는 그대로
        leave_updater_traces()
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertFalse((lin / "designer" / "update.json").exists())
        self.assertEqual(sorted(p.name for p in lin.glob("designer.*") if p.is_dir()), ["designer.bak_20261130-100305", "designer.bak_20261130-1003059", "designer.bak_notastamp", "designer.old"])
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file() and (lin / "designer" / "sympy-runtime" / "python.exe").is_file())
        # 제거 — 같은 규칙, 비슷한 이름은 그대로
        leave_updater_traces()
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertFalse((lin / "designer").exists(), "designer\\ 가 남았다")
        self.assertEqual(sorted(p.name for p in lin.glob("designer.*") if p.is_dir()), ["designer.bak_20261130-100305", "designer.bak_20261130-1003059", "designer.bak_notastamp", "designer.old"])
        self.assertTrue(all(p.read_bytes() for p in look_alikes) and (lin / "designer.txt").read_text() == "keep")

    def test_folder_with_a_file_the_install_would_overwrite_is_refused_and_left_alone(self):
        v = self.build("v3")
        win, lin = self.folder("foreign")
        (lin / "designer").mkdir(parents=True)
        (lin / "designer" / "LICENSE").write_text("mine")  # 새 판이 깔 경로 — 덮어쓰게 되므로 거절
        (lin / "designer" / "내자료.txt").write_text("mine")
        (lin / "uninstall.exe").write_bytes(b"other program")
        rc = self.run_wine(v, "/S", f"/D={win}")
        self.assertEqual(rc, 4)
        self.assertEqual((lin / "designer" / "LICENSE").read_text(), "mine")
        self.assertEqual((lin / "designer" / "내자료.txt").read_text(), "mine")
        self.assertEqual((lin / "uninstall.exe").read_bytes(), b"other program")
        self.assertFalse((lin / "designer" / "ergo-designer.exe").exists())
        self.assertFalse((lin / "files.lst").exists())

    def test_folder_with_only_unrelated_files_is_accepted_and_they_survive(self):
        v = self.build("v3b")
        win, lin = self.folder("unrelated")
        (lin / "viewer").mkdir(parents=True)
        (lin / "viewer" / "내자료.txt").write_text("mine")
        (lin / "메모.txt").write_text("mine")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())
        self.assertEqual((lin / "viewer" / "내자료.txt").read_text(), "mine")
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual((lin / "viewer" / "내자료.txt").read_text(), "mine")
        self.assertEqual((lin / "메모.txt").read_text(), "mine")

    def test_reinstall_in_the_same_place_after_uninstall_leaves_a_user_file(self):
        v = self.build("v12")
        win, lin = self.folder("again")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        (lin / "designer" / "내파일.txt").write_text("keep")
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertTrue((lin / "uninstall.exe").is_file() and (lin / "designer" / "내파일.txt").is_file())  # 제거 뒤 남은 것
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0, "제거 뒤 같은 자리 다시 설치가 거절됐다")
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file() and (lin / "files.lst").is_file())
        self.assertEqual((lin / "designer" / "내파일.txt").read_text(), "keep")

    def test_reinstall_over_a_leftover_uninstaller_only(self):
        v = self.build("v13")
        win, lin = self.folder("leftover")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual(sorted(p.name for p in lin.iterdir()), ["uninstall.exe"])
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())

    def test_empty_existing_folder_is_accepted(self):
        v = self.build("v4")
        win, lin = self.folder("empty")
        lin.mkdir(parents=True)
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())

    def test_uninstall_refuses_a_folder_without_our_list(self):
        v = self.build("v5")
        win, lin = self.folder("copyuninst")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        other = self.prefix / "drive_c" / "odytest" / "other"
        other.mkdir(parents=True)
        (other / "내자료.txt").write_text("mine")
        shutil.copyfile(lin / "uninstall.exe", other / "uninstall.exe")
        self.run_wine(other / "uninstall.exe", "/S", "_?=C:\\odytest\\other")
        self.assertEqual((other / "내자료.txt").read_text(), "mine")
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file(), "다른 폴더의 제거 프로그램이 이 설치를 건드렸다")

    # ---- 옛 개별 설치본 지우기(검토 2)·파일 연결(VM 발견 1)·지우기 실패(검토 3) ----
    def fake_uninstaller(self, path: Path, code: int):
        """`$EXEDIR\\ran.txt` 를 쓰고 종료 코드 `code` 로 끝나는 작은 윈도 프로그램(옛 제거 프로그램 흉내)."""
        nsi = self.t / f"fake-{path.stem}-{code}.nsi"
        nsi.write_text(f'OutFile "{path}"\nSilentInstall silent\nRequestExecutionLevel user\n'
                       f'Section\n  FileOpen $0 "$EXEDIR\\ran.txt" w\n  FileWrite $0 "ran"\n  FileClose $0\n  SetErrorLevel {code}\nSectionEnd\n', encoding="utf-8")
        r = subprocess.run(["makensis", "-V1", str(nsi)], capture_output=True, text=True)
        if r.returncode != 0:
            self.skipTest(f"가짜 제거 프로그램을 만들지 못했다: {r.stderr[-200:]}")

    def reg(self, *args):
        r = subprocess.run(["wine", "reg", *map(str, args)], env=self.env, capture_output=True, text=True, timeout=120)
        subprocess.run(["wineserver", "-w"], env=self.env, timeout=120)
        return r.returncode, r.stdout

    def reg_value(self, key, name=""):
        rc, out = self.reg("query", key, *(["/v", name] if name else ["/ve"]))
        if rc != 0:
            return None
        for line in out.splitlines():
            parts = line.strip().split(None, 2)
            if len(parts) == 3 and parts[1] == "REG_SZ":
                return parts[2]
        return None

    OLD_KEY = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\오디세이패드"

    def add_old_pad(self, loc: Path, loc_win: str, uninst_win: str):
        (loc).mkdir(parents=True, exist_ok=True)
        (loc / "odyssey-pad.exe").write_bytes(b"MZ old pad")
        self.reg("add", self.OLD_KEY, "/v", "InstallLocation", "/d", loc_win, "/f")
        self.reg("add", self.OLD_KEY, "/v", "UninstallString", "/d", f'"{uninst_win}"', "/f")
        self.addCleanup(self.reg, "delete", self.OLD_KEY, "/f")

    def test_old_install_whose_uninstaller_fails_is_kept(self):
        v = self.build("v6")
        win, lin = self.folder("oldfail")
        old = self.prefix / "drive_c" / "odytest" / "oldpad1"
        old.mkdir(parents=True, exist_ok=True)
        self.fake_uninstaller(old / "uninstall.exe", 1)
        self.add_old_pad(old, "C:\\odytest\\oldpad1", "C:\\odytest\\oldpad1\\uninstall.exe")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)  # 옛 설치본 실패는 알리고 설치는 계속한다
        self.assertTrue((old / "ran.txt").is_file(), "옛 제거 프로그램이 돌지 않았다")
        self.assertTrue((old / "uninstall.exe").is_file(), "실패한 제거 프로그램을 지웠다")
        self.assertTrue((old / "odyssey-pad.exe").is_file())
        self.assertIsNotNone(self.reg_value(self.OLD_KEY, "UninstallString"))

    def test_old_install_with_inconsistent_registry_is_not_run(self):
        v = self.build("v7")
        win, lin = self.folder("oldbad")
        loc = self.prefix / "drive_c" / "odytest" / "oldpad2"
        other = self.prefix / "drive_c" / "odytest" / "elsewhere"
        other.mkdir(parents=True, exist_ok=True)
        self.fake_uninstaller(other / "uninstall.exe", 0)
        (other / "내자료.txt").write_text("mine")
        self.add_old_pad(loc, "C:\\odytest\\oldpad2", "C:\\odytest\\elsewhere\\uninstall.exe")  # InstallLocation 과 다른 폴더
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertFalse((other / "ran.txt").exists(), "등록이 어긋난 제거 프로그램을 돌렸다")
        self.assertTrue((other / "uninstall.exe").is_file())
        self.assertEqual((other / "내자료.txt").read_text(), "mine")

    def test_old_install_is_removed_when_its_uninstaller_succeeds(self):
        v = self.build("v8")
        win, lin = self.folder("oldok")
        old = self.prefix / "drive_c" / "odytest" / "oldpad3"
        old.mkdir(parents=True, exist_ok=True)
        self.fake_uninstaller(old / "uninstall.exe", 0)
        self.add_old_pad(old, "C:\\odytest\\oldpad3", "C:\\odytest\\oldpad3\\uninstall.exe")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertTrue((old / "ran.txt").is_file())
        self.assertFalse((old / "uninstall.exe").exists())

    def test_ergo_named_standalone_install_is_removed_like_the_old_one(self):
        # 새 이름(ErgoPad)으로 따로 깐 낱개 설치본도 같은 규칙으로 지운다(등록 이름 ErgoPad · 실행 파일 ergo-pad.exe).
        v = self.build("v8b")
        win, lin = self.folder("ergook")
        old = self.prefix / "drive_c" / "odytest" / "ergopad1"
        old.mkdir(parents=True, exist_ok=True)
        key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\ErgoPad"
        (old / "ergo-pad.exe").write_bytes(b"MZ ergo pad")
        self.fake_uninstaller(old / "uninstall.exe", 0)
        self.reg("add", key, "/v", "InstallLocation", "/d", "C:\\odytest\\ergopad1", "/f")
        self.reg("add", key, "/v", "UninstallString", "/d", '"C:\\odytest\\ergopad1\\uninstall.exe"', "/f")
        self.addCleanup(self.reg, "delete", key, "/f")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertTrue((old / "ran.txt").is_file(), "ErgoPad 낱개 설치본의 제거 프로그램이 돌지 않았다")
        self.assertFalse((old / "uninstall.exe").exists())

    # ---- 옛 '오디세이' 묶음 넘겨받기(R0656) ----
    OLD_SUITE_KEY = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\오디세이"
    NEW_SUITE_KEY = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Ergo"
    ODPAD_CMD_KEY = "HKCU\\Software\\Classes\\OdysseySuite.PadDocument\\shell\\open\\command"
    OLD_SUITE_FILES = ["odyssey-launcher.exe", "note\\odyssey-note.exe", "pad\\odyssey-pad.exe", "pad\\engine\\sub\\a.py",
                       "viewer\\odyssey-viewer.exe", "viewer\\LICENSE", "hub\\DrawBOM.exe", "hub\\update.json", "NOTICE.txt", "manifest.json"]

    def shell_dir(self, name):
        _, out = self.reg("query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders")
        v = next((rest.strip() for line in out.splitlines() for n, sep, rest in [line.strip().partition("    REG_SZ    ")] if sep and n == name), None)  # 이름에 빈칸이 든 값("Local AppData")도 읽는다
        self.assertTrue(v and v[1:3] == ":\\", f"Wine 의 {name} 폴더를 읽지 못했다: {v!r}")
        return self.prefix / "drive_c" / v[3:].replace("\\", "/")

    def old_suite(self, lin: Path, install_location_win=None):
        """옛 '오디세이' 묶음(main 의 odyssey.nsi 가 깐 꼴: 파일 + files.lst + manifest.json + uninstall.exe + 제거 등록 + 바로 가기 둘 + .odpad 연결)과
        사용자 파일(목록 밖)·자료 파일을 흉내 낸다. 돌려주는 값: 옛 바로 가기 둘의 경로, 사용자 목록 파일."""
        for rel in self.OLD_SUITE_FILES:
            f = lin / rel.replace("\\", "/")
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(b"MZ old " + rel.encode())
        (lin / "uninstall.exe").write_bytes(b"MZ old uninstaller")
        lst = ["odyssey-suite-files 1"] + self.OLD_SUITE_FILES
        (lin / "files.lst").write_bytes(("\r\n".join(lst) + "\r\n").encode("utf-16-le"))
        (lin / "pad" / "mine.txt").write_text("keep")
        (lin / "메모.txt").write_text("keep")
        lnks = [self.shell_dir("Programs") / "오디세이런처.lnk", self.shell_dir("Desktop") / "오디세이런처.lnk"]
        for lnk in lnks:
            lnk.parent.mkdir(parents=True, exist_ok=True)
            lnk.write_bytes(b"old shortcut")
        user_data = self.shell_dir("AppData") / "ErgoLauncher" / "apps.json"
        user_data.parent.mkdir(parents=True, exist_ok=True)
        user_data.write_text('{"apps":[]}')
        legacy_data = self.shell_dir("AppData") / "OdysseyLauncher" / "apps.json"  # 옛 이름 폴더(런처가 처음 켤 때 옮긴다 — 설치·제거는 건드리지 않는다, R0683)
        legacy_data.parent.mkdir(parents=True, exist_ok=True)
        legacy_data.write_text('{"apps":["legacy"]}')
        key = self.OLD_SUITE_KEY
        self.reg("add", key, "/v", "DisplayName", "/d", "오디세이", "/f")
        if install_location_win:  # 없으면 옛 기본 자리를 본다
            self.reg("add", key, "/v", "InstallLocation", "/d", install_location_win, "/f")
        self.reg("add", key, "/v", "UninstallString", "/d", f'"{install_location_win or "C:\\x"}\\uninstall.exe"', "/f")
        self.addCleanup(self.reg, "delete", key, "/f")
        self.reg("add", self.PAD_KEY, "/ve", "/d", "OdysseySuite.PadDocument", "/f")
        self.reg("add", self.ODPAD_CMD_KEY, "/ve", "/d", '"C:\\old\\pad\\odyssey-pad.exe" "%1"', "/f")
        self.addCleanup(self.reg, "delete", self.PAD_KEY, "/f")
        self.addCleanup(self.reg, "delete", "HKCU\\Software\\Classes\\OdysseySuite.PadDocument", "/f")
        return lnks, user_data

    def check_old_suite_gone(self, lin: Path):
        for rel in self.OLD_SUITE_FILES + ["files.lst", "uninstall.exe"]:
            self.assertFalse((lin / rel.replace("\\", "/")).exists(), f"옛 묶음의 {rel} 이 남았다")
        for d in ("note", "viewer", "hub", "pad/engine"):
            self.assertFalse((lin / d).exists(), f"옛 묶음의 빈 폴더 {d} 가 남았다")
        self.assertEqual((lin / "pad" / "mine.txt").read_text(), "keep")  # 목록 밖 사용자 파일
        self.assertEqual((lin / "메모.txt").read_text(), "keep")

    def test_new_suite_takes_over_an_old_odyssey_suite_registered_in_a_custom_folder(self):
        v = self.build("v19")
        win, lin = self.folder("ergo-new")
        old_win, old = self.folder("old-suite")
        lnks, user_data = self.old_suite(old, old_win)
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.check_old_suite_gone(old)
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file() and (lin / "files.lst").is_file())
        self.assertFalse((lin / "ergo-launcher.exe").exists() or (lin / "pad").exists(), "새 설치에 단독판·런처가 깔렸다")
        self.assertIsNone(self.reg_value(self.OLD_SUITE_KEY, "DisplayName"), "옛 제거 등록이 남았다")
        self.assertEqual(self.reg_value(self.NEW_SUITE_KEY, "DisplayName"), "ErgoDesigner")
        for lnk in lnks:
            self.assertFalse(lnk.exists(), f"옛 바로 가기가 남았다: {lnk}")
            self.assertTrue((lnk.parent / "ErgoDesigner.lnk").is_file(), f"새 바로 가기가 없다: {lnk.parent}")
        self.assertEqual(user_data.read_text(), '{"apps":[]}', "사용자 목록(%APPDATA%\\ErgoLauncher)이 건드려졌다")
        legacy = self.shell_dir("AppData") / "OdysseyLauncher" / "apps.json"
        self.assertEqual(legacy.read_text(), '{"apps":["legacy"]}', "옛 이름 폴더(%APPDATA%\\OdysseyLauncher)가 건드려졌다")
        # 파일 연결은 같은 연결 이름을 이어받고 명령만 ErgoDesigner --open 이다(옛 제거 프로그램을 돌렸다면 연결이 걷혔을 것이다).
        self.assertEqual(self.reg_value(self.PAD_KEY), "OdysseySuite.PadDocument")
        self.assertIn("ergo-designer.exe\" --open", self.reg_value(self.ODPAD_CMD_KEY))
        # 새 묶음 제거: 새 바로 가기는 없어지고 사용자 파일은 그대로.
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertFalse(any((lnk.parent / "ErgoDesigner.lnk").exists() for lnk in lnks))
        self.assertEqual((old / "pad" / "mine.txt").read_text(), "keep")

    def test_new_suite_takes_over_an_old_odyssey_suite_in_the_default_folder(self):
        v = self.build("v20")
        win, lin = self.folder("ergo-new2")
        old = self.shell_dir("Local AppData") / "Programs" / "Odyssey"  # 옛 기본 자리 — 등록에 InstallLocation 이 없어도 찾는다
        self.assertFalse(old.exists(), "시험 전에 옛 기본 자리가 이미 있다")
        lnks, _ = self.old_suite(old)
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.check_old_suite_gone(old)
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())
        self.assertFalse(any(lnk.exists() for lnk in lnks))
        self.assertIsNone(self.reg_value(self.OLD_SUITE_KEY, "DisplayName"))

    def test_old_suite_with_a_locked_file_stops_the_install_before_anything_changes(self):
        v = self.build("v21")
        win, lin = self.folder("ergo-new3")
        old_win, old = self.folder("old-suite-locked")
        lnks, _ = self.old_suite(old, old_win)
        before = sorted(str(p.relative_to(old)) for p in old.rglob("*"))
        self.hold("oldsuite", old / "odyssey-launcher.exe", f"{old_win}\\odyssey-launcher.exe")
        self.assertEqual(self.run_wine_now(v, "/S", f"/D={win}"), 5)
        self.assertEqual(sorted(str(p.relative_to(old)) for p in old.rglob("*")), before, "멈추기 전에 옛 묶음에서 무언가 지워졌다")
        self.assertTrue(all(lnk.exists() for lnk in lnks))
        self.assertIsNotNone(self.reg_value(self.OLD_SUITE_KEY, "DisplayName"))
        self.assertFalse((lin / "designer" / "ergo-designer.exe").exists())

    def test_folder_that_is_not_our_old_suite_is_left_alone(self):
        v = self.build("v22")
        win, lin = self.folder("ergo-new4")
        other_win, other = self.folder("not-ours")
        other.mkdir(parents=True)
        (other / "odyssey-launcher.exe").write_bytes(b"someone else's")  # files.lst 가 없다 — 우리 폴더가 아니다
        self.reg("add", self.OLD_SUITE_KEY, "/v", "InstallLocation", "/d", other_win, "/f")
        self.addCleanup(self.reg, "delete", self.OLD_SUITE_KEY, "/f")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertEqual((other / "odyssey-launcher.exe").read_bytes(), b"someone else's")
        self.assertTrue((lin / "designer" / "ergo-designer.exe").is_file())

    PAD_KEY = "HKCU\\Software\\Classes\\.odpad"
    BOARD_KEY = "HKCU\\Software\\Classes\\.odboard"
    OLD_CLASS = "HKCU\\Software\\Classes\\OdysseyPadDocument"
    OUR_CLASS = "HKCU\\Software\\Classes\\OdysseySuite.PadDocument"

    def test_odpad_association_is_ours_and_restored_or_cleared(self):
        v = self.build("v9")
        win, lin = self.folder("assoc")
        # 연결이 아예 없던 컴퓨터: 설치하면 우리 연결, 다시 설치해도 자기 자신을 백업하지 않고, 제거하면 기본값이 사라진다.
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertEqual(self.reg_value(self.PAD_KEY), "OdysseySuite.PadDocument")
        self.assertEqual(self.reg_value(self.BOARD_KEY), "OdysseySuite.PadDocument", ".odboard(판)도 같은 연결이어야 한다")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertNotEqual(self.reg_value(self.PAD_KEY, "OdysseySuite.PadDocument_backup"), "OdysseySuite.PadDocument")
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertIsNone(self.reg_value(self.PAD_KEY), "제거했는데 .odpad 기본값(우리 연결)이 남았다")
        self.assertIsNone(self.reg_value(self.BOARD_KEY), "제거했는데 .odboard 기본값(우리 연결)이 남았다")
        self.assertIsNone(self.reg_value(self.OUR_CLASS))
        win, lin = self.folder("assoc2")  # _?= 로 돌린 제거 프로그램은 자기 자신을 못 지워 첫 폴더에 uninstall.exe 가 남는다 — 다른 폴더를 쓴다
        # 옛 패드 연결이 있던 컴퓨터: 우리 연결로 바꾸되 옛 연결 키는 건드리지 않고, 제거하면 옛 연결로 돌아간다.
        self.reg("add", self.PAD_KEY, "/ve", "/d", "OdysseyPadDocument", "/f")
        self.reg("add", f"{self.OLD_CLASS}\\shell\\open\\command", "/ve", "/d", '"C:\\old\\odyssey-pad.exe" "%1"', "/f")
        self.addCleanup(self.reg, "delete", self.OLD_CLASS, "/f")
        self.addCleanup(self.reg, "delete", self.PAD_KEY, "/f")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertEqual(self.reg_value(self.PAD_KEY), "OdysseySuite.PadDocument")
        self.assertIsNotNone(self.reg_value(f"{self.OLD_CLASS}\\shell\\open\\command"), "옛 패드의 연결 키를 건드렸다")
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual(self.reg_value(self.PAD_KEY), "OdysseyPadDocument")
        self.assertIsNotNone(self.reg_value(f"{self.OLD_CLASS}\\shell\\open\\command"))

    def test_reinstall_stops_when_a_listed_file_cannot_be_deleted(self):
        v1 = self.build("v10", extra=("helper.exe",))
        v2 = self.build("v11")
        win, lin = self.folder("undeletable")
        self.assertEqual(self.run_wine(v1, "/S", f"/D={win}"), 0)
        target = lin / "designer" / "helper.exe"
        target.unlink()
        target.mkdir()
        (target / "x.txt").write_text("blocks delete")  # 같은 이름의 폴더(안이 비어 있지 않음) — 지울 수 없다
        before = (lin / "designer" / "ergo-designer.exe").read_bytes()
        rc = self.run_wine(v2, "/S", f"/D={win}")
        self.assertNotEqual(rc, 0, "못 지웠는데 성공으로 끝났다")
        self.assertEqual((lin / "designer" / "ergo-designer.exe").read_bytes(), before)  # 새 파일을 깔지 않았다

    # ---- 수정 2회차(회귀) ----
    def fake_holder(self, path: Path, target_win: str):
        """`target_win` 파일을 읽기로 열어(쓰기·지우기를 막는다) 잡고 `held.txt` 를 쓴 뒤, `release.txt` 가 생길 때까지(최대 60초) 기다리는 윈도 프로그램."""
        nsi = self.t / f"holder-{path.stem}.nsi"
        nsi.write_text(f'Unicode true\nOutFile "{path}"\nSilentInstall silent\nRequestExecutionLevel user\nSection\n  FileOpen $0 "{target_win}" r\n'
                       '  FileOpen $1 "$EXEDIR\\held.txt" w\n  FileClose $1\n  StrCpy $2 0\n  loop:\n  IfFileExists "$EXEDIR\\release.txt" done\n  Sleep 200\n'
                       '  IntOp $2 $2 + 1\n  IntCmp $2 300 done loop done\n  done:\n  FileClose $0\nSectionEnd\n', encoding="utf-8-sig")
        r = subprocess.run(["makensis", "-V1", str(nsi)], capture_output=True, text=True)
        if r.returncode != 0:
            self.skipTest(f"잡는 프로그램을 만들지 못했다: {r.stderr[-200:]}")

    def hold(self, name, target_lin: Path, target_win: str):
        d = self.prefix / "drive_c" / "odytest" / f"hold-{name}"
        d.mkdir(parents=True, exist_ok=True)
        self.fake_holder(d / "holder.exe", target_win)
        proc = subprocess.Popen(["wine", str(d / "holder.exe")], env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        def release():
            (d / "release.txt").write_text("go")
            proc.wait(timeout=90)
            subprocess.run(["wineserver", "-w"], env=self.env, timeout=120)

        self.addCleanup(release)
        for _ in range(100):
            if (d / "held.txt").exists():
                return
            subprocess.run(["sleep", "0.3"])
        self.fail("파일을 잡지 못했다")

    def run_wine_now(self, *args):
        """다른 프로그램이 돌고 있어도 기다리지 않고 종료 코드만 받는다(`wineserver -w` 를 쓰지 않음)."""
        return subprocess.run(["wine", *map(str, args)], env=self.env, capture_output=True, text=True, timeout=240).returncode

    def test_locked_non_exe_file_stops_before_anything_is_deleted(self):
        v1 = self.build("v14")
        v2 = self.build("v15")
        win, lin = self.folder("lockednon")
        self.assertEqual(self.run_wine(v1, "/S", f"/D={win}"), 0)
        old = self.prefix / "drive_c" / "odytest" / "oldpad4"
        old.mkdir(parents=True, exist_ok=True)
        self.fake_uninstaller(old / "uninstall.exe", 0)
        self.add_old_pad(old, "C:\\odytest\\oldpad4", "C:\\odytest\\oldpad4\\uninstall.exe")
        before = sorted(str(p.relative_to(lin)) for p in lin.rglob("*"))
        self.hold("a", lin / "designer" / "THIRD_PARTY_NOTICES.txt", f"{win}\\designer\\THIRD_PARTY_NOTICES.txt")
        self.assertEqual(self.run_wine_now(v2, "/S", f"/D={win}"), 5)
        self.assertEqual(sorted(str(p.relative_to(lin)) for p in lin.rglob("*")), before, "멈추기 전에 무언가 지워졌다")
        self.assertFalse((old / "ran.txt").exists(), "목록 지우기가 끝나기 전에 옛 개별 설치본을 지웠다")

    def test_wildcard_or_dotdot_lines_in_the_list_do_not_delete_user_files(self):
        v = self.build("v16")
        win, lin = self.folder("wild")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        (lin / "designer" / "내파일.txt").write_text("keep")
        (lin / "designer" / "mine.txt").write_text("keep")
        with open(lin / "files.lst", "ab") as f:
            f.write("designer\\*\r\ndesigner\\mi?e.txt\r\ndesigner\\<<<.txt\r\n".encode("utf-16-le"))
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual((lin / "designer" / "내파일.txt").read_text(), "keep")
        self.assertEqual((lin / "designer" / "mine.txt").read_text(), "keep")

    def test_a_file_name_with_two_dots_is_listed_deleted_and_lock_checked(self):
        v = self.build("v17", extra=("a..b.exe",))
        win, lin = self.folder("dots")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertTrue((lin / "designer" / "a..b.exe").is_file())
        self.hold("dots", lin / "designer" / "a..b.exe", f"{win}\\designer\\a..b.exe")
        self.assertEqual(self.run_wine_now(lin / "uninstall.exe", "/S", f"_?={win}"), 5, "'..' 이 든 이름이 잠금 검사에서 빠졌다")

    def test_odpad_previous_class_without_an_open_verb_is_still_restored(self):
        v = self.build("v18")
        win, lin = self.folder("edit")
        self.reg("add", self.PAD_KEY, "/ve", "/d", "OdysseyEditOnly", "/f")
        self.reg("add", "HKCU\\Software\\Classes\\OdysseyEditOnly\\shell\\edit\\command", "/ve", "/d", '"C:\\old\\x.exe" "%1"', "/f")
        self.addCleanup(self.reg, "delete", "HKCU\\Software\\Classes\\OdysseyEditOnly", "/f")
        self.addCleanup(self.reg, "delete", self.PAD_KEY, "/f")
        self.assertEqual(self.run_wine(v, "/S", f"/D={win}"), 0)
        self.assertEqual(self.run_wine(lin / "uninstall.exe", "/S", f"_?={win}"), 0)
        self.assertEqual(self.reg_value(self.PAD_KEY), "OdysseyEditOnly", "열기 동사가 없다고 이전 연결을 지웠다")


if __name__ == "__main__":
    unittest.main()
