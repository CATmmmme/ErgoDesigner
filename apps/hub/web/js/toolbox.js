// 도구 모음 — 떠 있는 창. 도구를 누르면 고른 칸(분할이 꺼져 있으면 탭)에 새로 연다(같은 도구를 여럿 열 수 있다 — 도구 옆에 '열림 n').
// 핀(창 고정): 켜면 도구를 눌러도 창이 남고, 풀면 닫는다(파이썬 판 1.5.0). 맨 위 고정: ErgoHub 창을 다른 창 위에 둔다(1.6.1).
// 새 창으로 띄우기(1.6.0): 제목 줄 [새 창] 단추(web/js/float/toolbox.js 가 그 창). 떠 있는 창이므로 바탕은 불투명(theme.css).
import { h, icon, ICON, isImeKeyEvent } from "./dom.js";
import { act, appWindow, invoke } from "./api.js";
import { toolRows } from "./tool_icons.js";
import { S } from "./state.js";
import { say, floatFail } from "./status.js";
import { embedded } from "./host.js";
import { leave } from "./motion.js";

let el = null, pinBtn, topBtn, winBtn, list, sub, onTop = false;
const SIDE_TEXT = { left: "왼쪽 칸에 열기", right: "오른쪽 칸에 열기" };

export const toolboxOpen = () => !!el;

/** 열 칸 — 분할이 꺼져 있으면 오른쪽은 왼쪽(원본 toolbox_request) */
function effectiveSide() {
  return S.toolbox.side === "right" && !S.view.ws.split.on ? "left" : S.toolbox.side;
}

function fill() {
  const ws = S.view.ws, side = effectiveSide();
  sub.textContent = ws.split.on ? SIDE_TEXT[side] : "탭으로 열기";
  pinBtn.classList.toggle("on", S.toolboxPinned);
  pinBtn.title = S.toolboxPinned ? "창 고정됨 — 도구를 눌러도 남습니다. 누르면 풀고 닫기" : "창 고정 — 도구를 눌러도 이 창이 남습니다";
  topBtn.classList.toggle("on", onTop);
  topBtn.title = onTop ? "맨 위에 고정됨 — 누르면 풀기" : "맨 위에 고정 — ErgoHub 창을 다른 창보다 늘 위에 둡니다";
  list.replaceChildren(...toolRows(S.info.tools, ws, choose));
}

export async function choose(tool) {
  const side = effectiveSide();
  if (!S.toolboxPinned) closeToolbox();
  await act("ws_open", { tool, side });
}

async function setPinned(on) {
  S.toolboxPinned = on;
  invoke("ui_set", { key: "toolbox_pinned", value: on }).catch((e) => say("창 고정을 저장하지 못했습니다 — " + e, "error"));
  if (!on) closeToolbox(); else fill();
}

async function setOnTop(on) {
  try { await appWindow().setAlwaysOnTop(on); onTop = on; fill(); } catch (e) { say("맨 위 고정을 바꾸지 못했습니다 — " + e, "error"); }
}

const outside = (e) => { if (el && !S.toolboxPinned && !el.contains(e.target) && !e.target.closest("[data-opener]")) closeToolbox(); };
const onKey = (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Escape" && el && !document.querySelector(".scrim, .menu")) { e.preventDefault(); closeToolbox(); } };

export function closeToolbox() {
  if (!el) return;
  leave(el, ["toolbox", "toolbox-out"]);
  el = null;
  S.toolbox.open = false;
  document.removeEventListener("pointerdown", outside, true);
  document.removeEventListener("keydown", onKey, true);
}

/** `anchor` 단추 아래에 띄운다. 이미 떠 있으면 새 칸·자리로 옮긴다 */
export function openToolbox(anchor, side) {
  if (!el) {
    pinBtn = h("button", { type: "button", class: "btn ghost sm sq", "aria-label": "창 고정", onclick: () => setPinned(!S.toolboxPinned) }, icon(ICON.pin));
    topBtn = h("button", { type: "button", class: "btn ghost sm sq", "aria-label": "맨 위에 고정", onclick: () => setOnTop(!onTop) }, icon(ICON.top));
    winBtn = h("button", { type: "button", class: "btn ghost sm sq", "aria-label": "새 창", title: "새 창 — 도구 모음을 따로 떠 있는 창으로. 도구를 누르면 본 창의 칸에 열립니다", onclick: () => { const side = effectiveSide(); closeToolbox(); invoke("float_toolbox_open", { side }).catch((e) => floatFail("도구 모음 새 창을 열지 못했습니다", e)); } }, icon(ICON.newwin));
    sub = h("div", { class: "sub" });
    list = h("div", { class: "tools" });
    el = h("div", { class: "toolbox", role: "dialog", "aria-label": "도구 모음", "data-motion": "menu" }, h("header", {}, h("span", { text: "도구 모음" }), h("span", { class: "grow" }), pinBtn, ...(embedded ? [] : [topBtn]), ...(S.info.mobile ? [] : [winBtn])), sub, list);   // 맨 위 고정은 창 틀 몫 — 탭 안에는 없다. 새 창은 단독판·탭 안 모두(껍데기가 연다, R0748), 폰에는 떠 있는 창이 없다
    document.body.append(el);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", onKey, true);
  }
  S.toolbox = { open: true, side };
  fill();
  const r = el.getBoundingClientRect(), a = anchor.getBoundingClientRect();
  el.style.left = Math.max(8, Math.min(a.left, innerWidth - r.width - 8)) + "px";
  el.style.top = Math.max(8, Math.min(a.bottom + 6, innerHeight - r.height - 8)) + "px";
}

/** 머리 줄 [도구 모음] 단추 — 떠 있으면 닫고, 아니면 지금 칸 기준으로 연다 */
export function toggleToolbox(anchor) {
  if (el) closeToolbox(); else openToolbox(anchor, S.view.ws.focus);
}

/** 작업 공간이 바뀌었을 때 — 열림 수·열 칸을 다시 그린다 */
export function refreshToolbox() { if (el) fill(); }
