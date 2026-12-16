// 헤드리스 브라우저(--headless=new)로 3D 도식 영역(등각 SVG 카드)을 펼쳐 본다(창 없음): 견본 장면 둘 × 밝게·어둡게에서 카드에 부품이 그려지고, 인쇄용 PNG(snapshotNow)가 비어 있지 않고, 보기 전용이고, 두 테마의 바탕색이 다르다.
// 사용: BROWSER=<msedge.exe 경로> node selector3d_smoke.mjs   (TEMP 를 저장소 밖 임시 폴더로 주면 프로필도 거기에 생김)
// 종료코드: 검사가 틀리면 1, 브라우저 경로가 없으면 2. 통합 때 browser_smoke.mjs 시나리오로 옮겨 붙이거나 이 파일을 그대로 돌린다.
import { join } from "node:path";
import { runStaticSmoke, testsDir, webDir } from "./common/static_smoke.mjs";

const route = (name) => {
  if (name === "/") return join(testsDir, "selector3d_smoke.html");
  if (name.startsWith("/web/") && !name.includes("..")) return join(webDir, name.slice(5));
  if (name.startsWith("/fixtures/scene/") && !name.includes("..")) return join(testsDir, name.slice(1));
  return null;
};
const body = await runStaticSmoke({ route, flags: [], prefix: "sel3d-smoke" });
console.log(JSON.stringify(body, null, 1));
if (body.error) process.exit(1);
const bad = [];
for (const r of body.results) {
  if (r.state !== "live") bad.push(`${r.theme} ${r.name}: 상태 ${r.state}`);
  if (!(r.nonEmpty > 0.002)) bad.push(`${r.theme} ${r.name}: 인쇄용 PNG 가 비어 있음(${r.nonEmpty})`);
  if (!(r.parts >= 3)) bad.push(`${r.theme} ${r.name}: 그린 부품 ${r.parts}`);
  if (!r.readonly) bad.push(`${r.theme} ${r.name}: 보기 전용이 아님`);
}
if (bad.length) { console.error(bad.join("\n")); process.exit(1); }
process.exit(0);
