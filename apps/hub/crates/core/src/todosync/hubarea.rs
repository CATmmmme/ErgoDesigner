//! 디자이너 동기화의 `hub` 영역(R0726 4b, `docs/연동.md` 5절) — 선 위 경로 앞머리 `hub/` 아래에 **허브 할 일 자료**와 **허브 설정 섹션**을 함께 싣는다.
//! 갈래 둘(`todo`·`settings`)은 스위치로 따로 켜고 끈다(켜고 끄면 커서를 0 으로 돌려 서버를 처음부터 견준다 — [`Area::scopes`]).
//!
//! - **할 일 갈래**: 지금까지의 [`HubTodoArea`](super::layout::HubTodoArea) 규칙 그대로(경로·합치기·충돌 사본·떠 있는 창 자리 `desk` 제외). 앞머리만 `hub/`.
//! - **설정 갈래**: `settings.json`(`paths::user_root`, 허브 자료 폴더)의 **섹션 하나가 파일 하나**(`settings/<섹션>.json`). 올리는 섹션은 흰 목록 여섯뿐이다 —
//!   `todo`·`clock`·`label_tags`·`label_tags_todo`·`label_tags_tabs`·`ui`. 사내 도구 설정(`drawing_path`·`classify`·`drawing_index`·`bom_compare`)·바로가기(`label_tags_shortcuts`)는 안 올린다(기기 전용·PC 경로).
//!   섹션 안에서도 **이 PC 에만 있는 키**는 올리지도 받지도 않고 지킨다: `settings_io::local_only_keys`(`ui` 의 업데이트 표식, `clock.desktop` …)에 `ui.workspace`(탭 배치)와 창 자리·크기(`ui.width·height·x·y`)를 더했다.
//!   합치기는 키 단위 3자 합치기이고 설정 키에는 `updated` 가 없어 **서버 쪽이 이긴다**. 진 쪽 섹션은 이 기기의 `conflicts/` 에 파일로 남는다(항목이 아니라 사본으로 만들 수 없다).
//!   쓰기는 설정 파일 잠금 안에서 최신 파일을 다시 읽고 그 섹션만 바꾼다(`settings::save`, 파일 원본에서 그 섹션만) — 다른 창이 방금 저장한 섹션·기기 전용 키가 사라지지 않는다.
//!   올리는 쪽은 파일 그대로(기본값을 채우지 않은 원본 섹션)를 읽는다 — 기본값이 서버로 올라가 다른 기기의 값을 덮지 않게.
//! - 바로가기(`data/shortcuts.json`)는 안에 PC 경로가 있어 코드로도 싣지 않는다(기본 끔 — 사용자 답 §10).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{Map, Value};

use super::area::{Area, Merge, Unreadable};
use super::layout::HubTodoArea;
use super::merge::merge3;
use super::{ErrKind, SyncError};
use crate::settings;
use crate::settings_io::local_only_keys;

/// 선 위 경로 앞머리
pub const PREFIX: &str = "hub/";
/// 설정 갈래의 영역 안 경로 폴더
pub const SETTINGS_DIR: &str = "settings";
/// 올리는 설정 섹션(흰 목록) — 섹션 하나가 `settings/<이름>.json` 한 파일이다
pub const SETTINGS_SECTIONS: [&str; 6] = ["todo", "clock", "label_tags", "label_tags_todo", "label_tags_tabs", "ui"];
/// 설정 파일 한 개 상한 — 이보다 큰 설정 파일은 읽을 수 없는 것으로 본다(손상·엉뚱한 파일)
const MAX_SETTINGS_FILE: u64 = 8 * 1024 * 1024;
/// 한 섹션 상한 — 이보다 큰 섹션은 올리지도 받지도 않는다
const MAX_SECTION: usize = 1024 * 1024;

fn local_err(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Local, msg)
}

/// `settings/<섹션>.json` 에서 흰 목록의 섹션 이름
fn section_of(rel: &str) -> Option<&str> {
    let name = rel.strip_prefix(SETTINGS_DIR)?.strip_prefix('/')?.strip_suffix(".json")?;
    SETTINGS_SECTIONS.contains(&name).then_some(name)
}

/// 이 섹션에서 이 PC 에만 두는 키 — 올리지도 받지도 않고, 받아 쓸 때 지킨다
pub fn device_keys(section: &str) -> Vec<&'static str> {
    let mut k = local_only_keys(section).to_vec();
    if section == "ui" {
        k.extend(["workspace", "width", "height", "x", "y"]); // 탭 배치·창 자리·크기는 PC 마다 다르다
        k.extend(["font_scale", "splits", "columns"]); // 글자 크기·칸 분할·열 폭도 화면 크기에 매인다 — 창 자리·크기와 같은 까닭(R0739 리더 결정, 되돌릴 수 있음)
        k.extend(["look", "theme"]); // DrawBOM 에서 넘어온 PC 의 색(`migrate::split`)과 그 바탕 테마 — 올리면 다른 PC 의 DrawBOM 색까지 바뀐다
    }
    k
}

pub struct HubArea {
    todo: HubTodoArea,
    settings_file: PathBuf,
    todo_on: bool,
    settings_on: bool,
    /// 이 영역이 설정 파일을 실제로 바꿨을 때 켠다 — 호출한 쪽(껍데기)이 허브 화면에 '설정 바뀜'을 알리는 데 쓴다
    wrote_settings: Option<Arc<AtomicBool>>,
}

impl HubArea {
    /// `data_dir` = 할 일 자료 폴더(`data/todo`), `settings_file` = 허브의 `settings.json`. 켠 갈래만 맞춘다
    pub fn new(data_dir: PathBuf, settings_file: PathBuf, todo_on: bool, settings_on: bool) -> HubArea {
        HubArea { todo: HubTodoArea::with_prefix(data_dir, PREFIX), settings_file, todo_on, settings_on, wrote_settings: None }
    }

    /// 설정 파일을 바꾼 것을 알려 받을 깃발
    pub fn with_settings_flag(mut self, flag: Arc<AtomicBool>) -> HubArea {
        self.wrote_settings = Some(flag);
        self
    }

    fn todo_path(&self, rel: &str) -> bool {
        self.todo_on && self.todo.path_ok(rel)
    }

    fn settings_path<'a>(&self, rel: &'a str) -> Option<&'a str> {
        self.settings_on.then(|| section_of(rel)).flatten()
    }

    /// 설정 파일 원본(기본값을 채우지 않은 최상위 객체). 없으면 `Ok(None)`, 읽을 수 없으면 `Err`
    fn raw(&self) -> Result<Option<Map<String, Value>>, Unreadable> {
        read_object(&self.settings_file)
    }

    /// 설정 파일의 섹션 하나만 바꿔 저장한다(`None` 이면 섹션을 뺀다). **파일 원본**에서 시작해 기본값을 채워 넣지 않는다 — 허브가 쓴 적 없는 섹션이 우리 때문에 생기지 않게.
    /// 부르는 쪽이 `settings::locked` 안이다(읽고-바꾸고-쓰는 사이에 다른 창이 끼지 않게). 저장은 허브의 `settings::save`(새 형식 파일 보호·`.prev` 사본)를 쓴다
    fn save_section(&self, section: &str, value: Option<Value>) -> Result<(), String> {
        let mut root = self.raw().map_err(|_| "설정 파일을 읽지 못했어요".to_string())?.unwrap_or_default();
        root.entry("schema").or_insert_with(|| Value::from(settings::SCHEMA));
        match value {
            Some(v) => {
                root.insert(section.to_string(), v);
            }
            None => {
                root.shift_remove(section);
            }
        }
        settings::save(&Value::Object(root), Some(&self.settings_file)).map_err(|e| e.to_string())
    }

    fn mark_written(&self) {
        if let Some(f) = &self.wrote_settings {
            f.store(true, Ordering::SeqCst);
        }
    }
}

fn read_object(p: &Path) -> Result<Option<Map<String, Value>>, Unreadable> {
    match std::fs::metadata(p) {
        Ok(m) if !m.is_file() || m.len() > MAX_SETTINGS_FILE => return Err(Unreadable),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Unreadable),
    }
    let bytes = settings::read_bytes_retry(p, None).map_err(|_| Unreadable)?; // 다른 창이 바꿔 끼우는 순간(접근 거부)이면 잠깐 다시 읽는다
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(m)) => Ok(Some(m)),
        _ => Err(Unreadable),
    }
}

/// 섹션 값에서 이 PC 에만 두는 키를 뺀다
fn without_device_keys(section: &str, v: &Value) -> Value {
    let mut v = v.clone();
    if let Value::Object(m) = &mut v {
        for k in device_keys(section) {
            m.shift_remove(k);
        }
    }
    v
}

impl Area for HubArea {
    fn prefix(&self) -> &str {
        PREFIX
    }

    fn scopes(&self) -> Vec<String> {
        let mut s = Vec::new();
        if self.todo_on {
            s.push("todo".to_string());
        }
        if self.settings_on {
            s.push("settings".to_string());
        }
        s
    }

    fn path_ok(&self, rel: &str) -> bool {
        self.todo_path(rel) || self.settings_path(rel).is_some()
    }

    /// 켜지 않은 갈래가 있어도 늘 할 일 자료 폴더다 — 갈래를 나중에 켜도 표식 대조가 이어진다(표식은 연결할 때 한 번 쓴다)
    fn folder(&self) -> Option<&Path> {
        Some(self.todo_dir())
    }

    fn list(&self) -> Vec<String> {
        let mut out = if self.todo_on { self.todo.list() } else { Vec::new() };
        if self.settings_on {
            // 설정 파일을 못 읽거나(깨짐·접근 거부·너무 큼) 섹션이 객체가 아니면 그 섹션을 **빼지 않고** 낸다 — 엔진이 읽어 보고 `broken`(지웠다고 보지 않음)으로 둔다.
            // 빼 버리면 "이 PC 에서 지워짐"으로 세어져 서버와 다른 기기의 설정이 지워진다(할 일 파일을 못 읽을 때와 같은 규칙, R0739 4b 검토 1회차).
            // 파일 자체가 없으면(허브가 아직 안 썼다) 낼 것이 없다 — 이것만 진짜 "없음".
            match self.raw() {
                Ok(Some(raw)) => out.extend(SETTINGS_SECTIONS.iter().filter(|s| raw.get(**s).is_some()).map(|s| format!("{SETTINGS_DIR}/{s}.json"))),
                Ok(None) => {}
                Err(Unreadable) => out.extend(SETTINGS_SECTIONS.iter().map(|s| format!("{SETTINGS_DIR}/{s}.json"))),
            }
        }
        out.sort();
        out
    }

    fn canonical(&self, rel: &str, v: &Value) -> Value {
        match section_of(rel) {
            Some(section) => without_device_keys(section, v),
            None => self.todo.canonical(rel, v),
        }
    }

    fn max_file(&self) -> usize {
        MAX_SECTION.max(self.todo.max_file())
    }

    fn trash(&self, base: &Value) -> bool {
        self.todo.trash(base)
    }

    fn mass_group(&self, rel: &str) -> &'static str {
        if section_of(rel).is_some() {
            "허브 설정"
        } else {
            self.todo.mass_group(rel)
        }
    }

    fn mass_place(&self, rel: &str) -> String {
        if section_of(rel).is_some() {
            format!("설정 파일({})", self.settings_file.display())
        } else {
            format!("자료 폴더({})", self.todo_dir().display())
        }
    }

    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        self.todo.merge(base, local, remote)
    }

    fn merge_at(&self, rel: &str, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        if let Some(section) = section_of(rel) {
            // 설정 키에는 `updated` 가 없다 — 충돌 키는 서버 쪽 값을 두고, 진 쪽(내 것)은 호출한 쪽이 `conflicts/` 에 남긴다.
            // 기준이 없는 첫 맞춤(처음 연결·영역을 새로 켬)은 허브의 기본값을 기준으로 삼는다 — 한 번도 안 바꾼 키(기본값 그대로)는 충돌이 아니라 상대 값을 받는다
            // (허브는 설정을 저장할 때 기본값이 채워진 파일 전체를 쓰므로 새 기기에도 기본값 섹션이 있다)
            let default = base.is_none().then(|| settings::defaults().get(section).map(|d| without_device_keys(section, d))).flatten();
            return Merge { merged: merge3(base.or(default.as_ref()), local, remote, false), prefer_local: false };
        }
        self.todo.merge(base, local, remote)
    }

    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        let Some(section) = section_of(rel) else { return self.todo.read(rel) };
        let Some(raw) = self.raw()? else { return Ok(None) };
        match raw.get(section) {
            None => Ok(None),
            Some(v @ Value::Object(_)) => {
                let v = v.clone();
                if serde_json::to_vec(&v).map_or(true, |b| b.len() > MAX_SECTION) {
                    return Err(Unreadable);
                }
                Ok(Some(v))
            }
            Some(_) => Err(Unreadable), // 섹션이 객체가 아니다 — 덮어쓰지도 올리지도 않는다
        }
    }

    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let Some(section) = section_of(rel) else { return self.todo.write(rel, expect, value, mac_of) };
        let wire = format!("{PREFIX}{rel}");
        let _lock = settings::locked(Some(&self.settings_file), None).map_err(|e| local_err(format!("{wire} 설정 파일 잠금: {e}")))?;
        let cur = self.read(rel).map_err(|_| local_err(format!("{wire} 를 읽지 못해 덮어쓰지 않았어요.")))?;
        if cur.as_ref().map(mac_of).as_deref() != expect {
            return Ok(false); // 그사이 사용자가 고쳤다
        }
        let Value::Object(incoming) = value else { return Err(local_err(format!("{wire} 가 객체가 아니에요."))) };
        // 받은 값 + 이 PC 에만 두는 키(지금 파일의 것)
        let mut next = incoming.clone();
        for k in device_keys(section) {
            next.shift_remove(k); // 서버 쪽에서 온 값이라도 기기 전용 키는 받지 않는다
            if let Some(mine) = cur.as_ref().and_then(|c| c.get(k)) {
                next.insert(k.to_string(), mine.clone());
            }
        }
        let next = Value::Object(next);
        if cur.as_ref() == Some(&next) {
            return Ok(true); // 이미 같다
        }
        self.save_section(section, Some(next)).map_err(|e| local_err(format!("{wire} 를 쓰지 못했어요: {e}")))?;
        self.mark_written();
        Ok(true)
    }

    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let Some(section) = section_of(rel) else { return self.todo.delete(rel, expect, mac_of) };
        let wire = format!("{PREFIX}{rel}");
        let _lock = settings::locked(Some(&self.settings_file), None).map_err(|e| local_err(format!("{wire} 설정 파일 잠금: {e}")))?;
        let cur = match self.read(rel) {
            Ok(Some(c)) if mac_of(&c) == expect => c,
            _ => return Ok(false),
        };
        // 올리는 키만 지우고 이 PC 에만 두는 키는 남긴다(남은 것이 없으면 섹션을 뺀다)
        let keep: Map<String, Value> = device_keys(section).into_iter().filter_map(|k| cur.get(k).map(|v| (k.to_string(), v.clone()))).collect();
        self.save_section(section, (!keep.is_empty()).then(|| Value::Object(keep))).map_err(|e| local_err(format!("{wire} 를 지우지 못했어요: {e}")))?;
        self.mark_written();
        Ok(true)
    }

    fn conflict_copy(&self, rel: &str, loser: &Value, device: &str, stamp: &str) -> Option<(String, Value)> {
        if section_of(rel).is_some() {
            return None; // 설정 섹션은 항목이 아니다 — 엔진이 `conflicts/` 에 파일로 남긴다
        }
        self.todo.conflict_copy(rel, loser, device, stamp)
    }
}

impl HubArea {
    fn todo_dir(&self) -> &Path {
        self.todo.folder().expect("할 일 영역은 자료 폴더가 있다")
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::*;
    use crate::todosync::crypto::{content_mac, Keys};

    fn area(td: &Path, todo: bool, sett: bool) -> HubArea {
        HubArea::new(td.join("todo"), td.join("settings.json"), todo, sett)
    }

    fn put(td: &Path, v: &Value) {
        fs::write(td.join("settings.json"), serde_json::to_string_pretty(v).unwrap()).unwrap();
    }

    fn get(td: &Path) -> Value {
        serde_json::from_slice(&fs::read(td.join("settings.json")).unwrap()).unwrap()
    }

    /// 엔진이 영역에 넘기는 표식 계산 — 영역의 `canonical_bytes`(기기 전용 키를 뺀 모양)의 내용 표식. 시험은 고정 열쇠를 쓴다
    fn mac_for<'a>(a: &'a HubArea, rel: &'a str) -> impl Fn(&Value) -> String + 'a {
        let keys = Keys::from_bytes(&[7u8; 64]).unwrap();
        move |v: &Value| content_mac(&keys, &a.canonical_bytes(rel, v))
    }

    #[test]
    fn only_whitelisted_sections_and_the_enabled_scopes_pass() {
        let td = tempfile::tempdir().unwrap();
        let (both, todo, sett) = (area(td.path(), true, true), area(td.path(), true, false), area(td.path(), false, true));
        for ok in ["settings/ui.json", "settings/todo.json", "settings/clock.json", "settings/label_tags.json", "settings/label_tags_todo.json", "settings/label_tags_tabs.json"] {
            assert!(both.path_ok(ok) && sett.path_ok(ok) && !todo.path_ok(ok), "{ok}");
        }
        for bad in [
            "settings/drawing_path.json", "settings/classify.json", "settings/drawing_index.json", "settings/bom_compare.json", "settings/label_tags_shortcuts.json", "settings/schema.json",
            "settings/ui.json.tmp", "settings/ui", "settings/../board.json", "settings/a/ui.json", "settings\\ui.json", "settings/UI.json", "settings/ui#2.json", "ui.json", "settings.json",
        ] {
            assert!(!both.path_ok(bad), "{bad}");
        }
        assert!(both.path_ok("tasks/t1.json") && todo.path_ok("board.json") && !sett.path_ok("tasks/t1.json") && !sett.path_ok("board.json"), "할 일 갈래는 스위치를 따른다");
        assert_eq!((both.scopes(), todo.scopes(), sett.scopes()), (vec!["todo".to_string(), "settings".to_string()], vec!["todo".to_string()], vec!["settings".to_string()]));
        assert_eq!(both.prefix(), "hub/");
    }

    #[test]
    fn list_reads_the_raw_file_and_never_invents_defaults() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        assert!(a.list().is_empty(), "설정 파일이 없으면 올릴 설정도 없다");
        put(td.path(), &json!({"schema": 1, "ui": {"font_scale": 1.2}, "drawing_path": {"excel": "회사.xlsx"}, "label_tags_shortcuts": {"entries": []}, "todo": 5}));
        assert_eq!(a.list(), ["settings/todo.json", "settings/ui.json"], "흰 목록의 섹션만 — 객체가 아닌 todo 도 빼지 않는다(읽기가 Err 라 엔진이 broken 으로 둔다, 지움이 아니다)");
        assert_eq!(a.read("settings/ui.json").unwrap(), Some(json!({"font_scale": 1.2})), "기본값을 채우지 않은 원본 섹션");
        assert_eq!(a.read("settings/clock.json").unwrap(), None);
        assert!(a.read("settings/todo.json").is_err(), "객체가 아닌 섹션은 읽을 수 없는 것");
        assert!(!area(td.path(), true, false).list().contains(&"settings/ui.json".to_string()));
    }

    #[test]
    fn device_keys_are_dropped_from_the_wire_shape_and_kept_on_write() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        put(
            td.path(),
            &json!({"schema": 1, "drawing_path": {"excel": "사내.xlsx"}, "clock": {"color": "red", "desktop": {"x": 5}}, "ui": {"font_scale": 1.0, "workspace": {"v": 1}, "width": 900, "update_dir": "/내/폴더", "layout_presets": [1]}}),
        );
        let local = a.read("settings/ui.json").unwrap().unwrap();
        let wire = a.canonical("settings/ui.json", &local);
        assert_eq!(wire, json!({"layout_presets": [1]}), "작업 공간·창 크기·글자 크기·업데이트 폴더는 선에 오르지 않는다");
        assert_eq!(a.canonical("settings/clock.json", &a.read("settings/clock.json").unwrap().unwrap()), json!({"color": "red"}));
        // 받은 값을 쓴다 — 기기 전용 키는 이 PC 의 것이 남고, 서버 쪽이 보낸 기기 전용 키는 받지 않는다
        let mac = mac_for(&a, "settings/ui.json");
        let expect = mac(&local);
        let remote = json!({"font_scale": 1.5, "splits": {"a": 0.9}, "layout_presets": [1, 2], "workspace": {"v": 99}, "x": 7});
        assert!(a.write("settings/ui.json", Some(&expect), &remote, &mac).unwrap());
        let ui = &get(td.path())["ui"];
        assert_eq!((&ui["font_scale"], ui.get("splits")), (&json!(1.0), None), "서버가 준 글자 크기·칸 분할은 받지 않는다");
        assert_eq!(ui["layout_presets"], json!([1, 2]));
        assert_eq!((&ui["workspace"], &ui["width"], &ui["update_dir"]), (&json!({"v": 1}), &json!(900), &json!("/내/폴더")), "이 PC 에만 두는 키는 그대로");
        assert!(ui.get("x").is_none(), "서버가 준 기기 전용 키는 받지 않는다");
        assert_eq!(get(td.path())["drawing_path"], json!({"excel": "사내.xlsx"}), "다른 섹션은 손대지 않는다(기본값을 채우지도 않는다)");
    }

    /// DrawBOM 색의 바탕 테마도 그 PC 에만 — 올리지 않고, 다른 PC 의 테마가 내려와도 그대로다
    #[test]
    fn regression_the_theme_under_the_look_stays_on_its_pc() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        let rel = "settings/ui.json";
        let mac = mac_for(&a, rel);
        put(td.path(), &json!({"ui": {"theme": {"preset": "cad"}, "layout_presets": [1]}}));
        let local = a.read(rel).unwrap().unwrap();
        assert_eq!(a.canonical(rel, &local), json!({"layout_presets": [1]}));
        assert!(a.write(rel, Some(&mac(&local)), &json!({"layout_presets": [2], "theme": {"preset": "light"}}), &mac).unwrap());
        assert_eq!(get(td.path())["ui"], json!({"layout_presets": [2], "theme": {"preset": "cad"}}));
    }

    /// DrawBOM 에서 넘어온 PC 의 색은 다른 PC 로 가지 않고, 다른 PC 의 설정을 받아도 풀리지 않는다
    #[test]
    fn regression_the_drawbom_look_stays_on_its_pc() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        let rel = "settings/ui.json";
        let mac = mac_for(&a, rel);
        put(td.path(), &json!({"ui": {"look": "drawbom", "layout_presets": [1]}}));
        let local = a.read(rel).unwrap().unwrap();
        assert_eq!(a.canonical(rel, &local), json!({"layout_presets": [1]}));
        assert!(a.write(rel, Some(&mac(&local)), &json!({"layout_presets": [2]}), &mac).unwrap());
        assert_eq!(get(td.path())["ui"], json!({"layout_presets": [2], "look": "drawbom"}));
        put(td.path(), &json!({"ui": {"layout_presets": [1]}}));
        let local = a.read(rel).unwrap().unwrap();
        assert!(a.write(rel, Some(&mac(&local)), &json!({"layout_presets": [2], "look": "drawbom"}), &mac).unwrap());
        assert_eq!(get(td.path())["ui"], json!({"layout_presets": [2]}));
    }

    #[test]
    fn a_write_after_the_user_edited_is_refused_and_an_identical_write_changes_nothing() {
        let td = tempfile::tempdir().unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        let a = area(td.path(), true, true).with_settings_flag(flag.clone());
        put(td.path(), &json!({"schema": 1, "todo": {"page": "kanban"}}));
        let mac = mac_for(&a, "settings/todo.json");
        let seen = a.read("settings/todo.json").unwrap().unwrap();
        let stale = mac(&seen);
        put(td.path(), &json!({"schema": 1, "todo": {"page": "calendar"}})); // 그사이 사용자가 고쳤다
        assert!(!a.write("settings/todo.json", Some(&stale), &json!({"page": "board"}), &mac).unwrap());
        assert_eq!(get(td.path())["todo"]["page"], json!("calendar"));
        assert!(!flag.load(Ordering::SeqCst), "쓰지 않았으면 깃발도 안 선다");
        let now = mac(&a.read("settings/todo.json").unwrap().unwrap());
        assert!(a.write("settings/todo.json", Some(&now), &json!({"page": "calendar"}), &mac).unwrap(), "같은 값은 성공이지만");
        assert!(!flag.load(Ordering::SeqCst), "파일을 바꾸지 않았다");
        assert!(a.write("settings/todo.json", Some(&now), &json!({"page": "board"}), &mac).unwrap());
        assert!(flag.load(Ordering::SeqCst));
        assert_eq!(get(td.path())["todo"]["page"], json!("board"));
        // 없던 섹션을 새로 받는다(expect 없음)
        assert!(a.write("settings/clock.json", None, &json!({"color": "blue"}), &mac).unwrap());
        assert_eq!(get(td.path())["clock"], json!({"color": "blue"}));
    }

    #[test]
    fn delete_drops_only_the_synced_keys() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        put(td.path(), &json!({"schema": 1, "clock": {"color": "red", "desktop": {"x": 1}}, "todo": {"page": "kanban"}}));
        let (mac_c, mac_t) = (mac_for(&a, "settings/clock.json"), mac_for(&a, "settings/todo.json"));
        let (clock, todo) = (a.read("settings/clock.json").unwrap().unwrap(), a.read("settings/todo.json").unwrap().unwrap());
        assert!(a.delete("settings/clock.json", &mac_c(&clock), &mac_c).unwrap());
        assert_eq!(get(td.path())["clock"], json!({"desktop": {"x": 1}}), "이 PC 자리는 남는다");
        assert!(a.delete("settings/todo.json", &mac_t(&todo), &mac_t).unwrap());
        assert!(get(td.path()).get("todo").is_none(), "남길 키가 없으면 섹션을 뺀다");
        assert!(!a.delete("settings/todo.json", "엉뚱한 표식", &mac_t).unwrap(), "이미 없다");
    }

    #[test]
    fn settings_conflicts_keep_the_server_value_and_never_make_a_copy_item() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        let (base, local, remote) = (json!({"page": "kanban", "hide_done": false}), json!({"page": "calendar", "hide_done": false}), json!({"page": "board", "hide_done": true}));
        let m = a.merge_at("settings/todo.json", Some(&base), &local, &remote);
        assert_eq!((m.prefer_local, m.merged.conflicts.clone()), (false, vec!["page".to_string()]));
        assert_eq!(m.merged.value, json!({"page": "board", "hide_done": true}), "서버 쪽이 이기고 한쪽만 바꾼 키는 합쳐진다");
        assert!(a.conflict_copy("settings/todo.json", &local, "pc", "t").is_none());
        // 기준이 없는 첫 맞춤: 허브 기본값을 기준으로 — 기본값 그대로인 쪽은 충돌 없이 상대 값을 받고, 양쪽이 다르게 바꾼 키만 충돌이다
        let untouched = json!({"page": "kanban", "hide_done": false});
        let first = a.merge_at("settings/todo.json", None, &untouched, &json!({"page": "calendar", "hide_done": true}));
        assert!(first.merged.conflicts.is_empty() && first.merged.value == json!({"page": "calendar", "hide_done": true}), "{:?}", first.merged.value);
        let both = a.merge_at("settings/todo.json", None, &json!({"page": "board", "hide_done": false}), &json!({"page": "calendar", "hide_done": false}));
        assert_eq!((both.merged.conflicts, both.merged.value["page"].clone()), (vec!["page".to_string()], json!("calendar")));
        // 할 일 파일은 지금 규칙 그대로(`updated` 가 나중인 쪽)
        let (l, r) = (json!({"id": "t1", "title": "내것", "updated": "2026-12-02T10:00:00"}), json!({"id": "t1", "title": "서버것", "updated": "2026-12-01T10:00:00"}));
        let t = a.merge_at("tasks/t1.json", Some(&json!({"id": "t1", "title": "옛", "updated": "2026-11-30T10:00:00"})), &l, &r);
        assert!(t.prefer_local && t.merged.value["title"] == json!("내것"));
        assert!(a.conflict_copy("tasks/t1.json", &l, "pc", "t").is_some());
        assert_eq!(a.mass_group("settings/ui.json"), "허브 설정");
        assert_eq!(a.mass_group("tasks/t1.json"), "할 일");
    }

    #[test]
    fn an_unreadable_settings_file_is_never_overwritten() {
        let td = tempfile::tempdir().unwrap();
        let a = area(td.path(), true, true);
        fs::write(td.path().join("settings.json"), "{ 깨짐").unwrap();
        assert!(a.read("settings/ui.json").is_err());
        assert_eq!(a.list().len(), SETTINGS_SECTIONS.len(), "못 읽는 파일은 섹션을 빼지 않고 전부 낸다 — 엔진이 broken 으로 둬 '지움'이 되지 않는다");
        let mac = mac_for(&a, "settings/ui.json");
        assert!(a.write("settings/ui.json", None, &json!({"font_scale": 1.1}), &mac).is_err());
        assert_eq!(fs::read_to_string(td.path().join("settings.json")).unwrap(), "{ 깨짐");
    }
}
