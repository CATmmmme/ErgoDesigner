//! BOM 비교(W5) 의 화면 명령(`bom_compare_*`) — 규칙은 `drawbom_core::tools::bom_compare`, 화면은 `web/js/tools/bom_compare.js`.
//! 이 도구는 상태가 없다: 화면이 A·B 읽은 결과(Parsed)를 들고 있다가(되돌리기·다시 그리기) 명령에 넘긴다. 규칙·글은 모두 core 가 만든다.
//! 오래 걸리는 명령(엑셀 저장)은 `#[tauri::command(async)]`.

use std::path::Path;

use drawbom_core::tools::bom_compare::{self as view, compare_bom, export_xlsx, parse_bom_text, CompareResult, HeadCols, Parsed, COMPARE_FIELDS, STATUS_FILTER};
use serde_json::{json, Value};
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

/// 클립보드의 글 — 비었거나 글이 아니면 `null`(화면이 '클립보드가 비어 있습니다' 를 보인다)
#[tauri::command(async)]
pub fn bom_compare_clipboard(app: AppHandle) -> Option<String> {
    app.clipboard().read_text().ok().filter(|t| !t.trim().is_empty())
}

/// 붙여넣은 글을 읽는다 → `{parsed, info, error}`. `info` = 한 줄 안내, `error` = 읽기 경고(줄바꿈으로 이음)
#[tauri::command(async)]
pub fn bom_compare_parse(text: String) -> Result<Value, String> {
    let parsed = parse_bom_text(&text, &HeadCols::load(None)?);
    Ok(json!({"info": view::info_text(&parsed), "error": parsed.warnings.join("\n"), "parsed": parsed}))
}

/// 화면 정의 — 거르기 항목·표 머리(`columns`, 1.46.0 부터 규격 포함)·비교 항목 이름. 화면이 한 번 부른다.
#[tauri::command(async)]
pub fn bom_compare_meta() -> Value {
    json!({"filters": STATUS_FILTER, "columns": view::TABLE_HEAD, "fields": COMPARE_FIELDS.iter().map(|(k, l)| json!([k, l])).collect::<Vec<_>>()})
}

/// A·B 를 비교한다 → `{result, summary, warn}`
#[tauri::command(async)]
pub fn bom_compare_compare(a: Parsed, b: Parsed) -> Value {
    let result = compare_bom(&a, &b);
    json!({"summary": view::summary_text(&result.summary), "warn": view::warn_text(&result.summary), "result": result})
}

/// 거른 표 줄 → `{rows:[{i, values, color}]}` — `i` 는 `result.rows` 번호
#[tauri::command(async)]
pub fn bom_compare_view(result: CompareResult, filter: String) -> Value {
    let rows: Vec<Value> = view::filter_rows(&result.rows, &filter)
        .into_iter()
        .map(|i| json!({"i": i, "values": view::row_values(&result.rows[i]), "color": view::row_status_color(&result.rows[i].status)}))
        .collect();
    json!({"rows": rows})
}

/// 엑셀로 저장 — 임시 파일에 쓰고 바꿔 끼운다. 실패하면 오류 글.
#[tauri::command(async)]
pub fn bom_compare_export(a: Parsed, b: Parsed, result: CompareResult, path: String) -> Result<String, String> {
    export_xlsx(&a, &b, &result, Path::new(&path), "A 붙여넣기", "B 붙여넣기")?;
    Ok(path)
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![bom_compare_clipboard, bom_compare_parse, bom_compare_meta, bom_compare_compare, bom_compare_view, bom_compare_export]
}
