// 머리 없는 Edge 화면 시험 — 새 노트가 만들어지는 자리와, 제목을 친 뒤 본문으로 갈 때 초점이 남는지 본다(사용자 2026-12-17).
// 사용: node newnote_screen.mjs <앱 주소> <Edge 경로> <임시 폴더>. 클릭·Tab·Enter 는 CDP 로 보내는 진짜 입력이다(스크립트 click() 은 초점을 안 옮긴다).
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); }
}
const { page, ev, waitFor, cleanup, connect } = launchEdge(edge, { profilePrefix: "ergo-newnote-", outDir });
const S = "window.__odyssey.S";
const press = async (key, code, vk, modifiers = 0, text) => {
  await page("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key, code, windowsVirtualKeyCode: vk, modifiers, ...(text ? { text } : {}) });
  await page("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk, modifiers });
};
const clickAt = async (sel) => {
  const p = JSON.parse(await ev(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return JSON.stringify({ x: r.left + 60, y: r.top + Math.min(12, r.height / 2) }); })()`));
  for (const type of ["mousePressed", "mouseReleased"]) await page("Input.dispatchMouseEvent", { type, ...p, button: "left", clickCount: 1 });
};
const type = (text) => page("Input.insertText", { text });
const path = () => ev(`${S}.view && ${S}.view.path`);
const focusLog = () => ev(`JSON.stringify(window.__focus)`);
const inBody = `!!document.activeElement.closest(".view:not(.view-loading) .cm-content")`;
/** 새 노트를 만들고 제목을 친다(아직 확정 전) */
async function newTitled(title) {
  const prev = await path();
  await press("n", "KeyN", 78, 2);
  await waitFor(`${S}.view.path !== ${JSON.stringify(prev)} && document.activeElement.classList.contains("doc-title") && !document.querySelector(".view-loading")`);
  await sleep(150);
  const made = await path();
  await type(title);
  await ev(`window.__focus = []; true`);
  return made;
}
/** 이름이 바뀌고 다시 그리기까지 끝난 뒤 초점·쓴 글을 본다 */
async function settled(want) {
  const ok = await waitFor(`${S}.view && ${S}.view.path === ${JSON.stringify(want)} && document.querySelector(".doc-title")?.value && !document.querySelector(".view-loading")`);
  await sleep(400);
  return ok;
}

try {
  await connect();
  await page("Runtime.enable");
  await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page("Page.navigate", { url });
  await waitFor(`document.querySelector(".start")`);
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`);
  await ev(`document.querySelector(".dialog .btn.primary").click()`);
  await waitFor(`document.querySelector(".shell .doc-title")?.value === "환영해요"`);
  await ev(`document.addEventListener("focusin", (e) => (window.__focus ||= []).push(e.target.getAttribute("aria-label") || e.target.className || e.target.tagName)); true`);
  await ev(`(async () => { const v = ${S}.vault; await v.mkdir("폴더"); await v.writeText("폴더/안쪽.md", "안쪽 글"); await window.__odyssey.refreshFiles(); await window.__odyssey.openFile("폴더/안쪽.md"); })()`);
  await waitFor(`document.querySelector(".doc-title")?.value === "안쪽"`);

  check("golden_폴더 안 노트를 보다가 Ctrl+N 해도 볼트 맨 위에 만든다", (await newTitled("클릭으로")) === "제목 없음.md", await path());
  await clickAt(".cm-content");
  await settled("클릭으로.md");
  check("regression_제목을 치고 본문을 누르면 초점이 본문에 남는다", await ev(inBody), await focusLog());
  await type("본문 글");
  check("regression_이어서 친 글이 본문에 들어간다", await waitFor(`${S}.docs.get("클릭으로.md")?.text.includes("본문 글")`, 2000));

  await newTitled("엔터로");
  await press("Enter", "Enter", 13, 0, "\r");
  await settled("엔터로.md");
  check("regression_제목에서 Enter 로 가도 초점이 본문에 남는다", await ev(inBody), await focusLog());

  await newTitled("탭으로");
  await press("Tab", "Tab", 9);
  await settled("탭으로.md");
  check("regression_제목에서 Tab 해도 왼쪽 칸으로 튀지 않는다", await ev(`!!document.activeElement.closest(".view") && !document.activeElement.closest(".side")`), await focusLog());

  await newTitled("빠르게");
  await clickAt(".cm-content");
  await type("바로 친 글");
  await settled("빠르게.md");
  check("edge_이름이 바뀌는 사이 친 글도 남고 초점도 본문이다", (await ev(inBody)) && (await ev(`${S}.docs.get("빠르게.md")?.text.includes("바로 친 글")`)), await focusLog());

  // 찾기 칸을 연 채(왼쪽 칸이 다시 그려질 때 찾기 입력이 초점을 가져가던 것)
  await ev(`document.querySelector('.side-tabs .ib[data-view="search"]').click()`);
  check("golden_찾기 칸을 누르면 찾기 입력에 초점이 간다", await waitFor(`document.activeElement.classList.contains("search-input")`), await focusLog());
  await newTitled("찾기 연 채");
  await clickAt(".cm-content");
  await settled("찾기 연 채.md");
  await ev(`window.__odyssey.refreshFiles()`);
  await sleep(300);
  check("regression_찾기 칸이 열려 있어도 초점이 본문에 남는다", await ev(inBody), await focusLog());
  await ev(`document.querySelector('.side-tabs .ib[data-view="files"]').click()`);

  await newTitled("찾기로");
  await clickAt('.side-tabs .ib[data-view="search"]');
  await settled("찾기로.md");
  check("edge_제목을 치고 왼쪽 칸을 직접 누르면 초점을 빼앗지 않는다", !(await ev(inBody)), await focusLog());
} catch (e) {
  check("시험이 끝까지 돈다", false, String(e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`통과 ${pass} · 실패 ${fail}`);
process.exit(fail ? 1 : 0);
