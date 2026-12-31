// 화면이 든 팩의 설치와 내주기(R0768)를 실제 Rust 로: 견본 팩(screen-kit)을 만들어 넣고(wb_bridge), 메뉴 목록과 화면 html 을 앱의 처리기(book_http 의 calc_serve)로 받는다.
// 앱에 없는 창구가 꼭 필요한 팩, 새 형식 번호의 팩은 까닭을 말하며 거절해야 한다(설계 2단계 표).
// 실행: cargo build -p pad-app --example wb_bridge && cargo build -p ergo-pad-plugin --example book_http 뒤
//       PACK_BRIDGE=<wb_bridge> BOOK_HTTP=<book_http> [PAD_PYTHON=python3] node crates/pad-app/tests/calc_pack.mjs
import { execFileSync, spawn } from 'node:child_process';
import { get, request } from 'node:http';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startBridge } from './common/pack_bridge.mjs';

const HERE = dirname(fileURLToPath(import.meta.url)), PAD = join(HERE, '../../..');
const { PACK_BRIDGE, BOOK_HTTP, PAD_PYTHON: PY = 'python3' } = process.env;
if (!PACK_BRIDGE || !existsSync(PACK_BRIDGE) || !BOOK_HTTP || !existsSync(BOOK_HTTP)) {
  console.log('건너뜀: PACK_BRIDGE(wb_bridge)·BOOK_HTTP(book_http) 실행 파일이 있어야 한다');
  process.exit(0);
}
let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${typeof extra === 'string' ? extra : JSON.stringify(extra)}`); } };

const work = await mkdtemp(join(tmpdir(), 'calc-pack-'));
const make = (name, ...more) => { const to = join(work, name); execFileSync(PY, [join(PAD, 'screen-kit/make_sample.py'), to, ...more]); return to; };
const good = make('SAMPLE.odpack'), needs = make('needs.odpack', '--needs', 'doc@9', '--serial', '2'), api = make('api.odpack', '--pack-api', '5', '--serial', '3');

const data = join(work, 'data');
const bridge = await startBridge(PACK_BRIDGE, [], data);
const refusal = async (path) => { try { return `들어감: ${JSON.stringify(await bridge.call('pack_probe', { path }))}`; } catch (e) { return e.message; } };
const lacks = await refusal(needs);
check('없는 창구가 꼭 필요한 팩은 거절하고 무엇이 없는지 말한다', !lacks.startsWith('들어감') && lacks.includes('doc@9') && lacks.includes('견본 계산기'), lacks);
const newer = await refusal(api);
check('새 형식 번호의 팩은 거절한다', !newer.startsWith('들어감') && newer.includes('5'), newer);
const names = async () => (await bridge.call('pack_list')).map((p) => `${p.name} ${p.state}`);
check('거절한 팩은 남지 않는다', (await names()).length === 0, await names());

let got = await bridge.call('pack_probe', { path: good });
if (got.ask) got = await bridge.call('pack_decide', { yes: true });
check('견본 팩이 들어간다', !!got.installed, got);
check('팩이 정상으로 놓인다', (await names()).join() === 'SAMPLE 정상', await names());
const answer = await bridge.call('selector_preview', { tool: 'echo', input: { a: 1, b: 2 } });
check('팩의 계산이 돈다', !!answer, answer);
bridge.close();

/** 설치된 팩 폴더(`packs`)의 부모. */
const home = (function find(dir) {
  const names = readdirSync(dir);
  if (names.includes('packs') && existsSync(join(dir, 'packs/SAMPLE/pack.json'))) return dir;
  for (const n of names) if (statSync(join(dir, n)).isDirectory()) { const hit = find(join(dir, n)); if (hit) return hit; }
  return null;
})(data);
check('설치 자리를 찾음', !!home);
await writeFile(join(work, 'key.pub'), 'untrusted comment: x\nx\n');
const http = spawn(BOOK_HTTP, ['--packs', work, '--key', join(work, 'key.pub'), '--work', home], { stdio: ['ignore', 'pipe', 'inherit'] });
process.on('exit', () => http.kill());
const port = await new Promise((ok, bad) => { http.stdout.on('data', (d) => { const m = /listening (\d+)/.exec(d); if (m) ok(Number(m[1])); }); http.once('exit', (c) => bad(new Error(`서버가 끝남 ${c}`))); });
const collect = (ok) => (res) => { const parts = []; res.on('data', (d) => parts.push(d)); res.on('end', () => ok({ status: res.statusCode, headers: res.headers, body: Buffer.concat(parts) })); };
const invoke = (cmd) => new Promise((ok, bad) => { const r = request({ port, method: 'POST', path: '/invoke' }, collect((x) => ok(JSON.parse(x.body)))); r.on('error', bad); r.end(JSON.stringify({ cmd, args: {} })); });
const fetchAt = (path) => new Promise((ok, bad) => get({ port, path, headers: { host: `ergocalc.localhost:${port}` } }, collect(ok)).on('error', bad));

const list = (await invoke('calc_screens')).ok.screens;
check('메뉴 목록에 견본 하나', list.length === 1 && list[0].tool === 'echo' && list[0].title === '견본 계산기', list);
const src = new URL(list[0].src);
const page = await fetchAt(`${src.pathname}${src.search}`);
check('화면은 팩에 든 바이트 그대로', page.status === 200 && page.body.equals(readFileSync(join(home, 'packs/SAMPLE/app/screens/sample.html'))), page.status);
const csp = page.headers['content-security-policy'] ?? '';
check('격리 머리말: 바깥 자원·연결 없음', csp.includes("default-src 'none'") && csp.includes('sandbox allow-scripts') && !csp.includes('allow-same-origin') && !/connect-src|https?:/.test(csp), csp);
for (const path of ['/SAMPLE/pack.json?d=1', '/SAMPLE/..%2f..%2fpack.json?d=1', '/OTHER/sample.html?d=1']) check(`다른 파일은 안 내준다: ${path}`, (await fetchAt(path)).status >= 400);

console.log(`통과 ${passes} · 실패 ${fails}`);
http.kill();
process.exit(fails ? 1 : 0);
