// LM 계산 요약 영역·A4 계산서 화면 시험·캡처(R0762): 실제 web/(index.html·app.js·print.html)을 창 없는 크롬에 띄운다. 패드 명령은 가짜(__TAURI__), 계산 답은 창구 응답 파일.
// 실행: LM_FIXTURES=<*.input.json·*.output.json 폴더> node crates/pad-app/tests/lmcalc_doc_screen.mjs   (폴더나 크롬이 없으면 건너뜀)
// 환경: CHROME_PATH · LM_SHOTS=<캡처·PDF 폴더>(없으면 찍지 않고 단언만). PDF 는 WebView2 PrintToPdf 가 아니라 같은 Chromium 의 printToPDF 다(여백 15 mm — print.rs 와 같게).
// LM_BRIDGE·LM_PACK 을 주면 응답 파일의 입력만 쓰고 답·도구 목록은 실제 팩에서 받는다(common/lm_bridge.mjs).
import { createServer } from 'node:http';
import { readFile, writeFile, mkdir, mkdtemp } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge } from './common/lm_bridge.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = join(HERE, '..', 'web');
const FIX = process.env.LM_FIXTURES;
const CHROME = process.env.CHROME_PATH ?? `${process.env.HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const OUT = process.env.LM_SHOTS ?? null;
if (!FIX || !existsSync(FIX) || !existsSync(CHROME)) {
  console.log('건너뜀: LM_FIXTURES(창구 응답 폴더)·크롬이 있어야 한다');
  process.exit(0);
}
if (OUT) await mkdir(OUT, { recursive: true });
const bridge = process.env.LM_BRIDGE ? await startBridge(process.env.LM_BRIDGE, process.env.LM_PACK) : null;
const TOOLS = bridge?.tools ?? [{ id: 'lm_calc', title: 'LM 가이드 계산기', maker: 'LMCALC', status: '검증 중', inputs: [] }];
const load = async (name) => {
  const input = JSON.parse(await readFile(join(FIX, `${name}.input.json`), 'utf8'));
  return { input, result: bridge ? await bridge.calc(input) : JSON.parse(await readFile(join(FIX, `${name}.output.json`), 'utf8')) };
};
const CASES = { ref: await load('1_reference_grade_open'), set: await load('2_reference_grade_set'), fail: await load('4_fail_short_rail'), three: await load('5_vertical_force_three_series') };

const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.svg': 'image/svg+xml' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p.includes('..')) return void res.writeHead(400).end();
  if (p === '/favicon.ico') return void res.writeHead(204).end();
  if (p === '/calc') {
    let body = '';
    for await (const c of req) body += c;
    return void res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(await bridge.calc(JSON.parse(body).input)));
  }
  const file = p === '/' ? 'index.html' : p;
  try {
    const body = await readFile(join(WEB, file));
    res.writeHead(200, { 'content-type': MIME[extname(file)] ?? 'application/octet-stream' }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const BASE_URL = `http://127.0.0.1:${server.address().port}`;

const profile = await mkdtemp(join(tmpdir(), 'lmdoc-chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);
process.on('exit', () => chrome.kill());
let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };

async function page(source, url, w = 1200, h = 900) {
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source });
  await c.cdp('Page.navigate', { url });
  return c;
}
const errors = (c) => c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails.exception?.description).join('\n').slice(0, 1500);

// ---- 화면: 문서 위의 카드 · 계산기에서 문서에 넣기/갱신 · 카드에서 다시 열기 ----
// 패드 명령 대역: 문서를 열어 주고 doc_apply(insert_region·kind)만 흉내 낸다(실제 적용·되돌리기는 Rust 시험 lmcalc_roundtrip).
// __delay(ms) 늦은 답 · __reply 답 바꾸기 · __failWrite 저장 실패 · __failRead 읽기 실패 · __failCalc 계산 실패 · __cmds 부른 명령.
// 계산 파일의 rev 는 Rust(lmcalc.rs)처럼 이름·input·draft 가 바뀔 때만 바뀐다. 판 문서는 add_card·board_patch·doc_undo(직전 영역·판으로)도 흉내 낸다.
const SHIM = (summary, result, more = []) => `(() => {
  const docs = ${JSON.stringify([summary, ...more])};
  window.__D = Object.fromEntries(docs.map((d) => [d.id, d])); window.__applied = []; window.__to = []; window.__cmds = []; window.__seq = 1; window.__delay = 0; window.__reply = null; window.__failWrite = null; window.__failRead = null; window.__failCalc = null; window.__undo = [];
  window.__pending = docs.map((d) => ({ opened: d }));
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const view = (id, kind, spec) => ({ section: 's1', id, kind, source: '', show_steps: false, hide_keywords: false, latex: null, spec });
  const invoke = async (raw, args) => {
    const cmd = raw.replace('plugin:pad|', '');
    if (cmd === 'selector_tools') return ${JSON.stringify(TOOLS)};
    window.__cmds.push(cmd);
    if (cmd === 'selector_preview') {
      if (args.input.choices) return { input: args.input, result: { series: ['SHS', 'HSR', 'SSR'], machines: [], materials: [] } };
      if (window.__failCalc) throw new Error(window.__failCalc);
      const reply = window.__reply;
      if (window.__delay) await wait(window.__delay);
      return { input: args.input, result: reply ?? (${!!bridge} ? await (await fetch('/calc', { method: 'POST', body: JSON.stringify({ input: args.input }) })).json() : ${JSON.stringify(result)}) };
    }
    if (cmd === 'doc_summary') return JSON.parse(JSON.stringify(window.__D[args.id]));
    if (cmd === 'pack_list') return [{ name: 'LMPACK', title: 'LM', version: '0.0-test', tools: ['lm_calc'], state: 'ok' }];
    if (cmd === 'doc_take_pending') return window.__pending.splice(0);
    window.__files ||= {}; window.__n ||= 0;
    if (cmd === 'lmcalc_list') return Object.values(window.__files).map((f) => ({ id: f.id, name: f.name, modified_ms: f.modified_ms, ...f.data.summary }));
    if (cmd === 'lmcalc_read') { if (window.__failRead) throw new Error(window.__failRead); if (!window.__files[args.id]) throw new Error('계산 파일이 없습니다'); return JSON.parse(JSON.stringify(window.__files[args.id])); }
    if (cmd === 'lmcalc_write') {
      if (window.__failWrite) throw new Error(window.__failWrite);
      const id = args.id ?? 'lm-n' + (++window.__n);
      const disk = window.__files[id];
      if (args.id && disk?.rev !== args.baseRev) throw new Error(disk ? 'changed: 계산 파일이 다른 곳에서 바뀌었습니다' : 'changed: 계산 파일이 없습니다');
      const content = JSON.stringify([args.name, args.data.input, args.data.draft ?? null]);
      const rev = disk && disk.content === content ? disk.rev : 'r' + (++window.__n);
      window.__files[id] = { id, name: args.name, data: args.data, content, rev, modified_ms: ++window.__n };
      return { id, rev, modified_ms: window.__n };
    }
    const update = (d, changed, canUndo) => ({ id: d.id, seq: ++window.__seq, changed, results: {}, order: d.regions.map((r) => r.id), dirty: true, can_undo: canUndo, can_redo: !canUndo, ...(d.board ? { board: JSON.parse(JSON.stringify(d.board)), board_order: d.board.nodes.map((n) => n.id) } : {}) });
    if (cmd === 'doc_undo') {
      const d = window.__D[args.id], was = JSON.parse(window.__undo.pop());
      d.regions = was.regions; if (d.board) d.board = was.board;
      return update(d, d.regions, window.__undo.length > 0);
    }
    if (cmd === 'doc_apply') {
      const op = args.op; window.__applied.push(op); window.__to.push(args.id);
      const d = window.__D[args.id];
      window.__undo.push(JSON.stringify({ regions: d.regions, board: d.board ?? null }));
      let changed;
      if (op.op === 'insert_region') { const id = 'n' + window.__applied.length; const v = view(id, op.kind, op.spec); d.regions.push(v); changed = [v]; }
      else if (op.op === 'kind') { const v = view(op.region, op.kind, op.spec); d.regions = d.regions.map((r) => (r.id === op.region ? v : r)); changed = [v]; }
      else if (op.op === 'add_card') {
        const { op: _o, kind, regions, ...box } = op;
        changed = regions.map((r, i) => view('n' + window.__applied.length + '_' + i, r.kind, r.spec));
        d.regions.push(...changed);
        d.board.nodes.push({ id: 'c' + window.__applied.length, type: 'card', kind, ...box, regions: changed.map((v) => v.id), view: {} });
      } else if (op.op === 'board_patch') {
        for (const [id, node] of Object.entries(op.nodes ?? {})) d.board.nodes = node ? d.board.nodes.map((n) => (n.id === id ? node : n)) : d.board.nodes.filter((n) => n.id !== id);
        changed = [];
      } else return null;
      return update(d, changed, true);
    }
    return null;
  };
  const nothing = async () => () => {};
  const win = new Proxy({}, { get: (_, k) => (String(k).startsWith('on') ? nothing : async () => false) });
  window.__TAURI__ = { core: { invoke }, event: { listen: nothing }, window: { getCurrentWindow: () => win } };
})();`;
const math = { section: 's1', id: 'm1', kind: 'math', source: 'a := 2 m', show_steps: false, hide_keywords: false, latex: 'a:=2\\,\\mathrm{m}' };
const summaryOf = (regions, extra = {}) => ({ id: 'd1', path: null, title: 'LM 요약 시험', warnings: [], results: {}, dirty: false, can_undo: false, can_redo: false, seq: 1, page: { size: 'A4', orientation: 'portrait', width_mm: 210, height_mm: 297 }, regions, ...extra });

const shot = async (c, name, clipSel) => {
  if (!OUT) return;
  const params = { format: 'png', captureBeyondViewport: true };
  if (clipSel) params.clip = { ...(await c.evaluate(`(() => { const r = document.querySelector(${JSON.stringify(clipSel)}).getBoundingClientRect(); return { x: r.x + scrollX - 8, y: r.y + scrollY - 8, width: r.width + 16, height: r.height + 16 }; })()`)), scale: 1 };
  await writeFile(join(OUT, `${name}.png`), Buffer.from((await c.cdp('Page.captureScreenshot', params)).data, 'base64'));
};

// 문서에 넣을 spec 은 페이지 안의 실제 buildSpec 으로 만든다.
const specs = {};
{
  const c = await page(SHIM(summaryOf([math]), CASES.ref.result), BASE_URL);
  await c.until('앱 시작', `!!window.padLmDoc && !!window.padLm && !!document.querySelector('[data-region], .region')`).catch((e) => { console.log(errors(c)); throw e; });
  for (const [name, { input, result }] of Object.entries(CASES)) {
    specs[name] = await c.evaluate(`window.padLmDoc.buildSpec(${JSON.stringify({ title: `표본 이송축 (${name})`, calcId: 'lm-test-0', input, result, packVersion: 'LMPACK 0.0-test', savedAt: '2026-12-28 09:00' })})`);
    check(`${name}: spec 이 만들어진다`, !!specs[name].spec, specs[name].error);
    specs[name] = specs[name].spec;
    const same = await c.evaluate(`JSON.stringify(window.padLmLogic.toInput(window.padLmFromInput(${JSON.stringify(input)})))`);
    const sort = (v) => JSON.stringify(v, (_, o) => (o && typeof o === 'object' && !Array.isArray(o) ? Object.fromEntries(Object.entries(o).sort()) : o));
    check(`${name}: 문서의 입력으로 다시 연 화면이 같은 입력을 낸다`, sort(JSON.parse(same)) === sort({ ...input, ...(input.selected ? { selected: input.selected } : {}) }), `${same}\n${JSON.stringify(input)}`);
  }
  c.close();
}

const region = (id, spec) => ({ section: 's1', id, kind: 'lmcalc', source: '', show_steps: false, hide_keywords: false, latex: null, spec });
for (const theme of ['dark', 'light']) {
  const c = await page(SHIM(summaryOf([math, region('l1', specs.ref), region('l2', specs.fail), region('l3', specs.three)]), CASES.ref.result), BASE_URL, 1200, 1400);
  await c.until('카드', `document.querySelectorAll('.lmdoc').length === 3`).catch((e) => { console.log(errors(c)); throw e; });
  await c.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}'), true`);
  await sleep(300);
  const over = await c.evaluate(`[...document.querySelectorAll('.lmdoc *')].filter((e) => e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1).map((e) => e.className + ':' + e.textContent.slice(0, 40))`);
  check(`${theme}: 카드 넘침 없음`, over.length === 0, JSON.stringify(over));
  for (const [id, nth] of [['l1', 2], ['l2', 3], ['l3', 4]]) await shot(c, `card-${theme}-${id}`, `#regions > .region:nth-of-type(${nth})`);
  await shot(c, `card-${theme}-document`);
  check(`${theme}: 예외 없음`, errors(c) === '', errors(c));
  c.close();
}

{ // 흐름: 메뉴 → 계산기 → 문서에 넣기 → 갱신 → 카드 눌러 다시 열기
  const c = await page(SHIM(summaryOf([math]), CASES.set.result), BASE_URL, 1366, 900);
  await c.until('앱 시작', `!!window.padLm && !!window.padLmDoc && document.getElementById('lm-open').hidden === false && !!document.querySelector('.region')`).catch((e) => { console.log(errors(c)); throw e; });
  const ev = (s) => c.evaluate(s);
  await ev(`(() => { const open = window.padLm.open; window.padLm = { ...window.padLm, open: (ctx) => { window.__ctx = ctx; return open(ctx); } }; return true; })()`);
  await ev(`(document.getElementById('add-open').click(), document.getElementById('lm-open').click(), true)`);
  await c.until('판 열림', `!!document.querySelector('.wb-lm')`);
  check('처음에는 이어진 영역이 없다', (await ev(`window.__ctx.linkedRegion`)) === null);
  const payload = JSON.stringify({ docId: 'd1', linkCalcId: 'lm-test-0', title: '표본 이송축', calcId: 'lm-test-0', input: CASES.set.input, result: CASES.set.result });
  const made = await ev(`window.__ctx.insertToDoc(${payload})`);
  check('문서에 넣기', made.ok === true && made.regionId === 'n1', JSON.stringify(made));
  const op = await ev(`window.__applied[0]`);
  check('insert_region 한 번', op.op === 'insert_region' && op.kind === 'lmcalc' && op.spec.pack_version === 'LMPACK 0.0-test' && /^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(op.spec.saved_at) && (await ev(`window.__applied.length`)) === 1, JSON.stringify(Object.keys(op)));
  const updated = await ev(`window.__ctx.updateInDoc('n1', ${JSON.stringify({ docId: 'd1', linkCalcId: 'lm-test-0', title: '', calcId: 'lm-test-0', input: CASES.set.input, result: CASES.set.result })})`);
  check('요약 갱신 = kind op, 빈 제목은 옛 제목', updated.ok === true && (await ev(`window.__applied[1].op === 'kind' && window.__applied[1].spec.title`)) === '표본 이송축', JSON.stringify(updated));
  check('없는 영역 갱신은 거절', (await ev(`window.__ctx.updateInDoc('m1', ${payload})`)).ok === false);
  check('형번 없는 답은 넣지 않는다', (await ev(`window.__ctx.insertToDoc({ docId: 'd1', input: {}, result: { errors: [], focus: null } })`)).ok === false && (await ev(`window.__applied.length`)) === 2);
  check('다른 문서에서 누른 넣기는 쓰지 않는다', (await ev(`window.__ctx.insertToDoc({ ...${payload}, docId: 'dx' })`)).ok === false && (await ev(`window.__applied.length`)) === 2);
  check('다른 계산의 요약은 갱신하지 않는다', (await ev(`window.__ctx.updateInDoc('n1', { ...${payload}, linkCalcId: 'lm-other' })`)).ok === false && (await ev(`window.__applied.length`)) === 2);
  await ev(`(document.querySelector('.wb-lm .lm-close').click(), true)`);
  await c.until('판 닫힘', `!document.querySelector('.wb-lm')`);
  await ev(`(window.__ctx = null, document.querySelector('.lmdoc-model').click(), true)`);
  await c.until('카드에서 열림', `!!document.querySelector('.wb-lm') && !!window.__ctx`);
  const link = await ev(`window.__ctx.linkedRegion`);
  check('이어진 영역 정보', link?.regionId === 'n1' && link.calcId === 'lm-test-0' && link.input.layout.rails === 2 && link.summary.model === 'SHS 15V', JSON.stringify(link)?.slice(0, 200));
  check('화면이 그 입력으로 열린다', (await ev(`document.querySelector('.wb-lm [data-field="motion.stroke_mm"]').value`)) === '600' && (await ev(`window.padLm.live().state().selected.model`)) === 'SHS 15V');
  await sleep(300);
  await shot(c, 'reopen-from-card');
  // 카드에서 열기: 계산 파일이 있으면 파일, 내용이 다르면 묻는다. 어느 쪽이든 다른 계산을 잃지 않는다
  const closeLm = async () => { await c.until('답', `window.padLm.live()?.idle() !== false`); await ev(`(document.querySelector('.wb-lm .lm-close').click(), true)`); await c.until('판 닫힘', `!document.querySelector('.wb-lm')`); };
  const fromCard = async (until) => { await ev(`(window.__ctx = null, document.querySelector('.lmdoc-model').click(), true)`); await c.until(until, `!!document.querySelector('.wb-lm ${until}')`); };
  const stroke = () => ev(`document.querySelector('.wb-lm [data-field="motion.stroke_mm"]').value`);
  const updateShown = () => ev(`(() => { const b = document.querySelector('.wb-lm .lm-update'); return !!b && !b.hidden; })()`);
  const seed = (mm) => ev(`(() => { const input = JSON.parse(${JSON.stringify(JSON.stringify(CASES.set.input))}); input.motion.stroke_mm = ${mm}; window.__files['lm-test-0'] = { id: 'lm-test-0', name: '표본 이송축', data: { version: 1, input, summary: { model: 'SHS 15V', verdict: '', order: '' } }, rev: 'seed${mm}', modified_ms: 1 }; return true; })()`);
  await closeLm();
  await seed(600);
  await fromCard('[data-field="motion.stroke_mm"]');
  check('파일이 문서와 같으면 묻지 않고 파일을 연다', (await ev(`!document.querySelector('.lm-choose')`)) && (await stroke()) === '600' && (await updateShown()));
  await closeLm();
  await seed(700);
  await fromCard('.lm-choose');
  await sleep(600);
  await shot(c, 'choose-file-or-doc');
  await ev(`(document.querySelector('.lm-choose-file').click(), true)`);
  await c.until('파일로 열림', `!!document.querySelector('.wb-lm [data-field="motion.stroke_mm"]')`);
  check('다르면 묻고, 계산 파일을 고르면 파일의 입력', (await stroke()) === '700' && (await updateShown()));
  await closeLm();
  await fromCard('.lm-choose');
  await ev(`(document.querySelector('.lm-choose-doc').click(), true)`);
  await c.until('문서 것으로 열림', `!!document.querySelector('.wb-lm [data-field="motion.stroke_mm"]')`);
  check('문서에 든 것은 새 계산으로 — 파일은 그대로', (await stroke()) === '600' && (await updateShown()) && (await ev(`window.__files['lm-test-0'].data.input.motion.stroke_mm`)) === 700 && (await ev(`document.querySelector('.wb-lm .lm-title-in').value`)) === '표본 이송축 (문서)');
  // 다른 계산을 고치던 중에 카드에서 열어도 그 계산은 저장돼 있고, 다른 계산을 열면 연결을 버린다
  await ev(`(document.querySelector('.wb-lm .lm-new').click(), true)`);
  await c.until('새 계산', `document.querySelector('.wb-lm .lm-title-in').value === '새 계산'`);
  check('다른 계산에서는 갱신 단추가 없다', !(await updateShown()));
  await ev(`(() => { const i = document.querySelector('.wb-lm [data-field="motion.stroke_mm"]'); i.value = '123'; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
  await closeLm();
  await ev(`(window.__ctx = null, document.getElementById('add-open').click(), document.getElementById('lm-open').click(), true)`);
  await c.until('메뉴로 다시', `!!document.querySelector('.wb-lm [data-field="motion.stroke_mm"]') && !!window.__ctx`);
  check('메뉴로 열면 마지막 계산이 열리고 갱신 단추가 없다', (await stroke()) === '123' && !(await updateShown()));
  await closeLm();
  await seed(600);
  await fromCard('[data-field="motion.stroke_mm"]');
  check('카드로 열어도 고치던 계산은 남는다', (await stroke()) === '600' && (await ev(`Object.values(window.__files).some((f) => f.name === '새 계산' && f.data.input.motion.stroke_mm === 123)`)));
  await closeLm();
  // 같은 이름의 파일이 있으면 새 계산은 "새 계산 2"
  await fromCard('[data-field="motion.stroke_mm"]');
  await ev(`(document.querySelector('.wb-lm .lm-new').click(), true)`);
  await c.until('새 계산 2', `document.querySelector('.wb-lm .lm-title-in').value === '새 계산 2'`).catch(() => {});
  check('이름이 겹치지 않는다', (await ev(`document.querySelector('.wb-lm .lm-title-in').value`)) === '새 계산 2');
  await closeLm();
  check('흐름: 예외 없음', errors(c) === '', errors(c));
  c.close();
}

// ---- 검토 1차 결함(2026-12-28): 문서 바뀜 · 충돌 · 되돌리기 · 경고 · 늦은 답 · 새로고침 · 목록 · 엔진 오류 답 · 도구 목록 ----
const other = { ...summaryOf([math, region('l1', { ...specs.fail, calc_id: 'lm-other', title: '다른 문서의 계산' })]), id: 'd2', title: '문서 B' };
const mine = summaryOf([math, region('l1', specs.set)]);
const open = async (summary, more = []) => {
  const c = await page(SHIM(summary, CASES.set.result, more), BASE_URL, 1366, 900);
  await c.until('앱 시작', `!!window.padLm && !!window.padLmDoc && document.getElementById('lm-open').hidden === false`).catch((e) => { console.log(errors(c)); throw e; });
  await c.evaluate(`(() => { window.__said = []; const n = window.padNotify; window.padNotify = (t, o) => { window.__said.push(t); return n?.(t, o); }; return true; })()`);
  await sleep(200);
  const ev = (s) => c.evaluate(s);
  const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return false; e.click(); return true; })()`);
  const settle = () => c.until('답', `window.padLm.live()?.idle() === true`).then(() => sleep(100));
  const value = (field) => ev(`document.querySelector('.wb-lm [data-field="${field}"]').value`);
  // 칸에 넣고 확정(change)·떠나기까지
  const enter = (field, v) => ev(`(() => { const i = document.querySelector('.wb-lm [data-field="${field}"]'); i.focus(); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); i.blur(); return true; })()`);
  const press = async (k, code, vk, mods = 2, commands = []) => {
    await c.cdp('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code, modifiers: mods, windowsVirtualKeyCode: vk, commands });
    await c.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code, modifiers: mods, windowsVirtualKeyCode: vk });
    await sleep(60);
  };
  const undo = () => press('z', 'KeyZ', 90);
  const redo = () => press('y', 'KeyY', 89);
  const menu = async () => { await ev(`(document.getElementById('add-open').click(), document.getElementById('lm-open').click(), true)`); await c.until('판', `!!document.querySelector('.wb-lm [data-field="motion.stroke_mm"]')`); await settle(); };
  const card = async () => { await ev(`(document.querySelector('.lmdoc-model').click(), true)`); await c.until('판', `!!document.querySelector('.wb-lm [data-field="motion.stroke_mm"]')`); await settle(); };
  const otherTab = () => ev(`(() => { const t = [...document.querySelectorAll('[role=tab]')].find((t) => t.getAttribute('aria-selected') !== 'true'); if (!t) return false; t.click(); return true; })()`);
  const writes = () => ev(`window.__applied.length`);
  // 마지막 계산으로 완성 형번이 나오는 표본을 심는다(실제 팩은 빈 계산에 형번을 주지 않는다)
  const seed = () => ev(`(window.__files = { 'lm-test-0': { id: 'lm-test-0', name: '표본 이송축', data: { version: 1, input: ${JSON.stringify(CASES.set.input)}, summary: {} }, rev: 'a', modified_ms: 1 } }, localStorage.setItem('padLm.last', 'lm-test-0'), true)`);
  return Object.assign(c, { ev, click, settle, value, enter, press, undo, redo, menu, card, otherTab, writes, seed });
};

for (const [name, button, start] of [['넣기', '.wb-lm .lm-insert', 'menu'], ['갱신', '.wb-lm .lm-update', 'card']]) {
  const c = await open(mine, [other]);
  // 대기 중 문서가 바뀐다
  const tab = await c.ev(`[...document.querySelectorAll('[role=tab]')].findIndex((t) => t.getAttribute('aria-selected') === 'true')`);
  if (!(await c.ev(`!!document.querySelector('.lmdoc-title')?.textContent.includes('set')`))) await c.otherTab();
  await sleep(300);
  await c.seed();
  await c[start]();
  await c.ev(`(window.__delay = 900, true)`);
  await c.click(button);
  await sleep(150);
  check(`${name}: 탭이 바뀐다`, await c.otherTab(), String(tab));
  await sleep(2500);
  check(`${name}: 답을 기다리는 사이 문서가 바뀌면 쓰지 않는다`, (await c.writes()) === 0, JSON.stringify(await c.ev(`window.__to`)));
  check(`${name}: 쓰지 않았다고 알린다`, await c.ev(`window.__said.some((t) => t.includes('문서가 바뀌어'))`), JSON.stringify(await c.ev(`window.__said`)));
  c.close();
}

for (const [name, button, start] of [['넣기', '.wb-lm .lm-insert', 'menu'], ['갱신', '.wb-lm .lm-update', 'card']]) {
  const c = await open(mine);
  await c.seed();
  await c[start]();
  await sleep(1200); // 열며 요약을 고쳐 쓴 뒤
  await c.ev(`(window.__files['lm-test-0'].rev = '다른 창', true)`);
  await c.click(button);
  await sleep(700);
  check(`${name}: 다른 창이 고친 계산은 넣지 않는다`, (await c.writes()) === 0, JSON.stringify(await c.ev(`window.__applied.map((o) => o.op)`)));
  check(`${name}: 충돌 물음을 띄운다`, await c.ev(`!document.querySelector('.lm-conflict').hidden && !!document.querySelector('.lm-reload') && !!document.querySelector('.lm-savecopy')`));
  c.close();
}

{ // 되돌리기: 계산기 안에서만, 끌기 한 번 = 한 단계
  const c = await open(mine);
  await c.menu();
  const docCalls = () => c.ev(`window.__cmds.filter((x) => x === 'doc_undo' || x === 'doc_redo').length`);
  await c.enter('motion.stroke_mm', '600');
  await c.enter('motion.speed_m_s', '1');
  await c.undo();
  check('Ctrl+Z: 마지막에 넣은 칸을 되돌린다', (await c.value('motion.speed_m_s')) === '' && (await c.value('motion.stroke_mm')) === '600');
  await c.undo();
  check('Ctrl+Z: 한 번 더', (await c.value('motion.stroke_mm')) === '');
  await c.redo();
  await c.press('Z', 'KeyZ', 90, 10); // Ctrl+Shift+Z
  check('Ctrl+Y·Ctrl+Shift+Z: 다시 실행', (await c.value('motion.stroke_mm')) === '600' && (await c.value('motion.speed_m_s')) === '1');
  check('뒤 문서의 되돌리기를 부르지 않는다', (await docCalls()) === 0);
  await c.settle();
  check('되돌린 입력을 저장한다', await c.ev(`new Promise((ok) => setTimeout(() => ok(Object.values(window.__files).some((f) => f.data.input.motion?.speed_m_s === 1)), 1200))`));
  // 끌기 = 한 단계
  await c.click('.wb-lm .lm-add');
  await c.settle();
  const x = () => c.ev(`window.padLm.live().state().masses[0]?.x_mm`);
  const before = await x();
  const at = await c.ev(`(() => { const r = document.querySelector('.lm-view-top .lm-pt-mass .lm-hit').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  await c.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x: at[0], y: at[1], button: 'left', clickCount: 1 });
  for (let i = 1; i < 9; i += 1) await c.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at[0] + i * 6, y: at[1], button: 'left', buttons: 1 });
  await c.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: at[0] + 48, y: at[1], button: 'left', clickCount: 1 });
  await c.settle();
  const moved = await x();
  await c.undo();
  check('끌기 한 번 = 한 단계', moved !== before && (await x()) === before && (await c.ev(`window.padLm.live().state().masses.length`)) === 1, `${before} → ${moved} → ${await x()}`);
  await c.undo();
  check('질량 더하기도 한 단계', (await c.ev(`window.padLm.live().state().masses.length`)) === 0 && (await c.ev(`!document.querySelector('.wb-lm [data-field="masses[0].x_mm"]')`)));
  // 치던 글은 칸이 먼저 되돌린다
  await c.ev(`(() => { const i = document.querySelector('.wb-lm [data-field="motion.stroke_mm"]'); i.focus(); i.select(); window.__prevented = []; window.addEventListener('keydown', (e) => window.__prevented.push(e.defaultPrevented)); return true; })()`);
  await c.cdp('Input.insertText', { text: '12' });
  await c.press('z', 'KeyZ', 90, 2, ['Undo']);
  check('치던 글은 칸이 되돌린다', (await c.value('motion.stroke_mm')) === '600' && (await c.value('motion.speed_m_s')) === '1' && (await c.ev(`window.__prevented.at(-1) === false`)), `${await c.value('motion.stroke_mm')} ${await c.ev('JSON.stringify(window.__prevented)')}`);
  check('칸 되돌리기도 뒤 문서를 건드리지 않는다', (await docCalls()) === 0);
  await c.ev(`(document.activeElement.blur(), true)`);
  // 100단계
  for (let i = 0; i < 105; i += 1) await c.ev(`(document.querySelector('.wb-lm [data-field="posture.kind"] [data-v="${i % 2 ? 'wall' : 'vertical'}"]').click(), true)`);
  await c.settle();
  let steps = 0;
  const snap = () => c.ev(`JSON.stringify(window.padLm.live().state())`);
  for (let prev = await snap(); steps < 120; steps += 1) { await c.ev(`(document.activeElement?.blur(), true)`); await c.undo(); const now = await snap(); if (now === prev) break; prev = now; }
  check('되돌리기는 100단계', steps === 100, String(steps));
  // 목록을 보는 중에는 아무것도 되돌리지 않는다
  await c.click('.wb-lm .lm-openlist');
  await sleep(400);
  const held = await snap();
  await c.redo();
  check('목록 화면에서는 계산도 문서도 안 바뀐다', (await snap()) === held && (await docCalls()) === 0);
  await c.click('.wb-lm .lm-back');
  // 계산을 바꿔 열면 비운다
  await c.click('.wb-lm .lm-new');
  await c.until('새 계산', `document.querySelector('.wb-lm [data-field="motion.stroke_mm"]').value === ''`);
  await c.undo();
  check('계산을 바꿔 열면 되돌리기 기록이 빈다', (await c.value('motion.stroke_mm')) === '' && (await docCalls()) === 0);
  check('되돌리기: 예외 없음', errors(c) === '', errors(c));
  c.close();
}

{ // 늦은 답: 결과 칸을 흐리게 하고 '완성' 을 내린다. 빨리 오면 깜빡이지 않는다
  const c = await open(mine);
  await c.seed();
  await c.menu();
  const look = () => c.ev(`(() => { const o = document.querySelector('.lm-col-out'); const pill = o.querySelector('.lm-v-order .lm-pill.ok'); return { opacity: Number(getComputedStyle(o).opacity), pill: !!pill && getComputedStyle(pill).visibility !== 'hidden' }; })()`);
  check('답이 있으면 또렷하고 완성 표시', JSON.stringify(await look()) === JSON.stringify({ opacity: 1, pill: true }), JSON.stringify(await look()));
  await c.ev(`(window.__dimmed = false, new MutationObserver(() => { if (document.querySelector('.lm-col-out').classList.contains('stale')) window.__dimmed = true; }).observe(document.querySelector('.lm-col-out'), { attributes: true }), window.__delay = 20, true)`);
  await c.enter('motion.stroke_mm', '610');
  await c.settle();
  check('0.15초 안에 온 답은 깜빡이지 않는다', (await c.ev(`window.__dimmed`)) === false);
  await c.ev(`(window.__delay = 1500, true)`);
  await c.enter('motion.stroke_mm', '620');
  await sleep(600);
  const waiting = await look();
  check('기다리는 중에는 흐리고 완성 표시가 없다', waiting.opacity < 1 && !waiting.pill, JSON.stringify(waiting));
  await c.settle();
  check('답이 오면 돌아온다', JSON.stringify(await look()) === JSON.stringify({ opacity: 1, pill: true }), JSON.stringify(await look()));
  c.close();
}

{ // 저장 경고 다시 켜기 · 새로고침 때 쓰기
  const c = await open(mine);
  await c.menu();
  const flush = () => c.ev(`window.padLm.flush()`);
  await c.ev(`(window.__failWrite = '디스크가 찼습니다', true)`);
  await c.enter('motion.stroke_mm', '600');
  check('저장 못 하면 끝내기를 한 번 멈춘다', (await flush()) === false && (await flush()) === true);
  await c.ev(`(window.__failWrite = null, true)`);
  await c.enter('motion.stroke_mm', '610');
  await c.until('저장됨', `document.querySelector('.lm-save').dataset.status === 'saved'`);
  await c.ev(`(window.__failWrite = '잠김', true)`);
  await c.enter('motion.stroke_mm', '620');
  check('저장에 성공한 뒤의 실패는 다시 멈춘다', (await flush()) === false);
  await c.ev(`(window.__failWrite = null, true)`);
  await flush();
  const stored = () => c.ev(`Object.values(window.__files)[0].data.input.motion.stroke_mm`);
  await c.enter('motion.stroke_mm', '630');
  await c.ev(`(window.dispatchEvent(new Event('pagehide')), true)`);
  await sleep(50);
  check('새로고침(pagehide) 때 미저장분을 쓴다', (await stored()) === 630, String(await stored()));
  await c.enter('motion.stroke_mm', '640');
  await c.ev(`(Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' }), document.dispatchEvent(new Event('visibilitychange')), true)`);
  await sleep(50);
  check('화면이 숨을 때(visibilitychange)도 쓴다', (await stored()) === 640, String(await stored()));
  c.close();
}

{ // 목록의 미완성 표시 · 계산 자체가 실패한 답({ok:false})
  const c = await open(mine);
  await c.ev(`(window.__files = { 'lm-a': { id: 'lm-a', name: '덜 정한 것', data: { version: 1, input: {}, summary: { model: 'SHS 15V', verdict: '', order: 'SHS15 V', complete: false } }, rev: 'a', modified_ms: 2 }, 'lm-b': { id: 'lm-b', name: '다 정한 것', data: { version: 1, input: {}, summary: { model: 'SHS 15V', verdict: '', order: 'SHS15 V2', complete: true } }, rev: 'b', modified_ms: 1 } }, true)`);
  await c.menu();
  await c.click('.wb-lm .lm-openlist');
  await sleep(400);
  const cell = (id) => c.ev(`document.querySelector('.lm-file-table tr[data-id="${id}"] .lm-code-s').textContent`);
  check('목록: 주문 형번에 미완성 표시', (await cell('lm-a')).includes('미완성') && !(await cell('lm-b')).includes('미완성'), `${await cell('lm-a')} / ${await cell('lm-b')}`);
  await c.click('.wb-lm .lm-back');
  await c.enter('motion.stroke_mm', '600');
  await c.settle();
  check('실패 전에는 결과가 있다', await c.ev(`!!document.querySelector('.lm-verdict') && !!document.querySelector('.lm-cands')`));
  await c.ev(`(window.__reply = { ok: false, error: { code: 'pack_fuel_limit', message: '연료 상한을 넘었습니다' }, tool: 'lm_calc' }, true)`);
  await c.enter('motion.stroke_mm', '610');
  await c.settle();
  const out = await c.ev(`document.querySelector('.lm-col-out').textContent`);
  check('계산 실패: 옛 결과를 두지 않고 글을 보인다', out.includes('연료 상한을 넘었습니다') && (await c.ev(`!document.querySelector('.lm-verdict') && !document.querySelector('.lm-cands') && !document.querySelector('.lm-v-order')`)), out.slice(0, 200));
  await c.click('.wb-lm .lm-insert');
  await sleep(700);
  check('계산 실패: 문서에 넣지 않고 까닭을 말한다', (await c.writes()) === 0 && (await c.ev(`document.querySelector('.lm-msg').textContent.includes('연료 상한')`)), await c.ev(`document.querySelector('.lm-msg').textContent`));
  await sleep(1200);
  check('계산 실패: 저장한 요약은 비운다', await c.ev(`Object.values(window.__files).some((f) => f.data.input.motion?.stroke_mm === 610 && f.data.summary.model === '' && f.data.summary.order === '' && f.data.summary.complete === false)`), await c.ev(`JSON.stringify(Object.values(window.__files).map((f) => f.data.summary))`));
  check('계산 실패: 예외 없음', errors(c) === '', errors(c));
  c.close();
}

{ // 판 라이브러리에서 고르면 빈 영역을 넣지 않고 계산기를 연다
  const c = await open({ ...summaryOf([]), id: 'b1', title: '판', board: { v: 1, nodes: [], edges: [] }, board_order: [] });
  await c.until('라이브러리', `[...document.querySelectorAll('.bd-item')].some((b) => b.textContent.includes('LM 가이드'))`);
  await c.ev(`([...document.querySelectorAll('.bd-item')].find((b) => b.textContent.includes('LM 가이드')).dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), true)`);
  await sleep(700);
  check('라이브러리의 LM 도구는 계산기를 연다', await c.ev(`!!document.querySelector('.wb-lm')`));
  check('빈 영역을 넣지 않는다', (await c.writes()) === 0, JSON.stringify(await c.ev(`window.__applied`)));
  c.close();
}

// ---- 검토 2차: 요약만 고쳐 쓰기 실패 · 읽기 실패 · 없어진 파일 · 복사의 요약 · 끝내기 경고 ----
{
  const c = await open(mine);
  const said = () => c.ev(`document.querySelector('.wb-lm .lm-msg')?.textContent ?? ''`);
  const status = () => c.ev(`document.querySelector('.wb-lm .lm-save').dataset.status`);
  const bar = () => c.ev(`(() => { const b = document.querySelector('.wb-lm .lm-conflict'); return b.hidden ? '' : [b.querySelector('span').textContent, ...[...b.querySelectorAll('button')].filter((x) => x.offsetParent !== null).map((x) => x.textContent)].join(' | '); })()`);
  const added = () => c.ev(`window.__applied.length`);
  const insert = async () => { await c.click('.wb-lm .lm-insert'); await c.until('답', `window.padLm.live()?.idle() === true`); await sleep(150); };
  await c.seed();
  await c.ev(`(window.__failWrite = '쓸 수 없는 폴더', true)`);
  await c.menu();
  await sleep(1000);
  check('열고 요약을 못 고쳐 써도 저장 실패로 치지 않는다', (await status()) === 'saved' && (await bar()) === '', `${await status()} ${await bar()}`);
  await insert();
  check('요약만 못 쓴 채로도 문서에 넣고 끝낼 수 있다', (await added()) === 1 && (await c.ev(`window.padLm.flush()`)) === true, await said());
  await c.ev(`(window.__failWrite = null, window.__failRead = '파일이 잠겨 있습니다', true)`);
  await insert();
  check('파일을 못 읽으면 까닭을 말하고 충돌로 바꾸지 않는다', (await added()) === 1 && (await bar()) === '' && (await said()).includes('읽지 못해') && (await said()).includes('파일이 잠겨 있습니다'), `${await bar()} / ${await said()}`);
  await c.ev(`(window.__failRead = null, true)`);
  await insert();
  check('다시 누르면 된다', (await added()) === 2, await said());
  await c.ev(`(delete window.__files['lm-test-0'], true)`);
  await insert();
  check('파일이 없으면 그렇게 말하고 새로 저장을 낸다', (await added()) === 2 && (await bar()) === '계산 파일이 없습니다. 지금 내용을 새 파일로 저장할 수 있습니다. | 새로 저장', await bar());
  await shot(c, 'file-gone');
  await c.click('.wb-lm .lm-savecopy');
  await c.until('새로 저장', `window.padLm.live()?.idle() === true && document.querySelector('.wb-lm .lm-conflict').hidden`);
  check('새로 저장: 같은 이름의 새 파일', await c.ev(`(() => { const f = Object.values(window.__files); return f.length === 1 && f[0].name === '표본 이송축'; })()`), JSON.stringify(await c.ev(`Object.values(window.__files).map((f) => f.name)`)));
  // 복사: 계산이 실패한 입력의 복사본은 앞 입력의 요약을 달지 않는다
  await c.ev(`(window.__failCalc = '엔진 오류', true)`);
  await c.enter('motion.stroke_mm', '321');
  await sleep(300);
  await c.click('.wb-lm .lm-copy');
  await c.until('복사', `Object.keys(window.__files).length === 2`);
  await sleep(200);
  const copied = await c.ev(`Object.values(window.__files).find((f) => f.name.endsWith('사본')).data`);
  check('복사본 요약은 그 입력의 답일 때만', copied.input.motion.stroke_mm === 321 && copied.summary.model === '', JSON.stringify(copied.summary));
  // 끝내기 경고 뒤 더 고치면 다시 멈춘다
  await c.ev(`(window.__failCalc = null, window.__failWrite = '디스크가 찼습니다', true)`);
  await c.enter('motion.stroke_mm', '400');
  const quit = () => c.ev(`window.padLm.flush()`);
  const first = [await quit(), await quit()];
  await c.enter('motion.stroke_mm', '401');
  const second = [await quit(), await quit()];
  check('끝내기 경고: 그대로면 끝내고, 더 고치면 다시 멈춘다', JSON.stringify([first, second]) === '[[false,true],[false,true]]', JSON.stringify([first, second]));
  check('검토 2차: 예외 없음', errors(c) === '', errors(c));
  c.close();
}

// ---- 판(새 문서의 기본): LM 요약 카드의 머리·크기 · 목록에서 열기(두 번 누르기·끌기) · 넣기·갱신·다시 열기·되돌리기·크기 바꾸기 ----
const node = (i, x, y) => ({ id: `c${i}`, type: 'card', kind: 'region', x, y, width: 420, height: 440, regions: [`l${i}`], view: {} });
const boardOf = (list) => summaryOf(list.map((spec, i) => region(`l${i}`, spec)), { board: { v: 1, nodes: list.map((_, i) => node(i, i * 440, 0)), edges: [] }, board_order: list.map((_, i) => `c${i}`) });
const cardsNow = (c) => c.evaluate(`[...document.querySelectorAll('.bd-card')].map((e) => { const b = e.querySelector('.bd-body'), shown = (s) => { const x = e.querySelector(s); return !!x && x.offsetParent !== null; }; return { id: e.dataset.card, tag: e.querySelector('.bd-tag').textContent, title: e.querySelector('.bd-title').textContent, w: e.offsetWidth, h: e.offsetHeight, scroll: b.scrollHeight - b.clientHeight, wide: b.scrollWidth - b.clientWidth, ownHead: shown('.lmdoc-head .chip') || shown('.lmdoc-title'), open: shown('.lmdoc-open') }; })`);
const fits = (card) => card.tag === 'LM 가이드' && card.w === 420 && card.scroll <= 1 && card.wide <= 1 && !card.ownHead && card.open;
{
  const c = await page(SHIM(boardOf([]), CASES.set.result), BASE_URL, 1366, 900);
  const ev = (s) => c.evaluate(s);
  await c.until('판', `!!window.padLm && !!window.padLmDoc && !!document.querySelector('.bd-view') && [...document.querySelectorAll('.bd-item')].some((b) => b._item.tool === 'lm_calc')`).catch((e) => { console.log(errors(c)); throw e; });
  const centre = (sel) => ev(`(() => { const r = (${sel}).getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  const mouse = (type, at, buttons) => c.cdp('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', buttons, clickCount: 1 });
  const drag = async (from, to) => {
    await mouse('mouseMoved', from, 0);
    await mouse('mousePressed', from, 1);
    for (let i = 1; i <= 8; i += 1) await mouse('mouseMoved', { x: from.x + ((to.x - from.x) * i) / 8, y: from.y + ((to.y - from.y) * i) / 8 }, 1);
    await mouse('mouseReleased', to, 0);
  };
  const lmItem = `[...document.querySelectorAll('.bd-item')].find((b) => b._item.tool === 'lm_calc')`;
  const closeLm = async () => { await c.until('답', `window.padLm.live()?.idle() !== false`); await ev(`(document.querySelector('.wb-lm .lm-close').click(), true)`); await c.until('판 닫힘', `!document.querySelector('.wb-lm')`); };
  // 저장해 둔 계산을 마지막 계산으로 둔다(처음 열 때 읽는다)
  await ev(`(window.__files['lm-b'] = { id: 'lm-b', name: '판 이송축', rev: 'r0', modified_ms: 1, data: ${JSON.stringify({ version: 1, input: CASES.set.input, summary: {} })} }, localStorage.setItem('padLm.last', 'lm-b'), true)`);
  await drag(await centre(lmItem), await centre(`document.querySelector('.bd-view')`));
  await c.until('끌어 놓아 열림', `!!document.querySelector('.wb-lm')`).catch(() => {});
  check('판: 목록 항목을 끌어 놓으면 계산기가 열린다', await ev(`!!document.querySelector('.wb-lm') && !document.querySelector('.bd-ghost')`) && (await ev(`window.__applied.length`)) === 0);
  await closeLm();
  await ev(`(${lmItem}.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), true)`);
  await c.until('두 번 눌러 열림', `!!document.querySelector('.wb-lm')`).catch(() => {});
  check('판: 목록 항목을 두 번 누르면 계산기가 열린다', await ev(`!!document.querySelector('.wb-lm')`));
  await closeLm();
  await ev(`(${lmItem}.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), true)`);
  await c.until('계산', `window.padLm.live()?.idle() === true && document.querySelector('.wb-lm .lm-title-in')?.value === '판 이송축'`);
  await ev(`(document.querySelector('.wb-lm .lm-insert').click(), true)`);
  await c.until('카드', `!!document.querySelector('.bd-card .lmdoc')`);
  await closeLm();
  await sleep(400);
  let [card] = await cardsNow(c);
  check('판에 넣기: LM 가이드 · 계산 이름 · 폭 420 · 스크롤 없음 · 겹친 머리 없음', !!card && card.title === '판 이송축' && fits(card), JSON.stringify(card));
  check('판에 넣기 = add_card 한 번(카드 종류는 파일 형식 그대로)', await ev(`window.__applied.length === 1 && window.__applied[0].op === 'add_card' && window.__applied[0].kind === 'region' && window.__applied[0].regions[0].kind === 'lmcalc'`));
  // 다시 열기 → 이름 고치고 갱신
  await ev(`(document.querySelector('.bd-card .lmdoc-open').click(), true)`);
  await c.until('카드에서 열림', `window.padLm.live()?.idle() === true && document.querySelector('.wb-lm .lm-update')?.hidden === false`);
  check('판: 카드에서 다시 열기', await ev(`document.querySelector('.wb-lm .lm-title-in').value === '판 이송축'`));
  await ev(`(() => { const i = document.querySelector('.wb-lm .lm-title-in'); i.value = '고친 이송축'; i.dispatchEvent(new Event('input', { bubbles: true })); document.querySelector('.wb-lm .lm-update').click(); return true; })()`);
  await c.until('갱신', `window.__applied.length === 2`);
  await closeLm();
  await sleep(400);
  [card] = await cardsNow(c);
  check('판: 갱신하면 카드 제목이 따라가고 스크롤이 없다', card?.title === '고친 이송축' && fits(card), JSON.stringify(card));
  // 하나 더 넣으면 겹치지 않는 자리에
  await ev(`(${lmItem}.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })), true)`);
  await c.until('계산', `window.padLm.live()?.idle() === true`);
  await ev(`(document.querySelector('.wb-lm .lm-insert').click(), true)`);
  await c.until('둘째 카드', `document.querySelectorAll('.bd-card .lmdoc').length === 2`);
  await closeLm();
  await sleep(400);
  const overlap = await ev(`(() => { const [a, b] = [...document.querySelectorAll('.bd-card')].map((e) => e.getBoundingClientRect()); return !(a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top); })()`);
  check('판: 둘째 카드는 첫 카드의 보이는 높이를 피해 놓인다', overlap === false);
  // 되돌리기: 둘째 넣기 → 갱신 → 첫 넣기
  const undo = async (until) => { await ev(`(document.getElementById('undo').click(), true)`); await c.until('되돌리기', until); await sleep(200); };
  await undo(`document.querySelectorAll('.bd-card').length === 1`);
  await undo(`document.querySelector('.bd-card .bd-title').textContent === '판 이송축'`);
  check('판: 갱신 되돌리기', fits((await cardsNow(c))[0]));
  await undo(`document.querySelectorAll('.bd-card').length === 0`);
  check('판: 넣기 되돌리기 한 번에 카드가 사라진다', true);
  check('판: 예외 없음', errors(c) === '', errors(c));
  c.close();
}

for (const theme of ['dark', 'light']) { // 판의 카드 모습: 확정 전 · 확정 후 · 불합격 · 주의·남은 일이 많은 것
  const many = JSON.parse(JSON.stringify(specs.three));
  many.title = '주의가 많은 이송축(긴 이름으로 줄바꿈까지 보는 표본)';
  many.summary.warnings = Array.from({ length: 6 }, (_, i) => `표본 주의 ${i + 1}: 지어낸 긴 글로 카드 높이가 내용을 따라가는지 본다`);
  many.summary.order.pending = Array.from({ length: 5 }, (_, i) => `표본 남은 일 ${i + 1}`);
  const c = await page(SHIM(boardOf([specs.ref, specs.set, specs.fail, many]), CASES.ref.result), BASE_URL, 1920, 1200);
  await c.until('카드 넷', `document.querySelectorAll('.bd-card .lmdoc').length === 4`).catch((e) => { console.log(errors(c)); throw e; });
  await c.evaluate(`document.documentElement.setAttribute('data-theme', '${theme}'), [...document.querySelectorAll('.bd-btn')].find((b) => b.textContent === '맞춰 보기').click(), true`);
  await sleep(500);
  await c.evaluate(`(document.querySelectorAll('.bd-card .lmdoc-warn').forEach((d) => { d.open = true; }), true)`);
  await sleep(400);
  const list = await cardsNow(c);
  check(`${theme}: 판 카드 넷 — 머리·폭·스크롤 없음`, list.length === 4 && list.every(fits), JSON.stringify(list));
  // 보이는 화면만 찍는다(창 밖까지 찍으면 창 크기가 바뀌어 카드가 다시 그려지고 펼친 '주의' 가 접힌다)
  if (OUT) await writeFile(join(OUT, `board-${theme}.png`), Buffer.from((await c.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  if (theme === 'dark') { // 크기를 바꾸면 그 높이로(내용 높이에서 시작)
    const grip = await c.evaluate(`(() => { const r = document.querySelector('.bd-card[data-card="c1"] .bd-grip').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    const mouse = (type, x, y, buttons) => c.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons, clickCount: 1 });
    await mouse('mousePressed', grip.x, grip.y, 1);
    for (let i = 1; i <= 4; i += 1) await mouse('mouseMoved', grip.x, grip.y - 20 * i, 1);
    await mouse('mouseReleased', grip.x, grip.y - 80, 0);
    await c.until('크기 저장', `window.__applied.some((op) => op.op === 'board_patch')`).catch(() => {});
    await sleep(300);
    const saved = await c.evaluate(`window.__D.d1.board.nodes[1]`);
    const now = (await cardsNow(c))[1];
    check('판: 크기를 바꾸면 그 높이로 남고 넘치는 것은 안에서 스크롤', saved.view?.fold?.sized === true && now.h === saved.height && now.h < list[1].h && now.scroll > 0, JSON.stringify({ saved, now }));
  }
  check(`${theme}: 판 예외 없음`, errors(c) === '', errors(c));
  c.close();
}

// ---- 인쇄: A4 계산서 PDF ----
const PRELUDE = (summary) => `(() => { window.__PAD_PRINT__ = ${JSON.stringify(summary)}; window.__TAURI__ = { core: { invoke: async () => null } }; })();`;
const para = (t) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const textRegion = (id, t) => ({ section: 's1', id, kind: 'text', source: '', body: { type: 'doc', content: [para(t)] } });
// 단계·놓인 것이 많은 경우(1레일·떨어진 2블록처럼): 표본 답의 줄을 늘린다
const stress = JSON.parse(JSON.stringify(specs.three));
stress.title = '긴 계산서(줄 늘림 시험)';
stress.report.steps = [0, 1, 2, 3].flatMap((k) => specs.three.report.steps.map((s) => ({ ...s, name: `${s.name} (${k + 1})` })));
stress.input.masses = Array.from({ length: 30 }, (_, i) => ({ name: `놓인 것 ${i + 1}`, mass_kg: 1, x_mm: i, y_mm: 0, z_mm: 50, carried: 'both' }));
stress.input.forces = [];
{
  const c = stress.report.summary.conditions;
  const from = c.findIndex((x) => x.label === '자세') + 1, to = c.findIndex((x) => x.label === '구동 위치');
  c.splice(from, to - from, ...stress.input.masses.map((m) => ({ label: m.name, value: 'x' })));
}
const PDFS = {
  reference: [textRegion('t1', '계산서 앞의 글 영역'), region('l1', specs.ref), textRegion('t2', '계산서 뒤의 글 영역')],
  fail: [region('l1', specs.fail)],
  three: [region('l1', specs.three)],
  stress: [region('l1', stress)],
};
for (const [name, regions] of Object.entries(PDFS)) {
  const c = await page(PRELUDE(summaryOf(regions)), `${BASE_URL}/print.html`, 794, 1123);
  await c.until('인쇄 준비', `document.documentElement.dataset.ready === 'ready'`).catch(async (e) => { console.log(errors(c), await c.evaluate('document.documentElement.dataset.ready')); throw e; });
  check(`${name}: 영역 수`, (await c.evaluate(`document.documentElement.dataset.count`)) === String(regions.length));
  const pdf = Buffer.from((await c.cdp('Page.printToPDF', { paperWidth: 8.2677, paperHeight: 11.6929, marginTop: 0.5906, marginBottom: 0.5906, marginLeft: 0.5906, marginRight: 0.5906, printBackground: true })).data, 'base64');
  const pdfPages = (pdf.toString('latin1').match(/\/Type\s*\/Page(?![a-zA-Z])/g) || []).length;
  const boxes = await c.evaluate(`[...document.querySelectorAll('.ppage')].map((p) => ({ h: p.getBoundingClientRect().height, parts: p.querySelector('.pbody').children.length }))`);
  check(`${name}: PDF 쪽 수 = 나눈 쪽 수(덩어리가 쪽을 넘치지 않는다)`, pdfPages === boxes.length, `pdf ${pdfPages} / 나눔 ${boxes.length}`);
  check(`${name}: 빈 쪽 없음`, boxes.every((b) => b.parts > 0), JSON.stringify(boxes));
  const wide = await c.evaluate(`[...document.querySelectorAll('.lmcalc, .lmcalc *')].filter((e) => e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1).map((e) => e.className + ':' + e.textContent.slice(0, 30))`);
  check(`${name}: 가로로 잘린 것 없음`, wide.length === 0, JSON.stringify(wide.slice(0, 5)));
  console.log(`${name}: ${pdfPages}쪽`);
  if (OUT) await writeFile(join(OUT, `sheet-${name}.pdf`), pdf);
  check(`${name}: 예외 없음`, errors(c) === '', errors(c));
  c.close();
}

console.log(`lmcalc_doc_screen: 통과 ${passes} · 실패 ${fails}`);
server.close();
process.exit(fails ? 1 : 0);
