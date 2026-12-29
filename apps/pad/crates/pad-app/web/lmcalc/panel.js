// THK LM 가이드 계산기의 계산 칸(R0762): 배치 그림 · 아는 것 · 결과 세 칸. 요구사항은 OdysseySelector docs/design/lm-calculator-concept.md.
// 화면은 계산하지 않는다 — 창구의 답을 그린다. 판·머리 줄·파일(저장·목록·비교)은 shell.js. 글은 모두 textContent. 고전 스크립트: window.padLmCalc.
(function (root) {
  const G = root.padLmLogic;
  const Dia = root.padLmDiagram;
  const { fmt, fmtS, lifeShort } = root.padLmFiles;
  const LIST_LIMIT = 40;
  const STALE_MS = 150;

  const get = (o, path) => path.split(".").reduce((a, k) => a?.[k], o);
  const set = (o, path, v) => { const keys = path.split("."); const last = keys.pop(); keys.reduce((a, k) => a[k], o)[last] = v; };

  /**
   * ctx: {document, runner(logic.createRunner), state(고쳐 쓴다), choices(받았으면), onChange(key?), onStepEnd?()}.
   * onChange 의 key 가 같게 잇달아 오면 되돌리기 한 단계(칸에 치는 중·끌기), onStepEnd 가 그 단계를 닫는다.
   * 돌려주는 값: {el, apply(error, reply, stale), refresh(), setChoices(c), draw(), destroy()}.
   */
  function mount({ document, runner, state, choices = null, onChange, onStepEnd = () => {} }) {
    const ce = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
    const button = (cls, text, onclick) => { const b = ce("button", cls, text); b.type = "button"; if (onclick) b.addEventListener("click", onclick); return b; };
    const run = { out: null, error: "", choices, sel: state.masses.length ? { kind: "mass", index: 0 } : { kind: "drive", index: 0 }, dir: 0, phase: "steady", all: false, open: new Set(), pendingAt: -1 };
    const view = document.defaultView || root;
    let diagram = null;

    const wrap = ce("div", "lm");
    const colDia = ce("section", "lm-col lm-col-dia");
    const colIn = ce("section", "lm-col lm-col-in");
    const colOut = ce("section", "lm-col lm-col-out");
    colDia.setAttribute("aria-label", "배치");
    colIn.setAttribute("aria-label", "아는 것");
    colOut.setAttribute("aria-label", "결과");
    wrap.append(colDia, colIn, colOut);

    // 답을 0.15초 넘게 기다리면 결과 칸을 흐리게 하고 '완성' 표시를 내린다(lmcalc.css .stale) — 빨리 오면 깜빡이지 않는다.
    let staleTimer = null;
    function waiting(on) {
      if (on) {
        if (staleTimer === null) staleTimer = view.setTimeout(() => colOut.classList.add("stale"), STALE_MS);
        return;
      }
      view.clearTimeout(staleTimer);
      staleTimer = null;
      colOut.classList.remove("stale");
    }
    function ask(opts) {
      waiting(true);
      runner.request(G.toInput(state), opts);
    }

    function apply(error, reply, stale = false) {
      waiting(false);
      if (stale) waiting(true); // 뒤에 물은 것이 남았다
      run.error = "";
      if (error) { run.out = null; run.error = String(error?.message || error); }
      else if (!reply || !Array.isArray(reply.errors)) { run.out = null; run.error = reply?.error?.message || "계산 답을 읽지 못했습니다"; }
      else run.out = reply;
      paintResult();
    }

    /** 상태가 바뀌었다: 알리고(저장), 그림·칸을 맞추고, 다시 묻는다. */
    function changed({ preview = false, key = null } = {}) {
      onChange(key);
      syncInputs();
      diagram.draw();
      ask({ preview });
    }

    // ---- 칸 ----
    const bound = []; // {el, path}
    function input(path, { field = path, label, numeric = true, cls = "" } = {}) {
      const e = ce("input", `wb-in ${numeric ? "lm-num" : ""} ${cls}`.trim());
      e.type = "text";
      if (numeric) e.inputMode = "decimal";
      e.autocomplete = "off";
      e.spellcheck = false;
      e.dataset.field = field;
      e.dataset.dirty = "1"; // Ctrl+Z 는 칸의 글 되돌리기(뒤 문서가 아니라)
      e.dataset.fk = path;
      if (label) e.setAttribute("aria-label", label);
      e.value = get(state, path) ?? "";
      e.addEventListener("input", () => { set(state, path, e.value); changed({ key: path }); });
      e.addEventListener("change", onStepEnd);
      e.addEventListener("blur", onStepEnd);
      bound.push({ el: e, path });
      return e;
    }
    function select(path, options, { field = path, label, onpick } = {}) {
      const e = ce("select", "wb-in");
      for (const [value, text] of options) { const o = ce("option", "", text); o.value = value; e.append(o); }
      e.dataset.field = field;
      e.dataset.fk = path;
      if (label) e.setAttribute("aria-label", label);
      e.value = get(state, path) ?? "";
      e.addEventListener("change", () => { set(state, path, e.value); onpick?.(); changed(); });
      bound.push({ el: e, path });
      return e;
    }
    /** 눌러 고르는 띠. value()·pick(v) */
    function segmented(options, value, pickValue, label, field) {
      const box = ce("div", "lm-seg");
      box.setAttribute("role", "group");
      box.setAttribute("aria-label", label);
      if (field) box.dataset.field = field;
      const paint = () => { for (const b of box.children) b.setAttribute("aria-pressed", String(b.dataset.v === String(value()))); };
      for (const [v, text] of options) {
        const b = button("lm-seg-b", text, () => { pickValue(v); paint(); });
        b.dataset.v = v;
        box.append(b);
      }
      paint();
      box.paint = paint;
      return box;
    }
    const row = (label, control, unit = "") => {
      const e = ce("label", "lm-row");
      e.append(ce("span", "lm-row-l", label), control, ce("span", "lm-row-u", unit));
      return e;
    };
    const section = (title, ...kids) => { const s = ce("div", "lm-sec"); if (title) s.append(ce("h3", "lm-h", title)); s.append(...kids.filter(Boolean)); return s; };

    function syncInputs() {
      for (let i = bound.length - 1; i >= 0; i--) {
        const { el, path } = bound[i];
        if (!el.isConnected) { bound.splice(i, 1); continue; }
        if (el !== document.activeElement) el.value = get(state, path) ?? "";
      }
    }

    // ---- 배치 그림 칸 ----
    const bar = ce("div", "lm-bar");
    const dirSeg = segmented([["0", "갈 때"], ["1", "올 때"]], () => run.dir, (v) => { run.dir = Number(v); diagram.draw(); paintPoints(); }, "하중을 보일 방향");
    const phaseSeg = segmented([["accel", "가속"], ["steady", "등속"], ["decel", "감속"]], () => run.phase, (v) => { run.phase = v; diagram.draw(); }, "하중을 보일 구간");
    bar.append(dirSeg, phaseSeg);
    diagram = Dia.create({
      document,
      get: () => ({ state, sel: run.sel, dir: run.dir, phase: run.phase, table: run.out?.report?.load_table }),
      onSelect: (s) => { run.sel = s; paintPoints(); diagram.draw(); },
      onDrag: (preview) => { changed({ preview, key: "drag" }); if (!preview) onStepEnd(); },
    });
    const chips = ce("div", "lm-points");
    const editor = ce("div", "lm-editor");
    colDia.append(bar, diagram.el, chips, editor);

    const itemName = (kind, i) => (kind === "mass" ? state.masses[i]?.name.trim() || `질량 ${i + 1}` : kind === "force" ? state.forces[i]?.name.trim() || `힘 ${i + 1}` : "구동 위치");
    function choose(kind, index) { run.sel = { kind, index }; paintPoints(); diagram.draw(); }
    function paintPoints() {
      const chip = (kind, i) => {
        const b = button("lm-chip", itemName(kind, i), () => choose(kind, i));
        b.setAttribute("aria-pressed", String(run.sel.kind === kind && run.sel.index === i));
        b.dataset.point = `${kind}:${i}`;
        return b;
      };
      chips.replaceChildren(
        ...state.masses.map((_, i) => chip("mass", i)),
        ...state.forces.map((_, i) => chip("force", i)),
        chip("drive", 0),
        button("wb-btn lm-add", "+ 질량", () => { state.masses.push(G.newMass()); run.sel = { kind: "mass", index: state.masses.length - 1 }; paintPoints(); changed(); }),
        button("wb-btn lm-add", "+ 외력", () => { state.forces.push(G.newForce()); run.sel = { kind: "force", index: state.forces.length - 1 }; paintPoints(); changed(); }),
      );
      paintEditor();
    }
    function paintEditor() {
      const { kind, index } = run.sel;
      const head = ce("div", "lm-ed-head");
      const grid = ce("div", `lm-ed-grid${run.sel.kind === "mass" && state.masses[run.sel.index]?.mode === "mass" ? " four" : ""}`);
      const cell = (label, control, unit) => { const e = ce("label", "lm-cell"); e.append(ce("span", "lm-row-l", unit ? `${label} (${unit})` : label), control); return e; };
      if (kind === "drive") {
        head.append(ce("b", "", "구동 위치"), ce("span", "wb-dim", "비우면 블록 배치 가운데·레일 바닥"));
        grid.append(cell("좌우 y", input("drive.y_mm", { label: "구동 좌우 y" }), "mm"), cell("높이 z", input("drive.z_mm", { label: "구동 높이 z" }), "mm"));
      } else {
        const list = kind === "mass" ? "masses" : "forces";
        const item = state[list][index];
        if (!item) return editor.replaceChildren();
        const f = (key, label) => input(`${list}.${index}.${key}`, { field: `${list}[${index}].${key}`, label });
        const name = input(`${list}.${index}.name`, { field: `${list}[${index}].name`, label: "이름", numeric: false, cls: "lm-name" });
        name.placeholder = itemName(kind, index);
        name.addEventListener("input", () => { const c = chips.querySelector(`[data-point="${kind}:${index}"]`); if (c) c.textContent = itemName(kind, index); });
        const carried = select(`${list}.${index}.carried`, G.CARRIED, { field: `${list}[${index}].carried`, label: "실리는 때" });
        head.append(name, carried);
        if (kind === "mass") {
          head.append(segmented([["mass", "무게"], ["size", "크기+재질"]], () => item.mode, (v) => { item.mode = v; paintEditor(); changed(); }, "질량 넣는 방식"));
        } else {
          head.append(select(`${list}.${index}.phase`, G.FORCE_PHASES, { field: `${list}[${index}].phase`, label: "작용 구간" }));
        }
        head.append(button("wb-btn lm-del", "삭제", () => {
          state[list].splice(index, 1);
          run.sel = state[list].length ? { kind, index: Math.min(index, state[list].length - 1) } : { kind: "drive", index: 0 };
          paintPoints();
          changed();
        }));
        if (kind === "mass" && item.mode === "mass") grid.append(cell("무게", f("mass_kg", "무게"), "kg"));
        if (kind === "force") grid.append(cell("Fx 진행", f("fx_N", "힘 Fx"), "N"), cell("Fy 좌우", f("fy_N", "힘 Fy"), "N"), cell("Fz 위+", f("fz_N", "힘 Fz"), "N"));
        grid.append(cell("앞뒤 x", f("x_mm", "위치 x"), "mm"), cell("좌우 y", f("y_mm", "위치 y"), "mm"), cell("높이 z", f("z_mm", "위치 z"), "mm"));
        if (kind === "mass" && item.mode === "size") {
          ["앞뒤 길이", "좌우 폭", "높이"].forEach((t, k) => grid.append(cell(t, input(`masses.${index}.size.${k}`, { field: `masses[${index}].size_mm`, label: t }), "mm")));
          const mats = [["", "재질 고르기"], ...(run.choices?.materials || []).map((m) => [m.name, `${m.name} · ${fmt(m.density_kg_m3)} kg/m³`]), ["직접", "밀도 직접 입력"]];
          const material = select(`masses.${index}.material`, mats, { field: `masses[${index}].density_kg_m3`, label: "재질", onpick: () => setTimeout(paintEditor) });
          const m = cell("재질", material);
          m.classList.add("wide", "lm-material");
          grid.append(m);
          if (item.material === "직접") grid.append(cell("밀도", f("density", "밀도"), "kg/m³"));
          const computed = ce("div", "lm-cell lm-computed");
          computed.hidden = true;
          grid.append(computed);
        }
      }
      editor.replaceChildren(head, grid);
      markFields();
      paintComputed();
    }
    /** 크기+재질 질량: 엔진이 셈한 무게(result.masses)와 밀도 출처(choices·result). 칸이 없으면 숨긴다. */
    function paintComputed() {
      const box = editor.querySelector(".lm-computed");
      if (!box) return;
      const { index } = run.sel;
      const item = state.masses[index];
      const m = run.out?.masses?.[index];
      box.hidden = !(m?.source === "computed" && typeof m.mass_kg === "number");
      if (!box.hidden) {
        box.replaceChildren(ce("span", "lm-row-l", "셈한 무게"), ce("b", "", `${fmt(m.mass_kg, 3)} kg`));
        box.title = [m.volume_mm3 ? `부피 ${fmt(m.volume_mm3)} mm³` : "", m.density_kg_m3 ? `밀도 ${fmt(m.density_kg_m3)} kg/m³` : ""].filter(Boolean).join(" · ");
      }
      const picked = run.choices?.materials?.find((x) => x.name === item.material);
      const label = editor.querySelector(".lm-material .lm-row-l");
      label.textContent = item.material === "직접" ? "재질 · 밀도 직접 입력" : picked?.source ? `재질 · 밀도 출처: ${picked.source}` : "재질";
      label.title = label.textContent;
    }

    // ---- 아는 것 ----
    const postureSeg = segmented(G.POSTURES, () => state.posture.kind, (v) => { state.posture.kind = v; angleRow.hidden = !v.startsWith("slant"); changed(); }, "장착 자세", "posture.kind");
    const angleRow = row("기울임 각도", input("posture.angle_deg", { label: "기울임 각도" }), "°");
    angleRow.hidden = !state.posture.kind.startsWith("slant");
    const mm = (path, label) => row(label, input(path, { label }), "mm");
    const usagePer = select("usage.per", [["hour", "회/시간"], ["day", "회/일"]], { field: "usage", label: "왕복 횟수 단위" });
    const count = input("usage.count", { field: "usage.cycles_per_hour", label: "왕복 횟수" });
    const usageRow = ce("div", "lm-row");
    usageRow.append(ce("span", "lm-row-l", "왕복"), count, usagePer);
    const decel = input("motion.decel_time_s", { label: "감속 시간" });
    decel.placeholder = "가속과 같게";
    const margin = input("rail.end_margin_mm", { label: "레일 끝 여유" });
    margin.placeholder = "비우면 0";
    const length = input("rail.length_mm", { label: "레일 길이 지정" });
    length.placeholder = "자동";
    const fw = input("fW", { label: "하중계수 fW" });
    const checks = []; // [box, path]
    const check = (path, label, field) => {
      const c = ce("input");
      checks.push([c, path]);
      c.type = "checkbox";
      c.checked = !!get(state, path);
      c.dataset.field = field;
      c.addEventListener("change", () => { set(state, path, c.checked); changed(); });
      const l = ce("label", "lm-check");
      l.append(c, ce("span", "", label));
      return l;
    };
    const seriesBox = ce("div", "lm-series");
    seriesBox.dataset.field = "series_priority";
    function paintSeries() {
      const all = run.choices?.series;
      if (!all) return seriesBox.replaceChildren(ce("span", "wb-dim", run.choices === null ? "계열 목록을 받는 중…" : "팩에서 계열 목록을 받지 못했습니다"));
      const order = state.series_priority;
      seriesBox.replaceChildren(...all.map((s) => {
        const at = order.indexOf(s);
        const b = button("lm-chip", at < 0 ? s : `${at + 1} · ${s}`, () => {
          state.series_priority = at < 0 ? [...order, s] : order.filter((x) => x !== s);
          paintSeries();
          seriesBox.querySelector(`[data-series="${s}"]`)?.focus();
          changed();
        });
        b.dataset.series = s;
        b.setAttribute("aria-pressed", String(at >= 0));
        return b;
      }));
    }
    const machineBox = ce("div", "lm-machine");
    function paintMachine() {
      const list = run.choices?.machines || [];
      const options = [["", "고르지 않음"], ...list.map((m) => [m.name, m.name])];
      if (state.machine && !list.some((m) => m.name === state.machine)) options.push([state.machine, state.machine]);
      const sel = select("machine", options, { label: "기계 종류", onpick: () => setTimeout(paintMachine) });
      const m = list.find((x) => x.name === state.machine);
      const hint = m ? [m.preload ? `표13 예압 ${m.preload}` : "", m.accuracy.length ? `표14 정도 ${m.accuracy.join("·")}` : ""].filter(Boolean).join(" · ") : "";
      machineBox.replaceChildren(sel, ...(hint ? [ce("span", "wb-dim", hint)] : []));
    }
    const fsInfo = ce("div", "lm-fs");
    const fsMin = input("criteria.fS_min", { label: "안전계수 하한" });
    fsMin.placeholder = "자동";
    const reason = input("criteria.fS_reason", { label: "낮추는 사유", numeric: false, cls: "lm-reason" });
    const reasonRow = row("낮추는 사유", reason);
    reasonRow.classList.add("wide");
    function paintCriteria() {
      const s = run.out?.static_safety;
      const kids = [];
      if (s?.auto_selected) kids.push(ce("span", "lm-auto", `자동으로 ${s.fS_min} 선택`));
      kids.push(ce("span", "lm-fs-t", s ? s.text : "가감속 시간을 넣으면 하한이 정해집니다 (A1-64 표10)"));
      fsInfo.replaceChildren(...kids);
      const lowered = s && G.num(state.criteria.fS_min) < s.auto_fS_min;
      const asked = run.out?.errors.some((e) => e.field === "criteria.fS_reason");
      reasonRow.hidden = !(lowered || asked || state.criteria.fS_reason);
      const band = run.out?.fW?.band;
      fw.placeholder = band ? `자동 ${band[1]} (${band[0]}~${band[1]})` : "자동";
    }
    const more = ce("details", "lm-more");
    more.append(ce("summary", "", "레일 길이 지정 · 탭 레일 · 하중계수 · 진동"), row("레일 길이 지정", length, "mm"), check("rail.tapped", "탭 타입 레일(K)", "rail.tapped"), row("하중계수 fW", fw), check("vibration_or_impact", "진동·충격 있음", "vibration_or_impact"));
    more.open = !!(state.rail.length_mm || state.rail.tapped || state.fW || state.vibration_or_impact);
    colIn.append(
      section("장착 자세", postureSeg, angleRow),
      section(`배치 · ${G.LAYOUTS[state.layoutKey].label}`, mm("layout.rail_span_mm", "레일 간격"), mm("layout.block_span_mm", "블록 간격"), row("레일 끝 여유", margin, "mm")),
      section("운전", mm("motion.stroke_mm", "행정"), row("속도", input("motion.speed_m_s", { label: "속도" }), "m/s"), row("가속 시간", input("motion.accel_time_s", { label: "가속 시간" }), "s"), row("감속 시간", decel, "s"), usageRow),
      section("치수 제한", mm("space.max_height_mm", "높이 이하"), mm("space.max_block_width_mm", "블록 폭 이하"), mm("space.max_rail_width_mm", "레일 폭 이하")),
      section("계열 우선순위 (누른 순서)", seriesBox),
      section("기계 종류", machineBox),
      section("판정 기준", fsInfo, row("안전계수 하한", fsMin), reasonRow, row("수명 기준", input("criteria.life_h", { label: "수명 기준" }), "h")),
      more,
    );

    // ---- 오류·빠진 칸 ----
    const fieldEl = (field) => wrap.querySelector(`[data-field="${field}"]`);
    function markFields() {
      for (const e of wrap.querySelectorAll(".bad, .need")) { e.classList.remove("bad", "need"); e.removeAttribute("aria-invalid"); e.removeAttribute("title"); }
      for (const m of run.out?.missing || []) fieldEl(m.field)?.classList.add("need");
      for (const x of run.out?.errors || []) {
        const e = x.field && fieldEl(x.field);
        if (!e) continue;
        e.classList.add("bad");
        e.setAttribute("aria-invalid", "true");
        e.title = x.message;
      }
    }
    function goto(field) {
      const m = /^(masses|forces)\[(\d+)\]/.exec(field);
      if (m) choose(m[1] === "masses" ? "mass" : "force", Number(m[2]));
      else if (field === "masses") { if (!state.masses.length) return chips.querySelector(".lm-add")?.click(); choose("mass", 0); }
      else if (field.startsWith("drive")) choose("drive", 0);
      let e = fieldEl(field);
      if (!e) return;
      if (more.contains(e)) more.open = true;
      if (!e.matches("input,select,button")) e = e.querySelector("button,input,select");
      e?.focus();
      e?.scrollIntoView?.({ block: "nearest" });
    }

    // ---- 결과 ----
    /** 남은 일(order.pending)의 칸으로 — 누를 때마다 다음 것. */
    function gotoPending(out) {
      const todo = out.order.pending;
      const text = todo[(run.pendingAt = (run.pendingAt + 1) % todo.length)];
      const to = (e) => { e?.scrollIntoView?.({ block: "center" }); (e?.matches("button,input,select") ? e : e?.querySelector("button:not(:disabled),input,select"))?.focus({ preventScroll: true }); };
      if (text.startsWith("예압")) return to(colOut.querySelector('[data-grade="preload"]'));
      if (text.startsWith("정도")) return to(colOut.querySelector('[data-grade="accuracy"]'));
      if (text.startsWith("입력 오류")) return goto(out.errors.find((e) => e.field)?.field || "");
      if (text.startsWith("하중 판정") && out.missing[0]) return goto(out.missing[0].field);
      if (text.startsWith("판정 불합격")) {
        const why = out.focus.verdict.reasons.join(" ");
        if (why.includes("레일 길이")) return goto("rail.length_mm");
        const limit = [["높이", "max_height_mm"], ["블록 폭", "max_block_width_mm"], ["레일 폭", "max_rail_width_mm"]].find(([n]) => why.includes(`${n} `) && why.includes("> 제한"));
        if (limit) return goto(`space.${limit[1]}`);
        return to(colOut.querySelector(".lm-cands"));
      }
      return to(colOut.querySelector(".lm-order"));
    }
    function fold(key, summary, ...kids) {
      const d = ce("details", "lm-fold");
      d.dataset.key = key;
      d.open = run.open.has(key);
      d.addEventListener("toggle", () => (d.open ? run.open.add(key) : run.open.delete(key)));
      const s = ce("summary", "", summary);
      s.dataset.fk = `fold:${key}`;
      d.append(s, ...kids);
      return d;
    }
    const list = (items, cls = "lm-list") => { const u = ce("ul", cls); u.append(...items.map((t) => ce("li", "", t))); return u; };
    function commit(fn) { fn(); changed(); paintResult(); }

    function statusPart(out) {
      const kids = [];
      if (run.error) kids.push(ce("p", "lm-error", run.error));
      if (out?.errors.length) {
        const box = ce("div", "lm-errors");
        box.setAttribute("role", "alert");
        for (const e of out.errors) box.append(e.field && fieldEl(e.field) ? button("lm-errbtn", e.message, () => goto(e.field)) : ce("p", "lm-error", e.message));
        kids.push(box);
      }
      if (out?.missing.length) {
        const box = ce("div", "lm-missing");
        box.append(ce("span", "wb-dim", "하중 판정에 더 필요한 것"));
        for (const m of out.missing) {
          const b = button("lm-need", m.label, () => goto(m.field));
          b.dataset.fk = `miss:${m.field}:${m.label}`;
          box.append(b);
        }
        kids.push(box);
      }
      if (out?.warnings.length) {
        const w = out.warnings;
        const box = ce("div", "lm-warns");
        box.append(list(w.slice(0, 2)));
        if (w.length > 2) box.append(fold("warn", `알림 ${w.length - 2}개 더`, list(w.slice(2))));
        kids.push(box);
      }
      return kids;
    }

    function verdictPart(out) {
      const card = ce("div", "lm-verdict");
      const f = out.focus;
      if (!f) {
        card.append(ce("p", "wb-dim", out.stages?.load === null ? "하중 조건이 모자라 추천하지 않습니다. 아래 후보는 치수·배치로만 거른 것입니다." : "쓸 수 있는 추천 형번이 없습니다."));
        return card;
      }
      const v = f.verdict;
      card.dataset.ok = String(v.ok);
      const head = ce("div", "lm-v-head");
      head.append(ce("span", "wb-dim", f.source === "selected" ? "고른 형번" : "추천 형번"), ce("b", "lm-v-model", f.model),
        ce("span", `lm-pill ${v.ok === true ? "ok" : v.ok === false ? "ng" : ""}`, v.ok === null ? "판정 전" : v.text), ce("span", "wb-grow"));
      const pin = f.source === "selected"
        ? button("wb-btn lm-unpin", "추천 따라가기", () => commit(() => G.pick(state, "", "")))
        : button("wb-btn lm-pin", "이 형번으로 고정", () => commit(() => G.pick(state, f.model, f.series)));
      pin.dataset.fk = "pin";
      head.append(pin);
      card.append(head);
      if (v.reasons.length) card.append(list(v.reasons, "lm-list ng"));
      if (v.fS !== null) {
        const nums = ce("div", "lm-v-nums");
        const s = out.static_safety;
        const fs = ce("div", "lm-v-num");
        fs.append(ce("span", "wb-dim", "정적안전계수"), ce("b", "", fmtS(v.fS)), ce("span", "wb-dim", `하한 ${v.fS_min}`));
        if (s?.auto_selected) fs.append(ce("span", "lm-auto", `자동으로 ${s.fS_min} 선택`));
        else if (s?.source === "user_lowered") fs.append(ce("span", "lm-low", `${s.auto_fS_min} 에서 낮춤 · 사유: ${s.reason}`));
        const life = ce("div", "lm-v-num");
        life.append(ce("span", "wb-dim", "수명"), ce("b", "", v.life_over_100k ? "10만 h 넘음" : `${fmt(v.life_h)} h`), ce("span", "wb-dim", v.life_note || (v.life_over_100k ? `${fmt(v.life_h)} h` : "")));
        nums.append(fs, life);
        card.append(nums);
      }
      const o = out.order;
      if (o) {
        const line = ce("div", "lm-v-order");
        line.dataset.complete = String(o.complete);
        line.append(ce("span", "wb-dim", "주문 형번"), ce("span", o.complete ? "lm-code" : "lm-code draft", o.text ?? "만들 수 없음"));
        if (o.sets) line.append(ce("span", "wb-dim", `${o.sets}세트`));
        if (o.complete) line.append(ce("span", "lm-pill ok", "완성"));
        else {
          const b = button("lm-need lm-pending", `남은 일 ${o.pending.length}`, () => gotoPending(out));
          b.title = `${o.pending.join("\n")}\n누를 때마다 다음 일의 칸으로 갑니다`;
          b.dataset.fk = "pending";
          line.append(b);
        }
        card.append(line);
      }
      return card;
    }

    function otherSeries(out) {
      const title = `고르지 않은 다른 계열 ${fmt(out.other_series_count)}개`;
      if (!out.other_series?.length) return ce("p", "wb-dim", title);
      const u = ce("ul", "lm-others");
      for (const o of out.other_series) {
        const b = button("lm-chip", `${o.series} · ${fmt(o.count)}개 · 가장 작은 ${o.first_model} (높이 ${o.min_height_mm})`, () => {
          state.series_priority = [...state.series_priority, o.series];
          paintSeries();
          commit(() => {});
        });
        b.dataset.fk = `other:${o.series}`;
        b.title = "누르면 우선순위 끝에 더합니다";
        const li = ce("li");
        li.append(b);
        u.append(li);
      }
      return fold("others", title, u);
    }

    function candidatesPart(out) {
      const box = section(null);
      box.classList.add("lm-cands");
      const s = out.stages;
      if (!s) return box;
      const head = ce("div", "lm-cands-head");
      head.append(ce("h3", "lm-h", `후보 ${fmt(out.candidates.length)}개`));
      const steps = [["전체", s.total], ["배치", s.layout], ["하중", s.load], ["치수", s.size], ["계열", s.series]];
      head.append(ce("span", "wb-dim lm-stages", steps.map(([n, v]) => `${n} ${v === null ? "–" : fmt(v)}`).join(" → ")));
      box.append(head);
      if (out.other_series_count) box.append(otherSeries(out));
      if (!out.candidates.length) box.append(ce("p", "wb-empty", "조건에 맞는 형번이 없습니다. 아래 '빠진 까닭'을 보세요."));
      else {
        const scroll = ce("div", "lm-table-box");
        const t = ce("table", "wb-table lm-table");
        const tr = ce("tr");
        for (const [h, cls] of [["형번"], ["높이×폭", "wb-num"], ["안전계수", "wb-num"], ["수명", "wb-num"], ["레일 토막", "wb-num"], ["등급 모자람", "lm-short-col"]]) tr.append(ce("th", cls || "", h));
        const thead = ce("thead");
        thead.append(tr);
        const body = ce("tbody");
        const focus = out.focus;
        const shown = run.all ? out.candidates : out.candidates.slice(0, LIST_LIMIT);
        for (const c of shown) {
          const line = ce("tr");
          const on = focus && focus.series === c.series && focus.model === c.model;
          if (on) line.className = "on";
          const b = button("lm-model", c.model, () => commit(() => G.pick(state, c.model, c.series)));
          b.dataset.fk = `model:${c.series}:${c.model}`;
          if (on) b.setAttribute("aria-current", "true");
          const first = ce("td");
          first.append(b);
          if (out.recommended && out.recommended.series === c.series && out.recommended.model === c.model) first.append(ce("span", "lm-rec", "추천"));
          const short = c.grade_shortfall.join(" · ");
          if (short) first.append(ce("span", "lm-short lm-short-under", `등급 모자람: ${short}`)); // 좁은 표는 열 대신 형번 밑에(lmcalc.css)
          line.addEventListener("click", (e) => { if (!e.target.closest("button")) b.click(); });
          line.append(first, ce("td", "wb-num", `${c.height_mm}×${c.block_width_mm}`), ce("td", "wb-num", c.fS === null ? "–" : fmtS(c.fS)), ce("td", "wb-num", lifeShort(c)),
            ce("td", "wb-num", c.one_piece_unsure ? "확인 필요" : c.joinable && c.rail_pieces !== null ? String(c.rail_pieces) : "–"), ce("td", "lm-short lm-short-col", short));
          body.append(line);
        }
        t.append(thead, body);
        scroll.append(t);
        box.append(scroll);
        if (out.candidates.length > shown.length) box.append(button("wb-btn lm-all", `모두 보기 (${fmt(out.candidates.length)}개)`, () => { run.all = true; paintResult(); }));
      }
      if (out.rejected.length) {
        const groups = [["layout", "배치에서 빠짐"], ["load", "하중에서 빠짐"], ["size", "치수에서 빠짐"]];
        const inner = groups.map(([stage, title]) => {
          const items = out.rejected.filter((r) => r.stage === stage);
          if (!items.length) return null;
          const kids = [list(items.slice(0, 60).map((r) => `${r.model} — ${r.reasons.join(" / ")}`))];
          if (items.length > 60) kids.push(ce("p", "wb-dim", `앞의 60개만 보입니다(모두 ${fmt(items.length)}개).`));
          return fold(`rej-${stage}`, `${title} ${fmt(items.length)}개`, ...kids);
        }).filter(Boolean);
        box.append(fold("rejected", `빠진 까닭 (${fmt(out.rejected.length)}개)`, ...inner));
      }
      return box;
    }

    /** 예압·정도 칸의 안내: 확정 전 / 추천대로 확정 / 추천과 다르게 확정. */
    function gradeNote(recommended, chosen) {
      if (!chosen) return recommended ? `추천 ${recommended} (점선 테두리). 눌러서 확정합니다.` : "추천할 근거가 없습니다.";
      if (!recommended || chosen === recommended) return `${recommended ? "추천 등급으로 " : ""}확정했습니다. 다시 누르면 확정을 풉니다.`;
      return `추천은 ${recommended}입니다(점선 테두리). ${chosen}${/(보통|0)$/.test(chosen) ? "으로" : "로"} 확정했습니다.`;
    }

    function gradePart(out, key, label) {
      const g = out[key];
      const box = ce("div", "lm-grade");
      box.dataset.grade = key;
      const scale = key === "preload" ? ["보통", "C1", "C0", "CN1", "CN2"] : ["보통", "H", "P", "SP", "UP"];
      const confirmed = g.chosen_source === "user" && g.chosen;
      const head = ce("div", "lm-grade-head");
      const seg = ce("div", "lm-seg");
      seg.setAttribute("role", "group");
      seg.setAttribute("aria-label", `${label} 확정`);
      seg.dataset.field = `selected.${key}`;
      for (const name of scale) {
        const blocked = g.blocked.find((x) => x.grade === name);
        if (!g.available?.includes(name) && !blocked) continue;
        const b = button(`lm-seg-b${g.recommended === name ? " rec" : ""}`, name, () => commit(() => {
          const f = out.focus;
          const off = state.selected[key] === name;
          G.pick(state, f.model, f.series);
          state.selected[key] = off ? "" : name;
          if (off) state.selected[`${key}_reason`] = "";
        }));
        b.dataset.fk = `${key}:${name}`;
        b.setAttribute("aria-pressed", String(!!confirmed && g.chosen === name));
        if (blocked) { b.disabled = true; b.title = blocked.reason; }
        seg.append(b);
      }
      head.append(ce("span", "lm-grade-l", label), seg, ce("span", confirmed ? "lm-pill ok" : "lm-pill warn", confirmed ? `${g.chosen} 확정` : "확정 전"));
      box.append(head);
      box.append(ce("p", "lm-note", gradeNote(g.recommended, confirmed ? g.chosen : null)));
      box.append(list(g.reasons, "lm-list wb-dim"));
      const reasons = new Map();
      for (const b of g.blocked) reasons.set(b.reason, [...(reasons.get(b.reason) || []), b.grade]);
      if (reasons.size) box.append(list([...reasons].map(([why, names]) => `${names.join("·")} 고를 수 없음 — ${why}`), "lm-list wb-dim"));
      if (g.confirm.length) box.append(ce("p", "lm-warn", `${g.confirm.join("·")}: 삼익THK에 확인`));
      if (confirmed && g.recommended && g.chosen !== g.recommended) {
        const r = ce("input", "wb-in lm-reason");
        r.type = "text";
        r.value = state.selected[`${key}_reason`];
        r.placeholder = "추천과 다르게 고른 사유";
        r.setAttribute("aria-label", `${label} 사유`);
        r.dataset.fk = `${key}-reason`;
        r.dataset.dirty = "1";
        r.addEventListener("input", () => { state.selected[`${key}_reason`] = r.value; onChange(`selected.${key}_reason`); });
        r.addEventListener("change", () => { onStepEnd(); changed(); });
        box.append(r);
      }
      return box;
    }

    function railPart(out) {
      const r = out.rail;
      const box = section("레일 길이");
      if (!r) { box.append(ce("p", "wb-dim", "행정·블록 간격을 넣으면 셈합니다.")); return box; }
      const p = r.parts;
      box.append(ce("p", "lm-rail-sum", `행정 ${fmt(p.stroke_mm, 1)} + 블록 간격 ${fmt(p.block_span_mm, 1)} + 블록 길이 ${fmt(p.block_length_mm, 1)} + 여유 ${fmt(p.end_margin_mm, 1)}×2 = ${fmt(r.required_mm, 1)} mm`));
      const res = ce("p", "lm-rail-res");
      res.append(ce("b", "", `${fmt(r.length_mm, 12)} mm`), ce("span", r.short || r.kind === "connected" ? "lm-warn" : "wb-dim", r.short ? "필요한 길이보다 짧음" : r.kind_text), ce("span", "wb-dim", `최대 ${fmt(r.max_length_mm)} mm · ${r.page}`));
      box.append(res);
      if (p.end_margin_blank) box.append(ce("p", "lm-warn", "레일 끝 여유가 비어 있어 0 으로 셈했습니다."));
      return box;
    }

    function orderPart(out) {
      const o = out.order;
      const box = section("주문 형번");
      box.classList.add("lm-order");
      if (!o) return box;
      box.dataset.complete = String(o.complete);
      box.append(ce("span", o.complete ? "lm-pill ok" : "lm-pill warn", o.complete ? "완성" : "아직 주문할 수 없음"));
      box.append(ce("p", o.complete ? "lm-code" : "lm-code draft", o.text ?? "만들 수 없습니다"));
      if (o.sets) box.append(ce("p", "wb-dim", `${o.sets}세트가 필요합니다.`));
      if (o.pending.length) box.append(ce("p", "lm-sub", "남은 일"), list(o.pending, "lm-list pending"));
      if (o.confirm.length) box.append(ce("p", "lm-sub", "확인"), list(o.confirm, "lm-list confirm"));
      return box;
    }

    function loadsPart(out) {
      const rows = out.report?.load_table;
      if (!rows?.length) return null;
      const cols = [["radial_N", "레이디얼"], ["reverse_radial_N", "역레이디얼"], ["transverse_N", "횡"]];
      const max = Object.fromEntries(cols.map(([k]) => [k, Math.max(...rows.map((r) => r[k]))]));
      const top = rows.flatMap((r) => cols.map(([k, n]) => ({ r, n, v: r[k] }))).reduce((a, b) => (b.v > a.v ? b : a));
      const t = ce("table", "wb-table lm-loads");
      const tr = ce("tr");
      tr.append(ce("th", "", "구간"), ce("th", "", "블록"), ...cols.map(([, n]) => ce("th", "wb-num", `${n} (N)`)));
      const thead = ce("thead");
      thead.append(tr);
      const body = ce("tbody");
      for (const r of rows) {
        const line = ce("tr");
        line.append(ce("td", "", r.phase_label), ce("td", "", r.block), ...cols.map(([k]) => ce("td", `wb-num${r[k] > 0 && r[k] >= max[k] - 1e-9 ? " peak" : ""}`, fmt(r[k], 1))));
        body.append(line);
      }
      t.append(thead, body);
      const scroll = ce("div", "wb-scroll");
      scroll.append(t);
      return fold("loads", `블록·구간별 하중 — 가장 큰 값 ${fmt(top.v, 1)} N (${top.r.block} ${top.r.phase_label} ${top.n})`, scroll);
    }

    function paintResult() {
      const out = run.out;
      const active = colOut.contains(document.activeElement) ? document.activeElement.dataset.fk : null;
      const scroll = colOut.querySelector(".lm-table-box")?.scrollTop || 0;
      paintCriteria();
      markFields();
      paintComputed();
      const kids = statusPart(out);
      if (out && out.stages) {
        kids.push(verdictPart(out), candidatesPart(out));
        if (out.focus && out.preload) {
          if (out.preload.page) kids.push(section("예압 · 정도", gradePart(out, "preload", "예압"), gradePart(out, "accuracy", "정도")));
          kids.push(railPart(out), orderPart(out));
          const loads = loadsPart(out);
          if (loads) kids.push(loads);
        }
      }
      colOut.replaceChildren(...kids.filter(Boolean));
      const box = colOut.querySelector(".lm-table-box");
      if (box) box.scrollTop = scroll;
      if (active) [...colOut.querySelectorAll("[data-fk]")].find((e) => e.dataset.fk === active)?.focus({ preventScroll: true });
      diagram.draw();
    }

    /** 되돌리기·다시 실행 뒤: 상태에서 칸(초점이 있는 칸도)·고르기·그림을 다시 칠하고 다시 묻는다. */
    function refresh() {
      const list = run.sel.kind === "mass" ? state.masses : run.sel.kind === "force" ? state.forces : null;
      if (list && !list[run.sel.index]) run.sel = list.length ? { kind: run.sel.kind, index: list.length - 1 } : { kind: "drive", index: 0 };
      postureSeg.paint();
      angleRow.hidden = !state.posture.kind.startsWith("slant");
      for (const [box, path] of checks) box.checked = !!get(state, path);
      paintSeries();
      paintMachine();
      paintPoints();
      syncInputs(); // 떨어져 나간 칸을 버린다
      for (const { el, path } of bound) {
        el.value = get(state, path) ?? "";
        if (el.tagName === "INPUT") el.dataset.base = el.value;
        delete el.dataset.undone;
      }
      ask();
      paintResult();
    }

    paintSeries();
    paintMachine();
    paintPoints();
    paintCriteria();
    ask();
    view.requestAnimationFrame?.(() => diagram.draw());
    return {
      el: wrap,
      apply,
      refresh,
      setChoices(c) { run.choices = c; paintSeries(); paintMachine(); paintEditor(); },
      draw: () => diagram.draw(),
      destroy: () => { waiting(false); diagram.destroy(); },
    };
  }

  root.padLmCalc = { mount };
})(typeof window !== "undefined" ? window : globalThis);
