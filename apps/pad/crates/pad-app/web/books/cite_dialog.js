// 교재 인용 대화상자(교재 팩 설계서 S4, docs/교재-팩.md 4-3): 교재 판 안에서 [인용] 을 누르면 판 위에 겹쳐 뜬다 — 새 판을 따로 열지 않는다.
//  · 순수 부분(`defaultSelection`·`requestAnchors`·`buildSpec`): cite.json 과 사용자가 고른 것에서 문서에 넣을 영역 객체(키가 영역 객체에 평평하게 — pad-core regions/cite.rs KEYS)를 만든다. DOM 없이 시험한다.
//  · 화면 부분(`open`): 앵커 체크 목록 · [그때 값 넣기]·[그림 넣기] · 활용 한 줄 · 미리 보기(문서에 남는 글 그대로) · [넣기]. 글은 모두 textContent 로 넣는다.
//  · 출처 줄은 해제할 수 없다(출처 주석을 지우지 않는 규칙) — 고른 앵커의 refs 는 늘 같이 간다.
// 고전 스크립트: 브라우저에서는 window.padCiteDialog, 노드에서는 module.exports.
(function (root) {
  const MAX_TEXT = 32 * 1024; // pad-core regions/cite.rs MAX_TEXT 와 같다
  const MAX_USE = 200;
  const bytes = (s) => (typeof TextEncoder === "function" ? new TextEncoder().encode(s).length : unescape(encodeURIComponent(s)).length);

  /** cite.json → 앵커 사전 `{id: 앵커}` */
  const byId = (cite) => Object.fromEntries(((cite && cite.anchors) || []).map((a) => [a.id, a]));

  /** 기본 선택: 지금 보이는 앵커(마지막 `pos`)가 이 장 앵커면 그것 하나 — 단계를 고르면 그 안 식·그림은 같이 간다. 없으면 첫 단계. */
  function defaultSelection(cite, posAnchor) {
    const map = byId(cite);
    if (posAnchor && map[posAnchor]) return [posAnchor];
    const first = ((cite && cite.anchors) || []).find((a) => a.kind === "step") || ((cite && cite.anchors) || [])[0];
    return first ? [first.id] : [];
  }

  /** 고른 앵커를 목록 순서로 정리하고, 이미 고른 단계가 품은 식(eqs)은 따로 싣지 않는다 */
  function chosenItems(cite, selected) {
    const map = byId(cite);
    const want = new Set(selected);
    const inside = new Set();
    for (const id of want) if (map[id] && map[id].kind === "step") for (const e of map[id].eqs || []) inside.add(e.id);
    return ((cite && cite.anchors) || []).filter((a) => want.has(a.id) && !(a.kind === "eq" && inside.has(a.id)));
  }

  /** 그림 앵커 id: 고른 그림 자신 → 고른 단계가 품은 그림 순 */
  function figCandidates(cite, selected) {
    const out = [];
    for (const a of chosenItems(cite, selected)) {
      if (a.kind === "fig") out.push(a.id);
      for (const f of a.figs || []) out.push(f);
    }
    const map = byId(cite);
    return [...new Set(out)].filter((id) => map[id] && map[id].kind === "fig");
  }

  /** 교재 틀에 `cite?` 로 물을 앵커: 그림 후보를 앞에(하네스는 첫 fig-* 하나만 돌려준다) + 고른 앵커 */
  function requestAnchors(cite, selected, withFigure) {
    const figs = withFigure ? figCandidates(cite, selected) : [];
    return [...new Set([...figs, ...chosenItems(cite, selected).map((a) => a.id)])];
  }

  /** 값 정의(고른 앵커의 values, id 로 합침) */
  function valueDefs(cite, selected) {
    const seen = new Map();
    for (const a of chosenItems(cite, selected)) for (const v of a.values || []) if (v && typeof v.id === "string" && !seen.has(v.id)) seen.set(v.id, v);
    return [...seen.values()];
  }

  const MAX_VALUES = 64; // pad-core regions/cite.rs MAX_VALUES 와 같다
  /** 값 정의 중 문서에 넣을 앞 MAX_VALUES 개와 못 넣고 남은 개수 */
  function limitedDefs(cite, selected) {
    const all = valueDefs(cite, selected);
    return { defs: all.slice(0, MAX_VALUES), cut: Math.max(0, all.length - MAX_VALUES) };
  }
  /** 값을 뺀 일 한 줄(없으면 빈 글) — 숫자가 아니라 뺀 것(설계 4-4a 7항)·64개를 넘어 뺀 것 */
  function skipNote(made) {
    const out = [];
    if (made && made.skipped) out.push(`값 ${made.skipped}개는 숫자가 아니라 뺐어요`);
    if (made && made.cut) out.push(`값 ${made.cut}개는 64개를 넘어 뺐어요`);
    return out.length ? `${out.join(" · ")}.` : "";
  }
  /** 값·그림을 교재에서 못 받는 까닭별 문구: 스크립트 꺼짐·틀이 아직 여는 중·(둘 다 아닌데 답이 없음 = 2초 초과) */
  function unavailableNote(why) {
    if (why === "scripts-off") return "스크립트가 꺼져 있어서 교재에서 값·그림을 읽을 수 없어요 — 값·그림 없이 글만 넣을까요?";
    if (why === "not-ready") return "교재가 아직 열리는 중이에요 — 잠시 뒤 다시 누르거나 값·그림 없이 글만 넣을까요?";
    return "교재가 2초 안에 값을 돌려주지 않았어요 — 값·그림 없이 글만 넣을까요?";
  }

  /** 출처 줄(고른 앵커의 refs id → cite.json refs 사전의 객체). 해제할 수 없다. */
  function refList(cite, selected) {
    const dict = (cite && cite.refs) || {};
    const out = [];
    const ids = new Set();
    const map = byId(cite);
    for (const a of chosenItems(cite, selected)) {
      // 그림(·출처 없는 식)은 자기 출처가 없다 — 속한 단계의 출처를 물려받는다(인용에 출처 줄이 비면 '원문 미확인'만 남는다)
      // refs 가 배열이 아니면(교재 쪽 이상한 값) 빈 목록 — 글·객체를 for-of 로 돌다 던지지 않는다
      const arr = (x) => (Array.isArray(x) ? x : []);
      const own = arr(a.refs).length ? arr(a.refs) : arr(a.step && map[a.step] && map[a.step].refs);
      for (const r of own) ids.add(r);
    }
    for (const id of ids) {
      const r = dict[id];
      if (r && typeof r === "object") out.push({ book: String(r.book ?? ""), where: String(r.where ?? ""), url: String(r.url ?? ""), checked: r.checked === true, note: String(r.note ?? "") });
    }
    return out;
  }

  function clip(text) {
    let s = String(text ?? "");
    if (bytes(s) <= MAX_TEXT) return s;
    while (bytes(s) > MAX_TEXT - 24) s = s.slice(0, Math.floor(s.length * 0.9));
    return `${s}… (이하 줄임)`;
  }

  const stamp = (d) => { const p = (n) => String(n).padStart(2, "0"); return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`; };

  /**
   * 영역 객체(`insert_region` 의 `spec`)를 만든다.
   * 인자: cite(cite.json) · selected(앵커 id 배열) · chapter `{pack, pack_version, book, bookTitle, id, title, sha256}` · use · answer(`cite` 답 `{values, fig}` 또는 null) · now(Date).
   * 돌려주는 값: `{spec, skipped, cut}` — skipped 는 수를 못 읽어 뺀 값 개수(Rust 가 `value` 를 수로 요구한다), cut 은 64개 한도를 넘어 못 넣은 값 개수.
   */
  function buildSpec({ cite, selected, chapter, use = "", answer = null, now = new Date() }) {
    const items = chosenItems(cite, selected).map((a) => {
      const title = String(a.title ?? "");
      const text = clip(a.text ?? "");
      const item = { anchor: a.id, kind: a.kind, title, text: text === title ? "" : text }; // 식·그림 앵커는 text 가 title 과 같다 — 같은 글을 거듭 싣지 않는다
      const eqs = a.kind === "eq" ? [{ id: a.id, text: String(a.title ?? ""), tex: String(a.tex ?? ""), note: String(a.note ?? "") }] : (a.eqs || []).map((e) => ({ id: e.id, text: String(e.text ?? ""), tex: String(e.tex ?? ""), note: String(e.note ?? "") }));
      item.eqs = eqs;
      return item;
    });
    if (answer && answer.fig) {
      const owner = items.find((i) => i.anchor === answer.fig.anchor) || items.find((i) => (byId(cite)[i.anchor].figs || []).includes(answer.fig.anchor));
      if (owner) owner.figure_svg = answer.fig.svg;
    }
    const { defs, cut } = limitedDefs(cite, selected);
    const got = new Map(((answer && answer.values) || []).map((v) => [v.id, v]));
    const values = [];
    let skipped = 0;
    for (const d of defs) {
      const g = got.get(d.id);
      if (!g) continue;
      if (g.v === null || g.v === undefined) { skipped += 1; continue; }
      values.push({ id: d.id, label: String(d.label ?? d.id), unit: String(d.unit ?? ""), value: g.v, shown: g.s, role: d.role === "in" ? "in" : "out" });
    }
    const spec = {
      v: 1,
      use: String(use).slice(0, MAX_USE),
      book: { pack: chapter.pack, pack_version: String(chapter.pack_version ?? ""), book: chapter.book, book_title: String(chapter.bookTitle ?? ""), chapter: chapter.id, chapter_title: String(chapter.title ?? ""), chapter_sha256: /^[0-9a-f]{64}$/.test(chapter.sha256 || "") ? chapter.sha256 : "" },
      items, values, refs: refList(cite, selected), cited_at: stamp(now),
    };
    return { spec, skipped, cut };
  }

  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const button = (document, cls, text, onclick) => {
    const b = ce(document, "button", cls, text);
    b.type = "button";
    if (onclick) b.addEventListener("click", onclick);
    return b;
  };

  /**
   * 대화상자를 연다(교재 판 `host` 안에 겹친다). 인자:
   *   host   겹칠 요소(판 본문) · ctx `{document, edit(op), insertAt(), request(anchors, valueIds, figIds) → Promise<답|null>, done(), pos, chapter, cite}`
   * 돌려주는 값: `{close()}`. Esc 는 window 캡처로 받아 판(panel.js)의 document 캡처보다 먼저 이 상자만 닫는다.
   */
  function open(host, ctx) {
    const document = ctx.document;
    const win = document.defaultView || root;
    const cite = ctx.cite;
    const chosen = new Set(defaultSelection(cite, ctx.pos));
    const veil = ce(document, "div", "cd-veil");
    const box = ce(document, "div", "cd-box");
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    box.setAttribute("aria-label", "교재 인용");
    veil.append(box);
    box.append(ce(document, "h3", "cd-title", `인용 — ${ctx.chapter.bookTitle} · ${ctx.chapter.title}`));

    const list = ce(document, "div", "cd-list");
    const boxes = [];
    for (const a of cite.anchors || []) {
      const label = ce(document, "label", `cd-row cd-${a.kind}`);
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = chosen.has(a.id);
      cb.dataset.anchor = a.id;
      cb.addEventListener("change", () => { if (cb.checked) chosen.add(a.id); else chosen.delete(a.id); paint(); });
      label.append(cb, ce(document, "span", "cd-kind", { step: "단계", eq: "식", fig: "그림" }[a.kind] || a.kind), ce(document, "span", "cd-t", a.title || a.id));
      list.append(label);
      boxes.push(cb);
    }
    const sw = (text, on) => { const l = ce(document, "label", "cd-sw"); const c = document.createElement("input"); c.type = "checkbox"; c.checked = on; c.addEventListener("change", paint); l.append(c, ce(document, "span", "", text)); return [l, c]; };
    const [valL, valC] = sw("그때 값 넣기", true);
    const [figL, figC] = sw("그림 넣기", true);
    const switches = ce(document, "div", "cd-switches");
    switches.append(valL, figL);
    const useL = ce(document, "label", "cd-use");
    const use = document.createElement("input");
    use.type = "text"; use.maxLength = MAX_USE; use.placeholder = "예: 접촉 응력 확인에 헤르츠 점접촉식 사용";
    use.addEventListener("input", paint);
    useL.append(ce(document, "span", "", "이 설계에 어떻게 썼나"), use);
    const preview = ce(document, "div", "cd-preview");
    preview.setAttribute("aria-label", "문서에 남는 글 미리 보기");
    const note = ce(document, "p", "cd-note");
    note.setAttribute("role", "status");
    const go = button(document, "wb-btn primary cd-go", "넣기", () => submit(true));
    const cancel = button(document, "wb-btn cd-cancel", "취소", () => close());
    const noVal = button(document, "wb-btn cd-novalue", "값 없이 넣기", () => submit(false));
    noVal.hidden = true;
    const actions = ce(document, "div", "cd-actions");
    actions.append(go, noVal, cancel);
    box.append(list, switches, useL, preview, note, actions);

    const sel = () => [...chosen];
    function paint() {
      const { spec } = buildSpec({ cite, selected: sel(), chapter: ctx.chapter, use: use.value, answer: null });
      const parts = [];
      for (const it of spec.items) {
        const sec = ce(document, "div", "cd-item");
        sec.append(ce(document, "strong", "", it.title || it.anchor));
        if (it.text) sec.append(ce(document, "p", "", it.text.length > 160 ? `${it.text.slice(0, 160)}…` : it.text));
        if (it.eqs.length) sec.append(ce(document, "p", "cd-eqs", `식 ${it.eqs.length}개: ${it.eqs.map((e) => e.text).join(" · ").slice(0, 160)}`));
        parts.push(sec);
      }
      const { defs, cut } = limitedDefs(cite, sel());
      if (valC.checked && defs.length) parts.push(ce(document, "p", "cd-vals", `값 ${defs.length}개를 교재 화면에서 읽어 와요: ${defs.map((d) => d.label || d.id).join(", ")}${cut ? ` — ${cut}개는 64개를 넘어 뺄게요` : ""}`));
      if (figC.checked && figCandidates(cite, sel()).length) parts.push(ce(document, "p", "cd-vals", "그림 하나를 같이 넣어요"));
      parts.push(ce(document, "p", "cd-refs", spec.refs.length ? `출처 ${spec.refs.length}건 — 해제할 수 없어요${spec.refs.some((r) => !r.checked) ? " (원문 미확인 포함)" : ""}` : "이 앵커에는 출처가 없어요"));
      preview.replaceChildren(...parts);
      go.disabled = !chosen.size || busy;
      valL.hidden = !defs.length; figL.hidden = !figCandidates(cite, sel()).length;
    }
    let busy = false;
    async function submit(ask) {
      if (busy || !chosen.size) return;
      busy = true; go.disabled = true; noVal.hidden = true; note.textContent = "";
      let answer = null;
      const defs = limitedDefs(cite, sel()).defs;
      const wantVal = valC.checked && defs.length > 0;
      const figs = figC.checked ? figCandidates(cite, sel()) : [];
      if (ask && (wantVal || figs.length)) {
        const why = ctx.why ? ctx.why() : null; // 스크립트 꺼짐·아직 여는 중이면 2초를 기다리지 않고 바로 알린다
        if (why) { busy = false; go.disabled = false; noVal.hidden = false; note.textContent = unavailableNote(why); return; }
        note.textContent = "교재에서 값을 읽는 중…";
        answer = await ctx.request(requestAnchors(cite, sel(), figC.checked), wantVal ? defs.map((d) => d.id) : [], figs);
        if (!answer) {
          busy = false; go.disabled = false; noVal.hidden = false;
          note.textContent = unavailableNote(null);
          return;
        }
      }
      const made = buildSpec({ cite, selected: sel(), chapter: ctx.chapter, use: use.value, answer });
      const ok = await ctx.edit({ op: "insert_region", kind: "cite", spec: made.spec, ...ctx.insertAt() });
      busy = false;
      if (ok) { close(); ctx.done(made); } else { go.disabled = false; note.textContent = "넣지 못했어요 — 위 알림을 확인하세요."; }
    }
    function onKey(e) {
      if (e.key !== "Escape" || (typeof isImeKeyEvent === "function" && isImeKeyEvent(e))) return; // 조합 중 Esc 는 글 조합 취소 몫
      e.preventDefault(); e.stopPropagation();
      close();
    }
    win.addEventListener("keydown", onKey, true);
    let closed = false;
    function close() {
      if (closed) return;
      closed = true;
      win.removeEventListener("keydown", onKey, true);
      veil.remove();
      ctx.closed && ctx.closed();
    }
    host.append(veil);
    paint();
    (boxes.find((b) => b.checked) || use).focus?.({ preventScroll: true });
    return { close, el: veil, isOpen: () => !closed };
  }

  const api = { defaultSelection, chosenItems, figCandidates, requestAnchors, valueDefs, limitedDefs, skipNote, unavailableNote, refList, buildSpec, open, MAX_TEXT };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padCiteDialog = api;
})(typeof window !== "undefined" ? window : globalThis);
