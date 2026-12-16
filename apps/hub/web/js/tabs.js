// 탭 — 한 칸의 탭 줄. 모양·규칙은 파이썬 판 panes.py 와 같다: 누르면 고르기 · 가운데 단추·✕ 로 닫기 · 핀으로 고정(닫기 막음) · 우클릭 메뉴(이름·색상 라벨·고정·옮기기) · 끌어서 순서·칸 옮기기.
// 상태는 모두 Rust 가 갖는다(ws_* 명령). 여기는 받은 모양을 그리고 눌림을 명령으로 바꾼다.
import { h, icon, ICON } from "./dom.js";
import { act, invoke } from "./api.js";
import { S, setView, emit } from "./state.js";
import { say } from "./status.js";
import { openMenu } from "./menu.js";
import { promptBox } from "./dialog.js";
import { loadLabels, labelHex } from "./labels.js";
import { foldOf } from "./tools/ctx.js";
import { openTagManager, MANAGE_TEXT } from "./tags.js";
import { floatTabItems } from "./float/main.js";

// 색상 라벨 목록(기본 8색 + 사용자 태그 — 이름·색)은 Rust 의 labeltags 가 만든다(`labels_get("tabs")`)
const SCOPE = "tabs";

const SIDE_NAME = { left: "왼쪽", right: "오른쪽" };
const DRAG_PX = 6;

let suppressClick = false;

let selectSeq = 0;

/** 탭 고르기 — 눌린 순간 막대 표시·본문을 먼저 바꾸고(앱 답을 기다리면 누른 뒤 한참 있다 바뀌어 보인다, R0721) 앱이 돌려준 모양으로 덮는다.
 *  앞서 보낸 요청의 늦은 답은 버리고, 실패하면 눌리기 전으로 되돌린다. 규칙(활성 탭·포커스 칸)은 core `workspace::set_active` 와 같다 */
async function selectTab(id, side) {
  const ws = S.view.ws, before = { active: ws.active[side], focus: ws.focus };
  const seq = ++selectSeq;
  if (before.active !== id || before.focus !== (ws.split.on ? side : "left")) {
    ws.active[side] = id;
    ws.focus = ws.split.on ? side : "left";
    emit();
  }
  try {
    const v = await invoke("ws_set_active", { id });
    if (v && v.ws && seq === selectSeq) setView(v);
  } catch (e) {
    say(String(e), "error");
    if (seq === selectSeq && S.view.ws === ws) { ws.active[side] = before.active; ws.focus = before.focus; emit(); }
  }
}

const closeTab = (id) => act("ws_close", { id });
const unpin = (id) => act("ws_update_meta", { id, patch: { pinned: false } });

async function rename(id) {
  const m = S.view.ws.instances[id];
  const hide = h("input", { type: "checkbox" });
  hide.checked = !!m.hide_paren;
  const extra = h("label", { class: "chk" }, hide, h("span", { text: "번호·글자를 괄호 없이 도구 이름 뒤에 붙여 보이기" }));
  const text = await promptBox("탭 이름 바꾸기", "이름(비우면 기본 이름)", m.label, { max: 30, extra });
  if (text === null) return;
  await act("ws_update_meta", { id, patch: { label: text.trim(), hide_paren: hide.checked } });
}

async function tabMenu(id, e) {
  const at = { x: e.clientX, y: e.clientY };
  let labels = { choices: [] };
  try { labels = await loadLabels(SCOPE); } catch (err) { say("색상 라벨 목록을 읽지 못했습니다 — " + err, "error"); }
  const ws = S.view.ws, m = ws.instances[id];
  if (!m) return; // 메뉴를 기다리는 사이 탭이 닫혔다
  const side = ws.panes.right.includes(id) ? "right" : "left", other = side === "left" ? "right" : "left";
  const colorItems = labels.choices.map((c) => ({ text: c.text, swatch: c.hex, title: c.tip, mark: m.color === c.key, onClick: () => act("ws_update_meta", { id, patch: { color: c.key } }) }));
  const fold = foldOf(id);   // 도구가 메뉴 접기를 등록했으면 [메뉴 숨기기/보이기](원본 `label_side_menu` 의 `fold`)
  openMenu(at, [
    { text: "이름 바꾸기…", onClick: () => rename(id) },
    { text: m.pinned ? "고정 풀기" : "고정", onClick: () => act("ws_update_meta", { id, patch: { pinned: !m.pinned } }) },
    "-",
    { head: "색상 라벨" },
    ...colorItems,
    { text: "색 없음", mark: !m.color, onClick: () => act("ws_update_meta", { id, patch: { color: null } }) },
    { text: MANAGE_TEXT, onClick: () => openTagManager(SCOPE) },
    "-",
    { text: `${SIDE_NAME[other]} 칸으로 옮기기`, hint: other === "right" && !ws.split.on ? "분할을 켬" : "", onClick: () => act("ws_move", { id, to: other }) },
    ...(fold ? [{ text: fold.hidden() ? "메뉴 보이기" : "메뉴 숨기기", hint: "Ctrl+H", onClick: () => fold.set(!fold.hidden()) }] : []),
    ...floatTabItems(id),
    { text: "닫기", hint: m.pinned ? "고정됨" : "", onClick: () => closeTab(id) },
  ]);
}

/** 탭 한 개 만들기 — 안쪽 내용은 update 가 채운다 */
function createTab(id, side) {
  const dot = h("i", { class: "dot", hidden: "" });
  const tx = h("span", { class: "tx" });
  const tc = h("span", { class: "tc", role: "button" });
  const el = h("button", { type: "button", class: "tab", role: "tab", "data-id": id }, dot, tx, tc);
  el.addEventListener("click", () => { if (!suppressClick) selectTab(id, side); });
  el.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); closeTab(id); } });
  el.addEventListener("contextmenu", (e) => { e.preventDefault(); tabMenu(id, e); });
  tc.addEventListener("click", (e) => { e.stopPropagation(); if (!suppressClick) (S.view.ws.instances[id].pinned ? unpin(id) : closeTab(id)); });
  tc.addEventListener("pointerdown", (e) => e.stopPropagation());
  el.addEventListener("pointerdown", (e) => { if (e.button === 0) startDrag(e, el, id, side); });
  el._p = { dot, tx, tc, pinned: null };
  return el;
}

function updateTab(el, id, side) {
  const { ws, labels } = S.view, m = ws.instances[id], p = el._p;
  el.setAttribute("aria-selected", ws.active[side] === id ? "true" : "false");
  p.tx.textContent = labels[id] ?? id;
  const col = labelHex(m.color, SCOPE);
  p.dot.hidden = !m.color;
  p.dot.style.background = col || "";
  if (p.pinned !== m.pinned) {
    p.pinned = m.pinned;
    p.tc.replaceChildren(m.pinned ? icon(ICON.pin) : document.createTextNode("✕"));
    p.tc.title = m.pinned ? "고정됨 — 누르면 고정 풀기" : "닫기";
  }
}

/** 한 칸의 탭 줄을 서버 모양에 맞춘다 — 있는 탭은 그대로 두고(눌림·끌기 유지) 바뀐 것만 고친다 */
export function makeTabs(side, tabsEl) {
  const els = new Map();
  return function sync() {
    const ids = S.view.ws.panes[side];
    for (const [id, el] of els) if (!ids.includes(id)) { el.remove(); els.delete(id); }
    ids.forEach((id, i) => {
      let el = els.get(id);
      if (!el) { el = createTab(id, side); els.set(id, el); }
      updateTab(el, id, side);
      if (tabsEl.children[i] !== el) tabsEl.insertBefore(el, tabsEl.children[i] || null);
    });
    const sel = tabsEl.querySelector('[aria-selected="true"]');
    if (sel) sel.scrollIntoView({ inline: "nearest", block: "nearest" });
  };
}

// ---- 끌기: 같은 칸 안 순서 바꾸기 · 다른 칸으로 옮기기

/** 지금 점 아래의 놓을 자리 — { side, index(그 칸 탭 목록 안 자리), x, top, height } 또는 null */
function dropTarget(x, y) {
  for (const side of ["left", "right"]) {
    const pane = document.querySelector(`.pane.${side}`);
    if (!pane || pane.hidden) continue;
    const r = pane.getBoundingClientRect();
    if (x < r.left || x > r.right || y < r.top || y > r.bottom) continue;
    const bar = pane.querySelector(".tabbar").getBoundingClientRect();
    const tabs = [...pane.querySelectorAll(".tab")];
    let index = tabs.length;
    if (y <= bar.bottom) { // 탭 줄 위: 가운데보다 왼쪽에 있는 첫 탭 앞. 칸 본문 위: 맨 끝
      const i = tabs.findIndex((t) => { const b = t.getBoundingClientRect(); return x < b.left + b.width / 2; });
      if (i >= 0) index = i;
    }
    const at = tabs[index] ? tabs[index].getBoundingClientRect().left - 3 : tabs.length ? tabs[tabs.length - 1].getBoundingClientRect().right + 3 : bar.left + 12;
    const ref = (tabs[0] || pane.querySelector(".tabs")).getBoundingClientRect();
    return { side, index, x: at, top: ref.top, height: ref.height };
  }
  return null;
}

function startDrag(e, tabEl, id, from) {
  const x0 = e.clientX, y0 = e.clientY;
  let drag = false, target = null, mark = null;
  const move = (ev) => {
    if (!drag) {
      if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < DRAG_PX) return;
      drag = true;
      tabEl.classList.add("drag");
      document.body.classList.add("dragging-tab");
      mark = h("div", { class: "drop-mark" });
      document.body.append(mark);
    }
    target = dropTarget(ev.clientX, ev.clientY);
    mark.hidden = !target;
    if (target) Object.assign(mark.style, { left: target.x + "px", top: target.top + "px", height: target.height + "px" });
  };
  const end = async (ev, cancel) => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", cancelUp);
    removeEventListener("keydown", esc, true);
    if (!drag) return;
    tabEl.classList.remove("drag");
    document.body.classList.remove("dragging-tab");
    mark.remove();
    suppressClick = true;
    setTimeout(() => { suppressClick = false; }, 0); // 놓은 직후 따라오는 click 은 무시
    if (cancel || !target) return;
    if (target.side === from) {
      const order = S.view.ws.panes[from].filter((x) => x !== id);
      const cur = S.view.ws.panes[from].indexOf(id);
      order.splice(target.index > cur ? target.index - 1 : target.index, 0, id);
      if (order.join() !== S.view.ws.panes[from].join()) await act("ws_set_order", { side: from, order });
    } else {
      await act("ws_move", { id, to: target.side, index: target.index });
    }
  };
  const up = (ev) => end(ev, false);
  const cancelUp = (ev) => end(ev, true);
  const esc = (ev) => { if (ev.key === "Escape") end(ev, true); };
  addEventListener("pointermove", move);
  addEventListener("pointerup", up);
  addEventListener("pointercancel", cancelUp);
  addEventListener("keydown", esc, true);
}
