// 카드 펼침 보기 화면 시험·캡처(R0742): 설계북 책 창(book_view.js)의 구매품 부를 실제 선정기 엔진(common/wb_engine.py — 카탈로그·편람 자료만, 사용자 자료 없음) 위에서
// 어둡게·밝게 × 넓은 창·좁은 창으로 몰아 ① 펼침 → 카드 누름 → 상세 → 뒤로(단추·Esc·브라우저 뒤로) 같은 자리 ② 분류·글자 거르기 ③ 카드 크기 같음·겹침·잘림 없음 ④ 그림 있는 카드/없는 카드 수 ⑤ 다른 부(재료)는 지금 보기 + 펼침 단추 를 단언한다.
// 실행: SELECTOR_ROOT=<선정기 저장소> SELECTOR_PY=<선정기 .venv 파이썬> CARD_SHOTS=<캡처 폴더> node crates/pad-app/tests/card_gallery_shots.mjs   (CHROME_PATH·CARD_HOME 은 기본값 있음)
// 자료 격리: 크롬 프로필·HOME·XDG_* 는 CARD_HOME 아래 새 폴더라 진짜 패드 자료를 열지 않는다. 단언이 하나라도 틀리면 1 로 끝난다.
import { mkdir, writeFile, mkdtemp, readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { join, dirname, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = join(HERE, '..', 'web');
const COMMON = join(HERE, 'common');
const OUT = process.env.CARD_SHOTS ?? null;
const SEL_ROOT = process.env.SELECTOR_ROOT;
if (!SEL_ROOT) { console.error('SELECTOR_ROOT=<선정기 저장소> 를 준다'); process.exit(2); }
const SEL_PY = process.env.SELECTOR_PY ?? `${SEL_ROOT}/.venv/bin/python`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const HOMES = process.env.CARD_HOME ?? `${TMP}/ErgoDesigner/card-shots-home`;
const ENGINE_PORT = 18771; // wb_harness.js 가 이 포트를 부른다
const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.png': 'image/png' };
if (OUT) await mkdir(OUT, { recursive: true });
await mkdir(HOMES, { recursive: true });

const engine = spawn(SEL_PY, [join(COMMON, 'wb_engine.py'), SEL_ROOT, String(ENGINE_PORT)], { stdio: ['ignore', 'ignore', 'inherit'], env: { ...process.env, PYTHONPATH: SEL_ROOT, PYTHONIOENCODING: 'utf-8' } });
for (let i = 0; ; i += 1) {
  try { await fetch(`http://127.0.0.1:${ENGINE_PORT}`); break; } catch { if (i > 100) throw new Error('엔진 서버가 안 뜸'); await sleep(100); }
}
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  const file = p === '/' ? join(COMMON, 'wb_harness.html') : p.startsWith('/web/') ? join(WEB, p.slice(5)) : p.startsWith('/h/') ? join(COMMON, p.slice(3)) : null;
  if (!file || p.includes('..')) return void res.writeHead(404).end();
  try { res.writeHead(200, { 'content-type': MIME[extname(file)] ?? 'application/octet-stream' }).end(await readFile(file)); } catch { res.writeHead(404).end(); }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const URL_ = `http://127.0.0.1:${server.address().port}/`;

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const iso = { ...process.env, HOME: profile, XDG_CONFIG_HOME: `${profile}/xc`, XDG_CACHE_HOME: `${profile}/xk`, XDG_DATA_HOME: `${profile}/xd` };
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'], env: iso });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);
let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const summary = [];
process.on('exit', () => { engine.kill(); chrome.kill(); }); // 단언 밖 오류로 끝나도 엔진·크롬을 남기지 않는다

for (const theme of ['dark', 'light']) {
  for (const [w, h] of [[1440, 900], [640, 900]]) {
    const tag = `${theme}-${w}`;
    const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
    const c = createCdp({ timeoutMs: 30000, untilMs: 20000 });
    await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
    await c.cdp('Page.enable');
    await c.cdp('Runtime.enable');
    await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
    const ev = (e) => c.evaluate(e);
    const until = (what, e, ms) => c.until(what, e, ms);
    const click = (sel, nth = 0) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; if (!e) throw new Error('없음: ' + ${JSON.stringify(sel)}); e.click(); return true; })()`);
    const shot = async (name) => { if (!OUT) return; const r = await c.cdp('Page.captureScreenshot', { format: 'png' }); await writeFile(join(OUT, `${name}-${theme}-${w}.png`), Buffer.from(r.data, 'base64')); };
    const esc = () => ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))`);
    const SC = `(() => { const a = document.querySelector('.wb-card'); return getComputedStyle(a).overflowY === 'visible' ? document.querySelector('.wb-work') : a; })()`;
    const cards = () => ev(`document.querySelectorAll('.cg-card:not([hidden])').length`);
    const figs = () => ev(`(() => { const f = [...document.querySelectorAll('.cg-card .cg-fig')]; const n = (k) => f.filter((x) => x.dataset.fig === k).length; return { svg: n('svg'), none: n('none'), pending: n('pending'), total: f.length }; })()`);
    await c.cdp('Page.navigate', { url: URL_ });
    await until('시험 판', `!!(window.__h && window.__h.ready)`);
    await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);

    // ① 책 창 첫 화면 → 구매품 펼침 보기
    await ev(`window.__h.openBook(null)`);
    await until('책 창', `!!document.querySelector('.wb-book .wb-card')`);
    check(`${tag} 첫 화면에 구매품 펼침 단추`, await ev(`!!document.querySelector('[data-fk="gallery:buy"]')`));
    await click('[data-fk="gallery:buy"]');
    await until('펼침 카드', `document.querySelectorAll('.cg-card').length > 0`);
    await until('요약·분류 도착', `document.querySelectorAll('.cg-chip').length > 2`, 20000);
    const total = await ev(`document.querySelectorAll('.cg-card').length`);
    check(`${tag} 구매품 카드 56장`, total === 56, String(total));
    check(`${tag} 펼침 단추가 눌림 표시`, await ev(`document.querySelector('[data-fk="view:gallery"]').getAttribute('aria-pressed') === 'true'`));

    // 같은 크기·겹침·잘림
    const geo = await ev(`(() => {
      const r = [...document.querySelectorAll('.cg-card:not([hidden])')].map((e) => e.getBoundingClientRect());
      const w0 = r[0].width, h0 = r[0].height;
      const same = r.every((x) => Math.abs(x.width - w0) < 1.5 && Math.abs(x.height - h0) < 1.5);
      let overlap = 0; for (let i = 0; i < r.length; i += 1) for (let j = i + 1; j < r.length; j += 1) { const a = r[i], b = r[j]; if (a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1) overlap += 1; }
      const cols = new Set(r.map((x) => Math.round(x.left))).size;
      const clipped = [...document.querySelectorAll('.cg-card:not([hidden])')].filter((e) => e.scrollHeight > e.clientHeight + 1).length;
      const sc = ${SC}; const over = sc.scrollWidth > sc.clientWidth + 1;
      return { same, overlap, cols, clipped, over, w0: Math.round(w0), h0: Math.round(h0), portrait: h0 > w0 };
    })()`);
    check(`${tag} 카드 같은 크기·세로형`, geo.same && geo.portrait, JSON.stringify(geo));
    check(`${tag} 카드 겹침 0`, geo.overlap === 0, JSON.stringify(geo));
    check(`${tag} 카드 속 잘림 0`, geo.clipped === 0, JSON.stringify(geo));
    check(`${tag} 가로 넘침 없음`, !geo.over, JSON.stringify(geo));
    check(`${tag} 열 수가 넓이를 따름`, w >= 1000 ? geo.cols >= 3 : geo.cols >= 1, JSON.stringify(geo));
    await sleep(1200); // 보이는 카드의 그림이 도착할 시간
    await shot('01-gallery');

    // 그림 있는 카드 수 — 끝까지 내려 모든 카드가 보이게 한다
    await ev(`(async () => { const s = ${SC}; for (let y = 0; y <= s.scrollHeight; y += 300) { s.scrollTop = y; await new Promise((r) => setTimeout(r, 120)); } s.scrollTop = s.scrollHeight; })()`);
    await until('그림 다 받음', `document.querySelectorAll('.cg-fig[data-fig="pending"]').length === 0`, 20000).catch(async () => console.log('그림 대기 중:', JSON.stringify(await figs())));
    const f = await figs();
    check(`${tag} 그림 받기 끝(대기 0)`, f.pending === 0 && f.svg + f.none === 56, JSON.stringify(f));
    summary.push(`${tag}: 그림 있음 ${f.svg} · 없음(자리표시) ${f.none}`);
    await ev(`${SC}.scrollTop = 0`);

    // ② 거르기
    const groupBtns = await ev(`[...document.querySelectorAll('.cg-chip')].map((b) => [b.dataset.group, b.textContent])`);
    const first = groupBtns[1];
    await ev(`document.querySelectorAll('.cg-chip')[1].click()`);
    const want = Number(/(\d+)$/.exec(first[1])[1]);
    check(`${tag} 분류 칩(${first[0]}) → ${want}장`, (await cards()) === want, String(await cards()));
    await ev(`document.querySelectorAll('.cg-chip')[1].click()`);
    check(`${tag} 같은 칩을 다시 누르면 전체`, (await cards()) === 56);
    await ev(`(() => { const i = document.querySelector('.cg-search'); i.value = '볼트'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    const n1 = await cards();
    check(`${tag} 글자 거르기(볼트) 0<n<56`, n1 > 0 && n1 < 56, String(n1));
    await ev(`(() => { const i = document.querySelector('.cg-search'); i.value = 'zzzz없는글'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    check(`${tag} 맞는 카드 없으면 안내`, (await cards()) === 0 && (await ev(`!document.querySelector('.cg-empty').hidden`)));
    await ev(`(() => { const i = document.querySelector('.cg-search'); i.value = '볼트'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await ev(`document.querySelectorAll('.cg-chip')[0].click()`);
    const q = n1;

    // ③ 카드 누름 → 상세 → 뒤로(단추·Esc·브라우저 뒤로) 같은 자리
    for (const how of ['단추', 'Esc', '브라우저 뒤로']) {
      await ev(`${SC}.scrollTop = 120`);
      const before = await ev(`${SC}.scrollTop`);
      const id = await ev(`document.querySelector('.cg-card:not([hidden])').dataset.card`);
      const title = await ev(`document.querySelector('.cg-card:not([hidden]) .cg-title').textContent`);
      await click('.cg-card:not([hidden])');
      await until('상세', `!document.querySelector('.cg-grid') && !!document.querySelector('.cg-back')`, 20000);
      await until('상세 내용', `document.querySelector('.wb-card').textContent.length > 200`, 20000);
      check(`${tag} ${how}: 상세가 누른 카드(${title})`, (await ev(`document.querySelector('.wb-card').textContent`)).includes(title.slice(0, 6)));
      const side = await until('옆 칸', `document.querySelector('.wb-side').textContent.includes(${JSON.stringify(title.slice(0, 6))})`, 5000).then(() => true, () => false);
      check(`${tag} ${how}: 문서에 넣기 쪽이 그 카드를 앎`, side);
      if (how === '단추') { await shot('02-detail'); await click('.cg-back'); }
      else if (how === 'Esc') await esc();
      else await ev(`history.back()`);
      await until('펼침으로 돌아옴', `!!document.querySelector('.cg-grid')`, 20000);
      check(`${tag} ${how}: 판은 열린 채`, await ev(`!!document.querySelector('.wb-book')`));
      check(`${tag} ${how}: 거르기 글·카드 수 그대로`, (await ev(`document.querySelector('.cg-search').value`)) === '볼트' && (await cards()) === q);
      const after = await ev(`${SC}.scrollTop`);
      check(`${tag} ${how}: 스크롤 같은 자리(${before}→${after})`, Math.abs(after - before) <= 2);
      check(`${tag} ${how}: 눌렀던 카드에 초점`, (await ev(`document.activeElement?.dataset?.card`)) === id, String(await ev(`document.activeElement?.className`)));
    }
    // 펼침에서 Esc 는 판을 닫는다
    await esc();
    await sleep(300);
    check(`${tag} 펼침에서 Esc 는 판 닫기`, !(await ev(`!!document.querySelector('.wb-book')`)));

    // ⑤ 다른 부(재료)는 지금 보기 유지 + 펼침 단추
    await ev(`window.__h.openBook(null)`);
    await until('책 창', `!!document.querySelector('.wb-book .wb-card')`);
    if (w < 900) await click('.wb-toc-btn');
    await ev(`(() => { const s = [...document.querySelectorAll('.wb-toc-h')].find((x) => x.textContent.startsWith('재료')); s.click(); })()`);
    await until('재료 항목', `document.querySelectorAll('.wb-entry').length > 0`);
    check(`${tag} 재료 부를 열어도 펼침이 아님`, await ev(`!document.querySelector('.cg-grid')`));
    await ev(`document.querySelector('.wb-entry').click()`);
    await until('재료 상세', `!!document.querySelector('.cg-seg')`, 20000);
    check(`${tag} 재료 상세에 보기 전환(펼침|상세)`, await ev(`document.querySelectorAll('.cg-seg-b').length === 2 && document.querySelector('[data-fk="view:detail"]').getAttribute('aria-pressed') === 'true'`));
    await click('[data-fk="view:gallery"]');
    await until('재료 펼침', `document.querySelectorAll('.cg-card').length > 0`);
    const mat = await cards();
    check(`${tag} 재료도 펼침으로 볼 수 있음(${mat}장)`, mat > 0);
    await shot('03-materials-gallery');
    await click('[data-fk="view:detail"]');
    await until('재료 상세로', `!document.querySelector('.cg-grid') && !!document.querySelector('.cg-seg')`);

    // 그림이 없는 카드: 분류별 단색 도형 자리표시(실제 자료는 56장 모두 그림이 있어 지어낸 카드로 본다)
    await ev(`(() => {
      const names = ['체결', '베어링', '스프링', '실', '모터', '밸브', '기타'];
      const cards = Array.from({ length: 6 }, (_, i) => ({ id: 'p' + i, title: '자리표시 시험 카드 ' + (i + 1), summary: '그림 없는 카드의 도형·분류 칩·요약 두 줄 보기', group: names[i % names.length] }));
      const g = window.padCardGallery.create(document, { cards, state: { query: '', group: '' }, loadFigure: async () => '' , sanitize: () => null });
      window.padPanel.closeAll('doc');
      const host = document.createElement('div'); host.className = 'wb-card'; host.style.cssText = 'position:relative;margin:8px 16px';
      host.append(g.el); document.getElementById('regions').replaceChildren(host);
      window.__ph = g;
    })()`);
    await ev(`(async () => { const s = document.scrollingElement; for (let y = 0; y <= s.scrollHeight; y += 300) { s.scrollTop = y; await new Promise((r) => setTimeout(r, 100)); } s.scrollTop = 0; })()`);
    await until('자리표시', `window.__ph.counts().none === 6`).catch(async () => { console.log('자리표시 대기:', JSON.stringify(await ev(`({ c: window.__ph.counts(), n: document.querySelectorAll('.cg-card').length, r: JSON.stringify(document.querySelector('.cg-card')?.getBoundingClientRect()), conn: window.__ph.el.isConnected, io: typeof window.IntersectionObserver })`))); throw new Error('자리표시'); });
    check(`${tag} 그림 없는 카드는 자리표시 도형(6장)`, await ev(`document.querySelectorAll('.cg-fig[data-fig="none"] .cg-ph-svg').length === 6`));
    await shot('04-placeholder');
    const errs = c.events.filter((x) => x.method === 'Runtime.exceptionThrown').map((x) => JSON.stringify(x.params).slice(0, 300));
    check(`${tag} 화면 예외 없음`, errs.length === 0, errs.join(' / '));
    await c.cdp('Target.closeTarget', { targetId }).catch(() => {});
  }
}
console.log(summary.join('\n'));
console.log(`통과 ${passes} · 실패 ${fails}`);
chrome.kill();
engine.kill();
server.close();
process.exit(fails ? 1 : 0);
