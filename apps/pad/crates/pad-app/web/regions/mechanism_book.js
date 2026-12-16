// 메커니즘북 나머지 기구의 anatomy 식 도식(R2). mechanism_figure.js 의 틀(kit)에 기구 하나씩 더한다 — 모두 정성 도식(계산 식 없음, 치수·비례 아님).
// 각 기구: { name, hint, motion:[입력, 출력], speed, box|sample, parts(m, P, t) → [{layer,key,svg}], status(m, t) → 글 }. 입력 각 t(°)는 0~360 을 돈다.
// 움직임은 화면용 기하(원·기어 물림·나사 이송 비례)이고 카탈로그 식이 아니다. 부품·음영은 anatomy 스킬(MIT) 방식 — 고지는 docs/licenses.md.
(function (root) {
  "use strict";
  const MF = root.padMechFigure || (typeof require === "function" ? require("./mechanism_figure.js") : null);
  if (!MF) return;
  const { kit, register } = MF;
  const { iso, depthOf, extrude, cylA, cyl, slab, solid, line, dots, part, segment, onTop, ringTop, circleRing, capsuleRing, plate, washer, head, bar, post, toothRing, toothedWheel, pathOf, box2, MOD, RAD, cam } = kit;
  const fix = (x, n = 1) => (Number.isFinite(x) ? x.toFixed(n) : String(x));
  const TAU = Math.PI * 2;
  const smooth = (x) => { const u = Math.min(1, Math.max(0, x)); return u * u * (3 - 2 * u); };
  const poly3 = (pts, P, closed) => pathOf(pts.map((p) => iso(p, P)), closed);
  // 축 x 위의 원둘레 위 점 (x, 중심 y·z, 반지름 r, 각 w): 각 0 은 +y, 90° 는 +z. onY 는 축 y(각 0 은 +x).
  const onX = (x, cy, cz, r, w) => [x, cy + r * Math.cos(w), cz + r * Math.sin(w)];
  const onY = (y, cx, cz, r, w) => [cx + r * Math.cos(w), y, cz + r * Math.sin(w)];
  const ring3 = (fn, steps = 28) => Array.from({ length: steps }, (_, s) => fn((s / steps) * TAU));
  // 가는 둘레 선(나선·홈): 법선이 눈 쪽을 향하는 구간만 이어서 그린다.
  function visiblePath(points, normalOf, P) {
    const c = cam(P), V = [c.cosA * c.cosE, c.sinA * c.cosE, c.sinE];
    let d = "", on = false;
    for (const { p, w } of points) {
      const n = normalOf(w);
      if (n[0] * V[0] + n[1] * V[1] + n[2] * V[2] > 0.02) { const [x, y] = iso(p, P); d += `${on ? "L" : "M"}${Math.round(x * 10) / 10} ${Math.round(y * 10) / 10}`; on = true; } else on = false;
    }
    return d;
  }
  const nX = (w) => [0, Math.cos(w), Math.sin(w)];
  const nY = (w) => [Math.cos(w), 0, Math.sin(w)];
  const railBar = (plan, P) => solid(slab(plan, 0, 5, P, 0.4), { tone: "mid" });

  // ---- 1 볼나사: 나사축이 돌면 너트(캐리지)가 레일 위를 곧게 간다.
  const BS = { lead: 16, run: 84, z: 22, r: 6.5 };
  const bsPos = (t) => BS.run * (0.5 - 0.5 * Math.cos(t * RAD));
  const bsBox = { x: -16, y: -36, w: 200, d: 72, r: 6 };
  register("ball_screw", {
    name: "볼나사", hint: "나사축을 돌리거나 재생", motion: ["rotary", "linear_feed"], speed: 40, box: () => bsBox,
    status: (m, t) => `나사축 ${fix(bsPos(t) / BS.lead, 2)} 회전 · 너트 ${fix(bsPos(t))} mm 이송`,
    parts(m, P, t) {
      const out = [plate(bsBox, P)];
      const pos = bsPos(t), nx = 34 + pos, { z, r, lead } = BS;
      for (const [k, y] of [[0, -26], [1, 26]]) out.push(part(1, k, railBar({ x: 4, y: y - 4, w: 146, d: 8, r: 1 }, P) + line(segment([10, y, 5], [144, y, 5], P), "faint", ' data-dashed=""')));
      out.push(part(2, 0, solid(slab({ x: nx - 15, y: -34, w: 30, d: 68, r: 2 }, 5, 4, P, 0.5), { tone: "mid" }) + solid(slab({ x: nx - 11, y: -12, w: 22, d: 24, r: 1.5 }, 9, 5, P, 0.4), { tone: "mid" })));
      for (const [k, x, w] of [[0, -10, 12], [1, 146, 14]]) {
        const bore = line(poly3(ring3((a) => onX(x + w, 0, z, r + 3.5, a)), P, true), "lo") + line(poly3(ring3((a) => onX(x + w, 0, z, r + 6.5, a)), P, true), "faint");
        out.push(part(k ? 5 : 1.6, 0, solid(slab({ x, y: -15, w, d: 30, r: 2 }, 0, z + 11, P, 0.6), { tone: "mid", inner: bore + dots([[x + w / 2, -10], [x + w / 2, 10]].map(([a, b]) => iso([a, b, 0], P)), 0.5) })));
      }
      const phase = -TAU * pos / lead, grooves = [];
      for (const off of [0, 0.34]) {
        const pts = [];
        for (let x = 2; x <= 148; x += 1.5) { const w = TAU * ((x - 2) / lead + off) + phase; pts.push({ p: onX(x, 0, z, r + 0.15, w), w }); }
        grooves.push(line(visiblePath(pts, nX, P), off ? "lo" : "mid"));
      }
      out.push(part(3, 0, solid(cylA("x", 0, z, r, 2, 146, P, 36), { tone: "hi", lit: true, inner: grooves.join("") })));
      out.push(part(4, 0, solid(cylA("x", 0, z, 10, nx - 13, 26, P, 32, 0.5), { tone: "mid", inner: line(poly3(ring3((a) => onX(nx + 13, 0, z, 7.5, a)), P, true), "faint") }) + solid(cylA("x", 0, z, 12.5, nx - 3, 6, P, 32, 0.4), { tone: "hi" })));
      out.push(part(6, 0, solid(cylA("x", 0, z, 4.2, 160, 14, P, 20, 0.4), { tone: "mid" }) + solid(cylA("x", 0, z, 5.6, 172, 5, P, 8, 0.3), { tone: "hi" })));
      return out;
    },
  });
  // ---- 2 랙과 피니언: 피니언(모듈 2, 이 14)이 돌면 랙이 피치원 둘레(반지름×각)만큼 곧게 간다. 한 이 거리마다 같은 그림이라 랙은 한 피치만 옮겨 되풀이한다.
  const RPR = 14, RPP = TAU, rpBox = { x: -108, y: -RPR - 18, w: 216, d: 2 * RPR + 36, r: 6 };
  const RACK_YB = -RPR - 2.5 - 9, RACK_YR = -RPR - 2.5;
  function rackTeeth(shift) {
    const yp = -RPR, yt = -RPR + MOD, out = [];
    for (let k = 15; k >= -16; k--) {
      const xc = (k + 0.5) * RPP + shift;
      if (Math.abs(xc) > 92) continue;
      out.push([[xc + 2.7, RACK_YR - 0.2], [xc + 2.1, yp], [xc + 1.4, yt], [xc - 1.4, yt], [xc - 2.1, yp], [xc - 2.7, RACK_YR - 0.2]]);
    }
    return out;
  }
  register("rack_pinion", {
    name: "랙과 피니언", hint: "피니언을 돌리거나 재생", motion: ["rotary", "linear_feed"], speed: 40, box: () => rpBox,
    status: (m, t) => `피니언 ${fix(t % 360, 0)}° · 랙 ${fix(RPR * t * RAD)} mm`,
    parts(m, P, t) {
      const out = [plate(rpBox, P)];
      const phi = t * RAD, shift = (RPR * phi) % RPP;
      out.push(part(1, 0, solid(slab({ x: -100, y: -RPR - 12, w: 200, d: 10, r: 1.5 }, 0, 3, P, 0.5), { tone: "lo", inner: line(segment([-92, -RPR - 7, 3], [92, -RPR - 7, 3], P), "faint", ' data-dashed=""') })));
      for (const [k, x] of [[0, -102], [1, 94]]) out.push(part(1.5, k, solid(slab({ x, y: -RPR - 13, w: 8, d: 14, r: 1.5 }, 0, 14, P, 0.5), { tone: "mid" })));
      out.push(part(2, 0, solid(slab({ x: -96, y: RACK_YB, w: 192, d: RACK_YR - RACK_YB, r: 0.4 }, 3, 8, P, 0.3), { tone: "mid", teeth: true, inner: line(segment([-92, -RPR - 8, 11], [92, -RPR - 8, 11], P), "faint") })));
      for (const q of rackTeeth(shift)) out.push(part(2, depthOf([q[2][0], q[2][1], 11], P), solid(extrude(q, 3, 8, P), { tone: "mid", teeth: true })));
      const pa = TAU / RPR, off = ((-Math.PI / 2) % pa + pa) % pa, hub = 6;
      out.push(part(2.5, 0, solid(cyl(0, 0, 9, 0, 3, P, 24, 0.4), { tone: "lo" }) + solid(cyl(0, 0, 4.4, 3, 8, P, 20), { tone: "mid" })));
      const pinion = toothedWheel([0, 0], 3, 8, RPR, phi + off, P, { tone: "hi", lit: true, inner: line(ringTop(0, 0, RPR - 1.25 * MOD - 1, 11, P, 40), "faint") + line(segment([hub * Math.cos(phi), hub * Math.sin(phi), 11], [(RPR - 5) * Math.cos(phi), (RPR - 5) * Math.sin(phi), 11], P), "lit") });
      for (const w of pinion) out.push(part(3, w.key, w.svg));
      out.push(part(4, 0, solid(cyl(0, 0, hub, 11, 3, P, 24, 0.4), { tone: "mid" }) + solid(cyl(0, 0, 2.2, 14, 3, P, 16), { tone: "mid" }) + dots([iso([0, 0, 17], P)], 0.5, "hi")));
      return out;
    },
  });

  // ---- 3 벨트·타이밍벨트: 이 달린 두 풀리를 닫힌 벨트가 잇는다. 풀리 이 수 비로 돈다(같은 방향).
  const BZ = [14, 22], BC = [[0, 0], [74, 0]], BH = 6, BZ0 = 4;
  function beltRings() {
    const outer = [], mid = [], inner = [];
    for (const [i, c] of BC.entries()) for (let s = 0; s < 40; s++) { const a = (s / 40) * TAU; for (const [arr, r] of [[outer, BZ[i] + MOD + 1.8], [mid, BZ[i] + MOD + 0.9], [inner, BZ[i] + MOD]]) arr.push([c[0] + r * Math.cos(a), c[1] + r * Math.sin(a)]); }
    return { outer: kit.convexHull(outer), mid: kit.convexHull(mid), inner: kit.convexHull(inner) };
  }
  const beltLen = (ring) => ring.reduce((a, p, i) => a + Math.hypot(ring[(i + 1) % ring.length][0] - p[0], ring[(i + 1) % ring.length][1] - p[1]), 0);
  // 벨트 둘레를 따라 일정 간격의 가로 눈금: shift 만큼 밀어 벨트가 도는 것처럼 보이게 한다.
  function beltTicks(ring, shift, step) {
    const L = beltLen(ring), n = Math.round(L / step), d = L / n, out = [];
    let acc = 0, next = ((shift % d) + d) % d;
    for (let i = 0; i < ring.length; i++) {
      const a = ring[i], b = ring[(i + 1) % ring.length], len = Math.hypot(b[0] - a[0], b[1] - a[1]);
      while (next <= acc + len && out.length < n) {
        const u = (next - acc) / len, x = a[0] + (b[0] - a[0]) * u, y = a[1] + (b[1] - a[1]) * u, nx = (b[1] - a[1]) / len, ny = -(b[0] - a[0]) / len;
        out.push([[x - nx * 1.3, y - ny * 1.3], [x + nx * 1.3, y + ny * 1.3]]);
        next += d;
      }
      acc += len;
    }
    return out;
  }
  // 풀리 각(rad): 열린 벨트는 두 풀리가 같은 방향으로 돈다(종동 = 구동 × 이 수비) — 상태 글의 종동 각과 같은 부호.
  const beltPhase = (i, t) => (i ? (t * RAD * BZ[0]) / BZ[1] : t * RAD);
  const beltBox = () => box2([[-BZ[0] - 8, -BZ[1] - 8], [BC[1][0] + BZ[1] + 8, BZ[1] + 8]], 8);
  register("belt", {
    name: "벨트·타이밍벨트", hint: "구동 풀리를 돌리거나 재생", motion: ["rotary", "rotary"], speed: 45, unbounded: true, box: beltBox,
    status: (m, t) => `구동 ${fix(((t % 360) + 360) % 360, 0)}° · 종동 ${fix((((t * BZ[0]) / BZ[1]) % 360 + 360) % 360, 0)}° (이 수비 ${BZ[0]}:${BZ[1]})`,
    parts(m, P, t) {
      const out = [plate(beltBox(), P)];
      const rings = beltRings(), z0 = BZ0;
      for (const [i, c] of BC.entries()) out.push(part(1, i, solid(cyl(c[0], c[1], 8, 0, z0, P, 24, 0.4), { tone: "lo" })));
      const L = beltLen(rings.mid), step = L / Math.round(L / (TAU * 1.2));
      const ticks = beltTicks(rings.mid, BZ[0] * t * RAD, step).map(([a, b]) => segment([a[0], a[1], z0 + BH], [b[0], b[1], z0 + BH], P)).join("");
      out.push(part(2, 0, solid(extrude(rings.outer, z0, BH, P, { convex: false, bevel: 0.4 }), { tone: "mid", inner: `<path class="mf-cavity" d="${onTop(rings.inner, z0 + BH, P, true)}"/>` + line(onTop(rings.inner, z0 + BH, P, true), "lo") + line(ticks, "faint") })));
      for (const [i, c] of BC.entries()) {
        const z = BZ[i], ph = beltPhase(i, t), lit = i === 0, zt = z0 + BH + 2;
        const holes = Array.from({ length: 4 }, (_, k) => { const a = ph + (k / 4) * TAU; return ringTop(c[0] + z * 0.5 * Math.cos(a), c[1] + z * 0.5 * Math.sin(a), z * 0.14, zt, P, 14); }).join("");
        out.push(part(3, i, solid(cyl(c[0], c[1], z + MOD + 3.4, z0 + BH, 2, P, 40, 0.4), { tone: "mid", lit, inner: line(ringTop(c[0], c[1], z - 2, zt, P, 40), "faint") + line(holes, "lo") + line(segment([c[0] + 4 * Math.cos(ph), c[1] + 4 * Math.sin(ph), zt], [c[0] + (z - 3) * Math.cos(ph), c[1] + (z - 3) * Math.sin(ph), zt], P), lit ? "lit" : "mid") })));
        out.push(part(3.5, i, solid(cyl(c[0], c[1], 5, zt, 3, P, 20, 0.4), { tone: "mid" }) + dots([iso([c[0], c[1], zt + 3], P)], 0.5, "hi")));
      }
      return out;
    },
  });

  // ---- 6 스코치 요크: 크랭크 핀이 요크 홈에서 미끄러지며 요크를 곧게 왕복시킨다(요크 변위 = 반지름 × cosθ).
  const SY = 18, syBox = { x: -42, y: -52, w: 170, d: 104, r: 6 };
  register("scotch_yoke", {
    name: "스코치 요크", hint: "크랭크를 돌리거나 재생", motion: ["rotary", "linear_recip"], speed: 40, box: () => syBox,
    status: (m, t) => `θ ${fix(t % 360, 0)}° · 요크 ${fix(SY * Math.cos(t * RAD))} mm`,
    parts(m, P, t) {
      const out = [plate(syBox, P)], a = t * RAD, xy = SY * Math.cos(a), pin = [SY * Math.cos(a), SY * Math.sin(a)];
      for (const [k, y] of [[0, -44], [1, 36]]) out.push(part(1, k, solid(slab({ x: -34, y, w: 118, d: 8, r: 1.2 }, 0, 5, P, 0.4), { tone: "mid" }) + line(segment([-28, y + 4, 5], [78, y + 4, 5], P), "faint", ' data-dashed=""')));
      const ticks = Array.from({ length: 12 }, (_, k) => segment([30 * Math.cos(k * Math.PI / 6), 30 * Math.sin(k * Math.PI / 6), 4], [27.5 * Math.cos(k * Math.PI / 6), 27.5 * Math.sin(k * Math.PI / 6), 4], P)).join("");
      out.push(part(1.5, 0, solid(cyl(0, 0, 30, 0, 4, P, 48, 0.6), { tone: "lo", inner: line(ticks, "lo") }) + solid(cyl(0, 0, 22, 4, 0.6, P, 40), { tone: "mid", crease: "none" })));
      const slot = onTop(kit.roundedPlan({ x: xy - 4.2, y: -28, w: 8.4, d: 56, r: 4.2 }), 10, P, true);
      out.push(part(2, 0, solid(slab({ x: xy - 14, y: -46, w: 28, d: 92, r: 3 }, 5, 5, P, 0.6), { tone: "hi", inner: `<path class="mf-cavity" d="${slot}"/>` + line(slot, "mid") + dots([[xy - 9, -41], [xy + 9, -41], [xy - 9, 41], [xy + 9, 41]].map(([x, y]) => iso([x, y, 10], P)), 0.55) })));
      out.push(part(2.2, 0, solid(slab({ x: xy + 14, y: -4, w: 62 - xy - 14, d: 8, r: 1.2 }, 5, 5, P, 0.4), { tone: "mid" })));
      out.push(part(3, 0, solid(slab({ x: 62, y: -12, w: 14, d: 24, r: 2 }, 0, 18, P, 0.6), { tone: "mid", inner: line(onTop(kit.roundedPlan({ x: 65, y: -7, w: 8, d: 14, r: 1 }), 18, P, true), "faint") })));
      out.push(part(4, 0, solid(slab({ x: 76, y: -4, w: xy + 100 - 76, d: 8, r: 1.2 }, 5, 5, P, 0.4), { tone: "mid" }) + solid(cyl(xy + 100, 0, 6, 3, 9, P, 20, 0.5), { tone: "hi", lit: true })));
      out.push(part(5, 0, solid(cyl(pin[0], pin[1], 3.4, 4, 12, P, 20), { tone: "mid" }) + solid(cyl(pin[0], pin[1], 4.8, 14, 2.4, P, 22, 0.4), { tone: "hi" }) + dots([iso([pin[0], pin[1], 16.4], P)], 0.5, "hi")));
      out.push(part(1.8, 1, solid(cyl(0, 0, 5, 4.6, 6, P, 20), { tone: "mid" }) + line(segment([0, 0, 10.6], [20 * Math.cos(a), 20 * Math.sin(a), 4.6], P), "lit")));
      return out;
    },
  });

  // ---- 7 판 캠: 캠이 돌면 종동절 롤러가 윤곽을 따라 곧게 오르내린다(올림 120°·머묾 50°·내림 120°·머묾 70°).
  const PCB = 20, PCH = 12;
  const pcR = (a) => { const d = ((a % 360) + 360) % 360; return PCB + PCH * (d < 120 ? smooth(d / 120) : d < 170 ? 1 : d < 290 ? 1 - smooth((d - 170) / 120) : 0); };
  const pcBox = { x: -40, y: -42, w: 150, d: 84, r: 6 };
  register("plate_cam", {
    name: "판 캠", hint: "캠을 돌리거나 재생", motion: ["rotary", "linear_recip"], speed: 36, box: () => pcBox,
    status: (m, t) => `캠 ${fix(t % 360, 0)}° · 종동절 ${fix(pcR(-t) - PCB)} mm 올림`,
    parts(m, P, t) {
      const out = [plate(pcBox, P)], xf = pcR(-t) + 4;
      const prof = Array.from({ length: 120 }, (_, s) => { const a = s * 3, b = (a + t) * RAD, r = pcR(a); return [r * Math.cos(b), r * Math.sin(b)]; });
      out.push(part(1, 0, solid(cyl(0, 0, 9, 0, 4, P, 24, 0.4), { tone: "lo" })));
      const tb = t * RAD;
      out.push(part(2, 0, solid(extrude(prof, 4, 8, P, { convex: false, bevel: 0.5 }), { tone: "hi", lit: true, inner: line(ringTop(0, 0, 8, 12, P, 20), "lo") + line(onTop([[8 * Math.cos(tb), 8 * Math.sin(tb)], [PCB * Math.cos(tb) - 3, PCB * Math.sin(tb) - 3 * 0]], 12, P), "lit") })));
      out.push(part(2.5, 0, solid(cyl(0, 0, 5, 12, 4, P, 20, 0.3), { tone: "mid" }) + dots([iso([0, 0, 16], P)], 0.5, "hi")));
      out.push(part(3, 0, solid(slab({ x: xf, y: -3, w: 56 - xf, d: 6, r: 1 }, 6, 4, P, 0.4), { tone: "mid" })));
      out.push(part(3.2, 0, solid(slab({ x: 56, y: -10, w: 14, d: 20, r: 2 }, 0, 16, P, 0.6), { tone: "mid", inner: line(onTop(kit.roundedPlan({ x: 59, y: -5, w: 8, d: 10, r: 1 }), 16, P, true), "faint") })));
      out.push(part(3.4, 0, solid(slab({ x: 70, y: -3, w: xf + 60 - 70, d: 6, r: 1 }, 6, 4, P, 0.4), { tone: "mid" }) + solid(cyl(xf + 60, 0, 4.5, 4, 8, P, 16, 0.4), { tone: "hi" })));
      out.push(part(4, 0, solid(cyl(xf, 0, 4, 4, 8, P, 20, 0.3), { tone: "hi" }) + solid(cyl(xf, 0, 1.8, 12, 2.4, P, 12), { tone: "mid" })));
      const coil = [];
      for (let s = 0; s <= 24; s++) coil.push([xf + 22 + (s / 24) * 30, 5.2 * Math.sin(s * 1.2) * 0.0 + (s % 2 ? 2.6 : -2.6), 12]);
      out.push(part(3.3, 1, line(poly3(coil, P), "mid")));
      return out;
    },
  });

  // ---- 9 제네바: 구동 핀이 홈에 들어가 바퀴를 90° 돌리고 빠지면 잠금 원판이 바퀴를 붙든다(홈 4 개).
  const GC = 40, GA = GC * Math.SQRT1_2, GRW = 31, GW = 3.9, GRL = 17, GRIN = GC - GA - 1;
  const gnPsi = (t) => {
    const l = (((t + 45) % 360) + 360) % 360 - 45;
    if (l > 45) return { psi: -45, on: false, l };
    let g = Math.atan2(GA * Math.sin(l * RAD), GA * Math.cos(l * RAD) - GC) / RAD;
    if (g < 0) g += 360;
    return { psi: g - 180, on: true, l };
  };
  function genevaWheel(psi) {
    const pts = [], rho = GRL + 0.8, so = Math.sqrt(GRW * GRW - GW * GW), ds = Math.asin(GW / GRW);
    for (let k = 0; k < 4; k++) {
      const s0 = psi * RAD + (k * Math.PI) / 2, cs = Math.cos(s0), sn = Math.sin(s0);
      for (const [s, t2] of [[so, -GW], [GRIN, -GW], [GRIN, GW], [so, GW]]) pts.push([GC + s * cs - t2 * sn, s * sn + t2 * cs]);
      const mid = s0 + Math.PI / 4;
      for (let j = 0; j <= 14; j++) {
        const ang = s0 + ds + (j / 14) * (Math.PI / 2 - 2 * ds), d = ang - mid, sd = GC * Math.sin(d);
        const r = Math.abs(sd) < rho ? Math.min(GRW, GC * Math.cos(d) - Math.sqrt(rho * rho - sd * sd)) : GRW;
        pts.push([GC + r * Math.cos(ang), r * Math.sin(ang)]);
      }
    }
    return pts;
  }
  const gnBox = { x: -GRL - 24, y: -GRW - 12, w: GC + GRW + GRL + 40, d: 2 * GRW + 24, r: 6 };
  register("geneva", {
    name: "제네바 기구", hint: "구동 크랭크를 돌리거나 재생", motion: ["rotary", "intermittent_rotary"], speed: 45, box: () => gnBox,
    status: (m, t) => { const g = gnPsi(t), n = Math.floor((t + 45) / 360); return `구동 ${fix(t % 360, 0)}° · 홈 바퀴 ${fix(-(g.psi) + 45 + 90 * n, 0)}° ${g.on ? "(돌리는 중)" : "(멈춤·잠김)"}`; },
    parts(m, P, t) {
      const out = [plate(gnBox, P)], g = gnPsi(t), phi = t * RAD;
      const pin = [GA * Math.cos(phi), GA * Math.sin(phi)];
      const lockArc = Array.from({ length: 31 }, (_, s) => { const a = phi + 50 * RAD + (s / 30) * 260 * RAD; return [GRL * Math.cos(a), GRL * Math.sin(a)]; });
      out.push(part(1, 0, solid(cyl(0, 0, 8, 0, 3, P, 24, 0.4), { tone: "lo" }) + solid(cyl(GC, 0, 8, 0, 3, P, 24, 0.4), { tone: "lo" })));
      out.push(part(2, 0, solid(extrude([...lockArc, [0, 0]], 3, 6, P, { convex: false, bevel: 0.5 }), { tone: "mid", inner: line(ringTop(0, 0, 8, 9, P, 20), "faint") })));
      out.push(part(2, 1, solid(extrude(genevaWheel(g.psi), 3, 6, P, { convex: false, bevel: 0.5 }), { tone: "hi", inner: line(ringTop(GC, 0, 5, 9, P, 18), "lo") })));
      out.push(part(2.5, 1, solid(cyl(GC, 0, 4.6, 9, 3, P, 18), { tone: "mid" }) + dots([iso([GC, 0, 12], P)], 0.5, "hi")));
      out.push(part(3, 0, solid(extrude(capsuleRing([0, 0], pin, 5), 9, 4, P, { bevel: 0.6 }), { tone: "hi", lit: true, inner: line(ringTop(0, 0, 2.2, 13, P, 12), "lo") })));
      out.push(part(3.2, 0, solid(cyl(pin[0], pin[1], 3.5, 3, 12, P, 20, 0.4), { tone: "mid" }) + solid(cyl(pin[0], pin[1], 2.2, 15, 2, P, 14), { tone: "hi" })));
      return out;
    },
  });

  // ---- 8 원통 캠: 원통이 돌면 둘레 홈을 따라 종동절이 축 방향으로 왕복한다(한 바퀴에 한 번 왕복).
  const CC = { r: 16, z: 24, x0: 45, a: 22 };
  const ccBox = { x: -22, y: -26, w: 144, d: 52, r: 6 };
  const ccX = (th) => CC.x0 - CC.a * Math.cos(th);
  register("cylindrical_cam", {
    name: "원통 캠", hint: "원통을 돌리거나 재생", motion: ["rotary", "linear_recip"], speed: 36, box: () => ccBox,
    status: (m, t) => `원통 ${fix(t % 360, 0)}° · 종동절 ${fix(ccX((90 - t) * RAD) - CC.x0 + CC.a)} mm`,
    parts(m, P, t) {
      const out = [plate(ccBox, P)], { r, z } = CC, phi = t * RAD;
      for (const [k, x] of [[0, -14], [1, 92]]) out.push(part(k ? 4 : 1, 0, solid(slab({ x, y: -14, w: 12, d: 28, r: 2 }, 0, z + r + 10, P, 0.6), { tone: "mid", inner: k ? "" : line(poly3(ring3((a) => onX(x + 12, 0, z, r - 5, a)), P, true), "lo") + line(poly3(ring3((a) => onX(x + 12, 0, z, r - 2, a)), P, true), "faint") })));
      const grooves = [];
      for (const dx of [-2.4, 2.4]) {
        const pts = [];
        for (let k = 0; k <= 120; k++) { const th = (k / 120) * TAU, w = th + phi; pts.push({ p: onX(ccX(th) + dx, 0, z, r + 0.1, w), w }); }
        grooves.push(line(visiblePath(pts, nX, P), "mid"));
      }
      out.push(part(2, 0, solid(cylA("x", 0, z, r, -2, 94, P, 40), { tone: "hi", inner: grooves.join("") })));
      const xf = ccX((Math.PI / 2) - phi);
      out.push(part(3, 0, solid(slab({ x: -4, y: -4, w: 98, d: 8, r: 1 }, z + r + 12, 4, P, 0.4), { tone: "mid" }) + line(segment([2, 0, z + r + 16], [88, 0, z + r + 16], P), "faint", ' data-dashed=""')));
      out.push(part(3.5, 0, solid(slab({ x: xf - 7, y: -9, w: 14, d: 18, r: 2 }, z + r + 8, 8, P, 0.5), { tone: "hi", lit: true }) + solid(cyl(xf, 0, 2.6, z + r - 0.5, 8.5, P, 14), { tone: "mid" })));
      return out;
    },
  });

  // ---- 10 래칫: 레버가 앞으로 갈 때 멈춤쇠가 이를 밀어 바퀴를 한 칸 돌리고, 돌아올 때는 이 위를 넘어간다. 고정 멈춤쇠가 역회전을 막는다.
  const RT = { n: 14, rt: 25, rr: 19.5 }, RP1 = TAU / RT.n;
  const rtStep = (t) => { const c = t / 360, n = Math.floor(c), f = c - n; return { n, f, psi: RP1 * (n + (f < 0.5 ? smooth(2 * f) : 1)), lev: RP1 * (f < 0.5 ? smooth(2 * f) : 1 - smooth(2 * f - 1)), lift: f < 0.5 ? 0 : Math.sin(Math.PI * (2 * f - 1)), hold: f < 0.5 ? Math.sin(Math.PI * 2 * f) : 0 }; };
  // 이 하나: 이뿌리에서 곧게 솟은 끝(rt)까지 올랐다가 비스듬히 내려와 다음 이뿌리에 닿는 쐐기.
  function ratchetTeeth(psi) {
    const out = [];
    for (let k = 0; k < RT.n; k++) {
      const th = psi + k * RP1, q = [[RT.rr * Math.cos(th), RT.rr * Math.sin(th)], [RT.rt * Math.cos(th + 0.01), RT.rt * Math.sin(th + 0.01)]];
      for (const u of [0.3, 0.6, 1]) { const r = RT.rt - (RT.rt - RT.rr) * u, a = th + RP1 * u; q.push([r * Math.cos(a), r * Math.sin(a)]); }
      out.push(q);
    }
    return out;
  }
  const rtBox = { x: -60, y: -60, w: 120, d: 120, r: 6 };
  register("ratchet", {
    name: "래칫", hint: "레버를 흔들거나 재생", motion: ["oscillating", "intermittent_rotary"], speed: 45, unbounded: true, box: () => rtBox,
    status: (m, t) => { const s = rtStep(t); return `레버 ${s.n + (s.f >= 0.5 ? 1 : 0)} 왕복 · 톱니바퀴 ${s.n + (s.f >= 0.5 ? 1 : 0)} 이 이송(한 방향)`; },
    parts(m, P, t) {
      const out = [plate(rtBox, P)], s = rtStep(t), { rt, rr } = RT;
      const L0 = 3 * RP1 - 0.12 * RP1, Lv = L0 + s.lev, H = 8 * RP1 - 0.12 * RP1;
      const at = (r, a) => [r * Math.cos(a), r * Math.sin(a)];
      const dTip = at(rr + 1.2 + 5.5 * s.lift, Lv), dPiv = at(46, Lv + 0.17), lever = at(46, Lv + 0.17);
      const hTip = at(rr + 1.2 + 5.5 * s.hold, H), hPiv = at(46, H - 0.2);
      out.push(part(1, 0, solid(cyl(0, 0, 11, 0, 3, P, 28, 0.5), { tone: "lo" }) + solid(cyl(hPiv[0], hPiv[1], 6, 0, 5, P, 20, 0.4), { tone: "lo" })));
      out.push(part(2, 0, solid(cyl(0, 0, rr, 3, 8, P, 40, 0.4), { tone: "hi", lit: true, teeth: true, inner: line(ringTop(0, 0, 11, 11, P, 24), "faint") + line(ringTop(0, 0, 14, 11, P, 24), "faint") + line(segment([at(5, s.psi)[0], at(5, s.psi)[1], 11], [at(10, s.psi)[0], at(10, s.psi)[1], 11], P), "lit") })));
      for (const q of ratchetTeeth(s.psi)) out.push(part(2, depthOf([q[2][0], q[2][1], 11], P), solid(extrude(q, 3, 8, P), { tone: "hi", lit: true, teeth: true })));
      out.push(part(3, 0, bar(hPiv, hTip, 2.6, 5, 5, P, { tone: "mid" })));
      out.push(part(3, 1, bar(dPiv, dTip, 2.6, 6, 5, P, { tone: "mid" })));
      out.push(part(3.5, 0, solid(cyl(hPiv[0], hPiv[1], 3, 5, 6, P, 14, 0.3), { tone: "hi" })));
      out.push(part(4, 0, bar([0, 0], lever, 5, 11, 4, P, { tone: "hi" }) + washer(dPiv, 10, 11, P, 3.2)));
      out.push(part(5, 0, solid(cyl(0, 0, 5, 15, 3, P, 20, 0.4), { tone: "mid" }) + dots([iso([0, 0, 18], P)], 0.5, "hi") + head(dPiv, 15, P, 3.4)));
      return out;
    },
  });

  // ---- 11 토글: 두 링크가 일직선(사점)에 가까울수록 작은 입력으로 큰 힘을 낸다. 무릎 손잡이를 밀면 슬라이더가 나간다.
  const TG = { L: 50, b0: 3, b1: 58 };
  const tgBeta = (t) => (TG.b0 + (TG.b1 - TG.b0) * (0.5 - 0.5 * Math.cos(t * RAD))) * RAD;
  const tgBox = { x: -22, y: -30, w: 156, d: 100, r: 6 };
  register("toggle", {
    name: "토글", hint: "무릎을 밀거나 재생", motion: ["linear", "linear_recip"], speed: 36, box: () => tgBox,
    // 힘 확대 1/(2 tanβ) 는 마찰 없는 정적 평형의 화면용 값이다(카탈로그 식 아님).
    status: (m, t) => { const b = tgBeta(t); return `무릎각 ${fix(b / RAD)}° · 슬라이더 ${fix(2 * TG.L * Math.cos(b))} mm · 힘 ≈ ×${fix(1 / (2 * Math.tan(b)))}`; },
    parts(m, P, t) {
      const out = [plate(tgBox, P)], b = tgBeta(t), { L } = TG, O = [0, 0], K = [L * Math.cos(b), L * Math.sin(b)], S = [2 * L * Math.cos(b), 0];
      out.push(part(1, 0, solid(slab({ x: S[0] - 3, y: -12, w: 130 - S[0] + 3, d: 24, r: 2 }, 0, 3, P, 0.4), { tone: "lo" }) + line(segment([S[0] + 12, 0, 3], [128, 0, 3], P), "faint", ' data-dashed=""')));
      for (const [k, y] of [[0, -12], [1, 8]]) out.push(part(1.5, k, solid(slab({ x: 20, y, w: 108, d: 4, r: 1 }, 3, 7, P, 0.4), { tone: "mid" })));
      out.push(part(1.6, 0, solid(cyl(O[0], O[1], 12, 0, 3, P, 28, 0.5), { tone: "lo", inner: dots([[8, 0], [-8, 0], [0, 8], [0, -8]].map(([x, y]) => iso([x, y, 3], P)), 0.55, "hi") }) + solid(cyl(0, 0, 6.4, 3, 8, P, 24, 0.4), { tone: "mid" })));
      out.push(part(2, 0, solid(slab({ x: S[0] - 10, y: -9, w: 20, d: 18, r: 2 }, 3, 8, P, 0.5), { tone: "mid", halo: true }) + solid(slab({ x: S[0] + 10, y: -11, w: 8, d: 22, r: 1.5 }, 3, 12, P, 0.4), { tone: "hi", lit: true })));
      out.push(part(3, 0, bar(O, K, 6, 11.5, 5, P, { tone: "hi", lit: true })));
      out.push(part(3.1, 0, washer(K, 16.5, 17.5, P, 4.4)));
      out.push(part(4, 0, bar(K, S, 5.4, 17.5, 5, P, { tone: "mid" })));
      const hd = [K[0] - 4 * Math.sin(b) * 6, K[1] + 6 * 4 * Math.cos(b)];
      out.push(part(5, 0, solid(extrude(capsuleRing(K, [K[0] - 24 * Math.sin(b), K[1] + 24 * Math.cos(b)], 2.6), 22.5, 3, P, { bevel: 0.4 }), { tone: "mid" }) + solid(cyl(K[0] - 24 * Math.sin(b), K[1] + 24 * Math.cos(b), 5.5, 22.5, 7, P, 20, 0.5), { tone: "hi" }) + head(O, 16.5, P, 4.4) + head(K, 22.5 + 3, P, 4.4) + head(S, 22.5, P, 4.4)));
      void hd;
      return out;
    },
  });

  // ---- 12 웜기어: 한 줄 웜이 한 바퀴 돌 때 웜휠은 한 이만 돈다(이 24 개 = 감속비 1:24). 직교한 두 축.
  const WZ = 24, WR = 6.5, WZC = 12, WCY = -(WZ + WR) - 0.6;
  // 웜(축 x)의 나사 위상(rad)과 웜휠 각(rad). 웜이 + 로 돌면 나사 무늬는 −x 로 흐르고(오른나사: x = c − 위상), 웜휠이 + 로 돌 때 맞물림 쪽(윗면)은 −x 로 간다 — 같은 부호라야 맞물린다.
  const wormPhase = (t) => t * RAD, wheelPhase = (t) => (t / WZ) * RAD;
  const wmBox = { x: -50, y: WCY - WZ - 14, w: 100, d: 83, r: 6 };
  register("worm", {
    name: "웜기어", hint: "웜을 돌리거나 재생", motion: ["rotary", "rotary"], speed: 60, unbounded: true, box: () => wmBox,
    status: (m, t) => `웜 ${fix(t / 360, 2)} 회전 · 웜휠 ${fix(t / WZ % 360, 1)}° (감속 1:${WZ})`,
    parts(m, P, t) {
      const out = [plate(wmBox, P)], ph = wormPhase(t);
      out.push(part(1, 0, solid(cyl(0, WCY, 9, 0, 8, P, 28, 0.5), { tone: "lo" }) + solid(cyl(0, WCY, 4.6, 8, 5, P, 20), { tone: "mid" })));
      const phi = wheelPhase(t);
      const wheel = toothedWheel([0, WCY], WZC - 4, 8, WZ, phi, P, { tone: "hi", lit: true, inner: line(ringTop(0, WCY, WZ - 1.25 * MOD - 1.2, WZC + 4, P, 48), "faint") + line(segment([5 * Math.cos(phi), WCY + 5 * Math.sin(phi), WZC + 4], [(WZ - 7) * Math.cos(phi), WCY + (WZ - 7) * Math.sin(phi), WZC + 4], P), "lit") });
      for (const w of wheel) out.push(part(2, w.key, w.svg));
      out.push(part(2.5, 0, solid(cyl(0, WCY, 6, WZC + 4, 3, P, 20, 0.4), { tone: "mid" }) + solid(cyl(0, WCY, 2.4, WZC + 7, 4, P, 14), { tone: "mid" }) + dots([iso([0, WCY, WZC + 11], P)], 0.5, "hi")));
      for (const [k, x] of [[0, -42], [1, 30]]) out.push(part(k ? 4 : 1.2, 0, solid(slab({ x, y: -12, w: 12, d: 24, r: 2 }, 0, WZC + 12, P, 0.6), { tone: "mid", inner: line(poly3(ring3((a) => onX(x + 12, 0, WZC, WR + 3.2, a)), P, true), "lo") })));
      const th = [];
      for (const off of [0, 0.5]) {
        const pts = [];
        for (let x = -30; x <= 30; x += 1.2) { const w = TAU * ((x + 30) / TAU + off) + ph; pts.push({ p: onX(x, 0, WZC, WR + 0.15, w), w }); }
        th.push(line(visiblePath(pts, nX, P), off ? "lo" : "mid"));
      }
      out.push(part(3, 0, solid(cylA("x", 0, WZC, WR, -34, 68, P, 28), { tone: "hi", lit: true, inner: th.join("") })));
      out.push(part(5, 0, solid(cylA("x", 0, WZC, 3.4, 42, 12, P, 14, 0.3), { tone: "mid" }) + solid(cylA("x", 0, WZC, 4.8, 52, 4, P, 8, 0.3), { tone: "hi" })));
      return out;
    },
  });

  if (typeof module === "object" && module.exports) module.exports = { BOOK_KINDS: () => Object.keys(MF.FIGURES).filter((k) => !MF.FIGURES[k].calc), beltPhase, wormPhase, wheelPhase, WORM_TEETH: WZ, BELT_TEETH: BZ };
})(typeof window !== "undefined" ? window : globalThis);
