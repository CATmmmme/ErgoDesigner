// 찾은 글 강조(R0745, ErgoDesigner 한 곳에서 찾기·허브 안 찾기): 화면에 그려진 글(DOM 글 노드)에서 낱말이 나온 모든 자리를 칠하고 지금 일치를 세로 가운데로 굴린다.
// 칠은 CSS Custom Highlight API(`::highlight(ergo-find)`·`ergo-find-now`)라 글·DOM 은 그대로다(편집기·ProseMirror 가 다시 그리지 않는다). 이 API 가 없는 웹뷰에서는 칠은 건너뛰고 굴리기만 한다.
// 입력칸(textarea·input)은 칠할 수 없어 건너뛴다 — 그런 칸은 `selectInField` 가 첫 일치를 선택(선택 색)하고 가운데로 굴린다.
// 규칙은 찾기와 같다: 대소문자 무시(글자마다 첫 소문자 글자로 — 위치가 안 어긋난다, search.rs `lower` 와 같은 방식), 한글은 NFC·NFD 둘 다 맞춘다.
import { isImeKeyEvent } from "./dom.js";

const MAX_TERMS = 8, MAX_QUERY_CHARS = 200, MAX_RANGES = 5000; // 한 곳에서 찾기(search.rs)가 보는 낱말·글자 수 상한과 같다
const SKIP = "textarea, input, select, script, style, [hidden]";
const BLOCK = "p, div, li, h1, h2, h3, h4, h5, h6, td, th, tr, output, section, pre, blockquote";

const lowerOne = (c) => {
  const f = String.fromCodePoint(c.toLowerCase().codePointAt(0));
  return f.length === c.length ? f : c; // 소문자가 길이를 바꾸면 원래 글자
};
/** 길이(UTF-16)를 보존하는 소문자화 */
export function foldCase(s) {
  let out = "";
  for (const c of String(s)) out += lowerOne(c);
  return out;
}
/** 찾기 탭 검색어 → 낱말들(공백으로 나눔, 소문자, 낱말 8개·200자까지) — `search.rs terms` 와 같다 */
export function termsOf(query) {
  return foldCase(Array.from(String(query ?? "")).slice(0, MAX_QUERY_CHARS).join("")).split(/\s+/).filter(Boolean).slice(0, MAX_TERMS);
}
const variants = (t, cs) => (cs ? [t] : [...new Set([foldCase(t), foldCase(t.normalize("NFC")), foldCase(t.normalize("NFD"))])]).filter(Boolean);
// 일치 앞·뒤 한 글자(코드 포인트)만 본다 — 앞 글 전체를 훑으면 O(글×일치)
const charAt = (s, i) => (i < s.length ? String.fromCodePoint(s.codePointAt(i)) : "");
const charBefore = (s, i) => {
  if (i <= 0) return "";
  const lo = s.charCodeAt(i - 1);
  return lo >= 0xdc00 && lo <= 0xdfff && i >= 2 && s.charCodeAt(i - 2) >= 0xd800 && s.charCodeAt(i - 2) <= 0xdbff ? s.slice(i - 2, i) : s[i - 1];
};
const wordChar = (c) => !!c && /[\p{L}\p{N}\p{M}_]/u.test(c);

/** `text` 에서 낱말들이 나오는 자리 [[from, to], …] — 시작 순, 겹치거나 맞닿으면 합친다. opts: {caseSensitive, wholeWord} */
export function matchRanges(text, terms, opts = {}) {
  const cs = !!opts.caseSensitive;
  const hay = cs ? String(text) : foldCase(text);
  const hits = [];
  for (const t of terms) {
    for (const v of variants(t, cs)) {
      for (let i = hay.indexOf(v); i >= 0 && hits.length < MAX_RANGES * 4; i = hay.indexOf(v, i + v.length)) {
        if (opts.wholeWord && (wordChar(charBefore(hay, i)) || wordChar(charAt(hay, i + v.length)))) continue;
        hits.push([i, i + v.length]);
      }
    }
  }
  hits.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  const out = [];
  for (const h of hits) {
    const last = out[out.length - 1];
    if (last && h[0] <= last[1]) last[1] = Math.max(last[1], h[1]);
    else out.push([h[0], h[1]]);
    if (out.length >= MAX_RANGES) break;
  }
  return out;
}

/** `el` 아래의 보이는 글 노드와 이어 붙인 글. 서로 다른 문단(블록)의 글 사이에는 줄바꿈을 끼워 문단을 가로지르는 일치가 안 생긴다. */
export function collect(el) {
  const doc = el.ownerDocument;
  const walker = doc.createTreeWalker(el, 4 | 1, {
    acceptNode: (n) => (n.nodeType === 1 ? (n.matches(SKIP) ? 2 : 3) : n.nodeValue ? 1 : 2), // 건너뛸 칸은 통째로(REJECT=2), 나머지 요소는 속만(SKIP=3)
  });
  const nodes = [];
  let text = "", prevBlock = null;
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.nodeType !== 3) continue;
    const block = n.parentElement && n.parentElement.closest(BLOCK);
    if (nodes.length && block !== prevBlock) text += "\n";
    nodes.push({ node: n, start: text.length });
    text += n.nodeValue;
    prevBlock = block;
  }
  return { nodes, text };
}

/** 이어 붙인 글의 자리 → (글 노드, 노드 안 자리) */
function locate(nodes, pos, atEnd) {
  let lo = 0, hi = nodes.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (nodes[mid].start <= pos) lo = mid; else hi = mid - 1;
  }
  let { node, start } = nodes[lo];
  // 끝 자리가 다음 노드 시작과 맞닿으면 앞 노드의 끝에 둔다(범위가 이웃 문단으로 번지지 않게)
  if (atEnd && pos === start && lo > 0) { lo--; ({ node, start } = nodes[lo]); }
  return [node, Math.min(node.nodeValue.length, pos - start)];
}

export const supported = () => typeof CSS !== "undefined" && !!CSS.highlights && typeof Highlight === "function";
const NAME = "ergo-find", NOW = "ergo-find-now", LIST = "ergo-find-list"; // 쪽 칠(NAME·NOW)과 찾기칸 목록 칠(LIST)은 이름이 달라 서로 지우지 않는다

/** `el` 안의 글에서 낱말 자리의 Range 들(문서 순서) — 칠은 하지 않는다 */
function rangesIn(el, terms, opts = {}) {
  const ranges = [];
  if (el && terms && terms.length) {
    const { nodes, text } = collect(el);
    if (nodes.length) {
      for (const [a, b] of matchRanges(text, terms, opts)) {
        const r = el.ownerDocument.createRange();
        const [sn, so] = locate(nodes, a, false), [en, eo] = locate(nodes, b, true);
        r.setStart(sn, so);
        r.setEnd(en, eo);
        ranges.push(r);
      }
    }
  }
  return ranges;
}

/** `el` 안의 글에서 낱말 자리를 모두 칠한다. 돌려주는 값: {ranges, setCurrent(i), center(i)} — ranges 는 문서 순서의 Range 들 */
export function mark(el, terms, opts = {}) {
  clear();
  const ranges = rangesIn(el, terms, opts);
  const api = {
    ranges,
    setCurrent(i) {
      if (!supported()) return;
      CSS.highlights.delete(NOW);
      if (ranges[i]) {
        const h = new Highlight(ranges[i]);
        h.priority = 1; // 모든 일치(ergo-find)보다 위
        CSS.highlights.set(NOW, h);
      }
    },
    center(i) { if (ranges[i]) centerRange(ranges[i]); },
  };
  if (supported() && ranges.length) CSS.highlights.set(NAME, new Highlight(...ranges));
  return api;
}

/** 칠을 모두 거둔다 */
export function clear() {
  if (!supported()) return;
  CSS.highlights.delete(NAME);
  CSS.highlights.delete(NOW);
}

/** 범위의 세로 중심이 스크롤 칸(가까운 칸부터 바깥으로)의 가운데 오게 굴린다. 끝에 닿아 가운데가 불가능하면 닿는 데까지. */
export function centerRange(range) {
  const doc = range.startContainer.ownerDocument;
  const view = doc.defaultView;
  const rect = () => range.getBoundingClientRect();
  if (!rect().height && !rect().width) return;
  for (let el = range.startContainer.parentElement; el; el = el.parentElement) {
    const oy = view.getComputedStyle(el).overflowY;
    if (!/auto|scroll/.test(oy) || el.scrollHeight <= el.clientHeight) continue;
    const b = el.getBoundingClientRect(), r = rect();
    el.scrollTop += r.top + r.height / 2 - (b.top + b.height / 2);
  }
  const se = doc.scrollingElement;
  if (se && se.scrollHeight > se.clientHeight) { const r = rect(); se.scrollTop += r.top + r.height / 2 - view.innerHeight / 2; }
}

/** 사용자가 글을 고치거나(입력) Esc 를 누르면 칠을 거두는 처리기를 한 번만 건다. 찾기 띠(`keep` 선택자) 안의 입력은 세지 않는다. */
export function clearOnEdit(doc, keep) {
  const off = () => { doc.removeEventListener("input", onInput, true); doc.removeEventListener("keydown", onKey, true); };
  const onInput = (e) => { if (keep && e.target && e.target.closest && e.target.closest(keep)) return; clear(); off(); };
  const onKey = (e) => { if (e.key === "Escape" && !isImeKeyEvent(e)) { clear(); off(); } }; // 한글 조합 중 Esc 는 조합 취소라 칠을 두다
  doc.addEventListener("input", onInput, true);
  doc.addEventListener("keydown", onKey, true);
  return off;
}

/** 입력칸·메모칸(input·textarea)의 첫 일치를 선택하고(선택 색이 강조) 세로 가운데로 굴린다. 일치가 없으면 false. 칸에 초점을 준다. */
export function selectInField(field, terms) {
  const [hit] = matchRanges(field.value || "", terms);
  if (!hit) return false;
  field.focus({ preventScroll: true });
  field.setSelectionRange(hit[0], hit[1]);
  // 선택(강조)은 글자를 쳐서 덮어쓰지 않게 — 첫 입력이 글자 넣기(insertText·붙이기·줄바꿈·한글 조합 시작)면 적용되기 전에 커서를 일치 끝으로 접는다.
  // 자르기(deleteByCut)·Backspace·Delete 처럼 사용자가 선택을 직접 지우려는 입력은 접지 않고 그대로 둔다(선택 전체가 지워진다). 어느 쪽이든 첫 입력에서 귀를 뗀다. 그 사이 사용자가 선택을 옮겼으면 건드리지 않는다.
  const [from, to] = hit, OVERWRITE = /^(insertText|insertFromPaste|insertFromDrop|insertReplacementText|insertLineBreak|insertParagraph|insertCompositionText)$/;
  const first = (e) => {
    field.removeEventListener("beforeinput", first, true);
    field.removeEventListener("compositionstart", first, true);
    const typing = e.type === "compositionstart" || OVERWRITE.test(e.inputType);
    if (typing && field.selectionStart === from && field.selectionEnd === to) field.setSelectionRange(to, to);
  };
  field.addEventListener("beforeinput", first, true);
  field.addEventListener("compositionstart", first, true);
  if (field.tagName === "TEXTAREA") {
    const top = lineTop(field, hit[0]);
    field.scrollTop = Math.max(0, top - field.clientHeight / 2 + (parseFloat(getComputedStyle(field).lineHeight) || 16) / 2);
  }
  return true;
}

/** textarea 안 `pos` 글자가 놓인 줄의 윗자리(px, 칸 안쪽 기준) — 같은 글꼴·폭의 숨은 칸에 앞 글을 넣어 잰다 */
function lineTop(ta, pos) {
  const doc = ta.ownerDocument, cs = getComputedStyle(ta), m = doc.createElement("div");
  for (const p of ["fontFamily", "fontSize", "fontWeight", "lineHeight", "letterSpacing", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "boxSizing", "tabSize"]) m.style[p] = cs[p];
  m.style.cssText += `;position:absolute;visibility:hidden;white-space:pre-wrap;overflow-wrap:break-word;height:auto;width:${ta.clientWidth + parseFloat(cs.borderLeftWidth) + parseFloat(cs.borderRightWidth)}px`;
  m.textContent = ta.value.slice(0, pos);
  const tip = doc.createElement("span");
  tip.textContent = "\u200b";
  m.append(tip);
  doc.body.append(m);
  const top = tip.offsetTop;
  m.remove();
  return top;
}

/** 한 칸(페이지·상자) 안에서 낱말을 찾아 보여 준다: 그려진 글에 있으면 모두 칠하고 첫 일치를 가운데로, 없으면 입력칸·메모칸의 첫 일치를 선택한다. 보였으면 true.
 *  사용자가 글을 고치거나 Esc 를 누르면 칠을 거둔다(`clearOnEdit`). */
export function markPage(el, query) {
  const terms = termsOf(query);
  if (!el || !terms.length) return false;
  const m = mark(el, terms);
  if (m.ranges.length) {
    m.setCurrent(0);
    m.center(0);
    clearOnEdit(el.ownerDocument);
    return true;
  }
  return [...el.querySelectorAll("input:not([type=checkbox]):not([type=radio]), textarea")].some((f) => selectInField(f, terms));
}

/** 찾기칸으로 거른 목록(일정 표·회의 목록, R0745) — 남은 줄 안에서 낱말을 모두 칠한다(`ergo-find-list`, 쪽 칠과 따로). 칸이 비면 그 목록의 칠을 거둔다. 거른 목록은 이미 짧아 굴리지 않는다.
 *  목록이 둘(일정 표·회의 목록) 이상이어도 서로 안 지우도록 목록 칸마다 Range 를 들고 있다가 한 Highlight 로 묶는다. */
const lists = new Map();
export function markList(listEl, query) {
  const terms = termsOf(query);
  if (terms.length) lists.set(listEl, rangesIn(listEl, terms)); else lists.delete(listEl);
  for (const el of [...lists.keys()]) if (!el.isConnected) lists.delete(el);
  if (!supported()) return;
  const all = [...lists.values()].flat();
  if (all.length) CSS.highlights.set(LIST, new Highlight(...all)); else CSS.highlights.delete(LIST);
}
