//! 화면(web/)이 부르는 **틀 명령**(invoke) — 작업 공간 조작·프리셋·화면 설정·시작 표식·종료. 규칙은 모두 `drawbom-core` 에 있고 여기는 잠그고·
//! 저장하고·화면에 보낼 모양을 만드는 얇은 층이다. 설정 저장은 `drawbom_core::settings`(잠금·`.prev`·schema) 한 길로만 간다.
//! 도구가 함께 쓰는 공통 명령은 `common.rs`, 도구별 명령(W2~W7)은 `tools/<키>.rs` — 이 파일은 도구가 고치지 않는다.

use std::collections::BTreeMap;
use std::sync::Mutex;

use drawbom_core::workspace::{self as W, Preset, Side, Source, Workspace};
use drawbom_core::{appinfo, paths, settings, update_mark};
use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Manager, State};

/// 고정 탭을 닫으려 할 때 알림(원본 `panes.PINNED_MSG`)
const PINNED_MSG: &str = "고정된 탭입니다 — 닫으려면 먼저 고정을 푸세요(핀 단추 또는 탭 우클릭 [고정 풀기])";
/// 글자 크기 범위·걸음(원본 `ui/theme.py` 144줄)
const FONT_MIN: f64 = 0.8;
const FONT_MAX: f64 = 1.6;
const FONT_STEP: f64 = 0.1;

/// `ui` 섹션에 경계 비율·열 너비를 기억하는 키(원본 `widgets.SPLITS_KEY`·`COLUMNS_KEY`)
const MEM_KINDS: [&str; 2] = ["splits", "columns"];

/// 이 실행에서 열 수 있는 도구 — 안드로이드(폰·탭)는 **할 일 관리 하나**(R0688, 사용자 "폰·탭에 가져갈 허브 도구 = 할 일 관리만"), 데스크톱은 일곱.
/// 나머지 여섯은 윈도 전용 기능(탐색기·엑셀 파일 고르기·AutoCAD)에 기대 안드로이드에서 못 돈다(설계도 10.4). `mobile` 을 인자로 받아 데스크톱 시험에서도 두 경우를 본다.
pub fn tools_for(mobile: bool) -> Vec<&'static W::Tool> {
    W::TOOLS.iter().filter(|t| !mobile || t.key == "todo").collect()
}

/// 틀이 쓰는 도구 키 — 작업 공간 정리·열기·프리셋 적용이 모두 이 목록 밖의 도구를 걸러낸다(안드로이드에서는 저장된 다른 도구 탭도 열지 않는다)
fn tool_keys() -> Vec<String> {
    tools_for(cfg!(mobile)).iter().map(|t| t.key.to_string()).collect()
}

pub struct AppState {
    pub portable: bool,
    inner: Mutex<Inner>,
    /// 작업 공간 모양이 바뀔 때마다 새 창(도구 모음)에 `float:ws` 로 알리는 일꾼으로 가는 길 — 떠 있는 창을 쓰는 호스트만 `float::start_ws_emitter` 가 단다.
    /// 상태 잠금을 쥔 채 보내기만 하고(순서가 바뀐 순서 그대로) 이벤트는 일꾼 스레드가 낸다 — 잠금 안에서 창을 만지면 멈춘다(float.rs 머리말)
    ws_tx: std::sync::OnceLock<std::sync::mpsc::Sender<Value>>,
}

struct Inner {
    ws: Workspace,
    ws_from: Source,
    presets: Vec<Preset>,
    ui: Value,
    /// 시작 때 알릴 설정 문제(읽기 실패·더 새 형식) — `(제목, 글, 수준)`
    notes: Vec<(&'static str, String, &'static str)>,
}

impl AppState {
    /// 설정 파일을 읽어 시작 상태를 만든다. 못 읽으면 기본값으로 시작하고 알린다(원본 `load_ex`: 저장할 때 깨진 원본은 `.broken_…` 로 보존한다).
    pub fn load() -> AppState {
        let existing_before_load = paths::user_root().is_ok_and(|r| W::has_existing_data(&r));
        let (data, err) = settings::load_ex(None, false).unwrap_or_else(|e| (settings::defaults(), e.to_string()));
        let mut notes = Vec::new();
        if !err.is_empty() {
            notes.push(("설정", err, "warn"));
        }
        let newer = settings::newer_warning(&data);
        if !newer.is_empty() {
            notes.push(("설정", newer, "warn"));
        }
        let loc = paths::location_warning();
        if !loc.is_empty() {
            notes.push(("저장 위치", loc, "warn"));
        }
        let ui = data.get("ui").filter(|u| u.is_object()).cloned().unwrap_or_else(|| json!({}));
        // 쓰던 자료 확인은 설정을 읽기 전(첫 시작이 아닌지) 상태로 — 새 설치는 아래에서 바로 저장해, 다음 시작에 설정 파일이 있어도 기존 사용자로 읽히지 않게 한다
        let existing = existing_before_load;
        let (ws, ws_from) = W::initial(&ui, &tool_keys(), existing);
        if ws_from == Source::New && !existing {
            let _ = settings::replace_in_section("ui", &json!({ W::WS_KEY: ws.to_value() }), None);
        }
        let presets = W::norm_presets(ui.get(W::PRESETS_KEY).unwrap_or(&Value::Null));
        AppState { portable: paths::is_portable(), inner: Mutex::new(Inner { ws, ws_from, presets, ui, notes }), ws_tx: std::sync::OnceLock::new() }
    }

    /// 설정 `ui` 섹션의 정수 값(창 자리·크기 읽기용)
    #[cfg_attr(mobile, allow(dead_code))] // 창 자리 읽기 — 안드로이드는 쓰지 않는다
    pub fn ui_i64(&self, key: &str) -> Option<i64> {
        self.inner.lock().ok()?.ui.get(key).and_then(Value::as_i64)
    }

    /// 설정 `ui` 섹션의 키를 바꿔 저장한다(창 자리·크기 — 원본 `update_section("ui", …)` 처럼 안쪽 객체는 합친다)
    pub fn save_ui(&self, updates: &[(&str, Value)]) -> Result<(), String> {
        let mut g = self.inner.lock().map_err(|_| "상태 잠금 오류".to_string())?;
        let vals: Map<String, Value> = updates.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
        settings::update_section("ui", &Value::Object(vals.clone()), None).map_err(|e| e.to_string())?;
        merge_cache(&mut g.ui, &vals);
        Ok(())
    }
}

/// 저장한 키를 메모리 쪽 `ui` 사본에도 같은 규칙(객체는 합침)으로 반영한다
fn merge_cache(ui: &mut Value, vals: &Map<String, Value>) {
    if let Some(o) = ui.as_object_mut() {
        for (k, v) in vals {
            let merged = match o.get(k) {
                Some(cur) if cur.is_object() && v.is_object() => settings::deep_merge(cur, v),
                _ => v.clone(),
            };
            o.insert(k.clone(), merged);
        }
    }
}

/// `ui` 섹션의 키들을 **통째로** 바꿔 저장한다(작업 공간·프리셋 — 원본 `replace_in_section`) 하고 메모리 사본도 바꾼다
fn replace_ui(g: &mut Inner, vals: Map<String, Value>) -> Result<(), String> {
    settings::replace_in_section("ui", &Value::Object(vals.clone()), None).map_err(|e| e.to_string())?;
    if let Some(o) = g.ui.as_object_mut() {
        o.extend(vals);
    }
    Ok(())
}

/// 화면에 보내는 작업 공간 모양 — 상태 + 탭 제목 + 프리셋 이름
#[derive(Serialize)]
pub struct View {
    ws: Workspace,
    labels: BTreeMap<String, String>,
    presets: Vec<String>,
}

fn view(g: &Inner) -> View {
    View { ws: g.ws.clone(), labels: g.ws.labels(&W::tool_names()), presets: g.presets.iter().map(|p| p.name.clone()).collect() }
}

#[derive(Serialize)]
pub struct Notice {
    title: &'static str,
    level: &'static str,
    text: String,
}

#[derive(Serialize)]
pub struct Info {
    app: &'static str,
    /// 올려 둘 새 판 zip 이름의 앞부분(ErgoHub) — update.json 의 app(옛 이름 형식 표지)과 다르다(R0688).
    pack: String,
    title: String,
    subtitle: String,
    version: &'static str,
    portable: bool,
    /// 안드로이드면 `todo` 하나(`tools_for`)
    tools: Vec<&'static W::Tool>,
    /// 안드로이드(폰·탭) 실행인가 — 화면이 이것 하나로 모바일 모양(머리 줄·설정·할 일)을 고른다
    mobile: bool,
    view: View,
    ws_from: Source,
    font_scale: f64,
    toolbox_pinned: bool,
    /// 경계 비율·열 너비 기억(`ui.splits`·`ui.columns`) — 도구가 `ctx.mem` 으로 읽는다
    mem: Value,
    notices: Vec<Notice>,
}

fn clamp_font(v: f64) -> f64 {
    let c = v.clamp(FONT_MIN, FONT_MAX);
    ((c / FONT_STEP).round() * FONT_STEP * 100.0).round() / 100.0
}

/// 시작 때 화면이 한 번 부른다 — 상태 전부 + 알릴 것(설정 읽기 실패). 결과는 한 번만 알린다.
/// 자료 준비(`startup_data`)가 실패해 상태가 없으면 그 까닭을 오류 글로 돌려준다(탭이 빈 자리로 시작하지 않는다).
#[tauri::command]
pub fn app_info(app: AppHandle) -> Result<Info, String> {
    let Some(state) = app.try_state::<AppState>() else {
        return Err(crate::startup_error().unwrap_or_else(|| "허브 자료를 준비하지 못했습니다".to_string()));
    };
    let g = state.inner.lock().expect("상태 잠금");
    let notices: Vec<Notice> = g.notes.iter().map(|(title, text, level)| Notice { title, level, text: text.clone() }).collect();
    let profile = appinfo::drawbom();
    let flag = |k: &str| g.ui.get(k).and_then(Value::as_bool).unwrap_or(false);
    Ok(Info {
        app: update_mark::APP,
        pack: profile.pack.clone(),
        title: profile.label().to_string(), // 화면 이름 — ErgoHub(core/appinfo)
        subtitle: profile.subtitle.clone(),
        version: env!("CARGO_PKG_VERSION"),
        portable: state.portable,
        tools: tools_for(cfg!(mobile)),
        mobile: cfg!(mobile),
        view: view(&g),
        ws_from: g.ws_from,
        font_scale: clamp_font(g.ui.get("font_scale").and_then(Value::as_f64).unwrap_or(1.0)),
        toolbox_pinned: flag("toolbox_pinned"),
        mem: json!({"splits": g.ui.get("splits").cloned().unwrap_or_else(|| json!({})), "columns": g.ui.get("columns").cloned().unwrap_or_else(|| json!({}))}),
        notices,
    })
}

/// 작업 공간을 `f` 로 바꾸고(None 이면 그대로) 저장한 뒤 새 모양을 돌려준다.
fn change(state: &AppState, f: impl FnOnce(&Workspace, &[Preset]) -> Result<Option<Workspace>, String>) -> Result<View, String> {
    let mut g = state.inner.lock().map_err(|_| "상태 잠금 오류".to_string())?;
    let mut changed = false;
    if let Some(next) = f(&g.ws, &g.presets)? {
        if next != g.ws {
            replace_ui(&mut g, Map::from_iter([(W::WS_KEY.to_string(), next.to_value())]))?;
            g.ws = next;
            changed = true;
        }
    }
    let v = view(&g);
    if changed {
        state.notify_ws(&v);
    }
    Ok(v)
}

fn side_of(s: Option<&str>) -> Result<Option<Side>, String> {
    match s {
        None => Ok(None),
        Some(s) => Side::parse(s).map(Some).ok_or_else(|| format!("칸 이름이 틀립니다: {s}")),
    }
}

/// 도구 열기 — 칸 규칙은 도구 모음과 같다: 분할이 꺼져 있으면 오른쪽 → 왼쪽(원본 `toolbox_request`)
#[tauri::command]
pub fn ws_open(state: State<AppState>, tool: String, side: Option<String>, index: Option<i64>) -> Result<View, String> {
    if !tool_keys().contains(&tool) {
        return Err(format!("없는 도구입니다: {tool}"));
    }
    let side = side_of(side.as_deref())?;
    change(&state, |ws, _| {
        let side = match side {
            Some(Side::Right) if !ws.split.on => Some(Side::Left),
            s => s,
        };
        Ok(Some(W::open_instance(ws, &tool, side, index, None).0))
    })
}

#[tauri::command]
pub fn ws_close(state: State<AppState>, id: String) -> Result<View, String> {
    change(&state, |ws, _| {
        if ws.is_pinned(&id) {
            return Err(PINNED_MSG.to_string());
        }
        Ok(W::close_instance(ws, &id, false))
    })
}

#[tauri::command]
pub fn ws_move(state: State<AppState>, id: String, to: String, index: Option<i64>) -> Result<View, String> {
    let to = side_of(Some(&to))?.expect("Some 을 넣었다");
    change(&state, |ws, _| Ok(W::move_instance(ws, &id, to, index)))
}

#[tauri::command]
pub fn ws_set_split(state: State<AppState>, on: bool) -> Result<View, String> {
    change(&state, |ws, _| Ok(Some(W::set_split(ws, on))))
}

#[tauri::command]
pub fn ws_set_ratio(state: State<AppState>, ratio: f64) -> Result<View, String> {
    change(&state, |ws, _| Ok(Some(W::set_ratio(ws, ratio))))
}

#[tauri::command]
pub fn ws_set_order(state: State<AppState>, side: String, order: Vec<String>) -> Result<View, String> {
    let side = side_of(Some(&side))?.expect("Some 을 넣었다");
    change(&state, |ws, _| Ok(W::set_order(ws, side, &order)))
}

#[tauri::command]
pub fn ws_reset_order(state: State<AppState>) -> Result<View, String> {
    change(&state, |ws, _| Ok(Some(W::reset_order(ws, &tool_keys()))))
}

#[tauri::command]
pub fn ws_update_meta(state: State<AppState>, id: String, patch: Value) -> Result<View, String> {
    change(&state, |ws, _| Ok(W::update_meta(ws, &id, &patch)))
}

#[tauri::command]
pub fn ws_set_active(state: State<AppState>, id: String) -> Result<View, String> {
    change(&state, |ws, _| Ok(W::set_active(ws, &id)))
}

// ---- 화면 구성 프리셋([▦ 화면] 메뉴)

/// 프리셋 목록을 바꾸고 저장한다(작업 공간은 그대로)
fn change_presets(state: &AppState, f: impl FnOnce(&Workspace, &[Preset]) -> Option<Vec<Preset>>, fail: &str) -> Result<View, String> {
    let mut g = state.inner.lock().map_err(|_| "상태 잠금 오류".to_string())?;
    let next = f(&g.ws, &g.presets).ok_or_else(|| fail.to_string())?;
    replace_ui(&mut g, Map::from_iter([(W::PRESETS_KEY.to_string(), serde_json::to_value(&next).expect("프리셋은 JSON"))]))?;
    g.presets = next;
    let v = view(&g);
    state.notify_ws(&v);
    Ok(v)
}

#[tauri::command]
pub fn preset_save(state: State<AppState>, name: String) -> Result<View, String> {
    change_presets(&state, |ws, p| W::save_preset(p, &name, ws).map(|(list, _)| list), "이름이 비었거나 프리셋이 너무 많습니다(최대 20개)")
}

#[tauri::command]
pub fn preset_overwrite(state: State<AppState>, name: String) -> Result<View, String> {
    change_presets(&state, |ws, p| W::overwrite_preset(p, &name, ws), "그 이름의 프리셋이 없습니다")
}

#[tauri::command]
pub fn preset_rename(state: State<AppState>, old: String, new: String) -> Result<View, String> {
    change_presets(&state, |_, p| W::rename_preset(p, &old, &new), "이름을 바꿀 수 없습니다(빈 이름이거나 다른 프리셋과 같은 이름)")
}

#[tauri::command]
pub fn preset_delete(state: State<AppState>, name: String) -> Result<View, String> {
    change_presets(&state, |_, p| W::delete_preset(p, &name), "그 이름의 프리셋이 없습니다")
}

/// 프리셋 순서 바꾸기 — 관리 창에서 끌어 놓은 줄(`to`) 자리로(원본 1.6.1 `move_preset`)
#[tauri::command(async)]
pub fn preset_move(state: State<AppState>, name: String, to: i64) -> Result<View, String> {
    change_presets(&state, |_, p| W::move_preset(p, &name, to), "그 이름의 프리셋이 없습니다")
}

/// 프리셋 적용 — 프리셋에 없는 고정 탭은 남긴다(원본 `apply_preset` 의 keep)
#[tauri::command]
pub fn preset_apply(state: State<AppState>, name: String) -> Result<View, String> {
    change(&state, |ws, presets| {
        let p = W::find_preset(presets, &name).ok_or_else(|| "그 이름의 프리셋이 없습니다".to_string())?;
        let keep: Vec<String> = ws.all_ids().into_iter().filter(|i| ws.is_pinned(i)).collect();
        Ok(Some(W::apply_layout(ws, &p.layout, &tool_keys(), &keep)))
    })
}

// ---- 화면 설정(글자 크기·도구 모음 고정)

/// `ui` 섹션의 허용한 키 하나를 저장한다 — 값 모양은 키마다 검사한다. 옛 판의 `ui.bg`(번짐 배경)·`ui.header_hidden`(단독판 머리 줄 숨김, R0748 로 걷음)은 읽지도 쓰지도 않고 파일에 그대로 둔다(파이썬 판과 같은 파일 — 모르는 키 보존)
#[tauri::command(async)]
pub fn ui_set(state: State<AppState>, key: String, value: Value) -> Result<(), String> {
    let (key, value): (&'static str, Value) = match (key.as_str(), &value) {
        ("font_scale", Value::Number(n)) => ("font_scale", json!(clamp_font(n.as_f64().unwrap_or(1.0)))),
        ("toolbox_pinned", Value::Bool(_)) => ("toolbox_pinned", value),
        _ => return Err(format!("저장할 수 없는 값입니다: {key}")),
    };
    state.save_ui(&[(key, value)])
}

/// 경계 비율·열 너비 기억 한 칸을 저장한다 — `ui.<kind>.<key> = value`(원본 `widgets._mem_put`: `update_section("ui", {kind: {key: value}})`).
/// `kind` 는 splits(비율 0~1 또는 높이)·columns(열 너비 목록). 키는 보통 `<탭 id>.<이름>`(`ctx.ui_key`).
#[tauri::command(async)]
pub fn ui_mem_set(state: State<AppState>, kind: String, key: String, value: Value) -> Result<(), String> {
    let kind: &str = MEM_KINDS.iter().copied().find(|k| *k == kind).ok_or_else(|| format!("기억 종류가 틀립니다: {kind}"))?;
    if key.is_empty() {
        return Err("기억 키가 비었습니다".to_string());
    }
    state.save_ui(&[(kind, json!({ key: value }))])
}

/// 틀·공통 명령의 처리기 — 도구별 명령은 `tools::route` 가 먼저 가려 보낸다(이름이 `<도구 키>_` 로 시작하는 것).
pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        app_info,
        ws_open,
        ws_close,
        ws_move,
        ws_set_split,
        ws_set_ratio,
        ws_set_order,
        ws_reset_order,
        ws_update_meta,
        ws_set_active,
        preset_save,
        preset_overwrite,
        preset_rename,
        preset_delete,
        preset_move,
        preset_apply,
        ui_set,
        ui_mem_set,
        crate::common::settings_get,
        crate::common::settings_save,
        crate::common::settings_replace,
        crate::common::labels_get,
        crate::common::labels_tags_get,
        crate::common::labels_tags_save,
        crate::common::labels_usage,
        crate::common::labels_clear_usage,
        crate::common::shell_open,
        crate::common::dialog_open_file,
        crate::common::dialog_save_file,
        crate::common::dialog_folder,
        crate::common::clipboard_write,
        crate::accent::app_colors,
        crate::accent::app_theme_set,
        crate::accent::app_color_set
    ]
}

impl AppState {
    /// 설정 파일의 작업 공간(`ui.workspace`)을 다시 읽어 메모리 사본에 맞추고 새 모양을 돌려준다 — 태그 관리가 탭 색을 파일에서 직접 지운 뒤에 부른다
    /// (사본이 낡은 채 남으면 다음 탭 조작의 저장이 지운 색을 되살린다).
    pub fn reload_workspace(&self) -> Result<View, String> {
        let mut g = self.inner.lock().map_err(|_| "상태 잠금 오류".to_string())?;
        let ui = settings::get_section("ui", None);
        if let Some(w) = ui.get(W::WS_KEY).filter(|w| w.is_object()) {
            g.ws = W::norm_workspace(w, &tool_keys());
            if let Some(o) = g.ui.as_object_mut() {
                o.insert(W::WS_KEY.to_string(), w.clone());
            }
        }
        let v = view(&g);
        self.notify_ws(&v);
        Ok(v)
    }

    /// 작업 공간 모양이 바뀌었음을 새 창에 알리는 일꾼에게 넘긴다(일꾼이 없으면 — 떠 있는 창을 안 쓰는 호스트 — 아무 일 없다)
    pub(crate) fn notify_ws(&self, v: &View) {
        if let Some(tx) = self.ws_tx.get() {
            if let Ok(j) = serde_json::to_value(v) {
                let _ = tx.send(j);
            }
        }
    }

    /// `float:ws` 일꾼으로 가는 길을 단다(한 번만) — `float::start_ws_emitter`
    #[cfg(desktop)]
    pub(crate) fn set_ws_sender(&self, tx: std::sync::mpsc::Sender<Value>) -> bool {
        self.ws_tx.set(tx).is_ok()
    }
}

impl AppState {
    /// 설정 파일의 `ui` 섹션을 다시 읽어 메모리 사본(`ui`·배치 프리셋)에 맞춘다 — 동기화가 다른 기기의 화면 설정을 파일에 써 넣은 뒤 부른다(사본이 낡은 채 남으면 다음 저장이 받은 값을 되돌린다).
    /// 작업 공간(`ui.workspace`)은 이 PC 에만 두는 값이라 동기화가 건드리지 않으므로 그대로 둔다. 읽지 못하면 사본을 바꾸지 않는다.
    pub fn reload_ui(&self) {
        let Ok((data, _)) = settings::load_ex(None, false) else { return };
        let Some(ui) = data.get("ui").filter(|u| u.is_object()).cloned() else { return };
        if let Ok(mut g) = self.inner.lock() {
            g.presets = W::norm_presets(ui.get(W::PRESETS_KEY).unwrap_or(&Value::Null));
            g.ui = ui;
        }
    }
}

// ---- 떠 있는 창(W8)이 읽는 상태 — float.rs 가 쓴다
impl AppState {
    /// 지금 작업 공간 모양 — 새 창(도구 모음·탭)이 같은 값을 보려고
    #[cfg_attr(mobile, allow(dead_code))] // 새 창(떠 있는 창)이 쓴다 — 안드로이드에는 없다
    pub fn view_now(&self) -> View {
        view(&self.inner.lock().expect("상태 잠금"))
    }

    /// 설정 `ui` 섹션의 사본 — 새 창이 글자 크기·경계 비율 기억을 읽는다
    #[cfg_attr(mobile, allow(dead_code))] // 새 창(떠 있는 창)이 쓴다 — 안드로이드에는 없다
    pub fn ui_snapshot(&self) -> Value {
        self.inner.lock().expect("상태 잠금").ui.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 안드로이드(폰·탭)는 도구가 할 일 관리 하나, 데스크톱은 일곱 그대로(R0688)
    #[test]
    fn tools_for_mobile_is_todo_only() {
        let keys = |m| tools_for(m).iter().map(|t| t.key).collect::<Vec<_>>();
        assert_eq!(keys(true), vec!["todo"]);
        assert_eq!(keys(false).len(), 7);
        assert!(keys(false).contains(&"todo") && keys(false).contains(&"shortcuts"));
        // 이 호스트(데스크톱) 빌드의 틀 목록은 일곱 전부
        assert_eq!(tool_keys().len(), if cfg!(mobile) { 1 } else { 7 });
    }

    #[test]
    fn edge_mobile_has_only_basic_category() {
        assert_eq!(tools_for(true).iter().map(|t| t.cat).collect::<Vec<_>>(), ["기본"]);
    }
}
