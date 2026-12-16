// 동기화 2단계 병합 시나리오(R0455) — 통로만 바꿔 가짜 서버(sync_merge.test.mjs)·실제 서버(e2e_sync.mjs) 모두 돌린다.
// pair() → {A, B, ca, cb, bases}: 새 합성 볼트 두 개와 기기별 기준본(MemBase). 서버는 하나를 같이 쓰므로 시험마다 다른 파일 이름.
import assert from "node:assert/strict";
import { test } from "./harness.mjs";

export const BASE_MARK = "기준본평문표시-가나다";
export const BASE = `# ${BASE_MARK}\n\n첫 문단\n둘째 문단\n셋째 문단\n`;

export class MemBase extends Map {
  async get(id) { return super.get(id) || null; }
  async put(id, b) { this.set(id, b); }
  async del(id) { this.delete(id); }
}

// 서버를 같이 쓰면 앞 시험 파일도 내려오므로 그 시험 이름으로 시작하는 것만 본다
const files = async (v, name) => (await v.list()).filter((f) => f.kind === "file" && f.path.startsWith(name.replace(/\.md$/, ""))).map((f) => f.path).sort();

/** A·B 가 같은 판에서 따로 고치고 A 먼저, B 나중에 맞춘다 */
export async function edits(t, name, a, b, base = BASE) {
  await t.A.writeText(name, base);
  await t.ca.sync(); await t.cb.sync();
  await t.A.writeText(name, a);
  await t.B.writeText(name, b);
  await t.ca.sync();
  const rb = await t.cb.sync();
  await t.ca.sync();
  return rb;
}

/** 통로의 PUT 을 엿본다: 받은 상태 코드를 쌓고, failPuts 만큼 다음 PUT 을 닿지 못함으로 떨어뜨린다 */
function spy(client) {
  const s = { puts: [], failPuts: 0 }, call = client.api.call.bind(client.api);
  client.api.call = async (method, path, opts) => {
    if (method === "PUT" && s.failPuts > 0) { s.failPuts--; throw new Error("합성 연결 끊김"); }
    const r = await call(method, path, opts);
    if (method === "PUT") s.puts.push(r.status);
    return r;
  };
  return s;
}

export function mergeScenarios(label, pair) {
  let n = 0;
  const fresh = () => `병합${++n}.md`;

  test(`${label}: 서로 다른 문단을 고치면 합쳐지고 충돌 사본이 없다, 두 기기 같은 내용`, async () => {
    const t = await pair(), name = fresh(), sb = spy(t.cb);
    const rb = await edits(t, name, BASE.replace("첫 문단", "첫 문단 A"), BASE.replace("셋째 문단", "셋째 문단 B"));
    assert.ok(sb.puts.includes(409), "B 의 올리기는 한 번 409 를 받아야 병합 길을 탄다");
    assert.deepEqual(rb.merged, [name]);
    assert.equal(rb.conflicts.length, 0);
    const want = BASE.replace("첫 문단", "첫 문단 A").replace("셋째 문단", "셋째 문단 B");
    assert.equal(await t.B.readText(name), want);
    assert.equal(await t.A.readText(name), want);
    assert.deepEqual(await files(t.A, name), [name]);
    assert.deepEqual(await files(t.B, name), [name]);
  });

  test(`${label}: 같은 줄을 서로 다르게 고치면 내 줄 다음 원격 줄(병합 기호·사본 없음)`, async () => {
    const t = await pair(), name = fresh();
    const rb = await edits(t, name, BASE.replace("둘째 문단", "둘째 A"), BASE.replace("둘째 문단", "둘째 B"));
    assert.deepEqual(rb.merged, [name]);
    assert.equal(rb.conflicts.length, 0);
    assert.equal(await t.B.readText(name), BASE.replace("둘째 문단", "둘째 B\n둘째 A"));
    assert.equal(await t.A.readText(name), await t.B.readText(name));
    assert.ok(!(await t.B.readText(name)).includes("<<<<"));
  });

  test(`${label}: 기준본 없는 글은 늦은 수정 우선, 진 로컬은 휴지통`, async () => {
    const t = await pair(), name = fresh();
    await t.A.writeText(name, BASE);
    await t.ca.sync(); await t.cb.sync();
    t.bases.B.clear();
    await t.A.writeText(name, BASE.replace("첫 문단", "첫 문단 A"), { mtime: 300 });
    await t.B.writeText(name, BASE.replace("셋째 문단", "셋째 문단 B"), { mtime: 200 });
    await t.ca.sync();
    const rb = await t.cb.sync();
    assert.equal(rb.merged.length, 0);
    assert.equal(rb.conflicts.length, 0);
    assert.equal(await t.B.readText(name), BASE.replace("첫 문단", "첫 문단 A"));
    assert.equal(await t.B.readText(".trash/" + name), BASE.replace("셋째 문단", "셋째 문단 B"));
  });

  test(`${label}: 합친 판 올리기가 끊기면 다음 맞춤에서 다시 올리고 내용을 잃지 않는다`, async () => {
    const t = await pair(), name = fresh(), sb = spy(t.cb);
    await t.A.writeText(name, BASE);
    await t.ca.sync(); await t.cb.sync();
    await t.A.writeText(name, BASE.replace("첫 문단", "첫 문단 A"));
    await t.B.writeText(name, BASE.replace("셋째 문단", "셋째 문단 B"));
    await t.ca.sync();
    // 첫 PUT 은 409(병합 길), 합친 판을 올리는 둘째 PUT 에서 끊는다
    const call = t.cb.api.call;
    let n = 0;
    t.cb.api.call = async (m, p, o) => { if (m === "PUT" && ++n === 2) sb.failPuts = 1; return call(m, p, o); };
    await assert.rejects(() => t.cb.sync());
    t.cb.api.call = call;
    const want = BASE.replace("첫 문단", "첫 문단 A").replace("셋째 문단", "셋째 문단 B");
    assert.equal(await t.B.readText(name), want, "끊겨도 합친 내용은 기기에 남는다");
    const rb = await t.cb.sync();
    assert.equal(rb.conflicts.length, 0);
    assert.deepEqual(rb.pushed, [name]);
    await t.ca.sync();
    assert.equal(await t.A.readText(name), want);
    // 다시 맞춰도 아무 일 없음(같은 병합·사본을 되풀이하지 않는다)
    const again = [await t.ca.sync(), await t.cb.sync()];
    for (const r of again) { assert.equal(r.merged.length, 0); assert.equal(r.conflicts.length, 0); assert.equal(r.pushed.length, 0); }
    assert.deepEqual(await files(t.A, name), [name]);
    assert.deepEqual(await files(t.B, name), [name]);
  });
}
