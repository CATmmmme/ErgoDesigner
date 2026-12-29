// 인쇄 화면 연기 시험(design-plan 8.5): web/print.html 을 로컬 http 로 내고(응답 머리에 tauri.conf.json 의 CSP 그대로) 설치된 Edge 를 창 없이(--headless=new) 띄워
// 문서 요약을 심고(Rust 의 initialization_script 와 같은 방식: Page.addScriptToEvaluateOnNewDocument) 정적 그리기·준비 신호를 보고,
// CDP Page.printToPDF 로 PDF 를 만들어 %PDF 머리·쪽 수를 본다. 의존성 없음(Node 내장 http·fetch·WebSocket + Edge 의 CDP). 본보기: tests/browser_smoke.mjs.
// 이것은 WebView2 PrintToPdf 가 아니라 같은 Chromium 의 printToPDF 다 — 숨은 창·실제 PrintToPdf 호출은 앱에서 사용자가 확인한다.
// 실행: node crates/pad-app/tests/print_smoke.mjs   (Edge 가 없으면 '건너뜀'으로 0 종료, 실패가 있으면 1)
import { createServer } from 'node:http';
import { readFile, mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = join(HERE, '..', 'web');
// 폴더를 받지 않으면(SMOKE_SCRATCH 없음) 실행마다 새 임시 폴더를 쓰고 끝에 지운다(browser_smoke.mjs 와 같은 약속). PDF 를 남기려면 SMOKE_SCRATCH 를 준다.
const OWN_SCRATCH = !process.env.SMOKE_SCRATCH;
const SCRATCH = process.env.SMOKE_SCRATCH ?? join(tmpdir(), `pad-smoke-${process.pid}-${Date.now().toString(36)}`);
const EDGE = process.env.EDGE_PATH ?? join(process.env['ProgramFiles(x86)'] ?? 'C:/Program Files (x86)', 'Microsoft/Edge/Application/msedge.exe');
if (!existsSync(EDGE)) {
  console.log(`건너뜀: Edge 를 찾지 못함 (${EDGE})`);
  process.exit(0);
}
const CSP = JSON.parse(await readFile(join(HERE, '..', '..', 'pad-desktop', 'tauri.conf.json'), 'utf8')).app.security.csp;

const MIME = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p.includes('..')) return void res.writeHead(400).end();
  if (p === '/favicon.ico') return void res.writeHead(204).end(); // 브라우저만 묻는 아이콘(Tauri 창에는 없는 일)
  try {
    const body = await readFile(join(WEB, p === '/' ? 'print.html' : p));
    res.writeHead(200, { 'content-type': MIME[extname(p)] ?? 'application/octet-stream', 'content-security-policy': CSP }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const httpPort = server.address().port;

// ---- 문서 요약 흉내(Docs::print_snapshot 과 같은 모양) ----
const para = (...texts) => ({ type: 'paragraph', content: texts.map((text) => ({ type: 'text', text })) });
const rich = {
  type: 'doc',
  content: [
    { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: '설계 조건' }] },
    para('안녕하세요. ', '인쇄 시험 글입니다.'),
    { type: 'bullet_list', content: [{ type: 'list_item', content: [{ type: 'paragraph', content: [{ type: 'text', marks: [{ type: 'strong' }], text: '굵은 항목' }] }] }] },
  ],
};
const mview = (id, source, latex) => ({ section: 's', id, kind: 'math', source, latex });
const tview = (id, body) => ({ section: 's', id, kind: 'text', source: '', body });
const small = {
  id: 'd1', path: null, title: '시험', warnings: [],
  page: { size: 'A4', orientation: 'portrait', width_mm: 210, height_mm: 297 },
  regions: [
    mview('r1', 'a := 2 m', 'a:=2\\,\\mathrm{m}'),
    tview('r2', rich),
    mview('r3', 'b := a + 3 m', 'b:=a+3\\,\\mathrm{m}'),
    mview('r4', 'c := [1,2;3,4]', null),
    mview('r5', 'd := e + 1', 'd:=e+1'),
    { section: 's', id: 'r6', kind: 'unknown', source: '', body: '' },
    { section: 's', id: 'r7', kind: 'selector', selector: { tool_id: 'ballscrew', inputs: [{ pin: 'load', text: '2000 N' }], options: {}, selection: null, pins: {} } },
  ],
  tools: [{ id: 'ballscrew', title: '볼나사', status: '검증 완료', inputs: [{ key: 'load', label: '축방향 하중', unit: 'N' }] }],
  results: { r7: { text: '적합', selector: { validity: 'complete', verdict: 'pass', complete: true, verdict_label: '적합', verdict_color: 'ok', report: { items: [{ key: 'life', name: '수명', status: 'pass', status_label: '통과', unit: 'h', value_state: 'finite', value_text: '12000', comparison: 'ge', allowed_text: '10000', source_refs: [{ formula_id: 'A15-43-(35)', page_pdf: 61, page_printed: '57' }] }], cautions: ['주의 한 줄'] } } },
    r1: { text: '2 (SI 단위)' }, r3: { text: '5 (SI 단위)' }, r5: { error: '정의되지 않은 이름: e', code: 'undefined', origin: 'r5' } },
};
const bigCount = 300;
const big = {
  ...small,
  regions: Array.from({ length: bigCount }, (_, i) => (i % 3 === 2 ? tview(`t${i}`, { type: 'doc', content: [para(`글 영역 ${i}`)] }) : mview(`m${i}`, `x${i} := ${i}`, `x_{${i}}:=${i}\\cdot\\frac{1}{2}`))),
  results: {},
};

// 페이지 안에 먼저 넣는 것: 요약(없으면 안 넣음)과 invoke 기록만 하는 __TAURI__ 흉내.
const prelude = (summary) => `(() => {
  window.__calls = [];
  window.__csp = [];
  document.addEventListener('securitypolicyviolation', (e) => window.__csp.push(e.violatedDirective + ' ' + e.blockedURI));
  ${summary ? `window.__PAD_PRINT__ = ${JSON.stringify(summary)};` : ''}
  window.__TAURI__ = { core: { invoke: async (cmd, args) => { window.__calls.push({ cmd, args: args === undefined ? args : JSON.parse(JSON.stringify(args)) }); return null; } } };
})();`;

// ---- CDP ---- (연결·evaluate·until 은 common/cdp.mjs)
const conn = createCdp({ timeoutMs: 0, untilMs: 30000 });
const { cdp, evaluate, until } = conn;

// 사례마다 Edge 를 새로 띄운다. 끝나면 자기가 띄운 PID 트리만 끈다.
async function withBrowser(summary, fn, early = '') {
  await mkdir(SCRATCH, { recursive: true });
  const port = 9333 + Math.floor(Math.random() * 2000);
  const profileDir = await mkdtemp(join(SCRATCH, 'print-smoke-'));
  const edge = spawn(EDGE, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profileDir}`, '--no-first-run', '--password-store=basic', '--window-size=1200,800',
    ...(process.env.SMOKE_NO_SANDBOX === '1' ? ['--no-sandbox'] : []), // 샌드박스를 못 쓰는 리눅스에서만 — browser_smoke.mjs 와 같은 방식
    '--disable-renderer-backgrounding', '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows', 'about:blank'], { stdio: 'ignore' });
  conn.events.length = 0;
  try {
    let ver;
    for (let i = 0; i < 100 && !ver; i++) { try { ver = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json(); } catch { await sleep(100); } }
    let tgt;
    for (let i = 0; i < 50 && !tgt; i++) { try { tgt = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: 'PUT' })).json(); } catch { await sleep(100); } }
    await conn.connect(tgt.webSocketDebuggerUrl);
    await cdp('Runtime.enable');
    await cdp('Log.enable');
    await cdp('Page.enable');
    if (early) await cdp('Page.addScriptToEvaluateOnNewDocument', { source: early }); // 앱 초기화 스크립트(pad-plugin 이 모든 창에 싣는 시작 테마 글) — 인쇄 창에도 돈다
    await cdp('Page.addScriptToEvaluateOnNewDocument', { source: prelude(summary) });
    await cdp('Page.navigate', { url: `http://127.0.0.1:${httpPort}/print.html` });
    await until('준비 신호', 'document.documentElement.dataset.ready !== undefined');
    return await fn();
  } finally {
    conn.close();
    const exited = new Promise((r) => edge.once('exit', r));
    if (process.platform === 'win32') spawn('taskkill', ['/T', '/F', '/PID', String(edge.pid)], { stdio: 'ignore' });
    else edge.kill();
    await Promise.race([exited, sleep(5000)]);
    await sleep(300);
    await rm(profileDir, { recursive: true, force: true }).catch((e) => console.warn('임시 폴더 못 지움', profileDir, e.message));
  }
}

const problems = () => {
  const out = [];
  for (const m of conn.events) {
    if (m.method === 'Runtime.exceptionThrown') out.push(`예외: ${m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text}`);
    if (m.method === 'Log.entryAdded' && ['error', 'warning'].includes(m.params.entry.level)) out.push(`로그: ${m.params.entry.text} ${m.params.entry.url ?? ''}`);
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') out.push(`console.error: ${m.params.args.map((a) => a.value ?? a.description).join(' ')}`);
  }
  return out;
};
const ok = (cond, msg) => { if (!cond) throw new Error(msg); };
const readyCalls = async () => (await evaluate('window.__calls')).filter((c) => c.cmd === 'plugin:pad|doc_print_ready'); // host.js 가 패드 명령에 플러그인 접두를 붙인다

// 용지는 문서 요약의 page(mm) 를 따르고(Rust 는 snapshot_page_mm 으로 같은 값을 읽는다), 여백 15 mm: Rust 의 PrintToPdf 설정(src/print.rs)과 같은 값.
// 돌려주는 mm 는 PDF 첫 쪽 /MediaBox(pt, 1 pt = 25.4/72 mm) 를 읽은 값이다.
const inch = (mm) => mm / 25.4;
async function toPdf(summary = small, extra = {}) {
  const { width_mm, height_mm } = summary.page;
  const r = await cdp('Page.printToPDF', { paperWidth: inch(width_mm), paperHeight: inch(height_mm), marginTop: inch(15), marginBottom: inch(15), marginLeft: inch(15), marginRight: inch(15), printBackground: true, displayHeaderFooter: false, ...extra });
  const bytes = Buffer.from(r.data, 'base64');
  ok(bytes.subarray(0, 4).toString('latin1') === '%PDF', `PDF 머리가 아님: ${JSON.stringify(bytes.subarray(0, 8).toString('latin1'))}`);
  const text = bytes.toString('latin1');
  const pages = (text.match(/\/Type\s*\/Page(?![\w])/g) ?? []).length;
  const box = text.match(/\/MediaBox\s*\[\s*([\d.]+)\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)\s*\]/);
  ok(box, 'PDF 에 /MediaBox 가 없음');
  const mm = { width: (box[3] - box[1]) * 25.4 / 72, height: (box[4] - box[2]) * 25.4 / 72 };
  return { bytes, pages, mm, text };
}
const near = (a, b) => Math.abs(a - b) < 0.5;

const CASES = [
  ['1 그리기: 영역 수·수식 마크업·글 구조·결과·글꼴, 준비 신호 한 번, CSP 위반·오류 0', () => withBrowser(small, async () => {
    ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${JSON.stringify(await readyCalls())} / ${problems()}`);
    ok(await evaluate('document.querySelectorAll("#doc .pregion").length') === small.regions.length, '영역 수 ≠ 요약 영역 수');
    ok(await evaluate('document.documentElement.dataset.count') === String(small.regions.length), 'count 표시');
    const ids = await evaluate('[...document.querySelectorAll("#doc .pregion")].map((e) => e.dataset.region).join()');
    ok(ids === small.regions.map((r) => r.id).join(), `영역 순서: ${ids}`);
    ok(await evaluate('document.querySelectorAll(".pregion.math .mathview .ML__latex, .pregion.math .mathview .ML__mathlive").length') === 3, '정적 수식 마크업 3개');
    ok(await evaluate('!!document.querySelector(".pregion.text h2") && !!document.querySelector(".pregion.text ul strong")'), `글 구조(제목·목록·굵게): ${await evaluate('document.querySelector(".pregion.text")?.innerHTML')}`);
    ok(await evaluate('document.querySelector(".pregion.math .src")?.textContent') === 'c := [1,2;3,4]', '못 바꾸는 식은 패드 글 그대로');
    ok(await evaluate('document.querySelector(".pregion.selector .sel-title")?.textContent') === '볼나사', '셀렉터 영역 머리띠');
    ok(await evaluate('document.querySelector(".pregion.selector .ref")?.textContent') === 'A15-43-(35) · p.57(PDF 61)', '셀렉터 영역 출처 줄');
    ok(await evaluate('document.querySelector(".pregion.selector .sel-inputs-list")?.textContent') === '축방향 하중 (load): 2000 N', '셀렉터 영역 입력 식');
    ok((await evaluate('document.querySelector(".result.error")?.textContent')).includes('정의되지 않은 이름'), '오류 결과');
    ok(await evaluate('[...document.fonts].filter((f) => f.status === "loaded").length') > 0, '수식 글꼴이 불러와지지 않음');
    ok(await evaluate('[...document.fonts].filter((f) => f.status === "loading").length') === 0, '글꼴이 아직 내려받는 중인데 준비됨을 알림');
    const calls = await readyCalls();
    ok(calls.length === 1 && calls[0].args && Object.keys(calls[0].args).length === 0, `doc_print_ready: ${JSON.stringify(calls)}`);
    ok((await evaluate('window.__csp')).length === 0, `CSP 위반: ${await evaluate('window.__csp')}`);
    const p = problems();
    ok(p.length === 0, p.join(' | '));
  })],
  ['2 PDF: 바이트가 %PDF 로 시작·쪽 수 ≥ 1 (결과를 scratch 에 남김)', () => withBrowser(small, async () => {
    const { bytes, pages } = await toPdf();
    ok(pages >= 1, `쪽 수 ${pages}`);
    await writeFile(join(SCRATCH, 'print-smoke-small.pdf'), bytes);
    console.log(`      small: ${bytes.length} 바이트, ${pages} 쪽`);
    ok(problems().length === 0, problems().join(' | '));
  })],
  [`3 큰 문서: ${bigCount} 영역이 전부 그려지고(가상화 없음) PDF 가 여러 쪽`, () => withBrowser(big, async () => {
    ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
    ok(await evaluate('document.querySelectorAll("#doc .pregion").length') === bigCount, '영역 수');
    const { bytes, pages } = await toPdf();
    ok(pages >= 2, `쪽 수 ${pages}`);
    await writeFile(join(SCRATCH, 'print-smoke-big.pdf'), bytes);
    console.log(`      big: ${bytes.length} 바이트, ${pages} 쪽`);
    ok(problems().length === 0, problems().join(' | '));
  })],
  ['5 용지 방향: 세로 문서 PDF 는 210×297 mm, 가로 문서 PDF 는 297×210 mm (/MediaBox)', async () => {
    const portrait = await withBrowser(small, () => toPdf(small));
    ok(near(portrait.mm.width, 210) && near(portrait.mm.height, 297), `세로 쪽 크기 ${portrait.mm.width.toFixed(2)}×${portrait.mm.height.toFixed(2)} mm`);
    const wide = { ...small, page: { size: 'A4', orientation: 'landscape', width_mm: 297, height_mm: 210 } };
    const land = await withBrowser(wide, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', '가로 문서 준비 상태');
      const r = await toPdf(wide);
      ok(problems().length === 0, problems().join(' | '));
      return r;
    });
    ok(near(land.mm.width, 297) && near(land.mm.height, 210), `가로 쪽 크기 ${land.mm.width.toFixed(2)}×${land.mm.height.toFixed(2)} mm`);
    await writeFile(join(SCRATCH, 'print-smoke-landscape.pdf'), land.bytes);
    console.log(`      세로 ${portrait.mm.width.toFixed(2)}×${portrait.mm.height.toFixed(2)} mm, 가로 ${land.mm.width.toFixed(2)}×${land.mm.height.toFixed(2)} mm, 가로 ${land.pages} 쪽`);
  }],
  ['6 개요·링크(W8-6 EX1): 제목(h1~h6)이 PDF 개요 항목으로, 문서 안 링크가 /Dests 로 풀리는 눌리는 주석으로, 문서 제목이 PDF 정보 제목으로 남는다', async () => {
    const link = (href) => ({ type: 'link', attrs: { href, title: null } });
    const h = (level, text) => ({ type: 'heading', attrs: { level }, content: [{ type: 'text', text }] });
    const doc = {
      ...small, title: '보 계산서', results: {},
      regions: [
        tview('r1', { type: 'doc', content: [h(1, '1 설계 조건'), { type: 'paragraph', content: [{ type: 'text', text: '아래 ' }, { type: 'text', text: '결과', marks: [link('#r3?heading=0')] }] }] }),
        tview('r3', { type: 'doc', content: [h(1, '2 결과'), h(2, '2.1 처짐')] }),
      ],
    };
    const objects = (text) => text.split('endobj');
    const hexTitle = (o) => { const m = o.match(/\/Title\s*<([0-9A-Fa-f\s]+)>/); return m && Buffer.from(m[1].replace(/\s/g, ''), 'hex').swap16().toString('utf16le').replace(/^﻿/, ''); };
    // 링크는 인자 없이도(앱의 WebView2 PrintToPdf 와 같은 기본) 나와야 한다. 개요는 CDP 의 generateDocumentOutline 이 있어야 나온다(PrintToPdf 설정에는 없다).
    const plain = await withBrowser(doc, () => toPdf(doc));
    ok(plain.text.includes('/Dest /heading-r3?heading=0') && /\/Dests\s+\d+ 0 R/.test(plain.text), '문서 안 링크 주석이 /Dest 이름으로 풀리지 않음');
    ok(/\/heading-r3\?heading=0 \[\d+ 0 R/.test(plain.text), '/Dests 에 heading-r3?heading=0 이 없음');
    ok(objects(plain.text).some((o) => o.includes('/Producer') && hexTitle(o) === '보 계산서'), 'PDF 정보 제목이 문서 제목이 아님');
    ok(!/\/Type\s*\/Outlines/.test(plain.text), '기본 인자에는 개요가 없어야 함(기본값 false)');
    const outlined = await withBrowser(doc, () => toPdf(doc, { generateDocumentOutline: true }));
    const titles = objects(outlined.text).filter((o) => o.includes('/Parent')).map(hexTitle).filter(Boolean).sort();
    ok(/\/Type\s*\/Outlines/.test(outlined.text) && titles.join('|') === ['1 설계 조건', '2 결과', '2.1 처짐'].sort().join('|'), `개요 항목: ${titles.join('|')}`);
    await writeFile(join(SCRATCH, 'print-smoke-outline.pdf'), outlined.bytes);
    console.log(`      개요 ${titles.length}개, 링크 기본 ${plain.bytes.length} 바이트, 개요 포함 ${outlined.bytes.length} 바이트`);
  }],
  ['7 자유 배치: 구역의 영역이 화면 자리(mm) 그대로 찍히고, 쪽 끝에 걸친 영역은 자르지 않고 다음 쪽 맨 위로, PDF 도 두 쪽 이상', async () => {
    const at = (id, x, y, w, h) => ({ section: 'c', id, kind: 'text', source: '', body: { type: 'doc', content: [para(`자유 배치 ${id}`)] }, canvas: { x, y, w, h } });
    const doc = { ...small, results: {}, sections: [{ id: 'c', kind: 'canvas' }], regions: [at('c1', 20, 10, 80, 20), at('c2', 100, 10, 70, 20), at('c3', 20, 240, 100, 30)] };
    await withBrowser(doc, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
      // 영역마다 놓인 쪽(0부터)과 그 쪽 본문(.pbody) 왼쪽 위 기준 mm
      const placed = await evaluate(`(() => { const mm = 96 / 25.4; return [...document.querySelectorAll('.pregion')].map((e) => { const body = e.closest('.pbody'), r = e.getBoundingClientRect(), b = body.getBoundingClientRect(); return { id: e.dataset.region, page: [...document.querySelectorAll('.ppage')].indexOf(body.parentElement), x: +((r.left - b.left) / mm).toFixed(1), y: +((r.top - b.top) / mm).toFixed(1), w: +(r.width / mm).toFixed(1) }; }); })()`);
      const by = Object.fromEntries(placed.map((p) => [p.id, p]));
      ok(by.c1.x === 20 && by.c1.y === 10 && by.c1.w === 80, `c1 자리: ${JSON.stringify(by.c1)}`);
      ok(by.c2.x === 100 && by.c2.y === 10 && by.c2.w === 70 && by.c2.page === by.c1.page, `c2 는 같은 줄 오른쪽: ${JSON.stringify(by.c2)}`);
      ok(by.c3.page === by.c1.page + 1 && by.c3.x === 20 && by.c3.y === 0, `c3(쪽 끝에 걸침)은 다음 쪽 맨 위: ${JSON.stringify(by.c3)}`);
      const { pages } = await toPdf(doc);
      ok(pages >= 2, `PDF 쪽 수 ${pages}`);
      ok(problems().length === 0, problems().join(' | '));
    });
  }],
  ['8 종이 색: 표·시트 영역이 든 인쇄 화면의 계산값(--text·--bg·--card·--input 등)과 표 바탕·글자색이 밝은 종이 값(인쇄 화면은 tokens.css 를 불러오지 않아 어두운 판 값이 안 들어간다, R0620 결함 1·R0660)', async () => {
    const doc = { ...small, results: {}, regions: [
      { section: 's', id: 'g1', kind: 'table', spec: { columns: [{ name: 'a', unit: null }], cells: [['1']] } },
      { section: 's', id: 'sh1', kind: 'sheet', spec: { cells: { A1: '3', A2: '1' } } },
    ] };
    await withBrowser(doc, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
      await until('표·시트 CSS 가 불러와짐', 'document.getElementById("pad-sheet-style")?.sheet && [...document.querySelectorAll("link[rel=stylesheet]")].every((l) => l.sheet) && [...document.styleSheets].some((s) => s.href?.endsWith("regions/table.css"))');
      await sleep(300); // 늦게 붙는 표·시트 CSS 까지 적용될 틈
      const got = await evaluate(`(() => {
        const css = (e, p) => getComputedStyle(e).getPropertyValue(p).trim();
        const root = document.documentElement, table = document.querySelector('.pregion.table .pad-table');
        return { vars: Object.fromEntries(['--text', '--bg', '--card', '--input', '--line', '--menu', '--rail', '--on-primary', '--current'].map((n) => [n, css(root, n)])),
          tableBg: table && getComputedStyle(table).backgroundColor, tableText: table && getComputedStyle(table).color, hasTable: !!table, hasSheet: !!document.querySelector('.pregion.sheet') };
      })()`);
      ok(got.hasTable && got.hasSheet, `표·시트 영역이 그려지지 않음: ${JSON.stringify(got)}`);
      const { vars } = got;
      ok(vars['--text'] === '#1e2124' && vars['--bg'] === '#fff' && vars['--card'] === '#fff', `종이 값이 아님: ${JSON.stringify(vars)}`);
      ok(vars['--input'] === '#fff' && vars['--line'] === '#e0e0e0' && vars['--menu'] === '#fff' && vars['--rail'] === '#f3f3f3', `종이 값이 아님(그 밖의 이름): ${JSON.stringify(vars)}`);
      ok(got.tableBg === 'rgb(255, 255, 255)' && got.tableText === 'rgb(30, 33, 36)', `표 바탕·글자색: ${got.tableBg} / ${got.tableText}`);
    });
  }],
  ['9 시작 테마 글(1회차 W4): pad-plugin 이 모든 창에 싣는 밝게 시작 글이 돌아도 인쇄 창은 테마 속성이 안 붙고 종이 값·쪽 수가 같다(인쇄 결과는 테마와 무관)', async () => {
    const early = (await readFile(join(HERE, '..', '..', 'pad-plugin', 'src', 'brand.rs'), 'utf8')).match(/const EARLY_THEME_LIGHT: &str = r#"(.*?)"#;/s)?.[1];
    ok(typeof early === 'string' && early.length > 20, 'brand.rs 에서 시작 스크립트 상수를 못 찾음');
    const probe = `(() => { const css = (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(); return { attr: document.documentElement.getAttribute('data-theme'), scheme: getComputedStyle(document.documentElement).colorScheme, vars: ['--text', '--bg', '--card', '--primary'].map(css).join() }; })()`;
    let base;
    await withBrowser(small, async () => { base = { got: await evaluate(probe), pages: (await toPdf()).pages }; });
    await withBrowser(small, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
      const got = await evaluate(probe);
      ok(got.attr === null, `인쇄 창에 테마 속성이 붙음: ${got.attr}`);
      ok(JSON.stringify(got) === JSON.stringify(base.got), `글이 있을 때와 없을 때 인쇄 창 값이 다름: ${JSON.stringify(got)} / ${JSON.stringify(base.got)}`);
      ok((await toPdf()).pages === base.pages, 'PDF 쪽 수가 다름');
      ok(problems().length === 0, problems().join(' | '));
    }, early);
  }],
  ['4 요약이 없으면 error 로 준비 신호(Rust 가 오류를 받는다)', () => withBrowser(null, async () => {
    ok(await evaluate('document.documentElement.dataset.ready') === 'error', '준비 상태가 error 가 아님');
    const calls = await readyCalls();
    ok(calls.length === 1 && String(calls[0].args?.error).includes('문서 요약'), `doc_print_ready: ${JSON.stringify(calls)}`);
  })],
  ['10 편람 카드 증빙 인쇄(R0685): 화면에서 12줄로 접는 큰 표가 인쇄에는 전부 나오고, 펼치기·안내 조작은 안 보이며, 칩(확인 전·사용자 편람 표)·어긋난 값·근거 줄이 표 뒤에 순서대로 빠짐없이 찍힌다', async () => {
    const rows = Array.from({ length: 40 }, (_, r) => [`값${r + 1}-1`, `값${r + 1}-2`]);
    const card = { id: 'c1', title: '축 구멍 공차', group: '공차·거칠기', summary: '축·구멍 공차를 찾는 표', body: [], facts: [], attrs: [],
      tables: [{ title: 'IT 등급표', columns: ['A', 'B'], rows, from_user: true, ref: 0, note: '표 아래 설명' }],
      conflicts: [{ where: '인장강도', user: '830 MPa', source: '780 MPa', note: '둘 다 보임' }], refs: [{ book: 'DESIGN_HANDBOOK.mdb', where: '표 IT', checked: false }] };
    const doc = { ...small, results: { r1: { text: '참고', selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: { headline: '카드', items: [{ key: 'attrs', name: '분류', value_text: '분류 공차·거칠기' }], card, notes: [] } } } },
      tools: [{ id: 'matbook', title: '재료북', status: '검증 완료', inputs: [{ key: 'card', label: '카드' }] }],
      regions: [{ section: 's', id: 'r1', kind: 'selector', selector: { tool_id: 'matbook', inputs: [{ pin: 'card', text: '"c1"' }], options: {}, selection: null, pins: {} } }] };
    await withBrowser(doc, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
      await sleep(300);
      const got = await evaluate(`(() => {
        const c = document.querySelector('.pregion.selector .hb-card');
        const vis = (e) => !!e && getComputedStyle(e).display !== 'none' && e.offsetParent !== null;
        const order = ['.hb-table', '.hb-conflicts', '.hb-refs'].map((q) => { const e = c.querySelector(q); return e ? e.getBoundingClientRect().top : null; });
        return { rows: [...c.querySelectorAll('.hb-grid tr')].filter(vis).length, fold: !!c.querySelector('.hb-fold'), hint: !!c.querySelector('.hb-hint'), more: c.querySelectorAll('.hb-more').length,
          headChips: [...c.querySelectorAll('.hb-head .chip')].map((x) => x.textContent), tableChips: c.querySelectorAll('.hb-table .chip').length, order,
          conflictVisible: vis(c.querySelector('.hb-conflicts')), refText: c.querySelector('.hb-refs')?.textContent ?? '', attrs: !!c.querySelector('.hb-attrs'), scrollMax: getComputedStyle(c.querySelector('.hb-scroll')).maxHeight };
      })()`);
      ok(got.rows === 41 && !got.fold && !got.hint && got.more === 0, `표 줄이 접혔거나 조작이 있음 ${JSON.stringify(got)}`);
      ok(JSON.stringify(got.headChips) === JSON.stringify(['공차·거칠기', '사용자 편람 표', '확인 전']) && got.tableChips === 0 && !got.attrs, `머리 칩 ${JSON.stringify(got)}`);
      ok(got.order.every((t) => t !== null) && got.order[0] < got.order[1] && got.order[1] < got.order[2] && got.conflictVisible && /DESIGN_HANDBOOK\.mdb · 표 IT확인 전/.test(got.refText), `증빙 순서·내용 ${JSON.stringify(got)}`);
      ok(got.scrollMax === 'none', `인쇄는 표 칸 세로 상한이 없다: ${got.scrollMax}`);
      const { pages } = await toPdf(doc);
      ok(pages >= 1, `PDF 쪽 수 ${pages}`);
      ok(problems().length === 0, problems().join(' | '));
    });
  }],
  ['11 쓴 값·선정 이유 인쇄(R0685 3차): 카드 머리 아래에 선정 이유·쓴 값이 찍히고, 쓴 줄 있는 표는 갈음 줄(+ 원본 값 확인 필요 글은 그대로), 쓴 줄 없는 표는 전부, 입력·단추 없음 · 열 하나 표도 줄바꿈', async () => {
    const rows = Array.from({ length: 12 }, (_, r) => [`값${r + 1}-1`, `값${r + 1}-2`]);
    const WARN = '원본 값 확인 필요 — 쪽 번호가 어긋남';
    const card = { id: 'c1', title: '축 구멍 공차', group: '공차·거칠기', summary: '요약', body: [], facts: [], attrs: [],
      tables: [{ title: 'IT 등급표', columns: ['A', 'B'], rows, note: WARN }, { title: '다른 표', columns: ['A', 'B'], rows: rows.slice(0, 3) }, { title: '글 줄', columns: ['절'], rows: [['아주 긴 문장 '.repeat(30)]] }],
      conflicts: [], refs: [] };
    const used = [{ table: 'IT 등급표', table_index: 0, row: 2, columns: ['A', 'B'], cells: ['값3-1', '값3-2'] }, { table: 'IT 등급표', table_index: 0, row: 5, columns: ['A', 'B'], cells: ['값6-1', '옛 값'] }];
    const doc = { ...small, results: { r1: { text: '참고', selector: { validity: 'complete', verdict: 'info', verdict_label: '참고', verdict_color: 'info', complete: true, report: { headline: '카드', items: [], cautions: [], notes: [], card } } } },
      tools: [{ id: 'matbook', title: '재료북', status: '검증 완료', inputs: [{ key: 'card', label: '카드' }] }],
      regions: [{ section: 's', id: 'r1', kind: 'selector', selector: { tool_id: 'matbook', inputs: [{ pin: 'card', text: '"c1"' }], options: {}, selection: null, pins: {}, used, reason: '하중 조건에 맞아 골랐다' } }] };
    await withBrowser(doc, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
      await sleep(300);
      const got = await evaluate(`(() => {
        const c = document.querySelector('.pregion.selector .hb-card');
        const vis = (e) => !!e && getComputedStyle(e).display !== 'none' && e.offsetParent !== null;
        const kids = [...c.children].map((e) => e.className.split(' ')[0]);
        const tabs = [...c.querySelectorAll('.hb-table')];
        return { kids, reason: c.querySelector('.hb-reason')?.textContent, usedRows: c.querySelectorAll('.hb-used tr:not(.sel-head)').length, stale: c.querySelector('.hb-stale-line')?.textContent,
          subset: c.querySelector('.hb-subset')?.textContent, firstRows: tabs[0].querySelectorAll('tr').length, secondRows: tabs[1].querySelectorAll('tr').length,
          warn: vis(tabs[0].querySelector('.hb-note-warn')) && tabs[0].querySelector('.hb-note-warn').textContent, controls: c.querySelectorAll('input, button, .hb-gate, .hb-markhint').length,
          oneWidth: (() => { const s = tabs[2].querySelector('.hb-scroll'); return [s.scrollWidth, s.clientWidth]; })(), oneHint: vis(tabs[2].querySelector('.hb-hint')) };
      })()`);
      ok(got.kids.slice(0, 4).join() === 'hb-head,hb-used,hb-reason,hb-summary', `카드 머리 아래 순서 ${JSON.stringify(got.kids)}`);
      ok(got.reason === '선정 이유: 하중 조건에 맞아 골랐다' && got.usedRows === 2 && /^확인 필요 — 팩의 지금 값과 다릅니다/.test(got.stale), `이유·쓴 값 ${JSON.stringify(got)}`);
      ok(got.subset === '전체 12줄 가운데 쓴 줄 2줄만 옮겼습니다' && got.firstRows === 0 && got.secondRows === 4, `갈음 줄·전체 표 ${JSON.stringify(got)}`);
      ok(got.warn === WARN, `원본 값 확인 필요 글이 갈음 줄 표에서도 보인다 ${JSON.stringify(got.warn)}`);
      ok(got.controls === 0, `인쇄에 입력·단추·안내 ${got.controls}`);
      ok(got.oneWidth[0] <= got.oneWidth[1] + 1 && !got.oneHint, `열 하나 표 가로 넘침 ${JSON.stringify(got.oneWidth)}`);
      const { pages } = await toPdf(doc);
      ok(pages >= 1, `PDF 쪽 수 ${pages}`);
      ok(problems().length === 0, problems().join(' | '));
    });
  }],
  ['12 판(보드 4단계, 설계서 6절): 카드 제목 글 영역(`board-title-n`, 문서 구역에 없는 구역 id)이 제목 줄로 영역 앞에 찍히고 인쇄 순서는 요약의 영역 순서 그대로', async () => {
    const title = (id, text) => ({ section: `${id}#t`, id, kind: 'text', source: '', show_steps: false, hide_keywords: false, latex: null, defines: [], reads: [], tags: [], memo: '', canvas: null,
      body: { type: 'doc', content: [{ type: 'heading', attrs: { level: 1 }, content: [{ type: 'text', text }] }] } });
    const doc = { ...small, results: {}, tools: [], regions: [title('board-title-1', '왼쪽 카드'), tview('r2', { type: 'doc', content: [para('왼쪽 글')] }), title('board-title-2', '오른쪽 카드'), tview('r3', { type: 'doc', content: [para('오른쪽 글')] })] };
    await withBrowser(doc, async () => {
      ok(await evaluate('document.documentElement.dataset.ready') === 'ready', `준비 상태: ${await evaluate('document.documentElement.dataset.ready')} / ${problems()}`);
      const texts = await evaluate(`[...document.querySelectorAll('.pregion')].map((e) => e.textContent.trim())`);
      ok(texts.length === 4 && texts[0].includes('왼쪽 카드') && texts[1].includes('왼쪽 글') && texts[2].includes('오른쪽 카드') && texts[3].includes('오른쪽 글'), `영역 순서 ${JSON.stringify(texts)}`);
      ok(await evaluate(`document.querySelectorAll('.pregion h1').length === 2`), '제목 영역은 h1 로 찍힌다');
      const { pages } = await toPdf(doc);
      ok(pages >= 1, `PDF 쪽 수 ${pages}`);
      ok(problems().length === 0, problems().join(' | '));
    });
  }],
];

let failed = 0;
try {
  for (const [name, run] of CASES) {
    if (process.env.SMOKE_ONLY && !name.startsWith(process.env.SMOKE_ONLY)) continue;
    try {
      await run();
      console.log(`통과  ${name}`);
    } catch (e) {
      failed += 1;
      console.log(`실패  ${name}\n      ${e.message}`);
    }
  }
} finally {
  server.close();
  if (OWN_SCRATCH) await rm(SCRATCH, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }).catch((e) => console.warn('임시 폴더 못 지움', SCRATCH, e.message));
}
console.log(`\n${CASES.length - failed}/${CASES.length} 통과, 종료코드 ${failed ? 1 : 0}`);
process.exit(failed ? 1 : 0);
