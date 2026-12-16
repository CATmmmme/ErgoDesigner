// 카드 펼침 보기(R0742, 사용자 2026-12-10 "그냥 펼쳐놓고 그림이 있는 카드를 보고 고르고 싶어"): 카드 도구(재료북·가공북·구매품북·편람)의 카드 목록을 세로형 카드 격자로 펼친다.
// 카드 한 장 = 그림(위) · 이름 · 분류 · 핵심 값 두 줄. 그림은 카드를 보일 때 하나씩 받아 오고(`loadFigure`, 동시 3개), 없거나 못 받으면 분류별 단색 도형 자리표시를 둔다.
// 이 모듈은 그리기만 한다 — 어떤 카드를 누르면 무엇을 하는지(상세로 들어가기·뒤로)는 부르는 쪽(book_view.js)이 정한다. 순수 함수(groupsOf·filterCards·toneOf)는 node 시험이 쓴다.
// 고전 스크립트: 브라우저에서는 window.padCardGallery, node 시험에서는 require() 가 같은 객체를 준다.
(function (root) {
  const txt = (x) => (x === null || x === undefined ? "" : String(x));
  const arr = (x) => (Array.isArray(x) ? x : []);
  const TONES = 6; // 분류 → 색·도형 여섯 가지(.cg-ph-0..5)
  const SHAPES = ["circle", "square", "hex", "tri", "diamond", "ring"];
  const MAX_LOADS = 3;

  /** 카드 목록 [{id,title,summary,group}] 의 분류 [{name,count}] — 처음 나온 순서. 분류가 빈 카드는 '기타'. */
  function groupsOf(cards) {
    const by = new Map();
    for (const c of arr(cards)) {
      const name = txt(c.group).trim() || "기타";
      by.set(name, (by.get(name) || 0) + 1);
    }
    return [...by].map(([name, count]) => ({ name, count }));
  }
  /** 분류 이름과 낱말(공백으로 가른 AND, 이름·분류·요약에서)로 좁힌다. 분류 ""(전체)는 거르지 않는다. */
  function filterCards(cards, { group = "", query = "" } = {}) {
    const words = txt(query).toLowerCase().split(/\s+/).filter(Boolean);
    return arr(cards).filter((c) => {
      if (group && (txt(c.group).trim() || "기타") !== group) return false;
      const hay = `${txt(c.title)} ${txt(c.group)} ${txt(c.summary)}`.toLowerCase();
      return words.every((w) => hay.includes(w));
    });
  }
  /** 분류의 색·도형 번호 0..5 — 분류 목록에서의 자리(같은 분류는 늘 같은 모양). */
  const toneOf = (groups, name) => Math.max(0, groups.findIndex((g) => g.name === name)) % TONES;

  function ce(document, tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  }
  // 자리표시 도형(분류별 단색 — 색은 CSS 가 .cg-ph-N 으로 건다). 한 변 64 의 정사각 상자 안.
  function placeholder(document, tone) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 64 64");
    svg.setAttribute("class", "cg-ph-svg");
    svg.setAttribute("aria-hidden", "true");
    const add = (tag, attrs) => { const n = document.createElementNS(ns, tag); for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v); svg.append(n); };
    switch (SHAPES[tone % SHAPES.length]) {
      case "circle": add("circle", { cx: 32, cy: 32, r: 20 }); break;
      case "square": add("rect", { x: 14, y: 14, width: 36, height: 36, rx: 4 }); break;
      case "hex": add("polygon", { points: "32,10 51,21 51,43 32,54 13,43 13,21" }); break;
      case "tri": add("polygon", { points: "32,12 54,50 10,50" }); break;
      case "diamond": add("polygon", { points: "32,9 55,32 32,55 9,32" }); break;
      default: add("circle", { cx: 32, cy: 32, r: 21, class: "cg-ph-hole" }); add("circle", { cx: 32, cy: 32, r: 9 });
    }
    return svg;
  }

  /**
   * 격자를 만든다. 옵션: cards [{id,title,summary,group}] · state {query, group}(부르는 쪽이 쥐고, 바꾸면 onState 로 알림) · figures Map(id → svg 글, ""=없음) ·
   * loadFigure(id) → Promise<svg 글> · sanitize(document, svg, title) → 노드 · onPick(id) · current(눌러 둔 카드 id, 표시만) · label.
   * 돌려주는 것: {el, destroy(), focusCard(id), counts()} — counts 는 {shown, total, svg, none, pending}.
   */
  function create(document, opts) {
    const cards = arr(opts.cards);
    const state = opts.state || { query: "", group: "" };
    const figures = opts.figures || new Map();
    const groups = groupsOf(cards);
    const box = ce(document, "section", "cg");
    box.setAttribute("aria-label", opts.label || "카드 펼침");

    // ---- 거르기: 글자 · 분류 칩 ----
    const bar = ce(document, "div", "cg-bar");
    const search = ce(document, "input", "wb-in cg-search");
    search.type = "search";
    search.placeholder = "카드 거르기";
    search.spellcheck = false;
    search.value = state.query || "";
    search.setAttribute("aria-label", "카드 거르기 — 이름·분류·설명");
    const status = ce(document, "span", "cg-count");
    status.setAttribute("role", "status");
    bar.append(search, status);
    const chips = ce(document, "div", "cg-chips");
    chips.setAttribute("role", "group");
    chips.setAttribute("aria-label", "분류");
    const chipBtns = new Map();
    const addChip = (name, label, n) => {
      const b = ce(document, "button", "cg-chip", `${label} ${n}`);
      b.type = "button";
      b.dataset.group = name;
      b.addEventListener("click", () => { state.group = state.group === name ? "" : name; if (opts.onState) opts.onState(state); apply(); });
      chipBtns.set(name, b);
      chips.append(b);
    };
    addChip("", "전체", cards.length);
    for (const g of groups) addChip(g.name, g.name, g.count);

    // ---- 카드 ----
    const grid = ce(document, "div", "cg-grid");
    grid.setAttribute("role", "list");
    const empty = ce(document, "p", "cg-empty", "맞는 카드가 없습니다");
    empty.hidden = true;
    const nodes = new Map();
    for (const c of cards) {
      const name = txt(c.group).trim() || "기타";
      const tone = toneOf(groups, name);
      const b = ce(document, "button", `cg-card${opts.current !== undefined && String(opts.current) === String(c.id) ? " on" : ""}`);
      b.type = "button";
      b.setAttribute("role", "listitem");
      b.dataset.card = String(c.id);
      b.setAttribute("aria-label", `${txt(c.title)}, ${name}. 눌러 상세로`);
      const fig = ce(document, "div", `cg-fig mf cg-ph-${tone}`);
      fig.dataset.fig = "pending";
      fig.append(placeholder(document, tone));
      const body = ce(document, "div", "cg-body");
      body.append(ce(document, "span", "cg-title", txt(c.title)), ce(document, "span", `cg-grp cg-ph-${tone}`, name), ce(document, "span", "cg-sum", txt(c.summary)));
      b.append(fig, body);
      b.addEventListener("click", () => { if (opts.onPick) opts.onPick(c.id); });
      grid.append(b);
      nodes.set(String(c.id), { card: c, b, fig, group: name });
    }
    box.append(bar, chips, grid, empty);

    function setFigure(n, svgText) {
      let svg = null;
      if (svgText) { try { svg = opts.sanitize ? opts.sanitize(document, svgText, txt(n.card.title)) : null; } catch { svg = null; } }
      if (svg) { n.fig.replaceChildren(svg); n.fig.dataset.fig = "svg"; n.fig.classList.add("has-svg"); }
      else n.fig.dataset.fig = "none";
    }
    const queue = [];
    let active = 0, dead = false;
    function pump() {
      while (!dead && active < MAX_LOADS && queue.length) {
        const n = queue.shift();
        if (n.fig.dataset.fig !== "pending" || n.asked) continue;
        n.asked = true;
        active += 1;
        Promise.resolve().then(() => opts.loadFigure(n.card.id)).then((t) => { figures.set(String(n.card.id), txt(t)); if (!dead) setFigure(n, txt(t)); }, () => { if (!dead) setFigure(n, ""); }).finally(() => { active -= 1; pump(); });
      }
    }
    const want = (n) => {
      if (figures.has(String(n.card.id))) { setFigure(n, figures.get(String(n.card.id))); return; }
      if (!opts.loadFigure || n.asked || queue.includes(n)) return;
      queue.push(n);
      pump();
    };
    // 화면에 들어온 카드부터 그림을 받는다(IntersectionObserver 가 없으면 보이는 카드 전부를 차례로).
    const io = typeof root.IntersectionObserver === "function" ? new root.IntersectionObserver((list) => { for (const en of list) if (en.isIntersecting) { const n = nodes.get(en.target.dataset.card); io.unobserve(en.target); if (n) want(n); } }, { rootMargin: "120px" }) : null;

    function apply() {
      const hit = new Set(filterCards(cards, state).map((c) => String(c.id)));
      for (const [id, n] of nodes) n.b.hidden = !hit.has(id);
      for (const [name, b] of chipBtns) { const on = name === (state.group || ""); b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); }
      status.textContent = hit.size === cards.length ? `${cards.length}장` : `${hit.size} / ${cards.length}장`;
      empty.hidden = hit.size > 0;
      for (const [id, n] of nodes) {
        if (n.b.hidden || n.watching) continue;
        n.watching = true;
        if (io) io.observe(n.b); else want(n);
      }
    }
    search.addEventListener("input", () => { state.query = search.value; if (opts.onState) opts.onState(state); apply(); });
    apply();

    // 화살표로 옆·위아래 카드로(위아래는 같은 가로 자리의 바로 윗·아랫줄)
    grid.addEventListener("keydown", (e) => {
      if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) return;
      const list = [...grid.children].filter((x) => !x.hidden);
      const at = list.indexOf(e.target.closest ? e.target.closest(".cg-card") : e.target);
      if (at < 0) return;
      let to = at;
      if (e.key === "ArrowLeft") to = at - 1;
      else if (e.key === "ArrowRight") to = at + 1;
      else if (e.key === "Home") to = 0;
      else if (e.key === "End") to = list.length - 1;
      else {
        const rect = list[at].getBoundingClientRect();
        const down = e.key === "ArrowDown";
        const rest = down ? list.slice(at + 1) : list.slice(0, at).reverse();
        const row = rest.find((x) => { const r = x.getBoundingClientRect(); return down ? r.top > rect.top + 1 : r.top < rect.top - 1; });
        if (row) { const top = row.getBoundingClientRect().top; to = list.indexOf(rest.filter((x) => Math.abs(x.getBoundingClientRect().top - top) < 2).sort((a, b) => Math.abs(a.getBoundingClientRect().left - rect.left) - Math.abs(b.getBoundingClientRect().left - rect.left))[0]); }
      }
      if (to < 0 || to >= list.length || to === at) return;
      e.preventDefault();
      list[to].focus();
    });

    return {
      el: box,
      destroy() { dead = true; if (io) io.disconnect(); queue.length = 0; },
      focusCard(id) { const n = nodes.get(String(id)); if (n && !n.b.hidden) { n.b.focus({ preventScroll: true }); n.b.scrollIntoView?.({ block: "nearest" }); return true; } return false; },
      counts() {
        const all = [...nodes.values()];
        const n = (k) => all.filter((x) => x.fig.dataset.fig === k).length;
        return { shown: all.filter((x) => !x.b.hidden).length, total: all.length, svg: n("svg"), none: n("none"), pending: n("pending") };
      },
    };
  }

  const api = { create, groupsOf, filterCards, toneOf };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padCardGallery = api;
})(typeof window !== "undefined" ? window : globalThis);
