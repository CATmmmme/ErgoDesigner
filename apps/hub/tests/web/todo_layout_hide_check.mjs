// 할 일 달력 '메모판 숨기기' 화면 시험(사용자 2026-12-18, 0.1.6) — 칸 머리 우클릭 메뉴의 `메모판 숨기기`·`메모판 보이기`·`기본 배치로`가 진짜 규칙 서버(todo_serve)의
// `layout_*` 명령을 불러 칸을 없애고 되살리는지, 숨김이 설정(`calendar_layout.hidden`)에 남아 앱을 다시 켜도 이어지는지(`?persist` 가 끄고 켬을 흉내) 본다.
// 시험 이름은 Rust 시험(`tools::todo::layout::tests`)과 같게 `regression_`(고친 동작 지킴)·`edge_`(깨진 값·좁은 창)·`golden_`(기본 흐름)로 붙인다.
// 사용: node tests/web/todo_layout_hide_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/todo_layout_hide_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }

const { rpc, route, stop } = startTodoServe(serveBin, "drawbom-todo-hide-data-");
const mocks = ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`);
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-todo-hide-", mocks });
const { send, ev, size, clickAt, click, clickText, waitFor, consoleErrors, shot } = A;

const q = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const T = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);
const rectOf = (sel, text = null) => ev(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0 ${text ? `&& e.textContent.includes(${JSON.stringify(text)})` : ""})[0]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, l: r.left, t: r.top, w: r.width, h: r.height, r: r.right, b: r.bottom }; })()`);
const paneRect = (key) => ev(`(() => { const e = document.querySelector('.td-pane[data-pane=${key}]'); if (!e || e.hidden || e.getBoundingClientRect().width <= 0) return null; const r = e.getBoundingClientRect(); return { l: Math.round(r.left), t: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) }; })()`);
const layoutSetting = () => ev("JSON.stringify(window.__settings.todo?.calendar_layout ?? null)").then((s) => JSON.parse(s));
const persisted = () => ev(`JSON.parse(localStorage.getItem("mock.hub.persist") || "{}").settings?.todo?.calendar_layout ?? null`);
const settle = (ms = 350) => sleep(ms);
const titles = () => T(".td-pane-title").then((l) => l.join("|"));
const ALL4 = "날짜 없음|메모판|그날 목록", NO_NOTES = "날짜 없음|그날 목록";   // 달력 칸은 제목 줄이 없다 — 도구 줄의 "2026년 11월" 이 제목 줄 노릇

async function openTodo(query = "") {
  await send("Page.navigate", { url: base + query });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  if ((await q(".t-todo")) === 0) {   // 끄고 켠 뒤에는 열어 둔 탭이 되살아난다 — 또 열면 둘째 인스턴스(설정 칸이 다름)가 된다
    await click(".head button[data-opener]");
    await click(".toolbox [data-tool=todo]");
  }
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await sleep(300);
  await clickText(".td-pages .btn", "달력"); await settle(800);
}
/** 칸 머리를 오른쪽 눌러 메뉴를 열고 글자들을 돌려준다 */
async function headMenu(title) {
  const r = await rectOf(title === "달력" ? ".td-cal-title" : ".td-pane-title", title === "달력" ? null : title); await clickAt(r.x, r.y, "right"); await settle(250);
  return T(".menu .mi");
}
async function pick(title, item) { await headMenu(title); await clickText(".menu .mi", item); await settle(800); }
/** 겹침·넘침 — 보이는 칸끼리 겹치지 않고 할 일 화면 안에 있다 */
const audit = () => ev(`(() => {
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && !e.closest('[hidden]'); };
  const out = [], host = document.querySelector('.t-todo'), hr = host.getBoundingClientRect();
  const panes = [...document.querySelectorAll('.td-pane')].filter(vis).map((p) => [p.dataset.pane, p.getBoundingClientRect()]);
  for (let i = 0; i < panes.length; i++) {
    const a = panes[i][1]; if (a.right > hr.right + 1 || a.bottom > hr.bottom + 1 || a.left < hr.left - 1) out.push('칸이 화면 밖: ' + panes[i][0]);
    for (let j = i + 1; j < panes.length; j++) { const b = panes[j][1]; if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) out.push('칸 겹침: ' + panes[i][0] + ' / ' + panes[j][0]); }
  }
  return out;
})()`);

try {
  await size(1360, 860);
  // 지어낸 자료: 할 일 하나(첫 화면이 카드를 기다린다) + 메모 둘
  const st = await rpc("state");
  const r1 = await rpc("save_form", { form: { title: "숨김 시험 할 일", cid: st.board.columns[0].id, priority: 2 } });
  if (!r1.ok) throw new Error("씨앗 할 일 실패");
  await rpc("memo_new", { x: 40, y: 40, body: "숨겨도 남는 메모 하나" });
  await rpc("memo_new", { x: 240, y: 40, body: "숨겨도 남는 메모 둘" });
  const memosBefore = (await rpc("memo_list", {})).items.length;

  // ───────── golden_: 기본 흐름 — 숨김 → 남은 칸이 자리를 채움 → 보이기 → 원래 자리 ─────────
  await openTodo("?persist");
  check("golden_ 처음에는 네 칸이 모두 보임", (await titles()) === ALL4 && (await q(".td-pane:not([hidden])")) === 4, await titles());
  check("golden_ 기본 설정은 숨긴 칸이 없음", JSON.stringify((await layoutSetting())?.hidden ?? []) === "[]", JSON.stringify(await layoutSetting()));
  const items0 = await headMenu("달력");
  check("golden_ 칸 머리 우클릭 메뉴: 접기 · 메모판 숨기기 · 기본 배치로", items0.join("|") === "접기|메모판 숨기기|기본 배치로", items0.join("|"));
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape" }); await settle(300);
  const before = { und: await paneRect("undated"), cal: await paneRect("calendar"), day: await paneRect("day"), notes: await paneRect("notes") };
  await pick("달력", "메모판 숨기기");
  check("golden_ 숨기면 메모판 칸이 없어지고 셋만 남음", (await titles()) === NO_NOTES && (await paneRect("notes")) === null, await titles());
  const hid = { und: await paneRect("undated"), cal: await paneRect("calendar"), day: await paneRect("day") };
  check("golden_ 날짜 없음 칸이 메모판 자리까지 늘어남(달력과 같은 높이)", hid.und.h > before.und.h + 40 && Math.abs(hid.und.h - hid.cal.h) <= 1, JSON.stringify({ before: before.und, hid: hid.und, cal: hid.cal }));
  check("golden_ 그날 목록 칸은 그대로", JSON.stringify(hid.day) === JSON.stringify(before.day), JSON.stringify({ a: before.day, b: hid.day }));
  check("golden_ 숨김이 설정 `calendar_layout.hidden` 에 저장", JSON.stringify((await layoutSetting())?.hidden) === '["notes"]', JSON.stringify(await layoutSetting()));
  check("golden_ 숨긴 칸은 접기·펴기 단추도 화면에 없음", (await T(".td-fold")).length === 3, (await T(".td-fold")).join());
  await shot("t-hide-notes");
  const items1 = await headMenu("날짜 없음");
  check("golden_ 숨긴 뒤 메뉴는 `메모판 보이기`", items1.join("|") === "접기|메모판 보이기|기본 배치로", items1.join("|"));
  await clickText(".menu .mi", "메모판 보이기"); await settle(800);
  check("golden_ 보이기 → 네 칸·옛 자리로 돌아옴", (await titles()) === ALL4 && JSON.stringify(await paneRect("undated")) === JSON.stringify(before.und) && JSON.stringify(await paneRect("notes")) === JSON.stringify(before.notes), JSON.stringify({ before: before.und, now: await paneRect("undated") }));
  check("golden_ 보이면 설정의 hidden 이 빔", JSON.stringify((await layoutSetting())?.hidden) === "[]", JSON.stringify(await layoutSetting()));
  check("golden_ 메모판 칸 머리 우클릭에도 `메모판 숨기기`", (await headMenu("메모판")).includes("메모판 숨기기"));
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape" }); await settle(300);

  // ───────── golden_: 제목 줄 없는 달력 칸 — 도구 줄로 접고 펴고 옮긴다 ─────────
  await click(".td-cal-bar .td-fold"); await settle(700);
  check("golden_ 달력 줄의 [−] 로 접으면 '달력' 머리가 남음", (await titles()) === `달력|${ALL4}` && !(await q(".td-cal-box")).toString().match(/^0$/) && JSON.stringify((await layoutSetting())?.collapsed) === '["calendar"]', `${await titles()} ${JSON.stringify(await layoutSetting())}`);
  check("golden_ 접은 채 겹침·넘침 없음", (await audit()).length === 0, (await audit()).join("; "));
  await click(".td-pane[data-pane=calendar] .td-pane-head .td-fold"); await settle(700);
  check("golden_ [+] 로 펴면 처음 자리로, 제목은 다시 없음", (await titles()) === ALL4 && JSON.stringify(await paneRect("calendar")) === JSON.stringify(before.cal), await titles());
  const ct = await rectOf(".td-cal-title"), dy = await paneRect("day");
  await A.drag(ct.x, ct.y, dy.l + dy.w - 12, dy.t + dy.h / 2); await settle(900);
  check("golden_ 도구 줄을 끌면 달력 칸이 옮겨짐", (await paneRect("calendar")).l > (await paneRect("day")).l && (await audit()).length === 0, JSON.stringify(await paneRect("calendar")));
  await pick("달력", "기본 배치로");
  check("golden_ 기본 배치로 → 처음 자리", JSON.stringify(await paneRect("calendar")) === JSON.stringify(before.cal), JSON.stringify(await paneRect("calendar")));

  // ───────── regression_: 메모 자료 그대로 · 접기와 같이 · 다시 켜도 유지 · 기본 배치로 ─────────
  await pick("메모판", "메모판 숨기기");
  check("regression_ 메모판 칸 머리 메뉴로도 숨겨짐", (await titles()) === NO_NOTES, await titles());
  check("regression_ 숨겨도 메모 자료는 그대로(규칙 서버 메모 수)", (await rpc("memo_list", {})).items.length === memosBefore && memosBefore === 2, String((await rpc("memo_list", {})).items.length));
  await clickText(".td-pages .btn", "메모"); await settle(700);
  check("regression_ 숨겨도 메모 화면은 그대로(카드 둘)", (await q(".td-memo .td-note")) === 2, String(await q(".td-memo .td-note")));
  await clickText(".td-pages .btn", "달력"); await settle(700);
  check("regression_ 다른 화면에 갔다 와도 숨김 그대로", (await titles()) === NO_NOTES, await titles());
  // 접기는 숨김과 따로 — 숨긴 채 날짜 없음을 접었다 펴도 숨김이 유지
  const hd = await rectOf(".td-pane-title", "날짜 없음");
  await clickAt(hd.x, hd.y, "right"); await clickText(".menu .mi", "접기"); await settle(700);
  check("regression_ 숨긴 채 접으면 접힘만 바뀜(숨김 유지)", JSON.stringify((await layoutSetting())?.collapsed) === '["undated"]' && JSON.stringify((await layoutSetting())?.hidden) === '["notes"]' && (await q(".td-pane.closed")) === 1, JSON.stringify(await layoutSetting()));
  await pick("날짜 없음", "펼치기");
  check("regression_ 펴면 접힘이 풀림", JSON.stringify((await layoutSetting())?.collapsed) === "[]", JSON.stringify(await layoutSetting()));
  // 칸 끌어 붙이기도 숨김을 건드리지 않는다(날짜 없음 머리를 그날 목록 왼쪽 가장자리로)
  const hs = await rectOf(".td-pane-title", "날짜 없음"), dr = await paneRect("day");
  await A.drag(hs.x, hs.y, dr.l + 12, dr.t + dr.h / 2); await settle(900);
  check("regression_ 칸을 끌어 옮겨도 숨김 유지·세 칸", JSON.stringify((await layoutSetting())?.hidden) === '["notes"]' && (await q(".td-pane:not([hidden])")) === 3, `${await titles()} ${JSON.stringify(await layoutSetting())}`);
  check("regression_ 옮긴 뒤에도 겹침·넘침 없음", (await audit()).length === 0, (await audit()).join("; "));
  await pick("그날 목록", "기본 배치로");   // 끌기로 바뀐 배치도 되돌리며 보이게
  check("regression_ 기본 배치로 → 메모판도 다시 보임·hidden 비어 있음", (await titles()) === ALL4 && JSON.stringify((await layoutSetting())?.hidden) === "[]", `${await titles()} ${JSON.stringify(await layoutSetting())}`);
  check("regression_ 기본 배치로 → 칸 자리가 처음과 같음", JSON.stringify(await paneRect("undated")) === JSON.stringify(before.und) && JSON.stringify(await paneRect("notes")) === JSON.stringify(before.notes), JSON.stringify(await paneRect("undated")));

  await pick("달력", "메모판 숨기기");
  const saved = await persisted();
  check("regression_ 숨김이 앱 저장 자리에 적힘(끄고 켜기 전)", JSON.stringify(saved?.hidden) === '["notes"]', JSON.stringify(saved));
  await openTodo("?persist");   // 앱을 끄고 다시 켠 것
  check("regression_ 앱을 다시 켜도 메모판은 숨겨진 채", (await titles()) === NO_NOTES && (await paneRect("notes")) === null, await titles());
  check("regression_ 다시 켠 뒤 남은 칸이 자리를 채움", Math.abs((await paneRect("undated")).h - (await paneRect("calendar")).h) <= 1, JSON.stringify(await paneRect("undated")));
  await pick("그날 목록", "메모판 보이기");
  await openTodo("?persist");
  check("regression_ 보이기도 다시 켠 뒤 이어짐", (await titles()) === ALL4, await titles());
  check("regression_ 메모 자료는 끄고 켜도 그대로", (await rpc("memo_list", {})).items.length === memosBefore);

  // ───────── edge_: 옛 설정·깨진 값·좁은 창·큰 글자 ─────────
  const setSaved = (layout) => ev(`(() => { const s = JSON.parse(localStorage.getItem("mock.hub.persist")); s.settings.todo = { ...(s.settings.todo || {}), calendar_layout: ${JSON.stringify(layout)} }; localStorage.setItem("mock.hub.persist", JSON.stringify(s)); Storage.prototype.setItem = () => {}; })()`);   // 떠나는 옛 화면이 저장 값을 다시 덮지 못하게 잠근다(새 문서는 새 Storage)
  const tree = (await layoutSetting()).tree;
  await setSaved({ tree, collapsed: [] });   // 0.1.5 이하가 쓰던 꼴(hidden 칸 없음)
  await openTodo("?persist");
  check("edge_ (시험 준비) 넣어 둔 옛 꼴 설정을 앱이 그대로 읽음", JSON.stringify(await layoutSetting()) === JSON.stringify({ tree, collapsed: [] }), JSON.stringify(await layoutSetting()));
  check("edge_ 옛 설정(hidden 칸 없음)은 네 칸이 모두 보임", (await titles()) === ALL4, await titles());
  for (const [label, bad] of [["문자열", "notes"], ["메모판 밖 칸 이름", ["calendar", "day", "undated"]], ["숫자·null 섞임", [1, null, "x"]], ["null", null]]) {
    await setSaved({ tree, collapsed: [], hidden: bad });
    await openTodo("?persist");
    check(`edge_ (시험 준비) 깨진 hidden(${label}) 을 앱이 읽음`, JSON.stringify((await layoutSetting())?.hidden) === JSON.stringify(bad), JSON.stringify(await layoutSetting()));
    check(`edge_ 깨진 hidden(${label})은 숨기지 않음 — 네 칸`, (await titles()) === ALL4, `${await titles()} ${JSON.stringify(await layoutSetting())}`);
  }
  await setSaved({ tree: { axis: "v", a: "calendar" }, collapsed: [], hidden: ["notes"] });   // 깨진 나무 + 숨김: 기본 배치로 돌아가되 숨김은 지킴
  await openTodo("?persist");
  check("edge_ (시험 준비) 깨진 나무 설정을 앱이 읽음", JSON.stringify((await layoutSetting())?.tree) === '{"axis":"v","a":"calendar"}', JSON.stringify(await layoutSetting()));
  check("edge_ 나무가 깨져도 숨김은 지키고 칸 셋이 놓임", (await titles()) === NO_NOTES && (await audit()).length === 0, `${await titles()} ${(await audit()).join("; ")} ${JSON.stringify(await layoutSetting())}`);
  await pick("달력", "메모판 보이기");
  await pick("달력", "메모판 숨기기");
  for (const [w, h] of [[900, 600], [760, 520]]) {
    await size(w, h); await settle(700);
    check(`edge_ 숨긴 채 ${w}×${h}: 칸이 서로 겹치거나 밖으로 나가지 않음`, (await audit()).length === 0 && (await titles()) === NO_NOTES, `${(await audit()).join("; ")} ${await titles()}`);
  }
  await ev(`document.documentElement.style.setProperty('--k', '1.6')`); await settle(500);
  check("edge_ 숨긴 채 글자 160%: 겹침·넘침 없음", (await audit()).length === 0, (await audit()).join("; "));
  await ev(`document.documentElement.style.setProperty('--k', '1')`);
  await size(1360, 860); await settle(500);
  await pick("달력", "메모판 보이기");
  check("edge_ 창 크기를 바꾼 뒤에도 보이기가 네 칸·겹침 없음", (await titles()) === ALL4 && (await audit()).length === 0, `${await titles()} ${(await audit()).join("; ")}`);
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
