// 판 카드의 크기 바꾸기와 카드 안 순서(입력칸 → 목록·결과) 화면 시험: 실제 패드 웹(app.js + board/*)을 창 없는 브라우저에서 진짜 포인터·터치로 몬다.
// Rust 다리·팩 없이 돈다 — 명령은 아래 fakeBridge 가 답한다(판 편집은 board_patch·add_card 를 그대로 적용). 도구·형번·수치는 지어낸 것이라 계산 결과가 아니다.
// 실행: node crates/pad-app/tests/board_cards.mjs   (브라우저가 없으면 '건너뜀', 실패가 있으면 1)
// 환경: EDGE_PATH 또는 CHROME_PATH · BOARD_WEB=<견줄 다른 web 폴더> · BOARD_SHOTS=<사진 폴더> · SMOKE_NO_SANDBOX=1(리눅스)
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web');
const SHOTS = process.env.BOARD_SHOTS ?? null;
const EXE = process.env.EDGE_PATH ?? process.env.CHROME_PATH ?? join(process.env['ProgramFiles(x86)'] ?? 'C:/Program Files (x86)', 'Microsoft/Edge/Application/msedge.exe');
if (!existsSync(EXE)) { console.log(`건너뜀: 브라우저를 찾지 못함 (${EXE})`); process.exit(0); }
if (SHOTS) mkdirSync(SHOTS, { recursive: true });

// ---- 지어낸 도구·결과 ----
const HB = JSON.parse(readFileSync(join(HERE, 'fixtures', 'handbook_card.json'), 'utf8'));
const num = (key, label, unit, value) => ({ key, kind: 'number', label, unit, value });
const TOOLS = [
  { id: 'demo_sel', title: '가짜 선정기', status: '검증 완료', partial: true, cand_graph: true, inputs: [num('load', '하중', 'N', 1000), num('speed', '회전수', 'rpm', 100), num('life', '수명', 'h', 10000), num('temp', '온도', '°C', 20)] },
  { id: 'demo_pick', title: '가짜 부품', status: '검증 완료', inputs: [num('load', '하중', 'N', 1000)],
    workbench: { kind: 'pick', family: '가짜', pick_key: 'model', facets: [{ key: 'T', label: '종류', type: 'enum' }, { key: 'W', label: '폭', type: 'range', unit: 'mm' }], groups: [{ id: 'g', label: '하중', level: 'basic', keys: ['load'], enables: ['fs'] }], checks: [{ id: 'fs', label: '안전율' }] } },
  { id: 'matbook', title: '재료북', status: '검증 완료', inputs: [{ key: 'card', kind: 'chips', label: '카드', unit: '', value: 'ss400', options: HB.report.items.filter((i) => i.key.startsWith('match_')).map((i) => ({ value: i.key.slice(6), label: i.name })) }] },
];
const item = (i) => ({ key: `k${i}`, name: `항목 ${i}`, status: 'pass', status_label: '통과', unit: 'h', value_state: 'finite', value_text: String(i), comparison: 'ge', allowed_text: '1', source_refs: [] });
const resultOf = (tool) => tool === 'matbook'
  ? { text: HB.report.headline, selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, inputs: {}, report: HB.report } }
  : { text: '가짜 결과', selector: { validity: 'complete', verdict: 'pass', complete: true, verdict_label: '적합', verdict_color: 'ok', inputs: {}, report: { items: Array.from({ length: 12 }, (_, i) => item(i + 1)), cautions: ['가짜 주의'] } } };
const ROWS = Array.from({ length: 40 }, (_, i) => ({ model: `가짜-${i + 1}`, attrs: { T: i % 2 ? '갑' : '을', W: 10 + i }, checks: {} }));
const WB = { total: 40, left: 40, rows: ROWS, facet_counts: { T: { 갑: 20, 을: 20 } }, hints: [], compare: [] };
const PART = { partial: { given: ['load'], missing: { load: [], life: [] }, assumed: [], series: '', sort: 'margin' }, rows: ROWS.map((r) => ({ model: r.model, verdict: 'pass', verdict_label: '적합', verdict_color: 'ok', margin: 1.2, missing: [] })) };

/** 판 하나를 쥔 다리 대역. 편집 응답의 꼴은 Rust Docs::update 와 같다(id·order·changed·results·board). */
function fakeBridge(summary) {
  const s = structuredClone(summary);
  const applied = [];
  let sent = false, seq = 0;
  const viewOf = (r, id) => {
    if (r.kind === 'selector') return { section: 's', id, kind: 'selector', selector: { tool_id: r.tool_id, inputs: r.inputs ?? [], options: {}, selection: null, pins: {}, used: [], reason: '' } };
    if (r.kind === 'text') return { section: 's', id, kind: 'text', source: '', body: { type: 'doc', content: [{ type: 'paragraph' }] } };
    if (r.kind === 'math') return { section: 's', id, kind: 'math', source: r.source ?? '', latex: '' };
    return { section: 's', id, kind: r.kind, spec: r.spec ?? (r.kind === 'table' ? { columns: [{ name: 'a', unit: null }], cells: [['1']] } : { cells: { A1: '1' } }) };
  };
  const reply = (changed = [], results = {}, board = false) => ({ id: s.id, order: s.regions.map((r) => r.id), changed, results, can_undo: true, can_redo: false, dirty: true, focus: null, seq: ++seq, ...(board ? { board: structuredClone(s.board), board_order: s.board.nodes.map((n) => n.id) } : {}) });
  const KIND = { calc: 'math', memo: 'text', table: 'table', sheet: 'sheet' };
  const call = async (cmd, args) => {
    if (cmd === 'doc_take_pending') { if (sent) return []; sent = true; return [{ opened: s }]; }
    if (cmd === 'selector_tools') return TOOLS;
    if (cmd === 'selector_workbench') return { input: {}, request: {}, workbench: WB };
    if (cmd === 'selector_partial') return { input: {}, report: PART, ...PART };
    if (cmd === 'pack_list') return [];
    if (cmd === 'doc_apply') {
      const { op } = args;
      applied.push(structuredClone(op));
      if (op.op === 'board_patch') {
        for (const [id, node] of Object.entries(op.nodes ?? {})) s.board.nodes = node ? s.board.nodes.map((n) => (n.id === id ? node : n)) : s.board.nodes.filter((n) => n.id !== id);
        return reply([], {}, true);
      }
      if (op.op === 'add_card') {
        const n = s.board.nodes.length + 1;
        const { op: _o, regions = [{ kind: KIND[op.kind] }], ...box } = op;
        const views = regions.map((r, i) => viewOf(r, `n${n}_${i}`));
        s.regions.push(...views);
        s.board.nodes.push({ id: `c${n}`, type: 'card', ...box, regions: views.map((v) => v.id), view: {} });
        return reply(views, Object.fromEntries(views.filter((v) => v.kind === 'selector').map((v) => [v.id, resultOf(v.selector.tool_id)])), true);
      }
      return reply();
    }
    return null;
  };
  return { call, applied, node: (id) => s.board.nodes.find((n) => n.id === id) };
}
const sel = (id, tool_id) => ({ section: 's', id, kind: 'selector', selector: { tool_id, inputs: tool_id === 'matbook' ? [{ pin: 'card', text: '"scm415"' }] : [{ pin: 'load', text: '2000 N' }], options: {}, selection: null, pins: {}, used: [], reason: '' } });
const card = (id, kind, regions, i, over = {}) => ({ id, type: 'card', kind, x: (i % 4) * 460, y: Math.floor(i / 4) * 420, width: 400, height: 300, regions, view: {}, ...over });
const OPEN = { fold: { evidence: false } };
const board = (nodes, regions) => ({ id: 'd1', path: null, title: '', regions, results: Object.fromEntries(regions.filter((r) => r.kind === 'selector').map((r) => [r.id, resultOf(r.selector.tool_id)])), warnings: [], board: { v: 1, nodes, edges: [] }, board_order: nodes.map((n) => n.id) });
// 내용이 찬 판: 접힌 카드 셋(기본)·편 카드 셋·계산·표·시트·메모
const long = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const full = () => board([
  card('sf', 'selector', ['r1'], 0), card('pf', 'parts', ['r2'], 1), card('hf', 'handbook', ['r3'], 2),
  card('so', 'selector', ['r4'], 3, { view: OPEN }), card('po', 'parts', ['r5'], 4, { view: OPEN }), card('ho', 'handbook', ['r6'], 5, { view: OPEN }),
  card('ca', 'calc', long(8, (i) => `m${i}`), 6), card('ta', 'table', ['t1'], 7), card('sh', 'sheet', ['h1'], 8), card('me', 'memo', ['x1'], 9),
], [
  sel('r1', 'demo_sel'), sel('r2', 'demo_pick'), sel('r3', 'matbook'), sel('r4', 'demo_sel'), sel('r5', 'demo_pick'), sel('r6', 'matbook'),
  ...long(8, (i) => ({ section: 's', id: `m${i}`, kind: 'math', source: `a${i} := ${i}`, latex: `a_${i} := ${i}` })),
  { section: 's', id: 't1', kind: 'table', spec: { columns: long(8, (i) => ({ name: `열${i}`, unit: null })), cells: long(20, (r) => long(8, (c) => String(r * c))) } },
  { section: 's', id: 'h1', kind: 'sheet', spec: { cells: Object.fromEntries(long(20, (i) => [`A${i + 1}`, String(i)])) } },
  { section: 's', id: 'x1', kind: 'text', source: '', body: { type: 'doc', content: long(20, (i) => ({ type: 'paragraph', content: [{ type: 'text', text: `메모 ${i}` }] })) } },
]);

// ---- 브라우저 ----
const profile = await mkdtemp(join(tmpdir(), 'pad-cards-'));
const args = ['--headless=new', '--disable-gpu', '--no-first-run', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank'];
if (process.env.SMOKE_NO_SANDBOX === '1') args.unshift('--no-sandbox');
spawn(EXE, args, { stdio: 'ignore' });
let wsUrl = null;
for (let i = 0; i < 200 && !wsUrl; i++) { // 포트는 브라우저가 고르고 프로필 폴더에 적는다
  try { const [port, path] = readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n'); if (path) wsUrl = `ws://127.0.0.1:${port.trim()}${path.trim()}`; } catch { /* 아직 */ }
  if (!wsUrl) await sleep(100);
}
if (!wsUrl) throw new Error('브라우저 시작 시간 초과');
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);
// 자기가 띄운 브라우저만 CDP 로 닫는다 — 윈도의 Edge 는 띄운 프로세스가 먼저 끝나고 다른 번호로 돌아 spawn 의 pid 로는 못 끈다
const stop = async () => { await browser.cdp('Browser.close').catch(() => {}); browser.close(); await sleep(800); await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }).catch(() => {}); };
for (const ev of ['uncaughtException', 'unhandledRejection']) process.on(ev, async (e) => { console.log(`실패: 시험이 멈춤 ${e?.stack ?? e}`); await stop(); process.exit(1); });

const HELPERS = `window.__t = {
  card: (id) => document.querySelector('.bd-card[data-card="' + id + '"]'),
  box: (id) => { const c = __t.card(id); return { w: c.offsetWidth, h: c.offsetHeight }; },
  // 오른쪽 아래에서 안쪽으로 d 화면 px 들어간 점과 그 자리에서 실제로 눌리는 것
  corner: (id, d) => { const r = __t.card(id).getBoundingClientRect(); const x = r.right - d, y = r.bottom - d; return { x, y, hit: document.elementFromPoint(x, y)?.className ?? '' }; },
  frames: (n) => new Promise((ok) => { let k = 0; const f = () => (++k >= n ? ok() : requestAnimationFrame(f)); requestAnimationFrame(f); }),
  // a 가 문서 순서로 b 보다 앞인가(둘 다 보일 때만 참·거짓, 아니면 null)
  before: (root, a, b) => { const x = root.querySelector(a), y = root.querySelector(b); return x?.checkVisibility() && y?.checkVisibility() ? !!(x.compareDocumentPosition(y) & 4) && x.getBoundingClientRect().top <= y.getBoundingClientRect().top : null; },
}; true`;
async function open(summary, { phone = false, w = 1900, h = 1300 } = {}) {
  const bridge = fakeBridge(summary);
  const server = await startServer(WEB, bridge);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 30000, untilMs: 15000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: phone });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM + (phone ? '; window.__ergo = { phone: true, invoke: async () => null };' : '') });
  await c.cdp('Page.navigate', { url: server.url });
  await c.until('판 열림', phone ? `!!document.querySelector('.pl-card')` : `!!document.querySelector('#regions.bd-on') && document.querySelectorAll('.bd-card').length === ${summary.board.nodes.length}`);
  await c.evaluate(HELPERS);
  await sleep(500); // 처음 맞춰 보기·후보 받기
  const mouse = (type, x, y, buttons = 1) => c.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !buttons ? 'none' : 'left', buttons, clickCount: 1 });
  const p = {
    c, bridge, ev: (e) => c.evaluate(e), until: c.until,
    async drag(a, b, mid = null) {
      await mouse('mouseMoved', a.x, a.y, 0);
      await mouse('mousePressed', a.x, a.y);
      for (const k of [0.3, 0.7, 1]) await mouse('mouseMoved', a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k);
      await p.ev('__t.frames(2)');
      const during = mid ? await p.ev(mid) : null;
      await mouse('mouseReleased', b.x, b.y, 0);
      await sleep(150);
      await p.ev('__t.frames(2)');
      return during;
    },
    async touch(a, b) {
      await c.cdp('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [a] });
      for (const k of [0.3, 0.7, 1]) await c.cdp('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k }] });
      await c.cdp('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await sleep(150);
      await p.ev('__t.frames(2)');
    },
    // 배율을 정확히 맞춘다(Ctrl+휠) — 카드 id 를 주면 그 오른쪽 아래를 화면에 붙잡아 둔다
    async zoom(scale, id = null) {
      const now = await p.ev(`new DOMMatrix(getComputedStyle(document.querySelector('.bd-world')).transform).a`);
      const r = id ? await p.ev(`__t.corner('${id}', 5)`) : await p.ev(`(() => { const r = document.querySelector('.bd-view').getBoundingClientRect(); return { x: r.left + 40, y: r.top + 40 }; })()`);
      await c.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: r.x, y: r.y, deltaX: 0, deltaY: -Math.log(scale / now) / 0.0015, modifiers: 2 });
      await sleep(150);
      return p.ev(`new DOMMatrix(getComputedStyle(document.querySelector('.bd-world')).transform).a`);
    },
    async shot(name) { if (SHOTS) writeFileSync(join(SHOTS, `${name}.png`), Buffer.from((await c.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')); },
    errors: () => c.events.filter((e) => e.method === 'Runtime.exceptionThrown').map((e) => e.params.exceptionDetails.exception?.description ?? e.params.exceptionDetails.text),
    async close() { c.close(); server.close(); await browser.cdp('Target.closeTarget', { targetId }); },
  };
  return p;
}

let passes = 0, fails = 0;
const check = (name, ok, extra) => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra === undefined ? '' : JSON.stringify(extra)}`); } };
const near = (a, b, tol = 2) => Math.abs(a - b) <= tol;

/** 오른쪽 아래를 (dx, dy) 판 px 만큼 끌고 잰다: 끄는 중·놓은 뒤 크기, 보낸 편집 */
async function resize(p, id, dx, dy, { scale, touch = false, d = 5 }) {
  const before = await p.ev(`__t.box('${id}')`);
  const at = await p.ev(`__t.corner('${id}', ${d})`);
  const n = p.bridge.applied.length;
  const to = { x: at.x + dx * scale, y: at.y + dy * scale };
  const during = touch ? (await p.touch(at, to), null) : await p.drag(at, to, `__t.box('${id}')`);
  const after = await p.ev(`__t.box('${id}')`);
  const ops = p.bridge.applied.slice(n).filter((o) => o.op === 'board_patch' && o.nodes?.[id]);
  return { hit: String(at.hit), before, during, after, ops: ops.length, node: p.bridge.node(id) };
}
const okResize = (r, dx, dy) => r.ops === 1 && near(r.after.w, r.before.w + dx) && near(r.after.h, r.before.h + dy) && near(r.node.width, r.after.w) && near(r.node.height, r.after.h) && (!r.during || (near(r.during.w, r.after.w) && near(r.during.h, r.after.h)));

// ---- 1. 크기 바꾸기 ----
{ // 놓은 직후: 종류마다 화면 단추·라이브러리로 놓고 바로 끈다
  const KINDS = [['선정기', '.bd-item:has(.bd-dot.s)'], ['부품', '.bd-item:has(.bd-dot.p)'], ['편람', '.bd-item:has(.bd-dot.k)'], ['계산', '[data-add="calc"]'], ['표', '[data-add="table"]'], ['시트', '[data-add="sheet"]'], ['메모', '[data-add="memo"]']];
  for (const [label, at] of KINDS) {
    const p = await open(board([], []));
    await p.ev(`(() => { const e = document.querySelector(${JSON.stringify(at)}); if (e.matches('.bd-item')) e.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); else e.click(); })()`);
    await p.until('카드', `document.querySelectorAll('.bd-card').length === 1`);
    await p.ev('__t.frames(3)');
    const r = await resize(p, 'c1', 90, 70, { scale: 1 });
    check(`regression: 놓은 직후 크기 바꾸기 — ${label}`, okResize(r, 90, 70), r);
    await p.close();
  }
}
{ // 내용이 찬 카드(접힘·펼침): 끌기 → 저장 → 다른 카드를 고쳐 다시 그려도 그 크기
  const p = await open(full());
  const scale = await p.zoom(0.6);
  for (const [label, id] of [['선정기(접힘)', 'sf'], ['부품(접힘)', 'pf'], ['편람(접힘)', 'hf'], ['선정기(펼침)', 'so'], ['부품(펼침)', 'po'], ['편람(펼침)', 'ho'], ['계산', 'ca'], ['표', 'ta'], ['시트', 'sh'], ['메모', 'me']]) {
    const r = await resize(p, id, 40, 50, { scale });
    check(`regression: 내용 찬 카드 크기 바꾸기 — ${label}`, okResize(r, 40, 50), r);
  }
  check('예외 0', p.errors().length === 0, p.errors());
  await p.shot('resize');
  await p.close();
}
{ // 경계: 최소 크기 · 배율 0.2·2 · 터치 · 폭만 · 접힘을 펴고 다시 접기
  const one = (over) => board([card('a', 'selector', ['r1'], 0, over), card('b', 'memo', [], 1)], [sel('r1', 'demo_sel')]);
  let p = await open(one({}));
  let r = await resize(p, 'a', -900, -900, { scale: await p.zoom(1, 'a') });
  check('edge: 접힌 카드도 최소 200×120 에서 멈춘다', r.ops === 1 && r.node.width === 200 && r.node.height === 120 && near(r.after.w, 200) && near(r.after.h, 120), r);
  await p.close();
  for (const s of [0.2, 2]) {
    p = await open(one({ width: 340, height: 200 }));
    const scale = await p.zoom(s, 'a');
    r = await resize(p, 'a', 50, 60, { scale, d: s < 1 ? 1.5 : 5 * s });
    check(`edge: 배율 ${s} 에서 끈 만큼(판 px) 바뀐다`, near(scale, s, 0.01) && okResize(r, 50, 60), { scale, ...r });
    await p.close();
  }
  p = await open(one({}));
  await p.c.cdp('Emulation.setTouchEmulationEnabled', { enabled: true });
  r = await resize(p, 'a', 60, 60, { scale: await p.zoom(1, 'a'), touch: true });
  check('edge: 터치로 끌어도 바뀐다', okResize(r, 60, 60), r);
  await p.close();
  p = await open(one({}));
  r = await resize(p, 'a', 80, 0, { scale: await p.zoom(1, 'a') });
  check('edge: 접힌 카드의 폭만 바꾸면 저장된 높이·내용 높이는 그대로', r.ops === 1 && r.node.width === 480 && r.node.height === 300 && !r.node.view.fold, r);
  await p.ev(`__t.card('a').querySelector('.bd-src').click()`);
  await sleep(200);
  check('edge: 펼치면 저장된 높이', (await p.ev(`__t.box('a')`)).h === 300, await p.ev(`__t.box('a')`));
  await p.close();
  p = await open(one({}));
  r = await resize(p, 'a', 0, 0, { scale: await p.zoom(1, 'a') });
  check('edge: 누르기만 하면 편집을 보내지 않는다', r.ops === 0 && r.after.h === r.before.h, r);
  await resize(p, 'a', 0, 90, { scale: 1 });
  const h = (await p.ev(`__t.box('a')`)).h;
  for (let i = 0; i < 2; i++) { await p.ev(`__t.card('a').querySelector('.bd-src').click()`); await sleep(200); }
  check('edge: 접힌 채 정한 높이는 펴고 다시 접어도 그대로', (await p.ev(`__t.box('a')`)).h === h && p.bridge.node('a').view.fold.evidence === true, { h, now: await p.ev(`__t.box('a')`), view: p.bridge.node('a').view });
  await p.close();
}

// ---- 2. 입력칸 → 목록·결과 ----
{
  const p = await open(full());
  // 선정기: 입력칸이 '후보 목록' 그릇(펼쳤을 때)과 결과보다 앞
  await p.ev(`__t.card('so').querySelector('.sel-part-toggle').click()`);
  await p.until('후보 목록', `!!__t.card('so').querySelector('.sel-cand-list')`).catch(() => {});
  check('golden: 선정기 카드 — 입력칸이 후보 목록보다 앞', await p.ev(`__t.before(__t.card('so'), '.sel-form', '.sel-cand-list')`) === true);
  check('golden: 선정기 카드 — 입력칸이 결과보다 앞', await p.ev(`__t.before(__t.card('so'), '.sel-form', '.sel-kpi, .sel-more')`) === true);
  await p.until('후보 표', `__t.card('po').querySelectorAll('.bd-ptable tr').length > 5`).catch(() => {});
  check('golden: 부품 카드(펼침) — 조건 줄이 후보 표보다 앞', await p.ev(`__t.before(__t.card('po'), '.wb-ev', '.bd-ptable')`) === true);
  check('golden: 부품 카드(펼침) — 후보 표가 결과보다 앞', await p.ev(`__t.before(__t.card('po'), '.bd-ptable', '.sel-res')`) === true);
  check('regression: 표 카드의 거르기 칩은 표보다 앞', await p.ev(`__t.before(__t.card('ta'), '.bd-tblchips', '.region')`) === true);
  // Tab 차례도 같다: 카드 안 탭 자리의 순서
  const tabs = await p.ev(`[...__t.card('po').querySelectorAll('button, input, select, summary')].filter((e) => e.checkVisibility()).map((e) => e.className)`);
  check('golden: 부품 카드 Tab 차례 — 바꾸기가 별표보다 앞', tabs.findIndex((x) => x.includes('wb-change')) >= 0 && tabs.findIndex((x) => x.includes('wb-change')) < tabs.findIndex((x) => x.includes('hb-star')), tabs.slice(0, 12));
  // 기본 크기·최소 크기에서 목록에 닿을 수 있는가
  check('edge: 접힌 부품 카드는 후보 표가 바로 보인다', await p.ev(`(() => { const c = __t.card('pf'), t = c.querySelector('.bd-ptable').getBoundingClientRect(), b = c.querySelector('.bd-body').getBoundingClientRect(); return t.top < b.bottom - 20; })()`) === true);
  const reach = await p.ev(`(() => { const c = __t.card('po'), b = c.querySelector('.bd-body'), t = c.querySelector('.bd-ptable'); b.scrollTop = 0; const s = b.getBoundingClientRect(), k = s.width / b.offsetWidth; const top = (t.getBoundingClientRect().top - s.top) / k; b.scrollTop = 1e6; const shown = t.getBoundingClientRect().bottom <= s.bottom + 2 || t.getBoundingClientRect().top < s.bottom; b.scrollTop = 0; return { top: Math.round(top), body: b.clientHeight, shown }; })()`);
  console.log(`  편 부품 카드(400×300): 후보 표 시작 ${reach.top}px · 카드 몸 높이 ${reach.body}px`);
  check('edge: 편 부품 카드의 후보 표는 카드 몸을 굴리면 보인다', reach.shown, reach);
  await p.shot('order');
  // 접었다 펴도, 화면 밖에 나갔다 와도(가상화) 후보 표는 하나이고 제자리
  const one = `(() => { const c = __t.card('po'), t = c.querySelectorAll('.bd-ptable'); return t.length === 1 && t[0].checkVisibility(); })()`;
  for (const step of ['접음', '폄']) { await p.ev(`__t.card('po').querySelector('.bd-src').click()`); await sleep(250); check(`edge: 부품 카드를 ${step} — 후보 표 하나가 보인다`, await p.ev(one) === true); }
  const wheel = (dy) => p.c.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 1000, y: 1200, deltaX: 0, deltaY: dy });
  await wheel(9000); await sleep(600);
  const away = await p.ev(`!__t.card('po').querySelector('.sel-out')`);
  await wheel(-9000); await sleep(600);
  console.log(`  화면 밖에서 영역을 비웠는가 = ${away}`);
  check('edge: 화면 밖에 나갔다 온 부품 카드 — 조건 → 후보 표 → 결과', await p.ev(one) === true && await p.ev(`__t.before(__t.card('po'), '.wb-ev', '.bd-ptable') && __t.before(__t.card('po'), '.bd-ptable', '.sel-res')`) === true);
  check('예외 0', p.errors().length === 0, p.errors());
  await p.close();
}
{ // 휴대폰 목록
  const p = await open(full(), { phone: true, w: 360, h: 780 });
  await p.until('후보 표', `!!document.querySelector('.pl-card[data-card="po"] .bd-ptable')`).catch(() => {});
  check('golden: 휴대폰 — 저장된 입력이 후보 표보다 앞', await p.ev(`__t.before(document.querySelector('.pl-card[data-card="po"]'), '.pl-inputs', '.bd-ptable')`) === true);
  check('golden: 휴대폰 — 저장된 입력이 선정 결과보다 앞', await p.ev(`__t.before(document.querySelector('.pl-card[data-card="so"]'), '.pl-inputs', '.sel-res')`) === true);
  await p.close();
}
{ // 작업대(크게 여는 화면): 넓을 때 왼쪽 → 가운데, 문서 순서도 조건이 앞
  for (const w of [1600, 800]) {
    const p = await open(full(), { w });
    await p.ev(`__t.card('po').querySelector('.wb-change').click()`);
    await p.until('작업대', `!!document.querySelector('.wb-work .wb-cand table')`).catch(() => {});
    check(`golden: 작업대(${w}) — 조건 칸이 후보보다 앞(문서 순서)`, await p.ev(`(() => { const a = document.querySelector('.wb-work .wb-cond'), b = document.querySelector('.wb-work .wb-cand'); return !!a && !!b && !!(a.compareDocumentPosition(b) & 4); })()`) === true);
    console.log(`  작업대 ${w}: 조건 칸 보임 = ${await p.ev(`document.querySelector('.wb-work .wb-cond')?.checkVisibility()`)}, 조건 단추 보임 = ${await p.ev(`document.querySelector('.wb-cond-btn')?.checkVisibility()`)}`);
    await p.shot(`workbench-${w}`);
    await p.close();
  }
}

await stop();
console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
