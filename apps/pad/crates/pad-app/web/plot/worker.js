// 그래프 Worker (module worker). 메시지: {type:'render',id,seq,spec} · {type:'drop',id} · {type:'svg',id,req} · {type:'info'}
// 모듈 Worker 이므로 `new Worker(url, { type: "module" })` 로 띄운다. force 는 시험용(백엔드 이름 하나만 시도).
import { PlotRenderer } from "./renderer.js";
import { ORDER } from "./backend.js";

let renderer;
const get = (force) => (renderer ??= new PlotRenderer((m) => self.postMessage(m, m.bitmap ? [m.bitmap] : []), { order: force ? [force] : ORDER }));

self.onmessage = ({ data: m }) => {
  if (m.type === "render") get(m.force).render(m.id, m.seq, m.spec);
  else if (m.type === "drop") renderer?.drop(m.id);
  else if (m.type === "svg") self.postMessage({ type: "svg", req: m.req, id: m.id, svg: renderer?.exportSvg(m.id) ?? null });
  else if (m.type === "info") self.postMessage({ type: "info", backend: renderer?.backend?.name ?? null, log: renderer?.log ?? [] });
};
