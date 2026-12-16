//! 설정이 볼트로 모이는 길 시험(`--bench-vault-settings <seed|probe|change>`, R0743) — `--bench-tabs note,pad,settings` 가 필요하다. 파일 쪽 검사는 밖(test/vault_check.py `vs-*` 와 run-linux.sh `vault-settings` 변형)이 한다.
//!  · seed   — 볼트를 쓰지 않는 실행에서 노트·패드 탭 localStorage 에 지어낸 설정 값을 심는다(다음 실행이 '옛 자리 값'으로 읽는다)
//!  · probe  — 두 탭이 지금 읽는 설정 칸 값·껍데기가 읽는 `update_on_start`·껍데기 볼트 상태(`vault_state`)를 적는다. 노트가 볼트를 열 때의 알림 글도 본 만큼 적는다
//!  · change — 칸을 화면 쪽 길(localStorage·설정 탭 명령)로 바꾼다 — 볼트 파일에 쓰였는지는 밖이 읽는다(`update_on_start` 는 이 PC 의 `settings.json` 으로 간다)
use super::*;
use tauri_plugin_fs::FsExt;

use crate::vault_settings::{NOTE_KEYS, PAD_KEYS};

fn seed_value(k: &str) -> String {
    format!("seed:{k}")
}

fn read_js(keys: &[&str]) -> String {
    format!("r.v = {{}}; for (const k of {}) r.v[k] = localStorage.getItem(k);", json!(keys))
}

pub fn run(ctx: &Ctx, ids: &[String], opts: &Opts) -> Value {
    let phase = opts.vault_settings.clone().unwrap_or_default();
    let has = |t: &str| ids.iter().any(|i| i == t);
    if !has("settings") || !has("note") || !has("pad") {
        return json!({ "pass": false, "error": "--bench-tabs 에 note·pad·settings 가 있어야 한다" });
    }
    let mut out = json!({ "phase": phase });
    let mut ok = true;
    let mut bad = |what: &str, v: &Value| {
        if v["error"].is_string() || v["ok"] == json!(false) {
            ok = false;
            eprintln!("[bench vault-settings] {what}: {v}");
        }
    };
    match phase.as_str() {
        "seed" => {
            // `--vault <폴더>` 가 있으면 노트가 그 폴더를 볼트로 연 모습을 만든다(사용자가 [PC 폴더를 볼트로 열기] 를 고른 것과 같은 길) — 노트가 열자마자 쓰는 `.odyssey/` 를 노트 자기 길(`S.vault.mkdir`)로 만들어
            // 자동 지정 후보의 '노트 볼트 표지'가 생기게 한다. 범위 파일(`.persisted-scope`)은 이 열기 때 플러그인이 쓴다
            let marker = match &opts.vault {
                Some(dir) => {
                    let path = dir.to_string_lossy().into_owned();
                    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let _ = ctx.app.fs_scope().allow_directory(dir, true);
                    let js = format!(
                        "const root = {p}; const mine = () => !!(window.__odyssey && window.__odyssey.S && window.__odyssey.S.vault && window.__odyssey.S.vault.root === root); if (!mine()) window.__ergoOpenVault(root, {n}); r.opened = !!(await until(mine, 20000)); if (r.opened) {{ await window.__odyssey.S.vault.mkdir('.odyssey'); r.marker = await window.__odyssey.S.vault.exists('.odyssey'); }}",
                        p = json!(path),
                        n = json!(name)
                    );
                    let m = ctx.dom("note", &js, 40);
                    bad("note_marker", &m);
                    m["marker"].clone()
                }
                None => Value::Null,
            };
            out["note_marker"] = marker;
            for (tab, keys) in [("note", &NOTE_KEYS[..]), ("pad", &PAD_KEYS[..])] {
                let body = keys.iter().map(|k| format!("localStorage.setItem({}, {});", json!(k), json!(seed_value(k)))).collect::<String>() + &read_js(keys);
                let r = ctx.dom(tab, &body, 8);
                bad(tab, &r);
                out[tab] = r["v"].clone();
            }
        }
        "change" => {
            // 화면이 쓰는 길 그대로 — setItem·removeItem 이 볼트 파일에 따라 쓰여야 한다(settings_init.js 가 감싼다)
            let r = ctx.dom("note", r#"localStorage.setItem("odyssey.rawEdit", "changed-live"); localStorage.removeItem("ergo.ink.tool"); localStorage.setItem("odyssey.card", "changed-card"); await new Promise((x) => setTimeout(x, 800));"#, 8);
            bad("note", &r);
            let r = ctx.dom("pad", r#"localStorage.setItem("padWbDock", "changed-dock"); await new Promise((x) => setTimeout(x, 800));"#, 8);
            bad("pad", &r);
            let r = ctx.call("settings", "update_set", json!({ "values": { "update_on_start": true } }));
            bad("update_set", &r);
            out["update_set"] = json!(r["ok"]);
            sleep(Duration::from_millis(500));
        }
        "probe" => {}
        other => return json!({ "pass": false, "error": format!("모르는 단계: {other}") }),
    }
    if phase != "seed" {
        // 노트가 볼트를 열 때 알림 글이 오는 길(`vault_report`) — 시작 때 이미 지나갔을 수 있어 화면에 남은 알림을 본 만큼 적는다(정보)
        let t0 = Instant::now();
        let label = tab_label("note");
        ctx.eval(&label, r#"(async () => { await new Promise((x) => setTimeout(x, 300)); __ergo.report("vs_toast", { toast: [...document.querySelectorAll(".otoast-text, .toast")].map((e) => e.textContent).join(" | ") }); })();"#);
        out["toast(info)"] = ctx.store().find_after(&label, "vs_toast", t0, Duration::from_secs(10)).map(|r| r.1["toast"].clone()).unwrap_or(Value::Null);
        let st = ctx.call("settings", "vault_state", json!({}));
        bad("vault_state", &st);
        out["vault_state"] = st["value"].clone();
        let active = st["value"]["active"].is_string();
        for (tab, keys) in [("note", &NOTE_KEYS[..]), ("pad", &PAD_KEYS[..])] {
            let r = ctx.dom(tab, &read_js(keys), 8);
            bad(tab, &r);
            out[tab] = r["v"].clone();
        }
        // 노트가 볼트를 열었으면 색인에 `.ergo` 아래 파일(설정 파일 포함)이 하나도 없어야 한다 — 색인·검색·동기화에 안 실린다
        let idx = ctx.dom("note", &format!("const want = {active}; if (want) await until(() => window.__odyssey && window.__odyssey.S && window.__odyssey.S.vault && window.__odyssey.S.index && window.__odyssey.S.index.files.size > 0, 20000); const S = window.__odyssey && window.__odyssey.S; r.root = S && S.vault ? S.vault.root : null; r.total = S && S.index ? S.index.files.size : -1; r.dot_ergo_files = S && S.index ? [...S.index.files.keys()].filter((p) => p.startsWith('.ergo')).length : -1;"), 30);
        bad("note_index", &idx);
        out["note_index"] = json!({ "root": idx["root"], "total": idx["total"], "dot_ergo_files": idx["dot_ergo_files"] });
        out["colors"] = json!({ "env": std::env::var(ergo_common::app_colors::DIR_ENV).ok(), "path": ergo_common::app_colors::default_path().map(|p| p.to_string_lossy().into_owned()) });
        out["update_on_start"] = crate::update::read_settings().get("update_on_start").cloned().unwrap_or(Value::Null);
    }
    out["pass"] = json!(ok);
    out
}
