// 캔버스 보기(JSON Canvas 1.0): 끝없는 판, 옮기기·크기 바꾸기·잇기·색·지우기·되돌리기.
// 링크 카드는 주소 글만 보여 주고 그 페이지를 불러오지 않는다.
import { isImeKeyEvent } from "./ime.js";
import { parseCanvas, serializeCanvas, newId, anchor, nearestSide, autoSides, removeNodes, nodesInGroup, bounds } from "./jsoncanvas.js";
import { h, icon, askText, toast, contextMenu } from "./ui.js";
import { canvasMenuItems } from "./ctxmenu.js";
import { foldLine } from "./ui/foldline.js";

const SVG_NS = "http://www.w3.org/2000/svg";
const MIN_W = 120, MIN_H = 60;

function svg(tag, attrs) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  return el;
}
const NORMAL = { top: [0, -1], bottom: [0, 1], left: [-1, 0], right: [1, 0] };

export class CanvasView {
  /**
   * opts: {text, onChange(text), readNote(path) → Promise<text>, render(text, path) → html, onOpenFile(path),
   *        pickFile() → Promise<path|null>, onOpenHere(path)(우클릭 '열기' — 없으면 onOpenFile)}
   */
  constructor(container, opts) {
    this.opts = opts;
    this.doc = parseCanvas(opts.text);
    this.undoStack = [];
    this.redoStack = [];
    this.sel = new Set();
    this.selEdge = null;
    this.view = { x: 40, y: 40, k: 1 };
    this.editing = null;
    this.root = h("div", { class: "cv", tabindex: "0", "aria-label": "캔버스. 빈 곳을 두 번 누르면 글 카드가 생겨요." });
    this.world = h("div", { class: "cv-world" });
    this.edgesSvg = svg("svg", { class: "cv-edges", width: "1", height: "1" });
    this.world.append(this.edgesSvg);
    this.root.append(this.toolbar(), this.world);
    container.append(this.root);
    this.bind();
    requestAnimationFrame(() => this.fit());
    this.render();
  }

  // ---------- 바꾸기·되돌리기 ----------
  snapshot() { return JSON.stringify(this.doc); }
  mutate(fn) {
    this.undoStack.push(this.snapshot());
    if (this.undoStack.length > 100) this.undoStack.shift();
    this.redoStack = [];
    fn();
    this.save();
    this.render();
  }
  undo() {
    if (!this.undoStack.length) return;
    this.redoStack.push(this.snapshot());
    this.doc = JSON.parse(this.undoStack.pop());
    this.sel.clear(); this.selEdge = null;
    this.save(); this.render();
  }
  redo() {
    if (!this.redoStack.length) return;
    this.undoStack.push(this.snapshot());
    this.doc = JSON.parse(this.redoStack.pop());
    this.save(); this.render();
  }
  save() { this.opts.onChange(serializeCanvas(this.doc)); }
  /** 바깥에서 파일이 바뀌었을 때 */
  setText(text) {
    try {
      const next = parseCanvas(text);
      // 내용이 실제로 바뀌면 옛 되돌리기 판은 바깥 변경을 지우므로 버린다(자기 저장 메아리는 그대로)
      // 끄는 중인 조작도 버린다 — 끝날 때 옛 스냅샷을 이력에 넣으면 되돌리기가 바깥 변경을 지운다
      if (serializeCanvas(next) !== serializeCanvas(this.doc)) { this.undoStack = []; this.redoStack = []; this.cancelAct?.(); }
      this.doc = next; this.render();
    } catch (e) { toast("캔버스 파일을 읽지 못했어요: " + e.message, "err"); }
  }

  node(id) { return this.doc.nodes.find((n) => n.id === id); }

  // ---------- 도구 줄 ----------
  toolbar() {
    const add = (label, ic, fn) => h("button", { type: "button", class: "btn small", on: { click: fn } }, icon(ic), label);
    const colors = h("div", { class: "cv-colors", role: "group", "aria-label": "색" },
      ...[0, 1, 2, 3, 4, 5, 6].map((c) => h("button", { type: "button", class: "sw" + c, title: c ? `색 ${c}` : "색 없음", "aria-label": c ? `색 ${c}` : "색 없음",
        on: { click: () => this.setColor(c ? String(c) : null) } })));
    const kids = [
      add("글 카드", "plus", () => this.addNode("text")),
      add("노트 카드", "note", async () => { const p = await this.opts.pickFile(); if (p) this.addNode("file", { file: p }); }),
      add("링크 카드", "link", async () => {
        const u = await askText("링크 카드", "주소(https://…)", "https://");
        if (u && /^https?:\/\/\S+$/i.test(u.trim())) this.addNode("link", { url: u.trim() });
        else if (u) toast("http 나 https 로 시작하는 주소만 넣을 수 있어요.", "warn");
      }),
      add("그룹", "canvas", () => this.addNode("group", { label: "그룹" })),
      colors,
      h("button", { type: "button", class: "btn small", title: "지우기(Delete)", on: { click: () => this.deleteSelection() } }, icon("trash"), "지우기"),
      h("button", { type: "button", class: "btn small", title: "되돌리기(Ctrl+Z)", on: { click: () => this.undo() } }, icon("undo"), "되돌리기"),
      h("button", { type: "button", class: "btn small", on: { click: () => this.fit() } }, "전체 보기")];
    const [, note, link, group, , del, undo, fit] = kids;
    return foldLine(h("div", { class: "cv-toolbar" }, ...kids), [fit, undo, del, colors, group, link, note], "캔버스 도구 더 보기");
  }

  centerWorld() {
    const r = this.root.getBoundingClientRect();
    return this.toWorld(r.left + r.width / 2, r.top + r.height / 2);
  }

  addNode(type, extra = {}, at = null) {
    const size = { text: [260, 140], file: [400, 300], link: [320, 100], group: [480, 320] }[type];
    const p = at || this.centerWorld();
    const n = { id: newId(), type, x: Math.round(p.x - size[0] / 2), y: Math.round(p.y - size[1] / 2), width: size[0], height: size[1], ...extra };
    if (type === "text" && n.text === undefined) n.text = "";
    this.mutate(() => {
      if (type === "group") this.doc.nodes.unshift(n); else this.doc.nodes.push(n);
      this.sel = new Set([n.id]);
    });
    if (type === "text") this.startEdit(n.id);
    return n;
  }

  setColor(c) {
    if (!this.sel.size && !this.selEdge) { toast("먼저 카드나 선을 골라 주세요.", "info"); return; }
    this.mutate(() => {
      for (const id of this.sel) { const n = this.node(id); if (n) { if (c) n.color = c; else delete n.color; } }
      if (this.selEdge) { const e = this.doc.edges.find((x) => x.id === this.selEdge); if (e) { if (c) e.color = c; else delete e.color; } }
    });
  }

  deleteSelection() {
    if (!this.sel.size && !this.selEdge) return;
    this.mutate(() => {
      if (this.sel.size) this.doc = removeNodes(this.doc, [...this.sel]);
      if (this.selEdge) this.doc = { ...this.doc, edges: this.doc.edges.filter((e) => e.id !== this.selEdge) };
      this.sel.clear(); this.selEdge = null;
    });
  }

  // ---------- 좌표 ----------
  toWorld(cx, cy) {
    const r = this.root.getBoundingClientRect();
    return { x: (cx - r.left - this.view.x) / this.view.k, y: (cy - r.top - this.view.y) / this.view.k };
  }
  applyView() {
    this.world.style.transform = `translate(${this.view.x}px, ${this.view.y}px) scale(${this.view.k})`;
  }
  fit() {
    const r = this.root.getBoundingClientRect();
    if (!r.width) return;
    const b = bounds(this.doc);
    if (!b.width) { this.view = { x: r.width / 2, y: r.height / 2, k: 1 }; this.applyView(); return; }
    const k = Math.min(1.5, Math.max(0.1, Math.min((r.width - 80) / b.width, (r.height - 140) / b.height)));
    this.view = { k, x: r.width / 2 - (b.x + b.width / 2) * k, y: r.height / 2 + 30 - (b.y + b.height / 2) * k };
    this.applyView();
  }

  // ---------- 그리기 ----------
  render() {
    this.applyView();
    for (const el of [...this.world.querySelectorAll(".cv-node")]) el.remove();
    const groups = this.doc.nodes.filter((n) => n.type === "group");
    const others = this.doc.nodes.filter((n) => n.type !== "group");
    for (const n of [...groups, ...others]) this.world.append(this.nodeEl(n));
    this.renderEdges();
  }

  nodeEl(n) {
    const el = h("div", { class: "cv-node" + (n.type === "group" ? " group" : "") + (this.sel.has(n.id) ? " sel" : ""), data: { id: n.id } });
    if (n.color) el.dataset.color = /^[1-6]$/.test(n.color) ? n.color : "";
    el.style.left = n.x + "px"; el.style.top = n.y + "px"; el.style.width = n.width + "px"; el.style.height = n.height + "px";
    if (n.type === "text") {
      if (this.editing === n.id) {
        const ta = h("textarea", { "aria-label": "카드 글", value: n.text });
        ta.addEventListener("blur", () => this.endEdit(n.id, ta.value));
        ta.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e)) { e.preventDefault(); ta.blur(); } e.stopPropagation(); });
        el.append(ta);
        requestAnimationFrame(() => ta.focus());
      } else {
        const body = h("div", { class: "cv-body" });
        body.innerHTML = this.opts.render(n.text || "", null);
        el.append(body);
      }
    } else if (n.type === "file") {
      el.append(h("div", { class: "cv-file", title: "눌러서 열기", on: { click: (e) => { e.stopPropagation(); this.opts.onOpenFile(n.file); } } }, n.file + (n.subpath || "")));
      const body = h("div", { class: "cv-body", text: "불러오는 중…" });
      el.append(body);
      this.opts.readNote(n.file).then((t) => {
        body.innerHTML = t === null ? "" : this.opts.render(t, n.file);
        if (t === null) body.textContent = "이 파일이 볼트에 없어요.";
      });
    } else if (n.type === "link") {
      // 주소만 글로 보여 준다 — 페이지를 불러오지 않는다
      el.append(h("div", { class: "cv-link" }, h("div", { class: "muted small", text: "링크(불러오지 않음)" }), h("div", { text: n.url }),
        h("button", { type: "button", class: "btn small", on: { click: (e) => { e.stopPropagation(); if (/^https?:/i.test(n.url)) window.open(n.url, "_blank", "noopener,noreferrer"); } } }, "새 창에서 열기")));
    } else if (n.type === "group") {
      el.append(h("div", { class: "cv-label", text: n.label || "" }));
    } else {
      el.append(h("div", { class: "cv-body muted", text: `모르는 카드 종류(${n.type}) — 그대로 보관해요.` }));
    }
    for (const side of ["top", "right", "bottom", "left"]) el.append(h("div", { class: "cv-handle " + side, data: { side }, title: "끌어서 잇기" }));
    el.append(h("div", { class: "cv-resize", title: "끌어서 크기 바꾸기" }));
    return el;
  }

  renderEdges() {
    this.edgesSvg.replaceChildren();
    for (const e of this.doc.edges) {
      const a = this.node(e.fromNode), b = this.node(e.toNode);
      if (!a || !b) continue;
      const sides = autoSides(a, b);
      const fs = e.fromSide || sides.fromSide, ts = e.toSide || sides.toSide;
      const p = anchor(a, fs), q = anchor(b, ts);
      const d = Math.max(40, Math.hypot(q.x - p.x, q.y - p.y) / 3);
      const c1 = { x: p.x + NORMAL[fs][0] * d, y: p.y + NORMAL[fs][1] * d };
      const c2 = { x: q.x + NORMAL[ts][0] * d, y: q.y + NORMAL[ts][1] * d };
      const dstr = `M${p.x},${p.y} C${c1.x},${c1.y} ${c2.x},${c2.y} ${q.x},${q.y}`;
      const colorVar = e.color && /^[1-6]$/.test(e.color) ? `var(--c${e.color})` : null;
      const path = svg("path", { d: dstr, class: this.selEdge === e.id ? "sel" : "" });
      if (colorVar) path.style.stroke = colorVar;
      const hit = svg("path", { d: dstr, class: "hit", "data-edge": e.id });
      this.edgesSvg.append(path, hit);
      const arrow = (pt, side) => {
        const [nx, ny] = NORMAL[side];
        const s = 10, w = 6;
        const tip = pt, bx = pt.x + nx * s, by = pt.y + ny * s;
        const pts = `${tip.x},${tip.y} ${bx - ny * w},${by + nx * w} ${bx + ny * w},${by - nx * w}`;
        const poly = svg("polygon", { points: pts, class: "arrow" });
        if (colorVar) poly.style.fill = colorVar;
        this.edgesSvg.append(poly);
      };
      if ((e.toEnd || "arrow") === "arrow") arrow(q, ts);
      if (e.fromEnd === "arrow") arrow(p, fs);
      if (e.label) {
        const t = 0.5, mt = 1 - t;
        const mx = mt ** 3 * p.x + 3 * mt * mt * t * c1.x + 3 * mt * t * t * c2.x + t ** 3 * q.x;
        const my = mt ** 3 * p.y + 3 * mt * mt * t * c1.y + 3 * mt * t * t * c2.y + t ** 3 * q.y;
        const txt = svg("text", { x: mx, y: my, "text-anchor": "middle" });
        txt.textContent = e.label;
        this.edgesSvg.append(txt);
      }
    }
  }

  startEdit(id) { this.editing = id; this.render(); }
  endEdit(id, text) {
    if (this.editing !== id) return;
    this.editing = null;
    const n = this.node(id);
    if (n && n.text !== text) this.mutate(() => { n.text = text; });
    else this.render();
  }

  // ---------- 손 조작 ----------
  bind() {
    const root = this.root;
    let act = null;
    this.cancelAct = () => { act?.line?.remove(); act = null; root.classList.remove("panning"); };
    root.addEventListener("pointerdown", (e) => {
      if (e.target.closest(".cv-toolbar") || e.target.tagName === "TEXTAREA" || e.target.closest("button")) return;
      if (e.button === 2) return; // 우클릭은 contextmenu 에서(고르기 + 메뉴)
      root.focus({ preventScroll: true });
      const nodeEl = e.target.closest(".cv-node");
      const edgeId = e.target.getAttribute && e.target.getAttribute("data-edge");
      const w = this.toWorld(e.clientX, e.clientY);
      if (edgeId) { this.sel.clear(); this.selEdge = edgeId; this.render(); return; }
      if (!nodeEl || e.button === 1) {
        if (!e.shiftKey && !e.ctrlKey) { this.sel.clear(); this.selEdge = null; this.render(); }
        act = { kind: "pan", sx: e.clientX, sy: e.clientY, vx: this.view.x, vy: this.view.y };
        root.classList.add("panning");
        root.setPointerCapture(e.pointerId);
        return;
      }
      const id = nodeEl.dataset.id;
      const n = this.node(id);
      if (e.target.classList.contains("cv-handle")) {
        act = { kind: "connect", from: n, side: e.target.dataset.side, line: svg("path", { class: "sel" }) };
        this.edgesSvg.append(act.line);
      } else if (e.target.classList.contains("cv-resize")) {
        act = { kind: "resize", n, sx: w.x, sy: w.y, w0: n.width, h0: n.height, before: this.snapshot() };
      } else {
        if (e.ctrlKey || e.metaKey) { if (this.sel.has(id)) this.sel.delete(id); else this.sel.add(id); }
        else if (!this.sel.has(id)) this.sel = new Set([id]);
        this.selEdge = null;
        const moving = new Set(this.sel);
        for (const sid of this.sel) { const g = this.node(sid); if (g && g.type === "group") for (const c of nodesInGroup(this.doc, g)) moving.add(c.id); }
        act = { kind: "move", sx: w.x, sy: w.y, start: [...moving].map((mid) => { const m = this.node(mid); return [m, m.x, m.y]; }), before: this.snapshot(), moved: false };
        for (const el of this.world.querySelectorAll(".cv-node")) el.classList.toggle("sel", this.sel.has(el.dataset.id));
      }
      root.setPointerCapture(e.pointerId);
    });
    root.addEventListener("pointermove", (e) => {
      if (!act) return;
      const w = this.toWorld(e.clientX, e.clientY);
      if (act.kind === "pan") {
        this.view.x = act.vx + e.clientX - act.sx; this.view.y = act.vy + e.clientY - act.sy; this.applyView();
      } else if (act.kind === "move") {
        const dx = Math.round(w.x - act.sx), dy = Math.round(w.y - act.sy);
        if (Math.abs(dx) + Math.abs(dy) > 2) act.moved = true;
        for (const [m, x0, y0] of act.start) {
          m.x = x0 + dx; m.y = y0 + dy;
          const el = this.world.querySelector(`.cv-node[data-id="${CSS.escape(m.id)}"]`);
          if (el) { el.style.left = m.x + "px"; el.style.top = m.y + "px"; }
        }
        this.renderEdges();
      } else if (act.kind === "resize") {
        act.n.width = Math.max(MIN_W, Math.round(act.w0 + w.x - act.sx));
        act.n.height = Math.max(MIN_H, Math.round(act.h0 + w.y - act.sy));
        const el = this.world.querySelector(`.cv-node[data-id="${CSS.escape(act.n.id)}"]`);
        if (el) { el.style.width = act.n.width + "px"; el.style.height = act.n.height + "px"; }
        this.renderEdges();
      } else if (act.kind === "connect") {
        const p = anchor(act.from, act.side);
        act.line.setAttribute("d", `M${p.x},${p.y} L${w.x},${w.y}`);
      }
    });
    const finish = (e) => {
      if (!act) return;
      const a = act;
      act = null;
      root.classList.remove("panning");
      if (a.kind === "move" && a.moved || a.kind === "resize") {
        this.undoStack.push(a.before); this.redoStack = []; this.save();
      } else if (a.kind === "connect") {
        a.line.remove();
        const target = document.elementFromPoint(e.clientX, e.clientY)?.closest(".cv-node");
        const to = target && this.node(target.dataset.id);
        if (to && to.id !== a.from.id) {
          const w = this.toWorld(e.clientX, e.clientY);
          this.mutate(() => this.doc.edges.push({ id: newId(), fromNode: a.from.id, fromSide: a.side, toNode: to.id, toSide: nearestSide(to, w), toEnd: "arrow" }));
        }
      }
    };
    root.addEventListener("pointerup", finish);
    root.addEventListener("pointercancel", finish);
    root.addEventListener("dblclick", async (e) => {
      if (e.target.closest(".cv-toolbar")) return;
      const edgeId = e.target.getAttribute && e.target.getAttribute("data-edge");
      if (edgeId) {
        const ed = this.doc.edges.find((x) => x.id === edgeId);
        const label = await askText("선 이름", "이름(비우면 없앰)", ed.label || "");
        if (label !== null) this.mutate(() => { if (label.trim()) ed.label = label.trim(); else delete ed.label; });
        return;
      }
      const nodeEl = e.target.closest(".cv-node");
      if (nodeEl) {
        const n = this.node(nodeEl.dataset.id);
        if (n.type === "text") this.startEdit(n.id);
        else if (n.type === "group") {
          const label = await askText("그룹 이름", "이름", n.label || "");
          if (label !== null) this.mutate(() => { n.label = label; });
        } else if (n.type === "file") this.opts.onOpenFile(n.file);
        return;
      }
      this.addNode("text", {}, this.toWorld(e.clientX, e.clientY));
    });
    // 우클릭(사용자 2026-10-25 노션처럼): 카드 위 = 그 카드 고르고 열기·고치기·색·지우기, 빈 곳 = 그 자리에 글 카드·노트 카드·전체 보기
    root.addEventListener("contextmenu", (e) => {
      if (e.defaultPrevented || e.target.closest(".cv-toolbar") || e.target.tagName === "TEXTAREA" || e.target.tagName === "INPUT") return;
      e.preventDefault();
      root.focus({ preventScroll: true });
      const nodeEl = e.target.closest(".cv-node");
      const n = nodeEl ? this.node(nodeEl.dataset.id) : null;
      const at = this.toWorld(e.clientX, e.clientY);
      if (n && !this.sel.has(n.id)) { this.sel = new Set([n.id]); this.selEdge = null; this.render(); }
      contextMenu(e.clientX, e.clientY, canvasMenuItems(n, this.sel.size, {
        open: () => (this.opts.onOpenHere || this.opts.onOpenFile)(n.file),
        openTab: () => this.opts.onOpenFile(n.file),
        edit: () => this.startEdit(n.id),
        rename: async () => { const label = await askText("그룹 이름", "이름", n.label || ""); if (label !== null) this.mutate(() => { n.label = label; }); },
        openUrl: () => { if (/^https?:\/\//i.test(n.url || "")) window.open(n.url, "_blank", "noopener,noreferrer"); },
        color: (c) => this.setColor(c),
        remove: () => this.deleteSelection(),
        addText: () => this.addNode("text", {}, at),
        addNote: async () => { const p = await this.opts.pickFile(); if (p) this.addNode("file", { file: p }, at); },
        fit: () => this.fit(),
      }));
    });
    root.addEventListener("wheel", (e) => {
      e.preventDefault();
      const r = root.getBoundingClientRect();
      const px = e.clientX - r.left, py = e.clientY - r.top;
      if (!e.ctrlKey && Math.abs(e.deltaX) > Math.abs(e.deltaY)) { this.view.x -= e.deltaX; this.applyView(); return; }
      const k2 = Math.min(4, Math.max(0.08, this.view.k * Math.exp(-e.deltaY * 0.0015)));
      this.view.x = px - ((px - this.view.x) * k2) / this.view.k;
      this.view.y = py - ((py - this.view.y) * k2) / this.view.k;
      this.view.k = k2;
      this.applyView();
    }, { passive: false });
    root.addEventListener("keydown", (e) => {
      if (e.target.tagName === "TEXTAREA" || e.target.tagName === "INPUT") return;
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "z" && !e.shiftKey) { e.preventDefault(); this.undo(); }
      else if (mod && (e.key.toLowerCase() === "y" || e.key.toLowerCase() === "z" && e.shiftKey)) { e.preventDefault(); this.redo(); }
      else if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); this.deleteSelection(); }
      else if (e.key === "Escape") { this.sel.clear(); this.selEdge = null; this.render(); }
      else if (mod && e.key.toLowerCase() === "a") { e.preventDefault(); this.sel = new Set(this.doc.nodes.map((n) => n.id)); this.render(); }
    });
  }

  destroy() { this.root.remove(); }
}
