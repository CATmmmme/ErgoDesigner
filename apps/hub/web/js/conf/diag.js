// 진단 기록(W9, 원본 diagnostics) 화면 쪽 — 살아 있음 신호를 1초마다 보내고(보이지 않는 동안은 쉼), 화면 안 오류를 기록에 남긴다.
// 기록은 Rust(core diagnostics)가 한다. 기록 때문에 앱이 흔들리면 안 되므로 모든 호출은 오류를 삼킨다.
import { invoke } from "../api.js";

const quiet = (p) => Promise.resolve(p).catch(() => {});
const MAX = 4000;
const asText = (e) => (e && e.stack ? String(e.stack) : String(e)).slice(0, MAX);

export function initDiag() {
  const beat = () => quiet(invoke("conf_diag_heartbeat", { pause: document.hidden }));
  beat();
  setInterval(() => { if (!document.hidden) beat(); }, 1000);
  document.addEventListener("visibilitychange", beat);   // 가려지면 쉬고, 다시 보이면 바로 신호
  window.addEventListener("error", (ev) => quiet(invoke("conf_diag_report", { kind: "js-error", text: `${ev.message} (${ev.filename}:${ev.lineno}:${ev.colno})\n${asText(ev.error)}` })));
  window.addEventListener("unhandledrejection", (ev) => quiet(invoke("conf_diag_report", { kind: "js-rejection", text: asText(ev.reason) })));
}
