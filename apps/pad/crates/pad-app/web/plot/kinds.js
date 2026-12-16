// 그래프 종류 변환: 극좌표·등고선 명세를 기존 xy 선 명세로 바꾼다(그리기 경로는 xy 와 같다). model.js 의 prepare 가 부른다.
// 기준: Mathcad 도움말 about_polar_plots·about_contour_plots(계획서 W7-3 P5-PX1). 각도는 rad 입력.
import { fmtTick, linearTicks } from "./scale.js";

const finite = (v) => Number.isFinite(v);

// 극좌표 series:[{theta:Float64Array, r:Float64Array, name?, color?}] → x=r·cosθ, y=r·sinθ (음수 r 은 반대편으로, NaN 은 끊김).
// 원이 찌그러지지 않게 사각형 짧은 변 기준 같은 배율로 축 범위를 잡는다.
export function polarSpec(spec, layout) {
  const margin = { l: 28, r: 28, t: spec.title ? 36 : 28, b: 28, ...spec.margin }; // [AI 제안: 각도 글자 자리]
  const cs = { ...spec, margin };
  const rect = layout(cs);
  let maxR = 0;
  for (const s of spec.series) for (const v of s.r) if (finite(v) && Math.abs(v) > maxR) maxR = Math.abs(v);
  const ticks = linearTicks(0, maxR || 1, 5).major;
  const step = ticks.length > 1 ? ticks[1].v - ticks[0].v : 1;
  const R = spec.rmax > 0 ? spec.rmax : Math.max(step, Math.ceil(maxR / step - 1e-9) * step);
  const half = Math.min(rect.w, rect.h) / 2;
  cs.x = { min: (-R * rect.w) / 2 / half, max: (R * rect.w) / 2 / half };
  cs.y = { min: (-R * rect.h) / 2 / half, max: (R * rect.h) / 2 / half };
  cs.series = spec.series.map((s) => {
    const n = Math.min(s.theta.length, s.r.length), xy = new Float64Array(2 * n);
    for (let i = 0; i < n; i++) {
      const ok = finite(s.theta[i]) && finite(s.r[i]);
      xy[2 * i] = ok ? s.r[i] * Math.cos(s.theta[i]) : NaN;
      xy[2 * i + 1] = ok ? s.r[i] * Math.sin(s.theta[i]) : NaN;
    }
    return { kind: "line", name: s.name, color: s.color, xy };
  });
  const rings = [];
  for (let k = 1; k * step <= R * (1 + 1e-9); k++) { const v = Number((k * step).toPrecision(12)); rings.push({ v, label: fmtTick(v, step) }); }
  return { spec: cs, extra: { polar: { R, step, rings, angleStep: spec.angleStep ?? 30 } } }; // 각도 격자 30° [AI 제안]
}

// 한 수준의 marching squares 선분들을 이어 붙인 선 목록(점 배열). z[j][i], 격자 x[i]·y[j].
// 모서리 번호: e0 아래(v0-v1) e1 오른쪽(v1-v2) e2 위(v3-v2) e3 왼쪽(v0-v3), v0=(i,j) v1=(i+1,j) v2=(i+1,j+1) v3=(i,j+1).
const PAIRS = [[], [[3, 0]], [[0, 1]], [[3, 1]], [[1, 2]], null, [[0, 2]], [[3, 2]], [[3, 2]], [[0, 2]], null, [[1, 2]], [[3, 1]], [[0, 1]], [[3, 0]], []];
const CORNERS = [[0, 1], [1, 2], [3, 2], [0, 3]];
export function contourLines(x, y, z, level) {
  const segs = [];
  for (let j = 0; j + 1 < y.length; j++) for (let i = 0; i + 1 < x.length; i++) {
    const v = [z[j][i], z[j][i + 1], z[j + 1][i + 1], z[j + 1][i]];
    if (!v.every(finite)) continue; // NaN 칸은 건너뜀
    const idx = v.reduce((m, q, k) => m | ((q > level) << k), 0);
    const ci = [i, i + 1, i + 1, i], cj = [j, j, j + 1, j + 1];
    const at = (e) => {
      const [a, b] = CORNERS[e], t = (level - v[a]) / (v[b] - v[a]);
      return {
        key: e === 0 || e === 2 ? `h${i},${j + (e === 2 ? 1 : 0)}` : `v${i + (e === 1 ? 1 : 0)},${j}`,
        p: [x[ci[a]] + t * (x[ci[b]] - x[ci[a]]), y[cj[a]] + t * (y[cj[b]] - y[cj[a]])],
      };
    };
    let pairs = PAIRS[idx];
    if (!pairs) { // 안장점: 가운데 값(네 모서리 평균)이 수준보다 크면 높은 모서리끼리 이어진 것으로 본다
      const high = (v[0] + v[1] + v[2] + v[3]) / 4 > level;
      pairs = (idx === 5) === high ? [[0, 1], [2, 3]] : [[3, 0], [1, 2]];
    }
    for (const [a, b] of pairs) segs.push([at(a), at(b)]);
  }
  const adj = new Map();
  segs.forEach((s, k) => { for (const e of s) { if (!adj.has(e.key)) adj.set(e.key, []); adj.get(e.key).push(k); } });
  const used = new Array(segs.length).fill(false), lines = [];
  const extend = (pts, endKey) => { // 끝 점에서 이어지는 안 쓴 선분을 계속 붙인다
    for (;;) {
      const k = (adj.get(endKey) ?? []).find((q) => !used[q]);
      if (k === undefined) return;
      used[k] = true;
      const b = segs[k][0].key === endKey ? segs[k][1] : segs[k][0];
      pts.push(b.p); endKey = b.key;
    }
  };
  segs.forEach((s, k) => {
    if (used[k]) return;
    used[k] = true;
    const fwd = [s[0].p, s[1].p], back = [];
    extend(fwd, s[1].key);
    extend(back, s[0].key);
    lines.push([...back.reverse(), ...fwd]);
  });
  return lines;
}

// 등고선 grid:{x:[], y:[], z:[[]] (z[j][i])}, levels?:[…] | count?:n} → 수준마다 xy 선 한 층(NaN 으로 선 사이 끊김).
// 수준 자동: z 범위 안 눈금(scale.js linearTicks) 중 양 끝 제외. 기본 수 7 [AI 제안]. 색은 파랑→주황 보간 [AI 제안, PALETTE 양 끝].
export function contourSpec(spec) {
  const { x, y, z } = spec.grid;
  let lo = Infinity, hi = -Infinity;
  for (const row of z) for (const v of row) if (finite(v)) { if (v < lo) lo = v; if (v > hi) hi = v; }
  const levels = spec.levels ?? (lo < hi ? linearTicks(lo, hi, spec.count ?? 7).major.map((t) => t.v).filter((v) => v > lo && v < hi) : []);
  const step = levels.length > 1 ? Math.abs(levels[1] - levels[0]) : 1;
  const c0 = [0x00, 0x72, 0xb2], c1 = [0xd5, 0x5e, 0x00];
  const color = (f) => "#" + c0.map((a, k) => Math.round(a + (c1[k] - a) * f).toString(16).padStart(2, "0")).join("");
  const series = levels.map((lv, n) => {
    const out = [];
    for (const line of contourLines(x, y, z, lv)) { for (const [px, py] of line) out.push(px, py); out.push(NaN, NaN); }
    return { kind: "line", name: `z = ${fmtTick(lv, step)}`, color: color(levels.length > 1 ? n / (levels.length - 1) : 0), xy: Float64Array.from(out) };
  });
  const span = (a) => ({ min: Math.min(a[0], a.at(-1)), max: Math.max(a[0], a.at(-1)) });
  const cs = { ...spec, series, x: { ...span(x), ...spec.x }, y: { ...span(y), ...spec.y } };
  return { spec: cs, extra: { contour: { levels } } };
}
