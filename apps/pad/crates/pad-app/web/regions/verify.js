// 검증 블록(design-plan 7절 '검증 블록'): 비교 대상 식(target)을 기준값(reference)·허용치(tol)와 견줘 통과/실패/미지원을 보인다.
// 판정은 Rust 몫(pad-core regions/verify.rs, 재계산 결과 row.result.verify) — 이 파일은 네 칸 편집·저장 op·판정 표시·인쇄 조각만 한다.
// 저장: {reference, tol, tol_source, target}(글 또는 수). target 이 없으면(옛 블록) 미지원이다. op: {op:"kind", kind:"verify", region, spec}.
// 공용 화면 연결 계약(C2): row.edit(op) → Promise<boolean>, 응답·재계산 뒤 def.update(row). 필수값이 비어도 초안은 저장한다(판정이 입력 오류를 알린다).
(function (root) {
  "use strict";
  // [키, 이름, 안내] — 칸 순서. 저장 순서는 KEY_ORDER(Rust KEYS)를 따른다.
  const FIELDS = [
    ["target", "비교 대상", "변수 이름이나 식 (예: sigma_max)"],
    ["reference", "기준값", "수 또는 식 (예: 250 MPa)"],
    ["tol", "허용치", "절대 오차 한계 (예: 5 MPa)"],
    ["tol_source", "허용치 근거", "문헌·표·식 번호"],
  ];
  const KEY_ORDER = ["reference", "tol", "tol_source", "target"];
  const REQUIRED = ["reference", "tol", "tol_source"];
  const LABEL = Object.fromEntries(FIELDS.map(([k, n]) => [k, n]));
  // 판정마다 글자·기호·색 class 를 모두 준다 — 색만으로 구분하지 않는다.
  const VERDICT = { pass: ["✓", "통과", "s-pass"], fail: ["✗", "실패", "s-fail"], unsupported: ["–", "미지원", "v-unsupported"] };
  const states = new WeakMap();

  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  const shown = (raw) => (raw == null ? "" : typeof raw === "string" ? raw : JSON.stringify(raw));

  function inputError(spec) {
    for (const key of REQUIRED) {
      const value = spec?.[key];
      if (value == null || (typeof value === "string" && !value.trim())) return `${LABEL[key]}(${key})이 필요합니다`;
    }
    if (typeof spec.tol_source !== "string") return "허용치 근거(tol_source)는 문자열이어야 합니다";
    if (typeof spec.tol === "number" && (!Number.isFinite(spec.tol) || spec.tol < 0)) return "허용치는 유한한 0 이상의 값이어야 합니다";
    if (spec.target != null && typeof spec.target !== "string") return "비교 대상(target)은 식을 적은 문자열이어야 합니다";
    return "";
  }

  // 고친 칸만 글로 바꾸고 안 건드린 칸은 저장된 값(수일 수 있음)을 그대로 돌려준다. target 은 비면 키를 뺀다.
  function makeSpec(base, values, dirty) {
    const out = {};
    for (const key of KEY_ORDER) {
      const value = dirty.has(key) ? values[key].trim() : base?.[key];
      if (value === undefined || value === null) continue;
      if (dirty.has(key) && value === "" && (key === "target" || base?.[key] === undefined)) continue;
      out[key] = value;
    }
    return out;
  }
  const same = (a, b) => JSON.stringify(KEY_ORDER.map((k) => a?.[k] ?? null)) === JSON.stringify(KEY_ORDER.map((k) => b?.[k] ?? null));

  // 수치가 없거나(null — 넘침 등) 유한하지 않으면 그 칸을 비워 그린다.
  const num = (q) => (typeof q?.v === "number" && Number.isFinite(q.v) ? `${Number(q.v.toPrecision(12))}${q.unit ? ` ${q.unit}` : ""}` : "");
  // 판정 표시: 글자 + 기호 + 색 class. 오류 결과는 판정이 아니라 오류로 알린다.
  function judgement(doc, spec, result) {
    const box = el(doc, "div");
    box.className = "verify-judge";
    const line = el(doc, "p");
    const verify = result?.verify;
    if (result?.error) {
      line.textContent = `판정 오류: ${result.error}`;
      line.className = "result error";
      line.setAttribute("role", "alert");
      box.append(line);
      return box;
    }
    if (!verify) {
      const bad = inputError(spec || {});
      line.textContent = bad ? `입력 오류: ${bad}` : "아직 계산하지 않았습니다";
      line.setAttribute("role", bad ? "alert" : "status");
      box.append(line);
      return box;
    }
    const [glyph, label, cls] = VERDICT[verify.verdict] || VERDICT.unsupported;
    const chip = el(doc, "span", `${glyph} ${verify.label || label}`);
    chip.className = `chip ${cls}`;
    line.append(chip);
    line.setAttribute("role", "status");
    box.append(line);
    if (verify.reason) {
      box.append(el(doc, "p", verify.reason));
      return box;
    }
    const list = el(doc, "dl");
    for (const [key, name] of [["actual", "실제값"], ["reference", "기준값"], ["diff", "차이"], ["tol", "허용치"]]) {
      if (!verify[key]) continue;
      list.append(el(doc, "dt", name), el(doc, "dd", num(verify[key])));
    }
    box.append(list, el(doc, "p", verify.display ? `수치는 ${verify.display} 단위로 표시합니다` : "수치는 SI 단위로 표시합니다"));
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
    // op 는 늘 지금 화면의 네 칸 값이 바탕이다 — 응답 전 수정(s.queued)도 이미 들어 있는 값으로 친다.
    const mine = Object.fromEntries(FIELDS.map(([k]) => [k, s.inputs[k].value]));
    const base = s.queued || s.spec;
    const touched = new Set(FIELDS.map(([k]) => k).filter((k) => mine[k].trim() !== shown(base?.[k]).trim()));
    const spec = makeSpec(base, mine, touched);
    if (typeof s.row.edit !== "function") {
      fail(s, Error("이 화면에서는 아직 검증 블록을 저장할 수 없습니다"));
      return Promise.resolve(false);
    }
    if (same(spec, base) && !s.error) {
      // 보낼 게 없다. 응답을 기다리는 저장이 있으면 그것이 끝난 뒤의 결과를 돌려준다(dirty 는 그 응답이 비운다).
      if (!s.busy) s.dirty.clear();
      return s.chain.then(() => !s.error);
    }
    const op = { op: "kind", kind: "verify", region: s.row.view.id, spec };
    s.queued = spec;
    s.busy++;
    status(s, "저장 대기", false);
    const job = s.chain.then(async () => {
      try {
        if ((await s.row.edit(op)) !== true) throw Error("저장하지 못했습니다. 다시 저장하세요");
        s.spec = spec;
        // 응답을 기다리는 사이 더 친 글이 있으면 그 글이 아직 미확정이다.
        if (FIELDS.every(([k]) => s.inputs[k].value === mine[k])) {
          s.dirty.clear();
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

  function paint(s) {
    s.judge.replaceChildren(judgement(s.doc, s.spec, s.row.result));
  }

  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep"; // 앱의 수식 편집기에 검증 op 를 보내지 않는다.
    if (row.out) row.out.hidden = true; // 판정은 아래 표시가 맡는다
    const spec = row.view.spec || {};
    const s = { row, doc, spec, chain: Promise.resolve(), busy: 0, dirty: new Set(), error: "", queued: null, composing: false, inputs: {} };
    const form = el(doc, "div");
    form.className = "verify-form";
    for (const [key, name, hint] of FIELDS) {
      const input = el(doc, "input");
      input.type = "text";
      input.value = shown(spec[key]);
      input.placeholder = hint;
      input.spellcheck = false;
      input.setAttribute("aria-label", `${name}${key === "target" ? "" : " (필수)"} — ${hint}`);
      s.inputs[key] = input;
      const wrap = el(doc, "label");
      wrap.append(el(doc, "span", name), input);
      form.append(wrap);
      input.addEventListener("input", () => { s.dirty.add(key); });
      input.addEventListener("compositionstart", () => { s.composing = true; });
      input.addEventListener("compositionend", () => { s.composing = false; });
      const commit = () => { if (!s.composing && s.dirty.size) send(s); };
      input.addEventListener("change", commit);
      input.addEventListener("blur", commit);
      input.addEventListener("keydown", (e) => {
        if (e.key === "Enter" && !isImeKeyEvent(e) && !s.composing) { e.preventDefault(); send(s); }
      });
    }
    s.status = el(doc, "p");
    s.status.setAttribute("role", "status");
    s.retry = el(doc, "button", "다시 저장");
    s.retry.type = "button";
    s.retry.hidden = true;
    s.retry.addEventListener("click", () => send(s));
    s.judge = el(doc, "div");
    if (typeof row.edit !== "function") {
      for (const input of Object.values(s.inputs)) input.readOnly = true;
      status(s, "검증 블록 저장 연결 전 — 글은 보존됩니다", false);
    }
    states.set(row, s);
    paint(s);
    const hint = el(doc, "p", "비교 대상이 허용치 안이면 통과, 밖이면 실패, 대상을 못 구하거나 비교 대상이 없으면 미지원입니다 · Enter 로 적용");
    hint.className = "static";
    const box = el(doc, "div");
    box.className = "verify-edit";
    box.append(form, hint, s.retry, s.status, s.judge);
    row.body.append(box);
  }

  // Rust 응답(확정·undo·redo·재계산) 뒤: 판정은 항상 새 결과로, 칸은 미확정 글이 없을 때만 저장된 값으로 맞춘다.
  function update(row) {
    const s = states.get(row);
    if (!s) return;
    if (!s.busy && !s.dirty.size) {
      const spec = row.view.spec || {};
      if (!same(spec, s.spec)) {
        s.spec = spec;
        for (const [key] of FIELDS) s.inputs[key].value = shown(spec[key]);
        s.error = "";
        s.retry.hidden = true;
        status(s, "", false);
      }
    }
    paint(s);
  }

  // 인쇄 조각: 입력 네 칸과 판정(글자 + 기호), 값이 있으면 실제값·차이. 판정 결과는 인쇄 요약의 results 에서 온다.
  function print(doc, region, ctx) {
    const box = el(doc, "div");
    box.className = "pregion verify";
    const spec = region.spec || {};
    const result = ctx?.results?.[region.id] ?? region.result;
    const verify = result?.verify;
    if (verify) {
      const [glyph, label, cls] = VERDICT[verify.verdict] || VERDICT.unsupported;
      const chip = el(doc, "span", `${glyph} ${verify.label || label}`);
      chip.className = `chip ${cls}`;
      const head = el(doc, "p");
      head.append(chip);
      box.append(head);
      if (verify.reason) box.append(el(doc, "p", verify.reason));
    }
    const list = el(doc, "dl");
    for (const [key, name] of FIELDS) list.append(el(doc, "dt", name), el(doc, "dd", shown(spec[key]) || "미입력"));
    if (verify && !verify.reason) for (const [key, name] of [["actual", "실제값"], ["diff", "차이"]]) if (verify[key]) list.append(el(doc, "dt", name), el(doc, "dd", num(verify[key])));
    box.append(list);
    return box;
  }

  const def = {
    order: 80, label: "검증 블록", draw, update, print,
    menu: { id: "add-verify", icon: "plus", label: "검증 영역 넣기", insert: () => ({ kind: "verify" }) },
    // 저장 실패·미확정 글이 있으면 문서 떠나기를 멈춘다.
    async flush(row) {
      const s = states.get(row);
      if (!s) return true;
      if (s.dirty.size) await send(s);
      await s.chain;
      return !s.dirty.size && !s.error;
    },
  };
  if (root.padKinds) root.padKinds.register("verify", def);
  if (typeof module === "object" && module.exports) module.exports = { inputError, makeSpec, judgement, def, states, FIELDS };
})(typeof window !== "undefined" ? window : globalThis);
