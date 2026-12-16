// 블록(모듈) 인스턴스 영역(W6-1 P2-B1). 참고처: Fluent 2 (PC 프로그램 — 입력 줄과 결과 표).
// 문서 안 구역(섹션)을 '블록 정의'로 삼고, 이 영역이 그 인스턴스다: 입력을 정의 줄 값 대신 덮어쓰고, 결과를 `인스턴스.이름` 으로 읽는다
// [사용자 2026-11-13, note-0371 '전부 권장안' Q-B ①]. 계산은 Rust(pad-core regions/block.rs) 몫 — 이 파일은 정의 구역 id·입력 편집·저장 op·결과 표 조판만 한다.
// 저장(C1 그대로): spec = {def: 정의 구역 id, inputs: {이름: 식 글}}. op: {op:"kind", kind:"block", region, spec}.
// 공용 화면 연결 계약(C2 소유): row.edit(op) → Promise<boolean>, 응답 뒤 def.update(row). 없으면 저장을 막고 연결 전임을 알린다.
// 결과 연결 계약(리더가 잇는다): row.result.block = Rust regions::block::report(값) = {ok:true, fields:[{name,text}]} | {ok:false, code, message}.
// 표 보기(세로·가로)는 화면 상태일 뿐 파일에 저장하지 않는다(저장 키 없음 — C1 에 없는 키를 만들지 않음).
(function (root) {
  "use strict";
  const MAX_DEF = 256;
  const MAX_EXPR = 4096; // pad-parse MAX_LENGTH 와 같다(글자 수)
  const MAX_INPUTS = 64; // [AI 제안] 입력 줄 수 상한 — 화면 보호용, 계산에는 영향 없음
  const MODES = [["list", "목록"], ["vertical", "세로 표"], ["horizontal", "가로 표"]];
  const states = new WeakMap();

  // spec → 입력 줄 [{name, expr}] (저장된 순서 그대로).
  const rowsOf = (spec) => Object.entries(spec?.inputs && typeof spec.inputs === "object" && !Array.isArray(spec.inputs) ? spec.inputs : {}).map(([name, expr]) => ({ name, expr: String(expr ?? "") }));

  function check(spec) {
    const s = spec ?? {};
    if (typeof s !== "object" || Array.isArray(s)) throw Error("블록 설정이 올바르지 않습니다");
    if ("def" in s && typeof s.def !== "string") throw Error("정의 구역(def)은 문자열이어야 합니다");
    if ([...(s.def ?? "")].length > MAX_DEF) throw Error(`구역 id 는 ${MAX_DEF}자까지 쓸 수 있습니다`);
    if ("inputs" in s && (s.inputs === null || typeof s.inputs !== "object" || Array.isArray(s.inputs))) throw Error("입력(inputs)은 {이름: 식} 객체여야 합니다");
    const entries = Object.entries(s.inputs ?? {});
    if (entries.length > MAX_INPUTS) throw Error(`입력은 ${MAX_INPUTS}줄까지 쓸 수 있습니다`);
    for (const [name, expr] of entries) {
      if (typeof expr !== "string") throw Error(`입력 '${name}' 의 식은 문자열이어야 합니다`);
      if ([...expr].length > MAX_EXPR) throw Error(`입력 '${name}' 의 식은 ${MAX_EXPR}자까지 쓸 수 있습니다`);
    }
    return s;
  }

  // 입력 줄 → spec. 이름·식이 모두 빈 줄은 버리고, 한쪽만 비었거나 이름이 겹치면 이유 글과 함께 던진다. 정의 구역 id 가 비면 def 키를 뺀다(초안).
  function makeSpec(def, rows) {
    const inputs = {};
    for (const { name, expr } of rows) {
      const n = name.trim(), e = expr.trim();
      if (!n && !e) continue;
      if (!n) throw Error("입력 이름이 비었습니다");
      if (!e) throw Error(`입력 '${n}' 의 식이 비었습니다`);
      if (Object.hasOwn(inputs, n)) throw Error(`입력 이름 '${n}' 이 두 번 나옵니다`);
      inputs[n] = e;
    }
    const d = def.trim();
    return d ? { def: d, inputs } : { inputs };
  }

  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  const cell = (doc, tag, text) => el(doc, tag, text);

  // 결과 조판. 글은 모두 textContent 로 넣는다(마크업으로 읽지 않음). mode: list | vertical | horizontal.
  function resultBox(doc, report, mode) {
    const box = el(doc, "div");
    box.className = "block-result";
    if (!report) {
      const none = el(doc, "p", "(결과 없음 — 계산되면 여기에 나타납니다)");
      none.style.color = "var(--text-muted)";
      box.append(none);
      return box;
    }
    if (!report.ok) {
      const bad = el(doc, "p", `${report.code ?? "error"}: ${report.message ?? ""}`);
      bad.setAttribute("role", "alert");
      box.append(bad);
      return box;
    }
    const fields = Array.isArray(report.fields) ? report.fields : [];
    if (!fields.length) {
      box.append(el(doc, "p", "(정의 구역에 값 정의가 없습니다)"));
      return box;
    }
    if (mode === "vertical" || mode === "horizontal") {
      const table = el(doc, "table");
      table.className = `block-table ${mode}`;
      if (mode === "vertical") {
        const head = el(doc, "tr");
        head.append(cell(doc, "th", "이름"), cell(doc, "th", "값"));
        table.append(head);
        for (const f of fields) {
          const tr = el(doc, "tr");
          tr.append(cell(doc, "th", f.name), cell(doc, "td", f.text));
          table.append(tr);
        }
      } else {
        const names = el(doc, "tr"), values = el(doc, "tr");
        for (const f of fields) {
          names.append(cell(doc, "th", f.name));
          values.append(cell(doc, "td", f.text));
        }
        table.append(names, values);
      }
      box.append(table);
      return box;
    }
    const list = el(doc, "dl");
    for (const f of fields) list.append(el(doc, "dt", f.name), el(doc, "dd", f.text));
    box.append(list);
    return box;
  }

  function header(doc, spec) {
    const d = typeof spec?.def === "string" ? spec.def.trim() : "";
    const note = el(doc, "div", d ? `블록 정의: ${d}` : "블록 정의: (정의 구역을 고르세요)");
    note.className = "block-def";
    note.style.color = "var(--text-muted)";
    return note;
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
  const currentRows = (s) => s.inputs.map((r) => ({ name: r.name.value, expr: r.expr.value }));
  const snapshot = (s) => JSON.stringify([s.def.value, currentRows(s)]);

  function send(s) {
    const text = snapshot(s);
    let spec;
    try { spec = check(makeSpec(s.def.value, currentRows(s))); } catch (e) { fail(s, e); return Promise.resolve(false); }
    if (typeof s.row.edit !== "function") {
      fail(s, Error("이 화면에서는 아직 블록을 저장할 수 없습니다"));
      return Promise.resolve(false);
    }
    if (JSON.stringify(spec) === JSON.stringify(s.queued || s.spec) && !s.error) {
      s.dirty = false;
      return Promise.resolve(true);
    }
    const op = { op: "kind", kind: "block", region: s.row.view.id, spec };
    s.queued = spec;
    s.busy++;
    status(s, "저장 대기", false);
    const job = s.chain.then(async () => {
      try {
        if ((await s.row.edit(op)) !== true) throw Error("저장하지 못했습니다. 다시 저장하세요");
        s.spec = spec;
        // 응답을 기다리는 사이 더 친 글이 있으면 그 글이 아직 미확정이다.
        if (snapshot(s) === text) {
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

  function repaint(s) {
    const doc = s.def.ownerDocument || root.document;
    s.result.replaceChildren(resultBox(doc, s.row.result?.block, s.mode.value));
  }

  function bind(s, input) {
    const commit = () => { if (!s.composing && s.dirty) send(s); };
    input.addEventListener("input", () => { s.dirty = true; });
    input.addEventListener("compositionstart", () => { s.composing = true; });
    input.addEventListener("compositionend", () => { s.composing = false; });
    input.addEventListener("change", commit);
    input.addEventListener("blur", commit);
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !isImeKeyEvent(e) && !s.composing) { e.preventDefault(); send(s); }
    });
  }

  // 입력 줄 하나(이름 · 식 · 지우기). 줄을 지우면 곧 저장한다.
  function addRow(s, doc, name, expr) {
    const line = el(doc, "div");
    line.className = "block-input";
    const r = { line, name: el(doc, "input"), expr: el(doc, "input"), del: el(doc, "button", "입력 지우기") };
    r.name.type = r.expr.type = "text";
    r.name.value = name;
    r.expr.value = expr;
    r.name.spellcheck = r.expr.spellcheck = false;
    r.name.setAttribute("aria-label", "입력 이름 (정의 구역의 값 이름, 예: a)");
    r.expr.setAttribute("aria-label", "입력 식 (예: 4 m)");
    r.del.type = "button";
    Object.assign(r.expr.style, { fontFamily: "var(--font-mono)" });
    if (typeof s.row.edit !== "function") r.name.readOnly = r.expr.readOnly = r.del.disabled = true;
    bind(s, r.name);
    bind(s, r.expr);
    r.del.addEventListener("click", () => {
      s.inputs.splice(s.inputs.indexOf(r), 1);
      line.remove();
      s.dirty = true;
      send(s);
    });
    line.append(r.name, r.expr, r.del);
    s.inputs.push(r);
    s.lines.append(line);
    return r;
  }

  function fill(s, doc, spec) {
    s.lines.replaceChildren();
    s.inputs.length = 0;
    for (const { name, expr } of rowsOf(spec)) addRow(s, doc, name, expr);
  }

  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep"; // 앱의 수식 편집기에 블록 op 를 보내지 않는다.
    const spec = row.view.spec || {};
    const s = { row, spec, chain: Promise.resolve(), busy: 0, dirty: false, error: "", queued: null, composing: false, inputs: [] };
    s.def = el(doc, "input");
    s.def.type = "text";
    s.def.value = spec.def || "";
    s.def.spellcheck = false;
    s.def.setAttribute("aria-label", "블록 정의 구역 id (이 구역의 수식 줄이 블록 정의)");
    s.lines = el(doc, "div");
    s.add = el(doc, "button", "입력 더하기");
    s.add.type = "button";
    s.mode = el(doc, "select");
    s.mode.setAttribute("aria-label", "결과 표시 방식");
    for (const [value, label] of MODES) {
      const option = el(doc, "option", label);
      option.value = value;
      s.mode.append(option);
    }
    s.mode.value = "list";
    s.result = el(doc, "div");
    s.status = el(doc, "p");
    s.status.setAttribute("role", "status");
    s.save = el(doc, "button", "블록 적용");
    s.save.type = "button";
    s.retry = el(doc, "button", "다시 저장");
    s.retry.type = "button";
    s.retry.hidden = true;
    const hint = el(doc, "p", "정의 구역의 이름 := 식 줄이 블록 정의입니다 · 입력 이름이 정의 줄과 같으면 그 줄 대신 입력 식 값을 씁니다(단위 차원이 같아야 함) · 다른 영역에서 영역이름.값이름 으로 읽습니다 · Enter 로 적용");
    hint.style.color = "var(--text-muted)";
    if (typeof row.edit !== "function") {
      s.def.readOnly = s.save.disabled = s.add.disabled = true;
      status(s, "블록 저장 연결 전 — 글은 보존됩니다", false);
    }
    fill(s, doc, spec);
    bind(s, s.def);
    s.add.addEventListener("click", () => {
      if (s.inputs.length >= MAX_INPUTS) { fail(s, Error(`입력은 ${MAX_INPUTS}줄까지 쓸 수 있습니다`)); return; }
      addRow(s, doc, "", "");
    });
    s.save.addEventListener("click", () => send(s));
    s.retry.addEventListener("click", () => send(s));
    s.mode.addEventListener("change", () => repaint(s));
    repaint(s);
    states.set(row, s);
    row.body.append(s.def, s.lines, s.add, hint, s.save, s.retry, s.status, s.mode, s.result);
  }

  // Rust 응답(확정·undo·redo·재계산) 뒤: 결과 표는 늘 새로 그리고, 미확정 글이 없을 때만 저장된 값으로 맞춘다.
  function update(row) {
    const s = states.get(row);
    if (!s) return;
    repaint(s);
    if (s.busy || s.dirty) return;
    const spec = row.view.spec || {};
    if (JSON.stringify(spec) === JSON.stringify(s.spec)) return;
    s.spec = spec;
    s.def.value = spec.def || "";
    fill(s, s.def.ownerDocument || root.document, spec);
    s.error = "";
    s.retry.hidden = true;
    status(s, "", false);
  }

  const def = {
    order: 72, label: "블록", draw, update,
    menu: { id: "add-block", icon: "plus", label: "블록 인스턴스 넣기", insert: () => ({ kind: "block" }) },
    // 저장 실패·미확정 글이 있으면 문서 떠나기를 멈춘다.
    async flush(row) {
      const s = states.get(row);
      if (!s) return true;
      if (s.dirty) await send(s);
      await s.chain;
      return !s.dirty && !s.error;
    },
    print(doc, region, ctx) {
      const box = el(doc, "div");
      box.className = "pregion block";
      box.append(header(doc, region.spec || {}));
      const rows = rowsOf(region.spec);
      if (rows.length) box.append(el(doc, "p", rows.map((r) => `${r.name} ≔ ${r.expr}`).join(" · ")));
      box.append(resultBox(doc, ctx?.results?.[region.id]?.block ?? region.result?.block, "vertical"));
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("block", def);
  if (typeof module === "object" && module.exports) module.exports = { check, makeSpec, rowsOf, resultBox, def, states, MODES };
})(typeof window !== "undefined" ? window : globalThis);
