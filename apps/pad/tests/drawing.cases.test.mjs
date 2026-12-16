// 사례표(tests/drawing-cases.md)의 ID 와 시험 이름 `[ID]` 가 일대일인지 확인한다.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';

const root = new URL('..', import.meta.url);
const ids = [...readFileSync(new URL('drawing-cases.md', import.meta.url), 'utf8').matchAll(/^\| (C-[A-Z]+-\d+) \|/gm)].map((m) => m[1]);
const src = readdirSync(new URL('tests/', root))
  .filter((f) => /^drawing\.(?!cases).*\.test\.mjs$/.test(f))
  .map((f) => readFileSync(new URL(`tests/${f}`, root), 'utf8')).join('\n');
const tested = [...src.matchAll(/^test\('\[(C-[A-Z]+-\d+)\]/gm)].map((m) => m[1]);

test('사례표 ID 는 중복이 없고 모두 시험이 하나씩 있다', () => {
  assert.ok(ids.length >= 40, `사례 ${ids.length}건`);
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual([...ids].sort(), [...tested].sort());
});
