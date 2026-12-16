// SVG: 화면 덧그림(축·눈금·격자·범례, 선명도) + 내보내기(데이터까지 벡터, 인쇄·PDF 용). 계획서 8.3.
import { pixelsOf } from "./model.js";

const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const f = (v) => (Math.round(v * 100) / 100).toString();
const FONT = 'font-family="Pretendard, sans-serif" font-size="11" fill="#333"';

// 극좌표 격자: 같은 간격 동심원(반지름 눈금 글자는 0° 반지름 위), 각도선과 각도 글자(도).
function polarGrid(model) {
  const { rect: r, polar: { R, rings, angleStep } } = model, out = [];
  const cx = r.x + r.w / 2, cy = r.y + r.h / 2, s = Math.min(r.w, r.h) / 2 / R;
  for (let a = 0; a < 360; a += angleStep) {
    const c = Math.cos((a * Math.PI) / 180), d = -Math.sin((a * Math.PI) / 180);
    out.push(`<line x1="${f(cx)}" y1="${f(cy)}" x2="${f(cx + R * s * c)}" y2="${f(cy + R * s * d)}" stroke="#ddd"/>`);
    out.push(`<text x="${f(cx + (R * s + 12) * c)}" y="${f(cy + (R * s + 12) * d + 4)}" text-anchor="middle" ${FONT}>${a}°</text>`);
  }
  for (const { v, label } of rings) out.push(`<circle cx="${f(cx)}" cy="${f(cy)}" r="${f(v * s)}" fill="none" stroke="#ddd"/><text x="${f(cx + v * s + 2)}" y="${f(cy - 3)}" ${FONT}>${esc(label)}</text>`);
  out.push(`<circle cx="${f(cx)}" cy="${f(cy)}" r="${f(R * s)}" fill="none" stroke="#333"/>`);
  return out.join("");
}

function axisMarkup(model) {
  const { rect: r, ax } = model, out = [];
  const px = (v) => r.x + ((ax.x.t(v) - ax.x.tmin) / (ax.x.tmax - ax.x.tmin)) * r.w;
  const py = (a, v) => r.y + r.h - ((a.t(v) - a.tmin) / (a.tmax - a.tmin)) * r.h;
  if (model.polar) out.push(polarGrid(model));
  else {
  const xt = ax.x.ticks(), yt = ax.y.ticks();
  for (const v of xt.minor) out.push(`<line x1="${f(px(v))}" y1="${r.y}" x2="${f(px(v))}" y2="${r.y + r.h}" stroke="#eee"/>`);
  for (const { v, label } of xt.major) out.push(`<line x1="${f(px(v))}" y1="${r.y}" x2="${f(px(v))}" y2="${r.y + r.h}" stroke="#ddd"/><text x="${f(px(v))}" y="${r.y + r.h + 15}" text-anchor="middle" ${FONT}>${esc(label)}</text>`);
  if (ax.y.minorOn) for (const v of yt.minor) out.push(`<line x1="${r.x}" y1="${f(py(ax.y, v))}" x2="${r.x + r.w}" y2="${f(py(ax.y, v))}" stroke="#eee"/>`);
  for (const { v, label } of yt.major) out.push(`<line x1="${r.x}" y1="${f(py(ax.y, v))}" x2="${r.x + r.w}" y2="${f(py(ax.y, v))}" stroke="#ddd"/><text x="${r.x - 6}" y="${f(py(ax.y, v) + 4)}" text-anchor="end" ${FONT}>${esc(label)}</text>`);
  if (ax.y2) for (const { v, label } of ax.y2.ticks().major) out.push(`<text x="${r.x + r.w + 6}" y="${f(py(ax.y2, v) + 4)}" ${FONT}>${esc(label)}</text>`);
  out.push(`<rect x="${r.x}" y="${r.y}" width="${r.w}" height="${r.h}" fill="none" stroke="#333"/>`);
  }
  const { spec } = model;
  if (spec.x?.label) out.push(`<text x="${r.x + r.w / 2}" y="${model.height - 6}" text-anchor="middle" ${FONT}>${esc(spec.x.label)}</text>`);
  if (spec.y?.label) out.push(`<text transform="translate(12 ${r.y + r.h / 2}) rotate(-90)" text-anchor="middle" ${FONT}>${esc(spec.y.label)}</text>`);
  if (spec.y2?.label) out.push(`<text transform="translate(${model.width - 12} ${r.y + r.h / 2}) rotate(90)" text-anchor="middle" ${FONT}>${esc(spec.y2.label)}</text>`);
  if (spec.title) out.push(`<text x="${r.x + r.w / 2}" y="18" text-anchor="middle" font-size="13" font-weight="600" fill="#111" font-family="Pretendard, sans-serif">${esc(spec.title)}</text>`);
  // 범례: 이름 있는 층만. 위치 tl(기본·옛 모양)·tr·bl·br, show:false 면 없음(차트 꾸미기). 글 폭은 글자 수 × 6.5 로 어림 [AI 제안].
  const names = model.layers.filter((l) => l.name), lg = spec.legend ?? {};
  if (lg.show !== false && names.length) {
    const w = 32 + 6.5 * Math.max(...names.map((l) => String(l.name).length)), right = lg.pos === "tr" || lg.pos === "br", bottom = lg.pos === "bl" || lg.pos === "br";
    const x0 = right ? r.x + r.w - w : r.x + 8;
    let ly = bottom ? r.y + r.h - 8 - 16 * (names.length - 1) : r.y + 14;
    for (const l of names) { out.push(`<rect x="${x0}" y="${ly - 8}" width="10" height="10" fill="${esc(l.color)}"/><text x="${x0 + 16}" y="${ly + 1}" ${FONT}>${esc(l.name)}</text>`); ly += 16; }
  }
  return out.join("");
}

const wrap = (model, inner) => `<svg xmlns="http://www.w3.org/2000/svg" width="${model.width}" height="${model.height}" viewBox="0 0 ${model.width} ${model.height}">${inner}</svg>`;

// 캔버스 위에 겹치는 덧그림(데이터 없음, 배경 투명).
export const overlaySvg = (model) => wrap(model, axisMarkup(model));

// 한 층의 벡터 모양. NaN 끊김 = 새 'M'.
function layerMarkup(model, layer) {
  const p = pixelsOf(model, layer);
  if (layer.kind === "line") {
    const d = layer.segments.map(([s, n]) => {
      let q = `M${f(p[2 * s])} ${f(p[2 * s + 1])}`;
      for (let i = s + 1; i < s + n; i++) q += `L${f(p[2 * i])} ${f(p[2 * i + 1])}`;
      return q;
    }).join("");
    return d ? `<path d="${d}" fill="none" stroke="${esc(layer.color)}" stroke-width="${layer.width ?? 1.5}" stroke-linejoin="round"/>` : "";
  }
  const h = layer.size / 2;
  return `<g fill="${esc(layer.color)}">${layer.segments.flatMap(([s, n]) => Array.from({ length: n }, (_, k) => `<rect x="${f(p[2 * (s + k)] - h)}" y="${f(p[2 * (s + k) + 1] - h)}" width="${layer.size}" height="${layer.size}"/>`)).join("")}</g>`;
}

// 내보내기: 흰 배경 + (spec.backdrop: 도면 위 그래프의 도면 SVG 조각) + 격자·축 + 사각형으로 자른 데이터(계획서: 인쇄·PDF 는 SVG 벡터).
export function exportSvg(model) {
  const { rect: r } = model;
  const clip = `<clipPath id="plot-clip"><rect x="${r.x}" y="${r.y}" width="${r.w}" height="${r.h}"/></clipPath>`;
  const data = model.layers.map((l) => layerMarkup(model, l)).join("");
  return wrap(model, `<defs>${clip}</defs><rect width="${model.width}" height="${model.height}" fill="#fff"/>${model.spec.backdrop ?? ""}${axisMarkup(model)}<g clip-path="url(#plot-clip)">${data}</g>`);
}
