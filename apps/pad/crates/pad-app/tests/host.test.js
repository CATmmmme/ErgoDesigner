// 호스트 어댑터(web/host.js, R0714): 패드 명령은 plugin:pad| 접두로 가고, 단독판 명령·다른 플러그인 길은 그대로, 탭 안 여부(padHost)가 맞는지.
// 실행: node --test crates/pad-app/tests/host.test.js
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const host = require("../web/host.js");
const web = path.join(__dirname, "../web");

function fakeWindow(extra = {}) {
  const calls = [];
  // 실제 Tauri 전역(bundle.global.js)처럼 얼린 모듈 객체 — 속성을 덮어쓰면 조용히 무시된다(이 시험이 처음 놓친 길)
  const core = Object.freeze({ __proto__: null, invoke: async (...args) => { calls.push(args); return "ok"; } });
  return { w: { __TAURI__: { core }, ...extra }, calls, core };
}

test("golden: 패드 명령 이름에 plugin:pad| 가 붙고 인자·옵션은 그대로 간다", async () => {
  const { w, calls } = fakeWindow();
  host.install(w);
  assert.equal(await w.__TAURI__.core.invoke("doc_open", { path: "a.odpad" }, { headers: { "x-doc-id": "d1" } }), "ok");
  assert.deepEqual(calls, [["plugin:pad|doc_open", { path: "a.odpad" }, { headers: { "x-doc-id": "d1" } }]]);
});

test("edge: 단독판 명령(tray_sync·reveal_main)과 이미 플러그인 길인 이름은 접두 없이 그대로", async () => {
  const { w, calls } = fakeWindow();
  host.install(w);
  for (const cmd of ["tray_sync", "reveal_main", "plugin:dialog|open", "plugin:pad|doc_new"]) await w.__TAURI__.core.invoke(cmd);
  assert.deepEqual(calls.map((c) => c[0]), ["tray_sync", "reveal_main", "plugin:dialog|open", "plugin:pad|doc_new"]);
});

test("edge: 두 번 달아도 접두가 한 번만 붙는다", async () => {
  const { w, calls } = fakeWindow();
  host.install(w);
  host.install(w);
  await w.__TAURI__.core.invoke("doc_save", { id: "d1" });
  assert.deepEqual(calls.map((c) => c[0]), ["plugin:pad|doc_save"]);
});

test("golden: padHost — 단독판은 hostAvailable, 탭 안(__ergo 있음)은 embedded, 웹 판은 둘 다 false", () => {
  assert.deepEqual(host.install(fakeWindow().w), { embedded: false, hostAvailable: true });
  assert.deepEqual(host.install(fakeWindow({ __ergo: { id: "tab-pad" } }).w), { embedded: true, hostAvailable: false });
  assert.deepEqual(host.install({}), { embedded: false, hostAvailable: false });
});

// 화면이 부르는 모든 명령은 pad 플러그인 권한(permissions/default.toml)에 있거나 단독판 명령이어야 한다 — 새 명령을 화면에 쓰고 권한을 빠뜨리면 탭에서만 거절된다.
test("contract: 화면 코드가 invoke(\"이름\") 으로 부르는 명령은 모두 pad 권한 목록 또는 단독판 명령에 있다", () => {
  const allow = fs.readFileSync(path.join(__dirname, "../../pad-plugin/permissions/default.toml"), "utf8");
  const granted = new Set([...allow.matchAll(/"allow-([a-z-]+)"/g)].map((m) => m[1].replaceAll("-", "_")));
  const files = [];
  (function walk(d) {
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      if (e.name === "vendor") continue;
      const p = path.join(d, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith(".js")) files.push(p);
    }
  })(web);
  const used = new Set();
  for (const f of files) for (const m of fs.readFileSync(f, "utf8").matchAll(/\binvoke\(\s*"([a-z_]+)"/g)) used.add(m[1]);
  assert.ok(used.size > 40, `화면이 부르는 명령을 ${used.size}개만 찾았다 — 찾는 식이 깨졌다`);
  // ErgoDesigner 껍데기 자체 명령(R0726 연동 1단계) — `window.__ergo.invoke` 로 부르고 플러그인 길(plugin:pad|)을 안 탄다. 권한은 껍데기 capabilities/tab-pad.json 이 준다.
  const SHELL_COMMANDS = ["ergo_link_of", "ergo_open", "ergo_task_new", "ergo_pad_recent", "ergo_sense_doc"]; // ergo_sense_doc: 문서 찾기 띠의 뜻 줄(R0747) · ergo_task_new: 2단계 [허브 할 일 만들기](R0726) · ergo_pad_recent: 빈 화면 카드의 최근 계산서(R0746 가6)
  const missing = [...used].filter((c) => !granted.has(c) && !host.HOST_COMMANDS.includes(c) && !SHELL_COMMANDS.includes(c));
  assert.deepEqual(missing, []);
  const hostOnly = [...granted].filter((c) => host.HOST_COMMANDS.includes(c));
  assert.deepEqual(hostOnly, [], "단독판 명령이 플러그인 권한에 섞였다");
  assert.deepEqual([...granted].filter((c) => SHELL_COMMANDS.includes(c)), [], "껍데기 명령이 플러그인 권한에 섞였다");
});

test("contract: 화면 첫 줄에 host.js — index.html 과 print.html 모두 다른 스크립트보다 먼저 불러온다", () => {
  for (const f of ["index.html", "print.html"]) {
    const html = fs.readFileSync(path.join(web, f), "utf8");
    const first = [...html.matchAll(/<script[^>]*src="([^"]+)"/g)][0][1];
    assert.equal(first, "host.js", f);
  }
});

test("contract: 탭 안에서는 창 제목 바꾸기·트레이로 숨기기·끝내기 귀를 만들지 않는다(app.js 의 hosted 가드)", () => {
  const src = fs.readFileSync(path.join(web, "app.js"), "utf8");
  assert.match(src, /const hosted = window\.padHost\?\.embedded === true;/);
  assert.match(src, /if \(!hosted\) invoke\("tray_sync"\)/);
  assert.match(src, /if \(!hosted\) appWindow\.setTitle\(/);
  assert.match(src, /if \(!hosted\) listen\("app-activate"/);
  assert.match(src, /if \(!hosted\) listen\("tray-quit"/);
  assert.match(src, /if \(!hosted\) appWindow\s*\.onCloseRequested\(/);
});
