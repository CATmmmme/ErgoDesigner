// 교재 인용 영역 `cite`(교재 팩 설계서 S4, docs/교재-팩.md 4-4·4-5): 교재를 읽다가 문서에 남긴 '이 설계에 이런 이론을 썼다'는 증빙.
// 정적 영역 — 계산에 들지 않고 코드를 돌리지 않는다. 글·식·그림·출처는 문서 안 복사본이라 팩이 없어도 읽히고 인쇄된다(Rust `pad-core regions/cite.rs`).
// 저장 모양: 영역 객체에 평평한 키 `{v, use, book, items, values, refs, cited_at}` — 화면에는 `row.view.spec` 으로 온다. 고치는 곳은 '활용' 한 줄뿐: `{op:"kind", kind:"cite", region, spec:<전체>}`.
// 화면은 간추린 모습(R0685): 칩 한 줄(교재·장·단계·판) + 상태 칩 + [교재에서 열기] · 활용 한 줄 · 값 칩(입력은 direct 색, 결과는 결과색) · 접힘(글·식·그림·출처). 접힘 상태는 화면만, 문서에 저장하지 않는다.
// 인쇄(print)는 전부 싣는다: 머리·활용·값 표·글·식·그림·출처(+'원문 미확인')·판·인용 시각.
// 그림은 문서에서 읽을 때마다 허용 목록 정화(books/state.js sanitizeSvg)를 다시 거쳐 `<img data:>` 로만 그린다 — 손으로 고친 파일의 그림도 스크립트가 못 돈다. 글은 모두 textContent.
(function (root) {
  "use strict";
  let host = null; // {status(args) → book_status 응답, open({start, anchor}, from)}
  const states = new WeakMap();

  const el = (doc, tag, cls, text) => {
    const n = doc.createElement(tag);
    if (cls) n.className = cls;
    if (text !== undefined) n.textContent = text;
    return n;
  };
  const arr = (v) => (Array.isArray(v) ? v : []);
  /** 항목 목록: 객체인 것만(손으로 고친 파일의 null·숫자·글 항목은 건너뛴다 — Rust `parse` 는 이런 파일을 거절하지만 열기는 관대하다) */
  const objs = (v) => arr(v).filter((x) => x && typeof x === "object" && !Array.isArray(x));
  const str = (v) => (typeof v === "string" ? v : "");
  const BK = (spec) => (spec && typeof spec.book === "object" && spec.book) || {};
  const key = (spec) => { const b = BK(spec); return `${str(b.pack)}/${str(b.book)}/${str(b.chapter)}`; };
  /** 칩 줄 글: `교재 · 장 · 첫 단계(외 n) · 판` */
  function chipTexts(spec) {
    const b = BK(spec);
    const items = objs(spec && spec.items);
    const first = items[0] ? str(items[0].title) || str(items[0].anchor) : "";
    const more = items.length > 1 ? ` 외 ${items.length - 1}` : "";
    return [str(b.book_title) || str(b.book), str(b.chapter_title) || str(b.chapter), first ? first + more : "", str(b.pack_version) ? `판 ${str(b.pack_version)}` : ""].filter(Boolean);
  }
  /** 값 칩 글 `하중 F 100 N` */
  const valueText = (v) => `${str(v.label) || str(v.id)} ${str(v.shown)}`.trim();

  /** 그림: 정화한 SVG 만 `<img data:>` 로 — 정화 못 하면 자리 글 */
  function figure(doc, svg, alt) {
    const S = root.padBookState;
    const clean = S && typeof svg === "string" ? S.sanitizeSvg(svg) : null;
    if (!clean) return el(doc, "p", "cite-nofig", "(그림을 그릴 수 없어요)");
    const img = doc.createElement("img");
    img.className = "cite-fig";
    img.alt = alt || "인용한 그림";
    img.src = S.svgDataUrl(clean);
    return img;
  }
  /** 식: tex 가 있고 수식 그리기가 있으면 그것, 아니면 글 그대로(식 글은 평문) */
  function equation(doc, eq, markup) {
    const box = el(doc, "div", "cite-eq");
    let done = false;
    if (markup && str(eq.tex)) {
      try { const html = markup(str(eq.tex)); if (html) { const m = el(doc, "span", "cite-eq-math"); m.innerHTML = html; box.append(m); done = true; } } catch { /* 글로 */ }
    }
    if (!done) box.append(el(doc, "code", "cite-eq-text", str(eq.text)));
    if (str(eq.note)) box.append(el(doc, "div", "cite-note", str(eq.note)));
    return box;
  }
  function refLine(doc, r) {
    const li = el(doc, "li", "cite-ref");
    li.append(el(doc, "span", "", str(r.book)));
    if (str(r.where)) li.append(el(doc, "span", "cite-ref-where", ` — ${str(r.where)}`));
    if (str(r.url)) li.append(el(doc, "span", "cite-ref-url", ` (${str(r.url)})`));
    if (r.checked !== true) li.append(el(doc, "span", "chip v-unsupported cite-unchecked", "원문 미확인"));
    if (str(r.note)) li.append(el(doc, "div", "cite-note", str(r.note)));
    return li;
  }
  /** 영역 하나의 식 글(text·tex·note) 총 바이트 상한 — Rust `pad_core::regions::cite::MAX_EQ_TOTAL`(2 × MAX_TEXT 32 KiB)과 같다. 파일을 열 때는 모양 검사를 안 거치므로(손으로 고친 파일) 그릴 때도 같은 상한을 건다(2회차 2번). */
  const MAX_EQ_TOTAL = 64 * 1024;
  const eqBytes = (it) => objs(it.eqs).reduce((n, e) => n + utf8Len(e.text) + utf8Len(e.tex) + utf8Len(e.note), 0);
  const utf8Len = (v) => (typeof v === "string" ? (typeof TextEncoder === "function" ? new TextEncoder().encode(v).length : unescape(encodeURIComponent(v)).length) : 0);
  /** 식이 너무 많은 인용인가(그리지 않는다 — 수식 그리기가 멈추지 않게. 글·그림·출처는 그대로 그린다) */
  const tooManyEqs = (spec) => objs(spec.items).reduce((n, it) => n + eqBytes(it), 0) > MAX_EQ_TOTAL;
  /** 인용한 글·식·그림·출처(접힘 안과 인쇄가 같이 쓴다) */
  function bodyParts(doc, spec, markup) {
    const out = [];
    const skipEqs = tooManyEqs(spec);
    for (const it of objs(spec.items)) {
      const sec = el(doc, "section", "cite-item");
      const eqs = objs(it.eqs);
      // 식만 고른 항목은 제목이 식 글 자체다 — 제목과 식을 따로 그리면 같은 식이 두 번 보인다
      if (!(it.kind === "eq" && eqs.length === 1 && str(eqs[0].text) === str(it.title))) sec.append(el(doc, "h4", "cite-item-t", str(it.title) || str(it.anchor)));
      if (str(it.text)) sec.append(el(doc, "p", "cite-text", str(it.text)));
      if (skipEqs) { if (eqs.length) sec.append(el(doc, "p", "cite-note cite-eq-skipped", "(식이 너무 많아 그리지 않았어요)")); } else for (const e of eqs) sec.append(equation(doc, e, markup));
      if (str(it.figure_svg)) sec.append(figure(doc, it.figure_svg, str(it.title)));
      out.push(sec);
    }
    const refs = objs(spec.refs);
    const r = el(doc, "section", "cite-refs");
    r.append(el(doc, "h4", "cite-item-t", "출처"));
    if (refs.length) { const ul = el(doc, "ul"); for (const x of refs) ul.append(refLine(doc, x)); r.append(ul); } else r.append(el(doc, "p", "cite-note", "출처 줄이 없는 인용이에요 — 원문 미확인"));
    out.push(r);
    return out;
  }

  /** 값 칩 줄 `입력 칩들 → 결과 칩들` */
  function valueChips(doc, spec) {
    const vals = objs(spec.values);
    if (!vals.length) return null;
    const line = el(doc, "div", "cite-values");
    const ins = vals.filter((v) => v.role === "in");
    const outs = vals.filter((v) => v.role !== "in");
    const add = (list, cls) => { for (const v of list) { const c = el(doc, "span", `cite-chip ${cls}`, valueText(v)); c.title = str(v.id); line.append(c); } };
    add(ins, "direct");
    if (ins.length && outs.length) line.append(el(doc, "span", "cite-arrow", "→"));
    add(outs, "result");
    return line;
  }

  /** 상태 판정 → {chip, openOk, anchor}(4-5 표). 읽지 못하면 칩 없음·열기만 끈다. */
  function judge(spec, st, failed) {
    const anchors = objs(spec.items).map((i) => str(i.anchor));
    const first = anchors[0] || null;
    // 호스트가 상태를 못 줬다(거부·빈 답) — `failed` 면 조용히 지나가지 않고 칩으로 알린다. 호스트가 없는 환경(문서만 읽기)은 칩 없음.
    if (failed) return { chip: "상태를 확인하지 못했어요", cls: "v-stale", openOk: false, anchor: first, gone: false, hint: "교재 상태를 읽지 못했어요 — 문서의 인용 글은 그대로예요" };
    if (!st || typeof st.state !== "string") return { chip: "", cls: "", openOk: false, anchor: first, gone: false };
    if (st.state === "missing") return { chip: "팩 없음", cls: "v-unsupported", openOk: false, anchor: first, gone: false, hint: "지금은 교재(BOOK) 팩이 제공되지 않아 열 수 없습니다" };
    const a = st.anchors || {};
    const alias = a.alias && typeof a.alias === "object" ? a.alias : {};
    const gone = Array.isArray(a.missing) && first && a.missing.includes(first) && !alias[first];
    const anchor = first && alias[first] ? alias[first] : first;
    if (gone) return { chip: "그 단계가 없어졌어요", cls: "v-stale", openOk: true, anchor: first, gone: true };
    if (st.state === "changed") return { chip: "교재가 바뀌었어요 — 인용 당시 글", cls: "v-stale", openOk: true, anchor, gone: false };
    return { chip: "", cls: "", openOk: true, anchor, gone: false };
  }

  function paintHead(row, s) {
    const doc = s.doc;
    const spec = row.view.spec || {};
    const head = el(doc, "div", "cite-chips");
    for (const t of chipTexts(spec)) head.append(el(doc, "span", "chip cite-ctx", t));
    if (s.verdict && s.verdict.chip) { const c = el(doc, "span", `chip ${s.verdict.cls} cite-state`, s.verdict.chip); c.setAttribute("role", "status"); head.append(c); }
    const open = el(doc, "button", "cite-open", "교재에서 열기");
    open.type = "button";
    open.disabled = !(s.verdict && s.verdict.openOk) || !host;
    if (s.verdict && s.verdict.hint) open.title = s.verdict.hint;
    open.addEventListener("click", () => openBook(row, s, open));
    head.append(open);
    s.head.replaceChildren(head);
  }

  async function openBook(row, s, from) {
    if (!host) return;
    const spec = row.view.spec || {};
    const b = BK(spec);
    let anchor = s.verdict && s.verdict.anchor;
    if (anchor) {
      // 식·그림 앵커는 그것이 든 단계로 연다(하네스는 step 앵커만 따른다) — 지금 판 cite.json 에서 찾는다.
      try {
        const st = await host.status({ pack: str(b.pack), book: str(b.book), chapter: str(b.chapter), withCite: true, with_cite: true });
        const def = st && st.cite && objs(st.cite.anchors).find((a) => a.id === anchor);
        if (def && def.kind !== "step" && typeof def.step === "string") anchor = def.step;
      } catch { /* 앵커 그대로 */ }
    }
    host.open({ start: key(spec), anchor }, from);
  }

  // 상태 묶음(F9): 문서를 열면 인용 영역마다 상태를 묻는다 — 영역 N 개가 같은 장이면 한 번만 묻고(앵커는 합집합, sha256 은 안 보내고 답의 sha256 으로 영역마다 같음/바뀜을 가른다),
  // 받아 둔 답은 쓰지 않는다 — 팩을 넣거나 뺀 직후에 낡은 '같음'을 보이지 않으려는 것이다(Rust 쪽 판정은 색인을 캐시해 싸다). 앵커 합집합이 64개(Rust 한도)를 넘으면 묶지 않고 영역마다 묻는다.
  const MAX_ANCHORS = 64;
  let batches = new Map(); // 장 키 → {args, anchors:Set, waiters:[{sha, anchors, ok, fail}]}
  const derive = (st, sha) => (st && st.state !== "missing" && typeof st.sha256 === "string" ? { ...st, state: !sha || sha === st.sha256 ? "same" : "changed" } : st);
  function flush(k) {
    const g = batches.get(k);
    batches.delete(k);
    if (!g) return;
    const anchors = [...g.anchors];
    if (anchors.length > MAX_ANCHORS) { // 묶을 수 없다 — 영역마다 따로
      for (const w of g.waiters) Promise.resolve().then(() => host.status({ ...g.args, sha256: w.sha || null, anchors: w.anchors })).then(w.ok, w.fail);
      return;
    }
    Promise.resolve().then(() => host.status({ ...g.args, sha256: null, anchors })).then((st) => {
      for (const w of g.waiters) w.ok(derive(st, w.sha));
    }, (e) => { for (const w of g.waiters) w.fail(e); });
  }
  function statusOf(b, sha, anchors) {
    const k = key({ book: b });
    let g = batches.get(k);
    if (!g) {
      g = { args: { pack: str(b.pack), book: str(b.book), chapter: str(b.chapter) }, anchors: new Set(), waiters: [] };
      batches.set(k, g);
      Promise.resolve().then(() => flush(k)); // 같은 차례에 그려지는 영역들을 모은 뒤
    }
    for (const a of anchors) g.anchors.add(a);
    return new Promise((ok, fail) => g.waiters.push({ sha, anchors, ok, fail }));
  }

  async function refreshStatus(row, s) {
    const mine = ++s.gen;
    const spec = row.view.spec || {};
    const b = BK(spec);
    let st = null;
    if (host) {
      try { st = await statusOf(b, str(b.chapter_sha256) || null, objs(spec.items).map((i) => str(i.anchor)).slice(0, MAX_ANCHORS)); } catch { st = null; }
    }
    if (mine !== s.gen || s.dropped) return;
    s.verdict = judge(spec, st, !!host && !(st && typeof st.state === "string"));
    paintHead(row, s);
  }

  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep";
    row.out.hidden = true;
    const s = { doc, gen: 0, verdict: null, sig: "", dropped: false, head: el(doc, "div", "cite-head"), main: el(doc, "div", "cite-main"), details: null };
    states.set(row, s);
    const box = el(doc, "div", "cite");
    box.append(s.head, s.main);
    row.body.append(box);
    paintMain(row, s);
    paintHead(row, s);
    void refreshStatus(row, s);
  }

  /** 활용 한 줄(고칠 수 있는 유일한 칸) · 값 칩 · 접힘 */
  function paintMain(row, s) {
    const doc = s.doc;
    const spec = row.view.spec || {};
    s.sig = JSON.stringify(spec);
    const useRow = el(doc, "label", "cite-use");
    useRow.append(el(doc, "span", "cite-use-l", "활용"));
    const input = doc.createElement("input");
    input.type = "text"; input.maxLength = 200; input.value = str(spec.use);
    input.placeholder = "이 설계에 어떻게 썼나";
    input.setAttribute("aria-label", "이 설계에 어떻게 썼나");
    s.input = input;
    let saved = input.value;
    let sending = null; // 보내는 중인 글 — Enter 로 보낸 뒤 응답으로 다시 그리면 떼어지는 칸이 blur 를 내 commit 이 또 불린다(op 두 개)
    const commit = async () => {
      if (input.value === saved || input.value === sending) return;
      const text = input.value;
      sending = text;
      const next = { ...(row.view.spec || {}), use: text };
      let ok = false;
      try { ok = await row.edit({ op: "kind", kind: "cite", region: row.view.id, spec: next }); } finally { sending = null; }
      if (ok) saved = text;
    };
    input.addEventListener("blur", commit);
    input.addEventListener("keydown", (e) => {
      if (typeof isImeKeyEvent === "function" && isImeKeyEvent(e)) return; // 한글 조합 중 Enter 는 조합 확정 몫
      if (e.key === "Enter") { e.preventDefault(); commit(); }
    });
    useRow.append(input);
    const parts = [useRow];
    const chips = valueChips(doc, spec);
    if (chips) parts.push(chips);
    const det = doc.createElement("details");
    det.className = "cite-fold";
    if (s.details) det.open = s.details.open;
    det.append(el(doc, "summary", "", "인용한 글·식·그림·출처 보기"));
    const fill = () => det.append(...bodyParts(doc, spec, root.padMath && root.padMath.markup));
    if (det.open) fill();
    det.addEventListener("toggle", () => { if (det.open && det.children.length === 1) fill(); });
    s.details = det;
    parts.push(det);
    if (str(spec.cited_at)) parts.push(el(doc, "div", "cite-note cite-when", `인용 ${str(spec.cited_at)} · 값은 그때 교재 화면 값이에요`));
    s.main.replaceChildren(...parts);
  }

  /** 응답·되돌리기 뒤: 저장 값이 바뀌었을 때만 다시 그린다(입력 중인 글은 건드리지 않는다) */
  function update(row) {
    const s = states.get(row);
    if (!s) return;
    const sig = JSON.stringify(row.view.spec || {});
    if (sig === s.sig) return;
    paintMain(row, s);
    paintHead(row, s);
    void refreshStatus(row, s);
  }

  function drop(row) { const s = states.get(row); if (s) { s.dropped = true; s.gen += 1; } }

  /** 인쇄 조각: 머리·활용·값 표·글·식·그림·출처(+원문 미확인)·판·인용 시각 전부 */
  function print(doc, region, ctx) {
    const spec = region.spec || {};
    const box = el(doc, "div", "pregion cite");
    const b = BK(spec);
    box.append(el(doc, "h3", "cite-print-t", `교재 인용 — ${chipTexts({ ...spec, items: [] }).slice(0, 2).join(" · ")}`));
    const meta = [str(b.pack_version) ? `판 ${str(b.pack_version)}` : "", str(b.chapter_sha256) ? `장 sha256 ${str(b.chapter_sha256).slice(0, 12)}` : "", str(spec.cited_at) ? `인용 ${str(spec.cited_at)}` : ""].filter(Boolean).join(" · ");
    if (meta) box.append(el(doc, "p", "cite-note", meta));
    if (str(spec.use)) { const u = el(doc, "p", "cite-use-print"); u.append(el(doc, "strong", "", "활용: "), el(doc, "span", "", str(spec.use))); box.append(u); }
    const vals = objs(spec.values);
    if (vals.length) {
      const t = el(doc, "table", "cite-vtable");
      const head = el(doc, "tr");
      for (const h of ["값", "구분", "그때 값"]) head.append(el(doc, "th", "", h));
      t.append(head);
      for (const v of vals) {
        const tr = el(doc, "tr");
        tr.append(el(doc, "td", "", str(v.label) || str(v.id)), el(doc, "td", "", v.role === "in" ? "입력" : "결과"), el(doc, "td", "", `${str(v.shown)}`));
        t.append(tr);
      }
      box.append(t, el(doc, "p", "cite-note", "값은 인용 당시 교재 화면 값이에요."));
    }
    box.append(...bodyParts(doc, spec, ctx && ctx.markup));
    return box;
  }

  const def = { order: 90, label: "교재 인용", draw, update, drop, print };
  if (root.padKinds) root.padKinds.register("cite", def);
  const api = { def, MAX_EQ_TOTAL, tooManyEqs, chipTexts, valueText, judge, bodyParts, valueChips, print, connect(h) { host = h || null; batches = new Map(); } };
  root.padCite = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
