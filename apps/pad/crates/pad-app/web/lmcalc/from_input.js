// 계산 창구 입력(JSON) → 계산기 화면 상태(R0762): `logic.js` `toInput` 의 되돌림. 문서의 LM 요약(regions/lmcalc.js)을 누르거나 계산 파일을 열 때 그 입력으로 화면을 다시 연다.
// 계산은 하지 않는다 — 수를 글로 옮길 뿐이다. toInput(fromInput(toInput(상태))) 가 toInput(상태) 와 같아야 한다(tests/lmcalc_doc.test.js). 계산 파일의 data.draft(logic.toDraft)가 있으면 미완성 칸도 되살린다. 고전 스크립트: window.padLmFromInput.
(function (root) {
  const G = root.padLmLogic || (typeof require === "function" ? require("./logic.js") : null);
  const obj = (v) => (v && typeof v === "object" && !Array.isArray(v) ? v : {});
  const list = (v) => (Array.isArray(v) ? v.map(obj) : []);
  const text = (v) => (v === undefined || v === null ? "" : String(v));
  /** 빈 상태의 칸(base)마다 입력에 있으면 글로, 없으면 그대로. */
  const fill = (base, from) => Object.fromEntries(Object.entries(base).map(([k, v]) => [k, k in obj(from) ? text(from[k]) : v]));

  function mass(m) {
    const out = { ...G.newMass(), name: text(m.name), carried: m.carried || "both", x_mm: text(m.x_mm), y_mm: text(m.y_mm), z_mm: text(m.z_mm), mass_kg: text(m.mass_kg) };
    if (m.size_mm !== undefined || m.material !== undefined || m.density_kg_m3 !== undefined) {
      out.mode = "size";
      if (Array.isArray(m.size_mm)) out.size = [0, 1, 2].map((i) => text(m.size_mm[i]));
      out.material = m.density_kg_m3 !== undefined ? "직접" : text(m.material);
      out.density = text(m.density_kg_m3);
    }
    return out;
  }
  const force = (f) => ({ ...fill(G.newForce(), f), phase: f.phase || "all", carried: f.carried || "both" });

  function fromInput(input, draft) {
    const i = obj(input);
    const state = G.newState();
    const layout = obj(i.layout);
    const key = Object.keys(G.LAYOUTS).find((k) => G.LAYOUTS[k].rails === layout.rails && G.LAYOUTS[k].blocks_per_rail === layout.blocks_per_rail);
    if (key) state.layoutKey = key;
    state.layout = fill(state.layout, layout);
    state.posture = fill(state.posture, i.posture);
    state.motion = fill(state.motion, i.motion);
    const usage = obj(i.usage);
    state.usage = usage.cycles_per_day !== undefined ? { per: "day", count: text(usage.cycles_per_day) } : { per: "hour", count: text(usage.cycles_per_hour) };
    state.masses = list(i.masses).map(mass);
    state.forces = list(i.forces).map(force);
    state.drive = fill(state.drive, i.drive);
    state.space = fill(state.space, i.space);
    state.series_priority = Array.isArray(i.series_priority) ? i.series_priority.map(text) : [];
    state.machine = text(i.machine);
    state.criteria = fill(state.criteria, i.criteria);
    state.fW = text(i.fW);
    state.vibration_or_impact = i.vibration_or_impact === true;
    state.rail = { ...fill(state.rail, i.rail), tapped: obj(i.rail).tapped === true };
    state.selected = fill(state.selected, i.selected);
    for (const d of list(obj(draft).masses)) {
      const m = state.masses[d.index];
      if (m) Object.assign(m, { mode: "size", size: [0, 1, 2].map((k) => text(d.size?.[k])), material: text(d.material), density: text(d.density) });
    }
    if (obj(draft).fS_reason) state.criteria.fS_reason = text(draft.fS_reason);
    return state;
  }

  if (typeof module === "object" && module.exports) module.exports = fromInput;
  else root.padLmFromInput = fromInput;
})(typeof window !== "undefined" ? window : globalThis);
