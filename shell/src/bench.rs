//! `ergo-designer --bench <out.json>` — 앱이 스스로 시험하고 재서 결과 JSON 을 남기고 끝낸다(사람 눈 없음).
//! 순서: 시작 → 탭 처음 열기 → 메모리 → 크기 바꾸기 → 전환 20회 → 권한 거절 → 막대 누르기 → 두 번째 실행(`--tab` 로 그 탭 열기) → 창 틀·트레이·X 숨기기 → (--share-write/--share-read 이면) 노트 자료 폴더 공유 → (--vault 이면) 노트 플러그인으로 지어낸 볼트 읽기.
use crate::{
    report::Store,
    sysmem,
    tabs::{self, tab_label, Shell, BAR, BAR_H, MAIN},
    tray,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use tauri::{AppHandle, LogicalSize, Manager};

mod dom;
mod search;
mod vault;
mod vsettings;

pub struct Share {
    /// true 면 노트 탭 웹뷰에 값을 쓰고, false 면 단독판이 남긴 값을 읽어 본다
    pub write: bool,
    pub token: String,
}

pub struct Opts {
    pub out: PathBuf,
    pub share: Option<Share>,
    /// 이 폴더를 볼트로 고른 것처럼 파일 범위에 더하고 노트 탭이 plugin:note 로 읽게 한다(지어낸 볼트)
    pub vault: Option<PathBuf>,
    /// false 면 볼트를 범위에 더하지 않고 단독판에서 가져온 범위만으로 읽는다(--vault-remembered)
    pub vault_add: bool,
    /// 시험할 탭을 이 목록으로 줄인다(--bench-tabs a,b — 기준 실측의 '노트+패드 두 탭' 값). 목록 밖 탭은 열지 않는다. 처음 보일 탭(--first)은 목록 안이어야 한다.
    pub tabs: Option<Vec<String>>,
    /// 패드 플러그인의 숨은 인쇄 창으로 빈 문서를 이 경로의 PDF 로 써 본다(--pad-pdf). 윈도에서만 파일이 생긴다
    pub pad_pdf: Option<PathBuf>,
    /// 허브 자료 폴더를 바꾼 시험 폴더(--hub-data). 있으면 허브 탭의 윈도 전용 기능(파일 클립보드·탐색기 열기)과 클립보드 왕복을 지어낸 파일로 본다 — 진짜 자료는 안 건드린다
    pub hub_data: Option<PathBuf>,
    /// `--pad-sym`: 패드 탭에서 기호 계산(solve) 한 번을 해 본다 — 실행 파일 옆 `sympy-runtime/`(또는 `PAD_SYMPY_RUNTIME`)이 있어야 통과
    pub pad_sym: bool,
    /// 실행 인자 `--tab <id>`(처음 보일 탭) — 있으면 처음 탭이 그 탭인지 본다
    pub tab: Option<String>,
    /// `--bench-colors`: 색 파일 `launcher` 줄 연결 시험
    pub colors: bool,
    /// `--bench-theme-share`: 밝게·어둡게 공유 시험
    pub theme_share: bool,
    /// `--bench-theme-share-ro`: 색 파일 폴더가 읽기 전용일 때의 공유(메모리로 입히기) 시험
    pub theme_share_ro: bool,
    /// `--bench-update <폴더>`: 업데이트 확인 폴더 시험
    pub update_dir: Option<PathBuf>,
    /// `--bench-pad-folder <단계> <폴더>`: 설정 탭 `패드 폴더` 시험(단계 set|keep|arg, 폴더 = 시험 패드 폴더 — 안에 `축/a.odboard`)
    pub pad_folder: Option<(String, PathBuf)>,
    /// `--bench-links2`: 앱 사이 링크 2단계(R0726) — 노트 탭의 `ergo_peek`(허브 있음·없음, 패드 안 연 문서·연 문서, 노트 링크 거절)와 노트·패드 탭의 `ergo_task_new`(자료 폴더에 파일이 생기고 허브 `ergo_peek` 로 읽힘)
    pub links2: bool,
    /// `--bench-search`: 한 곳에서 찾기 3단계(R0726) — 지어낸 노트·패드·허브에서 찾기·응답 없음·열기·단축키·Esc·권한(`ERGO_BENCH_SEARCH_SHOTS` 가 있으면 화면 캡처 모드)
    pub search: bool,
    /// `--bench-vault <볼트> [--bench-vault-promote]`: 한 볼트(R0739) — `--vault-dir` 로 정한 볼트로 옛 자리 자료가 복사됐고 패드·허브·노트·설정 탭이 그 볼트를 따르는지(`ERGO_BENCH_VAULT_SHOTS` 가 있으면 화면 캡처 모드)
    pub vault_check: Option<(PathBuf, bool)>,
    /// `--bench-vault-settings <seed|probe|change>`: 설정이 볼트로 모이는 길(R0743) — `--bench-tabs note,pad,settings` 필요
    pub vault_settings: Option<String>,
}

const T30: Duration = Duration::from_secs(30);
const T3: Duration = Duration::from_secs(3);

/// 탭이 부를 수 있는지 보는 명령들. 허용 여부는 ACL 거절 글("not allowed")이 있나로만 가른다 — 허용된 명령이 인자 오류로 실패하는 것은 허용이다.
const PROBES: [&str; 58] = [
    "shell_tabs",
    "shell_switch_tab",
    "shell_status",
    "ergo_open",
    "ergo_link_of",
    "ergo_task_new",
    "ergo_peek",
    "ergo_pad_recent",
    "ergo_open_pad_file",
    "ergo_search",
    "ergo_search_back",
    "ergo_sense_doc",
    "ergo_sense_notes",
    "update_state",
    "pad_folder_state",
    "pad_folder_pick",
    "pad_folder_clear",
    "vault_state",
    "vault_pick",
    "vault_clear",
    "vault_use_note",
    "vault_report",
    "vault_current",
    "drawbom_import_state", // 예약(`drawbom_import_request`)은 인자 없이 불러도 몸체가 돌아 여기 넣지 않는다
    "ergo_settings_import",
    "ergo_settings_set",
    "sync_state",
    "sync_connect",
    "sync_set",
    "sync_link", // 노트 영역의 접속 정보(R0739 4c) — 노트 탭만
    "prefs_state",
    "prefs_set",
    "app_settings_state",
    "app_settings_open",
    "app_setting_set",
    "palette_state",
    "palette_run",
    "palette_back",
    "plugin:note|app_notices",
    "plugin:note|vault_list",
    "plugin:pad|perf_enabled",
    "plugin:hub|app_info",
    "plugin:hub|update_state",
    "plugin:hub|float_actions_take", // 떠 있는 창 명령(R0748) — 허브 탭이 받는 열한 가운데 몸체가 안전한 것(쌓인 일을 비울 뿐)
    "plugin:hub|float_tab_front",     // 허브 탭만 받는다 — 몸체는 그 탭 id 가 새 창에 있나 볼 뿐(없으면 거짓, 창을 안 만든다)
    "plugin:hub|float_can_open",      // 허브 탭만 — 몸체는 주인 잠금만 본다(창을 안 만든다)
    "plugin:hub|float_tab_list",      // 허브 탭만 — 몸체는 열린 새 창 목록을 읽을 뿐
    // 창을 만들거나 닫거나 일을 시키는 넷·맡기기는 허브 탭만 받는다 — 받는 쪽(허브 탭)도 몸체가 돌지 않게 틀린 모양의 인자(`PROBE_ARGS`)로 부른다. 다른 탭은 ACL 이 몸체 앞에서 거절해야 한다(R0748 결함 찾기 1회차 11)
    "plugin:hub|float_toolbox_open",
    "plugin:hub|float_tab_open",
    "plugin:hub|float_tab_forget",
    "plugin:hub|float_flush_all",
    "plugin:hub|float_task_edit",
    "plugin:hub|float_clock_set_on",   // 시계·회의 창 띄우기도 허브 탭만(탭 새 창 안의 할 일 탭도 부르지만 그 창은 따로 받는다) — 몸체가 돌지 않게 틀린 인자로
    "plugin:hub|float_meeting_open",
    "plugin:hub|float_toolbox_choose", // 나머지 float_* 는 떠 있는 창만 — 허브 탭을 포함해 모든 탭이 거절해야 한다(인자 `tool` 이 없어 받아도 몸체가 돌지 않는다)
    "plugin:event|emit",               // 이벤트 내보내기 — 패드 탭만 받는다. 허브 탭은 거절해야 한다(`float:ws`·`float:action` 은 Rust 가 낸다, R0748 결함 찾기 1회차 9). 인자에 `event` 가 없어 받아도 내보내지 않는다
    "plugin:fs|exists",
    "plugin:window|title",
];

/// 몸체가 돌면 창이 뜨거나 닫히거나 일이 걸리는 명령은 인자 모양을 틀리게 보내 역직렬화에서 멈추게 한다 — ACL 이 허용하는 웹뷰(허브 탭)도 부작용이 없다. 허용 여부는 거절 글 유무로만 가르므로 결과는 같다
const PROBE_ARGS: &str = r#"{
  "plugin:hub|float_toolbox_open": { "side": 1 },
  "plugin:hub|float_tab_open": {},
  "plugin:hub|float_tab_forget": {},
  "plugin:hub|float_flush_all": { "saveOnly": "probe", "waitMs": "probe" },
  "plugin:hub|float_task_edit": {},
  "plugin:hub|float_clock_set_on": { "on": "probe" },
  "plugin:hub|float_meeting_open": {}
}"#;

/// `%ACTIVE%` 는 지금 보이는 탭 id(막대가 shell_switch_tab 을 불러도 아무것도 안 바뀌게), `%CMDS%` 는 PROBES, `%ARGS%` 는 PROBE_ARGS.
const PROBE_JS: &str = r#"(async () => {
  const r = {}, A = %ARGS%;
  for (const c of %CMDS%) {
    try { await __ergo.invoke(c, A[c] || { id: "%ACTIVE%", label: "main" }); r[c] = "ok"; }
    catch (e) { r[c] = "err: " + String(e); }
  }
  __ergo.report("probe", r);
})();"#;

/// 앱 사이 링크 시험(7c)의 웹 쪽 조각. 도착 시험은 받는 탭의 `__ergoLink` 를 보고하는 가짜로 바꿔 두고(끝나면 되돌린다) 껍데기가 그 탭에 값을 건네는지만 본다 — 앱 화면이 값으로 하는 일은 각 앱 저장소 시험이 본다.
const LINK_SPY_JS: &str = "(() => { if (!window.__ergoLinkOrig) window.__ergoLinkOrig = window.__ergoLink; window.__ergoLink = (v) => __ergo.report('link_spy', v); })()";
const LINK_UNSPY_JS: &str = "(() => { if ('__ergoLinkOrig' in window) { window.__ergoLink = window.__ergoLinkOrig; delete window.__ergoLinkOrig; } })()";
const LINK_OPEN_JS: &str = r#"(async () => {
  try { await __ergo.invoke("ergo_open", { uri: %URI% }); __ergo.report("link_open", { ok: true }); }
  catch (e) { __ergo.report("link_open", { ok: false, error: String(e) }); }
})();"#;
/// 탭 웹뷰에서 껍데기 명령 하나를 부르고 결과(성공 값 또는 오류 글)를 보고한다
const INVOKE_JS: &str = r#"(async () => {
  const t0 = performance.now();
  try { const v = await __ergo.invoke(%CMD%, %ARGS%); __ergo.report("invoke_res", { ok: true, value: v, ms: performance.now() - t0 }); }
  catch (e) { __ergo.report("invoke_res", { ok: false, error: String(e), ms: performance.now() - t0 }); }
})();"#;
/// 패드 탭에 링크로 문서가 열렸는지: 영역이 그려지고 가리킨 영역(r1)이 밝아지는 것(`.ergo-flash`, 1.8초)을 짧게 쪼개 본다
const PAD_ARRIVE_JS: &str = r##"(async () => {
  const end = Date.now() + 5000; let flash = false, n = 0;
  while (Date.now() < end && !flash) {
    n = document.querySelectorAll("#regions .region").length;
    flash = !!document.querySelector('#regions [data-region-id="r1"].ergo-flash');
    if (!flash) await new Promise((r) => setTimeout(r, 40));
  }
  __ergo.report("pad_arrive", { regions: n, flash, title: document.title });
})();"##;
const LINK_OF_JS: &str = r#"(async () => {
  try { __ergo.report("link_of", { ok: true, uri: await __ergo.invoke("ergo_link_of", { path: %PATH%, region: %REGION% }) }); }
  catch (e) { __ergo.report("link_of", { ok: false, error: String(e) }); }
})();"#;

/// 껍데기 자체 화면의 모습을 읽는다(`--bench-colors`): 문서 뿌리의 테마·대표색 변수와 바탕색
const LOOK_JS: &str = r##"(() => {
  const r = document.documentElement, cs = getComputedStyle(r);
  __ergo.report("look", { theme: r.dataset.theme || null, mid: cs.getPropertyValue("--acc-mid").trim(), ink: cs.getPropertyValue("--acc-ink").trim(), bg: getComputedStyle(document.body).backgroundColor, text: getComputedStyle(document.body).color });
})();"##;

/// 막대 탭 아이콘의 지금 색(R0737): 탭마다 고리(r0~r2)·띠(b0~b2) stop 의 계산된 색 — 인라인으로 넣은 그림이 CSS 변수를 따르는지 본다
const ICON_JS: &str = r##"(() => {
  const out = {};
  for (const s of document.querySelectorAll("#tabs .ic")) {
    const id = [...s.classList].find((c) => c.startsWith("ic-")).slice(3);
    const st = (c) => { const e = s.querySelector("." + c); return e ? getComputedStyle(e).stopColor : null; };
    const tile = [...s.querySelectorAll('linearGradient[id$="-tile"] stop')].map((e) => getComputedStyle(e).stopColor);
    out[id] = { r: [st("r0"), st("r1"), st("r2")], b: [st("b0"), st("b1"), st("b2")], tile };
  }
  // 판 두 끝이 따라야 할 테마 판 색(theme.css --plate-a·b) — 같은 stop 요소에 칠해 본 값과 견준다
  const probe = (v) => { const e = document.createElementNS("http://www.w3.org/2000/svg", "stop"); e.style.stopColor = `var(${v})`; document.querySelector("#tabs .ic svg").appendChild(e); const c = getComputedStyle(e).stopColor; e.remove(); return c; };
  out.plate = document.querySelector("#tabs .ic svg") ? [probe("--plate-a"), probe("--plate-b")] : null;
  __ergo.report("icons", out);
})();"##;

/// 화면의 테마(밝게면 "light", 그 밖은 "dark") — 노트·패드·허브·껍데기 화면 모두 문서 뿌리 `data-theme` 이 밝게일 때만 "light" 다
const THEME_JS: &str = r##"(() => { __ergo.report("tlook", { theme: document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark" }); })();"##;
/// 탭 화면이 자기 설정에서 하는 그대로: 자기 플러그인의 `app_theme_set` 를 부른다(껍데기는 이 호출을 모른다 — 플러그인이 보내는 알림만 듣는다)
const THEME_SET_JS: &str = r##"(async () => {
  try { __ergo.report("tset", { ok: true, value: await __ergo.invoke("plugin:%APP%|app_theme_set", { theme: %THEME% }) }); }
  catch (e) { __ergo.report("tset", { ok: false, error: String(e) }); }
})();"##;

/// 설정 탭 화면 시험(`--bench-update`): [지금 확인] 을 누르고 결과 줄과 '새 판' 상자를 읽는다
const SETTINGS_UI_JS: &str = r##"(async () => {
  const $ = (id) => document.getElementById(id);
  $("dir").value = %DIR%; // 사용자가 폴더 칸에 적고 [지금 확인] 을 누르는 흐름
  $("check").click();
  const note = () => { const t = document.querySelector(".otoast-text"); return t ? t.textContent : ""; }; // 확인 결과는 공용 토스트(R0721) — 옆 줄(#status)은 진행 중 글만
  for (let i = 0; i < 100 && note() === ""; i++) await new Promise((r) => setTimeout(r, 100));
  __ergo.report("settings_ui", { status: note(), inline_cleared: $("status").textContent === "", found_visible: !$("found").hidden, found: $("found-text").textContent, apply_disabled: $("apply").disabled, version_line: $("ver").textContent, dir: $("dir").value, install: $("install").textContent });
})();"##;

/// 패드 화면이 진짜로 돌고 있는지(자동 확인 — 화면 대신 DOM 으로): 패드 어댑터(host.js)가 탭 안임을 알고, 화면 틀이 그려졌고, 인라인 style 속성이 패드 CSP 로 허용되며,
/// 접두 없는 예전 이름(`perf_enabled`·`doc_new`·`doc_close`)이 어댑터를 거쳐 plugin:pad 로 가는지 본다. 지어낸 빈 문서만 만들고 바로 닫는다.
const PAD_SCREEN_JS: &str = r##"(async () => {
  const r = { host: window.padHost ? { embedded: window.padHost.embedded, hostAvailable: window.padHost.hostAvailable } : null, title: document.title };
  const q = (s) => document.querySelector(s);
  const box = (s) => { const e = q(s); if (!e) return null; const b = e.getBoundingClientRect(); return [Math.round(b.width), Math.round(b.height)]; };
  // 칸 모서리 8(사용자 2026-12-05): 탭 안 `--loop-r` 이 8 이고, 영역 바탕(#regions)의 아래 두 귀가 바깥 선(.app::before)과 같은 R 로 둥글어 네모 귀가 안 튀어나온다
  const cs = (s) => { const e = q(s); return e ? getComputedStyle(e) : null; };
  r.corners = { loop_r: getComputedStyle(document.documentElement).getPropertyValue("--loop-r").trim(), regions_bl: cs("#regions")?.borderBottomLeftRadius ?? null, regions_br: cs("#regions")?.borderBottomRightRadius ?? null, frame_r: getComputedStyle(q(".app"), "::before").borderBottomLeftRadius, ribbon_r: cs(".ribbon")?.borderBottomLeftRadius ?? null, r_md: getComputedStyle(document.documentElement).getPropertyValue("--r-md").trim() };
  // 열린 문서가 없으면(막 연 탭) 영역(#regions)은 숨고(`body[data-empty]`, emptystart.css — R0746 가6) 안내 카드(#empty-start)가 그 자리를 채운다 — 시작 복원이 끝나야 둘 중 하나가 보이므로 잠깐 기다려 본다
  for (let i = 0; i < 50 && !((box("#regions")?.[0] ?? 0) > 0 || (box("#empty-start")?.[0] ?? 0) > 0); i++) await new Promise((res) => setTimeout(res, 100));
  r.frame = { ribbon: box(".ribbon"), regions: box("#regions"), empty_start: box("#empty-start"), tabrow: box(".tabrow"), buttons: document.querySelectorAll(".ribbon button").length, sheets: document.styleSheets.length };
  // 문서 하나를 연 상태(R0748 2회차 6): [새 계산서] 를 눌러 영역(#regions)이 실제 크기로 나오고 안내 카드는 숨는지 본다 — 빈 시작 카드로만 통과하던 시험의 빈틈. 본 뒤 [문서 닫기] 로 되돌린다.
  // 앞 시험이 연 문서가 복원돼 있을 수 있다 — 탭이 하나 늘었다가 처음 수로 돌아오는지 보고, 닫은 뒤에는 처음 모습(남은 문서의 영역 또는 빈 화면 안내)이어야 한다
  const wait = async (f, n = 50) => { for (let i = 0; i < n && !f(); i++) await new Promise((res) => setTimeout(res, 100)); return f(); };
  const docs = () => document.querySelectorAll("#tabs .tab").length;
  const before = docs();
  r.with_doc = { opened: false, closed: false, before };
  try {
    q("#new")?.click();
    r.with_doc.opened = await wait(() => docs() === before + 1 && (box("#regions")?.[0] ?? 0) > 0 && (box("#empty-start")?.[0] ?? 0) === 0);
    r.with_doc.regions = box("#regions"); r.with_doc.empty_start = box("#empty-start");
    q("#close")?.click();
    r.with_doc.closed = await wait(() => docs() === before && ((box("#regions")?.[0] ?? 0) > 0) === (before > 0) && ((box("#empty-start")?.[0] ?? 0) > 0) === (before === 0));
  } catch (e) { r.with_doc.error = String(e); }
  const probe = document.createElement("div");
  probe.setAttribute("style", "position:fixed;left:0;top:0;width:7px;height:7px");
  document.body.append(probe);
  r.inline_style_allowed = getComputedStyle(probe).width === "7px";
  probe.remove();
  try {
    const inv = window.__TAURI__.core.invoke;
    r.perf_enabled = await inv("perf_enabled");
    const doc = await inv("doc_new");
    r.doc_id = typeof doc.id === "string" && doc.id.length > 0;
    await inv("doc_close", { id: doc.id });
    r.invoke_ok = true;
  } catch (e) { r.invoke_ok = false; r.invoke_error = String(e); }
  // 교재 판 틀(ergobook): 패드 CSP 의 frame-src 가 틀을 허용하고(securitypolicyviolation 없음) 앱의 `ergobook` 주소 처리기가 응답하는지(틀의 load 가 옴 — 설치된 팩이 없으니 응답은 404 안내 글이다).
 
  r.book_frame = await new Promise((done) => {
    const out = { violated: null, loaded: false };
    const onViolation = (e) => { if (e.violatedDirective.startsWith("frame-src")) out.violated = e.blockedURI; };
    document.addEventListener("securitypolicyviolation", onViolation);
    const f = document.createElement("iframe");
    f.setAttribute("sandbox", "allow-scripts");
    f.setAttribute("referrerpolicy", "no-referrer");
    const base = location.protocol === "http:" ? "http://ergobook.localhost" : "ergobook://localhost";
    f.src = base + "/no-such-pack/no-such-book/ch1.html?d=1&t=dark";
    const finish = () => { document.removeEventListener("securitypolicyviolation", onViolation); f.remove(); done(out); };
    f.addEventListener("load", () => { out.loaded = true; setTimeout(finish, 200); });
    setTimeout(() => { if (!out.loaded) finish(); }, 5000);
    document.body.append(f);
  });
  __ergo.report("pad_screen", r);
})();"##;

/// 패드 기호 계산 한 번(`--pad-sym`): 지어낸 문서 — x² = a+1, a := 3 → 해 목록 s, 두 근의 곱 p = −4(손 계산, ErgoPad crates/pad-app/tests/symbolic.rs 와 같은 식). 파이썬 보조(`sympy-runtime/`)를 처음 필요할 때 띄워 푼다.
/// 보조가 없으면 영역 결과에 '기호 엔진이 없음' 안내가 나오고 text 가 없다.
const PAD_SYM_JS: &str = r##"(async () => {
  const inv = window.__TAURI__.core.invoke;
  const r = {};
  try {
    const id = (await inv("doc_new")).id;
    let last, prev = null;
    for (const source of ["a := 3", "s := x^2 == a + 1 -> solve, x", "p := s[0] * s[1]"]) {
      const ins = await inv("doc_apply", { id, op: { op: "insert_region", after: prev } });
      prev = ins.focus;
      last = await inv("doc_apply", { id, op: { op: "set_source", region: prev, source } });
    }
    const res = last.results || {};
    r.keys = Object.keys(res);
    r.p = res.r3 ? { text: res.r3.text ?? null, error: res.r3.error ?? null, code: res.r3.code ?? null } : null;
    await inv("doc_close", { id });
  } catch (e) { r.error = String(e).slice(0, 300); }
  __ergo.report("pad_sym", r);
})();"##;

/// 허브 화면이 진짜로 돌고 있는지(DOM 으로): 어댑터가 탭 안임을 알아 창 단추·전체화면·떠 있는 창 줄을 안 그리고(`data-frame=embedded`), 머리 줄·칸 틀이 그려졌고(머리 줄의 제목은 plugin:hub|app_info 가 준 값 —
/// 어댑터가 접두를 붙여 부른 증거), 허브 CSP(껍데기 전체 CSP 의 wasm 허용이 없는 것)가 걸렸는지 본다.
const HUB_SCREEN_JS: &str = r##"(async () => {
  const q = (s) => document.querySelector(s);
  const r = { frame: document.documentElement.dataset.frame, title: document.title };
  r.head_gone = !q("#app > .head"); // R0746 나4: 머리 줄을 걷고 칸 탭 줄 끝 [⋯] 가 대신한다
  r.panes = !!q("#app > .panes");
  const rad = (s) => { const e = q(s); return e ? getComputedStyle(e).borderTopLeftRadius : null; };
  r.corners = { pane: getComputedStyle(document.documentElement).getPropertyValue("--r-pane").trim(), pane_box: rad("#app > .panes .pane"), head: rad("#app > .head"), r_card: getComputedStyle(document.documentElement).getPropertyValue("--r-card").trim(), r_tile: getComputedStyle(document.documentElement).getPropertyValue("--r-tile").trim() }; // 칸 모서리 8(사용자 2026-12-05)
  r.buttons = document.querySelectorAll("#app > .panes .tabbar-more").length;
  r.window_buttons = [...document.querySelectorAll("#app > .panes .tabbar > button")].filter((b) => /전체화면|플로팅|최소화|최대화|닫기/.test(b.textContent + (b.getAttribute("aria-label") || ""))).length;
  r.ergobot_buttons = document.querySelectorAll('#app button[aria-label="ErgoBot"]').length; // R0737 ErgoBot 걷음 — 허브 화면에 단추가 없어야 한다(ErgoHub d1ed89e 뒤 통과 조건)
  try { r.csp = (await fetch(location.href)).headers.get("content-security-policy") || ""; } catch (e) { r.csp = "err: " + String(e); }
  r.csp_hub = r.csp.includes("script-src 'self';") && !r.csp.includes("wasm-unsafe-eval");
  try { const i = await __ergo.invoke("plugin:hub|app_info", {}); r.version = i.version; r.startup_ok = typeof i.version === "string"; } catch (e) { r.startup_ok = false; r.error = String(e); }
  __ergo.report("hub_screen", r);
})();"##;

/// 허브 탭의 윈도 전용 기능(지어낸 폴더·파일로만): 파일 자체를 클립보드로(PowerShell Set-Clipboard), 탐색기로 폴더 열기(ShellExecute), 글자 클립보드 왕복(plugin clipboard-manager).
const HUB_FEATURES_JS: &str = r##"(async () => {
  const inv = (c, a) => __ergo.invoke("plugin:hub|" + c, a);
  const r = { os: %OS% };
  const step = async (name, f) => { try { r[name] = { ok: true, value: await f() }; } catch (e) { r[name] = { ok: false, error: String(e).slice(0, 200) }; } };
  await step("copy_files", () => inv("drawing_index_copy_files", { paths: [%FILE%] }));
  await step("open_one", () => inv("drawing_path_open_one", { path: %DIR% }));
  await step("clipboard_roundtrip", async () => { await inv("clipboard_write", { text: "허브 탭 클립보드 시험 123" }); return await inv("bom_compare_clipboard", {}); });
  __ergo.report("hub_features", r);
})();"##;

/// 자료 폴더 공유 시험: 시험 전용 IndexedDB(ergo-share-probe)·localStorage 에 값을 쓰고(%MODE%=write) 읽는다(read). peek 는 만들지 않고 보기만 한다.
/// 같은 출처·같은 자료 폴더면 단독판이 쓴 값이 여기서 보이고 그 반대도 같다.
const SHARE_JS: &str = r#"(async () => {
  const T = %TOKEN%, MODE = "%MODE%";
  try {
    let idb = null;
    const dbs = (await indexedDB.databases()).map((d) => d.name);
    if (MODE !== "peek" || dbs.includes("ergo-share-probe")) {
      const db = await new Promise((ok, no) => { const q = indexedDB.open("ergo-share-probe", 1); q.onupgradeneeded = () => q.result.createObjectStore("kv"); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
      if (MODE === "write") await new Promise((ok, no) => { const t = db.transaction("kv", "readwrite"); t.objectStore("kv").put(T, "marker"); t.oncomplete = ok; t.onerror = () => no(t.error); });
      idb = await new Promise((ok, no) => { const q = db.transaction("kv").objectStore("kv").get("marker"); q.onsuccess = () => ok(q.result ?? null); q.onerror = () => no(q.error); });
      db.close();
    }
    if (MODE === "write") localStorage.setItem("ergo-share-probe", T);
    __ergo.report("share", { origin: location.origin, idb, ls: localStorage.getItem("ergo-share-probe"), dbs });
  } catch (e) { __ergo.report("share", { error: String(e), origin: location.origin }); }
})();"#;

/// 지어낸 볼트 읽기: 노트 탭이 plugin:note 로 목록·본문을 읽고, 고르지 않은 폴더는 거절되는지 본다.
const VAULT_JS: &str = r#"(async () => {
  const inv = __ergo.invoke, ROOT = %ROOT%, OUT = %OUT%;
  try {
    const list = await inv("plugin:note|vault_list", { root: ROOT });
    const md = list.map((x) => x.path).filter((p) => /\.md$/.test(p)).sort();
    const texts = await inv("plugin:note|vault_read_texts", { root: ROOT, paths: md });
    let outside = "받아들임";
    try { await inv("plugin:note|vault_list", { root: OUT }); } catch (e) { outside = String(e); }
    // 노트 화면이 볼트 파일을 읽고 쓰는 길(web/js/vault-tauri.js)과 같은 plugin-fs 호출 — 지어낸 볼트 안에서만
    const T = window.__TAURI__, fs = {};
    fs.available = !!(T && T.fs && T.dialog && T.core);
    const step = async (name, f) => { try { fs[name] = (await f()) === false ? "false" : "ok"; } catch (e) { fs[name] = "err: " + String(e).slice(0, 120); } };
    const A = ROOT + "/_shell_write_test.md", B = ROOT + "/_shell_write_test2.md", bytes = new TextEncoder().encode("shell write test 가나다");
    await step("write", async () => { await T.fs.writeFile(A, bytes); });
    await step("read", async () => (new TextDecoder().decode(await T.fs.readFile(A)) === "shell write test 가나다"));
    await step("stat", async () => (await T.fs.stat(A)).size === bytes.length);
    await step("open_read_close", async () => { const h = await T.fs.open(A, { read: true }); const b = new Uint8Array(5); const n = await h.read(b); await h.close(); return n === 5; });
    await step("read_dir", async () => (await T.fs.readDir(ROOT)).some((e) => e.name === "_shell_write_test.md"));
    await step("rename", async () => { await T.fs.rename(A, B); });
    await step("exists", async () => (await T.fs.exists(B)) === true);
    await step("watch_unwatch", async () => { const un = await T.fs.watch(ROOT, () => {}); await un(); });
    await step("remove", async () => { await T.fs.remove(B); });
    await step("gone", async () => (await T.fs.exists(B)) === false);
    __ergo.report("vault", { files: md, texts, n_entries: list.length, outside, fs });
  } catch (e) { __ergo.report("vault", { error: String(e) }); }
})();"#;

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 10000.0).round() / 10.0
}

fn stats(mut v: Vec<f64>) -> Value {
    if v.is_empty() {
        return Value::Null;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    let r = |x: f64| (x * 10.0).round() / 10.0;
    json!({ "n": n, "min_ms": r(v[0]), "median_ms": r(v[n / 2]), "p95_ms": r(v[((n as f64) * 0.95).ceil() as usize - 1]), "max_ms": r(v[n - 1]) })
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0
}

struct Ctx {
    app: AppHandle,
}

impl Ctx {
    fn store(&self) -> tauri::State<'_, Store> {
        self.app.state::<Store>()
    }
    fn eval(&self, label: &str, js: &str) {
        if let Some(w) = self.app.get_webview(label) {
            let _ = w.eval(js);
        }
    }
    /// 웹뷰에서 js 를 돌리고 그 웹뷰가 `kind` 로 보낸 첫 보고를 받는다.
    fn ask(&self, label: &str, kind: &str, js: &str) -> Option<Value> {
        let t0 = Instant::now();
        self.eval(label, js);
        self.store().find_after(label, kind, t0, T3 * 2).map(|r| r.1)
    }
    fn size_of(&self, label: &str) -> Option<(f64, f64)> {
        let d = self.ask(label, "size", "__ergo.report('size', { w: innerWidth, h: innerHeight })")?;
        Some((d["w"].as_f64()?, d["h"].as_f64()?))
    }
    /// 탭을 바꾸고 그 탭의 첫 그림 틀(rAF)이 보고될 때까지의 ms 와 그때 그 탭이 잰 크기
    fn switch_timed(&self, id: &str) -> Option<(f64, f64, f64)> {
        let label = tab_label(id);
        let t0 = Instant::now();
        tabs::open_or_show(&self.app, id).ok()?;
        self.eval(&label, "requestAnimationFrame(() => __ergo.report('raf', { w: innerWidth, h: innerHeight }))");
        let (t, d) = self.store().find_after(&label, "raf", t0, T3)?;
        Some((ms(t - t0), d["w"].as_f64()?, d["h"].as_f64()?))
    }
    fn expected_tab_size(&self) -> (f64, f64) {
        tabs::layout(&self.app.get_window(MAIN).expect("주 창")).expect("자리").tab_size
    }
}

/// 종료 신호 시험. 노트 탭이 열려 있으면: 남은 글 없음 5회(ms) → 저장 안 된 글(가짜 문서를 올려 둠 — 볼트가 안 열린 새 환경에서만) → 답 없음(상한까지) → 되돌린 뒤 다시 남은 글 없음.
/// 노트 탭이 안 열렸으면 기다릴 것 없이 바로 끝나야 한다(`Flush::Clean`, 수 ms).
fn quit_flush_test(ctx: &Ctx, note_open: bool) -> Value {
    let flush = || {
        let (r, t) = tray::flush_tabs(&ctx.app);
        (r, (t * 10.0).round() / 10.0)
    };
    if !note_open {
        let (r, t) = flush();
        return json!({ "pass": r == tray::Flush::Clean && t < 200.0, "note_tab": false, "result": format!("{r:?}"), "ms": t, "old_fixed_wait_ms": 800 });
    }
    let note = tab_label("note");
    let runs: Vec<(tray::Flush, f64)> = (0..5).map(|_| flush()).collect();
    let clean_ok = runs.iter().all(|r| r.0 == tray::Flush::Clean);
    let ms_list: Vec<f64> = runs.iter().map(|r| r.1).collect();
    // 저장 안 된 글: 노트 화면의 시험용 고리(__odyssey.S)에 안 저장된 문서를 올린다. 볼트가 열려 있으면 저장이 실제로 일어나므로 건너뛴다.
    let set = ctx.ask(&note, "quit_probe", "(() => { const S = window.__odyssey && window.__odyssey.S; if (!S) return __ergo.report('quit_probe', { skip: 'no __odyssey' }); if (S.v) return __ergo.report('quit_probe', { skip: 'vault open' }); S.docs.set('__bench_dirty__.md', { dirty: true, text: 'x', path: '__bench_dirty__.md' }); __ergo.report('quit_probe', { set: true }); })()").unwrap_or(Value::Null);
    // 저장 안 된 글이 있을 때 진짜 끝내기(`tray::quit`): 끝나지 않고 숨은 창이 보이며 노트 탭이 앞으로 와야 한다(창을 숨기고 다른 탭을 앞에 두고 시작)
    let mut real_quit = Value::Null;
    let dirty = if set["set"] == json!(true) {
        let d = flush();
        let shell = ctx.app.state::<Shell>();
        if let Some(win) = ctx.app.get_window(MAIN) {
            if let Some(other) = shell.tabs.iter().map(|t| t.id.clone()).find(|i| i != "note") {
                let _ = tabs::open_or_show(&ctx.app, &other);
            }
            let _ = win.hide();
            let t0 = Instant::now();
            tray::quit(&ctx.app);
            let shown = loop {
                if win.is_visible().unwrap_or(false) && shell.active().as_deref() == Some("note") {
                    break Some(ms(t0.elapsed()));
                }
                if t0.elapsed() > T3 {
                    break None;
                }
                sleep(Duration::from_millis(20));
            };
            real_quit = json!({ "still_alive": true, "window_visible": win.is_visible().unwrap_or(false), "active_tab": shell.active(), "shown_after_ms": shown, "pass": shown.is_some() });
        }
        ctx.eval(&note, "window.__odyssey.S.docs.delete('__bench_dirty__.md')");
        Some(d)
    } else {
        None
    };
    let dirty_ok = dirty.as_ref().is_none_or(|d| d.0 == tray::Flush::Dirty) && real_quit["pass"].as_bool().unwrap_or(true);
    // 답 없음: 노트 쪽 고리를 잠깐 빈 함수로 바꿔 상한(FLUSH_WAIT_MAX_MS)까지 기다리게 한다
    ctx.eval(&note, "window.__ergoQuitOrig = window.__ergoQuit; window.__ergoQuit = () => {}");
    let timeout = flush();
    ctx.eval(&note, "window.__ergoQuit = window.__ergoQuitOrig");
    let timeout_ok = timeout.0 == tray::Flush::Timeout && timeout.1 >= tray::FLUSH_WAIT_MAX_MS as f64 * 0.95;
    let after = flush();
    let after_ok = after.0 == tray::Flush::Clean;
    let max_clean = ms_list.iter().cloned().fold(0.0, f64::max);
    json!({
        "pass": clean_ok && dirty_ok && timeout_ok && after_ok && max_clean < 400.0,
        "note_tab": true, "clean_runs_ms": ms_list, "clean_max_ms": max_clean, "old_fixed_wait_ms": 800,
        "dirty": dirty.map(|d| json!({ "result": format!("{:?}", d.0), "ms": d.1, "real_quit": real_quit })).unwrap_or_else(|| json!({ "skipped": set["skip"] })),
        "no_answer": { "result": format!("{:?}", timeout.0), "ms": timeout.1, "limit_ms": tray::FLUSH_WAIT_MAX_MS },
        "clean_again": { "result": format!("{:?}", after.0), "ms": after.1 },
    })
}

/// 7c) 앱 사이 링크(R0726): `ergo_open` → 탭 전환 → 받는 탭의 `__ergoLink` 도착, 나쁜 링크 거절(탭 안 바뀜), `ergo_link_of` 글자, 패드 폴더 유무, 두 번째 실행의 `--open ergo://…`.
fn links_test(ctx: &Ctx, ids: &[String]) -> Value {
    let shell = ctx.app.state::<Shell>();
    let has = |t: &str| ids.iter().any(|i| i == t);
    let spied: Vec<&str> = ["note", "hub"].into_iter().filter(|t| has(t)).collect();
    for t in &spied {
        ctx.eval(&tab_label(t), LINK_SPY_JS);
    }
    let wait_active = |tab: &str| {
        let end = Instant::now() + T3;
        while Instant::now() < end && shell.active().as_deref() != Some(tab) {
            sleep(Duration::from_millis(20));
        }
        shell.active().as_deref() == Some(tab)
    };
    let open = |from: &str, uri: &str| ctx.ask(&tab_label(from), "link_open", &LINK_OPEN_JS.replace("%URI%", &json!(uri).to_string()));
    let link_of = |from: &str, path: &str, region: Option<&str>| {
        ctx.ask(&tab_label(from), "link_of", &LINK_OF_JS.replace("%PATH%", &json!(path).to_string()).replace("%REGION%", &json!(region).to_string()))
    };
    let mut res = json!({});
    let mut ok = true;
    // 도착: 받는 탭마다 다른 탭(없으면 자기 자신)에서 링크를 열어 → 그 탭이 보이고 가짜 `__ergoLink` 가 값을 받는다
    let cases = [("note", "ergo://note/설계/축.md?vault=%EC%97%B0%EA%B5%AC#하중", json!({ "path": "설계/축.md", "heading": "하중", "vault": "연구" })), ("hub", "ergo://hub/task/t-1", json!({ "kind": "task", "id": "t-1" }))];
    let mut arrival = json!({});
    for (dest, uri, want) in cases.iter().filter(|c| has(c.0)) {
        let from = ["hub", "pad", "note"].into_iter().find(|t| t != dest && has(t)).unwrap_or(dest);
        let _ = tabs::open_or_show(&ctx.app, from);
        let t0 = Instant::now();
        let r = open(from, uri);
        let got = ctx.store().find_after(&tab_label(dest), "link_spy", t0, T3).map(|r| r.1);
        let switched = wait_active(dest);
        let good = r.as_ref().is_some_and(|r| r["ok"] == json!(true)) && switched && got.as_ref() == Some(want);
        ok &= good;
        arrival[*dest] = json!({ "from": from, "uri": uri, "result": r, "tab_switched": switched, "received": got, "expected": want, "pass": good });
    }
    res["arrival"] = arrival;
    // 나쁜 링크: 거절되고 보이는 탭이 안 바뀐다(나쁜 경로 종류별 시험은 links.rs 단위 시험)
    let src = ["note", "hub", "pad"].into_iter().find(|t| has(t));
    if let Some(src) = src {
        let _ = tabs::open_or_show(&ctx.app, src);
        let mut bad = json!({});
        for (name, uri) in [("parent", "ergo://note/../x.md"), ("unknown_app", "ergo://viewer/a.dwg"), ("hub_id", "ergo://hub/task/a.b")] {
            let r = open(src, uri);
            let good = r.as_ref().is_some_and(|r| r["ok"] == json!(false)) && shell.active().as_deref() == Some(src);
            ok &= good;
            bad[name] = json!({ "result": r, "pass": good });
        }
        res["bad_links"] = bad;
    }
    // 링크 글자 만들기: 부른 탭이 앱을 정한다
    let mut made = json!({});
    for (tab, path, region, want) in [("note", "설계/축.md", Some("하중"), "ergo://note/%EC%84%A4%EA%B3%84/%EC%B6%95.md#%ED%95%98%EC%A4%91"), ("hub", "task/t-1", None, "ergo://hub/task/t-1")] {
        if has(tab) {
            let r = link_of(tab, path, region);
            let good = r.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["uri"] == json!(want));
            ok &= good;
            made[tab] = json!({ "result": r, "expected": want, "pass": good });
        }
    }
    if has("pad") {
        // 패드 폴더(시험 인자 --pad-folder)가 없으면 끈 이유 글, 있으면 폴더 안 문서만 글을 낸다(밖은 거절)
        let folder = ctx.app.state::<crate::links::PadFolder>().get();
        let r = match &folder {
            None => link_of("pad", "/x/a.odboard", Some("r1")),
            Some(f) => link_of("pad", &f.join("축").join("a.odboard").to_string_lossy(), Some("r1")),
        };
        let good = match &folder {
            None => r.as_ref().is_some_and(|r| r["ok"] == json!(false) && r["error"].as_str().is_some_and(|e| e.contains(crate::links::PAD_FOLDER_UNSET))),
            Some(_) => r.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["uri"] == json!("ergo://pad/%EC%B6%95/a.odboard#r1")),
        };
        ok &= good;
        made["pad"] = json!({ "pad_folder_set": folder.is_some(), "result": r, "pass": good });
        // 패드 폴더 안에 시험 문서(`축/a.odboard`, run-linux.sh·run-win.ps1 이 test/pad_board.odboard 를 복사)가 있으면 `ergo://pad/…#r1` 이 패드 탭을 앞으로 내고 그 문서를 열어 r1 을 밝히는지 끝까지 본다
        if let Some(doc) = folder.as_ref().map(|f| f.join("축").join("a.odboard")).filter(|d| d.is_file()) {
            let _ = tabs::open_or_show(&ctx.app, if has("note") { "note" } else { "hub" });
            let r = open("pad", "ergo://pad/%EC%B6%95/a.odboard#r1");
            let switched = wait_active("pad");
            let seen = ctx.ask(&tab_label("pad"), "pad_arrive", PAD_ARRIVE_JS);
            let good = r.as_ref().is_some_and(|r| r["ok"] == json!(true)) && switched && seen.as_ref().is_some_and(|v| v["flash"] == json!(true) && v["regions"].as_u64().unwrap_or(0) > 0);
            ok &= good;
            res["pad_arrival"] = json!({ "doc": doc.file_name().map(|n| n.to_string_lossy().into_owned()), "result": r, "tab_switched": switched, "seen": seen, "pass": good });
        }
    }
    res["link_of"] = made;
    // 두 번째 실행의 `--open ergo://…`(단일 실행 처리기 → 같은 길)
    if let Some(dest) = spied.last().copied() {
        let (uri, want) = cases.iter().find(|c| c.0 == dest).map(|c| (c.1, c.2.clone())).unwrap();
        // 다른 탭을 먼저 보여 두고 받는 탭이 바뀌는지 본다
        if let Some(other) = ids.iter().find(|i| i.as_str() != dest) {
            let _ = tabs::open_or_show(&ctx.app, other);
        }
        let t0 = Instant::now();
        let status = std::env::current_exe().ok().and_then(|exe| Command::new(exe).args(["--open", uri]).stdout(Stdio::null()).stderr(Stdio::null()).status().ok());
        let got = ctx.store().find_after(&tab_label(dest), "link_spy", t0, T3 * 2).map(|r| r.1);
        let switched = wait_active(dest);
        let good = status.is_some_and(|s| s.success()) && got.as_ref() == Some(&want) && switched;
        ok &= good;
        res["second_instance_open"] = json!({ "uri": uri, "exit_ok": status.map(|s| s.success()), "tab_switched": switched, "received": got, "pass": good });
    }
    for t in &spied {
        ctx.eval(&tab_label(t), LINK_UNSPY_JS);
    }
    json!({ "pass": ok, "detail": res })
}

/// 7d) 앱 사이 링크 2단계(R0726 `docs/연동.md` §2·§3): 탭 웹뷰가 하는 그대로 `ergo_task_new`·`ergo_peek` 를 불러 껍데기 → 허브·패드 플러그인 몸체까지 닿는지 본다.
/// 노트 탭에서 할 일을 만들면 허브 자료 폴더에 파일이 생기고(붙임 줄 포함) `ergo://hub/task/<id>` 를 `ergo_peek` 하면 읽힌다. 패드 탭에서도 만든다. 없는 항목은 `found:false`. 노트 링크는 거절.
/// 패드 문서는 안 열린 채(작업 길) → 패드 탭이 연 뒤(열린 문서 길) 두 번 읽고 걸린 ms 를 남긴다. 허브·패드 탭의 `ergo_peek`·허브 탭의 `ergo_task_new` 거절은 ACL 표(PROBES)가 이미 본다.
fn links2_test(ctx: &Ctx, ids: &[String], hub_data: Option<&std::path::Path>) -> Value {
    let has = |t: &str| ids.iter().any(|i| i == t);
    let call = |tab: &str, cmd: &str, args: Value| {
        ctx.ask(&tab_label(tab), "invoke_res", &INVOKE_JS.replace("%CMD%", &json!(cmd).to_string()).replace("%ARGS%", &args.to_string()))
    };
    let mut res = json!({});
    let mut ok = has("note") && has("hub");
    if !ok {
        return json!({ "pass": false, "detail": { "error": "노트·허브 탭이 둘 다 있어야 한다(--bench-tabs note,pad,hub)" } });
    }
    let title = "R0726 시험 할 일 — 노트에서";
    let r = call("note", "ergo_task_new", json!({ "title": title, "note": "", "links": [{ "uri": "ergo://note/%EA%B0%80.md", "title": "가" }] }));
    let id = r.as_ref().and_then(|r| r["value"].as_str().map(str::to_owned));
    let created = r.as_ref().is_some_and(|r| r["ok"] == json!(true)) && id.is_some();
    // 자료 폴더 안에 제목과 붙임 주소가 글자로 들어 있는 파일이 생겼는가
    let on_disk = hub_data.map(|d| dir_has_text(d, &[title, "ergo://note/%EA%B0%80.md"], 6)).unwrap_or(false);
    ok &= created && on_disk;
    res["task_new_from_note"] = json!({ "result": r, "file_with_title_and_link": on_disk, "pass": created && on_disk });
    let uri = id.as_ref().map(|i| format!("ergo://hub/task/{i}")).unwrap_or_default();
    let r = call("note", "ergo_peek", json!({ "uri": uri }));
    let good = r.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["value"]["found"] == json!(true) && r["value"]["title"] == json!(title) && r["value"]["app"] == json!("hub")
        && r["value"]["kind"] == json!("task") && r["value"]["done"] == json!(false) && r["value"]["column"] == json!("할 일") && r["value"].get("due").is_some());
    ok &= good;
    res["peek_hub_found"] = json!({ "result": r, "pass": good });
    let r = call("note", "ergo_peek", json!({ "uri": "ergo://hub/task/l0000000x" }));
    let good = r.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["value"]["found"] == json!(false));
    ok &= good;
    res["peek_hub_not_found"] = json!({ "result": r, "pass": good });
    let r = call("note", "ergo_peek", json!({ "uri": "ergo://note/%EA%B0%80.md" }));
    let good = r.as_ref().is_some_and(|r| r["ok"] == json!(false));
    ok &= good;
    res["peek_note_link_refused"] = json!({ "result": r, "pass": good });
    if has("pad") {
        let r = call("pad", "ergo_task_new", json!({ "title": "R0726 시험 할 일 — 패드에서", "note": "", "links": [{ "uri": "ergo://pad/%EC%B6%95/a.odboard#r1", "title": "r1" }] }));
        let good = r.as_ref().is_some_and(|r| r["ok"] == json!(true))
            && hub_data.map(|d| dir_has_text(d, &["R0726 시험 할 일 — 패드에서", "ergo://pad/%EC%B6%95/a.odboard#r1"], 6)).unwrap_or(false);
        ok &= good;
        res["task_new_from_pad"] = json!({ "result": r, "pass": good });
        // 패드 문서 읽기: 패드 폴더(--pad-folder)에 시험 문서가 있을 때만
        let doc = ctx.app.state::<crate::links::PadFolder>().get().map(|f| f.join("축").join("a.odboard")).filter(|d| d.is_file());
        if doc.is_some() {
            let pad_uri = "ergo://pad/%EC%B6%95/a.odboard#r2"; // 합 s := sum(i^2, i, 1, 10) = 385
            let first = call("note", "ergo_peek", json!({ "uri": pad_uri }));
            let g1 = first.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["value"]["open"] == json!(false) && r["value"]["text"].as_str().is_some_and(|t| t.contains("385")));
            // 패드 탭이 문서를 열게 한 뒤(`ergo_open`) 열린 문서 길로 다시
            let _ = tabs::open_or_show(&ctx.app, "note");
            let _ = call("note", "ergo_open", json!({ "uri": pad_uri }));
            sleep(Duration::from_millis(800));
            let second = call("note", "ergo_peek", json!({ "uri": pad_uri }));
            let g2 = second.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["value"]["open"] == json!(true) && r["value"]["text"].as_str().is_some_and(|t| t.contains("385")));
            // 같은 문서의 없는 영역 · 패드 폴더 밖 경로
            let none = call("note", "ergo_peek", json!({ "uri": "ergo://pad/%EC%B6%95/a.odboard#nope" }));
            let g3 = none.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["value"]["region_found"] == json!(false));
            let outside = call("note", "ergo_peek", json!({ "uri": "ergo://pad/..%2Fx.odboard" }));
            let g4 = outside.as_ref().is_some_and(|r| r["ok"] == json!(false));
            ok &= g1 && g2 && g3 && g4;
            res["peek_pad"] = json!({ "unopened": first, "opened": second, "missing_region": none, "outside_refused": outside, "pass": g1 && g2 && g3 && g4 });
        }
    }
    json!({ "pass": ok, "detail": res })
}

/// 폴더 아래(깊이 `depth` 까지) 글 파일 하나에 `needles` 가 모두 들어 있는가
fn dir_has_text(dir: &std::path::Path, needles: &[&str], depth: usize) -> bool {
    fn walk(dir: &std::path::Path, needles: &[&str], depth: usize) -> bool {
        let Ok(rd) = std::fs::read_dir(dir) else { return false };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 && walk(&p, needles, depth - 1) {
                    return true;
                }
            } else if std::fs::metadata(&p).map(|m| m.len() < 4 << 20).unwrap_or(false) {
                if let Ok(t) = std::fs::read(&p) {
                    let t = String::from_utf8_lossy(&t);
                    if needles.iter().all(|n| t.contains(n)) {
                        return true;
                    }
                }
            }
        }
        false
    }
    walk(dir, needles, depth)
}

/// 색 파일 `launcher` 줄 연결 시험 — 지금 화면이 색 파일과 같은지 → 줄을 고치고(밝게↔어둡게·대표색) 초점 처리기를 불러 다시 읽는지. 진짜 색 파일을 쓰지 않도록 시험 폴더만 받는다.
fn colors_test(ctx: &Ctx, ids: &[String]) -> Value {
    use ergo_common::app_colors as AC;
    let Some(path) = AC::default_path().filter(|p| p.to_string_lossy().contains("colors-test")) else {
        return json!({ "pass": false, "error": "색 파일 자리가 시험 폴더가 아니다(경로에 colors-test 가 있어야 함 — XDG_CONFIG_HOME·APPDATA 를 시험 폴더로)" });
    };
    // 껍데기 자체 화면: 막대·설정 (탭 웹뷰는 앞 단계에서 모두 열렸다)
    let own: Vec<String> = std::iter::once(BAR.to_string()).chain(ids.iter().filter(|i| ctx.app.state::<Shell>().tabs.iter().any(|t| &t.id == *i && t.page.is_none())).map(|i| tab_label(i))).collect();
    let read = |ctx: &Ctx| -> Value { own.iter().map(|l| (l.clone(), ctx.ask(l, "look", LOOK_JS).unwrap_or(Value::Null))).collect::<serde_json::Map<_, _>>().into() };
    let want = |look: &crate::colors::Look| (look.theme.to_string(), look.vars.iter().find(|(k, _)| *k == "--acc-mid").map(|(_, v)| v.clone()).unwrap_or_default());
    let matches = |got: &Value, w: &(String, String)| got.as_object().is_some_and(|o| !o.is_empty() && o.values().all(|v| v["theme"] == json!(w.0) && v["mid"] == json!(w.1)));
    let before = read(ctx);
    let w0 = want(&crate::colors::read_look());
    let start_ok = matches(&before, &w0);
    // 줄을 반대 테마·다른 대표색으로 고친다(앱 밖에서 바뀐 것처럼) → 초점 처리기
    let flip = if w0.0 == "light" { AC::Theme::Dark } else { AC::Theme::Light };
    let wrote = AC::write_theme_to(&path, crate::colors::APP, flip).is_ok() && AC::write_to(&path, crate::colors::APP, AC::parse_hex("#ff5c8a")).is_ok();
    std::thread::sleep(Duration::from_millis(1100)); // 파일 시계 해상도(1초)를 넘겨 고친 시각이 달라지게
    let _ = AC::write_theme_to(&path, crate::colors::APP, flip);
    crate::theme_share::on_focus(&ctx.app); // 창이 초점을 받을 때의 전체 길(밖의 한 줄 변경을 네 줄로 맞추고 모든 화면이 다시 읽는다)
    std::thread::sleep(Duration::from_millis(500));
    let after = read(ctx);
    let w1 = want(&crate::colors::read_look());
    let changed_ok = wrote && w1.0 != w0.0 && w1.1 == "#ff5c8a" && matches(&after, &w1);
    // 노트·패드·허브 탭: 대표색은 껍데기가 건드리지 않고(자기 줄을 따름 — 껍데기 모습 변수가 그 문서에 입혀지지 않아야 한다), 테마는 밝게·어둡게 공유로 껍데기와 같아야 한다
    let mut apps = json!({});
    let mut apps_ok = true;
    for id in ids.iter().filter(|i| ["note", "pad", "hub"].contains(&i.as_str())) {
        let l = tab_label(id);
        let got = ctx.ask(&l, "look", LOOK_JS).unwrap_or(Value::Null);
        let t0 = Instant::now();
        let theme = loop {
            let t = ctx.ask(&l, "tlook", THEME_JS).and_then(|v| v["theme"].as_str().map(str::to_string)).unwrap_or_default();
            if t == w1.0 || t0.elapsed() > Duration::from_secs(3) {
                break t;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let untouched = got["mid"] != json!(w1.1) && got["mid"] != json!(w0.1);
        let follows = theme == w1.0;
        apps_ok &= untouched && follows;
        apps[id.as_str()] = json!({ "theme": theme, "want_theme": w1.0, "mid": got["mid"], "untouched": untouched, "theme_follows": follows });
    }
    json!({ "pass": start_ok && changed_ok && apps_ok, "start_matches_file": start_ok, "start_want": w0, "before": before, "changed_matches_file": changed_ok, "changed_want": w1, "after": after, "app_tabs": apps })
}

/// 막대 탭 아이콘이 색을 따르는지(R0737, `--bench-colors` 안에서) — 노트·패드·허브는 색 파일의 **자기 줄**(없으면 앱 기본색)에서 뽑은 고리·띠 색.
/// ① 지금 색 파일대로 칠해졌나 ② 패드·허브 줄을 바꾸고 테마도 뒤집은 뒤 초점 처리기를 부르면 셋 다 새 모습의 변수대로인가(노트는 자기 줄 그대로, 밝게 테마면 셋 다 짙게 누른 색 — C안) ③ 껍데기(`launcher`) 줄을 바꿔도 세 아이콘은 그대로인가(아이콘은 껍데기 줄을 따르지 않는다).
fn tab_icon_test(ctx: &Ctx) -> Value {
    use ergo_common::app_colors as AC;
    let Some(path) = AC::default_path().filter(|p| p.to_string_lossy().contains("colors-test")) else {
        return json!({ "pass": false, "error": "색 파일 자리가 시험 폴더가 아니다" });
    };
    let nums = |s: &Value| -> Vec<u32> { s.as_str().unwrap_or("").split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect() };
    let hexn = |h: &str| -> Vec<u32> { AC::parse_hex(h).map(|c| c.iter().map(|x| *x as u32).collect()).unwrap_or_default() };
    // 아이콘이 다 그려질 때까지(그림 파일을 받는 동안 비어 있다) 최대 3초
    let read = || -> Value {
        let t0 = Instant::now();
        loop {
            let v = ctx.ask(BAR, "icons", ICON_JS).unwrap_or(Value::Null);
            let full = ["note", "pad", "hub"].iter().all(|k| v[*k]["r"][0].is_string());
            if full || t0.elapsed() > Duration::from_secs(3) {
                return v;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // 지금 껍데기 모습이 들고 있는 변수(= 색 파일에서 뽑은 값)와 한 탭의 stop 색을 견준다: 고리 a·b·c, 띠 hi·a·b
    let var = |look: &crate::colors::Look, k: &str| look.vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let matches_app = |got: &Value, look: &crate::colors::Look, app: &str| -> bool {
        let want = |s: &str| hexn(&var(look, &format!("--ic-{app}-{s}")));
        nums(&got[app]["r"][0]) == want("a") && nums(&got[app]["r"][1]) == want("b") && nums(&got[app]["r"][2]) == want("c")
            && nums(&got[app]["b"][0]) == want("hi") && nums(&got[app]["b"][1]) == want("a") && nums(&got[app]["b"][2]) == want("b")
    };
    // 판(tile) 두 끝이 지금 테마의 판 색인가(C안 — 밝게면 밝은 판)
    let plate_ok = |got: &Value| got["plate"].is_array() && ["note", "pad", "hub"].iter().all(|a| got[*a]["tile"] == got["plate"]);
    let all = |got: &Value, look: &crate::colors::Look| plate_ok(got) && ["note", "pad", "hub"].iter().all(|a| matches_app(got, look, a));
    let mut ok = true;
    let before = read();
    let look0 = crate::colors::read_look();
    let start_ok = all(&before, &look0);
    ok &= start_ok;
    // ② 패드·허브 줄만 바꾸고 테마도 뒤집는다
    std::thread::sleep(Duration::from_millis(1100)); // 파일 시계 해상도를 넘겨 고친 시각이 달라지게
    let flip = if look0.theme == "light" { AC::Theme::Dark } else { AC::Theme::Light };
    let wrote = AC::write_to(&path, "pad", AC::parse_hex("#22c55e")).is_ok() && AC::write_to(&path, "hub", AC::parse_hex("#ff5c8a")).is_ok() && AC::write_theme_to(&path, crate::colors::APP, flip).is_ok();
    crate::theme_share::on_focus(&ctx.app);
    std::thread::sleep(Duration::from_millis(500));
    let look1 = crate::colors::read_look();
    let mid = |look: &crate::colors::Look, app: &str| var(look, &format!("--ic-{app}-b"));
    let after_apps = read();
    let apps_ok = wrote && mid(&look1, "pad") != mid(&look0, "pad") && mid(&look1, "hub") != mid(&look0, "hub") && all(&after_apps, &look1)
        && nums(&after_apps["note"]["r"][1]) == hexn(&var(&look1, "--ic-note-b")) // 노트는 자기 줄 그대로 — 바뀐 것은 테마(밝게면 짙게 누름)뿐
        && nums(&after_apps["pad"]["r"][1]) != nums(&before["pad"]["r"][1]) && nums(&after_apps["hub"]["r"][1]) != nums(&before["hub"]["r"][1])
        && look1.theme != look0.theme;
    ok &= apps_ok;
    // ③ 껍데기 줄을 바꿔도 세 아이콘은 그대로다
    std::thread::sleep(Duration::from_millis(1100));
    let wrote2 = AC::write_to(&path, crate::colors::APP, AC::parse_hex("#e0b020")).is_ok();
    crate::theme_share::on_focus(&ctx.app);
    std::thread::sleep(Duration::from_millis(500));
    let look2 = crate::colors::read_look();
    let after_shell = read();
    let shell_ok = wrote2 && var(&look2, "--acc-mid") == "#e0b020" && all(&after_shell, &look2)
        && ["note", "pad", "hub"].iter().all(|a| nums(&after_shell[*a]["r"][1]) == nums(&after_apps[*a]["r"][1]));
    ok &= shell_ok;
    json!({ "pass": ok, "start_matches_file": start_ok, "apps_follow_own_line_and_theme": apps_ok, "icons_ignore_launcher_line": shell_ok, "before": before, "after_apps": after_apps, "after_shell": after_shell })
}

/// 밝게·어둡게 공유 시험(색 파일은 시험 폴더만 — 경로에 colors-test) —
/// ① 시작 때 어긋나 있던 네 줄(패드 줄만 밝게, 나머지는 어둡게 — 시작 판정이 허브 줄을 고친다)이 "다른 줄이 이긴다" 규칙으로 맞아 허브 탭 포함 모든 화면이 초점 처리기 없이 같은 테마로 시작했는지
/// ② 노트·패드·허브 탭이 각자 자기 설정과 같은 명령(`plugin:<앱>|app_theme_set`)으로 테마를 바꾸면(밝게↔어둡게 양쪽) 나머지 탭·막대·껍데기 모습·색 파일 네 줄이 **창 초점 처리기 없이** 곧바로 따라가는지
/// ③ 밖이 색 파일의 한 줄만 바꾸고(껍데기 줄·앱 줄 각각) 창이 초점을 받으면 모든 화면이 그 값으로 맞춰지는지 ④ 대표색 줄은 그대로인지.
fn theme_share_test(ctx: &Ctx, ids: &[String]) -> Value {
    use ergo_common::app_colors as AC;
    let Some(path) = AC::default_path().filter(|p| p.to_string_lossy().contains("colors-test")) else {
        return json!({ "pass": false, "error": "색 파일 자리가 시험 폴더가 아니다(경로에 colors-test 가 있어야 함 — XDG_CONFIG_HOME·APPDATA 를 시험 폴더로)" });
    };
    let labels: Vec<String> = std::iter::once(BAR.to_string()).chain(ids.iter().map(|i| tab_label(i))).collect();
    let apps: Vec<&str> = ["note", "pad", "hub"].into_iter().filter(|a| ids.iter().any(|i| i == a)).collect();
    let name = |t: AC::Theme| if t == AC::Theme::Light { "light" } else { "dark" };
    let themes = |ctx: &Ctx| -> Vec<(String, String)> { labels.iter().map(|l| (l.clone(), ctx.ask(l, "tlook", THEME_JS).and_then(|v| v["theme"].as_str().map(str::to_string)).unwrap_or_else(|| "?".into()))).collect() };
    let lines = || -> Vec<String> { let f = AC::read_file_from(&path); crate::theme_share::SHARED.iter().map(|a| name(f.theme_of(a)).to_string()).collect() };
    let hub_mid = || AC::read_file_from(&path).colors[AC::app_index("hub").unwrap_or(0)];
    // 모든 화면(막대·탭·껍데기 모습)과 색 파일 네 줄이 want 가 될 때까지 최대 5초, 걸린 ms (초점 처리기는 따로 부르지 않는 한 부르지 않는다)
    let settle = |want: &str| -> (bool, f64, Vec<(String, String)>) {
        let t0 = Instant::now();
        loop {
            let got = themes(ctx);
            let ok = got.iter().all(|(_, t)| t == want) && lines().iter().all(|t| t == want) && ctx.app.state::<Shell>().look().theme == want;
            if ok || t0.elapsed() > Duration::from_secs(5) {
                return (ok, ms(t0.elapsed()), got);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // ① 시작 모습(초점 처리기를 부르기 전): 시험 색 파일은 패드 줄만 밝게, 나머지(허브 포함)는 어둡게로 어긋나게 써 두었다(run-linux.sh) — 다른 줄이 이기므로 모두 밝게.
    // 시작 판정이 허브 줄을 고치므로 허브가 플러그인 초기화 때 담은 옛 값(어둡게)을 시작 맞추기가 다시 읽게 했는지가 여기서 갈린다
    let hub_line_at_start = AC::read_file_from(&path).theme_of("hub");
    let (start_ok, start_ms, start_got) = settle("light");
    let mid0 = hub_mid();
    let mut ok = start_ok;
    ok &= hub_line_at_start == AC::Theme::Light; // 시작 판정이 허브 줄을 어둡게→밝게로 고쳐 두었다(이 시험이 노리는 경우 — 파일 값이 밝게)
    // ② 탭이 바꾸기 — 한 번씩 각 탭이 어둡게로, 이어서 밝게로
    let mut rounds = Vec::new();
    let plan: Vec<(&str, &str)> = apps.iter().flat_map(|a| [(*a, "dark"), (*a, "light")]).collect();
    for (app, to) in plan {
        let set = ctx.ask(&tab_label(app), "tset", &THEME_SET_JS.replace("%APP%", app).replace("%THEME%", &json!(to).to_string())).unwrap_or(Value::Null);
        let (settled, took, got) = settle(to);
        let good = set["ok"] == json!(true) && settled;
        ok &= good;
        rounds.push(json!({ "origin": app, "to": to, "set_ok": set["ok"], "all_follow": settled, "ms": took, "screens": got, "lines": lines(), "pass": good }));
    }
    // ③ 밖의 한 줄 변경 — 지금 공유 값(밝게)의 반대로 그 줄만 쓰고 창 초점 처리기를 부른다. 줄마다 직전 결과의 반대로 번갈아 간다.
    let mut outside = Vec::new();
    let mut cur = AC::Theme::Light;
    for line in crate::theme_share::SHARED {
        let to = if cur == AC::Theme::Light { AC::Theme::Dark } else { AC::Theme::Light };
        std::thread::sleep(Duration::from_millis(80)); // 파일 시계 해상도를 넘겨 고친 시각이 달라지게
        let wrote = AC::write_theme_to(&path, line, to).is_ok();
        crate::theme_share::on_focus(&ctx.app);
        let (settled, took, got) = settle(name(to));
        let good = wrote && settled;
        ok &= good;
        outside.push(json!({ "line": line, "to": name(to), "all_follow": settled, "ms": took, "screens": got, "lines": lines(), "pass": good }));
        cur = to;
    }
    // ④ 대표색 줄은 그대로 — 허브 줄에 시험용 색을 미리 써 두었다(run-linux.sh)
    let color_kept = hub_mid() == mid0 && mid0.is_some();
    ok &= color_kept;
    json!({ "pass": ok, "start_all_light": start_ok, "hub_line_light_after_start": hub_line_at_start == AC::Theme::Light, "start_ms": start_ms, "start_screens": start_got, "rounds": rounds, "outside_one_line": outside, "hub_color_kept": color_kept, "labels": labels })
}

/// 읽기 전용 색 파일 폴더 시험(`--bench-theme-share-ro`, 폴더는 run-linux.sh 가 시작 전에 막아 둔다) — 파일에는 못 써도 모든 화면(막대·탭·껍데기 모습)이 같은 테마인지:
/// 시작(다른 줄이 이긴다 → 어둡게)·첫 초점·탭 알림 뒤(`share` → 밝게)·초점이 또 와도 뒤집히지 않는지, 파일은 그대로(어긋난 채)인지.
fn theme_share_ro_test(ctx: &Ctx, ids: &[String]) -> Value {
    use ergo_common::app_colors as AC;
    let Some(path) = AC::default_path().filter(|p| p.to_string_lossy().contains("colors-test")) else {
        return json!({ "pass": false, "error": "색 파일 자리가 시험 폴더가 아니다(경로에 colors-test)" });
    };
    let dir = path.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    let probe = dir.join("probe-write");
    let writable = std::fs::File::create(&probe).is_ok();
    if writable {
        return json!({ "pass": false, "error": "색 파일 폴더가 쓰기 가능이다(읽기 전용이어야 시험이 된다 — 루트로 돌리면 막히지 않는다)", "probe": probe.to_string_lossy() });
    }
    let labels: Vec<String> = std::iter::once(BAR.to_string()).chain(ids.iter().map(|i| tab_label(i))).collect();
    let themes = |ctx: &Ctx| -> Vec<(String, String)> { labels.iter().map(|l| (l.clone(), ctx.ask(l, "tlook", THEME_JS).and_then(|v| v["theme"].as_str().map(str::to_string)).unwrap_or_else(|| "?".into()))).collect() };
    let settle = |want: &str| -> (bool, Vec<(String, String)>) {
        let t0 = Instant::now();
        loop {
            let got = themes(ctx);
            let ok = got.iter().all(|(_, t)| t == want) && ctx.app.state::<Shell>().look().theme == want;
            if ok || t0.elapsed() > Duration::from_secs(5) {
                return (ok, got);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let diverged = || { let f = AC::read_file_from(&path); let v: Vec<_> = crate::theme_share::SHARED.iter().map(|a| f.theme_of(a)).collect(); v.iter().any(|t| *t != v[0]) };
    let file_untouched = diverged(); // 시험 색 파일은 어긋나게 써 두었다 — 못 썼으니 어긋난 채
    // 시작 + 첫 초점: 껍데기 줄(밝게)이 마지막 값이고 다른 줄(어둡게)이 이겨 모두 어둡게
    crate::theme_share::on_focus(&ctx.app);
    let (first_ok, first_got) = settle("dark");
    // 탭이 바꾼 것으로 본 알림(플러그인은 파일에 못 써 알림을 안 낸다 — 그 뒤를 직접 부른다): 모두 밝게
    crate::theme_share::share(&ctx.app, AC::Theme::Light);
    let (share_ok, share_got) = settle("light");
    // 초점이 또 와도 뒤집히지 않는다(파일이 그대로 어긋나 있어도 같은 판정을 되풀이하지 않는다)
    crate::theme_share::on_focus(&ctx.app);
    crate::theme_share::on_focus(&ctx.app);
    let (stay_ok, stay_got) = settle("light");
    let still = diverged();
    json!({ "pass": file_untouched && first_ok && share_ok && stay_ok && still, "file_untouched": file_untouched, "first_focus_all_dark": first_ok, "first_screens": first_got, "share_all_light": share_ok, "share_screens": share_got, "stays_after_focus": stay_ok, "stay_screens": stay_got, "file_still_diverged": still })
}

/// 자기 업데이트 확인 시험 — 확인 폴더를 정하고(설정 칸) 확인: 새 판 고르기·깨진 높은 판 무시·건너뛰기·설정 탭 화면. 설정 자리는 시험 폴더만(ERGODESIGNER_STATE_DIR).
fn update_test(ctx: &Ctx, dir: &std::path::Path, ids: &[String]) -> Value {
    use crate::update;
    let state_ok = std::env::var_os("ERGODESIGNER_STATE_DIR").is_some_and(|v| !v.is_empty());
    if !state_ok {
        return json!({ "pass": false, "error": "ERGODESIGNER_STATE_DIR 이 시험 폴더가 아니다" });
    }
    let set = update::update_set(json!({ "update_dir": dir.to_string_lossy(), "update_skip": "" })).is_ok();
    let res = update::check(true);
    let r = &res["result"];
    let found_new = r["status"] == json!("new") && r["info"]["ok"] == json!(true) && r["version"].as_str().is_some_and(|v| !v.is_empty());
    let ignored = r["ignored"].as_array().map_or(0, Vec::len);
    // 건너뛰기: 그 판을 건너뛰면 자동 확인은 skipped, 지금 확인(manual)은 다시 new
    let ver = r["version"].as_str().unwrap_or("").to_string();
    let skipped = update::update_set(json!({ "update_skip": ver })).is_ok() && update::check(false)["result"]["status"] == json!("skipped") && update::check(true)["result"]["status"] == json!("new");
    let _ = update::update_set(json!({ "update_skip": "" }));
    let state = update::state_json();
    // 설정 탭 화면(있으면): [지금 확인] → 새 판 상자
    let ui = ids.iter().any(|i| i == "settings").then(|| ctx.ask(&tab_label("settings"), "settings_ui", &SETTINGS_UI_JS.replace("%DIR%", &json!(dir.to_string_lossy()).to_string())).unwrap_or(Value::Null));
    let ui_ok = ui.as_ref().is_none_or(|u| u["found_visible"] == json!(true) && u["status"].as_str().is_some_and(|s| s.contains("새 판")) && u["inline_cleared"] == json!(true));
    let _ = update::update_set(json!({ "update_dir": "" }));
    json!({
        "pass": set && found_new && ignored >= 1 && skipped && ui_ok,
        "version": update::VERSION, "check": res, "ignored_count": ignored, "skip_works": skipped,
        "install": state["install"], "settings_ui": ui,
    })
}

/// 패드 탭의 영역 [링크 복사] 단추(`#regions .tools button.link`)가 `%WANT%`("on"|"off") 모양이 될 때까지(4초) 짧게 쪼개 보고 모습을 읽는다 — 패드 탭을 다시 열지 않고 껍데기가 알린 뒤 바뀌는지 본다.
const PAD_LINK_BUTTONS_JS: &str = r##"(async () => {
  const want = %WANT%;
  const btns = () => [...document.querySelectorAll("#regions .tools button.link")];
  const ok = () => { const b = btns(); return b.length > 0 && b.every((x) => x.disabled === (want === "off")); };
  const t0 = Date.now();
  while (!ok() && Date.now() - t0 < 4000) await new Promise((r) => setTimeout(r, 50));
  const b = btns();
  __ergo.report("pad_link_buttons", { want, count: b.length, disabled: b.filter((x) => x.disabled).length, title: b[0] ? b[0].title : null, done: ok() });
})();"##;

/// 설정 탭 `패드 폴더` 줄 화면 시험의 웹 쪽: `%BTN%`(pad-pick·pad-clear)을 누르고 `%WAIT%`(`value`: 입력칸이 `%ARG%` 가 될 때까지, `empty`: 비워질 때까지, `error`: 오류 알림에 `%ARG%` 글자가 뜰 때까지, `none`: 0.8초만) 기다린 뒤 줄의 모습을 읽는다.
const PAD_FOLDER_UI_JS: &str = r##"(async () => {
  const $ = (id) => document.getElementById(id);
  const toasts = () => [...document.querySelectorAll(".otoast-text")].map((t) => t.textContent).join(" | "); // 공용 알림(R0721)
  const arg = %ARG%, wait = %WAIT%;
  const done = () => wait === "value" ? $("pad-dir").value === arg : wait === "empty" ? $("pad-dir").value === "" : wait === "error" ? toasts().includes(arg) : false;
  const t0 = Date.now();
  if (%BTN%) $(%BTN%).click();
  while (!done() && Date.now() - t0 < (wait === "none" ? 800 : 4000)) await new Promise((r) => setTimeout(r, 50));
  const note = $("pad-note");
  __ergo.report("pad_folder_ui", { dir: $("pad-dir").value, placeholder: $("pad-dir").placeholder, clear_disabled: $("pad-clear").disabled, note_visible: !note.hidden, note: note.textContent, toasts: toasts(), done: done() });
})();"##;

/// 설정 탭 `패드 폴더`(R0726 뒤, 사용자 2026-12-05) — 단계마다 다른 프로세스(같은 설정 자리 `ERGODESIGNER_STATE_DIR`):
/// set = 처음엔 정한 폴더가 없고 → 없는 폴더는 거절(설정 그대로·글로 알림) → [고르기]로 시험 폴더를 정하면 곧바로 반영(저장 파일에도 적힘)되고 패드 [링크 복사]·노트의 `ergo://pad/` 열기가 된다,
/// keep = 다시 켠 뒤에도 남아 있고(저장 파일에서 읽음) 화면에도 보이며 → [지우기]로 곧바로 꺼지고 파일에서도 사라진다,
/// arg = `--pad-folder`(다른 폴더)가 있으면 저장값보다 앞서고(링크 기준이 시험 인자 폴더) 화면이 그 말을 한다.
/// [고르기]의 폴더 대화 상자는 못 누르므로 그 답만 `PadFolder::set_pick_hook` 으로 대신한다(검사·저장·반영·화면은 그대로 진짜 길).
fn pad_folder_test(ctx: &Ctx, phase: &str, dir: &std::path::Path, ids: &[String]) -> Value {
    use crate::{links::PadFolder, pad_folder, update};
    let state_ok = std::env::var_os("ERGODESIGNER_STATE_DIR").is_some_and(|v| !v.is_empty());
    let has = |t: &str| ids.iter().any(|i| i == t);
    if !state_ok || !has("settings") || !has("pad") || !has("note") {
        return json!({ "pass": false, "error": "ERGODESIGNER_STATE_DIR 이 시험 폴더가 아니거나 --bench-tabs 에 settings·note·pad 가 없다" });
    }
    let pf = ctx.app.state::<PadFolder>();
    let shell = ctx.app.state::<Shell>();
    let doc_of = |folder: &std::path::Path| folder.join("축").join("a.odboard");
    let file_value = || update::read_settings().get("pad_folder").cloned().unwrap_or(Value::Null);
    let ui = |btn: Option<&str>, wait: &str, arg: &str| {
        let js =
            PAD_FOLDER_UI_JS.replace("%BTN%", &json!(btn).to_string()).replace("%WAIT%", &json!(wait).to_string()).replace("%ARG%", &json!(arg).to_string());
        ctx.ask(&tab_label("settings"), "pad_folder_ui", &js).unwrap_or(Value::Null)
    };
    let link_of = |path: &std::path::Path| {
        let _ = tabs::open_or_show(&ctx.app, "pad");
        ctx.ask(
            &tab_label("pad"),
            "link_of",
            &LINK_OF_JS.replace("%PATH%", &json!(path.to_string_lossy()).to_string()).replace("%REGION%", &json!("r1").to_string()),
        )
    };
    let link_ok = |r: &Option<Value>| r.as_ref().is_some_and(|r| r["ok"] == json!(true) && r["uri"] == json!("ergo://pad/%EC%B6%95/a.odboard#r1"));
    let link_unset = |r: &Option<Value>| {
        r.as_ref().is_some_and(|r| r["ok"] == json!(false) && r["error"].as_str().is_some_and(|e| e.contains(crate::links::PAD_FOLDER_UNSET)))
    };
    let link_outside = |r: &Option<Value>| r.as_ref().is_some_and(|r| r["ok"] == json!(false) && r["error"].as_str().is_some_and(|e| e.contains("밖")));
    // 패드 탭에 문서를 열어 둔다(링크 기준과 무관하게 플러그인 열기 길로) — 그 영역 머리줄의 [링크 복사] 단추가 생긴다
    let open_doc_in_pad = |folder: &std::path::Path| {
        let _ = tabs::preload(&ctx.app, "pad");
        let opened = ergo_pad_plugin::open_at(&ctx.app, &doc_of(folder), None, None);
        let _ = tabs::open_or_show(&ctx.app, "pad");
        opened
    };
    let buttons = |want: &str| ctx.ask(&tab_label("pad"), "pad_link_buttons", &PAD_LINK_BUTTONS_JS.replace("%WANT%", &json!(want).to_string())).unwrap_or(Value::Null);
    let dir_text = dir.to_string_lossy().into_owned();
    let mut res = json!({ "phase": phase, "folder": dir_text });
    let mut ok = true;
    let mut check = |name: &str, good: bool, detail: Value| {
        ok &= good;
        res[name] = json!({ "pass": good, "detail": detail });
    };
    // 노트 탭의 `ergo://pad/` 열기 → 패드 탭이 앞으로 와서 그 문서의 r1 이 밝아지는가
    let open_from_note = |folder: &std::path::Path| {
        let _ = tabs::open_or_show(&ctx.app, "note");
        let r = ctx.ask(&tab_label("note"), "link_open", &LINK_OPEN_JS.replace("%URI%", &json!("ergo://pad/%EC%B6%95/a.odboard#r1").to_string()));
        let seen = ctx.ask(&tab_label("pad"), "pad_arrive", PAD_ARRIVE_JS);
        let good = doc_of(folder).is_file()
            && r.as_ref().is_some_and(|r| r["ok"] == json!(true))
            && shell.active().as_deref() == Some("pad")
            && seen.as_ref().is_some_and(|v| v["flash"] == json!(true) && v["regions"].as_u64().unwrap_or(0) > 0);
        (good, json!({ "result": r, "seen": seen }))
    };
    match phase {
        "set" => {
            let _ = update::update_set(json!({ "update_skip": "9.9.9" })); // 같은 파일의 다른 칸이 패드 폴더를 적고 지워도 남는지 keep 단계가 본다
            let start = (pf.get(), pf.saved(), file_value());
            check(
                "starts_unset",
                start.0.is_none() && start.1.is_none() && start.2.is_null() && link_unset(&link_of(&doc_of(dir))),
                json!({ "get": start.0, "file": start.2 }),
            );
            // 패드 탭이 문서를 연 채 먼저 열려 있다 — 폴더를 정하기 전이라 [링크 복사] 단추는 꺼져 있다
            let opened = open_doc_in_pad(dir);
            let off = buttons("off");
            check(
                "pad_buttons_off_when_unset",
                opened && off["done"] == json!(true) && off["title"] == json!(crate::links::PAD_FOLDER_UNSET),
                json!({ "opened": opened, "buttons": off }),
            );
            // 없는 폴더는 거절 — 설정·반영은 그대로, 화면은 글로 알림(오류 알림이 닫히기 전에 먼저 본다)
            let missing = dir.join("없는-폴더");
            pf.set_pick_hook(Some(Some(missing.clone())));
            let v = ui(Some("pad-pick"), "error", "찾을 수 없어요");
            check(
                "rejects_missing_folder",
                v["done"] == json!(true) && v["dir"] == json!("") && pf.get().is_none() && file_value().is_null(),
                json!({ "ui": v, "get": pf.get(), "file": file_value() }),
            );
            // 고르기 → 곧바로 반영(다시 켜지 않음) — 입력칸·저장 파일·`PadFolder`·패드 [링크 복사]·노트의 열기
            pf.set_pick_hook(Some(Some(dir.to_path_buf())));
            let v = ui(Some("pad-pick"), "value", &dir_text);
            check(
                "pick_applies_at_once",
                v["done"] == json!(true) && v["clear_disabled"] == json!(false) && pf.get().as_deref() == Some(dir) && file_value() == json!(dir_text),
                json!({ "ui": v, "get": pf.get(), "file": file_value() }),
            );
            // 패드 탭을 다시 열지 않았는데 [링크 복사] 단추가 켜졌다(껍데기가 열린 패드 탭에 다시 확인하게 알림)
            let on = buttons("on");
            check("open_pad_tab_buttons_turn_on", on["done"] == json!(true), json!(on));
            let r = link_of(&doc_of(dir));
            check("pad_link_copy_works", link_ok(&r), json!(r));
            let (good, d) = open_from_note(dir);
            check("note_opens_pad_link", good, d);
            // 취소하면 아무것도 안 바뀐다
            pf.set_pick_hook(Some(None));
            let v = ui(Some("pad-pick"), "none", "");
            check(
                "cancel_changes_nothing",
                v["dir"] == json!(dir_text) && pf.get().as_deref() == Some(dir) && file_value() == json!(dir_text),
                json!({ "ui": v }),
            );
        }
        "keep" => {
            // 다시 켠 뒤: 저장 파일에서 읽어 이미 켜져 있다
            check(
                "restored_at_start",
                pf.get().as_deref() == Some(dir) && pf.saved().as_deref() == Some(dir) && file_value() == json!(dir_text),
                json!({ "get": pf.get(), "file": file_value() }),
            );
            let v = ui(None, "none", "");
            check("screen_shows_saved", v["dir"] == json!(dir_text) && v["clear_disabled"] == json!(false) && v["note_visible"] == json!(false), json!(v));
            let r = link_of(&doc_of(dir));
            check("pad_link_copy_works", link_ok(&r), json!(r));
            let (good, d) = open_from_note(dir);
            check("note_opens_pad_link", good, d);
            let opened = open_doc_in_pad(dir);
            let on = buttons("on");
            check("pad_buttons_on_when_saved", opened && on["done"] == json!(true), json!({ "opened": opened, "buttons": on }));
            // 지우기 → 곧바로 꺼짐·파일에서도 사라짐
            let v = ui(Some("pad-clear"), "empty", "");
            let r = link_of(&doc_of(dir));
            check(
                "clear_applies_at_once",
                v["done"] == json!(true) && v["clear_disabled"] == json!(true) && pf.get().is_none() && file_value().is_null() && link_unset(&r),
                json!({ "ui": v, "get": pf.get(), "file": file_value(), "link": r }),
            );
            // 열려 있던 패드 탭의 [링크 복사] 단추가 다시 열지 않아도 꺼진다(꺼진 단추가 이유 글을 보인다)
            let off = buttons("off");
            check("open_pad_tab_buttons_turn_off", off["done"] == json!(true) && off["title"] == json!(crate::links::PAD_FOLDER_UNSET), json!(off));
            // 같은 설정 파일의 다른 칸(set 단계가 적어 둔 업데이트 칸)은 그대로
            check(
                "other_settings_kept",
                update::read_settings().get("update_skip") == Some(&json!("9.9.9")),
                json!({ "update_skip": update::read_settings().get("update_skip") }),
            );
        }
        "arg" => {
            // 시험 인자(`--pad-folder`)가 저장값보다 앞선다
            let forced = pf.forced();
            check(
                "starts_with_forced_arg",
                forced.is_some() && pf.get() == forced && pf.saved().is_none() && file_value().is_null(),
                json!({ "forced": forced, "get": pf.get() }),
            );
            pf.set_pick_hook(Some(Some(dir.to_path_buf())));
            let v = ui(Some("pad-pick"), "none", "");
            let forced_text = forced.as_ref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            check(
                "saved_value_does_not_beat_arg",
                pf.saved().as_deref() == Some(dir)
                    && file_value() == json!(dir_text)
                    && pf.get() == forced
                    && v["dir"] == json!(forced_text)
                    && v["note_visible"] == json!(true)
                    && v["note"].as_str().is_some_and(|n| n.contains("--pad-folder")),
                json!({ "ui": v, "saved": pf.saved(), "get": pf.get() }),
            );
            if let Some(f) = &forced {
                let r = link_of(&doc_of(f));
                check("link_base_is_the_arg_folder", link_ok(&r), json!(r));
                let r = link_of(&doc_of(dir));
                check("saved_folder_is_outside_the_arg_folder", link_outside(&r), json!(r));
            }
            let _ = pad_folder::clear(&ctx.app); // 이 단계의 저장값은 남기지 않는다
        }
        other => check("known_phase", false, json!(other)),
    }
    res["pass"] = json!(ok);
    res
}

pub fn run(app: AppHandle, opts: Opts, t_main: Instant) {
    let ctx = Ctx { app: app.clone() };
    let shell = app.state::<Shell>();
    let first = shell.first_id().expect("탭");
    let ids: Vec<String> = shell.tabs.iter().map(|t| t.id.clone()).filter(|id| opts.tabs.as_ref().is_none_or(|only| only.contains(id))).collect();
    assert!(ids.contains(&first), "--bench-tabs 에 처음 보일 탭({first})이 없다");
    let mut res = json!({
        "platform": std::env::consts::OS,
        "webview": tauri::webview_version().ok(),
        "tabs": ids,
    });
    let mut all_pass = true;

    // 1) 시작: 막대와 첫 탭이 준비(load 뒤 그림 틀 둘)를 알릴 때까지
    let origin = t_main;
    let bar_ready = ctx.store().find_after(BAR, "ready", origin, T30);
    let first_ready = ctx.store().find_after(&tab_label(&first), "ready", origin, T30);
    // 프로세스 시작과 main 사이(런타임 시작 몫). 프로세스 나이는 바깥 시계라 main 부터 잰 값에 더해 쓴다.
    let pre_main_ms = sysmem::process_age_ms().map(|a| a.saturating_sub(t_main.elapsed().as_millis() as u64));
    let since = |r: &Option<(Instant, Value)>| r.as_ref().map(|r| ms(r.0 - origin));
    res["startup"] = json!({
        "main_to_bar_ready_ms": since(&bar_ready),
        "main_to_first_tab_ready_ms": since(&first_ready),
        "process_start_to_main_ms_approx": pre_main_ms,
    });
    // 앱 준비: tabs.json 의 ready_selector 가 있는 탭은 그 화면이 그려졌을 때만 app_ready 가 true(page_init.js)
    let first_app_ready = first_ready.as_ref().map(|r| r.1["app_ready"] != json!(false));
    res["startup"]["first_tab_app_ready"] = json!(first_app_ready);
    all_pass &= bar_ready.is_some() && first_ready.is_some() && first_app_ready == Some(true);

    // 2) 메모리 — 막대 + 첫 탭만(3초 쉬고)
    sleep(Duration::from_secs(3));
    res["memory"] = json!({ "bar_and_first_tab_3s": sysmem::tree() });

    // 3) 탭 처음 열기: 막대 단추를 눌러(막대 → shell_switch_tab → 만들기) 그 탭이 '준비'를 알릴 때까지. 사용자가 누르는 길 그대로다.
    let mut first_open = json!({});
    for id in ids.iter().filter(|i| **i != first) {
        // 막대에 단추가 없는 숨은 탭(명령 팔레트 — Ctrl+K 로만 열린다, R0746 나3)은 누를 단추가 없다 — 단추 길 시험에서 뺀다(권한 표는 아래 7)가 그 웹뷰도 본다)
        if shell.tabs.iter().any(|t| &t.id == id && t.hidden) {
            first_open[id] = json!({ "hidden": true });
            continue;
        }
        let t0 = Instant::now();
        ctx.eval(BAR, &format!("document.querySelector('[data-tab=\"{id}\"]').click()"));
        let ready = ctx.store().find_after(&tab_label(id), "ready", t0, T30);
        let app_ready = ready.as_ref().map(|r| r.1["app_ready"] != json!(false));
        all_pass &= app_ready == Some(true);
        first_open[id] = json!({ "click_to_ready_ms": ready.map(|r| ms(r.0 - t0)), "app_ready": app_ready });
    }
    res["first_open"] = first_open;

    // 4) 메모리 — 탭 전부 연 뒤 10초(기준 실측과 같은 시점)
    sleep(Duration::from_secs(10));
    res["memory"]["all_tabs_10s"] = sysmem::tree();

    // 5) 크기 바꾸기: 보이는 탭은 바로, 숨은 탭은 보일 때 — 막대 높이도 본다
    let win = app.get_window(MAIN).expect("주 창");
    let mut rows = vec![];
    let mut layout_ok = true;
    let mut first_frame_stale = 0u32;
    for (w, h) in [(900.0, 600.0), (1200.0, 760.0), (800.0, 500.0)] {
        let _ = win.set_size(LogicalSize::new(w, h));
        sleep(Duration::from_millis(700));
        let (ew, eh) = ctx.expected_tab_size();
        let bar = ctx.size_of(BAR);
        let bar_ok = bar.is_some_and(|b| near(b.0, ew) && near(b.1, BAR_H));
        // 숨은 채 크기가 바뀐 탭도 보인 뒤에는 맞아야 한다(show 때 set_bounds 다시). 보인 직후 첫 그림 틀의 크기는 따로 센다.
        let mut tab_rows = json!({});
        for id in &ids {
            let first_frame = ctx.switch_timed(id).map(|s| (s.1, s.2));
            sleep(Duration::from_millis(200));
            let settled = ctx.size_of(&tab_label(id));
            let ok = settled.is_some_and(|g| near(g.0, ew) && near(g.1, eh));
            first_frame_stale += u32::from(!first_frame.is_some_and(|g| near(g.0, ew) && near(g.1, eh)));
            layout_ok &= ok;
            tab_rows[id] = json!({ "first_frame": first_frame.map(|g| [g.0, g.1]), "settled": settled.map(|g| [g.0, g.1]), "ok": ok });
        }
        layout_ok &= bar_ok;
        rows.push(json!({ "set": [w, h], "expected_tab": [ew, eh], "bar_reported": bar.map(|b| [b.0, b.1]), "bar_ok": bar_ok, "tabs_after_show": tab_rows }));
    }
    res["layout"] = json!({ "pass": layout_ok, "first_frame_wrong_size_of_9": first_frame_stale, "resizes": rows });
    all_pass &= layout_ok;

    // 6) 전환 20회(탭 셋을 돌아가며) — 바꾸고 그 탭의 첫 그림 틀까지
    let (ew, eh) = ctx.expected_tab_size();
    let (mut lat, mut miss, mut wrong, mut first_frame_wrong) = (vec![], 0, 0, 0);
    for i in 0..20 {
        let id = &ids[(i + 1) % ids.len()];
        match ctx.switch_timed(id) {
            Some((t, w, h)) => {
                lat.push(t);
                first_frame_wrong += u32::from(!(near(w, ew) && near(h, eh)));
            }
            None => miss += 1,
        }
        sleep(Duration::from_millis(100));
        wrong += u32::from(!ctx.size_of(&tab_label(id)).is_some_and(|g| near(g.0, ew) && near(g.1, eh)));
    }
    res["switch_20x"] = json!({ "stats": stats(lat), "no_response": miss, "wrong_size": wrong, "first_frame_wrong_size": first_frame_wrong });
    all_pass &= miss == 0 && wrong == 0;

    // 노트 화면이 진짜로 그려졌는지(자동 확인 — 캡처 도구가 없는 PC 에서 화면 대신 DOM 으로): #app 안 요소와 글자 수
    if ids.iter().any(|i| i == "note") {
        let _ = tabs::open_or_show(&app, "note");
        sleep(Duration::from_millis(300));
        let screen = ctx.ask(
            &tab_label("note"),
            "note_screen",
            "(() => { const a = document.querySelector('#app'); __ergo.report('note_screen', { title: document.title, children: a ? [...a.children].map((e) => e.tagName.toLowerCase() + (e.className ? '.' + String(e.className).split(' ')[0] : '')).slice(0, 8) : null, text_len: a ? a.innerText.length : 0, w: innerWidth, h: innerHeight }); })()",
        );
        let screen_ok = screen.as_ref().is_some_and(|v| v["children"].as_array().is_some_and(|c| !c.is_empty()) && v["text_len"].as_u64().unwrap_or(0) > 20);
        res["note_screen"] = json!({ "pass": screen_ok, "dom": screen });
        all_pass &= screen_ok;
    }

    // 패드 화면: 어댑터가 탭 안임을 알고·화면 틀이 그려졌고·패드 CSP 가 걸렸고·접두 없는 이름이 plugin:pad 로 가는지
    if ids.iter().any(|i| i == "pad") {
        let _ = tabs::open_or_show(&app, "pad");
        sleep(Duration::from_millis(300));
        let screen = ctx.ask(&tab_label("pad"), "pad_screen", PAD_SCREEN_JS);
        let ok = screen.as_ref().is_some_and(|v| {
            v["host"]["embedded"] == json!(true)
                && v["host"]["hostAvailable"] == json!(false)
                && v["frame"]["ribbon"][1].as_u64().unwrap_or(0) > 0
                // 본문 자리는 영역이나 빈 화면 안내 카드 둘 중 하나가 정확히 하나만 채운다(문서가 없으면 안내 카드, 있으면 영역)
                && (v["frame"]["regions"][0].as_u64().unwrap_or(0) > 0) != (v["frame"]["empty_start"][0].as_u64().unwrap_or(0) > 0)
                && v["with_doc"]["opened"] == json!(true)
                && v["with_doc"]["regions"][0].as_u64().unwrap_or(0) > 100
                && v["with_doc"]["regions"][1].as_u64().unwrap_or(0) > 100
                && v["with_doc"]["closed"] == json!(true)
                && v["frame"]["buttons"].as_u64().unwrap_or(0) > 5
                && v["inline_style_allowed"] == json!(true)
                && v["corners"] == json!({ "loop_r": "8px", "regions_bl": "8px", "regions_br": "8px", "frame_r": "8px", "ribbon_r": "8px", "r_md": "6px" })
                && v["invoke_ok"] == json!(true)
                && v["doc_id"] == json!(true)
                && v["book_frame"] == json!({ "violated": null, "loaded": true })
        });
        res["pad_screen"] = json!({ "pass": ok, "dom": screen });
        all_pass &= ok;
    }

    // 허브 화면: 어댑터가 탭 안임을 알고·머리 줄 없이 칸 틀·탭 줄 끝 [⋯] 가 그려졌고·허브 CSP 가 걸렸고·접두 없는 이름이 plugin:hub 로 가는지(`app_info` 의 버전이 그 증거)
    if ids.iter().any(|i| i == "hub") {
        let _ = tabs::open_or_show(&app, "hub");
        sleep(Duration::from_millis(300));
        let screen = ctx.ask(&tab_label("hub"), "hub_screen", HUB_SCREEN_JS);
        let ok = screen.as_ref().is_some_and(|v| {
            v["frame"] == json!("embedded")
                && v["head_gone"] == json!(true)
                && v["panes"] == json!(true)
                && v["corners"] == json!({ "pane": "8px", "pane_box": "8px", "head": null, "r_card": "8px", "r_tile": "6px" })
                && v["ergobot_buttons"] == json!(0)
                && v["buttons"].as_u64().unwrap_or(0) == 2 // 칸마다 [⋯] 하나(분할일 때 오른쪽·아니면 왼쪽 것만 보인다)
                && v["window_buttons"] == json!(0)
                && v["csp_hub"] == json!(true)
                && v["startup_ok"] == json!(true)
        });
        res["hub_screen"] = json!({ "pass": ok, "dom": screen });
        all_pass &= ok;
    }

    // 7) 권한: 웹뷰마다 같은 명령을 불러 본다. 허용 목록 밖은 Tauri 가 'not allowed' 로 거절해야 한다.
    let active = shell.active().unwrap_or_else(|| first.clone());
    let probe = PROBE_JS.replace("%ACTIVE%", &active).replace("%CMDS%", &json!(&PROBES[..]).to_string()).replace("%ARGS%", PROBE_ARGS);
    app.state::<crate::links::PadFolder>().set_probing(true);
    app.state::<crate::vault::Vault>().set_probing(true); // 설정 탭의 `pad_folder_pick`·`pad_folder_clear` 가 허용되어 몸체가 돌아도 대화 상자도 변경도 없다
    let mut acl = json!({});
    let mut acl_ok = true;
    for label in std::iter::once(BAR.to_string()).chain(ids.iter().map(|i| tab_label(i))) {
        // 허용되어야 하는 명령(나머지는 거절). 근거는 capabilities/*.json.
        let allowed: &[&str] = match label.as_str() {
            BAR => &["shell_tabs", "shell_switch_tab", "shell_status"], // shell_status: 막대의 상태 점(R0746 가10) — 탭은 거절
            // 앱 사이 링크(`ergo_open`·`ergo_link_of`, R0726)는 노트·패드·허브 탭만 — 막대·설정 탭은 거절. 2단계 `ergo_task_new` 는 노트·패드 탭만, `ergo_peek` 는 노트 탭만(허브 탭은 둘 다 거절). 인자(uri·path)를 안 주고 불러 몸체는 돌지 않는다(인자 오류로 끝나는 것이 '허용')
            "tab-note" => &["plugin:note|app_notices", "plugin:note|vault_list", "plugin:fs|exists", "ergo_open", "ergo_link_of", "ergo_sense_doc", "ergo_sense_notes", "ergo_task_new", "ergo_peek", "ergo_open_pad_file", "vault_report", "vault_current", "ergo_settings_import", "ergo_settings_set", "sync_link"], // 노트 동기화 접속 정보 `sync_link`(R0739 4c)는 노트 탭만 · 한 볼트(R0739): 노트가 연 볼트를 알리는 둘은 노트 탭만 · 설정을 볼트에 두는 둘(R0743)은 노트·패드 탭만
            "tab-pad" => &["plugin:pad|perf_enabled", "plugin:event|emit", "ergo_open", "ergo_link_of", "ergo_sense_doc", "ergo_task_new", "ergo_pad_recent", "ergo_settings_import", "ergo_settings_set"],
            // 허브 탭은 공용 명령(hub:default)과 떠 있는 창 명령 열하나(R0748)만 — 이벤트 내보내기(`plugin:event|emit`)는 없다. 업데이트(update_*)는 어느 웹뷰도 못 받는다(실행 파일 주인 전용 묶음 hub:owner 는 이 껍데기에 없다)
            "tab-hub" => &["plugin:hub|app_info", "plugin:hub|float_actions_take", "plugin:hub|float_tab_front", "plugin:hub|float_can_open", "plugin:hub|float_tab_list", "plugin:hub|float_toolbox_open", "plugin:hub|float_tab_open", "plugin:hub|float_tab_forget", "plugin:hub|float_flush_all", "plugin:hub|float_task_edit", "plugin:hub|float_clock_set_on", "plugin:hub|float_meeting_open", "ergo_open", "ergo_link_of", "ergo_sense_doc"],
            // 자기 업데이트 명령(껍데기 update_*)은 설정 탭만(R0714 3차)
            // 패드 폴더 설정(`pad_folder_*`)도 설정 탭만(src/pad_folder.rs) — 시험은 아래 `set_probing` 으로 [고르기]·[지우기] 가 대화 상자도 변경도 없이 돌아오게 해 둔다
            "tab-settings" => &["update_state", "pad_folder_state", "pad_folder_pick", "pad_folder_clear", "vault_state", "vault_pick", "vault_clear", "vault_use_note", "drawbom_import_state", "sync_state", "sync_connect", "sync_set", "prefs_state", "prefs_set", "app_settings_state", "app_settings_open", "app_setting_set", "palette_run"], // 앱별 설정 한 틀 셋(R0746 나2 2단계: 인자 없이 부르면 몸체 앞에서 거절) · 설정 탭 [화면·창] 두 줄(R0746 가5)·디자이너 동기화(R0739 4b)·한 볼트 설정(R0739)도 설정 탭만(나머지 sync_* 셋은 인자 없이 불러 몸체가 돌기 때문에 표에 넣지 않는다 — 권한 파일은 시험 `sync_commands_are_registered_everywhere` 가 본다) — [고르기]·[지우기] 는 set_probing 으로 아무것도 안 바꾼다
            // 한 곳에서 찾기(R0726 3단계): 찾기 명령 둘은 찾기 탭만, 결과 열기(`ergo_open`)도 받는다. 링크 복사·미리보기·다른 껍데기 명령은 없다(사내 결과가 PC 밖으로 나가는 길을 두지 않는다). 인자 없이 불러 인자 오류로 끝나는 것이 '허용'(`ergo_search_back` 은 찾기 탭이 안 보이는 때라 아무것도 안 한다)
            "tab-search" => &["ergo_open", "ergo_search", "ergo_search_back"],
            // 명령 팔레트(R0746 나3): 목록 읽기·알린 명령 고르기·Esc — 다른 껍데기 명령은 없다
            "tab-palette" => &["palette_state", "palette_run", "palette_back"],
            _ => &[],
        };
        let got = ctx.ask(&label, "probe", &probe);
        let mut row = json!({});
        let mut ok = got.is_some();
        for c in PROBES {
            let v = got.as_ref().and_then(|g| g[c].as_str()).unwrap_or("무응답");
            let want_ok = allowed.contains(&c);
            let good = if want_ok { v != "무응답" && !v.contains("not allowed") } else { v.starts_with("err") && v.contains("not allowed") };
            ok &= good;
            row[c] = json!({ "result": v, "expected": if want_ok { "허용" } else { "거절" }, "pass": good });
        }
        acl_ok &= ok;
        acl[label] = row;
    }
    app.state::<crate::links::PadFolder>().set_probing(false);
    app.state::<crate::vault::Vault>().set_probing(false);
    res["acl"] = json!({ "pass": acl_ok, "per_webview": acl });
    all_pass &= acl_ok;

    // 7b) 출처: 노트 탭만 앱 출처, 나머지는 껍데기 전용 출처여야 한다(같은 웹 환경에서 저장소를 가르는 기준). --shared-origin 이면 모두 같아야 한다(대조).
    let mut origins = json!({});
    for label in std::iter::once(BAR.to_string()).chain(ids.iter().map(|i| tab_label(i))) {
        origins[label.as_str()] = ctx.ask(&label, "origin", "__ergo.report('origin', location.origin)").unwrap_or(Value::Null);
    }
    let note_origin = origins["tab-note"].clone();
    let others_differ = origins.as_object().unwrap().iter().filter(|(k, _)| k.as_str() != "tab-note").all(|(_, v)| !v.is_null() && *v != note_origin);
    let all_same = origins.as_object().unwrap().values().all(|v| *v == note_origin);
    // 패드 탭은 껍데기 전용 출처 — 막대와 같고 노트(앱 출처)와 다르다. 패드 화면이 따로 출처를 가질 까닭이 없다(저장소는 localStorage 한 키뿐).
    let pad_on_shell_origin = !ids.iter().any(|i| i == "pad") || (!origins["tab-pad"].is_null() && origins["tab-pad"] == origins[BAR]);
    let hub_on_shell_origin = !ids.iter().any(|i| i == "hub") || (!origins["tab-hub"].is_null() && origins["tab-hub"] == origins[BAR]);
    // 노트 탭이 목록에 없으면(--bench-tabs) 노트 출처 대조는 건너뛰고, 열린 탭이 모두 막대와 같은 껍데기 전용 출처인지만 본다
    let has_note = ids.iter().any(|i| i == "note");
    let origin_ok = if !has_note {
        origins.as_object().unwrap().values().all(|v| !v.is_null() && *v == origins[BAR])
    } else {
        !note_origin.is_null() && if shell.shared_origin() { all_same } else { others_differ && pad_on_shell_origin && hub_on_shell_origin }
    };
    res["origins"] = json!({ "pass": origin_ok, "shared_origin_control": shell.shared_origin(), "pad_same_origin_as_bar": pad_on_shell_origin, "hub_same_origin_as_bar": hub_on_shell_origin, "per_webview": origins });
    all_pass &= origin_ok;

    // 7d) 앱 사이 링크 2단계 — 패드 문서가 아직 안 열린 길을 보려고 1단계 시험(문서를 여는)보다 먼저 돈다
    if opts.links2 {
        let links2 = links2_test(&ctx, &ids, opts.hub_data.as_deref());
        all_pass &= links2["pass"] == json!(true);
        res["links2"] = links2;
    }

    // 7c) 앱 사이 링크(R0726)
    let links = links_test(&ctx, &ids);
    all_pass &= links["pass"] == json!(true);
    res["links"] = links;

    // 7f) 한 곳에서 찾기(R0726 3단계)
    if opts.search && ids.iter().any(|i| i == "search") {
        let s = search::run(&ctx, &ids, &opts);
        all_pass &= s["pass"] == json!(true);
        res["search"] = s;
    }

    // 7g) 한 볼트(R0739)
    if opts.vault_check.is_some() {
        let t = vault::run(&ctx, &ids, &opts);
        all_pass &= t["pass"] == json!(true);
        res["vault"] = t;
    }

    // 7h) 설정이 볼트로 모이는 길(R0743)
    if opts.vault_settings.is_some() {
        let t = vsettings::run(&ctx, &ids, &opts);
        all_pass &= t["pass"] == json!(true);
        res["vault_settings"] = t;
    }

    // 8) 막대 단추를 눌러 탭이 바뀌는 길(막대 → shell_switch_tab → 껍데기)
    let target = ids.iter().find(|i| shell.active().as_deref() != Some(i.as_str())).cloned().unwrap_or_else(|| first.clone());
    ctx.eval(BAR, &format!("document.querySelector('[data-tab=\"{target}\"]').click()"));
    let end = Instant::now() + T3;
    while Instant::now() < end && shell.active().as_deref() != Some(target.as_str()) {
        sleep(Duration::from_millis(20));
    }
    let clicked = shell.active().as_deref() == Some(target.as_str());
    res["bar_click_switch"] = json!({ "target": target, "pass": clicked });
    all_pass &= clicked;

    // 9) 단일 실행: 창을 숨기고 두 번째 실행을 `--tab <다른 탭>` 으로 띄운다 — 두 번째는 바로 끝나고 첫 창이 다시 보이고 그 탭이 열려야 한다(단독판이 껍데기가 켜진 것을 보고 넘기는 길)
    let _ = win.hide();
    let want_tab = ids.iter().find(|i| shell.active().as_deref() != Some(i.as_str())).cloned().unwrap_or_else(|| first.clone());
    let t0 = Instant::now();
    let child = std::env::current_exe().ok().and_then(|exe| Command::new(exe).args(["--tab", &want_tab]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok());
    let mut exit = None;
    if let Some(mut c) = child {
        let end = Instant::now() + T30;
        while Instant::now() < end {
            if let Ok(Some(st)) = c.try_wait() {
                exit = Some(st.code());
                break;
            }
            sleep(Duration::from_millis(20));
        }
        if exit.is_none() {
            let _ = c.kill();
        }
    }
    let second_ms = ms(t0.elapsed());
    let got = ctx.store().find_after("shell", "second_instance", t0, T3).is_some();
    let visible = win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(true);
    // 두 번째 실행이 넘긴 --tab 탭이 열렸나(탭 열기는 별도 스레드라 잠깐 기다린다)
    let end = Instant::now() + T3;
    while Instant::now() < end && shell.active().as_deref() != Some(want_tab.as_str()) {
        sleep(Duration::from_millis(20));
    }
    let tab_opened = shell.active().as_deref() == Some(want_tab.as_str());
    let single_ok = exit == Some(Some(0)) && got && visible && tab_opened;
    res["single_instance"] = json!({
        "pass": single_ok, "second_exit_code": exit, "second_run_ms": second_ms, "callback_received": got, "first_window_visible_again": visible,
        "tab_arg": want_tab, "tab_arg_opened": tab_opened,
    });
    all_pass &= single_ok;

    // 9b) 첫 실행의 `--tab <id>`: 처음 보일 탭이 그 탭인가(--tab 을 안 줬으면 건너뜀)
    if let Some(t) = &opts.tab {
        let ok = shell.first_id().as_deref() == Some(t.as_str()) || !shell.tabs.iter().any(|x| &x.id == t);
        res["tab_arg_first_launch"] = json!({ "pass": ok, "requested": t, "first": shell.first_id() });
        all_pass &= ok;
    }

    // 9c) 창 틀·트레이·X: OS 제목 표시줄이 없고, 트레이 아이콘이 올라가 있고, 닫기(X)가 창을 숨기되 프로세스는 살아 있고, 트레이 [열기] 가 다시 보인다
    let decorated = win.is_decorated().unwrap_or(true);
    let icon_up = tray::icon_up() && app.tray_by_id(tray::ICON_ID).is_some();
    let _ = win.show();
    let _ = win.close(); // 닫기 단추와 같은 길 — CloseRequested → tray::on_close_requested
    sleep(Duration::from_millis(500));
    let hidden_after_x = !win.is_visible().unwrap_or(true);
    tray::on_menu(&app, tray::MENU_OPEN);
    sleep(Duration::from_millis(300));
    let shown_after_open = win.is_visible().unwrap_or(false);
    let frame_ok = !decorated && icon_up && hidden_after_x && shown_after_open;
    res["frame_tray_close"] = json!({
        "pass": frame_ok, "decorated": decorated, "tray_icon_up": icon_up, "hidden_after_x": hidden_after_x, "shown_after_tray_open": shown_after_open,
        "edge_px": tabs::EDGE,
    });
    all_pass &= frame_ok;

    // 9d) 종료 신호(R0714 3차): 노트 탭이 저장을 밀어 넣은 뒤 답을 주는가 — 남은 글 없음이면 바로(고정 대기 없이), 저장 안 된 글이 있으면 Dirty, 답이 없으면 상한 뒤 Timeout.
    {
        let q = quit_flush_test(&ctx, ids.iter().any(|i| i == "note"));
        all_pass &= q["pass"].as_bool().unwrap_or(false);
        res["quit_flush"] = q;
    }

    // 9d-2) 허브 탭이 새 창 응답 없음을 `{dirty:true, timeout:true}` 로 답하면 껍데기는 저장 실패(Dirty)가 아니라 답 없음(Timeout)으로 본다 — 두 번째 종료에서 끝낼 수 있게(R0748 결함 찾기 2회차 1). 같은 답에서 timeout 이 없으면 Dirty
    if ids.iter().any(|i| i == "hub") {
        let hub = tab_label("hub");
        let answer = |body: &str| {
            ctx.eval(&hub, &format!("window.__ergoQuitOrig = window.__ergoQuitOrig || window.__ergoQuit; window.__ergoQuit = () => __ergo.report('quit_flush', {body})"));
            let r = tray::flush_tabs(&ctx.app);
            (format!("{:?}", r.0), (r.1 * 10.0).round() / 10.0)
        };
        let t = answer("{ dirty: true, timeout: true, reason: '새 창 1개가 저장을 마치지 못했습니다' }");
        let d = answer("{ dirty: true, reason: '디스크 가득' }");
        ctx.eval(&hub, "window.__ergoQuit = window.__ergoQuitOrig");
        let ok = t.0 == "Timeout" && t.1 < 1500.0 && d.0 == "Dirty";
        all_pass &= ok;
        res["quit_flush_hub_timeout"] = json!({ "pass": ok, "timeout_answer": { "result": t.0, "ms": t.1 }, "failed_answer": { "result": d.0, "ms": d.1 } });
    }

    // 9e) 색 파일 `launcher` 줄 연결(--bench-colors)
    if opts.colors {
        let c = colors_test(&ctx, &ids);
        all_pass &= c["pass"].as_bool().unwrap_or(false);
        res["colors"] = c;
        let ti = tab_icon_test(&ctx); // 막대 탭 아이콘 색(R0737) — 색 파일을 고치므로 위 시험 뒤에
        all_pass &= ti["pass"].as_bool().unwrap_or(false);
        res["tab_icons"] = ti;
    }

    // 9e2) 밝게·어둡게 공유(--bench-theme-share)
    if opts.theme_share {
        let t = theme_share_test(&ctx, &ids);
        all_pass &= t["pass"].as_bool().unwrap_or(false);
        res["theme_share"] = t;
    }

    // 9e3) 읽기 전용 색 파일 폴더(--bench-theme-share-ro)
    if opts.theme_share_ro {
        let t = theme_share_ro_test(&ctx, &ids);
        all_pass &= t["pass"].as_bool().unwrap_or(false);
        res["theme_share_ro"] = t;
    }

    // 9f) 자기 업데이트 확인(--bench-update <폴더>)
    if let Some(dir) = &opts.update_dir {
        let u = update_test(&ctx, dir, &ids);
        all_pass &= u["pass"].as_bool().unwrap_or(false);
        res["update"] = u;
    }

    // 9g) 설정 탭 패드 폴더(--bench-pad-folder <단계> <폴더>)
    if let Some((phase, dir)) = &opts.pad_folder {
        let t = pad_folder_test(&ctx, phase, dir, &ids);
        all_pass &= t["pass"].as_bool().unwrap_or(false);
        res["pad_folder"] = t;
    }

    // 10) 자료 폴더 공유: 노트 탭 웹뷰가 단독판과 같은 자료 폴더·출처를 쓰는지(쓰기·읽기 어느 쪽이든 단독판 시험 도구와 짝). 다른 탭은 그 값을 못 봐야 한다.
    if let Some(sh) = &opts.share {
        let note = tab_label("note");
        let js = |mode: &str, label: &str| ctx.ask(label, "share", &SHARE_JS.replace("%TOKEN%", &json!(sh.token).to_string()).replace("%MODE%", mode));
        let mine = js(if sh.write { "write" } else { "read" }, &note).unwrap_or(Value::Null);
        let mut others = json!({});
        let mut blind = true;
        for id in ids.iter().filter(|i| *i != "note") {
            let d = js("peek", &tab_label(id)).unwrap_or(Value::Null);
            // 같은 웹 환경이라 저장소를 가르는 것은 출처뿐이다: 출처가 노트 탭과 다르고, 노트 탭이 쓴 시험 DB 가 이름 목록에도 안 보여야 한다
            let probe_db_seen = d["dbs"].as_array().is_some_and(|a| a.contains(&json!("ergo-share-probe")));
            blind &= d["ls"] != json!(sh.token) && d["idb"] != json!(sh.token) && d["error"].is_null() && !d.is_null() && d["origin"] != mine["origin"] && !probe_db_seen;
            others[id] = d;
        }
        let sees = mine["error"].is_null() && mine["idb"] == json!(sh.token) && mine["ls"] == json!(sh.token);
        let pass = sees && blind;
        res["data_share_test"] = json!({
            "pass": pass, "mode": if sh.write { "write" } else { "read" }, "token": sh.token,
            "note_tab": mine, "note_tab_has_token": sees, "other_tabs_blind": blind, "other_tabs": others,
        });
        all_pass &= pass;
    }

    // 11) 지어낸 볼트: 폴더 고르기 대화는 못 누르므로 범위에 더하는 일만 앱이 대신하고, 읽기는 노트 탭이 plugin:note 로 한다
    if let Some(vault) = opts.vault.as_ref().filter(|_| ids.iter().any(|i| i == "note")) {
        use tauri_plugin_fs::FsExt;
        let allowed = if opts.vault_add { app.fs_scope().allow_directory(vault, true).is_ok() } else { app.fs_scope().is_allowed(vault) && app.fs_scope().is_allowed(vault.join("가.md")) };
        let root = vault.to_string_lossy().to_string();
        let outside = vault.parent().map_or_else(|| root.clone(), |p| p.to_string_lossy().to_string());
        let js = VAULT_JS.replace("%ROOT%", &json!(root).to_string()).replace("%OUT%", &json!(outside).to_string());
        let got = ctx.ask(&tab_label("note"), "vault", &js).unwrap_or(Value::Null);
        let read_ok = got["error"].is_null() && got["files"].as_array().is_some_and(|f| !f.is_empty());
        let outside_rejected = got["outside"].as_str().is_some_and(|o| o.contains("볼트 폴더가 아니"));
        let fs_ok = got["fs"]["available"] == json!(true) && got["fs"].as_object().is_some_and(|o| o.iter().filter(|(k, _)| *k != "available").all(|(_, v)| v == "ok"));
        let pass = allowed && read_ok && outside_rejected && fs_ok;
        res["vault_test"] = json!({ "pass": pass, "scope_added": opts.vault_add && allowed, "scope_remembered_from_note": !opts.vault_add && allowed, "scope_imported_files": app.state::<crate::scope_import::Imported>().0, "read_ok": read_ok, "outside_rejected": outside_rejected, "plugin_fs_ok": fs_ok, "result": got });
        all_pass &= pass;
    }

    // 11b) 허브 탭의 윈도 전용 기능 + 클립보드 왕복 — 지어낸 폴더·파일(허브 자료 폴더 시험 폴더 안)로만. 윈도는 셋 다 되어야 통과, 그 밖의 OS 는 오류 글("윈도에서만")만 본다.
    if let Some(dir) = opts.hub_data.as_ref().filter(|_| ids.iter().any(|i| i == "hub")) {
        let work = dir.join("feature-test");
        let file = work.join("가짜 도면.txt");
        let made = fs::create_dir_all(&work).is_ok() && fs::write(&file, "허브 탭 시험용 지어낸 파일").is_ok();
        let js = HUB_FEATURES_JS
            .replace("%OS%", &json!(std::env::consts::OS).to_string())
            .replace("%FILE%", &json!(file.to_string_lossy()).to_string())
            .replace("%DIR%", &json!(work.to_string_lossy()).to_string());
        let got = ctx.ask(&tab_label("hub"), "hub_features", &js).unwrap_or(Value::Null);
        let pass = if cfg!(windows) {
            made && got["copy_files"]["value"] == json!(1) && got["open_one"]["ok"] == json!(true) && got["clipboard_roundtrip"]["value"] == json!("허브 탭 클립보드 시험 123")
        } else {
            made && got["copy_files"]["error"].as_str().is_some_and(|e| e.contains("윈도에서만"))
        };
        res["hub_features_test"] = json!({ "pass": pass, "dom": got, "note": if cfg!(windows) { "윈도: 파일 복사 1·탐색기 열기 성공·글자 클립보드 왕복 일치" } else { "비윈도: 파일 복사가 '윈도에서만' 오류로 끝나야 통과(나머지는 참고)" } });
        all_pass &= pass;
    }

    // 11b) 패드 기호 계산 한 번(--pad-sym): 같은 exe 옆 파이썬 런타임으로 solve → 곱 −4
    if opts.pad_sym {
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()));
        let runtime = std::env::var_os("PAD_SYMPY_RUNTIME").map(PathBuf::from).or_else(|| exe_dir.map(|d| d.join("sympy-runtime")));
        let runtime_ok = runtime.as_ref().is_some_and(|d| d.join("python.exe").is_file() && d.join("py").join("sympy_sidecar.py").is_file());
        let t0 = Instant::now();
        let got = ctx.ask(&tab_label("pad"), "pad_sym", PAD_SYM_JS).unwrap_or(Value::Null);
        let pass = runtime_ok && got["p"]["text"].as_str().is_some_and(|t| t.starts_with("-4"));
        res["pad_sym"] = json!({ "pass": pass, "runtime_dir": runtime, "runtime_found": runtime_ok, "elapsed_ms": ms(t0.elapsed()), "dom": got });
        all_pass &= pass;
    }

    // 12) 패드 PDF: 플러그인의 숨은 인쇄 창(ergoshell 체계·패드 CSP)이 열려 그리기를 마치고(윈도는 PrintToPdf 로 파일까지) 끝나는지
    if let Some(path) = &opts.pad_pdf {
        let _ = fs::remove_file(path);
        let t0 = Instant::now();
        let got = tauri::async_runtime::block_on(ergo_pad_plugin::selftest_print(&app, path));
        let head = fs::read(path).ok().map(|b| b.starts_with(b"%PDF"));
        // 윈도 밖은 인쇄 창이 그려져 준비 신호를 낸 뒤 "Windows 에서만" 오류가 난다 — 그 오류까지 왔으면 창 열기·그리기는 된 것
        let (pass, reached) = match &got {
            Ok(size) if cfg!(windows) => (*size > 0 && head == Some(true), true),
            Ok(_) => (false, true),
            Err(e) => (!cfg!(windows) && e.contains("Windows"), e.contains("Windows")),
        };
        res["pad_pdf"] = json!({
            "pass": pass, "print_window_ready": reached, "elapsed_ms": ms(t0.elapsed()),
            "size": got.as_ref().ok(), "pdf_header": head, "error": got.as_ref().err(),
            "note": if cfg!(windows) { "윈도: PDF 파일이 써지고 %PDF 로 시작해야 통과" } else { "비윈도: 인쇄 창이 준비 신호를 낸 뒤 'Windows 에서만' 오류가 나야 통과(PrintToPdf 는 윈도 전용)" },
        });
        all_pass &= pass;
    }

    res["pass"] = json!(all_pass);
    let text = serde_json::to_string_pretty(&res).unwrap();
    if let Some(p) = opts.out.parent() {
        let _ = fs::create_dir_all(p);
    }
    if let Err(e) = fs::write(&opts.out, &text) {
        eprintln!("결과 파일 쓰기 실패 {}: {e}", opts.out.display());
    }
    println!("{text}");
    // 끝낼 때도 트레이 [종료] 와 같은 길(열린 탭에 저장 밀어 넣기 → 잠깐 뒤 종료)을 탄다 — 이 길이 막히면 시험이 끝나지 않아 실행 스크립트의 timeout 이 잡는다
    if all_pass {
        tray::on_menu(&app, tray::MENU_QUIT);
    } else {
        app.exit(2);
    }
}
