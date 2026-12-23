//! 마지막 상태 기억(R0714, 사용자 2026-11-30 "앱들은 마지막 상태 기억하게 해줘") — 창 자리·크기·최대화와 열어 둔 탭·마지막에 보던 탭을 파일 하나(`shell-state.json`)에 적고 다음 시작 때 되살린다.
//!
//! 표준 플러그인 `tauri-plugin-window-state =2.5.0`(노트 단독판이 씀)을 읽어 보고 안 쓴 까닭:
//! ① 파일 자리를 못 바꾼다(`app_config_dir` 고정 — 윈도에서 `--profile` 같은 시험용 자리로 돌릴 수 없어 진짜 폴더를 안 건드리는 시험이 안 된다), ② 탭 목록·마지막 탭은 창이 아니라 껍데기 일이라 어차피 따로 필요,
//! ③ 끝낼 때(`RunEvent::Exit`)만 쓰므로 강제 종료·정전에는 안 남는다, ④ 모니터가 빠져 화면 밖이 된 창을 안쪽으로 되돌리지 않는다(어느 한 귀퉁이만 보이면 그냥 둠, 하나도 안 보이면 크기만 되살려 창이 모니터보다 클 수 있다).
//!
//! 규칙:
//! - 자리: `--profile <폴더>`(시험용)가 있으면 그 폴더, 아니면 껍데기 자기 자료 폴더 `<로컬 자료 폴더>/app.ergo.designer`(노트 옛 폴더 `app.odyssey.notes` 는 건드리지 않는다). `--bench`·`--smoke-update` 는 기억하지 않는다(시험 상태가 새지 않게).
//! - 창: 보통 크기의 자리·크기(물리 px)와 최대화 여부. 최대화 중에는 보통 크기를 그대로 두고, 최대화로 되살릴 때는 `SetWindowPlacement`(rcNormalPosition = 기억한 보통 자리·크기, showCmd = 최대화)로 윈도에 되돌림 자리를 알려 준다(`maximize_with_normal` — 숨긴 채 크기를 준 뒤 `maximize` 만 하면 윈도가 되돌림 크기를 처음 만든 크기(1200x760)로 잡아 [복원]·두 번 누르기·끌어 풀기가 모두 그 크기로 풀렸다). 전체화면·최소화 중에는 갱신하지 않는다(전체화면·최소화로 시작하지 않는다).
//! - 되살릴 때 화면 안인지 본다(`fit`): 윗줄(막대) 일부라도 어느 모니터 안에서 잡을 수 있고 창이 모니터 묶음 안에 들어오면 그대로, 아니면 가장 많이 겹친 모니터(없으면 주 모니터)의 작업 영역 안으로 줄이고 옮긴다.
//! - 탭: 열려 있는 탭 목록(여는 순서)과 마지막에 보던 탭. 찾기 탭은 기억하지 않는다(눌렀을 때만 여는 판 — Esc 로 닫으면 돌아가는 곳이 따로 있음). 시작 때 마지막 탭을 먼저 보이고 나머지는 뒤에서 숨은 채 만든다(`tabs::preload`).
//! - 꺼 둔 탭(`tabs_off`, 설정 [화면·창]): 막대에 안 보이고 시작 때 만들지 않는 탭. 이 PC 파일에만 두고 볼트에는 쓰지 않는다. 칸이 없으면 모두 켜짐.
//! - 쓰기: 바뀐 뒤 0.4초 모아 한 번(임시 파일에 쓰고 디스크에 내린 뒤 바꿔치기, 여러 스레드가 불러도 한 번에 하나), 창 닫기(트레이로 숨김)·끝낼 때는 바로. 파일이 없거나 깨졌으면 기본값으로 시작한다.
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Window};

const FILE: &str = "shell-state.json";
const SAVE_DELAY: Duration = Duration::from_millis(400);
/// 윗줄(막대)을 잡을 수 있어야 하는 폭·높이(물리 px)
const GRAB_W: i32 = 120;
const GRAB_H: i32 = 40;
/// 창 최소 크기(논리 px) — `tabs::create_window` 의 `min_inner_size` 와 같다
pub const MIN_W: f64 = 640.0;
pub const MIN_H: f64 = 400.0;

/// 보통 크기의 창 자리·크기(물리 px)와 최대화 여부
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct WinState {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub maximized: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct TabsState {
    #[serde(default)]
    pub open: Vec<String>,
    #[serde(default)]
    pub active: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    window: Option<WinState>,
    #[serde(default)]
    tabs: TabsState,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "read_tabs_off")]
    tabs_off: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "read_open_key")]
    open_key: String,
}

/// 받는 조합키만 남긴다(`open_key::check`) — `read_tabs_off` 처럼 꼴이 틀려도 오류를 내지 않는다
fn read_open_key<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str().filter(|s| crate::open_key::check(s).is_ok()).unwrap_or_default().to_owned())
}

/// 끌 수 있는 탭만 남긴다 — 칸의 꼴이 틀려도 오류를 내지 않는다(오류면 파일 전체가 기본값이 되어 창 자리·열린 탭까지 잃는다)
fn read_tabs_off<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let has = |id: &str| v.as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(id)));
    Ok(crate::tabs::CAN_OFF.into_iter().filter(|id| has(id)).map(str::to_owned).collect())
}

/// 기억 상태. `dir` 이 None 이면 기억하지 않는다(시험).
pub struct Persist {
    dir: Option<PathBuf>,
    cache: Mutex<Saved>,
    pending: AtomicBool,
    /// 쓰기는 한 번에 하나 — 창 닫기·모아 쓰기 스레드·끝날 때가 동시에 부르므로(임시 파일 이름이 하나라 겹치면 서로 덮어쓰고 바꿔치기가 실패한다), 캐시를 읽는 것도 이 안에서 해서 오래된 모습이 새 모습을 덮지 않는다
    write_lock: Mutex<()>,
    /// 시작 때 되살리는 중인(아직 안 만들어진) 탭 — 목록을 적을 때 열린 탭 뒤에 그대로 붙여, 되살리는 도중 끝나도 목록이 줄지 않게 한다
    reviving: Mutex<Vec<String>>,
    /// `--tray` 로 켜서 아직 되살리지 않은 창 — 처음 보일 때 되살린다(`tabs::raise_main`). 그동안 숨은 창의 자리는 기억하지 않는다
    deferred: Mutex<Option<WinState>>,
    /// 볼트를 쓰는 실행이면(R0743) 열어 둔 탭·마지막 탭을 볼트 `settings/designer.json` 의 `tabs` 에도 쓰고 거기서 읽는다 — **이 PC 파일에도 같이 쓴다**(이중 쓰기: 볼트를 바꾸거나 해제한 뒤에도 최신이 남게)
    vault_file: Option<PathBuf>,
    /// 볼트 `designer.json` 의 `tabs` 로 마지막에 **본 것**(시작 때 읽은 값, 쓴 뒤에는 쓴 값) — 지금 탭이 이것과 같으면 볼트에 다시 쓰지 않는다: 이 PC 가 안 바꾼 탭을
    /// 끝날 때 옛 값으로 다시 써서 다른 PC 가 바꾼 탭을 덮지 않게(R0743 3회차 3번)
    vault_seen: Mutex<Option<TabsState>>,
}

impl Persist {
    pub fn new(dir: Option<PathBuf>) -> Persist {
        Persist::with_vault(dir, crate::vault_settings::designer_file())
    }

    /// `vault_file`: 볼트의 `settings/designer.json`(볼트를 쓰는 실행) — 열어 둔 탭을 거기에 쓰고 읽는다
    pub fn with_vault(dir: Option<PathBuf>, vault_file: Option<PathBuf>) -> Persist {
        let mut saved = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(FILE)).ok()).and_then(|t| serde_json::from_str::<Saved>(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default();
        let vault_file = vault_file.filter(|_| dir.is_some());
        let mut seen = None;
        if let Some(f) = &vault_file {
            if let Some(t) = crate::vault_settings::designer_values_at(f).remove("tabs").and_then(|v| serde_json::from_value::<TabsState>(v).ok()) {
                saved.tabs = t.clone();
                seen = Some(t);
            }
        }
        Persist { dir, cache: Mutex::new(saved), pending: AtomicBool::new(false), write_lock: Mutex::new(()), reviving: Mutex::default(), deferred: Mutex::default(), vault_file, vault_seen: Mutex::new(seen) }
    }

    pub fn window(&self) -> Option<WinState> {
        self.cache.lock().unwrap().window
    }

    pub fn tabs(&self) -> TabsState {
        self.cache.lock().unwrap().tabs.clone()
    }

    pub fn tabs_off(&self) -> Vec<String> {
        self.cache.lock().unwrap().tabs_off.clone()
    }

    /// 탭 하나를 끄거나 켠다(다른 탭의 값은 그대로) — 바로 쓰고, 못 쓰면 되돌리고 오류. 끌 수 없는 탭이면 거절. 부르는 쪽(`prefs_set`)이 한 번에 하나만 부른다.
    pub fn set_tab_off(&self, id: &str, off: bool) -> Result<(), String> {
        if !crate::tabs::CAN_OFF.contains(&id) {
            return Err(format!("끌 수 없는 탭입니다: {id}"));
        }
        let before = self.tabs_off();
        let mut next = before.clone();
        next.retain(|i| i != id);
        if off {
            next.push(id.to_owned());
        }
        self.cache.lock().unwrap().tabs_off = next;
        self.try_flush().map_err(|e| {
            self.cache.lock().unwrap().tabs_off = before;
            format!("설정을 저장하지 못했습니다: {e}")
        })
    }

    pub fn open_key(&self) -> String {
        self.cache.lock().unwrap().open_key.clone()
    }

    /// 조합키 값을 바로 쓴다(`""` = 없음). 못 쓰면 되돌리고 오류
    pub fn set_open_key(&self, value: &str) -> Result<(), String> {
        let before = std::mem::replace(&mut self.cache.lock().unwrap().open_key, value.to_owned());
        self.try_flush().map_err(|e| {
            self.cache.lock().unwrap().open_key = before;
            format!("설정을 저장하지 못했습니다: {e}")
        })
    }

    pub fn defer_restore(&self, s: WinState) {
        *self.deferred.lock().unwrap() = Some(s);
    }

    pub fn take_deferred(&self) -> Option<WinState> {
        self.deferred.lock().unwrap().take()
    }

    /// 되살릴 탭들을 '되살리는 중'으로 건다
    pub fn set_reviving(&self, ids: Vec<String>) {
        *self.reviving.lock().unwrap() = ids;
    }

    /// 그 탭의 되살리기가 끝났다(만들었든 못 만들었든)
    pub fn done_reviving(&self, app: &AppHandle, id: &str) {
        self.reviving.lock().unwrap().retain(|i| i != id);
        self.note_tabs(app);
    }

    pub fn file(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE))
    }

    /// 지금 캐시를 파일에 쓴다(임시 파일 → 바꿔치기). 기억하지 않는 판이면 아무것도 안 한다.
    pub fn flush(&self) {
        if let Err(e) = self.try_flush() {
            eprintln!("[ErgoDesigner] 마지막 상태를 쓰지 못했습니다: {e}");
        }
    }

    /// 창 닫기 길(주 스레드, `tray::on_close_requested`)용 — 쓰기를 다른 스레드에 맡기고 바로 돌아온다. `flush` 는 디스크에 내리는 `sync_all` 을 기다리고(다른 스레드의 모아 쓰기와 겹치면 그 끝나길도 기다린다 — 자물쇠를 쥔 채 동기화한다)
    /// 느린 디스크에서는 닫기·숨기기 자체가 늦어졌다(결함 찾기 2회차 지적 4). 끝낼 때(`RunEvent::Exit`)는 따로 마저 쓰므로 놓치지 않는다.
    pub fn flush_in_background(app: &AppHandle) {
        let h = app.clone();
        std::thread::spawn(move || h.state::<Persist>().flush());
    }

    fn try_flush(&self) -> std::io::Result<()> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let _one_at_a_time = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.cache.lock().unwrap().clone();
        if let Some(f) = &self.vault_file {
            // 탭은 볼트에도(이 PC 에서 바뀐 때만 쓴다) — 못 써도 아래 PC 파일에 같이 남는다(잃지 않게)
            let mut seen = self.vault_seen.lock().unwrap_or_else(|e| e.into_inner());
            if seen.as_ref() != Some(&now.tabs) {
                match crate::vault_settings::designer_put_at(f, &[("tabs", serde_json::json!(now.tabs))]) {
                    Ok(()) => *seen = Some(now.tabs.clone()),
                    Err(e) => eprintln!("[ErgoDesigner] 열어 둔 탭을 볼트에 쓰지 못했습니다(이 PC 파일에는 씁니다): {e}"),
                }
            }
        }
        let Ok(text) = serde_json::to_string_pretty(&now) else { return Ok(()) };
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?; // 바꿔치기 전에 디스크에 — 정전·강제 종료 뒤에 0바이트 파일이 남지 않게
        drop(f);
        std::fs::rename(&tmp, dir.join(FILE))
    }

    /// 바뀐 뒤 `SAVE_DELAY` 동안 모아 한 번 쓴다
    fn schedule(&self, app: &AppHandle) {
        if self.dir.is_none() || self.pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let h = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SAVE_DELAY);
            let p = h.state::<Persist>();
            p.pending.store(false, Ordering::SeqCst);
            p.flush();
        });
    }

    /// 창이 움직이거나 크기가 바뀌었다 — 보통 크기면 자리·크기를, 최대화면 플래그만 갱신한다
    pub fn note_window(&self, app: &AppHandle, win: &Window) {
        if self.dir.is_none() || self.deferred.lock().unwrap().is_some() || win.is_minimized().unwrap_or(false) || win.is_fullscreen().unwrap_or(false) {
            return;
        }
        let maximized = win.is_maximized().unwrap_or(false);
        let (Ok(pos), Ok(size)) = (win.outer_position(), win.inner_size()) else { return };
        let mut c = self.cache.lock().unwrap();
        let next = match (maximized, c.window) {
            (true, Some(prev)) => WinState { maximized: true, ..prev },
            _ if size.width == 0 || size.height == 0 => return,
            _ if fills_work_area((pos.x, pos.y, size.width, size.height), &work_areas(win)) => return,
            _ => WinState { x: pos.x, y: pos.y, w: size.width, h: size.height, maximized },
        };
        if c.window != Some(next) {
            c.window = Some(next);
            drop(c);
            self.schedule(app);
        }
    }

    /// 열린 탭·보이는 탭이 바뀌었다(찾기 탭은 기억하지 않는다 — 판이 보일 때는 직전에 기억한 탭을 그대로 둔다)
    pub fn note_tabs(&self, app: &AppHandle) {
        if self.dir.is_none() {
            return;
        }
        let (mut open, active) = crate::tabs::snapshot(app);
        open.retain(|i| !crate::tabs::is_panel(i));
        let waiting: Vec<String> = self.reviving.lock().unwrap().iter().filter(|i| !open.contains(i)).cloned().collect();
        open.extend(waiting);
        let mut c = self.cache.lock().unwrap();
        let next = TabsState {
            open,
            active: match active {
                Some(a) if !crate::tabs::is_panel(&a) => Some(a),
                _ => c.tabs.active.clone(),
            },
        };
        if c.tabs != next {
            c.tabs = next;
            drop(c);
            self.schedule(app);
        }
    }
}

/// 모니터 작업 영역(물리 px)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

fn overlap(a: &Area, x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    let ow = (x + w).min(a.x + a.w) - x.max(a.x);
    let oh = (y + h).min(a.y + a.h) - y.max(a.y);
    (ow.max(0), oh.max(0))
}

/// 저장된 창이 지금 모니터 구성에서 쓸 수 있는 자리인지 보고, 아니면 안쪽으로 되돌린 자리·크기를 낸다. `min_w`·`min_h` 는 창 최소 크기(물리 px), `primary` 는 주 모니터 번호.
pub fn fit(s: WinState, areas: &[Area], primary: usize, min_w: i32, min_h: i32) -> WinState {
    if areas.is_empty() {
        return s;
    }
    let (w, h) = (s.w as i32, s.h as i32);
    // 윗줄을 잡을 수 있나: 윗줄 높이 전부가 어느 모니터 안에 들고 폭이 GRAB_W 이상 겹친다
    let grabbable = areas.iter().any(|a| {
        let (ow, oh) = overlap(a, s.x, s.y, w, GRAB_H);
        ow >= GRAB_W.min(w) && oh >= GRAB_H
    });
    let (bx0, by0) = (areas.iter().map(|a| a.x).min().unwrap_or(0), areas.iter().map(|a| a.y).min().unwrap_or(0));
    let (bx1, by1) = (areas.iter().map(|a| a.x + a.w).max().unwrap_or(0), areas.iter().map(|a| a.y + a.h).max().unwrap_or(0));
    if grabbable && s.x >= bx0 && s.y >= by0 && s.x + w <= bx1 && s.y + h <= by1 {
        return s;
    }
    let best = areas.iter().enumerate().max_by_key(|(_, a)| {
        let (ow, oh) = overlap(a, s.x, s.y, w, h);
        i64::from(ow) * i64::from(oh)
    });
    let target = match best {
        Some((i, a)) if overlap(a, s.x, s.y, w, h).0 > 0 && overlap(a, s.x, s.y, w, h).1 > 0 => i,
        _ => primary.min(areas.len() - 1),
    };
    let a = areas[target];
    let nw = w.min(a.w).max(min_w.min(a.w));
    let nh = h.min(a.h).max(min_h.min(a.h));
    let nx = s.x.clamp(a.x, (a.x + a.w - nw).max(a.x));
    let ny = s.y.clamp(a.y, (a.y + a.h - nh).max(a.y));
    WinState { x: nx, y: ny, w: nw as u32, h: nh as u32, maximized: s.maximized }
}

/// 저장된 창을 되살린다(창은 숨긴 채 만들어 두었다가 이 뒤에 보인다 — 처음 자리에서 옮겨 가는 깜박임이 없게)
pub fn restore(win: &Window, s: WinState) {
    let f = fitted(win, s);
    place(win, f);
    if f.maximized && !maximize_with_normal(win, f) {
        let _ = win.maximize();
    }
}

/// 윈도의 되돌림 자리(`WINDOWPLACEMENT.rcNormalPosition`)를 `f` 로 주고 최대화로 되살린다 — 표준 길. 처음 보이기 전의 창에 `place` 뒤 `maximize` 만 하면 윈도는 되돌림 자리를 창을 만들 때 크기로 잡는다.
/// rcNormalPosition 은 화면 좌표가 아니라 작업 영역 좌표다(작업 표시줄이 위·왼쪽이면 그만큼 어긋난다 — `workspace_offset`). 윈도가 아니면 거짓(호출한 쪽이 `maximize` 로 대신한다).
#[cfg(windows)]
fn maximize_with_normal(win: &Window, f: WinState) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowPlacement, SetWindowPlacement, SW_SHOWMAXIMIZED, WINDOWPLACEMENT};
    let Ok(hwnd) = win.hwnd() else { return false };
    let (ox, oy) = workspace_offset(&monitor_areas(win), f);
    // SAFETY: `wp` 는 이 함수 안의 유효한 구조체(length 를 채웠다), hwnd 는 이 창의 것.
    unsafe {
        let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
        wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(hwnd.0 as _, &mut wp) == 0 {
            return false;
        }
        let (left, top, right, bottom) = normal_position(f, (ox, oy));
        wp.rcNormalPosition = RECT { left, top, right, bottom };
        wp.showCmd = SW_SHOWMAXIMIZED as u32;
        SetWindowPlacement(hwnd.0 as _, &wp) != 0
    }
}

#[cfg(not(windows))]
fn maximize_with_normal(_: &Window, _: WinState) -> bool {
    false
}

/// `rcNormalPosition` 의 (왼쪽, 위, 오른쪽, 아래) — 화면 좌표의 보통 자리·크기를 작업 영역 좌표로
#[cfg(any(windows, test))]
fn normal_position(f: WinState, (ox, oy): (i32, i32)) -> (i32, i32, i32, i32) {
    (f.x - ox, f.y - oy, f.x - ox + f.w as i32, f.y - oy + f.h as i32)
}

/// 모니터 전체 영역과 작업 영역(물리 px) 짝 — 첫째가 모니터, 둘째가 작업 영역
#[cfg(any(windows, test))]
type MonitorArea = (Area, Area);

#[cfg(windows)]
fn monitor_areas(win: &Window) -> Vec<MonitorArea> {
    win.available_monitors().unwrap_or_default().iter().map(|m| {
        let (p, z, w) = (m.position(), m.size(), m.work_area());
        (Area { x: p.x, y: p.y, w: z.width as i32, h: z.height as i32 }, Area { x: w.position.x, y: w.position.y, w: w.size.width as i32, h: w.size.height as i32 })
    }).collect()
}

/// 화면 좌표 → 작업 영역 좌표로 옮기는 값(작업 영역 왼쪽·위 − 모니터 왼쪽·위) — `r` 이 가장 많이 걸친 모니터 기준(어디도 안 걸치면 첫 모니터, 모니터를 못 읽으면 0).
/// 작업 표시줄이 아래·오른쪽이면 0 이다. 모니터가 둘 이상일 때 윈도가 어느 모니터 기준으로 읽는지는 확인 못 했다(확인 필요).
#[cfg(any(windows, test))]
fn workspace_offset(monitors: &[MonitorArea], r: WinState) -> (i32, i32) {
    let best = monitors.iter().rev().max_by_key(|(m, _)| {
        let (ow, oh) = overlap(m, r.x, r.y, r.w as i32, r.h as i32);
        i64::from(ow) * i64::from(oh)
    });
    best.map_or((0, 0), |(m, w)| (w.x - m.x, w.y - m.y))
}

fn work_areas(win: &Window) -> Vec<Area> {
    win.available_monitors().unwrap_or_default().iter().map(|m| {
        let r = m.work_area();
        Area { x: r.position.x, y: r.position.y, w: r.size.width as i32, h: r.size.height as i32 }
    }).collect()
}

/// 보통 크기라면서 모니터 작업 영역을 통째로 덮는 사각인가 — 그런 값은 보통 크기로 기억하지 않는다. 앱 밖에서 최대화(Win+↑)하면 기억해 둔 보통 크기가
/// 최대화 사각으로 덮였다(2026-11-30 가상 머신: (-8,-8) 1280x752 — 최대화 여부가 켜지기 전에 온 이동·크기 사건으로 보이나 순서는 확인 필요).
pub fn fills_work_area((x, y, w, h): (i32, i32, u32, u32), areas: &[Area]) -> bool {
    areas.iter().any(|a| x <= a.x && y <= a.y && w as i32 >= a.w && h as i32 >= a.h)
}

/// 지금 모니터 구성에서 쓸 수 있는 자리·크기로 맞춘다
fn fitted(win: &Window, s: WinState) -> WinState {
    let areas = work_areas(win);
    let primary = win.primary_monitor().ok().flatten().and_then(|p| win.available_monitors().ok()?.iter().position(|m| m.position() == p.position())).unwrap_or(0);
    let sf = win.scale_factor().unwrap_or(1.0);
    fit(s, &areas, primary, (MIN_W * sf).ceil() as i32, (MIN_H * sf).ceil() as i32)
}

fn place(win: &Window, f: WinState) {
    let _ = win.set_size(PhysicalSize::new(f.w, f.h));
    let _ = win.set_position(PhysicalPosition::new(f.x, f.y));
}

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Area = Area { x: 0, y: 0, w: 1920, h: 1040 }; // 작업 표시줄 40px 뺀 영역
    const SIDE: Area = Area { x: 1920, y: 0, w: 1280, h: 1024 };
    const S: fn(i32, i32, u32, u32) -> WinState = |x, y, w, h| WinState { x, y, w, h, maximized: false };

    #[test]
    fn workspace_offset_follows_a_taskbar_on_the_top_or_left() {
        let mon = Area { x: 0, y: 0, w: 1920, h: 1080 };
        let bottom = (mon, Area { x: 0, y: 0, w: 1920, h: 1040 });
        let top = (mon, Area { x: 0, y: 40, w: 1920, h: 1040 });
        let left = (mon, Area { x: 60, y: 0, w: 1860, h: 1080 });
        let r = WinState { x: 100, y: 60, w: 1000, h: 640, maximized: true };
        assert_eq!(workspace_offset(&[bottom], r), (0, 0));
        assert_eq!(workspace_offset(&[top], r), (0, 40));
        assert_eq!(workspace_offset(&[left], r), (60, 0));
        assert_eq!(workspace_offset(&[], r), (0, 0));
    }

    #[test]
    fn normal_position_is_the_remembered_rect_in_workspace_coordinates() {
        let f = WinState { x: 100, y: 60, w: 1000, h: 640, maximized: true };
        assert_eq!(normal_position(f, (0, 0)), (100, 60, 1100, 700));
        assert_eq!(normal_position(f, (0, 40)), (100, 20, 1100, 660)); // 작업 표시줄이 위: 작업 영역 좌표는 40 위로
        assert_eq!(normal_position(WinState { x: -8, y: -8, ..f }, (60, 0)), (-68, -8, 932, 632)); // 왼쪽 60
    }

    #[test]
    fn workspace_offset_uses_the_monitor_the_window_overlaps_most() {
        let a = (Area { x: 0, y: 0, w: 1920, h: 1080 }, Area { x: 0, y: 0, w: 1920, h: 1040 });
        let b = (Area { x: 1920, y: 0, w: 1280, h: 1024 }, Area { x: 1920, y: 30, w: 1280, h: 994 });
        let on_b = WinState { x: 2000, y: 100, w: 800, h: 600, maximized: true };
        assert_eq!(workspace_offset(&[a, b], on_b), (0, 30));
        let on_a = WinState { x: 100, y: 100, w: 800, h: 600, maximized: true };
        assert_eq!(workspace_offset(&[a, b], on_a), (0, 0));
        // 어디도 안 걸치면 첫 모니터
        let nowhere = WinState { x: -5000, y: 0, w: 800, h: 600, maximized: true };
        assert_eq!(workspace_offset(&[b, a], nowhere), (0, 30));
    }

    #[test]
    fn a_rect_filling_the_work_area_is_not_a_normal_size() {
        let vm = Area { x: 0, y: 0, w: 1280, h: 752 };
        assert!(fills_work_area((-8, -8, 1280, 752), &[vm]));
        assert!(fills_work_area((-8, -8, 1296, 768), &[FHD, vm]));
        assert!(!fills_work_area((60, 20, 1000, 660), &[vm]));
        assert!(!fills_work_area((0, 0, 640, 752), &[vm])); // 반쪽 붙이기(Win+←)는 보통 크기
        assert!(!fills_work_area((-8, -8, 1280, 752), &[]));
    }

    #[test]
    fn fit_keeps_a_window_that_is_on_screen() {
        assert_eq!(fit(S(100, 60, 1200, 760), &[FHD], 0, 640, 400), S(100, 60, 1200, 760));
        // 모니터 둘에 걸친 창도 그대로(묶음 안, 윗줄도 잡힘)
        assert_eq!(fit(S(1500, 100, 1000, 700), &[FHD, SIDE], 0, 640, 400), S(1500, 100, 1000, 700));
    }

    #[test]
    fn fit_pulls_back_a_window_whose_monitor_was_removed() {
        // 오른쪽 모니터에 있던 창, 이제 모니터 하나 — 주 모니터 안으로
        let f = fit(S(2200, 100, 1200, 760), &[FHD], 0, 640, 400);
        assert_eq!(f, S(720, 100, 1200, 760));
        // 위쪽 모니터(음수 y)에 있던 창
        let f = fit(S(300, -900, 1200, 760), &[FHD], 0, 640, 400);
        assert_eq!((f.x, f.y), (300, 0));
        // 일부만 보이고 윗줄이 화면 밖
        let f = fit(S(100, -50, 1200, 760), &[FHD], 0, 640, 400);
        assert_eq!((f.x, f.y), (100, 0));
    }

    #[test]
    fn fit_shrinks_a_window_bigger_than_the_monitor() {
        // 큰 모니터에서 쓰던 크기
        let f = fit(S(0, 0, 3000, 1800), &[FHD], 0, 640, 400);
        assert_eq!(f, S(0, 0, 1920, 1040));
        // 최소 크기 아래로는 안 줄인다(모니터가 충분히 클 때)
        let f = fit(S(5000, 5000, 300, 200), &[FHD], 0, 640, 400);
        assert_eq!((f.w, f.h), (640, 400));
    }

    #[test]
    fn fit_prefers_the_monitor_with_most_overlap() {
        // 오른쪽 모니터에 거의 다 걸친 창이 윗줄이 위로 벗어남 — 오른쪽 모니터 안으로
        let f = fit(S(2000, -300, 1000, 700), &[FHD, SIDE], 0, 640, 400);
        assert_eq!((f.x, f.y), (2000, 0));
        // 겹치는 모니터가 없으면 주 모니터(번호 1)
        let f = fit(S(-5000, 0, 800, 600), &[FHD, SIDE], 1, 640, 400);
        assert_eq!((f.x, f.w), (1920, 800));
    }

    #[test]
    fn fit_without_monitors_changes_nothing_and_never_panics() {
        assert_eq!(fit(S(-9, -9, 100, 100), &[], 0, 640, 400), S(-9, -9, 100, 100));
        let tiny = Area { x: 0, y: 0, w: 300, h: 200 }; // 최소 크기보다 작은 모니터
        let f = fit(S(10, 10, 1000, 700), &[tiny], 0, 640, 400);
        assert_eq!((f.w, f.h), (300, 200));
    }

    /// 볼트를 쓰면(R0743) 열어 둔 탭은 볼트 `designer.json` 과 PC 파일 **둘 다**에 쓴다(볼트를 바꾸거나 해제해도 최신) · 다음 시작은 볼트 탭을 먼저 읽는다 ·
    /// 꺼 둔 탭 칸이 없는 지금 파일은 모두 켜짐이고, 다시 써도 칸이 생기지 않는다
    #[test]
    fn regression_a_file_without_tabs_off_means_all_on_and_stays_the_same() {
        let text = r#"{"window":null,"tabs":{"open":["note","hub"],"active":"hub"}}"#;
        let s: Saved = serde_json::from_str(text).unwrap();
        assert!(s.tabs_off.is_empty());
        assert_eq!(serde_json::to_string(&s).unwrap(), text);
    }

    /// 조합키 칸의 꼴이 틀리면 없음으로 읽고 다른 칸은 잃지 않는다. 쓴 값은 다시 켜도 남고, 지우면 칸이 사라진다
    #[test]
    fn open_key_is_read_leniently_and_saved_on_this_pc() {
        for bad in ["3", "null", "[]", "{}", r#""KeyD""#, r#""Ctrl+KeyC""#, r#""Meta+KeyD""#] {
            let s: Saved = serde_json::from_str(&format!(r#"{{"tabs":{{"open":["hub"],"active":"hub"}},"open_key":{bad}}}"#)).unwrap();
            assert_eq!((s.open_key.as_str(), s.tabs.active.as_deref()), ("", Some("hub")), "{bad}");
        }
        let t = tempfile::tempdir().unwrap();
        let p = Persist::with_vault(Some(t.path().into()), None);
        p.set_open_key("Ctrl+Alt+KeyQ").unwrap();
        assert_eq!(Persist::with_vault(Some(t.path().into()), None).open_key(), "Ctrl+Alt+KeyQ");
        p.set_open_key("").unwrap();
        assert!(!std::fs::read_to_string(t.path().join(FILE)).unwrap().contains("open_key"));
        // 파일 자리에 폴더가 있으면 쓰지 못한다 — 값은 앞의 것 그대로
        p.set_open_key("Ctrl+Alt+KeyQ").unwrap();
        std::fs::create_dir(t.path().join(format!("{FILE}.tmp"))).unwrap();
        assert!(p.set_open_key("Ctrl+Alt+KeyW").is_err());
        assert_eq!(p.open_key(), "Ctrl+Alt+KeyQ");
    }

    /// 깨진 칸·허브·모르는 탭은 무시하고, 같은 파일의 열린 탭은 잃지 않는다
    #[test]
    fn edge_bad_tabs_off_values_are_ignored_without_losing_the_rest() {
        let cases: [(&str, &[&str]); 5] = [(r#""note""#, &[]), ("null", &[]), ("{}", &[]), (r#"["hub","settings","viewer",3,null]"#, &[]), (r#"["pad","hub","pad",1]"#, &["pad"])];
        for (off, want) in cases {
            let s: Saved = serde_json::from_str(&format!(r#"{{"tabs":{{"open":["hub"],"active":"hub"}},"tabs_off":{off}}}"#)).unwrap();
            assert_eq!(s.tabs_off, want, "{off}");
            assert_eq!(s.tabs.active.as_deref(), Some("hub"), "{off}");
        }
    }

    /// 하나씩 끄고 켜도 다른 탭 값·창·열린 탭은 그대로이고, 값은 이 PC 파일에만 간다(볼트에는 안 쓴다). 허브·도구 탭은 거절
    #[test]
    fn golden_tabs_off_is_saved_one_by_one_on_this_pc_only() {
        let t = std::env::temp_dir().join(format!("ergo-state-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (pc, vf) = (t.join("pc"), t.join("v/.ergo/settings/designer.json"));
        std::fs::create_dir_all(&pc).unwrap();
        std::fs::create_dir_all(t.join("v/.ergo")).unwrap();
        let old = Saved { window: Some(WinState { x: 1, y: 2, w: 800, h: 600, maximized: false }), tabs: TabsState { open: vec!["note".into()], active: Some("note".into()) }, tabs_off: vec![], open_key: String::new() };
        std::fs::write(pc.join(FILE), serde_json::to_string(&old).unwrap()).unwrap();
        let p = Persist::with_vault(Some(pc.clone()), Some(vf.clone()));
        let steps: [(&str, bool, &[&str]); 5] = [("pad", true, &["pad"]), ("note", true, &["note", "pad"]), ("note", true, &["note", "pad"]), ("pad", false, &["note"]), ("note", false, &[])];
        for (id, off, want) in steps {
            p.set_tab_off(id, off).unwrap();
            let again = Persist::with_vault(Some(pc.clone()), Some(vf.clone()));
            assert_eq!(again.tabs_off(), want, "{id} {off}");
            assert_eq!((again.window(), again.tabs()), (old.window, old.tabs.clone()), "{id} {off}");
            assert!(!std::fs::read_to_string(&vf).unwrap().contains("tabs_off"), "볼트에 썼다");
        }
        for id in ["hub", "search", "settings", "viewer"] {
            assert!(p.set_tab_off(id, true).is_err(), "{id}");
        }
        assert!(p.tabs_off().is_empty());
        let _ = std::fs::remove_dir_all(&t);
    }

    /// 볼트 파일이 깨졌으면 옆(.broken-…)으로 치우고 새로 쓴다 · 볼트 폴더(`.ergo`)가 없으면 아무것도 만들지 않고 PC 파일에만 쓴다 · 값이 그대로면 볼트 파일을 다시 쓰지 않는다
    #[test]
    fn with_a_vault_the_open_tabs_are_written_to_both_and_nothing_is_created_in_a_missing_vault() {
        let t = std::env::temp_dir().join(format!("ergo-state-vault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (pc, vf) = (t.join("pc"), t.join("v/.ergo/settings/designer.json"));
        std::fs::create_dir_all(&pc).unwrap();
        std::fs::create_dir_all(t.join("v/.ergo")).unwrap();
        let old = Saved { window: Some(WinState { x: 1, y: 2, w: 800, h: 600, maximized: false }), tabs: TabsState { open: vec!["note".into()], active: Some("note".into()) }, tabs_off: vec![], open_key: String::new() };
        std::fs::write(pc.join(FILE), serde_json::to_string(&old).unwrap()).unwrap();
        let p = Persist::with_vault(Some(pc.clone()), Some(vf.clone()));
        assert_eq!(p.tabs(), old.tabs, "볼트에 탭이 없으면 PC 의 옛 탭을 쓴다");
        {
            let mut c = p.cache.lock().unwrap();
            c.tabs = TabsState { open: vec!["note".into(), "pad".into()], active: Some("pad".into()) };
            c.window = Some(WinState { x: 5, y: 6, w: 900, h: 700, maximized: true });
        }
        p.flush();
        let on_pc: Saved = serde_json::from_str(&std::fs::read_to_string(pc.join(FILE)).unwrap()).unwrap();
        assert_eq!(on_pc.window.map(|w| (w.x, w.w, w.maximized)), Some((5, 900, true)), "창은 PC 에 새로 쓴다");
        assert_eq!(on_pc.tabs.active.as_deref(), Some("pad"), "탭도 PC 파일에 같이 쓴다(이중 쓰기)");
        let vault: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&vf).unwrap()).unwrap();
        assert_eq!(vault["tabs"]["active"], "pad");
        assert!(vault.get("window").is_none(), "창 자리는 볼트에 안 간다: {vault}");
        // 값이 그대로면 볼트 파일을 다시 쓰지 않는다
        let stamp = std::fs::metadata(&vf).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        p.flush();
        assert_eq!(std::fs::metadata(&vf).unwrap().modified().unwrap(), stamp);
        // 다음 시작: 볼트 탭이 이긴다
        let q = Persist::with_vault(Some(pc.clone()), Some(vf.clone()));
        assert_eq!(q.tabs().active.as_deref(), Some("pad"));
        assert_eq!(q.window().map(|w| w.x), Some(5));
        // 볼트 파일이 깨졌으면 옆으로 치우고 새로 쓴다(깨진 글은 남는다) · PC 파일에도 같이
        std::fs::write(&vf, "{ 깨짐").unwrap();
        q.cache.lock().unwrap().tabs.active = Some("note".into());
        q.flush();
        let fallback: Saved = serde_json::from_str(&std::fs::read_to_string(pc.join(FILE)).unwrap()).unwrap();
        assert_eq!(fallback.tabs.active.as_deref(), Some("note"));
        let vault: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&vf).unwrap()).unwrap();
        assert_eq!(vault["tabs"]["active"], "note");
        let aside = std::fs::read_dir(vf.parent().unwrap()).unwrap().filter_map(|e| e.ok()).find(|e| e.file_name().to_string_lossy().contains(".broken-")).expect("깨진 파일이 옆에 남는다");
        assert_eq!(std::fs::read_to_string(aside.path()).unwrap(), "{ 깨짐");
        // 볼트 폴더가 사라지면(`.ergo` 없음) 아무것도 만들지 않는다 — PC 파일만 쓴다
        let gone = t.join("gone/.ergo/settings/designer.json");
        let g = Persist::with_vault(Some(pc.clone()), Some(gone.clone()));
        g.cache.lock().unwrap().tabs.active = Some("pad".into());
        g.flush();
        assert!(!t.join("gone").exists(), "없는 볼트를 되살리지 않는다");
        let on_pc: Saved = serde_json::from_str(&std::fs::read_to_string(pc.join(FILE)).unwrap()).unwrap();
        assert_eq!(on_pc.tabs.active.as_deref(), Some("pad"));
        // 볼트를 안 쓰는 실행은 지금처럼 전부 PC
        let r = Persist::with_vault(Some(pc), None);
        assert_eq!(r.tabs().active.as_deref(), Some("pad"));
        let _ = std::fs::remove_dir_all(&t);
    }

    /// 3회차 3번: 이 PC 가 안 바꾼 탭은 끝날 때 볼트에 다시 쓰지 않는다(다른 PC 가 바꾼 탭을 옛 값으로 덮지 않게) · 4번: 기록이 있는데 `designer.json` 이 없으면 새로 만들지 않는다
    #[test]
    fn unchanged_tabs_are_not_rewritten_to_the_vault_and_a_recorded_missing_file_is_not_recreated() {
        let t = std::env::temp_dir().join(format!("ergo-state-vault3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (pc, vf) = (t.join("pc"), t.join("v/.ergo/settings/designer.json"));
        std::fs::create_dir_all(&pc).unwrap();
        std::fs::create_dir_all(vf.parent().unwrap()).unwrap();
        let tabs = |a: &str| TabsState { open: vec!["note".into(), "pad".into()], active: Some(a.into()) };
        crate::vault_settings::designer_put_at(&vf, &[("tabs", serde_json::json!(tabs("note")))]).unwrap();
        let a = Persist::with_vault(Some(pc.clone()), Some(vf.clone())); // 켜 둔 PC — 시작 때 note
        // 다른 PC 가 pad 로 바꿨다
        crate::vault_settings::designer_put_at(&vf, &[("tabs", serde_json::json!(tabs("pad")))]).unwrap();
        a.flush(); // a 는 탭을 안 바꿨다(창만)
        let now: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&vf).unwrap()).unwrap();
        assert_eq!(now["tabs"]["active"], "pad", "안 바꾼 탭을 옛 값으로 다시 쓰지 않는다");
        a.cache.lock().unwrap().tabs = TabsState { open: vec!["note".into()], active: Some("note".into()) }; // 이번엔 a 가 바꿈(시작 때 본 것과 다르게)
        a.flush();
        let now: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&vf).unwrap()).unwrap();
        assert_eq!(now["tabs"]["active"], "note");
        // 기록이 있는데 파일이 없다(동기화 폴더가 아직 안 내려받음) → 새로 만들지 않는다, PC 파일에는 쓴다
        std::fs::write(t.join("v/.ergo/migrated.json"), r#"{"settings-designer": {"status": "copied"}}"#).unwrap();
        std::fs::remove_file(&vf).unwrap();
        let b = Persist::with_vault(Some(pc.clone()), Some(vf.clone()));
        b.cache.lock().unwrap().tabs = tabs("pad");
        b.flush();
        assert!(!vf.exists(), "기록이 있으면 designer.json 을 새로 만들지 않는다");
        let on_pc: Saved = serde_json::from_str(&std::fs::read_to_string(pc.join(FILE)).unwrap()).unwrap();
        assert_eq!(on_pc.tabs.active.as_deref(), Some("pad"));
        let _ = std::fs::remove_dir_all(&t);
    }

    /// 지적 5: 창 닫기·모아 쓰기 스레드·끝날 때가 동시에 flush 를 불러도 파일은 늘 온전한 JSON 이고 쓰기는 실패하지 않는다(임시 파일 이름 하나를 같이 쓰면 0바이트·rename 실패가 난다)
    #[test]
    fn concurrent_flushes_never_corrupt_or_fail() {
        let dir = std::env::temp_dir().join(format!("ergo-state-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = std::sync::Arc::new(Persist::new(Some(dir.clone())));
        {
            let mut c = p.cache.lock().unwrap();
            c.tabs = TabsState { open: (0..200).map(|i| format!("tab-{i}")).collect(), active: Some("tab-0".into()) }; // 크기를 키워 쓰는 동안 겹치게
        }
        let errors = std::sync::Arc::new(AtomicBool::new(false));
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let reader = {
            let (dir, stop, errors) = (dir.clone(), stop.clone(), errors.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    if let Ok(t) = std::fs::read_to_string(dir.join(FILE)) {
                        if serde_json::from_str::<Saved>(&t).is_err() {
                            errors.store(true, Ordering::SeqCst);
                        }
                    }
                }
            })
        };
        let writers: Vec<_> = (0..8)
            .map(|_| {
                let (p, errors) = (p.clone(), errors.clone());
                std::thread::spawn(move || {
                    for _ in 0..150 {
                        if p.try_flush().is_err() {
                            errors.store(true, Ordering::SeqCst);
                        }
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        stop.store(true, Ordering::SeqCst);
        reader.join().unwrap();
        assert!(!errors.load(Ordering::SeqCst), "동시 flush 가 실패하거나 깨진 파일을 남김");
        assert_eq!(Persist::new(Some(dir.clone())).tabs().open.len(), 200);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persist_round_trip_and_tolerates_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("ergo-state-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = Persist::new(Some(dir.clone()));
        assert_eq!((p.window(), p.tabs()), (None, TabsState::default()));
        {
            let mut c = p.cache.lock().unwrap();
            c.window = Some(WinState { x: 5, y: 6, w: 800, h: 600, maximized: true });
            c.tabs = TabsState { open: vec!["note".into(), "pad".into()], active: Some("pad".into()) };
        }
        p.flush();
        let q = Persist::new(Some(dir.clone()));
        assert_eq!(q.window(), Some(WinState { x: 5, y: 6, w: 800, h: 600, maximized: true }));
        assert_eq!(q.tabs().open, vec!["note", "pad"]);
        assert_eq!(q.tabs().active.as_deref(), Some("pad"));
        std::fs::write(dir.join(FILE), "{ not json").unwrap();
        let r = Persist::new(Some(dir.clone()));
        assert_eq!((r.window(), r.tabs()), (None, TabsState::default()));
        // 기억하지 않는 판은 아무것도 안 쓴다
        Persist::new(None).flush();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
