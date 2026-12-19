// 설계북 책 창(R0716 ②-C, 설계안 4.2·4.3): 같은 겹침 판에 왼쪽 목차 아홉 부 / 위 찾기(부를 넘나듦) / 가운데 카드(제목 → 도식 → 값 칸 → 결과 → 출처) / 오른쪽 '문서에 넣기'.
// 카드 내용은 엔진 응답(selector_preview)을 그대로 그린다 — 화면은 계산하지 않는다. 물리역학 장은 값 칸을 바꾸면 응답을 다시 받아 도식이 움직인다(늦은 응답은 버린다).
// 넣으면 셀렉터 영역(도구 id + 입력 핀)이 고른 영역 아래에 생긴다. 고전 스크립트: window.padWbBook.
// 카드 도구 부(key=card)는 카드 펼침 보기(R0742, card_gallery.js)로도 본다: 구매품 부는 목차에서 열면 펼침으로 열리고 카드를 누르면 지금 카드 화면(상세)으로 들어가며 뒤로(단추·Esc·브라우저 뒤로)가 같은 자리로 돌려놓는다. 다른 카드 부는 지금 보기를 지키고 '펼침' 단추로 건너간다.
// 이미 넣은 영역의 '책에서 열기'(R0716 ③-6): start.region 이 있으면 그 영역의 부·항목·핀 값으로 열고, '이 영역에 적용'이 그 영역의 입력 핀만 갱신한다(set_selector 하나, 되돌리기 한 번). 닫으면(취소·Esc) 영역은 그대로.
(function (root) {
  const S = root.padWbState;
  const P = root.padPanel;
  const G = root.padCardGallery;
  const GALLERY_OPEN = new Set(["buy"]); // 목차에서 부를 열면 펼침 보기로 시작하는 부(R0742) — 그 밖의 카드 부는 단추로만
  // 목차 아홉 부(설계안 4.2 표). 순서·이름은 이 표가 정한다 — 선정기 packs.json 에 설계북 순서 항목이 생기면 거기서 읽도록 바꾼다. key = 그 도구에서 항목을 고르는 입력.
  const PARTS = [
    { id: "mat", title: "재료", tool: "matbook", key: "card" },
    { id: "proc", title: "가공", tool: "procbook", key: "card" },
    { id: "buy", title: "구매품", tool: "partbook", key: "card" },
    { id: "mech", title: "메커니즘", tool: "mechbook", key: "mech" },
    { id: "math", title: "공업수학", tool: "mathbook", key: "topic" },
    { id: "kin", title: "기구 계산", tool: "mechanism_calc", key: "mechanism" },
    { id: "hand", title: "편람 · 설계", tool: "designbook", key: "card" },
    { id: "mfg", title: "편람 · 제조", tool: "mfgbook", key: "card" },
    { id: "phys", title: "물리역학", tool: "physbook", key: "chapter" },
  ];
  const CARD_KEY = /^match_(.+)$/;
  /** 이 도구가 책 창이 넣는 도구(부)인가 — 영역 머리의 '책에서 열기' 단추·Enter 가 이것으로 판단한다. */
  const partOfTool = (toolId) => PARTS.find((p) => p.tool === toolId) || null;
  /** 영역에 적힌 핀 글 → 책 창 값 칸의 값. 고르는 칸은 선택지 글과 같은 것만, 수 칸은 '수 + 단위' 글만 읽고 식·변수 글은 건드리지 않는다(null = 읽지 않음). */
  function valueOfPin(input, text, choiceText) {
    const t = String(text ?? "").trim();
    if (!t) return null;
    if (Array.isArray(input.options) && input.options.length) {
      const o = input.options.find((x) => choiceText(x.value, input.unit) === t || choiceText(x.value, "") === t);
      return o ? o.value : null;
    }
    if (input.kind === "number") {
      const m = /^([+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)(?:\s*[^\d\s+\-*/^()=].*)?$/.exec(t);
      return m && Number.isFinite(Number(m[1])) ? Number(m[1]) : null;
    }
    return t;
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
  const isObj = (x) => !!x && typeof x === "object" && !Array.isArray(x);
  const arr = (x) => (Array.isArray(x) ? x : []);

  /** 부마다 항목 목록 [{value, title, summary, group}]: 도구 입력 선택지가 원본, 카드 도구는 빈 조건 응답의 match_* 항목이 요약·묶음을 더한다. */
  function entriesOf(part, tool, listing) {
    const input = arr(tool && tool.inputs).find((i) => i.key === part.key);
    const base = arr(input && input.options).map((o) => ({ value: o.value, title: String(o.label ?? o.value), summary: "", group: "" }));
    const byValue = new Map(base.map((e) => [String(e.value), e]));
    for (const i of arr(listing)) {
      const m = isObj(i) && typeof i.key === "string" && CARD_KEY.exec(i.key);
      if (!m) continue;
      const e = byValue.get(m[1]);
      if (e) Object.assign(e, { title: String(i.name || e.title), summary: String(i.value_text || ""), group: String(i.note || "") });
    }
    return base.filter((e) => e.value !== "any" && e.value !== "" && e.value !== null);
  }

  function open(ctx, { returnFocus = null, start = null } = {}) {
    const document = ctx.document;
    const selView = ctx.selView;
    const tools = ctx.tools();
    const have = PARTS.filter((p) => tools.some((t) => t.id === p.tool));
    const panel = P.open({ document, title: "설계북", label: "설계북 — 목차·찾기·카드", className: "wb-book", returnFocus });
    const run = { part: null, value: null, query: "", values: {}, cleared: new Set(), region: null, ticket: 0, report: null, error: "", loading: false, listing: new Map(), added: "", tocOpen: false, gal: false, seen: new Set(), pushed: false };
    const parts = have.map((p) => ({ ...p, tool_: tools.find((t) => t.id === p.tool), entries: [], figs: new Map(), gs: { query: "", group: "" }, scroll: 0 }));
    const refresh = (p) => { p.entries = entriesOf(p, p.tool_, run.listing.get(p.tool)); };
    parts.forEach(refresh);

    // ---- 머리: 찾기 · 목차 단추(좁은 폭) · 문서에 넣기 · 닫기 ----
    const search = ce(document, "input", "wb-search");
    search.type = "search";
    search.placeholder = "설계북 전체에서 찾기";
    search.spellcheck = false;
    search.setAttribute("aria-label", "설계북 전체에서 찾기");
    search.dataset.dirty = "";
    search.addEventListener("input", () => { run.query = search.value; search.dataset.dirty = search.value ? "1" : ""; paintToc(); });
    const tocBtn = button(document, "wb-btn wb-toc-btn", "목차", () => { work.classList.toggle("toc-open"); tocBtn.setAttribute("aria-expanded", String(work.classList.contains("toc-open"))); });
    tocBtn.setAttribute("aria-expanded", "false");
    // 문서 없이 열어 둘러볼 수 있다(R0746 가6) — 그때는 넣기·적용 단추가 꺼지고 까닭을 title 로 말한다. ctx.hasDoc 이 없는 옛 호출(시험)은 문서가 있는 것으로 본다
    const noDoc = () => typeof ctx.hasDoc === "function" && !ctx.hasDoc();
    const NO_DOC_WHY = "열린 계산서가 없어 둘러보기만 돼요 — 계산서를 연 뒤에 넣을 수 있어요";
    const insertBtn = button(document, "wb-btn primary wb-insert", "문서에 넣기", () => insertDoc());
    if (noDoc()) { insertBtn.disabled = true; insertBtn.title = NO_DOC_WHY; }
    insertBtn.setAttribute("aria-keyshortcuts", "Control+Alt+B");
    const applyBtn = button(document, "wb-btn primary wb-apply", "이 영역에 적용", () => applyRegion());
    applyBtn.dataset.fk = "apply-head";
    applyBtn.hidden = true;
    const closeBtn = button(document, "wb-btn", "닫기", () => panel.close("close"));
    panel.head.append(search, ce(document, "span", "wb-grow"), tocBtn, applyBtn, insertBtn, closeBtn);

    const work = ce(document, "div", "wb-work wb-bookwork");
    const toc = ce(document, "nav", "wb-toc");
    toc.setAttribute("aria-label", "설계북 목차");
    const card = ce(document, "article", "wb-card");
    card.setAttribute("aria-label", "카드");
    const side = ce(document, "aside", "wb-side");
    side.setAttribute("aria-label", "문서에 넣기");
    work.append(toc, card, side);
    panel.body.append(work);

    // ---- 목차·찾기 결과 ----
    const index = () => S.bookIndex(parts.map((p) => ({ id: p.id, title: p.title, entries: p.entries })));
    const pick = (part, value, values = {}) => { part.last = value; run.gal = false; run.part = part.id; run.value = value; run.values = values; run.cleared = new Set(); run.added = ""; work.classList.remove("toc-open"); tocBtn.setAttribute("aria-expanded", "false"); load(); paintToc(); };
    function entryButton(part, e) {
      const here = !run.gal && run.part === part.id && String(run.value) === String(e.value);
      const b = button(document, `wb-entry${here ? " on" : ""}`, "", () => pick(part, e.value));
      b.dataset.fk = `entry:${part.id}:${e.value}`;
      if (here) b.setAttribute("aria-current", "true");
      b.append(ce(document, "span", "wb-entry-t", e.title));
      if (e.summary) b.append(ce(document, "span", "wb-entry-s", e.summary));
      return b;
    }
    const open_ = new Set();
    function paintToc() {
      const q = run.query.trim();
      if (q) {
        const rows = S.bookSearch(index(), q);
        const groups = S.groupByPart(rows);
        const out = [ce(document, "p", "wb-found", rows.length ? `${rows.length}개 찾음` : "찾는 글에 맞는 항목이 없습니다")];
        out[0].setAttribute("role", "status");
        for (const g of groups) {
          const part = parts.find((p) => p.id === g.part);
          const sec = ce(document, "section", "wb-toc-part");
          sec.append(ce(document, "h3", "wb-toc-h", `${g.partTitle} ${g.items.length}`));
          const ul = ce(document, "ul", "wb-toc-list");
          for (const r of g.items.slice(0, 60)) {
            const li = ce(document, "li");
            li.append(entryButton(part, part.entries.find((e) => String(e.value) === String(r.value))));
            ul.append(li);
          }
          if (g.items.length > 60) ul.append(ce(document, "li", "wb-dim", `… ${g.items.length - 60}개 더 — 찾는 글을 좁혀 보세요`));
          sec.append(ul);
          out.push(sec);
        }
        toc.replaceChildren(...out);
        return;
      }
      const secs = PARTS.map((def) => {
        const part = parts.find((p) => p.id === def.id);
        const det = ce(document, "details", "wb-toc-part");
        det.open = open_.has(def.id) || run.part === def.id;
        const sum = ce(document, "summary", "wb-toc-h", part ? `${def.title} ${part.entries.length || ""}`.trim() : def.title);
        det.append(sum);
        if (!part) { det.append(ce(document, "p", "wb-dim", "이 부의 팩이 없습니다")); det.open = false; sum.classList.add("off"); return det; }
        const ul = ce(document, "ul", "wb-toc-list");
        const fill = () => { if (ul.dataset.filled) return; ul.dataset.filled = "1"; for (const e of part.entries) { const li = ce(document, "li"); li.append(entryButton(part, e)); ul.append(li); } };
        if (det.open) fill();
        det.addEventListener("toggle", () => { if (det.open) { open_.add(def.id); fill(); loadListing(part); } else open_.delete(def.id); });
        if (GALLERY_OPEN.has(def.id) && G) sum.addEventListener("click", () => { if (!det.open) showGallery(part); }); // 누르기 직전이 닫힘 = 여는 누름 — 사용자 누름만 본다(다시 그리며 여는 것은 아님)
        det.append(ul);
        return det;
      });
      toc.replaceChildren(...secs);
    }
    // 카드 도구의 목록 요약(match_*)은 부를 펼칠 때 한 번 받는다. 못 받으면 선택지 이름만으로 둔다.
    async function loadListing(part) {
      if (run.listing.has(part.tool) || part.key !== "card") return;
      run.listing.set(part.tool, []);
      try {
        const res = await ctx.invoke("selector_preview", { tool: part.tool, input: {} });
        run.listing.set(part.tool, arr(res && res.result && res.result.items));
        refresh(part);
        if (!panel.el.isConnected) return;
        if (!run.query.trim()) { const keep = toc.scrollTop; paintToc(); toc.scrollTop = keep; } else paintToc();
        if (run.gal && run.part === part.id) paintCard(); // 펼침 보기는 요약·분류가 도착하면 다시 그린다
      } catch { /* 요약만 빠진다 */ }
    }

    // ---- 카드 ----
    const cur = () => parts.find((p) => p.id === run.part) || null;
    const entry = () => { const p = cur(); return p && !run.gal ? p.entries.find((e) => String(e.value) === String(run.value)) || null : null; };
    const inputFor = () => {
      const p = cur();
      return { [p.key]: run.value, ...run.values };
    };
    async function load() {
      const p = cur();
      if (!p || run.gal) return;
      const mine = ++run.ticket;
      run.loading = true;
      paintCard();
      try {
        const res = await ctx.invoke("selector_preview", { tool: p.tool, input: inputFor() });
        if (mine !== run.ticket || run.part !== p.id) return; // 늦게 온 응답
        run.report = res && res.result;
        run.error = run.report && run.report.ok === false ? String((run.report.error && run.report.error.message) || "계산하지 못했습니다") : "";
      } catch (e) {
        if (mine !== run.ticket) return;
        run.report = null;
        run.error = String(e);
      }
      run.loading = false;
      paintCard();
      paintSide();
    }
    let timer = null;
    const later = () => { clearTimeout(timer); timer = setTimeout(load, 80); };

    const valueFields = (p, report) => {
      const keys = new Set([p.key, "view"]);
      const inputs = S.chapterInputs(p.tool_.inputs, run.value).filter((i) => !keys.has(i.key)); // 장이 나뉜 도구는 그 장의 칸만
      if (!inputs.length) return null;
      const box = ce(document, "div", "wb-values");
      box.append(ce(document, "h4", "wb-sub2", "값 칸"));
      const grid = ce(document, "div", "wb-fields");
      const more = ce(document, "details", "wb-more");
      more.append(ce(document, "summary", "wb-more-s", "재료·형상 더 보기"));
      const moreGrid = ce(document, "div", "wb-fields");
      more.append(moreGrid);
      inputs.forEach((i, n) => {
        const label = ce(document, "label", "wb-field");
        label.append(ce(document, "span", "wb-field-l", i.label || i.key));
        let el;
        const set = (v) => { if (v === "" || v === null) { delete run.values[i.key]; run.cleared.add(i.key); } else { run.values[i.key] = v; run.cleared.delete(i.key); } };
        if (Array.isArray(i.options) && i.options.length) {
          el = ce(document, "select", "wb-in");
          for (const o of i.options) el.append(Object.assign(ce(document, "option", "", String(o.label ?? o.value)), { value: JSON.stringify(o.value) }));
          const curv = i.key in run.values ? run.values[i.key] : i.value;
          el.value = JSON.stringify(curv);
          el.addEventListener("change", () => { set(JSON.parse(el.value)); load(); });
        } else {
          el = ce(document, "input", "wb-in");
          el.type = "text";
          el.inputMode = "decimal";
          el.spellcheck = false;
          el.autocomplete = "off";
          el.placeholder = i.value === null || i.value === undefined ? "비움" : String(i.value);
          if (i.key in run.values) el.value = String(run.values[i.key]);
          el.addEventListener("input", () => {
            el.dataset.dirty = "1";
            const t = el.value.trim();
            if (t === "") set(null);
            else if (Number.isFinite(Number(t))) set(Number(t));
            else return;
            later(); // 값을 치는 동안 도식이 따라 움직인다 — 80 ms 쉼, 늦은 응답은 버린다
          });
          el.addEventListener("blur", () => { el.dataset.dirty = ""; });
        }
        el.dataset.fk = `val:${i.key}`;
        el.setAttribute("aria-label", `${i.label || i.key}${i.unit ? ` (${i.unit})` : ""}`);
        label.append(el);
        if (i.unit) label.append(ce(document, "span", "wb-field-u", i.unit));
        (n < 4 ? grid : moreGrid).append(label);
      });
      box.append(grid);
      if (moreGrid.children.length) box.append(more);
      return box;
    };

    // 물리역학 장: 단계 쪽지(①~⑧) → 제목·한 줄 → 도식 → 식 줄 → 값 칸 → 결과 → 출처.
    function drawChapter(report, p) {
      const c = report.card;
      const box = ce(document, "div", "wb-chapter");
      box.append(ce(document, "h3", "wb-card-t", c.title || p.title), ce(document, "p", "wb-card-s", c.summary || ""));
      const views = arr(c.views);
      if (views.length) {
        const tabs = ce(document, "div", "wb-steps");
        tabs.setAttribute("role", "tablist");
        tabs.setAttribute("aria-label", "단계");
        for (const v of views) {
          const on = v.view === c.view;
          const b = button(document, `wb-step${on ? " on" : ""}`, String(v.title || v.view).slice(0, 1), () => { run.values.view = v.view; load(); });
          b.setAttribute("role", "tab");
          b.setAttribute("aria-selected", String(on));
          b.title = String(v.title || "");
          b.setAttribute("aria-label", String(v.title || v.view));
          b.dataset.fk = `step:${v.view}`;
          tabs.append(b);
        }
        box.append(tabs);
      }
      const step = isObj(c.step) ? c.step : null;
      if (step) {
        box.append(ce(document, "h4", "wb-step-t", step.title || ""), ce(document, "p", "wb-card-s", step.lead || ""));
      }
      if (c.figure_svg && selView) {
        let svg = null;
        try { svg = selView.sanitizeSvg(document, c.figure_svg, step ? step.title : c.title); } catch { svg = null; }
        if (svg) { const fig = ce(document, "div", "wb-figure hb-fig mf"); fig.append(svg); box.append(fig); }
      }
      if (step) {
        for (const para of arr(step.body)) box.append(ce(document, "p", "wb-card-s", String(para)));
        const eq = arr(step.equations).filter(isObj);
        if (eq.length) {
          const ol = ce(document, "ol", "wb-eqs");
          for (const e of eq) { const li = ce(document, "li"); li.append(ce(document, "code", "wb-eq", String(e.text || "")), ce(document, "span", "wb-dim", String(e.note || ""))); ol.append(li); }
          box.append(ol);
        }
      }
      const fields = valueFields(p, report);
      if (fields) box.append(fields);
      const items = arr(report.items).filter(isObj).filter((i) => i.status !== undefined);
      if (items.length) {
        const t = ce(document, "table", "wb-table wb-results");
        t.setAttribute("aria-label", "결과");
        const tb = ce(document, "tbody");
        for (const i of items) {
          const tr = ce(document, "tr");
          const unit = i.unit ? ` ${i.unit}` : "";
          const st = i.status === "skipped" ? ce(document, "span", "chip wb-skip", "안 봄") : i.status === "pass" ? ce(document, "span", "chip c-ok", "충족") : i.status === "fail" ? ce(document, "span", "chip c-error", "미달") : null;
          tr.append(ce(document, "th", "", String(i.name || i.key)), ce(document, "td", "wb-num", `${i.value_text ?? ""}${i.value_text ? unit : ""}`), ce(document, "td", "", ""));
          if (st) tr.lastChild.append(st);
          // 팩 결과 설명 숨김(R0749)이면 출처 칸을 비운다
          const refs = (selView && selView.explainOn && !selView.explainOn() ? [] : arr(i.source_refs)).map((r) => (selView ? selView.chipText(r) : null) || (isObj(r) ? r.formula_id : null)).filter(Boolean);
          tr.append(ce(document, "td", "wb-dim", refs.join(" · ")));
          tb.append(tr);
        }
        t.append(tb);
        const wrap = ce(document, "div", "wb-scroll");
        wrap.append(t);
        box.append(wrap);
      }
      const hideRefs = !!(selView && selView.explainOn && !selView.explainOn());
      const refs = hideRefs ? [] : arr(c.refs).filter(isObj);
      const bad = hideRefs ? arr(c.refs).filter((r) => isObj(r) && r.checked === false).length : 0;
      if (bad) box.append(ce(document, "p", "wb-dim", `[확인 전] 근거 ${bad}건`)); // 근거 목록을 숨겨도 '확인 전'은 주의라 남긴다(결함 찾기 1회차 6)
      if (refs.length) {
        const det = ce(document, "details", "wb-refs");
        det.append(ce(document, "summary", "wb-more-s", `출처 ${refs.length}건`));
        for (const r of refs) det.append(ce(document, "p", "wb-dim", [r.book, r.where].filter(Boolean).join(" — ") + (r.checked === false ? " [확인 전]" : "")));
        box.append(det);
      }
      return box;
    }
    // ---- 3D 도식(사용자 2026-12-19): 장면이 있는 도구(메커니즘북 등)의 카드 맨 위에 선정기 카드와 같은 도식 모듈을 쓴다. 값 칸을 바꾸면 그 입력으로 움직이고 도구가 바뀌면 새로 만든다.
    const S3 = root.padSelector3d;
    const fig3 = { tool: null, host: null, handle: null };
    const dropFig3 = () => { if (fig3.handle) fig3.handle.destroy(); fig3.tool = fig3.host = fig3.handle = null; };
    function figFor(p, report) {
      const t = p.tool_;
      if (!S3 || !t || !t.scene) { dropFig3(); return null; }
      const inputs = { [p.key]: run.value, ...run.values };
      const matches = arr(report.items).map((i) => /^match_([a-z_]+)$/.exec(i && i.key)?.[1]).filter(Boolean); // 찾기 결과가 맞는 기구 목록(카드와 같은 계약)
      if (fig3.tool !== t.id) {
        dropFig3();
        fig3.host = ce(document, "div", "sel-3d wb-fig3d");
        fig3.tool = t.id;
        fig3.handle = S3.create({
          document, host: fig3.host, tool: { id: t.id, scene: t.scene, inputs: t.scene_inputs || [], defaults: Object.fromEntries(arr(t.inputs).filter((i) => typeof i.value === "number").map((i) => [i.key, i.value])) },
          inputs, matches, open: true, readScene: (tid, path) => ctx.invoke("selector_scene", { tool: tid, path }),
        });
      } else fig3.handle.update(inputs, { matches });
      return fig3.host;
    }
    // ---- 카드 펼침 보기(R0742) ----
    let gallery = null;
    const scroller = () => (root.getComputedStyle && root.getComputedStyle(card).overflowY === "visible" ? work : card); // 좁은 폭은 카드 칸이 아니라 바깥 .wb-work 가 스크롤한다
    const stopGallery = () => { if (gallery) { gallery.destroy(); gallery = null; } };
    const galleryPart = (id) => (G ? parts.find((x) => x.id === id && x.key === "card") || null : null);
    const hist = root.history && typeof root.history.pushState === "function" ? root.history : null;
    function showGallery(part, { focus = false } = {}) {
      run.ticket += 1; // 오던 상세 응답은 버린다
      run.loading = false;
      run.gal = true;
      run.part = part.id;
      run.seen.add(part.id);
      work.classList.remove("toc-open");
      tocBtn.setAttribute("aria-expanded", "false");
      loadListing(part);
      paintToc();
      paintCard();
      paintSide();
      if (focus && part.last !== undefined && gallery) gallery.focusCard(part.last);
    }
    // 카드를 누르면 상세로 — 브라우저 기록 한 칸을 더해 뒤로가 펼침으로 돌아오게 한다.
    function openFromGallery(part, id) {
      part.scroll = scroller().scrollTop;
      if (hist && !run.pushed) { try { hist.pushState({ padWbBook: 1 }, ""); run.pushed = true; } catch { /* 기록을 못 더하면 단추·Esc 만 */ } }
      pick(part, id);
    }
    function toGallery(part) {
      if (run.pushed && hist) hist.back(); // popstate 가 showGallery 를 부른다
      else showGallery(part, { focus: true });
    }
    function toDetail(part) {
      const e = part.entries.find((x) => String(x.value) === String(part.last)) || part.entries[0];
      if (e) pick(part, e.value);
    }
    const onPop = () => {
      if (!run.pushed) return;
      run.pushed = false;
      const part = galleryPart(run.part);
      if (part && !run.gal) showGallery(part, { focus: true });
    };
    const onEsc = (e) => {
      if (e.key !== "Escape" || e.defaultPrevented || run.gal || !panel.el.isConnected || !galleryPart(run.part) || !run.seen.has(run.part) || root.isImeKeyEvent?.(e)) return;
      const ask = document.getElementById("ask");
      if (ask && !ask.hidden) return;
      e.preventDefault();
      e.stopPropagation(); // 판의 Esc(닫기)보다 먼저 — 상세의 Esc 는 펼침으로
      toGallery(cur());
    };
    if (root.addEventListener) { root.addEventListener("popstate", onPop); root.addEventListener("keydown", onEsc, true); }
    // 팩 결과 설명 보이기·숨기기(R0749)를 바꾸면 열린 책 창도 바로 다시 그린다(결함 찾기 1회차 4).
    const offExplain = root.padExplain && root.padExplain.listen ? root.padExplain.listen(() => paintCard()) : () => {};
    panel.onClose(() => {
      offExplain();
      if (root.removeEventListener) { root.removeEventListener("popstate", onPop); root.removeEventListener("keydown", onEsc, true); }
      stopGallery();
      dropFig3();
      if (run.pushed && hist) { run.pushed = false; hist.back(); }
    });
    // 보기 전환 줄: [← 펼침으로] ····· [펼침|상세] — 카드 도구 부에만
    function switchBar(part) {
      const bar = ce(document, "div", "cg-switch");
      if (!run.gal && run.seen.has(part.id)) {
        const back = button(document, "wb-btn cg-back", "← 펼침으로", () => toGallery(part));
        back.title = "펼침 보기로 돌아가기 (Esc)";
        back.dataset.fk = "gallery-back";
        bar.append(back);
      } else bar.append(ce(document, "strong", "cg-switch-t", `${part.title} 카드 ${part.entries.length}장`));
      bar.append(ce(document, "span", "wb-grow"));
      const seg = ce(document, "div", "cg-seg");
      seg.setAttribute("role", "group");
      seg.setAttribute("aria-label", "보기");
      for (const [mode, label, fn] of [["gallery", "펼침", () => (run.gal ? null : toGallery(part))], ["detail", "상세", () => (run.gal ? toDetail(part) : null)]]) {
        const on = (mode === "gallery") === run.gal;
        const b = button(document, `cg-seg-b${on ? " on" : ""}`, label, fn);
        b.setAttribute("aria-pressed", String(on));
        b.dataset.fk = `view:${mode}`;
        seg.append(b);
      }
      bar.append(seg);
      return bar;
    }
    function paintGallery(part) {
      const cards = part.entries.map((e) => ({ id: e.value, title: e.title, summary: e.summary, group: e.group }));
      gallery = G.create(document, {
        cards, state: part.gs, figures: part.figs, label: `${part.title} 카드 펼침`, current: part.last,
        sanitize: (d, svg, title) => selView.sanitizeSvg(d, svg, title),
        loadFigure: async (id) => { const res = await ctx.invoke("selector_preview", { tool: part.tool, input: { [part.key]: id } }); const c = res && res.result && res.result.card; return isObj(c) ? String(c.figure_svg || "") : ""; },
        onPick: (id) => openFromGallery(part, id),
      });
      card.replaceChildren(switchBar(part), gallery.el);
      scroller().scrollTop = part.scroll || 0;
    }
    function paintCard() {
      const p = cur();
      stopGallery();
      if (!p) {
        const hello = ce(document, "div", "wb-card-empty");
        hello.append(ce(document, "h3", "wb-card-t", "설계북"), ce(document, "p", "wb-card-s", `${parts.length}개 부 · ${parts.reduce((n, x) => n + x.entries.length, 0)}개 항목 — 왼쪽 목차에서 고르거나 위 찾기에 글을 치세요.`));
        const buy = galleryPart("buy");
        if (buy && selView) { const b = button(document, "wb-btn primary cg-hello", `${buy.title} 펼침 보기`, () => showGallery(buy)); b.dataset.fk = "gallery:buy"; hello.append(b); }
        card.replaceChildren(hello);
        return;
      }
      if (run.gal && galleryPart(p.id) && selView) { paintGallery(p); return; }
      const parts_ = [];
      if (run.loading && !run.report) parts_.push(ce(document, "p", "wb-empty", "불러오는 중…"));
      if (run.error) { const e = ce(document, "p", "wb-note error", run.error); e.setAttribute("role", "alert"); parts_.push(e); }
      const report = run.report;
      if (report && report.ok !== false) {
        if (isObj(report.card) && arr(report.card.views).length) { dropFig3(); parts_.push(drawChapter(report, p)); }
        else if (selView) {
          const fig = figFor(p, report); // 도식 → 값 칸 → 결과 → 목록 차례(사용자 2026-12-19)
          const res = { text: report.headline || "", selector: { validity: "complete", verdict: report.verdict, complete: true, verdict_label: report.verdict_label, verdict_color: report.verdict_color, report } };
          const drawn = selView.drawResult(document, res, { math: root.padMath });
          const box = ce(document, "div", "wb-generic");
          const fields = valueFields(p, report);
          const body = (isObj(report.card) ? drawn : [selView.drawBand(document, p.tool_, p.tool, res), ...drawn]).filter(Boolean);
          if (fields && !isObj(report.card)) box.append(...body.slice(0, 1), ...(fig ? [fig] : []), fields, ...body.slice(1));
          else box.append(...(fig ? [fig] : []), ...body);
          parts_.push(box);
        }
      }
      if (G && galleryPart(p.id) && selView) parts_.unshift(switchBar(p));
      card.replaceChildren(...parts_);
      card.scrollTop = card.scrollTop; // 값을 바꿔도 읽던 자리에 둔다
    }

    // ---- 문서에 넣기 ----
    function paintSide() {
      const p = cur(), e = entry();
      const box = ce(document, "div", "wb-picked");
      const mine = run.region && ctx.region(run.region);
      box.append(ce(document, "h3", "wb-sub", mine ? "이 영역에 적용" : "문서에 넣기"));
      if (!p || !e) box.append(ce(document, "p", "wb-dim", "항목을 고르면 여기서 넣을 내용을 봅니다"));
      else {
        box.append(ce(document, "p", "wb-card-s", `${p.title} › ${e.title}`));
        if (mine) box.append(ce(document, "p", "wb-dim", "책에서 연 영역입니다. 적용하면 이 영역의 입력 핀만 바뀌고(되돌리기 한 번으로 원래대로), 닫으면 영역은 그대로입니다. 새로 넣기는 고른 영역 아래에 새 영역을 만듭니다."));
        else box.append(ce(document, "p", "wb-dim", `선정기 영역(${p.tool})으로 고른 영역 아래에 들어갑니다. 카드는 쓴 줄과 선정 이유를 더할 수 있고, 값 칸에 넣은 값은 입력 핀이 됩니다.`));
        const pins = pinsFor();
        if (pins.length > 1) {
          const ul = ce(document, "ul", "wb-pins");
          for (const x of pins) ul.append(ce(document, "li", "", `${x.pin} = ${x.text}`));
          box.append(ul);
        }
        if (mine) {
          const a = button(document, "wb-btn primary", "이 영역에 적용", () => applyRegion());
          a.dataset.fk = "apply";
          const b = button(document, "wb-btn", "새로 넣기", () => insertDoc());
          b.dataset.fk = "insert";
          box.append(a, b);
        } else {
          const b = button(document, "wb-btn primary", "문서에 넣기", () => insertDoc());
          b.dataset.fk = "insert";
          if (noDoc()) { b.disabled = true; b.title = NO_DOC_WHY; }
          box.append(b);
        }
      }
      if (run.added) { const n = ce(document, "p", "wb-note", run.added); n.setAttribute("role", "status"); box.append(n); }
      side.replaceChildren(box);
      insertBtn.disabled = !p || !e || noDoc(); // 문서가 없으면 항목을 골라도 꺼 둔다(R0746 결함 찾기 1회차 7번)
      insertBtn.title = noDoc() ? NO_DOC_WHY : "";
      applyBtn.hidden = !mine;
      applyBtn.disabled = !p || !e || noDoc();
      insertBtn.className = mine ? "wb-btn wb-insert" : "wb-btn primary wb-insert";
      insertBtn.textContent = mine ? "새로 넣기" : "문서에 넣기";
      closeBtn.textContent = mine ? "취소" : "닫기";
    }
    // 입력 핀: 항목 고르기(문서에 적히는 글 — 글 값은 따옴표) + 값 칸에서 바꾼 것(수는 도구 단위를 붙인다).
    function pinsFor() {
      const p = cur();
      if (!p) return [];
      const unitText = (v, unit) => `${v}${ctx.helpers.unitSuffix(unit)}`;
      const out = [{ pin: p.key, text: JSON.stringify(String(run.value)) }];
      const c = run.report && run.report.card;
      const view = isObj(c) && c.view ? c.view : null;
      if (view !== null && p.tool_.inputs.some((i) => i.key === "view")) out.push({ pin: "view", text: String(view) });
      for (const [key, v] of Object.entries(run.values)) {
        if (key === "view") continue;
        const input = S.chapterInputs(p.tool_.inputs, run.value).find((i) => i.key === key);
        if (!input) continue; // 다른 장의 값은 핀하지 않는다
        out.push({ pin: key, text: typeof v === "number" && input.kind === "number" ? unitText(v, input.unit) : ctx.helpers.choiceText(v, input.unit) });
      }
      return out;
    }
    // 열린 영역에 적용: 그 영역의 핀은 그대로 두고 책 창에서 고른 항목·바꾼 값만 덮어쓴다(다른 장의 핀은 뺀다, 비운 칸은 핀을 지운다). 되돌리기 한 번.
    async function applyRegion() {
      const p = cur(), e = entry(), reg = run.region && ctx.region(run.region);
      if (!p || !e) return;
      if (!reg || !reg.view.selector) { run.added = "그 영역이 문서에 없습니다 — 새로 넣기를 쓰세요."; paintSide(); return; }
      const sel = reg.view.selector;
      const mine = pinsFor();
      const names = new Set(mine.map((x) => x.pin));
      const specOf = (k) => arr(p.tool_.inputs).find((i) => i.key === k);
      const keep = arr(sel.inputs).filter((x) => !names.has(x.pin) && !run.cleared.has(x.pin) && !(specOf(x.pin) && !S.chapterInputs([specOf(x.pin)], run.value).length));
      const ok = await ctx.edit({ op: "set_selector", region: run.region, inputs: [...keep.map((x) => ({ pin: x.pin, text: x.text })), ...mine], selection: sel.selection ?? null });
      if (!ok) { run.added = "적용하지 못했습니다 — 화면 아래 알림을 확인하세요."; paintSide(); return; }
      panel.close("applied");
    }
    async function insertDoc() {
      const p = cur(), e = entry();
      if (!p || !e) return;
      if (noDoc()) { run.added = NO_DOC_WHY; paintSide(); return; }
      const before = new Set(ctx.order());
      const ok = await ctx.edit({ op: "insert_region", kind: "selector", tool_id: p.tool, ...ctx.insertAt() });
      const id = ctx.order().find((x) => !before.has(x));
      if (!ok || !id) { run.added = "넣지 못했습니다 — 화면 아래 알림을 확인하세요."; paintSide(); return; }
      const pins = pinsFor();
      const set = await ctx.edit({ op: "set_selector", region: id, inputs: pins, selection: null });
      ctx.setChosen(id); // 다음에 넣는 것은 이 영역 아래로
      run.added = set ? `문서에 넣었습니다 — ${e.title}` : `영역은 넣었지만 입력을 채우지 못했습니다 — ${e.title}`;
      paintSide();
    }

    // 시작 자리: {part, value} 이거나 {region} — 영역이면 그 도구의 부와 영역 핀 글에서 항목·값 칸 값을 읽는다.
    let from = start;
    if (start && start.region) {
      const sel = ctx.region(start.region)?.view.selector;
      const def = sel && partOfTool(sel.tool_id);
      const part = def && parts.find((x) => x.id === def.id);
      if (part) {
        run.region = start.region;
        const pins = new Map(arr(sel.inputs).map((x) => [x.pin, x.text]));
        const keyInput = arr(part.tool_.inputs).find((i) => i.key === part.key);
        const raw = pins.get(part.key);
        let value = null;
        if (raw !== undefined) { try { value = JSON.parse(raw); } catch { value = String(raw); } }
        if (value === null && keyInput) value = keyInput.value ?? null;
        const values = {};
        for (const i of S.chapterInputs(part.tool_.inputs, value)) {
          if (i.key === part.key || !pins.has(i.key)) continue;
          const v = valueOfPin(i, pins.get(i.key), ctx.helpers.choiceText);
          if (v !== null) values[i.key] = v;
        }
        from = { part: part.id, value, values };
      }
    }
    paintToc();
    paintCard();
    paintSide();
    const startPart = from && from.value !== null && from.value !== undefined && parts.find((x) => x.id === from.part);
    if (startPart) { pick(startPart, from.value, from.values || {}); paintSide(); } else search.focus();
    return panel;
  }

  const api = { open, PARTS, entriesOf, partOfTool, valueOfPin };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbBook = api;
})(typeof window !== "undefined" ? window : globalThis);
