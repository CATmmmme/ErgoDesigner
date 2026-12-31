// 달력 네 칸(달력·날짜 없음·메모판·그날 목록)의 분할·접기·끌어 놓기 — 원본 ui/tabs/calendar_layout.py CalendarLayout.
// 나무·칸 사각형·놓을 자리·비율 끌기 계산은 Rust(`layout_*`)가 하고 여기는 그 사각형대로 칸을 놓고 포인터를 전한다.
import { h } from "../../dom.js";
import { openMenu } from "../../menu.js";
import { dragger, rafOnce } from "./util.js";

const TITLES = { calendar: "달력", undated: "날짜 없음", notes: "메모판", day: "그날 목록" };   // 원본 TITLES
const SPLIT_HINT = "끌어서 비율 조절 · 두 번 누르면 반반";
const GAP = 6;

const nodeAt = (tree, path) => { let n = tree; for (const c of path) n = n[c]; return n; };

const HIDEABLE = "notes";   // 칸 머리 메뉴로 숨기고 보일 수 있는 칸(Rust `layout::HIDEABLE`)

const GRAB = "끌어서 다른 칸 가장자리에 붙이기 · 두 번 누르면 접기·펴기 · 오른쪽 클릭 메뉴";

/** panes: {key: 노드}. bars: {key: 도구 줄} — 그 칸은 제목 줄 없이 이 줄이 제목 줄 노릇(끌기·접기·우클릭 메뉴)을 한다. tools: {key: 도구 줄} — 제목 옆 같은 줄에 놓는다(줄을 하나 더 만들지 않게). `state` = {tree, collapsed, hidden}. onSave(state)로 저장(설정 `calendar_layout`) */
export function createLayout(app, panes, state, onSave, bars = {}, tools = {}) {
  const root = h("div", { class: "td-lay" });
  const els = {}, heads = {}, foldBtns = {};
  const overlay = h("div", { class: "td-dock", hidden: true });
  let rects = {}, seq = 0, splitEls = [];

  for (const [key, node] of Object.entries(panes)) {
    const head = h("button", { type: "button", class: "td-pane-title", text: TITLES[key], title: GRAB, "data-key": key });
    const mkFold = () => h("button", { type: "button", class: "btn sm sq ghost td-fold", text: "−", "aria-label": `${TITLES[key]} 접기·펴기`, onclick: () => toggle(key) });
    const fold = mkFold(), bar = bars[key];
    heads[key] = head; foldBtns[key] = fold;
    const content = h("div", { class: "td-pane-body" }, node);
    els[key] = h("section", { class: `td-pane${bar ? " bare" : ""}`, "data-pane": key, "aria-label": TITLES[key] }, h("header", { class: "td-pane-head" }, head, tools[key], fold), content);
    if (bar) { bar.append(mkFold()); for (const e of bar.querySelectorAll(".td-grow")) e.title = GRAB; }
    for (const grip of [head.parentElement, bar].filter(Boolean)) {
      const free = (e) => !e.target.closest("button:not(.td-pane-title), label, input");   // 제목 글과 빈 곳만 — 단추·칸은 제 일을 한다
      grip.addEventListener("pointerdown", (e) => { if (free(e)) startDrag(e, key); });
      grip.addEventListener("dblclick", (e) => { if (free(e)) toggle(key); });
      grip.addEventListener("contextmenu", (e) => { if (!free(e)) return; e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, [
        { text: state.collapsed.includes(key) ? "펼치기" : "접기", onClick: () => toggle(key) },
        { text: `${TITLES[HIDEABLE]} ${isHidden(HIDEABLE) ? "보이기" : "숨기기"}`, onClick: () => setHidden(HIDEABLE, !isHidden(HIDEABLE)) },
        { text: "기본 배치로", onClick: reset }]); });
    }
    root.append(els[key]);
  }
  root.append(overlay);

  const save = () => onSave(state);
  const isHidden = (key) => (state.hidden || []).includes(key);
  async function setHidden(key, hide) {
    const s = new Set(state.hidden || []); if (hide) s.add(key); else s.delete(key);
    state.hidden = [...s].sort(); await save(); arrange();
  }
  async function toggle(key) {
    const s = new Set(state.collapsed); if (s.has(key)) s.delete(key); else s.add(key);
    state.collapsed = [...s].sort(); await save(); arrange();
  }
  async function reset() {
    const r = await app.call("layout_normalize", {});
    if (r) { state.tree = r.tree; state.collapsed = r.collapsed; state.hidden = r.hidden || []; await save(); arrange(); }
  }

  async function arrange() {
    if (!state.tree) return;   // 나무를 아직 못 읽었으면 기다린다
    const my = ++seq;
    const w = root.clientWidth - 0, hgt = root.clientHeight;
    if (w <= 0 || hgt <= 0) return;
    const header = heads.undated.parentElement.offsetHeight || 36;   // 늘 머리가 보이는 칸(달력은 제목 줄이 없고 메모판은 숨길 수 있다)
    for (const k of Object.keys(els)) {
      const closed = state.collapsed.includes(k);
      els[k].classList.toggle("closed", closed);
      els[k].hidden = isHidden(k);   // 숨긴 칸은 놓지 않는다(Rust 가 사각형도 안 준다)
      foldBtns[k].textContent = closed ? "+" : "−";
    }
    const r = await app.call("layout_rects", { tree: state.tree, collapsed: state.collapsed, hidden: state.hidden || [], w, h: hgt, header, gap: GAP });
    if (!r || my !== seq) return;
    rects = r.rects;
    const em = parseFloat(getComputedStyle(root).fontSize);
    for (const [k, [x, y, rw, rh]] of Object.entries(rects)) { Object.assign(els[k].style, { left: x + "px", top: y + "px", width: Math.max(1, rw) + "px", height: Math.max(1, rh) + "px" }); els[k].classList.toggle("tiny", rw < em * 12); els[k].classList.toggle("micro", rw < em * (k === "calendar" ? 9.5 : 7.5)); }
    for (const s of splitEls) s.remove();
    splitEls = [];
    for (const b of r.bars) {
      if (!b.shown) continue;
      const [x, y, bw, bh] = b.rect;
      const s = h("div", { class: "td-split " + (b.axis === "v" ? "vert" : "horz"), title: SPLIT_HINT, role: "separator", "aria-orientation": b.axis === "v" ? "vertical" : "horizontal",
        style: { left: x + "px", top: y + "px", width: bw + "px", height: bh + "px" } });
      s.addEventListener("pointerdown", (e) => splitDrag(e, b));
      s.addEventListener("dblclick", () => setRatio(b.path, 0.5, true));
      root.append(s); splitEls.push(s);
    }
    root.dispatchEvent(new CustomEvent("td-arranged", { detail: { rects } }));
  }

  async function setRatio(path, ratio, persist) {
    const n = nodeAt(state.tree, path); n.ratio = ratio;
    if (persist) await save();
    arrange();
  }
  function splitDrag(e, b) {
    const startRatio = nodeAt(state.tree, b.path).ratio, startA = Math.round(startRatio * b.avail);
    const x0 = e.clientX, y0 = e.clientY;
    let last = startRatio;
    const move = rafOnce(async (ev) => {
      const d = b.axis === "v" ? ev.clientX - x0 : ev.clientY - y0;
      const r = await app.call("layout_drag", { start_a: startA, delta: d, avail: b.avail });
      if (r && r.ratio != null) { last = r.ratio; nodeAt(state.tree, b.path).ratio = last; arrange(); }
    });
    dragger(e, { onStart: () => ({}), onMove: (ev) => move(ev), onEnd: async () => { await save(); } });
    // 문턱 이전에도 분리 막대는 바로 잡히게(원본 Splitter) — 문턱 6px 는 같은 값
  }

  function startDrag(e, key) {
    let target = null;
    dragger(e, {
      onStart: () => { overlay.hidden = false; return {}; },
      onMove: rafOnce(async (ev) => {
        const rr = root.getBoundingClientRect();
        const t = await app.call("layout_target", { rects, source: key, x: ev.clientX - rr.left, y: ev.clientY - rr.top });
        target = t && t.key ? t : null;
        if (target) { const [x, y, w, hh] = target.rect; Object.assign(overlay.style, { left: x + "px", top: y + "px", width: w + "px", height: hh + "px" }); overlay.hidden = false; } else overlay.hidden = true;
      }),
      onEnd: async (ev, ok) => {
        overlay.hidden = true;
        if (!ok || !target) return;
        const r = await app.call("layout_dock", { tree: state.tree, source: key, target: target.key, edge: target.edge });
        if (r) { state.tree = r; await save(); arrange(); }
      },
    });
  }

  const ro = new ResizeObserver(() => arrange());
  ro.observe(root);
  return { el: root, arrange, rects: () => rects, dispose() { ro.disconnect(); } };
}
