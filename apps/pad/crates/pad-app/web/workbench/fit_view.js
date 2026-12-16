// 부품 작업대의 '들어갈 자리' 도식(R0716 ③-7, 사용자 2026-12-02: "압축 스프링은 내가 내부 공간과 길이, 작동 길이를 그림을 움직이거나 지정해서 볼 수 있게").
// 단면 옆모습 SVG: 구멍 벽·로드·설치 길이 H1·작동 길이 H2(스트로크 = H1−H2). 손잡이를 끌거나(화살표 0.5 mm·Shift 5 mm) 옆 숫자 칸에 넣어 같은 입력 하나를 바꾼다.
// 끌기 중에는 미리 보기만, 놓을 때 commit 한 번(= set_selector 한 번 = 되돌리기 한 번). 후보 줄을 가리키거나 고르면 그 형번의 자유 길이 L 을 자리에 겹쳐 그린다.
// 화면은 계산하지 않는다 — 그리는 값은 입력 값과 엔진 응답(attrs·검토 판정)뿐이고, 끼임은 엔진 판정(fit·travel 칸 status)을 경고 색으로 보일 뿐이다.
// 형번을 겹칠 때 응답 attrs 의 바깥지름 OD·안지름 ID 로 스프링 단면 폭(바깥·안쪽 선)을, 밀착 길이 Hs 로 'Hs' 이름 붙은 점선을 그린다(R0716 ③-8, 사용자 2026-12-02).
// 응답에 없는 값은 그리지 않고 지어내지 않는다(없으면 지금처럼 자유 길이 L 선만). 색은 tokens 의 var(--…) 만 쓴다.
// 도구 id 를 박지 않고 입력 키(구멍 지름·로드 지름·설치 길이·작동 길이)가 다 있는 도구면 켠다. 고전 스크립트: window.padWbFit. 짝: parts_view.js·workbench.css.
(function (root) {
  const KEYS = { hole: "hole_dia_mm", rod: "rod_dia_mm", h1: "install_length_mm", h2: "work_length_mm" };
  const ROLES = Object.keys(KEYS);
  const LABEL = { hole: "구멍 지름", rod: "로드 지름", h1: "설치 길이 H1", h2: "작동 길이 H2" };
  const STEP = 0.5; // 끌기 눈금·화살표 한 번(mm)
  const BIG = 5; // Shift + 화살표
  const MAX = 9999;
  const W = 280;
  const H = 232;
  const PAD = { l: 48, r: 36, t: 18, b: 26 }; // 왼쪽 여백은 H1·H2 글, 오른쪽 여백은 L·Hs 글자리
  const HIT = 44; // 손잡이 잡을 자리 최소 지름(화면 px)

  const arr = (x) => (Array.isArray(x) ? x : []);
  const isObj = (x) => !!x && typeof x === "object" && !Array.isArray(x);
  const round = (v) => Math.round(v * 100) / 100;
  const snap = (v) => Math.min(MAX, Math.max(0, Math.round(v / STEP) * STEP));
  const mm = (v) => `${Number.isInteger(round(v)) ? round(v) : round(v)} mm`;

  /** 도구가 네 입력 키를 다 갖고 있으면 true(도구 id 를 보지 않는다). */
  const has = (tool) => ROLES.every((r) => arr(tool && tool.inputs).some((i) => i && i.key === KEYS[r]));

  /** 입력 글 → {kind: "num", v} 맨 숫자(단위 mm 만 허용) · {kind: "none"} 빈 글 · {kind: "expr"} 식·변수·다른 단위. */
  function parse(text) {
    const t = String(text ?? "").trim();
    if (!t) return { kind: "none" };
    const m = /^([+-]?(?:\d+\.?\d*|\.\d+))\s*(mm)?$/i.exec(t);
    return m ? { kind: "num", v: Number(m[1]) } : { kind: "expr" };
  }

  /** 네 값 {hole, rod, h1, h2} 각각 → {v, src: "pin"|"default"|"none"|"expr", text}. 0 = 입력 안 함(도구 규약). pins 는 {키: 글}, defaults 는 {키: 수}. */
  function values(pins, defaults) {
    const out = {};
    for (const r of ROLES) {
      const text = pins && pins[KEYS[r]] !== undefined ? String(pins[KEYS[r]]).trim() : "";
      const p = parse(text);
      const d = Number(defaults && defaults[KEYS[r]]);
      if (p.kind === "num") out[r] = p.v > 0 ? { v: p.v, src: "pin", text } : { v: 0, src: "none", text };
      else if (p.kind === "expr") out[r] = { v: 0, src: "expr", text };
      else out[r] = Number.isFinite(d) && d > 0 ? { v: d, src: "default", text: "" } : { v: 0, src: "none", text: "" };
    }
    return out;
  }

  /** 겹칠 줄 attrs 의 스프링 치수 → {od, id, hs, missing}. 유한한 양수만 값으로 본다(0·글·null 은 없음). missing = 응답에 없는 것의 이름. */
  function extent(row) {
    const a = row && isObj(row.attrs) ? row.attrs : {};
    const pos = (x) => (typeof x === "number" && Number.isFinite(x) && x > 0 ? x : 0);
    const od = pos(a.OD);
    const id = pos(a.ID);
    const hs = pos(a.Hs);
    const missing = [od ? "" : "바깥지름", id ? "" : "안지름", hs ? "" : "밀착 길이"].filter(Boolean);
    return { od, id, hs, missing };
  }

  /** 잡을 자리 반지름(도식 단위): 화면에서 지름이 HIT px 이상이 되게. scale = 도식 단위당 화면 px(모르면 1). */
  const hitRadius = (scale) => HIT / 2 / (Number.isFinite(scale) && scale > 0 ? Math.min(scale, 1.5) : 1);

  /** 잡을 자리가 겹칠 때(44px 잡을 자리는 가까운 손잡이끼리 겹친다) 눌린 자리에서 가장 가까운 손잡이. pos = {역할: {x, y}}, 식으로 넣은 값(끌 수 없음)은 뺀다. 없으면 null. */
  function nearestRole(p, pos, vals) {
    let best = null;
    let bd = Infinity;
    for (const r of ROLES) {
      const q = pos && pos[r];
      if (!q || (vals && vals[r] && vals[r].src === "expr")) continue;
      const d = Math.hypot(p.x - q.x, p.y - q.y);
      if (d < bd) { bd = d; best = r; }
    }
    return best;
  }

  /** 화면 배치: 한 눈금(mm → 화면 단위)과 기준 위치. 값이 없는 것은 쓰지 않고 쉼터(park)에 점선으로 둔다. */
  function layout(vals, row) {
    const L = row && isObj(row.attrs) && Number.isFinite(row.attrs.L) ? row.attrs.L : 0;
    // 안 정한 H1 은 정한 H2·L 보다 위(쉼터), 안 정한 H2 는 정한 H1 보다 아래에 둬 손잡이가 겹치지 않는다(쉼터 위치는 값이 아니다).
    const known = Math.max(vals.h1.v, vals.h2.v, L);
    const park = { h1: Math.max(known, 20) * 1.28, h2: vals.h1.v > 0 ? vals.h1.v * 0.55 : Math.max(known, 20) * 0.55 };
    const maxLen = Math.max(40, vals.h1.v, vals.h2.v, L, vals.h1.v ? 0 : park.h1) * 1.12;
    const ext = extent(row);
    const maxDia = Math.max(20, vals.hole.v, vals.rod.v, ext.od) * 1.18;
    const base = H - PAD.b;
    const top = PAD.t;
    const cx = PAD.l + (W - PAD.l - PAD.r) / 2;
    const s = Math.min((base - top) / maxLen, (W - PAD.l - PAD.r) / maxDia);
    return { s, base, top, cx, maxLen, maxDia, L, park, ext };
  }

  /** 포인터 위치(도식 좌표) → 그 손잡이가 말하는 값(mm, 눈금에 맞춤). 지름은 가운데 축에서의 거리의 두 배. */
  function valueAt(role, lay, x, y) {
    const raw = role === "hole" || role === "rod" ? (2 * Math.abs(x - lay.cx)) / lay.s : (lay.base - y) / lay.s;
    return snap(raw);
  }

  /** 키 하나가 값을 얼마나 바꾸나: 위·오른쪽 +, 아래·왼쪽 −, Shift 는 5 mm. 화살표가 아니면 null. */
  function stepOf(e) {
    const dir = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e && e.key];
    return dir ? dir * (e.shiftKey ? BIG : STEP) : null;
  }

  /** 겹쳐 그릴 줄의 엔진 판정 → {fit, travel}: "fail"|"pass"|null(안 봄·응답 없음). 끼임(fit)은 구멍·로드, travel 은 작동 길이 쪽 미달(변형·밀착). */
  function judge(row) {
    const st = (id) => {
      const c = row && isObj(row.checks) && isObj(row.checks[id]) ? row.checks[id].status : null;
      return c === "fail" ? "fail" : c === "pass" ? "pass" : null;
    };
    return { fit: st("fit"), travel: st("travel") };
  }

  /** 끌기·키 입력의 상태 기계(DOM 없음). 끌기 중 move 는 preview 만 부르고, end 에서 commit 을 한 번만 부른다. */
  function controller({ get, preview, commit }) {
    let drag = null;
    return {
      get active() { return drag; },
      begin(role, lay) { drag = { role, lay, value: get(role), moved: false }; },
      move(x, y) {
        if (!drag) return;
        const v = valueAt(drag.role, drag.lay, x, y);
        if (v === drag.value && drag.moved) return;
        drag.value = v;
        drag.moved = true;
        preview(drag.role, v);
      },
      end() {
        const d = drag;
        drag = null;
        if (d && d.moved) commit(d.role, d.value);
        return !!(d && d.moved);
      },
      cancel() { const d = drag; drag = null; if (d && d.moved) preview(d.role, null); },
      key(role, e) {
        const st = stepOf(e);
        if (st === null) return false;
        commit(role, snap(get(role) + st));
        return true;
      },
    };
  }

  const NS = "http://www.w3.org/2000/svg";
  /**
   * 도식 한 벌. opts: tool · F(fields.js) · pins() → {키: 글} · rowFor() → 겹칠 줄 | null · commit(키, 글) — 글 ""= 핀을 지움.
   * 돌려주는 것: el · paint() · 시험용 state.
   */
  function make(document, ctx, opts) {
    const tool = opts.tool;
    const defaults = Object.fromEntries(arr(tool.inputs).map((i) => [i.key, i.value]));
    const el = document.createElement("section");
    el.className = "wb-fit";
    el.setAttribute("aria-label", "들어갈 자리");
    const head = document.createElement("h3");
    head.className = "wb-sub";
    head.textContent = "들어갈 자리";
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
    svg.setAttribute("class", "wb-fit-svg");
    svg.setAttribute("role", "group");
    svg.setAttribute("aria-label", "구멍·로드·설치 길이·작동 길이 도식 — 손잡이를 끌거나 화살표로 움직입니다");
    const cap = document.createElement("p");
    cap.className = "wb-fit-cap";
    cap.setAttribute("role", "status");
    const grid = document.createElement("div");
    grid.className = "wb-fit-fields";
    el.append(head, svg, cap, grid);

    const state = { vals: null, lay: null, preview: null, row: null, judged: { fit: null, travel: null }, pos: {} };
    const pinsNow = () => opts.pins() || {};
    const read = () => values(pinsNow(), defaults);
    const valueOf = (role) => (state.preview && state.preview.role === role ? state.preview.value : state.vals ? state.vals[role].v : 0);
    const ctl = controller({
      get: (role) => valueOf(role),
      preview: (role, v) => { state.preview = v === null ? null : { role, value: v }; draw(); },
      commit: (role, v) => { state.preview = null; opts.commit(KEYS[role], v > 0 ? `${round(v)} mm` : ""); },
    });

    // 입력 칸 넷(같은 입력 하나 — 문서의 핀)
    const fields = {};
    for (const r of ROLES) {
      const input = arr(tool.inputs).find((i) => i.key === KEYS[r]);
      const f = opts.F.make(document, ctx, input, { onPin: (text) => opts.commit(KEYS[r], text) });
      f.el.dataset.fk = `fit:${KEYS[r]}`;
      f.el.setAttribute("aria-label", `${LABEL[r]} (mm) — 도식 칸`);
      fields[r] = f;
      grid.append(f.label);
    }

    const sv = (tag, attrs, text) => {
      const e = document.createElementNS(NS, tag);
      for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, String(v));
      if (text !== undefined) e.textContent = text;
      return e;
    };
    const toSvg = (ev) => { // 가로세로 비율이 달라 한쪽에 빈자리가 생겨도 맞게(화면 좌표 → 도식 좌표)
      const m = svg.getScreenCTM();
      if (!m) return { x: 0, y: 0 };
      const p = new root.DOMPoint(ev.clientX, ev.clientY).matrixTransform(m.inverse());
      return { x: p.x, y: p.y };
    };

    /** 손잡이 하나(슬라이더): 눈에 보이는 마디 + 넓은 눈에 안 띄는 잡을 자리. extra 는 같은 값을 끄는 장식(왼쪽 벽 등). */
    function handle(role, pos, shape, parked) {
      const v = valueOf(role);
      const px = svg.getBoundingClientRect ? svg.getBoundingClientRect().width / W : 1; // 도식 단위당 화면 px(그려지기 전·시험 환경은 0 → 1)
      const g = sv("g", { class: `wb-fit-h ${role}${parked ? " parked" : ""}`, "data-role": role, tabindex: 0, role: "slider", "aria-label": LABEL[role], "aria-orientation": role === "h1" || role === "h2" ? "vertical" : "horizontal", "aria-valuemin": 0, "aria-valuemax": MAX, "aria-valuenow": round(v), "aria-valuetext": parked ? `${LABEL[role]} 정하지 않음` : `${LABEL[role]} ${mm(v)}` });
      if (state.vals[role].src === "expr") { // 식·변수로 넣은 값은 끌거나 키로 숫자로 덮지 않는다 — 칸에서만 고친다(잡을 자리도 없어 곁의 손잡이를 가리지 않는다)
        g.append(shape);
        g.setAttribute("aria-disabled", "true");
        g.setAttribute("aria-valuetext", `${LABEL[role]} 식으로 넣음`);
        return g;
      }
      g.append(shape, sv("circle", { class: "wb-fit-hit", cx: pos.x, cy: pos.y, r: round(hitRadius(px)) }));
      g.addEventListener("keydown", (e) => { if (!root.isImeKeyEvent?.(e) && ctl.key(role, e)) { e.preventDefault(); e.stopPropagation(); } });
      // 잡을 자리끼리 겹쳐도 눌린 자리에서 가장 가까운 손잡이를 잡는다(맨 위에 그려진 것이 아니라)
      g.addEventListener("pointerdown", (e) => grab(nearestRole(toSvg(e), state.pos, state.vals) || role, e));
      return g;
    }
    // 끌기: 그림이 미리 보기마다 다시 그려져 손잡이 요소가 바뀌므로, 잡기·움직임·놓기는 바뀌지 않는 svg 가 받는다.
    function grab(role, e) {
      if (e.button !== undefined && e.button !== 0) return;
      e.preventDefault();
      svg.querySelector(`.wb-fit-h.${role}`)?.focus?.({ preventScroll: true });
      svg.setPointerCapture?.(e.pointerId);
      ctl.begin(role, state.lay);
      const move = (ev) => { const p = toSvg(ev); ctl.move(p.x, p.y); };
      const off = () => { svg.removeEventListener("pointermove", move); svg.removeEventListener("pointerup", done); svg.removeEventListener("pointercancel", cancel); };
      const done = (ev) => { off(); svg.releasePointerCapture?.(ev.pointerId); ctl.end(); };
      const cancel = () => { off(); ctl.cancel(); };
      svg.addEventListener("pointermove", move);
      svg.addEventListener("pointerup", done);
      svg.addEventListener("pointercancel", cancel);
    }

    function draw() {
      const vals = state.vals;
      const row = state.row;
      const lay = ctl.active ? ctl.active.lay : layout(vals, row);
      state.lay = lay;
      Object.assign(svg.dataset, { scale: lay.s, base: lay.base, cx: lay.cx, vw: W, vh: H }); // 시험·캡처가 눈금을 읽는다
      const v = (role) => valueOf(role);
      const { s, base, top, cx } = lay;
      const parked = (role) => vals[role].v === 0 && !(state.preview && state.preview.role === role);
      const holeHalf = parked("hole") ? (lay.maxDia / 2) * s : (v("hole") * s) / 2;
      const rodHalf = parked("rod") ? 0 : (v("rod") * s) / 2;
      const yOf = (len) => base - len * s;
      const y1 = parked("h1") ? yOf(lay.park.h1) : yOf(v("h1"));
      const y2 = parked("h2") ? yOf(lay.park.h2) : yOf(v("h2"));
      const nodes = [];
      const j = state.judged;
      const fitCls = j.fit === "fail" ? " warn" : "";
      const travelCls = j.travel === "fail" ? " warn" : "";
      nodes.push(sv("line", { class: "wb-fit-base", x1: 6, x2: W - 6, y1: base, y2: base }));
      nodes.push(sv("text", { class: "wb-fit-t", x: W - 6, y: base + 14, "text-anchor": "end" }, "바닥"));
      // 로드(가운데): 안 정했으면 그리지 않고 점선 쉼터
      if (!parked("rod")) nodes.push(sv("rect", { class: `wb-fit-rod${fitCls}`, x: cx - rodHalf, y: top, width: rodHalf * 2, height: base - top }));
      // 구멍 벽
      const wallCls = `wb-fit-wall${parked("hole") ? " parked" : ""}${fitCls}`;
      nodes.push(sv("line", { class: wallCls, x1: cx - holeHalf, x2: cx - holeHalf, y1: top, y2: base }));
      nodes.push(sv("line", { class: wallCls, x1: cx + holeHalf, x2: cx + holeHalf, y1: top, y2: base }));
      // 후보 형번: 자유 길이 L 까지의 스프링. 바깥·안지름이 있으면 단면 폭(바깥·안쪽 선, 왼쪽·오른쪽 감김 띠)으로, 없으면 구멍 벽과 로드 사이 왼쪽 틈에 굵은 선.
      if (lay.L > 0) {
        const { od, id, hs } = lay.ext;
        const yL = yOf(lay.L);
        if (od > 0 && id > 0 && id < od) {
          const xo = (od * s) / 2;
          const xi = (id * s) / 2;
          for (const sign of [-1, 1]) {
            const x0 = sign < 0 ? cx - xo : cx + xi;
            nodes.push(sv("rect", { class: "wb-fit-coil", x: x0, y: yL, width: xo - xi, height: base - yL }));
          }
          nodes.push(sv("line", { class: "wb-fit-spring", x1: cx - xo, x2: cx + xo, y1: yL, y2: yL }));
        } else {
          const xs = (cx - holeHalf + (cx - rodHalf)) / 2;
          nodes.push(sv("line", { class: "wb-fit-spring", x1: xs, x2: xs, y1: base, y2: yL }));
          nodes.push(sv("line", { class: "wb-fit-spring", x1: xs - 5, x2: xs + 5, y1: yL, y2: yL }));
        }
        const tx = cx + holeHalf + 8;
        const yLt = Math.max(top + 34, yL + 3);
        nodes.push(sv("text", { class: "wb-fit-t", x: tx, y: yLt }, `L ${round(lay.L)}`));
        // 밀착 길이 Hs: 이 선까지 눌리면 감김이 닿는다 — H2 가 이 선에 가까운지 보이게 이름을 붙인 점선(색은 판정과 무관)
        if (hs > 0) {
          const yH = yOf(hs);
          const half = od > 0 ? (od * s) / 2 : holeHalf;
          nodes.push(sv("line", { class: "wb-fit-solid", x1: cx - half - 4, x2: cx + half + 4, y1: yH, y2: yH }));
          const yHt = Math.abs(yH + 3 - yLt) < 11 ? yLt + 11 : yH + 3;
          nodes.push(sv("text", { class: "wb-fit-t wb-fit-solid-t", x: tx, y: yHt }, `Hs ${round(hs)}`));
        }
      }
      // H1·H2 막대
      const bar = (y, role, cls) => sv("line", { class: `wb-fit-bar ${role}${cls}${parked(role) ? " parked" : ""}`, x1: cx - holeHalf, x2: cx + holeHalf, y1: y, y2: y });
      nodes.push(bar(y1, "h1", ""), bar(y2, "h2", travelCls));
      const lab = (y, text) => sv("text", { class: "wb-fit-t", x: cx - holeHalf - 6, y: y + 3, "text-anchor": "end" }, text);
      nodes.push(lab(y1, parked("h1") ? "H1 —" : `H1 ${round(v("h1"))}`), lab(y2, parked("h2") ? "H2 —" : `H2 ${round(v("h2"))}`));
      // 손잡이(구멍은 오른쪽 벽 위쪽, 로드는 오른쪽 가장자리, H1·H2 는 막대 오른쪽 끝)
      const knob = (x, y, cls) => sv("rect", { class: `wb-fit-knob ${cls}`, x: x - 6, y: y - 6, width: 12, height: 12, rx: 3 });
      const hx = cx + holeHalf - 12;
      const hP = { x: cx + holeHalf, y: top + 12 };
      const rP = { x: cx + rodHalf, y: top + 12 + Math.ceil(2 * hitRadius(svg.getBoundingClientRect ? svg.getBoundingClientRect().width / W : 1)) }; // 구멍 손잡이와 잡을 자리가 겹치지 않게
      state.pos = { hole: hP, rod: rP, h1: { x: hx, y: y1 }, h2: { x: hx, y: y2 } };
      const kids = [
        handle("hole", hP, knob(hP.x, hP.y, `hole${fitCls}`), parked("hole")),
        handle("rod", rP, knob(rP.x, rP.y, `rod${fitCls}`), parked("rod")),
        handle("h1", { x: hx, y: y1 }, knob(hx, y1, "h1"), parked("h1")),
        handle("h2", { x: hx, y: y2 }, knob(hx, y2, `h2${travelCls}`), parked("h2")),
      ];
      // 왼쪽 벽도 같은 구멍 지름을 끈다(장식 — 키보드·읽기 도구는 오른쪽 손잡이 하나만)
      const left = sv("line", { class: "wb-fit-wallhit", x1: cx - holeHalf, x2: cx - holeHalf, y1: top, y2: base, "aria-hidden": "true" });
      left.addEventListener("pointerdown", (e) => grab("hole", e));
      const had = svg.contains(document.activeElement) && document.activeElement.dataset ? document.activeElement.dataset.role : null; // 다시 그려도 키보드 초점을 지킨다
      svg.replaceChildren(...nodes, left, ...kids);
      if (had) kids.find((k) => k.dataset.role === had)?.focus?.({ preventScroll: true });
      // 글(도식 아래 한 줄)
      const parts = [];
      if (v("h1") > 0 && v("h2") > 0) parts.push(`스트로크 H1−H2 ${round(v("h1") - v("h2"))} mm`);
      if (row && row.model) {
        const e = lay.ext;
        const dims = [e.od ? `바깥지름 ${round(e.od)}` : "", e.id ? `안지름 ${round(e.id)}` : "", e.hs ? `밀착 길이 Hs ${round(e.hs)}` : ""].filter(Boolean).join(" · ");
        parts.push(`${row.model}${isObj(row.attrs) && Number.isFinite(row.attrs.d) ? ` · 선경 d ${round(row.attrs.d)}` : ""}${lay.L > 0 ? ` · 자유 길이 L ${round(lay.L)} mm` : ""}${dims ? ` · ${dims} mm` : ""}${e.missing.length ? ` — 응답에 없어 그리지 않음: ${e.missing.join("·")}` : ""}`);
      }
      if (j.fit === "fail") parts.push("끼임: 구멍·로드가 맞지 않습니다(엔진 판정 미달)");
      if (j.travel === "fail") parts.push("작동 길이가 맞지 않습니다(변형·밀착 판정 미달)");
      cap.textContent = parts.join(" · ");
      cap.classList.toggle("warn", j.fit === "fail" || j.travel === "fail");
    }

    /** 화면 값(입력 핀·겹칠 줄·판정)을 다시 읽어 그린다. 끄는 중에는 끄는 손잡이의 미리 보기를 지키고 다른 것만 맞춘다. */
    function paint() {
      state.vals = read();
      state.row = opts.rowFor();
      state.judged = judge(state.row);
      if (!ctl.active) state.preview = null;
      draw();
      for (const r of ROLES) {
        const pin = pinsNow()[KEYS[r]];
        fields[r].sync(pin === undefined ? "" : String(pin));
        const x = state.vals[r];
        fields[r].el.placeholder = x.src === "default" ? `기본 ${x.v}` : x.src === "expr" ? "식으로 넣음" : "0 = 입력 안 함";
      }
    }
    return { el, paint, state, svg, controller: ctl };
  }

  const api = { KEYS, ROLES, LABEL, STEP, BIG, HIT, has, parse, values, extent, hitRadius, nearestRole, layout, valueAt, stepOf, judge, controller, snap, make };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbFit = api;
})(typeof window !== "undefined" ? window : globalThis);
