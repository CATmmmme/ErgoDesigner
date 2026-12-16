// 찾은 글 강조(R0745, ErgoDesigner 한 곳에서 찾기·패드 문서 찾기): 화면에 그려진 글(DOM 글 노드)에서 낱말이 나온 모든 자리를 칠하고 지금 일치를 세로 가운데로 굴린다.
// 칠은 CSS Custom Highlight API(`::highlight(ergo-find)`·`ergo-find-now`)라 글·DOM 은 그대로다(편집기·ProseMirror 가 다시 그리지 않는다). 이 API 가 없는 웹뷰에서는 칠은 건너뛰고 굴리기만 한다.
// 입력칸(textarea·input)·MathLive 칸·KaTeX 의 MathML 사본은 건너뛴다 — 그런 영역은 `.region.find-current` 로 영역 단위 강조가 대신한다(app.css).
// 규칙은 찾기와 같다: 대소문자 무시(글자마다 첫 소문자 글자로 — 위치가 안 어긋난다, search.rs `lower` 와 같은 방식), 한글은 NFC·NFD 둘 다 맞춘다.
(function (root) {
  const MAX_TERMS = 8, MAX_QUERY_CHARS = 200, MAX_RANGES = 5000; // 한 곳에서 찾기(search.rs)가 보는 낱말·글자 수 상한과 같다
  const SKIP = "textarea, input, select, script, style, math-field, .katex-mathml, [hidden]";
  const BLOCK = "p, div, li, h1, h2, h3, h4, h5, h6, td, th, tr, output, section, pre, blockquote";

  const lowerOne = (c) => {
    const f = String.fromCodePoint(c.toLowerCase().codePointAt(0));
    return f.length === c.length ? f : c; // 소문자가 길이를 바꾸면 원래 글자
  };
  /** 길이(UTF-16)를 보존하는 소문자화 */
  function foldCase(s) {
    let out = "";
    for (const c of String(s)) out += lowerOne(c);
    return out;
  }
  /** 찾기 탭 검색어 → 낱말들(공백으로 나눔, 소문자, 낱말 8개·200자까지) — `search.rs terms` 와 같다 */
  function termsOf(query) {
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
  function matchRanges(text, terms, opts = {}) {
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
  function collect(el) {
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

  const supported = () => typeof CSS !== "undefined" && !!CSS.highlights && typeof Highlight === "function";
  const NAME = "ergo-find", NOW = "ergo-find-now";

  /** `el` 안의 글에서 낱말 자리를 모두 칠한다. 돌려주는 값: {ranges, setCurrent(i), center(i)} — ranges 는 문서 순서의 Range 들 */
  function mark(el, terms, opts = {}) {
    clear();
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
  function clear() {
    if (!supported()) return;
    CSS.highlights.delete(NAME);
    CSS.highlights.delete(NOW);
  }

  /** 범위의 세로 중심이 스크롤 칸(가까운 칸부터 바깥으로)의 가운데 오게 굴린다. 끝에 닿아 가운데가 불가능하면 닿는 데까지. */
  function centerRange(range) {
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
  function clearOnEdit(doc, keep) {
    const off = () => { doc.removeEventListener("input", onInput, true); doc.removeEventListener("keydown", onKey, true); };
    const onInput = (e) => { if (keep && e.target && e.target.closest && e.target.closest(keep)) return; clear(); off(); };
    const onKey = (e) => { if (e.key === "Escape" && !(typeof isImeKeyEvent === "function" ? isImeKeyEvent(e) : e.isComposing)) { clear(); off(); } }; // 한글 조합 중 Esc 는 조합 취소라 칠을 두다
    doc.addEventListener("input", onInput, true);
    doc.addEventListener("keydown", onKey, true);
    return off;
  }

  const api = { foldCase, termsOf, matchRanges, collect, mark, clear, centerRange, clearOnEdit, supported };
  if (typeof module !== "undefined") module.exports = api;
  else root.padFindMark = api;
})(globalThis);
