// 보드 1단계 결함 찾기 1·2회차 재현 시험(1회차 p1~p12 = 장면 1~12, 2회차 = 13~15): 실제 패드 웹(app.js + board/*)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩 위에서 몬다.
// 장면마다 새 다리 자료 루트·새 탭이다. 판 내용은 지어낸 것만이다. 실패한 장면 이름을 적고 끝에 '통과 n / 실패 m' 을 찍는다(실패가 있으면 종료 코드 1).
// 실행: node crates/pad-app/tests/board_r1.mjs
// 환경: WB_BRIDGE=<wb_bridge 실행 파일> · BOARD_PACKS=<팩 폴더(BOOK·PARTS)> · CHROME_PATH · BOARD_HOME=<자료 밑 뿌리> · BOARD_WEB=<web 폴더(고치기 전 판과 견줄 때)> · BOARD_R1_ONLY=<장면 번호,…>
import { mkdir, mkdtemp } from 'node:fs/promises';
import { readdirSync, readFileSync, writeFileSync, existsSync, unlinkSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web');
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board1/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const HOMES = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board1/home`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const ONLY = process.env.BOARD_R1_ONLY ? new Set(process.env.BOARD_R1_ONLY.split(',')) : null;
const packOf = (name) => join(PACKS, readdirSync(PACKS).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack')));
await mkdir(HOMES, { recursive: true });

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_CONFIG_HOME: profile, XDG_DATA_HOME: profile, XDG_CACHE_HOME: profile } });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 60000 });
await browser.connect(wsUrl);

const HELPERS = `(() => { window.__bd = {
  cards: () => [...document.querySelectorAll('.bd-card')].filter((e) => e.dataset.card !== '__loose').map((e) => ({ id: e.dataset.card, kind: e.dataset.kind, x: parseInt(e.style.left), y: parseInt(e.style.top), w: parseInt(e.style.width), h: parseInt(e.style.height) || parseInt(e.style.maxHeight), rows: e.querySelectorAll('.bd-body > .region').length })),
  status: () => document.querySelector('.bd-status')?.textContent ?? '',
  at: (sel) => { const e = document.querySelector(sel); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x + Math.min(10, r.width / 2), y: r.y + r.height / 2, cx: r.x + r.width / 2, cy: r.y + r.height / 2, w: r.width, h: r.height }; },
  tab: () => document.querySelector('#tabs .tab.on .tt')?.textContent ?? '',
}; return true; })()`;
const VK = { Delete: 46, Backspace: 8, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, z: 90, p: 80, m: 77 };
const CTRL = 2, ALT = 1;

// 새 장면: 새 자료 루트의 다리(팩 둘)·서버·탭. shim 을 주면 그 대역으로.
async function scene({ shim = SHIM, before = null } = {}) {
  const root = await mkdtemp(join(HOMES, 'r1-'));
  const bridge = await startBridge(BRIDGE, root);
  for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
  const server = await startServer(WEB, bridge);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: shim });
  const ev = (expr) => c.evaluate(expr);
  const until = (what, expr, ms) => c.until(what, expr, ms);
  const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error('없음: ${sel.replace(/'/g, '')}'); e.click(); return true; })()`);
  const mouse = (type, x, y, extra = {}) => c.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...extra });
  const drag = async (from, to, steps = 8) => {
    await mouse('mouseMoved', from.x, from.y, { buttons: 0 });
    await mouse('mousePressed', from.x, from.y);
    for (let i = 1; i <= steps; i++) await mouse('mouseMoved', from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps);
    await mouse('mouseReleased', to.x, to.y);
  };
  const key = async (k, mods = 0) => {
    const base = { key: k, code: k.length === 1 ? `Key${k.toUpperCase()}` : k, windowsVirtualKeyCode: VK[k] ?? 0, modifiers: mods };
    await c.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...base });
    await c.cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...base });
  };
  const type = (text) => c.cdp('Input.insertText', { text });
  const applies = () => server.log.filter((x) => x === 'doc_apply').length;
  await before?.({ bridge, root, c });
  await c.cdp('Page.navigate', { url: server.url });
  await until('앱 시작', `!!document.querySelector('#new') && !!window.padBoard`);
  for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
  await ev(HELPERS);
  // 새 판(이름 = 저장 자리) → 판 화면 + '저장됨'
  const newBoard = async (name) => {
    const path = join(root, `${name}.odboard`);
    await ev(`window.__savePath = ${JSON.stringify(path)}`);
    await click('#board-new');
    await until(`새 판 ${name}`, `!!document.querySelector('#regions.bd-on') && __bd.tab().startsWith(${JSON.stringify(name)}) && __bd.status() === '저장됨'`);
    return path;
  };
  const addMemo = async () => {
    const n = await ev(`__bd.cards().length`);
    await click('.bd-adds [data-add="memo"]');
    await until('메모 카드', `__bd.cards().length === ${n + 1}`);
  };
  const close = () => { c.close(); server.close(); bridge.close(); };
  return { root, bridge, server, c, ev, until, click, mouse, drag, key, type, applies, newBoard, addMemo, close };
}
const fileOf = (p) => JSON.parse(readFileSync(p, 'utf8'));
const cardsIn = (p) => fileOf(p).board.nodes.filter((n) => n.type === 'card').length;

let passes = 0, fails = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
async function run(no, title, body, opts) {
  if (ONLY && !ONLY.has(String(no))) return;
  const s = await scene(opts);
  try { await body(s); } catch (e) {
    fails += 1;
    console.log(`실패: [${no}] ${title} — ${String(e.message ?? e).slice(0, 300)}`);
    console.log(`  명령 꼬리: ${s.server.trace.slice(-(+process.env.BOARD_R1_TRACE || 4)).map((l) => l.slice(0, 160)).join('\n  ')}`);
    for (const m of s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').slice(-3)) console.log(`  예외: ${JSON.stringify(m.params.exceptionDetails).slice(0, 400)}`);
    console.log(`  창: ${await s.ev(`[...document.querySelectorAll('[role=dialog], .bd-pop')].map((d) => d.className + ':' + d.textContent.slice(0, 100)).join(' | ') + ' 탭: ' + [...document.querySelectorAll('#tabs .tab')].map((b) => b.className + '=' + b.textContent).join(',')`).catch(() => '?')}`);
  } finally { s.close(); }
  console.log(`[${no}] ${title} 끝`);
}

// [1] p1 — 고친 직후 탭을 바꿔도 떠난 판이 저장된다(1초 예약을 기다리지 않고, 지금 탭이 아니어도)
await run(1, '탭 전환 저장', async (s) => {
  const a = await s.newBoard('A');
  await s.addMemo();
  await s.until('A 저장', `__bd.status() === '저장됨'`);
  await s.newBoard('B');
  await s.click('#tabs .tab .tb'); // 첫 탭 = A
  await s.until('A 로', `__bd.tab().startsWith('A') && __bd.cards().length === 1`);
  await s.addMemo();
  await s.click('#tabs .tab:not(.on) .tb'); // 곧바로 B
  await s.until('B 로', `__bd.tab().startsWith('B')`);
  await sleep(300); // 자동 저장 예약(1초)보다 짧게
  check('[1] 떠난 판 A 가 곧바로 저장됨', cardsIn(a) === 2, `파일 카드 ${cardsIn(a)}`);
  await sleep(2500);
  check('[1] 2.5초 뒤에도 A 파일 카드 2', cardsIn(a) === 2, `파일 카드 ${cardsIn(a)}`);
  check('[1] A 탭에 저장 안 함 표시가 남지 않음', !(await s.ev(`[...document.querySelectorAll('#tabs .tab')].some((b) => b.querySelector('.tt')?.textContent.startsWith('A') && b.classList.contains('dirty'))`)));
});

// [2] p2 — 라이브러리 찾기 칸의 Ctrl+Z 는 칸의 글을 되돌리고 판을 되돌리지 않는다
await run(2, '입력칸 Ctrl+Z', async (s) => {
  await s.newBoard('A');
  await s.addMemo();
  await s.until('저장', `__bd.status() === '저장됨'`);
  const x0 = (await s.ev(`__bd.cards()`))[0].x;
  const head = await s.ev(`__bd.at('.bd-card .bd-title')`);
  await s.drag(head, { x: head.x + 80, y: head.y + 40 });
  await s.until('옮김', `__bd.cards()[0].x !== ${x0}`);
  const x1 = (await s.ev(`__bd.cards()`))[0].x;
  await s.ev(`document.querySelector('.bd-lib .bd-search').focus()`);
  await s.type('볼트');
  await s.key('z', CTRL);
  await sleep(600);
  check('[2] 판은 그대로(옮긴 자리)', (await s.ev(`__bd.cards()`))[0].x === x1);
  check('[2] doc_undo 를 보내지 않음', !s.server.log.includes('doc_undo'));
});

// [3] p3·p3b·p12 — 행의 ＋ 와 부품 창이 카드 밖 영역을 만들지 않는다(되돌리기 한 번)
await run(3, '판에서 영역 넣기', async (s) => {
  const a = await s.newBoard('A');
  await s.ev(`(() => { const b = document.querySelector('.bd-lib .bd-item .bd-dot.s').closest('.bd-item'); b.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return true; })()`);
  await s.until('선정기 카드', `__bd.cards().length === 1 && __bd.cards()[0].rows === 1`);
  await s.until('저장', `__bd.status() === '저장됨'`);
  await s.click('.bd-body .region .add');
  await s.until('행 둘', `__bd.cards()[0]?.rows === 2`, 5000).catch(() => {});
  check('[3] ＋ 는 그 카드에 넣음', (await s.ev(`__bd.cards()`))[0].rows === 2, JSON.stringify(await s.ev(`__bd.cards()`)));
  check('[3] 카드 밖 상자 없음', !(await s.ev(`!!document.querySelector('.bd-loosecard')`)));
  await s.until('저장2', `__bd.status() === '저장됨'`);
  check('[3] 파일에도 카드 밖 영역 없음', (() => { const f = fileOf(a); const inCards = new Set(f.board.nodes.flatMap((n) => n.regions ?? [])); return f.sections.flatMap((x) => x.regions.map((r) => r.id)).every((id) => inCards.has(id)); })());
  await s.click('#undo');
  await s.until('되돌림', `__bd.cards()[0]?.rows === 1`, 5000).catch(() => {});
  check('[3] 되돌리기 한 번에 영역·카드 줄이 같이 돌아옴', (await s.ev(`__bd.cards()`))[0]?.rows === 1 && !(await s.ev(`!!document.querySelector('.bd-loosecard')`)));
  // 부품 창(Ctrl+Alt+P) → 첫 도구 넣기 = 보이는 판 가운데 새 카드
  await s.ev(`document.querySelector('.bd-view').focus()`);
  await s.key('p', CTRL | ALT);
  await s.until('부품 창', `!!document.querySelector('.wb-parts .wb-tile')`, 5000);
  await s.click('.wb-parts .wb-tile'); // 첫 부품 종류
  await s.until('부품 목록', `!!document.querySelector('.wb-parts .wb-tool')`, 5000);
  await s.click('.wb-parts .wb-tool');
  await s.until('부품 카드', `__bd.cards().length === 2`, 5000).catch(() => {});
  const cs = await s.ev(`__bd.cards()`);
  check('[3] 부품 창 넣기 = 새 카드', cs.length === 2 && cs.every((c) => c.rows >= 1), JSON.stringify(cs));
  check('[3] 부품 창 넣기도 카드 밖 상자 없음', !(await s.ev(`!!document.querySelector('.bd-loosecard')`)));
});

// [4] p4·9 — 바깥 삭제: 자동 저장이 지운 파일을 되살리지 않고 멈춰 알린다 / 탭으로 돌아오면 바깥 변경을 바로 본다
await run(4, '바깥 변경·삭제', async (s) => {
  const a = await s.newBoard('A');
  await s.addMemo();
  await s.until('저장', `__bd.status() === '저장됨'`);
  await s.newBoard('B');
  const f = fileOf(a);
  f.board.nodes.push({ id: 'cx', type: 'card', kind: 'memo', x: 900, y: 100, width: 260, height: 160, regions: [] });
  writeFileSync(a, JSON.stringify(f));
  await s.click('#tabs .tab .tb'); // A 로
  await s.until('A 로', `__bd.tab().startsWith('A')`);
  const t0 = Date.now();
  await s.until('바깥 카드', `__bd.cards().length === 2`, 3000);
  check('[4] 돌아오면 바로(0.6초 안) 다시 읽음', Date.now() - t0 < 600, `${Date.now() - t0} ms`);
  await s.addMemo(); // 고친 판(자동 저장 예약 1초)
  unlinkSync(a); // 그 사이 다른 기기가 지웠다
  await sleep(2500);
  check('[4] 자동 저장이 지운 파일을 되살리지 않음', !existsSync(a));
  check('[4] 멈춘 까닭을 보임', /없어졌/.test(await s.ev(`__bd.status()`)), await s.ev(`__bd.status()`));
});

// [5] p5 — 화살표 열 번(0.5초 안) = board_patch 하나 = 되돌리기 한 번
await run(5, '화살표 묶기', async (s) => {
  await s.newBoard('A');
  await s.addMemo();
  await s.until('저장', `__bd.status() === '저장됨'`);
  const x0 = (await s.ev(`__bd.cards()`))[0].x;
  const n0 = s.applies();
  await s.ev(`document.querySelector('.bd-card .bd-head').focus()`);
  for (let i = 0; i < 10; i++) await s.key('ArrowRight');
  await sleep(1000);
  check('[5] 열 칸 옮김', (await s.ev(`__bd.cards()`))[0].x === x0 + 80, `${(await s.ev(`__bd.cards()`))[0].x}`);
  check('[5] 편집 하나로 보냄', s.applies() - n0 === 1, `doc_apply ${s.applies() - n0}`);
  await s.click('#undo');
  await s.until('되돌림', `__bd.cards()[0].x === ${x0}`, 3000).catch(() => {});
  check('[5] 되돌리기 한 번에 처음 자리', (await s.ev(`__bd.cards()`))[0].x === x0);
});

// [6] p6·p11·7 — 메모 글은 포커스를 떠나지 않아도 저장되고, 그 전에는 '저장 대기'. 판 닫기는 저장 질문을 하지 않는다
await run(6, '메모 글 저장·닫기', async (s) => {
  const a = await s.newBoard('A');
  await s.addMemo();
  await s.until('편집기', `!!document.querySelector('.bd-body .ProseMirror') && __bd.status() === '저장됨'`);
  await s.ev(`document.querySelector('.bd-body .ProseMirror').focus()`);
  await s.type('중요한 메모 내용');
  await sleep(200);
  check('[6] 확정 전 상태는 저장 대기', (await s.ev(`__bd.status()`)) === '저장 대기', await s.ev(`__bd.status()`));
  await s.until('저장됨', `__bd.status() === '저장됨'`, 6000).catch(() => {});
  check('[6] 포커스 그대로 파일에 글', readFileSync(a, 'utf8').includes('중요한 메모'));
  check('[6] 포커스가 편집기에 남음', await s.ev(`document.activeElement?.classList.contains('ProseMirror')`));
  await s.type(' 둘째');
  await s.click('#close');
  await s.until('닫힘', `!document.querySelector('#regions.bd-on')`, 5000).catch(() => {});
  check('[6] 닫을 때 저장 질문 없음', await s.ev(`!document.querySelector('#regions.bd-on') && (document.querySelector('#ask')?.hidden ?? true)`), await s.ev(`document.querySelector('#ask-text')?.textContent ?? ''`));
  check('[6] 닫기 전 쓴 글도 파일에', readFileSync(a, 'utf8').includes('둘째'));
});

// [7] p7 — 긴 문서 화면 가상화(고치기 전에도 통과 — 회귀 지킴): 400 영역 문서를 스크롤해도 보이는 행은 다 그려진다
await run(7, '긴 문서 가상화', async (s) => {
  const p = join(s.root, 'long.odpad');
  const d = await s.bridge.call('doc_new', {});
  let last = d.regions[0]?.id ?? null;
  for (let i = 0; i < 400; i++) last = (await s.bridge.call('doc_apply', { id: d.id, op: { op: 'insert_region', after: last, kind: 'math', source: `a${i} := ${i} m` } })).focus;
  await s.bridge.call('doc_save_as', { id: d.id, path: p });
  await s.bridge.call('doc_close', { id: d.id });
  await s.ev(`window.__openPath = ${JSON.stringify(p)}`);
  await s.click('#open');
  await s.until('열림', `document.querySelectorAll('#regions .region').length >= 300`, 30000);
  const probe = `(() => { const h = document.querySelector('#regions'), hr = h.getBoundingClientRect(); let vis = 0, empty = 0; for (const r of h.querySelectorAll('.region')) { const b = r.getBoundingClientRect(); if (b.bottom > hr.top && b.top < hr.bottom) { vis++; if (!(r.dataset.virtual === 'live' || r.querySelector('.stat, .input, math-field, .ProseMirror'))) empty++; } } return { vis, empty }; })()`;
  for (const f of [0, 0.5, 1]) {
    await s.ev(`(() => { const h = document.querySelector('#regions'); h.scrollTop = (h.scrollHeight - h.clientHeight) * ${f}; })()`);
    await sleep(1200);
    const r = await s.ev(probe);
    check(`[7] 스크롤 ${f}: 보이는 행이 다 그려짐`, r.vis > 0 && r.empty === 0, JSON.stringify(r));
  }
});

// [8] p8 — 제자리로 돌아온 끌기·크기는 편집을 보내지 않는다
await run(8, '제자리 끌기', async (s) => {
  await s.newBoard('A');
  await s.addMemo();
  await s.until('저장', `__bd.status() === '저장됨'`);
  const head = await s.ev(`__bd.at('.bd-card .bd-title')`);
  const n0 = s.applies();
  await s.mouse('mouseMoved', head.x, head.y, { buttons: 0 });
  await s.mouse('mousePressed', head.x, head.y);
  await s.mouse('mouseMoved', head.x + 30, head.y + 20);
  await s.mouse('mouseMoved', head.x, head.y);
  await s.mouse('mouseReleased', head.x, head.y);
  const grip = await s.ev(`__bd.at('.bd-card .bd-grip')`);
  await s.mouse('mouseMoved', grip.cx, grip.cy, { buttons: 0 });
  await s.mouse('mousePressed', grip.cx, grip.cy);
  await s.mouse('mouseMoved', grip.cx + 40, grip.cy + 30);
  await s.mouse('mouseMoved', grip.cx, grip.cy);
  await s.mouse('mouseReleased', grip.cx, grip.cy);
  await sleep(600);
  check('[8] 편집을 보내지 않음', s.applies() === n0, `doc_apply ${s.applies() - n0}`);
  check('[8] 저장 대기가 생기지 않음', (await s.ev(`__bd.status()`)) === '저장됨');
});

// [9] p9 — 도구 목록이 판보다 늦게 와도 라이브러리가 따라 채워진다
{
  const marker = '    return raw(cmd, args);\n  };';
  const late = SHIM.replace(marker, `    if (cmd === 'selector_tools' && !window.__selOnce) { window.__selOnce = 1; await new Promise((r) => setTimeout(r, 3000)); }
    if (cmd === 'doc_take_pending' && !window.__pendOnce && window.__bootPath) { window.__pendOnce = 1; const o = await raw('doc_open', { path: window.__bootPath }); return [{ opened: o }]; }
    return raw(cmd, args);\n  };`);
  if (late === SHIM) throw new Error('SHIM 표지가 바뀌었다 — 장면 9 를 고친다');
  let boot = null;
  await run(9, '라이브러리 늦은 도구', async (s) => {
    await s.until('판', `!!document.querySelector('#regions.bd-on .bd-card')`, 15000);
    await s.until('도구 도착', `document.querySelectorAll('.bd-lib .bd-item').length > 1`, 8000).catch(() => {});
    check('[9] 도구가 오면 라이브러리에 편람·부품·선정기', (await s.ev(`document.querySelectorAll('.bd-lib .bd-item').length`)) > 1, await s.ev(`document.querySelector('.bd-lib')?.textContent.slice(0, 80) ?? ''`));
  }, {
    shim: late,
    before: async ({ bridge, root, c }) => {
      boot = join(root, 'boot.odboard');
      const d = await bridge.call('doc_new', { board: true });
      await bridge.call('doc_apply', { id: d.id, op: { op: 'add_card', kind: 'memo', x: 100, y: 100, width: 260, height: 160 } });
      await bridge.call('doc_save_as', { id: d.id, path: boot });
      await bridge.call('doc_close', { id: d.id });
      await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `window.__bootPath = ${JSON.stringify(boot)};` });
    },
  });
}

// [10] p10·5 — 바깥 변경으로 다시 읽은 판은 앱 신뢰를 버리고 경로로 판정(다리만)
await run(10, '다시 읽은 판의 신뢰', async (s) => {
  const p = join(s.root, 'T.odboard');
  const d = await s.bridge.call('doc_new', { board: true });
  await s.bridge.call('doc_save_as', { id: d.id, path: p });
  await s.bridge.call('doc_apply', { id: d.id, op: { op: 'add_card', kind: 'memo', x: 0, y: 0, width: 260, height: 160 } });
  await s.bridge.call('doc_save', { id: d.id });
  const f = fileOf(p);
  f.board.nodes.push({ id: 'cz', type: 'card', kind: 'memo', x: 500, y: 0, width: 260, height: 160, regions: [] });
  writeFileSync(p, JSON.stringify(f));
  const r = await s.bridge.call('doc_board_check', { id: d.id });
  check('[10] 다시 읽음', r.state === 'reloaded', r.state);
  check('[10] 신뢰 안 함(신뢰 목록 밖 경로)', r.trust?.trusted === false, JSON.stringify(r.trust));
  await s.bridge.call('doc_close', { id: d.id });
});

// [11] 9 — 판 찾기 상자는 탭을 바꾸면 닫힌다(다른 판에 넣지 않게)
await run(11, '찾기 상자와 탭', async (s) => {
  await s.newBoard('A');
  await s.newBoard('B');
  const v = await s.ev(`__bd.at('.bd-view')`);
  await s.mouse('mouseMoved', v.cx, v.cy, { buttons: 0 });
  await s.mouse('mousePressed', v.cx, v.cy, { clickCount: 1 });
  await s.mouse('mouseReleased', v.cx, v.cy, { clickCount: 1 });
  await s.mouse('mousePressed', v.cx, v.cy, { clickCount: 2 });
  await s.mouse('mouseReleased', v.cx, v.cy, { clickCount: 2 });
  await s.until('찾기 상자', `!!document.querySelector('.bd-pop')`, 3000);
  await s.click('#tabs .tab .tb'); // A 로
  await s.until('A 로', `__bd.tab().startsWith('A')`);
  check('[11] 탭을 바꾸면 찾기 상자가 닫힘', !(await s.ev(`!!document.querySelector('.bd-pop')`)));
});

// [12] 9 — 폰은 판을 보기만 한다: '새 판…'·'＋ 새 판' 없음
await run(12, '폰 새 판 숨김', async (s) => {
  await s.newBoard('A');
  await s.ev(`window.__ergo = Object.assign(window.__ergo || {}, { phone: true }); true`);
  await s.newBoard('B'); // 판을 다시 그리면 메뉴 항목이 폰 여부를 따라 맞춰진다(5단계: 스위치 없음)
  await s.until('판', `!!document.querySelector('#regions.bd-on')`);
  check('[12] 메뉴의 새 판… 숨김', await s.ev(`document.querySelector('#board-new').hidden`));
});

// 보드 1단계 결함 찾기 2회차 재현(repro/nudge.mjs c-delete · inline_math.mjs · mech_handoff.mjs 를 옮김)
// [13] 2회차 2 — 화살표로 옮기고 0.5초 안에 Delete: 옮기기가 지우기보다 먼저 기록에 든다(되돌리면 옮긴 자리로 돌아옴)
await run(13, '화살표 옮기고 곧바로 지우기', async (s) => {
  await s.newBoard('A');
  await s.addMemo();
  await s.until('저장', `__bd.status() === '저장됨'`);
  const x0 = (await s.ev(`__bd.cards()`))[0].x;
  await s.ev(`document.querySelector('.bd-card .bd-head').focus()`);
  for (let i = 0; i < 3; i++) await s.key('ArrowRight');
  await s.key('Delete');
  await sleep(1500);
  check('[13] 지워짐', (await s.ev(`__bd.cards().length`)) === 0);
  await s.click('#undo');
  await s.until('되돌림', `__bd.cards().length === 1`, 5000);
  const x = (await s.ev(`__bd.cards()`))[0].x;
  check('[13] 한 번 되돌리면 옮긴 자리로', x === x0 + 24, `x0=${x0} 지금=${x}`);
});

// [14] 2회차 3 — 판 메모 안 인라인 수식(Ctrl+M)을 치는 동안에도 1초 확정이 걸리고 상태줄이 '저장 대기'
await run(14, '메모 안 인라인 수식', async (s) => {
  const a = await s.newBoard('A');
  await s.addMemo();
  await s.until('편집기', `!!document.querySelector('.bd-body .ProseMirror') && __bd.status() === '저장됨'`);
  await s.ev(`document.querySelector('.bd-body .ProseMirror').focus()`);
  await s.type('식 ');
  await s.key('m', CTRL);
  await s.until('수식칸', `document.activeElement?.tagName === 'MATH-FIELD'`, 5000);
  await s.until('저장됨', `__bd.status() === '저장됨'`, 5000);
  await s.type('x^2');
  await sleep(300);
  check('[14] 수식을 치면 저장 대기', (await s.ev(`__bd.status()`)) === '저장 대기', await s.ev(`__bd.status()`));
  await s.until('수식 저장', `__bd.status() === '저장됨'`, 8000);
  check('[14] 파일에 수식', /x\^2|x\^\{2\}/.test(readFileSync(a, 'utf8')));
});

// [15] 2회차 4 — 판의 기구 영역 '부품 고르기'(선정기로 넘기기)가 넣는 영역은 그 카드에 든다(카드 밖 영역 없음)
await run(15, '기구 넘기기는 카드 안', async (s) => {
  const p = join(s.root, 'M.odboard');
  writeFileSync(p, JSON.stringify({
    id: '', meta: { title: '', format_version: { major: 1, minor: 10 }, units_system: 'SI', page: { size: 'A4', orientation: 'portrait' } },
    sections: [{ id: 's1', kind: 'flow', regions: [{ id: 'r1', type: 'mechanism', calc_on: true, figure: 'ball_screw' }, { id: 'r2', type: 'math', calc_on: true, source: 'y := 2 m' }], children: [] }],
    board: { v: 1, nodes: [
      { id: 'c1', type: 'card', kind: 'region', x: 0, y: 0, width: 420, height: 360, regions: ['r1'] },
      { id: 'c2', type: 'card', kind: 'calc', x: 500, y: 0, width: 340, height: 200, regions: ['r2'] },
    ], edges: [] },
  }));
  const tool = (await s.ev(`window.__TAURI__.core.invoke('plugin:pad|selector_tools').then((l) => l[0]?.id ?? '')`));
  check('[15] 선정기 도구 있음', !!tool);
  await s.ev(`window.__openPath = ${JSON.stringify(p)}`);
  await s.click('#open');
  await s.until('판 화면', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === 2`, 20000);
  await s.until('부품 고르기', `[...document.querySelectorAll('.bd-card[data-card="c1"] button')].some((b) => b.textContent.includes('부품 고르기'))`, 10000);
  await s.ev(`(() => { const c = document.querySelector('.bd-card[data-card="c1"]'); const i = c.querySelector('input[placeholder="선정기 id"]'); i.value = ${JSON.stringify(tool)}; i.dispatchEvent(new Event('input', { bubbles: true })); [...c.querySelectorAll('button')].find((b) => b.textContent.includes('부품 고르기')).click(); return true; })()`);
  await s.until('영역 넣음', `document.querySelectorAll('.bd-card[data-card="c1"] .region').length >= 2 || !!document.querySelector('.bd-loosecard')`, 10000);
  await s.until('저장', `__bd.status() === '저장됨'`, 8000);
  const f = fileOf(p);
  const ids = f.sections.flatMap((x) => x.regions.map((r) => r.id));
  const inCards = new Set(f.board.nodes.flatMap((n) => n.regions ?? []));
  const c1 = f.board.nodes.find((n) => n.id === 'c1');
  check('[15] 카드 밖 영역 없음', ids.every((id) => inCards.has(id)) && !(await s.ev(`!!document.querySelector('.bd-loosecard')`)), JSON.stringify({ ids, cards: f.board.nodes.map((n) => [n.id, n.regions]) }));
  check('[15] 선정기 영역이 기구 카드(r1 뒤)에', c1.regions.length === 2 && c1.regions[0] === 'r1', JSON.stringify(c1.regions));
});

console.log(`통과 ${passes} / 실패 ${fails}`);
chrome.kill();
process.exit(fails ? 1 : 0);
