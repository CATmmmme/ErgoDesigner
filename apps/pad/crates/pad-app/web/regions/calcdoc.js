// 계산기 팩의 카드·계산서 영역 `calcdoc`(R0768): 팩이 만들어 준 조각을 그리기만 한다 — 계산에 들지 않고(Rust `pad-core regions/calcdoc.rs`), 팩이 없어도 보인다.
// 설계 원본: Odyssey work/engineer/ergodesigner/팩-화면-설계.md 4단계. 저장 모양 `{v, title, label, source{tool, calc_id, format, state}, card, report, pack, saved_at}` — 화면에는 `row.view.spec` 으로 온다.
// 숫자는 팩이 만든 글 그대로다(여기서 반올림하지 않는다). 글은 모두 textContent, 그림은 sanitizeSvg 를 지난 것만.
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
  const list = (v) => (Array.isArray(v) ? v : []);
  const str = (v) => (typeof v === "string" ? v : "");
  const TONES = new Set(["ok", "warn", "error", "draft"]);
  const tone = (v) => (TONES.has(v) ? v : "");
  const toned = (cls, t) => [cls, tone(t) && `cd-${t}`].filter(Boolean).join(" ");

  // ---- 글 ----
  /** 문자열 또는 토막 배열 `[{t, b, sup, sub}]` → 꾸밈 없는 글. */
  const plain = (v) => (Array.isArray(v) ? v.map((r) => str(obj(r).t)).join("") : str(v));
  /** 요소 하나에 글을 넣는다. */
  function rich(doc, tag, cls, v) {
    if (!Array.isArray(v)) return el(doc, tag, cls, str(v));
    const box = el(doc, tag, cls);
    for (const r of v.map(obj)) box.append(el(doc, r.sup === true ? "sup" : r.sub === true ? "sub" : r.b === true ? "b" : "span", "", str(r.t)));
    return box;
  }
  /** 식 글의 조판: * → ×, / → ÷, ^ 뒤 지수 → 위 첨자. 숫자는 그대로 둔다(다시 셈할 수 있게). */
  function expression(doc, text) {
    const box = el(doc, "span", "cd-expr");
    text.split(/\^(\([^()]*\)|-?[\w.]+)/).forEach((piece, i) => {
      if (!piece) return;
      box.append(i % 2 ? el(doc, "sup", "", piece.replace(/^\((.*)\)$/, "$1")) : el(doc, "span", "", piece.replaceAll("*", "×").replaceAll("/", "÷")));
    });
    return box;
  }

  // ---- 조각 하나(화면과 인쇄가 같이 쓰는 것) ----
  const KNOWN = new Set(["head", "text", "key", "facts", "table", "list", "step", "fig", "page"]);
  const unknownIn = (pieces) => pieces.filter((p) => !KNOWN.has(p.k)).length;
  const unknownNote = (n) => `이 앱이 못 그리는 내용 ${n}곳은 글로 보입니다.`;

  function keyLine(doc, p) {
    const line = el(doc, "div", "cd-key");
    if (plain(p.label)) line.append(rich(doc, "span", "cd-label", p.label));
    line.append(rich(doc, "b", "cd-value", p.text));
    if (plain(p.note)) line.append(rich(doc, "span", "cd-label", p.note));
    if (p.badge) line.append(rich(doc, "span", toned("cd-badge", obj(p.badge).tone), obj(p.badge).text));
    return line;
  }
  function tableOf(doc, cols, rows) {
    const t = el(doc, "table", "cd-table");
    const right = cols.map((c) => obj(c).align === "right");
    const text = (c) => (c && typeof c === "object" && !Array.isArray(c) ? c.text : c);
    const put = (cell, i) => { if (right[i]) cell.className = `${cell.className} cd-right`.trim(); return cell; };
    const thead = el(doc, "thead"), tr = el(doc, "tr"), body = el(doc, "tbody");
    tr.append(...cols.map((c, i) => put(rich(doc, "th", "", text(c)), i)));
    thead.append(tr);
    for (const cells of rows) {
      const line = el(doc, "tr");
      line.append(...list(cells).map((c, i) => put(rich(doc, "td", [toned("", obj(c).tone), obj(c).strong === true ? "cd-strong" : ""].filter(Boolean).join(" "), text(c)), i)));
      body.append(line);
    }
    t.append(thead, body);
    return t;
  }
  function figure(doc, p) {
    const box = el(doc, "figure", "cd-fig");
    let svg = null;
    try { svg = root.padSelView?.sanitizeSvg(doc, str(p.svg), plain(p.caption)) ?? null; } catch { svg = null; }
    if (svg) box.append(svg);
    else box.append(el(doc, "p", "cd-label", "그림을 그리지 못했습니다"));
    box.append(rich(doc, "figcaption", "cd-label", p.caption));
    return box;
  }
  const bullets = (doc, items) => {
    const ul = el(doc, "ul", "cd-list");
    ul.append(...items.map((t) => rich(doc, "li", "", t)));
    return ul;
  };
  /** 계산 단계 한 줄: 이름·근거·결과·식. `expr` 은 이 덩어리가 싣는 식 토막. */
  function stepOf(doc, p, expr, first) {
    const box = el(doc, "div", "cd-step");
    if (first) {
      const name = el(doc, "span", "cd-name");
      name.append(rich(doc, "b", "", p.name));
      if (str(p.ref)) name.append(el(doc, "span", "cd-label", ` ${p.ref}`));
      box.append(name, rich(doc, "span", toned("cd-result", p.tone), p.result));
    }
    if (expr) box.append(expression(doc, expr));
    return box;
  }

  // ---- 화면 카드 ----
  function cardPiece(doc, p) {
    switch (p.k) {
      case "head": return rich(doc, "h4", "cd-head", p.text);
      case "text": return rich(doc, "p", toned("cd-text", p.tone), p.text);
      case "key": return keyLine(doc, p);
      case "facts": {
        const grid = el(doc, "dl", "cd-facts");
        for (const f of list(p.items).map(obj)) {
          const d = el(doc, "div", "cd-fact");
          d.append(rich(doc, "dt", "", f.label), rich(doc, "dd", toned("", f.tone), f.text));
          if (plain(f.note)) d.append(rich(doc, "dd", "cd-label", f.note));
          grid.append(d);
        }
        return grid;
      }
      case "table": {
        const box = el(doc, "div", "cd-scroll"); // 좁은 카드에서 표만 옆으로 민다
        box.append(tableOf(doc, list(p.cols), list(p.rows)));
        return box;
      }
      case "list": {
        const items = list(p.items);
        const title = plain(p.title);
        if (p.fold === true) {
          const d = el(doc, "details", "cd-fold");
          d.append(el(doc, "summary", "", title ? `${title} ${items.length}` : `${items.length}개`), bullets(doc, items));
          d.addEventListener("click", (e) => e.stopPropagation?.()); // 펼치기는 계산기를 열지 않는다
          return d;
        }
        const box = el(doc, "div", "cd-block");
        if (title) box.append(rich(doc, "b", "", p.title));
        box.append(bullets(doc, items));
        return box;
      }
      case "step": return stepOf(doc, p, str(p.expr), true);
      case "fig": return figure(doc, p);
      case "page": return null;
      default: return el(doc, "p", "cd-text", str(p.alt));
    }
  }
  function card(doc, spec, open) {
    const box = el(doc, "div", "cd");
    const head = el(doc, "div", "cd-top");
    head.append(el(doc, "span", "chip", str(spec.label) || "계산기"), el(doc, "b", "cd-title", str(spec.title) || "이름 없는 계산"));
    const button = el(doc, "button", "cd-open", "계산기로 열기");
    button.type = "button";
    button.disabled = !open;
    if (open) button.addEventListener("click", (e) => { e.stopPropagation?.(); open(button); });
    head.append(button);
    box.append(head);
    const pieces = list(spec.card).map(obj);
    if (!pieces.length) {
      box.append(el(doc, "p", "cd-label", "읽을 수 없는 계산 카드입니다(문서의 내용은 그대로 보존합니다)."));
      return box;
    }
    const missing = unknownIn(pieces);
    if (missing) box.append(el(doc, "p", "cd-text cd-warn", unknownNote(missing)));
    for (const p of pieces) {
      const n = cardPiece(doc, p);
      if (n) box.append(n);
    }
    const stamp = stampOf(spec);
    if (stamp) box.append(el(doc, "div", "cd-label", stamp));
    return box;
  }
  const stampOf = (spec) => [str(spec.saved_at) && `문서에 넣은 때 ${spec.saved_at}`, str(spec.pack) && `팩 ${spec.pack}`].filter(Boolean).join(" · ");

  function paint(row, s) {
    const spec = obj(row.view.spec);
    s.sig = JSON.stringify(spec);
    s.box.replaceChildren(card(s.doc, spec, host ? (from) => host.open(row.view.id, from) : null));
  }
  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep";
    row.out.hidden = true;
    const s = { doc, sig: "", box: el(doc, "div", "cd-box") };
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
  /** 덩어리 하나는 쪽에서 쪼개지 않는다 — 덩어리 하나가 한 쪽(A4 약 5천 자)을 넘지 않게 나누는 크기. */
  const ROWS_PER_PART = 12, FACTS_PER_PART = 30, ITEMS_PER_PART = 1, STEP_CHARS = 1600;
  /** 값을 한 줄에 둘씩 놓는 글자 수 한계. */
  const SHORT_VALUE = 22;
  const chunks = (a, n) => Array.from({ length: Math.max(1, Math.ceil(a.length / n)) }, (_, i) => a.slice(i * n, (i + 1) * n));

  /** 항목 표: 짧은 값은 한 줄에 둘씩, 긴 값은 한 줄 전체. 순서는 그대로. */
  function pairs(doc, items) {
    const t = el(doc, "table", "cd-pairs");
    let half = null;
    const cell = (f) => {
      const td = rich(doc, "td", toned("", f.tone), f.text);
      if (plain(f.note)) td.append(rich(doc, "span", "cd-label", [{ t: " " }, ...(Array.isArray(f.note) ? f.note : [{ t: str(f.note) }])]));
      return td;
    };
    const wide = (tr) => tr.lastChild?.setAttribute("colspan", "3");
    for (const f of items) {
      const long = plain(f.text).length + plain(f.note).length > SHORT_VALUE;
      if (half && !long) {
        half.append(rich(doc, "td", "cd-k", f.label), cell(f));
        half = null;
        continue;
      }
      if (half) wide(half);
      const tr = el(doc, "tr");
      tr.append(rich(doc, "td", "cd-k", f.label), cell(f));
      t.append(tr);
      half = long ? null : tr;
      if (long) wide(tr);
    }
    if (half) wide(half);
    return t;
  }
  /** 긴 식은 ' + ' 자리에서 STEP_CHARS 안쪽 토막으로 나눈다. */
  function slices(text) {
    const out = [""];
    for (const [i, term] of text.split(" + ").entries()) {
      const piece = i ? ` + ${term}` : term;
      if (out.at(-1) && out.at(-1).length + piece.length > STEP_CHARS) out.push("");
      let rest = piece;
      while (out.at(-1).length + rest.length > STEP_CHARS) {
        const room = STEP_CHARS - out.at(-1).length;
        out[out.length - 1] += rest.slice(0, room);
        rest = rest.slice(room);
        out.push("");
      }
      out[out.length - 1] += rest;
    }
    return out.filter(Boolean);
  }
  /** 조각 하나 → 덩어리마다의 내용물. */
  function sheetPiece(doc, p) {
    switch (p.k) {
      case "text": return [[rich(doc, "p", toned("cd-text", p.tone), p.text)]];
      case "key": return [[keyLine(doc, p)]];
      case "facts": return chunks(list(p.items).map(obj), FACTS_PER_PART).map((c) => [pairs(doc, c)]);
      case "table": return chunks(list(p.rows), ROWS_PER_PART).map((c) => [tableOf(doc, list(p.cols), c)]);
      case "list": {
        const out = chunks(list(p.items), ITEMS_PER_PART).map((c) => [bullets(doc, c)]);
        if (plain(p.title)) out[0].unshift(rich(doc, "h2", "", p.title));
        return out;
      }
      case "step": {
        const parts = slices(str(p.expr));
        return (parts.length ? parts : [""]).map((e, i) => [stepOf(doc, p, e, i === 0)]);
      }
      case "fig": return [[figure(doc, p)]];
      default: return [[el(doc, "p", "cd-text", str(p.alt))]];
    }
  }
  /**
   * 계산서를 덩어리 목록으로(print.js 가 덩어리 사이에서 쪽을 나눈다). `printBreak` 가 참인 덩어리는 새 쪽에서 시작한다.
   * 제목은 다음 조각의 첫 덩어리와 한 몸이라 쪽 끝에 홀로 남지 않고, 맺음말은 마지막 덩어리에 붙는다.
   */
  function print(doc, region) {
    const spec = obj(region.spec);
    const parts = [];
    let brk = true, held = [];
    const part = (kids) => {
      const box = el(doc, "div", parts.length ? "pcont calcdoc" : "pregion calcdoc");
      box.printBreak = brk;
      box.append(...held, ...kids);
      brk = false;
      held = [];
      parts.push(box);
    };
    const pieces = list(spec.report).map(obj);
    if (!pieces.length) {
      brk = false;
      part([el(doc, "p", "cd-label", "(읽을 수 없는 계산서 — 인쇄하지 않음)")]);
      return parts;
    }
    const missing = unknownIn(pieces);
    if (missing) held.push(el(doc, "p", "cd-text", unknownNote(missing)));
    for (const p of pieces) {
      if (p.k === "page") {
        if (held.length) part([]);
        brk = true;
      } else if (p.k === "head") held.push(rich(doc, p.level === 2 ? "h2" : "h1", "", p.text));
      else for (const kids of sheetPiece(doc, p)) part(kids);
    }
    if (held.length) part([]);
    const stamp = stampOf(spec);
    if (stamp) parts.at(-1).append(el(doc, "p", "cd-label", stamp));
    return parts;
  }

  /** 계산기를 열 때 넘기는 연결 정보. */
  function linkInfo(regionId, spec) {
    const s = obj(spec), source = obj(s.source);
    return { regionId, tool: str(source.tool), calcId: str(source.calc_id), format: source.format, state: source.state, title: str(s.title), savedAt: str(s.saved_at) };
  }

  const def = { order: 92, label: "계산서", draw, update, print };
  if (root.padKinds) root.padKinds.register("calcdoc", def);
  const api = { def, print, linkInfo, connect(h) { host = h || null; } };
  root.padCalcDoc = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
