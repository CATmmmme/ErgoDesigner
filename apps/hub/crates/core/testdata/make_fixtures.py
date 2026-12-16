# -*- coding: utf-8 -*-
"""시험 자료 만들기 — 파이썬 원본(work-drawbom aaf5608)으로 설정·엑셀 표본과 기대값을 뽑는다. 자료는 모두 지어낸 값이다.

사용:  cd <파이썬 원본 폴더> && python <이 파일> <내려놓을 폴더>
필요: openpyxl·xlrd·xlwt(.xls 표본 만들기 전용 — 저장소 의존성 아님)·python-calamine, 임시 폴더는 시스템 임시 폴더.
"""
import json, os, sys, tempfile, shutil
from pathlib import Path

OUT = Path(sys.argv[1]).resolve()
OUT.mkdir(parents=True, exist_ok=True)
tmp = Path(tempfile.mkdtemp(prefix="drawbom_fixture_"))
os.environ["DRAWBOM_USER_DIR"] = str(tmp / "user")
sys.path.insert(0, os.getcwd())
from drawbom.core import settings, excel_io  # noqa: E402

# ── 설정: 키 순서를 섞고 모르는 키를 끼운 입력 → 원본이 읽고 다시 쓴 결과 / 한 섹션을 고친 결과
raw = {
    "future_section": {"zeta": 1, "alpha": [1, 2.5, 1e-07, 12345678901234567890, -0.0],
                       "text": "한글 \"따옴표\" \\ \n\t\u0001 \u007f 😀 é", "empty_list": [], "empty_obj": {},
                       "nested": {"b": None, "a": True, "c": [[], {}, [{"k": "v"}]]}},
    "todo": {"hide_done": True, "unknown_todo_key": "keep", "page": "calendar"},
    "schema": 1,
    "bom_compare": {"last_file_a": "X:/지어낸/a.xlsx", "last_export_dir": "X:/지어낸/out", "last_file_b": "X:/지어낸/b.xlsx", "my_extra": 7},
    "ui": {"width": 1111, "font_scale": 1.2, "workspace": {"instances": {"todo#1": {"color": "#aabbcc"}}}},
    "drawing_path": {"dirs": ["X:/지어낸/d1", "X:/지어낸/d2"], "future_key": {"x": 1}, "excel": "X:/지어낸/목록.xlsx",
                     "subst": []},
    "label_tags": {"entries": [{"key": "red", "name": "긴급", "desc": "당일 처리"}]},
}
(OUT / "settings_in.json").write_text(json.dumps(raw, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
user = tmp / "user"
user.mkdir(parents=True, exist_ok=True)
shutil.copyfile(OUT / "settings_in.json", user / "settings.json")
# ① 읽고 그대로 다시 쓰기(modify 가 아무것도 안 바꿔도 저장은 한다 — 순서 정규화가 드러난다)
settings.save(settings.load())
shutil.copyfile(user / "settings.json", OUT / "settings_resaved.json")
# ② 한 섹션 고치기 — bom_compare 는 last_file_a/b 를 지운다
shutil.copyfile(OUT / "settings_in.json", user / "settings.json")
settings.update_section("bom_compare", {"last_export_dir": "X:/지어낸/새 출력", "status_filter": "변경"})
shutil.copyfile(user / "settings.json", OUT / "settings_updated_bom.json")
shutil.copyfile(OUT / "settings_in.json", user / "settings.json")
settings.update_section("drawing_path", {"dirs": ["X:/다른"], "hyperlink": False})
shutil.copyfile(user / "settings.json", OUT / "settings_updated_dp.json")
# ③ 기본값
(OUT / "settings_defaults.json").write_text(json.dumps(settings.defaults(), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

# ── 엑셀: .xlsx(openpyxl)·.xls(xlwt) 표본과 원본 read_grid 결과
import datetime, openpyxl, xlwt  # noqa: E402

def always(cells):
    return False

def has_word(cells):                       # 시트 고르기 시험용 — 머리글 대신 쓰는 조건
    return "찾는말" in [str(c).strip() for c in cells]

cases = {}
wb = openpyxl.Workbook()
ws = wb.active
ws.title = "표지"
ws.append(["표지"])
ws2 = wb.create_sheet("본문")
ws2.append(["순서", "이름", "값", "날짜", "시각", "참거짓", "비어"])
ws2.append([1, "가짜 부품", 3.0, datetime.date(2026, 11, 22), datetime.time(9, 30), True, None])
ws2.append([2, " 앞뒤 공백 ", 8284.1, datetime.datetime(2026, 11, 22, 14, 5, 59), datetime.time(13, 0, 0), False, ""])
ws2.append([3, "찾는말", 0.1 * 3 * 10, datetime.datetime(2026, 1, 1, 0, 0, 0), None, "=1+1", 1e15])
ws2.append([None, None, 123456789012345678, 1234567.891, 7318.15, "TRUE", -2.5])
ws3 = wb.create_sheet("다른")
ws3.append(["찾는말"])
wb.save(OUT / "sample_multi.xlsx")
cases["sample_multi.xlsx"] = {"always": excel_io.read_grid(OUT / "sample_multi.xlsx", always),
                              "has_word": excel_io.read_grid(OUT / "sample_multi.xlsx", has_word)}

wb = openpyxl.Workbook()
wb.active.append(["a", "b"])
wb.active.append([None, None, "셋째열만"])
wb.active.cell(row=5, column=2, value="다섯째 줄")
wb.save(OUT / "sample_sparse.xlsx")
cases["sample_sparse.xlsx"] = {"always": excel_io.read_grid(OUT / "sample_sparse.xlsx", always)}

book = xlwt.Workbook(encoding="utf-8")
sh = book.add_sheet("표지")
sh.write(0, 0, "표지")
sh2 = book.add_sheet("본문")
dfmt = xlwt.easyxf(num_format_str="YYYY-MM-DD")
tfmt = xlwt.easyxf(num_format_str="HH:MM:SS")
dtfmt = xlwt.easyxf(num_format_str="YYYY-MM-DD HH:MM:SS")
for c, v in enumerate(["순서", "이름", "값", "날짜", "시각", "참거짓", "일시"]):
    sh2.write(0, c, v)
sh2.write(1, 0, 1); sh2.write(1, 1, "가짜 부품"); sh2.write(1, 2, 3.0)
sh2.write(1, 3, datetime.date(2026, 11, 22), dfmt); sh2.write(1, 4, datetime.time(9, 30), tfmt); sh2.write(1, 5, True)
sh2.write(1, 6, datetime.datetime(2026, 11, 22, 14, 5, 59), dtfmt)
sh2.write(2, 0, 2); sh2.write(2, 1, " 앞뒤 공백 "); sh2.write(2, 2, 8284.1); sh2.write(2, 5, False)
sh2.write(3, 0, 3); sh2.write(3, 1, "찾는말"); sh2.write(3, 2, 0.1 * 3 * 10); sh2.write(3, 3, 1e15); sh2.write(3, 4, 123456789012345678)
sh2.write(4, 2, 1234567.891); sh2.write(4, 3, 7318.15); sh2.write(4, 6, xlwt.Formula("1+1"))
book.save(str(OUT / "sample_multi.xls"))
cases["sample_multi.xls"] = {"always": excel_io.read_grid(OUT / "sample_multi.xls", always),
                             "has_word": excel_io.read_grid(OUT / "sample_multi.xls", has_word)}

# 확장자 어긋남·깨진 파일 — 오류 문구 앞부분(원인 앞)
(OUT / "really_xlsx.xls").write_bytes((OUT / "sample_multi.xlsx").read_bytes())
cases["really_xlsx.xls"] = {"always": excel_io.read_grid(OUT / "really_xlsx.xls", always)}
(OUT / "really_xls.xlsx").write_bytes((OUT / "sample_multi.xls").read_bytes())
cases["really_xls.xlsx"] = {"always": excel_io.read_grid(OUT / "really_xls.xlsx", always)}

# 특수 칸(.xlsx) — 지속 시간·초만 있는 시각·시각 0·오류 칸 / ISO 날짜 칸
wb = openpyxl.Workbook()
wb.active.append([datetime.timedelta(hours=26, minutes=3, seconds=4), datetime.timedelta(minutes=5),
                  datetime.datetime(2026, 11, 22, 0, 0, 30), datetime.time(0, 0), "#DIV/0!", "=NA()", False])
wb.active.append([datetime.datetime(1900, 3, 1), 0.5, -1.5, "  공백  ", "", 12.0, 0.1 + 0.2])
wb.save(OUT / "sample_special.xlsx")
cases["sample_special.xlsx"] = {"always": excel_io.read_grid(OUT / "sample_special.xlsx", always)}
wb = openpyxl.Workbook(iso_dates=True)
wb.active.append([datetime.date(2026, 11, 22), datetime.datetime(2026, 11, 22, 14, 5, 59), datetime.datetime(2026, 11, 22), datetime.time(9, 30)])
wb.save(OUT / "sample_iso.xlsx")
cases["sample_iso.xlsx"] = {"always": excel_io.read_grid(OUT / "sample_iso.xlsx", always)}

# 숫자 표기(norm_num) — 원본이 글자 입력을 바꾼 결과(가장자리 + 무작위 값)
import random  # noqa: E402
rnd = random.Random(20261122)
nn_in = ["1", "1.0", "-0", "-0.0", "0", "0.1", "8284.1", "7318.15", "42", "EA", "", " 3 ", "1e15", "1e14", "999999999999999", "999999999999999.5",
         "1000000000000000", "123456789012345678", "1.5e300", "1e-5", "1e-4", "0.0001", "0.00001234", "inf", "-inf", "nan", "NaN", "Infinity",
         "1_0", "_1", "1_", "1__0", "0x10", "+5", ".5", "5.", "1e", "1,5", "12345678901234.5", "0.30000000000000004", "2.5", "-2.5", "100", "1e+2",
         "99999999999999.99", "0.1e1", "1e400", "-1e-400", "4.35", "0.000099999999999999999"]
for _ in range(250):
    nn_in.append(repr(rnd.uniform(-1, 1) * 10 ** rnd.randint(-8, 20)))
    nn_in.append(repr(round(rnd.uniform(0, 99999), rnd.randint(0, 6))))
nn = [[x, excel_io.norm_num(x)] for x in nn_in]
non = []
for x in ["", "A", "8", "2.5", " 7 ", "1e15", "nan", "inf", "3.0", "-4", "0x1", "1e3", "999999999999999", "1000000000000000"]:
    try:
        r = excel_io.num_or_str(x)
        non.append([x, "int" if isinstance(r, int) else "float" if isinstance(r, float) else "none" if r is None else "text", repr(r)])
    except Exception as e:                                   # nan·inf 는 원본이 예외를 던진다
        non.append([x, "raise", type(e).__name__])
tf = [[x, excel_io.try_float(x)] for x in ["3", "A", " 4.5 ", "1_0", "", "nan"[:2]]]
(OUT / "numfmt_expected.json").write_text(json.dumps({"norm_num": nn, "num_or_str": non}, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")

def head(r):
    return {"grid": r["grid"], "error_head": excel_io.error_head(r["error"]), "has_cause": excel_io.CAUSE_SEP in r["error"]}

(OUT / "excel_expected.json").write_text(json.dumps(
    {name: {k: head(v) for k, v in d.items()} for name, d in cases.items()}, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
# ── 작업 기록(changelog) — 원본이 판·프로그램별로 거른 결과와 툴팁 글
from drawbom.core import changelog  # noqa: E402
cl = {}
for app, cur in (("drawbom", "1.43.2"), ("DrawBOM_filer", "1.43.2"), ("drawbom", "0.7.0"), ("filer", "1.0.0"), ("other", "1.43.2")):
    ents = changelog.for_app(app, cur)
    cl["%s@%s" % (app, cur)] = {"entries": ents}
    if app == "drawbom":                      # 글(툴팁·전문)은 DrawBOM 쪽만 — 같은 함수라 하나면 충분하다
        cl["%s@%s" % (app, cur)]["tooltip"] = list(changelog.tooltip_text(ents))
        if cur == "0.7.0":                    # 전문은 짧은 쪽(0.7.0 까지)만
            cl["%s@%s" % (app, cur)]["full"] = changelog.full_text(ents)
(OUT / "changelog_expected.json").write_text(json.dumps(cl, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
shutil.copyfile(Path(changelog.__file__).parent.parent / "changelog.json", OUT.parent / "src" / "data" / "changelog.json")
print("done", OUT)
