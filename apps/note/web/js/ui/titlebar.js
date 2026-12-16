// 설치형(Tauri) 창 제목 줄(사용자 2026-10-25 "제목표시줄도 투명도 똑같이 해줘").
// 창 기본 틀(decorations)은 tauri.conf.json 에서 껐다. 따로 한 줄을 더 얹지 않고 맨 위 탭 줄·칸 머리를 제목 줄로 쓴다(옵시디언처럼 한 줄):
//  - 빈 곳 끌기 = 창 옮기기, 두 번 누르기 = 최대화·복원 → Tauri 내장 끌기 스크립트(data-tauri-drag-region)에 맡긴다.
//    누르는 그 순간 그 요소에만 표시를 붙인다(직접 누른 곳만 — 단추·탭·입력칸은 끌기 안 됨).
//  - 오른쪽 위에 창 단추 셋(최소화·최대화/복원·닫기)을 바탕 없이 띄운다 → 밑의 칸 색·투명도(배경 켬이면 같은 반투명)가 그대로 보인다.
//  - 단추 밑에 깔린 머리 줄(탭 줄·오른쪽 칸 머리)은 .wc-under 로 오른쪽을 비워 겹치지 않게 한다.
// 웹(브라우저) 판에서는 아무것도 하지 않는다(window.__TAURI__.window 가 있을 때만). 모양은 css/titlebar.css.

import { isAndroidApp } from "./mobile.js";
import { embedded } from "../host.js";

export const DRAG_ATTR = "data-tauri-drag-region";
/** 끌어서 창을 옮기는 빈 곳 — 이 요소를 직접 눌렀을 때만(자식 단추·탭은 아님) */
export const DRAG_SEL = ".tabbar, .tabs, .drag-gap, .pane-head, .ribbon-top, .start, .wincontrols";
/** 창 단추 밑에 깔릴 수 있는 머리 줄 */
export const HEAD_SEL = ".tabbar, .pane-head";

/** Tauri 창 API(웹 판이면 null) */
export function frameApi(w) {
  const t = w && w.__TAURI__;
  if (t && embedded(w)) return null; // ErgoDesigner 탭 안(R0714): 창 틀·제목 줄은 껍데기가 맡는다 — 창 단추를 그리지 않는다
  if (t && isAndroidApp(w)) return null; // 안드로이드(R0688): 창 틀이 없고 시스템이 창을 맡는다 — 최소화·최대화·닫기 단추를 그리지 않는다
  return t && t.window && typeof t.window.getCurrentWindow === "function" ? t.window : null;
}

/** 이 요소를 직접 누르면 창 끌기인가 */
export function isDragSpot(el) {
  return !!(el && typeof el.matches === "function" && el.matches(DRAG_SEL));
}

/** 그 점에 겹친 요소들(위에서부터) 가운데 창 단추 밑에 깔린 머리 줄 */
export function cornerHead(stack) {
  for (const el of stack || []) {
    if (!el || typeof el.closest !== "function") continue;
    if (el.closest(".wincontrols")) continue;
    const head = el.closest(HEAD_SEL);
    if (head) return head;
  }
  return null;
}

const SVG_NS = "http://www.w3.org/2000/svg";
/** Windows 기본 단추 모양(10×10 선) */
const GLYPH = {
  min: [["path", { d: "M0 5.5h10" }]],
  max: [["rect", { x: "0.5", y: "0.5", width: "9", height: "9" }]],
  restore: [["rect", { x: "0.5", y: "2.5", width: "7", height: "7" }], ["path", { d: "M2.5 2.5V0.5h7v7h-2" }]],
  close: [["path", { d: "M0.5 0.5l9 9M9.5 0.5l-9 9" }]],
};
function glyph(doc, name) {
  const svg = doc.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 10 10");
  svg.setAttribute("class", "wc-glyph wc-" + name + "-glyph");
  svg.setAttribute("aria-hidden", "true");
  for (const [tag, attrs] of GLYPH[name]) {
    const el = doc.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    svg.append(el);
  }
  return svg;
}
function btn(doc, cls, label, glyphs, fn) {
  const b = doc.createElement("button");
  b.type = "button";
  b.className = "wc-btn " + cls;
  b.title = label;
  b.setAttribute("aria-label", label);
  b.tabIndex = -1; // 키보드 이동 순서에는 넣지 않는다(창 단축키 Alt+F4·Win+↑ 는 그대로)
  b.append(...glyphs);
  b.addEventListener("click", fn);
  return b;
}

let started = false;
/** Tauri 일 때만 창 단추·끌기 자리를 켠다. 켰으면 true */
export function initTitlebar(w = typeof window !== "undefined" ? window : undefined) {
  const api = frameApi(w);
  if (!api || started) return false;
  started = true;
  const doc = w.document;
  const root = doc.documentElement;
  const win = api.getCurrentWindow();
  root.dataset.frame = "tauri";

  // 끌기: 누르는 순간 그 요소에 표시 → Tauri 내장 스크립트(document mousedown)가 끌기·두 번 누르기 최대화를 한다
  w.addEventListener("mousedown", (e) => {
    const t = e.target;
    if (e.button === 0 && isDragSpot(t) && !t.hasAttribute(DRAG_ATTR)) t.setAttribute(DRAG_ATTR, "");
  }, true);

  const maxBtn = btn(doc, "wc-max", "최대화", [glyph(doc, "max"), glyph(doc, "restore")], () => { win.toggleMaximize().catch(() => {}); });
  const bar = doc.createElement("div");
  bar.className = "wincontrols";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", "창 단추");
  bar.append(
    btn(doc, "wc-min", "최소화", [glyph(doc, "min")], () => { win.minimize().catch(() => {}); }),
    maxBtn,
    btn(doc, "wc-close", "닫기", [glyph(doc, "close")], () => { win.close().catch(() => {}); }));
  doc.body.append(bar);

  // 최대화 상태 → 단추 모양·이름
  const syncMax = async () => {
    let m = false;
    try { m = await win.isMaximized(); } catch { /* 모르면 보통 창으로 */ }
    root.toggleAttribute("data-maximized", m);
    maxBtn.title = m ? "이전 크기로" : "최대화";
    maxBtn.setAttribute("aria-label", maxBtn.title);
  };
  syncMax();
  try { Promise.resolve(win.onResized(() => syncMax())).catch(() => {}); } catch { /* 이벤트를 못 받아도 단추는 동작 */ }

  // 단추 밑 머리 줄 비우기 — 칸 접기·나누기·좁은 화면 겹침이 바뀔 때마다 다시 찾는다(한 그림에 한 번)
  let under = null, queued = false;
  const mark = () => {
    queued = false;
    const r = bar.getBoundingClientRect();
    const head = cornerHead(doc.elementsFromPoint(r.left + r.width / 2, r.top + r.height / 2));
    if (head === under) return;
    if (under) under.classList.remove("wc-under");
    under = head;
    if (head) head.classList.add("wc-under");
  };
  const queue = () => { if (!queued) { queued = true; w.requestAnimationFrame(mark); } };
  new w.MutationObserver(queue).observe(doc.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] });
  w.addEventListener("resize", queue);
  queue();
  return true;
}

initTitlebar();
