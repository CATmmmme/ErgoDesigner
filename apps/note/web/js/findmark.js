// 노트 편집기(CodeMirror)의 '찾은 글 강조'(R0745): 한 곳에서 찾기·볼트 찾기로 노트를 열면 낱말이 나온 모든 자리를 칠하고(`cm-ergoFind`) 첫 일치(`-current`)를 세로 가운데로 굴린다.
// 칠은 화면 Decoration 뿐이라 글(md)은 그대로다. 사용자가 글을 고치거나 편집기를 누르거나 Esc 를 누르면 사라진다. 노트 안 찾기(Ctrl+F)는 CodeMirror 자체 강조(`cm-searchMatch`)를 쓰고 다음·이전 이동도 가운데로 굴린다(`centerMatch`).
import { StateField, StateEffect, ViewPlugin, Decoration, EditorView } from "../vendor/codemirror/codemirror-6.bundle.js";
import { matchRanges } from "./findterms.js";
import { isImeKeyEvent } from "./ime.js";

export const setFind = StateEffect.define();

/** 값: null 또는 {terms, at} — at 는 '현재 일치' 의 시작 자리 */
const findField = StateField.define({
  create: () => null,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setFind)) return e.value;
    return tr.docChanged ? null : v; // 글을 고치면 강조를 거둔다
  },
});

const plain = Decoration.mark({ class: "cm-ergoFind" });
const current = Decoration.mark({ class: "cm-ergoFind cm-ergoFind-current" });

function build(view) {
  const f = view.state.field(findField, false);
  if (!f) return Decoration.none;
  const out = [];
  const doc = view.state.doc;
  const seen = new Set();
  for (const r of view.visibleRanges) {
    // 줄 단위로 훑는다(낱말에 줄바꿈이 없다). 보이는 범위 둘레 한 줄씩 더 본다.
    for (let ln = doc.lineAt(r.from).number; ln <= doc.lineAt(r.to).number; ln++) {
      if (seen.has(ln)) continue;
      seen.add(ln);
      const line = doc.line(ln);
      for (const [a, b] of matchRanges(line.text, f.terms)) out.push((line.from + a === f.at ? current : plain).range(line.from + a, line.from + b));
    }
  }
  return Decoration.set(out, true);
}

const painter = ViewPlugin.fromClass(class {
  constructor(view) { this.view = view; this.decorations = build(view); }
  update(u) {
    const f = u.state.field(findField, false);
    if (!f) unwatchEsc(u.view); // 칠이 걷히면 Esc 귀에서 뺀다
    if (u.docChanged || u.viewportChanged || u.startState.field(findField, false) !== f) this.decorations = build(u.view);
  }
  destroy() { unwatchEsc(this.view); }
}, { decorations: (p) => p.decorations });

// Esc 로 거둔다 — 편집기에 초점이 없어도(찾기 탭에서 건너온 직후) 문서 어디서든 받도록 문서마다 귀 하나를 걸고, 칠하고 있는 편집기들만 그 귀가 본다.
// 칠이 걷히거나 편집기가 사라지면(plugin destroy) 목록에서 빠지고, 목록이 비면 귀도 뗀다 — 편집기마다 귀를 남기지 않는다.
const escWatch = new WeakMap(); // 문서 → { views:Set, fn }
function watchEsc(view) {
  const doc = view.dom && view.dom.ownerDocument;
  if (!doc) return;
  let w = escWatch.get(doc);
  if (!w) {
    w = { views: new Set(), fn: null };
    w.fn = (e) => {
      if (e.key !== "Escape" || isImeKeyEvent(e)) return; // 한글 조합 중 Esc 는 조합 취소
      for (const v of [...w.views]) {
        if (!v.dom.isConnected) { unwatchEsc(v); continue; }
        if (v.state.field(findField, false)) v.dispatch({ effects: setFind.of(null) }); // 강조만 거두고 Esc 는 그대로 흘려 보낸다
      }
    };
    escWatch.set(doc, w);
  }
  if (!w.views.size) doc.addEventListener("keydown", w.fn, true);
  w.views.add(view);
}
function unwatchEsc(view) {
  const doc = view.dom && view.dom.ownerDocument, w = doc && escWatch.get(doc);
  if (!w || !w.views.delete(view)) return;
  if (!w.views.size) doc.removeEventListener("keydown", w.fn, true);
}

/** 지금 칠하고 있는 값({terms, at}) 또는 null */
export const findOf = (state) => state.field(findField, false);

/** 편집기에 넣을 확장 */
// 편집기 안을 누르면(다른 곳을 누름) 거둔다 — 글을 고치거나 Esc 를 누를 때처럼
const clickClears = EditorView.domEventHandlers({
  mousedown(_e, view) { if (view.state.field(findField, false)) view.dispatch({ effects: setFind.of(null) }); return false; },
});

export const findMarks = () => [findField, painter, clickClears];

/** `view` 안의 낱말 자리를 모두 칠하고 첫 일치(`line` 을 주면 그 줄에 가장 가까운 일치)를 세로 가운데로 굴린다. 일치 수(0 이면 칠하지 않음)와 그 자리를 돌려준다. */
export function markFind(view, terms, { center = true, line = null } = {}) {
  const ranges = terms && terms.length ? matchRanges(view.state.doc.toString(), terms) : [];
  if (!ranges.length) {
    if (view.state.field(findField, false)) view.dispatch({ effects: setFind.of(null) });
    return { count: 0, from: null };
  }
  let [from] = ranges[0];
  if (line !== null && line !== undefined) { // 결과 줄(snippet)이 가리키는 자리(0 부터 센 줄)에 가장 가까운 일치를 먼저 보인다
    const doc = view.state.doc, want = Math.max(0, Math.min(doc.lines - 1, line)) + 1;
    let best = Infinity;
    for (const [a] of ranges) { const d = Math.abs(doc.lineAt(a).number - want); if (d < best) { best = d; from = a; } }
  }
  watchEsc(view);
  view.dispatch({ effects: center ? [setFind.of({ terms, at: from }), EditorView.scrollIntoView(from, { y: "center" })] : [setFind.of({ terms, at: from })] });
  return { count: ranges.length, from };
}

export const clearFind = (view) => { if (view.state.field(findField, false)) view.dispatch({ effects: setFind.of(null) }); };

/** CodeMirror 찾기(`search({scrollToMatch})`)가 다음·이전 일치를 굴릴 때 세로 가운데로 — 문서 끝 가까이면 닿는 데까지 */
export const centerMatch = (range) => EditorView.scrollIntoView(range, { y: "center" });
