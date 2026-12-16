// 도식 고치기 창(GUI, 사용자 2026-10-24 "gui 인터페이스로 그걸 쓸 수 있게"): ```diagram 블록을 글 문법 없이 화면 조작으로 만들고 고친다.
//  - 왼쪽: 실제 그리기 그대로의 큰 미리보기(실시간). 노드 눌러 고르기·더블클릭 이름 고치기·+ 로 이어진 새 노드·
//    가장자리 점을 끌어 다른 노드에 놓으면 연결·연결선 눌러 글/점선/강조·Delete 지우기·강조(!)·선택(?)·보조 글.
//  - 오른쪽: 종류별 입력 판(표: 행 더하기·지우기·끌어 순서). 제목·종류 바꾸기.
//  - 저장은 늘 같은 짧은 문법 글(diagram-serial.js) — Esc·닫기 때 바뀐 게 있을 때만 펜스 안에 쓴다. Ctrl+Z/Y 는 창 안 되돌리기.
//  - ```mermaid 블록은 이 창의 범위가 아니다(사용자 2026-10-24 "머메이드는 냅두고").
// 글은 textContent·value 로만 넣는다(HTML 문자열 넣기 없음). 위치는 CSSOM(style.left 등)으로만 — CSP style-src 'self' 그대로.
import { isImeKeyEvent } from "../ime.js";
import { parseDiagram } from "./diagram-parse.js";
import { layoutDiagram, drawDiagram, KIND_NAMES } from "./diagram.js";
import { serializeDiagram, editableModel, convertKind, SAMPLES, KINDS, FLOW_SHAPES, CARDS, safeId, cleanName } from "./diagram-serial.js";
import { markOf, splitSub } from "./diagram-geom.js";
import { el } from "../dom.js";
import { StateField, StateEffect } from "../../vendor/codemirror/codemirror-6.bundle.js";

const clone = (o) => JSON.parse(JSON.stringify(o));
function button(cls, text, title, onClick) {
  const b = el("button", "dge-btn " + (cls || ""), text);
  b.type = "button";
  if (title) { b.title = title; b.setAttribute("aria-label", title); }
  if (onClick) b.addEventListener("click", (e) => { e.preventDefault(); onClick(e); });
  return b;
}
function input(cls, value, label, onInput, type = "text") {
  const i = el("input", "dge-in " + (cls || ""));
  i.type = type;
  i.value = value ?? "";
  if (label) { i.setAttribute("aria-label", label); i.placeholder = label; }
  if (onInput) i.addEventListener("input", () => onInput(i.value, i));
  return i;
}
function select(cls, options, value, label, onChange) {
  const s = el("select", "dge-sel " + (cls || ""));
  for (const [v, l] of options) { const o = el("option", null, l); o.value = v; s.append(o); }
  s.value = value ?? "";
  if (label) s.setAttribute("aria-label", label);
  if (onChange) s.addEventListener("change", () => onChange(s.value));
  return s;
}
function check(cls, on, label, onChange) {
  const w = el("label", "dge-chk " + (cls || ""));
  const c = el("input");
  c.type = "checkbox";
  c.checked = !!on;
  c.setAttribute("aria-label", label);
  c.addEventListener("change", () => onChange(c.checked));
  w.append(c, el("span", null, label));
  return w;
}
const isField = (t) => !!(t && t.closest && t.closest("input, textarea, select, [contenteditable=true]"));

const SHAPE_NAMES = { rect: "네모", round: "둥근 네모", circle: "원", stadium: "알약", subroutine: "두 줄 네모", cylinder: "저장(원통)", hexagon: "육각", para: "평행사변", diamond: "마름모(판단)", flag: "깃발" };
const KIND_OPTS = [["solid", "실선"], ["dotted", "점선"], ["thick", "강조(굵게)"]];
const ARROW_OPTS = [["arrow", "화살표"], ["none", "머리 없음"], ["cross", "X"], ["circle", "원"]];
const DIR_OPTS = [["TB", "위 → 아래"], ["LR", "왼 → 오른"], ["BT", "아래 → 위"], ["RL", "오른 → 왼"]];
const KIND_OPTS_ALL = () => KINDS.map((k) => [k, KIND_NAMES[k]]);
/** '이름 | 보조 !' 꼴 글 → {name, sub, focal, optional} */
const labelOf = (raw) => { const m = markOf(raw); const s = splitSub(m.text); return { name: s.name, sub: s.sub, focal: m.focal, optional: m.optional }; };

// ---------- 썸네일(실제 그리기) ----------
function drawInto(box, d) {
  const m = clone(d);
  let L = null;
  try { L = layoutDiagram(m); } catch { L = null; }
  box.replaceChildren();
  if (!L) { box.append(el("div", "dge-empty", "그릴 내용이 없어요 — 오른쪽에서 더해 보세요")); return null; }
  const svg = drawDiagram(document, m, L);
  box.append(svg);
  return { svg, L, m };
}

// 열려 있는 겹창(종류 고르기 판·고치기 창) — 밖(안드로이드 뒤로 가기·노트 안 뒤로)이 이 창들을 모르고 노트를 바꾸면 고치기 창의 저장이 죽은 뷰로 가 글이 사라진다(R0748 결함 찾기 1회차).
let livePick = null, liveEd = null;
/** 겹창이 하나라도 열려 있나 */
export const diagramOverlayOpen = () => !!(livePick || liveEd);
/** 가장 위 겹창을 닫는다(고치기 창은 바뀐 글을 저장하고 닫힘). 닫았으면 true */
export function closeDiagramOverlay() {
  if (livePick) { livePick(); return true; }
  if (liveEd) { liveEd(); return true; }
  return false;
}

/** 종류 고르기 판(11종 썸네일). 고르면 종류 이름, 그만두면 null */
export function pickDiagramKind() {
  return new Promise((resolve) => {
    const prev = document.activeElement;
    const ov = el("div", "overlay dge-overlay dge-pick-ov");
    const box = el("div", "dge-picker");
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", "도식 종류 고르기");
    const grid = el("div", "dge-kinds");
    const done = (v) => { if (livePick === pickClose) livePick = null; ov.remove(); document.removeEventListener("keydown", onKey, true); if (prev && prev.focus) prev.focus(); resolve(v); };
    const pickClose = () => done(null);
    livePick = pickClose;
    for (const k of KINDS) {
      const b = button("dge-kind-card", null, KIND_NAMES[k], () => done(k));
      b.dataset.kind = k;
      const th = el("div", "dge-thumb");
      drawInto(th, parseDiagram(SAMPLES[k]));
      b.append(th, el("span", "dge-kind-name", KIND_NAMES[k]));
      grid.append(b);
    }
    const head = el("div", "dge-head");
    head.append(el("div", "dge-h", "도식 종류 고르기"), button("dge-close", "닫기", "닫기", () => done(null)));
    box.append(head, grid, el("div", "dge-foot", "고르면 예시가 든 도식이 생기고 바로 고치기 창이 열려요 · 방향키로 옮기고 Enter"));
    ov.append(box);
    const cards = () => [...grid.querySelectorAll(".dge-kind-card")];
    const onKey = (e) => {
      if (!ov.isConnected || isImeKeyEvent(e)) return;
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done(null); return; }
      const i = cards().indexOf(document.activeElement);
      const cols = Math.max(1, Math.round(grid.clientWidth / Math.max(1, cards()[0].offsetWidth)));
      const mv = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: cols, ArrowUp: -cols }[e.key];
      if (mv) { e.preventDefault(); e.stopPropagation(); const c = cards(); c[Math.max(0, Math.min(c.length - 1, (i < 0 ? 0 : i + mv)))].focus(); }
    };
    ov.addEventListener("mousedown", (e) => { if (e.target === ov) done(null); });
    document.addEventListener("keydown", onKey, true);
    document.body.append(ov);
    cards()[0].focus();
  });
}

// ---------- 미리보기 조작: 종류별 맞춤 ----------
// key = 그림의 data-nid. 없는 동작은 그 종류에서 안 보인다.
function newName(base, list) { let n = base, i = 2; while (list.includes(n)) n = base + " " + i++; return n; }
const graphAdapter = (state) => ({
  node: (m, key) => m.nodes.find((n) => n.id === key && n.shape !== "start" && n.shape !== "end") || null,
  name: (n) => n.label,
  setName: (m, key, v) => { const n = m.nodes.find((x) => x.id === key); if (n) n.label = v; },
  sub: true, opt: true,
  add: (m, key) => {
    const label = newName(state ? "새 상태" : "새 노드", m.nodes.map((n) => n.label));
    const id = safeId(label, new Set(m.nodes.map((n) => n.id)));
    const at = m.nodes.findIndex((n) => n.id === key);
    m.nodes.splice(at < 0 ? m.nodes.length : at + 1, 0, { id, label, sub: "", shape: state ? "state" : "rect", focal: false, optional: false });
    if (key && !(state && key === "[*]end")) m.edges.push({ from: key, to: id, label: "", kind: "solid", arrow: "arrow", back: false });
    return id;
  },
  connect: (m, a, b) => { if (state && (a === "[*]end" || b === "[*]start")) return false; m.edges.push({ from: a, to: b, label: "", kind: "solid", arrow: "arrow", back: false }); return true; },
  del: (m, key) => { m.nodes = m.nodes.filter((n) => n.id !== key); m.edges = m.edges.filter((e) => e.from !== key && e.to !== key); },
  edges: {
    list: (m) => m.edges,
    kind: (e) => e.kind, setKind: (e, k) => { e.kind = k; },
    del: (m, i) => { m.edges.splice(i, 1); },
  },
});
const ADAPT = {
  flow: graphAdapter(false),
  state: graphAdapter(true),
  er: {
    node: (m, key) => m.entities.find((e) => e.id === key) || null,
    name: (e) => e.name,
    setName: (m, key, v) => { const e = m.entities.find((x) => x.id === key); if (e) e.name = v; },
    sub: false, opt: false,
    add: (m, key) => {
      const id = safeId("TABLE", new Set(m.entities.map((e) => e.id)), "T");
      m.entities.push({ id, name: id, fields: [{ type: "int", name: "id", keys: ["PK"], note: "" }], focal: false });
      if (key) m.rels.push({ from: key, to: id, ca: "1", cb: "N", label: "", dashed: false, focal: false });
      return id;
    },
    connect: (m, a, b) => { m.rels.push({ from: a, to: b, ca: "1", cb: "N", label: "", dashed: false, focal: false }); return true; },
    del: (m, key) => { m.entities = m.entities.filter((e) => e.id !== key); m.rels = m.rels.filter((r) => r.from !== key && r.to !== key); },
    edges: {
      list: (m) => m.rels,
      kind: (r) => (r.focal ? "thick" : r.dashed ? "dotted" : "solid"), setKind: (r, k) => { r.dashed = k === "dotted"; r.focal = k === "thick"; },
      del: (m, i) => { m.rels.splice(i, 1); },
    },
  },
  swimlane: {
    node: (m, key) => m.steps[Number(String(key).slice(1))] || null,
    name: (s) => s.name,
    setName: (m, key, v) => {
      const s = m.steps[Number(String(key).slice(1))];
      const name = cleanName(v);
      if (!s || !name || m.steps.some((x) => x !== s && x.name === name)) return;
      for (const e of m.edges) { if (e.from === s.id) e.from = name; if (e.to === s.id) e.to = name; }
      s.id = s.name = name;
    },
    sub: true, opt: true,
    add: (m, key) => {
      const from = m.steps[Number(String(key).slice(1))];
      const name = newName("새 단계", m.steps.map((s) => s.name));
      const lane = from ? from.lane : 0;
      if (!m.lanes.length) m.lanes.push({ name: "줄 1" });
      const at = from ? m.steps.indexOf(from) + 1 : m.steps.length;
      m.steps.splice(at, 0, { id: name, name, sub: "", focal: false, optional: false, lane });
      if (from) m.edges.push({ from: from.id, to: name, label: "", kind: "solid", arrow: "arrow" });
      return "s" + at;
    },
    connect: (m, a, b) => { const x = m.steps[Number(a.slice(1))], y = m.steps[Number(b.slice(1))]; if (!x || !y) return false; m.edges.push({ from: x.id, to: y.id, label: "", kind: "solid", arrow: "arrow" }); return true; },
    del: (m, key) => { const s = m.steps[Number(String(key).slice(1))]; if (!s) return; m.steps = m.steps.filter((x) => x !== s); m.edges = m.edges.filter((e) => e.from !== s.id && e.to !== s.id); },
    edges: {
      list: (m) => m.edges,
      kind: (e) => e.kind, setKind: (e, k) => { e.kind = k; },
      del: (m, i) => { m.edges.splice(i, 1); },
    },
  },
  tree: {
    node: (m, key) => treeAt(m, key),
    name: (n) => n.name,
    setName: (m, key, v) => { const n = treeAt(m, key); if (n) n.name = v; },
    sub: true, opt: true,
    add: (m, key) => {
      const p = treeAt(m, key);
      const n = { name: "새 칸", sub: "", focal: false, optional: false, children: [], depth: 0 };
      if (p && keyDepth(key) < 3) { p.children.push(n); return key + "." + (p.children.length - 1); }
      m.roots.push(n);
      return String(m.roots.length - 1);
    },
    del: (m, key) => { const parts = String(key).split(".").map(Number); const last = parts.pop(); const list = parts.length ? treeAt(m, parts.join("."))?.children : m.roots; if (list) list.splice(last, 1); },
  },
  sequence: {
    node: (m, key) => m.parts[Number(String(key).slice(1))] || null,
    name: (p) => p.label,
    setName: (m, key, v) => { const p = m.parts[Number(String(key).slice(1))]; if (p) p.label = v; },
    sub: true, opt: false,
    add: (m, key) => {
      const from = m.parts[Number(String(key).slice(1))];
      const label = newName("참여자", m.parts.map((p) => p.label));
      const id = safeId(label, new Set(m.parts.map((p) => p.id)), "p");
      m.parts.push({ id, label, sub: "", actor: false, focal: false, optional: false });
      if (from) m.steps.push({ kind: "msg", from: from.id, to: id, dashed: false, arrow: "arrow", text: "메시지", focal: false });
      return "q" + (m.parts.length - 1);
    },
    connect: (m, a, b) => { const x = m.parts[Number(a.slice(1))], y = m.parts[Number(b.slice(1))]; if (!x || !y) return false; m.steps.push({ kind: "msg", from: x.id, to: y.id, dashed: false, arrow: "arrow", text: "메시지", focal: false }); return true; },
    del: (m, key) => { const p = m.parts[Number(String(key).slice(1))]; if (!p) return; m.parts = m.parts.filter((x) => x !== p); m.steps = m.steps.filter((s) => !(s.kind === "msg" && (s.from === p.id || s.to === p.id)) && !(s.kind === "note" && s.ids.includes(p.id))); },
  },
  quadrant: {
    node: (m, key) => m.points[Number(String(key).slice(1))] || null,
    name: (p) => p.name,
    setName: (m, key, v) => { const p = m.points[Number(String(key).slice(1))]; if (p) p.name = v; },
    sub: false, opt: false, drag: true,
    del: (m, key) => { m.points.splice(Number(String(key).slice(1)), 1); },
  },
};
function treeAt(m, key) {
  if (key === null || key === undefined || key === "") return null;
  let list = m.roots, n = null;
  for (const i of String(key).split(".").map(Number)) { n = list && list[i]; if (!n) return null; list = n.children; }
  return n;
}
const keyDepth = (key) => String(key).split(".").length - 1;
function keyTree(roots, base = "") { roots.forEach((n, i) => { n._key = base + i; keyTree(n.children || [], base + i + "."); }); }

// ---------- 트리 ↔ 평평한 줄 ----------
function flatTree(roots) { const out = []; const walk = (n, d) => { out.push({ depth: d, name: n.name, sub: n.sub, focal: n.focal, optional: n.optional }); (n.children || []).forEach((c) => walk(c, d + 1)); }; roots.forEach((r) => walk(r, 0)); return out; }
function buildTree(flat) {
  const roots = [], stack = [];
  let prev = -1;
  for (const f of flat) {
    const depth = Math.max(0, Math.min(3, f.depth, prev + 1));
    const n = { name: f.name, sub: f.sub || "", focal: !!f.focal, optional: !!f.optional, children: [], depth };
    while (stack.length > depth) stack.pop();
    if (depth && stack.length) stack[stack.length - 1].children.push(n); else roots.push(n);
    stack.push(n);
    prev = depth;
  }
  return roots;
}

// ---------- 표(행 더하기·지우기·끌어 순서) ----------
/**
 * cols: [{key, label, kind: text|num|select|check|static, options, width}] 또는 (row,i) => cols
 * get(row,key) · set(i,key,v) · add() · del(i) · move(from,to) · rows() · onRow(i, tr) (꾸미기)
 */
function table(T, o) {
  const wrap = el("div", "dge-table");
  wrap.dataset.table = o.id;
  const rows = o.rows();
  const fixedCols = typeof o.cols === "function" ? null : o.cols;
  if (fixedCols) {
    const h = el("div", "dge-tr dge-th");
    h.append(el("span", "dge-grip-sp"));
    for (const c of fixedCols) { const s = el("span", "dge-td dge-w-" + (c.width || "m"), c.label); h.append(s); }
    h.append(el("span", "dge-del-sp"));
    wrap.append(h);
  }
  rows.forEach((row, i) => {
    const tr = el("div", "dge-tr");
    tr.dataset.i = String(i);
    const grip = el("span", "dge-grip", "⋮⋮");
    grip.title = "끌어 순서 바꾸기(Alt+↑↓)";
    grip.setAttribute("aria-hidden", "true");
    tr.append(grip);
    const cols = fixedCols || o.cols(row, i);
    for (const c of cols) {
      const cell = el("span", "dge-td dge-w-" + (c.width || "m"));
      const v = o.get(row, c.key, i);
      const set = (val, opt) => T.commit((m) => o.set(m, i, c.key, val), { panel: !!(opt && opt.panel) || !!c.panel, group: `${o.id}:${i}:${c.key}` });
      let f;
      if (c.kind === "check") f = check("dge-c-" + c.key, v, c.label, (on) => set(on));
      else if (c.kind === "select") f = select("dge-c-" + c.key, typeof c.options === "function" ? c.options() : c.options, v, c.label, (val) => set(val));
      else if (c.kind === "static") f = el("span", "dge-static", String(v ?? ""));
      else if (c.kind === "num") { f = input("dge-c-" + c.key, String(v ?? ""), c.label, (val) => { const n = Number(val); if (val.trim() !== "" && Number.isFinite(n)) set(c.clamp ? c.clamp(n) : n); }, "number"); if (c.step) f.step = c.step; }
      else f = input("dge-c-" + c.key, v, c.label, (val) => set(val));
      if (c.onKey) f.addEventListener("keydown", (e) => c.onKey(e, i));
      cell.append(f);
      tr.append(cell);
    }
    tr.append(button("dge-del", "×", "이 줄 지우기", () => T.commit((m) => o.del(m, i), { panel: true })));
    tr.addEventListener("keydown", (e) => {
      if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
        e.preventDefault();
        const to = i + (e.key === "ArrowUp" ? -1 : 1);
        if (to < 0 || to >= rows.length) return;
        T.commit((m) => o.move(m, i, to), { panel: true });
        T.focusRow(o.id, to);
      }
    });
    // 끌어 순서: 손잡이를 눌러 위아래로
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      const all = [...wrap.querySelectorAll(".dge-tr[data-i]")];
      let to = i;
      tr.classList.add("is-drag");
      const mv = (ev) => {
        to = i;
        all.forEach((r, j) => { const b = r.getBoundingClientRect(); if (ev.clientY > b.top + b.height / 2) to = j < i ? j + 1 : j; if (j < i && ev.clientY < b.top + b.height / 2 && to > j) to = j; });
        to = Math.max(0, Math.min(all.length - 1, to));
        all.forEach((r, j) => r.classList.toggle("is-drop", j === to && to !== i));
      };
      const up = () => {
        window.removeEventListener("pointermove", mv);
        window.removeEventListener("pointerup", up);
        tr.classList.remove("is-drag");
        if (to !== i) T.commit((m) => o.move(m, i, to), { panel: true });
        else all.forEach((r) => r.classList.remove("is-drop"));
      };
      window.addEventListener("pointermove", mv);
      window.addEventListener("pointerup", up);
    });
    if (o.onRow) o.onRow(i, tr, row);
    wrap.append(tr);
  });
  if (o.add) wrap.append(button("dge-addrow", "+ " + (o.addLabel || "줄 더하기"), o.addLabel || "줄 더하기", () => { T.commit((m) => o.add(m), { panel: true }); T.focusRow(o.id, o.rows().length - 1); }));
  return wrap;
}
const moveIn = (list, a, b) => { const [x] = list.splice(a, 1); list.splice(b, 0, x); };
function section(title, ...kids) { const s = el("section", "dge-sec"); s.append(el("h3", "dge-sec-h", title), ...kids.filter(Boolean)); return s; }
function field(label, f) { const w = el("label", "dge-field"); w.append(el("span", "dge-field-l", label), f); return w; }

// ---------- 종류별 입력 판 ----------
const PANELS = {
  flow(T, m) {
    const ids = () => T.model.nodes.map((n) => [n.id, n.label || n.id]);
    return [
      field("방향", select("dge-dir", DIR_OPTS, m.dir || "TB", "방향", (v) => T.commit((d) => { d.dir = v; }))),
      section("노드", table(T, {
        id: "nodes", rows: () => T.model.nodes, addLabel: "노드 더하기",
        cols: [{ key: "label", label: "이름", width: "l" }, { key: "sub", label: "보조 글" }, { key: "shape", label: "모양", kind: "select", options: FLOW_SHAPES.map((s) => [s, SHAPE_NAMES[s]]) }, { key: "focal", label: "강조", kind: "check", width: "s" }, { key: "optional", label: "선택", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.nodes[i][k] = v; },
        add: (d) => { ADAPT.flow.add(d, null); }, del: (d, i) => ADAPT.flow.del(d, d.nodes[i].id), move: (d, a, b) => moveIn(d.nodes, a, b),
        onRow: (i, tr, r) => { tr.dataset.key = r.id; },
      })),
      section("연결", table(T, {
        id: "edges", rows: () => T.model.edges, addLabel: "연결 더하기",
        cols: [{ key: "from", label: "시작", kind: "select", options: ids }, { key: "to", label: "끝", kind: "select", options: ids }, { key: "label", label: "글" }, { key: "kind", label: "선", kind: "select", options: KIND_OPTS }, { key: "arrow", label: "머리", kind: "select", options: ARROW_OPTS }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.edges[i][k] = v; },
        add: (d) => { const n = d.nodes; if (n.length) d.edges.push({ from: n[Math.max(0, n.length - 2)].id, to: n[n.length - 1].id, label: "", kind: "solid", arrow: "arrow", back: false }); },
        del: (d, i) => d.edges.splice(i, 1), move: (d, a, b) => moveIn(d.edges, a, b),
        onRow: (i, tr) => { tr.dataset.ei = String(i); },
      })),
    ];
  },
  state(T, m) {
    const real = (d) => d.nodes.filter((n) => n.shape !== "start" && n.shape !== "end");
    const names = () => real(T.model).map((n) => [n.id, n.label || n.id]);
    return [
      field("방향", select("dge-dir", DIR_OPTS, m.dir || "LR", "방향", (v) => T.commit((d) => { d.dir = v; }))),
      section("상태", table(T, {
        id: "nodes", rows: () => real(T.model), addLabel: "상태 더하기",
        cols: [{ key: "label", label: "이름", width: "l" }, { key: "sub", label: "보조 글" }, { key: "shape", label: "종류", kind: "select", options: [["state", "상태"], ["choice", "갈림(◇)"], ["bar", "나눔·모음(▮)"]], panel: true }, { key: "focal", label: "강조", kind: "check", width: "s" }, { key: "optional", label: "선택", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { const n = real(d)[i]; n[k] = v; if (k === "shape" && v !== "state") n.label = ""; if (k === "shape" && v === "state" && !n.label) n.label = n.id; },
        add: (d) => { ADAPT.state.add(d, null); }, del: (d, i) => ADAPT.state.del(d, real(d)[i].id),
        move: (d, a, b) => { const r = real(d); const x = r[a], y = r[b]; const ia = d.nodes.indexOf(x); d.nodes.splice(ia, 1); const ib = d.nodes.indexOf(y); d.nodes.splice(b > a ? ib + 1 : ib, 0, x); },
        onRow: (i, tr, r) => { tr.dataset.key = r.id; },
      })),
      section("전이", table(T, {
        id: "edges", rows: () => T.model.edges, addLabel: "전이 더하기",
        cols: [{ key: "from", label: "시작", kind: "select", options: () => [["[*]start", "● 시작"], ...names()] }, { key: "to", label: "끝", kind: "select", options: () => [...names(), ["[*]end", "◉ 끝"]] }, { key: "label", label: "글" }, { key: "kind", label: "선", kind: "select", options: KIND_OPTS }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.edges[i][k] = v; },
        add: (d) => { const r = real(d); d.edges.push({ from: r.length ? r[r.length - 1].id : "[*]start", to: "[*]end", label: "", kind: "solid", arrow: "arrow", back: false }); },
        del: (d, i) => d.edges.splice(i, 1), move: (d, a, b) => moveIn(d.edges, a, b),
        onRow: (i, tr) => { tr.dataset.ei = String(i); },
      })),
    ];
  },
  sequence(T, m) {
    const parts = () => T.model.parts.map((p) => [p.id, p.label || p.id]);
    const STEP_KINDS = [["msg", "메시지"], ["open", "묶음 시작"], ["else", "그 밖에(else)"], ["end", "묶음 끝"], ["note", "메모"]];
    const OPS = [["loop", "되풀이(loop)"], ["alt", "갈림(alt)"], ["opt", "있으면(opt)"], ["par", "같이(par)"], ["critical", "꼭(critical)"], ["break", "멈춤(break)"]];
    const LINE = [["0arrow", "→ 부름"], ["1arrow", "⇢ 대답(점선)"], ["0open", "→ 비동기"], ["1open", "⇢ 비동기 점선"], ["0cross", "→ X 끊김"], ["1cross", "⇢ X 점선"], ["0none", "— 머리 없음"], ["1none", "┄ 머리 없음 점선"]];
    const fresh = (kind, d) => {
      const p = d.parts;
      if (kind === "msg") return { kind, from: p[0] ? p[0].id : "", to: p[1] ? p[1].id : p[0] ? p[0].id : "", dashed: false, arrow: "arrow", text: "메시지", focal: false };
      if (kind === "open") return { kind, op: "loop", guard: "" };
      if (kind === "else") return { kind, guard: "" };
      if (kind === "note") return { kind, where: "over", ids: p[0] ? [p[0].id] : [], text: "메모" };
      return { kind: "end" };
    };
    const depthOf = [];
    let dep = 0;
    for (const s of m.steps) { if (s.kind === "end") dep = Math.max(0, dep - 1); depthOf.push(s.kind === "else" ? Math.max(0, dep - 1) : dep); if (s.kind === "open") dep++; }
    const picked = T.ui.seqPick || (T.ui.seqPick = new Set());
    const wrapSel = el("div", "dge-row");
    let op = "loop";
    wrapSel.append(el("span", "dge-field-l", "고른 줄 묶기"), select("dge-wrap-op", OPS, op, "묶음 종류", (v) => { op = v; }), button("dge-wrap", "묶기", "고른 줄을 묶음으로", () => {
      const idx = [...picked].sort((a, b) => a - b);
      if (!idx.length) return;
      picked.clear();
      T.commit((d) => { d.steps.splice(idx[idx.length - 1] + 1, 0, { kind: "end" }); d.steps.splice(idx[0], 0, { kind: "open", op, guard: "" }); }, { panel: true });
    }));
    return [
      section("참여자", table(T, {
        id: "parts", rows: () => T.model.parts, addLabel: "참여자 더하기",
        cols: [{ key: "label", label: "이름", width: "l" }, { key: "sub", label: "보조 글" }, { key: "actor", label: "사람", kind: "check", width: "s" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.parts[i][k] = v; },
        add: (d) => { ADAPT.sequence.add(d, null); }, del: (d, i) => ADAPT.sequence.del(d, "q" + i), move: (d, a, b) => moveIn(d.parts, a, b),
        onRow: (i, tr) => { tr.dataset.key = "q" + i; },
      })),
      section("메시지·묶음", wrapSel, table(T, {
        id: "steps", rows: () => T.model.steps, addLabel: "메시지 더하기",
        cols: (s) => {
          const kind = { key: "kind", label: "종류", kind: "select", options: STEP_KINDS, width: "s", panel: true };
          if (s.kind === "msg") return [kind, { key: "from", label: "보냄", kind: "select", options: parts }, { key: "line", label: "선", kind: "select", options: LINE }, { key: "to", label: "받음", kind: "select", options: parts }, { key: "text", label: "글", width: "l" }, { key: "focal", label: "강조", kind: "check", width: "s" }];
          if (s.kind === "open") return [kind, { key: "op", label: "묶음", kind: "select", options: OPS }, { key: "guard", label: "조건", width: "l" }];
          if (s.kind === "else") return [kind, { key: "guard", label: "조건", width: "l" }];
          if (s.kind === "note") return [kind, { key: "where", label: "자리", kind: "select", options: [["over", "위"], ["left of", "왼쪽"], ["right of", "오른쪽"]] }, { key: "id0", label: "참여자", kind: "select", options: parts }, { key: "id1", label: "까지", kind: "select", options: () => [["", "—"], ...parts()] }, { key: "text", label: "글", width: "l" }];
          return [kind];
        },
        get: (s, k) => (k === "line" ? (s.dashed ? 1 : 0) + s.arrow : k === "id0" ? s.ids[0] : k === "id1" ? s.ids[1] || "" : s[k]),
        set: (d, i, k, v) => {
          const s = d.steps[i];
          if (k === "kind") { if (v !== s.kind) d.steps[i] = fresh(v, d); return; }
          if (k === "line") { s.dashed = v[0] === "1"; s.arrow = v.slice(1); return; }
          if (k === "id0") { s.ids = [v, ...(s.ids[1] ? [s.ids[1]] : [])]; return; }
          if (k === "id1") { s.ids = [s.ids[0], ...(v ? [v] : [])]; return; }
          s[k] = v;
        },
        add: (d) => d.steps.push(fresh("msg", d)), del: (d, i) => d.steps.splice(i, 1), move: (d, a, b) => moveIn(d.steps, a, b),
        onRow: (i, tr) => {
          tr.style.setProperty("--dge-depth", String(depthOf[i] || 0));
          tr.classList.add("dge-indent");
          const c = el("input", "dge-pick");
          c.type = "checkbox";
          c.checked = picked.has(i);
          c.setAttribute("aria-label", "묶을 줄로 고르기");
          c.addEventListener("change", () => { if (c.checked) picked.add(i); else picked.delete(i); });
          tr.insertBefore(c, tr.children[1]);
        },
      })),
    ];
  },
  timeline(T) {
    return [section("사건", table(T, {
      id: "events", rows: () => T.model.events, addLabel: "사건 더하기",
      cols: [{ key: "when", label: "날짜", width: "s" }, { key: "name", label: "이름", width: "l" }, { key: "sub", label: "보조 글" }, { key: "section", label: "묶음" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
      get: (r, k) => r[k], set: (d, i, k, v) => { d.events[i][k] = v; if (k === "sub") d.events[i].more = []; },
      add: (d) => { const last = d.events[d.events.length - 1]; d.events.push({ when: last ? last.when : String(new Date().getFullYear()), name: "새 일", sub: "", focal: false, more: [], section: last ? last.section : "" }); },
      del: (d, i) => d.events.splice(i, 1), move: (d, a, b) => moveIn(d.events, a, b),
    }))];
  },
  tree(T, m) {
    const flat = flatTree(m.roots);
    const put = (d, f) => { d.roots = buildTree(f); };
    const box = el("div", "dge-table dge-tree");
    box.dataset.table = "tree";
    flat.forEach((f, i) => {
      const tr = el("div", "dge-tr dge-indent");
      tr.dataset.i = String(i);
      tr.dataset.key = keyOfFlat(flat, i);
      tr.style.setProperty("--dge-depth", String(f.depth));
      const name = input("dge-c-name", f.name, "이름", (v) => T.commit((d) => { const g = flatTree(d.roots); g[i].name = v; put(d, g); }, { panel: false, group: "tree:" + i }));
      name.addEventListener("keydown", (e) => {
        if (e.key === "Tab") {
          e.preventDefault();
          T.commit((d) => { const g = flatTree(d.roots), old = g[i].depth; g[i].depth = Math.max(0, Math.min(3, old + (e.shiftKey ? -1 : 1), i ? g[i - 1].depth + 1 : 0)); const dd = g[i].depth - old; for (let j = i + 1; dd && j < g.length && g[j].depth > old; j++) g[j].depth += dd; put(d, g); }, { panel: true }); // 자손은 부모가 실제로 움직인 만큼만
          T.focusRow("tree", i);
        } else if (e.key === "Enter" && !isImeKeyEvent(e)) {
          e.preventDefault();
          T.commit((d) => { const g = flatTree(d.roots); g.splice(i + 1, 0, { depth: g[i].depth, name: "새 칸", sub: "", focal: false, optional: false }); put(d, g); }, { panel: true });
          T.focusRow("tree", i + 1, true);
        } else if (e.key === "Backspace" && !name.value && flat.length > 1) {
          e.preventDefault();
          T.commit((d) => { const g = flatTree(d.roots); g.splice(i, 1); put(d, g); }, { panel: true });
          T.focusRow("tree", Math.max(0, i - 1));
        }
      });
      const grip = el("span", "dge-grip", "⋮⋮");
      grip.setAttribute("aria-hidden", "true");
      tr.append(grip, name,
        input("dge-c-sub", f.sub, "보조 글", (v) => T.commit((d) => { const g = flatTree(d.roots); g[i].sub = v; put(d, g); }, { panel: false, group: "tree-sub:" + i })),
        check("dge-c-focal", f.focal, "강조", (on) => T.commit((d) => { const g = flatTree(d.roots); g[i].focal = on; put(d, g); })),
        check("dge-c-optional", f.optional, "선택", (on) => T.commit((d) => { const g = flatTree(d.roots); g[i].optional = on; put(d, g); })),
        button("dge-del", "×", "이 칸 지우기", () => T.commit((d) => { const g = flatTree(d.roots); g.splice(i, 1); put(d, g); }, { panel: true })));
      tr.addEventListener("keydown", (e) => {
        if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
          e.preventDefault();
          const to = i + (e.key === "ArrowUp" ? -1 : 1);
          if (to < 0 || to >= flat.length) return;
          T.commit((d) => { const g = flatTree(d.roots); moveIn(g, i, to); put(d, g); }, { panel: true });
          T.focusRow("tree", to);
        }
      });
      grip.addEventListener("pointerdown", (e) => dragRows(e, box, i, (to) => T.commit((d) => { const g = flatTree(d.roots); moveIn(g, i, to); put(d, g); }, { panel: true })));
      box.append(tr);
    });
    box.append(button("dge-addrow", "+ 칸 더하기", "칸 더하기", () => { T.commit((d) => { const g = flatTree(d.roots); g.push({ depth: g.length ? 1 : 0, name: "새 칸", sub: "", focal: false, optional: false }); put(d, g); }, { panel: true }); T.focusRow("tree", flatTree(T.model.roots).length - 1, true); }));
    return [
      field("모양", select("dge-variant", [["tree", "트리"], ["org", "조직도"], ["mindmap", "마인드맵"]], m.variant || "tree", "모양", (v) => T.commit((d) => { d.variant = v; }))),
      section("칸(Tab 아래로·Shift+Tab 위로·Enter 새 칸)", box),
    ];
  },
  layers(T, m) {
    return [
      field("위쪽 설명", input("dge-up", m.up, "위(예: 추상)", (v) => T.commit((d) => { d.up = v; }, { panel: false, group: "up" }))),
      field("아래쪽 설명", input("dge-down", m.down, "아래(예: 구체)", (v) => T.commit((d) => { d.down = v; }, { panel: false, group: "down" }))),
      section("층(위에서 아래로)", table(T, {
        id: "layers", rows: () => T.model.layers, addLabel: "층 더하기",
        cols: [{ key: "tag", label: "태그", width: "s" }, { key: "name", label: "이름", width: "l" }, { key: "note", label: "설명" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.layers[i][k] = v; },
        add: (d) => { if (d.layers.length < 12) d.layers.push({ tag: "L" + (d.layers.length + 1), name: "새 층", note: "", focal: false }); },
        del: (d, i) => d.layers.splice(i, 1), move: (d, a, b) => moveIn(d.layers, a, b),
      })),
    ];
  },
  quadrant(T, m) {
    const ax = (k, i, label) => input("dge-ax-" + k + i, m[k][i], label, (v) => T.commit((d) => { d[k][i] = v; }, { panel: false, group: "ax" + k + i }));
    const q = (i, label) => input("dge-q" + (i + 1), m.names[i], label, (v) => T.commit((d) => { d.names[i] = v; }, { panel: false, group: "q" + i }));
    const clamp = (n) => Math.max(0, Math.min(1, n));
    return [
      section("축", el("div", "dge-grid2"), ),
      field("가로 축 왼쪽", ax("x", 0, "왼쪽 끝")), field("가로 축 오른쪽", ax("x", 1, "오른쪽 끝")),
      field("세로 축 아래", ax("y", 0, "아래 끝")), field("세로 축 위", ax("y", 1, "위 끝")),
      section("칸 이름", el("div", "dge-grid2")),
      field("오른쪽 위(1)", q(0, "오른쪽 위")), field("왼쪽 위(2)", q(1, "왼쪽 위")), field("왼쪽 아래(3)", q(2, "왼쪽 아래")), field("오른쪽 아래(4)", q(3, "오른쪽 아래")),
      section("점(미리보기에서 끌어 옮기기)", table(T, {
        id: "points", rows: () => T.model.points, addLabel: "점 더하기",
        cols: [{ key: "name", label: "이름", width: "l" }, { key: "x", label: "가로 0~1", kind: "num", step: "0.05", clamp, width: "s" }, { key: "y", label: "세로 0~1", kind: "num", step: "0.05", clamp, width: "s" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.points[i][k] = v; },
        add: (d) => d.points.push({ name: newName("새 점", d.points.map((p) => p.name)), x: 0.5 + 0.1 * ((d.points.length % 4) - 1.5), y: 0.4, focal: false }),
        del: (d, i) => d.points.splice(i, 1), move: (d, a, b) => moveIn(d.points, a, b),
        onRow: (i, tr) => { tr.dataset.key = "p" + i; },
      })),
    ];
  },
  swimlane(T) {
    const steps = () => T.model.steps.map((s) => [s.id, s.name]);
    const laneText = (d, li) => d.steps.filter((s) => s.lane === li).map((s) => s.name + (s.sub ? " | " + s.sub : "") + (s.optional ? " ?" : "") + (s.focal ? " !" : "")).join(", ");
    return [
      section("줄(쉼표로 단계 나눔, '이름 | 보조 !')", table(T, {
        id: "lanes", rows: () => T.model.lanes, addLabel: "줄 더하기",
        cols: [{ key: "name", label: "줄 이름", width: "s" }, { key: "steps", label: "단계", width: "l" }],
        get: (r, k, i) => (k === "name" ? r.name : laneText(T.model, i)),
        set: (d, i, k, v) => {
          if (k === "name") { d.lanes[i].name = v; return; }
          const olds = d.steps.filter((s) => s.lane === i);
          const items = v.split(",").map((x) => labelOf(x.trim())).filter((x) => x.name);
          const news = items.map((it) => ({ id: cleanName(it.name), name: cleanName(it.name), sub: it.sub, focal: it.focal, optional: it.optional, lane: i }));
          if (olds.length === news.length) olds.forEach((o, j) => { for (const e of d.edges) { if (e.from === o.id) e.from = news[j].id; if (e.to === o.id) e.to = news[j].id; } });
          const keep = new Set(news.map((s) => s.id));
          d.steps = [...d.steps.filter((s) => s.lane !== i && !keep.has(s.id)), ...news];
        },
        add: (d) => { d.lanes.push({ name: "줄 " + (d.lanes.length + 1) }); },
        del: (d, i) => { const gone = new Set(d.steps.filter((s) => s.lane === i).map((s) => s.id)); d.lanes.splice(i, 1); d.steps = d.steps.filter((s) => s.lane !== i).map((s) => ({ ...s, lane: s.lane > i ? s.lane - 1 : s.lane })); d.edges = d.edges.filter((e) => !gone.has(e.from) && !gone.has(e.to)); },
        move: (d, a, b) => { const order = d.lanes.map((_, j) => j); moveIn(order, a, b); moveIn(d.lanes, a, b); d.steps.forEach((s) => { s.lane = order.indexOf(s.lane); }); },
      })),
      section("연결", table(T, {
        id: "edges", rows: () => T.model.edges, addLabel: "연결 더하기",
        cols: [{ key: "from", label: "시작", kind: "select", options: steps }, { key: "to", label: "끝", kind: "select", options: steps }, { key: "label", label: "글" }, { key: "kind", label: "선", kind: "select", options: KIND_OPTS }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.edges[i][k] = v; },
        add: (d) => { const s = d.steps; if (s.length > 1) d.edges.push({ from: s[0].id, to: s[1].id, label: "", kind: "solid", arrow: "arrow" }); },
        del: (d, i) => d.edges.splice(i, 1), move: (d, a, b) => moveIn(d.edges, a, b),
        onRow: (i, tr) => { tr.dataset.ei = String(i); },
      })),
    ];
  },
  er(T, m) {
    const ents = () => T.model.entities.map((e) => [e.id, e.name]);
    const cur = Math.min(T.ui.erSel || 0, Math.max(0, m.entities.length - 1));
    const KEYS = [["", "—"], ["PK", "PK"], ["FK", "FK"], ["UK", "UK"], ["PK,FK", "PK,FK"], ["FK,UK", "FK,UK"]];
    const out = [section("표", table(T, {
      id: "entities", rows: () => T.model.entities, addLabel: "표 더하기",
      cols: [{ key: "id", label: "id", kind: "static", width: "s" }, { key: "name", label: "이름", width: "l" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
      get: (r, k) => r[k], set: (d, i, k, v) => { d.entities[i][k] = v; },
      add: (d) => { ADAPT.er.add(d, null); T.ui.erSel = d.entities.length - 1; }, del: (d, i) => ADAPT.er.del(d, d.entities[i].id), move: (d, a, b) => moveIn(d.entities, a, b),
      onRow: (i, tr, r) => { tr.dataset.key = r.id; tr.classList.toggle("is-cur", i === cur); tr.addEventListener("focusin", () => { if (T.ui.erSel !== i) { T.ui.erSel = i; T.renderFields(); } }); },
    }))];
    const fieldsBox = el("div", "dge-er-fields");
    T.renderFields = () => {
      const k = Math.min(T.ui.erSel || 0, T.model.entities.length - 1);
      fieldsBox.replaceChildren();
      document.querySelectorAll(".dge-table[data-table=entities] .dge-tr[data-i]").forEach((r) => r.classList.toggle("is-cur", Number(r.dataset.i) === k));
      if (k < 0) return;
      fieldsBox.append(section(`칸 — ${T.model.entities[k].name}`, table(T, {
        id: "fields", rows: () => T.model.entities[k].fields, addLabel: "칸 더하기",
        cols: [{ key: "type", label: "형", width: "s" }, { key: "name", label: "이름", width: "l" }, { key: "keys", label: "키", kind: "select", options: KEYS, width: "s" }, { key: "note", label: "메모" }],
        get: (r, key) => (key === "keys" ? r.keys.join(",") : r[key]),
        set: (d, i, key, v) => { const f = d.entities[k].fields[i]; if (key === "keys") f.keys = v ? v.split(",") : []; else if (key === "type") f.type = String(v).replace(/[^\w\p{L}()[\],.-]/gu, "") || "string"; else if (key === "name") f.name = String(v).replace(/[^\p{L}\p{N}_*-]/gu, "_") || "col"; else f[key] = String(v).replace(/"/g, "'"); },
        add: (d) => d.entities[k].fields.push({ type: "string", name: "col" + (d.entities[k].fields.length + 1), keys: [], note: "" }),
        del: (d, i) => d.entities[k].fields.splice(i, 1), move: (d, a, b) => moveIn(d.entities[k].fields, a, b),
      })));
    };
    T.renderFields();
    out.push(fieldsBox);
    out.push(section("관계", table(T, {
      id: "edges", rows: () => T.model.rels, addLabel: "관계 더하기",
      cols: [{ key: "from", label: "A", kind: "select", options: ents }, { key: "ca", label: "A 쪽 수", kind: "select", options: CARDS.map((c) => [c, c]), width: "s" }, { key: "to", label: "B", kind: "select", options: ents }, { key: "cb", label: "B 쪽 수", kind: "select", options: CARDS.map((c) => [c, c]), width: "s" }, { key: "label", label: "글" }, { key: "dashed", label: "점선", kind: "check", width: "s" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
      get: (r, k) => r[k], set: (d, i, k, v) => { d.rels[i][k] = v; },
      add: (d) => { const e = d.entities; if (e.length) d.rels.push({ from: e[0].id, to: e[e.length - 1].id, ca: "1", cb: "N", label: "", dashed: false, focal: false }); },
      del: (d, i) => d.rels.splice(i, 1), move: (d, a, b) => moveIn(d.rels, a, b),
      onRow: (i, tr) => { tr.dataset.ei = String(i); },
    })));
    return out;
  },
  pie(T, m) {
    return [
      check("dge-showdata", m.showData, "값 보이기", (on) => T.commit((d) => { d.showData = on; })),
      section("조각", table(T, {
        id: "slices", rows: () => T.model.slices, addLabel: "조각 더하기",
        cols: [{ key: "label", label: "이름", width: "l" }, { key: "value", label: "값(0보다 큼)", kind: "num", clamp: (n) => Math.max(0.0001, n), width: "s" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.slices[i][k] = v; },
        add: (d) => d.slices.push({ label: newName("새 조각", d.slices.map((s) => s.label)), value: 10, focal: false }),
        del: (d, i) => d.slices.splice(i, 1), move: (d, a, b) => moveIn(d.slices, a, b),
      })),
    ];
  },
  bar(T, m) {
    return [
      field("세로 축 이름", input("dge-ylabel", m.yLabel, "세로 축 이름", (v) => T.commit((d) => { d.yLabel = v; }, { panel: false, group: "y" }))),
      field("단위", input("dge-unit", m.unit, "단위", (v) => T.commit((d) => { d.unit = v; }, { panel: false, group: "unit" }))),
      section("막대", table(T, {
        id: "bars", rows: () => T.model.bars, addLabel: "막대 더하기",
        cols: [{ key: "label", label: "이름", width: "l" }, { key: "value", label: "값", kind: "num", width: "s" }, { key: "focal", label: "강조", kind: "check", width: "s" }],
        get: (r, k) => r[k], set: (d, i, k, v) => { d.bars[i][k] = v; },
        add: (d) => d.bars.push({ label: newName("새 막대", d.bars.map((b) => b.label)), value: 10, focal: false }),
        del: (d, i) => d.bars.splice(i, 1), move: (d, a, b) => moveIn(d.bars, a, b),
      })),
    ];
  },
};
function keyOfFlat(flat, i) {
  const path = [];
  const count = [];
  for (let j = 0; j <= i; j++) {
    const d = Math.min(flat[j].depth, path.length);
    path.length = d;
    count.length = d + 1;
    count[d] = count[d] === undefined ? 0 : count[d] + 1;
    path.push(count[d]);
    for (let k = d + 1; k < count.length; k++) count[k] = undefined;
  }
  return path.join(".");
}
function dragRows(e, box, i, done) {
  e.preventDefault();
  const all = [...box.querySelectorAll(".dge-tr[data-i]")];
  let to = i;
  const mv = (ev) => {
    to = all.length - 1;
    for (let j = 0; j < all.length; j++) { const b = all[j].getBoundingClientRect(); if (ev.clientY < b.top + b.height / 2) { to = j > i ? j - 1 : j; break; } }
    all.forEach((r, j) => r.classList.toggle("is-drop", j === to && to !== i));
  };
  const up = () => { window.removeEventListener("pointermove", mv); window.removeEventListener("pointerup", up); all.forEach((r) => r.classList.remove("is-drop")); if (to !== i) done(to); };
  window.addEventListener("pointermove", mv);
  window.addEventListener("pointerup", up);
}

// ---------- 창 ----------
/**
 * 도식 고치기 창을 연다.
 * opts: { source, onSave(text) — 바뀐 게 있을 때만 닫을 때 한 번, onClose(changed) }
 * 돌려줌: {close(), el} — 다룰 수 없는 글이면 null
 */
export function openDiagramEditor(opts) {
  let model = editableModel(opts.source || "");
  if (!model) return null;
  const start = serializeDiagram(model);
  const hist = [start];
  let hi = 0, lastGroup = null, lastT = 0;
  let sel = null; // {node:key} | {edge:i}
  const prevFocus = document.activeElement;

  const ov = el("div", "overlay dge-overlay");
  const box = el("div", "dge");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", "도식 고치기");
  box.tabIndex = -1;
  const title = input("dge-title", model.title, "제목", (v) => T.commit((d) => { d.title = v; }, { panel: false, group: "title" }));
  const kind = select("dge-kind", KIND_OPTS_ALL(), model.type, "종류", (v) => T.commit((d) => convertKind(d, v), { panel: true }));
  const undoB = button("dge-undo", "↶", "되돌리기(Ctrl+Z)", () => undo(-1));
  const redoB = button("dge-redo", "↷", "다시(Ctrl+Y)", () => undo(1));
  const head = el("div", "dge-head");
  head.append(el("span", "dge-h", "도식 고치기"), title, kind, undoB, redoB, button("dge-close", "닫기", "닫고 저장(Esc)", () => close()));
  const stage = el("div", "dge-stage");
  const canvas = el("div", "dge-canvas");
  stage.append(canvas);
  const panel = el("div", "dge-panel");
  const main = el("div", "dge-main");
  main.append(stage, panel);
  const notes = el("div", "dge-notes");
  const foot = el("div", "dge-foot");
  foot.append(el("span", null, "노드 눌러 고르기 · 더블클릭 이름 · + 새 노드 · 가장자리 점을 끌어 연결 · Delete 지우기 · Ctrl+Z 되돌리기 · Esc 닫고 저장"), notes);
  box.append(head, main, foot);
  ov.append(box);

  const T = {
    get model() { return model; },
    ui: {},
    commit(mut, o = {}) {
      const r = mut(model);
      if (r && typeof r === "object" && r.type) model = r;
      const t = serializeDiagram(model);
      model = parseDiagram(t);
      if (t !== hist[hi]) {
        const now = Date.now();
        if (o.group && o.group === lastGroup && hi === hist.length - 1 && hi > 0 && now - lastT < 1500) hist[hi] = t;
        else { hist.length = hi + 1; hist.push(t); hi++; }
        lastGroup = o.group || null;
        lastT = now;
      }
      if (o.panel !== false) renderPanel();
      renderPreview();
    },
    focusRow(tableId, i, select) {
      const r = panel.querySelector(`.dge-table[data-table="${tableId}"] .dge-tr[data-i="${i}"]`);
      const f = r && r.querySelector("input:not([type=checkbox]), select");
      if (f) { f.focus(); if (select && f.select) f.select(); }
    },
  };

  function undo(dir) {
    const to = hi + dir;
    if (to < 0 || to >= hist.length) return;
    hi = to;
    lastGroup = null;
    model = parseDiagram(hist[hi]);
    renderPanel();
    renderPreview();
  }

  const A = () => ADAPT[model.type] || null;
  function renderPanel() {
    title.value = model.title || "";
    kind.value = model.type;
    const f = PANELS[model.type];
    panel.replaceChildren(...(f ? f(T, model) : []));
    undoB.disabled = hi <= 0;
    redoB.disabled = hi >= hist.length - 1;
    markPanel();
  }
  function markPanel() {
    panel.querySelectorAll(".dge-tr.is-sel").forEach((r) => r.classList.remove("is-sel"));
    if (!sel) return;
    const q = sel.node !== undefined ? `.dge-tr[data-key="${CSS.escape(String(sel.node))}"]` : `.dge-table[data-table="edges"] .dge-tr[data-ei="${sel.edge}"]`;
    panel.querySelectorAll(q).forEach((r) => r.classList.add("is-sel"));
  }

  let drawn = null;
  function renderPreview() {
    undoB.disabled = hi <= 0;
    redoB.disabled = hi >= hist.length - 1;
    const m = clone(model);
    if (m.type === "tree") keyTree(m.roots);
    // 글을 치는 중인 노드·연결 막대는 떼지 않는다 — 떼면 입력칸이 바뀌어 초점·한글 조합이 끊긴다
    const a = document.activeElement;
    const keep = a && a.tagName === "INPUT" ? [...canvas.children].find((b) => b !== a && b.contains(a) && /\bdge-(node|edge)bar\b/.test(b.className)) || null : null;
    for (const n of [...canvas.children]) if (n !== keep) n.remove();
    let L = null;
    try { L = layoutDiagram(m); } catch { L = null; }
    notes.textContent = (m.notes || []).filter((n) => !/^읽지 못한/.test(n)).slice(0, 2).join(" · ");
    if (!L) { drawn = null; keep?.remove(); canvas.append(el("div", "dge-empty", "그릴 내용이 없어요 — 오른쪽에서 더해 보세요")); return; }
    const svg = drawDiagram(document, m, L);
    // 연결선 고르기 쉽게: 굵은 투명 선을 위에 겹친다
    for (const p of [...svg.querySelectorAll("path[data-ei]")]) {
      const h = p.cloneNode(false);
      h.removeAttribute("marker-end");
      h.removeAttribute("marker-start");
      h.setAttribute("class", "dge-hit");
      svg.append(h);
    }
    canvas.append(svg);
    drawn = { svg, L };
    if (sel && sel.node !== undefined && !(A() && A().node(model, sel.node))) sel = null;
    if (sel && sel.edge !== undefined && !(A() && A().edges && A().edges.list(model)[sel.edge])) sel = null;
    if (sel && sel.node !== undefined) svg.querySelectorAll(`[data-nid="${CSS.escape(String(sel.node))}"]`).forEach((g) => g.classList.add("is-sel"));
    if (sel && sel.edge !== undefined) svg.querySelectorAll(`path[data-ei="${sel.edge}"]:not(.dge-hit)`).forEach((g) => g.classList.add("is-sel"));
    if (controls(keep) !== keep) keep?.remove();
    markPanel();
  }
  const relRect = (node) => { const a = node.getBoundingClientRect(), c = canvas.getBoundingClientRect(); return { x: a.left - c.left, y: a.top - c.top, w: a.width, h: a.height }; };
  const place = (e, x, y) => { e.style.left = Math.round(x) + "px"; e.style.top = Math.round(y) + "px"; };
  /** keep: 남겨 둔 입력 중 막대 — 같은 종류면 새 막대 대신 그것을 자리만 옮겨 쓴다. 돌려줌: 붙인 막대 */
  function controls(keep) {
    if (!drawn || !sel) return;
    const ad = A();
    const mount = (bar, x, y) => { if (keep && keep.className === bar.className) bar = keep; else canvas.append(bar); place(bar, x, y); return bar; };
    if (sel.node !== undefined) {
      const g = drawn.svg.querySelector(`[data-nid="${CSS.escape(String(sel.node))}"]`);
      const n = ad && ad.node(model, sel.node);
      if (!g || !n) return;
      const r = relRect(g);
      if (ad.add) { const b = button("dge-add", "+", "이어진 새 노드", () => { let k; T.commit((d) => { k = ad.add(d, sel.node); }); sel = { node: k }; renderPreview(); renderPanel(); }); place(b, r.x + r.w + 6, r.y + r.h / 2 - 11); canvas.append(b); }
      if (ad.connect) {
        for (const [px, py, side] of [[r.x + r.w / 2, r.y, "n"], [r.x + r.w, r.y + r.h / 2, "e"], [r.x + r.w / 2, r.y + r.h, "s"], [r.x, r.y + r.h / 2, "w"]]) {
          const p = el("span", "dge-port dge-port-" + side);
          p.title = "끌어 다른 노드에 놓으면 연결";
          place(p, px - 5, py - 5);
          p.addEventListener("pointerdown", (e) => startConnect(e, sel.node, px, py));
          canvas.append(p);
        }
      }
      const bar = el("div", "dge-nodebar");
      bar.append(button("dge-t-focal" + (n.focal ? " is-on" : ""), "강조 !", "강조(!)", () => T.commit((d) => { const x = ad.node(d, sel.node); if (x) x.focal = !x.focal; })));
      if (ad.opt) bar.append(button("dge-t-opt" + (n.optional ? " is-on" : ""), "선택 ?", "선택(점선, ?)", () => T.commit((d) => { const x = ad.node(d, sel.node); if (x) x.optional = !x.optional; })));
      if (ad.sub) { const s = input("dge-t-sub", n.sub, "보조 글", (v) => T.commit((d) => { const x = ad.node(d, sel.node); if (x) x.sub = v; }, { panel: true, group: "sub:" + sel.node })); bar.append(s); }
      if (ad.del) bar.append(button("dge-t-del", "지우기", "지우기(Delete)", () => removeSel()));
      return mount(bar, r.x, Math.max(0, r.y - 36));
    } else if (sel.edge !== undefined && ad && ad.edges) {
      const e = ad.edges.list(model)[sel.edge];
      const p = drawn.svg.querySelector(`path[data-ei="${sel.edge}"]:not(.dge-hit)`);
      if (!e || !p) return;
      const r = relRect(p);
      const bar = el("div", "dge-edgebar");
      const lab = input("dge-edge-label", e.label, "연결 글", (v) => T.commit((d) => { const x = ad.edges.list(d)[sel.edge]; if (x) x.label = v; }, { panel: true, group: "elabel:" + sel.edge }));
      bar.append(lab, select("dge-edge-kind", KIND_OPTS, ad.edges.kind(e), "선 모양", (v) => T.commit((d) => { const x = ad.edges.list(d)[sel.edge]; if (x) ad.edges.setKind(x, v); })), button("dge-t-del", "지우기", "연결 지우기(Delete)", () => removeSel()));
      return mount(bar, r.x + r.w / 2 - 100, r.y + r.h / 2 + 10);
    }
  }
  function svgPoint(cx, cy) {
    const m = drawn.svg.getScreenCTM();
    if (!m) return { x: 0, y: 0 };
    const p = new DOMPoint(cx, cy).matrixTransform(m.inverse());
    return { x: p.x, y: p.y };
  }
  function startConnect(e, from, px, py) {
    e.preventDefault();
    e.stopPropagation();
    const c = canvas.getBoundingClientRect();
    const a = svgPoint(c.left + px, c.top + py);
    const line = document.createElementNS("http://www.w3.org/2000/svg", "line");
    line.setAttribute("class", "dge-temp");
    line.setAttribute("x1", String(a.x)); line.setAttribute("y1", String(a.y)); line.setAttribute("x2", String(a.x)); line.setAttribute("y2", String(a.y));
    drawn.svg.append(line);
    const mv = (ev) => { const b = svgPoint(ev.clientX, ev.clientY); line.setAttribute("x2", String(b.x)); line.setAttribute("y2", String(b.y)); };
    const up = (ev) => {
      window.removeEventListener("pointermove", mv);
      window.removeEventListener("pointerup", up);
      line.remove();
      const t = document.elementFromPoint(ev.clientX, ev.clientY);
      const g = t && t.closest && t.closest("[data-nid]");
      const ad = A();
      if (g && drawn.svg.contains(g) && g.dataset.nid !== String(from)) {
        let ok = false;
        T.commit((d) => { ok = ad.connect(d, String(from), g.dataset.nid); });
        if (ok) { const n = ad.edges ? ad.edges.list(model).length - 1 : -1; sel = n >= 0 ? { edge: n } : { node: g.dataset.nid }; renderPreview(); markPanel(); }
      } else if (!g && ad.add && Math.hypot(ev.clientX - (c.left + px), ev.clientY - (c.top + py)) > 24) {
        let k;
        T.commit((d) => { k = ad.add(d, String(from)); });
        sel = { node: k };
        renderPreview();
      }
    };
    window.addEventListener("pointermove", mv);
    window.addEventListener("pointerup", up);
  }
  function removeSel() {
    const ad = A();
    if (!sel || !ad) return;
    if (sel.node !== undefined && ad.del) { const k = sel.node; sel = null; T.commit((d) => { ad.del(d, k); }); }
    else if (sel.edge !== undefined && ad.edges) { const i = sel.edge; sel = null; T.commit((d) => { ad.edges.del(d, i); }); }
  }
  function rename(key) {
    const ad = A();
    const g = drawn && drawn.svg.querySelector(`[data-nid="${CSS.escape(String(key))}"]`);
    const n = ad && ad.node(model, key);
    if (!g || !n || !ad.setName) return;
    const r = relRect(g);
    const inp = input("dge-rename", ad.name(n), "이름");
    const shown = inp.value; // 입력칸이 정리한 값(한 줄 칸은 줄바꿈을 지움) 기준 — 고치지 않고 떠나면 쓰지 않게
    place(inp, r.x, r.y + r.h / 2 - 14);
    inp.style.width = Math.max(120, Math.round(r.w)) + "px";
    let done = false;
    const finish = (ok) => {
      if (done) return;
      done = true;
      const v = inp.value;
      inp.remove();
      if (ok && v !== shown) T.commit((d) => { ad.setName(d, key, v); });
      box.focus();
    };
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); e.stopPropagation(); finish(true); }
      else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); finish(false); }
    });
    inp.addEventListener("blur", () => finish(true));
    canvas.append(inp);
    inp.focus();
    inp.select();
  }

  // 미리보기 누르기·더블클릭·점 끌기
  canvas.addEventListener("click", (e) => {
    if (e.target.closest(".dge-nodebar, .dge-edgebar, .dge-add, .dge-port, .dge-rename")) return;
    const g = e.target.closest("[data-nid]");
    const h = e.target.closest("[data-ei]");
    const ad = A();
    if (g && ad && ad.node(model, g.dataset.nid)) sel = { node: g.dataset.nid };
    else if (h && ad && ad.edges) sel = { edge: Number(h.dataset.ei) };
    else sel = null;
    renderPreview();
    box.focus();
  });
  canvas.addEventListener("dblclick", (e) => {
    e.preventDefault();
    e.stopPropagation();
    const g = e.target.closest("[data-nid]");
    if (g) { sel = { node: g.dataset.nid }; renderPreview(); rename(g.dataset.nid); return; }
    const h = e.target.closest("[data-ei]");
    if (h && A() && A().edges) { sel = { edge: Number(h.dataset.ei) }; renderPreview(); canvas.querySelector(".dge-edge-label")?.focus(); }
  });
  canvas.addEventListener("pointerdown", (e) => {
    const ad = A();
    const g = e.target.closest && e.target.closest("circle[data-nid]");
    if (!g || !ad || !ad.drag || !drawn || !drawn.L.frame) return;
    e.preventDefault();
    const key = g.dataset.nid;
    const i = Number(key.slice(1));
    const F = drawn.L.frame;
    let moved = false;
    const at = (ev) => { const p = svgPoint(ev.clientX, ev.clientY); return { x: Math.round(Math.max(0, Math.min(1, (p.x - F.x) / F.s)) * 100) / 100, y: Math.round(Math.max(0, Math.min(1, 1 - (p.y - F.y) / F.s)) * 100) / 100 }; };
    const mv = (ev) => { const q = at(ev); const p = model.points[i]; if (!p || (p.x === q.x && p.y === q.y)) return; moved = true; T.commit((d) => { Object.assign(d.points[i], q); }, { panel: false, group: "drag:" + i + ":" + e.timeStamp }); sel = { node: key }; };
    const up = () => { window.removeEventListener("pointermove", mv); window.removeEventListener("pointerup", up); if (moved) renderPanel(); };
    window.addEventListener("pointermove", mv);
    window.addEventListener("pointerup", up);
  });

  // 키: 창 안에서만(앱 단축키로 새지 않게)
  ov.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (isImeKeyEvent(e)) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (e.key === "Escape") { e.preventDefault(); close(); return; }
    if (mod && !e.altKey && (k === "z" || k === "y")) { e.preventDefault(); undo(k === "y" || e.shiftKey ? 1 : -1); return; }
    if ((e.key === "Delete" || e.key === "Backspace") && !isField(e.target) && sel) { e.preventDefault(); removeSel(); }
  });
  ov.addEventListener("mousedown", (e) => { if (e.target === ov) close(); });

  let closed = false;
  function close() {
    if (closed) return;
    closed = true;
    const text = hist[hi];
    const changed = text !== start;
    if (liveEd === close) liveEd = null;
    ov.remove();
    if (changed && opts.onSave) opts.onSave(text);
    if (opts.onClose) opts.onClose(changed);
    if (prevFocus && prevFocus.isConnected && prevFocus.focus) prevFocus.focus();
  }

  liveEd = close;
  document.body.append(ov);
  renderPanel();
  renderPreview();
  box.focus();
  return { el: ov, close, get text() { return hist[hi]; } };
}

// ---------- 편집기 펜스 잇기 ----------
const FENCE_OPEN = /^( {0,3})(`{3,}|~{3,})[ \t]*diagram\b/;
/** CodeMirror view 의 pos 줄(또는 그 위)에서 시작하는 ```diagram 펜스 범위 {open, bodyFrom, bodyTo, source} */
export function findDiagramFence(view, pos) {
  const doc = view.state.doc;
  let ln = doc.lineAt(Math.max(0, Math.min(pos, doc.length)));
  for (let n = ln.number; n >= 1; n--) { const l = doc.line(n); if (FENCE_OPEN.test(l.text)) { ln = l; break; } if (n === 1) return null; }
  const m = FENCE_OPEN.exec(ln.text);
  if (!m) return null;
  const fence = m[2];
  const close = new RegExp("^ {0,3}" + (fence[0] === "`" ? "`" : "~") + "{" + fence.length + ",}[ \\t]*$");
  for (let n = ln.number + 1; n <= doc.lines; n++) {
    const l = doc.line(n);
    if (close.test(l.text)) {
      const bodyFrom = ln.number + 1 === n ? l.from : doc.line(ln.number + 1).from;
      const bodyTo = ln.number + 1 === n ? l.from : doc.line(n - 1).to;
      return { open: ln.from, bodyFrom, bodyTo, source: doc.sliceString(bodyFrom, bodyTo), empty: ln.number + 1 === n };
    }
  }
  return null;
}

// 고치는 펜스 여는 줄의 한 자리(open+1)를 문서 변경에 따라 옮긴다. 그 자리가 지워지면 null(창은 한 번에 하나)
const trackFence = StateEffect.define();
const fenceAt = StateField.define({
  create: () => null,
  update: (p, tr) => {
    for (const e of tr.effects) if (e.is(trackFence)) return e.value;
    return p == null || !tr.docChanged ? p : tr.changes.mapPos(p, 1, 1); // 셋째 인자 1 = MapMode.TrackDel(번들이 MapMode 를 내보내지 않음)
  },
});

/** 편집기의 ```diagram 펜스를 고치기 창으로 연다. 닫을 때 바뀌었으면 펜스 안 글만 바꾼다 */
export function editDiagramFence(view, pos) {
  const f = findDiagramFence(view, pos);
  if (!f) return null;
  if (view.state.field(fenceAt, false) === undefined) view.dispatch({ effects: StateEffect.appendConfig.of(fenceAt) });
  view.dispatch({ effects: trackFence.of(f.open + 1) });
  return openDiagramEditor({
    source: f.source,
    onSave: (text) => {
      // 창이 열린 사이 문서가 바뀌었으면(동기화 등) 옮겨 둔 자리로만 찾는다 — 펜스가 지워졌거나 안 글이 바뀌었으면 쓰지 않는다
      // 못 쓰면 조용히 버리지 않고 알린다(R0748 결함 찾기 1회차 — 창이 열린 채 노트가 바뀌어 편집기가 부서진 뒤의 저장이 흔적 없이 사라지던 것)
      // 알림은 앱(app.js)이 이 이벤트를 듣고 띄운다 — 이 모듈은 화면 부품(ui.js)을 끌어오지 않는다(node 시험이 이 아래 글만 떼어 돌린다)
      const lost = () => { try { document.dispatchEvent(new CustomEvent("diagram-save-lost")); } catch { /* 화면 밖(시험) */ } };
      if (!view.dom.isConnected) { lost(); return; }
      const p = view.state.field(fenceAt, false);
      const g = p == null ? null : findDiagramFence(view, p);
      if (!g || g.open !== view.state.doc.lineAt(p).from || g.source !== f.source) { lost(); return; }
      view.dispatch({ changes: { from: g.bodyFrom, to: g.bodyTo, insert: g.empty ? text + "\n" : text }, userEvent: "input.diagram" });
    },
    onClose: () => { if (view.dom.isConnected) view.focus(); },
  });
}
