// 기구 펼쳐 보기(R2): 메커니즘북 기구 카드를 격자로 펼쳐 작은 anatomy 도식·이름·입력→출력 움직임을 보이고, 올리거나 누르면 그 카드만 움직이며, 고르면 onPick(kind) 로 넘긴다.
// 쓰임 셋(opts): 기본 = 기구 영역의 '기구 펼쳐 보기' 단추(고르면 onPick 하고 호출자가 닫는다) · keep = 메커니즘북 '펼쳐보기' 종류(닫히지 않고 계속 구경, 카드를 누르면 격자 위에 큰 도식 — 입력 각 막대·재생) ·
// still = 인쇄(필터·움직임·누름 없이 13장 정지 그림). opts.kinds(기구 id 목록)를 주면 그 기구만 그 순서로 보이고 분류 칩은 없다(선정 쪽 '맞는 기구' 격자, 고르면 onPick) — handle.mark(kind) 는 그 카드에 aria-current.
// 도식은 mechanism_figure.js·mechanism_book.js 의 FIGURES 를 그대로 쓴다(우리가 그린 것이라 앱에 싣는다). 교재 인용 글은 넣지 않는다(note-0363) —
// BOOK 팩이 있으면 호출자가 opts.info(kind) → { summary, source } 로 팩의 설명·출처를 넘기고, 없으면(null) 그림·이름만 보인다.
// 성능: 처음 화면에 들어올 때 한 번 그리고, 움직이는 것은 올린·초점 둔·누른 카드 하나뿐이다. prefers-reduced-motion 이면 멈춘 그림.
(function (root) {
  "use strict";
  const MF = root.padMechFigure || (typeof require === "function" ? require("./mechanism_figure.js") : null);
  if (!MF) return;
  if (typeof require === "function") require("./mechanism_book.js");
  const IN = { rotary: "회전", linear: "직선", oscillating: "요동" };
  const OUT = { linear_feed: "직선 이송", linear_recip: "직선 왕복", oscillating: "요동", rotary: "회전", intermittent_rotary: "간헐 회전" };
  // 좁히기 분류: [id, 이름, 해당 여부]
  const GROUPS = [
    ["rl", "회전 → 직선", ([i, o]) => i === "rotary" && (o === "linear_feed" || o === "linear_recip")],
    ["rr", "회전 → 회전", ([i, o]) => i === "rotary" && o === "rotary"],
    ["ro", "회전 → 요동", ([i, o]) => i === "rotary" && o === "oscillating"],
    ["ri", "→ 간헐 회전", ([, o]) => o === "intermittent_rotary"],
    ["ll", "직선·요동 → 직선", ([i, o]) => i !== "rotary" && o === "linear_recip"],
  ];
  const motionText = (mo) => `${IN[mo[0]] ?? mo[0]} → ${OUT[mo[1]] ?? mo[1]}`;
  const ORDER = ["ball_screw", "rack_pinion", "belt", "slider_crank", "four_bar", "scotch_yoke", "plate_cam", "cylindrical_cam", "geneva", "ratchet", "toggle", "worm", "gear_train"];
  const kindsList = () => ORDER.filter((k) => MF.FIGURES[k]).concat(Object.keys(MF.FIGURES).filter((k) => !ORDER.includes(k)));
  // 닫았다 다시 열 때마다 투영(그림 경계 맞춤)을 다시 재지 않게 도식 모델은 종류별로 한 번만 만든다(모델이 투영 캐시의 열쇠).
  let noteSeq = 0; // 설명 글 id(aria-describedby)는 갤러리가 여럿 떠도 겹치지 않게 모듈 하나가 센다
  const models = new Map();
  const modelOf = (kind) => { if (!models.has(kind)) models.set(kind, MF.model(kind, "qualitative", null)); return models.get(kind); };
  const make = (doc, tag, cls, text) => { const n = doc.createElement(tag); if (cls) n.className = cls; if (text !== undefined) n.textContent = text; return n; };

  function mount(doc, opts = {}) {
    const onPick = typeof opts.onPick === "function" ? opts.onPick : () => {};
    const keep = !!opts.keep, still = !!opts.still;
    const reduce = !!(root.matchMedia && root.matchMedia("(prefers-reduced-motion: reduce)").matches);
    const canRun = !reduce && typeof root.requestAnimationFrame === "function";
    const node = make(doc, "section", `mf mg${keep ? " mg-keep" : ""}${still ? " mg-still" : ""}`);
    node.setAttribute("aria-label", "기구 펼쳐 보기");
    const detailBox = make(doc, "div", "mg-detail-box");
    const bar = make(doc, "div", "mg-filter");
    bar.setAttribute("role", "group");
    bar.setAttribute("aria-label", "움직임 분류");
    const grid = make(doc, "div", "mg-grid");
    const only = Array.isArray(opts.kinds) ? opts.kinds : null;
    node.append(...(still || only ? [grid] : [detailBox, bar, grid]));
    const cards = [];
    let frame = 0, last = 0, current = null, dead = false, detail = null;
    // 큰 도식(keep): 한 장만. 닫을 때 그 카드의 프레임·재생을 놓는다.
    const closeDetail = () => {
      if (!detail) return;
      const st = detail.card.state;
      st.playing = false;
      if (st.frame) root.cancelAnimationFrame?.(st.frame);
      st.frame = 0;
      detailBox.replaceChildren();
      detail = null;
    };
    const openDetail = (c) => {
      closeDetail();
      stopAll();
      const head = make(doc, "div", "mg-detail-head");
      const title = make(doc, "span", "mg-detail-title", `${c.f.name} — ${motionText(c.f.motion)}`);
      const close = make(doc, "button", "mg-detail-close", "닫기");
      close.type = "button";
      close.setAttribute("aria-label", `${c.f.name} 큰 도식 닫기`);
      close.addEventListener("click", () => { closeDetail(); c.el.focus?.(); });
      head.append(title, close);
      const card = MF.mount(doc, c.m, {});
      const box = make(doc, "section", "mg-detail");
      box.setAttribute("aria-label", `${c.f.name} 큰 도식`);
      box.append(head, card.node);
      detailBox.append(box);
      detail = { kind: c.kind, card, box, opener: c };
      box.setAttribute("tabindex", "-1"); // 열면 초점이 큰 도식으로 간다(Tab 이 격자 다음 카드로 가지 않게)
      box.scrollIntoView?.({ block: "nearest" });
      box.focus?.({ preventScroll: true });
    };
    // Esc 로 큰 도식을 닫고 초점을 연 카드로 돌린다(큰 도식 안이든 격자 카드든 이 갤러리 안이면).
    node.addEventListener("keydown", (e) => {
      if (e && e.key === "Escape" && !isImeKeyEvent(e) && detail) {
        const opener = detail.opener;
        closeDetail();
        opener.el.focus?.();
        e.preventDefault?.();
        e.stopPropagation?.();
      }
    });
    // 갤러리가 떼어졌거나(영역 삭제·가상화 접기) 닫혀 있으면 프레임 루프를 이어 가지 않는다: 떼어짐은 node.isConnected, 숨김은 IntersectionObserver 의 visible.
    const stopAll = () => { if (frame) root.cancelAnimationFrame?.(frame); frame = last = 0; current = null; for (const c of cards) c.active = false; };
    const loop = (now) => {
      frame = 0;
      if (dead || node.isConnected === false) { stopAll(); return; }
      const dt = last ? Math.min((now - last) / 1000, 1 / 20) : 1 / 60;
      last = now;
      let any = false;
      if (detail && detail.card.state.playing) { stopAll(); return; } // 동시에 도는 것은 하나: 큰 도식이 재생 중이면 격자 카드는 멈춘다
      for (const c of cards) if (c.active && c.rendered && c.visible && !c.el.hidden) { c.t += c.f.speed * dt; c.paint(); any = true; }
      if (any) frame = root.requestAnimationFrame(loop); else last = 0;
    };
    const wake = () => { if (canRun && !dead && !frame) frame = root.requestAnimationFrame(loop); };
    const io = typeof root.IntersectionObserver === "function" ? new root.IntersectionObserver((es) => { for (const e of es) { const c = cards.find((x) => x.el === e.target); if (!c) continue; c.visible = e.isIntersecting; if (e.isIntersecting && !c.rendered) c.paint(); if (e.isIntersecting && c.active) wake(); } }, { rootMargin: "120px" }) : null;

    // BOOK 팩 글(opts.info(kind) → {summary, source}|null)을 카드에 붙이거나 갱신하거나 뗀다. 전문은 카드 단추 자신의 title 과 aria-describedby 로(자식은 pointer-events:none 이라 자식 title 은 안 뜬다). 글은 textContent·속성 값으로만.
    const noteOf = (c) => {
      const info = typeof opts.info === "function" ? opts.info(c.kind) : null;
      const text = info && (info.summary || info.source) ? [info.summary, info.source].filter(Boolean).join(" — ") : "";
      if (!text) {
        if (!c.note) return;
        c.note = null;
        c.el.replaceChildren(c.pic, c.name, c.mo);
        c.el.removeAttribute?.("title");
        c.el.removeAttribute?.("aria-describedby");
        return;
      }
      if (!c.note) {
        c.note = make(doc, "span", "mg-note");
        c.note.id = `mg-note-${++noteSeq}`;
        c.el.append(c.note);
        c.el.setAttribute("aria-describedby", c.note.id);
      }
      c.note.textContent = text;
      c.el.setAttribute("title", text);
    };
    for (const kind of only ? only.filter((k) => MF.FIGURES[k]) : kindsList()) {
      const f = MF.FIGURES[kind], m = modelOf(kind);
      if (!m || !f.motion) continue;
      const el = make(doc, still ? "div" : "button", "mg-card");
      if (!still) el.type = "button";
      el.setAttribute("data-kind", kind);
      if (!still) el.setAttribute("aria-label", `${f.name} — ${motionText(f.motion)}. ${keep || only ? "누르면 크게 봅니다" : "누르면 기구 영역에 넣습니다"}`);
      const pic = make(doc, "div", "mg-pic");
      const name = make(doc, "span", "mg-name", f.name);
      const mo = make(doc, "span", "mg-motion", motionText(f.motion) + (f.calc ? " · 계산 있음" : ""));
      el.append(pic, name, mo);
      const c = { kind, f, m, el, pic, name, mo, note: null, t: m.theta0 || 90, active: false, rendered: false, visible: true, group: GROUPS.find((g) => g[2](f.motion))?.[0] ?? "ll" };
      noteOf(c);
      c.paint = () => { pic.innerHTML = MF.svgOf(m, c.t); c.rendered = true; };
      // 한 번에 한 장: 새 카드가 움직이면 앞서 움직이던 카드(초점·포인터 어느 쪽이든)는 멈춘다.
      const on = () => { if (current && current !== c) current.active = false; current = c; c.active = true; wake(); };
      const off = () => { c.active = false; if (current === c) current = null; };
      if (!still) {
        el.addEventListener("pointerenter", on); el.addEventListener("pointerleave", off);
        el.addEventListener("focus", on); el.addEventListener("blur", off);
        el.addEventListener("pointerdown", on);
        el.addEventListener("click", () => (keep ? openDetail(c) : onPick(kind)));
      }
      cards.push(c);
      grid.append(el);
      if (io && !still) io.observe(el); else c.paint();
    }
    const state = { filter: "all" };
    const apply = (id) => {
      state.filter = id;
      for (const c of cards) c.el.hidden = !(id === "all" || c.group === id);
      for (const [cid, b] of chipEls) b.setAttribute("aria-pressed", String(cid === id));
      for (const c of cards) if (!c.el.hidden && !c.rendered && !io) c.paint();
    };
    const chips = [["all", "전체"], ...GROUPS.filter((g) => cards.some((c) => c.group === g[0])).map((g) => [g[0], g[1]])];
    const chipEls = [];
    for (const [id, label] of chips) {
      const b = make(doc, "button", "mg-chip", label);
      b.type = "button";
      b.setAttribute("data-filter", id);
      b.addEventListener("click", () => apply(id));
      chipEls.push([id, b]);
      bar.append(b);
    }
    apply("all");
    return { node, cards, state, apply, refreshInfo: () => { for (const c of cards) noteOf(c); }, mark: (k) => { for (const c of cards) { if (c.kind === k) c.el.setAttribute("aria-current", "true"); else c.el.removeAttribute?.("aria-current"); } },  count: () => cards.filter((c) => !c.el.hidden).length, openDetail: (k) => { const c = cards.find((x) => x.kind === k); if (c) openDetail(c); }, get detail() { return detail; }, destroy() { dead = true; if (io) io.disconnect(); closeDetail(); stopAll(); }, get destroyed() { return dead; } };
  }

  const api = { mount, GROUPS, motionText, kindsList };
  if (root.padMechGallery === undefined) root.padMechGallery = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
