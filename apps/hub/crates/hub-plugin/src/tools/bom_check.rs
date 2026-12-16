//! BOM 검사(W6) 의 화면 명령(`bom_check_*`) — 규칙은 `drawbom_core::tools::bom_check`, 화면은 `web/js/tools/bom_check.js`.
//! 이 도구도 상태가 없다: 화면이 입력(도면 경로·ERP 줄·머리정보)과 검사 결과를 들고 있다가 되돌리기·다시 그리기에 쓴다.
//! 오래 걸리는 명령(검사·엑셀 저장)은 `#[tauri::command(async)]`. 도면 읽기는 cadbridge.exe(`tools\cadbridge.exe`, 배포물에 실어야 한다 — 옛 단독판 `pack_zip.py --tools-dir` 는 R0748 로 걷음, 디자이너 설치 파일에 싣는 길은 아직 없음).

use std::path::Path;

use drawbom_core::tools::bom_check::dwg::{mkdtemp, SystemBridge};
use drawbom_core::tools::bom_check::view as V;
use drawbom_core::tools::bom_check::{check, head_cols, load_rules, prepare_rules_folder, read_erp, read_erp_text, report, table, CheckResult, ErpInfo, ErpRow};
use serde_json::{json, Value};
use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

/// 화면 정의 — 거르기 항목·도움말
#[tauri::command(async)]
pub fn bom_check_meta() -> Value {
    json!({"filters": V::status_filter(), "help": V::HELP, "help_title": V::HELP_TITLE})
}

/// 클립보드의 BOM 표를 읽는다 → `null`(글이 없음) 또는 `{erp, info, source}`. 읽지 못하면 오류 글.
#[tauri::command(async)]
pub fn bom_check_paste(app: AppHandle) -> Result<Option<Value>, String> {
    let Some(text) = app.clipboard().read_text().ok().filter(|t| !t.is_empty()) else { return Ok(None) };
    let (erp, info) = head_cols().and_then(|cols| read_erp_text(&text, &cols)).map_err(|e| e.to_string())?;
    Ok(Some(json!({"erp": erp, "info": info, "source": "붙여넣기 BOM"})))
}

/// 엑셀(xls·xlsx)의 BOM 을 읽는다 → `{erp, info, source}`
#[tauri::command(async)]
pub fn bom_check_read_excel(path: String) -> Result<Value, String> {
    let (erp, info) = head_cols().and_then(|cols| read_erp(Path::new(&path), &cols)).map_err(|e| e.to_string())?;
    Ok(json!({"erp": erp, "info": info, "source": path}))
}

/// 끌어놓은 경로마다 무엇으로 받을지 — "drawing"(DWG·DXF)·"erp"(엑셀)·`null`(안 받음)
#[tauri::command(async)]
pub fn bom_check_drop_kinds(paths: Vec<String>) -> Vec<Option<&'static str>> {
    paths.iter().map(|p| V::drop_kind(p)).collect()
}

/// 표·요약·입력 줄 — `result` 가 없으면 표가 빈다
#[tauri::command(async)]
pub fn bom_check_view(drawing: String, source: String, erp_count: usize, result: Option<CheckResult>, filter: String) -> Value {
    let rows = result.as_ref().map(table).unwrap_or_default();
    let shown: Vec<Value> = V::filter_rows(&rows, &filter).into_iter().map(|i| json!({"i": i, "values": V::row_values(&rows[i]), "bad": rows[i].bad})).collect();
    json!({"input": V::input_text(&drawing, &source, erp_count), "rows": shown, "summary": result.as_ref().map(|r| V::summary_text(r, &rows)).unwrap_or_default()})
}

/// 검사 — 도면에서 검사영역 안 글자를 읽어 ERP 와 맞춘다 → `{result, warning, status}`. `warning` = 사용자 규칙 파일을 못 읽어 기본 규칙을 썼다는 글.
#[tauri::command(async)]
pub fn bom_check_run(drawing: String, erp: Vec<ErpRow>, info: ErpInfo) -> Result<Value, String> {
    let (rules, warning) = load_rules()?;
    let work = mkdtemp("drawbom_bomcheck_", &std::env::temp_dir()).map_err(|e| e.to_string())?;
    let res = check(Path::new(&drawing), &erp, &info, &rules, &work, &SystemBridge);
    let _ = std::fs::remove_dir_all(&work);
    let result = res.map_err(|e| e.to_string())?;
    let status = if warning.is_empty() { V::summary_text(&result, &table(&result)) } else { warning.clone() };
    Ok(json!({"result": result, "warning": warning, "status": status}))
}

/// 결과를 엑셀로 저장한다(자동 저장 없음 — 화면이 저장 대화 상자를 거친 뒤 부른다) → 저장한 경로
#[tauri::command(async)]
pub fn bom_check_export(result: CheckResult, path: String, source: String) -> Result<String, String> {
    report::write(&result, Path::new(&path), &source).map(|p| p.to_string_lossy().into_owned())
}

/// 저장 대화 상자의 기본 이름
#[tauri::command(async)]
pub fn bom_check_default_name(drawing: String) -> String {
    V::default_export_name(&drawing)
}

/// 규칙 폴더 — 없으면 만들고 주석만 든 예시 규칙 파일을 둔다 → 폴더 경로(화면이 `shell_open` 으로 연다)
#[tauri::command(async)]
pub fn bom_check_rules_folder() -> Result<String, String> {
    prepare_rules_folder().map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        bom_check_meta,
        bom_check_paste,
        bom_check_read_excel,
        bom_check_drop_kinds,
        bom_check_view,
        bom_check_run,
        bom_check_export,
        bom_check_default_name,
        bom_check_rules_folder
    ]
}
