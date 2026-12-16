// 보드 4단계(내보내기, 보드 설계서 6절·7.1 4단계 줄) 화면 시험: 실제 패드 웹(app.js + board/*)을 실제 Rust 명령(examples/wb_bridge.rs, doc_export 포함)과
// 실제 wasm 팩(BOOK·PARTS) 위에서 몬다. 판 내용은 지어낸 것만(설계 편람 항목 하나 · 부품 · 선정기 · 계산).
// 어둡게·1440 에서 기능을 본다: '내보내기(근거 포함)' 단추 → 읽는 순서 번호(카드 끌어 옮기면 번호가 바뀜) · 형식 상자 여섯 · Esc 로 닫기 ·
// 거른 편람 카드의 내보내기 글에 '본 줄(n줄 중 m줄)'과 쓴 줄 별(★) · 번호 순서대로 나오는 제목 줄 · 같은 판 두 번 = 같은 바이트 ·
// 묶음(.odboardz) 파일 · PDF 는 PDF 저장 창을 부름 · 폰이면 단추 없음. 네 장면(어둡게·밝게 × 1440·640)에서 상자를 연 모습의 겹침·잘림·가로 넘침 0 과 사진.
// 끝에 '통과 n / 실패 m'(실패가 있으면 종료 코드 1).
// 실행: node crates/pad-app/tests/board_r4.mjs
// 환경: WB_BRIDGE · BOARD_PACKS · CHROME_PATH · BOARD_HOME=<자료 밑 뿌리> · BOARD_SHOTS=<사진 폴더> · BOARD_ONLY=<dark|light>-<1440|640> · BOARD_WEB · SMOKE_NO_SANDBOX
import { mkdir, mkdtemp } from 'node:fs/promises';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web');
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board4/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const HOMES = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board4/home`;
const SHOTS = process.env.BOARD_SHOTS ?? `${TMP}/ErgoDesigner/board4/shots`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const ONLY = process.env.BOARD_ONLY ?? null;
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

// 페이지 안 도우미: 카드·번호·내보내기 상자·새 UI 몫만 재는 겹침·잘림
const HELPERS = `(() => { window.__bd = {
  cards: () => [...document.querySelectorAll('.bd-card')].filter((e) => e.dataset.card !== '__loose').map((e) => ({ id: e.dataset.card, kind: e.dataset.kind, x: parseInt(e.style.left), y: parseInt(e.style.top), w: parseInt(e.style.width) })),
  card: (id) => document.querySelector('.bd-card[data-card="' + id + '"]'),
  status: () => document.querySelector('.bd-status')?.textContent ?? '',
  frames: (n) => new Promise((ok) => { let k = 0; const f = () => (++k >= n ? ok() : requestAnimationFrame(f)); requestAnimationFrame(f); }),
  hbRows: (id) => [...__bd.card(id).querySelectorAll('.hb-table:has(> .bd-chips) .hb-grid tr:not(.sel-head)')].filter((r) => r.checkVisibility()).length,
  hbTotal: (id) => [...__bd.card(id).querySelectorAll('.hb-table:has(> .bd-chips) .hb-grid tr:not(.sel-head)')].length,
  chips: (id) => [...__bd.card(id).querySelectorAll('.bd-chipline')].flatMap((l) => [...l.querySelectorAll('.bd-chip')]),
  // 번호: 보이는 번호 { 카드 id → 글 }
  nums: () => Object.fromEntries([...document.querySelectorAll('.bd-card')].filter((c) => { const o = c.querySelector('.bd-ord'); return o && o.checkVisibility(); }).map((c) => [c.dataset.card, c.querySelector('.bd-ord').textContent])),
  btn: () => document.querySelector('.bd-expbtn'),
  panel: () => document.querySelector('.bd-exppanel'),
  pt: (el) => { el.scrollIntoView?.({ block: 'nearest' }); const r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height }; },
  measure: () => {
    const vw = document.documentElement.clientWidth, vh = document.documentElement.clientHeight; const out = [], pairs = [];
    const label = (e) => e.tagName.toLowerCase() + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\\s+/)[0] : '') + ':' + (e.textContent || '').trim().slice(0, 14);
    const mine = [...document.querySelectorAll('.bd-top, .bd-top *, .bd-exppanel, .bd-exppanel *, .bd-head, .bd-head *')].filter((e) => e.checkVisibility({ checkVisibilityCSS: true }) && !e.closest('svg'));
    for (const e of mine) {
      const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue; const cs = getComputedStyle(e);
      if (e.closest('.bd-exppanel') && (r.right > vw + 1 || r.left < -1 || r.bottom > vh + 1)) out.push('창 밖:' + label(e));
      if (e.scrollWidth > e.clientWidth + 1 && ['hidden', 'clip'].includes(cs.overflowX) && cs.textOverflow !== 'ellipsis' && e.clientWidth > 0) out.push('잘림:' + label(e));
    }
    for (const p of document.querySelectorAll('.bd-top, .bd-exppanel, .bd-fmts, .bd-head')) {
      if (!p.checkVisibility()) continue;
      const kids = [...p.children].filter((k) => { const r = k.getBoundingClientRect(); const cs = getComputedStyle(k); return r.width > 2 && r.height > 2 && cs.position !== 'absolute' && cs.visibility !== 'hidden' && k.checkVisibility(); });
      for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
        const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
        if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1.5 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1.5) pairs.push(label(kids[i]) + ' × ' + label(kids[j]));
      }
    }
    // 상자가 판 머리 줄·단추를 덮지 않는다
    const pr = document.querySelector('.bd-exppanel')?.getBoundingClientRect(), tr = document.querySelector('.bd-top').getBoundingClientRect();
    if (pr && pr.top < tr.bottom - 1) pairs.push('상자 × 머리 줄');
    // 상자는 판을 가리지 않는다: 번호 붙은 카드·번호표가 상자와 겹치지 않고, 판 칸(.bd-view)은 상자 아래에서 시작한다
    const view = document.querySelector('.bd-view')?.getBoundingClientRect();
    if (pr && view && view.top < pr.bottom - 1) pairs.push('판 × 상자');
    for (const o of document.querySelectorAll('.bd-ord')) {
      if (!o.checkVisibility()) continue;
      const r = o.getBoundingClientRect();
      if (pr && Math.min(r.right, pr.right) - Math.max(r.left, pr.left) > 1 && Math.min(r.bottom, pr.bottom) - Math.max(r.top, pr.top) > 1) pairs.push('번호 × 상자:' + o.textContent);
      if (view && (r.left < view.left - 1 || r.right > view.right + 1 || r.top < view.top - 1 || r.bottom > view.bottom + 1)) pairs.push('번호가 판 밖:' + o.textContent);
    }
    return { seen: mine.length, out: out.slice(0, 6), outCount: out.length, overlaps: pairs.length, pairs: pairs.slice(0, 4), hscroll: document.documentElement.scrollWidth - vw };
  },
}; return true; })()`;

const fileOf = (p) => JSON.parse(readFileSync(p, 'utf8'));
let passes = 0, fails = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const waitFile = async (f, ms = 15000) => { for (const t0 = Date.now(); Date.now() - t0 < ms;) { try { if (f()) return true; } catch { /* 쓰는 중 */ } await sleep(150); } return false; };

// 판 짓기(다리): c1 부품(actuator1) · c2 선정기(actuator2) · c3 편람(designbook1, 항목 하나) · c4 계산 — 제목을 붙여 두면 내보낸 글의 제목 줄이 번호 순서를 보인다.
async function build(bridge, path) {
  const tools = await bridge.call('selector_tools');
  const book = tools.find((t) => t.id === 'designbook');
  const entries = book.inputs.find((i) => i.key === 'card').options.map((o) => o.value).filter((v) => v && v !== 'any');
  const d = await bridge.call('doc_new', { board: true });
  const add = (op) => bridge.call('doc_apply', { id: d.id, op: { op: 'add_card', ...op } });
  await add({ kind: 'parts', x: 0, y: 0, width: 480, height: 400, title: '부품 후보', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  await add({ kind: 'selector', x: 560, y: 0, width: 380, height: 820, title: '선정 결과', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  await add({ kind: 'handbook', x: 0, y: 480, width: 500, height: 460, title: '설계 편람', regions: [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(entries[3]) }] }] });
  await add({ kind: 'calc', x: 1020, y: 60, width: 300, height: 180, title: '계산', regions: [{ kind: 'math', source: 'F_p := actuator1.C * 2' }, { kind: 'math', source: 'F_s := actuator2.C' }] });
  await add({ kind: 'memo', x: 1020, y: 400, width: 260, height: 160, title: '빈 제목', regions: [] }); // 영역 없는 카드 — 번호도 내보내기 제목도 없다(결함 찾기 1회차 8)
  await bridge.call('doc_save_as', { id: d.id, path });
  await bridge.call('doc_close', { id: d.id });
}

async function scene(theme, w) {
  const root = await mkdtemp(join(HOMES, `r4-${theme}-${w}-`));
  const bridge = await startBridge(BRIDGE, root);
  for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
  const path = join(root, '보드4.odboard');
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
  await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
  await ev(`window.__openPath = ${JSON.stringify(path)}`);
  await click('#open');
  await until('판 열림', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === 5`, 30000);
  await until('편람 표', `__bd.hbRows('c3') > 4`, 30000);
  await until('저장', `__bd.status() === '저장됨'`, 15000);
  const saved = () => until('저장', `__bd.status() === '저장됨'`, 15000);
  const shot = async (name) => { const r = await c.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(SHOTS, `r4-${theme}-${w}-${name}.png`), Buffer.from(r.data, 'base64')); };
  const close = () => { c.close(); server.close(); bridge.close(); };
  const mouse = (type, p) => c.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
  const dragBy = async (sel, dx, dy) => {
    const a = await ev(`__bd.pt(document.querySelector(${JSON.stringify(sel)}))`);
    await mouse('mousePressed', a);
    for (let i = 1; i <= 8; i += 1) await mouse('mouseMoved', { x: a.x + dx * i / 8, y: a.y + dy * i / 8 });
    await mouse('mouseReleased', { x: a.x + dx, y: a.y + dy });
  };
  const key = async (k) => { const code = { Escape: 27 }[k]; const o = { key: k, code: k, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code }; await c.cdp('Input.dispatchKeyEvent', { type: 'keyDown', ...o }); await c.cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...o }); };
  return { root, path, bridge, server, c, ev, until, click, saved, shot, close, dragBy, key };
}

// ---- 기능(어둡게·1440) ----
async function features(s) {
  const { ev, until, click, saved, path, root, key } = s;
  // 거르기 + 별표: 편람 줄 칩 하나, 5번째 줄 별 → 거르고 쓴 줄이 있는 카드
  const all = await ev(`__bd.hbTotal('c3')`);
  await ev(`__bd.card('c3').querySelectorAll('.hb-star')[5].click()`);
  await until('별표', `__bd.card('c3').querySelectorAll('.hb-star.on').length === 1`);
  const rowChips = `__bd.chips('c3').filter((b) => !b.classList.contains('bd-chiptog') && b.textContent !== '모두')`;
  await ev(`${rowChips}[0].click()`);
  await until('칩 + 별표', `__bd.hbRows('c3') === 2`);
  await saved();

  // 단추·번호
  check('[단추] 판 머리 줄에 "내보내기(근거 포함)"', await ev(`!!__bd.btn() && __bd.btn().checkVisibility() && __bd.btn().textContent === '내보내기(근거 포함)'`));
  check('[단추] 누르기 전: 상자·번호 없음', await ev(`__bd.panel().hidden && Object.keys(__bd.nums()).length === 0 && __bd.btn().getAttribute('aria-expanded') === 'false'`));
  await click('.bd-expbtn');
  await until('상자 열림', `!__bd.panel().hidden && Object.keys(__bd.nums()).length === 4`);
  check('[번호] 읽는 순서: 윗띠 왼쪽→오른쪽, 아래띠(부품 1·선정 2·계산 3·편람 4)', JSON.stringify(await ev(`__bd.nums()`)) === JSON.stringify({ c1: '1', c2: '2', c3: '4', c4: '3' }), JSON.stringify(await ev(`__bd.nums()`)));
  check('[단추] 열리면 aria-expanded=true · 형식 여섯', await ev(`__bd.btn().getAttribute('aria-expanded') === 'true' && [...__bd.panel().querySelectorAll('.bd-fmt')].map((b) => b.dataset.format).join() === 'docx,tex,md,html,pdf,odboardz'`));
  check('[상자] 첫 형식에 초점', await ev(`document.activeElement?.classList.contains('bd-fmt')`));
  check('[번호] 영역 없는 제목 카드(c5)에는 번호가 없다', (await ev(`__bd.nums()`)).c5 === undefined);
  check('[상자] PDF 만 표를 줄이지 않는다는 옛 안내는 없다(PDF 도 같은 모습)', await ev(`!__bd.panel().textContent.includes('PDF 는 표를 줄이지 않고')`));
  // 안내 글 대비 4.5:1 이상(글자색·상자 바탕, 불투명 색만 견준다)
  const ratio = await ev(`(() => { const rgb = (v) => { const m = /rgba?\\(([^)]+)\\)/.exec(v) ?? []; const n = (m[1] ?? '0,0,0').split(/[ ,\\/]+/).filter(Boolean).slice(0, 3).map((x) => parseFloat(x) / 255); return n.map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4)); }; const lum = (a) => 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2]; const p = document.querySelector('.bd-expnote'); const f = lum(rgb(getComputedStyle(p).color)), b = lum(rgb(getComputedStyle(__bd.panel()).backgroundColor)); return (Math.max(f, b) + 0.05) / (Math.min(f, b) + 0.05); })()`);
  check('[상자] 안내 글 대비 4.5:1 이상', ratio >= 4.5, String(ratio) + ' ' + await ev(`getComputedStyle(document.querySelector('.bd-expnote')).color + ' on ' + getComputedStyle(__bd.panel()).backgroundColor`));
  const m0 = await ev(`__bd.measure()`);
  check('[상자] 열려 있는 동안 번호 붙은 카드를 덮지 않는다(번호는 판 안, 판은 상자 아래)', m0.overlaps === 0, JSON.stringify(m0.pairs));
  // 창 크기가 바뀌어도 상자는 자기 칸 — 번호를 덮지 않는다
  const vw0 = await ev(`document.documentElement.clientWidth`);
  await s.c.cdp('Emulation.setDeviceMetricsOverride', { width: vw0 > 900 ? 820 : 1100, height: 900, deviceScaleFactor: 1, mobile: false });
  await ev(`__bd.frames(4)`);
  const m1 = await ev(`__bd.measure()`);
  const p1 = m1.pairs.filter((x) => !x.startsWith('번호가 판 밖')); // 창이 줄면 보던 자리가 판 밖으로 나갈 수 있다(판 보기는 그대로 — 맞춰 보기로 되돌린다). 상자가 번호를 덮는지만 본다
  check('[상자] 창 크기를 바꿔도 번호를 덮지 않는다·창 밖 0', p1.length === 0 && m1.outCount === 0, JSON.stringify([m1.pairs, m1.out]));
  await s.c.cdp('Emulation.setDeviceMetricsOverride', { width: vw0, height: 1000, deviceScaleFactor: 1, mobile: false });
  await ev(`__bd.frames(4)`);

  // 카드를 옮기면 번호가 바뀐다: 편람(c3)을 맨 위 왼쪽으로
  const scale = await ev(`(() => { const e = __bd.card('c3'); return e.getBoundingClientRect().width / parseInt(e.style.width); })()`);
  await s.dragBy('.bd-card[data-card="c3"] .bd-head', -300 * scale, -560 * scale);
  await until('번호가 바뀜', `JSON.stringify(__bd.nums()) === JSON.stringify({ c1: '2', c2: '3', c3: '1', c4: '4' })`, 15000).catch(async (e) => { throw new Error(`${e.message} 지금 ${await ev(`JSON.stringify(__bd.nums())`)}`); });
  check('[번호] 카드를 옮기면 번호가 새 읽는 순서로', true);
  await saved();

  // Esc 로 닫기: 상자 안 형식 단추에서, 그리고 상자 밖(판 칸)에 초점이 있을 때도
  await ev(`__bd.panel().querySelector('.bd-fmt').focus()`);
  await s.key('Escape');
  await until('Esc 닫힘', `__bd.panel().hidden && Object.keys(__bd.nums()).length === 0`);
  check('[상자] Esc 로 닫으면 번호도 감춘다 · 초점은 단추', await ev(`document.activeElement === __bd.btn() && __bd.btn().getAttribute('aria-expanded') === 'false'`));
  await click('.bd-expbtn');
  await until('상자 다시 열림', `!__bd.panel().hidden`);
  await ev(`document.querySelector('.bd-view').focus()`);
  await s.key('Escape');
  await until('판 칸에서 Esc 닫힘', `__bd.panel().hidden && Object.keys(__bd.nums()).length === 0`);
  check('[상자] 초점이 상자 밖(판 칸)에 있어도 Esc 로 닫힌다', true);

  // md 내보내기: 거른 편람의 '본 줄'·★ · 번호 순서(편람→부품→선정→계산)
  const out = (name) => join(root, name);
  const exportAs = async (format, name) => {
    await ev(`window.__pickPath = ${JSON.stringify(out(name))}`);
    await click('.bd-expbtn');
    await until('상자', `!__bd.panel().hidden`);
    await ev(`__bd.panel().querySelector('[data-format="${format}"]').click()`);
  };
  await exportAs('md', 'a.md');
  check('[내보내기] 형식을 누른 뒤 초점은 내보내기 단추(문서 맨 위로 날아가지 않는다)', await ev(`document.activeElement === __bd.btn()`));
  check('[내보내기] md 파일이 만들어진다', await waitFile(() => existsSync(out('a.md')) && readFileSync(out('a.md')).length > 0));
  const md = readFileSync(out('a.md'), 'utf8');
  check('[내보내기] 누르면 상자·번호가 닫힌다', await ev(`__bd.panel().hidden && Object.keys(__bd.nums()).length === 0`));
  check('[내보내기] 거른 편람: "본 줄(n줄 중 m줄)"', new RegExp(`본 줄\\(${all}줄 중 2줄\\)`).test(md), md.slice(0, 300));
  check('[내보내기] 쓴 줄 별(★)', md.includes('★'));
  check('[내보내기] 영역 없는 제목 카드(빈 제목)는 제목 줄도 없다', !md.includes('빈 제목'));
  check('[내보내기] 표 전체는 싣지 않는다는 안내', md.includes('싣지 않았습니다'));
  const at = (t) => md.search(new RegExp(`^#+ ${t}$`, 'm'));
  const heads = ['설계 편람', '부품 후보', '선정 결과', '계산'].map(at);
  check('[순서] 제목 줄이 번호 순서(편람·부품·선정·계산)', heads.every((n) => n >= 0) && heads.every((n, i) => i === 0 || n > heads[i - 1]), JSON.stringify(heads));
  await exportAs('md', 'b.md');
  check('[내보내기] 같은 판 두 번 = 같은 바이트', await waitFile(() => existsSync(out('b.md'))) && readFileSync(out('a.md')).equals(readFileSync(out('b.md'))));
  // 나머지 글 형식도 파일이 된다
  for (const f of ['docx', 'tex', 'html']) {
    await exportAs(f, `a.${f}`);
    check(`[내보내기] ${f} 파일`, await waitFile(() => existsSync(out(`a.${f}`)) && readFileSync(out(`a.${f}`)).length > 100));
  }
  check('[내보내기] tex·html 에도 "본 줄"', ['tex', 'html'].every((f) => /본 줄/.test(readFileSync(out(`a.${f}`), 'utf8'))));
  // 묶음
  await exportAs('odboardz', 'a.odboardz');
  check('[내보내기] 묶음(.odboardz)은 zip 이다', await waitFile(() => existsSync(out('a.odboardz'))) && readFileSync(out('a.odboardz')).subarray(0, 2).toString() === 'PK');
  check('[내보내기] 묶음에 판 파일 이름', readFileSync(out('a.odboardz')).includes(Buffer.from('보드4.odboard')));
  // PDF 는 PDF 저장 창을 부른다(PDF 단추와 같은 길)
  const n0 = (await ev(`window.__pdfAsked ?? 0`));
  await click('.bd-expbtn');
  await ev(`__bd.panel().querySelector('[data-format="pdf"]').click()`);
  await until('PDF 저장 창', `(window.__pdfAsked ?? 0) > ${n0}`, 8000);
  check('[내보내기] PDF 는 PDF 저장 창(dialog_save_pdf)을 부른다', (await ev(`window.__pdfAsked ?? 0`)) === n0 + 1);
  // 화면(판)은 내보내기로 바뀌지 않는다 · 문서는 저장된 채
  await saved();
  const f1 = fileOf(path);
  check('[내보내기] 판 파일 카드 5 · 자리(c3)는 옮긴 채', f1.board.nodes.filter((n) => n.type === 'card').length === 5 && f1.board.nodes.find((n) => n.id === 'c3').x < 0);

  // 탭 메뉴: 판 탭의 묶음은 .odboardz(옛 계산서의 .odpadz 가 아니다)
  await ev(`document.querySelector('#tabs .tab').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 40 }))`);
  const menu = await ev(`[...document.querySelectorAll('#ctx .mi')].map((e) => e.textContent)`);
  check('[탭 메뉴] 판 탭: 묶음(.odboardz)로 내보내기만(odpadz 없음)', menu.some((t) => t.includes('묶음(.odboardz)로 내보내기')) && !menu.some((t) => t.includes('.odpadz')), JSON.stringify(menu));
  await key('Escape');

  // 폰: 판은 보기만 — 판 화면(.bd-view) 대신 카드 목록(.pl-on, 6단계; 영역도 제목도 없는 빈 카드 한 장은 목록에서 빠져 5 → 4), 새 판·내보내기 단추 없음
  await ev(`window.__ergo = { phone: true }`);
  await ev(`window.__openPath = ${JSON.stringify(path)}`);
  await ev(`window.__savePath = ${JSON.stringify(join(root, 'phone-new.odboard'))}`);
  await click('#close'); // 폰 표시는 판을 그릴 때 맞춘다 — 판을 닫았다 다시 열어 폰 상태로 그리게 한다
  await until('판 닫힘', `!document.querySelector('#regions.bd-on')`, 15000);
  await click('#open');
  await until('판 다시', `!!document.querySelector('#regions.pl-on') && document.querySelectorAll('.pl-card').length === 4`, 30000);
  check('[폰] 새 판 단추(#new·메뉴 항목)가 없다(폰은 판을 만들지 않는다)', await ev(`getComputedStyle(document.getElementById('new')).display === 'none' && document.getElementById('board-new').hidden === true`));
  check('[폰] 판 화면이 아니라 카드 목록이고 내보내기 단추가 없다(판은 보기만)', await ev(`!document.querySelector('.bd-view') && !document.querySelector('.bd-expbtn') && !document.querySelector('#regions.bd-on')`));
  // 뒤 장면(상자 겹침 시험)은 PC 판 화면이 필요하다 — 폰 표시를 풀고 닫았다 다시 연다
  await ev(`window.__ergo = undefined`);
  await click('#close');
  await until('폰 목록 닫힘', `!document.querySelector('#regions.pl-on')`, 15000);
  await click('#open');
  await until('PC 판 다시', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === 5`, 30000);
}

// ---- 장면 ----
const report = [];
for (const theme of ['dark', 'light']) {
  for (const w of [1440, 640]) {
    const tag = `${theme}-${w}`;
    if (ONLY && ONLY !== tag) continue;
    const s = await scene(theme, w);
    try {
      if (tag === 'dark-1440') await features(s);
      else await s.ev(`__bd.chips('c3')[0].click()`);
      await s.ev(`window.__ergo = undefined`);
      await s.ev(`document.querySelector('.bd-zooms .bd-btn:last-child').click()`); // 맞춰 보기
      await s.ev(`__bd.frames(4)`);
      await s.click('.bd-expbtn').catch(() => {});
      await s.ev(`if (__bd.panel().hidden) __bd.btn().click()`);
      await s.until('상자', `!__bd.panel().hidden && Object.keys(__bd.nums()).length > 0`, 15000);
      await s.ev(`__bd.frames(4)`);
      await s.shot('preview');
      const m = await s.ev(`__bd.measure()`);
      check(`${tag} 상자·머리 줄·번호 겹침 0`, m.overlaps === 0, JSON.stringify(m.pairs));
      check(`${tag} 잘림·창 밖 0`, m.outCount === 0, JSON.stringify(m.out));
      check(`${tag} 가로 넘침 0`, m.hscroll <= 0, String(m.hscroll));
      check(`${tag} 페이지 예외 0`, s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').length === 0, JSON.stringify(s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails?.exception?.description?.slice(0, 160))));
      report.push({ tag, 요소: m.seen, 잘림: m.outCount, 겹침: m.overlaps, 가로넘침: Math.max(0, m.hscroll) });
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
