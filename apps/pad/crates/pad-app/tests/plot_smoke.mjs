// 헤드리스 브라우저(--headless=new)로 web/plot 을 Worker 째 돌려 백엔드별 픽셀을 확인한다. 창 없음.
// 사용: BROWSER=<msedge.exe 경로> node plot_smoke.mjs   (TEMP 를 저장소 밖 임시 폴더로 주면 프로필도 거기에 생김)
// 종료코드: canvas2d 가 틀리면 1. WebGPU·WebGL2 는 이 PC 에 GPU/드라이버가 없을 수 있어 결과만 출력한다.
import { join } from "node:path";
import { runStaticSmoke, testsDir, webDir } from "./common/static_smoke.mjs";

const route = (name) => (name === "/" ? join(testsDir, "plot_smoke.html") : /^\/plot\/[\w.]+\.js$/.test(name) ? join(webDir, name) : null);
const body = await runStaticSmoke({ route, flags: ["--enable-unsafe-webgpu"], prefix: "plot-smoke" });
console.log(JSON.stringify(body, null, 1));
process.exit(body.error || body.results.some((r) => r.force === "canvas2d" && Object.values(r.checks).some((v) => v !== true)) ? 1 : 0);
