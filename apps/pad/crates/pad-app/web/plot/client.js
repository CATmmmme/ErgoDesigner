// 메인 스레드 쪽: Worker 하나를 공유하고, 그래프마다 <canvas>(bitmaprenderer) + SVG 덧그림에 결과를 옮긴다.
// 큰 데이터는 이진 전송: series[].xy 의 ArrayBuffer 를 복사 없이 넘긴다(넘기면 호출자의 배열은 비워짐 — 다시 쓰려면 slice() 로 복사해 넘길 것).

// 전송 목록: spec 안의 서로 다른 ArrayBuffer.
export function transferList(spec) {
  return [...new Set((spec.series ?? []).filter((s) => s.xy).map((s) => s.xy.buffer))]; // 극좌표(theta·r)·등고선(grid)은 xy 가 없다
}

export class PlotClient {
  // worker 는 시험에서 바꿔 끼움. 기본: 같은 폴더의 worker.js.
  constructor({ worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" }) } = {}) {
    this.worker = worker; this.seq = 0; this.views = new Map(); this.reqs = new Map(); this.reqSeq = 0;
    worker.onmessage = ({ data: m }) => this.onMessage(m);
  }

  // view = { canvas: HTMLCanvasElement, overlay: HTMLElement }. 같은 id 는 마지막 호출만 화면에 반영(낡은 결과 버림).
  render(id, view, spec, force) {
    this.views.set(id, { view, seq: ++this.seq });
    this.worker.postMessage({ type: "render", id, seq: this.seq, spec, force }, transferList(spec));
  }

  onMessage(m) {
    if (m.type === "svg") return this.reqs.get(m.req)?.(m.svg);
    if (m.type === "info") return this.reqs.get("info")?.(m);
    const e = this.views.get(m.id);
    if (m.bitmap && (!e || e.seq > m.seq)) return m.bitmap.close(); // 더 새 요청이 있음. 컨텍스트 복구 때의 재그림(seq 같음)은 반영
    if (m.error) return this.onerror?.(m);
    const { canvas, overlay } = e.view;
    canvas.width = m.bitmap.width; canvas.height = m.bitmap.height;
    canvas.getContext("bitmaprenderer").transferFromImageBitmap(m.bitmap);
    overlay.innerHTML = m.overlay;
    e.backend = m.backend;
  }

  drop(id) { this.views.delete(id); this.worker.postMessage({ type: "drop", id }); }

  exportSvg(id) {
    return new Promise((res) => { const req = ++this.reqSeq; this.reqs.set(req, (s) => { this.reqs.delete(req); res(s); }); this.worker.postMessage({ type: "svg", id, req }); });
  }

  info() { return new Promise((res) => { this.reqs.set("info", res); this.worker.postMessage({ type: "info" }); }); }
}
