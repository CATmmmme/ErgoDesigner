// 노트식 제목 줄: 웹 무동작·빈 곳만 끌기·창 단추·close-requested 저장 확인 경로.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");
const web = path.join(__dirname, "../web");
const read = (p) => fs.readFileSync(path.join(web, p), "utf8");
function boot(installed = false) {
  const events = {}, calls = [];
  class El {
    constructor() { this.children = []; this.attrs = {}; this.dataset = {}; this.events = {}; }
    append(...xs) { this.children.push(...xs); }
    setAttribute(k, v) { this.attrs[k] = v; }
    toggleAttribute(k, v) { if (v) this.attrs[k] = ""; else delete this.attrs[k]; }
    addEventListener(k, fn) { this.events[k] = fn; }
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  const root = new El(), body = new El();
  let max = false, resized;
  const win = {
    minimize: async () => calls.push("minimize"),
    toggleMaximize: async () => { max = !max; await resized(); calls.push("toggleMaximize"); },
    close: async () => calls.push("close"),
    isMaximized: async () => max,
    onResized: async fn => { resized = fn; },
  };
  const window = { document: { documentElement: root, body, createElement: () => new El(), createElementNS: () => new El() }, addEventListener(k, fn, capture) { events[k] = { fn, capture }; } };
  if (installed) window.__TAURI__ = { window: { getCurrentWindow: () => win } };
  vm.runInNewContext(read("titlebar.js"), { window });
  return { api: window.padTitlebar, window, events, calls, body, root, El };
}
test("웹 판은 DOM·이벤트를 만들지 않는다", () => {
  const app = boot();
  assert.equal(app.api.frameApi(undefined), null);
  assert.equal(app.api.frameApi({ __TAURI__: { core: {} } }), null);
  assert.equal(app.api.initTitlebar({}), false);
  assert.equal(app.body.children.length, 0);
  assert.deepEqual(app.events, {});
});
test("ErgoDesigner 탭 안(host.js 의 padHost.embedded)에는 창 단추·끌기를 만들지 않는다 — 창 틀은 껍데기 몫(R0714)", () => {
  const app = boot();
  const tab = { __TAURI__: { window: { getCurrentWindow: () => ({}) } }, padHost: { embedded: true }, document: app.window.document, addEventListener() { throw new Error("이벤트를 달면 안 된다"); } };
  assert.equal(app.api.frameApi(tab), null);
  assert.equal(app.api.initTitlebar(tab), false);
  assert.equal(app.body.children.length, 0);
  assert.notEqual(app.api.frameApi({ __TAURI__: tab.__TAURI__, padHost: { embedded: false } }), null, "단독판은 그대로");
});
test("빈 topbar·tabrow·tabs·띠 빈 곳만 직접 눌렀을 때 끌기", () => {
  const { api } = boot();
  const el = cls => ({ matches: sel => sel.split(",").some(s => s.trim() === "." + cls) });
  for (const cls of ["topbar", "tabrow", "tabs", "ribbon", "ribbon-top", "ribbon-scroll", "ribbon-sep"]) assert.equal(api.isDragSpot(el(cls)), true, cls);
  for (const cls of ["tab", "tb", "btn", "x", "tt", "i", "gchip", "input", "ribbon-btn"]) assert.equal(api.isDragSpot(el(cls)), false, cls);
  assert.match(read("index.html"), /<button id="ribbon-more" class="ribbon-btn"/);
  assert.equal(api.isDragSpot(el("ribbon-btn")), false, "더 보기 단추도 창 끌기 자리가 아니다");
  assert.equal(api.isDragSpot(null), false);
  assert.equal(api.isDragSpot({}), false);
  const app = boot(true), target = new app.El();
  target.matches = () => true;
  assert.equal(app.events.mousedown.capture, true);
  app.events.mousedown.fn({ button: 2, target });
  assert.equal(target.attrs[api.DRAG_ATTR], undefined);
  app.events.mousedown.fn({ button: 0, target });
  assert.equal(target.attrs[api.DRAG_ATTR], "");
});
test("창 단추는 최소화·최대화·close 호출, 최대화 이름·아이콘 상태 갱신", async () => {
  const app = boot(true);
  await new Promise(r => setImmediate(r));
  const [min, max, close] = app.body.children[0].children;
  assert.deepEqual([min, max, close].map(b => b.tabIndex), [-1, -1, -1]);
  assert.equal(max.attrs["aria-label"], "최대화");
  await min.events.click(); await max.events.click();
  assert.equal(max.attrs["aria-label"], "이전 크기로");
  assert.equal(app.root.attrs["data-maximized"], "");
  await max.events.click(); await close.events.click();
  assert.equal(max.attrs["aria-label"], "최대화");
  assert.deepEqual(app.calls, ["minimize", "toggleMaximize", "toggleMaximize", "close"]);
  assert.equal(app.api.initTitlebar(app.window), false);
});
test("기본 틀 끔·기존 권한에 창 권한 넷만 추가·print 숨김·테마 배경 상속", () => {
  const conf = JSON.parse(read("../../pad-desktop/tauri.conf.json"));
  const main = conf.app.windows.find(w => w.label === "main");
  assert.equal(main.decorations, false);
  assert.equal(main.resizable, true);
  assert.deepEqual(JSON.parse(read("../../pad-desktop/capabilities/default.json")).permissions.slice().sort(), ["core:default", "pad:default", ...["set-title", "destroy", "start-dragging", "minimize", "toggle-maximize", "close", "hide", "show"].map(p => "core:window:allow-" + p)].sort());
  const css = read("titlebar.css");
  assert.match(css, /background: transparent/);
  assert.match(css, /padding-right: calc\(var\(--section-tap\) \* 3/);
  assert.match(css, /@media print.*display: none !important/);
  assert.match(css, /Windows 기본 닫기 색/);
  assert.doesNotMatch(read("titlebar.js"), /setTheme\(/);
  assert.match(read("index.html"), /src="titlebar.js"/);
  assert.match(read("index.html"), /href="titlebar.css"/);
});
test("닫기 단추는 close-requested 에서 창을 숨기기만 한다(끝내기는 트레이 tray-quit)", async () => {
  const src = read("app.js").replaceAll("\r\n", "\n");
  const start = src.indexOf("appWindow\n  .onCloseRequested(");
  const end = src.indexOf(".catch((e) => say(String(e), true));", start);
  assert.ok(start > 0 && end > start);
  let handler, destroyed = 0, prevented = 0, synced = 0;
  const order = [];
  vm.runInNewContext(src.slice(start, end) + ".catch(() => {});", {
    appWindow: { onCloseRequested(fn) { handler = fn; return Promise.resolve(); }, destroy: async () => { destroyed++; order.push("destroy"); }, hide: async () => order.push("hide"), show: async () => order.push("show") },
    trayGen: 0, say() {}, traySync() { synced++; },
  });
  await handler({ preventDefault() { prevented++; } });
  assert.equal(prevented, 1);
  assert.equal(destroyed, 0);
  assert.deepEqual(order, ["hide"]);
  assert.equal(synced, 1, "숨긴 뒤 묶음 트레이 표시를 맞춘다");
});
test("Rust 트레이: 단일 인스턴스와 두 번째 실행은 show_main(show·unminimize·focus·app-activate), 트레이 메뉴는 열기·끝내기(tray-quit), tray-icon 기능", () => {
  const rs = read("../../pad-desktop/src/main.rs");
  assert.match(rs, /fn bring_main_front[\s\S]*?\.show\(\)[\s\S]*?\.unminimize\(\)[\s\S]*?\.set_focus\(\)[\s\S]*?\n\}/);
  assert.match(rs, /fn show_main[\s\S]*?bring_main_front\(app\);[\s\S]*?emit_to\("main", "app-activate", \(\)\)[\s\S]*?\n\}/);
  assert.match(rs, /fn second_instance[\s\S]*?show_main\(app\);/);
  assert.match(rs, /TrayIconBuilder::with_id\("main"\)\s*\.tooltip\("ErgoPad"\)/);
  for (const id of ['"open", "열기"', '"quit", "끝내기"']) assert.ok(rs.includes(id), id);
  assert.match(rs, /"quit" => quit_main\(app\),/);
  assert.match(rs, /fn quit_main\(app: &AppHandle\) \{\s*let _ = app\.emit_to\("main", "tray-quit", \(\)\);\s*\}/);
  assert.match(rs, /fn setup_tray\(app: &AppHandle\) -> tauri::Result<\(\)>/);
  assert.match(read("../../pad-desktop/Cargo.toml"), /tauri = \{ version = "=2\.12\.5", features = \["tray-icon"\] \}/);
});

test("묶음 트레이(R0654): 본보기 파일은 런처 저장소와 같은 쓰임 — id pad·열기=show_main·끝내기=quit_main(자기 메뉴와 같은 함수)·런처가 있으면 자기 아이콘을 내림, 웹은 숨김·보임 뒤 tray_sync", () => {
  const rs = read("../../pad-desktop/src/main.rs");
  assert.match(rs, /mod suite_tray_client;/);
  assert.match(rs, /id: "pad"\.into\(\), name: "ErgoPad"\.into\(\)/);
  assert.match(rs, /Event::Open => show_main\(&handle\)/);
  assert.match(rs, /Event::Quit => quit_main\(&handle\)/);
  assert.match(rs, /Event::HostChanged\(present\) => set_own_tray_visible\(&handle, !present\)/);
  assert.match(rs, /let launcher_present = setup_suite_tray\(app\.handle\(\)\);/);
  assert.match(rs, /t\.set_visible\(visible\)/);
  assert.match(rs, /generate_handler!\[tray_sync, reveal_main\]/);
  assert.match(read("../../pad-desktop/Cargo.toml"), /windows-sys = \{ version = "=0\.61\.2", features = \["Win32_Foundation", "Win32_Graphics_Gdi", "Win32_System_LibraryLoader", "Win32_UI_WindowsAndMessaging"\] \}/);
  assert.match(read("../web/app.js"), /await appWindow\.hide\(\);[\s\S]*?traySync\(\);/);
});

test("묶음 트레이(R0654 결함 5): 켤 때 런처가 이미 있으면 자기 트레이 아이콘을 만들지 않는다(올렸다 내리지 않아 깜박임 없음), 런처가 없으면 만들고, 나중에 런처가 사라지면 그때 만든다", () => {
  const rs = read("../../pad-desktop/src/main.rs");
  // setup 은 런처를 먼저 보고, 런처가 없을 때만 자기 아이콘을 만든다(순서·조건 모두 못 박는다)
  const body = rs.slice(rs.indexOf(".setup("));
  const iSuite = body.indexOf("setup_suite_tray(app.handle())");
  const iOwn = body.indexOf("setup_tray(app.handle())?");
  assert.ok(iSuite > 0 && iOwn > iSuite, "묶음 트레이를 먼저 시작해 런처 유무를 안다");
  assert.match(body, /if !launcher_present \{\s*setup_tray\(app\.handle\(\)\)\?;\s*\}/);
  // 아이콘이 아직 없을 때 '다시 올리기'는 새로 만든다(만든 뒤 set_visible 로 숨기는 길은 없다)
  assert.match(rs, /fn set_own_tray_visible[\s\S]*?tray_by_id\("main"\)[\s\S]*?else if visible[\s\S]*?setup_tray\(app\)/);
});

test("묶음 트레이(R0654 결함 7): 웹이 끝내기 질문·오류를 보이려 할 때 Rust reveal_main(보이기·최소화 풀기·앞으로, app-activate 는 보내지 않음)을 부른다", () => {
  const rs = read("../../pad-desktop/src/main.rs");
  assert.match(rs, /#\[tauri::command\]\s*fn reveal_main\(app: AppHandle\) \{\s*bring_main_front\(&app\);\s*sync_suite_tray\(&app\);\s*\}/);
  assert.match(read("../web/app.js"), /function revealForQuit\(\) \{[\s\S]*?invoke\("reveal_main"\)/);
});
