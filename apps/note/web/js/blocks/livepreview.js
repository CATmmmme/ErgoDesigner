// 실시간 미리보기(2차 A, 3차 B 다시 짬): 커서가 없는 줄은 md 기호를 숨기고 꾸며 보이고, 커서 줄은 원문 그대로.
// 구조(3차 B, 큰 노트 입력 지연 때문에):
//  - 블록 자리(StateField): 접힌 토글 몸통·열·목차·도식(Mermaid)·수식·진행도·버튼·카드 줄(끼움·그림·파일·페이지·북마크)·머리말 속성.
//    블록 꾸밈은 CodeMirror 규칙상 StateField 에서만 낼 수 있다. 위젯은 '원문 고치기' 단추로만 원문이 된다(editstate.js),
//    접힌 토글 몸통만 커서가 들어가면 보인다. 읽기 상태(editstate)에서는 커서 줄도 꾸민 그대로.
//  - 줄 꾸밈(ViewPlugin): 화면에 보이는 줄만 lineOps 로 꾸민다(5,000줄 노트도 보이는 수십 줄만).
// 노트 글은 textContent·createElementNS 로만 넣는다. 끼움·그림은 앱이 읽기 화면과 같은 길(정화된 HTML)로 그린다(host.renderInto).
import { isImeKeyEvent } from "../ime.js";
import { StateField, EditorState, EditorSelection, EditorView, Decoration, WidgetType, ViewPlugin } from "../../vendor/codemirror/codemirror-6.bundle.js";
import { scanDoc, lineOps, inlineOps, CALLOUT_TITLES } from "./livescan.js";
import { toggleFoldLine } from "./model.js";
import { tocEntries, taskProgress, setCalloutIcon, bookmarkParts } from "./notion.js";
import { renderMath } from "./tex.js"; // 4차: KaTeX
import { renderDiagram } from "./diagram.js";
import { editDiagramFence } from "./diagram-edit.js";
import { pickEmoji } from "./emoji.js";
import { blockHost } from "./host.js";
import { progressDom, fillPageCard } from "./preview3.js";
import { colItems, setOpenWidths } from "./columns.js";
import { parseFrontmatter } from "../links.js";
import { mountButtonBox } from "../db/mount.js";
import { TableWidget } from "./tablewidget.js";
import { enhanceImageCard, enableImagePick } from "./imagecard.js";
import { enableEmbedEdit } from "./embededit.js";
import { openRaw, setEditing, isEditing, editingField, nextOpen, isOpen, isRawEdit, rawEditField } from "./editstate.js";
import { el } from "../dom.js";
import { markSpans, clampHead, guardInsert, guardDelete } from "./markguard.js";
import { evalCalc } from "./calc.js";
import { calcBoxDom, calcToolbarDom, calcResolver, knobParts } from "./calcview.js";

const CALLOUT_ICONS = { note: "✎", tip: "💡", warning: "⚠", info: "ℹ", danger: "⛔", question: "?", todo: "☐", example: "▤", card: "🗂", "card-page": "📄" };
/** 머리말 중 페이지 설정(속성 칸에 안 보임) */
export const PAGE_KEYS = new Set(["icon", "cover", "font", "small", "full", "wide", "banner", "cssclasses"]);

/** 접기 단추를 누르면 그 줄의 -/+ 를 바꾼다 */
function toggleAt(view, pos) {
  const line = view.state.doc.lineAt(pos);
  const t = toggleFoldLine(line.text);
  if (t === null) return false;
  view.dispatch({ changes: { from: line.from, to: line.to, insert: t }, userEvent: "input.fold" });
  return true;
}

function foldButton(view, fold, host) {
  const b = el("button", "cm-lp-fold" + (fold === "-" ? " is-folded" : ""));
  b.type = "button";
  b.setAttribute("aria-label", fold === "-" ? "펼치기" : "접기");
  b.setAttribute("aria-expanded", fold === "-" ? "false" : "true");
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); toggleAt(view, view.posAtDOM(host)); });
  return b;
}

/** 위젯을 누르면 그 자리 원문으로(커서를 line 줄 처음에) */
function editAt(view, dom, lineOffset = 0) {
  const pos = view.posAtDOM(dom);
  const ln = view.state.doc.lineAt(pos).number;
  const target = view.state.doc.line(Math.min(view.state.doc.lines, ln + lineOffset));
  view.dispatch({ selection: { anchor: target.from }, effects: [setEditing.of(true), openRaw.of(target.from)], scrollIntoView: true });
  view.focus();
}
function editButton(view, wrap, label = "원문 고치기", lineOffset = 0) {
  const b = el("button", "cm-lp-edit", "✎");
  b.type = "button";
  b.title = label;
  b.setAttribute("aria-label", label);
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); editAt(view, wrap, lineOffset); });
  return b;
}

class CheckWidget extends WidgetType {
  constructor(checked) { super(); this.checked = checked; }
  eq(o) { return o.checked === this.checked; }
  toDOM(view) {
    const box = el("input", "cm-lp-check");
    box.type = "checkbox";
    box.checked = this.checked;
    box.setAttribute("aria-label", "할 일 끝냄");
    box.addEventListener("mousedown", (e) => e.preventDefault());
    box.addEventListener("click", (e) => {
      e.preventDefault();
      const pos = view.posAtDOM(box);
      const line = view.state.doc.lineAt(pos);
      const m = /^( *(?:> ?)?)( *)([-*+]|\d{1,9}[.)]) +\[([ xX])\]/.exec(line.text);
      if (!m) return;
      const at = line.from + m[0].length - 2;
      view.dispatch({ changes: { from: at, to: at + 1, insert: m[4] === " " ? "x" : " " }, userEvent: "input.check" });
    });
    return box;
  }
  ignoreEvent() { return true; }
}

class BulletWidget extends WidgetType {
  constructor(depth) { super(); this.depth = depth; }
  eq(o) { return o.depth === this.depth; }
  toDOM() { return el("span", "cm-lp-bullet", ["•", "◦", "▪"][this.depth % 3]); }
}

class HrWidget extends WidgetType {
  eq() { return true; }
  toDOM() { const s = el("span", "cm-lp-hr-line"); s.setAttribute("aria-hidden", "true"); return s; }
}

class CalloutHeadWidget extends WidgetType {
  constructor(w) { super(); this.w = w; this.key = [w.kind, w.fold, w.empty, w.icon, w.th].join("|"); }
  eq(o) { return o.key === this.key; }
  toDOM(view) {
    const w = this.w;
    const s = el("span", "cm-lp-callout-mark" + (w.th ? " is-toggle-heading" : ""));
    s.dataset.callout = w.kind;
    if (w.fold) s.append(foldButton(view, w.fold, s));
    if (!w.th) {
      // 아이콘(3차 B): 누르면 이모지 고르기 → 머리 줄 [!종류|아이콘]
      const ib = el("button", "cm-lp-callout-icon" + (w.icon ? " has-icon" : ""), w.icon || CALLOUT_ICONS[w.kind] || "!");
      ib.type = "button";
      ib.title = "아이콘 바꾸기";
      ib.setAttribute("aria-label", "콜아웃 아이콘 바꾸기");
      ib.addEventListener("mousedown", (e) => e.preventDefault());
      ib.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        const r = ib.getBoundingClientRect();
        pickEmoji(r.left, r.bottom + 4, (icon) => {
          const line = view.state.doc.lineAt(view.posAtDOM(s));
          const t = setCalloutIcon(line.text, icon);
          if (t !== null && t !== line.text) view.dispatch({ changes: { from: line.from, to: line.to, insert: t }, userEvent: "input.icon" });
          view.focus();
        }, { current: w.icon });
      });
      s.append(ib);
      if (w.empty) s.append(el("span", "cm-lp-callout-title" + (w.kind === "card" || w.kind === "card-page" ? " is-placeholder" : ""), CALLOUT_TITLES[w.kind] || w.kind));
    } else if (w.empty) s.append(el("span", "cm-lp-callout-title is-placeholder", "제목 없음"));
    return s;
  }
  ignoreEvent(e) { return !!(e.target && e.target.closest && e.target.closest("button")); }
}

/** 커서 줄(원문 보임)에도 접기 단추는 남긴다 */
class FoldButtonWidget extends WidgetType {
  constructor(fold) { super(); this.fold = fold; }
  eq(o) { return o.fold === this.fold; }
  toDOM(view) { const s = el("span", "cm-lp-fold-wrap"); s.append(foldButton(view, this.fold, s)); return s; }
}

/** 열 글을 보이는 글로(md 기호 뺌) — textContent 로만 */
function plain(text) {
  const { hide } = inlineOps(text);
  const cut = new Array(text.length).fill(false);
  for (const [a, b] of hide) for (let k = a; k < b; k++) cut[k] = true;
  let s = "";
  for (let k = 0; k < text.length; k++) if (!cut[k]) s += text[k];
  return s;
}

/** 앱 없이(시험·내보내기 전) 열 글을 간단히 */
function miniInto(box, text) {
  for (const raw of text.split("\n")) {
    if (!raw.trim()) continue;
    let m;
    if ((m = /^ {0,3}(#{1,6})[ \t]+(.*)$/.exec(raw))) box.append(el("div", "cm-lp-mini-h" + Math.min(3, m[1].length), plain(m[2])));
    else if ((m = /^ *[-*+] +\[([ xX])\] +(.*)$/.exec(raw))) box.append(el("div", "cm-lp-mini-li", (m[1] === " " ? "☐ " : "☑ ") + plain(m[2])));
    else if ((m = /^ *(?:[-*+]|\d{1,9}[.)]) +(.*)$/.exec(raw))) box.append(el("div", "cm-lp-mini-li", "• " + plain(m[1])));
    else box.append(el("div", "cm-lp-mini-p", plain(raw.trim())));
  }
}

/** 위젯 속 링크 누르기 → 앱이 연다 */
function linkClicks(box, path) {
  box.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest("a");
    if (!a) return;
    e.preventDefault();
    const host = blockHost();
    if (a.classList.contains("internal-link")) { if (host.openLink) host.openLink(a.dataset.href, path, e.ctrlKey || e.metaKey); }
    else if (a.classList.contains("external-link") && /^https?:/i.test(a.href)) window.open(a.href, "_blank", "noopener,noreferrer");
  });
}

/**
 * 열(사용자 2026-10-24 "끌어서 양옆으로"): 열마다 블록을 읽기 화면 그대로 그리고, 블록마다 ⋮⋮ 손잡이(끌기·메뉴는 handle.js 가
 * nb-col-drag 이벤트로 받는다). 열 사이 경계를 끌면 폭이 바뀌고 여는 줄 w=… 에 저장. 더블클릭은 그 블록 원문.
 */
class ColumnsWidget extends WidgetType {
  constructor(s, path) {
    super();
    this.start = s.start;
    this.parts = s.parts ? s.parts.map((p) => ({ text: p.text, rel: p.base - s.start })) : s.cols.map((t) => ({ text: t, rel: 1 }));
    this.widths = s.widths || null;
    this.path = path;
    this.key = JSON.stringify([this.parts, this.widths, path]);
  }
  eq(o) { return o.key === this.key; }
  get estimatedHeight() { return 120; }
  toDOM(view) {
    const host = blockHost();
    const wrap = el("div", "cm-lp-columns");
    wrap.setAttribute("role", "group");
    wrap.setAttribute("aria-label", `열 ${this.parts.length}개`);
    const fire = (phase, e, k, j, grip) => view.dom.dispatchEvent(new CustomEvent("nb-col-drag", { detail: { phase, x: e.clientX, y: e.clientY, col: k, item: j, wrap, grip } }));
    const cols = [];
    this.parts.forEach((p, k) => {
      if (k) wrap.append(this.sizer(view, wrap, cols, k));
      const col = el("div", "cm-lp-col" + (this.widths ? " nb-cw-" + this.widths[k] : ""));
      col.dataset.col = String(k);
      if (this.widths) col.style.flexGrow = String(this.widths[k]); // 5 단위가 아닌 손글 폭도(CSSOM 은 CSP 통과)
      const lines = p.text.split("\n");
      colItems(lines).forEach((it, j) => {
        const item = el("div", "cm-lp-colitem");
        item.dataset.item = String(j);
        const grip = el("button", "cm-lp-colgrip", "⋮⋮");
        grip.type = "button";
        grip.title = "끌어서 옮기기 · 눌러서 메뉴";
        grip.setAttribute("aria-label", "열 안 블록 손잡이 — 끌어서 옮기기, 눌러서 메뉴");
        grip.addEventListener("mousedown", (e) => e.preventDefault());
        grip.addEventListener("pointerdown", (e) => {
          if (e.button !== 0) return;
          e.preventDefault(); e.stopPropagation();
          try { grip.setPointerCapture(e.pointerId); } catch { /* 시험 환경 */ }
          fire("down", e, k, j, grip);
        });
        grip.addEventListener("pointermove", (e) => fire("move", e, k, j, grip));
        grip.addEventListener("pointerup", (e) => { try { grip.releasePointerCapture(e.pointerId); } catch { /* 이미 놓음 */ } fire("up", e, k, j, grip); });
        grip.addEventListener("pointercancel", (e) => fire("cancel", e, k, j, grip));
        grip.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); const r = grip.getBoundingClientRect(); fire("menu", { clientX: r.left, clientY: r.bottom }, k, j, grip); } });
        const body = el("div", "preview cm-lp-colbody");
        const md = lines.slice(it.start, it.end + 1).join("\n");
        if (host.renderInto) Promise.resolve(host.renderInto(body, md, this.path)).then(() => view.requestMeasure(), () => { body.textContent = md; });
        else miniInto(body, md);
        linkClicks(body, this.path);
        const off = p.rel + it.start;
        // 더블클릭 = 그 블록 원문은 '원문 수정' 켬일 때만(사용자 2026-10-25 — 끔이면 글 고르기만)
        body.addEventListener("dblclick", (e) => { if (!isRawEdit(view.state)) return; e.preventDefault(); editAt(view, wrap, off); });
        item.append(grip, body);
        col.append(item);
      });
      cols.push(col);
      wrap.append(col);
    });
    wrap.append(editButton(view, wrap, "열 원문 고치기", 1));
    nativeCopy(wrap);
    return wrap;
  }
  /** 열 경계: 끌면 양옆 두 열 폭만 바뀌고, 놓으면 여는 줄에 w=… */
  sizer(view, wrap, cols, k) {
    const bar = el("div", "cm-lp-colsize");
    bar.setAttribute("role", "separator");
    bar.setAttribute("aria-orientation", "vertical");
    bar.title = "끌어서 열 폭 바꾸기";
    let st = null;
    bar.addEventListener("mousedown", (e) => e.preventDefault());
    bar.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault(); e.stopPropagation();
      try { bar.setPointerCapture(e.pointerId); } catch { /* 시험 환경 */ }
      st = { x: e.clientX, w: cols.map((c) => c.getBoundingClientRect().width) };
      wrap.classList.add("is-sizing");
    });
    bar.addEventListener("pointermove", (e) => {
      if (!st) return;
      const min = Math.max(24, (st.w[k - 1] + st.w[k]) * 0.1);
      const dx = Math.max(min - st.w[k - 1], Math.min(st.w[k] - min, e.clientX - st.x));
      st.now = st.w.slice();
      st.now[k - 1] += dx; st.now[k] -= dx;
      cols.forEach((c, i) => { c.style.flexGrow = String(st.now[i]); }); // CSSOM(CSP 통과) — 끄는 동안만
    });
    const end = (e, keep) => {
      if (!st) return;
      try { bar.releasePointerCapture(e.pointerId); } catch { /* 이미 놓음 */ }
      const ws = st.now;
      st = null;
      wrap.classList.remove("is-sizing");
      const reset = () => cols.forEach((c, i) => { c.style.flexGrow = this.widths ? String(this.widths[i]) : ""; });
      if (!keep || !ws) { reset(); return; }
      const line = view.state.doc.lineAt(view.posAtDOM(wrap));
      const t = setOpenWidths(line.text, ws);
      if (t !== line.text) view.dispatch({ changes: { from: line.from, to: line.to, insert: t }, userEvent: "input.colwidth" });
      else reset();
    };
    bar.addEventListener("pointerup", (e) => end(e, true));
    bar.addEventListener("pointercancel", (e) => end(e, false));
    return bar;
  }
  ignoreEvent() { return true; }
}

/** 위젯 안 글을 고른 채 복사하면 브라우저 기본 복사(보이는 글) — 편집기 복사(원문)로 가지 않게 */
function nativeCopy(wrap) {
  wrap.addEventListener("copy", (e) => {
    const sel = wrap.ownerDocument.getSelection();
    if (sel && !sel.isCollapsed && wrap.contains(sel.anchorNode) && wrap.contains(sel.focusNode)) e.stopPropagation();
  });
}

/**
 * 글 카드(> [!card|아이콘] 제목 + > 본문) — 사용자 2026-10-25 "카드는 더블클릭해도 원문 고치기가 안뜨게, 원문 고치기 버튼 눌러야만".
 * 읽기 화면과 같은 길로 통째 그린다. 누르기·더블클릭·화살표로는 원문이 열리지 않고 '원문 고치기' 단추·우클릭·Enter 로만.
 * 안의 글 고르기·복사·링크 누르기는 된다. 아이콘은 그 자리에서 바꾼다.
 */
class CardBoxWidget extends WidgetType {
  constructor(s, path) { super(); this.source = s.source; this.path = path; this.key = s.source + "\u0000" + path; }
  eq(o) { return o.key === this.key; }
  get estimatedHeight() { return 48 + 24 * this.source.split("\n").length; }
  toDOM(view) {
    const host = blockHost();
    const wrap = el("div", "cm-lp-cardwidget");
    const body = el("div", "preview cm-lp-cardbody");
    if (host.renderInto) Promise.resolve(host.renderInto(body, this.source, this.path)).then(() => { this.iconButton(view, wrap, body); view.requestMeasure(); }, () => { body.textContent = this.source; });
    else miniInto(body, this.source.split("\n").map((t) => t.replace(/^ {0,3}> ?(\[![\w-]+(\|[^\]]*)?\][+-]? ?)?/, "")).join("\n"));
    linkClicks(body, this.path);
    nativeCopy(wrap);
    wrap.append(body, editButton(view, wrap, "원문 고치기", 0));
    return wrap;
  }
  /** 읽기 화면이 그린 아이콘 자리를 '아이콘 바꾸기' 단추로 */
  iconButton(view, wrap, body) {
    const span = body.querySelector(".callout-icon");
    if (!span) return;
    const ib = el("button", "cm-lp-callout-icon has-icon", span.textContent);
    ib.type = "button";
    ib.title = "아이콘 바꾸기";
    ib.setAttribute("aria-label", "카드 아이콘 바꾸기");
    ib.addEventListener("mousedown", (e) => e.preventDefault());
    ib.addEventListener("click", (e) => {
      e.preventDefault(); e.stopPropagation();
      const r = ib.getBoundingClientRect();
      pickEmoji(r.left, r.bottom + 4, (icon) => {
        const line = view.state.doc.lineAt(view.posAtDOM(wrap));
        const t = setCalloutIcon(line.text, icon);
        if (t !== null && t !== line.text) view.dispatch({ changes: { from: line.from, to: line.to, insert: t }, userEvent: "input.icon" });
        view.focus();
      }, { current: span.textContent });
    });
    span.replaceWith(ib);
  }
  ignoreEvent() { return true; }
}

/** 페이지 카드(> [!card-page] [[노트]]) — 홈 '최근 본 페이지' 카드 모양, 누르면 열기 */
class PageCardWidget extends WidgetType {
  constructor(s, path) { super(); this.s = s; this.path = path; this.key = [s.target, s.alias, s.icon, path].join("|"); }
  eq(o) { return o.key === this.key; }
  get estimatedHeight() { return 96; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-pagecard");
    const b = el("button", "nb-pagecard");
    b.type = "button";
    fillPageCard(b, this.s, this.path);
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); const h = blockHost(); if (h.openLink) h.openLink(this.s.target, this.path, e.ctrlKey || e.metaKey); });
    wrap.append(b, editButton(view, wrap, "원문 고치기", 0));
    return wrap;
  }
  ignoreEvent() { return true; }
}

/** 목차: 누르면 그 제목으로 */
class TocWidget extends WidgetType {
  constructor(entries) { super(); this.entries = entries; this.key = JSON.stringify(entries); }
  eq(o) { return o.key === this.key; }
  toDOM(view) {
    const wrap = el("nav", "cm-lp-toc nb-toc");
    wrap.setAttribute("aria-label", "목차");
    if (!this.entries.length) wrap.append(el("div", "nb-toc-empty", "제목을 넣으면 여기에 목차가 생겨요."));
    for (const t of this.entries) {
      const b = el("button", "nb-toc-item nb-toc-l" + t.level, t.text || "(제목 없음)");
      b.type = "button";
      b.addEventListener("mousedown", (e) => e.preventDefault());
      b.addEventListener("click", (e) => {
        e.preventDefault();
        const line = view.state.doc.line(Math.min(view.state.doc.lines, t.line + 1));
        view.dispatch({ selection: { anchor: line.to }, effects: EditorView.scrollIntoView(line.from, { y: "start" }) });
        view.focus();
      });
      wrap.append(b);
    }
    wrap.append(editButton(view, wrap, "목차 원문 고치기", 1));
    return wrap;
  }
  ignoreEvent() { return true; }
}

class ProgressWidget extends WidgetType {
  constructor(p) { super(); this.p = p; }
  eq(o) { return o.p.done === this.p.done && o.p.total === this.p.total; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-progress");
    wrap.append(progressDom(this.p.done, this.p.total), editButton(view, wrap, "진행도 원문 고치기", 1));
    return wrap;
  }
  ignoreEvent() { return true; }
}

class DiagramWidget extends WidgetType {
  constructor(source, lang = "mermaid") { super(); this.source = source; this.lang = lang; }
  eq(o) { return o.source === this.source && o.lang === this.lang; }
  get estimatedHeight() { return 240; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-diagram nb-diagram");
    const box = el("div", "nb-diagram-box");
    renderDiagram(box, this.source);
    wrap.append(box, editButton(view, wrap, "도식 원문 고치기", 1));
    // ```diagram 만 GUI 고치기 창(단추·더블클릭). ```mermaid 는 그대로(사용자 2026-10-24 "머메이드는 냅두고")
    if (this.lang === "diagram") {
      const open = () => editDiagramFence(view, view.posAtDOM(wrap));
      const b = el("button", "cm-lp-edit cm-lp-dgedit", "도식 고치기");
      b.type = "button";
      b.title = "도식 고치기(더블클릭)";
      b.setAttribute("aria-label", "도식 고치기");
      b.addEventListener("mousedown", (e) => e.preventDefault());
      b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); open(); });
      wrap.append(b);
      wrap.addEventListener("dblclick", (e) => { if (e.target.closest && e.target.closest(".cm-lp-edit")) return; e.preventDefault(); e.stopPropagation(); open(); });
    }
    return wrap;
  }
  ignoreEvent() { return true; }
}

class MathWidget extends WidgetType {
  constructor(source) { super(); this.source = source; }
  eq(o) { return o.source === this.source; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-math nb-math-block");
    const box = el("div", "nb-math");
    renderMath(box, this.source, true);
    wrap.append(box, editButton(view, wrap, "수식 원문 고치기", 0));
    return wrap;
  }
  ignoreEvent() { return true; }
}

/** 줄 안 수식 $…$(커서 없는 줄) */
class InlineMathWidget extends WidgetType {
  constructor(source) { super(); this.source = source; }
  eq(o) { return o.source === this.source; }
  toDOM() { return renderMath(el("span", "nb-math cm-lp-math-inline"), this.source, false); }
}

/** 값 손잡이: 누른 순간 펜스 몸통 i번째 줄을 잡고, 끄는 동안 그 줄의 수만 바꾼다 */
export function calcKnob(view, dom, raw, src, i) {
  const doc = view.state.doc;
  let open = doc.lineAt(view.posAtDOM(dom)).number;
  if (raw) while (open > 1 && !/^ {0,3}(`{3,}|~{3,})\s*calc\b/.test(doc.line(open).text)) open--;
  const no = open + 1 + i;
  if (no > doc.lines || doc.line(no).text !== src) return null;
  let expect = src; // 끄는 사이 다른 변경으로 줄이 밀렸으면 다른 변수를 고치지 않고 멈춘다
  return (num) => {
    if (no > view.state.doc.lines) return;
    const line = view.state.doc.line(no), kp = knobParts(line.text);
    if (!kp || line.text !== expect) return;
    expect = kp[0] + num + kp[2];
    const from = line.from + kp[0].length;
    view.dispatch({ changes: { from, to: from + kp[1].length, insert: num }, userEvent: "input.calc" });
  };
}

/** 이 위젯 자리의 calc 펜스 몸통 끝(마지막 몸통 줄 끝, 몸통이 없으면 여는 줄 끝 + 새 줄) */
export function calcInsertPos(view, dom) {
  const doc = view.state.doc;
  const open = doc.lineAt(view.posAtDOM(dom));
  const f = /^ {0,3}(`{3,}|~{3,})/.exec(open.text)?.[1] || "```";
  const close = new RegExp("^ {0,3}" + f[0] + "{" + f.length + ",}\\s*$"); // 같은 문자·그 이상 길이(CommonMark 4.5, calc.js calcFences 와 같음)
  let n = open.number;
  while (n < doc.lines && !close.test(doc.line(n + 1).text)) n++;
  return n === open.number ? { pos: open.to, pre: "\n" } : { pos: doc.line(n).to, pre: "" };
}

/** ```calc 결과(식·대입·결과) + 수식 도구막대. raw: 원문을 고치는 중(펜스 아래에 붙음) */
class CalcWidget extends WidgetType {
  constructor(lines, raw) { super(); this.lines = lines || []; this.raw = raw; this.key = JSON.stringify(this.lines); }
  eq(o) { return o.raw === this.raw && o.key === this.key; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-calc" + (this.raw ? " is-raw" : ""));
    const pick = (t) => {
      const sel = view.state.selection.main;
      // 원문 고치는 중이면 커서 자리, 아니면 펜스 마지막 줄 끝에 넣고 원문을 연다
      if (this.raw) {
        view.dispatch({ changes: { from: sel.from, to: sel.to, insert: t.text }, selection: { anchor: sel.from + t.caret }, userEvent: "input.calc" });
      } else {
        const { pos, pre } = calcInsertPos(view, wrap);
        const at = pos + pre.length;
        view.dispatch({ changes: { from: pos, insert: pre + t.text }, selection: { anchor: at + t.caret }, effects: [setEditing.of(true), openRaw.of(pos)], userEvent: "input.calc", scrollIntoView: true });
      }
      view.focus();
    };
    const knob = (i) => calcKnob(view, wrap, this.raw, this.lines[i].src, i);
    wrap.append(calcToolbarDom(document, pick), calcBoxDom(document, this.lines, knob));
    if (!this.raw) wrap.append(editButton(view, wrap, "계산식 원문 고치기", 1));
    return wrap;
  }
  ignoreEvent() { return true; }
}

class ButtonWidget extends WidgetType {
  constructor(source) { super(); this.source = source; }
  eq(o) { return o.source === this.source; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-button");
    const box = el("div", "nb-button-box");
    try { mountButtonBox(box, this.source, blockHost().currentPath?.() || ""); } catch { box.textContent = "버튼을 붙이지 못했어요."; }
    wrap.append(box, editButton(view, wrap, "버튼 원문 고치기", 1));
    return wrap;
  }
  ignoreEvent() { return true; }
}

/** 꾸미는 홈 블록(```home-recent 등, 사용자 2026-10-25): 그리기는 앱 고리, 원문은 '원문 고치기' 단추로만 */
class HomeWidget extends WidgetType {
  constructor(source, lang) { super(); this.source = source; this.lang = lang; }
  eq(o) { return o.source === this.source && o.lang === this.lang; }
  get estimatedHeight() { return 160; }
  toDOM(view) {
    const wrap = el("div", "cm-lp-home");
    const box = el("div", "home-block-box");
    const host = blockHost();
    if (host.renderHomeBlock) { try { host.renderHomeBlock(box, this.lang, this.source); } catch { box.textContent = "홈 블록을 그리지 못했어요."; } }
    else box.textContent = this.lang;
    wrap.append(box, editButton(view, wrap, "홈 블록 원문 고치기", 1));
    return wrap;
  }
  ignoreEvent() { return true; }
}

/** 카드 줄: 끼움(![[노트]]·![[노트#^id]])·그림·파일·페이지·북마크 */
class CardWidget extends WidgetType {
  constructor(card, text, path) { super(); this.card = card; this.text = text; this.path = path; }
  eq(o) { return o.text === this.text && o.path === this.path; }
  get estimatedHeight() { return this.card.type === "embed" ? 140 : this.card.type === "image" ? 220 : 56; }
  toDOM(view) {
    const c = this.card, host = blockHost();
    const mk = c.marks || {};
    const wrap = el("div", `cm-lp-card nb-card nb-card-${c.type}` + (mk.width ? " nb-" + mk.width : "") + (mk.align ? " nb-align-" + mk.align : "") + (mk.fg ? " nc-fg-" + mk.fg : "") + (mk.bg ? " nc-bg-" + mk.bg : ""));
    const open = (target, e) => host.openLink && host.openLink(target, this.path, e.ctrlKey || e.metaKey);
    if (c.type === "embed" || c.type === "image") {
      const head = c.type === "embed" ? el("div", "nb-embed-head") : null;
      if (head) {
        const a = el("button", "nb-embed-title", c.target + (c.sub ? " › " + c.sub.replace(/^\^/, "^") : ""));
        a.type = "button";
        a.title = "노트 열기";
        a.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); open(c.target + (c.sub ? "#" + c.sub : ""), e); });
        head.append(el("span", "nb-embed-label", c.sub && c.sub.startsWith("^") ? "끼운 블록" : "끼운 노트"), a);
        wrap.append(head);
      }
      const body = el("div", c.type === "embed" ? "nb-embed-body" : "nb-image-body");
      wrap.append(body);
      // 사용자 2026-10-24: 그림은 모서리 끌어 크기·캡션·정렬, 끼운 블록은 더블클릭으로 원본 블록 고치기
      const lineOf = () => { try { const l = view.state.doc.lineAt(view.posAtDOM(wrap)); return { from: l.from, to: l.to, text: l.text }; } catch { return null; } };
      const writeLine = (t) => { const l = lineOf(); if (l && t !== l.text) view.dispatch({ changes: { from: l.from, to: l.to, insert: t }, userEvent: "input.image" }); };
      const afterRender = c.type === "image" ? () => enhanceImageCard(wrap, body, c, { lineOf, write: writeLine })() : null;
      if (c.type === "embed") enableEmbedEdit(wrap, body, c, this.path, host);
      else enableImagePick(wrap, view, lineOf);
      if (host.renderInto) {
        Promise.resolve(host.renderInto(body, this.text.replace(/[ \t]*\{[^}]*\}[ \t]*$/, ""), this.path)).then(() => { if (afterRender) afterRender(); view.requestMeasure(); }, () => { body.textContent = "보이지 못했어요."; });
      } else body.textContent = c.target;
      body.addEventListener("click", (e) => {
        const a = e.target.closest && e.target.closest("a");
        if (!a) return;
        e.preventDefault();
        if (a.classList.contains("internal-link")) open(a.dataset.href, e);
        else if (a.classList.contains("external-link") && /^https?:/i.test(a.href)) window.open(a.href, "_blank", "noopener,noreferrer");
      });
    } else if (c.type === "page") {
      const info = host.pageInfo ? host.pageInfo(c.target, this.path) : null;
      const b = el("button", "nb-page-card");
      b.type = "button";
      b.append(el("span", "nb-page-icon", (info && info.icon) || "📄"), el("span", "nb-page-title", c.title || (info && info.title) || c.target));
      if (info === null && host.pageInfo) b.classList.add("is-unresolved");
      b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); open(c.target, e); });
      wrap.append(b);
    } else if (c.type === "bookmark") {
      const p = bookmarkParts(c.url);
      const b = el("button", "nb-bookmark");
      b.type = "button";
      b.append(el("span", "nb-bm-title", c.title || (p ? p.host : c.url)), el("span", "nb-bm-url", p ? p.host + (p.path === "/" ? "" : p.path) : c.url));
      b.title = p ? "새 창에서 열기" : "http·https 주소만 열어요";
      b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); if (p) window.open(c.url, "_blank", "noopener,noreferrer"); });
      wrap.append(b);
    } else if (c.type === "file") {
      const b = el("button", "nb-file-card");
      b.type = "button";
      const size = el("span", "nb-file-size", "");
      b.append(el("span", "nb-file-icon", "📎"), el("span", "nb-file-name", c.title || c.target), size);
      if (host.fileInfo) Promise.resolve(host.fileInfo(c.target, this.path)).then((f) => { if (f) size.textContent = f.sizeText || ""; else { size.textContent = "없는 파일"; b.classList.add("is-unresolved"); } }, () => {});
      b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); open(c.target, e); });
      wrap.append(b);
      // {.file} 표시 없는 PDF·소리·영상·csv 는 카드 밑에 보기(사용자 2026-10-25) — 그릴 게 없으면 카드만
      if (mk.kind !== "file" && host.fileEmbed) {
        const body = el("div", "fv-embed");
        wrap.append(body);
        Promise.resolve(host.fileEmbed(body, c.target + (c.sub ? "#" + c.sub : ""), this.path)).then((ok) => { if (!ok) body.remove(); view.requestMeasure(); }, () => body.remove());
      }
    }
    wrap.append(editButton(view, wrap, "원문 고치기", 0));
    return wrap;
  }
  ignoreEvent() { return true; }
}

/** | 표 | (노션식 칸 고치기 — tablewidget.js) + 원문 고치기 단추 */
class LpTableWidget extends TableWidget {
  constructor(source) { super(source, plain); }
  toDOM(view) { const w = super.toDOM(view); w.append(editButton(view, w, "표 원문 고치기", 0)); return w; }
}

/** 머리말 → 노션식 속성 칸(페이지 설정 키는 숨김) */
let fmOpen = true;
class PropsWidget extends WidgetType {
  constructor(raw) { super(); this.raw = raw; }
  eq(o) { return o.raw === this.raw; }
  toDOM(view) {
    const fm = parseFrontmatter(this.raw);
    const wrap = el("div", "cm-lp-props" + (fmOpen ? "" : " is-closed"));
    const head = el("div", "cm-lp-props-head");
    const tog = el("button", "cm-lp-props-toggle", (fmOpen ? "▾ " : "▸ ") + "속성");
    tog.type = "button";
    tog.setAttribute("aria-expanded", String(fmOpen));
    const entries = Object.entries(fm.data || {}).filter(([k]) => !PAGE_KEYS.has(k));
    const list = el("div", "cm-lp-props-list");
    tog.addEventListener("mousedown", (e) => e.preventDefault());
    tog.addEventListener("click", (e) => {
      e.preventDefault(); e.stopPropagation();
      fmOpen = !fmOpen;
      wrap.classList.toggle("is-closed", !fmOpen);
      tog.textContent = (fmOpen ? "▾ " : "▸ ") + "속성";
      tog.setAttribute("aria-expanded", String(fmOpen));
      view.requestMeasure();
    });
    const raw = el("button", "cm-lp-props-raw", "속성 원문 고치기");
    raw.type = "button";
    raw.addEventListener("mousedown", (e) => e.preventDefault());
    raw.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); editAt(view, wrap, 1); });
    head.append(tog, el("span", "cm-lp-props-count", entries.length ? `${entries.length}개` : ""), raw);
    if (fm.error) list.append(el("div", "cm-lp-props-err", "머리말을 읽지 못했어요: " + fm.error));
    if (!entries.length && !fm.error) list.append(el("div", "cm-lp-props-empty", "속성이 없어요."));
    for (const [k, v] of entries) {
      const row = el("div", "cm-lp-prop");
      const val = el("span", "cm-lp-prop-val");
      if (Array.isArray(v)) for (const x of v) val.append(el("span", "cm-lp-chip", String(x ?? "")));
      else if (typeof v === "boolean") val.append(el("span", "cm-lp-bool", v ? "☑ 예" : "☐ 아니오"));
      else val.textContent = v === null || v === undefined ? "" : typeof v === "object" ? JSON.stringify(v) : String(v);
      row.append(el("span", "cm-lp-prop-key", k), val);
      list.append(row);
    }
    wrap.append(head, list);
    return wrap;
  }
  ignoreEvent() { return true; }
}

const hideDeco = Decoration.replace({});
const markCache = new Map();
const lineCache = new Map();
const markDeco = (cls) => { if (!markCache.has(cls)) markCache.set(cls, Decoration.mark({ class: cls })); return markCache.get(cls); };
const lineDeco = (cls) => { if (!lineCache.has(cls)) lineCache.set(cls, Decoration.line({ class: cls })); return lineCache.get(cls); };

/** 커서·고른 범위가 걸친 줄 번호(0부터) — 범위 목록으로 */
function activeSpans(state) {
  if (!isEditing(state)) return []; // 읽기 상태: 한 번 눌러도 기호가 드러나지 않는다
  return state.selection.ranges.map((r) => [state.doc.lineAt(r.from).number - 1, state.doc.lineAt(r.to).number - 1]);
}
const hit = (spans, a, b) => spans.some(([x, y]) => x <= b && y >= a);

/** 자리 목록: 문서가 바뀔 때만 다시(카드·머리말 포함) */
function collectSpots(state, scan) {
  const raw = isRawEdit(state);
  let spots = scan.regions.map((r) => ({ ...r }));
  if (raw) spots = spots.filter((s) => s.type !== "cardbox");
  else {
    const boxes = spots.filter((s) => s.type === "cardbox");
    if (boxes.length) spots = spots.filter((s) => s.type === "cardbox" || !boxes.some((b) => s.start >= b.start && s.end <= b.end));
  }
  const n = scan.info.length;
  let fmEnd = -1;
  while (fmEnd + 1 < n && scan.info[fmEnd + 1].ctx === "fm") fmEnd++;
  if (fmEnd >= 1) spots.push({ type: "fm", start: 0, end: fmEnd, raw: scan.lines.slice(0, fmEnd + 1).join("\n") });
  for (let i = 0; i < n; i++) if (scan.info[i].card) spots.push({ type: "card", start: i, end: i, card: scan.info[i].card, text: scan.lines[i] });
  let text = null;
  const full = () => (text ??= state.doc.toString());
  for (const s of spots) {
    if (s.type === "toc") s.entries = tocEntries(full());
    else if (s.type === "progress") s.progress = taskProgress(full());
  }
  // 4차 계산식: 노트의 모든 calc 펜스를 위→아래로 한 번에(카드 안에 숨은 것도 변수는 이어짐)
  const calcs = scan.regions.filter((r) => r.type === "calc").sort((a, b) => a.start - b.start);
  if (calcs.length) {
    const r = evalCalc(calcs.map((c) => c.source), { path: blockHost().currentPath?.() || "", resolve: calcResolver() });
    const by = new Map(calcs.map((c, k) => [c.start, r.blocks[k]]));
    for (const s of spots) if (s.type === "calc") s.lines = by.get(s.start) || [];
  }
  return spots;
}

function widgetFor(s, path) {
  switch (s.type) {
    case "columns": return new ColumnsWidget(s, path);
    case "pagecard": return new PageCardWidget(s, path);
    case "toc": return new TocWidget(s.entries);
    case "progress": return new ProgressWidget(s.progress);
    case "mermaid": return new DiagramWidget(s.source, s.lang);
    case "math": return new MathWidget(s.source);
    case "calc": return new CalcWidget(s.lines, false);
    case "button": return new ButtonWidget(s.source);
    case "home": return new HomeWidget(s.source, s.lang);
    case "card": return new CardWidget(s.card, s.text, path);
    case "cardbox": return new CardBoxWidget(s, path);
    case "fm": return new PropsWidget(s.raw);
    case "table": return new LpTableWidget(s.source);
    default: return null; // fold: 숨김만
  }
}

/** 위젯 자리의 문서 범위 */
const spotRange = (state, s) => ({ from: state.doc.line(s.start + 1).from, to: state.doc.line(s.end + 1).to });
/** 이 자리를 원문으로 보이나: 접힌 토글 몸통은 커서가 닿으면, 위젯은 '원문 고치기'로 연 것만.
 *  원문 수정 켬(사용자 2026-10-25)이면 열(columns)도 예전처럼 커서가 닿으면 */
const isRawSpot = (state, s, spans, open) => (s.type === "fold" || (s.type === "columns" && isRawEdit(state)) ? hit(spans, s.start, s.end) || (s.type === "columns" && isOpen(open, spotRange(state, s))) : isOpen(open, spotRange(state, s)));
/** 숨긴 줄 끝 속성 자리(원문 수정 끔일 때만) — 문서 위치 [{from,to}] */
function markList(state, scan) {
  if (isRawEdit(state)) return [];
  const doc = state.doc;
  const out = [];
  scan.info.forEach((inf, i) => {
    if (!inf.mark || i >= doc.lines) return;
    const line = doc.line(i + 1);
    if (inf.mark[1] > inf.mark[0]) out.push({ from: line.from + inf.mark[0], to: line.from + inf.mark[1] });
  });
  return out;
}
const atomDeco = Decoration.mark({ class: "cm-lp-markatom" });
const atomSet = (marks) => Decoration.set(marks.map((m) => atomDeco.range(m.from, m.to)), true);

function buildBlocks(state, spots, spans, open) {
  const out = [];
  const path = blockHost().currentPath?.() || "";
  const shown = [];
  for (const s of spots) {
    const a = state.doc.line(s.start + 1).from, b = state.doc.line(s.end + 1).to;
    if (isRawSpot(state, s, spans, open)) {
      // 계산식 원문을 고치는 동안: 펜스 아래에 결과·도구막대를 띄운다(도구는 커서 자리에 넣음)
      if (s.type === "calc") out.push(Decoration.widget({ widget: new CalcWidget(s.lines, true), block: true, side: 1 }).range(b));
      continue;
    }
    const widget = widgetFor(s, path);
    out.push((widget ? Decoration.replace({ widget, block: true }) : Decoration.replace({ block: true })).range(a, b));
    shown.push([s.start, s.end]);
  }
  return { deco: Decoration.set(out, true), shown };
}
const spotKey = (state, spots, spans, open) => spots.map((s) => (isRawSpot(state, s, spans, open) ? 1 : 0)).join("");
const widgetRanges = (state, spots) => spots.filter((s) => s.type !== "fold").map((s) => spotRange(state, s));
const touchLines = (r, sel) => sel.ranges.some((x) => x.from <= r.to && x.to >= r.from);

/** 문서 분석 + 블록 자리(StateField) */
export const lpField = StateField.define({
  create(state) {
    const scan = scanDoc(state.doc.toString());
    const spots = collectSpots(state, scan);
    const spans = activeSpans(state);
    const marks = markList(state, scan);
    return { scan, spots, open: [], marks, atoms: atomSet(marks), key: spotKey(state, spots, spans, []), ...buildBlocks(state, spots, spans, []) };
  },
  update(v, tr) {
    if (!tr.docChanged && !tr.selection && !tr.effects.length) return v;
    const spans = activeSpans(tr.state);
    const rawChanged = isRawEdit(tr.startState) !== isRawEdit(tr.state);
    if (!tr.docChanged && !rawChanged) {
      const open = nextOpen(v.open, tr, widgetRanges(tr.state, v.spots), touchLines);
      const key = spotKey(tr.state, v.spots, spans, open);
      if (key === v.key) return open.join() === v.open.join() ? v : { ...v, open };
      return { ...v, open, key, ...buildBlocks(tr.state, v.spots, spans, open) };
    }
    const scan = tr.docChanged ? scanDoc(tr.state.doc.toString()) : v.scan;
    const spots = collectSpots(tr.state, scan);
    const open = nextOpen(v.open, tr, widgetRanges(tr.state, spots), touchLines);
    const marks = markList(tr.state, scan);
    return { scan, spots, open, marks, atoms: atomSet(marks), key: spotKey(tr.state, spots, spans, open), ...buildBlocks(tr.state, spots, spans, open) };
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

/** 보이는 줄만 꾸민다 */
function buildLines(view) {
  const { state } = view;
  const { scan, shown } = state.field(lpField);
  const spans = activeSpans(state);
  const raw = isRawEdit(state);
  const out = [];
  const covered = (i) => shown.some(([a, b]) => i >= a && i <= b);
  for (const { from, to } of view.visibleRanges) {
    let pos = from;
    while (pos <= to) {
      const line = state.doc.lineAt(pos);
      const i = line.number - 1;
      pos = line.to + 1;
      if (i >= scan.info.length || covered(i)) continue;
      const ops = lineOps(line.text, scan.info[i]);
      if (ops.cls.length) out.push(lineDeco(ops.cls.join(" ")).range(line.from));
      for (const [a, b, cls] of ops.marks) if (b > a) out.push(markDeco(cls).range(line.from + a, line.from + b));
      if (hit(spans, i, i)) {
        for (const w of ops.widgets) if (w.type === "callout-head" && w.fold) out.push(Decoration.widget({ widget: new FoldButtonWidget(w.fold), side: -1 }).range(line.from));
        // 사용자 2026-10-25: 앱 전용 속성({.pink .bg-pink})은 커서가 와도 숨김(원문 수정 켬이면 예전처럼 보임). 일반 md 기호는 그대로 보임
        const mk = scan.info[i].mark;
        if (mk && mk[1] > mk[0] && !raw) out.push(hideDeco.range(line.from + mk[0], line.from + mk[1]));
        continue;
      }
      for (const [a, b] of ops.hide) if (b > a) out.push(hideDeco.range(line.from + a, line.from + b));
      for (const w of ops.widgets) {
        let widget = null;
        if (w.type === "check") widget = new CheckWidget(w.checked);
        else if (w.type === "bullet") widget = new BulletWidget(w.depth);
        else if (w.type === "hr") widget = new HrWidget();
        else if (w.type === "callout-head") widget = new CalloutHeadWidget(w);
        else if (w.type === "math-inline") widget = new InlineMathWidget(w.source);
        if (widget && w.to > w.from) out.push(Decoration.replace({ widget }).range(line.from + w.from, line.from + w.to));
      }
    }
  }
  return Decoration.set(out, true);
}

const lineDecos = ViewPlugin.fromClass(class {
  constructor(view) { this.decorations = buildLines(view); }
  update(u) {
    if (u.docChanged || u.selectionSet || u.viewportChanged || u.startState.field(lpField) !== u.state.field(lpField) || u.startState.field(editingField, false) !== u.state.field(editingField, false) || u.startState.field(rawEditField, false) !== u.state.field(rawEditField, false)) this.decorations = buildLines(u.view);
  }
}, { decorations: (v) => v.decorations });

// ---------- 숨긴 속성 지키기·카드 Enter(사용자 2026-10-25, 원문 수정 끔일 때) — 규칙은 markguard.js ----------
const guardOn = (state) => isEditing(state) && !isRawEdit(state) && !!state.field(lpField, false);

/** 커서·입력·지우기가 숨긴 속성을 깨지 않게 */
const markFilter = EditorState.transactionFilter.of((tr) => {
  const st = tr.startState;
  if (!guardOn(st) || tr.isUserEvent("undo") || tr.isUserEvent("redo")) return tr;
  const marks = st.field(lpField).marks;
  if (!marks.length) return tr;
  if (tr.docChanged) {
    if (!tr.isUserEvent("input") && !tr.isUserEvent("delete")) return tr;
    const ch = [];
    tr.changes.iterChanges((fromA, toA, _fb, _tb, ins) => ch.push({ fromA, toA, ins: ins.toString() }));
    if (ch.length !== 1) return tr;
    const c = ch[0];
    const ue = tr.isUserEvent("delete") ? "delete" : "input";
    if (c.toA > c.fromA && !c.ins && tr.isUserEvent("delete")) {
      const g = guardDelete(st.doc.toString(), c.fromA, c.toA, marks);
      if (!g) return tr;
      if (g.block) return [];
      return { changes: g.changes, selection: { anchor: g.anchor }, userEvent: ue, scrollIntoView: true };
    }
    if (c.toA === c.fromA && c.ins) {
      const at = guardInsert(c.fromA, c.ins, marks);
      if (at === c.fromA) return tr;
      return { changes: { from: at, insert: c.ins }, selection: { anchor: at + c.ins.length }, userEvent: ue, scrollIntoView: true };
    }
    return tr;
  }
  if (!tr.selection) return tr;
  const prev = st.selection.main.head;
  const len = st.doc.length;
  let moved = false;
  const ranges = tr.selection.ranges.map((r) => {
    if (!r.empty) return r;
    const h = clampHead(prev, r.head, marks, len);
    if (h === r.head) return r;
    moved = true;
    return EditorSelection.cursor(h);
  });
  if (!moved) return tr;
  return [tr, { selection: EditorSelection.create(ranges, tr.selection.mainIndex), sequential: true }];
});

/** 숨긴 속성 자리는 한 덩어리(커서가 안으로 못 들어감) */
const markAtoms = EditorView.atomicRanges.of((view) => {
  const v = view.state.field(lpField, false);
  return v && guardOn(view.state) ? v.atoms : Decoration.none;
});

/** 카드·열 바로 앞·뒤에 커서가 있을 때 Enter = 원문 고치기(화살표로 지나가기만 하면 안 열림) */
export function enterOpensRaw(view) {
  const st = view.state;
  if (!guardOn(st)) return false;
  const sel = st.selection.main;
  if (!sel.empty) return false;
  const v = st.field(lpField);
  for (const s of v.spots) {
    if (s.type !== "cardbox" && s.type !== "columns") continue;
    const r = spotRange(st, s);
    if ((sel.head === r.from || sel.head === r.to) && !isOpen(v.open, r)) {
      view.dispatch({ effects: openRaw.of(r.from), scrollIntoView: true });
      return true;
    }
  }
  return false;
}
// 마크다운 Enter(목록·인용 잇기)보다 먼저 받으려고 편집기 바깥 틀에서 capture 로 듣는다
const enterKey = ViewPlugin.fromClass(class {
  constructor(view) {
    this.view = view;
    this.onKey = (e) => {
      if (e.key !== "Enter" || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey || isImeKeyEvent(e) || e.defaultPrevented) return;
      if (!view.contentDOM.contains(e.target) && e.target !== view.contentDOM) return;
      if (document.querySelector(".cm-tooltip-autocomplete")) return;
      if (enterOpensRaw(view)) { e.preventDefault(); e.stopPropagation(); }
    };
    view.dom.addEventListener("keydown", this.onKey, true);
  }
  destroy() { this.view.dom.removeEventListener("keydown", this.onKey, true); }
});

/** 실시간 미리보기 확장(켜면 편집기에 cm-lp-on 클래스) */
export function livePreview() {
  return [lpField, lineDecos, markFilter, markAtoms, enterKey, EditorView.editorAttributes.of({ class: "cm-lp-on" })];
}
