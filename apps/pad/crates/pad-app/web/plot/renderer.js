// Worker 안의 렌더러: 캔버스 하나·백엔드 하나로 보이는 모든 그래프를 차례로 그리고 ImageBitmap 으로 내보낸다(계획서 8.3).
// 컨텍스트가 사라지면(device.lost / webglcontextlost) 다음 단계 백엔드로 다시 만들고 알고 있는 그래프를 모두 다시 그린다.
import { pickBackend } from "./backend.js";
import { Canvas2dBackend } from "./canvas2d.js";
import { prepare } from "./model.js";
import { exportSvg, overlaySvg } from "./svg.js";

const SOFTWARE_MAX_POINTS = 20000; // 소프트웨어 렌더링이면 점 수 축소 [AI 제안: 상한]

export class PlotRenderer {
  // emit(msg): { id, seq, bitmap, overlay, backend } 를 메인 스레드로. opts.pick 은 시험에서 바꿔 끼움.
  constructor(emit, { pick = pickBackend, order } = {}) {
    this.emit = emit; this.pick = pick; this.order = order;
    this.specs = new Map(); // id → { seq, spec } (다시 그리기용)
    this.queue = Promise.resolve();
    this.backend = null; this.index = 0; this.log = [];
  }

  async ensure(from = 0) {
    if (this.backend && from === 0) return;
    this.backend?.destroy();
    const { backend, index } = await this.pick({ order: this.order, from, log: this.log });
    this.backend = backend; this.index = index;
    backend.onlost = (why) => { this.log.push(`${backend.name} 잃음: ${why}`); this.recover(); };
  }

  // 컨텍스트를 잃으면 같은 백엔드를 다시 쓰지 않고 다음 단계로 내려간다.
  recover() {
    return this.run(async () => {
      const from = this.index + 1;
      this.backend = null;
      await this.ensure(from);
      for (const [id, { seq, spec }] of this.specs) await this.draw(id, seq, spec);
    }).catch((e) => this.emit({ error: e.message }));
  }

  run(fn) { return (this.queue = this.queue.then(fn, fn)); }

  render(id, seq, spec) {
    this.specs.set(id, { seq, spec });
    return this.run(async () => {
      if (this.specs.get(id)?.seq !== seq) return; // 더 새 명세가 와 있으면 건너뜀
      await this.ensure();
      await this.draw(id, seq, spec);
    }).catch((e) => this.emit({ id, seq, error: e.message }));
  }

  model(spec) { return prepare(spec, { maxPoints: this.backend.software ? SOFTWARE_MAX_POINTS : 0 }); }

  // 굵은 선(계열 style.width): GPU 선은 1 픽셀뿐이라 그런 그래프만 캔버스 2D 로 그린다 [AI 제안, 차트 꾸미기].
  async backendFor(model) {
    if (!model.layers.some((l) => l.kind === "line" && l.width)) return this.backend;
    if (!this.flat) { this.flat = new Canvas2dBackend(); await this.flat.init(new OffscreenCanvas(64, 64)); }
    return this.flat;
  }

  async draw(id, seq, spec) {
    let model = this.model(spec);
    const be = await this.backendFor(model);
    if (be !== this.backend) model = prepare(spec, { maxPoints: SOFTWARE_MAX_POINTS }); // 2D 캔버스로 갈 때는 2D 점 수 상한
    be.resize(model.width, model.height);
    await be.draw(model);
    const bitmap = be.canvas.transferToImageBitmap?.() ?? (await createImageBitmap(be.canvas));
    this.emit({ id, seq, bitmap, overlay: overlaySvg(model), backend: this.backend.name });
  }

  drop(id) { this.specs.delete(id); }

  // SVG 내보내기(백엔드 무관, 데이터까지 벡터). 명세가 없으면 null.
  exportSvg(id) {
    const e = this.specs.get(id);
    return e ? exportSvg(prepare(e.spec)) : null;
  }
}
