// 기구 영역(P3-M2). 참고처: IBM Carbon (업무 화면 — 입력 표·결과 표·출처 각주).
// 계산·식·출처는 엔진 도구 mechanism_calc(OdysseySelector E5, docs/mechanism_calc.md)가 쥔다. 이 파일은 입력 칸·결과 표·출처 줄·도식을 그릴 뿐 식을 풀지 않는다.
// 저장: kind(slider_crank|four_bar|gear_train), params{엔진 입력 키: 패드 식}, diagram(quantitative|qualitative, 기본 quantitative [AI 제안 2026-11-10, "권장대로"]), source(문서 메모, 그대로 보존).
// 계산 없는 메커니즘북 기구(볼나사·랙과 피니언 등 열 가지)는 kind 대신 figure(도식 id, Rust 기구 영역 정식 키·R4)+diagram:"qualitative" 로 저장한다 — 엔진은 부르지 않고 정성 도식만 그린다. 펼쳐 보기(mechanism_gallery.js)에서 고른다.
// op: {op:"kind", kind:"mechanism", region, spec}. 부품 넘기기: {op:"insert_region", kind:"selector", tool_id, after}.
// 결과 연결 계약(리더가 잇는다): row.result.mechanism = Rust regions::mechanism::report(값) = {ok:true, mechanism, input, values:[{key,unit,value}], source{key:{author,book,edition,year,pages,equations,publisher,note}}, notes[]} | {ok:false, code, message}.
(function (root) {
  "use strict";
  const states = new WeakMap();

  const stageInputs = [1, 2, 3].flatMap((n) => [
    [`stage${n}_driver_teeth`, `${n}단 구동 잇수`, ""],
    [`stage${n}_driven_teeth`, `${n}단 종동 잇수`, ""],
    [`stage${n}_mesh`, `${n}단 맞물림 ("external" 또는 "internal")`, "text"],
  ]);
  // [키, 이름, 단위] — 단위 "text" 는 글(따옴표), "" 는 무차원. Rust regions/mechanism.rs MECHANISMS 와 같은 표(엔진 tool.json 근거).
  const MECHANISMS = {
    slider_crank: {
      label: "슬라이더 크랭크",
      inputs: [["crank_mm", "크랭크 길이", "mm"], ["rod_mm", "연결봉 길이", "mm"], ["offset_mm", "오프셋", "mm"], ["theta_deg", "크랭크 각", "deg"], ["omega_rad_s", "크랭크 각속도", "rad/s"], ["alpha_rad_s2", "크랭크 각가속도", "rad/s^2"], ["branch", `갈래 ("open" 또는 "crossed")`, "text"]],
      outputs: { position_mm: "슬라이더 위치", velocity_mm_s: "슬라이더 속도", acceleration_mm_s2: "슬라이더 가속도", rod_angle_deg: "연결봉 각도", rod_omega_rad_s: "연결봉 각속도", rod_alpha_rad_s2: "연결봉 각가속도" },
    },
    four_bar: {
      label: "4절 링크",
      inputs: [["ground_mm", "고정절 길이", "mm"], ["crank_mm", "크랭크 길이", "mm"], ["coupler_mm", "커플러 길이", "mm"], ["rocker_mm", "로커 길이", "mm"], ["theta_deg", "크랭크 각", "deg"], ["branch", `갈래 ("plus" 또는 "minus")`, "text"]],
      outputs: { coupler_angle_deg: "커플러 각도", rocker_angle_deg: "로커 각도", transmission_angle_deg: "전달각", grashof: "Grashof 판정" },
    },
    gear_train: {
      label: "기어열",
      inputs: [["stage_count", "단 수 (1~3)", ""], ...stageInputs, ["input_speed_rad_s", "입력 각속도", "rad/s"], ["input_torque_Nm", "입력 토크", "N*m"]],
      outputs: { speed_ratio: "속비 ωout/ωin", torque_ratio: "토크비", output_speed_rad_s: "출력 각속도", output_torque_Nm: "출력 토크" },
    },
  };
  const DIAGRAMS = ["quantitative", "qualitative"];
  const ERROR_HINT = { out_of_range: "범위 밖", infeasible: "조립 불가", singular: "특이 자세", unsupported: "엔진 없음", unknown_key: "모르는 입력", unit_mismatch: "단위 불일치", parse_error: "식 오류", type_error: "형 오류" };

  function check(spec) {
    const s = spec ?? {};
    if (typeof s !== "object" || Array.isArray(s)) throw Error("기구 설정이 올바르지 않습니다");
    if ("kind" in s && s.kind !== "" && !mech(s.kind)) throw Error(`모르는 기구 종류입니다: ${s.kind}`);
    // kind 가 있으면 kind 가 이긴다 — figure 는 보존만 하므로 거절하지 않는다.
    if ("figure" in s && !s.kind && !(typeof s.figure === "string" && bookKind(s.figure))) throw Error(`모르는 기구 도식입니다: ${s.figure}`);
    if ("diagram" in s && !DIAGRAMS.includes(s.diagram)) throw Error("도식은 quantitative 나 qualitative 여야 합니다");
    if ("params" in s) {
      const p = s.params;
      if (!p || typeof p !== "object" || Array.isArray(p)) throw Error("params 는 {입력 키: 식} 객체여야 합니다");
      const keys = new Set((mech(s.kind)?.inputs ?? []).map((i) => i[0]));
      for (const [k, v] of Object.entries(p)) {
        if (!keys.has(k)) throw Error(`${k} 는 이 기구의 입력이 아닙니다`);
        if (typeof v !== "string") throw Error(`${k} 의 식은 글이어야 합니다`);
      }
    }
    return s;
  }
  // 계산 없는 기구(figure) 판별과 저장 모양. 계산 있는 셋은 kind, 나머지는 figure.
  const bookKind = (k) => Object.hasOwn(MF.FIGURES, k) && !MF.FIGURES[k].calc;
  // 표 조회는 자기 속성만 본다(figure·kind 값이 "constructor"·"__proto__" 여도 상속 속성을 기구로 읽지 않는다).
  const mech = (k) => (Object.hasOwn(MECHANISMS, k) ? MECHANISMS[k] : undefined);
  // Rust 쓰기 길(pad-file regions/mechanism.rs check)과 같은 형식: 영문 소문자·숫자·밑줄 1~40자.
  const figureOk = (f) => typeof f === "string" && /^[a-z0-9_]{1,40}$/.test(f);
  // kind 가 없는데 figure 가 있고 이 앱이 아는 계산 없는 기구가 아니면 '모르는 기구 도식' 글(열기는 관대 — 값은 보존), 아니면 null.
  const figureOdd = (spec) => (!spec.kind && "figure" in spec && !(typeof spec.figure === "string" && bookKind(spec.figure)) ? (typeof spec.figure === "string" ? spec.figure : JSON.stringify(spec.figure)) : null);
  const oddBox = (doc, text) => {
    const box = el(doc, "div");
    box.className = "mechanism-result";
    box.append(el(doc, "p", `모르는 기구 도식입니다: ${text}`));
    return box;
  };
  const chosen = (spec) => spec.kind || spec.figure || "";
  // 메커니즘북 '펼쳐보기' 종류: 기구 영역이 figure "gallery" 를 지니면 기구 하나가 아니라 13종 격자(`mechanism_gallery.js` keep)를 그린다. 옛 문서(figure 없음)·다른 figure 는 그대로.
  const SPREAD = "gallery";
  const isSpread = (spec) => !!spec && !spec.kind && spec.figure === SPREAD;
  const spreads = new WeakMap();
  // BOOK 팩 기구 설명(selector_mech_info 응답 {기구 id: {summary, source}}) — app.js 가 시작·팩을 넣거나 지울 때 setInfo 로 채우고, 갤러리를 새로 열 때 카드에 붙는다. 인쇄 창은 요약의 mech_info 를 ctx 로 받는다.
  let bookInfo = {};
  const liveGalleries = new Set(); // 열려 있는 갤러리(펼쳐보기·기구 펼쳐 보기) — setInfo 가 값이 바뀌면 이들의 카드 글만 갱신한다(격자를 다시 만들지 않는다)
  const mountGallery = (doc, opts) => {
    for (const g of liveGalleries) if (g.destroyed) liveGalleries.delete(g); // 닫힌 갤러리를 여기서도 놓는다 — 설명이 안 바뀌면 setInfo 쪽 정리가 돌지 않는다
    const g = MG.mount(doc, { ...opts, info: (kind) => infoFn(bookInfo)(kind) });
    liveGalleries.add(g);
    return g;
  };
  // 글(문자열)인 칸만 통과시킨다 — 갤러리는 이를 textContent 로만 쓴다. 모르는 기구·팩 없음은 null(그림·이름만).
  const infoFn = (map) => (kind) => {
    const v = map && typeof map === "object" && Object.hasOwn(map, kind) ? map[kind] : null;
    const pick = (x) => (typeof x === "string" ? x : "");
    return v && typeof v === "object" && (pick(v.summary) || pick(v.source)) ? { summary: pick(v.summary), source: pick(v.source) } : null;
  };
  const explainOffs = new Map(); // 영역 id → {row, off}: 설명 스위치 듣개(R0749 결함 찾기 2회차 1)
  function dropSpread(row) {
    spreads.get(row)?.destroy();
    spreads.delete(row);
    const e = explainOffs.get(row.view.id);
    if (e && e.row === row) { e.off(); explainOffs.delete(row.view.id); }
  }
  function drawSpread(row, doc) {
    row.mode = "keep";
    dropSpread(row);
    const g = mountGallery(doc, { keep: true });
    spreads.set(row, g);
    const intro = el(doc, "p", `메커니즘북 · 펼쳐보기 — 기구 ${MG.kindsList().length}종을 조건 없이 구경합니다. 올리거나 누르면 움직이고, 눌러서 크게 볼 수 있어요.`);
    intro.className = "mg-intro";
    row.body.append(intro, g.node);
  }
  // 저장된 figure 가 이 앱이 모르는 도식 id(앞으로 늘 기구)면 고르기 칸에 '모르는 기구' 한 줄로 보인다. Rust 는 형식만 검사하고 저장한다.
  const unknownFigure = (spec) => (figureOk(spec.figure) ? figureOdd(spec) ?? "" : "");
  // 빈 칸은 키를 뺀다(엔진 기본값). 보존 키(source)는 그대로 넘긴다.
  function makeSpec(prev, kind, params, diagram) {
    const spec = { ...prev, kind, params: Object.fromEntries(Object.entries(params).filter(([, v]) => String(v).trim()).map(([k, v]) => [k, String(v).trim()])) };
    if (diagram) spec.diagram = diagram;
    if (!kind) delete spec.kind;
    else if ("figure" in spec && !figureOk(spec.figure)) delete spec.figure; // Rust 쓰기 길이 거절할 값은 kind 와 함께 쓰지 않는다
    return spec;
  }

  function specFor(prev, kind, params, diagram) {
    const { kind: _k, params: _p, figure: _f, ...rest } = prev;
    if (!kind || mech(kind)) return makeSpec(rest, kind, params, diagram);
    return { ...rest, figure: kind, diagram: "qualitative" };
  }

  const num = (x) => (Number.isFinite(x) ? String(Number(x.toPrecision(7))) : String(x));
  const unitLabel = (u) => ({ "": "", text: "", "rad/s^2": "rad/s²", "mm/s^2": "mm/s²", "N*m": "N·m" })[u] ?? u;
  function sourceText(s) {
    const pages = String(s.pages ?? "");
    const parts = [s.author, `${s.book}${s.edition ? ` ${s.edition}판` : ""}`, [s.publisher, s.year].filter(Boolean).join(" "), pages ? `${pages.includes("-") ? "pp." : "p."}${pages}` : "", s.equations ? `식 ${s.equations}` : ""];
    return parts.filter(Boolean).join(", ") + (s.note ? ` — ${s.note}` : "");
  }
  // 값 줄 [{key,label,text,unit,ref}]와 각주 [출처 글]. 같은 출처는 한 각주로 묶는다.
  function rows(report) {
    const names = mech(report.mechanism)?.outputs ?? {};
    const notes = [];
    const list = report.values.map((v) => {
      const s = report.source?.[v.key];
      const text = s ? sourceText(s) : "";
      let ref = 0;
      if (text) {
        if (!notes.includes(text)) notes.push(text);
        ref = notes.indexOf(text) + 1;
      }
      return { key: v.key, label: names[v.key] ?? v.key, text: typeof v.value === "number" ? num(v.value) : String(v.value), unit: unitLabel(v.unit), ref };
    });
    return { list, notes };
  }

  // ---- 도식: regions/mechanism_figure.js(anatomy 식 등각 도식). 정량은 엔진 결과가 있을 때만, 정성은 계산 없이 고정 모양.
  const MF = root.padMechFigure || (typeof require === "function" ? require("./mechanism_figure.js") : null);
  if (typeof require === "function") { require("./mechanism_book.js"); }
  const MG = root.padMechGallery || (typeof require === "function" ? require("./mechanism_gallery.js") : null);
  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };

  // 팩 결과 설명 보이기·숨기기(R0749 결함 찾기 1회차 7): 숨기면 출처 열·출처 각주를 빼고 엔진 메모는 경고·판정 글(selView.isWarnNote)만 남긴다. 값·단위·오류는 그대로.
  const selView = () => root.padSelView || (typeof require === "function" ? require("../selectorview.js") : null);
  const explainShown = () => { const v = selView(); return !(v && v.explainOn && !v.explainOn()); };
  const warnNote = (t) => { const v = selView(); return !!(v && v.isWarnNote && v.isWarnNote(t)); };

  // ---- 결과: 값 표(출처 각주 번호) + 각주 + 엔진 메모 + 오류.
  function resultBox(doc, report, diagram, kind, still, explain = explainShown()) {
    const box = el(doc, "div");
    box.className = "mechanism-result";
    if (kind && !mech(kind)) {
      if (bookKind(kind)) box.append(el(doc, "p", "정성 도식 — 치수·비례 아님"), MF.mount(doc, MF.model(kind, "qualitative", null), { still }).node);
      else box.append(el(doc, "p", `모르는 기구 도식입니다: ${kind}`));
      return box;
    }
    if (!report) {
      const p = el(doc, "p", "계산 결과 연결 전 — 입력은 보존됩니다");
      p.style.color = "var(--text-muted)";
      box.append(p);
      return box;
    }
    if (!report.ok) {
      const p = el(doc, "p", `${ERROR_HINT[report.code] ? `${ERROR_HINT[report.code]} · ` : ""}${report.code}: ${report.message}`);
      p.setAttribute("role", "alert");
      p.style.color = "var(--error-ink)";
      box.append(p);
    } else {
      const { list, notes } = rows(report);
      const table = el(doc, "table");
      table.className = "mechanism-values";
      for (const r of list) {
        const tr = el(doc, "tr");
        tr.append(el(doc, "th", r.label), el(doc, "td", r.text), el(doc, "td", r.unit));
        if (explain) tr.append(el(doc, "td", r.ref ? `[${r.ref}]` : "출처 없음"));
        table.append(tr);
      }
      box.append(table);
      if (explain) {
        const ol = el(doc, "ol");
        ol.className = "mechanism-sources";
        for (const n of notes) ol.append(el(doc, "li", n));
        box.append(ol);
      }
      for (const n of report.notes ?? []) if (explain || warnNote(n)) box.append(el(doc, "p", n));
    }
    const m = MF.model(kind, diagram, report);
    if (m) {
      if (diagram === "qualitative") box.append(el(doc, "p", "정성 도식 — 치수·비례 아님"));
      box.append(MF.mount(doc, m, { still }).node);
    } else if (diagram !== "qualitative" && report.ok === false) box.append(el(doc, "p", "도식은 계산이 성공해야 나옵니다"));
    return box;
  }

  // ---- 셀렉터로 넘기기: 고른 부품은 selector 영역에서 고른다. 영역 id 뒤에 셀렉터 영역을 넣는 op.
  const handoffOp = (regionId, toolId) => {
    const id = String(toolId ?? "").trim();
    if (!id) throw Error("계산 항목 id 를 적으세요");
    return { op: "insert_region", kind: "selector", tool_id: id, after: regionId };
  };

  function status(s, text, alert) {
    s.status.textContent = text;
    s.status.setAttribute("role", alert ? "alert" : "status");
  }
  function send(s, spec) {
    let checked;
    try { checked = check(spec); } catch (e) { status(s, e.message, true); return Promise.resolve(false); }
    if (typeof s.row.edit !== "function") { status(s, "이 화면에서는 아직 기구 설정을 저장할 수 없습니다", true); return Promise.resolve(false); }
    if (JSON.stringify(checked) === JSON.stringify(s.spec)) return Promise.resolve(true);
    s.chain = s.chain.then(async () => {
      try {
        if ((await s.row.edit({ op: "kind", kind: "mechanism", region: s.row.view.id, spec: checked })) !== true) throw Error("저장하지 못했습니다");
        s.spec = checked;
        status(s, "저장됨", false);
        return true;
      } catch (e) { status(s, e.message, true); return false; }
    });
    return s.chain;
  }
  const collect = (s) => Object.fromEntries(Object.entries(s.fields).map(([k, input]) => [k, input.value]));

  function buildForm(s) {
    const doc = s.doc;
    s.fields = {};
    s.form.replaceChildren();
    const m = mech(s.kind.value);
    for (const [key, name, unit] of m ? m.inputs : []) {
      const wrap = el(doc, "label", `${name} `);
      const input = el(doc, "input");
      input.type = "text";
      input.value = s.spec.params?.[key] ?? "";
      input.placeholder = unit === "text" ? `"…"` : unit ? `값 ${unitLabel(unit)}` : "수";
      input.setAttribute("aria-label", `${name} (${key})`);
      input.addEventListener("change", () => send(s, makeSpec(s.spec, s.kind.value, collect(s), s.diagram.value)));
      s.fields[key] = input;
      wrap.append(input);
      s.form.append(wrap);
    }
  }

  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep";
    const spec = row.view.spec || {};
    if (isSpread(spec)) return drawSpread(row, doc);
    const s = { row, doc, spec, chain: Promise.resolve(), fields: {} };
    s.kind = el(doc, "select");
    s.kind.setAttribute("aria-label", "기구 종류");
    s.fillKinds = (sp) => {
      const odd = unknownFigure(sp);
      s.kind.replaceChildren(...[["", "기구 고르기…"], ...Object.entries(MECHANISMS).map(([k, m]) => [k, m.label]), ...Object.keys(MF.FIGURES).filter(bookKind).map((k) => [k, MF.FIGURES[k].name]), ...(odd ? [[odd, `모르는 기구: ${odd}`]] : [])].map(([v, t]) => {
        const o = el(doc, "option", t);
        o.value = v;
        return o;
      }));
      s.kind.value = chosen(sp);
    };
    s.fillKinds(spec);
    s.diagram = el(doc, "select");
    s.diagram.setAttribute("aria-label", "도식 종류");
    for (const [v, t] of [["quantitative", "정량 도식"], ["qualitative", "정성 도식"]]) {
      const o = el(doc, "option", t);
      o.value = v;
      s.diagram.append(o);
    }
    s.diagram.value = spec.diagram || "quantitative";
    s.diagram.disabled = bookKind(chosen(spec));
    s.form = el(doc, "div");
    s.status = el(doc, "p");
    s.status.setAttribute("role", "status");
    s.result = el(doc, "div");
    s.tool = el(doc, "input");
    s.tool.type = "text";
    s.tool.placeholder = "선정기 id";
    s.tool.setAttribute("aria-label", "부품을 고를 선정기 id");
    s.pick = el(doc, "button", "부품 고르기 (선정기 영역 넣기)");
    s.pick.type = "button";
    const repaint = () => {
      const odd = s.picked ? null : figureOdd(s.spec);
      s.result.replaceChildren(odd !== null ? oddBox(doc, odd) : resultBox(doc, s.row.result?.mechanism, s.diagram.value, s.kind.value));
    };
    s.repaint = repaint;
    if (root.padExplain && root.padExplain.listen) { // 설명 보이기·숨기기가 바뀌면 이 결과도 다시 그린다 — 영역(id)마다 듣개 하나: 다시 그리면 앞 것을 떼고, 영역이 떨어지면(drop) 뗀다
      explainOffs.get(row.view.id)?.off();
      const off = root.padExplain.listen(() => { if (s.result.isConnected === false) off(); else repaint(); });
      explainOffs.set(row.view.id, { row, off });
    }
    // 기구를 바꾸면 다른 기구의 입력은 엔진이 거절하므로 params 를 비운다.
    const onKind = () => {
      s.spec = { ...s.spec, params: {} };
      s.picked = true; // 사용자가 새로 골랐다 — 저장된 모르는 figure 줄은 더 안 보인다(specFor 가 figure 를 대신한다)
      const book = bookKind(s.kind.value);
      if (book) s.diagram.value = "qualitative"; else if (s.diagram.disabled) s.diagram.value = "quantitative";
      s.diagram.disabled = book;
      buildForm(s);
      send(s, specFor(s.spec, s.kind.value, {}, s.diagram.value));
      repaint();
    };
    s.kind.addEventListener("change", onKind);
    s.diagram.addEventListener("change", () => { send(s, specFor(s.spec, s.kind.value, collect(s), s.diagram.value)); repaint(); });
    // 펼쳐 보기: 기구 카드 격자에서 고르면 위 선택과 같은 길(onKind)로 이 영역에 넣는다.
    s.galBtn = el(doc, "button", "기구 펼쳐 보기");
    s.galBtn.type = "button";
    s.galBtn.className = "mg-toggle";
    s.galBtn.setAttribute("aria-expanded", "false");
    s.galBox = el(doc, "div");
    s.galBox.hidden = true;
    // 닫으면 갤러리를 부순다(움직임·관찰자를 놓는다) — 다시 열면 새로 만든다. 닫은 뒤(Esc·선택 포함)에는 열기 단추로 초점을 돌린다.
    const closeGallery = () => {
      s.gallery?.destroy();
      s.gallery = null;
      s.galBox.replaceChildren();
      s.galBox.hidden = true;
      s.galBtn.setAttribute("aria-expanded", "false");
      s.galBtn.focus?.();
    };
    s.closeGallery = closeGallery;
    s.galBtn.addEventListener("click", () => {
      if (s.gallery) { closeGallery(); return; }
      s.gallery = mountGallery(doc, { onPick: (k) => { s.kind.value = k; onKind(); closeGallery(); status(s, "기구를 넣었습니다", false); } });
      s.galBox.append(s.gallery.node);
      s.galBox.hidden = false;
      s.galBtn.setAttribute("aria-expanded", "true");
    });
    s.galBox.addEventListener("keydown", (e) => {
      if (e?.key !== "Escape" || isImeKeyEvent(e) || !s.gallery) return;
      e.preventDefault?.();
      e.stopPropagation?.();
      closeGallery();
    });
    s.pick.addEventListener("click", async () => {
      try {
        if (typeof row.edit !== "function") throw Error("이 화면에서는 아직 영역을 넣을 수 없습니다");
        if ((await row.edit(handoffOp(row.view.id, s.tool.value))) !== true) throw Error("선정기 영역을 넣지 못했습니다");
        status(s, "선정기 영역을 아래에 넣었습니다", false);
      } catch (e) { status(s, e.message, true); }
    });
    buildForm(s);
    repaint();
    states.set(row, s);
    row.body.append(s.kind, s.galBtn, s.galBox, s.diagram, s.form, s.status, s.result, s.tool, s.pick);
  }

  // Rust 응답(확정·undo·redo·재계산) 뒤: 저장된 값으로 칸을 맞추고 결과를 다시 그린다.
  function update(row) {
    const s = states.get(row);
    if (!s) return;
    const spec = row.view.spec || {};
    if (JSON.stringify(spec) !== JSON.stringify(s.spec)) {
      s.spec = spec;
      s.picked = false;
      s.fillKinds(spec);
      s.diagram.value = spec.diagram || "quantitative";
      s.diagram.disabled = bookKind(chosen(spec));
      buildForm(s);
    }
    s.repaint();
  }

  const def = {
    order: 75, label: "기구",
    menu: [
      { id: "add-mechanism", icon: "plus", label: "기구 영역 넣기", insert: () => ({ kind: "mechanism" }) },
      { id: "add-mechbook-spread", icon: "plus", label: "메커니즘북 · 펼쳐보기 넣기", insert: () => ({ kind: "mechanism", figure: SPREAD }) },
    ],
    name: (row) => (isSpread(row.view.spec) ? ": 메커니즘북 · 펼쳐보기" : ""),
    draw, update,
    drop: dropSpread,
    setInfo(map) {
      const next = map && typeof map === "object" ? map : {};
      if (JSON.stringify(next) === JSON.stringify(bookInfo)) return;
      bookInfo = next;
      for (const g of liveGalleries) g.destroyed ? liveGalleries.delete(g) : g.refreshInfo();
    },
    async flush(row) { const s = states.get(row); if (s) await s.chain; return true; },
    print(doc, region, ctx) {
      const box = el(doc, "div");
      box.className = "pregion mechanism";
      const spec = region.spec || {};
      if (isSpread(spec)) { // 정지 그림 13장(움직임·누름 없음)
        box.append(el(doc, "p", "메커니즘북 · 펼쳐보기"), MG.mount(doc, { still: true, info: infoFn(ctx?.mechInfo) }).node);
        return box;
      }
      const report = ctx?.results?.[region.id]?.mechanism ?? region.result?.mechanism;
      const odd = figureOdd(spec);
      box.append(el(doc, "p", mech(spec.kind)?.label ?? (bookKind(spec.figure) ? MF.FIGURES[spec.figure].name : "기구")), odd !== null ? oddBox(doc, odd) : resultBox(doc, report, spec.diagram || "quantitative", spec.kind || spec.figure, true));
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("mechanism", def);
  if (typeof module === "object" && module.exports) module.exports = { SPREAD, isSpread, spreads, check, makeSpec, rows, sourceText, handoffOp, resultBox, def, states, MECHANISMS };
})(typeof window !== "undefined" ? window : globalThis);
