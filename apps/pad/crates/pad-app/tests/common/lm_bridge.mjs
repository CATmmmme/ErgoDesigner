// 화면 시험을 실제 팩으로 돌리는 다리(R0762): examples/wb_bridge(실제 pad_app · pad-sel 로더 · wasm 엔진)에 팩 파일을 넣고 selector_preview 를 부른다.
// 쓰는 법: cargo build --release -p pad-app --example wb_bridge 뒤 LM_BRIDGE=<그 실행 파일> LM_PACK=<.odpack> 을 주고 lmcalc_screen.mjs · lmcalc_doc_screen.mjs 를 돌린다.
// 팩은 저장소에 넣지 않는다. 자료는 임시 폴더에만 간다(진짜 앱 자료 폴더를 열지 않는다).
import { spawn } from 'node:child_process';
import { mkdtemp } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';

/** @returns {Promise<{call, calc(input), tools, packs, times: number[], close()}>} times = 계산 한 번의 왕복(ms). */
export async function startBridge(bin, pack) {
  const child = spawn(bin, ['--data', await mkdtemp(join(tmpdir(), 'lm-bridge-'))], { stdio: ['pipe', 'pipe', 'inherit'] });
  process.on('exit', () => child.kill());
  const waiting = new Map();
  let ready;
  const started = new Promise((ok, bad) => { ready = ok; child.once('exit', (code) => bad(new Error(`다리가 끝남 ${code}`))); });
  createInterface({ input: child.stdout }).on('line', (line) => {
    const m = JSON.parse(line);
    if (m.ready) return ready();
    const w = waiting.get(m.id);
    waiting.delete(m.id);
    if ('err' in m) w.bad(new Error(m.err));
    else w.ok(m.ok);
  });
  await started;
  let serial = 0;
  const call = (cmd, args = {}) => new Promise((ok, bad) => {
    serial += 1;
    waiting.set(serial, { ok, bad });
    child.stdin.write(`${JSON.stringify({ id: serial, cmd, args })}\n`);
  });
  let got = await call('pack_probe', { path: pack });
  if (got.ask) got = await call('pack_decide', { yes: true });
  if (!got.installed) throw new Error(`팩을 넣지 못함: ${JSON.stringify(got)}`);
  const times = [];
  return {
    call,
    times,
    tools: await call('selector_tools'),
    packs: await call('pack_list'),
    async calc(input) {
      const t = performance.now();
      const reply = await call('selector_preview', { tool: 'lm_calc', input });
      times.push(performance.now() - t);
      return reply.result;
    },
    close: () => child.kill(),
  };
}
