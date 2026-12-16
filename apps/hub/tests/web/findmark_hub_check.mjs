// 찾은 글 강조(R0745) 허브 실제 화면 시험 — 진짜 규칙 서버(todo_serve)에 지어낸 할 일을 넣고, `window.__ergoLink({kind:"task", id, find})`(껍데기가 건네는 모양)로 열면
// 편집 상자의 메모칸이 첫 일치를 선택하고 그 줄을 칸 가운데(±15%)로 굴리는지, 일치 없는 검색어(뜻만 맞은 줄은 find 를 안 넘김)는 오류·알림 없이 열리는지 본다.
// 사용: node tests/web/findmark_hub_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/findmark_hub_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const { rpc, route, stop } = startTodoServe(serveBin);
const st = await rpc("state");
const cid = st.board.columns[0].id;
const note = Array.from({ length: 60 }, (_, i) => (i === 45 ? "비틀림강성 검토 메모 — 지어낸 글" : `${i}번째 줄 지어낸 메모`)).join("\n");
const r = await rpc("save_form", { form: { title: "축 강성 점검", cid, priority: 1, start: "", due: "", note, label: "" } });
if (!r.ok) throw new Error("씨앗 실패: " + JSON.stringify(r));
const tid = (await rpc("kanban", {})).columns.flatMap((c) => c.cards).find((c) => c.title.includes("축 강성"))?.id;
const memoA = (await rpc("memo_new", { x: 40, y: 40, body: "비틀림강성 메모 카드 — 지어낸 글" })).id;
const memoB = (await rpc("memo_new", { x: 700, y: 40, body: "베어링 메모 카드 — 지어낸 글" })).id;
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "ergo-hub-findhub-", prelude: "window.__rej = []; addEventListener('unhandledrejection', (e) => window.__rej.push(String(e.reason && e.reason.stack || e.reason))); window.__ergo = { id: 'tab-hub', invoke: async () => null, report() {}, max() {} };",
  mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`) });
const { send, ev, shot, waitFor, consoleErrors } = A;
try {
  for (const theme of ["dark", "light"]) {
    await send("Page.navigate", { url: base });
    await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(400);
    await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme)}, true)`);
    await ev(`window.__ergoLink({ kind: "task", id: ${JSON.stringify(tid)}, find: "비틀림강성" })`);
    if (process.env.DBG) console.log(JSON.stringify(await ev(`({ link: typeof window.__ergoLink, dlg: [...document.querySelectorAll("[class*=dlg], .dialog, .scrim")].map((e) => e.className).slice(0, 8), tab: [...document.querySelectorAll("[class^=t-]")].map((e) => e.className).slice(0, 4), rej: window.__rej })`)), consoleErrors.slice(-5));
    check(`${theme}: 편집 상자가 뜸`, await waitFor(`!!document.querySelector(".td-task-dlg textarea")`, 8000));
    await sleep(500);
    const m = await ev(`(() => { const t = document.querySelector(".td-task-dlg textarea"); const lh = parseFloat(getComputedStyle(t).lineHeight) || 16; return { sel: t.value.slice(t.selectionStart, t.selectionEnd), top: t.scrollTop, ch: t.clientHeight, lh, active: document.activeElement === t }; })()`);
    check(`${theme}: 메모칸 첫 일치를 선택`, m.sel === "비틀림강성", JSON.stringify(m));
    // 일치 줄(45번째)이 칸 가운데: 선택 앞 줄 수 × 줄 높이 − scrollTop
    const y = (45 * m.lh + m.lh / 2 - m.top) / m.ch;
    check(`${theme}: 그 줄이 칸 가운데 ±15%`, Math.abs(y - 0.5) <= 0.15, JSON.stringify({ y, ...m }));
    await shot(`hub-task-find-${theme}.png`);
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await sleep(300);
    // 일치 없는 검색어 — 뜻만 맞은 줄은 find 를 안 넘기므로 빈 글도 같은 길
    await ev(`window.__ergoLink({ kind: "task", id: ${JSON.stringify(tid)}, find: "없는낱말zzz" })`);
    check(`${theme}: 일치 없는 검색어도 편집 상자가 뜸`, await waitFor(`!!document.querySelector(".td-task-dlg textarea")`, 8000));
    await ev(`window.__ergoLink({ kind: "task", id: ${JSON.stringify(tid)} })`);
    await sleep(300);
    check(`${theme}: 오류 알림 없음`, await ev(`![...document.querySelectorAll(".toast, .notice")].some((e) => /error|warn/.test(e.className))`));
    // 결함 5: 선택한 첫 일치는 첫 입력(글자·지우기·붙이기·한글 조합)이 덮어쓰지 않는다 — 입력은 일치 끝에서 이어진다
    for (let i = 0; i < 4; i++) { await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await sleep(150); }
    const typed = async (label, act, want) => {
      await ev(`window.__ergoLink({ kind: "task", id: ${JSON.stringify(tid)}, find: "비틀림강성" })`);
      await waitFor(`!!document.querySelector(".td-task-dlg textarea")`, 8000); await sleep(300);
      const sel0 = await ev(`(() => { const t = [...document.querySelectorAll(".td-task-dlg textarea")].pop(); t.focus(); return t.value.slice(t.selectionStart, t.selectionEnd); })()`);
      await act();
      const line = await ev(`(() => { const t = [...document.querySelectorAll(".td-task-dlg textarea")].pop(); return t.value.split("\\n")[45]; })()`);
      check(`${theme}: ${label} — 선택된 채 시작, 첫 입력 뒤 일치 글이 남음`, sel0 === "비틀림강성" && line === want, JSON.stringify({ sel0, line }));
      await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await sleep(300);
    };
    await typed("글자 입력", async () => { await send("Input.dispatchKeyEvent", { type: "keyDown", key: "x", text: "x", code: "KeyX" }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "x", code: "KeyX" }); await send("Input.insertText", { text: "y" }); }, "비틀림강성xy 검토 메모 — 지어낸 글");
    await typed("지우기(선택 전체를 지움 — 사용자가 직접 지우는 것은 접지 않는다)", async () => { await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 }); }, " 검토 메모 — 지어낸 글");
    await typed("자르기(Ctrl+X, deleteByCut)", async () => { await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "x", code: "KeyX", windowsVirtualKeyCode: 88, modifiers: 2, commands: ["cut"] }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "x", code: "KeyX", windowsVirtualKeyCode: 88, modifiers: 2 }); }, " 검토 메모 — 지어낸 글");
    await typed("붙이기", async () => { await send("Input.insertText", { text: "붙임" }); }, "비틀림강성붙임 검토 메모 — 지어낸 글");
    await typed("한글 조합", async () => { await send("Input.imeSetComposition", { text: "ㅎ", selectionStart: 1, selectionEnd: 1 }); await send("Input.imeSetComposition", { text: "하", selectionStart: 1, selectionEnd: 1 }); await send("Input.insertText", { text: "하" }); }, "비틀림강성하 검토 메모 — 지어낸 글");
    // 결함 6: 메모판 찾기칸·검색어는 건드리지 않고 그 카드만 짚는다
    await send("Page.navigate", { url: base });
    await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(400);
    await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme)}, true)`);
    await ev(`window.__ergoLink({ kind: "memo", id: ${JSON.stringify(memoB)}, find: "zzz" })`); await sleep(800);
    await ev(`(() => { const s = document.querySelector(".td-memo .td-search"); s.value = "베어링"; s.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`); await sleep(700);
    await ev(`window.__ergoLink({ kind: "memo", id: ${JSON.stringify(memoA)}, find: "비틀림강성" })`); await sleep(900);
    const mm = await ev(`(() => { const s = document.querySelector(".td-memo .td-search"); const c = (id) => document.querySelector('.td-note[data-id="' + id + '"]'); return { q: s.value, a: c(${JSON.stringify(memoA)})?.className, b: c(${JSON.stringify(memoB)})?.className }; })()`);
    check(`${theme}: 메모판 찾기칸 글(베어링)이 그대로`, mm.q === "베어링", JSON.stringify(mm));
    check(`${theme}: 찾아 온 카드를 짚고(match) 찾기칸의 일치 카드(found)도 그대로`, /\bmatch\b/.test(mm.a || "") && /\bfound\b/.test(mm.b || "") && !/\bfound\b/.test(mm.a || ""), JSON.stringify(mm));
    // 휴지통 보기가 그 카드를 가렸을 때만 보기를 풀고 한 줄로 알린다(찾기칸은 그대로)
    await ev(`(() => { const c = document.querySelector(".td-memo input[type=checkbox]"); c.checked = true; c.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`); await sleep(700);
    await ev(`window.__ergoLink({ kind: "memo", id: ${JSON.stringify(memoA)}, find: "비틀림강성" })`); await sleep(1000);
    const tr = await ev(`(async () => ({ hist: (await import("/vendor/toast.js")).toastHistory().map((t) => t.text).join("|"), trash: document.querySelector(".td-memo input[type=checkbox]").checked, q: document.querySelector(".td-memo .td-search").value, card: !!document.querySelector('.td-note[data-id="' + ${JSON.stringify(memoA)} + '"]') }))()`);
    check(`${theme}: 휴지통 보기가 가렸으면 보기를 풀고 한 줄 알림, 찾기칸은 그대로`, !tr.trash && tr.card && tr.q === "베어링" && /휴지통 보기를 풀고/.test(tr.hist), JSON.stringify(tr));
    // 휴지통 보기에서도 못 찾으면 보기를 그대로 두고 "그 메모를 찾지 못했어요" 한 줄
    await ev(`(() => { const c = document.querySelector(".td-memo input[type=checkbox]"); c.checked = true; c.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`); await sleep(700);
    await ev(`window.__ergoLink({ kind: "memo", id: "m-없는-메모", find: "비틀림강성" })`); await sleep(1000);
    const nf = await ev(`(async () => ({ hist: (await import("/vendor/toast.js")).toastHistory().map((t) => t.text).join("|"), trash: document.querySelector(".td-memo input[type=checkbox]").checked }))()`);
    check(`${theme}: 휴지통에서도 못 찾으면 보기를 두고 '찾지 못했어요' 알림`, nf.trash === true && /그 메모를 찾지 못했어요/.test(nf.hist), JSON.stringify(nf));
    // 짚은 카드(pin)는 휴지통 토글·새 메모·프로젝트 전환에서 풀린다
    await ev(`(() => { const c = document.querySelector(".td-memo input[type=checkbox]"); c.checked = false; c.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`); await sleep(700);
    await ev(`window.__ergoLink({ kind: "memo", id: ${JSON.stringify(memoA)}, find: "비틀림강성" })`); await sleep(900);
    const pinned = await ev(`/\\bmatch\\b/.test(document.querySelector('.td-note[data-id="' + ${JSON.stringify(memoA)} + '"]')?.className || "")`);
    await ev(`(() => { const c = document.querySelector(".td-memo input[type=checkbox]"); c.checked = true; c.dispatchEvent(new Event("change", { bubbles: true })); c.checked = false; c.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`); await sleep(900);
    const unpinned = await ev(`!/\\bmatch\\b/.test(document.querySelector('.td-note[data-id="' + ${JSON.stringify(memoA)} + '"]')?.className || "")`);
    check(`${theme}: 짚은 카드는 휴지통 토글에서 풀림`, pinned === true && unpinned === true, JSON.stringify({ pinned, unpinned }));
    await ev(`window.__ergoLink({ kind: "memo", id: ${JSON.stringify(memoA)}, find: "비틀림강성" })`); await sleep(900);
    const pin2 = await ev(`/\\bmatch\\b/.test(document.querySelector('.td-note[data-id="' + ${JSON.stringify(memoA)} + '"]')?.className || "")`);
    await ev(`(() => { const a = document.querySelector(".td-memo .td-nv"), r = a.getBoundingClientRect(); a.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, cancelable: true, clientX: r.left + r.width - 30, clientY: r.top + r.height - 30 })); return true; })()`); await sleep(1000);
    const pin3 = await ev(`!/\\bmatch\\b/.test(document.querySelector('.td-note[data-id="' + ${JSON.stringify(memoA)} + '"]')?.className || "")`);
    check(`${theme}: 새 메모를 만들면 짚은 카드가 풀림`, pin2 === true && pin3 === true, JSON.stringify({ pin2, pin3 }));
    // 결함 8: 붙임 링크칸 Enter 는 한글 조합 중이면 붙이지 않는다
    await ev(`window.__ergoLink({ kind: "task", id: ${JSON.stringify(tid)} })`);
    await waitFor(`!!document.querySelector(".td-task-dlg .td-links")`, 8000); await sleep(300);
    const ime = await ev(`(() => { const i = [...document.querySelectorAll(".td-task-dlg input[aria-label='링크 붙여넣기']")].pop(); if (!i) return { none: true }; i.value = "ergo://note/x.md"; let seen = null; const ev1 = new KeyboardEvent("keydown", { key: "Enter", keyCode: 229, isComposing: true, bubbles: true, cancelable: true }); i.dispatchEvent(ev1); return { prevented: ev1.defaultPrevented, value: i.value }; })()`);
    check(`${theme}: 한글 조합 중 링크칸 Enter 는 무시(막지도 비우지도 않음)`, ime && !ime.none && ime.prevented === false && ime.value === "ergo://note/x.md", JSON.stringify(ime));
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await sleep(300);
  }
  const errs = consoleErrors.filter((e) => !/favicon/.test(e));
  check("콘솔 오류 없음", errs.length === 0, errs.join(" | "));
} catch (e) { check("시험 중 예외", false, e && e.stack || e); }
const { pass, fail } = results();
console.log(`\n${pass} 통과, ${fail} 실패`);
stop(); close();
process.exit(fail ? 1 : 0);
