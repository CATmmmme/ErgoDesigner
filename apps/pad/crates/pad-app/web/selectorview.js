// 셀렉터 영역 그리기(design-plan 5절): 머리띠·항목 표·출처 칩·주의 목록. 편집 화면(app.js)과 인쇄 화면(print.js)이 같이 쓴다.
// 계산은 하지 않는다 — 엔진 응답(report)의 글·값을 그대로 보인다. 식·단위 환산은 Rust 와 엔진 몫이다.
// 고전 스크립트: 브라우저에서는 window.padSelView, node 시험에서는 require() 가 같은 객체를 준다.
(function (root) {
  const el = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };

  // 팩 결과 설명 보이기(R0749): 기본은 보임. 숨기는 것 넷 — ① [AI 제안] 표지·해석 글 ② 가정 줄 ③ 출처·근거 글(항목 표 출처 열·카드 근거 목록) ④ 계산 사유·풀이 글(보고 notes 중 사유 글·계산 근거·호환 절 근거 글 — 보고 notes 의 경고·판정 글은 isWarnNote 로 가려 남긴다, 줄별 판정 근거 mark_notes 는 '판정 못 함' 사유라 남긴다).
  // 숨김은 그리는 단계뿐이다 — 값·단위·판정(판정 못 함 포함)·주의(경고·대기·확인 전·어긋난 값)와 문서·팩 자료는 그대로. 켜고 끔은 바깥(app.js)이 setExplain 으로 정하고, 그리기 호출은 opts.explain 으로 덮을 수 있다(인쇄·시험).
  let EXPLAIN = true;
  const explainOf = (opts) => (opts && typeof opts.explain === "boolean" ? opts.explain : EXPLAIN);

  // 보고 notes 의 경고·판정 줄 가르기(R0749 결함 찾기 1회차 1): notes 에는 사유 글과 경고·판정 글이 섞여 나온다. 숨겨도 경고·판정 글은 남아야 한다 — 판정을 못 했다·확정하지 않았다·범위 밖·적용 한계처럼 결과를 읽는 데 필요한 글.
  // 낱말 목록은 선정기 rust/pack-* 의 notes 문장 240건(중복 뺀 값, 회사 전용 팩 제외)을 훑어 정했다. 모자라면 경고를 숨기는 쪽이 위험하니 헷갈리는 글은 경고로 본다. [AI 제안] 해석 글은 늘 숨기는 쪽이다.
  // Rust `export/selector.rs` 의 `WARN_WORDS` 와 같은 목록이어야 한다 — 시험(explain_toggle.test.js)이 두 목록을 맞대어 본다.
  const WARN_WORDS = [
    "판정 안 함", "판정 못", "판정 불가", "판정 보류", "판정 불성립", "판정은 하지", "판정하지", "판정에서 제외", "적합 판정 없", "적합 판정에서", "적합 판정이 아", "적합을 확정", "확정하지", "확정 후보", "확정 보류",
    "확정 못", "확정이 아", "미확정", "미확인", "미평가", "미입력", "미검사", "확인 불가", "확인 필요", "확인할 것", "확인 전", "확인하지", "검토 필요", "검토를 하지", "경고", "주의", "밖이", "밖입니다", "밖 입력",
    "밖 사용", "범위 밖", "검사하지 않", "적용 한계", "적용되지 않", "적용하지 않", "계산하지 않", "반영하지 않", "보장하지", "보장이 아", "보장 아", "넘는다", "넘어", "초과", "불성립", "불확실", "탈락", "후보가 없",
    "제외했", "제외한", "바람직하지", "보류", "추측하지", "못했", "불가", "아닙니다", "아니다", "넘고", "바꾸세요", "관행값", "구하지 않", "넣지 않았", "권장", "필요하다", "칸이 없다", "를 검토", "커질 수 있",
    "참고로만", "참고로 표시", "좁히세요", "도면으로", "지 확인", "미정", "확인되지 않", "뜻하지 않", "선정하지 않", "보증 아님", "보증이 아", "보증하지", "만 적용", "주십시오", "제한입니다", "보정 없음", "아닌 추정",
    "해당 없음", "정할 수 없", "미계산", "불명확", "확인 대기", "다른 칸", "위반", "없는 형번", "추천 아님", "금지", "검토 대기", "넣지 않는다",
  ];
  const isWarnNote = (t) => typeof t === "string" && !t.includes("[AI 제안]") && WARN_WORDS.some((w) => t.includes(w));

  // 엔진 응답 항목 비교 기호(items[].comparison: le/ge/lt/gt, 셀렉터 도구 모듈 값). range 등 그 밖은 허용 글(allowed_text)이 범위 글이라 기호를 붙이지 않는다.
  const COMPARE = { le: "≤", ge: "≥", lt: "<", gt: ">" };
  // 항목 status 의 글: 엔진이 status_label 을 주면 그것을 쓰고, 없을 때(pending)만 이 표.
  // 엔진 allowed_text 가 이미 비교 기호(<, >, ≤, ≥, =, <=, >=)로 시작하면 comparison 기호를 또 붙이지 않는다.
  const LEADING_COMPARE = /^\s*[<>≤≥=]/;
  const STATUS = { pass: "통과", fail: "부적합", info: "참고", pending: "대기" };
  // 영역 validity(Rust 가 정함, design-plan 1.3) 중 complete 가 아닌 것의 칩 글.
  const VALIDITY = { partial: "미완료", unsupported: "지원 안 함", stale: "묵은 값" };
  // design-plan 5절 핀 고정: 카탈로그·엔진 판이 저장 때와 다르면 보이는 경고(계획 문구 그대로).
  const STALE_WARNING = "카탈로그가 바뀌어 결과가 달라질 수 있음";

  // 출처 칩 글 "A15-43 식(35) · p.57(PDF 61)" 꼴: 엔진 source_refs 의 formula_id·page_printed·page_pdf 만 쓴다. 없는 필드는 빼고, 모두 없으면 칩이 없다(null).
  // 인쇄 쪽 번호가 숫자뿐이면 "p." 를 붙이고, 'A15-40' 같은 쪽 이름표는 그대로 둔다.
  function chipText(ref) {
    if (!ref || typeof ref !== "object") return null;
    const printed = ref.page_printed == null || ref.page_printed === "" ? "" : /^\d+$/.test(String(ref.page_printed)) ? `p.${ref.page_printed}` : String(ref.page_printed);
    const pdf = ref.page_pdf == null ? "" : `PDF ${ref.page_pdf}`;
    const page = printed && pdf ? `${printed}(${pdf})` : printed || pdf;
    return [ref.formula_id, page].filter(Boolean).join(" · ") || null;
  }

  // 한 항목의 출처 칩 글들(같은 글은 한 번만).
  function chipsOf(item) {
    const seen = new Set();
    const out = [];
    for (const ref of Array.isArray(item && item.source_refs) ? item.source_refs : []) {
      const t = chipText(ref);
      if (t && !seen.has(t)) {
        seen.add(t);
        out.push({ text: t, file: ref.file || "" });
      }
    }
    return out;
  }

  // 머리띠: 도구 이름 · 판정 칩(색) · validity 칩 · 도구 검증 상태 칩 · 한 줄 요약. result 는 Rust 가 준 결과 칸({text, selector} 또는 {error}).
  // validity 가 complete 가 아니면(묵은 값·지원 안 함·미완료) 판정 색을 쓰지 않고 중립 색(c-none)으로 두며 머리띠에 unsure 표지를 달아 흐리게 한다.
  function drawBand(document, tool, toolId, result) {
    const band = el(document, "div", "sel-band");
    band.append(el(document, "span", "sel-title", tool && tool.title ? tool.title : toolId));
    const s = result && result.selector;
    if (s) {
      const sure = s.validity === "complete";
      if (!sure) band.className += " unsure";
      band.append(el(document, "span", `chip c-${sure ? s.verdict_color || "none" : "none"}`, s.verdict_label || s.verdict));
      if (VALIDITY[s.validity]) band.append(el(document, "span", `chip v-${s.validity}`, VALIDITY[s.validity]));
    } else if (result && result.error) {
      band.append(el(document, "span", "chip c-error", "오류"));
    }
    // X18: 도구 상태가 '검증 완료' 가 아니면(엔진 tool.json status) 그대로 칩으로 보인다.
    if (tool && tool.status && tool.status !== "검증 완료") band.append(el(document, "span", "chip v-checking", tool.status));
    if (s || (result && result.error)) band.append(el(document, "div", "sel-headline", s ? result.text : result.error));
    return band;
  }

  // 식 줄(교재 mathbook 의 items[].tex): 수식 그리기(padMath.markup, MathLive)가 있으면 식으로, 없으면(인쇄 화면 등) 엔진이 준 글 그대로.
  // 옮겨 온 곳: OdysseySelector webapp/ui/tool.js 1424행(식 줄은 KaTeX 로) — 패드는 이미 올라온 MathLive 를 쓴다.
  function itemRow(document, item, math, fold, explain = EXPLAIN) {
    const tr = el(document, "tr", `sel-item s-${item.status || "none"}`);
    const unit = item.unit ? ` ${item.unit}` : "";
    const name = el(document, "td", "sel-name", item.name || item.key);
    if (item.note && explain) name.title = item.note;
    const hasTex = typeof item.tex === "string" && item.tex !== "";
    const finite = item.value_state === "finite" || hasTex; // 식 줄은 값 상태가 unavailable 이어도 엔진 원문이 값이다
    const valueText = item.value_text != null && item.value_text !== "" ? item.value_text : item.value;
    const value = el(document, "td", "sel-value", finite && valueText != null ? `${hasTex ? valueText : bareNum(txt(valueText))}${hasTex ? "" : unit}` : "—");
    if (hasTex && math && typeof math.markup === "function") {
      try { value.innerHTML = math.markup(item.tex); value.className += " sel-tex"; } catch { /* 못 그리면 글 그대로 */ }
    }
    const allowedText = item.allowed_text != null && !/^\s*[-–—]?\s*$/.test(String(item.allowed_text)) ? item.allowed_text : null; // 값 없음("-")은 빈칸 — 단위만 남지 않게
    const allowed = el(document, "td", "sel-allowed", allowedText === null ? "" : `${LEADING_COMPARE.test(allowedText) ? "" : COMPARE[item.comparison] || ""}${bareNum(txt(allowedText))}${unit}`);
    const status = el(document, "td", "sel-status");
    status.append(el(document, "span", `chip s-${item.status || "none"}`, item.status_label || STATUS[item.status] || String(item.status || "")));
    const refs = el(document, "td", "sel-refs");
    const chips = chipsOf(item).map((c) => {
      const chip = el(document, "span", "ref", c.text);
      if (c.file) chip.title = c.file;
      return chip;
    });
    if (fold && chips.length) {
      // 출처 칩은 접어 두고 '출처 N' 을 눌러야 보인다. 열림은 쓰는 쪽(fold.open: Set)이 항목 열쇠로 기억해 다시 그려도 유지한다.
      // 열쇠는 key+이름: 자리 번호 열쇠(cell_행_칸)는 표가 바뀌어도 같으므로 이름을 합친다. 둘 다 없으면 기억하지 않는다.
      const key = item.key || item.name ? `${item.key ?? ""}\u0000${item.name ?? ""}` : null;
      const det = el(document, "details", "sel-ref-fold");
      det.open = key !== null && fold.open.has(key);
      if (key !== null) det.addEventListener("toggle", () => (det.open ? fold.open.add(key) : fold.open.delete(key)));
      const sum = el(document, "summary", "sel-ref-sum", `출처 ${chips.length}`);
      sum.ariaLabel = `${item.name || item.key || "항목"} 출처 ${chips.length}`;
      det.append(sum, ...chips);
      refs.append(det);
    } else refs.append(...chips);
    if (explain) tr.append(name, value, allowed, status, refs);
    else tr.append(name, value, allowed, status);
    return tr;
  }

  // 항목 표. 항목이 없으면 null. validity 가 complete 가 아니면 표에 unsure 표지(값 흐림·상태 칩 중립 색, CSS).
  // fold({open: Set})를 주면 줄마다 출처 칩을 접는다(화면). 없으면 칩을 다 그린다(인쇄).
  function drawTable(document, report, validity, math, fold, explain = EXPLAIN) {
    const items = report && Array.isArray(report.items) ? report.items : [];
    if (!items.length) return null;
    const table = el(document, "table", validity === "complete" ? "sel-table" : "sel-table unsure");
    const head = el(document, "tr", "sel-head");
    table.ariaLabel = "항목 표";
    for (const h of explain ? ["항목", "값", "허용", "상태", "출처"] : ["항목", "값", "허용", "상태"]) {
      const th = el(document, "th", "", h);
      th.scope = "col";
      head.append(th);
    }
    table.append(head);
    items.forEach((item) => table.append(itemRow(document, item, math, fold, explain)));
    return table;
  }

  // 영역 아래 주의 목록: 엔진 pending·cautions·notes(글 목록)와 묵은 값 경고. 줄이 없으면 null.
  // only: 보일 갈래 이름("warn"·"pending"·"caution"·"note") 목록 — 없으면 전부.
  function drawNotes(document, result, only, explain = EXPLAIN) {
    const s = result && result.selector;
    const report = (s && s.report) || {};
    const lines = [];
    const want = (cls) => !only || only.includes(cls);
    if (s && s.validity === "stale" && want("warn")) lines.push(["warn", STALE_WARNING]);
    for (const [cls, key] of [["pending", "pending"], ["caution", "cautions"], ["note", "notes"]]) {
      // 보고 notes 는 사유·풀이 글과 경고·판정 글이 섞여 있다 — 숨기면 경고·판정 글만 주의 갈래로 올려 접힘 밖에 둔다.
      const as = key === "notes" && !explain ? "caution" : cls;
      if (!want(as)) continue;
      for (const t of Array.isArray(report[key]) ? report[key] : []) {
        if (key === "notes" && !explain && !isWarnNote(t)) continue;
        lines.push([as, typeof t === "string" ? t : JSON.stringify(t)]);
      }
    }
    if (!lines.length) return null;
    const ul = el(document, "ul", "sel-notes");
    for (const [cls, t] of lines) ul.append(el(document, "li", `n-${cls}`, t));
    return ul;
  }

  // 입력 핀 글(문서에 적힌 식)을 읽기만 하는 목록(인쇄용): "이름표 (핀): 식".
  function drawInputs(document, spec, tool) {
    if (!spec || !Array.isArray(spec.inputs) || !spec.inputs.length) return null;
    const label = (pin) => {
      const i = tool && Array.isArray(tool.inputs) ? tool.inputs.find((x) => x.key === pin) : null;
      return i && i.label ? `${i.label} (${pin})` : pin;
    };
    const ul = el(document, "ul", "sel-inputs-list");
    for (const { pin, text } of spec.inputs) ul.append(el(document, "li", "", `${label(pin)}: ${text}`));
    return ul;
  }

  // 후보 사용률 그래프(design-plan 5절 candidates·P2): 엔진 graph_point 모양 {state, y, reason} 을 그대로 그린다 — y 계산은 엔진 몫이고 여기서 하지 않는다.
  // 출처: OdysseySelector webapp/py/tools/__init__.py graph_point (state: point | error | pending | ng_partial | unbounded | unsupported).
  // y(사용률)가 1 이하면 허용 안, 넘으면 허용 밖. 가로 막대 길이는 y/GRAPH_MAX(넘으면 끝까지).
  const GRAPH_MAX = 1.5; // [사용자 2026-11-09] 막대 눈금 끝(그림 범위일 뿐 계산에는 안 들어간다)
  const STATE_TEXT = { error: "계산 거절", pending: "미확정", ng_partial: "일부 미확정", unbounded: "값이 한없이 큼", unsupported: "비교할 항목 없음" };
  const isPoint = (p) => !!(p && p.graph && p.graph.state === "point" && Number.isFinite(p.graph.y));
  const whyNot = (p) => (p && p.graph && (p.graph.reason || STATE_TEXT[p.graph.state])) || "없음";
  function drawUtilGraph(document, points) {
    const list = Array.isArray(points) ? points : [];
    const box = el(document, "div", "sel-graph");
    box.setAttribute("role", "img");
    box.setAttribute("aria-label", list.length ? `후보 사용률 그래프: ${list.map((p) => `${p.label} ${isPoint(p) ? p.graph.y.toFixed(2) : whyNot(p)}`).join(", ")}` : "후보 사용률 그래프: 후보 없음");
    for (const p of list) {
      const row = el(document, "div", "sel-graph-row");
      row.append(el(document, "span", "sel-graph-label", p.label));
      const track = el(document, "span", "sel-graph-track");
      if (isPoint(p)) {
        const bar = el(document, "span", `sel-graph-bar ${p.graph.y <= 1 ? "ok" : "over"}`);
        bar.style.width = `${Math.min(p.graph.y / GRAPH_MAX, 1) * 100}%`;
        track.append(bar);
        row.append(track, el(document, "span", "sel-graph-y", p.graph.y.toFixed(2)));
      } else {
        row.append(track, el(document, "span", "sel-graph-y none", whyNot(p)));
      }
      box.append(row);
    }
    return box;
  }

  // ---- 편람 카드 보기(재료북·가공북·구매품북): 엔진 응답 report.card 가 있으면 항목 표 대신 카드로 그린다. 계산·환산은 없다 ----
  // 출처: OdysseySelector webapp/py/tools/_handbook.py (카드 JSON → report.card/items/matches). 도구 이름은 코드에 적지 않는다.
  const SVG_NS = "http://www.w3.org/2000/svg";
  // 그림(card.figure_svg) 허용 목록 — DOMParser 로 읽은 뒤 이 목록의 요소·속성만 새 노드로 옮긴다(innerHTML 로 넣지 않는다).
  const FIG_TAGS = new Set(["svg", "g", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "text", "tspan", "title", "desc", "defs", "linearGradient", "stop", "clipPath"]);
  const FIG_ATTRS = new Set(["viewBox", "preserveAspectRatio", "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "width", "height", "d", "points", "transform", "dx", "dy", "offset",
    "fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "stroke-dashoffset", "stroke-miterlimit", "opacity", "stop-color", "stop-opacity",
    "clip-path", "clip-rule", "clipPathUnits", "gradientUnits", "gradientTransform", "text-anchor", "dominant-baseline", "font-size", "font-family", "font-weight", "font-style", "letter-spacing", "id", "data-shade", "data-tone", "data-lit", "data-edge", "data-crease", "data-dashed"]);
  const FIG_MAX_NODES = 4000;
  let figSeq = 0;
  // 값이 바깥을 가리키면 버린다: 역슬래시(CSS 이스케이프로 url 을 숨김)·스크립트 주소·외부 글자 불러오기(@import)·태그 문자(<)는 어디서든.
  const unsafeValue = (v) => /\\|javascript:|data:|@import|</i.test(v);
  // 안쪽 참조 전체 꼴 `url(#이름)`(대소문자·공백 변형 허용).
  const INNER_URL = /^\s*url\s*\(\s*(['"]?)#([^)'"\s]+)\1\s*\)\s*$/i;
  // 속성 값 처리: url( 이 (공백·대소문자 무시) 한 번이라도 있으면 그 전체가 안쪽 참조여야 하고 id 에 접두어를 단다. 아니면 null(속성 버림).
  const figValue = (v, prefix) => {
    if (!/u\s*r\s*l\s*\(/i.test(v)) return v;
    const m = INNER_URL.exec(v);
    return m ? `url(#${prefix}${m[2]})` : null;
  };

  // 그림 글(svg) → 허용된 요소·속성만 담은 새 svg 요소. 못 읽거나 svg 가 아니면 null(그림 없이 보인다).
  function sanitizeSvg(document, text, label, parserClass) {
    const Parser = parserClass || root.DOMParser;
    if (typeof text !== "string" || !text.trim() || !Parser) return null;
    let src;
    try { src = new Parser().parseFromString(text, "image/svg+xml").documentElement; } catch { return null; }
    if (!src || src.localName !== "svg") return null;
    const prefix = `hbf${++figSeq}-`; // 한 화면에 카드가 여럿이어도 id 가 겹치거나 화면 요소 id 를 가리지 않게 접두어를 붙인다
    let count = 0;
    const copy = (n, depth) => {
      if (n.nodeType !== 1 || !FIG_TAGS.has(n.localName) || depth > 24 || ++count > FIG_MAX_NODES) return null;
      const out = document.createElementNS(SVG_NS, n.localName);
      for (const a of Array.from(n.attributes || [])) {
        const name = a.name, value = String(a.value);
        if (name === "class") {
          const keep = value.split(/\s+/).filter((c) => /^(?:mf|hb)-[\w-]*$/.test(c));
          if (keep.length) out.setAttribute("class", keep.join(" "));
        } else if (FIG_ATTRS.has(name) && !unsafeValue(value)) {
          const v = name === "id" ? prefix + value : figValue(value, prefix);
          if (v !== null) out.setAttribute(name, v);
        }
      }
      for (const c of Array.from(n.childNodes || [])) {
        if (c.nodeType === 3 && /^(?:text|tspan|title|desc)$/.test(n.localName)) out.append(document.createTextNode(c.nodeValue));
        else if (c.nodeType === 1) { const k = copy(c, depth + 1); if (k) out.append(k); }
      }
      return out;
    };
    const svg = copy(src, 0);
    if (!svg) return null;
    svg.setAttribute("class", Array.from(src.attributes || []).some((a) => a.name === "viewBox") ? "mf-svg hb-svg" : "mf-svg hb-svg hb-svg-fixed"); // viewBox 가 없으면 비율을 지켜 줄이지 못한다(CSS 가 그림 칸 안에서 옆으로 밀게)
    svg.setAttribute("role", "img");
    if (label) svg.setAttribute("aria-label", label);
    return svg;
  }

  // 카드 자료가 모양이 틀려도 그리기가 멈추지 않게: 모양이 맞는 값·줄만 그리고 틀린 것은 건너뛴다. 부분마다 try 로 한 번 더 막는다.
  const arr = (x) => (Array.isArray(x) ? x : []);
  const isObj = (x) => !!x && typeof x === "object" && !Array.isArray(x);
  const txt = (v) => (typeof v === "string" || typeof v === "number" ? String(v) : "");
  const part = (f) => { try { return f(); } catch { return null; } };

  // 근거 확인 전 칩(refs[i].checked 가 false 일 때만).
  const unchecked = (document, card, i) => { const r = card.refs && card.refs[i]; return isObj(r) && r.checked === false ? el(document, "span", "chip v-checking", "확인 전") : null; };

  function drawCardList(document, title, lines) {
    const ls = arr(lines).map(txt).filter(Boolean);
    if (!ls.length) return null;
    const box = el(document, "div", "hb-list");
    box.append(el(document, "h4", "hb-sub", title));
    const ul = el(document, "ul", "hb-ul");
    for (const t of ls) ul.append(el(document, "li", "", t));
    box.append(ul);
    return box;
  }

  // 같은 글인지 보는 눈금: 공백·가운뎃점·줄표·밑줄을 무시하고 대소문자를 합친다(카드 머리의 되풀이 줄이기용).
  const same = (a, b) => { const k = (x) => txt(x).replace(/[\s·\-—_]+/g, "").toLowerCase(); return !!k(a) && k(a) === k(b); };

  // 표 아래 '기호' 줄(R0737 1a): 구매품북 카드 표의 `symbols`(열·기호·이름·단위·근거·ai)를 선정기 `_handbook.symbols_line` 과 같은 글로 읽는다 —
  // "기호 없음 — 열 이름 그대로 읽는다"(모든 항목 col "*") 또는 "<기호> <이름> (<단위>)[ [AI 제안]] · …". 없거나 비면(옛 카드) null. 모양이 틀린 항목은 건너뛴다.
  const SYM_NONE = "기호 없음 — 열 이름 그대로 읽는다";
  const AI_TAG = "[AI 제안]";
  function symbolParts(symbols) {
    const es = arr(symbols).filter((e) => e && typeof e === "object" && !Array.isArray(e));
    if (!es.length) return null;
    if (es.every((e) => txt(e.col) === "*")) return [{ text: SYM_NONE, ai: false }];
    return es.map((e) => {
      const unit = txt(e.unit);
      return { text: [txt(e.sym), txt(e.name)].filter(Boolean).join(" ") + (unit ? ` (${unit})` : ""), ai: !!e.ai };
    }).filter((p) => p.text.trim());
  }
  function symbolsLine(symbols) {
    const ps = symbolParts(symbols);
    return ps && ps.length ? ps.map((p) => p.text + (p.ai ? ` ${AI_TAG}` : "")).join(" · ") : "";
  }
  // 화면·인쇄 공용: 머리말 '기호' + 항목들, [AI 제안] 은 따로 보이는 표지(.hb-ai)로. 글자만 이으면 symbolsLine 앞에 '기호 ' 를 붙인 글과 같다.
  function drawSymbols(document, symbols, explain = EXPLAIN) {
    const ps = symbolParts(symbols);
    if (!ps || !ps.length) return null;
    const p = el(document, "p", "hb-sym");
    p.append(el(document, "span", "hb-sym-h", "기호 "));
    ps.forEach((x, i) => {
      if (i) p.append(" · ");
      p.append(x.text);
      if (x.ai && explain) { p.append(" "); p.append(el(document, "span", "hb-ai", AI_TAG)); }
    });
    return p;
  }

  // 줄 판정(R0737 1b): 선정기가 구매품북 베어링 카드 표에 붙이는 `marks`(줄별 충족·미달·판정 못 함)·`mark_parts`({life·speed·static})·`mark_notes`(줄별 한 줄 근거)·`calc`(열 이름 + 줄별 값).
  // 상태는 색만으로 주지 않고 글자·기호를 같이 쓴다: 충족 ✓ · 미달 ✗ · 판정 못 함 –(그 밖의 글도 –).
  const JUDGE = { "충족": ["ok", "✓"], "미달": ["ng", "✗"] };
  const judgeOf = (m) => JUDGE[txt(m)] || ["na", "–"];
  const PART_NAMES = [["life", "수명"], ["speed", "속도"], ["static", "정적"]];
  const judgeText = (m) => `${judgeOf(m)[1]} ${txt(m) || "판정 못 함"}`;
  const partsText = (parts) => (isObj(parts) ? PART_NAMES.filter(([k]) => txt(parts[k])).map(([k, n]) => `${n} ${judgeText(parts[k])}`).join(" · ") : "");
  const judgeChip = (document, m) => el(document, "span", `hb-j hb-j-${judgeOf(m)[0]}`, judgeText(m));
  // 판정 칸: 화면(live)은 줄 판정 글자 하나를 누르면(키보드 가능) 세 갈래·근거 한 줄이 펼치고, 인쇄는 전부 이어서 찍는다.
  function drawJudgeCell(document, mark, parts, note, live, explain = EXPLAIN) {
    const td = el(document, "td", "hb-judge");
    const pt = partsText(parts);
    const detail = [pt, txt(note)].filter(Boolean); // 줄별 근거 글(mark_notes)은 '판정 못 함' 사유라 숨기지 않는다(결함 찾기 1회차 3)
    if (!detail.length) { td.append(judgeChip(document, mark)); return td; }
    if (live) {
      const det = el(document, "details", "hb-why");
      const sum = el(document, "summary", "hb-why-sum");
      sum.append(judgeChip(document, mark));
      det.append(sum);
      det.addEventListener("click", (e) => { if (e && e.stopPropagation) e.stopPropagation(); }); // 줄 전체를 누르면 쓴 줄 표시가 바뀌는 표에서 이 펼침은 따로
      for (const t of detail) det.append(el(document, "p", "hb-why-t", t));
      td.title = pt;
      td.append(det);
    } else {
      td.append(judgeChip(document, mark));
      for (const t of detail) td.append(el(document, "p", "hb-why-t", t));
    }
    return td;
  }
  // 표 `calc` 열: 열 이름·줄 수가 맞는 것만(모양이 틀리면 없는 것으로). 값 null 은 '–'.
  function calcColumns(t) {
    const c = t.calc;
    if (!isObj(c) || !Array.isArray(c.columns) || !Array.isArray(c.rows)) return [];
    return c.columns.map((name, i) => ({ name: txt(name), at: i }));
  }
  // 숫자 꼴(R0737 polish): 천 단위 쉼표, 1000 이상은 정수·그 밑은 소수 셋까지(결론 줄 "24,329" 와 같은 꼴). 맨 숫자 글만 다듬고 단위·식이 낀 글은 그대로.
  const GROUP = new Intl.NumberFormat("en-US", { maximumFractionDigits: 3 });
  const GROUP_INT = new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 });
  const numShow = (n) => (Number.isFinite(n) ? (Math.abs(n) >= 1000 ? GROUP_INT : GROUP).format(n) : String(n));
  const BARE_NUM = /^-?(0|[1-9]\d*)(\.\d+)?$/;
  const bareNum = (s) => (BARE_NUM.test(s) ? numShow(Number(s)) : s);
  const calcCell = (v) => (v === null || v === undefined || v === "" ? "–" : typeof v === "number" ? numShow(v) : bareNum(txt(v)));

  // 카드 위 계산 요약: 항목 bk_*(하중·계수·P·필요 C·판정 개수)를 한 줄로, bk_none 은 근거 없음 한 줄, bk_basis 는 '계산 근거' 접힘. 없으면 null(입력이 없으면 응답에 새 키가 없다).
  function drawCalc(document, items, live, explain = EXPLAIN) {
    const bk = items.filter((i) => txt(i.key).startsWith("bk_") && txt(i.key) !== "bk_basis");
    const basis = items.find((i) => txt(i.key) === "bk_basis");
    if (!bk.length && !basis) return null;
    if (!explain && !bk.length) return null; // 숨기면 계산 근거만 있는 구역은 빈 구역이 된다(결함 찾기 1회차 5)
    const box = el(document, "section", "hb-calc");
    box.setAttribute("aria-label", "하중·상황 계산");
    for (const i of bk.filter((x) => txt(x.key) === "bk_none")) {
      box.append(el(document, "p", "hb-calc-none", [txt(i.name), txt(i.value_text)].filter(Boolean).join(" — ") + (explain && txt(i.note) ? `. ${txt(i.note)}` : "")));
    }
    const vals = bk.filter((x) => txt(x.key) !== "bk_none");
    if (vals.length) {
      const p = el(document, "p", "hb-calc-line");
      vals.forEach((i, n) => {
        if (n) p.append(" · ");
        p.append(`${txt(i.name)} ${txt(i.value_text)}${txt(i.unit) ? ` ${txt(i.unit)}` : ""}`);
      });
      box.append(p);
    }
    if (basis && explain && txt(basis.value_text)) { // 계산 근거는 풀이 글
      if (live) {
        const det = el(document, "details", "hb-calc-basis");
        det.append(el(document, "summary", "hb-calc-basis-sum", "계산 근거"));
        det.append(el(document, "p", "hb-note", txt(basis.value_text)));
        if (txt(basis.note)) det.append(el(document, "p", "hb-note", txt(basis.note)));
        box.append(det);
      } else {
        box.append(el(document, "p", "hb-note", `계산 근거: ${txt(basis.value_text)}`));
        if (txt(basis.note)) box.append(el(document, "p", "hb-note", txt(basis.note)));
      }
    }
    return box;
  }

  // 큰 표: 처음에는 HB_ROWS 줄만 보이고 나머지는 '펼치기'(화면만 — 인쇄 화면은 이 CSS 를 안 불러 전부 찍힌다). 열이 칸보다 넓으면 '열 N개 중 M개 보임' 안내와 가장자리 흐림(화면에서 잰 뒤에만 나타남).
  const HB_ROWS = 5;

  // 옆으로 미는 칸: 넘칠 때만 안내 글·키보드 초점·가장자리 흐림(data-edge l/r)을 켠다. 크기는 그려진 뒤에야 알 수 있어 ResizeObserver(없으면 건너뜀)와 scroll 로 갱신한다.
  function watchScroll(scroll, table, hint, label, RO, skip = 0) {
    const update = () => {
      const w = scroll.clientWidth, over = scroll.scrollWidth > w + 1;
      hint.hidden = !over;
      if (!over) { scroll.removeAttribute("data-edge"); scroll.removeAttribute("tabindex"); return; }
      const cells = Array.from((table.children[0] && table.children[0].children) || []).slice(skip); // skip: 앞쪽 도우미 열(쓴 줄 체크·빼기 단추)은 열 수에서 뺀다
      const left = scroll.scrollLeft;
      // 굴림 칸 기준으로 잰다: offsetLeft 는 offsetParent(두 칸 배치에서는 굴림 칸 밖의 목록 칸 폭만큼 밀린 곳) 기준이라 쓰지 않는다.
      const box = scroll.getBoundingClientRect();
      let seen = 0;
      for (const c of cells) { const r = c.getBoundingClientRect(); if (r.left >= box.left - 1 && r.right <= box.left + w + 1) seen += 1; }
      hint.textContent = `열 ${cells.length}개 중 ${Math.max(seen, 1)}개 보임 — 옆으로 밀어 보세요`;
      scroll.tabIndex = 0; // 키보드로도 밀 수 있게
      const edge = `${left > 1 ? "l" : ""}${left + w < scroll.scrollWidth - 1 ? "r" : ""}`;
      if (edge) scroll.setAttribute("data-edge", edge); else scroll.removeAttribute("data-edge");
    };
    scroll.setAttribute("role", "region");
    scroll.setAttribute("aria-label", label);
    scroll.addEventListener("scroll", update);
    if (RO) {
      let seen = false;
      const ro = new RO(() => { if (scroll.isConnected === false) { if (seen) ro.disconnect(); return; } seen = true; update(); });
      ro.observe(scroll);
    }
    return update;
  }

  // ── 쓴 줄 증빙(R0685 3차, 사용자 2026-11-24): 카드 표의 줄을 '쓴 줄'로 표시하면 그 줄의 스냅숏이 영역에 저장된다(set_selector_evidence). 찾는 순서·낱말은 내보내기(pad-file export/selector.rs)와 같다.
  // 스냅숏 한 항목 = {table(제목), table_index(순번), row(줄 번호), columns, cells} — 칸 값은 글 그대로. 화면이 값을 새로 만들지 않는다: 표시할 때 지금 표의 값을 그대로 옮기고, 지금 팩 값이 달라져도 조용히 바꾸지 않는다.
  const EV_CHECK = "확인 필요 — 팩의 지금 값과 다릅니다";
  const EV_HINT = "쓴 줄을 누르면 근거로 남습니다";
  const cellsOf = (row) => arr(row).map(txt);
  const sameCells = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
  const natural = (n) => (Number.isInteger(n) && n >= 0 ? n : 0);
  function readUsed(u) {
    if (!isObj(u) || !Array.isArray(u.cells) || !Array.isArray(u.columns)) return null;
    return { table: txt(u.table), table_index: natural(u.table_index), row: natural(u.row), columns: u.columns.map(txt), cells: u.cells.map(txt) };
  }
  // 쓴 줄이 가리키는 표: 제목이 있으면 제목(같은 제목이 여럿이면 순번이 맞는 쪽 먼저), 제목이 없으면 순번. 없으면 -1.
  function locateTable(u, tables) {
    if (!u.table) return u.table_index < tables.length ? u.table_index : -1;
    const same = (i) => txt(tables[i].title) === u.table;
    if (u.table_index < tables.length && same(u.table_index)) return u.table_index;
    return tables.findIndex((_, i) => same(i));
  }
  // 그 표에서 스냅숏과 칸 값이 같은 줄: `row` 자리 먼저, 아니면 칸이 모두 같은 줄. 없으면 -1(값이 바뀜).
  function locateRow(u, t) {
    const rows = arr(t.rows);
    const eq = (r) => Array.isArray(r) && sameCells(cellsOf(r), u.cells);
    return eq(rows[u.row]) ? u.row : rows.findIndex(eq);
  }
  // raw = {used, reason, draft, onUsed(다음 목록), onReason(글), onDraft(글)}. 같은 줄을 두 번 적은 항목은 한 번만. entries[k] 는 used[k] 가 지금 표의 어디(n 표·i 줄)에 닿는지.
  function evidenceOf(raw, tables) {
    const seen = new Set(), used = [];
    for (const u of arr(raw.used)) {
      const r = readUsed(u), k = r && JSON.stringify(r);
      if (r && !seen.has(k)) { seen.add(k); used.push(r); }
    }
    const entries = used.map((u) => { const n = locateTable(u, tables); return { u, n, i: n >= 0 ? locateRow(u, tables[n]) : -1 }; });
    const ev = { used, entries, reason: txt(raw.reason), draft: typeof raw.draft === "string" ? raw.draft : null, editable: typeof raw.onUsed === "function", onUsed: raw.onUsed, onReason: raw.onReason, onDraft: raw.onDraft };
    ev.forTable = (n, t) => ({
      count: entries.filter((e) => e.n === n).length,
      rows: new Set(entries.filter((e) => e.n === n && e.i >= 0).map((e) => e.i)),
      toggle: ev.editable ? (i, on) => ev.onUsed(on
        ? [...used, { table: txt(t.title), table_index: n, row: i, columns: arr(t.columns).map(txt), cells: cellsOf(arr(t.rows)[i]) }]
        : used.filter((_, k) => !(entries[k].n === n && entries[k].i === i))) : null,
    });
    return ev;
  }

  // 표 하나. 머리 줄(제목·칩)은 제목이 카드 제목과 같거나 비면 만들지 않는다 — '사용자 편람 표'·'확인 전' 칩은 카드 머리에 한 번만 나온다(drawCard).
  // opts.tablesOpen(Map) 은 펼침을 다시 그려도 유지하게 바깥이 쥐고, opts.onTable(key, open) 으로 알린다.
  // tev(쓴 줄 정보, evidenceOf().forTable): 화면 — 쓴 줄이 있는 표는 '표 펼치기' 한 줄로 접히고(키 `<표 키>!`), 펼쳐도 처음 HB_ROWS 줄 밖의 쓴 줄은 늘 보이며, 줄마다 체크 상자(toggle 이 있을 때)가 붙는다.
  // 인쇄 — 쓴 줄이 있는 표는 전체 대신 줄 수만 밝힌다(내보내기와 같은 글, 쓴 줄은 카드 머리 아래 '쓴 값').
  // 표 note 가 이 글로 시작하면 증빙의 경고라 접지 않고 표 바로 아래에 늘 보인다(쓴 줄이 있어 표가 접힌 때·인쇄 포함). 카드 자료(편람 변환기)가 쓰는 약속이다.
  const NOTE_WARN = "원본 값 확인 필요";
  // bv(판 카드의 거른 모습, 보드 2단계 — board.js selBoard 가 만든다): { rows: Set(보일 줄 번호), cols: [보일 열 번호], chips: 칩 줄 요소|null, hide, pinAt, onPin(i) }.
  // 있으면 쓴 줄로 표를 접지 않고(거르기가 그 일을 한다) 줄마다 별표(쓴 줄)·고정(표 한 구간) 단추를 단다 — 줄 누르기로 쓴 줄을 바꾸지 않는다(판에서 끌다 잘못 누르지 않게).
  function drawCardTable(document, card, t, opts = {}, key = "", tev = null, bv = null) {
    if (bv && bv.hide) return null; // 다른 표의 한 구간만 보는 중(쓴 줄도 없음)
    const box = el(document, "div", "hb-table");
    const title = txt(t.title);
    if (title && !same(title, card.title)) {
      const head = el(document, "div", "hb-table-head");
      head.append(el(document, "span", "hb-table-title", title));
      box.append(head);
    }
    const allRows = arr(t.rows);
    let noteCls = txt(t.note).startsWith(NOTE_WARN) ? "hb-note hb-note-warn" : "hb-note";
    // 화면(opts.seen 이 있을 때)만: 한 카드 안에서 앞 표와 똑같은 note 는 온전한 글을 첫 표에만 두고 뒤 표는 짧은 표시 한 줄로 줄인다(경고 색은 그대로). 인쇄·내보내기는 표마다 온전히(증빙).
    let noteText = txt(t.note);
    if (noteText && opts.seen) {
      if (opts.seen.has(noteText)) { noteText = noteCls === "hb-note" ? "위 표와 같은 설명" : "위 표와 같은 주의"; noteCls += " hb-note-same"; }
      else opts.seen.add(noteText);
    }
    const keep = !!tev && tev.count > 0 && !bv;
    if (keep && opts.pick && noteCls.includes("hb-note-warn")) box.dataset.keepnote = "1"; // 카드의 '고른 것만 보기' 접힘에서도 이 표의 경고 note 는 보인다(CSS)
    if (keep && !opts.pick) { // 인쇄: 쓴 줄이 있는 표는 줄 수만
      box.append(el(document, "p", "hb-subset", `전체 ${allRows.length}줄 가운데 쓴 줄 ${tev.count}줄만 옮겼습니다`));
      if (noteText) box.append(el(document, "p", noteCls, noteText));
      return box;
    }
    const cols = arr(t.columns).map(txt);
    const colAt = bv ? bv.cols.filter((i) => i < cols.length) : cols.map((_, i) => i); // 보일 열 번호
    const one = cols.length === 1; // 글 줄 표(열 하나): 칸 글을 줄바꿈해 끝까지 읽히게 하고 옆 굴림·안내·흐림은 없다
    const scroll = el(document, "div", one ? "hb-scroll hb-one" : "hb-scroll");
    const table = el(document, "table", "hb-grid");
    table.ariaLabel = title || txt(card.title);
    const pickable = !!tev && !!tev.toggle; // 줄마다 체크 상자 열
    const tools = !!bv && (pickable || !!bv.onPin); // 판 카드: 별표·고정 단추 열
    const judged = Array.isArray(t.marks) && t.marks.length > 0; // 줄 판정(R0737 1b): 없으면 예전 표 그대로
    const calcCols = judged ? calcColumns(t) : [];
    if (cols.some((c) => c.trim())) { // 열 이름이 전부 비면 머리 줄을 만들지 않는다(빈 줄이 얇은 띠로 보였다)
      const tr = el(document, "tr", "sel-head");
      if (pickable || tools) { const th = el(document, "th", "hb-pick-h"); th.scope = "col"; th.append(el(document, "span", "hb-sr", bv ? "쓴 줄·한 구간" : "쓴 줄")); tr.append(th); }
      for (const i of colAt) { const th = el(document, "th", "", cols[i]); th.scope = "col"; tr.append(th); }
      if (judged) { const th = el(document, "th", "", "판정"); th.scope = "col"; tr.append(th); }
      for (const c of calcCols) { const th = el(document, "th", "", c.name); th.scope = "col"; tr.append(th); }
      table.append(tr);
    }
    const rows = allRows.map((row, idx) => ({ row, idx })).filter((r) => Array.isArray(r.row) && (!bv || bv.rows.has(r.idx)));
    // 판 카드: 거르지 않은 큰 표는 문서 화면처럼 처음 HB_ROWS 줄 + 펼치기(200장 판에서 큰 표를 다 그리면 열기·휠이 느려진다 — 실측은 보드 설계서 11절), 칩으로 거르면 남은 줄 전부
    const fold = rows.length > HB_ROWS && !!opts.pick && (!bv || rows.length === allRows.filter(Array.isArray).length);
    rows.forEach(({ row, idx }, n) => {
      const marked = !!tev && tev.rows.has(idx);
      const r = el(document, "tr", `${fold && n >= HB_ROWS && !marked ? "hb-more" : ""}${marked ? " hb-marked" : ""}${pickable && !bv ? " hb-pickable" : ""}`.trim()); // 쓴 줄은 접힌 자리에서도 보인다
      if (tools) {
        const td = el(document, "td", "hb-pick hb-tools");
        const name = `${idx + 1}번째 줄${txt(row[0]) ? `(${txt(row[0])})` : ""}`;
        if (pickable) {
          const star = el(document, "button", `hb-star${marked ? " on" : ""}`, marked ? "★" : "☆");
          star.type = "button";
          star.dataset.mark = `${key}:${idx}`; // 다시 그린 뒤 초점을 되살리는 열쇠(app.js paintSel)
          star.setAttribute("aria-pressed", String(marked));
          star.setAttribute("aria-label", `쓴 줄 별표 — ${name}`);
          star.title = marked ? "쓴 줄 별표 빼기" : "쓴 줄로 별표(그때 값이 증빙으로 남습니다)";
          star.addEventListener("click", () => tev.toggle(idx, !marked));
          td.append(star);
        }
        if (bv.onPin) {
          const on = bv.pinAt === idx;
          const pin = el(document, "button", `hb-pin${on ? " on" : ""}`, on ? "◉" : "○");
          pin.type = "button";
          pin.setAttribute("aria-pressed", String(on));
          pin.setAttribute("aria-label", `${on ? "표 전체 보기" : "이 줄만 보기"} — ${name}`);
          pin.title = on ? "표 전체 보기" : "이 줄만 보기(표 한 구간)";
          pin.addEventListener("click", () => bv.onPin(idx));
          td.append(pin);
        }
        r.append(td);
      } else if (pickable) {
        const td = el(document, "td", "hb-pick");
        const cb = el(document, "input", "hb-mark");
        cb.type = "checkbox";
        cb.checked = marked;
        cb.dataset.mark = `${key}:${idx}`; // 다시 그린 뒤 초점을 되살리는 열쇠(app.js paintSel)
        cb.setAttribute("aria-label", `쓴 줄로 표시 — ${n + 1}번째 줄${txt(row[0]) ? `(${txt(row[0])})` : ""}`);
        const flip = (on) => tev.toggle(idx, on);
        cb.addEventListener("change", () => flip(!!cb.checked));
        r.addEventListener("click", (e) => { if (e && e.target === cb) return; flip(!marked); }); // 줄 어디를 눌러도 같다(체크 상자는 자기 change 로)
        td.append(cb);
        r.append(td);
      }
      for (const i of colAt) r.append(el(document, "td", "", txt(row[i])));
      if (judged) {
        r.append(drawJudgeCell(document, t.marks[idx], arr(t.mark_parts)[idx], arr(t.mark_notes)[idx], !!opts.pick, explainOf(opts)));
        const cv = arr(arr(t.calc && t.calc.rows)[idx]);
        for (const c of calcCols) r.append(el(document, "td", "hb-calc-v", calcCell(cv[c.at])));
      }
      table.append(r);
    });
    scroll.append(table);
    const hint = el(document, "p", "hb-hint");
    hint.hidden = true;
    hint.setAttribute("role", "status");
    const live = !!opts.pick; // 화면(목록을 청한 그리기)만: 인쇄는 접지도 재지도 않고 표를 전부 찍는다
    const local = new Map(); // 바깥 Map 이 없어도(시험·단독 그리기) 이 표 안에서는 눌러 접고 펼친다
    const isOpen = (k) => (local.has(k) ? local.get(k) : !!(opts.tablesOpen && opts.tablesOpen.get(k)));
    let gate = null;
    const paint = () => { // 두 접힘이 한 상자의 class 하나를 나눠 쓴다: open(5줄 밖 펼침)·gated(쓴 줄 있는 표를 한 줄로 접음)
      box.className = `hb-table${isOpen(key) ? " open" : ""}${keep && !isOpen(`${key}!`) ? " gated" : ""}`;
      if (gate) {
        gate.setAttribute("aria-expanded", String(isOpen(`${key}!`)));
        gate.textContent = isOpen(`${key}!`) ? "표 접기" : `전체 ${allRows.length}줄 · 쓴 줄 ${tev.count} — 표 펼치기`;
      }
      if (fold) {
        btn.setAttribute("aria-expanded", String(isOpen(key)));
        btn.textContent = isOpen(key) ? `처음 ${HB_ROWS}줄만 보기` : `나머지 ${rows.length - HB_ROWS}줄 펼치기 (전체 ${rows.length}줄)`;
      }
    };
    const toggleKey = (k) => { const open = !isOpen(k); local.set(k, open); if (opts.onTable) opts.onTable(k, open); paint(); };
    let btn = null;
    if (keep) {
      gate = el(document, "button", "hb-gate");
      gate.type = "button";
      gate.addEventListener("click", () => toggleKey(`${key}!`));
      box.append(gate);
    }
    if (bv && bv.chips) box.append(bv.chips);
    box.append(scroll);
    if (live) box.append(hint);
    const sym = drawSymbols(document, t.symbols, explainOf(opts));
    if (sym) box.append(sym); // 표 바로 아래(접는 단추보다 위). 쓴 줄로 접힌 표(.gated)에서는 표와 함께 접힌다
    if (live && !one) watchScroll(scroll, table, hint, `${title || txt(card.title)} 표`, opts.ResizeObserver || root.ResizeObserver, pickable || tools ? 1 : 0);
    if (fold) {
      btn = el(document, "button", "hb-fold");
      btn.type = "button";
      btn.addEventListener("click", () => toggleKey(key));
      box.append(btn);
    }
    paint();
    if (noteText) { const note = el(document, "p", noteCls, noteText); if (opts.notes && !noteCls.includes("hb-note-warn")) opts.notes.push(note); else box.append(note); } // 화면에서는 표 아래 설명이 카드의 '자세히' 안으로 간다
    return box;
  }

  // '쓴 값'(카드 머리 아래): 쓴 줄을 표별로 — 표 제목 + 열 이름 + 그 줄(줄 번호순). 화면에는 줄마다 '빼기'(저장된 목록에서 그 항목을 뺀 목록으로 op), 지금 팩의 표에서 못 찾은(값이 바뀐·줄이 없는) 줄은 경고 칩.
  // tables 가 null 이면(계산 도구 영역 — 카드 표가 없다) 확인하지 않는다. 같은 표 판정은 표 제목·순번·열 이름이 모두 같은 것(내보내기와 같다).
  function drawUsedBox(document, ev, opts, check) {
    if (!ev.entries.length) return null;
    const live = !!opts.pick;
    const box = el(document, "section", "hb-used");
    box.setAttribute("aria-label", "쓴 값");
    box.append(el(document, "h4", "hb-sub", "쓴 값"));
    const groups = [];
    ev.entries.forEach((e, k) => {
      const g = groups.find((x) => x[0].u.table === e.u.table && x[0].u.table_index === e.u.table_index && sameCells(x[0].u.columns, e.u.columns));
      if (g) g.push({ ...e, k }); else groups.push([{ ...e, k }]);
    });
    for (const g of groups) {
      g.sort((a, b) => a.u.row - b.u.row);
      const wrap = el(document, "div", "hb-used-group");
      wrap.append(el(document, "div", "hb-used-title", g[0].u.table || `표 ${g[0].u.table_index + 1}`));
      const one = g[0].u.columns.length === 1; // 열 하나(글 줄 표)는 줄바꿈하고 옆 굴림 안내를 달지 않는다
      const scroll = el(document, "div", one ? "hb-scroll hb-one" : "hb-scroll");
      const table = el(document, "table", "hb-grid hb-used-grid");
      table.ariaLabel = `쓴 값 — ${g[0].u.table || `표 ${g[0].u.table_index + 1}`}`;
      const removable = live && ev.editable;
      if (g[0].u.columns.some((c) => c.trim())) {
        const tr = el(document, "tr", "sel-head");
        if (removable) { const th = el(document, "th", "hb-pick-h"); th.scope = "col"; th.append(el(document, "span", "hb-sr", "빼기")); tr.append(th); }
        for (const c of g[0].u.columns) { const th = el(document, "th", "", c); th.scope = "col"; tr.append(th); }
        table.append(tr);
      }
      const stale = [];
      for (const e of g) {
        const bad = check && (e.n < 0 || e.i < 0);
        const tr = el(document, "tr", bad ? "hb-stale" : "");
        if (removable) {
          const td = el(document, "td", "hb-pick");
          const x = el(document, "button", "hb-x", "빼기");
          x.type = "button";
          x.setAttribute("aria-label", `쓴 줄 빼기 — ${e.u.row + 1}번째 줄${e.u.cells[0] ? `(${e.u.cells[0]})` : ""}`);
          x.addEventListener("click", () => ev.onUsed(ev.used.filter((_, k) => k !== e.k)));
          td.append(x);
          tr.append(td);
        }
        for (const c of e.u.cells) tr.append(el(document, "td", "", c));
        table.append(tr);
        if (bad) stale.push(e);
      }
      scroll.append(table);
      wrap.append(scroll);
      if (live && !one) {
        const hint = el(document, "p", "hb-hint");
        hint.hidden = true;
        hint.setAttribute("role", "status");
        wrap.append(hint);
        watchScroll(scroll, table, hint, `쓴 값 ${g[0].u.table || `표 ${g[0].u.table_index + 1}`}`, opts.ResizeObserver || root.ResizeObserver, removable ? 1 : 0);
      }
      for (const e of stale) {
        const line = el(document, "div", "hb-stale-line");
        line.append(el(document, "span", "chip v-checking", EV_CHECK), el(document, "span", "", ` ${e.u.row + 1}번째 줄${e.u.cells[0] ? `(${e.u.cells[0]})` : ""}`));
        wrap.append(line);
      }
      box.append(wrap);
    }
    return box;
  }

  // 선정 이유 한 줄. 화면(편집 가능)은 입력 칸 — 확정(blur·Enter)할 때 ev.onReason, 치는 동안은 ev.onDraft 로 바깥이 글을 쥐어 다시 그려도 잃지 않는다. 인쇄·읽기 전용은 글만(비면 없음).
  function drawReason(document, ev, opts) {
    if (!(opts.pick && ev.editable && ev.onReason)) return ev.reason.trim() ? el(document, "p", "hb-reason", `선정 이유: ${ev.reason.trim()}`) : null;
    const line = el(document, "label", "hb-reason-field");
    line.append(el(document, "span", "hb-reason-l", "선정 이유"));
    const input = el(document, "input", "hb-reason-in");
    input.type = "text";
    input.placeholder = "왜 이 값을 골랐는지 한 줄";
    input.setAttribute("aria-label", "선정 이유");
    input.value = ev.draft !== null ? ev.draft : ev.reason;
    input.addEventListener("input", () => { if (ev.onDraft) ev.onDraft(input.value); });
    let sent = ev.reason.trim(); // Enter 뒤 blur 가 또 와도 같은 글은 한 번만 보낸다
    const done = () => { const v = input.value.trim(); if (v !== sent) { sent = v; ev.onReason(v); } else if (ev.onDraft) ev.onDraft(null); };
    input.addEventListener("blur", done);
    input.addEventListener("keydown", (e) => { if (e && e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); done(); } });
    line.append(input);
    return line;
  }

  // 카드 하나. 인쇄(opts.pick 없음)는 제3자가 읽는 증빙이라 전부 펼쳐 이 순서로 찍는다: 제목·그룹·분류 → (찾기 조건 경고) → 그림 → 요약 → 설명 → 장점·단점·쓰는 곳 → 수치 → 표 → 어긋난 값(편람·출처 둘 다) → 근거.
  // 화면(opts.pick 있음)은 쓰는 사람용 '간추린 카드'다: 머리(제목·칩·어긋난 값 N 칩)·그림·요약·수치 처음 FACTS_SHOWN 줄·'자세히' 하나(설명·장점/단점/쓰는 곳·나머지 수치·표 아래 설명·어긋난 값 상세)·표(처음 HB_ROWS 줄)·근거 한 줄 요약(누르면 목록).
  // 펼침은 opts.cardOpen(Map `<카드 id>:more|refs` → 펼침)·opts.onCard(키, 펼침)로 바깥이 쥔다(저장 안 함). 값·글은 지어 넣지 않고 있는 것을 접기만 한다.
  // 분류 글·찾기 조건 경고는 엔진이 항목(`attrs`·`sel` 의 note)으로 준다(분류 id → 한국어 이름은 엔진 몫).
  const FACTS_SHOWN = 4;
  function drawCard(document, report, opts = {}) {
    const card = report && report.card;
    if (!isObj(card)) return null;
    const live = !!opts.pick;
    const box = el(document, "article", `hb-card${opts.unsure ? " unsure" : ""}`);
    const items = arr(report.items).filter(isObj);
    const head = el(document, "header", "hb-head");
    const title = el(document, "h3", "hb-title", txt(card.title));
    title.tabIndex = -1; // 목록에서 고른 뒤 카드로 초점을 옮기는 자리
    head.append(title);
    if (txt(card.group)) head.append(el(document, "span", "chip hb-group", txt(card.group)));
    // '사용자 편람 표'·'확인 전' 은 표마다가 아니라 카드 머리에 한 번만.
    const tables = arr(card.tables).filter(isObj);
    if (tables.some((t) => t.from_user)) head.append(el(document, "span", "chip v-user", "사용자 편람 표"));
    if (tables.some((t) => unchecked(document, card, t.ref))) head.append(el(document, "span", "chip v-checking", "확인 전"));
    const conflicts = arr(card.conflicts).filter(isObj);
    const key = (k) => `${txt(card.id)}:${k}`;
    // 접힘 하나 만들기: 펼침은 바깥이 쥐고(opts.cardOpen), 바뀌면 opts.onCard 로 알린다.
    const fold = (k, cls, summary) => {
      const det = el(document, "details", cls);
      det.open = !!(opts.cardOpen && opts.cardOpen.get(key(k)));
      det.addEventListener("toggle", () => { if (opts.onCard) opts.onCard(key(k), det.open); });
      det.append(el(document, "summary", `${cls}-sum`, summary));
      return det;
    };
    // '고른 것만 보기'(쓴 줄이 있는 카드의 화면): 쓴 값·선정 이유·근거 밖의 나머지(그림·요약·수치·'자세히'·표)를 접는다. 키 `<카드 id>:used` → 펼침(없으면 접힘).
    let restOpen = !!(opts.cardOpen && opts.cardOpen.get(key("used")));
    let syncRest = () => {};
    const keepOpen = (open) => { restOpen = open; if (opts.onCard) opts.onCard(key("used"), open); syncRest(); };
    let more = null; // 화면의 '자세히' — 만들 내용이 있을 때만 아래서 단다
    if (live && conflicts.length) { // 어긋난 값이 있으면 머리에 늘 보이는 칩, 누르면 '자세히'를 펼치고 상세로 간다
      const chip = el(document, "button", "chip v-checking hb-conflict-chip", `어긋난 값 ${conflicts.length}`);
      chip.type = "button";
      chip.addEventListener("click", () => {
        if (!more) return;
        keepOpen(true);
        more.open = true;
        const at = more.querySelector && more.querySelector(".hb-conflicts");
        if (at && at.scrollIntoView) at.scrollIntoView({ block: "nearest" });
      });
      head.append(chip);
    }
    // 분류 줄은 칩(그룹)과 같은 말이면 한 번만 — 항목 글은 "분류 <값>" 꼴로 온다.
    const attrs = items.find((i) => i.key === "attrs");
    if (attrs && txt(attrs.value_text) && !same(txt(attrs.value_text).replace(/^분류\s*/, ""), card.group)) head.append(el(document, "div", "hb-attrs", txt(attrs.value_text)));
    const sel = items.find((i) => i.key === "sel");
    if (sel && txt(sel.note)) head.append(el(document, "div", "hb-offcond", txt(sel.note)));
    box.append(head);
    const explain = explainOf(opts);
    const calcBox = drawCalc(document, items, live, explain);
    if (calcBox) box.append(calcBox);
    const build = (f) => part(f) || null;
    // 쓴 줄 증빙(opts.evidence 가 있을 때): 카드 머리 바로 아래 — '쓴 값'(쓴 줄 스냅숏)과 선정 이유 한 줄. 인쇄도 같은 자리에 찍는다.
    // 쓴 줄을 체크·빼기 하는 조작을 한 카드는 '펼침'으로 둔다 — 첫 줄을 체크하자마자 표가 접히면 둘째 표에서 고를 수 없다.
    const rawEv = live && opts.evidence && typeof opts.evidence.onUsed === "function" ? { ...opts.evidence, onUsed: (next) => { keepOpen(true); opts.evidence.onUsed(next); } } : opts.evidence;
    const ev = rawEv ? evidenceOf(rawEv, tables) : null;
    if (ev) box.append(...[build(() => drawUsedBox(document, ev, opts, true)), build(() => drawReason(document, ev, opts))].filter(Boolean));
    const sink = live ? el(document, "div", "hb-rest") : box; // 화면: 접힘 대상은 한 상자에 모은다(접을 일이 없으면 아래서 풀어 카드에 바로 둔다)
    // 그림 칸: 3D 등각 그림(figure_svg) 과 2D 치수 그림(figure_dims_svg, R0737 1a)을 같은 정화 경로(sanitizeSvg)로 그린다. 둘 다 있으면 한 줄 상자(.hb-figs)에
    // 넣어 넓을 때 나란히·좁을 때 위아래로 쌓고, 각 그림에 짧은 이름('형상'·'치수')을 붙인다. 치수 그림이 없는 옛 카드는 예전 그대로 그림 하나만.
    const drawFig = (svgText, label, cap) => build(() => {
      if (!svgText) return null;
      const svg = sanitizeSvg(document, svgText, label, opts.DOMParser);
      if (!svg) return null;
      const f = el(document, "div", "hb-fig mf");
      if (cap) f.append(el(document, "div", "hb-fig-cap", cap));
      f.append(svg);
      return f;
    });
    const dimsFig = drawFig(card.figure_dims_svg, `${txt(card.title)} 치수`, "치수");
    const mainFig = drawFig(card.figure_svg, `${txt(card.title)} 그림`, dimsFig ? "형상" : "");
    if (mainFig && dimsFig) {
      const row = el(document, "div", "hb-figs");
      row.append(mainFig, dimsFig);
      sink.append(row);
    } else if (mainFig || dimsFig) sink.append(mainFig || dimsFig);
    const summary = txt(card.summary) && !same(card.summary, card.title) ? el(document, "p", "hb-summary", txt(card.summary)) : null; // 제목과 같은 글이면 접는다
    const bodies = arr(card.body).filter((t) => txt(t)).map((t) => el(document, "p", "hb-body", txt(t)));
    const lists = build(() => {
      const ls = [["장점", card.pros], ["단점", card.cons], ["쓰는 곳", card.uses]].map(([t, l]) => drawCardList(document, t, l)).filter(Boolean);
      if (!ls.length) return null;
      const g = el(document, "div", "hb-lists");
      g.append(...ls);
      return g;
    });
    const factList = (fs) => build(() => {
      if (!fs.length) return null;
      const dl = el(document, "dl", "hb-facts");
      for (const f of fs) {
        const row = el(document, "div", "hb-fact");
        const dd = el(document, "dd", "", txt(f.value));
        const u = unchecked(document, card, f.ref);
        if (u) dd.append(u);
        row.append(el(document, "dt", "", txt(f.name)), dd);
        dl.append(row);
      }
      return dl;
    });
    const facts = arr(card.facts).filter(isObj);
    const conflictBox = build(() => {
      if (!conflicts.length) return null;
      const sec = el(document, "div", "hb-conflicts");
      sec.append(el(document, "h4", "hb-sub", "어긋난 값 — 편람과 출처가 다릅니다"));
      for (const c of conflicts) {
        const row = el(document, "div", "hb-conflict");
        row.append(el(document, "div", "hb-conflict-where", txt(c.where)), el(document, "div", "hb-conflict-user", `편람: ${txt(c.user)}`), el(document, "div", "hb-conflict-source", `출처: ${txt(c.source)}`));
        if (txt(c.note)) row.append(el(document, "div", "hb-note", txt(c.note)));
        sec.append(row);
      }
      return sec;
    });
    const refs = arr(card.refs).filter(isObj);
    const refList = () => {
      const ol = el(document, "ol", "hb-ol");
      for (const r of refs) {
        const li = el(document, "li", "", [r.book, r.where, r.url].map(txt).filter(Boolean).join(" · "));
        if (r.checked === false) li.append(el(document, "span", "chip v-checking", "확인 전"));
        ol.append(li);
      }
      return ol;
    };
    // 근거 목록을 숨겨도 '확인 전'은 주의라 남긴다 — 확인 전 근거 건수 한 줄(결함 찾기 1회차 6).
    const uncheckedRefs = () => {
      const bad = refs.filter((r) => r.checked === false).length;
      if (!bad || !refs.length) return null;
      const p = el(document, "p", "hb-note hb-refs-unchecked");
      p.append(el(document, "span", "chip v-checking", "확인 전"), ` 근거 ${bad}건`);
      return p;
    };
    const tableOpts = { ...opts, notes: live ? [] : null, seen: live ? new Set() : null };
    const board = live && isObj(opts.board) ? opts.board : null; // 판 카드(보드 2단계): 줄·열 칩·별표·한 구간
    const tableBoxes = tables.map((t, n) => build(() => {
      const tev = ev && ev.forTable(n, t);
      return drawCardTable(document, card, t, tableOpts, `${txt(card.id)}#${n}`, tev, board ? board.table(n, t, tev ? tev.rows : new Set(), tables) : null);
    })).filter(Boolean);
    if (!live) {
      if (summary) box.append(summary);
      box.append(...bodies);
      if (lists) box.append(lists);
      const all = factList(facts);
      if (all) box.append(all);
      box.append(...tableBoxes);
      if (conflictBox) box.append(conflictBox);
      if (refs.length && explain) {
        const sec = el(document, "div", "hb-refs");
        sec.append(el(document, "h4", "hb-sub", "근거"), refList());
        box.append(sec);
      } else if (uncheckedRefs()) box.append(uncheckedRefs());
      return box;
    }
    if (summary) sink.append(summary);
    const shown = factList(facts.slice(0, FACTS_SHOWN));
    if (shown) sink.append(shown);
    const rest = factList(facts.slice(FACTS_SHOWN));
    const parts = [];
    if (bodies.length) parts.push(`설명 ${bodies.length}단락`);
    if (lists) parts.push("장점·단점·쓰는 곳");
    if (rest) parts.push(`수치 ${facts.length - FACTS_SHOWN}줄 더`);
    if (tableOpts.notes.length) parts.push("표 설명");
    if (conflictBox) parts.push(`어긋난 값 ${conflicts.length}`);
    if (parts.length) {
      more = fold("more", "hb-more-box", `자세히 · ${parts.join(" · ")}`);
      const body = el(document, "div", "hb-more-body");
      body.append(...bodies);
      if (lists) body.append(lists);
      if (rest) body.append(rest);
      body.append(...tableOpts.notes);
      if (conflictBox) body.append(conflictBox);
      more.append(body);
      sink.append(more);
    }
    if (ev && ev.editable && !ev.used.length && tableBoxes.length) sink.append(el(document, "p", "hb-markhint", EV_HINT)); // 처음 쓰는 사람용 한 줄 — 쓴 줄이 생기면 사라진다
    sink.append(...tableBoxes);
    if (ev && ev.used.length && sink.children.length && !board) { // 쓴 줄이 있으면 한 줄 단추 + 접힘 상자(판 카드는 칩이 거르고 근거 접힘이 나머지를 접는다)
      const btn = el(document, "button", "hb-rest-btn");
      btn.type = "button";
      syncRest = () => {
        sink.className = `hb-rest${restOpen ? "" : " collapsed"}`;
        btn.setAttribute("aria-expanded", String(restOpen));
        btn.textContent = restOpen ? "고른 것만 보기" : `나머지 내용 보기${tableBoxes.length ? ` · 표 ${tableBoxes.length}개` : ""}`;
      };
      btn.addEventListener("click", () => keepOpen(!restOpen));
      syncRest();
      box.append(btn, sink);
    } else box.append(...Array.from(sink.children));
    if (refs.length && explain) {
      const bad = refs.filter((r) => r.checked === false).length;
      const sec = fold("refs", "hb-refs", `근거 ${refs.length}건${bad ? ` · 확인 전 ${bad}` : ""}`);
      sec.append(refList());
      box.append(sec);
    } else if (uncheckedRefs()) box.append(uncheckedRefs());
    return box;
  }

  // 카드 목록(두 칸 배치의 왼쪽): 맞는 카드(match_<id>)를 엔진이 주는 묶음 이름(항목 note)별 details 로, 없으면 가까운 카드(near_<id>). 묶음 제목에 카드 수.
  // 지금 카드가 든 묶음은 펼친 채, 그 밖은 opts.open(Map 묶음 이름 → 펼침)을 따르고 없으면 접힘. 제목을 눌러 접고 펼치면 opts.onGroup(이름, 펼침)으로 바깥이 쥔다.
  // 누르면 opts.onPick(카드 id). 찾기는 화면 쪽 거르기만 — opts.query 로 처음 거르고, opts.onDraw(목록, 카드 id → 단추, filter) 의 filter(글)이 제목·요약에 글(공백으로 나눈 낱말 모두)이 든 카드만 남긴다(엔진 호출 없음).
  // 키보드: 목록 안에서 ↑↓·Home·End 로 묶음 제목과 펼친 묶음의 카드 단추를 오간다.
  const CARD_KEY = /^(match|near)_(.+)$/;
  function drawCardPicker(document, report, opts = {}) {
    const found = [];
    for (const i of arr(report && report.items)) {
      const m = isObj(i) && typeof i.key === "string" && CARD_KEY.exec(i.key);
      if (m) found.push({ kind: m[1], id: m[2], title: m[1] === "near" ? i.value_text : i.name, summary: m[1] === "near" ? i.note : i.value_text, group: m[1] === "near" ? "" : i.note });
    }
    if (!found.length) return null;
    const matched = found.filter((c) => c.kind === "match");
    const list = matched.length ? matched : found;
    const cur = isObj(report.card) ? report.card.id : null;
    const nav = el(document, "nav", "hb-nav");
    nav.setAttribute("aria-label", "카드 목록");
    if (!matched.length) nav.append(el(document, "p", "hb-nav-note", `맞는 카드 없음 — 가까운 카드 ${found.length}개`));
    const buttons = new Map();
    const groups = [];
    const byName = new Map();
    for (const c of list) {
      const name = txt(c.group) || (matched.length ? "기타" : "가까운 카드");
      let g = byName.get(name);
      if (!g) { g = { name, items: [], shown: 0 }; byName.set(name, g); groups.push(g); }
      g.items.push(c);
    }
    const isOpen = (g) => {
      const kept = opts.open && opts.open.get(g.name);
      return kept === undefined || kept === null ? g.items.some((c) => c.id === cur) : !!kept;
    };
    for (const g of groups) {
      g.det = el(document, "details", "hb-grp");
      g.sum = el(document, "summary", "hb-grp-sum");
      g.n = el(document, "span", "hb-grp-n", String(g.items.length));
      g.sum.append(el(document, "span", "hb-grp-name", g.name), g.n);
      if (opts.onGroup) g.sum.addEventListener("click", () => opts.onGroup(g.name, !g.det.open)); // 누르기 직전의 펼침 → 누른 뒤의 값
      g.det.append(g.sum);
      for (const c of g.items) {
        const b = el(document, "button", `hb-pick-item${c.id === cur ? " on" : ""}`);
        b.type = "button";
        b.dataset.card = c.id;
        if (c.id === cur) b.setAttribute("aria-current", "true");
        b.append(el(document, "span", "hb-pick-title", c.title), el(document, "span", "hb-pick-sum2", c.summary || ""));
        if (opts.onPick) b.addEventListener("click", () => { if (opts.onGroup) opts.onGroup(g.name, true); opts.onPick(c.id); }); // 고른 카드의 묶음은 다시 그린 뒤에도 펼쳐 둔다
        c.b = b;
        c.hay = `${txt(c.title)} ${txt(c.summary)}`.toLowerCase();
        buttons.set(c.id, b);
        g.det.append(b);
      }
      nav.append(g.det);
    }
    const empty = el(document, "p", "hb-nav-empty", "찾는 글에 맞는 카드가 없습니다");
    empty.setAttribute("role", "status");
    empty.hidden = true;
    nav.append(empty);
    const filter = (text) => {
      const words = String(text || "").toLowerCase().split(/\s+/).filter(Boolean);
      let total = 0;
      for (const g of groups) {
        g.shown = 0;
        for (const c of g.items) {
          c.b.hidden = !words.every((w) => c.hay.includes(w));
          if (!c.b.hidden) g.shown += 1;
        }
        total += g.shown;
        g.det.hidden = g.shown === 0;
        g.n.textContent = words.length ? `${g.shown}/${g.items.length}` : String(g.items.length);
        g.det.open = words.length ? g.shown > 0 : isOpen(g);
      }
      empty.hidden = !words.length || total > 0;
      return total;
    };
    filter(opts.query);
    nav.addEventListener("keydown", (e) => {
      if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
      const stops = [];
      for (const g of groups) {
        if (g.det.hidden) continue;
        stops.push(g.sum);
        if (g.det.open) for (const c of g.items) if (!c.b.hidden) stops.push(c.b);
      }
      const at = stops.indexOf(e.target);
      const to = { Home: 0, End: stops.length - 1, ArrowDown: at + 1, ArrowUp: at - 1 }[e.key];
      if (!stops.length || (at < 0 && e.key.startsWith("Arrow")) || to < 0 || to >= stops.length) return;
      e.preventDefault();
      stops[to].focus();
    });
    if (opts.onDraw) opts.onDraw(nav, buttons, filter);
    return nav;
  }

  // 결론(계산 선정 도구 오른쪽 맨 위): 엔진이 이미 준 것만 — report.big_number(대표 항목 이름·값·허용·사용률·색)와 항목 status 개수. 계산·항목 이름 맞추기는 없다.
  // 사용률 막대는 후보 그래프와 같은 눈금(GRAPH_MAX)이고 1 이하면 ok, 넘으면 over. 둘 다 없으면 null.
  function drawConclusion(document, result) {
    const s = result && result.selector;
    const report = s && s.report;
    if (!isObj(report)) return null;
    const box = el(document, "div", `sel-kpis${s.validity === "complete" ? "" : " unsure"}`);
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "결론");
    const big = isObj(report.big_number) ? report.big_number : null;
    if (big && txt(big.text)) {
      const k = el(document, "div", `sel-kpi k-${/^[a-z]+$/.test(txt(big.color)) ? big.color : "none"}`);
      if (txt(big.label)) k.append(el(document, "small", "sel-kpi-l", txt(big.label)));
      k.append(el(document, "b", "sel-kpi-v", txt(big.text)));
      if (txt(big.limit_text)) k.append(el(document, "small", "sel-kpi-s", `허용 ${txt(big.limit_text)}`));
      if (typeof big.ratio === "number" && Number.isFinite(big.ratio)) {
        const bar = el(document, "div", "sel-kpi-bar");
        bar.setAttribute("role", "img");
        bar.setAttribute("aria-label", `사용률 ${big.ratio.toFixed(2)}`);
        const fill = el(document, "i", big.ratio <= 1 ? "ok" : "over");
        fill.style.width = `${Math.max(0, Math.min(big.ratio / GRAPH_MAX, 1)) * 100}%`;
        bar.append(fill);
        k.append(bar);
      }
      box.append(k);
    }
    const tally = new Map();
    for (const i of arr(report.items)) {
      if (!isObj(i) || !["pass", "fail", "pending"].includes(i.status)) continue;
      const t = tally.get(i.status) || { label: txt(i.status_label) || STATUS[i.status], n: 0 };
      t.n += 1;
      tally.set(i.status, t);
    }
    if (tally.size) {
      const k = el(document, "div", "sel-kpi");
      k.append(el(document, "small", "sel-kpi-l", "항목 판정"), el(document, "b", "sel-kpi-v", [...tally.values()].map((t) => `${t.label} ${t.n}`).join(" · ")));
      box.append(k);
    }
    return box.children.length ? box : null;
  }

  // 도구 정의(`tool.inputs`)의 한글 입력 이름 — 엔진이 돌려주는 `stroke_mm`·`p1_FZ_N` 같은 내부 이름을 화면·인쇄에 그대로 내지 않는다(R0741 결함 찾기 10).
  // 선택지(`options[{value, label}]`)의 한글 이름표는 이름표 표(`labelsOf` 의 값)에 기호 키로 붙여 같은 표를 넘기는 자리마다 따라간다 — 가정 줄의 값(설치 방식 `1_block` → '1블록')을 한글로 쓴다(2회차 6).
  const OPTIONS = Symbol("options");
  const labelsOf = (tool) => {
    const inputs = arr(tool && tool.inputs).filter((i) => isObj(i) && txt(i.key));
    const labels = Object.fromEntries(inputs.filter((i) => txt(i.label)).map((i) => [i.key, i.label]));
    labels[OPTIONS] = Object.fromEntries(inputs.filter((i) => arr(i.options).length).map((i) => [i.key, Object.fromEntries(arr(i.options).filter((o) => isObj(o) && txt(o.label)).map((o) => [String(o.value), o.label]))]));
    return labels;
  };
  // 글 속 내부 이름을 식별자 단위로 한글 이름으로 바꾼다("P_direct_N·MA_N_mm 중 0 이 아닌 값 하나 이상" 꼴도). 이름표가 없는 이름은 그대로 둔다.
  const kor = (text, labels) => txt(text).replace(/[A-Za-z_][A-Za-z0-9_]*/g, (w) => (labels && Object.hasOwn(labels, w) ? labels[w] : w));
  const korList = (list, labels) => arr(list).map((k) => kor(k, labels)).join(", ");

  // 호환 형번 절(R0741): 레일 치수가 같은 상대 제조사 형번과, 그 형번을 **그 제조사 카탈로그 식**으로 같은 하중 조건에서 다시 계산한 결과.
  // 화면(opts.state 가 있다): 호환 계산은 재계산마다 하지 않는다(응답 120~300 KB — 결함 찾기 7). 접힌 동안은 요약 한 줄뿐이고(DOM 을 만들지 않는다), 펼칠 때 바깥(app.js)이 `selector_compat` 로 받아
  //   상태 {state: closed|loading|open|error|stale, data, error} 를 쥐고 `box.paintCompat()` 으로 다시 그리게 한다. 인쇄(opts.state 없음): Rust 가 인쇄 때 한 번 받아 `report.compat` 에 실었으니 전부 펼쳐 찍는다.
  // 해석[AI 제안] 글(카탈로그에 없는 대응·구간 선택)은 사용자가 확인하기 전 값이라 펼친 절 안에서 접지 않고 보이고, 요약 줄에도 "해석[AI 제안] 포함" 으로 알린다. 계산·치수 비교는 엔진 몫이고 여기서는 글·값만 그린다.
  // 응답 모양: {from, to, count, undecidable, notes[], items:[{model, series, aliases, compared:[{label, thk_symbol, iko_symbol, value}], others:[{name, thk:{symbol,value}, iko:{symbols,values}, same}], result|null, error|null}]}.
  const fmtNum = (v) => (typeof v === "number" && Number.isFinite(v) ? String(Number(v.toFixed(3))) : "—");
  const SAME_TEXT = { true: "같음", false: "다름" };
  const AI_MARK = "[AI 제안]";
  const NO_DIMS = (to) => `호환 판정 못 함(치수 없음) — 이 형번은 카탈로그 치수표의 레일 치수 칸이 비어 있어 ${to} 형번과 견줄 수 없습니다`;
  function otherSides(o) {
    const thk = isObj(o.thk) ? `THK ${txt(o.thk.symbol)} ${fmtNum(o.thk.value)}` : "";
    const ik = isObj(o.iko) ? `IKO ${arr(o.iko.symbols).map((sym) => `${sym} ${fmtNum(isObj(o.iko.values) ? o.iko.values[sym] : null)}`).join(" · ")}` : "";
    return [thk, ik].filter(Boolean).join(" / ");
  }
  // 형번 하나의 주의·해석 메모(R0741 결함 찾기 2): 주의(cautions)와 [AI 제안]으로 고른 값(예 하중계수 fw)은 형번 아래에 늘 보이고, 나머지 메모는 계산 표 옆(펼침 안)에 둔다.
  // 절 전체에 같은 글(opts.sectionNotes)은 절 쪽에 한 번만 있으니 뺀다.
  function compatItemNotes(document, res, sectionNotes, explain = EXPLAIN) {
    // 형번 메모는 해석·사유 글과 경고 글이 섞여 있다 — 숨기면 경고·판정 글(isWarnNote)만 주의로 남기고 해석·사유 글은 뺀다.
    const own = arr(res.notes).map(txt).filter((t) => t && !sectionNotes.includes(t) && (explain || isWarnNote(t)));
    const lines = [...arr(res.cautions).map((t) => ["caution", txt(t)]), ...own.filter((t) => !explain || t.includes(AI_MARK)).map((t) => [explain ? "ai" : "caution", t])].filter(([, t]) => t);
    const rest = explain ? own.filter((t) => !t.includes(AI_MARK)) : [];
    const mkList = (rows, cls) => {
      if (!rows.length) return null;
      const ul = el(document, "ul", cls);
      for (const [c, t] of rows) ul.append(el(document, "li", `n-${c}`, t));
      return ul;
    };
    return { shown: mkList(lines, "sel-notes sel-compat-item-notes"), rest: mkList(rest.map((t) => ["note", t]), "sel-notes sel-compat-calc-notes") };
  }
  function drawCompatItem(document, it, opts) {
    const box = el(document, "div", "sel-compat-item");
    const head = el(document, "div", "sel-compat-head");
    head.append(el(document, "b", "sel-compat-model", txt(it.model)));
    const aliases = arr(it.aliases).map(txt).filter(Boolean);
    if (aliases.length) head.append(el(document, "span", "sel-compat-alias", `(${aliases.join(", ")})`));
    const res = isObj(it.result) ? it.result : null;
    if (res) head.append(el(document, "span", `chip c-${/^[a-z]+$/.test(txt(res.verdict_color)) ? res.verdict_color : "none"}`, txt(res.verdict_label) || txt(res.verdict)));
    box.append(head);
    const dims = arr(it.compared).filter(isObj).map((k) => `${txt(k.label)} ${txt(k.thk_symbol)}=${txt(k.iko_symbol)} ${fmtNum(k.value)} mm`);
    if (dims.length) box.append(el(document, "p", "sel-compat-dims", `같은 치수: ${dims.join(" · ")}`));
    const others = arr(it.others).filter(isObj);
    if (others.length) {
      const ul = el(document, "ul", "sel-compat-others");
      for (const o of others) {
        const mark = o.same === true || o.same === false ? SAME_TEXT[o.same] : "짝 없음";
        const li = el(document, "li", `o-${o.same === true ? "same" : o.same === false ? "diff" : "none"}`);
        li.append(el(document, "b", "sel-compat-mark", mark), el(document, "span", "sel-compat-side", ` ${txt(o.name)} · ${otherSides(o)}`));
        ul.append(li);
      }
      box.append(ul);
    }
    if (res) {
      if (txt(res.headline)) box.append(el(document, "p", "sel-compat-headline", txt(res.headline)));
      const explain = explainOf(opts);
      const { shown, rest } = compatItemNotes(document, res, opts.sectionNotes || [], explain);
      if (shown) box.append(shown);
      const table = drawTable(document, res, "complete", opts.math, undefined, explain);
      if (table || rest) {
        const det = el(document, "details", "sel-compat-calc");
        det.open = !!opts.calcOpen;
        det.append(el(document, "summary", "sel-compat-calc-sum", `${txt(it.model)} 같은 조건 계산 · ${arr(res.items).length}줄`));
        if (table) det.append(table);
        if (rest) det.append(rest);
        box.append(det);
      }
    } else if (txt(it.error)) box.append(el(document, "p", "sel-compat-err", `계산 못 함: ${txt(it.error)}`));
    return box;
  }
  function compatSummary(c, explain = EXPLAIN) {
    const items = arr(c.items).filter(isObj);
    const to = txt(c.to);
    if (!items.length) return c.undecidable === true ? "호환 판정 못 함(치수 없음)" : `호환 ${to} 형번 없음`;
    return `호환 ${to} 형번 · ${items.length}개 (레일 치수 같음)${explain && arr(c.notes).some((t) => txt(t).includes(AI_MARK)) ? " · 해석[AI 제안] 포함" : ""}`;
  }
  function compatBody(document, c, opts) {
    const items = arr(c.items).filter(isObj);
    const to = txt(c.to);
    if (!items.length) {
      return [el(document, "p", "sel-compat-none", c.undecidable === true ? NO_DIMS(to) : `호환 ${to} 형번 없음 — 레일 폭·높이·취부 구멍이 모두 같은 ${to} 형번이 카탈로그에 없습니다`)];
    }
    const explain = explainOf(opts);
    const notes = arr(c.notes).map(txt).filter(Boolean);
    const out = notes.filter((t) => !t.includes(AI_MARK) && (explain || isWarnNote(t))).map((n) => el(document, "p", "sel-compat-basis", n)); // 호환 판정 근거 글은 사유라 숨기면 경고·판정 글만 남긴다
    for (const it of items) out.push(drawCompatItem(document, it, { ...opts, sectionNotes: notes }));
    const ai = explain ? notes.filter((t) => t.includes(AI_MARK)) : [];
    if (ai.length) {
      const ul = el(document, "ul", "sel-notes sel-compat-ai");
      for (const t of ai) ul.append(el(document, "li", "n-ai", t));
      out.push(ul);
    }
    return out;
  }
  function drawCompat(document, report, opts = {}) {
    const live = typeof opts.state === "function";
    if (live ? !opts.available : !(report && (isObj(report.compat) || txt(report.compat_error)))) return null;
    const view = () => (live ? opts.state() : { state: "open", data: report.compat, error: txt(report.compat_error) });
    const box = el(document, "div", "sel-compat");
    const det = el(document, "details", "sel-compat-more");
    det.open = live ? !!opts.open : true;
    const sum = el(document, "summary", "sel-compat-sum");
    const body = el(document, "div", "sel-compat-body sel-more-body"); // 항목 표는 접힌 자세히 칸과 같은 좁은 폭 쌓기(.sel-more-body)를 쓴다
    det.append(sum, body);
    box.append(det);
    const note = (text, role) => {
      const p = el(document, "p", "sel-graph-note", text);
      p.setAttribute("role", role);
      return p;
    };
    const paint = () => {
      const v = view();
      const c = isObj(v.data) ? v.data : null;
      const explain = explainOf(opts);
      sum.textContent = c ? compatSummary(c, explain) : live ? `다른 제조사 호환 형번${explain ? " · 해석[AI 제안] 포함" : ""} — 펼치면 계산합니다` : "호환 형번";
      if (body.children.length) body.replaceChildren(); // 접힌 동안은 DOM 을 만들지 않는다
      if (!det.open) return;
      if (txt(v.error) && !c) body.append(note(`호환 형번을 구하지 못했습니다: ${txt(v.error)}`, "alert"));
      else if (v.state === "loading" || v.state === "stale") body.append(note(v.state === "stale" ? "입력이 바뀜 — 호환 형번을 다시 계산합니다…" : "계산 중…", "status"));
      else if (c) body.append(...compatBody(document, c, opts));
    };
    if (live) det.addEventListener("toggle", () => { if (opts.onToggle) opts.onToggle(det.open); paint(); });
    box.paintCompat = paint;
    paint();
    return box;
  }

  // 후보 목록(R0741, 일부 조건만 넣은 후보): 엔진이 정렬한 줄을 그대로 그린다 — 통과(여유 작은 순, 딱 맞는 것 먼저) → 판정 못 함 → 부적합 → 계산 거절. 정렬·여유(=1/사용률) 계산은 엔진 몫이다.
  // data = {partial: {given[], missing: {load[], life[]}, assumed: [{key, value}], series, sort}, rows: [{model, verdict, verdict_label, verdict_color, margin, missing[], ratio_text, error}]}.
  // 안 넣은 조건에 기대는 항목은 '판정 못 함' 글로 남고, 어떤 칸이 모자란지 줄 아래에 보인다. 기본값으로 채워 계산한 칸은 "가정: …" 한 줄에 밝힌다(그 값에 기댄 통과는 '일부만 판정').
  // 계열을 좁혔으면 "계열 X 만"(안 좁히면 전체 계열). 엔진 내부 이름은 opts.labels(도구 정의의 한글 입력 이름)로 바꾼다 — 인쇄는 opts.title 로 제목 줄을 더해 같은 그림을 전부 찍는다.
  const assumedValue = (a, labels) => {
    const named = labels && labels[OPTIONS] && labels[OPTIONS][a && a.key];
    const value = a && a.value;
    if (named && Object.hasOwn(named, String(value))) return named[String(value)];
    return value === true ? "켬" : value === false ? "끔" : typeof value === "number" ? fmtNum(value) : txt(value);
  };
  const assumedText = (a, labels) => `${kor(a && a.key, labels)} ${assumedValue(a, labels)}`;
  function drawCandidateList(document, data, opts = {}) {
    const labels = opts.labels || {};
    const box = el(document, "div", "sel-cand");
    const rows = arr(data && data.rows).filter(isObj);
    const info = isObj(data && data.partial) ? data.partial : {};
    const miss = isObj(info.missing) ? info.missing : {};
    if (opts.title) box.append(el(document, "p", "sel-cand-title", `후보 목록 · ${rows.length}개`));
    const lines = [`넣은 조건 ${arr(info.given).length}칸 · 여유(1/사용률)가 작은 순 — 1 에 가까울수록 딱 맞고, 넣지 않은 조건은 판정하지 않습니다`];
    if (txt(info.series)) lines.push(`계열 ${txt(info.series)} 만`);
    if (arr(miss.load).length) lines.push(`하중 조건이 모자라 판정 못 함: ${korList(miss.load, labels)}`);
    else if (arr(miss.life).length) lines.push(`수명 조건이 모자라 수명 항목은 판정 못 함: ${korList(miss.life, labels)}`);
    box.append(el(document, "p", "sel-cand-head", lines.join("\n")));
    const assumed = arr(info.assumed).filter(isObj);
    if (assumed.length && explainOf(opts)) box.append(el(document, "p", "sel-cand-assumed", `가정: ${assumed.map((a) => assumedText(a, labels)).join(" · ")} — 안 넣은 칸을 이 값으로 채워 계산했고, 그 값에 기대는 판정은 '일부만 판정' 입니다`));
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", `후보 목록 ${rows.length}개`);
    if (!rows.length) {
      box.append(el(document, "p", "sel-graph-note", "후보가 없습니다"));
      return box;
    }
    const list = el(document, "ol", "sel-cand-list");
    for (const r of rows) {
      const li = el(document, "li", `sel-cand-row v-${/^[a-z_]+$/.test(txt(r.verdict)) ? r.verdict : "none"}`);
      li.append(el(document, "b", "sel-cand-model", txt(r.model)));
      li.append(el(document, "span", `chip c-${/^[a-z]+$/.test(txt(r.verdict_color)) ? r.verdict_color : "none"}`, txt(r.verdict_label) || txt(r.verdict)));
      const margin = typeof r.margin === "number" && Number.isFinite(r.margin) ? `여유 ${r.margin.toFixed(2)}` : "";
      if (margin) li.append(el(document, "span", "sel-cand-margin", margin));
      if (isObj(r.error)) li.append(el(document, "span", "sel-cand-why", txt(r.error.message) || "계산 거절"));
      else if (arr(r.missing).length) li.append(el(document, "span", "sel-cand-why", `판정 못 함: ${korList(r.missing, labels)}`));
      list.append(li);
    }
    box.append(list);
    return box;
  }
  // 인쇄·내보내기: Rust 가 인쇄 때 한 번 받아 `report.cand_list` 에 실은 후보 목록(R0741 결함 찾기 8). 못 받았으면 그 까닭 한 줄.
  function drawReportCandidates(document, report, opts) {
    if (!report) return null;
    if (isObj(report.cand_list)) return drawCandidateList(document, report.cand_list, { labels: opts.labels, title: true, explain: opts.explain });
    return txt(report.cand_list_error) ? el(document, "p", "sel-graph-note", `후보 목록을 구하지 못했습니다: ${txt(report.cand_list_error)}`) : null;
  }

  // 자세히(접힘): 항목 표(값·허용·상태·출처)와 해석 메모. 경고(묵은 값·대기 줄·cautions)는 접지 않는다 — 펼치지 않아도 보여야 한다. 접힘은 opts.open·onToggle 로 바깥이 쥔다. 표도 메모도 없으면 null.
  function drawMore(document, report, table, opts, memo) {
    if (!table && !memo) return null;
    const det = el(document, "details", "sel-more");
    det.open = !!opts.open;
    if (opts.onToggle) det.addEventListener("toggle", () => opts.onToggle(det.open));
    const parts = [];
    if (table) parts.push(`계산 항목 ${arr(report && report.items).length}줄`);
    if (memo) parts.push(`해석 메모 ${memo.children.length}줄`);
    det.append(el(document, "summary", "sel-more-sum", `자세히 · ${parts.join(" · ")}`));
    const body = el(document, "div", "sel-more-body");
    if (table) body.append(table);
    if (memo) body.append(memo);
    det.append(body);
    return det;
  }

  // 영역 결과 아래 본문. 카드 응답: 목록을 청했으면(opts.pick) 두 칸 [목록 | 카드 + 주의], 아니면 (카드 + 주의 — 인쇄). 그 밖: 조작부 옵션 opts.more 가 있으면 (결론 + 경고 + 접힌 항목 표·해석 메모 — 화면), 없으면 (항목 표 + 주의 — 인쇄, 전부 펼쳐 찍는다).
  // 카드 응답의 notes 는 요약이라 카드에 이미 있어 뺀다.
  function drawResult(document, result, opts = {}) {
    const s = result && result.selector;
    const report = s && s.report;
    if (report && isObj(report.card)) {
      const noted = { ...result, selector: { ...s, report: { ...report, notes: [] } } };
      const body = [drawCard(document, report, { ...opts, unsure: s.validity !== "complete" }), drawNotes(document, noted, undefined, explainOf(opts))].filter(Boolean);
      // 카드를 이미 고른 영역은 어느 폭에서나 목록이 접힌 채 '다른 카드 고르기 · N개' 단추만 둔다(방금 넣은 영역·찾는 글이 있을 때는 펼침). 펼침은 opts.pick.navOpen·onNav 로 바깥이 쥔다.
      // 펼치면 넓은 폭(영역 640px 이상)에서는 목록|카드 두 칸, 좁으면 목록이 카드 위에 쌓인다(CSS 컨테이너 쿼리).
      let side = null, two = null, size = 0;
      const setNav = (open) => {
        side.className = `hb-nav-col${open ? " open" : ""}`;
        two.className = `hb-two${open ? " open" : ""}`;
        toggle.setAttribute("aria-expanded", String(open));
      };
      const pick = opts.pick && { ...opts.pick, onDraw: (box, buttons, filter) => {
        size = buttons.size;
        if (opts.pick.onDraw) opts.pick.onDraw(box, buttons, (text) => { const n = filter(text); if (String(text || "").trim() && !side.className.split(" ").includes("open")) { setNav(true); if (opts.pick.onNav) opts.pick.onNav(true); } return n; });
      } };
      const nav = pick ? drawCardPicker(document, report, pick) : null;
      if (!nav) return body;
      two = el(document, "div", "hb-two");
      side = el(document, "div", "hb-nav-col");
      const toggle = el(document, "button", "hb-nav-toggle", `다른 카드 고르기 · ${size}개`);
      toggle.type = "button";
      toggle.addEventListener("click", () => { const open = !side.className.split(" ").includes("open"); setNav(open); if (opts.pick.onNav) opts.pick.onNav(open); });
      side.append(toggle, nav);
      setNav(!!opts.pick.navOpen || !!String(opts.pick.query || "").trim());
      const main = el(document, "div", "hb-main");
      main.append(...body);
      two.append(side, main);
      return [two];
    }
    const explain = explainOf(opts);
    const table = drawTable(document, report, s && s.validity, opts.math, opts.more && opts.more.refsOpen ? { open: opts.more.refsOpen } : undefined, explain);
    // 계산 도구 영역에도 선정 이유(결론 아래 한 줄). 쓴 줄은 카드 표 몫이라 보통 없고, 있으면(옛 카드 선정을 바꾼 뒤 남은 것) 카드 표 없이 보이기만 한다.
    const ev = opts.evidence ? evidenceOf(opts.evidence, []) : null;
    const evParts = ev ? [drawUsedBox(document, ev, opts, false), drawReason(document, ev, opts)].filter(Boolean) : [];
    // 호환 형번 절(R0741): 화면은 접힌 절(opts.compat 가 펼침·받은 값을 바깥이 쥔다 — 펼칠 때만 계산), 인쇄는 Rust 가 받아 실은 절을 전부 펼쳐 찍는다. 후보 목록도 인쇄에는 전부 찍는다(화면은 '후보 목록' 단추).
    const compat = drawCompat(document, report, { ...(opts.compat || { calcOpen: true }), math: opts.math, explain });
    if (!opts.more) return [...evParts, table, drawNotes(document, result, undefined, explain), compat, drawReportCandidates(document, report, { ...opts, explain })].filter(Boolean);
    const warn = drawNotes(document, result, ["warn", "pending", "caution"], explain);
    return [drawConclusion(document, result), ...evParts, warn, drawMore(document, report, table, opts.more, drawNotes(document, result, ["note"], explain)), compat].filter(Boolean);
  }

  // 옛 셀렉터 작업 가져오기(P2-L4, Q-O ①): 영역 넣기 메뉴 '옛 셀렉터 작업 가져오기…' → 열기 대화상자(dialog_pick, json) → odsel_import(Rust 가 파일을 읽어 새 문서의 셀렉터 영역으로 만든다)
  // → doc-pending 알림으로 app.js 가 새 문서를 연다. 바꾸지 못한 칸 보고는 문서의 경고로 보인다. 저장은 하지 않는다(가져오기만).
  const ODSEL_FILTER = "옛 선정기 작업(.odsel.json)";
  async function importOdsel(document, invoke, emit) {
    const say = (text) => globalThis.padNotify?.(text, { level: "error" }); // 알림 한 곳(R0721, notify.js)
    try {
      const path = await invoke("dialog_pick", { filter: ODSEL_FILTER, exts: ["json"], saving: false });
      if (!path) return null; // 취소
      const done = await invoke("odsel_import", { path });
      await emit("doc-pending");
      return done;
    } catch (e) {
      say(String(e));
      return null;
    }
  }

  function installOdsel(document, invoke, emit) {
    const pop = document.getElementById("add-pop");
    if (!pop || typeof pop.append !== "function" || !invoke) return;
    const b = el(document, "button", "mi");
    b.id = "odsel-import";
    b.setAttribute("role", "menuitem");
    b.title = "옛 선정기의 작업 파일(.odsel.json)을 선정기 영역이 든 새 계산서로 가져오기 (가져오기만, 저장은 하지 않음)";
    b.append(el(document, "span", "lb", "옛 선정기 작업 가져오기…"));
    b.onclick = () => importOdsel(document, invoke, emit);
    pop.append(b);
  }

  const api = { evidenceOf, calcCell, isWarnNote, WARN_WORDS, setExplain: (on) => { EXPLAIN = on !== false; }, explainOn: () => EXPLAIN, symbolsLine, drawUtilGraph, chipText, chipsOf, drawBand, drawTable, drawNotes, drawInputs, drawCard, drawCardPicker, drawConclusion, drawCompat, drawCandidateList, labelsOf, kor, drawResult, sanitizeSvg, importOdsel, installOdsel, STALE_WARNING };
  if (typeof module === "object" && module.exports) module.exports = api;
  else {
    root.padSelView = api;
    const tauri = root.__TAURI__;
    if (tauri && root.document) installOdsel(root.document, tauri.core.invoke, (name) => tauri.event.emit(name));
  }
})(typeof window !== "undefined" ? window : globalThis);
