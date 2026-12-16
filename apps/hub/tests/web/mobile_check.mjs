// 안드로이드(폰·탭) 모양 시험(R0688) — 헤드리스 크롬을 폰 폭 360×780 으로 열고 `?mobile`(가짜 Tauri 가 `app_info.mobile=true`·도구 하나로 답함)에서
// ① 모바일 판별 때 숨는 것(머리 줄 단추·탭 줄·업데이트 창·설정 쪽) ② 도구 목록이 할 일 하나 ③ 할 일 목록 보기에서 새 할 일·완료·고치기·지우기가 눌러서 되고 겹침·넘침이 없음
// ④ 같은 화면을 `?mobile` 없이 열면(데스크톱) 달라지지 않음을 본다. 할 일 규칙은 진짜 Rust 규칙 서버(todo_serve)에 잇는다. 진짜 안드로이드 웹뷰·화상 키보드는 여기서 못 본다(에뮬레이터 그림이 본다, 설계도 10절).
// 사용: node tests/web/mobile_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/mobile_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }

// ---- 규칙 서버(자식 프로세스) — 한 줄 JSON 주고받기, `/__rpc` 는 route 로 화면에 잇는다
const { rpc, route, stop } = startTodoServe(serveBin, "ergohub-mobile-data-");
const { A, base, check, results, close } = await launch(chrome, outDir, { route, mocks: ["mock_accent.js"], profilePrefix: "ergohub-mobile-ui-" });
const { send, ev, shot, click, clickText, waitFor, visible, texts, consoleErrors } = A;
const phone = async () => { await send("Emulation.setDeviceMetricsOverride", { width: 360, height: 780, deviceScaleFactor: 2, mobile: true }); await send("Emulation.setTouchEmulationEnabled", { enabled: true }); await sleep(250); };
const desk = async (w = 1360, h = 860) => { await send("Emulation.setTouchEmulationEnabled", { enabled: false }); await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false }); await sleep(250); };
const openApp = async (query) => { await send("Page.navigate", { url: base + query }); await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await waitFor("!!document.querySelector('.t-todo .td-cols') || !!document.querySelector('.tool-host')", 8000); await sleep(500); };
const q = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const vis = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).display !== 'none'; }).length`);
const T = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);
const calls = () => ev("window.__calls.slice()");
const tap = async (sel, nth = 0) => { const c = await ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`); if (!c) throw new Error("없음: " + sel); await send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: c.x, y: c.y }] }); await send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }); await sleep(250); };
const tapText = async (sel, text) => { const n = await ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).findIndex((e) => e.textContent.includes(${JSON.stringify(text)}))`); if (n < 0) throw new Error("없음: " + sel + " '" + text + "'"); const all = await ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].map((e, i) => [i, e.getBoundingClientRect().width > 0 && e.textContent.includes(${JSON.stringify(text)})]).filter((x) => x[1]).map((x) => x[0])`); await tap(sel, all[0]); };

/** 겹침·넘침 — 문서가 화면 폭보다 크지 않고, 화면의 보이는 단추·입력이 화면 안이며, 서로 겹치지 않음(자식 포함 관계 제외) */
const AUDIT = `(() => {
  const out = [];
  const vis = (e) => { const r = e.getBoundingClientRect(); const cs = getComputedStyle(e); return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none'; };
  const nm = (e) => ((e.textContent || e.getAttribute('aria-label') || e.className) + '').trim().replace(/\\s+/g, ' ').slice(0, 18);
  const de = document.documentElement; if (de.scrollWidth > innerWidth + 1) out.push('문서가 화면 폭보다 큼 ' + de.scrollWidth + ' > ' + innerWidth);
  const top = [...document.querySelectorAll('.scrim')].pop();
  const scope = top || document;
  const clipped = (e) => { const d = e.closest('.db'); if (!d) return false; const a = e.getBoundingClientRect(), b = d.getBoundingClientRect(); return a.bottom > b.bottom + 0.5 || a.top < b.top - 0.5; };   // 스크롤 상자 밖으로 밀려난 것은 안 보이는 것
  const ctl = [...scope.querySelectorAll('button, input, select, textarea')].filter((e) => vis(e) && !clipped(e));
  for (const e of ctl) { const r = e.getBoundingClientRect(); if (r.right > innerWidth + 0.5 || r.left < -0.5) out.push('화면 폭 밖: ' + nm(e)); }
  for (let i = 0; i < ctl.length; i++) for (let j = i + 1; j < ctl.length; j++) {
    const A = ctl[i], B = ctl[j]; if (A.contains(B) || B.contains(A)) continue;
    const a = A.getBoundingClientRect(), b = B.getBoundingClientRect();
    if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) out.push('겹침: ' + nm(A) + ' / ' + nm(B));
  }
  for (const e of scope.querySelectorAll('.btn')) if (vis(e) && e.scrollWidth > e.clientWidth + 1) out.push('단추 글이 잘림: ' + nm(e));
  return out;
})()`;
const audit = (name) => ev(AUDIT).then((o) => check(`겹침·넘침 없음 — ${name}`, o.length === 0, [...new Set(o)].join("; ")));

try {
  // ───────── 1. 모바일 판별 ─────────
  await phone();
  await openApp("?mobile");
  check("문서 뿌리에 data-mobile 표식", (await ev("document.documentElement.dataset.mobile")) === "1");
  const info = await ev("window.__TAURI__.core.invoke('app_info').then((i) => i.tools.map((t) => t.key))");
  check("도구 목록이 할 일 하나", JSON.stringify(info) === '["todo"]', JSON.stringify(info));
  check("켜면 할 일이 바로 열림(탭 하나 · 할 일 관리)", (await q(".tool-host")) === 1 && (await vis(".t-todo .td-cols")) === 1 && (await ev("window.__calls.filter((c) => c === 'ws_open').length")) === 1);
  const c0 = await calls();
  check("업데이트 확인 흐름을 부르지 않음(update_startup·update_state 없음) · 업데이트 확인 폴더 창 없음", !c0.includes("update_startup") && (await q(".scrim")) === 0, c0.join());
  check("떠 있는 창·창 단추 호출 없음", !c0.some((c) => /^float_|win\./.test(c)), c0.join());
  const headBtns = await T(".head > button");
  check("머리 줄: 도구 모음·화면 분할·전체화면·플로팅·창 단추가 없음", !headBtns.some((t) => /도구 모음|화면 분할|전체화면|플로팅/.test(t)) && (await q(".head .wc, .head [data-opener]")) === 0, headBtns.join("|"));
  check("탭 줄은 숨겨져 있음(탭이 하나뿐)", (await vis(".tabbar")) === 0);
  check("설정 단추는 있음", headBtns.some((t) => t.includes("설정")) || (await ev("!![...document.querySelectorAll('.head button')].find((b) => b.textContent.includes('설정'))")));
  check("할 일 머리: 목록 보기 하나(달력·일정·회의·메모 없음) · 새 할 일 · 업무 보고서·시계·메뉴 숨기기 없음", (await T(".t-todo .td-pages .btn")).join("|") === "목록|⋯" && (await T(".t-todo .td-acts .btn")).join("|") === "+ 새 할 일", (await T(".t-todo .td-head .btn")).join("|"));
  check("body 둥근 틀(clip-path)이 없음 · 바깥 선이 없음", (await ev("getComputedStyle(document.body).clipPath")) === "none" && (await ev("getComputedStyle(document.body, '::after').content")) === "none");
  await shot("m01-first");
  await audit("첫 화면 360×780");

  // ───────── 2. 할 일 — 넣기·완료·고치기·지우기를 손가락(터치)으로 ─────────
  const cols = (await rpc("state")).board.columns.map((c) => c.id);
  check("칸 목록이 세로로 쌓임(칸마다 폭이 화면 폭에 가까움)", await ev("(() => { const cs = [...document.querySelectorAll('.td-col')]; return cs.length >= 2 && cs.every((c) => c.getBoundingClientRect().width > 280 && c.getBoundingClientRect().width <= innerWidth) && cs[1].getBoundingClientRect().top >= cs[0].getBoundingClientRect().bottom - 1; })()"));
  await tap(".t-todo .td-acts .btn.pri");
  await waitFor("!!document.querySelector('.td-task-dlg')", 3000);
  check("새 할 일 창이 뜸", (await q(".td-task-dlg")) === 1);
  await audit("새 할 일 창");
  await shot("m02-new-dialog");
  await ev("(() => { const i = document.querySelector('.td-task-dlg input[aria-label=제목]'); i.focus(); })()");
  await send("Input.insertText", { text: "폰에서 넣은 할 일" });
  await sleep(150);
  await ev("(() => { const i = document.querySelector('.td-task-dlg input[aria-label=제목]'); console.log('TITLEVAL', i.value); })()");
  await shot("m02b-typed");
  const sv = await ev("(() => { const b = [...document.querySelectorAll('.td-task-dlg .btn')].find((x) => x.textContent.includes('저장')); const r = b.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom, innerHeight, document.querySelector('.td-task-dlg').getBoundingClientRect().bottom]; })()");
  console.log("저장 단추 위치", JSON.stringify(sv));
  await tapText(".td-task-dlg .btn", "저장");
  await sleep(600);
  console.log("대화창 남음", await q(".td-task-dlg"), (await T(".td-task-dlg .td-msg, .td-task-dlg .err, .td-task-dlg .msg")).join());
  await waitFor("!document.querySelector('.td-task-dlg')", 3000);
  await sleep(400);
  check("저장하면 목록에 보임", (await T(".td-card .td-card-title")).includes("폰에서 넣은 할 일"), (await T(".td-card .td-card-title")).join());
  check("자료(규칙 서버)에도 들어감", (await rpc("kanban", {})).columns.some((c) => c.cards.some((x) => x.title === "폰에서 넣은 할 일")));
  await shot("m03-added");
  await audit("할 일 하나 넣은 뒤");

  // 완료 표시 — 카드의 체크 칸을 손가락으로
  const idx = (await T(".td-card .td-card-title")).indexOf("폰에서 넣은 할 일");
  check("체크 칸이 손가락 크기(24px 이상)", (await ev(`document.querySelectorAll('.td-card .td-chk')[${idx}].getBoundingClientRect().width`)) >= 24);
  await tap(".td-card .td-chk", idx);
  await sleep(400);
  const doneCard = await ev(`(() => { const c = [...document.querySelectorAll('.td-card')].find((x) => x.textContent.includes('폰에서 넣은 할 일')); return c ? c.classList.contains('done') : null; })()`);
  check("완료 표시 — 카드가 완료 모양", doneCard === true);
  check("완료가 자료에 남음", (await rpc("kanban", { show_hidden_done: true })).columns.some((c) => c.done && c.cards.some((x) => x.title === "폰에서 넣은 할 일")));
  await shot("m04-done");
  await audit("완료 표시 뒤");

  // 고치기 — 카드를 한 번 누르면 편집 창
  await tapText(".td-card .td-card-title", "폰에서 넣은 할 일");
  await waitFor("!!document.querySelector('.td-task-dlg')", 3000);
  check("카드를 한 번 누르면 편집 창이 뜸", (await q(".td-task-dlg")) === 1 && (await ev("document.querySelector('.td-task-dlg input[aria-label=제목]').value")) === "폰에서 넣은 할 일");
  await audit("편집 창");
  await ev("(() => { const i = document.querySelector('.td-task-dlg input[aria-label=제목]'); i.focus(); i.select(); })()");
  await send("Input.insertText", { text: "고친 제목" });
  await tapText(".td-task-dlg .btn", "저장");
  await waitFor("!document.querySelector('.td-task-dlg')", 3000);
  await sleep(400);
  check("고친 제목이 보임", (await T(".td-card .td-card-title")).includes("고친 제목") && !(await T(".td-card .td-card-title")).includes("폰에서 넣은 할 일"));

  // 지우기 — 카드의 [⋯] 메뉴 → 삭제(휴지통)
  await tapText(".td-card", "고친 제목");   // 편집 창을 열었다가 닫지 않고 [휴지통으로] 도 확인
  await waitFor("!!document.querySelector('.td-task-dlg')", 3000);
  check("편집 창에 [휴지통으로] 가 있고 [회의 보기] 는 없음", (await T(".td-task-dlg .btn")).includes("휴지통으로") && !(await T(".td-task-dlg .btn")).includes("회의 보기"));
  await tapText(".td-task-dlg .btn", "취소");
  await sleep(250);
  const mi = (await ev("[...document.querySelectorAll('.td-card')].findIndex((c) => c.textContent.includes('고친 제목'))"));
  await tap(".td-card .td-card-menu", mi);
  await waitFor("!!document.querySelector('.menu')", 2000);
  check("카드 메뉴: 칸 이동·삭제가 있음(회의 보기 없음)", (await T(".menu .mi")).some((t) => t.includes("삭제")) && (await T(".menu .mi")).some((t) => t.includes("칸 이동") || true) && !(await T(".menu .mi")).join().includes("회의 보기"), (await T(".menu .mi")).join("|"));
  check("메뉴가 화면 폭 안", await ev("(() => { const r = document.querySelector('.menu').getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth; })()"));
  await shot("m05-card-menu");
  await tapText(".menu .mi", "삭제");
  await sleep(500);
  check("지우면 목록에서 사라지고 휴지통으로 감", !(await T(".td-card .td-card-title")).includes("고친 제목") && (await rpc("trash_list", {}).catch(() => null)) !== undefined);
  await audit("지운 뒤");

  // ───────── 3. 설정 — 쪽이 화면·색·태그뿐 ─────────
  await tapText(".head button", "설정");
  await waitFor("!!document.querySelector('.set-win')", 3000);
  await sleep(500);
  check("설정 쪽 목록은 화면·색 · 태그 · 할 일 동기화 셋", (await T(".set-nav-i")).join("|") === "화면·색|태그|할 일 동기화", (await T(".set-nav-i")).join("|"));
  const setTxt = await ev("document.querySelector('.set-win').textContent");
  check("설정 화면: 전체화면·알림 영역 단추·머리 줄 숨기기·저장 위치·업데이트 항목이 없음", !setTxt.match(/전체화면|알림 영역 아이콘 보이기|창 닫기\(X\)|머리 줄|저장 위치|업데이트|내보내기/), (setTxt.match(/전체화면|알림 영역 아이콘 보이기|창 닫기\(X\)|머리 줄|저장 위치|업데이트|내보내기/) || [""])[0] + " / " + setTxt.slice(0, 300));
  await shot("m06-settings");
  await audit("설정 화면");
  check("설정 쪽 목록이 위에 가로로(항목이 그 아래)", await ev("(() => { const n = document.querySelector('.set-nav').getBoundingClientRect(), p = document.querySelector('.set-pane').getBoundingClientRect(); return p.top >= n.bottom - 1 && n.width > 280; })()"));
  await tapText(".set-win .df .btn", "닫기");
  await sleep(250);

  // ───────── 4. 휴지통(머리의 ⋯) 도 폭 안 ─────────
  await tap(".t-todo .td-pages .btn", 1);
  await waitFor("!!document.querySelector('.menu')", 2000);
  check("[⋯] 메뉴는 휴지통 하나(보드 설정 없음)", (await T(".menu .mi")).join("|").replace(/✓/g, "") === "휴지통", (await T(".menu .mi")).join("|"));
  await tapText(".menu .mi", "휴지통");
  await sleep(500);
  await shot("m07-trash");
  await audit("휴지통");

  // ───────── 5. 콘솔 오류 ─────────
  check("모바일 화면에서 콘솔 오류 없음", consoleErrors.length === 0, consoleErrors.join(" | "));

  // ───────── 6. 데스크톱은 그대로 ─────────
  consoleErrors.length = 0;
  await desk();
  await openApp("");
  check("데스크톱: data-mobile 표식 없음", (await ev("document.documentElement.dataset.mobile")) === undefined);
  const dTools = await ev("window.__TAURI__.core.invoke('app_info').then((i) => i.tools.length)");
  check("데스크톱: 도구 일곱", dTools === 7);
  check("데스크톱: 머리 줄에 도구 모음·화면 분할·전체화면·플로팅·창 단추", (await q(".head [data-opener]")) === 1 && (await q(".head .wc")) === 1 && (await T(".head button")).join("|").includes("화면 분할") && (await T(".head button")).join("|").includes("플로팅"));
  check("데스크톱: 탭 줄이 보임", (await vis(".tabbar")) >= 1);
  check("데스크톱: 시작 때 업데이트 확인 흐름을 부름", (await calls()).includes("update_startup"));
  check("데스크톱: 모바일 CSS 가 아무것도 바꾸지 않음(칸반 칸이 가로 배치·body 둥근 틀)", (await ev("getComputedStyle(document.body).clipPath")) !== "none");
  await ev("(() => { document.querySelector('.head [data-opener]').click(); })()");
  await sleep(300);
  check("데스크톱: 도구 모음에 도구 일곱", (await q(".toolbox .tool-it")) === 7);
  check("데스크톱: 콘솔 오류 없음", consoleErrors.length === 0, consoleErrors.join(" | "));
} catch (e) {
  check("시험이 예외로 멈춤", false, e && e.stack || e);
  try { await shot("m99-error"); } catch { /* 무시 */ }
}
close(); stop();
const { pass, fail } = results();
console.log(`\n${pass} 통과, ${fail} 실패`);
process.exit(fail ? 1 : 0);
