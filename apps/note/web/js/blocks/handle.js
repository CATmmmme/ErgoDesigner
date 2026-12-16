// ⋮⋮ 블록 손잡이(2차 A): 블록에 마우스를 올리면 왼쪽에 보인다. 끌면 블록을 옮기고, 누르면 메뉴(바꾸기·복제·위로·아래로·삭제).
// 블록 = 제목·문단·목록 항목(하위 들여쓰기 포함)·펜스·인용/콜아웃 덩어리(model.js). 글은 줄 덩어리 이동·접두어 바꿈만.
// 3차 B: 손잡이 옆 + (아래에 새 블록 + / 메뉴, Alt 는 위에), 넓힌 바꾸기(코드·토글 제목·페이지)·색 메뉴, 여러 블록 고르기·서식 도구·단축키(notionui.js).
import { ViewPlugin, keymap, startCompletion } from "../../vendor/codemirror/codemirror-6.bundle.js";
import { contextMenu } from "../ui.js";
import { parseBlocks, blockAtLine, blockStartingAt, moveBlock, moveBlockBy, duplicateBlock, deleteBlock, minimalChange } from "./model.js";
import { turnIntoEx, TURN_INTO_EX, canTurnEx, blockTypeEx, colorBlocks, lineColor, NC_COLORS } from "./notion.js";
import { notionUi, openColorPalette, rememberColor } from "./notionui.js";
import { dropBlock, unfoldColumns, isColumnsOpen } from "./columns.js";

/** 모델 결과({text, line})를 편집기에 반영하고 커서를 그 블록 처음으로 */
function applyResult(view, r, userEvent, offset = 0) {
  const old = view.state.doc.toString();
  if (r.text === old) return false;
  const ch = minimalChange(old, r.text);
  const lines = r.text.split("\n");
  let pos = 0;
  for (let i = 0; i < Math.min(r.line, lines.length - 1); i++) pos += lines[i].length + 1;
  view.dispatch({ changes: ch, selection: { anchor: Math.min(pos + offset, r.text.length) }, userEvent, scrollIntoView: true });
  return true;
}

const treeCache = new WeakMap();
function treeOf(state) {
  let t = treeCache.get(state.doc);
  if (!t) { t = parseBlocks(state.doc.toString()); treeCache.set(state.doc, t); }
  return t;
}

/** 블록 하나에 하는 일(손잡이 메뉴·단축키가 같이 씀) */
export const blockActions = {
  up: (view, start, offset = 0) => applyResult(view, moveBlockBy(view.state.doc.toString(), start, -1), "move.block", offset),
  down: (view, start, offset = 0) => applyResult(view, moveBlockBy(view.state.doc.toString(), start, +1), "move.block", offset),
  duplicate: (view, start) => applyResult(view, duplicateBlock(view.state.doc.toString(), start), "input.duplicate"),
  remove: (view, start) => applyResult(view, deleteBlock(view.state.doc.toString(), start), "delete.block"),
  turn: (view, start, id) => applyResult(view, turnIntoEx(view.state.doc.toString(), start, id), "input.turn"),
  move: (view, start, target, where) => applyResult(view, moveBlock(view.state.doc.toString(), start, target, where), "move.block"),
  /** 끌어 놓기 일반(사용자 2026-10-24 양옆 배치): src·dst 는 columns.js dropBlock — 한 거래라 Ctrl+Z 한 번 */
  drop: (view, src, dst) => applyResult(view, dropBlock(view.state.doc.toString(), src, dst), "move.block"),
  /** 양옆 배치 한 번에 풀기(사용자 2026-10-25): 열 펜스 첫 줄 fence — 한 거래라 Ctrl+Z 한 번 */
  unfold: (view, fence) => applyResult(view, unfoldColumns(view.state.doc.toString(), fence), "input.unfold"),
  color: (view, start, color) => { rememberColor(color); return applyResult(view, { text: colorBlocks(view.state.doc.toString(), [start], color), line: start }, "input.color"); },
  /** 블록 아래(where='after')·위에 빈 블록을 넣고 / 메뉴를 연다 */
  insert: (view, start, where = "after") => {
    const tree = treeOf(view.state);
    const b = blockStartingAt(tree, start);
    if (!b) return false;
    const doc = view.state.doc;
    let at, insert, cursor;
    if (where === "before") { at = doc.line(b.start + 1).from; insert = "/\n\n"; cursor = at + 1; }
    else { at = doc.line(b.end + 1).to; insert = "\n\n/"; cursor = at + 3; }
    view.dispatch({ changes: { from: at, insert }, selection: { anchor: cursor }, userEvent: "input.plus", scrollIntoView: true });
    view.focus();
    startCompletion(view);
    return true;
  },
};

/** 열 안 블록 하나에 하는 일(열 손잡이 메뉴·우클릭 메뉴가 같이 씀). src = {type:"col", fence, col, item} */
export function colActions(view, src) {
  const run = (dst) => () => { blockActions.drop(view, src, dst); view.focus(); };
  return { out: run({ type: "flow", line: src.fence, where: "after" }), remove: run({ type: "delete" }), unfold: () => { blockActions.unfold(view, src.fence); view.focus(); } };
}

function cursorBlockStart(view) {
  const tree = treeOf(view.state);
  const b = blockAtLine(tree, view.state.doc.lineAt(view.state.selection.main.head).number - 1);
  return b ? b.start : null;
}

/** 블록 메뉴 항목(시험에서도 씀) */
export function blockMenuItems(view, start) {
  const tree = treeOf(view.state);
  const b = blockStartingAt(tree, start);
  if (!b) return [];
  const items = [];
  if (canTurnEx(b)) {
    const cur = blockTypeEx(b, tree.lines);
    items.push({ header: "다른 블록으로 바꾸기" });
    for (const t of TURN_INTO_EX) items.push({ label: t.ko, hint: t.key ? "Ctrl+Alt+" + t.key : "", checked: cur === t.id, run: () => blockActions.turn(view, start, t.id) });
    items.push("-");
  }
  if (b.kind !== "frontmatter" && b.kind !== "hr") {
    const now = lineColor(tree.lines[b.start]);
    items.push({ label: "색" + (now.fg || now.bg ? ` (${[now.fg, now.bg && "배경 " + now.bg].filter(Boolean).map((c) => (NC_COLORS.find((x) => x.id === c) || {}).ko || c).join(" · ")})` : ""), hint: "▸", keepOpen: true, run: (x, y) => openColorPalette(x, y, (color) => blockActions.color(view, start, color), now) });
  }
  if (b.kind === "columns" && isColumnsOpen(tree.lines[b.start])) items.push({ label: "양옆 배치 풀기", icon: "list", run: () => blockActions.unfold(view, start) });
  items.push({ label: "복제", icon: "copy", hint: "Ctrl+D", run: () => blockActions.duplicate(view, start) });
  items.push({ label: "위로", hint: "Ctrl+Shift+↑", run: () => blockActions.up(view, start) });
  items.push({ label: "아래로", hint: "Ctrl+Shift+↓", run: () => blockActions.down(view, start) });
  items.push("-");
  items.push({ label: "삭제", icon: "trash", danger: true, run: () => blockActions.remove(view, start) });
  return items;
}

class HandlePlugin {
  constructor(view) {
    this.view = view;
    this.block = null;
    this.drag = null;
    this.hideTimer = 0;
    const doc = view.dom.ownerDocument;
    this.handle = doc.createElement("button");
    this.handle.type = "button";
    this.handle.className = "cm-block-handle";
    this.handle.textContent = "⋮⋮";
    this.handle.setAttribute("aria-label", "블록 손잡이 — 끌어서 옮기기, 눌러서 메뉴");
    this.handle.title = "끌어서 옮기기 · 눌러서 메뉴";
    this.drop = doc.createElement("div");
    this.drop.className = "cm-block-drop";
    this.drop.setAttribute("aria-hidden", "true");
    this.plus = doc.createElement("button");
    this.plus.type = "button";
    this.plus.className = "cm-block-plus";
    this.plus.textContent = "+";
    this.plus.setAttribute("aria-label", "아래에 블록 넣기 (Alt: 위에)");
    this.plus.title = "누르면 아래에 블록 넣기 · Alt+누르기는 위에";
    this.plus.addEventListener("mouseenter", () => clearTimeout(this.hideTimer));
    this.plus.addEventListener("mousedown", (e) => e.preventDefault());
    this.plus.addEventListener("click", (e) => {
      e.preventDefault();
      if (!this.block) return;
      const start = this.block.start;
      this.hide();
      blockActions.insert(this.view, start, e.altKey ? "before" : "after");
    });
    view.dom.append(this.plus, this.handle, this.drop);
    this.onMove = (e) => this.hover(e);
    this.onLeave = () => { if (!this.drag) this.scheduleHide(); };
    this.onKey = () => { if (!this.drag) this.hide(); };
    this.onColDrag = (e) => this.colDrag(e.detail);
    view.dom.addEventListener("nb-col-drag", this.onColDrag);
    view.dom.addEventListener("mousemove", this.onMove);
    view.dom.addEventListener("mouseleave", this.onLeave);
    view.dom.addEventListener("keydown", this.onKey);
    this.handle.addEventListener("mouseenter", () => clearTimeout(this.hideTimer));
    this.handle.addEventListener("mousedown", (e) => e.preventDefault());
    this.handle.addEventListener("pointerdown", (e) => this.down(e));
    this.handle.addEventListener("pointermove", (e) => this.dragMove(e));
    this.handle.addEventListener("pointerup", (e) => this.up(e));
    this.handle.addEventListener("pointercancel", () => this.endDrag());
    this.handle.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") { e.preventDefault(); this.openMenu(); }
    });
  }

  update(u) {
    if (u.docChanged && this.drag) this.endDrag(); // 줄 번호가 밀려 다른 블록을 옮기지 않게 끌기 취소
    if ((u.docChanged || u.geometryChanged) && !this.drag) this.hide();
  }

  destroy() {
    this.view.dom.removeEventListener("mousemove", this.onMove);
    this.view.dom.removeEventListener("mouseleave", this.onLeave);
    this.view.dom.removeEventListener("keydown", this.onKey);
    this.view.dom.removeEventListener("nb-col-drag", this.onColDrag);
    clearTimeout(this.hideTimer);
    this.handle.remove();
    this.plus.remove();
    this.drop.remove();
  }

  scheduleHide() { clearTimeout(this.hideTimer); this.hideTimer = setTimeout(() => this.hide(), 400); }
  hide() { this.handle.classList.remove("is-on"); this.plus.classList.remove("is-on"); this.block = null; }

  /** y(화면 좌표)에 있는 블록 — 빈 줄이면 위쪽 가까운 블록 */
  blockAtY(y) {
    const view = this.view;
    const rect = view.contentDOM.getBoundingClientRect();
    const pos = view.posAtCoords({ x: rect.left + 2, y: Math.max(rect.top + 1, Math.min(rect.bottom - 1, y)) }, false);
    if (pos === null) return null;
    const tree = treeOf(view.state);
    let line = view.state.doc.lineAt(pos).number - 1;
    let b = blockAtLine(tree, line);
    while (!b && line > 0) b = blockAtLine(tree, --line);
    return b;
  }

  lineRect(lineNo) {
    const view = this.view;
    const line = view.state.doc.line(lineNo + 1);
    const lb = view.lineBlockAt(line.from);
    return { top: view.documentTop + lb.top, bottom: view.documentTop + lb.bottom, from: line.from };
  }

  hover(e) {
    if (this.drag || e.target === this.handle) return;
    if (!this.view.contentDOM.contains(e.target) && e.target !== this.view.contentDOM) return;
    const b = this.blockAtY(e.clientY);
    if (!b || b.kind === "frontmatter") { this.scheduleHide(); return; }
    clearTimeout(this.hideTimer);
    this.place(b);
  }

  place(b) {
    const view = this.view;
    this.block = b;
    const dom = view.dom.getBoundingClientRect();
    const first = this.lineRect(b.start);
    const c = view.coordsAtPos(first.from + b.indent, 1) || view.coordsAtPos(first.from, 1);
    const top = c ? c.top : first.top, bottom = c ? c.bottom : Math.min(first.bottom, first.top + 30);
    const left = (c ? c.left : view.contentDOM.getBoundingClientRect().left) - dom.left;
    const h = this.handle.offsetHeight || 24;
    this.handle.style.top = Math.round((top + bottom) / 2 - h / 2 - dom.top) + "px";
    this.handle.style.left = Math.round(left - (this.handle.offsetWidth || 20) - 6) + "px";
    this.handle.classList.add("is-on");
    this.plus.style.top = this.handle.style.top;
    this.plus.style.left = Math.round(left - (this.handle.offsetWidth || 20) - 6 - (this.plus.offsetWidth || 20) - 2) + "px";
    this.plus.classList.add("is-on");
    this.plus.dataset.line = String(b.start);
    this.handle.dataset.line = String(b.start);
  }

  down(e) {
    if (e.button !== 0 || !this.block) return;
    e.preventDefault();
    const b = this.block;
    this.drag = { src: { type: "block", start: b.start }, kind: b.kind, x: e.clientX, y: e.clientY, moved: false, target: null };
    try { this.handle.setPointerCapture(e.pointerId); } catch { /* 시험 환경 */ }
  }

  /** 열 안 블록 손잡이(livepreview ColumnsWidget 이 보내는 nb-col-drag) */
  colDrag(d) {
    const view = this.view;
    const fence = () => view.state.doc.lineAt(view.posAtDOM(d.wrap)).number - 1;
    if (d.phase === "down") {
      this.hide();
      this.drag = { src: { type: "col", fence: fence(), col: d.col, item: d.item }, kind: "", x: d.x, y: d.y, moved: false, target: null, grip: d.grip };
    } else if (d.phase === "move") this.dragMove({ clientX: d.x, clientY: d.y });
    else if (d.phase === "up") {
      const g = this.drag;
      this.endDrag();
      if (!g) return;
      if (!g.moved) { this.openColMenu(g.src, g.grip || d.grip); return; }
      if (g.target) blockActions.drop(view, g.src, g.target);
      view.focus();
    } else if (d.phase === "menu") this.openColMenu({ type: "col", fence: fence(), col: d.col, item: d.item }, d.grip);
    else this.endDrag();
  }

  openColMenu(src, grip) {
    const r = grip.getBoundingClientRect();
    const a = colActions(this.view, src);
    contextMenu(r.left, r.bottom + 4, [
      { label: "열 밖으로 꺼내기", run: a.out },
      { label: "양옆 배치 풀기", icon: "list", run: a.unfold },
      "-",
      { label: "삭제", icon: "trash", danger: true, run: a.remove },
    ]);
  }

  /**
   * (x, y) 에 놓으면 어디로 가나 + 표시 막대 자리.
   * 열 위젯 위: 열 가장자리 → 새 열(세로 막대) · 열 안 → 그 열 블록 사이(가로) · 위젯 위·아래 끝 → 블록 사이.
   * 다른 블록 위: 글 왼쪽 끝 띠·오른쪽 끝 띠 → 옆에 나란히(세로 막대) · 그 밖 → 블록 사이(가로, 전과 같음).
   */
  dropAt(x, y) {
    const view = this.view, d = this.drag;
    const content = view.contentDOM.getBoundingClientRect();
    const hitEl = view.dom.ownerDocument.elementFromPoint(x, y);
    const wrap = hitEl && hitEl.closest ? hitEl.closest(".cm-lp-columns") : null;
    if (wrap && view.dom.contains(wrap) && d.kind !== "columns") {
      const fence = view.state.doc.lineAt(view.posAtDOM(wrap)).number - 1;
      const wr = wrap.getBoundingClientRect();
      const edgeY = Math.min(12, wr.height / 4);
      if (y < wr.top + edgeY || y > wr.bottom - edgeY) {
        const where = y < wr.top + edgeY ? "before" : "after";
        return { dst: { type: "flow", line: fence, where }, bar: { left: content.left, top: where === "before" ? wr.top : wr.bottom, width: content.width } };
      }
      const cols = [...wrap.querySelectorAll(":scope > .cm-lp-col")];
      for (let k = 0; k < cols.length; k++) {
        const r = cols[k].getBoundingClientRect();
        const prev = k ? cols[k - 1].getBoundingClientRect().right : wr.left - 1e6;
        const next = k < cols.length - 1 ? cols[k + 1].getBoundingClientRect().left : wr.right + 1e6;
        if (x < (prev + r.left) / 2 || x > (r.right + next) / 2) continue;
        const edge = Math.min(24, r.width / 4);
        if (x < r.left + edge) return { dst: { type: "newcol", fence, index: k }, bar: { left: (Math.max(prev, wr.left) + r.left) / 2, top: wr.top, height: wr.height, vert: true } };
        if (x > r.right - edge) return { dst: { type: "newcol", fence, index: k + 1 }, bar: { left: (Math.min(next, wr.right) + r.right) / 2, top: wr.top, height: wr.height, vert: true } };
        const items = [...cols[k].querySelectorAll(":scope > .cm-lp-colitem")];
        let index = items.length, top = items.length ? items[items.length - 1].getBoundingClientRect().bottom : r.top;
        for (let j = 0; j < items.length; j++) {
          const ir = items[j].getBoundingClientRect();
          if (y < (ir.top + ir.bottom) / 2) { index = j; top = ir.top; break; }
        }
        return { dst: { type: "incol", fence, col: k, index }, bar: { left: r.left, top, width: r.width } };
      }
      return null;
    }
    const t = this.blockAtY(y);
    if (!t || t.kind === "frontmatter") return null;
    const a = this.lineRect(t.start), z = this.lineRect(t.end);
    const c = view.coordsAtPos(a.from + t.indent, 1);
    const textLeft = c ? c.left : content.left;
    const canSide = t.kind !== "columns" && d.kind !== "columns" && !(d.src.type === "block" && d.src.start === t.start);
    const rightBand = Math.max(48, content.width * 0.2);
    if (canSide && x >= textLeft - 4 && x <= textLeft + 20) return { dst: { type: "side", line: t.start, side: "left" }, bar: { left: textLeft - 4, top: a.top, height: z.bottom - a.top, vert: true } };
    if (canSide && x >= content.right - rightBand && x <= content.right + 24) return { dst: { type: "side", line: t.start, side: "right" }, bar: { left: content.right - 4, top: a.top, height: z.bottom - a.top, vert: true } };
    const where = y < (a.top + z.bottom) / 2 ? "before" : "after";
    return { dst: { type: "flow", line: t.start, where }, bar: { left: content.left, top: where === "before" ? a.top : z.bottom, width: content.width } };
  }

  dragMove(e) {
    const d = this.drag;
    if (!d) return;
    if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 4) return;
    d.moved = true;
    this.view.dom.classList.add("cm-block-dragging");
    const hit = this.dropAt(e.clientX, e.clientY);
    if (!hit) { this.drop.classList.remove("is-on"); d.target = null; return; }
    d.target = hit.dst;
    const dom = this.view.dom.getBoundingClientRect();
    const b = hit.bar;
    this.drop.classList.toggle("is-vert", !!b.vert);
    if (b.vert) {
      this.drop.style.top = Math.round(b.top - dom.top) + "px";
      this.drop.style.left = Math.round(b.left - dom.left - 1) + "px";
      this.drop.style.height = Math.round(b.height) + "px";
      this.drop.style.width = "";
    } else {
      this.drop.style.top = Math.round(b.top - dom.top - 1) + "px";
      this.drop.style.left = Math.round(b.left - dom.left) + "px";
      this.drop.style.width = Math.round(b.width) + "px";
      this.drop.style.height = "";
    }
    this.drop.dataset.drop = hit.dst.type;
    this.drop.classList.add("is-on");
  }

  up(e) {
    const d = this.drag;
    this.endDrag(e);
    if (!d) return;
    if (!d.moved) { this.openMenu(); return; }
    if (d.target) {
      if (d.src.type === "block" && d.target.type === "flow") blockActions.move(this.view, d.src.start, d.target.line, d.target.where);
      else blockActions.drop(this.view, d.src, d.target);
    }
    this.view.focus();
  }

  endDrag(e) {
    if (e && e.pointerId !== undefined) { try { this.handle.releasePointerCapture(e.pointerId); } catch { /* 이미 놓음 */ } }
    this.drag = null;
    this.drop.classList.remove("is-on", "is-vert");
    this.view.dom.classList.remove("cm-block-dragging");
  }

  openMenu() {
    if (!this.block) return;
    const r = this.handle.getBoundingClientRect();
    const start = this.block.start;
    const items = blockMenuItems(this.view, start).map((it) => (typeof it === "object" && it.run ? { ...it, run: () => { it.run(r.left, r.bottom + 4); if (!it.keepOpen) this.view.focus(); } } : it));
    contextMenu(r.left, r.bottom + 4, items);
  }
}

/** 손잡이 + 블록 옮기기 단축키(Ctrl+Shift+↑/↓, Notion 과 같음) */
export function blockHandle() {
  const run = (dir) => (view) => {
    const s = cursorBlockStart(view);
    if (s === null) return false;
    const off = view.state.selection.main.head - view.state.doc.line(s + 1).from;
    return dir < 0 ? blockActions.up(view, s, off) : blockActions.down(view, s, off);
  };
  return [
    ViewPlugin.fromClass(HandlePlugin),
    notionUi(),
    keymap.of([
      { key: "Mod-Shift-ArrowUp", run: run(-1), preventDefault: true },
      { key: "Mod-Shift-ArrowDown", run: run(+1), preventDefault: true },
    ]),
  ];
}
