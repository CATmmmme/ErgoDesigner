// 계산·조회 도구 작업대(R0716 ③-1, 설계안 3.4 '고르지 않는 도구'): 도구 명세의 `workbench` 절이 kind calc|lookup 인 셀렉터 영역을 넓은 판에서 고친다.
//  · 왼쪽 입력 묶음(level basic 은 펼침, more 는 '더 보기' 안) — 입력 칸은 부품 작업대의 검토 묶음과 같은 칸(fields.js)이고 show_when 으로 가려진 칸은 숨긴다.
//  · 왼쪽 위 구조 그림(`selector_figure` — 넓은 폭은 그 옆에 입력칸·결과가 붙고(감사 지적 8, 사용자 2026-12-20 '옆에 붙임'), 좁은 폭은 맨 위), 가운데 결과(calc: 결론·항목 표·주의 / lookup: 결과 표와 줄마다 '쓴 줄' 체크), 오른쪽 lookup 의 쓴 줄 목록.
//    차례는 도식 → 입력칸 → 결과 요약 → 긴 목록 [사용자 2026-12-18] — 그림이 입력칸 옆·뒤에 오던 것을 위로 올렸다(감사 지적 12).
// 계산은 하지 않는다 — 입력 변경은 150 ms 쉼 뒤 set_selector(입력 핀)로 바로 문서에 넣고, 문서가 돌려준 영역 결과를 그대로 그린다(엔진 변경 없음, 작업대 상태 `workbench` 는 쓰지 않는다 — 엔진에 가지 않는다).
// lookup 의 쓴 줄은 set_selector_evidence 의 `used` 로 바로 넣는다(영역은 쓴 줄만 보인다). 닫기 = 그대로, 취소 = 연 때의 입력·쓴 줄로 되돌린다. 짝: state.js(논리)·fields.js·panel.js·workbench.css.
// 고전 스크립트: window.padWbTool.
(function (root) {
  const S = root.padWbState;
  const P = root.padPanel;
  const waitMark = (onChange) => (root.padMotion ? root.padMotion.slow(onChange) : { sync: (busy) => busy }); // motion.js 가 없는 곳(시험)은 바로 표시
  const F = root.padWbFields;
  const PAGE = 300; // 조회 표에 먼저 그리는 줄 수(체크한 줄은 늘 보인다)

  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const button = (document, cls, text, onclick, label) => {
    const b = ce(document, "button", cls, text);
    b.type = "button";
    if (label) b.setAttribute("aria-label", label);
    if (onclick) b.addEventListener("click", onclick);
    return b;
  };
  const clone = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x));

  /** 영역 id 의 계산·조회 작업대를 연다. 영역이 셀렉터가 아니거나 작업대 절이 없거나 고르는 도구이면 null(부른 쪽이 부품 작업대로 간다). */
  function open(ctx, id, { returnFocus = null } = {}) {
    const document = ctx.document;
    const region = ctx.region(id);
    const tool = region && ctx.tools().find((t) => t.id === region.view.selector?.tool_id);
    const spec = S.specOf(tool);
    if (!region || !spec || S.isPick(spec)) return null;
    const lookup = spec.kind === "lookup";
    const doc0 = region.view.selector;
    const orig = { inputs: clone(doc0.inputs), used: clone(doc0.used ?? []) };
    const local = { inputs: clone(doc0.inputs), used: clone(doc0.used ?? []) };
    const run = { busy: false, error: "", closing: false, done: false, query: "", shown: PAGE, figure: undefined, figureTool: null };
    const wait = waitMark(() => { if (!run.done) paintStatus(); }); // 계산 표시는 1초 넘게 걸릴 때만(R0721)

    const panel = P.open({ document, title: tool.title, label: `${tool.title} 작업대`, className: "wb-work-panel wb-tool-panel", returnFocus, onClose });
    const kind = ce(document, "span", "wb-count", S.KIND_WORD[spec.kind] || "");
    const state = ce(document, "span", "wb-state");
    state.setAttribute("role", "status");
    state.setAttribute("aria-live", "polite");
    const condBtn = button(document, "wb-btn wb-cond-btn", "입력", () => { work.classList.toggle("cond-open"); condBtn.setAttribute("aria-expanded", String(work.classList.contains("cond-open"))); });
    condBtn.setAttribute("aria-expanded", "true");
    const cancelBtn = button(document, "wb-btn", "취소", () => cancel());
    cancelBtn.title = "이 작업대를 연 때의 입력·쓴 줄로 되돌립니다";
    const closeBtn = button(document, "wb-btn primary", "닫기", () => panel.close("close"));
    closeBtn.title = "지금 그대로 닫습니다 (Esc)";
    panel.head.append(kind, state, ce(document, "span", "wb-grow"), condBtn, ...(P.dockButton ? [P.dockButton(panel)] : []), cancelBtn, closeBtn);

    const work = ce(document, "div", "wb-work wb-toolwork cond-open");
    const cond = ce(document, "aside", "wb-cond");
    cond.setAttribute("aria-label", "입력");
    const cand = ce(document, "section", "wb-cand");
    cand.setAttribute("aria-label", lookup ? "조회 결과" : "계산 결과");
    const side = ce(document, "aside", "wb-side");
    side.setAttribute("aria-label", "쓴 줄");
    const figRow = ce(document, "section", "wb-toolfig");
    figRow.setAttribute("aria-label", "구조 그림");
    figRow.hidden = true; // 그림을 받으면 연다
    work.append(figRow, cond, cand, side);
    if (!lookup) work.classList.add("no-side"); // 계산 도구의 오른쪽 칸은 그림만 지녔다 — 그림이 위로 가서 결과가 그 폭을 쓴다
    panel.body.append(work);

    // ---- 동기: 입력 변경 → 150 ms → set_selector(입력 핀) → 문서가 돌려준 결과를 그린다 ----
    const sync = S.createSync({
      delay: 150,
      save: (p) => ctx.edit({ op: "set_selector", region: id, inputs: p.inputs, selection: clone(doc0.selection) }),
      fetch: async () => true, // 결과는 편집 응답이 이미 문서에 넣었다 — 그릴 때 영역에서 읽는다
      emit: (e) => {
        if (run.done) return;
        if ("busy" in e) run.busy = e.busy;
        if (e.error) run.error = e.error;
        else if (e.wb) run.error = "";
        if (e.failed) run.error = "저장하지 못했습니다 — 화면 아래 알림을 확인하세요.";
        paintResult();
        paintStatus();
      },
    });
    const change = () => { sync.edit({ inputs: clone(local.inputs) }); paintInputs(); };
    const setPin = (pin, text) => {
      const at = local.inputs.findIndex((i) => i.pin === pin);
      const t = String(text).trim();
      if (!t) { if (at >= 0) local.inputs.splice(at, 1); }
      else if (at >= 0) local.inputs[at] = { ...local.inputs[at], text: t };
      else local.inputs.push({ pin, text: t });
    };
    const pinText = (pin) => (local.inputs.find((i) => i.pin === pin) || { text: "" }).text;
    function docChanged() {
      if (run.done || run.closing) return;
      const now = ctx.region(id);
      if (!now || !now.view.selector) return void panel.close("doc");
      if (sync.idle) {
        const sel = now.view.selector;
        const next = { inputs: clone(sel.inputs), used: clone(sel.used ?? []) };
        if (JSON.stringify(next) !== JSON.stringify(local)) { Object.assign(local, next); paintInputs(); }
      }
      paintResult();
    }

    // ---- 입력(왼쪽) ----
    const fields = new Map(); // 입력 키 → {label, el, sync, input}
    const groupUi = new Map(); // 묶음 id → {section, fields:[키]}
    const buildGroup = (g) => {
      const section = ce(document, "section", "wb-group on");
      section.append(ce(document, "h3", "wb-sub", g.label));
      const form = ce(document, "div", "wb-fields");
      // 반복 칸은 줄×열 표 하나(fields.js group → grids, 문서 영역과 같은 함수 — R0752 2차)
      const inputs = g.keys.map((key) => (tool.inputs || []).find((i) => i.key === key)).filter(Boolean);
      const grp = F.group(document, ctx, form, inputs, (key, text) => { setPin(key, text); change(); });
      for (const [key, f] of grp.fields) fields.set(key, f);
      const keys = [...grp.fields.keys()];
      section.append(form);
      groupUi.set(g.id, { section, keys, show: grp.show });
      return section;
    };
    for (const g of spec.groups.filter((x) => x.level === "basic")) cond.append(buildGroup(g));
    const more = spec.groups.filter((x) => x.level === "more");
    let moreBox = null;
    if (more.length) {
      moreBox = ce(document, "details", "wb-more wb-more-all");
      moreBox.append(ce(document, "summary", "wb-more-s", "더 보기"));
      for (const g of more) moreBox.append(buildGroup(g));
      cond.append(moreBox);
    }
    function paintInputs() {
      for (const [key, f] of fields) f.sync(pinText(key));
      for (const ui of groupUi.values()) ui.show((input) => S.inputVisible(tool, local.inputs, input, ctx.helpers.choiceText));
      for (const ui of groupUi.values()) ui.section.hidden = !ui.keys.some((k) => !fields.get(k).label.hidden);
      if (moreBox) moreBox.hidden = !more.some((g) => !groupUi.get(g.id).section.hidden);
    }

    // ---- 결과(가운데) ----
    const result = () => ctx.resultOf(id);
    function paintResult() {
      const r = result();
      const parts = [];
      if (run.error) { const p = ce(document, "p", "wb-note error", run.error); p.setAttribute("role", "alert"); parts.push(p); }
      if (!r) parts.push(ce(document, "p", "wb-empty", "결과를 구하는 중…"));
      else if (r.error) { const p = ce(document, "p", "wb-note error", String(r.error)); p.setAttribute("role", "alert"); parts.push(p); }
      else if (lookup) parts.push(...lookupParts(r));
      else parts.push(...ctx.selView.drawResult(document, r, { math: ctx.math, more: { open: true, onToggle: () => {}, refsOpen: run.refs ??= new Map() } }));
      cand.replaceChildren(...parts.filter(Boolean));
      if (lookup) paintUsed();
    }
    const table = () => S.lookupTable(spec, (result() || {}).selector && result().selector.report);
    function lookupParts(r) {
      const parts = [];
      const concl = ctx.selView.drawConclusion(document, r);
      if (concl) parts.push(concl);
      const tab = table();
      if (!tab) { parts.push(ce(document, "p", "wb-empty", "이 입력으로 보일 표가 없습니다")); return parts; }
      const marked = S.usedRows(local.used, tab);
      const q = run.query.trim().toLowerCase();
      const bar = ce(document, "div", "wb-bar");
      const search = ce(document, "input", "wb-search");
      search.type = "search";
      search.value = run.query;
      search.placeholder = "표 안에서 찾기";
      search.setAttribute("aria-label", "표 안에서 찾기");
      search.dataset.fk = "tabsearch";
      search.addEventListener("input", () => { run.query = search.value; run.shown = PAGE; paintResult(); search.focus({ preventScroll: true }); search.setSelectionRange(search.value.length, search.value.length); });
      bar.append(ce(document, "h3", "wb-sub", tab.title), ce(document, "span", "wb-grow"), search);
      parts.push(bar);
      const hit = tab.rows.map((row, i) => i).filter((i) => !q || tab.rows[i].some((c) => c.toLowerCase().includes(q)));
      const shown = hit.filter((i, n) => n < run.shown || marked.has(i));
      const wrap = ce(document, "div", "wb-scroll");
      const t = ce(document, "table", "wb-table wb-lookup");
      t.setAttribute("aria-label", `${tab.title} — ${hit.length}줄`);
      const hr = ce(document, "tr");
      hr.append(ce(document, "th", "wb-c-cmp", "쓴 줄"));
      for (const c of tab.columns) hr.append(ce(document, "th", "", c));
      const thead = ce(document, "thead");
      thead.append(hr);
      const tbody = ce(document, "tbody");
      for (const i of shown) {
        const tr = ce(document, "tr", marked.has(i) ? "on" : "");
        const td = ce(document, "td", "wb-c-cmp");
        const cb = ce(document, "input");
        cb.type = "checkbox";
        cb.checked = marked.has(i);
        cb.dataset.fk = `used:${i}`;
        cb.setAttribute("aria-label", `쓴 줄로 표시 — ${tab.rows[i][0] || `${i + 1}번째`}${tab.rows[i][1] ? ` ${tab.rows[i][1]}` : ""}`);
        cb.addEventListener("change", () => setUsed(tab, i, cb.checked));
        td.append(cb);
        tr.append(td);
        for (const c of tab.rows[i]) tr.append(ce(document, "td", /^[+-]?[\d.,\s]+$/.test(c) ? "wb-num" : "", c));
        tbody.append(tr);
      }
      t.append(thead, tbody);
      wrap.append(t);
      parts.push(wrap);
      const foot = ce(document, "div", "wb-foot");
      foot.append(ce(document, "span", "wb-dim", `${hit.length}줄${q ? " (찾은 것)" : ""} · 쓴 줄 ${marked.size}줄`));
      if (hit.length > shown.length) foot.append(button(document, "wb-btn", `더 보기 (${hit.length - shown.length}줄 더)`, () => { run.shown += PAGE; paintResult(); }));
      parts.push(foot);
      return parts;
    }
    async function setUsed(tab, i, on) {
      const keep = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.fk : null;
      local.used = S.toggleUsedRow(local.used, tab, i, on);
      run.busy = true;
      paintStatus();
      const ok = await ctx.edit({ op: "set_selector_evidence", region: id, used: clone(local.used) });
      run.busy = false;
      if (!ok) { run.error = "쓴 줄을 저장하지 못했습니다 — 화면 아래 알림을 확인하세요."; local.used = clone(ctx.region(id)?.view.selector?.used ?? []); }
      else run.error = "";
      paintResult();
      paintStatus();
      const again = keep && [...panel.el.querySelectorAll("[data-fk]")].find((e) => e.dataset.fk === keep);
      if (again) again.focus({ preventScroll: true });
    }

    // ---- 구조 그림(왼쪽 위)·쓴 줄 목록(오른쪽) ----
    const figBox = ce(document, "div", "wb-figbox");
    const usedBox = ce(document, "div", "wb-usedbox");
    figRow.append(figBox);
    if (lookup) side.append(usedBox);
    function paintUsed() {
      if (!lookup) return;
      const used = local.used;
      const box = ce(document, "div", "wb-picked");
      box.append(ce(document, "h3", "wb-sub", `쓴 줄 ${used.length}`));
      if (!used.length) box.append(ce(document, "p", "wb-dim", "표의 '쓴 줄' 칸을 체크하면 문서 영역에 이 줄만 남습니다"));
      const list = ce(document, "ul", "wb-usedlist");
      used.forEach((u, k) => {
        const li = ce(document, "li", "wb-used");
        li.append(ce(document, "span", "wb-used-t", [u.table, (u.cells || []).slice(0, 3).join(" · ")].filter(Boolean).join(" — ")));
        const x = button(document, "wb-chip-x", "×", async () => {
          local.used = local.used.filter((_, j) => j !== k);
          await ctx.edit({ op: "set_selector_evidence", region: id, used: clone(local.used) });
          paintResult();
        }, `쓴 줄 빼기 — ${(u.cells || []).slice(0, 2).join(" ")}`);
        li.append(x);
        list.append(li);
      });
      box.append(list);
      usedBox.replaceChildren(box);
    }
    // 그림이 없는 도구(예: 실린더 설계 팩)는 그림 줄을 닫아 둔다.
    async function loadFigure() {
      await loadFigureInto();
      if (!run.done) figRow.hidden = !figBox.childNodes.length;
    }
    async function loadFigureInto() {
      if (!ctx.figure) return;
      let fig = null;
      try { fig = await ctx.figure(tool.id); } catch { fig = null; }
      if (run.done) return;
      figBox.replaceChildren();
      if (!fig) return;
      let svg = null;
      try { svg = ctx.selView.sanitizeSvg(document, fig.svg, fig.title); } catch { svg = null; }
      if (!svg) return;
      const img = ce(document, "div", "sel-fig-img mf");
      img.append(svg);
      figBox.append(ce(document, "h3", "wb-sub", fig.title || "구조 그림"), img, ce(document, "p", "sel-fig-cap", fig.caption));
    }
    function paintStatus() {
      const slow = wait.sync(run.busy);
      state.textContent = slow ? "계산 중…" : "";
      work.classList.toggle("busy", slow);
      work.setAttribute("aria-busy", String(run.busy));
    }

    // ---- 닫기·취소 ----
    async function finalize() { await sync.flush(); }
    function onClose(reason) {
      if (run.done) return true;
      if (reason === "replace" || reason === "doc") { run.done = true; sync.dispose(); off(); return true; }
      if (run.closing) return false;
      run.closing = true;
      finalize().catch(() => {}).then(() => { run.done = true; sync.dispose(); off(); panel.close(reason); });
      return false;
    }
    async function cancel() {
      if (run.closing) return;
      run.closing = true;
      sync.dispose();
      const doc = ctx.region(id)?.view.selector;
      if (doc && JSON.stringify(doc.inputs) !== JSON.stringify(orig.inputs)) await ctx.edit({ op: "set_selector", region: id, inputs: orig.inputs, selection: clone(doc0.selection) });
      if (lookup && doc && JSON.stringify(doc.used ?? []) !== JSON.stringify(orig.used)) await ctx.edit({ op: "set_selector_evidence", region: id, used: orig.used });
      run.done = true;
      off();
      panel.close("cancel");
    }
    const offDoc = ctx.onDocChange(docChanged);
    // 팩 결과 설명 보이기·숨기기(R0749)를 바꾸면 열린 작업대의 결과도 바로 다시 그린다(결함 찾기 1회차 4).
    const offExplain = (typeof window !== "undefined" && window.padExplain && window.padExplain.listen ? window.padExplain.listen : () => () => {})(() => { if (!run.done) paintResult(); });
    const off = () => { offDoc(); offExplain(); };

    paintInputs();
    paintResult();
    paintStatus();
    panel.focusFirst();
    loadFigure();
    return panel;
  }

  const api = { open };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbTool = api;
})(typeof window !== "undefined" ? window : globalThis);
