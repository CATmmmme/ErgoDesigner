// 판 카드 크기 조절 시험(R0752): 네 변·네 모서리 여덟 방향 끌기 → 위치·크기(반대쪽 변 고정·최소 크기)·되돌리기·저장·닫고 다시 열기. 기반 장치는 board_r1.mjs 와 같다.
// 실행: node crates/pad-app/tests/board_resize.mjs   (RESIZE_SHOTS=<캡처 폴더> 면 여덟 방향 손잡이 캡처)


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

const SHOTS = process.env.RESIZE_SHOTS ?? null;
if (SHOTS) await mkdir(SHOTS, { recursive: true });
let passes = 0, fails = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const rect = (s, id) => s.ev(`(() => { const c = __bd.cards().find((x) => x.id === ${JSON.stringify(id)}); return c && { x: c.x, y: c.y, w: c.w, h: c.h }; })()`);
const nodeOf = (p, id) => fileOf(p).board.nodes.find((n) => n.id === id);
const DIRS = { e: [1, 0], w: [-1, 0], s: [0, 1], n: [0, -1], se: [1, 1], sw: [-1, 1], ne: [1, -1], nw: [-1, -1] };
const CURSOR = { e: 'ew-resize', w: 'ew-resize', n: 'ns-resize', s: 'ns-resize', se: 'nwse-resize', nw: 'nwse-resize', ne: 'nesw-resize', sw: 'nesw-resize' };

async function scene2(name, body) {
  const s = await scene();
  try { await body(s); } catch (e) { fails += 1; console.log(`실패: ${name} — ${String(e.message ?? e).slice(0, 300)}`); } finally { s.close(); }
  console.log(`${name} 끝`);
}

await scene2('여덟 방향 끌기', async (s) => {
  const p = await s.newBoard('R');
  await s.addMemo();
  await s.until('저장', `__bd.status() === '저장됨'`);
  const id = (await s.ev(`__bd.cards()[0].id`));
  // 카드를 화면 가운데쯤으로 옮겨 사방에 여유를 둔다
  const hd = await s.ev(`__bd.at('.bd-card .bd-title')`);
  await s.drag(hd, { x: hd.x + 150, y: hd.y + 150 });
  await s.until('옮김 저장', `__bd.status() === '저장됨'`);
  for (const [d, [kx, ky]] of Object.entries(DIRS)) {
    const before = await rect(s, id);
    const info = await s.ev(`(() => { const e = document.querySelector('.bd-card [data-grip="${d}"]'); const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, cur: getComputedStyle(e).cursor, w: r.width, h: r.height }; })()`);
    check(`[${d}] 커서`, info.cur === CURSOR[d], info.cur);
    check(`[${d}] 띠는 얇다(변 ≤ 14px)`, Math.min(info.w, info.h) <= 14, `${info.w}x${info.h}`);
    // 변마다 한쪽으로 40px 키우거나(바깥으로) 줄인다(안쪽으로) — 교대로
    const sign = ['e', 'se', 'ne', 's', 'sw'].includes(d) ? 1 : -1;
    const dx = kx * 40 * sign, dy = ky * 40 * sign;
    await s.drag({ x: info.x, y: info.y }, { x: info.x + dx, y: info.y + dy });
    await sleep(1800); await s.until(`[${d}] 저장`, `__bd.status() === '저장됨'`);
    const after = await rect(s, id);
    const dw = kx ? Math.abs(kx) * dx * kx : 0, dh = ky ? Math.abs(ky) * dy * ky : 0; // 바깥 방향이 +
    check(`[${d}] 폭 ${before.w}→${after.w}`, after.w === before.w + dw, JSON.stringify({ before, after }));
    check(`[${d}] 높이 ${before.h}→${after.h}`, after.h === before.h + dh, JSON.stringify({ before, after }));
    check(`[${d}] 반대쪽 변 고정(오른쪽 ${before.x + before.w}·아래 ${before.y + before.h})`, (kx < 0 ? after.x + after.w === before.x + before.w : after.x === before.x) && (ky < 0 ? after.y + after.h === before.y + before.h : after.y === before.y), JSON.stringify({ before, after }));
    check(`[${d}] 파일에 같은 값`, (() => { const n = nodeOf(p, id); return n.x === after.x && n.y === after.y && n.width === after.w && n.height === after.h; })(), JSON.stringify(nodeOf(p, id)));
    // 되돌리기 한 번 = 끌기 전
    await s.key('z', CTRL);
    await s.until(`[${d}] 되돌림`, `(() => { const c = __bd.cards()[0]; return c.w === ${before.w} && c.h === ${before.h} && c.x === ${before.x} && c.y === ${before.y}; })()`);
    await s.drag({ x: info.x, y: info.y }, { x: info.x + dx, y: info.y + dy }); // 다시 적용해 다음 방향의 출발로 삼는다
    await s.until(`[${d}] 다시`, `__bd.status() === '저장됨' && __bd.cards()[0].w === ${after.w} && __bd.cards()[0].h === ${after.h}`);
  }
  // 최소 크기: 왼쪽·위쪽 변을 크게 밀어도 반대쪽 변은 그대로
  const b0 = await rect(s, id);
  const nw = await s.ev(`(() => { const r = document.querySelector('.bd-card [data-grip="nw"]').getBoundingClientRect(); return { x: r.x + 6, y: r.y + 6 }; })()`);
  await s.drag(nw, { x: nw.x + 2000, y: nw.y + 2000 });
  await sleep(1800); await s.until('최소 저장', `__bd.status() === '저장됨'`);
  const b1 = await rect(s, id);
  check('최소 크기 200x120 에서 멈춤', b1.w === 200 && b1.h === 120, JSON.stringify(b1));
  check('최소 크기에서도 오른쪽·아래 변 고정', b1.x + b1.w === b0.x + b0.w && b1.y + b1.h === b0.y + b0.h, JSON.stringify({ b0, b1 }));
  if (SHOTS) await s.c.cdp('Page.captureScreenshot', { format: 'png' }).then((r) => writeFileSync(join(SHOTS, 'resize-min.png'), Buffer.from(r.data, 'base64')));
  // 닫고 다시 열기 = 같은 위치·크기
  const saved = await rect(s, id);
  await s.click('#close');
  await s.until('닫힘', `!document.querySelector('#regions.bd-on')`);
  await s.ev(`window.__openPath = ${JSON.stringify(p)}`);
  await s.click('#open');
  await s.until('다시 열기', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === 1`);
  const again = await rect(s, id);
  check('다시 연 판의 위치·크기 그대로', JSON.stringify(again) === JSON.stringify(saved), JSON.stringify({ saved, again }));
  check('놓은 카드에 전이 없음', (await s.ev(`getComputedStyle(document.querySelector('.bd-card')).transitionDuration`)) === '0s');
});

await scene2('머리·단추·입력은 끌기 띠와 부딪치지 않음', async (s) => {
  await s.newBoard('R');
  await s.addMemo();
  // 지우기 단추 가운데 점이 어느 띠 위에도 있지 않다
  const hit = await s.ev(`(() => { const d = document.querySelector('.bd-card .bd-del'); const r = d.getBoundingClientRect(); const e = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return e === d || d.contains(e); })()`);
  check('지우기 단추가 눌린다(띠가 가리지 않음)', hit);
  const mid = await s.ev(`(() => { const t = document.querySelector('.bd-card .bd-title').getBoundingClientRect(); const e = document.elementFromPoint(t.x + 10, t.y + t.height / 2); return !e.dataset.grip; })()`);
  check('머리 제목 위는 옮기기 영역', mid);
});

await scene2('접힌 선정기 카드는 입력칸이 늘 보임(R0752)', async (s) => {
  await s.newBoard('S');
  for (const k of ['k', 's']) {
    const before = await s.ev(`__bd.cards().length`);
    await s.ev(`document.querySelector('.bd-lib .bd-item .bd-dot.${k}').closest('.bd-item').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))`);
    await s.until(`카드 ${k}`, `__bd.cards().length === ${before + 1}`);
  }
  await s.until('결과', `!!document.querySelector('.bd-card[data-kind="selector"] .sel-form') && !document.querySelector('.region [aria-busy="true"]')`, 30000);
  await sleep(800);
  const vis = (kind, sel) => s.ev(`(() => { const e = document.querySelector('.bd-card[data-kind="${kind}"] ${sel}'); return !!e && e.checkVisibility(); })()`);
  const shot = async (n) => { if (SHOTS) writeFileSync(join(SHOTS, n), Buffer.from((await s.c.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')); };
  const noOverlap = () => s.ev(`(() => { const c = document.querySelector('.bd-card[data-kind="selector"]'); const b = c.querySelector('.bd-body'); return b.scrollWidth <= b.clientWidth + 1; })()`);
  check('접힌 선정기: 카드가 접힌 상태', await s.ev(`document.querySelector('.bd-card[data-kind="selector"]').classList.contains('bd-folded')`));
  check('접힌 선정기: 입력칸 보임', await vis('selector', '.sel-form'));
  check('접힌 선정기: 가로 넘침 없음', await noOverlap());
  check('접힌 선정기: 근거(후보 목록 띠·조건 띠)는 접힘', !(await vis('selector', '.sel-bar')) && !(await vis('selector', '.sel-tail')));
  check('접힌 편람: 입력 영역은 여전히 접힘(그대로)', !(await vis('handbook', '.sel-side')));
  check('근거 단추 이름', (await s.ev(`document.querySelector('.bd-card[data-kind="selector"] .bd-foldbtn, .bd-card[data-kind="selector"] [aria-label="근거 펼치기"]')?.textContent ?? ''`)).includes('근거'));
  await shot('selector-folded.png');
  await s.ev(`document.querySelector('.bd-card[data-kind="selector"] [aria-label="근거 펼치기"]').click()`);
  await s.until('펼침', `!document.querySelector('.bd-card[data-kind="selector"]').classList.contains('bd-folded')`);
  await sleep(600);
  check('펼친 선정기: 입력칸 그대로 보임', await vis('selector', '.sel-form'));
  check('펼친 선정기: 근거 단추가 접기로 바뀜', (await s.ev(`document.querySelector('.bd-card[data-kind="selector"] [aria-label="근거 접기"]')?.textContent ?? ''`)).includes('▾'));
  await shot('selector-expanded.png');
});

console.log(`통과 ${passes} / 실패 ${fails}`);
chrome.kill();
process.exit(fails ? 1 : 0);
