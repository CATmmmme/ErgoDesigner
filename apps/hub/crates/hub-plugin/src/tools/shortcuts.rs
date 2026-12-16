//! 바로가기(W2) 의 화면 명령(`shortcuts_*`) — 규칙은 `drawbom_core::tools::shortcuts`, 화면은 `web/js/tools/shortcuts.js`.
//! 화면(JS)이 데이터 한 벌(`data`)을 쥐고, 편집은 `shortcuts_apply {data, op}` 로 한 동작씩 적용해 저장한다(되돌리기 = 스냅샷을 `op: none` 으로 저장).
//! 오래 걸리는 명령(훑기·아이콘 꺼내기)은 `#[tauri::command(async)]` — 화면 스레드를 막지 않는다.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use drawbom_core::tools::shortcuts::icons::{self, SystemIcons};
use drawbom_core::tools::shortcuts::launch::{self, SystemLauncher};
use drawbom_core::tools::shortcuts::ops::{self, Op};
use drawbom_core::tools::shortcuts::pathfn;
use drawbom_core::tools::shortcuts as core;
use serde::Deserialize;
use serde_json::{json, Value};

/// 바로가기 파일 고친 시각(초, 없으면 null) — 화면이 2초마다 묻고 바뀌었으면 다시 읽는다(원본 `POLL_SEC`).
fn mtime() -> Value {
    core::data_path()
        .ok()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(Value::Null, |d| json!(d.as_secs_f64()))
}

/// 처음 읽기·다시 읽기 → `{data, warning, mtime, consts}`. id 없는 항목에는 id 를 붙여 저장한다(원본 `load(migrate=True)`).
#[tauri::command(async)]
pub fn shortcuts_load() -> Value {
    let (data, warning) = core::load(None, true);
    json!({"data": data, "warning": warning, "mtime": mtime(), "consts": core::consts()})
}

/// 파일 고친 시각만.
#[tauri::command(async)]
pub fn shortcuts_stat() -> Value {
    mtime()
}

#[derive(Deserialize)]
pub struct ApplyArgs {
    data: Value,
    op: Op,
    /// 깨진 파일을 처음 덮어쓸 때 `.broken` 사본을 남긴다.
    #[serde(default)]
    keep_broken: bool,
}

/// 동작 하나를 적용하고 저장 → `{data, ret, mtime}`. 저장이 안 되면 오류(화면은 이전 데이터를 그대로 둔다).
#[tauri::command(async)]
pub fn shortcuts_apply(args: ApplyArgs) -> Result<Value, String> {
    let ApplyArgs { mut data, op, keep_broken } = args;
    let ret = ops::apply(&mut data, &op);
    core::save(&data, None, keep_broken).map_err(|e| format!("바로가기를 저장하지 못했습니다: {e}"))?;
    Ok(json!({"data": data, "ret": ret, "mtime": mtime()}))
}

/// 항목 실행 → `{ok, msg}`.
#[tauri::command(async)]
pub fn shortcuts_launch(item: Value) -> Value {
    let (ok, msg) = launch::launch(&item, &mut SystemLauncher, pathfn::CUR);
    json!({"ok": ok, "msg": msg})
}

/// '폴더 위치 열기' 가 가능한가(대상이 있는 경로일 때만 — 메뉴 항목 켜기).
#[tauri::command(async)]
pub fn shortcuts_can_reveal(item: Value) -> bool {
    launch::reveal_path(&item, pathfn::CUR).is_some()
}

/// 폴더 위치 열기 → `{ok, msg}`.
#[tauri::command(async)]
pub fn shortcuts_reveal(item: Value) -> Value {
    let (ok, msg) = launch::reveal(&item, &mut SystemLauncher, pathfn::CUR);
    json!({"ok": ok, "msg": msg})
}

#[derive(Deserialize)]
pub struct ScanEntry {
    key: String,
    item: Value,
}

/// 링크 상태 + 셸 아이콘 훑기 → `[{key, status:{state,text,workdir}, icon:data 주소|null}]`. 열쇠는 화면이 정한다.
#[tauri::command(async)]
pub fn shortcuts_scan(entries: Vec<ScanEntry>, icons: bool) -> Vec<Value> {
    let list: Vec<(String, Value)> = entries.into_iter().map(|e| (e.key, e.item)).collect();
    let get_env = |n: &str| std::env::var(n).ok();
    icons::scan_items(&list, icons, &SystemIcons, pathfn::CUR, &get_env)
        .into_iter()
        .map(|s| json!({"key": s.key, "status": s.status.to_json(), "icon": s.icon.and_then(|p| p.data_url())}))
        .collect()
}

/// 검색어·색상 라벨 거르기 → 보이는 버튼 `[[ci, ii], …]`(화면 순서, 원본 `filter_items`).
#[tauri::command(async)]
pub fn shortcuts_filter(data: Value, query: String, label: String) -> Vec<(usize, usize)> {
    core::filter_items(&data, &query, &label)
}

/// 보기·크기·글자 배율·열 수·쓸 수 있는 폭 → 타일 `{w, h, icon, cols, gap}`(원본 `view_tile`·`view_columns`).
#[tauri::command(async)]
pub fn shortcuts_layout(view: String, size: String, k: f64, columns: String, avail: f64) -> Value {
    let (w, h, icon) = core::view_tile(&view, &size, k);
    let gap = if matches!(view.as_str(), "icons" | "icon_names") { 6.0 } else { 10.0 };
    let cols = core::columns_for(&columns, avail, w as f64, gap, 0.0);
    json!({"w": w, "h": h, "icon": icon, "cols": cols, "gap": gap})
}

/// PNG 사본 이름들 → `{이름: data 주소}`(읽어 해석되는 것만).
#[tauri::command(async)]
pub fn shortcuts_icon_data(copies: Vec<String>) -> Value {
    let mut out = serde_json::Map::new();
    for c in copies {
        if let Some(url) = core::icon_copy_path(&json!({"copy": c})).and_then(|p| icons::copy_data_url(&p)) {
            out.insert(c, Value::String(url));
        }
    }
    Value::Object(out)
}

/// 고른 아이콘 파일 안내 → `{kind:"png", w, h}` | `{kind:"png_bad", msg}` | `{kind:"count", n}`.
#[tauri::command(async)]
pub fn shortcuts_icon_info(path: String) -> Value {
    match icons::icon_info(&path, &SystemIcons) {
        icons::IconInfo::Png { w, h } => json!({"kind": "png", "w": w, "h": h}),
        icons::IconInfo::PngBad(msg) => json!({"kind": "png_bad", "msg": msg}),
        icons::IconInfo::Count(n) => json!({"kind": "count", "n": n}),
    }
}

/// 아이콘 격자 조각(32px) → data 주소|null 목록.
#[tauri::command(async)]
pub fn shortcuts_icon_thumbs(path: String, start: usize, n: usize) -> Vec<Option<String>> {
    icons::icon_thumbs(&path, start, n, &SystemIcons)
}

/// [적용] — 고른 번호의 픽셀을 PNG 사본으로 저장 → `{icon, id}`. 못 꺼내면 오류 글.
#[tauri::command(async)]
pub fn shortcuts_icon_apply(data: Value, id: Option<String>, path: String, index: i64) -> Result<Value, String> {
    let dir = core::icons_dir().map_err(|e| format!("아이콘을 읽지 못했습니다: {e}"))?;
    let (icon, sid) = icons::apply_file_icon(&data, id.as_deref(), &path, index, &SystemIcons, &dir)?;
    Ok(json!({"icon": icon, "id": sid}))
}

/// Windows 아이콘 모음(shell32.dll·imageres.dll) 경로.
#[tauri::command(async)]
pub fn shortcuts_system_libs() -> Vec<String> {
    icons::system_libraries()
}

/// 경로가 있는가 — 편집 창 [저장] 의 "지금은 이 경로를 찾을 수 없습니다" 확인(원본 `os.path.exists(target)`, 환경변수는 펼치지 않는다).
#[tauri::command(async)]
pub fn shortcuts_path_exists(path: String) -> bool {
    Path::new(&path).exists()
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        shortcuts_load,
        shortcuts_stat,
        shortcuts_apply,
        shortcuts_launch,
        shortcuts_can_reveal,
        shortcuts_reveal,
        shortcuts_scan,
        shortcuts_filter,
        shortcuts_layout,
        shortcuts_icon_data,
        shortcuts_icon_info,
        shortcuts_icon_thumbs,
        shortcuts_icon_apply,
        shortcuts_system_libs,
        shortcuts_path_exists,
    ]
}
