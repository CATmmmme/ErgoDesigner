// LM 가이드 계산 요약 영역 `lmcalc`(R0762): 계산기(lmcalc/)에서 문서에 넣은 한 건. 정적 영역 — 계산에 들지 않는다(Rust `pad-core regions/lmcalc.rs`).
// 저장 모양: 영역 객체에 평평한 키 `{v, title, calc_id, input, summary, report, pack_version, saved_at}` — 화면에는 `row.view.spec` 으로 온다. 만드는 곳은 buildSpec 하나(app.js 의 insertToDoc·updateInDoc 이 부른다).
// 화면: 간추린 카드 한 장, 누르면 계산기를 그 입력으로 다시 연다. 인쇄: A4 계산서(첫 장 요약 · 다음 장부터 블록·구간별 하중 표와 값을 넣은 계산 과정)를 **여러 덩어리**로 낸다(print.js 가 덩어리마다 쪽을 나눈다).
// 값은 모두 팩(lm_calc)의 답을 옮긴 것이고 여기서 다시 셈하지 않는다. 계산 파일·팩이 없어도 문서만으로 그려진다. 글은 모두 textContent.
(function (root) {
  "use strict";
  let host = null; // {open(regionId, from)}
  const states = new WeakMap();

  const el = (doc, tag, cls, text) => {
    const n = doc.createElement(tag);
    if (cls) n.className = cls;
    if (text !== undefined) n.textContent = text;
    return n;
  };
  const obj = (v) => (v && typeof v === "object" && !Array.isArray(v) ? v : {});
  const objs = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === "object" && !Array.isArray(x)) : []);
  const strs = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === "string") : []);
  const str = (v) => (typeof v === "string" ? v : typeof v === "number" && Number.isFinite(v) ? String(v) : "");
  const isNum = (v) => typeof v === "number" && Number.isFinite(v);
  const fmt = (v, k = 0) => (isNum(v) ? v.toLocaleString("ko-KR", { maximumFractionDigits: k }) : "–");
  const fmtS = (v) => fmt(v, v < 20 ? 2 : 1); // 승인된 계산서 초안처럼 138.9

  // ---- 창구 답 → 저장할 요약 ----
  function summarize(result) {
    const focus = result.focus;
    const v = obj(focus.verdict);
    const fs = obj(result.static_safety);
    const report = obj(obj(result.report).summary);
    const checks = objs(v.checks);
    const required = isNum(report.required_life_h) ? report.required_life_h : null;
    const grade = (key) => {
      const g = obj(result[key]);
      return { grade: str(g.chosen) || str(g.recommended), confirmed: g.chosen_source === "user" && !!g.chosen, recommended: str(g.recommended), reason: str(g.user_reason), reasons: strs(g.reasons), confirm: strs(g.confirm), page: str(g.page) };
    };
    const c = objs(result.candidates).find((x) => x.series === focus.series && x.model === focus.model);
    const order = obj(result.order);
    const modelPage = str(objs(order.tokens).find((t) => t.slot === "model")?.page);
    const rail = obj(result.rail);
    return {
      model: str(focus.model),
      series: str(focus.series),
      ok: typeof v.ok === "boolean" ? v.ok : null,
      verdict: str(v.text),
      reasons: strs(v.reasons),
      fs: { value: v.fS ?? null, min: v.fS_min ?? null, ok: checks.length ? checks.every((x) => x.fS_ok === true) : null, auto: fs.auto_selected === true, auto_min: fs.auto_fS_min ?? null, source: str(fs.source), reason: str(fs.reason), text: str(fs.text), page: str(fs.page) },
      life: { h: v.life_h ?? null, over_100k: v.life_over_100k === true, note: str(v.life_note), required_h: required, ok: required === null || !isNum(v.life_h) ? null : v.life_h >= required },
      preload: grade("preload"),
      accuracy: grade("accuracy"),
      rail: result.rail ? { length_mm: rail.length_mm ?? null, required_mm: rail.required_mm ?? null, max_length_mm: rail.max_length_mm ?? null, kind_text: str(rail.kind_text), short: rail.short === true, page: str(rail.page) } : null,
      order: { text: str(order.text), sets: order.sets ?? null, complete: order.complete === true, pending: strs(order.pending), confirm: strs(order.confirm) },
      spec: c ? { height_mm: c.height_mm, block_width_mm: c.block_width_mm, block_length_mm: c.block_length_mm, rail_width_mm: c.rail_width_mm, C_N: c.C_N, C0_N: c.C0_N, page: modelPage } : null,
      masses: objs(result.masses).map((m) => ({ mass_kg: m.mass_kg ?? null, source: str(m.source) })),
      warnings: strs(result.warnings),
    };
  }

  /**
   * 문서에 넣을 영역 `spec`. payload = {title, calcId, input, result, packVersion, savedAt} — `result` 는 `input` 을 보낸 `selector_preview` 의 `result` 그대로.
   * 돌려주는 값 {spec} 또는 {error}(형번이 정해지지 않았거나 입력 오류가 남았으면 넣지 않는다).
   */
  function buildSpec({ title = "", calcId = "", input, result, packVersion = "", savedAt = "" } = {}) {
    if (!input || typeof input !== "object" || !result || typeof result !== "object") return { error: "넣을 계산 결과가 없습니다" };
    if (result.ok === false && result.error) return { error: `계산하지 못해 넣지 않았습니다: ${str(result.error?.message) || "까닭을 알 수 없음"}` };
    if (objs(result.errors).length) return { error: "입력 오류를 고친 뒤 넣으세요" };
    if (!result.focus || !result.focus.model || !result.report) return { error: "형번이 정해지지 않아 넣을 것이 없습니다" };
    return {
      spec: {
        v: 1,
        title: String(title ?? "").trim().slice(0, 100),
        calc_id: str(calcId),
        input: JSON.parse(JSON.stringify(input)),
        summary: summarize(result),
        report: JSON.parse(JSON.stringify(result.report)),
        pack_version: str(packVersion),
        saved_at: str(savedAt),
      },
    };
  }

  /** 계산기를 열 때 넘기는 연결 정보 — 화면이 계산 파일의 내용과 견줘 어느 것을 열지 물을 수 있게. */
  function linkInfo(regionId, spec) {
    const s = obj(spec);
    return { regionId, calcId: str(s.calc_id), title: str(s.title), input: obj(s.input), summary: obj(s.summary), savedAt: str(s.saved_at) };
  }

  // ---- 화면·인쇄가 같이 쓰는 글 ----
  const titleOf = (spec) => str(spec.title) || "LM 가이드 선정";
  const lifeText = (life) => (life.over_100k ? "10만 시간 넘음" : isNum(life.h) ? `${fmt(life.h)}시간` : "–");
  const gradeState = (g) => (g.confirmed ? "확정" : "추천값 · 확정 전");
  /** 안전계수 하한 말: 자동 선택이면 그렇게, 낮췄으면 사유까지. */
  function fsRule(fs) {
    if (fs.auto) return `${fmt(fs.min, 2)} 이상 · 자동으로 ${fmt(fs.min, 2)} 선택`;
    if (fs.source === "user_lowered") return `${fmt(fs.min, 2)} 이상 · ${fmt(fs.auto_min, 2)}에서 낮춤, 사유: ${str(fs.reason)}`;
    return `${fmt(fs.min, 2)} 이상`;
  }
  const passText = (ok) => (ok === true ? "합격" : ok === false ? "불합격" : "판정 안 함");

  // ---- 화면 카드 ----
  function card(doc, spec, open) {
    const s = obj(spec.summary);
    const box = el(doc, "div", "lmdoc");
    const head = el(doc, "div", "lmdoc-head");
    head.append(el(doc, "span", "chip", "LM 가이드"), el(doc, "b", "lmdoc-title", titleOf(spec)));
    const button = el(doc, "button", "lmdoc-open", "계산기로 열기");
    button.type = "button";
    button.disabled = !open;
    if (open) button.addEventListener("click", (e) => { e.stopPropagation?.(); open(button); });
    head.append(button);
    box.append(head);
    if (!s.model) {
      box.append(el(doc, "p", "lmdoc-note", "읽을 수 없는 LM 계산 요약입니다(문서의 내용은 그대로 보존합니다)."));
      return box;
    }
    const fs = obj(s.fs), life = obj(s.life), order = obj(s.order), rail = s.rail ? obj(s.rail) : null;
    const main = el(doc, "div", "lmdoc-main");
    main.append(el(doc, "b", "lmdoc-model", str(s.model)), el(doc, "span", `lmdoc-pill ${s.ok === true ? "ok" : s.ok === false ? "ng" : "warn"}`, str(s.verdict) || "판정 전"));
    box.append(main);
    if (strs(s.reasons).length) box.append(el(doc, "p", "lmdoc-ng", strs(s.reasons).join(" / ")));
    const grid = el(doc, "dl", "lmdoc-grid");
    const warnings = strs(s.warnings);
    const item = (label, value, extra, cls = "") => {
      const d = el(doc, "div", "lmdoc-item");
      d.append(el(doc, "dt", "", label), el(doc, "dd", cls, value));
      if (extra) d.append(el(doc, "dd", "lmdoc-sub", extra));
      grid.append(d);
    };
    item("정적안전계수", isNum(fs.value) ? fmtS(fs.value) : "–", fsRule(fs));
    item("수명", lifeText(life), isNum(life.required_h) ? `${fmt(life.required_h)}시간 이상 · ${passText(life.ok)}` : "기준 없음");
    for (const [key, label] of [["preload", "예압"], ["accuracy", "정도 등급"]]) {
      const g = obj(s[key]);
      if (g.grade) item(label, g.grade, `${gradeState(g)}${strs(g.confirm).length ? " · 삼익THK에 확인" : ""}`, g.confirmed ? "" : "lmdoc-draft");
    }
    if (rail && isNum(rail.length_mm)) item("레일 길이", `${entered(rail.length_mm)} mm`, rail.short ? "필요한 길이보다 짧음" : str(rail.kind_text));
    box.append(grid);
    const line = el(doc, "div", "lmdoc-order");
    line.append(el(doc, "span", "lmdoc-label", "주문 형번"), el(doc, "span", order.complete ? "lmdoc-code" : "lmdoc-code lmdoc-draft", str(order.text) || "만들 수 없음"));
    if (order.sets) line.append(el(doc, "span", "lmdoc-label", `${order.sets}세트`));
    line.append(el(doc, "span", `lmdoc-pill ${order.complete ? "ok" : "warn"}`, order.complete ? "완성" : "미완성"));
    box.append(line);
    if (warnings.length) {
      const d = el(doc, "details", "lmdoc-warn");
      const list = el(doc, "ul", "lmdoc-todo");
      for (const w of warnings) list.append(el(doc, "li", "", w));
      d.append(el(doc, "summary", "", `주의 ${warnings.length}`), list);
      d.addEventListener("click", (e) => e.stopPropagation?.()); // 펼치기는 계산기를 열지 않는다
      box.append(d);
    }
    const todo = [...strs(order.pending), ...strs(order.confirm).map((t) => `확인: ${t}`)];
    if (todo.length) {
      const ul = el(doc, "ul", "lmdoc-todo");
      for (const t of todo) ul.append(el(doc, "li", "", t));
      box.append(ul);
    }
    const stamp = [str(spec.saved_at) ? `문서에 넣은 때 ${str(spec.saved_at)}` : "", str(spec.pack_version) ? `팩 ${str(spec.pack_version)}` : ""].filter(Boolean).join(" · ");
    if (stamp) box.append(el(doc, "div", "lmdoc-note", stamp));
    return box;
  }

  function paint(row, s) {
    const spec = obj(row.view.spec);
    s.sig = JSON.stringify(spec);
    s.box.replaceChildren(card(s.doc, spec, host ? (from) => host.open(row.view.id, from) : null));
  }
  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep";
    row.out.hidden = true;
    const s = { doc, sig: "", box: el(doc, "div", "lmdoc-box") };
    states.set(row, s);
    // 카드 아무 데나 눌러도 다시 연다(글을 긁어 고르는 중이면 두고). 키보드·화면 낭독기는 [계산기로 열기] 단추.
    s.box.addEventListener("click", () => {
      if (!host || str(doc.defaultView?.getSelection?.()?.toString())) return;
      host.open(row.view.id, row.body);
    });
    row.body.append(s.box);
    paint(row, s);
  }
  function update(row) {
    const s = states.get(row);
    if (s && JSON.stringify(obj(row.view.spec)) !== s.sig) paint(row, s);
  }

  // ---- A4 계산서 ----
  /** 넣은 값은 넣은 그대로(반올림하지 않는다). -0 은 0. */
  const entered = (v) => (isNum(v) ? (v === 0 ? 0 : v).toLocaleString("ko-KR", { maximumFractionDigits: 20 }) : str(v) || "0");
  const NO_DRIVE = "비움(가운데·레일 바닥)";
  const CARRIED = { both: "갈 때·올 때", go: "갈 때", back: "올 때" };
  const PHASES = { all: "", accel: "가속", steady: "등속", decel: "감속" };
  /** 놓인 것 표를 나누는 줄 수 — 한 덩어리가 한 쪽을 넘지 않게. */
  const ROWS_PER_PART = 12;
  /** 조건 값을 한 줄에 둘씩 놓는 글자 수 한계. */
  const SHORT_VALUE = 22;
  /** 조건 표·긴 식을 나누는 크기 — 덩어리 하나가 한 쪽(A4 약 5천 자)을 넘지 않게. */
  const KV_PER_PART = 30;
  const STEP_CHARS = 1600;

  function table(doc, cls, head, rows) {
    const t = el(doc, "table", cls);
    const thead = el(doc, "thead");
    const tr = el(doc, "tr");
    for (const h of head) tr.append(el(doc, "th", "", h));
    thead.append(tr);
    const body = el(doc, "tbody");
    for (const cells of rows) {
      const line = el(doc, "tr");
      for (const c of cells) line.append(typeof c === "object" ? el(doc, "td", c.cls, c.text) : el(doc, "td", "", c));
      body.append(line);
    }
    t.append(thead, body);
    return t;
  }

  /** 조건 값 표(창구의 conditions)와 놓인 것 표(입력). 조건 가운데 '자세' 와 '구동 위치' 사이의 놓인 것 줄은 표로 따로 그린다 — 개수가 안 맞으면 전부 글 표로 둔다. */
  function conditionParts(spec) {
    const input = obj(spec.input);
    const masses = objs(input.masses), forces = objs(input.forces);
    const weights = objs(obj(spec.summary).masses);
    const all = objs(obj(obj(spec.report).summary).conditions);
    const from = all.findIndex((c) => c.label === "자세") + 1;
    const to = all.findLastIndex((c) => c.label === "구동 위치");
    const split = from > 0 && to >= from && to - from === masses.length + forces.length;
    const rest = split ? all.filter((_, i) => i < from || i > to) : all;
    const noDrive = !["y_mm", "z_mm"].some((k) => isNum(obj(input.drive)[k]) || str(obj(input.drive)[k]));
    const kv = rest.map((c) => [str(c.label), c.label === "구동 위치" && noDrive ? NO_DRIVE : str(c.value)]);
    if (!split) return { kv, items: [] };
    const items = [
      ...masses.map((m, i) => {
        const kg = isNum(m.mass_kg) ? m.mass_kg : weights[i]?.mass_kg;
        const by = Array.isArray(m.size_mm) ? ` (${m.size_mm.join("×")} mm, ${m.material ? str(m.material) : `밀도 ${str(m.density_kg_m3)} kg/m³`})` : "";
        // 넣은 무게는 그대로, 크기에서 셈한 무게만 3자리
        return [`${str(m.name) || `질량 ${i + 1}`}${by}`, isNum(m.mass_kg) ? `${entered(m.mass_kg)} kg` : isNum(kg) ? `${fmt(kg, 3)} kg` : "–", entered(m.x_mm), entered(m.y_mm), entered(m.z_mm), CARRIED[m.carried] || CARRIED.both];
      }),
      ...forces.map((f, i) => [str(f.name) || `힘 ${i + 1}`, `F (${entered(f.fx_N)}, ${entered(f.fy_N)}, ${entered(f.fz_N)}) N`, entered(f.x_mm), entered(f.y_mm), entered(f.z_mm), [CARRIED[f.carried] || CARRIED.both, PHASES[f.phase] || ""].filter(Boolean).join(" · ")]),
    ];
    const d = obj(input.drive);
    items.push(noDrive ? ["구동 위치", NO_DRIVE, "", "", "", ""] : ["구동 위치", "", "", entered(d.y_mm), entered(d.z_mm), ""]);
    return { kv, items };
  }

  /** 조건 값 표: 짧은 값은 한 줄에 둘씩(요약이 한 장에 담기게), 긴 값은 한 줄 전체. 순서는 창구 그대로. */
  function pairs(doc, list) {
    const t = el(doc, "table", "lmsheet-cond");
    let half = null;
    const row = (k, v, wide) => {
      const tr = el(doc, "tr");
      const value = el(doc, "td", "", v);
      if (wide) value.setAttribute("colspan", "3");
      tr.append(el(doc, "td", "lmsheet-k", k), value);
      t.append(tr);
      return tr;
    };
    for (const [k, v] of list) {
      if (v.length > SHORT_VALUE) {
        if (half) half.lastChild?.setAttribute("colspan", "3");
        half = null;
        row(k, v, true);
      } else if (half) {
        half.append(el(doc, "td", "lmsheet-k", k), el(doc, "td", "", v));
        half = null;
      } else half = row(k, v, false);
    }
    if (half) half.lastChild?.setAttribute("colspan", "3");
    return t;
  }

  /** 블록×구간 등가하중 표. key = PE_radial_N | PE_reverse_radial_N. means(창구 report.block_means)가 있으면 그 방향의 '평균' 열을 붙인다(옛 자료면 열이 없다). */
  function loadTable(doc, rows, key, means) {
    const phases = [...new Set(rows.map((r) => str(r.phase_label)))];
    const blocks = [...new Set(rows.map((r) => str(r.block)))];
    const max = Math.max(...rows.map((r) => (isNum(r[key]) ? r[key] : 0)));
    const at = new Map(rows.map((r) => [`${str(r.block)}\n${str(r.phase_label)}`, r[key]]));
    const direction = key === "PE_radial_N" ? "radial" : "reverse_radial";
    const mean = new Map(means.filter((m) => m.direction === direction).map((m) => [str(m.block), m.mean_N]));
    const top = Math.max(0, ...[...mean.values()].filter(isNum));
    const cell = (v, peak) => ({ cls: isNum(v) && v > 0 && v >= peak - 1e-9 ? "lmsheet-peak" : "", text: fmt(v, 1) });
    // 그 방향 하중이 구간마다 0 인 블록은 창구가 평균 줄을 내지 않는다
    const meanOf = (b) => mean.get(b) ?? (phases.every((p) => at.get(`${b}\n${p}`) === 0) ? 0 : null);
    return table(doc, "lmsheet-loads", ["블록", ...phases, ...(means.length ? ["평균"] : [])],
      blocks.map((b) => [b, ...phases.map((p) => cell(at.get(`${b}\n${p}`), max)), ...(means.length ? [cell(meanOf(b), top)] : [])]));
  }

  /** 계산 결과 글 앞의 수를 어림해 보인다: 유효숫자 6자리(10만 이상은 정수), 1천 이상은 자리표. 문서에 든 자료는 그대로. */
  function roundText(v) {
    return str(v).replace(/^-?\d+(?:\.\d+)?(?![\d,.])/, (m) => {
      const n = Number(m);
      return (Math.abs(n) >= 1e5 ? Math.round(n) : Number(n.toPrecision(6))).toLocaleString("ko-KR", { maximumFractionDigits: 12 });
    });
  }

  /** 식과 값 대입의 조판: * → ×, / → ÷, ^ 뒤 지수 → 위 첨자. 숫자는 그대로 둔다(다시 셈할 수 있게). */
  function expression(doc, text) {
    const box = el(doc, "span", "lmsheet-expr");
    str(text).split(/\^(\([^()]*\)|-?[\w.]+)/).forEach((piece, i) => {
      if (!piece) return;
      box.append(i % 2 ? el(doc, "sup", "", piece.replace(/^\((.*)\)$/, "$1")) : el(doc, "span", "", piece.replaceAll("*", "×").replaceAll("/", "÷")));
    });
    return box;
  }

  /** 덩어리 하나는 쪽에서 쪼개지 않으므로 긴 식은 ' + ' 자리에서 STEP_CHARS 안쪽 토막으로 나눈다. */
  function slices(text) {
    const out = [""];
    for (const [i, term] of text.split(" + ").entries()) {
      const piece = i ? ` + ${term}` : term;
      if (out.at(-1) && out.at(-1).length + piece.length > STEP_CHARS) out.push("");
      let rest = piece;
      while (out.at(-1).length + rest.length > STEP_CHARS) { const room = STEP_CHARS - out.at(-1).length; out[out.length - 1] += rest.slice(0, room); rest = rest.slice(room); out.push(""); }
      out[out.length - 1] += rest;
    }
    return out.filter(Boolean);
  }

  /**
   * 계산서를 덩어리 목록으로. 덩어리 하나는 쪽에서 쪼개지 않으므로 긴 것(조건·놓인 것·전제·계산 단계)은 여러 덩어리로 낸다.
   * `printBreak` 가 참인 덩어리는 새 쪽에서 시작한다(요약 · 하중 표 · 계산 과정).
   */
  function print(doc, region) {
    const spec = obj(region.spec);
    const s = obj(spec.summary), input = obj(spec.input), report = obj(spec.report);
    const parts = [];
    const part = (brk, ...kids) => {
      const box = el(doc, "div", parts.length ? "pcont lmcalc" : "pregion lmcalc");
      box.printBreak = brk;
      box.append(...kids.filter(Boolean));
      parts.push(box);
    };
    const h2 = (t) => el(doc, "h2", "", t);
    const note = (t) => el(doc, "p", "lmsheet-note", t);
    if (!s.model) {
      part(false, el(doc, "p", "lmsheet-note", "(읽을 수 없는 LM 계산 요약 — 인쇄하지 않음)"));
      return parts;
    }
    const fs = obj(s.fs), life = obj(s.life), order = obj(s.order), rail = s.rail ? obj(s.rail) : null;
    const conditions = objs(obj(report.summary).conditions);
    const posture = str(conditions.find((c) => c.label === "자세")?.value);
    const layout = obj(input.layout);
    const rails = layout.rails, per = layout.blocks_per_rail;
    const where = [`THK ${str(s.model)}`, isNum(rails) && isNum(per) ? `레일 ${rails}개, 블록 ${rails * per}개` : "", posture].filter(Boolean).join(" · ");

    // ---- 첫 장: 요약 ----
    const todo = strs(order.pending);
    const checks = strs(order.confirm);
    const rows = [
      ["정적안전계수", isNum(fs.value) ? fmtS(fs.value) : "–", fsRule(fs), { cls: "lmsheet-ok", text: passText(fs.ok) }],
      ["수명", lifeText(life), isNum(life.required_h) ? `${fmt(life.required_h)}시간 이상` : "기준 없음", { cls: "lmsheet-ok", text: passText(life.ok) }],
    ];
    if (rail && isNum(rail.length_mm)) rows.push(["레일 길이", `${entered(rail.length_mm)} mm (${str(rail.kind_text)})`, `${fmt(rail.required_mm, 1)} mm 이상, 최대 ${fmt(rail.max_length_mm)} mm`, { cls: "lmsheet-ok", text: passText(!rail.short) }]);
    part(
      true,
      el(doc, "h1", "", "LM 가이드 선정 계산서"),
      note([str(spec.title), where].filter(Boolean).join(" · ")),
      el(doc, "div", "lmsheet-code", `${str(order.text) || "주문 형번을 만들 수 없음"}${order.complete ? "" : " (미완성)"}`),
      order.sets ? note(`${order.sets}세트가 필요합니다.`) : null,
      todo.length ? el(doc, "p", "lmsheet-todo", `남은 일: ${todo.join(" / ")}`) : null,
      checks.length ? el(doc, "p", "lmsheet-todo", `주문 전 확인: ${checks.join(" / ")}`) : null,
      h2(`판정 — ${str(s.verdict) || "판정 전"}`),
      table(doc, "lmsheet-verdict", ["항목", "계산값", "기준", "결과"], rows),
      strs(s.reasons).length ? el(doc, "p", "lmsheet-todo", strs(s.reasons).join(" / ")) : null,
      fs.text ? note(str(fs.text)) : null,
    );

    const kv = (list) => {
      const t = el(doc, "table", "lmsheet-kv");
      for (const [k, v] of list) {
        const tr = el(doc, "tr");
        tr.append(el(doc, "td", "", k), el(doc, "td", "", v));
        t.append(tr);
      }
      return t;
    };
    const chosen = [];
    const dim = s.spec ? obj(s.spec) : null;
    if (dim) {
      chosen.push(["크기", `높이 ${fmt(dim.height_mm, 1)} mm, 블록 폭 ${fmt(dim.block_width_mm, 1)} mm, 블록 길이 ${fmt(dim.block_length_mm, 1)} mm, 레일 폭 ${fmt(dim.rail_width_mm, 1)} mm`]);
      if (isNum(dim.C_N) && isNum(dim.C0_N)) chosen.push(["정격하중", `동 C = ${fmt(dim.C_N / 1000, 2)} kN, 정 C₀ = ${fmt(dim.C0_N / 1000, 2)} kN${str(dim.page) ? ` (${str(dim.page)})` : ""}`]);
    }
    for (const [key, label] of [["preload", "예압"], ["accuracy", "정도 등급"]]) {
      const g = obj(s[key]);
      if (!g.grade) continue;
      const lines = [
        `${g.grade} — ${g.confirmed ? "확정" : "추천값 · 확정 전"}`,
        g.confirmed && g.recommended && g.recommended !== g.grade ? `추천(${g.recommended})과 다름${g.reason ? `, 사유: ${g.reason}` : ""}` : "",
        ...strs(g.reasons),
        strs(g.confirm).length ? `${strs(g.confirm).join("·")}: 삼익THK에 확인` : "",
        g.page ? `(${g.page})` : "",
      ];
      chosen.push([label, lines.filter(Boolean).join(". ")]);
    }
    part(false, h2("고른 사양"), kv(chosen));

    const { kv: known, items } = conditionParts(spec);
    for (let i = 0; i < known.length || i === 0; i += KV_PER_PART) part(false, i === 0 ? h2("조건") : null, pairs(doc, known.slice(i, i + KV_PER_PART)));
    for (let i = 0; i < items.length; i += ROWS_PER_PART) {
      part(false, table(doc, "lmsheet-items", ["놓인 것", "무게·힘", "앞뒤 x", "좌우 y", "높이 z", "실리는 때"], items.slice(i, i + ROWS_PER_PART)),
        i + ROWS_PER_PART >= items.length ? note("위치는 mm. 앞뒤와 좌우는 블록 배치의 가운데, 높이는 레일 바닥에서 잰 값") : null);
    }

    // ---- 다음 장: 블록·구간별 하중 표와 전제 ----
    const loads = objs(report.load_table);
    const means = objs(report.block_means);
    if (loads.length) {
      const reverse = loads.some((r) => isNum(r.PE_reverse_radial_N) && r.PE_reverse_radial_N > 0);
      // 블록 자리는 레일 2개·블록 4개의 엔진 이름(lmcalc/diagram.js BLOCKS 와 같다, A1-57 배치)
      const places = rails === 2 && per === 2 ? " P1·P4는 가는 방향의 앞쪽 블록이고, P3·P4는 좌우 +쪽 레일에 있다." : "";
      part(true, h2("블록·구간별 등가하중 (N)"), loadTable(doc, loads, "PE_radial_N", means), note(`레이디얼 방향 · 횡하중을 합친 값.${means.length ? " 평균은 왕복 전체의 평균하중." : ""} 굵은 값이 가장 크다.${places}`));
      if (reverse) part(false, h2("블록·구간별 역레이디얼 등가하중 (N)"), loadTable(doc, loads, "PE_reverse_radial_N", means), note("블록을 들어 올리는 방향. 굵은 값이 가장 크다."));
    }
    strs(s.warnings).forEach((w, i) => {
      const ul = el(doc, "ul", "lmsheet-premises");
      ul.append(el(doc, "li", "", w));
      part(false, i === 0 ? h2("주의") : null, ul);
    });
    const premises = strs(report.premises);
    premises.forEach((p, i) => {
      const ul = el(doc, "ul", "lmsheet-premises");
      ul.append(el(doc, "li", "", p));
      part(false, i === 0 ? h2("이 계산이 전제하는 것") : null, ul);
    });

    // ---- 계산 과정 ----
    const stamp = [str(spec.pack_version) ? `팩 ${str(spec.pack_version)}` : "", str(spec.saved_at) ? `문서에 넣은 때 ${str(spec.saved_at)}` : ""].filter(Boolean).join(" · ");
    const foot = () => note(`쪽 번호는 THK 종합 카탈로그 515-1K LM 가이드 편${stamp ? ` · ${stamp}` : ""}`);
    const steps = objs(report.steps);
    steps.forEach((st, i) => {
      const box = el(doc, "div", "lmsheet-step");
      const symbol = str(st.symbol), formula = str(st.formula);
      const rule = !symbol || formula.startsWith(`${symbol} =`) ? formula : `${symbol} = ${formula}`;
      const name = el(doc, "span", "lmsheet-name");
      name.append(el(doc, "b", "", `${i + 1}. ${str(st.name)}`), el(doc, "span", "lmsheet-page", ` ${str(st.page)}${st.matches === false ? " · 검산값과 다름" : ""}`));
      const [first, ...rest] = slices(`${rule} = ${str(st.substituted)}`);
      box.append(name, el(doc, "span", "lmsheet-result", roundText(st.result)), expression(doc, first));
      const boxes = [box, ...rest.map((t) => { const more = el(doc, "div", "lmsheet-step"); more.append(expression(doc, t)); return more; })];
      // 맺음말은 마지막 단계와 한 덩어리 — 그것만 다음 쪽에 남지 않게
      boxes.forEach((b, k) => part(i === 0 && k === 0, i === 0 && k === 0 ? h2("계산 과정") : null, b, i === steps.length - 1 && k === boxes.length - 1 ? foot() : null));
    });
    if (!steps.length) part(false, foot());
    return parts;
  }

  const def = { order: 91, label: "LM 가이드 계산", draw, update, print };
  if (root.padKinds) root.padKinds.register("lmcalc", def);
  const api = { def, buildSpec, linkInfo, conditionParts, fsRule, print, connect(h) { host = h || null; } };
  root.padLmDoc = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
