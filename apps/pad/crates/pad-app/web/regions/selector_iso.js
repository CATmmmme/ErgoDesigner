// 셀렉터 3D 도식의 등각 SVG 그리기(R-sel3d): 장면 자료(mdscene/1)를 메커니즘북 도식과 같은 모양 — 면 채운 부품·네 단계 음영·그리는 순서·제목/힌트/실시간 값 카드 — 으로 그린다.
// 그리는 부품(extrude·solid·cylA 등)은 mechanism_figure.js 의 kit 을 그대로 쓴다(anatomy 스킬 MIT 에서 옮긴 것, 고지는 docs/licenses.md). 장면 규칙(점 풀기·숫자 서식)은 scene/core.js(core 로 받는다).
// 계산은 하지 않는다 — 장면 키 값으로 점 위치를 풀어 그리기만 한다. 장면 자료·셀렉터 저장소는 고치지 않으므로, 부품은 도형 id·모양(고리 쌍·같은 중심 원 셋·긴 원통)에서 알아본다. 못 알아보면 음영 있는 상자·원통·선.
// 좌표: 장면은 오른손계(z 위), kit 은 y 가 거울이라 y 를 뒤집어 넣는다(그림이 좌우 뒤집히지 않게).
(function (root) {
  "use strict";
  const K = () => (root.padMechFigure || (typeof require === "function" ? require("./mechanism_figure.js") : null)).kit;
  const NS = "http://www.w3.org/2000/svg";
  const RAD = Math.PI / 180;
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
  const mul = (a, k) => [a[0] * k, a[1] * k, a[2] * k];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const len = (a) => Math.hypot(a[0], a[1], a[2]);
  const unit = (a) => { const l = len(a) || 1; return mul(a, 1 / l); };
  const mid = (a, b) => mul(add(a, b), 0.5);
  const flip = (p) => [p[0], -p[1], p[2]];
  const UV = [[1, 2], [0, 2], [0, 1]]; // 축 x·y·z 에 수직인 면의 (u,v) 좌표 번호
  const axisOf = (d) => { const l = len(d); if (l < 1e-9) return -1; for (let i = 0; i < 3; i++) if (Math.abs(d[i]) / l > 0.9995) return i; return -1; };
  const finite = (n) => typeof n === "number" && Number.isFinite(n);
  // 장면 자료는 팩이 주는 값이라 무엇이 와도 멈추거나 마크업을 깨면 안 된다 — 횟수·색·각도는 이 도우미로만 정한다.
  const MAX_STEPS = 400;
  /** from 에서 to 앞까지 pitch 간격의 값들. 유한·양수가 아니면 빈 배열, 최대 MAX_STEPS 개. */
  const steps = (from, to, pitch) => {
    const n = Math.ceil((to - from) / pitch);
    return finite(from) && finite(to) && finite(pitch) && pitch > 0 && finite(n) && n > 0 ? Array.from({ length: Math.min(n, MAX_STEPS) }, (_, i) => from + i * pitch) : [];
  };
  const COLOR_RE = /^(?:[a-z][a-z0-9-]{0,23}|#[0-9a-f]{3}|#[0-9a-f]{6})$/i; // tokens.json 이름표 꼴 또는 #rgb/#rrggbb
  const colorOf = (c, fallback) => (typeof c === "string" && COLOR_RE.test(c) ? c : fallback);
  const classColor = (c) => { const v = colorOf(c, "text"); return v[0] === "#" ? "text" : v; }; // 클래스 이름에는 이름표만
  const fold = (d) => ((d % 360) + 540) % 360 - 180; // 각 차이를 ±180° 로
  const COIL_HALVES = 400; // 코일 한 번 그릴 때 반 바퀴 선 수 상한(선 하나가 노드 3개) — 넘으면 권수를 줄여 그린다
  const COIL_PTS = 12; // 반 바퀴 선 하나의 점 수(고정)
  const FLAT_TOL = 1e-4; // 평면 판정: 전 도형이 한 축에서 최대 범위의 이 비율 안(부동소수 잡음 수준)
  const PRINT_W = 640; // 인쇄 그림 폭(고정) — 넓은 배치라 라벨 글이 그림 위에 들어간다

  // ---- 1. 장면 → 부품 목록(월드 좌표, kit 좌표계)
  function ringStats(pts) { // 고리 점들의 중심·법선(Newell)·평면도·원 반지름
    const n = pts.length, c = mul(pts.reduce(add, [0, 0, 0]), 1 / n);
    let nn = [0, 0, 0];
    for (let i = 0; i < n; i++) nn = add(nn, cross(sub(pts[i], c), sub(pts[(i + 1) % n], c)));
    const nl = len(nn), normal = nl > 1e-9 ? mul(nn, 1 / nl) : [0, 0, 1];
    const size = Math.max(...pts.map((p) => len(sub(p, c)))) || 1;
    const flat = Math.max(...pts.map((p) => Math.abs(dot(sub(p, c), normal)))) < 0.02 * size;
    const rs = pts.map((p) => len(sub(p, c))), r = rs.reduce((a, b) => a + b, 0) / n;
    return { c, normal, flat, r, circle: flat && n >= 8 && Math.max(...rs.map((x) => Math.abs(x - r))) < 0.03 * r };
  }

  /** 장면 + 키 값 → 부품 목록. core 는 scene/core.js(resolvePoints·boxOf·radiusOf·labelText…). */
  function build(core, scene, values) {
    const raw = core.resolvePoints(scene, values);
    const pts = new Map([...raw].map(([k, p]) => [k, flip(p)]));
    const ref = (r) => (typeof r === "string" ? pts.get(r) : Array.isArray(r) ? flip(r) : undefined);
    const items = [], lines = [];
    for (const sh of scene.shapes || []) {
      try {
        const color = colorOf(sh.color, "text-muted"), soft = sh.tone === "soft";
        if (sh.kind === "cylinder") { const c0 = ref(sh.p0), c1 = ref(sh.p1); if (c0 && c1) items.push({ type: "cyl", id: sh.id, c0, c1, r: core.radiusOf(sh, values), color, soft }); }
        else if (sh.kind === "box") {
          const b = sh.lo === undefined ? { c: ref(sh.center), size: sh.size } : (() => { const a = ref(sh.lo), z = ref(sh.hi); return { c: mid(a, z), size: [0, 1, 2].map((i) => Math.max(Math.abs(z[i] - a[i]), 1e-6)) }; })();
          if (b.c) items.push({ type: "box", id: sh.id, c: b.c, size: b.size, color, soft });
        } else if (sh.kind === "arrow") { const a = ref(sh.from), b = ref(sh.to); if (a && b) items.push({ type: "arrow", id: sh.id, a, b, rs: sh.shaft_radius || 1, hl: sh.head_length || 6, hr: sh.head_radius || 3, color }); }
        else if (sh.kind === "line") { const a = ref(sh.p0), b = ref(sh.p1); if (a && b) lines.push({ id: sh.id, ka: typeof sh.p0 === "string" ? sh.p0 : JSON.stringify(sh.p0), kb: typeof sh.p1 === "string" ? sh.p1 : JSON.stringify(sh.p1), a, b, color, dashed: sh.style && sh.style !== "solid" });
        }
      } catch (e) { /* 이 도형만 건너뛴다 */ }
    }
    groupLines(lines, items);
    classify(items, scene);
    const flat = recognize(items, lines);
    return { items, pts, ref, flat };
  }

  // 선 → 닫힌 고리(원·다각형)를 찾고, 마주 보는 고리 쌍은 기둥(prism), 같은 중심 원 여럿은 공(sphere), 나머지는 선 묶음으로.
  function groupLines(lines, items) {
    const stemOf = (l) => l.id.replace(/(_?\d+)+$/, "").replace(/_edge$/, "");
    const byStem = new Map(), loops = [], inLoop = new Set();
    lines.forEach((l, i) => (byStem.get(stemOf(l)) || byStem.set(stemOf(l), []).get(stemOf(l))).push(i));
    for (const idxs of byStem.values()) {
    const at = new Map(), seen = new Set();
    idxs.forEach((i) => { for (const k of [lines[i].ka, lines[i].kb]) (at.get(k) || at.set(k, []).get(k)).push(i); });
    for (const [start] of at) {
      if (seen.has(start)) continue;
      const comp = [], stack = [start];
      seen.add(start);
      while (stack.length) { const k = stack.pop(); comp.push(k); for (const li of at.get(k)) for (const o of [lines[li].ka, lines[li].kb]) if (!seen.has(o)) (seen.add(o), stack.push(o)); }
      if (comp.length < 3 || !comp.every((k) => at.get(k).length === 2)) continue;
      const order = [comp[0]], used = new Set();
      for (let guard = 0; guard < comp.length; guard++) {
        const cur = order[order.length - 1], li = at.get(cur).find((x) => !used.has(x));
        if (li === undefined) break;
        used.add(li);
        const nx = lines[li].ka === cur ? lines[li].kb : lines[li].ka;
        if (nx === order[0]) break;
        order.push(nx);
      }
      if (order.length !== comp.length) continue;
      const point = (k) => { const l = lines[at.get(k)[0]]; return l.ka === k ? l.a : l.b; };
      const lp = order.map(point), st = ringStats(lp);
      const ids = new Set(order.flatMap((k) => at.get(k)));
      ids.forEach((i) => inLoop.add(i));
      loops.push({ keys: order, pts: lp, ...st, color: lines[[...ids][0]].color, id: lines[[...ids][0]].id, ids });
    }
    }
    // 마주 보는 고리 쌍: 한쪽 고리 점과 다른 고리 점을 잇는 선이 있고, 법선이 같고, 축(x·y·z)을 따라 떨어진 것.
    const loopOf = new Map();
    loops.forEach((lp, i) => lp.keys.forEach((k) => loopOf.set(k, i)));
    const link = new Map(), linkLines = new Map();
    lines.forEach((l, i) => {
      if (inLoop.has(i)) return;
      const a = loopOf.get(l.ka), b = loopOf.get(l.kb);
      if (a === undefined || b === undefined || a === b) return;
      const key = a < b ? `${a}|${b}` : `${b}|${a}`;
      link.set(key, (link.get(key) || 0) + 1);
      (linkLines.get(key) || linkLines.set(key, []).get(key)).push(i);
    });
    const taken = new Set(), eaten = new Set();
    const cand = [...link].map(([key, n]) => { const [a, b] = key.split("|").map(Number); return { a, b, n, d: len(sub(loops[a].c, loops[b].c)) }; }).sort((x, y) => y.n - x.n || x.d - y.d);
    for (const { a, b } of cand) {
      const A = loops[a], B = loops[b];
      if (taken.has(a) || taken.has(b) || !A.flat || !B.flat || A.pts.length !== B.pts.length) continue;
      const ax = axisOf(A.normal);
      const off = sub(B.c, A.c);
      if (ax < 0 || Math.abs(dot(A.normal, B.normal)) < 0.999 || axisOf(off) !== ax) continue;
      taken.add(a); taken.add(b);
      linkLines.get(a < b ? `${a}|${b}` : `${b}|${a}`).forEach((i) => eaten.add(i));
      A.ids.forEach((i) => eaten.add(i)); B.ids.forEach((i) => eaten.add(i));
      const [u, v] = UV[ax];
      const lo = Math.min(A.c[ax], B.c[ax]);
      const circle = A.circle && B.circle && Math.abs(A.r - B.r) < 0.03 * A.r;
      const ring = circle ? null : A.pts.map((p) => [p[u], p[v]]);
      items.push({ type: "prism", id: A.id, ax, u, v, circle, c: [A.c[u], A.c[v]], r: A.r, ring, a: lo, h: Math.abs(B.c[ax] - A.c[ax]), color: A.color });
    }
    // 같은 중심·같은 반지름의 원이 둘 이상(법선이 다름) → 공
    const free = loops.map((lp, i) => i).filter((i) => !taken.has(i) && loops[i].circle);
    const balls = new Map();
    for (const i of free) { const lp = loops[i], key = [...lp.c.map((x) => Math.round(x * 10)), Math.round(lp.r * 10)].join(","); (balls.get(key) || balls.set(key, []).get(key)).push(i); }
    for (const grp of balls.values()) {
      if (grp.length < 2 || !grp.some((i) => Math.abs(dot(loops[i].normal, loops[grp[0]].normal)) < 0.9)) continue;
      const L = loops[grp[0]];
      items.push({ type: "ball", id: L.id, c: L.c, r: L.r, color: L.color });
      grp.forEach((i) => (taken.add(i), loops[i].ids.forEach((x) => eaten.add(x))));
    }
    // 남은 고리: 평평한 고리는 얇은 원판(판 모양)으로, 선 묶음은 stem 별 한 줄 그림
    for (const lp of loops) if (!taken.has(loops.indexOf(lp)) && lp.flat && lp.pts.length >= 3) { lp.ids.forEach((x) => eaten.add(x)); items.push({ type: "disc", id: lp.id, pts: lp.pts, color: lp.color, c: lp.c }); }
    const stems = new Map();
    lines.forEach((l, i) => {
      if (eaten.has(i)) return;
      const stem = l.id.replace(/(_?\d+)+$/, "").replace(/_edge$/, "") + "|" + l.color + (l.dashed ? "d" : "");
      (stems.get(stem) || stems.set(stem, []).get(stem)).push(l);
    });
    for (const [stem, ls] of stems) items.push({ type: "wire", id: stem.split("|")[0], color: ls[0].color, dashed: ls[0].dashed, segs: ls.map((l) => [l.a, l.b]) });
  }

  const bbox = (it) => { // 부품 하나의 월드 경계(축 정렬 상자)
    const ext = extOf(it);
    return ext.length ? [0, 1, 2].map((i) => [Math.min(...ext.map((p) => p[i])), Math.max(...ext.map((p) => p[i]))]) : null;
  };
  function extOf(it) {
    if (it.type === "box") return [-1, 1].flatMap((sx) => [-1, 1].flatMap((sy) => [-1, 1].map((sz) => [it.c[0] + sx * it.size[0] / 2, it.c[1] + sy * it.size[1] / 2, it.c[2] + sz * it.size[2] / 2])));
    if (it.type === "cyl") { const r = it.r; return [it.c0, it.c1].flatMap((p) => [[r, r, r], [-r, -r, -r], [r, -r, r], [-r, r, -r]].map((o) => add(p, o))); }
    if (it.type === "arrow") return [it.a, it.b].flatMap((p) => [add(p, [it.hr, it.hr, it.hr]), sub(p, [it.hr, it.hr, it.hr])]);
    if (it.type === "ball") return [add(it.c, [it.r, it.r, it.r]), sub(it.c, [it.r, it.r, it.r])];
    if (it.type === "prism") { const w = [[it.c[0] - it.r, it.c[1] - it.r], [it.c[0] + it.r, it.c[1] + it.r]]; const rr = it.ring ? [[Math.min(...it.ring.map((p) => p[0])), Math.min(...it.ring.map((p) => p[1]))], [Math.max(...it.ring.map((p) => p[0])), Math.max(...it.ring.map((p) => p[1]))]] : w; return [it.a, it.a + it.h].flatMap((a) => rr.map(([x, y]) => { const p = [0, 0, 0]; p[it.ax] = a; p[it.u] = x; p[it.v] = y; return p; })); }
    if (it.type === "disc") return it.pts;
    if (it.type === "wire" || it.type === "mesh") return it.segs.flat();
    if (it.type === "flat" || it.type === "coil") return it.pts;
    if (it.type === "loft") return it.ext;
    if (it.type === "rail") return [it.a, it.b].flatMap((p) => [[0, it.w / 2, it.top - it.z], [0, -it.w / 2, 0]].map((o) => add(p, [o[0], o[1], o[2]])));
    return it.ext || [];
  }

  // 알아보기: 도형 id·모양에서 부품 이름표(it.role)를 붙이고, 레일·가림·유령(겹치는 옅은 부품)을 정한다.
  function classify(items, scene) {
    const solids = items.filter((it) => it.type === "box" || it.type === "cyl" || it.type === "prism");
    const rails = items.filter((it) => it.type === "wire" && /rail/i.test(it.id) && it.segs.length === 1);
    const blocks = items.filter((it) => it.type === "box" && /block/i.test(it.id));
    for (const w of rails) {
      const [a, b] = w.segs[0], ax = axisOf(sub(b, a));
      if (ax < 0 || !blocks.length) continue;
      const bl = blocks[0], perp = [0, 1, 2].filter((i) => i !== ax && i !== 2);
      const wdt = 0.55 * Math.min(...perp.map((i) => bl.size[i])), top = bl.c[2] - bl.size[2] * 0.5 + bl.size[2] * 0.6;
      w.type = "rail"; w.ax = ax; w.a = a; w.b = b; w.w = wdt; w.top = top; w.z = a[2];
      blocks.forEach((x) => (x.role = "lmblock", x.rail = w));
    }
    for (const it of items) {
      if (it.type === "cyl") { if (/shaft|screw|spindle|rod/i.test(it.id)) it.role = "threaded"; else if (/nut/i.test(it.id)) it.role = "nut"; }
    }
    // 나사축을 같은 축으로 감싸는 더 굵은 옅은 원통(스트로크 범위)은 축을 덮지 않게 유령 띠로
    const threaded = items.filter((it) => it.type === "cyl" && it.role === "threaded");
    for (const it of items) {
      if (it.type !== "cyl" || !it.soft || it.role) continue;
      const ax = axisOf(sub(it.c1, it.c0)), [u, v] = ax < 0 ? [0, 0] : UV[ax];
      if (ax >= 0 && threaded.some((t) => axisOf(sub(t.c1, t.c0)) === ax && t.r < it.r && Math.abs(t.c0[u] - it.c0[u]) < 1e-6 + 0.2 * it.r && Math.abs(t.c0[v] - it.c0[v]) < 1e-6 + 0.2 * it.r)) it.ghost = it.band = true;
    }
    // 가로 원통(너트·플랜지) 위에 놓인 상자(테이블·질량)는 원통에 박히지 않게 윗면 위로 올린다. 같은 높이에 걸친 화살표도 같이.
    const holders = items.filter((it) => it.type === "cyl" && it.role === "nut" && axisOf(sub(it.c1, it.c0)) >= 0 && axisOf(sub(it.c1, it.c0)) !== 2);
    for (const bx of items) {
      if (bx.type !== "box" || bx.role || !holders.length) continue;
      const bottom = bx.c[2] - bx.size[2] / 2;
      let top = -Infinity;
      for (const h of holders) {
        const ax = axisOf(sub(h.c1, h.c0)), o = 1 - ax, a0 = Math.min(h.c0[ax], h.c1[ax]), a1 = Math.max(h.c0[ax], h.c1[ax]);
        if (bx.c[ax] + bx.size[ax] / 2 > a0 && bx.c[ax] - bx.size[ax] / 2 < a1 && Math.abs(bx.c[o] - h.c0[o]) < bx.size[o] / 2 + h.r && bx.c[2] > h.c0[2] && bottom < h.c0[2] + h.r) top = Math.max(top, h.c0[2] + h.r);
      }
      if (top === -Infinity) continue;
      const dz = top - bottom;
      for (const ar of items) if (ar.type === "arrow" && ar.a[2] >= bottom - 1e-6 && ar.a[2] <= bottom + bx.size[2] + 1e-6) { ar.a = add(ar.a, [0, 0, dz]); ar.b = add(ar.b, [0, 0, dz]); }
      bx.c = add(bx.c, [0, 0, dz]);
    }
    // 겹치는 옅은 부품은 비치는 유령(범위 표시)으로
    for (const it of items) {
      if (!it.soft) continue;
      const bb = bbox(it);
      if (!bb) continue;
      const vol = (b) => b.reduce((p, [lo, hi]) => p * Math.max(hi - lo, 1e-6), 1);
      for (const o of solids) {
        if (o === it || o.soft) continue;
        const ob = bbox(o);
        if (!ob) continue;
        const inter = bb.map(([lo, hi], i) => [Math.max(lo, ob[i][0]), Math.min(hi, ob[i][1])]);
        if (inter.every(([lo, hi]) => hi > lo) && vol(inter) >= 0.25 * vol(bb)) { it.ghost = true; break; }
      }
    }
    // 축 방향 원통이 단단한 상자(받침·하우징)를 뚫고 지나면 상자 안쪽은 그리지 않고 둘로 쪼갠다(가림 순서가 뒤집히지 않게).
    const out = [];
    for (const it of items) {
      if (it.type !== "cyl" || it.ghost || axisOf(sub(it.c1, it.c0)) < 0) { out.push(it); continue; }
      const ax = axisOf(sub(it.c1, it.c0)), [u, v] = UV[ax];
      let cuts = [];
      for (const bx of items) {
        if (bx.type !== "box" || bx.ghost || bx.soft && false) continue;
        if (Math.abs(it.c0[u] - bx.c[u]) > bx.size[u] / 2 || Math.abs(it.c0[v] - bx.c[v]) > bx.size[v] / 2) continue;
        const lo = bx.c[ax] - bx.size[ax] / 2, hi = bx.c[ax] + bx.size[ax] / 2, a0 = Math.min(it.c0[ax], it.c1[ax]), a1 = Math.max(it.c0[ax], it.c1[ax]);
        if (lo > a0 && hi < a1) { cuts.push([lo, hi]); bx.bore = (bx.bore || []).concat([{ ax, c: [it.c0[u], it.c0[v]], r: it.r * 1.25 }]); }
      }
      if (!cuts.length) { out.push(it); continue; }
      cuts.sort((p, q) => p[0] - q[0]);
      let from = Math.min(it.c0[ax], it.c1[ax]);
      const end = Math.max(it.c0[ax], it.c1[ax]);
      const piece = (s, e) => { const c0 = it.c0.slice(), c1 = it.c1.slice(); c0[ax] = s; c1[ax] = e; return { ...it, c0, c1, split: true }; };
      for (const [lo, hi] of cuts) { if (lo > from) out.push(piece(from, lo)); from = Math.max(from, hi); }
      if (end > from) out.push(piece(from, end));
    }
    items.length = 0;
    items.push(...out);
  }

  // ---- 1b. 선만 있는 장면 알아보기: 선 묶음(wire)만 남은 장면은 모양에서 입체(상자·코일·고리 겹침 입체)나 평면 도식으로 바꾼다.
  // 장면 파일 이름에는 기대지 않는다 — 선의 이어짐·점 위치·평면성으로만 정한다. 알아보지 못한 선은 그대로 선 묶음.
  const AUX_RE = /(?:^|_)(?:edit\d*|force_handle|handle)_line$/; // 치수 손잡이 안내선
  const stemOf = (l) => l.id.replace(/(_?\d+)+$/, "").replace(/_edge$/, "");
  const lohi = (pts) => [0, 1, 2].map((i) => [Math.min(...pts.map((p) => p[i])), Math.max(...pts.map((p) => p[i]))]);

  function seqChains(lines) { // 파일 차례대로 끝점이 맞닿는 선들 = 사슬(처음 점으로 돌아오면 고리)
    const out = []; let cur = null;
    for (const l of lines) {
      if (cur && cur.keys[cur.keys.length - 1] === l.ka) { cur.keys.push(l.kb); cur.pts.push(l.b); cur.ls.push(l); }
      else { cur = { keys: [l.ka, l.kb], pts: [l.a, l.b], ls: [l] }; out.push(cur); }
    }
    for (const c of out) { c.closed = c.ls.length >= 3 && c.keys[0] === c.keys[c.keys.length - 1]; if (c.closed) { c.keys.pop(); c.pts.pop(); } }
    return out;
  }
  function traceChains(lines) { // 합류점(선 셋 이상)에서 끊고 따라가는 사슬: [{pts, closed}]
    const at = new Map(), used = new Set(), out = [];
    lines.forEach((l, i) => { for (const k of [l.ka, l.kb]) (at.get(k) || at.set(k, []).get(k)).push(i); });
    const walk = (i, from) => {
      const pts = [], first = lines[i].ka === from ? lines[i].a : lines[i].b;
      let cur = i, key = from;
      for (let g = 0; g <= lines.length; g++) {
        const l = lines[cur]; used.add(cur);
        const to = l.ka === key ? l.kb : l.ka;
        pts.push(l.ka === key ? l.b : l.a);
        const nx = at.get(to).filter((j) => j !== cur);
        if (at.get(to).length !== 2 || nx.length !== 1 || used.has(nx[0])) { key = to; break; }
        cur = nx[0]; key = to;
      }
      out.push({ pts: [first, ...pts], closed: key === from && pts.length >= 3 });
    };
    lines.forEach((l, i) => { if (used.has(i)) return; for (const k of [l.ka, l.kb]) if (at.get(k).length !== 2) { walk(i, k); break; } });
    lines.forEach((l, i) => { if (!used.has(i)) walk(i, l.ka); });
    return out.map((c) => (c.closed ? { pts: c.pts.slice(0, -1), closed: true } : c));
  }

  function boxOfWires(ls) { // 모서리 열둘·꼭짓점 여덟이 축 정렬 상자를 이루면 상자
    if (ls.length !== 12 || new Set(ls.flatMap((l) => [l.ka, l.kb])).size !== 8) return null;
    const b = lohi(ls.flatMap((l) => [l.a, l.b])), size = b.map(([lo, hi]) => hi - lo), tol = 1e-6 * Math.max(...size, 1);
    if (size.filter((s) => s <= tol).length > 1 || Math.max(...size) <= tol) return null;
    const corner = (p) => p.every((x, i) => Math.abs(x - b[i][0]) < tol || Math.abs(x - b[i][1]) < tol);
    const edge = (l) => [0, 1, 2].filter((i) => Math.abs(l.a[i] - l.b[i]) > tol).length <= 1;
    const thick = Math.max(...size) * 0.03; // 두께 0 인 판은 얇게
    return ls.every((l) => corner(l.a) && corner(l.b) && edge(l)) ? { c: b.map(([lo, hi]) => (lo + hi) / 2), size: size.map((x) => (x <= tol ? thick : x)) } : null;
  }

  function helixOf(pts) { // 한 축을 감아 오르는 나선이면 {a, R, wr}
    if (pts.length < 12) return null;
    const b = lohi(pts), ex = b.map(([lo, hi]) => hi - lo);
    for (let a = 0; a < 3; a++) {
      const [u, v] = UV[a], cu = (b[u][0] + b[u][1]) / 2, cv = (b[v][0] + b[v][1]) / 2;
      if (!(ex[a] > 0 && ex[u] > 0 && ex[v] > 0) || Math.abs(ex[u] - ex[v]) > 0.2 * Math.max(ex[u], ex[v])) continue;
      const rad = pts.map((p) => Math.hypot(p[u] - cu, p[v] - cv)), R = rad.reduce((s, x) => s + x, 0) / rad.length;
      if (!(R > 0) || Math.max(...rad) - Math.min(...rad) > 0.2 * R) continue;
      let ang = 0, travel = 0;
      for (let i = 1; i < pts.length; i++) { ang += Math.abs(fold((Math.atan2(pts[i][v] - cv, pts[i][u] - cu) - Math.atan2(pts[i - 1][v] - cv, pts[i - 1][u] - cu)) / RAD)); travel += Math.abs(pts[i][a] - pts[i - 1][a]); }
      const turns = ang / 360;
      if (turns < 1.5 || travel > 1.15 * ex[a]) continue;
      return { a, R, wr: Math.min(0.3 * ex[a] / turns, 0.22 * R), cu, cv, turns };
    }
    return null;
  }

  // 고리(닫힌 사슬) 여럿이 같은 축으로 쌓이고 그 사이를 잇는 선이 있으면 겹친 고리 입체(원기둥·원뿔대·공 모양·관 …)
  function loftOf(lines) {
    const rings = seqChains(lines).filter((c) => c.closed && c.pts.length >= 3).map((c) => ({ ...ringStats(c.pts), keys: c.keys, pts: c.pts, ls: c.ls, color: c.ls[0].color })).filter((r) => r.flat);
    if (rings.length < 2) return { lofts: [], used: new Set() };
    const own = new Map(), pair = new Map();
    rings.forEach((r, ri) => r.keys.forEach((k, i) => own.set(k, [ri, i])));
    const ringLines = new Set(rings.flatMap((r) => r.ls));
    for (const l of lines) {
      if (ringLines.has(l)) continue;
      const A = own.get(l.ka), B = own.get(l.kb);
      if (!A || !B || A[0] === B[0]) continue;
      const [x, y] = A[0] < B[0] ? [A, B] : [B, A], key = x[0] + "|" + y[0];
      if (!pair.has(key)) pair.set(key, { a: x[0], b: y[0], i0: x[1], j0: y[1], ls: [] });
      pair.get(key).ls.push(l);
    }
    const slices = [], used = new Set();
    for (const p of pair.values()) {
      const A = rings[p.a], B = rings[p.b];
      if (A.pts.length !== B.pts.length || len(sub(A.c, B.c)) < 1e-6) continue;
      slices.push({ A, B, i0: p.i0, j0: p.j0, same: dot(A.normal, B.normal) > 0 });
      p.ls.forEach((l) => used.add(l));
    }
    if (!slices.length) return { lofts: [], used: new Set() };
    const inSlice = new Map();
    for (const s of slices) for (const r of [s.A, s.B]) inSlice.set(r, (inSlice.get(r) || 0) + 1);
    for (const r of inSlice.keys()) r.ls.forEach((l) => used.add(l));
    const axisPos = (s, p) => dot(sub(p, s.A.c), unit(sub(s.B.c, s.A.c)));
    for (const s of slices) { // 같은 축 안쪽에 들어 있는 더 가는 토막 = 속 빈 구멍
      const d = unit(sub(s.B.c, s.A.c));
      s.hole = slices.some((o) => o !== s && Math.abs(dot(unit(sub(o.B.c, o.A.c)), d)) > 0.99 && o.A.r > s.A.r * 1.05 && o.B.r > s.B.r * 1.05
        && len(sub(sub(s.A.c, o.A.c), mul(d, dot(sub(s.A.c, o.A.c), d)))) < 0.03 * o.A.r
        && Math.min(axisPos(o, s.A.c), axisPos(o, s.B.c)) >= Math.min(0, axisPos(o, o.B.c)) - 1e-6 * o.A.r && Math.max(axisPos(o, s.A.c), axisPos(o, s.B.c)) <= Math.max(0, axisPos(o, o.B.c)) + 1e-6 * o.A.r);
    }
    const rs = [...inSlice.keys()];
    return { lofts: [{ type: "loft", id: "loft", slices, rmax: Math.max(...rs.map((r) => r.r)) || 1, centroid: mul(rs.map((r) => r.c).reduce(add, [0, 0, 0]), 1 / rs.length), color: slices[0].A.color, ends: new Set([...inSlice].filter(([, n]) => n === 1).map(([r]) => r)), ext: [...inSlice.keys()].flatMap((r) => r.pts) }], used };
  }

  // 볼록 입체: 선 끝점이 64개 이하이고 부피가 있으면 3D 볼록 껍질의 면(삼각형)으로. 아니면 faces 없음(그릴 때 2D 껍질).
  function meshOf(ls) {
    const segs = ls.map((l) => [l.a, l.b]), uniq = [];
    for (const q of segs.flat()) if (!uniq.some((u) => len(sub(u, q)) < 1e-9)) uniq.push(q);
    const size = Math.max(...lohi(uniq).map(([lo, hi]) => hi - lo)) || 1, eps = 1e-7 * size, faces = [];
    if (uniq.length >= 4 && uniq.length <= 64) {
      for (let i = 0; i < uniq.length; i++) for (let j = i + 1; j < uniq.length; j++) for (let k = j + 1; k < uniq.length; k++) {
        let n = cross(sub(uniq[j], uniq[i]), sub(uniq[k], uniq[i]));
        if (len(n) < 1e-9 * size * size) continue;
        n = unit(n);
        let pos = 0, neg = 0;
        for (const q of uniq) { const d = dot(n, sub(q, uniq[i])); if (d > eps) pos++; else if (d < -eps) neg++; if (pos && neg) break; }
        if (pos && neg) continue;
        if (pos) n = mul(n, -1);
        faces.push({ n, tri: [uniq[i], uniq[j], uniq[k]] });
      }
    }
    return { type: "mesh", id: "mesh", color: ls[0].color, segs, faces, size };
  }

  /** 선만 있는 장면(부품 알아보기에서 선·화살표뿐인 것)을 입체나 평면으로 바꿔 items 를 다시 쓴다. 평면이면 평면 축 번호, 아니면 undefined. */
  function recognize(items, lines) {
    if (!lines.length || !items.every((it) => it.type === "wire" || it.type === "arrow")) return undefined;
    const arrows = items.filter((it) => it.type === "arrow");
    lines = lines.filter((l) => l.a.every(finite) && l.b.every(finite)); // 팩이 준 값이 유한하지 않은 선은 건너뛴다
    const aux = lines.filter((l) => AUX_RE.test(l.id)), body = lines.filter((l) => !AUX_RE.test(l.id));
    const ptsAll = [...body.flatMap((l) => [l.a, l.b]), ...arrows.flatMap((a) => [a.a, a.b])];
    items.length = 0;
    items.push(...arrows);
    items.rec = { solid: false }; // 이 갈래로 알아본 장면 표지 — 치수 붙이기·값 표시·라벨 자리 규칙이 여기서만 켜진다
    const wires = (ls, id) => { const g = new Map(); for (const l of ls) { const k = l.color + (l.dashed ? "d" : ""); (g.get(k) || g.set(k, []).get(k)).push(l); } for (const group of g.values()) items.push({ type: "wire", id, color: group[0].color, dashed: group[0].dashed, segs: group.map((l) => [l.a, l.b]) }); };
    if (!ptsAll.length) return undefined;
    const b = lohi(ptsAll), ex = b.map(([lo, hi]) => hi - lo), span = Math.max(...ex) || 1, pa = ex.indexOf(Math.min(...ex));
    if (ex[pa] <= FLAT_TOL * span) { // 평면 도식(한 축 범위가 0 또는 허용오차 안 — 가늘고 긴 입체는 해당 안 됨): 끝점이 맞닿는 선은 한 줄(닫히면 면)로
      const g = new Map();
      for (const l of body) { const k = l.color + (l.dashed ? "d" : ""); (g.get(k) || g.set(k, []).get(k)).push(l); }
      for (const group of g.values()) for (const c of traceChains(group)) items.push({ type: "flat", id: "flat", color: group[0].color, dashed: group[0].dashed, pts: c.pts, closed: c.closed });
      wires(aux, "aux");
      return pa;
    }
    const rest = [], stems = new Map();
    for (const l of body) (stems.get(stemOf(l)) || stems.set(stemOf(l), []).get(stemOf(l))).push(l);
    for (const [stem, ls] of stems) {
      const bx = boxOfWires(ls);
      if (bx) { items.push({ type: "box", id: stem, c: bx.c, size: bx.size, color: ls[0].color, soft: false }); continue; }
      for (const c of seqChains(ls)) {
        const helix = c.closed ? null : helixOf(c.pts);
        if (helix) items.push({ type: "coil", id: stem, pts: c.pts, ...helix, color: c.ls[0].color });
        else rest.push(...c.ls);
      }
    }
    const { lofts, used } = loftOf(rest);
    items.push(...lofts);
    const left = rest.filter((l) => !used.has(l) && len(sub(l.a, l.b)) > 1e-9);
    if (lofts.length) { /* 고리 입체의 남은 선(꼭짓점 쪽 이음)은 그리지 않는다 */ }
    else if (left.length && items.some((it) => it.type === "coil" || it.type === "box")) wires(left, "left"); // 받침·구멍 같은 곁선
    else if (left.length) items.push(meshOf(left)); // 알아본 것이 없으면 겉모양(볼록 껍질)의 면으로
    items.rec.solid = items.some((it) => it.type === "loft" || (it.type === "mesh" && it.faces.length) || it.type === "coil" || it.type === "box");
    if (!items.some((it) => it.type === "loft" || (it.type === "mesh" && it.faces.length))) wires(aux, "aux"); // 입체에 치수를 붙이면 손잡이 안내선은 필요 없다
    return undefined;
  }

  // ---- 알아본 입체에 치수 붙이기: 치수선은 손잡이 자리가 아니라 그 값이 가리키는 입체의 높이·지름·반경·벽 두께에 붙인다.
  // 값(선 길이)과 입체에서 잰 값이 맞는 것만 붙이고(오차 1% + 0.05), 맞는 곳이 없으면 선 없이 목록으로.
  const rodrigues = (v, n, th) => add(add(mul(v, Math.cos(th)), mul(cross(n, v), Math.sin(th))), mul(n, dot(n, v) * (1 - Math.cos(th))));
  const screenX = (view) => [Math.sin(view.azimuth * RAD), -Math.cos(view.azimuth * RAD), 0]; // 화면 가로 방향(월드, kit 좌표)
  function dimCandidates(items, view) {
    const H = screenX(view), cands = [], uses = new Map();
    const across = (n) => { const q = sub(H, mul(n, dot(H, n))); return len(q) > 1e-6 ? unit(q) : unit(cross(n, [0, 0, 1])); }; // 면 안에서 화면 가로에 가장 가까운 방향
    const leftOf = (d) => { const q = mul(sub(H, mul(d, dot(H, d))), -1); return len(q) > 1e-6 ? unit(q) : unit(cross(d, [0, 0, 1])); }; // 축에 수직, 화면 왼쪽
    const ringDim = (R, kind, value, a0) => { // 고리 면 안의 지름·반경
      const used = uses.get(R) || 0; uses.set(R, used + 1);
      const v = rodrigues(across(R.normal), R.normal, [0, 1.05, -1.05, 2.1][used % 4]);
      cands.push({ kind, value, z: R.c[2], a: kind === "d" ? sub(R.c, mul(v, R.r)) : R.c, b: add(R.c, mul(v, R.r)) });
    };
    for (const lf of items.filter((it) => it.type === "loft")) {
      const solid = lf.slices.filter((s) => !s.hole);
      if (!solid.length) continue;
      const rings = [...new Set(solid.flatMap((s) => [s.A, s.B]))], rmax = Math.max(...rings.map((r) => r.r));
      const s0 = solid[0], d0 = unit(sub(s0.B.c, s0.A.c)), d = d0[2] >= 0 ? d0 : mul(d0, -1);
      const ts = rings.map((r) => dot(r.c, d)), lo = rings[ts.indexOf(Math.min(...ts))], hi = rings[ts.indexOf(Math.max(...ts))];
      const u = leftOf(d), off = rmax * 1.35;
      const heights = new Map([[len(sub(hi.c, lo.c)), [lo, hi]]]);
      for (const s of solid) { const l = len(sub(s.B.c, s.A.c)), [p, q] = dot(s.A.c, d) <= dot(s.B.c, d) ? [s.A, s.B] : [s.B, s.A]; if (![...heights.keys()].some((k) => Math.abs(k - l) < 1e-6 * l)) heights.set(l, [p, q]); }
      let k = 0;
      for (const [l, [p, q]] of heights) { cands.push({ kind: "h", value: l, z: -k, a: add(p.c, mul(u, off + k * rmax * 0.3)), b: add(q.c, mul(u, off + k * rmax * 0.3)) }); k++; }
      for (const s of lf.slices) for (const R of [s.A, s.B]) if (lf.ends.has(R)) { ringDim(R, "d", 2 * R.r); ringDim(R, "r", R.r); }
      for (const hs of lf.slices.filter((s) => s.hole)) { // 벽 두께: 윗면에서 안 고리 → 바깥 고리
        const Ri = [hs.A, hs.B].sort((p, q) => q.c[2] - p.c[2])[0], Ro = rings.filter((r) => lf.ends.has(r) && dot(r.normal, Ri.normal) !== 0).sort((p, q) => Math.abs(dot(sub(p.c, Ri.c), d)) - Math.abs(dot(sub(q.c, Ri.c), d)))[0];
        if (!Ro || Ro.r <= Ri.r) continue;
        const w = rodrigues(across(Ri.normal), Ri.normal, 2.1);
        cands.push({ kind: "t", value: Ro.r - Ri.r, z: Ri.c[2], a: add(Ri.c, mul(w, Ri.r)), b: add(Ri.c, mul(w, Ro.r)) });
      }
    }
    for (const ms of items.filter((it) => it.type === "mesh" && it.faces.length)) { // 볼록 입체: 높이, 원형 밑면의 지름·반경
      const pts = ms.segs.flat(), b = lohi(pts), cx = (b[0][0] + b[0][1]) / 2, cy = (b[1][0] + b[1][1]) / 2, zlo = b[2][0], zhi = b[2][1];
      const hor = (p) => Math.hypot(p[0] - cx, p[1] - cy), rmax = Math.max(...pts.map(hor)), u = leftOf([0, 0, 1]);
      cands.push({ kind: "h", value: zhi - zlo, z: 0, a: [cx + u[0] * rmax * 1.35, cy + u[1] * rmax * 1.35, zlo], b: [cx + u[0] * rmax * 1.35, cy + u[1] * rmax * 1.35, zhi] });
      const base = pts.filter((p) => Math.abs(p[2] - zlo) < 0.01 * (zhi - zlo + 1e-9)), rb = base.map(hor), rr = rb.reduce((s, x) => s + x, 0) / (rb.length || 1);
      if (new Set(base.map((p) => p.join(","))).size >= 12 && rb.every((x) => Math.abs(x - rr) < 0.015 * rr)) ringDim({ c: [cx, cy, zlo], normal: [0, 0, 1], r: rr, z: zlo }, "d", 2 * rr), ringDim({ c: [cx, cy, zlo], normal: [0, 0, 1], r: rr }, "r", rr);
    }
    return cands.sort((p, q) => q.z - p.z);
  }
  function dimKinds(d, spec) { // 치수 글·이름표로 짐작한 후보 종류(h 높이·r 반경·d 지름·t 벽 두께). 알 수 없으면 null
    const t = `${d.text || ""} ${spec && spec.label || ""}`;
    return /높이|height/i.test(t) || /_h$/.test(d.key || "") ? ["h"] : /두께|thick/i.test(t) ? ["t"] : /지름|직경|반경|반지름|diameter|radius/i.test(t) ? ["r", "d"] : null;
  }
  /** 치수 id → [a, b](kit 좌표). 붙일 곳을 못 찾은 치수는 들어 있지 않다. */
  function attachDims(items, scene, ref, view, values) {
    const cands = dimCandidates(items, view), out = new Map(), taken = new Set(), Ls = new Map();
    const lenOf = (d) => { const a = ref(d.a), b = ref(d.b), spec = d.key && scene.keys ? scene.keys[d.key] : null; return a && b && !(spec && spec.unit && spec.unit !== "mm") ? (spec && finite(values[d.key]) ? values[d.key] : len(sub(a, b))) : NaN; };
    for (const d of scene.dims || []) Ls.set(d, lenOf(d));
    for (const d of scene.dims || []) {
      const a = ref(d.a), b = ref(d.b);
      if (!a || !b) continue;
      const spec = d.key && scene.keys ? scene.keys[d.key] : null; // 선 길이는 손잡이 길이일 뿐 — 값은 키에서(길이 단위가 아니면 붙이지 않는다)
      if (spec && spec.unit && spec.unit !== "mm") continue;
      const L = spec && finite(values[d.key]) ? values[d.key] : len(sub(a, b));
      if (!finite(L)) continue;
      const fits = cands.filter((c) => !taken.has(c) && Math.abs(c.value - L) <= 0.01 * L + 0.05), kinds = dimKinds(d, spec); // 치수 종류가 맞는 후보를 먼저, 없을 때만 길이 일치로
      const same = kinds ? fits.filter((c) => kinds.includes(c.kind)) : [];
      const ok = same.length ? same : fits;
      const twin = [...Ls.values()].filter((x) => Math.abs(x - L) <= 0.01 * L + 0.05).length > 1; // 같은 값 치수가 여럿이면 글 순서대로 아래 고리부터
      const hit = twin ? ok[ok.length - 1] : ok[0];
      if (hit) { taken.add(hit); out.set(d.id, [hit.a, hit.b]); }
    }
    return out;
  }

  // ---- 2. 부품 그리기(kit)
  function circlePts(c, d, r, n, phase = 0) { // 축 d 에 수직인 원 위의 n 점
    const e1 = unit(Math.abs(d[2]) < 0.9 ? cross(d, [0, 0, 1]) : cross(d, [1, 0, 0])), e2 = cross(d, e1);
    return Array.from({ length: n }, (_, i) => { const a = phase + (i / n) * 2 * Math.PI; return add(c, add(mul(e1, r * Math.cos(a)), mul(e2, r * Math.sin(a)))); });
  }
  function viewVec(P) { const c = K().cam(P); return [c.cosA * c.cosE, c.sinA * c.cosE, c.sinE]; }
  function arcFacing(c, d, r, P, span = Math.PI) { // 보는 쪽 반 바퀴만(뒤쪽은 몸에 가려진다)
    const V = viewVec(P), n = unit(sub(V, mul(d, dot(V, d)))), e2 = cross(d, n);
    const lenN = len(sub(V, mul(d, dot(V, d))));
    if (lenN < 1e-3) return [];
    return Array.from({ length: 13 }, (_, i) => { const a = -span / 2 + (i / 12) * span; return add(c, add(mul(n, r * Math.cos(a)), mul(e2, r * Math.sin(a)))); });
  }
  const pathPts = (pts, P) => K().pathOf(pts.map((p) => K().iso(p, P)));
  const skinPart = (svg, color, soft, ghost) => `<g class="si-part"${color && color !== "text" && color !== "text-muted" && color !== "text-faint" && color !== "primary" ? ` data-color="${color}"` : ""}${soft ? " data-soft" : ""}${ghost ? " data-ghost" : ""}>${svg}</g>`;
  const toneOf = (color) => (color === "text-faint" ? "lo" : color === "text-muted" ? "mid" : "hi");

  function genericCyl(c0, c1, r, P) { // 축이 비스듬한 원통: 두 끝 원의 볼록 껍질
    const d = unit(sub(c1, c0)), p0 = circlePts(c0, d, r, 28).map((p) => K().iso(p, P)), p1 = circlePts(c1, d, r, 28).map((p) => K().iso(p, P));
    const hull = K().convexHull([...p0, ...p1]);
    const nearEnd = dot(d, viewVec(P)) > 0 ? p1 : p0;
    return { fill: K().pathOf(hull, true), outline: K().pathOf(hull, true), crease: "", top: K().pathOf(nearEnd, true), shades: ["", "", "", ""], bevel: "" };
  }
  function cylSolid(it, P, bv, opts = {}) {
    const k = K(), ax = axisOf(sub(it.c1, it.c0));
    const tone = toneOf(it.color), lit = it.color === "primary";
    let p;
    if (ax >= 0) { const [u, v] = UV[ax]; p = k.cylA("xyz"[ax], it.c0[u], it.c0[v], it.r, Math.min(it.c0[ax], it.c1[ax]), Math.abs(it.c1[ax] - it.c0[ax]), P, 32, bv); } else p = genericCyl(it.c0, it.c1, it.r, P);
    return k.solid(p, { tone, lit, crease: it.soft ? "faint" : "faint", ...opts });
  }
  function boxSolid(it, P, bv, opts = {}) {
    const k = K(), [sx, sy, sz] = it.size, [cx, cy, cz] = it.c;
    const p = k.extrude(k.roundedPlan({ x: cx - sx / 2, y: cy - sy / 2, w: sx, d: sy, r: 0 }), cz - sz / 2, sz, P, { bevel: bv });
    return k.solid(p, { tone: toneOf(it.color), lit: it.color === "primary", ...opts });
  }

  // 나사산: 보이는 쪽 반 바퀴의 나선 조각. 피치는 도식용(개략 — 카탈로그 리드가 아니다).
  function thread(it, P) {
    const k = K(), d = sub(it.c1, it.c0), L = len(d), dn = unit(d), pitch = Math.max(it.r * 1.1, L / 70);
    const out = [];
    const V = viewVec(P), n = unit(sub(V, mul(dn, dot(V, dn)))), e2 = cross(dn, n);
    if (len(sub(V, mul(dn, dot(V, dn)))) < 1e-3) return "";
    for (const t of steps(pitch * 0.5, L - pitch * 0.5, pitch)) {
      const seg = [];
      for (let i = 0; i <= 8; i++) { const a = -Math.PI / 2 + (i / 8) * Math.PI; seg.push(add(add(it.c0, mul(dn, t + (pitch * (a + Math.PI / 2)) / (2 * Math.PI))), add(mul(n, it.r * Math.cos(a)), mul(e2, it.r * Math.sin(a))))); }
      out.push(pathPts(seg, P));
    }
    return k.line(out.join(""), "lo");
  }
  function grooves(it, P, fractions) {
    const d = sub(it.c1, it.c0), dn = unit(d), L = len(d);
    return K().line(fractions.map((f) => pathPts(arcFacing(add(it.c0, mul(dn, L * f)), dn, it.r, P), P)).join(""), "lo");
  }

  function drawItem(it, P, bv, span) {
    const k = K();
    switch (it.type) {
      case "cyl": {
        let inner = "";
        if (it.role === "threaded") inner = thread(it, P);
        else if (it.role === "nut") inner = grooves(it, P, [0.3, 0.7]);
        const body = cylSolid(it, P, bv, { inner });
        let ends = "";
        if (!it.split && it.role === "threaded") { // 끝 중심 점(센터 구멍)
          const dn = unit(sub(it.c1, it.c0)), nearC = dot(dn, viewVec(P)) > 0 ? it.c1 : it.c0;
          ends = k.dots([k.iso(nearC, P)], 0.8, "hi");
        }
        return skinPart(body + ends, it.color, it.soft && !it.ghost, it.ghost);
      }
      case "box": {
        let inner = "";
        if (it.bore) for (const b of it.bore) { // 축이 뚫고 지나는 구멍: 보이는 쪽 면에 둥근 홈
          const dn = [0, 0, 0]; dn[b.ax] = 1;
          const face = dot(dn, viewVec(P)) > 0 ? it.c[b.ax] + it.size[b.ax] / 2 : it.c[b.ax] - it.size[b.ax] / 2;
          const ring = k.circleRing(b.c[0], b.c[1], b.r, 28).map(([u, v]) => { const p = [0, 0, 0]; p[b.ax] = face; p[UV[b.ax][0]] = u; p[UV[b.ax][1]] = v; return k.iso(p, P); });
          inner += `<path class="mf-cavity" d="${k.pathOf(ring, true)}"/>` + k.line(k.pathOf(ring, true), "mid");
        }
        let extra = "";
        if (it.role === "lmblock") extra = lmBlockDetail(it, P, span);
        return skinPart(boxSolid(it, P, bv, { inner }) + extra, it.color, it.soft && !it.ghost, it.ghost);
      }
      case "rail": return skinPart(railSvg(it, P, bv), "text-muted");
      case "prism": {
        const ring = it.circle ? k.circleRing(it.c[0], it.c[1], it.r, 40) : it.ring;
        const p = k.extrude(ring, it.a, it.h, P, { axis: "xyz"[it.ax], bevel: bv, convex: !it.ring || k.convexHull(ring).length === ring.length });
        return skinPart(k.solid(p, { tone: toneOf(it.color), lit: it.color === "primary" }), it.color, false, false);
      }
      case "ball": return ballSvg(it, P);
      case "disc": {
        const pp = it.pts.map((q) => k.iso(q, P)), d = k.pathOf(pp, true);
        return skinPart(`<g class="mf-solid"><path class="mf-fill" d="${d}"/><path class="mf-top" d="${d}"/>${k.line(d, toneOf(it.color), " data-edge")}</g>`, it.color, false, false);
      }
      case "arrow": return arrowSvg(it, P);
      case "wire": return `<g class="si-wire" data-color="${it.color}"${it.dashed ? " data-dashed" : ""}>${k.line(it.segs.map(([a, b]) => k.pathOf([k.iso(a, P), k.iso(b, P)])).join(""), toneOf(it.color), it.dashed ? " data-dashed" : "")}</g>`;
      case "loft": return skinPart(loftSvg(it, P), it.color, false, false);
      case "coil": return `<g class="si-coil" data-color="${it.color}">${coilSvg(it, P)}</g>`;
      case "mesh": return skinPart(meshSvg(it, P), it.color, false, false);
      case "flat": return `<g class="si-flat" data-color="${it.color}">${flatSvg(it, P)}</g>`;
      default: return "";
    }
  }

  // ---- 알아본 선 묶음 그리기: 겹친 고리 입체·코일·덩어리·평면 선
  const pathXY = (pts, P, closed) => K().pathOf(pts.map((p) => K().iso(p, P)), closed);
  function facetT(n, P) { // 빛 방향(왼쪽 위)과의 각 → 0(어두움)~1(밝음)
    const c = K().cam(P), L = [-c.sinA, c.cosA, 0.35], ll = len(L);
    return (dot(n, L) / ll + 1) / 2;
  }
  const facetShade = (n, P) => Math.min(3, Math.max(0, Math.floor(facetT(n, P) * 4))); // 메커니즘 kit 과 같은 네 단계
  function loftSvg(it, P) {
    const k = K(), V = viewVec(P), fine = it.slices.length >= 4, NL = fine ? 12 : 4, shades = Array(NL).fill(""), hull = [], seams = [];
    const lvOf = (n) => (fine ? Math.min(NL - 1, Math.max(0, Math.floor(facetT(n, P) * NL))) : facetShade(n, P));
    for (const s of it.slices) {
      if (s.hole) continue;
      const n = s.A.pts.length, d = unit(sub(s.B.c, s.A.c)), mapJ = (i) => (((s.same ? s.j0 + (i - s.i0) : s.j0 - (i - s.i0)) % n) + n) % n;
      for (let i = 0; i < n; i++) {
        const i2 = (i + 1) % n, quad = [s.A.pts[i], s.A.pts[i2], s.B.pts[mapJ(i2)], s.B.pts[mapJ(i)]];
        const cen = mul(quad.reduce(add, [0, 0, 0]), 0.25);
        let nrm = cross(sub(quad[1], quad[0]), sub(quad[3], quad[0]));
        if (len(nrm) < 1e-12) continue;
        nrm = unit(nrm);
        const radial = sub(cen, add(s.A.c, mul(d, dot(sub(cen, s.A.c), d))));
        if (dot(nrm, len(radial) > 0.2 * it.rmax ? radial : sub(cen, it.centroid)) < 0) nrm = mul(nrm, -1); // 축 가까이(꼭대기)에서는 몸 중심에서 바깥으로
        if (dot(nrm, V) <= 1e-9) continue;
        shades[lvOf(nrm)] += pathXY(quad, P, true);
        hull.push(...quad.map((q) => k.iso(q, P)));
        if (it.slices.length < 4 && !it.ends.has(s.A)) seams.push(pathXY([s.A.pts[i], s.A.pts[i2]], P)); // 띠가 많은 곡면은 경계선 없이 음영만
        if (it.slices.length < 4 && !it.ends.has(s.B)) seams.push(pathXY([s.B.pts[mapJ(i)], s.B.pts[mapJ(i2)]], P));
      }
    }
    let caps = "", cavity = "", rim = "";
    for (const s of it.slices) {
      if (s.hole) continue;
      for (const r of [s.A, s.B]) {
        if (!it.ends.has(r)) continue;
        const other = r === s.A ? s.B : s.A, dn = dot(r.normal, sub(r.c, other.c)) >= 0 ? r.normal : mul(r.normal, -1);
        if (dot(dn, V) <= 1e-9) continue;
        let d = pathXY(r.pts, P, true), hole = "";
        for (const h of it.slices) if (h.hole) for (const rh of [h.A, h.B]) if (it.ends.has(rh) && Math.abs(dot(sub(rh.c, r.c), dn)) < 1e-2 * r.r && len(sub(sub(rh.c, r.c), mul(dn, dot(sub(rh.c, r.c), dn)))) < 0.05 * r.r) { hole += pathXY(rh.pts, P, true); rim += k.line(pathXY(rh.pts, P, true), "mid"); }
        hull.push(...r.pts.map((q) => k.iso(q, P)));
        caps += `<path class="mf-top" fill-rule="evenodd" d="${d}${hole}"/>`;
        if (hole) cavity += `<path class="mf-cavity" d="${hole}"/>`;
        rim += k.line(d, "mid");
      }
    }
    if (hull.length < 3) return "";
    const outline = k.pathOf(k.convexHull(hull), true);
    return `<g class="mf-solid si-loft"><path class="mf-fill" d="${outline}"/>${shades.map((d, i) => (d ? (fine ? `<path class="si-facet" data-lv="${i}" d="${d}"/>` : `<path class="mf-shade" data-shade="${i}" d="${d}"/>`) : "")).join("")}${caps}${cavity}${k.line(seams.join(""), "faint")}${rim}${k.line(outline, toneOf(it.color), " data-edge")}</g>`;
  }
  /** 코일 나선을 반 바퀴 선들로: 끊는 자리를 보는 쪽 옆 윤곽(앞·뒤가 갈리는 각)에 맞춰, 한 선이 통째로 앞 또는 뒤에 놓이게 한다. 점은 나선 식(각 따라 반지름·축 위치 보간)에서 직접 뽑는다. */
  function coilPieces(it, P) {
    const k = K(), [u, v] = UV[it.a], pts = it.pts, n = pts.length - 1, ang = (p) => Math.atan2(p[v] - it.cv, p[u] - it.cu), TAU = 2 * Math.PI;
    const s = [0];
    for (let i = 1; i <= n; i++) { const d = ang(pts[i]) - ang(pts[i - 1]); s.push(s[i - 1] + d - TAU * Math.round(d / TAU)); }
    const dir = s[n] < 0 ? -1 : 1, sd = s.map((x) => x * dir), tot = sd[n], th0 = ang(pts[0]);
    if (!(tot > 0)) return [];
    const A = Math.min(tot, COIL_HALVES * Math.PI), V = viewVec(P), edge = Math.atan2(V[v], V[u]) + Math.PI / 2;
    let t1 = (((dir * (edge - th0)) % Math.PI) + Math.PI) % Math.PI;
    if (!(t1 > 1e-3)) t1 = Math.PI;
    const cuts = [0];
    for (let t = t1; t < A - 1e-6; t += Math.PI) cuts.push(t);
    cuts.push(A);
    let j = 0;
    const at = (t) => {
      const tg = (tot * t) / A;
      while (j < n - 1 && sd[j + 1] < tg) j++;
      const d = sd[j + 1] - sd[j], f = d > 1e-12 ? Math.min(1, Math.max(0, (tg - sd[j]) / d)) : 0, p0 = pts[j], p1 = pts[j + 1];
      const r0 = Math.hypot(p0[u] - it.cu, p0[v] - it.cv), r1 = Math.hypot(p1[u] - it.cu, p1[v] - it.cv), r = r0 + (r1 - r0) * f, th = th0 + dir * t, p = [0, 0, 0];
      p[it.a] = p0[it.a] + (p1[it.a] - p0[it.a]) * f; p[u] = it.cu + r * Math.cos(th); p[v] = it.cv + r * Math.sin(th);
      return p;
    };
    return cuts.slice(1).map((c1, i) => {
      const c0 = cuts[i], m = Math.max(2, Math.ceil(((COIL_PTS - 1) * (c1 - c0)) / Math.PI)), q = Array.from({ length: m + 1 }, (_, x) => at(c0 + ((c1 - c0) * x) / m));
      return { q, key: k.depthOf(q[Math.round(m / 2)], P), first: i === 0, last: i === cuts.length - 2 };
    });
  }
  function coilSvg(it, P) { // 나선 선을 굵은 관으로: 반 바퀴마다 이어진 굵은 선 하나(테두리·몸통·밝은 줄), 먼 쪽부터 겹쳐 앞 선이 뒤 선을 가린다
    const k = K(), w = Math.max(2.4, 2 * it.wr * k.cam(P).k);
    return coilPieces(it, P).sort((x, y) => x.key - y.key).map((s) => {
      const xy = s.q.map((p) => k.iso(p, P)), d = k.pathOf(xy), end = (s.first ? xy[0] : s.last ? xy[xy.length - 1] : null);
      const cap = s.first && s.last ? "" : (s.first || s.last) ? `<circle class="si-coil-cap" cx="${k.tenth(end[0])}" cy="${k.tenth(end[1])}" r="${k.tenth((w + 1.6) / 2)}"/>` : "";
      return `${cap}<path class="si-coil-edge" stroke-width="${k.tenth(w + 1.6)}" d="${d}"/><path class="si-coil-body" stroke-width="${k.tenth(w)}" d="${d}"/><path class="si-coil-hi" stroke-width="${k.tenth(w * 0.28)}" transform="translate(${k.tenth(-w * 0.18)} ${k.tenth(-w * 0.18)})" d="${d}"/>`;
    }).join("");
  }
  function meshSvg(it, P) { // 볼록 입체: 보이는 면을 네 단계 음영으로. 면이 안 나오면(평평한 단면 등) 겉모양을 옅게 채운다
    const k = K(), V = viewVec(P), pp = it.segs.flat().map((q) => k.iso(q, P)), hull = k.pathOf(k.convexHull(pp), true);
    const seen = it.faces.filter((f) => dot(f.n, V) > 1e-9);
    if (!seen.length) return `<path class="si-meshfill" d="${hull}"/>${k.line(it.segs.map(([a, b]) => k.pathOf([k.iso(a, P), k.iso(b, P)])).join(""), toneOf(it.color))}`;
    const shades = ["", "", "", ""];
    for (const f of seen) shades[facetShade(f.n, P)] += pathXY(f.tri, P, true);
    const edges = it.segs.filter(([a, b]) => { const m = mid(a, b); return seen.some((f) => Math.abs(dot(f.n, sub(m, f.tri[0]))) < 1e-6 * it.size); });
    return `<g class="mf-solid"><path class="mf-fill" d="${hull}"/>${shades.map((d, i) => (d ? `<path class="mf-shade" data-shade="${i}" d="${d}"/>` : "")).join("")}${k.line(edges.map(([a, b]) => k.pathOf([k.iso(a, P), k.iso(b, P)])).join(""), "mid")}${k.line(hull, toneOf(it.color), " data-edge")}</g>`;
  }
  function flatSvg(it, P) { // 평면 도식의 선·면: 판 위에 굵게
    const d = pathXY(it.pts, P, it.closed);
    return `${it.closed && !it.dashed && it.pts.length >= 3 ? `<path class="si-flat-area" d="${d}"/>` : ""}<path class="si-flat-line"${it.dashed ? " data-dashed" : ""} d="${d}"/>`;
  }

  function railSvg(it, P, bv) {
    const k = K(), [u] = [0], ax = it.ax, other = [0, 1, 2].filter((i) => i !== ax && i !== 2)[0];
    const lo = Math.min(it.a[ax], it.b[ax]), L = Math.abs(it.b[ax] - it.a[ax]);
    const ring = ax === 0 ? [[it.a[1] - it.w / 2, it.z], [it.a[1] + it.w / 2, it.z], [it.a[1] + it.w / 2, it.top], [it.a[1] - it.w / 2, it.top]] : [[it.a[0] - it.w / 2, it.z], [it.a[0] + it.w / 2, it.z], [it.a[0] + it.w / 2, it.top], [it.a[0] - it.w / 2, it.top]];
    const p = k.extrude(ring, lo, L, P, { axis: "xyz"[ax], bevel: bv });
    // 위에 고정 구멍 줄(나사 머리 구멍): 레일 폭의 3.2 배 간격
    const pitch = it.w * 3.2, holes = [];
    for (const t of steps(lo + pitch / 2, lo + L, pitch)) { const c = [0, 0, it.top]; c[ax] = t; c[other] = it.a[other]; holes.push(...k.circleRing(c[0], c[1], it.w * 0.16, 14).map(([x, y]) => k.iso([x, y, it.top], P)).reduce((s, q, i) => s + `${i ? "L" : "M"}${k.tenth(q[0])} ${k.tenth(q[1])}`, "") + "Z"); }
    return k.solid(p, { tone: "mid", inner: k.line(holes.join(""), "lo") });
  }
  function lmBlockDetail(it, P, span) { // 끝판(앤드캡) 두 장 + 윗면 구멍 둘
    const k = K(), ax = it.rail ? it.rail.ax : 0, t = it.size[ax] * 0.1, parts = [];
    const dn = [0, 0, 0]; dn[ax] = 1;
    const faceNear = dot(dn, viewVec(P)) > 0 ? 1 : -1;
    const c = it.c.slice(); c[ax] += faceNear * (it.size[ax] / 2 - t / 2);
    const size = it.size.slice(); size[ax] = t;
    const inset = size.map((s, i) => (i === ax ? s : s * 0.9)); inset[2] = it.size[2] * 0.82;
    parts.push(boxSolid({ c, size: inset, color: "text-muted" }, P, 0.2, { tone: "mid" }));
    const top = it.c[2] + it.size[2] / 2, other = [0, 1].filter((i) => i !== ax)[0];
    const holes = [-0.28, 0.28].flatMap((f) => [-0.3, 0.3].map((g) => { const p = [0, 0, top]; p[ax] = it.c[ax] + f * it.size[ax] * 1.2; p[other] = it.c[other] + g * it.size[other] * 1.2; return p; }));
    const r = Math.min(it.size[other] * 0.07, it.size[ax] * 0.06);
    parts.push(k.line(holes.map((p) => k.pathOf(k.circleRing(p[0], p[1], r, 12).map(([x, y]) => k.iso([x, y, top], P)), true)).join(""), "lo"), k.dots(holes.map((p) => k.iso(p, P)), 0.5, "mid"));
    return parts.join("");
  }
  function ballSvg(it, P) {
    const k = K(), [cx, cy] = k.iso(it.c, P), rad = Math.max(k.cam(P).k * it.r, 1.2);
    const at = (rx, ry, from, to, n = 12) => Array.from({ length: n + 1 }, (_, i) => { const a = from + ((to - from) * i) / n; return [cx + rx * Math.cos(a), cy + ry * Math.sin(a)]; });
    const disc = k.pathOf(at(rad, rad, 0, 2 * Math.PI, 28), true);
    const shade = k.pathOf([...at(rad, rad, -Math.PI / 2, Math.PI / 2), ...at(rad * 0.55, rad, Math.PI / 2, 3 * Math.PI / 2)], true);
    const gloss = k.pathOf(at(rad * 0.62, rad * 0.62, Math.PI * 1.05, Math.PI * 1.45, 6).map(([x, y]) => [x - rad * 0.05, y]));
    return skinPart(`<g class="mf-solid"><path class="mf-fill" d="${disc}"/><path class="mf-shade" data-shade="1" d="${shade}"/>${k.line(gloss, "hi")}${k.line(disc, toneOf(it.color), " data-edge")}</g>`, it.color, false, false);
  }
  function arrowSvg(it, P) {
    const k = K(), d = sub(it.b, it.a), L = len(d), dn = unit(d), hl = Math.min(it.hl, L * 0.5), base = sub(it.b, mul(dn, hl));
    const hull = (c0, c1, r) => k.convexHull([...circlePts(c0, dn, r, 14), ...circlePts(c1, dn, r, 14)].map((p) => k.iso(p, P)));
    const shaft = k.pathOf(hull(it.a, base, it.rs), true);
    const head = k.pathOf(k.convexHull([...circlePts(base, dn, it.hr, 16).map((p) => k.iso(p, P)), k.iso(it.b, P)]), true);
    return `<g class="si-arrow" data-color="${it.color}"><path class="si-arrow-fill" d="${shaft}"/><path class="si-arrow-fill" d="${head}"/></g>`;
  }

  // ---- 3. 베어링 같은 안팎 두 겹 고리(같은 축 기둥 둘 + 사이에 구르는 알): 한 부품으로 묶어 단면이 보이게 그린다.
  function bearingGroup(items) { // 베어링 하나를 묶으면 참(쌍 베어링은 되풀이해 부른다)
    const prisms = items.filter((it) => it.type === "prism" && it.circle).sort((a, b) => b.r - a.r);
    return prisms.some((outer) => groupOne(items, prisms, outer));
  }
  function groupOne(items, prisms, outer) {
    const bore = prisms.find((p) => p !== outer && p.ax === outer.ax && Math.hypot(p.c[0] - outer.c[0], p.c[1] - outer.c[1]) < 0.02 * outer.r && Math.abs(p.a - outer.a) < 1e-6 && Math.abs(p.h - outer.h) < 1e-6 && p.r < outer.r * 0.9);
    if (!bore) return false;
    const [u, v] = [outer.u, outer.v];
    const balls = items.filter((it) => it.type === "ball" && Math.abs(it.c[outer.ax] - (outer.a + outer.h / 2)) < outer.h);
    const radial = (b) => Math.hypot(b.c[u] - outer.c[0], b.c[v] - outer.c[1]);
    const inside = balls.filter((b) => radial(b) > bore.r && radial(b) < outer.r);
    const rad = (q) => Math.hypot(q[u] - outer.c[0], q[v] - outer.c[1]);
    const rollers = inside.length ? [] : items.filter((it) => (it.type === "disc" || it.type === "wire") && /roller/i.test(it.id) && extOf(it).every((q) => rad(q) > bore.r * 0.8 && rad(q) < outer.r && q[outer.ax] > outer.a - 1e-6 && q[outer.ax] < outer.a + outer.h + 1e-6));
    if (!inside.length && !rollers.length) return false;
    let gapIn, gapOut;
    if (inside.length) { gapIn = Math.min(...inside.map((b) => radial(b) - b.r * 0.85)); gapOut = Math.max(...inside.map((b) => radial(b) + b.r * 0.85)); }
    else { const rs = rollers.flatMap(extOf).map(rad); gapIn = Math.max(Math.min(...rs), bore.r * 1.15); gapOut = Math.min(Math.max(...rs), outer.r * 0.93); }
    const idx = (x) => items.indexOf(x);
    [outer, bore, ...inside, ...rollers].forEach((x) => items.splice(idx(x), 1));
    items.push({ type: "bearing", id: outer.id, outer, bore, balls: inside, rollers, gapIn, gapOut, ext: extOf(outer) });
    return true;
  }
  function bearingSvg(it, P, bv) {
    const k = K(), { outer, bore } = it, ax = outer.ax, dn = [0, 0, 0];
    dn[ax] = 1;
    const nearSign = dot(dn, viewVec(P)) > 0 ? 1 : -1, face = nearSign > 0 ? outer.a + outer.h : outer.a;
    const circ = (r, a) => k.circleRing(outer.c[0], outer.c[1], r, 48).map(([x, y]) => { const p = [0, 0, 0]; p[ax] = a; p[outer.u] = x; p[outer.v] = y; return k.iso(p, P); });
    const asPath = (pp) => k.pathOf(pp, true);
    const a = (r) => asPath(circ(r, face));
    const outerSolid = k.solid(k.extrude(k.circleRing(outer.c[0], outer.c[1], outer.r, 48), outer.a, outer.h, P, { axis: "xyz"[ax], bevel: bv }), { tone: "hi", lit: false });
    const cavity = `<path class="mf-cavity" fill-rule="evenodd" d="${a(it.gapOut)}${a(it.gapIn)}"/>`;
    const balls = it.balls.map((b) => ({ b, key: K().depthOf(b.c, P) })).sort((x, y) => x.key - y.key).map(({ b }) => ballSvg({ ...b, c: b.c.map((x, i) => (i === ax ? face - nearSign * b.r * 0.35 : x)) }, P)).join("");
    const innerSolid = k.solid(k.extrude(k.circleRing(outer.c[0], outer.c[1], it.gapIn, 48), outer.a, outer.h, P, { axis: "xyz"[ax], bevel: bv }), { tone: "hi", lit: false, inner: `<path class="mf-cavity" d="${a(bore.r)}"/>${k.line(a(bore.r), "mid")}${k.line(a((bore.r + it.gapIn) / 2), "faint")}` });
    const faceLines = k.line(a(it.gapOut), "mid") + k.line(a(it.gapIn), "mid");
    const rollers = it.rollers.map((r) => ({ r, key: K().depthOf(centerOf(r), P) })).sort((x, y) => x.key - y.key).map(({ r }) => drawItem(r, P, bv, 0)).join("");
    return skinPart(outerSolid + cavity + faceLines + balls + rollers + innerSolid, outer.color === "primary" ? "primary" : outer.color);
  }

  // ---- 4. 한 장 그리기
  const LABEL_PX = 11;
  const textW = (s) => [...s].reduce((w, ch) => w + (ch.charCodeAt(0) > 0x2e80 ? LABEL_PX : LABEL_PX * 0.56), 0);

  /** 카메라 방향 [x,y,z](대상→눈, 장면 좌표) → kit 방위·고도. */
  function angles(dir) {
    const d = unit(dir);
    return { azimuth: Math.atan2(-d[1], d[0]) / RAD, elevation: Math.min(88, Math.max(4, Math.asin(Math.max(-1, Math.min(1, d[2]))) / RAD)) };
  }

  /** 도식 하나를 SVG 글자열로. view = {azimuth, elevation}, size = {w, h}. 반환 {svg, h, readout, texts}. */
  function render(core, scene, values, view, width) {
    const k = K();
    const m = build(core, scene, values);
    while (bearingGroup(m.items));
    const isFlat = m.flat !== undefined;
    if (isFlat) view = FLAT_VIEW[m.flat]; // 평면 도식은 그 판을 정면으로 고정
    const ext = [];
    for (const it of m.items) ext.push(...extOf(it));
    const dimPts = [];
    m.att = m.items.rec && m.items.rec.solid ? attachDims(m.items, scene, m.ref, view, values) : null;
    m.dimEnds = (d) => (m.att ? m.att.get(d.id) || null : [m.ref(d.a), m.ref(d.b)]);
    m.floating = m.att ? floatingOf(m.items, m.ref, ext) : () => false;
    for (const d of scene.dims || []) { const e = m.dimEnds(d); if (e && e[0] && e[1]) dimPts.push(e[0], e[1]); }
    for (const l of scene.labels || []) { const a = m.ref(l.anchor); if (a && !m.floating(l)) dimPts.push(a); }
    const all = [...ext, ...dimPts];
    if (!all.length) return { svg: "", h: 160, readout: readoutOf(core, scene, values, width, m.items.rec), span: 0, legend: [], notes: [] };
    const body = ext.length ? ext : all;
    const lo = [0, 1, 2].map((i) => Math.min(...body.map((p) => p[i]))), hi = [0, 1, 2].map((i) => Math.max(...body.map((p) => p[i])));
    const span = Math.max(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) || 1, bv = Math.min(span * 0.004, 2);
    const plateH = span * 0.03, margin = span * 0.12;
    const solid = m.items.filter((it) => !it.ghost && it.type !== "arrow" && it.type !== "wire").flatMap(extOf), sb = solid.length ? solid : body;
    const slo = [0, 1].map((i) => Math.min(...sb.map((p) => p[i]))), shi = [0, 1].map((i) => Math.max(...sb.map((p) => p[i])));
    const pw = Math.max(shi[0] - slo[0] + 2 * margin, span * 0.8), pd = Math.max(shi[1] - slo[1] + 2 * margin, span * 0.8); // 얇은 물체도 바탕판은 너무 가늘지 않게
    const plate = { x: (slo[0] + shi[0]) / 2 - pw / 2, y: (slo[1] + shi[1]) / 2 - pd / 2, w: pw, d: pd, r: span * 0.02 };
    const zb = Math.min(...sb.map((p) => p[2])), pad = 26;
    const sheet = isFlat ? sheetOf(all, m.flat, span) : null;
    const fitPts = isFlat ? [...all, ...sheet.corners] : [...all, ...[zb - plateH, zb].flatMap((z) => [[plate.x, plate.y], [plate.x + plate.w, plate.y], [plate.x, plate.y + plate.d], [plate.x + plate.w, plate.y + plate.d]].map(([x, y]) => [x, y, z]))];
    const unitP = { origin: [0, 0], scale: 1, azimuth: view.azimuth, elevation: view.elevation };
    const flat = fitPts.map((p) => k.iso(p, unitP)), xs = flat.map((p) => p[0]), ys = flat.map((p) => p[1]);
    const aspect = (Math.max(...ys) - Math.min(...ys)) / ((Math.max(...xs) - Math.min(...xs)) || 1);
    const h = Math.round(Math.min(440, Math.max(190, (width - 2 * pad) * aspect + 2 * pad + 30)));
    const P = { ...fitProj(fitPts, width, h - 24, pad, view), H: h };
    const base = zb;
    const parts = [];
    parts.push({ layer: 0, key: 0, svg: isFlat ? sheetSvg(sheet, P) : floorSvg(plate, base, plateH, P, span) });
    m.items.forEach((it, n) => {
      const c = centerOf(it);
      const layer = it.ghost ? 2 : it.type === "arrow" ? 3 : it.type === "wire" ? 1 : 1;
      let svg = "";
      try { svg = it.type === "bearing" ? bearingSvg(it, P, bv) : drawItem(it, P, bv, span); } catch (e) { /* 이 부품만 건너뛴다 */ }
      parts.push({ layer, key: k.depthOf(c, P) + (it.type === "wire" ? 0.001 : 0), n, svg });
    });
    parts.sort((a, b) => a.layer - b.layer || a.key - b.key || (a.n ?? 0) - (b.n ?? 0));
    const notes = noteSvg(core, scene, values, m, P, width, h);
    const readout = readoutOf(core, scene, values, width, m.items.rec);
    if (m.items.some((it) => it.type === "coil" && it.turns * 2 > COIL_HALVES)) notes.notes.push("권수 줄여 그림");
    return { svg: parts.map((p) => p.svg).join("") + notes.svg, h, readout, span, P, legend: notes.legend, notes: notes.notes, flat: isFlat };
  }
  // 평면 도식: 평면 축(0·1·2)에 수직으로 마주 보는 방향, 그 판 위 점들을 감싸는 종이(모눈 포함)
  const FLAT_VIEW = [{ azimuth: 0, elevation: 0 }, { azimuth: 90, elevation: 0 }, { azimuth: 90, elevation: 90 }];
  function sheetOf(pts, pa, span) {
    const [u, v] = UV[pa], b = lohi(pts), m = span * 0.08, at = (b[pa][0] + b[pa][1]) / 2;
    const lo = [b[u][0] - m, b[v][0] - m], hi = [b[u][1] + m, b[v][1] + m];
    const pt = (x, y) => { const p = [0, 0, 0]; p[pa] = at; p[u] = x; p[v] = y; return p; };
    return { corners: [pt(lo[0], lo[1]), pt(hi[0], lo[1]), pt(hi[0], hi[1]), pt(lo[0], hi[1])], lo, hi, pt };
  }
  function sheetSvg(sh, P) {
    const k = K(), step = 10 ** Math.floor(Math.log10(Math.max(sh.hi[0] - sh.lo[0], sh.hi[1] - sh.lo[1]) / 4)), grid = [];
    for (const x of steps(Math.ceil(sh.lo[0] / step) * step, sh.hi[0], step)) grid.push(k.pathOf([k.iso(sh.pt(x, sh.lo[1]), P), k.iso(sh.pt(x, sh.hi[1]), P)]));
    for (const y of steps(Math.ceil(sh.lo[1] / step) * step, sh.hi[1], step)) grid.push(k.pathOf([k.iso(sh.pt(sh.lo[0], y), P), k.iso(sh.pt(sh.hi[0], y), P)]));
    return `<path class="si-sheet" d="${k.pathOf(sh.corners.map((q) => k.iso(q, P)), true)}"/><path class="si-grid" d="${grid.join("")}"/>`;
  }
  // 입체 곁에 붙지 못하고 허공을 가리키는 라벨(손잡이 자리)은 지시선 없이 목록으로
  function floatingOf(items, ref, ext) {
    const b = ext.length ? lohi(ext) : null, span = b ? Math.max(...b.map(([lo, hi]) => hi - lo)) || 1 : 1;
    const parts = items.filter((it) => ["loft", "coil", "box", "mesh", "arrow"].includes(it.type)).map((it) => lohi(extOf(it))), aux = items.filter((it) => it.type === "wire").flatMap((it) => it.segs.flat());
    const near = (p) => parts.some((bb) => bb.every(([lo, hi], i) => p[i] >= lo - 0.15 * span && p[i] <= hi + 0.15 * span)) || aux.some((q) => len(sub(q, p)) < 1e-6);
    return (l) => { const a = ref(l.anchor); return !!a && !/notice|note/i.test(String(l.anchor)) && !near(a); };
  }
  function fitProj(pts, w, h, pad, view) {
    const unitP = { origin: [0, 0], scale: 1, azimuth: view.azimuth, elevation: view.elevation };
    const flat = pts.map((p) => K().iso(p, unitP)), xs = flat.map((p) => p[0]), ys = flat.map((p) => p[1]);
    const left = Math.min(...xs), right = Math.max(...xs), up = Math.min(...ys), down = Math.max(...ys);
    const scale = Math.min((w - pad * 2) / (right - left || 1), (h - pad * 2) / (down - up || 1));
    return { origin: [w / 2 - ((left + right) / 2) * scale, 12 + h / 2 - ((up + down) / 2) * scale], scale, azimuth: view.azimuth, elevation: view.elevation };
  }
  function centerOf(it) {
    const e = extOf(it);
    if (it.type === "bearing") return mid(...[extOf(it.outer)[0], extOf(it.outer)[extOf(it.outer).length - 1]]);
    if (!e.length) return [0, 0, 0];
    return mul(e.reduce(add, [0, 0, 0]), 1 / e.length);
  }
  function floorSvg(plate, z, t, P, span) {
    const k = K();
    const out = [`<path class="mf-halo" d="${k.slab(plate, z - t * 2, t, P).fill}"/>`];
    out.push(k.solid(k.slab(plate, z - t, t, P, span * 0.004), { tone: "mid", floor: true }));
    const inset = { x: plate.x + span * 0.012, y: plate.y + span * 0.012, w: plate.w - span * 0.024, d: plate.d - span * 0.024, r: span * 0.01 };
    out.push(k.line(k.onTop(k.roundedPlan(inset), z, P, true), "lo"));
    const s = span * 0.02;
    out.push(k.dots([[plate.x + s, plate.y + s], [plate.x + plate.w - s, plate.y + s], [plate.x + s, plate.y + plate.d - s], [plate.x + plate.w - s, plate.y + plate.d - s]].map(([x, y]) => k.iso([x, y, z], P)), 0.6));
    return out.join("");
  }

  // 치수선·라벨(글자 겹침을 피해 자리를 잡는다). 미확정 값은 점선 테두리·경고색.
  const NARROW = 460; // 이 폭보다 좁으면 그림 위에는 번호 점만 두고 글은 카드 아래 목록으로 내린다
  const isNote = (l, text) => !/\{/.test(String(l.text || "")) && (/notice|note/i.test(String(l.anchor)) || textW(text) > 170);
  function noteSvg(core, scene, values, m, P, width, h) {
    const k = K(), out = [], rects = [], legend = [], notes = [], narrow = width < NARROW;
    const numTag = (pa, text, cls, unknown) => { // 번호 점: 앵커 곁 작은 표, 글은 legend 로
      const n = legend.length + 1;
      legend.push({ n, text, cls, unknown });
      const tag = place(pa[0] + 11, pa[1] - 11, String(n), "si-num", cls + (unknown ? " si-unknown" : "")), r = rects[rects.length - 1];
      const lx = Math.max(r.x, Math.min(r.x + r.w, pa[0])), ly = Math.max(r.y, Math.min(r.y + r.h, pa[1]));
      out.push(k.line(k.pathOf([pa, [lx, ly]]), "mid"), k.dots([pa], 1.5, "hi"), tag);
    };
    const avoid = m.items.rec && !narrow ? m.items.filter((it) => ["loft", "coil", "box", "mesh"].includes(it.type)).map((it) => { const q = extOf(it).map((p) => k.iso(p, P)), pad = it.type === "coil" ? it.wr * k.cam(P).k : 0, x0 = Math.min(...q.map((p) => p[0])) - pad, y0 = Math.min(...q.map((p) => p[1])) - pad; return { x: x0, y: y0, w: Math.max(...q.map((p) => p[0])) + pad - x0, h: Math.max(...q.map((p) => p[1])) + pad - y0 }; }) : [];
    const place = (x, y, text, cls, extra = "", from = null) => { // 겹치면 위아래로 번갈아 찾고, 카드보다 긴 글은 줄이고, 카드 밖이면 안으로. 입체 위면 좌우 바깥으로
      const hh = LABEL_PX + 6, maxW = width - 8;
      while (text.length > 1 && textW(text) + 8 > maxW) text = text.slice(0, -2) + "…";
      const w = textW(text) + 8;
      let rx = Math.max(4, Math.min(width - w - 4, x - w / 2));
      const clampY = (v) => Math.max(4, Math.min(h - hh - 4, v));
      const y1 = clampY(y - hh / 2);
      for (const a of avoid) if (rx < a.x + a.w && rx + w > a.x && y1 < a.y + a.h && y1 + hh > a.y) {
        const L = a.x - w - 6, R = a.x + a.w + 6, okL = L >= 4, okR = R <= width - w - 4, nearL = Math.abs(L + w / 2 - x) <= Math.abs(R + w / 2 - x);
        if ((nearL && okL) || (!nearL && okR)) rx = nearL ? L : R;
        else if (a.y - hh - 2 >= 4) y = a.y - 2 - hh / 2; // 가까운 쪽 옆이 좁으면 입체 위로(건너편으로 지시선을 긋지 않는다)
        else rx = Math.max(4, Math.min(width - w - 4, okL ? L : R));
        break;
      }
      const hit = (ry) => rects.some((r) => rx < r.x + r.w && rx + w > r.x && ry < r.y + r.h && ry + hh > r.y);
      let ry = clampY(y - hh / 2);
      for (let i = 1; i < 16 && hit(ry); i++) {
        const c = [clampY(y - hh / 2 + Math.ceil(i / 2) * (hh + 1) * (i % 2 ? 1 : -1))].find((v) => !hit(v));
        if (c !== undefined) { ry = c; break; }
      }
      rects.push({ x: rx, y: ry, w, h: hh });
      const lead = from && Math.abs(rx + w / 2 - x) > 6 ? k.line(k.pathOf([from, [Math.max(rx, Math.min(rx + w, from[0])), Math.max(ry, Math.min(ry + hh, from[1]))]]), "mid") : "";
      return lead + `<g class="si-tag ${cls}${extra}"><rect x="${k.tenth(rx)}" y="${k.tenth(ry)}" width="${k.tenth(w)}" height="${k.tenth(hh)}" rx="3"/><text x="${k.tenth(rx + w / 2)}" y="${k.tenth(ry + hh / 2 + LABEL_PX * 0.36)}" text-anchor="middle">${esc(text)}</text></g>`;
    };
    for (const d of scene.dims || []) {
      const e = m.dimEnds(d);
      if (!(m.ref(d.a) && m.ref(d.b))) continue;
      let text, unknown = false;
      try { text = core.labelText(scene, d, values); const dd = d.derived && (scene.derived || []).find((x) => x.id === d.derived); unknown = !!(dd && core.deriveOne(dd, values[dd.of]).value === null); } catch (e) { text = d.text; }
      if (!e) { legend.push({ n: legend.length + 1, text, cls: " si-c-text", unknown }); continue; } // 붙일 곳을 못 찾은 치수는 선 없이 목록으로
      const [a, b] = e;
      const t = d.tick ? mul(flip(d.tick), (d.tick_length || 0) / 2) : [0, 0, 0];
      const pa = k.iso(a, P), pb = k.iso(b, P), pm = k.iso(mid(a, b), P);
      out.push(`<g class="si-dim${unknown ? " si-unknown" : ""}">` + k.line(k.pathOf([pa, pb]), "mid", unknown ? " data-dashed" : "") + k.line(k.pathOf([k.iso(sub(a, t), P), k.iso(add(a, t), P)]) + k.pathOf([k.iso(sub(b, t), P), k.iso(add(b, t), P)]), "hi") + k.dots([pa, pb], 1.3, "hi") + `</g>`);
      if (narrow) numTag(pm, text, " si-c-text", unknown);
      else out.push(place(pm[0], pm[1] - 11, text, "si-dimtext", unknown ? " si-unknown" : "", m.items.rec ? pm : null));
    }
    for (const l of scene.labels || []) {
      const a = m.ref(l.anchor);
      if (!a) continue;
      let text;
      try { text = core.labelText(scene, l, values); } catch (e) { text = l.text; }
      if (isNote(l, text)) { notes.push(text); continue; }
      if (m.floating(l)) { legend.push({ n: legend.length + 1, text, cls: ` si-c-${classColor(l.color)}`, unknown: false }); continue; }
      const pa = k.iso(a, P), w = textW(text) + 8;
      if (narrow) { numTag(pa, text, ` si-c-${classColor(l.color)}`, false); continue; }
      const side = pa[0] > width * 0.62 ? -1 : 1;
      const tx = pa[0] + side * (w / 2 + 10), ty = pa[1] - 16;
      const tag = place(tx, ty, text, "si-label", ` si-c-${classColor(l.color)}`), r = rects[rects.length - 1];
      const lx = Math.max(r.x, Math.min(r.x + r.w, pa[0])), ly = Math.max(r.y, Math.min(r.y + r.h, pa[1]));
      out.push(k.line(k.pathOf([pa, [lx, ly]]), "mid"), k.dots([pa], 1.5, "hi"), tag);
    }
    return { svg: out.join(""), legend, notes };
  }
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  function readoutOf(core, scene, values, width, rec) {
    if (rec) { // 알아본 장면: 치수·라벨에 보이는 값(이름 값 단위) 앞 둘만, 숫자는 core.formatValue 로. 손잡이 좌표는 안 쓴다
      const seen = [], keys = [...(scene.dims || []), ...(scene.labels || []).filter((l) => /\{value\}/.test(String(l.text || "")))].map((x) => x.key).filter((x) => typeof x === "string" && scene.keys && scene.keys[x]);
      for (const key of keys) if (!seen.includes(key)) seen.push(key);
      const one = (key) => { const spec = scene.keys[key]; try { return `${spec.label ? spec.label + " " : ""}${core.formatValue(spec, values[key])}${spec.unit ? " " + spec.unit : ""}`; } catch (e) { return ""; } };
      const shown = seen.map(one).filter(Boolean).slice(0, 2);
      return shown.length === 2 && textW(shown.join(" · ")) > width * 0.55 ? shown[0] : shown.join(" · ");
    }
    const ks = Object.entries(scene.keys || {}).slice(0, 2);
    const one = ([key, spec], named) => { try { return `${named && spec.label ? spec.label + " " : ""}${core.formatValue(spec, values[key])}${spec.unit ? " " + spec.unit : ""}`; } catch (e) { return ""; } };
    const named = ks.map((e) => one(e, true)).filter(Boolean).join(" · ");
    return textW(named) <= width * 0.55 ? named : ks.map((e) => one(e, false)).filter(Boolean).join(" · ");
  }

  /** 인쇄 그림 아래에 붙일 목록(화면은 카드 아래 목록으로 내린 치수·라벨). 고정 폭에서 잘리지 않게 글자 폭으로 줄을 나눈다.
   *  글자 크기는 css(.si-printleg) 와 같은 한 값(LEG_PX)으로 재고 그린다. 한 항목은 최대 2줄(넘으면 말줄임), 목록은 최대 12줄(넘으면 마지막 줄 `… 외 N개`). */
  const LEG_PX = 12, LEG_MAX_LINES = 12, LEG_ITEM_LINES = 2;
  function printLegend(legend, y0, width) {
    const lh = LEG_PX + 5, legW = (s) => (textW(s) * LEG_PX) / LABEL_PX, room = width - 20;
    const wrap = (e) => {
      const lines = [];
      let cur = `${e.n}  `;
      for (const ch of `${e.text}`) { if (legW(cur + ch) > room && cur.trim()) { lines.push(cur); cur = "     "; } cur += ch; }
      lines.push(cur);
      if (lines.length > LEG_ITEM_LINES) { let t = lines[LEG_ITEM_LINES - 1]; while (t.length > 5 && legW(t + "…") > room) t = t.slice(0, -1); lines.length = LEG_ITEM_LINES; lines[LEG_ITEM_LINES - 1] = t + "…"; }
      return lines.map((text) => ({ text, cls: `${e.cls || ""}${e.unknown ? " si-unknown" : ""}` }));
    };
    const all = legend.map(wrap);
    let rows = all.flat();
    if (rows.length > LEG_MAX_LINES) {
      rows = [];
      let used = 0;
      for (const ls of all) { if (rows.length + ls.length > LEG_MAX_LINES - 1) break; rows.push(...ls); used++; }
      rows.push({ text: `… 외 ${all.length - used}개`, cls: "" });
    }
    let y = y0 + 6 + LEG_PX;
    const out = rows.map((r) => { const t = `<text class="si-printleg${r.cls}" x="8" y="${y}" xml:space="preserve">${esc(r.text)}</text>`; y += lh; return t; });
    return { svg: out.join(""), h: rows.length ? y - y0 : 0 };
  }

  // ---- 5. 카드(제목·힌트·실시간 값·보기 단추·끌어 돌리기·부드러운 움직임·인쇄용 PNG)
  const VIEW_NAMES = [["iso", "등각"], ["front", "정면"], ["side", "옆면"], ["top", "윗면"]];
  const make = (doc, tag, cls, text) => { const n = doc.createElement(tag); if (cls) n.className = cls; if (text !== undefined) n.textContent = text; return n; };
  // 인쇄 PNG(PDF 에 실린다)는 화면 테마·대표색과 무관하게 종이 값으로 굽는다(R0660 W1·R0662): 이 변수 한 벌을 인라인으로 건 감싸개(.mf) 안에서 그린다.
  // 기구 그림(selector3d.js mountMech)과 이 틀의 PNG 가 같은 한 벌을 쓴다. 화면의 --ok·--current·--primary·--acc-ink 등을 읽으면 어둡게·밝게·앱 색이 PDF 로 샌다.
  // 값은 print.css 의 :root[data-paper](종이)와 같은 이름 중 --card·--text·--primary·--primary-ink·--border-strong·--ok·--ok-ink·--warn-ink·--current 는 같은 값이고, 다른 것은 둘이다:
  // --bg 는 #f4f5f6(print.css 는 #fff), --font-mono 는 일반 monospace(print.css 는 Consolas 계열). --mf-* 는 mechanism_figure.css `.mf` 의 종이 식에 card #fff·bg #f4f5f6·primary #245fca·text #1e2124 를 넣어 푼 값이다.
  const PAPER = { "--card": "#fff", "--bg": "#f4f5f6", "--text": "#1e2124", "--primary": "#245fca", "--primary-ink": "#245fca", "--border-strong": "#8a8886", "--font-mono": "monospace",
    "--ok": "#2c6b46", "--ok-ink": "#2c6b46", "--warn-ink": "#815b16", "--current": "#b9771b",
    "--mf-paper": "#fff", "--mf-body": "color-mix(in srgb, #000 9%, #fff)", "--mf-top": "#f4f5f6", "--mf-lit": "#245fca", "--mf-lit-body": "color-mix(in srgb, #245fca 16%, #fff)", "--mf-lit-top": "color-mix(in srgb, #245fca 26%, #f4f5f6)", "--mf-lit-shade": "color-mix(in srgb, #245fca 14%, #fff)",
    "--mf-shade-0": "color-mix(in srgb, #000 22%, #fff)", "--mf-shade-1": "color-mix(in srgb, #000 15%, #fff)", "--mf-shade-2": "color-mix(in srgb, #000 9%, #fff)", "--mf-shade-3": "color-mix(in srgb, #000 4%, #fff)",
    "--mf-hi": "#1e2124", "--mf-mid": "color-mix(in srgb, #1e2124 55%, #fff)", "--mf-lo": "color-mix(in srgb, #1e2124 32%, #fff)", "--mf-faint": "color-mix(in srgb, #1e2124 16%, #fff)", "--mf-floor": "#f4f5f6", "--mf-halo": ".28" };
  /** 인쇄 PNG 를 굽는 숨은 감싸개의 style 글: 화면 밖에 두고 종이 변수를 인라인으로 건다. */
  const PAPER_STYLE = "position:absolute;left:-99999px;top:0;visibility:hidden;margin:0;" + Object.entries(PAPER).map(([k, v]) => k + ":" + v).join(";");
  const STYLE_PROPS = ["fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-dasharray", "opacity", "fill-opacity", "fill-rule", "paint-order", "font-size", "font-family", "font-weight", "text-anchor"];

  /** 지금 화면의 SVG 를 계산된 색까지 풀어 PNG data URL 로(비동기). 브라우저 밖에서는 null. */
  function rasterize(svg, w, h) {
    const view = svg.ownerDocument && svg.ownerDocument.defaultView;
    if (!view || !view.Image || !svg.cloneNode || !svg.querySelectorAll) return Promise.resolve(null);
    const clone = svg.cloneNode(true), src = svg.querySelectorAll("*"), dst = clone.querySelectorAll("*");
    src.forEach((el, i) => { const cs = view.getComputedStyle(el); dst[i].setAttribute("style", STYLE_PROPS.map((p) => `${p}:${cs.getPropertyValue(p)}`).join(";")); if (el.classList.contains("mf-halo")) dst[i].remove(); });
    const bg = view.getComputedStyle(svg.parentNode || svg).backgroundColor;
    clone.setAttribute("xmlns", NS);
    clone.setAttribute("width", w);
    clone.setAttribute("height", h);
    clone.insertAdjacentHTML("afterbegin", `<rect width="${w}" height="${h}" fill="${bg}"/>`);
    return new Promise((resolve) => {
      const img = new view.Image();
      img.onload = () => { try { const c = svg.ownerDocument.createElement("canvas"); c.width = w * 2; c.height = h * 2; c.getContext("2d").drawImage(img, 0, 0, c.width, c.height); resolve(c.toDataURL("image/png")); } catch (e) { resolve(null); } };
      img.onerror = () => resolve(null);
      img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new view.XMLSerializer().serializeToString(clone));
    });
  }

  /**
   * 도식 카드. scene 은 mdscene/1(keys.value 가 처음 값), core 는 scene/core.js.
   * 반환 {node, set(값들, {instant}), setView(이름), png(), svgText(), destroy()}.
   */
  function mount(doc, core, scene, opts = {}) {
    const win = doc.defaultView || root;
    const card = make(doc, "figure", "mf si");
    card.setAttribute("data-sel", "1");
    const plate = make(doc, "div", "mf-plate");
    const corners = make(doc, "div", "mf-corners");
    const corner = (name, text) => { const n = make(doc, "span", "mf-corner", text); n.setAttribute("data-corner", name); return n; };
    const title = String(scene.title || "도식");
    const titleEl = corner("title", title);
    titleEl.setAttribute("title", title);
    const readout = corner("readout", "");
    const hintEl = corner("hint", "끌어서 돌리기 · 개략");
    corners.append(corner("fig", "선정기"), titleEl, hintEl, readout);
    const svg = doc.createElementNS ? doc.createElementNS(NS, "svg") : make(doc, "svg");
    svg.setAttribute("class", "mf-svg si-svg");
    svg.setAttribute("role", "img");
    svg.setAttribute("tabindex", "0");
    const labelOf = (flat) => `${title} ${flat ? "평면 도식 (개략)" : "등각 도식 (개략, 방향키로 돌림)"}`;
    svg.setAttribute("aria-label", labelOf(false));
    plate.append(corners, svg);
    const ctl = make(doc, "div", "mf-ctl si-views");
    ctl.setAttribute("role", "group");
    ctl.setAttribute("aria-label", "보기 바꾸기");
    const views = (scene.camera && scene.camera.views) || {};
    const buttons = VIEW_NAMES.filter(([name]) => views[name]).map(([name, label]) => { const b = make(doc, "button", "mf-play", label); b.type = "button"; b.setAttribute("aria-pressed", "false"); b.setAttribute("data-view", name); ctl.append(b); return b; });
    const noteEl = make(doc, "p", "si-notes"), legendEl = make(doc, "ol", "si-legend");
    noteEl.hidden = legendEl.hidden = true;
    card.append(plate, noteEl, legendEl, ctl);

    const reduce = !!(win.matchMedia && win.matchMedia("(prefers-reduced-motion: reduce)").matches);
    const raf = !reduce && typeof win.requestAnimationFrame === "function";
    const keyValues = () => core.valuesOf(scene);
    const S = { cur: keyValues(), tgt: keyValues(), az: 0, el: 30, taz: 0, tel: 30, view: "iso", width: opts.width || 480, frame: 0, last: 0, timer: 0, png: null, dead: false, h: 200 };
    const aim = (name) => { const a = angles(views[name] || views.iso || [0.75, -1, 0.7]); S.view = name; S.taz = a.azimuth; S.tel = a.elevation; };
    aim("iso");
    S.az = S.taz; S.el = S.tel;

    const draw = () => {
      const r = render(core, scene, S.cur, { azimuth: S.az, elevation: S.el }, S.width);
      S.h = r.h; S.flat = r.flat;
      ctl.hidden = !!r.flat; hintEl.textContent = r.flat ? "평면 도식 · 개략" : "끌어서 돌리기 · 개략";
      svg.setAttribute("data-flat", r.flat ? "1" : "0");
      svg.setAttribute("aria-label", labelOf(!!r.flat));
      svg.setAttribute("viewBox", `0 0 ${S.width} ${r.h}`);
      svg.innerHTML = r.svg;
      readout.textContent = r.readout;
      const nt = r.notes.join(" · "), lg = JSON.stringify(r.legend);
      if (noteEl.textContent !== nt) { noteEl.textContent = nt; noteEl.hidden = !nt; }
      if (legendEl.getAttribute("data-k") !== lg) {
        legendEl.setAttribute("data-k", lg);
        legendEl.hidden = !r.legend.length;
        legendEl.textContent = "";
        for (const e of r.legend) { const li = make(doc, "li", `si-leg${e.cls}${e.unknown ? " si-unknown" : ""}`); li.append(make(doc, "b", "", String(e.n)), make(doc, "span", "", " " + e.text)); legendEl.append(li); }
      }
      buttons.forEach((b) => b.setAttribute("aria-pressed", String(b.getAttribute("data-view") === S.view)));
    };
    const printPng = async () => { // 인쇄용: 폭 고정·넓은 배치로, 화면에 보이는 중간값이 아니라 목표값·목표 방향으로 따로 그린다
      const r = render(core, scene, S.tgt, { azimuth: S.taz, elevation: S.tel }, PRINT_W);
      const ps = doc.createElementNS ? doc.createElementNS(NS, "svg") : make(doc, "svg");
      ps.setAttribute("class", "mf-svg si-svg si-print");
      const lg = printLegend(r.legend, r.h, PRINT_W), H = r.h + lg.h; // 화면에서 목록으로 내린 치수도 인쇄 그림 아래에 싣는다
      ps.setAttribute("viewBox", `0 0 ${PRINT_W} ${H}`);
      ps.innerHTML = r.svg + lg.svg;
      const wrap = make(doc, "figure", "mf"), paper = make(doc, "div", "mf-plate"); // 종이 변수 감싸개: 화면 테마·대표색을 안 읽는다
      wrap.setAttribute("style", PAPER_STYLE);
      paper.append(ps);
      wrap.append(paper);
      card.append(wrap);
      try { return await (opts.rasterize || rasterize)(ps, PRINT_W, H); } finally { wrap.remove(); }
    };
    const settle = () => { // 움직임이 끝나면 인쇄용 PNG 를 한 번 만든다(스냅샷은 동기라 미리 만들어 둔다)
      if (S.timer) win.clearTimeout(S.timer);
      S.timer = win.setTimeout(async () => { S.timer = 0; if (S.dead) return; const p = await printPng(); if (!S.dead && p) S.png = p; }, 120);
    };
    const near = () => Object.keys(S.tgt).every((k) => Math.abs(S.tgt[k] - S.cur[k]) < 1e-3 * (Math.abs(S.tgt[k]) + 1)) && Math.abs(fold(S.taz - S.az)) < 0.05 && Math.abs(S.tel - S.el) < 0.05;
    const tick = (now) => {
      S.frame = 0;
      if (S.dead) return;
      const dt = S.last ? Math.min((now - S.last) / 1000, 1 / 20) : 1 / 60;
      S.last = now;
      const f = 1 - Math.exp(-dt / 0.14);
      for (const k of Object.keys(S.tgt)) S.cur[k] += (S.tgt[k] - S.cur[k]) * f;
      S.az += fold(S.taz - S.az) * f; S.el += (S.tel - S.el) * f;
      if (near()) { Object.assign(S.cur, S.tgt); S.az = S.taz; S.el = S.tel; draw(); S.last = 0; settle(); return; }
      draw();
      S.frame = win.requestAnimationFrame(tick);
    };
    const go = (instant) => {
      if (S.dead) return;
      if (instant || !raf) { Object.assign(S.cur, S.tgt); S.az = S.taz; S.el = S.tel; draw(); settle(); return; }
      if (!S.frame) S.frame = win.requestAnimationFrame(tick);
    };
    buttons.forEach((b) => b.addEventListener("click", () => { aim(b.getAttribute("data-view")); go(false); }));
    // 끌어서 돌리기(가로 = 방위, 세로 = 고도), 방향키도 같다
    let drag = null;
    const turn = (daz, del) => { if (S.flat) return; S.view = ""; S.taz = S.az = (S.az + daz) % 360; S.tel = S.el = Math.min(88, Math.max(4, S.el + del)); draw(); settle(); };
    svg.addEventListener("pointerdown", (e) => { drag = { x: e.clientX, y: e.clientY }; if (svg.setPointerCapture) { try { svg.setPointerCapture(e.pointerId); } catch (x) { /* 가짜 포인터 */ } } });
    svg.addEventListener("pointermove", (e) => { if (!drag) return; turn((e.clientX - drag.x) * 0.5, (e.clientY - drag.y) * 0.4); drag = { x: e.clientX, y: e.clientY }; });
    const end = () => { drag = null; };
    svg.addEventListener("pointerup", end);
    svg.addEventListener("pointercancel", end);
    svg.addEventListener("keydown", (e) => { const m = { ArrowLeft: [-6, 0], ArrowRight: [6, 0], ArrowUp: [0, 4], ArrowDown: [0, -4] }[e.key]; if (m && !S.flat) { e.preventDefault(); turn(...m); } });

    let ro = null;
    if (win.ResizeObserver) ro = new win.ResizeObserver(() => { const w = Math.round(plate.clientWidth - 8); if (w > 120 && Math.abs(w - S.width) > 1) { S.width = w; draw(); settle(); } });
    if (ro) ro.observe(plate);
    draw();
    settle();
    return {
      node: card,
      set(values, { instant = false } = {}) { for (const [k, v] of Object.entries(values || {})) if (finite(v) && k in S.tgt) S.tgt[k] = v; go(instant); },
      setView(name) { if (views[name]) { aim(name); go(false); } },
      png: () => S.png,
      pngNow: async () => { if (S.timer) { win.clearTimeout(S.timer); S.timer = 0; } if (S.dead) return null; const p = await printPng(); if (p) S.png = p; return S.png; },
      svgText: () => svg.innerHTML,
      destroy() { S.dead = true; if (S.frame && win.cancelAnimationFrame) win.cancelAnimationFrame(S.frame); if (S.timer) win.clearTimeout(S.timer); if (ro) ro.disconnect(); card.remove(); },
    };
  }

  const api = { build, render, angles, mount, extOf, ringStats, rasterize, attachDims, printLegend, PAPER_STYLE };
  if (root.padSelectorIso === undefined) root.padSelectorIso = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
