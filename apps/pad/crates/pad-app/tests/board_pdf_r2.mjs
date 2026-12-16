// 보드 4단계 결함 찾기 2회차: 판 파일 인쇄(PDF 원본)의 새 그리기(board_items)가 옛 그리기보다 근거를 줄이지 않는지 영역별로 맞댄다 —
// 같은 판을 board_items 가 있을 때/없을 때(옛 그리기) 인쇄 화면(print.html)에 그려 글을 대조한다. 옛 그리기에 있던 근거 글(그림 이름표·입력 이름·안 봄·오류 문구·판정·한 줄 요약)이 새 그리기에도 있어야 하고,
// 그림은 화면처럼 상자 크기 안(폭 120mm·높이 90mm)에 든다. 실제 패드 웹 + 실제 Rust 명령(examples/wb_bridge.rs) + 실제 wasm 팩(BOOK·PARTS), 판은 지어낸 것. Chrome 이 없으면 '건너뜀'.
// 실행: node crates/pad-app/tests/board_pdf_r2.mjs   환경: WB_BRIDGE · BOARD_PACKS · CHROME_PATH · BOARD_HOME · SMOKE_NO_SANDBOX · BOARD_WEB
import { mkdir, mkdtemp, readFile } from 'node:fs/promises';
import { existsSync, readdirSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { join, extname, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCdp } from './common/cdp.mjs';
import { startBridge } from './common/wb_real.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const WEB = process.env.BOARD_WEB ?? join(HERE, '..', 'web');
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/ErgoDesigner/target-board4/release/examples/wb_bridge`;
const PACKS = process.env.BOARD_PACKS ?? `${TMP}/ErgoDesigner/r0744-signed`;
const B = process.env.BOARD_HOME ?? `${TMP}/ErgoDesigner/board4/home`;
const CHROME = process.env.CHROME_PATH ?? `${HOME}/.cache/chrome-for-testing/chrome/linux-157.0.8103.78/chrome-linux64/chrome`;
if (!existsSync(CHROME)) { console.log('건너뜀: Chrome 없음'); process.exit(0); }
await mkdir(B, { recursive: true });
const packOf = (n) => join(PACKS, readdirSync(PACKS).find((f) => f.startsWith(`${n}-`) && f.endsWith('.odpack')));
const root = await mkdtemp(join(B, 'pdfr2-'));
let passes = 0, fails = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const bridge = await startBridge(BRIDGE, root);
for (const f of ['BOOK', 'PARTS']) await bridge.call('pack_probe', { path: packOf(f) });
const tools = await bridge.call('selector_tools');
const book = tools.find((t) => t.id === 'designbook');
const entries = book.inputs.find((i) => i.key === 'card').options.map((o) => o.value).filter((v) => v && v !== 'any');
const d = await bridge.call('doc_new', { board: true });
const apply = (op) => bridge.call('doc_apply', { id: d.id, op });
const add = (op) => apply({ op: 'add_card', ...op });
const pins = (o) => Object.entries(o).map(([pin, text]) => ({ pin, text }));
await add({ kind: 'handbook', x: 0, y: 0, width: 500, height: 460, title: '설계 편람', regions: [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(entries[3]) }] }] });
await add({ kind: 'handbook', x: 600, y: 0, width: 500, height: 460, title: '베어링', regions: [{ kind: 'selector', tool_id: 'partbook', inputs: pins({ card: '"deep_groove_ball_bearing"', bk_Fr_N: '1000 N', bk_Fa_N: '0 N', bk_n_rpm: '1500/min', bk_Lh_h: '20000 h', bk_fw: '1.2', bk_fs_min: '1.5' }) }] });
await add({ kind: 'selector', x: 0, y: 600, width: 480, height: 400, title: '액추에이터', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: pins({ mass_kg: '30 kg', v_m_s: '0.5 m/s', stroke_mm: '1200 mm', t_accel_s: '0.2 s', t_const_s: '2.2 s', t_decel_s: '0.2 s' }) }] });
await add({ kind: 'selector', x: 600, y: 600, width: 480, height: 400, title: 'LM 가이드', regions: [{ kind: 'selector', tool_id: 'lmguide', inputs: pins({ mass_kg: '500 kg' }) }] });
await add({ kind: 'selector', x: 1200, y: 600, width: 480, height: 400, title: '볼나사', regions: [{ kind: 'selector', tool_id: 'ballscrew', inputs: pins({ mass_kg: '100 kg', speed_m_s: '0.5 m/s', stroke_mm: '500 mm' }) }] });
await add({ kind: 'selector', x: 1200, y: 0, width: 480, height: 400, title: '베어링 선정', regions: [{ kind: 'selector', tool_id: 'bearing', inputs: pins({ Fr_N: '1000 N', n_rpm: '1500/min' }) }] });
await add({ kind: 'memo', x: 0, y: 1100, width: 300, height: 150, title: '제목만 있는 메모', regions: [] });
await add({ kind: 'table', x: 400, y: 1100, width: 300, height: 200, title: '표', regions: [{ kind: 'table' }] });
let sum = await bridge.call('doc_summary', { id: d.id });
const regs = sum.regions.filter((r) => r.kind === 'selector');
const byTool = {};
for (const r of regs) { const t = r.tool_id ?? r.spec?.tool_id ?? (JSON.stringify(r).match(/"tool_id":"(\w+)"/) || [])[1]; byTool[t] = r.id; }
// 작업대 상태(액추에이터): 조건·켠 묶음·검토·닫을 때 숫자 + 고른 형번
const act = sum.results?.[byTool.actuator]?.selector;
const wbState = { facets: [{ key: 'series', op: 'in', values: ['SKR'] }, { key: 'shaft_dia_mm', op: 'le', value: 20 }], groups: ['load', 'motion'], checks: ['fs', 'speed'], snapshot: { total: 20, left: 8, pass: 5, at: '2026-12-12 10:00' } };
await apply({ op: 'set_selector', region: byTool.actuator, inputs: pins({ mass_kg: '30 kg', v_m_s: '0.5 m/s', stroke_mm: '1200 mm', t_accel_s: '0.2 s', t_const_s: '2.2 s', t_decel_s: '0.2 s' }), selection: act?.report?.model ? JSON.stringify({ series: act.report.model.replace(/[0-9].*/, ''), model: act.report.model }) : '', workbench: wbState });
// 쓴 줄
const hbT = sum.results?.[byTool.designbook]?.selector?.report?.card?.tables?.[0];
if (hbT) await apply({ op: 'set_selector_evidence', region: byTool.designbook, reason: '시험 선정 이유', used: [{ table: String(hbT.title ?? ''), table_index: 0, row: 2, columns: hbT.columns.map(String), cells: hbT.rows[2].map(String) }] });
const path = join(root, 'cmp.odboard');
await bridge.call('doc_save_as', { id: d.id, path });
const snap = await bridge.call('print_snapshot', { id: d.id });
await bridge.call('doc_export', { id: d.id, format: 'md', path: join(root, 'm.md') });
bridge.close();
const withItems = snap.regions.filter((r) => r.board_items).map((r) => r.id);
const stripped = JSON.parse(JSON.stringify(snap)); for (const r of stripped.regions) delete r.board_items;
const MIME = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.svg': 'image/svg+xml' };
const server = createServer(async (req, res) => { const p = decodeURIComponent(new URL(req.url, 'http://x').pathname); if (p.includes('..')) return void res.writeHead(400).end(); let body; try { body = await readFile(join(WEB, p === '/' ? 'print.html' : p)); } catch { return void res.writeHead(404).end(); } res.writeHead(200, { 'content-type': MIME[extname(p)] ?? 'application/octet-stream' }).end(body); });
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const profile = await mkdtemp(join(B, 'chrome-'));
const chrome = spawn(CHROME, [...(process.env.SMOKE_NO_SANDBOX === '1' ? ['--no-sandbox'] : []), '--headless=new', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_CONFIG_HOME: join(profile, 'config'), XDG_CACHE_HOME: join(profile, 'cache'), XDG_DATA_HOME: join(profile, 'data') } });
process.on('exit', () => chrome.kill());
const ws = await new Promise((ok) => { let buf = ''; chrome.stderr.on('data', (x) => { buf += x; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); }); });
const br = createCdp({ timeoutMs: 60000 }); await br.connect(ws);
async function render(s) {
  const { targetId } = await br.cdp('Target.createTarget', { url: 'about:blank' });
  const c = createCdp({ timeoutMs: 60000, untilMs: 30000 });
  await c.connect(ws.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
  await c.cdp('Page.enable'); await c.cdp('Runtime.enable');
  await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `window.__PAD_PRINT__ = ${JSON.stringify(s)}; window.__TAURI__ = { core: { invoke: async () => null } };` });
  await c.cdp('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/print.html` });
  await c.until('준비', 'document.documentElement.dataset.ready !== undefined');
  const out = await c.evaluate(`(() => ({ ready: document.documentElement.dataset.ready, regions: [...document.querySelectorAll('.pregion')].map((e) => ({ cls: e.className, text: e.innerText,
    svgs: [...e.querySelectorAll('svg')].map((s) => { const r = s.getBoundingClientRect(); return { w: Math.round(r.width), h: Math.round(r.height) }; }), caps: [...e.querySelectorAll('.hb-fig-cap')].map((x) => x.textContent) })), width: document.body.clientWidth }))()`);
  c.close();
  return out;
}
const a = await render(snap), o = await render(stripped);
br.close(); chrome.kill(); server.close();
check('인쇄 화면이 다 그려졌다(ready)', a.ready === 'ready' && o.ready === 'ready', `${a.ready} ${o.ready}`);
check('board_items 가 선정기 영역 여섯에 실렸다', withItems.length >= 6, String(withItems.length));
check('영역 수가 같다', a.regions.length === o.regions.length, `${a.regions.length} ${o.regions.length}`);
// 옛 줄을 새 글에서 찾는다: 공백·쉼표·괄호·대괄호 차이(원문 '출처 · 출처' 붙여 찍기 ↔ '출처, 출처')는 무시.
const norm = (s) => s.replace(/(\d),(\d{3})/g, '$1$2').replace(/[\s,()\[\]]/g, '');
// 화면 조작·이름표라서 내보내기에 없어도 되는 옛 줄(이유): '쓴 값'→'쓴 줄(★ 별표한 줄)' 로 이름이 바뀜(1회차) · 그림 이름표 '형상'→'<제목> 그림' · 입력 묶음 머리 · 닫을 때 기준 줄은 아래에서 따로 맞댐 · 분류 칩 줄은 분류·표 꼬리표를 따로 맞댐
const UI_ONLY = [/^쓴값$/, /^형상$/, /^입력\d+개기본값$/, /^닫을때기준/, /사용자편람표확인전$/];
const rows = [];
a.regions.forEach((r, i) => {
  if (!/selector|table/.test(r.cls)) return;
  const nt = norm(r.text);
  const lost = o.regions[i].text.split('\n').map(norm).filter((s) => s && !nt.includes(s) && !UI_ONLY.some((re) => re.test(s)));
  rows.push([i, lost]);
  check(`영역 ${i}: 옛 PDF 에 있던 근거 줄이 새 PDF 에도 있다`, lost.length === 0, `빠진 줄 ${lost.length}: ${JSON.stringify(lost.slice(0, 5))}`);
});
const sel = a.regions.map((r, i) => ({ r, o: o.regions[i], i })).filter((x) => /selector/.test(x.r.cls));
const where = (name) => sel.filter((x) => x.r.text.includes(name));
// 1. 카드 그림: 그림 개수가 옛 그리기보다 줄지 않고 이름표가 붙는다
const books = sel.filter((x) => x.o.svgs.length > 0);
check('옛 PDF 에 그림이 있던 카드가 있다(시험 자료)', books.length >= 1, '그림 있는 카드 0');
for (const x of books) {
  check(`영역 ${x.i}: 그림 개수가 옛 그리기보다 적지 않다`, x.r.svgs.length >= x.o.svgs.length, `${x.r.svgs.length} < ${x.o.svgs.length}`);
  check(`영역 ${x.i}: 그림마다 이름표(…그림/…치수)가 있다`, x.r.caps.length >= x.r.svgs.length && x.r.caps.every((c) => /그림|치수/.test(c)), JSON.stringify(x.r.caps));
  check(`영역 ${x.i}: 그림이 상자(폭 120mm·높이 90mm) 안에 든다`, x.r.svgs.every((s) => s.w <= 456 && s.h <= 342), JSON.stringify(x.r.svgs));
}
check('"그림은 옮기지 못했습니다" 줄이 PDF 에 없다', !a.regions.some((r) => r.text.includes('그림은 옮기지 못했습니다')));
// 2. 카드형 결과: 도구 띠·판정·한 줄 요약·입력 이름
const cardsOnly = sel.filter((x) => /카드 보기 \(card\)/.test(x.o.text));
check('카드형 결과 둘(편람·북)이 있다', cardsOnly.length >= 2, String(cardsOnly.length));
for (const x of cardsOnly) {
  const olines = x.o.text.split('\n').map((s) => s.trim()).filter(Boolean);
  const inputs = olines.filter((l) => /\(\w+\): /.test(l));
  check(`영역 ${x.i}: 입력 이름·값 줄(${inputs.length})이 새 PDF 에 있다`, inputs.length > 0 && inputs.every((l) => norm(x.r.text).includes(norm(l))), JSON.stringify(inputs.filter((l) => !norm(x.r.text).includes(norm(l)))));
  const headline = olines.find((l) => /^맞는 .*개$/.test(l));
  check(`영역 ${x.i}: 한 줄 요약('${headline}')이 새 PDF 에 있다`, headline && x.r.text.includes(headline));
  check(`영역 ${x.i}: 판정 이름표('참고')가 새 PDF 에 있다`, /참고/.test(x.r.text.split('\n')[0]), x.r.text.split('\n')[0]);
}
// 3. 작업대 상태가 저장 안 된 영역: '안 봄 / 조건 없음' 줄
const review = (t) => (t.match(/안 봄\s+조건 없음/g) || []).length;
const wbRegions = sel.filter((x) => review(x.o.text) > 0);
check('작업대 검토 줄이 있는 영역이 있다(시험 자료)', wbRegions.length >= 3, String(wbRegions.length));
for (const x of wbRegions) check(`영역 ${x.i}: '안 봄 / 조건 없음' 줄 수가 옛 PDF 와 같다`, review(x.r.text) === review(x.o.text), `${review(x.r.text)} ≠ ${review(x.o.text)}`);
// 4. 계산 오류 영역: 실제 오류 문구
const err = sel.find((x) => x.o.text.includes('객체여야 합니다'));
check('오류 영역(시험 자료)이 있다', !!err);
if (err) {
  check('오류 문구가 새 PDF 에 있다', err.r.text.includes('selection 은 {series, model} 객체여야 합니다'), err.r.text.slice(0, 200));
  check('오류 영역에 "계산 결과 없음" 이 없다', !err.r.text.includes('계산 결과 없음'));
  check('오류 영역의 띠에 \'오류\' 가 있다', /오류/.test(err.r.text.split('\n')[0]), err.r.text.split('\n')[0]);
}
// 5. 판정 표 계산 열 서식: 화면(14,597)과 같고 소수 셋 글('14597.285')이 아니다
const judged = a.regions.filter((r) => /계산 판/.test(r.text) && /판정/.test(r.text) && /14,597|14597/.test(r.text));
check('구매품북 판정 표의 계산 열이 화면 서식(쉼표·정수)이다', judged.some((r) => /14,597/.test(r.text)) && !judged.some((r) => /14597\.285/.test(r.text)), judged.map((r) => (r.text.match(/14[,.\d]*597[.\d]*/g) || []).join(' ')).join(' | '));
check('"1500.0" 같은 소수점 꼬리 칸이 PDF 에 없다', !a.regions.some((r) => /\b\d+\.0\b(?!\d)/.test(r.text.split('\n').filter((l) => /\t/.test(l)).join('\n'))), '');
console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
