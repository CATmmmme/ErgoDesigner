// 헤드리스 브라우저(--headless=new)로 web/plot3d 를 실제 WebGL 로 그려 본다(창 없음): 곡면·산점 × 밝게·어둡게에서 캔버스가 비어 있지 않고, 치운 뒤 캔버스가 떨어지고 문맥이 풀렸는지.
// 사용: BROWSER=<msedge.exe 경로> node plot3d_smoke.mjs
// 종료코드: 검사가 틀리면 1, WebGL 을 못 쓰는 PC 면 2(건너뜀 — 결과만 출력).
import { join } from "node:path";
import { runStaticSmoke, testsDir, webDir } from "./common/static_smoke.mjs";

const route = (name) => {
  if (name === "/") return join(testsDir, "plot3d_smoke.html");
  if (name.startsWith("/web/") && !name.includes("..")) return join(webDir, name.slice(5));
  return null;
};
const body = await runStaticSmoke({ route, flags: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"], prefix: "plot3d-smoke" });
console.log(JSON.stringify(body, null, 1));
if (body.error) process.exit(1);
if (body.results.some((r) => r.msg)) { console.warn("WebGL 을 못 써서 건너뜀"); process.exit(2); }
const bad = [];
for (const r of body.results) {
  const k = `${r.theme} ${r.name}`;
  if (!(r.inkFrac > 0.01)) bad.push(`${k}: 캔버스가 비어 있음(${r.inkFrac})`);
  if (r.name === "surface" && !(r.centerAlpha > 200)) bad.push(`${k}: 곡면 가운데가 비어 있음(${r.centerAlpha})`);
  if (!r.removed) bad.push(`${k}: 치운 뒤 캔버스가 남음`);
  if (r.lost === false) bad.push(`${k}: 치운 뒤 WebGL 문맥이 안 풀림`);
}
if (bad.length) { console.error(bad.join("\n")); process.exit(1); }
process.exit(0);
