// 작업대·책 창 화면 시험·캡처(R0716 ②-D): 실제 패드 웹(app.js)을 실제 Rust 명령(pad_app 다리, examples/wb_bridge.rs)과 실제 wasm 팩 위에서 몰아
// 장면 16개 중 1~15(와 17~22) 를 어둡게·밝게 × 1440·640 폭으로 찍는다(16 은 ErgoDesigner 탭 — tests/wb_shots_designer.sh).
// 실행: WB_SHOTS=<캡처 폴더> node crates/pad-app/tests/wb_shots.mjs     (WB_SHOTS 가 없으면 찍지 않고 단언만 한다)
// 환경: WB_BRIDGE=<wb_bridge 실행 파일>(기본 target-wbexp/release/examples/wb_bridge) · WB_OLD_PACKS=<옛 팩 폴더> · WB_NEW_PACKS=<새 팩 폴더> · CHROME_PATH · WB_HOME=<자료 폴더 밑 뿌리> · WB_ONLY=<dark|light>-<1440|640>
// 자료 격리: 다리의 자료 루트·크롬 프로필은 WB_HOME 아래 새 폴더라 진짜 패드 자료(app.odyssey.pad)를 열지 않는다. 시험 문서는 지어낸 값만.
// 캡처는 겉모습만 증명한다 — 동작·숫자는 단언과 장면 기록(summary.json)으로 본다. 단언이 하나라도 틀리면 1 로 끝난다.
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
const OUT = process.env.WB_SHOTS ?? null;
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoPad/target-wbexp/release/examples/wb_bridge`;
const OLD = process.env.WB_OLD_PACKS ?? `${TMP}/ErgoPad/packs-r0716-test/old2`;
const NEW = process.env.WB_NEW_PACKS ?? `${TMP}/ErgoPad/packs-r0716-exp/new`;
const packOf = (name) => `${NEW}/${readdirSync(NEW).find((f) => f.startsWith(`${name}-`) && f.endsWith('.odpack'))}`; // 판 번호는 폴더에서 찾는다
const HOMES = process.env.WB_HOME ?? `${TMP}/ErgoPad/wb-shots-home`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
const ONLY = process.env.WB_ONLY ?? null;
const MASS_KG = process.env.WB_MASS ?? 4000; // 지어낸 시험 값: 질량 m(문서 변수), 요구 정격하중 Creq
const CREQ_KN = 60;
const CREQ_NEW_KN = 400;
if (OUT) await mkdir(OUT, { recursive: true });
await mkdir(HOMES, { recursive: true });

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
const rows = []; // 장면 기록(요약 표)
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const defects = [];
let diag = null; // 단언 밖 오류가 나면 지금 화면 상태를 보인다(원인 찾기용)
process.on('uncaughtException', async (e) => { console.log(`오류: ${e.message}`); try { await diag?.(); } catch { /* 진단 실패는 무시 */ } chrome.kill(); process.exit(1); });

/** 페이지 하나(새 탭 대상)를 열고 연결한다. */
async function openPage(w, h = 900) {
  const { targetId } = await browser.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 30000, untilMs: 20000 });
  await c.connect(wsUrl.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable');
  await c.cdp('Runtime.enable');
  await c.cdp('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: SHIM });
  return { c, targetId };
}

for (const theme of ['dark', 'light']) {
  for (const w of [1440, 640]) {
    const tag = `${theme}-${w}`;
    if (ONLY && ONLY !== tag) continue;
    const root = await mkdtemp(join(HOMES, `data-${tag}-`));
    const bridge = await startBridge(BRIDGE, root);
    const server = await startServer(WEB, bridge);
    const { c } = await openPage(w);
    const ev = (expr) => c.evaluate(expr);
    const until = (what, expr, ms) => c.until(what, expr, ms);
    const click = (sel, nth = 0) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; if (!e) throw new Error('없음: ${sel.replace(/'/g, '')}'); e.click(); return true; })()`);
    const text = (sel) => ev(`Array.from(document.querySelectorAll(${JSON.stringify(sel)})).map((e) => e.textContent.trim().replace(/\\s+/g, ' ')).join('|')`);
    const fire = (sel, value, nth = 0) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    const settle = () => until('눌림 끝', `!document.querySelector('.wb-work.busy') && !document.querySelector('.wb-panel [aria-busy="true"]')`, 20000).catch(() => {});
    const esc = () => ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))`);
    diag = async () => {
      console.log('명령 꼬리:\n' + server.trace.slice(-6).join('\n'));
      for (const m of c.events.filter((x) => x.method === 'Runtime.exceptionThrown' || x.method === 'Runtime.consoleAPICalled').slice(-5)) console.log(JSON.stringify(m.params).slice(0, 500));
      console.log('판:', (await ev(`(document.querySelector('.wb-panel') ?? document.body).innerText.slice(0, 600)`)).replace(/\n+/g, ' | '));
      console.log('알림:', await text('#status, .toast, [role=status]'));
    };
    const shot = async (n, name, page = c, full = false) => {
      if (!OUT) return;
      const h = full ? Math.min(await page.evaluate('document.documentElement.scrollHeight'), 4200) : 0; // 인쇄 미리 보기는 쪽 전체(상한 4200 px)
      const r = await page.cdp('Page.captureScreenshot', full ? { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: w, height: h, scale: 1 } } : { format: 'png' });
      await writeFile(join(OUT, `${String(n).padStart(2, '0')}-${name}-${theme}-${w}.png`), Buffer.from(r.data, 'base64'));
    };
    /** 겹침·잘림 재기: 보이는 요소가 창 밖으로 나가거나(가로) 형제끼리 겹치는 것을 센다. 스크롤 칸 안은 잘림으로 보지 않는다. */
    const measure = async (n, name, root_sel = 'body', page = c) => {
      const r = await page.evaluate(`(() => {
        const root = document.querySelector(${JSON.stringify(root_sel)}); if (!root) return { err: '뿌리 없음' };
        const vw = document.documentElement.clientWidth; const out = []; let seen = 0;
        const scrolls = (e) => { for (let a = e.parentElement; a && a !== document.body; a = a.parentElement) { const o = getComputedStyle(a).overflowX; if (o === 'auto' || o === 'scroll' || o === 'hidden') return true; } return false; };
        const label = (e) => e.tagName.toLowerCase() + (e.className && typeof e.className === 'string' ? '.' + e.className.trim().split(/\\s+/)[0] : '') + ':' + (e.textContent || '').trim().slice(0, 14) + '@' + ((e.parentElement && e.parentElement.closest('[class]') || {}).className || '').toString().split(' ')[0];
        for (const e of root.querySelectorAll('*')) {
          const r = e.getBoundingClientRect(); if (!r.width || !r.height || (r.width <= 1 && r.height <= 1)) continue; const cs = getComputedStyle(e); // 1px 상자는 화면 읽기용 숨김 머리(.sel-head)
          if (!e.checkVisibility({ checkVisibilityCSS: true }) || cs.visibility === 'hidden' || cs.display === 'none' || e.closest('[hidden], .sel-head') || e.closest('svg') && e.tagName !== 'svg') continue;
          seen += 1;
          if ((r.right > vw + 1 || r.left < -1) && cs.position !== 'fixed' && !scrolls(e)) out.push('창 밖:' + label(e));
          if (e.scrollWidth > e.clientWidth + 1 && ['hidden', 'clip'].includes(cs.overflowX) && cs.textOverflow !== 'ellipsis' && e.clientWidth > 0 && !['svg','path','canvas'].includes(e.tagName.toLowerCase())) out.push('잘림:' + label(e));
        }
        // 형제 겹침: 직계 자식 사각형이 서로 1px 넘게 포개지는 쌍(고정·절대 배치 제외)
        let overlaps = 0; const pairs = [];
        for (const p of root.querySelectorAll('*')) {
          const kids = Array.from(p.children).filter((k) => { const r = k.getBoundingClientRect(); const cs = getComputedStyle(k); return r.width > 2 && r.height > 2 && cs.position !== 'absolute' && cs.position !== 'fixed' && cs.position !== 'sticky' && cs.display !== 'contents' && cs.visibility !== 'hidden'; });
          if (kids.length > 60 || p.closest('svg')) continue; // 도식 안쪽 겹침은 도식 시험(선정기 scene 시험)이 잰다
          for (let i = 0; i < kids.length; i += 1) for (let j = i + 1; j < kids.length; j += 1) {
            // 도식 곡선(path)의 상자는 곡선이 지나지 않는 빈자리까지 덮어 글자 옆 자리도 겹침으로 잡는다 — 곡선×글자는 선정기 test_hertz_figure.py 가 선분 단위로 잰다. 여기서는 글자×글자·상자×상자만 본다.
            if (kids[i].tagName === 'path' || kids[j].tagName === 'path') continue;
            const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
            const ox = Math.min(a.right, b.right) - Math.max(a.left, b.left), oy = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
            if (ox > 1.5 && oy > 1.5) { overlaps += 1; if (pairs.length < 4) pairs.push(label(kids[i]) + ' × ' + label(kids[j])); }
          }
        }
        return { seen, out: out.slice(0, 6), outCount: out.length, overlaps, pairs };
      })()`);
      const bad = r.err ? 1 : r.outCount + r.overlaps;
      rows.push({ tag, scene: n, name, 요소: r.seen ?? 0, 창밖_잘림: r.outCount ?? 0, 겹침: r.overlaps ?? 0, 예: [...(r.out ?? []), ...(r.pairs ?? [])].slice(0, 4) });
      check(`${tag} 장면 ${n} ${name}: 겹침·잘림 0`, bad === 0, JSON.stringify(r));
      if (bad) defects.push(`장면 ${n} ${name} (${tag}): 겹침·잘림 ${bad} — ${JSON.stringify([...(r.out ?? []), ...(r.pairs ?? [])].slice(0, 4))}`);
    };
    const note0 = (n, 값) => { const row = rows.find((x) => x.tag === tag && x.scene === n && x.겹침 !== undefined); if (row) row.값 = 값; else rows.push({ tag, scene: n, 값 }); };

    // ---- 자료 준비: 옛 팩 셋(THK·NSK·MISUMI)만 먼저 넣는다(장면 1 의 대신하기 확인) ----
    await bridge.call('pack_probe', { path: packOf('BOOK') }); // 책은 새 팩 그대로
    for (const f of ['THK-fa9426eca5e7', 'NSK-fa9426eca5e7', 'MISUMI-fa9426eca5e7']) await bridge.call('pack_probe', { path: `${OLD}/${f}.odpack` });
    await c.cdp('Page.navigate', { url: server.url });
    await until('앱 시작', `!!document.querySelector('#new') && !!window.padWbParts`);
    for (let i = 0; i < 200 && !server.log.includes('doc_take_pending'); i += 1) await sleep(50); // 앱이 열기 대기열을 비운 뒤(시작 끝)
    await ev(theme === 'light' ? `document.documentElement.setAttribute('data-theme','light')` : `document.documentElement.removeAttribute('data-theme')`);
    await sleep(300);
    await click('#new');
    await until('새 문서', `document.querySelector('#tabs')?.children.length > 0`);

    // ---- 장면 1: 옛 팩 대체 확인 창 ----
    await ev(`window.__packPaths = ${JSON.stringify([packOf('PARTS')])}`);
    await click('#pack-import');
    await until('확인 창', `!!document.querySelector('.wb-shot-native')`);
    const askAll = await text('.wb-shot-native');
    check(`${tag} 장면 1: 확인 창 글이 옛 팩 세 개를 모두 말함`, ['MISUMI', 'NSK', 'THK'].every((n) => (askAll).includes(`옛 팩 ${n} 를 빼고`)), askAll);
    await shot(1, 'pack-replace-ask');
    await measure(1, '팩 대체 확인', '.wb-shot-native');
    const askText = await text('.wb-shot-native > div:nth-child(2)');
    await click('.wb-shot-native button[data-yes="true"]');
    await until('가져옴', `/팩 \\d+개를 넣었습니다|팩 넣기 결과/.test(document.body.innerText)`);
    const packsNow = JSON.parse(await ev(`window.__TAURI__.core.invoke('pack_list').then(JSON.stringify)`));
    check(`${tag} 장면 1: 가져온 뒤 PARTS 가 있고 옛 셋(THK·NSK·MISUMI)은 지워짐`, packsNow.some((p) => p.name === 'PARTS') && !packsNow.some((p) => ['THK', 'NSK', 'MISUMI'].includes(p.name)), JSON.stringify(packsNow.map((p) => p.name)));
    rows.push({ tag, scene: 1, name: '확인 창 글', 값: { 글: askText, 남은_팩: packsNow.map((p) => p.name) } });

    // ---- 장면 2: 빈 문서에서 '부품 넣기' → 부품 종류 화면(작업대 도구가 있는 종류만) ----
    await click('#parts-open');
    await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile, .wb-parts .wb-tool')`);
    const kinds = await text('.wb-parts .wb-tile, .wb-parts .wb-sub');
    const makers = await text('.wb-parts [aria-label="제조사"] .wb-pill');
    const toolsShown = await text('.wb-parts .wb-tool');
    note0(2, { 부품종류_화면: kinds, 제조사칩: makers || '(없음 — 제조사가 하나라 칩을 안 그림)', 도구: toolsShown });
    await shot(2, 'parts-kinds');
    await measure(2, '부품 종류', '.wb-panel');
    await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).find((b) => b.textContent.includes('직선 안내'))?.click()`); // 계산 도구 종류가 더해져 첫 타일이 LM 가이드가 아니다
    await until('도구 목록', `!!document.querySelector('.wb-parts .wb-tool')`);

    // ---- 장면 3: LM 가이드를 연 직후: 조건 0, 후보 전부, 판정 열 없음 ----
    await ev(`Array.from(document.querySelectorAll('.wb-tool')).find((b) => b.querySelector('.wb-tool-t')?.textContent === 'LM가이드 선정기')?.click()`); // ③-2a 로 'LM가이드 액추에이터' 등도 작업대를 얻어 제목을 정확히 맞춘다
    await until('작업대', `!!document.querySelector('.wb-work-panel .wb-table')`);
    await settle();
    const left3 = await text('.wb-count');
    note0(3, { 머리: left3, 조건칩: await text('.wb-cond .wb-applied:not(.wb-inchips)'), 헤더열: await text('.wb-table thead th') });
    check(`${tag} 장면 3: 남은 개수 머리와 판정 열 없음`, /\d+개 남음/.test(left3) && !/설치·하중|fS|Lh|정적|수명/.test(await text('.wb-table thead th')), left3);
    await shot(3, 'workbench-start');
    await measure(3, '작업대 처음', '.wb-panel');

    // ---- 준비: 작업대를 닫고 위쪽 변수 줄(m := 800 kg)을 실제 화면으로 더한 뒤 '바꾸기' 로 다시 연다(장면 10 에서 이 변수를 바꾼다) ----
    await click('.wb-head .primary');
    await until('판 닫힘', `!document.querySelector('.wb-panel')`);
    const regionIds = () => ev(`Array.from(document.querySelectorAll('#regions [data-region-id]')).map((e) => e.dataset.regionId)`);
    const selId = (await regionIds())[0];
    const setMath = async (id, source, needSI = true) => { // 원문 칸에 식을 치고 확정(blur)한다
      await ev(`(async () => { const r = document.querySelector('[data-region-id="${id}"]'); if (!r.querySelector('textarea')) r.querySelector('.raw').click(); await new Promise((x) => setTimeout(x, 300)); const t = r.querySelector('textarea'); t.focus(); t.value = ${JSON.stringify(source)}; t.dispatchEvent(new Event('input', { bubbles: true })); t.dispatchEvent(new Event('change', { bubbles: true })); t.blur(); })()`);
      await until('식 확정', `document.querySelector('[data-region-id="${id}"]').innerText.includes(${JSON.stringify(source)}) && document.querySelector('[data-region-id="${id}"]').innerText.includes(${needSI ? "'SI'" : "''"})`);
    };
    const addMath = async (source, at, needSI = true) => { // 수식 영역을 더해 위로 올린 뒤 원문 칸에 식을 친다(실제 화면 조작)
      const before = new Set(await regionIds());
      await click('#add');
      await until('수식 영역', `document.querySelectorAll('#regions [data-region-id]').length === ${before.size + 1}`);
      const id = (await regionIds()).find((i) => !before.has(i));
      for (let i = 0; i < 4 && (await regionIds()).indexOf(id) > at; i += 1) { await click(`[data-region-id="${id}"] .up`); await sleep(300); }
      await setMath(id, source, needSI);
      return id;
    };
    const mathId = await addMath(`m := ${MASS_KG} kg`, 0);
    const creqId = await addMath(`Creq := ${CREQ_KN} kN`, 1);
    check(`${tag} 준비: 변수 줄 둘이 선정기 영역 위에 있음`, JSON.stringify((await regionIds())) === JSON.stringify([mathId, creqId, selId]), JSON.stringify(await regionIds()));
    await click(`[data-region-id="${selId}"] .wb-change`);
    await until('작업대 다시', `!!document.querySelector('.wb-work-panel .wb-table')`);
    await settle();

    // ---- 장면 4: 시리즈·레일 폭 칩을 넣음: 'N개 남음', 0건이 될 값은 회색 ----
    const countOf = async () => Number(((await text('.wb-count')).match(/(\d+)개/) || [])[1]);
    const total = await countOf();
    const openCond = async () => { if (w < 900 && !(await ev(`document.querySelector('.wb-work').classList.contains('cond-open')`))) await click('.wb-cond-btn'); };
    const closeCond = async () => { if (w < 900 && (await ev(`document.querySelector('.wb-work').classList.contains('cond-open')`))) await click('.wb-cond-btn'); };
    await openCond();
    await ev(`Array.from(document.querySelectorAll('.wb-facet .wb-pill')).find((b) => b.dataset.fk === 'enum:series:HSR').click()`);
    await until('시리즈 칩 반영', `Number((document.querySelector('.wb-count')?.textContent.match(/(\\d+)개/) || [])[1]) < ${total}`);
    await settle();
    const afterSeries = await countOf();
    await fire('.wb-op-in', '40', 0); // 레일 폭 ≥ 40 mm
    await until('레일 폭 반영', `Number((document.querySelector('.wb-count')?.textContent.match(/(\\d+)개/) || [])[1]) < ${afterSeries}`);
    await settle();
    await sleep(300);
    const afterW = await countOf();
    const pills = await ev(`Array.from(document.querySelectorAll('.wb-facet .wb-pill')).map((b) => b.textContent + (b.classList.contains('zero') ? '(회색)' : '') + (b.getAttribute('aria-pressed') === 'true' ? '(켬)' : '')).join(' ')`);
    note0(4, { 전체: total, 시리즈_HSR: afterSeries, 레일폭_이상_40: afterW, 시리즈칩: pills, 넣은조건: await text('.wb-cond .wb-applied:not(.wb-inchips) .wb-chip') });
    check(`${tag} 장면 4: 칩을 넣을 때마다 개수가 줄어 0 이 아님`, total > afterSeries && afterSeries > afterW && afterW > 0, `${total} → ${afterSeries} → ${afterW}`);
    check(`${tag} 장면 4: 0건이 될 시리즈 값은 회색으로 막힘`, /\(회색\)/.test(pills), pills);
    await shot(4, 'workbench-facets');
    await measure(4, '시리즈·레일 폭 칩', '.wb-panel');

    // ---- 장면 5: 하중 묶음을 켬: fS 열이 생김, 미달 후보는 접히고 개수만 ----
    await openCond();
    for (let i = 0; i < 2; i += 1) { await click('.wb-cond .wb-applied:not(.wb-inchips) .wb-chip-x', 0); await settle(); await sleep(250); } // 조건 둘을 풀어 후보를 전부로 되돌린다
    const mass = (txt) => fire('[data-fk="pin:mass_kg"]', txt);
    // R0752: 검토 묶음은 처음부터 켜져 열린다(감사 지적 4) — 꺼져 있을 때만 켠다(누르면 끈다)
    const groupOn = (fk) => ev(`(() => { const b = document.querySelector('[data-fk="${fk}"]'); if (b.getAttribute('aria-checked') !== 'true') b.click(); return true; })()`);
    await groupOn('group:load');
    await settle();
    await mass('m'); // 문서 변수 m(800 kg)을 읽는다
    await until('fS 열', `Array.from(document.querySelectorAll('.wb-table thead th')).some((t) => /fS|정적/.test(t.textContent))`);
    await settle(); await sleep(400);
    const fold5 = await text('.wb-foot .wb-btn');
    const left5 = await text('.wb-count');
    const head5 = await text('.wb-table thead th');
    const fsCell = await text('.wb-table tbody tr:first-child td.wb-c-check');
    note0(5, { 머리: left5, 열: head5, 접힘단추: fold5, 첫줄_fS: fsCell, 판정칸수: await ev(`document.querySelectorAll('.wb-table tbody tr').length`) });
    check(`${tag} 장면 5: fS 열이 생기고 미달이 접혀 개수만 보임`, /fS|정적/.test(head5) && /미달 \d+개 접힘/.test(fold5), `${head5} // ${fold5}`);
    await shot(5, 'workbench-load');
    await measure(5, '하중 묶음', '.wb-panel');

    // ---- 장면 6: 수명 묶음: Lh 열, 기본값 칩과 직접 넣은 칩의 색 구분 ----
    await groupOn('group:life');
    await settle();
    await ev(`(() => { const d = document.querySelector('.wb-more'); if (d) d.open = true; })()`);
    await fire('[data-fk="pin:required_life_h"]', '30000');
    await until('Lh 열', `Array.from(document.querySelectorAll('.wb-table thead th')).some((t) => /Lh|수명/.test(t.textContent))`);
    await settle(); await sleep(400);
    const chipsTxt = await ev(`Array.from(document.querySelectorAll('.wb-inchips .wb-chip')).map((c) => c.className.replace('wb-chip ', '') + ':' + c.firstChild.textContent + '=' + c.children[1].textContent).join(' | ')`);
    const colors = await ev(`(() => { const f = (cls) => { const e = document.querySelector('.wb-inchips .wb-chip.' + cls); return e ? getComputedStyle(e).borderTopStyle + ' ' + getComputedStyle(e).backgroundColor + ' ' + getComputedStyle(e).color : null; }; return { direct: f('direct'), default: f('default') }; })()`);
    note0(6, { 머리: await text('.wb-count'), 열: await text('.wb-table thead th'), 입력칩: chipsTxt, 칩_모양: colors });
    check(`${tag} 장면 6: Lh 열이 생김`, /Lh|수명/.test(await text('.wb-table thead th')));
    check(`${tag} 장면 6: 직접 넣은 칩과 기본값 칩이 모양(점선·색)으로 구분됨`, !!colors.direct && !!colors.default && colors.direct !== colors.default, JSON.stringify(colors));
    await shot(6, 'workbench-life');
    await measure(6, '수명 묶음', '.wb-panel');

    // ---- 장면 7: 0건: "이 조건을 빼면 N개" ----
    await openCond();
    await fire('[data-fk="facet:C:ge"]', '99999');
    await until('0건', `!!document.querySelector('.wb-zero')`);
    await settle(); await sleep(300);
    const zeroText = await text('.wb-zero');
    note0(7, { 머리: await text('.wb-count'), 안내: zeroText });
    check(`${tag} 장면 7: 0건 안내에 '이 조건을 빼면 N개'`, /빼면 \d+개/.test(zeroText) || /이 조건 빼기/.test(zeroText), zeroText);
    await shot(7, 'workbench-zero');
    await measure(7, '0건', '.wb-panel');
    await click('.wb-hint .wb-btn');
    await until('0건 풀림', `!document.querySelector('.wb-zero')`);
    await settle();

    // ---- 장면 8: 셋을 체크해 비교 ----
    await closeCond();
    for (const i of [0, 1, 2]) await click('.wb-table .wb-cmp', i); // R0752: 비교 칸은 형번 칸 안
    await until('비교 표', `!!document.querySelector('.wb-cmp-table') && document.querySelectorAll('.wb-cmp-table thead th.wb-model').length === 3`);
    await settle(); await sleep(300);
    note0(8, { 비교: await text('.wb-compare .wb-sub'), 형번: await text('.wb-cmp-table thead th.wb-model'), 줄: await text('.wb-cmp-table tbody th') });
    await shot(8, 'workbench-compare');
    await measure(8, '셋 비교', '.wb-panel');
    for (let i = 0; i < 3; i += 1) await click('.wb-cmp-table .wb-chip-x', 0), await sleep(150);

    // ---- 장면 9: 고르고 닫음: 문서 영역의 증빙 ----
    await openCond();
    await fire('[data-fk="facet:C:ge"]', 'Creq'); // 요구 정격하중은 위쪽 변수 Creq(60 kN)를 읽는다
    await until('Creq 조건', `/Creq/.test(document.querySelector('.wb-cond .wb-applied:not(.wb-inchips)')?.textContent ?? '')`);
    await settle(); await sleep(300);
    const leftC = await text('.wb-count');
    await closeCond();
    await click('.wb-c-act .wb-btn', 0);
    await until('고름', `!!document.querySelector('.wb-picked .wb-picked-m')`);
    await settle();
    const picked = await text('.wb-picked-m');
    const errBefore = await text('.wb-note.error');
    const headBefore = await text('.wb-count');
    await click('.wb-head .primary');
    await until('판 닫힘', `!document.querySelector('.wb-panel')`);
    await sleep(500);
    const evNow = await text('.wb-ev .wb-snap'); await sleep(1500);
    const evLater = await text('.wb-ev .wb-snap');
    const docSnap = await ev(`(async () => { const t = document.querySelector('#tabs [data-doc-id], #tabs [data-id]'); const d = await window.__TAURI__.core.invoke('doc_summary', { id: 'd1' }); const r = d.regions.find((x) => x.kind === 'selector'); return JSON.stringify(r.selector.workbench && r.selector.workbench.snapshot) + ' | checks=' + JSON.stringify(r.selector.workbench && r.selector.workbench.checks); })()`);
    note0(9, { 증빙_후보수줄_닫은_직후: evNow, 증빙_후보수줄_2초_뒤: evLater, 문서_snapshot: docSnap, 닫기전_머리: headBefore, 닫기전_오류: errBefore, 고른것: picked, 증빙: await text('.wb-ev .wb-ev-row') });
    check(`${tag} 장면 9: 증빙에 조건·고른 형번·판정이 있음`, /조건/.test(await text('.wb-ev')) && picked.length > 0 && /(충족|미달)/.test(await text('.wb-ev .wb-ev-row:nth-child(2)')), await text('.wb-ev'));
    await shot(9, 'evidence');
    await measure(9, '문서 증빙', '#regions');

    // ---- 장면 10: 위쪽 변수를 바꿈: 영역에 '조건 밖' 칩 → 작업대를 다시 열어 가까운 대안 ----
    await setMath(creqId, `Creq := ${CREQ_NEW_KN} kN`);
    await until('조건 밖', `/조건 밖/.test(document.querySelector('.wb-ev')?.innerText ?? '')`, 15000);
    await sleep(500);
    note0(10, { 변수: `Creq ${CREQ_KN} → ${CREQ_NEW_KN} kN`, 증빙: await text('.wb-ev .wb-ev-row:nth-child(2)') });
    check(`${tag} 장면 10: 변수를 바꾸면 영역에 '조건 밖' 칩`, /조건 밖/.test(await text('.wb-ev')), await text('.wb-ev'));
    await shot(10, 'outside-evidence');
    await measure(10, '조건 밖 칩', '#regions');
    await click(`[data-region-id="${selId}"] .wb-change`);
    await until('작업대 다시', `!!document.querySelector('.wb-work-panel .wb-table') && !!document.querySelector('.wb-picked .wb-near')`);
    await settle(); await sleep(300);
    const nearTxt = await text('.wb-near .wb-btn');
    note0(10, { 대안: nearTxt, 고른것_상태: await text('.wb-picked-h'), 안내: await text('.wb-picked .wb-note') });
    check(`${tag} 장면 10: 가까운 대안 단추가 있음`, nearTxt.length > 0, nearTxt);
    await shot(10, 'outside-alternatives');
    await measure(10, '조건 밖·대안', '.wb-panel');
    const overflow10 = await ev(`(() => { const t = document.querySelector('.wb-cand .wb-table'); const box = t?.closest('.wb-scroll') || t?.parentElement; return t && box ? [t.scrollWidth, box.clientWidth, box.scrollWidth, !!t.querySelector('.wb-c-act .wb-btn')] : null; })()`);
    check(`${tag} 장면 10: 후보 표(판정 열 둘)가 가로 밀기 없이 창 폭 안에 들어옴(형번·판정·고르기 단추 보임)`, !!overflow10 && overflow10[2] <= overflow10[1] + 1 && overflow10[3], JSON.stringify(overflow10));
    await click('.wb-near .wb-btn', 0); // 대안 하나로 바꿔 조건 안으로 돌아온다
    await until('조건 안', `/조건 안/.test(document.querySelector('.wb-picked-h')?.innerText ?? '')`);
    await settle();
    await click('.wb-head .primary');
    await until('판 닫힘', `!document.querySelector('.wb-panel')`);
    await sleep(500);

    // ---- 장면 11: 인쇄 미리 보기: 조건 표·검토 표('안 봄' 포함)·후보 수 줄 — 실제 Rust 인쇄 요약(print_snapshot)을 인쇄 화면(print.html)에 그린다 ----
    const snap = await bridge.call('print_snapshot', { id: 'd1' });
    const pr = await openPage(w, 1250);
    await pr.c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `window.__PAD_PRINT__ = ${JSON.stringify(snap)};` });
    await pr.c.cdp('Page.navigate', { url: `${server.url}print.html` });
    await pr.c.until('인쇄 준비', `document.documentElement.dataset.ready === 'ready' || document.documentElement.dataset.ready === 'error'`, 30000);
    check(`${tag} 장면 11: 인쇄 화면이 오류 없이 그려짐`, (await pr.c.evaluate(`document.documentElement.dataset.ready`)) === 'ready');
    await sleep(500);
    const printTxt = await pr.c.evaluate(`Array.from(document.querySelectorAll('.wb-ptitle, .wb-ptable thead th, .wb-snap, .wb-picked-line')).map((e) => e.textContent.trim()).join(' | ')`);
    note0(11, { 인쇄_구성: printTxt, 검토표_줄: await pr.c.evaluate(`Array.from(document.querySelectorAll('.wb-ptable')).map((t) => Array.from(t.querySelectorAll('tbody tr')).map((r) => Array.from(r.children).map((c) => c.textContent.trim()).join('/')).join(' ; ')).join(' || ')`) });
    check(`${tag} 장면 11: 조건 표·검토 표·후보 수 줄이 있음`, /조건/.test(printTxt) && /검토/.test(printTxt) && /후보 \d+개 가운데/.test(printTxt), printTxt);
    await shot(11, 'print-preview', pr.c, true);
    await measure(11, '인쇄 미리 보기', '#doc', pr.c);
    pr.c.close();
    await browser.cdp('Target.closeTarget', { targetId: pr.targetId });

    // ---- 새 문서: 책 창 장면(12~15)은 빈 새 문서에서 — 장면 15 의 아래 수식이 `R.` 로 읽는 영역이 하나뿐이어야 한다 ----
    await click('#new');
    await until('새 문서 둘', `document.querySelectorAll('#tabs > *').length >= 2 && !document.querySelector('#regions [data-region-id]')`);
    await sleep(300);

    // ---- 장면 12: 책 창: 목차 아홉 부와 찾기 결과 ----
    await click('#book-open');
    await until('책 창', `!!document.querySelector('.wb-bookwork') && document.querySelectorAll('.wb-toc-h').length >= 9`);
    await sleep(500);
    const tocParts = await text('.wb-toc-h');
    note0(12, { 목차: tocParts });
    check(`${tag} 장면 12: 목차가 아홉 부`, (await ev(`document.querySelectorAll('.wb-toc > details.wb-toc-part').length`)) === 9, tocParts);
    if (w < 900) await click('.wb-toc-btn'); // 좁은 창: 목차 단추로 목차를 연다
    await shot(12, 'book-toc');
    await measure(12, '책 창 목차', '.wb-panel');
    if (w < 900 && (await ev(`document.querySelector('.wb-bookwork').classList.contains('toc-open')`))) await click('.wb-toc-btn');
    await ev(`(() => { const s = document.querySelector('.wb-search'); s.value = '헤르츠'; s.dispatchEvent(new Event('input', { bubbles: true })); })()`);
    await until('찾은 결과', `!!document.querySelector('.wb-found')`);
    if (w < 900) await click('.wb-toc-btn');
    const found = await text('.wb-found');
    note0(12, { 찾기: `헤르츠 → ${found}`, 찾은_항목: await text('.wb-entry') });
    check(`${tag} 장면 12: '헤르츠' 찾기에 결과가 있음`, /\d+개 찾음/.test(found) && (await text('.wb-entry')).includes('헤르츠'), found);
    await shot(12, 'book-search');
    await measure(12, '책 찾기', '.wb-panel');
    if (w < 900) await click('.wb-toc-btn');

    // ---- 장면 13: 헤르츠 장 단계 ④(점접촉): 하중을 바꾸기 전·뒤 ----
    await click('.wb-entry');
    await until('카드', `!!document.querySelector('.wb-chapter') && !!document.querySelector('.wb-figure svg') && /④/.test(document.querySelector('.wb-step-t')?.textContent ?? '')`);
    await sleep(600);
    const resultOf = (name) => ev(`(() => { const th = Array.from(document.querySelectorAll('.wb-results th')).find((t) => t.textContent.includes(${JSON.stringify(name)})); return th ? th.nextSibling.textContent.trim() : null; })()`);
    const p0Before = await resultOf('최대 접촉 압력');
    const fBefore = await ev(`document.querySelector('[data-fk="val:F_N"]').value || document.querySelector('[data-fk="val:F_N"]').placeholder`);
    await shot(13, 'hertz-point-before');
    await measure(13, '헤르츠 ④ 전', '.wb-panel');
    await fire('[data-fk="val:F_N"]', '800'); // 하중 8배
    await until('값 반영', `/800 N/.test(document.querySelector('.wb-figure')?.textContent ?? '')`, 15000);
    await sleep(500);
    const p0After = await resultOf('최대 접촉 압력');
    const num = (t) => Number(String(t).replace(/[^\d.]/g, ''));
    note0(13, { 하중_전: `${fBefore} N`, p0_전: p0Before, 하중_후: '800 N', p0_후: p0After, 비율: (num(p0After) / num(p0Before)).toFixed(3) });
    check(`${tag} 장면 13: 하중 8배 → 최대 압력 약 2배(세제곱근 법칙, ±2 %)`, Math.abs(num(p0After) / num(p0Before) - 2) < 0.04, `${p0Before} → ${p0After}`);
    await shot(13, 'hertz-point-after');
    await measure(13, '헤르츠 ④ 후', '.wb-panel');

    // ---- 장면 14: 단계 ⑦(표면 아래 응력) · 한계 초과 경고(④ 에서 하중을 크게) ----
    await click('[data-fk="step:7"]');
    await until('⑦', `/⑦/.test(document.querySelector('.wb-step-t')?.textContent ?? '') && /τ최대/.test(document.querySelector('.wb-figure')?.textContent ?? '')`);
    await sleep(500);
    note0(14, { 단계7_도식: (await text('.wb-figure text')).slice(0, 160), 단계7_τmax: await resultOf('표면 아래 최대 전단응력') });
    await shot(14, 'hertz-subsurface');
    await measure(14, '헤르츠 ⑦', '.wb-panel');
    await click('[data-fk="step:4"]');
    await fire('[data-fk="val:F_N"]', '5000');
    await until('한계 경고', `/한도를 넘음/.test(document.querySelector('.wb-figure')?.textContent ?? '')`, 15000);
    await sleep(500);
    note0(14, { 경고_글: (await ev(`(document.querySelector('.wb-figure')?.textContent.match(/p₀ 가 한도를 넘음[^]*?위험/) || [''])[0]`)), 경고_p0: await resultOf('최대 접촉 압력') });
    check(`${tag} 장면 14: 한계를 넘기면 도식에 '한도를 넘음' 경고`, /한도를 넘음/.test(await text('.wb-figure')));
    await shot(14, 'hertz-limit-warning');
    await measure(14, '헤르츠 한계 초과', '.wb-panel');
    await fire('[data-fk="val:F_N"]', '800');
    await sleep(700);

    // ---- 장면 15: '문서에 넣기' 뒤의 문서 영역과 아래 수식에서 결과를 읽은 줄 ----
    await click('.wb-side .primary');
    await until('넣음', `!!document.querySelector('.wb-side [role=status]')`);
    await esc();
    await until('책 창 닫힘', `!document.querySelector('.wb-panel')`);
    await sleep(800);
    const phys = (await regionIds())[0];
    const asIs = await text(`[data-region-id="${phys}"] .sel-top, [data-region-id="${phys}"] .chip, [data-region-id="${phys}"] .v-error`);
    note0(15, { 넣은_그대로: asIs.slice(0, 200) });
    await shot(15, 'book-insert-as-is');
    const bad15 = /오류|입력 view/.test(await text(`[data-region-id="${phys}"]`));
    if (bad15) defects.push(`장면 15 (${tag}): 책 창 '문서에 넣기' 직후 물리역학 영역이 오류 — '${(await text(`[data-region-id="${phys}"]`)).match(/입력 view[^.]*습니다/)?.[0] ?? '오류'}' (책 창이 단계 핀 view=4 를 숫자 글로 넣는데 Rust 핀 표에 view 가 없음 — pad-core/src/selector.rs:276)`);
    if (bad15) { // 알려진 어긋남을 피해 계속 간다: 사용자가 단계 칸을 '기본' 으로 돌리는 것과 같은 조작(핀 view 비움)
      await ev(`(() => { const s = document.querySelector('[data-region-id="${phys}"] select[aria-label="단계"]'); s.value = ''; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await sleep(1200);
    }
    const mathBelow = await addMath(`p_hertz := ${phys}.p0`, 1, false);
    await until('읽은 줄 결과', `/p_hertz/.test(document.querySelector('[data-region-id="${mathBelow}"]')?.innerText ?? '') && /\\d/.test(document.querySelector('[data-region-id="${mathBelow}"]')?.innerText.split('p_hertz')[1] ?? '')`, 15000);
    await sleep(500);
    const readTxt = await text(`[data-region-id="${mathBelow}"]`);
    const physTxt = await text(`[data-region-id="${phys}"]`);
    note0(15, { 영역_머리: physTxt.slice(0, 160), 읽은_줄: readTxt.slice(0, 120) });
    check(`${tag} 장면 15: 아래 수식이 영역 이름(id).p0 를 읽어 숫자를 냄`, /p_hertz/.test(readTxt) && /\d/.test(readTxt.replace('p_hertz', '').replace(/\br\d+\.p0\b/, '')), readTxt);
    await shot(15, 'book-region-and-read');
    await measure(15, '넣은 영역·읽은 줄', '#regions');

    // ---- 장면 17~19(③-1): 계산 도구·조회 도구 작업대와 옆 판 ----
    const openTool = async (family, title) => { // '부품 넣기' → 종류 타일 → 도구 단추(실제 화면 조작). 넣으면 작업대가 곧바로 열린다
      await click('#parts-open');
      await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile')`);
      await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).find((b) => b.textContent.includes(${JSON.stringify(family)}))?.click()`);
      await until('도구 목록', `!!document.querySelector('.wb-parts .wb-tool')`);
      await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tool')).find((b) => b.textContent.includes(${JSON.stringify(title)}))?.click()`);
      await until('도구 작업대', `!!document.querySelector('.wb-tool-panel .wb-toolwork')`, 20000);
      await settle();
    };
    const closeTool = async () => { await esc(); await until('판 닫힘', `!document.querySelector('.wb-panel')`); await sleep(400); };
    const kindsNow = await ev(`Array.from(document.querySelectorAll('#parts-open')).length`);
    check(`${tag} 장면 17: 부품 넣기 단추가 있음`, kindsNow === 1);
    await openTool('스프링', '코일 스프링');
    const groupsC = await text('.wb-tool-panel .wb-group .wb-sub');
    const moreC = await ev(`!!document.querySelector('.wb-tool-panel details.wb-more-all')`);
    const resC = await text('.wb-tool-panel .wb-cand');
    note0(17, { 묶음: groupsC, 더보기: moreC, 결과_앞: resC.slice(0, 160) });
    check(`${tag} 장면 17: 입력 묶음이 보이고 '더 보기' 가 있음`, groupsC.length > 0 && moreC, groupsC);
    check(`${tag} 장면 17: 결과 영역에 숫자가 있음`, /\d/.test(resC), resC.slice(0, 120));
    check(`${tag} 장면 17: 후보 표·'N개 남음' 이 없음(고르는 도구가 아님)`, !/개 남음/.test(await text('.wb-tool-panel .wb-count')) && !(await ev(`!!document.querySelector('.wb-tool-panel .wb-cand .wb-table')`)));
    await shot(17, 'calc-tool');
    await measure(17, '계산 도구 작업대', '.wb-panel');
    await closeTool();
    const calcId = (await regionIds()).at(-1);
    const calcEv = await text(`[data-region-id="${calcId}"]`);
    note0(17, { 영역: calcEv.slice(0, 200) });
    check(`${tag} 장면 17: 영역에 넣은 입력 칩이 있고 후보 수·검토 줄이 없음`, /\S/.test(calcEv) && !/후보 \d+개|안 봄/.test(calcEv), calcEv.slice(0, 160));
    await shot(17, 'calc-region');
    await measure(17, '계산 영역', '#regions');

    await openTool('기술자료 조회', '기술자료 조회');
    const tabCount = await ev(`document.querySelectorAll('.wb-tool-panel .wb-lookup tbody tr').length`);
    check(`${tag} 장면 18: 조회 표에 줄이 있음`, tabCount > 0, String(tabCount));
    await ev(`document.querySelector('.wb-tool-panel .wb-lookup tbody input[type=checkbox]')?.click()`);
    await settle();
    await until('쓴 줄 1', `/쓴 줄 1/.test(document.querySelector('.wb-tool-panel .wb-usedbox')?.innerText ?? '')`, 15000);
    note0(18, { 줄수: tabCount, 쓴_줄: (await text('.wb-tool-panel .wb-usedbox')).slice(0, 160) });
    await shot(18, 'lookup-tool');
    await measure(18, '조회 도구 작업대', '.wb-panel');
    await closeTool();
    const lookId = (await regionIds()).at(-1);
    const lookEv = await text(`[data-region-id="${lookId}"]`);
    check(`${tag} 장면 18: 영역에 쓴 줄 한 줄이 남음`, /쓴 줄|1줄|\d/.test(lookEv) && lookEv.length > 0, lookEv.slice(0, 160));
    note0(18, { 영역: lookEv.slice(0, 200) });
    await shot(18, 'lookup-region');

    // 옆 판: 넓은 창에서만 단추가 보이고, 누르면 문서가 가려지지 않는다
    await click(`[data-region-id="${calcId}"] .wb-change`);
    await until('계산 작업대 다시', `!!document.querySelector('.wb-tool-panel .wb-toolwork')`, 20000);
    await settle();
    const dockShown = await ev(`(() => { const b = document.querySelector('.wb-dock-btn'); return !!b && !b.hidden; })()`);
    check(`${tag} 장면 19: 옆 판 단추는 넓은 창(≥1100)에서만 보임`, dockShown === (w >= 1100), String(dockShown));
    if (w >= 1100) {
      await click('.wb-dock-btn');
      await sleep(400);
      const geo = await ev(`(() => { const p = document.querySelector('.wb-panel').getBoundingClientRect(); const a = document.querySelector('#regions').getBoundingClientRect(); return { docked: document.body.classList.contains('wb-docked'), panelLeft: p.left, appRight: a.right, inert: !!document.querySelector('[inert]'), modal: document.querySelector('.wb-panel').getAttribute('aria-modal') }; })()`);
      note0(19, geo);
      check(`${tag} 장면 19: 옆 판이면 문서가 판에 가려지지 않고 inert 가 없음`, geo.docked && geo.appRight <= geo.panelLeft + 1 && !geo.inert && geo.modal === 'false', JSON.stringify(geo));
      await shot(19, 'docked-calc');
      await measure(19, '옆 판', '.wb-panel');
      await ev(`document.querySelector('.wb-dock-btn').click()`);
      await sleep(300);
      check(`${tag} 장면 19: '전체 판으로' 를 누르면 옆 판이 풀림`, !(await ev(`document.body.classList.contains('wb-docked')`)));
    } else {
      await shot(19, 'narrow-no-dock');
    }
    await closeTool();
    check(`${tag} 장면 19: 닫으면 옆 판 표지가 사라짐`, !(await ev(`document.body.classList.contains('wb-docked')`)));

    // ---- 장면 20(③-3b): 책 창 물리역학 열 장 — 장마다 그 장의 값 칸·단계·도식·결과·출처만, 장을 바꾸면 단계가 기본으로, 문서에 넣기·인쇄가 장을 따른다 ----
    if (!(theme === 'light' && w === 640)) {
      const n20 = (값) => rows.push({ tag, scene: 20, 값 }); // 장마다 한 줄씩 남긴다(note0 은 장면 하나에 한 줄이라 덮어씀)
      const CH = [['hertz', '헤르츠'], ['beam', '보 굽힘'], ['buckling', '좌굴'], ['shaft', '비틀림'], ['fatigue', '피로'], ['bolt', '볼트'], ['screw', '나사'], ['inertia', '관성'], ['critical', '위험속도'], ['interference', '억지']];
      const PREFIX = { beam: 'bm_', buckling: 'bk_', shaft: 'sh_', fatigue: 'fg_', bolt: 'bt_', screw: 'sc_', inertia: 'mi_', critical: 'cv_', interference: 'ft_' };
      const OTHER = /^(bm|bk|sh|fg|bt|sc|mi|cv|ft)_/;
      const show = theme === 'light' ? ['beam', 'critical'] : CH.map((x) => x[0]); // 밝게는 둘만 찍는다
      const keysNow = () => ev(`Array.from(document.querySelectorAll('.wb-values [data-fk^="val:"]')).map((e) => e.dataset.fk.slice(4))`);
      const stepOn = () => ev(`document.querySelector('.wb-step.on')?.dataset.fk ?? ''`);
      await click('#book-open');
      await until('책 창', `!!document.querySelector('.wb-bookwork') && document.querySelectorAll('.wb-toc-h').length >= 9`);
      const pickChapter = async (id) => { // 실제 조작: (좁은 폭이면 목차 단추) → 물리역학 부 펼치기 → 장 항목 누르기
        if (w < 900 && !(await ev(`document.querySelector('.wb-bookwork').classList.contains('toc-open')`))) await click('.wb-toc-btn');
        if (!(await ev(`!!document.querySelector('[data-fk="entry:phys:${id}"]')`))) {
          await ev(`Array.from(document.querySelectorAll('.wb-toc-h')).find((s) => s.textContent.startsWith('물리역학')).click()`);
          await until('장 항목', `!!document.querySelector('[data-fk="entry:phys:${id}"]')`);
        }
        await click(`[data-fk="entry:phys:${id}"]`);
        await until(`${id} 카드`, `!!document.querySelector('.wb-chapter') && !!document.querySelector('.wb-figure svg') && !!document.querySelector('.wb-values') && document.querySelector('[data-fk="entry:phys:${id}"]')?.getAttribute('aria-current') === 'true'`, 20000);
        await sleep(450);
      };
      const first = {};
      for (const [id, word] of CH) {
        await pickChapter(id);
        const keys = await keysNow();
        const mine = id === 'hertz' ? keys.length > 0 && !keys.some((k) => OTHER.test(k)) : keys.length > 0 && keys.every((k) => k.startsWith(PREFIX[id]));
        check(`${tag} 장면 20 ${id}: 값 칸이 그 장의 것만 (${keys.length}칸)`, mine, keys.join(','));
        const steps = await ev(`Array.from(document.querySelectorAll('.wb-step')).map((b) => b.dataset.fk.slice(5) + ':' + b.getAttribute('aria-label'))`);
        const head = await text('.wb-chapter .wb-card-t');
        const lead = await text('.wb-chapter > .wb-card-s');
        first[id] = { 단계: steps, 기본: await stepOn() };
        const resRows = await ev(`Array.from(document.querySelectorAll('.wb-results tr')).slice(0, 4).map((r) => Array.from(r.children).slice(0, 3).map((c) => c.textContent.trim()).join(' ')).join(' ; ')`);
        const refsTxt = await ev(`(() => { const d = document.querySelector('.wb-refs'); if (!d) return ''; d.open = true; return d.innerText.replace(/\\s+/g, ' ').slice(0, 260); })()`);
        n20({ 장: id, 제목: head, 단계: steps, 기본단계: first[id].기본, 결과: resRows, 출처: refsTxt });
        check(`${tag} 장면 20 ${id}: 단계 칩이 응답의 단계 수만큼 (${steps.length})`, steps.length >= 5, steps.join(','));
        check(`${tag} 장면 20 ${id}: 결과 표가 있음`, resRows.length > 0, resRows);
        check(`${tag} 장면 20 ${id}: 출처에 확인 전 표시가 그대로`, /확인 전/.test(refsTxt), refsTxt);
        if (id === 'bolt' || id === 'screw') check(`${tag} 장면 20 ${id}: 설계북은 원리·부품 팩은 제조사 식이라는 안내 줄`, /설계북은 원리/.test(await text('.wb-chapter')), (await text('.wb-chapter')).slice(0, 160));
        if (show.includes(id)) { await shot(20, `chapter-${id}`); }
        for (let n = 0; n < steps.length; n += 1) { // 단계마다 도식이 그려지고 겹침·잘림이 0 이어야 한다
          await click('.wb-step', n);
          await until(`${id} 단계 ${n + 1}`, `document.querySelectorAll('.wb-step')[${n}]?.getAttribute('aria-selected') === 'true' && !!document.querySelector('.wb-figure svg')`, 20000);
          await sleep(250);
          await measure(20, `${id} 단계 ${n + 1}`, '.wb-panel');
          if (show.includes(id) && n === steps.length - 1) await shot(20, `chapter-${id}-last`);
        }
        const bad = await text('.wb-note.error');
        check(`${tag} 장면 20 ${id}: 어느 단계에서도 오류 글이 없음`, bad === '', bad);
      }
      // 장을 바꾸면 단계가 그 장의 기본으로 돌아간다: 보 → 마지막 단계 → 헤르츠 → 다시 보 = 처음 본 기본
      await pickChapter('beam');
      const nBeam = (await ev(`document.querySelectorAll('.wb-step').length`));
      await click('.wb-step', nBeam - 1);
      await until('보 마지막 단계', `document.querySelectorAll('.wb-step')[${nBeam - 1}]?.getAttribute('aria-selected') === 'true'`);
      await pickChapter('hertz');
      check(`${tag} 장면 20: 장을 바꾸면 헤르츠의 기본 단계(${first.hertz.기본})`, (await stepOn()) === first.hertz.기본, await stepOn());
      await pickChapter('beam');
      check(`${tag} 장면 20: 다시 보로 오면 보의 기본 단계(${first.beam.기본})`, (await stepOn()) === first.beam.기본, await stepOn());
      // 값 바꾸기 → 결과가 따라 움직이고, 핀 목록은 그 장 것만
      const rowOf = (name) => ev(`(() => { const th = Array.from(document.querySelectorAll('.wb-results th')).find((t) => t.textContent.includes(${JSON.stringify(name)})); return th ? th.nextSibling.textContent.trim() : null; })()`);
      const beamRow = await ev(`document.querySelector('.wb-results th')?.textContent ?? ''`);
      const before = await ev(`Array.from(document.querySelectorAll('.wb-results tr')).map((r) => r.children[1]?.textContent.trim()).join('|')`);
      await fire('[data-fk="val:bm_W_N"]', '4321');
      await until('값 반영', `/4321/.test(document.querySelector('.wb-figure')?.textContent ?? '') || Array.from(document.querySelectorAll('.wb-results tr')).map((r) => r.children[1]?.textContent.trim()).join('|') !== ${JSON.stringify(before)}`, 15000);
      await sleep(400);
      const after = await ev(`Array.from(document.querySelectorAll('.wb-results tr')).map((r) => r.children[1]?.textContent.trim()).join('|')`);
      n20({ 보_하중_전: before.slice(0, 120), 보_하중_후: after.slice(0, 120), 첫줄: beamRow });
      check(`${tag} 장면 20: 보 하중을 바꾸면 결과가 바뀜`, before !== after, `${before} → ${after}`);
      const pinsTxt = await text('.wb-pins li');
      check(`${tag} 장면 20: 핀 목록은 그 장(보)의 것만`, /chapter = "beam"/.test(pinsTxt) && /bm_W_N = 4321/.test(pinsTxt) && !OTHER.test(pinsTxt.replace(/bm_/g, '')) && !/F_N/.test(pinsTxt), pinsTxt);
      await shot(20, 'beam-changed');
      // 문서에 넣기 → 영역이 그 장으로 열림 → 인쇄 요약에 장 이름이 실림
      const had = new Set(await regionIds());
      await click('.wb-side .primary');
      await until('넣음', `!!document.querySelector('.wb-side [role=status]')`);
      await esc();
      await until('책 창 닫힘', `!document.querySelector('.wb-panel')`);
      await sleep(900);
      const added = (await regionIds()).find((i) => !had.has(i));
      const regionTxt = added ? await text(`[data-region-id="${added}"]`) : '';
      n20({ 넣은_영역: regionTxt.slice(0, 220) });
      check(`${tag} 장면 20: 넣은 영역이 보 장으로 열리고 오류가 없음`, !!added && /보 굽힘/.test(regionTxt) && !/오류|입력 .*습니다/.test(regionTxt), regionTxt.slice(0, 200));
      await shot(20, 'beam-inserted');
      await measure(20, '넣은 영역', '#regions');
      const pins = await ev(`(() => { const el = document.querySelector('[data-region-id="${added}"]'); return Array.from(el.querySelectorAll('input, select')).map((e) => (e.getAttribute('aria-label') || '') + '=' + e.value).join(' ; '); })()`);
      n20({ 영역_입력칸: pins.slice(0, 300) });
      const regionKeys = await ev(`Array.from(document.querySelectorAll('[data-region-id="${added}"] .sel-in')).map((e) => e.title)`);
      check(`${tag} 장면 20: 넣은 영역의 입력 칸이 보 장 것만 (${regionKeys.length}칸)`, regionKeys.includes('bm_W_N') && regionKeys.includes('chapter') && !regionKeys.some((k) => k === 'F_N' || /^(bk|sh|fg|bt|sc|mi|cv|ft)_/.test(k)), regionKeys.join(','));
      n20({ 영역_입력칸_키: regionKeys });
      const docId = await ev(`document.querySelector('#tabs [aria-selected="true"], #tabs .on')?.dataset?.id ?? ''`);
      const printed = await bridge.call('print_snapshot', { id: docId || 'd2' });
      const snapTxt = JSON.stringify(printed);
      n20({ 인쇄_요약_장_이름: /보 굽힘/.test(snapTxt), 인쇄_요약_길이: snapTxt.length });
      check(`${tag} 장면 20: 인쇄 요약에 장 이름이 보임`, /보 굽힘/.test(snapTxt), snapTxt.slice(0, 200));

      // ---- 장면 21(③-6): 넣은 보 영역 → 책에서 열기 → 값 바꿔 '이 영역에 적용' → 영역 값이 바뀜. 취소는 그대로, Enter 로도 열림, 되돌리기 한 번 ----
      const n21 = (값) => rows.push({ tag, scene: 21, 값 });
      const regIn = (k) => ev(`document.querySelector('[data-region-id="${added}"] .sel-in[title="${k}"]')?.value ?? null`);
      const ovl = (k) => ev(`document.querySelector('.wb-values [data-fk="val:${k}"]')?.value ?? null`);
      check(`${tag} 장면 21: 영역 머리에 '책에서 열기' 단추 하나`, (await ev(`document.querySelectorAll('[data-region-id="${added}"] .wb-book-open').length`)) === 1);
      const w0 = await regIn('bm_W_N');
      await shot(21, 'region-head');
      await measure(21, '영역 머리', `[data-region-id="${added}"]`);
      await click(`[data-region-id="${added}"] .wb-book-open`);
      await until('책 창(영역)', `!!document.querySelector('.wb-bookwork') && !!document.querySelector('.wb-values [data-fk="val:bm_W_N"]')`);
      await sleep(500);
      const open21 = { 장: await text('.wb-card-t'), 하중칸: await ovl('bm_W_N'), 적용단추: await ev(`!!document.querySelector('[data-fk="apply"]') && !document.querySelector('.wb-apply').hidden`), 닫기글: await text('.wb-head .wb-btn:last-child, .wb-panel-head .wb-btn:last-child') };
      n21({ 열린_모습: open21, 영역_하중: w0 });
      check(`${tag} 장면 21: 영역의 장(보)·핀 값(4321)으로 열림`, /보 굽힘/.test(open21.장) && String(open21.하중칸) === '4321', JSON.stringify(open21));
      check(`${tag} 장면 21: '이 영역에 적용'·'새로 넣기' 둘 다 있음`, open21.적용단추 && (await text('.wb-side [data-fk="insert"]')) === '새로 넣기', JSON.stringify(open21));
      await shot(21, 'book-from-region');
      await measure(21, '책 창(영역에서)', '.wb-panel');
      // 취소: 값을 바꿔도 닫으면 영역 그대로
      await fire('[data-fk="val:bm_W_N"]', '999');
      await sleep(500);
      await esc();
      await until('책 창 닫힘', `!document.querySelector('.wb-panel')`);
      await sleep(400);
      check(`${tag} 장면 21: 취소(Esc)면 영역 값 그대로`, (await regIn('bm_W_N')) === w0, `${w0} → ${await regIn('bm_W_N')}`);
      // Enter: 영역 안 단추 아닌 곳에 초점이 있을 때 책 창이 열림
      await ev(`(() => { const b = document.querySelector('[data-region-id="${added}"] .wb-ev-book'); b.tabIndex = -1; b.focus(); b.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); })()`);
      await until('Enter 로 책 창', `!!document.querySelector('.wb-bookwork')`);
      check(`${tag} 장면 21: 영역에서 Enter 가 책 창을 엶`, true);
      await until('값 칸', `!!document.querySelector('.wb-values [data-fk="val:bm_W_N"]')`);
      await fire('[data-fk="val:bm_W_N"]', '2000');
      await until('값 반영', `/2000/.test(document.querySelector('.wb-pins')?.textContent ?? '')`, 15000);
      await sleep(400);
      await shot(21, 'book-changed');
      await click('.wb-side [data-fk="apply"]');
      await until('책 창 닫힘(적용)', `!document.querySelector('.wb-panel')`);
      await until('영역 값 반영', `document.querySelector('[data-region-id="${added}"] .sel-in[title="bm_W_N"]')?.value.startsWith('2000')`, 15000);
      await sleep(900);
      const w1 = await regIn('bm_W_N');
      const regKeys21 = await ev(`Array.from(document.querySelectorAll('[data-region-id="${added}"] .sel-in')).map((e) => e.title)`);
      const regTxt21 = await text(`[data-region-id="${added}"]`);
      n21({ 적용_뒤_하중: w1, 영역_입력칸_키: regKeys21, 영역_글: regTxt21.slice(0, 200), 영역_수: (await regionIds()).length });
      check(`${tag} 장면 21: 적용하면 영역의 하중 핀이 2000 으로 바뀜`, /^2000/.test(w1), String(w1));
      check(`${tag} 장면 21: 적용은 영역을 늘리지 않음(되풀이 없음)`, (await regionIds()).filter((i) => i === added).length === 1 && regKeys21.includes('chapter'), regKeys21.join(','));
      check(`${tag} 장면 21: 적용 뒤 영역에 오류가 없음`, !/오류|입력 .*습니다/.test(regTxt21), regTxt21.slice(0, 160));
      await shot(21, 'region-applied');
      await measure(21, '적용한 영역', `[data-region-id="${added}"]`);
      // 되돌리기 한 번 → 원래 값
      await click('#undo');
      await until('되돌림', `document.querySelector('[data-region-id="${added}"] .sel-in[title="bm_W_N"]')?.value.startsWith('4321')`, 15000);
      check(`${tag} 장면 21: 되돌리기 한 번에 적용 전 값(4321)으로`, /^4321/.test(await regIn('bm_W_N')), String(await regIn('bm_W_N')));
    }

    // ---- 장면 22(③-7): 스프링 선정기 작업대의 '들어갈 자리' 도식 — 빈 자리 → 구멍·H1·H2 끌기(끌 땐 미리 보기만, 놓으면 입력 한 번) → 남은 개수 변화 → 되돌리기 한 번 → 한 형번 겹쳐 보기(끼는 형번 하나) ----
    {
      const n22 = (v) => note0(22, v);
      for (let i = 0; i < 4 && (await ev(`!!document.querySelector('.wb-panel')`)); i += 1) { await esc(); await sleep(400); }
      await click('#parts-open');
      await until('부품 판', `!!document.querySelector('.wb-parts .wb-tile')`);
      await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tile')).find((b) => b.textContent.includes('스프링'))?.click()`);
      await until('도구 목록', `!!document.querySelector('.wb-parts .wb-tool')`);
      await ev(`Array.from(document.querySelectorAll('.wb-parts .wb-tool')).find((b) => b.querySelector('.wb-tool-t')?.textContent === '스프링 선정기')?.click()`);
      await until('스프링 작업대', `!!document.querySelector('.wb-work-panel .wb-fit-svg') && !!document.querySelector('.wb-work-panel .wb-table')`, 30000);
      await settle();
      await openCond();
      const F22 = '.wb-work-panel .wb-fit';
      const slider = (role) => `${F22} .wb-fit-h.${role}`;
      const sliders = await ev(`Array.from(document.querySelectorAll('${F22} [role=slider]')).map((e) => e.dataset.role + ':' + e.getAttribute('aria-valuenow'))`);
      check(`${tag} 장면 22: 손잡이 넷(구멍·로드·H1·H2)이 aria-valuenow 와 함께 있음`, sliders.length === 4 && sliders.every((x) => /^(hole|rod|h1|h2):\d/.test(x)), JSON.stringify(sliders));
      check(`${tag} 장면 22: 도식이 조건 열 맨 위`, await ev(`document.querySelector('.wb-work-panel .wb-cond').firstElementChild === document.querySelector('${F22}')`));
      check(`${tag} 장면 22: 입력 칸 넷이 있음`, (await ev(`document.querySelectorAll('${F22} [data-fk^="fit:"]').length`)) === 4);
      const parkedStart = await ev(`Array.from(document.querySelectorAll('${F22} .wb-fit-h.parked')).map((e) => e.dataset.role).join(',')`);
      check(`${tag} 장면 22: 안 정한 값(H1 = 도구 기본값도 0)은 점선 쉼터에 있고 구멍 20·로드 8·H2 40 은 도구 기본값 그대로`, parkedStart === 'h1' && sliders.join() === 'hole:20,rod:8,h1:0,h2:40', parkedStart);
      const count22 = async () => (await text('.wb-count')).replace(/\s+/g, ' ');
      const c0 = await count22();
      n22({ 빈_자리_손잡이: sliders, 쉼터: parkedStart, 머리0: c0 });
      await ev(`document.querySelector('${F22}').scrollIntoView({ block: 'start' })`);
      await shot(22, 'fit-empty');
      await measure(22, '들어갈 자리 빈 자리', '.wb-panel');
      // 끌기 도구: 손잡이 중심에서 눈금으로 옮긴 위치까지 실제 마우스 이벤트로 끈다(놓기 전과 후의 입력 칸·머리를 따로 읽는다)
      const pt = async (role, target) => ev(`(() => { const svg = document.querySelector('${F22} svg'); const k = document.querySelector('${slider(role)} .wb-fit-knob'); k.scrollIntoView({ block: 'center' });
        const k2 = k.getBoundingClientRect(); const d = svg.dataset; const m = svg.getScreenCTM();
        const from = { x: k2.left + k2.width / 2, y: k2.top + k2.height / 2 };
        const mmv = ${JSON.stringify(target)}; const isDia = '${role}' === 'hole' || '${role}' === 'rod';
        const u = isDia ? { x: Number(d.cx) + mmv / 2 * Number(d.scale), y: 0 } : { x: 0, y: Number(d.base) - mmv * Number(d.scale) }; // 도식 좌표 → 화면 좌표(CTM)
        const p = new DOMPoint(u.x, u.y).matrixTransform(m);
        const to = isDia ? { x: p.x, y: from.y } : { x: from.x, y: p.y };
        return { from, to }; })()`);
      const mouse = (type, x, y) => c.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
      const field = (key) => ev(`document.querySelector('${F22} [data-fk="fit:${key}"]').value`);
      const dragTo = async (role, key, target) => {
        const { from, to } = await pt(role, target);
        const before = await field(key);
        await mouse('mousePressed', from.x, from.y);
        for (let i = 1; i <= 8; i += 1) await mouse('mouseMoved', from.x + ((to.x - from.x) * i) / 8, from.y + ((to.y - from.y) * i) / 8);
        const during = { 칸: await field(key), 손잡이: await ev(`document.querySelector('${slider(role)}').getAttribute('aria-valuenow')`) };
        await mouse('mouseReleased', to.x, to.y);
        await until('끌기 반영', `document.querySelector('${F22} [data-fk="fit:${key}"]').value !== ${JSON.stringify(before)}`, 10000);
        await settle();
        await sleep(300);
        return { before, during, after: await field(key), handle: await ev(`document.querySelector('${slider(role)}').getAttribute('aria-valuenow')`), count: await count22() };
      };
      const dHole = await dragTo('hole', 'hole_dia_mm', 30);
      check(`${tag} 장면 22: 구멍 끌기 — 끄는 동안 입력 칸은 그대로(미리 보기만, 손잡이 값은 앞서 감), 놓으면 칸이 30 mm`, dHole.during.칸 === dHole.before && dHole.during.손잡이 === '30' && /^30 mm$/.test(dHole.after), JSON.stringify(dHole));
      check(`${tag} 장면 22: 구멍 끌기 — 손잡이 aria-valuenow 가 30 으로 맞음`, Number(dHole.handle) === 30, dHole.handle);
      const dH1 = await dragTo('h1', 'install_length_mm', 50);
      check(`${tag} 장면 22: H1 끌기 → 설치 길이 칸 50 mm`, /^50 mm$/.test(dH1.after), JSON.stringify(dH1));
      const dH2 = await dragTo('h2', 'work_length_mm', 30);
      check(`${tag} 장면 22: H2 끌기 → 작동 길이 칸 30 mm`, /^30 mm$/.test(dH2.after), JSON.stringify(dH2));
      const groupsOn = await ev(`Array.from(document.querySelectorAll('.wb-work-panel .wb-switch')).map((b) => b.dataset.fk + '=' + b.getAttribute('aria-checked')).join(',')`);
      check(`${tag} 장면 22: 끌면 그 값의 검토 묶음(하중·길이, 끼움)이 켜짐`, /group:load=true/.test(groupsOn) && /group:fit=true/.test(groupsOn), groupsOn);
      const dHole2 = await dragTo('hole', 'hole_dia_mm', 14);
      check(`${tag} 장면 22: 구멍을 다시 14 mm 로 좁힘`, /^14 mm$/.test(dHole2.after), JSON.stringify(dHole2));
      const counts = [c0, dHole.count, dH1.count, dH2.count, dHole2.count];
      const passOf = (t) => Number((/충족 (\d+)/.exec(t) || [])[1]);
      check(`${tag} 장면 22: 끌 때마다 머리(남은·충족 개수)가 바뀌고 구멍을 좁히면 충족이 줄어듦`, new Set(counts).size >= 4 && passOf(dHole2.count) < passOf(dH2.count), JSON.stringify(counts));
      const stroke = await ev(`document.querySelector('${F22} .wb-fit-cap').textContent`);
      check(`${tag} 장면 22: 도식 아래 글이 스트로크 H1−H2 = 20 mm`, /스트로크 H1−H2 20 mm/.test(stroke), stroke);
      n22({ 구멍30: dHole, H1: dH1, H2: dH2, 구멍14: dHole2, 머리: counts, 묶음: groupsOn, 스트로크글: stroke });
      await shot(22, 'fit-dragged');
      await measure(22, '들어갈 자리 끈 뒤', '.wb-panel');
      // 키보드: 손잡이에 초점 → ArrowUp 0.5 mm, Shift+ArrowDown 5 mm
      await ev(`document.querySelector('${slider('h2')}').focus()`);
      const key22 = (k, shift) => ev(`document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: '${k}', shiftKey: ${!!shift}, bubbles: true, cancelable: true }))`);
      await key22('ArrowUp');
      await until('키 반영', `document.querySelector('${F22} [data-fk="fit:work_length_mm"]').value === '30.5 mm'`, 10000);
      await key22('ArrowDown', true);
      await until('Shift 키 반영', `document.querySelector('${F22} [data-fk="fit:work_length_mm"]').value === '25.5 mm'`, 10000);
      await settle();
      check(`${tag} 장면 22: 화살표 0.5 mm·Shift 5 mm 로 작동 길이가 30.5 → 25.5`, (await ev(`document.querySelector('${slider('h2')}').getAttribute('aria-valuenow')`)) === '25.5', await field('work_length_mm'));
      // 숫자 칸: 같은 입력을 바꾼다 → 손잡이가 따라 움직임
      await fire(`${F22} [data-fk="fit:work_length_mm"]`, '28');
      await until('숫자 칸 반영', `document.querySelector('${slider('h2')}').getAttribute('aria-valuenow') === '28'`, 10000);
      await settle();
      const groupField = await ev(`(document.querySelector('.wb-work-panel .wb-group [data-fk="pin:work_length_mm"]') || {}).value`);
      check(`${tag} 장면 22: 숫자 칸이 같은 입력(검토 묶음의 작동 길이 칸)을 바꿈`, /^28/.test(groupField ?? ''), String(groupField));
      // 되돌리기: 숫자 칸 한 번 = 한 단계. Ctrl+Z 한 번이면 28 이전 값(25.5)
      await ev(`document.activeElement?.blur?.()`);
      await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true, cancelable: true }))`);
      await until('되돌리기 반영', `document.querySelector('${slider('h2')}').getAttribute('aria-valuenow') !== '28'`, 10000).catch(() => {});
      await settle();
      const afterUndo = await ev(`document.querySelector('${slider('h2')}').getAttribute('aria-valuenow')`);
      check(`${tag} 장면 22: 되돌리기 한 번에 직전 값(25.5)으로`, afterUndo === '25.5', afterUndo);
      // 형번 겹쳐 보기: 켠 검토의 끼움 칸이 미달인 줄(접힌 미달을 펼쳐서)과 충족인 줄을 가리킨다
      if (!(await ev(`!!document.querySelector('.wb-work-panel .wb-foot [aria-expanded="true"]')`))) await ev(`document.querySelector('.wb-work-panel .wb-foot [aria-expanded]')?.click()`);
      await sleep(300);
      const rowInfo = await ev(`(() => { const heads = Array.from(document.querySelectorAll('.wb-work-panel .wb-table thead th')).map((t) => t.textContent); const at = heads.findIndex((t) => /끼움/.test(t));
        const rows = Array.from(document.querySelectorAll('.wb-work-panel .wb-cand tbody tr')).map((tr) => ({ m: tr.querySelector('th.wb-model')?.textContent, fit: tr.children[at]?.querySelector('.chip')?.dataset.status }));
        return { at, fail: rows.find((r) => r.fit === 'fail')?.m ?? null, pass: rows.find((r) => r.fit === 'pass')?.m ?? null, n: rows.length }; })()`); // R0752: 판정 칸은 값을 보이고 상태는 data-status
      check(`${tag} 장면 22: 끼움 미달인 형번과 충족인 형번이 각각 있음`, rowInfo.at > 0 && !!rowInfo.fail && !!rowInfo.pass, JSON.stringify(rowInfo));
      await mouse('mouseMoved', 3, 3); // 진짜 마우스를 표 밖(제목줄)에 둔다 — 표가 밀릴 때 마우스 밑의 줄이 멋대로 가리켜지지 않게
      const over = async (m) => { await ev(`(() => { const tr = Array.from(document.querySelectorAll('.wb-work-panel .wb-cand tbody tr')).find((t) => t.querySelector('th.wb-model')?.textContent === ${JSON.stringify(m)}); tr.scrollIntoView({ block: 'center' }); tr.dispatchEvent(new PointerEvent('pointerenter', { bubbles: false })); })()`); await sleep(200); };
      const out = async () => { await ev(`Array.from(document.querySelectorAll('.wb-work-panel .wb-cand tbody tr')).forEach((t) => t.dispatchEvent(new PointerEvent('pointerleave', { bubbles: false })))`); await sleep(100); };
      await over(rowInfo.pass);
      const okInfo = await ev(`({ 글: document.querySelector('${F22} .wb-fit-cap').textContent, 스프링선: document.querySelectorAll('${F22} .wb-fit-spring').length, 감김띠: document.querySelectorAll('${F22} .wb-fit-coil').length, 밀착선: document.querySelectorAll('${F22} .wb-fit-solid').length, 밀착글: document.querySelector('${F22} .wb-fit-solid-t')?.textContent ?? '', 경고벽: document.querySelectorAll('${F22} .wb-fit-wall.warn').length })`);
      check(`${tag} 장면 22: 끼움 충족 형번을 가리키면 자유 길이 L 이 겹쳐 그려지고 구멍 벽·로드에 경고 색이 없음(작동 길이 미달은 따로 표시될 수 있음)`, okInfo.스프링선 >= 1 && okInfo.경고벽 === 0 && !/끼임/.test(okInfo.글) && okInfo.글.includes(rowInfo.pass), JSON.stringify(okInfo));
      check(`${tag} 장면 22: 겹친 형번의 바깥·안지름이 감김 띠 둘로, 밀착 길이가 'Hs' 이름 붙은 점선 하나로 그려지고 글에도 값이 있음`, okInfo.감김띠 === 2 && okInfo.밀착선 === 1 && /^Hs \d/.test(okInfo.밀착글) && /바깥지름 [\d.]+/.test(okInfo.글) && /안지름 [\d.]+/.test(okInfo.글) && /밀착 길이 Hs [\d.]+/.test(okInfo.글) && !/응답에 없어/.test(okInfo.글), JSON.stringify(okInfo));
      await ev(`document.querySelector('${F22}').scrollIntoView({ block: 'start' })`); // 좁은 폭에서는 도식이 위쪽이라 줄에서 도식으로 올려 찍는다(가리킨 줄은 그대로)
      await shot(22, 'fit-overlay-ok');
      await out();
      await over(rowInfo.fail);
      const badInfo = await ev(`({ 글: document.querySelector('${F22} .wb-fit-cap').textContent, 경고벽: document.querySelectorAll('${F22} .wb-fit-wall.warn').length, 경고손잡이: document.querySelectorAll('${F22} .wb-fit-knob.warn').length })`);
      check(`${tag} 장면 22: 끼는 형번을 가리키면 구멍 벽·로드가 경고 색이고 글이 끼임을 말함`, badInfo.경고벽 === 2 && badInfo.경고손잡이 >= 1 && /끼임/.test(badInfo.글), JSON.stringify(badInfo));
      n22({ 끼움_미달_형번: rowInfo.fail, 충족_형번: rowInfo.pass, 충족_줄: okInfo, 미달_줄: badInfo });
      await ev(`document.querySelector('${F22}').scrollIntoView({ block: 'start' })`); // 좁은 폭에서는 도식이 위쪽이라 줄에서 도식으로 올려 찍는다(가리킨 줄은 그대로)
      await shot(22, 'fit-overlay-fail');
      await measure(22, '들어갈 자리 형번 겹침', '.wb-panel');
      await out();
      // 끝: 응답에 없는 값은 그리지 않는다 — 바깥지름·안지름·밀착 길이를 가리키는 글자가 도식 안에 없음
      check(`${tag} 장면 22: 겹친 형번이 없으면 감김 띠·밀착 점선·Hs 글이 없음(응답에 없는 값은 그리지 않는다)`, (await ev(`document.querySelectorAll('${F22} .wb-fit-coil, ${F22} .wb-fit-solid').length`)) === 0 && !/Hs|바깥|안지름|밀착/.test(await ev(`document.querySelector('${F22} svg').textContent`)));
      const hits = await ev(`Array.from(document.querySelectorAll('${F22} .wb-fit-hit')).map((h) => { const r = h.getBoundingClientRect(); return [Math.round(r.width * 10) / 10, Math.round(r.height * 10) / 10]; })`);
      check(`${tag} 장면 22: 손잡이 넷의 잡을 자리가 화면에서 44px 이상`, hits.length === 4 && hits.every(([w, h]) => w >= 43.5 && h >= 43.5), JSON.stringify(hits));
      await esc();
      await until('판 닫힘', `!document.querySelector('.wb-panel')`);
    }

    console.log(`${tag}: 단언 통과 ${passes} 실패 ${fails}`);
    c.close(); server.close(); bridge.close();
  }
}
browser.close(); chrome.kill();
if (OUT) await writeFile(join(OUT, 'summary.json'), JSON.stringify({ rows, defects, passes, fails }, null, 1));
console.log(`끝 — 통과 ${passes} / 실패 ${fails}${OUT ? ` — 캡처 ${OUT}` : ''}`);
for (const d of defects) console.log(`결함: ${d}`);
process.exit(fails ? 1 : 0);
