// 팩 재정리 화면 확인: 실제 패드 웹(app.js)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩(THK·NSK·IKO·SELECTOR·BOOK)에 몰아
// 팩마다 도구 하나를 작업대에서 열어 찍는다(링크 설계는 기본 입력으로 한 번 계산까지). tests/cyl_shots.mjs 와 같은 방식(같은 common/ 도우미).
// 실행: PACK_SHOTS=<캡처 폴더> PACK_DIR=<.odpack 폴더(서명 없는 새 팩)> WB_BRIDGE=<wb_bridge 실행 파일> node crates/pad-app/tests/pack_reorg_shots.mjs   (PACK_SHOTS 가 없으면 찍지 않고 단언만 한다)
// 환경: CHROME_PATH · WB_HOME=<자료 폴더 밑 뿌리>. 자료 격리: 다리의 자료 루트·크롬 프로필은 WB_HOME 아래 새 폴더라 진짜 패드 자료를 열지 않는다. 시험 문서는 지어낸 값만.
import { mkdir, writeFile, mkdtemp } from 'node:fs/promises';
import { readdirSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = join(HERE, '..', 'web');
const OUT = process.env.PACK_SHOTS ?? null;
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/target-reorg-a/release/examples/wb_bridge`;
const PACKS = process.env.PACK_DIR ?? `${TMP}/reorg-out/odpacks`;
const HOMES = process.env.WB_HOME ?? `${TMP}/reorg-out/shots-home`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const W = 1440, H = 1000;
if (OUT) await mkdir(OUT, { recursive: true });
await mkdir(HOMES, { recursive: true });
const packOf = (name) => `${PACKS}/${readdirSync(PACKS).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack'))}`;

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);
let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
process.on('uncaughtException', (e) => { console.log(`오류: ${e.message}`); chrome.kill(); process.exit(1); });

const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
const c = createCdp({ timeoutMs: 30000, untilMs: 20000 });
await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
await c.cdp('Page.enable');
await c.cdp('Runtime.enable');
await c.cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 1, mobile: false });
await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
const ev = (expr) => c.evaluate(expr);
const until = (what, expr, ms) => c.until(what, expr, ms);
const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error('없음: ${sel.replace(/'/g, '')}'); e.click(); return true; })()`);
const shot = async (name) => {
  if (!OUT) return;
  const r = await c.cdp('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(OUT, `${name}.png`), Buffer.from(r.data, 'base64'));
};

const bridge = await startBridge(BRIDGE, await mkdtemp(join(HOMES, 'data-')));
const server = await startServer(WEB, bridge);
for (const f of ['THK', 'NSK', 'IKO', 'SELECTOR', 'BOOK']) await bridge.call('pack_probe', { path: packOf(f) });
await c.cdp('Page.navigate', { url: server.url });
await until('앱 시작', `!!document.querySelector('#new') && !!window.padWbParts`);
for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
await sleep(300);
await click('#new');
await until('새 문서', `document.querySelector('#tabs')?.children.length > 0`);

const closePanel = async () => {
  await ev(`Array.from(document.querySelectorAll('.wb-panel button')).find((b) => b.textContent.trim() === '닫기')?.click()`);
  await until('판 닫힘', `!document.querySelector('.wb-panel')`).catch(() => {});
};
const listTools = () => ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tool .wb-tool-t')).map((e) => e.textContent.trim())`);
const tiles = () => ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).map((e) => e.textContent.trim().replace(/\\s+/g, ' '))`);

// 팩마다 [팩, 종류 칸에 들어 있을 글, 도구 이름]. 종류 칸이 없는 도구는 처음 판에서 바로 보인다.
const CASES = [
  ['THK', '직선 안내', 'LM가이드'],
  ['NSK', '베어링', '베어링'],
  ['IKO', null, 'iko_lmguide'],
  ['SELECTOR', '체인', '체인'],
  ['SELECTOR', '링크1개', '링크 설계'],
];
await click('#parts-open');
await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile, .wb-parts .wb-tool')`);
const kinds = await tiles();
console.log('종류 칸:', JSON.stringify(kinds));
await shot('00-parts-kinds');
await closePanel();
for (const [pack, kind, title] of CASES) {
  if (kind === null) { // 작업대 절이 없는 도구(IKO): 영역 넣기 고르개로 문서에 넣는다
    const n0 = await ev(`document.querySelectorAll('#regions .region.sel').length`);
    await ev(`(() => { const s = document.querySelector('#pick-tool'); s.value = ${JSON.stringify(title)}; s.dispatchEvent(new Event('change')); })()`);
    await until('영역 넣기', `document.querySelectorAll('#regions .region.sel').length === ${n0 + 1}`, 30000);
    await sleep(1500);
    await until('계산 끝', `!document.querySelector('#regions .region.sel:last-of-type .busy')`, 30000).catch(() => {});
    const text = await ev(`Array.from(document.querySelectorAll('#regions .region.sel')).at(-1).innerText`);
    check(`${pack} ${title}: 영역에 글이 있다`, text.length > 30, text.slice(0, 80));
    check(`${pack} ${title}: 이름 풀이 오류 없음`, !/정의되지 않은 이름|팩을 가져오세요|unsupported/.test(text), text.slice(0, 200));
    await ev(`Array.from(document.querySelectorAll('#regions .region.sel')).at(-1).scrollIntoView()`);
    await shot(`${pack}-${title}`);
    continue;
  }
  await click('#parts-open');
  await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile, .wb-parts .wb-tool')`);
  if (!(await ev(`!!document.querySelector('.wb-parts .wb-tool')`))) await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).find((b) => b.textContent.includes(${JSON.stringify(kind)}))?.click()`);
  await until('도구 목록', `!!document.querySelector('.wb-parts .wb-tool')`).catch(() => {});
  const listed = await listTools();
  console.log(pack, '목록', JSON.stringify(listed));
  const found = listed.find((t) => t.includes(title));
  const has = !!found;
  check(`${pack} 의 ${title} 가 부품 판에 보인다`, has, JSON.stringify(listed));
  if (!has) { await closePanel(); continue; }
  await ev(`Array.from(document.querySelectorAll('.wb-tool')).find((b) => b.querySelector('.wb-tool-t')?.textContent === ${JSON.stringify(found)})?.click()`);
  await until('도구 판', `!!document.querySelector('.wb-tool-panel, .wb-work-panel') && !document.querySelector('.wb-parts')`, 40000).catch(async (e) => { console.log('도구 판 대기 실패:', pack, title, (await ev(`Array.from(document.querySelectorAll('[class*=wb-]')).slice(0, 40).map((e) => e.className).join(' | ')`)).slice(0, 800)); throw e; });
  await sleep(1500);
  await until('계산 끝', `!document.querySelector('.wb-work.busy') && !document.querySelector('.wb-panel [aria-busy="true"]')`, 60000).catch(() => {});
  const text = await ev(`document.querySelector('.wb-tool-panel, .wb-work-panel')?.innerText ?? ''`);
  check(`${pack} ${title}: 판에 글이 있다`, text.length > 50, text.slice(0, 80));
  check(`${pack} ${title}: 이름 풀이 오류 없음`, !/정의되지 않은 이름|팩을 가져오세요|unsupported/.test(text), text.slice(0, 200));
  if (title === '링크 설계') check('링크 설계: 후보가 나온다', /후보|candidates|링크/.test(text) && !/pack_limit|연료/.test(text), text.slice(0, 300));
  await shot(`${pack}-${title.replace(/\s+/g, '_')}`);
  await closePanel();
}
// BOOK(설계북 팩): 책 창에서 목차 아홉 부와 '헤르츠' 찾기가 보인다(책 창은 팩 도구 아홉을 부른다)
await click('#book-open');
await until('책 창', `!!document.querySelector('.wb-bookwork') && document.querySelectorAll('.wb-toc-h').length >= 9`, 40000);
await sleep(500);
check('BOOK: 목차가 아홉 부', (await ev(`document.querySelectorAll('.wb-toc > details.wb-toc-part').length`)) === 9);
await ev(`(() => { const s = document.querySelector('.wb-search'); s.value = '헤르츠'; s.dispatchEvent(new Event('input', { bubbles: true })); })()`);
await until('찾은 결과', `!!document.querySelector('.wb-found')`, 40000);
check('BOOK: 헤르츠 찾기에 결과가 있다', /\d+개 찾음/.test(await ev(`document.querySelector('.wb-found').textContent`)));
await shot('BOOK-책_창_찾기');
await closePanel();
bridge.close();
server.close();
c.close();
console.log(`통과 ${passes} · 실패 ${fails}`);
chrome.kill();
process.exit(fails ? 1 : 0);
