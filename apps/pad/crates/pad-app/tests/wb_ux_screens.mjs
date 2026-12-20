// 작업대 사용성 화면 시험·캡처(R0752 감사 묶음 C — 지적 3·4·6·12·19·20·22·제조사 표지): 실제 패드 웹(app.js)을 실제 Rust 명령(examples/wb_bridge.rs)과
// 실제 wasm 팩 위에서 몰아, THK LM 가이드·볼나사, NSK 베어링, IKO LM 가이드 작업대와 MISUMI 리니어 수명·실린더 추력 계산 작업대를 폭 1440·997·640, 어둡게·밝게로 연다.
// 실행: WB_BRIDGE=<wb_bridge> UX_PACKS=<.odpack 폴더[:폴더…]> [UX_SHOTS=<캡처 폴더>] [UX_WEB=<web 폴더>] [UX_TAG=after] [UX_ASSERT=0] node crates/pad-app/tests/wb_ux_screens.mjs
//   UX_WEB 로 고치기 전 web/ 을 주고 UX_ASSERT=0 이면 단언 없이 '전' 캡처만 찍는다. UX_MATRIX=dark:1440,light:640 처럼 줄일 수 있다.
// 자료 격리: 다리 자료 루트·크롬 프로필은 UX_HOME(기본 ~/ergo-tmp/ux-screens-home) 아래 새 폴더 — 진짜 패드 자료를 열지 않는다.
import { mkdir, writeFile, mkdtemp } from 'node:fs/promises';
import { readdirSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const WEB = process.env.UX_WEB ?? join(HERE, '..', 'web');
const BRIDGE = process.env.WB_BRIDGE ?? `${HOME}/ergo-tmp/target-board-sel/release/examples/wb_bridge`;
const PACKS = (process.env.UX_PACKS ?? `${HOME}/ergo-tmp/ux-pack/packs`).split(':');
const OUT = process.env.UX_SHOTS ?? null;
const TAG = process.env.UX_TAG ?? 'after';
const ASSERT = process.env.UX_ASSERT !== '0';
const HOMES = process.env.UX_HOME ?? `${HOME}/ergo-tmp/ux-screens-home`; // 한 번 다 돌면 약 2.3 GB(크롬 프로필·다리 자료) — tmpfs(/tmp) 말고 디스크에
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const MATRIX = (process.env.UX_MATRIX ?? 'dark:1440,dark:997,dark:640,light:1440,light:997,light:640').split(',').map((s) => s.split(':'));
if (OUT) await mkdir(OUT, { recursive: true });
await mkdir(HOMES, { recursive: true });

// [태그, 부품 종류 타일, 제조사를 뗀 도구 이름, 제조사(표지·부제 어디든 줄 글에 든다), 고르기 도구인가]
// 팩 47df1d1cb468 부터 도구 제목에 제조사가 없다 — 'LM 가이드 선정기'(IKO)·'LM가이드 선정기'(THK), '볼스크류 선정기'(KSS·THK)를 제조사로 가른다.
const TOOLS = [
  ['thk-lm', '직선 안내', 'LM가이드 선정기', 'THK', true],
  ['thk-bs', '볼나사·액추에이터', '볼스크류 선정기', 'THK', true],
  ['nsk-brg', '베어링', '베어링 선정기', 'NSK', true],
  ['iko-lm', '직선 안내', 'LM가이드 선정기', 'IKO', true],
  ['misumi-ll', '직선 안내', '리니어 시스템 수명', 'MISUMI', false],
  ['cyl-force', '실린더', '실린더 추력', null, false],
];

const profile = await mkdtemp(join(HOMES, 'uxc-chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);
process.on('uncaughtException', (e) => { console.log(`오류: ${e.message}`); chrome.kill(); process.exit(1); });

let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (!ASSERT) return; if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };

// 후보 표 재기: 판정 열(첫 줄에 상태 칩이 든 열)·'고르기'가 표 상자 안에 보이는가, 칸 글, 정렬 단추, 딱 맞음·기본값 가정·먼저 넣기 안내
const CAND = `(() => {
  const s = document.querySelector('.wb-cand .wb-scroll'); if (!s) return null;
  const sr = s.getBoundingClientRect();
  const t = s.querySelector('table'); const ths = [...t.querySelectorAll('thead th')];
  const row = t.querySelector('tbody tr');
  const tds = row ? [...row.children] : [];
  const inBox = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.left >= sr.left - 1 && r.right <= sr.right + 1; };
  const verdictIdx = tds.map((td, i) => (td.querySelector('.chip') ? i : -1)).filter((i) => i >= 0);
  const pick = row && [...row.querySelectorAll('button')].find((b) => b.textContent.trim() === '고르기');
  const vis = (q) => { const e = document.querySelector(q); return e && !e.hidden && e.getBoundingClientRect().height > 0 ? e.innerText.replace(/\\s+/g, ' ').trim() : null; };
  return {
    boxW: Math.round(sr.width), tableW: Math.round(t.getBoundingClientRect().width), scrollW: s.scrollWidth, clientW: s.clientWidth,
    heads: ths.map((h) => h.textContent.trim().replace(/\\s+/g, ' ')),
    verdicts: verdictIdx.length, verdictHidden: verdictIdx.filter((i) => ths[i] && !inBox(ths[i])).map((i) => ths[i].textContent.trim()),
    verdictText: verdictIdx.map((i) => tds[i].innerText.trim()),
    pickVisible: pick ? inBox(pick) : null,
    sorts: document.querySelectorAll('.wb-cand .wb-sort').length,
    best: vis('.wb-cand .wb-best'), assume: vis('.wb-cand .wb-assume'), lead: vis('.wb-cand .wb-lead'),
    rows: t.querySelectorAll('tbody tr').length,
    expo: [...t.querySelectorAll('tbody td')].map((td) => td.innerText).filter((x) => /\d[eE][+-]?\d/.test(x)).slice(0, 3), // 지수꼴이 남은 칸(R0752 2차 숫자 꼴)
    grids: [...document.querySelectorAll('.wb-work-panel .wb-cond .sel-grid-box')].filter((b) => b.checkVisibility()).map((b) => [...b.querySelectorAll('th.sel-grid-col')].filter((h) => h.checkVisibility()).map((h) => h.textContent)),
    pageOverflow: document.documentElement.scrollWidth > innerWidth + 1,
  };
})()`;
// 작업대를 닫은 뒤 판 카드(문서 영역): 입력칸이 보이는가, 증빙 줄에 칸과 겹치는 '입력 N개(기본값) 보기' 가 없는가(R0752 2차), 지수꼴이 남았는가
// 캡처용: 판을 굴려(휠 — 판의 이동 손짓) 그 카드를 판 왼쪽 위로 데려온다. 카드가 화면 밖이면 찍은 그림에 안 보이므로.
const PAN_TO = (title) => `(() => {
  const r = [...document.querySelectorAll('.region.sel')].filter((e) => (e.querySelector('.sel-top')?.textContent || '').includes(${JSON.stringify(title)})).pop();
  const card = r?.closest('.bd-card'), pane = card?.closest('.bd-view'); if (!pane) return false;
  const c = card.getBoundingClientRect(), p = pane.getBoundingClientRect();
  pane.dispatchEvent(new WheelEvent('wheel', { deltaX: c.left - p.left - 40, deltaY: c.top - p.top - 40, bubbles: true, cancelable: true }));
  return true;
})()`;
const CARD = (title) => `(() => {
  const r = [...document.querySelectorAll('.region.sel')].filter((e) => (e.querySelector('.sel-top')?.textContent || '').includes(${JSON.stringify(title)})).pop(); if (!r) return null;
  const vis = [...r.querySelectorAll('.sel-form .sel-in')].filter((i) => i.checkVisibility());
  return { inputs: vis.length, fold: /입력 \d+개\(기본값\) 보기/.test(r.textContent), expo: (r.innerText.match(/\d\.\d+[eE][+-]?\d+/g) || []).slice(0, 3), change: !!r.querySelector('.wb-change') };
})()`;
// 계산 작업대: 그림 → 입력 → 결과 요약 → 긴 목록 차례(위끝 y), 결과 줄과 판정 칩의 거리
const CALC = `(() => {
  const p = document.querySelector('.wb-tool-panel'); if (!p) return null;
  const top = (q) => { const e = p.querySelector(q); if (!e || e.hidden) return null; const r = e.getBoundingClientRect(); return r.height > 0 ? Math.round(r.top) : null; };
  const fig = p.querySelector('.wb-toolfig, .wb-figbox');
  const r0 = p.querySelector('.sel-more-body .sel-table tr.sel-item');
  let chipGap = null;
  if (r0) { const name = r0.querySelector('td'); const chip = r0.querySelector('.chip'); if (name && chip) chipGap = Math.round(chip.getBoundingClientRect().left - name.getBoundingClientRect().right); }
  return { fig: fig ? top(fig.classList.contains('wb-toolfig') ? '.wb-toolfig' : '.wb-figbox') : null, figInSide: !!p.querySelector('.wb-side .wb-figbox'),
    input: top('.wb-cond input, .wb-cond select, .wb-field input, .wb-field select'), kpis: top('.sel-kpis'), more: top('.sel-more'), chipGap, pageOverflow: document.documentElement.scrollWidth > innerWidth + 1 };
})()`;
// 도식 옆 칸(감사 지적 8): 도식(부품 .wb-fig3d · 계산 .wb-toolfig)과 조건 칸의 왼쪽·위·오른쪽 끝
const BESIDE = `(() => {
  const box = (q) => { const e = document.querySelector('.wb-work-panel ' + q); if (!e || e.hidden) return null; const r = e.getBoundingClientRect(); return r.height > 0 ? { l: Math.round(r.left), t: Math.round(r.top), r: Math.round(r.right), b: Math.round(r.bottom) } : null; };
  return { fig: box('.wb-fig3d') || box('.wb-toolfig'), cond: box('.wb-cond'), cand: box('.wb-cand') };
})()`;
// 도식 이름표가 화면에서 몇 px 인가(가장 작은 것)
const LABEL = `(() => {
  const svg = document.querySelector('.wb-work-panel .wb-fig3d svg.mf-svg'); if (!svg) return null; // 뒤 문서 영역의 그림이 아니라 작업대 것
  const vb = svg.viewBox?.baseVal; const r = svg.getBoundingClientRect(); if (!vb || !vb.height || !r.height) return null;
  const k = Math.min(r.width / vb.width, r.height / vb.height);
  const fs = [...svg.querySelectorAll('.si-tag text, text')].map((t) => parseFloat(getComputedStyle(t).fontSize)).filter((x) => x > 0);
  return fs.length ? { minPx: +(Math.min(...fs) * k).toFixed(1), svgH: Math.round(r.height) } : null;
})()`;

const log = {};
for (const [theme, wStr] of MATRIX) {
  const w = Number(wStr);
  const root = await mkdtemp(join(HOMES, 'uxc-data-'));
  const bridge = await startBridge(BRIDGE, root);
  for (const dir of PACKS) for (const f of readdirSync(dir).filter((x) => x.endsWith('.odpack'))) await bridge.call('pack_probe', { path: `${dir}/${f}` });
  const server = await startServer(WEB, bridge);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable'); await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: 1000, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  await c.cdp('Page.navigate', { url: server.url });
  await c.until('시작', `!!document.querySelector('#new') && !!document.querySelector('#parts-open')`);
  await sleep(1500);
  const ev = (e) => c.evaluate(e);
  await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
  const shot = async (name) => {
    if (!OUT) return;
    const r = await c.cdp('Page.captureScreenshot', { format: 'png' });
    await writeFile(join(OUT, `${TAG}-${theme}-${w}-${name}.png`), Buffer.from(r.data, 'base64'));
  };
  const settle = () => c.until('눌림 끝', `!document.querySelector('.wb-work.busy') && !document.querySelector('.wb-panel [aria-busy="true"]')`, 20000).catch(() => {});
  const closePanel = async () => { await ev(`[...document.querySelectorAll('.wb-panel button, .wb-work-panel button')].find((b) => b.textContent.trim() === '취소')?.click()`); await sleep(800); await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(400); };
  const key = `${theme}-${w}`;
  const m = (log[key] = {});

  // 문서 없이 부품 넣기(지적 19): 새 문서를 만들고 이어 간다 — 알림 대신
  await ev(`document.querySelector('#parts-open').click()`); await sleep(1800);
  m.parts = await ev(`(() => ({ search: !!document.querySelector('.wb-parts-q'), tiles: [...document.querySelectorAll('.wb-tile')].map((b) => b.innerText.replace(/\\s+/g, ' ').trim()), note: (document.querySelector('.wb-panel .wb-note, .wb-panel .wb-hint')?.innerText || '').trim().slice(0, 120) }))()`);
  await shot('parts-tiles');
  check(`${key} 부품 넣기 찾기 칸`, m.parts.search);
  check(`${key} 타일 부제에 내부 이름 없음`, m.parts.tiles.length > 0 && !m.parts.tiles.some((t) => /\b(CYL|LINK|HANDBOOK)\b/.test(t)), JSON.stringify(m.parts.tiles));
  if (m.parts.search) {
    await ev(`(() => { const q = document.querySelector('.wb-parts-q'); q.value = 'THK 가이드'; q.dispatchEvent(new Event('input', { bubbles: true })); })()`); await sleep(600);
    m.partsSearch = await ev(`[...document.querySelectorAll('.wb-tool')].map((b) => ({ maker: b.querySelector('.wb-maker')?.textContent.trim() ?? null, t: b.querySelector('.wb-tool-t')?.textContent.trim() ?? b.innerText.trim() }))`);
    await shot('parts-search');
    check(`${key} 찾기 'THK 가이드' 는 THK 도구만`, m.partsSearch.length > 0 && m.partsSearch.every((x) => x.maker === 'THK'), JSON.stringify(m.partsSearch));
    check(`${key} 제조사 표지가 제목에 겹치지 않음`, m.partsSearch.every((x) => !x.t.startsWith('THK')), JSON.stringify(m.partsSearch));
    await ev(`(() => { const q = document.querySelector('.wb-parts-q'); q.value = ''; q.dispatchEvent(new Event('input', { bubbles: true })); })()`); await sleep(400);
  }
  await closePanel();
  // 고치기 전 판은 문서 없이 부품 넣기를 열지 못한다(알림만) — 새 판을 열고 이어 간다(전·후 같은 장면을 찍으려고)
  if (!m.parts.tiles.length) { await ev(`document.querySelector('#new').click()`); await sleep(2000); }

  // 같은 이름 다른 제조사 도구가 목록에서 표지로 갈리는가(볼나사 타일의 '볼스크류 선정기' KSS·THK)
  await ev(`document.querySelector('#parts-open').click()`); await sleep(1500);
  await ev(`[...document.querySelectorAll('.wb-tile')].find((b) => b.textContent.includes('볼나사·액추에이터'))?.click()`); await sleep(1200);
  m.sameName = await ev(`[...document.querySelectorAll('.wb-tool')].map((b) => ({ maker: b.querySelector('.wb-maker')?.textContent.trim() ?? null, t: (b.querySelector('.wb-tool-t') ?? b).innerText.trim().split('\\n')[0] })).filter((x) => x.t === '볼스크류 선정기' || x.t.endsWith(' 볼스크류 선정기'))`);
  await shot('parts-ballscrew');
  check(`${key} 부품 넣기: '볼스크류 선정기' 둘이 제조사 표지로 갈림`, m.sameName.length >= 2 && new Set(m.sameName.map((x) => x.maker)).size === m.sameName.length && m.sameName.every((x) => x.maker), JSON.stringify(m.sameName));
  await closePanel();

  for (const [tag, tile, title, maker, pick] of TOOLS) {
    await ev(`document.querySelector('#parts-open').click()`); await sleep(1500);
    await ev(`[...document.querySelectorAll('.wb-tile')].find((b) => b.textContent.includes(${JSON.stringify(tile)}))?.click()`); await sleep(1200);
    const found = await ev(`(() => { const b = [...document.querySelectorAll('.wb-tool')].find((b) => { const t = b.innerText.replace(/\\s+/g, ' '); return t.includes(${JSON.stringify(title)}) && (${JSON.stringify(maker)} === null || t.includes(${JSON.stringify(maker)})) && !t.includes('액추에이터'); }); b?.click(); return !!b; })()`);
    if (!found) { m[tag] = { missing: true }; check(`${key} ${tag} 도구 찾기`, false); await closePanel(); continue; }
    await sleep(4000); await settle(); await sleep(1500);
    // 문서 없이 넣었으면 새 문서가 열렸는가(첫 번째 도구만 문서 없는 상태)
    if (tag === 'thk-lm') { m.docAfterInsert = await ev(`!!document.querySelector('.wb-work-panel') || !!document.querySelector('.region, [data-region]')`); check(`${key} 문서 없이 부품 넣기가 작업대로 이어짐`, m.docAfterInsert); }
    await shot(`wb-${tag}`);
    const r = (m[tag] = {});
    if (pick) {
      r.open = await ev(CAND);
      if (tag === 'nsk-brg') r.label = await ev(LABEL);
      if (!ASSERT) { // 고치기 전: 검토 묶음을 손으로 켠 모습도 찍는다(감사 run_wb.mjs 와 같은 손)
        const sw = await ev(`(() => { const s = [...document.querySelectorAll('.wb-cond .wb-switch input, .wb-cond input[type=checkbox], .wb-cond [role=switch]')].filter((e) => !e.checked && e.getAttribute('aria-checked') !== 'true'); s.forEach((x) => x.click()); return s.length; })()`);
        if (sw) { await sleep(4000); await settle(); r.checks = await ev(CAND); await shot(`wb-${tag}-checks`); }
      } else {
        const o = r.open;
        check(`${key} ${tag} 열자마자 판정 열(지적 4)`, o && o.verdicts > 0, JSON.stringify(o?.heads));
        check(`${key} ${tag} 판정 칸이 값을 보임(지적 6)`, o && o.verdictText.some((t) => /\d/.test(t)), JSON.stringify(o?.verdictText));
        check(`${key} ${tag} 기본값 가정 표시`, o && !!o.assume, JSON.stringify(o?.assume));
        check(`${key} ${tag} 정렬 단추`, o && o.sorts > 0);
        check(`${key} ${tag} 후보 표에 지수꼴 없음(R0752 2차 숫자 꼴)`, o && o.expo.length === 0, JSON.stringify(o?.expo));
        if (tag === 'iko-lm') check(`${key} ${tag} 작업대 반복 칸은 줄×열 표(R0752 2차 — 문서 영역과 같은 grids)`, o && o.grids.length > 0 && o.grids.every((cols) => cols.length >= 2), JSON.stringify(o?.grids));
        if (w >= 997) {
          check(`${key} ${tag} 판정 열이 표 상자 안(지적 3)`, o && o.verdictHidden.length === 0, JSON.stringify(o?.verdictHidden));
          check(`${key} ${tag} 고르기가 표 상자 안(지적 3)`, o && o.pickVisible === true, JSON.stringify({ boxW: o?.boxW, tableW: o?.tableW }));
        }
        check(`${key} ${tag} 화면 가로 넘침 없음`, o && !o.pageOverflow);
        const bs = (r.beside = await ev(BESIDE));
        if (bs.fig && w >= 1100) check(`${key} ${tag} 도식 옆에 조건(지적 8)`, bs.cond && bs.cond.l >= bs.fig.r - 1 && Math.abs(bs.cond.t - bs.fig.t) <= 2 && bs.cand.t >= bs.fig.b - 1, JSON.stringify(bs));
        if (bs.fig && w <= 640) check(`${key} ${tag} 좁으면 도식 → 조건 → 후보 위에서 아래로`, bs.cond && bs.fig.b <= bs.cond.t + 1 && bs.cond.b <= bs.cand.t + 1, JSON.stringify(bs));
        if (tag === 'nsk-brg') {
          check(`${key} NSK 도식 이름표 ≥ 9.5px(지적 20)`, r.label && r.label.minPx >= 9.5, JSON.stringify(r.label));
          check(`${key} NSK 먼저 넣을 칸 안내(지적 20)`, o && !!o.lead, JSON.stringify(o?.lead));
        }
        // 판정 열 머리를 누르면 오름차순 → 내림차순
        const sortBy = await ev(`(() => { const b = document.querySelector('.wb-cand th.wb-c-check .wb-sort'); if (!b) return null; b.click(); return b.dataset.fk; })()`);
        if (sortBy) {
          await sleep(800);
          const a1 = await ev(`document.querySelector('.wb-cand th.wb-c-check')?.getAttribute('aria-sort')`);
          const how = await ev(`document.querySelector('.wb-cand th.wb-c-check .wb-sort')?.textContent`);
          check(`${key} ${tag} 판정 열 정렬은 머리에 '여유 순'(R0752 2차)`, /여유 순 ▲$/.test(how || ''), JSON.stringify(how));
          await ev(`document.querySelector('.wb-cand th.wb-c-check .wb-sort')?.click()`); await sleep(800);
          const a2 = await ev(`document.querySelector('.wb-cand th.wb-c-check')?.getAttribute('aria-sort')`);
          r.sort = [a1, a2];
          check(`${key} ${tag} 머리 눌러 정렬`, a1 === 'ascending' && a2 === 'descending', JSON.stringify(r.sort));
          await shot(`wb-${tag}-sorted`);
        }
      }
    } else {
      r.calc = await ev(CALC);
      const k = r.calc;
      if (ASSERT && k) {
        check(`${key} ${tag} 그림이 오른쪽 칸이 아님(지적 12)`, !k.figInSide, JSON.stringify(k));
        if (k.fig !== null) check(`${key} ${tag} 그림 → 입력 차례(지적 12)`, k.input !== null && k.fig < k.input, JSON.stringify(k));
        const bs = (r.beside = await ev(BESIDE));
        if (bs.fig && w >= 901) check(`${key} ${tag} 그림 옆에 입력칸, 그 옆에 결과(지적 8)`, bs.cond && bs.cond.l >= bs.fig.r - 1 && bs.cand.l >= bs.cond.r - 1 && Math.abs(bs.cond.t - bs.fig.t) <= 2, JSON.stringify(bs));
        if (k.chipGap !== null) check(`${key} ${tag} 판정 칩이 결과 줄 옆(≤ 240px)`, k.chipGap <= 240, JSON.stringify(k));
        check(`${key} ${tag} 화면 가로 넘침 없음`, !k.pageOverflow);
      } else if (ASSERT) check(`${key} ${tag} 계산 작업대 열림`, false);
    }
    await closePanel();
    // 작업대를 닫은 뒤 판 카드: 고르기·계산 도구 모두 입력칸이 보이고, 증빙 줄의 기본값 입력 접힘은 없다(R0752 2차, [사용자 2026-12-20] '입력칸은 늘 보이기')
    await ev(PAN_TO(title)); await sleep(500);
    const card = (r.card = await ev(CARD(title)));
    await shot(`card-${tag}`);
    if (ASSERT) {
      check(`${key} ${tag} 판 카드에 입력칸이 보인다(R0752 2차)`, card && card.inputs > 0 && card.change, JSON.stringify(card));
      check(`${key} ${tag} 판 카드 증빙에 '입력 N개(기본값) 보기' 없음(칸과 겹침, R0752 2차)`, card && !card.fold, JSON.stringify(card));
      check(`${key} ${tag} 판 카드에 지수꼴 없음`, card && card.expo.length === 0, JSON.stringify(card));
    }
  }

  // 판 라이브러리 '부품' 목록(제조사 표지): 같은 이름 도구가 표지로 갈리고, 제목 앞에 제조사가 겹치지 않는다
  await ev(`[...document.querySelectorAll('button,.chip,[role=tab]')].find((b) => b.textContent.trim() === '부품')?.click()`); await sleep(800);
  m.board = await ev(`[...document.querySelectorAll('.bd-item')].map((e) => ({ maker: e.querySelector('.bd-maker')?.textContent.trim() ?? null, t: e.innerText.replace(/\\s+/g, ' ').trim() }))`);
  await shot('board-parts');
  if (m.board.length) {
    const bs = m.board.filter((x) => /볼스크류 선정기$/.test(x.t));
    check(`${key} 판 부품 목록: '볼스크류 선정기' 가 제조사 표지로 갈림`, bs.length >= 2 && new Set(bs.map((x) => x.maker)).size === bs.length && bs.every((x) => x.maker), JSON.stringify(bs));
    check(`${key} 판 부품 목록: 표지와 제목에 제조사가 겹치지 않음`, m.board.every((x) => !x.maker || !x.t.startsWith(`${x.maker} ${x.maker}`)), JSON.stringify(m.board.slice(0, 6)));
  } else check(`${key} 판 부품 목록 보임`, !ASSERT);
  // 설계북 메커니즘 장(지적 22): '전체' 고르기 폭
  await ev(`document.querySelector('#book-open')?.click()`); await sleep(2500);
  await ev(`[...document.querySelectorAll('.wb-toc-h')].find((e) => e.textContent.includes('메커니즘'))?.click()`); await sleep(1500);
  const entry = await ev(`(() => { const e = [...document.querySelectorAll('.wb-entry')].find((e) => e.textContent.includes('4절 링크')); e?.click(); return !!e; })()`);
  if (entry) {
    await sleep(3500);
    m.book = await ev(`[...document.querySelectorAll('.wb-book select, .wb-panel select')].filter((s) => s.getBoundingClientRect().width > 0).map((s) => Math.round(s.getBoundingClientRect().width))`);
    await shot('book-mech');
    if (w >= 997) check(`${key} 설계북 고르기 폭 ≤ 220px(지적 22)`, m.book.length > 0 && Math.max(...m.book) <= 220, JSON.stringify(m.book));
  } else m.book = null;
  console.log(key, JSON.stringify(m).slice(0, 2400));
  try { await browser.cdp('Target.closeTarget', { targetId }); } catch {}
  bridge.close(); server.close();
}
chrome.kill();
if (OUT) await writeFile(join(OUT, `${TAG}-metrics.json`), JSON.stringify(log, null, 1));
if (ASSERT) console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
