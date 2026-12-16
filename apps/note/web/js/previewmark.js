// 읽기 화면의 '찾은 글 강조'(R0745): 노트를 읽기 모드로 열었을 때 낱말이 나온 모든 자리를 칠하고(CSS Custom Highlight `ergo-find`, 글·DOM 은 그대로)
// 누른 일치(`ergo-find-now`, 결과 줄 `line` 에 가장 가까운 블록의 첫 일치)를 세로 가운데로 굴린다. 편집 화면은 findmark.js(CodeMirror).
// 글 노드를 모아 한 줄 글로 이은 뒤 낱말 규칙(findterms.js — 찾기와 같다)으로 자리를 찾고 노드별 Range 로 바꾼다. 서로 다른 블록의 글 사이에는 줄바꿈을 끼운다.
import { matchRanges } from "./findterms.js";
import { isImeKeyEvent } from "./ime.js";

const SKIP = "script, style, textarea, input, select, [hidden], .katex-mathml";
const BLOCK = "p, div, li, h1, h2, h3, h4, h5, h6, td, th, tr, pre, blockquote, section";
export const supported = () => typeof CSS !== "undefined" && !!CSS.highlights && typeof Highlight === "function";

function collect(el) {
  const doc = el.ownerDocument;
  const walker = doc.createTreeWalker(el, 4 | 1, { acceptNode: (n) => (n.nodeType === 1 ? (n.matches(SKIP) ? 2 : 3) : n.nodeValue ? 1 : 2) });
  const nodes = [];
  let text = "", prev = null;
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.nodeType !== 3) continue;
    const blk = n.parentElement && n.parentElement.closest(BLOCK);
    if (prev !== null && blk !== prev) text += "\n";
    prev = blk;
    nodes.push({ node: n, start: text.length });
    text += n.nodeValue;
  }
  return { nodes, text };
}

function toRange(doc, nodes, from, to) {
  const at = (pos, end) => {
    for (let i = nodes.length - 1; i >= 0; i--) {
      const { node, start } = nodes[i];
      if (pos >= start && (pos < start + node.nodeValue.length || (end && pos === start + node.nodeValue.length))) return [node, pos - start];
    }
    return null;
  };
  const a = at(from, false), b = at(to, true);
  if (!a || !b) return null;
  const r = doc.createRange();
  r.setStart(a[0], a[1]);
  r.setEnd(b[0], b[1]);
  return r;
}

const unpaint = () => {
  if (!supported()) return;
  CSS.highlights.delete("ergo-find");
  CSS.highlights.delete("ergo-find-now");
};

/** 지금 칠을 지키고 있는 것 하나(손잡이·관찰자·문서 귀) — 새로 칠하거나 거두면 먼저 놓는다 */
let cur = null;

/** 칠을 거두고 달아 둔 귀·관찰자를 모두 놓는다 */
export function clear() {
  if (cur) cur.off();
  unpaint();
}

function scrollParent(el) {
  for (let e = el; e; e = e.parentElement) {
    const o = getComputedStyle(e).overflowY;
    if ((o === "auto" || o === "scroll") && e.scrollHeight > e.clientHeight) return e;
  }
  return null;
}

function centerRange(range, scroller) {
  scroller = scroller && scroller.scrollHeight > scroller.clientHeight ? scroller : scrollParent(range.startContainer.parentElement);
  const r = range.getBoundingClientRect();
  if (!r.width && !r.height) return;
  const b = scroller ? scroller.getBoundingClientRect() : { top: 0, height: range.startContainer.ownerDocument.defaultView.innerHeight };
  const dy = r.top + r.height / 2 - (b.top + b.height / 2);
  if (scroller) scroller.scrollTop += dy; else range.startContainer.ownerDocument.scrollingElement.scrollTop += dy;
}

const FOLLOW_MS = 2000; // 늦게 그려지는 그림·끼움으로 자리가 밀리면 여기까지만 다시 가운데로 맞춘다

/** `pv`(읽기 화면)의 낱말 자리를 모두 칠하고 `line`(0 부터, 없으면 첫 일치)에 가장 가까운 일치를 `scroller` 안 가운데로 굴린다. 칠한 수를 돌려준다.
 *  늦게 채워지는 끼움(.embed-note)·그림은 글이 바뀔 때 다시 칠하고, 높이가 바뀌면 사용자가 손대기 전·2초 안에서만 다시 가운데로 맞춘다. */
export function markPreview(pv, terms, { line = null, scroller = null } = {}) {
  clear();
  if (!pv || !terms || !terms.length) return 0;
  const doc = pv.ownerDocument, win = doc.defaultView;
  let now = null, count = 0;
  const paint = () => {
    const { nodes, text } = collect(pv);
    const ranges = matchRanges(text, terms).map(([a, b]) => toRange(doc, nodes, a, b)).filter(Boolean);
    count = ranges.length;
    if (!ranges.length) { now = null; unpaint(); return 0; }
    let at = now ? ranges.findIndex((r) => r.startContainer === now.startContainer && r.startOffset === now.startOffset) : -1; // 다시 칠해도 누른 일치는 그대로
    if (at < 0) {
      at = 0;
      if (line !== null && line !== undefined) {
        let best = Infinity;
        ranges.forEach((r, i) => {
          const el = (r.startContainer.parentElement || pv).closest("[data-line]");
          const d = el ? Math.abs(Number(el.dataset.line) - line) : Infinity;
          if (d < best) { best = d; at = i; }
        });
      }
    }
    now = ranges[at];
    if (supported()) {
      CSS.highlights.set("ergo-find", new Highlight(...ranges));
      const h = new Highlight(now);
      h.priority = 1;
      CSS.highlights.set("ergo-find-now", h);
    }
    return ranges.length;
  };
  if (!paint()) return 0;
  centerRange(now, scroller);

  const t0 = win.performance.now();
  let follow = true, ro = null, mo = null, redo = 0;
  const recenter = () => { if (follow && now && win.performance.now() - t0 < FOLLOW_MS) centerRange(now, scroller); };
  const stopFollow = () => { follow = false; if (ro) ro.disconnect(); }; // 사용자가 손대면(굴림·터치·키) 더는 끌어오지 않는다 — 칠은 그대로
  const off = () => {
    if (cur !== handle) return;
    cur = null;
    unpaint();
    stopFollow();
    if (mo) mo.disconnect();
    win.clearTimeout(cap); win.clearTimeout(redo);
    pv.removeEventListener("pointerdown", off, true);
    doc.removeEventListener("keydown", onKey, true);
    doc.removeEventListener("wheel", stopFollow, true);
    doc.removeEventListener("touchstart", stopFollow, true);
  };
  const handle = { off };
  const onKey = (e) => {
    if (!pv.isConnected) return off(); // 다른 탭으로 가서 읽기 화면이 떨어졌으면 귀를 놓는다
    if (e.key === "Escape") { if (!isImeKeyEvent(e)) off(); } // 한글 조합 중 Esc 는 조합 취소
    else stopFollow();
  };
  const cap = win.setTimeout(() => { if (!pv.isConnected) off(); else stopFollow(); }, FOLLOW_MS);
  cur = handle;
  pv.addEventListener("pointerdown", off, true); // 다른 곳을 누르면 거둔다
  doc.addEventListener("keydown", onKey, true);
  doc.addEventListener("wheel", stopFollow, { capture: true, passive: true });
  doc.addEventListener("touchstart", stopFollow, { capture: true, passive: true });
  if (typeof win.ResizeObserver === "function") { ro = new win.ResizeObserver(recenter); ro.observe(pv); }
  if (typeof win.MutationObserver === "function") { // 끼움이 나중에 채워지면 그 글도 칠한다
    mo = new win.MutationObserver(() => { win.clearTimeout(redo); redo = win.setTimeout(() => { if (cur === handle && pv.isConnected) { paint(); recenter(); } }, 60); });
    mo.observe(pv, { childList: true, subtree: true, characterData: true });
  }
  return count;
}
