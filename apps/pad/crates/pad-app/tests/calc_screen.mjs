// 공용 계산 창 화면 시험(R0768): 실제 web/(index.html·app.js)을 창 없는 Edge·크롬에 띄우고 견본 화면(screen-kit/sample)을 실제 격리 틀(sandbox + 앱의 CSP)로 연다.
// 패드 명령은 가짜(__TAURI__) — Rust·wasm 까지 잇는 시험은 따로다. 값은 모두 지어낸 것.
// 실행: CHROME_PATH=<Edge·크롬> [PAD_PYTHON=python3] [CALC_SHOTS=<캡처 폴더>] node crates/pad-app/tests/calc_screen.mjs   (브라우저가 없으면 건너뜀)
import { createServer } from 'node:http';
import { readFile, writeFile, mkdir, mkdtemp } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn, execFileSync } from 'node:child_process';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = join(HERE, '..', 'web'), PAD = join(HERE, '..', '..', '..');
const CHROME = process.env.CHROME_PATH;
const OUT = process.env.CALC_SHOTS ?? null;
if (!CHROME || !existsSync(CHROME)) {
  console.log('건너뜀: CHROME_PATH(Edge·크롬)가 있어야 한다');
  process.exit(0);
}
if (OUT) await mkdir(OUT, { recursive: true });

// 견본 화면을 묶음기 그대로 한 파일로 만든다
const MAKE = 'import json, sys; from pathlib import Path; sys.path.insert(0, sys.argv[1]); import screen_html as s; f = Path(sys.argv[2]); t = s.read_screens(f); sys.stdout.buffer.write(s.screen_html(f, t, t["screens"][0]))';
const SCREEN = execFileSync(process.env.PAD_PYTHON ?? 'python3', ['-c', MAKE, join(PAD, 'scripts'), join(PAD, 'screen-kit', 'sample')]);
// 정책은 앱 Rust(calc_serve.rs)의 글을 그대로 읽어 쓴다 — 시험이 따로 적으면 어긋난다
const CSP = /"(default-src 'none'; img-src data:[^"]*sandbox allow-scripts)"/.exec(await readFile(join(PAD, 'crates', 'pad-plugin', 'src', 'calc_serve.rs'), 'utf8'))[1];
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.svg': 'image/svg+xml' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p === '/screen/sample') return void res.writeHead(200, { 'content-type': MIME['.html'], 'content-security-policy': CSP }).end(SCREEN);
  if (p === '/screen/v2') return void res.writeHead(200, { 'content-type': MIME['.html'], 'content-security-policy': CSP }).end(String(SCREEN).replace('format: 1,', 'format: 2,').replace('set({ state: next }) {', 'set({ state: next, format }) { window.__format = format;'));
  if (p === '/screen/loop') return void res.writeHead(200, { 'content-type': MIME['.html'], 'content-security-policy': CSP }).end('<!doctype html><script>for (;;);</script>');
  if (p === '/screen/mute') return void res.writeHead(200, { 'content-type': MIME['.html'], 'content-security-policy': CSP }).end('<!doctype html><p>답하지 않는 화면</p>');
  if (p.includes('..')) return void res.writeHead(400).end();
  const file = p === '/' ? 'index.html' : p;
  try {
    const body = await readFile(join(WEB, file));
    res.writeHead(200, { 'content-type': MIME[extname(file)] ?? 'application/octet-stream' }).end(body);
  } catch { res.writeHead(404).end(); }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));

// 패드 명령 대역. 파일은 sessionStorage(새로고침해도 남는다). 계산은 받은 입력을 그대로 돌려준다(견본 팩의 echo 와 같다).
const SHIM = `(() => {
  if (window.top !== window) return;
  const files = window.__files = JSON.parse(sessionStorage.getItem('__files') || '{}');
  const keep = window.__keep = () => sessionStorage.setItem('__files', JSON.stringify(files));
  let serial = Object.keys(files).length;
  window.__writes = []; window.__runs = []; window.__delay = 0; window.__screen = 'sample';
  const file = (cmd, a) => {
    if (cmd === 'calcfile_list') return Object.values(files).map(({ data, ...f }) => f);
    if (cmd === 'calcfile_read') { if (!files[a.id]) throw '계산 파일이 없습니다'; return structuredClone(files[a.id]); }
    if (cmd === 'calcfile_delete') { delete files[a.id]; keep(); return null; }
    if (window.__fail) throw window.__fail;
    window.__writes.push(structuredClone(a));
    const id = a.id ?? 'calc-' + ++serial;
    if (a.id && files[id]?.rev !== a.baseRev) throw 'changed: 다른 곳에서 바뀌었습니다';
    files[id] = { id, tool: a.tool, format: a.format, name: a.name, list: a.list, data: a.data, rev: 'r' + Math.random(), modified_ms: Date.now() };
    keep();
    return { id, rev: files[id].rev };
  };
  const invoke = async (raw, a) => {
    const cmd = raw.replace('plugin:pad|', '');
    if (cmd === 'selector_tools') return [{ id: 'echo', title: '견본', status: '검증 완료', inputs: [] }, { id: 'old_calc', title: '옛 계산기', status: '검증 완료', inputs: [] }];
    if (cmd === 'calc_screens') return { screens: [{ pack: 'SAMPLE', version: '1', id: 'sample', title: '견본 계산기', tool: 'echo', wants: ['doc@1'], src: '/screen/' + window.__screen }] };
    if (cmd === 'selector_preview') {
      window.__runs.push(a);
      if (window.__delay) await new Promise((ok) => setTimeout(ok, window.__delay));
      if (window.__noPack) throw "계산 항목 'echo' 가 없습니다";
      return { input: a.input, result: a.input };
    }
    if (cmd === 'doc_take_pending') return [];
    if (cmd.startsWith('calcfile_')) return file(cmd, a);
    return null;
  };
  const nothing = async () => () => {};
  const win = new Proxy({}, { get: (_, k) => (String(k).startsWith('on') ? nothing : async () => false) });
  window.__TAURI__ = { core: { invoke }, event: { listen: nothing }, window: { getCurrentWindow: () => win } };
})();`;

const profile = await mkdtemp(join(tmpdir(), 'calc-chrome-'));
// 격리 틀을 같은 프로세스에 두어 한 연결로 틀 안을 본다. 출처 격리(sandbox 의 null 출처)는 그대로다.
const chrome = spawn(CHROME, ['--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--disable-features=IsolateSandboxedIframes', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
process.on('exit', () => chrome.kill());
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('브라우저 시작 시간 초과')), 20000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);

let fails = 0, passes = 0;
const check = (name, got, want = true) => {
  if (JSON.stringify(got) === JSON.stringify(want)) passes += 1;
  else { fails += 1; console.log(`실패: ${name}\n  나온 것 ${JSON.stringify(got)}\n  바라는 것 ${JSON.stringify(want)}`); }
};

const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
const c = createCdp({ timeoutMs: 30000, untilMs: 10000 });
await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
await c.cdp('Page.enable');
await c.cdp('Runtime.enable');
await c.cdp('Emulation.setDeviceMetricsOverride', { width: 1366, height: 768, deviceScaleFactor: 1, mobile: false });
await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
const ev = (x) => c.evaluate(x);
const go = async () => {
  await c.cdp('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/` });
  await c.until('앱 시작', `!!window.padCalcShell && !!document.querySelector('[data-calc-tool="echo"]')`);
};
/** 틀 안에서 셈한다. 틀은 열 때마다 새로 생기므로 지금 있는 틀의 실행 자리를 찾는다. */
async function inFrame(expression) {
  const tree = await c.cdp('Page.getFrameTree');
  const child = tree.frameTree.childFrames?.at(-1)?.frame.id;
  const ctx = c.events.filter((e) => e.method === 'Runtime.executionContextCreated' && e.params.context.auxData?.frameId === child && e.params.context.auxData.isDefault).at(-1);
  if (!ctx) throw new Error('틀이 없다');
  const r = await c.cdp('Runtime.evaluate', { expression, contextId: ctx.params.context.id, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(what, fn, ms = 8000) {
  const end = Date.now() + ms;
  let last;
  for (;;) {
    try { last = await fn(); if (last) return; } catch (e) { last = e.message; }
    if (Date.now() > end) throw new Error(`시간 초과: ${what} (${last})`);
    await sleep(40);
  }
}
const idle = () => until('창이 한가함', () => ev(`window.padCalcShell.live()?.idle() === true && document.querySelectorAll('.wb-calc').length === 1`)); // 닫히는 움직임이 남은 옛 창이 있으면 첫 요소가 옛 창의 것이다
const menu = async (tool = 'echo') => ev(`(document.getElementById('add-open').click(), document.querySelector('[data-calc-tool="${tool}"]').click(), true)`);
const click = async (sel) => { check(`${sel} 단추가 있다`, await ev(`(() => { const b = document.querySelector(${JSON.stringify(sel)}); b?.click(); return !!b && !b.disabled; })()`)); await sleep(30); };
const field = (key) => inFrame(`document.getElementById('${key}').value`);
/** 사람처럼 칸을 눌러 글을 친다. */
async function type(key, textValue) {
  await inFrame(`(document.getElementById('${key}').focus(), document.getElementById('${key}').select(), true)`);
  await c.cdp('Input.insertText', { text: textValue });
}
async function press(key, code, vk, ctrl = false) {
  for (const t of ['rawKeyDown', 'keyUp']) await c.cdp('Input.dispatchKeyEvent', { type: t, key, code, windowsVirtualKeyCode: vk, modifiers: ctrl ? 2 : 0 });
}
const out = (text) => until(`화면에 "${text}"`, async () => (await inFrame(`document.getElementById('out').textContent`)) === text);
const saved = () => until('저장됨', () => ev(`document.querySelector('.calc-save')?.dataset.status === 'saved'`));
const files = () => ev('Object.values(window.__files).map((f) => [f.name, f.data, f.list])');
const shot = async (name) => { if (OUT) await writeFile(join(OUT, `${name}.png`), Buffer.from((await c.cdp('Page.captureScreenshot', { format: 'png' })).data, 'base64')); };

async function main() {
  await go();
  // ---- 메뉴: 팩의 화면 목록으로 만든다. 화면 없는 옛 계산기 팩은 새 판으로 바꾸라고 알린다 ----
  check('메뉴 이름', await ev(`Array.from(document.querySelectorAll('[data-calc-tool]')).map((b) => b.textContent)`), ['견본 계산기…', '옛 계산기…']);
  await menu('old_calc');
  await sleep(100);
  check('옛 팩 안내', await ev(`document.body.innerText.includes('팩을 새 판으로 바꾸세요') && !window.padCalcShell.live()`));

  // ---- 열기·격리·색 ----
  await menu();
  await idle();
  check('빈 새 계산은 파일을 만들지 않는다', await files(), []);
  check('틀은 스크립트만 허락', await ev(`document.querySelector('.calc-frame').getAttribute('sandbox')`), 'allow-scripts');
  check('틀에서 부모·저장소·앱 명령에 닿지 못한다', await inFrame(`[() => parent.document, () => localStorage, () => { if (window.__TAURI__) return 1; throw 0; }].map((f) => { try { f(); return '닿음'; } catch { return '막힘'; } })`), ['막힘', '막힘', '막힘']);
  check('틀에서 바깥 요청이 막힌다', await inFrame(`fetch('/index.html').then(() => '열림', () => '막힘')`), '막힘');
  check('앱의 색이 넘어간다', await inFrame(`getComputedStyle(document.documentElement).getPropertyValue('--bg').trim()`), await ev(`getComputedStyle(document.documentElement).getPropertyValue('--bg').trim()`));

  // ---- 치기 → 계산 → 자동 저장 ----
  await type('a', '3');
  await type('b', '4');
  await out('넓이 12 mm²');
  await saved();
  check('저장한 내용과 목록 글', await files(), [['새 계산', { a: '3', b: '4' }, [{ label: '넓이', text: '12 mm²', tone: 'ok' }]]]);
  check('봉투', await ev('(({ tool, format }) => [tool, format])(window.__writes.at(-1))'), ['echo', 1]);
  await shot('calc-filled');

  // ---- 되돌리기: 틀 안에서 누른 Ctrl+Z 가 앱으로 온다 ----
  await inFrame(`(document.activeElement.dispatchEvent(new Event('change', { bubbles: true })), true)`);
  await press('z', 'KeyZ', 90, true);
  await until('b 되돌림', async () => (await field('b')) === '');
  check('a 는 그대로', await field('a'), '3');
  await press('y', 'KeyY', 89, true);
  await until('b 다시', async () => (await field('b')) === '4');

  // ---- 새 계산·목록·비교 ----
  await saved();
  await click('.calc-new');
  await idle();
  check('새 계산은 빈 칸', [await field('a'), await field('b')], ['', '']);
  await type('a', '10');
  await type('b', '5');
  await out('넓이 50 mm²');
  await saved();
  await click('.calc-openlist');
  await until('목록', () => ev(`document.querySelectorAll('.calc-file-table tbody tr').length === 2`));
  check('목록 줄', await ev(`Array.from(document.querySelectorAll('.calc-file-table tbody tr')).map((r) => [r.cells[0].firstChild.textContent, r.cells[1].textContent])`), [['새 계산 2', '50 mm²'], ['새 계산', '12 mm²']]);
  await shot('calc-list');
  await click('.calc-back');
  await click('.calc-compare');
  await until('비교', async () => (await inFrame(`document.getElementById('cmp').textContent`)) === '비교: 새 계산 — 3 × 4');
  await click('.calc-cmp-end');
  await until('비교 끝', async () => (await inFrame(`document.getElementById('cmp').textContent`)) === '');

  // ---- 문서에 넣기: 화면이 만든 조각이 앱의 넣기로 간다 ----
  await ev(`(window.padCalcShell.live().panel.close('close'), true)`);
  await until('닫힘', () => ev('window.padCalcShell.live() === null'));
  const openWith = (ctx) => ev(`(window.__got = null, window.padCalcShell.open({ document, invoke: window.__TAURI__.core.invoke, screen: { id: 'sample', title: '견본 계산기', tool: 'echo', src: '/screen/' + window.__screen }, ...${ctx} }), true)`);
  await openWith(`{ docId: () => 'd1', insertToDoc: async (p) => (window.__got = p, { ok: true, regionId: 'r1', docId: 'd1' }) }`);
  await idle();
  check('다시 열면 마지막 계산', [await field('a'), await field('b')], ['10', '5']);
  await click('.calc-insert');
  await until('넣음', () => ev('!!window.__got'));
  check('넣은 것', await ev(`(({ docId, tool, format, title, label, state, card, report }) => [docId, tool, format, title, label, state, card[0].text, report.map((p) => p.k)])(window.__got)`), ['d1', 'echo', 1, '새 계산 2', '견본 계산기', { a: '10', b: '5' }, '50 mm²', ['head', 'facts', 'step']]);

  // ---- 충돌: 다른 곳에서 바뀐 파일은 덮지 않고 고르게 한다 ----
  await ev(`(Object.values(window.__files).find((f) => f.name === '새 계산 2').rev = 'other', true)`);
  await type('b', '6');
  await until('충돌', () => ev(`document.querySelector('.calc-conflict').hidden === false`));
  check('덮지 않음', (await files()).find((f) => f[0] === '새 계산 2')[1], { a: '10', b: '5' });
  await click('.calc-savecopy');
  await saved();
  check('사본', (await files()).find((f) => f[0] === '새 계산 2 사본')?.[1], { a: '10', b: '6' });

  // ---- 닫을 때: 저장 대기 중인 마지막 글자도 남는다 ----
  await type('b', '7');
  await ev(`(document.querySelector('.calc-close').click(), true)`);
  await until('닫힘', () => ev('window.padCalcShell.live() === null'));
  check('닫으며 저장', (await files()).find((f) => f[0] === '새 계산 2 사본')[1], { a: '10', b: '7' });

  // ---- 끝내기: 저장을 못 하면 한 번 멈추고, 그대로 다시 끝내면 보낸다 ----
  await openWith('{}');
  await idle();
  await ev(`(window.__fail = '디스크가 찼습니다', true)`);
  await type('b', '8');
  check('끝내기 멈춤 → 다시 끝내기', [await ev('window.padCalcShell.flush()'), await ev('window.padCalcShell.flush()')], [false, true]);
  await ev('(window.__fail = null, true)');
  check('저장되면 참', await ev('window.padCalcShell.flush()'));

  // ---- 더 새 판으로 만든 파일은 화면에 넘기지 않는다 ----
  await ev(`(window.__files['calc-new'] = { id: 'calc-new', tool: 'echo', format: 2, name: '새 판 것', list: [], data: { x: 1 }, rev: 'n', modified_ms: 1 }, true)`);
  await click('.calc-openlist');
  await until('목록', () => ev(`!!document.querySelector('[data-id="calc-new"] .calc-file-open')`));
  await click('[data-id="calc-new"] .calc-file-open');
  await until('새 판 안내', () => ev(`document.querySelector('.calc-msg').textContent.includes('더 새 팩으로 만들었습니다')`));
  check('파일은 그대로', await ev(`window.__files['calc-new'].data`), { x: 1 });
  await click('.calc-back');

  // ---- 팩이 없어지면 화면이 까닭을 보이고, 답이 늦은 계산이 새 답을 덮지 않는다 ----
  await ev('(window.__noPack = true, true)');
  await type('b', '9');
  await until('계산 못 함', async () => (await inFrame(`document.getElementById('out').textContent`)).startsWith('계산하지 못했습니다'));
  await ev('(window.__noPack = false, window.__delay = 150, true)');
  for (const v of ['1', '2', '3']) { await type('b', v); await sleep(20); }
  await until('마지막 값', async () => /넓이 30 mm²|계산하지 못했습니다/.test(await inFrame(`document.getElementById('out').textContent`)));
  check('빨리 이어 쳐도 마지막 답', await inFrame(`document.getElementById('out').textContent`), '넓이 30 mm²');
  await ev('(window.__delay = 0, true)');

  // ---- 비교 중에는 되돌리지 않고, 다른 계산을 열면 화면도 비교를 거둔다 ----
  const cmpText = () => inFrame(`document.getElementById('cmp').textContent`);
  const compareWith = async (id) => {
    await click('.calc-compare');
    await until('고르기', () => ev(`!!document.querySelector('.calc-cmp-pick')`));
    await ev(`((s) => { s.value = '${id}'; s.dispatchEvent(new Event('change')); return true; })(document.querySelector('.calc-cmp-pick'))`);
    await until('비교', async () => (await cmpText()) !== '');
  };
  await saved();
  const [cmpId] = await ev(`Object.values(window.__files).filter((f) => f.name === '새 계산').map((f) => f.id)`);
  await compareWith(cmpId);
  const kept = await field('b');
  await ev(`(document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true, cancelable: true })), true)`);
  await sleep(150);
  check('비교 중 Ctrl+Z 는 아무것도 안 한다', [await field('b'), (await cmpText()) !== ''], [kept, true]);
  await click('.calc-new');
  await idle();
  check('새 계산을 열면 비교가 걷힌다', [await cmpText(), await ev(`document.querySelector('.calc-cmpbar').hidden`)], ['', true]);

  // ---- 앱 전체를 새로고침하는 키는 틀 안에서 막는다 ----
  await inFrame(`(window.addEventListener('keydown', (e) => { window.__stopped = e.defaultPrevented; }), document.getElementById('a').focus(), true)`);
  await press('F5', 'F5', 116);
  check('F5 막음', await inFrame('window.__stopped'));

  // ---- 이어 치기: 빠른 계산과 함께 1초 넘게 쳐도 마지막 내용이 남는다 ----
  await type('b', '2');
  await inFrame(`(async () => { const e = document.getElementById('a'); for (let i = 1; i <= 80; i += 1) { e.value = String(i); e.dispatchEvent(new Event('input', { bubbles: true })); await new Promise((ok) => setTimeout(ok, 25)); } return true; })()`);
  await out('넓이 160 mm²');
  await until('앱이 마지막 내용을 안다', async () => (await ev('window.padCalcShell.live().state().a')) === '80', 2000);
  await saved();

  // ---- 문서에 넣는 중에 닫아도 넣기가 끝난다. 곧바로 닫히면 앱 알림으로 알린다 ----
  const reopen = (ctx) => openWith(`{ docId: () => 'd1', insertToDoc: async (p) => (window.__got = p, { ok: true, regionId: 'r1', docId: 'd1' }), notify: (t) => { window.__told = t; }, ...${ctx} }`);
  const close = async (why = 'close') => { await ev(`(window.padCalcShell.live().panel.close('${why}'), true)`); await until('닫힘', () => ev('window.padCalcShell.live() === null')); };
  await close();
  await reopen('{}');
  await idle();
  await ev('(window.__delay = 400, true)');
  await click('.calc-insert');
  await close();
  check('닫기 전에 넣었다', await ev('!!window.__got'));
  await reopen('{}');
  await until('계산이 보임', async () => (await field('a')) === '80');
  await idle();
  await click('.calc-insert');
  await sleep(100);
  await close('doc');
  await until('못 넣었다고 알림', () => ev(`!!window.__told?.includes('넣지 못했습니다')`));
  check('넣지 않았다', await ev('window.__got'), null);
  await ev('(window.__delay = 0, true)');

  // ---- 화면에 보이지 않은 계산은 닫아도 덮지 않는다: 더 새 판의 카드 ----
  const before = await ev('JSON.stringify(Object.values(window.__files).map((f) => [f.id, f.format, f.data]))');
  await reopen(`{ linkedRegion: { docId: 'd1', regionId: 'r9', calcId: 'calc-none', title: '카드', format: 2, state: { z: 1 } } }`);
  await until('새 판 안내', () => ev(`document.querySelector('.calc-msg').textContent.includes('더 새 팩으로 만들었습니다')`));
  await close();
  check('파일은 모두 그대로', await ev('JSON.stringify(Object.values(window.__files).map((f) => [f.id, f.format, f.data]))'), before);

  // ---- 옛 자료 판: 화면에 제 번호로 넘기고, 이름만 고치면 번호를 지킨다 ----
  await ev(`(window.__screen = 'v2', window.__files['calc-old'] = { id: 'calc-old', tool: 'echo', format: 1, name: '옛 판', list: [], data: { a: '3', b: '4' }, rev: 'o', modified_ms: 1 }, localStorage.setItem('pad.calc.last.echo', 'calc-old'), true)`);
  await openWith(`{ fromRegion: true, linkedRegion: { regionId: 'r1', calcId: 'calc-old', title: '옛 판', format: 1, state: { a: '3', b: '4' } } }`);
  await until('옛 계산', async () => (await field('a')) === '3');
  await idle();
  check('화면이 받은 판', await inFrame('window.__format'), 1);
  const rename = (n) => ev(`((e) => { e.value = '${n}'; e.dispatchEvent(new Event('input')); return true; })(document.querySelector('.calc-title-in'))`);
  await rename('옛 판 2');
  await until('이름 저장', () => ev(`window.__files['calc-old'].name === '옛 판 2'`));
  check('이름만 고치면 옛 번호', await ev(`window.__files['calc-old'].format`), 1);
  await type('b', '5');
  await until('내용 저장', () => ev(`window.__files['calc-old'].data.b === '5'`));
  check('내용을 고치면 화면의 번호', await ev(`window.__files['calc-old'].format`), 2);
  await close();
  await ev(`(window.__screen = 'sample', window.__files['calc-old'].format = 1, true)`);
  await openWith('{}');
  await idle();

  // ---- Esc 는 틀 안에서 눌러도 창을 닫는다. 답 없는 화면은 5초 뒤 '다시 열기' ----
  await inFrame(`(document.getElementById('a').focus(), true)`);
  await press('Escape', 'Escape', 27);
  await until('Esc 로 닫힘', () => ev('window.padCalcShell.live() === null'));
  await ev(`(window.__screen = 'mute', true)`);
  await openWith('{}');
  await until('다시 열기', () => ev(`!!document.querySelector('.calc-reopen')`), 9000);
  await shot('calc-lost');
  check('틀을 걷었다', await ev(`document.querySelectorAll('.calc-frame').length`), 0);

  // ---- 스크립트가 처음부터 멈춘 화면도 10초 뒤 '다시 열기' (앞 시험을 막지 않게 맨 끝) ----
  await ev(`(window.padCalcShell.live().panel.close('close'), window.__screen = 'loop', true)`);
  await openWith('{}');
  await until('멈춘 화면도 다시 열기', () => ev(`!!document.querySelector('.calc-reopen')`), 13000);

  const errors = c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails.exception?.description ?? x.params.exceptionDetails.text);
  check('처리 안 된 오류 없음', errors, []);
}
try {
  await main();
} catch (e) {
  fails += 1;
  console.log(`멈춤: ${e.stack}`);
  console.log(await ev(`document.querySelector('.wb-calc')?.innerText`).catch(() => ''));
  console.log(c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => x.params.exceptionDetails.exception?.description).join('\n').slice(0, 1500));
  await shot('calc-stopped');
}
console.log(`통과 ${passes} · 실패 ${fails}`);
c.close();
browser.close();
server.close();
chrome.kill();
process.exit(fails ? 1 : 0);
