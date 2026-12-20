// 보드 2단계(거르기·접힘·선) 화면 시험: 실제 패드 웹(app.js + board/*)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩(BOOK·PARTS) 위에서 몬다.
// 판은 다리로 미리 짓는다(부품·선정기 = actuator, 편람 = designbook 4번째 항목, 계산 = 두 영역의 값을 읽음) → 앱에서 열기 → ＋ 메모.
// 어둡게·1440 에서 기능을 본다: 줄 칩 → 줄 수·숨긴 수·파일 view, 되돌리기 한 번 · 열 칩 · 표 한 구간 · 별표 → 파일 used(편람·부품) · 부품 조건 칩(엔진 거름)
// · 부품 카드와 잇기 → pick 선·같은 색 줄 · 접힘 → 선 다시 그림. 네 장면(어둡게·밝게 × 1440·640) 모두 겹침·잘림·가로 넘침 0 과 사진.
// 판 내용은 지어낸 것만(카탈로그 값은 화면에서 읽어 견주기만 하고 적지 않는다). 끝에 '통과 n / 실패 m'(실패가 있으면 종료 코드 1).
// 실행: node crates/pad-app/tests/board_r2.mjs
// 끝에 결함 찾기 1회차 재현 장면(낡은 판 — 낡은 view·다른 쓴 줄·연달아 누름·화살표 묶음·같은 이름 열·항목 바꿈).
// 환경: WB_BRIDGE · BOARD_PACKS · CHROME_PATH · BOARD_HOME=<자료 밑 뿌리> · BOARD_SHOTS=<사진 폴더> · BOARD_ONLY=<dark|light>-<1440|640>|stale · BOARD_WEB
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
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board2/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const HOMES = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board2/home`;
const SHOTS = process.env.BOARD_SHOTS ?? `${TMP}/ErgoDesigner/board2/shots`;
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
    // 2단계 판 몫(칩·부품 표·발치·범례)은 카드 몸 안이어도 잰다. 그 밖의 카드 몸 안은 영역 종류 화면(1단계 시험과 같이 뺀다)
    const mine = (e) => (!e.closest('.bd-body') || !!e.closest('.bd-chips, .bd-parts, .hb-tools')) && !e.closest('.hb-sr'); // .hb-sr = 화면 읽개 전용(일부러 1px 로 자름)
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
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };

// 판 짓기(다리): 셀렉터 영역 id 는 도구 약칭 + 번호(3단계: c1 부품 = actuator1 · c2 선정기 = actuator2 · c3 편람 = designbook1). c1 부품 · c2 선정기 · c3 편람 · c4 계산(부품·선정기 값을 읽음).
// extra.stale(결함 찾기 1회차 장면): c3 에 낡은 view(없는 열·없는 표의 한 구간 — 항목·팩이 바뀐 판)와 지금 표와 다른 쓴 줄, c1 에 지금 후보에 없는 형번 별표,
// c5 = 같은 이름 열이 있는 편람 항목(designbook 38번째)
async function build(bridge, path, extra = {}) {
  const tools = await bridge.call('selector_tools');
  const book = tools.find((t) => t.id === 'designbook');
  const entries = book.inputs.find((i) => i.key === 'card').options.map((o) => o.value).filter((v) => v && v !== 'any');
  const d = await bridge.call('doc_new', { board: true });
  const add = (op) => bridge.call('doc_apply', { id: d.id, op: { op: 'add_card', ...op } });
  await add({ kind: 'parts', x: 0, y: 0, width: 480, height: 400, regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  await add({ kind: 'selector', x: 560, y: 0, width: 380, height: 820, regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
  const staleView = { rows: [{ table: 0, col: '지금 없는 열', at: 0, keep: ['x'] }], cols: [{ table: 0, keep: ['지금 없는 열'], at: [0] }], pin: { table: 9, row: 0, cells: ['x'] } };
  await add({ kind: 'handbook', x: 0, y: 480, width: 500, height: 460, ...(extra.stale ? { view: staleView } : {}), regions: [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(entries[3]) }] }] });
  await add({ kind: 'calc', x: 1020, y: 60, width: 300, height: 180, regions: [{ kind: 'math', source: 'F_p := actuator1.C * 2' }, { kind: 'math', source: 'F_s := actuator2.C' }] });
  if (extra.stale) {
    await add({ kind: 'handbook', x: 1020, y: 480, width: 560, height: 520, regions: [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(entries[38]) }] }] });
    const ev = (region, used) => bridge.call('doc_apply', { id: d.id, op: { op: 'set_selector_evidence', region, used, reason: '' } });
    await ev('designbook1', [{ table: '', table_index: 0, row: 2, columns: ['가짜 열', 'a'], cells: ['9.9', '1'] }]);
    await ev('actuator1', [{ table: '후보 형번', table_index: 0, row: 0, columns: ['형번', 'x'], cells: ['NO-SUCH-MODEL', '1'] }]);
  }
  await bridge.call('doc_save_as', { id: d.id, path });
  await bridge.call('doc_close', { id: d.id });
}

async function scene(theme, w, extra = {}) {
  const root = await mkdtemp(join(HOMES, `r2-${theme}-${w}-`));
  const bridge = await startBridge(BRIDGE, root);
  for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
  const path = join(root, '보드2.odboard');
  await build(bridge, path, extra);
  const n = extra.stale ? 5 : 4;
  // 재현 장면: 작업대를 STALE_INPUT 으로 실패시키는 주입(자동 계산을 끈 문서에서 쓴 줄을 바꾼 뒤와 같은 오류 — 다리에 자동 계산 끄기가 없다, 결함 찾기 2회차 1)
  const inject = { failWb: false };
  const served = { call: (cmd, a) => (cmd === 'selector_workbench' && inject.failWb ? Promise.reject(new Error('STALE_INPUT: 입력이 바뀜 — 계산하지 않은 편집이 있습니다(시험 주입)')) : bridge.call(cmd, a)), close: () => bridge.close() };
  const server = await startServer(WEB, served);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 900, deviceScaleFactor: 1, mobile: false });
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
  await until('판 열림', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === ${n}`, 30000);
  await until('부품 후보 표', `__bd.card('c1').querySelectorAll('.bd-ptable tr[data-model]').length > 0`, 30000);
  await until('편람 표', `__bd.hbRows('c3') > 4`, 30000);
  await until('값 선', `__bd.wires().value === 2`, 10000);
  // ＋ 메모(빈 자리에 놓인다)
  await click('.bd-adds [data-add="memo"]');
  await until('메모 카드', `__bd.cards().length === ${n + 1}`);
  await until('저장', `__bd.status() === '저장됨'`, 15000);
  const saved = () => until('저장', `__bd.status() === '저장됨'`, 15000);
  const shot = async (name) => { const r = await c.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(SHOTS, `${theme}-${w}-${name}.png`), Buffer.from(r.data, 'base64')); };
  const close = () => { c.close(); server.close(); bridge.close(); };
  return { root, path, bridge, server, c, ev, until, click, saved, shot, close, inject };
}

// ---- 기능(어둡게·1440) ----
async function features(s) {
  const { ev, until, click, saved, path } = s;
  const all = await ev(`__bd.hbTotal('c3')`), vis0 = await ev(`__bd.hbRows('c3')`);
  check('[칩] 거르지 않은 큰 표는 처음 5줄 + 펼치기', all > 5 && vis0 === 5 && await ev(`!!__bd.card('c3').querySelector('.hb-table:has(> .bd-chips) .hb-fold')`), `${all} ${vis0}`);
  check('[기능] 접힘 기본값: 편람·부품·선정기 접힘, 계산·메모 아님', await ev(`__bd.cards().map((c) => c.kind + ':' + c.folded).join(',')`) === 'parts:true,selector:true,handbook:true,calc:false,memo:false', await ev(`__bd.cards().map((c) => c.kind + ':' + c.folded).join(',')`));
  check('[기능] 값 선 2(부품·선정기 → 계산), pick 선 0', (await ev(`__bd.wires()`)).pick === 0);
  check('[기능] 범례에 값 선', await ev(`!document.querySelector('.bd-legend').hidden && document.querySelector('.bd-legend').textContent.includes('값')`), await ev(`document.querySelector('.bd-legend').textContent`));

  // 줄 칩 → 줄 수 · 숨긴 수 · 파일 view · 되돌리기 한 번
  const rowChips = `__bd.chips('c3').filter((b) => !b.classList.contains('bd-chiptog') && b.textContent !== '모두')`;
  const nChips = await ev(`${rowChips}.length`);
  check('[칩] 편람 줄 칩이 줄 값마다(첫 열)', nChips >= 2 && nChips <= all, `칩 ${nChips} 줄 ${all}`);
  const applies = () => s.server.log.filter((x) => x === 'doc_apply').length;
  const a0 = applies();
  await ev(`${rowChips}[1].click()`);
  await until('칩 하나', `__bd.hbRows('c3') === 1`);
  await ev(`${rowChips}[2].click()`);
  await until('칩 둘', `__bd.hbRows('c3') === 2`);
  await saved();
  check('[칩] 발치 숨긴 수', await ev(`__bd.info('c3')`) === `${all - 2}줄 숨김`, await ev(`__bd.info('c3')`));
  const v1 = nodeIn(path, 'c3').view;
  check('[칩] 파일 view.rows(keep 2)', v1?.rows?.length === 1 && v1.rows[0].table === 0 && v1.rows[0].keep.length === 2, JSON.stringify(v1));
  check('[칩] 칩 하나 = 편집 한 번', applies() - a0 === 2, String(applies() - a0));
  await click('#undo');
  await until('되돌리기 한 번', `__bd.hbRows('c3') === 1`);
  await saved();
  check('[칩] 되돌리기 한 번 = 칩 하나 되돌림', nodeIn(path, 'c3').view?.rows?.[0]?.keep?.length === 1, JSON.stringify(nodeIn(path, 'c3').view));
  await ev(`__bd.chips('c3').find((b) => b.textContent === '모두').click()`);
  await until('모두', `__bd.hbRows('c3') === ${vis0}`);
  await saved();
  check('[칩] 모두 → view.rows 없음', !('rows' in (nodeIn(path, 'c3').view ?? {})), JSON.stringify(nodeIn(path, 'c3').view));
  check('[칩] 다 보이면 발치 숨김 글 없음', await ev(`__bd.info('c3')`) === '', await ev(`__bd.info('c3')`));

  // 열 칩
  const cols0 = await ev(`__bd.hbCols('c3')`);
  await ev(`__bd.chips('c3').find((b) => b.classList.contains('bd-chiptog')).click()`);
  await until('열 칩 펼침', `__bd.chips('c3', '보일 열').length === ${cols0 + 1}`);
  await ev(`__bd.chips('c3', '보일 열')[2].click()`);
  await until('열 하나 숨김', `__bd.hbCols('c3') === ${cols0 - 1}`);
  await saved();
  check('[열] 파일 view.cols', nodeIn(path, 'c3').view?.cols?.[0]?.keep?.length === cols0 - 1, JSON.stringify(nodeIn(path, 'c3').view));
  await ev(`__bd.chips('c3', '보일 열')[2].click()`);
  await until('열 다시', `__bd.hbCols('c3') === ${cols0}`);

  // 표 한 구간(고정)
  await ev(`__bd.card('c3').querySelectorAll('.hb-pin')[4].click()`);
  await until('한 구간', `__bd.hbRows('c3') === 1`);
  await saved();
  check('[고정] 발치 "한 구간 · n줄 숨김"', await ev(`__bd.info('c3')`) === `한 구간 · ${all - 1}줄 숨김`, await ev(`__bd.info('c3')`));
  check('[고정] 파일 view.pin', nodeIn(path, 'c3').view?.pin?.row === 4, JSON.stringify(nodeIn(path, 'c3').view));
  await ev(`__bd.chips('c3').find((b) => b.textContent === '표 전체 보기').click()`);
  await until('고정 풀기', `__bd.hbRows('c3') === ${vis0}`);

  // 편람 별표 → 파일 used · 거른 뒤에도 보임 · 되돌리기 한 번
  await ev(`__bd.card('c3').querySelectorAll('.hb-star')[5].click()`);
  await until('별표', `__bd.card('c3').querySelectorAll('.hb-star.on').length === 1`);
  await saved();
  const u3 = regionIn(path, 'designbook1')?.used;
  check('[별표] 편람 파일 used(줄 5)', Array.isArray(u3) && u3.length === 1 && u3[0].row === 5 && u3[0].table_index === 0, JSON.stringify(u3)?.slice(0, 200));
  await ev(`${rowChips}[0].click()`);
  await until('칩 + 별표', `__bd.hbRows('c3') === 2`);
  check('[별표] 칩으로 걸러도 쓴 줄은 보임', await ev(`__bd.card('c3').querySelectorAll('.hb-grid tr.hb-marked').length`) === 1);
  await click('#undo');
  await until('칩 되돌림', `__bd.hbRows('c3') === ${vis0 + 1}`); // 별표 줄(5)은 처음 5줄 밖이어도 보인다
  await click('#undo');
  await until('별표 되돌림', `__bd.card('c3').querySelectorAll('.hb-star.on').length === 0`);
  await saved();
  check('[별표] 되돌리기 한 번 = 별표 빠짐', !(regionIn(path, 'designbook1')?.used?.length), JSON.stringify(regionIn(path, 'designbook1')?.used)?.slice(0, 120));

  // 부품 별표 → 파일 used(후보 형번 줄)
  const m0 = await ev(`__bd.card('c1').querySelector('.bd-ptable tr[data-model]').dataset.model`);
  await ev(`__bd.card('c1').querySelector('.bd-ptable .hb-star').click()`);
  await until('부품 별표', `__bd.card('c1').querySelectorAll('.bd-ptable .hb-star.on').length === 1`);
  await saved();
  const u1 = regionIn(path, 'actuator1')?.used;
  check('[별표] 부품 파일 used = 후보 형번 줄', Array.isArray(u1) && u1.length === 1 && u1[0].table === '후보 형번' && u1[0].cells[0] === m0 && u1[0].columns[0] === '형번', JSON.stringify(u1)?.slice(0, 200));

  // 부품 조건 칩(엔진이 거름) → 줄 수·발치 · 되돌리기 한 번
  const total = await ev(`__bd.card('c1').querySelectorAll('.bd-ptable tr[data-model]').length`);
  const fchips = `__bd.chips('c1').filter((b) => !b.classList.contains('bd-chiptog') && b.closest('.bd-chipline').getAttribute('aria-label') !== '보일 열' && !b.disabled)`;
  const nf = await ev(`${fchips}.length`);
  check('[조건] 부품 조건 칩 있음', nf >= 2, String(nf));
  const want = await ev(`+${fchips}[0].textContent.split(' ').pop()`);
  const info0 = await ev(`__bd.info('c1')`);
  await ev(`${fchips}[0].click()`);
  await until('조건 거름', `__bd.info('c1') !== ${JSON.stringify(info0)} && __bd.info('c1').includes('후보 ${want}/')`, 20000);
  check('[조건] 표 줄 = 남은 후보(별표 줄 포함, 상한 안)', await ev(`__bd.card('c1').querySelectorAll('.bd-ptable tr[data-model]').length`) <= Math.max(want, 30) + 1, await ev(`__bd.info('c1')`));
  await saved();
  check('[조건] 파일 workbench 에 조건', JSON.stringify(regionIn(path, 'actuator1')?.workbench ?? null).includes('values'), JSON.stringify(regionIn(path, 'actuator1')?.workbench)?.slice(0, 200));
  await click('#undo');
  await until('조건 되돌림', `__bd.info('c1') === ${JSON.stringify(info0)}`, 20000);
  check('[조건] 되돌리기 한 번 = 조건 빠짐, 줄 수 처음대로', await ev(`__bd.card('c1').querySelectorAll('.bd-ptable tr[data-model]').length`) === total);

  // 부품 카드와 잇기 → pick 선 · 같은 색 줄
  const chosen = await ev(`__bd.info('c2').replace(/^(고른 것|추천) /, '')`);
  check('[잇기] 선정기 발치에 추천 형번(아직 안 고름)', /^추천 /.test(await ev(`__bd.info('c2')`)) && !!chosen, await ev(`__bd.info('c2')`));
  await ev(`__bd.card('c2').querySelector('.bd-linkbtn').click()`);
  await until('pick 선', `__bd.wires().pick === 1`);
  await saved();
  const e1 = fileOf(path).board.edges;
  check('[잇기] 파일 edges kind pick c2→c1', e1.length === 1 && e1[0].kind === 'pick' && e1[0].fromNode === 'c2' && e1[0].toNode === 'c1', JSON.stringify(e1));
  await until('같은 색 줄', `[...__bd.card('c1').querySelectorAll('.bd-ptable tr.bd-picked')].map((r) => r.dataset.model).join() === ${JSON.stringify(chosen)}`);
  check('[잇기] 단추가 "잇기 풀기"', await ev(`__bd.card('c2').querySelector('.bd-linkbtn').textContent`) === '잇기 풀기');
  check('[잇기] 범례에 pick 선', await ev(`document.querySelector('.bd-legend').textContent.includes('고른')`), await ev(`document.querySelector('.bd-legend').textContent`));

  // 접힘 → 선 다시 그림 · 파일 fold · 되돌리기 한 번
  const d0 = (await ev(`__bd.wires()`)).d;
  // 선정기 카드는 크기가 정해진 틀이라 접어도 펴도 카드 높이는 그대로고(820), 바뀌는 것은 본문 안 내용(근거 부분)이다 — 본문 내용 높이·보이는 표 줄 수로 잰다.
  const BODY = `(() => { const c = __bd.card('c2'); return { h: c.offsetHeight, content: c.querySelector('.bd-body').scrollHeight, rows: [...c.querySelectorAll('table tr')].filter((e) => e.checkVisibility()).length }; })()`;
  const b0 = await ev(BODY);
  await ev(`__bd.card('c2').querySelector('.bd-src').click()`);
  await until('펼침', `!__bd.card('c2').classList.contains('bd-folded')`);
  await ev(`__bd.frames(3)`);
  const b1 = await ev(BODY);
  const d1 = (await ev(`__bd.wires()`)).d;
  check('[접힘] 펼치면 근거 부분이 나타남(본문 내용 높이·보이는 표 줄이 늘어남)', b1.content > b0.content && b1.rows > b0.rows, JSON.stringify([b0, b1]));
  check('[접힘] 펼쳐도 카드 크기는 그대로라 선이 그대로 이어져 있음', b1.h === b0.h && d1 === d0 && d1.length > 0, `${JSON.stringify([b0.h, b1.h])} ${d0.slice(0, 80)} → ${d1.slice(0, 80)}`);
  check('[접힘] 단추 글 ▾ 근거', await ev(`__bd.card('c2').querySelector('.bd-src').textContent`) === '▾ 근거');
  await saved();
  check('[접힘] 파일 view.fold.evidence = false', nodeIn(path, 'c2').view?.fold?.evidence === false, JSON.stringify(nodeIn(path, 'c2').view));
  await click('#undo');
  await until('접힘 되돌림', `__bd.card('c2').classList.contains('bd-folded')`);
  await ev(`__bd.frames(3)`);
  check('[접힘] 되돌리면 선도 처음 자리', (await ev(`__bd.wires()`)).d === d0);
  // 부품 카드를 접어도 입력칸은 늘 보인다(R0752 2차, 선정기 카드와 같은 계약). 결과·칩·긴 후보 목록은 가려지고 별표 줄만 표에 남는다
  check('[접힘] 접힌 부품 카드: 입력칸은 보임, 결과·칩·후보 목록은 가림, 별표 줄만 보임', await ev(`(() => { const c = __bd.card('c1'); const hid = (q) => { const e = c.querySelector(q); return !e || !e.checkVisibility(); }; const rows = [...c.querySelectorAll('.bd-ptable tr[data-model]')].filter((r) => r.checkVisibility()); return !hid('.bd-body > .region .sel-form') && hid('.bd-body > .region .sel-out') && hid('.bd-chips') && rows.every((r) => r.classList.contains('hb-marked')); })()`));

  // 잇기 풀기 → pick 선 0, 색 줄 없음
  await ev(`__bd.card('c2').querySelector('.bd-linkbtn').click()`);
  await until('잇기 풀림', `__bd.wires().pick === 0 && !__bd.card('c1').querySelector('tr.bd-picked')`);
  await click('#undo');
  await until('잇기 되돌림', `__bd.wires().pick === 1`);
  check('[예외] 페이지 예외 0', s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').length === 0, JSON.stringify(s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails?.exception?.description ?? x.params.exceptionDetails?.text).slice(0, 2)).slice(0, 400));
}

// ---- 결함 찾기 1회차 재현(보드 2단계, 재현 f1~f15 를 옮김) — 낡은 판(build stale)에서 ----
async function regressions(s) {
  const { ev, until, click, saved, path } = s;
  const applies = () => s.server.log.filter((x) => x === 'doc_apply').length;
  const settle = async (k, a0) => { for (let i = 0; i < 200 && applies() - a0 < k; i += 1) await sleep(50); await saved(); }; // 편집 k 번이 다리에 닿고 저장될 때까지
  const rowChips = `__bd.chips('c3').filter((b) => !b.classList.contains('bd-chiptog') && b.textContent !== '모두' && b.closest('.bd-chipline').getAttribute('aria-label') !== '보일 열')`;
  const allBtn = (id) => `__bd.card('${id}').querySelector('.bd-allbtn')`;

  // [1] 낡은 view(없는 열·없는 표의 한 구간)는 무시 — 줄이 다 숨지 않고, 발치 '전체 보기'로 한 번에 푼다(f1·f4b·f4c)
  check('[낡음] 낡은 view 여도 편람 줄이 보임(처음 5줄)', await ev(`__bd.hbRows('c3')`) === 5 && await ev(`__bd.hbTotal('c3')`) > 5, `${await ev(`__bd.hbRows('c3')`)}/${await ev(`__bd.hbTotal('c3')`)}`);
  check('[낡음] 발치 "전체 보기" 보임', await ev(`${allBtn('c3')}.checkVisibility()`));
  check('[낡음] 낡은 한 구간이면 발치에 "한 구간" 없음', !/한 구간/.test(await ev(`__bd.info('c3')`)), await ev(`__bd.info('c3')`));
  await ev(`${allBtn('c3')}.click()`);
  await until('전체 보기', `${allBtn('c3')}.hidden`);
  await saved();
  check('[낡음] 전체 보기 → view 에 rows·cols·pin 없음', (() => { const v = nodeIn(path, 'c3').view ?? {}; return !('rows' in v) && !('cols' in v) && !('pin' in v); })(), JSON.stringify(nodeIn(path, 'c3').view));

  // [2] 접힌 카드도 '확인 필요'와 별표 줄을 보인다(f14) · 접힌 카드에도 크기 손잡이가 있다 [사용자 2026-12-15]
  check('[확인 필요] 접힌 편람: 확인 필요 줄 보임', await ev(`[...__bd.card('c3').querySelectorAll('.hb-stale-line')].filter((e) => e.checkVisibility()).length`) === 1 && await ev(`__bd.card('c3').classList.contains('bd-folded')`));
  check('[확인 필요] 접힌 편람: 맞는 쓴 줄 없음 = 쓴 값 표에 그 줄만', await ev(`[...__bd.card('c3').querySelectorAll('.hb-used-grid tr:not(.sel-head)')].filter((e) => e.checkVisibility()).length`) === 1);
  const ghost = `__bd.card('c1').querySelector('.bd-ptable tr[data-model="NO-SUCH-MODEL"]')`;
  check('[확인 필요] 접힌 부품: 후보에 없는 별표 형번이 별표 켠 채 "확인 필요"', await ev(`!!${ghost} && ${ghost}.checkVisibility() && !!${ghost}.querySelector('.hb-star.on') && !!${ghost}.querySelector('.v-checking')`));
  check('[손잡이] 접힌 카드·계산 카드 모두 보임', await ev(`__bd.card('c3').querySelector('.bd-grip').checkVisibility() && __bd.card('c4').querySelector('.bd-grip').checkVisibility()`));

  // [3] 연달아 누름: 응답 전에 누른 편집도 모두 든다(f2) — 칩 둘·같은 칩 두 번·접힘 두 번·부품 별표
  let a0 = applies();
  await ev(`(() => { const c = ${rowChips}; c[1].click(); c[2].click(); return true; })()`);
  await settle(2, a0);
  check('[대기열] 다른 줄 칩 둘을 한 번에 → keep 2', nodeIn(path, 'c3').view?.rows?.[0]?.keep?.length === 2, JSON.stringify(nodeIn(path, 'c3').view));
  await ev(`__bd.chips('c3').find((b) => b.textContent === '모두').click()`);
  await until('모두', `!__bd.chips('c3').some((b) => b.classList.contains('on') && b.textContent !== '모두')`);
  a0 = applies();
  await ev(`(() => { const b = ${rowChips}[3]; b.click(); b.click(); return true; })()`);
  await settle(2, a0);
  check('[대기열] 같은 줄 칩 두 번 → 거르기 없음', !('rows' in (nodeIn(path, 'c3').view ?? {})), JSON.stringify(nodeIn(path, 'c3').view));
  a0 = applies();
  await ev(`(() => { const b = __bd.card('c2').querySelector('.bd-src'); b.click(); b.click(); return true; })()`);
  await settle(2, a0);
  check('[대기열] 접힘 두 번 → 접힘(화면·파일)', await ev(`__bd.card('c2').classList.contains('bd-folded')`) && nodeIn(path, 'c2').view?.fold?.evidence === true, JSON.stringify(nodeIn(path, 'c2').view));
  const pstars = `[...__bd.card('c1').querySelectorAll('.bd-ptable tr[data-model]:not([data-model="NO-SUCH-MODEL"]) .hb-star')]`;
  a0 = applies();
  await ev(`(() => { const b = ${pstars}; b[0].click(); b[1].click(); return true; })()`);
  await settle(2, a0);
  check('[대기열] 부품 별표 둘을 한 번에 → used +2', regionIn(path, 'actuator1')?.used?.length === 3, String(regionIn(path, 'actuator1')?.used?.length));
  a0 = applies();
  await ev(`(() => { const b = __bd.card('c1').querySelector('.bd-ptable tr[data-model]:not(.hb-marked) .hb-star'); b.click(); b.click(); return true; })()`);
  await settle(2, a0);
  check('[대기열] 같은 부품 별표 두 번 → 그대로', regionIn(path, 'actuator1')?.used?.length === 3, String(regionIn(path, 'actuator1')?.used?.length));

  // [4] 화살표 옮기기 묶음(0.5초) 안에 칩을 눌러도 옮긴 자리가 남는다(f3)
  const x0 = nodeIn(path, 'c3').x;
  a0 = applies();
  await ev(`(() => { const h = __bd.card('c3').querySelector('.bd-head'); h.focus(); for (let i = 0; i < 3; i++) h.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true })); ${rowChips}[1].click(); return true; })()`);
  await settle(2, a0);
  check('[대기열] 화살표 뒤 바로 칩: 파일 x 가 옮긴 자리·칩도 듦', nodeIn(path, 'c3').x === x0 + 24 && nodeIn(path, 'c3').view?.rows?.[0]?.keep?.length === 1, `${x0}→${nodeIn(path, 'c3').x} ${JSON.stringify(nodeIn(path, 'c3').view)}`);
  check('[대기열] 화면 자리도 같음', await ev(`parseInt(__bd.card('c3').style.left)`) === x0 + 24);
  await ev(`${allBtn('c3')}.click()`);
  await until('전체 보기', `${allBtn('c3')}.hidden`);

  // [5] 부품 별표 줄은 조건 칩 밖이어도 보이고 거기서 뺄 수 있다(f5) · 스냅숏은 엔진 값 그대로(f6)
  const fchips = `__bd.chips('c1').filter((b) => !b.classList.contains('bd-chiptog') && b.closest('.bd-chipline').getAttribute('aria-label') !== '보일 열' && !b.disabled)`;
  const info0 = await ev(`__bd.info('c1')`);
  await ev(`${fchips}[0].click()`);
  await until('조건 하나', `__bd.info('c1') !== ${JSON.stringify(info0)}`, 20000);
  const m = await ev(`__bd.card('c1').querySelector('.bd-ptable tr[data-model]:not(.hb-marked)').dataset.model`);
  const row = `__bd.card('c1').querySelector('.bd-ptable tr[data-model=${JSON.stringify(JSON.stringify(m)).slice(1, -1)}]')`;
  await ev(`${row}.querySelector('.hb-star').click()`);
  await until('별표', `!!${row}.querySelector('.hb-star.on')`);
  await ev(`${fchips}.find((b) => b.classList.contains('on')).click()`);
  await until('조건 풂', `__bd.info('c1') === ${JSON.stringify(info0)}`, 20000);
  await ev(`${fchips}.find((b) => !b.classList.contains('on') && b !== ${fchips}[0]).click()`);
  await until('다른 조건', `__bd.info('c1') !== ${JSON.stringify(info0)}`, 20000);
  await until('조건 밖 별표 줄', `!!${row} && /조건 밖/.test(${row}.textContent)`, 20000).catch(() => {});
  check('[부품] 조건 칩 밖 별표 줄이 "조건 밖"으로 보임(접힌 카드)', await ev(`!!${row} && ${row}.checkVisibility() && !!${row}.querySelector('.hb-star.on') && /조건 밖/.test(${row}.textContent) && __bd.card('c1').classList.contains('bd-folded')`), await ev(`${row}?.textContent ?? '없음'`));
  await saved();
  const snap = regionIn(path, 'actuator1').used.find((u) => u.cells[0] === m);
  const docId = /"id":"([^"]+)"/.exec(s.server.trace.find((t) => / selector_workbench /.test(t)) ?? '')?.[1];
  const wb = await s.bridge.call('selector_workbench', { id: docId, region: 'actuator1', compare: [m] });
  const raw = wb.workbench.compare.find((c) => c.model === m)?.row?.attrs ?? {};
  const rawVals = Object.values(raw).map((v) => (v === null || v === undefined ? '' : String(v)));
  const filled = (snap?.cells ?? []).slice(1).filter((c) => c !== '');
  check('[부품] 별표 스냅숏 칸 = 엔진 값 그대로의 글', filled.length > 0 && filled.every((c) => rawVals.includes(c)), `${filled.length}/${rawVals.length}`);
  a0 = applies();
  await ev(`${row}.querySelector('.hb-star').click()`);
  await settle(1, a0);
  check('[부품] 거기서 별표 빼기 → 파일 used 에서 빠짐', !regionIn(path, 'actuator1').used.some((u) => u.cells[0] === m), String(regionIn(path, 'actuator1').used.length));

  // [5b] 작업대가 실패해도(STALE_INPUT) 별표가 다시 받기를 부르지 않고, 다시 받다 실패하면 앞 후보를 둔다(결함 찾기 2회차 1)
  const wbCalls = () => s.server.log.filter((x) => x === 'selector_workbench').length;
  const prow = `__bd.card('c1').querySelectorAll('.bd-ptable tr[data-model]').length`;
  s.inject.failWb = true;
  const w0 = wbCalls(), p0 = await ev(prow), u0 = regionIn(path, 'actuator1').used.length;
  a0 = applies();
  await ev(`__bd.card('c1').querySelector('.bd-ptable tr[data-model]:not(.hb-marked) .hb-star').click()`);
  await settle(1, a0);
  await sleep(500);
  check('[실패 주입] 별표는 작업대를 다시 부르지 않고 표가 남음', wbCalls() === w0 && await ev(prow) === p0 && regionIn(path, 'actuator1').used.length === u0 + 1, `호출 ${wbCalls() - w0} 줄 ${p0}→${await ev(prow)} 쓴 줄 ${u0}→${regionIn(path, 'actuator1').used.length}`);
  await ev(`${fchips}.find((b) => !b.classList.contains('on')).click()`);
  await until('다시 받기 실패', `/앞서 받은 후보/.test(__bd.card('c1').querySelector('.bd-parts').textContent)`, 20000).catch(() => {});
  check('[실패 주입] 다시 받다 실패하면 앞 후보·별표 줄을 두고 까닭을 보임', await ev(`/앞서 받은 후보/.test(__bd.card('c1').querySelector('.bd-parts').textContent)`) && await ev(prow) === p0 + 0 && await ev(`__bd.card('c1').querySelectorAll('.bd-ptable .hb-star.on').length`) === u0 + 1, `${await ev(prow)} ${await ev(`__bd.card('c1').querySelector('.bd-parts').textContent.slice(0, 60)`)}`);
  a0 = applies();
  await ev(`__bd.card('c1').querySelector('.bd-ptable tr.hb-marked:not([data-model="NO-SUCH-MODEL"]) .hb-star').click()`);
  await settle(1, a0);
  check('[실패 주입] 그 상태에서 별표 빼기', regionIn(path, 'actuator1').used.length === u0, String(regionIn(path, 'actuator1').used.length));
  s.inject.failWb = false;
  await ev(`${fchips}.find((b) => b.classList.contains('on')).click()`);
  await until('다시 받음', `!/앞서 받은 후보/.test(__bd.card('c1').querySelector('.bd-parts').textContent)`, 20000).catch(() => {});
  check('[실패 주입] 주입을 풀면 다시 받아 까닭이 사라짐', await ev(`!/앞서 받은 후보/.test(__bd.card('c1').querySelector('.bd-parts').textContent)`));

  // [6] 같은 이름 열이 있는 표: 열 칩은 번호로 가른다(f15) · 다른 표의 한 구간이 가린 표에는 칩을 그리지 않는다(낮음 7)
  const tabs = await ev(`__bd.card('c5').querySelectorAll('.hb-table').length`);
  let dup = null;
  for (let t = 0; t < tabs && dup === null; t += 1) {
    const tb = `__bd.card('c5').querySelectorAll('.hb-table')[${t}]`;
    if (!(await ev(`!!${tb}.querySelector('.bd-chiptog')`))) continue;
    await ev(`${tb}.querySelector('.bd-chiptog').click()`);
    await until('열 칩', `${tb}.querySelectorAll('.bd-chipline[aria-label="보일 열"] .bd-chip').length > 1`);
    const names = await ev(`[...${tb}.querySelectorAll('.bd-chipline[aria-label="보일 열"] .bd-chip:not(.bd-chiptog)')].map((b) => b.textContent)`);
    const d = names.findIndex((x, i) => names.indexOf(x) !== i);
    if (d < 0) continue;
    dup = { t, d, n: names.length };
    const th0 = await ev(`${tb}.querySelectorAll('tr.sel-head th').length`);
    await ev(`[...${tb}.querySelectorAll('.bd-chipline[aria-label="보일 열"] .bd-chip:not(.bd-chiptog)')][${d}].click()`);
    await until('같은 이름 열 숨김', `${tb}.querySelectorAll('tr.sel-head th').length === ${th0 - 1}`, 10000).catch(() => {});
    check('[같은 이름 열] 둘째 열 칩 → 그 열만 숨김', await ev(`${tb}.querySelectorAll('tr.sel-head th').length`) === th0 - 1 && await ev(`[...${tb}.querySelectorAll('.bd-chipline[aria-label="보일 열"] .bd-chip:not(.bd-chiptog)')].map((b) => b.classList.contains('on') ? 1 : 0).join('')`) === names.map((_, i) => (i === d ? 0 : 1)).join(''), `${th0}`);
    await saved();
    check('[같은 이름 열] 파일 view.cols 에 번호', JSON.stringify(nodeIn(path, 'c5').view?.cols?.[0]?.at) === JSON.stringify(names.map((_, i) => i).filter((i) => i !== d)), JSON.stringify(nodeIn(path, 'c5').view?.cols));
  }
  check('[같은 이름 열] 그런 표가 있음(designbook 38)', dup !== null);
  await ev(`${allBtn('c5')}.click()`);
  await until('c5 전체 보기', `${allBtn('c5')}.hidden`);
  await ev(`__bd.card('c5').querySelectorAll('.hb-table')[1].querySelector('.hb-star').click()`);
  await until('c5 별표', `__bd.card('c5').querySelectorAll('.hb-star.on').length === 1`);
  await ev(`__bd.card('c5').querySelectorAll('.hb-table')[0].querySelector('.hb-pin').click()`);
  await until('c5 한 구간', `__bd.info('c5').startsWith('한 구간')`);
  check('[한 구간] 다른 표는 쓴 줄만, 그 표에는 칩 없음', await ev(`(() => { const ts = [...__bd.card('c5').querySelectorAll('.hb-table')]; return ts.length === 2 && !ts[1].querySelector(':scope > .bd-chips') && ts[1].querySelectorAll('.hb-grid tr:not(.sel-head)').length === 1; })()`), await ev(`[...__bd.card('c5').querySelectorAll('.hb-table')].map((t) => !!t.querySelector(':scope > .bd-chips') + ':' + t.querySelectorAll('.hb-grid tr:not(.sel-head)').length).join(',')`));

  // [7] 편람 항목을 바꾸면 거르기가 한 묶음으로 풀리고(접힘은 그대로 — 쓴 줄은 엔진이 원래 비운다), 되돌리기 한 번에 모두 돌아온다(f4b·f4c)
  await ev(`${rowChips}[1].click()`);
  await until('칩 하나', `__bd.hbRows('c3') === 1`);
  await ev(`__bd.card('c3').querySelector('.bd-src').click()`);
  await until('편람 펼침', `!__bd.card('c3').classList.contains('bd-folded')`);
  await saved();
  const title0 = await ev(`__bd.card('c3').querySelector('.hb-title, .hb-head h3, h3')?.textContent ?? ''`);
  await ev(`(() => { const bs = [...__bd.card('c3').querySelectorAll('.hb-nav button[data-card]')].filter((b) => !b.getAttribute('aria-current')); bs[bs.length - 1].click(); return true; })()`);
  await until('항목 바뀜', `(__bd.card('c3').querySelector('.hb-title, .hb-head h3, h3')?.textContent ?? '') !== ${JSON.stringify(title0)}`, 20000);
  await saved();
  const v7 = nodeIn(path, 'c3').view ?? {};
  check('[항목 바꿈] view 의 rows·cols·pin 이 풀리고 접힘은 그대로', !('rows' in v7) && !('pin' in v7) && !('cols' in v7) && v7.fold?.evidence === false, JSON.stringify(v7));
  check('[항목 바꿈] 새 항목 표 줄이 보임', await ev(`__bd.hbRows('c3')`) > 0, String(await ev(`__bd.hbRows('c3')`)));
  check('[항목 바꿈] 쓴 줄은 엔진 규칙대로 비움(다른 항목의 줄이 증빙으로 남지 않게 — opjson set_selector)', !(regionIn(path, 'designbook1')?.used?.length), JSON.stringify(regionIn(path, 'designbook1')?.used)?.slice(0, 80));
  await click('#undo');
  await until('되돌림', `(__bd.card('c3').querySelector('.hb-title, .hb-head h3, h3')?.textContent ?? '') === ${JSON.stringify(title0)}`, 20000);
  await saved();
  check('[항목 바꿈] 되돌리기 한 번 = 항목·거르기·쓴 줄 모두', nodeIn(path, 'c3').view?.rows?.[0]?.keep?.length === 1 && await ev(`__bd.hbRows('c3')`) === 1 && regionIn(path, 'designbook1')?.used?.length === 1, JSON.stringify(nodeIn(path, 'c3').view));
  check('[예외] 페이지 예외 0(재현 장면)', s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').length === 0, JSON.stringify(s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails?.exception?.description ?? '').slice(0, 2)));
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
      else {
        // 같은 모습으로: 잇기 · 편람 펼침 · 열 칩 펼침 · 줄 칩 하나
        await s.ev(`__bd.card('c2').querySelector('.bd-linkbtn').click()`);
        await s.until('pick 선', `__bd.wires().pick === 1`);
        await s.ev(`__bd.card('c3').querySelector('.bd-src').click()`);
        await s.until('편람 펼침', `!__bd.card('c3').classList.contains('bd-folded')`);
        await s.ev(`__bd.chips('c3').find((b) => b.classList.contains('bd-chiptog')).click()`);
        await s.until('열 칩', `__bd.chips('c3', '보일 열').length > 2`);
        await s.ev(`__bd.chips('c3').filter((b) => !b.classList.contains('bd-chiptog'))[1].click()`);
        await s.until('줄 하나', `__bd.hbRows('c3') === 1`);
        await s.saved();
      }
      // 판 맞춰 보기 뒤 사진·재기
      await s.ev(`[...document.querySelectorAll('.bd-zooms .bd-btn')].find((b) => b.textContent === '맞춰 보기').click()`);
      await s.ev(`__bd.frames(4)`);
      await s.shot('fit');
      const fitM = await s.ev(`__bd.measure()`); // 맞춰 보기 = 모든 카드가 화면 안(행 가상화가 다 그린다) — 넘침·잘림은 배치 단위라 배율과 상관없다
      // 100% 로 재기(맞춰 보기는 글이 작아 잘림이 덜 보일 수 있다). 판 틀 밖 카드도 배치는 그대로라 같이 잰다
      await s.click('.bd-zooms .bd-zoom');
      await s.ev(`__bd.frames(4)`);
      await s.shot('100');
      const ms = [fitM, await s.ev(`__bd.measure()`)];
      const ov = await s.ev(`__bd.overlaps()`);
      const outCount = ms.reduce((a, m) => a + m.outCount, 0), overlaps = ms.reduce((a, m) => a + m.overlaps, 0), hs = Math.max(...ms.map((m) => m.hscroll));
      check(`${tag} 카드 겹침 0`, ov.length === 0, JSON.stringify(ov));
      check(`${tag} 잘림·창 밖·형제 겹침 0`, outCount + overlaps === 0, JSON.stringify(ms.map((m) => ({ out: m.out, pairs: m.pairs }))));
      check(`${tag} 가로 넘침 0`, hs <= 0, String(hs));
      check(`${tag} 페이지 예외 0`, s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').length === 0, JSON.stringify(s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails?.exception?.description ?? x.params.exceptionDetails?.text).slice(0, 2)).slice(0, 400));
      report.push({ tag, 요소: ms.map((m) => m.seen), 잘림: outCount, 형제겹침: overlaps, 카드겹침: ov.length, 가로넘침: Math.max(0, hs) });
    } catch (e) {
      fails += 1;
      console.log(`실패: [${tag}] ${String(e.message ?? e).slice(0, 300)}`);
      console.log(`  명령 꼬리: ${s.server.trace.slice(-4).map((l) => l.slice(0, 160)).join('\n  ')}`);
      for (const m of s.c.events.filter((x) => x.method === 'Runtime.exceptionThrown').slice(-3)) console.log(`  예외: ${JSON.stringify(m.params.exceptionDetails).slice(0, 400)}`);
      console.log(`  편람: 줄 ${await s.ev(`__bd.hbRows('c3')`).catch(() => '?')} 발치 ${await s.ev(`__bd.info('c3')`).catch(() => '?')} 칩 ${await s.ev(`__bd.chips('c3').map((b) => b.className.replace('bd-chip', '') + b.textContent.length).join(',')`).catch(() => '?')}`);
      await s.shot('fail').catch(() => {});
    } finally { s.close(); }
    console.log(`[${tag}] 끝`);
  }
}
if (!ONLY || ONLY === 'stale') {
  let s = null;
  try {
    s = await scene('dark', 1440, { stale: true }); // 낡은 view 에 줄이 다 숨던 판은 여기서 '편람 표' 시간 초과로 실패한다
    await regressions(s);
  } catch (e) {
    fails += 1;
    console.log(`실패: [재현] ${String(e.message ?? e).slice(0, 300)}`);
    if (s) {
      console.log(`  명령 꼬리: ${s.server.trace.slice(-4).map((l) => l.slice(0, 160)).join('\n  ')}`);
      await s.shot('stale-fail').catch(() => {});
    }
  } finally { s?.close(); }
  console.log('[재현] 끝');
}
console.log(JSON.stringify(report));
browser.close();
chrome.kill();
console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
