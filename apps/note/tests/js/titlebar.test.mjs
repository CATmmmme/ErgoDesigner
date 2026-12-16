// 설치형 창 제목 줄(사용자 2026-10-25 "제목표시줄도 투명도 똑같이 해줘"): 웹 판에서는 꺼짐·끌기 자리 판단·단추 밑 머리 줄 찾기·
// tauri.conf(틀 끔)·권한(창 넷만)·창 상태 기억에서 틀 빼기·titlebar.css 값은 theme.css 이름만.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const T = await import(web("ui/titlebar.js"));
const read = (p) => readFileSync(new URL("../../" + p, import.meta.url), "utf8");

// 아주 작은 가짜 요소: 클래스 목록과 부모만
function el(cls, parent = null) {
  const set = new Set(cls.split(/\s+/).filter(Boolean));
  const self = {
    parent,
    matches: (sel) => sel.split(",").map((s) => s.trim()).some((s) => s.startsWith(".") && set.has(s.slice(1))),
    closest: (sel) => { for (let e = self; e; e = e.parent) if (e.matches(sel)) return e; return null; },
  };
  return self;
}

test("웹 판(Tauri 없음)이면 꺼짐", () => {
  assert.equal(T.frameApi(undefined), null);
  assert.equal(T.frameApi({}), null);
  assert.equal(T.frameApi({ __TAURI__: { core: {} } }), null);
  assert.equal(T.initTitlebar({}), false);
  const api = { getCurrentWindow: () => ({}) };
  assert.equal(T.frameApi({ __TAURI__: { window: api } }), api);
});

test("끌기 자리: 탭 줄 빈 곳·칸 머리·아이콘 띠 위는 끌기, 탭·단추·글은 아님", () => {
  for (const c of ["tabbar", "tabs", "grow drag-gap", "pane-head side-tabs", "pane-head right-tabs", "ribbon-top", "start"]) assert.equal(T.isDragSpot(el(c)), true, c);
  for (const c of ["tab", "ib", "label", "cm-content", "tree-item"]) assert.equal(T.isDragSpot(el(c)), false, c);
  assert.equal(T.isDragSpot(null), false);
  assert.equal(T.isDragSpot({}), false);
});

test("단추 밑 머리 줄: 창 단추는 건너뛰고 탭 줄·칸 머리(자식을 눌러도 부모)를 찾는다", () => {
  const bar = el("wincontrols");
  const btn = el("wc-btn wc-close", bar);
  const tabbar = el("tabbar");
  const chev = el("ib", tabbar);
  assert.equal(T.cornerHead([btn, bar, chev, tabbar]), tabbar);
  const right = el("pane-head right-tabs");
  assert.equal(T.cornerHead([bar, right]), right);
  assert.equal(T.cornerHead([bar, el("view-host")]), null);
  assert.equal(T.cornerHead([]), null);
});

test("tauri.conf: 주 창 틀 끔·크기 조절 켬, CSP 그대로", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  const w = conf.app.windows.find((x) => x.label === "main");
  assert.equal(w.decorations, false);
  assert.equal(w.resizable, true);
  assert.match(conf.app.security.csp, /^default-src 'self'; script-src 'self' 'wasm-unsafe-eval';/); // R0625: Rust 핵심(WASM) 컴파일만 허용
  assert.doesNotMatch(conf.app.security.csp.replace("'wasm-unsafe-eval'", ""), /unsafe|https?:\/\/(?!ipc\.localhost|asset\.localhost[ ;]|ergohtml\.localhost;)/);
});

test("권한: 창 끌기·최소화·최대화·닫기 넷 + 트레이용 숨기기·보이기·되살리기·앞으로 넷만, 다른 창 쓰기 권한은 없음", () => {
  const cap = JSON.parse(read("src-tauri/capabilities/default.json"));
  const win = cap.permissions.filter((p) => typeof p === "string" && p.startsWith("core:window:"));
  assert.deepEqual(win.sort(), ["core:window:allow-close", "core:window:allow-hide", "core:window:allow-minimize", "core:window:allow-set-focus", "core:window:allow-show", "core:window:allow-start-dragging", "core:window:allow-toggle-maximize", "core:window:allow-unminimize"]);
  assert.equal(cap.permissions.some((p) => /http:|shell:|:allow-set-|:default$/.test(typeof p === "string" ? p : "") && p !== "core:default" && p !== "note:default" && p !== "core:window:allow-set-focus"), false);
});

test("창 상태 기억은 틀(DECORATIONS)을 빼고 — 옛 저장값으로 기본 틀이 되살아나지 않게", () => {
  const rs = read("src-tauri/src/lib.rs");
  assert.match(rs, /with_state_flags\(\s*tauri_plugin_window_state::StateFlags::all\(\)\s*&\s*!tauri_plugin_window_state::StateFlags::DECORATIONS\s*\)/);
});

test("titlebar.css: 색·크기는 theme.css 이름만, 단추는 바탕 없음, index.html 에 연결", () => {
  const css = read("web/css/titlebar.css").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.doesNotMatch(css, /#[0-9a-f]{3,8}\b|rgba?\(/i);
  assert.doesNotMatch(css.replace(/z-index:\s*\d+/g, "").replace(/stroke-width/g, ""), /\b\d+px\b/);
  assert.match(css, /\.wc-btn \{[^}]*background: transparent/);
  const theme = read("web/css/theme.css");
  for (const v of ["--wc-btn-w", "--wc-close-bg", "--wc-close-fg"]) assert.match(theme, new RegExp(v + ":"), v);
  assert.match(read("web/index.html"), /href="css\/titlebar\.css"/);
  assert.match(read("web/js/app.js"), /import "\.\/ui\/titlebar\.js";/);
});

await run();
