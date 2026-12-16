// 노트 안 찾기에 붙인 뜻 찾기(R0747) 화면 시험 — 껍데기 명령은 가짜 `window.__ergo.invoke` 로 흉내 낸다(모델·껍데기 없이도 화면 규칙을 재려고).
// 잰 것: 볼트 찾기(Ctrl+Shift+F)·빠른 열기(Ctrl+P)의 '글자'·'글자·뜻'·'뜻' 표시와 뜻 줄 누르기(칠 없이 가운데) · 노트 안 찾기(Ctrl+F)의 뜻 줄·Enter 로 문단 이어 다니기 ·
// 뜻 찾기를 못 쓸 때(모델 없음·껍데기 없음) 글자 결과만·오류 없음 · 한글 조합 중에는 묻지 않음. 브라우저 안 새 볼트만 쓴다.
// 사용: node sensescreen.mjs <앱 주소> <크롬 경로> <캡처 폴더>
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node sensescreen.mjs <앱 주소> <크롬 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };
const cdp = launchEdge(edge, { profilePrefix: "odyssey-sense-", outDir, logMax: 4000, timeout: 20000, shotDelay: 400 });
const { page, ev, waitFor, shot, cleanup, connect } = cdp;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SCROLLER = `(() => { for (let e = document.querySelector(".cm-content"); e; e = e.parentElement) { const o = getComputedStyle(e).overflowY; if ((o === "auto" || o === "scroll") && e.scrollHeight > e.clientHeight) return e; } return document.scrollingElement; })()`;
// 지금 가운데 보여야 할 줄 요소(활성 줄 또는 뜻 문단 첫 줄)의 세로 자리(0~1)
const yOf = (sel) => ev(`(() => { const t = document.querySelector(${JSON.stringify(sel)}); if (!t) return null; const sc = ${SCROLLER}, box = sc === document.scrollingElement ? { top: 0, height: innerHeight } : sc.getBoundingClientRect(), r = t.getBoundingClientRect(); return (r.top + r.height / 2 - box.top) / box.height; })()`);
const typeIn = (sel, v) => ev(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); i.focus(); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
const key = (sel, init) => ev(`(() => { const t = document.querySelector(${JSON.stringify(sel)}); if (!t) return false; t.focus(); t.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...${JSON.stringify(init)} })); return true; })()`);
const esc = async () => { await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await page("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); };

// 가짜 껍데기: 호출을 기록하고 mode 에 따라 답한다. 노트 안 찾기는 문단 80·120(줄 160·240)이 뜻으로 맞는다고 답한다.
const FAKE = `(() => {
  window.__senseCalls = []; window.__senseMode = "ok";
  window.__ergo = {
    report: async () => {},
    invoke: async (cmd, args) => {
      window.__senseCalls.push([cmd, args]);
      if (window.__senseMode === "throw") throw new Error("껍데기 오류");
      if (cmd === "ergo_sense_notes") {
        if (window.__senseMode === "off") return { sense: { status: "off", message: "뜻으로 찾는 모델이 없어요" }, hits: [] };
        return { sense: { status: window.__senseMode === "partial" ? "partial" : "ok" }, hits: [{ path: "뜻만.md", line: 200, snippet: "축이 떨리는 문단", cos: 0.6 }, { path: "사라진.md", line: 4, snippet: "볼트에 없는 파일", cos: 0.55 }, { path: "긴노트.md", line: 160, snippet: "회전축이 흔들린다", cos: 0.5 }] };
      }
      if (cmd === "ergo_sense_doc") {
        if (window.__senseMode === "off") return { status: "off", message: "모델 없음", hits: [] };
        return { status: "ok", hits: [{ anchor: "160", line: 160, cos: 0.6, snippet: "회전축이 흔들린다" }, { anchor: "240", line: 240, cos: 0.5, snippet: "공진 위험이 있다" }] };
      }
      throw new Error("모르는 명령 " + cmd);
    },
  };
  return true;
})()`;
const longBody = Array.from({ length: 180 }, (_, i) => (i === 11 || i === 149 ? `${i}번째: 비틀림강성 검토. 비틀림강성이 부족하면 문제가 난다.` : i === 80 ? "80번째: 회전축이 흔들린다. 뜻만 가깝다." : i === 120 ? "120번째: 공진 위험이 있다. 뜻만 가깝다." : `${i}번째 문단 — 베어링 하중과 수명 계산 메모. 지어낸 글이다.`)).join("\n\n");
const onlyBody = Array.from({ length: 150 }, (_, i) => (i === 100 ? "100번째: 축이 떨리는 문단. 낱말은 전혀 다르다." : `${i}번째 문단 — 기어 이 물림 메모.`)).join("\n\n");

try {
  await connect();
  await page("Runtime.enable"); await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });
  check("시작 화면", await waitFor(`document.querySelector(".start")`));
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`);
  await ev(`document.querySelector(".dialog .btn.primary").click()`);
  check("볼트가 열림", await waitFor(`document.querySelector(".shell .doc-title")`));
  const addNote = (path, body) => ev(`(async () => { const O = window.__odyssey, S = O.S; await S.vault.writeText(${JSON.stringify(path)}, ${JSON.stringify(body)}); S.index.addFile({ path: ${JSON.stringify(path)}, kind: "file", mtime: Date.now(), size: ${body.length} }); S.index.setNote(${JSON.stringify(path)}, ${JSON.stringify(body)}); await O.refreshFiles(); return true; })()`);
  await addNote("긴노트.md", longBody);
  await addNote("뜻만.md", onlyBody);
  await addNote("글자만.md", "비틀림강성을 따로 적어 둔 짧은 노트.");
  // R0747 2회차 2·3: CodeMirror 찾기 규칙과 셈이 같아야 하는 표기(백슬래시·낱말 상자 경계) — 뜻 문단(줄 160·240)이 있도록 문단을 채운다
  await addNote("경로노트.md", ["경로 C:\\temp 에 둔 파일", "", "다른 경로 C:\\temp 도 있다", "", "M8-1 볼트 체결", "", "M8-1 볼트 다시", "", ...Array.from({ length: 140 }, (_, i) => `${i} 채움 문단`)].join("\n\n"));

  // ① 껍데기가 없을 때(단독판) — 글자 결과만, 표시·뜻 줄·오류 알림 없음
  await ev(`document.querySelector('button[title^="찾기 (Ctrl+Shift+F)"], [aria-label^="찾기 (Ctrl+Shift+F)"]')?.click()`);
  await waitFor(`!!document.querySelector(".search-input")`, 3000);
  await typeIn(".search-input", "비틀림강성");
  await waitFor(`document.querySelectorAll(".list-item .snip").length >= 2`, 4000);
  await sleep(700);
  check("껍데기 없음: 글자 결과만 — 표시·뜻 줄 없음", await ev(`document.querySelectorAll(".list-item[data-path]").length >= 2 && !document.querySelector(".kind-badge") && !document.querySelector(".sense-row") && !document.querySelector(".toast.warn, .toast.error")`));

  await ev(FAKE);
  for (const theme of ["dark", "light"]) {
    await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme)}, true)`);
    // ② 볼트 찾기(Ctrl+Shift+F)
    await ev(`window.__senseMode = "ok"; window.__senseCalls.length = 0; true`);
    await ev(`window.__odyssey.openFile("환영해요.md", {})`); await sleep(300);
    await ev(`document.querySelector('button[title^="찾기 (Ctrl+Shift+F)"], [aria-label^="찾기 (Ctrl+Shift+F)"]')?.click()`);
    await waitFor(`!!document.querySelector(".search-input")`, 3000);
    await typeIn(".search-input", "비틀림강성");
    check(`${theme} 볼트 찾기: 뜻 줄이 덧붙음`, await waitFor(`!!document.querySelector(".sense-row")`, 4000));
    const badges = await ev(`Object.fromEntries([...document.querySelectorAll(".list-item[data-path]")].map((e) => [e.dataset.path, e.querySelector(".kind-badge")?.textContent ?? null]))`);
    check(`${theme} 볼트 찾기: 글자만 맞은 노트는 '글자'`, badges["글자만.md"] === "글자", JSON.stringify(badges));
    check(`${theme} 볼트 찾기: 글자·뜻 둘 다 맞은 노트는 '글자·뜻'(줄이 늘지 않음)`, badges["긴노트.md"] === "글자·뜻" && (await ev(`document.querySelectorAll('.list-item[data-path="긴노트.md"]').length`)) === 1, JSON.stringify(badges));
    check(`${theme} 볼트 찾기: 뜻만 맞은 노트는 '뜻' 줄(글자 줄 뒤)`, badges["뜻만.md"] === "뜻" && await ev(`(() => { const r = [...document.querySelectorAll(".list-item[data-path]")]; return r[r.length - 1].dataset.path === "뜻만.md" && r.findIndex((e) => e.dataset.path === "글자만.md") < r.length - 1; })()`), JSON.stringify(badges));
    check(`${theme} 볼트 찾기: 뜻 줄에 잘라 본 문단`, await ev(`/축이 떨리는 문단/.test(document.querySelector(".sense-row .snip:not(.path)")?.textContent || "")`));
    check(`${theme} 볼트 찾기: 지금 볼트에 없는 파일(색인이 낡음)은 뜻 줄에 안 보임`, await ev(`!document.querySelector('.list-item[data-path="사라진.md"]')`));
    check(`${theme} 볼트 찾기: 색인이 다 됐으면 '뜻 색인 중' 표시 없음`, await ev(`!document.querySelector(".sense-note")`));
    check(`${theme} 볼트 찾기: 모델에 한 번만 물음`, (await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_notes").length`)) === 1);
    await shot(`note-sense-side-${theme}.png`);
    // 한글 조합 중: 글자 결과는 계속 갱신(기준처럼 150ms), 모델 질의만 멈춤 — 끝나면 한 번 묻는다(R0747 결함 4)
    const nb = await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_notes").length`);
    await ev(`(() => { const i = document.querySelector(".search-input"); i.focus(); i.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })); i.value = "베어링"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
    await sleep(700);
    check(`${theme} 볼트 찾기: 조합 중에도 글자 결과가 갱신됨(베어링 → 긴노트)`, await ev(`!!document.querySelector('.list-item[data-path="긴노트.md"]') && !!document.querySelector(".result-count")`));
    check(`${theme} 볼트 찾기: 조합 중에는 모델에 묻지 않음`, (await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_notes").length`)) === nb);
    await ev(`document.querySelector(".search-input").dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }))`); await sleep(700);
    check(`${theme} 볼트 찾기: 조합이 끝나면 한 번 물음`, (await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_notes").length`)) === nb + 1);
    // 뜻 색인이 도는 중(partial) → '뜻 색인 중' 작은 표시
    await ev(`window.__senseMode = "partial"; true`);
    await typeIn(".search-input", "비틀림강성");
    check(`${theme} 볼트 찾기: 색인 중이면 '뜻 색인 중' 표시`, await waitFor(`!!document.querySelector(".sense-note")`, 4000));
    await ev(`window.__senseMode = "ok"; true`);
    await typeIn(".search-input", "비틀림강성 ");
    await typeIn(".search-input", "비틀림강성");
    await waitFor(`!!document.querySelector(".sense-row")`, 4000); await sleep(300);
    await ev(`document.querySelector(".sense-row").click()`);
    await sleep(900);
    check(`${theme} 뜻 줄 누름: 그 노트가 열리고 칠 없음`, await ev(`document.querySelectorAll(".cm-ergoFind").length === 0 && !CSS.highlights.get("ergo-find") && (document.querySelector(".doc-title")?.value || document.querySelector(".doc-title")?.textContent || "").includes("뜻만")`));
    const y = await yOf(".cm-activeLine");
    check(`${theme} 뜻 줄 누름: 그 문단 줄이 가운데 ±15%`, y !== null && Math.abs(y - 0.5) <= 0.15, String(y));
    await shot(`note-sense-open-${theme}.png`);
    // 글자 줄은 그대로 칠하고 가운데
    await ev(`document.querySelector('.search-input') || document.querySelector('button[title^="찾기 (Ctrl+Shift+F)"], [aria-label^="찾기 (Ctrl+Shift+F)"]')?.click()`);
    await waitFor(`!!document.querySelector(".list-item[data-path='글자만.md'], .list-item[data-path='긴노트.md']")`, 3000);
    await ev(`[...document.querySelectorAll('.list-item[data-path="긴노트.md"] .snip')].filter((e) => /149번째/.test(e.textContent)).pop()?.click()`);
    await sleep(900);
    check(`${theme} 글자 줄 누름: 칠하고 가운데`, await ev(`document.querySelectorAll(".cm-ergoFind").length >= 1`) && Math.abs((await yOf(".cm-ergoFind-current")) - 0.5) <= 0.15);
    await esc(); await sleep(200);

    // ③ 빠른 열기(Ctrl+P)
    await ev(`window.__senseCalls.length = 0; true`);
    await ev(`document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "p", code: "KeyP", keyCode: 80, ctrlKey: true, bubbles: true }))`);
    await waitFor(`!!document.querySelector(".finder-input")`, 3000);
    await typeIn(".finder-input", "비틀림강성");
    check(`${theme} Ctrl+P: 글자 줄이 먼저 보임`, await waitFor(`document.querySelectorAll(".finder-item").length >= 2`, 3000));
    check(`${theme} Ctrl+P: 뜻 줄이 뒤따라 옴`, await waitFor(`!!document.querySelector(".finder-item .kind-badge.sense")`, 4000));
    const fb = await ev(`[...document.querySelectorAll(".finder-item")].map((e) => [e.querySelector(".finder-label")?.textContent, e.querySelector(".kind-badge")?.textContent ?? null])`);
    check(`${theme} Ctrl+P: 글자·글자·뜻·뜻 표시`, fb.some((r) => r[0] === "글자만" && r[1] === "글자") && fb.some((r) => r[0] === "긴노트" && r[1] === "글자·뜻") && fb.some((r) => r[0] === "뜻만" && r[1] === "뜻"), JSON.stringify(fb));
    check(`${theme} Ctrl+P: '뜻' 묶음 제목이 있고 '새 페이지 만들기' 가 맨 끝`, await ev(`[...document.querySelectorAll(".finder-group")].some((e) => e.textContent === "뜻") && /새 페이지 만들기/.test([...document.querySelectorAll(".finder-item")].pop().textContent)`));
    check(`${theme} Ctrl+P: 색인이 다 됐으면 '뜻 색인 중' 표시 없음`, await ev(`!document.querySelector(".finder-sense-note")`));
    await ev(`window.__senseMode = "partial"; true`);
    await typeIn(".finder-input", "비틀림강성 ");
    await typeIn(".finder-input", "비틀림강성");
    check(`${theme} Ctrl+P: 색인 중이면 '뜻 색인 중' 표시`, await waitFor(`!!document.querySelector(".finder-sense-note")`, 4000));
    await ev(`window.__senseMode = "ok"; true`);
    await typeIn(".finder-input", "비틀림강성 ");
    await typeIn(".finder-input", "비틀림강성");
    await waitFor(`!!document.querySelector(".finder-item .kind-badge.sense")`, 4000); await sleep(300);
    await shot(`note-sense-finder-${theme}.png`);
    await ev(`(() => { const it = [...document.querySelectorAll(".finder-item")].find((e) => e.querySelector(".kind-badge.sense")); it.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true })); return true; })()`);
    await sleep(900);
    const y2 = await yOf(".cm-activeLine");
    check(`${theme} Ctrl+P 뜻 줄 누름: 칠 없이 가운데 ±15%`, (await ev(`document.querySelectorAll(".cm-ergoFind").length === 0`)) && y2 !== null && Math.abs(y2 - 0.5) <= 0.15, String(y2));

    // ④ 노트 안 찾기(Ctrl+F): 글자 일치를 돈 뒤 Enter 로 뜻 문단
    await ev(`window.__senseCalls.length = 0; true`);
    await ev(`window.__odyssey.setMode("live")`); await sleep(200);
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true })`); await sleep(600);
    await key(".cm-content", { key: "f", code: "KeyF", keyCode: 70, ctrlKey: true });
    check(`${theme} Ctrl+F: 찾기 패널`, await waitFor(`!!document.querySelector(".cm-search input[name=search]")`, 3000));
    await ev(`(() => { const i = document.querySelector(".cm-search input[name=search]"); i.focus(); i.value = "비틀림강성"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    check(`${theme} Ctrl+F: 뜻 줄 '뜻 2곳'`, await waitFor(`/2곳/.test(document.querySelector(".cm-sense .cm-sense-count")?.textContent || "")`, 4000));
    const S0 = ".cm-search input[name=search]", ENTER = { key: "Enter", code: "Enter", keyCode: 13 };
    // 글자 일치는 4곳(문단 둘 × 낱말 둘): Enter 4번으로 다 돌고 다섯 번째가 되감기 → 뜻 1
    await key(S0, ENTER); await sleep(400);
    check(`${theme} Ctrl+F: 글자 일치를 도는 동안은 문단 칠 없음`, await ev(`document.querySelectorAll(".cm-ergoSense").length === 0 && document.querySelectorAll(".cm-searchMatch").length >= 1`));
    for (let i = 0; i < 3; i++) { await key(S0, ENTER); await sleep(300); }
    check(`${theme} Ctrl+F: 마지막 글자 일치까지 칠 없음`, await ev(`document.querySelectorAll(".cm-ergoSense").length === 0`));
    await key(S0, ENTER); await sleep(600);
    const lines1 = await ev(`document.querySelectorAll(".cm-ergoSense").length`);
    check(`${theme} Ctrl+F: 글자 일치를 다 돈 뒤 첫 뜻 문단이 칠됨`, lines1 >= 1 && /80번째/.test(await ev(`document.querySelector(".cm-ergoSense")?.textContent ?? ""`)) && /1\/2/.test(await ev(`document.querySelector(".cm-sense-count")?.textContent`)), String(lines1));
    const y3 = await yOf(".cm-ergoSense");
    check(`${theme} Ctrl+F: 뜻 문단이 가운데 ±15%`, y3 !== null && Math.abs(y3 - 0.5) <= 0.15, String(y3));
    await shot(`note-sense-incr-${theme}.png`);
    await key(S0, ENTER); await sleep(600); // 뜻 2
    check(`${theme} Ctrl+F: 뜻 문단 표시는 '뜻'(글자 일치 없음), 칠은 배경 없이 왼쪽 줄 하나`, (await ev(`document.querySelector(".cm-sense .kind-badge")?.textContent`)) === "뜻" && await ev(`(() => { const e = document.querySelector(".cm-ergoSense"); const c = getComputedStyle(e); return c.backgroundColor === "rgba(0, 0, 0, 0)" && /inset/.test(c.boxShadow); })()`));
    check(`${theme} Ctrl+F: 뜻 단추 이름(aria-label)·알림 영역(aria-live)`, await ev(`document.querySelector('.cm-sense [name=sense-prev]').getAttribute("aria-label") === "이전 뜻 일치" && document.querySelector('.cm-sense [name=sense-next]').getAttribute("aria-label") === "다음 뜻 일치" && document.querySelector(".cm-sense").getAttribute("aria-live") === "polite"`));
    check(`${theme} Ctrl+F: Enter 로 다음 뜻 문단`, /120번째/.test(await ev(`document.querySelector(".cm-ergoSense")?.textContent ?? ""`)) && /2\/2/.test(await ev(`document.querySelector(".cm-sense-count")?.textContent`)));
    await key(S0, { ...ENTER, shiftKey: true }); await sleep(500); // 뜻 1 로 되돌아감
    check(`${theme} Ctrl+F: Shift+Enter 로 이전 뜻 문단`, /80번째/.test(await ev(`document.querySelector(".cm-ergoSense")?.textContent ?? ""`)));
    await key(S0, ENTER); await sleep(300); await key(S0, ENTER); await sleep(500); // 뜻 2 → 끝 넘김 = 글자 일치로 돌아옴
    check(`${theme} Ctrl+F: 뜻 끝에서 Enter 면 칠을 거두고 글자 일치로 돌아옴`, await ev(`document.querySelectorAll(".cm-ergoSense").length === 0`));
    check(`${theme} Ctrl+F: 글자 일치로 돌아오면 표시는 '글자'`, (await ev(`document.querySelector(".cm-sense .kind-badge")?.textContent`)) === "글자");
    // 한글 조합 중 Enter 는 뜻 이동을 하지 않음 — 글자 일치 4곳을 한 번씩 더 돌고(지난 수 = 전체 수) 다음 Enter 가 뜻으로(R0747 결함 3)
    for (let i = 0; i < 5; i++) { await key(S0, ENTER); await sleep(300); }
    await sleep(300);
    check(`${theme} Ctrl+F: (다시 되감아) 뜻 문단 칠`, await ev(`document.querySelectorAll(".cm-ergoSense").length >= 1`));
    const cb = await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_doc").length`);
    await key(S0, { ...ENTER, isComposing: true, keyCode: 229 }); await sleep(300);
    check(`${theme} Ctrl+F: 조합 중 Enter 는 뜻 이동을 하지 않음`, /1\/2/.test(await ev(`document.querySelector(".cm-sense-count")?.textContent`)));
    // 조합 중 입력은 묻지 않고 조합이 끝나면 한 번 묻는다
    await ev(`(() => { const i = document.querySelector(${JSON.stringify(S0)}); i.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true })); i.value = "비틀림강성ㅎ"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
    await sleep(700);
    check(`${theme} Ctrl+F: 한글 조합 중에는 모델에 묻지 않음`, (await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_doc").length`)) === cb);
    await ev(`(() => { const i = document.querySelector(${JSON.stringify(S0)}); i.value = "비틀림강성한"; i.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true })); return true; })()`);
    await sleep(900);
    check(`${theme} Ctrl+F: 조합이 끝나면 한 번 물음`, (await ev(`window.__senseCalls.filter((c) => c[0] === "ergo_sense_doc").length`)) === cb + 1);
    await esc(); await sleep(300);
    check(`${theme} Ctrl+F: Esc 로 패널이 닫히고 문단 칠·뜻 줄이 사라짐`, await ev(`!document.querySelector(".cm-search") && document.querySelectorAll(".cm-ergoSense").length === 0 && !document.querySelector(".cm-sense")`));

    // 커서가 마지막 글자 일치 뒤(글 끝)에 있어도 첫 Enter 는 글자 일치로 가고, 뜻은 글자 일치를 다 지난 뒤에야(R0747 결함 3)
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true })`); await sleep(700);
    await ev(`(() => { const v = window.__odyssey.S.view.editor.view; v.dispatch({ selection: { anchor: v.state.doc.length } }); return true; })()`);
    await key(".cm-content", { key: "f", code: "KeyF", keyCode: 70, ctrlKey: true });
    await waitFor(`!!document.querySelector(".cm-search input[name=search]")`, 3000);
    await typeIn(".cm-search input[name=search]", "비틀림강성");
    await waitFor(`/2곳/.test(document.querySelector(".cm-sense .cm-sense-count")?.textContent || "")`, 4000);
    await key(S0, ENTER); await sleep(500);
    check(`${theme} Ctrl+F: 글 끝 커서에서 첫 Enter 는 글자 일치(뜻 칠 없음)`, await ev(`document.querySelectorAll(".cm-ergoSense").length === 0`));
    for (let i = 0; i < 3; i++) { await key(S0, ENTER); await sleep(250); }
    check(`${theme} Ctrl+F: 글자 일치 4곳 중 넷째까지 뜻으로 안 넘어감`, await ev(`document.querySelectorAll(".cm-ergoSense").length === 0`));
    await key(S0, { ...ENTER, shiftKey: false }); await sleep(500);
    check(`${theme} Ctrl+F: 다 지난 다음 Enter 가 첫 뜻 문단`, await ev(`document.querySelectorAll(".cm-ergoSense").length >= 1`));
    await typeIn(".cm-search input[name=search]", "회전");
    await sleep(100);
    check(`${theme} Ctrl+F: 뜻 보는 중 질문을 바꾸면 옛 문단 칠이 바로 걷힘`, await ev(`document.querySelectorAll(".cm-ergoSense").length === 0`));
    await esc(); await sleep(300);
    // E·F: 우리 셈이 CodeMirror 와 갈리던 질문 — 찾기 패널이 세는 대로 Enter 가 글자 일치를 돈다
    await ev(`window.__odyssey.openFile("경로노트.md", { newTab: true })`); await sleep(700);
    await ev(`(() => { const v = window.__odyssey.S.view.editor.view; v.dispatch({ selection: { anchor: 0 } }); return true; })()`);
    await key(".cm-content", { key: "f", code: "KeyF", keyCode: 70, ctrlKey: true });
    await waitFor(`!!document.querySelector(".cm-search input[name=search]")`, 3000);
    const sense = () => ev(`document.querySelectorAll(".cm-ergoSense").length`);
    const setQ = async (q, word) => {
      await ev(`(() => { const w = document.querySelector(".cm-search input[name=word]"); if (w && w.checked !== ${!!word}) w.click(); return true; })()`);
      await typeIn(".cm-search input[name=search]", q);
      await waitFor(`/곳/.test(document.querySelector(".cm-sense .cm-sense-count")?.textContent || "")`, 4000);
    };
    await setQ("C:\\temp", false); // CodeMirror 는 \t 를 탭으로 읽어 글자 일치 0곳
    await key(S0, ENTER); await sleep(300);
    check(`${theme} Ctrl+F: 글자 일치 0곳인 질문(C:\\temp)은 첫 Enter 에 뜻으로`, (await sense()) >= 1);
    await ev(`(() => { const v = window.__odyssey.S.view.editor.view; v.dispatch({ selection: { anchor: 0 } }); return true; })()`);
    await setQ("-1", true); // 낱말 상자 + '-1': CodeMirror 는 M8-1 두 곳을 맞춘다(자체 셈은 0곳이라 첫 Enter 에 뜻으로 새던 것)
    await key(S0, ENTER); await sleep(250); const f1 = await sense();
    await key(S0, ENTER); await sleep(250); const f2 = await sense();
    await key(S0, ENTER); await sleep(300); const f3 = await sense();
    check(`${theme} Ctrl+F: 낱말 '-1' 은 글자 일치 두 곳을 지난 뒤에야 뜻으로`, f1 === 0 && f2 === 0 && f3 >= 1, JSON.stringify([f1, f2, f3]));
    await setQ("-1", false);
    await esc(); await sleep(300);
    // 편집 상태의 바꾸기 칸: 뜻 문단을 보는 동안은 '바꾸기'(한 곳)를 막는다
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true })`); await sleep(700);
    await ev(`(() => { const d = document.querySelector(".cm-content"); d.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); return true; })()`); await sleep(300);
    await ev(`(() => { const v = window.__odyssey.S.view.editor.view; v.dispatch({ selection: { anchor: 0 } }); return true; })()`);
    await key(".cm-content", { key: "f", code: "KeyF", keyCode: 70, ctrlKey: true });
    await waitFor(`!!document.querySelector(".cm-search input[name=search]")`, 3000);
    check(`${theme} Ctrl+F(편집): 바꾸기 칸이 있음`, await ev(`!!document.querySelector(".cm-search input[name=replace]") && !!document.querySelector(".cm-search button[name=replace]")`));
    await setQ("비틀림강성", false);
    check(`${theme} Ctrl+F(편집): 글자 일치를 도는 동안 '바꾸기' 단추 켜짐`, await ev(`!document.querySelector(".cm-search button[name=replace]").disabled`));
    for (let i = 0; i < 5; i++) { await key(S0, ENTER); await sleep(250); if ((await sense()) >= 1) break; }
    check(`${theme} Ctrl+F(편집): 뜻 문단을 보는 동안 '바꾸기' 단추 꺼짐·모두 바꾸기는 그대로`, (await sense()) >= 1 && await ev(`document.querySelector(".cm-search button[name=replace]").disabled && !document.querySelector(".cm-search button[name=replaceAll]").disabled`));
    const len0 = await ev(`window.__odyssey.S.view.editor.view.state.doc.length`);
    await ev(`(() => { const r = document.querySelector(".cm-search input[name=replace]"); r.focus(); r.value = "XX"; r.dispatchEvent(new Event("input", { bubbles: true })); r.dispatchEvent(new Event("change", { bubbles: true })); r.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true, cancelable: true })); return true; })()`); await sleep(300);
    check(`${theme} Ctrl+F(편집): 뜻 문단을 보는 동안 바꾸기 칸 Enter 는 글을 바꾸지 않음`, (await ev(`window.__odyssey.S.view.editor.view.state.doc.length`)) === len0 && !(await ev(`window.__odyssey.S.view.editor.view.state.doc.toString().includes("XX")`)));
    for (let i = 0; i < 4; i++) { await key(S0, ENTER); await sleep(250); if ((await sense()) === 0) break; }
    check(`${theme} Ctrl+F(편집): 글자 일치로 돌아오면 '바꾸기' 단추 켜짐`, (await sense()) === 0 && await ev(`!document.querySelector(".cm-search button[name=replace]").disabled`));
    await esc(); await sleep(300);
  }

  // ⑤ 뜻 찾기를 못 쓸 때 — 모델 없음(off)·껍데기 오류(throw): 글자 결과만, 표시·알림 없음
  for (const mode of ["off", "throw"]) {
    await ev(`window.__senseMode = ${JSON.stringify(mode)}; window.__senseCalls.length = 0; true`);
    await ev(`window.__odyssey.openFile("환영해요.md", {})`); await sleep(300);
    await ev(`document.querySelector('button[title^="찾기 (Ctrl+Shift+F)"], [aria-label^="찾기 (Ctrl+Shift+F)"]')?.click()`);
    await waitFor(`!!document.querySelector(".search-input")`, 3000);
    await typeIn(".search-input", "비틀림강성");
    await waitFor(`document.querySelectorAll(".list-item .snip").length >= 2`, 4000);
    await sleep(900);
    check(`${mode}: 볼트 찾기 — 글자 결과만·표시·알림 없음`, (await ev(`window.__senseCalls.length`)) >= 1 && await ev(`!document.querySelector(".kind-badge") && !document.querySelector(".sense-row") && !document.querySelector(".toast.warn, .toast.error")`));
    await ev(`document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "p", code: "KeyP", keyCode: 80, ctrlKey: true, bubbles: true }))`);
    await waitFor(`!!document.querySelector(".finder-input")`, 3000);
    await typeIn(".finder-input", "비틀림강성");
    await waitFor(`document.querySelectorAll(".finder-item").length >= 2`, 3000);
    await sleep(900);
    check(`${mode}: Ctrl+P — 글자 줄만·표시 없음`, await ev(`!document.querySelector(".finder-item .kind-badge") && ![...document.querySelectorAll(".finder-group")].some((e) => e.textContent === "뜻")`));
    await esc(); await sleep(200);
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true })`); await sleep(500);
    await key(".cm-content", { key: "f", code: "KeyF", keyCode: 70, ctrlKey: true });
    await waitFor(`!!document.querySelector(".cm-search input[name=search]")`, 3000);
    await ev(`(() => { const i = document.querySelector(".cm-search input[name=search]"); i.focus(); i.value = "비틀림강성"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    await sleep(1000);
    await key(".cm-search input[name=search]", { key: "Enter", code: "Enter", keyCode: 13 }); await sleep(300);
    check(`${mode}: Ctrl+F — 뜻 줄 없음·글자 찾기는 그대로`, await ev(`!document.querySelector(".cm-sense") && document.querySelectorAll(".cm-searchMatch").length >= 1 && !document.querySelector(".toast.warn, .toast.error")`));
    await esc(); await sleep(200);
  }
} catch (e) {
  check("예외 없이 끝남", false, String(e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
