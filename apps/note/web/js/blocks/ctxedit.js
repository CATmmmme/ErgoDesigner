// 편집기 본문 우클릭 메뉴(사용자 2026-10-25 "노션처럼"): 잘라내기·복사·붙여넣기, 고른 글 서식, 블록 메뉴(손잡이와 같은 일),
// '/' 블록 넣기, 링크 위면 열기·새 탭·복사, 위젯(도식·수식·그림·카드·표…) 위면 그 위젯 단추(원문 고치기·도식 고치기·정렬)·원문 복사·삭제.
// 항목 목록은 ../ctxmenu.js(순수), 메뉴 틀은 ui.js contextMenu, 동작은 이미 있는 것(blockActions·multiActions·wrapEdit·openLink)만 부른다.
// 다른 손잡이가 먼저 메뉴를 열었으면(defaultPrevented — 표 칸·DB 행·속성 줄) 건드리지 않는다. 글 칸(input·textarea·select)은 브라우저 메뉴.
import { ViewPlugin } from "../../vendor/codemirror/codemirror-6.bundle.js";
import { contextMenu, toast, copyText } from "../ui.js";
import { editorMenuItems, linkAt, linkCopyText } from "../ctxmenu.js";
import { blockActions, colActions } from "./handle.js";
import { multiActions, targetStarts, openTurnMenu, openColorPalette, wrapEdit, blockSelField } from "./notionui.js";
import { parseBlocks, blockAtLine } from "./model.js";
import { lineColor, canTurnEx } from "./notion.js";
import { setEditing, isEditing } from "./editstate.js";
import { blockHost } from "./host.js";

/** 위젯 이름(먼저 맞는 것) — livepreview.js·tablewidget.js 의 바깥 클래스 */
const WIDGETS = [
  [".cm-lp-diagram", "도식"], [".cm-lp-math", "수식"], [".cm-lp-card.nb-card-image", "그림"], [".cm-lp-card.nb-card-embed", "끼운 노트"],
  [".cm-lp-card.nb-card-page", "페이지 링크"], [".cm-lp-card.nb-card-bookmark", "웹 북마크"], [".cm-lp-card.nb-card-file", "파일"], [".cm-lp-card", "카드"],
  [".cm-lp-cardwidget", "카드"], [".cm-lp-pagecard", "페이지 카드"], [".cm-lp-table", "표"], [".cm-lp-toc", "목차"], [".cm-lp-progress", "진행도"], [".cm-lp-button", "버튼"],
  [".odb-editor-widget", "DB 보기"],
];
const EDIT_BTNS = ".cm-lp-edit, .odb-edit-source";

function widgetOf(view, target) {
  for (const [sel, label] of WIDGETS) {
    const w = target.closest(sel);
    if (w && view.dom.contains(w)) return { el: w, label };
  }
  return null;
}

/** 위젯 안 이미 있는 단추를 메뉴 항목으로(같은 동작을 다시 만들지 않는다) */
function widgetButtons(el) {
  const out = [];
  for (const b of el.querySelectorAll(EDIT_BTNS)) if (b.closest(WIDGETS.map((w) => w[0]).join(",")) === el) out.push({ label: b.getAttribute("aria-label") || b.textContent || "원문 고치기", icon: "edit", run: () => b.click() });
  for (const b of el.querySelectorAll(".nb-img-align")) out.push({ label: (b.getAttribute("aria-label") || "") + (b.classList.contains("is-on") ? " (지금)" : ""), icon: "sort", run: () => b.click() });
  return out;
}

const lineNo = (view, pos) => view.state.doc.lineAt(pos).number - 1;

class ContextMenuPlugin {
  constructor(view) {
    this.view = view;
    this.onMenu = (e) => this.open(e);
    view.dom.addEventListener("contextmenu", this.onMenu);
  }
  destroy() { this.view.dom.removeEventListener("contextmenu", this.onMenu); }

  open(e) {
    const view = this.view, t = e.target;
    if (e.defaultPrevented || e.shiftKey || !t || !t.closest) return;
    if (t.closest("input, textarea, select, .cm-block-handle, .cm-block-plus, .nb-formatbar")) return;
    e.preventDefault();
    const x = e.clientX, y = e.clientY;
    const host = blockHost();
    const path = host.currentPath ? host.currentPath() : "";
    const doc = view.state.doc;

    // 열 안 블록
    const colItem = t.closest(".cm-lp-colitem");
    const colWrap = colItem && colItem.closest(".cm-lp-columns");
    let col = null;
    if (colItem && colWrap && view.dom.contains(colWrap)) {
      const colEl = colItem.closest(".cm-lp-col");
      col = { type: "col", fence: lineNo(view, view.posAtDOM(colWrap)), col: Number(colEl ? colEl.dataset.col : 0), item: Number(colItem.dataset.item || 0) };
    }
    // 열 위젯의 열 밖 자리(열 사이·빈 곳): '양옆 배치' 위젯으로 — 풀기 + 블록 메뉴(사용자 2026-10-25)
    let widget = col ? null : widgetOf(view, t);
    const bareCols = !col && !widget && colWrap === null ? t.closest(".cm-lp-columns") : null;
    if (bareCols && view.dom.contains(bareCols)) {
      const fence = lineNo(view, view.posAtDOM(bareCols));
      widget = { el: bareCols, label: "양옆 배치", buttons: [{ label: "양옆 배치 풀기", icon: "list", run: () => { blockActions.unfold(view, fence); view.focus(); } }] };
    }
    let link = null;
    if (widget || col) {
      const wpos = view.posAtDOM(widget ? widget.el : colWrap);
      const line = doc.lineAt(wpos);
      // 링크 걸린 위젯(페이지 카드·끼운 노트·그림): 그 줄 첫 링크. 열 안은 누른 글의 링크(a)만
      const a = t.closest("a");
      if (a && a.classList.contains("internal-link")) link = { kind: "wiki", target: a.dataset.href };
      else if (a && /^https?:/i.test(a.href || "")) link = { kind: "url", url: a.href };
      else if (widget && !/표|목차|진행도|도식|수식|DB|양옆/.test(widget.label)) link = linkAt(line.text, line.text.search(/\[\[|\]\(|https?:/) + 2);
      // 블록 일(복제·삭제…)이 이 위젯 블록에 가도록 커서를 그 줄로(편집 상태는 그대로)
      if (!col) view.dispatch({ selection: { anchor: line.from }, userEvent: "select.pointer" });
    } else {
      const pos = view.posAtCoords({ x, y });
      if (pos !== null) {
        const sel = view.state.selection.main;
        const bs = view.state.field(blockSelField, false);
        const inSel = !sel.empty && pos >= sel.from && pos <= sel.to;
        const inBlocks = bs && bs.ranges.some(([s, en]) => lineNo(view, pos) >= s && lineNo(view, pos) <= en);
        if (!inSel && !inBlocks) view.dispatch({ selection: { anchor: pos }, userEvent: "select.pointer" });
        const line = doc.lineAt(pos);
        link = linkAt(line.text, pos - line.from);
      }
    }

    const st = view.state;
    const sel = st.selection.main;
    const starts = col ? [] : targetStarts(view);
    const tree = parseBlocks(st.doc.toString());
    const first = tree.blocks.find((b) => b.start === starts[0]);
    const startEdit = () => { if (!isEditing(view.state)) view.dispatch({ effects: setEditing.of(true) }); };
    const selText = () => st.doc.sliceString(sel.from, sel.to);
    const ca = col ? colActions(view, col) : null;
    const items = editorMenuItems({
      hasSel: !sel.empty, link, col: !!col, blocks: starts.length,
      canTurn: !!first && canTurnEx(first),
      widget: widget ? { label: widget.label, buttons: widget.buttons || widgetButtons(widget.el) } : null,
    }, {
      open: (newTab) => {
        if (link.kind === "url") window.open(link.url, "_blank", "noopener,noreferrer");
        else if (host.openLink) host.openLink(link.target, path, newTab);
      },
      copyLink: () => copyText(linkCopyText(link), "링크를 복사했어요."),
      copy: () => copyText(selText(), "복사했어요."),
      cut: async () => {
        const text = selText();
        if (!(await copyText(text, "잘라냈어요."))) return;
        // 복사를 기다리는 사이 문서가 바뀌었으면 옛 좌표로 지우지 않는다
        if (view.state.doc !== st.doc) { toast("복사하는 사이 글이 바뀌어 지우지 않았어요.", "warn"); return; }
        view.dispatch({ changes: { from: sel.from, to: sel.to }, selection: { anchor: sel.from }, userEvent: "delete.cut" });
        view.focus();
      },
      paste: async () => {
        let text = null;
        try { text = await navigator.clipboard.readText(); } catch { text = null; }
        if (text === null) { toast("브라우저가 붙여넣기를 막았어요. Ctrl+V 로 붙여 주세요.", "warn"); view.focus(); return; }
        startEdit();
        const s = view.state.selection.main;
        view.dispatch({ changes: { from: s.from, to: s.to, insert: text }, selection: { anchor: s.from + text.length }, userEvent: "input.paste", scrollIntoView: true });
        view.focus();
      },
      wrap: (kind) => {
        const s = view.state.selection.main;
        if (s.empty) return;
        const w = wrapEdit(view.state.doc.toString(), s.from, s.to, kind);
        view.dispatch({ changes: { from: w.from, to: w.to, insert: w.insert }, selection: { anchor: w.selFrom, head: w.selTo }, userEvent: "input.format" });
        view.focus();
      },
      insertBelow: () => { if (!starts.length) return; startEdit(); blockActions.insert(view, starts[starts.length - 1], "after"); },
      insertAbove: () => { if (!starts.length) return; startEdit(); blockActions.insert(view, starts[0], "before"); },
      turn: () => openTurnMenu(view, x, y),
      color: () => openColorPalette(x, y, (c) => { multiActions.color(view, c); view.focus(); }, lineColor(tree.lines[starts[0]] || "")),
      duplicate: () => { multiActions.duplicate(view); view.focus(); },
      up: () => { multiActions.move(view, -1); view.focus(); },
      down: () => { multiActions.move(view, 1); view.focus(); },
      remove: () => { multiActions.remove(view); view.focus(); },
      copySource: () => {
        const b = blockAtLine(tree, lineNo(view, view.posAtDOM(widget.el)));
        if (!b) return;
        copyText(st.doc.sliceString(st.doc.line(b.start + 1).from, st.doc.line(b.end + 1).to), "원문을 복사했어요.");
      },
      colOut: () => ca && ca.out(),
      colUnfold: () => ca && ca.unfold(),
      colRemove: () => ca && ca.remove(),
    });
    contextMenu(x, y, items);
  }
}

/** 편집기 확장: 본문 우클릭 메뉴 */
export function editorContextMenu() {
  return ViewPlugin.fromClass(ContextMenuPlugin);
}
