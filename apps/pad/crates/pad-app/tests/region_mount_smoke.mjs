// 영역 종류 전수 연기 시험(region-mount): 앱 ＋ 메뉴에 나오는 영역 종류를 하나씩 실제 크롬(DOM)에서 넣고,
// 종류마다 ① 새로 넣은 빈 명세 ② 저장돼 있던 옛 명세 꼴 ③ 알 수 없는 꼴로 열어 페이지 예외·콘솔·Log 오류·앱 알림 오류가 0 이고 영역 본문이 비지 않았는지 본다.
// 가짜 DOM(node:vm) 시험은 textarea.type 같은 읽기 전용 속성 대입을 던지지 않아 못 잡았다(컨트롤 영역이 빈 네모로 남은 사고).
// 종류 목록은 코드에서 뽑는다: 웹은 padKinds.menuItems()(= ＋ 메뉴), Rust 는 pad-core regions::empty_body 의 종류 — 한쪽에만 있으면 실패한다.
// 백엔드는 없다: browser_smoke.mjs 와 같은 방식으로 __TAURI__ 를 흉내 내고 insert_region 에는 Rust 가 줄 빈 몸(empty_body)의 화면 모양을 돌려준다.
// 실행: EDGE_PATH=<크롬> SMOKE_NO_SANDBOX=1 node crates/pad-app/tests/region_mount_smoke.mjs   (브라우저가 없으면 '건너뜀' 0 종료, 실패가 있으면 1)
import { createServer } from 'node:http';
import { readFile, mkdtemp, rm } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = join(HERE, '..', 'web');
const EDGE = process.env.EDGE_PATH ?? process.env.BROWSER ?? join(process.env['ProgramFiles(x86)'] ?? 'C:/Program Files (x86)', 'Microsoft/Edge/Application/msedge.exe');
if (!existsSync(EDGE)) { console.log(`건너뜀: 브라우저를 찾지 못함 (${EDGE})`); process.exit(0); }
const CSP = JSON.parse(await readFile(join(HERE, '..', '..', 'pad-desktop', 'tauri.conf.json'), 'utf8')).app.security.csp;

// ---- 종류별 시험 자료 -------------------------------------------------------------------------------------------------
// empty: Rust empty_body 가 만드는 영역의 화면 모양(View.json: 표는 {columns,cells}, 나머지 P2 종류는 알려진 키 → 값, 빈 것은 {}).
// saved: 파일에 저장돼 있던 꼴(화면 시험 파일들이 쓰는 모양). odd: 키가 빠졌거나 형이 어긋난 꼴(옛 파일·손으로 고친 파일) — 던지지 말고 본문을 그려야 한다.
const RAW_KINDS = {
  control: { saved: { kind: 'slider', bind: 'q', label: 'q', value: 1, min: 0, max: 2, step: 1 }, odd: { kind: 'combo', bind: 'k', value: 'zz', options: 'x' } },
  program: { saved: { source: 'x <- 2\nreturn x', name: 'y' }, odd: { source: 3 } },
  block: { saved: { def: 'bd', inputs: {} }, odd: { def: 7, inputs: 'a' } },
  plot: { saved: { kind: 'xy', traces: [{ x: 'v', y: 'w', name: 'a' }] }, odd: { kind: 'nope', traces: 'a' } },
  drawing: { saved: { shapes: [{ id: 'S1', type: 'circle', c: [0, 0], r: 5 }] }, odd: { shapes: 'x', constraints: 5 } },
  sheet: { saved: { cells: { A1: '1' }, names: {}, cols: 3, rows: 3 }, odd: { cells: 'a', cols: 'x' } },
  include: { saved: { path: 'a.odpad', mode: 'defs' }, odd: { path: 3, mode: 'zz' } },
  solve: { saved: { source: 'find(x)', section: 's' }, odd: { source: 5 } },
  image: { saved: { asset_id: 'a'.repeat(64), alt: '하나' }, odd: { asset_id: 3, alt: 5 } },
  verify: { saved: { reference: 1, tol: 0.5, tol_source: '근거', target: 'x' }, odd: { reference: 'a', tol: 'b' } },
  mechanism: { saved: { kind: 'four_bar', params: { crank_mm: '40 mm' }, diagram: 'quantitative' }, odd: { kind: 'zz', params: 3 } },
  analysis: { saved: { kind: 'beam', engine: 'orca-solver', model: { support: 'cantilever', length_mm: 200 }, result: { data: { summary: { max_displacement_mm: 1.5 } } } }, odd: { kind: 5, model: 'a' }, insertable: false },
  frozen: { saved: { kind: 'math', sha256: 'a'.repeat(64), result: '1', values: [] }, odd: { kind: 5 }, insertable: false },
};
const EMPTY_VIEW = {
  math: { source: '', latex: '' },
  text: { body: null },
  selector: { selector: { tool_id: 'ballscrew', inputs: [], options: {}, selection: null, pins: {} } },
  table: { spec: { columns: [], cells: [] } },
};
const TOOL = { id: 'ballscrew', title: '볼나사', maker: 'NSK', status: '검증 완료', inputs: [{ key: 'load', kind: 'number', label: '축방향 하중', unit: 'N', value: 1000 }] };
const common = (id, kind) => ({ section: 's', id, kind, tags: [], memo: '', canvas: null, defines: [], reads: [] });
const viewOf = (id, kind, extra) => ({ ...common(id, kind), ...(extra ?? (kind in EMPTY_VIEW ? EMPTY_VIEW[kind] : { spec: {} })) });

// ---- 종류 목록(코드에서) ------------------------------------------------------------------------------------------------
const rustKinds = [...(await readFile(join(HERE, '..', '..', 'pad-core', 'src', 'regions', 'mod.rs'), 'utf8')).match(/pub fn empty_body[\s\S]*?\n}\n/)[0].matchAll(/"(\w+)" => RegionBody::/g)].map((m) => m[1]);
if (rustKinds.length < 10) throw new Error(`Rust empty_body 종류를 못 읽음: ${rustKinds}`);

// ---- 정적 서버 + 브라우저 ----------------------------------------------------------------------------------------------
const MIME = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.webp': 'image/webp', '.svg': 'image/svg+xml', '.png': 'image/png' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p.includes('..')) return void res.writeHead(400).end();
  if (p === '/favicon.ico') return void res.writeHead(204).end();
  try { res.writeHead(200, { 'content-type': MIME[extname(p)] ?? 'application/octet-stream', 'content-security-policy': CSP }).end(await readFile(join(WEB, p === '/' ? 'index.html' : p))); } catch { res.writeHead(404).end(); }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const httpPort = server.address().port;

// 페이지 안에 먼저 넣는 __TAURI__ 흉내(browser_smoke.mjs 의 mock 을 이 시험에 필요한 만큼만). 모르는 명령은 null.
const mock = (doc) => `(() => {
  window.__calls = [];
  window.__notes = [];
  let wrapped; // 앱 알림(padNotify)을 가로채 기록한다 — 알림 줄이 안 보이는 사이에도 잡는다
  Object.defineProperty(window, 'padNotify', { configurable: true, get: () => wrapped, set: (f) => { wrapped = (t, o) => { window.__notes.push({ text: String(t), level: o?.level ?? 'info' }); return f(t, o); }; } });
  const queue = [{ opened: ${JSON.stringify(doc)} }];
  const empties = ${JSON.stringify(EMPTY_VIEW)};
  const common = (id, kind) => ({ section: 's', id, kind, tags: [], memo: '', canvas: null, defines: [], reads: [] });
  let seq = 100;
  const orderOf = () => (window.__order ??= ${JSON.stringify(doc.regions.map((r) => r.id))});
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => {
      cmd = cmd.split('|').pop(); // host.js 가 붙이는 접두 plugin:pad|
      window.__calls.push(cmd);
      if (cmd === 'doc_take_pending') return queue.splice(0);
      if (cmd === 'selector_tools') return [${JSON.stringify(TOOL)}];
      if (cmd === 'pack_list') return [];
      if (cmd === 'mysel_list') return { items: [], errors: [] };
      if (cmd === 'template_list') return { templates: [], examples: [] };
      if (cmd === 'doc_apply' && args.op.op === 'insert_region') {
        const kind = args.op.kind || 'math';
        const id = 'n' + (++seq);
        const view = { ...common(id, kind), ...(kind in empties ? empties[kind] : { spec: {} }) };
        if (kind === 'selector') view.selector.tool_id = args.op.tool_id;
        if (kind === 'mechanism' && args.op.figure) view.spec = { figure: args.op.figure };
        orderOf().push(id);
        return { id: 'd1', order: [...orderOf()], changed: [view], results: {}, can_undo: true, can_redo: false, dirty: true, focus: id };
      }
      return null;
    } },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ setTitle: async () => {}, destroy: async () => {}, hide: async () => {}, show: async () => {}, onCloseRequested: async () => () => {}, close: async () => {},
      minimize: async () => {}, isMaximized: async () => false, toggleMaximize: async () => {}, onResized: async () => () => {} }) },
  };
})();`;

const conn = createCdp({ timeoutMs: 15000, untilMs: 15000 });
const { cdp, evaluate, until } = conn;
const problems = () => {
  const out = [];
  for (const m of conn.events) {
    if (m.method === 'Runtime.exceptionThrown') out.push(`예외: ${m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text}`);
    if (m.method === 'Log.entryAdded' && ['error', 'warning'].includes(m.params.entry.level) && !m.params.entry.text.includes('willReadFrequently')) out.push(`로그: ${m.params.entry.text} ${m.params.entry.url ?? ''}`);
    if (m.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(m.params.type)) out.push(`console.${m.params.type}: ${m.params.args.map((a) => a.value ?? a.description).join(' ')}`);
  }
  return out;
};

async function withBrowser(doc, fn) {
  const profileDir = await mkdtemp(join(tmpdir(), 'pad-mount-'));
  const proc = spawn(EDGE, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profileDir}`, '--no-first-run', '--password-store=basic', '--window-size=1200,800',
    ...(process.env.SMOKE_NO_SANDBOX === '1' ? ['--no-sandbox'] : []), '--disable-renderer-backgrounding', '--disable-background-timer-throttling', 'about:blank'], { stdio: 'ignore' });
  let gone = null;
  proc.once('exit', (c, s) => { gone = c ?? s ?? '종료'; });
  conn.events.length = 0;
  try {
    const lookup = async (what, probe) => {
      const end = Date.now() + 20000;
      while (Date.now() < end) {
        if (gone !== null) throw new Error(`브라우저가 ${what} 전에 종료(${gone})`);
        try { const v = await probe(); if (v) return v; } catch { /* 다시 */ }
        await sleep(100);
      }
      throw new Error(`${what} 를 못 얻음`);
    };
    const port = await lookup('디버그 포트', async () => (await readFile(join(profileDir, 'DevToolsActivePort'), 'utf8')).split('\n')[0].trim());
    const tgt = await lookup('page 대상', async () => (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === 'page' && t.webSocketDebuggerUrl));
    await conn.connect(tgt.webSocketDebuggerUrl);
    await cdp('Runtime.enable'); await cdp('Log.enable'); await cdp('Page.enable');
    await cdp('Page.addScriptToEvaluateOnNewDocument', { source: mock(doc).replace(/[^\x00-\x7f]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')) });
    await cdp('Page.navigate', { url: `http://127.0.0.1:${httpPort}/index.html` });
    try { await until('문서 그리기', `document.querySelectorAll("#regions .region").length === ${doc.regions.length}`); } catch (e) { throw new Error(`${e.message} — ${problems().join(' | ')} — ${JSON.stringify(await evaluate('({calls: window.__calls, n: document.querySelectorAll("#regions .region").length, rs: document.getElementById("regions")?.innerHTML.slice(0,300)})').catch((x) => x.message))}`); }
    return await fn();
  } finally {
    if (conn.isOpen) await cdp('Browser.close').catch(() => {});
    conn.close();
    if (gone === null) proc.kill();
    for (let i = 0; i < 50 && gone === null; i++) await sleep(100);
    await rm(profileDir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }).catch(() => {});
  }
}

// 마지막 영역의 상태 점검: 페이지·콘솔·알림 오류, 빈 네모, 그리기 실패 줄(.region-fail). strict=false(어긋난 명세)는 실패 줄이 있어도 된다 — 던지지 않고 줄로 알리면 통과.
const shapeProblems = async (strict) => {
  const errs = problems();
  const notes = await evaluate('window.__notes.filter((n) => n.level === "error" || n.level === "warn")');
  errs.push(...notes.map((n) => `알림(${n.level}): ${n.text}`));
  const shape = await evaluate(`(() => { const r = [...document.querySelectorAll("#regions .region")].at(-1); const b = r?.querySelector(".body"); return { empty: !b || (!b.children.length && !b.textContent.trim()), fail: r?.querySelector(".region-fail")?.textContent ?? null }; })()`);
  if (shape.empty) errs.push('영역 본문이 빈 네모');
  if (shape.fail && strict) errs.push(`그리기 실패 줄이 나옴: ${shape.fail}`);
  return errs;
};
const emptyDoc = { id: 'd1', path: null, title: '', regions: [viewOf('m0', 'math')], results: {}, warnings: [] };
const results = [];
let failed = 0;
const record = (kind, what, errs, note = '') => { results.push({ kind, what, errs, note }); if (errs.length) failed++; };

// ---- 1. ＋ 메뉴 항목을 하나씩 눌러 넣는다(항목마다 새 브라우저 — 한 영역이 깨져도 다른 종류 결과에 번지지 않게) ----------------------------------------------------
let items = [];
await withBrowser(emptyDoc, async () => {
  items = await evaluate(`window.padKinds.menuItems().map((m) => ({ id: m.id, kind: m.kind, of: m.of, label: m.label }))`);
});
const webKinds = new Set(items.map((i) => i.of));
// 웹 ＋ 메뉴에 없는 Rust 종류는 목록에서 빠진 것이다(analysis·frozen 은 Rust empty_body 에 없고 옛 문서 읽기 전용).
// 도면(drawing)은 판 5단계에서 ＋ 메뉴 항목을 걷었다 — Rust 는 옛 문서의 도면 영역을 읽으므로 empty_body 에 남고, 웹은 읽기 그림·열기 시험(아래 2)으로만 본다.
const MENU_REMOVED = new Set(['drawing']);
for (const k of rustKinds) if (!webKinds.has(k) && !MENU_REMOVED.has(k)) record(k, '＋ 메뉴 항목', [`Rust empty_body 종류 ${k} 가 웹 ＋ 메뉴에 없음`]);
for (const k of webKinds) if (!['math', 'text', 'selector', ...rustKinds].includes(k)) record(k, '＋ 메뉴 항목', [`웹 ＋ 메뉴 종류 ${k} 가 Rust empty_body 에 없음`]);
for (const it of items) {
  const errs = [];
  try {
    await withBrowser(emptyDoc, async () => {
      await evaluate('window.__notes.length = 0; 0');
      conn.events.length = 0;
      const before = await evaluate('document.querySelectorAll("#regions .region").length');
      await evaluate('document.getElementById("add-open").click(); 0'); // 메뉴를 연 뒤 항목을 누른다(실제 열기 흐름)
      await sleep(60);
      if (it.kind === 'select') await evaluate(`(() => { const s = document.getElementById(${JSON.stringify(it.id)}); s.value = s.options[1].value; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      else await evaluate(`document.getElementById(${JSON.stringify(it.id)}).click(); 0`);
      try { await until(`${it.label} 영역이 생김`, `document.querySelectorAll("#regions .region").length > ${before}`, 5000); } catch (e) { errs.push(e.message); }
      await sleep(400);
      errs.push(...await shapeProblems(true));
    });
  } catch (e) { errs.push(e.message); }
  record(it.of, `넣기 · ${it.label}`, errs);
}

// ---- 1b. ＋ 메뉴의 영역이 아닌 항목(부품 넣기·설계북 열기·내 선정기 열기)을 한 번씩 연다 -------------------------------------------------------
for (const [label, id] of [['부품 넣기…', 'parts-open'], ['설계북 열기…', 'book-open'], ['내 선정기 열기', 'mysel-open']]) {
  const errs = [];
  try {
    await withBrowser(emptyDoc, async () => {
      await evaluate('window.__notes.length = 0; 0');
      conn.events.length = 0;
      await evaluate('document.getElementById("add-open").click(); 0'); await sleep(60);
      if (!(await evaluate(`!!document.getElementById(${JSON.stringify(id)})`))) errs.push(`항목 #${id} 이 없음`);
      await evaluate(`document.getElementById(${JSON.stringify(id)})?.click(); 0`);
      await sleep(800);
      errs.push(...await shapeProblems(false).then((e) => e.filter((x) => !x.startsWith('영역 본문이'))));
    });
  } catch (e) { errs.push(e.message); }
  record('(메뉴 항목)', `열기 · ${label}`, errs);
}

// ---- 2. 저장돼 있던 옛 명세·어긋난 명세로 연 문서 ----------------------------------------------------------------------------
const openCases = [];
for (const [kind, v] of Object.entries(RAW_KINDS)) {
  openCases.push([kind, '저장된 명세', viewOf(`${kind}_saved`, kind, { spec: v.saved })]);
  openCases.push([kind, '빈 명세({})', viewOf(`${kind}_empty`, kind)]);
  openCases.push([kind, '어긋난 명세', viewOf(`${kind}_odd`, kind, { spec: v.odd })]);
}
openCases.push(['table', '저장된 명세', viewOf('table_saved', 'table', { spec: { columns: [{ name: 'a', unit: 'mm' }], cells: [['1']] } })]);
openCases.push(['table', '빈 명세', viewOf('table_empty', 'table')]);
openCases.push(['table', '어긋난 명세', viewOf('table_odd', 'table', { spec: { columns: 'x', cells: 3 } })]);
openCases.push(['selector', '빈 명세', viewOf('sel_empty', 'selector')]);
openCases.push(['selector', '저장된 명세', viewOf('sel_saved', 'selector', { selector: { tool_id: 'ballscrew', inputs: [{ pin: 'load', text: '2000 N' }], options: {}, selection: null, pins: {} } })]);
openCases.push(['selector', '모르는 도구', viewOf('sel_odd', 'selector', { selector: { tool_id: 'gone_tool', inputs: [], options: {}, selection: null, pins: {} } })]);
openCases.push(['math', '빈 명세', viewOf('math_empty', 'math')]);
openCases.push(['math', '저장된 명세', viewOf('math_saved', 'math', { source: 'a := 1', latex: 'a := 1' })]);
openCases.push(['text', '빈 명세', viewOf('text_empty', 'text', { body: null })]);
openCases.push(['text', '저장된 명세', viewOf('text_saved', 'text', { body: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '안녕' }] }] } })]);
openCases.push(['untrusted_code', '믿기 전 코드', viewOf('u1', 'untrusted_code', { spec: {} })]);
openCases.push(['(모르는 종류)', '알 수 없는 종류', viewOf('x1', 'from_the_future', { spec: { a: 1 } })]);

for (const [kind, what, view] of openCases) {
  const doc = { id: 'd1', path: null, title: '', regions: [view], results: {}, warnings: [] };
  const errs = [];
  try {
    await withBrowser(doc, async () => {
      await sleep(500);
      errs.push(...await shapeProblems(!what.startsWith('어긋난') && what !== '알 수 없는 종류'));
    });
  } catch (e) { errs.push(e.message); }
  record(kind, `열기 · ${what}`, errs);
}

// ---- 3. 그리다 던지면 빈 네모가 아니라 오류 줄 — 어긋난 그래프 명세(traces 가 배열이 아님)는 draw 가 던진다 ------------------------------------------------------
{
  const errs = [];
  try {
    await withBrowser({ ...emptyDoc, regions: [viewOf('p_odd', 'plot', { spec: { kind: 'xy', traces: 'a' } }), viewOf('m_ok', 'math')] }, async () => {
      await sleep(400);
      const info = await evaluate(`(() => { const [a, b] = document.querySelectorAll('#regions .region'); return { fail: a.querySelector('.body .sel-fail')?.textContent ?? null, role: a.querySelector('.body .sel-fail')?.getAttribute('role'), otherDrawn: !!b.querySelector('.body')?.children.length }; })()`);
      if (!info.fail?.startsWith('이 영역을 여는 중 오류')) errs.push(`오류 줄이 없음: ${JSON.stringify(info)}`);
      if (info.role !== 'alert') errs.push('오류 줄에 role=alert 가 없음');
      if (!info.otherDrawn) errs.push('한 영역이 깨지자 다른 영역 그리기도 막힘');
    });
  } catch (e) { errs.push(e.message); }
  record('plot', '그리기 실패 → 오류 줄·다른 영역은 정상', errs);
}

// ---- 보고 --------------------------------------------------------------------------------------------------------------
for (const r of results) console.log(`${r.errs.length ? 'FAIL' : 'ok  '} ${r.kind.padEnd(14)} ${r.what}${r.errs.length ? '\n       ' + [...new Set(r.errs)].join('\n       ') : ''}`);
console.log(`\n영역 종류 전수: 통과 ${results.length - failed} · 실패 ${failed} · 합계 ${results.length} (Rust 종류 ${rustKinds.length}개: ${rustKinds.join(' ')})`);
server.close();
process.exit(failed ? 1 : 0);
