// 캔버스 2D 백엔드(마지막 대체). 데이터만 사각형 안에 그린다 — 축·글자는 SVG 덧그림.
import { pixelsOf } from "./model.js";

export function draw2d(ctx, model) {
  const { rect: r, width, height } = model;
  ctx.clearRect(0, 0, width, height);
  ctx.save();
  ctx.beginPath(); ctx.rect(r.x, r.y, r.w, r.h); ctx.clip();
  for (const layer of model.layers) {
    const p = pixelsOf(model, layer);
    if (layer.kind === "line") {
      ctx.strokeStyle = layer.color; ctx.lineWidth = layer.width ?? 1.5; ctx.lineJoin = "round";
      ctx.beginPath();
      for (const [s, n] of layer.segments) {
        ctx.moveTo(p[2 * s], p[2 * s + 1]);
        for (let i = s + 1; i < s + n; i++) ctx.lineTo(p[2 * i], p[2 * i + 1]);
      }
      ctx.stroke();
    } else {
      ctx.fillStyle = layer.color;
      const h = layer.size / 2;
      for (const [s, n] of layer.segments) for (let i = s; i < s + n; i++) ctx.fillRect(p[2 * i] - h, p[2 * i + 1] - h, layer.size, layer.size);
    }
  }
  ctx.restore();
}

export class Canvas2dBackend {
  name = "canvas2d";
  async init(canvas) { this.canvas = canvas; this.ctx = canvas.getContext("2d"); if (!this.ctx) throw new Error("2d 컨텍스트 없음"); }
  resize(w, h) { this.canvas.width = w; this.canvas.height = h; }
  async draw(model) { draw2d(this.ctx, model); }
  destroy() {}
}
