// 노션식 편집 손길(3차 B): 여러 블록 고르기(Esc·Shift+↑↓·여백 끌기 네모), 고른 글 서식 도구막대, 색 고르기, 노션 단축키.
// 글은 notion.js 순수 함수 결과를 최소 변경(minimalChange)으로만 바꾼다.
// 단축키는 편집기 기본 키맵보다 먼저 받아야 해서(Ctrl+D·Ctrl+/·Ctrl+Enter) 편집기 DOM 의 캡처 단계 keydown 으로 받는다.
import { isImeKeyEvent } from "../ime.js";
import { StateField, StateEffect, EditorView, Decoration, ViewPlugin } from "../../vendor/codemirror/codemirror-6.bundle.js";
import { contextMenu, toast, h } from "../ui.js";
import { parseBlocks, minimalChange } from "./model.js";
import {
  NC_COLORS, TURN_INTO_EX, CTRL_ALT_DIGIT, topBlocksIn, moveBlocks, duplicateBlocks, deleteBlocks, turnBlocks, colorBlocks, lineColor,
  blockTypeEx, wrapEdit,
} from "./notion.js";
export { wrapEdit };
import { popover, closePopover, popoverOpen } from "./emoji.js";
import { isEditing, setEditing } from "./editstate.js";

// ---------- 색 ----------
let lastColor = null;
export function rememberColor(c) { if (c) lastColor = c; }

/** 색 고르기 칸(글자색 10·배경색 10). onPick({fg}|{bg}) */
export function openColorPalette(x, y, onPick, now = {}) {
  const pick = (c) => { closePopover(); rememberColor(c); onPick(c); };
  const row = (kind) => h("div", { class: "nb-swatches", role: "group", "aria-label": kind === "fg" ? "글자색" : "배경색" },
    ...NC_COLORS.map((c) => h("button", {
      type: "button", class: `nb-swatch nb-swatch-${kind} ${kind === "fg" ? "nc-fg-" : "nc-bg-"}${c.id}` + ((now[kind] || "default") === c.id ? " on" : ""),
      title: (kind === "fg" ? "글자 " : "배경 ") + c.ko, "aria-label": (kind === "fg" ? "글자색 " : "배경색 ") + c.ko, text: "가",
      data: { color: c.id, kind }, on: { click: () => pick({ [kind]: c.id }) },
    })));
  const box = h("div", { class: "nb-colors" }, h("div", { class: "nb-pop-head", text: "글자색" }), row("fg"), h("div", { class: "nb-pop-head", text: "배경색" }), row("bg"),
    h("div", { class: "nb-pop-hint", text: "Ctrl+Shift+H: 마지막 색 다시" }));
  return popover(x, y, box, { className: "nb-color-pop" });
}

// ---------- 여러 블록 고르기 ----------
export const setBlockSel = StateEffect.define();
const selLine = Decoration.line({ class: "cm-block-selected" });

function rangesOf(state, starts) {
  const tree = parseBlocks(state.doc.toString());
  const set = new Set(starts);
  return tree.blocks.filter((b) => set.has(b.start)).map((b) => [b.start, b.end]);
}
function decoOf(state, ranges) {
  const out = [];
  for (const [a, b] of ranges) for (let i = a; i <= b && i < state.doc.lines; i++) out.push(selLine.range(state.doc.line(i + 1).from));
  return Decoration.set(out, true);
}

/** 고른 블록: {starts(맨 위 층 블록 시작 줄), anchor, ranges, deco} */
export const blockSelField = StateField.define({
  create: () => ({ starts: [], anchor: -1, ranges: [], deco: Decoration.none }),
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setBlockSel)) {
      const starts = e.value ? [...new Set(e.value.starts)].sort((a, b) => a - b) : [];
      const ranges = starts.length ? rangesOf(tr.state, starts) : [];
      return { starts, anchor: e.value ? e.value.anchor ?? starts[0] : -1, ranges, deco: decoOf(tr.state, ranges) };
    }
    if (v.starts.length && (tr.docChanged || (tr.selection && tr.isUserEvent && tr.isUserEvent("select")))) return { starts: [], anchor: -1, ranges: [], deco: Decoration.none };
    return v;
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

const docText = (view) => view.state.doc.toString();
const curLine = (view) => view.state.doc.lineAt(view.state.selection.main.head).number - 1;

/** 줄을 담은 맨 위 층 블록(빈 줄이면 위쪽 가까운 블록) */
export function topBlockAt(text, line) {
  const tree = parseBlocks(text);
  const blocks = tree.blocks.filter((b) => b.kind !== "frontmatter");
  let best = null;
  for (const b of blocks) { if (b.start <= line) best = b; if (b.start <= line && b.end >= line) return b; }
  return best || blocks[0] || null;
}

function selectBlocks(view, starts, anchor) {
  view.dispatch({ effects: setBlockSel.of(starts && starts.length ? { starts, anchor } : null) });
  view.dom.classList.toggle("cm-has-block-sel", !!(starts && starts.length));
}
const selected = (view) => view.state.field(blockSelField).starts;

/** 결과({text, starts}|{text, line})를 반영. 고른 블록은 새 자리로 다시 고른다 */
function apply(view, r, userEvent, reselect = true) {
  const old = docText(view);
  if (r.text === old) return false;
  const ch = minimalChange(old, r.text);
  const lines = r.text.split("\n");
  const first = r.starts && r.starts.length ? r.starts[0] : r.line ?? 0;
  let pos = 0;
  for (let i = 0; i < Math.min(first, lines.length - 1); i++) pos += lines[i].length + 1;
  view.dispatch({ changes: ch, selection: { anchor: Math.min(pos, r.text.length) }, userEvent, scrollIntoView: true });
  if (reselect && r.starts && r.starts.length) selectBlocks(view, r.starts, r.starts[0]);
  else selectBlocks(view, null);
  return true;
}

/** 지금 손댈 블록들: 고른 블록, 없으면 커서·고른 글이 걸친 맨 위 층 블록 */
export function targetStarts(view) {
  const s = selected(view);
  if (s.length) return s;
  const st = view.state, sel = st.selection.main;
  // 비지 않은 선택이 줄 머리에서 끝나면 그 줄은 고르지 않은 것
  const a = st.doc.lineAt(sel.from).number - 1, b = st.doc.lineAt(sel.empty ? sel.to : sel.to - 1).number - 1;
  const list = topBlocksIn(st.doc.toString(), a, b);
  if (list.length) return list.map((x) => x.start);
  const one = topBlockAt(st.doc.toString(), a);
  return one ? [one.start] : [];
}

export const multiActions = {
  move: (view, dir) => { const s = targetStarts(view); return s.length ? apply(view, moveBlocks(docText(view), s, dir), "move.block", selected(view).length > 0) : false; },
  duplicate: (view) => { const s = targetStarts(view); return s.length ? apply(view, duplicateBlocks(docText(view), s), "input.duplicate", selected(view).length > 0) : false; },
  remove: (view) => { const s = targetStarts(view); return s.length ? apply(view, deleteBlocks(docText(view), s), "delete.block", false) : false; },
  turn: (view, id) => { const s = targetStarts(view); return s.length ? apply(view, turnBlocks(docText(view), s, id), "input.turn", selected(view).length > 0) : false; },
  color: (view, color) => {
    const s = targetStarts(view);
    if (!s.length || !color) return false;
    rememberColor(color);
    const sel = selected(view).length > 0;
    const r = { text: colorBlocks(docText(view), s, color), starts: s };
    if (r.text === docText(view)) return false;
    const old = docText(view);
    view.dispatch({ changes: minimalChange(old, r.text), userEvent: "input.color" });
    if (sel) selectBlocks(view, s, s[0]);
    return true;
  },
};

/** 바꾸기 메뉴(Ctrl+/·도구막대) */
export function openTurnMenu(view, x, y) {
  const s = targetStarts(view);
  if (!s.length) return;
  const tree = parseBlocks(docText(view));
  const b = tree.blocks.find((q) => q.start === s[0]);
  const cur = s.length === 1 ? blockTypeEx(b, tree.lines) : null;
  contextMenu(x, y, [
    { header: s.length > 1 ? `블록 ${s.length}개 바꾸기` : "다른 블록으로 바꾸기" },
    ...TURN_INTO_EX.map((t) => ({ label: t.ko, hint: t.key ? "Ctrl+Alt+" + t.key : "", checked: cur === t.id, run: () => { multiActions.turn(view, t.id); view.focus(); } })),
  ]);
}

function caretXY(view) {
  const c = view.coordsAtPos(view.state.selection.main.head) || view.contentDOM.getBoundingClientRect();
  return { x: c.left, y: (c.bottom ?? c.top) + 4 };
}

function openColorFor(view, x, y) {
  const s = targetStarts(view);
  if (!s.length) return;
  const tree = parseBlocks(docText(view));
  openColorPalette(x, y, (c) => { multiActions.color(view, c); view.focus(); }, lineColor(tree.lines[s[0]] || ""));
}

// ---------- 서식 도구막대 ----------

// wrapEdit 는 순수 함수라 notion.js 에 둔다(node 시험).

function doWrap(view, kind) {
  const sel = view.state.selection.main;
  if (sel.empty) return false;
  const e = wrapEdit(view.state.doc.toString(), sel.from, sel.to, kind);
  view.dispatch({ changes: { from: e.from, to: e.to, insert: e.insert }, selection: { anchor: e.selFrom, head: e.selTo }, userEvent: "input.format" });
  view.focus();
  return true;
}

class FormatBar {
  constructor(view) {
    this.view = view;
    this.down = false;
    const btn = (cls, text, label, run) => h("button", { type: "button", class: "nb-fb-btn " + cls, title: label, "aria-label": label, text,
      on: { mousedown: (e) => e.preventDefault(), click: (e) => { e.preventDefault(); run(e); } } });
    const at = (b) => { const r = b.getBoundingClientRect(); return [r.left, r.bottom + 4]; };
    this.bar = h("div", { class: "nb-formatbar", role: "toolbar", "aria-label": "서식" });
    const turn = btn("nb-fb-turn", "바꾸기 ▾", "블록 바꾸기 (Ctrl+/)", () => openTurnMenu(view, ...at(turn)));
    const color = btn("nb-fb-color", "색 ▾", "블록 색", () => openColorFor(view, ...at(color)));
    this.bar.append(turn,
      btn("nb-fb-b", "B", "굵게 (Ctrl+B)", () => doWrap(view, "bold")),
      btn("nb-fb-i", "I", "기울임 (Ctrl+I)", () => doWrap(view, "italic")),
      btn("nb-fb-u", "U", "밑줄 (Ctrl+U)", () => doWrap(view, "underline")),
      btn("nb-fb-s", "S", "취소선 (Ctrl+Shift+S)", () => doWrap(view, "strike")),
      btn("nb-fb-code", "</>", "코드 (Ctrl+E 는 원문 보기라 버튼으로)", () => doWrap(view, "code")),
      btn("nb-fb-link", "링크", "링크 (Ctrl+K)", () => doWrap(view, "link")),
      color);
    view.dom.append(this.bar);
    this.onDown = (e) => { if (e.button === 0 && !this.bar.contains(e.target)) { this.down = true; this.hide(); } };
    this.onUp = () => { if (this.down) { this.down = false; setTimeout(() => this.place(), 0); } };
    view.contentDOM.addEventListener("mousedown", this.onDown);
    document.addEventListener("mouseup", this.onUp);
    this.onBlur = () => setTimeout(() => { if (!view.hasFocus && !this.bar.contains(document.activeElement)) this.hide(); }, 120);
    view.contentDOM.addEventListener("blur", this.onBlur);
  }
  update(u) {
    if (u.selectionSet || u.docChanged || u.geometryChanged) { if (!this.down) this.place(); }
  }
  hide() { this.bar.classList.remove("is-on"); }
  place() {
    const view = this.view;
    const sel = view.state.selection.main;
    if (sel.empty || view.state.selection.ranges.length > 1 || !view.hasFocus || selected(view).length) { this.hide(); return; }
    view.requestMeasure({
      read: () => ({ a: view.coordsAtPos(sel.from), b: view.coordsAtPos(sel.to), dom: view.dom.getBoundingClientRect() }),
      write: ({ a, b, dom }) => {
        if (!a || !b) { this.hide(); return; }
        this.bar.classList.add("is-on");
        const w = this.bar.offsetWidth || 360, hgt = this.bar.offsetHeight || 36;
        const top = Math.min(a.top, b.top) - dom.top - hgt - 8;
        const left = Math.max(4, Math.min(dom.width - w - 4, a.left - dom.left));
        this.bar.style.top = Math.round(top < 0 ? Math.max(a.bottom, b.bottom) - dom.top + 8 : top) + "px";
        this.bar.style.left = Math.round(left) + "px";
      },
    });
  }
  destroy() {
    this.view.contentDOM.removeEventListener("mousedown", this.onDown);
    this.view.contentDOM.removeEventListener("blur", this.onBlur);
    document.removeEventListener("mouseup", this.onUp);
    this.bar.remove();
  }
}

// ---------- 여백 끌기 네모 + 단축키 ----------

/** 눌러 고르는 그림 블록(그림 카드는 imagecard.js, 단·속성은 안쪽을 누르므로 뺌) */
const PICKABLE = ".cm-lp-math, .cm-lp-calc:not(.is-raw), .cm-lp-diagram, .cm-lp-progress, .cm-lp-home, .cm-lp-pagecard, .cm-lp-toc, .cm-lp-button";

class NotionKeys {
  constructor(view) {
    this.view = view;
    this.box = h("div", { class: "cm-block-marquee", "aria-hidden": "true" });
    view.dom.append(this.box);
    this.onKey = (e) => this.key(e);
    view.dom.addEventListener("keydown", this.onKey, true);
    // 사용자 2026-10-24 'delete로 지우기': 여백 끌기로 고른 뒤 초점이 편집기 밖(읽기 상태 등)이어도 Delete 를 받는다
    this.onDocKey = (e) => this.docKey(e);
    document.addEventListener("keydown", this.onDocKey);
    this.onDown = (e) => this.mdown(e);
    // 여백 끌기: 편집기 옆 쪽 여백(.doc-scroll)에서도 시작한다 — 문서 단위로 받고 자리로 거른다
    document.addEventListener("mousedown", this.onDown);
    this.onMove = (e) => this.mmove(e);
    this.onUp = (e) => this.mup(e);
    // 사용자 2026-10-25 "블럭 선택하고 delete 누르면 삭제": 수식·계산식 같은 그림 블록을 누르면 그 블록을 고른다(지우기는 고른 블록 Delete 그대로)
    this.onPick = (e) => this.pick(e);
    view.dom.addEventListener("click", this.onPick);
    // 사용자 2026-10-25 "첫 줄을 써 놓으면 아무것도 못하나": 글 아래 빈 곳을 누르면(읽기 상태는 두 번) 맨 끝에 빈 줄을 두고 커서
    this.onTail = (e) => this.tail(e);
    document.addEventListener("click", this.onTail);
  }
  tail(e) {
    const view = this.view;
    if (e.button !== 0 || e.defaultPrevented || !view.dom.isConnected || !(e.target instanceof Element)) return;
    const area = view.dom.closest(".doc-scroll") || view.scrollDOM;
    if (!area.contains(e.target) || e.target.closest("button, input, textarea, select, a, .cm-panels, .cm-tooltip, .menu, .dialog")) return;
    const doc = view.state.doc;
    if (e.clientY <= view.documentTop + view.lineBlockAt(doc.length).bottom) return; // 글 아래만
    const editing = isEditing(view.state);
    if (!editing && e.detail < 2) return;
    const last = doc.line(doc.lines).text;
    // 끝 줄이 비어 있으면 거기로, 아니면(글·수식 블록 닫는 줄 등) 새 줄을 하나 더한다
    const add = last.trim() === "" ? "" : "\n";
    view.dispatch({ changes: add ? { from: doc.length, insert: add } : undefined, selection: { anchor: doc.length + add.length },
      effects: editing ? [] : [setEditing.of(true)], userEvent: "input.tail", scrollIntoView: true });
    view.focus();
  }
  update(u) {
    const has = u.state.field(blockSelField).starts.length > 0;
    if (this.view.dom.classList.contains("cm-has-block-sel") !== has) this.view.dom.classList.toggle("cm-has-block-sel", has);
    if (u.startState.field(blockSelField) !== u.state.field(blockSelField) || (has && u.docChanged)) this.markPicked();
  }
  pick(e) {
    const view = this.view;
    const w = e.target instanceof Element && e.target.closest(PICKABLE);
    if (!w || e.button !== 0 || e.target.closest("button, input, textarea, select, a, .nb-calc-knob")) return;
    const b = topBlockAt(docText(view), view.state.doc.lineAt(view.posAtDOM(w)).number - 1);
    if (b) selectBlocks(view, [b.start], b.start);
  }
  /** 줄 배경은 그림으로 바뀐 블록에선 안 보여서 그림 블록 자체에 표시 */
  markPicked() {
    const view = this.view, starts = new Set(selected(view));
    for (const w of view.contentDOM.querySelectorAll(PICKABLE)) {
      let on = false;
      if (starts.size) { try { on = starts.has(view.state.doc.lineAt(view.posAtDOM(w)).number - 1); } catch { /* 지워지는 중 */ } }
      w.classList.toggle("is-picked", on);
    }
  }
  destroy() {
    this.view.dom.removeEventListener("click", this.onPick);
    document.removeEventListener("click", this.onTail);
    this.view.dom.removeEventListener("keydown", this.onKey, true);
    document.removeEventListener("keydown", this.onDocKey);
    document.removeEventListener("mousedown", this.onDown);
    document.removeEventListener("mousemove", this.onMove);
    document.removeEventListener("mouseup", this.onUp);
    this.box.remove();
  }

  busy() {
    const d = this.view.dom;
    return !!(d.querySelector(".cm-tooltip-autocomplete") || popoverOpen() || document.querySelector(".menu"));
  }

  key(e) {
    const view = this.view;
    if (isImeKeyEvent(e)) return;
    if (!view.contentDOM.contains(e.target) && e.target !== view.contentDOM) return;
    if (e.target instanceof Element && e.target.closest(".cm-lp-card.is-picked")) return; // 고른 그림 카드의 키는 카드가 받는다(imagecard.js)
    const mod = e.ctrlKey || e.metaKey;
    const sel = selected(view);
    const stop = () => { e.preventDefault(); e.stopPropagation(); };
    // 고른 블록이 있을 때
    if (sel.length) {
      // 사용자 2026-10-24: Esc 한 번은 블록 고르기(노션), 고른 채로 한 번 더 누르면 풀고 읽기로
      if (e.key === "Escape") { stop(); selectBlocks(view, null); if (isEditing(view.state)) view.dispatch({ effects: setEditing.of(false) }); return; }
      if (e.key === "Delete" || e.key === "Backspace") { stop(); this.removeSelected(); return; }
      if (e.key === "Enter" && !mod) { stop(); const p = view.state.doc.line(sel[0] + 1).to; selectBlocks(view, null); view.dispatch({ selection: { anchor: p } }); return; }
      if (e.shiftKey && !mod && (e.key === "ArrowUp" || e.key === "ArrowDown")) { stop(); this.extend(e.key === "ArrowUp" ? -1 : 1); return; }
      if (!mod && !e.shiftKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) { stop(); this.step(e.key === "ArrowUp" ? -1 : 1); return; }
      if (mod && (e.key === "c" || e.key === "C" || e.key === "x" || e.key === "X")) {
        stop();
        const lines = docText(view).split("\n");
        const t = view.state.field(blockSelField).ranges.map(([a, b]) => lines.slice(a, b + 1).join("\n")).join("\n\n");
        // 잘라내기는 복사가 끝난 뒤에만, 그 사이 문서가 그대로일 때만 지운다(writeText 는 거절될 수 있다)
        const cut = e.key.toLowerCase() === "x", doc = view.state.doc;
        (navigator.clipboard ? navigator.clipboard.writeText(t) : Promise.reject(new Error("no clipboard"))).then(
          () => { if (cut && view.state.doc === doc) multiActions.remove(view); },
          () => toast("복사하지 못했어요. 브라우저가 클립보드를 막았어요.", "err"));
        return;
      }
      if (mod && (e.key === "a" || e.key === "A")) {
        stop();
        const all = parseBlocks(docText(view)).blocks.filter((b) => b.kind !== "frontmatter").map((b) => b.start);
        selectBlocks(view, all, all[0]);
        return;
      }
    }
    if (mod && !e.altKey && e.key === "/") { stop(); const c = caretXY(view); openTurnMenu(view, c.x, c.y); return; }
    if (mod && !e.altKey && !e.shiftKey && (e.key === "d" || e.key === "D")) { stop(); multiActions.duplicate(view); return; }
    if (mod && e.shiftKey && !e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && sel.length) { stop(); multiActions.move(view, e.key === "ArrowUp" ? -1 : 1); return; }
    if (mod && e.shiftKey && !e.altKey && (e.key === "h" || e.key === "H")) {
      stop();
      if (lastColor) multiActions.color(view, lastColor);
      else { const c = caretXY(view); openColorFor(view, c.x, c.y); }
      return;
    }
    if (mod && e.altKey && /^Digit\d$/.test(e.code)) {
      const id = CTRL_ALT_DIGIT[e.code.slice(5)];
      if (id) { stop(); multiActions.turn(view, id); }
      return;
    }
    if (mod && !e.shiftKey && !e.altKey && e.key === "Enter") {
      // 할 일 줄이면 체크 바꾸기(노션), 아니면 편집기 원래 동작(링크 따라가기)
      const line = view.state.doc.lineAt(view.state.selection.main.head);
      const m = /^( *(?:> ?)*[ \t]*(?:[-*+]|\d{1,9}[.)])[ \t]+\[)([ xX])\]/.exec(line.text);
      if (m) { stop(); const at = line.from + m[1].length; view.dispatch({ changes: { from: at, to: at + 1, insert: m[2] === " " ? "x" : " " }, userEvent: "input.check" }); }
      return;
    }
    if (mod && !e.shiftKey && !e.altKey && (e.key === "u" || e.key === "U") && !view.state.selection.main.empty) { stop(); doWrap(view, "underline"); return; }
    if (mod && e.shiftKey && !e.altKey && (e.key === "s" || e.key === "S") && !view.state.selection.main.empty) { stop(); doWrap(view, "strike"); return; }
    if (mod && !e.shiftKey && !e.altKey && (e.key === "k" || e.key === "K") && !view.state.selection.main.empty) { stop(); doWrap(view, "link"); return; }
    if (this.busy()) return;
    if (e.key === "Escape" && !mod && !e.shiftKey && view.state.selection.ranges.length === 1) {
      // 커서 블록 고르기
      const b = topBlockAt(docText(view), curLine(view));
      if (b) { stop(); selectBlocks(view, [b.start], b.start); }
      return;
    }
  }

  /** 고른 블록 지우기 — 편집 상태에서만(읽기 상태면 편집으로 바꾸지 않고 안내만). Ctrl+Z 로 되돌린다 */
  removeSelected() {
    const view = this.view;
    if (!isEditing(view.state)) { toast("읽기 상태예요. 더블클릭해 편집으로 바꾼 뒤 지울 수 있어요.", "warn", 3000); return false; }
    const ok = multiActions.remove(view);
    if (ok && !view.hasFocus) view.focus(); // 이어서 Ctrl+Z 가 편집기로 가게
    return ok;
  }
  /** 문서 단위 Delete: 고른 블록이 있고 초점이 글 칸·다른 편집기 밖일 때만 */
  docKey(e) {
    if (e.defaultPrevented || isImeKeyEvent(e) || (e.key !== "Delete" && e.key !== "Backspace")) return;
    if (e.ctrlKey || e.metaKey || e.altKey || !selected(this.view).length || !this.view.dom.isConnected) return;
    const t = e.target;
    if (t instanceof Element && (this.view.contentDOM.contains(t) || t.closest("input, textarea, select, [contenteditable=true], .cm-editor, .dialog, .menu"))) return;
    e.preventDefault();
    this.removeSelected();
  }

  /** Shift+↑↓: 고른 블록을 넓히거나 줄인다(닻 기준) */
  extend(dir) {
    const view = this.view;
    const st = view.state.field(blockSelField);
    const blocks = parseBlocks(docText(view)).blocks.filter((b) => b.kind !== "frontmatter");
    const idx = st.starts.map((s) => blocks.findIndex((b) => b.start === s)).filter((k) => k >= 0);
    if (!idx.length) return;
    const ai = Math.max(0, blocks.findIndex((b) => b.start === st.anchor));
    let lo = Math.min(...idx), hi = Math.max(...idx);
    if (dir < 0) { if (hi > ai) hi--; else lo = Math.max(0, lo - 1); }
    else { if (lo < ai) lo++; else hi = Math.min(blocks.length - 1, hi + 1); }
    const starts = blocks.slice(lo, hi + 1).map((b) => b.start);
    selectBlocks(view, starts, st.anchor);
    view.dispatch({ effects: EditorView.scrollIntoView(view.state.doc.line((dir < 0 ? starts[0] : starts[starts.length - 1]) + 1).from) });
  }
  /** ↑↓: 고른 블록 하나를 위·아래 블록으로 */
  step(dir) {
    const view = this.view;
    const st = view.state.field(blockSelField);
    const blocks = parseBlocks(docText(view)).blocks.filter((b) => b.kind !== "frontmatter");
    const k = blocks.findIndex((b) => b.start === (dir < 0 ? st.starts[0] : st.starts[st.starts.length - 1]));
    const n = Math.max(0, Math.min(blocks.length - 1, k + dir));
    if (blocks[n]) selectBlocks(view, [blocks[n].start], blocks[n].start);
  }

  mdown(e) {
    const view = this.view;
    if (e.button !== 0 || !(e.target instanceof Element) || view.contentDOM.contains(e.target)) return;
    const area = view.dom.closest(".doc-scroll") || view.scrollDOM;
    if (!area.contains(e.target) || e.target.closest(".cm-block-handle, .cm-block-plus, .nb-formatbar, .cm-tooltip, .cm-panels, .cm-gutters, .cm-widgetBuffer, .cm-lp-props, .cm-lp-card, .cm-lp-columns, .nb-pop, button, input, textarea, select, a, [contenteditable]")) return;
    const vr = view.dom.getBoundingClientRect(), ar = area.getBoundingClientRect();
    if (e.clientY < vr.top || e.clientY > vr.bottom || e.clientX > ar.right - 16) return; // 편집기 높이 밖·스크롤 막대
    this.drag = { x: e.clientX, y: e.clientY, on: false };
    document.addEventListener("mousemove", this.onMove);
    document.addEventListener("mouseup", this.onUp);
    e.preventDefault();
    if (selected(view).length) selectBlocks(view, null);
  }
  mmove(e) {
    const d = this.drag;
    if (!d) return;
    if (!d.on && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) return;
    d.on = true;
    const view = this.view;
    const dom = view.dom.getBoundingClientRect();
    const x1 = Math.min(d.x, e.clientX), x2 = Math.max(d.x, e.clientX), y1 = Math.min(d.y, e.clientY), y2 = Math.max(d.y, e.clientY);
    Object.assign(this.box.style, { left: x1 - dom.left + "px", top: y1 - dom.top + "px", width: x2 - x1 + "px", height: y2 - y1 + "px" });
    this.box.classList.add("is-on");
    const cr = view.contentDOM.getBoundingClientRect();
    const at = (y) => view.posAtCoords({ x: cr.left + 4, y: Math.max(cr.top + 1, Math.min(cr.bottom - 1, y)) }, false);
    const pa = at(y1), pb = at(y2);
    if (pa === null || pb === null) return;
    const la = view.state.doc.lineAt(pa).number - 1, lb = view.state.doc.lineAt(pb).number - 1;
    const list = topBlocksIn(docText(view), la, lb);
    selectBlocks(view, list.map((b) => b.start), list.length ? list[0].start : -1);
  }
  mup() {
    document.removeEventListener("mousemove", this.onMove);
    document.removeEventListener("mouseup", this.onUp);
    const d = this.drag;
    this.drag = null;
    this.box.classList.remove("is-on");
    if (d && d.on) this.view.focus();
  }
}

/** 편집기 확장 묶음(handle.js 의 blockHandle 이 같이 넣는다) */
export function notionUi() {
  return [blockSelField, ViewPlugin.fromClass(NotionKeys), ViewPlugin.fromClass(FormatBar)];
}
