// 자동 연결·자동 분류 화면 시험(사용자 2026-12-30) — 브라우저 안 새 볼트와 지어낸 노트로: 제안 목록, 폴더·태그 따로 고르기, 적용·링크 고침·한 번에 되돌리기, 뜻 찾기가 있을 때와 없을 때, 옮김 알림(메모판 노트 카드).
// 사용: node suggest_screen.mjs <앱 주소> <크롬 경로> <캡처 폴더>
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node suggest_screen.mjs <앱 주소> <크롬 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };
const cdp = launchEdge(edge, { profilePrefix: "ergo-suggest-", outDir, logMax: 4000, timeout: 20000, shotDelay: 300 });
const { page, ev, waitFor, shot, cleanup, connect } = cdp;
const J = JSON.stringify, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PUMP = "유압 펌프 압력 배관 누유 점검 오일 온도", GAUGE = "게이지 영점 교정 시편 측정 성적서 표준기";
const NOTES = {
  ...Object.fromEntries([1, 2, 3, 4].map((i) => [`설비/펌프 ${i}호.md`, `---\ntags: [유압]\n---\n${PUMP} ${i}호기 기록\n`])),
  ...Object.fromEntries([1, 2, 3, 4].map((i) => [`시험/교정 ${i}차.md`, `---\ntags: [교정]\n---\n${GAUGE} ${i}회차 기록\n`])),
  "새 메모.md": "유압 펌프 배관 누유 점검, 오일 온도 확인. 토크 렌치를 챙긴다.\n",
  "영점 메모.md": "게이지 영점 교정, 시편 측정과 표준기 성적서\n",
  "토크 렌치.md": "조임 값 표\n",
  "가리키는 노트.md": "[[새 메모]] 를 본다\n",
};
const FAKE = `(() => { window.__near = "ok"; window.__shell = []; window.__ergo = { report: async () => {}, invoke: async (cmd, a) => { window.__shell.push([cmd, a]);
  if (cmd === "ergo_note_near") return window.__near === "off" ? { status: "off", message: "모델 없음", near: {} } : { status: "ok", near: Object.fromEntries(a.paths.map((p) => [p, [["시험/교정 1차.md", 0.8], ["시험/교정 2차.md", 0.3]]])) };
  throw new Error("모르는 명령 " + cmd); } }; return true; })()`;
const read = (p) => ev(`(async () => { try { return await window.__odyssey.S.vault.readText(${J(p)}); } catch { return null; } })()`);
const has = (p) => ev(`window.__odyssey.S.vault.exists(${J(p)})`);
const clickIn = (sel, text) => ev(`(() => { const b = [...document.querySelectorAll(${J(sel)})].find((x) => (x.textContent + (x.title || "")).includes(${J(text)})); if (!b) return false; b.click(); return true; })()`);
const go = () => ev(`document.querySelector(".suggest-dialog .dialog-foot .btn:last-child")?.textContent`);
const goClick = () => ev(`document.querySelector(".suggest-dialog .dialog-foot .btn:last-child").click()`);
const rowOf = (p, rest) => `document.querySelector('.sg-row[data-path="${p}"]')${rest}`;
const closeDlg = async () => { await clickIn(".suggest-dialog .dialog-foot .btn", "닫기"); await sleep(400); };

try {
  await connect();
  await page("Runtime.enable"); await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 1200, height: 860, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });
  await waitFor(`document.querySelector(".start")`);
  await clickIn(".start .btn", "브라우저 안에 새 볼트");
  await waitFor(`document.querySelector(".dialog .btn.primary")`);
  await ev(`document.querySelector(".dialog .btn.primary").click()`);
  check("볼트가 열림", await waitFor(`document.querySelector(".shell .doc-title")`));
  await ev(`(async () => { const { S, refreshFiles, renderFiles } = window.__odyssey; for (const d of ["설비", "시험"]) await S.vault.mkdir(d); for (const [p, t] of Object.entries(${J(NOTES)})) await S.vault.writeText(p, t); await refreshFiles(); renderFiles(); return true; })()`);
  await ev(FAKE);

  // 자동 분류
  check("페이지 목록 도구에 [자동 분류]", await clickIn(".side .ib, .tool-row .ib", "자동 분류"));
  check("목록이 뜸", await waitFor(`document.querySelectorAll(".suggest-dialog .sg-row").length`), await ev(`(document.querySelector(".suggest-dialog")?.textContent || "창 없음") + " / " + [...document.querySelectorAll(".toast")].map((t) => t.textContent).join()`));
  const pick = JSON.parse(await ev(`JSON.stringify([...document.querySelectorAll(".sg-row")].map((r) => ({ p: r.dataset.path, to: r.querySelector("select")?.value, sure: r.querySelector(".sg-part input")?.checked, tags: [...r.querySelectorAll(".sg-tag")].map((t) => [t.textContent.replace("확인 필요", ""), t.querySelector("input").checked]), like: r.textContent.includes("비슷한 노트: ") })))`));
  const pump = pick.find((r) => r.p === "새 메모.md"), zero = pick.find((r) => r.p === "영점 메모.md");
  check("폴더·태그 제안과 까닭, 확실한 것은 미리 고름", pump?.to === "설비" && pump.sure && J(pump.tags) === J([["#유압", true]]) && zero?.to === "시험" && zero.sure && pick.every((r) => r.like), J(pick));
  check("폴더에 있고 태그도 있는 노트는 안 나옴", !pick.some((r) => r.p.includes("/")));
  await shot("suggest-sort.png");
  await ev(rowOf("새 메모.md", `.querySelector(".sg-tag input").click()`)); // 폴더만
  await ev(rowOf("영점 메모.md", `.querySelector(".sg-part input").click()`)); // 태그만
  await ev(`(() => { for (const r of document.querySelectorAll(".sg-row")) if (!["새 메모.md", "영점 메모.md"].includes(r.dataset.path)) for (const i of r.querySelectorAll("input:checked")) i.click(); return true; })()`);
  check("적용 단추에 폴더·태그 수를 따로", (await go()) === "폴더 1개 · 태그 1개 적용", await go());
  await goClick(); await waitFor(`document.querySelector(".suggest-dialog .dialog-foot .btn:last-child").textContent === "되돌리기"`);
  check("폴더만 고른 노트: 옮겨지고 글은 그대로", (await read("설비/새 메모.md")) === NOTES["새 메모.md"] && !(await has("새 메모.md")));
  check("태그만 고른 노트: 제자리에 태그만", /^---\ntags: .*교정.*\n---\n게이지/.test(await read("영점 메모.md")), J(await read("영점 메모.md")));
  check("옮긴 노트를 가리키던 링크는 그대로 이어짐", await ev(`window.__odyssey.S.index.outgoing("가리키는 노트.md").some((o) => o.resolved === "설비/새 메모.md")`));
  check("껍데기에 옮김을 알림(메모판 노트 카드)", await ev(`window.__shell.some(([c, a]) => c === "ergo_note_moved" && JSON.stringify(a.moves) === ${J(J([["새 메모.md", "설비/새 메모.md"]]))})`));
  await goClick(); await waitFor(`document.querySelector(".suggest-dialog").textContent.includes("되돌렸어요")`);
  check("[되돌리기] 한 번에 폴더·태그 모두 처음대로", (await read("새 메모.md")) === NOTES["새 메모.md"] && (await read("영점 메모.md")) === NOTES["영점 메모.md"] && !(await has("설비/새 메모.md")) && (await read("가리키는 노트.md")) === NOTES["가리키는 노트.md"]);
  await closeDlg();

  // 자동 연결
  await ev(`window.__odyssey.openFile("새 메모.md")`); await waitFor(`document.querySelector(".nav-acts")`); await sleep(500);
  check("노트 제목 줄에 [자동 연결]", await clickIn(".nav-acts .ib", "자동 연결"));
  await waitFor(`document.querySelectorAll(".suggest-dialog .sg-row").length`);
  const links = JSON.parse(await ev(`JSON.stringify([...document.querySelectorAll(".sg-row")].map((r) => [r.dataset.path, r.querySelector("input").checked, r.textContent.includes("확인 필요")]))`));
  check("이름이 나온 노트만 미리 고르고, 비슷한 노트는 확인 필요", J(links[0]) === J(["토크 렌치.md", true, false]) && links.length > 1 && links.slice(1).every((l) => !l[1] && l[2]), J(links));
  check("뜻으로만 비슷한 노트도 나옴, 이미 이어진 노트는 안 나옴", links.some((l) => l[0] === "시험/교정 1차.md") && !links.some((l) => l[0] === "가리키는 노트.md"), J(links));
  await shot("suggest-link.png");
  await ev(rowOf("설비/펌프 1호.md", `.querySelector("input").click()`));
  check("고른 수", (await go()) === "고른 2개 연결", await go());
  await goClick(); await waitFor(`document.querySelector(".suggest-dialog .dialog-foot .btn:last-child").textContent === "되돌리기"`);
  const linked = await read("새 메모.md");
  check("그 자리는 링크로, 비슷한 노트는 끝 '관련 노트'에", linked === "유압 펌프 배관 누유 점검, 오일 온도 확인. [[토크 렌치]]를 챙긴다.\n\n## 관련 노트\n\n- [[펌프 1호]]\n", J(linked));
  check("상대 노트의 백링크에 나옴", await ev(`["토크 렌치.md", "설비/펌프 1호.md"].every((p) => window.__odyssey.S.index.backlinks(p).some((b) => b.source === "새 메모.md"))`));
  await goClick(); await waitFor(`document.querySelector(".suggest-dialog").textContent.includes("되돌렸어요")`);
  check("[되돌리기]", (await read("새 메모.md")) === NOTES["새 메모.md"], J(await read("새 메모.md")));
  await closeDlg();

  // 뜻 찾기가 없을 때(모델 없음·단독판)
  for (const [name, js] of [["모델 없음", `window.__near = "off"; true`], ["단독판", `delete window.__ergo; true`]]) {
    await ev(js); await clickIn(".nav-acts .ib", "자동 연결"); await waitFor(`document.querySelectorAll(".suggest-dialog .sg-row").length`);
    check(name + ": 낱말만으로 제안하고 오류 없음", await ev(`!!${rowOf("설비/펌프 1호.md", "")} && !${rowOf("시험/교정 1차.md", "")}`));
    await closeDlg();
  }
  check("창을 닫기만 하면 아무 노트도 안 바뀜", (await read("새 메모.md")) === NOTES["새 메모.md"] && (await read("영점 메모.md")) === NOTES["영점 메모.md"]);
  await page("Emulation.setDeviceMetricsOverride", { width: 420, height: 800, deviceScaleFactor: 1, mobile: false }); await sleep(400);
  await clickIn(".nav-acts .ib", "자동 연결"); await waitFor(`document.querySelectorAll(".suggest-dialog .sg-row").length`);
  check("좁은 창(420)에서 옆으로 넘치지 않음", await ev(`(() => { const b = document.querySelector(".suggest-dialog .dialog-body"); return b.scrollWidth <= b.clientWidth + 1; })()`));
  await shot("suggest-narrow.png");
} catch (e) { check("시험 중 예외 없음", false, String((e && e.stack) || e)); }
await cleanup();
console.log(`\n통과 ${pass} · 실패 ${fail}`);
process.exit(fail ? 1 : 0);
