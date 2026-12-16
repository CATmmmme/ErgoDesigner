// 능력 검사(계획서 8.3): navigator.gpu 존재만으로 고르지 않고 "만들고 → 작은 시험 렌더 → 픽셀 확인" 통과한 첫 백엔드를 쓴다.
import { prepare } from "./model.js";
import { Canvas2dBackend } from "./canvas2d.js";
import { WebGl2Backend, WebGpuBackend } from "./gpu.js";

export const ORDER = ["webgpu", "webgl2", "canvas2d"];
const CLASSES = { webgpu: WebGpuBackend, webgl2: WebGl2Backend, canvas2d: Canvas2dBackend };

// 시험 곡선: 100점 사인(64×64), 그려진 픽셀이 있어야 통과.
const probeSpec = () => {
  const xy = new Float64Array(200);
  for (let i = 0; i < 100; i++) { xy[2 * i] = i; xy[2 * i + 1] = Math.sin(i / 10); }
  return { width: 64, height: 64, margin: { l: 0, r: 0, t: 0, b: 0 }, x: { min: 0, max: 99 }, y: { min: -1, max: 1 }, series: [{ xy, color: "#0000ff" }] };
};

export const hasInk = (rgba) => { for (let i = 3; i < rgba.length; i += 4) if (rgba[i] > 0) return true; return false; };

// 브라우저/Worker 전용: 백엔드 캔버스를 비트맵으로 읽어 픽셀 확인.
export async function probeRender(backend) {
  backend.resize(64, 64);
  await backend.draw(prepare(probeSpec()));
  const bmp = await createImageBitmap(backend.canvas);
  const c = new OffscreenCanvas(64, 64).getContext("2d");
  c.drawImage(bmp, 0, 0); bmp.close();
  return hasInk(c.getImageData(0, 0, 64, 64).data);
}

// 새 OffscreenCanvas 에 백엔드를 만들어 초기화한다. 컨텍스트 종류는 캔버스에 한 번 정해지므로 시도마다 새 캔버스.
export async function createBackend(name) {
  const b = new CLASSES[name]();
  await b.init(new OffscreenCanvas(64, 64));
  return b;
}

// order[from..] 에서 처음 통과하는 백엔드. create(name)/probe(backend) 는 시험에서 바꿔 끼운다.
export async function pickBackend({ order = ORDER, from = 0, create = createBackend, probe = probeRender, log = [] } = {}) {
  for (let i = from; i < order.length; i++) {
    const name = order[i];
    let b;
    try {
      b = await create(name);
      if (await probe(b)) { log.push(`${name}: 통과`); return { backend: b, index: i }; }
      log.push(`${name}: 시험 렌더 실패`);
    } catch (e) { log.push(`${name}: ${e.message}`); }
    try { b?.destroy(); } catch {}
  }
  throw new Error(`쓸 수 있는 그래프 백엔드 없음: ${log.join(" / ")}`);
}
