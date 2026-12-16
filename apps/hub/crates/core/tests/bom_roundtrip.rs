//! 파이썬 원본과의 왕복·서식 확인(BOM 비교·BOM 검사·도면 수정) — 파이썬 원본 폴더·실행 파일이 있어야 하므로 평소에는 건너뛴다(`#[ignore]`).
//!
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일(openpyxl·pyyaml 필요)):
//!   cargo test -p drawbom-core --test bom_roundtrip -- --ignored
//! 값은 모두 지어낸 것이다. 엑셀은 두 쪽(원본 openpyxl · Rust rust_xlsxwriter)이 같은 입력으로 만든 파일을 openpyxl 로 읽어 칸 값·글꼴·채움·맞춤·열 너비·틀 고정·병합을 견준다.

use std::path::{Path, PathBuf};
use std::process::Command;

use drawbom_core::settings;
use drawbom_core::tools::bom_check::{check_texts, read_erp_text, report, table, Rules as CheckRules, Txt, ERP_ALIASES};
use drawbom_core::tools::bom_compare::{compare_bom, export_xlsx, parse_bom_text, HeadCols};
use drawbom_core::tools::dwg_edit::pipeline::write_excel;
use drawbom_core::tools::dwg_edit::rules as R;
use serde_json::{json, Map, Value};

mod python_common;

struct Py {
    refdir: String,
    py: String,
    user: tempfile::TempDir,
}

impl Py {
    fn new() -> Py {
        let (refdir, py) = python_common::original();
        let user = tempfile::tempdir().unwrap();
        Py { refdir, py, user }
    }

    /// 원본 폴더에서 파이썬 코드를 돌린다(인수는 `sys.argv[1:]`) → 표준 출력
    fn run(&self, code: &str, args: &[&Path]) -> String {
        let out = Command::new(&self.py)
            .current_dir(&self.refdir)
            .env("DRAWBOM_USER_DIR", self.user.path())
            .env("PYTHONIOENCODING", "utf-8")
            .arg("-c")
            .arg(code)
            .args(args)
            .output()
            .expect("파이썬 실행");
        assert!(out.status.success(), "파이썬 실패: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, code: &str, args: &[&Path]) -> Value {
        serde_json::from_str(&self.run(code, args)).expect("파이썬이 JSON 을 내야 함")
    }

    /// openpyxl 로 엑셀 파일 하나를 읽어 칸·서식을 JSON 으로 — 두 파일을 견주는 바탕
    fn dump(&self, xlsx: &Path) -> Value {
        self.json(DUMP, &[xlsx])
    }
}

/// 엑셀 덤프 — 자산 분류 칸의 이름은 원본과 달라(여기는 '분류') 원본 이름을 바꿔 견준다. 색은 끝 6자리(앞 알파 바이트는 쓰는 쪽마다 달라 견주지 않음), 열 너비는 소수 둘째 자리까지
const DUMP: &str = r#"
import json, sys
from openpyxl import load_workbook
from openpyxl.utils import column_index_from_string, get_column_letter
from drawbom.core.bom import COMPARE_FIELDS
ASSET = dict(COMPARE_FIELDS)["asset"]
def rgb(c):
    return c.rgb[-6:] if c is not None and c.type == "rgb" and isinstance(c.rgb, str) else None
wb = load_workbook(sys.argv[1])
out = []
for ws in wb.worksheets:
    cells = []
    for row in ws.iter_rows():
        for c in row:
            if c.value is None and not c.has_style:
                continue
            cells.append([c.coordinate, c.value.replace(ASSET, "분류") if isinstance(c.value, str) else c.value, bool(c.font.b), rgb(c.font.color), rgb(c.fill.fgColor) if c.fill.fill_type else None,
                          c.alignment.horizontal, c.alignment.vertical, bool(c.alignment.wrap_text), c.number_format])
    widths = {}
    for k, v in ws.column_dimensions.items():     # 같은 너비 이웃 열은 한 묶음(min~max)으로 저장되므로 열마다 풀어 견준다
        if v.width:
            for i in range(v.min or column_index_from_string(k), (v.max or column_index_from_string(k)) + 1):
                widths[get_column_letter(i)] = round(v.width, 2)
    widths = dict(sorted(widths.items()))
    out.append({"title": ws.title, "dims": ws.dimensions, "freeze": ws.freeze_panes, "widths": widths,
                "merged": sorted(str(m) for m in ws.merged_cells.ranges), "cells": cells})
print(json.dumps(out, ensure_ascii=False))
"#;

/// 두 덤프가 같은지 — 다르면 시트·칸을 짚어 알린다
fn same_dump(what: &str, py: &Value, rs: &Value) {
    let (py, rs) = (py.as_array().unwrap(), rs.as_array().unwrap());
    assert_eq!(py.iter().map(|s| &s["title"]).collect::<Vec<_>>(), rs.iter().map(|s| &s["title"]).collect::<Vec<_>>(), "{what}: 시트 이름·순서");
    for (a, b) in py.iter().zip(rs) {
        let t = a["title"].as_str().unwrap();
        for key in ["dims", "freeze", "widths", "merged"] {
            assert_eq!(a[key], b[key], "{what}/{t}: {key}");
        }
        let (ca, cb) = (a["cells"].as_array().unwrap(), b["cells"].as_array().unwrap());
        for (x, y) in ca.iter().zip(cb) {
            assert_eq!(x, y, "{what}/{t}: 칸 [좌표, 값, 굵게, 글자색, 채움, 가로, 세로, 줄바꿈, 서식]");
        }
        assert_eq!(ca.len(), cb.len(), "{what}/{t}: 칸 수");
        assert!(ca.len() >= 4, "{what}/{t}: 견줄 칸이 너무 적음(덤프가 비었는지 확인)");
    }
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/bom_compare").join(name)).unwrap()
}

// ───────── BOM 비교 엑셀 ─────────

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn bom_compare_xlsx_matches_openpyxl_original() {
    let py = Py::new();
    let dir = tempfile::tempdir().unwrap();
    for (a_name, b_name) in [("a.txt", "b.txt"), ("b.txt", "a.txt"), ("a.txt", "warn.txt")] {
        let (ta, tb) = (fixture(a_name), fixture(b_name));
        let (fa, fb) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        std::fs::write(&fa, &ta).unwrap();
        std::fs::write(&fb, &tb).unwrap();
        let (pa, pb) = (parse_bom_text(&ta, &HeadCols::default()), parse_bom_text(&tb, &HeadCols::default()));
        let res = compare_bom(&pa, &pb);
        let mine = dir.path().join("rust.xlsx");
        export_xlsx(&pa, &pb, &res, &mine, "A.xls", "B.xlsx").unwrap();
        let theirs = dir.path().join("orig.xlsx");
        let code = r#"
import json, sys
from pathlib import Path
from drawbom.core import bom
a = bom.parse_bom_text(Path(sys.argv[1]).read_text(encoding="utf-8"))
b = bom.parse_bom_text(Path(sys.argv[2]).read_text(encoding="utf-8"))
res = bom.compare_bom(a, b)
bom.COMPARE_FIELDS = tuple((k, "분류" if k == "asset" else v) for k, v in bom.COMPARE_FIELDS)     # 열 너비가 제목 길이를 따르므로 제목을 같게
err = bom.export_xlsx(a, b, res, sys.argv[3], "A.xls", "B.xlsx")
print(json.dumps({"error": err}))
"#;
        assert_eq!(py.json(code, &[&fa, &fb, &theirs])["error"]["error"], json!(""), "원본 내보내기가 성공해야 함(오류가 없으면 빈 글)");
        same_dump(&format!("BOM 비교 {a_name} ↔ {b_name}"), &py.dump(&theirs), &py.dump(&mine));
    }
}

// ───────── BOM 검사 엑셀 ─────────

const PASTE_HEAD: &str = "가순서\t가품번\t가품명\t가소요량(위)\t가규격\t가단위\t가분류\t비고\t나단위\t가하위\t가비율\t나비율\t가시작일\t가종료일\t가자리\t가공정\t가구분\t가차수\t가소요량(아래)";

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn bom_check_report_matches_openpyxl_original() {
    let py = Py::new();
    let dir = tempfile::tempdir().unwrap();
    let line = |no: i64, pn: &str, name: &str, qty: &str, spec: &str, kind: &str| format!("{no}\t{pn}\t{name}\t{qty}\t{spec}\tEA\t{kind}\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1");
    let paste = [
        "품번\tTEST-ASM-100".to_string(),
        "품명\t시험 조립품".to_string(),
        String::new(),
        PASTE_HEAD.to_string(),
        line(1, "AAA1000-M1-01", "PLATE", "1", "100x50x8", "반제품"),
        line(2, "AAA1000-M1-02", "BRACKET", "2", "30x20x10", "반제품"),
        line(3, "BUY-EB-00001", "가나사볼트", "12", "M3x8(SCM3(NI))", "구매품"),
        line(4, "BUY-EI-00001", "가핀", "2", "파이4x8", "구매품"),
        line(5, "BUY-EL-00002", "가굴림", "8", "MR84ZZ(L-840ZZ)", "구매품"),
        line(6, "BUY-EM-00001", "가구동모터", "1", "HG-KR053", "구매품"),
    ]
    .join("\n");
    let names = dir.path().join("ERP열.json");
    std::fs::write(&names, r#"{"가순서": "seq", "가품번": "pn", "가품명": "name", "가규격": "desc", "가단위": "unit", "가분류": "asset", "가소요량(위)": "qty", "가소요량(아래)": "qty_denominator"}"#).unwrap();
    let (erp, info) = read_erp_text(&paste, &HeadCols::load_from(&names, Some(&ERP_ALIASES)).unwrap()).unwrap();
    let t = |s: &str, x: f64, y: f64| Txt::new(s, x, y, 2.5, [x - 8.0, y - 2.0, x + 8.0, y + 2.0]);
    let texts = vec![
        t("PLATE\n(AAA1000-M1-01)", 10.0, 10.0),
        t("BRACKET/3EA\n(AAA1000-M1-02", 20.0, 20.0),
        t("가볼트/12EA (M3x8)", 40.0, 40.0),
        t("가볼트/4EA(M3x8)", 50.0, 50.0),
        t("MR84ZZ/8EA", 80.0, 80.0),
        t("가모터\n(HG-KR053)", 90.0, 90.0),
        t("ZZZ-NOPE/1EA", 100.0, 100.0),
    ];
    let rules = CheckRules {
        layer: "검사영역".into(),
        kinds: [("가볼트", "가나사볼트"), ("가핀", "가핀"), ("가모터", "가구동모터")].iter().map(|(k, v)| (k.to_string(), vec![v.to_string()])).collect(),
        ..CheckRules::default()
    };
    let res = check_texts("시험.dwg", (texts, 1, vec!["경고: 옮기지 않은 개체: MULTILEADER".to_string()]), &erp, &info, &rules);
    assert!(!table(&res).is_empty());
    let mine = dir.path().join("rust.xlsx");
    report::write(&res, &mine, "붙여넣은 BOM").unwrap();
    // 같은 결과를 원본 클래스로 되살려 원본 report.write 로 쓴다
    let data = dir.path().join("result.json");
    std::fs::write(&data, serde_json::to_string(&res).unwrap()).unwrap();
    let theirs = dir.path().join("orig.xlsx");
    let code = r#"
import json, sys
from pathlib import Path
from drawbom.bomcheck import core as C, report
d = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
erp = [C.ErpRow(**r) for r in d["erp"]]
calls = [C.Callout(text=c["text"], qty=c["qty"], head=c["head"], parens=c["parens"], x=c["x"], y=c["y"], hits=[tuple(h) for h in c["hits"]], warn=c["warn"]) for c in d["callouts"]]
r = d["rules"]
rules = {"검사영역_레이어": r["검사영역_레이어"], "종류": {k: v for k, v in r["종류"]}, "비교_안_하는_분류": r["비교_안_하는_분류"], "비교_안_하는_단위": r["비교_안_하는_단위"]}
res = C.Result(d["dwg"], erp, d["info"], calls, d["areas"], d["status"], d["warnings"], rules)
report.write(res, Path(sys.argv[2]), "붙여넣은 BOM")
print(json.dumps([[t["no"], t["pn"], t["verdict"], t["note"], t["bad"]] for t in C.table(res)], ensure_ascii=False))
"#;
    let orig_table = py.json(code, &[&data, &theirs]);
    let rust_table: Vec<Value> = table(&res).iter().map(|r| json!([r.no, r.pn, r.verdict, r.note, r.bad])).collect();
    assert_eq!(orig_table, Value::Array(rust_table), "화면과 엑셀이 쓰는 판정표가 원본과 같아야 함");
    same_dump("BOM 검사", &py.dump(&theirs), &py.dump(&mine));
}

// ───────── 도면 수정 ─────────

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, openpyxl)이 있을 때만"]
fn dwg_edit_result_xlsx_matches_openpyxl_original() {
    let py = Py::new();
    let dir = tempfile::tempdir().unwrap();
    let columns = ["원래 형식", "이름 바꿈", "합침", "색", "선 종류"];
    let rec = |n: &str, res: &str, why: &str, secs: f64| json!({"도면": n, "결과": res, "이유": why, "원래 형식": "R2018", "이름 바꿈": 2, "합침": "", "색": 3, "선 종류": "DASHED", "걸린 시간": secs});
    let mut recs = Map::new();
    let order = ["A동/a.dwg", "A동/b.dwg", "B동/c.dwg", "B동/d.dwg"];
    recs.insert(order[0].into(), rec(order[0], "수정됨", "", 1.5));
    recs.insert(order[1].into(), rec(order[1], "통과", "이미 R2000", 0.25));
    recs.insert(order[2].into(), rec(order[2], "오류", "같은 이름의 다른 파일이 있습니다", 3.0));
    recs.insert(order[3].into(), rec(order[3], "사람 확인 필요", "서식이 든 글자 — 사람이 확인\n두 번째 줄", 2.0));
    let counts = [("통과".to_string(), 1usize), ("수정됨".to_string(), 1), ("사람 확인 필요".to_string(), 1), ("오류".to_string(), 1)];
    let info = [("작업".to_string(), "레이어 정리".to_string()), ("도면 폴더".to_string(), "시험폴더".to_string())];
    let order_v: Vec<String> = order.iter().map(|s| s.to_string()).collect();
    let mine = dir.path().join("rust.xlsx");
    write_excel(&mine, &columns, &recs, &order_v, &counts, 2, &info).unwrap();
    let data = dir.path().join("in.json");
    std::fs::write(&data, json!({"columns": columns, "records": recs, "order": order, "counts": counts.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "remaining": 2, "info": info.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()}).to_string()).unwrap();
    let theirs = dir.path().join("orig.xlsx");
    let code = r#"
import json, sys
from pathlib import Path
from types import SimpleNamespace
from drawbom.dwgedit import pipeline
d = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
kind = SimpleNamespace(columns=d["columns"])
pipeline.write_excel(Path(sys.argv[2]), kind, d["records"], d["order"], dict(d["counts"]), d["remaining"], [tuple(x) for x in d["info"]])
print("{}")
"#;
    py.json(code, &[&data, &theirs]);
    same_dump("도면 수정 결과", &py.dump(&theirs), &py.dump(&mine));

    // 셀에 못 넣는 제어 문자는 빼고 32767 자(엑셀 한도)로 자른다 — 원본 openpyxl 은 이런 글자에서 예외를 내므로 견줄 원본이 없고, 읽어서 본다
    let mut weird = Map::new();
    weird.insert("a".into(), json!({"도면": "a\u{1}b\u{1f}.dwg", "결과": "오류", "이유": "가".repeat(40000), "걸린 시간": 1}));
    let odd = dir.path().join("odd.xlsx");
    write_excel(&odd, &columns[..2], &weird, &["a".to_string()], &[("오류".to_string(), 1)], 0, &[]).unwrap();
    let d = py.dump(&odd);
    let row2: Vec<&Value> = d[0]["cells"].as_array().unwrap().iter().filter(|c| c[0].as_str().unwrap().ends_with('2')).collect();
    assert_eq!(row2[0][1], "ab.dwg", "제어 문자는 뺀다");
    assert_eq!(row2[2][1].as_str().unwrap().chars().count(), 32767, "셀 한도에서 자른다");
}

fn rules_data() -> Value {
    json!({
        "레이어": [
            {"이름": "OLD-A", "새_이름": "NEW-A", "색": 3, "선_종류": "Continuous"},
            {"이름": "한글 레이어", "새_이름": "yes", "색": null, "선_종류": null},
            {"이름": "x", "새_이름": null, "색": 255, "선_종류": "DASHED"},
        ],
        "글자": [
            {"찾기": "가", "바꾸기": "나", "일치": "완전"},
            {"찾기": " 앞 공백", "바꾸기": "x", "일치": "부분"},
            {"찾기": "Q'uote", "바꾸기": "R\"x", "일치": "부분"},
            {"찾기": "탭\t있음", "바꾸기": "줄 바꿈", "일치": "완전"},
        ],
    })
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON, pyyaml)이 있을 때만"]
fn dwg_edit_rules_yaml_both_ways_and_fingerprint() {
    let py = Py::new();
    let dir = tempfile::tempdir().unwrap();
    let data = rules_data();
    // 1) Rust 가 저장 → 원본이 읽어도 같은 규칙, 원본이 저장한 파일과 글자까지 같음
    let (mine, theirs) = (dir.path().join("rust.yaml"), dir.path().join("orig.yaml"));
    R::save_rules(&data, Some(&mine)).unwrap();
    let input = dir.path().join("in.json");
    std::fs::write(&input, data.to_string()).unwrap();
    let code = r#"
import json, sys
from pathlib import Path
from drawbom.dwgedit import rules
data = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
rules.save_rules(data, Path(sys.argv[3]))                       # 원본이 쓴 파일
got = rules.load_rules(Path(sys.argv[2]))                       # 원본이 Rust 가 쓴 파일을 읽음
print(json.dumps({"loaded": got, "fp_layer": rules.fingerprint(got["레이어"]), "fp_text": rules.fingerprint(got["글자"])}, ensure_ascii=False))
"#;
    let out = py.json(code, &[&input, &mine, &theirs]);
    // 글자가 늘 같지는 않다 — Rust 는 PyYAML 보다 따옴표를 더 쓴다(`Q'uote` → `'Q''uote'`). 읽으면 같은 값이어야 한다(아래 견줌)
    // 2) Rust 가 원본이 쓴 파일을 읽음 → 원본이 읽은 것과 같은 규칙
    let rs = R::load_rules(Some(&theirs)).unwrap();
    let rs_json = serde_json::to_value(&rs).unwrap();
    assert_eq!(rs_json, out["loaded"], "읽은 규칙이 원본과 같아야 함(값·순서·null)");
    // 3) 규칙 지문
    assert_eq!(R::fingerprint_layers(&rs.layers), out["fp_layer"].as_str().unwrap());
    assert_eq!(R::fingerprint_texts(&rs.texts), out["fp_text"].as_str().unwrap());
    // 4) 틀린 규칙은 두 쪽 모두 저장하지 않음
    let bad = json!({"레이어": [{"이름": "a", "색": 999}], "글자": []});
    assert!(R::save_rules(&bad, Some(&dir.path().join("bad.yaml"))).is_err());
    assert!(!dir.path().join("bad.yaml").exists());
}

// ───────── 설정 섹션 ─────────

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn tool_settings_sections_round_trip_with_python_original() {
    let py = Py::new();
    std::env::set_var("ERGOHUB_USER_DIR", py.user.path());   // Rust 설정 길도 같은 폴더(이 시험만 환경 변수를 바꾼다 — 다른 시험은 경로를 직접 넘김)
    // 원본이 쓴 설정 파일(다른 섹션·모르는 키 포함)
    py.run("from drawbom.core import settings\nd = settings.defaults()\nd['todo']['page'] = 'board'\nd['bom_compare']['my_extra'] = 7\nsettings.save(d)\nprint('{}')", &[]);
    let load = "import json\nfrom drawbom.core import settings\nd = settings.load()\nprint(json.dumps({k: d.get(k) for k in ('bom_compare', 'bom_check', 'dwg_edit', 'bom_check#2', 'dwg_edit#2', 'todo')}, ensure_ascii=False, sort_keys=True))";
    let before = py.json(load, &[]);
    // Rust 화면이 쓰는 세 도구 섹션(1번·2번 인스턴스) 저장
    settings::update_section("bom_compare", &json!({"last_export_dir": "X:/지어낸/out", "menu_hidden": true}), None).unwrap();
    settings::update_section("bom_check", &json!({"last_export_dir": "X:/지어낸/검사", "status_filter": "걸림만", "menu_hidden": false}), None).unwrap();
    settings::update_section("dwg_edit", &json!({"src_dir": "X:/지어낸/도면", "out_dir": "X:/지어낸/결과", "menu_hidden": true}), None).unwrap();
    settings::update_section("bom_check#2", &json!({"status_filter": "맞음"}), None).unwrap();
    settings::update_section("dwg_edit#2", &json!({"src_dir": "X:/지어낸/둘째"}), None).unwrap();
    // 원본이 읽는다 — 쓴 값은 그대로, 다른 섹션·모르는 키는 그대로
    let after = py.json(load, &[]);
    assert_eq!(after["bom_compare"]["last_export_dir"], "X:/지어낸/out");
    assert_eq!(after["bom_compare"]["menu_hidden"], true);
    assert_eq!(after["bom_compare"]["my_extra"], 7, "모르는 키는 남는다");
    assert_eq!(after["bom_check"], json!({"last_export_dir": "X:/지어낸/검사", "status_filter": "걸림만", "menu_hidden": false}));
    assert_eq!(after["dwg_edit"], json!({"src_dir": "X:/지어낸/도면", "out_dir": "X:/지어낸/결과", "menu_hidden": true}));
    assert_eq!(after["bom_check#2"], json!({"status_filter": "맞음"}));
    assert_eq!(after["dwg_edit#2"], json!({"src_dir": "X:/지어낸/둘째"}));
    assert_eq!(after["todo"], before["todo"], "다른 도구 섹션은 그대로");
    // 되읽기 — Rust 도 같은 값
    assert_eq!(settings::get_section("dwg_edit", None)["out_dir"], "X:/지어낸/결과");
}
