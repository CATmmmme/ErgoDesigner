//! BOM 검사 시험 — 원본 `tests/test_drawbom_v1400_bomcheck.py`·`test_drawbom_bomcheck_texts.py` 의 기대값을 옮겼다. 표본은 시험 안에서 만든 가짜 자료.
//!
//! 원본은 실제 cadbridge.exe 로 가짜 DXF 를 읽는다. 여기는 cadbridge 가 없으므로 가짜 변환기(`Fake`)가 같은 `texts` JSON 을 써 준다 —
//! 변환기 쪽(DXF 글자 상자 계산)은 시험하지 못한다(옮기지 못한 시험은 `docs/tools/bom_check.md`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use tempfile::TempDir;

use super::check::{qty2_find, qty2_sub};
use super::dwg::{self, Bridge, RunError, RunOutput};
use super::*;
use crate::migrate::split::MARKER_FILE;
use crate::tools::bom_compare::{HeadCols, UNKNOWN_COLS};

const PASTE_HEAD: &str = "가순서\t가품번\t가품명\t가소요량(위)\t가규격\t가단위\t가분류\t비고\t나단위\t가하위\t가비율\t나비율\t가시작일\t가종료일\t가자리\t가공정\t가구분\t가차수\t가소요량(아래)";

/// 전환 때 넘겨받는 두 파일을 흉내 낸 것 — 이름은 모두 지어낸 것
const ERP_COLS: &str = r#"{"가순서": "seq", "가품번": "pn", "가품명": "name", "가규격": "desc", "가단위": "unit", "가분류": "asset", "가소요량(위)": "qty", "가소요량(아래)": "qty_denominator"}"#;
const BASE_RULES: &str = "검사영역_레이어: 검사영역
종류:
  가볼트: [가나사볼트]
  가핀: [가핀]
  가모터: [가구동모터]
  가스크류: [가스크류]
  AB가레일: [AB가레일]
  가링: [가링]
  나링: [나링]
  다링: [다링]
  라링: [라링]
  가구슬: [가구슬]
  가자석: [가자석]
  둥근가볼트: [둥근가나사볼트]
  납작가볼트: [납작가나사볼트]
  납작가렌치: [납작가나사볼트]
  센가볼트: [센가나사볼트]
  나볼트: [나볼트]
  다볼트: [다볼트]
  가잠금: [가막이]
  가받침: [가받침]
  나받침: [나받침]
  나핀: [나핀]
  가구름: [가구름]
비교_안_하는_분류: []
비교_안_하는_단위: []
";

fn cols() -> HeadCols {
    let dir = tmp();
    let p = dir.path().join("ERP열.json");
    std::fs::write(&p, ERP_COLS).unwrap();
    HeadCols::load_from(&p, Some(&ERP_ALIASES)).unwrap()
}

// 아래 시험은 모두 위 열 이름 파일이 있는 것으로 읽는다
fn read_erp(path: &Path) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    super::read_erp(path, &cols())
}

fn read_erp_text(text: &str) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    super::read_erp_text(text, &cols())
}

fn rows_to_erp(rows: &[Vec<String>], src: &str) -> Result<(Vec<ErpRow>, ErpInfo), BomError> {
    super::rows_to_erp(rows, src, &cols())
}

fn paste_text() -> String {
    [
        PASTE_HEAD,
        "1\tAAA1000-M1-01\tPLATE\t1\t100x50x8\tEA\t반제품\t\tEA\tTrue\t0\t0\t\t\t\t\t\t0\t1",
        "2\tAAA1000-M1-02(1)\tBRACKET\t2\t30x20x10\tEA\t반제품\t\tEA\tTrue\t0\t0\t\t\t\t\t\t0\t1",
        "3\tBBB2000-M2-07\tBALL SCREW\t1\tSR0802K C7\tEA\t반제품\t\tEA\tTrue\t0\t0\t\t\t\t\t\t0\t1",
        "4\tBUY-EL-00001\t가스크류\t1\tSR0802K C7\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1",
        "5\tBUY-EB-00001\t가나사볼트\t12\tM3x8(SCM3(NI))\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1",
        "6\tBUY-EI-00001\t가핀\t2\t파이4x8\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1",
        "7\tBUY-EL-00002\t가굴림\t8\tMR84ZZ(L-840ZZ)\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1",
        "8\tBUY-EM-00001\t가구동모터\t1\tHG-KR053\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1",
        "A",
        "",
    ]
    .join("\n")
}

fn kinds_small() -> Vec<(String, Vec<String>)> {
    [("가볼트", "가나사볼트"), ("가핀", "가핀"), ("가모터", "가구동모터"), ("가스크류", "가스크류")].iter().map(|(k, v)| (k.to_string(), vec![v.to_string()])).collect()
}

fn rules() -> Rules {
    Rules { layer: "검사영역".into(), kinds: kinds_small(), ..Rules::default() }
}

fn good() -> Vec<(&'static str, f64, f64)> {
    vec![
        ("PLATE\n(AAA1000-M1-01)", 10.0, 10.0),
        ("BRACKET/2EA\n(AAA1000-M1-02", 20.0, 20.0), // 닫는 괄호 빠짐, 품번 끝 (1) 다름
        ("가스크류(SR0802K C7)\n(BBB2000-M2-07)", 30.0, 30.0),
        ("가볼트/4EA (M3x8)", 40.0, 40.0),
        ("가볼트/4EA(M3x8)", 50.0, 50.0),
        ("가렌치/4EA(M3x8)", 60.0, 60.0), // 표에 없는 종류 → 볼트에 안 붙음
        ("가핀/2EA(Ø4x8)", 70.0, 70.0),
        ("MR84ZZ/8EA", 80.0, 80.0),
        ("가모터\n(HG-KR053)", 90.0, 90.0),
        ("HARD ANODIZING (A6061)", 100.0, 100.0), // 부품 아님
        ("가볼트/16EA (M2x4)", 110.0, 110.0),     // ERP 에 없음
        ("가볼트/4EA (M3x8)", 600.0, 600.0),      // 검사영역 밖
    ]
}

/// 원본 `make_dxf` 의 줄바꿈 글자는 MTEXT 라 `\n` → 한 글자열 안 공백으로 읽힌다(cadbridge 가 공백을 정리해 준다).
fn texts_json(texts: &[(&str, f64, f64)], area: bool) -> serde_json::Value {
    let items: Vec<_> = texts
        .iter()
        .map(|(t, x, y)| {
            let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
            let w = t.chars().count() as f64 * 1.2;
            json!({"text": t, "x": x, "y": y, "h": 2.5, "box": [x - w / 2.0, y - 1.25, x + w / 2.0, y + 1.25], "layer": "0", "kind": "TEXT"})
        })
        .collect();
    let polys = if area { vec![json!({"layer": "검사영역", "closed": true, "vertices": [[0, 0], [500, 0], [500, 300], [0, 300]]})] } else { vec![] };
    json!({"texts": items, "polylines": polys, "notes": []})
}

type Handler = Box<dyn Fn(&[String], Duration) -> Result<RunOutput, RunError>>;

struct Fake {
    exe: Result<PathBuf, BomError>,
    handler: Handler,
}

impl Bridge for Fake {
    fn exe(&self) -> Result<PathBuf, BomError> {
        self.exe.clone()
    }
    fn run(&self, _exe: &Path, args: &[String], timeout: Duration) -> Result<RunOutput, RunError> {
        (self.handler)(args, timeout)
    }
}

fn out_dir(args: &[String]) -> PathBuf {
    let i = args.iter().position(|a| a == "--out").expect("--out");
    PathBuf::from(&args[i + 1])
}

/// 변환기가 `texts` JSON 을 써 주는 가짜.
fn json_bridge(data: serde_json::Value, stdout: &'static str) -> Fake {
    Fake {
        exe: Ok(PathBuf::from("fake.exe")),
        handler: Box::new(move |args, _| {
            let stem = Path::new(&args[1]).file_stem().unwrap().to_string_lossy().into_owned();
            std::fs::write(out_dir(args).join(format!("{stem}.json")), data.to_string()).unwrap();
            Ok(RunOutput { code: 0, stdout: stdout.to_string(), stderr: String::new() })
        }),
    }
}

fn run_check(tmp: &TempDir, text: &str, texts: &[(&str, f64, f64)], rules: &Rules) -> (CheckResult, Vec<Row>) {
    run_check_json(tmp, text, texts_json(texts, true), rules)
}

fn run_check_json(tmp: &TempDir, text: &str, data: serde_json::Value, rules: &Rules) -> (CheckResult, Vec<Row>) {
    let (erp, info) = read_erp_text(text).unwrap();
    let res = check(&tmp.path().join("d.dxf"), &erp, &info, rules, tmp.path(), &json_bridge(data, "DONE\t1\t1\t0")).unwrap();
    let t = table(&res);
    (res, t)
}

#[allow(clippy::too_many_arguments)]
fn erp_line(no: i64, pn: &str, name: &str, qty: &str, spec: &str, kind: &str, den: &str, unit: &str) -> String {
    format!("{no}\t{pn}\t{name}\t{qty}\t{spec}\t{unit}\t{kind}\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t{den}")
}

/// 기본 값(구매품·분모 1·EA)
fn el(no: i64, pn: &str, name: &str, qty: &str, spec: &str) -> String {
    erp_line(no, pn, name, qty, spec, "구매품", "1", "EA")
}

fn el_kind(no: i64, pn: &str, name: &str, qty: &str, spec: &str, kind: &str) -> String {
    erp_line(no, pn, name, qty, spec, kind, "1", "EA")
}

/// 머리줄 + 주어진 줄
fn paste(lines: &[String]) -> String {
    let mut v = vec![PASTE_HEAD.to_string()];
    v.extend(lines.iter().cloned());
    v.join("\n")
}

fn by_no(t: &[Row], no: i64) -> &Row {
    t.iter().find(|r| r.no == Some(no)).unwrap()
}

fn verdicts(t: &[Row]) -> Vec<&str> {
    t.iter().map(|r| r.verdict.as_str()).collect()
}

/// 격자를 xlsx 로 쓴다(rust_xlsxwriter) — 원본 openpyxl 시험 표본 만들기.
fn write_xlsx(path: &Path, sheets: &[(&str, Vec<Vec<String>>)]) {
    let mut wb = rust_xlsxwriter::Workbook::new();
    for (name, grid) in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(*name).unwrap();
        for (r, row) in grid.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                if !v.is_empty() {
                    ws.write_string(r as u32, c as u16, v).unwrap();
                }
            }
        }
    }
    wb.save(path).unwrap();
}

fn paste_grid() -> Vec<Vec<String>> {
    paste_text().split('\n').map(|l| l.split('\t').map(str::to_string).collect()).collect()
}

fn tmp() -> TempDir {
    TempDir::new().unwrap()
}

// ---------- 골든 ----------
#[test]
fn golden_norm_spec() {
    assert!(spec_match("M3x8", "M3X8(SCM3(NI))"));
    assert!(spec_match("M2x6", "M2x6x3(SCM3(NI))"));
    assert!(!spec_match("M2x6", "M2x60(SUS)"));
    assert!(spec_match("Ø4x8", "파이4x8"));
    assert!(spec_match("%%C4x8", "Φ4X8"));
    assert!(spec_match("MR84ZZ", "MR84ZZ(L-840ZZ)"));
    assert!(spec_match("ML5C2R165H(E:7.5)", "ML5C2R165H(E:7.5)"));
}

#[test]
fn golden_parse() {
    let c = parse("PITCH PLATE-A/2EA (XABC-01", 0.0, 0.0);
    assert_eq!((c.qty, c.head.as_str(), c.parens.clone()), (2, "PITCH PLATE-A", vec!["XABC-01".to_string()]));
    assert_eq!(parse("AB 가레일/4EA (ML5C2R165H(E:7.5))", 0.0, 0.0).parens, vec!["ML5C2R165H(E:7.5)".to_string()]);
    assert_eq!(parse("BASE (X-01)", 0.0, 0.0).qty, 1);
}

#[test]
fn golden_paste_and_denominator() {
    let (rows, _) = read_erp_text(&paste_text()).unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!((rows[4].pn.as_str(), rows[4].qty), ("BUY-EB-00001", Some(12.0)));
    let headless = paste_text().split('\n').skip(1).collect::<Vec<_>>().join("\n");
    assert!(read_erp_text(&headless).is_err()); // 머리줄 없음
    let t = paste_text().replace("12\tM3x8(SCM3(NI))\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t1", "12\tM3x8(SCM3(NI))\tEA\t구매품\t\tEA\tFalse\t0\t0\t\t\t\t\t\t0\t4");
    assert_eq!(read_erp_text(&t).unwrap().0[4].qty, Some(3.0));
}

#[test]
fn golden_xlsx_same_as_paste() {
    let dir = tmp();
    let p = dir.path().join("b.xlsx");
    write_xlsx(&p, &[("Sheet", paste_grid())]);
    let (rows, info) = read_erp(&p).unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!((rows.clone(), info.clone()), read_erp_text(&paste_text()).unwrap()); // test_golden_paste_and_xlsx_same_erp_rows
}

#[test]
fn golden_check_and_no_area() {
    let dir = tmp();
    let (res, tb) = run_check(&dir, &paste_text(), &good(), &rules());
    assert_eq!(by_no(&tb, 1).verdict, "맞음");
    assert_eq!(by_no(&tb, 2).verdict, "도면에 없음");
    assert!(by_no(&tb, 2).note.contains("AAA1000-M1-02"));
    assert_eq!(by_no(&tb, 3).verdict, "맞음"); // 품번으로
    assert_eq!(by_no(&tb, 4).verdict, "맞음"); // 같은 지시선의 종류+규격으로
    assert_eq!((by_no(&tb, 5).drw, by_no(&tb, 5).verdict.as_str()), (Some(8), "수량 다름")); // 4+4, 가렌치·영역 밖 제외
    for n in [6, 7, 8] {
        assert_eq!(by_no(&tb, n).verdict, "맞음");
    }
    let mut lone: Vec<&str> = tb.iter().filter(|r| r.no.is_none() && r.verdict != "경고").map(|r| r.name.as_str()).collect();
    lone.sort();
    let mut want = vec!["BRACKET/2EA (AAA1000-M1-02", "가렌치/4EA(M3x8)", "가볼트/16EA (M2x4)"];
    want.sort();
    assert_eq!(lone, want);
    assert!(!res.callouts.iter().any(|c| c.text.contains("ANODIZING")));
    // 검사영역 없음
    let (res, _) = run_check_json(&dir, &paste_text(), texts_json(&good(), false), &rules());
    assert_eq!(res.status, "검사영역 없음");
}

#[test]
fn golden_report_sheets_and_same_as_table() {
    let dir = tmp();
    let long = format!("가볼트/1EA {}", "*?~".repeat(100)); // 와일드카드·255자 넘는 글자
    let text = paste(&[
        el_kind(1, "AAA1000-M1-01", "PLATE", "0", "x", "반제품"),
        el_kind(1, "AAA1000-M1-02", "BASE", "1", "x", "반제품"), // 순서 중복
        el_kind(2, "AAA1000-M1-03", "COVER", "", "x", "반제품"),
    ]);
    let (res, tb) = run_check(&dir, &text, &[("PLATE (AAA1000-M1-01)", 10.0, 10.0), ("BASE (AAA1000-M1-02)", 20.0, 20.0), (long.as_str(), 30.0, 30.0)], &rules());
    let out = dir.path().join("r.xlsx");
    assert_eq!(report::write(&res, &out, "붙여넣은 BOM").unwrap(), out);
    use calamine::{open_workbook, Data, Reader, Xlsx};
    let mut wb: Xlsx<_> = open_workbook(&out).unwrap();
    assert_eq!(wb.sheet_names(), vec!["요약", "비교", "도면", "ERP"]);
    let cmp = wb.worksheet_range("비교").unwrap();
    let rows: Vec<Vec<Data>> = cmp.rows().skip(1).map(|r| r.to_vec()).collect();
    assert_eq!(rows.len(), tb.len());
    for (g, r) in rows.iter().zip(&tb) {
        assert_eq!(g[6], Data::String(r.verdict.clone()));
        match (r.drw, &g[5]) {
            (Some(d), Data::Float(f)) => assert_eq!(*f, d as f64),
            (Some(d), Data::Int(i)) => assert_eq!(*i, d),
            (None, Data::Empty) => {}
            other => panic!("도면 수량 칸 {other:?}"),
        }
        assert!(!g.iter().any(|c| matches!(c, Data::String(s) if s.starts_with('='))));
    }
    assert_eq!(tb[0].verdict, "수량 다름"); // ERP 0, 도면 1 — 화면·엑셀 모두
    let summ = wb.worksheet_range("요약").unwrap();
    let get = |k: &str| -> f64 {
        let r = summ.rows().find(|r| r[0] == Data::String(k.to_string())).unwrap();
        match &r[1] {
            Data::Float(f) => *f,
            Data::Int(i) => *i as f64,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!((get("맞음"), get("수량 다름"), get("수량 읽기 실패"), get("ERP 에 없음")), (1.0, 1.0, 1.0, 1.0));
    // 같은 자리 재저장·임시 파일 정리
    assert!(!dir.path().join("r.xlsx.tmp").exists());
}

#[test]
fn golden_report_first_cell_is_value_not_formula() {
    let dir = tmp();
    let (res, tb) = run_check(&dir, &paste_text(), &good(), &rules());
    let out = dir.path().join("r.xlsx");
    report::write(&res, &out, "붙여넣은 BOM").unwrap();
    use calamine::{open_workbook, Data, Reader, Xlsx};
    let mut wb: Xlsx<_> = open_workbook(&out).unwrap();
    let cmp = wb.worksheet_range("비교").unwrap();
    let f2 = cmp.get((1, 5)).unwrap();
    assert!(matches!(f2, Data::Float(_) | Data::Int(_)));
    assert_eq!(tb[0].drw, Some(1));
}

// ---------- 2026-11-11 검토 결함 시험 ----------
#[test]
fn golden_qty_blank_is_read_failure() {
    let dir = tmp();
    let (res, t) = run_check(&dir, &paste(&[el_kind(1, "AAA1000-M1-01", "PLATE", "", "x", "반제품"), el_kind(2, "AAA1000-M1-02", "BASE", "abc", "x", "반제품")]), &[], &rules());
    assert_eq!(res.erp.iter().map(|r| r.qty).collect::<Vec<_>>(), vec![None, None]);
    let rows: Vec<(&str, bool)> = t.iter().filter(|r| r.no.is_some()).map(|r| (r.verdict.as_str(), r.bad)).collect();
    assert_eq!(rows, vec![("수량 읽기 실패", true); 2]);
}

#[test]
fn edge_qty_nan_and_denominator_text() {
    let (rows, _) = read_erp_text(&paste(&[
        erp_line(1, "P-1", "A", "nan", "x", "구매품", "1", "EA"),
        erp_line(2, "P-2", "B", "2", "x", "구매품", "?", "EA"),
        erp_line(3, "P-3", "C", "2", "x", "구매품", "", "EA"),
    ]))
    .unwrap();
    assert_eq!(rows.iter().map(|r| r.qty).collect::<Vec<_>>(), vec![None, None, Some(2.0)]);
}

#[test]
fn golden_same_pn_rows_summed() {
    let dir = tmp();
    let text = paste(&[el_kind(1, "AAA1000-M1-01", "PLATE", "1", "x", "반제품"), el_kind(5, "AAA1000-M1-01", "PLATE", "2", "x", "반제품")]);
    let (res, t) = run_check(&dir, &text, &[("PLATE/3EA (AAA1000-M1-01)", 10.0, 10.0)], &rules());
    assert_eq!(res.callouts[0].hits.len(), 2);
    let rows: Vec<&Row> = t.iter().filter(|r| r.no.is_some()).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].erp, rows[0].drw, rows[0].verdict.as_str()), (Some(3.0), Some(3), "맞음"));
    assert!(rows[0].note.contains("2줄"));
}

#[test]
fn edge_split_qty_piece_joined_or_warned() {
    let dir = tmp();
    let text = paste(&[el_kind(1, "AAA1000-M1-01", "PLATE", "2", "x", "반제품")]);
    let (_, t) = run_check(&dir, &text, &[("PLATE (AAA1000-M1-01)", 20.0, 20.0), ("/2EA", 20.0, 16.0), ("/3EA", 300.0, 250.0)], &rules());
    assert_eq!(t.iter().find(|r| r.no.is_some()).unwrap().verdict, "맞음");
    assert!(t.iter().any(|r| r.verdict == "경고" && r.note.contains("/3EA")));
}

#[test]
fn edge_area_without_text_warns() {
    let dir = tmp();
    let (_, t) = run_check(&dir, &paste_text(), &[("PLATE (AAA1000-M1-01)", 600.0, 600.0)], &rules());
    assert!(t.iter().any(|r| r.verdict == "경고" && r.note.contains("글자가 없습니다")));
}

#[test]
fn golden_qty_forms() {
    let cases = [("BASE/2EA", 2), ("BASE / 2 EA", 2), ("BASE 2EA", 2), ("BASE 2 EA (X-01)", 2), ("BASE x2", 2), ("BASE ×3", 3), ("BASE/２ＥＡ", 2), ("볼트 (M3x8)", 1), ("BASE (X-01(2))", 1), ("M3 x 8", 1), ("BASE", 1)];
    for (text, qty) in cases {
        assert_eq!(parse(text, 0.0, 0.0).qty, qty, "{text}");
    }
    assert_eq!(parse("BASE x2 (X-01)", 0.0, 0.0).head, "BASE");
    assert_eq!(parse("BASE 2EA", 0.0, 0.0).warn, "");
}

#[test]
fn edge_unreadable_qty_warns() {
    assert!(!parse("BASE/2개", 0.0, 0.0).warn.is_empty());
    assert!(!parse("BASE/2PCS (X-01)", 0.0, 0.0).warn.is_empty());
    let dir = tmp();
    let (_, t) = run_check(&dir, &paste(&[el_kind(1, "AAA1000-M1-01", "PLATE", "1", "x", "반제품")]), &[("PLATE/1PCS (AAA1000-M1-01)", 10.0, 10.0)], &rules());
    assert_eq!(verdicts(&t), vec!["맞음", "경고"]);
}

#[test]
fn golden_kind_spec_ambiguous_warns() {
    let dir = tmp();
    let text = paste(&[el(1, "BUY-EB-00001", "가나사볼트", "4", "M3x8(SCM3)"), el(2, "BUY-EB-00002", "가나사볼트", "4", "M3x8(SUS)")]);
    let (_, t) = run_check(&dir, &text, &[("가볼트/4EA (M3x8)", 10.0, 10.0)], &rules());
    assert_eq!(verdicts(&t), vec!["도면에 없음", "도면에 없음", "경고"]);
    assert!(t[2].note.contains("후보 2줄"));
}

#[test]
fn edge_kind_spec_same_pn_all_rows() {
    let dir = tmp();
    let text = paste(&[el(1, "BUY-EB-00001", "가나사볼트", "4", "M3x8(SCM3)"), el(2, "BUY-EB-00001", "가나사볼트", "4", "M3x8(SCM3)")]);
    let (_, t) = run_check(&dir, &text, &[("가볼트/8EA (M3x8)", 10.0, 10.0)], &rules());
    assert_eq!(t.iter().map(|r| (r.erp, r.drw, r.verdict.as_str())).collect::<Vec<_>>(), vec![(Some(8.0), Some(8), "맞음")]);
}

#[test]
fn golden_norm_dash_fullwidth_times() {
    let base = norm("AAA1000-M1-01");
    for v in ["AAA1000–M1−01", "AAA1000‐M1-01", "ＡＡＡ１０００－Ｍ１－０１", "aaa1000 - m1 - 01"] {
        assert_eq!(norm(v), base, "{v}");
    }
    assert!(spec_match("M3×8", "M3X8(SCM3(NI))"));
    let dir = tmp();
    let (_, t) = run_check(&dir, &paste(&[el_kind(1, "AAA1000-M1-01", "PLATE", "1", "x", "반제품")]), &[("PLATE (AAA1000–M1−01)", 10.0, 10.0)], &rules());
    assert_eq!(t[0].verdict, "맞음");
}

#[test]
fn golden_kind_exact_or_separator() {
    let mut kinds = kinds_small();
    kinds.push(("AB가레일".into(), vec!["AB가레일".into()]));
    assert_eq!(kind_of("가모터브라켓", &kinds), None);
    assert_eq!(kind_of("가모터 HG-KR053", &kinds), Some(("가모터", " HG-KR053".to_string())));
    assert_eq!(kind_of("AB 가레일", &kinds), Some(("AB가레일", String::new())));
    assert_eq!(kind_of("가핀", &kinds).map(|k| k.0), Some("가핀"));
    let dir = tmp();
    let (_, t) = run_check(&dir, &paste_text(), &[("가모터브라켓 커버", 10.0, 10.0)], &rules());
    assert!(!t.iter().any(|r| r.verdict == "ERP 에 없음"));
}

#[test]
fn edge_open_area_warns() {
    let dir = tmp();
    let mut data = texts_json(&[("PLATE (AAA1000-M1-01)", 10.0, 10.0)], true);
    data["polylines"].as_array_mut().unwrap().push(json!({"layer": "검사영역", "closed": false, "vertices": [[600, 0], [700, 0], [700, 100]]}));
    let (_, t) = run_check_json(&dir, &paste_text(), data, &rules());
    assert!(t.iter().any(|r| r.verdict == "경고" && r.note.contains("닫히지 않은")));
    let data = json!({"texts": [], "polylines": [{"layer": "검사영역", "closed": false, "vertices": [[0, 0], [500, 0], [500, 300]]}], "notes": []});
    let (res, _) = run_check_json(&dir, &paste_text(), data, &rules());
    assert_eq!(res.status, "검사영역 없음");
    assert!(!res.warnings.is_empty());
}

#[test]
fn edge_excel_numeric_pn_nan_and_second_sheet() {
    let head: Vec<String> = PASTE_HEAD.split('\t').map(str::to_string).collect();
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    // 파이썬 float 1.0·1234.0·nan·inf 칸은 W1 읽기가 글자("1"·"1234"·"nan"·"inf")로 돌려준다
    let (rows, _) = rows_to_erp(&[head, s(&["1", "1234", "A", "2", "x"]), s(&["nan", "P-9", "B", "1", "x"]), s(&["inf", "P-8", "C", "1", "x"])], "t").unwrap();
    assert_eq!(rows.iter().map(|r| (r.no, r.pn.as_str(), r.qty)).collect::<Vec<_>>(), vec![(1, "1234", Some(2.0))]);
    let dir = tmp();
    let p = dir.path().join("b.xlsx");
    write_xlsx(&p, &[("표지", vec![vec!["표지".to_string()]]), ("BOM", paste_grid())]);
    assert_eq!(read_erp(&p).unwrap().0.len(), 8);
}

#[test]
fn golden_skip_kind_and_unit() {
    let dir = tmp();
    let mut r = rules();
    r.skip_kinds = vec!["반제품".into()];
    r.skip_units = vec!["M".into()];
    let text = paste(&[
        el_kind(1, "AAA1000-M1-01", "PLATE", "1", "x", "반제품"),
        erp_line(2, "BUY-EW-00001", "전선", "1.5", "x", "구매품", "1", "M"),
        el(3, "BUY-EB-00001", "가나사볼트", "4", "M3x8(SCM3)"),
    ]);
    let (_, t) = run_check(&dir, &text, &[], &r);
    assert_eq!(t.iter().filter(|x| x.no.is_some()).map(|x| (x.verdict.as_str(), x.bad)).collect::<Vec<_>>(), vec![("비교 안 함", false), ("비교 안 함", false), ("도면에 없음", true)]);
}

#[test]
fn golden_rule_file_skip_lists_empty_and_good_check() {
    let (rules, warn) = rules::load_rules_from(rules::DEFAULT_RULES_TEXT, None).unwrap();
    assert_eq!(warn, "");
    assert_eq!((rules.skip_kinds.clone(), rules.skip_units.clone()), (vec![], vec![]));
    let dir = tmp();
    let r = Rules { kinds: kinds_small(), ..rules };
    let (_, t) = run_check(&dir, &paste_text(), &good(), &r);
    assert!(!t.iter().any(|x| x.verdict == "비교 안 함"));
}

fn kinds_from_base() -> Vec<(String, Vec<String>)> {
    rules::load_rules_from(BASE_RULES, None).unwrap().0.kinds
}

fn calls_check(erp: &[(&str, &str, &str)], k: usize) {
    // erp: (품명, 규격, 지시선 글자) — 지시선의 수량(`/nEA`)을 ERP 소요량으로
    let lines: Vec<String> = erp
        .iter()
        .enumerate()
        .map(|(n, (name, spec, call))| {
            let qty = call.split('/').nth(1).unwrap().split("EA").next().unwrap();
            el(n as i64 + 1, &format!("BUY-ZZ-{n:05}"), name, qty, spec)
        })
        .collect();
    let calls: Vec<(&str, f64, f64)> = erp.iter().enumerate().map(|(n, (_, _, c))| (*c, 10.0 + 10.0 * n as f64, 10.0 + 10.0 * n as f64)).collect();
    let dir = tmp();
    let r = Rules { layer: "검사영역".into(), kinds: kinds_from_base(), ..Rules::default() };
    let (_, t) = run_check(&dir, &paste(&lines), &calls, &r);
    assert_eq!(verdicts(&t), vec!["맞음"; k], "{t:?}");
}

#[test]
fn golden_rule_file_new_kinds() {
    calls_check(
        &[
            ("가링", "P99(NBR)", "가링/2EA (P99)"),
            ("나링", "XY-99(NBR)", "나링/4EA (XY-99)"),
            ("가구슬(가짜용)", "파이9.5(ABC)", "가구슬/7EA (Ø9.5)"),
            ("가자석(가*나)", "파이7x7(ABC)", "가자석/2EA (%%c7x7)"),
            ("가자석(가*나*다)", "파이9x파이7.1x1(ABC)", "가자석/2EA (Ø9xØ7.1x1)"),
            ("다링", "RX-99(스틸/블랙)", "다링/4EA (RX-99)"),
            ("라링", "QX0001", "라링/3EA (QX0001)"),
            ("둥근가나사볼트", "M9x9(SCM3)흑착색", "둥근가볼트/6EA (M9x9/흑착색)"),
            ("납작가나사볼트", "M8x8(SCM3(NI))", "납작가볼트/3EA (M8x8)"),
            ("나볼트(가짜용)", "M7x7(NI)", "나볼트/2EA (M7x7)"),
        ],
        10,
    );
}

#[test]
fn golden_rule_file_more_kinds() {
    calls_check(
        &[
            ("납작가나사볼트", "M8x9(ABC)", "납작가렌치/2EA (M8x9)"),
            ("센가나사볼트", "M9x7(ABC)흑착색", "센가볼트/4EA (M9x7)"),
            ("다볼트(가짜용)", "M7x3(ABC) 제작품", "다볼트/3EA (M7x3/ABC)"),
            ("가막이(가잠금)", "NX7(ABC)", "가잠금/9EA (NX7/ABC)"),
            ("가받침", "M7 (KX-1)", "가받침/8EA (M7)"),
            ("나받침", "M7(ABC)-7.3*9*0.5", "나받침/3EA (M7)"),
            ("나핀(STEEL)", "파이7x9", "나핀/2EA (Ø7x9)"),
            ("가구름(가짜용)", "파이7 (-2㎛) ABC", "가구름/40EA (Ø7)"),
        ],
        8,
    );
}

#[test]
fn edge_spec_material_after_slash() {
    assert!(spec_match("M3x15/SUS", "M3x15(SUS)"));
    assert!(!spec_match("M3x15/SUS", "M3x15(SCM3(NI))"));
    assert!(spec_match("M3x15", "M3x15(SUS)"));
    assert!(spec_match("Ø9.5", "파이9.5(ABC)"));
    let dir = tmp();
    let text = paste(&[el(1, "BUY-EB-00001", "가나사볼트", "3", "M3x15(SUS)"), el(2, "BUY-EB-00002", "가나사볼트", "3", "M3x15(SCM3(NI))")]);
    let (_, t) = run_check(&dir, &text, &[("가볼트/3EA (M3x15/SUS)", 10.0, 10.0)], &rules());
    assert_eq!(verdicts(&t), vec!["맞음", "도면에 없음"]);
}

#[test]
fn golden_pn_parens_whole_and_tail() {
    let dir = tmp();
    let text = paste(&[
        el_kind(1, "PART10C(20)", "PISTON", "2", "x", "반제품"),
        el_kind(2, "PART20B(20)", "COVER", "4", "x", "반제품"),
        el_kind(3, "PART-X(5x3)(1)", "SPACER", "2", "x", "반제품"),
        el_kind(4, "AAA1000-M1-02(1)", "BRACKET", "1", "x", "반제품"),
    ]);
    let calls = [("PART10C(20)/2EA", 10.0, 10.0), ("PART20B/4EA", 20.0, 20.0), ("PART-X(5x3)/3EA", 30.0, 30.0), ("BRACKET (AAA1000-M1-02)", 40.0, 40.0)];
    let (_, t) = run_check(&dir, &text, &calls, &rules());
    assert_eq!(t.iter().take(3).map(|r| (r.verdict.as_str(), r.note.as_str())).collect::<Vec<_>>(), vec![("맞음", ""), ("맞음", "품번 끝 괄호 꼬리 다름 PART20B(20)"), ("수량 다름", "품번 끝 괄호 꼬리 다름 PART-X(5x3)(1)")]);
    assert_eq!(t[3].verdict, "도면에 없음"); // 괄호 안 품번의 끝 꼬리(개정)는 지금처럼 비슷한 품번 비고만
}

#[test]
fn edge_pn_tail_ambiguous_warns() {
    let dir = tmp();
    let text = paste(&[el_kind(1, "PART30(1)", "A", "2", "x", "반제품"), el_kind(2, "PART30(2)", "B", "2", "x", "반제품")]);
    let (_, t) = run_check(&dir, &text, &[("PART30/2EA", 10.0, 10.0)], &rules());
    assert_eq!(verdicts(&t), vec!["도면에 없음", "도면에 없음", "경고"]);
    assert!(t[2].note.contains("품번 꼬리 후보 2줄"));
}

#[test]
fn golden_spec_star_as_x() {
    assert!(spec_match("M7.5x9", "M7.5*9(NI)"));
    assert!(spec_match("M7.5*9", "M7.5x9(NI)"));
    assert!(!spec_match("M7.5x8", "M7.5*9(NI)"));
    let dir = tmp();
    let (_, t) = run_check(&dir, &paste(&[el(1, "BUY-ZZ-00001", "가나사볼트", "3", "M7.5*9(NI)")]), &[("가볼트/3EA (M7.5x9)", 10.0, 10.0)], &rules());
    assert_eq!(verdicts(&t), vec!["맞음"]);
}

#[test]
fn edge_spec_star_prefix_material_pn_untouched() {
    assert!(spec_match("Ø9x7", "파이9*7*1(ABC)")); // 앞 마디만
    assert!(spec_match("M7x9/AB", "M7*9(AB)"));
    assert_eq!(norm("AB*1"), "AB*1"); // 품번 비교는 그대로
}

// ---------- 붙여넣기·엑셀 읽기 ----------
#[test]
fn edge_paste_unclosed_quote_rejected() {
    let e = read_erp_text("순서\tP/N\tPart Name\t소요량\n1\tTEST-PART-001\t\"A TYPE\t2\n2\tTEST-PART-002\tB\t3").unwrap_err();
    assert!(e.0.contains("칸 안에 탭"), "{e}");
}

#[test]
fn edge_paste_extra_cells_read_with_warning() {
    // [사용자 2026-11-12 "경고만 보이고 받음"] 머리글보다 칸이 많은 줄은 읽고 경고만
    let (erp, info) = read_erp_text("순서\tP/N\tPart Name\t소요량\n1\tTEST-PART-001\tA\t2\t메모\n2\tTEST-PART-002\tB\t3").unwrap();
    assert_eq!(erp.iter().map(|r| (r.pn.as_str(), r.qty)).collect::<Vec<_>>(), vec![("TEST-PART-001", Some(2.0)), ("TEST-PART-002", Some(3.0))]);
    assert_eq!(info.warnings.len(), 1);
    assert!(info.warnings[0].contains("머리글보다 칸이 많습니다"));
}

#[test]
fn edge_part_number_with_kan_not_rejected() {
    let (erp, _) = read_erp_text("순서\tP/N\tPart Name\t가소요량(위)\t가소요량(아래)\n1\t칸막이-01\tA\t2\tx").unwrap();
    assert_eq!(erp.iter().map(|r| r.pn.as_str()).collect::<Vec<_>>(), vec!["칸막이-01"]);
}

#[test]
fn edge_paste_csv_field_limit() {
    let text = format!("순서\tP/N\t소요량\n1\t\"{}", "A".repeat(131_072 + 1));
    let e = read_erp_text(&text).unwrap_err();
    assert!(e.0.contains("붙여넣은 표를 읽지 못했습니다"));
}

#[test]
fn regression_erp_material_column_and_header_only_checks() {
    let (rows, _) = read_erp_text("가순서\t가품번\t가품명\t가소요량(위)\t재질\n1\tTEST-PART-001\t판\t2\tSS400").unwrap();
    assert_eq!(rows[0].material, "SS400");
    // 별칭(순번·가품번·p/n)으로 쓴 머리줄도 ERP 읽기는 받는다(BOM 비교의 별칭 없는 읽기는 거절 — bom_compare 시험)
    for header in ["순번\t가품번\t소요량", "순서\tp/n\t소요량", "순서\t P / N \t소요량"] {
        let text = format!("{header}\n1\tTEST-PART-001\t2");
        assert_eq!(read_erp_text(&text).unwrap().0.len(), 1, "{header}");
    }
}

#[test]
fn edge_shared_aliases_case_spacing_blank_pn_and_zero_denominator() {
    let text = "순번\t p/n \tPART NAME\tDESCRIPTION\t재질\t가소요량(위)\t가소요량(아래)\n1\t\t가짜\t가짜 규격\tSUS\t4\t0";
    let (rows, _) = read_erp_text(text).unwrap();
    assert_eq!((rows[0].no, rows[0].pn.as_str(), rows[0].material.as_str(), rows[0].qty), (1, "", "SUS", Some(4.0)));
}

#[test]
fn edge_excel_header_after_sixty_rows() {
    let dir = tmp();
    let mut grid: Vec<Vec<String>> = vec![vec![String::new()]; 65];
    grid.push(vec!["순번".into(), " p/n ".into(), "소요량".into()]);
    grid.push(vec!["1".into(), "TEST-PART-001".into(), "2".into()]);
    let p = dir.path().join("늦은 머리글.xlsx");
    write_xlsx(&p, &[("표지", vec![vec!["표지".to_string()]]), ("BOM", grid)]);
    let (erp, _) = read_erp(&p).unwrap();
    assert_eq!((erp[0].pn.as_str(), erp[0].row), ("TEST-PART-001", 67));
}

#[test]
fn edge_excel_fifteen_digit_rounding_matches_drawing_three() {
    // W1 읽기가 0.1*3*10 을 "3" 으로 돌려주고, 그 수량이 도면 /3EA 와 맞는다(norm_num 은 W1 시험 몫 — 여기는 판정 쪽만)
    assert_eq!(crate::excel_io::norm_f64(0.1 * 3.0 * 10.0), "3");
    let dir = tmp();
    let grid = vec![vec!["순서".to_string(), "P/N".into(), "소요량".into()], vec!["1".into(), "TEST-PART-001".into(), crate::excel_io::norm_f64(0.1 * 3.0 * 10.0)]];
    let (erp, info) = rows_to_erp(&grid, "숫자 칸").unwrap();
    let res = check(&dir.path().join("세개.dxf"), &erp, &info, &rules(), dir.path(), &json_bridge(texts_json(&[("TEST-PART-001/3EA", 10.0, 10.0)], true), "")).unwrap();
    assert_eq!(table(&res)[0].verdict, "맞음");
}

// ---------- cadbridge 부르기 ----------
fn dwg_file(dir: &TempDir, name: &str, head: &[u8]) -> PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, head).unwrap();
    p
}

fn failing(code: i32, stdout: &'static str, stderr: &'static str) -> Fake {
    Fake { exe: Ok(PathBuf::from("fake.exe")), handler: Box::new(move |_, _| Ok(RunOutput { code, stdout: stdout.into(), stderr: stderr.into() })) }
}

#[test]
fn edge_cadbridge_timeout_and_os_error() {
    let dir = tmp();
    let path = dwg_file(&dir, "a.dwg", b"AC1015");
    let b = Fake {
        exe: Ok(PathBuf::from("fake.exe")),
        handler: Box::new(|_, timeout| {
            assert_eq!(timeout, Duration::from_secs(300));
            Err(RunError::Timeout)
        }),
    };
    let e = dwg::to_dxf(&b, &path, dir.path()).unwrap_err();
    assert!(e.0.contains("300초") && e.0.contains("a.dwg"), "{e}");
    for fmt in ["dxf", "texts"] {
        let b = Fake { exe: Ok(PathBuf::from("fake.exe")), handler: Box::new(|_, _| Err(RunError::Os("synthetic OS error".into()))) };
        let e = dwg::convert(&b, &path, dir.path(), fmt).unwrap_err();
        assert!(e.0.contains("cadbridge.exe") && e.0.contains("synthetic OS error"), "{e}");
    }
}

#[test]
fn edge_cadbridge_fail_reason_and_r2004() {
    let dir = tmp();
    let path = dwg_file(&dir, "새 형식.dwg", b"AC1018");
    let b = failing(1, "FAIL\t새 형식.dwg\t원본 변환 실패 이유\nDONE\t1\t0\t1\n", "");
    let e = dwg::to_dxf(&b, &path, dir.path()).unwrap_err();
    assert!(e.0.contains("원본 변환 실패 이유") && e.0.contains("R2000"), "{e}");
    // 두 출력 방식 모두 같은 규약, 종료 코드·FAIL 줄 조합
    for fmt in ["dxf", "texts"] {
        for (code, stdout) in [(0, "FAIL\tfake\tsynthetic failure"), (1, "FAIL\tfake\tsynthetic failure"), (1, "")] {
            let b = failing(code, stdout, "stderr failure");
            let e = dwg::convert(&b, &path, dir.path(), fmt).unwrap_err();
            assert!(e.0.contains("failure") && e.0.contains("R2000"), "{fmt} {code} {e}");
        }
    }
    // 인자: [exe 는 따로] convert <도면> --out <폴더> --format dxf
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let s2 = seen.clone();
    let b = Fake {
        exe: Ok(PathBuf::from("fake.exe")),
        handler: Box::new(move |args, _| {
            *s2.borrow_mut() = args.to_vec();
            Ok(RunOutput { code: 1, stdout: "FAIL\ta\tx".into(), stderr: String::new() })
        }),
    };
    let _ = dwg::to_dxf(&b, &path, dir.path());
    let a = seen.borrow();
    assert_eq!((a[0].as_str(), a[1].as_str()), ("convert", path.to_string_lossy().as_ref()));
    assert_eq!(&a[a.len() - 2..], ["--format", "dxf"]);
}

#[test]
fn edge_cadbridge_fail_with_zero_exit_missing_exe_and_output() {
    let dir = tmp();
    let path = dwg_file(&dir, "a.dwg", b"AC1015");
    let e = dwg::to_dxf(&failing(0, "FAIL\ta\t그대로 알림", ""), &path, dir.path()).unwrap_err();
    assert_eq!(e.0, "그대로 알림");
    let none = Fake { exe: Err(BomError("변환기(cadbridge.exe)를 찾지 못했습니다".into())), handler: Box::new(|_, _| unreachable!()) };
    assert!(dwg::to_dxf(&none, &path, dir.path()).unwrap_err().0.contains("변환기(cadbridge.exe)를 찾지 못했습니다"));
    // 출력 파일이 없음
    let e = dwg::to_dxf(&failing(0, "DONE\t1\t1\t0", ""), &dir.path().join("a.dwg"), dir.path()).unwrap_err();
    assert!(e.0.contains("DXF"), "{e}");
    let e = dwg::convert(&failing(0, "DONE\t1\t1\t0", ""), &dir.path().join("a.dwg"), dir.path(), "texts").unwrap_err();
    assert!(e.0.contains("JSON"), "{e}");
    // 종료 코드 1·이유 없음
    let e = dwg::to_dxf(&failing(3, "", ""), &dir.path().join("a.dwg"), dir.path()).unwrap_err();
    assert_eq!(e.0, "cadbridge 변환 실패(종료 코드 3)");
}

#[test]
fn golden_cadbridge_success_note_and_dxf_passthrough() {
    let dir = tmp();
    let path = dwg_file(&dir, "가짜.dwg", b"AC1015");
    let b = Fake {
        exe: Ok(PathBuf::from("fake.exe")),
        handler: Box::new(|args, _| {
            std::fs::write(out_dir(args).join("가짜.dxf"), "0\nEOF\n").unwrap();
            Ok(RunOutput { code: 0, stdout: "OK\tx\ty\nNOTE\tx\t참고\nDONE\t1\t1\t0".into(), stderr: String::new() })
        }),
    };
    let (out, warnings) = dwg::to_dxf(&b, &path, dir.path()).unwrap();
    assert!(warnings.is_empty() && out.is_file());
    assert_eq!(dwg::to_dxf(&b, &out, dir.path()).unwrap(), (out.clone(), vec![]));
}

#[test]
fn edge_cadbridge_note_warnings_reach_table_and_excel() {
    let dir = tmp();
    let path = dir.path().join("가짜.dwg");
    let warnings = vec!["경고: 옮기지 않은 개체: MULTILEADER".to_string(), "경고: 해석 실패 TEXT".to_string()];
    let (erp, info) = read_erp_text(&paste_text()).unwrap();
    let stdout: &'static str = "NOTE\tp\t정보 줄\nNOTE\tp\t경고: 옮기지 않은 개체: MULTILEADER\nNOTE\tp\t경고: 해석 실패 TEXT";
    let data = json!({"texts": [], "polylines": [{"layer": "검사영역", "closed": true, "vertices": [[0, 0], [500, 0], [500, 300], [0, 300]]}], "notes": []});
    let res = check(&path, &erp, &info, &rules(), dir.path(), &json_bridge(data, stdout)).unwrap();
    // 빈 가짜 도면이라 '검사영역 안 글자 없음' 경고가 뒤에 하나 더 붙는다 — 변환기 경고만 본다
    assert_eq!(res.warnings.iter().filter(|w| w.starts_with("경고:")).cloned().collect::<Vec<_>>(), warnings);
    let t = table(&res);
    assert_eq!(t.iter().filter(|r| r.verdict == "경고" && r.note.starts_with("경고:")).map(|r| r.note.clone()).collect::<Vec<_>>(), warnings);
    let out = dir.path().join("경고.xlsx");
    report::write(&res, &out, "가짜 BOM").unwrap();
    use calamine::{open_workbook, Data, Reader, Xlsx};
    let mut wb: Xlsx<_> = open_workbook(&out).unwrap();
    let cmp = wb.worksheet_range("비교").unwrap();
    let notes: Vec<String> = cmp.rows().skip(1).filter(|r| r[6] == Data::String("경고".into())).filter_map(|r| if let Data::String(s) = &r[7] { Some(s.clone()) } else { None }).filter(|s| s.starts_with("경고:")).collect();
    assert_eq!(notes, warnings);
}

#[test]
fn golden_bundled_converter_precedes_env() {
    let dir = tmp();
    let bundled = dir.path().join("bundled.exe");
    let env = dir.path().join("env.exe");
    std::fs::write(&bundled, b"").unwrap();
    std::fs::write(&env, b"").unwrap();
    let c = dwg::cadbridge_candidates(bundled.clone(), Some(env.to_string_lossy().into_owned()));
    assert_eq!(dwg::first_existing(&c).unwrap(), bundled);
    // 배포판 파일이 없으면 환경 변수 쪽
    let c = dwg::cadbridge_candidates(dir.path().join("없음.exe"), Some(env.to_string_lossy().into_owned()));
    assert_eq!(dwg::first_existing(&c).unwrap(), env);
    // 둘 다 없음
    let c = dwg::cadbridge_candidates(dir.path().join("없음.exe"), Some(dir.path().join("없음2.exe").to_string_lossy().into_owned()));
    assert!(dwg::first_existing(&c).unwrap_err().0.contains("변환기(cadbridge.exe)를 찾지 못했습니다"));
}

#[test]
fn splitlines_like_python() {
    assert_eq!(dwg::splitlines("a\nb\r\nc\rd"), vec!["a", "b", "c", "d"]);
    assert_eq!(dwg::splitlines("a\n"), vec!["a"]);
    assert_eq!(dwg::splitlines("a\n\nb"), vec!["a", "", "b"]);
    assert!(dwg::splitlines("").is_empty());
    assert_eq!(dwg::splitlines("a\u{2028}b\u{85}c"), vec!["a", "b", "c"]);
}

#[test]
fn run_process_real_commands() {
    // 실제 프로세스: 정상 종료·출력·시간 제한·없는 실행 파일 (리눅스 — 윈도 실기는 따로)
    #[cfg(unix)]
    {
        let out = dwg::run_process(Path::new("/bin/sh"), &["-c".into(), "echo hi; echo err 1>&2; exit 3".into()], None, Duration::from_secs(5)).unwrap();
        assert_eq!((out.code, out.stdout.as_str(), out.stderr.as_str()), (3, "hi\n", "err\n"));
        let t = std::time::Instant::now();
        assert_eq!(dwg::run_process(Path::new("/bin/sh"), &["-c".into(), "sleep 5".into()], None, Duration::from_millis(300)), Err(RunError::Timeout));
        assert!(t.elapsed() < Duration::from_secs(3));
    }
    assert!(matches!(dwg::run_process(Path::new("/없는/실행파일"), &[], None, Duration::from_secs(1)), Err(RunError::Os(_))));
}

// ---------- texts ----------
fn payload() -> serde_json::Value {
    let text = |v: &str, x: f64, y: f64| json!({"text": v, "x": x, "y": y, "h": 2, "box": [x - 1.0, y - 1.0, x + 1.0, y + 1.0], "layer": "0", "kind": "TEXT"});
    json!({"texts": [text("FAKE-PART-001/2EA", 5.0, 5.0), text("OUTSIDE", 15.0, 15.0)],
           "polylines": [{"layer": " 검 사 영 역 ", "closed": true, "vertices": [[0, 0], [10, 0], [10, 10], [0, 10]]}], "notes": []})
}

const FAKE_OUT: &str = "OK\tfake\tout\nNOTE\tfake\t경고: 가짜 경고\nDONE\t1\t1\t0";

fn read_texts(data: serde_json::Value) -> Result<DrawingTexts, BomError> {
    let dir = tmp();
    let drawing = dwg_file(&dir, "fake.dxf", b"synthetic");
    let b = json_bridge(data, FAKE_OUT);
    texts::read_cadbridge_texts(&b, &drawing, "검사영역", dir.path())
}

#[test]
fn texts_golden_default_check_reads_cadbridge_texts() {
    let dir = tmp();
    let drawing = dwg_file(&dir, "fake.dxf", b"synthetic");
    let b = json_bridge(payload(), FAKE_OUT);
    let res = check(&drawing, &[], &ErpInfo::default(), &rules(), dir.path(), &b).unwrap();
    assert_eq!((res.areas, res.callouts.iter().map(|c| c.text.as_str()).collect::<Vec<_>>()), (1, vec!["FAKE-PART-001/2EA"]));
    assert_eq!(res.warnings, vec!["경고: 가짜 경고".to_string()]);
}

#[test]
fn texts_golden_json_uses_shared_area_filter_and_txt_shape() {
    let (texts, areas, warnings) = read_texts(payload()).unwrap();
    assert_eq!((areas, texts.len()), (1, 1));
    assert_eq!(texts[0], Txt::new("FAKE-PART-001/2EA", 5.0, 5.0, 2.0, [4.0, 4.0, 6.0, 6.0]));
    assert_eq!(warnings, vec!["경고: 가짜 경고".to_string()]);
    // 검사영역 레이어 이름은 공백·대소문자를 무시하고 비교(`" 검 사 영 역 "`)
}

#[test]
fn texts_edge_open_missing_short_and_empty_areas() {
    let mut data = payload();
    let polys = data["polylines"].as_array_mut().unwrap();
    polys.push(json!({"layer": "검사영역", "closed": false, "vertices": []}));
    polys.push(json!({"layer": "검사영역", "closed": true, "vertices": [[0, 0], [1, 1]]}));
    polys.push(json!({"layer": "other", "closed": false, "vertices": []}));
    let (texts, n, warns) = read_texts(data.clone()).unwrap();
    assert_eq!((texts.len(), n), (1, 1));
    assert!(warns.last().unwrap().contains("닫히지 않은 폴리선 1개"));
    data["texts"] = json!([]);
    assert!(read_texts(data.clone()).unwrap().2.last().unwrap().contains("읽은 글자가 없습니다"));
    data["polylines"] = json!([]);
    assert_eq!(read_texts(data).unwrap(), (vec![], 0, vec!["경고: 가짜 경고".to_string()]));
}

#[test]
fn texts_edge_missing_or_broken_json() {
    let dir = tmp();
    let drawing = dwg_file(&dir, "fake.dxf", b"synthetic");
    let b = failing(0, "DONE", "");
    let e = texts::read_cadbridge_texts(&b, &drawing, "검사영역", dir.path()).unwrap_err();
    assert!(e.0.contains("JSON"), "{e}");
    let e = read_texts(json!({"texts": [{}], "polylines": []})).unwrap_err();
    assert!(e.0.contains("JSON"), "{e}");
}

#[test]
fn texts_regression_note_dedup_and_warning_order() {
    let mut data = payload();
    data["notes"] = json!(["경고: 가짜 경고", "경고: JSON 경고", "정보"]);
    assert_eq!(read_texts(data).unwrap().2, vec!["경고: 가짜 경고".to_string(), "경고: JSON 경고".to_string()]);
    // check 의 경고 순서: 변환 경고 → ERP 경고 → 검사영역 경고, 검사영역이 없으면 거기서 멈춤
    let info = ErpInfo { warnings: vec!["ERP 경고".into()], ..ErpInfo::default() };
    let r = check_texts("d.dxf", (vec![], 0, vec!["영역 경고".into(), "경고: 변환".into()]), &[], &info, &Rules::default());
    assert_eq!(r.warnings, vec!["경고: 변환".to_string(), "ERP 경고".into(), "영역 경고".into()]);
    assert_eq!(r.status, "검사영역 없음");
}

// ---------- 규칙 파일 ----------
fn default_rules() -> Rules {
    rules::load_rules_from(rules::DEFAULT_RULES_TEXT, None).unwrap().0
}

#[test]
fn golden_rules_kind_override_ignores_case_and_space() {
    let dir = tmp();
    let p = dir.path().join("규칙.yaml");
    std::fs::write(&p, "종류:\n  ab 가레일: [사용자품명]\n").unwrap();
    let (r, warn) = rules::load_rules_from(BASE_RULES, Some(&p)).unwrap();
    assert_eq!(warn, "");
    assert_eq!(r.kinds.iter().filter(|(k, _)| norm(k) == norm("AB가레일")).map(|(k, _)| k.as_str()).collect::<Vec<_>>(), vec!["ab 가레일"]);
    assert_eq!(kind_of("AB가레일", &r.kinds).unwrap().0, "ab 가레일");
}

#[test]
fn golden_rules_priority_prepare_and_default() {
    let dir = tmp();
    let p = dir.path().join("bomcheck").join("규칙.yaml");
    assert_eq!(rules::load_rules_from(rules::DEFAULT_RULES_TEXT, Some(&p)).unwrap(), (default_rules(), String::new()));
    assert!(!dir.path().join("bomcheck").exists());
    let folder = rules::prepare_rules_folder_at(&p).unwrap();
    assert_eq!(folder, dir.path().join("bomcheck"));
    assert!(std::fs::read_to_string(&p).unwrap().lines().all(|l| l.trim().is_empty() || l.starts_with('#')));
    assert_eq!(rules::load_rules_from(rules::DEFAULT_RULES_TEXT, Some(&p)).unwrap(), (default_rules(), String::new()));
    std::fs::write(&p, "검사영역_레이어: 가짜영역\n종류: {}").unwrap();
    assert_eq!(rules::load_rules_from(rules::DEFAULT_RULES_TEXT, Some(&p)).unwrap().0.layer, "가짜영역");
    rules::prepare_rules_folder_at(&p).unwrap(); // 있으면 덮지 않음
    assert!(std::fs::read_to_string(&p).unwrap().contains("가짜영역"));
}

#[test]
fn golden_rules_merge_only_user_keys_and_kind_words() {
    let dir = tmp();
    let defaults = "검사영역_레이어: 검사영역\n종류: {가핀: [가핀], 가모터: [가구동모터]}\n비교_안_하는_분류: [기본분류]\n비교_안_하는_단위: [M]\n";
    let p = dir.path().join("규칙.yaml");
    std::fs::write(&p, "종류: {가핀: [사용자핀], 새말: [새품명]}\n비교_안_하는_분류: []").unwrap();
    let (r, warn) = rules::load_rules_from(defaults, Some(&p)).unwrap();
    assert_eq!(warn, "");
    let strs = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        r,
        Rules {
            layer: "검사영역".into(),
            kinds: vec![("가모터".into(), strs(&["가구동모터"])), ("가핀".into(), strs(&["사용자핀"])), ("새말".into(), strs(&["새품명"]))],
            skip_units: strs(&["M"]),
            ..Rules::default()
        }
    );
    // 다음 판 기본 규칙에 말이 늘어도 사용자 값은 그대로, 새 말은 따라온다
    let defaults2 = "검사영역_레이어: 검사영역\n종류: {가핀: [가핀], 가모터: [가구동모터], 다음판: [추가품명]}\n비교_안_하는_분류: [기본분류]\n비교_안_하는_단위: [M]\n";
    let r2 = rules::load_rules_from(defaults2, Some(&p)).unwrap().0;
    assert!(r2.kinds.iter().any(|(k, v)| k == "다음판" && v == &strs(&["추가품명"])));
}

#[test]
fn edge_rules_empty_kind_and_replaced_list() {
    let dir = tmp();
    let p = dir.path().join("규칙.yaml");
    std::fs::write(&p, "종류: {가핀: []}\n비교_안_하는_단위: [EA]").unwrap();
    let (r, warn) = rules::load_rules_from(BASE_RULES, Some(&p)).unwrap();
    assert_eq!(warn, "");
    assert_eq!(r.kinds.iter().find(|(k, _)| k == "가핀").unwrap().1, Vec::<String>::new());
    assert!(r.kinds.iter().any(|(k, _)| k == "가모터"));
    assert_eq!(r.skip_units, vec!["EA".to_string()]);
}

#[test]
fn edge_broken_rules_syntax_and_shape_fallback() {
    let dir = tmp();
    let p = dir.path().join("규칙.yaml");
    for text in ["[깨짐", "[]", "종류: 잘못된값", "종류: {가짜: [1]}", "비교_안_하는_단위: EA", "종류: null"] {
        std::fs::write(&p, text).unwrap();
        let (r, warn) = rules::load_rules_from(rules::DEFAULT_RULES_TEXT, Some(&p)).unwrap();
        assert_eq!(r, default_rules(), "{text}");
        assert!(warn.contains("기본 규칙"), "{text}: {warn}");
    }
    std::fs::write(&p, b"\xff").unwrap();
    let (r, warn) = rules::load_rules_from(rules::DEFAULT_RULES_TEXT, Some(&p)).unwrap();
    assert_eq!(r, default_rules());
    assert!(warn.contains("기본 규칙"));
}

#[test]
fn default_rules_file_has_no_pairs() {
    let r = default_rules();
    assert_eq!(r.layer, "검사영역");
    assert_eq!(r.kinds, vec![]);
    assert_eq!((r.skip_kinds.clone(), r.skip_units.clone()), (vec![], vec![]));
}

// ---------- DrawBOM 이 넘긴 두 파일(ERP열.json·기본규칙.yaml) ----------
/// `bomcheck` 폴더 하나를 만들어 파일들을 쓴다
fn handed_over(files: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let dir = tmp();
    let folder = dir.path().join("bomcheck");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, text) in files {
        std::fs::write(folder.join(name), text).unwrap();
    }
    (dir, folder)
}

const NO_PAIRS: &str = "부품 종류 짝이 없습니다";

#[test]
fn golden_handed_over_files_give_the_same_check() {
    let (dir, folder) = handed_over(&[("ERP열.json", ERP_COLS), ("기본규칙.yaml", BASE_RULES)]);
    let (rules, warn) = load_rules_in(&folder).unwrap();
    assert_eq!((rules.kinds.clone(), warn.as_str()), (kinds_from_base(), ""));
    let cols = HeadCols::load_from(&folder.join("ERP열.json"), Some(&ERP_ALIASES)).unwrap();
    let xlsx = dir.path().join("b.xlsx");
    write_xlsx(&xlsx, &[("BOM", paste_grid())]);
    for (erp, info) in [super::read_erp_text(&paste_text(), &cols).unwrap(), super::read_erp(&xlsx, &cols).unwrap()] {
        let res = check(&dir.path().join("d.dxf"), &erp, &info, &rules, dir.path(), &json_bridge(texts_json(&good(), true), "DONE\t1\t1\t0")).unwrap();
        let t = table(&res);
        let got: Vec<&str> = (1..=8).map(|n| by_no(&t, n).verdict.as_str()).collect();
        assert_eq!(got, ["맞음", "도면에 없음", "맞음", "맞음", "수량 다름", "맞음", "맞음", "맞음"]);
        assert!(!res.warnings.iter().any(|w| w.contains(NO_PAIRS)));
    }
}

#[test]
fn regression_base_rules_survive_an_existing_user_file() {
    for user in ["# 주석만 있는 파일\n", "종류:\n  새말: [새품명]\n"] {
        let (_dir, folder) = handed_over(&[("기본규칙.yaml", BASE_RULES), ("규칙.yaml", user)]);
        let (rules, warn) = load_rules_in(&folder).unwrap();
        assert_eq!(warn, "");
        assert!(kinds_from_base().iter().all(|k| rules.kinds.contains(k)), "{user}");
        assert_eq!(rules.kinds.iter().any(|(k, _)| k == "새말"), user.contains("새말"));
        assert_eq!(std::fs::read_to_string(folder.join("규칙.yaml")).unwrap(), user);
    }
}

#[test]
fn edge_base_rules_broken_is_an_error_and_missing_warns_once() {
    for text in ["[깨짐", "[]", "종류: 잘못된값", "종류: null"] {
        let (_dir, folder) = handed_over(&[("기본규칙.yaml", text), ("규칙.yaml", "종류: {가핀: [가핀]}")]);
        let e = load_rules_in(&folder).unwrap_err();
        assert!(e.contains(&folder.join("기본규칙.yaml").display().to_string()), "{text}: {e}");
    }
    let (_dir, folder) = handed_over(&[]);
    std::fs::write(folder.join("기본규칙.yaml"), b"\xff").unwrap();
    assert!(load_rules_in(&folder).is_err());
    let (dir, folder) = handed_over(&[]);
    let (rules, warn) = load_rules_in(&folder).unwrap();
    assert_eq!((rules.kinds.len(), warn.as_str()), (0, ""));
    let (_, t) = run_check(&dir, &paste_text(), &good(), &rules);
    let notes: Vec<&Row> = t.iter().filter(|r| r.note.contains(NO_PAIRS)).collect();
    assert_eq!(notes.len(), 1);
    assert_eq!((notes[0].verdict.as_str(), notes[0].note.contains("[규칙 폴더 열기]")), ("경고", true));
}

#[test]
fn edge_company_headers_without_the_file_tell_where_to_write() {
    let dir = tmp();
    let p = dir.path().join("ERP열.json");
    let e = super::read_erp_text(&paste_text(), &HeadCols::load_from(&p, Some(&ERP_ALIASES)).unwrap()).unwrap_err();
    assert!(e.0.contains("머리줄(순서, P/N, 소요량") && e.0.contains(&p.display().to_string()), "{e}");
    assert!(e.0.contains("순서 열(seq)은 꼭") && e.0.contains("\"qty_denominator\""), "{e}");
}

#[test]
fn regression_only_kind_column_unknown_reaches_the_table() {
    let dir = tmp();
    let p = dir.path().join("ERP열.json");
    let text = "순서\tP/N\tPart Name\t소요량\t가분류\n1\tAAA1000-M1-01\tPLATE\t1\t가종류";
    let notes = || {
        let (erp, info) = super::read_erp_text(text, &HeadCols::load_from(&p, Some(&ERP_ALIASES)).unwrap()).unwrap();
        let res = check(&dir.path().join("d.dxf"), &erp, &info, &rules(), dir.path(), &json_bridge(texts_json(&good(), true), "DONE\t1\t1\t0")).unwrap();
        let t = table(&res).into_iter().filter(|r| r.verdict == "경고" && r.note.starts_with(UNKNOWN_COLS)).map(|r| r.note).collect::<Vec<_>>();
        (erp[0].kind.clone(), t)
    };
    let (kind, t) = notes();
    assert_eq!((kind.as_str(), t.len()), ("", 1));
    assert!(t[0].contains("가분류") && t[0].contains(&p.display().to_string()), "{t:?}");
    std::fs::write(&p, r#"{"가분류": "asset"}"#).unwrap();
    assert_eq!(notes(), ("가종류".to_string(), vec![]));
}

/// `기본규칙.yaml` 이 없다는 경고 줄
fn base_missing_notes(files: &[(&str, &str)], marker: bool) -> Vec<String> {
    let (dir, folder) = handed_over(files);
    if marker {
        std::fs::write(dir.path().join(MARKER_FILE), "{}").unwrap();
    }
    let (rules, warn) = load_rules_in(&folder).unwrap();
    assert_eq!(warn, "");
    let (_, t) = run_check(&dir, &paste_text(), &good(), &rules);
    t.into_iter().filter(|r| r.verdict == "경고" && (r.note.contains("기본규칙.yaml") || r.note.contains(NO_PAIRS))).map(|r| r.note).collect()
}

#[test]
fn regression_base_rules_missing_is_told_even_with_one_user_kind() {
    let one = ("규칙.yaml", "종류: {가핀: [가핀]}\n");
    let got = base_missing_notes(&[one], true);
    assert!(got.len() == 1 && got[0].contains("(기본규칙.yaml)이 없어") && got[0].contains("짝 1개만"), "{got:?}");
    let got = base_missing_notes(&[], true);
    assert!(got.len() == 1 && got[0].contains("(기본규칙.yaml)이 없어") && got[0].contains("짝 0개만"), "{got:?}");
}

#[test]
fn edge_base_rules_missing_is_quiet_without_marker_or_with_the_file() {
    let one = ("규칙.yaml", "종류: {가핀: [가핀]}\n");
    assert!(base_missing_notes(&[one], false).is_empty()); // DrawBOM 에서 온 자리가 아니다
    assert!(base_missing_notes(&[one, ("기본규칙.yaml", BASE_RULES)], true).is_empty());
}

// ---------- 지시선 해석 도우미 ----------
#[test]
fn qty2_find_matches_lookaround_semantics() {
    let f = |s: &str| qty2_find(s, 0).map(|m| (m.start, m.end, m.num));
    assert_eq!(f("BASE 2EA"), Some((5, 8, "2".into())));
    assert_eq!(f("A2EA"), None); // 앞이 단어 글자
    assert_eq!(f("V1.2EA"), None); // 앞이 '.' 인 숫자 속
    assert_eq!(f("2EAX"), None); // 뒤가 단어 글자
    assert_eq!(f("BASE x2"), Some((4, 7, "2".into())));
    assert_eq!(f("x2"), Some((0, 2, "2".into())));
    assert_eq!(f("BASE x2y"), None);
    assert_eq!(f("M3 x 8"), None);
    assert_eq!(qty2_sub("A x2 B x3", " "), "A  B "); // 앞 공백까지 한 덩어리로 바뀜
}

#[test]
fn inside_and_join_pieces() {
    let sq = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    assert!(inside((5.0, 5.0), &sq));
    assert!(!inside((15.0, 5.0), &sq));
    let a = Txt::new("A", 0.0, 0.0, 2.0, [0.0, 0.0, 2.0, 2.0]);
    let p = Txt::new("/2EA", 3.0, 0.0, 2.0, [2.5, 0.0, 4.5, 2.0]);
    let far = Txt::new("/3EA", 100.0, 0.0, 2.0, [100.0, 0.0, 102.0, 2.0]);
    let (rest, lone) = join_pieces(vec![a, p, far]);
    assert_eq!(rest[0].text, "A /2EA");
    assert_eq!(lone, vec!["/3EA".to_string()]);
}

#[test]
fn verdict_and_similar() {
    assert_eq!(verdict(Some(2.0), 2.0, false), "맞음");
    assert_eq!(verdict(Some(2.0), 0.0, false), "도면에 없음");
    assert_eq!(verdict(Some(0.0), 1.0, false), "수량 다름");
    assert_eq!(verdict(None, 1.0, false), "수량 읽기 실패");
    assert_eq!(verdict(None, 1.0, true), "비교 안 함");
    assert_eq!(similar_pn("ABCD1234-M7-09(1)", &["ABCD1234-M7-09".to_string()]), "ABCD1234-M7-09");
    assert_eq!(similar_pn("AB-1", &["AB".to_string()]), "");
    assert!(pn_like("AB-1234-C"));
    assert!(!pn_like("ABCDEFGH"));
}

// ---------- 화면 쪽 순수 함수(원본 test_drawbom_v1400_bomcheck_tab) ----------

#[test]
fn golden_view_거르기_요약_표_줄() {
    use super::view as V;
    let t = tmp();
    let (res, rows) = run_check(&t, &paste_text(), &good(), &rules());
    assert_eq!(V::status_filter(), ["전체", "걸림만", "맞음", "수량 다름", "도면에 없음", "ERP 에 없음", "수량 읽기 실패", "경고", "비교 안 함"]);
    assert_eq!(V::filter_rows(&rows, "전체").len(), rows.len());
    assert_eq!(V::filter_rows(&rows, "걸림만"), rows.iter().enumerate().filter(|(_, r)| r.bad).map(|(i, _)| i).collect::<Vec<_>>());
    assert!(V::filter_rows(&rows, "경고").iter().all(|i| rows[*i].verdict == "경고"));
    let s = V::summary_text(&res, &rows);
    assert!(s.starts_with(&format!("{} · 맞음 ", res.status)) && s.contains(" · 경고 "), "{s}");
    let vals = V::row_values(&rows[0]);
    assert_eq!(vals.len(), 7);
    assert_eq!(vals[0], rows[0].verdict);
    assert_eq!(vals[4], rows[0].erp.map(|v| format!("{v:?}")).unwrap_or_default()); // 파이썬 str(float): 2.0
}

#[test]
fn edge_view_기본_이름_입력_줄_끌어놓기() {
    use super::view as V;
    assert_eq!(V::default_export_name("C:/도면/가짜.dxf"), "BOM검사_가짜.xlsx");
    assert_eq!(V::default_export_name(""), "BOM검사.xlsx");
    assert_eq!(V::input_text("a.dwg", "붙여넣기 BOM", 8), "a.dwg · 붙여넣기 BOM · ERP 8품목");
    assert_eq!(V::input_text("", "", 0), " ·  · ERP 0품목");
    assert_eq!(
        ["a.DWG", "b.dxf", "c.xls", "d.XLSX", "가짜.txt", "noext"].map(V::drop_kind),
        [Some("drawing"), Some("drawing"), Some("erp"), Some("erp"), None, None]
    );
}

#[test]
fn golden_view_도움말은_실제_단추를_부름() {
    use super::view as V;
    let named: std::collections::BTreeSet<&str> = regex::Regex::new(r"\[([^\]]+)\]").unwrap().captures_iter(V::HELP).map(|c| c.get(1).unwrap().as_str()).collect();
    assert_eq!(named, ["DWG 고르기", "BOM 붙여넣기", "엑셀 고르기", "검사", "엑셀 내보내기", "규칙 폴더 열기"].into_iter().collect());
    assert_eq!(V::HELP.lines().count(), 6);
}
