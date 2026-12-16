//! 한 볼트 시험(`--bench-vault <볼트> [--bench-vault-promote]`, R0739) — `--bench-tabs note,pad,hub,settings` 가 필요하고(`--vault-dir` 로 못박거나, 앞 실행이 설정에 적은 볼트를 읽는다), 볼트 밖 옛 자리(XDG_*·HOME 을 시험 폴더로 돌려 둔 곳)에 지어낸 자료가 있어야 한다.
//! 시작 때 복사가 됐는지(`vault_state`)·패드 폴더 기본값이 볼트 안 `패드/` 인지·허브 자료 폴더 환경변수·설정 탭 화면·노트가 `.ergo` 를 안 보이는지(목록·나무)·노트가 볼트를 열면 껍데기가 아는지를 본다.
//! 옛 자리가 그대로인지는 밖(run-linux.sh `vault` 변형의 python 검사)이 해시로 본다. `ERGO_BENCH_VAULT_SHOTS=<폴더>` 가 있으면 화면 캡처 모드(밝게·어둡게는 실행마다 `--theme`).
use super::*;
use std::path::Path;
use tauri_plugin_fs::FsExt;

/// 시험 모양: Forced = `--vault-dir` 로 못박음 · Saved = 설정 파일의 `vault_dir`(앞 실행이 정한 것) · Promote = 볼트가 아직 없는 첫 실행(노트가 연 폴더가 볼트로 올라가는 길)
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Forced,
    Saved,
    Promote,
}

pub fn run(ctx: &Ctx, ids: &[String], opts: &Opts) -> Value {
    let mut rows = serde_json::Map::new();
    let mut ok = true;
    let mut put = |name: &str, pass: bool, detail: Value| {
        ok &= pass;
        rows.insert(name.into(), json!({ "pass": pass, "detail": detail }));
    };
    let Some((dir, promote)) = opts.vault_check.clone() else {
        return json!({ "pass": false, "error": "--bench-vault <볼트> 가 필요하다" });
    };
    let mode = if promote { Mode::Promote } else if std::env::args().any(|a| a == "--vault-dir") { Mode::Forced } else { Mode::Saved };
    let has = |t: &str| ids.iter().any(|i| i == t);
    if !has("settings") || !has("note") || !has("pad") {
        return json!({ "pass": false, "error": "--bench-tabs 에 note·pad·settings 가 있어야 한다" });
    }
    let want_hub = dir.join(".ergo").join("hub");
    let docs = dir.join("패드");
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let saved_in_file = || crate::update::read_settings().get(crate::vault::KEY).cloned().unwrap_or(Value::Null);
    let open_in_note = |ctx: &Ctx| -> Value {
        let _ = tabs::open_or_show(&ctx.app, "note");
        let label = tab_label("note");
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let js = format!(
            r#"(async () => {{ const r = {{}}; try {{
  const wait = async (f, ms) => {{ const t0 = Date.now(); while (Date.now() - t0 < ms && !f()) await new Promise((x) => setTimeout(x, 100)); return f(); }};
  const mine = () => !!(window.__odyssey && window.__odyssey.S && window.__odyssey.S.vault && window.__odyssey.S.vault.root === {path});
  if (!mine()) window.__ergoOpenVault({path}, {name});
  r.opened = await wait(mine, 20000);
  r.toast = ""; await wait(() => (r.toast = [...document.querySelectorAll(".otoast-text, .toast")].map((e) => e.textContent).join(" | ")).includes("한 볼트"), 6000);
  await new Promise((x) => setTimeout(x, 600));
  const body = document.body.innerText;
  r.shows_pad = body.includes("패드"); r.shows_dot_ergo = body.includes(".ergo");
  r.files = [...window.__odyssey.S.index.files.keys()].filter((p) => p.startsWith(".ergo")).length;
  r.toast = [...document.querySelectorAll(".otoast-text, .toast")].map((e) => e.textContent).join(" | ");
}} catch (e) {{ r.error = String(e && e.stack || e); }} __ergo.report("vault_note", r); }})();"#,
            path = json!(text(&dir)),
            name = json!(name)
        );
        let t0 = Instant::now();
        ctx.eval(&label, &js);
        ctx.store().find_after(&label, "vault_note", t0, Duration::from_secs(45)).map(|r| r.1).unwrap_or(json!({ "error": "무응답" }))
    };
    let ui_js = r##"const note = q("#vault-note"), warn = q("#vault-warn");
r.dir = q("#vault-dir").value; r.pick_disabled = q("#vault-pick").disabled; r.clear_disabled = q("#vault-clear").disabled;
r.note = note.hidden ? null : txt(note); r.warn_hidden = warn.hidden; r.switch_hidden = q("#vault-switch").hidden;
r.pad_pick_disabled = q("#pad-pick").disabled; r.pad_clear_disabled = q("#pad-clear").disabled; r.pad_note = txt(q("#pad-note"));
r.no_desk = !document.getElementById("inbox-dir") && !document.getElementById("library-dir");"##;

    if mode == Mode::Promote {
        // 볼트가 아직 없다: 옛 자리를 그대로 쓰고(패드 폴더는 옛 저장값), 노트가 폴더를 열면 그 폴더가 볼트로 올라가 '다음에 켤 때' 적용을 기다린다 — 아무것도 아직 복사하지 않는다
        let st = ctx.call("settings", "vault_state", json!({}))["value"].clone();
        let pf = ctx.call("settings", "pad_folder_state", json!({}))["value"].clone();
        put(
            "first_run_has_no_vault_and_keeps_using_the_old_places",
            st["active"].is_null() && st["saved"].is_null() && st["pending"] == json!(false) && st["areas"] == json!([]) && pf["vault"].is_null() && pf["effective"].is_string() && pf["effective"] == pf["saved"],
            json!({ "state": st, "pad": pf }),
        );
        // 사용자가 노트의 [PC 폴더를 볼트로 열기] 로 폴더를 고르면 대화 상자가 그 폴더를 파일 접근 범위에 더한다 — 시험은 그 한 걸음만 대신한다
        let no_save_dir = (ctx.app.state::<ergo_pad_plugin::Options>().save_dir)(&ctx.app).is_none();
        put("first_run_pad_save_dialog_keeps_the_default", no_save_dir, json!({ "none": no_save_dir }));
        let _ = ctx.app.fs_scope().allow_directory(&dir, true);
        let nv = open_in_note(ctx);
        let after = ctx.call("settings", "vault_state", json!({}))["value"].clone();
        put(
            "note_folder_becomes_the_pending_vault_and_nothing_is_copied_yet",
            nv["opened"] == json!(true)
                && nv["toast"].as_str().is_some_and(|t| t.contains("한 볼트로 삼았어요"))
                && after["saved"] == json!(text(&dir))
                && after["active"].is_null()
                && after["pending"] == json!(true)
                && after["note"]["path"] == json!(text(&dir))
                && saved_in_file() == json!(text(&dir))
                && !dir.join(".ergo").join("migrated.json").exists()
                && !want_hub.exists()
                && !docs.exists(),
            json!({ "note": nv, "state": after, "file": saved_in_file() }),
        );
        let _ = tabs::open_or_show(&ctx.app, "settings"); // 다시 보일 때 스스로 다시 읽는지(`__ergoShown`) — 시험이 읽기를 대신 시키지 않는다
        let ui = ctx.dom("settings", &format!("await new Promise((x) => setTimeout(x, 500)); {ui_js}"), 8);
        put(
            "settings_says_it_applies_next_start",
            ui["dir"] == json!(text(&dir)) && ui["pick_disabled"] == json!(false) && ui["clear_disabled"] == json!(false) && ui["note"].as_str().is_some_and(|n| n.contains("다음에 켤 때")) && ui["pad_pick_disabled"] == json!(false),
            ui,
        );
        if let Some(shots_dir) = shots_dir() {
            promote_shots(ctx, &shots_dir);
        }
        return json!({ "pass": ok, "detail": rows });
    }

    // 1) 껍데기가 아는 상태 — 설정 탭이 부르는 명령으로(권한 길까지 같이 본다)
    let st = ctx.call("settings", "vault_state", json!({}));
    let v = st["value"].clone();
    let names: Vec<&str> = v["areas"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect()).unwrap_or_default();
    put(
        "state_is_the_vault_and_copied_three_areas",
        st["ok"] == json!(true)
            && v["active"] == json!(text(&dir))
            && v["forced"] == json!(mode == Mode::Forced)
            && v["pending"] == json!(false)
            && v["missing"] == json!(false)
            && ["hub", "pad-data", "pad-docs"].iter().all(|n| names.contains(n))
            && v["areas"].as_array().is_some_and(|a| a.iter().all(|x| x["status"] == json!("copied"))),
        v.clone(),
    );
    let pf = ctx.call("settings", "pad_folder_state", json!({}));
    put(
        "pad_folder_defaults_to_the_vault_pad_dir",
        pf["value"]["effective"] == json!(text(&docs)) && pf["value"]["vault"] == json!(text(&docs)) && docs.is_dir(),
        pf["value"].clone(),
    );

    // 패드 저장 대화상자의 처음 폴더 = <볼트>/패드(대화상자 자체는 헤드리스에서 못 열어, 껍데기가 패드 플러그인에 준 함수 값을 본다)
    let save_dir = (ctx.app.state::<ergo_pad_plugin::Options>().save_dir)(&ctx.app);
    put("pad_save_dialog_starts_in_the_vault_pad_dir", save_dir.as_deref() == Some(docs.as_path()), json!({ "save_dir": save_dir.as_deref().map(text), "want": text(&docs) }));

    // 2) 디스크 모양 — 허브 환경변수·볼트 안 폴더·복사 기록
    let rec: Value = fs::read_to_string(dir.join(".ergo").join("migrated.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    put(
        "layout_on_disk",
        std::env::var_os("ERGOHUB_USER_DIR").map(std::path::PathBuf::from).as_deref() == Some(want_hub.as_path())
            && want_hub.is_dir()
            && dir.join(".ergo").join("pad").is_dir()
            && rec.as_object().is_some_and(|m| m.len() == 3)
            && !dir.join(".ergo").join("hub.copying").exists(),
        json!({ "env": std::env::var("ERGOHUB_USER_DIR").ok(), "record": rec }),
    );

    // 3) 노트: 파일 목록에 `.ergo` 가 없다(디스크에는 있다) — 노트가 쓰는 같은 명령
    let listed = ctx.call("note", "plugin:note|vault_list", json!({ "root": text(&dir) }));
    let paths: Vec<String> = listed["value"].as_array().map(|a| a.iter().filter_map(|x| x["path"].as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let probe_on_disk = dir.join(".ergo").join("probe.md").is_file();
    put(
        "note_list_skips_dot_ergo_but_keeps_pad_docs",
        listed["ok"] == json!(true) && !paths.is_empty() && !paths.iter().any(|p| p.starts_with(".ergo") || p.contains("/.ergo/")) && paths.iter().any(|p| p.ends_with("a.odboard")) && probe_on_disk,
        json!({ "count": paths.len(), "probe_md_on_disk": probe_on_disk, "sample": paths.iter().take(8).collect::<Vec<_>>() }),
    );

    // 4) 설정 탭 화면
    let ui = ctx.dom("settings", ui_js, 8);
    let forced = mode == Mode::Forced;
    put(
        "settings_screen_shows_the_vault_and_locks_the_pad_folder",
        ui["dir"] == json!(text(&dir))
            && ui["pick_disabled"] == json!(forced)
            && ui["clear_disabled"] == json!(forced)
            && ui["note"].as_str().is_some_and(|n| n.contains("옮긴 기록") && n.contains("허브") && n.contains("시험 인자") == forced)
            && ui["warn_hidden"] == json!(true)
            && ui["pad_pick_disabled"] == json!(true)
            && ui["pad_note"].as_str().is_some_and(|n| n.contains("한 볼트"))
            && ui["no_desk"] == json!(true),
        ui.clone(),
    );

    // 5) 노트가 이 볼트를 열면(껍데기가 열라고 한 길과 같다) 나무에 `.ergo` 가 안 보이고 `패드` 는 보이며, 껍데기가 노트가 연 볼트로 안다
    let nv = open_in_note(ctx);
    let after = ctx.call("settings", "vault_state", json!({}));
    put(
        "note_opens_the_vault_without_dot_ergo",
        nv["opened"] == json!(true) && nv["shows_pad"] == json!(true) && nv["shows_dot_ergo"] == json!(false) && nv["files"] == json!(0) && after["value"]["note"]["path"] == json!(text(&dir)) && after["value"]["note_differs"] == json!(false),
        json!({ "note": nv, "state_note": after["value"]["note"], "differs": after["value"]["note_differs"] }),
    );

    if let Some(shots_dir) = shots_dir() {
        shots(ctx, &shots_dir);
    }
    json!({ "pass": ok, "detail": rows })
}

fn shots_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("ERGO_BENCH_VAULT_SHOTS").map(std::path::PathBuf::from).filter(|d| !d.as_os_str().is_empty())
}

/// 첫 사용 모습 캡처 — 노트가 폴더를 한 볼트로 삼은 직후(알림 토스트)와, 다음에 켤 때 적용을 기다리는 설정 구역. 960 과 360
fn promote_shots(ctx: &Ctx, dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let win = ctx.app.get_window(MAIN).expect("주 창");
    let _ = win.set_min_size(Some(LogicalSize::new(360.0, 400.0)));
    for w in [960.0, 360.0] {
        let _ = win.set_size(LogicalSize::new(w, 760.0));
        sleep(Duration::from_millis(700));
        let _ = tabs::open_or_show(&ctx.app, "settings");
        sleep(Duration::from_millis(900));
        hold(dir, &format!("pending-settings-{w:.0}"));
    }
}

fn hold(dir: &Path, name: &str) {
    let _ = fs::write(dir.join(format!("ready-{name}")), "");
    let end = Instant::now() + Duration::from_secs(25);
    while Instant::now() < end && !dir.join(format!("ack-{name}")).exists() {
        sleep(Duration::from_millis(100));
    }
}

/// 화면 캡처 모드 — 노트(나무에 `.ergo` 없음·알림)·설정(한 볼트 줄·복사 기록), 960 과 폰 폭 360
fn shots(ctx: &Ctx, dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let win = ctx.app.get_window(MAIN).expect("주 창");
    let _ = win.set_min_size(Some(LogicalSize::new(360.0, 400.0)));
    for w in [960.0, 360.0] {
        let _ = win.set_size(LogicalSize::new(w, 760.0));
        sleep(Duration::from_millis(900));
        let _ = tabs::open_or_show(&ctx.app, "note");
        sleep(Duration::from_millis(900));
        hold(dir, &format!("vault-note-{w:.0}"));
        let _ = tabs::open_or_show(&ctx.app, "settings");
        sleep(Duration::from_millis(900));
        ctx.eval(&tab_label("settings"), "window.scrollTo(0, 0)");
        hold(dir, &format!("vault-settings-{w:.0}"));
    }
}
