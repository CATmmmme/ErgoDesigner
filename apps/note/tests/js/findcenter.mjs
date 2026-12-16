// 찾기 탭에서 건너온 검색어(R0745) 노트 화면 시험 — 긴 지어낸 노트의 깊은 일치가 가운데(±15%)에 오고 모든 일치가 칠해지는지,
// 편집기 안 찾기(Ctrl+F)의 다음 일치가 가운데로 가는지, Esc 가 칠을 거두는지를 어둡게·밝게로 잰다. 브라우저 안 새 볼트만 쓴다.
// 사용: node findcenter.mjs <앱 주소> <크롬 경로> <캡처 폴더>
import { mkdirSync } from "node:fs";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node findcenter.mjs <앱 주소> <크롬 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };
const cdp = launchEdge(edge, { profilePrefix: "odyssey-findcenter-", outDir, logMax: 4000, timeout: 20000, shotDelay: 400 });
const { send, page, ev, waitFor, shot, cleanup, connect } = cdp;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SCROLLER = `(() => { for (let e = document.querySelector(".cm-content"); e; e = e.parentElement) { const o = getComputedStyle(e).overflowY; if ((o === "auto" || o === "scroll") && e.scrollHeight > e.clientHeight + 1) return e; } return document.scrollingElement; })()`;
const probe = (cls) => ev(`(() => {
  const sc = ${SCROLLER}; const box = sc === document.scrollingElement ? { top: 0, height: innerHeight } : sc.getBoundingClientRect();
  const els = [...document.querySelectorAll(${JSON.stringify(cls)})];
  const cur = document.querySelector(".cm-ergoFind-current") || document.querySelector(".cm-searchMatch-selected");
  const r = (cur || els[0])?.getBoundingClientRect();
  return { n: els.length, y: r ? (r.top + r.height / 2 - box.top) / box.height : null, text: (cur || els[0])?.textContent ?? null };
})()`);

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
  // 긴 지어낸 노트: 180 문단, 일치는 12번째·150번째 문단에 있다.
  const body = Array.from({ length: 180 }, (_, i) => (i === 11 || i === 149 ? `${i}번째: 비틀림강성 검토. 비틀림강성이 부족하면 Shaft 공진이 난다.` : `${i}번째 문단 — 베어링 하중과 수명 계산 메모. 지어낸 글이다.`)).join("\n\n");
  await ev(`(async () => { const O = window.__odyssey, S = O.S; await S.vault.writeText("긴노트.md", ${JSON.stringify(body)}); S.index.addFile({ path: "긴노트.md", kind: "file", mtime: Date.now(), size: ${body.length} }); S.index.setNote("긴노트.md", ${JSON.stringify(body)}); await O.refreshFiles(); return true; })()`);
  for (const theme of ["dark", "light"]) {
    await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme)}, true)`);
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true, find: "비틀림강성 shaft", line: 290 })`);
    check(`${theme}: 칠이 생김`, await waitFor(`document.querySelectorAll(".cm-ergoFind").length >= 1`, 8000));
    await sleep(500);
    const m = await probe(".cm-ergoFind");
    check(`${theme}: 칠된 줄 일치가 있음`, m.n >= 1 && /비틀림강성|Shaft/i.test(m.text || ""), JSON.stringify(m));
    const cur = await ev(`(() => { const c = document.querySelector(".cm-ergoFind-current"); if (!c) return null; const e = ${SCROLLER}, sc = e === document.scrollingElement ? { top: 0, height: innerHeight } : e.getBoundingClientRect(), r = c.getBoundingClientRect(); return { y: (r.top + r.height / 2 - sc.top) / sc.height, t: c.textContent, bg: getComputedStyle(c).backgroundColor }; })()`);
    check(`${theme}: 지금 일치가 가운데 ±15%`, cur && Math.abs(cur.y - 0.5) <= 0.15, JSON.stringify(cur));
    check(`${theme}: 줄(290)에 가까운 일치(150번째 문단)를 먼저 보임`, await ev(`${SCROLLER}.scrollTop > 3000`));
    check(`${theme}: 칠 색이 있음(투명 아님)`, cur && !/rgba\(0, 0, 0, 0\)|transparent/.test(cur.bg), JSON.stringify(cur));
    console.log("   scroller", JSON.stringify(await ev(`(() => { const s = ${SCROLLER}; return { tag: s.tagName + "." + s.className, top: s.scrollTop, ch: s.clientHeight, sh: s.scrollHeight }; })()`)));
    await shot(`note-find-${theme}.png`);
    await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await page("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    check(`${theme}: Esc 가 칠을 거둠`, await waitFor(`document.querySelectorAll(".cm-ergoFind").length === 0`, 3000));
    // 일치가 없는 검색어는 알림 없이 줄(line)로만 간다
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true, find: "없는낱말zzz", line: 100 })`);
    await sleep(500);
    check(`${theme}: 일치 없음 — 칠·오류 알림 없음`, await ev(`document.querySelectorAll(".cm-ergoFind").length === 0 && !document.querySelector(".toast.warn, .toast.error")`));
  }
  // 실제 화면 길: 왼쪽 찾기 칸(Ctrl+Shift+F)·Ctrl+P 찾기 결과 누르기 — 편집(실시간 미리보기)·읽기 보기 × 어둡게·밝게. 누르기 전·후 캡처를 남긴다.
  const READ_PROBE = `(() => { const now = CSS.highlights.get("ergo-find-now"), all = CSS.highlights.get("ergo-find"); const r = now && [...now][0]; if (!r) return null; const sc = document.querySelector(".doc-scroll").getBoundingClientRect(), q = r.getBoundingClientRect(); return { all: all ? [...all].length : 0, y: (q.top + q.height / 2 - sc.top) / sc.height, text: r.toString(), line: (r.startContainer.parentElement.closest("[data-line]") || {}).dataset?.line }; })()`;
  const EDIT_PROBE = `(() => { const c = document.querySelector(".cm-ergoFind-current"); if (!c) return null; const e = ${SCROLLER}, sc = e === document.scrollingElement ? { top: 0, height: innerHeight } : e.getBoundingClientRect(), r = c.getBoundingClientRect(); return { all: document.querySelectorAll(".cm-ergoFind").length, y: (r.top + r.height / 2 - sc.top) / sc.height, text: c.textContent }; })()`;
  const settle = () => sleep(700);
  const typeIn = (sel, v) => ev(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); i.focus(); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
  for (const theme of ["dark", "light"]) for (const mode of ["live", "preview"]) for (const via of ["side", "finder"]) {
    const tag = `${theme}-${mode === "live" ? "edit" : "read"}-${via}`;
    await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme)}, true)`);
    await ev(`window.__odyssey.openFile("환영해요.md", {})`); await sleep(300);
    await ev(`window.__odyssey.setMode(${JSON.stringify(mode)})`); await sleep(300);
    await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true })`); await sleep(600);
    await ev(`window.__odyssey.setMode(${JSON.stringify(mode)})`); await sleep(500);
    await ev(`(document.querySelector(".doc-scroll") && (document.querySelector(".doc-scroll").scrollTop = 0), true)`);
    if (via === "side") {
      await ev(`document.querySelector('button[title^="찾기 (Ctrl+Shift+F)"], [aria-label^="찾기 (Ctrl+Shift+F)"]')?.click()`);
      await waitFor(`!!document.querySelector(".search-input")`, 3000);
      await typeIn(".search-input", "비틀림강성");
      await waitFor(`document.querySelectorAll(".list-item .snip").length >= 2`, 4000);
    } else {
      await ev(`document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "p", code: "KeyP", keyCode: 80, ctrlKey: true, bubbles: true }))`);
      await waitFor(`!!document.querySelector(".finder-input")`, 3000);
      await typeIn(".finder-input", "비틀림강성");
      await waitFor(`[...document.querySelectorAll(".finder-item")].some((e) => /11번째/.test(e.textContent))`, 6000);
    }
    check(`${tag}: 누르기 전 — 칠 없음`, await ev(`!CSS.highlights.get("ergo-find") && document.querySelectorAll(".cm-ergoFind").length === 0`));
    await shot(`note-${tag}-before.png`);
    if (via === "side") await ev(`[...document.querySelectorAll(".list-item .snip")].filter((e) => /149번째/.test(e.textContent)).pop()?.click()`);
    else await ev(`(() => { const items = [...document.querySelectorAll(".finder-item")]; const it = items.filter((e) => /11번째/.test(e.textContent)).pop(); it.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true })); return true; })()`);
    await settle();
    if (process.env.DBG) console.log(tag, JSON.stringify(await ev(`({ items: [...document.querySelectorAll(".finder-item")].map((e) => e.textContent.slice(0, 40)), hl: !!CSS.highlights.get("ergo-find"), cm: document.querySelectorAll(".cm-ergoFind").length, path: window.__odyssey.S.view?.path, dlg: !!document.querySelector(".finder-input") })`)));
    const m = await ev(mode === "live" ? EDIT_PROBE : READ_PROBE);
    check(`${tag}: 누른 일치가 칠되고(진하게) 모든 일치(둘 이상)가 옅게 칠됨`, m && m.all >= 2 && /비틀림강성|Shaft/i.test(m.text || ""), JSON.stringify(m));
    check(`${tag}: 누른 일치가 맨 윗줄이 아니라 가운데 ±15%`, m && Math.abs(m.y - 0.5) <= 0.15, JSON.stringify(m));
    await shot(`note-${tag}-after.png`);
    if (via === "side") { // Esc 가 칠을 거둠(둘째 사례는 글 고치기·다른 곳 누르기)
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      check(`${tag}: Esc 로 거둠`, await waitFor(`!CSS.highlights.get("ergo-find-now") && document.querySelectorAll(".cm-ergoFind").length === 0`, 2000));
    } else {
      await ev(`(document.querySelector(${JSON.stringify(mode === "live" ? ".cm-content" : ".preview")}).dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })), document.querySelector(".cm-content") && document.querySelector(".cm-content").dispatchEvent(new MouseEvent("mousedown", { bubbles: true })), true)`);
      check(`${tag}: 다른 곳을 누르면 거둠`, await waitFor(`!CSS.highlights.get("ergo-find-now") && document.querySelectorAll(".cm-ergoFind").length === 0`, 2000));
    }
  }
  // 편집기 안 찾기: Ctrl+F → 낱말 → Enter 로 다음 일치가 가운데로
  await ev(`window.__odyssey.setMode("live")`); await sleep(300);
  await ev(`window.__odyssey.openFile("긴노트.md", { newTab: true })`);
  await sleep(500);
  const dom = (sel, init) => ev(`(() => { const t = document.querySelector(${JSON.stringify(sel)}); if (!t) return false; t.focus(); t.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...${JSON.stringify(init)} })); return true; })()`);
  await dom(".cm-content", { key: "f", code: "KeyF", keyCode: 70, ctrlKey: true });
  check("찾기 패널이 열림", await waitFor(`!!document.querySelector(".cm-search input[name=search]")`, 3000));
  await ev(`(() => { const i = document.querySelector(".cm-search input[name=search]"); i.focus(); i.value = "비틀림강성"; i.dispatchEvent(new Event("input", { bubbles: true })); i.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
  await dom(".cm-search input[name=search]", { key: "Enter", code: "Enter", keyCode: 13 });
  await sleep(600);
  const a = await probe(".cm-searchMatch");
  check("Enter 로 첫 일치 — 가운데 ±15%", a.y !== null && Math.abs(a.y - 0.5) <= 0.15, JSON.stringify(a));
  await dom(".cm-search input[name=search]", { key: "Enter", code: "Enter", keyCode: 13 });
  await sleep(600);
  const b = await probe(".cm-searchMatch");
  check("다음 일치도 가운데 ±15%(다른 자리)", b.y !== null && Math.abs(b.y - 0.5) <= 0.15, JSON.stringify(b));
  await shot("note-incrementalfind.png");
  // 결함 찾기 1회차(2~4): 귀 새지 않기 · 읽기 화면 따라가기 — 화면 안에서 모듈을 직접 불러 지어낸 DOM 으로 잰다
  const R = await ev(`(async () => {
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    const U = (p) => new URL(p, location.href).href;
    const pm = await import(U("js/previewmark.js")), fm = await import(U("js/findmark.js")), cm = await import(U("vendor/codemirror/codemirror-6.bundle.js"));
    const live = new Set(), add = document.addEventListener.bind(document), rem = document.removeEventListener.bind(document);
    document.addEventListener = (t, f, o) => { if (t === "keydown") live.add(f); return add(t, f, o); };
    document.removeEventListener = (t, f, o) => { if (t === "keydown") live.delete(f); return rem(t, f, o); };
    const out = {};
    // 2) 편집기마다 문서 귀를 남기지 않는다
    const views = [];
    for (let i = 0; i < 5; i++) { const host = document.createElement("div"); document.body.append(host); const v = new cm.EditorView({ doc: "abc 비틀림 abc", extensions: [fm.findMarks()], parent: host }); fm.markFind(v, ["비틀림"], { center: false }); views.push([v, host]); }
    out.escAdded = live.size;
    fm.clearFind(views[0][0]);
    views.slice(1).forEach(([v, h]) => { v.destroy(); h.remove(); });
    out.escAfter = live.size;
    views[0][0].destroy(); views[0][1].remove();
    // 읽기 화면 틀
    const mk = () => { const sc = document.createElement("div"); sc.style.cssText = "position:fixed;left:0;top:0;width:500px;height:400px;overflow:auto;overflow-anchor:none;background:#fff;z-index:99999"; const pv = document.createElement("div"); sc.append(pv); document.body.append(sc);
      for (let i = 0; i < 60; i++) { const p = document.createElement("p"); p.style.cssText = "height:40px;margin:0"; p.textContent = i === 45 ? "여기 비틀림강성 있다" : "문단 " + i; pv.append(p); }
      return { sc, pv }; };
    const grow = (pv, h = 300) => { const d = document.createElement("div"); d.style.height = h + "px"; pv.prepend(d); };
    const yOf = (sc) => { const r = [...CSS.highlights.get("ergo-find-now")][0].getBoundingClientRect(), b = sc.getBoundingClientRect(); return (r.top + r.height / 2 - b.top) / b.height; };
    // 3) 탭을 옮겨 읽기 화면이 떨어지면 귀를 놓는다
    { const { sc, pv } = mk(); pm.markPreview(pv, ["비틀림강성"], { scroller: sc }); out.pvListening = live.size; sc.remove();
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true })); out.pvAfterTabSwitch = live.size; out.pvHighlightLeft = !!CSS.highlights.get("ergo-find"); }
    // 4a) 늦게 높이가 바뀌면(그림) 사용자가 손대기 전에는 다시 가운데로
    { const { sc, pv } = mk(); pm.markPreview(pv, ["비틀림강성"], { scroller: sc }); out.yFirst = yOf(sc); await sleep(900); grow(pv); await sleep(300); out.yLate = yOf(sc); pm.clear(); sc.remove(); }
    // 4b) 손댄 뒤에는 끌어오지 않는다(굴림·터치·키)
    for (const kind of ["wheel", "touchstart", "keydown"]) {
      const { sc, pv } = mk(); pm.markPreview(pv, ["비틀림강성"], { scroller: sc }); await sleep(50);
      sc.dispatchEvent(kind === "wheel" ? new WheelEvent("wheel", { bubbles: true, deltaY: 40 }) : kind === "touchstart" ? new Event("touchstart", { bubbles: true }) : new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
      const top0 = sc.scrollTop; await sleep(100); grow(pv); await sleep(700); out["held_" + kind] = sc.scrollTop === top0; out["kept_" + kind] = !!CSS.highlights.get("ergo-find-now"); pm.clear(); sc.remove(); }
    // 4c) 2초가 지나면 끌어오지 않는다
    { const { sc, pv } = mk(); pm.markPreview(pv, ["비틀림강성"], { scroller: sc }); await sleep(2300); const top0 = sc.scrollTop; grow(pv); await sleep(400); out.heldAfterCap = sc.scrollTop === top0; pm.clear(); sc.remove(); }
    // 4d) 늦게 채워지는 끼움 글도 칠한다
    { const { sc, pv } = mk(); pm.markPreview(pv, ["비틀림강성"], { scroller: sc }); out.embedBefore = [...CSS.highlights.get("ergo-find")].length; await sleep(300);
      const e = document.createElement("div"); e.className = "embed-note"; e.innerHTML = "<p>끼운 글의 비틀림강성</p>"; pv.append(e); await sleep(400); out.embedAfter = [...CSS.highlights.get("ergo-find")].length; pm.clear(); sc.remove(); }
    document.addEventListener = add; document.removeEventListener = rem;
    return out;
  })()`);
  if (process.env.DBG) console.log(JSON.stringify(R));
  check("결함2: 편집기 다섯 개를 칠해도 문서 Esc 귀는 하나", R.escAdded === 1, JSON.stringify(R));
  check("결함2: 칠이 걷히고 편집기가 사라지면 귀가 0", R.escAfter === 0, JSON.stringify(R));
  check("결함3: 읽기 화면 칠은 귀를 달고 시작", R.pvListening === 1, JSON.stringify(R));
  check("결함3: 탭을 옮겨 화면이 떨어진 뒤 첫 키에서 귀·칠을 놓음", R.pvAfterTabSwitch === 0 && !R.pvHighlightLeft, JSON.stringify(R));
  check("결함4: 처음엔 가운데 ±15%", Math.abs(R.yFirst - 0.5) <= 0.15, JSON.stringify(R));
  check("결함4: 0.9초 뒤 그림 높이가 바뀌어도 다시 가운데 ±15%", Math.abs(R.yLate - 0.5) <= 0.15, JSON.stringify(R));
  for (const k of ["wheel", "touchstart", "keydown"]) check(`결함4: ${k} 뒤에는 끌어오지 않고 칠은 남김`, R["held_" + k] === true && R["kept_" + k] === true, JSON.stringify(R));
  check("결함4: 2초 뒤에는 끌어오지 않음", R.heldAfterCap === true, JSON.stringify(R));
  check("결함4: 늦게 채워진 끼움 글도 칠함", R.embedBefore === 1 && R.embedAfter === 2, JSON.stringify(R));
} catch (e) {
  check("예외 없이 끝남", false, String(e && e.stack || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
