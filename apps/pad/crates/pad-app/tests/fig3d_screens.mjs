// 도식·입력 우선 화면 시험(실제 패드 웹 + 실제 Rust 명령 다리 + 실제 팩): 접힌 카드의 도식, 설계북 창 메커니즘 장, 부품 작업대에서
// 도식이 입력칸·긴 목록보다 위에 있고 카드 폭에 맞는지 어둡게·밝게 × 1440·640 폭으로 본다. 캡처는 FIG3D_SHOTS 가 있을 때만 찍는다.
// 실행: [FIG3D_SHOTS=<폴더>] node crates/pad-app/tests/fig3d_screens.mjs
// 환경: FIG3D_WEB=<다른 web 폴더> · WB_BRIDGE=<wb_bridge 실행 파일> · FIG3D_PACKS=<BOOK·PARTS·CYL 팩 폴더> · CHROME_PATH. 팩·다리·크롬이 없으면 건너뛴다(종료코드 0).
// 자료 격리: 다리의 자료 루트·크롬 프로필은 임시 폴더라 진짜 패드 자료를 열지 않는다.
import { mkdir, mkdtemp, writeFile } from 'node:fs/promises';
import { existsSync, readdirSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp, sleep } from './common/cdp.mjs';
import { startBridge, startServer, SHIM } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const WEB = process.env.FIG3D_WEB ?? join(HERE, '..', 'web'); // 다른 웹 폴더(옛 판)와 견줄 때
const BRIDGE = process.env.WB_BRIDGE ?? `${HOME}/ergo-tmp/target-fig3d/release/examples/wb_bridge`;
const PACKS = process.env.FIG3D_PACKS ?? `${HOME}/ergo-tmp/fig3d-packs`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const SHOTS = process.env.FIG3D_SHOTS ?? null;
if (![BRIDGE, PACKS, CHROME].every(existsSync)) { console.log(`건너뜀: 다리·팩·크롬을 찾지 못함 (${BRIDGE} · ${PACKS} · ${CHROME})`); process.exit(0); }
if (SHOTS) await mkdir(SHOTS, { recursive: true });

let passes = 0, fails = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${typeof extra === 'string' ? extra : JSON.stringify(extra)}`); } };

const profile = await mkdtemp(join(tmpdir(), 'fig3d-chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
const wsUrl = await new Promise((ok, bad) => { let b = ''; chrome.stderr.on('data', (d) => { b += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(b); if (m) ok(m[1]); }); setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000); });
const browser = createCdp({ timeoutMs: 30000 });
await browser.connect(wsUrl);

async function session(theme, width, body) {
  const root = await mkdtemp(join(tmpdir(), 'fig3d-data-'));
  const bridge = await startBridge(BRIDGE, root);
  for (const n of ['BOOK', 'PARTS', 'CYL']) {
    const f = readdirSync(PACKS).find((x) => x.startsWith(`${n}-`) && x.endsWith('.odpack'));
    if (f) await bridge.call('pack_probe', { path: `${PACKS}/${f}` });
  }
  const server = await startServer(WEB, bridge);
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 30000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable'); await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width, height: 1000, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  await c.cdp('Page.navigate', { url: server.url });
  await c.until('시작', `!!document.querySelector('#new')`);
  await sleep(1500);
  const ev = (e) => c.evaluate(e);
  await ev(`document.querySelector('#new').click()`); await sleep(800);
  await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
  const shot = async (name) => { if (!SHOTS) return; const r = await c.cdp('Page.captureScreenshot', { format: 'png' }); await writeFile(`${SHOTS}/${theme}-${width}-${name}.png`, Buffer.from(r.data, 'base64')); };
  try { await body({ ev, shot, c }); } finally { try { await c.cdp('Target.closeTarget', { targetId }).catch(() => {}); } catch {} bridge.close(); server.close(); }
}

// 라이브러리 칸(선정기·부품·편람)의 항목을 두 번 눌러 카드를 놓는다. 접힌 채(새 카드 기본)로 둔다.
const place = async ({ ev }, lib, name) => {
  await ev(`document.querySelector('#new').click()`); await sleep(400);
  await ev(`[...document.querySelectorAll('button,.chip')].find((b) => b.textContent.trim() === ${JSON.stringify(lib)})?.click()`); await sleep(300);
  const ok = await ev(`(() => { const e = [...document.querySelectorAll('.bd-item')].find((x) => x.textContent.includes(${JSON.stringify(name)})); if (!e) return false; e.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return true; })()`);
  if (!ok) return false;
  await sleep(4500); // 엔진 계산 + 장면 읽기
  return true;
};
const closeCard = async ({ ev }) => { await ev(`document.querySelector('.bd-card .bd-del')?.click()`); await sleep(300); };
const visible = (sel, root = 'document') => `(() => { const e = ${root}.querySelector(${JSON.stringify(sel)}); return !!e && e.checkVisibility(); })()`;
const top = (sel) => `(() => { const e = document.querySelector(${JSON.stringify(sel)}); return e && e.checkVisibility() ? Math.round(e.getBoundingClientRect().top) : null; })()`;

// 도식 높이 상한 = 카드 높이의 0.45, 최소 72px([사용자 2026-12-21 '근거를 안 누르면 그림이 여전히 작네'], board.js d0111baf) + 반올림 1px
const figCap = (p) => Math.max(72, p.cap * 0.45) + 1;

for (const [theme, width] of [['dark', 1440], ['light', 1440], ['dark', 640], ['light', 640]]) {
  const tag = `${theme}·${width}`;
  await session(theme, width, async (s) => {
    const { ev, shot } = s;
    // ---- 접힌 카드: 도식 한 장 + 한 줄 요약, 입력·긴 목록은 가림 ----
    for (const [lib, name, label] of [['선정기', '코일 스프링', '선정기'], ['선정기', '윤활', '선정기(윤활)'], ['부품', 'LM가이드', '부품']]) {
      if (!await place(s, lib, name)) { check(`${label} 카드를 놓는다(${tag})`, false); continue; }
      const probe = () => ev(`(() => { const c = document.querySelector('.bd-card'), b = c.querySelector('.bd-body').getBoundingClientRect(), g = c.querySelector('.sel3d-panel svg'), fig = !!g && g.checkVisibility(), r = fig ? g.getBoundingClientRect() : null, host = c.querySelector('[data-fold-fig]'); return { folded: c.classList.contains('bd-folded'), fig, mini: c.classList.contains('bd-fig-mini') && !!host && host.checkVisibility(), w: r && Math.round(r.width), h: r && Math.round(r.height), bodyW: Math.round(b.width), inside: !r || (r.left >= b.left - 1 && r.right <= b.right + 1 && r.bottom <= b.bottom + 1), cardH: c.offsetHeight, cap: parseFloat(c.style.maxHeight) || parseFloat(c.style.height), form: !!c.querySelector('.sel-form')?.checkVisibility(), tail: !!c.querySelector('.sel-tail')?.checkVisibility(), toggle: !!c.querySelector('.sel3d-toggle')?.checkVisibility(), top: !!c.querySelector('.sel-top')?.checkVisibility() }; })()`);
      // 기본 높이에서는 카드가 저장 높이를 넘지 않고, 도식은 남은 높이에 맞춰 보이거나 모자라면 작은 표식이 된다
      const f = await probe();
      check(`regression: ${label} 접힌 카드(${tag}) — 저장 높이를 넘지 않고 도식(또는 작은 표식)이 카드 폭 안에 든다`, f.folded && f.cardH <= f.cap + 1 && f.inside && (f.fig ? f.w <= f.bodyW && f.h <= figCap(f) : f.mini), f);
      check(`golden: 새 ${label} 카드 기본 높이에서 접혀도 도식이 보인다(표식 아님) (${tag})`, f.fig && !f.mini, f);
      // 작업대 도구 카드는 입력칸을 바로 보인다 — 계산·조회(코일 스프링 calc·윤활 lookup, 감사 2612 지적 7, [사용자 2026-12-20] '카드에 입력칸')와
      // 부품(고르기, THK LM가이드 — R0752 2차, [사용자 2026-12-20] '입력칸은 늘 보이기')
      check(`regression: ${label} 접힌 카드(${tag}) — 입력칸은 보이고 긴 목록·도식 단추는 가려진다`, f.form === true && !f.tail && !f.toggle, f);
      {
        // 칸 사용성(감사 2612 지적 1·15·18): show_when 으로 지금 안 쓰는 칸은 숨기고, 툴팁은 원시 키가 아닌 이름표, 영역 이름 줄은 접힌 카드에서 가린다
        const u = await ev(`(() => { const c = document.querySelector('.bd-card'); const all = [...c.querySelectorAll('.sel-form .sel-in')], vis = all.filter((i) => i.checkVisibility()); const names = c.querySelector('.reaction-line'); return { all: all.length, vis: vis.length, rawTip: vis.filter((i) => /^[a-z][a-z0-9_]*$/.test(i.title)).length, name: !!names && names.checkVisibility() }; })()`);
        check(`golden: ${label} 접힌 카드(${tag}) — 보이는 칸이 있고 툴팁에 원시 키가 없으며 영역 이름 줄은 가려진다`, u.vis > 0 && u.rawTip === 0 && !u.name, u);
        if (label === '선정기') check(`golden: ${label} 접힌 카드(${tag}) — show_when 으로 지금 안 쓰는 칸은 숨긴다`, u.vis < u.all, u);
      }
      await shot(`folded-${label}`);
      // 접힌 채 키를 키우면 도식이 나타난다(비율 유지, 카드 안)
      const g = await ev(`(() => { const r = document.querySelector('.bd-card .bd-grip').getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
      const mouse = (type, x, y) => s.c.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
      await mouse('mouseMoved', g.x, g.y); await mouse('mousePressed', g.x, g.y);
      for (let k = 1; k <= 8; k++) await mouse('mouseMoved', g.x, g.y + k * 45);
      await mouse('mouseReleased', g.x, g.y + 360); await sleep(900);
      const t = await probe();
      check(`regression: ${label} 접힌 카드(${tag}) — 키를 키우면 도식이 보이고 카드 안에 든다`, t.folded && t.fig && t.w <= t.bodyW && t.h <= figCap(t) && t.inside && t.cardH <= t.cap + 1, t);
      await shot(`folded-tall-${label}`);
      await closeCard(s);
    }
    if (await place(s, '편람', '육각 구멍붙이 볼트')) {
      const h = await ev(`(() => { const c = document.querySelector('.bd-card'), b = c.querySelector('.bd-body').getBoundingClientRect(); const figs = [...c.querySelectorAll('.hb-fig')].filter((e) => e.checkVisibility()); const r = figs[0]?.querySelector('svg')?.getBoundingClientRect(); return { n: figs.length, w: r && Math.round(r.width), h: r && Math.round(r.height), bodyW: Math.round(b.width), tbl: [...c.querySelectorAll('.hb-table')].some((e) => e.checkVisibility()) }; })()`);
      check(`regression: 편람 접힌 카드(${tag}) — 그림 한 장이 카드 폭에 맞고 긴 표는 가려진다`, h.n === 1 && h.w <= h.bodyW && h.h <= 151 && !h.tbl, h);
      await shot('folded-편람');
      await closeCard(s);
    } else check(`편람 카드를 놓는다(${tag})`, false);

    // ---- 부품 작업대: 도식 → 조건 → 후보 ----
    if (await place(s, '부품', 'LM가이드')) {
      for (let k = 0; k < 6; k++) { await ev(`[...document.querySelectorAll('.bd-card button')].find((b) => /바꾸기|작업대 열기/.test(b.textContent))?.click()`); await sleep(1800); if (await ev(`!!document.querySelector('.wb-panel')`)) break; }
      await sleep(1500);
      const [fig, cond, cand] = [await ev(top('.wb-panel .wb-fig3d .sel3d-panel')), await ev(top('.wb-panel .wb-cond')), await ev(top('.wb-panel .wb-cand'))];
      // 도식이 조건보다 앞: 위, 또는 넓은 폭에서 왼쪽 옆(감사 지적 8, 사용자 2026-12-20 '옆에 붙임' — 도식 오른쪽 빈 자리에 조건이 붙는다)
      const side = await ev(`(() => { const f = document.querySelector('.wb-panel .wb-fig3d'), c = document.querySelector('.wb-panel .wb-cond'); return f && c ? { figR: Math.round(f.getBoundingClientRect().right), condL: Math.round(c.getBoundingClientRect().left) } : null; })()`);
      check(`regression: 부품 작업대(${tag}) — 도식이 조건 칸보다 위 또는 왼쪽 옆`, fig !== null && cond !== null && (fig < cond || (side && side.condL >= side.figR - 1)), { fig, cond, side });
      check(`regression: 부품 작업대(${tag}) — 도식이 후보 목록보다 위`, fig !== null && cand !== null && fig < cand, { fig, cand });
      await shot('wb-부품');
      await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(600);
    } else check(`부품 카드를 놓는다(${tag})`, false);
  });
  await session(theme, width, async (s) => {
    const { ev, shot } = s;
    // ---- 설계북 창 메커니즘 장: 도식 → 값 칸 → 결과 목록 ----
    await ev(`document.querySelector('#book-open').click()`); await sleep(2500);
    await ev(`[...document.querySelectorAll('.wb-toc-h')].find((e) => e.textContent.includes('메커니즘'))?.click()`); await sleep(2000);
    await ev(`[...document.querySelectorAll('.wb-entry')].find((e) => e.textContent.includes('4절 링크'))?.click()`); await sleep(3500);
    const [fig, field, table] = [await ev(top('.wb-panel .wb-fig3d .sel3d-panel')), await ev(top('.wb-panel .wb-field')), await ev(top('.wb-panel .wb-table, .wb-panel .sel-table, .wb-panel table'))];
    check(`regression: 설계북 메커니즘 장(${tag}) — 도식이 값 칸보다 위`, fig !== null && field !== null && fig < field, { fig, field });
    check(`regression: 설계북 메커니즘 장(${tag}) — 도식이 결과 목록보다 위`, fig !== null && table !== null && fig < table, { fig, table });
    check(`edge: 설계북 메커니즘 장(${tag}) — 기구 격자는 숨기고 도식 하나만`, await ev(`!![...document.querySelectorAll('.wb-panel .wb-fig3d .mf-plate')].length && ![...document.querySelectorAll('.wb-panel .wb-fig3d .mg')].some((e) => e.checkVisibility())`) === true);
    await shot('book-mech');
  });
}

chrome.kill();
console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
