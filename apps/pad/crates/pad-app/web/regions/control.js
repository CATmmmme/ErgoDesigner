// 컨트롤 K1. 네이티브 HTML 입력의 키보드·낭독기 동작을 쓴다(참고처 Material Design 3).
// 저장: kind, bind(이름), value(JSON 스칼라), min/max/step, options[{label,value}], label.
// 공용 화면 연결 계약(C2 소유): row.edit(op) → Promise<boolean>, 응답 뒤 def.update(row).
// row.edit 는 앱의 직렬 edit/patch/flush 경로를 써야 한다. 없으면 저장을 막고 연결 전임을 알린다.
// resolve 연결 계약(T1 소유): Rust control::source(spec). 이 파일에서 식 계산·IPC 우회는 하지 않는다.
(function (root) {
  "use strict";
  const TYPES = ["slider", "combo", "check", "radio", "textbox", "button"];
  const MAX_COUNT = Number.MAX_SAFE_INTEGER;
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const scalar = (v) => typeof v === "string" || typeof v === "boolean" || (typeof v === "number" && Number.isFinite(v));
  const equal = (a, b) => typeof a === typeof b && a === b;
  function check(s) {
    if (!s || !TYPES.includes(s.kind)) throw Error("컨트롤 종류를 고르세요");
    if (typeof s.bind !== "string" || !s.bind.trim()) throw Error("바인딩 변수 이름을 적으세요");
    if (own(s, "label") && typeof s.label !== "string") throw Error("이름표는 문자열이어야 합니다");
    if (s.kind === "slider") {
      if (![s.min, s.max, s.step, s.value].every((n) => typeof n === "number" && Number.isFinite(n)) ||
          s.min >= s.max || s.step <= 0 || s.value < s.min || s.value > s.max || !Number.isFinite(s.max - s.min)) throw Error("범위·간격·값을 확인하세요");
      const ticks = (s.value - s.min) / s.step;
      // [사용자 2026-11-09] Rust 와 같은 8 epsilon 반올림 허용. 저장 값은 보정하지 않는다.
      if (!Number.isFinite(ticks) || Math.abs(ticks - Math.round(ticks)) > Number.EPSILON * 8 * Math.max(1, Math.abs(ticks))) throw Error("값은 min 에서 step 간격이어야 합니다");
    } else if (s.kind === "combo" || s.kind === "radio") {
      if (!Array.isArray(s.options) || !s.options.length || s.options.some((o, i) => !o || typeof o.label !== "string" || !scalar(o.value) || s.options.slice(0, i).some((p) => equal(p.value, o.value))) ||
          !s.options.some((o) => equal(o.value, s.value))) throw Error("선택 항목과 값을 확인하세요");
    } else if ((s.kind === "check" && typeof s.value !== "boolean") || (s.kind === "textbox" && typeof s.value !== "string") ||
               (s.kind === "button" && (!Number.isSafeInteger(s.value) || s.value < 0))) throw Error("값의 형식이 맞지 않습니다");
    return s;
  }
  const valueOp = (id, spec, value) => ({ op: "kind", kind: "control", name: "set", region: id, spec: check({ ...spec, value }) });
  const states = new WeakMap();
  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    const el = (tag, text) => {
      const e = doc.createElement(tag);
      if (text !== undefined) e.textContent = text;
      return e;
    };
    const box = el("div"), status = el("p"), form = el("div"), settings = el("details"), title = el("summary", "컨트롤 설정");
    box.className = "sel-form";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    settings.append(title);
    box.append(form, settings, status);
    row.body.append(box);
    row.mode = "control";
    const state = { row, doc, el, box, form, settings, title, status, spec: row.view.spec || {}, draft: null, busy: 0, chain: Promise.resolve(), version: 0, error: "", widgets: [] };
    states.set(row, state);
    const field = (name, input) => {
      const label = el("label");
      label.className = "sel-field";
      label.append(el("span", name), input);
      input.setAttribute("aria-label", name);
      input.style.minHeight = "var(--tap-min)";
      input.style.minWidth = "var(--tap-min)";
      input.className = "sel-in";
      return label;
    };
    const kind = el("select");
    TYPES.forEach((k) => { const option = el("option", k); option.value = k; kind.append(option); });
    kind.value = state.spec.kind || ""; // 초깃값·범위는 자동으로 정하지 않는다.
    settings.append(field("종류", kind));
    const inputs = {};
    for (const [key, name] of [["bind", "바인딩 변수"], ["label", "이름표"], ["value", "값(JSON)"], ["min", "최솟값(JSON)"], ["max", "최댓값(JSON)"], ["step", "간격(JSON)"], ["options", "선택 항목(JSON: label, value)"]]) {
      const input = el(key === "options" ? "textarea" : "input"); // type 은 안 쓴다: textarea.type 은 읽기 전용(대입하면 TypeError)이고 input 의 기본이 이미 text
      input.value = own(state.spec, key) ? (["bind", "label"].includes(key) ? state.spec[key] : JSON.stringify(state.spec[key])) : "";
      inputs[key] = input;
      settings.append(field(name, input));
    }
    state.config = { kind, inputs };
    state.settingsDirty = false;
    settings.addEventListener("input", () => { state.settingsDirty = true; state.version++; });
    settings.addEventListener("change", () => { state.settingsDirty = true; state.version++; });
    const save = el("button", "설정 저장");
    save.type = "button";
    save.className = "btn";
    settings.append(save);
    save.addEventListener("click", () => {
      try {
        const next = { ...state.spec, kind: kind.value, bind: inputs.bind.value.trim(), label: inputs.label.value };
        next.value = JSON.parse(inputs.value.value);
        for (const key of ["min", "max", "step", "options"]) {
          if (inputs[key].value.trim()) next[key] = JSON.parse(inputs[key].value);
          else delete next[key];
        }
        check(next);
        send(state, next);
      } catch (e) { fail(state, e); }
    });
    const retry = el("button", "다시 저장");
    retry.type = "button";
    retry.className = "btn";
    retry.hidden = true;
    retry.addEventListener("click", () => { if (state.draft) send(state, state.draft); });
    box.append(retry);
    state.retry = retry;
    state.save = save;
    state.field = field;
    render(state);
    return true;
  }
  function pending(s, on) {
    s.row.el.classList.toggle("pending", on);
    s.row.out?.setAttribute("aria-busy", String(on));
    // 공유 화면이 제공하면 하류의 비싼 영역도 미리보기 동안 pending 으로 표시한다.
    s.row.controlPending?.(on);
  }
  function fail(s, error) {
    s.error = String(error.message || error);
    s.status.textContent = s.error;
    s.status.setAttribute("role", "alert");
    s.retry.hidden = !s.draft;
    pending(s, !!s.draft);
  }
  function preview(s, value) {
    try {
      s.draft = valueOp(s.row.view.id, s.draft || s.spec, value).spec;
      s.version++;
      s.valueText.textContent = String(value);
      s.error = "";
      s.status.textContent = "확정 대기";
      pending(s, true);
    } catch (e) { fail(s, e); }
  }
  function send(s, next) {
    s.draft = next;
    if (typeof s.row.edit !== "function") {
      fail(s, Error("이 화면에서는 아직 컨트롤을 저장할 수 없습니다"));
      return Promise.resolve(false);
    }
    let op;
    try { op = { op: "kind", kind: "control", name: "set", region: s.row.view.id, spec: check(next) }; }
    catch (e) { fail(s, e); return Promise.resolve(false); }
    // 미변경 제스처는 op 를 만들지 않는다. 전송 중에는 마지막 예약값과 비교한다.
    if (JSON.stringify(next) === JSON.stringify(s.queued || s.spec) && !s.error) {
      if (!s.busy) { s.draft = null; pending(s, false); }
      return Promise.resolve(true);
    }
    const version = ++s.version;
    s.queued = next;
    s.busy++;
    s.status.setAttribute("role", "status");
    s.status.textContent = "저장 대기";
    pending(s, true);
    const job = s.chain.then(async () => {
      try {
        if (await s.row.edit(op) !== true) throw Error("저장하지 못했습니다. 다시 저장하세요");
        const rebuild = ["kind", "bind", "label", "min", "max", "step", "options"].some((key) => JSON.stringify(s.spec[key]) !== JSON.stringify(next[key]));
        s.spec = next;
        if (s.version === version) {
          s.draft = null;
          s.error = "";
          s.settingsDirty = false;
          s.retry.hidden = true;
          s.status.textContent = "저장됨";
          // 입력칸을 다시 만들지 않으므로 키보드 포커스가 유지된다.
          s.config.inputs.value.value = JSON.stringify(next.value);
          if (s.valueText) s.valueText.textContent = String(next.value);
          if (rebuild || !s.widgets.length) render(s);
        }
        return true;
      } catch (e) { fail(s, e); return false; }
      finally {
        s.busy--;
        if (!s.busy) { s.queued = null; pending(s, !!s.draft); }
      }
    });
    s.chain = job;
    return job;
  }
  function render(s) {
    const { el, form, field } = s;
    form.replaceChildren();
    s.widgets = [];
    const ready = typeof s.row.edit === "function";
    s.save.disabled = !ready;
    if (!ready) s.status.textContent = "컨트롤 저장 연결 전 — 값은 보존됩니다";
    let spec;
    try { spec = check(s.spec); }
    catch (e) { s.settings.open = true; if (ready) s.status.textContent = String(e.message); return; }
    const name = spec.label || spec.bind;
    const output = el("output", String(spec.value));
    output.setAttribute("aria-label", `${name} 값`);
    s.valueText = output;
    const wire = (input) => {
      input.disabled = !ready;
      input.addEventListener("keydown", (e) => {
        if (e.key === "Escape" && !isImeKeyEvent(e) && !s.busy) {
          e.preventDefault();
          s.draft = null; s.error = "";
          pending(s, false);
          s.status.textContent = "변경 취소";
          render(s);
          s.widgets[0]?.focus();
        }
      });
      s.widgets.push(input);
      return input;
    };
    if (spec.kind === "radio") {
      const group = el("fieldset"), legend = el("legend", name);
      group.append(legend);
      spec.options.forEach((option, i) => {
        const input = wire(el("input"));
        input.type = "radio";
        input.name = `control-${s.row.view.id}`;
        input.value = String(i);
        input.checked = equal(option.value, spec.value);
        input.addEventListener("change", () => { if (input.checked) send(s, valueOp(s.row.view.id, s.spec, option.value).spec); });
        group.append(field(option.label, input));
      });
      form.append(group);
    } else {
      const input = wire(el(spec.kind === "combo" ? "select" : spec.kind === "button" ? "button" : "input"));
      if (spec.kind === "slider") {
        Object.assign(input, { type: "range", min: String(spec.min), max: String(spec.max), step: String(spec.step), value: String(spec.value) });
        input.addEventListener("input", () => preview(s, Number(input.value)));
        // pointerup は使わない: ネイティブ change はマウス・タッチ・キーボードすべての確定を表す。
        input.addEventListener("change", () => send(s, valueOp(s.row.view.id, s.spec, Number(input.value)).spec));
        input.addEventListener("pointercancel", () => { s.draft = null; pending(s, false); input.value = String(s.spec.value); output.textContent = String(s.spec.value); });
      } else if (spec.kind === "combo") {
        spec.options.forEach((option, i) => { const o = el("option", option.label); o.value = String(i); input.append(o); });
        input.value = String(spec.options.findIndex((o) => equal(o.value, spec.value)));
        input.addEventListener("change", () => send(s, valueOp(s.row.view.id, s.spec, spec.options[Number(input.value)].value).spec));
      } else if (spec.kind === "check") {
        input.type = "checkbox";
        input.checked = spec.value;
        input.addEventListener("change", () => send(s, valueOp(s.row.view.id, s.spec, input.checked).spec));
      } else if (spec.kind === "textbox") {
        input.type = "text"; input.value = spec.value;
        let composing = false;
        input.addEventListener("compositionstart", () => { composing = true; });
        input.addEventListener("compositionend", () => { composing = false; preview(s, input.value); });
        input.addEventListener("input", () => preview(s, input.value));
        const commit = () => { if (!composing) send(s, valueOp(s.row.view.id, s.spec, input.value).spec); };
        input.addEventListener("change", commit);
        input.addEventListener("blur", commit);
        input.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e) && !composing) { e.preventDefault(); commit(); } });
      } else {
        input.type = "button"; input.textContent = name;
        // Q-K: 클릭/Space/Enter 모두 브라우저가 click 하나로 낸다. 스크립트·외부 실행 없음.
        input.addEventListener("click", () => {
          const current = s.draft || s.spec;
          if (current.value >= MAX_COUNT) return fail(s, Error("누른 횟수 상한입니다"));
          send(s, valueOp(s.row.view.id, current, current.value + 1).spec);
          output.textContent = String(s.draft?.value ?? s.spec.value);
        });
      }
      form.append(field(name, input));
    }
    form.append(output);
  }
  function update(row) {
    const s = states.get(row);
    if (!s || s.busy || s.draft || s.settingsDirty) return;
    if (JSON.stringify(s.spec) === JSON.stringify(row.view.spec)) return;
    s.spec = row.view.spec || {};
    s.config.kind.value = s.spec.kind || "";
    for (const [key, input] of Object.entries(s.config.inputs)) input.value = own(s.spec, key) ? (["bind", "label"].includes(key) ? s.spec[key] : JSON.stringify(s.spec[key])) : "";
    render(s);
  }
  const def = {
    order: 60, label: "컨트롤", draw, update,
    menu: { id: "add-control", icon: "plus", label: "컨트롤 영역 넣기", insert: () => ({ kind: "control" }) },
    // 공용 flush 는 등록된 flush 를 await 해야 한다(저장 실패/미완성 설정이면 문서 떠나기를 멈춘다).
    async flush(row) {
      const s = states.get(row);
      if (!s) return true;
      if (s.settingsDirty) return false;
      if (s.draft) await send(s, s.draft);
      await s.chain;
      return !s.draft && !s.error;
    },
    print(document, region) {
      const box = document.createElement("div");
      box.className = "pregion control";
      const s = region.spec;
      try { check(s); box.textContent = `${s.label || s.bind}: ${String(s.value)}`; }
      catch { box.textContent = "(컨트롤 미설정 — 값 보존)"; }
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("control", def);
  if (typeof module === "object" && module.exports) module.exports = { check, valueOp, def, states };
})(typeof window !== "undefined" ? window : globalThis);
