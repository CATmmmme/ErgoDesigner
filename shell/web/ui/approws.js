// 앱별 설정 줄 그리기(R0746 나2 2단계, 설계 연동.md §20) — 노트·패드·허브 탭이 `__ergoSettings()` 로 알린 줄(껍데기 `app_settings.rs` 가 거른 것)을 설정 탭 한 틀에 그린다.
// 줄 종류 여섯: action(그 앱 안의 창을 여는 단추 — 아직 한 틀로 옮기지 못한 묶음의 문)·switch(스위치)·number(미닫이+숫자 칸, `reset` 이면 [기본값])·choice(셋 이하는 라디오, 그 위는 목록)·text(입력을 마치면)·color(견본+직접 고르기, `reset` 이면 [기본값]).
// 저장은 바로 하나뿐이다 — 칸을 사용자가 바꾼 순간(change)에만 `send(id, 값)` 이 가고, 그리기·갱신은 값을 보내지 않는다(기본값으로 덮어쓰는 길이 없다). 끝난 뒤의 새 값은 앱이 다시 알린다(`update`).
// DOM 만 만진다 — 저장·알림은 부르는 쪽(settings.js)이 맡는다. 값이 null 이면 '모름'(칸을 끄고 비워 둔다) — 모르는 값을 기본값처럼 보이지 않는다.

/** 줄을 `group` 순서대로 묶는다 — 앱이 알린 순서를 지킨다 */
export function groupRows(rows) {
  const out = [];
  for (const r of rows || []) {
    let g = out.find((x) => x.name === r.group);
    if (!g) { g = { name: r.group, rows: [] }; out.push(g); }
    g.rows.push(r);
  }
  return out;
}

const h = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") e.className = v;
    else if (k === "text") e.textContent = v;
    else e.setAttribute(k, v === true ? "" : String(v));
  }
  e.append(...kids.filter(Boolean));
  return e;
};

const inside = (node) => !!node && node.contains(document.activeElement);

/**
 * 줄 하나를 만든다. `send(id, value)` 는 값을 앱에 보낸다(Promise). 돌려줌 {el, update(row)} — update 는 앱이 새 값을 알렸을 때 칸만 고친다(쓰는 중인 칸은 건드리지 않는다).
 */
export function buildRow(row, send) {
  let cur = row;
  const uid = `ar-${row.id.replace(/[^a-z0-9_-]/gi, "_")}-${Math.random().toString(36).slice(2, 7)}`;
  const nameEl = h("span", { class: "ar-name", id: `${uid}-n`, text: row.name });
  const head = h("div", { class: "ar-head" }, nameEl, row.scope ? h("span", { class: "ar-scope", text: row.scope }) : null);
  const desc = row.desc ? h("p", { class: "muted ar-desc", id: `${uid}-d`, text: row.desc }) : null;
  const why = h("p", { class: "muted ar-why", id: `${uid}-w`, hidden: true });
  // 거절·실패(send 가 false)면 칸을 앱이 알린 값으로 되돌려 다시 그린다 — 쓰던 칸도 포함(안 그러면 거절된 글·숫자가 칸에 남아 저장된 것처럼 보인다)
  const commit = async (v) => { if ((await send(cur.id, v)) === false) ctl.set(true); };
  const unknown = () => cur.value === null || cur.value === undefined;
  let ctl;
  const rst = (reset) => { if (reset) reset.setAttribute("aria-label", `${row.name} 기본값`); return reset; };
  if (row.type === "switch") {
    const box = h("input", { type: "checkbox", class: "ar-switch", role: "switch", "aria-labelledby": `${uid}-n`, "aria-describedby": desc ? `${uid}-d` : null });
    box.addEventListener("change", () => commit(box.checked));
    ctl = { nodes: [box], set: () => { box.indeterminate = unknown(); box.checked = cur.value === true; box.disabled = cur.disabled || unknown(); }, controls: [box] };
  } else if (row.type === "number") {
    const m = row.mul || 1; // 화면에 보이는 값 = 값 × m(허브 시계 크기 1.0 → 100%) — 앱에 보내는 값은 늘 원래 단위
    const r6 = (x) => Math.round(x * 1e6) / 1e6;
    const lo = r6(row.min * m), hi = r6(row.max * m), st = r6(row.step * m);
    const range = h("input", { type: "range", class: "ar-range", min: lo, max: hi, step: st, "aria-labelledby": `${uid}-n` });
    const num = h("input", { type: "number", class: "ar-num", min: lo, max: hi, step: st, inputmode: "decimal", "aria-label": `${row.name} 숫자` });
    const unit = row.unit ? h("span", { class: "ar-unit muted", text: row.unit }) : null;
    const reset = rst(row.reset ? h("button", { type: "button", class: "ar-reset", text: "기본값" }) : null);
    const fill = () => range.style.setProperty("--pf", String((Number(range.value) - lo) / ((hi - lo) || 1)));
    range.addEventListener("input", () => { num.value = range.value; fill(); }); // 끄는 동안은 숫자만 따라가고 보내지 않는다 — 놓을 때(change) 한 번 저장
    range.addEventListener("change", () => commit(r6(Number(range.value) / m)));
    num.addEventListener("change", () => {
      const n = num.valueAsNumber;
      if (!Number.isFinite(n)) { ctl.set(true); return; } // 못 읽는 글은 앱 값으로 되돌린다 — 보내지 않는다
      const v = Math.min(hi, Math.max(lo, n));
      num.value = String(r6(v)); range.value = String(r6(v)); fill();
      commit(r6(v / m));
    });
    if (reset) reset.addEventListener("click", () => commit(null));
    ctl = {
      nodes: [range, num, unit, reset],
      controls: [range, num, reset].filter(Boolean),
      set: (force) => {
        const off = cur.disabled || unknown();
        if (force || (!inside(num) && !inside(range))) { const v = unknown() ? "" : String(r6(cur.value * m)); range.value = unknown() ? String(lo) : v; num.value = v; fill(); }
        range.disabled = num.disabled = off;
        if (reset) reset.disabled = off || cur.isDefault === true;
      },
    };
  } else if (row.type === "choice") {
    const opts = row.options;
    if (opts.length <= 3) {
      const name = `${uid}-r`;
      const radios = opts.map((o) => {
        const input = h("input", { type: "radio", name, value: o.value });
        input.addEventListener("change", () => { if (input.checked) commit(o.value); });
        return { input, el: h("label", { class: "ar-opt" }, input, h("span", { text: o.label })) };
      });
      ctl = {
        nodes: [h("div", { class: "ar-radios", role: "radiogroup", "aria-labelledby": `${uid}-n` }, ...radios.map((r) => r.el))],
        controls: radios.map((r) => r.input),
        set: () => { for (const r of radios) { r.input.checked = r.input.value === cur.value; r.input.disabled = cur.disabled || unknown(); } },
      };
    } else {
      const sel = h("select", { class: "ar-select", "aria-labelledby": `${uid}-n` }, h("option", { value: "", text: "—", disabled: true }), ...opts.map((o) => h("option", { value: o.value, text: o.label })));
      sel.addEventListener("change", () => commit(sel.value));
      ctl = { nodes: [sel], controls: [sel], set: () => { sel.value = unknown() ? "" : cur.value; sel.disabled = cur.disabled || unknown(); } };
    }
  } else if (row.type === "text") {
    const input = h("input", { type: "text", class: "ar-text", spellcheck: "false", autocomplete: "off", placeholder: row.placeholder || null, "aria-labelledby": `${uid}-n`, "aria-describedby": desc ? `${uid}-d` : null });
    input.addEventListener("change", () => commit(input.value)); // Enter·칸을 벗어날 때 — 입력 중에는 보내지 않는다
    ctl = { nodes: [input], controls: [input], set: (force) => { if (force || !inside(input)) input.value = unknown() ? "" : String(cur.value); input.disabled = cur.disabled || unknown(); } };
  } else if (row.type === "action") {
    const btn = h("button", { type: "button", class: "ar-action", id: `${uid}-b`, text: row.label || "열기", "aria-labelledby": `${uid}-n ${uid}-b` }); // 이름: 줄 이름 + 단추 글
    btn.addEventListener("click", () => commit(true));
    ctl = { nodes: [btn], controls: [btn], set: () => { btn.disabled = cur.disabled; } };
  } else {
    // color
    const free = h("input", { type: "color", class: "ar-color", "aria-label": `${row.name} 직접 고르기` });
    free.addEventListener("change", () => commit(free.value));
    const reset = rst(row.reset ? h("button", { type: "button", class: "ar-reset", text: "기본값" }) : null);
    if (reset) reset.addEventListener("click", () => commit(null));
    const sw = (row.swatches || []).map((hex) => {
      const b = h("button", { type: "button", class: "ar-swatch", title: hex, "aria-label": `${row.name} ${hex}`, "aria-pressed": "false" });
      b.style.setProperty("--sw", hex);
      b.addEventListener("click", () => commit(hex));
      return b;
    });
    ctl = {
      nodes: [h("div", { class: "ar-swatches", role: "group", "aria-labelledby": `${uid}-n` }, ...sw, free), reset],
      controls: [free, reset, ...sw].filter(Boolean),
      set: () => {
        const off = cur.disabled || unknown();
        if (!unknown()) free.value = cur.value;
        sw.forEach((b, i) => { b.setAttribute("aria-pressed", String(!unknown() && row.swatches[i] === cur.value)); });
        for (const c of [free, ...sw]) c.disabled = off;
        if (reset) reset.disabled = off || cur.isDefault === true;
      },
    };
  }
  const el = h("div", { class: `ar-row ar-t-${row.type}`, "data-id": row.id }, head, desc, h("div", { class: "ar-ctl" }, ...ctl.nodes), why);
  const update = (next) => {
    cur = next;
    ctl.set(false);
    const text = next.disabled ? next.why || "지금은 바꿀 수 없어요" : "";
    why.hidden = !text;
    why.textContent = text;
  };
  for (const c of ctl.controls) if (!c.classList.contains("ar-reset")) c.setAttribute("aria-describedby", [desc && `${uid}-d`, `${uid}-w`].filter(Boolean).join(" ")); // 꺼진 까닭(`ar-why`)도 칸의 설명으로 잇는다
  update(row);
  return { el, update, controls: ctl.controls };
}
