// 프로그램 영역(P3-R1). 참고처: Fluent 2 (PC 프로그램 — 코드 편집 칸과 읽기 조판).
// 편집은 고정폭 글, 읽기·인쇄는 정적 조판(키워드 굵게, `<-` 는 ←, 블록은 들여쓰기, `end` 는 안 그림) [사용자 2026-11-09 Q-P 권장안, note-0371].
// 평가는 Rust(pad-core regions/program.rs) 몫 — 이 파일은 글 편집·저장 op·조판만 한다. 문법은 crates/pad-parse/grammar.md §13.
// 저장: source(프로그램 글), name(정의 머리: `y` 또는 `f(x)`, 비면 키 없음). op: {op:"kind", kind:"program", region, spec}.
// 공용 화면 연결 계약(C2 소유): row.edit(op) → Promise<boolean>, 응답 뒤 def.update(row). 없으면 저장을 막고 연결 전임을 알린다.
(function (root) {
  "use strict";
  const MAX_SOURCE = 65536; // pad-parse MAX_PROGRAM_LENGTH 와 같다(글자 수)
  const states = new WeakMap();

  function check(spec) {
    const s = spec ?? {};
    if (typeof s !== "object" || Array.isArray(s)) throw Error("프로그램 설정이 올바르지 않습니다");
    if ("source" in s && typeof s.source !== "string") throw Error("프로그램 글(source)은 문자열이어야 합니다");
    if ("name" in s && typeof s.name !== "string") throw Error("프로그램 이름(name)은 문자열이어야 합니다");
    if ([...(s.source ?? "")].length > MAX_SOURCE) throw Error(`프로그램은 ${MAX_SOURCE}자까지 쓸 수 있습니다`);
    return s;
  }
  // Rust KindOp 는 알려진 키(source·name)만 받는다. 이름이 비면 키를 뺀다.
  const makeSpec = (source, name) => (name.trim() ? { source, name: name.trim() } : { source });

  const firstWord = (s) => /^[\p{L}\p{N}_]+/u.exec(s)?.[0] ?? "";
  // 괄호·문자열 밖 첫 `←`·`<-`(붙여 쓴 것만 — `a < -1` 은 비교). 없으면 null.
  function arrowAt(s) {
    let depth = 0, quote = false;
    for (let i = 0; i < s.length; i++) {
      const c = s[i];
      if (c === '"') quote = !quote;
      else if (quote) continue;
      else if ("([{".includes(c)) depth++;
      else if (")]}".includes(c)) depth--;
      else if (depth === 0 && c === "←") return [i, 1];
      else if (depth === 0 && c === "<" && s[i + 1] === "-") return [i, 2];
    }
    return null;
  }
  // 조판용 기호: 문자열 밖의 <= >= != 만 ≤ ≥ ≠ 로. 저장 글은 바꾸지 않는다.
  function pretty(text) {
    const mark = { "<=": "≤", ">=": "≥", "!=": "≠" };
    return text.split('"').map((piece, i) => (i % 2 ? piece : piece.replace(/<=|>=|!=/g, (m) => mark[m]))).join('"');
  }

  // 정적 조판 행: [{depth, parts:[{k:"kw"|"text"|"arrow", t}]}]. 블록은 들여쓰기로만 보이고 `end` 줄은 그리지 않는다.
  function layout(source) {
    const rows = [];
    let depth = 0;
    const kw = (t) => ({ k: "kw", t });
    const text = (t) => ({ k: "text", t });
    const push = (d, parts) => rows.push({ depth: Math.max(0, d), parts });
    for (const raw of String(source ?? "").split(/\r\n|\r|\n/)) {
      const line = raw.trim();
      if (!line) continue;
      const w = firstWord(line), rest = line.slice(w.length).trim();
      if (line === "end") depth = Math.max(0, depth - 1);
      else if (line === "otherwise") push(depth - 1, [kw("otherwise")]);
      else if (/^on\s+error$/.test(line)) push(depth - 1, [kw("on error")]);
      else if (w === "else" && /^if(?![\p{L}\p{N}_])/u.test(rest)) push(depth - 1, [kw("else if"), text(` ${pretty(rest.slice(2).trim())}`)]);
      else if (w === "if" || w === "while") {
        push(depth, [kw(w), text(` ${pretty(rest)}`)]);
        depth++;
      } else if (w === "for") {
        const m = /^for\s+(.+?)\s+in\s+(.*)$/u.exec(line);
        push(depth, m ? [kw("for"), text(` ${m[1]} `), kw("in"), text(` ${pretty(m[2])}`)] : [kw("for"), text(` ${rest}`)]);
        depth++;
      } else if (line === "try") {
        push(depth, [kw("try")]);
        depth++;
      } else if (line === "break" || line === "continue") push(depth, [kw(line)]);
      else if (w === "return") push(depth, rest ? [kw("return"), text(` ${pretty(rest)}`)] : [kw("return")]);
      else {
        const a = arrowAt(line);
        push(depth, a ? [text(pretty(line.slice(0, a[0]).trim())), { k: "arrow", t: " ← " }, text(pretty(line.slice(a[0] + a[1]).trim()))] : [text(pretty(line))]);
      }
    }
    return rows;
  }

  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  // 글은 모두 textContent 로 넣는다(마크업으로 읽지 않음).
  function typeset(doc, spec) {
    const box = el(doc, "div");
    box.className = "program-typeset";
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "프로그램 조판");
    Object.assign(box.style, { fontFamily: "var(--font-mono)", whiteSpace: "pre", overflowX: "auto", borderLeft: "2px solid var(--border-strong)", paddingLeft: "0.75em" });
    const name = typeof spec?.name === "string" ? spec.name.trim() : "";
    const rows = layout(spec?.source);
    if (name) rows.unshift({ depth: 0, parts: [{ k: "text", t: `${name} ≔` }] });
    if (!rows.length) {
      const empty = el(doc, "div", "(빈 프로그램)");
      empty.style.color = "var(--text-muted)";
      box.append(empty);
    }
    for (const r of rows) {
      const line = el(doc, "div");
      line.className = "pline";
      line.style.paddingLeft = `${r.depth * 1.5}em`;
      for (const p of r.parts) {
        const span = el(doc, "span", p.t);
        if (p.k === "kw") span.style.fontWeight = "700";
        line.append(span);
      }
      box.append(line);
    }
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
    const text = s.ta.value, head = s.name.value;
    let spec;
    try { spec = check(makeSpec(text, head)); } catch (e) { fail(s, e); return Promise.resolve(false); }
    if (typeof s.row.edit !== "function") {
      fail(s, Error("이 화면에서는 아직 프로그램을 저장할 수 없습니다"));
      return Promise.resolve(false);
    }
    if (JSON.stringify(spec) === JSON.stringify(s.queued || s.spec) && !s.error) {
      s.dirty = false;
      return Promise.resolve(true);
    }
    const op = { op: "kind", kind: "program", region: s.row.view.id, spec };
    s.queued = spec;
    s.busy++;
    status(s, "저장 대기", false);
    const job = s.chain.then(async () => {
      try {
        if ((await s.row.edit(op)) !== true) throw Error("저장하지 못했습니다. 다시 저장하세요");
        s.spec = spec;
        // 응답을 기다리는 사이 더 친 글이 있으면 그 글이 아직 미확정이다.
        if (s.ta.value === text && s.name.value === head) {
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
    row.mode = "keep"; // 앱의 수식 편집기에 프로그램 op 를 보내지 않는다.
    const spec = row.view.spec || {};
    const s = { row, spec, chain: Promise.resolve(), busy: 0, dirty: false, error: "", queued: null, composing: false };
    s.name = el(doc, "input");
    s.name.type = "text";
    s.name.value = spec.name || "";
    s.name.setAttribute("aria-label", "프로그램 이름 (선택, 예: y 또는 f(x))");
    s.ta = el(doc, "textarea");
    s.ta.value = spec.source || "";
    s.ta.spellcheck = false;
    s.ta.setAttribute("wrap", "off");
    s.ta.setAttribute("aria-label", "프로그램 글");
    Object.assign(s.ta.style, { fontFamily: "var(--font-mono)", whiteSpace: "pre", width: "100%", boxSizing: "border-box", tabSize: "2" });
    s.preview = el(doc, "div");
    s.status = el(doc, "p");
    s.status.setAttribute("role", "status");
    s.save = el(doc, "button", "프로그램 적용");
    s.save.type = "button";
    s.retry = el(doc, "button", "다시 저장");
    s.retry.type = "button";
    s.retry.hidden = true;
    const hint = el(doc, "p", "블록은 end 로 닫습니다 · 키워드 if, else if, otherwise, for … in, while, try, on error, break, continue, return · 지역 정의는 <- 로 쓰면 ← 로 보입니다 · Ctrl+Enter 로 적용");
    hint.style.color = "var(--text-muted)";
    const ready = typeof row.edit === "function";
    if (!ready) {
      s.ta.readOnly = s.name.readOnly = s.save.disabled = true;
      status(s, "프로그램 저장 연결 전 — 글은 보존됩니다", false);
    }
    const paint = () => s.preview.replaceChildren(typeset(doc, { source: s.ta.value, name: s.name.value }));
    const edited = () => { s.dirty = true; paint(); };
    const commit = () => { if (!s.composing && s.dirty) send(s); };
    for (const input of [s.ta, s.name]) {
      input.addEventListener("input", edited);
      input.addEventListener("compositionstart", () => { s.composing = true; });
      input.addEventListener("compositionend", () => { s.composing = false; });
      input.addEventListener("change", commit);
      input.addEventListener("blur", commit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && e.ctrlKey && !isImeKeyEvent(e) && !s.composing) { e.preventDefault(); send(s); }
      });
    }
    s.save.addEventListener("click", () => send(s));
    s.retry.addEventListener("click", () => send(s));
    paint();
    states.set(row, s);
    row.body.append(s.name, s.ta, hint, s.save, s.retry, s.status, s.preview);
  }

  // Rust 응답(확정·undo·redo) 뒤: 미확정 글이 없을 때만 저장된 값으로 맞춘다.
  function update(row) {
    const s = states.get(row);
    if (!s || s.busy || s.dirty) return;
    const spec = row.view.spec || {};
    if (JSON.stringify(spec) === JSON.stringify(s.spec)) return;
    s.spec = spec;
    s.ta.value = spec.source || "";
    s.name.value = spec.name || "";
    s.preview.replaceChildren(typeset(s.ta.ownerDocument || root.document, spec));
    s.error = "";
    s.retry.hidden = true;
    status(s, "", false);
  }

  const def = {
    order: 70, label: "프로그램", draw, update,
    menu: { id: "add-program", icon: "plus", label: "프로그램 영역 넣기", insert: () => ({ kind: "program" }) },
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
      box.className = "pregion program";
      box.append(typeset(doc, region.spec || {}));
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("program", def);
  if (typeof module === "object" && module.exports) module.exports = { check, makeSpec, layout, typeset, arrowAt, pretty, def, states };
})(typeof window !== "undefined" ? window : globalThis);
