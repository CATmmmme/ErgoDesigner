// 작업대 입력 칸 한 개(R0716 ③-1): 부품 작업대의 검토 묶음과 계산·조회 작업대가 같은 칸을 쓴다 — 고를 수 있는 입력은 '기본 — …' 이 첫 보기인 선택 상자,
// 그 밖은 글 입력칸(수는 치다 쉬면 600 ms 뒤·Enter·칸을 떠날 때 확정, 수 글에 단위를 덧붙인다). 칸은 값을 쥐지 않는다 — 입력 핀 글을 onPin 으로 알리고, 화면이 다시 그릴 때 sync(글)로 맞춘다.
// 고전 스크립트: window.padWbFields. 짝: parts_view.js·tool_view.js.
(function (root) {
  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  /**
   * 숫자만 친 글에 도구 단위를 붙인다("1500" → "1500 mm"). 식·이미 단위가 있는 글은 그대로.
   * 지수 표기(`2.1e5`, 문법 number 의 exp)도 맨 숫자다 — pad-core selector.rs 의 bare_number 가 그것도 단위 없는 숫자로 거절한다.
   * 작업대 칸·영역 카드 칸(app.js selPairs)이 이 함수 하나를 쓴다. 개수·무차원 핀은 unitSuffix 가 빈 글이라 그대로.
   */
  const unitText = (ctx, text, unit) => {
    const t = String(text).trim();
    return t && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(t) ? `${t}${ctx.helpers.unitSuffix(unit)}` : t;
  };
  /**
   * 입력 명세(selector_tools 의 inputs 항목) 한 개의 칸. 돌려주는 것: label(요소)·el(select|input)·sync(글).
   * onPin(글) — 핀 글이 정해졌다(빈 글 = 핀을 지우고 도구 기본값). 확정 안 된 글이 있으면 el.dataset.dirty = "1"(Ctrl+Z 를 칸에 맡기는 표지, panel.js textUndoOwned).
   */
  function make(document, ctx, input, { onPin }) {
    const key = input.key;
    const label = ce(document, "label", "wb-field");
    label.append(ce(document, "span", "wb-field-l", input.label || key));
    let el;
    if (Array.isArray(input.options) && input.options.length) {
      el = ce(document, "select", "wb-in");
      const first = input.options.find((o) => o.value === input.value) || input.options[0];
      el.append(Object.assign(ce(document, "option", "", `기본 — ${first.label ?? first.value}`), { value: "" }));
      const known = new Set([""]);
      for (const o of input.options) {
        const v = ctx.helpers.choiceText(o.value, input.unit);
        if (known.has(v)) continue;
        known.add(v);
        el.append(Object.assign(ce(document, "option", "", o.label ?? String(o.value)), { value: v }));
      }
      el.known = known;
      el.addEventListener("change", () => onPin(el.value));
    } else {
      el = ce(document, "input", "wb-in");
      el.type = "text";
      el.spellcheck = false;
      el.autocomplete = "off";
      el.placeholder = ctx.helpers.placeholder(input);
      let t = null;
      const commit = () => { clearTimeout(t); onPin(input.kind === "number" ? unitText(ctx, el.value, input.unit) : el.value); el.dataset.dirty = ""; };
      el.addEventListener("input", () => { el.dataset.dirty = "1"; clearTimeout(t); t = setTimeout(commit, 600); });
      el.addEventListener("keydown", (e) => { if (e.key === "Enter" && !root.isImeKeyEvent?.(e)) { e.preventDefault(); commit(); } });
      el.addEventListener("change", commit);
    }
    el.setAttribute("aria-label", `${input.label || key}${input.unit ? ` (${input.unit})` : ""}`);
    el.dataset.fk = `pin:${key}`;
    label.append(el);
    // 값·안내글에 이미 단위가 붙는 숫자 칸(unitText·placeholder)은 옆에 단위를 또 달지 않는다(R0737 polish).
    const unitInside = el.tagName === "INPUT" && input.kind === "number" && !!ctx.helpers.unitSuffix(input.unit);
    if (input.unit && !unitInside) label.append(ce(document, "span", "wb-field-u", input.unit));
    const sync = (text) => {
      if (document.activeElement === el || el.dataset.dirty === "1") return;
      if (el.tagName === "SELECT" && !el.known.has(text)) { el.append(Object.assign(ce(document, "option", "", text), { value: text })); el.known.add(text); }
      el.value = text;
    };
    return { label, el, sync };
  }
  const api = { make, unitText };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbFields = api;
})(typeof window !== "undefined" ? window : globalThis);
