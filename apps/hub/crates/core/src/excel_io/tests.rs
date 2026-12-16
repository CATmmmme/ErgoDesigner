use super::*;
use serde_json::Value;
use std::path::PathBuf;

const EXPECTED: &str = include_str!("../../testdata/excel_expected.json");
const NUMFMT: &str = include_str!("../../testdata/numfmt_expected.json");

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata").join(name)
}

fn always(_: &[String]) -> bool {
    false
}

fn has_word(cells: &[String]) -> bool {
    cells.iter().any(|c| c == "찾는말")
}

fn grid_of(v: &Value) -> Vec<Vec<String>> {
    v["grid"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect()).collect()
}

// 원본 read_grid 가 같은 표본(testdata/make_fixtures.py 가 만든 .xlsx·.xls)을 읽은 결과와 칸마다 같아야 한다.
#[test]
fn grids_match_python_original() {
    let exp: Value = serde_json::from_str(EXPECTED).unwrap();
    let mut n = 0;
    for (file, per_pred) in exp.as_object().unwrap() {
        for (pred, want) in per_pred.as_object().unwrap() {
            let r = match pred.as_str() {
                "always" => read_grid(&fixture(file), &always),
                "has_word" => read_grid(&fixture(file), &has_word),
                other => panic!("모르는 판정 {other}"),
            };
            let want_err = want["error_head"].as_str().unwrap();
            assert_eq!(error_head(&r.error), want_err, "{file}/{pred}");
            assert_eq!(r.error.contains(CAUSE_SEP), want["has_cause"].as_bool().unwrap(), "{file}/{pred}");
            assert_eq!(r.grid, grid_of(want), "{file}/{pred}");
            n += 1;
        }
    }
    assert_eq!(n, 9);
}

// 원본: tests/test_drawbom_bom.py test_norm_num + 원본이 뽑은 가장자리·무작위 값 300여 개(%.15g 모양 포함)
#[test]
fn norm_num_matches_python() {
    let exp: Value = serde_json::from_str(NUMFMT).unwrap();
    let rows = exp["norm_num"].as_array().unwrap();
    assert!(rows.len() > 500);
    for row in rows {
        let (input, want) = (row[0].as_str().unwrap(), row[1].as_str().unwrap());
        assert_eq!(norm_num(input), want, "입력 {input:?}");
    }
    assert_eq!(norm_f64(1.0), "1");
    assert_eq!(norm_f64(2.0), "2");
    assert_eq!(norm_f64(8284.1), "8284.1");
    assert_eq!(norm_f64(7318.15), "7318.15");
    assert_eq!(norm_f64(0.1 * 3.0 * 10.0), "3");
    assert_eq!(norm_num("42"), "42");
    assert_eq!(norm_num("EA"), "EA");
    assert_eq!(norm_f64(f64::NAN), "nan");
    assert_eq!(norm_f64(f64::NEG_INFINITY), "-inf");
}

// 원본: tests/test_drawbom_bom.py test_try_float_num_or_str (+ 원본이 같은 값에 낸 결과)
#[test]
fn try_float_and_num_or_str() {
    assert_eq!(try_float("A"), None);
    assert_eq!(try_float("3"), Some(3.0));
    assert_eq!(try_float(" 4.5 "), Some(4.5));
    assert_eq!(try_float("1_0"), Some(10.0));
    assert_eq!(try_float(""), None);
    assert_eq!(num_or_str(Some("")), CellValue::Empty);
    assert_eq!(num_or_str(None), CellValue::Empty);
    assert_eq!(num_or_str(Some("8")), CellValue::Int(8));
    assert_eq!(num_or_str(Some("2.5")), CellValue::Float(2.5));
    assert_eq!(num_or_str(Some("A")), CellValue::Text("A".into()));
    let exp: Value = serde_json::from_str(NUMFMT).unwrap();
    for row in exp["num_or_str"].as_array().unwrap() {
        let (input, kind) = (row[0].as_str().unwrap(), row[1].as_str().unwrap());
        let got = num_or_str(Some(input));
        match (kind, &got) {
            ("none", CellValue::Empty) | ("int", CellValue::Int(_)) | ("float", CellValue::Float(_)) | ("text", CellValue::Text(_)) => {}
            // 원본은 예외(ValueError·OverflowError) — 이 판은 글자 그대로 돌려준다(문서에 적은 다른 점)
            ("raise", CellValue::Text(t)) => assert_eq!(t, input),
            _ => panic!("{input:?}: 원본 {kind} / 이 판 {got:?}"),
        }
    }
    assert_eq!(num_or_str(Some("1e15")), CellValue::Float(1e15));
}

// 원본: tests/test_drawbom_bom.py test_error_head
#[test]
fn error_head_cuts_at_cause() {
    let mid = "할 일 — 왜 그런가";
    assert_eq!(error_head(&format!("{mid}{CAUSE_SEP}X: y{CAUSE_END}")), mid);
    assert_eq!(error_head(&format!("{mid}{CAUSE_SEP}X: y")), mid);
    assert_eq!(error_head(mid), mid);
}

// 원본: tests/test_drawbom_bom.py test_sniff_format
#[test]
fn sniff_format_by_magic() {
    let d = tempfile::tempdir().unwrap();
    let mk = |name: &str, data: &[u8]| {
        let p = d.path().join(name);
        fs::write(&p, data).unwrap();
        p
    };
    assert_eq!(sniff_format(&mk("z.bin", b"")), "");
    assert_eq!(sniff_format(&mk("x.bin", &[MAGIC_XLSX, &[0; 4]].concat())), "xlsx");
    assert_eq!(sniff_format(&mk("o.bin", &[MAGIC_XLS, &[0; 4]].concat())), "xls");
    assert_eq!(sniff_format(&d.path().join("nope.bin")), "");
    assert_eq!(sniff_format(d.path()), ""); // 폴더는 못 읽음 → ""
}

// 원본: tests/test_drawbom_bom.py ReadGridErrorTest.test_missing_file · test_txt_extension
#[test]
fn missing_file_and_unsupported_extension() {
    let d = tempfile::tempdir().unwrap();
    let r = read_grid(&d.path().join("없는폴더").join("bom.xls"), &always);
    assert!(r.grid.is_empty());
    assert!(r.error.starts_with("파일을 찾을 수 없습니다: "), "{}", r.error);
    let p = d.path().join("bom.txt");
    fs::write(&p, b"dummy").unwrap();
    let r = read_grid(&p, &always);
    assert_eq!((r.grid.len(), r.error.as_str()), (0, "지원하지 않는 파일 형식입니다(.xls / .xlsx 만): .txt"));
    // 확장자가 없는 파일·대문자 확장자
    let p = d.path().join("noext");
    fs::write(&p, b"x").unwrap();
    assert!(read_grid(&p, &always).error.ends_with("만): "));
    let p = d.path().join("UP.XLS");
    fs::write(&p, b"x").unwrap();
    assert!(read_grid(&p, &always).error.contains("다시 저장하세요"));
    // 폴더는 파일이 아니다
    assert!(read_grid(d.path(), &always).error.starts_with("파일을 찾을 수 없습니다"));
}

// 원본: tests/test_drawbom_bom.py 확장자 어긋남·깨진 파일 문구 (1)(1b)(3)(5)
#[test]
fn mismatch_and_broken_hints() {
    let d = tempfile::tempdir().unwrap();
    let mk = |name: &str, data: &[u8]| {
        let p = d.path().join(name);
        fs::write(&p, data).unwrap();
        p
    };
    let xlsx = fs::read(fixture("sample_multi.xlsx")).unwrap();
    // (1) 진짜 .xlsx 인데 이름이 .xls
    let e1 = read_grid(&mk("really_xlsx.xls", &xlsx), &always).error;
    assert!(e1.contains("확장자") && e1.contains(".xlsx") && !e1.contains("다시 저장") && e1.contains("원인:"), "{e1}");
    // (1b) 매직만 OLE2 인 파일을 .xlsx 로 — 확장자를 .xls 로 바꾸라는 갈래
    let e2 = read_grid(&mk("really_xls.xlsx", &[MAGIC_XLS, &[0u8; 504]].concat()), &always).error;
    assert!(e2.contains("확장자를 .xls 로") && !e2.contains("다시 저장"), "{e2}");
    // (3) 깨진 쪽은 '다시 저장' 문구, 확장자 얘기 아님
    let mut broken = vec![];
    for (name, blob) in [("hint_zero.xls", Vec::new()), ("hint_text.xls", "엑셀 아님\n".as_bytes().to_vec()), ("hint_cut.xlsx", xlsx[..xlsx.len() / 3].to_vec()), ("hint_zero.xlsx", Vec::new())] {
        let eh = read_grid(&mk(name, &blob), &always).error;
        assert!(eh.contains("다시 저장") && !eh.contains("확장자"), "{name}: {eh}");
        broken.push(eh);
    }
    // (5) 전문은 '(원인: ' 한 번, 닫는 괄호로 끝, error_head 가 원인 앞에서 끊음
    for full in [e1, e2].iter().chain(broken.iter()) {
        assert_eq!(full.matches(CAUSE_SEP).count(), 1, "{full}");
        assert!(full.ends_with(CAUSE_END));
        let head = error_head(full);
        assert!(full.starts_with(&format!("{head}{CAUSE_SEP}")));
        assert_eq!(full.find(CAUSE_SEP), Some(head.len()));
        assert!(!head.contains("원인") && !head.ends_with(CAUSE_END));
    }
    // (4) 정상 파일은 오류 없음
    assert_eq!(read_grid(&fixture("sample_multi.xlsx"), &always).error, "");
    assert_eq!(DETAIL_HINT, " (파일 줄을 누르면 전체 안내가 뜹니다)");
}

#[test]
fn sheet_choice_rules() {
    // 판정이 늘 거짓이면 첫 시트, 머리글 행이 있는 시트가 있으면 그 시트(표본 파일의 기대값은 grids_match_python_original 이 본다)
    let first = read_grid(&fixture("sample_multi.xlsx"), &always);
    assert_eq!(first.grid, [["표지"]]);
    let hit = read_grid(&fixture("sample_multi.xlsx"), &has_word);
    assert_eq!(hit.grid[0][0], "순서");
    // 칸을 앞뒤 공백 뗀 글자로 넘긴다
    let r = read_grid(&fixture("sample_multi.xlsx"), &|cells: &[String]| cells.iter().any(|c| c == "앞뒤 공백"));
    assert_eq!(r.grid[0][0], "순서");
}

// 원본이 내는 xlsx 시각 규칙을 직접(시험 표본 밖의 경계) — openpyxl from_excel/strftime 과 같은 값
#[test]
fn datetime_rules_directly() {
    use calamine::ExcelDateTimeType::{DateTime, TimeDelta};
    let dt = |v: f64, t, is1904| Data::DateTime(ExcelDateTime::new(v, t, is1904));
    assert_eq!(cell_text(&dt(0.0, DateTime, false), Engine::Xlsx), "12:00 AM");
    assert_eq!(cell_text(&dt(0.395_833_333_333, DateTime, false), Engine::Xlsx), "09:30 AM");
    assert_eq!(cell_text(&dt(0.395_833_333_333, DateTime, false), Engine::Xls), "1899-12-31 09:30");
    assert_eq!(cell_text(&dt(46_348.0, DateTime, false), Engine::Xlsx), "2026-11-22");
    assert_eq!(cell_text(&dt(46_348.0 + 50_759.0 / 86_400.0, DateTime, false), Engine::Xlsx), "2026-11-22 14:05");
    assert_eq!(cell_text(&dt(44_886.0, DateTime, true), Engine::Xlsx), "2026-11-22"); // 1904 기준
    assert_eq!(cell_text(&dt(1.0 + 3.0 / 24.0, TimeDelta, false), Engine::Xlsx), "1 day, 3:00:00");
    assert_eq!(cell_text(&dt(-0.5, TimeDelta, false), Engine::Xlsx), "-1 day, 12:00:00");
    assert_eq!(cell_text(&dt(2.0, TimeDelta, false), Engine::Xls), "2 days, 0:00:00");
    assert_eq!(cell_text(&dt(1.0 / 86_400.0 * 1.5, TimeDelta, false), Engine::Xls), "0:00:01.500000");
    assert_eq!(iso_text("2026-11-22"), "2026-11-22");
    assert_eq!(iso_text("2026-11-22T14:05:59.250"), "2026-11-22 14:05");
    assert_eq!(iso_text("09:30:00"), "09:30 AM");
    assert_eq!(iso_text("PT1H"), "PT1H");
    assert_eq!(cell_text(&Data::Bool(true), Engine::Xls), "TRUE");
    assert_eq!(cell_text(&Data::Int(7), Engine::Xls), "7");
    assert_eq!(cell_text(&Data::Int(123_456_789_012_345_678), Engine::Xlsx), "1.23456789012346e+17");
    assert_eq!(cell_text(&Data::Empty, Engine::Xls), "");
}

#[test]
fn range_is_padded_from_a1() {
    let mut r = Range::new((2, 1), (3, 2)); // B3:C4 만 값이 있는 범위
    r.set_value((2, 1), Data::String("b3".into()));
    r.set_value((3, 2), Data::Float(2.0));
    assert_eq!(range_to_grid(&r, Engine::Xlsx), [["", "", ""], ["", "", ""], ["", "b3", ""], ["", "", "2"]]);
    assert!(range_to_grid(&Range::<Data>::empty(), Engine::Xls).is_empty());
}
