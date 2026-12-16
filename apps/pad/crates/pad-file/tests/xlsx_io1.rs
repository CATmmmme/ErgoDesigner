//! W7-5 P5-IO1: xlsx 읽기(수식 칸 유효성 미상)·쓰기(값 + 재계산 플래그, 단위 줄). 시험용 xlsx 는 모두 시험 안에서 만든다(rust_xlsxwriter 또는 손으로 쓴 zip).
use std::io::{Cursor, Read, Write};

use pad_core::regions::{sheet, table};
use pad_file::xlsx::{self, Cell, Sheet, Value};
use rust_xlsxwriter::{Format, Workbook};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

// ---------- 도우미 ----------

fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in parts {
        w.start_file(*name, SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        w.write_all(body).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut out = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut out).unwrap();
    out
}

const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// 손으로 만든 최소 xlsx: 시트 하나(`sheet_data` 는 `<sheetData>` 안쪽).
fn handmade(sheet_data: &str) -> Vec<u8> {
    handmade_workbook(&format!(r#"<workbook {NS}><sheets><sheet name="S1" sheetId="1" r:id="rId1"/></sheets></workbook>"#), sheet_data)
}

fn handmade_workbook(workbook: &str, sheet_data: &str) -> Vec<u8> {
    let types = r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let wb_rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let sheet1 = format!(r#"<worksheet {NS}><sheetData>{sheet_data}</sheetData></worksheet>"#);
    zip_of(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet1.as_bytes()),
    ])
}

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

fn cell(row: u32, col: u32, value: Value) -> Cell {
    Cell { row, col, value, formula: None, uncertain: false }
}

fn sheet_of(cells: Vec<Cell>) -> Sheet {
    Sheet { name: "S".into(), cells }
}

fn col(name: &str, unit: Option<&str>) -> table::Column {
    table::Column { name: name.into(), unit: unit.map(Into::into), extra: String::new() }
}

fn read_one(bytes: &[u8]) -> Sheet {
    xlsx::read(bytes).unwrap().sheets.remove(0)
}

fn find(sheet: &Sheet, row: u32, col: u32) -> &Cell {
    sheet.cells.iter().find(|c| c.row == row && c.col == col).unwrap_or_else(|| panic!("칸 ({row},{col}) 없음"))
}

fn json_cells(spec: &sheet::Spec) -> serde_json::Value {
    serde_json::from_str(spec.get("cells").unwrap_or("{}")).unwrap()
}

// ---------- regression ----------

#[test]
fn regression_table_round_trip_keeps_names_units_numbers_text_blanks() {
    let spec = table::Spec {
        columns: vec![col("길이", Some("mm")), col("힘", Some("N")), col("비고", None)],
        cells: vec![
            vec!["12.5".into(), "-3".into(), "철강".into()],
            vec!["0".into(), "".into(), "".into()],
            vec!["1e-7".into(), "100000".into(), "007".into()],
        ],
    };
    let bytes = xlsx::write_table(&spec, &xlsx::values_of_text(&spec)).unwrap();
    let back = xlsx::to_table(&read_one(&bytes)).unwrap();
    // 1e-7 은 숫자 칸으로 쓰이고 되읽으면 같은 f64 의 가장 짧은 글이 된다.
    let mut want = spec.clone();
    want.cells[2][0] = "0.0000001".into();
    assert_eq!(back, want);
    assert_eq!(back.columns[0].unit.as_deref(), Some("mm"));
    assert_eq!(back.columns[2].unit, None);
}

#[test]
fn regression_numbers_survive_as_the_same_f64() {
    let nums = [0.1 + 0.2, 1e-300, 123_456_789.123_456_79,-2.5e17, 1.7976931348623157e308, 0.0];
    let spec = table::Spec { columns: vec![col("x", None)], cells: nums.iter().map(|n| vec![n.to_string()]).collect() };
    let values: Vec<Vec<Value>> = nums.iter().map(|n| vec![Value::Number(*n)]).collect();
    let sheet = read_one(&xlsx::write_table(&spec, &values).unwrap());
    for (i, n) in nums.iter().enumerate() {
        assert_eq!(find(&sheet, i as u32 + 2, 0).value, Value::Number(*n), "{n}");
    }
}

#[test]
fn regression_sheet_round_trip_keeps_formula_text_and_values() {
    let cells = serde_json::json!({ "A1": "3", "B1": "=A1*2", "C2": "3 m", "A3": "abc", "D4": "=SUM(A1:B1)", "AB10": "-1.5" });
    let spec = sheet::Spec { fields: vec![("cells".into(), cells.to_string())] };
    sheet::check(&spec).unwrap();
    let bytes = xlsx::write_sheet(&spec).unwrap();
    let read = read_one(&bytes);
    let (back, uncertain) = xlsx::to_sheet(&read).unwrap();
    assert_eq!(json_cells(&back), cells);
    assert_eq!(uncertain, 2);
    sheet::check(&back).unwrap();
}

#[test]
fn regression_formula_cells_are_uncertain_and_values_are_not() {
    let spec = sheet::Spec { fields: vec![("cells".into(), r#"{"A1":"3","B1":"=A1*2"}"#.into())] };
    let sheet = read_one(&xlsx::write_sheet(&spec).unwrap());
    let a1 = find(&sheet, 0, 0);
    assert_eq!((a1.value.clone(), a1.formula.clone(), a1.uncertain), (Value::Number(3.0), None, false));
    let b1 = find(&sheet, 0, 1);
    assert_eq!(b1.formula.as_deref(), Some("A1*2"));
    assert!(b1.uncertain);
    assert_eq!(sheet.uncertain_count(), 1);
}

#[test]
fn regression_recalc_flag_is_in_workbook_xml() {
    let sheet_spec = sheet::Spec { fields: vec![("cells".into(), r#"{"A1":"=1+1"}"#.into())] };
    let wb = part(&xlsx::write_sheet(&sheet_spec).unwrap(), "xl/workbook.xml");
    assert!(wb.contains(r#"<calcPr calcId="124519" fullCalcOnLoad="1"/>"#), "{wb}");
    // 수식이 없는 표 파일에도 같은 플래그가 있다(rust_xlsxwriter 는 끄는 길이 Manual 뿐이고 그것은 쓰지 않는다).
    let t = table::Spec { columns: vec![col("a", None)], cells: vec![vec!["1".into()]] };
    let wb = part(&xlsx::write_table(&t, &xlsx::values_of_text(&t)).unwrap(), "xl/workbook.xml");
    assert!(wb.contains(r#"fullCalcOnLoad="1""#) && !wb.contains("calcMode"), "{wb}");
}

#[test]
fn regression_text_values_starting_with_formula_signs_stay_text() {
    let spec = table::Spec { columns: vec![col("t", None)], cells: vec![vec!["=1+1".into()], vec!["+1+1".into()], vec!["-x".into()], vec!["@SUM(A1)".into()]] };
    let bytes = xlsx::write_table(&spec, &xlsx::values_of_text(&spec)).unwrap();
    assert!(!part(&bytes, "xl/worksheets/sheet1.xml").contains("<f>"), "수식 칸이 생겼다");
    let sheet = read_one(&bytes);
    assert_eq!(sheet.uncertain_count(), 0);
    assert_eq!(xlsx::to_table(&sheet).unwrap().cells, spec.cells);

    // sheet 영역에서도 `=` 가 아닌 부호로 시작하는 값은 글 칸이다.
    let s = sheet::Spec { fields: vec![("cells".into(), r#"{"A1":"-abc","A2":"@x","A3":"+cmd","A4":"+5","A5":"007"}"#.into())] };
    let bytes = xlsx::write_sheet(&s).unwrap();
    assert!(!part(&bytes, "xl/worksheets/sheet1.xml").contains("<f>"));
    let (back, n) = xlsx::to_sheet(&read_one(&bytes)).unwrap();
    assert_eq!((json_cells(&back), n), (serde_json::from_str(r#"{"A1":"-abc","A2":"@x","A3":"+cmd","A4":"+5","A5":"007"}"#).unwrap(), 0));
}

#[test]
fn regression_sheets_keep_file_order() {
    let mut wb = Workbook::new();
    for name in ["다", "가", "나"] {
        wb.add_worksheet().set_name(name).unwrap().write_string(0, 0, name).unwrap();
    }
    let book = xlsx::read(&wb.save_to_buffer().unwrap()).unwrap();
    assert_eq!(book.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["다", "가", "나"]);
}

// ---------- golden ----------

#[test]
fn golden_rust_xlsxwriter_formula_without_cached_value() {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_number(0, 0, 1).unwrap();
    ws.write_number(1, 0, 2).unwrap();
    ws.write_formula(2, 0, "=SUM(A1:A2)").unwrap();
    let sheet = read_one(&wb.save_to_buffer().unwrap());
    let f = find(&sheet, 2, 0);
    assert_eq!(f.formula.as_deref(), Some("SUM(A1:A2)"));
    assert!(f.uncertain);
    // rust_xlsxwriter 는 결과를 주지 않으면 캐시값 0 을 쓴다 — 그래서 '유효성 미상' 표지가 필요하다.
    assert_eq!(f.value, Value::Number(0.0));
}

#[test]
fn golden_handmade_cached_values_and_missing_cache() {
    // Excel 이 저장한 모양: 수식 + 캐시(수·글·참거짓·오류), 캐시 없는 수식 하나.
    let rows = concat!(
        r#"<row r="1"><c r="A1"><v>3</v></c><c r="B1"><f>A1*2</f><v>6</v></c><c r="C1" t="str"><f>"x"&amp;"y"</f><v>xy</v></c></row>"#,
        r#"<row r="2"><c r="A2" t="b"><f>A1&gt;1</f><v>1</v></c><c r="B2" t="e"><f>1/0</f><v>#DIV/0!</v></c><c r="C2"><f>A1+1</f></c></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><is><t>직접 글</t></is></c></row>"#,
    );
    let sheet = read_one(&handmade(rows));
    let want = [
        (0, 0, Value::Number(3.0), None, false),
        (0, 1, Value::Number(6.0), Some("A1*2"), true),
        (0, 2, text("xy"), Some(r#""x"&"y""#), true),
        (1, 0, Value::Bool(true), Some("A1>1"), true),
        (1, 1, Value::Error("#DIV/0!".into()), Some("1/0"), true),
        (1, 2, Value::Empty, Some("A1+1"), true),
        (2, 0, text("직접 글"), None, false),
    ];
    assert_eq!(sheet.cells.len(), want.len());
    for (r, c, v, f, u) in want {
        let got = find(&sheet, r, c);
        assert_eq!((&got.value, got.formula.as_deref(), got.uncertain), (&v, f, u), "({r},{c})");
    }
    // 수식 칸은 시트 영역에서 `=` + 원문, 캐시 없는 칸도 식으로 남는다.
    let (spec, n) = xlsx::to_sheet(&sheet).unwrap();
    assert_eq!(n, 5);
    assert_eq!(json_cells(&spec)["C2"], "=A1+1");
    assert_eq!(json_cells(&spec)["A3"], "직접 글");
}

#[test]
fn golden_shared_formulas_expand_per_cell() {
    let rows = concat!(
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*2</f><v>2</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>4</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>3</v></c><c r="B3"><f t="shared" si="0"/><v>6</v></c></row>"#,
    );
    let sheet = read_one(&handmade(rows));
    let formulas: Vec<_> = [0, 1, 2].iter().map(|r| find(&sheet, *r, 1).formula.clone().unwrap()).collect();
    assert_eq!(formulas, ["A1*2", "A2*2", "A3*2"]);
    assert_eq!(sheet.uncertain_count(), 3);
}

#[test]
fn golden_date_cell_is_the_excel_serial_number() {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_number_with_format(0, 0, 45000.5, &Format::new().set_num_format("yyyy-mm-dd hh:mm")).unwrap();
    let sheet = read_one(&wb.save_to_buffer().unwrap());
    assert_eq!(find(&sheet, 0, 0).value, Value::Number(45000.5));
}

// ---------- edge ----------

#[test]
fn edge_unit_row_detection_boundaries() {
    // 2행이 수 → 단위 줄 아님, 2행부터 자료.
    let numeric = sheet_of(vec![cell(0, 0, text("a")), cell(0, 1, text("b")), cell(1, 0, Value::Number(1.0)), cell(1, 1, Value::Number(2.0)), cell(2, 0, Value::Number(3.0))]);
    let t = xlsx::to_table(&numeric).unwrap();
    assert!(t.columns.iter().all(|c| c.unit.is_none()));
    assert_eq!(t.cells, [["1", "2"], ["3", ""]]);

    // 2행에 글 하나와 수 하나가 섞이면 단위 줄이 아니다.
    let mixed = sheet_of(vec![cell(0, 0, text("a")), cell(0, 1, text("b")), cell(1, 0, text("mm")), cell(1, 1, Value::Number(2.0))]);
    let t = xlsx::to_table(&mixed).unwrap();
    assert_eq!((t.cells.len(), t.cells[0][0].as_str(), t.columns[0].unit.clone()), (1, "mm", None));

    // 열 하나만 단위 — 나머지는 빈칸이라 단위 줄이다.
    let one = sheet_of(vec![cell(0, 0, text("a")), cell(0, 1, text("b")), cell(1, 1, text("kg")), cell(2, 0, Value::Number(1.0)), cell(2, 1, Value::Number(2.0))]);
    let t = xlsx::to_table(&one).unwrap();
    assert_eq!((t.columns[0].unit.clone(), t.columns[1].unit.clone()), (None, Some("kg".into())));
    assert_eq!(t.cells, [["1", "2"]]);

    // 2행이 통째로 비면 단위 줄(자료는 3행부터), 1행만 있으면 자료 0행.
    let blank = sheet_of(vec![cell(0, 0, text("a")), cell(2, 0, Value::Number(9.0))]);
    assert_eq!(xlsx::to_table(&blank).unwrap().cells, [["9"]]);
    let header_only = sheet_of(vec![cell(0, 0, text("a"))]);
    let t = xlsx::to_table(&header_only).unwrap();
    assert_eq!((t.columns.len(), t.cells.len()), (1, 0));
    assert_eq!(xlsx::to_table(&Sheet::default()).unwrap(), table::Spec::default());
}

#[test]
fn edge_table_limits_error_instead_of_truncating() {
    let wide = sheet_of(vec![cell(0, table::MAX_COLUMNS as u32, text("x"))]);
    assert!(xlsx::to_table(&wide).is_err());
    let ok_cols = sheet_of(vec![cell(0, table::MAX_COLUMNS as u32 - 1, text("x"))]);
    assert_eq!(xlsx::to_table(&ok_cols).unwrap().columns.len(), table::MAX_COLUMNS);

    // 자료 1,000행은 되고 1,001행은 오류(자료는 3행 = 인덱스 2 부터).
    let rows = |n: u32| sheet_of(vec![cell(0, 0, text("a")), cell(1 + n, 0, Value::Number(1.0))]);
    assert_eq!(xlsx::to_table(&rows(table::MAX_ROWS as u32)).unwrap().cells.len(), table::MAX_ROWS);
    assert!(xlsx::to_table(&rows(table::MAX_ROWS as u32 + 1)).is_err());
    // 칸 글이 너무 길면 표 검사가 오류로 돌려준다.
    assert!(xlsx::to_table(&sheet_of(vec![cell(0, 0, text("a")), cell(2, 0, text(&"가".repeat(5000)))])).is_err());
}

#[test]
fn edge_sheet_limits_error_instead_of_truncating() {
    let long = sheet_of(vec![cell(0, 0, text(&"x".repeat(sheet::MAX_TEXT_BYTES + 1)))]);
    assert!(xlsx::to_sheet(&long).is_err());
    let ok = sheet_of(vec![cell(0, 0, text(&"x".repeat(sheet::MAX_TEXT_BYTES)))]);
    assert!(xlsx::to_sheet(&ok).is_ok());
    let far = sheet_of(vec![cell(0, sheet::MAX_COL, text("x"))]);
    assert!(xlsx::to_sheet(&far).is_err());
    let many = sheet_of((0..=sheet::MAX_CELLS as u32).map(|i| cell(i / 1000, i % 1000, Value::Number(1.0))).collect());
    assert!(xlsx::to_sheet(&many).is_err());
}

#[test]
fn edge_read_rejects_too_many_cells() {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    for r in 0..101u32 {
        for c in 0..1000u16 {
            ws.write_number(r, c, 1).unwrap();
        }
    }
    let err = xlsx::read(&wb.save_to_buffer().unwrap()).unwrap_err();
    assert!(err.contains("칸이"), "{err}");
}

#[test]
fn edge_read_rejects_text_inflated_through_shared_strings() {
    // 30,000자 글 하나를 600칸이 가리키면 칸 수는 적어도 글 합계가 상한(16 MiB)을 넘는다.
    let big = "가".repeat(30_000);
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    for r in 0..600u32 {
        ws.write_string(r, 0, &big).unwrap();
    }
    let err = xlsx::read(&wb.save_to_buffer().unwrap()).unwrap_err();
    assert!(err.contains("칸 글이"), "{err}");
}

#[test]
fn edge_read_rejects_unpacked_bomb_and_oversize_input() {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file("xl/big.bin", SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
    let chunk = vec![0u8; 1024 * 1024];
    for _ in 0..130 {
        w.write_all(&chunk).unwrap();
    }
    let bomb = w.finish().unwrap().into_inner();
    assert!(bomb.len() < 1024 * 1024, "압축본은 작아야 폭탄이다");
    let err = xlsx::read(&bomb).unwrap_err();
    assert!(err.contains("풀면"), "{err}");

    let err = xlsx::read(&vec![0u8; xlsx::MAX_INPUT_BYTES + 1]).unwrap_err();
    assert!(err.contains("MiB"), "{err}");
}

#[test]
fn edge_hostile_shared_formula_index_does_not_allocate_by_index() {
    let rows = r#"<row r="1"><c r="A1"><f t="shared" ref="A1:A2" si="4000000000">B1</f><v>1</v></c><c r="A2"><f t="shared" si="4000000000"/><v>2</v></c></row>"#;
    let sheet = read_one(&handmade(rows));
    assert_eq!(find(&sheet, 1, 0).formula.as_deref(), Some("B2"));
}

#[test]
fn edge_broken_inputs_give_errors_not_panics() {
    let good = xlsx::write_sheet(&sheet::Spec { fields: vec![("cells".into(), r#"{"A1":"1"}"#.into())] }).unwrap();
    assert!(xlsx::read(&good).is_ok());
    assert!(xlsx::read(&[]).is_err());
    assert!(xlsx::read(b"PK not really a zip").is_err());
    assert!(xlsx::read(&good[..good.len() / 2]).is_err());
    let mut flipped = good.clone();
    for i in (30..flipped.len()).step_by(7) {
        flipped[i] ^= 0xff;
    }
    let _ = xlsx::read(&flipped); // 오류든 읽힌 결과든 패닉만 아니면 된다.
    // 올바른 zip 이지만 xlsx 가 아님.
    assert!(xlsx::read(&zip_of(&[("a.txt", b"hello")])).is_err());
    // 시트 0개.
    let none = handmade_workbook(&format!(r#"<workbook {NS}><sheets/></workbook>"#), "");
    assert!(xlsx::read(&none).is_err());
    // 칸 위치가 Excel 한도 밖.
    assert!(xlsx::read(&handmade(r#"<row r="1"><c r="XFE1"><v>1</v></c></row>"#)).is_err());
}

#[test]
fn edge_empty_and_merged_sheets() {
    let mut wb = Workbook::new();
    wb.add_worksheet();
    let sheet = read_one(&wb.save_to_buffer().unwrap());
    assert!(sheet.cells.is_empty());
    assert_eq!(xlsx::to_sheet(&sheet).unwrap(), (sheet::Spec::default(), 0));

    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.merge_range(0, 0, 1, 1, "합침", &Format::new().set_bold()).unwrap();
    let sheet = read_one(&wb.save_to_buffer().unwrap());
    assert_eq!(sheet.cells, vec![cell(0, 0, text("합침"))]);
}

#[test]
fn edge_write_rejects_bad_shapes() {
    let spec = table::Spec { columns: vec![col("a", None), col("b", None)], cells: vec![vec!["1".into(), "2".into()]] };
    assert!(xlsx::write_table(&spec, &[]).is_err());
    assert!(xlsx::write_table(&spec, &[vec![Value::Empty]]).is_err());
    let ragged = table::Spec { columns: vec![col("a", None)], cells: vec![vec![]] };
    assert!(xlsx::write_table(&ragged, &[vec![]]).is_err());
    assert!(xlsx::write_sheet(&sheet::Spec { fields: vec![("zz".into(), "1".into())] }).is_err());
    assert!(xlsx::write_sheet(&sheet::Spec { fields: vec![("cells".into(), r#"{"A0":"x"}"#.into())] }).is_err());
    // 계산값이 수가 아니면 글 칸, 비유한 수도 글 칸(NaN·inf 를 숫자 칸으로 쓰지 않는다).
    let one = table::Spec { columns: vec![col("a", None)], cells: vec![vec![String::new()]; 4] };
    let values = vec![vec![Value::Number(f64::NAN)], vec![Value::Number(f64::INFINITY)], vec![Value::Bool(true)], vec![Value::Error("#N/A".into())]];
    let sheet = read_one(&xlsx::write_table(&one, &values).unwrap());
    let got: Vec<_> = (2..6).map(|r| find(&sheet, r, 0).value.clone()).collect();
    assert_eq!(got, [text("NaN"), text("inf"), Value::Bool(true), text("#N/A")]);
}

#[test]
fn edge_save_never_overwrites_silently() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/xlsx-io1-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("save-{}.xlsx", std::process::id()));
    let _ = std::fs::remove_file(&path);

    xlsx::save(&path, b"first", false).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"first");
    let err = xlsx::save(&path, b"second", false).unwrap_err();
    assert!(err.contains("이미 있습니다"), "{err}");
    assert_eq!(std::fs::read(&path).unwrap(), b"first");
    xlsx::save(&path, b"third", true).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"third");
    // 임시 파일이 남지 않는다.
    let leftovers = std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count();
    assert_eq!(leftovers, 0);
    std::fs::remove_file(&path).unwrap();
}

// ---------- w7-io1 검토 1~4 회귀(fix1) ----------

/// zip 안 항목 하나를 바꾸거나 더한다(손으로 만든 최소 xlsx 위에서 공유 문자열·시트 XML 을 갈아 끼우는 시험 도우미).
fn replace_part(bytes: &[u8], name: &str, body: &str) -> Vec<u8> {
    let mut z = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        parts.push((n.clone(), if n == name { body.as_bytes().to_vec() } else { b }));
    }
    if !parts.iter().any(|p| p.0 == name) {
        parts.push((name.into(), body.as_bytes().to_vec()));
    }
    zip_of(&parts.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect::<Vec<_>>())
}

const SST_NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;

fn with_sst(sst: &str) -> Vec<u8> {
    replace_part(&handmade(""), "xl/sharedStrings.xml", sst)
}

fn save_dir(sub: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/xlsx-io1-tests").join(sub);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn regression_w7_concurrent_save_without_overwrite_has_exactly_one_winner() {
    use std::sync::{Arc, Barrier};
    let dir = save_dir("race");
    for round in 0..10 {
        let path = dir.join(format!("race-{}-{round}.xlsx", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let barrier = Arc::new(Barrier::new(8));
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let (b, p) = (barrier.clone(), path.clone());
                std::thread::spawn(move || {
                    b.wait();
                    (i, xlsx::save(&p, format!("writer-{i}").as_bytes(), false))
                })
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let winners: Vec<_> = results.iter().filter(|(_, r)| r.is_ok()).collect();
        assert_eq!(winners.len(), 1, "round {round}: {results:?}");
        for (_, r) in &results {
            if let Err(e) = r {
                assert!(e.contains("이미 있습니다"), "{e}");
            }
        }
        assert_eq!(std::fs::read(&path).unwrap(), format!("writer-{}", winners[0].0).as_bytes(), "round {round}");
        std::fs::remove_file(&path).unwrap();
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count(), 0);
}

#[test]
fn regression_w7_failed_save_leaves_no_empty_placeholder() {
    let dir = save_dir("fail");
    // 이름 한 토막 한도(255)에 가까운 이름: 자리 잡기는 되지만 임시 파일 이름(뒤에 `.pid.n.tmp`)은 한도를 넘어 쓰기가 실패한다.
    let path = dir.join(format!("{}.xlsx", "x".repeat(248)));
    let _ = std::fs::remove_file(&path);
    std::fs::OpenOptions::new().write(true).create_new(true).open(&path).expect("전제: 이 이름으로 자리 잡기는 된다");
    std::fs::remove_file(&path).unwrap();

    let err = xlsx::save(&path, b"data", false).unwrap_err();
    assert!(!err.contains("이미 있습니다"), "{err}");
    assert!(!path.exists(), "실패한 저장이 빈 자리를 남겼다");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn edge_shared_strings_declared_count_is_bounded_by_the_entry_size() {
    // 선언 개수 > 항목 바이트 수 / 5 이면 거절, 이하면 통과(경계: 자릿수를 고정해 항목 크기를 일정하게 둔다).
    let sst = |count: &str| format!(r#"<sst {SST_NS} uniqueCount="{count}"><si><t>x</t></si></sst>"#);
    for lie in [usize::MAX.to_string(), "18446744073709551616".into(), "4000000000".into(), "1000".into()] {
        let err = xlsx::read(&with_sst(&sst(&lie))).unwrap_err();
        assert!(err.contains("선언 개수"), "{lie}: {err}");
    }
    let len = sst("00000000000000000000").len();
    assert!(xlsx::read(&with_sst(&sst(&format!("{:020}", len / 5)))).is_ok());
    assert!(xlsx::read(&with_sst(&sst(&format!("{:020}", len / 5 + 1)))).is_err());
    // 0·숫자 아님은 calamine 도 예약하지 않는다. `count`(칸 참조 총수)는 항목 수보다 커도 정상이다.
    for ok in [sst("0"), sst("abc"), format!(r#"<sst {SST_NS} count="999999999"><si><t>x</t></si></sst>"#)] {
        assert!(xlsx::read(&with_sst(&ok)).is_ok(), "{ok}");
    }
    // 태그 모양으로 숨기기: 앞선 속성 값 안의 이름·접두어 태그·값 안의 `>`·따옴표 없는 값.
    let hidden = [
        format!(r#"<sst {SST_NS} a="uniqueCount" uniqueCount="9999999999"><si><t>x</t></si></sst>"#),
        r#"<x:sst xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" uniqueCount='9999999999'><x:si><x:t>x</x:t></x:si></x:sst>"#.to_string(),
        format!(r#"<?xml version="1.0"?><!-- c --><sst {SST_NS} a=">" uniqueCount="9999999999"><si><t>x</t></si></sst>"#),
        format!(r#"<sst {SST_NS} uniqueCount=9999999999><si><t>x</t></si></sst>"#),
        // 주석·처리 명령 안의 가짜 태그(calamine 은 건너뛰고 진짜 태그의 선언을 쓴다).
        format!(r#"<!-- <sst uniqueCount="1"> --><sst {SST_NS} uniqueCount="9999999999"><si><t>x</t></si></sst>"#),
        format!(r#"<?p <sst uniqueCount="1">?><sst {SST_NS} uniqueCount="9999999999"><si><t>x</t></si></sst>"#),
    ];
    for h in hidden {
        assert!(xlsx::read(&with_sst(&h)).is_err(), "{h}");
    }
}

#[test]
fn edge_shared_strings_real_counts_pass_including_one_more_than_actual() {
    let body = |n: usize, declared: usize| {
        let mut s = format!(r#"<sst {SST_NS} count="{n}" uniqueCount="{declared}">"#);
        for i in 0..n {
            s.push_str(&format!("<si><t>s{i}</t></si>"));
        }
        s.push_str("</sst>");
        s
    };
    for declared in [50_000, 50_001] {
        let bytes = replace_part(&handmade(r#"<row r="1"><c r="A1" t="s"><v>49999</v></c></row>"#), "xl/sharedStrings.xml", &body(50_000, declared));
        assert_eq!(read_one(&bytes).cells[0].value, text("s49999"), "declared {declared}");
    }
}

#[test]
fn edge_hostile_cell_addresses_and_dimension_never_panic_out_of_read() {
    let hostile = ["A4294967297", "MWLQKWV1", "A999999999999999999999", "ZZZZZZZZZZZZZZZZZZZZ1"];
    let mut inputs: Vec<(String, Vec<u8>)> = hostile.iter().map(|a| (a.to_string(), handmade(&format!(r#"<row r="1"><c r="{a}"><v>42</v></c></row>"#)))).collect();
    let rev = format!(r#"<worksheet {NS}><dimension ref="B2:A1"/><sheetData/></worksheet>"#);
    inputs.push(("역순 dimension".into(), replace_part(&handmade(""), "xl/worksheets/sheet1.xml", &rev)));
    for (what, bytes) in &inputs {
        let result = std::panic::catch_unwind(|| xlsx::read(bytes));
        assert!(result.is_ok(), "{what}: 패닉이 read 밖으로 나왔다");
        // 검증 빌드(넘침 검사 켜짐)에서는 패닉을 오류로 바꾼 결과여야 한다. release 는 값이 감겨 읽히므로(보고서) 이 줄만 건너뛴다.
        if cfg!(debug_assertions) {
            assert!(result.unwrap().is_err(), "{what}");
        }
    }
    // 제품의 행·열 한도(MAX_ROW·MAX_COL)는 감기지 않는 주소에서 어느 빌드에서나 같게 선다.
    let one = |a: &str| xlsx::read(&handmade(&format!(r#"<row r="1"><c r="{a}"><v>1</v></c></row>"#)));
    assert_eq!(one("XFD1048576").unwrap().sheets[0].cells.len(), 1);
    assert!(one("A1048577").is_err());
    assert!(one("XFE1").is_err());
    assert!(one("A0").is_err());
}

#[test]
fn regression_w7_text_starting_with_equals_survives_the_mini_sheet_round_trip() {
    let rows = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>=1+1</t></is></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>=</t></is></c></row><row r="3"><c r="A3" t="inlineStr"><is><t>'x</t></is></c></row><row r="4"><c r="A4" t="inlineStr"><is><t>''</t></is></c></row><row r="5"><c r="A5"><f>1+1</f><v>2</v></c></row>"#;
    let original = read_one(&handmade(rows));
    let (spec, uncertain) = xlsx::to_sheet(&original).unwrap();
    assert_eq!(uncertain, 1);
    let cells = json_cells(&spec);
    assert_eq!(cells["A1"], "'=1+1");
    assert_eq!(cells["A2"], "'=");
    assert_eq!(cells["A3"], "''x");
    assert_eq!(cells["A4"], "'''");
    assert_eq!(cells["A5"], "=1+1");

    let back = read_one(&xlsx::write_sheet(&spec).unwrap());
    assert_eq!(&back.cells[..4], &original.cells[..4]);
    assert_eq!(back.cells[..4].iter().map(|c| &c.value).collect::<Vec<_>>(), [&text("=1+1"), &text("="), &text("'x"), &text("''")]);
    assert_eq!((back.cells[4].formula.as_deref(), back.cells[4].uncertain), (Some("1+1"), true));
    assert_eq!(back.uncertain_count(), 1);
}
