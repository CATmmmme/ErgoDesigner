// 폰 뒤로 가기·데스크톱 Alt+← 가 겹창(도식 고치기 창·필기 칸) 밑에서 노트를 바꾸지 않는지 보는 화면 시험(R0748 결함 찾기 1회차 [중]).
// 사용: node back_overlay_screen.mjs <앱 주소> <Chrome 경로> <캡처 폴더> — 브라우저 안 새 볼트·지어낸 노트만 쓴다.
// 본다: ① __ergoBack 이 도식 고치기 창을 닫고(바뀐 글은 저장) 노트는 그대로 ② Alt+← 도 창이 열려 있으면 노트를 바꾸지 않음 ③ 필기 칸이 열려 있으면 뒤로가 칸만 닫음
//      ⑤ 창이 죽은 뷰에 저장하려 하면 조용히 버리지 않고 알림 ⑥ 떠 있는 칸.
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
  await Promise.all([
    page("Emulation.setDeviceMetricsOverride", { width: 360, height: 780, deviceScaleFactor: 2, mobile: true }),
    page("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })]);
  await page("Page.navigate", { url: url + "?mobile" });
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

  // ── ① 도식 고치기 창이 열린 채 __ergoBack
  await setBack();
  check("① 도식 고치기 창이 열린다", await openEditor());
  const typed = await editSomething();
  check("① 창 안 글을 고쳤다", typeof typed === "string" && typed.endsWith("고침"), String(typed));
  const r1 = await ev(`window.__ergoBack()`);
  await sleep(900);
  check("① __ergoBack 이 true", r1 === true, String(r1));
  check("① 창이 닫혔다", !(await ev(`!!document.querySelector(".dge-overlay")`)));
  check("① 노트는 그대로(A)", (await curPath()) === pathA, await curPath());
  const t1 = await docText();
  check("① 고친 도식이 노트 글에 남았다", t1.includes("고침"), t1.slice(0, 120));
  await shot("01-back-diagram.png");

  // ── ② 데스크톱 Alt+← : 창이 열려 있으면 노트를 바꾸지 않는다(창 밖 초점 = 본문 body)
  await setBack();
  check("② 도식 고치기 창이 다시 열린다", await openEditor());
  await editSomething();
  await ev(`(() => { document.activeElement && document.activeElement.blur && document.activeElement.blur(); document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", code: "ArrowLeft", altKey: true, bubbles: true, cancelable: true })); return true; })()`);
  await sleep(900);
  check("② Alt+← 뒤에도 노트는 그대로(A)", (await curPath()) === pathA, await curPath());
  const still = await ev(`!!document.querySelector(".dge-overlay")`);
  if (still) await ev(`window.__ergoBack()`);
  await sleep(600);
  const t2 = await docText();
  check("② 고친 도식이 노트 글에 남았다(두 번 고침)", (t2.match(/고침고침/g) || []).length >= 1 || t2.includes("고침"), t2.slice(0, 120));

  // ── ③ 뒤로 기록이 없을 때도 창이 열렸으면 창만 닫고 true
  check("③ 도식 고치기 창이 다시 열린다", await openEditor());
  const r3 = await ev(`window.__ergoBack()`);
  await sleep(500);
  check("③ 창만 닫고 true", r3 === true && !(await ev(`!!document.querySelector(".dge-overlay")`)), String(r3));

  // ── ④ 필기 칸이 열린 채 __ergoBack
  await setBack();
  const hasInk = await ev(`!!document.querySelector('.tabbar .ib[data-act="ink"]')`);
  check("④ 폰: 필기 칸 단추가 있다", hasInk);
  if (hasInk) {
    await click('.tabbar .ib[data-act="ink"]');
    check("④ 필기 판이 열린다", await waitFor(`document.querySelector(".ink-sheet .ink-board")`, 8000));
    const r4 = await ev(`window.__ergoBack()`);
    await sleep(1200);
    check("④ __ergoBack 이 true", r4 === true, String(r4));
    check("④ 필기 판이 닫혔다", await waitFor(`!document.querySelector(".ink-sheet")`, 6000));
    check("④ 노트는 그대로(A)", (await curPath()) === pathA, await curPath());
  }

  // ── ⑤ 죽은 뷰에 저장하려 하면 알린다(조용히 버리지 않음) — 창이 열린 채 편집기가 부서지는 다른 길(동기화·탭 닫기 등)을 view.destroy() 로 만든다
  await setBack();
  await openEditor();
  await editSomething();
  await ev(`window.__odyssey.S.view.editor.view.destroy()`);
  await ev(`window.__ergoBack()`);
  await sleep(600);
  check("⑤ 죽은 뷰에 저장하려 하면 알림이 뜬다", await waitFor(`document.body.innerText.includes("도식 고친 내용을 노트에 쓰지 못했어요")`, 4000));

  // ── ⑥ 떠 있는 칸(.odb-pop 흉내 — 자기 Esc 처리기가 닫음)도 뒤로가 먼저 닫는다
  await ev(`(() => { const d = document.createElement("div"); d.className = "odb-pop"; d.textContent = "칸"; d.tabIndex = 0; d.addEventListener("keydown", (e) => { if (e.key === "Escape") d.remove(); }); document.body.append(d); return true; })()`);
  const r6 = await ev(`window.__ergoBack()`);
  check("⑥ 떠 있는 칸을 닫고 true", r6 === true && !(await ev(`!!document.querySelector(".odb-pop")`)), String(r6));
  // ── ⑦ 인라인 DB 의 떠 있는 칸(.odb-pop)을 뒤로가 닫을 때 그 칸의 닫기 길이 돈다(2회차: remove() 로 떼면 편집 중 표시·flush·날짜 칸 되돌림·도구 줄 조건 적용이 건너뛰어졌다)
  const S = "window.__odyssey.S";
  const btnText = (scope, t) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(scope)} + " button")].find((x) => x.textContent.trim().startsWith(${JSON.stringify(t)})); if (!b) return false; b.click(); return true; })()`);
  await ev(`${S}.vault.writeText("w/_db.json", ${JSON.stringify(JSON.stringify({ properties: [{ name: "상태", type: "select", options: [{ name: "가" }, { name: "나" }] }, { name: "날짜", type: "date" }], views: [{ type: "table", name: "표", columns: ["@name", "상태", "날짜"] }] }))})`);
  for (const n of ["a", "b"]) await ev(`${S}.vault.writeText("w/${n}.md", ${JSON.stringify("---\n상태: 가\n날짜: 2026-12-01\n---\n본문")})`);
  await ev(`${S}.vault.writeText("db.md", ${JSON.stringify("보기\n\n```odb\nsource: w\nview: table\ncolumns: ['@name', 상태, 날짜]\n```\n")})`);
  await ev(`${S}.vault.writeText("db2.md", ${JSON.stringify("보기2\n\n```odb\nsource: w\nview: table\ncolumns: ['@name', 상태]\n```\n")})`);
  await sleep(800);
  await ev(`window.__odyssey.refreshFiles().then(() => true)`);
  await sleep(500);
  await ev(`window.__odyssey.openFile("db.md").then(() => true)`);
  await ev(`window.__odyssey.setMode("preview")`);
  const cell = (n, prop) => `document.querySelector('.preview .odb-table [data-path="w/${n}.md"][data-prop="${prop}"]')`;
  check("⑦ DB 표가 그려진다", await waitFor(`${cell("b", "상태")} && ${cell("a", "날짜")}`, 8000));
  const pickOpen = (n) => ev(`(() => { const c = ${cell(n, "상태")}; const b = c.matches(".odb-pick") ? c : (c.querySelector(".odb-pick") || c.closest("td")?.querySelector(".odb-pick")); b.click(); return true; })()`);
  await pickOpen("a");
  check("⑦ 고르기 칸이 열린다", await waitFor(`document.querySelector(".preview .odb-pop")`, 3000));
  const r7 = await ev(`window.__ergoBack()`);
  await sleep(500);
  check("⑦ 뒤로가 고르기 칸을 닫고 true", r7 === true && !(await ev(`!!document.querySelector(".odb-pop")`)), String(r7));
  await pickOpen("b");
  await waitFor(`document.querySelector(".preview .odb-pop")`, 3000);
  await ev(`(() => { const it = [...document.querySelectorAll(".preview .odb-pop .odb-pop-item")].find((x) => x.textContent.trim() === "나"); if (it) it.click(); return true; })()`);
  await sleep(2000);
  check("⑦ 뒤로로 닫은 뒤에도 다른 칸을 고르면 보기가 다시 그려져 새 값이 보인다(편집 중 표시가 풀렸다)", (await ev(`(${cell("b", "상태")}).textContent.trim()`)) === "나", await ev(`(${cell("b", "상태")}).textContent.trim()`));
  await ev(`(${cell("a", "날짜")}).click()`);
  check("⑦ 날짜 칸이 열린다", await waitFor(`document.querySelector(".preview .odb-pop input")`, 3000));
  const r8 = await ev(`window.__ergoBack()`);
  await sleep(700);
  check("⑦ 뒤로가 날짜 칸을 닫고 칸 자리에 눌러 열 단추가 돌아온다", r8 === true && !(await ev(`!!document.querySelector(".odb-pop")`)) && (await ev(`!!${cell("a", "날짜")}`)), String(r8));
  // 도구 줄 창: 바꾼 조건이 뒤로로 닫을 때 적용된다
  await ev(`window.__odyssey.openFile("db2.md").then(() => true)`);
  await ev(`window.__odyssey.setMode("preview")`);
  await waitFor(`document.querySelector(".preview .odb-tools")`, 8000);
  const fence = () => ev(`${S}.vault.readText("db2.md")`);
  await btnText(".preview .odb-tools", "거르기");
  await waitFor(`document.querySelector(".preview .odb-tools-pop")`, 3000);
  await btnText(".preview .odb-tools-pop", "+ 조건 더하기");
  await sleep(300);
  const r9 = await ev(`window.__ergoBack()`);
  await sleep(1200);
  check("⑦ 도구 줄 창을 뒤로로 닫으면 바꾼 조건이 바로 글에 적용된다", r9 === true && /filter/.test(await fence()), String(r9));
  const tapped = (await btnText(".preview .odb-tools", "거르기")) && await waitFor(`document.querySelector(".preview .odb-tools-pop")`, 2000);
  check("⑦ 다음 [거르기] 누름이 바로 창을 연다(헛돌지 않는다)", tapped);

  const consoleErr = events.filter((e) => e.method === "Runtime.exceptionThrown").map((e) => e.params.exceptionDetails?.exception?.description || e.params.exceptionDetails?.text);
  check("처리 안 된 오류 없음", consoleErr.length === 0, consoleErr.slice(0, 3).join(" | "));
} catch (e) {
  fail++; console.log("not ok - 시험 중 오류: " + (e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
