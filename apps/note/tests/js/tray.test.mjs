// 설치형 트레이(사용자 2026-10-25 "트레이아이콘 기능도 추가해줘"): 닫기 → 저장 → (처음 한 번만 안내) → 숨기기,
// 끝내기 → 저장 → 못 한 글이 있으면 끝내지 않음, 웹 판은 꺼짐, Rust 쪽 닫기 막기·트레이 메뉴 연결.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const T = await import(web("ui/tray.js"));
const read = (p) => readFileSync(new URL("../../" + p, import.meta.url), "utf8");
// 슬롭 정리 10: lib.rs 의 볼트 명령·트레이가 vault_cmd.rs·tray.rs 로 갈렸다 — 셋을 이어 읽는다
const rustSrc = () => ["src-tauri/src/lib", "src-tauri/src/tray", "crates/ergo-note-plugin/src/vault_cmd"].map((f) => read(`${f}.rs`)).join("\n"); // 볼트 명령은 노트 플러그인 crate(R0714)

function closeHooks(told = false) {
  const log = [];
  let t = told;
  return { log, hooks: { flush: async () => log.push("flush"), hide: async () => log.push("hide"), told: () => t, setTold: () => { t = true; log.push("setTold"); }, notify: async () => log.push("notify") } };
}

test("닫기: 저장 먼저, 처음엔 안내 한 번 뒤 숨기기, 두 번째부터는 안내 없이 숨기기", async () => {
  const a = closeHooks(false);
  await T.closeToTray(a.hooks);
  assert.deepEqual(a.log, ["flush", "notify", "setTold", "hide"]);
  a.log.length = 0;
  await T.closeToTray(a.hooks);
  assert.deepEqual(a.log, ["flush", "hide"]);
});

test("끝내기: 저장 뒤 끝냄, 저장 못 한 글이 남으면 끝내지 않고 창을 보이고 알림", async () => {
  const log = [];
  let dirty = false;
  const hooks = { flush: async () => log.push("flush"), dirty: () => dirty, show: async () => log.push("show"), warn: () => log.push("warn"), quit: async () => log.push("quit") };
  assert.equal(await T.quitFromTray(hooks), true);
  assert.deepEqual(log, ["flush", "quit"]);
  log.length = 0; dirty = true;
  assert.equal(await T.quitFromTray(hooks), false);
  assert.deepEqual(log, ["flush", "show", "warn"]);
});

test("닫기: 저장·안내를 기다리는 사이 창을 다시 보이라는 요청(cancelled)이 오면 숨기지 않음", async () => {
  for (const at of ["flush", "notify"]) {
    let cancelled = false;
    const a = closeHooks(false);
    a.hooks[at] = async () => { a.log.push(at); cancelled = true; };
    await T.closeToTray({ ...a.hooks, cancelled: () => cancelled });
    assert.ok(!a.log.includes("hide"), at);
  }
});

test("끝내기: 저장 기다리는 사이 cancelled 면 끝내지 않고 false", async () => {
  const log = [];
  let cancelled = false;
  const hooks = { flush: async () => { log.push("flush"); cancelled = true; }, dirty: () => false, show: async () => log.push("show"), warn: () => log.push("warn"), quit: async () => log.push("quit"), cancelled: () => cancelled };
  assert.equal(await T.quitFromTray(hooks), false);
  assert.deepEqual(log, ["flush"]);
});

test("Rust: single-instance 는 첫 plugin 이고 show_main 을 부르며, show_main 은 app-activate 를 웹에 보냄", () => {
  const rs = rustSrc();
  // R0688: 안드로이드에는 이 플러그인이 없어 데스크톱 전용(cfg) 줄로 갈랐다 — 그래도 Builder 다음 첫 plugin
  assert.match(rs, /let builder = tauri::Builder::default\(\);\s*(\/\/[^\n]*\n\s*)*#\[cfg\(desktop\)\]\s*let builder = builder\.plugin\(tauri_plugin_single_instance::init\(second_instance\)\);/);
  assert.match(rs, /fn second_instance[\s\S]*?\n    tray::show_main\(app\);/); // 둘째 실행은 지금처럼 창을 앞으로(R0672 부터 .md 경로도 줄에 세움)
  assert.match(rs, /fn show_main[\s\S]*?emit_to\("main", "app-activate", \(\)\)[\s\S]*?\n\}/);
});

test("ErgoDesigner 탭 종료 신호(R0714 3차): 저장 뒤 남은 글이 없으면 dirty:false, 있으면 dirty:true + 경고, 저장이 터져도 dirty:true — 탭 밖에서는 안 닮", async () => {
  const reports = [];
  const mkw = () => ({ __ergo: { report: (kind, data) => reports.push([kind, data]) } });
  const log = [];
  let dirty = false;
  const app = { flush: async () => log.push("flush"), dirty: () => dirty, warn: () => log.push("warn") };
  const w = mkw();
  assert.equal(T.initShellQuit(w, app), true);
  await w.__ergoQuit();
  assert.deepEqual(reports, [["quit_flush", { dirty: false }]]);
  assert.deepEqual(log, ["flush"]);
  reports.length = 0; log.length = 0; dirty = true;
  await w.__ergoQuit();
  assert.deepEqual(reports, [["quit_flush", { dirty: true }]]);
  assert.deepEqual(log, ["flush", "warn"]);
  reports.length = 0; log.length = 0;
  const w2 = mkw();
  T.initShellQuit(w2, { ...app, flush: async () => { throw new Error("디스크 오류"); } });
  await w2.__ergoQuit();
  assert.deepEqual(reports, [["quit_flush", { dirty: true }]]);
  assert.deepEqual(log, ["warn"]);
  assert.equal(T.initShellQuit({}, app), false); // 단독판·웹 판: 달지 않는다
  assert.equal(T.initShellQuit({ __ergo: {} }, app), false);
});

test("웹 판(Tauri 없음)이면 꺼짐", () => {
  assert.equal(T.initTray(undefined, {}), null);
  assert.equal(T.initTray({}, {}), null);
});

test("Rust: 닫기 요청은 막고 app-close, 트레이 메뉴 셋·tray-icon·protocol-asset 기능만", () => {
  const rs = rustSrc();
  assert.match(rs, /CloseRequested \{ api, \.\. \}[\s\S]*?api\.prevent_close\(\);[\s\S]*?"app-close"/);
  for (const id of ['"open", "열기"', '"sync", "동기화 지금"', '"quit", "끝내기"']) assert.ok(rs.includes(id), id);
  assert.match(rs, /"tray-quit"/);
  const cargo = read("src-tauri/Cargo.toml");
  assert.match(cargo, /\ntauri = \{ version = "=2\.12\.5", features = \["protocol-asset"\] \}/);
  // R0688: 트레이는 데스크톱 전용 의존 절로 — 안드로이드·iOS 에는 안 들어간다
  assert.match(cargo, /\[target\.'cfg\(not\(any\(target_os = "android", target_os = "ios"\)\)\)'\.dependencies\]\ntauri = \{ version = "=2\.12\.5", features = \["protocol-asset", "tray-icon"\] \}/); // tauri CLI 가 설정(asset 프로토콜)에 맞춰 이 절에도 protocol-asset 을 적어 둔다
  assert.match(rustSrc(), /fn vault_media_path[\s\S]*?let real = vault_file\(&app, &root, &path\)\?;[\s\S]*?allow_file\(/); // 볼트 안 파일 하나만 asset 범위에(R0453)
});

test("묶음 트레이(R0654): 본보기 파일은 런처 저장소 것 그대로, 런처 메뉴와 자기 메뉴가 같은 함수를 부르고, 숨김·보임 뒤 웹이 Rust 에 알림", () => {
  const rs = rustSrc();
  assert.match(rs, /mod suite_tray_client;/);
  assert.match(rs, /Event::Open => show_main\(&h\)[\s\S]*?Event::Quit => tray_quit\(&h\)[\s\S]*?Event::Extra\(0\) => tray_sync\(&h\)[\s\S]*?Event::HostChanged\(present\) => tray_set_hidden_by_host/);
  assert.match(rs, /"sync" => tray_sync\(app\),\s*"quit" => tray_quit\(app\),/);
  assert.match(rs, /fn tray_sync[\s\S]*?"tray-sync"/);
  assert.match(rs, /fn tray_quit[\s\S]*?"tray-quit"/);
  assert.match(read("src-tauri/Cargo.toml"), /windows-sys = \{ version = "=0\.61\.2", default-features = false, features = \["Win32_Foundation", "Win32_Graphics_Gdi", "Win32_System_LibraryLoader", "Win32_UI_WindowsAndMessaging"\] \}/);
  const js = read("web/js/ui/tray.js");
  assert.match(js, /hide: async \(\) => \{ await win\.hide\(\); refresh\(\); \}/);
  assert.match(js, /"suite_tray_refresh"/);
});

// ---- 끝내기가 말없이 사라지지 않는 길(R0654 결함 찾기 노트 4) ----
function fakeTauri({ pending = false } = {}) {
  const handlers = {}, invoked = [], calls = [];
  const w = {
    localStorage: { getItem: () => "1", setItem() {} },
    __TAURI__: {
      event: { listen: async (n, f) => { handlers[n] = f; } },
      window: { getCurrentWindow: () => ({ show: async () => calls.push("show"), unminimize: async () => {}, setFocus: async () => {}, hide: async () => calls.push("hide") }) },
      core: { invoke: async (c) => { invoked.push(c); if (c === "tray_quit_ack") return pending; return undefined; } },
    },
  };
  return { w, handlers, invoked, calls };
}
const tick = () => new Promise((r) => setTimeout(r, 0));

test("끝내기: 닫기 흐름(안내 기다리는 중)에 온 끝내기는 버리지 않고 그 흐름이 끝난 뒤 저장 흐름을 거쳐 이어서 처리", async () => {
  const f = fakeTauri();
  const log = [];
  let release;
  const app = { flush: async () => log.push("flush"), dirty: () => false, sync() {}, warn: () => log.push("warn"),
    notify: () => new Promise((r) => { release = r; }) };
  const orig = f.w.localStorage.getItem; f.w.localStorage.getItem = () => null; // 처음 닫기 = 안내가 뜬다
  T.initTray(f.w, app);
  await tick();
  f.handlers["app-close"](); await tick();
  f.handlers["tray-quit"](); await tick(); // 안내 중에 끝내기 — 예전엔 여기서 사라졌다
  assert.ok(!f.invoked.includes("app_quit"));
  release(); await tick(); await tick(); await tick();
  assert.deepEqual(log, ["flush", "flush"]); // 닫기 저장 + 끝내기 저장
  assert.ok(f.invoked.includes("app_quit"));
  assert.ok(f.invoked.filter((c) => c === "tray_quit_ack").length >= 1); // 듣고 있다고 Rust 에 알림
  f.w.localStorage.getItem = orig;
});

test("끝내기: 이미 끝내는 중에 또 와도 한 번만, 저장 못 한 글이 남으면 끝내지 않고 창을 보이고 알림", async () => {
  const f = fakeTauri();
  const log = [];
  let dirty = true;
  T.initTray(f.w, { flush: async () => log.push("flush"), dirty: () => dirty, sync() {}, warn: () => log.push("warn"), notify: async () => {} });
  await tick();
  f.handlers["tray-quit"](); f.handlers["tray-quit"](); await tick(); await tick();
  assert.deepEqual(log, ["flush", "warn"]);
  assert.ok(f.calls.includes("show") && !f.invoked.includes("app_quit"));
});

test("끝내기: 저장이 터져도 말없이 사라지지 않고 창을 보이고 알림(끝내지는 않음)", async () => {
  const f = fakeTauri();
  const log = [];
  T.initTray(f.w, { flush: async () => { throw new Error("디스크"); }, dirty: () => false, sync() {}, warn: () => log.push("warn"), notify: async () => {} });
  await tick();
  f.handlers["tray-quit"](); await tick(); await tick();
  assert.deepEqual(log, ["warn"]);
  assert.ok(f.calls.includes("show") && !f.invoked.includes("app_quit"));
});

test("끝내기: 웹이 듣기 전에 온 끝내기는 귀를 단 뒤 Rust 에 물어 이어받음", async () => {
  const f = fakeTauri({ pending: true });
  const log = [];
  T.initTray(f.w, { flush: async () => log.push("flush"), dirty: () => false, sync() {}, warn() {}, notify: async () => {} });
  await tick(); await tick(); await tick();
  assert.deepEqual(log, ["flush"]);
  assert.ok(f.invoked.includes("app_quit"));
});

test("끝내기: 대기 중에 창을 다시 보이라는 요청이 오면 대기 끝내기는 접음(창이 보임)", async () => {
  const f = fakeTauri();
  let release;
  const quits = [];
  const w = f.w; w.localStorage.getItem = () => null;
  T.initTray(w, { flush: async () => {}, dirty: () => false, sync() {}, warn() {}, notify: () => new Promise((r) => { release = r; }) });
  await tick();
  f.handlers["app-close"](); await tick();
  f.handlers["tray-quit"](); f.handlers["app-activate"](); await tick();
  release(); await tick(); await tick(); await tick();
  assert.ok(!f.invoked.includes("app_quit") && !f.calls.includes("hide"));
});

test("Rust: 끝내기를 보낸 뒤 웹이 정한 시간 안에 답하지 않으면 창을 보임, 켤 때 런처가 있으면 자기 아이콘을 아예 만들지 않음", () => {
  const rs = rustSrc();
  assert.match(rs, /fn tray_quit[\s\S]*?"tray-quit"[\s\S]*?QUIT_REPLY_TIMEOUT[\s\S]*?show_main/);
  assert.match(rs, /fn tray_quit_ack/);
  assert.match(rs, /tray_quit_ack,/);
  assert.match(rs, /setup_suite_tray\(app\)[\s\S]*?TrayAction::Create/); // 런처 유무를 먼저 보고 아이콘을 만든다
  assert.ok(!/setup_tray\(app\)\?;\s*setup_suite_tray/.test(rs)); // 옛 순서(먼저 올리고 내림)
});

await run();
