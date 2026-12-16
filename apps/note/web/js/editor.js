// 편집기: CodeMirror 6 (web/vendor/codemirror, MIT). 2차 A — 실시간 미리보기·/ 메뉴·@멘션·⋮⋮ 블록 손잡이·토글 접기·열(blocks/*).
// 파일은 언제나 md 그대로, 화면만 Decoration·WidgetType 으로 얹는다. 다른 모듈의 확장은 editorext.js 로 받는다.
import {
  EditorState, EditorView, keymap, drawSelection, highlightActiveLine, placeholder, Decoration, ViewPlugin, RangeSetBuilder,
  defaultKeymap, history, historyKeymap, indentWithTab, syntaxHighlighting, HighlightStyle, indentOnInput, bracketMatching,
  markdown, markdownLanguage, autocompletion, completionKeymap, closeBrackets, closeBracketsKeymap, search, searchKeymap,
  highlightSelectionMatches, tags, Compartment, dropCursor,
} from "../vendor/codemirror/codemirror-6.bundle.js";
import { editorExtensions } from "./editorext.js";
import { unescapeLabel } from "./ui/ergolink.js";
import { livePreview } from "./blocks/livepreview.js";
import { slashSource, mentionSource, completionIcon, completionTooltipClass } from "./blocks/slashmenu.js";
import { blockHandle } from "./blocks/handle.js";
import { editorContextMenu } from "./blocks/ctxedit.js"; // 본문 우클릭 메뉴(사용자 2026-10-25)
import { editState, setEditing, isEditing, setRawEdit, isRawEdit } from "./blocks/editstate.js";
import { imageFiles } from "./pasteimage.js";
import { senseFind } from "./sensefind.js"; // 노트 안 찾기의 뜻 줄(R0747)
import { senseDoc } from "./sense.js";
import { findMarks, markFind, clearFind, centerMatch } from "./findmark.js"; // 찾은 글 강조·찾기 이동을 가운데로(R0745)

// 색은 CSS 클래스(theme.css 역할 이름)로만 준다
const mdStyle = HighlightStyle.define([
  { tag: tags.heading, class: "tok-heading" },
  { tag: tags.emphasis, class: "tok-emphasis" },
  { tag: tags.strong, class: "tok-strong" },
  { tag: tags.link, class: "tok-link" },
  { tag: tags.url, class: "tok-url" },
  { tag: tags.monospace, class: "tok-monospace" },
  { tag: tags.meta, class: "tok-meta" },
  { tag: tags.processingInstruction, class: "tok-processing" },
  { tag: tags.quote, class: "tok-quote" },
  { tag: tags.strikethrough, class: "tok-strikethrough" },
  { tag: tags.keyword, class: "hl-kw" },
  { tag: tags.string, class: "hl-str" },
  { tag: tags.number, class: "hl-num" },
  { tag: tags.comment, class: "hl-com" },
]);

const WIKI_RE = /!?\[\[[^\[\]\n]+?\]\]/g;
const TAG_RE = /(^|[\s(,;])(#[\p{L}\p{N}_\-/]*[\p{L}_\-/][\p{L}\p{N}_\-/]*)/gu;
const ERGO_MD_RE = /(?<!!)\[((?:\\.|[^\[\]\n\\])*)\]\((ergo:\/\/(?:note|pad|hub)\/[^)\s]+)(?:\s+"[^"\n]*")?\)/gi; // [이름](ergo://…) — 앱 사이 링크(R0746 가8)
const wikiMark = Decoration.mark({ class: "cm-wikilink" });
const ergoMark = Decoration.mark({ class: "cm-ergolink" });
const tagMark = Decoration.mark({ class: "cm-hashtag" });

/** [[링크]]·#태그 표시(보이는 줄만) */
const linkHighlighter = ViewPlugin.fromClass(class {
  constructor(view) { this.decorations = this.build(view); }
  update(u) { if (u.docChanged || u.viewportChanged) this.decorations = this.build(u.view); }
  build(view) {
    const b = new RangeSetBuilder();
    for (const { from, to } of view.visibleRanges) {
      const text = view.state.doc.sliceString(from, to);
      const marks = [];
      for (const m of text.matchAll(WIKI_RE)) marks.push([from + m.index, from + m.index + m[0].length, wikiMark]);
      for (const m of text.matchAll(ERGO_MD_RE)) marks.push([from + m.index, from + m.index + m[0].length, ergoMark]);
      for (const m of text.matchAll(TAG_RE)) { const s = from + m.index + m[1].length; marks.push([s, s + m[2].length, tagMark]); }
      marks.sort((a, c) => a[0] - c[0]);
      let last = -1;
      for (const [s, e, d] of marks) if (s >= last) { b.add(s, e, d); last = e; }
    }
    return b.finish();
  }
}, { decorations: (v) => v.decorations });

/**
 * opts: {doc, onChange(text), suggest(query) → [{label, detail, apply}], onFollow(target), onFollowErgo({uri, label, rect}) (ErgoDesigner 안 `[이름](ergo://…)` 따라가기), onSave(), livePreview(기본 true),
 *   editing(처음 편집 상태, 기본 true — false 면 읽기: 더블클릭으로 편집, Esc 로 읽기), onEditing(on),
 *   saveImage(file) → Promise<link> (붙여넣기·끌어 놓기 그림을 볼트에 저장하고 ![[link]] 넣음)}
 */
export function createEditor(parent, opts) {
  const wrapCompartment = new Compartment();
  const lpCompartment = new Compartment();
  let lpOn = opts.livePreview !== false;
  const wikiComplete = (ctx) => {
    const before = ctx.matchBefore(/\[\[[^\[\]\n]*$/);
    if (!before) return null;
    const q = before.text.slice(2);
    if (q.includes("|")) return null;
    const items = (opts.suggest ? opts.suggest(q) : []).slice(0, 30);
    return {
      from: before.from + 2,
      options: items.map((it) => ({ label: it.label, detail: it.detail || "", apply: (view, _c, from, to) => {
        const after = view.state.doc.sliceString(to, to + 2);
        const insert = it.apply + (after === "]]" ? "" : "]]");
        view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + it.apply.length + 2 } });
      } })),
      filter: false,
    };
  };
  /** 그림 파일들을 저장하고 pos~to 자리를 ![[…]] 로 바꾸기 — 하나도 저장 못 하면 글을 건드리지 않는다 */
  const insertImages = async (view, files, pos, to = pos) => {
    const doc = view.state.doc, links = [];
    for (const f of files) {
      try { links.push(await opts.saveImage(f)); } catch (err) { console.warn("그림을 저장하지 못했어요:", err); }
    }
    if (!links.length) return;
    if (view.state.doc !== doc) to = pos; // 저장하는 사이 글이 바뀌었으면 옛 선택은 지우지 않고 넣기만
    const at = Math.min(pos, view.state.doc.length);
    const insert = links.map((l) => "![[" + l + "]]").join("\n");
    view.dispatch({ changes: { from: at, to: Math.max(at, Math.min(to, view.state.doc.length)), insert }, selection: { anchor: at + insert.length }, userEvent: "input.paste" });
  };
  const followAt = (view, pos) => {
    const line = view.state.doc.lineAt(pos);
    for (const m of line.text.matchAll(WIKI_RE)) {
      const s = line.from + m.index, e = s + m[0].length;
      if (pos >= s && pos <= e) {
        const inner = m[0].replace(/^!?\[\[/, "").replace(/\]\]$/, "").replace(/\\\|/g, "|");
        opts.onFollow && opts.onFollow(inner.split("|")[0]);
        return true;
      }
    }
    // [이름](ergo://…): 위키 링크와 같은 규칙(읽기 한 번 누름·편집 Ctrl/Cmd+누름·Ctrl+Enter)으로 앱이 건너간다. 건너갈 수 없는 곳(onFollowErgo 없음)이면 평소 글처럼
    if (opts.onFollowErgo) {
      for (const m of line.text.matchAll(ERGO_MD_RE)) {
        const s = line.from + m.index, e = s + m[0].length;
        if (pos >= s && pos <= e) {
          const rect = () => { const a = view.coordsAtPos(s), b = view.coordsAtPos(e) || a; return a ? { left: a.left, right: b.right, top: a.top, bottom: a.bottom, width: Math.max(0, b.right - a.left), height: a.bottom - a.top } : { left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 }; };
          opts.onFollowErgo({ uri: m[2], label: unescapeLabel(m[1]), rect }); // 이름 속 이스케이프(`\[` `\*` …)는 mdLink 가 붙인 것(R0746)
          return true;
        }
      }
    }
    return false;
  };
  const state = EditorState.create({
    doc: opts.doc || "",
    extensions: [
      editState(opts.editing !== false, opts.rawEdit === true), // 원문 수정(사용자 2026-10-25, 기본 끔)
      history(), drawSelection(), dropCursor(), indentOnInput(), bracketMatching(), closeBrackets(), highlightActiveLine(),
      highlightSelectionMatches(), search({ top: true, scrollToMatch: centerMatch }), findMarks(), senseFind((q, text) => senseDoc(q, text)),
      markdown({ base: markdownLanguage }), syntaxHighlighting(mdStyle), linkHighlighter,
      autocompletion({ override: [wikiComplete, slashSource(opts), mentionSource(opts)], activateOnTyping: true, addToOptions: [completionIcon], tooltipClass: completionTooltipClass }),
      placeholder("여기에 적어 보세요. / 로 블록, @ 로 노트·날짜, [[ 로 링크."),
      lpCompartment.of(lpOn ? livePreview() : []),
      blockHandle(),
      editorContextMenu(),
      wrapCompartment.of(EditorView.lineWrapping),
      keymap.of([
        { key: "Mod-s", preventDefault: true, run: () => { opts.onSave && opts.onSave(); return true; } },
        { key: "Mod-Enter", run: (v) => followAt(v, v.state.selection.main.head) },
        ...closeBracketsKeymap, ...completionKeymap, ...searchKeymap,
        // 읽기·편집: Esc 는 다른 창(자동 완성·찾기)이 먼저 받고, 남으면 읽기 상태로(기본 키의 '선택 줄이기'보다 먼저)
        { key: "Escape", run: (v) => { if (v.composing || !isEditing(v.state)) return false; v.dispatch({ selection: { anchor: v.state.selection.main.head }, effects: setEditing.of(false) }); return true; } },
        ...historyKeymap, ...defaultKeymap, indentWithTab,
      ]),
      EditorView.updateListener.of((u) => {
        const a = isEditing(u.startState), b = isEditing(u.state);
        if (a !== b && opts.onEditing) opts.onEditing(b);
      }),
      EditorView.updateListener.of((u) => { if (u.docChanged && opts.onChange) opts.onChange(u.state.doc.toString()); }),
      EditorView.domEventHandlers({
        // 읽기 상태: 더블클릭한 자리에 커서를 두고 편집 상태로
        dblclick: (e, view) => {
          if (isEditing(view.state) || e.button !== 0) return false;
          const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
          view.dispatch({ effects: setEditing.of(true), ...(pos !== null ? { selection: { anchor: pos } } : {}), userEvent: "select.pointer" });
          view.focus();
          e.preventDefault();
          return true;
        },
        drop: (e, view) => {
          const files = opts.saveImage ? imageFiles(e.dataTransfer) : [];
          if (!files.length || !isEditing(view.state)) return false;
          e.preventDefault();
          const pos = view.posAtCoords({ x: e.clientX, y: e.clientY }) ?? view.state.selection.main.head;
          insertImages(view, files, pos);
          return true;
        },
        mousedown: (e, view) => {
          // 읽기 상태: [[링크]] 는 한 번 눌러 따라간다
          if (!isEditing(view.state) && e.button === 0 && !(e.detail > 1) && e.target.closest && e.target.closest(".cm-wikilink, .cm-ergolink")) {
            const p = view.posAtCoords({ x: e.clientX, y: e.clientY });
            if (p !== null && followAt(view, p)) { e.preventDefault(); return true; }
          }
          if (!(e.ctrlKey || e.metaKey) || e.button !== 0) return false;
          const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
          if (pos !== null && followAt(view, pos)) { e.preventDefault(); return true; }
          return false;
        },
        // [[링크]] 를 괄호 자동 닫기로 생긴 [] · [[]] 안에 붙이면 겹친 괄호를 걷어 낸다(`![` 뒤 붙이기 → ![[…]])
        paste: (e, view) => {
          // 그림(스크린샷·파일 복사) → 볼트에 저장하고 ![[파일명]]
          const imgs = opts.saveImage ? imageFiles(e.clipboardData) : [];
          if (imgs.length) {
            e.preventDefault();
            const r = view.state.selection.main;
            insertImages(view, imgs, r.from, r.to);
            return true;
          }
          const text = e.clipboardData?.getData("text/plain") ?? "";
          const sel = view.state.selection.main;
          if (!/^!?\[\[[^\[\]\n]+\]\]$/.test(text.trim()) || !sel.empty) return false;
          const doc = view.state.doc, before = doc.sliceString(Math.max(0, sel.from - 3), sel.from), after = doc.sliceString(sel.to, sel.to + 2);
          const open = /\[\[$/.test(before) && after === "]]" ? 2 : /\[$/.test(before) && after.startsWith("]") ? 1 : 0;
          if (!open) return false;
          const bang = doc.sliceString(sel.from - open - 1, sel.from - open) === "!" || text.trim().startsWith("!");
          const from = sel.from - open - (doc.sliceString(sel.from - open - 1, sel.from - open) === "!" ? 1 : 0);
          const insert = (bang ? "!" : "") + text.trim().replace(/^!/, "");
          view.dispatch({ changes: { from, to: sel.to + open, insert }, selection: { anchor: from + insert.length }, userEvent: "input.paste" });
          e.preventDefault();
          return true;
        },
      }),
      EditorView.contentAttributes.of({ "aria-label": "노트 원문", spellcheck: "false", autocorrect: "off" }),
      editorExtensions({ opts, livePreview: lpOn }),
    ],
  });
  const view = new EditorView({ state, parent });
  return {
    view,
    getText: () => view.state.doc.toString(),
    /** 바깥에서 글이 바뀌었을 때(동기화·이름 바꾸기) — 커서는 가능한 한 그 자리 */
    setText(text) {
      const cur = view.state.doc.toString();
      if (cur === text) return;
      const head = Math.min(view.state.selection.main.head, text.length);
      view.dispatch({ changes: { from: 0, to: cur.length, insert: text }, selection: { anchor: head } });
    },
    focus: () => view.focus(),
    /** 실시간 미리보기 켬/끔(설정) */
    setLivePreview(on) {
      lpOn = !!on;
      view.dispatch({ effects: lpCompartment.reconfigure(lpOn ? livePreview() : []) });
    },
    get livePreview() { return lpOn; },
    /** 원문 수정 켬/끔(이 기기 설정, 사용자 2026-10-25) — 끄면 {.색} 속성·글 카드·열 원문은 '원문 고치기'로만 */
    setRawEdit(on) { view.dispatch({ effects: setRawEdit.of(!!on) }); },
    get rawEdit() { return isRawEdit(view.state); },
    /** 읽기·편집 상태 */
    get editing() { return isEditing(view.state); },
    setEditing(on) { view.dispatch({ effects: setEditing.of(!!on) }); if (on) view.focus(); },
    toggleEditing() { this.setEditing(!isEditing(view.state)); },
    destroy: () => view.destroy(),
    /** 한 곳에서 찾기·볼트 찾기로 열린 노트: 낱말이 나온 모든 자리를 칠하고 첫 일치를 가운데로(R0745). 일치 수를 돌려준다 */
    markFind: (terms, line = null) => markFind(view, terms, { line }).count,
    clearFind: () => clearFind(view),
    /** n 번째(0 부터) 줄로 — center 면 세로 가운데로(뜻 찾기 줄, R0747), 아니면 맨 위로 */
    scrollToLine(n, { center = false } = {}) {
      const line = view.state.doc.line(Math.max(1, Math.min(view.state.doc.lines, n + 1)));
      view.dispatch({ selection: { anchor: line.from }, effects: EditorView.scrollIntoView(line.from, { y: center ? "center" : "start" }) });
      view.focus();
    },
    insert(text) {
      const r = view.state.selection.main;
      view.dispatch({ changes: { from: r.from, to: r.to, insert: text }, selection: { anchor: r.from + text.length } });
      view.focus();
    },
  };
}
