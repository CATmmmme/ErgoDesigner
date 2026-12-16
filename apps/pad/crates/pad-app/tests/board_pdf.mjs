// 보드 4단계 결함 찾기 1회차 2: 같은 판의 md 내보내기와 인쇄(print.html, PDF 원본)가 같은 모습인지 잰다 — 표(머리·줄 수)·'본 줄(n줄 중 m줄)'·★·판정 열·부품 표·쓴 줄 이름.
// 실제 패드 웹(print.html + print.js) + 실제 Rust 명령(examples/wb_bridge.rs)·실제 wasm 팩(BOOK·PARTS) 위에서 지어낸 판으로 잰다. Chrome 이 없으면 '건너뜀'.
// 실행: node crates/pad-app/tests/board_pdf.mjs   환경: WB_BRIDGE · BOARD_PACKS · CHROME_PATH · BOARD_HOME · SMOKE_NO_SANDBOX · BOARD_WEB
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
const root = await mkdtemp(join(B, 'pdfm-'));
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
await add({ kind: 'handbook', x: 0, y: 0, width: 500, height: 460, title: '설계 편람', regions: [{ kind: 'selector', tool_id: 'designbook', inputs: [{ pin: 'card', text: JSON.stringify(entries[3]) }] }] });
const bk = { card: '"deep_groove_ball_bearing"', bk_Fr_N: '1000 N', bk_Fa_N: '0 N', bk_n_rpm: '1500/min', bk_Lh_h: '20000 h', bk_fw: '1.2', bk_fs_min: '1.5' };
await add({ kind: 'handbook', x: 600, y: 0, width: 500, height: 460, title: '베어링', regions: [{ kind: 'selector', tool_id: 'partbook', inputs: Object.entries(bk).map(([pin, text]) => ({ pin, text })) }] });
await add({ kind: 'table', x: 0, y: 600, width: 300, height: 200, title: '표', regions: [{ kind: 'table' }] });
await add({ kind: 'parts', x: 400, y: 600, width: 480, height: 400, title: '부품 후보', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
// 선정기 카드(사람이 고르지 않음 → 엔진 추천) + 부품 카드로 가는 pick 선: 부품 표의 그 줄은 '추천' 이지 '고른 줄' 이 아니다(결함 찾기 1회차 3, 재현 cli/s7)
await add({ kind: 'selector', x: 1000, y: 600, width: 400, height: 400, title: '선정', regions: [{ kind: 'selector', tool_id: 'actuator', inputs: [] }] });
{
  const cur = (await bridge.call('doc_summary', { id: d.id })).board;
  const parts = cur.nodes.find((n) => n.kind === 'parts'), pick = cur.nodes.find((n) => n.kind === 'selector' && n.title === '선정');
  await apply({ op: 'board_patch', edges: { e1: { id: 'e1', fromNode: pick.id, toNode: parts.id, kind: 'pick' } } });
}
const path = join(root, '측정.odboard');
await bridge.call('doc_save_as', { id: d.id, path });
let sum = await bridge.call('doc_summary', { id: d.id });
const regionOf = (tool) => sum.regions.find((r) => r.kind === 'selector' && (r.tool_id === tool || r.spec?.tool_id === tool || JSON.stringify(r).includes(`"tool_id":"${tool}"`)))?.id;
const ids = { hb: regionOf('designbook'), pb: regionOf('partbook'), pk: regionOf('actuator') };
const tableId = sum.regions.find((r) => r.kind === 'table')?.id;
const rep = (id) => sum.results?.[id]?.selector?.report;
console.log('regions', JSON.stringify(ids), tableId, 'hbtables', rep(ids.hb)?.card?.tables?.length, 'pbtables', rep(ids.pb)?.card?.tables?.length);
// 편람: 표 0 의 5번째 줄을 별표하고, 첫 열 첫 값 칩만 켠다
const t0 = rep(ids.hb).card.tables[0];
const used = [{ table: String(t0.title ?? ''), table_index: 0, row: 5, columns: t0.columns.map(String), cells: t0.rows[5].map(String) }];
await apply({ op: 'set_selector_evidence', region: ids.hb, used });
// 부품: 지어낸 별표 줄
await apply({ op: 'set_selector_evidence', region: ids.pk, used: [{ table: '후보 형번', table_index: 0, row: 0, columns: ['형번', '질량 kg'], cells: ['지어낸-1', '1.5'] }] });
// 표 카드: 칸 넣기
await apply({ op: 'kind', region: tableId, kind: 'table', spec: { columns: [{ name: 'a' }, { name: 'b' }], cells: [['1', '가'], ['2', '나'], ['3', '가']] } });
const brd = JSON.parse(JSON.stringify((await bridge.call('doc_summary', { id: d.id })).board));
const node = (id) => brd.nodes.find((n) => n.regions?.includes(id));
const pbt = rep(ids.pb).card.tables[2];
const views = {
  [node(ids.hb).id]: { rows: [{ table: 0, col: String(t0.columns[0]), at: 0, keep: [String(t0.rows[0][0])] }] },
  [node(ids.pb).id]: { rows: [{ table: 2, col: String(pbt.columns[0]), at: 0, keep: [String(pbt.rows[0][0]), String(pbt.rows[1][0])] }] },
  [node(tableId).id]: { rows: [{ table: 0, col: 'b', at: 1, keep: ['가'] }] },
};
const nodes = Object.fromEntries(Object.entries(views).map(([id, view]) => [id, { ...brd.nodes.find((n) => n.id === id), view }]));
await apply({ op: 'board_patch', nodes });
await bridge.call('doc_save', { id: d.id });
await bridge.call('doc_export', { id: d.id, format: 'md', path: join(root, 'm.md') });
const snap = await bridge.call('print_snapshot', { id: d.id });
bridge.close();
const md = await readFile(join(root, 'm.md'), 'utf8');
// 인쇄 화면(print.html)을 실제 Chrome 으로 띄워 DOM 을 잰다
const MIME = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.json': 'application/json', '.svg': 'image/svg+xml' };
const server = createServer(async (req, res) => {
  const p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (p.includes('..')) return void res.writeHead(400).end();
  let body; try { body = await readFile(join(WEB, p === '/' ? 'print.html' : p)); } catch { return void res.writeHead(404).end(); }
  res.writeHead(200, { 'content-type': MIME[extname(p)] ?? 'application/octet-stream' }).end(body);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const profile = await mkdtemp(join(B, 'chrome-'));
const args = ['--headless=new', '--disable-gpu', `--user-data-dir=${profile}`, '--remote-debugging-port=0', 'about:blank'];
if (process.env.SMOKE_NO_SANDBOX === '1') args.unshift('--no-sandbox');
const chrome = spawn(CHROME, args, { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_CONFIG_HOME: join(profile, 'config'), XDG_CACHE_HOME: join(profile, 'cache'), XDG_DATA_HOME: join(profile, 'data') } });
process.on('exit', () => chrome.kill());
const ws = await new Promise((ok) => { let buf = ''; chrome.stderr.on('data', (x) => { buf += x; const m = /DevTools listening on (ws:\/\/\S+)/.exec(buf); if (m) ok(m[1]); }); });
const br = createCdp({ timeoutMs: 60000 });
await br.connect(ws);
const { targetId } = await br.cdp('Target.createTarget', { url: 'about:blank' });
const c = createCdp({ timeoutMs: 60000, untilMs: 30000 });
await c.connect(ws.replace(/\/devtools\/browser\/.*/, `/devtools/page/${targetId}`));
await c.cdp('Page.enable'); await c.cdp('Runtime.enable');
await c.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `window.__PAD_PRINT__ = ${JSON.stringify(snap)}; window.__TAURI__ = { core: { invoke: async () => null } };` });
await c.cdp('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/print.html` });
await c.until('준비', 'document.documentElement.dataset.ready !== undefined');
const pdf = await c.evaluate(`(() => ({
  ready: document.documentElement.dataset.ready,
  text: document.body.textContent,
  tables: [...document.querySelectorAll('.pregion table')].map((t) => { const rows = [...t.querySelectorAll('tr')]; const head = [...rows[0].children].map((x) => x.textContent.trim()); return { head: head.join('|'), data: rows.length - 1 }; }),
}))()`);
c.close(); br.close(); chrome.kill(); server.close();

// md 의 표: '|' 로 시작하는 연속 줄 = 머리 · 구분 · 자료 줄들
const mdTables = [];
for (const blk of md.split(/\n\n+/)) {
  const ls = blk.split('\n').filter((l) => l.startsWith('|'));
  if (ls.length >= 2 && /^\|(\s*:?-+:?\s*\|)+$/.test(ls[1].trim())) mdTables.push({ head: ls[0].slice(1, -1).split('|').map((x) => x.trim().replace(/\\([\[\]])/g, '$1')).join('|'), data: ls.length - 2 });
}
const count = (s, re) => (s.match(re) || []).length;
const seenOf = (s) => [...s.matchAll(/본 줄\((\d+)줄 중 (\d+)줄\)/g)].map((m) => `${m[1]}→${m[2]}`);
check('인쇄 화면이 다 그려졌다(ready)', pdf.ready === 'ready', String(pdf.ready));
check('md 에 거른 표의 \'본 줄\' 이 있다(시험 자료가 거른 상태)', seenOf(md).length >= 3, JSON.stringify(seenOf(md)));
check('\'본 줄(n줄 중 m줄)\' 이 md 와 PDF 에서 같다', JSON.stringify(seenOf(pdf.text)) === JSON.stringify(seenOf(md)), `${JSON.stringify(seenOf(pdf.text))} ≠ ${JSON.stringify(seenOf(md))}`);
check('표(머리·자료 줄 수)가 md 와 PDF 에서 같은 차례로 같다', JSON.stringify(pdf.tables) === JSON.stringify(mdTables), `PDF ${JSON.stringify(pdf.tables)}\n  md ${JSON.stringify(mdTables)}`);
check('쓴 줄 이름: PDF 도 \'쓴 줄(★ 별표한 줄)\' (\'쓴 값\' 아님)', pdf.text.includes('쓴 줄(★ 별표한 줄)') === md.includes('쓴 줄(★ 별표한 줄)') && !/쓴 값/.test(pdf.text));
check('거른 판정 표(실제 BOOK 구매품북 베어링)가 판정 열·계산 열을 지닌다(2줄)', mdTables.some((t) => t.head.includes('|판정|P (N)|') && t.data === 2), JSON.stringify(mdTables.filter((t) => t.head.includes('판정')).map((t) => t.data)));
check('부품 표: 엔진 추천은 \'추천\' 이지 \'고른 줄\' 이 아니다(md·PDF 같다)', /\| 추천[^|]*\| [^|]+ \|/.test(md) && !/\| 고른 줄[^|]*\| KR/.test(md) && /추천/.test(pdf.text), md.split('\n').filter((l) => /추천|고른 줄/.test(l)).join(' / '));
check('부품 표가 PDF 에도 있다', md.includes('부품 표') && pdf.text.includes('부품 표'));
check('★ 가 PDF 에도 있다', count(pdf.text, /★/g) >= count(md, /★/g) - 0 && count(pdf.text, /★/g) > 0, `${count(pdf.text, /★/g)} vs ${count(md, /★/g)}`);
check('판정 열: md 와 PDF 의 개수가 같다', count(pdf.text.replace(/\s+/g, ' '), /판정/g) === count(md, /판정/g) || JSON.stringify(pdf.tables.filter((t) => t.head.split('|').includes('판정'))) === JSON.stringify(mdTables.filter((t) => t.head.split('|').includes('판정'))));
check('거른 표의 \'전체 N줄 가운데 쓴 줄\'(옛 PDF 줄임 글)은 없다', !/가운데 쓴 줄 \d+줄만 옮겼습니다/.test(pdf.text) || /가운데 쓴 줄 \d+줄만 옮겼습니다/.test(md));
console.log(`통과 ${passes} / 실패 ${fails}`);
process.exit(fails ? 1 : 0);
