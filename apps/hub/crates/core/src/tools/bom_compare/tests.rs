//! BOM 비교(W5) 시험 — 원본 `tests/test_drawbom_bom.py`(옛 bom_compare selftest 의 GUI 무관 구획 [1]~[8]) 의 기대값을 옮겼다.
//! 시험 자료는 모두 지어낸 것(품번·품명·비고). 원본의 openpyxl 로 만든 .xlsx 는 `rust_xlsxwriter` 로 만든다.

use super::*;
use crate::excel_io::{read_grid, CellValue};
use calamine::{open_workbook, Data, Reader, Xlsx};
use rust_xlsxwriter::Workbook;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// 합성 서식 생성기 (옛 _build_grid / _write_grid_xlsx)
// ---------------------------------------------------------------------------
type Grid = Vec<Vec<String>>;
type Item = [&'static str; 10];

/// 일반 이름 + 지어낸 회사 열 이름 하나
fn cols() -> HeadCols {
    HeadCols::new(&[("가분류".into(), "asset".into())], None)
}

fn blank(ncols: usize) -> Vec<String> {
    vec![String::new(); ncols]
}

struct Cols {
    seq: usize,
    pn: usize,
    name: usize,
    desc: usize,
    asset: usize,
    material: usize,
    qty: usize,
    unit: usize,
    maker: usize,
    remark: usize,
}

const COLS: Cols = Cols { seq: 1, pn: 2, name: 4, desc: 7, asset: 11, material: 14, qty: 16, unit: 17, maker: 18, remark: 21 };

fn head_row(c: &Cols, ncols: usize) -> Vec<String> {
    let mut r = blank(ncols);
    for (i, t) in [
        (c.seq, "순서"), (c.pn, "P/N"), (c.name, "Part Name"), (c.desc, "Description"), (c.asset, "가분류"),
        (c.material, "재질/후처리"), (c.qty, "소요량"), (c.unit, "단위"), (c.maker, "메이커"), (c.remark, "비고"),
    ] {
        r[i] = t.to_string();
    }
    r
}

/// RptPDBOM 서식을 흉내 낸 격자. items 는 10-튜플 (seq, pn, name, desc, asset, material, qty, unit, maker, remark).
fn build_grid(header: &[(&str, &str)], items: &[Item], notes: Option<&str>, page_break_after: Option<usize>, cols: Option<&Cols>) -> Grid {
    let ncols = 24;
    let c = cols.unwrap_or(&COLS);
    let h = |k: &str| header.iter().find(|(kk, _)| *kk == k).map_or("", |(_, v)| *v).to_string();
    let mut grid: Grid = vec![blank(ncols); 4];
    let mut hr = blank(ncols);
    hr[1] = " 품 번:".into();
    hr[3] = h("품번");
    hr[5] = "품 명:".into();
    hr[6] = h("품명");
    hr[10] = "규 격:".into();
    if !h("규격").is_empty() {
        hr[11] = h("규격");
    }
    hr[19] = "날 짜/시 간:".into();
    hr[21] = h("날짜");
    grid.push(hr);
    grid.push(blank(ncols));
    grid.push(head_row(c, ncols));
    for (i, it) in items.iter().enumerate() {
        if page_break_after == Some(i) {
            grid.push(blank(ncols));
            let mut pg = blank(ncols);
            pg[9] = "page: 1".into();
            pg[12] = "/ 3".into();
            grid.push(pg);
            grid.push(blank(ncols));
            grid.push(head_row(c, ncols));
        }
        let mut r = blank(ncols);
        for (idx, v) in [c.seq, c.pn, c.name, c.desc, c.asset, c.material, c.qty, c.unit, c.maker, c.remark].iter().zip(it.iter()) {
            r[*idx] = v.to_string();
        }
        grid.push(r);
    }
    if let Some(n) = notes {
        grid.push(blank(ncols));
        let mut nrow = blank(ncols);
        nrow[1] = "비고".into();
        grid.push(nrow);
        let mut trow = blank(ncols);
        trow[1] = n.to_string();
        grid.push(trow);
        grid.push(blank(ncols));
        let mut pg = blank(ncols);
        pg[9] = "page: 3".into();
        pg[12] = "/ 3".into();
        grid.push(pg);
    }
    grid
}

fn tmpdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// 격자를 .xlsx 로 쓴다. sheets=[(시트이름, 격자)], merges=[(시트이름, 행, 열 시작, 열 끝)] (0부터).
fn write_grid_xlsx(path: &Path, sheets: &[(&str, &Grid)], merges: &[(&str, u32, u16, u16)]) {
    let mut wb = Workbook::new();
    for (title, grid) in sheets {
        let ws = wb.add_worksheet();
        ws.set_name(*title).unwrap();
        for (r, row) in grid.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                if !v.is_empty() {
                    ws.write_string(r as u32, c as u16, v).unwrap();
                }
            }
        }
        for (t, r, c0, c1) in merges {
            if t == title {
                let first = grid[*r as usize].get(*c0 as usize).cloned().unwrap_or_default();
                ws.merge_range(*r, *c0, *r, *c1, &first, &rust_xlsxwriter::Format::new()).unwrap();
            }
        }
    }
    wb.save(path).unwrap();
}

fn roundtrip(dir: &Path, fname: &str, sheets: &[(&str, &Grid)], merges: &[(&str, u32, u16, u16)]) -> (Parsed, String) {
    let path = dir.join(fname);
    write_grid_xlsx(&path, sheets, merges);
    let rr = read_grid(&path, &|c| row_has_bom_header(c, &cols()));
    if !rr.error.is_empty() {
        return (Parsed::default(), rr.error);
    }
    (parse_bom(&rr.grid, &cols()), String::new())
}

// 가짜 합성 데이터 -----------------------------------------------------------
const HDR_X: [(&str, &str); 4] = [("품번", "SYN-70-STD"), ("품명", "SYNTH STAGE"), ("규격", ""), ("날짜", "2026-09-12")];
const ITEMS_X: [Item; 3] = [
    ["1", "SYN-01(1)", "베이스", "BASE", "C.반제품", "SUS304", "1", "EA", "", ""],
    ["2", "SYN-02", "가이드", "GUIDE", "C.반제품", "AL6061", "2", "EA", "메이커A", "비고1"],
    ["3", "X-Y-0-ZZ-00001", "볼트", "BOLT M4", "F.원자재(구매품)", "", "4", "EA", "", ""],
];
const NOTES_X: &str = "합성 꼬리 비고";

const HEADER_V1: [(&str, &str); 4] = [("품번", "TST10-10-STD"), ("품명", "DEMO STAGE"), ("규격", ""), ("날짜", "2026-09-11")];
const ITEMS_V1: [Item; 5] = [
    ["1", "TSA10-10-01(1)", "베이스", "BASE", "C.반제품", "SUS304", "1", "EA", "", "Rev(1)"],
    ["2", "TST10-20-03(2)", "가이드", "GUIDE", "C.반제품", "AL6061", "2", "EA", "", ""],
    ["3", "TST10-20-07", "브라켓", "BRACKET", "C.반제품", "SUS303", "6", "EA", "메이커A", "8284.1"],
    ["4", "X-Y-0-ZZ-00001", "볼트", "BOLT M4", "F.원자재(구매품)", "", "4", "EA", "", "1234.56 KR"],
    ["5", "TST10-10-05(1)", "커버", "COVER", "C.반제품", "SUS304", "1", "EA", "", ""],
];
const NOTES_V1: &str = "가짜 비고 첫 줄\n가짜 비고 둘째 줄";

// ===========================================================================
// [1] 숫자·P/N
// ===========================================================================
#[test]
fn split_rev_cases() {
    assert_eq!(split_rev("ABC-01(1)"), ("ABC-01".into(), "1".into()));
    assert_eq!(split_rev(" ABC-01 "), ("ABC-01".into(), "".into()));
    assert_eq!(split_rev("A(1)(2)"), ("A(1)".into(), "2".into()));
}

// 원본 core/bom.py 머리글 상수(표 안의 글자) — 상수를 옮기다 틀리지 않게
#[test]
fn constants_match_original() {
    assert_eq!(COMPARE_FIELDS.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["rev", "name", "desc", "asset", "material", "qty", "unit", "maker", "remark"]);
    assert_eq!(STATUSES, ["추가", "삭제", "변경", "동일"]);
    assert_eq!(EXPORT_COLORS.header_fill, "FF262A31");
    assert_eq!(EXPORT_COLORS.changed_cell, "FFFFD966");
    assert_eq!(HEAD_COL_MAP.len(), 9);
}

// ===========================================================================
// [3] .xlsx 왕복 (read_grid + parse_bom)
// ===========================================================================
#[test]
fn simple_roundtrip() {
    // 원본: ReadGridXlsxTest.test_simple_roundtrip
    let d = tmpdir();
    let path = d.path().join("simple.xlsx");
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_string(5, 1, " 품 번:").unwrap();
    ws.write_string(5, 3, "TEST-STD").unwrap();
    ws.write_string(5, 5, "품 명:").unwrap();
    ws.write_string(5, 6, "테스트 스테이지").unwrap();
    for (c, t) in [(1, "순서"), (2, "P/N"), (4, "Part Name"), (7, "Description"), (11, "가분류"), (14, "재질/후처리"), (16, "소요량"), (17, "단위"), (18, "메이커"), (21, "비고")] {
        ws.write_string(6, c, t).unwrap();
    }
    ws.write_number(7, 1, 1.0).unwrap();
    ws.write_string(7, 2, "ABC-01(1)").unwrap();
    ws.write_string(7, 4, "파트A").unwrap();
    ws.write_number(7, 16, 3.0).unwrap();
    ws.write_string(7, 17, "EA").unwrap();
    wb.save(&path).unwrap();
    let rr = read_grid(&path, &|c| row_has_bom_header(c, &cols()));
    assert_eq!(rr.error, "");
    let pb = parse_bom(&rr.grid, &cols());
    assert_eq!(pb.header.pn, "TEST-STD");
    assert_eq!(pb.header.name, "테스트 스테이지");
    assert_eq!(pb.items.len(), 1);
    assert_eq!((pb.items[0].base.as_str(), pb.items[0].rev.as_str()), ("ABC-01", "1"));
    assert_eq!(pb.items[0].qty, "3");
}

fn assert_bom(pb: &Parsed, err: &str) {
    assert_eq!(err, "");
    assert!(pb.warnings.is_empty(), "{:?}", pb.warnings);
    let its = &pb.items;
    assert_eq!(its.len(), 3);
    assert_eq!(pb.header.pn, "SYN-70-STD");
    assert_eq!(pb.header.name, "SYNTH STAGE");
    assert_eq!((its[0].base.as_str(), its[0].rev.as_str()), ("SYN-01", "1"));
    assert_eq!((its[1].maker.as_str(), its[1].remark.as_str()), ("메이커A", "비고1"));
    assert_eq!((its[2].pn.as_str(), its[2].qty.as_str()), ("X-Y-0-ZZ-00001", "4"));
    assert_eq!(pb.notes, NOTES_X);
}

fn cover() -> Grid {
    let mut g: Grid = vec![vec!["표지".into()], vec!["항목".into(), "값".into()]];
    g.extend((0..80).map(|i| vec![format!("채움 {i}"), i.to_string()]));
    g
}

// 원본: FormatVariantTest — 시트가 여럿이면 머리글이 있는 시트를 고른다
#[test]
fn format_variants() {
    let d = tmpdir();
    let grid_x = build_grid(&HDR_X, &ITEMS_X, Some(NOTES_X), None, None);
    let cv = cover();
    let (pb, e) = roundtrip(d.path(), "one.xlsx", &[("BOM", &grid_x)], &[]);
    assert_bom(&pb, &e);
    let (pb, e) = roundtrip(d.path(), "multi.xlsx", &[("표지", &cv), ("BOM", &grid_x)], &[]);
    assert_bom(&pb, &e);
    let (pb, e) = roundtrip(d.path(), "multi3.xlsx", &[("표지", &cv), ("중간", &cv), ("BOM", &grid_x)], &[]);
    assert_bom(&pb, &e);
    // 머리글이 아래로 밀림
    let mut low: Grid = (0..20).map(|_| blank(24)).collect();
    low.extend(grid_x.iter().cloned());
    let (pb, e) = roundtrip(d.path(), "low.xlsx", &[("BOM", &low)], &[]);
    assert_bom(&pb, &e);
    // 줄 사이 빈 줄
    let mut gap: Grid = vec![];
    for r in &grid_x {
        gap.push(r.clone());
        gap.extend((0..3).map(|_| blank(24)));
    }
    let (pb, e) = roundtrip(d.path(), "gap.xlsx", &[("BOM", &gap)], &[]);
    assert_bom(&pb, &e);
    // 열 순서 뒤섞기
    let perm = Cols { remark: 3, seq: 5, pn: 6, qty: 8, unit: 9, name: 12, desc: 13, material: 15, asset: 17, maker: 22 };
    let grid_perm = build_grid(&HDR_X, &ITEMS_X, Some(NOTES_X), None, Some(&perm));
    let (pb, e) = roundtrip(d.path(), "perm.xlsx", &[("BOM", &grid_perm)], &[]);
    assert_bom(&pb, &e);
}

#[test]
fn merged_cells() {
    // 원본: test_merged_cells — 머리글·품목 행의 열 묶음(E:G, H:K, P:Q, T:V, W:X)을 병합해도 읽힌다
    let d = tmpdir();
    let grid_x = build_grid(&HDR_X, &ITEMS_X, Some(NOTES_X), None, None);
    let mut merges: Vec<(&str, u32, u16, u16)> = vec![];
    for (ridx, row) in grid_x.iter().enumerate() {
        let cells: Vec<String> = row.iter().map(|c| c.trim().to_string()).collect();
        let is_item = crate::excel_io::try_float(&row[1]).is_some() && !row[2].trim().is_empty();
        if row_has_bom_header(&cells, &cols()) || is_item {
            for (c0, c1) in [(4u16, 6u16), (7, 10), (14, 15), (18, 20), (21, 23)] {
                merges.push(("BOM", ridx as u32, c0, c1));
            }
        }
    }
    let (pb, e) = roundtrip(d.path(), "merge.xlsx", &[("BOM", &grid_x)], &merges);
    assert_bom(&pb, &e);
}

#[test]
fn many_items() {
    // 원본: test_many_items — 600품목, 페이지 나눔 한 번, 같은 BOM 끼리 비교하면 전부 동일
    let d = tmpdir();
    let owned: Vec<[String; 10]> = (0..600)
        .map(|i| {
            [(i + 1).to_string(), format!("BIG-{:04}({})", i, i % 5), format!("부품{i}"), format!("DESC {i}"), "C.반제품".into(), "SUS304".into(),
             (i % 9 + 1).to_string(), "EA".into(), format!("메이커{}", i % 3), format!("비고 {i}")]
        })
        .collect();
    let items: Vec<Item> = owned.iter().map(|o| -> Item { std::array::from_fn(|k| &*Box::leak(o[k].clone().into_boxed_str())) }).collect();
    let g = build_grid(&HDR_X, &items, Some("대량 꼬리"), Some(300), None);
    let (pb, e) = roundtrip(d.path(), "big.xlsx", &[("BOM", &g)], &[]);
    assert_eq!(e, "");
    assert_eq!(pb.items.len(), 600);
    let last = pb.items.last().unwrap();
    assert_eq!((last.base.as_str(), last.rev.as_str()), ("BIG-0599", "4"));
    let res = compare_bom(&pb, &pb);
    assert_eq!(res.summary.same, 600);
    assert_eq!(res.rows.len(), 600);
}

// ===========================================================================
// [3-2] 반대 케이스 (parse 쪽)
// ===========================================================================
#[test]
fn bad_input_cases() {
    let d = tmpdir();
    let grid_x = build_grid(&HDR_X, &ITEMS_X, Some(NOTES_X), None, None);
    // 시트가 비어 있다 → 품목 0 + 경고 하나
    let empty: Grid = vec![];
    let (pb, e) = roundtrip(d.path(), "emptysheet.xlsx", &[("Sheet1", &empty)], &[]);
    assert_eq!(e, "");
    assert!(pb.items.is_empty());
    assert_eq!(pb.warnings.len(), 1);
    // P/N 열 제목이 다른 표 — 품목 0 + 경고, 품목 행을 꼬리 비고로 먹지 않음
    let nopn: Grid = grid_x.iter().map(|r| r.iter().map(|c| if c.trim() == "P/N" { "품번코드".to_string() } else { c.clone() }).collect()).collect();
    let (pb, e) = roundtrip(d.path(), "nopn.xlsx", &[("BOM", &nopn)], &[]);
    assert_eq!(e, "");
    assert!(pb.items.is_empty());
    assert_eq!(pb.warnings.len(), 1);
    assert_eq!(pb.notes, NOTES_X);
    // A == B
    let (same, _) = roundtrip(d.path(), "same.xlsx", &[("BOM", &grid_x)], &[]);
    let ss = compare_bom(&same, &same);
    let s = &ss.summary;
    assert_eq!((s.added, s.removed, s.changed, s.same), (0, 0, 0, 3));
    assert!(ss.rows.iter().all(|r| r.status == STATUS_SAME));
    assert!(s.notes_diff.is_none());
    assert!(s.header_diff.is_empty());
}

// ===========================================================================
// [5]·[6]·[6-1] parse_bom
// ===========================================================================
#[test]
fn parse_normal() {
    let pv1 = parse_bom(&build_grid(&HEADER_V1, &ITEMS_V1, Some(NOTES_V1), Some(2), None), &cols());
    assert_eq!(pv1.header.pn, "TST10-10-STD");
    assert_eq!(pv1.header.name, "DEMO STAGE");
    assert_eq!(pv1.header.spec, "");
    assert_eq!(pv1.items.len(), 5);
    assert_eq!((pv1.items[0].base.as_str(), pv1.items[0].rev.as_str()), ("TSA10-10-01", "1"));
    assert_eq!((pv1.items[2].base.as_str(), pv1.items[2].rev.as_str()), ("TST10-20-07", ""));
    assert_eq!(pv1.notes, NOTES_V1);
    assert!(pv1.warnings.is_empty());
    assert!(pv1.items[0].row > 0);
}

#[test]
fn parse_abnormal() {
    assert!(parse_bom(&[], &cols()).items.is_empty());
    let nh = parse_bom(&[vec!["아무거나".into(), "".into()], vec!["".into(), "값".into()]], &cols());
    assert!(nh.items.is_empty());
    assert_eq!(nh.warnings.len(), 1);
}

#[test]
fn notes_rules() {
    let a = parse_bom(&build_grid(&HEADER_V1, &ITEMS_V1, Some(""), Some(2), None), &cols());
    assert_eq!(a.notes, "");
    let mut g_b = build_grid(&HEADER_V1, &ITEMS_V1, Some(""), Some(2), None);
    for row in g_b.iter_mut() {
        for v in row.iter_mut() {
            if v.trim() == "page: 3" {
                *v = "page: 4".into();
            }
        }
    }
    let b = parse_bom(&g_b, &cols());
    assert_eq!(b.notes, "");
    assert!(compare_bom(&a, &b).summary.notes_diff.is_none());

    let mut g = build_grid(&HEADER_V1, &ITEMS_V1, None, Some(2), None);
    g.push(blank(24));
    let mut r = blank(24);
    r[1] = "비고".into();
    g.push(r);
    for t in ["첫째 줄 비고", "둘째 줄 비고"] {
        let mut r = blank(24);
        r[1] = t.into();
        g.push(r);
    }
    g.push(blank(24));
    let mut r = blank(24);
    r[9] = "page: 3".into();
    r[12] = "/ 3".into();
    g.push(r);
    assert_eq!(parse_bom(&g, &cols()).notes, "첫째 줄 비고\n둘째 줄 비고");

    let z = parse_bom(&build_grid(&HEADER_V1, &[], Some("품목 0개일 때도 비고는 읽힌다"), None, None), &cols());
    assert_eq!(z.items.len(), 0);
    assert_eq!(z.notes, "품목 0개일 때도 비고는 읽힌다");
}

// ===========================================================================
// [7] compare_bom
// ===========================================================================
const ITEMS_A: [Item; 9] = [
    ["1", "TSA10-10-01(1)", "베이스", "BASE", "C.반제품", "SUS304", "1", "EA", "", ""],
    ["2", "TST10-20-03(2)", "가이드", "GUIDE", "C.반제품", "AL6061", "2", "EA", "", ""],
    ["3", "TST10-20-07", "브라켓", "BRACKET", "C.반제품", "SUS303", "6", "EA", "메이커A", "8284.1"],
    ["4", "TST10-20-08", "브라켓2", "BRACKET2", "C.반제품", "SUS303", "3", "EA", "", ""],
    ["5", "X-Y-0-ZZ-00001", "볼트", "BOLT M4", "F.원자재(구매품)", "", "4", "EA", "", "1234.56 KR"],
    ["6", "TST10-10-05(1)", "커버", "COVER", "C.반제품", "SUS304", "1", "EA", "", ""],
    ["7", "TST10-20-09", "너트", "NUT", "C.반제품", "", "10", "EA", "", ""],
    ["8", "TST10-20-09", "너트", "NUT", "C.반제품", "", "5", "EA", "", ""],
    ["9", "TST10-20-11", "픽스처", "FIXTURE", "C.반제품", "", "1", "EA", " 메이커B", ""],
];
const ITEMS_B: [Item; 9] = [
    ["1", "TSA10-10-01(2)", "베이스", "BASE", "C.반제품", "SUS304", "1", "EA", "", ""], // rev 변경
    ["2", "TST10-20-07", "브라켓", "BRACKET", "C.반제품", "SUS303", "8", "EA", "메이커A", "8284.1"], // qty
    ["3", "TST10-20-03(2)", "가이드", "GUIDE", "C.반제품", "AL6061", "2", "EA", "", ""], // 순서만
    ["4", "TST10-20-08", "브라켓2", "BRACKET2", "C.반제품", "SUS304", "3", "EA", "", ""], // 재질
    ["5", "X-Y-0-ZZ-00001", "볼트", "BOLT M4", "F.원자재(구매품)", "", "4", "EA", "", "HS 1234.50"], // 비고
    ["6", "TST10-20-10", "와셔", "WASHER", "C.반제품", "", "2", "EA", "", ""], // 추가
    ["7", "TST10-20-09", "너트", "NUT", "C.반제품", "", "10", "EA", "", ""],
    ["8", "TST10-20-09", "너트", "NUT", "C.반제품", "", "5", "EA", "", ""],
    ["9", "TST10-20-11", "픽스처", "FIXTURE", "C.반제품", "", "1", "EA", "메이커B ", ""], // 공백만
];

fn compare_fixture() -> (Parsed, Parsed, CompareResult) {
    let header_b = [("품번", "TST10-10-STD"), ("품명", "DEMO STAGE"), ("규격", "STD-1"), ("날짜", "2026-09-12")];
    let pa = parse_bom(&build_grid(&HEADER_V1, &ITEMS_A, Some(NOTES_V1), None, None), &cols());
    let pb = parse_bom(&build_grid(&header_b, &ITEMS_B, Some("다른 비고 텍스트"), None, None), &cols());
    let res = compare_bom(&pa, &pb);
    (pa, pb, res)
}

#[test]
fn compare_matches_original() {
    let (_pa, _pb, res) = compare_fixture();
    let s = &res.summary;
    assert_eq!((s.added, s.removed, s.changed, s.same), (1, 1, 4, 4));
    assert_eq!(res.rows.len(), 10);
    let by = |base: &str| -> Vec<&Record> { res.rows.iter().filter(|r| r.base == base).collect() };
    assert_eq!(by("TSA10-10-01")[0].status, STATUS_CHG);
    assert_eq!(by("TSA10-10-01")[0].changed, ["rev"]);
    assert_eq!(by("TST10-20-07")[0].changed, ["qty"]);
    assert_eq!(by("TST10-20-08")[0].changed, ["material"]);
    assert_eq!(by("X-Y-0-ZZ-00001")[0].changed, ["remark"]);
    assert_eq!(by("TST10-20-03")[0].status, STATUS_SAME);
    assert_eq!(by("TST10-20-11")[0].status, STATUS_SAME);
    assert_eq!(by("TST10-20-09").len(), 2);
    assert!(by("TST10-20-09").iter().all(|r| r.status == STATUS_SAME));
    assert!(s.warnings.iter().any(|w| w.contains("중복 P/N")));
    assert_eq!(by("TST10-10-05")[0].status, STATUS_DEL);
    assert_eq!(
        res.rows.iter().map(|r| r.base.as_str()).collect::<Vec<_>>(),
        ["TSA10-10-01", "TST10-20-07", "TST10-20-03", "TST10-20-08", "X-Y-0-ZZ-00001", "TST10-10-05", "TST10-20-10", "TST10-20-09", "TST10-20-09", "TST10-20-11"]
    );
    assert!(s.header_diff.iter().any(|d| d.key == "규격"));
    assert!(!s.header_diff.iter().any(|d| d.key == "날짜"));
    assert!(s.notes_diff.is_some());
}

fn all_fields() -> Vec<String> {
    COMPARE_FIELDS.iter().map(|(k, _)| k.to_string()).collect()
}

#[test]
fn qty_float_tolerance() {
    // 원본: test_qty_float_tolerance — "3" 과 "3.0" 은 같은 수량(원본 dict 에는 fields 가 없어 모든 필드가 공통)
    let item = |q: &str| BomItem { base: "Q".into(), seq: "1".into(), row: 1, qty: q.into(), ..Default::default() };
    let a = Parsed { items: vec![item("3")], fields: all_fields(), ..Default::default() };
    let b = Parsed { items: vec![item("3.0")], fields: all_fields(), ..Default::default() };
    assert_eq!(compare_bom(&a, &b).rows[0].status, STATUS_SAME);
}

#[test]
fn compare_empty() {
    let er = compare_bom(&parse_bom(&[], &cols()), &parse_bom(&[vec!["x".into()]], &cols()));
    assert!(er.rows.is_empty());
    assert_eq!(er.summary.added, 0);
    assert_eq!(er.summary.warnings.len(), 2);
}

// ===========================================================================
// 붙여넣기 글 읽기(csv) — 원본 parse_bom_text 가 쓰는 파이썬 csv 모듈과 같은 읽기
// ===========================================================================
fn rows(text: &str) -> Vec<Vec<String>> {
    csv_tab_rows(text).unwrap()
}

#[test]
fn csv_matches_python_reader() {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(rows(""), Vec::<Vec<String>>::new());
    assert_eq!(rows("a\tb\nc"), [v(&["a", "b"]), v(&["c"])]);
    assert_eq!(rows("a\tb\r\nc\td\r\n"), [v(&["a", "b"]), v(&["c", "d"])]);
    assert_eq!(rows("a\n\nb"), [v(&["a"]), v(&[]), v(&["b"])]);
    assert_eq!(rows("a\rb"), [v(&["a"]), v(&["b"])]);
    assert_eq!(rows("\"x\ny\"\tz"), [v(&["x\ny", "z"])]); // 따옴표 안 줄바꿈은 한 칸
    assert_eq!(rows("\"a\"\"b\"\tc"), [v(&["a\"b", "c"])]);
    assert_eq!(rows("a\"b\tc"), [v(&["a\"b", "c"])]); // 칸 가운데 따옴표는 글자
    assert_eq!(rows("\"abc\"def\tx"), [v(&["abcdef", "x"])]); // 닫는 따옴표 뒤 글자는 이어 붙임
    assert_eq!(rows("\"열린 따옴표\n뒤 줄\tx"), [v(&["열린 따옴표\n뒤 줄\tx"])]); // 닫히지 않으면 뒤 줄을 삼킴(탭도 칸 안으로)
    assert_eq!(rows("a\t\t"), [v(&["a", "", ""])]);
    assert!(csv_tab_rows(&"x".repeat(CSV_FIELD_LIMIT + 1)).is_err());
    assert!(csv_tab_rows(&"x".repeat(CSV_FIELD_LIMIT)).is_ok());
}

#[test]
fn parse_text_reports_csv_error() {
    let p = parse_bom_text(&"x".repeat(CSV_FIELD_LIMIT + 1), &cols());
    assert!(p.items.is_empty());
    assert_eq!(p.warnings, ["붙여넣은 표를 읽지 못했습니다 — 칸 안 따옴표를 확인하세요"]);
}

// ===========================================================================
// 엑셀 내보내기 (원본 ExportXlsxTest) — 값은 calamine 으로, 서식은 python_roundtrip(openpyxl) 로 본다
// ===========================================================================
fn read_sheet(path: &Path, name: &str) -> Vec<Vec<Data>> {
    let mut wb: Xlsx<_> = open_workbook(path).unwrap();
    let range = wb.worksheet_range(name).unwrap();
    range.rows().map(|r| r.to_vec()).collect()
}

fn txt(d: &Data) -> String {
    match d {
        Data::String(s) => s.clone(),
        Data::Empty => String::new(),
        other => other.to_string(),
    }
}

#[test]
fn export_cells() {
    let (pa, pb, res) = compare_fixture();
    let d = tmpdir();
    let out = d.path().join("out.xlsx");
    export_xlsx(&pa, &pb, &res, &out, "A.xls", "B.xlsx").unwrap();
    assert!(!d.path().join("out.xlsx.tmp").exists());
    let ws1 = read_sheet(&out, "비교");
    assert_eq!(ws1.len(), res.rows.len() + 1);
    assert_eq!(txt(&ws1[1][0]), res.rows[0].status);
    let head: Vec<String> = ws1[0].iter().map(txt).collect();
    assert_eq!(head[..6], ["상태", "P/N", "A 순서", "B 순서", "Rev A", "Rev B"]);
    assert_eq!(head.last().unwrap(), "바뀐 항목");
    assert_eq!(head.len(), 23);
    let col = |t: &str| head.iter().position(|h| h == t).unwrap();
    // 순서·소요량은 숫자 칸, Rev 는 글자 칸
    assert!(matches!(ws1[1][col("A 순서")], Data::Float(_) | Data::Int(_)));
    let qi = res.rows.iter().position(|r| r.base == "TST10-20-07").unwrap();
    assert!(matches!(ws1[1 + qi][col("소요량 A")], Data::Float(_) | Data::Int(_)));
    match &ws1[1 + qi][col("소요량 B")] {
        Data::Int(8) => {}
        Data::Float(f) => assert_eq!(*f, 8.0),
        other => panic!("{other:?}"),
    }
    let di = res.rows.iter().position(|r| r.status == STATUS_DEL).unwrap();
    assert!(matches!(ws1[1 + di][col("B 순서")], Data::Empty));
    let chg = res.rows.iter().position(|r| r.status == STATUS_CHG).unwrap();
    assert!(matches!(ws1[1 + chg][col("Rev A")], Data::String(_)));
    assert_eq!(txt(&ws1[1 + chg][23 - 1]), "Rev");
    // 요약 시트
    let ws2 = read_sheet(&out, "요약");
    assert!(ws2.iter().any(|r| txt(&r[0]) == "추가"));
    assert_eq!((txt(&ws2[0][0]), txt(&ws2[0][1])), ("파일 A".into(), "A.xls".into()));
    let add = ws2.iter().find(|r| txt(&r[0]) == "추가").unwrap();
    assert_eq!(txt(&add[1]), "1");
    assert!(ws2.iter().any(|r| txt(&r[0]) == "머리 정보 차이"));
    assert!(ws2.iter().any(|r| txt(&r[0]) == "꼬리 비고 차이"));
    assert!(ws2.iter().any(|r| txt(&r[0]) == "경고" || res.summary.warnings.is_empty()));
}

#[test]
fn export_error_as_value() {
    let (pa, pb, res) = compare_fixture();
    let d = tmpdir();
    let bad: PathBuf = d.path().join("없는폴더").join("o.xlsx");
    assert!(export_xlsx(&pa, &pb, &res, &bad, "", "").is_err());
    assert!(!d.path().join("없는폴더").join("o.xlsx.tmp").exists());
    // openpyxl 이 거부하는 제어 문자 — 오류 값
    let mut bad_a = pa.clone();
    bad_a.header.pn = "x\u{1}y".into();
    let r = export_xlsx(&bad_a, &pb, &res, &d.path().join("c.xlsx"), "", "");
    assert!(r.unwrap_err().starts_with("IllegalCharacterError"));
}

// ===========================================================================
// 화면 글(view) — 원본 tests/test_drawbom_tab_bom_compare.py 의 순수 함수 구획
// ===========================================================================
#[test]
fn view_texts() {
    let (pa, _pb, res) = compare_fixture();
    // 상태 필터
    let all = filter_rows(&res.rows, "전체");
    assert_eq!(all.len(), 10);
    let diff = filter_rows(&res.rows, "차이만");
    assert_eq!(diff.len(), 6);
    assert!(diff.iter().all(|i| res.rows[*i].status != STATUS_SAME));
    assert!(filter_rows(&res.rows, STATUS_DEL).iter().all(|i| res.rows[*i].status == STATUS_DEL));
    assert_eq!(filter_rows(&res.rows, STATUS_CHG).len(), 4);
    // 행 값 — 바뀐 Rev·소요량은 "A → B"
    let first = row_values(&res.rows[0]);
    assert_eq!(first, ["변경", "1", "1", "TSA10-10-01", "1 → 2", "베이스", "BASE", "1", "Rev"]);
    let qty = row_values(&res.rows[1]);
    assert_eq!(qty[7], "6 → 8");
    let del = row_values(res.rows.iter().find(|r| r.status == STATUS_DEL).unwrap());
    assert_eq!(del[2], ""); // 삭제 행은 B 순서가 비어 있다
    assert_eq!(del[4], "1"); // rev_b 없으면 rev_a
    assert_eq!(summary_text(&res.summary), "추가 1 · 삭제 1 · 변경 4 · 동일 4  |  머리정보 차이: 규격  |  꼬리 비고 다름");
    assert!(warn_text(&res.summary).starts_with("경고 1건 — 중복 P/N"));
    assert_eq!(warn_text(&Summary::default()), "");
    assert_eq!(info_text(&pa), "9품목 읽음");
    let mut w = pa.clone();
    w.warnings.push("x".into());
    assert_eq!(info_text(&w), "9품목 읽음  [경고 1건]");
}

#[test]
fn num_or_str_cells() {
    // 순서 칸에 쓰는 값 — 빈 값은 빈 칸, 숫자는 숫자
    assert_eq!(crate::excel_io::num_or_str(Some("8")), CellValue::Int(8));
    assert_eq!(crate::excel_io::num_or_str(None), CellValue::Empty);
}

// 원본: tests/test_drawbom_tab_bom_compare.py PureTest.test_compare_and_helpers (표 위젯 없이 보는 구획)
#[test]
fn tab_pure_helpers() {
    let hdr_b = [("품번", "TST10-10-STD"), ("품명", "DEMO STAGE B"), ("규격", ""), ("날짜", "2026-09-11")];
    let items_b: [Item; 5] = [
        ITEMS_V1[0],
        ["2", "TST10-20-03(3)", "가이드", "GUIDE", "C.반제품", "AL6061", "2", "EA", "", ""],
        ["3", "TST10-20-07", "브라켓", "BRACKET", "C.반제품", "SUS303", "8", "EA", "메이커A", "8284.1"],
        ITEMS_V1[3],
        ["5", "TST10-30-01", "새부품", "NEW PART", "C.반제품", "AL6061", "1", "EA", "", ""],
    ];
    let a = parse_bom(&build_grid(&HEADER_V1, &ITEMS_V1, Some(NOTES_V1), None, None), &cols());
    let b = parse_bom(&build_grid(&hdr_b, &items_b, Some("바뀐 가짜 비고"), None, None), &cols());
    let res = compare_bom(&a, &b);
    let s = &res.summary;
    assert_eq!((s.added, s.removed, s.changed, s.same), (1, 1, 2, 2));
    let rows = &res.rows;
    assert_eq!(filter_rows(rows, "전체").len(), 6);
    assert_eq!(filter_rows(rows, "차이만").len(), 4);
    assert_eq!(filter_rows(rows, STATUS_ADD).len(), 1);
    assert_eq!(filter_rows(rows, STATUS_CHG).len(), 2);
    let chg = rows.iter().find(|r| r.base == "TST10-20-07").unwrap();
    let vals = row_values(chg);
    assert_eq!(vals[0], "변경");
    assert_eq!(vals[7], "6 → 8"); // 바뀐 소요량은 A → B (규격 칸이 Part Name 뒤에 끼어 한 칸 밀림 — 1.46.0)
    assert_eq!(vals[8], "소요량");
    let rev = rows.iter().find(|r| r.base == "TST10-20-03").unwrap();
    assert_eq!(row_values(rev)[4], "2 → 3");
    let same = rows.iter().find(|r| r.status == STATUS_SAME).unwrap();
    assert_eq!(row_values(same)[8], "");
    let txt = summary_text(s);
    assert!(txt.contains("추가 1 · 삭제 1 · 변경 2 · 동일 2"));
    assert!(txt.contains("머리정보 차이: 품명"));
    assert!(txt.contains("꼬리 비고 다름"));
    assert_eq!(warn_text(&Summary::default()), "");
    let two = Summary { warnings: vec!["x".into(), "y".into()], ..Default::default() };
    assert!(warn_text(&two).starts_with("경고 2건"));
}

// ===========================================================================
// 규격 칸 — 원본 tests/test_drawbom_v1460_spec_col.py (DrawBOM 1.46.0 `9cdcfb2`, 사용자 2026-12-10). 시험 BOM 은 모두 가짜.
// ===========================================================================
fn spec_rows(items_b: &[Item]) -> Vec<Record> {
    let a = parse_bom(&build_grid(&HEADER_V1, &ITEMS_V1, None, None, None), &cols());
    let b = parse_bom(&build_grid(&HEADER_V1, items_b, None, None, None), &cols());
    compare_bom(&a, &b).rows
}

// 원본: test_golden_spec_column_after_part_name
#[test]
fn spec_column_after_part_name() {
    assert_eq!(TABLE_HEAD, ["상태", "A순서", "B순서", "P/N", "Rev", "Part Name", "규격", "소요량", "바뀐 항목"]);
    let rows = spec_rows(&ITEMS_V1);
    let rec = rows.iter().find(|r| r.base == "TST10-20-07").unwrap();
    let vals = row_values(rec);
    assert_eq!(vals.len(), TABLE_HEAD.len());
    assert_eq!(vals[6], ITEMS_V1[2][3]); // 같은 줄 = 규격 그대로
}

// 원본: test_regression_changed_spec_shows_arrow
#[test]
fn spec_changed_shows_arrow() {
    let old = ITEMS_V1[2];
    let mut items_b = ITEMS_V1;
    items_b[2] = [old[0], old[1], old[2], "BRACKET-L", old[4], old[5], old[6], old[7], old[8], old[9]];
    let rows = spec_rows(&items_b);
    let rec = rows.iter().find(|r| r.base == old[1]).unwrap();
    let vals = row_values(rec);
    assert_eq!(vals[0], STATUS_CHG);
    assert_eq!(vals[6], format!("{} → BRACKET-L", old[3]));
    assert!(vals[8].contains("Description"));
}

// 원본: test_edge_missing_spec_field_is_blank — 한쪽에만 있는 줄·규격이 비는 쪽은 '-' 로 맞춘다(바뀐 줄만)
#[test]
fn spec_missing_is_blank_and_dash_only_when_changed() {
    let rec = Record {
        status: STATUS_ADD.into(),
        base: "X-1".into(),
        changed: vec![],
        fields: vec![FieldPair { key: "name".into(), a: None, b: Some("볼트".into()) }],
        a_seq: None,
        b_seq: Some("1".into()),
        a_row: None,
        b_row: None,
        a: None,
        b: None,
    };
    let vals = row_values(&rec);
    assert_eq!(vals[6], "");
    assert_eq!(vals[7], "-"); // 소요량 칸 자리 그대로
    // 규격이 빈 쪽 → 있는 쪽으로 바뀐 줄은 '- → 새규격'(소요량·Rev 와 같은 규칙)
    let old = ITEMS_V1[2];
    let mut items_b = ITEMS_V1;
    items_b[2] = [old[0], old[1], old[2], "", old[4], old[5], old[6], old[7], old[8], old[9]];
    let rows = spec_rows(&items_b);
    let rec = rows.iter().find(|r| r.base == old[1]).unwrap();
    assert_eq!(row_values(rec)[6], format!("{} → -", old[3]));
}

// ---------------------------------------------------------------------------
// 회사 ERP 의 열 이름 파일(ERP열.json)
// ---------------------------------------------------------------------------
const ERP_PASTE: &str = "가순서\t가품번\t가품명\t가소요량(위)\t가소요량(아래)\t가분류\n1\tTEST-01\t판\t6\t4\t가종류";

#[test]
fn golden_erp_cols_file_reads_company_headers() {
    let d = tmpdir();
    let f = d.path().join("ERP열.json");
    std::fs::write(&f, "\u{feff}{\"가순서\": \"seq\", \" 가품번 \": \"pn\", \"가품명\": \"name\", \"가소요량(위)\": \"qty\", \"가소요량(아래)\": \"qty_denominator\", \"가분류\": \"asset\"}").unwrap();
    let c = HeadCols::load_from(&f, None).unwrap();
    let p = parse_bom_text(ERP_PASTE, &c);
    assert_eq!(p.warnings, Vec::<String>::new());
    let general = parse_bom_text("순서\tP/N\tPart Name\t소요량\n1\tTEST-01\t판\t1.5", &c);
    assert_eq!(p.items.len(), 1);
    assert_eq!((&p.items[0].pn, &p.items[0].name, &p.items[0].qty), (&general.items[0].pn, &general.items[0].name, &general.items[0].qty));
    assert_eq!(p.items[0].asset, "가종류");
    // 파일의 pn 열 이름은 P/N 처럼 그것 하나로 머리글 행
    let row = |v: &str| vec![v.to_string(), "비고".to_string()];
    assert!(is_item_head_row(&row("가품번"), &c) && is_item_head_row(&row("P/N"), &c));
    assert!(!is_item_head_row(&row("가품번"), &HeadCols::default()));
}

#[test]
fn regression_erp_cols_file_is_read_again_each_load() {
    let d = tmpdir();
    let f = d.path().join("ERP열.json");
    let c = HeadCols::load_from(&f, None).unwrap();
    let p = parse_bom_text(ERP_PASTE, &c);
    assert!(p.items.is_empty());
    assert!(p.warnings[0].contains("머리글") && p.warnings[0].contains(&f.display().to_string()), "{:?}", p.warnings);
    assert!(["\"seq\"", "\"pn\"", "\"qty\"", "\"qty_denominator\"", "순서 열(seq)은 꼭"].iter().all(|w| p.warnings[0].contains(w)), "{:?}", p.warnings);
    std::fs::write(&f, r#"{"가순서": "seq", "가품번": "pn", "가소요량(위)": "qty"}"#).unwrap();
    assert_eq!(parse_bom_text(ERP_PASTE, &HeadCols::load_from(&f, None).unwrap()).items.len(), 1);
}

/// 분류 열만 모르는 이름이고 분류 값만 다른 두 표
fn only_kind_unknown(kind: &str) -> String {
    format!("순서\tP/N\t소요량\t가분류\n1\tTEST-01\t2\t{kind}")
}

#[test]
fn regression_unknown_column_is_told_when_the_file_is_missing() {
    let d = tmpdir();
    let f = d.path().join("ERP열.json");
    let run = || {
        let c = HeadCols::load_from(&f, None).unwrap();
        compare_bom(&parse_bom_text(&only_kind_unknown("가종류"), &c), &parse_bom_text(&only_kind_unknown("나종류"), &c)).summary
    };
    let s = run();
    assert_eq!((s.changed, s.same), (0, 1));
    assert_eq!(s.warnings, [format!("{UNKNOWN_COLS}가분류 — 회사 ERP 열 이름은 {} 에 적으세요", f.display())]); // 두 표가 같으면 한 줄
    assert!(warn_text(&s).contains("가분류"));
    std::fs::write(&f, r#"{"가분류": "asset"}"#).unwrap();
    let s = run();
    assert_eq!((s.changed, s.same, s.warnings.len()), (1, 0, 0));
}

#[test]
fn edge_unknown_column_is_quiet_with_a_file_or_known_names() {
    let d = tmpdir();
    let f = d.path().join("ERP열.json");
    let general = "순서\tP/N\t\t소요량\t비고\n1\tTEST-01\t\t2\t";
    assert!(parse_bom_text(general, &HeadCols::load_from(&f, None).unwrap()).warnings.is_empty());
    std::fs::write(&f, "{}").unwrap();
    assert!(parse_bom_text(&only_kind_unknown("가종류"), &HeadCols::load_from(&f, None).unwrap()).warnings.is_empty());
}

#[test]
fn edge_erp_cols_file_broken_names_the_file_and_the_word() {
    let d = tmpdir();
    let f = d.path().join("ERP열.json");
    for (text, want) in [("{깨짐", "JSON"), ("[]", "모양"), (r#"{"가품번": "품번"}"#, "'가품번'"), (r#"{"가품번": 1}"#, "'가품번'"), (r#"{" ": "pn"}"#, "빈 열 이름")] {
        std::fs::write(&f, text).unwrap();
        let e = HeadCols::load_from(&f, None).unwrap_err();
        assert!(e.contains(&f.display().to_string()) && e.contains(want), "{text}: {e}");
    }
    std::fs::write(&f, "{}").unwrap();
    assert!(HeadCols::load_from(&f, None).is_ok());
}
