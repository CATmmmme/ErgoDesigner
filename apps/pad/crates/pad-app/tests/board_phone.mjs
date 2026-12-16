// 보드 6단계(폰에서 판 보기만, 보드 설계서 16절) 화면 시험: 실제 패드 웹(app.js + board/phone_list.js)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩(BOOK·PARTS) 위에서 몬다.
// 폰은 `window.__ergo.phone = true` + 360px 폭이다. 판 내용은 지어낸 것만(계산 · 편람 항목 하나(거르기·별표) · 부품(별표) · 선정기 · 표(거르기) · 메모 · 묶음 틀 · 빈 카드).
// 두 장면: ① 팩이 있는 폰(보통 아님) ② 팩이 없는 폰(보통 — 팩은 동기화 영역이 아니다) — 둘 다 어둡게·밝게.
// 본다: 카드 목록(읽는 순서·묶음 이름·빈 카드 뺌) · 가로 넘침 0 · 누를 곳(button·input·select·textarea·summary) 44px 이상 · 영역 행 안을 눌러도 편집이 안 간다(doc_apply·doc_save·doc_undo·calc_capture 0, 파일 바이트 그대로·저널 없음)
// · 접힘 단추 · 카드 종류별 모습(결과 글·거른 표·쓴 줄·고른 형번) · 폰 빈 화면 최근 목록(판만·새 판 없음) · 끝에 '통과 n / 실패 m'(실패가 있으면 종료 코드 1).
// 실행: node crates/pad-app/tests/board_phone.mjs
// 환경: WB_BRIDGE · BOARD_PACKS · CHROME_PATH · BOARD_HOME=<자료 밑 뿌리> · BOARD_SHOTS=<사진 폴더> · BOARD_ONLY=<dark|light>-<packs|nopacks> · BOARD_WEB · SMOKE_NO_SANDBOX
import { mkdir, mkdtemp } from 'node:fs/promises';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { deflateSync, crc32 } from 'node:zlib';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web');
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board5/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const HOMES = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board6/home`;
const SHOTS = process.env.BOARD_SHOTS ?? `${TMP}/ErgoDesigner/board6/shots`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const ONLY = process.env.BOARD_ONLY ?? null;
// 그림 카드 시험용 작은 PNG(지어낸 단색 그림) — 다리(wb_bridge)에는 image_load 가 없어 폰 쪽 invoke 대역이 돌려준다
function makePng(w, h, [r, g, b]) {
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc32(td) >>> 0); return Buffer.concat([len, td, c]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y += 1) for (let x = 0; x < w; x += 1) { const o = y * (w * 3 + 1) + 1 + x * 3; raw[o] = r; raw[o + 1] = g; raw[o + 2] = b; }
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
const PNG = makePng(120, 60, [60, 120, 200]);
const PNG_ID = createHash('sha256').update(PNG).digest('hex');
// 시험 대역(IPC): image_load 는 PNG 를 돌려주고, 판 요약에서 c12(파일을 열 때 앱이 카드 없는 영역 loose1 에 자동으로 붙이는 카드)를 뺀다 — 폰 목록의 '카드 밖 영역'(LOOSE) 상자를 시험하려고
const IMG_SHIM = `(() => { const c = window.__TAURI__.core, o = c.invoke, cut = (r) => { if (r && r.board && Array.isArray(r.board.nodes)) r.board.nodes = r.board.nodes.filter((n) => n.id !== 'c12'); return r; }; c.invoke = (cmd, a, opt) => (String(cmd).replace('plugin:pad|', '') === 'image_load' ? Promise.resolve(${JSON.stringify([...PNG])}) : Promise.resolve(o(cmd, a, opt)).then(cut)); })()`;
const CITE = { v: 1, use: '접촉 응력 확인에 헤르츠 점접촉식 사용', book: { pack: 'BOOK', pack_version: 'v0.1.0', book: 'physbook', book_title: '물리역학', chapter: 'hertz', chapter_title: '① 헤르츠 접촉', chapter_sha256: '' }, items: [{ anchor: 'step4', kind: 'step', title: '④ 점접촉 공식', text: '본문', eqs: [{ id: 'eq-hertz-a', text: 'a = (3FR/4E*)^(1/3)', tex: '', note: '' }], figure_svg: '<svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>' }], values: [{ id: 'F', label: '하중 F', unit: 'N', value: 100, shown: '100 N', role: 'in' }], refs: [{ book: 'K. L. Johnson, Contact Mechanics (1985)', where: '3·4장', url: '', checked: false, note: '원문 열람 못 함' }], cited_at: '2026-12-07 02:10' };
const packOf = (name) => join(PACKS, readdirSync(PACKS).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack')));
await mkdir(HOMES, { recursive: true });
await mkdir(SHOTS, { recursive: true });

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const chromeArgs = ['--headless=new', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'];
if (process.env.SMOKE_NO_SANDBOX === '1') chromeArgs.unshift('--no-sandbox');
const chrome = spawn(CHROME, chromeArgs, { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_CONFIG_HOME: join(profile, 'config'), XDG_CACHE_HOME: join(profile, 'cache'), XDG_DATA_HOME: join(profile, 'data') } });
process.on('exit', () => chrome.kill());
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 60000 });
await browser.connect(wsUrl);

// 폰 껍데기 대역: window.__ergo.phone + 빈 화면 최근 목록(ergo_pad_recent)의 답 — 판 둘과 옛 계산서 하나(폰은 판만 보인다)
const ERGO = `(() => {
  const now = Date.now();
  window.__ergo = { phone: true, invoke: async (cmd) => {
    if (cmd === 'ergo_pad_recent') return { folder_set: true, total: 3, docs: [
      { name: '이송 유닛 A', rel: '이송 유닛 A.odboard', uri: 'ergo://pad/a.odboard', modified: now - 3600e3, kind: 'odboard' },
      { name: '옛 계산서', rel: '옛 계산서.odpad', uri: 'ergo://pad/b.odpad', modified: now - 7200e3, kind: 'odpad' },
      { name: '축 검토', rel: '축/축 검토.odboard', uri: 'ergo://pad/c.odboard', modified: now - 86400e3, kind: 'odboard' },
    ] };
    throw new Error('시험 대역에 없는 명령: ' + cmd);
  } };
})()`;

// 페이지 안 도우미
const HELPERS = `(() => { window.__pl = {
  cards: () => [...document.querySelectorAll('.pl-card')].map((e) => ({ id: e.dataset.card, kind: e.dataset.kind, title: e.querySelector('.pl-title')?.textContent ?? '', info: e.querySelector('.pl-info')?.textContent ?? '', folded: e.classList.contains('bd-folded'), closed: e.classList.contains('pl-closed') })),
  card: (id) => document.querySelector('.pl-card[data-card="' + id + '"]'),
  groups: () => [...document.querySelectorAll('.pl-group')].map((e) => e.textContent),
  anchor: () => { const lt = document.querySelector('.pl-list').getBoundingClientRect().top; for (const c of document.querySelectorAll('.pl-card')) { const r = c.getBoundingClientRect(); if (r.bottom > lt + 1) return { id: c.dataset.card, off: Math.round(r.top - lt) }; } return null; },
  frames: (n) => new Promise((ok) => { let k = 0; const f = () => (++k >= n ? ok() : requestAnimationFrame(f)); requestAnimationFrame(f); }),
  vis: (el) => !!el && el.checkVisibility({ checkVisibilityCSS: true }),
  text: (id) => [...__pl.card(id).querySelectorAll('.pl-body')].map((b) => b.innerText).join('\\n'),
  // 가로 넘침: 문서·#regions·목록·카드 오른쪽 끝
  overflow: () => {
    const vw = document.documentElement.clientWidth, out = [];
    if (document.documentElement.scrollWidth > vw + 1) out.push('문서 ' + document.documentElement.scrollWidth);
    for (const sel of ['#regions', '.pl-list']) { const e = document.querySelector(sel); if (e && e.scrollWidth > e.clientWidth + 1) out.push(sel + ' ' + e.scrollWidth + '>' + e.clientWidth); }
    for (const e of document.querySelectorAll('.pl-card, .pl-top, .pl-group')) { const r = e.getBoundingClientRect(); if (r.right > vw + 1 || r.left < -1) out.push(e.className + ':' + Math.round(r.left) + '~' + Math.round(r.right)); }
    return out;
  },
  // 카드 몸 안 글이 카드 밖으로 삐져나오는가(표 가로 스크롤 상자는 제외)
  spill: () => { const out = []; for (const b of document.querySelectorAll('.pl-body')) { const br = b.getBoundingClientRect(); for (const e of b.querySelectorAll('*')) { if (!e.checkVisibility() || e.closest('svg, .pl-sheet, .bd-pscroll, .hb-table, .pad-table-wrap, .hb-grid-wrap, .sel-scroll')) continue; const r = e.getBoundingClientRect(); if (r.width && r.right > br.right + 1) { out.push(e.tagName.toLowerCase() + '.' + String(e.className).split(' ')[0] + ' +' + Math.round(r.right - br.right)); if (out.length > 5) return out; } } } return out; },
  // 눌릴 수 있는 요소(pointer-events 가 살아 있는 것) 가운데 44px 미만. scope 는 선택자.
  small: (scope) => {
    const out = [];
    for (const root of document.querySelectorAll(scope)) for (const e of root.querySelectorAll('button, input, select, textarea, summary, a[href], [role="button"]')) {
      if (e.type === 'hidden' || !e.getClientRects().length || !e.checkVisibility({ checkVisibilityCSS: true })) continue;
      const s = getComputedStyle(e); if (s.pointerEvents === 'none') continue;
      const r = e.getBoundingClientRect(); const rounded = e.type === 'radio' || e.type === 'checkbox'; const mg = (k) => parseFloat(s['margin' + k]) || 0;
      const w = r.width + (rounded ? mg('Left') + mg('Right') : 0), h = r.height + (rounded ? mg('Top') + mg('Bottom') : 0);
      if (Math.min(w, h) < 43.9) out.push((e.id || String(e.className).split(' ')[0] || e.tagName) + ' ' + w.toFixed(1) + 'x' + h.toFixed(1));
    }
    return out;
  },
}; return true; })()`;

let passes = 0, fails = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const fileOf = (p) => JSON.parse(readFileSync(p, 'utf8'));

// 판 짓기(팩이 있는 다리): c1 계산 · c2 편람(항목 하나·거르기·별표) · c3 부품(별표 한 줄) · c4 선정기(고른 형번) · c5 표(거르기) · c6 메모 · c7 빈 카드(번호·목록에서 빠짐) · 묶음 틀 하나(c1~c2 를 감쌈)
async function build(bridge, path) {
  const tools = await bridge.call('selector_tools');
  const book = tools.find((t) => t.id === 'designbook');
  const entries = book.inputs.find((i) => i.key === 'card').options.map((o) => o.value).filter((v) => v && v !== 'any');
  const d = await bridge.call('doc_new', { board: true });
  const add = (op) => bridge.call('doc_apply', { id: d.id, op: { op: 'add_card', ...op } });
  const math = (source) => ({ kind: 'math', source });
  await add({ kind: 'calc', x: 0, y: 0, width: 320, height: 200, title: '하중 계산', regions: [math('F_b := 5 N'), math('F_p := F_b * 2')] });
  await add({ kind: 'handbook', x: 400, y: 0, width: 500, height: 460, title: '설계 편람', regions: [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(entries[3]) }] }] });
  await add({ kind: 'parts', x: 0, y: 520, width: 480, height: 380, title: '부품 후보', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  await add({ kind: 'selector', x: 560, y: 520, width: 380, height: 380, title: '선정 결과', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [{ pin: 'mass_kg', text: '1234 kg' }, { pin: 'orientation', text: '"vertical"' }] }] });
  await add({ kind: 'table', x: 0, y: 960, width: 380, height: 240, title: '치수표' });
  await add({ kind: 'memo', x: 440, y: 960, width: 300, height: 200, title: '검토 메모' });
  await add({ kind: 'memo', x: 800, y: 960, width: 260, height: 160 });
  await add({ kind: 'sheet', x: 0, y: 1240, width: 400, height: 300, title: '부품표' });
  await add({ kind: 'image', x: 440, y: 1240, width: 300, height: 200, title: '구조 사진' });
  await add({ kind: 'cite', x: 0, y: 1600, width: 300, height: 200, title: '헤르츠 인용', regions: [{ kind: 'cite', spec: CITE }] });
  await add({ kind: 'sheet', x: 440, y: 1600, width: 400, height: 300, title: '숨김 시트' });
  const sum = await bridge.call('doc_summary', { id: d.id });
  const node = (id) => sum.board.nodes.find((n) => n.id === id);
  // 표: 줄 넷, 거르기(줄 칩 = ta 가 1 인 줄만)
  const spec = { columns: [{ name: 'ta', unit: null }, { name: 'tb', unit: null }, { name: 'tc', unit: null }], cells: [['1', '10', '20'], ['2', '30', '40'], ['1', '50', '60'], ['3', '70', '80']] };
  await bridge.call('doc_apply', { id: d.id, op: { op: 'kind', kind: 'table', region: node('c5').regions[0], spec } });
  const body = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '축 직경은 20 mm 로 정함 — 폰에서 읽는 메모' }] }] };
  await bridge.call('doc_apply', { id: d.id, op: { op: 'set_body', region: node('c6').regions[0], body: JSON.stringify(body) } });
  // 시트: 처음 보이는 범위(캔버스 격자는 12행·몇 열) 밖 H20 에도 값 — 읽기 표가 거기까지 보여야 한다. B3 는 식(=B2*2 → 4)
  const sheetSpec = { cells: { A1: '부품', B1: '수량', C1: '비고', A2: '축', B2: '2', C2: '강', A3: '베어링', B3: '=B2*2', H20: '끝칸 값' } };
  await bridge.call('doc_apply', { id: d.id, op: { op: 'kind', kind: 'sheet', region: node('c8').regions[0], spec: sheetSpec } });
  // 2회차: c11 = 시트 + 같은 카드 안 메모 영역(파일을 고쳐 넣음). 숨긴 행 2(spec.rows)·숨긴 열 B(spec.cols)·오류 칸 C3(=1/0)
  const hidSpec = { cells: { A1: 'a1값', B1: '숨은열값', C1: 'c1값', A2: '숨은행값', B2: 'b2', C2: 'c2', A3: 'a3값', C3: '=1/0' }, rows: { 2: 0 }, cols: { B: 0 } };
  await bridge.call('doc_apply', { id: d.id, op: { op: 'kind', kind: 'sheet', region: node('c11').regions[0], spec: hidSpec } });
  await bridge.call('doc_apply', { id: d.id, op: { op: 'kind', kind: 'image', region: node('c9').regions[0], spec: { asset_id: PNG_ID, alt: '구조 사진 대체 글' } } });
  // 별표: 부품 후보 첫 형번(쓴 줄 스냅숏)
  const pt = node('c3').regions[0];
  const wb = await bridge.call('selector_workbench', { id: d.id, region: pt, compare: [] });
  const m0 = String(wb.workbench.rows[0].model);
  await bridge.call('doc_apply', { id: d.id, op: { op: 'set_selector_evidence', region: pt, used: [{ table: '후보 형번', table_index: 0, row: 0, columns: ['형번', 'x'], cells: [m0, '1'] }], reason: '' } });
  await bridge.call('doc_save_as', { id: d.id, path });
  await bridge.call('doc_close', { id: d.id });
  // 파일을 직접 고쳐 거르기·묶음 틀·고른 형번을 넣는다(앱이 쓰는 것과 같은 JSON 꼴 — 보드 설계서 2.4)
  const f = fileOf(path);
  const tb = f.board.nodes.find((n) => n.id === 'c5');
  tb.view = { rows: [{ table: 0, col: 'ta', at: 0, keep: ['1'] }] };
  f.board.nodes.push({ id: 'g1', type: 'group', label: '축 설계', x: -20, y: -20, width: 960, height: 520 });
  // 2회차: c11 카드에 메모 영역을 하나 더(시트 영역 자리에는 표, 메모는 그대로) · 카드 밖(LOOSE) 선정기 영역 하나(입력 55 kg)
  const regs = f.sections[0].regions;
  regs.push({ id: 'sx1', type: 'text', calc_on: true, body: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '시트 옆 메모 영역' }] }] } });
  f.board.nodes.find((n) => n.id === 'c11').regions.push('sx1');
  regs.push({ id: 'loose1', type: 'selector', calc_on: true, tool_id: 'actuator', inputs: { mass_kg: '55 kg' } });
  writeFileSync(path, JSON.stringify(f));
  const entry = book.inputs.find((i) => i.key === 'card').options.find((o) => o.value === entries[3]);
  return { m0, entry: entries[3], entryLabel: entry?.label ?? entries[3] };
}

async function scene(theme, packs) {
  const tag = `${theme}-${packs ? 'packs' : 'nopacks'}`;
  const root = await mkdtemp(join(HOMES, `p6-${tag}-`));
  const maker = await startBridge(BRIDGE, join(root, 'maker'));
  for (const f of ['BOOK', 'PARTS']) await maker.call('pack_probe', { path: packOf(f) });
  const path = join(root, '이송 유닛 A.odboard');
  const info = await build(maker, path);
  maker.close();
  const bridge = await startBridge(BRIDGE, join(root, 'phone')); // 폰: 자료 루트가 따로 — 팩은 넣었을 때만 있다
  if (packs) for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
  const server = await startServer(WEB, bridge);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: 360, height: 780, deviceScaleFactor: 2, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: IMG_SHIM });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: ERGO });
  const ev = (expr) => c.evaluate(expr);
  const until = (what, expr, ms) => c.until(what, expr, ms);
  const shot = async (name) => { const r = await c.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(SHOTS, `p6-${tag}-${name}.png`), Buffer.from(r.data, 'base64')); };
  const close = () => { c.close(); server.close(); bridge.close(); };
  await c.cdp('Page.navigate', { url: server.url });
  await until('앱 시작', `!!document.querySelector('#new') && !!window.padBoard && !!window.padBoardPhone`);
  for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
  await ev(HELPERS);
  await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
  return { root, path, bridge, server, c, ev, until, shot, close, info, tag, packs };
}

// ---- 빈 화면: 폰 최근 목록 ----
async function emptyScreen(s) {
  const { ev, until, shot } = s;
  await until('빈 화면 카드', `!!document.querySelector('.es-card') && !document.querySelector('#empty-start').hidden && document.querySelectorAll('.es-doc').length > 0`, 15000);
  const names = await ev(`[...document.querySelectorAll('.es-doc-name')].map((e) => e.textContent)`);
  check(`[${s.tag}][빈 화면] 최근 목록은 판만(.odpad 는 안 보임)`, JSON.stringify(names) === JSON.stringify(['이송 유닛 A', '축 검토']), JSON.stringify(names));
  check(`[${s.tag}][빈 화면] [새 판]이 없다`, await ev(`document.querySelector('#es-new').hidden`));
  check(`[${s.tag}][빈 화면] 가로 넘침 0`, (await ev(`document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1`)), String(await ev(`document.documentElement.scrollWidth`)));
  const small = await ev(`__pl.small('#empty-start')`);
  check(`[${s.tag}][빈 화면] 누를 곳 44px 이상`, small.length === 0, JSON.stringify(small));
  await shot('empty');
}

// ---- 판 열기 ----
async function openBoard(s) {
  const { ev, until, path, server } = s;
  await ev(`window.__openPath = ${JSON.stringify(path)}`);
  await ev(`document.querySelector('#open').click()`);
  await until('폰 판 열림', `!!document.querySelector('#regions.pl-on') && document.querySelectorAll('.pl-card').length >= 6`, 30000);
  await sleep(800);
  server.log.length = 0; // 열기까지의 명령은 버리고 여기서부터 센다
  check(`[${s.tag}][열기] 판 화면(.bd-view)이 아니라 목록(.pl-on)`, await ev(`!document.querySelector('.bd-view') && !document.querySelector('#regions.bd-on')`));
}

const EDIT_CMDS = ['doc_apply', 'doc_save', 'doc_save_as', 'doc_undo', 'doc_redo', 'calc_capture', 'doc_new', 'doc_close'];

async function features(s) {
  const { ev, until, shot, tag, c, path, server, info } = s;
  const show = async (id) => { await ev(`__pl.card(${JSON.stringify(id)}).scrollIntoView({ block: 'start' }); __pl.frames(8)`); await sleep(250); };
  const ids = ['c1', 'c2', 'c3', 'c4', 'c5', 'c6', 'c7', 'c8', 'c9', 'c10', 'c11', '__loose'];
  const bytes0 = readFileSync(path);

  // 카드 목록: 읽는 순서·묶음 이름·종류·머리 요약
  const cards = await ev(`__pl.cards()`);
  check(`[${tag}][목록] 카드 열이 읽는 순서(윗줄 왼쪽부터)`, JSON.stringify(cards.map((x) => x.id)) === JSON.stringify(ids), JSON.stringify(cards.map((x) => x.id)));
  check(`[${tag}][목록] 종류`, JSON.stringify(cards.map((x) => x.kind)) === JSON.stringify(['calc', 'handbook', 'parts', 'selector', 'table', 'memo', 'memo', 'sheet', 'image', 'cite', 'sheet', 'region']), JSON.stringify(cards.map((x) => x.kind)));
  check(`[${tag}][목록] 묶음 이름 한 줄('축 설계', c1 앞)`, JSON.stringify(await ev(`__pl.groups()`)) === JSON.stringify(['축 설계']) && await ev(`document.querySelector('.pl-list > :not(.pl-empty)').className === 'pl-group'`));
  check(`[${tag}][목록] 위 줄은 '보기만 · 카드 12장'`, await ev(`document.querySelector('.pl-top').textContent`) === '보기만카드 12장');
  check(`[${tag}][머리] 표 카드는 숨긴 줄 수`, cards.find((x) => x.id === 'c5').info === '2줄 숨김', cards.find((x) => x.id === 'c5').info);
  check(`[${tag}][머리] 편람·부품·선정기는 처음에 접힘(결론만)`, ['c2', 'c3', 'c4'].every((id) => cards.find((x) => x.id === id).folded));
  if (s.packs) check(`[${tag}][머리] 선정기 머리 한 줄에 고른 형번(추천)`, /^추천 \S+/.test(cards.find((x) => x.id === 'c4').info), cards.find((x) => x.id === 'c4').info);

  // 카드마다 모습 · 가로 넘침 0 · 누를 곳 44px 이상
  const over = [], spill = [], small = [];
  const texts = {};
  for (const id of ids) {
    await show(id);
    over.push(...(await ev(`__pl.overflow()`)).map((x) => `${id} ${x}`));
    spill.push(...(await ev(`__pl.spill()`)).map((x) => `${id} ${x}`));
    small.push(...(await ev(`__pl.small('#regions')`)).map((x) => `${id} ${x}`));
    texts[id] = await ev(`__pl.text(${JSON.stringify(id)})`);
  }
  check(`[${tag}][360px] 가로 넘침 0`, over.length === 0, over.join(' | '));
  check(`[${tag}][360px] 카드 안 글이 카드 밖으로 안 나감`, spill.length === 0, spill.join(' | '));
  check(`[${tag}][360px] 누를 수 있는 곳은 모두 44px 이상`, small.length === 0, small.join(' | '));
  check(`[${tag}][계산] 결과 글 둘`, texts.c1.includes('5 (SI') && texts.c1.includes('10 (SI'), JSON.stringify(texts.c1));
  const cells = texts.c5.split(/\s+/);
  check(`[${tag}][표] 거른 줄만(ta=1 → 10·50), 숨긴 줄(30·70)은 안 보임`, ['10', '50', '20', '60'].every((v) => cells.includes(v)) && !['30', '70', '40', '80'].some((v) => cells.includes(v)), JSON.stringify(texts.c5));
  check(`[${tag}][메모] 글이 보임`, texts.c6.includes('폰에서 읽는 메모'));
  check(`[${tag}][부품] 쓴 줄(★ ${info.m0})이 보임`, texts.c3.includes('★') && texts.c3.includes(info.m0), JSON.stringify(texts.c3.slice(0, 200)));
  if (s.packs) {
    check(`[${tag}][부품] 팩이 있으면 후보 표`, texts.c3.includes('시리즈') || texts.c3.split('\n').length > 8, JSON.stringify(texts.c3.slice(0, 200)));
    check(`[${tag}][편람] 팩이 있으면 항목 표`, texts.c2.includes('Dia.') || texts.c2.length > 40, JSON.stringify(texts.c2.slice(0, 200)));
  } else {
    check(`[${tag}][부품] 팩이 없으면 안내 한 줄(원문 오류 아님)`, texts.c3.includes('후보를 구하지 못해 저장된 쓴 줄만 보입니다') && !texts.c3.includes('actuator'), JSON.stringify(texts.c3.slice(0, 200)));
  }

  // ---- 결함 찾기 1: 저장된 입력이 글로 보인다(팩이 있든 없든, 접힌 채로도) ----
  const inVis = await ev(`['c2', 'c4'].map((id) => __pl.vis(__pl.card(id).querySelector('.pl-inputs')))`);
  check(`[${tag}][입력] 편람·선정기 카드의 저장된 입력 줄이 접힌 채로 보임`, inVis.every(Boolean), JSON.stringify(inVis));
  if (s.packs) {
    check(`[${tag}][입력] 선정기: 이름표·선택지 라벨로 '반송 질량 m 1234 kg · 사용 자세 수직'`, texts.c4.includes('반송 질량 m 1234 kg') && texts.c4.includes('사용 자세 수직'), JSON.stringify(texts.c4.slice(0, 200)));
    check(`[${tag}][입력] 편람: 고른 항목의 라벨(${info.entryLabel})`, texts.c2.includes(`표 카드 보기 ${info.entryLabel}`), JSON.stringify(texts.c2.slice(0, 200)));
  } else {
    check(`[${tag}][입력] 선정기: 팩이 없으면 핀 이름과 저장 글 그대로(따옴표는 벗김)`, texts.c4.includes('mass_kg 1234 kg') && texts.c4.includes('orientation vertical') && !texts.c4.includes('"vertical"'), JSON.stringify(texts.c4.slice(0, 200)));
    check(`[${tag}][입력] 편람: 고른 항목 이름(${info.entry})`, texts.c2.includes(`card ${info.entry}`), JSON.stringify(texts.c2.slice(0, 200)));
  }
  check(`[${tag}][입력] 입력이 없는 카드(부품 c3)에는 입력 줄이 없음`, await ev(`!__pl.card('c3').querySelector('.pl-inputs')`));
  const editors = await ev(`[...document.querySelectorAll('.pl-body input:not(.hb-reason-in), .pl-body select, .pl-body textarea')].filter((e) => e.checkVisibility({ checkVisibilityCSS: true })).length`);
  check(`[${tag}][입력] 입력 칸·고르는 칸은 보이지 않음(글로만)`, editors === 0, String(editors));

  // ---- 결함 찾기 2회차: 시트 카드의 다른 영역·숨긴 행열·오류 글·카드 밖 선정기 ----
  await show('c11');
  const c11 = await ev(`(() => { const b = __pl.card('c11'), t = b.querySelector('.pl-sheet table'); return { text: __pl.text('c11'), memo: b.innerText.includes('시트 옆 메모 영역'), order: !!t && !!b.querySelector('.ProseMirror, .region.text, [data-kind=text]') , heads: t ? [...t.querySelectorAll('thead th')].map((e) => e.textContent) : null, rows: t ? [...t.querySelectorAll('tbody th')].map((e) => e.textContent) : null, err: [...b.querySelectorAll('td.sheet-error')].map((e) => ({ t: e.textContent, title: e.getAttribute('title'), small: e.querySelector('small.pl-sheet-err')?.textContent ?? null, vis: __pl.vis(e.querySelector('small')) })), canvas: !!b.querySelector('canvas'), over: __pl.overflow() }; })()`);
  check(`[${tag}][2회차 1] 시트 카드의 다른 영역(메모)도 보임 + 시트는 표`, c11.memo && !!c11.heads && !c11.canvas, JSON.stringify(c11.text.slice(0, 160)));
  check(`[${tag}][2회차 2] 숨긴 열 B·숨긴 행 2 는 표에 없음`, JSON.stringify(c11.heads) === JSON.stringify(['', 'A', 'C']) && JSON.stringify(c11.rows) === JSON.stringify(['1', '3']) && !/숨은열값|숨은행값|b2/.test(c11.text), JSON.stringify([c11.heads, c11.rows]));
  check(`[${tag}][2회차 2] 오류 칸 상세는 title 이 아니라 칸 아래 보이는 작은 글`, c11.err.length >= 1 && c11.err.every((e) => e.title === null && e.small && e.vis), JSON.stringify(c11.err));
  check(`[${tag}][2회차 2] c11 가로 넘침 0`, c11.over.length === 0, JSON.stringify(c11.over));
  check(`[${tag}][2회차] 시트 상자 overscroll-behavior 가 contain 이 아님(끝에서 쪽이 이어 움직임)`, await ev(`getComputedStyle(document.querySelector('.pl-sheet')).overscrollBehaviorY !== 'contain'`));
  await show('__loose');
  const lo = await ev(`(() => { const b = __pl.card('__loose'); return { text: __pl.text('__loose'), inputs: [...b.querySelectorAll('.pl-inputs')].map((e) => e.textContent), mark: b.querySelectorAll('.pl-mark').length, forms: [...b.querySelectorAll('.sel-form, input:not(.hb-reason-in), select')].filter((e) => __pl.vis(e)).length }; })()`);
  check(`[${tag}][2회차 3] 카드 밖 선정기 영역도 저장된 입력 글이 나옴('55 kg')`, lo.inputs.length === 1 && /55 ?kg/.test(lo.inputs[0]) && lo.forms === 0, JSON.stringify(lo));
  if (!s.packs) check(`[${tag}][2회차 3] 카드 밖 영역도 엔진 없음 표시`, lo.mark === 1, JSON.stringify(lo));

  // ---- 결함 찾기 8: 팩 없는 폰 안내는 카드마다 '가져오세요' 가 아니라 짧은 표시, 겹침 없음 ----
  check(`[${tag}][안내] '가져오세요'·'팩이 필요' 문구가 카드 안에 없음`, !ids.some((id) => /가져오세요|팩이 필요/.test(texts[id])), ids.filter((id) => /가져오세요|팩이 필요/.test(texts[id])).join(','));
  const marks = await ev(`['c2', 'c3', 'c4'].map((id) => !!__pl.card(id).querySelector('.pl-mark'))`);
  check(`[${tag}][안내] 엔진 없음 표시: ${s.packs ? '팩이 있으면 없음' : '편람·부품·선정기 카드에 짧게'}`, s.packs ? marks.every((x) => !x) : marks.every(Boolean), JSON.stringify(marks));
  if (!s.packs) {
    check(`[${tag}][안내] 부품 카드 문구가 겹치지 않음(한 번, '못했습니다:' 앞말 없음)`, texts.c3.split('후보를 구하지 못해 저장된 쓴 줄만 보입니다').length === 2 && !texts.c3.includes('구하지 못했습니다'), JSON.stringify(texts.c3.slice(0, 200)));
    check(`[${tag}][안내] 판을 열 때 안내는 한 줄(알림에 '팩이 없어' 한 번, '가져오세요' 없음)`, await ev(`(() => { const t = [...document.querySelectorAll('.toast, [role=status], [role=alert]')].map((e) => e.textContent).join('|'); return (t.match(/선정기 팩이 없어/g) ?? []).length <= 1 && !/가져오세요/.test(t); })()`));
  }

  // ---- 결함 찾기 2: 시트는 읽기 전용 HTML 표(값이 있는 범위 전체), 상자 안에서 스크롤 ----
  check(`[${tag}][시트] 처음 범위 밖 칸(H20 '끝칸 값')·식 결과(4)가 표에 있음, 식 글(=B2*2)은 안 보임`, texts.c8.includes('끝칸 값') && texts.c8.includes('베어링') && /(^|\s)4(\s|$)/.test(texts.c8) && !texts.c8.includes('=B2*2'), JSON.stringify(texts.c8.slice(0, 160)));
  const sh = await ev(`(() => { const b = document.querySelector('.pl-card[data-card="c8"] .pl-sheet'); if (!b) return null; const t = b.querySelector('table'); return { box: b.clientWidth, w: b.scrollWidth, h: b.scrollHeight, bh: b.clientHeight, cols: t.querySelectorAll('thead th').length, rows: t.querySelectorAll('tbody tr').length, canvas: !!document.querySelector('.pl-card[data-card="c8"] canvas'), focusable: b.tabIndex === 0 }; })()`);
  check(`[${tag}][시트] 표 8열(머리 포함 9)·20행, 상자보다 넓고 높아 안에서 스크롤, 캔버스 격자 없음`, !!sh && sh.cols === 9 && sh.rows === 20 && sh.w > sh.box && sh.h > sh.bh && !sh.canvas, JSON.stringify(sh));
  await show('c8');
  await ev(`document.querySelector('.pl-card[data-card="c8"] .pl-sheet').scrollTo({ left: 99999, top: 99999 }); __pl.frames(4)`);
  const edge = await ev(`(() => { const b = document.querySelector('.pl-card[data-card="c8"] .pl-sheet'), br = b.getBoundingClientRect(); const td = [...b.querySelectorAll('td')].find((e) => e.textContent === '끝칸 값'); const r = td.getBoundingClientRect(); return { inside: r.right <= br.right + 1 && r.left >= br.left - 1 && r.bottom <= br.bottom + 1, page: document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1 }; })()`);
  check(`[${tag}][시트] 끝까지 밀면 H20 칸이 상자 안에 들어오고 페이지 가로 넘침 없음`, edge.inside && edge.page, JSON.stringify(edge));
  const wheelAt = await ev(`(() => { const b = document.querySelector('.pl-card[data-card="c8"] .pl-sheet'); b.scrollTo({ left: 0, top: 0 }); const r = b.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + Math.min(r.height / 2, 60) }; })()`);
  await c.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: wheelAt.x, y: wheelAt.y, deltaX: 160, deltaY: 0 });
  await sleep(300);
  check(`[${tag}][시트] 휠 가로 넘김이 상자를 움직임`, (await ev(`document.querySelector('.pl-card[data-card="c8"] .pl-sheet').scrollLeft`)) > 0);
  await ev(`document.querySelector('.pl-card[data-card="c8"] .pl-sheet').focus()`);
  check(`[${tag}][시트] 표 상자는 초점을 받을 수 있음(키보드로 넘김)`, await ev(`document.activeElement?.classList.contains('pl-sheet')`));
  await ev(`document.activeElement?.blur?.()`);
  await ev(`document.querySelector('.pl-card[data-card="c8"] .pl-sheet').scrollTo({ left: 0, top: 0 })`);
  await show('c8');
  await shot('sheet');
  await show('c4');
  await shot('selector');
  // ---- 그림·인용 카드 ----
  await show('c9');
  const img = await ev(`(() => { const i = document.querySelector('.pl-card[data-card="c9"] .pl-body img'); return i ? { w: i.naturalWidth, h: i.naturalHeight, src: i.src.slice(0, 22), vis: i.checkVisibility() } : null; })()`).catch(() => null);
  check(`[${tag}][그림] 그림이 보임(120×60 PNG, data URL)`, !!img && img.w === 120 && img.h === 60 && img.src.startsWith('data:image/png') && img.vis, JSON.stringify(img));
  const t9 = await ev(`__pl.text('c9')`);
  check(`[${tag}][그림] '대체 글'·'동적 선택식'·저장 크기 칸 이름·안내문이 안 보임`, !/대체 글|동적 선택식|저장 최대|PNG 정지 그림|그림 선택/.test(t9), JSON.stringify(t9));
  await show('c10');
  await shot('imgcite');
  const cite = await ev(`__pl.text('c10')`);
  check(`[${tag}][인용] 교재·장·활용·값 칩(하중 F 100 N)이 보이고 [교재에서 열기]는 안 보임`, ['물리역학', '헤르츠 접촉', '활용', '점접촉식 사용', '하중 F 100 N'].every((t) => cite.includes(t)) && !cite.includes('교재에서 열기'), JSON.stringify(cite.slice(0, 240)));

  await show('c1');
  await shot('board');
  await show('c3');
  await shot('parts');
  await show('c5');
  await shot('table');

  // 접힘 단추(눌러도 파일은 안 바뀐다 — 화면 상태): 편람 펼치기 → 접기, 계산 접기 → 펴기
  const fold = (id) => ev(`__pl.card(${JSON.stringify(id)}).querySelector('.pl-fold').click(); __pl.frames(4)`);
  const st = (id) => ev(`(() => { const e = __pl.card(${JSON.stringify(id)}); return { exp: e.querySelector('.pl-fold').getAttribute('aria-expanded'), folded: e.classList.contains('bd-folded'), closed: e.classList.contains('pl-closed'), body: __pl.vis(e.querySelector('.pl-body')) }; })()`);
  await show('c2');
  await fold('c2');
  const c2open = await st('c2');
  check(`[${tag}][접힘] 편람 펼치기`, c2open.exp === 'true' && !c2open.folded, JSON.stringify(c2open));
  await sleep(300);
  await shot('handbook-open');
  await fold('c2');
  const c2shut = await st('c2');
  check(`[${tag}][접힘] 편람 다시 접기`, c2shut.exp === 'false' && c2shut.folded, JSON.stringify(c2shut));
  await show('c1');
  await fold('c1');
  const c1shut = await st('c1');
  check(`[${tag}][접힘] 계산 카드 접기 = 몸 숨김`, c1shut.exp === 'false' && c1shut.closed && !c1shut.body, JSON.stringify(c1shut));
  await fold('c1');
  const c1open = await st('c1');
  check(`[${tag}][접힘] 계산 카드 다시 펴기`, c1open.exp === 'true' && !c1open.closed && c1open.body, JSON.stringify(c1open));

  // 보기만: 영역 행 안을 진짜 마우스로 누르고·두 번 누르고·글자를 쳐도 편집이 안 간다
  const center = async (sel) => { // 보이는 행만 그려지므로(virtual.sync) 카드를 먼저 화면에 올리고 기다린 뒤 잰다
    const card = /^\.pl-card\[data-card="(\w+)"\]/.exec(sel)?.[1];
    if (card) await show(card);
    return ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return null; e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + Math.min(r.height / 2, 12) }; })()`);
  };
  const mouse = (type, p, n = 1) => c.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: n });
  const tap = async (p, n = 1) => { await mouse('mousePressed', p, n); await mouse('mouseReleased', p, n); };
  const targets = ['.pl-card[data-card="c1"] .mathview', '.pl-card[data-card="c1"] output.result', '.pl-card[data-card="c6"] .ProseMirror', '.pl-card[data-card="c5"] .pad-table td[data-col]', '.pl-card[data-card="c3"] .hb-star', '.pl-card[data-card="c4"] .pl-body', '.pl-card[data-card="c8"] .pl-sheet-t td', '.pl-card[data-card="c9"] .pl-body img'];
  let tapped = 0;
  const missed = [];
  for (const sel of targets) {
    const p = await center(sel);
    if (!p) { missed.push(sel); continue; }
    await sleep(120);
    await tap(p);
    await tap(p, 2);
    await c.cdp('Input.insertText', { text: 'x' });
    for (const k of ['a', 'Enter', 'Backspace', 'Delete']) await c.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: k, text: k.length === 1 ? k : undefined });
    tapped += 1;
  }
  await sleep(600);
  check(`[${tag}][보기만] 눌러 본 자리 ${tapped}곳(계산·결과·메모·표·별표·카드 몸·시트·그림)`, tapped >= 6, `${tapped} 없음: ${missed.join(' ')}`);
  check(`[${tag}][보기만] 작업대·대화상자가 안 뜸`, await ev(`![...document.querySelectorAll('.wb-panel, dialog[open], [role=dialog], [role=alertdialog]')].some((e) => e.checkVisibility())`));
  const sent = server.log.filter((x) => EDIT_CMDS.includes(x));
  check(`[${tag}][보기만] 편집 명령 0(${EDIT_CMDS.join('·')})`, sent.length === 0, sent.join(','));
  check(`[${tag}][보기만] 편집 칸 포커스 0·편집 가능 요소 포커스 0`, await ev(`!document.activeElement?.closest?.('.pl-body') || !document.activeElement.matches('input, textarea, select, [contenteditable], math-field')`));
  check(`[${tag}][보기만] 파일 바이트 그대로·저널 없음`, Buffer.compare(bytes0, readFileSync(path)) === 0 && !existsSync(`${path}.journal`));
  const ribbon = await ev(`['save', 'undo', 'redo', 'add-open', 'docopts-open', 'styles-open', 'new'].map((id) => { const e = document.getElementById(id); return id + ':' + (e.disabled || getComputedStyle(e).display === 'none'); })`);
  check(`[${tag}][보기만] 고치는 단추(저장·되돌리기·다시·넣기·문서 설정·스타일·새 판)가 꺼져 있음`, ribbon.every((x) => x.endsWith(':true')), ribbon.join(' '));
  check(`[${tag}][보기만] 다 만진 뒤에도 가로 넘침 0`, (await ev(`__pl.overflow()`)).length === 0);

  // ---- 결함 찾기 7: 읽기 전용은 글 고르기·복사는 되고 화면 자판은 안 뜬다 / 접근성 ----
  const ce = await ev(`[...document.querySelectorAll('.pl-body *')].filter((e) => e.isContentEditable).length`);
  check(`[${tag}][접근성] 카드 몸에 편집 가능 요소 0(contenteditable=false 로 다듬음)`, ce === 0, String(ce));
  await show('c1');
  const mv = await ev(`(() => { const m = document.querySelector('.pl-card[data-card="c1"] .mathview'); return m && { role: m.getAttribute('role'), tab: m.getAttribute('tabindex'), aria: m.getAttribute('aria-label'), us: getComputedStyle(m).userSelect, pe: getComputedStyle(m).pointerEvents }; })()`);
  await show('c6');
  const pm = await ev(`(() => { const e = document.querySelector('.pl-card[data-card="c6"] .ProseMirror'); return { pm: e && { ce: e.getAttribute('contenteditable'), us: getComputedStyle(e).userSelect, pe: getComputedStyle(e).pointerEvents, role: e.getAttribute('role') }, mv: null }; })()`);
  pm.mv = mv;
  check(`[${tag}][접근성] 메모 글 상자: contenteditable=false·글 고르기 가능·pointer-events 안 끔·textbox 역할 없음`, !!pm.pm && pm.pm.ce === 'false' && pm.pm.us === 'text' && pm.pm.pe !== 'none' && pm.pm.role !== 'textbox', JSON.stringify(pm.pm));
  check(`[${tag}][접근성] 수식 보기: '고치기' 단추 역할·초점 자리·이름 없음, 글 고르기 가능`, !!pm.mv && pm.mv.role === null && pm.mv.tab === null && pm.mv.aria === null && pm.mv.us === 'text' && pm.mv.pe !== 'none', JSON.stringify(pm.mv));
  await show('c6');
  const memoAt = await ev(`(() => { const e = document.querySelector(${JSON.stringify('.pl-card[data-card="c6"] .ProseMirror')}); const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); const n = w.nextNode(); const r = document.createRange(); const m = /\\S{2,}/.exec(n.data); r.setStart(n, m.index); r.setEnd(n, m.index + m[0].length); const b = r.getBoundingClientRect(); return { x: b.left + b.width / 2, x0: b.left + 1, x1: b.right - 1, y: b.top + b.height / 2 }; })()`);
  await sleep(120);
  await c.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: memoAt.x, y: memoAt.y });
  await tap(memoAt, 1);
  await tap(memoAt, 2);
  await sleep(200);
  const picked = await ev(`({ sel: getSelection().toString(), ae: document.activeElement?.tagName, ed: !!document.activeElement?.isContentEditable })`);
  check(`[${tag}][접근성] 메모를 두 번 눌러 글을 고를 수 있고 자판 자리(편집 요소 초점)는 안 생김`, picked.sel.trim().length > 0 && !picked.ed, JSON.stringify(picked));
  await ev(`getSelection().removeAllRanges()`);
  const roles = await ev(`({ list: document.querySelectorAll('.pl-list[role="list"], .pl-body [role="listitem"], .pl-card[role="listitem"]').length, listAnyBad: [...document.querySelectorAll('[role="list"]')].filter((l) => l.closest('.pl-list') || l === document.querySelector('.pl-list')).length, group: document.querySelectorAll('.pl-card[role="group"]').length })`);
  check(`[${tag}][접근성] 카드 목록에 list/listitem 역할을 안 씀(묶음 제목 h2·빈 안내 p 와 섞이지 않게)`, roles.list === 0 && roles.listAnyBad === 0 && roles.group >= 10, JSON.stringify(roles));
  const names = await ev(`[...document.querySelectorAll('.pl-fold')].map((b) => ({ al: b.hasAttribute('aria-label'), ex: b.getAttribute('aria-expanded'), name: b.textContent.trim(), t: b.closest('.pl-card').querySelector('.pl-title').textContent }))`);
  check(`[${tag}][접근성] 접힘 단추는 aria-label 로 머리 글을 덮지 않고 aria-expanded 를 지님(이름 = 종류·제목·요약 글)`, names.length === 12 && names.every((n) => !n.al && (n.ex === 'true' || n.ex === 'false') && n.name.includes(n.t)), JSON.stringify(names.filter((n) => n.al || !n.name.includes(n.t))));
  // 카드 몸 안 네이티브 펼침(summary)은 초점을 받고 키보드·눌러서 펼쳐진다 — 없으면 시험용 details 를 하나 끼워 넣어 본다
  const sum = await ev(`(() => { let e = document.querySelector('.pl-card[data-card="c6"] .pl-body summary'); let made = false; if (!e) { const d = document.createElement('details'); d.innerHTML = '<summary>구조 그림</summary><p>펼친 글</p>'; document.querySelector('.pl-card[data-card="c6"] .pl-body').append(d); e = d.firstChild; made = true; } e.focus(); const kept = document.activeElement === e; e.click(); const open = e.parentElement.open; return { made, kept, open }; })()`);
  await sleep(100);
  check(`[${tag}][접근성] 카드 몸 안 summary 는 초점이 유지되고 눌러 펼쳐짐${sum.made ? '(끼워 넣은 시험용)' : ''}`, sum.kept && sum.open, JSON.stringify(sum));
  await ev(`document.querySelector('.pl-card[data-card="c6"] .pl-body details:last-child')?.remove?.(); document.activeElement?.blur?.()`);

  // ---- 결함 찾기 3: 창을 숨기거나 떠나도(즉시 저장 길) 저장 명령이 안 나감 / 4: 고치는 대화상자 단축키·바꾸기 ----
  await ev(`Object.defineProperty(document, 'hidden', { value: true, configurable: true }); document.dispatchEvent(new Event('visibilitychange'))`);
  await sleep(500);
  await ev(`delete document.hidden; document.dispatchEvent(new Event('visibilitychange'))`);
  check(`[${tag}][저장] 창을 숨겨도 doc_save 0`, server.log.filter((x) => x === 'doc_save').length === 0, server.log.filter((x) => x === 'doc_save').join(','));
  const key = (k, mods) => c.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code: 'Key' + k.toUpperCase(), modifiers: mods, windowsVirtualKeyCode: k.toUpperCase().charCodeAt(0) });
  await key('y', 3); await key('d', 3);
  await sleep(500);
  const dlg = await ev(`[...document.querySelectorAll('dialog[open], [role=dialog], [role=alertdialog], .styles-panel, .docopts-panel, #docopts-panel, #styles-panel, .doc-panel')].filter((e) => e.checkVisibility()).map((e) => e.id || e.className)`);
  check(`[${tag}][단축키] Ctrl+Alt+Y(스타일)·Ctrl+Alt+D(문서 설정)가 고치는 대화상자를 안 엶`, dlg.length === 0, JSON.stringify(dlg));
  check(`[${tag}][단축키] '보기만이라 고칠 수 없습니다' 안내가 뜸`, await ev(`/보기만이라 고칠 수 없습니다/.test(document.body.innerText)`));
  await ev(`document.querySelector('#find-open').click()`);
  await sleep(300);
  await ev(`(() => { const q = document.getElementById('find-query'); q.value = '메모'; q.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await sleep(500);
  const find = await ev(`({ open: !document.getElementById('find-bar').hidden, one: document.getElementById('find-one').disabled, all: document.getElementById('find-all').disabled, rep: document.getElementById('find-replacement').disabled, count: document.getElementById('find-count').textContent })`);
  check(`[${tag}][찾기] 찾기는 열리고(일치 있음) 바꾸기·모두 바꾸기·바꿀 내용 칸은 꺼져 있음`, find.open && find.one && find.all && find.rep && /일치/.test(find.count) && !/^0개/.test(find.count), JSON.stringify(find));
  await ev(`document.getElementById('find-close')?.click?.()`);
  await sleep(150);
  check(`[${tag}][찾기] 찾은 뒤에도 편집 명령 0`, server.log.filter((x) => EDIT_CMDS.includes(x)).length === 0, server.log.filter((x) => EDIT_CMDS.includes(x)).join(','));

  // 스크롤은 살아 있다(영역 행 위에서 끌어도 목록이 움직임)
  const y0 = await ev(`document.querySelector('.pl-list').scrollTop`);
  const wheel = await center('.pl-card[data-card="c1"] .mathview');
  if (wheel) {
    await c.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: wheel.x, y: wheel.y, deltaX: 0, deltaY: 160 });
    await sleep(400);
    check(`[${tag}][스크롤] 영역 행 위에서도 목록이 움직임`, (await ev(`document.querySelector('.pl-list').scrollTop`)) !== y0, String(y0));
  }
  await ev(`document.querySelector('.pl-list').scrollTop = 0; __pl.frames(6)`);
  await sleep(300);
  await shot('top');

  // 동기화로 판 파일이 바뀌면(PC 에서 고친 것이 온 셈) 폰 목록이 다시 읽어 따라간다 — 열기만 한 판은 안 고쳤으니 덮어쓰기 물음 없이
  // 결함 찾기 5: 다시 읽어도 보던 자리와 카드별 접힘이 그대로여야 한다 — 편람(c2)을 펼치고 시트(c8)까지 내려가 둔다
  await show('c2');
  await fold('c2');
  await show('c8');
  await ev(`document.querySelector('.pl-card[data-card="c4"] .pl-fold').click(); __pl.frames(3)`); // 선정기도 펼침
  await show('c8');
  const before = await ev(`({ top: document.querySelector('.pl-list').scrollTop, anchor: __pl.anchor(), c2: !__pl.card('c2').classList.contains('bd-folded'), c4: !__pl.card('c4').classList.contains('bd-folded') })`);
  const f = fileOf(path);
  f.board.nodes.find((n) => n.id === 'c6').title = '검토 메모 개정';
  writeFileSync(path, JSON.stringify(f));
  await ev(`document.dispatchEvent(new Event('visibilitychange'))`);
  await until('외부 변경 반영', `__pl.cards().find((x) => x.id === 'c6')?.title === '검토 메모 개정'`, 15000).catch(() => {});
  await sleep(800);
  const after = await ev(`({ top: document.querySelector('.pl-list').scrollTop, anchor: __pl.anchor(), c2: !__pl.card('c2').classList.contains('bd-folded'), c4: !__pl.card('c4').classList.contains('bd-folded'), c1: !__pl.card('c1').classList.contains('pl-closed') })`);
  check(`[${tag}][바깥 변경] 다시 읽어도 카드별 접힘(편람·선정기 펼침)이 그대로`, before.c2 && before.c4 && after.c2 && after.c4, JSON.stringify({ before, after }));
  check(`[${tag}][바깥 변경] 다시 읽어도 보던 자리가 그대로(맨 위로 안 감 · 맨 위에 걸친 카드가 같고 어긋남 60px 안)`, before.top > 400 && !!before.anchor && !!after.anchor && before.anchor.id === after.anchor.id && Math.abs(after.anchor.off - before.anchor.off) <= 60, JSON.stringify({ before, after }));
  check(`[${tag}][바깥 변경] 동기화로 바뀐 판 파일을 다시 읽어 목록이 따라감`, (await ev(`__pl.cards().find((x) => x.id === 'c6')?.title`)) === '검토 메모 개정');
  check(`[${tag}][바깥 변경] 다시 읽은 뒤에도 12장·묶음 이름 그대로·편집 명령 0`, (await ev(`__pl.cards().length`)) === 12 && JSON.stringify(await ev(`__pl.groups()`)) === JSON.stringify(['축 설계']) && server.log.filter((x) => EDIT_CMDS.includes(x)).length === 0, server.log.filter((x) => EDIT_CMDS.includes(x)).join(','));
}

// ---- 실행 ----
const themes = ONLY ? [ONLY.split('-')[0]] : ['dark', 'light'];
const modes = ONLY ? [ONLY.split('-')[1] === 'packs'] : [true, false];
for (const theme of themes) for (const packs of modes) {
  const s = await scene(theme, packs);
  try {
    await emptyScreen(s);
    await openBoard(s);
    await features(s);
  } catch (e) {
    fails += 1;
    console.log(`실패: [${s.tag}] 장면이 멈춤 — ${e.message}`);
  } finally {
    s.close();
  }
}
console.log(`통과 ${passes} / 실패 ${fails}`);
chrome.kill();
process.exit(fails ? 1 : 0);
void existsSync;
