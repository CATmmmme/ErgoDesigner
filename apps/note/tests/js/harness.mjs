// 아주 작은 시험 틀: test(이름, 함수) 를 모았다가 run() 으로 돌린다. 결과 줄: "PASS n" 또는 "FAIL ..."
import assert from "node:assert/strict";
const cases = [];
export function test(name, fn) { cases.push([name, fn]); }
export async function run() {
  let pass = 0;
  const fails = [];
  for (const [name, fn] of cases) {
    try { await fn(); pass++; } catch (e) { fails.push(`${name}: ${e && e.stack || e}`); }
  }
  for (const f of fails) console.log("FAIL " + f);
  console.log(`PASS ${pass} FAIL ${fails.length}`);
  process.exitCode = fails.length ? 1 : 0;
}
export const web = (m) => new URL(`../../web/js/${m}`, import.meta.url).href;
/** 고친 changes 를 글에 적용(시험 도우미 — 앱은 CodeMirror 가 적용한다) */
export function applyChanges(text, changes) {
  let out = text;
  for (const c of [...changes].sort((a, b) => b.from - a.from)) out = out.slice(0, c.from) + c.insert + out.slice(c.to);
  return out;
}

/** 원문(src)에서 이름 name 의 함수 본문을 잘라 낸다(`function name(` 부터 첫 줄 머리 `}` 까지) — 앱 함수를 VM 에 올려 시험할 때 */
export function srcFn(src, name) {
  const a = src.search(new RegExp(`(?:async )?function ${name}\\(`)); assert.ok(a >= 0, name);
  return src.slice(a, src.indexOf("\n}", a) + 2);
}
/** 원문(src)에서 시작 글 from 부터 끝 글 to 앞까지 잘라 낸다 */
export function srcCut(src, from, to) {
  const a = src.indexOf(from); assert.ok(a >= 0, "앵커 없음: " + from);
  const b = src.indexOf(to, a + from.length); assert.ok(b >= 0, "앵커 없음: " + to);
  return src.slice(a, b);
}
