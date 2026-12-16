//! 한 곳에서 찾기 탭 시험(`--bench-search`, R0726 연동 3단계) — 지어낸 노트(--vault)·패드 문서(--pad-folder 의 `축/a.odboard`)·허브 할 일(--hub-data)만 쓴다(R0739: 요청함·자료실 몫은 걷었다).
//! 화면은 그 탭 웹뷰 DOM 으로, 단축키는 보이는 노트 탭에서 키 이벤트를 쏴서, 열기·Esc 는 껍데기의 보이는 탭이 바뀌는지로 본다.
//! `ERGO_BENCH_SEARCH_SHOTS=<폴더>` 가 있으면 끝에 화면 캡처 모드(밝게·어둡게는 실행마다 `--theme`): `search-<폭>-<모습>` 마다 `ready-` 를 쓰고 `ack-` 가 생길 때까지 기다린다.
use super::*;
use std::path::Path;
use tauri::Manager;
use tauri_plugin_fs::FsExt;

/// 시험이 쓰는 찾을 말 — 세 곳 모두 이 낱말을 갖게 지어 둔다
const WORD: &str = "변수";

/// 찾기 단축키의 X 키 이름들(`page_init.js` 의 `SEARCH_CHORD` 를 그대로 읽는다 — 시험이 따로 키를 쥐지 않게). 예: `ctrl+shift+.` → Control_L Shift_L period
fn hotkey_keysyms() -> String {
    let src = include_str!("../page_init.js");
    let chord = src.split("const SEARCH_CHORD = \"").nth(1).and_then(|r| r.split('"').next()).expect("SEARCH_CHORD");
    chord
        .split('+')
        .map(|t| match t {
            "ctrl" => "Control_L",
            "shift" => "Shift_L",
            "space" => "space",
            "/" => "slash",
            "." => "period",
            ";" => "semicolon",
            "," => "comma",
            "\\" => "backslash",
            "[" => "bracketleft",
            "]" => "bracketright",
            "`" => "grave",
            k => k,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 진짜 키(밖의 도우미 `test/xtest_keys.py` 가 XTEST 로 누른다)로 `program` 을 치고 끝나길 기다린다. 도우미 폴더(`ERGO_BENCH_KEYS`)가 없으면 None — 그때는 합성 이벤트로만 본다.
/// 키는 포커스가 있는 곳으로 간다: 부르기 전에 창과 (있으면) 그 웹뷰에 초점을 줘 둔다.
fn real_keys(ctx: &Ctx, focus_label: Option<&str>, name: &str, program: &str) -> Option<bool> {
    let dir = std::env::var_os("ERGO_BENCH_KEYS").map(std::path::PathBuf::from)?;
    if let Some(w) = ctx.app.get_window(MAIN) {
        let _ = w.set_focus();
    }
    if let Some(wv) = focus_label.and_then(|l| ctx.app.get_webview(l)) {
        let _ = wv.set_focus();
    }
    sleep(Duration::from_millis(300));
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join(format!("ready-{name}")), program);
    let end = Instant::now() + Duration::from_secs(25);
    while Instant::now() < end && !dir.join(format!("ack-{name}")).exists() {
        sleep(Duration::from_millis(50));
    }
    sleep(Duration::from_millis(300));
    Some(dir.join(format!("ack-{name}")).exists())
}

fn seed(ids: &[String]) -> Value {
    let mut made = json!({});
    if ids.iter().any(|i| i == "hub") {
        made["hub"] = match ergo_hub_plugin::link::task_new("가상 변수 확인", "가상 하중 변수 메모", &[]) {
            Ok(id) => json!(id),
            Err(e) => json!({ "error": e }),
        };
    }
    made
}

/// 찾기 탭 입력칸에 쓰고 Enter — 끝(`#status` 에 '찾았어요')까지 기다려 칸별 결과를 읽는다
fn query_js(q: &str) -> String {
    format!(
        r##"const t0 = Date.now(); const input = q("#q"); input.value = {q}; input.dispatchEvent(new KeyboardEvent("keydown", {{ key: "Enter", bubbles: true }}));
        const done = await until(() => /찾았어요/.test(txt(q("#status")) || ""), 9000);
        r.done = !!done; r.ms = Date.now() - t0; r.status = txt(q("#status"));
        r.groups = Object.fromEntries(qa(".grp").map((g) => [g.dataset.app, {{ n: g.querySelectorAll(".item").length, head: txt(g.querySelector("h2")), why: txt(g.querySelector(".why")), none: txt(g.querySelector(".muted:not(.more)")) }}]));
        r.chips = qa("#chips button").map((b) => txt(b));
        r.over = document.documentElement.scrollWidth > document.documentElement.clientWidth;"##,
        q = json!(q)
    )
}

pub fn run(ctx: &Ctx, ids: &[String], opts: &Opts) -> Value {
    let mut rows = serde_json::Map::new();
    let mut ok = true;
    let mut put = |name: &str, pass: bool, detail: Value| {
        ok &= pass;
        rows.insert(name.into(), json!({ "pass": pass, "detail": detail }));
    };
    // 0) 노트 탭이 지어낸 볼트(--vault)를 연 모습으로 — 사용자가 볼트를 고른 것과 같은 길(`openVault`)이고, 색인이 서야 노트 몫이 답한다
    if let (Some(vault), true) = (opts.vault.as_deref(), ids.iter().any(|i| i == "note")) {
        let _ = ctx.app.fs_scope().allow_directory(vault, true); // 사용자가 볼트 폴더를 고르면 범위가 더해지는 것과 같다(`vault_test` 는 더 뒤에 같은 일을 한다)
        let js = format!(
            r##"(async () => {{ try {{ const o = window.__odyssey; if (!o) throw new Error("__odyssey 없음"); await o.openVault({{ id: "vsearchbench", name: "시험 볼트", kind: "tauri", path: {} }}); const t = Date.now();
              while (Date.now() - t < 8000 && !(o.S.index && o.S.index.files.size >= 2)) await new Promise((r) => setTimeout(r, 50));
              __ergo.report("note_vault", {{ files: o.S.index ? o.S.index.files.size : -1 }}); }} catch (e) {{ __ergo.report("note_vault", {{ error: String(e && e.stack || e) }}); }} }})()"##,
            json!(vault.to_string_lossy())
        );
        let (label, t0) = (tab_label("note"), Instant::now());
        ctx.eval(&label, &js);
        let opened = ctx.store().find_after(&label, "note_vault", t0, Duration::from_secs(20)).map(|r| r.1);
        let dbg = ctx.ask(&label, "note_dbg", "__ergo.report('note_dbg', { od: typeof window.__odyssey, hasS: !!(window.__odyssey && window.__odyssey.S), vault: !!(window.__odyssey && window.__odyssey.S && window.__odyssey.S.vault), files: window.__odyssey && window.__odyssey.S && window.__odyssey.S.index ? window.__odyssey.S.index.files.size : -1, text: document.body.innerText.slice(0, 200) })");
        put("note_vault_opened", opened.as_ref().is_some_and(|v| v["files"].as_i64().unwrap_or(0) >= 2), json!({ "opened": opened, "dbg": dbg, "js": js }));
    }
    let made = seed(ids);
    put("seed", made["hub"].is_string(), made.clone());
    let shell = ctx.app.state::<Shell>();
    let active = || shell.active();

    // 1) 막대 [찾기] 단추(도구 탭)로 열고 → 한 번에 세 곳에서 찾는다
    let before = ids.iter().find(|i| *i != "search").cloned().unwrap_or_else(|| "note".into());
    let _ = tabs::open_or_show(&ctx.app, &before);
    sleep(Duration::from_millis(300));
    // 진짜 단추를 누르면 막대 웹뷰가 키보드 초점을 쥔다 — 같게 만든 뒤 누른다
    if let Some(b) = ctx.app.get_webview(BAR) {
        let _ = b.set_focus();
    }
    ctx.eval(BAR, "document.querySelector('#tools [data-tab=\"search\"]').click()");
    let end = Instant::now() + T3;
    while Instant::now() < end && active().as_deref() != Some("search") {
        sleep(Duration::from_millis(20));
    }
    // 진짜 키(XTEST)로 'abc' — 열리자마자 입력칸에 들어가야 한다(결함 찾기 1회차 1: 열려도 웹뷰 키보드 초점이 막대에 남아 키가 안 들어갔다)
    if let Some(acked) = real_keys(ctx, None, "bar-type", "type abc") {
        let r = ctx.dom("search", r##"r.q = q("#q").value; r.has = document.hasFocus(); r.ae = document.activeElement && document.activeElement.id; q("#q").value = "";"##, 5);
        put("bar_button_opens_search_with_real_keyboard_focus", acked && r["q"] == json!("abc"), r);
    }
    put("bar_button_opens_search", active().as_deref() == Some("search"), json!({ "active": active() }));
    // 오른쪽 도구는 찾기·설정(톱니) 둘(R0746 나1), 팔레트 탭은 막대 단추가 없다(hidden) — 둘 다 왼쪽 앱 줄(#tabs)에는 없다
    put("bar_search_is_a_tool_not_a_tab", ctx.ask(BAR, "tabs_dom", "__ergo.report('tabs_dom', {tools: document.querySelectorAll('.tools button').length, tabs_has_search: !!document.querySelector('#tabs [data-tab=\"search\"]'), tabs_has_settings: !!document.querySelector('#tabs [data-tab=\"settings\"]'), has_palette: !!document.querySelector('[data-tab=\"palette\"]')})").is_some_and(|v| v["tools"] == json!(2) && v["tabs_has_search"] == json!(false) && v["tabs_has_settings"] == json!(false) && v["has_palette"] == json!(false)), Value::Null);
    sleep(Duration::from_millis(500));
    let r = ctx.dom("search", &query_js(WORD), 14);
    let g = |app: &str| r["groups"][app]["n"].as_u64().unwrap_or(0);
    put("finds_in_all_three", r["done"] == json!(true) && ["note", "pad", "hub"].iter().all(|a| g(a) >= 1), r.clone());
    // 결과가 있는 칸에 '맞는 것이 없어요' 가 같이 뜨지 않는다(결함 찾기 2회차 1 — 뜻으로 찾기 때 늘린 `more` 줄이 else 를 가로챘다)
    let said_none = |a: &str| r["groups"][a]["none"].as_str().is_some_and(|t| t.contains("맞는 것이 없어요"));
    put("a_group_with_results_does_not_say_none", ["note", "pad", "hub"].iter().all(|a| g(a) == 0 || !said_none(a)), r["groups"].clone());
    put("fits_the_width", r["over"] == json!(false), r["over"].clone());
    put("fast_enough", r["ms"].as_u64().unwrap_or(99_999) < 2500, r["ms"].clone());
    // 상태 줄: 1초 안은 ms 로(전엔 50ms 미만이 '0.0초' 로 보였다 — 결함 찾기 1회차 13)
    let status = r["status"].as_str().unwrap_or("");
    put("status_shows_ms_under_one_second", status.contains("ms") && !status.contains("0.0초"), json!({ "status": status }));
    // 입력칸에서 ↓ 한 번이면 첫 결과로(전엔 같은 키가 입력칸 처리기와 문서 처리기에서 두 번 처리돼 둘째 결과로 갔다 — 3)
    let nav = ctx.dom("search", r##"q("#q").focus(); q("#q").dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true })); r.idx = qa("#results .item").indexOf(document.activeElement); r.n = qa("#results .item").length; q("#q").focus();"##, 5);
    put("arrow_down_from_the_input_goes_to_the_first_result", nav["idx"] == json!(0) && nav["n"].as_u64().unwrap_or(0) >= 2, nav);
    // 낱말이 8개를 넘으면 화면이 알려 준다(전엔 9번째부터 말없이 버렸다 — 12)
    let many = ctx.dom("search", &query_js("변수 a b c d e f g h"), 14);
    put("more_than_eight_words_is_announced", many["status"].as_str().is_some_and(|s| s.contains("8개까지")), json!({ "status": many["status"] }));

    // 2) 결과를 누르면 그 앱 탭으로 건너간다(패드·허브·노트 — 앱마다 한 번씩), 돌아와서 Esc 는 이전 탭
    let mut opened = serde_json::Map::new();
    for (app, tab) in [("pad", "pad"), ("hub", "hub"), ("note", "note")] {
        if !ids.iter().any(|i| i == tab) {
            continue;
        }
        let _ = tabs::open_or_show(&ctx.app, "search");
        sleep(Duration::from_millis(250));
        ctx.dom("search", &query_js(WORD), 14);
        ctx.dom("search", &format!(r##"const b = q('.grp[data-app="{app}"] .item'); if (b) b.click(); await new Promise((x) => setTimeout(x, 200));"##), 6);
        let end = Instant::now() + Duration::from_secs(8);
        while Instant::now() < end && active().as_deref() != Some(tab) {
            sleep(Duration::from_millis(50));
        }
        opened.insert(app.into(), json!(active()));
    }
    let all_open = opened.iter().all(|(app, v)| v.as_str() == Some(app.as_str()));
    put("click_opens_the_app_tab", all_open, Value::Object(opened));

    // 3) 단축키: 보이는 노트 탭에서 눌렀을 때 찾기 탭이 열리고 입력칸에 초점이 간다 → Esc 로 이전 탭.
    //    도우미가 있으면 진짜 키(XTEST)로 누르고 'xyz' 를 쳐 입력칸에 들어가는지까지 본다(DOM 의 activeElement 만 보면 키보드 초점이 안 가도 통과한다 — 결함 찾기 1회차 1). 없으면 합성 이벤트.
    let _ = tabs::open_or_show(&ctx.app, "note");
    sleep(Duration::from_millis(300));
    let keys = hotkey_keysyms();
    ctx.dom("search", r##"q("#q").value = "";"##, 5); // 앞 시험이 남긴 글을 지워 두어야 'xyz' 가 들어갔는지 보인다
    let real = real_keys(ctx, Some(&tab_label("note")), "hotkey", &format!("chord {keys}\nwait 1500\ntype xyz"));
    if real.is_none() {
        ctx.eval(&tab_label("note"), r##"window.dispatchEvent(new KeyboardEvent("keydown", { key: ">", code: "Period", ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true }))"##);
    }
    let end = Instant::now() + T3;
    while Instant::now() < end && active().as_deref() != Some("search") {
        sleep(Duration::from_millis(20));
    }
    let hot = active().as_deref() == Some("search");
    sleep(Duration::from_millis(400));
    let focus = ctx.dom("search", r##"r.focus = document.activeElement && document.activeElement.id; r.q = q("#q").value; r.has = document.hasFocus();"##, 5);
    let typed = real.is_none() || focus["q"] == json!("xyz");
    put("hotkey_opens_search_with_focus", hot && focus["focus"] == json!("q") && typed, json!({ "active": active(), "focus": focus["focus"], "keys": keys, "real": real, "typed": focus["q"], "has_focus": focus["has"] }));
    ctx.dom("search", r##"document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); await new Promise((x) => setTimeout(x, 300));"##, 5);
    let end = Instant::now() + T3;
    while Instant::now() < end && active().as_deref() == Some("search") {
        sleep(Duration::from_millis(20));
    }
    put("esc_returns_to_the_previous_tab", active().as_deref() == Some("note"), json!({ "active": active() }));

    // 4) 없는 낱말 — 세 곳 모두 '맞는 것이 없어요'
    let _ = tabs::open_or_show(&ctx.app, "search");
    sleep(Duration::from_millis(300));
    let none = ctx.dom("search", &query_js("전혀없는낱말zqx"), 14);
    put("no_results_is_calm", none["done"] == json!(true) && ["note", "pad", "hub"].iter().all(|a| none["groups"][a]["n"] == json!(0)), none.clone());

    // 4b) 뜻으로 찾기(R0740) — 모델 폴더(`ERGO_EMBED_MODEL`)가 있으면 낱말이 달라도 뜻이 가까운 것이 나오고 '뜻' 표지가 붙는다. 없으면 글자 찾기는 그대로고 화면이 '쓸 수 없어요' 라고 알린다.
    // 모델이 켜졌는지는 환경변수가 아니라 앱 응답(`sense.status`)으로 본다 — 앱이 모델을 못 올려도 환경변수만 보면 시험이 통과로 읽힌다(결함 찾기 7).
    // 환경변수는 기대값일 뿐이다: 모델 폴더를 줬는데 앱이 꺼져 있으면 실패.
    let expect_on = std::env::var_os("ERGO_EMBED_MODEL").is_some_and(|d| Path::new(&d).is_dir());
    let js = query_js("가상 부하 파라미터 기록")
        + r##"r.via = qa("#results .item .via").map((b) => txt(b)); r.items = qa("#results .item").length;
        try { const a = await __ergo.invoke("ergo_search", { token: "bench-sense", q: "가상 부하 파라미터 기록", limit: 5 }); r.sense = a.sense; } catch (e) { r.sense_err = String(e); }"##;
    let sense = ctx.dom("search", &js, 20);
    let model_on = matches!(sense["sense"]["status"].as_str(), Some("ok" | "partial"));
    let via: Vec<&str> = sense["via"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let status = sense["status"].as_str().unwrap_or("");
    put(
        "sense_search_marks_by_meaning_when_the_model_is_there_and_says_so_when_not",
        sense["done"] == json!(true) && sense["over"] == json!(false) && model_on == expect_on && sense["sense"].is_object()
            && if model_on { via.iter().any(|v| v.contains('뜻')) && !status.contains("쓸 수 없어요") } else { via.is_empty() && status.contains("뜻으로 찾기는 쓸 수 없어요") },
        json!({ "model_on": model_on, "expect_on": expect_on, "sense": sense["sense"], "via": via, "items": sense["items"], "status": status, "ms": sense["ms"] }),
    );

    // 5) 응답 없음 — 노트 탭의 답을 막으면(진짜 길 그대로) 노트만 '응답 없음', 나머지는 먼저 오고 전체는 3초 안
    ctx.eval(&tab_label("note"), "window.__ergoSearchReal = window.__ergoSearch; window.__ergoSearch = () => {};");
    let slow = ctx.dom("search", &query_js(WORD), 14);
    let note_chip = slow["chips"].as_array().and_then(|c| c.iter().find(|t| t.as_str().is_some_and(|t| t.starts_with("노트")))).and_then(Value::as_str).unwrap_or("").to_string();
    put(
        "unresponsive_provider_shows_no_answer_and_the_rest_stay",
        // 뜻으로 찾기가 켜져 있으면 노트의 글자 찾기가 늦어도 뜻으로 찾은 노트 줄은 보인다 — 그때 노트 칩은 '응답 없음' 대신 '일부만'(R0740)
        slow["done"] == json!(true) && (note_chip.contains("응답 없음") || (model_on && note_chip.contains("일부만"))) && g_of(&slow, "pad") >= 1 && g_of(&slow, "hub") >= 1 && slow["ms"].as_u64().unwrap_or(99_999) < 3500,
        slow.clone(),
    );

    // 6) 권한: 찾기 명령은 찾기 탭만 — 표(PROBES)가 따로 본다. 여기서는 찾기 탭이 링크 복사·미리보기를 못 부르는지 한 번 더
    let probe = ctx.ask(&tab_label("search"), "probe_search", r##"(async () => { const o = {}; for (const c of ["ergo_link_of", "ergo_peek", "ergo_task_new", "pad_folder_state"]) { try { await __ergo.invoke(c, {}); o[c] = "ok"; } catch (e) { o[c] = String(e); } } __ergo.report('probe_search', o); })()"##);
    let denied = probe.as_ref().is_some_and(|p| ["ergo_link_of", "ergo_peek", "ergo_task_new", "pad_folder_state"].iter().all(|c| p[c].as_str().is_some_and(|s| s.contains("not allowed"))));
    put("search_tab_has_no_copy_or_other_commands", denied, probe.unwrap_or(Value::Null));

    // 화면 캡처 모드(밝게·어둡게는 실행마다 --theme) — 결과 있음 · 없음 · 응답 없음, 960 과 폰 폭 360
    if let Some(dir) = std::env::var_os("ERGO_BENCH_SEARCH_SHOTS").map(std::path::PathBuf::from) {
        shots(ctx, &dir);
    }
    json!({ "pass": ok, "detail": rows })
}

fn hold(dir: &Path, name: &str) {
    let _ = fs::write(dir.join(format!("ready-{name}")), "");
    let end = Instant::now() + Duration::from_secs(25);
    while Instant::now() < end && !dir.join(format!("ack-{name}")).exists() {
        sleep(Duration::from_millis(100));
    }
}

fn g_of(r: &Value, app: &str) -> u64 {
    r["groups"][app]["n"].as_u64().unwrap_or(0)
}

fn shots(ctx: &Ctx, dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let win = ctx.app.get_window(MAIN).expect("주 창");
    let _ = win.set_min_size(Some(LogicalSize::new(360.0, 400.0)));
    for w in [960.0, 360.0] {
        let _ = win.set_size(LogicalSize::new(w, 760.0));
        sleep(Duration::from_millis(700));
        let _ = tabs::open_or_show(&ctx.app, "search");
        sleep(Duration::from_millis(700));
        // 노트 탭의 답을 되살려(앞 시험이 막아 두었다) 결과 있음 → 결과 없음 → 노트가 응답 없음, 세 모습
        let note = tab_label("note");
        ctx.eval(&note, "if (window.__ergoSearchReal) window.__ergoSearch = window.__ergoSearchReal;");
        let _ = ctx.dom("search", &query_js(WORD), 14);
        hold(dir, &format!("search-{w:.0}-results"));
        let _ = ctx.dom("search", &query_js("전혀없는낱말zqx"), 14);
        hold(dir, &format!("search-{w:.0}-noresults"));
        ctx.eval(&note, "window.__ergoSearch = () => {};");
        let _ = ctx.dom("search", &query_js(WORD), 14);
        hold(dir, &format!("search-{w:.0}-timeout"));
    }
}
