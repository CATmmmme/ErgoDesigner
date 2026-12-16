//! 알람 울림(원본 ui/alarm_ui.py `AlarmService`·`AlarmWindow`·`MessageAlarm`, ui/breaks_ui.py `BreakService`) — 20초마다 할 일 알람을, 15초마다 쉬는 시간 시작·끝을 보고
//! 울릴 것이 있으면 맨 위 창(`float-alarm-<n>`)을 띄운다. 규칙(차지·놓친 알람·10분 뒤·끄기·알림 글)은 core `float::alarm`, 여기는 주기와 창·소리뿐.
//! 원본은 앱 안 모달 창 + 윈도 알림(트레이 풍선)이었다 — 이 판은 풍선 대신 맨 위 창과 소리(`MessageBeep(0x40)`)로, 앱이 트레이에 숨어 있어도 보이게 한다(docs/stage3/float.md).

use std::time::Duration;

use drawbom_core::float::alarm::{self as AL, Beeper, Kind};
use drawbom_core::float::screen;
use drawbom_core::float::{breaks, desk};
use drawbom_core::tools::todo::store::Store;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, LogicalSize, State, WebviewWindow};

use super::{monitors, open_window, FloatState, Spec};

/// 알람 창 폭(원본 `widgets.modal_window(title, 460)`)
const WIDTH: f64 = 460.0;
const HEIGHT_MIN: f64 = 150.0;
const HEIGHT_MAX: f64 = 640.0;

/// 윈도 소리 — 규칙(어떤 소리, `AL::ring`)은 core, 여기는 부르는 쪽만. 윈도가 아니면 소리를 내지 않는다
struct SystemBeep;

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBeep(utype: u32) -> i32;
}

impl Beeper for SystemBeep {
    #[cfg(windows)]
    fn beep(&mut self, kind: u32) {
        // SAFETY: 인자는 정수 하나뿐인 user32 호출 — 실패해도 소리만 안 난다
        unsafe {
            MessageBeep(kind);
        }
    }
    #[cfg(not(windows))]
    fn beep(&mut self, _kind: u32) {}
}

/// 창을 띄운다 — `payload` 는 화면이 `float_info` 로 받아 간다
fn show(app: &AppHandle, title: &str, payload: Value) {
    let spec = Spec {
        kind: "alarm",
        key: "",
        url: "float/alarm.html",
        title,
        size: (WIDTH, 240.0),
        min: (WIDTH, HEIGHT_MIN),
        resizable: false,
        saved: Map::new(),
        pos: None,
        ontop: true,
        skip_taskbar: false,
        payload,
    };
    match open_window(app, spec) {
        Ok(_) => AL::ring(&mut SystemBeep),
        Err(e) => eprintln!("[ErgoHub] 알람 창을 띄우지 못했습니다: {e}"),
    }
}

/// 할 일 알람 창(`live`) 또는 놓친 알람 창(`missed`) — 원본 `AlarmWindow`
fn show_rows(app: &AppHandle, shown: &AL::Shown) {
    let kind = if shown.kind == Kind::Missed { "missed" } else { "live" };
    let note = if shown.kind == Kind::Missed { AL::MISSED_NOTE } else { "" };
    let rows: Vec<Value> = shown.rows.iter().map(AL::Row::to_value).collect();
    show(app, AL::window_title(shown.kind), json!({"kind": kind, "note": note, "rows": rows}));
}

/// 쉬는 시간 알림 창 — 원본 `MessageAlarm`(제목·글·[확인])
fn show_notice(app: &AppHandle, n: &AL::Notice) {
    show(app, &n.title, json!({"kind": "notice", "title": n.title, "text": n.text}));
}

/// 앱을 켠 뒤 서비스 둘을 돌린다 — 원본은 앱 프레임 훅이 주기마다 불렀다(창이 트레이에 숨어 있어도 돈다). 제어 파일의 "꺼 둠"과 무관하다(알람은 플로팅이 아니다)
pub fn start(app: &AppHandle) {
    let h = app.clone();
    std::thread::spawn(move || {
        let mut svc = AL::Service::new(desk::now());
        std::thread::sleep(Duration::from_secs(2)); // 본 창이 뜬 뒤
        loop {
            match svc.check(&Store::open(), desk::now()) {
                Ok(Some(shown)) => show_rows(&h, &shown),
                Ok(None) => {}
                Err(e) => eprintln!("[ErgoHub] 알람을 확인하지 못했습니다: {e}"),
            }
            std::thread::sleep(Duration::from_secs_f64(AL::POLL_SEC));
        }
    });
    let h = app.clone();
    std::thread::spawn(move || {
        let mut svc = AL::BreakService::new(desk::now()); // 앱을 켜기 전 지난 것은 알리지 않는다
        loop {
            std::thread::sleep(Duration::from_secs_f64(AL::BREAK_POLL_SEC));
            for n in svc.check(&breaks::load(None), desk::now()) {
                show_notice(&h, &n);
            }
        }
    });
}

/// 창 화면이 알려 준 내용 높이에 맞춘다 — 가운데로 다시 맞춘다(줄이 줄면 창도 준다)
#[tauri::command(async)] // 창을 만진다 — 일꾼 스레드에서(머리말 "창을 만지는 명령은 (async)")
pub fn float_alarm_fit(app: AppHandle, win: WebviewWindow, fs: State<FloatState>, seq: u64, height: f64) {
    let ord = super::order_of(&fs, win.label());
    let mut o = super::lock(&ord);
    if !o.newer(seq) {
        return; // 더 늦게 부른 맞춤이 이미 적용됐다(줄이 빨리 줄어 겹친 호출) — 옛 높이로 되돌리지 않는다
    }
    let sf = win.scale_factor().unwrap_or(1.0);
    let (w, h) = (WIDTH, height.clamp(HEIGHT_MIN, HEIGHT_MAX));
    let (pw, ph) = ((w * sf).round() as i64, (h * sf).round() as i64);
    let fit = screen::place_window(&monitors(&app), pw, ph, (WIDTH * sf).round() as i64, (HEIGHT_MIN * sf).round() as i64, None);
    let _ = win.set_size(LogicalSize::new(w, h));
    if let (Some(x), Some(y)) = (fit.x, fit.y) {
        let _ = win.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    }
}

/// 줄 하나의 단추 — `open`(할 일 관리에서 그 할 일 편집)·`snooze`(10분 뒤 다시)·`off`(끄기). 저장 실패는 글을 돌려주고 줄을 남긴다(원본 1.26.2 — 다시 누를 수 있게)
#[tauri::command(async)]
pub fn float_alarm_act(app: AppHandle, what: String, id: String) -> Result<(), String> {
    match what.as_str() {
        "open" => {
            // 허브 화면을 앞으로 하고 화면(web/js/float/main.js)이 할 일 관리 탭을 열어 그 할 일을 편집한다(원본 `open_in_todo`) — 허브 탭이 아직 안 열렸어도 일을 쌓아 두었다가 화면이 시작할 때 가져간다
            super::push_action(&app, json!({"action": "open_task", "id": id}));
            super::show_hub(&app);
            Ok(())
        }
        "snooze" => AL::snooze(&Store::open(), &id, desk::now()).map(|_| ()),
        "off" => AL::turn_off(&Store::open(), &id, desk::now()).map(|_| ()),
        _ => Err(format!("알 수 없는 단추입니다: {what}")),
    }
}
