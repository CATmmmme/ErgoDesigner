// 실린더 설계 팩(CYL, R0723) 화면 시험·캡처: 실제 패드 웹(app.js)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩 위에서 몰아
// 도구 열 개를 작업대와 문서 카드에서 열어 기본값·역산·매체 전환·부적합을 찍는다. tests/wb_shots.mjs 와 같은 방식(같은 common/ 도우미).
// 실행: CYL_SHOTS=<캡처 폴더> CYL_PACKS=<시험 키로 서명한 .odpack 폴더> node crates/pad-app/tests/cyl_shots.mjs     (CYL_SHOTS 가 없으면 찍지 않고 단언만 한다)
// 환경: WB_BRIDGE=<wb_bridge 실행 파일> · CHROME_PATH · WB_HOME=<자료 폴더 밑 뿌리> · CYL_THEMES=dark,light · CYL_ONLY=<도구 id 쉼표 목록> · CYL_EXPLORE=1(화면 글만 쏟는다)
// 자료 격리: 다리의 자료 루트·크롬 프로필은 WB_HOME 아래 새 폴더라 진짜 패드 자료(app.odyssey.pad)를 열지 않는다. 시험 문서는 지어낸 값만.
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
const OUT = process.env.CYL_SHOTS ?? null;
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/cyl-pack/pad-target/release/examples/wb_bridge`;
const PACKS = process.env.CYL_PACKS ?? `${TMP}/cyl-pack/packs1`;
const HOMES = process.env.WB_HOME ?? `${TMP}/cyl-pack/shots-home`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const THEMES = (process.env.CYL_THEMES ?? 'dark,light').split(',');
const ONLY = process.env.CYL_ONLY ? process.env.CYL_ONLY.split(',') : null;
const EXPLORE = !!process.env.CYL_EXPLORE;
const W = Number(process.env.CYL_W ?? 1440);
const H = Number(process.env.CYL_H ?? 1500);
if (OUT) await mkdir(OUT, { recursive: true });
await mkdir(HOMES, { recursive: true });
const packOf = (name) => `${PACKS}/${readdirSync(PACKS).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack'))}`;

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_DATA_HOME: profile, XDG_CONFIG_HOME: profile, XDG_CACHE_HOME: profile } });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);

let fails = 0, passes = 0;
const rows = [];
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
process.on('uncaughtException', (e) => { console.log(`오류: ${e.message}`); chrome.kill(); process.exit(1); });

async function openPage(w, h = 1000) {
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 30000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  return { c, targetId };
}

const SCENES = JSON.parse(await (await import('node:fs/promises')).readFile(new URL('./cyl_scenes.json', import.meta.url), 'utf8'));

for (const theme of THEMES) {
  const root = await mkdtemp(join(HOMES, `data-${theme}-`));
  const bridge = await startBridge(BRIDGE, root);
  const server = await startServer(WEB, bridge);
  const { c } = await openPage(W, H);
  const ev = (expr) => c.evaluate(expr);
  const until = (what, expr, ms) => c.until(what, expr, ms);
  const click = (sel, nth = 0) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; if (!e) throw new Error('없음: ${sel.replace(/'/g, '')}'); e.click(); return true; })()`);
  const text = (sel) => ev(`Array.from(document.querySelectorAll(${JSON.stringify(sel)})).map((e) => e.textContent.trim().replace(/\\s+/g, ' ')).join('|')`);
  const settle = () => until('눌림 끝', `!document.querySelector('.wb-work.busy') && !document.querySelector('.wb-panel [aria-busy="true"]')`, 20000).catch(() => {});
  const shot = async (name, full = false) => {
    if (!OUT) return;
    const h = full ? Math.min(await c.evaluate('document.documentElement.scrollHeight'), 4200) : 0;
    const r = await c.cdp('Page.captureScreenshot', full ? { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: W, height: h, scale: 1 } } : { format: 'png' });
    await writeFile(join(OUT, `${name}-${theme}.png`), Buffer.from(r.data, 'base64'));
  };

  for (const f of ['BOOK', 'PARTS', 'CYL']) await bridge.call('pack_probe', { path: packOf(f) });
  await c.cdp('Page.navigate', { url: server.url });
  await until('앱 시작', `!!document.querySelector('#new') && !!window.padWbParts`);
  for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
  await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
  await sleep(300);
  await click('#new');
  await until('새 문서', `document.querySelector('#tabs')?.children.length > 0`);
  const regionIds = () => ev(`Array.from(document.querySelectorAll('#regions [data-region-id]')).map((e) => e.dataset.regionId)`);
  const cond = () => ev(`document.querySelector('.wb-tool-panel')?.innerText ?? ''`);
  /** 입력 칸 하나를 화면 조작처럼 바꾼다: 고르기는 보기 값(JSON 글 또는 수 글)에 맞는 option, 수는 글을 쳐서 600 ms 쉼 뒤 확정. */
  const setPin = async (key, v) => {
    const kind = await ev(`(() => { const el = document.querySelector('.wb-tool-panel [data-fk="pin:${key}"]'); if (!el) return 'none'; if (el.tagName === 'SELECT') { const want = [${JSON.stringify(JSON.stringify(v))}, String(${JSON.stringify(v)})]; const o = Array.from(el.options).find((x) => want.includes(x.value)); if (!o) return 'no-option'; el.value = o.value; el.dispatchEvent(new Event('change', { bubbles: true })); return 'select'; } el.focus(); el.value = String(${JSON.stringify(v)}); el.dispatchEvent(new Event('input', { bubbles: true })); return 'input'; })()`);
    check(`${theme} 입력 ${key} 를 바꿀 수 있다`, kind === 'select' || kind === 'input', `${key}=${v}: ${kind}`);
    await sleep(kind === 'input' ? 900 : 450);
    await settle();
    await sleep(200);
  };
  /** 지금 보이는 입력 칸 이름표(숨김 칸 제외) — show_when 이 먹는지 본다. */
  const visibleFields = () => ev(`Array.from(document.querySelectorAll('.wb-tool-panel .wb-field')).filter((l) => !l.hidden && l.checkVisibility()).map((l) => l.querySelector('[data-fk]')?.dataset.fk.slice(4))`);
  /** 겹침·잘림 재기(wb_shots measure 와 같은 눈금 — 가로로 창 밖·글자가 잘리는 상자). */
  const measure = (rootSel) => ev(`(() => { const root = document.querySelector(${JSON.stringify(rootSel)}); if (!root) return { err: '뿌리 없음' }; const vw = document.documentElement.clientWidth; const out = [];
    for (const e of root.querySelectorAll('*')) { const r = e.getBoundingClientRect(); if (!r.width || !r.height || e.closest('[hidden], .sel-head') || !e.checkVisibility()) continue; const cs = getComputedStyle(e);
      if (r.right > vw + 1 || r.left < -1) out.push('창 밖:' + e.tagName + '.' + String(e.className).split(' ')[0] + ':' + (e.textContent || '').trim().slice(0, 20));
      if (e.scrollWidth > e.clientWidth + 1 && ['hidden', 'clip'].includes(cs.overflowX) && e.clientWidth > 0 && cs.textOverflow !== 'ellipsis' && !['SVG', 'svg', 'CANVAS'].includes(e.tagName)) out.push('잘림:' + e.tagName + '.' + String(e.className).split(' ')[0] + ':' + (e.textContent || '').trim().slice(0, 20)); }
    return { n: out.length, ex: out.slice(0, 5) }; })()`);

  /** 도구 하나의 장면들. scenes: [{name, set: [[key, 값], …]}] — 앞 장면의 입력 위에 쌓인다(name 이 'reset' 으로 시작하면 먼저 기본값으로 돌린다). */
  const run = async (tool, title, scenes) => {
    if (ONLY && !ONLY.includes(tool)) return;
    const before = new Set(await regionIds());
    await click('#parts-open');
    await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile, .wb-parts .wb-tool')`);
    if (!(await ev(`!!document.querySelector('.wb-parts .wb-tool')`))) await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).find((b) => b.textContent.includes('실린더'))?.click()`);
    await until('도구 목록', `!!document.querySelector('.wb-parts .wb-tool')`);
    await ev(`Array.from(document.querySelectorAll('.wb-tool')).find((b) => b.querySelector('.wb-tool-t')?.textContent === ${JSON.stringify(title)})?.click()`);
    await until('도구 판', `!!document.querySelector('.wb-tool-panel .wb-cand') && !document.querySelector('.wb-parts')`);
    await sleep(500);
    await settle();
    const id = (await regionIds()).find((x) => !before.has(x));
    const rec = { tool, title, id, scenes: [] };
    let n = 0;
    for (const sc of scenes) {
      n += 1;
      if (/^reset/.test(sc.name)) { // 지금 입력을 모두 기본값으로: 핀 지우기 = 고르기는 '기본', 수는 빈 칸
        await ev(`(() => { for (const el of document.querySelectorAll('.wb-tool-panel [data-fk]')) { if (el.tagName === 'SELECT') { el.value = ''; el.dispatchEvent(new Event('change', { bubbles: true })); } else if (el.value) { el.value = ''; el.dispatchEvent(new Event('input', { bubbles: true })); } } })()`);
        await sleep(1000);
        await settle();
      }
      for (const [k, v] of sc.set ?? []) await setPin(k, v);
      const text = await cond();
      const fields = await visibleFields();
      const m = await measure('.wb-tool-panel');
      const err = await ev(`document.querySelector('.wb-tool-panel .wb-state')?.textContent ?? ''`);
      rec.scenes.push({ n, name: sc.name, 보이는_칸: fields, 잘림: m, 오류줄: err, 글: text });
      await shot(`${tool}-${String(n).padStart(2, '0')}-${sc.name}`);
      if (sc.expect) check(`${theme} ${tool} ${sc.name}: ${sc.expect}`, new RegExp(sc.expect).test(text), text.slice(text.indexOf('계산') , text.indexOf('계산') + 400).replace(/\n+/g, ' | '));
      check(`${theme} ${tool} ${sc.name}: 이름·단위 풀이 오류 없음`, !/정의되지 않은 이름|단위/.test(err) && !/정의되지 않은 이름/.test(text), (err + ' | ' + text).slice(0, 200));
      if (sc.hide) for (const k of sc.hide) check(`${theme} ${tool} ${sc.name}: ${k} 칸이 숨음(show_when)`, !fields.includes(k), JSON.stringify(fields));
      if (sc.show) for (const k of sc.show) check(`${theme} ${tool} ${sc.name}: ${k} 칸이 보임`, fields.includes(k), JSON.stringify(fields));
      if (m.n) check(`${theme} ${tool} ${sc.name}: 창 밖·잘림 0`, false, JSON.stringify(m.ex));
      // 그림 없는 계산 도구: 오른쪽 빈 칸을 접어 결과가 그 폭을 쓴다
      const side = await ev(`(() => { const s = document.querySelector('.wb-tool-panel .wb-side'); const c = document.querySelector('.wb-tool-panel .wb-cand'); return { shown: !!s && getComputedStyle(s).display !== 'none', cand: c ? Math.round(c.getBoundingClientRect().width) : 0 }; })()`);
      check(`${theme} ${tool} ${sc.name}: 빈 오른쪽 칸이 접힘`, !side.shown && side.cand > 700, JSON.stringify(side));
    }
    // 문서 카드: 닫은 뒤 '자세히'·'입력' 접힘을 펼쳐 찍고, 다시 '바꾸기' 로 연다
    await click('.wb-tool-panel .wb-head .primary');
    await until('판 닫힘', `!document.querySelector('.wb-panel')`);
    await sleep(500);
    await ev(`document.querySelectorAll('[data-region-id="${id}"] details').forEach((d) => { d.open = true; })`);
    await sleep(300);
    rec.카드 = await ev(`document.querySelector('[data-region-id="${id}"]').innerText`);
    rec.카드_잘림 = await measure(`[data-region-id="${id}"]`);
    await ev(`document.querySelector('[data-region-id="${id}"]').scrollIntoView()`);
    if (OUT) {
      const box = await ev(`(() => { const r = document.querySelector('[data-region-id="${id}"]').getBoundingClientRect(); return { x: Math.max(0, r.left - 8), y: Math.max(0, r.top + scrollY - 8), width: Math.min(r.width + 16, ${W}), height: Math.min(r.height + 16, 3000) }; })()`);
      const r = await c.cdp('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...box, scale: 1 } });
      await writeFile(join(OUT, `${tool}-card-${theme}.png`), Buffer.from(r.data, 'base64'));
    }
    rows.push(rec);
  };

  await click('#parts-open');
  await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile, .wb-parts .wb-tool')`);
  await shot('00-parts-kinds');
  await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).find((b) => b.textContent.includes('실린더'))?.click()`);
  await until('도구 목록', `!!document.querySelector('.wb-parts .wb-tool')`);
  const listed = await text('.wb-parts .wb-tool .wb-tool-t');
  await shot('01-cyl-tools');
  check(`${theme} 실린더 종류에 도구 열 개`, listed.split('|').length === 10, listed);
  await ev(`Array.from(document.querySelectorAll('.wb-panel button')).find((b) => b.textContent.trim() === '닫기')?.click()`);
  await until('판 닫힘', `!document.querySelector('.wb-panel')`).catch(() => {});

  const S = SCENES;
  for (const [tool, title, scenes] of S) await run(tool, title, scenes);
  if (OUT) await writeFile(join(OUT, `summary-${theme}.json`), JSON.stringify(rows, null, 1));
  bridge.close();
  server.close();
  c.close();
}
console.log(`통과 ${passes} · 실패 ${fails}`);
chrome.kill();
process.exit(fails ? 1 : 0);
