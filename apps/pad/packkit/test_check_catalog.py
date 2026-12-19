"""check_catalog.py 시험 — 값은 모두 지어낸 것이다(제조사 ACME, 시리즈 XG). 실행: python -m unittest test_check_catalog -v"""
import contextlib
import copy
import hashlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_catalog as cc  # noqa: E402

PDF = b"%PDF-1.7 made-up"
SHA = hashlib.sha256(PDF).hexdigest()
GOOD = {
    "spec": "catalog/1", "manufacturer": "ACME", "series": "XG",
    "source": {"file": "acme/xg.pdf", "sha256": SHA, "pages_total": 40, "language": "ko", "printed_page_format": "X-<n>",
               "pages_read": [12, 13, 14, 20]},
    "formulas": [{"id": "X-12-(1)", "name": "life", "page": 12, "printed_page": "X-12", "expr": "L = (C / P)^3 * K",
                  "result": {"symbol": "L", "unit": "km", "desc": "수명"},
                  "vars": {"C": {"unit": "N", "desc": "정격하중"}, "P": {"unit": "N", "desc": "하중"}}}],
    "tables": [{"name": "factor", "page": 13, "printed_page": "X-13", "columns": ["조건", "f"], "rows": [["보통", 1.5]]}],
    "models": [{"model": "XG 10", "page": 20, "printed_page": "X-20", "C": {"value": 1.0, "unit": "kN"},
                "dims": {"L": 30.0, "unit": "mm"}}],
    "examples": [{"id": "ex1", "page": 14, "printed_page": "X-14", "title": "예제", "formulas": ["X-12-(1)"], "computable": True,
                  "inputs": {"C": {"value": 1000, "unit": "N"}}, "outputs": {"L": {"value": 400, "unit": "km", "printed": "400"}}}],
    "unclear": [{"page": 13, "printed_page": "X-13", "what": "흐린 첨자", "why": "인쇄가 번짐"}],
}
RESULT = {
    "spec": "tool-result/1", "manufacturer": "ACME", "tool": {"name": "ACME 선정 도구", "version": "1.0"},
    "source": {"file": "result.pdf", "sha256": SHA, "pages_total": 2}, "target_tool": "acme_xg", "use": "golden",
    "inputs": {"mass": {"value": 10, "unit": "kg", "page": 1, "field": "질량"}},
    "outputs": {"life": {"value": 1234.5, "unit": "km", "page": 2, "field": "정격수명", "printed": "1234.5"}},
}


class Base(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.tmp = Path(t.name)

    def put(self, data, rel="ACME/XG.json") -> Path:
        p = self.tmp / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return p

    def notes(self, audit="오기: 0 · 누락: 0\n", sha=SHA):
        d = self.tmp / "notes/ACME/XG"
        d.mkdir(parents=True, exist_ok=True)
        (d / "SOURCE.txt").write_text(f"file: acme/xg.pdf\nsha256: {sha}\npages_total: 40\n", encoding="utf-8")
        (d / "NOTES.md").write_text("# 노트\n", encoding="utf-8")
        (d / "AUDIT.md").write_text("# 감사\n## 결과\n" + audit, encoding="utf-8")
        return self.tmp / "notes"

    def run_cli(self, *args) -> tuple[int, str]:
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            code = cc.main([str(a) for a in args])
        return code, buf.getvalue()

    def errors(self, data, **kw):
        return cc.check_file(self.put(data), **kw)[0]


class Golden(Base):
    def test_golden_good_catalog_has_no_findings(self):
        self.assertEqual(cc.check_file(self.put(GOOD), notes_root=self.notes()), ([], []))

    def test_golden_good_result_has_no_findings(self):
        self.assertEqual(cc.check_file(self.put(RESULT, "ACME/results/r1.json")), ([], []))

    def test_golden_cli_summary_and_exit(self):
        self.put(GOOD)
        self.put(RESULT, "ACME/results/r1.json")
        code, out = self.run_cli(self.tmp / "ACME")
        self.assertEqual((code, out.strip()), (0, "파일 2 · 오류 0 · 경고 0"))

    def test_golden_pdf_root_sha(self):
        (self.tmp / "pdf/acme").mkdir(parents=True)
        (self.tmp / "pdf/acme/xg.pdf").write_bytes(PDF)
        self.assertEqual(self.errors(GOOD, pdf_root=self.tmp / "pdf"), [])
        (self.tmp / "pdf/acme/xg.pdf").write_bytes(PDF + b"x")
        self.assertEqual(self.errors(GOOD, pdf_root=self.tmp / "pdf"), ["source.sha256: PDF 와 다르다"])


class Regression(Base):
    """옛 자료(spec 없음)는 고치지 않고 --legacy 로 경고만 받는다."""

    def legacy(self):
        d = copy.deepcopy(GOOD)
        del d["spec"]
        d["source"] = {"files": ["a.pdf", "b.pdf"], "notes_file": "N.md"}   # 옛 여러 갈래 source
        d["models"] = None                                                      # 옛 null 칸
        d["unclear"].append({"page": [3, 4], "what": "옛 쪽 목록", "why": "x"})
        return d

    def test_regression_legacy_flag_turns_errors_into_warnings(self):
        err, warn = cc.check_file(self.put(self.legacy()), legacy=True)
        self.assertEqual(err, [])
        self.assertEqual(warn[0], "spec 없음: 옛 자료로 보고 경고만 낸다")
        self.assertIn("source: 규격 밖 키 ['files', 'notes_file']", warn)
        self.assertIn("models: 배열이어야 한다(없으면 [])", warn)

    def test_regression_without_legacy_flag_is_error(self):
        self.put(self.legacy())
        code, out = self.run_cli(self.tmp)
        self.assertEqual(code, 1)
        self.assertIn("spec 없음: 새 자료는", out)

    def test_regression_legacy_odd_types_do_not_crash(self):
        d = self.legacy()
        d["formulas"] = [{"id": ["not", "hashable"], "page": "3"}, "글자 항목"]
        d["examples"] = [{"id": {"x": 1}, "formulas": [{"a": 1}], "inputs": [1], "page": 2}]
        err, warn = cc.check_file(self.put(d), legacy=True)
        self.assertEqual(err, [])
        self.assertTrue(any("formulas[1]: 객체가 아니다" in w for w in warn))

    def test_regression_legacy_field_checks_are_warnings(self):
        d = self.legacy()
        d["models"] = [{"model": "XG 10", "page": 20, "B": 12.5}]
        err, warn = cc.check_file(self.put(d), legacy=True)
        self.assertEqual(err, [])
        self.assertIn("models[0].B: 맨 숫자다 — {value, unit} 로 적는다", warn)

    def test_regression_audit_line_is_the_first_line_under_result(self):
        """'## 결과' 아래 첫 줄만 본다 — 다른 절의 '오기: 0 · 누락: 0' 으로 통과하지 않는다(빈 줄은 건넌다)."""
        root = self.notes()
        audit = root / "ACME/XG/AUDIT.md"
        cases = {"## 대조 범위\n오기: 0 · 누락: 0\n## 결과\n오기: 3 · 누락: 1\n": ["노트: 감사가 끝나지 않았다(오기·누락이 0 이 아니다)"],
                 "## 대조 범위\n오기: 0 · 누락: 0\n## 결과\n다 봤다\n": ["노트: AUDIT.md 의 '## 결과' 아래 첫 줄이 '오기: n · 누락: n' 이 아니다"],
                 "# 감사\n## 결과\n\n오기: 0 · 누락: 0\n": []}
        for body, want in cases.items():
            with self.subTest(body=body):
                audit.write_text(body, encoding="utf-8")
                self.assertEqual(self.errors(GOOD, notes_root=root), want)

    def test_regression_non_utf8_notes_are_error_lines(self):
        """cp949 로 쓴 감사·출처 파일에서 멈추지 않고 오류 줄을 낸다."""
        root = self.notes()
        for name in ("AUDIT.md", "SOURCE.txt"):
            (root / "ACME/XG" / name).write_bytes("## 결과\n오기: 0 · 누락: 0\n".encode("cp949"))
        self.assertEqual(self.errors(GOOD, notes_root=root),
                         ["노트: SOURCE.txt 를 UTF-8 글로 읽지 못했다(UnicodeDecodeError)",
                          "노트: AUDIT.md 를 UTF-8 글로 읽지 못했다(UnicodeDecodeError)"])


class Edge(Base):
    def test_edge_required_fields(self):
        """CATALOG_SPEC 의 필수 칸: 형번의 맨 숫자, 예제 출력 printed, result·vars 의 unit, source.file 상대 경로, pages_read 꼴."""
        cases = [
            (lambda d: d["models"][0].update(B=12.5), "models[0].B: 맨 숫자다 — {value, unit} 로 적는다"),
            (lambda d: d["examples"][0]["outputs"]["L"].pop("printed"),
             "examples[0].outputs.L: printed(인쇄 글자 그대로 — 허용 오차의 근거)가 없다"),
            (lambda d: d["formulas"][0]["result"].update(unit=""), "formulas[0]: result 에 unit(글자, 무차원은 \"-\")이 없다"),
            (lambda d: d["formulas"][0]["vars"]["C"].update(unit=5), "formulas[0]: vars 는 {기호: {unit, desc}} 다(unit 은 글자, 무차원은 \"-\")"),
        ] + [(lambda d, f=f: d["source"].update(file=f), "source.file: PDF 뿌리 기준 상대 경로(`/` 구분, `..` 없이)다")
             for f in ("C:/pdf/xg.pdf", "/pdf/xg.pdf", "acme\\xg.pdf", "../xg.pdf")
        ] + [(lambda d, p=p: d["source"].update(pages_read=p), "source: pages_read 는 1 이상 pages_total 이하의 정수(PDF 쪽) 배열이다")
             for p in ("12-14", [0], [41], [12.0])]
        for fn, want in cases:
            with self.subTest(want=want):
                d = copy.deepcopy(GOOD)
                fn(d)
                self.assertEqual(self.errors(d), [want])

    def test_edge_result_needs_tool_version_and_relative_file(self):
        d = copy.deepcopy(RESULT)
        d["tool"].pop("version")
        d["source"]["file"] = "C:/결과/r1.pdf"
        self.assertEqual(cc.check_file(self.put(d, "ACME/results/r3.json"))[0],
                         ["tool: {name, version} 객체다", "source.file: PDF 뿌리 기준 상대 경로(`/` 구분, `..` 없이)다"])

    def variant(self, fn):
        d = copy.deepcopy(GOOD)
        fn(d)
        return self.errors(d)

    def test_edge_page_bounds_and_bool(self):
        for page in (0, 41, True, 2.0):
            with self.subTest(page=page):
                errs = self.variant(lambda d: d["tables"][0].__setitem__("page", page))
                self.assertEqual(errs, ["tables[0]: 쪽은 1 이상 source.pages_total 이하의 정수다"])

    def test_edge_row_length(self):
        errs = self.variant(lambda d: d["tables"][0]["rows"].append(["짧음"]))
        self.assertEqual(errs, ["tables[0]: rows 의 각 행 길이가 columns 와 다르다"])

    def test_edge_empty_examples_need_unclear_line(self):
        self.assertEqual(self.variant(lambda d: d.update(examples=[])),
                         ["examples: 비었으면 unclear 에 '예제 없음…' 줄을 둔다"])

        def ok(d):
            d["examples"] = []
            d["unclear"].append({"page": 1, "printed_page": "X-1", "what": "예제 없음", "why": "이 범위에 계산 예제가 없다"})
        self.assertEqual(self.variant(ok), [])

    def test_edge_nan_and_missing_unit(self):
        errs = self.variant(lambda d: d["examples"][0]["inputs"].update(C={"value": float("nan"), "unit": ""}))
        self.assertEqual(errs, ["examples[0].inputs.C: value 는 유한한 숫자나 글자다",
                                "examples[0].inputs.C: unit 이 없다(무차원은 \"-\")"])
        errs = self.variant(lambda d: d["models"][0]["dims"].pop("unit"))
        self.assertEqual(errs, ["models[0].dims: 숫자 묶음에 unit 이 없다"])

    def test_edge_duplicates_and_dangling_formula(self):
        errs = self.variant(lambda d: (d["formulas"].append(copy.deepcopy(d["formulas"][0])),
                                       d["examples"][0]["formulas"].append("없는 식")))
        self.assertEqual(errs, ["formulas[1]: id 가 겹친다", "examples[0]: formulas 가 formulas[].id 에 없는 식을 가리킨다"])

    def test_edge_folder_and_stem_must_match(self):
        errs = cc.check_file(self.put(GOOD, "OTHER/YY.json"))[0]
        self.assertEqual(errs, ["manufacturer: 파일이 든 폴더 이름과 다르다", "series: 파일 이름(확장자 뺀 것)과 다르다"])

    def test_edge_audit_not_finished_and_sha_mismatch(self):
        err = self.errors(GOOD, notes_root=self.notes(audit="오기: 2 · 누락: 0\n", sha="0" * 64))
        self.assertEqual(err, ["노트: SOURCE.txt 의 sha256 이 JSON source.sha256 과 다르다",
                               "노트: 감사가 끝나지 않았다(오기·누락이 0 이 아니다)"])

    def test_edge_result_privacy_and_prefix(self):
        d = copy.deepcopy(RESULT)
        d["company"] = "아무개"
        d["outputs"]["life"]["note"] = "문의 someone@example.com"
        d["target_tool"] = "xg_life"
        err, warn = cc.check_file(self.put(d, "ACME/results/r2.json"))
        self.assertEqual(err, ["$.outputs.life.note: 이메일 주소가 있다", "$.company: 개인·회사 정보 칸은 옮기지 않는다"])
        self.assertEqual(warn, ["target_tool: 제조사 접두가 없다(옛 도구면 그대로 둔다)"])

    def test_edge_unknown_spec_and_broken_json(self):
        self.assertEqual(self.errors({"spec": "catalog/2"}), ["spec: 모르는 판이다(catalog/1 또는 tool-result/1)"])
        p = self.tmp / "ACME/bad.json"
        p.write_text("{", encoding="utf-8")
        self.assertEqual(cc.check_file(p)[0], ["파일: JSON 을 읽지 못했다(JSONDecodeError)"])


if __name__ == "__main__":
    unittest.main()
