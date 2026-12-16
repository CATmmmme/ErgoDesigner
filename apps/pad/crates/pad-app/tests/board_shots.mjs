// 보드 1단계 판 화면 시험·캡처(보드 설계서 7.1 1단계 줄): 실제 패드 웹(app.js + board/*)을 실제 Rust 명령(examples/wb_bridge.rs)과 실제 wasm 팩 위에서 몬다.
// 어둡게·밝게 × 1440·640 마다: 새 판 → 라이브러리 끌어 놓기(편람)·두 번 누르기(부품·선정기)·＋ 메모 → 카드 옮기기·되돌리기·지우기 → 자동 저장 → 닫고 다시 열기(같은 판)
// → 겹침·잘림·가로 넘침 0, 끌어 놓은 카드가 날아오지 않음(놓은 자리 그대로·전이 없음). 어둡게·1440 에서는 카드 200장 판의 열기·옮기기 시간을 잰다.
// 실행: BOARD_SHOTS=<캡처 폴더> node crates/pad-app/tests/board_shots.mjs     (BOARD_SHOTS 가 없으면 찍지 않고 단언만)
// 환경: WB_BRIDGE=<wb_bridge 실행 파일> · BOARD_PACKS=<팩 폴더(BOOK·PARTS)> · CHROME_PATH · BOARD_HOME=<자료 밑 뿌리> · BOARD_ONLY=<dark|light>-<1440|640> · BOARD_PERF=0(200장 재기 끔) · BOARD_WEB=<web 폴더(앞 판과 성능 견줄 때)>
// 자료 격리: 다리 자료 루트·크롬 프로필·판 파일은 BOARD_HOME 아래 새 폴더다(진짜 패드 자료를 열지 않는다). 판 내용은 지어낸 것만이다.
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
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web'); // BOARD_WEB = 견줄 다른 판의 web 폴더(성능 비교)
const OUT = process.env.BOARD_SHOTS ?? null;
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board1/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const HOMES = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board1/home`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const ONLY = process.env.BOARD_ONLY ?? null;
const PERF = process.env.BOARD_PERF !== '0';
const packOf = (name) => join(PACKS, readdirSync(PACKS).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack')));
if (OUT) await mkdir(OUT, { recursive: true });
await mkdir(HOMES, { recursive: true });

const profile = await mkdtemp(join(HOMES, 'chrome-'));
const chrome = spawn(CHROME, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--hide-scrollbars', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_DATA_HOME: profile, XDG_CONFIG_HOME: profile, XDG_CACHE_HOME: profile } });
const wsUrl = await new Promise((ok, bad) => {
  let buf = '';
  chrome.stderr.on('data', (d) => { buf += d; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); });
  setTimeout(() => bad(new Error('Chrome 시작 시간 초과')), 15000);
});
const browser = createCdp({ timeoutMs: 60000 });
await browser.connect(wsUrl);

let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const report = { 장면: [], 성능: null };
let diag = null;
process.on('uncaughtException', async (e) => { console.log(`오류: ${e.message}`); try { await diag?.(); } catch { /* 진단 실패는 무시 */ } chrome.kill(); process.exit(1); });

async function openPage(w, h = 900) {
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 30000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  return c;
}

// 페이지 안 도우미(문자열로 넣는다): 카드 목록·판 점 계산·겹침·잘림 재기
const PAGE_HELPERS = `(() => {
  window.__bd = {
    cards: () => [...document.querySelectorAll('.bd-card')].filter((e) => e.dataset.card !== '__loose').map((e) => ({ id: e.dataset.card, kind: e.dataset.kind, x: parseInt(e.style.left), y: parseInt(e.style.top), w: parseInt(e.style.width), h: parseInt(e.style.height) || parseInt(e.style.maxHeight) })),
    view: () => { const t = document.querySelector('.bd-world').style.transform; const m = /translate\\((-?[\\d.e-]+)px, (-?[\\d.e-]+)px\\) scale\\(([\\d.e-]+)\\)/.exec(t); return { tx: +m[1], ty: +m[2], s: +m[3] }; },
    world: (cx, cy) => { const r = document.querySelector('.bd-view').getBoundingClientRect(), v = __bd.view(); return { x: (cx - r.left - v.tx) / v.s, y: (cy - r.top - v.ty) / v.s }; },
    rect: (sel) => { const e = document.querySelector(sel); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }; },
    status: () => document.querySelector('.bd-status')?.textContent ?? '',
    frames: (n) => new Promise((ok) => { let k = 0; const f = () => (++k >= n ? ok() : requestAnimationFrame(f)); requestAnimationFrame(f); }),
    // 놓은 뒤 n 프레임 동안 카드 화면 자리를 적는다(날아오면 값이 바뀐다)
    track: async (id, n = 20) => { const out = []; for (let i = 0; i < n; i++) { await __bd.frames(1); const r = document.querySelector('.bd-card[data-card="' + id + '"]').getBoundingClientRect(); out.push(Math.round(r.x * 10) / 10 + ',' + Math.round(r.y * 10) / 10); } return out; },
    overlaps: () => { const cs = __bd.cards(); const out = []; for (let i = 0; i < cs.length; i++) for (let j = i + 1; j < cs.length; j++) { const a = cs[i], b = cs[j]; if (a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h) out.push(a.id + '×' + b.id); } return out; },
    measure: () => {
      const root = document.querySelector('#regions');
      const vw = document.documentElement.clientWidth; const out = []; let seen = 0;
      const scrolls = (e) => { for (let a = e.parentElement; a && a !== document.body; a = a.parentElement) { const o = getComputedStyle(a).overflowX; if (o === 'auto' || o === 'scroll' || o === 'hidden' || o === 'clip') return true; } return false; };
      const label = (e) => e.tagName.toLowerCase() + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\\s+/)[0] : '') + ':' + (e.textContent || '').trim().slice(0, 14);
      for (const e of root.querySelectorAll('*')) {
        if (e.closest('.bd-body')) continue; // 카드 몸 안은 영역 종류 화면(지금 그리기 그대로) — 카드 몸은 스크롤 칸이다
        const r = e.getBoundingClientRect(); if (!r.width || !r.height) continue; const cs = getComputedStyle(e);
        if (!e.checkVisibility({ checkVisibilityCSS: true }) || e.closest('[hidden]') || e.closest('svg') && e.tagName !== 'svg') continue;
        seen += 1;
        if ((r.right > vw + 1 || r.left < -1) && cs.position !== 'fixed' && !scrolls(e)) out.push('창 밖:' + label(e));
        if (e.hasAttribute('data-pan')) continue; // 판 틀은 옮겨 보는 창이라 넘친 카드를 자르는 것이 맞다
        if (e.scrollWidth > e.clientWidth + 1 && ['hidden', 'clip'].includes(cs.overflowX) && cs.textOverflow !== 'ellipsis' && e.clientWidth > 0 && !['svg', 'canvas'].includes(e.tagName.toLowerCase())) out.push('잘림:' + label(e));
      }
      let overlaps = 0; const pairs = [];
      for (const p of root.querySelectorAll('*')) {
        if (p.closest('.bd-body')) continue;
        const kids = [...p.children].filter((k) => { const r = k.getBoundingClientRect(); const cs = getComputedStyle(k); return r.width > 2 && r.height > 2 && !['absolute', 'fixed', 'sticky'].includes(cs.position) && cs.display !== 'contents' && cs.visibility !== 'hidden'; });
        if (kids.length > 60 || p.closest('svg')) continue;
        for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
          const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
          const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left), oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
          if (ox > 1.5 && oy > 1.5) { overlaps += 1; if (pairs.length < 4) pairs.push(label(kids[i]) + ' × ' + label(kids[j])); }
        }
      }
      return { seen, out: out.slice(0, 6), outCount: out.length, overlaps, pairs, hscroll: document.documentElement.scrollWidth - vw };
    },
  };
  return true;
})()`;

for (const theme of ['dark', 'light']) {
  for (const w of [1440, 640]) {
    const tag = `${theme}-${w}`;
    if (ONLY && ONLY !== tag) continue;
    const root = await mkdtemp(join(HOMES, `data-${tag}-`));
    const bridge = await startBridge(BRIDGE, root);
    for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
    const server = await startServer(WEB, bridge);
    const c = await openPage(w);
    const ev = (expr) => c.evaluate(expr);
    const until = (what, expr, ms) => c.until(what, expr, ms);
    const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) throw new Error('없음: ${sel.replace(/'/g, '')}'); e.click(); return true; })()`);
    const mouse = (type, x, y, extra = {}) => c.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1, ...extra });
    const drag = async (from, to, steps = 10) => {
      await mouse('mouseMoved', from.x, from.y, { buttons: 0 });
      await mouse('mousePressed', from.x, from.y);
      for (let i = 1; i <= steps; i++) await mouse('mouseMoved', from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps);
      await mouse('mouseReleased', to.x, to.y);
    };
    const key = async (k, code = k) => {
      await c.cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: k, code, windowsVirtualKeyCode: { Delete: 46 }[k] ?? 0 });
      await c.cdp('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code, windowsVirtualKeyCode: { Delete: 46 }[k] ?? 0 });
    };
    const shot = async (name) => {
      if (!OUT) return;
      const r = await c.cdp('Page.captureScreenshot', { format: 'png' });
      await writeFile(join(OUT, `${name}-${tag}.png`), Buffer.from(r.data, 'base64'));
    };
    const settled = () => until('저장됨', `__bd.status() === '저장됨' && !document.querySelector('.region [aria-busy="true"]')`, 30000);
    diag = async () => {
      console.log('명령 꼬리:\n' + server.trace.slice(-8).join('\n'));
      for (const m of c.events.filter((x) => x.method === 'Runtime.exceptionThrown').slice(-5)) console.log(JSON.stringify(m.params).slice(0, 600));
      console.log('상태:', await ev(`(window.__bd?.status() ?? '') + ' | ' + JSON.stringify(window.__bd?.cards() ?? [])`).catch(() => '?'));
    };

    await c.cdp('Page.navigate', { url: server.url });
    await until('앱 시작', `!!document.querySelector('#new') && !!window.padBoard`);
    for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50);
    await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
    await ev(PAGE_HELPERS);
    const boardPath = join(root, `이송유닛-${tag}.odboard`);
    await ev(`window.__savePath = ${JSON.stringify(boardPath)}`);

    // ---- 새 판 ----
    check(`${tag} 새 판 항목이 보인다(스위치 없음)`, await ev(`document.querySelector('#board-new').hidden === false`));
    await click('#board-new');
    await until('새 판 화면', `!!document.querySelector('#regions.bd-on .bd-view') && __bd.status() === '저장됨'`);
    check(`${tag} 새 판은 .odboard 로 저장`, server.log.includes('doc_save_as'));
    const narrow = w < 760;

    // ---- 라이브러리에서 편람 항목을 끌어 놓기: 놓은 자리 그대로(날아오지 않음) ----
    if (narrow) await click('.bd-libbtn');
    await until('라이브러리 편람', `!!document.querySelector('.bd-lib .bd-item .bd-dot.k')`);
    const item = await ev(`(() => { const b = document.querySelector('.bd-lib .bd-item .bd-dot.k').closest('.bd-item'); b.scrollIntoView({ block: 'nearest' }); const r = b.getBoundingClientRect(); return { x: r.x + 30, y: r.y + r.height / 2, title: b.querySelector('.bd-iname').textContent }; })()`);
    const viewR = await ev(`__bd.rect('.bd-view')`);
    const dropAt = { x: Math.round(viewR.x + (narrow ? 24 : 40)), y: Math.round(viewR.y + 30) };
    const want = await ev(`__bd.world(${dropAt.x}, ${dropAt.y})`);
    await drag(item, dropAt, 12);
    await until('편람 카드', `__bd.cards().some((c) => c.kind === 'handbook')`);
    const hb = (await ev(`__bd.cards()`)).find((x) => x.kind === 'handbook');
    check(`${tag} 끌어 놓은 편람 카드는 놓은 자리`, hb.x === Math.round(want.x) && hb.y === Math.round(want.y), JSON.stringify({ hb, want }));
    const trail = await ev(`__bd.track(${JSON.stringify(hb.id)})`);
    check(`${tag} 끌어 놓은 카드가 날아오지 않음(20 프레임 같은 자리)`, new Set(trail).size === 1, JSON.stringify(trail));
    check(`${tag} 카드 전이 없음`, await ev(`getComputedStyle(document.querySelector('.bd-card')).transitionDuration.split(',').every((d) => parseFloat(d) === 0)`));
    check(`${tag} 편람 카드 제목 = 항목 이름`, (await ev(`document.querySelector('.bd-card[data-kind="handbook"] .bd-title').textContent`)) === item.title);

    // ---- 두 번 누르기(부품·선정기)·＋ 메모 ----
    for (const k of ['p', 's']) {
      if (narrow) await ev(`document.querySelector('#regions').classList.add('bd-libopen')`);
      const before = (await ev(`__bd.cards()`)).length;
      await ev(`(() => { const b = document.querySelector('.bd-lib .bd-item .bd-dot.${k}').closest('.bd-item'); b.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); return true; })()`);
      await until(`카드 ${k}`, `__bd.cards().length === ${before + 1}`);
    }
    if (narrow) await ev(`document.querySelector('#regions').classList.remove('bd-libopen')`);
    await click('.bd-adds [data-add="memo"]');
    await until('메모 카드', `__bd.cards().some((c) => c.kind === 'memo')`);
    await settled();
    check(`${tag} 카드 넷`, (await ev(`__bd.cards().length`)) === 4);
    check(`${tag} 선정기 카드에 실제 엔진 결과`, await ev(`!!document.querySelector('.bd-card[data-kind="selector"] .region')`));
    await ev(`[...document.querySelectorAll('.bd-zooms .bd-btn')].find((b) => b.textContent === '맞춰 보기').click()`);
    await sleep(500);
    await shot('01-판');

    // ---- 카드 머리 끌어 옮기기 → 되돌리기·다시 하기 ----
    const memo0 = (await ev(`__bd.cards()`)).find((x) => x.kind === 'memo');
    // 화면에 보이게 판을 메모 카드로 옮긴 뒤 머리를 끈다(좁은 창은 카드가 판 밖일 수 있다)
    await ev(`(() => { const v = __bd.view(), r = document.querySelector('.bd-view').getBoundingClientRect(); return true; })()`);
    const head = await ev(`(() => { const e = document.querySelector('.bd-card[data-card="${memo0.id}"] .bd-title'); e.scrollIntoView?.({ block: 'nearest', inline: 'nearest' }); const r = e.getBoundingClientRect(); return { x: r.x + 10, y: r.y + r.height / 2 }; })()`);
    const vs = (await ev(`__bd.view()`)).s;
    await drag(head, { x: head.x + 16, y: head.y + 8 }, 6);
    await until('메모 옮김 응답', `__bd.cards().find((c) => c.id === ${JSON.stringify(memo0.id)}).x !== ${memo0.x}`);
    await sleep(200);
    const memo1 = (await ev(`__bd.cards()`)).find((x) => x.id === memo0.id);
    check(`${tag} 머리 끌기 = 판 px 로 옮김`, memo1.x === memo0.x + Math.round(16 / vs) && memo1.y === memo0.y + Math.round(8 / vs), JSON.stringify({ memo0, memo1, vs }));
    const trail2 = await ev(`__bd.track(${JSON.stringify(memo0.id)}, 12)`);
    check(`${tag} 옮긴 카드가 날아오지 않음`, new Set(trail2).size === 1, JSON.stringify(trail2));
    await click('#undo');
    await until('되돌리기', `__bd.cards().find((c) => c.id === ${JSON.stringify(memo0.id)}).x === ${memo0.x}`);
    await click('#redo');
    await until('다시 하기', `__bd.cards().find((c) => c.id === ${JSON.stringify(memo0.id)}).x === ${memo1.x}`);

    // ---- 지우기(Delete)·되돌리기 ----
    await ev(`document.querySelector('.bd-card[data-card="${memo0.id}"] .bd-head').focus()`);
    await key('Delete');
    await until('지움', `__bd.cards().length === 3`);
    await click('#undo');
    await until('지움 되돌리기', `__bd.cards().length === 4`);
    await settled();

    // ---- 겹침·잘림·가로 넘침 ----
    const m = await ev(`__bd.measure()`);
    const ov = await ev(`__bd.overlaps()`);
    check(`${tag} 카드 겹침 0`, ov.length === 0, JSON.stringify(ov));
    check(`${tag} 잘림·창 밖·형제 겹침 0`, m.outCount + m.overlaps === 0, JSON.stringify(m));
    check(`${tag} 가로 넘침 0`, m.hscroll <= 0, String(m.hscroll));
    report.장면.push({ tag, 요소: m.seen, 창밖_잘림: m.outCount, 형제겹침: m.overlaps, 카드겹침: ov.length, 가로넘침: Math.max(0, m.hscroll) });
    if (narrow) { await click('.bd-libbtn'); await sleep(200); await shot('02-라이브러리'); await click('.bd-libbtn'); }

    // ---- 자동 저장 → 닫고 다시 열기 = 같은 판 ----
    const saved = await ev(`__bd.cards()`);
    check(`${tag} 자동 저장(저장 단추 없이)`, (await ev(`__bd.status()`)) === '저장됨' && server.log.filter((x) => x === 'doc_save').length >= 1);
    await click('#close');
    await until('닫힘', `!document.querySelector('#regions.bd-on')`);
    await ev(`window.__openPath = ${JSON.stringify(boardPath)}`);
    await click('#open');
    await until('다시 열기', `!!document.querySelector('#regions.bd-on') && __bd.cards().length === ${saved.length}`);
    const again = await ev(`__bd.cards()`);
    const sig = (xs) => JSON.stringify([...xs].sort((a, b) => (a.id < b.id ? -1 : 1)));
    check(`${tag} 다시 연 판 = 저장한 판`, sig(again) === sig(saved), `${sig(saved)} ≠ ${sig(again)}`);

    // ---- 5단계: 스위치는 없다 — 같은 파일은 늘 판 화면 ----
    check(`${tag} 판(시험) 스위치 없음`, await ev(`!document.querySelector('#board-switch')`));

    // ---- 카드 200장 판: 열기·옮기기 시간 ----
    if (PERF && tag === 'dark-1440') {
      const big = join(root, '큰판-200.odboard');
      const tools = await bridge.call('selector_tools');
      const book = tools.find((t) => t.id === 'designbook');
      const entries = (book?.inputs.find((i) => i.key === 'card')?.options ?? []).map((o) => o.value).filter((v) => v !== 'any' && v !== '' && v !== null);
      const s = await bridge.call('doc_new', { board: true });
      await bridge.call('doc_save_as', { id: s.id, path: big });
      const t0 = Date.now();
      for (let i = 0; i < 200; i++) {
        const x = (i % 20) * 380, y = Math.floor(i / 20) * 340;
        const kind = i % 20 === 7 && entries.length ? 'handbook' : i % 5 === 0 ? 'calc' : 'memo';
        const op = { op: 'add_card', kind, x, y, width: 340, height: 300 };
        if (kind === 'handbook') op.regions = [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(String(entries[i % entries.length])) }] }];
        await bridge.call('doc_apply', { id: s.id, op });
      }
      const buildMs = Date.now() - t0;
      await bridge.call('doc_save', { id: s.id });
      await bridge.call('doc_close', { id: s.id });
      await ev(`window.__openPath = ${JSON.stringify(big)}`);
      const openMs = await ev(`(async () => { const t0 = performance.now(); document.querySelector('#open').click(); while (!(document.querySelector('#regions.bd-on') && __bd.cards().length === 200)) await new Promise((r) => setTimeout(r, 5)); await __bd.frames(2); return Math.round(performance.now() - t0); })()`);
      const live = await ev(`document.querySelectorAll('.bd-body > .region[data-virtual="live"]').length`);
      const nodes = await ev(`document.getElementsByTagName('*').length`);
      // 판 옮기기: 휠 60번(빈 곳) 동안 프레임 간격
      await ev(`window.__fr = []; window.__frOn = true; (function f(t) { if (!window.__frOn) return; window.__fr.push(t); requestAnimationFrame(f); })(performance.now())`);
      const vr = await ev(`__bd.rect('.bd-view')`);
      await c.cdp('Profiler.enable');
      await c.cdp('Profiler.start');
      const p0 = Date.now();
      for (let i = 0; i < 60; i++) await c.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: vr.x + vr.w / 2, y: vr.y + vr.h - 6, deltaX: i % 2 ? 40 : 0, deltaY: 50 });
      await ev(`__bd.frames(3)`);
      const panWall = Date.now() - p0;
      // 휠 동안 시간을 가장 많이 쓴 함수(자기 시간) 여덟 — 끊김의 원인 찾기용
      const { profile } = await c.cdp('Profiler.stop');
      const self = new Map(), dt = new Map();
      profile.samples.forEach((id, i) => dt.set(id, (dt.get(id) ?? 0) + (profile.timeDeltas[i] ?? 0)));
      for (const n of profile.nodes) { const f = n.callFrame; const k = `${f.functionName || '(익명)'} ${f.url.split('/').pop()}:${f.lineNumber + 1}`; self.set(k, (self.get(k) ?? 0) + (dt.get(n.id) ?? 0) / 1000); }
      const hot = [...self].sort((a, b) => b[1] - a[1]).slice(0, 8).map(([k, ms]) => `${k} ${Math.round(ms)}ms`);
      const pan = await ev(`(() => { window.__frOn = false; const d = []; for (let i = 1; i < __fr.length; i++) d.push(__fr[i] - __fr[i - 1]); d.sort((a, b) => a - b); return { n: d.length, med: Math.round(d[Math.floor(d.length / 2)] * 10) / 10, p95: Math.round(d[Math.floor(d.length * 0.95)] * 10) / 10, max: Math.round(d.at(-1) * 10) / 10, over50: d.filter((x) => x > 50).length }; })()`);
      const liveAfterPan = await ev(`document.querySelectorAll('.bd-body > .region[data-virtual="live"]').length`);
      // 카드 끌기: 보이는 카드 하나를 30걸음 — 휠로 판 밖까지 갔을 수 있어 맞춰 보기 → 100%(판 가운데)로 되돌린 뒤 고른다
      await ev(`(async () => { const bs = [...document.querySelectorAll('.bd-zooms .bd-btn')]; bs.find((b) => b.textContent === '맞춰 보기').click(); await __bd.frames(2); document.querySelector('.bd-zoom').click(); await new Promise((r) => setTimeout(r, 300)); await __bd.frames(2); return true; })()`);
      const head2 = await ev(`(() => { const r = document.querySelector('.bd-view').getBoundingClientRect(); const e = [...document.querySelectorAll('.bd-card .bd-title')].find((t) => { const b = t.getBoundingClientRect(); return b.x > r.x + 20 && b.y > r.y + 20 && b.right < r.right - 200 && b.bottom < r.bottom - 200; }); const b = e.getBoundingClientRect(); return { x: b.x + 10, y: b.y + b.height / 2, id: e.closest('.bd-card').dataset.card }; })()`);
      await ev(`window.__fr = []; window.__frOn = true; (function f(t) { if (!window.__frOn) return; window.__fr.push(t); requestAnimationFrame(f); })(performance.now())`);
      const d0 = Date.now();
      await drag(head2, { x: head2.x + 120, y: head2.y + 60 }, 30);
      const dragWall = Date.now() - d0;
      const moveMs = await ev(`(async () => { const t0 = performance.now(); const el = () => document.querySelector('.bd-card[data-card="${head2.id}"]'); while (el().classList.contains('bd-dragging')) await new Promise((r) => setTimeout(r, 2)); await __bd.frames(1); return Math.round(performance.now() - t0); })()`);
      const dragF = await ev(`(() => { window.__frOn = false; const d = []; for (let i = 1; i < __fr.length; i++) d.push(__fr[i] - __fr[i - 1]); d.sort((a, b) => a - b); return { n: d.length, med: Math.round(d[Math.floor(d.length / 2)] * 10) / 10, p95: Math.round(d[Math.floor(d.length * 0.95)] * 10) / 10, max: Math.round(d.at(-1) * 10) / 10 }; })()`);
      // 맞춰 보기(200장이 한 화면): 다시 재기까지
      const fitMs = await ev(`(async () => { const t0 = performance.now(); [...document.querySelectorAll('.bd-zooms .bd-btn')].find((b) => b.textContent === '맞춰 보기').click(); await new Promise((r) => setTimeout(r, 200)); await __bd.frames(2); return Math.round(performance.now() - t0); })()`);
      const liveFit = await ev(`document.querySelectorAll('.bd-body > .region[data-virtual="live"]').length`);
      await shot('03-판200');
      report.성능 = { 카드: 200, 판만들기_다리_ms: buildMs, 열기_ms: openMs, 열기_그린영역: live, 열기_DOM요소: nodes, 휠60번_벽시계_ms: panWall, 휠_프레임간격_ms: pan, 휠뒤_그린영역: liveAfterPan, 휠_무거운함수: hot, 카드끌기30걸음_벽시계_ms: dragWall, 카드끌기_프레임간격_ms: dragF, 놓은뒤_확정_ms: moveMs, 맞춰보기_ms: fitMs, 맞춰보기_그린영역: liveFit };
      console.log('200장:', JSON.stringify(report.성능));
    }

    const errs = c.events.filter((x) => x.method === 'Runtime.exceptionThrown');
    check(`${tag} 화면 예외 0`, errs.length === 0, JSON.stringify(errs.map((x) => x.params.exceptionDetails?.exception?.description ?? x.params.exceptionDetails?.text).slice(0, 3)));
    c.close();
    server.close();
    bridge.close();
    console.log(`${tag}: 통과 ${passes} · 실패 ${fails}`);
  }
}
if (OUT) await writeFile(join(OUT, 'board_shots.json'), JSON.stringify(report, null, 1));
console.log(JSON.stringify(report.장면));
console.log(`판 화면 시험: 통과 ${passes} · 실패 ${fails}`);
chrome.kill();
process.exit(fails ? 1 : 0);
