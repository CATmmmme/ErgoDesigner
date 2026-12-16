// 떠 있는 창(web/float/*.html)의 공통 — 시작(float_info)·머리 줄·이벤트·보이기. 본 창(app.js)의 같은 일을 가볍게 한다.
// 이 창들은 본 창과 같은 프로세스의 다른 웹 화면이다(원본은 다른 프로세스) — 상태는 Rust 가 갖고 화면은 보기만 한다.
import { h, $, icon, ICON, frames } from "../dom.js";
import { invoke, appWindow, listen } from "../api.js";
import { S } from "../state.js";
import { blockNativeContextMenu } from "../menu.js";
import { buildStatus, say } from "../status.js";
import { initAccent } from "../accent.js";
import { DRAG, installWindowDrag } from "../windrag.js";

export { listen, say };

/** 창 시작 — `float_info` 를 읽어 화면 공통 값을 세운다. S.info·S.view 는 도구가 ctx 로 읽는 것과 같은 모양 */
export async function bootFloat() {
  const i = await invoke("float_info");
  S.info = { tools: i.tools, mem: i.mem, font_scale: i.font_scale, title: i.app };
  S.view = i.view;
  const root = document.documentElement;
  root.dataset.frame = "tauri";
  root.style.setProperty("--k", String(i.font_scale));
  await initAccent();   // 앱 대표색(R0660) — 본 창과 같은 색
  blockNativeContextMenu();
  installWindowDrag();   // 머리 줄·손잡이 끌기(R0664) — 본 창과 같은 모듈
  document.title = i.app;
  return i;
}

/** 첫 그림 뒤 창을 보인다(번쩍임 없이 — 본 창의 app_show 와 같은 생각) */
export async function showWindow() {
  await frames(2);
  await invoke("float_ready");
}

/** 머리 줄 단추 하나 */
export const headBtn = (cls, label, title, onclick, ...kids) =>
  h("button", { type: "button", class: "btn ghost sm sq " + cls, "aria-label": label, title, onclick }, ...kids);

/** 맨 위 고정 단추 — `on` 은 처음 값, `onToggle(새 값)` 을 부른다. 단추 요소와 바꾸는 함수를 돌려준다 */
export function ontopButton(on, onToggle, tipOn = "맨 위에 고정됨 — 누르면 풀기", tipOff = "맨 위에 고정 — 다른 창 위에 늘 둡니다") {
  let cur = !!on;
  const b = headBtn("", "맨 위에 고정", "", async () => { const next = !cur; try { await onToggle(next); set(next); } catch (e) { say("맨 위 고정을 바꾸지 못했습니다 — " + e, "error"); } }, icon(ICON.top));
  const set = (v) => { cur = !!v; b.classList.toggle("on", cur); b.title = cur ? tipOn : tipOff; };
  set(cur);
  return { el: b, set, get on() { return cur; } };
}

/** 창 단추(최소화·닫기) — 닫기는 `onClose` 가 있으면 그것(저장 처리), 없으면 창 닫기 */
export function windowButtons(onClose) {
  const win = appWindow();
  return h("span", { class: "wc keep", role: "group", "aria-label": "창 단추" },
    h("button", { type: "button", class: "wc-min", title: "최소화", "aria-label": "최소화", onclick: () => win.minimize().catch(() => {}) }, icon(ICON.min)),
    h("button", { type: "button", class: "wc-close", title: "닫기", "aria-label": "닫기", onclick: () => { Promise.resolve(onClose ? onClose() : win.close()).catch(() => {}); } }, icon(ICON.close)));
}

/** 창 머리 줄 — 틀 없는 창이라 이 줄이 제목 줄이다(빈 곳을 끌면 창이 움직인다) */
export function floatHead(title, ...mid) {
  const t = h("h1", { text: title, ...DRAG });
  const el = h("header", { class: "head fl-head", ...DRAG }, t, h("span", { class: "grow", ...DRAG }), ...mid);
  return { el, setTitle: (x, tip = "") => { t.textContent = x; t.title = tip; } };
}

/** 창 뼈대: 머리 줄 + 본문 + 상태 줄 → #app 에 붙인다 */
export function buildFrame(head, body) {
  $("#app").append(head, body, buildStatus(""));
}

/** 오른쪽 아래 모서리 — 끌어서 크기 바꾸기(틀 없는 창이라 모서리 손잡이를 둔다) */
export function resizeGrip() {
  return h("button", { type: "button", class: "fl-grip", title: "끌어서 크기 바꾸기", "aria-label": "크기 바꾸기",
    onpointerdown: (e) => { if (e.button === 0) { e.preventDefault(); appWindow().startResizeDragging("SouthEast").catch(() => {}); } } }, "◢");
}
