// 움직임·눌림·알림 시험(R0721) — 대화 상자·메뉴·도구 모음의 들어옴/나감 · 탭 고르기를 앞서 그리기 · 칸 경계 끌기 rAF 묶음 · 진행 막대 transform · 1초 미만 표시 없음 · 공용 토스트 연결 · 줄인 움직임 · 눌림.
// 사용: node tests/web/motion_check.mjs <크롬 경로> <캡처 폴더>
import { spawnSync } from "node:child_process";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/motion_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const T = await launch(chrome, outDir, { profilePrefix: "drawbom-motion-" });
const { A, check, sleep } = T;
const { ev, click, clickText, center, mouse, send } = A;
await T.open("");

const toasts = () => ev("[...document.querySelectorAll('.otoast')].map((e) => ({ text: e.querySelector('.otoast-text').textContent, cls: e.className, role: e.getAttribute('role') }))");
const history = () => ev("import('/vendor/toast.js').then((m) => m.toastHistory())");
const clear = () => ev("import('/vendor/toast.js').then((m) => m.toastClear())");
const statusLine = () => ev("document.querySelector('.status .msg').textContent");
const say = (text, level = "") => ev(`import('/js/status.js').then((m) => m.say(${JSON.stringify(text)}, ${JSON.stringify(level)}))`);
const q = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);

// ───────── 1. 알림 — 공용 토스트
await sleep(300); await clear();   // 시작할 때 앱이 낸 알림은 치운다
await say("저장했습니다", "ok"); await sleep(80);
let t = await toasts();
check("결과 알림은 공용 토스트로(오른쪽 아래·완료 수준·role=status)", t.length === 1 && t[0].text === "저장했습니다" && /otoast-ok/.test(t[0].cls) && t[0].role === "status", JSON.stringify(t));
check("토스트는 들어옴 움직임(rise)을 가짐", (await ev("document.querySelector('.otoast').dataset.motion")) === "rise" && (await ev("getComputedStyle(document.querySelector('.otoast')).animationName")) === "motion-rise-in");
check("상태 줄은 알림으로 안 바뀜(늘 '준비')", (await statusLine()) === "준비");
await clear();
await say("열 수 없습니다", "error"); await sleep(80);
t = await toasts();
check("오류 알림은 role=alert·오류 수준·닫기 단추", t.length === 1 && t[0].role === "alert" && /otoast-error/.test(t[0].cls) && (await q(".otoast-x")) === 1, JSON.stringify(t));
await click(".otoast-x"); await sleep(400);
check("닫기 단추 → 나감 뒤 치움", (await q(".otoast")) === 0);
await clear();
await say("같은 알림", "warn"); await say("같은 알림", "warn"); await say("같은 알림", "warn"); await sleep(50);
check("같은 알림이 한꺼번에 몰리면 한 번만", (await history()).length === 1, JSON.stringify(await history()));
await clear();

// '…중…' 은 상태 줄 — 1초 미만이면 보이지 않고, 길어지면 보인 뒤 결과 알림에 '준비' 로 돌아감
await say("확인 중…"); await sleep(400);
check("'…' 글은 토스트가 아님 · 400ms 안엔 상태 줄도 안 바뀜(1초 미만 표시 없음)", (await q(".otoast")) === 0 && (await statusLine()) === "준비");
await say("확인했습니다", "ok"); await sleep(1300);
check("1초 안에 끝났으면 '…' 글이 끝내 안 보임", (await statusLine()) === "준비" && (await toasts()).some((x) => x.text === "확인했습니다"));
await clear();
await say("옮기는 중…"); await sleep(1250);
check("1초가 지나도 안 끝나면 상태 줄에 보임", (await statusLine()) === "옮기는 중…" && (await q(".otoast")) === 0, await statusLine());
await say("옮겼습니다", "ok"); await sleep(80);
check("결과 알림이 나오면 상태 줄은 '준비' · 결과는 토스트", (await statusLine()) === "준비" && (await toasts())[0]?.text === "옮겼습니다");
await clear();

// 뒤에 있는 탭의 알림은 그 탭이 앞에 올 때 한 번만
const hidden = await ev(`(async () => {
  const { makeCtx, showStatusOf } = await import('/js/tools/ctx.js');
  const ctx = makeCtx('ghost-tab', { key: 'x', name: 'x' }, 1);
  ctx.say('뒤 탭 알림', 'ok');
  const before = document.querySelectorAll('.otoast').length;
  showStatusOf('ghost-tab'); showStatusOf('ghost-tab');
  const h = (await import('/vendor/toast.js')).toastHistory().map((x) => x.text);
  ctx.dispose();
  return { before, h };
})()`);
check("뒤에 있는 탭의 알림: 그때는 안 내고, 앞에 올 때 한 번만(되풀이 없음)", hidden.before === 0 && JSON.stringify(hidden.h) === '["뒤 탭 알림"]', JSON.stringify(hidden));
await clear();

// ───────── 2. 대화 상자 들어옴·나감
const openDialog = () => ev(`(async () => { const { dialog } = await import('/js/dialog.js'); window.__d = undefined; dialog({ title: '움직임', body: '내용', buttons: [{ text: '취소', value: false }, { text: '확인', value: true, pri: true }] }).then((v) => { window.__d = v; }); })()`);
await ev("window.__prevFocus = (document.querySelector('.head button') || document.body).focus(), document.activeElement && document.activeElement.id");
await openDialog();
check("대화 상자: 바탕은 fade·상자는 pop 들어옴", (await ev("document.querySelector('.scrim').dataset.motion")) === "fade" && (await ev("document.querySelector('.dialog').dataset.motion")) === "pop" && (await ev("getComputedStyle(document.querySelector('.dialog')).animationName")) === "motion-pop-in");
await ev("document.getAnimations().forEach((a) => { a.pause(); a.currentTime = 60; })");
const mid = await ev("(() => { const o = +getComputedStyle(document.querySelector('.dialog')).opacity, s = getComputedStyle(document.querySelector('.dialog')).transform; return { o, s }; })()");
check("들어옴 중간 프레임(60ms): 투명도 0~1 사이·살짝 작음(확대 .97→1)", mid.o > 0 && mid.o < 1 && /matrix\(0\.9/.test(mid.s), JSON.stringify(mid));
await A.shot("dialog-mid-1200x");
await ev("document.getAnimations().forEach((a) => { a.finish(); })");
await ev("[...document.querySelectorAll('.dialog .btn')].find((b) => b.textContent === '확인').click()");   // 마우스 누름은 120ms 를 기다려 나감이 끝나 버린다
check("닫으면 바로 .scrim 이 사라지고(열린 상자로 안 셈) 나가는 중 요소가 남음 · 답은 바로 옴", (await q(".scrim")) === 0 && (await q(".scrim-out[data-state=leaving]")) === 1 && (await ev("window.__d")) === true && (await ev("[...document.querySelectorAll('.dialog')].every((d) => d.closest('.scrim-out')?.inert)")));
check("나가는 중에는 modalOpen 이 거짓(단축키가 막히지 않음)", (await ev("import('/js/dom.js').then((m) => m.modalOpen())")) === false);
await sleep(450);
check("나감이 끝나면 치워짐", (await q(".scrim-out")) === 0 && (await q(".dialog")) === 0);

// ───────── 3. 메뉴·도구 모음
await clickText(".head button", "글자 크기"); await sleep(60);
check("메뉴: menu 들어옴(위 4px→0)", (await ev("document.querySelector('.menu').dataset.motion")) === "menu" && (await ev("getComputedStyle(document.querySelector('.menu')).animationName")) === "motion-menu-in");
await ev("document.getAnimations().forEach((a) => { a.pause(); a.currentTime = 50; })");
await A.shot("menu-mid");
await ev("document.getAnimations().forEach((a) => { a.finish(); })");
await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await sleep(20);
check("Esc → .menu 사라지고 나가는 중 .menu-out 이 남음", (await q(".menu")) === 0 && (await q(".menu-out[data-state=leaving]")) === 1);
await sleep(350);
check("메뉴 나감 끝 → 치워짐", (await q(".menu-out")) === 0);
await clickText(".head button", "글자 크기"); await sleep(40);
await ev("window.__first = document.querySelector('.menu')");
await ev("import('/js/menu.js').then((m) => m.openMenu({ x: 100, y: 100 }, [{ text: '다른 메뉴' }]))"); await sleep(20);
check("메뉴를 다른 메뉴로 바꿀 땐 옛것을 바로 치움(겹치지 않음)", (await q(".menu")) === 1 && (await q(".menu-out")) === 0 && (await ev("!window.__first.isConnected")));
await ev("import('/js/menu.js').then((m) => m.closeMenu(true))"); await sleep(10);
await click(".head button[data-opener]"); await sleep(60);
check("도구 모음: menu 들어옴", (await ev("document.querySelector('.toolbox').dataset.motion")) === "menu");
await ev("document.querySelector('.head button[data-opener]').click()"); await sleep(30);
check("도구 모음을 닫으면 .toolbox → .toolbox-out(나가는 중)", (await q(".toolbox")) === 0 && (await q(".toolbox-out[data-state=leaving]")) === 1);
await sleep(350);
check("도구 모음 나감 끝 → 치워짐", (await q(".toolbox-out")) === 0);

// ───────── 4. 탭 고르기를 앞서 그리기
await T.openTool("할 일");
await sleep(200);
const tabsNow = await A.tabs("left");
check("시험 준비: 왼쪽 탭 둘", tabsNow.length === 2, tabsNow.join());
const selected = () => ev("[...document.querySelectorAll('.pane.left .tab')].map((t) => t.getAttribute('aria-selected') === 'true' ? t.querySelector('.tx').textContent : null).filter(Boolean).join()");
const shownHost = () => ev("[...document.querySelectorAll('.pane.left .tool-host')].filter((h) => !h.hidden).length");
const firstTab = tabsNow.find((x) => !x.endsWith("*")).replace("*", ""), curTab = tabsNow.find((x) => x.endsWith("*")).replace("*", "");
await ev("window.__orig = window.__mock.handlers.ws_set_active; window.__mock.handlers.ws_set_active = async (a) => { window.__setActiveStart = Date.now(); await new Promise((r) => setTimeout(r, 700)); return window.__orig(a); }");
const t0 = Date.now();
await mouse("mouseMoved", (await center(".pane.left .tab[aria-selected=false]")).x, (await center(".pane.left .tab[aria-selected=false]")).y);
const c = await center(".pane.left .tab[aria-selected=false]");
await mouse("mousePressed", c.x, c.y); await mouse("mouseReleased", c.x, c.y);
await sleep(60);
check("탭을 누르자 앱 답(700ms)을 기다리지 않고 바로 막대 선택이 바뀜", (await selected()) === firstTab && Date.now() - t0 < 600 && (await ev("window.__setActiveStart > 0")) && (await shownHost()) === 1, `${await selected()} / ${firstTab}`);
await sleep(800);
check("앱 답이 온 뒤에도 같은 선택(덮어써도 그대로)", (await selected()) === firstTab);
// 늦은 답은 버린다 — 빠르게 두 번 눌러도 마지막 선택이 남고 중간에 되돌아가지 않는다
await ev(`window.__log = []; new MutationObserver(() => window.__log.push(document.querySelector('.pane.left .tab[aria-selected=true] .tx').textContent)).observe(document.querySelector('.pane.left .tabs'), { subtree: true, attributes: true, attributeFilter: ['aria-selected'] });
  let n = 0; window.__mock.handlers.ws_set_active = async (a) => { const d = n++ === 0 ? 600 : 50; await new Promise((r) => setTimeout(r, d)); return window.__orig(a); };`);
await clickText(".pane.left .tab", curTab); await sleep(30);
await clickText(".pane.left .tab", firstTab); await sleep(900);
const log = await ev("window.__log");
const last = log.lastIndexOf(curTab), fin = log.lastIndexOf(firstTab);
check("빠른 두 번 누름: 마지막 선택이 남고, 앞 요청의 늦은 답이 되돌리지 않음", (await selected()) === firstTab && last < fin && log[log.length - 1] === firstTab, JSON.stringify(log));
// 실패하면 눌리기 전으로 되돌리고 오류를 알림
await ev("window.__mock.handlers.ws_set_active = async () => { await new Promise((r) => setTimeout(r, 200)); throw '탭을 바꾸지 못했습니다'; }");
await clear();
await clickText(".pane.left .tab", curTab); await sleep(60);
const optimistic = await selected();
await sleep(450);
check("실패하면 앞 선택으로 되돌리고 오류 토스트", optimistic === curTab && (await selected()) === firstTab && (await toasts()).some((x) => /탭을 바꾸지 못했습니다/.test(x.text) && /otoast-error/.test(x.cls)), `${optimistic} → ${await selected()}`);
await clear();
await ev("window.__mock.handlers.ws_set_active = window.__orig");

// ───────── 5. 칸 경계 끌기 — 한 프레임에 한 번만
await clickText(".head button", "화면 분할"); await sleep(250);
const burst = await ev(`(async () => {
  const g = document.querySelector('.gutter'), root = document.querySelector('.panes'), r = root.getBoundingClientRect();
  let sets = 0; const orig = CSSStyleDeclaration.prototype.setProperty;
  CSSStyleDeclaration.prototype.setProperty = function (k, v, p) { if (k === '--ratio') sets++; return orig.call(this, k, v, p); };
  const before = root.style.getPropertyValue('--ratio');
  g.dispatchEvent(new PointerEvent('pointerdown', { button: 0, clientX: r.left + r.width / 2, bubbles: true, cancelable: true }));
  for (let i = 0; i < 40; i++) dispatchEvent(new PointerEvent('pointermove', { clientX: r.left + r.width * (0.5 + i / 200), bubbles: true }));
  const inBurst = sets;
  await new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
  const afterFrame = sets, mid = root.style.getPropertyValue('--ratio');
  dispatchEvent(new PointerEvent('pointermove', { clientX: r.left + r.width * 0.4, bubbles: true }));
  dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
  const up = root.style.getPropertyValue('--ratio');
  CSSStyleDeclaration.prototype.setProperty = orig;
  return { before, inBurst, afterFrame, mid, up, calls: window.__calls.filter((c) => c === 'ws_set_ratio').length };
})()`);
check("끌기: 같은 프레임에 움직임 40번이 와도 변수는 바로 안 바뀜(0번) · 한 프레임 뒤 한 번만", burst.inBurst === 0 && burst.afterFrame === 1, JSON.stringify(burst));
check("끌기: 놓으면 마지막 움직임 자리를 프레임을 기다리지 않고 적용·저장", Math.abs(parseFloat(burst.up) - 0.4) < 0.02 && burst.calls >= 1, JSON.stringify(burst));
await sleep(200);
await clickText(".head button", "화면 분할"); await sleep(200);

// ───────── 6. 진행 막대 — transform 으로, 줄인 움직임에선 이동 없이
const bars = await ev(`(async () => {
  const mk = (html) => { const d = document.createElement('div'); d.innerHTML = html; d.style.cssText = 'position:fixed;left:0;top:0;width:300px;z-index:1;'; document.body.append(d); return d; };
  const conf = mk('<div class="conf-bar busy"><i></i></div>'), bom = mk('<div class="t-bom-compare"><div class="bk-pulse ind"><i></i></div></div>'), dp = mk('<div class="dp-modal"><div class="dp-bar pulsing"><i></i></div></div>');
  const names = () => [conf, bom, dp].map((d) => getComputedStyle(d.querySelector('i')).animationName);
  const normal = names();
  window.__barBoxes = [conf, bom, dp];
  return { normal };
})()`);
check("진행률 모름 막대 셋의 움직임: conf-slide · bk-slide · dp-pulse", JSON.stringify(bars.normal) === '["conf-slide","bk-slide","dp-pulse"]', JSON.stringify(bars.normal));
const kf = await ev(`(() => { const out = {}; for (const ss of document.styleSheets) { let rules; try { rules = ss.cssRules; } catch { continue; } for (const r of rules) if (r.type === CSSRule.KEYFRAMES_RULE) { const props = new Set(); for (const k of r.cssRules) for (const p of k.style) props.add(p); out[r.name] = [...props].sort().join(); } } return out; })()`);
const badKf = Object.entries(kf).filter(([, p]) => p.split(",").some((x) => x !== "opacity" && x !== "transform"));
check("모든 keyframes 가 transform·opacity 만 움직임(레이아웃 속성 없음)", badKf.length === 0 && Object.keys(kf).length >= 15, JSON.stringify(badKf.length ? badKf : Object.keys(kf)));
const trans = await ev(`(() => { const bad = []; for (const ss of document.styleSheets) { let rules; try { rules = ss.cssRules; } catch { continue; } const walk = (list) => { for (const r of list) { if (r.cssRules && !r.style) walk(r.cssRules); else if (r.style) { const tp = r.style.getPropertyValue('transition-property') + ' ' + r.style.getPropertyValue('transition'); if (/\\b(width|height|left|top|right|bottom|margin|padding)/.test(tp)) bad.push(r.selectorText + ' → ' + tp.trim()); } } }; walk(rules); } return bad; })()`);
check("transition 도 레이아웃 속성(width·margin·left…)을 쓰지 않음", trans.length === 0, JSON.stringify(trans));
// 채움은 transform 으로 진행률을 나타냄
const fillT = await ev(`(() => { const d = document.createElement('div'); d.innerHTML = '<div class="dp-modal"><div class="dp-bar" style="width:200px"><i style="--p:.5"></i></div></div>'; document.body.append(d); const i = d.querySelector('i'); i.style.transition = 'none'; const m = new DOMMatrix(getComputedStyle(i).transform), w = i.getBoundingClientRect().width; d.remove(); return { tx: m.m41, w }; })()`);
check("확정 진행률(--p=.5)은 채움을 transform 으로 밀어 넣음(왼쪽으로 반 폭)", Math.abs(fillT.tx + fillT.w / 2) < 1 && fillT.w > 100, JSON.stringify(fillT));

// ───────── 7. 줄인 움직임
await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
await sleep(100);
const reduced = await ev(`(() => [...window.__barBoxes].map((d) => getComputedStyle(d.querySelector('i')).animationName))()`);
await ev("window.__barBoxes.forEach((d) => d.remove())");   // 머리 줄을 가리지 않게
check("줄인 움직임: 진행률 모름 막대는 이동 없이 같은 자리 밝기 변화(hub-busy-fade)", JSON.stringify(reduced) === '["hub-busy-fade","hub-busy-fade","hub-busy-fade"]', JSON.stringify(reduced));
await openDialog(); await sleep(20);
check("줄인 움직임: 대화 상자는 확대 없이 페이드만", (await ev("getComputedStyle(document.querySelector('.dialog')).animationName")) === "motion-fade-in");
await clickText(".dialog .btn", "취소"); await sleep(450);
await clickText(".head button", "글자 크기"); await sleep(20);
check("줄인 움직임: 메뉴도 이동 없이 페이드만", (await ev("getComputedStyle(document.querySelector('.menu')).animationName")) === "motion-fade-in");
await ev("import('/js/menu.js').then((m) => m.closeMenu(true))");
const bcR = await center(".head .btn");
await mouse("mouseMoved", bcR.x, bcR.y); await mouse("mousePressed", bcR.x, bcR.y); await sleep(200);
check("줄인 움직임: 눌림에 크기 변화 없음", (await ev("getComputedStyle(document.querySelector('.head .btn:active') || document.body).transform")) === "none");
await mouse("mouseMoved", 4, 400); await mouse("mouseReleased", 4, 400);   // 단추 밖에서 떼어 눌림 끝(클릭으로 상자가 열리지 않게)
await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
await sleep(100);

// ───────── 8. 눌림
const bc = await center(".head .btn");
await mouse("mouseMoved", bc.x, bc.y); await mouse("mousePressed", bc.x, bc.y); await sleep(220);
const pressed = await ev("(() => { const e = document.querySelector('.head .btn:active'); return e ? getComputedStyle(e).transform : null; })()");
check("단추를 누르는 동안 크기 .97 로 눌림(transform)", /^matrix\(0\.97/.test(pressed || ""), String(pressed));
await mouse("mouseMoved", 4, 400); await mouse("mouseReleased", 4, 400); await sleep(220);
check("떼면 원래 크기", (await ev("getComputedStyle(document.querySelector('.head .btn')).transform")) === "none");

// ───────── 9. 1초 미만 기다림은 표시 없음
const wait = await ev(`(async () => {
  const { makePulse } = await import('/js/tools/bom_kit/kit.js');
  const p = makePulse(); document.body.append(p.el);
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  p.pulse('검사 중…'); await wait(400);
  const early = !p.el.hidden; p.stop(''); await wait(900);
  const stopped = !p.el.hidden;
  p.pulse('긴 일…'); await wait(1150);
  const late = !p.el.hidden, running = p.running; p.stop('끝'); const result = !p.el.hidden; p.stop('');
  p.el.remove();
  const { progressBar } = await import('/js/tools/drawing_path/kit.js');
  const b = progressBar(); document.body.append(b.el);
  b.pulse('색인 중…'); await wait(400);
  const dpEarly = b.el.querySelector('.dp-bar').classList.contains('pulsing'); b.set(1, '끝'); await wait(900);
  const dpStopped = b.el.querySelector('.dp-bar').classList.contains('pulsing');
  b.pulse('색인 중…'); await wait(1150);
  const dpLate = b.el.querySelector('.dp-bar').classList.contains('pulsing'); b.el.remove();
  return { early, stopped, late, running, result, dpEarly, dpStopped, dpLate };
})()`);
check("BOM 막대: 400ms 안엔 안 보임 · 일찍 끝나면 끝내 안 보임 · 1초 넘으면 보임 · 결과 글은 바로", !wait.early && !wait.stopped && wait.late && wait.running && wait.result, JSON.stringify(wait));
check("도면 복사 막대: 1초 안엔 흐르지 않고, 일찍 끝나면 끝내 안 흐르고, 1초 넘으면 흐름", !wait.dpEarly && !wait.dpStopped && wait.dpLate, JSON.stringify(wait));

// ───────── 10. 원본과 같은 사본
const py = (args) => spawnSync("python3", args, { cwd: ROOT, encoding: "utf8" });
const uiSrc = join(ROOT, "../../orca-ui/tools/vendor_web.py");
const r = py([uiSrc, "web/vendor", "--check"]); check("web/vendor 는 orca-ui 원본과 같은 사본", r.status === 0, r.stdout + r.stderr);
const g = py(["scripts/gen_tokens.py", "--check"]);
check("tokens.css 는 원본(motion 변수 포함)과 같음", g.status === 0, g.stdout + g.stderr);
check("motion 변수가 tokens.css 에 있음", (await ev("getComputedStyle(document.documentElement).getPropertyValue('--motion-panel').trim()")) === "250ms");

await T.finish();
