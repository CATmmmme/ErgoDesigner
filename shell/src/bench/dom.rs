//! 화면 시험 공용 도우미(R0739 — 걷어낸 요청함·자료실 시험 `desk.rs` 에서 찾기 시험이 쓰던 것만 남김) — 그 탭 웹뷰에서 DOM 시험 글을 돌리고 보고를 받는다.
use super::*;

pub(super) const PRE: &str = r##"const q = (s) => document.querySelector(s), qa = (s) => [...document.querySelectorAll(s)];
const until = async (f, ms = 5000) => { const t = Date.now(); while (Date.now() - t < ms) { const v = f(); if (v) return v; await new Promise((r) => setTimeout(r, 50)); } return null; };
const fire = (e, v) => { e.value = v; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); };
const txt = (e) => (e ? e.textContent.replace(/\s+/g, " ").trim() : null);
const sure = async (label) => { const b = qa(".sure button").find((x) => x.textContent.trim() === label); if (!b) return false; b.click(); await new Promise((r) => setTimeout(r, 60)); const y = q(".sure button.danger"); if (!y) return false; y.click(); return true; };"##;

pub(super) fn script(body: &str) -> String {
    format!("(async () => {{ const r = {{}}; try {{ {PRE}\n{body}\n }} catch (e) {{ r.error = String(e && e.stack || e); }} __ergo.report('bench_dom', r); }})();")
}

impl Ctx {
    /// 그 탭 웹뷰에서 화면 시험 글을 돌리고 `desk_dom` 보고를 기다린다
    pub(super) fn dom(&self, tab: &str, body: &str, secs: u64) -> Value {
        let label = tab_label(tab);
        let t0 = Instant::now();
        self.eval(&label, &script(body));
        self.store().find_after(&label, "bench_dom", t0, Duration::from_secs(secs)).map(|r| r.1).unwrap_or(json!({ "error": "무응답" }))
    }
    /// 그 탭 웹뷰에서 껍데기 명령 하나(`{ok, value|error}`)
    pub(super) fn call(&self, tab: &str, cmd: &str, args: Value) -> Value {
        let label = tab_label(tab);
        let t0 = Instant::now();
        self.eval(&label, &INVOKE_JS.replace("%CMD%", &json!(cmd).to_string()).replace("%ARGS%", &args.to_string()));
        self.store().find_after(&label, "invoke_res", t0, Duration::from_secs(25)).map(|r| r.1).unwrap_or(json!({ "ok": false, "error": "무응답" }))
    }
}
