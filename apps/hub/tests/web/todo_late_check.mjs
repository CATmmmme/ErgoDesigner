// 할 일 관리 [지난 것] 화면 시험 — 날짜 지난 것만 보기·모두 완료·되돌리기를 실제 마우스 입력으로 보고, 켜고 끌 때 머리 줄과 칸의 자리가 그대로인지 잰다.
// 무엇이 지난 것인지는 Rust(crates/core/tests/todo_late.rs)가 본다. 값은 모두 지어낸 것.
// 사용: node tests/web/todo_late_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch, NOTICE } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/todo_late_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const { rpc, route, stop } = startTodoServe(serveBin);
const cols = (await rpc("state")).board.columns.map((c) => c.id);   // 오늘 = 2026-11-18(todo_serve.mjs)
const id = {};
for (const [title, col, due, label] of [["지난달 정산", 0, "2026-10-30", "green"], ["어제 전화", 1, "2026-11-17", ""], ["오늘 청소", 0, "2026-11-18", ""], ["벌써 한 일", 0, "2026-11-10", ""]]) {
  id[title] = (await rpc("save_form", { form: { title, cid: cols[col], priority: "normal", start: "", due, note: "", label } })).saved_id;
}
await rpc("toggle_done", { tid: id["벌써 한 일"] });

const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-todo-late-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "tags", "todo"].map((k) => `mock_${k}.js`) });
const { send, ev, shot, size, click, clickText, waitFor, visible, consoleErrors } = A;
const T = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);
const settle = (ms = 500) => sleep(ms);
const colOf = async (t) => (await rpc("task_get", { tid: id[t] })).task.column;
const LATE = ".td-filter [data-late]", acts = () => T(".td-late-act"), openMenu = async () => { if (!(await visible(".t-todo .pop"))) { await click(".t-todo .pop-btn"); await settle(200); } };
/** 머리 줄 높이와 본문·칸 안쪽 목록이 시작하는 자리 */
const place = () => ev(`['.td-head', '.td-body', '.td-pane[data-pane=day] .td-day-rows', '.td-cal-box .td-weeks'].map((s) => { const e = document.querySelector(s); const r = e && e.getBoundingClientRect(); return r && r.height ? Math.round(r.top) + ':' + (s === '.td-head' ? Math.round(r.height) : '') : ''; }).join(' ')`);

try {
  await size(1360, 860);
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await settle();
  await openMenu();
  const p0 = await place();
  check("처음: [지난 것 2] 가 꺼져 있고 [모두 완료]·[되돌리기]는 없음", (await T(LATE)).join() === "지난 것 2" && !(await ev(`document.querySelector('${LATE}').classList.contains('on')`)) && !(await acts()).length, (await T(".td-filter .btn")).join("|"));

  // ── 칸반 ──
  await click(LATE); await settle();
  check("칸반: 지난 것만 — 오늘 마감·완료한 것은 빠짐", (await T(".td-card-title")).sort().join() === "어제 전화,지난달 정산", (await T(".td-card-title")).join());
  check("칸반: 메뉴 줄의 [지난 것] 이 켜져 보임", (await T(".td-head .td-chip.on")).join() === "지난 것 2", (await T(".td-head .td-chip.on")).join());
  await shot("l01-kanban-late");
  await clickText(".td-late-act", "모두 완료"); await settle(700);
  check("모두 완료: 둘 다 완료칸으로, 단추는 [되돌리기]로", (await colOf("지난달 정산")) === cols.at(-1) && (await colOf("어제 전화")) === cols.at(-1) && (await acts()).join() === "되돌리기" && (await T(LATE)).join() === "지난 것 0", (await acts()).join());
  check("모두 완료: 상태 줄에 건수", (await ev(NOTICE)).includes("지난 할 일 2건 완료"), await ev(NOTICE));

  // ── 되돌리기: 사이에 다른 일을 고쳐도 한꺼번에 완료한 것만 돌아온다 ──
  await click(".td-filter .td-chip"); await settle();
  check("[전체] 를 누르면 지난 것만 보기도 풀림", (await T(".td-card-title")).includes("오늘 청소") && !(await acts()).length);
  await ev("[...document.querySelectorAll('.td-card')].find((c) => c.textContent.includes('오늘 청소')).querySelector('.td-chk').click()"); await settle(700);
  await openMenu(); await click(LATE); await settle();
  await clickText(".td-late-act", "되돌리기"); await settle(700);
  check("되돌리기: 둘은 원래 칸, 그 뒤에 완료한 것과 벌써 완료였던 것은 그대로", (await colOf("지난달 정산")) === cols[0] && (await colOf("어제 전화")) === cols[1] && (await colOf("오늘 청소")) === cols.at(-1) && (await colOf("벌써 한 일")) === cols.at(-1));
  check("되돌리기: 다시 [모두 완료]", (await acts()).join() === "모두 완료" && (await T(LATE)).join() === "지난 것 2", (await acts()).join());
  check("칸반: 켜고 꺼도 머리 줄·본문 자리 그대로", (await place()) === p0, `${p0} → ${await place()}`);

  // ── 달력 ──
  await click(LATE); await settle();
  await clickText(".td-pages .btn", "달력"); await settle(900); await openMenu();
  const c0 = await place();
  await click(LATE); await settle(700);
  check("달력: 그날 목록 칸이 지난 것 전부를 오래된 것부터(다른 달 것도)", (await T(".td-dayrow .td-dr-title")).join() === "지난달 정산,어제 전화" && (await T(".td-day-lab")).join() === "날짜 지난 것", (await T(".td-dayrow .td-dr-title")).join());
  check("달력: 막대도 지난 것만", (await T(".td-bar")).every((t) => /지난달|어제/.test(t)) && (await T(".td-bar")).length >= 1, (await T(".td-bar")).join());
  check("달력: 켜고 꺼도 머리 줄·격자·목록 자리 그대로", (await place()) === c0, `${c0} → ${await place()}`);
  await shot("l02-calendar-late");
  await clickText(".td-late-act", "모두 완료"); await settle(700);
  check("달력: 모두 완료 → 목록 빔", !(await T(".td-dayrow")).length && (await T(".td-daybox .faint")).join().includes("날짜 지난 할 일이 없습니다"));
  await ev("document.activeElement?.blur()");
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "z", code: "KeyZ", modifiers: 2, windowsVirtualKeyCode: 90 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: "z", code: "KeyZ", modifiers: 2 }); await settle(700);
  check("Ctrl+Z 로 되돌려도 같고 [되돌리기] 는 사라짐", (await T(".td-dayrow .td-dr-title")).length === 2 && (await acts()).join() === "모두 완료", (await acts()).join());

  // ── 일정에는 마감이 없다 — 자리를 지키려고 흐리게만 남는다 ──
  await clickText(".td-pages .btn", "일정"); await settle(); await openMenu();
  check("일정 페이지: [지난 것] 은 흐리게 눌리지 않고 켜져 보이지 않음", await ev(`(() => { const b = [...document.querySelectorAll('${LATE}, .td-late-act')]; return b.length > 0 && b.every((e) => e.disabled && !e.classList.contains('on')); })()`));
  check("콘솔 오류·잡히지 않은 예외 없음", consoleErrors.length === 0, consoleErrors.join(" | "));
} catch (e) { check("시험이 끝까지 돎", false, String(e));   // 아래 process.exit 가 예외를 가리지 않게
} finally {
  const { pass, fail } = results();
  console.log(`\n${pass} 통과, ${fail} 실패`);
  try { await send("Browser.close"); } catch { /* 이미 닫힘 */ }
  await sleep(300);
  close();
  try { stop(); } catch { /* 이미 닫힘 */ }
  process.exit(fail ? 1 : 0);
}
