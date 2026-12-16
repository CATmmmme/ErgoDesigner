// 껍데기 종료·업데이트 신호와 할 일 화면(ergo-shell 결함 찾기 2회차 지적 2·3) — 헤드리스 크롬 + 규칙 서버(todo_serve).
//  ① 준비 단계(`runSaveHooks`)는 쓰던 메모를 저장하되 글 칸을 닫지 않는다. 마무리(`runExitHooks`)가 닫는다.
//  ② 회의 입력이 저장되는 중에 저장 훅이 한 번 더 불려도(겹친 종료 신호) 두 번째가 '이미 비었다' 며 앞질러 답하지 않는다.
// 사용: node tests/web/shellquit_todo_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/shellquit_todo_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const PREP = process.env.QUIT_PREP_FN || "runSaveHooks";   // 기준(고치기 전) 코드에는 runSaveHooks 가 없어 runExitHooks 로 같은 시험을 돌려 실패를 본다
const { rpc, route, stop } = startTodoServe(serveBin, "drawbom-quit-data-");
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-quit-ui-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`) });
const { send, ev, click, clickText, waitFor, visible, mouse, consoleErrors } = A;
const settle = (ms = 350) => sleep(ms);
const typeText = async (t) => { await send("Input.insertText", { text: t }); await sleep(100); };
const q = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const rectOf = (sel) => ev(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.getBoundingClientRect().width > 0); if (!e) return null; const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, w: r.width, h: r.height }; })()`);
try {
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click(".head button[data-opener]");
  await click(".toolbox [data-tool=todo]");   // 할 일 관리
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000);
  await sleep(300);
  const hooks = (name) => ev(`import('/js/exit.js').then((m) => m.${name}().then((f) => JSON.stringify(f)))`, true);

  // ① 메모: 새 카드에 글을 쓰는 중(저장은 0.8초 미룸)
  await clickText(".td-pages .btn", "메모"); await settle(500);
  const nv = await rectOf(".td-memo .td-nv");
  const px = nv.l + nv.w - 260, py = nv.t + 120;
  await mouse("mouseMoved", px, py); await mouse("mousePressed", px, py, "left", 1); await mouse("mouseReleased", px, py, "left", 1); await sleep(80);
  await mouse("mousePressed", px, py, "left", 2); await mouse("mouseReleased", px, py, "left", 2); await settle(500);
  check("메모: 빈 곳 두 번 클릭 → 글 칸이 열림", await visible(".td-memo .td-note-ta"));
  await typeText("종료 신호 시험 글");
  // (단독판 전용 '새 창' 훅은 모의에 `float_flush_all` 이 없어 실패한다 — 탭 안에는 없는 훅이라 뺀다)
  const failedPrep = await ev(`import('/js/exit.js').then((m) => m.${PREP}()).then((f) => JSON.stringify(f.filter((x) => !x.startsWith("새 창"))))`);
  check(`준비(${PREP}): 저장 실패 없음`, failedPrep === "[]", failedPrep);
  check("준비: 쓰던 글이 바로(미룬 저장을 기다리지 않고) 저장됨", (await rpc("memo_list", {})).items.some((n) => n.body === "종료 신호 시험 글"));
  check("준비: 글 칸이 닫히지 않음(다른 탭 때문에 종료가 접혀도 쓰던 칸 그대로)", await visible(".td-memo .td-note-ta"));
  await ev(`import('/js/exit.js').then((m) => m.runExitHooks())`);
  await settle(400);
  check("확정(runExitHooks): 글 칸 닫힘", !(await visible(".td-memo .td-note-ta")));

  // ② 회의: 제목을 쓰고(저장 0.8초 미룸) 저장이 도는 동안 저장 훅이 겹쳐 불린다
  await clickText(".td-pages .btn", "회의"); await settle(500);
  await clickText(".td-meet .btn", "+ 새 회의"); await settle(600);
  await typeText("겹침 시험 회의");
  await ev(`(() => { const M = window.__mock, o = M.handlers.todo_call; window.__ms = []; M.handlers.todo_call = async (a) => { if (a.name === 'meeting_save') { window.__ms.push(Date.now()); await new Promise((r) => setTimeout(r, 500)); } return o(a); }; })()`);
  const t = await ev(`(async () => { const m = await import('/js/exit.js'); const t0 = Date.now(); const a = m.${PREP}().then(() => Date.now() - t0); await new Promise((r) => setTimeout(r, 60)); const b = m.${PREP}().then(() => Date.now() - t0); return JSON.stringify(await Promise.all([a, b])); })()`);
  const [ta, tb] = JSON.parse(t);
  const saves = await ev("window.__ms.length");
  check("겹친 저장 훅: 저장은 한 번만 간다", saves === 1, `meeting_save ${saves}회`);
  check("겹친 저장 훅: 첫 호출은 저장이 끝난 뒤(≥450ms)에 답", ta >= 450, `${ta}ms`);
  check("겹친 저장 훅: 두 번째도 진행 중인 저장이 끝난 뒤(≥450ms)에 답 — 앞질러 '저장됨' 으로 답하지 않음", tb >= 450, `${tb}ms`);
  check("콘솔 오류·잡히지 않은 예외 없음", consoleErrors.length === 0, consoleErrors.join(" | "));
} finally {
  const { pass, fail } = results();
  console.log(`\n${pass} 통과, ${fail} 실패`);
  try { await send("Browser.close"); } catch { /* 이미 닫힘 */ }
  await sleep(300);
  close();
  try { stop(); } catch { /* 이미 닫힘 */ }
  process.exit(fail ? 1 : 0);
}
