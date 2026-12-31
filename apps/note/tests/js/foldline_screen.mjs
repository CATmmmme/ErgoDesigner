// 머리 없는 Edge 화면 시험 — 도구 줄은 좁아도 한 줄(사용자 2026-12-30). 폴더 DB·캔버스·표·그림의 도구 줄이 폭마다 한 줄인지,
// 넘친 것이 [⋯] 안에 모두 있고 거기서 눌러도 듣는지 본다. 사용: node foldline_screen.mjs <앱 주소> <Edge 경로> <임시 폴더>
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { ok ? pass++ : fail++; console.log(`${ok ? "ok" : "not ok"} - ${name}${ok || !detail ? "" : " — " + detail}`); };
const { page, ev, waitFor, cleanup, connect } = launchEdge(edge, { profilePrefix: "ergo-foldline-", outDir });
const S = "window.__odyssey.S";
const WIDTHS = [1440, 1100, 900, 640, 480, 360];
const size = async (w) => { await page("Emulation.setDeviceMetricsOverride", { width: w, height: 800, deviceScaleFactor: 1, mobile: false }); await sleep(300); await ev("new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(1))))"); };
const click = async (js) => { const [x, y] = JSON.parse(await ev(`(() => { const r = (${js}).getBoundingClientRect(); return JSON.stringify([r.left + r.width / 2, r.top + r.height / 2]); })()`)); for (const type of ["mousePressed", "mouseReleased"]) await page("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }); await sleep(200); };
/** 줄 안의 보이는 것들: 줄 수·줄 밖으로 나간 것·접힌 수·전체 수 */
const look = (sel) => ev(`(() => { const L = [...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.getClientRects().length); if (!L) return "null";
  const b = L.getBoundingClientRect(), kids = [...L.children].filter((e) => !e.matches(".fold-pop, .odb-pop") && e.getClientRects().length).map((e) => [e, e.getBoundingClientRect()]).sort((a, c) => a[1].top - c[1].top);
  let rows = 1, bottom = kids[0][1].bottom; for (const [, r] of kids) { if (r.top >= bottom - 3) rows++; bottom = Math.max(bottom, r.bottom); }
  const all = [...L.querySelectorAll("button, input, a")].filter((e) => !e.matches(".fold-more") && !e.hidden);
  return JSON.stringify({ rows, w: Math.round(b.width), out: kids.filter(([, r]) => r.right > b.right + 1 || r.left < b.left - 1).map(([e]) => (e.textContent || e.className).trim().slice(0, 12)), folded: L.querySelectorAll(".fold-pop > *").length, all: all.length }); })()`).then(JSON.parse);
async function sweep(name, sel, wantFold = true) {
  const bad = [], counts = new Set(); let folded = 0;
  for (const w of WIDTHS) { await size(w); const r = await look(sel); if (!r) { bad.push(`${w}: 줄이 없음`); continue; } if (r.rows > 1 || r.out.length) bad.push(`${w}(${r.w}px): ${r.rows}줄 ${r.out.join(",")}`); counts.add(r.all); folded = Math.max(folded, r.folded); }
  check(`${name}: 폭 ${WIDTHS[0]}~${WIDTHS.at(-1)} 에서 한 줄, 줄 밖으로 나간 것 없음`, !bad.length, bad.join(" · "));
  check(`${name}: 접혀도 없어진 단추가 없음`, counts.size === 1 && (!wantFold || folded > 0), JSON.stringify({ counts: [...counts], folded }));
}
/** 폭 360 에서 [⋯] 를 진짜로 눌러, 뜬 창이 화면 안에 있고 그 안의 단추가 듣는지 */
async function openMore(name, sel) {
  await size(360);
  await click(`[...document.querySelectorAll(${JSON.stringify(sel + " .fold-more")})].find((e) => e.getClientRects().length)`);
  const p = JSON.parse(await ev(`(() => { const e = [...document.querySelectorAll(".fold-pop")].find((x) => x.getClientRects().length); if (!e) return "null"; const r = e.getBoundingClientRect(); return JSON.stringify([r.left, r.right, r.top, r.bottom].map(Math.round)); })()`));
  check(`${name}: [⋯] 를 누르면 화면 안에 뜸`, !!p && p[0] >= 0 && p[1] <= 360 && p[3] <= 800, JSON.stringify(p));
}
const inPop = (t) => `[...document.querySelectorAll(".fold-pop:not([hidden]) button")].find((b) => (b.textContent + (b.title || "")).includes(${JSON.stringify(t)}))`;

try {
  await connect(); await page("Runtime.enable"); await page("Page.enable"); await size(1440);
  await page("Page.navigate", { url });
  await waitFor(`document.querySelector(".start")`);
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`); await ev(`document.querySelector(".dialog .btn.primary").click()`);
  await waitFor(`document.querySelector(".shell .doc-title")?.value === "환영해요"`);
  await ev(`(async () => { const v = ${S}.vault; await v.mkdir("과제"); for (const [n, s] of [["하나", "진행"], ["둘", "끝"]]) await v.writeText("과제/" + n + ".md", "---\\n상태: " + s + "\\n---\\n본문");
    await v.writeText("표.csv", "가,나,다\\n1,2,3\\n"); await v.writeText("판.canvas", JSON.stringify({ nodes: [{ id: "a", type: "text", text: "카드", x: 0, y: 0, width: 200, height: 100 }], edges: [] }));
    await v.writeText("그림.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="80" height="60"><rect width="80" height="60" fill="teal"/></svg>'); await window.__odyssey.refreshFiles(); })()`);
  const openFile = async (f, sel) => { await size(1440); await ev(`window.__odyssey.openFile(${JSON.stringify(f)})`); await waitFor(`[...document.querySelectorAll(${JSON.stringify(sel)})].some((e) => e.getClientRects().length)`); await sleep(300); };

  await ev(`window.__odysseyDb.openFolderDb("과제")`); await waitFor(`document.querySelector(".odb-line .odb-tools")`); await sleep(300);
  await sweep("폴더 DB 보기 탭 + 도구", ".odb-line", false); await sweep("폴더 DB 도구", ".odb-tools");
  await openMore("폴더 DB", ".odb-tools");
  await click(inPop("거르기"));
  check("폴더 DB: 접힌 [거르기] 를 누르면 거르기 창이 화면 안에 뜸", await waitFor(`(() => { const r = document.querySelector(".odb-tools-pop")?.getBoundingClientRect(); return r && r.left >= 0 && r.right <= innerWidth + 1; })()`, 2000));

  await openFile("판.canvas", ".cv-toolbar"); await sweep("캔버스 도구", ".cv-toolbar"); await openMore("캔버스", ".cv-toolbar");
  await click(inPop("그룹"));
  check("캔버스: 접힌 [그룹] 이 듣고 창은 닫힘", await waitFor(`document.querySelectorAll(".cv-node").length === 2 || document.querySelector(".cv-group")`, 2000) && !(await ev(`!!document.querySelector(".fold-pop:not([hidden])")`)));
  await size(1440);
  check("캔버스: 다시 넓히면 접힌 것이 줄로 돌아옴", (await look(".cv-toolbar")).folded < 6);

  await openFile("표.csv", ".fv-sheet-wrap .fv-bar"); await sweep("표 도구", ".fv-sheet-wrap .fv-bar"); await openMore("표", ".fv-sheet-wrap .fv-bar");
  const rows = () => ev(`document.querySelectorAll(".fv-sheet-wrap tr").length`), before = await rows();
  await click(inPop("줄 지우기"));
  check("표: 접힌 [줄 지우기] 가 들음", (await rows()) === before - 1, `${before} → ${await rows()}`);

  await openFile("그림.svg", ".fv-image-wrap .fv-bar"); await sweep("그림 도구", ".fv-image-wrap .fv-bar"); await openMore("그림", ".fv-image-wrap .fv-bar");
} catch (e) { check("시험 중 예외 없음", false, String(e.stack || e)); } finally { await cleanup(); }
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
