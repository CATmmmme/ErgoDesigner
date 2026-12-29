// LM 가이드 계산기(R0762)의 화면 없는 순수 논리: 화면 상태 → 입력 JSON, 배치 그림 좌표 변환, 요청 순서.
// 계산은 하지 않는다 — 하중·안전계수·수명·등급·주문 형번은 모두 팩(lm_calc)의 답이다. 고전 스크립트: window.padLmLogic.
(function (root) {
  const TOOL = "lm_calc";
  /** 도구 목록의 이 도구가 계산기인가 — 도구 id 는 여기서만 견준다(영역을 넣지 않고 전용 화면을 연다). */
  const isTool = (id) => id === TOOL;
  const UNDO_STEPS = 100;
  /** 첫 판의 배치. 레일 1개를 더할 때 여기에 한 줄을 보태고 화면에 고르는 칸을 둔다. */
  const LAYOUTS = { "2x2": { rails: 2, blocks_per_rail: 2, label: "레일 2개 · 블록 4개" } };
  const POSTURES = [["horizontal", "수평"], ["vertical", "수직"], ["wall", "벽면"], ["slant_lateral", "가로 기울임"], ["slant_frontal", "세로 기울임"]];
  const CARRIED = [["both", "늘"], ["go", "갈 때만"], ["back", "올 때만"]];
  const FORCE_PHASES = [["all", "모든 구간"], ["accel", "가속"], ["steady", "등속"], ["decel", "감속"]];
  const SNAP_MM = 5;

  const newState = () => ({
    layoutKey: "2x2",
    layout: { rail_span_mm: "", block_span_mm: "" },
    posture: { kind: "", angle_deg: "" },
    motion: { stroke_mm: "", speed_m_s: "", accel_time_s: "", decel_time_s: "" },
    usage: { per: "hour", count: "" },
    masses: [],
    forces: [],
    drive: { y_mm: "", z_mm: "" },
    space: { max_height_mm: "", max_block_width_mm: "", max_rail_width_mm: "" },
    series_priority: [],
    machine: "",
    criteria: { fS_min: "", fS_reason: "", life_h: "" },
    fW: "",
    vibration_or_impact: false,
    rail: { end_margin_mm: "", length_mm: "", tapped: false },
    selected: { model: "", series: "", preload: "", preload_reason: "", accuracy: "", accuracy_reason: "" },
  });

  /** 밖에서 받은 상태(임시 보관)를 빈 상태의 모양에 맞춰 복사한다. */
  function restore(saved) {
    const out = newState();
    if (!saved || typeof saved !== "object") return out;
    const copy = JSON.parse(JSON.stringify(saved));
    for (const [k, v] of Object.entries(out)) {
      if (!(k in copy)) continue;
      out[k] = v && typeof v === "object" && !Array.isArray(v) ? { ...v, ...copy[k] } : copy[k];
    }
    return out;
  }

  const newMass = () => ({ name: "", mode: "mass", mass_kg: "", size: ["", "", ""], material: "", density: "", x_mm: "", y_mm: "", z_mm: "", carried: "both" });
  const newForce = () => ({ name: "", fx_N: "", fy_N: "", fz_N: "", x_mm: "", y_mm: "", z_mm: "", phase: "all", carried: "both" });

  /** 글 → 수. 빈 칸은 undefined(보내지 않음), 수가 아닌 글은 그대로 보내 엔진이 칸 오류를 낸다. */
  function num(v) {
    const t = String(v ?? "").trim().replace(/,/g, "");
    if (t === "") return undefined;
    const x = Number(t);
    return Number.isFinite(x) ? x : t;
  }
  /** 빈 값(undefined·"")을 뺀 객체. 남는 것이 없으면 undefined. */
  function pack(obj) {
    const out = {};
    for (const [k, v] of Object.entries(obj)) if (v !== undefined && v !== "") out[k] = v;
    return Object.keys(out).length ? out : undefined;
  }
  const positions = (p) => ({ x_mm: num(p.x_mm), y_mm: num(p.y_mm), z_mm: num(p.z_mm) });

  function massInput(m) {
    const out = { name: m.name.trim(), carried: m.carried, ...positions(m) };
    if (m.mode === "size") {
      const size = m.size.map(num);
      if (size.every((v) => v !== undefined)) out.size_mm = size;
      if (m.material === "직접") out.density_kg_m3 = num(m.density);
      else out.material = m.material;
    } else out.mass_kg = num(m.mass_kg);
    return pack(out);
  }
  const forceInput = (f) => pack({ name: f.name.trim(), fx_N: num(f.fx_N), fy_N: num(f.fy_N), fz_N: num(f.fz_N), ...positions(f), phase: f.phase, carried: f.carried });

  /** 화면 상태 → 계산 창구 입력(selection.calculate 의 건). */
  function toInput(s) {
    const L = LAYOUTS[s.layoutKey] || LAYOUTS["2x2"];
    const slant = s.posture.kind.startsWith("slant");
    const count = num(s.usage.count);
    const fsMin = num(s.criteria.fS_min);
    const sel = s.selected;
    const input = {
      layout: pack({ rails: L.rails, blocks_per_rail: L.blocks_per_rail, rail_span_mm: num(s.layout.rail_span_mm), block_span_mm: num(s.layout.block_span_mm) }),
      posture: pack({ kind: s.posture.kind, angle_deg: slant ? num(s.posture.angle_deg) : undefined }),
      motion: pack(Object.fromEntries(Object.entries(s.motion).map(([k, v]) => [k, num(v)]))),
      usage: count === undefined ? undefined : { [s.usage.per === "day" ? "cycles_per_day" : "cycles_per_hour"]: count },
      masses: s.masses.length ? s.masses.map((m) => massInput(m) || {}) : undefined,
      forces: s.forces.length ? s.forces.map((f) => forceInput(f) || {}) : undefined,
      drive: pack({ y_mm: num(s.drive.y_mm), z_mm: num(s.drive.z_mm) }),
      space: pack(Object.fromEntries(Object.entries(s.space).map(([k, v]) => [k, num(v)]))),
      series_priority: s.series_priority.length ? [...s.series_priority] : undefined,
      machine: s.machine,
      criteria: pack({ fS_min: fsMin, fS_reason: fsMin === undefined ? undefined : s.criteria.fS_reason.trim(), life_h: num(s.criteria.life_h) }),
      fW: num(s.fW),
      vibration_or_impact: s.vibration_or_impact ? true : undefined,
      rail: pack({ end_margin_mm: num(s.rail.end_margin_mm), length_mm: num(s.rail.length_mm), tapped: s.rail.tapped ? true : undefined }),
      selected: sel.model ? pack({ ...sel, preload_reason: sel.preload ? sel.preload_reason.trim() : "", accuracy_reason: sel.accuracy ? sel.accuracy_reason.trim() : "" }) : undefined,
    };
    return pack(input) || {};
  }

  /** 입력 JSON 에 안 남는 미완성 칸(계산 파일의 data.draft): 세 칸을 다 채우지 않은 크기, 재질·밀도 없이 고른 '크기+재질', 하한 없이 적은 사유. 없으면 undefined. 되살리기는 from_input.js. */
  function toDraft(s) {
    const masses = s.masses.flatMap((m, index) => {
      const whole = m.size.every((v) => num(v) !== undefined) && !(m.material === "직접" && num(m.density) === undefined);
      return m.mode === "size" && !whole ? [{ index, size: [...m.size], material: m.material, density: m.density }] : [];
    });
    const fS_reason = num(s.criteria.fS_min) === undefined ? s.criteria.fS_reason : "";
    return pack({ masses: masses.length ? masses : undefined, fS_reason });
  }

  /** 형번을 바꾸면 그 형번에서 확정한 예압·정도는 버린다. */
  function pick(state, model, series) {
    if (state.selected.model === model && state.selected.series === series) return;
    state.selected = { ...newState().selected, model, series };
  }

  // ---- 배치 그림 좌표 ----
  const val = (v) => { const x = num(v); return typeof x === "number" ? x : 0; };

  /** 그림에 담아야 하는 범위(mm): x·y 는 ± 반폭, z 는 [zLo, zHi]. */
  function needed(s) {
    const railHalf = val(s.layout.rail_span_mm) / 2 || 150;
    const blockHalf = val(s.layout.block_span_mm) / 2 || 100;
    let x = blockHalf + 60, y = railHalf + 30, zHi = 150, zLo = 0;
    const points = [...s.masses, ...s.forces];
    for (const p of points) {
      const half = p.mode === "size" ? [val(p.size[0]) / 2, val(p.size[1]) / 2, val(p.size[2]) / 2] : [0, 0, 0];
      x = Math.max(x, Math.abs(val(p.x_mm)) + half[0]);
      y = Math.max(y, Math.abs(val(p.y_mm)) + half[1]);
      zHi = Math.max(zHi, val(p.z_mm) + half[2]);
      zLo = Math.min(zLo, val(p.z_mm) - half[2]);
    }
    y = Math.max(y, Math.abs(val(s.drive.y_mm)));
    zHi = Math.max(zHi, val(s.drive.z_mm));
    zLo = Math.min(zLo, val(s.drive.z_mm));
    return { x, y, zHi, zLo };
  }

  /** 앞 틀을 되도록 유지한다(놓은 점이 배율 때문에 옮겨 보이지 않게). 넘치거나 훨씬 작아졌을 때만 다시 잡는다. */
  function keepFrame(prev, need) {
    const roomy = (v) => Math.ceil((v * 1.2) / 50) * 50;
    const out = {};
    for (const k of ["x", "y", "zHi"]) out[k] = prev && need[k] <= prev[k] && need[k] >= prev[k] * 0.4 ? prev[k] : roomy(need[k]);
    out.zLo = prev && need.zLo >= prev.zLo && (need.zLo <= prev.zLo * 0.4 || prev.zLo === 0) ? prev.zLo : need.zLo < 0 ? -roomy(-need.zLo) : 0;
    return out;
  }

  /** 그림의 배율. top·side = 그림 칸의 px 크기, 가로 원점은 가운데. 옆 그림은 되도록 위와 같은 배율(x 가 맞게)이고 높은 점이 있으면 옆만 줄인다. */
  function viewOf(frame, top, side, pad = { x: 34, y: 34 }) {
    const scale = Math.max(0.01, Math.min((top.w / 2 - pad.x) / frame.x, (top.h / 2 - pad.y) / frame.y));
    const sideScale = Math.max(0.01, Math.min(scale, (side.w / 2 - pad.x) / frame.x, (side.h - 2 * pad.y) / (frame.zHi - frame.zLo)));
    const cx = top.w / 2;
    const cy = top.h / 2;
    const base = (side.h - (frame.zHi - frame.zLo) * sideScale) / 2 + frame.zHi * sideScale;
    return {
      scale, sideScale, top, side, cx, cy, base,
      topPx: (x, y) => [cx + x * scale, cy - y * scale],
      sidePx: (x, z) => [side.w / 2 + x * sideScale, base - z * sideScale],
      topMm: (px, py) => ({ x: (px - cx) / scale, y: (cy - py) / scale }),
      sideMm: (px, py) => ({ x: (px - side.w / 2) / sideScale, z: (base - py) / sideScale }),
    };
  }

  const snap = (v) => Math.round(v / SNAP_MM) * SNAP_MM + 0;

  /**
   * 점을 끌어 (px,py)에 놓았을 때 상태를 고친다. kind: "mass"|"force"|"drive", view 이름: "top"(x,y)|"side"(x,z).
   * 구동은 y·z 만 있다 — 처음 끌면 다른 쪽에 엔진의 기본(가운데·레일 바닥) 0 을 적는다.
   */
  function dragTo(state, v, viewName, kind, index, px, py) {
    const box = viewName === "top" ? v.top : v.side;
    const cl = (a, max) => Math.min(Math.max(a, 4), max - 4);
    const mm = viewName === "top" ? v.topMm(cl(px, box.w), cl(py, box.h)) : v.sideMm(cl(px, box.w), cl(py, box.h));
    const second = viewName === "top" ? "y_mm" : "z_mm";
    const value = String(snap(viewName === "top" ? mm.y : mm.z));
    if (kind === "drive") {
      state.drive[second] = value;
      const other = second === "y_mm" ? "z_mm" : "y_mm";
      if (String(state.drive[other]).trim() === "") state.drive[other] = "0";
      return;
    }
    const item = (kind === "mass" ? state.masses : state.forces)[index];
    if (!item) return;
    item.x_mm = String(snap(mm.x));
    item[second] = value;
  }

  /** 자세의 중력 방향(단위 벡터). 방향 표시용 — scenario.gravity_vector_N 의 축과 같다. 자세(기울임이면 각도)를 모르면 null. */
  function gravityDir(kind, angleDeg) {
    if (String(kind).startsWith("slant") && typeof num(angleDeg) !== "number") return null;
    const th = (val(angleDeg) * Math.PI) / 180;
    if (kind === "horizontal") return [0, 0, -1];
    if (kind === "vertical") return [-1, 0, 0];
    if (kind === "wall") return [0, 1, 0];
    if (kind === "slant_lateral") return [0, Math.sin(th), -Math.cos(th)];
    if (kind === "slant_frontal") return [-Math.sin(th), 0, -Math.cos(th)];
    return null;
  }

  // ---- 요청 순서 ----
  /**
   * 한 번에 하나만 보낸다. 기다리는 동안 온 요청은 마지막 것 하나만 남긴다. 답이 왔을 때 더 새 요청이 있으면 버리되,
   * 끄는 중(preview)이면 화면이 멈춰 보이지 않게 그 답을 그린다(stale). `once` 는 목록 받기처럼 버리면 안 되는 한 번짜리.
   */
  function createRunner(send, apply, onBusy = () => {}) {
    let busy = false, pending = null, dead = false;
    const first = [];
    function pump() {
      if (busy || dead) return;
      const job = first.shift() || pending;
      if (!job) return onBusy(false);
      if (job === pending) pending = null;
      busy = true;
      onBusy(true);
      const done = (error, reply) => {
        busy = false;
        if (dead) return;
        if (job.once) job.once(error, reply);
        else if (!pending || pending.preview) apply({ error, reply, stale: !!pending });
        pump();
      };
      Promise.resolve().then(() => send(job.input)).then((r) => done(null, r), (e) => done(e ?? new Error("알 수 없는 오류"), null));
    }
    return {
      request(input, { preview = false } = {}) { pending = { input, preview }; pump(); },
      once(input, cb) { first.push({ input, once: cb }); pump(); },
      stop() { dead = true; pending = null; first.length = 0; },
      idle: () => !busy && !pending && !first.length,
    };
  }

  /**
   * 계산기의 되돌리기: 입력 상태(JSON)를 쌓는다. 같은 key 로 잇달아 바뀐 것은 한 단계(칸 하나에 치는 중 · 끌기 한 번).
   * record(state, key?) · end()(그 단계를 닫음) · step(state, back) → 되돌렸거나 다시 실행했으면 참(state 를 덮어쓴다).
   */
  function createHistory(state, limit = UNDO_STEPS) {
    const past = [], future = [];
    let last = JSON.stringify(state), open = null;
    return {
      record(next, key = null) {
        const now = JSON.stringify(next);
        if (now === last) return;
        if (!key || key !== open) {
          past.push(last);
          if (past.length > limit) past.shift();
          open = key;
        } else if (now === past.at(-1)) { // 치다가 제자리로 돌아오면 단계가 없다
          past.pop();
          open = null;
        }
        future.length = 0;
        last = now;
      },
      end() { open = null; },
      step(target, back) {
        const from = back ? past : future;
        if (!from.length) return false;
        (back ? future : past).push(last);
        last = from.pop();
        open = null;
        Object.assign(target, JSON.parse(last));
        return true;
      },
    };
  }

  const api = { isTool, createHistory, TOOL, LAYOUTS, POSTURES, CARRIED, FORCE_PHASES, SNAP_MM, newState, restore, newMass, newForce, num, toInput, toDraft, pick, needed, keepFrame, viewOf, dragTo, gravityDir, createRunner };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padLmLogic = api;
})(typeof window !== "undefined" ? window : globalThis);
