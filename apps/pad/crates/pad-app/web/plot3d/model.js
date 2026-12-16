// 3D 곡면·산점 순수 모델(three·DOM 없음). 좌표는 자료 좌표 그대로 — 상자 크기 맞춤은 그리는 쪽이 한다.
// 눈금·범위는 plot/scale.js, 계열 색은 plot/model.js PALETTE 를 다시 쓴다.
import { linearTicks, autoRange } from "../plot/scale.js";
import { PALETTE } from "../plot/model.js";

// 높이 색띠: viridis 5점 보간 [AI 제안: 색맹에도 구분되는 단방향 색띠, 밝고 어두운 바탕 모두에서 보임].
const RAMP = [[68, 1, 84], [59, 82, 139], [33, 145, 140], [94, 201, 98], [253, 231, 37]];
export function rampColor(t) {
  const u = Math.min(1, Math.max(0, Number.isFinite(t) ? t : 0)) * (RAMP.length - 1);
  const k = Math.min(RAMP.length - 2, Math.floor(u)), f = u - k;
  return RAMP[k].map((c, i) => (c + (RAMP[k + 1][i] - c) * f) / 255);
}

export function parseColor(s, fallback) {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(s ?? "");
  if (!m) return fallback;
  const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
}

const ok = (v) => Number.isFinite(v);
const EMPTY_SURFACE = () => ({ n: 0, m: 0, positions: new Float32Array(0), normals: new Float32Array(0), colors: new Float32Array(0), indices: new Uint32Array(0), gridLines: new Float32Array(0), zmin: 0, zmax: 1 });

// grid:{x:[m], y:[n], z:[n][m]} (z[j][i] = z(x[i], y[j])). 정점은 j*m+i.
export function buildSurface(grid) {
  const x = grid?.x, y = grid?.y, z = grid?.z;
  if (!x?.length || !y?.length || !Array.isArray(z) || z.length !== y.length || z.some((r) => !r || r.length !== x.length)) return EMPTY_SURFACE();
  const m = x.length, n = y.length;
  const good = new Uint8Array(n * m);
  const positions = new Float32Array(n * m * 3);
  let zmin = Infinity, zmax = -Infinity;
  for (let j = 0; j < n; j++) for (let i = 0; i < m; i++) {
    const v = j * m + i, p = [x[i], y[j], z[j][i]];
    if (!p.every(ok)) continue;
    good[v] = 1; positions.set(p, 3 * v);
    zmin = Math.min(zmin, p[2]); zmax = Math.max(zmax, p[2]);
  }
  if (zmin > zmax) { zmin = 0; zmax = 1; }
  const idx = [];
  for (let j = 0; j + 1 < n; j++) for (let i = 0; i + 1 < m; i++) {
    const a = j * m + i, b = a + 1, c = a + m, d = c + 1;
    if (good[a] && good[b] && good[d]) idx.push(a, b, d); // 위(+z)에서 보아 반시계
    if (good[a] && good[d] && good[c]) idx.push(a, d, c);
  }
  const indices = Uint32Array.from(idx);
  // 정점 법선 = 이웃 삼각형 외적(넓이 가중) 합을 정규화. 평면 z=ax+by+c 면 (-a,-b,1)/√(1+a²+b²).
  const normals = new Float32Array(n * m * 3);
  for (let t = 0; t < indices.length; t += 3) {
    const [a, b, c] = [indices[t], indices[t + 1], indices[t + 2]].map((v) => v * 3);
    const u = [0, 1, 2].map((k) => positions[b + k] - positions[a + k]), w = [0, 1, 2].map((k) => positions[c + k] - positions[a + k]);
    const cr = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
    for (const o of [a, b, c]) for (let k = 0; k < 3; k++) normals[o + k] += cr[k];
  }
  const colors = new Float32Array(n * m * 3);
  for (let v = 0; v < n * m; v++) {
    const l = Math.hypot(normals[3 * v], normals[3 * v + 1], normals[3 * v + 2]);
    if (l > 0) for (let k = 0; k < 3; k++) normals[3 * v + k] /= l; else normals[3 * v + 2] = 1;
    colors.set(rampColor(zmax > zmin ? (positions[3 * v + 2] - zmin) / (zmax - zmin) : 0.5), 3 * v);
  }
  // 선 격자: 이웃한 두 유한 정점마다 선분 하나(가로줄·세로줄).
  const gl = [];
  const seg = (a, b) => { if (good[a] && good[b]) gl.push(...positions.subarray(3 * a, 3 * a + 3), ...positions.subarray(3 * b, 3 * b + 3)); };
  for (let j = 0; j < n; j++) for (let i = 0; i < m; i++) { if (i + 1 < m) seg(j * m + i, j * m + i + 1); if (j + 1 < n) seg(j * m + i, (j + 1) * m + i); }
  return { n, m, positions, normals, colors, indices, gridLines: Float32Array.from(gl), zmin, zmax };
}

// series:[{x,y,z,name?,color?}] → 유한한 점만. 색은 계열 color → PALETTE 순환.
export function buildScatter(series) {
  const pos = [], col = [], info = [];
  (series ?? []).forEach((s, k) => {
    const color = s.color ?? PALETTE[k % PALETTE.length], rgb = parseColor(color, parseColor(PALETTE[k % PALETTE.length]));
    let count = 0;
    const len = Math.min(s.x?.length ?? 0, s.y?.length ?? 0, s.z?.length ?? 0);
    for (let i = 0; i < len; i++) {
      if (!ok(s.x[i]) || !ok(s.y[i]) || !ok(s.z[i])) continue;
      pos.push(s.x[i], s.y[i], s.z[i]); col.push(...rgb); count++;
    }
    info.push({ name: s.name ?? `계열 ${k + 1}`, color, count });
  });
  return { positions: Float32Array.from(pos), colors: Float32Array.from(col), count: pos.length / 3, series: info };
}

// 세 축 범위·눈금. 곡면 x·y 는 격자 끝 그대로, 그 밖은 autoRange(여백 5 %).
export function buildAxes(spec, parts) {
  const lists = { x: [], y: [], z: [] };
  if (spec.kind === "surface") { lists.x = [spec.grid?.x ?? []]; lists.y = [spec.grid?.y ?? []]; lists.z = [parts.positions.length ? [parts.zmin, parts.zmax] : []]; }
  else for (const s of spec.series ?? []) for (const a of "xyz") lists[a].push(s[a] ?? []);
  const out = {};
  for (const a of "xyz") {
    const [min, max] = spec.kind === "surface" && a !== "z" && lists[a][0].some(ok) ? exact(lists[a][0]) : autoRange(lists[a], false);
    out[a] = { min, max, ticks: linearTicks(min, max).major };
  }
  return out;
}
function exact(arr) {
  let lo = Infinity, hi = -Infinity;
  for (const v of arr) if (ok(v)) { lo = Math.min(lo, v); hi = Math.max(hi, v); }
  return lo === hi ? [lo - 1, hi + 1] : [lo, hi];
}

// spec: {kind:"surface", grid} | {kind:"scatter3d", series}. 그 밖은 빈 곡면.
export function prepare(spec) {
  const kind = spec?.kind === "scatter3d" ? "scatter3d" : "surface";
  const s = { ...spec, kind };
  const surface = kind === "surface" ? buildSurface(spec?.grid) : null;
  const scatter = kind === "scatter3d" ? buildScatter(spec?.series) : null;
  return { kind, surface, scatter, axes: buildAxes(s, surface ?? { positions: [] }) };
}
