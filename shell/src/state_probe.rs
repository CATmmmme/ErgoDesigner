//! 마지막 상태 기억 시험(`--state-probe <set|set-max|check> <out.json>`, 시험용) — 껐다 켜서 창·탭이 돌아오는지 본다. 자리는 `--profile` 폴더(진짜 폴더를 안 건드린다).
//!  - `set`: 노트·패드·허브 탭을 차례로 열고 패드를 마지막에 보인 뒤, 창을 (130,90) 960×620(물리 px)으로 옮겨 놓고 모습을 적고 끝낸다(끝낼 때 기억이 쓰인다).
//!  - `set-max`: `set` 에 이어 최대화한다(윈도 창 관리자가 있을 때 — 리눅스 Xvfb 에는 창 관리자가 없어 최대화가 안 먹는다).
//!  - `quit`(지적 11, ergo-shell): 허브·패드 탭을 열고 허브에 종료 훅 하나를 등록한 뒤 `tray::flush_tabs`(종료·업데이트가 쓰는 저장 밀어 넣기)를 돌려, 허브의 종료 훅이 돌았는지·패드 탭이 종료 신호(`__ergoQuit`)를 달았는지·껍데기가 둘의 답을 기다렸는지 적는다.
//!  - `closeflush`(결함 찾기 2회차 지적 4, 리눅스): 상태 파일의 임시 파일 자리에 이름 있는 파이프(FIFO)를 놓아 디스크 쓰기를 막은 채, 옛 닫기 길(`Persist::flush` 를 부른 스레드에서 직접)이 막히는 시간과 새 닫기 길(`flush_in_background`)이 돌아오는 시간을 잰다.
//!  - `race`(지적 6)·`emit`(미확인): 위 `race_phase`·`emit_phase` 설명 참고.
//!  - `check`: 평소처럼 켜져(기억을 되살리고) 뒤에서 만드는 탭이 모두 만들어질 때까지 기다린 뒤, 창 자리·크기·최대화·열린 탭·보이는 탭·웹뷰마다 최대화 신호를 적고 끝낸다.
use crate::{report::Store, tabs, tray};
use serde_json::{json, Value};
use std::{path::Path, thread::sleep, time::{Duration, Instant}};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};

fn window_json(app: &AppHandle) -> Value {
    let Some(w) = app.get_window(tabs::MAIN) else { return Value::Null };
    let (p, s) = (w.outer_position().ok(), w.inner_size().ok());
    json!({
        "x": p.map(|p| p.x), "y": p.map(|p| p.y), "w": s.map(|s| s.width), "h": s.map(|s| s.height),
        "maximized": w.is_maximized().ok(), "visible": w.is_visible().ok(), "scale": w.scale_factor().ok(),
    })
}

/// 웹뷰마다 `__ergo.max`(껍데기가 알린 최대화 상태)와 보임 상태를 묻는다
fn webviews(app: &AppHandle, labels: &[String]) -> Value {
    let store = app.state::<Store>();
    let mut out = json!({});
    for label in labels {
        let t0 = Instant::now();
        if let Some(wv) = app.get_webview(label) {
            let _ = wv.eval("__ergo.report('probe_state', { max: __ergo.max, vis: document.visibilityState, path: location.pathname, frame: document.documentElement.dataset.frame || null, own_window_buttons: document.querySelectorAll('.wincontrols').length })");
        }
        out[label.as_str()] = store.find_after(label, "probe_state", t0, Duration::from_secs(8)).map(|r| r.1).unwrap_or(Value::Null);
    }
    out
}

/// 웹뷰 하나에서 글을 돌리고 그 글이 `__ergo.report(kind, …)` 로 보낸 답을 기다린다
fn ask(app: &AppHandle, label: &str, kind: &str, js: &str) -> Value {
    let t0 = Instant::now();
    if let Some(wv) = app.get_webview(label) {
        let _ = wv.eval(js);
    }
    app.state::<Store>().find_after(label, kind, t0, Duration::from_secs(8)).map(|r| r.1).unwrap_or(Value::Null)
}

/// 지적 11 + 결함 찾기 2회차 지적 2: 종료·업데이트의 두 단계가 패드·허브 탭을 어떻게 부르는가
///  ① 패드가 '저장 안 됨' 으로 답하면(준비가 깨끗하지 않음) 허브의 저장 훅은 돌았어도 **마무리 훅(색인 취소 같은 것)은 돌면 안 된다**(종료가 접히므로)
///  ② 패드가 깨끗해지면 확정 단계가 허브 마무리 훅을 부르고, 마무리 훅이 없는 패드·노트도 `quit_commit` 에 답한다
fn quit_phase(app: &AppHandle, res: &mut Value) {
    for id in ["pad", "hub"] {
        if let Err(e) = tabs::open_or_show(app, id) {
            res["error"] = json!(format!("{id}: {e}"));
        }
        sleep(Duration::from_millis(2500));
    }
    let (pad, hub) = (tabs::tab_label("pad"), tabs::tab_label("hub"));
    // 허브: 도구가 저장 훅·마무리 훅(`ctx.addExit`)을 거는 것과 같은 길 — 앱이 쓰는 모듈 그대로에 훅을 둘 건다. 저장 훅(auto)은 준비에서, 마무리 훅(표시 없음)은 확정에서만 돌아야 한다.
    res["hub_hook_registered"] = ask(app, &hub, "probe_hook", "(async () => { const m = await import('/hub/js/exit.js'); window.__saveRan = 0; window.__cancelRan = 0; m.addExitHook('probe:save', 'probe 저장', async () => { window.__saveRan++; }, { auto: true }); m.addExitHook('probe:cancel', 'probe 마무리', async () => { window.__cancelRan++; }); __ergo.report('probe_hook', { ok: true }); })().catch((e) => __ergo.report('probe_hook', { ok: false, error: String(e) }))");
    // 패드: 저장 안 됨으로 답하게 바꿔 둔다(진짜 패드 편집 확정은 패드 쪽 시험이 본다)
    let _ = ask(app, &pad, "probe_pad_dirty", "(() => { window.__ergoQuitOrig = window.__ergoQuit; window.__ergoQuit = () => __ergo.report('quit_flush', { dirty: true, reason: 'probe 이유' }); __ergo.report('probe_pad_dirty', { ok: true }); })()");
    let ran = |name: &str| ask(app, &hub, "probe_ran", &format!("__ergo.report('probe_ran', {{ n: window.{name} }})"));
    let (result, ms) = tray::flush_tabs(app);
    res["flush_dirty"] = json!({ "result": format!("{result:?}"), "ms": ms });
    res["hub_save_ran_after_dirty"] = ran("__saveRan");
    res["hub_cancel_ran_after_dirty"] = ran("__cancelRan"); // 0 이어야 한다 — 종료가 접혔는데 색인 취소 같은 마무리가 돌았으면 하던 일이 멈춘 것
    // 패드를 되돌려 깨끗하게 → 확정까지 간다
    let _ = ask(app, &pad, "probe_pad_clean", "(() => { window.__ergoQuit = window.__ergoQuitOrig; __ergo.report('probe_pad_clean', { type: typeof window.__ergoQuit }); })()");
    let (result, ms) = tray::flush_tabs(app);
    res["flush_clean"] = json!({ "result": format!("{result:?}"), "ms": ms });
    res["hub_save_ran_after_clean"] = ran("__saveRan");
    res["hub_cancel_ran_after_clean"] = ran("__cancelRan"); // 1 이어야 한다
    res["pad_quit_fn"] = ask(app, &pad, "probe_pad", "__ergo.report('probe_pad', { type: typeof window.__ergoQuit })");
    let store = app.state::<Store>();
    let answered = |label: &str, kind: &str| store.find_since(label, kind, None, Duration::from_millis(10)).is_some();
    res["answered_quit_flush"] = json!({ "pad": answered(&pad, "quit_flush"), "hub": answered(&hub, "quit_flush") });
    res["answered_quit_commit"] = json!({ "pad": answered(&pad, "quit_commit"), "hub": answered(&hub, "quit_commit") });
}

/// 결함 찾기 2회차 지적 4(리눅스): 디스크 쓰기가 느리면(임시 파일 자리의 FIFO 가 1.5초 뒤에야 읽힌다) 닫기 길이 얼마나 막히는가
fn closeflush_phase(app: &AppHandle, res: &mut Value) {
    #[cfg(unix)]
    {
        use std::io::Read;
        let persist = app.state::<crate::state::Persist>();
        let Some(file) = persist.file() else {
            res["skipped"] = json!("상태 파일 자리 없음(--profile 필요)");
            return;
        };
        let tmp = file.with_file_name("shell-state.json.tmp");
        let _ = std::fs::remove_file(&tmp);
        if !std::process::Command::new("mkfifo").arg(&tmp).status().is_ok_and(|s| s.success()) {
            res["skipped"] = json!("mkfifo 를 못 만듦");
            return;
        }
        let reader = |tmp: std::path::PathBuf| {
            std::thread::spawn(move || {
                sleep(Duration::from_millis(1500)); // 느린 디스크 흉내 — 이때까지 쓰는 쪽이 막힌다
                let mut sink = Vec::new();
                let _ = std::fs::File::open(&tmp).and_then(|mut f| f.read_to_end(&mut sink));
            })
        };
        let r1 = reader(tmp.clone());
        let t0 = Instant::now();
        persist.flush(); // 옛 닫기 길: 닫기 요청을 받은 스레드가 직접 쓴다
        res["direct_flush_ms"] = json!(t0.elapsed().as_secs_f64() * 1000.0);
        let _ = r1.join();
        let r2 = reader(tmp.clone());
        let t0 = Instant::now();
        crate::state::Persist::flush_in_background(app); // 새 닫기 길
        res["background_flush_ms"] = json!(t0.elapsed().as_secs_f64() * 1000.0);
        let _ = r2.join();
        // 쓰기가 실패하면 다시 시도해 FIFO 에서 읽는 쪽을 또 기다릴 수 있다 — 읽는 쪽을 열어 둔 채 다 빠질 때까지 둔 뒤 정상 파일로 돌려 놓는다
        let mut sink = Vec::new();
        let t_end = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < t_end {
            use std::os::unix::fs::OpenOptionsExt;
            // 막지 않는 열기(O_NONBLOCK, 리눅스 0o4000) — 쓰는 쪽이 없어도 멈추지 않는다
            if let Ok(mut f) = std::fs::OpenOptions::new().read(true).custom_flags(0o4000).open(&tmp) {
                let _ = f.read_to_end(&mut sink);
            }
            sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_file(&tmp);
        persist.flush();
    }
    #[cfg(not(unix))]
    {
        let _ = app;
        res["skipped"] = json!("리눅스 전용(FIFO)");
    }
}

/// 지적 6: 탭을 만드는 사이 창 크기가 바뀌면 그 탭이 옛 크기로 남는가 — 탭 만들기를 시작한 직후 창 크기를 바꾸고, 끝난 뒤 웹뷰의 실제 크기와 지금 틀이 정한 크기를 견준다
fn race_phase(app: &AppHandle, res: &mut Value) {
    use tauri::Size;
    let Some(win) = app.get_window(tabs::MAIN) else { return };
    let sf = win.scale_factor().unwrap_or(1.0);
    let w2 = win.clone();
    let t = std::thread::spawn(move || {
        sleep(Duration::from_millis(15));
        let _ = w2.set_size(PhysicalSize::new(900u32, 600u32));
    });
    let opened = tabs::open_or_show(app, "pad");
    let _ = t.join();
    sleep(Duration::from_millis(2500));
    let logical = |s: Size| -> (f64, f64) {
        let l = s.to_logical::<f64>(sf);
        (l.width, l.height)
    };
    let want = tabs::layout(&win).map(|l| l.tab_size).unwrap_or((0.0, 0.0));
    let got = app.get_webview(&tabs::tab_label("pad")).and_then(|w| w.bounds().ok()).map(|b| logical(b.size));
    res["open_result"] = json!(format!("{opened:?}"));
    res["window_inner"] = window_json(app);
    res["want_tab_size"] = json!(want);
    res["got_tab_size"] = json!(got);
    res["stale"] = json!(got.is_some_and(|g| (g.0 - want.0).abs() > 1.5 || (g.1 - want.1).abs() > 1.5));
}

/// 미확인: 패드 탭이 가진 `core:event:allow-emit` 으로 허브 탭이 듣는 사건(`status` — 상태 줄 글)을 흉내 낼 수 있는가
fn emit_phase(app: &AppHandle, res: &mut Value) {
    for id in ["pad", "hub"] {
        let _ = tabs::open_or_show(app, id);
        sleep(Duration::from_millis(2500));
    }
    let (pad, hub) = (tabs::tab_label("pad"), tabs::tab_label("hub"));
    res["pad_emit"] = ask(app, &pad, "probe_emit", "window.__TAURI__.event.emit('status', { text: '패드가-흉내낸-글', level: 'error' }).then(() => __ergo.report('probe_emit', { ok: true }), (e) => __ergo.report('probe_emit', { ok: false, error: String(e) }))");
    sleep(Duration::from_millis(800));
    res["hub_saw_it"] = ask(app, &hub, "probe_seen", "__ergo.report('probe_seen', { seen: document.body.innerText.includes('패드가-흉내낸-글') })");
}

pub fn run(app: AppHandle, phase: &str, out: &Path) {
    let mut res = json!({ "phase": phase });
    match phase {
        "emit" => emit_phase(&app, &mut res),
        "race" => race_phase(&app, &mut res),
        "quit" => quit_phase(&app, &mut res),
        "closeflush" => closeflush_phase(&app, &mut res),
        "set" | "set-max" => {
            for id in ["note", "pad", "hub"] {
                if let Err(e) = tabs::open_or_show(&app, id) {
                    res["error"] = json!(format!("{id}: {e}"));
                }
                sleep(Duration::from_millis(1500));
            }
            let _ = tabs::open_or_show(&app, "pad"); // 마지막에 보던 탭
            if let Some(w) = app.get_window(tabs::MAIN) {
                let _ = w.set_size(PhysicalSize::new(960u32, 620u32));
                let _ = w.set_position(PhysicalPosition::new(130, 90));
                sleep(Duration::from_millis(1200));
                if phase == "set-max" {
                    let _ = w.maximize();
                    sleep(Duration::from_millis(2500));
                }
            }
            let (open, active) = tabs::snapshot(&app);
            res["window"] = window_json(&app);
            res["opened"] = json!(open);
            res["active"] = json!(active);
            sleep(Duration::from_millis(1000));
        }
        "check" => {
            // 되살릴 탭 수: 기억한 목록에서 없는 탭·찾기 탭·꺼 둔 탭을 뺀 것에, 처음 보일 탭이 목록에 없으면 그것을 더한다
            let shell = app.state::<tabs::Shell>();
            let saved = app.state::<crate::state::Persist>().tabs();
            let off = app.state::<crate::state::Persist>().tabs_off();
            let mut wanted: Vec<String> = saved.open.iter().filter(|i| shell.can_start(i, &off)).cloned().collect();
            if let Some(f) = shell.start_tab(saved.active.as_deref(), &saved.open, &off).filter(|f| !wanted.contains(f)) {
                wanted.push(f);
            }
            let want = wanted.len();
            let end = Instant::now() + Duration::from_secs(45);
            while Instant::now() < end && tabs::snapshot(&app).0.len() < want {
                sleep(Duration::from_millis(200));
            }
            sleep(Duration::from_millis(2500)); // 마지막 탭이 만들어진 뒤 자리 잡을 때까지
            let (open, active) = tabs::snapshot(&app);
            let mut labels = vec![tabs::BAR.to_string()];
            labels.extend(open.iter().map(|i| tabs::tab_label(i)));
            res["wanted_open"] = json!(want);
            res["window"] = window_json(&app);
            res["opened"] = json!(open);
            res["active"] = json!(active);
            res["webviews"] = webviews(&app, &labels);
            res["saved_file"] = json!(app.state::<crate::state::Persist>().file().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()));
        }
        other => res["error"] = json!(format!("모르는 단계: {other}")),
    }
    let _ = std::fs::write(out, serde_json::to_string_pretty(&res).unwrap_or_default());
    // 화면 캡처용: ERGO_STATE_PROBE_HOLD_MS 가 있으면 결과를 쓴 뒤 그만큼 살려 둔다(없으면 바로 끝)
    if let Some(ms) = std::env::var("ERGO_STATE_PROBE_HOLD_MS").ok().and_then(|v| v.parse::<u64>().ok()) {
        sleep(Duration::from_millis(ms.min(300_000)));
    }
    app.exit(0);
}
