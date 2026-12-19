// 진짜 팩으로 본 업그레이드 길: 옛 PARTS·CYL·BOOK(0.1.6 때 쓰던 12-10 엔진 빌드)가 깔린 곳에 새 THK·NSK·IKO·SELECTOR·BOOK 을 한 번에 넣는다.
// 옛 PARTS 는 `replaces` 에 THK·NSK 를 적고 낮은 판이라, 거꾸로 막는 규칙이 새 THK·NSK 를 "이미 대신함" 으로 돌려보내던 결함(0.1.7 VM 시험)을 지킨다.
// 기대: 다섯이 모두 들어가고, 옛 PARTS·CYL 은 확인 한 번(갈아 끼우기)에 같이 빠진다. 실제 Rust 명령(wb_bridge)을 쓰고 창은 없다.
// 실행: OLD_PACK_DIR=<옛 .odpack 폴더> PACK_DIR=<새 .odpack 폴더> WB_BRIDGE=<wb_bridge 실행 파일> node crates/pad-app/tests/pack_old_parts_over_new.mjs   (옛 폴더가 없으면 건너뛴다)
import { mkdtemp, readdir } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { startBridge } from './common/wb_real.mjs';

const HOME = process.env.HOME;
const TMP = process.env.ERGO_TMP ?? `${HOME}/ergo-tmp`;
const OLD = process.env.OLD_PACK_DIR ?? `${TMP}/fig3d-packs`;
const NEW = process.env.PACK_DIR ?? `${TMP}/reorg-out/odpacks-final`;
const BRIDGE = process.env.WB_BRIDGE ?? `${TMP}/target-reorg-a/release/examples/wb_bridge`;
const HOMES = process.env.WB_HOME ?? `${TMP}/reorg-out/shots-home`;
if (!existsSync(OLD) || !existsSync(NEW)) { console.log(`건너뜀: 팩 폴더가 없다 (${OLD}, ${NEW})`); process.exit(0); }

let fails = 0, passes = 0;
const check = (name, ok, extra = '') => { if (ok) passes += 1; else { fails += 1; console.log(`실패: ${name} ${extra}`); } };
const odpacks = async (dir) => (await readdir(dir)).filter((f) => f.endsWith('.odpack'));

const bridge = await startBridge(BRIDGE, await mkdtemp(join(HOMES, 'oldnew-')));
for (const f of await odpacks(OLD)) await bridge.call('pack_probe', { path: join(OLD, f) });
const before = (await bridge.call('pack_list', {})).map((p) => p.name).sort();
check('시작: 옛 BOOK·CYL·PARTS 가 깔려 있다', JSON.stringify(before) === JSON.stringify(['BOOK', 'CYL', 'PARTS']), JSON.stringify(before));

let r = await bridge.call('pack_probe_many', { folder: NEW });
const asked = !r.lines;
check('갈아 끼우기 확인이 한 번 나온다', asked, JSON.stringify(r).slice(0, 300));
if (asked) {
  const gone = [...String(r.ask).matchAll(/옛 팩 (\S+) 를 빼고/g)].map((m) => m[1]).sort();
  check('확인에 옛 CYL·PARTS 둘이 든다', JSON.stringify(gone) === JSON.stringify(['CYL', 'PARTS']), String(r.ask).slice(0, 300));
  r = await bridge.call('pack_decide_many', { yes: true });
}
const bad = (r.lines ?? []).filter((l) => l.status !== 'installed' && l.status !== 'unchanged');
check('실패한 줄이 없다', bad.length === 0, JSON.stringify(bad.map((l) => [l.file.slice(0, 12), l.status, (l.reason ?? '').slice(0, 80)])));
const after = (await bridge.call('pack_list', {})).map((p) => p.name).sort();
check('끝: 새 팩 다섯만 남는다', JSON.stringify(after) === JSON.stringify(['BOOK', 'IKO', 'NSK', 'SELECTOR', 'THK']), JSON.stringify(after));
bridge.close();
console.log(`통과 ${passes} · 실패 ${fails}`);
process.exit(fails ? 1 : 0);
