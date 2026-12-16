// ErgoDesigner 허브 탭(`window.__ergo` 가 있는 화면) 안의 도구 모음 새 창·탭 새 창 시험(R0748) — float_check.mjs 가 단독판 본 창 쪽을 보고, 여기는 같은 단추·메뉴가 탭 안에서도 그려지고 눌리는지,
// 껍데기가 끝낼 때(저장 → 확정 두 단계) 새 창 탭의 저장이 같은 두 단계로 가는지, 폰(`?mobile`)에서는 아무것도 안 걸리는지 본다. 진짜 창·권한(capability)은 여기서 못 본다 — 권한 목록은 host_check.mjs 가 화면 쪽과 대조하고, 창 자체는 윈도 실기.
// 사용: node tests/web/float_embedded_check.mjs <크롬 경로> <캡처 폴더>
import { launch, NOTICE } from "./harness.mjs";
import { sleep } from "./cdp.mjs";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/float_embedded_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }

const PRELUDE = "window.__ergo = { id: 'tab-hub', invoke() { return Promise.resolve(null); }, report(k, d) { (window.__reports ||= []).push([k, d]); } };";
const { A, base, check, results, close } = await launch(chrome, outDir, { prelude: PRELUDE, profilePrefix: "ergohub-floatemb-" });
const { send, ev, shot, size, click, clickText, texts, visible, waitFor, tabs, consoleErrors } = A;
const count = (name) => ev(`window.__calls.filter((c) => c === ${JSON.stringify(name)}).length`);
const clear = () => ev("window.__calls.length = 0");
const open = async (query = "") => { await send("Page.navigate", { url: base + query }); await waitFor("window.__calls && window.__calls.includes('app_started') || !!document.querySelector('.tabbar-more')", 8000); await sleep(500); };

/** 구역 하나 — 안에서 예외가 나도 다음 구역은 돈다(고치기 전에 구역마다 실패하는지 보려고) */
const sec = async (name, fn) => { try { await fn(); } catch (e) { check(`${name}: 시험 중 예외`, false, String((e && e.message) || e).slice(0, 200)); } };

try {
  await size(1360, 860);
  await open();
  check("탭 안(embedded) 화면으로 시작 — 머리 줄 없이 [⋯]", (await ev("document.documentElement.dataset.frame")) === "embedded" && (await visible(".tabbar-more")));

  // ───────── 1. 도구 모음 팝업의 [새 창]
  await sec('1', async () => {  await click(".pane.left .tabbar [data-opener]");
  check("도구 모음 팝업이 뜬다", await visible(".toolbox"));
  check("탭 안 팝업 제목 줄에 [새 창] 단추가 있다(R0748)", await visible('.toolbox button[aria-label="새 창"]'));
  check("탭 안 팝업에는 [맨 위에 고정]이 없다(창 틀은 껍데기 것)", !(await ev("!!document.querySelector('.toolbox button[aria-label=\"맨 위에 고정\"]')")));
  await shot("emb-01-toolbox-popup");
  await clear();
  await click('.toolbox button[aria-label="새 창"]');
  await sleep(200);
  check("[새 창] → 팝업 닫힘 + float_toolbox_open 한 번", !(await visible(".toolbox")) && (await count("float_toolbox_open")) === 1);
  check("[새 창]은 지금 칸(왼쪽)을 넘긴다", (await ev("window.__toolboxSide")) === "left");

  // 못 열면(주인이 아님·창 만들기 실패) 이유를 그대로 알린다
  await ev("window.__toolboxFail = '다른 창이 맡고 있어 지금은 새 창을 못 열어요'");
  await click(".pane.left .tabbar [data-opener]");
  await click('.toolbox button[aria-label="새 창"]'); await sleep(250);
  check("못 열면 오류 글에 이유가 있다", (await ev(NOTICE)).includes("다른 창이 맡고 있어 지금은 새 창을 못 열어요"), await ev(NOTICE));
  await ev("window.__toolboxFail = ''");
  });

  // ───────── 2. 탭 새 창 — 우클릭 [새 창으로 열기]
  await sec('2', async () => {  await click(".pane.left .tabbar [data-opener]"); await click(".toolbox .tool-it", 0);
  await sleep(200);
  await click(".pane.left .tab:nth-child(1)", 0, "right");
  check("탭 우클릭 메뉴에 [새 창으로 열기]", (await texts(".menu .mi")).includes("새 창으로 열기"), (await texts(".menu .mi")).join("|"));
  await clear();
  await clickText(".menu .mi", "새 창으로 열기");
  await waitFor("window.__calls.includes('float_tab_open')");
  await sleep(200);
  check("[새 창으로 열기] → float_tab_open 한 번(탭 안에서도 막히지 않음)", (await count("float_tab_open")) === 1);
  await click(".pane.left .tab:nth-child(1) .tx"); await sleep(200);
  check("본 칸에 '새 창에서 열려 있습니다' 자리표시", (await visible(".fl-place")) && (await texts(".fl-place p"))[0] === "이 탭은 새 창에서 열려 있습니다.");
  await clear();
  await click(".fl-place .btn");
  check("[그 창 앞으로] → float_tab_front", (await count("float_tab_front")) === 1);
  await ev("window.__emit('float:tab-closed', { id: window.__mock.handlers.ws_update_meta({ id: 'shortcuts', patch: {} }).ws.panes.left[0] })");
  await sleep(300);
  check("새 창이 닫히면 자리표시가 사라진다(float:tab-closed 를 탭 안에서도 듣는다)", !(await visible(".fl-place")));
  check("작업 공간이 바뀌어도 허브 탭은 이벤트를 내보내지 않는다(float:ws 는 Rust 가 낸다 — core:event:allow-emit 없음)", (await ev("window.__emitted.length")) === 0, await ev("JSON.stringify(window.__emitted)"));

  // 새 창을 못 열면 이유를 알리고 탭을 본 칸에 되돌린다
  await ev("window.__floatOpenFail = '다른 창이 맡고 있어 지금은 새 창을 못 열어요'");
  await click(".pane.left .tab:nth-child(1)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(400);
  check("못 열면 본문 그대로·이유를 알림", !(await visible(".fl-place")) && (await ev(NOTICE)).includes("다른 창이 맡고 있어 지금은 새 창을 못 열어요"), await ev(NOTICE));
  await ev("window.__floatOpenFail = ''");

  // 새 창에 있는 탭을 본 칸에서 닫으면 새 창도 닫는다
  await click(".pane.left .tab:nth-child(1)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(300);
  await clear();
  const id2 = await ev("import('/js/state.js').then((m) => m.S.view.ws.panes.left[0])");
  await click(".pane.left .tab:nth-child(1) .tc"); await sleep(300);
  check("새 창에 있는 탭을 닫으면 float_tab_forget", (await count("float_tab_forget")) === 1);
  check("저장이 되어 닫으면 '새 창에 있음' 표시도 지운다(메뉴가 [새 창으로 열기])", (await ev(`import('/js/float/main.js').then((m) => m.floatTabItems(${JSON.stringify(id2)}).map((x) => x.text).join())`)) === "새 창으로 열기");
  });

  // ───────── 3. 껍데기가 끝낼 때: 준비(저장만) → 확정(전부)
  await sec('3', async () => {  await clear();
  await ev("window.__flushArgs = []");
  await ev("window.__ergoQuit()"); await sleep(300);
  check("종료 준비(저장만) → float_flush_all(saveOnly=true)", JSON.stringify(await ev("window.__flushArgs")) === JSON.stringify([{ saveOnly: true, waitMs: 3500 }]), JSON.stringify(await ev("window.__flushArgs")));
  await ev("window.__flushArgs = []");
  await ev("window.__ergoQuitCommit()"); await sleep(300);
  check("종료 확정(전부) → float_flush_all(saveOnly=false)", JSON.stringify(await ev("window.__flushArgs")) === JSON.stringify([{ saveOnly: false, waitMs: 1500 }]), JSON.stringify(await ev("window.__flushArgs")));
  await ev("window.__flushFail = '새 창 1개가 저장을 마치지 못했습니다'");
  await ev("window.__reports = []");
  await ev("window.__ergoQuit()"); await sleep(300);
  check("새 창이 저장을 못 마치면 준비가 dirty 로 답한다(껍데기가 끝내지 않는다)", await ev("window.__reports.some(([k, d]) => k === 'quit_flush' && d.dirty === true && String(d.reason).includes('새 창'))"), JSON.stringify(await ev("window.__reports")));
  await ev("window.__flushFail = ''");
  await ev("document.querySelector('.dialog button')?.click()"); await sleep(300);   // dirty 알림 상자를 닫는다
  // 2회차 1: 새 창이 한계 안에 '답하지 않은' 것(timeout)은 저장 실패(dirty)와 달리 껍데기의 '답 없음'으로 — 두 번째 종료에서 끝낼 수 있게 `timeout:true` 를 싣는다
  await ev("window.__flushFail = { kind: 'timeout', message: '새 창 1개가 저장을 마치지 못했습니다' }");
  await ev("window.__reports = []");
  await ev("window.__ergoQuit()"); await sleep(300);
  check("새 창이 답하지 않으면(timeout) 준비가 {dirty, timeout:true} 로 답한다(껍데기가 Timeout 으로 보고 두 번째 종료에서 끝낸다)", await ev("window.__reports.some(([k, d]) => k === 'quit_flush' && d.dirty === true && d.timeout === true && String(d.reason).includes('새 창'))"), JSON.stringify(await ev("window.__reports")));
  check("답 없음은 저장 실패 상자를 띄우지 않는다(안내 한 줄만)", !(await visible(".dialog")), await ev(NOTICE));
  await ev("window.__flushFail = { kind: 'failed', message: '새 창 저장 실패 — 메모 — 디스크 가득' }");
  await ev("window.__reports = []");
  await ev("window.__ergoQuit()"); await sleep(300);
  check("새 창이 저장 못 한다고 답하면(failed) timeout 표시 없는 dirty — 껍데기가 끝내지 않는다", await ev("window.__reports.some(([k, d]) => k === 'quit_flush' && d.dirty === true && d.timeout === undefined && String(d.reason).includes('디스크 가득'))"), JSON.stringify(await ev("window.__reports")));
  await ev("window.__flushFail = ''");
  await ev("document.querySelector('.dialog button')?.click()"); await sleep(300);
  // 2회차 2: 종료 경로(준비·확정)만 짧은 한계 — 설정 가져오기·저장 위치·업데이트처럼 runExitHooks() 를 그냥 부르는 길은 넉넉히(8초)
  await ev("window.__flushArgs = []");
  await ev("import('/js/exit.js').then((m) => m.runExitHooks())"); await sleep(300);
  check("runExitHooks() 를 그냥 부르면(설정 가져오기 등) 새 창 저장 기다림이 8초 — 종료 확정의 1.5초가 아니다", JSON.stringify(await ev("window.__flushArgs")) === JSON.stringify([{ saveOnly: false, waitMs: 8000 }]), JSON.stringify(await ev("window.__flushArgs")));
  });

  // ───────── 4. 새 창에 있는 할 일 탭으로 오는 링크
  await sec('4', async () => {  await click(".pane.left .tabbar [data-opener]"); await clickText(".toolbox .tool-it", "할 일"); await sleep(400);
  const todoId = await ev("import('/js/state.js').then((m) => Object.keys(m.S.view.ws.instances).find((k) => m.S.view.ws.instances[k].tool === 'todo'))");
  check("할 일 탭을 열었다", !!todoId, String(todoId));
  await ev("window.__floatOpen = 'opened'");
  const tt = await ev(`(async () => { const tabs = [...document.querySelectorAll('.pane.left .tab')]; return tabs.map((t) => t.textContent.trim()); })()`);
  const todoTab = tt.findIndex((t) => t.includes("할 일")) + 1;
  await click(`.pane.left .tab:nth-child(${todoTab})`, 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(400);
  await ev("window.__emitted.length = 0");
  await ev("window.__ergoLink({ kind: 'task', id: 'T1' })"); await sleep(400);
  check("새 창에 있는 할 일 탭으로 온 할 일 링크 → 그 창에 편집을 맡김(float_task_edit → Rust 가 float:action edit_task)", await ev(`window.__rustEmitted.some((e) => e.name === 'float:action' && e.payload.action === 'edit_task' && e.payload.key === ${JSON.stringify(todoId)} && e.payload.id === 'T1')`), JSON.stringify(await ev("window.__rustEmitted")));
  check("그 부탁을 허브 탭이 이벤트로 내보내지 않는다", (await ev("window.__emitted.length")) === 0, await ev("JSON.stringify(window.__emitted)"));
  await ev("window.__ergoLink({ kind: 'meeting', id: 'M1' })"); await sleep(400);
  check("회의·일정·메모 링크는 새 창에서 열어 달라고 알림(실패 글 아님)", (await ev(NOTICE)).includes("새 창") && (await ev("import('/vendor/toast.js').then((m) => m.toastHistory().at(-1)?.level ?? '')")) === "warn", await ev(NOTICE));
  });

  // ───────── 5. 폰(탭 안 + mobile): 새 창 길이 아예 없다
  await sec('5', async () => {  await open("?mobile");
  await ev("window.__calls.length = 0");
  check("폰: initFloat 이 돌지 않는다(float_* 부름·float:ws 내보내기 없음)", (await ev("window.__calls.filter((c) => c.startsWith('float_') && c !== 'float_actions_take').length")) === 0 && !(await ev("(window.__emitted || []).some((e) => e.name === 'float:ws')")));

  });

  // ───────── 6. 결함 찾기 1회차 — 열기 전 확인(7)·닫기 저장 실패(3)·새로 읽은 뒤 복원(5)·찾기 전달(8)·기다림 한계(6)
  await sec('6', async () => {  await open();
  await click(".pane.left .tabbar [data-opener]"); await click(".toolbox .tool-it", 0); await sleep(200);
  // 7: 주인이 아니면 저장·마무리 훅이 돌기 전에 거절한다(옛 순서는 훅을 돌고 탭을 닫은 뒤 거절을 알려 탭을 되돌렸다)
  await ev("window.__hookRan = 0; import('/js/exit.js').then((m) => { window.__rmHook7 = m.addExitHook('shortcuts:probe7', '순서 확인', () => { window.__hookRan++; }); })");
  await ev("window.__canOpenFail = '허브 창은 ErgoHub 단독판이 맡고 있습니다 — 그쪽에서 여세요'");
  await clear();
  await click(".pane.left .tab:nth-child(1)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(400);
  check("주인이 아니면 저장·마무리 훅이 돌기 전에 거절(float_can_open → 훅 0번·float_tab_open 0번·자리표시 없음)", (await ev("window.__hookRan")) === 0 && (await count("float_tab_open")) === 0 && !(await visible(".fl-place")) && (await ev(NOTICE)).includes("그쪽에서 여세요"), `${await ev("window.__hookRan")} ${await ev(NOTICE)}`);
  await ev("window.__canOpenFail = ''; window.__rmHook7()");
  // 3: 새 창에 있는 탭을 본 칸에서 닫을 때 그 창이 저장하지 못하면 이유를 알린다(Rust 는 창을 닫지 않는다)
  await click(".pane.left .tab:nth-child(1)", 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(300);
  await ev("window.__forgetFail = '새 창 저장 실패 — 메모 — 디스크 가득'");
  await clear();
  const id6 = await ev("import('/js/state.js').then((m) => m.S.view.ws.panes.left[0])");
  await click(".pane.left .tab:nth-child(1) .tc"); await sleep(400);
  check("닫으려는 새 창이 저장하지 못하면 float_tab_forget 오류를 알린다(새 창은 닫지 않았다고)", (await count("float_tab_forget")) === 1 && (await ev(NOTICE)).includes("새 창은 닫지 않았습니다") && (await ev(NOTICE)).includes("디스크 가득"), await ev(NOTICE));
  // 2회차 3: 저장 실패로 Rust 가 창·추적을 그대로 두면 이쪽 '새 창에 있음' 표시도 남는다 — 같은 id 의 고아 창이 '새 창에 없음'으로 보이지 않게
  check("저장 실패로 새 창이 남으면 본 창도 그 탭을 '새 창에 있음'으로 둔다(메뉴가 [새 창 앞으로 가져오기])", (await ev(`import('/js/float/main.js').then((m) => m.floatTabItems(${JSON.stringify(id6)}).map((x) => x.text).join())`)) === "새 창 앞으로 가져오기");
  await ev("window.__forgetFail = ''");
  });

  await sec('7', async () => {  // 5: 허브 탭을 다시 읽으면 메모리의 '새 창에 있음' 이 비는데, 시작 때 Rust 의 열린 새 창 목록으로 다시 채워 같은 탭이 두 곳에 살지 않는다
  const firstId = "shortcuts";   // 모의 작업 공간이 처음부터 가진 탭
  await open("?floatlist=" + firstId);   // 모의 float_tab_list 가 이 탭을 '이미 새 창에 있음'으로 돌려준다(허브 탭을 다시 읽은 모습)
  const st = await ev(`import('/js/state.js').then((m) => ({ ids: m.S.view.ws.panes.left, active: m.S.view.ws.active.left }))`);
  check("새로 읽은 허브 탭: 새 창에 있던 탭이 본 칸에서 자리표시로 시작(본문이 두 곳에 살지 않음)", st.ids.includes(firstId) && await ev(`!!document.querySelector('.tool-host[data-id=${JSON.stringify(firstId)}] .fl-place') && !document.querySelector('.tool-host[data-id=${JSON.stringify(firstId)}] > :not(.fl-place)')`), JSON.stringify(st));
  await click(".pane.left .tab:nth-child(1)", 0, "right");
  check("새로 읽은 뒤에도 그 탭의 메뉴는 [새 창 앞으로 가져오기]", (await texts(".menu .mi")).includes("새 창 앞으로 가져오기") && !(await texts(".menu .mi")).includes("새 창으로 열기"), (await texts(".menu .mi")).join("|"));
  await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  await ev(`window.__emit('float:tab-closed', { id: ${JSON.stringify(firstId)} })`); await sleep(400);
  check("그 새 창이 닫히면 본문이 다시 만들어진다", !(await visible(".fl-place")) && (await ev(`!!document.querySelector('.tool-host[data-id=${JSON.stringify(firstId)}] > :not(.fl-place)')`)));
  });

  await sec('8', async () => {  // 8: 찾기 탭의 할 일 링크의 검색어(find)를 새 창에도 넘긴다
  await open();
  await click(".pane.left .tabbar [data-opener]"); await clickText(".toolbox .tool-it", "할 일"); await sleep(400);
  const todoId = await ev("import('/js/state.js').then((m) => Object.keys(m.S.view.ws.instances).find((k) => m.S.view.ws.instances[k].tool === 'todo'))");
  const tt = await ev(`(async () => { const tabs = [...document.querySelectorAll('.pane.left .tab')]; return tabs.map((t) => t.textContent.trim()); })()`);
  const todoTab = tt.findIndex((t) => t.includes("할 일")) + 1;
  await click(`.pane.left .tab:nth-child(${todoTab})`, 0, "right"); await clickText(".menu .mi", "새 창으로 열기"); await sleep(400);
  await ev("window.__rustEmitted.length = 0");
  await ev("window.__ergoLink({ kind: 'task', id: 'T9', find: '바이어스' })"); await sleep(400);
  check("찾기 탭의 할 일 링크 → 새 창에 검색어(find)도 넘긴다", await ev(`window.__rustEmitted.some((e) => e.payload.key === ${JSON.stringify(todoId)} && e.payload.id === 'T9' && e.payload.find === '바이어스')`), JSON.stringify(await ev("window.__rustEmitted")));
  });

  // 6: 새 창 저장 기다림이 껍데기가 정한 한계 안에 들어온다 — 준비 5초(탭 합쳐 한 번)·확정 탭마다 2초(shell/src/tray.rs). 넘으면 껍데기가 '응답 없음'으로 보아 저장 실패 알림이 아닌 다른 길로 간다
  await sec('9', async () => {
  const tray = readFileSync(fileURLToPath(new URL("../../../../shell/src/tray.rs", import.meta.url)), "utf8");
  const num = (name) => Number((tray.match(new RegExp(`pub const ${name}: u64 = (\\d[\\d_]*);`)) || [])[1]?.replace(/_/g, ""));
  const [prep, commit] = [num("FLUSH_WAIT_MAX_MS"), num("COMMIT_WAIT_MAX_MS")];
  const wait = await ev("import('/js/float/main.js').then((m) => m.FLUSH_WAIT_MS)");
  check(`새 창 저장 기다림 한계가 껍데기 한계 안에 든다(준비 ${wait.save}<${prep}ms · 확정 ${wait.commit}<${commit}ms)`, prep > 0 && commit > 0 && wait.save < prep && wait.commit < commit, JSON.stringify({ prep, commit, wait }));
  });

  // 2회차 4: 닫힘 알림을 먼저 달고 목록을 받는다 — 목록을 기다리는 사이 닫힌 새 창이 낡은 목록으로 되살아나 자리표시가 남지 않는다
  await sec('10', async () => {
  await send("Page.navigate", { url: base + "?floatlist=shortcuts&listgate=1" });
  await waitFor("typeof window.__releaseList === 'function'", 8000);
  await ev("window.__emit('float:tab-closed', { id: 'shortcuts' })");   // 목록 답이 오기 전에 그 창이 닫혔다
  await ev("window.__releaseList()");
  await waitFor("!!document.querySelector('.tabbar-more')", 8000); await sleep(500);
  check("목록을 기다리는 사이 닫힌 창은 되살아나지 않는다(본 칸에 자리표시 없음·본문이 있음)", !(await visible(".fl-place")) && (await ev("!!document.querySelector('.tool-host[data-id=\"shortcuts\"] > :not(.fl-place)')")));
  });

  const errs = consoleErrors.filter((e) => !String(e).includes("다른 창이 맡고 있어 지금은 새 창을 못 열어요"));   // 시험이 일부러 던진 거절 글(화면이 console.error 로도 남긴다)은 뺀다
  check("콘솔 오류 없음(시험이 던진 거절 글 제외)", errs.length === 0, errs.join(" | ").slice(0, 300));
} catch (e) {
  check("시험 중 예외", false, e && e.stack || e);
}
const { pass, fail } = results();
console.log(`\n${pass} 통과, ${fail} 실패`);
close();
process.exit(fail ? 1 : 0);
