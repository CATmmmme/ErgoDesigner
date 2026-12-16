// 솔브 영역(P3-R2). 참고처: Fluent 2 (PC 프로그램 — 결과 식 한 줄과 읽기 조판).
// 이 영역은 솔브 블록의 "결과 식"이다: `find(x, y)`·`sol := minimize(f, x)`·`F(a) := find(x)`·`odesolve(t, 10)` 등 [사용자 2026-11-09 Q-S ①, note-0371].
// 가정값(`x := 1`)과 제약(`==`·`<`·`<=`·`>`·`>=`)은 연결된 solve 구역 안의 보통 수식 영역이 맡는다 — 이 파일은 결과 식·구역 id 편집과 저장 op·조판만 한다. 평가는 Rust(pad-core regions/solve.rs) 몫.
// 저장: source(결과 식), section(연결할 solve 구역 id, 비면 키 없음 = 이 영역이 든 구역). op: {op:"kind", kind:"solve", region, spec}.
// 공용 화면 연결 계약(C2 소유): row.edit(op) → Promise<boolean>, 응답 뒤 def.update(row). 없으면 저장을 막고 연결 전임을 알린다.
(function (root) {
  "use strict";
  const MAX_SOURCE = 4096; // pad-parse MAX_LENGTH 와 같다(글자 수)
  const MAX_SECTION = 256;
  const FUNCTIONS = ["find", "minerr", "minimize", "maximize", "odesolve"];
  const states = new WeakMap();

  function check(spec) {
    const s = spec ?? {};
    if (typeof s !== "object" || Array.isArray(s)) throw Error("솔브 설정이 올바르지 않습니다");
    if ("source" in s && typeof s.source !== "string") throw Error("결과 식(source)은 문자열이어야 합니다");
    if ("section" in s && typeof s.section !== "string") throw Error("솔브 구역(section)은 문자열이어야 합니다");
    if ([...(s.source ?? "")].length > MAX_SOURCE) throw Error(`결과 식은 ${MAX_SOURCE}자까지 쓸 수 있습니다`);
    if ([...(s.section ?? "")].length > MAX_SECTION) throw Error(`구역 id 는 ${MAX_SECTION}자까지 쓸 수 있습니다`);
    return s;
  }
  // Rust KindOp 는 알려진 키(source·section)만 받는다. 구역 id 가 비면 키를 뺀다.
  const makeSpec = (source, section) => (section.trim() ? { source: source.trim(), section: section.trim() } : { source: source.trim() });

  // 문자열 밖의 `:=` `<=` `>=` `!=` 만 ≔ ≤ ≥ ≠ 로. 저장 글은 바꾸지 않는다.
  function pretty(text) {
    const mark = { ":=": "≔", "<=": "≤", ">=": "≥", "!=": "≠" };
    return String(text ?? "").split('"').map((piece, i) => (i % 2 ? piece : piece.replace(/:=|<=|>=|!=/g, (m) => mark[m]))).join('"');
  }
  // 정적 조판: 풀이 함수 이름만 굵게. [{k:"kw"|"text", t}]
  function layout(source) {
    const parts = [];
    let rest = pretty(source).trim();
    const re = new RegExp(`(?<![\\p{L}\\p{N}_])(?:${FUNCTIONS.join("|")})(?![\\p{L}\\p{N}_])`, "gu");
    let at = 0;
    for (const m of rest.matchAll(re)) {
      if (m.index > at) parts.push({ k: "text", t: rest.slice(at, m.index) });
      parts.push({ k: "kw", t: m[0] });
      at = m.index + m[0].length;
    }
    if (at < rest.length) parts.push({ k: "text", t: rest.slice(at) });
    return parts;
  }

  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  // 글은 모두 textContent 로 넣는다(마크업으로 읽지 않음).
  function typeset(doc, spec) {
    const box = el(doc, "div");
    box.className = "solve-typeset";
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "솔브 조판");
    Object.assign(box.style, { fontFamily: "var(--font-mono)", whiteSpace: "pre", overflowX: "auto", borderLeft: "2px solid var(--border-strong)", paddingLeft: "0.75em" });
    const parts = layout(spec?.source);
    if (!parts.length) {
      const empty = el(doc, "div", "(빈 솔브 — 결과 식을 쓰세요)");
      empty.style.color = "var(--text-muted)";
      box.append(empty);
      return box;
    }
    const line = el(doc, "div");
    line.className = "pline";
    for (const p of parts) {
      const span = el(doc, "span", p.t);
      if (p.k === "kw") span.style.fontWeight = "700";
      line.append(span);
    }
    box.append(line);
    const section = typeof spec?.section === "string" ? spec.section.trim() : "";
    const note = el(doc, "div", section ? `솔브 구역: ${section}` : "솔브 구역: 이 영역이 든 구역");
    note.className = "psection";
    note.style.color = "var(--text-muted)";
    box.append(note);
    return box;
  }

  function status(s, text, alert) {
    s.status.textContent = text;
    s.status.setAttribute("role", alert ? "alert" : "status");
  }
  function fail(s, error) {
    s.error = String(error.message || error);
    status(s, s.error, true);
    s.retry.hidden = false;
  }
  function send(s) {
    const text = s.source.value, section = s.section.value;
    let spec;
    try { spec = check(makeSpec(text, section)); } catch (e) { fail(s, e); return Promise.resolve(false); }
    if (typeof s.row.edit !== "function") {
      fail(s, Error("이 화면에서는 아직 솔브를 저장할 수 없습니다"));
      return Promise.resolve(false);
    }
    if (JSON.stringify(spec) === JSON.stringify(s.queued || s.spec) && !s.error) {
      s.dirty = false;
      return Promise.resolve(true);
    }
    const op = { op: "kind", kind: "solve", region: s.row.view.id, spec };
    s.queued = spec;
    s.busy++;
    status(s, "저장 대기", false);
    const job = s.chain.then(async () => {
      try {
        if ((await s.row.edit(op)) !== true) throw Error("저장하지 못했습니다. 다시 저장하세요");
        s.spec = spec;
        // 응답을 기다리는 사이 더 친 글이 있으면 그 글이 아직 미확정이다.
        if (s.source.value === text && s.section.value === section) {
          s.dirty = false;
          s.error = "";
          s.retry.hidden = true;
          status(s, "저장됨", false);
        }
        return true;
      } catch (e) { fail(s, e); return false; }
      finally {
        s.busy--;
        if (!s.busy) s.queued = null;
      }
    });
    s.chain = job;
    return job;
  }

  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep"; // 앱의 수식 편집기에 솔브 op 를 보내지 않는다.
    const spec = row.view.spec || {};
    const s = { row, spec, chain: Promise.resolve(), busy: 0, dirty: false, error: "", queued: null, composing: false };
    s.source = el(doc, "input");
    s.source.type = "text";
    s.source.value = spec.source || "";
    s.source.spellcheck = false;
    s.source.setAttribute("aria-label", "솔브 결과 식 (예: find(x, y) 또는 sol := minimize(f, x))");
    Object.assign(s.source.style, { fontFamily: "var(--font-mono)", width: "100%", boxSizing: "border-box" });
    s.section = el(doc, "input");
    s.section.type = "text";
    s.section.value = spec.section || "";
    s.section.setAttribute("aria-label", "연결할 솔브 구역 id (비우면 이 영역이 든 구역)");
    s.preview = el(doc, "div");
    s.status = el(doc, "p");
    s.status.setAttribute("role", "status");
    s.save = el(doc, "button", "솔브 적용");
    s.save.type = "button";
    s.retry = el(doc, "button", "다시 저장");
    s.retry.type = "button";
    s.retry.hidden = true;
    const hint = el(doc, "p", "가정값은 솔브 구역의 x := 1, 제약은 같은 구역의 x^2 == 2 · x <= 3 처럼 보통 수식 영역에 씁니다 · 결과 함수 find, minerr, minimize, maximize, odesolve · F(a) := find(x) 로 매개변수화 · Enter 로 적용");
    hint.style.color = "var(--text-muted)";
    const ready = typeof row.edit === "function";
    if (!ready) {
      s.source.readOnly = s.section.readOnly = s.save.disabled = true;
      status(s, "솔브 저장 연결 전 — 글은 보존됩니다", false);
    }
    const paint = () => s.preview.replaceChildren(typeset(doc, { source: s.source.value, section: s.section.value }));
    const edited = () => { s.dirty = true; paint(); };
    const commit = () => { if (!s.composing && s.dirty) send(s); };
    for (const input of [s.source, s.section]) {
      input.addEventListener("input", edited);
      input.addEventListener("compositionstart", () => { s.composing = true; });
      input.addEventListener("compositionend", () => { s.composing = false; });
      input.addEventListener("change", commit);
      input.addEventListener("blur", commit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && !isImeKeyEvent(e) && !s.composing) { e.preventDefault(); send(s); }
      });
    }
    s.save.addEventListener("click", () => send(s));
    s.retry.addEventListener("click", () => send(s));
    paint();
    states.set(row, s);
    row.body.append(s.source, s.section, hint, s.save, s.retry, s.status, s.preview);
  }

  // Rust 응답(확정·undo·redo) 뒤: 미확정 글이 없을 때만 저장된 값으로 맞춘다.
  function update(row) {
    const s = states.get(row);
    if (!s || s.busy || s.dirty) return;
    const spec = row.view.spec || {};
    if (JSON.stringify(spec) === JSON.stringify(s.spec)) return;
    s.spec = spec;
    s.source.value = spec.source || "";
    s.section.value = spec.section || "";
    s.preview.replaceChildren(typeset(s.source.ownerDocument || root.document, spec));
    s.error = "";
    s.retry.hidden = true;
    status(s, "", false);
  }

  const def = {
    order: 71, label: "솔브", draw, update,
    menu: { id: "add-solve", icon: "plus", label: "솔브 영역 넣기", insert: () => ({ kind: "solve" }) },
    // 저장 실패·미확정 글이 있으면 문서 떠나기를 멈춘다.
    async flush(row) {
      const s = states.get(row);
      if (!s) return true;
      if (s.dirty) await send(s);
      await s.chain;
      return !s.dirty && !s.error;
    },
    print(doc, region) {
      const box = el(doc, "div");
      box.className = "pregion solve";
      box.append(typeset(doc, region.spec || {}));
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("solve", def);
  if (typeof module === "object" && module.exports) module.exports = { check, makeSpec, pretty, layout, typeset, def, states };
})(typeof window !== "undefined" ? window : globalThis);
