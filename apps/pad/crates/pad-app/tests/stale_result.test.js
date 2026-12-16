// 검증 전(stale) 기호 결과 화면 시험(물결 5 S6 통합): 응답의 `stale: true` 는 결과 칸을 흐리게(class stale) 하고 안내 title 을 달며, 오류나 일반 결과에는 달지 않는다.
// boot(DOM·IPC)는 web_app.test.js 의 것을 그대로 쓴다. 실행: node --test crates/pad-app/tests/stale_result.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
assert.ok(a >= 0 && b > a, "web_app.test.js 에서 도구 구간을 못 찾음");
const { boot, summary, region, settle } = new Function("fs", "path", "vm", "__dirname", `${source.slice(a, b)}\nreturn { boot, summary, region, settle };`)(fs, path, vm, __dirname);

test("stale 결과는 흐림 class 와 안내 title, 일반 결과·오류는 둘 다 없다", async () => {
  const app = boot({});
  await settle();
  const results = {
    r1: { text: "x + 1", symbolic: { validity: "stale", latex: "", note: "" }, stale: true },
    r2: { text: "3" },
    r3: { error: "나눗셈 0", code: "div_zero", origin: "r3" },
  };
  app.show(summary("d1", null, [region("r1", "a"), region("r2", "b"), region("r3", "c")], { results }));
  const out = (id) => app.row(id).out;
  assert.match(out("r1").className, /\bstale\b/);
  assert.match(out("r1").title, /검증 전 기호 결과/);
  assert.equal(out("r1").textContent, "x + 1");
  for (const id of ["r2", "r3"]) {
    assert.doesNotMatch(out(id).className, /\bstale\b/, id);
    assert.doesNotMatch(out(id).title, /검증 전/, id);
  }
});
