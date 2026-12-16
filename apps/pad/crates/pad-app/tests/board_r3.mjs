// 보드 3단계(계산 카드·값 칩·표 카드) 화면 시험: 실제 패드 웹(app.js + board/*)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩(BOOK·PARTS) 위에서 몬다.
// 판은 다리로 미리 짓는다: 계산 카드 둘(값을 서로 읽음) · 선정기(actuator, 영역 id 가 도구 약칭+번호) · 표 카드 · 시트 카드 · 오류 줄 계산 카드(문법·순환·이름 두 번 정의).
// 어둡게·1440 에서 기능을 본다: 값 칩을 진짜 마우스로 끌어 놓기(수식칸·원문칸·셀렉터 입력칸) · 눌러 넣기 · 줄 더하기·지우기·옮기기(되돌리기 한 번) · 대입값 접힘 ·
// 오류 안내 · 값 선 · 표 카드 거르기 · 라이브러리·머리 단추 · 자동 저장 뒤 다시 열어도 같음. 네 장면(어둡게·밝게 × 1440·640) 모두 겹침·잘림·가로 넘침 0 과 사진.
// 판 내용은 지어낸 것만. 끝에 '통과 n / 실패 m'(실패가 있으면 종료 코드 1).
// 실행: node crates/pad-app/tests/board_r3.mjs
// 환경: WB_BRIDGE · BOARD_PACKS · CHROME_PATH · BOARD_HOME=<자료 밑 뿌리> · BOARD_SHOTS=<사진 폴더> · BOARD_ONLY=<dark|light>-<1440|640> · BOARD_WEB
import { mkdir, mkdtemp } from 'node:fs/promises';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web'); // BOARD_WEB = 다른 web 폴더(기준 커밋과 견주기)
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board3/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const HOMES = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board3/home`;
const SHOTS = process.env.BOARD_SHOTS ?? `${TMP}/ErgoDesigner/board3/shots`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const ONLY = process.env.BOARD_ONLY ?? null;
const packOf = (name) => join(PACKS, readdirSync(PACKS).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack')));
await mkdir(HOMES, { recursive: true });
await mkdir(SHOTS, { recursive: true });

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_CONFIG_HOME: join(profile, 'config'), XDG_CACHE_HOME: join(profile, 'cache'), XDG_DATA_HOME: join(profile, 'data') } });
process.on('exit', () => chrome.kill()); // 시험이 중간에 던져도 띄운 Chrome 을 닫는다
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 60000 });
await browser.connect(wsUrl);

// 페이지 안 도우미: 카드 목록(접힌 카드는 높이 = 상한) · 카드 안 2단계 요소까지 재는 겹침·잘림
const HELPERS = `(() => { window.__bd = {
  cards: () => [...document.querySelectorAll('.bd-card')].filter((e) => e.dataset.card !== '__loose').map((e) => ({ id: e.dataset.card, kind: e.dataset.kind, x: parseInt(e.style.left), y: parseInt(e.style.top), w: parseInt(e.style.width), h: parseInt(e.style.height) || parseInt(e.style.maxHeight), folded: e.classList.contains('bd-folded') })),
  card: (id) => document.querySelector('.bd-card[data-card="' + id + '"]'),
  status: () => document.querySelector('.bd-status')?.textContent ?? '',
  frames: (n) => new Promise((ok) => { let k = 0; const f = () => (++k >= n ? ok() : requestAnimationFrame(f)); requestAnimationFrame(f); }),
  // 판이 거르는 표(칩 줄이 붙은 표) — 쓴 줄 모음(.hb-used)의 표는 세지 않는다
  hbRows: (id) => [...__bd.card(id).querySelectorAll('.hb-table:has(> .bd-chips) .hb-grid tr:not(.sel-head)')].filter((r) => r.checkVisibility()).length,
  hbTotal: (id) => [...__bd.card(id).querySelectorAll('.hb-table:has(> .bd-chips) .hb-grid tr:not(.sel-head)')].length,
  hbCols: (id) => [...__bd.card(id).querySelectorAll('.hb-table:has(> .bd-chips) .hb-grid tr.sel-head th')].length - 1,
  chips: (id, lbl) => [...__bd.card(id).querySelectorAll('.bd-chipline')].filter((l) => !lbl || l.getAttribute('aria-label') === lbl).flatMap((l) => [...l.querySelectorAll('.bd-chip')]),
  info: (id) => __bd.card(id).querySelector('.bd-info')?.textContent ?? '',
  wires: () => { const w = document.querySelector('.bd-wires'); return { value: +(w.dataset.value || 0), pick: +(w.dataset.pick || 0), d: [...w.querySelectorAll('.bd-wire path')].map((p) => p.getAttribute('d')).join('|') }; },
  overlaps: () => { const cs = __bd.cards(); const out = []; for (let i = 0; i < cs.length; i++) for (let j = i + 1; j < cs.length; j++) { const a = cs[i], b = cs[j]; if (a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h) out.push(a.id + '×' + b.id); } return out; },
  measure: () => {
    const root = document.querySelector('#regions');
    const vw = document.documentElement.clientWidth; const out = []; let seen = 0;
    const scrolls = (e) => { for (let a = e.parentElement; a && a !== document.body; a = a.parentElement) { const o = getComputedStyle(a).overflowX; if (o === 'auto' || o === 'scroll' || o === 'hidden' || o === 'clip') return true; } return false; };
    const label = (e) => e.tagName.toLowerCase() + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\\s+/)[0] : '') + ':' + (e.textContent || '').trim().slice(0, 14);
    // 2·3단계 판 몫(칩·값 칩 띠·부품 표·발치·범례)은 카드 몸 안이어도 잰다. 그 밖의 카드 몸 안은 영역 종류 화면(1단계 시험과 같이 뺀다)
    const mine = (e) => (!e.closest('.bd-body') || !!e.closest('.bd-chips, .bd-parts, .hb-tools, .bd-vals, .bd-tblchips')) && !e.closest('.hb-sr'); // .hb-sr = 화면 읽개 전용(일부러 1px 로 자름)
    for (const e of root.querySelectorAll('*')) {
      if (!mine(e)) continue;
      const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue; const cs = getComputedStyle(e);
      if (!e.checkVisibility({ checkVisibilityCSS: true }) || e.closest('[hidden]') || e.closest('svg') && e.tagName !== 'svg') continue;
      seen += 1;
      if ((r.right > vw + 1 || r.left < -1) && cs.position !== 'fixed' && !scrolls(e)) out.push('창 밖:' + label(e));
      if (e.hasAttribute('data-pan')) continue;
      if (e.scrollWidth > e.clientWidth + 1 && ['hidden', 'clip'].includes(cs.overflowX) && cs.textOverflow !== 'ellipsis' && e.clientWidth > 0 && !['svg', 'canvas'].includes(e.tagName.toLowerCase())) out.push('잘림:' + label(e));
      const card = e.closest('.bd-card');
      if (card && e.closest('.bd-chips')) { const cr = card.getBoundingClientRect(); if (r.right > cr.right + 1 || r.left < cr.left - 1) out.push('카드 밖:' + label(e)); }
    }
    let overlaps = 0; const pairs = [];
    for (const p of root.querySelectorAll('*')) {
      if (!mine(p) || p.closest('svg') || p.tagName === 'TR' || p.tagName === 'TABLE' || p.tagName === 'TBODY') continue;
      const kids = [...p.children].filter((k) => { const r = k.getBoundingClientRect(); const cs = getComputedStyle(k); return r.width > 2 && r.height > 2 && !['absolute', 'fixed', 'sticky'].includes(cs.position) && cs.display !== 'contents' && cs.visibility !== 'hidden'; });
      if (kids.length > 60) continue;
      for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
        const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
        const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left), oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
        if (ox > 1.5 && oy > 1.5) { overlaps += 1; if (pairs.length < 4) pairs.push(label(kids[i]) + ' × ' + label(kids[j])); }
      }
    }
    return { seen, out: out.slice(0, 6), outCount: out.length, overlaps, pairs, hscroll: document.documentElement.scrollWidth - vw };
  },
}; return true; })()`;

const fileOf = (p) => JSON.parse(readFileSync(p, 'utf8'));
const regionIn = (p, id) => fileOf(p).sections.flatMap((s) => s.regions).find((r) => r.id === id);
const nodeIn = (p, id) => fileOf(p).board.nodes.find((n) => n.id === id);

let passes = 0, fails = 0;
const DEBUG = !!process.env.BOARD_DEBUG;
// 자동 저장(1초)이 파일에 쓸 때까지 기다린다 — 상태 글자는 편집 직후 아직 '저장됨' 일 수 있다
const waitFile = async (f, ms = 8000) => { for (const t0 = Date.now(); Date.now() - t0 < ms;) { try { if (f()) return true; } catch { /* 파일 쓰는 중 */ } await sleep(150); } return false; };
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };

// 3단계 도우미: 카드 줄(영역 id)·값 칩 글·띠 안내·한 점·참조 줄
const HELPERS3 = `(() => { Object.assign(window.__bd, {
  lines: (id) => [...__bd.card(id).querySelectorAll('.bd-body > .region')].map((e) => e.dataset.regionId),
  handles: (id) => [...__bd.card(id).querySelectorAll('.bd-handle')].map((b) => b.dataset.ref),
  notes: (id, kind) => [...__bd.card(id).querySelectorAll('.bd-note' + (kind ? '.' + kind : ''))].map((n) => n.textContent),
  lns: (id) => [...__bd.card(id).querySelectorAll('.bd-ln')].map((n) => n.textContent),
  row: (rid) => document.querySelector('.region[data-region-id="' + rid + '"]'),
  pt: (el) => { el.scrollIntoView?.({ block: 'nearest' }); const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height }; },
  out: (rid) => __bd.row(rid)?.querySelector('.result')?.textContent ?? '',
  vis: (el) => !!el && el.checkVisibility({ checkVisibilityCSS: true }),
  gridRows: (id) => [...__bd.card(id).querySelectorAll('.pad-table tbody tr')].filter((r) => r.checkVisibility()).length,
  gridCols: (id) => [...__bd.card(id).querySelectorAll('.pad-table thead tr:first-child th')].filter((r) => r.checkVisibility()).length,
}); return true; })()`;

// 판 짓기(다리). 카드: c1 계산 A(F_b·F_p) · c2 계산 B(A 와 선정기 값을 읽음) · c3 선정기(actuator → 영역 id actuator1) · c4 표 · c5 시트 · c6 오류 줄 계산
async function build(bridge, path) {
  const d = await bridge.call('doc_new', { board: true });
  const add = (op) => bridge.call('doc_apply', { id: d.id, op: { op: 'add_card', ...op } });
  const math = (source) => ({ kind: 'math', source });
  await add({ kind: 'calc', x: 20, y: 20, width: 320, height: 230, regions: [math('F_b := 5 N'), math('F_p := F_b * 2')] });
  await add({ kind: 'calc', x: 380, y: 20, width: 320, height: 230, regions: [math('G := F_p + 1 N'), math('H := 1')] });
  await add({ kind: 'selector', x: 740, y: 20, width: 360, height: 300, regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  await add({ kind: 'table', x: 20, y: 290, width: 380, height: 250 });
  await add({ kind: 'sheet', x: 480, y: 340, width: 480, height: 300 });
  await add({ kind: 'calc', x: 20, y: 580, width: 440, height: 330, regions: [math('x := 1'), math('x := 2'), math('a := b + 1'), math('b := a + 1'), math('1 +')] });
  // 결함 찾기 1회차: c7 선정기(iko_lmguide — 결과가 완전, 수치 19개 → '+n') · c8 계산(불완전한 actuator1 값을 읽는 줄) · c9 편람(physbook — 수치 결과가 있는 책) · c10 부품(actuator)
  await add({ kind: 'selector', x: 1140, y: 20, width: 360, height: 300, regions: [{ kind: 'selector', tool_id: 'iko_lmguide', inputs: [] }] });
  await add({ kind: 'calc', x: 1140, y: 340, width: 320, height: 230, regions: [math('W := 1')] });
  await add({ kind: 'handbook', x: 520, y: 680, width: 500, height: 320, regions: [{ kind: 'selector', tool_id: 'physbook', inputs: [] }] });
  await add({ kind: 'parts', x: 1040, y: 610, width: 480, height: 380, regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  const sum = await bridge.call('doc_summary', { id: d.id });
  const tableRegion = sum.board.nodes.find((n) => n.id === 'c4').regions[0];
  // 선정기 영역이 생긴 뒤에 그 이름을 읽게 한다 — 읽는 이름은 새 영역 id 가 피하므로(결함 찾기 1회차 3) 먼저 써 두면 id 가 밀린다
  const selId = sum.board.nodes.find((n) => n.id === 'c3').regions[0];
  await bridge.call('doc_apply', { id: d.id, op: { op: 'set_source', region: sum.board.nodes.find((n) => n.id === 'c2').regions[1], source: `H := ${selId}.C * 1` } });
  await bridge.call('doc_apply', { id: d.id, op: { op: 'set_source', region: sum.board.nodes.find((n) => n.id === 'c8').regions[0], source: `W := ${selId}.fs_LM * 1` } });
  const spec = { columns: [{ name: 'ta', unit: null }, { name: 'tb', unit: null }, { name: 'tc', unit: null }], cells: [['1', '10', '20'], ['2', '30', '40'], ['1', '50', '60'], ['3', '70', '80']] };
  await bridge.call('doc_apply', { id: d.id, op: { op: 'kind', kind: 'table', region: tableRegion, spec } });
  await bridge.call('doc_save_as', { id: d.id, path });
  await bridge.call('doc_close', { id: d.id });
}

async function scene(theme, w) {
  const root = await mkdtemp(join(HOMES, `r3-${theme}-${w}-`));
  const bridge = await startBridge(BRIDGE, root);
  for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
  const path = join(root, '보드3.odboard');
  await build(bridge, path);
  const server = await startServer(WEB, bridge);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 1000, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  const ev = (expr) => c.evaluate(expr);
  const until = (what, expr, ms) => c.until(what, expr, ms);
  const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error('없음: ${sel.replace(/'/g, '')}'); e.click(); return true; })()`);
  await c.cdp('Page.navigate', { url: server.url });
  await until('앱 시작', `!!document.querySelector('#new') && !!window.padBoard`);
  for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
  await ev(HELPERS);
  await ev(HELPERS3);
  await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
  await ev(`window.__openPath = ${JSON.stringify(path)}`);
  await click('#open');
  await until('판 열림', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === 10`, 30000);
  await until('선정기 값 칩', `__bd.handles('c3').length > 0 && __bd.handles('c7').length > 0 && __bd.handles('c9').length > 0`, 30000);
  await until('오류 안내', `__bd.notes('c6').length > 0`, 30000);
  await until('저장', `__bd.status() === '저장됨'`, 15000);
  const saved = () => until('저장', `__bd.status() === '저장됨'`, 15000);
  const shot = async (name) => { const r = await c.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(SHOTS, `r3-${theme}-${w}-${name}.png`), Buffer.from(r.data, 'base64')); };
  const close = () => { c.close(); server.close(); bridge.close(); };
  // 진짜 마우스: 눌러 · 움직여 · 놓기(칩 끌기). from·to 는 요소 선택자 또는 {x, y}
  const pt = (t) => (typeof t === 'string' ? ev(`__bd.pt(document.querySelector(${JSON.stringify(t)}))`) : t);
  const mouse = (type, p, extra = {}) => c.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...extra });
  const drag = async (from, to) => {
    const a = await pt(from);
    await mouse('mousePressed', a);
    for (let i = 1; i <= 6; i += 1) { const b = await pt(to); await mouse('mouseMoved', { x: a.x + (b.x - a.x) * i / 6, y: a.y + (b.y - a.y) * i / 6 }); }
    await mouse('mouseReleased', await pt(to));
  };
  const press = async (sel) => { const a = await pt(sel); await mouse('mousePressed', a); await mouse('mouseReleased', a); };
  // 키 하나(눌러서 뗌) — 포커스된 요소가 받는다
  const KEYS = { Enter: 13, ArrowDown: 40, ArrowUp: 38, Tab: 9, Escape: 27 };
  const key = async (k) => { const o = { key: k, code: k, windowsVirtualKeyCode: KEYS[k], nativeVirtualKeyCode: KEYS[k], ...(k === 'Enter' ? { text: '\r' } : {}) }; await c.cdp('Input.dispatchKeyEvent', { type: 'keyDown', ...o }); await c.cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...o }); };
  return { root, path, bridge, server, c, ev, until, click, saved, shot, close, drag, press, pt, key };
}

// ---- 기능(어둡게·1440) ----
async function incompleteContrast(s, tag) {
  const { ev } = s;
  // 흐린 칩의 글 대비(결함 찾기 2회차 5): opacity 로 흐리면 2.1~2.9:1 이었다 — 색을 섞어 4.5:1 이상
  const contrast = await ev(`(() => {
    const cv = document.createElement('canvas').getContext('2d');
    const rgba = (c) => { cv.clearRect(0, 0, 1, 1); cv.fillStyle = '#000'; cv.fillStyle = c; cv.fillRect(0, 0, 1, 1); const d = cv.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
    const chip = document.querySelector('.bd-card[data-card="c3"] .bd-handle.incomplete');
    const layers = []; for (let e = chip; e; e = e.parentElement) { const c = rgba(getComputedStyle(e).backgroundColor); if (c[3] > 0) layers.push(c); if (c[3] >= 1) break; }
    let base = [255, 255, 255]; for (const l of layers.reverse()) base = base.map((v, i) => l[i] * l[3] + v * (1 - l[3]));
    const fg = rgba(getComputedStyle(chip).color); const txt = base.map((v, i) => fg[i] * fg[3] + v * (1 - fg[3]));
    const lum = (c) => { const f = c.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * f[0] + 0.7152 * f[1] + 0.0722 * f[2]; };
    const a = lum(txt), b = lum(base);
    return { ratio: Math.round(((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)) * 100) / 100, opacity: getComputedStyle(chip).opacity, aria: chip.getAttribute('aria-label') };
  })()`);
  console.log(`  흐린 칩 대비(${tag}): ${contrast.ratio}:1`);
  check(`[불완전] 흐린 칩 글 대비 4.5:1 이상(${tag}, opacity 안 씀)`, contrast.ratio >= 4.5 && contrast.opacity === '1', JSON.stringify(contrast));
  check('[불완전] 흐린 칩 aria-label 에 확인 필요', /확인 필요/.test(contrast.aria), contrast.aria);
}

async function features(s) {
  const { ev, until, click, saved, path } = s;
  const A = 'c1', B = 'c2', S = 'c3', T = 'c4', SH = 'c5', E = 'c6';

  // 영역 id: 셀렉터 영역 = 도구 약칭 + 번호, 그 밖은 r<번호>
  const ids = fileOf(path).sections.flatMap((x) => x.regions).map((r) => r.id);
  check('[id] 선정기 영역 id = actuator1(도구 약칭 + 번호)', ids.includes('actuator1'), ids.join(','));
  check('[id] 셀렉터 영역 id = 도구 약칭 + 번호(ikolmguide1·physbook1·actuator2)', ['ikolmguide1', 'physbook1', 'actuator2'].every((i) => ids.includes(i)), ids.join(','));
  check('[id] 그 밖 영역은 r<번호> 그대로', ids.filter((i) => !/^(actuator|ikolmguide|physbook)\d+$/.test(i)).every((i) => /^r\d+$/.test(i)), ids.join(','));

  // 값 칩·줄 번호·값 선
  check('[칩] 계산 카드 값 칩 = 줄이 정의한 이름', JSON.stringify(await ev(`__bd.handles('${A}')`)) === '["F_b","F_p"]', JSON.stringify(await ev(`__bd.handles('${A}')`)));
  const selH = await ev(`__bd.handles('${S}')`);
  check('[칩] 선정기 값 칩 = <영역 id>.<키>, 8개 이하', selH.length > 0 && selH.length <= 8 && selH.every((t) => t.startsWith('actuator1.')), JSON.stringify(selH));
  check('[칩] 줄이 둘 이상인 계산 카드에 줄 번호', JSON.stringify(await ev(`__bd.lns('${A}')`)) === '["1","2"]', JSON.stringify(await ev(`__bd.lns('${A}')`)));
  const wires = await ev(`__bd.wires()`);
  check('[값 선] 값 선 셋 — 계산 A → B(F_p) · 선정기 → B(actuator1) · 선정기 → 계산 c8', wires.value === 3, JSON.stringify(wires));
  check('[값 선] 선 위 글에 이름 F_p', await ev(`[...document.querySelectorAll('.bd-wire.value text')].some((t) => t.textContent.includes('F_p'))`));

  // 오류 안내
  const dup = await ev(`__bd.notes('${E}', 'duplicate')`), cyc = await ev(`__bd.notes('${E}', 'cycle')`), syn = await ev(`__bd.notes('${E}', 'syntax')`);
  check('[오류] 같은 이름 두 번 정의 안내(두 줄)', dup.length === 2 && dup.every((t) => t.includes('이름 x') && t.includes('두 번 정의')), JSON.stringify(dup));
  check('[오류] 순환 참조 안내(두 줄, 줄 번호로 가리킴)', cyc.length === 2 && cyc.every((t) => t.includes('순환 참조') && /줄 \d/.test(t)), JSON.stringify(cyc));
  check('[오류] 문법 오류 안내', syn.length >= 1 && syn.every((t) => t.includes('문법 오류')), JSON.stringify(syn));

  // ---- 결함 찾기 1회차(1·8·9) ----
  // 1: 불완전('확인 필요')한 선정 결과의 칩은 흐리게(끌기는 됨), 완전한 결과는 그대로. 그 값을 산술식에 쓴 줄은 원인 카드 이름과 함께 안내
  check('[불완전] actuator1(확인 필요) 칩은 모두 흐림 + title 에 까닭', await ev(`(() => { const h = [...__bd.card('c3').querySelectorAll('.bd-handle')]; return h.length > 0 && h.every((b) => b.classList.contains('incomplete') && /흐린 값: 확인 필요/.test(b.title)); })()`));
  check('[불완전] ikolmguide1(완전) 칩은 흐리지 않음', await ev(`(() => { const h = [...__bd.card('c7').querySelectorAll('.bd-handle')]; return h.length > 0 && h.every((b) => !b.classList.contains('incomplete')); })()`));
  const inc = await ev(`__bd.notes('c8', 'incomplete')`);
  check('[불완전] 불완전한 값을 산술식에 쓴 줄 = 원인 카드 이름이 든 안내', inc.length === 1 && /불완전한 값/.test(inc[0]) && /\(c3\)/.test(inc[0]), JSON.stringify(inc));
  // 9: 편람(physbook — 책 가운데 수치 결과가 있는 것)·부품 카드도 같은 길로 값 칩. 수치가 없는 책(designbook 등)은 칩이 없다(결과가 글·표)
  const h9 = await ev(`__bd.handles('c9')`), h10 = await ev(`__bd.handles('c10')`);
  check('[편람·부품] physbook 편람 카드 값 칩 = <영역 id>.<키>', h9.length > 0 && h9.every((t) => t.startsWith('physbook1.')), JSON.stringify(h9));
  check('[편람·부품] actuator 부품 카드 값 칩(흐림)', h10.length > 0 && h10.every((t) => t.startsWith('actuator2.')) && await ev(`[...__bd.card('c10').querySelectorAll('.bd-handle')].every((b) => b.classList.contains('incomplete'))`), JSON.stringify(h10));
  // 8: '+n' 은 누르면 나머지를 펼치고 다시 누르면(접기) 접는다 — 화면 상태, 파일은 그대로
  const f0 = JSON.stringify(fileOf(path).board);
  check("[+n] 수치가 많은 카드는 칩 8개 + '+n' 단추", (await ev(`__bd.handles('c7').length`)) === 8 && await ev(`__bd.card('c7').querySelector('button.bd-more')?.textContent`) === '+11', `${await ev(`__bd.handles('c7').length`)} ${await ev(`__bd.card('c7').querySelector('.bd-more')?.textContent`)}`);
  await ev(`__bd.card('c7').querySelector('.bd-more').click()`);
  await until("'+n' 펼침", `__bd.handles('c7').length === 19`);
  check("[+n] 누르면 19개 전부 + '접기'", (await ev(`__bd.card('c7').querySelector('.bd-more').textContent`)) === '접기' && (await ev(`__bd.card('c7').querySelector('.bd-more').getAttribute('aria-expanded')`)) === 'true');
  // 키보드로 접기: 띠가 다시 그려져도 초점이 같은 자리 단추에 남는다(결함 찾기 2회차 2)
  await ev(`__bd.card('c7').querySelector('.bd-more').focus()`);
  await s.key('Enter');
  await until("'+n' 접힘(키보드)", `__bd.handles('c7').length === 8`);
  check("[+n] 키보드로 눌러 다시 그려도 초점이 '+n' 단추에 남음", await ev(`document.activeElement === __bd.card('c7').querySelector('.bd-more')`), await ev(`document.activeElement?.tagName + '.' + document.activeElement?.className`));
  await s.key('Enter');
  await until("'+n' 펼침(키보드)", `__bd.handles('c7').length === 19`);
  check("[+n] 펼친 뒤에도 초점이 '접기' 단추에", await ev(`document.activeElement === __bd.card('c7').querySelector('.bd-more') && document.activeElement.textContent === '접기'`));
  await ev(`__bd.card('c7').querySelector('.bd-more').click()`);
  await until("'+n' 접힘", `__bd.handles('c7').length === 8`);
  check("[+n] 펼침은 화면 상태일 뿐 판 파일은 그대로", JSON.stringify(fileOf(path).board) === f0);

  // ＋ 줄 → 새 줄이 생기고 입력칸으로 간다(되돌리기 한 번)
  const apply0 = s.server.log.filter((x) => x === 'doc_apply').length;
  await click(`.bd-card[data-card="${B}"] .bd-addline`);
  await until('새 줄', `__bd.lines('${B}').length === 3`);
  await saved();
  const bLines = fileOf(path).board.nodes.find((n) => n.id === B).regions;
  check('[줄] ＋ 줄 = 같은 카드 맨 아래에 새 영역, 편집 한 번', bLines.length === 3 && s.server.log.filter((x) => x === 'doc_apply').length - apply0 === 1, JSON.stringify(bLines));
  const nl = bLines[2];
  check('[줄] 새 줄 입력칸으로 포커스', await ev(`document.activeElement?.tagName === 'MATH-FIELD' || document.activeElement?.tagName === 'TEXTAREA'`), await ev(`document.activeElement?.tagName`));

  // 값 칩 끌기 ① 수식칸(MathLive) — F_b 를 빈 줄에: 원문 F_b
  await s.drag(`.bd-card[data-card="${A}"] .bd-handle[data-ref="F_b"]`, `.region[data-region-id="${nl}"]`);
  await until('수식칸 끼움', `__bd.out('${nl}').length > 0 && __bd.status() !== '저장됨'`, 15000).catch(() => {});
  await saved();
  check('[끌기] 수식칸에 F_b → 원문 F_b(첨자 LaTeX 가 맞게 돌아옴)', await waitFile(() => regionIn(path, nl)?.source === 'F_b'), JSON.stringify(regionIn(path, nl)));
  check('[끌기] 결과 칸에 5 N', await until('결과 5', `__bd.out('${nl}').includes('5')`, 8000).then(() => true, () => false), await ev(`__bd.out('${nl}')`));

  // ② 원문칸(textarea): 원문 보기로 열고 뒤에 ' + ' 를 친 뒤 F_p 를 끌어 놓기 → 커서 자리
  await ev(`__bd.row('${nl}').querySelector('.tools .raw').click()`);
  await until('원문칸', `document.activeElement?.tagName === 'TEXTAREA'`);
  await ev(`(() => { const t = document.activeElement; t.setSelectionRange(t.value.length, t.value.length); return true; })()`);
  await s.c.cdp('Input.insertText', { text: ' + ' });
  await s.drag(`.bd-card[data-card="${A}"] .bd-handle[data-ref="F_p"]`, `.region[data-region-id="${nl}"] textarea`);
  await until('원문 끼움', `__bd.row('${nl}').querySelector('textarea').value === 'F_b + F_p'`, 10000);
  await saved();
  check('[끌기] 원문칸 커서 자리에 F_p → F_b + F_p', await waitFile(() => regionIn(path, nl)?.source === 'F_b + F_p'), JSON.stringify(regionIn(path, nl)));
  check('[끌기] 결과 15 N', await until('결과 15', `__bd.out('${nl}').includes('15')`, 8000).then(() => true, () => false), await ev(`__bd.out('${nl}')`));
  await click('#undo');
  await until('되돌림', `__bd.row('${nl}').querySelector('textarea, .mathview, math-field') && true`);
  await saved();
  check('[끌기] 되돌리기 한 번 = F_p 끼움만 빠짐', await waitFile(() => regionIn(path, nl)?.source === 'F_b'), JSON.stringify(regionIn(path, nl)));

  // ③ 정적 수식 줄(쉬는 줄)에 놓기(결함 찾기 1회차 2): 그 줄 편집기(원문칸)를 열고 끝에 글을 넣은 채 커서를 두고, 확정은 사람이 한다(바로 확정하면 생략 곱이 식을 말없이 바꾼다)
  await click(`.bd-card[data-card="${B}"] .bd-addline`);
  await until('새 줄 둘', `__bd.lines('${B}').length === 4`);
  await saved();
  const nl2 = fileOf(path).board.nodes.find((n) => n.id === B).regions[3];
  await ev(`document.activeElement?.blur?.()`);
  await s.drag(`.bd-card[data-card="${A}"] .bd-handle[data-ref="F_p"]`, `.region[data-region-id="${nl2}"]`);
  await until('정적 줄 편집기', `document.activeElement?.tagName === 'TEXTAREA' && document.activeElement.value === 'F_p'`, 15000);
  check('[끌기] 쉬는 빈 줄에 놓으면 원문칸이 열리고 끝에 글이 들어가 커서가 그 뒤', await ev(`document.activeElement.selectionStart === 3 && document.activeElement.selectionEnd === 3`));
  await sleep(1600); await saved();
  check('[끌기] 확정 전에는 파일이 그대로(말없이 식이 바뀌지 않음)', !regionIn(path, nl2)?.source, JSON.stringify(regionIn(path, nl2)));
  await ev(`document.activeElement.blur()`); // 사람이 확정한다
  check('[끌기] 포커스를 옮기면 확정 → 원문 F_p', await waitFile(() => regionIn(path, nl2)?.source === 'F_p'), JSON.stringify(regionIn(path, nl2)));
  await saved();
  // 글이 든 쉬는 줄: 끝에 공백과 함께 붙고 파일은 그대로 — 사람이 되돌리면(원문 그대로 두고 떠나면) 아무 일 없다
  const wId = fileOf(path).board.nodes.find((n) => n.id === 'c8').regions[0];
  await s.drag(`.bd-card[data-card="${A}"] .bd-handle[data-ref="F_b"]`, `.region[data-region-id="${wId}"]`);
  await until('글 든 정적 줄 편집기', `document.activeElement?.tagName === 'TEXTAREA' && document.activeElement.value === 'W := actuator1.fs_LM * 1 F_b'`, 15000);
  await sleep(1600);
  check('[끌기] 글 든 쉬는 줄도 확정 전에는 파일 그대로', regionIn(path, wId)?.source === 'W := actuator1.fs_LM * 1', JSON.stringify(regionIn(path, wId)));
  await ev(`(() => { const t = document.activeElement; t.value = 'W := actuator1.fs_LM * 1'; t.blur(); return true; })()`);
  await sleep(500); await saved();

  // ④ 눌러 넣기: 마지막으로 고른 칸(원문칸)에
  await ev(`__bd.row('${nl2}').querySelector('.tools .raw')?.click()`);
  await until('원문칸 둘', `document.activeElement?.tagName === 'TEXTAREA'`);
  await ev(`(() => { const t = document.activeElement; t.setSelectionRange(t.value.length, t.value.length); return true; })()`);
  await s.c.cdp('Input.insertText', { text: ' * ' });
  await s.press(`.bd-card[data-card="${A}"] .bd-handle[data-ref="F_b"]`);
  await until('누름 끼움', `__bd.row('${nl2}').querySelector('textarea')?.value === 'F_p * F_b'`, 10000);
  await saved();
  check('[누르기] 손잡이를 누르면 마지막 칸 커서 자리에 끼움(포커스 유지)', await waitFile(() => regionIn(path, nl2)?.source === 'F_p * F_b'), JSON.stringify(regionIn(path, nl2)));

  // ④b 키보드(결함 찾기 1회차 7): 칩에 초점을 두고 Enter → 마지막으로 고른 칸에 넣는다(눌림·끌기와 같은 길)
  await ev(`(() => { const t = document.querySelector('.region[data-region-id="${nl2}"] textarea'); t.focus(); t.value = ''; t.setSelectionRange(0, 0); return true; })()`);
  await ev(`document.querySelector('.bd-card[data-card="${A}"] .bd-handle[data-ref="F_p"]').focus()`);
  await s.key('Enter');
  await until('키보드 끼움', `document.querySelector('.region[data-region-id="${nl2}"] textarea')?.value === 'F_p'`, 10000);
  check('[키보드] 칩에서 Enter → 마지막으로 고른 칸에 끼움', true);

  // ④c 수식칸에서 칩으로(결함 찾기 2회차 1·3): 칸이 정적으로 돌아가도 그 줄의 원문칸으로 열어 넣는다. Esc = 확정 없이 열기 전 원문으로 되돌리고 닫기, Ctrl+Z 도 된다
  const gId = fileOf(path).board.nodes.find((n) => n.id === B).regions[0];
  const g0 = regionIn(path, gId).source;
  await ev(`document.activeElement?.blur?.()`); await sleep(400); await saved();
  const applies = () => s.server.log.filter((x) => x === 'doc_apply').length;
  const fOpen = async () => {
    await s.press(`.region[data-region-id="${gId}"] .mathview`);
    await until('수식칸 열림', `!!__bd.row('${gId}').querySelector('math-field') && !!document.activeElement?.closest?.('[data-region-id="${gId}"]')`, 15000);
    await ev(`document.querySelector('.bd-card[data-card="${A}"] .bd-handle[data-ref="F_p"]').focus()`); // 칩으로 Tab 한 것과 같다 — 수식칸은 떠나며 확정되고 정적으로 돌아간다
    await until('정적으로 돌아감', `!!__bd.row('${gId}').querySelector('.mathview') && !__bd.row('${gId}').querySelector('math-field')`, 15000);
    await saved();
  };
  await fOpen();
  const a0 = applies();
  await s.key('Enter');
  await until('수식칸 뒤 칩 끼움', `document.activeElement?.tagName === 'TEXTAREA' && document.activeElement.value.endsWith(' F_p')`, 15000);
  check('[키보드] 수식칸 → 칩 → Enter: 정적으로 돌아간 그 줄의 원문칸에 들어감(알림 없음)', await ev(`document.activeElement.value === ${JSON.stringify(g0 + ' F_p')}`), await ev(`document.activeElement?.value`));
  await sleep(1600);
  check('[키보드] 확정 전에는 파일 그대로', regionIn(path, gId)?.source === g0 && applies() === a0, JSON.stringify([regionIn(path, gId)?.source, applies() - a0]));
  await ev(`document.execCommand('undo')`);
  check('[Ctrl+Z] 끼운 글은 브라우저 되돌리기로 빠짐', await ev(`!document.activeElement.value.endsWith('F_p') || document.activeElement.value === ${JSON.stringify(g0)}`), await ev(`document.activeElement?.value`));
  await ev(`document.execCommand('redo')`);
  await s.key('Escape');
  await until('Esc 로 닫힘', `!!__bd.row('${gId}').querySelector('.mathview') && !__bd.row('${gId}').querySelector('textarea')`, 15000);
  await sleep(1600); await saved();
  check('[Esc] 끼운 글은 확정 없이 버려지고 열기 전 원문 그대로(편집 안 보냄)', regionIn(path, gId)?.source === g0 && applies() === a0, JSON.stringify([regionIn(path, gId)?.source, applies() - a0]));
  check('[Esc] 닫힌 줄은 정적 수식으로(원문 글 그대로)', await ev(`__bd.row('${gId}').querySelector('.mathview')?.textContent.length > 0`));
  // 칸을 떠나 확정하면(Enter·포커스 이동) 이전처럼 확정된다
  await fOpen();
  await s.key('Enter');
  await until('다시 끼움', `document.activeElement?.tagName === 'TEXTAREA' && document.activeElement.value.endsWith(' F_p')`, 15000);
  await ev(`document.activeElement.value = ${JSON.stringify(g0)}; document.activeElement.blur()`);
  await sleep(600); await saved();

  // ⑤ 선정기 결과 칩 → 계산 줄: actuator1.<키> 가 그대로 식에 든다
  const sel0 = selH[0];
  await ev(`__bd.row('${nl2}').querySelector('textarea')?.focus()`);
  await ev(`(() => { const t = document.querySelector('.region[data-region-id="${nl2}"] textarea'); t.value = ''; t.setSelectionRange(0, 0); return true; })()`);
  await s.drag(`.bd-card[data-card="${S}"] .bd-handle[data-ref="${sel0}"]`, `.region[data-region-id="${nl2}"] textarea`);
  await until('결과 칩 끼움', `document.querySelector('.region[data-region-id="${nl2}"] textarea')?.value === ${JSON.stringify(sel0)}`, 10000);
  await saved();
  check('[끌기] 선정기 결과 칩 → 식에 <영역 id>.<키>', await waitFile(() => regionIn(path, nl2)?.source === sel0), JSON.stringify(regionIn(path, nl2)));
  check('[끌기] 그 줄이 선정기 값을 읽음 → 값 선 유지(선정기 → B)', (await ev(`__bd.wires().value`)) >= 2);

  // ⑤b 완전한 선정 결과의 칩은 실제로 계산에 쓰인다(결함 찾기 1회차 1): c8 에 새 줄을 더해 ikolmguide1.<키> 를 끌어 놓으면 오류 없이 수치가 나온다
  const iko = await ev(`__bd.handles('c7')`);
  const ikoKey = iko.find((t) => t === 'ikolmguide1.fs') ?? iko[0];
  await ev(`document.activeElement?.blur?.()`);
  await click(`.bd-card[data-card="c8"] .bd-addline`);
  await until('c8 새 줄', `__bd.lines('c8').length === 2`);
  await saved();
  const q = fileOf(path).board.nodes.find((n) => n.id === 'c8').regions[1];
  await s.drag(`.bd-card[data-card="c7"] .bd-handle[data-ref="${ikoKey}"]`, `.region[data-region-id="${q}"]`);
  check('[계산] 완전한 선정 결과의 칩 → 줄 원문 <영역 id>.<키>', await waitFile(() => regionIn(path, q)?.source === ikoKey), JSON.stringify(regionIn(path, q)));
  await until('계산 결과', `/[0-9]/.test(__bd.out('${q}'))`, 15000);
  check('[계산] 그 줄은 오류 없이 수치가 나옴(불완전하지 않은 값은 산술에 쓰인다)', !(await ev(`!!__bd.row('${q}').querySelector('.result.error')`)) && /[0-9]/.test(await ev(`__bd.out('${q}')`)), await ev(`__bd.out('${q}')`));
  await ev(`(() => { const t = document.querySelector('.region[data-region-id="${q}"] textarea'); return !!t; })()`);
  // 산술식에 쓰면 곱 결과가 나온다: `<칩> * 2`
  await ev(`__bd.row('${q}').querySelector('.tools .raw')?.click()`);
  await until('원문칸 q', `document.activeElement?.tagName === 'TEXTAREA'`);
  await ev(`(() => { const t = document.activeElement; t.setSelectionRange(t.value.length, t.value.length); return true; })()`);
  await s.c.cdp('Input.insertText', { text: ' * 2' });
  await ev(`document.activeElement.blur()`);
  check('[계산] 칩 값으로 산술(<칩> * 2)이 계산됨 — 완전한 결과는 그대로 쓰임', await until('산술 결과', `/[0-9]/.test(__bd.out('${q}')) && !__bd.row('${q}').querySelector('.result.error')`, 15000).then(() => true, () => false), await ev(`__bd.out('${q}')`));
  check('[계산] 불완전한 결과를 쓴 줄은 안내가 따로 있음(위 [불완전])', (await ev(`__bd.notes('c8', 'incomplete')`)).length === 1);

  // ⑥ 셀렉터 영역의 입력 핀 칸에 놓기. 작업대 도구(c3)의 입력 칸은 겹침 판(모달)이 가져 판에서 끌어 놓을 수 없고, 핀 칸은 작업대가 켜져 숨어 있어
  //    끌어 놓기로는 못 닿는다 — 칸 찾기(refTarget)·끼우기(insertRef)를 숨은 핀 칸에 바로 불러 본다(같은 함수가 끌기에서도 불린다).
  const pin = await ev(`(() => { const row = [...document.querySelectorAll('.bd-card[data-card="c3"] .region')][0]; const e = row?.querySelector('input.sel-in'); if (!e) return null; e.dataset.r3pin = '1'; return e.title; })()`);
  check('[끌기] 선정기 카드에 입력 핀 칸이 있다', !!pin);
  if (pin) {
    const ok = await ev(`(() => { const e = document.querySelector('[data-r3pin="1"]'); e.value = ''; const t = padRefDrop.target(e); if (!t) return false; padRefDrop.insert(t, 'F_b'); return e.value === 'F_b'; })()`);
    check('[끌기] 셀렉터 입력 핀 칸에 F_b 가 칸 값으로(입력 이벤트 — 손으로 친 것과 같은 길)', ok);
    check('[끌기] 영역 밖 칸(찾기 상자)은 받지 않음', await ev(`padRefDrop.target(document.querySelector('.bd-search')) === null`));
    check('[끌기] 칸에 끼운 글이 영역에 확정됨(질량 칸에 F_b 는 단위가 달라 오류 — 식이 그대로 영역에 든다)', await waitFile(() => JSON.stringify(regionIn(path, 'actuator1')?.inputs ?? []).includes('F_b')), JSON.stringify(regionIn(path, 'actuator1')?.inputs));
    await ev(`(() => { const e = document.querySelector('[data-r3pin="1"]'); e.value = ''; e.dispatchEvent(new Event('input', { bubbles: true })); e.blur(); return true; })()`); // 칸을 비워 영역을 처음대로(이 뒤 장면이 선정기 값 칩을 쓴다)
    check('[끌기] 칸을 비우면 핀이 문서에서 빠짐', await waitFile(() => !JSON.stringify(regionIn(path, 'actuator1')?.inputs ?? []).includes('F_b')), JSON.stringify(regionIn(path, 'actuator1')?.inputs));
  }

  // ⑦ 놓을 수 없는 곳에 놓기: 아무 일 없이 안내만
  await sleep(1200); await saved(); // 앞 칸 끼움의 확정·저장이 끝난 뒤에 견준다
  const before = JSON.stringify(fileOf(path).sections);
  await s.drag(`.bd-card[data-card="${A}"] .bd-handle[data-ref="F_b"]`, `.bd-card[data-card="${T}"] .bd-title`);
  await sleep(300);
  check('[끌기] 놓을 수 없는 곳(카드 머리)에 놓아도 문서는 그대로', JSON.stringify(fileOf(path).sections) === before);
  check('[끌기] 끌기가 끝나면 잔재 없음(그림자·표시)', await ev(`!document.querySelector('.bd-ghost') && !document.querySelector('.bd-drop')`));
}

async function features2(s) {
  const { ev, until, click, saved, path } = s;
  const A = 'c1', T = 'c4', SH = 'c5';
  const regionsOf = (card) => nodeIn(path, card).regions;

  // 줄 옮기기(↑): 카드 안 순서만 바뀐다 — 영역 순서·값은 그대로, 되돌리기 한 번
  const [l1, l2] = await ev(`__bd.lines('${A}')`);
  const a0 = s.server.log.filter((x) => x === 'doc_apply').length;
  await ev(`__bd.row('${l2}').querySelector('.tools .up').click()`);
  await until('줄 위로', `__bd.lines('${A}')[0] === '${l2}'`);
  await saved();
  check('[순서] ↑ → 카드 regions 순서가 바뀜(파일)', JSON.stringify(regionsOf(A)) === JSON.stringify([l2, l1]), JSON.stringify(regionsOf(A)));
  check('[순서] 줄 번호·값 칩이 새 순서를 따름', JSON.stringify(await ev(`__bd.handles('${A}')`)) === '["F_p","F_b"]', JSON.stringify(await ev(`__bd.handles('${A}')`)));
  check('[순서] 옮기기 = 편집 한 번', s.server.log.filter((x) => x === 'doc_apply').length - a0 === 1);
  check('[순서] 값은 그대로(F_p 10 N)', (await ev(`__bd.out('${l2}')`)).includes('10'), await ev(`__bd.out('${l2}')`));
  await click('#undo');
  await until('순서 되돌림', `__bd.lines('${A}')[0] === '${l1}'`);
  await saved();
  check('[순서] 되돌리기 한 번 = 처음 순서', JSON.stringify(regionsOf(A)) === JSON.stringify([l1, l2]), JSON.stringify(regionsOf(A)));
  // ↑ 를 누른 직후(대기 중) ＋ 줄: 새 줄은 바뀐 순서의 끝에 붙는다 — 끝 줄을 누른 순간이 아니라 차례가 왔을 때 정한다(결함 찾기 1회차, 확인 필요)
  await ev(`(() => { __bd.row('${l2}').querySelector('.tools .up').click(); __bd.card('${A}').querySelector('.bd-addline').click(); return true; })()`);
  await until('줄 셋', `__bd.lines('${A}').length === 3`, 15000);
  await saved();
  const r3 = regionsOf(A);
  check('[순서] ↑ 직후 ＋ 줄 = 바뀐 순서([l2, l1])의 끝에 새 줄', r3.length === 3 && r3[0] === l2 && r3[1] === l1, JSON.stringify(r3));
  await click('#undo'); await until('줄 하나 되돌림', `__bd.lines('${A}').length === 2`, 15000);
  await click('#undo'); await until('순서 되돌림 둘', `__bd.lines('${A}')[0] === '${l1}'`, 15000);
  await saved();
  check('[순서] 되돌리기 둘 = 처음 순서', JSON.stringify(regionsOf(A)) === JSON.stringify([l1, l2]), JSON.stringify(regionsOf(A)));
  await ev(`__bd.row('${l1}').querySelector('.tools .up').click()`); // 맨 위 줄을 위로: 아무 일도 없다(문서 순서로 새지 않는다)
  await sleep(300);
  check('[순서] 맨 위 줄 ↑ 는 아무 일 없음', JSON.stringify(regionsOf(A)) === JSON.stringify([l1, l2]) && JSON.stringify(await ev(`__bd.lines('${A}')`)) === JSON.stringify([l1, l2]));

  // 줄 지우기 → 값 선·칩이 사라지고, 되돌리기 한 번에 돌아온다
  const vBefore = (await ev(`__bd.wires()`)).value;
  await ev(`__bd.row('${l2}').querySelector('.tools .del').click()`);
  await until('줄 지움', `__bd.lines('${A}').length === 1`);
  await saved();
  check('[줄] 줄 지우기 → 카드 regions 에서 빠짐', JSON.stringify(regionsOf(A)) === JSON.stringify([l1]), JSON.stringify(regionsOf(A)));
  check('[줄] 지운 줄(F_p)을 읽던 값 선의 이름이 사라짐', !(await ev(`[...document.querySelectorAll('.bd-wire.value text')].some((t) => t.textContent.includes('F_p'))`)));
  check('[줄] 줄이 하나면 줄 번호 띠 없음', JSON.stringify(await ev(`__bd.lns('${A}')`)) === '[]', JSON.stringify(await ev(`__bd.lns('${A}')`)));
  await click('#undo');
  await until('줄 되돌림', `__bd.lines('${A}').length === 2`);
  await saved();
  check('[줄] 되돌리기 한 번 = 줄 돌아옴(같은 자리)', JSON.stringify(regionsOf(A)) === JSON.stringify([l1, l2]), JSON.stringify(regionsOf(A)));
  check('[줄] 값 선 돌아옴', (await ev(`__bd.wires().value`)) === vBefore);

  // 대입값: 줄에서 켜면 보이고, 카드 접힘 단추가 가린다(파일 view.fold.steps) · 줄 대입값 단추는 접힘을 풀어 준다
  check('[대입값] 켠 줄이 없으면 접힘 단추 없음', await ev(`__bd.card('${A}').querySelector('.bd-stepsbtn').hidden`));
  await ev(`__bd.row('${l2}').querySelector('.tools .steps').click()`);
  await until('대입값 줄', `!!__bd.row('${l2}').querySelector('.steps-line') && __bd.vis(__bd.row('${l2}').querySelector('.steps-line'))`, 15000);
  await saved();
  check('[대입값] 줄에서 켜면 대입값이 보임', (await ev(`__bd.row('${l2}').querySelector('.steps-line').textContent`)).length > 0);
  check('[대입값] 켠 줄이 있으면 접힘 단추 보임', await ev(`!__bd.card('${A}').querySelector('.bd-stepsbtn').hidden`));
  await click(`.bd-card[data-card="${A}"] .bd-stepsbtn`);
  await until('대입값 접힘', `__bd.card('${A}').classList.contains('bd-nosteps') && !__bd.vis(__bd.row('${l2}').querySelector('.steps-line'))`);
  await saved();
  check('[대입값] 접으면 파일 view.fold.steps = true', await waitFile(() => nodeIn(path, A).view?.fold?.steps === true), JSON.stringify(nodeIn(path, A).view));
  check('[대입값] 접어도 줄의 show_steps 는 그대로', regionIn(path, l2)?.show_steps === true, JSON.stringify(regionIn(path, l2)));
  // 접힌 카드에서 줄의 대입값 단추(결함 찾기 1회차 10): 펴기만 한다 — 켜 둔 줄이 꺼지지 않고, 편집은 한 번
  const st0 = s.server.log.filter((x) => x === 'doc_apply').length;
  await ev(`__bd.row('${l2}').querySelector('.tools .steps').click()`);
  await until('줄 단추로 펴짐', `!__bd.card('${A}').classList.contains('bd-nosteps') && __bd.vis(__bd.row('${l2}').querySelector('.steps-line'))`, 15000);
  await saved();
  check('[대입값] 접힌 카드에서 줄 단추 = 펴기만(파일 fold.steps 없음 · 그 줄 대입값은 켠 채)', await waitFile(() => !('steps' in (nodeIn(path, A).view?.fold ?? {})) && regionIn(path, l2)?.show_steps === true), JSON.stringify([nodeIn(path, A).view, regionIn(path, l2)?.show_steps]));
  check('[대입값] 펴기 = 편집 한 번', s.server.log.filter((x) => x === 'doc_apply').length - st0 === 1, String(s.server.log.filter((x) => x === 'doc_apply').length - st0));
  await click(`.bd-card[data-card="${A}"] .bd-stepsbtn`);
  await until('다시 접힘', `__bd.card('${A}').classList.contains('bd-nosteps')`);
  await saved();
  // 꺼 둔 줄(l1)의 단추: 펴기 + 켜기를 한 묶음(편집 한 번, 되돌리기 한 번)으로
  const st1 = s.server.log.filter((x) => x === 'doc_apply').length;
  await ev(`__bd.row('${l1}').querySelector('.tools .steps').click()`);
  await until('꺼진 줄 단추로 펴짐', `!__bd.card('${A}').classList.contains('bd-nosteps')`, 15000);
  await saved();
  check('[대입값] 접힌 카드의 꺼진 줄 단추 = 펴기 + 켜기 한 묶음(편집 한 번)', await waitFile(() => !('steps' in (nodeIn(path, A).view?.fold ?? {})) && regionIn(path, l1)?.show_steps === true) && s.server.log.filter((x) => x === 'doc_apply').length - st1 === 1, String(s.server.log.filter((x) => x === 'doc_apply').length - st1));
  await click('#undo');
  await until('묶음 되돌림', `__bd.card('${A}').classList.contains('bd-nosteps')`);
  await saved();
  check('[대입값] 되돌리기 한 번 = 접힘·켜기 둘 다 돌아감', await waitFile(() => nodeIn(path, A).view?.fold?.steps === true && regionIn(path, l1)?.show_steps !== true && regionIn(path, l2)?.show_steps === true), JSON.stringify([nodeIn(path, A).view, regionIn(path, l1)?.show_steps]));

  // 표 카드: 칩으로 거르기(줄·열) — 영역 그리기는 그대로, 파일 view, 발치 숨긴 수, 전체 보기, 되돌리기 한 번
  check('[표] 표 카드에 표가 그려짐(4줄·3열)', (await ev(`__bd.gridRows('${T}')`)) === 4 && (await ev(`__bd.gridCols('${T}')`)) === 3, `${await ev(`__bd.gridRows('${T}')`)} ${await ev(`__bd.gridCols('${T}')`)}`);
  const chip = (lbl) => `[...__bd.card('${T}').querySelectorAll('.bd-chip')].find((b) => b.textContent === ${JSON.stringify(lbl)})`;
  check('[표] 줄 칩 = 첫 열 값마다(가·나·다)', JSON.stringify(await ev(`[...__bd.card('${T}').querySelectorAll('.bd-chipline')[0].querySelectorAll('.bd-chip')].map((b) => b.textContent)`)) === '["1","2","3"]', JSON.stringify(await ev(`[...__bd.card('${T}').querySelectorAll('.bd-chip')].map((b) => b.textContent)`)));
  const ta0 = s.server.log.filter((x) => x === 'doc_apply').length;
  await ev(`${chip('1')}.click()`);
  await until('표 줄 거름', `__bd.gridRows('${T}') === 2`);
  await saved();
  check('[표] 줄 칩 → 그 값 줄만(2줄)', (await ev(`__bd.gridRows('${T}')`)) === 2);
  check('[표] 발치에 숨긴 줄 수', (await ev(`__bd.info('${T}')`)) === '2줄 숨김', await ev(`__bd.info('${T}')`));
  const tv = nodeIn(path, T).view;
  check('[표] 파일 view.rows(table 0, keep 1)', tv?.rows?.length === 1 && tv.rows[0].table === 0 && JSON.stringify(tv.rows[0].keep) === '["1"]', JSON.stringify(tv));
  check('[표] 칩 하나 = 편집 한 번', s.server.log.filter((x) => x === 'doc_apply').length - ta0 === 1);
  await ev(`__bd.card('${T}').querySelector('.bd-chiptog').click()`);
  await until('열 칩 펼침', `__bd.card('${T}').querySelectorAll('.bd-chipline')[1]?.querySelectorAll('.bd-chip').length === 4`);
  await ev(`${chip('tc')}.click()`);
  await until('열 숨김', `__bd.gridCols('${T}') === 2`);
  await saved();
  check('[표] 열 칩 → 열 숨김, 파일 view.cols', nodeIn(path, T).view?.cols?.[0]?.keep?.length === 2, JSON.stringify(nodeIn(path, T).view));
  await click('#undo');
  await until('열 되돌림', `__bd.gridCols('${T}') === 3`);
  await saved();
  check('[표] 되돌리기 한 번 = 열 하나 되돌림(줄 거르기는 그대로)', (await ev(`__bd.gridRows('${T}')`)) === 2);
  await ev(`__bd.card('${T}').querySelector('.bd-allbtn').click()`);
  await until('전체 보기', `__bd.gridRows('${T}') === 4`);
  await saved();
  check('[표] 전체 보기 → 거르기 모두 풀림(view 에 rows·cols·pin 없음)', !('rows' in (nodeIn(path, T).view ?? {})) && !('cols' in (nodeIn(path, T).view ?? {})), JSON.stringify(nodeIn(path, T).view));
  await ev(`${chip('1')}.click()`);
  await until('표 줄 다시 거름', `__bd.gridRows('${T}') === 2`);
  await saved();
  // 거른 표 카드에서 키보드(결함 찾기 1회차 5): 숨은 줄은 건너뛰어 초점을 잃지 않고, 이어 친 글이 들어간다
  const cellSel = (r, c) => `.bd-card[data-card="${T}"] .pad-table td[data-row="${r}"][data-col="${c}"]`;
  await s.press(cellSel(2, 1)); // 보이는 첫 줄(데이터 0행, '10')
  await until('표 칸 편집', `!!__bd.card('${T}').querySelector('.pad-table td input, .pad-table td textarea') && document.activeElement?.closest('.pad-table')`, 10000);
  await s.key('ArrowDown'); // 데이터 1행('30')은 숨음 → 2행('50')으로
  await until('보이는 다음 줄', `(document.activeElement?.value ?? '') === '50'`, 10000);
  check('[표] 거른 표에서 ↓ = 숨은 줄을 건너 보이는 다음 줄로(초점 유지)', await ev(`!!document.activeElement?.closest('.pad-table') && __bd.vis(document.activeElement)`));
  await ev(`document.activeElement.select?.()`);
  await s.c.cdp('Input.insertText', { text: '55' });
  await s.key('Enter'); // 다음 보이는 줄이 없으면(끝) 제자리에서 확정
  await saved();
  check('[표] 이어 친 글이 들어감(숨은 줄로 새지 않음)', await waitFile(() => regionIn(path, nodeIn(path, T).regions[0])?.cells?.[2]?.[1] === '55' && regionIn(path, nodeIn(path, T).regions[0])?.cells?.[1]?.[1] === '30'), JSON.stringify(regionIn(path, nodeIn(path, T).regions[0])?.cells));
  await click('#undo');
  await saved();
  check('[표] 되돌리기 한 번 = 그 칸만 돌아옴', await waitFile(() => regionIn(path, nodeIn(path, T).regions[0])?.cells?.[2]?.[1] === '50'), JSON.stringify(regionIn(path, nodeIn(path, T).regions[0])?.cells));
  // 시트 카드: 영역 그리기가 카드 안에서 그려짐
  check('[시트] 시트 카드에 시트 영역이 그려짐(높이 30 이상)', await ev(`(() => { const r = __bd.card('${SH}').querySelector('.bd-body > .region'); return !!r && r.offsetHeight > 30; })()`));

  // 라이브러리·머리 단추: 계산·표·시트 카드를 넣을 수 있다
  const heads = await ev(`[...document.querySelectorAll('.bd-adds .bd-btn')].map((b) => b.dataset.add).join(',')`);
  check('[넣기] 머리 단추에 계산·표·시트', heads === 'handbook,parts,selector,calc,table,sheet,memo', heads);
  const libKinds = await ev(`[...document.querySelectorAll('.bd-lib .bd-grp')].map((g) => g.textContent).join('|')`);
  check('[넣기] 라이브러리 묶음에 계산·표·시트', /계산 1/.test(libKinds) && /표 1/.test(libKinds) && /시트 1/.test(libKinds), libKinds);
  const n0 = await ev(`__bd.cards().length`);
  for (const k of ['calc', 'table', 'sheet']) {
    await click(`.bd-adds [data-add="${k}"]`);
    await until(`${k} 카드`, `__bd.cards().length === ${n0 + (['calc', 'table', 'sheet'].indexOf(k) + 1)}`);
  }
  await saved();
  const made = fileOf(path).board.nodes.slice(-3);
  check('[넣기] 계산·표·시트 카드가 파일에 들어감(각 영역 하나)', JSON.stringify(made.map((n) => [n.kind, n.regions.length])) === '[["calc",1],["table",1],["sheet",1]]', JSON.stringify(made.map((n) => [n.kind, n.regions.length])));
  check('[넣기] 새 카드끼리 겹치지 않음', (await ev(`__bd.overlaps()`)).length === 0, JSON.stringify(await ev(`__bd.overlaps()`)));
  // 새 계산 카드의 새 줄에 값 칩을 놓을 수 있다 = 위 끌기 시험이 같은 길
  await ev(`Object.assign(window.__bd, { state: () => JSON.stringify(__bd.cards().map((c) => [c.id, c.kind, __bd.lines(c.id).length, __bd.handles(c.id), __bd.notes(c.id).length, __bd.card(c.id).classList.contains('bd-nosteps'), __bd.card(c.id).classList.contains('bd-folded'), __bd.gridRows(c.id), __bd.gridCols(c.id)])) })`);
  await saved();
}

// 자동 저장 뒤 다시 열어도 같다: 파일을 새 다리로 열어 다시 저장한 것과 비교 · 화면 상태를 다시 열기 전후로 비교
async function reopen(s) {
  const { ev, until, click, path } = s;
  const before = await ev(`__bd.state()`);
  const f0 = fileOf(path);
  const root2 = await mkdtemp(join(HOMES, 'r3-reopen-'));
  const b2 = await startBridge(BRIDGE, root2);
  try {
    for (const f of ['BOOK', 'PARTS']) await b2.call('pack_probe', { path: packOf(f) });
    const d = await b2.call('doc_open', { path });
    const path2 = join(root2, '다시.odboard');
    await b2.call('doc_save_as', { id: d.id, path: path2 });
    const f1 = fileOf(path2);
    check('[다시 열기] 열어서 다시 저장해도 판·영역이 같다', JSON.stringify(f1.board) === JSON.stringify(f0.board) && JSON.stringify(f1.sections) === JSON.stringify(f0.sections), `판 ${JSON.stringify(f1.board) === JSON.stringify(f0.board)} 영역 ${JSON.stringify(f1.sections) === JSON.stringify(f0.sections)}`);
    check('[다시 열기] 파일 버전 그대로(1.10)', JSON.stringify(f1.meta.format_version) === JSON.stringify({ major: 1, minor: 10 }) && JSON.stringify(f0.meta.format_version) === JSON.stringify({ major: 1, minor: 10 }), JSON.stringify([f0.meta.format_version, f1.meta.format_version]));
    await b2.call('doc_close', { id: d.id });
  } finally { b2.close(); }
  // 화면: 같은 파일을 다시 열면 같은 화면(줄·칩·안내·접힘·표 거르기)
  await ev(`window.__openPath = ${JSON.stringify(path)}`);
  await s.c.cdp('Page.reload');
  await until('앱 다시 시작', `!!document.querySelector('#new') && !!window.padBoard`);
  await sleep(500);
  await ev(HELPERS); await ev(HELPERS3);
  await ev(`window.__openPath = ${JSON.stringify(path)}`);
  await click('#open');
  await until('판 다시 열림', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === ${f0.board.nodes.filter((n) => n.type === 'card').length}`, 30000);
  await ev(`[...document.querySelectorAll('.bd-zooms .bd-btn')].find((b) => b.textContent === '맞춰 보기').click()`); // 저장된 보는 자리가 판 밖일 수 있다 — 보이는 카드만 그린다(가상화)
  await until('칩 다시', `__bd.handles('c3').length > 0 && __bd.notes('c6').length > 0 && __bd.gridRows('c4') > 0`, 30000).catch(async (e) => { console.log('다시 열기 상태', await ev(`JSON.stringify([__bd.handles('c3').length, __bd.notes('c6').length, __bd.gridRows('c4'), __bd.cards().length, __bd.card('c3').innerText.slice(0, 160), __bd.card('c3').className, __bd.status()])`)); await s.shot('reopen-fail'); throw e; });
  await ev(`Object.assign(window.__bd, { state: () => JSON.stringify(__bd.cards().map((c) => [c.id, c.kind, __bd.lines(c.id).length, __bd.handles(c.id), __bd.notes(c.id).length, __bd.card(c.id).classList.contains('bd-nosteps'), __bd.card(c.id).classList.contains('bd-folded'), __bd.gridRows(c.id), __bd.gridCols(c.id)])) })`);
  const after = await ev(`__bd.state()`);
  check('[다시 열기] 다시 연 화면이 같다(줄·값 칩·안내·접힘·표 거르기)', before === after, `\n  전 ${before.slice(0, 300)}\n  후 ${after.slice(0, 300)}`);
}

// ---- 장면 ----
const report = [];
for (const theme of ['dark', 'light']) {
  for (const w of [1440, 640]) {
    const tag = `${theme}-${w}`;
    if (ONLY && ONLY !== tag) continue;
    const s = await scene(theme, w);
    try {
      await incompleteContrast(s, tag);
      if (tag === 'dark-1440') { await features(s); await features2(s); await reopen(s); }
      else {
        // 같은 모습으로: 대입값 켬 · 표 줄 칩 하나 · 선정기 펼침
        const l2 = (await s.ev(`__bd.lines('c1')`))[1];
        await s.ev(`__bd.row('${l2}').querySelector('.tools .steps').click()`);
        await s.until('대입값', `__bd.vis(__bd.row('${l2}').querySelector('.steps-line'))`, 15000);
        await s.ev(`[...__bd.card('c4').querySelectorAll('.bd-chip')].find((b) => b.textContent === '1').click()`);
        await s.until('표 거름', `__bd.gridRows('c4') === 2`);
        await s.ev(`__bd.card('c3').querySelector('.bd-src').click()`);
        await s.until('선정기 펼침', `!__bd.card('c3').classList.contains('bd-folded')`);
        await s.saved();
      }
      await s.ev(`[...document.querySelectorAll('.bd-zooms .bd-btn')].find((b) => b.textContent === '맞춰 보기').click()`);
      await s.ev(`__bd.frames(4)`);
      await s.shot('fit');
      const fitM = await s.ev(`__bd.measure()`);
      await s.click('.bd-zooms .bd-zoom');
      await s.ev(`__bd.frames(4)`);
      await s.shot('100');
      const ms = [fitM, await s.ev(`__bd.measure()`)];
      const ov = await s.ev(`__bd.overlaps()`);
      const outCount = ms.reduce((a, m) => a + m.outCount, 0), overlaps = ms.reduce((a, m) => a + m.overlaps, 0), hs = Math.max(...ms.map((m) => m.hscroll));
      check(`${tag} 카드 겹침 0`, ov.length === 0, JSON.stringify(ov));
      check(`${tag} 잘림·창 밖·형제 겹침 0`, outCount + overlaps === 0, JSON.stringify(ms.map((m) => ({ out: m.out, pairs: m.pairs }))));
      check(`${tag} 가로 넘침 0`, hs <= 0, String(hs));
      check(`${tag} 페이지 예외 0`, s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').length === 0, JSON.stringify(s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails?.exception?.description ?? x.params.exceptionDetails?.text).slice(0, 3)));
      report.push({ tag, 요소: ms.map((m) => m.seen), 잘림: outCount, 형제겹침: overlaps, 카드겹침: ov.length, 가로넘침: Math.max(0, hs) });
    } catch (e) {
      fails += 1;
      console.log(`실패: [${tag}] ${String(e.message ?? e).slice(0, 400)}`);
      console.log(`  명령 꼬리: ${s.server.trace.slice(-4).map((l) => l.slice(0, 160)).join('\n  ')}`);
      for (const m of s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').slice(-3)) console.log(`  예외: ${JSON.stringify(m.params.exceptionDetails).slice(0, 400)}`);
      await s.shot('fail').catch(() => {});
    } finally { s.close(); }
    console.log(`[${tag}] 끝`);
  }
}
console.log(JSON.stringify(report));
browser.close();
chrome.kill();
console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
