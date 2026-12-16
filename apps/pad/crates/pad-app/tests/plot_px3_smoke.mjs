// 헤드리스 브라우저(--headless=new)로 그래프 영역 화면이 극좌표·등고선·3D 곡면·3D 산점을 실제 브라우저(Worker·WebGL)로 그리는지, 3D 는 영역을 떼면 치우는지(창 없음).
// 사용: BROWSER=<msedge.exe 경로> node plot3d_smoke.mjs
// 종료코드: 검사가 틀리면 1, WebGL 을 못 쓰는 PC 면 2(건너뜀 — 결과만 출력).
import { join } from "node:path";
import { runStaticSmoke, testsDir, webDir } from "./common/static_smoke.mjs";

const route = (name) => {
  if (name === "/") return join(testsDir, "plot_px3_smoke.html");
  if (name.startsWith("/web/") && !name.includes("..")) return join(webDir, name.slice(5));
  return null;
};
const body = await runStaticSmoke({ route, flags: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"], prefix: "plot-px3-smoke" });
console.log(JSON.stringify(body, null, 1));
if (body.error) process.exit(1);
if (body.results.some((r) => r.msg)) { console.warn("WebGL 을 못 써서 건너뜀"); process.exit(2); }
const bad = [];
for (const r of body.results) {
  const k = `${r.theme} ${r.name}`;
  if (!(r.inkFrac > 0.002)) bad.push(`${k}: 캔버스가 비어 있음(${r.inkFrac}) ${r.status}`);
  if ((r.name === "surface" || r.name === "scatter3d") && !r.removed) bad.push(`${k}: 치운 뒤 캔버스가 남음`);
}
if (bad.length) { console.error(bad.join("\n")); process.exit(1); }
process.exit(0);
