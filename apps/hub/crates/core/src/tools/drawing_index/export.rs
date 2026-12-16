//! 엑셀 — 검색 통합문서(`도면위치검색.xlsx`). 원본: core/drawing_index.py L625-912 (`build_workbook`·`is_tool_workbook`·`save_workbook`).
//! 서식·수식은 원본 그대로, 목록 F 열(루트)·정보 루트 행도 같다. 시트 `검색`(보임) · `목록`(숨김) · `정보`(숨김).
//!
//! 원본은 openpyxl 로 만들었고 이 판은 rust_xlsxwriter 로 만든다. 열 너비는 원본이 XML 값을 그대로 썼으므로
//! 같은 값이 되게 픽셀(XML 너비×7)로 준다. 수식 결과는 못 채우므로 열 때 엑셀이 한 번 다 계산한다(`fullCalcOnLoad`, rust_xlsxwriter 기본).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use rust_xlsxwriter::{Color, ConditionalFormatFormula, DocProperties, Format, FormatAlign, FormatBorder, Workbook, XlsxError};
use serde_json::Value;

use super::{clamp_max_results, drive_unc, link_for, win_path, Resolve, Row4, BACKUP_NAME_FMT, DEFAULT_MAX_RESULTS, WB_MARKER};
use crate::settings;

pub const S_SEARCH: &str = "검색";
pub const S_LIST: &str = "목록";
pub const S_INFO: &str = "정보";
/// 여러 품번 붙여넣기 검색 결과 시트(DrawBOM 1.45.0 `9b0f8c2`, 있을 때만 — `검색` 바로 뒤)
pub const S_FOUND: &str = "품번 검색";
pub const OPEN_TEXT: &str = "▶ 열기";
pub const MSG_EMPTY: &str = "검색어를 입력하세요.";
pub const MSG_NONE: &str = "일치하는 결과가 없습니다.";
const FONT: &str = "맑은 고딕";

fn rgb(hex: &str) -> Color {
    Color::RGB(u32::from_str_radix(hex, 16).unwrap_or(0))
}

fn font(color: &str, sz: f64, bold: bool) -> Format {
    let f = Format::new().set_font_name(FONT).set_font_size(sz).set_font_color(rgb(color));
    if bold {
        f.set_bold()
    } else {
        f
    }
}

fn px(xml_width: f64) -> u32 {
    (xml_width * 7.0).round() as u32
}

/// 통합문서 `정보` 시트에 쓰는 훑기 요약(원본 `meta`)
#[derive(Debug, Clone, Default)]
pub struct ExportMeta {
    pub created_at: String,
    pub root: String,
    pub excl_class: u64,
    pub excl_keyword: u64,
    pub denied: u64,
    pub scanned: u64,
    pub elapsed: f64,
    /// 루트마다 {root, ok, reason, rows}
    pub roots: Vec<Value>,
}

/// 여러 품번 결과 — (머리글, 줄들). 줄의 칸은 모두 글자로 쓴다(붙여 넣은 품번이 '=' 로 시작해도 수식이 아니다).
pub type Found<'a> = (&'a [String], &'a [Vec<String>]);

/// 검색 통합문서를 만든다. 반환: (통합문서, 링크 종류별 개수). `found` 가 있으면 `검색` 다음에 보이는 `품번 검색` 시트를 더한다(1.45.0).
pub fn build_workbook(rows: &[Row4], meta: &ExportMeta, max_results: i64, link_to_server: bool, resolve: Option<Resolve>, found: Option<Found>) -> Result<(Workbook, BTreeMap<String, u64>), XlsxError> {
    let cap = clamp_max_results(Some(&serde_json::json!(max_results)));
    let n = rows.len();
    let last = n + 1; // 목록의 마지막 데이터 행(머리글이 1행)

    // ---- 링크 — 드라이브마다 한 번만 묻는다
    let resolve: Option<Resolve> = if !link_to_server {
        None
    } else {
        Some(resolve.unwrap_or(&drive_unc))
    };
    let cache: RefCell<HashMap<String, Option<String>>> = RefCell::new(HashMap::new());
    let cached = |d: &str| -> Option<String> {
        if let Some(v) = cache.borrow().get(d) {
            return v.clone();
        }
        let v = resolve.and_then(|r| r(d));
        cache.borrow_mut().insert(d.to_string(), v.clone());
        v
    };
    let mut link_stats: BTreeMap<String, u64> = BTreeMap::new();
    let mut list_rows: Vec<(String, String, String, String)> = Vec::new();
    for row in rows {
        let disp = win_path(&row[2]);
        let root = if row[3].is_empty() { meta.root.clone() } else { win_path(&row[3]) };
        let (url, kind) = link_for(&disp, if resolve.is_some() { Some(&cached) } else { None });
        *link_stats.entry(kind).or_insert(0) += 1;
        list_rows.push((row[0].clone(), disp, url, root));
    }

    let mut wb = Workbook::new();

    // ---- 검색
    {
        let ws = wb.add_worksheet();
        ws.set_name(S_SEARCH)?;
        ws.set_tab_color(rgb("1F3864"));
        ws.set_screen_gridlines(false);
        for (col, w) in [(0u16, 36.625), (1, 11.625), (2, 116.625)] {
            ws.set_column_width_pixels(col, px(w))?;
        }
        ws.set_column_hidden(3)?; // k 번째 결과의 목록 행 번호
        for (r, h) in [(1u32, 33.95), (2, 16.5), (3, 20.1), (4, 20.1), (5, 20.1), (6, 15.95), (7, 15.95), (8, 24.0)] {
            ws.set_row_height(r - 1, h)?;
        }
        let title = font("FFFFFF", 18.0, true).set_background_color(rgb("1F3864")).set_pattern(rust_xlsxwriter::FormatPattern::Solid).set_align(FormatAlign::Left).set_align(FormatAlign::VerticalCenter).set_indent(1);
        ws.merge_range(0, 0, 0, 2, "제품명 검색기", &title)?;
        for (r, text) in [(2u32, "제품명 검색어"), (3, "경로 포함 단어 (선택)"), (4, "검색 결과 수")] {
            ws.write_string_with_format(r, 0, text, &font("1F3864", 11.0, true).set_align(FormatAlign::Right).set_align(FormatAlign::VerticalCenter))?;
        }
        let bd = |f: Format| f.set_border(FormatBorder::Thin).set_border_color(rgb("BF8F00"));
        let input = bd(font("0000FF", 11.0, true).set_background_color(rgb("FFF2CC")).set_pattern(rust_xlsxwriter::FormatPattern::Solid).set_align(FormatAlign::Left).set_align(FormatAlign::VerticalCenter));
        ws.write_blank(2, 1, &input)?;
        ws.write_blank(3, 1, &input)?;

        let l = |k: &str| format!("{S_LIST}!${k}$1:${k}${last}");
        let (col_a, col_b, col_c, col_e) = (l("A"), l("B"), l("C"), l("E"));
        let both_empty = r#"AND($B$3="",$B$4="")"#;
        let left_vc = |f: Format| f.set_align(FormatAlign::Left).set_align(FormatAlign::VerticalCenter);
        ws.write_formula_with_format(4, 1, format!("=IF({both_empty},0,{S_LIST}!$E${last})").as_str(), &left_vc(font("1F3864", 11.0, true)).set_num_format("#,##0\"건\""))?;
        ws.write_formula_with_format(
            4,
            2,
            format!("=IF($B$5>{cap},\"※ 결과가 \"&TEXT($B$5,\"#,##0\")&\"건입니다. 위 {}건만 보입니다 — 검색어를 좁히세요.\",\"\")", group(cap)).as_str(),
            &left_vc(font("C00000", 10.0, true)),
        )?;
        let note = font("808080", 10.0, false).set_align(FormatAlign::Left);
        ws.write_string_with_format(5, 0, "※ 노란 칸에 검색어를 입력하면 아래에 결과가 표시됩니다. (대소문자 구분 없음, 부분 일치)", &note)?;
        ws.write_string_with_format(6, 0, format!("※ B열의 '{OPEN_TEXT}'를 누르면 해당 폴더가 열립니다. 링크는 검색 결과를 따라 바뀝니다. (결과는 {}건까지 표시)", group(cap)).as_str(), &note)?;

        let head = |left: bool| {
            let f = font("FFFFFF", 11.0, true).set_background_color(rgb("2E5496")).set_pattern(rust_xlsxwriter::FormatPattern::Solid).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter);
            if left {
                f.set_border_left(FormatBorder::Thin).set_border_left_color(rgb("FFFFFF"))
            } else {
                f
            }
        };
        ws.write_string_with_format(7, 0, "제품명", &head(false))?;
        ws.write_string_with_format(7, 1, "이동", &head(true))?;
        ws.write_string_with_format(7, 2, "경로", &head(true))?;

        let (first, end) = (9u32, 8 + cap as u32);
        let a_font = font("000000", 10.0, false).set_align(FormatAlign::Left).set_align(FormatAlign::VerticalCenter).set_indent(1);
        let b_font = font("0563C1", 10.0, true).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter);
        let c_font = font("595959", 10.0, false).set_align(FormatAlign::Left).set_align(FormatAlign::VerticalCenter).set_indent(1);
        for k in 1..=cap {
            let r = 8 + k as u32; // 엑셀 행 번호
            let r0 = r - 1;
            ws.set_row_height(r0, 18.0)?;
            ws.write_formula(r0, 3, format!("=IF($B$5>={k},MATCH({k},{col_e},0),\"\")").as_str())?;
            let a = if k == 1 {
                format!("=IF($D{r}=\"\",IF({both_empty},\"{MSG_EMPTY}\",\"{MSG_NONE}\"),INDEX({col_a},$D{r}))")
            } else {
                format!("=IF($D{r}=\"\",\"\",INDEX({col_a},$D{r}))")
            };
            ws.write_formula_with_format(r0, 0, a.as_str(), &a_font)?;
            ws.write_formula_with_format(r0, 1, format!("=IF($D{r}=\"\",\"\",HYPERLINK(INDEX({col_c},$D{r}),\"{OPEN_TEXT}\"))").as_str(), &b_font)?;
            ws.write_formula_with_format(r0, 2, format!("=IF($D{r}=\"\",\"\",INDEX({col_b},$D{r}))").as_str(), &c_font)?;
        }
        // 결과가 있는 행만 칸선·채움.
        let g = rgb("D6DCE4");
        let cond = format!("$D{first}<>\"\"");
        let cf = |f: Format| ConditionalFormatFormula::new().set_rule(cond.as_str()).set_format(f);
        let side = |l: bool, r: bool| {
            let mut f = Format::new().set_border_top(FormatBorder::Thin).set_border_top_color(g).set_border_bottom(FormatBorder::Thin).set_border_bottom_color(g);
            if l {
                f = f.set_border_left(FormatBorder::Thin).set_border_left_color(g);
            }
            if r {
                f = f.set_border_right(FormatBorder::Thin).set_border_right_color(g);
            }
            f
        };
        ws.add_conditional_format(first - 1, 0, end - 1, 0, &cf(side(false, true)))?;
        ws.add_conditional_format(first - 1, 1, end - 1, 1, &cf(side(true, true).set_background_color(rgb("EAF1FA")).set_pattern(rust_xlsxwriter::FormatPattern::Solid)))?;
        ws.add_conditional_format(first - 1, 2, end - 1, 2, &cf(side(true, false)))?;
        ws.set_freeze_panes(8, 0)?;
        ws.set_selection(2, 1, 2, 1)?;
    }

    // ---- 품번 검색(1.45.0) — 여러 품번을 붙여 넣어 찾았을 때만. 원본 build_workbook 의 `found` 시트(머리 서식 = 원본 `head_fg`·`head_fill`)
    if let Some((head, found_rows)) = found {
        let fs = wb.add_worksheet();
        fs.set_name(S_FOUND)?;
        let head_fmt = font("FFFFFF", 11.0, true).set_background_color(rgb("2E5496")).set_pattern(rust_xlsxwriter::FormatPattern::Solid);
        for (c, t) in head.iter().enumerate() {
            fs.write_string_with_format(0, c as u16, t, &head_fmt)?;
        }
        for (r, line) in found_rows.iter().enumerate() {
            for (c, v) in line.iter().enumerate() {
                fs.write_string(r as u32 + 1, c as u16, v)?; // 글자로만 쓴다 — '=' 로 시작해도 수식이 되지 않는다
            }
        }
        fs.set_freeze_panes(1, 0)?;
        for (c, w) in [20.0, 36.0, 14.0, 90.0, 30.0].into_iter().enumerate() {
            fs.set_column_width_pixels(c as u16, px(w))?;
        }
    }

    // ---- 목록 (숨김) — A 제품명 · B 경로 · C 링크 · D 일치 · E 누적 · F 루트
    {
        let ls = wb.add_worksheet();
        ls.set_name(S_LIST)?;
        ls.set_hidden(true);
        ls.set_tab_color(rgb("8EA9DB"));
        let head = font("FFFFFF", 11.0, true).set_background_color(rgb("2E5496")).set_pattern(rust_xlsxwriter::FormatPattern::Solid).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter);
        for (c, t) in [(0u16, "제품명"), (1, "경로"), (2, "링크"), (3, "일치"), (5, "루트")] {
            ls.write_string_with_format(0, c, t, &head)?;
        }
        ls.write_number(0, 4, 0)?; // 누적의 출발점 — MATCH(k, E, 0) 가 기댄다
        ls.set_row_height(0, 24.0)?;
        let (q3, q4) = (format!("{S_SEARCH}!$B$3"), format!("{S_SEARCH}!$B$4"));
        for (i0, (name, disp, url, root)) in list_rows.iter().enumerate() {
            let i = i0 as u32 + 2; // 엑셀 행 번호
            let r0 = i - 1;
            ls.write_string(r0, 0, name)?;
            ls.write_string(r0, 1, disp)?;
            ls.write_string(r0, 2, url)?;
            ls.write_formula(
                r0,
                3,
                format!("=IF(AND({q3}=\"\",{q4}=\"\"),0,IF(AND(OR({q3}=\"\",ISNUMBER(SEARCH({q3},A{i}))),OR({q4}=\"\",ISNUMBER(SEARCH({q4},B{i})))),1,0))").as_str(),
            )?;
            ls.write_formula(r0, 4, format!("=E{}+D{i}", i - 1).as_str())?;
            ls.write_string(r0, 5, root)?;
        }
        ls.autofilter(0, 0, (last.max(1) - 1) as u32, 1)?;
        ls.set_freeze_panes(1, 0)?;
        for (c, w) in [(0u16, 34.0), (1, 110.0), (5, 50.0)] {
            ls.set_column_width_pixels(c, px(w))?;
        }
        for c in [2u16, 3, 4] {
            ls.set_column_hidden(c)?;
        }
    }

    // ---- 정보 (숨김)
    {
        let info = wb.add_worksheet();
        info.set_name(S_INFO)?;
        info.set_hidden(true);
        let bold = Format::new().set_font_name(FONT).set_bold();
        info.write_string_with_format(0, 0, "항목", &bold)?;
        info.write_string_with_format(0, 1, "값", &bold)?;
        let ls = |k: &str| link_stats.get(k).copied().unwrap_or(0);
        enum V {
            S(String),
            N(f64),
        }
        let mut lines: Vec<(String, V)> = vec![
            ("만든 시각".into(), V::S(meta.created_at.clone())),
            ("대상 루트".into(), V::S(meta.root.clone())),
            ("행 수".into(), V::N(n as f64)),
            ("뺀 개수 — 정확히 일치".into(), V::N(meta.excl_class as f64)),
            ("뺀 개수 — 단어 포함".into(), V::N(meta.excl_keyword as f64)),
            ("뺀 개수 — 접근 거부".into(), V::N(meta.denied as f64)),
            ("훑은 폴더 수".into(), V::N(meta.scanned as f64)),
            ("걸린 시간(초)".into(), V::N(meta.elapsed)),
            ("결과 행 상한".into(), V::N(cap as f64)),
            ("링크 — 서버 주소".into(), V::N(ls("server") as f64)),
            ("링크 — 드라이브 경로".into(), V::N(ls("drive") as f64)),
            ("링크 — 255자 넘어 공백 그대로".into(), V::N((ls("server_short") + ls("drive_short")) as f64)),
            ("링크 — 255자 넘어 윗 폴더로".into(), V::N((ls("parent") + ls("too_long")) as f64)),
            ("도구 표식".into(), V::S(WB_MARKER.into())),
        ];
        // 여러 루트 — 루트마다 한 줄(훑음: 행 수 / 건너뜀: 사유).
        for (j, rm) in meta.roots.iter().enumerate() {
            let state = if rm.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                format!("훑음 — {}행", rm.get("rows").and_then(|v| v.as_u64()).unwrap_or(0))
            } else {
                format!("건너뜀 — {}", rm.get("reason").and_then(|v| v.as_str()).unwrap_or(""))
            };
            lines.push((format!("루트 {}", j + 1), V::S(format!("{}  ({state})", rm.get("root").and_then(|v| v.as_str()).unwrap_or("")))));
        }
        for (i, (k, v)) in lines.iter().enumerate() {
            let r = i as u32 + 1;
            info.write_string(r, 0, k)?;
            match v {
                V::S(s) => info.write_string(r, 1, s)?,
                V::N(x) => info.write_number(r, 1, *x)?,
            };
        }
        info.set_column_width_pixels(0, px(30.0))?;
        info.set_column_width_pixels(1, px(60.0))?;
    }

    let props = DocProperties::new().set_keywords(WB_MARKER).set_title("도면 검색").set_author("ErgoHub 도면 검색");
    wb.set_properties(&props);
    Ok((wb, link_stats))
}

/// 천 단위 쉼표(`format(cap, ",")`)
fn group(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 이 도구가 만든 통합문서인가 — 문서 속성(docProps/core.xml)의 표식. 못 읽으면 false(= 손작업 취급, 사본을 남기는 쪽이 안전).
pub fn is_tool_workbook(path: &Path) -> bool {
    let Ok(f) = fs::File::open(path) else { return false };
    let Ok(mut z) = zip::ZipArchive::new(f) else { return false };
    let Ok(mut e) = z.by_name("docProps/core.xml") else { return false };
    let mut buf = Vec::new();
    if e.read_to_end(&mut buf).is_err() {
        return false;
    }
    String::from_utf8_lossy(&buf).contains(WB_MARKER)
}

pub fn locked_msg(out: &Path) -> String {
    format!("저장 실패 — 엑셀에서 파일을 열어두었다면 닫고 다시 시도하세요.\n{}", out.display())
}

/// 검색용 파일 하나에 덮어쓴다. 돌려주는 값 = 손작업 사본 경로(없으면 None).
/// 엑셀이 열고 있으면(쓰기 막힘) 사본을 만들기 **전에** 알아채 Err. 그 자리 파일이 이 도구 것이 아니면 처음 한 번
/// `도면위치검색_손작업_<날짜시각>.xlsx` 사본을 남기고 덮는다.
pub fn save_workbook(wb: &mut Workbook, out: &Path, now: Option<chrono::NaiveDateTime>) -> Result<Option<PathBuf>, String> {
    let mut backup = None;
    if out.exists() {
        if let Err(e) = fs::OpenOptions::new().read(true).write(true).open(out) {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                return Err(locked_msg(out));
            }
        }
        if !is_tool_workbook(out) {
            let stamp = now.unwrap_or_else(|| chrono::Local::now().naive_local()).format("%Y%m%d_%H%M%S").to_string();
            let b = out.with_file_name(BACKUP_NAME_FMT.replace("{}", &stamp));
            fs::copy(out, &b).map_err(|e| format!("사본을 남기지 못했습니다: {e}"))?;
            backup = Some(b);
        }
    }
    let bytes = wb.save_to_buffer().map_err(|e| format!("엑셀을 만들지 못했습니다: {e}"))?;
    let tmp = out.with_file_name(format!("{}.tmp", out.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()));
    fs::write(&tmp, &bytes).map_err(|e| format!("저장하지 못했습니다: {e}"))?;
    match settings::replace_retry(&tmp, out, None) {
        Ok(()) => Ok(backup),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                Err(locked_msg(out))
            } else {
                Err(format!("저장하지 못했습니다: {e}"))
            }
        }
    }
}

/// 한 번에 — 통합문서를 만들어 저장한다(훑기는 [`super::search::scan`] 이 먼저).
pub fn export_rows(rows: &[Row4], meta: &ExportMeta, rules_max: Option<i64>, link_to_server: bool, out: &Path, resolve: Option<Resolve>, found: Option<Found>) -> Result<(Option<PathBuf>, BTreeMap<String, u64>), String> {
    let (mut wb, stats) = build_workbook(rows, meta, rules_max.unwrap_or(DEFAULT_MAX_RESULTS), link_to_server, resolve, found).map_err(|e| format!("엑셀을 만들지 못했습니다: {e}"))?;
    let backup = save_workbook(&mut wb, out, None)?;
    Ok((backup, stats))
}
