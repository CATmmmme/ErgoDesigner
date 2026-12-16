// 그래프 명세 → 그릴 수 있는 모델(축·사각형·층·선분 구간). 백엔드 셋(WebGPU·WebGL2·2D)과 SVG 가 같은 모델을 쓴다.
//
// spec = { width, height, margin?, title?, x:{min?,max?,log?,label?}, y:{…}, y2?:{…},
//          series:[{ xy: Float64Array(x0,y0,x1,y1,…), kind:'line'|'scatter', axis:'y'|'y2', color?, name?, size?, width? }],
//          legend?:{ show?, pos?:'tl'|'tr'|'bl'|'br' } }  축 칸에 minor?(부 격자)·fmt?('fixed'|'sci')·digits? 가 더 있을 수 있다(차트 꾸미기, 없으면 옛 모양)
// 데이터는 f64 로 두고 GPU 에는 보이는 범위의 최솟값을 뺀 f32 만 올린다(큰 오프셋에서 정밀도 보존).
import { autoRange, makeAxis } from "./scale.js";
import { contourSpec, polarSpec } from "./kinds.js";

// Okabe & Ito (2008) 색맹 친화 팔레트 — 공개 팔레트.
export const PALETTE = ["#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9", "#F0E442", "#000000"];
const LIMIT = 1e30; // f32 최대(≈3.4e38) 안쪽으로 눌러 Infinity 방지
const clamp = (v) => Math.max(-LIMIT, Math.min(LIMIT, v));

export function parseColor(hex) {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
  if (!m) throw new Error(`색은 #rrggbb 만 받음: ${hex}`);
  return [parseInt(m[1], 16) / 255, parseInt(m[2], 16) / 255, parseInt(m[3], 16) / 255, 1];
}

export function interleave(x, y) {
  const n = Math.min(x.length, y.length), xy = new Float64Array(2 * n);
  for (let i = 0; i < n; i++) { xy[2 * i] = x[i]; xy[2 * i + 1] = y[i]; }
  return xy;
}

// 느린 기기용 점 줄이기: 일정 간격으로 남기되 NaN/Infinity(끊김 표시)와 마지막 점은 남긴다.
export function decimate(xy, maxPoints) {
  const n = xy.length / 2;
  if (!(maxPoints > 0) || n <= maxPoints) return xy;
  const step = Math.ceil(n / maxPoints), out = [];
  for (let i = 0; i < n; i++) {
    if (i % step === 0 || i === n - 1 || !Number.isFinite(xy[2 * i]) || !Number.isFinite(xy[2 * i + 1])) out.push(xy[2 * i], xy[2 * i + 1]);
  }
  return Float64Array.from(out);
}

// 유한한 점이 이어진 구간 [시작 점 번호, 점 수]. minLen 미만은 버린다(선은 2점 이상).
export function runs(t, minLen = 2) {
  const out = [], n = t.length / 2;
  let s = -1;
  for (let i = 0; i <= n; i++) {
    const ok = i < n && Number.isFinite(t[2 * i]) && Number.isFinite(t[2 * i + 1]);
    if (ok && s < 0) s = i;
    else if (!ok && s >= 0) { if (i - s >= minLen) out.push([s, i - s]); s = -1; }
  }
  return out;
}

const column = (series, k) => series.map((s) => {
  const a = new Float64Array(s.xy.length / 2);
  for (let i = 0; i < a.length; i++) a[i] = s.xy[2 * i + k];
  return a;
});

const layout = (spec, hasY2) => {
  const m = { l: 56, r: hasY2 ? 56 : 16, t: spec.title ? 28 : 16, b: 40, ...spec.margin };
  return { x: m.l, y: m.t, w: Math.max(1, spec.width - m.l - m.r), h: Math.max(1, spec.height - m.t - m.b) };
};

// spec.kind: 'polar'(θ·r)·'contour'(grid:{x,y,z}) 는 xy 선 명세로 바꿔 같은 경로로 그린다(kinds.js). 모델에 polar·contour 정보가 덧붙는다.
export function prepare(spec, { maxPoints = 0 } = {}) {
  const { width, height } = spec;
  if (!(width > 0 && height > 0)) throw new Error("width·height 는 양수여야 함");
  if (spec.kind === "polar" || spec.kind === "contour") {
    const { spec: cs, extra } = spec.kind === "polar" ? polarSpec(spec, (c) => layout(c, false)) : contourSpec(spec);
    delete cs.kind; delete cs.grid;
    return { ...prepare(cs, { maxPoints: spec.kind === "polar" ? maxPoints : 0 }), ...extra }; // 등고선은 선분 이음이 끊기지 않게 점 줄이기 안 함
  }
  const series = spec.series.map((s) => ({ ...s, xy: decimate(s.xy, maxPoints) }));
  const hasY2 = !!spec.y2 || series.some((s) => s.axis === "y2");
  const rect = layout(spec, hasY2);

  const axisOf = (cfg = {}, cols) => {
    const auto = autoRange(cols, !!cfg.log);
    return makeAxis({ min: cfg.min ?? auto[0], max: cfg.max ?? auto[1], log: !!cfg.log, minor: cfg.minor, fmt: cfg.fmt, digits: cfg.digits });
  };
  const of = (name) => series.filter((s) => (s.axis ?? "y") === name);
  const ax = { x: axisOf(spec.x, column(series, 0)), y: axisOf(spec.y, column(of("y"), 1)) };
  if (hasY2) ax.y2 = axisOf(spec.y2, column(of("y2"), 1));

  const layers = series.map((s, i) => {
    const axis = s.axis ?? "y", yAx = ax[axis], n = s.xy.length / 2;
    const f32 = new Float32Array(2 * n), t = new Float64Array(2 * n); // t: 선형화(로그) 값, 비유한 점은 NaN
    for (let k = 0; k < n; k++) {
      const tx = ax.x.t(s.xy[2 * k]), ty = yAx.t(s.xy[2 * k + 1]);
      t[2 * k] = tx; t[2 * k + 1] = ty;
      if (Number.isFinite(tx) && Number.isFinite(ty)) { f32[2 * k] = clamp(tx - ax.x.tmin); f32[2 * k + 1] = clamp(ty - yAx.tmin); }
      else f32[2 * k] = f32[2 * k + 1] = NaN;
    }
    const kind = s.kind ?? "line", color = s.color ?? PALETTE[i % PALETTE.length];
    return {
      kind, color, rgba: parseColor(color), size: s.size ?? 5, width: s.width, name: s.name, axis, yAxis: yAx, f32, t,
      segments: runs(t, kind === "line" ? 2 : 1),
      uniform: new Float32Array([2 / (ax.x.tmax - ax.x.tmin), 2 / (yAx.tmax - yAx.tmin), -1, -1]), // 상대값 → 사각형 안 클립 좌표
    };
  });
  return { width, height, rect, ax, layers, spec };
}

// 데이터 → 화면 픽셀(f64). 인덱스는 층의 점 번호와 같고 비유한 점은 NaN. 2D 백엔드·SVG 내보내기가 쓴다.
export function pixelsOf(model, layer) {
  const { rect, ax } = model, yAx = layer.yAxis, n = layer.t.length / 2;
  const sx = rect.w / (ax.x.tmax - ax.x.tmin), sy = rect.h / (yAx.tmax - yAx.tmin);
  const px = new Float64Array(2 * n);
  for (let k = 0; k < n; k++) {
    px[2 * k] = rect.x + (layer.t[2 * k] - ax.x.tmin) * sx;
    px[2 * k + 1] = rect.y + rect.h - (layer.t[2 * k + 1] - yAx.tmin) * sy;
  }
  return px;
}

// 산점: 점마다 정사각형(삼각형 둘)을 클립 좌표 f32 로. 한 변 = size 픽셀. WebGPU 는 점 크기가 없어 두 GPU 백엔드가 같이 쓴다.
export function expandPoints(layer, rect) {
  const { f32, uniform, size } = layer, n = f32.length / 2;
  const hx = size / rect.w, hy = size / rect.h; // 반변(px) ÷ (폭/2)
  const out = [];
  for (let k = 0; k < n; k++) {
    if (!Number.isFinite(f32[2 * k])) continue;
    const cx = f32[2 * k] * uniform[0] + uniform[2], cy = f32[2 * k + 1] * uniform[1] + uniform[3];
    if (cx < -1.5 || cx > 1.5 || cy < -1.5 || cy > 1.5) continue;
    out.push(cx - hx, cy - hy, cx + hx, cy - hy, cx + hx, cy + hy, cx - hx, cy - hy, cx + hx, cy + hy, cx - hx, cy + hy);
  }
  return Float32Array.from(out);
}
