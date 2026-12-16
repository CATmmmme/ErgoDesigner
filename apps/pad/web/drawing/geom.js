// 작도 기본 기하(순수 JS). 각도는 도(degree), 반시계 +. 점은 [x, y].
export const EPS = 1e-9;
const D2R = Math.PI / 180;

export const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
export const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
export const mul = (a, k) => [a[0] * k, a[1] * k];
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1];
export const cross = (a, b) => a[0] * b[1] - a[1] * b[0];
export const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
export const same = (a, b, tol = 1e-8) => dist(a, b) <= tol;

/** 길이 len, 각 deg 의 벡터. */
export const polar = (len, deg) => [len * Math.cos(deg * D2R), len * Math.sin(deg * D2R)];
/** 벡터의 각도 [0, 360). */
export const angleOf = (v) => norm360(Math.atan2(v[1], v[0]) / D2R);
export const norm360 = (a) => ((a % 360) + 360) % 360;

/** 각 deg 가 (start, 부호 있는 sweep) 호 안에 있는가. sweep ≥ 360 이면 항상 참. */
export function inSpan(deg, start, sweep) {
  if (Math.abs(sweep) >= 360) return true;
  const d = sweep >= 0 ? norm360(deg - start) : norm360(start - deg);
  return d <= Math.abs(sweep) + 1e-9;
}

/** 선분 a→b 에 대한 점 p 의 매개변수 t(0=a, 1=b). 길이 0 이면 null. */
export function paramOn(a, b, p) {
  const d = sub(b, a);
  const L2 = dot(d, d);
  return L2 === 0 ? null : dot(sub(p, a), d) / L2;
}

/** 직선 두 개(점+방향)의 교점. 평행이면 null. */
export function lineLine(p, d, q, e) {
  const den = cross(d, e);
  if (Math.abs(den) < 1e-12 * Math.max(1, Math.hypot(...d) * Math.hypot(...e))) return null;
  const t = cross(sub(q, p), e) / den;
  return add(p, mul(d, t));
}

/** 직선(점 p, 방향 d)과 원(c, r)의 교점 0~2개. */
export function lineCircle(p, d, c, r) {
  const f = sub(p, c);
  const A = dot(d, d);
  const B = 2 * dot(f, d);
  const C = dot(f, f) - r * r;
  const disc = B * B - 4 * A * C;
  if (disc < 0) return [];
  if (disc === 0) return [add(p, mul(d, -B / (2 * A)))];
  const s = Math.sqrt(disc);
  return [(-B - s) / (2 * A), (-B + s) / (2 * A)].map((t) => add(p, mul(d, t)));
}

/** 원 두 개의 교점 0~2개. */
export function circleCircle(c1, r1, c2, r2) {
  const d = dist(c1, c2);
  if (d === 0 || d > r1 + r2 || d < Math.abs(r1 - r2)) return [];
  const a = (r1 * r1 - r2 * r2 + d * d) / (2 * d);
  const h2 = r1 * r1 - a * a;
  const u = mul(sub(c2, c1), 1 / d);
  const m = add(c1, mul(u, a));
  if (h2 <= 0) return [m];
  const h = Math.sqrt(h2);
  const n = [-u[1], u[0]];
  return [add(m, mul(n, h)), add(m, mul(n, -h))];
}
