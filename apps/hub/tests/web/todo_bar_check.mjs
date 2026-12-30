// 할 일 메뉴 줄(web/js/tools/todo/bar.js) — 어느 페이지에서나 탭 줄 아래 같은 자리의 한 줄인지, 칸이 좁으면 줄을 늘리지 않고 차례로 접히는지, 접힌 모습에서도 모든 페이지·필터·새 할 일에 닿는지,
// 시계가 탭 줄에서 탭·단추와 겹치지 않는지, 다른 탭·화면 나누기·창 끌기가 그대로인지 실제 마우스 입력으로 본다. 값은 모두 지어낸 것.
// 사용: node tests/web/todo_bar_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/todo_bar_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const { rpc, route, stop } = startTodoServe(serveBin);
const cols = (await rpc("state")).board.columns.map((c) => c.id);   // 오늘 = 2026-11-18(todo_serve.mjs)
for (const [title, due] of [["지난달 정산", "2026-10-30"], ["오늘 청소", "2026-11-18"]]) await rpc("save_form", { form: { title, cid: cols[0], priority: "normal", start: "", due, note: "", label: "green" } });

const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-todo-bar-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "tags", "todo"].map((k) => `mock_${k}.js`) });
const { send, ev, shot, size, click, clickText, clickAt, mouse, drag, center, waitFor, visible, consoleErrors } = A;
const settle = (ms = 500) => sleep(ms);
const T = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => e.getBoundingClientRect().width > 0).map((e) => e.textContent.trim())`);
const OTHERS = ["drawing_index", "bom_compare", "bom_check", "dwg_edit", "drawing_path", "shortcuts"];

/** 메뉴 줄의 모습: h = 줄 높이 · pages = 줄에 있는 보기 단추 · filter = 필터가 줄에 · up = 시계가 탭 줄에 · body = 칸 위 끝에서 본문까지 · pos = 단추마다의 자리 · bad = 겹치거나 삐져나온 것 */
const look = () => ev(`(() => {
  const head = document.querySelector('.t-todo .td-head'), pane = head.closest('.pane'), bar = pane.querySelector('.tabbar'), p = pane.getBoundingClientRect(), b = bar.getBoundingClientRect(), vis = (e) => e.getClientRects().length > 0;
  const ck = [...document.querySelectorAll('.td-ck')].find(vis), float = ck?.dataset.pos === 'float';   // 앱 안 떠 있는 시계는 사용자가 놓은 자리
  const btns = [...head.querySelectorAll('.btn')].filter((e) => vis(e) && !ck?.contains(e));
  const items = [...btns, ...[...bar.children].filter((e) => !e.matches('.grow') && vis(e)), ...(ck && !float ? [ck] : [])].map((e) => [e.matches('.tabs') ? '탭들' : e === ck ? '시계' : e.textContent.trim().slice(0, 12), e.getBoundingClientRect()]);
  const bad = [];
  items.forEach(([n, r], i) => { if (r.left < p.left - 1 || r.right > p.right + 1) bad.push(n + ' 칸 밖');
    for (const [m, q] of items.slice(i + 1)) if (Math.min(r.right, q.right) - Math.max(r.left, q.left) > 1 && Math.min(r.bottom, q.bottom) - Math.max(r.top, q.top) > 1) bad.push(n + '/' + m); });
  const c = ck?.getBoundingClientRect(), up = !!ck && !float && c.top >= b.top - 1 && c.bottom <= b.bottom + 1, hr = head.getBoundingClientRect();
  if (Math.abs(hr.top - b.bottom) > 3) bad.push('메뉴 줄이 탭 줄 바로 아래가 아님');
  return { h: Math.round(hr.height), pages: [...head.querySelectorAll('.td-pages .btn')].filter(vis).map((e) => e.textContent.trim()).join('|'), filter: !!head.querySelector('.td-filter'), up, date: !!ck && vis(ck.querySelector('.ck-date')),
    body: Math.round(document.querySelector('.t-todo .td-body').getBoundingClientRect().top - p.top), tabsW: Math.round(bar.querySelector('.tabs').getBoundingClientRect().width),
    popAt: (({ left, right }) => [Math.round(left), Math.round(right)])(head.querySelector('.pop-btn').getBoundingClientRect()),
    pos: Object.fromEntries(btns.map((e) => { const r = e.getBoundingClientRect(); return [e.textContent.trim(), [Math.round(r.left), Math.round(r.top)]]; })), bad: [...new Set(bad)].join(', ') };
})()`);
const open = async (seed = {}, w = 1640) => {
  await size(w, 860);
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await ev(`window.__settings.todo = ${JSON.stringify({ filters: [{ id: "a", name: "집", tags: ["green"], untagged: false }], filter_active: "", ...seed })}`);
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await settle(900);
};
/** 도구를 새 탭으로 열고 할 일 탭으로 돌아온다 */
const addTab = async (tool) => { await click(".head button[data-opener]"); await click(`.toolbox [data-tool=${tool}]`); await settle(400); await clickText(".tabbar .tab .tx", "할 일"); await settle(400); };

try {
  // ───────── 넓을 때: 한 줄에 모두 ─────────
  await open();
  const a = await look();
  check("1640px: 메뉴는 탭 줄 바로 아래 한 줄(36px 이하), 본문까지 84px 이하", a.h <= 36 && a.body <= 84, JSON.stringify(a));
  check("1640px: 페이지 다섯과 필터가 모두 줄에, 시계는 날짜까지 탭 줄에", a.pages === "칸반|달력|일정|회의|메모" && a.filter && a.up && a.date, JSON.stringify(a));
  check("1640px: 겹치거나 삐져나온 것 없음", !a.bad, a.bad);
  await shot("b01-wide");
  await click(".td-head [data-late]"); await settle();
  const a2 = await look();
  check("[지난 것] 을 켜도 모습과 높이 그대로, 겹침 없음", a2.pages === a.pages && a2.filter && a2.body === a.body && !a2.bad && (await T(".td-head .td-late-act")).join() === "모두 완료", JSON.stringify(a2));
  await click(".td-head [data-late]"); await settle();

  // ───────── 페이지를 바꿔도 단추가 움직이지 않는다 ─────────
  const goPage = async (name) => {
    if ((await T(".td-head .td-pages .btn")).includes(name)) await clickText(".td-head .td-pages .btn", name);
    else { await click(".t-todo .pop-btn"); await settle(150); await clickText(".pop .td-pages .btn", name); }
    await settle(700);
  };
  const stays = async (w, want) => {
    await size(w, 860); await settle(); await goPage("칸반");
    const base0 = await look(), moved = [];
    check(`${w}px: 시작 모습`, want(base0) && !base0.bad, JSON.stringify(base0));
    for (const name of ["달력", "일정", "회의", "메모", "휴지통", "보드 설정"]) {
      await goPage(name);
      const l = await look();
      if (l.bad || l.body !== base0.body || l.pages !== base0.pages) moved.push(`${name}: ${l.bad} 본문 ${l.body} ${l.pages}`);
      for (const [t, at] of Object.entries(base0.pos)) if (l.pos[t] && String(l.pos[t]) !== String(at)) moved.push(`${name}: ${t} ${at}→${l.pos[t]}`);
      for (const t of ["+ 새 할 일"]) if (!l.pos[t]) moved.push(`${name}: ${t} 없음`);
      if (String(l.popAt) !== String(base0.popAt)) moved.push(`${name}: 메뉴 단추 ${base0.popAt}→${l.popAt}`);
    }
    check(`${w}px: 여섯 페이지로 바꿔도 단추·본문 자리 그대로`, !moved.length, moved.join(" / "));
  };
  await stays(1640, (l) => l.filter && l.pages.includes("메모"));
  await shot("b01-page-board");
  await stays(820, (l) => l.filter && !l.pages.includes("메모"));
  await size(1640, 860); await settle(); await goPage("칸반"); await click(".td-head [data-late]"); await settle();
  await stays(1640, (l) => "모두 완료" in l.pos); await goPage("칸반"); await click(".td-head [data-late]"); await settle();
  await clickText(".td-head .td-chip", "집"); await settle();
  await stays(620, (l) => !l.filter && l.pages.includes("|") && "필터: 집 ▾" in l.pos);
  await size(1640, 860); await settle(); await goPage("칸반"); await clickText(".td-head .td-chip", "전체"); await settle(); await goPage("달력");
  check("달력: 켜진 단추 말고는 '달력' 제목이 없음", !(await T(".td-pane-title")).includes("달력"), (await T(".td-pane-title")).join("|"));
  await shot("b01-calendar"); await goPage("칸반");

  // 창 끌기: 탭 줄의 시계 왼쪽 빈 곳은 탭 줄 빈칸 그대로
  await ev("window.__calls.length = 0");
  const gap = await center(".tabbar > .grow");
  await mouse("mouseMoved", gap.x - gap.w / 4, gap.y); await mouse("mousePressed", gap.x - gap.w / 4, gap.y); await mouse("mouseReleased", gap.x - gap.w / 4, gap.y); await sleep(100);
  check("시계 자리의 빈 곳을 누르면 창 끌기", gap.w > 20 && (await ev("window.__calls.filter((c) => c === 'win_drag').length")) === 1);

  // ───────── 탭이 늘어남: 메뉴는 그대로, 탭 줄에서는 시계의 날짜가 접히고 탭들이 준다 ─────────
  await size(1000, 860); await settle();
  const seen = [await look()];
  for (const t of OTHERS) { await addTab(t); seen.push(await look()); }
  check("탭을 여섯 더 열어도 메뉴 줄은 그대로", seen.every((s) => s.pages === seen[0].pages && s.filter === seen[0].filter && s.h === a.h && s.body === a.body), JSON.stringify(seen.map((s) => [s.pages, s.filter, s.h, s.body])));
  check("탭이 늘 때마다 겹침·삐져나옴 없음, 시계는 탭 줄에", seen.every((s) => !s.bad && s.up), seen.map((s) => `${s.up} ${s.bad}`).join(" / "));
  check("자리가 모자라면 시계의 날짜가 접힘", seen[0].date && !seen.at(-1).date, JSON.stringify(seen.map((s) => s.date)));
  check("탭들이 굴림으로 줄어도 지금 탭은 보임", await ev("(() => { const s = document.querySelector('.tab[aria-selected=true]').getBoundingClientRect(), t = document.querySelector('.tabs').getBoundingClientRect(); return s.left >= t.left - 1 && s.left < t.right - 20; })()"));
  await shot("b02-tabs");

  // ───────── 칸이 좁아짐: 두 줄이 아니라 메뉴가 줄어든다 ─────────
  const rank = (s) => (s.pages.includes("메모") ? 0 : s.filter ? 1 : s.pages.includes("|") ? 2 : 3), narrow = [];
  for (const w of [1640, 1200, 1000, 860, 740, 620, 540, 460, 400]) { await size(w, 860); await settle(350); narrow.push({ w, ...(await look()) }); }
  check("좁아질 때 줄기만 하고 끝에는 [칸반 ▾] 하나로", narrow.every((s, i) => !i || rank(s) >= rank(narrow[i - 1])) && narrow.at(-1).pages === "칸반 ▾", narrow.map((s) => `${s.w}: ${s.pages}${s.filter ? "+필터" : ""}`).join("  →  "));
  check("시계가 탭 줄에 있는 동안 메뉴는 늘 한 줄, 겹침 없음", narrow.every((s) => !s.bad && (!s.up || s.h === a.h)), JSON.stringify(narrow.map((s) => [s.w, s.up, s.h, s.bad])));

  // 줄어든 모습에서도 다 닿는다
  await click(".td-head .td-pages .btn"); await settle(200);
  check("[칸반 ▾]: 페이지 다섯", (await T(".menu .mi")).map((t) => t.replace("✓", "")).join("|") === "칸반|달력|일정|회의|메모", (await T(".menu .mi")).join("|"));
  await clickText(".menu .mi", "달력"); await settle(900);
  const f = await look();
  check("거기서 달력으로 바뀌고 단추 이름도 [달력 ▾]", (await visible(".td-cal-box")) && f.pages === "달력 ▾" && !f.bad, JSON.stringify(f));
  await click(".t-todo .pop-btn"); await settle(200);
  check("[메뉴 ▾] 안에 필터·회의·메모·휴지통", (await visible(".pop .td-filter")) && (await T(".t-todo .pop .td-pages .btn")).join("|") === "회의|메모|휴지통|보드 설정", (await T(".t-todo .pop .td-pages .btn")).join("|"));
  await clickText(".pop .td-filter .td-chip", "집"); await settle();
  check("메뉴 안 필터를 켜면 단추에 이름, 겹침 없음", (await T(".t-todo .pop-btn")).join() === "필터: 집 ▾" && !(await look()).bad, (await T(".t-todo .pop-btn")).join());
  await clickText(".pop .td-filter .td-chip", "전체"); await settle();
  await clickAt(200, 800); await settle(200);
  await click(".td-head .btn.pri"); await settle();
  check("[+] 로 새 할 일 창", await visible(".t-todo-dlg"));
  await ev("document.activeElement?.blur()"); await clickText(".dialog .btn", "취소"); await settle(300);

  // ───────── 다른 탭: 할 일 단추가 남지 않는다 ─────────
  await size(1360, 860); await settle();
  await clickText(".tabbar .tab .tx", "BOM 비교"); await settle();
  check("다른 탭을 보면 메뉴와 시계가 사라지고 탭들이 제 폭으로", !(await visible(".t-todo .td-head")) && !(await visible(".td-ck")) && (await ev("getComputedStyle(document.querySelector('.pane.left .tabbar > .grow')).minWidth")) === "0px");
  await clickText(".tabbar .tab .tx", "할 일"); await settle();

  // ───────── 넓어지면 돌아온다 ─────────
  await size(2400, 860); await settle();
  const w = await look();
  check("창이 넓어지면 페이지 다섯과 필터가 다시 줄에", w.pages === "칸반|달력|일정|회의|메모" && w.filter && w.up && w.h === a.h && !w.bad, JSON.stringify(w));

  // ───────── 화면 나누기 ─────────
  await size(1900, 860); await clickText(".head button", "화면 분할"); await settle(700);
  if (!(await visible(".t-todo"))) { await clickText(".tabbar .tab .tx", "할 일"); await settle(700); }
  const s1 = await look();
  check("나눈 칸에서도 한 줄·겹침 없음", s1.up && s1.h === a.h && !s1.bad, JSON.stringify(s1));
  const side = await ev("document.querySelector('.t-todo').closest('.pane').dataset.side"), to = side === "left" ? "right" : "left";
  const tab = await ev("(() => { const t = [...document.querySelectorAll('.tab')].find((e) => e.textContent.includes('할 일')); t.scrollIntoView({ inline: 'nearest' }); const r = t.getBoundingClientRect(); return { x: r.left + 20, y: r.top + r.height / 2 }; })()"), dst = await center(`.pane.${to} .stage`);
  await drag(tab.x, tab.y, dst.x, dst.y); await settle(700);
  const s2 = await look();
  check("탭을 다른 칸으로 옮기면 시계도 그 칸의 탭 줄로", (await ev("document.querySelector('.t-todo').closest('.pane').dataset.side")) === to && s2.up && !s2.bad, JSON.stringify(s2));
  await shot("b03-split");

  // ───────── 고정해 둔 메뉴 ─────────
  await open({ menu_pinned: true }, 1360);
  const under = () => ev("(() => { const p = document.querySelector('.t-todo .pop').getBoundingClientRect(), b = document.querySelector('.t-todo .pop-btn').getBoundingClientRect(); return p.width > 0 && Math.abs(p.right - b.right) < 2 && p.top >= b.bottom; })()");
  const u0 = await under(); await size(1200, 860); await settle();
  check("고정해 띄워 둔 메뉴가 단추를 따라감", u0 && (await under()));

  // ───────── 시계 자리 ─────────
  for (const [name, seed] of [["크게(1.5배)", { clock_pos: "tr", clock_scale: 1.5 }], ["단추 줄 보임", { clock_pos: "tr", clock_controls_moved: true, clock_controls_hidden: false }], ["아날로그", { clock: "analog", clock_pos: "tr" }], ["앱 안 떠 있는 창이 줄 오른쪽을 덮음", { clock_pos: "float", clock_float: { x: 1000, y: 56, bg: "clear" } }]]) {
    await open(seed, 1500);
    const l = await look();
    check(`시계 ${name}: 메뉴 한 줄·겹침 없음`, l.h === a.h && (l.up || seed.clock_pos !== "tr") && !l.bad, JSON.stringify(l));
    await shot(`b04-clock-${name.slice(0, 3).replace(/\W/g, "_")}`);
  }

  // ───────── 탭 줄에 시계 자리가 없는 폭: 시계가 메뉴 줄로 내려온다 ─────────
  await open({ clock_pos: "tr" }, 1500); await size(400, 860); await settle(900);
  const n = await look();
  check("탭 하나 자리도 안 남는 폭(400)에서는 시계가 메뉴 쪽으로, 겹침 없음", !n.up && !n.bad, JSON.stringify(n));
  await shot("b05-narrow");
  await size(1500, 860); await settle(900);
  const back = await look();
  check("다시 넓히면 시계는 탭 줄로, 메뉴는 한 줄", back.up && back.h === a.h && !back.bad, JSON.stringify(back));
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
