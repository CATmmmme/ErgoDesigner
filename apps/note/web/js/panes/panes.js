// 탭 끌어 합치기·탭 그룹·화면 자유 분할(DOM). 나무 계산은 tree.js(순수), 앱과는 setPanesHost 고리로만 잇는다.
// 모양: 칸(leaf)마다 탭 줄 + 보기 자리. 탭을 칸의 위·아래·왼쪽·오른쪽 가장자리에 놓으면 그쪽에 새 칸, 가운데·탭 줄에 놓으면 그 칸에 합침.
// 앱 상태: S.ws.tabs 는 모든 칸의 탭 한 줄(탭마다 pane·group), S.ws.active 는 초점 칸의 고른 탭 자리, S.view 는 초점 칸의 보기.
// 배치는 S.ws.layout(읽을 때 계산), 그룹은 S.ws.groups — 둘 다 workspace.json(이 기기만).
import { isImeKeyEvent } from "../ime.js";
import { h, icon, contextMenu, askText } from "../ui.js";
import {
  leaf, isLeaf, leaves, leafIds, splitLeaf, removeLeaf, normalize, serialize, dropZone, resizeAt, topRightLeaf, nearestLeaf,
  moveTabs, groupContiguous, pruneGroups, neighborTab, groupAtDrop, GROUP_COLORS, pinFirst, setPinned, rightToClose,
} from "./tree.js";

const COLOR_NAMES = { gray: "회색", brown: "갈색", orange: "주황", yellow: "노랑", green: "초록", blue: "파랑", purple: "보라", pink: "분홍", red: "빨강", default: "기본" };
const SPECIAL = (p) => !p || p.startsWith("::");
const BLANK_TAB = "::new"; // app.js NEW_TAB(새 탭 화면)

let H = null; // 앱 고리
let root = null; // 나무
let focused = null; // 초점 칸 id
const RT = new Map(); // 칸 id → {el, bar, tabsEl, hostEl, drop, rightBtn, inkBtn, view, activeTab}
let looseView = null; // 칸이 아직 없을 때의 S.view
let panesEl = null;
let layoutDirty = false;
let drag = null; // {kind: "tab"|"group", tabs, from, group}
let narrowMq = null;
let seq = 0;

const S = () => H.S;
const tabsOf = (id) => S().ws.tabs.filter((t) => t.pane === id);
const idx = (t) => S().ws.tabs.indexOf(t);
const newId = (p) => p + Date.now().toString(36) + (++seq).toString(36);

/** app.js 가 시작할 때 한 번 — S.view 를 초점 칸의 보기로 잇는다 */
export function setPanesHost(host) {
  H = host;
  looseView = host.S.view;
  Object.defineProperty(host.S, "view", {
    configurable: true, enumerable: true,
    get: () => (focused && RT.has(focused) ? RT.get(focused).view : looseView),
    set: (v) => { if (focused && RT.has(focused)) RT.get(focused).view = v; else looseView = v; },
  });
}

/** 칸 보기 정리(app.js destroyView 와 같은 몫, 초점 아닌 칸용) */
function destroyViewObj(v) {
  if (!v) return;
  for (const k of ["editor", "graph", "canvas", "db", "file"]) { try { if (v[k] && v[k].destroy) v[k].destroy(); } catch { /* 이미 닫힘 */ } }
  if (v.blobUrl) URL.revokeObjectURL(v.blobUrl);
  if (v.coverUrl) URL.revokeObjectURL(v.coverUrl);
}

// ---------- 차례(보기 그리기는 한 번에 하나 — 칸마다 보기 자리가 달라 겹치면 엉킨다) ----------
let chain = Promise.resolve();
let running = false;
let pendingFocus = null;
// 앞 그리기가 끝나야 다음 차례 — 시간으로 끊으면 늦게 끝난 그리기가 그새 바뀐 초점 칸의 S.view 를 덮는다(loop54 1번)
function enqueue(fn) {
  const p = chain.then(async () => {
    running = true;
    try {
      await fn();
    } finally {
      running = false;
      if (pendingFocus) { const f = pendingFocus; pendingFocus = null; focusPane(f); }
    }
  });
  chain = p.catch(() => {});
  return p;
}

function setFocusRaw(id) {
  if (!RT.has(id)) return;
  focused = id;
  H.setViewHost(RT.get(id).hostEl);
  const k = idx(RT.get(id).activeTab);
  if (k >= 0) S().ws.active = k;
  for (const [pid, r] of RT) if (r.el) r.el.classList.toggle("focused", pid === id);
}

/** 칸을 누르거나 그 안에 초점이 가면 그 칸이 초점 칸 */
export function focusPane(id, fromPointer = true) {
  if (!H || id === focused || !RT.has(id)) return;
  if (running) { if (fromPointer) pendingFocus = id; return; } // 그리는 중 생긴 초점(focusin)은 따르지 않는다
  setFocusRaw(id);
  H.afterFocus();
  H.saveWorkspace();
}

/** showTab 대신 — 탭이 있는 칸으로 초점을 옮기고 차례대로 그린다 */
export function paneShow(i, force = false) {
  const t = S().ws.tabs[i];
  if (!t) return Promise.resolve();
  if (!root || !panesEl) return H.showTabNow(i, force);
  if (!t.pane || !RT.has(t.pane)) t.pane = focused;
  return enqueue(async () => {
    const j = idx(t);
    if (j < 0) return;
    if (!RT.has(t.pane)) t.pane = focused;
    const changed = t.pane !== focused;
    setFocusRaw(t.pane);
    RT.get(t.pane).activeTab = t;
    await H.showTabNow(j, force);
    if (changed) H.afterFocus();
  });
}

/** 셸을 처음 그릴 때: 초점 아닌 칸부터 그리고 마지막에 초점 칸 */
export function paneShowAll() {
  if (!root || !panesEl) return H.showTabNow(S().ws.active, true);
  const keepTab = S().ws.tabs[S().ws.active];
  return enqueue(async () => {
    const keep = keepTab && RT.has(keepTab.pane) ? keepTab.pane : focused;
    for (const id of leafIds(root)) {
      if (id === keep) continue;
      const r = RT.get(id);
      if (!r || !r.activeTab || idx(r.activeTab) < 0) continue;
      setFocusRaw(id);
      await H.showTabNow(idx(r.activeTab), true);
    }
    setFocusRaw(keep);
    if (keepTab && idx(keepTab) >= 0) RT.get(keep).activeTab = keepTab;
    const k = idx(RT.get(keep).activeTab);
    if (k >= 0) await H.showTabNow(k, true);
  });
}

// ---------- 볼트를 열 때: 저장된 배치 읽기 ----------
export function attachPanes(ws) {
  for (const r of RT.values()) destroyViewObj(r.view);
  destroyViewObj(looseView); looseView = null;
  RT.clear();
  panesEl = null;
  const raw = ws.layout && typeof ws.layout === "object" ? ws.layout : {};
  let tree = normalize(raw.root);
  if (!tree) tree = leaf(newId("p"));
  root = tree;
  const ids = leafIds(root);
  focused = ids.includes(raw.focus) ? raw.focus : ids[0];
  for (const id of ids) RT.set(id, { view: null, activeTab: null });
  if (!Array.isArray(ws.tabs)) ws.tabs = [];
  const act = ws.tabs[ws.active];
  for (const t of ws.tabs) if (!t.pane || !RT.has(t.pane)) t.pane = focused;
  ws.groups = pruneGroups(ws.groups, ws.tabs);
  ws.tabs = groupContiguous(ws.tabs);
  for (const l of leaves(root)) {
    const pt = ws.tabs.filter((t) => t.pane === l.id);
    RT.get(l.id).activeTab = pt[l.act] || pt[0] || null;
    delete l.act;
  }
  if (act) { focused = act.pane; RT.get(act.pane).activeTab = act; }
  ws.active = act ? ws.tabs.indexOf(act) : ws.active;
  // 빈 칸은 닫는다(하나는 남김)
  for (const id of leafIds(root)) if (leafIds(root).length > 1 && !ws.tabs.some((t) => t.pane === id)) { root = removeLeaf(root, id); RT.delete(id); if (focused === id) focused = leafIds(root)[0]; }
  Object.defineProperty(ws, "layout", {
    configurable: true, enumerable: true,
    get: () => ({ root: serialize(root, (id) => { const r = RT.get(id); const k = r && r.activeTab ? tabsOf(id).indexOf(r.activeTab) : -1; return k >= 0 ? k : undefined; }), focus: focused }),
    set: () => {},
  });
}

// ---------- 그리기 ----------
function ib(ic, label, fn, attrs = {}) {
  return h("button", { type: "button", class: "ib", title: label, "aria-label": label, on: { click: fn }, ...attrs }, icon(ic));
}

// 좁게 나뉜 칸은 .slim — 본문 양옆 여백(--page-pad)을 줄인다. 기준 폭은 theme.css --pane-slim
let slimRo = null;
function slimObserver() {
  if (!slimRo) {
    const limit = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--pane-slim")) || 0;
    slimRo = new ResizeObserver((list) => { const w = limit(); for (const e of list) e.target.classList.toggle("slim", e.contentRect.width < w); });
  }
  return slimRo;
}

function makeLeafEl(id) {
  const r = RT.get(id) || { view: null, activeTab: null };
  RT.set(id, r);
  r.tabsEl = h("div", { class: "tabs", role: "tablist" });
  r.rightBtn = ib("panel-right", "오른쪽 칸 접기·펴기", () => H.toggleRight());
  // 필기 칸 넣기(S펜, 사용자 2026-12-01): 펜·터치 기기(안드로이드)에서만 있다(H.inkNew 가 없으면 단추 없음). 이 단추는 초점을 옮기지 않는다 — 단추가 오른쪽 위 칸에만 있어서, 다른 칸에서 눌러도 마지막으로 초점이 있던 칸에 넣는다(옛 결함 찾기 N2)
  r.inkBtn = H.inkNew ? ib("rename", "필기 칸 넣기 (S펜)", () => H.inkNew(), { data: { act: "ink" } }) : null;
  const onEdgeBtn = (e) => e.target instanceof Node && r.inkBtn && r.inkBtn.contains(e.target);
  r.bar = h("div", { class: "tabbar", tabindex: "-1", data: { pane: id } }, r.tabsEl,
    ib("plus", "새 탭 (Ctrl+T)", () => { focusPane(id); H.newTab(); }),
    h("span", { class: "grow drag-gap" }),
    ib("chev-down", "탭 목록", (e) => { focusPane(id); H.tabListMenu(e.currentTarget); }));
  r.hostEl = h("div", { class: "view-host" });
  r.drop = h("div", { class: "pane-drop", "aria-hidden": "true" });
  r.el = h("div", { class: "pane-leaf" + (id === focused ? " focused" : ""), data: { pane: id } }, r.bar, r.hostEl, r.drop);
  r.el.addEventListener("pointerdown", (e) => { if (!onEdgeBtn(e)) focusPane(id); }, true);
  r.el.addEventListener("focusin", (e) => { if (!onEdgeBtn(e)) focusPane(id, false); });
  // 사용자 2026-10-24 'delete로 지우기': 칸 머리(탭 줄 빈 곳·단추)나 빈 칸(새 탭 화면)에 초점이 있으면 Delete = 칸 닫기(탭은 옆 칸으로)
  r.el.addEventListener("keydown", (e) => {
    if (e.key !== "Delete" || e.defaultPrevented || isImeKeyEvent(e) || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
    const t = e.target instanceof Element ? e.target : null;
    if (!t || t.closest(".tab, .tab-group, input, textarea, select, [contenteditable=true], .cm-editor")) return;
    const onHead = r.bar.contains(t);
    const blank = r.hostEl.contains(t) && r.activeTab && r.activeTab.path === BLANK_TAB;
    if (!onHead && !blank) return;
    e.preventDefault(); e.stopPropagation();
    closePane(id);
  });
  r.el.addEventListener("dragover", (e) => onDragOver(e, id), true);
  r.el.addEventListener("drop", (e) => onDrop(e, id), true);
  r.el.addEventListener("dragleave", (e) => { if (!r.el.contains(e.relatedTarget)) clearMarks(id); });
  slimObserver().observe(r.el);
  return r;
}

/** 셸에 넣을 칸 묶음(app.js renderShell 이 부른다) */
export function buildPanes() {
  if (!root) attachPanes(S().ws);
  for (const [id, r] of RT) if (id !== focused) { destroyViewObj(r.view); r.view = null; }
  panesEl = h("div", { class: "panes" });
  for (const id of leafIds(root)) makeLeafEl(id);
  layoutDom();
  H.setViewHost(RT.get(focused).hostEl);
  if (!narrowMq) {
    const w = getComputedStyle(document.documentElement).getPropertyValue("--narrow").trim();
    if (w) { narrowMq = matchMedia(`(max-width: ${w})`); narrowMq.addEventListener("change", () => panesEl && panesEl.classList.toggle("is-narrow", narrowMq.matches)); }
  }
  if (narrowMq) panesEl.classList.toggle("is-narrow", narrowMq.matches);
  return panesEl;
}

function layoutDom() {
  if (!panesEl) return;
  layoutDirty = false;
  const nodeEl = (n) => {
    if (isLeaf(n)) return RT.get(n.id).el;
    const box = h("div", { class: "pane-split is-" + n.dir });
    n.children.forEach((c, i) => {
      if (i) box.append(gutter(n, i - 1, box));
      const ce = nodeEl(c);
      ce.style.flexGrow = String(n.sizes[i]);
      box.append(ce);
    });
    return box;
  };
  const top = nodeEl(root);
  top.style.flexGrow = "1";
  panesEl.replaceChildren(top);
  panesEl.classList.toggle("multi", leafIds(root).length > 1);
  for (const [id, r] of RT) r.el.classList.toggle("focused", id === focused);
  redrawGraphs();
}

function redrawGraphs() {
  for (const r of RT.values()) if (r.view && r.view.graph && r.view.graph.draw) { try { r.view.graph.draw(); } catch { /* 그리기 실패는 다음에 */ } }
}

/** 나눔 경계: 끌어 크기, 두 번 누르면 반반, 화살표 키 */
function gutter(node, i, box) {
  const el = h("div", { class: "pane-gutter is-" + node.dir, role: "separator", tabindex: "0", "aria-orientation": node.dir === "row" ? "vertical" : "horizontal", "aria-label": "칸 크기" });
  const kidEls = () => [...box.children].filter((c) => !c.classList.contains("pane-gutter"));
  const apply = () => { const k = kidEls(); node.sizes.forEach((s, j) => { if (k[j]) k[j].style.flexGrow = String(s); }); };
  const total = () => { const r = box.getBoundingClientRect(); return node.dir === "row" ? r.width : r.height; };
  const minFrac = () => (parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--pane-split-min")) || 0) / Math.max(1, total());
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const p0 = node.dir === "row" ? e.clientX : e.clientY;
    const s0 = node.sizes.slice();
    const tot = total();
    const min = minFrac();
    el.setPointerCapture(e.pointerId);
    // 끄는 동안 칸 안 글은 처음 폭 그대로(app.js resizer 와 같음) — 놓으면 한 번만 다시 배치
    const leaves = node.dir === "row" ? [...box.querySelectorAll(".pane-leaf")] : [];
    for (const l of leaves) l.style.setProperty("--freeze-w", l.clientWidth + "px");
    panesEl.classList.add("resizing");
    let raf = 0, last = p0;
    const step = () => { node.sizes = resizeAt(s0, i, (last - p0) / Math.max(1, tot), min); apply(); };
    const move = (ev) => { last = node.dir === "row" ? ev.clientX : ev.clientY; if (!raf) raf = requestAnimationFrame(() => { raf = 0; step(); }); };
    const up = () => { if (raf) { cancelAnimationFrame(raf); raf = 0; step(); } for (const l of leaves) l.style.removeProperty("--freeze-w"); el.removeEventListener("pointermove", move); el.removeEventListener("pointerup", up); panesEl.classList.remove("resizing"); redrawGraphs(); H.saveWorkspace(); };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  });
  el.addEventListener("dblclick", () => { const pair = node.sizes[i] + node.sizes[i + 1]; node.sizes[i] = node.sizes[i + 1] = pair / 2; apply(); H.saveWorkspace(); });
  el.addEventListener("keydown", (e) => {
    const d = (node.dir === "row" ? { ArrowLeft: -1, ArrowRight: 1 } : { ArrowUp: -1, ArrowDown: 1 })[e.key];
    if (!d) return;
    e.preventDefault();
    node.sizes = resizeAt(node.sizes, i, d * 0.02, minFrac());
    apply(); H.saveWorkspace();
  });
  return el;
}

/** 탭 줄 정리: 칸 없는 탭은 초점 칸으로, 그룹은 붙여 두고, 빈 칸은 닫는다 */
function normalizeTabs() {
  const ws = S().ws;
  const act = ws.tabs[ws.active];
  for (const t of ws.tabs) if (!t.pane || !RT.has(t.pane)) t.pane = focused;
  ws.groups = pruneGroups(ws.groups, ws.tabs);
  ws.tabs = pinFirst(groupContiguous(ws.tabs)); // 고정 탭은 칸마다 왼쪽(사용자 2026-10-25)
  if (act && idx(act) >= 0) ws.active = idx(act);
  const stale = [];
  for (const id of leafIds(root)) {
    const pt = tabsOf(id);
    if (!pt.length) { removeLeafFull(id); continue; }
    const r = RT.get(id);
    if (id === focused && act && act.pane === id) r.activeTab = act;
    if (!pt.includes(r.activeTab)) { r.activeTab = pt[0]; if (id !== focused) stale.push(id); }
  }
  if (focused && RT.has(focused) && act && act.pane !== focused && idx(act) >= 0 && RT.has(act.pane)) { /* 앱이 다른 칸 탭을 고름 — 다음 showTab 이 옮긴다 */ }
  if (layoutDirty) layoutDom();
  if (stale.length) {
    enqueue(async () => {
      const keep = focused;
      for (const id of stale) { if (!RT.has(id)) continue; setFocusRaw(id); await H.showTabNow(idx(RT.get(id).activeTab), true); }
      setFocusRaw(keep);
    });
  }
}

function removeLeafFull(id) {
  const r = RT.get(id);
  if (!r || leafIds(root).length <= 1) return;
  const next = id === focused ? nearestLeaf(root, id) : focused;
  destroyViewObj(r.view); r.view = null;
  if (r.el) r.el.remove();
  RT.delete(id);
  root = removeLeaf(root, id);
  layoutDirty = true;
  if (id === focused) setFocusRaw(next);
}

/**
 * 칸 닫기(사용자 2026-10-24 Delete): 칸 하나뿐이면 그대로. 노트 탭은 가까운 옆 칸으로 합치고, 빈 탭(새 탭 화면)은 버린다.
 * 파일은 건드리지 않는다. 돌려줌: 닫았는지
 */
export async function closePane(id) {
  if (!root || !RT.has(id) || leafIds(root).length <= 1) return false;
  const target = nearestLeaf(root, id);
  if (!target || target === id || !RT.has(target)) return false;
  const ws = S().ws;
  const all = tabsOf(id);
  const blank = all.filter((t) => t.path === BLANK_TAB);
  const keep = all.filter((t) => !blank.includes(t));
  if (blank.length) {
    const act = ws.tabs[ws.active];
    ws.tabs = ws.tabs.filter((t) => !blank.includes(t));
    ws.active = Math.max(0, idx(act));
  }
  if (keep.length) { await moveTo(keep, target, null, undefined); return true; }
  removeLeafFull(id);
  if (layoutDirty) layoutDom();
  const r = RT.get(focused);
  if (r && !tabsOf(focused).includes(r.activeTab)) r.activeTab = tabsOf(focused)[0] || null;
  if (r && idx(r.activeTab) >= 0) ws.active = idx(r.activeTab);
  renderPaneTabs();
  H.saveWorkspace();
  await enqueue(async () => { if (idx(ws.tabs[ws.active]) >= 0) await H.showTabNow(ws.active, true); H.afterFocus(); });
  return true;
}

/** 모든 칸의 탭 줄 그리기(app.js renderTabs 대신) */
export function renderPaneTabs() {
  if (!root || !panesEl) return;
  normalizeTabs();
  const tr = topRightLeaf(root);
  for (const l of leaves(root)) renderLeafTabs(l.id, tr && tr.id === l.id);
}

function renderLeafTabs(id, topRight) {
  const r = RT.get(id);
  if (!r || !r.tabsEl) return;
  const ws = S().ws;
  r.tabsEl.replaceChildren();
  r.tabsEl.classList.remove("drop-end");
  let last = null;
  let actEl = null;
  for (const t of tabsOf(id)) {
    const g = t.group ? ws.groups[t.group] : null;
    if (g && t.group !== last) r.tabsEl.append(groupChip(t.group, id));
    last = t.group || null;
    if (g && g.collapsed && t !== r.activeTab) continue;
    const el = tabEl(t, id, t === r.activeTab);
    if (t === r.activeTab) actEl = el;
    r.tabsEl.append(el);
  }
  if (topRight && r.rightBtn.parentNode !== r.bar) { if (r.inkBtn) r.bar.append(r.inkBtn); r.bar.append(r.rightBtn); }
  else if (!topRight && r.rightBtn.parentNode) { r.rightBtn.remove(); if (r.inkBtn) r.inkBtn.remove(); }
  if (actEl) actEl.scrollIntoView({ block: "nearest", inline: "nearest" });
}

const tabOfEl = new WeakMap();

function tabEl(t, paneId, selected) {
  const label = H.tabLabel(t);
  const dirty = S().docs.get(t.path)?.dirty;
  const g = t.group ? S().ws.groups[t.group] : null;
  // 고정 탭(사용자 2026-10-25): 아이콘만 작게, 닫기 단추·가운데 누르기 닫기 없음(이름은 title·aria-label 로)
  const pin = !!t.pinned;
  const el = h("div", { class: "tab" + (dirty ? " dirty" : "") + (g ? " in-group grp-" + g.color : "") + (pin ? " pinned" : ""), role: "tab", tabindex: "0", draggable: "true", "aria-selected": String(selected),
    title: (pin ? "고정 · " : "") + (SPECIAL(t.path) ? label : t.path), "aria-label": pin ? label + " (고정)" : null, data: { path: t.path, pane: paneId } },
    pin ? h("span", { class: "pin-ico" }, icon(H.tabIcon ? H.tabIcon(t) : "note")) : h("span", { class: "label", text: label }),
    pin ? null : h("button", { type: "button", class: "close", title: "닫기 (Ctrl+W)", "aria-label": label + " 탭 닫기", draggable: "false", on: { click: (e) => { e.stopPropagation(); H.closeTab(idx(t)); } } }, icon("x")));
  tabOfEl.set(el, t);
  el.addEventListener("click", () => H.showTab(idx(t)));
  el.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); H.closeTab(idx(t)); } /* 고정 탭은 closeTab 이 막고 알림 */ });
  el.addEventListener("keydown", (e) => {
    if (e.key === "Enter") H.showTab(idx(t));
    else if (e.key === "Delete" && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
      // 사용자 2026-10-24: 탭에 초점 + Delete = 탭 닫기(파일은 그대로). 닫은 뒤 같은 칸 고른 탭에 초점 — 이어 누를 수 있게
      e.preventDefault(); e.stopPropagation();
      const i = idx(t);
      if (i >= 0) Promise.resolve(H.closeTab(i)).then(() => chain).then(() => {
        const r = RT.get(paneId) || RT.get(focused);
        const next = r && r.tabsEl && r.tabsEl.querySelector('.tab[aria-selected="true"]');
        if (next) next.focus();
      });
    }
  });
  el.addEventListener("contextmenu", (e) => { e.preventDefault(); tabMenu(t, paneId, e.clientX, e.clientY); });
  el.addEventListener("dragstart", (e) => startDrag(e, { kind: "tab", tabs: [t], from: paneId }));
  el.addEventListener("dragend", endDrag);
  return el;
}

function groupChip(gid, paneId) {
  const g = S().ws.groups[gid];
  const members = tabsOf(paneId).filter((t) => t.group === gid);
  const el = h("button", { type: "button", class: "tab-group grp-" + g.color + (g.collapsed ? " collapsed" : ""), draggable: "true", "aria-expanded": String(!g.collapsed),
    title: `그룹 ${g.name || "(이름 없음)"} — 누르면 ${g.collapsed ? "펼치기" : "접기"}, 끌면 묶음째 옮기기`, data: { group: gid } },
  h("span", { class: "grp-name", text: g.name || "" }), g.collapsed ? h("span", { class: "grp-count", text: String(members.length) }) : null);
  tabOfEl.set(el, members[0]);
  el.addEventListener("click", () => toggleGroup(gid, paneId));
  el.addEventListener("contextmenu", (e) => { e.preventDefault(); groupMenu(gid, paneId, e.clientX, e.clientY); });
  el.addEventListener("dragstart", (e) => startDrag(e, { kind: "group", tabs: members, from: paneId, group: gid }));
  el.addEventListener("dragend", endDrag);
  return el;
}

/** 저장 표시(•) — 같은 노트가 여러 칸에 열려 있으면 모두 */
export function paneMarkDirty(path, dirty) {
  if (!panesEl) return;
  for (const el of panesEl.querySelectorAll(".tab")) if (el.dataset.path === path) el.classList.toggle("dirty", !!dirty);
}

/** 한 칸에서 글이 바뀌면 같은 노트를 연 다른 칸 편집기도 같게 */
export function paneDocSync(path, text, dirty) {
  paneMarkDirty(path, dirty);
  for (const r of RT.values()) {
    const v = r.view;
    const ed = v && (v.editor || v.sheet); // sheet: csv 칸 고치기 표(fileview.js)
    if (!v || v.path !== path || !ed || typeof ed.getText !== "function") continue;
    if (ed.getText() !== text) ed.setText(text);
  }
}

/** openFile 이 '이미 열린 탭'을 찾을 때 초점 칸 안에서만 */
export const inFocusedPane = (t) => !root || !t.pane || !RT.has(t.pane) || t.pane === focused;

/** 탭 닫은 뒤(app.js closeTab 이 이미 줄에서 뺐다) 다음에 고를 탭 자리 */
export function paneAfterClose(t, i) {
  const ws = S().ws;
  if (!root || !t) return Math.max(0, Math.min(ws.active, ws.tabs.length - 1));
  const pid = RT.has(t.pane) ? t.pane : focused;
  const r = RT.get(pid);
  const pt = tabsOf(pid);
  if (!pt.length) removeLeafFull(pid);
  else if (r.activeTab === t || !pt.includes(r.activeTab)) {
    r.activeTab = pt.find((x) => idx(x) >= i) || pt[pt.length - 1];
    if (pid !== focused) return idx(r.activeTab); // 그 칸을 다시 그린다(초점도 그리로)
  }
  const a = RT.get(focused) && RT.get(focused).activeTab;
  return idx(a) >= 0 ? idx(a) : Math.max(0, Math.min(ws.active, ws.tabs.length - 1));
}

/** '다른 탭 닫기'가 지울 탭 — 같은 칸 안에서만 */
export const sameP = (a, b) => !root || (a && b && a.pane === b.pane);

/** Ctrl+Tab — 초점 칸 안에서 돈다 */
export function paneCycle(dir) {
  const r = root && RT.get(focused);
  const pt = r ? tabsOf(focused) : S().ws.tabs;
  if (!pt.length) return;
  const cur = r ? r.activeTab : S().ws.tabs[S().ws.active];
  const k = Math.max(0, pt.indexOf(cur));
  H.showTab(idx(pt[(k + dir + pt.length) % pt.length]));
}

// ---------- 옮기기·나누기 ----------
async function moveTo(list, target, before = null, group) {
  if (!list.length || !RT.has(target)) return;
  await H.flushAll();
  const ws = S().ws;
  const prevActive = new Map();
  const sources = new Set(list.map((t) => t.pane).filter((p) => p !== target && RT.has(p)));
  for (const s of sources) {
    const r = RT.get(s);
    prevActive.set(s, r.activeTab);
    if (list.includes(r.activeTab)) r.activeTab = neighborTab(tabsOf(s).filter((x) => !list.includes(x) || x === r.activeTab), r.activeTab);
  }
  const sameOnly = !sources.size && list.every((t) => t.pane === target);
  ws.tabs = moveTabs(ws.tabs, list, target, before);
  if (group !== undefined) for (const t of list) { if (group) t.group = group; else delete t.group; }
  ws.tabs = groupContiguous(ws.tabs);
  const rerender = [];
  for (const s of sources) {
    if (!tabsOf(s).length) removeLeafFull(s);
    else if (list.includes(prevActive.get(s))) rerender.push(s);
  }
  const tr = RT.get(target);
  let shown = null;
  if (!sameOnly) {
    shown = list.find((t) => [...prevActive.values()].includes(t)) || list[0];
    tr.activeTab = shown;
  }
  if (layoutDirty) layoutDom();
  if (tr.activeTab && idx(tr.activeTab) >= 0 && target === focused) ws.active = idx(tr.activeTab);
  else { const fa = RT.get(focused) && RT.get(focused).activeTab; if (idx(fa) >= 0) ws.active = idx(fa); }
  renderPaneTabs();
  H.saveWorkspace();
  if (sameOnly) return;
  await enqueue(async () => {
    for (const s of rerender) { if (!RT.has(s)) continue; setFocusRaw(s); await H.showTabNow(idx(RT.get(s).activeTab), true); }
    if (!RT.has(target)) return;
    setFocusRaw(target);
    await H.showTabNow(idx(RT.get(target).activeTab), true);
    H.afterFocus();
  });
}

/** 칸 paneId 의 side 쪽에 새 칸을 내고 list 를 옮긴다. copy 면 같은 노트를 새 칸에 하나 더 연다(원래 탭은 그대로) */
async function splitWith(list, paneId, side, copy) {
  if (!list.length || !RT.has(paneId)) return;
  const pt = tabsOf(paneId);
  const all = list.every((t) => t.pane === paneId) && pt.every((t) => list.includes(t));
  const nid = newId("p");
  root = splitLeaf(root, paneId, side, nid);
  RT.set(nid, { view: null, activeTab: null });
  makeLeafEl(nid);
  layoutDirty = true;
  if (copy || all) {
    const copies = list.map((t) => ({ path: t.path, mode: t.mode, back: [], fwd: [] }));
    await moveTo(copies, nid, null, null);
  } else await moveTo(list, nid, null, list.length > 1 ? undefined : null);
}

/** 페이지 나무 '옆 칸에 열기': 경로들을 초점 칸 오른쪽 새 칸에 탭으로 연다(원래 탭은 그대로) */
export function openBeside(paths) {
  if (!paths.length || !focused) return Promise.resolve();
  return splitWith(paths.map((path) => ({ path, mode: "source" })), focused, "right", true);
}

// ---------- 끌어 놓기 ----------
function startDrag(e, d) {
  if (!d.tabs.length) return;
  drag = d;
  e.dataTransfer.effectAllowed = "move";
  e.dataTransfer.setData("text/x-odyssey-tab", d.kind);
  if (panesEl) panesEl.classList.add("dragging");
}
function endDrag() {
  drag = null;
  if (panesEl) panesEl.classList.remove("dragging");
  for (const id of RT.keys()) clearMarks(id);
}
function clearMarks(id) {
  const r = RT.get(id);
  if (!r || !r.drop) return;
  r.drop.className = "pane-drop";
  r.tabsEl.classList.remove("drop-end");
  for (const el of r.tabsEl.querySelectorAll(".drop-before")) el.classList.remove("drop-before");
}

/** 탭 줄 위 x → 그 앞에 넣을 탭(없으면 끝) */
function barTarget(r, x) {
  for (const el of r.tabsEl.children) {
    const b = el.getBoundingClientRect();
    if (x < b.left + b.width / 2) return { el, tab: tabOfEl.get(el) || null };
  }
  return { el: null, tab: null };
}

function where(e, id) {
  const r = RT.get(id);
  if (r.bar.contains(e.target) || (e.clientY <= r.bar.getBoundingClientRect().bottom)) return { bar: true, ...barTarget(r, e.clientX) };
  const narrow = panesEl && panesEl.classList.contains("is-narrow");
  const zone = narrow ? "center" : dropZone(r.hostEl.getBoundingClientRect(), e.clientX, e.clientY) || "center";
  return { bar: false, zone };
}

function onDragOver(e, id) {
  if (!drag) return;
  e.preventDefault(); e.stopPropagation();
  if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
  const r = RT.get(id);
  for (const k of RT.keys()) if (k !== id) clearMarks(k);
  clearMarks(id);
  const w = where(e, id);
  if (w.bar) { if (w.el) w.el.classList.add("drop-before"); else r.tabsEl.classList.add("drop-end"); }
  else r.drop.className = "pane-drop on z-" + w.zone;
}

async function onDrop(e, id) {
  if (!drag) return;
  e.preventDefault(); e.stopPropagation();
  const d = drag;
  const w = where(e, id);
  endDrag();
  await dropOn(d, id, w);
}

/** 놓기(시험에서도 바로 부른다): w = {bar, tab} 또는 {zone} */
async function dropOn(d, id, w) {
  if (!RT.has(id)) return;
  const list = d.tabs.filter((t) => idx(t) >= 0);
  if (!list.length) return;
  if (w.bar) {
    const before = w.tab && !list.includes(w.tab) ? w.tab : (w.tab ? nextOutside(list, id, w.tab) : null);
    const group = d.kind === "tab" ? groupAtDrop(tabsOf(id), list, before) : undefined;
    await moveTo(list, id, before, group);
  } else if (w.zone === "center") {
    if (d.from === id && list.every((t) => t.pane === id)) return;
    await moveTo(list, id, null, d.kind === "tab" ? null : undefined);
  } else await splitWith(list, id, w.zone, false);
}
function nextOutside(list, id, from) {
  const pt = tabsOf(id);
  for (let k = pt.indexOf(from); k >= 0 && k < pt.length; k++) if (!list.includes(pt[k])) return pt[k];
  return null;
}

// ---------- 메뉴 ----------
function paneName(id) {
  const r = RT.get(id);
  const n = leafIds(root).indexOf(id) + 1;
  return `칸 ${n}` + (r && r.activeTab ? ` (${H.tabLabel(r.activeTab)})` : "");
}

function tabMenu(t, paneId, x, y) {
  const pt = tabsOf(paneId);
  const groups = S().ws.groups;
  const inPane = [...new Set(pt.map((u) => u.group).filter((g) => g && g !== t.group))];
  const right = rightToClose(pt, t);
  contextMenu(x, y, [
    // 사용자 2026-10-25 탭 고정: 고정 탭은 '닫기' 대신 '고정 풀기', 한꺼번에 닫기에서는 빠진다
    { label: t.pinned ? "고정 풀기" : "탭 고정", run: () => togglePin(t) },
    ...(t.pinned ? [] : [{ label: "닫기", icon: "x", run: () => H.closeTab(idx(t)) }]),
    { label: "다른 탭 닫기", icon: "x", disabled: !pt.some((u) => u !== t && !u.pinned), run: () => { H.showTab(idx(t)).then(() => H.closeOtherTabs()); } },
    // 사용자 2026-10-25 노션처럼: 이 칸에서 이 탭 오른쪽 탭들 닫기(하나씩 기존 닫기 길로, 고정 탭은 빼고)
    { label: "오른쪽 탭 닫기", icon: "x", disabled: !right.length, run: async () => { for (const u of right.slice().reverse()) if (idx(u) >= 0) await H.closeTab(idx(u)); } },
    "-",
    { label: "오른쪽으로 나누기", icon: "panel-right", run: () => splitWith([t], paneId, "right", true) },
    { label: "아래로 나누기", icon: "chev-down", run: () => splitWith([t], paneId, "bottom", true) },
    ...leafIds(root).filter((id) => id !== paneId).map((id) => ({ label: "다른 칸으로 옮기기: " + paneName(id), icon: "forward", run: () => moveTo([t], id, null, null) })),
    ...(t.pinned ? [] : ["-",
      { label: "새 그룹에 넣기", icon: "tags", run: () => newGroup([t], paneId) },
      ...inPane.map((g) => ({ label: "그룹에 넣기: " + (groups[g].name || COLOR_NAMES[groups[g].color]), icon: "tag", run: () => setGroup(t, g) })),
      ...(t.group ? [{ label: "그룹에서 빼기", icon: "x", run: () => setGroup(t, null) }] : [])]),
    ...(H.tabMenuExtra ? (() => { const ex = H.tabMenuExtra(t); return ex.length ? ["-", ...ex] : []; })() : []),
  ]);
}

function groupMenu(gid, paneId, x, y) {
  const g = S().ws.groups[gid];
  const members = () => tabsOf(paneId).filter((t) => t.group === gid);
  contextMenu(x, y, [
    { header: "그룹 " + (g.name || "(이름 없음)") },
    { label: "이름 바꾸기", icon: "rename", run: () => renameGroup(gid) },
    { label: g.collapsed ? "펼치기" : "접기", icon: g.collapsed ? "expand" : "collapse", run: () => toggleGroup(gid, paneId) },
    { label: "오른쪽으로 나누기(묶음째)", icon: "panel-right", run: () => splitWith(members(), paneId, "right", false) },
    "-",
    ...GROUP_COLORS.map((c) => ({ label: "색: " + COLOR_NAMES[c], icon: "tag", checked: g.color === c, run: () => { g.color = c; renderPaneTabs(); H.saveWorkspace(); } })),
    "-",
    { label: "그룹 풀기", icon: "x", run: () => { for (const t of members()) delete t.group; renderPaneTabs(); H.saveWorkspace(); } },
    { label: "그룹 닫기(탭 모두 닫기)", icon: "x", danger: true, run: async () => { for (const t of members()) if (idx(t) >= 0) await H.closeTab(idx(t)); } },
  ]);
}

/** 탭 고정 켜기·끄기(사용자 2026-10-25) — 탭 우클릭·명령 팔레트가 같이 쓴다. 저장은 workspace.json 탭의 pinned */
export function togglePin(t) {
  if (!t) return;
  setPinned(t, !t.pinned);
  const ws = S().ws;
  const act = ws.tabs[ws.active];
  if (root) renderPaneTabs();
  else ws.tabs = pinFirst(ws.tabs);
  if (act && idx(act) >= 0) ws.active = idx(act);
  H.saveWorkspace();
}

async function newGroup(list, paneId) {
  const name = await askText("새 그룹", "그룹 이름(비워 두어도 돼요)", "", { okLabel: "만들기" });
  if (name === null || name === undefined) return null;
  const ws = S().ws;
  const used = new Set(Object.values(ws.groups || {}).map((g) => g.color));
  const color = GROUP_COLORS.find((c) => c !== "default" && !used.has(c)) || "blue";
  const gid = newId("g");
  ws.groups = { ...(ws.groups || {}), [gid]: { name: Array.from(String(name).trim()).slice(0, 80).join(""), color, collapsed: false } };
  for (const t of list) t.group = gid;
  renderPaneTabs();
  H.saveWorkspace();
  return gid;
}

function setGroup(t, gid) {
  const ws = S().ws;
  if (!gid) {
    const old = t.group;
    delete t.group;
    if (old) {
      // 그룹 끝 바로 뒤로 빼낸다
      const pt = tabsOf(t.pane);
      const lastM = pt.filter((u) => u.group === old).pop();
      const before = lastM ? pt[pt.indexOf(lastM) + 1] || null : null;
      ws.tabs = moveTabs(ws.tabs, [t], t.pane, before === t ? null : before);
    }
  } else t.group = gid;
  const act = RT.get(focused) && RT.get(focused).activeTab;
  ws.tabs = groupContiguous(ws.tabs);
  if (idx(act) >= 0) ws.active = idx(act);
  renderPaneTabs();
  H.saveWorkspace();
}

async function renameGroup(gid) {
  const g = S().ws.groups[gid];
  const name = await askText("그룹 이름", "그룹 이름", g.name || "", { okLabel: "바꾸기" });
  if (name === null || name === undefined) return;
  g.name = Array.from(String(name).trim()).slice(0, 80).join("");
  renderPaneTabs();
  H.saveWorkspace();
}

/** 이름표 누르기: 접기·펼치기. 고른 탭이 그 그룹이면 그룹 밖 탭으로 옮긴다(있으면) */
function toggleGroup(gid, paneId) {
  const g = S().ws.groups[gid];
  if (!g) return;
  g.collapsed = !g.collapsed;
  const r = RT.get(paneId);
  if (g.collapsed && r && r.activeTab && r.activeTab.group === gid) {
    const pt = tabsOf(paneId);
    const k = pt.indexOf(r.activeTab);
    const out = pt.filter((t) => t.group !== gid);
    if (out.length) {
      const pick = out.reduce((a, b) => (Math.abs(pt.indexOf(b) - k) < Math.abs(pt.indexOf(a) - k) ? b : a));
      H.saveWorkspace();
      return H.showTab(idx(pick)).then(() => renderPaneTabs());
    }
  }
  renderPaneTabs();
  H.saveWorkspace();
}

// 시험용(같은 창 안): 끌어 놓기를 좌표 없이 부르기 등
export const __panes = {
  get root() { return root; }, get focused() { return focused; },
  leafIds: () => leafIds(root), tabsOf: (id) => tabsOf(id),
  dropOn: (kind, tabs, from, id, w) => dropOn({ kind, tabs, from }, id, w),
  makeLeaf: makeLeafEl, splitWith, moveTo, newGroup, setGroup, toggleGroup, togglePin, idle: () => chain,
};
