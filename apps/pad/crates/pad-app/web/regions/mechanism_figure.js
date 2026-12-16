// 기구 도식(W3-7, 메커니즘북 anatomy 식 도식). 슬라이더 크랭크·4절 링크·기어열을 등각 투영의 실물 모양(부품·네 단계 음영·그리는 순서)으로 그리고, 제목·힌트·실시간 값이 있는 카드에 담는다.
// 출처: anatomy 스킬(MIT, Copyright (c) 2026 Ryan) kit/iso-kit.mjs 의 카메라·extrude(네 단계 음영)·fitProjection 을 필요한 만큼만 옮김 — 고지는 docs/licenses.md.
// 규칙: 엔진 숫자(report.input·values)가 자세를 정한다. 입력 각을 움직일 때만 링크 길이로 하는 기하 맞춤(원-원 교점)을 화면용으로 쓰고, 그 값은 '≈' 로 표시한다(카탈로그 식이 아님, 엔진 값이 아님).
// 기구가 늘면 FIGURES 에 kind 하나를 더한다: { sample(model) → 외곽 점, parts(model, P, t) → [{layer, key, svg}], status(model, t, moved) → 글 }.
(function (root) {
  "use strict";
  const RAD = Math.PI / 180;
  const NS = "http://www.w3.org/2000/svg";
  const SHADES = 4;

  // ---- 카메라(kit/iso-kit.mjs). 월드 x·y 는 바닥, z 는 위.
  const UNIT = Math.sqrt(1.6);
  const cam = (P) => { const a = P.azimuth * RAD, e = P.elevation * RAD; return { sinA: Math.sin(a), cosA: Math.cos(a), sinE: Math.sin(e), cosE: Math.cos(e), k: P.scale * UNIT }; };
  function iso([x, y, z], P) {
    const c = cam(P);
    return [P.origin[0] + (x * c.sinA - y * c.cosA) * c.k, P.origin[1] + ((x * c.cosA + y * c.sinA) * c.sinE - z * c.cosE) * c.k];
  }
  const depthOf = ([x, y, z], P) => { const c = cam(P); return (x * c.cosA + y * c.sinA) * c.cosE + z * c.sinE; };
  function fitProjection(points, width, height, pad, azimuth = 40, elevation = 30) {
    const unit = { origin: [0, 0], scale: 1, azimuth, elevation };
    const flat = points.map((p) => iso(p, unit));
    const xs = flat.map((p) => p[0]), ys = flat.map((p) => p[1]);
    const left = Math.min(...xs), right = Math.max(...xs), up = Math.min(...ys), down = Math.max(...ys);
    const scale = Math.min((width - pad * 2) / (right - left || 1), (height - pad * 2) / (down - up || 1));
    return { origin: [width / 2 - ((left + right) / 2) * scale, height / 2 - ((up + down) / 2) * scale], scale, azimuth, elevation };
  }
  const tenth = (v) => { const t = (Math.round(v * 10) / 10).toFixed(1).replace(/\.0$/, ""); return t === "-0" ? "0" : t; };
  const pathOf = (pts, closed) => (pts.length ? pts.map(([x, y], i) => `${i ? "L" : "M"}${tenth(x)} ${tenth(y)}`).join("") + (closed ? "Z" : "") : "");
  const onTop = (pts, z, P, closed) => pathOf(pts.map(([x, y]) => iso([x, y, z], P)), closed);
  const segment = (a, b, P) => pathOf([iso(a, P), iso(b, P)]);
  const circleRing = (cx, cy, r, steps = 32) => Array.from({ length: steps }, (_, s) => { const a = (s / steps) * Math.PI * 2; return [cx + r * Math.cos(a), cy + r * Math.sin(a)]; });
  const ringTop = (cx, cy, r, z, P, steps = 28) => onTop(circleRing(cx, cy, r, steps), z, P, true);
  function roundedPlan({ x, y, w, d, r }, steps = 6) {
    const rad = Math.max(0, Math.min(r, w / 2, d / 2));
    const out = [];
    for (const [cx, cy, start] of [[x + w - rad, y + rad, -90], [x + w - rad, y + d - rad, 0], [x + rad, y + d - rad, 90], [x + rad, y + rad, 180]]) {
      const n = rad > 0 ? steps : 0;
      for (let s = 0; s <= n; s++) { const a = (start + (n ? (90 * s) / n : 45)) * RAD; out.push([cx + rad * Math.cos(a), cy + rad * Math.sin(a)]); }
    }
    return out;
  }
  // 두 중심 a·b 를 잇는 반지름 r 의 길쭉한 링크 판(위에서 본 모양, 반시계 방향).
  function capsuleRing(a, b, r, steps = 8) {
    const th = Math.atan2(b[1] - a[1], b[0] - a[0]);
    const out = [];
    for (let s = 0; s <= steps; s++) { const t = th - Math.PI / 2 + (s / steps) * Math.PI; out.push([b[0] + r * Math.cos(t), b[1] + r * Math.sin(t)]); }
    for (let s = 0; s <= steps; s++) { const t = th + Math.PI / 2 + (s / steps) * Math.PI; out.push([a[0] + r * Math.cos(t), a[1] + r * Math.sin(t)]); }
    return out;
  }

  // ---- 입체(kit extrude): 바깥선·접힌 선·윗면·네 단계 옆면 음영.
  function signedArea(pts) { let a = 0; for (let i = 0; i < pts.length; i++) { const [ax, ay] = pts[i], [bx, by] = pts[(i + 1) % pts.length]; a += ax * by - bx * ay; } return a / 2; }
  const oriented = (pts) => (signedArea(pts) < 0 ? [...pts].reverse() : pts);
  function convexHull(points) {
    const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    if (sorted.length < 3) return sorted;
    const cross = (o, a, b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    const lower = [], upper = [];
    for (const p of sorted) { while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], p) <= 0) lower.pop(); lower.push(p); }
    for (let i = sorted.length - 1; i >= 0; i--) { const p = sorted[i]; while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], p) <= 0) upper.pop(); upper.push(p); }
    return [...lower.slice(0, -1), ...upper.slice(0, -1)];
  }
  function runsOf(flags, want) {
    const n = flags.length, runs = [];
    const start = flags.findIndex((f, i) => f !== flags[(i + n - 1) % n]);
    if (start < 0) return flags[0] === want ? [Array.from({ length: n + 1 }, (_, i) => i % n)] : [];
    let run = null;
    for (let s = 0; s < n; s++) {
      const i = (start + s) % n;
      if (flags[i] === want) { if (!run) run = [i]; run.push((i + 1) % n); } else if (run) { runs.push(run); run = null; }
    }
    if (run) runs.push(run);
    return runs;
  }
  // axis: "z"(기본, 위로 솟음) · "x" · "y" — 고리는 그 축에 수직인 면의 (u,v) 점이다(x 축이면 (y,z), y 축이면 (x,z)). 가까운 쪽 마개가 top.
  function extrude(ring, z, height, P, { convex = true, bevel = 0, axis = "z" } = {}) {
    const n = ring.length, ccw = signedArea(ring) > 0, c = cam(P);
    const V = [c.cosA * c.cosE, c.sinA * c.cosE, c.sinE];
    const M = axis === "x" ? (u, v, a) => [a, u, v] : axis === "y" ? (u, v, a) => [u, a, v] : (u, v, a) => [u, v, a];
    const near = axis === "z" || V[axis === "x" ? 0 : 1] > 0 ? z + height : z, far = near === z ? z + height : z;
    const normals = ring.map(([ax, ay], i) => {
      const [bx, by] = ring[(i + 1) % n];
      const dx = bx - ax, dy = by - ay, len = Math.hypot(dx, dy) || 1;
      return ccw ? [dy / len, -dx / len] : [-dy / len, dx / len];
    });
    const n3 = (nu, nv) => (axis === "x" ? [0, nu, nv] : axis === "y" ? [nu, 0, nv] : [nu, nv, 0]);
    const facing = normals.map(([nu, nv]) => { const q = n3(nu, nv); return q[0] * V[0] + q[1] * V[1] + q[2] * V[2] > 1e-9; });
    const top = ring.map(([u, v]) => iso(M(u, v, near), P));
    const bottom = ring.map(([u, v]) => iso(M(u, v, far), P));
    const outline = [], crease = [];
    for (const run of runsOf(facing, false)) outline.push(pathOf(run.map((i) => top[i])));
    for (const run of runsOf(facing, true)) { crease.push(pathOf(run.map((i) => top[i]))); if (height > 0) outline.push(pathOf(run.map((i) => bottom[i]))); }
    if (height > 0) for (let i = 0; i < n; i++) if (facing[(i + n - 1) % n] !== facing[i]) outline.push(pathOf([top[i], bottom[i]]));
    let fill;
    if (convex) fill = pathOf(convexHull([...top, ...bottom]), true);
    else {
      const parts = [pathOf(oriented(top), true), pathOf(oriented(bottom), true)];
      for (let i = 0; i < n; i++) if (facing[i]) { const j = (i + 1) % n; parts.push(pathOf(oriented([top[i], top[j], bottom[j], bottom[i]]), true)); }
      fill = parts.join("");
    }
    const shades = Array.from({ length: SHADES }, () => []);
    if (height > 0) {
      const lz = axis === "z" ? 0 : 0.5, ll = Math.hypot(1, lz), L = [-c.sinA / ll, c.cosA / ll, lz / ll];
      for (let i = 0; i < n; i++) {
        if (!facing[i]) continue;
        const q = n3(...normals[i]);
        const shade = Math.min(SHADES - 1, Math.max(0, Math.floor(((q[0] * L[0] + q[1] * L[1] + q[2] * L[2] + 1) / 2) * SHADES)));
        const j = (i + 1) % n;
        shades[shade].push(pathOf(oriented([top[i], top[j], bottom[j], bottom[i]]), true));
      }
    }
    let bev = "";
    if (bevel > 0) {
      const inset = ring.map(([x, y], i) => {
        const [ax, ay] = normals[(i + n - 1) % n], [bx, by] = normals[i];
        const mx = ax + bx, my = ay + by, len = Math.hypot(mx, my) || 1;
        return [x - (mx / len) * bevel, y - (my / len) * bevel];
      });
      const insetTop = inset.map(([u, v]) => iso(M(u, v, near), P));
      bev = runsOf(facing, true).map((run) => pathOf([top[run[0]], ...run.slice(1, -1).map((i) => insetTop[i]), top[run[run.length - 1]]])).join("");
    }
    return { fill, outline: outline.join(""), crease: crease.join(""), top: pathOf(oriented(top), true), shades: shades.map((p) => p.join("")), bevel: bev };
  }
  const cylA = (axis, cu, cv, r, a, h, P, steps = 28, bevel = 0) => extrude(circleRing(cu, cv, r, steps), a, h, P, { axis, bevel });
  const slab = (plan, z, h, P, bevel = 0) => extrude(roundedPlan(plan), z, h, P, { bevel });
  const cyl = (cx, cy, r, z, h, P, steps = 28, bevel = 0) => extrude(circleRing(cx, cy, r, steps), z, h, P, { bevel });

  // ---- SVG 조각. 클래스는 mechanism_figure.css 의 .mf-* (패드 토큰에서 네 단계 음영을 만든다).
  const line = (d, tone = "lo", extra = "") => (d ? `<path class="mf-line" data-tone="${tone}"${extra} d="${d}"/>` : "");
  const dots = (pts, size = 0.5, tone = "mid") => `<g class="mf-dots" data-tone="${tone}">${pts.map(([x, y]) => `<circle cx="${tenth(x)}" cy="${tenth(y)}" r="${size}"/>`).join("")}</g>`;
  function solid(p, { tone = "hi", crease = "faint", lit = false, halo = false, floor = false, teeth = false, inner = "" } = {}) {
    const out = [];
    if (halo) out.push(`<path class="mf-halo" d="${p.fill}"/>`);
    out.push(`<path class="mf-fill" d="${p.fill}"/>`);
    p.shades.forEach((d, s) => { if (d) out.push(`<path class="mf-shade" data-shade="${s}" d="${d}"/>`); });
    out.push(`<path class="mf-top" d="${p.top}"/>`);
    if (crease !== "none" && p.crease) out.push(line(p.crease, crease, ' data-crease=""'));
    if (crease !== "none" && p.bevel) out.push(line(p.bevel, crease));
    if (inner) out.push(inner);
    out.push(line(p.outline, tone, ' data-edge=""'));
    return `<g class="mf-solid"${lit ? " data-lit" : ""}${floor ? " data-floor" : ""}${teeth ? " data-teeth" : ""}>${out.join("")}</g>`;
  }
  const part = (layer, key, svg) => ({ layer, key, svg });
  const knurl = (cx, cy, r, z0, z1, count, P) => {
    const c = cam(P), out = [];
    for (let i = 0; i < count; i++) {
      const a = (i / count) * Math.PI * 2, nx = Math.cos(a), ny = Math.sin(a);
      if (nx * c.cosA + ny * c.sinA < 0.15) continue;
      out.push(segment([cx + r * nx, cy + r * ny, z0 + 0.4], [cx + r * nx, cy + r * ny, z1 - 0.4], P));
    }
    return out.join("");
  };

  // ---- 바탕 판: 그림자·발·모서리 나사·안쪽 줄·눈금자(mm 10마다).
  function plate(box, P) {
    const H = 6, F = 4;
    const out = [`<path class="mf-halo" d="${slab(box, -H - F, H, P).fill}"/>`];
    const corners = [[box.x + 16, box.y + 16], [box.x + box.w - 16, box.y + 16], [box.x + 16, box.y + box.d - 16], [box.x + box.w - 16, box.y + box.d - 16]];
    for (const [x, y] of [...corners].sort((a, b) => depthOf([a[0], a[1], 0], P) - depthOf([b[0], b[1], 0], P))) {
      out.push(solid(cyl(x, y, 6, -H - F, 1.4, P, 24), { tone: "lo" }), solid(cyl(x, y, 4.6, -H - F + 1.4, F - 1.4, P, 24), { tone: "mid" }));
    }
    out.push(solid(slab(box, -H, H, P, 1.4), { tone: "mid", floor: true }));
    const inset = { x: box.x + 5, y: box.y + 5, w: box.w - 10, d: box.d - 10, r: 3 };
    out.push(line(onTop(roundedPlan(inset), 0, P, true), "lo"));
    const screws = [[box.x + 9, box.y + 9], [box.x + box.w - 9, box.y + 9], [box.x + 9, box.y + box.d - 9], [box.x + box.w - 9, box.y + box.d - 9]];
    out.push(line(screws.map(([x, y]) => ringTop(x, y, 2, 0, P, 14)).join(""), "lo"), dots(screws.map(([x, y]) => iso([x, y, 0], P)), 0.5));
    const strip = { x: box.x + 18, y: box.y + 11, w: box.w - 36, d: 6, r: 1 };
    out.push(solid(slab(strip, 0, 0.6, P), { tone: "lo", crease: "none" }));
    const minor = [], major = [];
    for (let at = Math.ceil(strip.x / 10) * 10, i = Math.round(at / 10); at <= strip.x + strip.w; at += 10, i++) (i % 5 === 0 ? major : minor).push(segment([at, strip.y, 0.6], [at, strip.y + (i % 5 === 0 ? 3.6 : 2.2), 0.6], P));
    out.push(line(minor.join(""), "lo"), line(major.join(""), "mid"));
    return part(0, 0, out.join(""));
  }
  // 입력 각 눈금(10°마다, 30°마다 굵게). 0° 는 +x, 반시계.
  function angleScale(c, r, P) {
    const minor = [], major = [];
    for (let a = 0; a < 360; a += 10) {
      const big = a % 30 === 0, x = Math.cos(a * RAD), y = Math.sin(a * RAD), len = big ? 4.2 : 2.4;
      (big ? major : minor).push(segment([c[0] + x * (r - len), c[1] + y * (r - len), 0], [c[0] + x * r, c[1] + y * r, 0], P));
    }
    return part(0, 1, line(ringTop(c[0], c[1], r, 0, P, 72), "lo") + line(minor.join(""), "lo") + line(major.join(""), "mid"));
  }
  // 베어링 기둥: 받침 플랜지·기둥·나사 구멍 고리.
  function post(c, r, h, P, layer, key) {
    return part(layer, key, solid(cyl(c[0], c[1], r + 3.2, 0, 2, P, 32, 0.4), { tone: "lo" }) + solid(cyl(c[0], c[1], r, 2, h - 2, P, 28), { tone: "mid" }) + line(ringTop(c[0], c[1], r * 0.45, h, P, 16), "lo") + line(ringTop(c[0], c[1], r - 1.2, h, P, 28), "faint"));
  }
  // 링크 판 하나: 길쭉한 판·양 끝 핀 구멍·가운데 홈.
  function bar(a, b, r, z, h, P, o = {}) {
    const ring = capsuleRing(a, b, r);
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1, ux = (b[0] - a[0]) / len, uy = (b[1] - a[1]) / len;
    const g = r * 0.45 + 1.8;
    const groove = len > 2 * g + 2 ? line(onTop([[a[0] + ux * g, a[1] + uy * g], [b[0] - ux * g, b[1] - uy * g]], z + h, P), "faint") : "";
    const inner = line(ringTop(a[0], a[1], r * 0.45, z + h, P, 16) + ringTop(b[0], b[1], r * 0.45, z + h, P, 16), "lo") + groove;
    return solid(extrude(ring, z, h, P, { bevel: 0.7 }), { tone: o.tone || "hi", lit: o.lit, inner });
  }
  // 핀: 링크 사이 와셔(z0..z1)와 머리(z1..z1+2) — 머리는 구멍 위에 얹힌다.
  const washer = (c, z0, z1, P, r = 3.1) => solid(cyl(c[0], c[1], r, z0, z1 - z0, P, 20, 0.3), { tone: "mid", crease: "none" });
  const head = (c, z, P, r = 3.4) => solid(cyl(c[0], c[1], r, z, 2, P, 22, 0.4), { tone: "mid" }) + line(segment([c[0] - r * 0.55, c[1], z + 2], [c[0] + r * 0.55, c[1], z + 2], P), "lo") + dots([iso([c[0], c[1], z + 2], P)], 0.4, "hi");

  // ---- 기하 맞춤(화면용): 링크 길이로 두 원의 교점을 찾는다. 카탈로그 식이 아니고 엔진 값을 대신하지 않는다.
  function sliderPose(i, theta, sign) {
    const a = theta * RAD, bx = i.crank_mm * Math.cos(a), by = i.crank_mm * Math.sin(a);
    const h2 = i.rod_mm * i.rod_mm - (i.offset_mm - by) ** 2;
    return h2 < 0 ? null : { B: [bx, by], S: [bx + sign * Math.sqrt(h2), i.offset_mm] };
  }
  function fourBarPose(i, theta, sign) {
    const a = theta * RAD, B = [i.crank_mm * Math.cos(a), i.crank_mm * Math.sin(a)], O4 = [i.ground_mm, 0];
    const dx = B[0] - O4[0], dy = B[1] - O4[1], d = Math.hypot(dx, dy);
    if (d > i.coupler_mm + i.rocker_mm || d < Math.abs(i.coupler_mm - i.rocker_mm) || d === 0) return null;
    const l = (d * d + i.rocker_mm ** 2 - i.coupler_mm ** 2) / (2 * d), h = Math.sqrt(Math.max(0, i.rocker_mm ** 2 - l * l));
    const ux = dx / d, uy = dy / d;
    return { B, C: [O4[0] + l * ux - sign * h * uy, O4[1] + l * uy + sign * h * ux] };
  }
  const val = (report, key) => report.values.find((v) => v.key === key)?.value;
  const num = (x, p = 4) => (Number.isFinite(x) ? String(Number(x.toPrecision(p))) : String(x));
  const fix = (x, n = 1) => (Number.isFinite(x) ? x.toFixed(n) : String(x));

  // ---- 모델: 엔진 결과(정량) 또는 고정 치수(정성)에서 도식 입력을 만든다. 정량에서 결과가 없거나 다른 기구면 null.
  const QUAL = {
    slider_crank: { input: { crank_mm: 40, rod_mm: 120, offset_mm: 0, theta_deg: 50 }, sign: 1 },
    four_bar: { input: { ground_mm: 100, crank_mm: 30, coupler_mm: 90, rocker_mm: 70, theta_deg: 60 }, sign: 1 },
    gear_train: { input: { stages: [{ driver_teeth: 14, driven_teeth: 28, mesh: "external" }, { driver_teeth: 14, driven_teeth: 35, mesh: "external" }] } },
  };
  function model(kind, diagram, report) {
    if (!Object.hasOwn(FIGURES, kind)) return null;
    const q = diagram === "qualitative" || !FIGURES[kind].calc;
    if (!q && (!report || !report.ok || report.mechanism !== kind)) return null;
    const input = q ? (QUAL[kind]?.input ?? {}) : report.input ?? {};
    const m = { kind, q, input, report: q ? null : report, theta0: input.theta_deg ?? 0, sign: 1 };
    if (kind === "slider_crank") {
      const x = q ? sliderPose(input, input.theta_deg, 1).S[0] : val(report, "position_mm");
      m.sign = x >= input.crank_mm * Math.cos(input.theta_deg * RAD) ? 1 : -1;
      m.engine = { B: [input.crank_mm * Math.cos(input.theta_deg * RAD), input.crank_mm * Math.sin(input.theta_deg * RAD)], S: [x, input.offset_mm] };
    } else if (kind === "four_bar") {
      const B = [input.crank_mm * Math.cos(input.theta_deg * RAD), input.crank_mm * Math.sin(input.theta_deg * RAD)];
      const r4 = q ? null : val(report, "rocker_angle_deg") * RAD;
      const C = q ? fourBarPose(input, input.theta_deg, 1).C : [input.ground_mm + input.rocker_mm * Math.cos(r4), input.rocker_mm * Math.sin(r4)];
      m.sign = (B[0] - input.ground_mm) * (C[1] - 0) - (B[1] - 0) * (C[0] - input.ground_mm) >= 0 ? 1 : -1;
      m.engine = { B, C };
    } else if (kind === "gear_train") {
      m.theta0 = 0;
      m.gears = gearLayout(input.stages ?? []);
    } else m.theta0 = 0;
    return m;
  }
  // 엔진 자세는 theta0 에서 그대로, 그 밖의 각은 기하 맞춤. 닿을 수 없는 각이면 null.
  function poseAt(m, t) {
    if (FIGURES[m.kind].free) return { phi: t };
    if (Math.abs(t - m.theta0) < 1e-9) return m.engine;
    return (m.kind === "slider_crank" ? sliderPose : fourBarPose)(m.input, t, m.sign);
  }
  const reachable = (m) => { const out = []; for (let t = 0; t < 360; t += 6) { const p = poseAt(m, t); if (p) out.push(p); } return out; };

  // ---- 기어열: 모듈 2 로 피치원 반지름 = 잇수. 앞 단 종동축과 다음 단 구동축은 같은 축(위층). 방향은 +x, +y 번갈아.
  const MOD = 2, THICK = 8, GAP = 5;
  function gearLayout(stages) {
    const gears = [], axes = [];
    let c = [0, 0];
    stages.forEach((st, n) => {
      const zd = st.driver_teeth, zn = st.driven_teeth, internal = st.mesh === "internal";
      const dist = internal ? Math.abs(zn - zd) : zd + zn;
      const alpha = n % 2 === 0 ? 0 : 90;
      const next = [c[0] + dist * Math.cos(alpha * RAD), c[1] + dist * Math.sin(alpha * RAD)];
      const z0 = 3 + n * (THICK + GAP);
      const ringIsDriver = internal && zd > zn;
      gears.push({ n, role: "driver", c: [...c], teeth: zd, z0, ring: internal && ringIsDriver }, { n, role: "driven", c: next, teeth: zn, z0, ring: internal && !ringIsDriver });
      c = next;
    });
    return gears;
  }
  // 입력축 각 phi(°)에서 기어마다 회전각. 접촉점에서 한 쪽 이는 마주 보고 한 쪽은 이 사이가 마주 보게 맞춘다.
  function gearAngles(stages, phi) {
    const out = [];
    let drv = phi * RAD;
    stages.forEach((st, n) => {
      const zd = st.driver_teeth, zn = st.driven_teeth, al = n % 2 === 0 ? 0 : Math.PI / 2;
      const internal = st.mesh === "internal", ringIsDriver = internal && zd > zn;
      let drn;
      if (!internal) drn = al + Math.PI + Math.PI / zn - (drv - al) * (zd / zn);
      else { const beta = ringIsDriver ? al : al + Math.PI; drn = beta + Math.PI / zn + (drv - beta) * (zd / zn); }
      out.push(drv, drn);
      drv = drn;
    });
    return out;
  }
  // 톱니 둘레 점(안쪽 이는 ring). 이 중심각은 phi + k·2π/z. 끝높이 = 모듈 기준 이끝 +2, 이뿌리 -2.5.
  function toothRing(c, z, phi, ring) {
    const pts = [], p = (2 * Math.PI) / z, pr = z, tip = ring ? pr - MOD : pr + MOD, root = ring ? pr + 1.25 * MOD : pr - 1.25 * MOD;
    for (let k = 0; k < z; k++) {
      const a = phi + k * p;
      for (const [da, r] of [[-0.27, root], [-0.14, tip], [0.14, tip], [0.27, root]]) pts.push([c[0] + r * Math.cos(a + da * p), c[1] + r * Math.sin(a + da * p)]);
    }
    return pts;
  }
  // 이 달린 바퀴: 이뿌리 원판 하나와 이 하나하나(볼록 기둥)를 따로 그려, 맞물린 두 바퀴의 이가 중심 깊이 순으로 서로 가린다.
  // 원판은 먼 쪽 이 뒤·가까운 쪽 이 앞(중심 깊이)이라 먼 쪽 이의 안쪽 옆면은 원판 윗면이 덮는다. 반환: [{key, svg}] — 첫 항목이 원판.
  function toothedWheel(c, z0, h, teeth, phi, P, { tone = "mid", lit = false, inner = "", ring = null } = {}) {
    const root = teeth - 1.25 * MOD, zt = z0 + h;
    const out = [{ key: depthOf([c[0], c[1], zt], P), svg: solid(cyl(c[0], c[1], root, z0, h, P, Math.max(48, 4 * teeth)), { tone, lit, teeth: true, inner }) }];
    const pts = ring ?? toothRing(c, teeth, phi, false);
    for (let k = 0; k < teeth; k++) {
      const q = pts.slice(4 * k, 4 * k + 4), mx = q.reduce((a, p) => a + p[0], 0) / 4, my = q.reduce((a, p) => a + p[1], 0) / 4;
      out.push({ key: depthOf([mx, my, zt], P), svg: solid(extrude(q, z0, h, P, { convex: true }), { tone, lit, teeth: true }) });
    }
    return out;
  }
  function gearParts(m, t, P) {
    const stages = m.input.stages ?? [];
    const ang = gearAngles(stages, t);
    const out = [];
    m.gears.forEach((g, idx) => {
      const phi = ang[idx], z0 = g.z0, zt = z0 + THICK, r = g.teeth;
      const key = depthOf([g.c[0], g.c[1], zt], P);
      const lit = idx === 0;
      const above = g.role === "driven" && m.gears.some((o) => o.n === g.n + 1 && o.role === "driver");
      const hubR = Math.min(Math.max(r * 0.28, 3.2), 7);
      let svg = "";
      if (g.ring) {
        const bore = toothRing(g.c, g.teeth, phi, true);
        const bolts = Array.from({ length: 6 }, (_, k) => { const a = phi + (k / 6) * Math.PI * 2 + 0.26; return iso([g.c[0] + (r + 4.4) * Math.cos(a), g.c[1] + (r + 4.4) * Math.sin(a), zt], P); });
        svg += solid(cyl(g.c[0], g.c[1], r + 7, z0, THICK, P, Math.max(48, 24 + r), 0.8), { tone: "hi", lit, inner: `<path class="mf-cavity" d="${onTop(bore, zt, P, true)}"/>` + line(onTop(bore, zt, P, true), "mid") + line(ringTop(g.c[0], g.c[1], r + 4.4, zt, P, 60), "faint") + dots(bolts, 0.7, "hi") });
      } else {
        const holes = r >= 22 ? Array.from({ length: 5 }, (_, k) => { const a = phi + (k / 5) * Math.PI * 2; return ringTop(g.c[0] + r * 0.6 * Math.cos(a), g.c[1] + r * 0.6 * Math.sin(a), r * 0.15, zt, P, 14); }).join("") : "";
        const idxMark = line(segment([g.c[0] + hubR * Math.cos(phi), g.c[1] + hubR * Math.sin(phi), zt], [g.c[0] + (r - 1.25 * MOD - 1.5) * Math.cos(phi), g.c[1] + (r - 1.25 * MOD - 1.5) * Math.sin(phi), zt], P), lit ? "lit" : "mid");
        const inner = line(ringTop(g.c[0], g.c[1], r - 1.25 * MOD - 1.2, zt, P, 56), "faint") + line(holes, "lo") + idxMark;
        const wheel = toothedWheel(g.c, z0, THICK, g.teeth, phi, P, { tone: "mid", lit, inner });
        svg += solid(cyl(g.c[0], g.c[1], hubR, zt, above ? GAP : 3, P, 24, 0.4), { tone: "mid" });
        if (!above) svg += line(ringTop(g.c[0], g.c[1], hubR * 0.45, zt + 3, P, 14), "lo") + solid(cyl(g.c[0], g.c[1], 2.2, zt + 3, 3, P, 16), { tone: "mid" }) + dots([iso([g.c[0], g.c[1], zt + 6], P)], 0.5, "hi");
        wheel[0].svg += svg;
        for (const w of wheel) out.push(part(g.n + 1, w.key, w.svg));
        return;
      }
      out.push(part(g.n + 1, key, svg));
    });
    return out;
  }

  // ---- 기구별 그림: sample = 카메라를 맞출 점, parts = 칸마다 그릴 부품, status = 카드 오른쪽 아래 글.
  function box2(points, margin) {
    const xs = points.map((p) => p[0]), ys = points.map((p) => p[1]);
    const x0 = Math.min(...xs) - margin, y0 = Math.min(...ys) - margin;
    return { x: x0, y: y0, w: Math.max(...xs) + margin - x0, d: Math.max(...ys) + margin - y0, r: 6 };
  }
  const sliderBox = (m) => {
    const i = m.input, ps = reachable(m), r = i.crank_mm;
    const pts = [[0, 0], [r + 14, r + 14], [-r - 14, -r - 14], ...ps.flatMap((p) => [[p.S[0] - 18, p.S[1] - 18], [p.S[0] + 18, p.S[1] + 18]])];
    return box2(pts, 12);
  };
  function sliderParts(m, P, t) {
    const i = m.input, p = poseAt(m, t), out = [];
    const bx = sliderBox(m), e = i.offset_mm, bw = 14, bl = 24;
    const O = [0, 0];
    out.push(plate(bx, P), angleScale(O, i.crank_mm + 12, P));
    const xa = bx.x + 14, xb = bx.x + bx.w - 14;
    const bed = { x: xa, y: e - bw / 2 - 4.5, w: xb - xa, d: bw + 9, r: 2 };
    out.push(part(1, 0, solid(slab(bed, 0, 3, P, 0.5), { tone: "mid" }) + line(segment([xa + 6, e, 3], [xb - 6, e, 3], P), "faint", ' data-dashed=""') + dots([[xa + 5, bed.y + 2.2], [xb - 5, bed.y + 2.2], [xa + 5, bed.y + bed.d - 2.2], [xb - 5, bed.y + bed.d - 2.2]].map(([x, y]) => iso([x, y, 3], P)), 0.45)));
    out.push(part(1.1, 0, solid(slab({ x: xa + 4, y: bed.y + 0.8, w: bed.w - 8, d: 2.2, r: 0.8 }, 3, 3, P), { tone: "mid", crease: "none" })));
    out.push(part(1.2, 0, solid(slab({ x: xa, y: bed.y, w: 5, d: bed.d, r: 1.2 }, 3, 6, P, 0.5), { tone: "mid" }) + dots([iso([xa + 2.5, e, 9], P)], 0.45)));
    out.push(part(2.2, 0, solid(slab({ x: xb - 5, y: bed.y, w: 5, d: bed.d, r: 1.2 }, 3, 6, P, 0.5), { tone: "mid" }) + dots([iso([xb - 2.5, e, 9], P)], 0.45)));
    out.push(part(2.1, 0, solid(slab({ x: xa + 4, y: bed.y + bed.d - 3, w: bed.w - 8, d: 2.2, r: 0.8 }, 3, 3, P), { tone: "mid", crease: "none" })));
    out.push(post(O, 6, 10, P, 1.3, 0));
    if (!p) return out;
    const S = p.S, B = p.B;
    const blk = { x: S[0] - bl / 2, y: e - bw / 2, w: bl, d: bw, r: 2 };
    out.push(part(2, S[0], solid(slab(blk, 3, 7, P, 0.8), { tone: "hi", halo: true, inner: line(onTop(roundedPlan({ x: blk.x + 3, y: blk.y + 3, w: bl - 6, d: bw - 6, r: 1 }), 10, P, true), "faint") + dots([[blk.x + 3, blk.y + 3], [blk.x + bl - 3, blk.y + 3], [blk.x + 3, blk.y + bw - 3], [blk.x + bl - 3, blk.y + bw - 3]].map(([x, y]) => iso([x, y, 10], P)), 0.4) }) + washer([S[0], e], 10, 15, P)));
    out.push(part(3, 0, bar(O, B, 5, 10, 4, P, { lit: true })));
    out.push(part(3.1, 0, washer(O, 14, 15, P, 4.2) + washer(B, 14, 15, P)));
    out.push(part(4, 0, bar(B, S, 4, 15, 4, P)));
    out.push(part(5, 0, head(O, 15, P, 4) + head(B, 19, P) + head(S, 19, P)));
    return out;
  }
  const sliderStatus = (m, t, moved) => {
    const p = poseAt(m, t);
    if (!p) return `θ ${fix(t, 0)}° · 닿지 않는 각`;
    const x = p.S[0];
    return moved ? `θ ${fix(t, 0)}° · x ≈ ${fix(x)} mm` : `θ ${num(t)}° · x ${m.q ? "≈ " : ""}${num(x, 6)} mm`;
  };

  const fourBox = (m) => {
    const i = m.input, ps = reachable(m);
    return box2([[-i.crank_mm - 12, -i.crank_mm - 12], [i.ground_mm + 12, 12], [i.crank_mm + 12, i.crank_mm + 12], ...ps.flatMap((p) => [[p.C[0] - 8, p.C[1] - 8], [p.C[0] + 8, p.C[1] + 8], [p.B[0], p.B[1]]])], 12);
  };
  // 고정 링크: 바탕에 나사로 박힌 받침 판 + 피벗 하우징 둘(밝은 기둥, 나사 네 개). 움직이는 링크보다 한 단계 낮은 색.
  function groundPivot(c, P, key) {
    const a = [[7.5, 0], [-7.5, 0], [0, 7.5], [0, -7.5]].map(([dx, dy]) => iso([c[0] + dx, c[1] + dy, 4.8], P));
    return part(1.5, key, solid(cyl(c[0], c[1], 11, 4, 2.4, P, 32, 0.5), { tone: "lo", inner: line(ringTop(c[0], c[1], 8.6, 6.4, P, 28), "faint") + dots(a, 0.55, "hi") }) + solid(cyl(c[0], c[1], 6.4, 6.4, 5, P, 28, 0.4), { tone: "mid" }) + line(ringTop(c[0], c[1], 3, 11.4, P, 16), "lo"));
  }
  function fourParts(m, P, t) {
    const i = m.input, p = poseAt(m, t), out = [];
    const O2 = [0, 0], O4 = [i.ground_mm, 0];
    out.push(plate(fourBox(m), P), angleScale(O2, i.crank_mm + 12, P));
    const hatch = [];
    for (let at = O2[0] + 12; at < O4[0] - 12; at += 6) hatch.push(segment([at, -8.5, 4], [at - 4, -12.5, 4], P));
    out.push(part(1, 0, solid(extrude(capsuleRing(O2, O4, 10), 0, 4, P, { bevel: 0.6 }), { tone: "lo", inner: line(onTop([[O2[0] + 12, 0], [O4[0] - 12, 0]], 4, P), "faint", ' data-dashed=""') + line(hatch.join(""), "lo") })));
    out.push(groundPivot(O2, P, 0), groundPivot(O4, P, 1));
    if (!p) return out;
    out.push(part(3, 0, bar(O2, p.B, 6.6, 11.4, 5, P, { lit: true })));
    out.push(part(3, 1, bar(O4, p.C, 6.6, 11.4, 5, P)));
    out.push(part(3.1, 0, washer(p.B, 16.4, 17.4, P, 4.6) + washer(p.C, 16.4, 17.4, P, 4.6)));
    out.push(part(4, 0, bar(p.B, p.C, 5.6, 17.4, 5, P)));
    out.push(part(5, 0, head(O2, 16.4, P, 4.6) + head(O4, 16.4, P, 4.6) + head(p.B, 22.4, P, 4.6) + head(p.C, 22.4, P, 4.6)));
    return out;
  }
  const fourStatus = (m, t, moved) => {
    const p = poseAt(m, t);
    if (!p) return `θ ${fix(t, 0)}° · 닿지 않는 각`;
    if (!moved && !m.q) return `θ ${num(t)}° · 로커 ${num(val(m.report, "rocker_angle_deg"), 5)}° · 전달각 ${num(val(m.report, "transmission_angle_deg"), 5)}°`;
    const i = m.input, O4 = [i.ground_mm, 0];
    const rocker = (Math.atan2(p.C[1], p.C[0] - O4[0]) / RAD + 360) % 360;
    const cb = [p.B[0] - p.C[0], p.B[1] - p.C[1]], co = [O4[0] - p.C[0], O4[1] - p.C[1]];
    const mu = Math.acos(Math.max(-1, Math.min(1, (cb[0] * co[0] + cb[1] * co[1]) / (Math.hypot(...cb) * Math.hypot(...co)))));
    return `θ ${fix(t, 0)}° · 로커 ≈ ${fix(rocker)}° · 전달각 ≈ ${fix(mu / RAD)}°`;
  };

  const gearBox = (m) => box2(m.gears.flatMap((g) => { const r = g.teeth + (g.ring ? 7 : MOD); return [[g.c[0] - r, g.c[1] - r], [g.c[0] + r, g.c[1] + r]]; }), 10);
  function gearBoss(m, P) {
    const seen = [];
    return m.gears.filter((g) => !seen.some((s) => Math.hypot(s[0] - g.c[0], s[1] - g.c[1]) < 1e-6) && seen.push(g.c)).map((g, i) => part(0.5, i, solid(cyl(g.c[0], g.c[1], 8.5, 0, 3, P, 28, 0.5), { tone: "mid" }) + line(ringTop(g.c[0], g.c[1], 5.6, 3, P, 20), "faint")));
  }
  const gearParts2 = (m, P, t) => [plate(gearBox(m), P), ...gearBoss(m, P), ...gearParts(m, t, P)];
  const gearStatus = (m, t, moved) => {
    const base = m.q ? "정성 도식" : `속비 ${num(val(m.report, "speed_ratio"), 5)}`;
    return moved ? `${base} · 입력축 ${fix(((t % 360) + 360) % 360, 0)}°` : base;
  };
  const gearSample = (m) => {
    const b = gearBox(m);
    return [[b.x, b.y, -10], [b.x + b.w, b.y, -10], [b.x, b.y + b.d, -10], [b.x + b.w, b.y + b.d, -10], [b.x + b.w / 2, b.y + b.d / 2, Math.max(...m.gears.map((g) => g.z0)) + 14]];
  };

  const FIGURES = {
    slider_crank: { box: sliderBox, parts: sliderParts, status: sliderStatus, speed: 36, hint: "각도를 끌거나 재생", name: "슬라이더 크랭크", motion: ["rotary", "linear_recip"], calc: true },
    four_bar: { box: fourBox, parts: fourParts, status: fourStatus, speed: 30, hint: "각도를 끌거나 재생", name: "4절 링크", motion: ["rotary", "oscillating"], calc: true },
    gear_train: { box: gearBox, parts: gearParts2, sample: gearSample, status: gearStatus, speed: 40, hint: "입력축을 돌리거나 재생", name: "기어열", free: true, unbounded: true, motion: ["rotary", "rotary"], calc: true },
  };
  const W = 480, PAD = 12;
  // 그려진 조각의 화면 경계(그림자 번짐은 뺀다): 경로 좌표와 원 중심을 모두 읽는다.
  function boundsOf(svg) {
    const body = svg.replace(/<path class="mf-halo"[^>]*\/>/g, "");
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    const add = (x, y) => { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); };
    for (const [, d] of body.matchAll(/\bd="([^"]*)"/g)) for (const [, a, b] of d.matchAll(/(-?\d+(?:\.\d+)?) (-?\d+(?:\.\d+)?)/g)) add(+a, +b);
    for (const [, a, b] of body.matchAll(/cx="(-?[\d.]+)" cy="(-?[\d.]+)"/g)) add(+a, +b);
    return { x0, y0, x1, y1 };
  }
  // 한 바퀴를 45° 씩 훑어 그려진 조각 전체의 경계를 잰다(닿지 않는 각은 건너뛴다).
  function sweep(m, P) {
    const b = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
    for (let t = 0; t < 360; t += 45) {
      if (!FIGURES[m.kind].free && !poseAt(m, t)) continue;
      const q = boundsOf(markup(m, P, t));
      b.x0 = Math.min(b.x0, q.x0); b.y0 = Math.min(b.y0, q.y0); b.x1 = Math.max(b.x1, q.x1); b.y1 = Math.max(b.y1, q.y1);
    }
    return b;
  }
  const fitted = new WeakMap();
  // 그림이 카드 폭을 거의 다 쓰도록 점들의 모양에 맞춰 높이를 정한다(너무 납작·길쭉하면 제한). 실제로 그려진 조각이 경계를 넘으면 그 경계로 다시 맞춘다(원통 캠처럼 키 큰 기구).
  function projection(m) {
    if (fitted.has(m)) return fitted.get(m);
    const P = fitFirst(m);
    const b = sweep(m, P);
    if (b.x0 >= PAD / 2 && b.y0 >= PAD / 2 && b.x1 <= W - PAD / 2 && b.y1 <= P.H - PAD / 2) { fitted.set(m, P); return P; }
    const bw = b.x1 - b.x0 || 1, bh = b.y1 - b.y0 || 1, H = Math.round(Math.min(380, Math.max(210, (W - 2 * PAD) * (bh / bw) + 2 * PAD)));
    const s = Math.min((W - 2 * PAD) / bw, (H - 2 * PAD) / bh);
    const out = { ...P, scale: P.scale * s, origin: [W / 2 - s * ((b.x0 + b.x1) / 2 - P.origin[0]), H / 2 - s * ((b.y0 + b.y1) / 2 - P.origin[1])], H };
    fitted.set(m, out);
    return out;
  }
  function fitFirst(m) {
    const f = FIGURES[m.kind];
    let pts = f.sample ? f.sample(m) : null;
    if (!pts) {
      const b = f.box(m);
      pts = [];
      for (const z of [-10, 22]) for (const [x, y] of [[b.x, b.y], [b.x + b.w, b.y], [b.x, b.y + b.d], [b.x + b.w, b.y + b.d]]) pts.push([x, y, z]);
    }
    const unit = { origin: [0, 0], scale: 1, azimuth: 40, elevation: 30 };
    const flat = pts.map((p) => iso(p, unit)), xs = flat.map((p) => p[0]), ys = flat.map((p) => p[1]);
    const aspect = (Math.max(...ys) - Math.min(...ys)) / (Math.max(...xs) - Math.min(...xs) || 1);
    const h = Math.round(Math.min(380, Math.max(210, (W - 2 * PAD) * aspect + 2 * PAD)));
    const P = fitProjection(pts, W, h, PAD);
    P.H = h;
    return P;
  }
  // 칸마다 그릴 조각을 층·깊이 순으로 이어 붙인다(바닥부터, 같은 층은 먼 것부터).
  function markup(m, P, t) {
    const items = FIGURES[m.kind].parts(m, P, t);
    return items.map((it, n) => ({ ...it, n })).sort((a, b) => a.layer - b.layer || a.key - b.key || a.n - b.n).map((it) => it.svg).join("");
  }
  const labelOf = (m) => `${FIGURES[m.kind].name} 등각 도식${m.q ? " (정성, 치수·비례 아님)" : ""}`;
  const svgOf = (m, t) => `<svg xmlns="${NS}" class="mf-svg" viewBox="0 0 ${W} ${projection(m).H}" role="img" aria-label="${labelOf(m)}">${markup(m, projection(m), t)}</svg>`;

  // ---- 카드: 맨 위 제목·힌트, 아래 실시간 값, 끌 수 있는 입력 각 막대와 재생 단추. 인쇄·멈춘 그림은 막대 없이.
  const make = (doc, tag, cls, text) => { const n = doc.createElement(tag); if (cls) n.className = cls; if (text !== undefined) n.textContent = text; return n; };
  function mount(doc, m, { still = false } = {}) {
    const f = FIGURES[m.kind];
    const P = projection(m);
    const card = make(doc, "figure", "mf");
    card.setAttribute("data-kind", m.kind);
    const plateEl = make(doc, "div", "mf-plate");
    const corners = make(doc, "div", "mf-corners");
    const readout = make(doc, "span", "mf-corner", "");
    readout.setAttribute("data-corner", "readout");
    const corner = (name, text) => { const n = make(doc, "span", "mf-corner", text); n.setAttribute("data-corner", name); return n; };
    corners.append(corner("fig", "기구"), corner("title", f.name), corner("hint", still ? (m.q ? "정성 도식" : "") : f.hint), readout);
    const svg = doc.createElementNS(NS, "svg");
    svg.setAttribute("class", "mf-svg");
    svg.setAttribute("viewBox", `0 0 ${W} ${P.H}`);
    svg.setAttribute("role", "img");
    svg.setAttribute("aria-label", m.q ? "기구 정성 도식 (치수·비례 아님)" : "기구 정량 도식");
    plateEl.append(corners, svg);
    card.append(plateEl);
    const state = { t: m.theta0, moved: false, playing: false, rate: 0, last: 0, dir: 1, frame: 0 };
    let drawn = null; // 마지막으로 넣은 SVG 글 — 같으면 다시 파싱하지 않는다(R0721: 멈춘 뒤 잔여 프레임·같은 각의 입력)
    const draw = () => {
      const next = markup(m, P, state.t);
      if (next !== drawn) { svg.innerHTML = next; drawn = next; }
      readout.textContent = f.status(m, state.t, state.moved);
      if (state.range) state.range.setAttribute("aria-valuetext", readout.textContent);
    };
    draw();
    if (still) return { node: card, state, draw };
    const ctl = make(doc, "div", "mf-ctl");
    const play = make(doc, "button", "mf-play", "▶ 재생");
    play.type = "button";
    const range = make(doc, "input", "mf-range");
    range.type = "range";
    range.min = "0";
    range.max = "360";
    range.step = "1";
    range.value = String(Math.round(((m.theta0 % 360) + 360) % 360));
    range.setAttribute("aria-label", f.free ? "입력축 회전각 (도)" : "크랭크 입력 각 (도)");
    state.range = range;
    const reduce = !!(root.matchMedia && root.matchMedia("(prefers-reduced-motion: reduce)").matches);
    if (reduce || typeof root.requestAnimationFrame !== "function") { play.disabled = true; play.setAttribute("title", "움직임 줄이기 설정에서는 재생하지 않습니다"); }
    ctl.append(play, range);
    card.append(ctl);
    const stop = () => { state.playing = false; play.textContent = "▶ 재생"; };
    const tick = (now) => {
      if (card.isConnected === false) { state.frame = 0; return; }
      const dt = state.last ? Math.min((now - state.last) / 1000, 1 / 20) : 1 / 60;
      state.last = now;
      state.rate += ((state.playing ? f.speed * state.dir : 0) - state.rate) * (1 - Math.exp(-dt / 0.35));
      let next = state.t + state.rate * dt;
      if (!f.free && !poseAt(m, next)) { state.dir = -state.dir; state.rate = -state.rate * 0.5; next = state.t; }
      state.t = f.unbounded ? next : ((next % 360) + 360) % 360;
      state.moved = true;
      range.value = String(Math.round(((state.t % 360) + 360) % 360));
      draw();
      state.frame = state.playing || Math.abs(state.rate) > 0.4 ? root.requestAnimationFrame(tick) : 0;
      if (!state.frame) state.last = 0;
    };
    const run = () => { if (!state.frame) { state.last = 0; state.frame = root.requestAnimationFrame(tick); } };
    play.addEventListener("click", () => { if (state.playing) stop(); else { state.playing = true; play.textContent = "❚❚ 멈춤"; run(); } });
    range.addEventListener("input", () => {
      // 막대를 잡으면 재생·잔여 속도·예약 프레임을 모두 끊는다 — 안 그러면 다음 프레임이 지정한 자세를 밀어낸다.
      stop();
      state.rate = 0;
      state.last = 0;
      if (state.frame) { root.cancelAnimationFrame?.(state.frame); state.frame = 0; }
      const v = Number(range.value);
      if (!f.free && !poseAt(m, v)) { range.value = String(Math.round(state.t)); return; }
      state.t = v;
      state.moved = Math.abs(v - m.theta0) > 1e-9;
      draw();
    });
    return { node: card, state, draw };
  }

  // 메커니즘북 나머지 기구(mechanism_book.js)가 틀에 더해지는 길: 도구와 FIGURES 에 한 항목.
  const kit = { convexHull, cam, iso, depthOf, extrude, cylA, cyl, slab, solid, line, dots, part, segment, onTop, ringTop, circleRing, capsuleRing, roundedPlan, plate, washer, head, bar, post, toothRing, toothedWheel, pathOf, tenth, box2, MOD, RAD, knurl };
  const register = (kind, fig) => { FIGURES[kind] = { free: true, ...fig }; };
  const api = { kit, register, model, projection, markup, boundsOf, poseAt, mount, svgOf, gearAngles, gearLayout, toothRing, sliderPose, fourBarPose, FIGURES, extrude, iso, depthOf, fitProjection, W };
  if (root.padMechFigure === undefined) root.padMechFigure = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
