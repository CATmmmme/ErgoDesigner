//! 바탕화면 '플로팅' 묶음의 제어 파일(`float_bundle.json`) — 원본 core/float_bundle.py(1.8.0)의 제어 파일·[모두 끄기]·[다시 띄우기]·앱 시작 판정.
//! 원본은 창마다 프로세스라 **창 없는 감독 프로세스**(`--float-host`)가 묶음의 수명을 살피고 비정상 종료를 다시 띄웠다. 이 판은 창이 한 프로세스 안의 Tauri 창이라
//! 감독·뮤텍스·pid·세대 감시(`Host`·`Member`)가 필요 없다 — 제어 파일은 **꺼 둠(`off`)을 앱을 다시 켜도 지키려는 것**과 두 판이 같은 파일을 읽도록(`gen`·`restarts`·`alert`·
//! `host_req`·`resume` 키를 그대로 보존) 남겼다. 목록 규칙(`desired_keys`)과 업데이트 쪽 `stop_for_update`·`resume` 도 그대로다(W9 가 부른다).

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::settings;
use crate::tools::todo::schedule::{ItemKind, ItemStore};
use crate::tools::todo::store::default_data_dir;

pub const CONTROL_NAME: &str = "float_bundle.json";

pub fn control_path() -> std::io::Result<PathBuf> {
    crate::paths::user_root().map(|r| r.join(CONTROL_NAME))
}

/// 제어 파일 값 — 원본 `norm_control`
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub gen: i64,
    pub off: bool,
    pub restarts: Vec<Value>,
    pub alert: String,
    pub host_req: Option<f64>,
    /// 업데이트가 끔 — 다음 앱 시작이 다시 띄운다(1.23.2)
    pub resume: bool,
}

fn num(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()),
        _ => None,
    }
}

/// 다시 띄운 기록 하나 `{"m","t"}` — 옛 모양(숫자 하나 = 벽시계)도 받는다. 둘 다 없으면 None — 원본 `norm_restart`
pub fn norm_restart(v: &Value) -> Option<Value> {
    let (m, t) = match v {
        Value::Object(o) => (num(o.get("m")), num(o.get("t"))),
        other => (None, num(Some(other))),
    };
    if m.is_none() && t.is_none() {
        return None;
    }
    Some(json!({"m": m, "t": t}))
}

pub fn norm_control(v: Option<&Value>) -> Control {
    let empty = Map::new();
    let v = v.and_then(Value::as_object).unwrap_or(&empty);
    let gen = v.get("gen").and_then(Value::as_i64).filter(|g| *g >= 0).unwrap_or(0);
    let restarts: Vec<Value> = v.get("restarts").and_then(Value::as_array).map(|a| a.iter().filter_map(norm_restart).collect()).unwrap_or_default();
    let keep = restarts.len().saturating_sub(20);
    Control {
        gen,
        off: v.get("off") == Some(&Value::Bool(true)),
        restarts: restarts[keep..].to_vec(),
        alert: match v.get("alert") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(x) => x.to_string(),
        },
        host_req: num(v.get("host_req")),
        resume: v.get("resume") == Some(&Value::Bool(true)),
    }
}

impl Control {
    pub fn to_value(&self) -> Value {
        json!({"gen": self.gen, "off": self.off, "restarts": self.restarts, "alert": self.alert, "host_req": self.host_req, "resume": self.resume})
    }
}

/// 제어 파일 — 없으면 기본값, 못 읽으면(잠김·깨짐) None(모름 — 부르는 쪽은 바꾸지 않는다) — 원본 `read_control`
pub fn read_control(path: &Path) -> Option<Control> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(norm_control(None)),
        Err(_) => None,
        Ok(raw) => serde_json::from_str::<Value>(&raw).ok().filter(Value::is_object).map(|v| norm_control(Some(&v))),
    }
}

/// 잠금 안에서 최신 값을 읽어 `f` 로 고쳐 저장한다(`f` 가 false 를 돌려주면 쓰지 않는다) → 고친 값. 못 읽으면(잠김 등) 쓰지 않고 오류(검증 A2 — gen·횟수·알림을
/// 기본값으로 덮지 않게). 내용이 깨진 파일만 `.bad` 로 옮겨 두고 기본값에서 다시 시작한다 — 원본 `update_control`
pub fn update_control(path: &Path, f: impl FnOnce(&mut Control) -> bool) -> Result<Control, String> {
    let _g = settings::locked(Some(path), None).map_err(|e| e.to_string())?;
    let mut cur = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => norm_control(None),
        Err(e) => return Err(format!("플로팅 제어 파일을 읽지 못했습니다(잠김 등) — 바꾸지 않았습니다: {} ({e})", path.display())),
        Ok(raw) => match serde_json::from_str::<Value>(&raw).ok().filter(Value::is_object) {
            Some(v) => norm_control(Some(&v)),
            None => {
                let mut bad = path.as_os_str().to_owned();
                bad.push(".bad");
                let _ = settings::replace_retry(path, Path::new(&bad), None);
                norm_control(None)
            }
        },
    };
    if !f(&mut cur) {
        return Ok(cur); // 바꿀 것 없음 — 쓰지 않는다
    }
    let text = serde_json::to_string_pretty(&cur.to_value()).map_err(|e| e.to_string())? + "\n";
    settings::atomic_write_text(path, &text).map_err(|e| e.to_string())?;
    Ok(cur)
}

/// 지금 떠 있어야 하는 창 키(저장된 상태에서): 회의 `desk.on`·안 지움 → `meeting:<id>`, 시계 `clock.desktop.on` → `clock`. 못 읽은 쪽은 빠진다 — 원본 `desired_keys`
pub fn desired_keys(data_dir: Option<&Path>, settings_path: Option<&Path>) -> Vec<String> {
    let mut keys = vec![];
    let dir = data_dir.map(Path::to_path_buf).unwrap_or_else(default_data_dir);
    let (meetings, _w) = ItemStore::new(ItemKind::Meet, dir).load_all();
    for m in meetings {
        let on = m.get("desk").and_then(|d| d.get("on")) == Some(&Value::Bool(true));
        if m.get("deleted").is_none_or(|d| !crate::py::truthy(d)) && on {
            if let Some(id) = m.get("id").and_then(Value::as_str) {
                keys.push(format!("meeting:{id}"));
            }
        }
    }
    let data = settings::load(settings_path);
    let d = data.get("clock").and_then(|c| c.get("desktop"));
    if d.and_then(|d| d.get("on")) == Some(&Value::Bool(true)) {
        keys.push("clock".to_string());
    }
    keys
}

/// `meeting:<id>`·`clock` → (종류, id) — 원본 `split_key`
pub fn split_key(key: &str) -> (&str, &str) {
    key.split_once(':').unwrap_or((key, ""))
}

/// [플로팅 모두 끄기] — 창들이 저장하고 닫힌다. 목록(회의 on·시계 on)은 그대로 — 원본 `stop_all`
pub fn stop_all(path: &Path) -> Result<Control, String> {
    update_control(path, |c| {
        c.off = true;
        c.gen += 1;
        c.resume = false;
        true
    })
}

/// 업데이트 직전(1.23.2) — [모두 끄기]처럼 닫고 다시 띄울 표시 `resume` 을 남긴다(새 판 또는 실패해 다시 켠 기존 판의 `app_start` 가 풀고 띄운다).
/// 사용자가 꺼 두었으면 그대로 — 거짓 — 원본 `stop_for_update`
pub fn stop_for_update(path: &Path) -> Result<bool, String> {
    update_control(path, |c| {
        if c.off {
            return false;
        }
        c.off = true;
        c.gen += 1;
        c.resume = true;
        true
    })
    .map(|c| c.resume)
}

/// [플로팅 다시 띄우기] — 꺼 둠·다시 띄운 횟수·알림을 지운다(창을 띄우는 것은 앱이 `desired_keys` 로) — 원본 `relaunch`
pub fn relaunch(path: &Path) -> Result<Control, String> {
    update_control(path, |c| {
        c.off = false;
        c.restarts.clear();
        c.alert.clear();
        c.resume = false;
        true
    })
}

/// 앱 시작 때: "off"(꺼 둠 — 아무것도 띄우지 않음) 또는 "start"(목록의 창을 띄움). 업데이트가 꺼 둔 것(`resume`)이면 풀고 띄운다 — 원본 `app_start`
/// (원본의 "host"(감독이 띄움)·"direct"(앱이 직접)는 감독이 없어져 "start" 하나)
pub fn app_start(path: &Path) -> &'static str {
    let mut c = read_control(path);
    if c.as_ref().is_some_and(|c| c.off && c.resume) {
        c = update_control(path, |cur| {
            if !cur.resume {
                return false;
            }
            cur.off = false;
            cur.resume = false;
            true
        })
        .ok();
    }
    if c.is_some_and(|c| c.off) {
        "off"
    } else {
        "start"
    }
}
