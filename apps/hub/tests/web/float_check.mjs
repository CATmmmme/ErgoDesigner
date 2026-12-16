// 떠 있는 창(W8) 화면 시험 — 헤드리스 크롬에 web/ 을 띄우고(가짜 Tauri: mock_tauri.js + mock_float.js) 본 창의 새 창 단추(머리 줄 [플로팅]·도구 모음 [새 창]·탭 우클릭)와
// 새 창 화면(web/float/*.html: 도구 모음·탭·시계·회의·알람)을 실제 마우스·키 입력으로 눌러 보고 1360×860·900×600·글자 130%·160% 에서 겹침·넘침을 잰다.
// 진짜 Tauri 창·트레이·맨 위 고정·소리는 여기서 보지 않는다(윈도 실기 — docs/stage3/float.md "윈도 실기에서 볼 것").
// 사용: node tests/web/float_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";
import { sleep } from "./cdp.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/float_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const FIX = join(here, "../fixtures/float");
const fixtures = Object.fromEntries(["clock_digital", "clock_analog", "clock_analog_large", "clock_digital_max"].map((n) => [n, JSON.parse(readFileSync(join(FIX, n + ".json"), "utf8"))]));

const { A, base, check, results, close } = await launch(chrome, outDir, { prelude: `window.__FIXTURES = ${JSON.stringify(fixtures)};`, profilePrefix: "drawbom-float-" });
const { send, ev, shot, size, click, clickText, center, centerText, clickAt, drag, waitFor, visible, texts, tabs, calls, consoleErrors } = A;
/** 본 창 */
async function openMain(query = "") { await send("Page.navigate", { url: base + query }); await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300); }
/** 새 창 화면 — `float_ready` 를 부르면 첫 그림이 끝난 것 */
async function openFloat(page, query = "") { await send("Page.navigate", { url: base + "float/" + page + ".html" + query }); await waitFor("window.__calls && window.__calls.includes('float_ready')", 8000); await sleep(300); }
const audit = (name) => A.audit().then((o) => check(`겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; ")));
const clear = () => ev("window.__calls.length = 0");
const q = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const count = (name) => ev(`window.__calls.filter((c) => c === ${JSON.stringify(name)}).length`);
const setScale = (k) => ev(`document.documentElement.style.setProperty('--k', '${k}')`);
/** 모든 보이는 글·단추가 자기 칸 안에 들어 있나(잘림 없음) — 새 창 본문 전용 */
const clipped = () => ev(`[...document.querySelectorAll('.fl-body *, .tool-it *')].filter((e) => e.children.length === 0 && e.getBoundingClientRect().width > 0 && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).overflow !== 'visible' && getComputedStyle(e).textOverflow !== 'ellipsis').map((e) => e.textContent.trim().slice(0, 16))`);

try {
  // ───────── 1. 본 창 — 머리 줄 [플로팅] 메뉴·도구 모음 [새 창]
  await size(1360, 860);
  await openMain();
  check("본 창 시작: 새 창 이벤트 연결(float:tab-closed·float:view 를 듣는다)", (await ev("window.__listenerNames().includes('float:view') && window.__listenerNames().includes('float:tab-closed')")) === true);
  await clickText(".head button", "플로팅");
  const items = await ev("[...document.querySelectorAll('.menu .mi')].map((b) => b.children[1].textContent)");
  check("플로팅 메뉴 네 항목", items.join("|") === "도구 모음 새 창|시계|플로팅 모두 끄기|플로팅 다시 띄우기", items.join("|"));
  await shot("01-float-menu");
  await clear();
  await clickText(".menu .mi", "도구 모음 새 창");
  check("[도구 모음 새 창] → float_toolbox_open", (await count("float_toolbox_open")) === 1);
  await click(".head button[data-opener]");
  check("도구 모음 팝업 제목 줄에 [새 창] 단추", await visible('.toolbox button[aria-label="새 창"]'));
  await shot("02-toolbox-popup");
  await clear();
  await click('.toolbox button[aria-label="새 창"]');
  check("팝업 [새 창] → 팝업 닫힘 + float_toolbox_open", !(await visible(".toolbox")) && (await count("float_toolbox_open")) === 1);
  const sideArg = await ev("window.__calls.length");
  check("떠 있는 팝업이 닫혀 도구 모음 하나만", !(await visible(".toolbox")), String(sideArg));

  // ───────── 2. 본 창 — 탭 새 창(저장 → 자리표시 → 창 띄우기 → 닫히면 본문 다시 만들기)
  await click(".head button[data-opener]"); await click(".toolbox .tool-it", 0); // 바로가기 한 번 더(두 탭)
  const tabsNow = await tabs("left");
  await clear();
  await click(".pane.left .tab:nth-child(1)", 0, "right");
  const menuTexts = await texts(".menu .mi");
  check("탭 우클릭 메뉴에 [새 창으로 열기]", menuTexts.includes("새 창으로 열기"), menuTexts.join("|"));
  await clickText(".menu .mi", "새 창으로 열기");
  await waitFor("window.__calls.includes('float_tab_open')");
  check("새 창으로 열기 → float_tab_open", (await count("float_tab_open")) === 1);
  await click(".pane.left .tab:nth-child(1) .tx");   // 우클릭한 탭이 가려져 있었으니 눌러서 본다
  await sleep(200);
  check("본 창 본문 자리: '새 창에서 열려 있습니다' 자리표시 + [그 창 앞으로]", (await visible(".fl-place")) && (await texts(".fl-place p"))[0] === "이 탭은 새 창에서 열려 있습니다." && (await texts(".fl-place .btn"))[0] === "그 창 앞으로");
  check("본 창 상태 줄: 새 창으로 열었습니다", (await ev(NOTICE)).startsWith("새 창으로 열었습니다"), (await ev(NOTICE)));
  await shot("03-placeholder");
  await audit("자리표시(1360×860)");
  await clear();
  await click(".fl-place .btn");
  check("[그 창 앞으로] → float_tab_front", (await count("float_tab_front")) === 1);
  await click(".pane.left .tab:nth-child(1)", 0, "right");
  check("이미 새 창이면 메뉴가 [새 창 앞으로 가져오기]", (await texts(".menu .mi")).includes("새 창 앞으로 가져오기") && !(await texts(".menu .mi")).includes("새 창으로 열기"));
  await clear();
  await clickText(".menu .mi", "새 창 앞으로 가져오기");
  check("새 창 앞으로 가져오기 → float_tab_front", (await count("float_tab_front")) === 1);
  // 새 창이 닫혔다(앱이 float:tab-closed 를 보낸다) → 본문을 새로 만든다
  await ev("window.__emit('float:tab-closed', { id: 'shortcuts' })");
  await sleep(300);
  check("새 창이 닫히면 자리표시가 사라지고 본문이 다시 생김", !(await visible(".fl-place")) && (await ev("!!document.querySelector('.tool-host[data-id=\"shortcuts\"] > :not(.fl-place)')")));
  check("돌아왔다고 상태 줄에 알림", (await ev(NOTICE)).startsWith("새 창을 닫아 본 창으로 돌아왔습니다"), (await ev(NOTICE)));
  // 못 띄우면 탭을 그대로 둔다
  await ev("window.__floatOpen = 'failed'");
  await click(".pane.left .tab:nth-child(1)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(400);
  check("새 창을 못 띄우면 본문 그대로·오류 알림", !(await visible(".fl-place")) && (await ev(NOTICE)).startsWith("새 창으로 전환하지 못했습니다"), (await ev(NOTICE)));
  await ev("window.__floatOpen = 'opened'");
  // 저장하지 못하면 새 창으로 열지 않는다(원본 FloatTracker: 저장 실패 → 탭 그대로) — 탭 종료 훅 하나가 실패하는 상태
  await ev("import('/js/exit.js').then((m) => { window.__rmHook = m.addExitHook('shortcuts:t', '바로가기 저장', () => { throw '디스크 가득'; }); })");
  await sleep(200); await clear();
  await click(".pane.left .tab:nth-child(1)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(400);
  check("저장 실패 → 새 창을 열지 않음·본문 그대로·실패한 이름을 알림", (await count("float_tab_open")) === 0 && !(await visible(".fl-place")) && (await ev(NOTICE)) === "저장하지 못해 새 창으로 열지 않았습니다 — 바로가기 저장 — 디스크 가득", (await ev(NOTICE)));
  await ev("window.__rmHook()");
  // 새 창에 있는 탭을 본 창에서 닫으면 새 창도 닫는다(forget)
  await click(".pane.left .tab:nth-child(2)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(300);
  await clear();
  await click(".pane.left .tab:nth-child(2) .tc");
  await sleep(300);
  check("새 창에 있는 탭을 본 창에서 닫으면 float_tab_forget", (await count("float_tab_forget")) === 1);
  // 새 창(도구 모음)이 연 탭이 본 창에 나타난다
  const v = await ev("window.__mock.handlers.ws_open({ tool: 'drawing_index', side: 'left' })");
  await ev(`window.__emit('float:view', ${JSON.stringify(v)})`); await sleep(300);
  check("float:view 로 새 탭이 본 창에 나타남", (await tabs("left")).join().includes("도면 검색"), (await tabs("left")).join());
  check("작업 공간이 바뀌어도 본 화면은 이벤트를 내보내지 않는다(float:ws 는 Rust 가 낸다 — 허브 탭에 emit 권한 없음)", await ev("window.__emitted.length === 0"), await ev("JSON.stringify(window.__emitted)"));
  void tabsNow;

  // ───────── 3. 도구 모음 새 창 화면
  for (const [w, h, k] of [[300, 460, 1], [300, 460, 1.3], [300, 460, 1.6], [240, 300, 1]]) {
    await size(w, h);
    await openFloat("toolbox", "?kind=toolbox&payload=" + encodeURIComponent(JSON.stringify({ side: "left", ontop: false })));
    await setScale(k); await sleep(200);
    check(`도구 모음 새 창 ${w}×${h} 글자 ${k * 100}%: 제목·도구 일곱`, (await texts(".fl-head h1"))[0] === "도구 모음" && (await texts(".fl-sub"))[0] === "탭에 열기" && (await ev("document.querySelectorAll('.fl-tools .tool-it').length")) === 7);
    await audit(`도구 모음 새 창 ${w}×${h} 글자 ${k * 100}%`);
    check(`도구 모음 새 창 ${w}×${h} 글자 ${k * 100}%: 잘린 글 없음`, (await clipped()).length === 0, (await clipped()).join(","));
    const tl = await A.toolList();
    check(`golden_도구 모음 새 창 ${w}×${h} 글자 ${k * 100}%: 분류·순서가 본 창과 같고 겹침·넘침 없음`, tl.bad.length === 0 && JSON.stringify(tl.secs) === '[["기본","shortcuts","todo"],["도면","drawing_index","drawing_path","dwg_edit"],["BOM","bom_compare","bom_check"]]', JSON.stringify(tl));
  }
  await size(300, 460);
  await openFloat("toolbox", "?kind=toolbox&payload=" + encodeURIComponent(JSON.stringify({ side: "right", ontop: false })));
  await shot("04-toolbox-window");
  await clear();
  await clickText(".tool-it", "도면 검색");
  await sleep(200);
  check("도구 누름 → float_toolbox_choose, 핀이 꺼져 있으면 창 닫기", (await count("float_toolbox_choose")) === 1 && (await count("float_close_me")) === 1);
  await clear();
  await click('.fl-head button[aria-label="창 고정"]'); await sleep(150);
  check("핀 누름 → ui_set(toolbox_pinned)·눌린 모양", (await count("ui_set")) === 1 && (await ev("document.querySelector('.fl-head button[aria-label=\"창 고정\"]').classList.contains('on')")));
  await clear();
  await clickText(".tool-it", "바로가기"); await sleep(200);
  check("핀을 켜면 도구를 눌러도 창이 남음", (await count("float_toolbox_choose")) === 1 && (await count("float_close_me")) === 0);
  await click('.fl-head button[aria-label="맨 위에 고정"]'); await sleep(150);
  check("맨 위 고정 → float_set_ontop", (await count("float_set_ontop")) === 1 && (await ev("document.querySelector('.fl-head button[aria-label=\"맨 위에 고정\"]').classList.contains('on')")));
  const v2 = await ev("(() => { const v = window.__mock.handlers.ws_set_split({ on: true }); return v; })()");
  await ev(`window.__emit('float:ws', ${JSON.stringify(v2)})`); await sleep(200);
  check("본 창이 분할을 켜면 안내 줄이 칸 이름으로(float:ws)", (await texts(".fl-sub"))[0] === "오른쪽 칸에 열기", (await texts(".fl-sub"))[0]);
  check("열린 도구 수('열림 n')가 따라옴", (await texts(".tool-it small")).length >= 1);
  await click(".fl-head .wc-close"); await sleep(100);
  check("창 단추 닫기 → 창 닫기 호출", (await count("win.close")) === 1);

  // ───────── 4. 탭 새 창 화면
  for (const [w, h, k] of [[1000, 700, 1], [1000, 700, 1.3], [900, 600, 1.6], [480, 320, 1]]) {
    await size(w, h);
    await openFloat("tab", "?kind=tab&key=shortcuts");
    await setScale(k); await sleep(300);
    check(`탭 새 창 ${w}×${h} 글자 ${k * 100}%: 제목·도구 본문`, (await texts(".fl-head h1"))[0] === "바로가기 — ErgoHub" && (await ev("!!document.querySelector('.tool-host')?.firstElementChild")));
    await audit(`탭 새 창 ${w}×${h} 글자 ${k * 100}%`);
  }
  await size(1000, 700);
  await openFloat("tab", "?kind=tab&key=shortcuts");
  await shot("05-tab-window");
  check("모서리 손잡이(크기 바꾸기)가 보임", await visible(".fl-grip"));
  await clear();
  await ev("window.__emit('float:close-request', { label: 'float-tab-1' })");
  await waitFor("window.__calls.includes('float_close_me')");
  check("닫기 요청 → 응답 → 저장 훅 → 닫기", (await count("float_close_ack")) === 1 && (await count("float_close_me")) === 1);
  await clear();
  await ev("window.__emit('float:flush', { id: 7, labels: ['float-tab-1'], save_only: false })"); await sleep(300);
  check("float:flush → float_flush_done(오류 없음, 요청 번호 7 을 그대로)", (await count("float_flush_done")) === 1 && (await ev("window.__last.float_flush_done.id")) === 7 && !(await ev("window.__last.float_flush_done.error")), JSON.stringify(await ev("window.__last.float_flush_done")));
  await clear();
  await ev("window.__emit('float:flush', { id: 8, labels: ['float-tab-2', 'float-tab-3'], save_only: false })"); await sleep(250);
  await ev("window.__emit('float:flush', { id: 9, save_only: false })"); await sleep(250);
  check("저장 요청이 이 창을 가리키지 않으면(다른 창 이름·창 목록 없음) 답하지 않는다 — 한 창 닫기 저장이 다른 창을 건드리지 않음", (await count("float_flush_done")) === 0);
  // 껍데기(ErgoDesigner) 종료 준비 단계(save_only)면 저장 훅만, 확정(없음·거짓)이면 전부 — 하던 일을 멈추는 마무리 훅이 취소될 수 있는 종료 준비 때 돌지 않게(R0748)
  await ev("import('/js/exit.js').then((m) => { window.__phase = []; m.addExitHook('t:keep', '저장만', () => window.__phase.push('save'), { save: true }); m.addExitHook('t:final', '마무리', () => window.__phase.push('final')); })");
  await sleep(200);
  await ev("window.__emit('float:flush', { id: 1, labels: ['float-tab-1'], save_only: true })"); await sleep(300);
  check("float:flush(save_only) → 저장 훅만 돈다", (await ev("window.__phase.join()")) === "save", await ev("window.__phase.join()"));
  await ev("window.__phase.length = 0");
  await ev("window.__emit('float:flush', { id: 2, labels: ['float-tab-1'], save_only: false })"); await sleep(300);
  check("float:flush(save_only 아님) → 마무리 훅까지 전부 돈다", (await ev("window.__phase.join()")) === "save,final", await ev("window.__phase.join()"));
  await clear();
  await ev("window.__emit('float:close-request', { label: 'float-tab-99' })"); await sleep(200);
  check("다른 창 이름의 닫기 요청은 무시", (await count("float_close_ack")) === 0);
  // 저장에 실패하면 [그래도 닫기] 로 묻는다(원본 TabCloseTest) — 취소하면 창을 남긴다
  await ev("import('/js/exit.js').then((m) => m.addExitHook('t:fail', '바로가기 저장', () => { throw '디스크 가득'; }))");
  await sleep(200); await clear();
  await ev("window.__emit('float:close-request', { label: 'float-tab-1' })");
  await waitFor("document.querySelector('.dialog') !== null");
  check("저장 실패 → 확인 상자에 실패한 이름·[그래도 닫기]", (await texts(".dialog"))[0].includes("저장하지 못한 것이 있습니다") && (await texts(".dialog"))[0].includes("바로가기 저장 — 디스크 가득") && (await texts(".dialog button")).includes("그래도 닫기"), (await texts(".dialog"))[0]);
  await clickText(".dialog button", "취소"); await sleep(250);
  check("[취소] → 창을 남기고 알림", (await count("float_close_me")) === 0 && (await ev(NOTICE)) === "닫기를 취소했습니다", (await ev(NOTICE)));
  await ev("window.__emit('float:close-request', { label: 'float-tab-1' })");
  await waitFor("document.querySelector('.dialog') !== null");
  await clickText(".dialog button", "그래도 닫기"); await sleep(250);
  check("[그래도 닫기] → 창 닫기", (await count("float_close_me")) === 1);
  await clear();
  await ev("window.__emit('float:flush', { id: 3, labels: ['float-tab-1'], save_only: false })"); await sleep(300);
  check("저장 실패 → float_flush_done 에 실패 글(요청 번호 3)", (await ev("window.__last.float_flush_done.error")) === "바로가기 저장 — 디스크 가득" && (await ev("window.__last.float_flush_done.id")) === 3, JSON.stringify(await ev("window.__last.float_flush_done")));
  // 결함 찾기 1회차 12 — 준비(저장만)와 확정(전부)·탭 닫기 저장이 겹쳐 돌아도 훅은 자기를 부른 단계를 본다(옛 전역 '지금 단계' 는 복원 순서가 엉켜 한쪽이 틀린 값을 봤다)
  const overlap = await ev(`import('/js/exit.js').then(async (m) => {
    const seen = [];
    m.addExitHook('t:ph', '단계', async (ph) => { await new Promise((r) => setTimeout(r, ph === 'save' ? 60 : 20)); seen.push(ph); }, { save: true, phased: true });
    const [a, b] = await Promise.all([m.runSaveHooks(), m.runExitHooks()]);
    const first = seen.slice().sort().join();
    const after = [];
    m.addExitHook('t:after', '단계 뒤', (ph) => { after.push(ph); }, { save: true, phased: true });
    await m.runSaveHooks(); await m.runExitHooks();
    return { seen: first, failed: [a.length, b.length], after: after.join() };
  })`);
  check("겹친 준비·확정 — 단계 훅은 각자 불린 단계를 본다(save 한 번·final 한 번)", overlap.seen === "final,save", JSON.stringify(overlap));
  check("끝난 뒤 단계가 새지 않는다 — 다음 준비·확정도 save·final 로 불림", overlap.after === "save,final", JSON.stringify(overlap));

  // 결함 찾기 1회차 1 — 동기화가 설정을 바꿨다는 알림을 탭 새 창도 본 화면처럼 받는다(못 받으면 이 창의 낡은 메모리 설정이 다음 저장 때 받은 값을 되돌려 다른 기기로 퍼진다, §14.1 4번)
  await openFloat("tab", "?kind=tab&key=shortcuts");
  await ev("window.__docEvt = 0; document.addEventListener('hub:settings-changed', () => { window.__docEvt++; })");
  const kBefore = await ev("document.documentElement.style.getPropertyValue('--k')");
  await ev("window.__mock.ui.font_scale = 1.3");
  await clear();
  await ev("window.__emit('hub:settings-changed', null)"); await sleep(500);
  check("탭 새 창: hub:settings-changed → 문서 이벤트 `hub:settings-changed`(설정을 읽는 도구가 다시 읽는다)", (await ev("window.__docEvt")) >= 1, String(await ev("window.__docEvt")));
  check("탭 새 창: 바뀐 글자 크기를 다시 얹는다(--k)", (await ev("document.documentElement.style.getPropertyValue('--k')")) === "1.3", `${kBefore} → ${await ev("document.documentElement.style.getPropertyValue('--k')")}`);
  await ev("window.__mock.ui.font_scale = 1");

  // ───────── 5. 바탕화면 시계 창
  const FIT = () => ev("window.__fit");
  const wheelAt = (x, y, dy) => send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: dy });
  /** 시계 판 안의 칸들이 겹치지 않고 판 안에 있는지, 창(=맞춘 크기)보다 안 큰지 */
  const clockAudit = () => ev(`(() => {
    const out = [], ck = document.querySelector('.ck'), cr = ck.getBoundingClientRect();
    const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
    for (const row of [ck, document.querySelector('.ck-btns')]) {
      if (!row || !vis(row)) continue;
      const rr = row.getBoundingClientRect(), kids = [...row.children].filter(vis);
      for (const k of kids) { const r = k.getBoundingClientRect(); if (r.left < rr.left - 0.5 || r.right > rr.right + 0.5 || r.top < rr.top - 0.5 || r.bottom > rr.bottom + 0.5) out.push('밖으로 나감: ' + (k.className.baseVal ?? k.className)); }
      for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) { const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect(); if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + kids[i].className + ' / ' + kids[j].className); }
    }
    if (cr.right > innerWidth + 0.5 || cr.bottom > innerHeight + 0.5) out.push('시계 판이 창보다 큼 ' + cr.width + 'x' + cr.height + ' > ' + innerWidth + 'x' + innerHeight);
    const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼');
    return out;
  })()`);
  async function openClock(fixture, state = {}, style = {}) {
    await send("Page.navigate", { url: base + "float/clock.html?kind=clock&fixture=" + fixture });
    await waitFor("window.__calls && window.__calls.includes('float_ready')", 8000);
    await ev(`Object.assign(window.__clockState, ${JSON.stringify(state)}); Object.assign(window.__clockStyle, ${JSON.stringify(style)})`);
    await sleep(1300);   // 1초 점검이 한 번 돌아 바뀐 상태를 그린다
  }
  /** 창을 맞춰진 크기로 줄여 놓고 판이 안 넘치는지 잰다 */
  async function fitAudit(name) {
    const f = await FIT();
    check(`시계 창이 내용 크기를 요청함(맞춤 번호 포함) — ${name}`, !!f && f.width > 60 && f.height > 40 && Number.isFinite(f.seq) && f.seq > 0, JSON.stringify(f));
    if (!f) return;
    await size(f.width, f.height);
    await sleep(200);
    const a = await clockAudit();
    check(`겹침·넘침 없음 — 시계 ${name}`, a.length === 0, a.join("; "));
  }

  for (const [k, label] of [[1, "100%"], [1.3, "130%"], [1.6, "160%"]]) {
    await size(700, 500);
    await openClock("clock_digital");
    await setScale(k); await sleep(1200);
    check(`시계 디지털 ${label}: 시각·날짜`, (await texts(".ck-time"))[0] === "오후 2:05:09" && (await texts(".ck-date"))[0] === "2026년 9월 29일 화요일");
    check(`시계 디지털 ${label}: [−] [100%] [+] [✥] [맨 위] 다섯`, (await ev("document.querySelectorAll('.ck-btns > *').length")) === 5 && (await texts(".ck-pct"))[0] === "100%");
    await fitAudit(`디지털 ${label}`);
  }
  await size(700, 500);
  await openClock("clock_digital");
  await shot("06-clock-digital");
  await clear();
  await click('.ck-btns button[aria-label="시계 크게"]'); await sleep(150);
  check("[+] → float_clock_scale(+1)", (await ev("window.__last.float_clock_scale.delta")) === 1);
  await click('.ck-btns button[aria-label="시계 작게"]'); await sleep(150);
  check("[−] → float_clock_scale(−1)", (await ev("window.__last.float_clock_scale.delta")) === -1);
  await click(".ck-pct"); await sleep(150);
  check("[100%] → float_clock_scale(0)", (await ev("window.__last.float_clock_scale.delta")) === 0);
  const pc = await center(".ck-time");
  await wheelAt(pc.x, pc.y, -120); await sleep(200);
  check("휠 위로 → 크게", (await ev("window.__last.float_clock_scale.delta")) === 1);
  await wheelAt(pc.x, pc.y, 120); await sleep(200);
  check("휠 아래로 → 작게", (await ev("window.__last.float_clock_scale.delta")) === -1);
  await clear();
  await clickAt(pc.x, pc.y, "right"); await sleep(150);
  check("우클릭 → 메뉴(float_clock_popup)", (await count("float_clock_popup")) === 1);
  await clear();
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: pc.x, y: pc.y, button: "left", clickCount: 2 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: pc.x, y: pc.y, button: "left", clickCount: 2 });
  await sleep(200);
  check("더블클릭 → 허브 열기(float_show_main)", (await count("float_show_main")) === 1);
  check("[✥] 끌기 손잡이(위치 고정이 꺼졌을 때)", await ev("(() => { const g = document.querySelector('.ck-grip'); return !g.disabled && g.hasAttribute('data-drag'); })()"));
  await click('.ck-btns button[aria-label="맨 위에 고정"]'); await sleep(150);
  check("[맨 위] → float_clock_set(ontop=false)", (await ev("window.__last.float_clock_set.values.ontop")) === false);

  await openClock("clock_digital", { locked: true, menu_hidden: false });
  check("위치 고정이면 [✥] 가 꺼지고 끌기 표시가 없음", await ev("(() => { const g = document.querySelector('.ck-grip'); return g.disabled && !g.hasAttribute('data-drag'); })()"));
  await openClock("clock_digital", { menu_hidden: true });
  check("시계 메뉴 숨기기 → 단추 줄이 사라짐(시각은 남음)", !(await visible(".ck-btns")) && (await visible(".ck-time")));
  await fitAudit("메뉴 숨김");
  await openClock("clock_digital", { opacity: 0.7 });
  check("투명도 70% → 판 불투명도", (await ev("document.querySelector('.ck').style.opacity")) === "0.7");
  await openClock("clock_digital_max", {}, {});
  check("24시간제·다음 할 일 줄(show_next)", (await texts(".ck-time"))[0] === "14:05:09" && (await texts(".ck-next"))[0] === "알람 14:00 회의 준비");
  await fitAudit("디지털 최대 배율·다음 줄");
  await shot("07-clock-digital-max");

  for (const [fx, label] of [["clock_analog", "아날로그"], ["clock_analog_large", "아날로그 크게·눈금 60·굵은 바늘"]]) {
    for (const k of [1, 1.6]) {
      await size(700, 500);
      await openClock(fx);
      await setScale(k); await sleep(1200);
      const lines = await ev("({ ring: document.querySelectorAll('.ck-ring').length, tick: document.querySelectorAll('.ck-tick').length, hand: document.querySelectorAll('.ck-hand').length, sec: document.querySelectorAll('.ck-sec').length, hub: document.querySelectorAll('.ck-hub').length })");
      const want = fx === "clock_analog" ? 12 : 60;
      check(`시계 ${label} 글자 ${k * 100}%: 원·눈금 ${want}·시침 분침 초침·가운데 점`, lines.ring === 1 && lines.tick === want && lines.hand === 2 && lines.sec === 1 && lines.hub === 1, JSON.stringify(lines));
      check(`시계 ${label} 글자 ${k * 100}%: 날짜·요일 글자`, (await texts(".ck-ad")).join("|") === "2026-09-29|화요일");
      await fitAudit(`${label} 글자 ${k * 100}%`);
    }
  }
  await size(700, 500);
  await openClock("clock_analog", {}, { seconds: false });
  check("초를 끄면 초침이 없음", (await ev("document.querySelectorAll('.ck-sec').length")) === 0);
  await openClock("clock_analog_large");
  await shot("08-clock-analog");

  // ───────── 7. 바탕화면 회의 창
  const meetAudit = () => ev(`(() => {
    const out = [], vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
    const head = document.querySelector('.fl-head'), hr = head.getBoundingClientRect(), kids = [...head.children].filter(vis).filter((k) => !k.classList.contains('grow'));
    for (const k of kids) { const r = k.getBoundingClientRect(); if (r.right > hr.right + 0.5 || r.left < hr.left - 0.5 || r.bottom > hr.bottom + 0.5) out.push('머리 줄 밖으로 나감: ' + k.className); }
    for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) { const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect(); if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + kids[i].className + ' / ' + kids[j].className); }
    const t = document.querySelector('.mt-text').getBoundingClientRect(), g = document.querySelector('.fl-grip').getBoundingClientRect();
    if (t.height < 20) out.push('글 상자가 너무 낮음 ' + t.height);
    if (g.right > innerWidth + 0.5 || g.bottom > innerHeight + 0.5) out.push('손잡이가 창 밖');
    const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼');
    return out;
  })()`);
  for (const [w, h, k] of [[320, 260, 1], [320, 260, 1.3], [320, 260, 1.6], [200, 120, 1], [900, 600, 1.6]]) {
    await size(w, h);
    await openFloat("meeting", "?kind=meeting&key=m1&payload=" + encodeURIComponent(JSON.stringify({ ontop: false })));
    await setScale(k); await sleep(2300);   // 2초 점검이 한 번 돌아 글이 들어온다
    check(`회의 창 ${w}×${h} 글자 ${k * 100}%: 제목·읽기 전용 글`, (await texts(".fl-head h1"))[0] === "회의 · 주간 회의" && (await ev("document.querySelector('.mt-text').readOnly && document.querySelector('.mt-text').value.startsWith('2026-10-06 · 주간 회의')")));
    const a = await meetAudit();
    check(`겹침·넘침 없음 — 회의 창 ${w}×${h} 글자 ${k * 100}%`, a.length === 0 || (w === 200 && h === 120 && k === 1 ? a.every((x) => x.startsWith("글 상자")) : false), a.join("; "));
  }
  await size(320, 260);
  await openFloat("meeting", "?kind=meeting&key=m1&payload=" + encodeURIComponent(JSON.stringify({ ontop: false })));
  await sleep(300);
  await shot("10-meeting-window");
  check("[≡] 끌기 손잡이", await ev("document.querySelector('.fl-handle').hasAttribute('data-drag')"));
  check("모서리 ◢ 손잡이", await visible(".fl-grip"));
  await clear();
  await click('.fl-head button[aria-label="맨 위에 고정"]'); await sleep(150);
  check("맨 위 고정 → float_meeting_ontop", (await ev("window.__last.float_meeting_ontop.on")) === true);
  await clear();
  await click('.fl-head button[aria-label="바탕화면에서 내리기"]'); await sleep(150);
  check("[×] → float_meeting_down(내리기)", (await count("float_meeting_down")) === 1 && (await count("float_close_me")) === 0);
  await ev("window.__meetFail = true"); await clear();
  await click('.fl-head button[aria-label="바탕화면에서 내리기"]'); await sleep(200);
  check("저장 못 하면 창을 남기고 알림", (await ev(NOTICE)).startsWith("저장하지 못해 아직 닫지 않았습니다"), (await ev(NOTICE)));
  const area = await center(".mt-text");
  await ev("window.__meet.text = '바뀐 글'"); await sleep(2300);
  check("회의가 바뀌면 2초 안에 글이 따라옴", (await ev("document.querySelector('.mt-text').value")) === "바뀐 글");
  void area;

  // ───────── 8. 알람 울림 창(원본 alarm_ui.py AlarmWindow·MessageAlarm) — 줄마다 [열기]·[10분 뒤 다시]·[끄기]·[모두 닫기] / 쉬는 시간 알림 [확인]
  const ROWS = [{ id: "t1", title: "도면 검토 회의 준비", at: "2026-11-18T09:30:00", text: "11/18 09:30" }, { id: "t2", title: "긴 제목 — 거래처 회신 확인 후 도면 개정본을 보내고 일정을 다시 잡기(두 줄 이상으로 이어지는 글)", at: "2026-11-18T09:30:00", text: "11/18 09:30" }];
  const alarmUrl = (kind, extra = {}) => "?kind=alarm&payload=" + encodeURIComponent(JSON.stringify({ kind, note: kind === "missed" ? "앱이 꺼져 있던 사이 지난 알람이 있습니다(지금 울리는 것도 함께)." : "", rows: ROWS, ...extra }));
  const alarmAudit = () => ev(`(() => {
    const out = [], de = document.documentElement, list = document.querySelector('.al-list');
    if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼 ' + de.scrollHeight + '>' + innerHeight);
    if (list.scrollHeight > list.clientHeight + 1) out.push('목록이 잘림(안쪽 스크롤) ' + list.scrollHeight + '>' + list.clientHeight);
    const bd = document.querySelector('.fl-body'), ft = document.querySelector('.al-foot'), cs = getComputedStyle(bd); const slack = bd.getBoundingClientRect().bottom - parseFloat(cs.paddingBottom) - ft.getBoundingClientRect().bottom; if (Math.abs(slack) > 2 || list.getBoundingClientRect().bottom > ft.getBoundingClientRect().top + 0.5) out.push('빈칸 또는 겹침 ' + slack);
    for (const e of document.querySelectorAll('.al-row, .al-btns, .al-foot, .fl-head')) { const r = e.getBoundingClientRect(); if (r.right > innerWidth + 0.5 || r.left < -0.5) out.push('가로로 나감: ' + e.className); }
    for (const e of document.querySelectorAll('.al-btns .btn, .al-foot .btn')) { if (e.scrollWidth > e.clientWidth + 1) out.push('단추 글자 잘림: ' + e.textContent); }
    const btns = [...document.querySelectorAll('.al-row')].map((r) => [...r.querySelectorAll('.btn')].map((b) => b.getBoundingClientRect()));
    for (const row of btns) for (let i = 0; i < row.length; i++) for (let j = i + 1; j < row.length; j++) { const a = row[i], b = row[j]; if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('단추가 겹침'); }
    return out;
  })()`);
  const fitSize = async () => { await size(460, await fitH()); await sleep(100); };
  const fitH = () => ev("window.__last.float_alarm_fit && window.__last.float_alarm_fit.height");
  for (const k of [1, 1.3, 1.6]) {
    // 창 높이는 내용에 맞춘다 — 화면이 float_alarm_fit 으로 알린 높이로 창을 맞췄을 때 넘침·잘림·겹침이 없고, 남는 빈칸도 없어야 한다(글자 크기별로 다시 재서 알림)
    await size(460, 900);
    await openFloat("alarm", alarmUrl("live") + "&k=" + k);
    const h1 = await fitH();
    await size(460, h1); await sleep(100);
    const a = await alarmAudit();
    check(`알람 창 글자 ${k * 100}% — 알린 높이(${h1})에 맞추면 넘침·잘림·겹침·빈칸 없음`, a.length === 0 && h1 < 900, a.join("; ") + " h=" + h1);
  }
  await size(460, 900);
  await openFloat("alarm", alarmUrl("live"));
  check("알람 창: 제목·두 줄·줄마다 세 단추·[모두 닫기]", (await texts(".fl-head h1"))[0] === "할 일 알람" && (await q(".al-row")) === 2 && (await ev("[...document.querySelectorAll('.al-row')].every((r) => [...r.querySelectorAll('.btn')].map((b) => b.textContent).join('|') === '열기|10분 뒤 다시|끄기')")) && (await texts(".al-foot .btn"))[0] === "모두 닫기");
  check("알람 창: 줄마다 시각(월/일 시:분)·제목", (await texts(".al-at")).join("|") === "11/18 09:30|11/18 09:30" && (await texts(".al-title"))[0].endsWith("도면 검토 회의 준비"));
  check("알람 창: 열릴 때 내용 높이를 float_alarm_fit 으로 알림", typeof (await fitH()) === "number" && (await fitH()) > 150);
  check("알람 창: 놓친 알람 안내 글은 없음(지금 울린 알람)", (await q(".al-note")) === 0);
  await fitSize(); await shot("11-alarm-window"); await size(460, 900);
  await clear();
  await click(".al-row .btn.pri"); await sleep(200);
  check("[열기] → float_alarm_act open · 그 줄만 사라지고 창은 남음", (await ev("window.__last.float_alarm_act.what")) === "open" && (await ev("window.__last.float_alarm_act.id")) === "t1" && (await q(".al-row")) === 1 && (await count("float_close_me")) === 0);
  check("줄이 줄면 창 높이를 다시 맞춤", (await count("float_alarm_fit")) === 1);
  await ev("window.__alarmFail = '알람 다시 알림 저장 실패 — 잠금 시간 초과'");
  await click(".al-row .btn:nth-child(2)"); await sleep(200);
  check("저장 실패 → 줄을 남기고 상태 줄에 알림", (await q(".al-row")) === 1 && (await count("float_close_me")) === 0 && (await ev(NOTICE)).startsWith("알람 다시 알림 저장 실패"), (await ev(NOTICE)));
  await ev("window.__alarmFail = ''");
  await click(".al-row .btn:nth-child(2)"); await sleep(200);
  check("[10분 뒤 다시] → float_alarm_act snooze · 마지막 줄이 사라지면 창도 닫힘", (await ev("window.__last.float_alarm_act.what")) === "snooze" && (await count("float_close_me")) === 1);
  await openFloat("alarm", alarmUrl("live")); await clear();
  await click(".al-row:last-child .btn:nth-child(3)"); await sleep(150);
  check("[끄기] → float_alarm_act off(그 줄)", (await ev("window.__last.float_alarm_act.what")) === "off" && (await ev("window.__last.float_alarm_act.id")) === "t2");
  await clear();
  await click(".al-foot .btn"); await sleep(120);
  check("[모두 닫기] → 창 닫기(남은 줄은 이미 차지했으니 다시 울리지 않음)", (await count("float_close_me")) === 1 && (await count("float_alarm_act")) === 0);
  await clear();
  await ev("dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))"); await sleep(120);
  check("Esc → 닫기", (await count("float_close_me")) === 1);

  await size(460, 900);
  await openFloat("alarm", alarmUrl("missed"));
  check("놓친 알람 창: 제목·안내 글(원본 문구)", (await texts(".fl-head h1"))[0] === "놓친 알람" && (await texts(".al-note"))[0] === "앱이 꺼져 있던 사이 지난 알람이 있습니다(지금 울리는 것도 함께).");
  await fitSize(); await shot("12-alarm-missed"); await size(460, 900);

  const NOTICE_PAYLOAD = encodeURIComponent(JSON.stringify({ kind: "notice", title: "쉬는 시간 — 점심", text: "점심 시작(12:00~13:00)" }));
  await size(460, 900);
  await openFloat("alarm", "?kind=alarm&payload=" + NOTICE_PAYLOAD);
  check("쉬는 시간 알림: [알람] 제목·글·[확인]만", (await texts(".al-head"))[0] === "[알람] 쉬는 시간 — 점심" && (await texts(".al-msg"))[0] === "점심 시작(12:00~13:00)" && (await q(".al-row")) === 0 && (await texts(".al-foot .btn")).join("|") === "확인");
  check("[확인]에 초점(Enter = 확인)", await ev("document.activeElement && document.activeElement.textContent === '확인'"));
  check("쉬는 시간 알림도 내용 높이를 알림", typeof (await fitH()) === "number");
  await fitSize(); await shot("13-alarm-notice"); await size(460, 900);
  await clear();
  await click(".al-foot .btn"); await sleep(120);
  check("[확인] → 닫기", (await count("float_close_me")) === 1);
  await clear();
  await ev("dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }))"); await sleep(120);
  check("Enter → 닫기", (await count("float_close_me")) === 1);
  await clear();
  await ev("dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))"); await sleep(120);
  check("Esc → 닫기(제목줄 X 와 같다)", (await count("float_close_me")) === 1);
  {
    const h2 = await fitH();
    await size(460, h2); await sleep(100);
    const a = await alarmAudit();
    check(`겹침·넘침 없음 — 쉬는 시간 알림(${h2})`, a.length === 0, a.join("; "));
  }

  // 본 창 — 알람 [열기](float:actions → float_actions_take 의 open_task)가 할 일 관리 탭을 앞으로 하고 편집을 부른다
  await size(1360, 860);
  await openMain();
  await clear();
  await ev("window.__pushAction({ action: 'open_task', id: 't1' })"); await sleep(500);
  check("알람 [열기] → 할 일 관리 탭을 열거나 앞으로", (await count("ws_open")) + (await count("ws_set_active")) >= 1);
  // 시계 우클릭 [설정…] → 설정 창 [시계] 쪽(원본 `_launcher_request` op settings). [허브 열기]는 Rust 가 본 창을 앞으로 내는 것으로 끝이라 화면에 오는 일이 없다(R0748).
  await ev("window.__pushAction({ action: 'settings', page: 'clock' })"); await sleep(500);
  check("시계 [설정…] → 설정 창이 [시계] 쪽으로 열림(준비 중 알림 아님)", (await visible(".set-win")) && (await ev("document.querySelector('.set-nav-i[aria-current=page]')?.textContent")) === "시계" && (await count("conf_clock_state")) === 1 && !(await ev(NOTICE)).includes("준비 중"), (await ev("document.querySelector('.set-nav-i[aria-current=page]')?.textContent")));
  await shot("14-clock-settings-opened");
  await ev("window.__pushAction({ action: 'settings', page: 'clock' })"); await sleep(200);
  check("이미 떠 있으면 새로 열지 않고 그 쪽으로", (await ev("document.querySelectorAll('.set-win').length")) === 1);
  await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); await sleep(200);
  check("Esc → 설정 창 닫힘", !(await visible(".set-win")));

  // ───────── 6. 본 창 머리 줄 [플로팅] — 시계·모두 끄기·다시 띄우기
  await size(1360, 860);
  await openMain();
  await ev("window.__clockState.on = false");
  await clickText(".head button", "플로팅");
  check("플로팅 메뉴: 시계(꺼져 있으면 체크 없음)·모두 끄기·다시 띄우기 모두 눌림", (await ev("[...document.querySelectorAll('.menu .mi')].every((b) => !b.disabled)")) && (await ev("document.querySelectorAll('.menu .mi .mk')[1].textContent")) === "");
  await clear();
  await clickText(".menu .mi", "시계"); await sleep(250);
  check("메뉴 [시계] → float_clock_set_on(켜기)", (await ev("window.__last.float_clock_set_on.on")) === true);
  await clickText(".head button", "플로팅");
  check("시계가 켜져 있으면 메뉴에 체크", (await ev("document.querySelectorAll('.menu .mi .mk')[1].textContent")) === "✓");
  await clickText(".menu .mi", "플로팅 모두 끄기"); await sleep(200);
  check("[플로팅 모두 끄기] → float_all_off", (await count("float_all_off")) === 1);
  await clickText(".head button", "플로팅");
  await clickText(".menu .mi", "플로팅 다시 띄우기"); await sleep(200);
  check("[플로팅 다시 띄우기] → float_all_on", (await count("float_all_on")) === 1);
  // 다른 프로세스가 주인이면 Rust 가 "…넘겨받으면 떠요" 로 거절한다(`float::require_owner`) — 실패 접두("바꾸지 못했습니다 —")를 붙이지 않고 경고로 그대로 알린다(결함 찾기 2회차)
  await ev("window.__mock.handlers.float_clock_set_on = async () => { throw '다른 창이 맡고 있어 지금은 못 띄워요 — 설정은 저장했고 넘겨받으면 떠요'; }");
  await clickText(".head button", "플로팅");
  await clickText(".menu .mi", "시계"); await sleep(300);
  // 토스트는 한 번에 하나라 줄 서므로 알림 기록(toastHistory)에서 본다
  const owner = await ev("import(new URL('./vendor/toast.js', document.baseURI).href).then((m) => m.toastHistory().map((x) => x.text))");
  check("주인이 아니라 못 띄우면 '못 띄워요 — 설정은 저장했고 넘겨받으면 떠요' 그대로(실패 접두 없음)", owner.some((t) => t === "다른 창이 맡고 있어 지금은 못 띄워요 — 설정은 저장했고 넘겨받으면 떠요") && !owner.some((t) => t.includes("바꾸지 못했습니다")), JSON.stringify(owner));
  await shot("09-float-menu-live");

  check("콘솔 오류 없음", consoleErrors.length === 0, consoleErrors.join(" | ").slice(0, 300));
} catch (e) {
  check("시험 중 예외", false, e && e.stack || e);
}
const { pass, fail } = results();
console.log(`\n${pass} 통과, ${fail} 실패`);
close();
process.exit(fail ? 1 : 0);
