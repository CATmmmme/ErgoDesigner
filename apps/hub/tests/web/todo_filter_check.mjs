// 할 일 관리 태그 필터 화면 시험 — 새 필터 만들기(창 안에서 새 태그까지)·칩으로 거르기·거른 채 새 할 일/일정·편집·지우기를 실제 마우스 입력으로 본다.
// 거르기 규칙은 Rust(crates/core/tests/todo_filter.rs)가, 여기는 화면이 필터를 저장하고 규칙에 넘기는지 본다. 값은 모두 지어낸 것.
// 사용: node tests/web/todo_filter_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch, NOTICE } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/todo_filter_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const { rpc, route, stop } = startTodoServe(serveBin);
const st = await rpc("state");
const cols = st.board.columns.map((c) => c.id), today = st.today;
const task = async (title, label, due = "") => { const r = await rpc("save_form", { form: { title, cid: cols[0], priority: "normal", start: "", due, note: "", label } }); if (!r.ok) throw new Error(JSON.stringify(r)); return r.saved_id; };
await task("화분 물주기", "red", today);           // 이름 없는 색으로만 쓰던 항목
await task("자료 정리", "", today);
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-todo-filter-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "tags", "todo"].map((k) => `mock_${k}.js`) });
const { send, ev, shot, size, clickAt, click, clickText, waitFor, visible, consoleErrors } = A;
const T = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);
const settle = (ms = 400) => sleep(ms);
const J = JSON.stringify;
const setVal = (sel, v) => ev(`(() => { const l = document.querySelectorAll(${J(sel)}); const i = l[l.length - 1]; i.value = ${J(v)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
const cards = () => T(".td-card .td-card-title");
const chips = () => ev("[...document.querySelectorAll('.td-filter .td-chip:not([data-late])')].map((e) => e.textContent.trim())");   // 뜨는 메뉴가 닫혀 있어도 읽는다
const onChip = () => ev("[...document.querySelectorAll('.td-filter .td-chip.on:not([data-late])')].map((e) => e.textContent.trim()).join()");
const conf = () => ev(`window.__TAURI__ ? window.__TAURI__.core.invoke('settings_get', { section: 'todo' }) : null`);
const status = () => ev(NOTICE);
/** 새 태그 창에 이름을 적고 만들기 */
const newTag = async (name) => { await clickText(".td-form .btn", "+ 새 태그"); await settle(); await setVal(".scrim:last-of-type input[aria-label='태그 이름']", name); await clickText(".dialog .btn", "만들기"); await settle(600); };

try {
  await size(1360, 860);
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await settle();
  await ev("window.__tg.use({ red: { todo: 1 } })");   // 모의 태그 명령은 규칙 서버 자료를 모르므로 빨강이 쓰이고 있음을 따로 알려 준다
  await click(".t-todo .pop-btn"); await settle(200);
  check("처음: 필터 줄에 [전체]만 켜져 있음", J(await chips()) === J(["전체"]) && (await onChip()) === "전체", J(await chips()));

  // ── 새 필터: 창 안에서 새 태그를 만들어 바로 저장 ──
  await clickText(".td-filter .btn", "+ 필터"); await settle();
  await clickText(".td-filter-dlg .btn", "저장"); await settle(200);
  check("새 필터: 태그를 안 고르면 저장하지 않고 알림", (await visible(".td-filter-dlg")) && (await T(".td-filter-dlg .td-err")).join().includes("하나 이상"));
  await newTag("개인");
  check("새 필터: 만든 태그가 켜진 채로 목록에 들어감", (await T(".td-filter-dlg .td-chip.on")).join() === "개인", J(await T(".td-filter-dlg .td-chip")));
  await shot("f01-new-filter");
  await clickText(".td-filter-dlg .btn", "저장"); await settle(600);
  check("새 필터를 저장하면 메뉴 줄에서 그 필터가 켜져 보임", (await T(".td-head .td-chip.on")).join() === "개인", (await T(".td-head .td-chip.on")).join());
  check("새 필터: 이름을 비우면 태그 이름으로 저장되고 바로 켜짐", (await onChip()) === "개인", J(await chips()));
  const tagKey = await ev("window.__tg.tags.local.todo[0].key");
  check("새 태그 색: 이미 쓰는 빨강은 건너뛰고 빈 색을 줌", tagKey === "orange", tagKey);
  check("거르기: 아직 단 항목이 없어 카드 없음", (await cards()).length === 0 && (await T(".td-empty")).join().includes("필터에 맞는"));
  let s = await conf();
  check("저장: 설정 todo 에 filters·filter_active", s?.filters?.length === 1 && s.filters[0].tags[0] === tagKey && s.filter_active === s.filters[0].id, J(s));

  // ── 이름을 직접 지은 필터(업무 + 태그 없는 항목) ──
  await clickText(".td-filter .btn", "+ 필터"); await settle();
  await setVal(".td-filter-dlg input[aria-label='필터 이름']", "회사 일");
  await newTag("업무");
  await click(".td-filter-dlg input[aria-label='태그 없는 항목도 보기']"); await settle(200);
  await clickText(".td-filter-dlg .btn", "저장"); await settle(600);
  check("이름 지은 필터: 칩 이름·태그 없는 항목만 남음", J(await chips()) === J(["전체", "개인", "회사 일"]) && J(await cards()) === J(["자료 정리"]), J([await chips(), await cards()]));
  const keys = await ev("window.__tg.tags.local.todo.map((e) => e.key)");
  check("새 태그 둘의 색이 서로 다름", keys.length === 2 && keys[0] !== keys[1], J(keys));

  // ── 거른 채 새 할 일: 태그가 미리 들어간다 ──
  await clickText(".td-filter .td-chip", "개인"); await settle();
  await clickText(".td-head .btn", "+ 새 할 일"); await settle(500);
  check("새 할 일: 지금 필터의 태그가 골라져 있음", (await T(".td-task-dlg .td-tagrow .td-chip.on")).join() === "개인", J(await T(".td-task-dlg .td-tagrow .td-chip")));
  await setVal(".td-task-dlg input[aria-label=제목]", "운동 가기");
  await setVal(".td-task-dlg input[aria-label=마감일]", today);
  await shot("f02-task-dialog");
  await clickText(".td-task-dlg .btn", "저장"); await settle(700);
  check("새 할 일: 저장하면 필터에 보임", J(await cards()) === J(["운동 가기"]), J(await cards()));
  // 다른 태그로 저장하면 숨는다고 알린다
  await clickText(".td-head .btn", "+ 새 할 일"); await settle(500);
  await setVal(".td-task-dlg input[aria-label=제목]", "회의 준비");
  await clickText(".td-task-dlg .td-tagrow .td-chip", "업무"); await settle(200);
  check("태그 줄: 다른 태그를 누르면 하나만 켜짐", (await T(".td-task-dlg .td-tagrow .td-chip.on")).join() === "업무");
  await clickText(".td-task-dlg .btn", "저장"); await settle(700);
  check("숨는 항목 저장: 알림으로 알려 줌", (await status()).includes("지금 필터(개인)에서는 보이지 않습니다") && !(await cards()).includes("회의 준비"));

  // ── 일정도 같은 필터 ──
  await clickText(".td-pages .btn", "일정"); await settle(500);
  await clickText(".td-sched .btn", "+ 새 일정"); await settle(500);
  check("새 일정: 태그 줄이 있고 지금 필터의 태그가 골라져 있음", (await T(".td-sched-dlg .td-tagrow .td-chip.on")).join() === "개인");
  await setVal(".td-sched-dlg input[aria-label=제목]", "가족 모임");
  await shot("f03-schedule-dialog");
  await clickText(".td-sched-dlg .btn", "저장"); await settle(700);
  check("일정 페이지: 거른 일정만", (await T(".td-sched .td-tr[data-id]")).length === 1);
  await clickText(".td-filter .td-chip", "회사 일"); await settle(500);
  check("일정 페이지: 다른 필터로 바꾸면 사라짐", (await T(".td-sched .td-tr[data-id]")).length === 0);

  // ── 달력 ──
  await clickText(".td-pages .btn", "달력"); await settle(900);
  await size(1360, 1000); await settle(500);
  const bars = async () => [...new Set(await T(".td-bar"))].sort();
  check("달력(회사 일): 태그 없는 할 일만", J(await bars()) === J(["자료 정리"]), J(await bars()));
  await clickText(".td-filter .td-chip", "개인"); await settle(700);
  check("달력(개인): 개인 할 일과 일정만", J(await bars()) === J(["가족 모임", "운동 가기"]), J(await bars()));
  check("그날 목록도 함께 거름", J(await T(".td-dayrow .td-dr-title")) === J(["운동 가기"]), J(await T(".td-dayrow .td-dr-title")));
  await shot("f04-calendar");
  await ev(`document.documentElement.dataset.theme = "light"`); await settle(250); await shot("f04-calendar-light"); await ev(`document.documentElement.dataset.theme = "dark"`);

  // ── 메모에서는 줄이 없고, 다시 누르면 전체 ──
  await clickText(".td-pages .btn", "메모"); await settle(500);
  await click(".t-todo .pop-btn"); await settle(200);
  check("메모 페이지: 필터 줄 숨김", (await visible(".t-todo .pop")) && !(await visible(".td-filter")));
  await clickText(".td-pages .btn", "칸반"); await settle(500);
  await clickText(".td-filter .td-chip", "개인"); await settle(500);
  check("켜진 칩을 다시 누르면 전체", (await onChip()) === "전체" && (await cards()).length === 4, J(await cards()));

  // ── 편집·지우기(우클릭) ──
  await A.reveal(".td-filter .td-chip");
  const r = await ev(`(() => { const b = [...document.querySelectorAll('.td-filter .td-chip')].find((x) => x.textContent === '회사 일').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
  await clickAt(r.x, r.y, "right"); await settle(300);
  if (!(await visible(".menu"))) { await ev(`[...document.querySelectorAll('.td-filter .td-chip')].find((x) => x.textContent === '회사 일').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: ${r.x}, clientY: ${r.y} }))`); await settle(300); }
  await clickText(".menu .mi", "편집…"); await settle();
  await setVal(".td-filter-dlg input[aria-label='필터 이름']", "사무실");
  await clickText(".td-filter-dlg .btn", "저장"); await settle(600);
  check("편집: 이름이 바뀌고 순서는 그대로", J(await chips()) === J(["전체", "개인", "사무실"]), J(await chips()));
  await shot("f05-kanban");
  const d = await ev(`(() => { const b = [...document.querySelectorAll('.td-filter .td-chip')].find((x) => x.textContent === '사무실').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
  await clickAt(d.x, d.y, "right"); await settle(300); await clickText(".menu .mi", "지우기"); await settle();   // 줄에는 [필터 편집] 이 없다
  await clickText(".dialog .btn", "지우기"); await settle(600);
  s = await conf();
  check("지우기: 필터만 없어지고 전체로 돌아감(할 일·태그는 그대로)", J(await chips()) === J(["전체", "개인"]) && (await cards()).length === 4 && s.filter_active === "" && (await ev("window.__tg.tags.local.todo.length")) === 2, J([await chips(), s.filter_active]));

  // ── 좁은 창 ──
  await size(420, 800); await settle(500); await A.reveal(".td-filter .td-chip"); await shot("f06-narrow");
  check("좁은 창: 필터 줄이 화면 밖으로 나가지 않음", await ev(`(() => { const p = document.querySelector('.t-todo').getBoundingClientRect(); return [...document.querySelectorAll('.td-filter > *')].every((e) => e.getBoundingClientRect().right <= p.right + 1); })()`));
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
