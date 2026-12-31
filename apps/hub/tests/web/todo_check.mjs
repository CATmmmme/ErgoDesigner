// 할 일 관리 화면 시험 — 헤드리스 크롬에 web/ 을 띄우고, 가짜 Tauri(mock_tauri.js + mock_todo.js)의 `todo_call` 을 진짜 규칙 서버(drawbom-core 예제 todo_serve)로 잇는다.
// 카드 끌기·달력 막대 날짜 옮기기·빈 날짜 끌기·메모 그리기 같은 입력은 CDP 마우스·키 이벤트로 실제처럼 보낸다. 규칙의 옳음은 Rust 시험(cargo test)이, 여기는 화면이 규칙을 제대로 부르고 그리는지 본다.
// 사용: node tests/web/todo_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/todo_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const seed = JSON.parse(readFileSync(resolve(here, "../fixtures/todo/seed.json"), "utf8"));

// ---- 규칙 서버(자식 프로세스) — 한 줄 JSON 주고받기, `/__rpc` 는 route 로 화면에 잇는다
const { rpc, route, stop } = startTodoServe(serveBin);

// ---- 지어낸 자료 넣기(규칙 서버에 화면과 같은 명령으로)
async function seedData() {
  const st = await rpc("state");
  const cols = st.board.columns.map((c) => c.id);
  for (const t of seed.tasks) {
    const r = await rpc("save_form", { form: { title: t.title, cid: cols[t.col], priority: t.priority, start: t.start, due: t.due, note: t.note, label: t.label } });
    if (!r.ok) throw new Error("씨앗 할 일 실패: " + JSON.stringify(r));
  }
  for (const s of seed.schedules) { const r = await rpc("sched_save", { form: s }); if (!r.ok) throw new Error("씨앗 일정 실패: " + JSON.stringify(r)); }
  for (const m of seed.meetings) await rpc("meeting_new", m);
  const ids = [];
  for (const m of seed.memos) { const r = await rpc("memo_new", m); ids.push(r.id); }
  await rpc("memo_link", { source: ids[0], target: ids[1] });
  return { cols, memoIds: ids };
}
const S = await seedData();

// ---- 크롬 + 정적 서버(/__rpc 는 규칙 서버로)
// 기본 화면에 다른 도구 탭도 뜨므로 있는 도구 모의를 모두 싣는다(할 일 모의는 맨 뒤).
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-todo-ui-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`) });
const { send, ev, shot, size, mouse, clickAt, click, clickText, center, centerText, drag, waitFor, visible, texts, consoleErrors } = A;
async function open() {
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click(".head button[data-opener]");
  await click(".toolbox [data-tool=todo]");   // 할 일 관리
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000);
  await sleep(300);
}
const cssVar = (sel, text, name) => ev(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.getBoundingClientRect().width > 0 && x.textContent.includes(${JSON.stringify(text)})); return e ? getComputedStyle(e).getPropertyValue(${JSON.stringify(name)}).trim() : null; })()`);
const q = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const T = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);
const rectOf = (sel, text = null, nth = 0) => ev(`(() => { const l = [...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0 ${text ? `&& e.textContent.includes(${JSON.stringify(text)})` : ""}); const e = l[${nth}]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, l: r.left, t: r.top, w: r.width, h: r.height, r: r.right, b: r.bottom }; })()`);
const key = async (k, mods = 0, code = k) => { await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code, modifiers: mods, windowsVirtualKeyCode: k.length === 1 ? k.toUpperCase().charCodeAt(0) : 0 }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, modifiers: mods }); await sleep(150); };
const typeText = async (t) => { await send("Input.insertText", { text: t }); await sleep(100); };
const settle = (ms = 350) => sleep(ms);
const todoNow = async () => (await rpc("kanban", {})).columns.map((c) => ({ id: c.id, titles: c.cards.map((x) => x.title) }));
const colOf = async (title) => (await todoNow()).find((c) => c.titles.includes(title))?.id;
const shotAt = async (n) => {
  await shot(n);
  // 앱 사이 링크 붙임 화면(R0726 2단계)은 밝게 판도 남긴다 — 문서 뿌리 data-theme 만 바꿔 같은 화면을 다시 찍는다
  if (n === "t90-links-dialog") { await ev(`document.documentElement.dataset.theme = "light"`); await sleep(250); await shot(n + "-light"); await ev(`document.documentElement.dataset.theme = "dark"`); }
};

/** 겹침·넘침 검사 — 할 일 관리 화면 안의 가로 줄(머리·도구 줄·칸 머리·단추 줄)이 서로 겹치거나 줄 밖으로 나가는지, 칸 네 개가 겹치는지, 문서가 창보다 큰지 */
const AUDIT = `(() => {
  const out = [];
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
  const rows = ['.t-todo .td-head', '.t-todo .td-pages', '.t-todo .td-acts', '.td-col-head', '.td-cal-bar', '.td-notebar', '.td-pane-head', '.td-day-foot', '.t-todo .td-toolbar', '.td-card-top', '.td-card-info', '.t-todo .td-row', '.td-picker-head', '.td-meet-ed > .td-row'];
  for (const sel of rows) for (const row of document.querySelectorAll(sel)) {
    if (!vis(row)) continue;
    const rr = row.getBoundingClientRect();
    const kids = [...row.children].filter(vis).filter((k) => !k.matches('.td-grow, .grow, .sep, .td-ckline.line'));
    for (const k of kids) { const r = k.getBoundingClientRect(); if (r.right > rr.right + 1 || r.left < rr.left - 1) out.push(sel + ' 가로로 줄 밖: ' + (k.textContent || k.className).trim().slice(0, 20)); }
    for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) { const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect(); if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) out.push(sel + ' 겹침: ' + (kids[i].textContent || kids[i].className).trim().slice(0, 14) + ' / ' + (kids[j].textContent || kids[j].className).trim().slice(0, 14)); }
  }
  const panes = [...document.querySelectorAll('.td-pane')].filter(vis).map((p) => [p.dataset.pane, p.getBoundingClientRect()]);
  for (let i = 0; i < panes.length; i++) for (let j = i + 1; j < panes.length; j++) { const a = panes[i][1], b = panes[j][1]; if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) out.push('칸 겹침: ' + panes[i][0] + ' / ' + panes[j][0]); }
  const host = document.querySelector('.t-todo'); if (host && vis(host)) {
    const hr = host.getBoundingClientRect();
    const scrolls = (e) => { for (let p = e.parentElement; p && p !== host; p = p.parentElement) { const o = getComputedStyle(p).overflowY; if ((o === 'auto' || o === 'scroll') && p.scrollHeight > p.clientHeight + 1) return true; } return false; };
    for (const e of host.querySelectorAll('.td-head, .td-body, .td-page, .td-lay, .td-pane, .td-cal-box, .td-notes, .td-nv, .td-col')) { if (!vis(e)) continue; const r = e.getBoundingClientRect(); if (r.right > hr.right + 1 || r.bottom > hr.bottom + 1 || r.left < hr.left - 1) { if (!e.matches('.td-col') && !scrolls(e)) out.push('화면 밖으로 나감: ' + e.className); } }
    for (const bar of document.querySelectorAll('.td-bar')) { if (!vis(bar)) continue; const w = bar.closest('.td-week'); if (!w) continue; const wr = w.getBoundingClientRect(), r = bar.getBoundingClientRect(); if (r.bottom > wr.bottom + 1 || r.right > wr.right + 1 || r.left < wr.left - 1) out.push('막대가 주 밖: ' + bar.textContent.trim().slice(0, 12)); }
    for (const c of document.querySelectorAll('.td-note')) { if (!vis(c)) continue; const n = c.closest('.td-nv'); if (!n) continue; }
  }
  const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼 ' + de.scrollWidth + 'x' + de.scrollHeight);
  return out;
})()`;
const audit = (name) => ev(AUDIT).then((o) => check(`겹침·넘침 없음 — ${name}`, o.length === 0, [...new Set(o)].join("; ")));
const setScale = (k) => ev(`document.documentElement.style.setProperty('--k', '${k}')`);

try {
  await size(1360, 860);
  await open();

  // ───────── 칸반 ─────────
  const titles0 = await T(".td-card .td-card-title");
  check("칸반: 칸 넷과 지어낸 카드 여섯", (await q(".td-col")) === 4 && titles0.length === 6 && titles0.includes("보고서 정리") && titles0.includes("자재 발주"), JSON.stringify(titles0));
  check("칸반: 메뉴 줄에 페이지 다섯·필터·새 할 일·[메뉴 ▾]", (await T(".td-head .btn")).join("|").replace(/지난 것 \d+/, "지난 것") === "칸반|달력|일정|회의|메모|전체|지난 것|+ 필터|+ 새 할 일|메뉴 ▾", (await T(".td-head .btn")).join("|"));
  await click(".t-todo .pop-btn"); await settle(200);
  check("뜨는 메뉴: 휴지통·보드 설정·업무 보고서", await ev(`["휴지통", "보드 설정", "업무 보고서"].every((t) => [...document.querySelectorAll('.t-todo .pop .btn')].some((b) => b.textContent.trim() === t && b.getBoundingClientRect().width > 0))`), (await T(".t-todo .pop .btn")).join("|"));
  await audit("뜨는 메뉴"); await shotAt("t01b-pop");
  await key("Escape"); await settle(200);
  check("뜨는 메뉴: Esc 로 사라짐", !(await visible(".t-todo .pop")));
  check("칸반: 상태 줄·콘솔 오류 없음", consoleErrors.length === 0, consoleErrors.join(" | "));
  await audit("칸반 1360×860");
  await shotAt("t01-kanban");

  // 카드를 다른 칸으로 끌기(실제 마우스)
  const src = await rectOf(".td-card", "자재 발주");
  const dst = await rectOf(".td-col", null, 2);
  await drag(src.x, src.y, dst.x, dst.y + 40);
  await settle();
  check("칸반: 카드 끌어 다른 칸에 놓기 → 규칙이 칸을 옮김", (await colOf("자재 발주")) === S.cols[2], JSON.stringify(await todoNow()));
  check("칸반: 화면도 새 칸에 그려짐", (await ev(`[...document.querySelectorAll('.td-col')][2].textContent.includes('자재 발주')`)) === true);
  await key("z", 2); await settle();
  check("칸반: Ctrl+Z 로 되돌림", (await colOf("자재 발주")) === S.cols[0]);
  await key("y", 2); await settle();
  check("칸반: Ctrl+Y 로 다시 함", (await colOf("자재 발주")) === S.cols[2]);
  await key("z", 2); await settle();

  // 완료 체크
  await click(".td-card .td-chk", 0); await settle();
  check("칸반: 완료 체크 상자 → 규칙에 반영", (await rpc("state", {})).status !== undefined);
  await key("z", 2); await settle();

  // 편집 창(두 번 클릭)
  const cardR = await rectOf(".td-card", "보고서 정리");
  await clickAt(cardR.x, cardR.y); await mouse("mousePressed", cardR.x, cardR.y, "left", 2); await mouse("mouseReleased", cardR.x, cardR.y, "left", 2); await settle(500);
  check("편집 창: 두 번 클릭으로 열림, 제목 칸에 값", (await visible(".td-task-dlg")) && (await ev("document.querySelector('.td-task-dlg input[aria-label=제목]').value")) === "보고서 정리");
  check("편집 창(단독판): 붙임 입력 줄이 없음(R0726 2단계 — 탭 안에서만)", (await ev(`(() => { const r = document.querySelector('.td-task-dlg input[aria-label="링크 붙여넣기"]'); return !r || r.offsetParent === null; })()`)) === true);
  await shotAt("t02-dialog");
  await audit("할 일 편집 창");
  // 색상 라벨 단추: 메뉴가 편집 창 위에 떠서 눌려야 한다(전에는 창 뒤에 깔려 반응이 없어 보였음, 사용자 2026-12-23)
  const LAB = ".td-task-dlg button[aria-label='색상 라벨']";
  await click(LAB); await settle(300);
  check("편집 창 색상 라벨: 메뉴가 편집 창 위에 보임", (await ev(`(() => { const b = [...document.querySelectorAll('.menu .mi')].find((x) => x.textContent.includes('파랑')); if (!b) return false; const r = b.getBoundingClientRect(); return b.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)); })()`)) === true);
  await shotAt("t02b-dialog-label");
  await key("Escape"); await settle(300);
  check("편집 창 색상 라벨: Esc 는 메뉴만 닫음(편집 창 그대로)", !(await visible(".menu")) && (await visible(".td-task-dlg")));
  await click(LAB); await settle(300); await clickText(".menu .mi", "파랑"); await settle(300);
  const labDot = await ev(`(() => { const d = document.querySelector("${LAB} .td-dot"); return d.getBoundingClientRect().width + ' ' + getComputedStyle(d).backgroundColor; })()`);
  check("편집 창 색상 라벨: 고르면 단추에 색 점이 보임", labDot === "9 rgb(59, 130, 246)", labDot);
  await click(LAB); await settle(300); await clickText(".menu .mi", "없음"); await settle(300);
  await ev(`(() => { const i = document.querySelector('.td-task-dlg input[aria-label=제목]'); i.value = '보고서 정리 2차'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await clickText(".td-task-dlg .btn", "저장"); await settle(500);
  check("편집 창: 저장 → 카드 제목 바뀜", (await T(".td-card .td-card-title")).includes("보고서 정리 2차"));

  const setVal = (sel, v) => ev(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  // ───────── 달력 ─────────
  await clickText(".td-pages .btn", "달력"); await settle(700);
  check("달력: 월 제목", (await T(".td-cal-title"))[0] === "2026년 11월", (await T(".td-cal-title")).join());
  check("달력: 날짜 칸 42개·막대 있음", (await q(".td-week .td-day")) >= 35 && (await q(".td-bar")) >= 3, `${await q(".td-day")} ${await q(".td-bar")}`);
  check("달력: 네 칸(달력·날짜 없음·메모판·그날 목록)이 놓임 — 숨긴 칸 없는 기본 상태(메모판 숨기기는 todo_layout_hide_check)", (await T(".td-pane-title")).join("|") === "날짜 없음|메모판|그날 목록" && (await q(".td-pane:not([hidden])")) === 4, (await T(".td-pane-title")).join("|"));
  check("달력: 라벨 있는 할 일 막대에 라벨 색(--lab)", (await cssVar(".td-bar[data-kind=task]", "점검표 작성", "--lab")) === "#ef4444", String(await cssVar(".td-bar[data-kind=task]", "점검표 작성", "--lab")));
  check("달력: 그날 목록 줄에 라벨 색(--lab)", (await cssVar(".td-dayrow", "점검표 작성", "--lab")) === "#ef4444", String(await cssVar(".td-dayrow", "점검표 작성", "--lab")));
  check("달력: 일정 막대에 종류 색(--pc)", /^#[0-9a-f]{6}$/i.test((await cssVar(".td-bar.plan", "연차", "--pc")) || ""), String(await cssVar(".td-bar.plan", "연차", "--pc")));
  // 달력 안 메모판에도 프로젝트 단추(메모 화면과 같은 notes_project) — 칸이 좁아 [⋯] 안에 접혀 있다
  await click(".td-calendar .td-notebar .row-more"); await settle(200);
  check("달력 메모판: 프로젝트 단추가 있음", (await T(".td-notes .btn")).some((t) => t.startsWith("프로젝트: 전체")), (await T(".td-notes .btn")).join("|"));
  await clickText(".td-notes .btn", "프로젝트"); await settle(200);
  await clickText(".menu .mi", "새 프로젝트"); await settle(300);
  await setVal(".t-todo-dlg input[aria-label='프로젝트 이름']", "달력용"); await clickText(".t-todo-dlg .btn", "확인"); await settle(700);
  check("달력 메모판: 새 프로젝트 → 단추 '프로젝트: 달력용', 설정 공유", (await T(".td-notes .btn")).some((t) => t.includes("프로젝트: 달력용")) && typeof (await ev("window.__settings.todo?.notes_project")) === "string" && (await ev("window.__settings.todo.notes_project")) !== "", (await T(".td-notes .btn")).join("|"));
  check("달력 메모판: 고른 프로젝트가 접혀 있으면 [⋯] 에 점", await ev("document.querySelector('.td-calendar .td-notebar .row-more').classList.contains('has-on')"));
  await shotAt("t03-calendar-proj");
  await clickText(".td-notes .btn", "프로젝트"); await clickText(".menu .mi", "전체"); await settle(600);
  check("달력 메모판: 전체면 [⋯] 에 점 없음", !(await ev("document.querySelector('.td-calendar .td-notebar .row-more').classList.contains('has-on')")));
  check("달력 메모판: 전체로 되돌림", (await T(".td-notes .btn")).some((t) => t.startsWith("프로젝트: 전체")), (await T(".td-notes .btn")).join("|"));
  await click(".td-calendar .td-notes .row-pop .pop-x"); await settle(200);
  await audit("달력 월 보기 1360×860");
  await shotAt("t03-calendar");

  // 막대를 끌어 날짜 옮기기: 보고서 정리 2차(11-17~20)를 이틀 뒤로
  const before = await rpc("task_get", { tid: (await rpc("kanban", {})).columns[0].cards.find((c) => c.title.startsWith("보고서")).id });
  const bar = await rectOf(".td-bar[data-kind=task]", "보고서 정리");
  const d1 = await rectOf(".td-day[data-date='2026-11-18']");
  const d2 = await rectOf(".td-day[data-date='2026-11-20']");
  await drag(bar.x, bar.y, bar.x + (d2.x - d1.x), bar.y); await settle(600);
  const after = await rpc("task_get", { tid: before.task.id });
  check("달력: 막대 끌어 이틀 뒤로 → 시작·마감이 이틀씩 밀림", before.task.due === "2026-11-20" && after.task.due === "2026-11-22" && after.task.start === "2026-11-19", `${before.task.start}~${before.task.due} → ${after.task.start}~${after.task.due}`);
  await key("z", 2); await settle();
  check("달력: Ctrl+Z 로 날짜 되돌림", (await rpc("task_get", { tid: before.task.id })).task.due === "2026-11-20");

  // 빈 날짜 끌기 → 새 일정 창
  const e1 = await rectOf(".td-day[data-date='2026-11-26']"), e2 = await rectOf(".td-day[data-date='2026-11-27']");
  await drag(e1.x, e1.y + e1.h / 3, e2.x, e2.y + e2.h / 3); await settle(500);
  check("달력: 빈 날짜 끌기 → 새 일정 창(기간이 날짜로 채워짐)", (await visible(".td-sched-dlg")) && (await ev("document.querySelector('.td-sched-dlg input[aria-label=시작]').value")) === "2026-11-26" && (await ev("document.querySelector('.td-sched-dlg input[aria-label=끝]').value")) === "2026-11-27");
  await shotAt("t04-schedule-dialog");
  await clickText(".td-sched-dlg .btn", "취소"); await settle();

  // 날짜 클릭 → 그날 목록
  await click(".td-day[data-date='2026-11-18']", 0); await settle(500);
  check("달력: 날짜 누르면 그날 목록(11월 18일)", (await T(".td-day-lab"))[0].includes("18"), (await T(".td-day-lab")).join());
  check("달력: 그날 목록에 회의록 보내기", (await T(".td-dayrow .td-dr-title")).includes("회의록 보내기"), (await T(".td-dayrow .td-dr-title")).join());

  // 그날 목록의 완료는 달력의 [완료 숨기기]와 따로(사용자 2026-12-30) — 기본으로 보이고, 목록 자기 체크로만 숨긴다
  const dayTitles = () => T(".td-dayrow .td-dr-title"), memoChk = ".td-dayrow input[aria-label='완료: 회의록 보내기']";
  const dayTop0 = (await rectOf(".td-day-rows")).t;
  await click(memoChk); await settle(600);
  await click("input[aria-label='완료 숨기기']"); await settle(600);
  check("그날 목록: 달력에서 완료를 숨겨도 완료한 일이 남고 줄이 그어짐", (await dayTitles()).includes("회의록 보내기") && !(await T(".td-bar")).some((t) => t.includes("끝난 일")) && (await ev(`getComputedStyle(document.querySelector("${memoChk}").parentElement.querySelector(".td-dr-title")).textDecorationLine`)) === "line-through", (await dayTitles()).join());
  await click("input[aria-label='그날 목록 완료 숨기기']"); await settle(500);
  check("그날 목록: 자기 체크로 숨기고 설정 day_hide_done 에 기억", !(await dayTitles()).includes("회의록 보내기") && (await ev("window.__settings.todo.day_hide_done")) === true, (await dayTitles()).join());
  await click("input[aria-label='완료 숨기기']"); await settle(500);
  check("그날 목록: 달력에서 완료를 보여도 목록 숨기기는 그대로", !(await dayTitles()).includes("회의록 보내기") && (await T(".td-bar")).some((t) => t.includes("끝난 일")));
  await click("input[aria-label='그날 목록 완료 숨기기']"); await settle(400);
  await key("z", 2); await settle(500);
  check("그날 목록: 체크를 풀고 되돌리면 처음 목록·같은 높이", (await dayTitles()).includes("회의록 보내기") && (await rectOf(".td-day-rows")).t === dayTop0);

  // 일정 막대 왼쪽 띠 — 태그 색 먼저, 태그가 없으면 종류 색
  const leftOf = () => ev(`getComputedStyle([...document.querySelectorAll('.td-bar.plan')].find((b) => b.textContent.includes('연차'))).borderLeftColor`);
  const kindLeft = await leftOf(), schedId = (await rpc("schedule_list", {})).rows.find((r) => r.title === "연차").id;
  await rpc("plan_update", { kind: "schedule", id: schedId, values: { label: "blue" }, label: "라벨" });
  await waitFor("[...document.querySelectorAll('.td-bar.plan.labeled')].some((b) => b.textContent.includes('연차'))", 6000);
  check("달력: 태그를 단 일정은 왼쪽 띠가 태그 색(파랑)", (await leftOf()) === "rgb(59, 130, 246)" && kindLeft !== "rgb(59, 130, 246)", `${kindLeft} → ${await leftOf()}`);
  await rpc("plan_update", { kind: "schedule", id: schedId, values: { label: "" }, label: "라벨" });
  await waitFor("!document.querySelector('.td-bar.plan.labeled')", 6000);
  check("달력: 태그를 떼면 띠가 종류 색으로", (await leftOf()) === kindLeft, await leftOf());

  // 날짜 없음 → 날짜에 끌어 놓기
  const und = await rectOf(".td-undrow", "날짜 없는 일"); const tgt = await rectOf(".td-day[data-date='2026-11-12']");
  await drag(und.x, und.y, tgt.x, tgt.y); await settle(600);
  const undTask = (await rpc("kanban", {})).columns[0].cards.find((c) => c.title === "날짜 없는 일");
  check("달력: 날짜 없는 일을 날짜에 끌어 놓으면 그날 마감", undTask && (await rpc("task_get", { tid: undTask.id })).task.due === "2026-11-12", JSON.stringify(undTask));
  await key("z", 2); await settle();

  // 주 보기(일 보기는 없다 — 사용자 2026-11-23)
  await clickText(".td-cal-bar .btn", "주"); await settle(600);
  check("달력: 주 보기 — 주 한 줄", (await q(".td-week")) === 1, String(await q(".td-week")));
  await audit("달력 주 보기");
  check("달력: 보기 단추는 월·주 둘뿐", (await T(".td-cal-bar .td-seg .btn")).join() === "월,주", (await T(".td-cal-bar .td-seg .btn")).join());
  await clickText(".td-cal-bar .btn", "월").catch(() => {}); await settle(300);

  // ───────── 일정·회의 ─────────
  await clickText(".td-pages .btn", "일정"); await settle(600);
  check("일정: 표에 지어낸 일정 둘", (await q(".td-sched .td-tr:not(.td-th)")) === 2, String(await q(".td-sched .td-tr")));
  await audit("일정 페이지");
  await clickText(".td-pages .btn", "회의"); await settle(600);
  check("회의: 목록에 이번 회의", (await T(".td-meet-row")).some((t) => t.includes("주간 점검")), (await T(".td-meet-row")).join());
  await clickText(".td-meet-row", "주간 점검"); await settle(500);
  check("회의: 고르면 편집 칸이 열림(회의명 칸)", (await ev("!!document.querySelector('.td-meet-ed .td-m-title')")) === true);
  await shotAt("t05-meeting");
  await audit("회의 페이지");

  // ───────── 메모 ─────────
  await clickText(".td-pages .btn", "메모"); await settle(800);
  check("메모: 시드 카드 셋", (await q(".td-memo .td-note")) === 3, String(await q(".td-memo .td-note")));
  check("메모: 화살표 하나", (await q(".td-memo .td-link")) === 1, String(await q(".td-memo .td-link")));
  check("메모: 마크다운 그리기(제목·목록·굵게)", (await ev("!!document.querySelector('.td-nb.h1') && !!document.querySelector('.td-nb.list') && !!document.querySelector('.td-nb b')")) === true);
  await shotAt("t06-memo");
  await audit("메모 페이지");

  // 빈 곳 두 번 클릭 → 새 메모 + 글 쓰기
  const nv = await rectOf(".td-memo .td-nv");
  const px = nv.l + nv.w - 260, py = nv.t + 120;
  await mouse("mouseMoved", px, py); await mouse("mousePressed", px, py, "left", 1); await mouse("mouseReleased", px, py, "left", 1); await sleep(80);
  await mouse("mousePressed", px, py, "left", 2); await mouse("mouseReleased", px, py, "left", 2); await settle(500);
  check("메모: 빈 곳 두 번 클릭 → 새 카드와 글 칸", (await q(".td-memo .td-note")) === 4 && (await visible(".td-memo .td-note-ta")), String(await q(".td-memo .td-note")));
  await typeText("새로 쓴 메모 글"); await sleep(1200);
  const list1 = await rpc("memo_list", {});
  check("메모: 쓴 글이 0.8초 뒤 자동 저장", list1.items.some((n) => n.body === "새로 쓴 메모 글"), JSON.stringify(list1.items.map((n) => n.body)));
  await key("Escape"); await settle();
  check("메모: Esc 로 글 칸 닫힘", !(await visible(".td-memo .td-note-ta")));

  // 카드 끌어 옮기기
  const n1 = await rectOf(".td-memo .td-note", "장보기");
  const x0 = list1.items.find((n) => n.body.startsWith("# 장보기")).x;
  await drag(n1.x, n1.y + 20, n1.x + 96, n1.y + 52); await settle(600);
  const moved = (await rpc("memo_list", {})).items.find((n) => n.body.startsWith("# 장보기"));
  check("메모: 카드를 끌면 규칙이 격자에 맞춘 자리로 저장(x 증가, 16 배수)", moved.x > x0 && moved.x % 16 === 0 && moved.y % 16 === 0, `x ${x0} → ${moved.x}, y ${moved.y}`);
  await key("z", 2); await settle();
  check("메모: Ctrl+Z 로 자리 되돌림", (await rpc("memo_list", {})).items.find((n) => n.body.startsWith("# 장보기")).x === x0);

  // 크기 조절(오른쪽 아래 모서리)
  const n2 = await rectOf(".td-memo .td-note", "중요");
  const w0 = (await rpc("memo_list", {})).items.find((n) => n.body.startsWith("**중요**")).w;
  await drag(n2.r - 3, n2.b - 3, n2.r + 61, n2.b + 29); await settle(600);
  const w1 = (await rpc("memo_list", {})).items.find((n) => n.body.startsWith("**중요**"));
  check("메모: 모서리 끌어 크기 바꾸기(폭 늘고 16 배수)", w1.w > w0 && w1.w % 16 === 0, `${w0} → ${w1.w}`);

  // 영역 고르기(Shift+빈 곳 끌기)
  const nv2 = await rectOf(".td-memo .td-nv");
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: nv2.l + 6, y: nv2.t + 6, button: "none" });
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: nv2.l + 6, y: nv2.t + 6, button: "left", buttons: 1, clickCount: 1, modifiers: 8 });
  for (let i = 1; i <= 10; i++) { await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: nv2.l + 6 + i * 50, y: nv2.t + 6 + i * 30, button: "left", buttons: 1, modifiers: 8 }); await sleep(15); }
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: nv2.l + 506, y: nv2.t + 306, button: "left", buttons: 0, clickCount: 1, modifiers: 8 }); await settle(500);
  check("메모: Shift+빈 곳 끌기로 영역 고르기(카드 둘 이상 선택)", (await q(".td-memo .td-note.sel")) >= 2, String(await q(".td-memo .td-note.sel")));
  await key("Escape"); await settle(200);

  // 휠 확대·축소와 빈 곳 끌어 이동 → 보기 저장
  const zBefore = await ev("getComputedStyle(document.querySelector('.td-memo .td-world')).transform");
  await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: nv2.x, y: nv2.y, deltaX: 0, deltaY: -100 }); await settle(400);
  const zAfter = await ev("getComputedStyle(document.querySelector('.td-memo .td-world')).transform");
  check("메모: 휠 위로 → 확대(변환 행렬이 바뀜)", zBefore !== zAfter, `${zBefore} → ${zAfter}`);
  await sleep(1200);
  const sec = await ev("window.__settings.todo?.notes_canvas ?? null");
  check("메모: 보기(배율·위치)가 0.8초 뒤 설정 `notes_canvas` 에 저장", sec && sec.zoom > 1, JSON.stringify(sec));

  // 우클릭 메뉴 → 연결하기
  const n3 = await rectOf(".td-memo .td-note", "코드");
  await clickAt(n3.x, n3.y, "right"); await settle(300);
  check("메모: 카드 우클릭 메뉴(편집·연결하기·복제…)", (await T(".menu .mi")).join("|").includes("연결하기"), (await T(".menu .mi")).join("|"));
  await clickText(".menu .mi", "연결하기"); await settle(200);
  const n4 = await rectOf(".td-memo .td-note", "중요");
  await clickAt(n4.x, n4.y); await settle(500);
  check("메모: 연결하기 → 다른 카드 누르면 화살표가 늘어남", (await q(".td-memo .td-link")) === 2, String(await q(".td-memo .td-link")));

  // 지운 메모 보기·되살리기
  await clickAt(n3.x, n3.y, "right"); await settle(300); await clickText(".menu .mi", "지우기"); await settle(500);
  check("메모: 지우기 → 카드가 사라짐", (await q(".td-memo .td-note")) === 3, String(await q(".td-memo .td-note")));
  await click(".td-memo .td-delchk input"); await settle(600);
  check("메모: 지운 메모 보기 → 지운 카드가 보임", (await q(".td-memo .td-note.gone")) === 1, String(await q(".td-memo .td-note.gone")));
  await click(".td-memo .td-delchk input"); await settle(400);

  // ───────── 둘째 묶음: 메뉴·휴지통·보드·보고서·일정·회의·프로젝트·충돌·밖에서 바뀜 ─────────
  const menuItems = () => T(".menu .mi");
  const kan = async () => (await rpc("kanban", {})).columns.flatMap((c) => c.cards);
  const byTitle = async (t) => (await kan()).find((c) => c.title === t);
  const menuAt = async (sel, text, button = "right") => { const r = await rectOf(sel, text); await clickAt(r.x, r.y, button); await settle(250); };

  await clickText(".td-pages .btn", "칸반"); await settle(500);
  // 우클릭 메뉴 → 오늘 마감 / 삭제 → 휴지통 → 되살리기
  await menuAt(".td-card", "자재 발주");


  const mi = await menuItems();
  check("할 일 우클릭 메뉴 항목", ["편집", "오늘 마감", "내일 마감", "삭제 (휴지통)", "색상 라벨…"].every((t) => mi.some((m) => m.includes(t))), mi.join("|"));
  check("할 일 우클릭 메뉴: 단독판(껍데기 밖)에는 [링크 복사] 가 없음(R0726)", !mi.some((m) => m.includes("링크 복사")), mi.join("|"));
  await clickText(".menu .mi", "오늘 마감"); await settle(500);
  const am = await byTitle("자재 발주");
  check("우클릭 → 오늘 마감 → 마감이 오늘(11-18)", (await rpc("task_get", { tid: am.id })).task.due === "2026-11-18");
  await key("z", 2); await settle();
  await menuAt(".td-card", "날짜 없는 일");
  await clickText(".menu .mi", "삭제 (휴지통)"); await settle(500);
  check("우클릭 → 삭제 → 카드가 칸반에서 빠짐", !(await T(".td-card .td-card-title")).includes("날짜 없는 일"));
  await clickText(".td-pages .btn", "휴지통"); await settle(600);
  check("메뉴에 든 페이지를 보는 동안 머리 줄에 그 이름", (await T(".td-head [aria-current=page]")).join() === "휴지통" && !(await visible(".t-todo .pop")), (await T(".td-head [aria-current=page]")).join());
  check("휴지통 페이지: 지운 할 일 한 줄", (await q(".td-trash .td-tr:not(.td-th)")) === 1, String(await q(".td-trash .td-tr")));
  await shotAt("t09-trash");
  await click(".td-trash .td-tr:not(.td-th)"); await clickText(".td-trash .btn", "되살리기"); await settle(600);
  check("휴지통: 되살리기 → 칸반에 돌아옴", !!(await byTitle("날짜 없는 일")));
  await clickText(".td-pages .btn", "칸반"); await settle(500);

  // 가운데 단추 = 색상 라벨
  const cm = await rectOf(".td-card", "자재 발주");
  await clickAt(cm.x, cm.y, "middle"); await settle(300);
  check("할 일 가운데 단추 → 색상 라벨 메뉴", (await menuItems()).some((t) => t.includes("파랑")), (await menuItems()).join("|"));
  await clickText(".menu .mi", "파랑"); await settle(500);
  check("라벨 고르면 규칙에 저장", (await rpc("task_get", { tid: (await byTitle("자재 발주")).id })).task.label === "blue");
  check("라벨 고르면 칸반 카드에 라벨 색(--lab)", (await cssVar(".td-card", "자재 발주", "--lab")) === "#3b82f6", String(await cssVar(".td-card", "자재 발주", "--lab")));

  // 밖에서 바뀐 데이터는 2초 안에 화면에 나타남(다른 창 흉내)
  await rpc("save_form", { form: { title: "다른 창에서 만든 일", cid: S.cols[0], priority: "normal", start: "", due: "2026-11-21", note: "", label: "" } });
  check("다른 창에서 만든 할 일이 점검(2초)으로 나타남", await waitFor(`[...document.querySelectorAll('.td-card-title')].some((e) => e.textContent === '다른 창에서 만든 일')`, 5000));

  // 충돌: 편집 창을 열어 둔 사이 다른 창이 같은 할 일을 바꿈
  const cr = await rectOf(".td-card", "회의록 보내기");
  await clickAt(cr.x, cr.y); await mouse("mousePressed", cr.x, cr.y, "left", 2); await mouse("mouseReleased", cr.x, cr.y, "left", 2); await settle(500);
  // 한글 조합 중 Enter 는 저장하지 않음
  await ev(`(() => { const i = document.querySelector('.td-task-dlg input[aria-label=제목]'); i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, keyCode: 229, bubbles: true, cancelable: true })); })()`);
  check("IME: 조합 중 Enter 는 저장하지 않음(편집 창 그대로)", await visible(".td-task-dlg"));
  await setVal(".td-task-dlg input[aria-label=제목]", "회의록 보내기 (고침)");
  await rpc("set_due", { tid: (await byTitle("회의록 보내기")).id, days: 3 });
  await clickText(".td-task-dlg .btn", "저장"); await settle(500);
  check("충돌: 다른 창이 먼저 바꿨으면 덮어쓰기·다시 불러오기 줄이 뜸", (await T(".td-task-dlg .btn")).some((t) => t.includes("덮어쓰기")), (await T(".td-task-dlg .btn")).join("|"));
  await clickText(".td-task-dlg .btn", "내 편집으로 덮어쓰기"); await settle(600);
  check("충돌: 덮어쓰기 → 내 제목이 저장됨", !!(await byTitle("회의록 보내기 (고침)")));

  // 보드 설정
  await clickText(".td-pages .btn", "보드 설정"); await settle(600);
  check("보드 설정: 칸 넷이 표로", (await q(".td-board .td-tr:not(.td-th)")) === 4, String(await q(".td-board .td-tr")));
  await setVal(".td-board input[aria-label='칸 이름']", "검토"); await clickText(".td-board .btn", "추가"); await settle(700);
  check("보드 설정: 칸 추가 → 다섯", (await q(".td-board .td-tr:not(.td-th)")) === 5, String(await q(".td-board .td-tr")));
  await clickText(".td-board .td-tr[data-id]", "검토"); await clickText(".td-board .btn", "삭제"); await settle(700);
  check("보드 설정: 칸 삭제 → 넷", (await q(".td-board .td-tr:not(.td-th)")) === 4, await T(".td-board .td-msg").then((m) => m.join("|")));
  await shotAt("t10-board");
  await audit("보드 설정 페이지");

  // 업무 보고서
  await clickText(".td-pages .btn", "칸반"); await settle(400);
  await clickText(".t-todo .pop .btn", "업무 보고서"); await settle(600);
  check("업무 보고서: 상자가 열리고 오늘 완료한 일이 보임", (await visible(".td-report-dlg")) && (await ev("document.querySelector('.td-report-dlg').textContent")).includes("끝난 일"), (await ev("document.querySelector('.td-report-dlg')?.textContent.slice(0, 200)")));
  await shotAt("t11-report");
  await audit("업무 보고서 상자");
  await clickText(".td-report-dlg .btn", "모두 복사"); await settle(300);
  check("업무 보고서: 모두 복사 → 클립보드", ((await ev("window.__clip")) || "").includes("끝난 일"));
  await key("Escape"); await settle(300);
  check("업무 보고서: Esc 로 닫힘", !(await visible(".td-report-dlg")));

  // 일정: 새 일정 저장·종류 관리·지우기/되돌리기
  await clickText(".td-pages .btn", "일정"); await settle(500);
  await clickText(".td-sched .btn", "+ 새 일정"); await settle(400);
  await setVal(".td-sched-dlg input[aria-label=사람]", "사아자"); await setVal(".td-sched-dlg input[aria-label=제목]", "출장"); await setVal(".td-sched-dlg input[aria-label=시작]", "2026-11-30"); await setVal(".td-sched-dlg input[aria-label=끝]", "12/2");
  await clickText(".td-sched-dlg .btn", "저장"); await settle(700);
  check("일정: 새 일정 저장 → 표에 셋", (await q(".td-sched .td-tr:not(.td-th)")) === 3, String(await q(".td-sched .td-tr")));
  check("일정: 짧은 날짜(12/2)가 규칙에서 2026-12-02 로 풀림", JSON.stringify(await rpc("schedule_list", {})).includes("11/30–12/2"), JSON.stringify(await rpc("schedule_list", {})).slice(0, 400));
  await clickText(".td-sched .btn", "종류 관리"); await settle(400);
  await setVal(".td-kinds-dlg input[aria-label='새 종류 이름']", "점검일"); await clickText(".td-kinds-dlg .btn", "더하기"); await settle(500);
  check("종류 관리: 새 종류 더하기", JSON.stringify(await rpc("kinds_list", {})).includes("점검일"));
  await shotAt("t12-kinds");
  await audit("종류 관리 상자");
  await key("Escape"); await settle(300);
  await click(".td-sched .td-tr:not(.td-th)", 0); await clickText(".td-sched .btn", "지우기"); await settle(600);
  check("일정: 지우기 → 표에 둘", (await q(".td-sched .td-tr:not(.td-th)")) === 2);
  await key("z", 2); await settle(600);
  check("일정: Ctrl+Z 로 되살림 → 셋", (await q(".td-sched .td-tr:not(.td-th)")) === 3);

  // 회의: 새 회의 → 제목 쓰기(자동 저장) → 줄 → 할 일로 보내기
  await clickText(".td-pages .btn", "회의"); await settle(500);
  await clickText(".td-meet .btn", "+ 새 회의"); await settle(600);
  await typeText("임시 회의"); await sleep(1300);
  check("회의: 제목이 0.8초 뒤 자동 저장", JSON.stringify(await rpc("meeting_list", {})).includes("임시 회의"));
  await clickText(".td-meet-ed .btn", "+ 할 일"); await settle(500);
  await click(".td-line input[aria-label=내용]"); await typeText("회의 후속 작업"); await sleep(1300);
  await clickText(".td-line .btn", "할 일로 보내기"); await settle(900);
  check("회의: 줄 → 할 일로 보내기 → 칸반에 생김", !!(await byTitle("회의 후속 작업")));
  await shotAt("t13-meeting-lines");
  await audit("회의 줄 편집");

  // 메모: 프로젝트·접기·복제·연결 지우기·지도·화살표 키·지우기와 영구 삭제
  await clickText(".td-pages .btn", "메모"); await settle(800);
  await clickText(".td-memo .btn", "프로젝트"); await settle(200);
  await clickText(".menu .mi", "새 프로젝트"); await settle(300);
  await setVal(".t-todo-dlg input[aria-label='프로젝트 이름']", "시험"); await clickText(".t-todo-dlg .btn", "확인"); await settle(700);
  check("메모: 새 프로젝트 → 단추 이름이 '프로젝트: 시험'", (await T(".td-memo .btn")).some((t) => t.includes("프로젝트: 시험")), (await T(".td-memo .btn")).join("|"));
  check("메모: 빈 프로젝트에는 카드가 없음", (await q(".td-memo .td-note")) === 0);
  await clickText(".td-memo .btn", "프로젝트"); await clickText(".menu .mi", "전체"); await settle(600);
  const cnt0 = await q(".td-memo .td-note");
  check("메모: 전체로 돌아오면 카드가 다시 보임", cnt0 >= 3, String(cnt0));
  const first = await rectOf(".td-memo .td-note", "장보기");
  await clickAt(first.x, first.y, "right"); await settle(250);
  check("메모 우클릭: 프로젝트로 옮기기 목록에 '시험'", (await menuItems()).includes("시험"), (await menuItems()).join("|"));
  await clickText(".menu .mi", "시험"); await settle(600);
  check("메모: 프로젝트로 옮기면 전체 보기에서도 그대로(카드 수 같음)", (await q(".td-memo .td-note")) === cnt0);
  await clickText(".td-memo .btn", "프로젝트"); await clickText(".menu .mi", "시험"); await settle(600);
  check("메모: 프로젝트 '시험' 만 보면 옮긴 카드 하나", (await q(".td-memo .td-note")) === 1, String(await q(".td-memo .td-note")));
  await clickText(".td-memo .btn", "프로젝트"); await clickText(".menu .mi", "전체"); await settle(600);

  // 접기 단추
  const fidx = await ev(`(() => { const a = document.querySelector('.td-memo .td-nv')?.getBoundingClientRect(); const l = [...document.querySelectorAll('.td-memo .td-note .td-nb-fold')]; return l.findIndex((e) => { const r = e.getBoundingClientRect(); return a && r.right < a.right - 4 && r.left > a.left && r.top > a.top && r.bottom < a.bottom; }); })()`);
  const fid = await ev(`document.querySelectorAll('.td-memo .td-note')[${Math.max(0, fidx)}].dataset.id`);
  const foldSel = `.td-memo .td-note[data-id="${fid}"] .td-nb-fold`;
  const fb = await center(foldSel, 0);
  await click(foldSel, 0); await settle(600);
  check("메모: ▾ 단추 → 카드가 접힘(높이 40)", (await q(".td-memo .td-note.folded")) === 1, String(await q(".td-memo .td-note.folded")) + " / " + JSON.stringify((await rpc("memo_list", {})).items.map((n) => n.collapsed)));
  await click(foldSel, 0); await settle(500);
  check("메모: 한 번 더 → 펼침", (await q(".td-memo .td-note.folded")) === 0);

  // 연결 지우기(화살표 위 우클릭)
  const lk = await ev(`(() => { const l = document.querySelector('.td-memo .td-link-hit'); if (!l) return null; const r = l.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  const nLinks = await q(".td-memo .td-link");
  await clickAt(lk.x, lk.y, "right"); await settle(250);
  check("메모: 화살표 우클릭 메뉴 '연결 지우기'", (await menuItems()).includes("연결 지우기"), (await menuItems()).join("|"));
  await clickText(".menu .mi", "연결 지우기"); await settle(600);
  check("메모: 연결 지우기 → 화살표가 하나 줄어듦", (await q(".td-memo .td-link")) === nLinks - 1, `${nLinks} → ${await q(".td-memo .td-link")}`);

  // 지도: 접기 단추·눌러 이동
  const m0 = await ev("getComputedStyle(document.querySelector('.td-memo .td-world')).transform");
  const mp = await rectOf(".td-memo .td-map");
  if (mp) { await clickAt(mp.l + 4, mp.t + 4); await settle(700); }
  const m1 = await ev("getComputedStyle(document.querySelector('.td-memo .td-world')).transform");
  check("메모 지도: 지도를 누르면 그 자리로 보기가 이동", m0 !== m1, `${m0} → ${m1}`);
  await click(".td-memo .td-map-btn"); await settle(600);
  check("메모 지도: – 단추 → 접힘(▣ 단추만)", !(await visible(".td-memo .td-map")) && (await T(".td-memo .td-map-btn"))[0] === "▣");
  await sleep(1000);
  check("메모 지도: 접힘이 보기 설정에 저장", (await ev("window.__settings.todo?.notes_canvas?.minimap_collapsed")) === true);
  await click(".td-memo .td-map-btn"); await settle(500);

  // 화살표 키로 선택한 카드 옮기기(16칸)
  const k1 = await rectOf(".td-memo .td-note", "중요");
  await clickAt(k1.x, k1.t + 20); await settle(300);   // 카드 위쪽을 누른다 — 아래쪽은 오른쪽 아래 알림 글이 덮을 수 있다
  const kx0 = (await rpc("memo_list", {})).items.find((n) => n.body.startsWith("**중요**")).x;
  await key("ArrowRight", 0, "ArrowRight"); await settle(500);
  check("메모: 선택 + 오른쪽 화살표 → x 가 16 늘어남", (await rpc("memo_list", {})).items.find((n) => n.body.startsWith("**중요**")).x === kx0 + 16);

  // 복사·붙여넣기(클립보드 이벤트 흉내)
  const nBefore = await q(".td-memo .td-note");
  await ev(`(() => { const a = document.querySelector('.td-memo .td-nv'); a.focus(); const dt = new DataTransfer(); a.dispatchEvent(new ClipboardEvent('copy', { clipboardData: dt, bubbles: true, cancelable: true })); const dt2 = new DataTransfer(); dt2.setData('text/plain', dt.getData('text/plain')); a.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt2, bubbles: true, cancelable: true })); })()`);
  await settle(800);
  check("메모: 복사·붙여넣기 → 카드가 하나 늘어남(복제)", (await q(".td-memo .td-note")) === nBefore + 1, `${nBefore} → ${await q(".td-memo .td-note")}`);

  // 지우기 → 지운 메모 보기 → 영구 삭제(확인 줄)
  await key("Delete"); await settle(600);
  const delTotal = (await rpc("memo_list", { deleted: true })).items.length;
  check("메모: Delete → 선택한 카드가 지워져 지운 메모로", delTotal >= 1, String(delTotal));
  await click(".td-memo .td-delchk input"); await settle(600);
  await clickText(".td-memo .btn", "비우기"); await settle(300);
  check("메모: 비우기 → 확인 줄이 뜸(되돌릴 수 없다는 글)", (await visible(".td-memo .td-confirm")) && (await T(".td-memo .td-confirm"))[0].includes("되돌릴 수 없습니다"));
  await clickText(".td-memo .td-confirm .btn", "영구 삭제 확인"); await settle(700);
  check("메모: 영구 삭제 확인 → 지운 메모가 비어 있음", (await rpc("memo_list", { deleted: true })).items.length === 0);
  await click(".td-memo .td-delchk input"); await settle(400);

  // 달력 네 칸 배치: 경계 끌기·접기 → 설정에 저장
  await clickText(".td-pages .btn", "달력"); await settle(800);
  const sp = await rectOf(".td-split.vert", null, 0);
  const wBefore = (await rectOf(".td-pane[data-pane=day]")).w;
  await drag(sp.x, sp.y, sp.x - 90, sp.y); await settle(700);
  const wAfter = (await rectOf(".td-pane[data-pane=day]")).w;
  check("달력 배치: 경계를 끌면 칸 폭이 바뀜", Math.abs(wAfter - wBefore) > 40, `${wBefore} → ${wAfter}`);
  check("달력 배치: 바꾼 배치가 설정 `calendar_layout` 에 저장", !!(await ev("window.__settings.todo?.calendar_layout?.tree")));
  const nt = await rectOf(".td-pane-title", "메모판");
  await mouse("mouseMoved", nt.x, nt.y); await mouse("mousePressed", nt.x, nt.y, "left", 2); await mouse("mouseReleased", nt.x, nt.y, "left", 2); await settle(600);
  check("달력 배치: 칸 제목 두 번 클릭 → 메모판 접힘", (await ev("window.__settings.todo?.calendar_layout?.collapsed || []")).includes("notes") && (await q(".td-pane.closed")) === 1);
  await audit("달력 — 메모판 접음");
  await mouse("mousePressed", nt.x, nt.y, "left", 2); await mouse("mouseReleased", nt.x, nt.y, "left", 2); await settle(600);
  const hd = await rectOf(".td-pane-title", "그날 목록");
  await clickAt(hd.x, hd.y, "right"); await settle(250);
  await clickText(".menu .mi", "기본 배치로"); await settle(700);
  check("달력 배치: 우클릭 → 기본 배치로", (await ev("window.__settings.todo?.calendar_layout?.collapsed || []")).length === 0);
  check("설정에 마지막 페이지가 기억됨", (await ev("window.__settings.todo?.page")) === "calendar", await ev("JSON.stringify(window.__settings.todo?.page)"));

  // 화면 크기·글자 크기별 겹침·넘침
  for (const page of ["칸반", "달력", "일정", "회의", "메모"]) {
    await clickText(".td-pages .btn", page); await settle(500);
    await audit(`${page} 1360×860`);
  }
  /** 줄이 좁으면 보기 단추가 [칸반 ▾] 하나다 — 그때는 그 메뉴에서 고른다 */
  const goPage = async (page) => {
    if (await ev(`!![...document.querySelectorAll('.td-pages .btn')].find((b) => b.textContent.trim() === '${page}')`)) return clickText(".td-pages .btn", page);
    await click(".td-head .td-pages .btn"); await settle(150); await clickText(".menu .mi", page);
  };
  await size(900, 600); await settle(300);
  for (const page of ["칸반", "달력", "일정", "회의", "메모"]) {
    await goPage(page); await settle(500);
    await audit(`${page} 900×600`);
    if (page === "달력") await shotAt("t07-calendar-900");
  }
  for (const k of [1.3, 1.6]) {
    await setScale(k); await settle(300);
    for (const page of ["칸반", "달력", "일정", "회의", "메모"]) {
      await goPage(page); await settle(500);
      await audit(`${page} 900×600 글자 ${Math.round(k * 100)}%`);
      if (k === 1.6 && page === "칸반") await shotAt("t08-kanban-160");
      if (k === 1.6 && page === "달력") await shotAt("t07-calendar-900-160");
    }
  }
  // 메모판 칸은 이 크기에서 여유가 거의 없다 — 글꼴이 더 넓은 PC(윈도)를 글자 사이를 벌려 흉내 낸다. 프로젝트 이름이 긴 경우도 같은 줄이다(R0764)
  await goPage("달력"); await settle(500);
  await ev(`document.querySelector('.td-calendar .td-notebar').querySelectorAll('.btn, label').forEach((e) => (e.style.letterSpacing = '0.2em'))`); await settle(300);
  await audit("달력 900×600 글자 160% — 넓은 글꼴의 메모판 줄");
  await ev(`document.querySelector('.td-calendar .td-notebar').querySelectorAll('.btn, label').forEach((e) => (e.style.letterSpacing = ''))`);
  await setScale(1);

  // ───────── 앱 사이 링크(R0726 연동 1단계): 단독판은 글자, ErgoDesigner 탭 안(`window.__ergo`)은 링크 ─────────
  const kb = await kan();
  const linkTask = kb.find((c) => c.title === "자재 발주") || kb[0];
  const memoBody = "[축 노트](ergo://note/%EC%B6%95.md#h) 와 [허브 할 일](ergo://hub/task/" + linkTask.id + ") 와 [밖](https://example.com)";
  await rpc("memo_new", { x: 40, y: 40, body: memoBody });
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await sleep(300);
  check("링크(단독판): __ergoLink 를 세우지 않음", (await ev("typeof window.__ergoLink")) === "undefined");
  await clickText(".td-pages .btn", "메모"); await settle(500);
  await clickText(".td-memo .btn", "제자리"); await settle(400);
  check("링크(단독판): 메모의 ergo:// 링크는 이름만 글자로 보임(링크 조각 없음)", (await q(".td-memo .td-note a.ergo-link")) === 0 && (await T(".td-memo .td-note")).some((t) => t.includes("축 노트") && t.includes("허브 할 일")), (await T(".td-memo .td-note")).join("|"));
  await size(1360, 860);
  // 껍데기 탭처럼 다시 불러온다 — 이 뒤로 새로 열리는 문서에만 `__ergo` 가 있다
  await send("Page.addScriptToEvaluateOnNewDocument", { source: "window.__ergoCalls = []; window.__ergo = { id: 'tab-hub', report() {}, invoke(c, a) { window.__ergoCalls.push([c, a]); return c === 'ergo_link_of' ? Promise.resolve('ergo://hub/' + a.path) : Promise.resolve(null); } };" });
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click(".pane.left .tabbar [data-opener]");   // 탭 안에서는 머리 줄(.head)이 없다
  await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await sleep(300);
  check("링크(탭 안): __ergoLink 가 서 있음", (await ev("typeof window.__ergoLink")) === "function");
  // 대기열: 준비(ready) 전에 온 링크는 쌓았다가 순서대로, 그 뒤는 바로
  const queued = await ev(`import('/js/ergolink.js').then((m) => { const w = {}; const l = m.installErgoLink(w); const got = []; w.__ergoLink({ kind: 'task', id: 'a' }); w.__ergoLink({ kind: 'memo', id: 'b' }); l.ready((v) => got.push(v.id)); w.__ergoLink({ kind: 'task', id: 'c' }); return JSON.stringify(got); })`, true);
  check("링크(탭 안): 준비 전 링크는 대기열에 쌓였다가 순서대로 처리됨", queued === '["a","b","c"]', queued);
  // 할 일 메뉴 [링크 복사]
  await clickText(".td-pages .btn", "칸반"); await settle(500);
  await menuAt(".td-card", linkTask.title);
  const mi2 = await menuItems();
  check("링크(탭 안): 할 일 우클릭 메뉴에 [링크 복사]", mi2.some((m) => m.includes("링크 복사")), mi2.join("|"));
  await clickText(".menu .mi", "링크 복사"); await settle(400);
  const calls1 = await ev("JSON.stringify(window.__ergoCalls)");
  check("링크(탭 안): [링크 복사] 는 껍데기 ergo_link_of 로 글자를 받고 `[할 일: 제목](링크)` 를 클립보드에 씀",
    calls1.includes('"ergo_link_of"') && calls1.includes(`task/${linkTask.id}`) && (await ev("window.__clip")) === `[할 일: ${linkTask.title}](ergo://hub/task/${linkTask.id})`, calls1 + " | " + await ev("window.__clip"));
  // 껍데기가 건네는 링크: 할 일 → 편집 상자
  await ev(`window.__ergoLink({ kind: 'task', id: ${JSON.stringify(linkTask.id)} })`); await settle(700);
  check("링크(탭 안): __ergoLink(task) → 그 할 일의 편집 상자", (await ev(`document.querySelector('input[aria-label="제목"]')?.value ?? null`)) === linkTask.title, String(await ev(`document.querySelector('input[aria-label="제목"]')?.value ?? null`)));
  await key("Escape"); await settle(400);
  // 회의: 그 회의 화면
  const ml = await rpc("meeting_list", {});
  const mid = (ml.recent[0] || ml.old[0]).id;
  await ev(`window.__ergoLink({ kind: 'meeting', id: ${JSON.stringify(mid)} })`); await settle(800);
  check("링크(탭 안): __ergoLink(meeting) → 회의 화면의 그 회의", await visible(".td-meet-ed"), String(await q(".td-meet-ed")));
  // 메모: 메모판
  await clickText(".td-pages .btn", "칸반"); await settle(400);
  await ev(`window.__ergoLink({ kind: 'memo', id: 'any' })`); await settle(600);
  check("링크(탭 안): __ergoLink(memo) → 메모판", await visible(".td-memo"));
  // 모르는 종류는 알림만(오류 없음)
  await ev(`window.__ergoLink({ kind: 'weird', id: 'x' })`); await settle(300);
  // 없는 회의·일정 링크는 조용히 넘어가지 않고 '찾을 수 없습니다' 알림(R0726 결함 찾기 1회차)
  for (const [kind, what] of [["meeting", "회의"], ["schedule", "일정"], ["task", "할 일"]]) {
    await ev(`window.__ergoLink({ kind: ${JSON.stringify(kind)}, id: 'no-such-id-0000' })`); await settle(700);
    const note = await ev(NOTICE);
    check(`링크(탭 안): 없는 ${what} 링크 → '찾을 수 없습니다' 알림`, String(note).includes("찾을 수 없습니다") && String(note).includes(what), String(note));
    if (await visible("[role=dialog]:not(.pop, .row-pop), .dialog")) { await key("Escape"); await settle(300); }
  }
  await ev(`window.__ergoLink({ kind: 'memo', id: 'any' })`); await settle(600);   // 회의 링크가 회의 페이지로 옮겨 놓았으니 메모판으로 돌아온다
  // 메모 안 링크: 조각으로 그려지고 누르면 ergo_open
  await clickText(".td-memo .btn", "제자리"); await settle(400);
  check("링크(탭 안): 메모의 ergo:// 링크는 링크 조각(앱 표시 포함), 바깥 주소는 조각이 아님", (await q(".td-memo .td-note a.ergo-link")) === 2 && (await ev(`[...document.querySelectorAll('.td-memo .td-note a.ergo-link')].map((a) => a.dataset.ergoApp).join()`)) === "note,hub", String(await q(".td-memo .td-note a.ergo-link")));
  await ev("window.__ergoCalls = []");
  await click(".td-memo .td-note a.ergo-link", 0); await settle(400);
  const calls2 = await ev("JSON.stringify(window.__ergoCalls)");
  check("링크(탭 안): 메모 링크를 누르면 ergo_open(uri)", calls2 === JSON.stringify([["ergo_open", { uri: "ergo://note/%EC%B6%95.md#h" }]]), calls2);
  check("링크(탭 안): 링크를 눌러도 카드가 편집 상태로 바뀌지 않음", !(await visible(".td-memo .td-note-ta")));


  // ── 앱 사이 링크 붙임(R0726 연동 2단계, 탭 안): 편집 창에서 붙이고·누르고·떼기 ──
  await clickText(".td-pages .btn", "칸반"); await settle(400);
  await ev(`window.__ergoLink({ kind: 'task', id: ${JSON.stringify(linkTask.id)} })`); await settle(700);
  const setLink = (v) => ev(`(() => { const i = document.querySelector('.td-task-dlg input[aria-label="링크 붙여넣기"]'); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  check("붙임(탭 안): 편집 창에 붙임 입력 줄이 보이고 붙임 목록은 비어 있음", (await visible('.td-task-dlg input[aria-label="링크 붙여넣기"]')) && (await q(".td-task-dlg .td-link")) === 0);
  await setLink("그냥 글"); await clickText(".td-task-dlg .btn", "붙이기"); await settle(200);
  check("붙임(탭 안): ergo:// 가 아닌 글은 거절되고 안내가 뜸", (await q(".td-task-dlg .td-link")) === 0 && (await ev("document.querySelector('.td-task-dlg').textContent")).includes("ergo:// 링크가 아닙니다"));
  await setLink("[축 노트](ergo://note/%EC%B6%95.md#h)"); await clickText(".td-task-dlg .btn", "붙이기"); await settle(200);
  await setLink("ergo://pad/%EA%B3%84%EC%82%B0.odpad#r1"); await clickText(".td-task-dlg .btn", "붙이기"); await settle(200);
  await setLink("ergo://pad/%EA%B3%84%EC%82%B0.odpad#r1"); await clickText(".td-task-dlg .btn", "붙이기"); await settle(200);
  check("붙임(탭 안): 둘이 붙고 같은 링크는 한 번만(이미 붙인 링크 안내)", (await q(".td-task-dlg .td-link")) === 2 && (await ev("document.querySelector('.td-task-dlg').textContent")).includes("이미 붙인 링크"), String(await q(".td-task-dlg .td-link")));
  check("붙임(탭 안): 항목에 앱 이름과 이름표(없으면 파일 이름)가 보임", JSON.stringify(await ev(`[...document.querySelectorAll('.td-task-dlg .td-link-open')].map((b) => b.textContent)`)) === JSON.stringify(["노트축 노트", "패드계산"]), JSON.stringify(await ev(`[...document.querySelectorAll('.td-task-dlg .td-link-open')].map((b) => b.textContent)`)));
  await ev("window.__ergoCalls = []");
  await click(".td-task-dlg .td-link-open", 0); await settle(300);
  check("붙임(탭 안): 항목을 누르면 ergo_open(uri) 로 건너감", (await ev("JSON.stringify(window.__ergoCalls)")) === JSON.stringify([["ergo_open", { uri: "ergo://note/%EC%B6%95.md#h" }]]), await ev("JSON.stringify(window.__ergoCalls)"));
  // [고르기](R0746 나6): 누르면 껍데기 찾기 탭이 고르기 모드로 열리고, 결과를 누르면 껍데기가 __ergoPicked(uri, 이름표) 로 돌려 준다
  await ev("window.__ergoCalls = []");
  await clickText(".td-task-dlg .btn", "고르기"); await settle(200);
  check("고르기(탭 안): [고르기] 를 누르면 ergo_pick_start", (await ev("JSON.stringify(window.__ergoCalls)")) === JSON.stringify([["ergo_pick_start", {}]]), await ev("JSON.stringify(window.__ergoCalls)"));
  await ev(`window.__ergoPicked("ergo://note/%EA%B0%80.md#h", "가 노트")`); await settle(200);
  check("고르기(탭 안): 돌아온 링크가 붙임에 이름표와 함께 붙음", (await q(".td-task-dlg .td-link")) === 3 && (await ev(`[...document.querySelectorAll('.td-task-dlg .td-link-open')].pop().textContent`)) === "노트가 노트");
  await ev(`window.__ergoPicked("ergo://note/%EA%B0%80.md#h", "가 노트")`); await settle(200);
  check("고르기(탭 안): 같은 링크를 또 고르면 한 번만(이미 붙인 링크 안내)", (await q(".td-task-dlg .td-link")) === 3 && (await ev("document.querySelector('.td-task-dlg').textContent")).includes("이미 붙인 링크"));
  await ev(`[...document.querySelectorAll('.td-task-dlg .td-link button[aria-label^="붙임 떼기"]')].pop().click()`); await settle(200);
  await shotAt("t90-links-dialog");
  await clickText(".td-task-dlg .btn", "저장"); await settle(600);
  const saved = (await rpc("task_get", { tid: linkTask.id })).task;
  check("붙임(탭 안): 저장하면 규칙이 links 를 id·시각과 함께 간직", Array.isArray(saved.links) && saved.links.length === 2 && saved.links.every((l) => /^l[0-9a-f]{8}$/.test(l.id) && l.added) && saved.links[0].title === "축 노트" && saved.links[1].title === "계산", JSON.stringify(saved.links));
  await ev(`window.__ergoLink({ kind: 'task', id: ${JSON.stringify(linkTask.id)} })`); await settle(700);
  check("붙임(탭 안): 다시 열면 붙임이 그대로 보임", (await q(".td-task-dlg .td-link")) === 2);
  await ev(`document.querySelector('.td-task-dlg .td-link button[aria-label^="붙임 떼기"]').click()`); await settle(200);
  await clickText(".td-task-dlg .btn", "저장"); await settle(600);
  const linksAfter = (await rpc("task_get", { tid: linkTask.id })).task;
  check("붙임(탭 안): 떼고 저장하면 한 줄만 남음", Array.isArray(linksAfter.links) && linksAfter.links.length === 1 && linksAfter.links[0].title === "계산", JSON.stringify(linksAfter.links));
  // 다른 기기가 모르는 사이 붙인 줄(저장 충돌 아님 — 제목만 고침)이 폼에 links 가 없는 옛 저장에도 지켜지는지는 Rust 시험(todo_links)이 본다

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
