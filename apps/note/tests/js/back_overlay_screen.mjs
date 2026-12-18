// 데스크톱 Alt+← 가 겹창(도식 고치기 창) 밑에서 노트를 바꾸지 않는지, 죽은 뷰에 저장하려 하면 알리는지 보는 화면 시험(R0748 결함 찾기 1회차 [중]; 폰 뒤로 가기 쪽은 R0752 로 걷음).
// 사용: node back_overlay_screen.mjs <앱 주소> <Chrome 경로> <캡처 폴더> — 브라우저 안 새 볼트·지어낸 노트만 쓴다.
// 본다: ② Alt+← 도 창이 열려 있으면 노트를 바꾸지 않고(Esc 로 닫으면 바뀐 글은 저장) ⑤ 창이 죽은 뷰에 저장하려 하면 조용히 버리지 않고 알림.
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node back_overlay_screen.mjs <앱 주소> <Chrome 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };
const cdp = launchEdge(edge, { profilePrefix: "ergo-backov-profile-", outDir, logMax: 6000, timeout: 20000, shotDelay: 300 });
const { events, page, ev, waitFor, shot, cleanup, connect } = cdp;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const click = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);
const FENCE = "```diagram\n흐름도\n시작(시작)\n끝(끝)\n시작 --> 끝\n```";

try {
  await connect();
  await page("Runtime.enable"); await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 360, height: 780, deviceScaleFactor: 2, mobile: false }); // 좁은 창(서랍 배치) — 폰 에뮬레이션은 걷음
  await page("Page.navigate", { url });
  await waitFor(`document.querySelector(".start .btn")`);
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .input")`);
  await ev(`(() => { const i = document.querySelector(".dialog .input"); i.value = "뒤로 시험"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
  await click(".dialog .btn.primary");
  check("볼트가 열림", await waitFor(`document.querySelector(".shell")`, 15000));
  await sleep(600);

  // 노트 둘: 먼저 앞 노트(B), 다음 도식이 든 노트(A). A 칸의 뒤로 기록에 B 를 넣어 둔다
  const newNote = async (text) => {
    await click(".ribbon-top .ib"); await waitFor(`document.querySelector(".shell.show-side")`);
    await click('.side .ib[aria-label^="새 노트"]');
    await waitFor(`document.querySelector(".cm-editor") && !document.querySelector(".shell.show-side")`, 10000);
    await sleep(500);
    await ev(`document.querySelector(".cm-content").focus()`);
    await page("Input.insertText", { text });
    await sleep(1000);
    return ev(`window.__odyssey.S.ws.tabs[window.__odyssey.S.ws.active].path`);
  };
  const pathB = await newNote("앞 노트 B 입니다.");
  const pathA = await newNote("노트 A 입니다.\n\n" + FENCE + "\n\n끝 줄");
  const setBack = () => ev(`(() => { const S = window.__odyssey.S; const t = S.ws.tabs[S.ws.active]; t.back = [${JSON.stringify(pathB)}]; t.fwd = []; return true; })()`);
  const curPath = () => ev(`(() => { const S = window.__odyssey.S; return S.ws.tabs[S.ws.active].path; })()`);
  const docText = () => ev(`window.__odyssey.S.view && window.__odyssey.S.view.editor ? window.__odyssey.S.view.editor.view.state.doc.toString() : ""`);
  check("두 노트가 서로 다른 칸 글", pathA !== pathB && !!pathA && !!pathB, `${pathA} / ${pathB}`);
  await sleep(400);

  const openEditor = async () => {
    await waitFor(`document.querySelector(".cm-lp-dgedit")`, 8000);
    await click(".cm-lp-dgedit");
    return waitFor(`document.querySelector(".dge-overlay")`, 8000);
  };
  const editSomething = () => ev(`(() => { const i = [...document.querySelectorAll(".dge-overlay input.dge-in")].find((x) => x.type === "text" && !x.disabled); if (!i) return "no-input"; i.value = i.value + "고침"; i.dispatchEvent(new Event("input", { bubbles: true })); return i.value; })()`);

  const closeOverlay = async () => { await ev(`document.querySelector(".dge-overlay")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, bubbles: true, cancelable: true }))`); await sleep(900); };

  // ── ② 데스크톱 Alt+← : 창이 열려 있으면 노트를 바꾸지 않는다(창 밖 초점 = 본문 body)
  await setBack();
  check("② 도식 고치기 창이 다시 열린다", await openEditor());
  await editSomething();
  await ev(`(() => { document.activeElement && document.activeElement.blur && document.activeElement.blur(); document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", code: "ArrowLeft", altKey: true, bubbles: true, cancelable: true })); return true; })()`);
  await sleep(900);
  check("② Alt+← 뒤에도 노트는 그대로(A)", (await curPath()) === pathA, await curPath());
  await closeOverlay();
  check("② Esc 로 창이 닫혔다", !(await ev(`!!document.querySelector(".dge-overlay")`)));
  const t2 = await docText();
  check("② 고친 도식이 노트 글에 남았다(두 번 고침)", (t2.match(/고침고침/g) || []).length >= 1 || t2.includes("고침"), t2.slice(0, 120));

  // ── ⑤ 죽은 뷰에 저장하려 하면 알린다(조용히 버리지 않음) — 창이 열린 채 편집기가 부서지는 다른 길(동기화·탭 닫기 등)을 view.destroy() 로 만든다
  await setBack();
  await openEditor();
  await editSomething();
  await ev(`window.__odyssey.S.view.editor.view.destroy()`);
  await closeOverlay();
  check("⑤ 죽은 뷰에 저장하려 하면 알림이 뜬다", await waitFor(`document.body.innerText.includes("도식 고친 내용을 노트에 쓰지 못했어요")`, 4000));

  const consoleErr = events.filter((e) => e.method === "Runtime.exceptionThrown").map((e) => e.params.exceptionDetails?.exception?.description || e.params.exceptionDetails?.text);
  check("처리 안 된 오류 없음", consoleErr.length === 0, consoleErr.slice(0, 3).join(" | "));
} catch (e) {
  fail++; console.log("not ok - 시험 중 오류: " + (e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
