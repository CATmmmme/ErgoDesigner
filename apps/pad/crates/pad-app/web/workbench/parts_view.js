// 부품 작업대 화면(R0716 ②-C, 설계안 3.1·3.4): 부품 종류 고르기('부품 넣기')와 넓은 작업대(머리 / 왼쪽 조건 칩·칸 / 가운데 후보 표 / 오른쪽 고른 것·비교).
// 계산은 하지 않는다 — 조건·고르기 변경은 set_selector(문서 편집)로 바로 넣고 selector_workbench 응답을 그대로 그린다(150 ms 쉼, state.js createSync).
// 닫기 = 그대로(닫을 때 snapshot 만 더함), 취소 = 연 자리(입력·고른 것·작업대 상태)로 되돌린다. 색은 tokens 의 var(--…) 와 app.css 의 .chip 만 쓴다.
// 고전 스크립트: window.padWbParts. 짝: state.js(논리)·panel.js(틀)·workbench.css.
(function (root) {
  const S = root.padWbState;
  const P = root.padPanel;
  const waitMark = (onChange) => (root.padMotion ? root.padMotion.slow(onChange) : { sync: (busy) => busy }); // motion.js 가 없는 곳(시험)은 바로 표시
  const F = root.padWbFields;
  const Fit = root.padWbFit || (typeof require === "function" ? require("./fit_view.js") : null);
  const MAX_COMPARE = 4;
  const PAGE = 200; // 표에 먼저 그리는 줄 수(스프링 2,440 형번 같은 큰 목록은 '더 보기')
  const STATUS_CHIP = { pass: "chip c-ok", fail: "chip c-error", pending: "chip c-warn", error: "chip c-error", info: "chip", skipped: "chip wb-skip" };
  const STATUS_WORD = { pass: "충족", fail: "미달", pending: "대기", error: "오류", info: "참고", skipped: "안 봄" };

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
  const num = (v) => (typeof v === "number" ? (Number.isInteger(v) ? String(v) : String(Math.round(v * 1000) / 1000)) : v === null || v === undefined ? "–" : String(v));
  const clone = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x));

  // ---- 부품 종류 고르기(‘부품 넣기’) ----
  /** 작업대 절이 있는 도구(고르기·계산·조회)를 부품 종류(family)별로 묶는다 → [{family, tools:[tool], makers:[…]}].
   *  순서: 고르는 도구가 있는 종류 먼저 → 도구 많은 종류 → 이름. 종류 안에서는 고르기 먼저 → 제목. */
  function familiesOf(tools) {
    const out = new Map();
    for (const t of tools) {
      const spec = S.specOf(t);
      if (!spec || !["pick", "calc", "lookup"].includes(spec.kind)) continue; // 설계북(book)은 책 창이 맡는다
      const key = spec.family || "기타";
      if (!out.has(key)) out.set(key, { family: key, tools: [], makers: [] });
      const f = out.get(key);
      f.tools.push(t);
      if (t.maker && !f.makers.includes(t.maker)) f.makers.push(t.maker);
    }
    const ko = (a, b) => a.localeCompare(b, "ko");
    const picks = (f) => f.tools.some((t) => S.specOf(t).kind === "pick");
    for (const f of out.values()) f.tools.sort((a, b) => (S.specOf(a).kind === "pick" ? 0 : 1) - (S.specOf(b).kind === "pick" ? 0 : 1) || ko(String(a.title), String(b.title)));
    return [...out.values()].sort((a, b) => (picks(a) ? 0 : 1) - (picks(b) ? 0 : 1) || b.tools.length - a.tools.length || ko(a.family, b.family));
  }

  function openParts(ctx, { returnFocus = null } = {}) {
    const document = ctx.document;
    const families = familiesOf(ctx.tools());
    const panel = P.open({ document, title: "부품 넣기", label: "부품 넣기 — 부품 종류 고르기", className: "wb-parts", returnFocus });
    const close = button(document, "wb-btn", "닫기", () => panel.close("close"));
    panel.head.append(ce(document, "span", "wb-grow"), close);
    const view = { family: null, maker: null }; // 종류가 하나여도 타일 한 장을 보여 흐름(종류 → 제조사 → 도구)이 끊기지 않게 한다
    const note = ce(document, "p", "wb-note");
    note.setAttribute("role", "status");
    const draw = () => {
      const box = ce(document, "div", "wb-parts-body");
      if (!families.length) {
        box.append(ce(document, "p", "wb-empty", "작업대가 있는 부품이 없습니다 — 부품 팩을 가져오세요."));
        panel.body.replaceChildren(box);
        return;
      }
      if (!view.family) {
        box.append(ce(document, "h3", "wb-sub", "부품 종류"));
        const grid = ce(document, "div", "wb-tiles");
        for (const f of families) {
          const tile = button(document, "wb-tile", "", () => { view.family = f.family; view.maker = null; draw(); panel.focusFirst(); });
          tile.append(ce(document, "b", "wb-tile-t", f.family), ce(document, "span", "wb-tile-s", `${f.tools.length}개 계산 항목 · ${f.makers.join("·")}`));
          grid.append(tile);
        }
        box.append(grid);
      } else {
        const fam = families.find((f) => f.family === view.family);
        const back = button(document, "wb-btn", "← 부품 종류", () => { view.family = null; draw(); panel.focusFirst(); });
        const bar = ce(document, "div", "wb-bar");
        bar.append(back);
        bar.append(ce(document, "h3", "wb-sub", fam.family));
        box.append(bar);
        const chips = ce(document, "div", "wb-chips");
        chips.setAttribute("role", "group");
        chips.setAttribute("aria-label", "제조사");
        const all = button(document, "wb-pill", "전체", () => { view.maker = null; draw(); panel.focusFirst(); });
        all.setAttribute("aria-pressed", String(!view.maker));
        chips.append(all);
        for (const m of fam.makers) {
          const b = button(document, "wb-pill", m, () => { view.maker = view.maker === m ? null : m; draw(); panel.focusFirst(); });
          b.setAttribute("aria-pressed", String(view.maker === m));
          chips.append(b);
        }
        if (fam.makers.length) box.append(chips);
        const list = ce(document, "ul", "wb-toollist");
        for (const t of fam.tools.filter((x) => !view.maker || x.maker === view.maker)) {
          const li = ce(document, "li");
          const b = button(document, "wb-tool", "", () => insert(t));
          const kindWord = S.specOf(t).kind === "pick" ? "" : S.KIND_WORD[S.specOf(t).kind];
          b.append(ce(document, "b", "wb-tool-t", t.title), ce(document, "span", "wb-tool-s", [kindWord, t.maker, t.status && t.status !== "검증 완료" ? t.status : ""].filter(Boolean).join(" · ")));
          li.append(b);
          list.append(li);
        }
        box.append(list);
      }
      box.append(note);
      panel.body.replaceChildren(box);
    };
    // 고른 영역 아래(없으면 맨 뒤)에 넣고 곧바로 작업대를 연다 — 넣는 일 하나가 되돌리기 한 번이다.
    async function insert(tool) {
      const before = new Set(ctx.order());
      note.textContent = "넣는 중…";
      const ok = await ctx.edit({ op: "insert_region", kind: "selector", tool_id: tool.id, ...ctx.insertAt() });
      const added = ctx.order().find((id) => !before.has(id));
      if (!ok || !added) { note.textContent = "넣지 못했습니다 — 화면 아래 알림을 확인하세요."; return; }
      openWorkbench(ctx, added, { returnFocus: ctx.focusOf(added) });
    }
    draw();
    panel.focusFirst();
    return panel;
  }

  // ---- 넓은 작업대 ----
  /** 영역 id 의 작업대를 연다(고르기 도구는 이 파일의 후보 작업대, 계산·조회 도구는 tool_view.js). 영역이 셀렉터가 아니거나 도구에 작업대 절이 없으면 null(알림은 부른 쪽 몫). */
  function openWorkbench(ctx, id, { returnFocus = null } = {}) {
    const document = ctx.document;
    const region = ctx.region(id);
    const tool = region && ctx.tools().find((t) => t.id === region.view.selector?.tool_id);
    const spec = S.specOf(tool);
    if (!region || !spec) return null;
    if (!S.isPick(spec)) return root.padWbTool ? root.padWbTool.open(ctx, id, { returnFocus }) : null;

    const doc0 = region.view.selector;
    const orig = { inputs: clone(doc0.inputs), selection: clone(doc0.selection), workbench: clone(doc0.workbench ?? null) };
    const local = { inputs: clone(doc0.inputs), selection: clone(doc0.selection), workbench: S.normalize(doc0.workbench), compare: [] };
    const run = { wb: null, busy: false, error: "", stale: false, closing: false, done: false, shown: PAGE, foldOpen: false, mismatch: null, wide: false, hover: null };
    const wait = waitMark(() => { if (!run.done) paint(); }); // 계산 표시는 1초 넘게 걸릴 때만(R0721)

    const panel = P.open({ document, title: tool.title, label: `${tool.title} 작업대`, className: "wb-work-panel", returnFocus, onClose });
    const count = ce(document, "span", "wb-count");
    count.setAttribute("role", "status");
    count.setAttribute("aria-live", "polite");
    const state = ce(document, "span", "wb-state");
    const condBtn = button(document, "wb-btn wb-cond-btn", "조건", () => { work.classList.toggle("cond-open"); condBtn.setAttribute("aria-expanded", String(work.classList.contains("cond-open"))); });
    condBtn.setAttribute("aria-expanded", "true"); // 좁은 폭에서도 조건이 후보 목록보다 위에 펼쳐 시작한다 [사용자 2026-12-18]
    const cancelBtn = button(document, "wb-btn", "취소", () => cancel());
    cancelBtn.title = "이 작업대를 연 때의 조건·입력·고른 것으로 되돌립니다";
    const closeBtn = button(document, "wb-btn primary", "닫기", () => panel.close("close"));
    closeBtn.title = "지금 그대로 닫습니다 (Esc)";
    panel.head.append(count, state, ce(document, "span", "wb-grow"), condBtn, ...(P.dockButton ? [P.dockButton(panel)] : []), cancelBtn, closeBtn);

    const work = ce(document, "div", "wb-work cond-open");
    const cond = ce(document, "aside", "wb-cond");
    cond.setAttribute("aria-label", "조건");
    const cand = ce(document, "section", "wb-cand");
    cand.setAttribute("aria-label", "후보");
    const side = ce(document, "aside", "wb-side");
    side.setAttribute("aria-label", "고른 것과 비교");
    // 3D 도식(사용자 2026-12-19): 장면이 있는 부품 도구는 작업대 맨 위(조건·후보보다 위)에 선정기 카드와 같은 도식을 둔다. 도식 → 조건 → 후보 → 고른 것 차례.
    const S3 = root.padSelector3d;
    let fig3 = null;
    if (S3 && tool.scene) {
      const host = ce(document, "div", "sel-3d wb-fig3d");
      const handle = S3.create({
        document, host, tool: { id: tool.id, scene: tool.scene, inputs: tool.scene_inputs || [], defaults: Object.fromEntries((tool.inputs || []).filter((i) => typeof i.value === "number").map((i) => [i.key, i.value])) },
        inputs: ctx.region(id)?.result?.selector?.inputs || {}, matches: [], open: true,
        readScene: (tid, path) => ctx.invoke("selector_scene", { tool: tid, path }),
      });
      fig3 = { host, handle };
    }
    work.append(...(fig3 ? [fig3.host] : []), cond, cand, side);
    panel.body.append(work);

    // ---- 동기: 변경 → 150 ms → set_selector → selector_workbench ----
    const payload = () => ({ inputs: clone(local.inputs), selection: clone(local.selection), workbench: clone(local.workbench) });
    const sync = S.createSync({
      delay: 150,
      save: (p) => ctx.edit({ op: "set_selector", region: id, inputs: p.inputs, selection: p.selection, workbench: p.workbench }),
      fetch: async () => {
        const res = await ctx.invoke("selector_workbench", { id: ctx.docId(), region: id, compare: local.compare });
        const sent = JSON.stringify(res && res.input);
        const have = JSON.stringify(ctx.region(id)?.result?.selector?.inputs ?? null);
        if (sent !== have && run.mismatch !== sent) { run.mismatch = sent; throw new Error("stale_input: 입력이 바뀜 — 다시 구하는 중"); }
        run.mismatch = null;
        return res && res.workbench;
      },
      emit: (e) => {
        if (run.done) return;
        if ("busy" in e) run.busy = e.busy;
        if (e.wb) { run.wb = e.wb; run.error = ""; run.stale = false; }
        if (e.error) { run.error = e.error; run.stale = !!e.stale; if (e.stale && run.mismatch) sync.refetch(); }
        if (e.failed) run.error = "저장하지 못했습니다 — 화면 아래 알림을 확인하세요.";
        paint();
      },
    });
    const change = () => { sync.edit(payload()); paint(); };

    // 문서가 바뀌었다(되돌리기·다시 하기·다른 곳의 편집): 쉬는 중이 아니면 문서 값으로 맞추고 후보를 다시 구한다.
    function docChanged() {
      if (run.done || run.closing) return;
      const now = ctx.region(id);
      if (!now || !now.view.selector) return void panel.close("doc");
      if (!sync.idle) return;
      const sel = now.view.selector;
      const next = { inputs: clone(sel.inputs), selection: clone(sel.selection), workbench: S.normalize(sel.workbench) };
      if (JSON.stringify(next) === JSON.stringify({ inputs: local.inputs, selection: local.selection, workbench: local.workbench })) return;
      Object.assign(local, next);
      paintAll();
      sync.refetch();
    }

    // ---- 조건(왼쪽) ----
    const facetUi = new Map(); // 키 → {box, buttons: Map(값 → 단추), inputs: Map(연산 → 입력칸)}
    const applied = ce(document, "div", "wb-applied");
    applied.setAttribute("aria-label", "넣은 조건");
    const groupUi = new Map();
    const unitText = (text, unit) => F.unitText(ctx, text, unit);

    const buildFacets = () => {
      const box = ce(document, "div", "wb-facets");
      box.append(ce(document, "h3", "wb-sub", "조건"));
      for (const f of spec.facets) {
        const fb = ce(document, "fieldset", "wb-facet");
        fb.append(ce(document, "legend", "wb-legend", f.unit ? `${f.label} (${f.unit})` : f.label));
        const ui = { box: fb, buttons: new Map(), inputs: new Map(), values: "" };
        if (f.type === "enum") ui.row = ce(document, "div", "wb-chips");
        else {
          ui.row = ce(document, "div", "wb-ops");
          const ops = f.type === "min" ? [["ge", "≥ 이상"]] : [["ge", "≥ 이상"], ["le", "≤ 이하"]];
          for (const [op, label] of ops) {
            const input = ce(document, "input", "wb-op-in");
            input.type = "text";
            input.inputMode = "decimal";
            input.spellcheck = false;
            input.autocomplete = "off";
            input.placeholder = label;
            input.setAttribute("aria-label", `${f.label} ${label}`);
            input.dataset.fk = `facet:${f.key}:${op}`;
            input.addEventListener("input", () => { input.dataset.dirty = "1"; });
            const commit = () => {
              local.workbench = S.setNumber(local.workbench, f.key, op, unitText(input.value, f.unit), f.unit);
              input.dataset.dirty = "";
              change();
            };
            input.addEventListener("keydown", (e) => { if (e.key === "Enter" && !root.isImeKeyEvent?.(e)) { e.preventDefault(); commit(); } });
            input.addEventListener("change", commit);
            let t = null;
            input.addEventListener("input", () => { clearTimeout(t); t = setTimeout(commit, 600); }); // 치다 쉬면 확정(Enter·칸을 떠남은 바로)
            ui.inputs.set(op, input);
            ui.row.append(input);
          }
        }
        fb.append(ui.row);
        facetUi.set(f.key, ui);
        box.append(fb);
      }
      return box;
    };
    const paintFacets = () => {
      for (const f of spec.facets) {
        const ui = facetUi.get(f.key);
        if (f.type === "enum") {
          const chosen = (local.workbench.facets.find((c) => c.key === f.key) || {}).values || [];
          const vals = S.enumValues(run.wb, f.key, chosen);
          for (const c of chosen) if (!vals.some((v) => v.value === c)) vals.push({ value: c, count: 0, zero: true, on: true });
          const sig = vals.map((v) => v.value).join("\n");
          if (ui.values !== sig) {
            ui.values = sig;
            ui.buttons.clear();
            ui.row.replaceChildren(...vals.map((v) => {
              const b = button(document, "wb-pill", "", () => { local.workbench = S.toggleEnum(local.workbench, f.key, v.value); change(); });
              b.dataset.fk = `enum:${f.key}:${v.value}`;
              ui.buttons.set(v.value, b);
              return b;
            }));
            if (!vals.length) ui.row.replaceChildren(ce(document, "span", "wb-dim", "후보를 구하면 값이 나옵니다"));
          }
          for (const v of vals) {
            const b = ui.buttons.get(v.value);
            b.textContent = `${v.value} ${v.count}`;
            b.setAttribute("aria-pressed", String(v.on));
            const blocked = v.zero && !v.on; // 0건이 될 값은 회색으로 막는다(이미 켠 값은 풀 수 있어야 한다)
            b.classList.toggle("zero", blocked);
            b.setAttribute("aria-disabled", String(blocked));
            b.title = blocked ? "이 값을 고르면 남는 후보가 없습니다" : "";
          }
        } else {
          for (const [op, input] of ui.inputs) {
            if (document.activeElement === input || input.dataset.dirty === "1") continue;
            const chip = local.workbench.facets.find((c) => c.key === f.key && c.op === op);
            input.value = chip ? String(chip.text ?? chip.value ?? "") : "";
          }
        }
      }
      // 넣은 조건 칩(✕ 로 뺀다)
      const chips = S.facetChips(local.workbench, spec);
      applied.replaceChildren(...(chips.length ? chips : []).map((c) => {
        const chip = ce(document, "span", "wb-chip");
        chip.append(ce(document, "span", "wb-chip-k", c.label), ce(document, "span", "wb-chip-v", c.text));
        const x = button(document, "wb-chip-x", "×", () => { local.workbench = S.removeFacetAt(local.workbench, c.index); change(); }, `${c.label} ${c.text} 조건 빼기`);
        x.dataset.fk = `chip:${c.index}`;
        chip.append(x);
        return chip;
      }));
      if (!chips.length) applied.replaceChildren(ce(document, "span", "wb-dim", "조건 없음 — 전체 후보"));
    };

    // 검토 묶음: 켜면 그 묶음의 칸이 보이고 검토가 켜진다. 칸을 안 채우면 도구 기본값(칩의 점선)으로 계산한다.
    const setPin = (pin, text) => {
      const at = local.inputs.findIndex((i) => i.pin === pin);
      const t = String(text).trim();
      if (!t) { if (at >= 0) local.inputs.splice(at, 1); }
      else if (at >= 0) local.inputs[at] = { ...local.inputs[at], text: t };
      else local.inputs.push({ pin, text: t });
    };
    const pinText = (pin) => (local.inputs.find((i) => i.pin === pin) || { text: "" }).text;
    const buildGroup = (g) => {
      const det = ce(document, "section", "wb-group");
      const head = ce(document, "div", "wb-group-h");
      const toggle = button(document, "wb-switch", "", () => { local.workbench = S.toggleGroup(local.workbench, spec, g.id, !S.groupOn(local.workbench, g.id)); change(); paintAll(); });
      toggle.setAttribute("role", "switch");
      toggle.dataset.fk = `group:${g.id}`;
      const checks = g.enables.map((c) => S.checkLabel(spec, c)).join("·");
      head.append(toggle, ce(document, "b", "wb-group-t", g.label), ce(document, "span", "wb-dim", checks ? `→ ${checks} 검토` : ""));
      const form = ce(document, "div", "wb-fields");
      const ui = { det, toggle, form, pins: new Map() };
      for (const key of g.keys) {
        const input = (tool.inputs || []).find((i) => i.key === key);
        if (!input) continue;
        const field = F.make(document, ctx, input, { onPin: (text) => { setPin(key, text); change(); } });
        ui.pins.set(key, field);
        form.append(field.label);
      }
      const wrap = g.level === "more" ? ce(document, "details", "wb-more") : null;
      if (wrap) {
        wrap.append(ce(document, "summary", "wb-more-s", "더 보기"), form);
        det.append(head, wrap);
        ui.wrap = wrap;
      } else det.append(head, form);
      return ui;
    };
    const paintGroups = () => {
      for (const g of spec.groups) {
        const ui = groupUi.get(g.id);
        const on = S.groupOn(local.workbench, g.id);
        ui.toggle.setAttribute("aria-checked", String(on));
        ui.toggle.textContent = on ? "켬" : "끔";
        ui.det.classList.toggle("on", on);
        ui.form.hidden = !on;
        if (ui.wrap) ui.wrap.hidden = !on;
        for (const [key, field] of ui.pins) field.sync(pinText(key));
      }
      const chips = S.inputChips(local.workbench, spec, local.inputs, tool);
      inputChipsEl.replaceChildren(...chips.map((c) => {
        const el = ce(document, "span", `wb-chip ${c.origin}`);
        el.append(ce(document, "span", "wb-chip-k", c.label), ce(document, "span", "wb-chip-v", c.text));
        el.title = c.origin === "direct" ? "직접 넣은 값" : "계산 항목 기본값 — 칸을 채우면 그 값으로 계산합니다";
        el.append(ce(document, "span", "wb-chip-o", c.origin === "direct" ? "넣음" : "기본"));
        return el;
      }));
      if (!chips.length) inputChipsEl.replaceChildren(ce(document, "span", "wb-dim", "검토를 켜지 않았습니다 — 후보는 조건으로만 거릅니다 (판정 안 함)"));
    };
    const inputChipsEl = ce(document, "div", "wb-applied wb-inchips");
    inputChipsEl.setAttribute("aria-label", "검토 입력");
    cond.append(buildFacets(), ce(document, "h4", "wb-sub2", "넣은 조건"), applied);
    cond.append(ce(document, "h3", "wb-sub", "검토"));
    for (const g of spec.groups) { const ui = buildGroup(g); groupUi.set(g.id, ui); cond.append(ui.det); }
    cond.append(ce(document, "h4", "wb-sub2", "검토에 쓰는 값"), inputChipsEl);

    // 들어갈 자리 도식(입력 키가 다 있는 도구만): 조건 열 맨 위 — 좁은 폭에서는 접힘 판 맨 위. 끌기·숫자 칸은 같은 입력 핀 하나를 바꾼다.
    const fit = Fit && Fit.has(tool) ? Fit.make(document, ctx, {
      tool, F,
      pins: () => Object.fromEntries(local.inputs.map((i) => [i.pin, i.text])),
      rowFor: () => {
        const m = run.hover || model();
        const wb = run.wb;
        if (!m || !wb) return null;
        return (Array.isArray(wb.rows) ? wb.rows.find((r) => r.model === m) : null) || (wb.pick && wb.pick.model === m && wb.pick.row) || null;
      },
      commit: (key, text) => { // 놓을 때·키·숫자 칸 확정 한 번 = set_selector 한 번. 그 값의 묶음이 꺼져 있으면 켠다(끌었는데 검토가 안 켜지면 헷갈린다)
        setPin(key, text);
        const g = spec.groups.find((x) => x.keys.includes(key));
        if (g && text && !S.groupOn(local.workbench, g.id)) local.workbench = S.toggleGroup(local.workbench, spec, g.id, true);
        change();
        paintGroups();
      },
    }) : null;
    if (fit) cond.prepend(fit.el);

    // ---- 후보 표(가운데) ----
    const model = () => (local.selection && typeof local.selection.model === "string" ? local.selection.model : "");
    const pick = (m) => { local.selection = { ...(local.selection || {}), model: m }; change(); };
    const toggleCompare = (m) => {
      const at = local.compare.indexOf(m);
      if (at >= 0) local.compare.splice(at, 1);
      else if (local.compare.length < MAX_COMPARE) local.compare.push(m);
      else { run.error = `비교는 ${MAX_COMPARE}개까지입니다`; paint(); return; }
      run.error = "";
      sync.refetch();
      paint();
    };
    const statusChip = (cell) => {
      const c = ce(document, "span", STATUS_CHIP[cell.status] || "chip", STATUS_WORD[cell.status] || cell.status);
      if (cell.text) { c.title = cell.text; c.setAttribute("aria-label", `${c.textContent} — ${cell.text}`); } // 안 봄에도 까닭이 오면 보인다(구면 베어링 수명 범위 밖, ③-5)
      return c;
    };
    const paintCand = () => {
      const wb = run.wb;
      const checks = local.workbench.checks;
      if (!wb) { cand.replaceChildren(ce(document, "p", "wb-empty", run.error ? run.error : "후보를 구하는 중…")); return; }
      const hints = S.zeroHints(wb, spec);
      const parts = [];
      if (run.error) { const p = ce(document, "p", "wb-note error", run.stale ? `입력이 바뀜 — ${run.error}` : run.error); p.setAttribute("role", "alert"); parts.push(p); }
      if (wb.left === 0) {
        const box = ce(document, "div", "wb-zero");
        box.append(ce(document, "p", "wb-zero-t", "조건에 맞는 후보가 없습니다"));
        for (const h of hints) {
          const row = ce(document, "div", "wb-hint");
          row.append(ce(document, "span", "", h.text));
          row.append(button(document, "wb-btn", "이 조건 빼기", () => { local.workbench = S.dropKey(local.workbench, h.key); change(); }));
          box.append(row);
        }
        parts.push(box);
        cand.replaceChildren(...parts);
        return;
      }
      const { shown, folded } = S.splitRows(wb, checks);
      const wrap = ce(document, "div", "wb-scroll");
      const table = ce(document, "table", "wb-table");
      table.setAttribute("aria-label", `후보 ${wb.left}개`);
      const thead = ce(document, "thead");
      const hr = ce(document, "tr");
      hr.append(ce(document, "th", "wb-c-cmp", "비교"), ce(document, "th", "", "형번"));
      for (const f of spec.facets) hr.append(ce(document, "th", "wb-num", f.unit ? `${f.label} ${f.unit}` : f.label));
      for (const c of checks) hr.append(ce(document, "th", "", S.checkLabel(spec, c)));
      hr.append(ce(document, "th", "wb-c-act", ""));
      thead.append(hr);
      const tbody = ce(document, "tbody");
      const rowFor = (r) => {
        const tr = ce(document, "tr", r.model === model() ? "on" : "");
        if (fit) { // 줄을 가리키거나 키로 닿으면 그 형번을 자리에 겹쳐 본다(표를 다시 그리지 않고 도식만)
          const over = (m) => { if (run.hover !== m) { run.hover = m; fit.paint(); } };
          tr.addEventListener("pointerenter", () => over(r.model));
          tr.addEventListener("pointerleave", () => over(null));
          tr.addEventListener("focusin", () => over(r.model));
          tr.addEventListener("focusout", (e) => { if (!tr.contains(e.relatedTarget)) over(null); });
        }
        if (r.model === model()) tr.setAttribute("aria-current", "true");
        const cmpTd = ce(document, "td", "wb-c-cmp");
        const cb = ce(document, "input");
        cb.type = "checkbox";
        cb.checked = local.compare.includes(r.model);
        cb.setAttribute("aria-label", `${r.model} 비교에 넣기`);
        cb.dataset.fk = `cmp:${r.model}`;
        cb.addEventListener("change", () => toggleCompare(r.model));
        cmpTd.append(cb);
        tr.append(cmpTd, ce(document, "th", "wb-model", r.model));
        for (const f of spec.facets) tr.append(ce(document, "td", "wb-num", num(r.attrs && r.attrs[f.key])));
        for (const c of checks) {
          const td = ce(document, "td");
          td.append(statusChip(S.cellOf(r, c)));
          tr.append(td);
        }
        const act = ce(document, "td", "wb-c-act");
        const sel = button(document, "wb-btn", r.model === model() ? "고름" : "고르기", () => pick(r.model), `${r.model} 고르기`);
        sel.dataset.fk = `pick:${r.model}`;
        if (r.model === model()) sel.disabled = true;
        act.append(sel);
        tr.append(act);
        return tr;
      };
      const slice = shown.slice(0, run.shown);
      for (const r of slice) tbody.append(rowFor(r));
      table.append(thead, tbody);
      wrap.append(table);
      parts.push(wrap);
      const foot = ce(document, "div", "wb-foot");
      if (shown.length > slice.length) foot.append(button(document, "wb-btn", `더 보기 (${shown.length - slice.length}개 더)`, () => { run.shown += PAGE; paint(); }));
      if (folded.length) {
        const b = button(document, "wb-btn", run.foldOpen ? `미달 ${folded.length}개 접기` : `미달 ${folded.length}개 접힘 — 펼치기`, () => { run.foldOpen = !run.foldOpen; paint(); });
        b.setAttribute("aria-expanded", String(run.foldOpen));
        foot.append(b);
        if (run.foldOpen) for (const r of folded.slice(0, run.shown)) tbody.append(rowFor(r));
      }
      if (foot.children.length) parts.push(foot);
      cand.replaceChildren(...parts);
    };

    // ---- 고른 것·비교(오른쪽) ----
    const paintSide = () => {
      const wb = run.wb;
      const checks = local.workbench.checks;
      const box = ce(document, "div", "wb-picked");
      box.append(ce(document, "h3", "wb-sub", "고른 것"));
      if (!model()) box.append(ce(document, "p", "wb-dim", "아직 고르지 않았습니다 — 표에서 '고르기'"));
      else {
        const fresh = !!wb && !!wb.pick && wb.pick.model === model(); // 방금 고른 것의 응답이 오기 전에는 상태를 말하지 않는다
        const info = fresh ? S.pickInfo(wb, model()) : { state: "pending", why: [], near: [], row: null };
        const head = ce(document, "div", "wb-picked-h");
        head.append(ce(document, "b", "wb-picked-m", model()));
        if (info.state === "out") head.append(ce(document, "span", "chip c-warn", "조건 밖"));
        else if (info.state === "in") head.append(ce(document, "span", "chip c-ok", "조건 안"));
        else if (info.state === "unknown") head.append(ce(document, "span", "chip v-checking", "후보에 없음"));
        box.append(head);
        if (info.row) {
          const attrs = ce(document, "div", "wb-attrs");
          for (const f of spec.facets) attrs.append(ce(document, "span", "wb-attr", `${f.label} ${num(info.row.attrs && info.row.attrs[f.key])}${f.unit ? ` ${f.unit}` : ""}`));
          box.append(attrs);
          const judged = ce(document, "div", "wb-judged");
          for (const c of spec.checks) {
            const on = checks.includes(c.id);
            const cell = S.cellOf(info.row, c.id);
            const line = ce(document, "div", "wb-judge");
            line.append(ce(document, "span", "wb-judge-l", c.label), statusChip(on ? cell : { status: "skipped" }), ce(document, "span", "wb-dim", on ? cell.text : "조건 없음"));
            judged.append(line);
          }
          box.append(judged);
        }
        if (info.state === "out") {
          const why = info.why.map((k) => (S.facetOf(spec, k) || { label: k }).label);
          box.append(ce(document, "p", "wb-note", `지금 조건 밖입니다${why.length ? ` — ${why.join("·")}` : ""}. 가까운 대안:`));
          const near = ce(document, "div", "wb-near");
          if (!info.near.length) near.append(ce(document, "span", "wb-dim", "조건 안에 대안이 없습니다 — 조건을 풀어 보세요"));
          for (const m of info.near) {
            const b = button(document, "wb-btn", m, () => pick(m), `${m} 로 바꾸기`);
            b.dataset.fk = `near:${m}`;
            near.append(b);
          }
          box.append(near);
        }
      }
      const cmp = ce(document, "div", "wb-compare");
      cmp.append(ce(document, "h3", "wb-sub", `비교 ${local.compare.length}/${MAX_COMPARE}`));
      const rows = wb && Array.isArray(wb.compare) ? wb.compare : [];
      if (!local.compare.length) cmp.append(ce(document, "p", "wb-dim", "표의 '비교' 칸을 체크하세요 (2~4개)"));
      else {
        const table = ce(document, "table", "wb-table wb-cmp-table");
        const hr = ce(document, "tr");
        hr.append(ce(document, "th", "", ""));
        const byModel = new Map(rows.map((r) => [r.model, r]));
        for (const m of local.compare) {
          const th = ce(document, "th", "wb-model", m);
          th.append(button(document, "wb-chip-x", "×", () => toggleCompare(m), `${m} 비교에서 빼기`));
          hr.append(th);
        }
        const thead = ce(document, "thead");
        thead.append(hr);
        const tbody = ce(document, "tbody");
        const line = (label, cell) => {
          const tr = ce(document, "tr");
          tr.append(ce(document, "th", "", label));
          for (const m of local.compare) {
            const r = byModel.get(m);
            tr.append(ce(document, "td", "", ""));
            cell(tr.lastChild, r ? r.row : null, r);
          }
          tbody.append(tr);
        };
        for (const f of spec.facets) line(f.unit ? `${f.label} ${f.unit}` : f.label, (td, row) => { td.textContent = row ? num(row.attrs && row.attrs[f.key]) : "–"; td.classList.add("wb-num"); });
        for (const c of checks) line(S.checkLabel(spec, c), (td, row) => { if (row) td.append(statusChip(S.cellOf(row, c))); });
        line("조건", (td, row, r) => { td.textContent = r ? (r.in ? "안" : "밖") : "–"; });
        line("", (td, row, r) => { if (r) td.append(button(document, "wb-btn", r.model === model() ? "고름" : "고르기", () => pick(r.model), `${r.model} 고르기`)); });
        table.append(thead, tbody);
        const wrap = ce(document, "div", "wb-scroll");
        wrap.append(table);
        cmp.append(wrap);
      }
      side.replaceChildren(box, cmp);
    };

    // ---- 그리기(포커스 유지) ----
    const focusKey = () => document.activeElement && document.activeElement.dataset && document.activeElement.dataset.fk;
    const keepFocus = (draw) => {
      const key = focusKey();
      const inCenter = key && (cand.contains(document.activeElement) || side.contains(document.activeElement));
      draw();
      if (inCenter) {
        const again = [...panel.el.querySelectorAll("[data-fk]")].find((e) => e.dataset.fk === key);
        if (again && !again.disabled) again.focus({ preventScroll: true });
      }
    };
    function paint() {
      const wb = run.wb;
      count.textContent = wb ? S.leftText(wb, local.workbench.checks) : "";
      const slow = wait.sync(run.busy);
      state.textContent = slow ? "계산 중…" : run.stale ? "입력이 바뀜" : "";
      work.classList.toggle("busy", slow);
      work.setAttribute("aria-busy", String(run.busy)); // 흐림·글은 1초 뒤여도 바쁨 표지는 즉시 — 화면 시험·보조 기기가 끝남을 기다리는 표지
      if (fig3) fig3.handle.update(ctx.region(id)?.result?.selector?.inputs || {}, { matches: [] }); // 입력이 바뀌면 도식이 따라 움직인다
      paintFacets();
      if (fit) fit.paint();
      keepFocus(() => { paintCand(); paintSide(); });
    }
    function paintAll() { paintGroups(); paint(); }

    // ---- 닫기·취소 ----
    async function finalize() {
      await sync.flush();
      const wb = run.wb;
      if (wb && !run.error) {
        const snap = S.snapshotOf(wb, spec, local.workbench, new Date().toISOString().slice(0, 16));
        if (S.needsSnapshot(local.workbench, snap)) {
          local.workbench = { ...local.workbench, snapshot: snap };
          await ctx.edit({ op: "set_selector", region: id, inputs: local.inputs, selection: local.selection, workbench: local.workbench });
        }
      }
    }
    function onClose(reason) {
      if (run.done) return true;
      if (reason === "replace" || reason === "doc") { run.done = true; sync.dispose(); off(); fig3?.handle.destroy(); return true; }
      if (run.closing) return false;
      run.closing = true;
      finalize().catch(() => {}).then(() => { run.done = true; sync.dispose(); off(); fig3?.handle.destroy(); panel.close(reason); });
      return false;
    }
    async function cancel() {
      if (run.closing) return;
      run.closing = true;
      sync.dispose();
      const doc = ctx.region(id)?.view.selector;
      const same = doc && JSON.stringify({ inputs: doc.inputs, selection: doc.selection, workbench: doc.workbench ?? null }) === JSON.stringify(orig);
      if (!same) await ctx.edit({ op: "set_selector", region: id, inputs: orig.inputs, selection: orig.selection, workbench: orig.workbench });
      run.done = true;
      off();
      fig3?.handle.destroy();
      panel.close("cancel");
    }
    const off = ctx.onDocChange(docChanged);

    paintAll();
    panel.focusFirst();
    sync.refetch();
    return panel;
  }

  const api = { openParts, openWorkbench, familiesOf };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbParts = api;
})(typeof window !== "undefined" ? window : globalThis);
