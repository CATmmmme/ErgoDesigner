// 크롬 디버깅(CDP) 도우미 — 화면 시험 전부(헤드리스 크롬은 harness.mjs 가 부른다 — 윈도 WebView2 쪽은 디자이너용 e2e_win_toolbox.mjs 가 쓴다 — 단독판 zip 용 e2e_win*.mjs 는 걷음 R0748, cc4a4294)가 같이 쓴다. Node 22 의 WebSocket 을 쓰므로 따로 설치할 것이 없다.
import { writeFileSync } from "node:fs";
import { join } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** 가장 최근 알림의 글·수준 — 알림은 공용 토스트(vendor/toast.js, R0721)로 나가고 상태 줄은 알림 자리가 아니다. `ev(NOTICE)`(헤드리스·윈도 실기 공통) */
export const NOTICE = "import('/vendor/toast.js').then((m) => m.toastHistory().at(-1)?.text ?? '')";
export const NOTICE_LEVEL = "import('/vendor/toast.js').then((m) => m.toastHistory().at(-1)?.level ?? '')";

/** 페이지 하나에 붙는다 → { send, ev, shot, size, mouse, click, drag, …, audit, consoleErrors, close } */
export async function connect(wsUrl, outDir) {
  const ws = new WebSocket(wsUrl);
  await new Promise((r) => ws.addEventListener("open", r));
  let seq = 0; const pend = new Map(); const consoleErrors = [];
  ws.addEventListener("message", (m) => {
    const d = JSON.parse(m.data);
    if (d.id && pend.has(d.id)) { const { res, rej } = pend.get(d.id); pend.delete(d.id); d.error ? rej(new Error(d.error.message)) : res(d.result); }
    else if (d.method === "Runtime.exceptionThrown") consoleErrors.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
    else if (d.method === "Runtime.consoleAPICalled" && d.params.type === "error") consoleErrors.push(d.params.args.map((a) => a.value ?? a.description).join(" "));
  });
  const send = (method, params = {}) => new Promise((res, rej) => { const id = ++seq; pend.set(id, { res, rej }); ws.send(JSON.stringify({ id, method, params })); setTimeout(() => rej(new Error("CDP 시간 초과 " + method)), 20000).unref(); });
  const ev = async (expr) => { const r = await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
  await send("Page.enable"); await send("Runtime.enable");

  async function size(w, h, scale = 1) { await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: scale, mobile: false }); await sleep(250); }
  async function waitFor(expr, ms = 3000) { const t0 = Date.now(); for (;;) { try { if (await ev(expr)) return true; } catch { /* 아직 */ } if (Date.now() - t0 > ms) return false; await sleep(60); } }
  async function shot(name) { const r = await send("Page.captureScreenshot", { format: "png" }); writeFileSync(join(outDir, name + ".png"), Buffer.from(r.data, "base64")); return name; }
  /** 뜨는 메뉴(.pop) 안에 숨어 있는 것이면 사람처럼 그 도구의 [… ▾] 단추를 먼저 눌러 띄운다. text 를 주면 그 글자가 든 것만 본다 */
  async function reveal(sel, nth = 0, text = null) {
    const b = await ev(`(() => { const hit = [...document.querySelectorAll(${JSON.stringify(sel)})].filter((x) => ${JSON.stringify(text)} === null || x.textContent.trim().includes(${JSON.stringify(text)})); if (${JSON.stringify(text)} !== null && hit.some((x) => x.getBoundingClientRect().width > 0)) return null; const p = (${JSON.stringify(text)} === null ? hit[${nth}] : hit.find((x) => x.closest('.pop[hidden]')))?.closest('.pop[hidden]'), k = p?.parentElement.querySelector('.pop-btn'); if (!k) return null; const r = k.getBoundingClientRect(); return r.width > 0 ? { x: r.left + r.width / 2, y: r.top + r.height / 2 } : null; })()`);
    if (b) await clickAt(b.x, b.y);
  }
  const center = async (sel, nth = 0) => { await reveal(sel, nth); return centerNow(sel, nth); };
  const centerNow = (sel, nth) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height, l: r.left, t: r.top, r: r.right, b: r.bottom }; })()`);
  async function mouse(type, x, y, button = "left", clickCount = 1) { await send("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : button, buttons: type === "mouseReleased" ? 0 : button === "right" ? 2 : 1, clickCount }); }
  async function clickAt(x, y, button = "left") { await mouse("mouseMoved", x, y); await mouse("mousePressed", x, y, button); await mouse("mouseReleased", x, y, button); await sleep(120); }
  async function click(sel, nth = 0, button = "left") { const c = await center(sel, nth); if (!c) throw new Error("없음: " + sel); await clickAt(c.x, c.y, button); }
  async function drag(x0, y0, x1, y1) { await mouse("mouseMoved", x0, y0); await mouse("mousePressed", x0, y0); for (let i = 1; i <= 12; i++) { await mouse("mouseMoved", x0 + ((x1 - x0) * i) / 12, y0 + ((y1 - y0) * i) / 12); await sleep(15); } await mouse("mouseReleased", x1, y1); await sleep(250); }
  const centerText = async (sel, text) => { await reveal(sel, 0, text); return centerTextNow(sel, text); };
  const centerTextNow = (sel, text) => ev(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.trim().includes(${JSON.stringify(text)}) && x.getBoundingClientRect().width > 0); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height, l: r.left, t: r.top, r: r.right, b: r.bottom }; })()`);
  const clickText = async (sel, text, button = "left") => { const c = await centerText(sel, text); if (!c) throw new Error("없음: " + sel + " '" + text + "'"); await clickAt(c.x, c.y, button); };
  const tabs = (side) => ev(`[...document.querySelectorAll('.pane.${side} .tab')].map((t) => t.querySelector('.tx').textContent + (t.getAttribute('aria-selected') === 'true' ? '*' : ''))`);
  const calls = () => ev("window.__calls.slice()");
  const visible = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); return !!e && getComputedStyle(e).display !== 'none' && e.getBoundingClientRect().width > 0; })()`);
  const texts = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);


  /** 겹침·넘침 검사 — 머리 줄·탭 줄·상태 줄의 보이는 자식이 서로 겹치거나 줄 밖으로 나가는지, 문서가 창보다 큰지, 잘린 글이 있는지 */
  const AUDIT = `(() => {
    const out = [];
    const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
    const rows = [['.head', '.head > *'], ['.pane.left .tabbar', '.pane.left .tabbar > *, .pane.left .tabs > *'], ['.pane.right .tabbar', '.pane.right .tabbar > *, .pane.right .tabs > *'], ['.status', '.status > *']];
    for (const [rowSel, kidSel] of rows) {
      const row = document.querySelector(rowSel); if (!row || !vis(row)) continue;
      const rr = row.getBoundingClientRect();
      const kids = [...document.querySelectorAll(kidSel)].filter(vis).filter((k) => !k.matches('.grow, .sep'));
      const pane = row.closest('.pane'); const clipR = row.classList.contains('tabbar') ? row.querySelector('.tabs')?.getBoundingClientRect() : null;
      for (const k of kids) { const r = k.getBoundingClientRect(); if (r.right > rr.right + 0.5 || r.left < rr.left - 0.5 || r.bottom > rr.bottom + 0.5 || r.top < rr.top - 0.5) { if (!(k.closest('.tabs') && k.closest('.tabs') !== k && clipR)) out.push(rowSel + ' 밖으로 나감: ' + (k.textContent || k.className).trim().slice(0, 20)); } }
      const flat = kids.filter((k) => !k.closest('.tabs') || k.classList.contains('tabs'));
      for (let i = 0; i < flat.length; i++) for (let j = i + 1; j < flat.length; j++) { const a = flat[i].getBoundingClientRect(), b = flat[j].getBoundingClientRect(); if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push(rowSel + ' 겹침: ' + (flat[i].textContent || flat[i].className).trim().slice(0, 14) + ' / ' + (flat[j].textContent || flat[j].className).trim().slice(0, 14)); }
    }
    const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼 ' + de.scrollWidth + 'x' + de.scrollHeight + ' > ' + innerWidth + 'x' + innerHeight);
    const app = document.querySelector('#app').getBoundingClientRect(); if (app.right > innerWidth + 0.5 || app.bottom > innerHeight + 0.5) out.push('앱이 창 밖');
    for (const p of document.querySelectorAll('.pane')) { if (!vis(p)) continue; const r = p.getBoundingClientRect(); if (r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5 || r.left < -0.5) out.push('칸이 창 밖: ' + p.dataset.side); }
    const panes = [...document.querySelectorAll('.pane')].filter(vis).map((p) => p.getBoundingClientRect()); if (panes.length === 2 && panes[0].right > panes[1].left + 0.5) out.push('두 칸이 겹침');
    return out;
  })()`;

  /** 도구 모음 목록 → { secs: [[분류 제목, 도구 키…]…], bad: [겹침·넘침…] } — 본 창의 떠 있는 창과 새 창이 같은 목록을 쓴다 */
  const toolList = () => ev(`(() => {
    const secs = [], bad = [], list = document.querySelector('.tools'), rows = [...list.children];
    for (const e of rows) e.matches('.tool-cat') ? secs.push([e.textContent]) : secs.at(-1).push(e.dataset.tool);
    for (const e of list.querySelectorAll('*:not(svg, svg *)')) if (e.scrollWidth > e.clientWidth + 1 && e.clientWidth || e.scrollHeight > e.clientHeight + 1 && e.clientHeight) bad.push('글이 칸을 넘침: ' + e.textContent);
    rows.forEach((e, i) => { if (i && e.getBoundingClientRect().top < rows[i - 1].getBoundingClientRect().bottom - 0.5) bad.push('겹침: ' + e.textContent); });
    const box = (list.closest('.toolbox') || document.body).getBoundingClientRect(); if (box.top < 0 || box.left < 0 || box.right > innerWidth + 0.5 || box.bottom > innerHeight + 0.5) bad.push('창 밖');
    rows.at(-1).scrollIntoView(); if (rows.at(-1).getBoundingClientRect().bottom > list.getBoundingClientRect().bottom + 1) bad.push('끝 도구에 못 닿음'); list.scrollTop = 0;
    return { secs, bad };
  })()`);

  return { toolList, send, ev, shot, size, mouse, clickAt, click, clickText, center, centerText, reveal, drag, waitFor, visible, texts, tabs, calls, consoleErrors, audit: () => ev(AUDIT), close: () => { try { ws.close(); } catch { /* 이미 닫힘 */ } } };
}
