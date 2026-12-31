// 위쪽 메뉴는 어느 도구·페이지·칸에서나 한 줄(사용자 2026-12-30 "다른 곳도 괜히 두 줄 만들지 않게") — 도구마다 칸 폭을 넓은 데서 좁은 데까지 바꿔 가며
// ① 도구 줄(LINES)이 줄을 바꾸지 않는지 ② 단추·칸이 잘리거나 겹치지 않는지 ③ 접힌 것이 [⋯]·뜨는 메뉴 안에 모두 남아 있는지 ④ 페이지 이름을 칸 제목으로 되풀이하지 않는지 잰다.
// 새 도구 줄을 만들면 LINES 에 넣는다. 값은 모두 지어낸 것.
// 사용: node tests/web/one_line_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로> [--measure: 통과·실패 없이 잰 값만 | --shot: 캡처도] [화면 이름]
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin, flag, only = ""] = process.argv.slice(2);   // only = 이 이름이 든 화면만
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/one_line_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const measure = flag === "--measure";
const { rpc, route, stop } = startTodoServe(serveBin);
const cols = (await rpc("state")).board.columns.map((c) => c.id);
await rpc("save_form", { form: { title: "오늘 청소", cid: cols[0], priority: "normal", start: "", due: "2026-11-18", note: "", label: "green" } });

const T = await launch(chrome, outDir, { only: true, route, profilePrefix: "drawbom-one-line-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "tags", "todo"].map((m) => `mock_${m}.js`) });
const { A, base, check, results, close } = T;
const { send, ev, shot, size, click, clickText, clickAt, waitFor, consoleErrors } = A;

/** 도구 줄 — 이 안의 단추·칸은 한 줄에 놓인다 */
const LINES = ".one-line, .sc-cat-head, .t-dwg-edit > .bk-bar, .td-head, .td-day-foot, .td-pane-head";

/** 보이는 도구 줄마다 [이름, 폭, 줄 수, 문제] — 줄 수 = 자식들의 세로 자리가 몇 번 바뀌는가 */
const look = () => ev(`(() => {
  const host = document.querySelector('.tool-host:not([hidden])'), out = [];
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
  for (const L of host.querySelectorAll(${JSON.stringify(LINES)})) {
    if (!vis(L) || L.closest('.pop, .row-pop, .td-probe, .row-probe')) continue;
    const box = L.getBoundingClientRect(), bad = [];
    const leaf = [...L.querySelectorAll('button, input, select, label, span, h2, b, div')].filter((e) => vis(e) && (e.textContent.trim() || e.matches('input, select')) && !e.closest('.pop, .td-ck') && !(e.parentElement.closest('button, label, select') && L.contains(e.parentElement.closest('button, label, select'))) && ![...e.children].some((c) => c.matches('button, input, select, label, span, h2, b, div') && !e.matches('button, label, select')));
    const rs = leaf.map((e) => [(e.textContent.trim() || e.getAttribute('aria-label') || e.className).slice(0, 14), e.getBoundingClientRect(), e]).sort((a, b) => a[1].top - b[1].top);
    let rows = rs.length ? 1 : 0, bottom = rs[0]?.[1].bottom ?? 0;
    for (const [, r] of rs) { if (r.top >= bottom - 3) { rows++; bottom = r.bottom; } else bottom = Math.max(bottom, r.bottom); }
    for (const [n, r, e] of rs) {
      if (r.right > box.right + 1 || r.left < box.left - 1) bad.push(n + ' 줄 밖');
      if (e.matches('button, label') && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis') bad.push(n + ' 글자 잘림');
      if (r.bottom > box.bottom + 1 || r.top < box.top - 1) bad.push(n + ' 위아래로 나감');
      const fs = parseFloat(getComputedStyle(e).fontSize); if (e.matches('button, label') && r.height > fs * 2.9) bad.push(n + ' 글자가 두 줄');
      if (e.matches('input[type=text]') && r.width < 60) bad.push(n + ' 칸이 너무 좁음 ' + Math.round(r.width));
    }
    for (let i = 0; i < rs.length; i++) for (let j = i + 1; j < rs.length; j++) { const a = rs[i][1], b = rs[j][1]; if (!rs[i][2].contains(rs[j][2]) && !rs[j][2].contains(rs[i][2]) && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1) bad.push(rs[i][0] + '/' + rs[j][0] + ' 겹침'); }
    if (L.matches('.one-line') && getComputedStyle(L).overflowY === 'hidden') bad.push('줄이 넘친 것을 가림(다른 부품과 클래스 이름이 겹침?)');
    out.push([L.className.replace('one-line', '').trim().split(' ')[0] + (L.closest('[data-pane]') ? '@' + L.closest('[data-pane]').dataset.pane : ''), Math.round(box.width), rows, [...new Set(bad)].join(', '), Math.round(box.height)]);
  }
  return out;
})()`);

/** 목록에 없는 줄도 — 단추가 둘 넘게 든 가로 줄이 `flex-wrap` 으로 두 줄이 되면 그 이름. 새 도구 줄을 oneLine 없이 만들면 여기 걸린다. 내용이 쌓이는 것(카드·버튼 판·창 안)과 탭 줄에 겹쳐 놓는 시계(todo_bar_check 가 본다)는 뺀다 */
const CONTENT = ".pop, .row-pop, .dialog, .td-card, .td-note, .sc-grid, .dp-scroll";
const loose = () => ev(`(() => {
  const host = document.querySelector('.tool-host:not([hidden])'), out = [];
  for (const L of host.querySelectorAll('*')) {
    const s = getComputedStyle(L); if (!s.display.endsWith('flex') || s.flexWrap === 'nowrap' || s.flexDirection.startsWith('column') || L.closest(${JSON.stringify(CONTENT)})) continue;
    const kids = [...L.children].filter((e) => { if (e.matches('.td-ckline')) return false; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; }).map((e) => e.getBoundingClientRect()).sort((a, b) => a.top - b.top);
    if (L.querySelectorAll('button, select, input').length < 2 || kids.length < 2) continue;
    let bottom = kids[0].bottom, rows = 1; for (const r of kids) { if (r.top >= bottom - 3) rows++; bottom = Math.max(bottom, r.bottom); }
    if (rows > 1) out.push((L.className || L.tagName) + ' ' + Math.round(L.getBoundingClientRect().width) + 'px=' + rows + '줄');
  }
  return out;
})()`);

const WIDTHS = [1640, 1200, 900, 760, 640, 575, 480, 400, 340];
const report = [];
/** 접힌 것들: 보이는 [⋯]·뜨는 메뉴 단추를 진짜로 눌러, 안에 든 것이 창 안에 다 보이는지 → 못 닿는 것들 */
async function reach() {
  const out = [];
  const n = await ev("window.__more = [...document.querySelectorAll('.tool-host:not([hidden]) :is(.row-more, .pop-btn)')].filter((b) => b.getClientRects().length), window.__more.length");
  for (let i = 0; i < n; i++) {
    const p = await ev(`(() => { const r = window.__more[${i}].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
    await clickAt(...p); await sleep(150);
    out.push(...await ev(`(() => { const pop = [...document.querySelectorAll('.tool-host:not([hidden]) :is(.pop, .row-pop)')].find((e) => e.getClientRects().length); if (!pop) return ['창이 안 뜸'];
      const b = pop.getBoundingClientRect(), bad = [], items = [...pop.querySelectorAll('.row-folded > *')].filter((e) => !e.hidden);
      if (b.left < 0 || b.right > innerWidth + 1 || b.top < 0 || b.bottom > innerHeight + 1) bad.push('창이 화면 밖');
      for (const e of items) { e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); if (!r.width || r.right > b.right + 1 || r.left < b.left - 1 || r.bottom > b.bottom + 1) bad.push((e.textContent || e.className).trim().slice(0, 14)); }
      window.__folded = (window.__folded || 0) + items.length; return bad; })()`));
    await ev("[...document.querySelectorAll('.tool-host:not([hidden]) :is(.pop, .row-pop) .pop-x')].filter((e) => e.getClientRects().length).forEach((e) => e.click())"); await sleep(120);
  }
  return out;
}
async function sweep(name, line) {   // line = 이 화면에 있어야 하는 도구 줄(없으면 화면이 깨진 것)
  const absent = [];
  const wrapped = [], broken = [], lost = [];
  for (const w of WIDTHS) {
    await size(w, 860); await sleep(220);
    if (!measure && [575, 340].includes(w)) lost.push(...(await reach()).map((x) => `${w}: ${x}`));
    const got = await look();
    wrapped.push(...(await loose()).map((x) => `목록 밖 ${x}`));
    for (const [cls, lw, rows, bad] of got) {
      if (rows > 1) wrapped.push(`${cls} ${lw}px=${rows}줄`);
      if (bad) broken.push(`${w}: ${cls}(${lw}) ${bad}`);
    }
    if (!got.some(([cls]) => cls.split('@')[0] === line)) absent.push(w);
  }
  if (measure) { report.push(`## ${name}\n두 줄: ${wrapped.join(" · ") || "없음"}\n문제: ${broken.slice(0, 8).join(" | ") || "없음"}`); }
  else {
    check(`${name}: 폭 ${WIDTHS[0]}~${WIDTHS.at(-1)} 에서 도구 줄마다 한 줄`, !wrapped.length && !absent.length, wrapped.join(" · ") + (absent.length ? ` ${line} 줄이 없음: ${absent}` : ""));
    check(`${name}: 잘리거나 겹치거나 줄 밖으로 나간 것 없음`, !broken.length, broken.slice(0, 6).join(" | "));
  }
  if (!measure) check(`${name}: 접힌 것은 [⋯]·메뉴를 누르면 모두 보임`, !lost.length, lost.join(" | "));
  if (flag) for (const w of [1640, 575, 340]) { await size(w, 860); await sleep(300); await shot(`ol-${line}-${name.replace(/\W+/g, "") || name.at(-1)}-${w}`); }
  await size(1640, 860); await sleep(250);
}
const TOOLS = [["shortcuts", "바로가기", "sc-bar"], ["bom_compare", "BOM 비교", "bk-top"], ["bom_check", "BOM 검사", "bk-top"], ["dwg_edit", "도면 수정", "bk-top"], ["drawing_index", "도면 검색", "di-top"], ["drawing_path", "도면 복사", "dp-acts"]];

try {
  await size(1640, 860);
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started') && !!document.querySelector('.head button[data-opener]')", 40000); await sleep(300);
  for (const [key, name, line] of TOOLS) {
    if (!name.includes(only)) continue;
    await click(".head button[data-opener]"); await click(`.toolbox [data-tool=${key}]`); await sleep(700);
    if (await ev("!!document.querySelector('.tool-host:not([hidden]) .pop:not([hidden]) .pop-x')")) await click(".tool-host:not([hidden]) .pop .pop-x");
    await sweep(name, line);
  }
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await sleep(700);
  for (const [p, line] of [["칸반", "td-head"], ["달력", "td-notebar"], ["일정", "td-toolbar"], ["회의", "td-head"], ["메모", "td-notebar"], ["휴지통", "td-toolbar"], ["보드 설정", "td-toolbar"]]) {
    if (!`할 일 ${p}`.includes(only)) continue;
    if (await ev(`[...document.querySelectorAll('.td-head .td-pages .btn')].some((b) => b.textContent.trim() === '${p}')`)) await clickText(".td-head .td-pages .btn", p);
    else { await click(".t-todo .pop-btn"); await sleep(150); await clickText(".pop .td-pages .btn", p); }
    await sleep(700);
    await sweep(`할 일 ${p}`, line);
  }
  check("도구·페이지 이름을 칸 제목으로 되풀이하지 않음", !(await ev("[...document.querySelectorAll('.tool-host :is(h1, h2, .td-pane-title)')].map((e) => e.textContent.trim()).filter((t) => ['바로가기', 'BOM 비교', 'BOM 검사', '도면 수정', '도면 검색', '도면 복사', '할 일 관리'].includes(t)).length")));
  check("폭을 바꾸는 동안 접힌 것이 실제로 있었음", only || (await ev("window.__folded")) > 20, String(await ev("window.__folded")));
  check("콘솔 오류 없음", consoleErrors.length === 0, consoleErrors.join(" | "));
} catch (e) { check("시험이 끝까지 돎", false, String(e.stack || e)); }
finally {
  if (measure) console.log(report.join("\n"));
  const { pass, fail } = results();
  console.log(`\n${pass} 통과, ${fail} 실패`);
  close(); try { stop(); } catch { /* 이미 닫힘 */ }
  process.exit(fail ? 1 : 0);
}
