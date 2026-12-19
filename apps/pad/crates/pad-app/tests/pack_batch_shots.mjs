// 팩 여러 개 한 번에 넣고 빼기 화면 확인: 실제 패드 웹(app.js)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 팩(THK·NSK·IKO·SELECTOR·BOOK)에 몰아
// 파일 여러 개 가져오기(확인 한 번 → 결과 목록) · 깨진 파일이 섞인 묶음 · 빈 폴더 · 칸 고르기로 한 번에 빼기 · 폴더에서 넣기를 하고, 사용자 동작 횟수를 센다.
// 실행: PACK_SHOTS=<캡처 폴더> PACK_DIR=<.odpack 폴더(서명 없는 새 팩)> WB_BRIDGE=<wb_bridge 실행 파일> node crates/pad-app/tests/pack_batch_shots.mjs   (PACK_SHOTS 가 없으면 찍지 않고 단언만 한다)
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
  await sleep(500); // 판이 나타나는 움직임이 끝난 뒤에 찍는다
  if (!OUT) return;
  const r = await c.cdp('Page.captureScreenshot', { format: 'png' });
  await writeFile(join(OUT, `${name}.png`), Buffer.from(r.data, 'base64'));
};

const bridge = await startBridge(BRIDGE, await mkdtemp(join(HOMES, 'data-')));
const server = await startServer(WEB, bridge);
await c.cdp('Page.navigate', { url: server.url });
await until('앱 시작', `!!document.querySelector('#new') && !!window.padWbParts`);
for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
await sleep(300);
await click('#new');
await until('새 문서', `document.querySelector('#tabs')?.children.length > 0`);


const WORK = await mkdtemp(join(HOMES, 'batch-'));
const junk = join(WORK, 'junk.odpack');
await writeFile(junk, 'not a pack');
const emptyDir = join(WORK, 'empty');
await mkdir(emptyDir);
const all = ['THK', 'NSK', 'IKO', 'SELECTOR', 'BOOK'];
const steps = [];
const step = (scene, what) => steps.push([scene, what]);
const stepsOf = (scene) => steps.filter((s) => s[0] === scene).length;
const rows = (sel) => ev(`Array.from(document.querySelectorAll(${JSON.stringify(sel)})).map((r) => r.dataset.status + ':' + r.querySelector('th').textContent.trim())`);
const native = () => ev(`document.querySelector('.wb-shot-native')?.innerText ?? ''`);
const closePanel = async () => {
  await ev(`Array.from(document.querySelectorAll('.wb-panel button')).find((b) => b.textContent.trim() === '닫기')?.click()`);
  await until('판 닫힘', `!document.querySelector('.wb-panel')`).catch(() => {});
};

// ---- 장면 1: 다섯 팩을 한 번에(서명이 없는 팩이라 확인 창 없이 바로 들어감) ----
await ev(`window.__packPaths = ${JSON.stringify(all.map(packOf))}`);
await click('#pack-import'); step(1, '띠의 팩 가져오기');
step(1, '파일 대화상자에서 다섯 개 고르기(대역)');
await until('결과 판', `!!document.querySelector('.wb-packresult')`);
check('장면 1: 서명 없는 팩은 확인 창·만든 이 묻기 없이 들어감', !(await ev(`!!document.querySelector('.wb-shot-native')`)) && !/처음 보는 만든 이/.test(await native()));
check('장면 1: 결과 목록에 다섯 줄이 모두 넣음', JSON.stringify((await rows('.wb-packresult tbody tr')).sort()) === JSON.stringify(all.map((n) => `installed:${packOf(n).split('/').pop()}`).sort()), JSON.stringify(await rows('.wb-packresult tbody tr')));
check('장면 1: 한 줄 알림', /팩 5개를 넣었습니다/.test(await ev('document.body.innerText')));
await shot('batch-1-result');
await closePanel();

// ---- 장면 2: 깨진 파일 + 이미 있는 팩 + 새 팩 한 개를 같이: 한 줄만 실패, 나머지는 그대로 처리 ----
await bridge.call('pack_remove_many', { names: ['BOOK'] });
await ev(`window.__packPaths = ${JSON.stringify([junk, packOf('THK'), packOf('BOOK')])}`);
await click('#pack-import'); step(2, '띠의 팩 가져오기'); step(2, '파일 대화상자에서 고르기(대역)');
await until('결과 판', `!!document.querySelector('.wb-packresult')`);
const mixed = await rows('.wb-packresult tbody tr');
check('장면 2: 깨진 파일만 못 넣음, 이미 있는 THK 는 그대로, BOOK 은 넣음', mixed.some((r) => r.startsWith('failed:junk')) && mixed.some((r) => r.startsWith('unchanged:THK')) && mixed.some((r) => r.startsWith('installed:BOOK')), JSON.stringify(mixed));
const junkNote = await ev(`(() => { const tr = Array.from(document.querySelectorAll('.wb-packresult tbody tr')).find((r) => r.dataset.status === 'failed'); const d = tr && tr.querySelector('details'); return JSON.stringify({ note: tr ? tr.lastElementChild.firstChild.textContent : '', open: d ? d.open : null, detail: d ? d.querySelector('code').textContent : '' }); })()`);
const jn = JSON.parse(junkNote);
check('장면 2: 팩 파일이 아닌 까닭은 쉬운 말, 영어 원인은 접힌 자세히 안에만', jn.note === '팩 파일이 아니에요(.odpack 이 아니거나 깨졌어요)' && jn.open === false && jn.detail.length > 0 && !/[A-Za-z]{4,}/.test(jn.note.replace('odpack', '')), junkNote);
check('장면 2: 확인 창 없이 끝남(서명 없는 팩은 믿음을 묻지 않음)', !(await ev(`!!document.querySelector('.wb-shot-native')`)));
await shot('batch-2-mixed');
await closePanel();

// ---- 장면 3: 빈 폴더 ----
await ev(`window.__packFolder = ${JSON.stringify(emptyDir)}`);
await click('#pack-list');
await until('팩 목록', `!!document.querySelector('[data-fk="import-folder"]')`);
await click('[data-fk="import-folder"]');
await until('빈 폴더 알림', `/\\.odpack 팩 파일이 없습니다/.test(document.body.innerText)`);
check('장면 3: 빈 폴더는 안내만 하고 팩은 그대로 다섯', JSON.parse(await ev(`window.__TAURI__.core.invoke('pack_list').then(JSON.stringify)`)).length === 5);

// ---- 장면 4: 칸 고르기 → 한 번에 빼기(모두 고르기 + 빼기 + 확인) ----
await shot('batch-3-list');
await click('[data-fk="pick-all"]'); step(4, '팩 목록 열기'); step(4, '모두 고르기');
await ev(`document.querySelector('[data-fk="remove-picked"]').disabled === false`);
await shot('batch-4-picked');
await click('[data-fk="remove-picked"]'); step(4, '고른 것 빼기');
check('장면 4: 첫 누름은 확인만(아직 안 뺌)', JSON.parse(await ev(`window.__TAURI__.core.invoke('pack_list').then(JSON.stringify)`)).length === 5 && /정말 빼기/.test(await ev(`document.querySelector('[data-fk="remove-picked"]').textContent`)));
await shot('batch-4-confirm');
await click('[data-fk="remove-picked"]'); step(4, '정말 빼기');
await until('다 빠짐', `/넣은 팩이 없습니다/.test(document.body.innerText)`);
check('장면 4: 다섯 팩이 한 번에 빠짐', JSON.parse(await ev(`window.__TAURI__.core.invoke('pack_list').then(JSON.stringify)`)).length === 0);
await shot('batch-4-empty');

// ---- 장면 5: 폴더에서 넣기(목록 판의 단추) ----
await ev(`window.__packFolder = ${JSON.stringify(PACKS)}`);
const inFolder = readdirSync(PACKS).filter((f) => f.endsWith('.odpack')).length;
await click('[data-fk="import-folder"]'); step(5, '폴더에서 넣기'); step(5, '폴더 대화상자에서 고르기(대역)');
await until('결과 판', `!!document.querySelector('.wb-packresult')`);
const folderRows = await rows('.wb-packresult tbody tr');
check('장면 5: 폴더 안 팩이 모두 들어감', folderRows.length === inFolder && folderRows.every((r) => r.startsWith('installed:')), JSON.stringify(folderRows));
await shot('batch-5-folder-result');

console.log(JSON.stringify({ steps: { 다섯팩_한꺼번에_넣기: stepsOf(1), 깨진_파일_섞인_묶음: stepsOf(2), 다섯팩_한꺼번에_빼기: stepsOf(4), 폴더에서_넣기: stepsOf(5) } }));
console.log(`통과 ${passes} · 실패 ${fails}`);
server.close(); bridge.close(); chrome.kill();
process.exit(fails ? 1 : 0);
