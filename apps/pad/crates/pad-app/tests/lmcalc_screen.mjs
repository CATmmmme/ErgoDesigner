// LM 가이드 계산기 화면 시험·캡처(R0762): 실제 web/(index.html·app.js)을 창 없는 크롬에 띄우고, 패드 명령은 가짜(__TAURI__), 계산은 선정기 파이썬 창구(common/lm_engine.py).
// 실행: PAD_SELECTOR_ROOT=<선정기 루트> node crates/pad-app/tests/lmcalc_screen.mjs   (루트나 크롬이 없으면 건너뜀)
// 환경: PAD_PYTHON(기본 <루트>/.venv/bin/python) · CHROME_PATH · LM_SHOTS=<캡처 폴더>(없으면 찍지 않고 단언만). 값은 모두 지어낸 것.
// LM_BRIDGE·LM_PACK 을 주면 계산·도구 목록을 실제 팩에서 받는다(common/lm_bridge.mjs). 중력 화살표 대조만 파이썬.
import { createServer } from 'node:http';
import { readFile, writeFile, mkdir, mkdtemp } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge } from './common/lm_bridge.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = join(HERE, '..', 'web');
const ROOT = process.env.PAD_SELECTOR_ROOT;
const PY = process.env.PAD_PYTHON ?? (ROOT && join(ROOT, '.venv', 'bin', 'python'));
const CHROME = process.env.CHROME_PATH ?? `${process.env.HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const OUT = process.env.LM_SHOTS ?? null;
if (!ROOT || !existsSync(PY) || !existsSync(CHROME)) {
  console.log('건너뜀: PAD_SELECTOR_ROOT(선정기 루트)·파이썬·크롬이 있어야 한다');
  process.exit(0);
}
if (OUT) await mkdir(OUT, { recursive: true });

const engine = spawn(PY, [join(HERE, 'common', 'lm_engine.py'), ROOT], { stdio: ['ignore', 'pipe', 'inherit'] });
const port = await new Promise((ok, bad) => { engine.stdout.once('data', (d) => ok(Number(String(d).trim()))); engine.once('exit', () => bad(new Error('엔진이 뜨지 않음'))); });
const bridge = process.env.LM_BRIDGE ? await startBridge(process.env.LM_BRIDGE, process.env.LM_PACK) : null;
const TOOLS = bridge?.tools ?? [{ id: 'lm_calc', title: 'LM 가이드 계산', status: '검증 완료', inputs: [] }];
const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.svg': 'image/svg+xml' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p === '/calc') {
    let body = '';
    for await (const c of req) body += c;
    const { input } = JSON.parse(body);
    if (bridge && !input.gravity) return void res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(await bridge.calc(input)));
    const r = await fetch(`http://127.0.0.1:${port}/calc`, { method: 'POST', body });
    return void res.writeHead(r.status, { 'content-type': 'application/json' }).end(await r.text());
  }
  if (p.includes('..')) return void res.writeHead(400).end();
  const file = p === '/' ? 'index.html' : p;
  try {
    const body = await readFile(join(WEB, file));
    res.writeHead(200, { 'content-type': MIME[extname(file)] ?? 'application/octet-stream' }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

// 패드 명령 대역: 선정기 도구 목록·selector_preview·lmcalc_*(파일 대신 sessionStorage — 새로고침해도 남는다)를 답한다. __noPack 이면 도구가 없다. __sent·__busy·__max 로 요청 순서를 본다.
const SHIM = (embedded, noPack) => `(() => {
  ${embedded ? 'window.__ergo = {};' : ''}
  const files = JSON.parse(sessionStorage.getItem('__files') || '{}');
  const keep = () => sessionStorage.setItem('__files', JSON.stringify(files));
  window.__files = files; window.__keep = keep; window.__writes = []; window.__deleted = []; window.__broken = []; window.__writeDelay = 0; window.__writing = 0; window.__maxWriting = 0; window.__fail = false;
  let serial = Number(sessionStorage.getItem('__serial') || 0);
  const next = () => { sessionStorage.setItem('__serial', ++serial); return serial; };
  const lmcalc = async (cmd, args) => {
    if (cmd === 'lmcalc_list') return [...Object.entries(files).map(([id, f]) => ({ id, name: f.name, modified_ms: f.modified_ms, ...f.data.summary })), ...window.__broken];
    if (cmd === 'lmcalc_read') {
      const f = files[args.id];
      if (!f) throw '읽지 못했습니다(시험)';
      return JSON.parse(JSON.stringify({ id: args.id, ...f }));
    }
    if (cmd === 'lmcalc_write') {
      if (window.__fail) throw '디스크가 찼습니다';
      window.__writes.push({ ...JSON.parse(JSON.stringify(args)), at: performance.now() });
      window.__maxWriting = Math.max(window.__maxWriting, ++window.__writing);
      try {
        if (window.__writeDelay) await new Promise((ok) => setTimeout(ok, window.__writeDelay));
        const id = args.id ?? 'c' + next();
        if (args.id && files[id]?.rev !== args.baseRev) throw 'changed: 다른 곳에서 바뀌었습니다';
        files[id] = { name: args.name, data: args.data, rev: 'r' + next(), modified_ms: Date.now() };
        keep();
        return { id, rev: files[id].rev, modified_ms: files[id].modified_ms };
      } finally { window.__writing -= 1; }
    }
    window.__deleted.push(args.id);
    delete files[args.id];
    window.__broken = window.__broken.filter((b) => b.id !== args.id);
    keep();
    return null;
  };
  window.__sent = []; window.__busy = 0; window.__max = 0; window.__delay = 0; window.__noPack = ${noPack};
  const invoke = async (raw, args) => {
    const cmd = raw.replace('plugin:pad|', '');
    if (cmd === 'selector_tools') return window.__noPack ? [] : ${JSON.stringify(TOOLS)};
    if (cmd === 'selector_preview') {
      if (window.__noPack) throw "계산 항목 'lm_calc' 가 없습니다 — 그 계산 항목의 팩을 가져오세요";
      window.__sent.push(args.input);
      window.__max = Math.max(window.__max, ++window.__busy);
      try {
        const r = await (await fetch('/calc', { method: 'POST', body: JSON.stringify({ input: args.input }) })).json();
        if (window.__delay) await new Promise((ok) => setTimeout(ok, window.__delay));
        if (window.__extra) Object.assign(r, window.__extra);
        if (window.__unsure && r.candidates?.length) r.candidates[0].one_piece_unsure = true;
        return { input: args.input, result: r };
      } finally { window.__busy -= 1; }
    }
    if (cmd === 'doc_take_pending') return [];
    if (cmd.startsWith('lmcalc_')) return lmcalc(cmd, args);
    return null;
  };
  const nothing = async () => () => {};
  const win = new Proxy({}, { get: (_, k) => (String(k).startsWith('on') ? nothing : async () => false) });
  window.__TAURI__ = { core: { invoke }, event: { listen: nothing }, window: { getCurrentWindow: () => win } };
})();`;

const profile = await mkdtemp(join(tmpdir(), 'lm-chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);

// 중간에 죽어도 띄운 크롬·엔진은 끈다(남으면 파이프가 닫히지 않는다).
process.on('exit', () => { chrome.kill(); engine.kill(); });
let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };

async function openPage(w, h, { embedded = false, noPack = false, theme = 'dark' } = {}) {
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 30000, untilMs: 15000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM(embedded, noPack) });
  await c.cdp('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/` });
  await c.until('앱 시작', `!!window.padLm && !!document.getElementById('lm-open') && document.getElementById('lm-open').hidden === ${noPack}`).catch(async (e) => {
    console.log(c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails.exception?.description).join('\n').slice(0, 1500));
    console.log(c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails.exception?.description).join('\n').slice(0, 1500));
    console.log(await c.evaluate(`JSON.stringify({ lm: !!window.padLm, hidden: document.getElementById('lm-open')?.hidden, say: document.body.innerText.slice(0, 300) })`));
    throw e;
  });
  await sleep(200);
  await c.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}'), true`);
  return c;
}

const mass = (name, kg, x, y, z, carried = 'both') => ({ name, mode: 'mass', mass_kg: String(kg), size: ['', '', ''], material: '', density: '', x_mm: String(x), y_mm: String(y), z_mm: String(z), carried });
const BASE = {
  layout: { rail_span_mm: '300', block_span_mm: '200' }, posture: { kind: 'horizontal', angle_deg: '' },
  motion: { stroke_mm: '600', speed_m_s: '1', accel_time_s: '0.2', decel_time_s: '' }, usage: { per: 'hour', count: '600' },
  masses: [mass('테이블', 25, 0, 0, 60), mass('공작물', 15, 60, 40, 150, 'go')], drive: { y_mm: '0', z_mm: '20' },
  fW: '1.5', rail: { end_margin_mm: '20', length_mm: '', tapped: false }, machine: '반송장치', series_priority: ['SHS', 'HSR'],
};
const CASES = {
  wall: { ...BASE, posture: { kind: 'wall', angle_deg: '' } },
  slant_lateral: { ...BASE, posture: { kind: 'slant_lateral', angle_deg: '30' } },
  slant_frontal: { ...BASE, posture: { kind: 'slant_frontal', angle_deg: '30' } },
  empty: {},
  base: BASE,
  fail: { ...BASE, masses: [mass('무거운 테이블', 9000, 120, 60, 400)], criteria: { fS_min: '3', fS_reason: '', life_h: '20000' }, space: { max_height_mm: '40', max_block_width_mm: '', max_rail_width_mm: '' }, selected: { model: 'SHS 25C', series: 'SHS' } },
  vertical: { ...BASE, posture: { kind: 'vertical', angle_deg: '' }, masses: [{ ...mass('헤드', 30, 0, 0, 120), name: '' }, { name: '블록재', mode: 'size', mass_kg: '', size: ['200', '150', '80'], material: '알루미늄 A1100', density: '', x_mm: '-80', y_mm: '-90', z_mm: '150', carried: 'both' }], forces: [{ name: '절삭력', fx_N: '200', fy_N: '0', fz_N: '-400', x_mm: '120', y_mm: '40', z_mm: '180', phase: 'steady', carried: 'go' }], criteria: { fS_min: '3', fS_reason: '시험용 사유 — 저속 조립 지그', life_h: '20000' }, series_priority: ['SHS'], selected: { model: 'SHS 25C', series: 'SHS', preload: 'C0', accuracy: 'H' } },
  many: { ...BASE, series_priority: [], machine: '' },
};

// 다시 열 때 나가는 판(움직임)이 남아 있으면 첫 요소가 옛 판의 것이다 — 판이 하나가 될 때까지 기다린다
const settle = (c) => c.until('답 끝', `window.padLm.live()?.idle() === true && document.querySelectorAll('.wb-lm').length <= 1`);
const OPEN = (ctx = '{}') => `(window.padLm.open({ document, invoke: window.__TAURI__.core.invoke, ...${ctx} }), true)`;
/** 화면 상태를 파일 하나로 심고 그 계산을 연다. */
const openState = async (c, state) => {
  await c.evaluate(`(() => { const G = window.padLmLogic; const id = 't' + Object.keys(window.__files).length;
    window.__files[id] = { name: id, rev: 'r0', modified_ms: Date.now(), data: { version: 1, input: G.toInput(G.restore(${JSON.stringify(state)})), summary: { model: '', verdict: '', order: '' } } }; window.__keep();
    window.padLm.open({ document, invoke: window.__TAURI__.core.invoke, linkedRegion: { regionId: 'seed', calcId: id } }); return true; })()`);
  await settle(c);
  await sleep(150);
};
const shot = async (c, name) => { if (OUT) await writeFile(join(OUT, `${name}.png`), Buffer.from((await c.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')); };
const text = (c, sel) => c.evaluate(`Array.from(document.querySelectorAll(${JSON.stringify(sel)})).map((e) => e.textContent).join('|')`);
/** 가로로 넘치거나 잘린 요소(스크롤 칸 안 말줄임 제외). */
const overflow = (c) => c.evaluate(`Array.from(document.querySelectorAll('.wb-lm *:not(svg):not(svg *)')).filter((e) => e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1 && !e.matches('input,select,.lm-points,.lm,.lm-table-box,.wb-scroll')).map((e) => e.className + ':' + e.textContent.slice(0, 30))`);

/** 점 이름표가 다른 이름표·블록 숫자·점을 덮는 곳(블록·선 위는 글 바탕 칠로 읽힌다). */
const OVERLAPS = `(() => {
  const out = [];
  for (const svg of document.querySelectorAll('.lm-canvas svg')) {
    const box = (e) => e.getBoundingClientRect();
    const hit = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 3;
    const labels = [...svg.querySelectorAll('.lm-pt text')];
    const others = [...svg.querySelectorAll('.lm-load, .lm-dot, .lm-cross')];
    labels.forEach((a, i) => { for (const b of [...labels.slice(i + 1), ...others]) if (b.parentNode !== a.parentNode && hit(box(a), box(b))) out.push(a.textContent + ' x ' + (b.textContent || b.getAttribute('class'))); });
  }
  return out;
})()`;

for (const [w, h] of [[1366, 768], [1920, 1080]]) {
  for (const theme of ['dark', 'light']) {
    const c = await openPage(w, h, { theme });
    for (const [name, state] of Object.entries(CASES)) {
      await openState(c, state);
      await shot(c, `${w}x${h}-${theme}-${name}`);
      const hits = await c.evaluate(OVERLAPS);
      check(`${w} ${theme} ${name}: 그림 이름표 겹침 없음`, hits.length === 0, JSON.stringify(hits));
      check(`${w} ${theme} ${name}: 넘침 없음`, (await overflow(c)).length === 0, JSON.stringify(await overflow(c)));
    }
    c.close();
  }
}

{ // 좁은 창의 후보 표: 가로 스크롤이 없고 머리가 잘리지 않는다. 등급 모자람이 있는 줄까지
  const c = await openPage(1366, 768);
  for (const [w, h] of [[1100, 700], [1190, 750], [1280, 720], [1366, 768], [1920, 1080]]) {
    await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
    for (const [name, state] of [['base', BASE], ['shortfall', { ...BASE, machine: '3차원 측정기', series_priority: ['SRS', 'RSR'] }], ['many', CASES.many]]) {
      await openState(c, state);
      const m = await c.evaluate(`(() => { const box = document.querySelector('.lm-table-box'), t = box.querySelector('table'); const cut = [...t.querySelectorAll('th, td')].filter((e) => e.offsetParent !== null && e.scrollWidth > e.clientWidth + 1).map((e) => e.textContent); return { over: box.scrollWidth - box.clientWidth, table: t.offsetWidth, box: box.clientWidth, cut, heads: [...t.querySelectorAll('th')].filter((e) => e.offsetParent !== null).map((e) => e.textContent), short: [...t.querySelectorAll('.lm-short, .lm-short-under')].filter((e) => e.offsetParent !== null && e.textContent).length, lines: Math.max(...[...t.querySelectorAll('tbody tr')].map((r) => r.offsetHeight)) }; })()`);
      check(`${w} ${name}: 후보 표에 가로 스크롤·잘림 없음`, m.over <= 0 && m.cut.length === 0, JSON.stringify(m));
      check(`${w} ${name}: 좁으면 등급 모자람 열을 접고 형번 밑에`, m.heads.includes('등급 모자람') === (w >= 1366) && (name !== 'shortfall' || m.short > 0), JSON.stringify(m));
      await c.evaluate(`(document.querySelector('.lm-table-box').scrollIntoView({ block: 'start' }), true)`);
      if (name !== 'many') await shot(c, `cands-${w}-${name}`);
      await c.evaluate(`(window.padLm.live().panel.close('close'), true)`);
      await c.until('판 닫힘', `!document.querySelector('.wb-lm')`);
    }
  }
  c.close();
}

{ // 메뉴·동작
  const c = await openPage(1366, 768);
  const ev = (s) => c.evaluate(s);
  await ev(`(document.getElementById('add-open').click(), document.getElementById('lm-open').click(), true)`);
  await c.until('판 열림', `!!document.querySelector('.wb-lm')`);
  await settle(c);
  check('메뉴에서 열림', (await text(c, '.wb-lm .wb-title')) === 'LM 가이드 계산');
  check('기울임 각도 칸은 숨음', await ev(`(() => { const r = [...document.querySelectorAll('.lm-row')].find((e) => e.textContent.includes('기울임 각도')); return r.hidden && getComputedStyle(r).display === 'none'; })()`));
  check('빈 입력: 더 필요한 것', (await text(c, '.lm-need')).includes('행정'));
  check('빈 입력: 추천 없음', (await text(c, '.lm-verdict')).includes('추천하지 않습니다'));
  // 입력을 바깥에 돌려준다 → 닫았다 메뉴로 다시 열면 그대로
  const type = (field, value) => ev(`(() => { const e = document.querySelector('.wb-lm [data-field="${field}"]'); e.focus(); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  await type('motion.stroke_mm', '600');
  await ev(`(document.querySelector('.lm-close').click(), document.getElementById('lm-open').click(), true)`);
  await c.until('다시 열림', `document.querySelector('.wb-lm [data-field="motion.stroke_mm"]')?.value === '600'`);
  check('다시 열면 입력 유지', true);
  await settle(c);

  await openState(c, BASE);
  check('추천 형번이 보임', (await text(c, '.lm-v-model')) === 'SHS 15V');
  check('자동 5 표기', (await text(c, '.lm-verdict .lm-auto')).includes('자동으로 5 선택'));
  check('블록 하중 4개', (await ev(`document.querySelectorAll('.lm-load').length`)) === 4);

  // 끌기: 공작물을 위 그림에서 끌면 값·하중이 바뀌고, 놓은 자리에 남는다
  const pt = `.lm-view-top .lm-pt[data-kind="mass"][data-index="1"]`;
  const at = () => ev(`(() => { const r = document.querySelector('${pt} .lm-hit').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  const mouse = (type, p, buttons = 1) => c.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons, clickCount: 1 });
  const before = { load: await text(c, '.lm-load'), x: await ev(`window.padLm.live().state().masses[1].x_mm`) };
  const from = await at();
  const to = { x: from.x + 40, y: from.y - 24 };
  await ev(`(window.__delay = 120, window.__max = 0)`);
  await mouse('mousePressed', from);
  check('누르기만 하면 값이 그대로', (await ev(`window.padLm.live().state().masses[1].x_mm`)) === before.x);
  const sentBefore = await ev(`window.__sent.length`);
  for (let i = 1; i <= 8; i++) { await mouse('mouseMoved', { x: from.x + 5 * i, y: from.y - 3 * i }); await sleep(20); }
  const held = await at();
  await mouse('mouseReleased', to, 0);
  await settle(c);
  await sleep(100);
  const after = await at();
  check('끌어 값이 바뀜', (await ev(`window.padLm.live().state().masses[1].x_mm`)) !== before.x);
  check('끌어 하중이 바뀜', (await text(c, '.lm-load')) !== before.load);
  check('놓은 자리에서 옮겨 가지 않음', Math.abs(after.x - held.x) < 1 && Math.abs(after.y - held.y) < 1, JSON.stringify({ held, after, to }));
  check('놓은 자리가 마우스 자리', Math.hypot(after.x - to.x, after.y - to.y) < 6, JSON.stringify({ after, to }));
  check('편집 칸이 따라옴', (await ev(`document.querySelector('.wb-lm [data-field="masses[1].x_mm"]').value`)) === (await ev(`window.padLm.live().state().masses[1].x_mm`)));
  check('한 번에 하나만 보냄', (await ev(`window.__max`)) === 1);
  check('끄는 동안 요청을 줄여 보냄', (await ev(`window.__sent.length`)) - sentBefore < 9);

  // 늦은 답 버리기: 답이 오기 전에 값을 바꾸면 앞 답은 그리지 않는다
  await openState(c, BASE);
  await ev(`window.__delay = 600`);
  await ev(`(() => { window.__seen = []; new MutationObserver(() => { const m = document.querySelector('.lm-v-nums b')?.textContent; if (m && window.__seen.at(-1) !== m) window.__seen.push(m); }).observe(document.querySelector('.lm-col-out'), { childList: true, subtree: true }); return true; })()`);
  const fs0 = await text(c, '.lm-v-nums b');
  await ev(`(document.querySelector('.lm-points [data-point="mass:0"]').click(), true)`);
  await type('masses[0].mass_kg', '200');
  await type('masses[0].mass_kg', '2000');
  await settle(c);
  const seen = await ev(`window.__seen`);
  check('늦은 답은 버림', seen.filter((s) => s !== fs0.split('|')[0]).length === 1, JSON.stringify(seen));
  await ev(`window.__delay = 0`);

  // 등급 확정 → 형번 고정, 형번을 바꾸면 확정이 풀림
  await openState(c, BASE);
  await ev(`(document.querySelector('[data-fk="preload:C1"]').click(), true)`);
  await settle(c);
  check('예압 확정이 형번을 고정', (await ev(`(() => { const s = window.padLm.live().state().selected; return s.model + '/' + s.preload; })()`)) === 'SHS 15V/C1');
  check('없는 등급은 못 고름', await ev(`document.querySelector('[data-fk="preload:C0"]').disabled`));
  check('미완성 주문 형번 표시', (await text(c, '.lm-order .lm-pill')) === '아직 주문할 수 없음');
  await ev(`(document.querySelector('[data-fk="accuracy:H"]').click(), true)`);
  await settle(c);
  check('둘 다 확정하면 완성', (await text(c, '.lm-order .lm-pill')) === '완성', await text(c, '.lm-order'));
  const gradeNotes = () => c.evaluate(`[...document.querySelectorAll('.lm-grade .lm-note')].map((p) => p.textContent)`);
  const notes = await gradeNotes();
  check('확정 뒤 안내: 추천과 다르게 / 추천대로', notes[0] === '추천은 보통입니다(점선 테두리). C1로 확정했습니다.' && /^(추천 등급으로 확정했습니다\. 다시 누르면 확정을 풉니다\.|추천은 .+입니다\(점선 테두리\)\. H로 확정했습니다\.)$/.test(notes[1]), JSON.stringify(notes));
  await shot(c, '1366x768-dark-confirmed');
  await ev(`(document.querySelector('.lm-col-out').scrollTop = 1e6, document.querySelector('[data-key="loads"]').open = true, true)`);
  await sleep(100);
  await ev(`(document.querySelector('.lm-col-out').scrollTop = 1e6, true)`);
  await shot(c, '1366x768-dark-confirmed-bottom');
  await ev(`(document.querySelector('[data-fk="model:SHS:SHS 25C"]').click(), true)`);
  await settle(c);
  check('형번을 바꾸면 확정이 풀림', (await ev(`window.padLm.live().state().selected.model + '/' + window.padLm.live().state().selected.preload`)) === 'SHS 25C/');
  c.close();
}

{ // 결론 카드·남은 일, 새 결과 칸, 중력 화살표, 외력·구동 끌기
  const c = await openPage(1366, 768);
  const ev = (s) => c.evaluate(s);
  await openState(c, BASE);
  check('주문 형번이 첫 화면에', await ev(`(() => { const r = document.querySelector('.lm-v-order').getBoundingClientRect(); return r.height > 0 && r.bottom <= innerHeight; })()`));
  check('미완성은 흐리게 + 남은 일 2', (await text(c, '.lm-v-order .lm-code.draft')) !== '' && (await text(c, '.lm-pending')) === '남은 일 2');
  await ev(`(document.querySelector('.lm-pending').click(), true)`);
  check('남은 일 → 예압 칸', await ev(`!!document.activeElement.closest('[data-grade="preload"]')`));
  await ev(`(document.querySelector('.lm-pending').click(), true)`);
  check('다시 누르면 정도 칸', await ev(`!!document.activeElement.closest('[data-grade="accuracy"]')`));
  for (const k of ['preload:C1', 'accuracy:H']) { await ev(`(document.querySelector('[data-fk="${k}"]').click(), true)`); await settle(c); }
  check('확정하면 또렷한 완성 형번', (await ev(`!!document.querySelector('.lm-v-order .lm-code:not(.draft)')`)) && (await text(c, '.lm-v-order .lm-pill')) === '완성');
  await ev(`(document.querySelector('.lm-col-out').scrollTop = 0, true)`);
  await shot(c, '1366x768-dark-order-complete');
  check('10만 h 는 본문 글꼴', await ev(`getComputedStyle(document.querySelector('.lm-table td.wb-num')).fontFamily === getComputedStyle(document.body).fontFamily`));

  // 창구에 아직 없는 칸: 없으면 글만, 있으면 그린다
  await ev(`(window.__extra = { other_series: [], masses: [] }, true)`);
  await openState(c, BASE);
  check('other_series·masses 가 비면 펼침·셈한 무게 없음', await ev(`!document.querySelector('[data-key="others"]') && !document.querySelector('.lm-computed:not([hidden])')`));
  await ev(`(window.__extra = null, true)`);
  await openState(c, { ...CASES.vertical, masses: [CASES.vertical.masses[1]], selected: { model: '', series: '' } });
  check('셈한 무게', (await text(c, '.lm-computed b')) === '6.48 kg');
  check('크기+재질 편집 칸이 잘리지 않음', await ev(`(() => { const e = document.querySelector('.lm-editor'); return e.scrollHeight <= e.clientHeight; })()`));
  check('밀도 출처(choices)', (await text(c, '.lm-material .lm-row-l')).includes('MISUMI') && (await text(c, '.lm-material .lm-row-l')).includes('금속재료 비중'), await text(c, '.lm-material .lm-row-l'));
  await ev(`(document.querySelector('[data-key="others"]').open = true, true)`);
  await shot(c, '1366x768-dark-other-series');
  const other = await ev(`(() => { const b = document.querySelector('[data-fk^="other:"]'); const s = b.dataset.fk.slice(6); b.click(); return s; })()`);
  await settle(c);
  check('계열을 우선순위 끝에', (await ev(`window.padLm.live().state().series_priority.join()`)) === `SHS,${other}`, other);

  // 중력 화살표: 엔진 gravity_vector_N 과 대조 (위 = x 오른쪽·y 위, 옆 = x 오른쪽·z 위)
  for (const [kind, angle] of [['horizontal', ''], ['vertical', ''], ['wall', ''], ['slant_lateral', '30'], ['slant_lateral', '-30'], ['slant_frontal', '30'], ['slant_frontal', '-30']]) {
    await openState(c, { ...BASE, posture: { kind, angle_deg: angle } });
    const g = await (await fetch(`http://127.0.0.1:${port}/calc`, { method: 'POST', body: JSON.stringify({ input: { gravity: { kind, angle_deg: Number(angle) || 0 } } }) })).json();
    for (const [name, u, v] of [['top', g[0], g[1]], ['side', g[0], g[2]]]) {
      const d = await ev(`document.querySelector('.lm-view-${name} path.lm-grav')?.getAttribute('d') ?? ''`);
      const m = Math.hypot(u, v) / Math.hypot(...g);
      if (m > 0.05) {
        const [x1, y1, x2, y2] = d.match(/-?[\d.]+/g).map(Number);
        const len = Math.hypot(x2 - x1, y2 - y1);
        check(`중력 ${kind} ${angle} ${name}`, Math.abs((x2 - x1) / len - u / Math.hypot(u, v)) < 1e-6 && Math.abs(-(y2 - y1) / len - v / Math.hypot(u, v)) < 1e-6, d);
      } else {
        const away = name === 'top' ? -g[2] : g[1]; // 화면 안쪽(+)
        check(`중력 ${kind} ${angle} ${name}`, (await text(c, `.lm-view-${name} .lm-tg`)).includes(away > 0 ? '화면 안쪽' : '화면 바깥'));
      }
    }
  }

  // 외력·구동 점 끌기
  await openState(c, CASES.vertical);
  const drag = async (sel, dx, dy) => {
    const at = () => ev(`(() => { const r = document.querySelector('${sel} .lm-hit').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    const mouse = (type, p, buttons = 1) => c.cdp('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', buttons, clickCount: 1 });
    const from = await at();
    const to = { x: from.x + dx, y: from.y + dy };
    await mouse('mousePressed', from);
    for (let i = 1; i <= 5; i++) await mouse('mouseMoved', { x: from.x + (dx * i) / 5, y: from.y + (dy * i) / 5 });
    await mouse('mouseReleased', to, 0);
    await settle(c);
    await sleep(100);
    const after = await at();
    return Math.hypot(after.x - to.x, after.y - to.y);
  };
  const st = () => ev(`JSON.parse(JSON.stringify(window.padLm.live().state()))`);
  let before = await st();
  const load = await text(c, '.lm-load');
  check('외력 점이 놓은 자리에', (await drag('.lm-view-top .lm-pt[data-kind="force"]', -50, 30)) < 6);
  let now = await st();
  check('외력 x·y 가 바뀌고 z 는 그대로', now.forces[0].x_mm !== before.forces[0].x_mm && now.forces[0].y_mm !== before.forces[0].y_mm && now.forces[0].z_mm === before.forces[0].z_mm);
  check('외력을 끌면 하중이 바뀜', (await text(c, '.lm-load')) !== load);
  before = now;
  check('구동 점이 놓은 자리에', (await drag('.lm-view-side .lm-pt[data-kind="drive"]', 0, -40)) < 6);
  now = await st();
  check('구동 z 만 바뀜', now.drive.z_mm !== before.drive.z_mm && now.drive.y_mm === before.drive.y_mm);
  check('구동 칸이 따라옴', (await ev(`document.querySelector('.wb-lm [data-field="drive.z_mm"]').value`)) === now.drive.z_mm);
  c.close();
}

{ // 디자이너 안(embedded)
  const c = await openPage(1366, 768, { embedded: true });
  await openState(c, BASE);
  check('embedded 판', await c.evaluate(`document.querySelector('.wb-lm').classList.contains('embedded')`));
  await shot(c, '1366x768-dark-embedded');
  c.close();
}
{ // 팩 없음
  const c = await openPage(1366, 768, { noPack: true });
  check('도구가 없으면 메뉴에 없음', await c.evaluate(`getComputedStyle(document.getElementById('lm-open')).display === 'none'`));
  await openState(c, {});
  check('팩 없음 안내', (await text(c, '.lm-nopack-t')) === 'LM 계산기 팩이 없습니다');
  await shot(c, '1366x768-dark-nopack');
  c.close();
}

{ // 계산 파일: 자동 저장 · 닫을 때 · 마지막 계산 · 복사 · 비교 · 목록 · 지우기
  const c = await openPage(1366, 768);
  const ev = (s) => c.evaluate(s);
  const click = (sel) => ev(`(document.querySelector('${sel}').click(), true)`);
  const type = (sel, value) => ev(`(() => { const e = document.querySelector('${sel}'); e.focus(); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  const field = (f) => `.wb-lm [data-field="${f}"]`;
  const writes = () => ev(`window.__writes.length`);
  const files = () => ev(`JSON.parse(JSON.stringify(window.__files))`);
  const viaMenu = async () => { await ev(`(document.getElementById('add-open').click(), document.getElementById('lm-open').click(), true)`); await c.until('판', `!!document.querySelector('.wb-lm .lm')`); await settle(c); };
  const saved = () => c.until('저장됨', `document.querySelector('.lm-save')?.dataset.status === 'saved' && window.__writing === 0`);

  await viaMenu();
  await sleep(1200);
  await click('.lm-close');
  await sleep(200);
  check('손대지 않은 빈 계산은 파일이 없음', (await writes()) === 0);

  await viaMenu();
  const t0 = await ev(`performance.now()`);
  for (const v of ['6', '60', '600']) await type(field('motion.stroke_mm'), v);
  await sleep(400);
  check('0.8초 전에는 쓰지 않음', (await writes()) === 0 && (await text(c, '.lm-save')) === '저장 대기');
  await saved();
  const first = await ev(`window.__writes[0]`);
  check('0.8초 뒤 한 번', (await writes()) === 1 && first.at - t0 >= 790 && first.id === null && first.baseRev === null && first.data.version === 1 && first.data.input.motion.stroke_mm === 600, JSON.stringify(first));
  await type(field('motion.stroke_mm'), '700');
  await saved();
  const second = await ev(`window.__writes[1]`);
  check('다음 쓰기는 id·baseRev', second.id !== null && second.baseRev !== null && second.name === '새 계산');

  // 닫을 때
  const t1 = await ev(`performance.now()`);
  await type(field('motion.stroke_mm'), '800');
  await click('.lm-close');
  await c.until('닫을 때 저장', `window.__writes.length === 3`);
  check('닫을 때는 기다리지 않고 씀', (await ev(`window.__writes[2].at`)) - t1 < 500);
  await viaMenu();
  check('다시 열면 마지막 계산', (await ev(`document.querySelector('${field('motion.stroke_mm')}').value`)) === '800');
  await c.cdp('Page.reload');
  await c.until('다시 시작', `!!window.padLm && !!document.getElementById('lm-open') && !document.getElementById('lm-open').hidden`);
  await viaMenu();
  check('앱을 다시 켜도 마지막 계산', (await ev(`document.querySelector('${field('motion.stroke_mm')}').value`)) === '800');
  check('열기만 해서는 안 씀', (await sleep(1200), await writes()) === 0);

  // 늦은 쓰기: 순서대로, 파일은 하나
  await click('.lm-new');
  await settle(c);
  await ev(`(window.__writeDelay = 1500, window.__writes.length = 0)`);
  await type(field('motion.stroke_mm'), '100');
  await c.until('첫 쓰기 중', `window.__writing === 1`);
  await type(field('motion.stroke_mm'), '200');
  await sleep(1000);
  check('쓰는 중에는 다음 쓰기를 미룸', (await writes()) === 1);
  await c.until('둘째 쓰기', `window.__writes.length === 2 && window.__writing === 0`);
  check('쓰기는 한 번에 하나, 둘째는 첫 id', (await ev(`window.__maxWriting`)) === 1 && (await ev(`window.__writes[1].id !== null`)) && Object.keys(await files()).length === 2);
  await ev(`(window.__writeDelay = 0)`);

  // 이름·요약·목록, 읽을 수 없는 파일
  await openState(c, BASE);
  await ev(`(window.__writes.length = 0)`);
  await type('.lm-title-in', '갠트리 X축');
  await saved();
  const base = await ev(`window.__writes.at(-1)`);
  check('이름과 요약이 파일에', base.name === '갠트리 X축' && base.data.summary.model === 'SHS 15V' && base.data.summary.order !== '', JSON.stringify(base.data.summary));
  await ev(`(window.__broken = [{ id: 'bad', name: '깨진 것.json', error: 'JSON 이 아닙니다' }], true)`);
  await click('.lm-openlist');
  await c.until('목록', `!!document.querySelector('.lm-file-table')`);
  check('목록: 읽을 수 없는 파일은 지우기만', await ev(`(() => { const r = document.querySelector('tr[data-id="bad"]'); return r.textContent.includes('읽을 수 없음') && !r.querySelector('.lm-file-open') && !!r.querySelector('.lm-file-del'); })()`));
  check('목록: 이름·형번', (await text(c, `tr[data-id="${base.id}"] td`)).startsWith('갠트리 X축열림|SHS 15V|'));
  check('목록에서는 계산 칸이 숨음', await ev(`getComputedStyle(document.querySelector('.lm-host')).display === 'none'`));
  await shot(c, '1366x768-dark-file-list');
  check('목록 넘침 없음', (await overflow(c)).length === 0, JSON.stringify(await overflow(c)));
  await click('.lm-back');

  // 복사 → 원본 그대로
  const original = JSON.stringify((await files())[base.id]);
  await click('.lm-copy');
  await c.until('사본', `document.querySelector('.lm-title-in').value === '갠트리 X축 사본' && window.__writing === 0 && window.__writes.at(-1).name === '갠트리 X축 사본'`);
  await settle(c);
  const copyId = await ev(`Object.entries(window.__files).find(([, f]) => f.name === '갠트리 X축 사본')[0]`);
  check('사본은 새 파일', copyId !== base.id && (await ev(`window.__writes.at(-1).id`)) === null);
  await click('.lm-points [data-point="mass:0"]');
  await type(field('masses[0].mass_kg'), '400');
  await settle(c);
  await saved();
  check('사본을 고쳐도 원본은 그대로', JSON.stringify((await files())[base.id]) === original && (await files())[copyId].data.input.masses[0].mass_kg === 400);

  // 비교: 값이 각 건의 단독 계산과 같음
  const alone = async (id) => {
    const input = (await files())[id].data.input;
    const out = await (await fetch(`http://127.0.0.1:${server.address().port}/calc`, { method: 'POST', body: JSON.stringify({ input }) })).json();
    return out;
  };
  const [mine, other] = [await alone(copyId), await alone(base.id)];
  await ev(`(window.__files['${base.id}'].data.summary = { model: '낡은 요약', verdict: '', order: '낡은 주문' }, true)`);
  await click('.lm-compare');
  await c.until('고르기', `!!document.querySelector('.lm-cmp-pick')`);
  await ev(`(() => { const p = document.querySelector('.lm-cmp-pick'); p.value = '${base.id}'; p.dispatchEvent(new Event('change')); return true; })()`);
  await c.until('비교 표', `!!document.querySelector('.lm-cmp-out')`);
  const cells = await ev(`Object.fromEntries([...document.querySelectorAll('.lm-cmp-out tbody tr')].map((r) => [r.children[0].textContent, [r.children[1].textContent, r.children[2].textContent]]))`);
  const F = createRequire(import.meta.url)('../web/lmcalc/files.js');
  const want = F.resultRows(mine, other);
  check('비교 값 = 각 건의 단독 계산', want.every((r) => cells[r.label]?.[0] === r.a && cells[r.label]?.[1] === r.b) && Object.keys(cells).length === want.length, JSON.stringify({ cells, want }));
  check('저장한 요약을 안 믿음', !(await text(c, '.lm-cmp-body')).includes('낡은'));
  const diffs = await ev(`[...document.querySelectorAll('.lm-cmp-in tbody tr')].map((r) => [...r.children].map((e) => e.textContent).join('='))`);
  check('다른 입력만', diffs.length === 1 && diffs[0] === '질량 1 · 무게 (kg)=400=25', JSON.stringify(diffs));
  await shot(c, '1366x768-dark-compare');
  check('비교 넘침 없음', (await overflow(c)).length === 0, JSON.stringify(await overflow(c)));
  await ev(`(document.documentElement.setAttribute('data-theme', 'light'), true)`);
  await shot(c, '1366x768-light-compare');
  await ev(`(document.documentElement.setAttribute('data-theme', 'dark'), true)`);
  // 단독 화면의 결론 카드와도 같음
  await click('.lm-back');
  await settle(c);
  check('결론 카드와 같음', (await text(c, '.lm-v-model')) === cells['형번'][0] && (await text(c, '.lm-v-nums b')).split('|')[0] === cells['정적안전계수'][0]);

  // 지우기: 한 번 더 확인
  await click('.lm-openlist');
  await c.until('목록', `!!document.querySelector('.lm-file-table')`);
  await click(`tr[data-id="${copyId}"] .lm-file-del`);
  await sleep(200);
  check('한 번 눌러서는 안 지움', (await ev(`window.__deleted.length`)) === 0 && (await text(c, `tr[data-id="${copyId}"] .lm-file-del`)) === '정말 지우기');
  await shot(c, '1366x768-dark-file-delete');
  await click(`tr[data-id="${copyId}"] .lm-file-del`);
  await c.until('지움', `window.__deleted.length === 1 && !document.querySelector('tr[data-id="${copyId}"]')`);
  await sleep(1200);
  check('지금 계산을 지우면 되살아나지 않고 새 계산', !(copyId in (await files())) && (await ev(`window.padLm.live().state().masses.length`)) === 0);

  // 목록에서 다른 계산 열기, 마지막 계산 파일이 사라졌을 때
  await click(`tr[data-id="${base.id}"] .lm-file-open`);
  await settle(c);
  check('목록에서 열기', (await text(c, '.lm-v-model')) !== '' && (await ev(`document.querySelector('.lm-title-in').value`)) === '갠트리 X축');
  await click('.lm-close');
  await sleep(100);
  await ev(`(delete window.__files['${base.id}'], true)`);
  await viaMenu();
  check('읽기 실패는 알리고 새 계산', (await text(c, '.lm-msg')).includes('읽지 못했습니다') && (await ev(`window.padLm.live().state().masses.length`)) === 0);
  c.close();
}

{ // 충돌 · 저장 실패 · 문서 단추 · 토막 확인 필요
  const c = await openPage(1366, 768);
  const ev = (s) => c.evaluate(s);
  const click = (sel) => ev(`(document.querySelector('${sel}').click(), true)`);
  const type = (field, value) => ev(`(() => { const e = document.querySelector('.wb-lm [data-field="${field}"]'); e.focus(); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  const status = () => ev(`document.querySelector('.lm-save').dataset.status`);
  const idOf = () => ev(`localStorage.getItem('padLm.last')`);
  const outside = (id, stroke) => ev(`(() => { const f = window.__files['${id}']; f.rev = 'x' + ${stroke}; f.data.input.motion.stroke_mm = ${stroke}; window.__keep(); return true; })()`);
  await openState(c, BASE);
  check('문서가 없으면 문서 단추 없음', await ev(`!document.querySelector('.lm-insert, .lm-update')`));
  const id = await idOf();
  await outside(id, 111);
  await type('motion.stroke_mm', '650');
  await c.until('충돌', `document.querySelector('.lm-save').dataset.status === 'conflict'`);
  check('충돌이면 덮지 않고 묻는다', (await ev(`window.__files['${id}'].data.input.motion.stroke_mm`)) === 111 && await ev(`!document.querySelector('.lm-conflict').hidden`));
  await shot(c, '1366x768-dark-conflict');
  await click('.lm-new');
  await sleep(300);
  check('충돌 중에는 새 계산으로 옮기지 않음', (await idOf()) === id && (await ev(`window.padLm.live().state().motion.stroke_mm`)) === '650');
  await click('.lm-close');
  await sleep(100);
  await openState(c, BASE);
  check('닫았다 열어도 저장 못 한 계산이 그대로', (await status()) === 'conflict' && (await ev(`window.padLm.live().state().motion.stroke_mm`)) === '650');
  check('끝내기 전 flush 는 한 번 거짓', (await ev(`window.padLm.flush()`)) === false && (await ev(`window.padLm.flush()`)) === true);
  await click('.lm-reload');
  await settle(c);
  await c.until('다시 셈한 요약 저장', `document.querySelector('.lm-save').dataset.status === 'saved'`); // 파일의 요약이 그 입력의 답과 다르면 요약만 고쳐 쓴다
  check('다시 읽기', (await ev(`window.padLm.live().state().motion.stroke_mm`)) === '111' && (await status()) === 'saved' && await ev(`document.querySelector('.lm-conflict').hidden`));
  await outside(id, 222);
  await type('motion.stroke_mm', '660');
  await c.until('충돌', `document.querySelector('.lm-save').dataset.status === 'conflict'`);
  await click('.lm-savecopy');
  await c.until('사본 저장', `document.querySelector('.lm-save').dataset.status === 'saved'`);
  const copyId = await idOf();
  check('사본으로 저장 — 원본은 바깥 것 그대로', copyId !== id && (await ev(`window.__files['${id}'].data.input.motion.stroke_mm`)) === 222 && (await ev(`window.__files['${copyId}'].data.input.motion.stroke_mm`)) === 660);

  // 저장 실패
  await ev(`(window.__fail = true)`);
  await type('motion.stroke_mm', '670');
  await c.until('저장 실패', `document.querySelector('.lm-save').dataset.status === 'error'`);
  check('저장 실패를 짧게', (await text(c, '.lm-save')) === '저장 실패: 디스크가 찼습니다');

  // 문서 단추: 넣기 → 이어진 요약이 생겨 갱신 단추
  await ev(`(() => { window.__fail = false; window.__doc = [];
    window.__ctx = { insertToDoc: async (p) => { window.__doc.push(['넣기', p]); return window.__refuse ? { ok: false, error: '넣지 못함(시험)' } : { ok: true, regionId: 'r7' }; }, updateInDoc: async (r, p) => { window.__doc.push([r, p]); return { ok: true }; } };
    window.padLm.open({ document, invoke: window.__TAURI__.core.invoke, ...window.__ctx }); return true; })()`);
  await settle(c);
  await click('.lm-new');
  await settle(c);
  check('이어진 요약이 없으면 갱신 단추 숨음', await ev(`getComputedStyle(document.querySelector('.lm-update')).display === 'none'`));
  await ev(`(window.__refuse = true)`);
  await click('.lm-insert');
  await c.until('넣기', `window.__doc.length === 1 && !!document.querySelector('.lm-msg').textContent`);
  const empty = await ev(`window.__doc[0][1]`);
  check('빈 계산도 넣을 때는 파일이 생김', !!empty.calcId && empty.name === '새 계산' && empty.title === empty.name && !!empty.input.layout && !!empty.result);
  check('거절 글을 보임', (await text(c, '.lm-msg')) === '넣지 못함(시험)');
  await ev(`(window.__refuse = false)`);
  await click('.lm-insert');
  await c.until('넣음', `document.querySelector('.lm-msg').textContent === '문서에 넣었습니다'`);
  check('넣은 뒤 갱신 단추', await ev(`getComputedStyle(document.querySelector('.lm-update')).display !== 'none'`));
  await click('.lm-new');
  await settle(c);
  check('다른 계산에서는 갱신 단추 숨음', await ev(`document.querySelector('.lm-update').hidden`));

  // 영역에서 열기: 그 계산 파일이 이 PC 에 없으면 문서에 담긴 입력으로
  await openState(c, BASE);
  const baseInput = await ev(`window.padLmLogic.toInput(window.padLm.live().state())`);
  await ev(`(window.padLm.open({ document, invoke: window.__TAURI__.core.invoke, ...window.__ctx, linkedRegion: { regionId: 'r9', calcId: 'gone', title: '문서 속 계산', input: ${JSON.stringify(baseInput)} } }), true)`);
  await settle(c);
  check('파일이 없으면 문서의 입력으로', (await ev(`document.querySelector('.lm-title-in').value`)) === '문서 속 계산' && (await text(c, '.lm-v-model')) === 'SHS 15V' && (await text(c, '.lm-msg')).includes('문서에 담긴 입력'));
  await sleep(1200);
  check('열기만 해서는 파일을 안 만듦', await ev(`!Object.values(window.__files).some((f) => f.name === '문서 속 계산')`));
  await click('.lm-update');
  await c.until('갱신', `window.__doc.at(-1)[0] === 'r9'`);
  const [region, payload] = await ev(`window.__doc.at(-1)`);
  check('요약 갱신 payload', region === 'r9' && Object.keys(payload).join() === 'calcId,name,title,input,result,docId,linkCalcId' && payload.linkCalcId === 'gone' && payload.result.focus.model === 'SHS 15V' && payload.input.motion.stroke_mm === 600, JSON.stringify(Object.keys(payload)));
  await c.until('끝 알림', `document.querySelector('.lm-msg').textContent === '문서의 요약을 갱신했습니다'`);
  await shot(c, '1366x768-dark-doc-buttons');
  check('머리 줄 넘침 없음', (await overflow(c)).length === 0 && await ev(`document.querySelector('.wb-lm .wb-head').getBoundingClientRect().height < 60`));

  await ev(`(window.__unsure = true)`);
  await openState(c, BASE);
  check('한 토막 확인 필요', await ev(`document.querySelector('.lm-table tbody tr td:nth-child(5)').textContent === '확인 필요'`));
  c.close();
}

console.log(`lmcalc_screen: 통과 ${passes} · 실패 ${fails}`);
server.close();
process.exit(fails ? 1 : 0);
